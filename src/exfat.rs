// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright 2026 Lamco Development LLC
//! The public `ExFat<R>` handle and its result types.

use alloc::{string::String, vec, vec::Vec};

use crate::{
    block_read::{read_exact, BlockRead},
    dir::{self, EntrySet},
    error::{Error, Result, VbrReason},
    file, name,
    path::Path,
    resolve,
    upcase::Upcase,
    vbr::{self, Geometry},
};

/// Largest file [`ExFat::read`] will allocate up front. A hostile StreamExtension
/// can declare a multi-GiB `DataLength` while occupying no clusters; this cap
/// refuses the allocation rather than letting it abort the boot (mirrors lamboot's
/// `MAX_BOOT_FILE_BYTES`). [`ExFat::read_at`] streams into a caller-sized buffer
/// and is unaffected.
pub const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;

/// The kind of a directory entry.
///
/// Marked `#[non_exhaustive]`, so a variant can be added without a breaking
/// change. A `match` outside the crate needs a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EntryKind {
    Regular,
    Directory,
    Other,
}

/// Inode-equivalent metadata from a directory entry set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metadata {
    size: u64,
    kind: EntryKind,
}

impl Metadata {
    /// File size in bytes (`DataLength`). A directory reports the length of its
    /// entries on disk, and the root is 0.
    pub fn size(&self) -> u64 {
        self.size
    }
    pub fn is_file(&self) -> bool {
        self.kind == EntryKind::Regular
    }
    pub fn is_dir(&self) -> bool {
        self.kind == EntryKind::Directory
    }
    pub fn kind(&self) -> EntryKind {
        self.kind
    }
}

/// A directory entry. `name` is the decoded (lossy-UTF-8) file name.
///
/// `size` is the `DataLength` of the entry set the listing decoded, which is what
/// [`ExFat::metadata`] reports for the same path, so a listing needs no `metadata`
/// call per entry (each one rescans the directory).
///
/// Marked `#[non_exhaustive]`, so a field can be added without a breaking change.
/// Only the crate builds a `DirEntry`, from [`ExFat::read_dir`]; outside it, read the
/// fields, and match with `..`.
///
/// ```
/// fn is_empty_file(entry: lamexfat::DirEntry) -> bool {
///     let lamexfat::DirEntry { size, .. } = entry;
///     size == 0
/// }
/// ```
///
/// ```compile_fail,E0639
/// let _ = lamexfat::DirEntry {
///     name: String::new(),
///     kind: lamexfat::EntryKind::Regular,
///     first_cluster: 0,
///     size: 0,
/// };
/// ```
///
/// ```compile_fail,E0638
/// fn names(entry: lamexfat::DirEntry) -> String {
///     let lamexfat::DirEntry { name, kind: _, first_cluster: _, size: _ } = entry;
///     name
/// }
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct DirEntry {
    pub name: String,
    pub kind: EntryKind,
    pub first_cluster: u32,
    pub size: u64,
}

/// A mounted, read-only exFAT volume.
pub struct ExFat<R: BlockRead> {
    reader: R,
    geo: Geometry,
    upcase: Upcase,
    label: Option<String>,
}

impl<R: BlockRead> ExFat<R> {
    /// Mount: read + validate the boot sector (magic, geometry, boot-region
    /// checksum), cache geometry, scan the whole root directory for the up-case
    /// table and the volume label, and load the table. `device_size_bytes` is
    /// accepted for parity / future bounds checks.
    pub fn open(mut reader: R, _device_size_bytes: u64) -> Result<Self> {
        // The Backup Boot Region (sectors 12 to 23) is a copy of the main one,
        // there for when the main region is damaged.
        let geo = match boot_region(&mut reader, 0, None) {
            Ok(geo) => geo,
            Err(main @ Error::BadVbr(_)) => backup_boot_region(&mut reader).ok_or(main)??,
            Err(e) => return Err(e),
        };

        let meta = dir::scan_root_meta(&mut reader, &geo)?;
        let upcase = match meta.upcase {
            Some(entry) => Upcase::load(&mut reader, &geo, &entry)?,
            None => Upcase::ascii(),
        };
        // A formatter that always writes the whole 11-unit field pads it with NUL
        // units, which Linux drops, and a label of nothing but padding is no label.
        let label = meta
            .label
            .as_deref()
            .map(|units| {
                let end = units.iter().rposition(|&u| u != 0).map_or(0, |p| p + 1);
                name::decode_lossy(&units[..end])
            })
            .filter(|s| !s.is_empty());

        Ok(Self {
            reader,
            geo,
            upcase,
            label,
        })
    }

    /// The 32-bit Volume Serial Number (what `exfatlabel`/`blkid` report).
    pub fn volume_serial(&self) -> u32 {
        self.geo.volume_serial
    }

    /// The volume label, or `None` if unset.
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    /// Metadata for `path`. The root (`/`) is reported as a zero-size directory.
    pub fn metadata(&mut self, path: Path<'_>) -> Result<Metadata> {
        match resolve::resolve(&mut self.reader, &self.geo, &self.upcase, path)? {
            None => Ok(Metadata {
                size: 0,
                kind: EntryKind::Directory,
            }),
            Some(es) => Ok(Metadata {
                size: es.data_length,
                kind: kind_of(&es),
            }),
        }
    }

    /// Whether `path` resolves to an entry.
    pub fn exists(&mut self, path: Path<'_>) -> Result<bool> {
        match resolve::resolve(&mut self.reader, &self.geo, &self.upcase, path) {
            Ok(_) => Ok(true),
            Err(Error::NotFound { .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Read a regular file's full contents (capped at [`MAX_FILE_BYTES`]).
    pub fn read(&mut self, path: Path<'_>) -> Result<Vec<u8>> {
        let es = self.regular_entry(path)?;
        if es.data_length > MAX_FILE_BYTES {
            return Err(Error::FileTooLarge {
                size: es.data_length,
                max: MAX_FILE_BYTES,
            });
        }
        let cap = usize::try_from(es.data_length).map_err(|_| Error::FileTooLarge {
            size: es.data_length,
            max: MAX_FILE_BYTES,
        })?;
        let mut out = vec![0u8; cap];
        let n = file::read_at(&mut self.reader, &self.geo, &es, 0, &mut out)?;
        out.truncate(n);
        Ok(out)
    }

    /// Read up to `buf.len()` bytes of a regular file from `offset` (0 = EOF).
    pub fn read_at(&mut self, path: Path<'_>, offset: u64, buf: &mut [u8]) -> Result<usize> {
        let es = self.regular_entry(path)?;
        file::read_at(&mut self.reader, &self.geo, &es, offset, buf)
    }

    /// Enumerate the entries of a directory (the root for `/`).
    pub fn read_dir(&mut self, path: Path<'_>) -> Result<Vec<DirEntry>> {
        let (cluster, contiguous, length) =
            match resolve::resolve(&mut self.reader, &self.geo, &self.upcase, path)? {
                None => (self.geo.root_cluster, false, None),
                Some(es) if es.is_dir => (es.first_cluster, es.contiguous, Some(es.data_length)),
                Some(_) => {
                    return Err(Error::NotFound {
                        component: "not a directory",
                    })
                }
            };
        let entries = dir::read_entries(&mut self.reader, &self.geo, cluster, contiguous, length)?;
        let mut out = Vec::with_capacity(entries.len());
        for es in entries {
            out.push(DirEntry {
                name: name::decode_lossy(&es.name),
                kind: kind_of(&es),
                first_cluster: es.first_cluster,
                size: es.data_length,
            });
        }
        Ok(out)
    }

    /// Resolve `path` to a regular-file entry set, erroring on the root or a
    /// directory.
    fn regular_entry(&mut self, path: Path<'_>) -> Result<EntrySet> {
        let es = resolve::resolve(&mut self.reader, &self.geo, &self.upcase, path)?
            .ok_or(Error::NotARegularFile)?;
        if es.is_dir {
            return Err(Error::NotARegularFile);
        }
        Ok(es)
    }
}

fn kind_of(es: &EntrySet) -> EntryKind {
    if es.is_dir {
        EntryKind::Directory
    } else {
        EntryKind::Regular
    }
}

/// Read and check the 12-sector boot region at byte `start`: parse its boot
/// sector, then verify the checksum in its last sector. With `bps`, the
/// region must declare that sector size (it located the backup region).
fn boot_region<R: BlockRead>(reader: &mut R, start: u64, bps: Option<u32>) -> Result<Geometry> {
    let mut sec0 = [0u8; 512];
    read_exact(reader, start, &mut sec0, "io_vbr")?;
    let geo = vbr::parse(&sec0)?;
    if bps.is_some_and(|b| b != geo.bytes_per_sector) {
        return Err(Error::BadVbr(VbrReason::BadGeometry));
    }
    let sector = geo.bytes_per_sector as usize;
    let mut region = vec![0u8; sector * 12];
    read_exact(reader, start, &mut region, "io_vbr")?;
    vbr::verify_boot_checksum(&region, sector)?;
    Ok(geo)
}

/// The backup region starts 12 sectors in, and with the main boot sector
/// unreadable the sector size is unknown, so each size exFAT allows is tried.
/// `None` when no backup region checks out; a backup region that parses but
/// names a refused feature returns that refusal.
fn backup_boot_region<R: BlockRead>(reader: &mut R) -> Option<Result<Geometry>> {
    for bps in [512u32, 1024, 2048, 4096] {
        match boot_region(reader, 12 * u64::from(bps), Some(bps)) {
            Ok(geo) => return Some(Ok(geo)),
            Err(Error::BadVbr(_) | Error::Io { .. }) => {}
            Err(e) => return Some(Err(e)),
        }
    }
    None
}
