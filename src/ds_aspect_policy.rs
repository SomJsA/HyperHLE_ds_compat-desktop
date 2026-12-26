//! Platform-agnostic arbitrary-aspect / field-of-view policy.
//!
//! This module is intentionally free of platform APIs. Windows consumes it
//! today through the opt-in Dead Space 1.3.34 experiment; iOS and Android are
//! expected to call the same functions with their real effective game viewport
//! instead of growing a second formula.
//!
//! Contract:
//!
//! * The only geometric input is the **effective game viewport** in pixels,
//!   i.e. the drawable rectangle after subtracting any platform-reported
//!   safe-area obstruction (notch, fold crease, system bars). Callers must not
//!   pass device names, aspect buckets or logical point sizes; the policy is a
//!   continuous function of the actual aspect ratio.
//! * `base_aspect` is the aspect of the original art. For Dead Space 1.3.34 the
//!   original panel is 3:2 (`480x320` landscape; `DEAD_SPACE_BASE_ASPECT`).
//! * At or wider than `base_aspect`, keep the displayed vertical FOV. A
//!   standard `fov`/`aspect` perspective already does this (`m11` is constant
//!   and `m00` shrinks with the aspect), so the effective FOV is unchanged.
//! * Narrower than `base_aspect` (4:3, square, folded or split windows), keep
//!   the displayed horizontal FOV by widening the vertical FOV:
//!   `2*atan(tan(fov/2) * base/aspect)`. The extra world is shown above and
//!   below, so nothing is cropped horizontally.
//! * Integer render scale only changes pixel density. It must not enter this
//!   function: if a device reduces the internal pixel size for GPU capacity,
//!   pass the same aspect (or an exactly proportional rect) and keep the input
//!   mapping in the same coordinate space.
//!
//! What platforms own:
//!
//! * the real drawable / renderbuffer and its live recreation on resize,
//!   orientation change, split view or fold;
//! * the safe-area insets reported by the system and the resulting effective
//!   viewport rect (this policy then sees only that rect);
//! * mapping window/触摸 coordinates into the guest viewport (the existing
//!   `Window::viewport()`/`rotation_matrix()` path on Windows);
//! * HUD placement inside the safe rect. Content may draw to the continuous
//!   physical edge, but buttons/text/hit regions must stay out of system
//!   obstructions.
//!
//! The formulas are continuous around `base_aspect`, so live resize and split
//! view need no special-casing.

/// Original Dead Space 1.3.34 panel: 480x320 landscape = 3:2.
pub(crate) const DEAD_SPACE_BASE_ASPECT: f32 = 1.5;

/// Aspect ratio of an effective viewport rectangle. `None` for degenerate,
/// non-finite or non-positive extents (the caller must keep the original path).
pub(crate) fn display_aspect(width: u32, height: u32) -> Option<f32> {
    if width == 0 || height == 0 {
        return None;
    }
    let aspect = width as f32 / height as f32;
    aspect.is_finite().then_some(aspect)
}

/// The vertical FOV the projection should use for this displayed aspect.
///
/// Returns `None` when the original FOV must be kept (display at or wider than
/// `base_aspect`, or invalid input). Returns `Some(widened)` only for displays
/// narrower than `base_aspect`, where the original would otherwise shrink the
/// displayed vertical range.
///
/// `original_fov_deg` is in degrees, matching the original camera storage; the
/// caller converts to whatever unit its projection API wants.
pub(crate) fn fov_degrees_for_display(
    original_fov_deg: f32,
    base_aspect: f32,
    display_aspect: f32,
) -> Option<f32> {
    if !original_fov_deg.is_finite()
        || original_fov_deg <= 0.0
        || !base_aspect.is_finite()
        || base_aspect <= 0.0
        || !display_aspect.is_finite()
        || display_aspect <= 0.0
    {
        return None;
    }
    if display_aspect >= base_aspect - 0.0005 {
        return None;
    }
    let tan_half = (original_fov_deg.to_radians() * 0.5).tan();
    if !tan_half.is_finite() || tan_half <= 0.0 {
        return None;
    }
    let widened = 2.0 * (tan_half * (base_aspect / display_aspect)).atan().to_degrees();
    if widened.is_finite() && widened > original_fov_deg && widened < 170.0 {
        Some(widened)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m00(fov_deg: f32, aspect: f32) -> f32 {
        (fov_deg.to_radians() * 0.5).tan().recip() / aspect
    }

    fn m11(fov_deg: f32) -> f32 {
        (fov_deg.to_radians() * 0.5).tan().recip()
    }

    #[test]
    fn wide_displays_keep_the_original_fov() {
        for aspect in [1.5, 1.6, 1.7778, 1.95, 2.0, 2.2222, 2.3333] {
            assert!(
                fov_degrees_for_display(55.0, DEAD_SPACE_BASE_ASPECT, aspect).is_none(),
                "{aspect}"
            );
        }
    }

    #[test]
    fn narrow_displays_preserve_horizontal_fov_and_extend_vertically() {
        for aspect in [1.4549, 1.4, 4.0 / 3.0, 1.25, 1.0, 0.75] {
            let widened = fov_degrees_for_display(55.0, DEAD_SPACE_BASE_ASPECT, aspect)
                .expect("narrow display must be corrected");
            assert!(widened > 55.0, "{aspect}: {widened}");
            // displayed horizontal FOV (m00) is fixed at its 3:2 value ...
            assert!((m00(widened, aspect) - m00(55.0, DEAD_SPACE_BASE_ASPECT)).abs() < 1e-4);
            // ... the displayed vertical extent grows by base/aspect, so
            // cot(fov/2) = m11 shrinks by aspect/base.
            assert!(
                (m11(widened) - m11(55.0) * aspect / DEAD_SPACE_BASE_ASPECT).abs() < 1e-4,
                "{aspect}"
            );
        }
    }

    #[test]
    fn policy_is_continuous_around_the_base_aspect() {
        let base = DEAD_SPACE_BASE_ASPECT;
        // Approaching the base from below, the widening tends to the original
        // FOV monotonically. The residual is the true mathematical difference
        // (first-order slope ~31.3 deg per unit aspect), not test noise.
        let mut previous = f32::INFINITY;
        for eps in [0.02f32, 0.01, 0.005, 0.002, 0.001] {
            let widened = fov_degrees_for_display(55.0, base, base - eps).unwrap();
            let delta = widened - 55.0;
            assert!(delta > 0.0, "eps={eps} delta={delta}");
            assert!(delta < previous, "eps={eps} delta={delta} previous={previous}");
            let slope = delta / eps;
            assert!((25.0..40.0).contains(&slope), "eps={eps} slope={slope}");
            previous = delta;
        }
        // Exactly at the base the original is kept; the limit equals it.
        assert!(fov_degrees_for_display(55.0, base, base).is_none());
        // Just above the base, also unchanged.
        assert!(fov_degrees_for_display(55.0, base, base + 0.002).is_none());
    }

    #[test]
    fn square_and_degenerate_inputs() {
        // A square (folded / split) window takes the narrow branch.
        let square = fov_degrees_for_display(55.0, DEAD_SPACE_BASE_ASPECT, 1.0).unwrap();
        assert!(square > 55.0);
        assert_eq!(display_aspect(640, 640), Some(1.0));
        assert_eq!(display_aspect(0, 640), None);
        assert_eq!(display_aspect(640, 0), None);
        for (fov, aspect) in [
            (f32::NAN, 1.0),
            (f32::INFINITY, 1.0),
            (0.0, 1.0),
            (-1.0, 1.0),
            (55.0, 0.0),
            (55.0, f32::NAN),
            (55.0, -0.5),
        ] {
            assert!(fov_degrees_for_display(fov, DEAD_SPACE_BASE_ASPECT, aspect).is_none());
        }
    }
}
