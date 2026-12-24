// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright 2026 Lamco Development LLC
//! Resolver fuzzing: an arbitrary image and path. The path is hostile by
//! construction — embedded separators, `.` components, non-UTF-8 bytes, names
//! longer than any on disk — and every lookup must terminate without panicking.
//!
//! The input is the image, then the path, then one byte of path length, then an
//! 8-byte read offset (see `split_path_input`), so a seed is a volume plus a
//! short trailer. The offset reaches values near `u64::MAX` to exercise the
//! `read_at` arithmetic.
#![no_main]

use lamexfat::{ExFat, Path};
use lamexfat_fuzz::{begin_call, seal, split_path_input, Volume, MAX_DEPTH};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((image, path, offset)) = split_path_input(data) else {
        return;
    };
    let volume = Volume::new(seal(image));
    let len = volume.len();
    begin_call();
    let Ok(mut fs) = ExFat::open(volume, len) else {
        return;
    };
    let components = path.split(|&b| b == b'/').filter(|c| !c.is_empty()).count();
    if components as u64 > MAX_DEPTH {
        return;
    }
    let p = Path::new(path);
    let mut buf = [0u8; 256];
    begin_call();
    let _ = fs.exists(p);
    begin_call();
    let _ = fs.read_dir(p);
    begin_call();
    let _ = fs.read_at(p, 0, &mut buf);
    begin_call();
    let _ = fs.read_at(p, offset, &mut buf);
    begin_call();
    if let Ok(md) = fs.metadata(p) {
        if md.size() < (1 << 20) {
            let _ = fs.read(p);
        }
    }
});
