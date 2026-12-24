//! Defects the audit found in lamexfat's read path, each pinned by a hand-built volume.
//! Volumes are laid out by hand (512-byte clusters); where Linux's exfat driver was the
//! oracle on a real image, the dossier names the image and what Linux showed.

use std::{cell::Cell, rc::Rc};

use lamexfat::{BlockRead, Error, ExFat, Path};

const SECTOR: usize = 512;
const FAT_SECTOR: usize = 24;
const HEAP_SECTOR: usize = 32;
const END_OF_CHAIN: u32 = 0xFFFF_FFFF;
const READ_BUDGET: u64 = 2_000_000;

#[derive(Clone)]
struct Volume {
    img: Vec<u8>,
}

impl Volume {
    fn new(clusters: u32) -> Self {
        assert!(clusters + 2 <= 128, "one FAT sector");
        let mut v = Self {
            img: vec![0; (HEAP_SECTOR + clusters as usize) * SECTOR],
        };
        v.img[3..11].copy_from_slice(b"EXFAT   ");
        v.put_u64(72, (HEAP_SECTOR as u64) + u64::from(clusters));
        v.put_u32(80, FAT_SECTOR as u32);
        v.put_u32(84, 1);
        v.put_u32(88, HEAP_SECTOR as u32);
        v.put_u32(92, clusters);
        v.put_u32(96, 2);
        v.img[105] = 1;
        v.img[108] = 9;
        v.img[109] = 0;
        v.img[110] = 1;
        v.img[510..512].copy_from_slice(&[0x55, 0xAA]);
        v.set_fat(2, END_OF_CHAIN);
        v.seal();
        v
    }
    fn put_u32(&mut self, at: usize, value: u32) {
        self.img[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn put_u64(&mut self, at: usize, value: u64) {
        self.img[at..at + 8].copy_from_slice(&value.to_le_bytes());
    }
    fn set_fat(&mut self, cluster: u32, next: u32) {
        self.put_u32(FAT_SECTOR * SECTOR + 4 * cluster as usize, next);
    }
    fn cluster_at(cluster: u32) -> usize {
        (HEAP_SECTOR + cluster as usize - 2) * SECTOR
    }
    fn write(&mut self, cluster: u32, byte_offset: usize, bytes: &[u8]) {
        let at = Self::cluster_at(cluster) + byte_offset;
        self.img[at..at + bytes.len()].copy_from_slice(bytes);
    }
    fn seal(&mut self) {
        let mut sum = 0u32;
        for (i, &b) in self.img[..11 * SECTOR].iter().enumerate() {
            if matches!(i, 106 | 107 | 112) {
                continue;
            }
            sum = sum.rotate_right(1).wrapping_add(u32::from(b));
        }
        for word in self.img[11 * SECTOR..12 * SECTOR].chunks_exact_mut(4) {
            word.copy_from_slice(&sum.to_le_bytes());
        }
    }
    fn mount(self) -> Result<ExFat<Counted>, Error> {
        let len = self.img.len() as u64;
        ExFat::open(Counted::new(self.img), len)
    }
}

struct Counted {
    img: Vec<u8>,
    reads: Rc<Cell<u64>>,
}

impl Counted {
    fn new(img: Vec<u8>) -> Self {
        Self {
            img,
            reads: Rc::new(Cell::new(0)),
        }
    }
}

impl BlockRead for Counted {
    type Error = ();
    fn read_at(&mut self, off: u64, buf: &mut [u8]) -> Result<(), ()> {
        self.reads.set(self.reads.get() + 1);
        if self.reads.get() > READ_BUDGET {
            return Err(());
        }
        let off = usize::try_from(off).map_err(|_| ())?;
        let end = off.checked_add(buf.len()).ok_or(())?;
        buf.copy_from_slice(self.img.get(off..end).ok_or(())?);
        Ok(())
    }
}

fn entry_set(
    name: &str,
    is_dir: bool,
    first_cluster: u32,
    length: u64,
    contiguous: bool,
) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let name_entries = units.len().div_ceil(15);
    let mut set = vec![0u8; 32 * (2 + name_entries)];
    set[0] = 0x85;
    set[1] = (1 + name_entries) as u8;
    set[4..6].copy_from_slice(&(if is_dir { 0x10u16 } else { 0x20 }).to_le_bytes());
    set[32] = 0xC0;
    set[33] = 1 | if contiguous { 2 } else { 0 };
    set[35] = units.len() as u8;
    set[40..48].copy_from_slice(&length.to_le_bytes());
    set[52..56].copy_from_slice(&first_cluster.to_le_bytes());
    set[56..64].copy_from_slice(&length.to_le_bytes());
    for (k, chunk) in units.chunks(15).enumerate() {
        let at = 64 + 32 * k;
        set[at] = 0xC1;
        for (j, unit) in chunk.iter().enumerate() {
            set[at + 2 + 2 * j..at + 4 + 2 * j].copy_from_slice(&unit.to_le_bytes());
        }
    }
    reseal(&mut set);
    set
}

fn reseal(set: &mut [u8]) {
    let mut sum = 0u16;
    for (i, &b) in set.iter().enumerate() {
        if i == 2 || i == 3 {
            continue;
        }
        sum = sum.rotate_right(1).wrapping_add(u16::from(b));
    }
    set[2..4].copy_from_slice(&sum.to_le_bytes());
}

fn fill(v: &mut Volume, cluster: u32, sets: &[Vec<u8>]) {
    let mut at = 0;
    for set in sets {
        v.write(cluster, at, set);
        at += set.len();
    }
}

fn root_filler(clusters: usize) -> Vec<Vec<u8>> {
    // Entry sets that take exactly `clusters` 512-byte clusters (16 entries each): four
    // files of four entries per cluster.
    (0..clusters * 4)
        .map(|i| entry_set(&format!("filler-file-number-{i:02}.cfg"), false, 0, 0, true))
        .collect()
}

fn label_entry(units: &[u16], count: u8) -> [u8; 32] {
    let mut e = [0u8; 32];
    e[0] = 0x83;
    e[1] = count;
    for (k, u) in units.iter().enumerate().take(11) {
        e[2 + 2 * k..4 + 2 * k].copy_from_slice(&u.to_le_bytes());
    }
    e
}

/// A two-cluster root: cluster 2 full of files, `late` written at the start of cluster 3.
fn root_of_two_clusters(late: &[u8]) -> Volume {
    let mut v = Volume::new(8);
    v.set_fat(2, 3);
    v.set_fat(3, END_OF_CHAIN);
    fill(&mut v, 2, &root_filler(1));
    v.write(3, 0, late);
    v
}

fn open(v: Volume) -> ExFat<Counted> {
    v.mount().expect("mount")
}

/// D1. mkfs.exfat puts the label in the root's first cluster, but another formatter, or a
/// relabel on a root that has grown past its first cluster, can put it later. On a real
/// image made that way (`late_label_x`) Linux reports `MovedLab` and lamexfat reports no
/// label.
#[test]
fn a_volume_label_in_the_second_root_cluster_is_read() {
    let units: Vec<u16> = "Late".encode_utf16().collect();
    let fs = open(root_of_two_clusters(&label_entry(&units, 4)));
    assert_eq!(fs.label(), Some("Late"));
}

/// D1, the same limit for the up-case entry: a table found in the second cluster of the
/// root is never loaded, so names outside ASCII stop matching case-insensitively.
#[test]
fn an_up_case_entry_in_the_second_root_cluster_is_used() {
    let words: Vec<u16> = [
        vec![0xFFFF, 0x61],
        (0x41..=0x5A).collect::<Vec<u16>>(),
        vec![0xFFFF, 0x6E, 0xC9],
    ]
    .concat();
    let raw: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let sum = raw
        .iter()
        .fold(0u32, |s, &b| s.rotate_right(1).wrapping_add(u32::from(b)));
    let mut e = [0u8; 32];
    e[0] = 0x82;
    e[4..8].copy_from_slice(&sum.to_le_bytes());
    e[20..24].copy_from_slice(&4u32.to_le_bytes());
    e[24..32].copy_from_slice(&(raw.len() as u64).to_le_bytes());
    let mut v = root_of_two_clusters(&e);
    v.write(3, 32, &entry_set("\u{e9}t\u{e9}.conf", false, 0, 0, true));
    v.write(4, 0, &raw);
    v.set_fat(4, END_OF_CHAIN);
    let mut fs = open(v);
    assert!(
        fs.exists(Path::new("/\u{c9}T\u{c9}.CONF".as_bytes()))
            .unwrap(),
        "a name that differs only in case wasn't found"
    );
}

/// D2. A label entry whose CharacterCount is 11 with the unused units zero (what a tool
/// that always writes the full field would leave). Linux shows `Lamco`; lamexfat returns
/// the five letters and six NUL characters, which reach LamBoot's trust log.
#[test]
fn a_label_padded_with_nul_units_is_trimmed() {
    let units: Vec<u16> = "Lamco".encode_utf16().collect();
    let mut v = Volume::new(8);
    v.write(2, 0, &label_entry(&units, 11));
    let fs = open(v);
    assert_eq!(fs.label(), Some("Lamco"));
}

/// D2, all of it padding: no label at all.
#[test]
fn a_label_of_nul_units_is_no_label() {
    let mut v = Volume::new(8);
    v.write(2, 0, &label_entry(&[], 11));
    let fs = open(v);
    assert_eq!(fs.label(), None);
}

/// D3. A directory on a FAT chain of two clusters whose DataLength says one. Linux lists
/// every entry of the chain (image `x_dir_dlen_short`: 60 files, lamexfat showed 6);
/// lamexfat stops at the DataLength, which is right for a contiguous directory (no chain
/// end) and drops entries for a chained one.
#[test]
fn a_chained_directory_is_read_to_the_end_of_its_chain() {
    let mut v = Volume::new(8);
    fill(&mut v, 2, &[entry_set("dir", true, 3, 512, false)]);
    v.set_fat(3, 4);
    v.set_fat(4, END_OF_CHAIN);
    fill(&mut v, 3, &root_filler(1));
    fill(
        &mut v,
        4,
        &[entry_set("second-cluster.txt", false, 0, 0, true)],
    );
    let mut fs = open(v);
    let names: Vec<String> = fs
        .read_dir(Path::new(b"/dir"))
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert!(
        names.iter().any(|n| n == "second-cluster.txt"),
        "{} entries, none of them in the second cluster",
        names.len()
    );
}

/// D3, the boundary: DataLength 0 is an empty directory whether or not it has a chain, as in
/// Linux (image `x_dir_dlen_zero`), so following the chain must not apply to it.
#[test]
fn a_chained_directory_with_data_length_zero_is_empty() {
    let mut v = Volume::new(8);
    fill(&mut v, 2, &[entry_set("dir", true, 3, 0, false)]);
    v.set_fat(3, END_OF_CHAIN);
    fill(&mut v, 3, &root_filler(1));
    let mut fs = open(v);
    assert!(fs.read_dir(Path::new(b"/dir")).unwrap().is_empty());
}

/// Controls: the same entries in the first root cluster work, so the failures above are
/// about where the entries are, not about how the volume was laid out.
#[test]
fn control_label_and_up_case_entry_in_the_first_root_cluster() {
    let words: Vec<u16> = [
        vec![0xFFFF, 0x61],
        (0x41..=0x5A).collect::<Vec<u16>>(),
        vec![0xFFFF, 0x6E, 0xC9],
    ]
    .concat();
    let raw: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let sum = raw
        .iter()
        .fold(0u32, |s, &b| s.rotate_right(1).wrapping_add(u32::from(b)));
    let mut e = [0u8; 32];
    e[0] = 0x82;
    e[4..8].copy_from_slice(&sum.to_le_bytes());
    e[20..24].copy_from_slice(&4u32.to_le_bytes());
    e[24..32].copy_from_slice(&(raw.len() as u64).to_le_bytes());
    let units: Vec<u16> = "Early".encode_utf16().collect();
    let mut v = Volume::new(8);
    v.write(2, 0, &e);
    v.write(2, 32, &label_entry(&units, 5));
    v.write(2, 64, &entry_set("\u{e9}t\u{e9}.conf", false, 0, 0, true));
    v.write(4, 0, &raw);
    v.set_fat(4, END_OF_CHAIN);
    let mut fs = open(v);
    assert_eq!(fs.label(), Some("Early"));
    assert!(fs
        .exists(Path::new("/\u{c9}T\u{c9}.CONF".as_bytes()))
        .unwrap());
}
