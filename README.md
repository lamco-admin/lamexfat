# lamexfat

[![Crates.io](https://img.shields.io/crates/v/lamexfat.svg)](https://crates.io/crates/lamexfat)
[![Docs.rs](https://docs.rs/lamexfat/badge.svg)](https://docs.rs/lamexfat)
[![CI](https://github.com/lamco-admin/lamexfat/actions/workflows/ci.yml/badge.svg)](https://github.com/lamco-admin/lamexfat/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-(MIT%20OR%20Apache--2.0)%20AND%20Apache--2.0-blue.svg)](#license)
[![Website](https://img.shields.io/badge/website-lamco.ai-blue.svg)](https://lamco.ai/open-source/lamboot-filesystems/lamexfat/)

A `no_std` read-only exFAT reader for UEFI bootloaders, from Lamco Development
LLC.

`lamexfat` reads the exFAT on-disk format (boot region, FAT, cluster heap,
directory entry sets, up-case table) over a byte source, exposing a read-only
volume a bootloader can traverse to find a kernel and initramfs, including the
files over 4 GiB FAT32 can't hold (`read_at` streams them; `read` stops at
256 MiB). Read-only by construction. The motivating
target is removable media: SD cards and USB sticks formatted exFAT.

- **Website:** [lamexfat](https://lamco.ai/open-source/lamboot-filesystems/lamexfat/) and [LamBoot](https://lamco.ai/products/lamboot/), the bootloader lamexfat is maintained for
- **Documentation:** [docs.rs/lamexfat](https://docs.rs/lamexfat) and the [LamBoot docs](https://lamco.ai/products/lamboot/docs/)
- **Repository:** [github.com/lamco-admin/lamexfat](https://github.com/lamco-admin/lamexfat)
- **Company:** [Lamco Development LLC](https://lamco.ai/)

## What it reads

- Files and directories through FAT chains and contiguous (NoFatChain)
  allocations, honouring `ValidDataLength`, with every entry set's checksum
  verified. A set that fails its checksum is skipped, so that file doesn't
  appear.
- A directory on a FAT chain is read to the end of its chain whatever its
  `DataLength` says, as Linux reads it. A NoFatChain directory has no other end
  and stops at its `DataLength`.
- Case-insensitive lookups through the volume's whole up-case table
  (compressed or not, checksum verified), so names outside ASCII match too. A
  volume with no table, or one holding only ASCII, folds ASCII only.
- The volume label and the up-case table wherever they sit in the root
  directory, not only in its first cluster. A label's trailing NUL padding is
  dropped, and a label of nothing but padding is no label.
- The Backup Boot Region when the main one is damaged.
- A listing carries each entry's size (`DirEntry::size`). `metadata` rescans the
  whole directory on every call, so a caller that wants every size from a
  5,000-entry directory should take it from the listing.

## What it refuses

A typed error, never a wrong read:

- a file system revision other than 1.x, and TexFAT (two FATs)
- an up-case table that fails its checksum, has an odd or zero length, or has no
  FAT chain
- boot-region geometry out of range, and a boot region whose checksum fails in
  both the main and the backup copy
- a root directory chain that loops, or can't be read to its end
- a file whose cluster chain loops (`fat_cycle`) or leaves the heap
  (`cluster_oob`)
- a file above 256 MiB through `read`

It caps every allocation a hostile `DataLength` could drive at 256 MiB, and a
hostile cluster size makes the mount allocate one cluster, up to 32 MiB.

## What it ignores

Timestamps, attributes other than the directory bit, the volume GUID, the
volume flags, the allocation bitmap and each name's `NameHash`. It mounts a
volume Linux refuses when only those fields are wrong: a nonzero reserved area, a
`FatLength` of 0, a `ClusterCount` past the FAT or the device, no bitmap, or a
root directory moved from where the formatter put it.

## Installation

```sh
cargo add lamexfat
```

or in `Cargo.toml`:

```toml
[dependencies]
lamexfat = "0.2"
```

## Testing

The fixtures are volumes exfatprogs formatted and the Linux exFAT driver wrote,
so the kernel is the oracle: Every file must hash to what it wrote.
`tests/fixtures/regenerate-names.sh` builds the one with names outside ASCII;
the boot-region cases patch it in memory. Fuzz targets live in `fuzz/`. The
by-hand real-image check in [`scripts/real-images`](scripts/real-images) compares
the reader with Linux's driver on volumes from several exfatprogs versions.

## Checked against

Every volume below was made by `mkfs.exfat`, filled through Linux's exfat driver,
and read twice, by that driver on a read-only loop mount and by lamexfat. Each row
compares every entry's path, size and SHA-256, and case-variant lookups, and the
label and serial. The scripts are in [`scripts/real-images`](scripts/real-images),
and you run them by hand with `sudo` before a release. The Reader column says
which lamexfat read the volumes: "0.2.0" is this release's reader, re-run for it,
and "audit" is the reader from before the three fixes in this release, whose
counts came from a pre-release audit and were not re-run (the ten container
images were deleted after it, and none of them held the three defects).

| Source | exfatprogs | Volumes | lamexfat result | Reader |
|---|---|---|---|---|
| Debian 13 (the host) | 1.2.9 | 28 images: cluster sizes 512 B to 32 MiB, 512 and 4,096-byte sectors, `-b`, `-L`, `-U`, `--pack-bitmap`, `-f`, 1 to 4 MiB and 4 GiB volumes, a 6 GiB volume with a 4.4 GiB file and one with a short `ValidDataLength`, fragmented and many-entry directories, 59,752 entries | All 28 equal to Linux | 0.2.0 |
| Hand-edited variants of one image | 1.2.9 | 93 byte-edited copies (boot region, entry sets, chains, up-case table, label) | 53 equal to Linux, or refused by both. The other 40 are volumes where Linux errors, or is stricter or more lenient than lamexfat, and none returned wrong file bytes. The three that held the defects fixed here (`x_dir_dlen_short`, `x_label_in_second_root_cluster`, `x_label_set_after_blanks`) are equal now | 0.2.0 |
| Fedora (latest) | 1.4.5 | 8 | 8 of 8 equal | audit |
| Fedora rawhide | 1.4.5 | 8 | 8 of 8 | audit |
| Debian 13 (container) | 1.2.9 | 8 | 8 of 8 | audit |
| Debian unstable | 1.4.5 | 8 | 8 of 8 | audit |
| Ubuntu devel | 1.4.5 | 8 | 8 of 8 | audit |
| openSUSE Tumbleweed | 1.4.5 | 8 | 8 of 8 | audit |
| Arch Linux | 1.4.5 | 8 | 8 of 8 | audit |
| Alpine edge | 1.4.5 | 8 | 8 of 8 | audit |
| Rocky 9 (EPEL) | 1.2.2 | 7 (1.2.2 has no `-s 4096`) | 7 of 7 | audit |
| Rocky 10 (EPEL) | 1.2.8 | 8 | 8 of 8 | audit |

Each distribution's images are `mkfs.exfat` defaults, `-c 512`, `-c 4K`, `-c 32K`,
`-s 4096`, `--pack-bitmap`, `-L` and `-U`. macOS, camera and SD Association
formatters aren't covered: No volume from them was checked.

Windows 11 volumes were checked separately, by hand. A Windows 11 (25H2, build
26100) guest formatted two 1 GiB volumes with `format.com`, one with the default
32 KiB clusters and one with 4 KiB clusters (`/A:4096`) and a label with a
non-ASCII character, and wrote the same tree of 3,231 entries to each: Names
outside ASCII, long names, empty files and files of several sizes. Each volume
was read by Linux's exfat driver on a read-only loop mount and by lamexfat 0.2.0,
once after Windows shut down cleanly and once after the host cut the guest's
power while it was writing. Every entry's path, size and SHA-256, and the label
and serial, matched in all four cases. Linux's `fsck.exfat` reported both volumes
clean after the shutdown, and after the cut it found two corrupted files on each
and the volume-dirty flag was set. A volume that Windows had encrypted with
BitLocker is refused with `BadVbr(BadMagic)`. That's one write pattern and one
cut on one Windows build, and the images aren't in the repository.

## Basis

lamexfat's own modules were written without reading the Linux kernel or
exfatprogs sources. Four modules, `src/dir.rs`, `src/fat.rs`, `src/upcase.rs`
and `src/vbr.rs`, are adapted from [exfat-slim](https://github.com/ninjasource/exfat-slim)
by David Haig, an Apache-2.0 exFAT reader. See [`NOTICE`](NOTICE) for
attribution.

## Contributing

Issues and pull requests are welcome at
[github.com/lamco-admin/lamexfat](https://github.com/lamco-admin/lamexfat). A
change to the read path should come with a fixture written through the kernel
driver.

## License

The four files adapted from exfat-slim, `src/dir.rs`, `src/fat.rs`,
`src/upcase.rs` and `src/vbr.rs`, are licensed under the Apache License,
Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE)) only, as exfat-slim is. Each
names David Haig as the author of what it adapts, and Lamco Development LLC
holds the copyright in the modifications. Everything else is Copyright 2026
Lamco Development LLC and licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Each file's SPDX header says which applies. The crate as a
whole is `(MIT OR Apache-2.0) AND Apache-2.0`, so using it means meeting the
Apache-2.0 terms for the adapted files. See [`NOTICE`](NOTICE) for
attribution.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you shall be licensed as the file it changes is
(see above), without any additional terms or conditions.
