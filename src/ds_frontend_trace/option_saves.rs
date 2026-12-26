// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Verified 1.3.34 Options -> Main write coalescing. The event invokes
//! nine setters unconditionally, each ending in Settings::Save (database
//! compaction, serialization and achievement save). Keep all nine setters,
//! including their live audio/UI effects. Never patch the final save or the
//! shared save routine. No writes are queued outside the original event.

const SAVE: u32 = 0x17a508;
const SETTINGS: u32 = 0xaea05c; // GetInstance, PC + literal + 12
const FINAL_CALL: u32 = 0x17b638;
const FINAL_BL: u32 = 0xebfffbb2;
const FIRST_RETURN: u32 = 0x1c7044;
// Setter entry and the address of its BL Settings::Save, in execution order.
const SETTERS: [(u32, u32); 9] = [
    (0x17bca0, 0x17be68),
    (0x17badc, 0x17bc90),
    (0x17a73c, 0x17a8a8),
    (0x17b648, 0x17b7b0),
    (0x17b7c0, 0x17b928),
    (0x17b324, 0x17b4bc),
    (0x17ae0c, 0x17afa4),
    (0x17b180, 0x17b314),
    (0x17b4cc, FINAL_CALL),
];
const COUNT: usize = SETTERS.len() - 1;

#[derive(Default)]
pub(super) struct Batch {
    armed: bool,
    next: usize,
    owner: Option<(usize, u32)>,
}

impl Batch {
    pub(super) fn site(&self, pc: u32) -> Option<usize> {
        if !self.armed {
            return None;
        }
        SETTERS[..COUNT].iter().position(|&(_, bl)| bl == pc)
    }

    fn defer(&mut self, index: usize, thread: usize, fp: u32, valid: bool) -> bool {
        let owner = (thread, fp);
        let sequence = index == 0 || (self.next == index && self.owner == Some(owner));
        self.owner = None;
        self.next = 0;
        if !valid || !sequence || index >= COUNT {
            return false;
        }
        if index + 1 < COUNT {
            self.next = index + 1;
            self.owner = Some(owner);
        }
        true
    }
}

fn valid_args(
    index: usize,
    object: u32,
    path: u32,
    caller: Option<u32>,
    last: Option<u32>,
) -> bool {
    index < COUNT
        && object == SETTINGS
        && path == SETTINGS + 4
        && caller == Some(FIRST_RETURN + 12 * index as u32)
        && last == Some(FINAL_BL)
}

// Only the two tested desktop targets default to coalescing. An explicit
// "0" or an unrecognised override keeps every save, even on those targets.
// The caller still checks the image and the complete setter sequence.
fn enabled(value: Option<&std::ffi::OsStr>) -> bool {
    match value {
        None => cfg!(any(
            all(target_os = "macos", target_arch = "aarch64"),
            all(target_os = "linux", target_arch = "x86_64"),
        )),
        Some(value) => value == "1",
    }
}

mod runtime {
    use super::super::{word, ConstVoidPtr, Cpu, Environment, GuestFunction, MutPtr, BKPT};
    use super::*;
    use sha2::{Digest, Sha256};

    fn verified(env: &Environment) -> bool {
        const SHA: &str = "aee32d749781bc988031f271324f1c9bdf3414dc0300c90077236912cea51ed6";
        if env.bundle.bundle_identifier() != "com.ea.deadspace.bv"
            || env.bundle.bundle_version() != "1.3.34"
            || word(env, FINAL_CALL) != Some(FINAL_BL)
        {
            return false;
        }
        // Cover the straight-line commit, Save, GetInstance and the entire
        // nine setter bodies including each epilogue, before any write.
        let mut hash = Sha256::new();
        for (lo, hi) in [(0x1c7030, 0x1c70ac), (SAVE, 0x17a73c), (0x17e078, 0x17e0e4)]
            .into_iter()
            .chain(SETTERS.map(|(start, call)| (start, call + 16)))
        {
            let Some(bytes) = env
                .mem
                .get_bytes_fallible(ConstVoidPtr::from_bits(lo), hi - lo)
            else {
                return false;
            };
            hash.update(bytes);
        }
        format!("{:x}", hash.finalize()) == SHA
    }

    pub(in super::super) fn install(env: &mut Environment) {
        if !enabled(std::env::var_os("TOUCHHLE_DS_BATCH_OPTION_SAVES").as_deref()) {
            return;
        }
        if !verified(env) {
            echo!("[DSoptions] fingerprint mismatch, original save calls retained");
            return;
        }
        for &(_, pc) in &SETTERS[..COUNT] {
            env.mem.write(MutPtr::<u32>::from_bits(pc), BKPT);
            env.cpu.invalidate_cache_range(pc, 4);
        }
        env.framework_state
            .opengles
            .ds_frontend_trace
            .option_saves
            .armed = true;
        echo!("[DSoptions] verified 1.3.34 Options commit, final save untouched");
    }

    pub(in super::super) fn handle(env: &mut Environment, pc: u32, index: usize) {
        // All nine prologues save the caller LR at [r7+4]. Other callers
        // of the same setter always take the original BL.
        let regs = env.cpu.regs();
        let fp = regs[7];
        let caller = fp.checked_add(4).and_then(|a| word(env, a));
        let valid = valid_args(index, regs[0], regs[1], caller, word(env, FINAL_CALL));
        let batch = &mut env.framework_state.opengles.ds_frontend_trace.option_saves;
        let deferred = batch.defer(index, env.current_thread, fp, valid);
        env.cpu.regs_mut()[Cpu::LR] = pc + 4;
        if deferred && index + 1 == COUNT {
            echo!("[DSoptions] deferred 8 saves to the final setter");
        }
        let target = if deferred { pc + 4 } else { SAVE };
        env.cpu
            .branch(GuestFunction::from_addr_and_thumb_flag(target, false));
    }
}
pub(super) use runtime::{handle, install};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_default_and_rollback() {
        assert_eq!(enabled(None), matches!(
            (std::env::consts::OS, std::env::consts::ARCH),
            ("macos", "aarch64") | ("linux", "x86_64")
        ));
        assert!(enabled(Some("1".as_ref())));
        for value in ["0", "", "default", "true", "2"] {
            assert!(!enabled(Some(value.as_ref())));
        }
    }

    #[test]
    fn final_and_shared_save_never_have_breakpoints() {
        let mut b = Batch::default();
        assert_eq!(b.site(SETTERS[0].1), None);
        b.armed = true;
        for (i, &(_, pc)) in SETTERS[..COUNT].iter().enumerate() {
            assert_eq!(b.site(pc), Some(i));
            assert!(b.defer(i, 3, 0x400, true));
        }
        assert_eq!(b.site(FINAL_CALL), None);
        assert_eq!(b.site(SAVE), None);
        assert!(!b.defer(COUNT, 3, 0x400, true));
        assert_eq!(b.owner, None);
    }

    #[test]
    fn fallback_on_interleaving_or_missing_step() {
        for (index, tid, fp, valid) in [
            (2, 3, 12, true),
            (1, 7, 12, true),
            (1, 3, 20, true),
            (1, 3, 12, false),
        ] {
            let mut b = Batch::default();
            assert!(b.defer(0, 3, 12, true));
            assert!(!b.defer(index, tid, fp, valid));
            assert!(!b.defer(2, 3, 12, true));
            assert!(b.defer(0, 3, 12, true));
        }
    }

    #[test]
    fn reject_other_settings_path_caller_or_missing_commit() {
        for i in 0..COUNT {
            let caller = Some(FIRST_RETURN + 12 * i as u32);
            let last = Some(FINAL_BL);
            let path = SETTINGS + 4;
            assert!(valid_args(i, SETTINGS, path, caller, last));
            assert!(!valid_args(i, SETTINGS + 4, path, caller, last));
            assert!(!valid_args(i, SETTINGS, path + 4, caller, last));
            assert!(!valid_args(i, SETTINGS, path, None, last));
            assert!(!valid_args(i, SETTINGS, path, Some(0x17b314), last));
            assert!(!valid_args(i, SETTINGS, path, caller, None));
            assert!(!valid_args(i, SETTINGS, path, caller, Some(0)));
        }
    }
}
