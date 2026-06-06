// SPDX-License-Identifier: MIT OR Apache-2.0
//! Mount fuzzing: arbitrary bytes through `ExFat::open` — VBR parse, the
//! boot-region checksum, the root metadata scan, and the up-case table load.
//! The mount must reject or accept without ever panicking, over-reading, or
//! looping unboundedly.
#![no_main]

use libfuzzer_sys::fuzz_target;

struct Mem<'a>(&'a [u8]);

impl lamexfat::BlockRead for Mem<'_> {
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
    let _ = lamexfat::ExFat::open(Mem(data), len);
});
