//! Cases lamexfat 0.1.0 read wrong, on an exfatprogs volume written through the
//! Linux exFAT driver (`fixtures/regenerate-names.sh`): names outside ASCII,
//! and boot regions patched here the way a damaged or foreign volume has them.

use std::io::Read as _;

use lamexfat::{Error, ExFat, Path, VbrReason};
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

const IMG_ZST: &[u8] = include_bytes!("fixtures/names.exfat.zst");
const MANIFEST: &str = include_str!("fixtures/NAMES-MANIFEST");
const SECTOR: usize = 512;

fn image() -> Vec<u8> {
    let mut dec = ruzstd::decoding::StreamingDecoder::new(IMG_ZST).expect("zstd");
    let mut out = Vec::new();
    dec.read_to_end(&mut out).expect("decompress");
    out
}

fn open(img: Vec<u8>) -> Result<ExFat<Mem>, Error> {
    let len = img.len() as u64;
    ExFat::open(Mem(img), len)
}

fn sha_hex(data: &[u8]) -> String {
    use std::fmt::Write as _;
    Sha256::digest(data).iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Recompute the boot checksum of the 12-sector region starting at `start`
/// (sectors 0 to 10 summed, VolumeFlags and PercentInUse skipped, the result
/// repeated through sector 11).
fn reseal(img: &mut [u8], start: usize) {
    let mut sum: u32 = 0;
    for (i, &b) in img[start..start + 11 * SECTOR].iter().enumerate() {
        if i == 106 || i == 107 || i == 112 {
            continue;
        }
        sum = sum.rotate_right(1).wrapping_add(u32::from(b));
    }
    for word in img[start + 11 * SECTOR..start + 12 * SECTOR].chunks_exact_mut(4) {
        word.copy_from_slice(&sum.to_le_bytes());
    }
}

/// Patch byte `at` of both boot regions' first sector and reseal them.
fn patch_both_regions(img: &mut [u8], at: usize, value: u8) {
    for start in [0, 12 * SECTOR] {
        img[start + at] = value;
        reseal(img, start);
    }
}

/// Lookups up-case through the whole table, not only its first 128 entries.
#[test]
fn names_outside_ascii_match_case_insensitively() {
    let mut fs = open(image()).unwrap();
    for line in MANIFEST.lines() {
        let (name, want) = line.split_once('|').unwrap();
        let exact = format!("/{name}");
        let lower = format!("/{}", name.to_lowercase());
        for query in [exact, lower] {
            let got = fs
                .read(Path::new(query.as_bytes()))
                .unwrap_or_else(|e| panic!("read {query}: {e:?}"));
            assert_eq!(sha_hex(&got), want, "{query}");
        }
    }
}

/// A damaged main boot region falls back to the backup in sectors 12 to 23.
#[test]
fn a_damaged_main_boot_region_falls_back_to_the_backup() {
    let mut bad_magic = image();
    bad_magic[3] = b'X';
    let mut bad_checksum = image();
    bad_checksum[11 * SECTOR] ^= 0xff;
    for img in [bad_magic, bad_checksum] {
        let mut fs = open(img).expect("open through the backup region");
        let got = fs.read(Path::new(b"/README.TXT")).unwrap();
        assert_eq!(got, b"plain\n");
    }
}

/// When both regions are damaged, the main region's error is reported.
#[test]
fn both_regions_damaged_reports_the_main_error() {
    let mut img = image();
    img[3] = b'X';
    img[12 * SECTOR + 3] = b'X';
    assert!(matches!(open(img), Err(Error::BadVbr(VbrReason::BadMagic))));
}

/// FileSystemRevision 2.0: The spec says a reader refuses any major revision
/// other than 1.
#[test]
fn a_major_revision_other_than_1_is_refused() {
    let mut img = image();
    patch_both_regions(&mut img, 105, 2);
    assert!(matches!(
        open(img),
        Err(Error::UnsupportedFeature("fs_revision"))
    ));
}

/// Two FATs mean TexFAT, whose active FAT may be the second one.
#[test]
fn texfat_is_refused() {
    let mut img = image();
    patch_both_regions(&mut img, 110, 2);
    assert!(matches!(
        open(img),
        Err(Error::UnsupportedFeature("texfat"))
    ));
}
