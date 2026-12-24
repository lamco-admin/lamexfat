#!/usr/bin/env python3
"""craft.py BASE OUTDIR [RECIPE...]: byte-edits copies of a good exFAT image (made by
mkfs.exfat and filled through Linux's driver) into damaged or unusual variants named
x_RECIPE.img in OUTDIR. Linux's driver is then the oracle for each (run1.sh). Recipes
change the boot region, directory entry sets, FAT chains, the up-case table or the label."""
import shutil, struct, subprocess, sys, os

def u16(b, o): return struct.unpack_from("<H", b, o)[0]
def u32(b, o): return struct.unpack_from("<I", b, o)[0]
def u64(b, o): return struct.unpack_from("<Q", b, o)[0]

class Img:
    def __init__(self, path):
        self.path = path
        self.f = open(path, "r+b")
        b = self.rd(0, 512)
        self.bps = 1 << b[108]; self.spc = 1 << b[109]
        self.fat_off = u32(b, 80) * self.bps; self.fat_len = u32(b, 84)
        self.heap = u32(b, 88) * self.bps; self.nclus = u32(b, 92); self.root = u32(b, 96)
        self.csize = self.bps * self.spc
    def rd(self, off, n): self.f.seek(off); return bytearray(self.f.read(n))
    def wr(self, off, data): self.f.seek(off); self.f.write(bytes(data))
    def cl(self, c): return self.heap + (c - 2) * self.csize
    def fat(self, c): return u32(self.rd(self.fat_off + 4 * c, 4), 0)
    def set_fat(self, c, v): self.wr(self.fat_off + 4 * c, struct.pack("<I", v))
    def chain(self, first, contiguous=False, length=None):
        out, c = [], first
        if contiguous:
            n = -(-length // self.csize) if length else 0
            return list(range(first, first + n))
        while 2 <= c < 0xFFFFFFF7 and len(out) < 1 << 20:
            out.append(c); c = self.fat(c)
        return out
    def seal_boot(self, region=0):
        base = region * 12 * self.bps
        data = self.rd(base, 11 * self.bps)
        s = 0
        for i, x in enumerate(data):
            if i in (106, 107, 112): continue
            s = (((s & 1) << 31) | (s >> 1)) + x & 0xFFFFFFFF
        self.wr(base + 11 * self.bps, struct.pack("<I", s) * (self.bps // 4))
    def seal_both(self):
        self.seal_boot(0); self.seal_boot(1)
    def both(self, off, data):
        self.wr(off, data); self.wr(12 * self.bps + off, data)
    def dir_entries(self, first, contiguous, length):
        """yield (abs_offset_of_entry, entry bytes) over a directory"""
        for c in self.chain(first, contiguous, length):
            blk = self.rd(self.cl(c), self.csize)
            for k in range(0, self.csize, 32):
                yield self.cl(c) + k, blk[k:k + 32]
    def sets(self, first, contiguous=False, length=None):
        ents = list(self.dir_entries(first, contiguous, length))
        i = 0
        while i < len(ents):
            off, e = ents[i]
            if e[0] == 0: break
            if e[0] == 0x85:
                n = e[1]
                grp = ents[i:i + 1 + n]
                st = grp[1][1] if len(grp) > 1 else None
                nl = st[3] if st else 0
                name = b"".join(g[1][2:32] for g in grp[2:] if g[1][0] == 0xC1)[:nl * 2].decode("utf-16-le", "replace")
                yield name, [g[0] for g in grp], i, ents
                i += 1 + n
            else:
                i += 1
    def find(self, path):
        first, contig, length = self.root, False, None
        parts = [p for p in path.split("/") if p]
        for k, p in enumerate(parts):
            hit = None
            for name, offs, _, _ in self.sets(first, contig, length):
                if name.lower() == p.lower(): hit = offs; break
            if hit is None: raise KeyError(path)
            st = self.rd(hit[1], 32)
            first, contig, length = u32(st, 20), bool(st[1] & 2), u64(st, 24)
            if k == len(parts) - 1: return hit, st
        return None
    def reseal_set(self, offs):
        data = bytearray()
        for o in offs: data += self.rd(o, 32)
        s = 0
        for i, x in enumerate(data):
            if i in (2, 3): continue
            s = (((s & 1) << 15) | (s >> 1)) + x & 0xFFFF
        self.wr(offs[0] + 2, struct.pack("<H", s))
    def edit_stream(self, path, **kw):
        offs, st = self.find(path); so = offs[1]
        b = self.rd(so, 32)
        if "flags" in kw: b[1] = kw["flags"]
        if "namelen" in kw: b[3] = kw["namelen"]
        if "hash" in kw: b[4:6] = struct.pack("<H", kw["hash"])
        if "vdl" in kw: b[8:16] = struct.pack("<Q", kw["vdl"])
        if "first" in kw: b[20:24] = struct.pack("<I", kw["first"])
        if "dlen" in kw: b[24:32] = struct.pack("<Q", kw["dlen"])
        self.wr(so, b); self.reseal_set(offs)
        return offs, b

R = {}
def recipe(f): R[f.__name__] = f; return f

# ---- boot region
@recipe
def magic_bad(i): i.both(3, b"EXFAT  X"); i.seal_both()
@recipe
def must_be_zero_set(i): i.both(20, b"\x01"); i.seal_both()
@recipe
def revision_101(i): i.both(104, b"\x01\x01"); i.seal_both()
@recipe
def revision_200(i): i.both(104, b"\x00\x02"); i.seal_both()
@recipe
def revision_001(i): i.both(104, b"\x01\x00"); i.seal_both()
@recipe
def flags_dirty(i): i.both(106, b"\x02\x00")
@recipe
def flags_media_failure(i): i.both(106, b"\x04\x00")
@recipe
def flags_activefat1(i): i.both(106, b"\x01\x00")
@recipe
def percent_in_use_255(i): i.both(112, b"\xff")
@recipe
def percent_in_use_50(i): i.both(112, b"\x32")
@recipe
def fats_two(i): i.both(110, b"\x02"); i.seal_both()
@recipe
def fats_zero(i): i.both(110, b"\x00"); i.seal_both()
@recipe
def boot_sig_bad(i): i.both(510, b"\x00\x00"); i.seal_both()
@recipe
def main_checksum_bad(i): i.wr(11 * i.bps, b"\x01\x02\x03\x04")
@recipe
def both_checksums_bad(i): i.wr(11 * i.bps, b"\x01\x02\x03\x04"); i.wr(23 * i.bps, b"\x01\x02\x03\x04")
@recipe
def backup_checksum_bad_only(i): i.wr(23 * i.bps, b"\x01\x02\x03\x04")
@recipe
def main_sector0_zeroed(i): i.wr(0, bytes(i.bps))
@recipe
def main_region_zeroed(i): i.wr(0, bytes(12 * i.bps))
@recipe
def main_vbr_changed_backup_good(i): i.wr(100, b"\x07"); 
@recipe
def serial_changed_main_only(i): i.wr(100, b"\x11\x22\x33\x44"); i.seal_boot(0)
@recipe
def serial_changed_both(i): i.both(100, b"\x11\x22\x33\x44"); i.seal_both()
@recipe
def fatlen_zero(i): i.both(84, bytes(4)); i.seal_both()
@recipe
def clustercount_plus_one_million(i): i.both(92, struct.pack("<I", i.nclus + 1000000)); i.seal_both()
@recipe
def clustercount_minus_half(i): i.both(92, struct.pack("<I", i.nclus // 2)); i.seal_both()
@recipe
def volumelength_small(i): i.both(72, struct.pack("<Q", 100)); i.seal_both()
@recipe
def root_cluster_3(i): i.both(96, struct.pack("<I", 3)); i.seal_both()
@recipe
def root_cluster_0(i): i.both(96, bytes(4)); i.seal_both()
@recipe
def root_cluster_1(i): i.both(96, struct.pack("<I", 1)); i.seal_both()
@recipe
def root_cluster_past_heap(i): i.both(96, struct.pack("<I", i.nclus + 5)); i.seal_both()
@recipe
def bps_shift_8(i): i.both(108, b"\x08"); i.seal_both()
@recipe
def bps_shift_13(i): i.both(108, b"\x0d"); i.seal_both()
@recipe
def spc_shift_26(i): i.both(109, b"\x1a"); i.seal_both()
@recipe
def heap_offset_past_image(i): i.both(88, struct.pack("<I", 0x7fffffff)); i.seal_both()
@recipe
def fat_offset_in_boot_region(i): i.both(80, struct.pack("<I", 10)); i.seal_both()

# ---- directory entry sets
def top(i, name):
    offs, st = i.find(name); return offs
@recipe
def set_checksum_wrong(i): o = top(i, "a.txt"); i.wr(o[0] + 2, b"\x00\x00")
@recipe
def namelen_longer_than_entries(i): i.edit_stream("a.txt", namelen=20)
@recipe
def namelen_shorter(i): i.edit_stream("boot", namelen=2)
@recipe
def namelen_255_too_few_entries(i): i.edit_stream("a.txt", namelen=255)
@recipe
def namehash_wrong(i): i.edit_stream("a.txt", hash=0xBEEF)
@recipe
def stream_missing(i): o = top(i, "a.txt"); i.wr(o[1], b"\xc1"); i.reseal_set(o)
@recipe
def unused_set_in_middle(i):
    for o, t in zip(top(i, "a.txt"), (0x05, 0x40, 0x41)): i.wr(o, bytes([t]))
@recipe
def secondary_count_zero(i): o = top(i, "a.txt"); i.wr(o[0] + 1, b"\x00"); i.reseal_set(o[:1])
@recipe
def secondary_count_19(i): o = top(i, "a.txt"); i.wr(o[0] + 1, b"\x13")
@recipe
def secondary_count_255(i): o = top(i, "a.txt"); i.wr(o[0] + 1, b"\xff")
@recipe
def orphan_name_entry_top_level(i):
    o = top(i, "a.txt"); e = bytearray(i.rd(o[2], 32)); i.wr(o[0], e)  # primary overwritten by a 0xC1
@recipe
def end_marker_in_middle(i): o = top(i, "a.txt"); i.wr(o[0], b"\x00")
@recipe
def attrs_directory_on_file(i): o = top(i, "a.txt"); i.wr(o[0] + 4, b"\x10\x00"); i.reseal_set(o)
@recipe
def attrs_all_bits(i): o = top(i, "a.txt"); i.wr(o[0] + 4, b"\xff\xff"); i.reseal_set(o)
@recipe
def vdl_greater_than_dlen(i): i.edit_stream("boot/k", vdl=10**9)
@recipe
def vdl_zero(i): i.edit_stream("boot/k", vdl=0)
@recipe
def vdl_half(i): i.edit_stream("boot/k", vdl=15000)
@recipe
def vdl_odd(i): i.edit_stream("boot/k", vdl=1)
@recipe
def dlen_longer_than_chain(i): i.edit_stream("boot/k", dlen=300000, vdl=300000)
@recipe
def dlen_2pow63(i): i.edit_stream("boot/k", dlen=1 << 63, vdl=1 << 63)
@recipe
def dlen_zero_with_cluster(i): i.edit_stream("boot/k", dlen=0, vdl=0)
@recipe
def first_cluster_zero_with_length(i): i.edit_stream("boot/k", first=0)
@recipe
def first_cluster_past_heap(i): i.edit_stream("boot/k", first=i.nclus + 10)
@recipe
def first_cluster_one(i): i.edit_stream("boot/k", first=1)
@recipe
def nofatchain_cleared_fat_free(i):
    offs, st = i.find("boot/k"); i.edit_stream("boot/k", flags=st[1] & ~2)
@recipe
def nofatchain_cleared_fat_chain_built(i):
    offs, st = i.find("boot/k"); first = u32(st, 20); n = -(-u64(st, 24) // i.csize)
    for k in range(n): i.set_fat(first + k, first + k + 1 if k + 1 < n else 0xFFFFFFFF)
    i.edit_stream("boot/k", flags=st[1] & ~2)
@recipe
def allocation_possible_cleared(i):
    offs, st = i.find("boot/k"); i.edit_stream("boot/k", flags=st[1] & ~1)
@recipe
def chain_shorter_than_length(i):
    offs, st = i.find("frag/big_fragmented.bin"); ch = i.chain(u32(st, 20))
    i.set_fat(ch[3], 0xFFFFFFFF)
@recipe
def chain_cycle(i):
    offs, st = i.find("frag/big_fragmented.bin"); ch = i.chain(u32(st, 20)); i.set_fat(ch[5], ch[2])
@recipe
def chain_bad_cluster(i):
    offs, st = i.find("frag/big_fragmented.bin"); ch = i.chain(u32(st, 20)); i.set_fat(ch[4], 0xFFFFFFF7)
@recipe
def chain_to_free(i):
    offs, st = i.find("frag/big_fragmented.bin"); ch = i.chain(u32(st, 20)); i.set_fat(ch[4], 0)
@recipe
def chain_to_cluster_1(i):
    offs, st = i.find("frag/big_fragmented.bin"); ch = i.chain(u32(st, 20)); i.set_fat(ch[4], 1)
@recipe
def chain_past_heap(i):
    offs, st = i.find("frag/big_fragmented.bin"); ch = i.chain(u32(st, 20)); i.set_fat(ch[4], i.nclus + 50)
@recipe
def chain_longer_than_length(i):
    offs, st = i.find("frag/big_fragmented2.bin"); i.edit_stream("frag/big_fragmented2.bin", dlen=u64(st, 24) // 2, vdl=u64(st, 24) // 2)
@recipe
def chain_eoc_values(i):
    offs, st = i.find("frag/big_fragmented.bin"); ch = i.chain(u32(st, 20)); i.set_fat(ch[-1], 0xFFFFFFF8)
@recipe
def nofatchain_on_fragmented(i):
    offs, st = i.find("frag/big_fragmented.bin"); i.edit_stream("frag/big_fragmented.bin", flags=st[1] | 2)
@recipe
def dir_chain_cycle(i):
    offs, st = i.find("many"); ch = i.chain(u32(st, 20), bool(st[1] & 2), u64(st, 24)); i.set_fat(ch[-1], ch[0])
    i.edit_stream("many", flags=st[1] & ~2)
@recipe
def dir_dlen_zero(i): i.edit_stream("many", dlen=0, vdl=0)
@recipe
def dir_dlen_short(i): i.edit_stream("many", dlen=1024, vdl=1024)
@recipe
def dir_is_a_file_attr(i): o = top(i, "many"); i.wr(o[0] + 4, b"\x20\x00"); i.reseal_set(o)
@recipe
def dir_points_at_root(i): i.edit_stream("boot", first=i.root, flags=1, dlen=i.csize, vdl=i.csize)

# ---- up-case table, label, extra entries (in the root)
def root_entry(i, typ):
    for off, e in i.dir_entries(i.root, False, None):
        if e[0] == typ: return off, e
        if e[0] == 0: break
    return None
@recipe
def upcase_checksum_wrong(i): o, e = root_entry(i, 0x82); i.wr(o + 4, b"\x01\x02\x03\x04")
@recipe
def upcase_entry_missing(i): o, e = root_entry(i, 0x82); i.wr(o, b"\x02")
@recipe
def upcase_length_odd(i): o, e = root_entry(i, 0x82); i.wr(o + 24, struct.pack("<Q", u64(e, 24) - 1))
@recipe
def upcase_length_zero(i): o, e = root_entry(i, 0x82); i.wr(o + 24, bytes(8))
@recipe
def upcase_table_ascii_only(i):
    o, e = root_entry(i, 0x82); first = u32(e, 20)
    tbl = b"".join(struct.pack("<H", c - 32 if 97 <= c <= 122 else c) for c in range(128))
    for k, c in enumerate(i.chain(first)): pass
    i.wr(i.cl(first), tbl.ljust(len(tbl)))
    cs = 0
    for x in tbl: cs = (((cs & 1) << 31) | (cs >> 1)) + x & 0xFFFFFFFF
    i.wr(o + 4, struct.pack("<I", cs)); i.wr(o + 24, struct.pack("<Q", len(tbl)))
@recipe
def upcase_fat_chain_cleared(i):
    o, e = root_entry(i, 0x82); first = u32(e, 20)
    for c in i.chain(first)[:-1]: i.set_fat(c, 0)
@recipe
def bitmap_entry_missing(i): o, e = root_entry(i, 0x81); i.wr(o, b"\x01")
@recipe
def bitmap_past_heap(i): o, e = root_entry(i, 0x81); i.wr(o + 20, struct.pack("<I", i.nclus + 100))
@recipe
def label_unused_entry_type_03(i):
    r = root_entry(i, 0x83)
    if r: i.wr(r[0], b"\x03")
@recipe
def label_set_after_blanks(i):
    r = root_entry(i, 0x83) or root_entry(i, 0x03)
    off = r[0]; lab = "Lamco\0\0\0\0\0\0".encode("utf-16-le")
    i.wr(off, b"\x83\x0b" + lab[:22].ljust(22, b"\0") + bytes(8))
@recipe
def label_11_units_ok(i):
    r = root_entry(i, 0x83) or root_entry(i, 0x03); off = r[0]
    i.wr(off, b"\x83\x0b" + "ABCDEFGHIJK".encode("utf-16-le") + bytes(8))
@recipe
def label_count_12(i):
    r = root_entry(i, 0x83) or root_entry(i, 0x03); off = r[0]
    i.wr(off, b"\x83\x0c" + "ABCDEFGHIJKL".encode("utf-16-le")[:22] + bytes(8))
@recipe
def label_surrogate_pair(i):
    r = root_entry(i, 0x83) or root_entry(i, 0x03); off = r[0]
    i.wr(off, b"\x83\x04" + "a\U0001f600b".encode("utf-16-le").ljust(22, b"\0") + bytes(8))
@recipe
def label_lone_surrogate(i):
    r = root_entry(i, 0x83) or root_entry(i, 0x03); off = r[0]
    i.wr(off, b"\x83\x02" + b"\x00\xd8A\x00".ljust(22, b"\0") + bytes(8))
@recipe
def label_in_second_root_cluster(i):
    # move the label entry to the first free slot after the root's last set (a later cluster)
    r = root_entry(i, 0x83) or root_entry(i, 0x03); off = r[0]
    lab = b"\x83\x08" + "MovedLab".encode("utf-16-le").ljust(22, b"\0") + bytes(8)
    i.wr(off, b"\x03" + bytes(31))
    last = None
    for o, e in i.dir_entries(i.root, False, None):
        if e[0] == 0: last = o; break
    i.wr(last, lab)
@recipe
def guid_entry_a0(i):
    last = None
    for o, e in i.dir_entries(i.root, False, None):
        if e[0] == 0: last = o; break
    i.wr(last, b"\xa0\x00\x00\x00\x00\x00" + bytes(range(1, 17)) + bytes(10))
@recipe
def vendor_entries_top_level(i):
    ents = [b"\xe0" + bytes(31), b"\xe1" + bytes(31), b"\xe2" + bytes(31), b"\x41" + bytes(31), b"\xc0" + bytes(31), b"\x20" + bytes(31)]
    last = None
    for o, e in i.dir_entries(i.root, False, None):
        if e[0] == 0: last = o; break
    for k, e in enumerate(ents): i.wr(last + 32 * k, e)
@recipe
def vendor_secondary_in_set(i):
    # extend a.txt's set: the entry after it is a free slot only if it is last; so append a new set instead
    last = None
    for o, e in i.dir_entries(i.root, False, None):
        if e[0] == 0: last = o; break
    name = "vendor.txt".encode("utf-16-le")
    s = bytearray(32 * 4)
    s[0] = 0x85; s[1] = 3; s[4:6] = b"\x20\x00"
    s[32] = 0xC0; s[33] = 3; s[35] = 10; s[40:48] = struct.pack("<Q", 0); s[56:64] = struct.pack("<Q", 0)
    s[64] = 0xC1; s[66:66 + len(name)] = name
    s[96] = 0xE0; s[97] = 0; s[98:114] = bytes(range(16))
    i.wr(last, s); i.reseal_set([last, last + 32, last + 64, last + 96])

if __name__ == "__main__":
    base, outdir = sys.argv[1], sys.argv[2]
    names = sys.argv[3:] or list(R)
    for n in names:
        dst = os.path.join(outdir, "x_%s.img" % n)
        subprocess.run(["cp", "--sparse=always", base, dst], check=True)
        im = Img(dst)
        try: R[n](im)
        except Exception as e: print("RECIPE-FAILED", n, repr(e))
        im.f.close()
    print(len(names), "images")
