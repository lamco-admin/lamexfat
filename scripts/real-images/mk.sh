#!/bin/bash
# mk.sh NAME SIZE PROFILES [mkfs options...]: makes img/NAME.img (sparse, SIZE as for
# truncate) with mkfs.exfat (or $MKFS), fills it through a read-write kernel mount with
# gen_tree.py PROFILES, runs fsck.exfat -n. With EXISTING=1 the image is already
# formatted (from a container) and only filled. Needs sudo.
set -u
export PATH=$PATH:/usr/sbin:/sbin
D=${LAMEXFAT_WORK:-/var/tmp/lamexfat-real-images}; NAME=$1 SIZE=$2 PROF=$3; shift 3
HERE=$(dirname "$(readlink -f "$0")")
IMG=$D/img/$NAME.img
mkdir -p "$D/img" "$D/mnt"
if [ "${EXISTING:-0}" != 1 ]; then rm -f "$IMG"; truncate -s "$SIZE" "$IMG"; ${MKFS:-mkfs.exfat} "$@" "$IMG" > $D/img/$NAME.mkfs 2>&1 || { echo "MKFS-FAILED $NAME"; exit 1; }; fi
if [ "$PROF" != none ]; then
  MNT=$D/mnt/w.$NAME; sudo mkdir -p "$MNT"
  LOOP=$(sudo losetup -f --show "$IMG") || exit 1
  cleanup() { mountpoint -q "$MNT" && sudo umount "$MNT"; sudo losetup -d "$LOOP"; sudo rmdir "$MNT" 2>/dev/null; }
  trap cleanup EXIT
  sudo mount -t exfat -o iocharset=utf8,uid=0 "$LOOP" "$MNT" || { echo "MOUNT-FAILED $NAME"; exit 1; }
  sudo python3 -I "$HERE/gen_tree.py" "$MNT" "$PROF" > $D/img/$NAME.gen 2>&1 || echo "GEN-FAILED $NAME: $(tail -2 $D/img/$NAME.gen)"
  sync; sudo umount "$MNT"
  sudo losetup -d "$LOOP"; trap - EXIT; sudo rmdir "$MNT" 2>/dev/null
fi
sudo chown "$USER" "$IMG"
fsck.exfat -n "$IMG" > $D/img/$NAME.fsck 2>&1; echo "fsck=$?" >> $D/img/$NAME.fsck
echo "$NAME du=$(du -m "$IMG" | cut -f1)M fsck=$(tail -1 $D/img/$NAME.fsck)"
