//! Strict native frontend profiles for each reverse-mapped Dead Space binary.
//!
//! Addresses in this file are only selected after the bundle identifier and
//! CFBundleVersion match a known executable layout.  Unknown/old binaries
//! must continue through the original touch path instead of receiving calls
//! into a different build.

use crate::Environment;

/// Exact original 1.3.34 executable used by the native input and JIT paths.
#[cfg(any(target_os = "linux", target_os = "macos", all(windows, target_arch = "x86_64"), test))]
pub(crate) const ORIGINAL_1_3_34_SHA256: [u8; 32] = [
    0x47, 0x32, 0xdb, 0x25, 0x74, 0x30, 0x0a, 0x54,
    0x07, 0xb7, 0x83, 0xc7, 0x2e, 0x0c, 0xaa, 0x60,
    0x02, 0xe9, 0x61, 0x44, 0x13, 0x79, 0xcb, 0xb8,
    0x6e, 0xf5, 0x78, 0x0f, 0xa0, 0x6d, 0x36, 0xf0,
];

#[cfg(any(target_os = "linux", target_os = "macos", test))]
pub(crate) fn verified_current_134(
    bundle_id: &str,
    version: &str,
    executable_sha256: Option<[u8; 32]>,
) -> bool {
    bundle_id == "com.ea.deadspace.bv"
        && version == "1.3.34"
        && executable_sha256 == Some(ORIGINAL_1_3_34_SHA256)
}

pub(crate) fn supports_loading_input(env: &Environment) -> bool {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        verified_current_134(
            env.bundle.bundle_identifier(),
            env.bundle.bundle_version(),
            env.bins.first().and_then(|binary| binary.executable_sha256),
        )
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = env;
        cfg!(target_os = "windows")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Binary {
    Current134,
    Ipad1311,
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Legacy {
    Iphone,
    Ipad1311,
    EarlyIpad,
    World,
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub(crate) fn verified_legacy(env: &Environment) -> Option<Legacy> {
    use crate::ds_legacy_input_profile::LegacyInputProfile;
    if verified_ipad1311(env) {
        return Some(Legacy::Ipad1311);
    }
    match LegacyInputProfile::identify(
        env.bundle.bundle_identifier(),
        env.bundle.bundle_version(),
        env.bins[0].executable_sha256,
    )? {
        LegacyInputProfile::Iphone => Some(Legacy::Iphone),
        LegacyInputProfile::EarlyIpad => Some(Legacy::EarlyIpad),
        LegacyInputProfile::World => Some(Legacy::World),
    }
}

impl Binary {
    pub(crate) fn loading_wait_vptr(self) -> u32 {
        match self {
            Self::Current134 => 0x00a8_73b8,
            Self::Ipad1311 => 0x0077_d0d8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Native {
    pub get_active_rect: u32,
    pub layout_button_send_action: u32,
    pub set_selected: u32,
    pub select_difficulty: u32,
    pub survival_item_send_action: u32,
    pub chapter_item_send_action: u32,
}

const CURRENT: Native = Native {
    get_active_rect: 0x001e_0488,
    layout_button_send_action: 0x001d_0b80,
    set_selected: 0x001c_da9c,
    select_difficulty: 0x002f_c298,
    survival_item_send_action: 0x001d_66e4,
    chapter_item_send_action: 0x001d_7200,
};

const IPAD1311: Native = Native {
    get_active_rect: 0x001b_6ea0,
    layout_button_send_action: 0x001a_7a08,
    set_selected: 0x001a_4e04,
    // LayerDifficulty::SetDifficulty in the 1.3.11 layout.
    select_difficulty: 0x0018_5f7c,
    survival_item_send_action: 0x001a_d528,
    chapter_item_send_action: 0x001a_e03c,
};

pub(crate) fn identify(env: &Environment) -> Option<Binary> {
    let id = env.bundle.bundle_identifier();
    let version = env.bundle.bundle_version();
    if id == "com.ea.deadspace.bv" && version == "1.3.34" {
        Some(Binary::Current134)
    } else if id == "com.ea.deadspace.ipad.bv" && version == "1.3.11" {
        Some(Binary::Ipad1311)
    } else {
        None
    }
}

pub(crate) fn native(env: &Environment) -> Option<Native> {
    match identify(env) {
        Some(Binary::Current134) => Some(CURRENT),
        Some(Binary::Ipad1311) => Some(IPAD1311),
        None => None,
    }
}

pub(crate) fn is_current(env: &Environment) -> bool {
    identify(env) == Some(Binary::Current134)
}

pub(crate) fn is_ipad1311(env: &Environment) -> bool {
    identify(env) == Some(Binary::Ipad1311)
}

pub(crate) fn verified_ipad1311(env: &Environment) -> bool {
    const IMAGES: [[u8; 32]; 2] = [
        [0x4b, 0xe1, 0xa4, 0x81, 0xca, 0x91, 0x27, 0xdd, 0x11, 0x8a, 0x70, 0x88, 0xb2, 0x81, 0x0f, 0xb1,
         0xfd, 0x86, 0xe6, 0x92, 0x10, 0xd9, 0x52, 0xf2, 0x48, 0x33, 0x5b, 0x9a, 0x07, 0xb7, 0x97, 0xa6],
        [0xdf, 0xaf, 0x97, 0x9d, 0x07, 0x26, 0xde, 0x92, 0x5d, 0x80, 0x3c, 0x4b, 0xaa, 0x91, 0x08, 0xac,
         0xf7, 0xfd, 0xbf, 0xae, 0x22, 0x16, 0x18, 0xb1, 0x1e, 0xc1, 0xb3, 0x15, 0xe9, 0xc9, 0x30, 0x5b],
    ];
    is_ipad1311(env) && env.bins[0].executable_sha256.is_some_and(|digest| IMAGES.contains(&digest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_default_needs_the_exact_current_executable() {
        let original = Some(ORIGINAL_1_3_34_SHA256);
        assert!(verified_current_134("com.ea.deadspace.bv", "1.3.34", original));
        assert!(!verified_current_134("com.ea.deadspace.bv", "1.3.34", None));
        assert!(!verified_current_134("com.ea.deadspace.bv", "1.3.34", Some([0; 32])));
        assert!(!verified_current_134("com.ea.deadspace.bv", "1.0.1", original));
        assert!(!verified_current_134("com.ea.deadspace.ipad.bv", "1.3.11", original));
        assert!(!verified_current_134("com.ea.deadspace.ipad.bv", "1.3.34", original));
    }

    #[test]
    fn current_addresses_stay_pinned() {
        assert_eq!(CURRENT.get_active_rect, 0x001e_0488);
        assert_eq!(CURRENT.chapter_item_send_action, 0x001d_7200);
    }

    #[test]
    fn ipad_addresses_match_reverse_map() {
        assert_eq!(IPAD1311.get_active_rect, 0x001b_6ea0);
        assert_eq!(IPAD1311.set_selected, 0x001a_4e04);
        assert_eq!(IPAD1311.chapter_item_send_action, 0x001a_e03c);
    }
}
