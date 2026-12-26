// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Only 1.3.34's explicit Options -> Main return path can reuse the
//! currently owned table. Never retain/dereference an old guest pointer.
//! The VFS remount, glyph invalidation, layout invalidation and language
//! notification all still execute in Application::OnLanguageChange.
const NAME: &[u8] = b"/published/data/stringdata/deadspace_iphone.bin";
const BACK: u32 = 0x1c70ac;
const STARTUP: u32 = 0x4950;
const RESET: u32 = 0x1d7ec0;
const CHANGE: u32 = 0x1e8460;
pub(super) const LOAD: u32 = 0xb184;
pub(super) const RETURN: u32 = 0xb188;
pub(super) const FUNCTION: u32 = 0x373dec;

// Strict preflight. In particular the skipped BL has no result observed:
// r1 and r0 are immediately overwritten from the caller's stack.
const ORIGINAL: &[(u32, u32)] = &[
    (0x494c, 0xeb001929),
    (0x1c7058, 0xebfecdb7),
    (0x1c70a8, 0xebf90f52),
    (0x1c70b4, 0xebffc563),
    (0x1d7ebc, 0xebf8cbcd),
    (0x1e845c, 0xebf88a65),
    (0xadf8, 0xe92d40f0),
    (0xadfc, 0xe28d700c),
    (0xae00, 0xe92d0d00),
    (0xaf1c, 0xe28d0020),
    (0xaf20, 0xeb05aad1),
    (0xb104, 0xeb0da2a8),
    (0xb178, 0xe1a00004),
    (0xb17c, 0xe1a01006),
    (0xb180, 0xe58a50bc),
    (LOAD, 0xeb0da318),
    (RETURN, 0xe59d10b8),
    (0xb18c, 0xe59d00c0),
    (0xb1b8, 0xeb157c0c),
    (0xb1c0, 0xeb14bf35),
    (FUNCTION, 0xe92d40f0),
    (0x373e44, 0xeb07f75a),
    (0x373ed4, 0xeb000423),
    (0x373ee4, 0xe5806000),
    (0x373ee8, 0xe5904004),
    (0x374fb4, 0xe0000390),
    (0x374fc4, 0xe0200001),
    (0x374fd0, 0xe1c5a0d4),
    (0x374fe4, 0xe288001c),
    (0x375158, 0xe2880014),
    (0x571ae8, 0xebfa7770),
    (0x571af4, 0xebfffdcf),
];
type Read<'a> = dyn Fn(u32) -> Option<u32> + 'a;
pub(super) fn verified(read: &Read) -> bool {
    ORIGINAL.iter().all(|&(a, v)| read(a) == Some(v))
}
fn get(read: &Read, base: u32, offset: u32) -> Option<u32> {
    if base < 4096 || base % 4 != 0 {
        return None;
    }
    read(base.checked_add(offset)?)
}
fn wide<const N: usize>(read: &Read, object: u32) -> Option<[u8; N]> {
    let p = get(read, object, 0)?;
    let end = get(read, object, 4)?;
    if p.checked_add(N as u32 * 4)? != end || get(read, end, 0)? != 0 {
        return None;
    }
    let mut s = [0; N];
    for (i, b) in s.iter_mut().enumerate() {
        *b = u8::try_from(get(read, p, i as u32 * 4)?).ok()?;
    }
    Some(s)
}
fn filename(read: &Read, object: u32) -> bool {
    wide::<{ NAME.len() }>(read, object)
        .as_ref()
        .map(|s| s.as_slice())
        == Some(NAME)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Key {
    app: u32,
    manager: u32,
    lang: [u8; 6],
    thread: usize,
}
impl Key {
    fn read(read: &Read, stack: u32, manager: u32, thread: usize) -> Option<Self> {
        let app = get(read, stack, 4)?;
        if app < 4096 || manager < 4096 || !filename(read, stack.checked_add(0xb8)?) {
            return None;
        }
        let lang = wide::<6>(read, stack.checked_add(0x20)?)?;
        if !matches!(
            &lang,
            b"ENG_US"
                | b"CHS_CN"
                | b"FRE_FR"
                | b"GER_DE"
                | b"SPA_ES"
                | b"ITA_IT"
                | b"JPN_JP"
                | b"KOR_KR"
        ) {
            return None;
        }
        Some(Self {
            app,
            manager,
            lang,
            thread,
        })
    }
}

// EASTL hashes the low byte of each wchar using multiply then XOR.
// Require a sole exact key, nonempty string table and a live shared owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Live {
    key: Key,
    node: u32,
    table: u32,
    owner: u32,
    buckets: u32,
    capacity: u32,
    count: u32,
}
impl Live {
    fn read(read: &Read, key: Key) -> Option<Self> {
        let slots = get(read, key.manager, 4)?;
        let num = get(read, key.manager, 8)?;
        if !(1..=65536).contains(&num) || get(read, key.manager, 12)? != 1 {
            return None;
        }
        let hash = NAME
            .iter()
            .fold(0x811c9dc5u32, |h, &b| h.wrapping_mul(0x1000193) ^ b as u32);
        let node = get(read, slots, (hash % num) * 4)?;
        if !filename(read, node) || get(read, node, 0x1c)? != 0 {
            return None;
        }
        let table = get(read, node, 0x14)?;
        let owner = get(read, node, 0x18)?;
        if get(read, owner, 4)? != 1 || get(read, owner, 12)? != table {
            return None;
        }
        let buckets = get(read, table, 4)?;
        let count = get(read, table, 12)?;
        let capacity = get(read, table, 8)?;
        if buckets < 4096 || capacity == 0 || count == 0 {
            return None;
        }
        Some(Self {
            key,
            node,
            table,
            owner,
            buckets,
            capacity,
            count,
        })
    }
}

#[derive(Default)]
pub(super) struct Cache {
    pub(super) armed: bool,
    loaded: Option<Live>,
    pending: Option<(u32, Key)>,
}
impl Cache {
    pub(super) fn begin(
        &mut self,
        read: &Read,
        stack: u32,
        fp: u32,
        manager: u32,
        thread: usize,
    ) -> bool {
        let old = self.loaded.take();
        self.pending = None;
        let Some(caller) = get(read, fp, 4) else {
            return false;
        };
        if !matches!(caller, BACK | STARTUP | RESET | CHANGE) {
            return false;
        }
        let Some(key) = Key::read(read, stack, manager, thread) else {
            return false;
        };
        self.pending = Some((stack, key));
        caller == BACK
            && old.is_some_and(|record| record.key == key && Live::read(read, key) == Some(record))
    }

    pub(super) fn finish(
        &mut self,
        read: &Read,
        stack: u32,
        manager: u32,
        thread: usize,
    ) -> Option<([u8; 6], u32)> {
        self.loaded = None;
        let (sp, key) = self.pending.take()?;
        if sp != stack || Key::read(read, stack, manager, thread) != Some(key) {
            return None;
        }
        let loaded = Live::read(read, key)?;
        self.loaded = Some(loaded);
        Some((key.lang, loaded.count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    type Map = BTreeMap<u32, u32>;
    const SP: u32 = 0x5000;
    const FP: u32 = SP + 0x110;
    const M: u32 = 0x6000;
    fn string(m: &mut Map, base: u32, data: u32, s: &[u8]) {
        m.insert(base, data);
        m.insert(base + 4, data + s.len() as u32 * 4);
        for (i, &b) in s.iter().chain([0].iter()).enumerate() {
            m.insert(data + i as u32 * 4, b as u32);
        }
    }
    fn init() -> Map {
        let mut m = Map::from([
            (SP + 4, 0x4000),
            (FP + 4, STARTUP),
            (M + 4, 0x7000),
            (M + 8, 1),
            (M + 12, 1),
            (0x7000, 0x8000),
            (0x8014, 0x9000),
            (0x8018, 0xa000),
            (0x801c, 0),
            (0xa004, 1),
            (0xa00c, 0x9000),
            (0x9004, 0xb000),
            (0x9008, 2048),
            (0x900c, 1954),
        ]);
        string(&mut m, SP + 0xb8, 0xc000, NAME);
        string(&mut m, SP + 0x20, 0xd000, b"ENG_US");
        string(&mut m, 0x8000, 0xe000, NAME);
        m
    }
    fn attempt(c: &mut Cache, m: &Map) -> bool {
        let r = |a| m.get(&a).copied();
        let hit = c.begin(&r, SP, FP, M, 3);
        c.finish(&r, SP, M, 3);
        hit
    }
    #[test]
    fn only_unchanged_back_reuses_a_previously_loaded_table() {
        let mut c = Cache::default();
        let mut m = init();
        assert!(!attempt(&mut c, &m));
        m.insert(FP + 4, BACK);
        assert!(attempt(&mut c, &m));
        assert!(attempt(&mut c, &m));
        string(&mut m, SP + 0x20, 0xd000, b"FRE_FR");
        assert!(!attempt(&mut c, &m));
        assert!(attempt(&mut c, &m));
        for origin in [CHANGE, RESET, STARTUP, 0x1234] {
            m.insert(FP + 4, origin);
            assert!(!attempt(&mut c, &m));
        }
        m.insert(FP + 4, BACK);
        assert!(!attempt(&mut c, &m));
    }
    #[test]
    fn stale_missing_or_changed_state_forces_original() {
        for (addr, value) in [
            (0x900c, 0),
            (0x900c, 3),
            (0x9004, 0xc000),
            (0x9008, 0),
            (0x9008, 2049),
            (0x7000, 0),
            (0xa004, 0),
            (0xa00c, 0x9004),
            (M + 12, 0),
            (M + 8, u32::MAX),
            (SP + 4, 0x1000),
            (0xe000, 0),
            (0xc000, 0),
            (0xd000, 0),
            (SP + 0xb8, u32::MAX - 3),
        ] {
            let mut c = Cache::default();
            let mut m = init();
            assert!(!attempt(&mut c, &m));
            m.insert(FP + 4, BACK);
            m.insert(addr, value);
            assert!(!attempt(&mut c, &m), "{addr:#x}");
        }
    }
    #[test]
    fn partial_or_interleaved_load_does_not_hit() {
        let mut c = Cache::default();
        let mut m = init();
        m.insert(FP + 4, BACK);
        let r = |a| m.get(&a).copied();
        assert!(!c.begin(&r, SP, FP, M, 3));
        assert!(!c.begin(&r, SP, FP, M, 3));
        assert_eq!(c.finish(&r, SP, M, 4), None);
        assert!(!attempt(&mut c, &m));
    }
    #[test]
    fn preflight_rejects_any_instruction_change() {
        let m = Map::from_iter(ORIGINAL.iter().copied());
        assert!(verified(&|a| m.get(&a).copied()));
        for &(bad, _) in ORIGINAL {
            assert!(!verified(&|a| m.get(&a).map(|&v| if a == bad {
                v ^ 1
            } else {
                v
            })));
        }
    }
}
