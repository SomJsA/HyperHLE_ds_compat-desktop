/* This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. */
//! A read-only language selection for the original SBIN settings file.
//! Unknown and shared strings are never replaced. Writable opens bypass this view.

use std::{
    collections::{HashMap, HashSet},
    io,
    ops::Range,
};
type Result<T> = io::Result<T>;
const FILE_LIMIT: u64 = 16 * 1024 * 1024;
fn bad(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

fn u32_at(data: &[u8], at: usize) -> Result<u32> {
    let bytes = data
        .get(at..)
        .and_then(|tail| tail.first_chunk::<4>())
        .ok_or_else(|| bad("Truncated save number"))?;
    Ok(u32::from_le_bytes(*bytes))
}

pub(crate) fn checksum(data: &[u8]) -> u32 {
    data.iter().fold(0x811c9dc5, |hash: u32, byte| {
        hash.wrapping_mul(0x01000193) ^ u32::from(*byte)
    })
}

struct Save<'a> {
    raw: &'a [u8],
    data: Range<usize>,
    strings: Range<usize>,
    objects: Vec<u32>,
    boundaries: Vec<usize>,
    names: Vec<&'a str>,
}

impl<'a> Save<'a> {
    fn parse(raw: &'a [u8]) -> Result<Self> {
        if !raw.starts_with(b"SBIN\x02\x00\x00\x00") || raw.len() as u64 > FILE_LIMIT {
            return Err(bad("Expected SBIN v2"));
        }
        let mut sections = HashMap::new();
        let mut at = 8;
        while at < raw.len() {
            let header = raw
                .get(at..at + 12)
                .ok_or_else(|| bad("Truncated SBIN section"))?;
            let tag: [u8; 4] = header[..4].try_into().unwrap();
            let start = at + 12;
            let size = u32_at(header, 4)? as usize;
            let end = start
                .checked_add(size)
                .ok_or_else(|| bad("Section size overflow"))?;
            let section = raw
                .get(start..end)
                .ok_or_else(|| bad("Section outside save"))?;
            if checksum(section) != u32_at(header, 8)? || sections.insert(tag, start..end).is_some()
            {
                return Err(bad("Invalid SBIN checksum or duplicate section"));
            }
            at = (end + 3) & !3;
            if at > raw.len() {
                return Err(bad("Truncated SBIN padding"));
            }
        }
        let data = sections
            .remove(b"DATA")
            .ok_or_else(|| bad("Missing DATA section"))?;
        let table = raw
            .get(
                sections
                    .remove(b"OHDR")
                    .ok_or_else(|| bad("Missing OHDR section"))?,
            )
            .unwrap();
        let string_range = sections
            .remove(b"STRS")
            .ok_or_else(|| bad("Missing STRS section"))?;
        let strings = &raw[string_range.clone()];
        if table.is_empty() || table.len() % 4 != 0 || table.len() / 4 > 65535 || data.len() < 4 {
            return Err(bad("Invalid save object table"));
        }
        let objects: Vec<_> = table
            .chunks_exact(4)
            .map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap()))
            .collect();
        let mut boundaries = vec![data.len()];
        for &object in &objects {
            let offset = (object >> 3) as usize;
            if !matches!(object & 7, 1 | 2) || offset > data.len() - 4 {
                return Err(bad("Invalid save object offset"));
            }
            boundaries.push(offset);
        }
        if objects[0] & 7 != 1 {
            return Err(bad("Invalid save root"));
        }
        boundaries.sort_unstable();
        boundaries.dedup();

        let count = u32_at(strings, 0)? as usize;
        if count > 65535 {
            return Err(bad("Invalid save string count"));
        }
        let mut names = Vec::with_capacity(count);
        at = 4;
        for _ in 0..count {
            let size = u32_at(strings, at)? as usize;
            at += 4;
            let end = at
                .checked_add(size)
                .ok_or_else(|| bad("String size overflow"))?;
            let text = strings
                .get(at..end)
                .ok_or_else(|| bad("Truncated save string"))?;
            names.push(std::str::from_utf8(text).map_err(|_| bad("Invalid save UTF-8"))?);
            at = end;
        }
        if at != strings.len() {
            return Err(bad("Extra bytes in save string table"));
        }
        Ok(Self {
            raw,
            data,
            strings: string_range,
            objects,
            boundaries,
            names,
        })
    }

    fn fields(&self, index: usize) -> Result<Vec<(&'a str, u16, usize)>> {
        let object = self
            .objects
            .get(index)
            .ok_or_else(|| bad("Missing save object"))?;
        if object & 7 != 1 {
            return Err(bad("Invalid referenced save object"));
        }
        let data = &self.raw[self.data.clone()];
        let start = (object >> 3) as usize;
        let header = u32_at(data, start)?;
        let size = (header >> 16) as usize;
        let end = start + size;
        let next = self.boundaries.partition_point(|&offset| offset <= start);
        if size < 4 || self.boundaries.get(next).is_none_or(|&limit| end > limit) {
            return Err(bad("Overlapping save object"));
        }
        let count = (header & 0xffff) as usize;
        let mut cursor = start + 4;
        let mut seen = HashSet::new();
        let mut fields = Vec::with_capacity(count);
        for _ in 0..count {
            if cursor + 8 > end {
                return Err(bad("Truncated save field"));
            }
            let number = u16::from_le_bytes(data[cursor..cursor + 2].try_into().unwrap());
            let kind = u16::from_le_bytes(data[cursor + 2..cursor + 4].try_into().unwrap());
            let field_name = number
                .checked_sub(1)
                .and_then(|value| self.names.get(value as usize))
                .ok_or_else(|| bad("Missing field name"))?;
            if !seen.insert(field_name) {
                return Err(bad("Duplicate field name"));
            }
            let relative = u32_at(data, cursor + 4)? as usize;
            let offset = start
                .checked_add(relative)
                .ok_or_else(|| bad("Field offset overflow"))?;
            let width = match kind {
                5 | 6 | 10 | 15 => 4,
                9 | 13 => 2,
                _ => return Err(bad("Unsupported save field layout")),
            };
            let stored_width = if kind == 9 { 1 } else { width };
            if offset < cursor + 8 || offset > cursor + 10 || offset + stored_width > end {
                return Err(bad("Field outside save object"));
            }
            fields.push((*field_name, kind, self.data.start + offset));
            cursor = offset + width;
        }
        Ok(fields)
    }

    fn scalar(&self, key: &str) -> Result<Option<(u16, usize)>> {
        let mut object = 0;
        let mut parts = key.split('/').peekable();
        let mut visited = HashSet::new();
        while let Some(part) = parts.next() {
            if !visited.insert(object) {
                return Err(bad("Cyclic save object"));
            }
            let Some((_, kind, offset)) = self
                .fields(object)?
                .into_iter()
                .find(|(name, _, _)| *name == part)
            else {
                return Ok(None);
            };
            if parts.peek().is_none() {
                return Ok(Some((kind, offset)));
            }
            if kind != 15 {
                return Err(bad("Invalid save reference"));
            }
            object = u32_at(self.raw, offset)? as usize;
        }
        Ok(None)
    }
}

// The native game consults settings.sb before the device language. Present a
// private, validated view of its string field without writing to the save.
// Only the root language field may reference this one-based STRS entry.
pub(super) fn localized_settings(raw: &[u8], bank: &str) -> Result<Option<Vec<u8>>> {
    const BANKS: [&str; 8] = [
        "CHS_CN", "ENG_US", "FRE_FR", "GER_DE", "ITA_IT", "KOR_KR", "SPA_ES", "JPN_JP",
    ];
    if !BANKS.contains(&bank) {
        return Err(bad("Unsupported target language"));
    }
    let save = Save::parse(raw)?;
    let Some((13, field)) = save.scalar("language")? else {
        return Err(bad("Missing language string"));
    };
    let index_at = |offset: usize| u16::from_le_bytes([raw[offset], raw[offset + 1]]);
    let reference = index_at(field);
    let index = reference
        .checked_sub(1)
        .ok_or_else(|| bad("Null language"))? as usize;
    let old = *save
        .names
        .get(index)
        .ok_or_else(|| bad("Invalid language reference"))?;
    if old == bank {
        return Ok(None);
    }
    if !BANKS.contains(&old) {
        return Err(bad("Unknown saved language"));
    }
    for object in 0..save.objects.len() {
        for (name, kind, offset) in save.fields(object)? {
            if name == old || (kind == 13 && offset != field && index_at(offset) == reference) {
                return Err(bad("Shared language reference"));
            }
        }
    }
    // All recognized codes are six bytes. Keep every offset and the file length.
    let position = save.strings.start
        + 8
        + save.names[..index]
            .iter()
            .map(|s| s.len() + 4)
            .sum::<usize>();
    let mut view = raw.to_vec();
    view[position..position + old.len()].copy_from_slice(bank.as_bytes());
    let hash = checksum(&view[save.strings.clone()]);
    view[save.strings.start - 4..save.strings.start].copy_from_slice(&hash.to_le_bytes());
    Ok(Some(view))
}

pub(super) fn view(path: &std::path::Path) -> Option<Vec<u8>> {
    if !path.ends_with("com.ea.deadspace.bv/Documents/var/settings.sb") {
        return None;
    }
    let bank = std::env::var("TOUCHHLE_DS_PLAY_LANGUAGE").ok()?;
    // Never move the caller's file cursor, including on error.
    let read = || -> Result<Option<Vec<u8>>> {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take(FILE_LIMIT + 1)
            .read_to_end(&mut bytes)?;
        localized_settings(&bytes, &bank)
    };
    match read() {
        Ok(Some(bytes)) => {
            log!("[DSlanguage] settings.sb read view language={}", bank);
            Some(bytes)
        }
        Ok(None) => None,
        Err(error) => {
            log!("[DSlanguage] original settings retained: {}", error);
            None
        }
    }
}
