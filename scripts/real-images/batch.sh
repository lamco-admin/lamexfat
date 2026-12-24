#!/bin/bash
# batch.sh MATRIX [NAME...]: mk.sh + run1.sh for each matrix line NAME|SIZE|PROFILE|OPTS
H=$(dirname "$(readlink -f "$0")")
while IFS='|' read -r name size prof opts; do
  [ -z "$name" ] && continue
  if [ $# -gt 1 ] && ! printf '%s\n' "${@:2}" | grep -qx "$name"; then continue; fi
  # shellcheck disable=SC2086
  "$H/mk.sh" "$name" "$size" "$prof" $opts && "$H/run1.sh" "$name"
  df --output=avail -BG / | tail -1 | tr -d '\n'; echo " free"
done < "$1"
