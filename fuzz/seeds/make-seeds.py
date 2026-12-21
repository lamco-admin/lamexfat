#!/usr/bin/env python3
# Builds the fuzz seed volumes: small exFAT images laid out compactly from the
# Microsoft exFAT specification, populated through exfat_populate.py, checked with
# fsck.exfat, then stored as zstd of the used prefix. The harness zero-extends an
# image to its VolumeLength, so the unused tail needs no bytes.
#
#   make-seeds.py OUTDIR
import os, struct, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from exfat_populate import Vol

SECTOR = 512

def rot_add32(data, skip=()):
    s = 0
    for i, b in enumerate(data):
        if i in skip: continue
        s = ((s >> 1 | s << 31) + b) & 0xFFFFFFFF
    return s

def upcase_table():
    # Identity except a-z, in the compressed form: 0xFFFF then a run length.
    words = [0xFFFF, 0x61] + list(range(0x41, 0x5B)) + [0xFFFF, 0x100 - 0x7B]
    return struct.pack('<%dH' % len(words), *words)

def format_volume(path, clusters, spc_shift):
    cs = SECTOR << spc_shift
    fat_sectors = (clusters + 2) * 4 // SECTOR + 1
    heap = 32
    total = heap + clusters * (1 << spc_shift)
    img = bytearray(total * SECTOR)
    b = img[:SECTOR]
    b[0:3] = b'\xEB\x76\x90'; b[3:11] = b'EXFAT   '
    struct.pack_into('<QQIIIII', b, 64, 0, total, 24, fat_sectors, heap, clusters, 0)
    b[100:104] = b'LAM1'; b[104] = 0; b[105] = 1
    b[108] = 9; b[109] = spc_shift; b[110] = 1; b[111] = 0x80
    b[510:512] = b'\x55\xAA'
    img[:SECTOR] = b
    for s in range(1, 9): struct.pack_into('<I', img, s * SECTOR + SECTOR - 4, 0xAA550000)
    # Cluster plan: 2 bitmap, then up-case, then root.
    bm_len = (clusters + 7) // 8
    bm_n = -(-bm_len // cs)
    up = upcase_table(); up_n = -(-len(up) // cs)
    bm_c, up_c = 2, 2 + bm_n; root_c = up_c + up_n
    struct.pack_into('<I', img, 96, root_c)
    fat = 24 * SECTOR
    struct.pack_into('<II', img, fat, 0xFFFFFFF8, 0xFFFFFFFF)
    for first, n in ((bm_c, bm_n), (up_c, up_n), (root_c, 1)):
        for c in range(first, first + n):
            struct.pack_into('<I', img, fat + 4 * c, c + 1 if c + 1 < first + n else 0xFFFFFFFF)
    def at(c): return heap * SECTOR + (c - 2) * cs
    for c in range(bm_c, root_c + 1):
        img[at(bm_c) + (c - 2) // 8] |= 1 << ((c - 2) % 8)
    img[at(up_c):at(up_c) + len(up)] = up
    r = at(root_c)
    img[r] = 0x81; struct.pack_into('<IQ', img, r + 20, bm_c, bm_len)
    img[r + 32] = 0x82; struct.pack_into('<IIQ', img, r + 32 + 4, rot_add32(up), 0, 0)
    struct.pack_into('<IQ', img, r + 32 + 20, up_c, len(up))
    for base in (0, 12 * SECTOR):
        region = img[:12 * SECTOR] if base == 0 else img[base:base + 12 * SECTOR]
        if base: img[base:base + 11 * SECTOR] = img[:11 * SECTOR]
        s = rot_add32(img[base:base + 11 * SECTOR], skip=(106, 107, 112))
        img[base + 11 * SECTOR:base + 12 * SECTOR] = struct.pack('<I', s) * (SECTOR // 4)
    open(path, 'wb').write(img)

def fill4(v, d, tag):
    for i in range(4): v.file(d, f'{tag}-file-number-{i}.conf', b'', 'contig')

def basic(v):
    v.file(v.root, 'README.TXT', b'hello exfat\n', 'contig')
    v.file(v.root, 'chained.bin', bytes(range(256)) * 6, 'chain')
    v.file(v.root, 'fragmented.bin', bytes(range(255, -1, -1)) * 6, 'frag')
    v.file(v.root, 'short-valid.bin', b'v' * 900, 'contig', vdl=100)
    v.file(v.root, 'empty', b'', 'contig')
    v.file(v.root, 'x' * 40 + '.long-name-spanning-three-entries', b'long', 'contig')
    v.file(v.root, '\u00e9t\u00e9.conf', b'accents', 'contig')
    d = v.mkdir(v.root, 'boot', clusters=2, contig=False)
    v.file(d, 'vmlinuz', b'K' * 1500, 'contig')
    e = v.mkdir(d, 'EFI')
    v.file(e, 'grub.cfg', b'menuentry\n', 'contig')

def fulldir(v):
    a = v.mkdir(v.root, 'alpha'); b = v.mkdir(v.root, 'beta')
    fill4(v, a, 'alpha'); fill4(v, b, 'beta0')

def manyfiles(v):
    for i in range(24): v.file(v.root, f'entry{i:02}.cfg', bytes([i]) * 30, 'contig')

SEEDS = {
    'basic-512': (512, 0, basic),
    'basic-2k': (160, 2, basic),
    'fulldir-512': (256, 0, fulldir),
    'manyfiles-512': (512, 0, manyfiles),
    'empty-512': (256, 0, lambda v: None),
}

def main():
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    for name, (clusters, shift, populate) in SEEDS.items():
        raw = os.path.join(out, name + '.img')
        format_volume(raw, clusters, shift)
        v = Vol(raw); populate(v); v.close()
        fsck = subprocess.run(['/usr/sbin/fsck.exfat', '-n', raw], capture_output=True, text=True)
        print(name, 'fsck rc', fsck.returncode, flush=True)
        data = open(raw, 'rb').read()
        used = len(data.rstrip(b'\0'))
        used = -(-used // SECTOR) * SECTOR
        open(os.path.join(out, name + '.exfat'), 'wb').write(data[:used])
        subprocess.run(['zstd', '-q', '-19', '-f', '-o', os.path.join(out, name + '.exfat.zst'), os.path.join(out, name + '.exfat')], check=True)

main()
