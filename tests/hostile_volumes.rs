//! Volumes laid out by hand from the exFAT specification (512-byte clusters, one
//! FAT sector) with the one field or entry set under test set the way a healthy
//! formatter, a damaged card or a hostile stick would leave it.

use std::{cell::Cell, rc::Rc};

use lamexfat::{BlockRead, Error, ExFat, Path};

const SECTOR: usize = 512;
const FAT_SECTOR: usize = 24;
const HEAP_SECTOR: usize = 32;
const END_OF_CHAIN: u32 = 0xFFFF_FFFF;

struct Volume {
    img: Vec<u8>,
}

impl Volume {
    /// An empty volume of `clusters` clusters, with the root directory in
    /// cluster 2 (a one-cluster FAT chain).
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

    /// Recompute the main boot region's checksum sector.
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

    /// Mount through a reader that fails after `read_limit` reads, so code that
    /// stops making progress ends in an error instead of a hang.
    fn mount(self, read_limit: u64) -> (ExFat<Counted>, Rc<Cell<u64>>) {
        let (fs, reads) = self.try_mount(read_limit);
        (fs.expect("mount"), reads)
    }

    fn try_mount(self, read_limit: u64) -> (Result<ExFat<Counted>, Error>, Rc<Cell<u64>>) {
        let reads = Rc::new(Cell::new(0));
        let len = self.img.len() as u64;
        let counted = Counted {
            img: self.img,
            reads: Rc::clone(&reads),
            limit: read_limit,
        };
        (ExFat::open(counted, len), reads)
    }
}

struct Counted {
    img: Vec<u8>,
    reads: Rc<Cell<u64>>,
    limit: u64,
}

impl BlockRead for Counted {
    type Error = ();
    fn read_at(&mut self, off: u64, buf: &mut [u8]) -> Result<(), ()> {
        self.reads.set(self.reads.get() + 1);
        if self.reads.get() > self.limit {
            return Err(());
        }
        let off = usize::try_from(off).map_err(|_| ())?;
        let end = off.checked_add(buf.len()).ok_or(())?;
        buf.copy_from_slice(self.img.get(off..end).ok_or(())?);
        Ok(())
    }
}

/// A File, StreamExtension and FileName entry set with a correct checksum.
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
    let sum = set_checksum(&set);
    set[2..4].copy_from_slice(&sum.to_le_bytes());
    set
}

fn set_checksum(set: &[u8]) -> u16 {
    let mut sum = 0u16;
    for (i, &b) in set.iter().enumerate() {
        if i == 2 || i == 3 {
            continue;
        }
        sum = sum.rotate_right(1).wrapping_add(u16::from(b));
    }
    sum
}

/// Write `sets` one after another from the start of `cluster`.
fn fill(v: &mut Volume, cluster: u32, sets: &[Vec<u8>]) {
    let mut at = 0;
    for set in sets {
        v.write(cluster, at, set);
        at += set.len();
    }
}

/// Four files whose names take two FileName entries each: four entries per
/// set, sixteen in all, which fills a 512-byte cluster exactly.
fn four_files(tag: &str) -> Vec<Vec<u8>> {
    (0..4)
        .map(|i| entry_set(&format!("{tag}-file-number-{i}.conf"), false, 0, 0, true))
        .collect()
}

fn names(fs: &mut ExFat<Counted>, dir: &str) -> Vec<String> {
    let mut found: Vec<String> = fs
        .read_dir(Path::new(dir.as_bytes()))
        .expect("read_dir")
        .into_iter()
        .map(|e| e.name)
        .collect();
    found.sort();
    found
}

/// A directory the kernel driver wrote with NoFatChain, whose last cluster is
/// exactly full, ends at the DataLength in its entry. Nothing marks the end on
/// disk, so the reader used to carry on into whatever cluster followed.
#[test]
fn full_contiguous_directory_stops_at_its_data_length() {
    let mut v = Volume::new(8);
    fill(
        &mut v,
        2,
        &[
            entry_set("alpha", true, 3, 512, true),
            entry_set("beta", true, 4, 512, true),
        ],
    );
    fill(&mut v, 3, &four_files("alpha"));
    fill(&mut v, 4, &four_files("beta0"));
    let (mut fs, _) = v.mount(10_000);

    let alpha = names(&mut fs, "/alpha");
    assert_eq!(alpha.len(), 4, "{alpha:?}");
    assert!(alpha.iter().all(|n| n.starts_with("alpha-")), "{alpha:?}");
    assert!(fs
        .exists(Path::new(b"/alpha/alpha-file-number-3.conf"))
        .unwrap());
    assert!(!fs
        .exists(Path::new(b"/alpha/beta0-file-number-0.conf"))
        .unwrap());
}

#[test]
fn contiguous_directory_of_two_full_clusters_lists_all_of_it() {
    let mut v = Volume::new(8);
    fill(
        &mut v,
        2,
        &[
            entry_set("alpha", true, 3, 1024, true),
            entry_set("beta", true, 5, 512, true),
        ],
    );
    fill(&mut v, 3, &four_files("alpha"));
    fill(&mut v, 4, &four_files("omega"));
    fill(&mut v, 5, &four_files("beta0"));
    let (mut fs, _) = v.mount(10_000);

    assert_eq!(names(&mut fs, "/alpha").len(), 8);
}

/// A root directory whose FAT chain loops back on itself, on a volume whose
/// ClusterCount was inflated (with a valid boot checksum) so the count-based
/// guard never trips. The listing must end on the loop, not read 256 MiB.
#[test]
fn directory_chain_loop_ends_without_waiting_for_cluster_count() {
    let mut v = Volume::new(8);
    v.write(2, 0, &[0x05; SECTOR]);
    v.set_fat(2, 2);
    v.put_u32(92, 0xFFFF_FFF0);
    v.seal();
    // The mount walks the whole root for the label and the up-case table, so the
    // loop ends it there.
    let (mounted, reads) = v.try_mount(10_000);
    let err = mounted.err().expect("a looping root is refused at mount");
    assert!(
        matches!(err, Error::Inconsistent { token: "dir_cycle" }),
        "{err:?}"
    );
    assert!(reads.get() < 100, "{} reads", reads.get());
}

#[test]
fn directory_chain_loop_through_several_clusters_is_detected() {
    let mut v = Volume::new(8);
    for c in 2..6 {
        v.write(c, 0, &[0x05; SECTOR]);
    }
    for (from, to) in [(2, 3), (3, 4), (4, 5), (5, 3)] {
        v.set_fat(from, to);
    }
    v.put_u32(92, 0xFFFF_FFF0);
    v.seal();
    // The mount walks the whole root for the label and the up-case table, so the
    // loop ends it there.
    let (mounted, reads) = v.try_mount(10_000);
    let err = mounted.err().expect("a looping root is refused at mount");
    assert!(
        matches!(err, Error::Inconsistent { token: "dir_cycle" }),
        "{err:?}"
    );
    assert!(reads.get() < 100, "{} reads", reads.get());
}

/// A file claiming 2^50 bytes on a chain that loops, read from 2^49. The skip to
/// that offset used to wait for ClusterCount (4 billion here) FAT reads.
#[test]
fn file_chain_loop_ends_while_seeking() {
    let mut v = Volume::new(8);
    fill(&mut v, 2, &[entry_set("spin", false, 3, 1 << 50, false)]);
    v.set_fat(3, 3);
    v.put_u32(92, 0xFFFF_FFF0);
    v.seal();
    let (mut fs, reads) = v.mount(10_000);
    reads.set(0);

    let mut buf = [0u8; 16];
    let err = fs
        .read_at(Path::new(b"/spin"), 1 << 49, &mut buf)
        .unwrap_err();
    assert!(
        matches!(err, Error::Inconsistent { token: "fat_cycle" }),
        "{err:?}"
    );
    assert!(reads.get() < 100, "{} reads", reads.get());
}

/// The same claim on a contiguous file: there is no FAT to read, so the skip is
/// arithmetic, and a target past the heap fails at once instead of after
/// ClusterCount (4 billion here) loop iterations.
#[test]
fn contiguous_file_seek_does_not_walk_every_cluster() {
    let mut v = Volume::new(8);
    fill(&mut v, 2, &[entry_set("far", false, 3, 1 << 50, true)]);
    v.put_u32(92, 0xFFFF_FFF0);
    v.seal();
    let (mut fs, _) = v.mount(10_000);

    let started = std::time::Instant::now();
    let mut buf = [0u8; 16];
    let err = fs
        .read_at(Path::new(b"/far"), 1 << 49, &mut buf)
        .unwrap_err();
    assert!(
        matches!(
            err,
            Error::Inconsistent {
                token: "cluster_oob"
            }
        ),
        "{err:?}"
    );
    assert!(
        started.elapsed().as_millis() < 500,
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn contiguous_file_reads_from_the_middle() {
    let mut v = Volume::new(8);
    fill(&mut v, 2, &[entry_set("data", false, 3, 3 * 512, true)]);
    for (c, byte) in [(3, 1u8), (4, 2), (5, 3)] {
        v.write(c, 0, &[byte; SECTOR]);
    }
    let (mut fs, _) = v.mount(10_000);

    let mut buf = [0u8; 4];
    assert_eq!(
        fs.read_at(Path::new(b"/data"), 512 + 510, &mut buf)
            .unwrap(),
        4
    );
    assert_eq!(buf, [2, 2, 3, 3]);
}

/// Twenty three-entry sets fill a root directory of 60 entries (four clusters).
fn root_of_twenty(v: &mut Volume) -> Vec<String> {
    for c in 2..5 {
        v.set_fat(c, c + 1);
    }
    v.set_fat(5, END_OF_CHAIN);
    let all: Vec<String> = (0..20).map(|i| format!("file{i:02}")).collect();
    let sets: Vec<Vec<u8>> = all
        .iter()
        .map(|n| entry_set(n, false, 0, 0, true))
        .collect();
    let mut at = 0;
    for set in &sets {
        let cluster = 2 + (at / SECTOR) as u32;
        v.write(cluster, at % SECTOR, set);
        at += set.len();
    }
    all
}

/// SecondaryCount is covered by the set checksum, and one damaged byte used to
/// swallow the claimed number of entries after it, siblings included.
#[test]
fn a_damaged_secondary_count_hides_only_its_own_set() {
    let mut v = Volume::new(8);
    let all = root_of_twenty(&mut v);
    v.img[Volume::cluster_at(2) + 1] = 40;
    let (mut fs, _) = v.mount(10_000);

    let listed = names(&mut fs, "/");
    assert_eq!(listed.len(), 19, "{listed:?}");
    assert!(!listed.contains(&all[0]));
}

#[test]
fn a_secondary_count_running_past_the_directory_hides_only_its_own_set() {
    let mut v = Volume::new(8);
    let all = root_of_twenty(&mut v);
    // Set 10 starts at entry 30, which is entry 14 of cluster 3. A count of 255
    // reaches past the end of the directory, and used to end the listing there.
    v.img[Volume::cluster_at(3) + 14 * 32 + 1] = 255;
    let (mut fs, _) = v.mount(10_000);

    let listed = names(&mut fs, "/");
    assert_eq!(listed.len(), 19, "{listed:?}");
    assert!(!listed.contains(&all[10]));
}

fn with_count(mut set: Vec<u8>, count: u8) -> Vec<u8> {
    set[1] = count;
    let sum = set_checksum(&set);
    set[2..4].copy_from_slice(&sum.to_le_bytes());
    set
}

/// The specification allows 18 secondaries (a stream and 17 name entries) and no
/// more, so a count of 19 is not a set even when its checksum holds.
#[test]
fn a_secondary_count_above_eighteen_is_not_a_set() {
    let mut v = Volume::new(8);
    let widest = entry_set(&"w".repeat(255), false, 0, 0, true);
    assert_eq!(widest[1], 18);
    let mut too_wide = widest.clone();
    too_wide.extend_from_slice(&[0u8; 32]);
    too_wide[32 * 19] = 0xC1;
    let too_wide = with_count(too_wide, 19);
    v.set_fat(2, 3);
    v.set_fat(3, 4);
    v.set_fat(4, END_OF_CHAIN);
    let mut at = 0;
    for set in [&widest, &entry_set("after", false, 0, 0, true), &too_wide] {
        v.write(2 + (at / SECTOR) as u32, at % SECTOR, set);
        at += set.len();
    }
    let (mut fs, _) = v.mount(10_000);

    let listed = names(&mut fs, "/");
    assert_eq!(listed, ["after".to_string(), "w".repeat(255)]);
}

/// A name a caller would turn into another path (`/`), cut short (NUL), or read
/// as the directory itself or its parent (`.` and `..`) is not listed, and a
/// lookup does not find it. Callers join the listing's names into paths.
#[test]
fn names_that_could_redirect_a_caller_are_skipped() {
    let mut v = Volume::new(8);
    v.set_fat(2, 3);
    v.set_fat(3, END_OF_CHAIN);
    let all = [
        "../secret",
        "..",
        ".",
        "a\0b",
        "a/b",
        "/",
        "ok",
        "dotted.name",
        "...",
    ];
    let mut at = 0;
    for name in all {
        v.write(
            2 + (at / SECTOR) as u32,
            at % SECTOR,
            &entry_set(name, false, 0, 0, true),
        );
        at += 96;
    }
    let (mut fs, _) = v.mount(10_000);

    assert_eq!(names(&mut fs, "/"), ["...", "dotted.name", "ok"]);
    assert!(!fs.exists(Path::new(b"/..")).unwrap());
    assert!(!fs.exists(Path::new(b"/a\0b")).unwrap());
    assert!(fs.exists(Path::new(b"/ok")).unwrap());
}
