// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tree-walk fuzzing: mount, then enumerate the whole directory tree and read
//! every file. Exercises directory entry-set decode, the FAT / NoFatChain
//! follow, name decode, and the file read path together. A global budget bounds
//! the work so a malicious chain cannot turn one input into unbounded effort.
//!
//! Seed this target from a real volume for deep coverage (see `fuzz/README.md`):
//! random bytes almost never satisfy the magic + geometry + boot checksum, so
//! the mutator needs a valid base to reach the directory and read code.
#![no_main]

use libfuzzer_sys::fuzz_target;
use lamexfat::{EntryKind, ExFat, Path};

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

fuzz_target!(|data: &[u8]| {
    let len = data.len() as u64;
    let Ok(mut fs) = ExFat::open(Mem(data.to_vec()), len) else {
        return;
    };

    let mut queue = vec![String::from("/")];
    let mut budget = 4096u32;
    while let Some(dir) = queue.pop() {
        if budget == 0 {
            break;
        }
        budget -= 1;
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
                queue.push(child.clone());
                continue;
            }
            // Bound the whole-file allocation: only read() small files; always
            // stream a window via read_at (the cap-free path).
            if let Ok(md) = fs.metadata(Path::new(p)) {
                if md.size() < (1 << 20) {
                    let _ = fs.read(Path::new(p));
                }
            }
            let mut buf = [0u8; 256];
            let _ = fs.read_at(Path::new(p), 0, &mut buf);
        }
    }
});
