//! Oracle test: read a real `mkfs.exfat`-produced image and verify every file
//! against its kernel-produced SHA-256.
//!
//! The fixture `fixtures/fix.exfat.zst` is a committed, zstd-compressed exFAT
//! volume (`mkfs.exfat -c 4k`, exfatprogs 1.2.9) populated through a Linux
//! loop-mount; `fixtures/MANIFEST` records each file's `path|sha256`. The Linux
//! exFAT driver wrote the bytes, so any divergence is a bug in this reader.

use std::io::Read as _;

use lamexfat::{EntryKind, ExFat, Path};
use sha2::{Digest, Sha256};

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

const IMG_ZST: &[u8] = include_bytes!("fixtures/fix.exfat.zst");
const MANIFEST: &str = include_str!("fixtures/MANIFEST");

fn image() -> Vec<u8> {
    let mut dec = ruzstd::decoding::StreamingDecoder::new(IMG_ZST).expect("zstd");
    let mut out = Vec::new();
    dec.read_to_end(&mut out).expect("decompress");
    out
}

fn open(img: Vec<u8>) -> ExFat<Mem> {
    let len = img.len() as u64;
    ExFat::open(Mem(img), len).expect("open exfat")
}

fn sha_hex(data: &[u8]) -> String {
    use std::fmt::Write as _;
    Sha256::digest(data).iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Every manifest file reads back with the exact kernel-produced hash.
#[test]
fn every_file_reads_byte_for_byte() {
    let mut fs = open(image());
    let mut checked = 0;
    for line in MANIFEST.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (path, want) = line.split_once('|').expect("path|sha");
        let full = std::format!("/{path}");
        let got = fs
            .read(Path::new(full.as_bytes()))
            .unwrap_or_else(|e| panic!("read {path}: {e:?}"));
        assert_eq!(sha_hex(&got), want, "{path} content mismatch");
        checked += 1;
    }
    assert!(checked >= 5, "expected >= 5 manifest files, got {checked}");
}

/// Directory listing surfaces names + kinds; the subdir is reachable.
#[test]
fn directory_listing() {
    let mut fs = open(image());
    let root: Vec<_> = fs.read_dir(Path::new(b"/")).unwrap();
    let by = |n: &str| root.iter().find(|e| e.name == n).cloned();
    assert_eq!(by("vmlinuz").unwrap().kind, EntryKind::Regular);
    assert_eq!(by("EFI").unwrap().kind, EntryKind::Directory);
    assert!(by("nope").is_none());

    let efi: Vec<_> = fs.read_dir(Path::new(b"/EFI")).unwrap();
    assert!(efi.iter().any(|e| e.name == "grub.cfg"));
}

/// exFAT is case-insensitive: a differently-cased query finds `README.TXT`.
#[test]
fn case_insensitive_lookup() {
    let mut fs = open(image());
    let want = fs.read(Path::new(b"/README.TXT")).unwrap();
    let lower = fs.read(Path::new(b"/readme.txt")).unwrap();
    let mixed = fs.read(Path::new(b"/ReAdMe.TxT")).unwrap();
    assert_eq!(want, lower);
    assert_eq!(want, mixed);
}

/// Streaming `read_at` of a multi-cluster file matches the whole-file read at
/// every straddling offset.
#[test]
fn partial_reads_match() {
    let mut fs = open(image());
    let whole = fs.read(Path::new(b"/big.bin")).unwrap();
    for &(off, len) in &[
        (0usize, 100usize),
        (4090, 4108),
        (50_000, 9000),
        (whole.len() - 7, 7),
    ] {
        let mut buf = vec![0u8; len];
        let n = fs
            .read_at(Path::new(b"/big.bin"), off as u64, &mut buf)
            .unwrap();
        assert_eq!(&buf[..n], &whole[off..off + len], "mismatch at {off}");
    }
    // Reading at/after EOF yields nothing.
    let mut tail = [0u8; 8];
    assert_eq!(
        fs.read_at(Path::new(b"/big.bin"), whole.len() as u64, &mut tail)
            .unwrap(),
        0
    );
}

/// Metadata + missing-path behavior.
#[test]
fn metadata_and_missing() {
    let mut fs = open(image());
    let md = fs.metadata(Path::new(b"/big.bin")).unwrap();
    assert!(md.is_file());
    assert_eq!(md.size(), 70000);
    assert!(fs.metadata(Path::new(b"/")).unwrap().is_dir());
    assert!(!fs.exists(Path::new(b"/missing")).unwrap());
    assert!(fs.exists(Path::new(b"/EFI/grub.cfg")).unwrap());
}
