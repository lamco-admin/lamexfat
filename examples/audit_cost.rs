//! Counts the storage reads and the time lamexfat spends on the operations LamBoot
//! performs: `audit_cost IMAGE DIR BIGFILE`.

#[path = "../tests/audit/mod.rs"]
mod audit;

use std::{cell::Cell, rc::Rc, time::Instant};

use lamexfat::{BlockRead, ExFat, Path};

struct Counting {
    inner: audit::FileImage,
    reads: Rc<Cell<u64>>,
    bytes: Rc<Cell<u64>>,
}

impl BlockRead for Counting {
    type Error = std::io::Error;
    fn read_at(&mut self, off: u64, buf: &mut [u8]) -> Result<(), Self::Error> {
        self.reads.set(self.reads.get() + 1);
        self.bytes.set(self.bytes.get() + buf.len() as u64);
        self.inner.read_at(off, buf)
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let image = args.next().expect("image");
    let dir = args.next().expect("dir");
    let big = args.next().expect("file");
    let inner = audit::FileImage::open(std::path::Path::new(&image), 0, None).unwrap();
    let len = inner.len();
    let (reads, bytes) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let mut fs = ExFat::open(
        Counting {
            inner,
            reads: reads.clone(),
            bytes: bytes.clone(),
        },
        len,
    )
    .unwrap();
    let step = |label: &str, f: &mut dyn FnMut()| {
        let (r0, b0, t0) = (reads.get(), bytes.get(), Instant::now());
        f();
        println!(
            "{label}: {} reads, {} KiB, {:?}",
            reads.get() - r0,
            (bytes.get() - b0) / 1024,
            t0.elapsed()
        );
    };
    step("open (mount)", &mut || {});
    let mut names = Vec::new();
    step("read_dir of the directory", &mut || {
        names = fs
            .read_dir(Path::new(dir.as_bytes()))
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
    });
    println!("  {} entries", names.len());
    let last = format!("{dir}/{}", names.last().unwrap());
    step("one metadata lookup of the last entry", &mut || {
        fs.metadata(Path::new(last.as_bytes())).unwrap();
    });
    step(
        "LamBoot's read_dir (read_dir + metadata per entry)",
        &mut || {
            for n in &names {
                let p = format!("{dir}/{n}");
                let _ = fs.metadata(Path::new(p.as_bytes()));
            }
        },
    );
    let size = fs.metadata(Path::new(big.as_bytes())).unwrap().size() as usize;
    step(
        "LamBoot's read of the big file (metadata + one read_at)",
        &mut || {
            let mut buf = vec![0u8; size];
            fs.read_at(Path::new(big.as_bytes()), 0, &mut buf).unwrap();
        },
    );
    println!("  {size} bytes");
}
