# lamexfat fuzzing

[`cargo-fuzz`](https://github.com/rust-fuzz/cargo-fuzz) targets driving the public
reader API. Each target asserts the reader never panics, over-reads, or loops
unboundedly on arbitrary input.

| Target | Surface |
| ------ | ------- |
| `open` | `ExFat::open` — VBR parse, boot-region checksum, root scan, up-case load |
| `walk` | full directory enumeration + file reads (entry sets, FAT follow, name decode) |
| `path` | the resolver against an arbitrary `(image, path)` pair |

## Run

```bash
cargo install cargo-fuzz
cargo +nightly fuzz run open
cargo +nightly fuzz run walk
cargo +nightly fuzz run path
```

## Seeds

The mutator needs a mounted volume to start from. `seed-corpus.sh` (run by
`campaign.sh`) unpacks the volumes in `seeds/` into `corpus/`. Each is a few
hundred bytes to tens of kilobytes: the used prefix of a small volume, zstd
compressed. The harness zero-extends an input to the `VolumeLength` its boot
sector declares, so the unused tail needs no bytes.

`seeds/make-seeds.py` builds them: a compact layout written from the Microsoft
exFAT specification, populated by `seeds/exfat_populate.py`, and checked with
`fsck.exfat -n`.

Every target but `open` repairs the boot-region checksum after mutation (`open`
does so for inputs ending in an odd byte), because a mutated image otherwise
fails at `BadBootChecksum` and never reaches the directory and FAT code. Each
library call has a read budget, so a loop that stops making progress panics and
shows up as a crash. `campaign.sh` caps one allocation at 64 MiB for the same
reason.

To see how many inputs mount and how the rest fail:

```bash
cargo run --release --example mount_rate -- walk corpus/walk
```

The corpus is git-ignored; the seeds are the only images committed.
