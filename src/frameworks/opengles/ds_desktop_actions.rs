/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! Native 1.3.34 interactions shared with the Android b39 input policy.
//! Use guest methods only. No HUD flag, inventory or attack state writes.

use super::{ds_current_hud_player, ds_native_profile, ds_read_aim_word, ds_start_context_attack};
use super::{ConstVoidPtr, Environment, GuestFunction};
use crate::abi::CallFromHost;

fn byte(env: &Environment, object: u32, at: u32) -> Option<u8> {
    env.mem
        .get_bytes_fallible(ConstVoidPtr::from_bits(object.checked_add(at)?), 1)?
        .first()
        .copied()
}

fn field(env: &Environment, object: u32, at: u32) -> Option<u32> {
    ds_read_aim_word(env, object.checked_add(at)?)
}

fn ptr(env: &Environment, owner: u32, at: u32) -> Option<u32> {
    field(env, owner, at).filter(|p| (0x1000..=0xffff_e000).contains(p) && p & 3 == 0)
}

fn free_melee_ready(env: &Environment, hud: u32, p: u32, stomp: bool) -> bool {
    if !ds_native_profile(env).is_some_and(|profile| profile.name == "current-1.3.34")
        || field(env, p, 0) != Some(0xa7a4f8)
        || field(env, hud, 0x234) != Some(0)
        || field(env, p, 0x208) != Some(0)
        || !byte(env, hud, 0x1c4).is_some_and(|v| v & 1 == 0)
        || !byte(env, p, 0x1a4).is_some_and(|v| v & 2 == 0)
        || byte(env, p, 0x1e1) != Some(0)
        || env.framework_state.opengles.ds_aim_hold_requested
        || (!stomp && !byte(env, p, 0x519).is_some_and(|v| v != 0))
        || crate::ds_frontend_controller::capture_menu()
        || crate::ds_frontend_controller::capture_scene_dialog()
        || crate::ds_offline_station::view().is_some()
    {
        return false;
    }
    let Some(world) = ptr(env, hud, 4).filter(|&w| ptr(env, p, 0x10) == Some(w)) else {
        return false;
    };
    let model = ptr(env, p, 0x44).and_then(|m| ptr(env, m, 8));
    let body = ptr(env, p, 0x4c);
    model.and_then(|m| field(env, m, 0x150)).is_some()
        && body.and_then(|b| field(env, b, 0x18c)).is_some()
        && byte(env, p, 0x1e0).is_some_and(|v| v != 1 || ptr(env, world, 0x1c).is_some())
}

pub(super) fn melee(env: &mut Environment, hud: u32, p: u32, stomp: bool) -> Option<u32> {
    // Preserve native prompted actions on the original supported profiles.
    let prompted = byte(env, hud, if stomp { 0x1cd } else { 0x1ce })? != 0;
    if !prompted && !free_melee_ready(env, hud, p, stomp) {
        return None;
    }
    let address = ds_start_context_attack(env, p, stomp)?;
    echo!(
        "[DSpad] attack={} prompted={prompted} native_state={:?}",
        if stomp { "stomp" } else { "slash" },
        field(env, p, 0x208)
    );
    Some(address)
}

/// Run only when a distinct LB edge found no QTE, native prompt, station or
/// live action. A / keyboard interact can never reach this fallback.
pub(super) fn shoulder_fallback(env: &mut Environment) {
    let Some((hud, player)) = ds_current_hud_player(env) else {
        return;
    };
    if free_melee_ready(env, hud, player, false)
        && byte(env, hud, 0x1cd) == Some(0)
        && byte(env, hud, 0x1ce) == Some(0)
    {
        if let Some(addr) = ds_start_context_attack(env, player, false) {
            echo!(
                "[DSpad] LB fallback -> native slash {addr:#x} state={:?}",
                field(env, player, 0x208)
            );
        }
    }
}

/// Called on one fresh LT + D-pad Up edge. In gravity the usual tap and
/// weapon-five hold remain intact. In zero G the whole chord belongs to jump.
pub(super) fn consume_jump_chord(env: &mut Environment) -> bool {
    const METHOD: &str = "__ZNK10GameObject20IsInZeroGEnvironmentEv";
    const ENTRY: u32 = 0x2c74c;
    let prefix = [0xe92d40f0, 0xe28d700c, 0xe92d0d00, 0xe24dd018];
    if !ds_native_profile(env).is_some_and(|p| p.name == "current-1.3.34")
        || env
            .bins
            .first()
            .and_then(|b| b.exported_symbols.get(METHOD))
            != Some(&ENTRY)
        || !prefix
            .into_iter()
            .enumerate()
            .all(|(i, op)| ds_read_aim_word(env, ENTRY + i as u32 * 4) == Some(op))
    {
        return false;
    }
    let Some((hud, player)) = ds_current_hud_player(env) else {
        return false;
    };
    if field(env, hud, 0x234) != Some(0)
        || field(env, player, 0) != Some(0xa7a4f8)
        || ptr(env, hud, 4).is_none_or(|w| ptr(env, player, 0x10) != Some(w))
        || crate::ds_frontend_controller::capture_scene_dialog()
        || crate::ds_offline_station::view().is_some()
    {
        return false;
    }
    let zero_g: u32 =
        GuestFunction::from_addr_and_thumb_flag(ENTRY, false).call_from_host(env, (player,));
    if zero_g == 0 {
        return false;
    }
    let valid = field(env, player, 0x208) == Some(0)
        && byte(env, hud, 0x1a0) == Some(1)
        && byte(env, player, 0x1e1).is_some_and(|v| v != 0);
    env.window_mut().ds_consume_jump_chord(valid);
    true
}
