//! Verified ARM draw and event sites. Hosts only replace presentation; native
//! initializers, timers, game input, and save state still run.
use crate::abi::{CallFromHost, GuestFunction};
use crate::ds_chapter_overlay::word;
use crate::{cpu::Cpu, Environment};

pub(crate) const NOP: u32 = 0xe1a0_0000;
pub(crate) const BREAKPOINT: u32 = 0xe120_0070;

#[derive(Clone, Copy)]
pub(crate) struct Site {
    pub address: u32,
    pub original: u32,
    pub replacement: u32,
}

impl Site {
    pub(crate) const fn new(address: u32, original: u32, replacement: u32) -> Self {
        Self { address, original, replacement }
    }

    pub(crate) const fn draw(address: u32, original: u32) -> Self {
        Self::new(address, original, NOP)
    }

    const fn skip(address: u32, original: u32) -> Self {
        Self::new(address, original, (original & 0x0fff_ffff) | 0xe000_0000)
    }

    pub(crate) fn matches(self, env: &Environment, replaced: bool) -> bool {
        word(env, self.address) == Some(self.instruction(replaced))
    }

    pub(crate) fn instruction(self, replaced: bool) -> u32 {
        if replaced { self.replacement } else { self.original }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct EventDraw {
    pub call: u32,
    pub branch: u32,
    pub draw: Site,
}

impl EventDraw {
    const fn new(call: u32, branch: u32, draw: u32, original: u32) -> Self {
        Self { call, branch, draw: Site::draw(draw, original) }
    }

    pub(crate) fn verified(self, env: &Environment) -> bool {
        word(env, self.call) == Some(self.branch) && self.draw.matches(env, false)
    }

    pub(crate) fn target(self) -> u32 {
        let offset = ((self.branch << 8) as i32) >> 6;
        self.call.wrapping_add(8).wrapping_add(offset as u32)
    }

    pub(crate) fn replay(self, env: &mut Environment) {
        env.cpu.regs_mut()[Cpu::LR] = self.call + 4;
        env.cpu.regs_mut()[Cpu::PC] = self.target();
    }
}

pub(crate) struct Profile {
    pub name: &'static str,
    getter: u32,
    getter_arguments: [u32; 4],
    pub chapter: EventDraw,
    pub objective: EventDraw,
    pub tutorial: Site,
    pub subtitles: [Site; 2],
}

pub(crate) static CURRENT: Profile = Profile {
    name: "1.3.34",
    getter: 0x0003_0474,
    getter_arguments: [0xe1a0_700d, 0xebff_6c81, 0xebff_4da5, 0xe280_0e25],
    chapter: EventDraw::new(0x0024_15c4, 0xebfd_2736, 0x002f_6b2c, 0xebff_2990),
    objective: EventDraw::new(0x0018_b284, 0xeb05_b391, 0x002f_8f00, 0xebff_209b),
    tutorial: Site::draw(0x002d_6350, 0xebff_ab87),
    subtitles: [Site::skip(0x0018_9d64, 0x0a00_0008), Site::skip(0x0018_a1f8, 0x0a00_0033)],
};

#[cfg(all(windows, target_arch = "x86_64"))]
static IPHONE: Profile = Profile {
    name: "iPhone 1.3.8",
    getter: 0x0002_a73c,
    getter_arguments: [0xe1a0_700d, 0xebff_7ec1, 0xebff_625b, 0xe280_0e25],
    chapter: EventDraw::new(0x0017_0840, 0xeb05_4736, 0x002c_33ec, 0xebff_4102),
    objective: EventDraw::new(0x0017_077c, 0xeb05_504b, 0x002c_568c, 0xebff_385a),
    tutorial: Site::draw(0x002a_6c5c, 0xebff_b2e6),
    subtitles: [Site::skip(0x0016_f850, 0x0a00_0008), Site::skip(0x0016_fc90, 0x0a00_0033)],
};

#[cfg(all(windows, target_arch = "x86_64"))]
static IPAD1311: Profile = Profile {
    name: "iPad 1.3.11",
    getter: 0x0002_1f18,
    getter_arguments: [0xe1a0_700d, 0xeb08_0fc2, 0xeb07_f22e, 0xe280_0e25],
    chapter: EventDraw::new(0x0016_8a20, 0xeb05_69c9, 0x002c_4018, 0xebff_4102),
    objective: EventDraw::new(0x0016_895c, 0xeb05_72de, 0x002c_62b8, 0xebff_385a),
    tutorial: Site::draw(0x002a_7888, 0xebff_b2e6),
    subtitles: [Site::skip(0x0016_7a30, 0x0a00_0008), Site::skip(0x0016_7e70, 0x0a00_0033)],
};

// The older compiler branches into subtitle drawing from the cleanup path.
// Skipping the branch leaves both the native cue update and cleanup intact.
#[cfg(all(windows, target_arch = "x86_64"))]
static EARLY_IPAD: Profile = Profile {
    name: "iPad 1.0.3",
    getter: 0x0003_62f0,
    getter_arguments: [0xe28d_7000, 0xeb0a_1a14, 0xeb0a_151f, 0xe280_0e25],
    chapter: EventDraw::new(0x001d_cb80, 0xeb06_d91a, 0x0039_10e4, 0xebff_4629),
    objective: EventDraw::new(0x001d_ccc8, 0xeb06_e204, 0x0039_3a54, 0xebff_3bcd),
    tutorial: Site::draw(0x0036_6994, 0xebff_effd),
    subtitles: [Site::draw(0x001e_4dd0, 0xeb06_c3ae), Site::draw(0x001e_4d44, 0x1a00_0023)],
};

#[cfg(all(windows, target_arch = "x86_64"))]
static WORLD: Profile = Profile {
    name: "World 1.0.1",
    getter: 0x0006_1fa0,
    getter_arguments: [0xe28d_7000, 0xebff_138c, 0xebff_0ddb, 0xe280_0d09],
    chapter: EventDraw::new(0x001d_aee8, 0xeb05_4e44, 0x0032_c964, 0xebff_5c7d),
    objective: EventDraw::new(0x001d_b094, 0xeb05_56d9, 0x0032_f1b4, 0xebff_5269),
    tutorial: Site::draw(0x0030_7ad4, 0xebff_f021),
    subtitles: [Site::draw(0x001d_7d0c, 0xeb05_657f), Site::draw(0x001d_7c80, 0x1a00_0023)],
};

impl Profile {
    pub(crate) fn identify(env: &Environment) -> Option<&'static Self> {
        #[cfg(all(windows, target_arch = "x86_64"))]
        let legacy = {
            use crate::ds_frontend_profile::{verified_legacy, Legacy};
            verified_legacy(env).map(|binary| match binary {
                Legacy::Iphone => &IPHONE,
                Legacy::Ipad1311 => &IPAD1311,
                Legacy::EarlyIpad => &EARLY_IPAD,
                Legacy::World => &WORLD,
            })
        };
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        let legacy = None;
        let profile = legacy.or_else(|| crate::ds_frontend_profile::is_current(env).then_some(&CURRENT))?;
        let [frame, app, sphere, offset] = profile.getter_arguments;
        [0xe92d_4080, frame, app, sphere, 0xe590_0000, offset, 0xe8bd_8080]
            .into_iter()
            .enumerate()
            .all(|(i, instruction)| word(env, profile.getter + i as u32 * 4) == Some(instruction))
            .then_some(profile)
    }

    pub(crate) fn hud(&self, env: &mut Environment) -> u32 {
        GuestFunction::from_addr_and_thumb_flag(self.getter, false).call_from_host(env, ())
    }
}
