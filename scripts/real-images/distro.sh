#!/bin/bash
# distro.sh TAG IMAGE 'INSTALL COMMAND': in a rootful container of IMAGE, install exfatprogs,
# record its version and format a set of empty sparse images $LAMEXFAT_WORK/dist/TAG_*.img
# with that distribution's mkfs.exfat. The host then fills and reads them (batch_dist.sh).
set -u
TAG=$1 IMG=$2 INSTALL=$3
D=${LAMEXFAT_WORK:-/var/tmp/lamexfat-real-images}/dist
mkdir -p $D; rm -f $D/${TAG}_*.img
sudo podman run --rm -v $D:/w "$IMG" sh -c "
$INSTALL >/w/${TAG}.install 2>&1 || { echo INSTALL-FAILED > /w/${TAG}.ver; exit 0; }
export PATH=\$PATH:/usr/sbin:/sbin
mkfs.exfat -V > /w/${TAG}.ver 2>&1
mk() { n=\$1; s=\$2; shift 2; truncate -s \$s /w/${TAG}_\$n.img && mkfs.exfat \"\$@\" /w/${TAG}_\$n.img >/w/${TAG}_\$n.mkfs 2>&1 || rm -f /w/${TAG}_\$n.img; }
mk def 256M
mk c512 64M -c 512
mk c4k 128M -c 4K
mk c32k 256M -c 32K
mk s4096 128M -s 4096
mk pack 128M --pack-bitmap
mk label 128M -L DistLabel
mk guid 128M -U 12345678-9abc-def0-1234-56789abcdef0
chmod 666 /w/${TAG}_*.img /w/${TAG}.* 2>/dev/null
"
echo "$TAG: $(head -1 $D/${TAG}.ver) images=$(ls $D/${TAG}_*.img 2>/dev/null | wc -l)"
