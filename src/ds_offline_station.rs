/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! Local module settings inside the original Windows chapter store.

use crate::abi::{CallFromHost, GuestFunction};
use crate::ds_frontend_controller::Action;
use crate::mem::{ConstVoidPtr, MutPtr};
use crate::window::{Event, FingerId};
use crate::Environment;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

pub(crate) const TAB: [f32; 4] = [321., 112., 146., 28.];
pub(crate) const BODY: [f32; 4] = [15., 149., 432., 120.];
pub(crate) const APPLY: [f32; 4] = [314., 278., 132., 34.];
pub(crate) const ROW_TOP: f32 = 174.;
pub(crate) const ROW_HEIGHT: f32 = 27.;
pub(crate) const TAB_ID: &str = "BTN_OFFLINE_CONTENT";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct View {
    pub open: bool,
    pub focus: usize,
    pub modules: [bool; 3],
    pub status: Status,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Status {
    #[default]
    Ready,
    Loading,
    Applied,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target { Tab, Row(usize), Apply, Blocked }

#[derive(Default)]
struct Station {
    owner: u32,
    frame: u64,
    view: View,
    pending: Option<[bool; 3]>,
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
        self.view = View { open: true, status: Status::Loading, ..View::default() };
        self.closed_by_pad = None;
        echo!("[DSOfflineStation] opened store={:#x}", self.owner);
    }

    fn close(&mut self) {
        self.view = View::default();
        self.pending = None;
    }

    fn select(&mut self, target: Target) {
        if self.pending.is_some() || !matches!(self.view.status, Status::Ready | Status::Applied) {
            return;
        }
        match target {
            Target::Row(index) => {
                self.view.focus = index;
                self.view.modules[index] = !self.view.modules[index];
                self.view.status = Status::Ready;
            }
            Target::Apply => self.pending = Some(self.view.modules),
            _ => {}
        }
    }

    fn pad_action(&mut self, action: Action, now: u64) -> bool {
        // The closing edge and a confirm in the same poll belong to the same
        // page. A new press on the native store starts on a later frame.
        if !self.view.open { return self.closed_by_pad == Some(now); }
        if action == Action::Cancel {
            self.close();
            self.closed_by_pad = Some(now);
            echo!("[DSOfflineStation] pad back to native store={:#x}", self.owner);
            return true;
        }
        if self.pending.is_some() { return true; }
        let focus = self.view.focus;
        match action {
            Action::Up => self.view.focus = focus.saturating_sub(1),
            Action::Down => self.view.focus = (focus + 1).min(3),
            Action::Confirm => self.select(if focus < 3 { Target::Row(focus) } else { Target::Apply }),
            Action::Left | Action::Right if focus < 3 && matches!(self.view.status, Status::Ready | Status::Applied) => {
                self.view.modules[focus] = action == Action::Right;
                self.view.status = Status::Ready;
            }
            _ => {}
        }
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
    if !crate::frameworks::store_kit::pc_offline_preview_requested() { return None; }
    let station = STATION.lock().unwrap();
    station.available().then_some(station.view)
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
        let target = if inside(TAB, point) {
            Target::Tab
        } else if inside(APPLY, point) {
            Target::Apply
        } else if inside([BODY[0], ROW_TOP, BODY[2], 3. * ROW_HEIGHT], point) {
            Target::Row(((point.1 - ROW_TOP) / ROW_HEIGHT) as usize)
        } else {
            Target::Blocked
        };
        if down && station.available() {
            station.presses.remove(&finger);
            if station.view.open && (inside([15., 112., 299., 28.], point) || inside([30., 271., 60., 49.], point)) {
                station.close();
                return true; // The original tabs or Back get the full gesture.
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
                        station.select(target);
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
    let command = {
        let mut station = STATION.lock().unwrap();
        if station.owner != owner || !station.available() {
            station.close();
            station.owner = owner;
            echo!("[DSOfflineStation] ready store={owner:#x} player={player:#x}");
        }
        station.frame = frame();
        if !station.view.open { return; }
        if let Some(values) = station.pending.take() {
            Some(values)
        } else if station.view.status == Status::Loading {
            None
        } else {
            return;
        }
    };
    let actual = settings_access(env, player, command);
    let mut station = STATION.lock().unwrap();
    if station.owner != owner || !station.view.open { return; }
    if let Some(modules) = actual { station.view.modules = modules; }
    station.view.status = match (command, actual) {
        (None, Some(_)) => Status::Ready,
        (Some(expected), Some(actual)) if expected == actual => Status::Applied,
        _ => Status::Error,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station() -> Station {
        Station { owner: 1, view: View { open: true, ..View::default() }, ..Station::default() }
    }

    #[test]
    fn rows_only_change_draft_and_apply_freezes_that_selection() {
        let mut station = station();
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
        assert_eq!(station.pending, Some([true; 3]));
        assert_eq!(station.view.focus, 3);
    }

    #[test]
    fn back_consumes_the_remaining_actions_in_its_frame() {
        let mut station = station();
        station.pending = Some([true; 3]);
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
