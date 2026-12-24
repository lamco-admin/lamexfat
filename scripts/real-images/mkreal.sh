#!/bin/bash
# mkreal.sh DIR SPEC...: builds the LAMEXFAT_REAL_IMAGES directory: symlinks to the images, copies of Linux's
# listings, and manifest.tsv. A SPEC is NAME, NAME=ALIAS (the name tests/real_images.rs looks for) or
# NAME@OFFSET@LENGTH for a partition inside a disk image.
D=${LAMEXFAT_WORK:-/var/tmp/lamexfat-real-images}; R=$1; shift; mkdir -p "$R"; : > "$R/manifest.tsv"
for spec in "$@"; do
  IFS=@ read -r n off len <<< "$spec"
  a=${n#*=}; n=${n%%=*}
  [ -f "$D/img/$n.img" ] && [ -f "$D/out/$n.linux" ] || { echo "missing $n"; continue; }
  ln -sf "$D/img/$n.img" "$R/$a.img"; cp "$D/out/$n.linux" "$R/$a.linux"
  if [ -n "${len:-}" ]; then printf '%s.img\t%s.linux\t%s\t%s\n' "$a" "$a" "$off" "$len"; else printf '%s.img\t%s.linux\n' "$a" "$a"; fi >> "$R/manifest.tsv"
done
