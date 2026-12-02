//! Objective Popup display takeover. Original initializer/update/navigation run.
#[path = "ds_objective_policy.rs"]
mod policy;
use crate::ds_chapter_overlay::{patch, wide, word};
use crate::ds_overlay_profile::{Profile, Site, BREAKPOINT};
use crate::Environment;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
static READY: AtomicBool = AtomicBool::new(false);
static SNAPSHOT: AtomicU64 = AtomicU64::new(0);
static FORCE_TARGET_REPLAY: AtomicBool = AtomicBool::new(false);
static FORCE_TARGET_FRAME: AtomicU64 = AtomicU64::new(u64::MAX);

#[derive(Default)]
pub(crate) struct State {
    checked: bool,
    profile: Option<&'static Profile>,
    suppressed: bool,
    owner: (u32, u32),
    index: Option<u32>,
    pending: bool,
    played: bool,
    serial: u32,
    last: u64,
}

fn suppress(env: &mut Environment, draw: Site, desired: bool) -> bool {
    let current = env.framework_state.opengles.ds_objective.suppressed;
    if current == desired { return true; }
    if !draw.matches(env, current) {
        echo!("[DSobjective-native] instruction mismatch; custom display withheld"); return false;
    }
    patch(env, draw.address, draw.instruction(desired));
    env.framework_state.opengles.ds_objective.suppressed = desired;
    echo!("[DSobjective-native] {}", if desired { "hidden" } else { "restored" });
    true
}

pub(crate) fn observe(env: &mut Environment) {
    if std::env::var_os("TOUCHHLE_DS_OBJECTIVE_OVERLAY").is_none() { return; }
    if !env.framework_state.opengles.ds_objective.checked {
        if !env.bundle.bundle_identifier().to_ascii_lowercase().contains("deadspace") { return; }
        env.framework_state.opengles.ds_objective.checked = true;
        let Some(profile) = Profile::identify(env).filter(|profile| profile.objective.verified(env)) else {
            echo!("[DSobjective-hook] unsupported binary; retaining native display"); return;
        };
        patch(env, profile.objective.call, BREAKPOINT);
        env.framework_state.opengles.ds_objective.profile = Some(profile);
        echo!("[DSobjective-hook] ready; original initializer and update retained profile={}", profile.name);
    }
    let Some(profile) = env.framework_state.opengles.ds_objective.profile else { return; };
    let hud = profile.hud(env);
    let world = if hud >= 0x1000 { word(env, hud + 4).unwrap_or(0) } else { 0 };
    let owner = if hud >= 0x1000 && world >= 0x1000 { (hud, world) } else { (0,0) };
    let phase = word(env, hud.saturating_add(0xf8c)).unwrap_or(0);
    let eligible = env.mem.get_bytes_fallible(crate::mem::ConstVoidPtr::from_bits(hud.saturating_add(0xfa4)),1)
        .and_then(|b| b.first()).copied().unwrap_or(0);
    let index = {
        let state = &mut env.framework_state.opengles.ds_objective;
        if state.owner != owner {
            if !state.pending { state.index = None; }
            state.owner = owner; state.played = false;
        }
        // Keep the last objective across phase 0. Hud::ResetObjectivePopup
        // (used by the native G locator) restarts the same popup without
        // emitting a new TriggerObjectivePopup event, so clearing here makes
        // every locator replay fall back to the native text.
        if owner == (0,0) || (phase == 0 && state.played) { state.played = false; }
        state.pending = false;
        if matches!(phase, 1..=3) { state.played = true; }
        state.index
    };
    let show = owner != (0,0) && index.is_some() && READY.load(Ordering::Acquire)
        && policy::visible(phase, eligible, word(env,hud.saturating_add(0x234)).unwrap_or(u32::MAX),
            word(env,hud.saturating_add(0x240)).unwrap_or(u32::MAX), word(env,hud.saturating_add(0xdb4)).unwrap_or(1),
            word(env,hud.saturating_add(0x374)).unwrap_or(u32::MAX));
    // A zero-G deck can reset the native objective popup without providing a
    // route mesh. Replay the last objective through the host card so the
    // target remains visible even when the native draw path has no geometry.
    let started = FORCE_TARGET_FRAME.load(Ordering::Acquire);
    let force_replay = FORCE_TARGET_REPLAY.load(Ordering::Acquire)
        && started != u64::MAX
        && crate::window::DS_FRAME_COUNTER
            .load(Ordering::Relaxed)
            .saturating_sub(started) <= 360;
    if FORCE_TARGET_REPLAY.load(Ordering::Acquire) && !force_replay {
        FORCE_TARGET_REPLAY.store(false, Ordering::Release);
        FORCE_TARGET_FRAME.store(u64::MAX, Ordering::Release);
    }
    if force_replay && owner != (0, 0) && index.is_some() && READY.load(Ordering::Acquire) {
        let patched = suppress(env, profile.objective.draw, true);
        let forced_phase = phase.max(1);
        let value = if patched {
            (u64::from(env.framework_state.opengles.ds_objective.serial) << 32)
                | (u64::from(forced_phase) << 16)
                | u64::from(index.unwrap())
        } else { 0 };
        SNAPSHOT.store(value, Ordering::Release);
        return;
    }
    if force_replay && (owner == (0, 0) || phase > 3) {
        FORCE_TARGET_REPLAY.store(false, Ordering::Release);
        FORCE_TARGET_FRAME.store(u64::MAX, Ordering::Release);
    }
    let patched = suppress(env, profile.objective.draw, show);
    let value = if show && patched {
        (u64::from(env.framework_state.opengles.ds_objective.serial)<<32) | (u64::from(phase)<<16) | u64::from(index.unwrap())
    } else { 0 };
    SNAPSHOT.store(value, Ordering::Release);
    let state = &mut env.framework_state.opengles.ds_objective;
    if state.last != value {
        echo!("[DSobjective-view] serial={} index={:?} phase={} visible={}",state.serial,index,phase,value!=0);
        state.last = value;
    }
}

pub(crate) fn handle_breakpoint(env: &mut Environment) -> bool {
    let Some(profile) = env.framework_state.opengles.ds_objective.profile else { return false; };
    if env.cpu.regs()[crate::cpu::Cpu::PC] != profile.objective.call { return false; }
    let id = wide(env,env.cpu.regs()[1]);
    let index = id.as_deref().and_then(crate::ds_subtitle_overlay::text_entry);
    let state=&mut env.framework_state.opengles.ds_objective;
    state.index=index; state.pending=true; state.played=false; state.serial=state.serial.wrapping_add(1);
    echo!("[DSobjective-event] serial={} id={:?} mapped={}",state.serial,id,index.is_some());
    profile.objective.replay(env);
    true
}

#[no_mangle]
pub extern "system" fn Java_org_touchhle_android_ObjectiveOverlay_nativeSnapshot(
    _env:*mut std::ffi::c_void,_class:*mut std::ffi::c_void,
) -> i64 { SNAPSHOT.load(Ordering::Acquire) as i64 }
#[no_mangle]
pub extern "system" fn Java_org_touchhle_android_ObjectiveOverlay_nativeSetReady(
    _env:*mut std::ffi::c_void,_class:*mut std::ffi::c_void,ready:u8,
) {
    READY.store(ready!=0,Ordering::Release);
    if ready==0 { SNAPSHOT.store(0,Ordering::Release); }
}

pub(crate) fn host_ready(ready:bool) { READY.store(ready, Ordering::Release); }
pub(crate) fn host_snapshot()->u64 { SNAPSHOT.load(Ordering::Acquire) }
pub(crate) fn force_target_replay() {
    FORCE_TARGET_FRAME.store(crate::window::DS_FRAME_COUNTER.load(Ordering::Relaxed), Ordering::Release);
    FORCE_TARGET_REPLAY.store(true, Ordering::Release);
}
