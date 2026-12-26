//! Opt-in arbitrary-aspect experiment for the exact original Dead Space 1.3.34.
//!
//! Original behaviour (measured from the 1.3.34 ARMv7 slice, SHA-256
//! `4732db2574300a5407b783c72e0caa6002e961441379cbb86ef5780fa06d36f0`):
//!
//! * `UIScreen.bounds` is the device's portrait size (320x480 points). The app
//!   lays its EAGL view out from those bounds, so the drawable is portrait
//!   (320*2 x 480*2 = 640x960) and the *displayed* landscape frame is that
//!   image rotated by 90 degrees at present time.
//! * `GameWorld::GameWorld` (0x0001e838) derives the camera aspect from the
//!   engine's screen-size record and calls `CameraController::SetAspect`. The
//!   recorded value is the **displayed landscape** aspect (`480/320 = 1.5` on
//!   the 3:2 iPhone panel), *not* the portrait drawable ratio.
//! * `CameraController::ApplyPerspective`/`SetFOV`/`SetAspect`/`SetClip`
//!   forward `(fov, aspect, near, far)` to `m3g::Camera::SetPerspective`
//!   (0x004da734), which only stores the four parameters.
//! * `m3g::Camera::UpdateCachedProjectionTransform` (0x004da868) builds the
//!   cached projection with `m00 = cot(fov/2)/aspect`, `m11 = cot(fov/2)`;
//!   the FOV is stored in degrees (`fov * 0.5 * pi/180` is the half-angle,
//!   literal `0x3c0efa35` = pi/360). `CameraController::ScreenToWorldSpace`
//!   inverts that same cached matrix, so the culling frustum
//!   (`Frustum::Frustum`, 0x001a13e4) and touch/picking rays follow the
//!   projection automatically.
//!
//! Because `aspect` is the displayed landscape ratio, the original projection
//! already implements the accepted wide-screen policy: when the displayed
//! aspect grows beyond 3:2, `m11` (displayed vertical FOV) is unchanged and
//! `m00 = m11/aspect` shrinks, exposing more to the sides. In other words, a
//! wider-than-3:2 drawable needs no guest patch at all once the guest really
//! reports the larger extent.
//!
//! A narrower-than-3:2 drawable (4:3, Duo-class folded windows, ...) is the
//! case that needs help: the original keeps the displayed horizontal FOV and
//! shrinks the displayed vertical extent, while the accepted policy is to keep
//! the displayed horizontal FOV and extend the top/bottom. Widening the stored
//! `fov` by `2*atan(tan(fov/2) * 1.5 / aspect)` keeps
//! `m00 = cot(fov/2)/aspect` at its 3:2 value (fixed displayed horizontal FOV)
//! while growing `m11` proportionally (extend top/bottom).
//!
//! This hook is opt-in (`TOUCHHLE_DS_ARBITRARY_ASPECT=1`), requires
//! `--screen-size=WxH` (portrait points, the requested effective drawable),
//! and only arms for `com.ea.deadspace.bv` version 1.3.34 after the exact
//! original exported entry point and every original instruction word match.
//! All other bundles and the default path are untouched.
use crate::{
    cpu::Cpu,
    ds_aspect_policy::{display_aspect, fov_degrees_for_display, DEAD_SPACE_BASE_ASPECT},
    mem::{ConstVoidPtr, MutPtr},
    Environment,
};

const ENTRY: u32 = 0x004d_a734;
/// `stm sb, {r1, r2, r3}` - the moment fov/aspect/near are written to the
/// camera. Breaking here means the two preceding instructions (the far-plane
/// store) have already run, and only GPRs plus guest memory are needed to
/// replay the store.
const SITE: u32 = 0x004d_a744;
const STORE: u32 = 0xe889_000e;
const BKPT: u32 = 0xe120_0070;

/// Complete original `m3g::Camera::SetPerspective(float,float,float,float)`:
///   vldr s0,[sp] ; add sb,r0,#0x16c ; mov ip,#0x32 ; vstr s0,[r0,#0x178]
///   stm sb,{r1,r2,r3} ; mov r2,#0 ; str ip,[r0,#0x168] ; strb r2,[r0,#0x1d0]
///   vorr d0,d0,d0 ; bx lr
const EXPECTED: &[u32] = &[
    0xed9d_0a00,
    0xe280_9f5b,
    0xe3a0_c032,
    0xed80_0a5e,
    STORE,
    0xe3a0_2000,
    0xe580_c168,
    0xe5c0_21d0,
    0xf220_0110,
    0xe12f_ff1e,
];

const SYMBOL: &str = "__ZN3m3g6Camera14SetPerspectiveEffff";
/// Displayed landscape aspect of the original 3:2 iPhone panel (480/320).
const BASE_ASPECT: f32 = DEAD_SPACE_BASE_ASPECT;
/// The app computes the aspect from integer display extents, so allow for the
/// one-pixel rounding of odd portrait sizes.
const ASPECT_TOLERANCE: f32 = 0.01;
// Original BL instructions in CameraController ApplyPerspective, SetFOV,
// SetAspect and SetClip that call m3g::Camera::SetPerspective.
const CAMERA_CONTROLLER_CALLS: [(u32, u32); 4] = [
    (0x0007_a41c, 0xeb11_80c4),
    (0x0007_a458, 0xeb11_80b5),
    (0x0007_a494, 0xeb11_80a6),
    (0x0007_a4d0, 0xeb11_8097),
];

#[derive(Default)]
pub(crate) struct State {
    armed: bool,
    site: u32,
    display_aspect: f32,
    guest_size: (u32, u32),
    corrected: u64,
    unchanged: u64,
}

/// True only after `prime` has verified the exact original 1.3.34 entry point
/// and every instruction word. The host-side `UIScreen`/scale hooks consult
/// this, not the raw opt-in, so another IPA can never be resized just because
/// an inherited environment still carries the switch.
static ARMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn armed() -> bool {
    ARMED.load(std::sync::atomic::Ordering::Relaxed)
}

/// The requested effective portrait extent (logical points). This is the same
/// value `--screen-size=` parses into `Options::host_screen_size`, which is
/// already normalised to (short, long). The extent is the pre-rotation guest
/// size; the visible landscape aspect is derived from it at presentation.
pub(crate) fn requested_screen(env: &Environment) -> Option<(u32, u32)> {
    if armed() {
        env.options.host_screen_size
    } else {
        None
    }
}

fn word(env: &Environment, at: u32) -> Option<u32> {
    Some(u32::from_le_bytes(
        env.mem
            .get_bytes_fallible(ConstVoidPtr::from_bits(at), 4)?
            .try_into()
            .ok()?,
    ))
}

fn matches(env: &Environment, entry: Option<u32>) -> bool {
    entry == Some(ENTRY)
        && EXPECTED
            .iter()
            .enumerate()
            .all(|(i, value)| word(env, ENTRY + i as u32 * 4) == Some(*value))
}

pub(crate) fn prime(env: &mut Environment) {
    if !env.options.desktop_r7 {
        return;
    }
    if env.bundle.bundle_identifier() != "com.ea.deadspace.bv"
        || env.bundle.bundle_version() != "1.3.34"
    {
        echo!("[DSaspect] opt-in set but bundle is not the exact original 1.3.34; unchanged");
        return;
    }
    let Some((width, height)) = env.options.host_screen_size else {
        echo!("[DSaspect] opt-in requires --screen-size=WxH (before rotation); unchanged");
        return;
    };
    if width == 0 || height == 0 {
        echo!(
            "[DSaspect] --screen-size={}x{} has a zero extent; unchanged",
            width,
            height
        );
        return;
    }
    let entry = env.bins[0].exported_symbols.get(SYMBOL).copied();
    if !matches(env, entry) {
        echo!("[DSaspect] unknown original SetPerspective; unchanged");
        return;
    }
    if width > height
        && !CAMERA_CONTROLLER_CALLS
            .iter()
            .all(|&(address, instruction)| word(env, address) == Some(instruction))
    {
        echo!("[DSaspect] unknown original camera controller; tall viewport unchanged");
        return;
    }
    env.mem.write(MutPtr::<u32>::from_bits(SITE), BKPT);
    env.cpu.invalidate_cache_range(SITE, 4);
    let state = &mut env.framework_state.opengles.ds_arbitrary_aspect;
    state.armed = true;
    ARMED.store(true, std::sync::atomic::Ordering::Relaxed);
    state.site = SITE;
    state.guest_size = (width, height);
    // Landscape presentation swaps the guest extent's two axes, even when
    // the displayed viewport is narrower than it is tall.
    state.display_aspect = display_aspect(height, width).unwrap_or(BASE_ASPECT);
    let scale = env.options.scale_hack.get();
    let drawable = (width * scale, height * scale);
    echo!(
        "[DSaspect] armed: guest={}x{} points drawable={}x{} pixels display_aspect={:.5} base={:.5}",
        width,
        height,
        drawable.0,
        drawable.1,
        state.display_aspect,
        BASE_ASPECT
    );
}

pub(crate) fn handle_breakpoint(env: &mut Environment) -> bool {
    let (site, display_aspect) = {
        let state = &env.framework_state.opengles.ds_arbitrary_aspect;
        if !state.armed || env.cpu.regs()[Cpu::PC] != state.site {
            return false;
        }
        (state.site, state.display_aspect)
    };
    let regs = *env.cpu.regs();
    let original_fov_bits = regs[1];
    let aspect = f32::from_bits(regs[2]);
    let fov = f32::from_bits(original_fov_bits);

    // The app stores fov/aspect/near at [sb], [sb+4], [sb+8]. Never touch
    // anything if the original register/address relationship does not hold.
    let base = regs[9];
    let expected_base = regs[0].wrapping_add(0x16c);
    let mut stored_fov = original_fov_bits;
    let mut stored_aspect = regs[2];
    let mut corrected = false;
    if base == expected_base && aspect.is_finite() {
        // The controller orders its screen dimensions largest-first. Correct
        // that reciprocal only on its verified gameplay camera call sites.
        let is_reciprocal = display_aspect < 1.0
            && CAMERA_CONTROLLER_CALLS
                .iter()
                .any(|&(address, _)| regs[Cpu::LR] == address + 4)
            && (aspect - display_aspect.recip()).abs() <= ASPECT_TOLERANCE;
        let effective_aspect = if is_reciprocal { display_aspect } else { aspect };
        if (effective_aspect - display_aspect).abs() <= ASPECT_TOLERANCE {
            if let Some(widened) = fov_degrees_for_display(fov, BASE_ASPECT, effective_aspect) {
                stored_fov = widened.to_bits();
                stored_aspect = effective_aspect.to_bits();
                corrected = true;
            }
        }
    }

    // Replay `stm sb, {r1, r2, r3}`. r1 is restored afterwards so the
    // function's observable register state stays exactly as the original.
    env.mem.write(MutPtr::<u32>::from_bits(base), stored_fov);
    env.mem.write(MutPtr::<u32>::from_bits(base + 4), stored_aspect);
    env.mem.write(MutPtr::<u32>::from_bits(base + 8), regs[3]);
    env.cpu.regs_mut()[Cpu::PC] = site + 4;

    let state = &mut env.framework_state.opengles.ds_arbitrary_aspect;
    if corrected {
        state.corrected = state.corrected.saturating_add(1);
        if state.corrected == 1 || state.corrected % 1000 == 0 {
            echo!(
                "[DSaspect] fov corrected #{}: fov {:.3}->{:.3} deg aspect={:.5}->{:.5} guest={}x{}",
                state.corrected,
                fov,
                f32::from_bits(stored_fov),
                aspect,
                f32::from_bits(stored_aspect),
                state.guest_size.0,
                state.guest_size.1
            );
        }
    } else {
        state.unchanged = state.unchanged.saturating_add(1);
        if state.unchanged <= 5 {
            echo!(
                "[DSaspect] SetPerspective #{} kept: fov={:.4} aspect={:.5} expected={:.5}",
                state.unchanged,
                fov,
                aspect,
                display_aspect
            );
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_original_function_required() {
        let words: std::collections::HashMap<u32, u32> = EXPECTED
            .iter()
            .enumerate()
            .map(|(i, w)| (ENTRY + i as u32 * 4, *w))
            .collect();
        assert!(EXPECTED
            .iter()
            .enumerate()
            .all(|(i, v)| words.get(&(ENTRY + i as u32 * 4)) == Some(v)));
        for i in 0..EXPECTED.len() {
            let mut damaged = words.clone();
            let at = ENTRY + i as u32 * 4;
            damaged.insert(at, words[&at] ^ 1);
            assert!(!EXPECTED
                .iter()
                .enumerate()
                .all(|(j, v)| damaged.get(&(ENTRY + j as u32 * 4)) == Some(v)));
        }
        assert_eq!(EXPECTED[((SITE - ENTRY) / 4) as usize], STORE);
    }

}
