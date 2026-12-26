//! Windows option focus for verified ARMv7 touch-era menus. The game still
//! owns selection, activation, and widget lifetime.
use super::{
    advance_pending, arrow_id, byte, card_indices, card_navigation, card_on_page,
    mode_value, named_widgets, read_card_window, word, Action, Button, CardKind, CardStep, CardWindow,
    NamedWidget, PagePending, PendingStep, Point, CARD_PAGE_SETTLE_TICKS,
};
use crate::{abi::{CallFromHost, GuestFunction}, mem::{ConstPtr, MutPtr}, Environment};
use std::sync::{atomic::{AtomicBool, Ordering::Relaxed}, Mutex};

#[derive(Clone, Copy)]
pub(crate) struct Layout {
    pub draws: [u32; 2],
    rect: u32,
    popup: u32,
    mode_menu_vptr: u32,
    action_slot: u32,
    actions: &'static [u32],
    card_windows: [u32; 2],
    extent: [f32; 2],
    hud_only: bool,
    difficulty: Option<DifficultyLayout>,
}

#[derive(Clone, Copy)]
struct DifficultyLayout {
    handler_offset: u32,
    handler_vtable: u32,
    layer_vtable: u32,
    row_vtable: u32,
    state_offset: u32,
    layout_state_offset: u32,
    select: u32,
    select_prefix: [u32; 6],
    string_event: u32,
    event_prefix: [u32; 6],
    ok_name: u32,
    ok_rect: [f32; 4],
}

pub(crate) fn identify(env: &Environment) -> Option<Layout> {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        use crate::ds_legacy_input_profile::LegacyInputProfile;
        if crate::ds_frontend_profile::verified_ipad1311(env) {
            return Some(Layout {
                draws: [0x294428, 0x294ca8], rect: 0x1b6ea0, popup: 0x77edb8, mode_menu_vptr: 0, action_slot: 0x2c,
                actions: &[0x1a7a08, 0x1f281c], card_windows: [0, 0], extent: [1024., 768.],
                hud_only: true, difficulty: None,
            });
        }
        return Some(match LegacyInputProfile::identify(
            env.bundle.bundle_identifier(), env.bundle.bundle_version(), env.bins[0].executable_sha256,
        )? {
            LegacyInputProfile::Iphone => Layout {
                draws: [0x2937fc, 0x29407c], rect: 0x1c0ed8, popup: 0x766c98, mode_menu_vptr: 0x761668, action_slot: 0x2c,
                actions: &[0x1b1a40, 0x1b677c, 0x1b7560, 0x1b8074, 0x1fc854],
                card_windows: [0x762798, 0x762758], extent: [480., 320.], hud_only: false,
                difficulty: Some(DifficultyLayout {
                    handler_offset: 0x50, handler_vtable: 0x766cd8, layer_vtable: 0x767b08,
                    row_vtable: 0x761d48, state_offset: 0x48, layout_state_offset: 0xd4,
                    select: 0x2c86ac, select_prefix: [0xe92d40f0, 0xe28d700c, 0xe92d0d00, 0xe24dd0f8, 0xe3cdd007, 0xe1a04001],
                    string_event: 0x2ca44c, event_prefix: [0xe92d40f0, 0xe28d700c, 0xe92d0d00, 0xe24ddf42, 0xe3cdd007, 0xe5902048],
                    ok_name: 0x692240, ok_rect: [393., 279., 56., 35.],
                }),
            },
            LegacyInputProfile::EarlyIpad => Layout {
                draws: [0x362990, 0x362c50], rect: 0x228580, popup: 0x7b43a8, mode_menu_vptr: 0x7ad2fc, action_slot: 0x2c,
                actions: &[0x22cba0, 0x25c6f0, 0x22e4b0, 0x22e380, 0x279f00],
                card_windows: [0x7adad4, 0x7ad9e4], extent: [1024., 768.], hud_only: false,
                difficulty: Some(DifficultyLayout {
                    handler_offset: 0x50, handler_vtable: 0x7b4428, layer_vtable: 0x7b5258,
                    row_vtable: 0x7adf3c, state_offset: 0x48, layout_state_offset: 0xd4,
                    select: 0x39afd0, select_prefix: [0xe92d40f0, 0xe28d700c, 0xe92d0d00, 0xe24ddf4b, 0xe58d1000, 0xe1a0a000],
                    string_event: 0x39d490, event_prefix: [0xe92d40f0, 0xe28d700c, 0xe92d0500, 0xe24dd090, 0xe5903048, 0xe1a08000],
                    ok_name: 0x7395f4, ok_rect: [409., 295., 40., 22.],
                }),
            },
            LegacyInputProfile::World => Layout {
                draws: [0x303b60, 0x303e20], rect: 0x210b90, popup: 0x6f02e4, mode_menu_vptr: 0, action_slot: 0x28,
                actions: &[0x2134a0, 0x234040, 0x239040], card_windows: [0, 0], extent: [480., 320.],
                hud_only: false,
                difficulty: Some(DifficultyLayout {
                    handler_offset: 0x4c, handler_vtable: 0x6f0364, layer_vtable: 0x6f1084,
                    row_vtable: 0x6eb1a8, state_offset: 0x44, layout_state_offset: 0xd0,
                    select: 0x3365d0, select_prefix: [0xe92d40f0, 0xe28d700c, 0xe92d0d00, 0xe24dd0bc, 0xe58d1000, 0xe1a0a000],
                    string_event: 0x338240, event_prefix: [0xe92d40f0, 0xe28d700c, 0xe92d0500, 0xe24dd074, 0xe5903044, 0xe1a08000],
                    ok_name: 0x69d6b4, ok_rect: [393., 279., 56., 35.],
                }),
            },
        });
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    { let _ = env; None }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Draw {
    owner: u32,
    kind: u32,
    layout: u32,
    frame: u64,
}

#[derive(Default)]
struct Focus {
    draws: Vec<Draw>,
    owner: Option<(u32, u32)>,
    buttons: Vec<Button>,
    selected: usize,
    seen: u64,
    modal: bool,
    hud_only: bool,
    inputs: Vec<((u32, u32), Action)>,
    card_page: Option<u32>,
    mode: bool,
    difficulty_footer: Option<[f32; 4]>,
    pending_page: Option<PagePending>,
    show: bool,
    confirming: Option<u64>,
}

static FOCUS: std::sync::LazyLock<Mutex<Focus>> = std::sync::LazyLock::new(|| Mutex::new(Focus::default()));
static ENABLED: AtomicBool = AtomicBool::new(false);

fn frame() -> u64 { crate::window::DS_FRAME_COUNTER.load(Relaxed) }

pub(crate) fn arm() { ENABLED.store(true, Relaxed); }
pub(crate) fn enabled() -> bool { ENABLED.load(Relaxed) }
pub(crate) fn reset() {
    ENABLED.store(false, Relaxed);
    *FOCUS.lock().unwrap() = Focus::default();
}

pub(crate) fn observe(env: &Environment, owner: u32) {
    let Some(layout) = word(env, owner + 0x7c).filter(|value| *value != 0) else { return; };
    let Some(kind) = word(env, owner).filter(|value| *value != 0) else { return; };
    let draw = Draw { owner, kind, layout, frame: frame() };
    let mut focus = FOCUS.lock().unwrap();
    focus.draws.retain(|old| old.frame == draw.frame && old.owner != owner);
    if focus.draws.len() < 16 {
        focus.draws.push(draw);
    }
}

fn owns_input(focus: &Focus) -> bool {
    focus.owner.is_some() && !focus.buttons.is_empty() && frame().saturating_sub(focus.seen) <= 2
        && !super::modal_active()
        && !crate::window::DS_LEGACY_QTE_ACTIVE.load(Relaxed)
        && (!focus.hud_only || crate::ds_frontend_controller::hud_has_menu())
        && (focus.modal || !crate::window::DS_GAMEPLAY_ACTIVE.load(Relaxed))
}

pub(crate) fn active() -> bool { enabled() && owns_input(&FOCUS.lock().unwrap()) }

pub(crate) fn queue(action: Action) {
    let mut focus = FOCUS.lock().unwrap();
    if let Some(owner) = focus.owner.filter(|_| owns_input(&focus)) {
        if focus.inputs.len() < 8 { focus.inputs.push((owner, action)); }
    }
}

pub(crate) fn highlight() -> Option<[f32; 4]> {
    if !enabled() { return None; }
    let focus = FOCUS.lock().unwrap();
    if owns_input(&focus) && focus.show {
        focus.buttons.get(focus.selected).map(|button| button.rect)
    } else { None }
}

pub(crate) fn hide_highlight() {
    if enabled() { FOCUS.lock().unwrap().show = false; }
}

fn cancel_button(buttons: &[Button]) -> Option<usize> {
    buttons.iter().position(|button| matches!(button.id.as_str(),
        "BTN_BACK" | "BTN_NO" | "BTN_CANCEL" | "BTN_PLAY_PAUSE"))
}

fn confirmation_button(focus: &Focus) -> Option<&Button> {
    if focus.modal {
        if let Some(button) = focus.buttons.iter().find(|button| {
            matches!(button.id.as_str(), "BTN_OK" | "BTN_YES" | "BTN_CONFIRM")
        }) {
            return Some(button);
        }
    }
    focus.buttons.get(focus.selected)
}

pub(crate) fn action_rects() -> Vec<([f32; 4], bool)> {
    let focus = FOCUS.lock().unwrap();
    if !owns_input(&focus) { return Vec::new(); }
    let back = cancel_button(&focus.buttons).and_then(|i| focus.buttons.get(i));
    let mut out = Vec::new();
    let confirm = if focus.mode {
        focus.buttons.iter().find(|button| button.id == "BTN_OK")
    } else {
        confirmation_button(&focus)
    };
    if let Some(rect) = focus.difficulty_footer {
        out.push((rect, false));
    } else if let Some(button) = confirm.filter(|b| Some(b.widget) != back.map(|b| b.widget)) {
        out.push((if focus.card_page.is_some() { [391., 271., 60., 49.] } else { button.rect }, false));
    }
    if let Some(button) = back { out.push((button.rect, true)); }
    out
}

pub(crate) fn navigation_rect() -> Option<[f32; 4]> {
    let focus = FOCUS.lock().unwrap();
    if !owns_input(&focus) || focus.modal || focus.buttons.len() < 2 {
        return None;
    }
    focus.buttons.get(focus.selected).map(|button| button.rect)
}

fn card_window(env: &Environment, draw: Draw, native: Layout, names: &[NamedWidget]) -> Option<CardWindow> {
    let page = [10, 11, 12].into_iter().find(|&page| {
        let slot = usize::from(page == 12);
        names.iter().any(|name| Some(name.id.as_str()) == CardKind::window_name(page)
            && name.vtable == native.card_windows[slot])
    })?;
    let mut window = read_card_window(env, draw.owner, page, names)?;
    window.cards.retain_mut(|button| {
        let Some(index) = button.card_index() else { return false; };
        // Item rectangles are local to the scrolling panel. The original
        // two visible slots are expressed here in normalized guest coordinates.
        button.rect = [[84., 53., 153., 177.], [244., 53., 166., 177.]][index % 2];
        word(env, button.vtable + native.action_slot).is_some_and(|action| native.actions.contains(&action))
    });
    (!window.cards.is_empty()).then_some(window)
}

fn controls(env: &mut Environment, draw: Draw, native: Layout) -> Option<(Vec<Button>, Option<CardWindow>)> {
    if word(env, draw.owner) != Some(draw.kind) || word(env, draw.owner + 0x7c) != Some(draw.layout) {
        return None;
    }
    let begin = word(env, draw.owner + 0x58)?;
    let bytes = word(env, draw.owner + 0x5c)?.checked_sub(begin)?;
    if bytes == 0 || bytes > 128 * 8 || bytes % 8 != 0 { return None; }
    let names = named_widgets(env, draw.owner);
    let card = card_window(env, draw, native, &names);
    let mut buttons: Vec<_> = card.iter().flat_map(|window| window.cards.iter().filter(|button| {
        button.card_index().is_some_and(|index| card_on_page(index, window.page, window.columns))
    })).cloned().collect();
    let buffer = env.mem.alloc(16);
    for offset in (0..bytes).step_by(8) {
        let Some(widget) = word(env, begin + offset).filter(|address| *address >= 0x1000) else { continue; };
        let Some(vtable) = word(env, widget).filter(|vtable| {
            word(env, *vtable + native.action_slot).is_some_and(|action| native.actions.contains(&action))
        }) else { continue; };
        if byte(env, widget + 0x24) != Some(1) { continue; }
        let _: () = GuestFunction::from_addr_and_thumb_flag(native.rect, false)
            .call_from_host(env, (buffer.to_bits(), widget));
        let rect = std::array::from_fn(|i| {
            let value = env.mem.read(ConstPtr::<f32>::from_bits(buffer.to_bits() + 4 * i as u32));
            value / native.extent[i % 2] * [480., 320.][i % 2]
        });
        let [x, y, w, h] = rect;
        if rect.into_iter().all(f32::is_finite) && w > 2. && h > 2.
            && (0.0..480.).contains(&(x + w / 2.)) && (0.0..320.).contains(&(y + h / 2.))
        {
            let id = names.iter().find(|entry| entry.widget == widget)
                .map(|entry| entry.id.clone()).unwrap_or_else(|| format!("widget_{offset}"));
            buttons.push(Button { id, widget, vtable, rect });
        }
    }
    env.mem.free(buffer);
    (!buttons.is_empty()).then_some((buttons, card))
}

fn next(buttons: &[Button], selected: usize, action: Action, accepts: impl Fn(&Button) -> bool) -> usize {
    let at = buttons[selected].center();
    buttons.iter().enumerate().filter_map(|(i, button)| {
        if !accepts(button) { return None; }
        let Point { x, y } = button.center();
        let (dx, dy) = (x - at.x, y - at.y);
        let (along, across) = match action {
            Action::Up => (-dy, dx.abs()), Action::Down => (dy, dx.abs()),
            Action::Left => (-dx, dy.abs()), Action::Right => (dx, dy.abs()),
            _ => return None,
        };
        (along > 4. && along >= across * 0.5).then_some((i, along + across * 2.))
    }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|item| item.0).unwrap_or(selected)
}

impl DifficultyLayout {
    fn layer(self, env: &Environment, draw: Draw) -> Option<u32> {
        let layer = draw.owner.checked_sub(self.handler_offset)?;
        (draw.kind == self.handler_vtable
            && word(env, draw.owner) == Some(self.handler_vtable)
            && word(env, draw.owner + 0x7c) == Some(draw.layout)
            && word(env, layer) == Some(self.layer_vtable)).then_some(layer)
    }

    fn ready(self, env: &Environment, draw: Draw) -> Option<u32> {
        let layer = self.layer(env, draw)?;
        (word(env, layer + self.state_offset) == Some(0)
            && word(env, layer + self.layout_state_offset) == Some(2)).then_some(layer)
    }

    fn choice(self, button: &Button) -> Option<u32> {
        if button.vtable != self.row_vtable { return None; }
        match button.id.as_str() {
            "BTN_NORMAL" => Some(0),
            "BTN_HARD" => Some(1),
            "BTN_EASY" => Some(2),
            "BTN_NIGHTMARE" => Some(3),
            _ => None,
        }
    }

    fn selected(self, env: &Environment, buttons: &[Button]) -> Option<usize> {
        // LayoutButton::IsSelected uses these two fields in all three slices.
        buttons.iter().position(|button| self.choice(button).is_some()
            && byte(env, button.widget + 0x68).is_some_and(|enabled| enabled != 0)
            && word(env, button.widget + 0x60) == Some(4))
    }

    fn dispatch(self, env: &mut Environment, draw: Draw, choice: Option<&Button>, confirm: bool) {
        let Some(layer) = self.ready(env, draw) else { return; };
        if let Some(button) = choice {
            let Some(value) = self.choice(button) else { return; };
            if word(env, button.widget) != Some(self.row_vtable)
                || byte(env, button.widget + 0x24) != Some(1)
                || !words_match(env, self.select, &self.select_prefix)
            {
                return;
            }
            // The row's regular action also confirms when tapped twice. The
            // native selection helper updates the profile, row and description.
            let _: () = GuestFunction::from_addr_and_thumb_flag(self.select, false)
                .call_from_host(env, (layer, value));
            echo!("[DSlegacyDifficulty] selected={} value={} via original selection", button.id, value);
        }
        if !confirm || self.ready(env, draw) != Some(layer) { return; }
        const OK: [u32; 7] = [0x42, 0x54, 0x4e, 0x5f, 0x4f, 0x4b, 0];
        if !words_match(env, self.string_event, &self.event_prefix)
            || !words_match(env, self.ok_name, &OK)
        {
            return;
        }
        // Both the real footer and a repeated row tap deliver this StringIdEvent.
        // The difficulty layer retains its own original transition and guards.
        let end = self.ok_name + 24;
        let event = env.mem.alloc(24);
        for (index, value) in [0, 0x3f1, self.ok_name, end, end, 0].into_iter().enumerate() {
            env.mem.write(MutPtr::<u32>::from_bits(event.to_bits() + index as u32 * 4), value);
        }
        let _: u32 = GuestFunction::from_addr_and_thumb_flag(self.string_event, false)
            .call_from_host(env, (layer, event.to_bits()));
        env.mem.free(event);
        let state = word(env, layer + self.state_offset);
        echo!("[DSlegacyDifficulty] activate=BTN_OK via original StringIdEvent state={state:?}");
    }
}

fn words_match(env: &Environment, start: u32, expected: &[u32]) -> bool {
    expected.iter().enumerate().all(|(index, value)| {
        word(env, start + index as u32 * 4) == Some(*value)
    })
}

fn selected_mode(env: &Environment, draw: Draw, native: Layout, buttons: &[Button]) -> Option<usize> {
    // Both early LayerMainMenu::OnStringIdEvent implementations store their
    // selected mode and survival subtype at +0x350 and +0x354.
    if draw.kind != native.mode_menu_vptr || word(env, draw.owner) != Some(draw.kind) {
        return None;
    }
    let mode = word(env, draw.owner + 0x350)?;
    buttons.iter().position(|button| mode_value(&button.id).is_some_and(|(value, subtype)| {
        value == mode && subtype.is_none_or(|subtype| word(env, draw.owner + 0x354) == Some(subtype))
    }))
}

pub(crate) fn tick(env: &mut Environment) {
    if !enabled() || super::modal_active() || crate::window::DS_LEGACY_QTE_ACTIVE.load(Relaxed) { return; }
    let Some(native) = identify(env) else { return; };
    let now = frame();
    let draws = FOCUS.lock().unwrap().draws.clone();
    let playing = crate::window::DS_GAMEPLAY_ACTIVE.load(Relaxed);
    let capture_hud = !native.hud_only || crate::ds_frontend_controller::hud_has_menu();
    let mut ordered: Vec<_> = draws.into_iter().rev().filter(|draw| capture_hud && now.saturating_sub(draw.frame) <= 2
        && (!playing || draw.kind == native.popup)).collect();
    ordered.sort_by_key(|draw| draw.kind != native.popup);
    let chosen = ordered.into_iter().find_map(|draw| {
        controls(env, draw, native).map(|(buttons, page)| (draw, buttons, page))
    });
    let mut focus = FOCUS.lock().unwrap();
    let Some((draw, buttons, card)) = chosen else {
        focus.owner = None;
        focus.buttons.clear();
        focus.inputs.clear();
        focus.card_page = None;
        focus.difficulty_footer = None;
        focus.pending_page = None;
        return;
    };
    let owner = (draw.owner, draw.layout);
    let card_page = card.as_ref().map(|window| window.page);
    let difficulty = native.difficulty.filter(|difficulty| difficulty.layer(env, draw).is_some()
        && buttons.iter().any(|button| difficulty.choice(button).is_some()));
    let guest_difficulty = difficulty.and_then(|difficulty| difficulty.selected(env, &buttons));
    let mode = card.is_none() && buttons.iter().any(|button| mode_value(&button.id).is_some());
    let guest_mode = mode.then(|| selected_mode(env, draw, native, &buttons)).flatten();
    let default_focus = || {
        if mode {
            guest_mode.or_else(|| buttons.iter().position(|button| button.id == "BTN_STORY"))
                .or_else(|| buttons.iter().position(|button| mode_value(&button.id).is_some()))
        } else {
            // The new-game difficulty menu opens with Normal selected, even
            // when the widget list starts with Easy.
            guest_difficulty.or_else(|| buttons.iter().position(|button| button.id == "BTN_NORMAL"))
                .or_else(|| buttons.iter().position(|button| button.selector() || matches!(button.id.as_str(),
                    "BTN_PLAY" | "BTN_NO" | "BTN_CONTINUE")))
        }.unwrap_or(0)
    };
    if focus.owner == Some(owner) && focus.card_page == card_page {
        let selected_widget = focus.buttons.get(focus.selected).map(|button| button.widget);
        focus.selected = if let Some(selected) = guest_difficulty.or_else(|| guest_mode.filter(|_| !focus.show)) {
            selected
        } else {
            buttons.iter().position(|button| Some(button.widget) == selected_widget
                && (!mode || mode_value(&button.id).is_some())).unwrap_or_else(default_focus)
        };
    } else {
        focus.selected = default_focus();
        focus.owner = Some(owner);
        focus.show = true;
        focus.confirming = None;
        if std::env::var("TOUCHHLE_DS_FRONTEND_TRACE").as_deref() == Ok("1") {
            echo!("[DSlegacyFocus] controls={:?}", buttons.iter().map(|b| (&b.id, b.rect)).collect::<Vec<_>>());
        }
    }
    focus.card_page = card_page;
    focus.mode = mode;
    focus.difficulty_footer = difficulty.map(|difficulty| difficulty.ok_rect);
    focus.seen = draw.frame;
    focus.modal = draw.kind == native.popup;
    focus.hud_only = native.hud_only;
    focus.buttons = buttons;
    if let Some(mut pending) = focus.pending_page.take() {
        if let Some(card) = card.as_ref().filter(|card| pending.window == card.window) {
            match advance_pending(&mut pending, card.page) {
                PendingStep::Wait => focus.pending_page = Some(pending),
                PendingStep::Ready(index) => {
                    if let Some(slot) = focus.buttons.iter().position(|b| b.card_index() == Some(index)) {
                        focus.selected = slot;
                        echo!("[DSlegacyFocus] page={} selected=CARD_{index}", card.page);
                    }
                }
                PendingStep::Abandon => {}
            }
        }
    }
    let mut activation = None;
    let mut difficulty_choice = None;
    let mut difficulty_confirm = false;
    for (requested, action) in std::mem::take(&mut focus.inputs) {
        if requested != owner || focus.confirming.is_some_and(|sent| now.saturating_sub(sent) < 8) { continue; }
        if focus.pending_page.is_some() && action != Action::Cancel { continue; }
        focus.show = true;
        if difficulty.is_some() && action == Action::Confirm {
            let selected = &focus.buttons[focus.selected];
            echo!("[DSlegacyFocus] Confirm selected={} rect={:?}", selected.id, selected.rect);
            difficulty_confirm = true;
            focus.confirming = Some(now);
            break;
        }
        let button = match action {
            Action::Confirm => {
                let fixed = (guest_mode == Some(focus.selected)).then(|| {
                    focus.buttons.iter().find(|button| button.id == "BTN_OK")
                }).flatten();
                fixed.or_else(|| confirmation_button(&focus)).cloned()
            }
            Action::Cancel => cancel_button(&focus.buttons).map(|i| focus.buttons[i].clone()),
            Action::Delete => None,
            _ => {
                if let Some(card) = &card {
                    let index = focus.buttons[focus.selected].card_index().unwrap_or(usize::MAX);
                    match card_navigation(action, index, card.page, card.page_count, card.columns, &card_indices(card)) {
                        CardStep::Move(index) => {
                            if let Some(slot) = focus.buttons.iter().position(|b| b.card_index() == Some(index)) {
                                focus.selected = slot;
                            }
                            None
                        }
                        CardStep::Turn { action, target_focus } => {
                            let arrow = focus.buttons.iter().find(|b| Some(b.id.as_str()) == arrow_id(action)).cloned();
                            if arrow.is_some() {
                                focus.pending_page = Some(PagePending {
                                    window: card.window,
                                    target_page: (target_focus / card.columns) as u32,
                                    target_focus,
                                    settle_ticks: CARD_PAGE_SETTLE_TICKS,
                                    stale_ticks: 0,
                                });
                            }
                            arrow
                        }
                        CardStep::Stay => None,
                    }
                } else {
                    let previous = focus.selected;
                    focus.selected = next(&focus.buttons, previous, action, |button| {
                        difficulty.map_or_else(
                            || !focus.mode || mode_value(&button.id).is_some(),
                            |difficulty| difficulty.choice(button).is_some(),
                        )
                    });
                    if difficulty.is_some() && previous != focus.selected {
                        difficulty_choice = (guest_difficulty != Some(focus.selected))
                            .then(|| focus.buttons[focus.selected].clone());
                    }
                    // An event on the already-selected mode can open it. Only
                    // dispatch a directional move when the guest mode differs.
                    (previous != focus.selected && guest_mode.is_some() && guest_mode != Some(focus.selected))
                        .then(|| focus.buttons[focus.selected].clone())
                }
            }
        };
        let selected = &focus.buttons[focus.selected];
        echo!("[DSlegacyFocus] {:?} selected={} rect={:?}", action, selected.id, selected.rect);
        if let Some(button) = button {
            // Use the original action for cards and dialogs. A paused
            // grapple can keep a synthetic touch release in the play layer.
            let native_action = (card.is_some() || focus.modal || guest_mode.is_some()
                || (action == Action::Cancel && crate::ds_frontend_controller::hud_has_menu()))
                .then(|| word(env, button.vtable + native.action_slot)).flatten()
                .filter(|target| native.actions.contains(target));
            if let Some(target) = native_action {
                activation = Some((button, target));
                if matches!(action, Action::Confirm | Action::Cancel) { focus.confirming = Some(now); }
                break;
            }
            let point = button.center();
            if let Some(window) = env.window.as_mut() {
                let x = point.x * native.extent[0] / 480.;
                let y = point.y * native.extent[1] / 320.;
                window.ds_queue_action(format!("tap {x:.1} {y:.1} 3"));
                echo!("[DSlegacyFocus] activate={} touch=({x:.1},{y:.1})", button.id);
                focus.confirming = Some(now);
            }
        }
    }
    drop(focus);
    if let Some(difficulty) = difficulty.filter(|_| difficulty_choice.is_some() || difficulty_confirm) {
        difficulty.dispatch(env, draw, difficulty_choice.as_ref(), difficulty_confirm);
    }
    if let Some((button, target)) = activation {
        if word(env, button.widget) != Some(button.vtable) || byte(env, button.widget + 0x24) != Some(1) {
            return;
        }
        let _: () = GuestFunction::from_addr_and_thumb_flag(target, false)
            .call_from_host(env, (button.widget,));
        echo!("[DSlegacyFocus] activate={} via original action", button.id);
    }
}
