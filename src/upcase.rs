// SPDX-License-Identifier: Apache-2.0
// Adapted from exfat-slim by David Haig (Apache-2.0); modifications Copyright 2026 Lamco Development LLC
//! The up-case table: exFAT is case-insensitive, case-preserving, so name
//! lookup up-cases both sides.
//!
//! Adapted from exfat-slim @2ffd2c2 `upcase_table.rs` (Apache-2.0), which kept
//! only the first 128 entries. lamexfat reads the whole table: Most formatters
//! write it compressed, a run of identity mappings stored as `0xFFFF` followed
//! by the run's length, and only reading all of it gets names outside ASCII
//! right (and ASCII too, when a formatter compresses that range).

use alloc::{vec, vec::Vec};

use crate::{
    block_read::BlockRead,
    dir::UpcaseEntry,
    error::{Error, Result},
    fat::read_stream,
    vbr::Geometry,
};

/// The table maps the 65,536 UTF-16 code units, two bytes each uncompressed.
const MAX_TABLE_BYTES: u64 = 2 * 65_536;
/// A compressed run: `0xFFFF`, then the number of identity mappings.
const RUN_MARKER: u16 = 0xFFFF;

pub(crate) struct Upcase {
    mapping: Vec<u16>,
}

impl Upcase {
    /// The standard ASCII up-casing (`a..=z` -> `A..=Z`, identity elsewhere),
    /// used when a volume has no up-case table.
    pub(crate) fn ascii() -> Self {
        let mapping = (0u16..128)
            .map(|c| {
                if (0x61..=0x7a).contains(&c) {
                    c - 0x20
                } else {
                    c
                }
            })
            .collect();
        Self { mapping }
    }

    /// Load the on-disk up-case table: read all of it along its cluster chain,
    /// check its `TableChecksum`, and expand the compressed runs.
    pub(crate) fn load<R: BlockRead>(
        reader: &mut R,
        geo: &Geometry,
        entry: &UpcaseEntry,
    ) -> Result<Self> {
        let len = entry.data_length;
        if len == 0 || len > MAX_TABLE_BYTES || len % 2 != 0 {
            return Err(Error::BadUpcaseTable);
        }
        let mut raw = vec![0u8; len as usize];
        read_stream(reader, geo, entry.first_cluster, false, 0, &mut raw)?;
        if table_checksum(&raw) != entry.checksum {
            return Err(Error::BadUpcaseTable);
        }
        Ok(Self {
            mapping: expand(&raw)?,
        })
    }

    /// Up-case one UTF-16 code unit.
    pub(crate) fn up(&self, c: u16) -> u16 {
        match self.mapping.get(usize::from(c)) {
            Some(&m) => m,
            None => c,
        }
    }
}

/// The spec's `TableChecksum`: Rotate right by one, then add the next byte.
fn table_checksum(raw: &[u8]) -> u32 {
    raw.iter().fold(0u32, |sum, &b| {
        sum.rotate_right(1).wrapping_add(u32::from(b))
    })
}

/// Expand a (possibly compressed) table into one mapping per code unit, from
/// code unit 0 up to the last the table covers.
fn expand(raw: &[u8]) -> Result<Vec<u16>> {
    let mut words = raw
        .chunks_exact(2)
        .map(|w| u16::from_le_bytes([w[0], w[1]]));
    let mut mapping: Vec<u16> = Vec::new();
    while let Some(w) = words.next() {
        if w == RUN_MARKER {
            // The last word of a full table is the mapping for 0xFFFF itself,
            // which reads as a marker with no length after it; either way the
            // table ends, and unmapped code units map to themselves.
            let Some(run) = words.next() else {
                break;
            };
            let start = mapping.len();
            if start + usize::from(run) > 65_536 {
                return Err(Error::BadUpcaseTable);
            }
            // A run maps each code unit to itself; start < 65,536 here.
            mapping.extend((start..start + usize::from(run)).map(|c| c as u16));
        } else {
            if mapping.len() >= 65_536 {
                return Err(Error::BadUpcaseTable);
            }
            mapping.push(w);
        }
    }
    Ok(mapping)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_table_upcases_lowercase_only() {
        let up = Upcase::ascii();
        assert_eq!(up.up(u16::from(b'a')), u16::from(b'A'));
        assert_eq!(up.up(u16::from(b'z')), u16::from(b'Z'));
        assert_eq!(up.up(u16::from(b'A')), u16::from(b'A')); // already upper
        assert_eq!(up.up(u16::from(b'5')), u16::from(b'5')); // digit unchanged
        assert_eq!(up.up(u16::from(b'_')), u16::from(b'_')); // punctuation unchanged
    }

    fn words(ws: &[u16]) -> Vec<u8> {
        ws.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn compressed_runs_expand_to_identity_mappings() {
        // 0..0x61 identity as one run, then a..=c up-cased, then 0xE9 -> 0xC9.
        let mut ws = vec![RUN_MARKER, 0x61, 0x41, 0x42, 0x43];
        ws.extend([RUN_MARKER, 0xE9 - 0x64]);
        ws.push(0xC9);
        let m = expand(&words(&ws)).unwrap();
        assert_eq!(m.len(), 0xEA);
        assert_eq!(m[0x20], 0x20);
        assert_eq!(m[0x61], 0x41);
        assert_eq!(m[0x63], 0x43);
        assert_eq!(m[0x64], 0x64);
        assert_eq!(m[0xE9], 0xC9);
    }

    #[test]
    fn hostile_tables_are_refused() {
        // A run past 65,536 code units.
        assert!(expand(&words(&[RUN_MARKER, 0xFFFF, RUN_MARKER, 0x0002])).is_err());
    }

    #[test]
    fn a_trailing_marker_ends_the_table() {
        // A full table's last word maps 0xFFFF to itself and looks like a marker.
        let m = expand(&words(&[0x41, RUN_MARKER])).unwrap();
        assert_eq!(m, [0x41]);
    }

    #[test]
    fn checksum_rotates_then_adds() {
        assert_eq!(table_checksum(&[]), 0);
        assert_eq!(table_checksum(&[1]), 1);
        assert_eq!(table_checksum(&[1, 0]), 0x8000_0000);
    }

    #[test]
    fn codepoints_outside_the_table_map_to_themselves() {
        let up = Upcase::ascii();
        assert_eq!(up.up(200), 200); // past the 128-entry table
        assert_eq!(up.up(0x00E9), 0x00E9); // é
        assert_eq!(up.up(0xFFFF), 0xFFFF);
    }
}
