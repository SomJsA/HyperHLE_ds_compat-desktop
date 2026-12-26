/* This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. */
//! Install the visual and input clip together with the matching native page stride.
use super::ds_settings_language::checksum;
use super::{EmbeddedFile, FileLocation, FsNode};
use crate::ds_chapter_paging::{self, Page};
use sha2::{Digest, Sha256};
use std::io::Read;
const MEMBER: &str = "published/layoutdata/layouts.xml.sb";
const ORIGINAL_SHA: &str = "11a7e8d5f82071a0132baf0675fffcf113d0711c52fb0a45aa8eeddef9a0b0b9";
const DATA: std::ops::Range<usize> = 0x2a18..0x26944;
const CHECKSUM: std::ops::Range<usize> = DATA.start - 4..DATA.start;

// 1.3.34's front-end and pause Options screens each have two layouts.
// Their header and footer already track the screen. The three pages inside
// VSCROLLER use local, 480-point slots. Move only the parent, preserving the
// clip's local origin and the same native coordinates for drawing and touches.
const OPTIONS_PANES: [usize; 4] = [0x1d350, 0x1d454, 0x1dd28, 0x1de2c];

fn options_pane(width: u32, height: u32) -> Option<[f32; 8]> {
    if !(480..=8192).contains(&width) || !(320..=8192).contains(&height)
        || (width, height) == (480, 320)
    {
        return None;
    }
    // Match the header's half-pixel rounding for odd canvas sizes.
    let dx = (width - 480).div_ceil(2) as f32;
    let dy = (height - 320).div_ceil(2) as f32;
    Some([1. + dx, 55. + dy, 0., 0., 481. + dx, 241. + dy, 0., 0.])
}

fn center_options(bytes: &mut [u8], width: u32, height: u32) {
    if let Some(rect) = options_pane(width, height) {
        write_vertices(bytes, &OPTIONS_PANES.map(|offset| (offset, rect)));
    }
}

#[cfg(test)]
mod options_tests {
    use super::*;

    #[test]
    fn original_and_unsupported_canvases_remain_untouched() {
        for (w, h) in [(480, 320), (375, 667), (0, 0), (960, 319), (u32::MAX, 720)] {
            assert_eq!(options_pane(w, h), None);
        }
    }

    #[test]
    fn options_shift_as_one_parent_not_three_independent_pages() {
        for (w, h, x, y) in [
            (747, 320, 134., 0.), (569, 320, 45., 0.), (640, 360, 80., 20.),
            (1138, 320, 329., 0.), (951, 669, 236., 175.),
        ] {
            let r = options_pane(w, h).unwrap();
            assert_eq!((r[0], r[1]), (x + 1., y + 55.));
            assert_eq!((r[4] - r[0], r[5] - r[1]), (480., 186.));
        }
    }

    #[test]
    fn no_edits_to_adjacent_local_clips_or_page_content() {
        let mut bytes = vec![0xa5; DATA.end];
        center_options(&mut bytes, 747, 320);
        for &at in &OPTIONS_PANES {
            assert_eq!(bytes[at..at + 4], 135f32.to_le_bytes());
            bytes[at..at + 32].fill(0xa5);
        }
        assert!(bytes.iter().all(|&x| x == 0xa5));
    }
}

fn write_chapter_page(bytes: &mut [u8], width: u32, page: Page) {
    let left = page.left as f32;
    let right = left + page.stride() as f32;
    let top = page.top as f32;
    let title_left = (left - 52.).max(8.);
    let title_right = (right + 52.).min(width as f32 - 8.);
    // SCROLL_WINDOW is read while Init constructs the input receiver. Draw and
    // OnEvent both use GetWindowRect, so they must see this same rectangle.
    write_vertices(
        bytes,
        &[
            (0x2437c, [left, top, 0., 0., right, top + 157., 0., 0.]),
            (
                0x2432c,
                [
                    title_left,
                    top - 38.,
                    0.,
                    0.,
                    title_right,
                    top + 184.,
                    0.,
                    0.,
                ],
            ),
            (0x244f8, [-1., top - 85., 0., 0., 1., top + 237., 1., 0.]),
            (0x245e8, [17., top + 38., 0., 0., 52., top + 63., 0., 0.]),
            (0x24610, [-52., top + 38., 1., 0., -17., top + 63., 1., 0.]),
        ],
    );
}

fn write_vertices(bytes: &mut [u8], replacements: &[(usize, [f32; 8])]) {
    for (offset, vertices) in replacements {
        for (index, coordinate) in vertices.iter().enumerate() {
            let at = offset + index * 4;
            bytes[at..at + 4].copy_from_slice(&coordinate.to_le_bytes());
        }
    }
}

pub(crate) fn prime(env: &mut crate::Environment) {
    let Some((a, b)) = crate::ds_arbitrary_aspect::requested_screen(env) else {
        return;
    };
    let points = (a.max(b), a.min(b));
    let Some(page) = ds_chapter_paging::verified_page(env, points) else {
        return;
    };
    let Some((FsNode::Directory { children, .. }, name)) =
        env.fs.lookup_parent_node(env.bundle.bundle_path())
    else {
        return;
    };
    let Some(mut node) = children.get_mut(&name) else {
        return;
    };
    for part in MEMBER.split('/') {
        let FsNode::Directory { children, .. } = node else {
            return;
        };
        let Some(child) = children.get_mut(part) else {
            return;
        };
        node = child;
    }
    let FsNode::File {
        location,
        writeable: false,
    } = node
    else {
        return;
    };
    let mut bytes = Vec::new();
    let limit = 1024 * 1024;
    let result = match location {
        FileLocation::Path(path) => {
            std::fs::File::open(path).and_then(|f| f.take(limit).read_to_end(&mut bytes))
        }
        FileLocation::IpaFileRef(file) => file.open().take(limit).read_to_end(&mut bytes),
        _ => return,
    };
    if result.is_err() || format!("{:x}", Sha256::digest(&bytes)) != ORIGINAL_SHA {
        log!("[DSchapter-page] unknown layout; keeping native layout and stride");
        return;
    }
    write_chapter_page(&mut bytes, points.0, page);
    center_options(&mut bytes, points.0, points.1);
    let hash = checksum(&bytes[DATA]);
    bytes[CHECKSUM].copy_from_slice(&hash.to_le_bytes());
    *location = FileLocation::EmbeddedFile(EmbeddedFile::Owned(bytes.into()));
    ds_chapter_paging::arm(env, page);
}
