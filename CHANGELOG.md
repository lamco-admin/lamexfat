# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0] - 2026-12-24

This release is a 0.2.0, not a 0.1.3. `Error`, `VbrReason`, `EntryKind` and
`DirEntry` become `#[non_exhaustive]`, which breaks a `match` on the three enums
without a wildcard arm and any struct expression or pattern without `..` for
`DirEntry`, and `DirEntry` gains a public `size` field. Below 1.0 a breaking
change takes the minor number. `cargo semver-checks` against 0.1.2 reports
two lints, `enum_marked_non_exhaustive` (the three enums) and
`struct_marked_non_exhaustive` (`DirEntry`, which also covers its added field),
and the fixes alone would have passed as a patch. The behavior changes below need no code change from
callers that already handle `Error`.

### Breaking

- `Error`, `VbrReason`, `EntryKind` and `DirEntry` are `#[non_exhaustive]`. Add a
  `_` arm to a `match` on the three enums, and `..` to a `DirEntry` pattern.
  Only the crate builds a `DirEntry`, from `ExFat::read_dir`, so there's no
  public constructor, and a struct expression outside the crate no longer
  compiles.
- `DirEntry` has a new public field, `size: u64`, the entry's `DataLength`.
- Mount reads the root directory's whole chain, not its first cluster. A root
  whose chain loops, or can't be read to its end, is refused at mount with the
  typed error (`dir_cycle`, `cluster_oob`, `io_dir`) a listing returned before.
  No path could be resolved through such a root. A mount that failed to read the
  root's first cluster reports `io_dir` where it reported `io_root`.

### Fixed

- **Names holding `/` or NUL, and the names `.` and `..`, were listed.** A
  volume could hold `../secret` or `a/b`, which a caller joining the listing's
  names into paths resolves as other components, or `a\0b`, which a C string
  cuts short. These entries are skipped now, in listings and in lookups. No
  traversal was possible inside this crate, whose lookups already ignored `.`
  and compared `..` as a literal name.
- **One damaged `SecondaryCount` hid up to 255 following entries.** A
  directory entry set that failed its checksum was skipped by the number of
  entries it claimed, so one flipped byte in that count swallowed the
  siblings after it (in a test, 14 of 20 files), and a count running past the
  end of the directory ended the listing. The walk now resumes at the next
  entry after a set that doesn't check out. A count above 18, the most the
  specification allows (a stream entry and 17 name entries), isn't treated as
  a set at all, so a directory full of such entries can't cost a checksum over
  255 entries each.
- **`read_at` at a large offset on a looping file chain didn't return.** A
  file claiming a huge `DataLength` on a chain that points at itself, on a
  volume whose `ClusterCount` was rewritten to 4 billion, spent up to 4
  billion FAT reads skipping to the requested offset (120 seconds and still
  running at offset 2^49). The skip now stops at the first cluster the chain
  revisits with `Inconsistent { token: "fat_cycle" }`. The skip along a
  contiguous (`NoFatChain`) file is arithmetic instead of a loop over every
  cluster.
- **A looping directory chain could make mounting-time lookups allocate 512
  MiB.** A directory whose FAT chain points back at itself, on a volume whose
  `ClusterCount` was rewritten (with a valid boot checksum) to 4 billion, ran
  past the count-based cycle guard and was stopped only by the 256 MiB
  directory cap, after the buffer had grown to ask for 512 MiB. On a UEFI
  heap that is an aborted boot, reachable by any path lookup on an inserted
  stick. The walk now recognizes a chain that returns to a cluster it passed,
  whatever `ClusterCount` says, and fails with `Inconsistent { token:
  "dir_cycle" }` within a few reads.
- **A full contiguous directory was read past its end.** A directory written
  with `NoFatChain`, as the Linux driver does, whose last cluster is exactly
  full has no end-of-directory marker and no FAT chain end, so listing it
  returned the entries of whatever cluster followed (a sibling directory's
  files, or an error from running on through file data). The directory's
  length is the `DataLength` in its parent's entry, and the walk stops there.
  A directory with `DataLength` 0 lists as empty. The root has no such entry
  and still ends at its chain or its marker.
- **A directory on a FAT chain was cut at its `DataLength`.** The fix for a full
  contiguous directory applied the parent entry's `DataLength` to every
  directory. With the `DataLength` of a 19-cluster, 60-file chained directory set
  to 1,024 bytes, Linux lists 60 files and lamexfat listed 6 with no error. Only
  a NoFatChain directory has no other end. A directory on a FAT chain is read to
  the end of its chain, which the cycle guard and the directory cap bound, and a
  `DataLength` of 0 is still an empty directory, as Linux treats it.
- **A volume label padded with NUL units came back with them.** A label written
  with `CharacterCount` 11 and unused units zero, which Linux shows without the
  padding, was returned as the letters and the NULs, and a label of only
  padding as eleven NULs. Trailing NUL units are dropped now, and an empty
  result is no label.
- **The label and the up-case table were looked for in the root's first cluster
  only.** All four exfatprogs versions write both there, but a relabel on a root
  that has grown past one cluster can leave the label entry later (Linux
  reports it, lamexfat showed no label), and an up-case entry in a later
  cluster was never loaded, so names outside ASCII stopped matching
  case-insensitively with no error. Mount now scans the root's whole chain.

### Added

- `DirEntry::size`, so a listing doesn't need `metadata` per entry. `metadata`
  rescans the whole directory on every call: on a 5,000-file directory with 4 KiB
  clusters, a listing followed by `metadata` for each entry was 1,960,000 block
  reads (3.9 GB) against 392 for the listing.
- `scripts/real-images`, the by-hand check that formats volumes with
  `mkfs.exfat`, fills them through Linux's exfat driver, and compares lamexfat
  with that driver entry by entry. It needs root, exfatprogs and python3, and
  isn't a CI job. The `audit_exfat` and `audit_cost` examples and the
  `audit_defects`, `audit_hostile`, `real_images`, `dir_entry_size` and
  `non_exhaustive_enums` tests go with it. No fixture images are added.

### Changed

- The README says what lamexfat reads, refuses and ignores, adds a "Checked
  against" table, and says that `read` stops at 256 MiB while `read_at` streams
  larger files. A set that fails its checksum is skipped, and a volume with no
  up-case table, or one holding only ASCII, folds ASCII only.
- The "Checked against" section also covers volumes formatted by Windows 11, read
  after a clean shutdown and after a power cut, and says that a BitLocker volume
  is refused with `BadVbr(BadMagic)`.
- `Metadata::size` is documented as it behaves: A directory reports its
  `DataLength`, and only the root is 0.
- **Provenance.** Every file under `src/` carries a copyright notice, SPDX line
  kept. The four files adapted from exfat-slim (`dir.rs`, `fat.rs`, `upcase.rs`
  and `vbr.rs`) say "Adapted from exfat-slim by David Haig (Apache-2.0);
  modifications Copyright 2026 Lamco Development LLC", and the others say
  "Copyright 2026 Lamco Development LLC". The fuzz crate and
  `tests/denial_of_boot.rs`, which already had an SPDX line, get the same
  copyright line. `NOTICE` names David Haig, the author
  in exfat-slim's `Cargo.toml`, and its repository. The copyright year in
  `LICENSE-MIT` and `LICENSE-APACHE` is 2026, the year of the first commit. The
  README and the crate docs no longer call exfat-slim a clean-room reader, which
  its own documentation never said. They say that lamexfat's own modules were
  written without reading the Linux kernel or exfatprogs sources, and that four
  modules are adapted from exfat-slim.
- `homepage` is the lamco.ai lamexfat page. The references to a template and a
  standards document at the top of `ci.yml`, `deny.toml`, `clippy.toml`, `.rustfmt.toml`
  and `.editorconfig` are gone. The configuration itself is unchanged.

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
