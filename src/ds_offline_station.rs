/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! Extras and module settings inside the original chapter store.

use crate::abi::{CallFromHost, GuestFunction};
use crate::ds_frontend_controller::Action;
use crate::mem::{ConstVoidPtr, MutPtr};
use crate::window::{Event, FingerId};
use crate::Environment;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

pub(crate) const TAB: [f32; 4] = [321., 112., 146., 28.];
// Also mask the native list's right-hand rule (x=448) and its filtered edge.
// The native scroll gutter and the station's bevel remain visible.
pub(crate) const BODY: [f32; 4] = [15., 149., 435., 120.];
pub(crate) const OPTION_HEIGHT: f32 = 40.;
pub(crate) const APPLY: [f32; 4] = [314., 278., 132., 34.];
pub(crate) const ROW_TOP: f32 = 174.;
pub(crate) const ROW_HEIGHT: f32 = 27.;
pub(crate) const TAB_ID: &str = "BTN_OFFLINE_CONTENT";

pub(crate) use crate::ds_extras::{Status, View};
use crate::ds_extras::{Page, Request};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target { Tab, Back, Input(i32), Blocked }

/// Smart resolution changes the guest's logical point extent independently of
/// its drawable, output window and supersampling multiplier. The 1.3.34 station
/// keeps a centered panel and two separate bottom controls in that space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Canvas(u32, u32);

#[derive(Clone, Copy)]
pub(crate) enum Anchor { Panel, Back, Apply }

impl Default for Canvas {
    fn default() -> Self { Self(480, 320) }
}

impl Canvas {
    fn from_screen(screen: Option<(u32, u32)>) -> Self {
        match screen {
            Some((x, y)) if x.max(y) >= 480 && x.min(y) >= 320 => Self(x.max(y), x.min(y)),
            _ => Self::default(),
        }
    }

    pub(crate) fn current(env: &Environment) -> Self {
        Self::from_screen(crate::ds_arbitrary_aspect::requested_screen(env))
    }

    pub(crate) fn extent(self) -> [f32; 2] {
        [self.0 as f32, self.1 as f32]
    }

    pub(crate) fn offset(self, anchor: Anchor) -> (f32, f32) {
        let [w, h] = self.extent();
        match anchor {
            Anchor::Panel => ((w - 480.) * 0.5, (h - 320.) * 0.5),
            Anchor::Back => (0., h - 320.),
            Anchor::Apply => (w - 480., h - 320.),
        }
    }

    // Window has already removed viewport padding and undone the rotation.
    // Keep its 480×320 normalized public coordinates unchanged for other menus.
    fn local(self, anchor: Anchor, (x, y): (f32, f32)) -> (f32, f32) {
        let (dx, dy) = self.offset(anchor);
        let [w, h] = self.extent();
        (x * (w / 480.) - dx, y * (h / 320.) - dy)
    }
}

#[derive(Default)]
struct Station {
    canvas: Canvas,
    owner: u32,
    frame: u64,
    view: View,
    pending: Option<Request>,
    revision: u64,
    closed_by_pad: Option<u64>,
    presses: HashMap<FingerId, Target>,
}

static STATION: LazyLock<Mutex<Station>> = LazyLock::new(|| Mutex::new(Station::default()));

fn frame() -> u64 {
    crate::window::DS_FRAME_COUNTER.load(std::sync::atomic::Ordering::Relaxed)
}

impl Station {
    fn available(&self) -> bool {
        self.owner != 0 && frame().saturating_sub(self.frame) <= 2
    }

    fn open(&mut self) {
        self.view = View::opening();
        self.revision = self.revision.wrapping_add(1);
        self.closed_by_pad = None;
        echo!("[DSOfflineStation] opened store={:#x}", self.owner);
    }

    fn close(&mut self) {
        self.view = View::default();
        self.revision = self.revision.wrapping_add(1);
        self.pending = None;
    }

    fn select(&mut self, target: Target, now: u64) {
        let before = self.view.page;
        match target {
            Target::Back => {
                self.view.back();
                self.pending = None;
                if !self.view.open {
                    echo!("[DSOfflineStation] pad back to native store={:#x}", self.owner);
                }
            }
            Target::Input(code) if self.pending.is_none() => {
                self.pending = self.view.input(code);
            }
            _ => return,
        }
        if before != self.view.page || !self.view.open {
            // A second input from this poll must not activate the destination.
            self.closed_by_pad = Some(now);
            self.revision = self.revision.wrapping_add(1);
            for t in self.presses.values_mut() { *t = Target::Blocked; }
        }
    }

    fn pad_action(&mut self, action: Action, now: u64) -> bool {
        if self.closed_by_pad == Some(now) { return true; }
        if !self.view.open { return false; }
        let target = match action {
            Action::Cancel => Target::Back,
            Action::Up => Target::Input(6),
            Action::Down => Target::Input(7),
            Action::Confirm => Target::Input(8),
            Action::Left => Target::Input(9),
            Action::Right => Target::Input(10),
            Action::Delete => Target::Blocked,
        };
        self.select(target, now);
        true
    }
}

pub(crate) struct Stick {
    axes: [i16; 2],
    armed: bool,
    menu_owned: bool,
    triggers: [bool; 2],
}

impl Default for Stick {
    fn default() -> Self { Self { axes: [0; 2], armed: true, menu_owned: false, triggers: [false; 2] } }
}

impl Stick {
    pub(crate) fn update(&mut self, vertical: bool, value: i16, menu: bool) -> Option<Action> {
        self.axes[usize::from(vertical)] = value;
        let [x, y] = self.axes;
        let (ax, ay) = (x.unsigned_abs(), y.unsigned_abs());
        if ax.max(ay) <= 12_000 {
            self.armed = true;
            self.menu_owned = false;
        } else if ax.max(ay) >= 22_000 && std::mem::take(&mut self.armed) && menu {
            self.menu_owned = true;
            return Some(if ax > ay {
                if x < 0 { Action::Left } else { Action::Right }
            } else if y < 0 { Action::Up } else { Action::Down });
        }
        None
    }

    pub(crate) fn owns_stick(&self) -> bool { self.menu_owned }

    pub(crate) fn blocks_trigger(&mut self, right: bool, value: i16, menu: bool) -> bool {
        let held = &mut self.triggers[usize::from(right)];
        let blocked = *held || menu;
        if value < 6_000 { *held = false; }
        else if menu && value > 16_000 { *held = true; }
        blocked
    }
}

pub(crate) fn view() -> Option<View> {
    display().map(|(view, _)| view)
}

pub(crate) fn display() -> Option<(View, Canvas)> {
    if !crate::frameworks::store_kit::pc_offline_preview_requested() { return None; }
    let station = STATION.lock().unwrap();
    station.available().then_some((station.view, station.canvas))
}

pub(crate) fn owns_tab(owner: u32) -> bool {
    let station = STATION.lock().unwrap();
    station.owner == owner && station.available()
}

pub(crate) fn open_tab(owner: u32) -> bool {
    let mut station = STATION.lock().unwrap();
    if station.owner != owner || !station.available() { return false; }
    if !station.view.open { station.open(); }
    true
}

pub(crate) fn clear() {
    let mut station = STATION.lock().unwrap();
    if station.owner != 0 {
        station.owner = 0;
        station.close();
    }
}

pub(crate) fn action(action: Action) -> bool {
    if !crate::frameworks::store_kit::pc_offline_preview_requested() { return false; }
    let mut station = STATION.lock().unwrap();
    station.available() && station.pad_action(action, frame())
}

pub(crate) fn cancel_pending_input() {
    if !cfg!(any(target_os = "windows", target_os = "macos", target_os = "linux")) { return; }
    let mut station = STATION.lock().unwrap();
    station.pending = None;
    for target in station.presses.values_mut() { *target = Target::Blocked; }
}

fn inside([left, top, width, height]: [f32; 4], (x, y): (f32, f32)) -> bool {
    x >= left && x < left + width && y >= top && y < top + height
}

fn hit(canvas: Canvas, view: View, screen: (f32, f32)) -> Target {
    let point = canvas.local(Anchor::Panel, screen);
    if inside(TAB, point) { return Target::Tab; }
    if !view.open { return Target::Blocked; }
    if inside([30., 271., 60., 49.], canvas.local(Anchor::Back, screen)) { return Target::Back; }
    if inside(APPLY, canvas.local(Anchor::Apply, screen)) {
        return Target::Input(if view.page == Page::Home { 8 } else { 5 });
    }
    let y = point.1 - ROW_TOP;
    if !inside(BODY, point) || y < 0. { return Target::Blocked; }
    match view.page {
        Page::Modules if y < 3. * ROW_HEIGHT => Target::Input(2 + (y / ROW_HEIGHT) as i32),
        Page::Home if y < 2. * OPTION_HEIGHT => Target::Input(if y < OPTION_HEIGHT { 13 } else { 14 }),
        Page::Wardrobe if y < OPTION_HEIGHT => Target::Input(if point.0 < 314. { 11 } else { 12 }),
        Page::Wardrobe if y < 2. * OPTION_HEIGHT => Target::Input(15),
        _ => Target::Blocked,
    }
}

pub(crate) fn filter_touch(event: &mut Event, project: impl Fn((f32, f32)) -> (f32, f32)) -> bool {
    if !crate::frameworks::store_kit::pc_offline_preview_requested() { return false; }
    let (touches, down, release, cancelled) = match event {
        Event::TouchesDown(touches) => (touches, true, false, false),
        Event::TouchesMove(touches) => (touches, false, false, false),
        Event::TouchesUp(touches) => (touches, false, true, false),
        Event::TouchesCancelled(touches) => (touches, false, true, true),
        _ => return false,
    };
    let mut station = STATION.lock().unwrap();
    if !station.available() && station.presses.is_empty() { return false; }
    touches.retain(|&finger, &mut coords| {
        let point = project(coords);
        let target = hit(station.canvas, station.view, point);
        if down && station.available() {
            station.presses.remove(&finger);
            if station.view.open
                && inside([15., 112., 299., 28.], station.canvas.local(Anchor::Panel, point))
            {
                station.close();
                return true; // Native Shop and Inventory still receive the complete gesture.
            }
            if target == Target::Tab || station.view.open {
                station.presses.insert(finger, target);
                return false;
            }
        } else if release {
            if let Some(pressed) = station.presses.remove(&finger) {
                if station.available() && !cancelled && pressed == target {
                    if target == Target::Tab && !station.view.open {
                        station.open();
                    } else if station.view.open {
                        station.select(target, frame());
                    }
                }
                return false;
            }
        }
        !station.presses.contains_key(&finger)
    });
    touches.is_empty()
}

fn settings_access(env: &mut Environment, player: u32, change: Option<[bool; 3]>) -> Option<[bool; 3]> {
    const GET_SETTINGS: u32 = 0x17e078;
    const READ_MODULE: u32 = 0x176a44;
    const WRITE_MODULE: u32 = 0x17a8d4;
    const SYNC_MODEL: u32 = 0x049a8c;
    let signatures = [(GET_SETTINGS, 0xe92d_40b0u32), (READ_MODULE, 0xe92d_40f0),
        (WRITE_MODULE, 0xe92d_40f0), (SYNC_MODEL, 0xe92d_40f0)];
    for (address, first) in signatures {
        if env.mem.get_bytes_fallible(ConstVoidPtr::from_bits(address), 4)? != first.to_le_bytes() {
            return None;
        }
    }
    let names = [(0x8ebd80u32, "attack"), (0x8ebd9c, "defense"), (0x8ebdbc, "loot")];
    for (address, name) in names {
        let wide: Vec<_> = name.chars().map(|c| c as u32).chain([0]).flat_map(u32::to_le_bytes).collect();
        if env.mem.get_bytes_fallible(ConstVoidPtr::from_bits(address), wide.len() as u32)? != wide {
            return None;
        }
    }
    let settings: u32 = GuestFunction::from_addr_with_thumb_bit(GET_SETTINGS).call_from_host(env, ());
    let db = env.mem.get_bytes_fallible(ConstVoidPtr::from_bits(settings.checked_add(0x18)?), 4)?;
    if db == [0, 0, 0, 0] { return None; }
    let read = GuestFunction::from_addr_with_thumb_bit(READ_MODULE);
    let write = GuestFunction::from_addr_with_thumb_bit(WRITE_MODULE);
    let mut actual = [false; 3];
    let mut before = actual;
    for (i, (begin, name)) in names.into_iter().enumerate() {
        // The guest APIs borrow a const EASTL string. The verified static
        // module name remains owned by the guest executable.
        let end = begin + name.len() as u32 * 4;
        let string = env.mem.alloc(20);
        for (index, value) in [begin, end, end + 4, 0, 0].into_iter().enumerate() {
            env.mem.write(MutPtr::from_bits(string.to_bits() + index as u32 * 4), value);
        }
        let args = (settings, string.to_bits());
        let enabled: bool = read.call_from_host(env, args);
        before[i] = enabled;
        if let Some(next) = change.filter(|values| values[i] != enabled) {
            let _: () = write.call_from_host(env, (settings, string.to_bits(), next[i]));
        }
        actual[i] = read.call_from_host(env, args);
        env.mem.free(string);
    }
    if change.is_some() && actual != before {
        let _: () = GuestFunction::from_addr_with_thumb_bit(SYNC_MODEL).call_from_host(env, (player,));
        echo!("[DSOfflineStation] player={player:#x} live {before:?} -> {actual:?}; native RIG refreshed");
    }
    Some(actual)
}

pub(crate) fn observe(env: &mut Environment, owner: u32, player: u32) {
    crate::ds_wardrobe::ready(env, owner, player);
    let (revision, mut view, request) = {
        let mut station = STATION.lock().unwrap();
        if station.owner != owner || !station.available() {
            station.close();
            station.owner = owner;
            echo!("[DSOfflineStation] ready store={owner:#x} player={player:#x}");
        }
        let canvas = Canvas::current(env);
        if station.canvas != canvas {
            // Consume a pending release without selecting the newly positioned row.
            station.presses.values_mut().for_each(|press| *press = Target::Blocked);
            station.canvas = canvas;
        }
        station.frame = frame();
        if !station.view.open { return; }
        let request = if let Some(req) = station.pending.take() {
            req
        } else if station.view.status == Status::Loading {
            Request::Read
        } else {
            return;
        };
        (station.revision, station.view, request)
    };
    view.run(env, owner, player, request, settings_access);
    let mut station = STATION.lock().unwrap();
    if station.owner != owner || station.revision != revision || !station.view.open { return; }
    if view.open { station.view = view; } else { station.close(); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station() -> Station {
        let mut view = View::opening();
        view.status = Status::Ready;
        Station { owner: 1, view, ..Station::default() }
    }

    #[test]
    fn appearance_change_isolated_from_modules_and_back_cancels_it() {
        let mut s = station();
        s.view.rig = Some(crate::ds_wardrobe::Choice::example(3));
        s.pad_action(Action::Down, 1);
        s.pad_action(Action::Confirm, 2);
        s.pad_action(Action::Confirm, 2);
        assert_eq!(s.view.page, Page::Wardrobe);
        assert!(!s.view.rig.unwrap().changed());
        s.pad_action(Action::Left, 3);
        assert_eq!(s.view.rig.unwrap().selected, 2);
        s.pad_action(Action::Down, 4);
        s.pad_action(Action::Confirm, 5);
        assert_eq!(s.view.rig.unwrap().defense(), 2);
        assert_eq!(s.pending, None);
        s.pad_action(Action::Down, 6);
        s.pad_action(Action::Confirm, 7);
        assert_eq!(s.pending, Some(Request::Wardrobe(s.view.rig.unwrap())));
        s.pad_action(Action::Cancel, 8);
        assert_eq!(s.view.page, Page::Home);
        assert_eq!(s.pending, None);
        assert!(!s.view.rig.unwrap().changed());
        s.pad_action(Action::Cancel, 9);
        assert!(!s.view.open);
    }

    #[test]
    fn touch_targets_follow_visible_page_and_back_stops_at_home() {
        let mut s = station();
        s.view.rig = Some(crate::ds_wardrobe::Choice::example(3));
        for (p, code) in [((210.,194.),13), ((210.,234.),14)] {
            assert_eq!(hit(s.canvas,s.view,p),Target::Input(code));
        }
        s.select(hit(s.canvas,s.view,(170.,230.)),1);
        assert_eq!(hit(s.canvas,s.view,(221.,193.)),Target::Input(11));
        assert_eq!(hit(s.canvas,s.view,(414.,193.)),Target::Input(12));
        assert_eq!(hit(s.canvas,s.view,(215.,232.)),Target::Input(15));
        assert_eq!(hit(s.canvas,s.view,(380.,295.)),Target::Input(5));
        s.select(hit(s.canvas,s.view,(60.,298.)),2);
        assert!(s.view.open);
        assert_eq!(s.view.page, Page::Home);
        assert_eq!(s.view.focus,1);
    }

    #[test]
    fn smart_station_uses_guest_points_not_output_pixels() {
        assert_eq!(Canvas::from_screen(None), Canvas::default());
        assert_eq!(Canvas::from_screen(Some((0, 1080))), Canvas::default());
        for (w, h) in [(480, 320), (569, 320), (747, 320), (480, 360), (480, 480)] {
            let canvas = Canvas::from_screen(Some((h, w)));
            assert_eq!(canvas, Canvas::from_screen(Some((w, h))));
            let (w, h) = (w as f32, h as f32);
            for anchor in [Anchor::Panel, Anchor::Back, Anchor::Apply] {
                let (dx, dy) = canvas.offset(anchor);
                for (x, y) in [(13., 71.), (406., 238.), (381., 296.)] {
                    let screen = ((x + dx) * 480. / w, (y + dy) * 320. / h);
                    let (a, b) = canvas.local(anchor, screen);
                    assert!((a - x).abs() < 0.001 && (b - y).abs() < 0.001);
                }
            }
        }
    }

    #[test]
    fn smart_tab_and_wardrobe_follow_the_panel_not_the_screen_edges() {
        let view = station().view;
        let wide = Canvas::from_screen(Some((320, 569)));
        // Direct observations at 1280x720. Neither the stray right-hand
        // extension of the old tab nor the left margin is interactive.
        let at = |x: f32, y: f32| hit(wide, view, (x * 480. / 1280., y * 320. / 720.));
        assert_eq!(at(835., 287.), Target::Tab);
        assert_eq!(at(1195., 287.), Target::Blocked);
        assert_eq!(at(90., 436.), Target::Blocked);
        assert_eq!(at(167., 420.), Target::Input(13));
        assert_eq!(at(167., 533.), Target::Input(14));
        assert_eq!(at(78., 660.), Target::Back);
        assert_eq!(at(876., 675.), Target::Blocked);
        assert_eq!(at(1190., 675.), Target::Input(8));
        let tall = Canvas::from_screen(Some((360, 480)));
        let at = |x: f32, y: f32| hit(tall, view, (x * 480. / 960., y * 320. / 720.));
        assert_eq!(at(785., 318.), Target::Tab);
        assert_eq!(at(455., 467.), Target::Input(13));
        assert_eq!(at(445., 540.), Target::Input(14));
        assert_eq!(at(107., 700.), Target::Back);
        assert_eq!(at(766., 700.), Target::Input(8));
    }

    #[test]
    fn rows_only_change_draft_and_apply_freezes_that_selection() {
        let mut station = station();
        station.view.page = Page::Modules;
        for action in [Action::Up, Action::Confirm, Action::Down, Action::Right, Action::Down,
            Action::Confirm, Action::Down, Action::Down] {
            assert!(station.pad_action(action, 3));
        }
        assert_eq!(station.view.focus, 3);
        assert_eq!(station.view.modules, [true; 3]);
        assert_eq!(station.pending, None);
        station.pad_action(Action::Confirm, 3);
        station.pad_action(Action::Up, 3);
        station.pad_action(Action::Left, 3);
        assert_eq!(station.pending, Some(Request::Modules([true; 3])));
        assert_eq!(station.view.focus, 3);
    }

    #[test]
    fn back_consumes_the_remaining_actions_in_its_frame() {
        let mut station = station();
        station.pending = Some(Request::Modules([true; 3]));
        assert!(station.pad_action(Action::Cancel, 8));
        assert!(!station.view.open);
        assert_eq!(station.pending, None);
        assert!(station.pad_action(Action::Confirm, 8));
        assert!(station.pad_action(Action::Cancel, 8));
        assert!(!station.pad_action(Action::Confirm, 9));
    }

    #[test]
    fn loading_and_error_do_not_accept_changes() {
        let mut station = station();
        for status in [Status::Loading, Status::Error] {
            station.view.status = status;
            station.view.focus = 0;
            station.pad_action(Action::Right, 1);
            station.pad_action(Action::Confirm, 1);
            station.view.focus = 3;
            station.pad_action(Action::Confirm, 1);
            assert_eq!(station.view.modules, [false; 3]);
            assert_eq!(station.pending, None);
        }
    }

    #[test]
    fn stick_retains_ownership_until_both_axes_return_to_center() {
        let mut stick = Stick::default();
        assert_eq!(stick.update(false, 30_000, false), None);
        assert_eq!(stick.update(true, 29_000, true), None);
        assert_eq!(stick.update(false, 0, true), None);
        assert_eq!(stick.update(true, 0, true), None);
        assert_eq!(stick.update(true, -32_000, true), Some(Action::Up));
        assert_eq!(stick.update(false, 25_000, true), None);
        assert_eq!(stick.update(true, 0, false), None);
        assert!(stick.owns_stick());
        assert_eq!(stick.update(false, 0, false), None);
        assert!(!stick.owns_stick());
        assert_eq!(stick.update(false, 25_000, true), Some(Action::Right));
    }

    #[test]
    fn triggers_held_in_a_store_are_inert_until_they_are_released() {
        let mut stick = Stick::default();
        for right in [false, true] {
            assert!(stick.blocks_trigger(right, 31_000, true));
            assert!(stick.blocks_trigger(right, 24_000, false));
            assert!(stick.blocks_trigger(right, 0, false));
            assert!(!stick.blocks_trigger(right, 31_000, false));
        }
    }
}
