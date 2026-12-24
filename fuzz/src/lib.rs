// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright 2026 Lamco Development LLC
//! What the fuzz targets share: an in-memory volume, the boot-region repair that
//! lets mutated inputs mount, and the per-call read budget.
//!
//! A mutated image fails the boot checksum nearly every time, so unrepaired inputs
//! stop at `BadBootChecksum` and the directory and FAT code is never reached.
//! The targets repair the checksum after mutation, which keeps every other field
//! hostile.

use std::cell::Cell;

use lamexfat::BlockRead;

/// Reads past the end of the input come back as zeros up to this many bytes of
/// the volume the boot sector declares, so a seed holds only its used prefix.
const MAX_VIRTUAL_BYTES: u64 = 8 << 20;

/// Longest path, in components, the targets resolve. Directories that point at
/// each other make a lookup reread the same clusters once per component, so the
/// read budget below allows for this many rereads.
pub const MAX_DEPTH: u64 = 6;

thread_local! {
    static READS: Cell<u64> = const { Cell::new(0) };
}

/// Start counting reads for one library call.
pub fn begin_call() {
    READS.set(0);
}

pub struct Volume {
    data: Vec<u8>,
    virtual_len: u64,
}

impl Volume {
    pub fn new(data: Vec<u8>) -> Self {
        let virtual_len = declared_len(&data)
            .map_or(0, |n| n.min(MAX_VIRTUAL_BYTES))
            .max(data.len() as u64);
        Self { data, virtual_len }
    }

    pub fn len(&self) -> u64 {
        self.virtual_len
    }

    pub fn is_empty(&self) -> bool {
        self.virtual_len == 0
    }

    /// A library call on this volume that reads more than this has stopped making
    /// progress: honest work visits each cluster a bounded number of times.
    fn read_limit(&self) -> u64 {
        (2 * MAX_DEPTH + 4) * (self.virtual_len / 512) + 4096
    }
}

impl BlockRead for Volume {
    type Error = ();

    fn read_at(&mut self, off: u64, buf: &mut [u8]) -> Result<(), ()> {
        let reads = READS.get() + 1;
        READS.set(reads);
        assert!(
            reads <= self.read_limit(),
            "read budget exceeded: {reads} reads"
        );
        let end = off.checked_add(buf.len() as u64).ok_or(())?;
        if end > self.virtual_len {
            return Err(());
        }
        buf.fill(0);
        let have = self.data.len() as u64;
        if off < have {
            let n = (end.min(have) - off) as usize;
            buf[..n].copy_from_slice(&self.data[off as usize..off as usize + n]);
        }
        Ok(())
    }
}

fn declared_len(img: &[u8]) -> Option<u64> {
    let shift = *img.get(108)?;
    if !(9..=12).contains(&shift) {
        return None;
    }
    let sectors = u64::from_le_bytes(img.get(72..80)?.try_into().ok()?);
    sectors.checked_mul(1 << shift)
}

/// Force the magic and boot signature, then recompute the checksum sector of the
/// main boot region, as a formatter would after any change to the boot sector.
pub fn seal(data: &[u8]) -> Vec<u8> {
    let mut img = data.to_vec();
    if img.len() < 512 {
        return img;
    }
    img[3..11].copy_from_slice(b"EXFAT   ");
    img[510..512].copy_from_slice(&[0x55, 0xAA]);
    let shift = img[108];
    if !(9..=12).contains(&shift) {
        return img;
    }
    let sector = 1usize << shift;
    let Some(region) = img.get_mut(..sector * 12) else {
        return img;
    };
    let mut sum = 0u32;
    for (i, &b) in region[..sector * 11].iter().enumerate() {
        if matches!(i, 106 | 107 | 112) {
            continue;
        }
        sum = sum.rotate_right(1).wrapping_add(u32::from(b));
    }
    for at in (sector * 11..sector * 12).step_by(4) {
        region[at..at + 4].copy_from_slice(&sum.to_le_bytes());
    }
    img
}

/// Split a `path` target input: the image, then the path bytes, then one byte
/// holding the path length, then a little-endian read offset.
pub fn split_path_input(data: &[u8]) -> Option<(&[u8], &[u8], u64)> {
    let (rest, offset) = data.split_at(data.len().checked_sub(8)?);
    let offset = u64::from_le_bytes(offset.try_into().ok()?);
    let (rest, len) = rest.split_at(rest.len().checked_sub(1)?);
    let (image, path) = rest.split_at(rest.len().checked_sub(usize::from(len[0]))?);
    Some((image, path, offset))
}
