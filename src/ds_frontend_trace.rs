//! Opt-in ordering trace for the original Dead Space frontend. No UI state is
//! changed: checked ARM PUSH/POP instructions are executed after each event.
//! The default guard suppresses at most one draw in each handoff window:
//! layout construction -> animation start, and the first draw after an entry
//! animation starts. This covers the Android/PC cases where the completed
//! layout can be presented before the animator's first visible update.
use crate::{abi::GuestFunction, cpu::Cpu, mem::{ConstVoidPtr, MutPtr}, Environment};

mod language_table;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod option_saves;

const BKPT: u32 = 0xe120_0070;
const CURRENT_SITES: &[(u32, u32, &str)] = &[
    (0x001b_22d4, 0xe92d_40f0, "layout.begin"),
    (0x001b_83d8, 0xe8bd_80f0, "layout.end"),
    (0x002d_a6e8, 0xe92d_4090, "anim.begin"),
    (0x002d_a728, 0xe8bd_8090, "anim.end"),
    (0x001b_d604, 0xe92d_40f0, "draw"),
    (0x001b_8648, 0xe92d_40f0, "state.begin"),
    (0x002f_e080, 0xe92d_40b0, "difficulty.update"),
    (0x002c_1174, 0xe92d_40f0, "widget.draw"),
    // The registration Popup embedded in LayerMainMenu uses the Renderer
    // overload, rather than the SpriteGraphics overload used by HUD dialogs.
    // Observe both drawing owners so its native buttons receive input too.
    (0x002c_19f4, 0xe92d_40f0, "widget.draw"),
    (0x0026_af84, 0xe92d_40f0, "loading.draw"),
];

// The 1.3.11 iPad/world pair has the same frontend object layout as the
// shipped 1.3.34 build, but its text segment moved. Keep a separate table so
// a future IPA can never accidentally receive the current breakpoints.
const IPAD1311_SITES: &[(u32, u32, &str)] = &[
    // The iPad 1.3.11 layout/animation symbols are mapped, but their
    // handoff ABI is not yet proven at runtime. Keep those breakpoints out of
    // the first profile until an A/B trace confirms the stack contract.
    (0x0019_4ea0, 0xe92d_40f0, "draw"),
    (0x0019_04e8, 0xe92d_40f0, "state.begin"),
    (0x002c_b000, 0xe92d_40b0, "difficulty.update"),
    (0x0024_60f0, 0xe92d_40f0, "loading.draw"),
];

#[derive(Default)]
pub(crate) struct State {
    text_table: language_table::Cache,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    option_saves: option_saves::Batch,
    checked: bool,
    armed: bool,
    legacy_loading_draw: Option<u32>,
    legacy_widget_draws: Option<[u32; 2]>,
    trace_enabled: bool,
    trace_draw: bool,
    guard_enabled: bool,
    layout_guard_pending: bool,
    skip_next_draw: bool,
    guard_logged: bool,
    frame: u64,
    serial: u64,
    layouts: Vec<(u32, u32)>,
    animations: Vec<(u32, u32)>,
}

fn word(env: &Environment, a: u32) -> Option<u32> {
    let b = env.mem.get_bytes_fallible(ConstVoidPtr::from_bits(a), 4)?;
    Some(u32::from_le_bytes(b.try_into().ok()?))
}

fn sites(binary: crate::ds_frontend_profile::Binary) -> &'static [(u32, u32, &'static str)] {
    match binary {
        crate::ds_frontend_profile::Binary::Current134 => CURRENT_SITES,
        crate::ds_frontend_profile::Binary::Ipad1311 => IPAD1311_SITES,
    }
}

fn preflight(env: &Environment, binary: crate::ds_frontend_profile::Binary) -> bool {
    let profile_sites = sites(binary);
    let common = match binary {
        crate::ds_frontend_profile::Binary::Current134 => [
            (0x001b_f25c, 0xe92d_40f0),
            (0x002f_e0f8, 0xe92d_40f0),
            (0x0019_4158, 0xe92d_40f0),
            (0x001e_0488, 0xe92d_40f0),
            (0x001d_0b80, 0xe92d_40f0),
        ],
        crate::ds_frontend_profile::Binary::Ipad1311 => [
            (0x0019_6b60, 0xe92d_40f0),
            (0x002c_b078, 0xe92d_40f0),
            (0x0017_13ec, 0xe92d_40f0),
            (0x001b_6ea0, 0xe92d_40f0),
            (0x001a_7a08, 0xe92d_40f0),
        ],
    };
    let mut ok = true;
    for &(a, expected, name) in profile_sites {
        let actual = word(env, a);
        if actual != Some(expected) {
            ok = false;
            echo!("[DSfrontend] preflight mismatch {} @ {a:#x}: expected {expected:#x}, got {:?}", name, actual);
        }
    }
    for &(a, expected) in &common {
        let actual = word(env, a);
        if actual != Some(expected) {
            ok = false;
            echo!("[DSfrontend] preflight mismatch common @ {a:#x}: expected {expected:#x}, got {:?}", actual);
        }
    }
    ok
}

fn prime_widget_focus(env: &mut Environment) {
    let Some(layout) = crate::ds_frontend_controller::legacy_focus_profile(env) else { return; };
    let draws = layout.draws;
    if !draws.iter().all(|&address| word(env, address) == Some(0xe92d_40f0)
        && word(env, address + 4) == Some(0xe28d_700c)) {
        return;
    }
    for address in draws {
        env.mem.write(MutPtr::<u32>::from_bits(address), BKPT);
        env.cpu.invalidate_cache_range(address, 4);
    }
    env.framework_state.opengles.ds_frontend_trace.legacy_widget_draws = Some(draws);
    crate::ds_frontend_controller::arm_legacy_focus();
    echo!("[DSlegacyFocus] original WidgetHandler draws armed");
}

fn replace_loading_footer(env: &mut Environment) {
    let Some(site) = crate::ds_frontend_controller::loading_footer_draw_site(env) else { return; };
    env.mem.write(MutPtr::<u32>::from_bits(site), 0xe1a0_0000);
    env.cpu.invalidate_cache_range(site, 4);
    crate::ds_frontend_controller::arm_loading_footer();
    echo!("[DSloadingUI] replaced native continue label at {site:#x}");
}

// Hook both the original call and its return. No recursive host guest
// calls: misses branch to the original implementation with its real LR.
fn prime_language_table(env: &mut Environment) {
    if std::env::var("TOUCHHLE_DS_REUSE_TEXT_TABLE").as_deref() == Ok("0") {
        return;
    }
    if !language_table::verified(&|a| word(env, a)) {
        echo!("[DStextTable] original code not recognized, retaining guest loader");
        return;
    }
    for pc in [language_table::LOAD, language_table::RETURN] {
        env.mem.write(MutPtr::<u32>::from_bits(pc), BKPT);
        env.cpu.invalidate_cache_range(pc, 4);
    }
    env.framework_state.opengles.ds_frontend_trace.text_table.armed = true;
    echo!("[DStextTable] verified Options return and original text loader");
}

fn text_table_breakpoint(env: &mut Environment, pc: u32) {
    let regs = *env.cpu.regs();
    let sp = regs[Cpu::SP];
    let thread = env.current_thread;
    let mut state = std::mem::take(&mut env.framework_state.opengles.ds_frontend_trace.text_table);
    let read = |a| word(env, a);
    let target = if pc == language_table::LOAD {
        let valid_args = regs[0] == regs[4] && sp.checked_add(0xb8) == Some(regs[1]);
        let hit = valid_args && state.begin(&read, sp, regs[7], regs[0], thread);
        if !valid_args {
            state = language_table::Cache::default();
            state.armed = true;
        }
        echo!("[DStextTable] frame={} action={} caller={:#x}",
            crate::window::DS_FRAME_COUNTER.load(std::sync::atomic::Ordering::Relaxed),
            if hit { "reuse" } else { "load" },
            regs[7].checked_add(4).and_then(read).unwrap_or_default());
        env.cpu.regs_mut()[Cpu::LR] = language_table::RETURN;
        if hit { language_table::RETURN } else { language_table::FUNCTION }
    } else {
        if let Some((language, entries)) = state.finish(&read, sp, regs[4], thread) {
            echo!("[DStextTable] live language={} entries={}",
                std::str::from_utf8(&language).unwrap_or("?"), entries);
        } else {
            echo!("[DStextTable] no verified live table, retaining guest loader");
        }
        // LDR r1,[sp,#0xb8] at the continuation of LoadStringTable.
        let r1 = env.mem.read(crate::mem::ConstPtr::<u32>::from_bits(sp.wrapping_add(0xb8)));
        env.cpu.regs_mut()[1] = r1;
        pc + 4
    };
    env.framework_state.opengles.ds_frontend_trace.text_table = state;
    env.cpu.branch(GuestFunction::from_addr_and_thumb_flag(target, false));
}

pub(crate) fn prime(env: &mut Environment) {
    if !env.framework_state.opengles.ds_frontend_trace.checked {
        env.framework_state.opengles.ds_frontend_trace.checked = true;
        // Publish whether this binary has a reverse-mapped native frontend.
        // The host-side menu pointer only serves the editions that do not.
        crate::window::DS_NATIVE_FRONTEND.store(
            crate::ds_frontend_profile::identify(env).is_some(),
            std::sync::atomic::Ordering::Relaxed,
        );
        crate::ds_frontend_controller::deactivate();
        let trace_enabled = std::env::var("TOUCHHLE_DS_FRONTEND_TRACE").as_deref() == Ok("1");
        let guard_enabled = std::env::var("TOUCHHLE_DS_FRONTEND_GUARD").as_deref() != Ok("0");
        let input_enabled = crate::ds_frontend_controller::configured();
        if !trace_enabled && !guard_enabled && !input_enabled {
            return;
        }
        let Some(binary) = crate::ds_frontend_profile::identify(env) else {
            if input_enabled { prime_widget_focus(env); }
            if let Some(draw) = crate::ds_frontend_controller::legacy_loading_draw_site(env) {
                env.mem.write(MutPtr::<u32>::from_bits(draw), BKPT);
                env.cpu.invalidate_cache_range(draw, 4);
                env.framework_state.opengles.ds_frontend_trace.legacy_loading_draw = Some(draw);
                echo!("[DSloadingUI] legacy input armed at {draw:#x}");
                if input_enabled { replace_loading_footer(env); }
                return;
            }
            echo!("[DSfrontend] unsupported binary; trace skipped");
            return;
        };
        let profile_sites = sites(binary);
        let current = binary == crate::ds_frontend_profile::Binary::Current134;
        let offline_ui = crate::frameworks::store_kit::pc_offline_preview_requested()
            && crate::frameworks::store_kit::pc_offline_preview_supported(env);
        let known = preflight(env, binary)
            && (!cfg!(target_os="windows") || !input_enabled || !current || crate::ds_frontend_controller::native_difficulty_verified(env))
            && (!(cfg!(target_os="windows") || offline_ui) || !input_enabled || !current
                || crate::ds_frontend_controller::native_modal_verified(env));
        if !known {
            echo!("[DSfrontend] unsupported binary; trace skipped");
            return;
        }
        if current {
            prime_language_table(env);
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            option_saves::install(env);
        }
        if input_enabled {
            crate::ds_frontend_controller::activate();
            prime_widget_focus(env);
        }
        for &(a, _, event) in profile_sites {
            if event == "widget.draw" && (!input_enabled || !(cfg!(target_os = "windows") || offline_ui)) {
                continue;
            }
            if event == "loading.draw"
                && (!input_enabled || !crate::ds_frontend_profile::supports_loading_input(env))
            {
                continue;
            }
            env.mem.write(MutPtr::<u32>::from_bits(a), BKPT);
            env.cpu.invalidate_cache_range(a, 4);
        }
        if cfg!(target_os="windows") && input_enabled {
            replace_loading_footer(env);
        }
        env.framework_state.opengles.ds_frontend_trace.trace_enabled = trace_enabled;
        env.framework_state.opengles.ds_frontend_trace.armed = true;
        env.framework_state.opengles.ds_frontend_trace.guard_enabled = guard_enabled;
        env.framework_state.opengles.ds_frontend_trace.trace_draw =
            std::env::var("TOUCHHLE_DS_FRONTEND_DRAW_TRACE").as_deref() == Ok("1");
        if trace_enabled {
            echo!("[DSfrontend] trace armed; original ARM instructions verified");
        }
        if guard_enabled {
            echo!("[DSfrontendGuard] enabled; layout/animation handoff draws masked");
        }
        if input_enabled {
            echo!("[DSfrontendInput] controller navigation armed");
        }
    }
}

pub(crate) fn present(env: &mut Environment) {
    // Presentation can run on a guest rendering thread between host input
    // polls. Menu freshness must advance there too, or a closed difficulty
    // page can keep blocking gameplay input indefinitely.
    crate::ds_frontend_controller::observe_frame(crate::window::DS_FRAME_COUNTER.load(std::sync::atomic::Ordering::Relaxed));
    prime(env);
    let state = &mut env.framework_state.opengles.ds_frontend_trace;
    if state.armed { state.frame += 1; }
    if crate::ds_frontend_controller::enabled() || crate::ds_frontend_controller::loading_active()
        || crate::ds_frontend_controller::has_legacy_focus() {
        // This is the one per-frame boundary that is present even when a
        // menu does not issue a color-buffer clear. Drain queued focus changes
        // and page requests here.
        crate::ds_frontend_controller::tick_native(env);
    }
    let offline_ui = crate::frameworks::store_kit::pc_offline_preview_requested()
        && crate::frameworks::store_kit::pc_offline_preview_supported(env);
    if offline_ui || (cfg!(target_os = "windows") && !crate::ds_frontend_controller::enabled())
    {
        crate::ds_frontend_controller::tick_offline_store(env);
    }
}

pub(crate) fn handle_breakpoint(env: &mut Environment) -> bool {
    let pc = env.cpu.regs()[Cpu::PC];
    let state = &env.framework_state.opengles.ds_frontend_trace;
    if state.legacy_widget_draws.is_some_and(|draws| draws.contains(&pc)) {
        crate::ds_frontend_controller::observe_legacy_focus(env, env.cpu.regs()[0]);
        crate::ds_frontend_controller::observe_ui_handler(env, env.cpu.regs()[0]);
        replay_stack_instruction(env, pc, 0xe92d_40f0);
        return true;
    }
    if state.legacy_loading_draw == Some(pc) {
        crate::ds_frontend_controller::observe_loading(env, env.cpu.regs()[0]);
        replay_stack_instruction(env, pc, crate::ds_frontend_controller::LOADING_DRAW_PUSH);
        return true;
    }
    if !state.armed { return false; }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if let Some(index) = state.option_saves.site(pc) {
        option_saves::handle(env, pc, index);
        return true;
    }
    if state.text_table.armed && matches!(pc, language_table::LOAD | language_table::RETURN) {
        text_table_breakpoint(env, pc);
        return true;
    }
    let Some(binary) = crate::ds_frontend_profile::identify(env) else { return false; };
    let profile_sites = sites(binary);
    let Some(&(_, original, event)) = profile_sites.iter().find(|s| s.0 == pc) else { return false; };
    let owner = env.cpu.regs()[0];
    let arg = env.cpu.regs()[1];
    let caller = env.cpu.regs()[Cpu::LR];
    if event == "loading.draw" {
        crate::ds_frontend_controller::observe_loading(env,owner);
    } else if event == "widget.draw" {
        crate::ds_frontend_controller::observe_ui_handler(env,owner);
    } else if event == "draw" {
        if let Some(page) = word(env, owner.saturating_add(0x50)) {
            crate::ds_frontend_controller::observe_menu(page);
            crate::ds_frontend_controller::observe_widgets(env, owner, page, false);
        }
    } else if event == "difficulty.update" {
        crate::ds_frontend_controller::observe_menu(7);
        crate::ds_frontend_controller::observe_widgets(env, owner, 7, true);
    }
    if event == "draw" {
        let state = &mut env.framework_state.opengles.ds_frontend_trace;
        if state.guard_enabled && (state.layout_guard_pending || state.skip_next_draw) {
            let layout_window = state.layout_guard_pending;
            state.layout_guard_pending = false;
            state.skip_next_draw = false;
            if !state.guard_logged {
                state.guard_logged = true;
                echo!(
                    "[DSfrontendGuard] masked first draw during {}",
                    if layout_window { "layout construction" } else { "entry-animation start" }
                );
            }
            // This is the function entry before the original PUSH executes, so
            // returning through LR leaves the stack and guest state untouched.
            env.cpu.branch(GuestFunction::from_addr_with_thumb_bit(caller));
            return true;
        }
    }
    let layer = match event {
        "layout.end" => env.framework_state.opengles.ds_frontend_trace.layouts.last().map(|s| s.0).unwrap_or(0),
        "anim.begin" | "anim.end" => env.framework_state.opengles.ds_frontend_trace.layouts.last().map(|s| s.0).unwrap_or(owner),
        _ => owner,
    };
    let read = |offset: u32| word(env, layer.saturating_add(offset)).unwrap_or(u32::MAX);
    let owner_state = word(env, owner.saturating_add(0x50)).unwrap_or(u32::MAX);
    let (menu_state, layout_state, elapsed, animator) = (read(0x50), read(0x140), read(0x144), read(0x148));
    let anim_time = word(env, animator.saturating_add(0x14)).unwrap_or(u32::MAX);
    let state = &mut env.framework_state.opengles.ds_frontend_trace;
    state.serial += 1;
    if state.trace_enabled && (!matches!(event, "draw" | "difficulty.update" | "widget.draw" | "loading.draw") || state.trace_draw) {
        echo!("[DSfrontend] n={} frame={} event={} this={:#x} arg={} lr={:#x} layer={:#x} state={} owner_state={} layout={} elapsed={} animator={:#x} anim_time={} layout_depth={} anim_depth={}",
            state.serial, state.frame, event, owner, arg, caller, layer, menu_state, owner_state, layout_state, elapsed, animator, anim_time, state.layouts.len(), state.animations.len());
    }
    match event {
        "layout.begin" => {
            if state.guard_enabled && matches!(arg, 0 | 1) {
                state.layout_guard_pending = true;
            }
            state.layouts.push((owner, arg));
        }
        "layout.end" => { state.layouts.pop(); },
        "anim.begin" => {
            if state.guard_enabled && arg == 0 {
                state.skip_next_draw = true;
            }
            state.animations.push((owner, arg));
        }
        "anim.end" => { state.animations.pop(); },
        // The frontend state machine passes the page id in r1. The offset
        // read above belongs to layout objects and is zero for this event.
        "state.begin" => crate::ds_frontend_controller::set_state(arg),
        _ => (),
    }
    replay_stack_instruction(env, pc, original);
    true
}

fn replay_stack_instruction(env: &mut Environment, pc: u32, original: u32) {
    // The intercepted instructions have no flag side effects. Preserve every
    // register and the ARM full-descending stack, including POP's PC exchange.
    let mask = original & 0xffff;
    let regs = *env.cpu.regs();
    let sp = regs[Cpu::SP];
    if original & 0x0010_0000 == 0 {
        let new_sp = sp.wrapping_sub(mask.count_ones() * 4);
        let mut address = new_sp;
        for r in 0..16 {
            if mask & (1 << r) != 0 {
                env.mem.write(MutPtr::<u32>::from_bits(address), regs[r]);
                address = address.wrapping_add(4);
            }
        }
        env.cpu.regs_mut()[Cpu::SP] = new_sp;
        env.cpu.regs_mut()[Cpu::PC] = pc + 4;
    } else {
        let mut address = sp;
        let mut return_to = pc + 4;
        for r in 0..16 {
            if mask & (1 << r) != 0 {
                let value = env.mem.read(crate::mem::ConstPtr::<u32>::from_bits(address));
                if r == Cpu::PC { return_to = value; } else { env.cpu.regs_mut()[r] = value; }
                address = address.wrapping_add(4);
            }
        }
        env.cpu.regs_mut()[Cpu::SP] = address;
        env.cpu.branch(GuestFunction::from_addr_with_thumb_bit(return_to));
    }
}
