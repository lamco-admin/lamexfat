//! `DirEntry::size` comes from the entry set a listing has already decoded, so a caller
//! that wants every file's size doesn't need `metadata`, which rescans the directory
//! for each name.

use std::{cell::Cell, rc::Rc};

use lamexfat::{BlockRead, EntryKind, ExFat, Path};

const SECTOR: usize = 512;
const FAT_SECTOR: usize = 24;
const HEAP_SECTOR: usize = 32;
const SECTORS_PER_CLUSTER: usize = 8;
const CLUSTER: usize = SECTOR * SECTORS_PER_CLUSTER;
const CLUSTERS: u32 = 300;
const FILES: usize = 5_000;

struct Counted {
    img: Vec<u8>,
    reads: Rc<Cell<u64>>,
}

impl BlockRead for Counted {
    type Error = ();
    fn read_at(&mut self, off: u64, buf: &mut [u8]) -> Result<(), ()> {
        self.reads.set(self.reads.get() + 1);
        let off = usize::try_from(off).map_err(|_| ())?;
        let end = off.checked_add(buf.len()).ok_or(())?;
        buf.copy_from_slice(self.img.get(off..end).ok_or(())?);
        Ok(())
    }
}

fn entry_set(name: &str, is_dir: bool, first_cluster: u32, length: u64) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let name_entries = units.len().div_ceil(15);
    let mut set = vec![0u8; 32 * (2 + name_entries)];
    set[0] = 0x85;
    set[1] = (1 + name_entries) as u8;
    set[4..6].copy_from_slice(&(if is_dir { 0x10u16 } else { 0x20 }).to_le_bytes());
    set[32] = 0xC0;
    set[33] = 3;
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
    let mut sum = 0u16;
    for (i, &b) in set.iter().enumerate() {
        if i != 2 && i != 3 {
            sum = sum.rotate_right(1).wrapping_add(u16::from(b));
        }
    }
    set[2..4].copy_from_slice(&sum.to_le_bytes());
    set
}

fn size_of_file(i: usize) -> u64 {
    7 * i as u64
}

fn file_name(i: usize) -> String {
    format!("kernel-image-with-a-long-descriptive-name-{i:05}.efi")
}

/// A root holding the directory `/boot` (contiguous from cluster 3) with `FILES` files and
/// one subdirectory, on 4 KiB clusters.
fn volume() -> (Vec<u8>, usize) {
    let mut img = vec![0u8; HEAP_SECTOR * SECTOR + CLUSTERS as usize * CLUSTER];
    let put32 =
        |img: &mut Vec<u8>, at: usize, v: u32| img[at..at + 4].copy_from_slice(&v.to_le_bytes());
    img[3..11].copy_from_slice(b"EXFAT   ");
    let total = (HEAP_SECTOR + CLUSTERS as usize * SECTORS_PER_CLUSTER) as u64;
    img[72..80].copy_from_slice(&total.to_le_bytes());
    put32(&mut img, 80, FAT_SECTOR as u32);
    put32(&mut img, 84, 1);
    put32(&mut img, 88, HEAP_SECTOR as u32);
    put32(&mut img, 92, CLUSTERS);
    put32(&mut img, 96, 2);
    img[105] = 1;
    img[108] = 9;
    img[109] = 3;
    img[110] = 1;
    img[510..512].copy_from_slice(&[0x55, 0xAA]);
    put32(&mut img, FAT_SECTOR * SECTOR + 8, 0xFFFF_FFFF);

    let mut sets: Vec<Vec<u8>> = (0..FILES)
        .map(|i| entry_set(&file_name(i), false, 0, size_of_file(i)))
        .collect();
    sets.push(entry_set("subdir", true, 0, CLUSTER as u64));
    let boot: Vec<u8> = sets.concat();
    let boot_clusters = boot.len().div_ceil(CLUSTER);
    let at = HEAP_SECTOR * SECTOR + CLUSTER;
    img[at..at + boot.len()].copy_from_slice(&boot);
    let root = entry_set("boot", true, 3, boot.len() as u64);
    let at = HEAP_SECTOR * SECTOR;
    img[at..at + root.len()].copy_from_slice(&root);

    let mut sum = 0u32;
    for (i, &b) in img[..11 * SECTOR].iter().enumerate() {
        if !matches!(i, 106 | 107 | 112) {
            sum = sum.rotate_right(1).wrapping_add(u32::from(b));
        }
    }
    for word in img[11 * SECTOR..12 * SECTOR].chunks_exact_mut(4) {
        word.copy_from_slice(&sum.to_le_bytes());
    }
    (img, boot_clusters)
}

fn mount() -> (ExFat<Counted>, Rc<Cell<u64>>, usize) {
    let (img, boot_clusters) = volume();
    let len = img.len() as u64;
    let reads = Rc::new(Cell::new(0));
    let fs = ExFat::open(
        Counted {
            img,
            reads: Rc::clone(&reads),
        },
        len,
    )
    .expect("mount");
    (fs, reads, boot_clusters)
}

#[test]
fn a_listing_carries_each_entrys_size() {
    let (mut fs, _, _) = mount();
    let list = fs.read_dir(Path::new(b"/boot")).unwrap();
    assert_eq!(list.len(), FILES + 1);
    for (i, e) in list.iter().take(FILES).enumerate() {
        assert_eq!(e.name, file_name(i));
        assert_eq!(e.kind, EntryKind::Regular);
        assert_eq!(e.size, size_of_file(i));
    }
    let sub = &list[FILES];
    assert_eq!((sub.kind, sub.size), (EntryKind::Directory, CLUSTER as u64));
}

#[test]
fn a_listings_size_is_what_metadata_reports() {
    let (mut fs, _, _) = mount();
    let list = fs.read_dir(Path::new(b"/boot")).unwrap();
    for e in [&list[0], &list[FILES / 2], &list[FILES - 1], &list[FILES]] {
        let path = format!("/boot/{}", e.name);
        let meta = fs.metadata(Path::new(path.as_bytes())).unwrap();
        assert_eq!(e.size, meta.size(), "{}", e.name);
    }
}

/// The cost behind `DirEntry::size`: A 5,000-entry directory listed once costs about one read
/// per cluster of the directory. Asking `metadata` for each entry instead rescans the whole
/// directory per name, which was 1.96 million reads on the audit's 4 KiB-cluster image.
#[test]
fn listing_a_large_directory_reads_each_cluster_once() {
    let (mut fs, reads, boot_clusters) = mount();
    reads.set(0);
    let list = fs.read_dir(Path::new(b"/boot")).unwrap();
    let listing = reads.get();
    assert_eq!(list.len(), FILES + 1);
    assert!(boot_clusters > 200, "{boot_clusters} clusters");
    assert!(
        listing <= 2 * boot_clusters as u64,
        "{listing} reads for {boot_clusters} clusters"
    );

    reads.set(0);
    fs.metadata(Path::new(
        format!("/boot/{}", list[FILES - 1].name).as_bytes(),
    ))
    .unwrap();
    let one_lookup = reads.get();
    assert!(
        one_lookup >= boot_clusters as u64 / 2,
        "{one_lookup} reads for one lookup"
    );
    println!(
        "listing: {listing} reads; one metadata lookup: {one_lookup} reads; per-entry metadata \
         would be about {} reads",
        one_lookup * FILES as u64
    );
}
