#!/bin/bash
# runcraft.sh BASE [RECIPE...]: craft.py variants of BASE into img/, fsck each, compare with Linux.
export PATH=$PATH:/usr/sbin:/sbin
H=$(dirname "$(readlink -f "$0")"); D=${LAMEXFAT_WORK:-/var/tmp/lamexfat-real-images}; BASE=$1; shift
python3 -I "$H/craft.py" "$BASE" "$D/img" "$@" | tail -3
for f in "$D"/img/x_*.img; do
  n=$(basename $f .img); [ $# -gt 0 ] && ! printf 'x_%s\n' "$@" | grep -qx "$n" && continue
  fsck.exfat -n "$f" > $D/img/$n.fsck 2>&1; echo "fsck=$?" >> $D/img/$n.fsck
  "$H/run1.sh" "$n" | head -4 | cut -c1-330
done
