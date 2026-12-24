#!/usr/bin/env python3
"""wire.py IMAGE...: one line per image with the boot-region fields, the root directory's
first entries and where the bitmap and up-case table sit, as a formatter wrote them."""
import sys, struct
sys.path.insert(0, __import__("os").path.dirname(__file__))
import craft

for p in sys.argv[1:]:
    i = craft.Img(p)
    b = i.rd(0, 512)
    u = lambda o, n=4: int.from_bytes(b[o:o + n], "little")
    ents = []
    info = {}
    for off, e in i.dir_entries(i.root, False, None):
        if e[0] == 0: break
        t = e[0]
        if t in (0x81, 0x82, 0x83, 0x03, 0xA0):
            ents.append("%02x" % t)
        if t == 0x81: info["bitmap"] = (craft.u32(e, 20), craft.u64(e, 24), e[1])
        if t == 0x82:
            first = craft.u32(e, 20); n = craft.u64(e, 24)
            ch = i.chain(first)
            info["upcase"] = (first, n, "fat" if len(ch) == -(-n // i.csize) else "nofat/%d" % len(ch))
        if t == 0x83: info["label"] = (e[1], e[2:2 + 2 * e[1]].decode("utf-16-le", "replace"))
        if t == 0xA0: info["guid"] = e[6:22].hex()
        if len(ents) >= 6: break
    fat1 = i.rd(i.fat_off, 12)
    print("%s: jump=%s oem=%s bps=%d csize=%d fatoff=%d fatlen=%d heap=%d nclus=%d root=%d rev=%d.%02d flags=%04x pct=%d nfats=%d volserial=%08x fat0=%08x fat1=%08x root_types=%s %s" % (
        p.split("/")[-1], b[:3].hex(), b[3:11].decode("ascii", "replace"), i.bps, i.csize, i.fat_off // i.bps, u(84), i.heap // i.bps,
        i.nclus, i.root, b[105], b[104], u(106, 2), b[112], b[110], u(100), craft.u32(fat1, 0), craft.u32(fat1, 4),
        ",".join(ents), info))
