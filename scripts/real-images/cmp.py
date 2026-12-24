#!/usr/bin/env python3
"""cmp.py LINUX LAMEXFAT: prints one summary line and up to 10 differences. Exit 0 when
every entry matches (or both refused)."""
import sys

def load(p):
    d, refused, vol = {}, None, ""
    for l in open(p, encoding="utf-8", errors="surrogateescape").read().split("\n"):
        if not l: continue
        if l.startswith("REFUSED"): refused = l; continue
        if l.startswith("V\t"): vol = l[2:]; continue
        f = l.split("\t")
        if len(f) < 2 or f[0] not in ("f", "d", "E", "q"): continue
        d[(f[0] if f[0] in "Eq" else "x", f[1])] = l
    return d, refused, vol

ref, rr, rv = load(sys.argv[1]); lf, lr, lv = load(sys.argv[2])
if rr or lr:
    print("REFUSED linux=%r lamexfat=%r" % (rr and rr[:110], lr and lr[:110]))
    sys.exit(0 if (rr and lr) else 2)
exact = sum(1 for k, v in ref.items() if lf.get(k) == v and k[0] == "x")
qok = sum(1 for k, v in ref.items() if lf.get(k) == v and k[0] == "q")
bad = [(k, v, lf.get(k)) for k, v in ref.items() if lf.get(k) != v]
extra = [k for k in lf if k not in ref]
nq = sum(1 for k in ref if k[0] == "q")
files = sum(1 for v in ref.values() if v.startswith("f\t")); dirs = sum(1 for v in ref.values() if v.startswith("d\t"))
vmis = "" if rv == lv else " VOLUME linux=[%s] lamexfat=[%s]" % (rv, lv)
print("entries=%d (files %d, dirs %d) exact=%d queries=%d/%d mismatch=%d extra=%d%s" % (files + dirs, files, dirs, exact, qok, nq, len(bad), len(extra), vmis))
for k, a, b in bad[:10]:
    print("  LINUX    ", a[:180]); print("  LAMEXFAT ", (b or "<missing>")[:180])
for k in extra[:5]: print("  EXTRA    ", lf[k][:180])
sys.exit(0 if not bad and not extra and rv == lv else 1)
