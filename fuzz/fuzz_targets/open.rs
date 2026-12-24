// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright 2026 Lamco Development LLC
//! Mount fuzzing: arbitrary bytes through `ExFat::open` — VBR parse, the
//! boot-region checksum, the root metadata scan, and the up-case table load.
//! The mount must reject or accept without ever panicking, over-reading, or
//! looping unboundedly.
//!
//! An input whose last byte is odd gets its boot checksum repaired, so the root
//! scan and the up-case load run; an even one is left as mutated, so the boot
//! sector checks and the backup boot region run. Coverage guidance finds both.
#![no_main]

use lamexfat_fuzz::{begin_call, seal, Volume};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let image = if data.last().is_some_and(|b| b & 1 == 1) {
        seal(data)
    } else {
        data.to_vec()
    };
    let volume = Volume::new(image);
    let len = volume.len();
    begin_call();
    let _ = lamexfat::ExFat::open(volume, len);
});
