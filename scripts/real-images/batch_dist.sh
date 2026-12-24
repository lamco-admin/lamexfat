#!/bin/bash
# batch_dist.sh TAG...: fill (mk.sh EXISTING=1) and compare every dist/TAG_*.img.
H=$(dirname "$(readlink -f "$0")"); D=${LAMEXFAT_WORK:-/var/tmp/lamexfat-real-images}
for tag in "$@"; do
  for f in $D/dist/${tag}_*.img; do
    [ -e "$f" ] || continue
    n=$(basename "$f" .img); prof=lite; case "$tag" in f_latest|d_stable|r9|arch) [ "${n#${tag}_}" = def ] && prof=std;; esac; [ "${n#${tag}_}" = c512 ] && prof=mini
    mv "$f" $D/img/$n.img; cp $D/dist/$n.mkfs $D/img/$n.mkfs 2>/dev/null
    EXISTING=1 "$H/mk.sh" "$n" 0 $prof && "$H/run1.sh" "$n"
    : keep the image
  done
done
