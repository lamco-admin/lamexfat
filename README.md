# lamexfat

[![Crates.io](https://img.shields.io/crates/v/lamexfat.svg)](https://crates.io/crates/lamexfat)
[![Docs.rs](https://docs.rs/lamexfat/badge.svg)](https://docs.rs/lamexfat)
[![CI](https://github.com/lamco-admin/lamexfat/actions/workflows/ci.yml/badge.svg)](https://github.com/lamco-admin/lamexfat/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-(MIT%20OR%20Apache--2.0)%20AND%20Apache--2.0-blue.svg)](#license)
[![Website](https://img.shields.io/badge/website-lamco.ai-blue.svg)](https://lamco.ai/products/lamboot/)

A `no_std` read-only exFAT reader for UEFI bootloaders, from Lamco Development
LLC.

`lamexfat` reads the exFAT on-disk format (boot region, FAT, cluster heap,
directory entry sets, up-case table) over a byte source, exposing a read-only
volume a bootloader can traverse to find a kernel and initramfs, including the
files over 4 GiB FAT32 can't hold. Read-only by construction. The motivating
target is removable media: SD cards and USB sticks formatted exFAT.

- **Website:** [LamBoot](https://lamco.ai/products/lamboot/), the bootloader lamexfat is maintained for
- **Documentation:** [docs.rs/lamexfat](https://docs.rs/lamexfat) and the [LamBoot docs](https://lamco.ai/products/lamboot/docs/)
- **Repository:** [github.com/lamco-admin/lamexfat](https://github.com/lamco-admin/lamexfat)
- **Company:** [Lamco Development LLC](https://lamco.ai/)

## What it reads

- Files and directories through FAT chains and contiguous (NoFatChain)
  allocations, honouring `ValidDataLength`, with every entry set's checksum
  verified.
- Case-insensitive lookups through the volume's whole up-case table
  (compressed or not, checksum verified), so names outside ASCII match too.
- The Backup Boot Region when the main one is damaged.
- It refuses a file system revision other than 1.x and TexFAT (two FATs) with a
  typed error rather than reading them wrong, and caps every allocation a
  hostile `DataLength` could drive.

## Installation

```sh
cargo add lamexfat
```

or in `Cargo.toml`:

```toml
[dependencies]
lamexfat = "0.1"
```

## Testing

The fixtures are volumes exfatprogs formatted and the Linux exFAT driver wrote,
so the kernel is the oracle: Every file must hash to what it wrote.
`tests/fixtures/regenerate-names.sh` builds the one with names outside ASCII;
the boot-region cases patch it in memory. Fuzz targets live in `fuzz/`.

## Basis

It vendors the parsing core of exfat-slim (Apache-2.0), a clean-room reader,
not GPL kernel or userspace source. See [`NOTICE`](NOTICE) for attribution.

## Contributing

Issues and pull requests are welcome at
[github.com/lamco-admin/lamexfat](https://github.com/lamco-admin/lamexfat). A
change to the read path should come with a fixture written through the kernel
driver.

## License

The four files vendored from exfat-slim, `src/dir.rs`, `src/fat.rs`,
`src/upcase.rs` and `src/vbr.rs`, are licensed under the Apache License,
Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE)) only, as exfat-slim is.
Everything else is licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Each file's SPDX header says which applies. The crate as a
whole is `(MIT OR Apache-2.0) AND Apache-2.0`, so using it means meeting the
Apache-2.0 terms for the vendored files. See [`NOTICE`](NOTICE) for
attribution.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you shall be licensed as the file it changes is
(see above), without any additional terms or conditions.
