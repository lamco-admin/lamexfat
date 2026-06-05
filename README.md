# lamexfat

[![Crates.io](https://img.shields.io/crates/v/lamexfat.svg)](https://crates.io/crates/lamexfat)
[![Docs.rs](https://docs.rs/lamexfat/badge.svg)](https://docs.rs/lamexfat)
[![CI](https://github.com/lamco-admin/lamexfat/actions/workflows/ci.yml/badge.svg)](https://github.com/lamco-admin/lamexfat/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

A `no_std` read-only exFAT reader for UEFI bootloaders.

> **Early development.** This repository establishes the build, license, CI, and
> the public API contract. The filesystem implementation is in progress and the
> crate is **not yet functional** — do not depend on it for production use.

## Scope

`lamexfat` reads the exFAT on-disk format (boot region, FAT, cluster heap, directory entry set, up-case table) over a byte source, exposing a read-only volume a
bootloader can traverse to find a kernel and initramfs. Read-only by
construction. The motivating target is removable media — SD cards and USB sticks formatted exFAT.

## Basis

It vendors the parsing core of exfat-slim (Apache-2.0) — a clean-room
reader, not GPL kernel/userspace source. See [`NOTICE`](NOTICE) for attribution.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Vendored upstream portions retain their own terms (see
[`NOTICE`](NOTICE)).

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you shall be dual licensed as above, without any
additional terms or conditions.
