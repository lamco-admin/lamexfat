#!/usr/bin/env bash
# Regenerate fixtures/names.exfat.zst for tests/revisions.rs.
#
# An exfatprogs volume written through the Linux exFAT driver, holding names
# outside ASCII, so case-insensitive lookups have to use the whole up-case
# table. The boot-region cases in the tests (a damaged main region, revision
# 2.0, two FATs) patch this image in memory.
#
# Requires: exfatprogs (/usr/sbin/mkfs.exfat), sudo for the loop mount, zstd, sha256sum.
# Usage: ./regenerate-names.sh
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
WORK="$(mktemp -d /var/tmp/lamexfat-names.XXXXXX)"
MNT="$WORK/mnt"
mkdir -p "$MNT"
cleanup() { sudo umount "$MNT" 2>/dev/null || true; rm -rf "$WORK"; }
trap cleanup EXIT

truncate -s 8M "$WORK/names.exfat"
/usr/sbin/mkfs.exfat -c 4k -L LAMEXFAT "$WORK/names.exfat" >/dev/null
sudo mount -o loop,uid="$(id -u)",gid="$(id -g)" "$WORK/names.exfat" "$MNT"
printf 'summer\n' > "$MNT/ÉTÉ.CONF"
printf 'greek\n' > "$MNT/ΑΛΦΑ.TXT"
printf 'cyrillic\n' > "$MNT/ДАННЫЕ.BIN"
printf 'plain\n' > "$MNT/README.TXT"
sync
( cd "$MNT" && for f in ÉTÉ.CONF ΑΛΦΑ.TXT ДАННЫЕ.BIN README.TXT; do
    printf '%s|%s\n' "$f" "$(sha256sum "$f" | cut -d' ' -f1)"
  done ) > "$HERE/NAMES-MANIFEST"
sudo umount "$MNT"
zstd -q -19 -f "$WORK/names.exfat" -o "$HERE/names.exfat.zst"
ls -l "$HERE/names.exfat.zst" "$HERE/NAMES-MANIFEST"
