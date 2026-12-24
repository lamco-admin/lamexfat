//! Hostile and damaged input, one probe per test, on volumes laid out by hand. Each
//! probe runs on its own thread with a 20-second limit and a read budget, and a counting
//! allocator records the largest single allocation it made. A panic, a timeout, a
//! runaway read count or an allocation above `ALLOC_LIMIT` fails the test. What a probe
//! returns doesn't matter as long as it's a typed error, a bounded read or a clean mount.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    rc::Rc,
    sync::mpsc,
    time::Duration,
};

use lamexfat::{BlockRead, Error, ExFat, Path};

thread_local! {
    static BIGGEST: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: forwards every call to the system allocator unchanged; the thread-local
// counter is a const-initialized Cell, so touching it can't allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let _ = BIGGEST.try_with(|b| b.set(b.get().max(l.size())));
        // SAFETY: same layout and pointer the caller gave us.
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let _ = BIGGEST.try_with(|b| b.set(b.get().max(l.size())));
        // SAFETY: same layout and pointer the caller gave us.
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: same layout and pointer the caller gave us.
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let _ = BIGGEST.try_with(|b| b.set(b.get().max(n)));
        // SAFETY: same layout and pointer the caller gave us.
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The largest allocation a probe on a small volume may make: the 256 MiB file cap is
/// refused before it's allocated, and a directory read is capped at the same size.
const ALLOC_LIMIT: usize = 64 << 20;

fn probe<F: FnOnce() + Send + 'static>(f: F) {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        BIGGEST.with(|b| b.set(0));
        f();
        let _ = tx.send(BIGGEST.with(Cell::get));
    });
    match rx.recv_timeout(Duration::from_secs(20)) {
        Ok(big) => {
            eprintln!("largest single allocation: {big}");
            assert!(big <= ALLOC_LIMIT, "allocated {big} bytes at once");
        }
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("hung for 20 seconds"),
        Err(mpsc::RecvTimeoutError::Disconnected) => panic!("panicked"),
    }
}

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

/// Does everything a bootloader does with a mounted volume: lists the root, resolves a
/// few paths, reads the files it finds. Errors are fine; panics and hangs aren't.
fn exercise(fs: &mut ExFat<Counted>) {
    let _ = fs.label();
    let _ = fs.volume_serial();
    for dir in ["/", "/a", "/a/b", "/dir", "/boot"] {
        if let Ok(list) = fs.read_dir(Path::new(dir.as_bytes())) {
            for e in list.iter().take(64) {
                let child = format!("{}/{}", dir.trim_end_matches('/'), e.name);
                let p = Path::new(child.as_bytes());
                let _ = fs.metadata(p);
                let mut buf = vec![0u8; 3000];
                let _ = fs.read_at(p, 0, &mut buf);
                let _ = fs.read_at(p, u64::MAX - 10, &mut buf);
                let _ = fs.read_at(p, 1 << 40, &mut buf);
                let _ = fs.read(p);
            }
        }
    }
    let _ = fs.exists(Path::new(b"/file"));
}

fn tiny_with_files() -> Volume {
    let mut v = Volume::new(8);
    fill(
        &mut v,
        2,
        &[
            entry_set("file", false, 3, 700, false),
            entry_set("dir", true, 4, 512, false),
            entry_set("a", true, 2, 512, false),
        ],
    );
    v.set_fat(3, 5);
    v.set_fat(5, END_OF_CHAIN);
    v.set_fat(4, END_OF_CHAIN);
    v
}

fn run(v: Volume) {
    probe(move || {
        if let Ok(mut fs) = v.mount() {
            exercise(&mut fs);
        }
    });
}

#[test]
fn truncated_images_are_refused_or_read_with_errors() {
    let v = tiny_with_files();
    for cut in [
        0usize, 1, 11, 36, 100, 511, 512, 513, 4096, 8192, 12288, 16384, 16385, 17000,
    ] {
        let mut v = v.clone();
        v.img.truncate(cut.min(v.img.len()));
        run(v);
    }
}

#[test]
fn boot_sector_fields_at_zero_and_at_absurd_values() {
    // (offset, width in bytes, value)
    let fields: &[(usize, usize, u64)] = &[
        (108, 1, 0),
        (108, 1, 255),
        (108, 1, 8),
        (108, 1, 13),
        (109, 1, 16),
        (109, 1, 26),
        (109, 1, 255),
        (109, 1, 17),
        (92, 4, 0xFFFF_FFFF),
        (92, 4, 0),
        (92, 4, 0x8000_0000),
        (92, 4, 1),
        (84, 4, 0),
        (84, 4, 0xFFFF_FFFF),
        (80, 4, 0),
        (80, 4, 23),
        (80, 4, 0xFFFF_FFFF),
        (88, 4, 0),
        (88, 4, 0xFFFF_FFFF),
        (88, 4, 0x7FFF_FFFF),
        (88, 4, 100_000),
        (96, 4, 0),
        (96, 4, 1),
        (96, 4, 3),
        (96, 4, 10),
        (96, 4, 0xFFFF_FFFF),
        (72, 8, 0),
        (72, 8, u64::MAX),
        (110, 1, 0),
        (110, 1, 255),
        (110, 1, 2),
        (104, 2, 0x0000),
        (104, 2, 0x0100),
        (104, 2, 0x0101),
        (104, 2, 0x0200),
        (104, 2, 0xFFFF),
        (106, 2, 0xFFFF),
        (112, 1, 255),
        (64, 8, u64::MAX),
        (11, 8, 1),
    ];
    for &(at, width, value) in fields {
        let mut v = tiny_with_files();
        v.img[at..at + width].copy_from_slice(&value.to_le_bytes()[..width]);
        v.seal();
        run(v);
    }
}

#[test]
fn every_boot_sector_byte_flipped() {
    for at in 0..512 {
        let mut v = tiny_with_files();
        v.img[at] ^= 0xFF;
        run(v.clone());
        v.seal();
        run(v);
    }
}

#[test]
fn cluster_count_of_four_billion_on_a_tiny_image() {
    let mut v = tiny_with_files();
    v.put_u32(92, 0xFFFF_FFF0);
    v.seal();
    run(v);
}

#[test]
fn a_root_chain_that_loops() {
    let mut v = Volume::new(8);
    v.set_fat(2, 3);
    v.set_fat(3, 2);
    fill(&mut v, 2, &[entry_set("x", false, 0, 0, false)]);
    for c in [2u32, 3] {
        for k in 0..SECTOR / 32 {
            v.write(c, 32 * k, &[0x85]);
        }
    }
    run(v);
}

#[test]
fn a_file_chain_that_loops_and_one_that_runs_off_the_fat() {
    let mut v = tiny_with_files();
    v.set_fat(3, 5);
    v.set_fat(5, 3);
    run(v.clone());
    v.set_fat(5, 0xFFFF_FFF0);
    run(v.clone());
    v.set_fat(5, 100_000);
    run(v);
}

#[test]
fn a_directory_tree_that_nests_into_itself_ten_thousand_deep() {
    let v = tiny_with_files();
    probe(move || {
        let mut fs = v.mount().expect("mount");
        let path = "/a".repeat(10_000);
        let _ = fs.metadata(Path::new(path.as_bytes()));
        let _ = fs.read_dir(Path::new(path.as_bytes()));
        let path = "/a".repeat(200_000);
        let _ = fs.exists(Path::new(path.as_bytes()));
    });
}

#[test]
fn entry_sets_with_extreme_counts_and_lengths() {
    let mut v = Volume::new(8);
    let mut s255 = entry_set("x", false, 3, 10, false);
    s255[1] = 255;
    let mut short_names = entry_set(&"n".repeat(30), false, 3, 10, false);
    short_names[35] = 255;
    reseal(&mut short_names);
    let mut no_stream = entry_set("nostream", false, 3, 10, false);
    no_stream[32] = 0xC1;
    reseal(&mut no_stream);
    let past_heap = entry_set("pastheap", false, 0xFFFF_FFF0, 100, false);
    let past_heap_c = entry_set("pastheapc", false, 0xFFFF_FFF0, 100, true);
    let huge = entry_set("huge", false, 3, 1 << 63, false);
    let huge_c = entry_set("hugec", false, 3, 1 << 63, true);
    let huge_dir = entry_set("hugedir", true, 3, 1 << 63, true);
    let mut orphan = vec![0u8; 32];
    orphan[0] = 0xC1;
    fill(
        &mut v,
        2,
        &[
            s255,
            short_names,
            no_stream,
            past_heap,
            past_heap_c,
            huge,
            huge_c,
            huge_dir,
            orphan.clone(),
            orphan,
        ],
    );
    probe(move || {
        let mut fs = v.mount().expect("mount");
        let names: Vec<String> = fs
            .read_dir(Path::new(b"/"))
            .expect("root lists")
            .into_iter()
            .map(|e| e.name)
            .collect();
        for n in names {
            let p = format!("/{n}");
            let mut buf = vec![0u8; 100_000];
            let _ = fs.read_at(Path::new(p.as_bytes()), 0, &mut buf);
            let _ = fs.read(Path::new(p.as_bytes()));
            let _ = fs.read_dir(Path::new(p.as_bytes()));
        }
    });
}

fn with_upcase(v: &mut Volume, checksum: u32, first: u32, len: u64) {
    let mut e = [0u8; 32];
    e[0] = 0x82;
    e[4..8].copy_from_slice(&checksum.to_le_bytes());
    e[20..24].copy_from_slice(&first.to_le_bytes());
    e[24..32].copy_from_slice(&len.to_le_bytes());
    v.write(2, 0, &e);
}

fn upcase_checksum(raw: &[u8]) -> u32 {
    raw.iter()
        .fold(0u32, |s, &b| s.rotate_right(1).wrapping_add(u32::from(b)))
}

#[test]
fn up_case_tables_that_lie() {
    let words = |ws: &[u16]| -> Vec<u8> { ws.iter().flat_map(|w| w.to_le_bytes()).collect() };
    let cases: Vec<(&str, Vec<u8>, Option<u64>)> = vec![
        (
            "self-referential run",
            words(&[0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF]),
            None,
        ),
        (
            "run past 65536",
            words(&[0xFFFF, 0xFFFF, 0xFFFF, 0x0010]),
            None,
        ),
        ("trailing marker", words(&[0x41, 0xFFFF]), None),
        ("one word", words(&[0x41]), None),
        (
            "length claims more than the chain holds",
            words(&[0x41; 200]),
            Some(1 << 20),
        ),
        ("length odd", words(&[0x41; 4]), Some(7)),
        ("length zero", words(&[0x41; 4]), Some(0)),
        ("length 2 GiB", words(&[0x41; 4]), Some(1 << 31)),
        ("length 2^63", words(&[0x41; 4]), Some(1 << 63)),
    ];
    for (_, raw, claimed) in cases {
        let mut v = Volume::new(8);
        v.write(3, 0, &raw[..raw.len().min(SECTOR)]);
        v.set_fat(3, END_OF_CHAIN);
        let len = claimed.unwrap_or(raw.len() as u64);
        with_upcase(&mut v, upcase_checksum(&raw), 3, len);
        run(v.clone());
        with_upcase(&mut v, 0xDEAD_BEEF, 3, len);
        run(v);
    }
}

#[test]
fn an_up_case_table_on_a_chain_that_loops_or_points_outside() {
    for first in [0u32, 1, 2, 3, 8, 9, 0xFFFF_FFFF] {
        let mut v = Volume::new(8);
        v.set_fat(3, 4);
        v.set_fat(4, 3);
        with_upcase(&mut v, 0, first, 100_000);
        run(v);
    }
}

#[test]
fn a_bitmap_entry_past_the_heap_is_never_followed() {
    let mut v = Volume::new(8);
    let mut e = [0u8; 32];
    e[0] = 0x81;
    e[20..24].copy_from_slice(&0xFFFF_FF00u32.to_le_bytes());
    e[24..32].copy_from_slice(&u64::MAX.to_le_bytes());
    v.write(2, 0, &e);
    fill_after(&mut v, 32);
    probe(move || {
        let mut fs = v
            .mount()
            .expect("a bitmap entry nobody reads can't stop a mount");
        let _ = fs.read_dir(Path::new(b"/"));
    });
}

fn fill_after(v: &mut Volume, at: usize) {
    let set = entry_set("file", false, 3, 5, false);
    v.write(2, at, &set);
}

#[test]
fn a_volume_label_with_every_count() {
    for count in [0u8, 1, 11, 12, 100, 255] {
        let mut v = Volume::new(8);
        let mut e = [0u8; 32];
        e[0] = 0x83;
        e[1] = count;
        for k in 0..15 {
            e[2 + 2 * k..4 + 2 * k].copy_from_slice(&(0x41u16 + k as u16).to_le_bytes());
        }
        v.write(2, 0, &e);
        run(v);
    }
}

#[test]
fn control_the_hand_built_volume_mounts_and_reads() {
    let mut fs = tiny_with_files().mount().expect("mount");
    let names: Vec<String> = fs
        .read_dir(Path::new(b"/"))
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(names, ["file", "dir", "a"]);
    let mut buf = vec![0u8; 700];
    assert_eq!(fs.read_at(Path::new(b"/file"), 0, &mut buf).unwrap(), 700);
    assert!(fs.exists(Path::new(b"/A/A/a/FILE")).unwrap());
}

/// A name with an unpaired surrogate is listed with U+FFFD in its place, and a lookup by
/// that listed name finds nothing: the listing offers a name the caller can't open.
#[test]
fn a_name_with_a_lone_surrogate_is_listed_but_cant_be_opened() {
    let mut v = Volume::new(8);
    let mut set = entry_set("ab", false, 0, 0, true);
    set[64 + 2..64 + 4].copy_from_slice(&0xD800u16.to_le_bytes());
    reseal(&mut set);
    fill(&mut v, 2, &[set]);
    let mut fs = v.mount().expect("mount");
    let listed: Vec<String> = fs
        .read_dir(Path::new(b"/"))
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(listed, ["\u{FFFD}b"]);
    assert!(!fs.exists(Path::new("/\u{FFFD}b".as_bytes())).unwrap());
}
