// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright 2026 Lamco Development LLC
//! `lamexfat` — a `no_std` + `alloc` **read-only** exFAT filesystem reader for
//! UEFI bootloaders.
//!
//! exFAT is never on the UEFI ESP (always FAT32 by spec), so `lamexfat` serves
//! **removable/utility media** — reading a kernel + initrd or a boot image off an
//! exFAT-formatted USB stick or SD card, including the `> 4 GiB` payloads FAT32
//! cannot hold (stream those with [`ExFat::read_at`]; [`ExFat::read`] stops at
//! [`MAX_FILE_BYTES`]). The public surface mirrors `lamxfs::Xfs` / the `lam*` family, so a
//! bootloader `FsBackend` adapter is a one-for-one mirror of the others.
//!
//! Read-only by construction: there is no write path, allocator, or bitmap
//! mutation. Every on-disk count/offset/cluster-chain is bounds- and
//! cycle-checked, and [`ExFat::read`] caps its allocation at [`MAX_FILE_BYTES`]
//! so a hostile `DataLength` cannot drive a denial-of-boot.
//!
//! A listing from [`ExFat::read_dir`] carries each entry's size, so a caller
//! doesn't need [`ExFat::metadata`], which rescans the directory, per name. An
//! entry set that fails its checksum is skipped, and the up-case table, volume
//! label and geometry it refuses are listed in the README. [`Error`],
//! [`VbrReason`], [`EntryKind`] and [`DirEntry`] are `#[non_exhaustive]`.
//!
//! Provenance: lamexfat's own modules were written without reading the Linux
//! kernel or exfatprogs sources. Four modules (`dir`, `fat`, `upcase` and `vbr`)
//! are adapted from `exfat-slim` by David Haig
//! (`github.com/ninjasource/exfat-slim`, Apache-2.0); see `NOTICE` and the
//! per-file headers. The other modules are `MIT OR Apache-2.0`.

#![cfg_attr(not(test), no_std)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![forbid(unsafe_code)]

extern crate alloc;

mod block_read;
mod dir;
mod error;
mod exfat;
mod fat;
mod file;
mod name;
mod path;
mod resolve;
mod upcase;
mod vbr;

pub use block_read::BlockRead;
pub use error::{Error, VbrReason};
pub use exfat::{DirEntry, EntryKind, ExFat, Metadata, MAX_FILE_BYTES};
pub use path::Path;
