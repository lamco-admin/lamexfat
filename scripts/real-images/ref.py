#!/usr/bin/env python3
"""ref.py MNT: prints the tree under a mounted exFAT volume in the audit's line format:
d<TAB>PATH, f<TAB>PATH<TAB>SIZE<TAB>SHA256, E<TAB>PATH<TAB>ERROR, and q<TAB>PATH<TAB>RESULT
for case-variant lookups (size, d, or - when Linux says no such file). Sorted."""
import hashlib, os, sys

def esc(s):
    return s.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n").replace("\r", "\\r")

out, queries = [], []

def probe(parent_fs, parent_pub, name):
    variants = {name.swapcase(), name.upper(), name.lower()} - {name}
    for v in sorted(variants):
        full = os.path.join(parent_fs, v)
        try:
            st = os.stat(full)
            r = "d" if os.path.isdir(full) else str(st.st_size)
        except OSError:
            r = "-"
        queries.append("q\t%s\t%s" % (parent_pub + "/" + esc(v), r))

def walk(root, prefix, depth=0):
    try:
        entries = list(os.scandir(root))
    except OSError as e:
        out.append("E\t%s\t%s" % (esc(prefix), e)); return
    for e in entries:
        path = prefix + "/" + esc(e.name)
        full = os.path.join(root, e.name)
        if len(queries) < 600 and (not e.name.isascii() or len(queries) < 120 or depth == 0):
            probe(root, prefix, e.name)
        try:
            if e.is_dir(follow_symlinks=False):
                out.append("d\t" + path); walk(full, path, depth + 1)
            else:
                h = hashlib.sha256(); n = 0
                with open(full, "rb") as f:
                    while True:
                        b = f.read(1 << 22)
                        if not b: break
                        h.update(b); n += len(b)
                size = os.stat(full).st_size
                out.append("f\t%s\t%d\t%s%s" % (path, size, h.hexdigest(), "" if n == size else "\tread=%d" % n))
        except OSError as err:
            out.append("E\t%s\t%s" % (path, err))

walk(sys.argv[1], "")
out.sort(); queries.sort()
sys.stdout.write("\n".join(out + queries) + "\n")
