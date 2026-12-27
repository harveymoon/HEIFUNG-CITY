"""[r45-people] A picture of the people the game's own code put together and
posed: `cargo run -p nd_procgen --features probes --example people_sheet --
<file> <what>`, then `python -I tools/people/sheet.py <file> <out.png>
[turn] [pixels per meter] [middle height]`."""

import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np

import preview


def figures(path):
    with open(path, "rb") as f:
        b = f.read()
    at, out = 0, []

    def array(dtype, *shape):
        nonlocal at
        a = np.frombuffer(b, dtype, int(np.prod(shape)), at).reshape(shape)
        at += a.nbytes
        return a

    while at < len(b):
        row, label, v, i = struct.unpack_from("<4I", b, at)
        at += 16
        name = b[at : at + label].decode()
        at += label
        p, n, c, t = array("<f4", v, 3), array("<f4", v, 3), array("<f4", v, 4), array("<u4", i // 3, 3)
        # The figure's space (+X ahead, the left at -Z) to the source's.
        back = lambda a: np.stack([-a[:, 2], a[:, 1], a[:, 0]], 1).astype(float)
        sky = 0.25 + 0.75 * c[:, 3:4]
        out.append((row, name, dict(v=back(p), n=back(n), t=t.astype(int), c=(c[:, :3] * sky).astype(float))))
    return out


if __name__ == "__main__":
    src, dst = sys.argv[1:3]
    turn, k, mid = (float(x) for x in (sys.argv[3:6] + ["0.6", "200", "0.9"][len(sys.argv[3:6]) :]))
    rows = {}
    for row, name, m in figures(src):
        q = m["v"][np.abs(m["v"][:, 1] - mid) < 1.2]
        half = max(0.30, np.abs(q[:, [0, 2]]).max() + 0.03) if mid > 0.2 else 0.17
        size = (int(2 * half * k), int((2.2 if mid > 0.2 else 0.42) * k))
        rows.setdefault(row, []).append(preview.picture([m], size[0], size[1], np.array([0, mid, 0.0]), k, turn))
    from PIL import Image

    rows = [preview.row(r) for _, r in sorted(rows.items())]
    s = Image.new("RGB", (max(r.width for r in rows), sum(r.height for r in rows)), (205, 210, 216))
    y = 0
    for r in rows:
        s.paste(r, (0, y))
        y += r.height
    s.save(dst)
