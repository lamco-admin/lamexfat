// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright 2026 Lamco Development LLC
//! Denial-of-boot guard: a hostile `DataLength` must be refused before it can
//! drive a multi-GiB allocation, while the streaming path stays usable.
//!
//! This forges a real attack on the oracle image: it rewrites `big.bin`'s
//! `DataLength` to exceed [`lamexfat::MAX_FILE_BYTES`] and repairs the entry
//! set's `SetChecksum` so the forged entry is *accepted* (an unrepaired checksum
//! would merely make the file vanish — `NotFound`, not the property under test).
//! The reader must then return `FileTooLarge` from `read`, yet `read_at` — which
//! streams into a caller-sized buffer — must still serve the leading bytes.

use std::io::Read as _;

use lamexfat::{Error, ExFat, Path};

const IMG_ZST: &[u8] = include_bytes!("fixtures/fix.exfat.zst");

struct Mem(Vec<u8>);
impl lamexfat::BlockRead for Mem {
    type Error = ();
    fn read_at(&mut self, off: u64, buf: &mut [u8]) -> Result<(), ()> {
        let off = usize::try_from(off).map_err(|_| ())?;
        let end = off.checked_add(buf.len()).ok_or(())?;
        buf.copy_from_slice(self.0.get(off..end).ok_or(())?);
        Ok(())
    }
}

fn image() -> Vec<u8> {
    let mut dec = ruzstd::decoding::StreamingDecoder::new(IMG_ZST).expect("zstd");
    let mut out = Vec::new();
    dec.read_to_end(&mut out).expect("decompress");
    out
}

/// SetChecksum over a `(secondary+1)`-entry set: rotate-right then add each byte,
/// skipping the File entry's own checksum field (bytes 2..4). Mirrors the
/// reader's own `dir::set_checksum`.
fn set_checksum(set: &[u8]) -> u16 {
    let mut sum: u16 = 0;
    for (i, &b) in set.iter().enumerate() {
        if i == 2 || i == 3 {
            continue;
        }
        sum = sum.rotate_right(1).wrapping_add(u16::from(b));
    }
    sum
}

#[test]
fn oversized_data_length_is_refused_but_streaming_still_works() {
    let mut img = image();

    // Locate big.bin's FileName entry by its UTF-16LE name, then back up to the
    // File entry that opens the set (File, StreamExtension, FileName).
    let needle: &[u8] = b"b\x00i\x00g\x00.\x00b\x00i\x00n\x00";
    let name_field = img
        .windows(needle.len())
        .position(|w| w == needle)
        .expect("big.bin name on disk");
    let name_entry = name_field - 2; // name chars start at entry byte 2
    let file_off = name_entry - 64; // File @ -64, Stream @ -32, Name @ 0
    assert_eq!(img[file_off], 0x85, "File entry");
    assert_eq!(img[file_off + 32], 0xC0, "StreamExtension entry");
    assert_eq!(img[name_entry], 0xC1, "FileName entry");

    let secondary = img[file_off + 1] as usize;
    let set_len = (secondary + 1) * 32;

    // Forge the maximal DataLength (u64::MAX) — past the 256 MiB cap, and large
    // enough to also probe `read_at`'s offset arithmetic for overflow. DataLength
    // is at byte 24 of the StreamExtension (file_off + 32 + 24); ValidDataLength
    // (byte 8) is left at its real, small value.
    let forged: u64 = u64::MAX;
    img[file_off + 32 + 24..file_off + 32 + 32].copy_from_slice(&forged.to_le_bytes());

    // Repair the SetChecksum so the forged entry is accepted, not skipped.
    let sum = set_checksum(&img[file_off..file_off + set_len]);
    img[file_off + 2..file_off + 4].copy_from_slice(&sum.to_le_bytes());

    let mut fs = ExFat::open(Mem(img), 0).expect("open");

    // metadata reports the forged size — the cap is a read-time refusal, not a
    // parse-time rejection (a sparse file can legitimately declare a large size).
    assert_eq!(fs.metadata(Path::new(b"/big.bin")).unwrap().size(), forged);

    // read() must refuse before allocating.
    match fs.read(Path::new(b"/big.bin")) {
        Err(Error::FileTooLarge { size, max }) => {
            assert_eq!(size, forged);
            assert_eq!(max, lamexfat::MAX_FILE_BYTES);
        }
        other => panic!("expected FileTooLarge, got {other:?}"),
    }

    // read_at streams into the caller's buffer and is unaffected by the cap: the
    // leading bytes of the (still-present) cluster data come back fine.
    let mut head = [0u8; 64];
    let n = fs.read_at(Path::new(b"/big.bin"), 0, &mut head).unwrap();
    assert_eq!(n, 64, "streaming read serves data past the cap");

    // A near-u64::MAX offset must not overflow `off + buf.len()`. The bytes are
    // past ValidDataLength, so the contract is a zero-fill of `total`, never a
    // panic. (Regression guard for the saturating-add fix in file::read_at.)
    let mut tail = [0xAAu8; 16];
    let n = fs
        .read_at(Path::new(b"/big.bin"), u64::MAX - 8, &mut tail)
        .unwrap();
    assert_eq!(n, 8, "offset + len is clamped, not wrapped");
    assert_eq!(
        &tail[..8],
        &[0u8; 8],
        "beyond ValidDataLength reads as zero"
    );
}
