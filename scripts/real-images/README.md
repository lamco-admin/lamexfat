# Real-image check

Formats exFAT volumes with `mkfs.exfat`, fills them through Linux's exfat driver,
reads them back with that driver as the oracle, and compares every entry (path,
size, SHA-256), every case-variant lookup, the label and the serial with what
lamexfat reads. Hand-edited variants of one image (`craft.py` lists the edits)
cover damaged and unusual volumes. Run it by hand, with `sudo`, before a release.
It isn't in CI: It needs loop devices and root, which hosted runners don't give,
and what changes between releases is lamexfat, not `mkfs.exfat`.

## What it needs

* root through `sudo` (loop devices, `mount -t exfat`)
* `mkfs.exfat` and `fsck.exfat` from exfatprogs (`/usr/sbin` is added to `PATH`)
* the kernel's exfat driver, `losetup`, `blkid`, `python3`
* podman as root, only for the per-distribution rows (`distro.sh`)
* a work directory with room for a few GB, on disk and not in RAM

Images are sparse, but the kernel fills write real data. Delete the work
directory afterward.

## Variables

* `LAMEXFAT_WORK`: the work directory (default `/var/tmp/lamexfat-real-images`)
* `LAMEXFAT_AUDIT_BIN`: the `audit_exfat` example (default: under
  `CARGO_TARGET_DIR`, or `target/` in the repository)
* `LAMEXFAT_REAL_IMAGES`: the directory `tests/real_images.rs` reads; `mkreal.sh`
  builds one

## Run it

From the repository root:

```sh
export LAMEXFAT_WORK=/var/tmp/lamexfat-real-images
cargo build --release --example audit_exfat
# Every row of a matrix: format, fill, compare with Linux. One result line per image.
scripts/real-images/batch.sh scripts/real-images/matrix_host.txt
```

Each line of a matrix is `NAME|SIZE|PROFILE|mkfs.exfat arguments`; the profiles
(`std`, `lite`, `mini`, `big`, `vdl`, `frag`, `rootmany`) are in `gen_tree.py`.
`run1.sh NAME` repeats the comparison for one image, and the listings land in
`$LAMEXFAT_WORK/out`.

Hand-edited volumes start from an image built by `batch.sh`, and RECIPE is a recipe name without its `x_` prefix:

```sh
scripts/real-images/runcraft.sh "$LAMEXFAT_WORK/img/h_c4k.img" RECIPE...
```

Another distribution's `mkfs.exfat`: `distro.sh TAG IMAGE 'INSTALL COMMAND'` runs
one distribution's container as root and formats empty images named `TAG_*.img`
with its exfatprogs, and `batch_dist.sh TAG` fills and compares them.
`distros_all.sh` does it for ten distributions and pulls ten container images.

To run the comparison as a test, collect the images you want into one directory
and run the real-image tests over it. A name can carry an alias, because the
tests look for images by name prefix (`late_label`, `label_nul`, `dlen_chain`):

```sh
scripts/real-images/mkreal.sh "$LAMEXFAT_WORK/real" h_c4k x_label_in_second_root_cluster=late_label_x
LAMEXFAT_REAL_IMAGES="$LAMEXFAT_WORK/real" cargo test --release --test real_images
```

`mkreal.sh` links the images from `$LAMEXFAT_WORK/img` and copies Linux's listings
from `$LAMEXFAT_WORK/out`, so keep both directories until the test has run.

## Cleanup

Each script detaches only the loop device it attached and unmounts what it
mounted. After a run, `losetup -a` should show what it showed before, and
nothing should be mounted under the work directory.
