#!/usr/bin/env python3
"""gen_tree.py ROOT PROFILE[,PROFILE...]: fills a mounted exFAT volume with the audit's
known content. Profiles: std, lite, mini, big, vdl, frag, rootmany."""
import os, random, subprocess, sys

root = sys.argv[1]
profiles = sys.argv[2].split(",")
rnd = random.Random(20261223)

def put(path, size):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        left = size
        while left:
            n = min(left, 1 << 20)
            f.write(rnd.randbytes(n))
            left -= n

def names_dir(base, with_long=True):
    os.makedirs(base, exist_ok=True)
    for n in ["plain.txt", "UPPER.TXT", "MixedCase.Txt", "with space.txt", ".hidden", "dots.in.name.tar.gz",
              "a", "ab", "semi;colon,comma=eq[b]+plus.txt", "caf\u00e9.txt", "\u00c9T\u00c9.CONF",
              "\u0420\u0443\u0441\u0441\u043a\u0438\u0439.TXT", "\u041f\u0440\u0438\u0432\u0435\u0442.txt",
              "\u0395\u03bb\u03bb\u03b7\u03bd\u03b9\u03ba\u03ac.txt", "\u65e5\u672c\u8a9e\u306e\u540d\u524d.txt",
              "\u4e2d\u6587\u6587\u4ef6.bin", "\ud55c\uad6d\uc5b4.txt", "\U0001f600.txt", "a\U0001f600b\U0001f680c.txt",
              "Stra\u00dfe.txt", "\u00fcber.txt", "\u0130stanbul.txt", "\u01c5.txt", "\u1e9e.txt", "fi\ufb01.txt",
              "\u00e5ngstr\u00f6m.dat", "\u00f1and\u00fa.txt", "k\u0131z.txt"]:
        put(os.path.join(base, n), rnd.randrange(0, 5000))
    if with_long:
        for n in ["x" * 255, "\u00e9" * 255, "\u65e5" * 255, "\U0001f600" * 127 + "z", ("\U0001f600" * 100) + "n" * 53 + ".t",
                  "n" * 251 + ".txt", "q" * 254, "A" * 15, "A" * 16, "A" * 30, "A" * 31]:
            put(os.path.join(base, n), rnd.randrange(0, 3000))

def case_dir(base):
    os.makedirs(base, exist_ok=True)
    for n in ["ReadMe.TXT", "\u00c9T\u00c9.conf", "\u041f\u0420\u0418\u0412\u0415\u0422.txt", "\u0394\u0395\u039b\u03a4\u0391.txt", "straSSe.txt"]:
        put(os.path.join(base, n), 1234)

def sizes_dir(base, lite=False):
    sizes = [0, 1, 511, 512, 513, 4095, 4096, 4097, 32767, 32768, 32769, 65535, 65536, 65537,
             (1 << 20) - 1, 1 << 20, (1 << 20) + 1, 4 << 20, 8 << 20, (16 << 20) + 1, 32 << 20]
    if lite:
        sizes = [0, 1, 4097, 65537, 1 << 20, (4 << 20) + 3]
    for s in sizes:
        put(os.path.join(base, "s%09d.bin" % s), s)

def many_dir(base, n):
    os.makedirs(base, exist_ok=True)
    for i in range(n):
        p = os.path.join(base, "file-number-%05d-with-a-longer-name.txt" % i)
        with open(p, "wb") as f:
            f.write(b"%d\n" % i * (i % 7))

def deep(base, levels):
    p = base
    for i in range(levels):
        p = os.path.join(p, "d%03d" % i)
    os.makedirs(p, exist_ok=True)
    put(os.path.join(p, "bottom.txt"), 777)

def real_big(base):
    os.makedirs(base, exist_ok=True)
    total = (4 << 30) + (300 << 20)
    with open(os.path.join(base, "over4g.bin"), "wb") as f:
        i = 0
        left = total
        while left:
            n = min(left, 1 << 20)
            f.write((i.to_bytes(8, "little") * (n // 8 + 1))[:n])
            left -= n
            i += 1
    put(os.path.join(base, "after.txt"), 1000)

def vdl(base):
    os.makedirs(base, exist_ok=True)
    for name, head, total in [("partial.bin", 100000, 3 << 20), ("grown.bin", 5000, 1500 << 20), ("grown_big.bin", 70000, 4500 << 20)]:
        with open(os.path.join(base, name), "wb") as f:
            f.write(rnd.randbytes(head))
            f.truncate(total)

def frag(base):
    os.makedirs(base, exist_ok=True)
    for i in range(200):
        put(os.path.join(base, "small%03d.bin" % i), 100 * 1024 + i)
    for i in range(0, 200, 2):
        os.unlink(os.path.join(base, "small%03d.bin" % i))
    put(os.path.join(base, "big_fragmented.bin"), 12 << 20)
    put(os.path.join(base, "big_fragmented2.bin"), 3 << 20)

def fragfull(base):
    os.makedirs(base, exist_ok=True)
    n = 0
    try:
        while True:
            put(os.path.join(base, "small%04d.bin" % n), 100 * 1024 + n)
            n += 1
    except OSError:
        pass
    for i in range(0, n, 2):
        os.unlink(os.path.join(base, "small%04d.bin" % i))
    put(os.path.join(base, "big_fragmented.bin"), 6 << 20)
    put(os.path.join(base, "big_fragmented2.bin"), 3 << 20)

if "fragfull" in profiles: fragfull(os.path.join(root, "frag"))
if "std" in profiles:
    put(os.path.join(root, "EFI/BOOT/BOOTX64.EFI"), 300000)
    put(os.path.join(root, "boot/vmlinuz-6.12.0-lamboot"), 3 << 20)
    put(os.path.join(root, "boot/initrd.img-6.12.0-lamboot"), 5 << 20)
    names_dir(os.path.join(root, "names")); case_dir(os.path.join(root, "case"))
    sizes_dir(os.path.join(root, "sizes")); many_dir(os.path.join(root, "many"), 5000)
    deep(os.path.join(root, "deep"), 100)
if "lite" in profiles:
    put(os.path.join(root, "boot/vmlinuz"), 1 << 20)
    names_dir(os.path.join(root, "names"), with_long=True); case_dir(os.path.join(root, "case"))
    sizes_dir(os.path.join(root, "sizes"), lite=True); many_dir(os.path.join(root, "many"), 40)
    deep(os.path.join(root, "deep"), 12)
if "mini" in profiles:
    put(os.path.join(root, "a.txt"), 100); put(os.path.join(root, "boot/k"), 30000)
    names_dir(os.path.join(root, "names"), with_long=True); many_dir(os.path.join(root, "many"), 60)
if "big" in profiles: real_big(os.path.join(root, "big"))
if "vdl" in profiles: vdl(os.path.join(root, "vdl"))
if "frag" in profiles: frag(os.path.join(root, "frag"))
if "rootmany" in profiles: many_dir(root, 700)
