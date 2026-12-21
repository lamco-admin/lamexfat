# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed

- **A full contiguous directory was read past its end.** A directory written
  with `NoFatChain`, as the Linux driver does, whose last cluster is exactly
  full has no end-of-directory marker and no FAT chain end, so listing it
  returned the entries of whatever cluster followed (a sibling directory's
  files, or an error from running on through file data). The directory's
  length is the `DataLength` in its parent's entry, and the walk stops there.
  A directory with `DataLength` 0 lists as empty. The root has no such entry
  and still ends at its chain or its marker.

## [0.1.2] - 2026-10-15

### Changed

- **The license field states the vendored files' license.** `src/dir.rs`,
  `src/fat.rs`, `src/upcase.rs` and `src/vbr.rs` come from exfat-slim and are
  Apache-2.0 only, as their SPDX headers and `NOTICE` already said, but the
  crate declared `MIT OR Apache-2.0`, which offered them under MIT too. The
  field is `(MIT OR Apache-2.0) AND Apache-2.0` now, and the README's license
  section says which files are which. Nothing in the code changed.

## [0.1.1] - 2026-10-15

### Fixed

- **Names outside ASCII didn't match case-insensitively.** Only the first 128
  entries of the up-case table were read, as raw words. The whole table is
  read now, along its cluster chain, its `TableChecksum` verified and its
  compressed runs (`0xFFFF` and a length) expanded, so `été.conf` finds
  `ÉTÉ.CONF`. A formatter that compresses the ASCII range would also have
  broken ASCII lookups before.
- **TexFAT volumes read through the wrong FAT.** With two FATs, VolumeFlags
  can make the second one current; lamexfat always read the first. TexFAT is
  refused now as `UnsupportedFeature("texfat")`.
- **A FileSystemRevision other than 1.x was read anyway.** The spec has a
  reader refuse it; it's `UnsupportedFeature("fs_revision")` now.

### Added

- **The Backup Boot Region** (sectors 12 to 23) is used when the main boot
  region fails its magic, geometry or checksum checks. If both fail, the main
  region's error is reported.
- A fixture written through the Linux exFAT driver with Latin, Greek and
  Cyrillic names (`tests/fixtures/regenerate-names.sh`), and tests that patch
  its boot regions. Four of the five fail on 0.1.0.

### Changed

- Test-only dependencies move to `ruzstd` 0.9.1 (RUSTSEC-2026-0344) and
  `sha2` 0.11, Debian's version.
- The description names Lamco Development LLC, the README links the LamBoot
  site and docs and no longer calls the crate unfinished, LICENSE-APACHE
  carries the full license text, and CI runs weekly and builds for
  `x86_64-unknown-uefi`.

## [0.1.0] - 2026-06-06

Initial release: a `no_std` + `alloc` **read-only** exFAT reader for UEFI
bootloaders and removable/utility media.

### Added

- **Mount** (`ExFat::open`): boot-sector (VBR) parse with geometry range/sanity
  rejects, the 11-sector Main-Boot-Region checksum, root-directory metadata scan
  (up-case table + volume label), and up-case table load.
- **Read API** mirroring the `lam*` family: `read`, `read_at`, `read_dir`,
  `metadata`, `exists`, `label`, `volume_serial`, over a caller-supplied
  `BlockRead`.
- **Cluster chains**: both FAT-follow and `NoFatChain` (contiguous) streams, with
  `ValidDataLength` zero-fill and per-walk cycle guards.
- **Directory entry sets** (File `0x85` + StreamExtension `0xC0` + FileName
  `0xC1`) validated by `SetChecksum`; case-insensitive name lookup through the
  volume up-case table.
- **Denial-of-boot hardening**: every on-disk count/offset/chain is bounds- and
  cycle-checked with checked arithmetic; `read` caps its allocation at
  `MAX_FILE_BYTES` (256 MiB) so a hostile `DataLength` cannot abort the boot.
  `forbid(unsafe_code)`.
- **Tests**: per-module unit tests, an oracle suite that reads a real
  `mkfs.exfat` image byte-for-byte against kernel SHA-256s, a read-cap
  denial-of-boot test, and `cargo-fuzz` targets (`open`, `walk`, `path`).

### Attribution

- The on-disk parsing core is adapted from
  [`exfat-slim`](https://github.com/ninjasource/exfat-slim) (Apache-2.0); those
  modules carry `Apache-2.0` SPDX headers. New code is `MIT OR Apache-2.0`. See
  `NOTICE`.
