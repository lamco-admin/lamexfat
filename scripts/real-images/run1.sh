#!/bin/bash
# run1.sh NAME [OFFSET [LENGTH]]: oracle + lamexfat + compare for img/NAME.img
set -u
D=${LAMEXFAT_WORK:-/var/tmp/lamexfat-real-images}; H=$(dirname "$(readlink -f "$0")"); I=$D/img/$1.img; O=${2:-0}; L=${3:-0}
mkdir -p $D/out
"$H/oracle.sh" "$I" $D/out/$1.linux "$O" "$L"
args=("$I" "$O" "$L" "$D/out/$1.linux")
LAM=${LAMEXFAT_AUDIT_BIN:-${CARGO_TARGET_DIR:-$H/../../target}/release/examples/audit_exfat}
timeout 300 "$LAM" "${args[@]}" > $D/out/$1.lamexfat 2>$D/out/$1.lamexfat.err
echo "exit=$?" >> $D/out/$1.lamexfat.err
printf '%s: ' "$1"; python3 -I "$H/cmp.py" $D/out/$1.linux $D/out/$1.lamexfat; echo "   fsck: $(tail -4 $D/img/$1.fsck 2>/dev/null | tr '\n' ' ' | cut -c1-110)"
