"""[r36-trees] The foliage atlas: leaf-cluster cards for the trees, bushes and
hedges, composited from CC0 leaf photo sets (ambientCG "Leaf Set" atlases:
single leaves and conifer sprays with colour, opacity, normal and roughness
maps, each set downloaded into its own folder by textures.py `fetch`).

Nothing here is drawn by hand: every cell is laid out from a seeded random
stream (so a rebuild gives the same atlas), each leaf a photo leaf cut out by
its opacity, turned, scaled and laid along a twig, the twigs drawn as round
stems. One atlas, 4 x 2 cells of 512 texels; the cell order is the game's
(`nd_procgen::trees::LeafCell`):

  0 broadleaf  lime/beech-like leaves on a twig spray (broadleaf, ball, bush)
  1 oak        lobed oak leaves
  2 plane      maple-shaped plane leaves, bigger
  3 birch      small serrated leaves (birch, acacia)
  4 tropical   glossy oval leaves (fig, banyan)
  5 conifer    a fir branch: needle sprays along an axis, the trunk end at u 0
  6 frond      a palm frond half-strip: narrow leaflets either side of a rib
               (also the yucca's blades)
  7 shrub      a dense clump of small leaves (bushes, hedges, scrub)

Outputs, as the surface sets (textures.py `process`), with full mips:
  albedo.dds BC3 sRGB: colour divided by the cell's own mean (stored at 0.5,
             the vertex colour sets the species' hue; the empty texels
             filled from their leaves, `push_pull`), alpha = coverage, its
             mips scaled to keep the coverage of an alpha test at 0.5 (so a
             far crown does not thin out);
  normal.dds BC5: each leaf's photo normal turned with the leaf, the twigs
             round;
  orm.dds    BC1: R occlusion (leaves deeper in the cluster darker), G
             roughness, B 0.5.
"""

import math
import os
import random

import imgcodec as ic

CELL = 512
COLS, ROWS = 4, 2
W, H = CELL * COLS, CELL * ROWS
TWIG = (0.20, 0.15, 0.10)  # linear, a dark brown stem


class Sprite:
    """One leaf (or spray) cut from a source atlas: its box, the anchor (the
    stem end) and the unit axis from the anchor to the tip, in source texels."""

    def __init__(self, box, anchor, axis, length):
        self.box, self.anchor, self.axis, self.length = box, anchor, axis, length


class Source:
    """A leaf set's maps at half size (512 across), as flat channel lists."""

    def __init__(self, folder, horizontal=False):
        def find(suffix):
            for n in sorted(os.listdir(folder)):
                if n.endswith("_" + suffix + ".png"):
                    return os.path.join(folder, n)
            return None

        def read(suffix):
            p = find(suffix)
            if not p:
                return None
            with open(p, "rb") as f:
                img = ic.decode_png(f.read())
            nw, nh = img.w // 2, img.h // 2
            return nw, nh, [ic.resize_box(c, img.w, img.h, nw, nh) for c in img.ch]

        w, h, col = read("Color")
        _, _, op = read("Opacity")
        _, _, nor = read("NormalGL")
        rough = read("Roughness")
        self.w, self.h = w, h
        self.col = [[ic.srgb_to_linear(v) for v in c] for c in col[:3]]
        self.a = op[0]
        self.nx = [v * 2 - 1 for v in nor[0]]
        self.ny = [v * 2 - 1 for v in nor[1]]
        self.rough = rough[2][0] if rough else [0.6] * (w * h)
        self.sprites = self._find(horizontal)
        print(os.path.basename(folder), len(self.sprites), "sprites", flush=True)

    def _find(self, horizontal):
        """Connected blobs of the opacity (on a coarse grid), each a sprite."""
        g = 4
        gw, gh = self.w // g, self.h // g
        occ = [0] * (gw * gh)
        for y in range(gh):
            for x in range(gw):
                s = 0.0
                for j in range(g):
                    row = (y * g + j) * self.w + x * g
                    s += sum(self.a[row:row + g])
                occ[y * gw + x] = 1 if s / (g * g) > 0.5 else 0
        seen = [False] * (gw * gh)
        out = []
        for start in range(gw * gh):
            if not occ[start] or seen[start]:
                continue
            stack, cells = [start], []
            seen[start] = True
            while stack:
                k = stack.pop()
                cells.append(k)
                cx, cy = k % gw, k // gw
                for dx in (-1, 0, 1):
                    for dy in (-1, 0, 1):
                        nx_, ny_ = cx + dx, cy + dy
                        if 0 <= nx_ < gw and 0 <= ny_ < gh:
                            n = ny_ * gw + nx_
                            if occ[n] and not seen[n]:
                                seen[n] = True
                                stack.append(n)
            if len(cells) < 40:
                continue
            xs = [k % gw for k in cells]
            ys = [k // gw for k in cells]
            x0, x1 = min(xs) * g, (max(xs) + 1) * g
            y0, y1 = min(ys) * g, (max(ys) + 1) * g
            if horizontal:
                # Conifer sprays lie across the image, the cut stem at the
                # right end.
                out.append(Sprite((x0, y0, x1, y1), ((x1 - 2), (y0 + y1) * 0.5), (-1.0, 0.0), x1 - x0))
            else:
                # Leaves stand up, the stalk at the bottom.
                out.append(Sprite((x0, y0, x1, y1), ((x0 + x1) * 0.5, y1 - 2), (0.0, -1.0), y1 - y0))
        return out

    def sample(self, x, y, box):
        """Bilinear (colour r g b, alpha, normal x y, roughness) at a source
        point inside the sprite's `box`, or None outside it."""
        if x < box[0] or y < box[1] or x >= box[2] or y >= box[3] or x >= self.w - 1 or y >= self.h - 1:
            return None
        x0, y0 = int(x), int(y)
        fx, fy = x - x0, y - y0
        i = y0 * self.w + x0
        j = i + self.w
        w00, w10, w01, w11 = (1 - fx) * (1 - fy), fx * (1 - fy), (1 - fx) * fy, fx * fy

        def bl(c):
            return c[i] * w00 + c[i + 1] * w10 + c[j] * w01 + c[j + 1] * w11

        a = bl(self.a)
        if a <= 0.004:
            return None
        return (bl(self.col[0]), bl(self.col[1]), bl(self.col[2]), a, bl(self.nx), bl(self.ny), bl(self.rough))


class Canvas:
    """One cell being laid out: premultiplied colour, alpha, normal x y,
    occlusion and roughness, accumulated front over back."""

    def __init__(self):
        n = CELL * CELL
        self.r, self.g, self.b, self.a = [0.0] * n, [0.0] * n, [0.0] * n, [0.0] * n
        self.nx, self.ny, self.ao, self.rough = [0.0] * n, [0.0] * n, [0.0] * n, [0.0] * n

    def over(self, i, r, g, b, a, nx, ny, ao, rough):
        k = 1.0 - a
        self.r[i] = r * a + self.r[i] * k
        self.g[i] = g * a + self.g[i] * k
        self.b[i] = b * a + self.b[i] * k
        self.nx[i] = nx * a + self.nx[i] * k
        self.ny[i] = ny * a + self.ny[i] * k
        self.ao[i] = ao * a + self.ao[i] * k
        self.rough[i] = rough * a + self.rough[i] * k
        self.a[i] = a + self.a[i] * k

    def leaf(self, src, sp, anchor, angle, length, shade, squeeze=1.0, flip=False):
        """Lay sprite `sp` with its stem at `anchor` (cell texels, y down),
        pointing `angle` (radians, 0 = +x, y down), `length` texels long;
        `squeeze` narrows it across; `shade` its occlusion."""
        k = sp.length / max(length, 1.0)
        dx, dy = math.cos(angle), math.sin(angle)
        px, py = -dy, dx
        ax, ay = sp.axis
        bx, by = -ay, ax
        if flip:
            bx, by = -bx, -by
        half_w = max(sp.box[2] - sp.box[0], sp.box[3] - sp.box[1]) / k * 0.75 + 2
        x0 = max(0, int(anchor[0] - half_w - length))
        x1 = min(CELL - 1, int(anchor[0] + half_w + length))
        y0 = max(0, int(anchor[1] - half_w - length))
        y1 = min(CELL - 1, int(anchor[1] + half_w + length))
        # The leaf's own normal turns with it: the source's (x, y) frame to
        # the cell's (the image's y runs down, the normal's y up).
        ca = dx * ax + dy * ay
        sa = dx * (-ay) + dy * ax
        sq = 1.0 / max(squeeze, 0.05)
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1):
                ox, oy = x + 0.5 - anchor[0], y + 0.5 - anchor[1]
                along = (ox * dx + oy * dy) * k
                across = (ox * px + oy * py) * k * sq
                sx = sp.anchor[0] + ax * along + bx * across
                sy = sp.anchor[1] + ay * along + by * across
                s = src.sample(sx, sy, sp.box)
                if s is None:
                    continue
                r, g, b, a, nx, ny, ro = s
                if flip:
                    nx = -nx
                # Turn the normal: image y down, normal y up.
                tx = nx * ca + ny * sa
                ty = -nx * sa + ny * ca
                self.over(y * CELL + x, r, g, b, min(1.0, a), tx, ty, shade, ro)

    def twig(self, pts, width, shade):
        """A round stem along a polyline of cell texels."""
        for (ax, ay), (bx, by) in zip(pts, pts[1:]):
            vx, vy = bx - ax, by - ay
            ln = math.hypot(vx, vy) or 1.0
            ux, uy = vx / ln, vy / ln
            x0, x1 = int(max(0, min(ax, bx) - width - 1)), int(min(CELL - 1, max(ax, bx) + width + 1))
            y0, y1 = int(max(0, min(ay, by) - width - 1)), int(min(CELL - 1, max(ay, by) + width + 1))
            for y in range(y0, y1 + 1):
                for x in range(x0, x1 + 1):
                    ox, oy = x + 0.5 - ax, y + 0.5 - ay
                    t = max(0.0, min(ln, ox * ux + oy * uy))
                    cx, cy = ax + ux * t, ay + uy * t
                    d = (x + 0.5 - cx) * (-uy) + (y + 0.5 - cy) * ux
                    w = width * 0.5
                    if abs(d) > w + 0.7:
                        continue
                    a = max(0.0, min(1.0, w + 0.7 - abs(d)))
                    side = d / max(w, 0.5)
                    side = max(-1.0, min(1.0, side))
                    # Round: the normal leans across the stem.
                    self.over(y * CELL + x, TWIG[0], TWIG[1], TWIG[2], a, -uy * side * 0.8, -ux * side * 0.8, shade, 0.8)


def curve(p0, p1, bend, n=8):
    """A gently bent polyline from p0 to p1 (bend: sideways share)."""
    vx, vy = p1[0] - p0[0], p1[1] - p0[1]
    px, py = -vy, vx
    out = []
    for i in range(n + 1):
        t = i / n
        s = math.sin(math.pi * t) * bend
        out.append((p0[0] + vx * t + px * s, p0[1] + vy * t + py * s))
    return out


def along(pts, t):
    """(point, unit direction) a share t along a polyline."""
    lens = [math.hypot(b[0] - a[0], b[1] - a[1]) for a, b in zip(pts, pts[1:])]
    total = sum(lens) or 1.0
    d = t * total
    for (a, b), ln in zip(zip(pts, pts[1:]), lens):
        if d <= ln or ln == lens[-1]:
            f = d / ln if ln else 0.0
            f = min(1.0, f)
            ux, uy = (b[0] - a[0]) / (ln or 1), (b[1] - a[1]) / (ln or 1)
            return (a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f), (ux, uy)
        d -= ln
    a, b = pts[-2], pts[-1]
    ln = math.hypot(b[0] - a[0], b[1] - a[1]) or 1.0
    return b, ((b[0] - a[0]) / ln, (b[1] - a[1]) / ln)


def fits(anchor, angle, length, width):
    tip = (anchor[0] + math.cos(angle) * length, anchor[1] + math.sin(angle) * length)
    m = width * 0.5 + 3
    return all(m <= v <= CELL - m for v in (tip[0], tip[1])) and all(3 <= v <= CELL - 3 for v in anchor)


def spray(cv, src, rng, leaves, size, aspect=0.7):
    """A twig spray: a stem up the cell with side twigs, leaves along them
    and at their tips, back to front."""
    c = CELL
    stem = curve((c * 0.5, c * 0.985), (c * (0.5 + rng.uniform(-0.06, 0.06)), c * 0.16), rng.uniform(-0.08, 0.08))
    twigs = [stem]
    for k, t in enumerate((0.22, 0.38, 0.52, 0.66, 0.8)):
        p, (ux, uy) = along(stem, t)
        side = 1 if k % 2 == 0 else -1
        a = math.atan2(uy, ux) + side * rng.uniform(0.55, 0.9)
        ln = c * rng.uniform(0.26, 0.38) * (1.1 - t * 0.4)
        end = (p[0] + math.cos(a) * ln, p[1] + math.sin(a) * ln)
        end = (min(max(end[0], c * 0.08), c * 0.92), min(max(end[1], c * 0.06), c * 0.94))
        twigs.append(curve(p, end, rng.uniform(-0.12, 0.12), 5))
    for k, tw in enumerate(twigs):
        cv.twig(tw, 4.5 if k == 0 else 2.6, 0.7)
    lens = [sum(math.hypot(b[0] - a[0], b[1] - a[1]) for a, b in zip(t, t[1:])) for t in twigs]
    total = sum(lens)
    placed = []
    for n in range(leaves * 3):
        if len(placed) >= leaves:
            break
        # A twig by its length, a point along it (more toward the tip).
        r = rng.uniform(0, total)
        ti = 0
        while ti < len(lens) - 1 and r > lens[ti]:
            r -= lens[ti]
            ti += 1
        t = min(1.0, 0.15 + 0.85 * math.sqrt(rng.random()))
        p, (ux, uy) = along(twigs[ti], t)
        base = math.atan2(uy, ux)
        side = rng.choice((-1, 1))
        ang = base + side * rng.uniform(0.35, 1.25) if t < 0.97 else base + rng.uniform(-0.3, 0.3)
        sp = rng.choice(src.sprites)
        ln = c * rng.uniform(*size)
        wd = ln * (sp.box[2] - sp.box[0]) / max(1, sp.box[3] - sp.box[1]) if sp.axis[1] else ln * aspect
        ok = False
        for _ in range(3):
            if fits(p, ang, ln, wd):
                ok = True
                break
            ln *= 0.8
            wd *= 0.8
        if not ok:
            continue
        placed.append((rng.random(), sp, p, ang, ln, rng.random() < 0.5))
    placed.sort(key=lambda x: x[0])
    for z, sp, p, ang, ln, flip in placed:
        cv.leaf(src, sp, p, ang, ln, 0.6 + 0.4 * z, flip=flip)


def fir(cv, src, rng):
    """A fir branch from the trunk end (u 0, left) out: needle sprays along
    a drooping axis, the last one its tip."""
    c = CELL
    axis = curve((2, c * 0.46), (c * 0.97, c * 0.56), 0.04, 10)
    cv.twig(axis, 5.0, 0.6)
    items = []
    for k in range(14):
        t = 0.08 + 0.86 * k / 13
        p, (ux, uy) = along(axis, t)
        base = math.atan2(uy, ux)
        side = 1 if k % 2 == 0 else -1
        ang = base + side * rng.uniform(0.55, 0.85)
        ln = c * (0.42 - 0.18 * t) * rng.uniform(0.85, 1.1)
        items.append((rng.random(), p, ang, ln))
    p, (ux, uy) = along(axis, 0.7)
    items.append((1.1, p, math.atan2(uy, ux), c * 0.32))
    items.sort(key=lambda x: x[0])
    for z, p, ang, ln in items:
        sp = rng.choice(src.sprites)
        for _ in range(4):
            if fits(p, ang, ln, ln * 0.3):
                break
            ln *= 0.82
        cv.leaf(src, sp, p, ang, ln, 0.62 + 0.38 * min(z, 1.0), flip=rng.random() < 0.5)


def frond(cv, src, rng):
    """A palm frond along the cell: a rib left (the crown) to right (the
    tip), narrow leaflets either side angled toward the tip, longest mid-way."""
    c = CELL
    rib = curve((2, c * 0.5), (c - 3, c * 0.5), 0.0, 4)
    items = []
    n = 26
    for k in range(n):
        t = 0.05 + 0.92 * k / (n - 1)
        for side in (-1, 1):
            p = (2 + (c - 6) * t, c * 0.5)
            ang = side * (0.75 + 0.2 * t + rng.uniform(-0.08, 0.08))
            ln = c * 0.47 * math.sin(math.pi * (0.12 + 0.82 * t)) * rng.uniform(0.9, 1.05)
            items.append((rng.random(), p, ang, ln))
    items.sort(key=lambda x: x[0])
    for z, p, ang, ln in items:
        sp = rng.choice(src.sprites)
        for _ in range(4):
            if fits(p, ang, ln, ln * 0.1):
                break
            ln *= 0.85
        cv.leaf(src, sp, p, ang, ln, 0.7 + 0.3 * z, squeeze=0.22, flip=rng.random() < 0.5)
    cv.twig(rib, 6.0, 0.9)


def clump(cv, src, rng, leaves):
    """A shrub's clump: small leaves all over a round patch, a few stems."""
    c = CELL
    for k in range(5):
        a = -math.pi / 2 + rng.uniform(-0.9, 0.9)
        cv.twig(curve((c * 0.5, c * 0.97), (c * 0.5 + math.cos(a) * c * 0.38, c * 0.97 + math.sin(a) * c * 0.62), rng.uniform(-0.1, 0.1), 5), 2.4, 0.6)
    items = []
    for n in range(leaves):
        r = c * 0.44 * math.sqrt(rng.random())
        a = rng.uniform(0, 2 * math.pi)
        p = (c * 0.5 + math.cos(a) * r, c * 0.52 + math.sin(a) * r * 0.95)
        items.append((rng.random(), p, rng.uniform(0, 2 * math.pi), c * rng.uniform(0.08, 0.13)))
    items.sort(key=lambda x: x[0])
    for z, p, ang, ln in items:
        sp = rng.choice(src.sprites)
        if not fits(p, ang, ln, ln * 0.7):
            continue
        cv.leaf(src, sp, p, ang, ln, 0.55 + 0.45 * z, flip=rng.random() < 0.5)


# (cell name, source folder under textures_src, layout, seed)
CELLS = [
    # [r36-trees] (fix pass) Denser sprays (about half as many leaves
    # again): at a card's 20-30 % coverage a crown of cards read thin and
    # see-through from 60 m up (review r36-trees #7).
    ("broadleaf", "src_leaf_beech", lambda cv, s, r: spray(cv, s, r, 100, (0.12, 0.18)), 11),
    ("oak", "src_leaf_oak", lambda cv, s, r: spray(cv, s, r, 92, (0.13, 0.19)), 12),
    ("plane", "src_leaf_maple", lambda cv, s, r: spray(cv, s, r, 58, (0.17, 0.24)), 13),
    ("birch", "src_leaf_birch", lambda cv, s, r: spray(cv, s, r, 140, (0.09, 0.13)), 14),
    ("tropical", "src_leaf_glossy", lambda cv, s, r: spray(cv, s, r, 62, (0.16, 0.24)), 15),
    ("conifer", "src_leaf_conifer", fir, 16),
    ("frond", "src_leaf_glossy", frond, 17),
    ("shrub", "src_leaf_small", lambda cv, s, r: clump(cv, s, r, 260), 18),
]
SOURCES = {
    "src_leaf_beech": False,
    "src_leaf_oak": False,
    "src_leaf_maple": False,
    "src_leaf_birch": False,
    "src_leaf_glossy": False,
    "src_leaf_conifer": True,
    "src_leaf_small": False,
}


def coverage_mips(alpha_levels, cut=0.5):
    """Scale each mip's alpha so the share of texels passing an alpha test
    at `cut` stays the full-size level's (Castano 2010): else a crown
    thins out as it shrinks into its mips."""
    w0, h0, a0 = alpha_levels[0]
    want = sum(1 for v in a0 if v >= cut) / len(a0)
    out = [alpha_levels[0]]
    for w, h, a in alpha_levels[1:]:
        lo, hi = 0.0, 8.0
        for _ in range(14):
            mid = (lo + hi) * 0.5
            cov = sum(1 for v in a if v * mid >= cut) / len(a)
            if cov < want:
                lo = mid
            else:
                hi = mid
        k = (lo + hi) * 0.5
        out.append((w, h, [min(1.0, v * k) for v in a]))
    return out


def push_pull(chans, weight, w, h):
    """[r36-trees] (fix 3) Fill every channel's empty texels from its
    neighbours (push-pull: averaged down a pyramid by `weight`, then
    pushed back up into what the weight leaves open), so a transparent
    texel next to a leaf carries that leaf's colour, normal, occlusion and
    roughness, not a neutral grey: the alpha test's lowered cut at
    distance (`foliage.rs` leaf_cut) lets a mip's blurred fringe through,
    and grey there showed as pale flakes round the crowns (review
    r36-trees fix 2 re-review). A texel keeps its own value by its weight
    (1 where it is leaf)."""
    levels = [(w, h, [[v * wt for v, wt in zip(c, weight)] for c in chans], list(weight))]
    while levels[-1][0] > 1 or levels[-1][1] > 1:
        pw, ph, pc, pwt = levels[-1]
        nw, nh = max(1, pw // 2), max(1, ph // 2)
        nc = [[0.0] * (nw * nh) for _ in chans]
        nwt = [0.0] * (nw * nh)
        for y in range(nh):
            for x in range(nw):
                o = y * nw + x
                idx = [min(2 * y + dy, ph - 1) * pw + min(2 * x + dx, pw - 1) for dy in (0, 1) for dx in (0, 1)]
                sw = sum(pwt[i] for i in idx)
                if sw <= 0.0:
                    continue
                k = min(1.0, sw) / sw
                nwt[o] = min(1.0, sw)
                for c in range(len(chans)):
                    nc[c][o] = sum(pc[c][i] for i in idx) * k
        levels.append((nw, nh, nc, nwt))
    for li in range(len(levels) - 2, -1, -1):
        fw, fh, fc, fwt = levels[li]
        cw, ch_, cc, cwt = levels[li + 1]
        for y in range(fh):
            for x in range(fw):
                o = y * fw + x
                if fwt[o] >= 1.0:
                    continue
                co = min(y // 2, ch_ - 1) * cw + min(x // 2, cw - 1)
                cwo = cwt[co]
                if cwo <= 0.0:
                    continue
                r = (1.0 - fwt[o]) / cwo
                for c in range(len(chans)):
                    fc[c][o] += cc[c][co] * r
                fwt[o] = 1.0
    _, _, fc, fwt = levels[0]
    return [[v / wt if wt > 0.0 else 0.5 for v, wt in zip(c, fwt)] for c in fc]


def build(src_root, out_dir, chroma=0.6):
    """Lay out every cell and write albedo/normal/orm DDS files; returns the
    atlas's mean linear colour (over the leaves)."""
    srcs = {name: Source(os.path.join(src_root, name), horizontal) for name, horizontal in SOURCES.items()}
    n = W * H
    R, G, B, A = [0.5] * n, [0.5] * n, [0.5] * n, [0.0] * n
    NX, NY, AO, RO = [0.0] * n, [0.0] * n, [1.0] * n, [0.6] * n
    sums = [0.0, 0.0, 0.0]
    count = 0.0
    for k, (name, src, layout, seed) in enumerate(CELLS):
        cv = Canvas()
        layout(cv, srcs[src], random.Random(seed))
        ox, oy = (k % COLS) * CELL, (k // COLS) * CELL
        # The cell's mean colour over its leaves (alpha weighted).
        wsum = sum(cv.a) or 1.0
        mean = [sum(c) / wsum for c in (cv.r, cv.g, cv.b)]
        for c in range(3):
            sums[c] += mean[c] * wsum
        count += wsum
        ml = 0.2126 * mean[0] + 0.7152 * mean[1] + 0.0722 * mean[2]
        # The cell's own channels (colour, normal, occlusion, roughness),
        # each texel weighted by its coverage, dilated into the empty ones.
        cr_, cg_, cb_, cnx, cny, cao, cro = ([0.0] * (CELL * CELL) for _ in range(7))
        wt = [0.0] * (CELL * CELL)
        for y in range(CELL):
            for x in range(CELL):
                i = y * CELL + x
                o = (oy + y) * W + ox + x
                a = cv.a[i]
                if a <= 0.001:
                    continue
                cr, cg, cb = cv.r[i] / a, cv.g[i] / a, cv.b[i] / a
                lum = 0.2126 * cr + 0.7152 * cg + 0.0722 * cb
                light = lum / max(ml, 1e-4) * 0.5
                rgb = []
                for cc, m in ((cr, mean[0]), (cg, mean[1]), (cb, mean[2])):
                    hue = cc / max(m, 1e-4) * 0.5
                    rgb.append(max(0.0, min(1.0, light + chroma * (hue - light))))
                cr_[i], cg_[i], cb_[i] = rgb
                cnx[i], cny[i] = cv.nx[i] / a, cv.ny[i] / a
                cao[i] = cv.ao[i] / a
                cro[i] = cv.rough[i] / a
                wt[i] = min(1.0, a * 2.0)
                A[o] = a
        # [r36-trees] (fix 3) The empty texels take their leaves' values
        # (push-pull), not 0.5 grey and a flat, unshaded normal: the mips
        # then blur leaf into leaf-coloured fringe (`push_pull`).
        filled = push_pull([cr_, cg_, cb_, cnx, cny, cao, cro], wt, CELL, CELL)
        for y in range(CELL):
            for x in range(CELL):
                i = y * CELL + x
                o = (oy + y) * W + ox + x
                R[o], G[o], B[o], NX[o], NY[o], AO[o], RO[o] = (c[i] for c in filled)
        print("cell", k, name, "coverage %.2f" % (sum(1 for v in cv.a if v >= 0.5) / len(cv.a)), flush=True)

    # The game's orientation: rows flipped (v runs up), normal y negated.
    def flip(c):
        rows = [c[y * W:(y + 1) * W] for y in range(H)]
        return [v for row in reversed(rows) for v in row]

    R, G, B, A, NX, NY, AO, RO = (flip(c) for c in (R, G, B, A, NX, NY, AO, RO))
    NY = [-v for v in NY]
    os.makedirs(out_dir, exist_ok=True)
    levels = ic.mip_chain([R, G, B], W, H)
    alevels = coverage_mips([(w, h, ch[0]) for (w, h, ch) in ic.mip_chain([A], W, H)])
    data = bytearray()
    for (w, h, ch), (_, _, a) in zip(levels, alevels):
        srgb = [[ic.linear_to_srgb(v) for v in c] for c in ch]
        data += ic.bc3(srgb[0], srgb[1], srgb[2], a, w, h)
    alb = ic.dds(W, H, len(levels), ic.DXGI_BC3_UNORM_SRGB, bytes(data))
    nl = ic.mip_chain([NX, NY], W, H, renorm_normal=True)
    nl = [(w, h, [[v * 0.5 + 0.5 for v in c] for c in ch]) for (w, h, ch) in nl]
    nor = ic.dds(W, H, len(nl), ic.DXGI_BC5_UNORM, b"".join(ic.bc5(ch[0], ch[1], w, h) for (w, h, ch) in nl))
    ol = ic.mip_chain([AO, RO, [0.5] * n], W, H)
    orm = ic.dds(W, H, len(ol), ic.DXGI_BC1_UNORM, b"".join(ic.bc1(ch[0], ch[1], ch[2], w, h) for (w, h, ch) in ol))
    for name, d in (("albedo.dds", alb), ("normal.dds", nor), ("orm.dds", orm)):
        with open(os.path.join(out_dir, name), "wb") as f:
            f.write(d)
    # A preview (the atlas over grey, as laid out).
    pv = [[0.5 * (1 - a) + ic.linear_to_srgb(v) * a for v, a in zip(c, A)] for c in (R, G, B)]
    pw, ph = W // 2, H // 2
    small = [ic.resize_box(c, W, H, pw, ph) for c in pv]
    small = [flip_small(c, pw, ph) for c in small]
    with open(os.path.join(src_root, "foliage_preview.png"), "wb") as f:
        f.write(ic.encode_png(ic.Img(pw, ph, small)))
    return [s / max(count, 1e-6) for s in sums]


def flip_small(c, w, h):
    rows = [c[y * w:(y + 1) * w] for y in range(h)]
    return [v for row in reversed(rows) for v in row]
