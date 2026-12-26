/* This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. */
//! Display settings shared by the desktop launcher and game runtime.

use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Original,
    Smart,
    Custom,
}

pub(crate) fn mode(value: &str) -> Mode {
    match value {
        "smart" => Mode::Smart,
        "custom" => Mode::Custom,
        _ => Mode::Original,
    }
}

pub(crate) fn parse_output(text: &str) -> Option<(u32, u32)> {
    let (width, height) = text.split_once(['x', 'X'])?;
    let width = width.trim().parse().ok()?;
    let height = height.trim().parse().ok()?;
    ((320..=8192).contains(&width) && (240..=8192).contains(&height)).then_some((width, height))
}

/// Leave room for a normal window's decorations while retaining the monitor's
/// usable width-to-height ratio.
pub(crate) fn smart_window(available: (u32, u32)) -> (u32, u32) {
    (available.0 * 9 / 10, available.1 * 9 / 10)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Canvas {
    pub(crate) points: (u32, u32),
    pub(crate) scale: NonZeroU32,
}

impl Canvas {
    pub(crate) fn from_drawable(drawable: (u32, u32), custom_scale: Option<u32>) -> Option<Self> {
        let (width, height) = drawable;
        if width == 0 || height == 0 {
            return None;
        }
        let default_scale = if width.min(height) >= 1080 { 3 } else if width.min(height) >= 640 { 2 } else { 1 };
        let scale = custom_scale.filter(|value| (1..=4).contains(value)).unwrap_or(default_scale);
        Some(Self {
            // Stock 1.3.34 uses a landscape guest rotation. Preserve the axis
            // ordering here so a narrow output can still expand vertically.
            points: (height.div_ceil(scale), width.div_ceil(scale)),
            scale: NonZeroU32::new(scale).unwrap(),
        })
    }
}

pub(crate) fn window_to_drawable(
    point: (f32, f32),
    window: (u32, u32),
    drawable: (u32, u32),
) -> (f32, f32) {
    (
        point.0 * drawable.0 as f32 / window.0.max(1) as f32,
        point.1 * drawable.1 as f32 / window.1.max(1) as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawable_and_input_use_the_same_retina_scale() {
        let canvas = Canvas::from_drawable((2160, 1440), None).unwrap();
        assert_eq!(canvas.points, (480, 720));
        assert_eq!(canvas.scale.get(), 3);
        assert_eq!(window_to_drawable((540., 360.), (1080, 720), (2160, 1440)), (1080., 720.));
    }

    #[test]
    fn narrow_window_keeps_its_output_order_and_custom_scale() {
        let canvas = Canvas::from_drawable((500, 600), Some(2)).unwrap();
        assert_eq!(canvas.points, (300, 250));
        assert_eq!(canvas.scale.get(), 2);
        assert_eq!(smart_window((2100, 900)), (1890, 810));
        assert_eq!(parse_output("500X600"), Some((500, 600)));
        assert_eq!(parse_output("0x600"), None);
    }
}
