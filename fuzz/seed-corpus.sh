#!/bin/bash
# Fill fuzz/corpus from the volumes in fuzz/seeds (zstd of each image's used
# prefix; the harness zero-extends to the declared VolumeLength). `open` and
# `walk` take an image as is. `path` takes the image, a path, one length byte and
# an 8-byte read offset.
set -eu
cd "$(dirname "$0")"
mkdir -p corpus/open corpus/walk corpus/path

trailer() {
    printf '%s' "$1"
    printf "\\x$(printf %02x "${#1}")"
    printf '\x00\x00\x00\x00\x00\x00\x00\x00'
}

for z in seeds/*.exfat.zst; do
    name=$(basename "$z" .exfat.zst)
    zstd -dcq "$z" > "corpus/open/$name"
    cp "corpus/open/$name" "corpus/walk/$name"
    i=0
    for p in / /README.TXT /boot/EFI/grub.cfg /alpha /entry07.cfg; do
        { cat "corpus/open/$name"; trailer "$p"; } > "corpus/path/$name-$i"
        i=$((i + 1))
    done
done
