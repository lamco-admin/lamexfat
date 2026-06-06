// SPDX-License-Identifier: MIT OR Apache-2.0
//! Resolver fuzzing: an arbitrary `(image, path)` pair. The path is hostile by
//! construction — embedded separators, `.` components, non-UTF-8 bytes, names
//! longer than any on disk — and every lookup must terminate without panicking.
#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use lamexfat::{ExFat, Path};

#[derive(Arbitrary, Debug)]
struct Input {
    image: Vec<u8>,
    path: Vec<u8>,
    // Arbitrary read offset, including values near u64::MAX, to exercise the
    // read_at offset arithmetic against overflow.
    offset: u64,
}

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

fuzz_target!(|inp: Input| {
    let len = inp.image.len() as u64;
    let Ok(mut fs) = ExFat::open(Mem(inp.image), len) else {
        return;
    };
    let p = Path::new(&inp.path);
    let _ = fs.exists(p);
    let _ = fs.read_dir(p);
    let mut buf = [0u8; 256];
    let _ = fs.read_at(p, 0, &mut buf);
    let _ = fs.read_at(p, inp.offset, &mut buf);
    if let Ok(md) = fs.metadata(p) {
        if md.size() < (1 << 20) {
            let _ = fs.read(p);
        }
    }
});
