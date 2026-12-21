# Minimal exFAT populator written from the Microsoft specification; used on mkfs.exfat volumes.
import struct, mmap, hashlib, os
class Vol:
    def __init__(s, path):
        s.f = open(path, 'r+b'); s.m = mmap.mmap(s.f.fileno(), 0); b = s.m[:512]
        s.bps = 1 << b[108]; s.spc = 1 << b[109]; s.cs = s.bps * s.spc
        s.fat, s.fatlen, s.heap, s.count, s.root = struct.unpack_from('<5I', b, 80)
        s.fat *= s.bps; s.heap *= s.bps
        raw = s.m[s.off(s.root):s.off(s.root) + s.cs]
        for i in range(0, len(raw), 32):
            if raw[i] == 0x81: s.bm = struct.unpack_from('<I', raw, i + 20)[0]
            if raw[i] == 0x82:
                c, n = struct.unpack_from('<I', raw, i + 20)[0], struct.unpack_from('<Q', raw, i + 24)[0]
                t = b''.join(s.m[s.off(x):s.off(x) + s.cs] for x in s.chain(c))[:n]
                w = struct.unpack('<%dH' % (n // 2), t); u = []; k = 0
                while k < len(w):
                    if w[k] == 0xFFFF and k + 1 < len(w): u.extend(range(len(u), len(u) + w[k + 1])); k += 2
                    else: u.append(w[k]); k += 1
                s.up = u
        s.next = 2
        s.dirs = {s.root: (s.chain(s.root), s.used(raw))}
    def used(s, raw):
        i = 0
        while i < len(raw) and raw[i] != 0: i += 32
        return i
    def off(s, c): return s.heap + (c - 2) * s.cs
    def ent(s, c): return struct.unpack_from('<I', s.m, s.fat + 4 * c)[0]
    def chain(s, c):
        out = [c]
        while 2 <= s.ent(out[-1]) < 0xFFFFFFF6: out.append(s.ent(out[-1]))
        return out
    def bit(s, c):
        bm = s.chain(s.bm); i = c - 2
        return s.off(bm[i // 8 // s.cs]) + i // 8 % s.cs, 1 << (i % 8)
    def isfree(s, c):
        o, m = s.bit(c); return not s.m[o] & m
    def take(s, c):
        o, m = s.bit(c); s.m[o] = s.m[o] | m
    def alloc(s, n):
        got = []
        c = s.next
        while len(got) < n:
            if s.isfree(c): got.append(c)
            c += 1
        for c in got: s.take(c)
        s.next = got[-1] + 1 if got else s.next
        return got
    def link(s, cl):
        for a, b in zip(cl, cl[1:]): struct.pack_into('<I', s.m, s.fat + 4 * a, b)
        struct.pack_into('<I', s.m, s.fat + 4 * cl[-1], 0xFFFFFFFF)
    def entryset(s, name, attr, first, dlen, vdl, contig):
        u = name.encode('utf-16-le'); units = list(struct.unpack('<%dH' % (len(u) // 2), u))
        h = 0
        for x in units:
            x = s.up[x] if x < len(s.up) else x
            for byte in (x & 255, x >> 8): h = ((h >> 1 | h << 15) + byte) & 0xFFFF
        nfe = (len(units) + 14) // 15
        e = bytearray(32 * (2 + nfe))
        e[0] = 0x85; e[1] = 1 + nfe; struct.pack_into('<H', e, 4, attr)
        ts = (46 << 25) | (1 << 21) | (1 << 16)
        for o in (8, 12, 16): struct.pack_into('<I', e, o, ts)
        e[32] = 0xC0; e[33] = (1 if first else 0) | (2 if contig else 0); e[35] = len(units); struct.pack_into('<H', e, 36, h)
        struct.pack_into('<Q', e, 40, vdl); struct.pack_into('<I', e, 52, first); struct.pack_into('<Q', e, 56, dlen)
        for k in range(nfe):
            o = 64 + 32 * k; e[o] = 0xC1
            part = units[15 * k:15 * k + 15]
            struct.pack_into('<%dH' % len(part), e, o + 2, *part)
        c = 0
        for i, byte in enumerate(e):
            if i in (2, 3): continue
            c = ((c >> 1 | c << 15) + byte) & 0xFFFF
        struct.pack_into('<H', e, 2, c)
        return bytes(e)
    def put(s, dirc, raw):
        clusters, used = s.dirs[dirc]
        while used + len(raw) > len(clusters) * s.cs:
            assert dirc == s.root or s.grow[dirc], 'full'
            n = s.alloc(1)[0]; s.m[s.off(n):s.off(n) + s.cs] = bytes(s.cs); clusters.append(n)
            if dirc == s.root: s.link(clusters)
        for i in range(0, len(raw), 32):
            p = used + i; o = s.off(clusters[p // s.cs]) + p % s.cs
            s.m[o:o + 32] = raw[i:i + 32]
        s.dirs[dirc] = (clusters, used + len(raw))
        return used
    def file(s, dirc, name, data, mode='contig', vdl=None, dlen=None):
        n = (len(data) + s.cs - 1) // s.cs
        cl = []
        if n:
            if mode == 'frag':
                a = s.alloc(2 * n); cl = a[::2]
                for x in a[1::2]:
                    o, m = s.bit(x); s.m[o] = s.m[o] & ~m & 255
                cl = cl[::-1]; s.link(cl)
            else:
                cl = s.alloc(n)
                if mode == 'chain': s.link(cl)
        for i, c in enumerate(cl):
            part = data[i * s.cs:(i + 1) * s.cs]; s.m[s.off(c):s.off(c) + len(part)] = part
        s.put(dirc, s.entryset(name, 0x20, cl[0] if cl else 0, len(data) if dlen is None else dlen, len(data) if vdl is None else vdl, mode == 'contig' and bool(cl)))
        return cl
    grow = {}
    def mkdir(s, parent, name, clusters=1, contig=True, fill=None):
        cl = s.alloc(clusters)
        if not contig: s.link(cl)
        for c in cl: s.m[s.off(c):s.off(c) + s.cs] = bytes(s.cs)
        s.dirs[cl[0]] = (cl, 0); s.grow[cl[0]] = False
        s.put(parent, s.entryset(name, 0x10, cl[0], clusters * s.cs, clusters * s.cs, contig))
        return cl[0]
    def close(s): s.m.flush(); s.m.close(); s.f.close()
