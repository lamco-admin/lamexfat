// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright 2026 Lamco Development LLC
//! Tree-walk fuzzing: mount, then enumerate the whole directory tree and read
//! every file. Exercises directory entry-set decode, the FAT / NoFatChain
//! follow, name decode, and the file read path together. A global budget bounds
//! the work so a malicious chain cannot turn one input into unbounded effort.
//!
//! The boot checksum is repaired before mounting (see `seal`), so every input
//! with a plausible geometry reaches the directory and FAT code. Seed it from the
//! volumes in `fuzz/seeds` (`fuzz/seed-corpus.sh`).
#![no_main]

use lamexfat::{EntryKind, ExFat, Path};
use lamexfat_fuzz::{begin_call, seal, Volume, MAX_DEPTH};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let volume = Volume::new(seal(data));
    let len = volume.len();
    begin_call();
    let Ok(mut fs) = ExFat::open(volume, len) else {
        return;
    };

    let mut queue = vec![(String::from("/"), 0u64)];
    let mut budget = 4096u32;
    while let Some((dir, depth)) = queue.pop() {
        if budget == 0 {
            break;
        }
        budget -= 1;
        begin_call();
        let Ok(entries) = fs.read_dir(Path::new(dir.as_bytes())) else {
            continue;
        };
        for e in entries {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let child = if dir == "/" {
                format!("/{}", e.name)
            } else {
                format!("{dir}/{}", e.name)
            };
            let p = child.as_bytes();
            if e.kind == EntryKind::Directory {
                if depth + 1 < MAX_DEPTH {
                    queue.push((child, depth + 1));
                }
                continue;
            }
            begin_call();
            // Bound the whole-file allocation: only read() small files; always
            // stream a window via read_at (the cap-free path).
            if let Ok(md) = fs.metadata(Path::new(p)) {
                if md.size() < (1 << 20) {
                    begin_call();
                    let _ = fs.read(Path::new(p));
                }
            }
            let mut buf = [0u8; 256];
            begin_call();
            let _ = fs.read_at(Path::new(p), 0, &mut buf);
        }
    }
});
