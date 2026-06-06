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

## Seeding `walk`

Random bytes almost never satisfy the magic + geometry + boot checksum, so the
mutator needs a valid base to reach the directory and read code. Seed the corpus
from the decompressed oracle fixture:

```bash
mkdir -p corpus/walk
zstd -d -c ../tests/fixtures/fix.exfat.zst > corpus/walk/seed.exfat
```

The corpus is intentionally git-ignored — do not commit volume images.
