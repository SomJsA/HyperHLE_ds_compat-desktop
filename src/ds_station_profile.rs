//! Windows store and workbench methods for the original ARMv7 binaries.
//! Each legacy entry is selected by the hash of the loaded executable slice.
use crate::Environment;

#[derive(Clone, Copy)]
pub(crate) struct Actor {
    pub vptr: u32,
    pub predicate: (u32, u32),
    pub interact: u32,
}

pub(crate) struct Layout {
    pub store: Actor,
    pub bench: Actor,
    pub player: u32,
    pub store_slot: u32,
    pub enemies_active: u32,
    pub popup: u32,
    pub popup_animating: u32,
    pub active_rect: u32,
    pub window_rect: u32,
    pub action_slot: u32,
    pub button_action: u32,
    pub set_enabled: u32,
    pub set_selected: u32,
    pub is_selected: u32,
    pub store_window: u32,
    pub store_panel: u32,
    pub store_tabs: u32,
    pub store_row: u32,
    pub bench_window: u32,
    pub bench_panel: u32,
    pub bench_row: u32,
    pub bench_grid: u32,
    pub bench_node: u32,
    pub bench_row_width: u32,
    pub bench_pre_interact: u32,
    pub row_selection: RowSelection,
    pub extent: [f32; 2],
}

#[derive(Clone, Copy)]
pub(crate) enum RowSelection {
    Panels { store: u32, bench: u32 },
    Legacy { store_item: u32 },
}

pub(crate) static CURRENT: Layout = Layout {
    store: Actor { vptr: 0x00a7_b648, predicate: (0x0009_165c, 0xe92d_40f0), interact: 0x0009_2f84 },
    bench: Actor { vptr: 0x00a7_b828, predicate: (0x000b_5b84, 0xe92d_4090), interact: 0x000b_58fc },
    player: 0x00a7_a4f8, store_slot: 0x528, enemies_active: 0x0000_dd18,
    popup: 0x00a8_9128, popup_animating: 0x002b_eb8c,
    active_rect: 0x001e_0488, window_rect: 0x001d_f74c,
    action_slot: 0x2c, button_action: 0x001d_0b80, set_enabled: 0x001c_d994,
    set_selected: 0x001c_da9c, is_selected: 0x001c_d9f4,
    store_window: 0x00a8_8468, store_panel: 0x00a8_8588, store_tabs: 0x00a8_84a8, store_row: 0x00a8_8538,
    bench_window: 0x00a6_5908, bench_panel: 0x00a8_85d8, bench_row: 0x00a8_8628,
    bench_grid: 0x00a8_8678, bench_node: 0x00a8_86b8,
    bench_row_width: 0x002a_5394, bench_pre_interact: 0x002a_0ab0,
    row_selection: RowSelection::Panels { store: 0x0029_88ec, bench: 0x002a_5ce8 },
    extent: [480., 320.],
};

#[cfg(all(windows, target_arch = "x86_64"))]
static IPHONE: Layout = Layout {
    store: Actor { vptr: 0x0075_9458, predicate: (0x0008_6e58, 0xe92d_40f0), interact: 0x0008_844c },
    bench: Actor { vptr: 0x0075_9638, predicate: (0x000a_a59c, 0xe92d_4090), interact: 0x000a_a314 },
    player: 0x0075_8308, store_slot: 0x528, enemies_active: 0x0000_c664,
    popup: 0x0076_6c98, popup_animating: 0x0029_1684,
    active_rect: 0x001c_0ed8, window_rect: 0x001c_0560,
    action_slot: 0x2c, button_action: 0x001b_1a40, set_enabled: 0x001a_ed34,
    set_selected: 0x001a_ee3c, is_selected: 0x001a_ed94,
    store_window: 0x0076_6058, store_panel: 0x0076_6178, store_tabs: 0x0076_6098, store_row: 0x0076_6128,
    bench_window: 0x0074_61b8, bench_panel: 0x0076_61c8, bench_row: 0x0076_6218,
    bench_grid: 0x0076_6268, bench_node: 0x0076_62a8,
    bench_row_width: 0x0027_c1bc, bench_pre_interact: 0x0027_82f4,
    row_selection: RowSelection::Legacy { store_item: 0x0026_b8f0 },
    extent: [480., 320.],
};

#[cfg(all(windows, target_arch = "x86_64"))]
static IPAD1311: Layout = Layout {
    store: Actor { vptr: 0x0077_1478, predicate: (0x0007_e954, 0xe92d_40f0), interact: 0x0007_ff48 },
    bench: Actor { vptr: 0x0077_1658, predicate: (0x000a_2098, 0xe92d_4090), interact: 0x000a_1e10 },
    player: 0x0077_0328, store_slot: 0x528, enemies_active: 0x0000_3be0,
    popup: 0x0077_edb8, popup_animating: 0x0029_22b0,
    active_rect: 0x001b_6ea0, window_rect: 0x001b_6528,
    action_slot: 0x2c, button_action: 0x001a_7a08, set_enabled: 0x001a_4cfc,
    set_selected: 0x001a_4e04, is_selected: 0x001a_4d5c,
    store_window: 0x0077_e178, store_panel: 0x0077_e298, store_tabs: 0x0077_e1b8, store_row: 0x0077_e248,
    bench_window: 0x0075_e268, bench_panel: 0x0077_e2e8, bench_row: 0x0077_e338,
    bench_grid: 0x0077_e388, bench_node: 0x0077_e3c8,
    bench_row_width: 0x0027_cdf4, bench_pre_interact: 0x0027_8f2c,
    row_selection: RowSelection::Legacy { store_item: 0x0026_c528 },
    extent: [1024., 768.],
};

#[cfg(all(windows, target_arch = "x86_64"))]
static EARLY_IPAD: Layout = Layout {
    store: Actor { vptr: 0x007a_4ff0, predicate: (0x000b_c6e0, 0xe92d_40b0), interact: 0x000c_10d0 },
    bench: Actor { vptr: 0x007a_52d4, predicate: (0x000c_2db0, 0xe92d_4090), interact: 0x000c_b360 },
    player: 0x007a_38ec, store_slot: 0x528, enemies_active: 0x0000_457c,
    popup: 0x007b_43a8, popup_animating: 0x0035_f7b0,
    active_rect: 0x0022_8580, window_rect: 0x0022_8030,
    action_slot: 0x2c, button_action: 0x0022_cba0, set_enabled: 0x0022_7a10,
    set_selected: 0x0023_0710, is_selected: 0x0022_7aa0,
    store_window: 0x007b_34d0, store_panel: 0x007b_3438, store_tabs: 0x007b_34a4, store_row: 0x007b_3400,
    bench_window: 0x007b_37c8, bench_panel: 0x007b_3710, bench_row: 0x007b_36d8,
    bench_grid: 0x007b_36ac, bench_node: 0x007b_3674,
    bench_row_width: 0x0033_dab0, bench_pre_interact: 0x0034_3340,
    row_selection: RowSelection::Legacy { store_item: 0x0033_0ab0 },
    extent: [1024., 768.],
};

#[cfg(all(windows, target_arch = "x86_64"))]
static WORLD: Layout = Layout {
    store: Actor { vptr: 0x006e_1be8, predicate: (0x000d_5680, 0xe92d_40b0), interact: 0x000d_9d10 },
    bench: Actor { vptr: 0x006e_1ecc, predicate: (0x000d_b630, 0xe92d_4090), interact: 0x000e_3d40 },
    player: 0x006e_068c, store_slot: 0x508, enemies_active: 0x0002_fa40,
    popup: 0x006f_02e4, popup_animating: 0x0030_0e90,
    active_rect: 0x0021_0b90, window_rect: 0x0021_06a0,
    action_slot: 0x28, button_action: 0x0021_34a0, set_enabled: 0x0021_03f0,
    set_selected: 0x0021_67b0, is_selected: 0x0021_0430,
    store_window: 0x006e_f43c, store_panel: 0x006e_f3b0, store_tabs: 0x006e_f414, store_row: 0x006e_f37c,
    bench_window: 0x006e_f718, bench_panel: 0x006e_f664, bench_row: 0x006e_f630,
    bench_grid: 0x006e_f608, bench_node: 0x006e_f5d4,
    bench_row_width: 0x002e_0470, bench_pre_interact: 0x002e_5ca0,
    row_selection: RowSelection::Legacy { store_item: 0x002d_3900 },
    extent: [480., 320.],
};

impl Layout {
    pub(crate) fn identify(env: &Environment) -> Option<&'static Self> {
        if crate::ds_frontend_profile::is_current(env) {
            return Some(&CURRENT);
        }
        #[cfg(all(windows, target_arch = "x86_64"))]
        {
            use crate::ds_frontend_profile::{verified_legacy, Legacy};
            Some(match verified_legacy(env)? {
                Legacy::Iphone => &IPHONE,
                Legacy::Ipad1311 => &IPAD1311,
                Legacy::EarlyIpad => &EARLY_IPAD,
                Legacy::World => &WORLD,
            })
        }
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        None
    }

    pub(crate) fn legacy(&self) -> bool {
        matches!(self.row_selection, RowSelection::Legacy { .. })
    }
}
