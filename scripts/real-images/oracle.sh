#!/bin/bash
# oracle.sh IMAGE OUT [OFFSET [SIZELIMIT]]: attach IMAGE read-only on a loop device named
# here, mount it read-only with Linux's exfat driver, print the tree to OUT, unmount and
# detach that one loop device. Prints REFUSED to OUT when Linux won't mount it.
set -u
export PATH=$PATH:/usr/sbin:/sbin
IMG=$1 OUT=$2 OFF=${3:-0} LIM=${4:-0}
MNT=${LAMEXFAT_WORK:-/var/tmp/lamexfat-real-images}/mnt/m.$$
HERE=$(dirname "$(readlink -f "$0")")
sudo mkdir -p "$MNT"
args=(-f --show --read-only -o "$OFF")
[ "$LIM" != 0 ] && args+=(--sizelimit "$LIM")
LOOP=$(sudo losetup "${args[@]}" "$IMG") || { echo "REFUSED losetup" > "$OUT"; exit 1; }
cleanup() { mountpoint -q "$MNT" && sudo umount "$MNT"; sudo losetup -d "$LOOP"; sudo rmdir "$MNT" 2>/dev/null; }
trap cleanup EXIT
if ! msg=$(sudo mount -t exfat -o ro,iocharset=utf8${MOUNT_OPTS:+,$MOUNT_OPTS} "$LOOP" "$MNT" 2>&1); then
  echo "REFUSED	$msg" > "$OUT"; exit 0
fi
lab=$(sudo blkid -o value -s LABEL "$LOOP" 2>/dev/null); ser=$(sudo blkid -o value -s UUID "$LOOP" 2>/dev/null)
{ printf 'V\tlabel=%s;serial=%s\n' "$lab" "$ser"; sudo python3 -I "$HERE/ref.py" "$MNT"; } > "$OUT"
