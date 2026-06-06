# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
