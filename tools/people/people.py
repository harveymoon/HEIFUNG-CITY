"""[r45-people] The people pipeline: MakeHuman's public-domain body data into
the small files the game's people are put together from.

What it writes to assets/people/ (Git LFS, embedded by crates/nd_people):
  <part>.ndp    one piece of a person: a head's skin, a T-shirt, a shoe...
                Three levels out of ONE set of vertices (the far one's first,
                then the near one's, then the closest one's), its shape on
                every corner body, bone weights, texture coordinates;
  body.ndb      the corner bodies' joints, and the names of a face's sliders;
  *.dds         pictures: a face's hair, blood, lines and marks, folds of cloth,
                strands of hair, pores (pictures.py);
  CREDITS.md    where the data comes from.
The layouts are written down where they are read: crates/nd_people/src/lib.rs.

A CORNER BODY is one of the source's own shapes: a woman or a man, a baby,
child, grown-up or old one, thin or heavy, slight or strong, of three kinds of
face. Every person is a mix of them, and a part's file holds the part on all
of them (as a mean and a few directions). Clothes are cut on each corner body
(cuts.py), so they fit whoever is mixed.

Everyone is always clothed: skin is only cut where clothes leave it open
(parts.py), so the files hold no unclothed body, and `check` fails if one
ever does.

Run isolated, numpy and Pillow only:  python -I tools/people/people.py build
  build [parts]   make the files (all, in some processes, or only the named
                  parts here; `pictures` for those)
  check           read them back: sizes, budgets, no bare skin, the source's hashes
  sheet <out.png> a picture of dressed people from the game's files alone
The source (read only, never run) is ND_PEOPLE_SRC, else
Q:/BUILD_CACHE/Heifung_District/models_src/makehuman. `sources.lock.json` pins
its version and the hash of every file read; a build never needs it.
"""

import json
import os
import struct
import subprocess
import sys
import time

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)  # -I leaves the script's own folder off the path.
import cuts as ct  # noqa: E402
import far  # noqa: E402
import files as fl  # noqa: E402
import hair as hr  # noqa: E402
import meshops as mo  # noqa: E402
import parts as pt  # noqa: E402
import pictures  # noqa: E402
import raster  # noqa: E402
import rig as rg  # noqa: E402
import source as so  # noqa: E402
import trims as tr  # noqa: E402
import wardrobe as wd  # noqa: E402

ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
OUT = os.path.join(ROOT, "assets", "people")
LOCK = os.path.join(HERE, "sources.lock.json")
SRC = os.environ.get("ND_PEOPLE_SRC", "Q:/BUILD_CACHE/Heifung_District/models_src/makehuman")
VERSION = "MakeHuman (github.com/makehumancommunity/makehuman) commit a8bc2d54ff0ac92e78ff71431b1023eda42bf482, 2024-06-26, data/ (CC0 1.0)"
METER = 0.1  # the source's unit

# ── the parts ────────────────────────────────────────────────────────────────


def make(kit, only=None):
    """name -> (a function that cuts the part, triangles at each level)."""
    v, tris = kit.ref.v, kit.body_tris
    part, t = kit.parts_of(v, kit.rig.w)
    arms, legs = (part == ct.ARM_L) | (part == ct.ARM_R), part >= ct.LEG_L
    near = lambda m: np.nonzero(m[tris].any(1))[0]
    scalp = lambda: np.nonzero((v[tris][:, :, 1] > kit.ref.h("neck")[1]).all(1) & (np.abs(v[tris][:, :, 0]) < 1.3).all(1))[0]
    ankle = kit.ref.h("foot.L")[1]

    def head():
        # Down to a little under the widest collar.
        f = np.where(arms | legs | (v[:, 1] - kit.hip < 3.0), -1, -wd.neckline(kit, v, 1.0, 1.16))
        # (A collar's line says nothing about the back of the skull.)
        f[(part == ct.TORSO) & (v[:, 1] > kit.ref.h("neck")[1] + 0.3)] = 1.0
        seen, inner = pt.shown(kit)
        h = pt.Skin(kit, "head", np.nonzero(seen & (f[tris] > 0).any(1))[0], f, shut=1.0, inner=inner)
        # Unrolled around its axis, as the pictures of a face are drawn; where
        # that closes behind, a face's corners stay together.
        at = h.mix(v)
        h.uv = pictures.chart(at)[h.tris]
        whole = 360 / (2 * pictures.HALF)
        h.uv[..., 0] = h.uv[:, :1, 0] + (h.uv[..., 0] - h.uv[:, :1, 0] + whole / 2) % whole - whole / 2
        # How much of it is scalp, under whatever hair there is; what is well
        # under any head of hair, which goes where there is one.
        h.tone = ct.smoothstep(0.0, 0.10, hr.inside(kit, at, hr.SHORT))
        deep = np.min([hr.inside(kit, at, x) for x in (hr.SHORT, hr.LONGER, hr.ROUND)], 0) > 0.36
        h.band[(h.band < ct.INSIDE) & deep[h.tris].all(1)] = pt.SCALP
        return h

    def skin(name, faces, f):
        # Texture coordinates in meters, near enough.
        p = pt.Skin(kit, name, faces, f)
        a, b = p.mix(v)[p.tris], p.uv
        size = lambda q, r: np.abs(q[:, 0] * r[:, 1] - q[:, 1] * r[:, 0])
        flat = size(b[:, 1] - b[:, 0], b[:, 2] - b[:, 0]).sum()
        p.uv = b * np.sqrt(np.linalg.norm(np.cross(a[:, 1] - a[:, 0], a[:, 2] - a[:, 0]), axis=1).sum() / flat) * METER
        return p

    all_ = {
        "head": (head, (2980, 620, 0)),
        "eyes": (lambda: pt.Eyes(kit), (252, 56, 0)),
        **{n: ((lambda f=f: f(kit, scalp())), None) for n, f in hr.STYLES.items()},
        "hands": (lambda: skin("hands", near(arms & (t > 1.6)), np.where(arms, (t - 1.72) * 3, -1)), (900, 230, 12)),
        "arms": (lambda: skin("arms", near(arms & (t > 0.3)), np.where(arms, (t - 0.36) * 2.5, -1)), (1100, 330, 18)),
        "shins": (lambda: skin("shins", near(legs & (t > 0.5) & (t < 2.2)), np.where(legs, np.minimum((t - 0.62) * 3.7, v[:, 1] - ankle - 0.02), -1)), (320, 120, 16)),
        "feet": (lambda: skin("feet", near(legs & (v[:, 1] < ankle + 0.7)), np.where(legs, ankle + 0.13 - v[:, 1], -1)), (760, 180, 16)),
        "tee": (lambda: wd.top(kit, "tee", 0.52, -0.25), (1500, 400, 34)),
        "swimtop": (lambda: wd.top(kit, "swimtop", 0.42, 0.10, wide=0.72, front=0.80, room=0.45, sleeve_room=0.05, folded=0.4, seed=2), (1300, 360, 36)),
        "sweater": (lambda: wd.top(kit, "sweater", 1.93, 0.0, room=1.25, cuffs=True, seed=3), (1700, 460, 40)),
        "shirt": (lambda: wd.shirt(kit), (1800, 500, 40)),
        "hoodie": (lambda: wd.hoodie(kit), (2000, 560, 40)),
        "workjacket": (lambda: wd.workjacket(kit), (2100, 560, 40)),
        "puffer": (lambda: wd.puffer(kit), (1900, 520, 40)),
        "jacket": (lambda: wd.jacket(kit), (1750, 540, 36)),
        "coat": (lambda: wd.coat(kit), (2000, 560, 40)),
        "shirtfront": (lambda: wd.front(kit, "shirtfront", (0.66, 1.75), True), (600, 165, 8)),
        "crewfront": (lambda: wd.front(kit, "crewfront", (0.66, 1.75), False), (300, 80, 6)),
        "dress": (lambda: wd.dress(kit), (1800, 500, 42)),
        "pants": (lambda: wd.pants(kit, "pants", close=0.10, end=0.57, bell=0.13, longer=0.78, stack=0.45), (1150, 320, 30)),
        "jeans": (lambda: wd.pants(kit, "jeans", room=0.80, close=0.145, end=0.60, bell=0.06, longer=0.72, stack=0.8, seed=17), (1250, 330, 30)),
        "shorts": (lambda: wd.pants(kit, "shorts", leg=0.86, longer=0, room=1.5), (860, 220, 22)),
        "skirt": (lambda: wd.skirt(kit), (900, 250, 20)),
        "sneakers": (lambda: pt.Shoes(kit), (700, 200, 20)),
        "shoes": (lambda: pt.Shoes(kit, "shoes", collar=0.80, laces=3, sole=0.55, slim=0.92, toe=0.16), (620, 180, 20)),
        "boots": (lambda: pt.Shoes(kit, "boots", collar=1.25, laces=5, sole=1.25), (740, 210, 20)),
        "cap": (lambda: pt.cap(kit, scalp()), (560, 150, 14)),
        "hardhat": (lambda: pt.hardhat(kit, scalp()), (760, 190, 18)),
        "firehelmet": (lambda: pt.firehelmet(kit, scalp()), (820, 200, 18)),
        "beanie": (lambda: pt.Beanie(kit, scalp()), (460, 130, 12)),
        "glasses": (lambda: pt.Glasses(kit, "glasses", lens=False), (500, 90, 0)),
        "sunglasses": (lambda: pt.Glasses(kit, "sunglasses", lens=True), (540, 110, 0)),
    }
    return {n: x for n, x in all_.items() if not only or n in only}


HATS = ("cap", "beanie", "hardhat", "firehelmet")

# Who wears what together: for the shade each part's neighbors put on it, in
# the first line it is in. (The head without hair: under it a scalp sees no
# sky, and bald heads were black in the shade.)
OUTFITS = [
    ("head", "tee"),
    ("head", "eyes", "arms", "tee", "jeans", "sneakers"),
    ("head", "hands", "sweater", "pants", "sneakers"),
    ("head", "arms", "shins", "swimtop", "shorts", "feet"),
    ("head", "hands", "shirt", "pants", "shoes"),
    ("head", "hands", "hoodie", "jeans", "sneakers"),
    ("head", "hands", "workjacket", "pants", "boots"),
    ("head", "hands", "puffer", "jeans", "sneakers"),
    ("head", "hands", "jacket", "shirtfront", "pants", "shoes"),
    ("head", "hands", "coat", "crewfront", "pants", "shoes"),
    ("head", "arms", "dress", "shins", "shoes"),
    ("head", "arms", "tee", "skirt", "shins", "shoes"),
    ("head", "hood", "hoodie"),
] + [("head", "tee", n) for n in (*hr.STYLES, *HATS, "glasses", "sunglasses") if n != "hood"]

# ── the corner bodies ────────────────────────────────────────────────────────

# Every corner is an offset from the first of its sex and age but the averages
# themselves: (sex, age, what). In this order in every file.
CORNERS = [(s, a, "average") for s in so.SEXES for a in so.AGES]
CORNERS += [(s, a, k) for s in so.SEXES for a in so.AGES for k in so.KINDS]
CORNERS += [(s, a, b) for s in so.SEXES for a in ("child", "young", "old") for b in ("minweight", "maxweight")]
CORNERS += [(s, a, b) for s in so.SEXES for a in ("young", "old") for b in ("minmuscle", "maxmuscle")]


def corner(src, c):
    sex, age, what = c
    v = src.average(sex, age)
    if what in so.KINDS:
        return v + src.kind(sex, age, what)
    if what.endswith("weight"):
        return v + src.build(sex, age, "average", what[:3])
    if what.endswith("muscle"):
        return v + src.build(sex, age, what[:3], "average")
    return v


# The sliders of a face: (name, its files; a pair is one slider with two ends,
# {} the left and the right side together).
def pair(folder, name, a="decr", b="incr"):
    return (name, [f"{folder}/{name}-{a}"], [f"{folder}/{name}-{b}"])


def both(folder, name, a="decr", b="incr"):
    return (name, [f"{folder}/{s}-{name}-{a}" for s in "lr"], [f"{folder}/{s}-{name}-{b}" for s in "lr"])


FACES = [
    pair("head", "head-scale-horiz"), pair("head", "head-scale-vert"), pair("head", "head-scale-depth"), pair("head", "head-back-scale-depth"), pair("head", "head-fat"), pair("head", "head-age"),
    ("head-oval-square", ["head/head-oval"], ["head/head-square"]), ("head-round-rectangular", ["head/head-round"], ["head/head-rectangular"]), ("head-triangular", ["head/head-invertedtriangular"], ["head/head-triangular"]),
    pair("forehead", "forehead-temple"), pair("forehead", "forehead-nubian"), pair("forehead", "forehead-trans", "backward", "forward"), pair("forehead", "forehead-scale-vert"),
    pair("eyebrows", "eyebrows-trans", "down", "up"), pair("eyebrows", "eyebrows-angle", "down", "up"),
    both("eyes", "eye-scale"), both("eyes", "eye-trans", "in", "out"), both("eyes", "eye-trans", "down", "up"), both("eyes", "eye-corner1", "down", "up"), both("eyes", "eye-corner2", "down", "up"),
    both("eyes", "eye-epicanthus", "in", "out"), both("eyes", "eye-eyefold-angle", "down", "up"), both("eyes", "eye-eyefold", "down", "up"), both("eyes", "eye-height2"), both("eyes", "eye-bag"), both("eyes", "eye-push1", "in", "out"),
    pair("nose", "nose-scale-horiz"), pair("nose", "nose-scale-vert"), pair("nose", "nose-scale-depth"), pair("nose", "nose-base", "down", "up"), pair("nose", "nose-curve", "concave", "convex"), pair("nose", "nose-greek"), pair("nose", "nose-hump"), pair("nose", "nose-point", "down", "up"),
    pair("nose", "nose-point-width"), pair("nose", "nose-nostrils-width"), pair("nose", "nose-nostrils-angle", "down", "up"), pair("nose", "nose-width1"), pair("nose", "nose-width2"), pair("nose", "nose-width3"), pair("nose", "nose-volume"), pair("nose", "nose-flaring"),
    pair("mouth", "mouth-scale-horiz"), pair("mouth", "mouth-scale-vert"), pair("mouth", "mouth-trans", "down", "up"), pair("mouth", "mouth-upperlip-height"), pair("mouth", "mouth-lowerlip-height"), pair("mouth", "mouth-upperlip-volume"), pair("mouth", "mouth-lowerlip-volume"), pair("mouth", "mouth-angles", "down", "up"), pair("mouth", "mouth-cupidsbow"), pair("mouth", "mouth-philtrum-volume"), pair("mouth", "mouth-laugh-lines", "in", "out"),
    pair("chin", "chin-width"), pair("chin", "chin-height"), pair("chin", "chin-prominent"), pair("chin", "chin-prognathism"), pair("chin", "chin-bones"), pair("chin", "chin-jaw-drop"), pair("chin", "chin-cleft"),
    both("cheek", "cheek-bones"), both("cheek", "cheek-volume"), both("cheek", "cheek-inner"),
    both("ears", "ear-scale"), both("ears", "ear-wing"), both("ears", "ear-lobe"), both("ears", "ear-rot", "backward", "forward"),
    pair("neck", "neck-scale-horiz"), pair("neck", "neck-double"),
    ("asym-brow", ["asym/asym-brown-1-l"], ["asym/asym-brown-1-r"]), ("asym-eye", ["asym/asym-eye-1-l"], ["asym/asym-eye-1-r"]), ("asym-nose", ["asym/asym-nose-1-l"], ["asym/asym-nose-1-r"]), ("asym-mouth", ["asym/asym-mouth-1-l"], ["asym/asym-mouth-1-r"]), ("asym-jaw", ["asym/asym-jaw-1-l"], ["asym/asym-jaw-1-r"]),
    # Lids at ease: one end only, for everyone a little.
    ("lids", [], ["expression/units/caucasian/eye-left-closure", "expression/units/caucasian/eye-right-closure"]),
    # And the mouth: closed, its corners not hanging.
    ("calm", [], ["expression/units/caucasian/mouth-compression"]),
    ("smile", [], ["expression/units/caucasian/mouth-corner-puller"]),
]
# What follows a face's sliders: all that sits on the head.
FACE_PARTS = ("head", "eyes", *HATS, "glasses", "sunglasses", *hr.STYLES)
# Far levels that are built, not thinned.
FAR = {"head": far.head, "cap": far.cap, "hardhat": far.helmet, "firehelmet": far.helmet, "hands": far.hands, **{n: lambda part, ref: part.far() for n in hr.STYLES}}

# ── levels ───────────────────────────────────────────────────────────────────


def corners_of(t, uv, band):
    """An id for each face corner: a vertex, its texture coordinates and the
    cloth it is of. (ids of (vertex, uv, band), corner ids of the faces)."""
    key = np.concatenate([t.reshape(-1, 1), np.round(uv.reshape(-1, 2) * 4096).astype(int), np.repeat(band, 3)[:, None]], 1)
    # The unwrapped angle runs on past the seam: one corner is enough.
    u, first, inv = np.unique(key, axis=0, return_index=True, return_inverse=True)
    return dict(p=u[:, 0], uv=uv.reshape(-1, 2)[first], band=u[:, 3]), inv.reshape(t.shape)


def levels(kit, part, goals, looks):
    """The part thinned to each level: faces of corner ids, level by level."""
    if goals is None:
        # Made at both levels (its far one is built below).
        two = part.levels
        who, cor = corners_of(*(np.concatenate(x) for x in zip(*two)))
        n = len(two[0][0])
        return who, [cor[:n], cor[n:], np.zeros((0, 3), int)]
    # Faces a part has made for the near level itself, for those of some bands.
    own = getattr(part, "near_faces", ((), np.zeros((0, 3), int), np.zeros((0, 3, 2)), np.zeros(0, int)))
    who, cor = corners_of(*(np.concatenate(x) for x in zip((part.tris, part.uv, part.band), own[1:])))
    cor, given = cor[: len(part.tris)], cor[len(part.tris) :]
    shapes = []
    for s in looks:
        p, _ = part.shape(s)
        shapes.append(p)
    # Bent, on two of them.
    for i in (0, 1):
        for turns in rg.test_poses(looks[i].heads):
            shapes.append(rg.bend(shapes[i], part.w, looks[i].heads, turns))
    shapes = np.array(shapes)
    w, attr = getattr(part, "care", np.ones(shapes.shape[1])).copy(), part.w
    if part.name == "head":
        v = part.mix(kit.ref.v)
        attr = np.concatenate([part.w, pt.lips(kit, v)[:, None] * 0.8, tones(part)[:, None] * 0.3], 1)
        for c, r, k in ((kit.mouth, 0.34, 8.0), (kit.ref.v[np.unique(kit.src.quads["helper-l-eye"])].mean(0) + [0, 0.02, 0.12], 0.30, 70.0), (kit.ref.v[np.unique(kit.src.quads["helper-r-eye"])].mean(0) + [0, 0.02, 0.12], 0.30, 70.0), (kit.mouth + [0, 0.24, 0.05], 0.26, 3.0)):
            w = np.maximum(w, k * np.exp(-((np.linalg.norm(v - c, axis=1) / r) ** 4)))
        # The scalp is under hair, or bald and round; the neck is plain.
        w[v[:, 1] > kit.mouth[1] + 1.25] = 0.5
        w[v[:, 1] < kit.mouth[1] - 0.75] = 0.5
        w[kit.ear[np.maximum(part.mix.idx[:, 0], 0)]] = 1.6
    mirror = mo.partners(shapes[0])
    _, closest = mo.decimate(shapes, part.tris, [min(goals[0], len(part.tris))], weight=w, corner=cor, attr=attr, attr_k=0.02, mirror=mirror)[0]
    # The near level: the closest without what only shows from close by.
    c = closest[who["band"][closest].max(1) < ct.INSIDE]
    c = c[~np.isin(who["band"][c].max(1), own[0])]
    eye = [part.mix(kit.ref.v)] if part.name == "head" else []

    def shut(c):
        t = who["p"][c]
        if not eye:
            return c
        at = {(int(a), int(b)): (int(x), int(y)) for f, g in zip(t, c) for a, b, x, y in zip(f, np.roll(f, -1), g, np.roll(g, -1))}
        for loop in mo.loops(t):
            p = eye[0][loop]
            by_eye = p[:, 1].mean() > kit.mouth[1] + 0.45 and np.abs(p[:, 0].mean()) < 0.6
            if np.ptp(p, 0).max() < 1.0 and not by_eye:
                ids = np.array([at[(loop[i], loop[(i + 1) % len(loop)])][0] for i in range(len(loop))])
                c = np.concatenate([c, ids[mo.zip_shut(np.array(loop), eye[0])]])
        return c

    def thin(c, goal, seams, **k):
        if len(c) <= goal:
            return c
        ids, t = mo.compact(who["p"][c])
        # (Nobody sees a neckline from where a figure has forty faces.)
        _, d = mo.decimate(shapes[:, ids], t, [goal], weight=w[ids] if seams else None, corner=c if seams else None, attr=attr[ids], attr_k=0.05, mirror=mo.partners(shapes[0][ids]), **k)[0]
        if seams:
            return d
        some = {}
        for a, b in zip(t.ravel(), c.ravel()):
            some.setdefault(int(a), int(b))
        return np.vectorize(some.get)(d)

    near = np.concatenate([thin(shut(c), goals[1] - len(given), True), given])
    # From far away there is no texture: seams may close.
    far = thin(near, goals[2], False, loose=-0.2) if goals[2] else np.zeros((0, 3), int)
    return who, [closest, near, far]


def near_first(who, lv):
    """Vertices renumbered: the far level's first, then the near one's, then
    the closest one's; positions the same way."""
    order, seen = [], set()
    for l in reversed(lv):
        for c in l.ravel().tolist():
            if c not in seen:
                seen.add(c)
                order.append(c)
    new = {c: i for i, c in enumerate(order)}
    lv = [np.vectorize(new.get)(l) if len(l) else l for l in lv]
    order = np.array(order)
    p = who["p"][order]
    ps, pn = [], {}
    for x in p.tolist():
        if x not in pn:
            pn[x] = len(ps)
            ps.append(x)
    return lv, np.array(ps), np.array([pn[x] for x in p.tolist()]), who["uv"][order], who["band"][order]


# ── files ────────────────────────────────────────────────────────────────────


def pack(rows, tolerance):
    """`rows` (corners, 3P) as a mean and directions: (mean, directions,
    amounts), as few as keep every coordinate within the tolerance."""
    mean = rows.mean(0)
    u, s, vt = np.linalg.svd(rows - mean, full_matrices=False)
    for k in range(1, len(s) + 1):
        if np.abs((u[:, :k] * s[:k]) @ vt[:k] - (rows - mean)).max() < tolerance or k == len(s):
            break
    top = np.abs(vt[:k]).max(1)
    return mean, vt[:k] / top[:, None], (u[:, :k] * s[:k] * top)


def four(w):
    """The four strongest bones of each vertex, as bytes that add up to 255."""
    idx = np.argsort(-w, 1, kind="stable")[:, :4]
    x = np.take_along_axis(w, idx, 1)
    x = x / x.sum(1, keepdims=True)
    b = np.floor(x * 255 + 0.5).astype(int)
    b[:, 0] += 255 - b.sum(1)
    idx = np.where(b > 0, idx, 0)
    return idx.astype("u1"), b.astype("u1")


def write_part(path, lv, vp, uv, band, rows, of, ends, tolerance):
    """`rows`: every position on every corner body; `of`: weights, normals,
    sky and tone of each position."""
    P, V = rows.shape[1] // 3, len(vp)
    mean, dirs, amount = pack(rows, tolerance)
    b = bytearray(b"NDP1")
    count = lambda l: (int(vp[l].max()) + 1 if len(l) else 0, int(l.max()) + 1 if len(l) else 0, len(l))
    b += struct.pack("<IIII", P, V, len(dirs), len(amount))
    for l in reversed(lv):  # far, near, closest
        b += struct.pack("<III", *count(l))
    scale = np.abs(mean).max() / 32767
    b += struct.pack("<f", scale * METER) + np.round(mean / scale).astype("<i2").tobytes()
    for d, a in zip(dirs, amount.T):
        # A direction worth less than its bytes' steps goes in single bytes.
        fine = np.abs(a).max() / 127 > tolerance * 0.12
        b += struct.pack("<B", 2 if fine else 1) + (np.round(d * 32767).astype("<i2") if fine else np.round(d * 127).astype("i1")).tobytes()
    b += (amount * METER).astype("<f4").tobytes()
    i4, w4 = four(of["weights"])
    b += i4.tobytes() + w4.tobytes()
    lo, hi = uv.min(0), uv.max(0)
    b += struct.pack("<4f", *lo, *((hi - lo) / 65535))
    b += vp.astype("<u2").tobytes() + np.round((uv - lo) / np.maximum(hi - lo, 1e-9) * 65535).astype("<u2").tobytes() + band.astype("u1").tobytes()
    base = rows[0].reshape(-1, 3)
    for l in reversed(lv):
        b += l.astype("<u2").tobytes()
        n = count(l)[0]
        stands = stands_for(base, lv[0], vp, band, n)
        for x, more in ((of["sky"], 3), (of["tone"], 0)):
            b += np.round(np.clip(spread(x, stands, n, more), 0, 1) * 255).astype("u1").tobytes()
        # What the thinned faces' own normals lack. (Not where they are far
        # apart, on the edge of a hem: a collar that is lit as its lining is
        # black.)
        if n:
            out, lining, there = fl.own_sides(base[:n], vp, l, band)
            low, own = np.where(there[:, None], out, lining), ct.unit(of["normals"][:n])
            near = 0.70
            if stands is not None and len(l) > 60:
                # Lit as what each stands for is on the whole: the one vertex
                # left of a nostril or a lip made a grimace of a face.
                to, w = stands
                mean = np.stack([np.bincount(to, w * x, n) for x in ct.unit(of["normals"]).T], 1)
                sure = np.linalg.norm(mean, axis=1) > 0.35 * np.bincount(to, w, n)
                own, near = np.where(sure[:, None], ct.unit(mean), own), 0.35
            lift = np.where((((own * low).sum(1) > near) | of["sure"][:n])[:, None], own - low, 0)
            b += np.round(np.clip(lift, -1.98, 1.98) * 64).astype("i1").tobytes()
    # The sliders of a face, for what sits on the head: two ends each, the
    # offsets of the positions they move.
    b += struct.pack("<I", len(ends) // 2)
    for d in ends:
        i = np.nonzero(np.abs(d).max(1) > 0.004)[0] if d is not None else np.zeros(0, int)
        scale = max(np.abs(d[i]).max() if len(i) else 0.0, 1e-9) / 127
        b += struct.pack("<If", len(i), scale * METER) + i.astype("<u2").tobytes()
        if len(i):
            b += np.round(d[i] / scale).astype("i1").tobytes()
    with open(path, "wb") as f:
        f.write(b)
    return len(b), len(dirs)


def stands_for(p, closest, vp, band, n):
    """Which of a thinned level's first `n` positions stands for each of the
    closest one's, and by how much it counts; None for a level that has all."""
    if n in (0, len(p)):
        return None
    t = vp[closest[band[closest].max(1) < ct.INSIDE]]
    area = np.linalg.norm(mo.face_normals(p, t), axis=1)
    w = sum(np.bincount(t[:, i], area, len(p)) for i in range(3))
    to = np.array([np.argmin(((p[:n] - q) ** 2).sum(1)) for q in p])
    return to, np.maximum(w, 1e-9 * (np.arange(len(p)) < n))


def spread(x, stands, n, more):
    """Values for a level's first `n` positions: all there are, or for a
    thinned level what the closest one has around each (a nostril's shade must
    not become the whole nose's), as `raster.bright` counts."""
    if stands is None:
        return x[:n]
    to, w = stands
    # (One nobody is next to keeps its own.)
    return np.where(np.bincount(to, w, n) > 0, raster.bright(x, w, to, n, more), x[:n])


CREDITS = """# The people of HEIFUNG://CITY

The bodies, faces, hands and the close suit that clothes are cut from come
from the MakeHuman project's public-domain (CC0 1.0) data:

- {version}
- https://creativecommons.org/publicdomain/zero/1.0/

Only that data was used (the base mesh, its shape targets, the default rig and
its weights), nothing of the MakeHuman program. `tools/people/people.py` makes
the files here from it; `tools/people/sources.lock.json` lists every source
file with its hash. The clothes' cuts, hair, eyes, shoes and the movement are
this game's own, and so are the pictures (`*.dds`: a face's brows, beard, blood,
lines and marks, folds of cloth, strands of hair, pores): `tools/people/pictures.py`
draws them, no photo of anyone went into them. No file here holds an unclothed
body: skin is only kept where clothes leave it open.
"""


def at_mouth_corners(kit, part):
    """A head's normals, those at the corners of the mouth evened out, and which
    those are. (The lips tuck in there over a crease finer than the mesh: its
    faces went every way, a light one beside a black one, and most mouths had
    small fangs.)"""
    p, n = part.shape(kit.ref)
    rim = kit.ref.v[kit.lips.ring]
    ends = rim[[np.argmax(rim[:, 0]), np.argmin(rim[:, 0])]]
    skin = part.tris[part.band < ct.INSIDE]
    area = np.linalg.norm(mo.face_normals(p, skin), axis=1)
    much = sum(np.bincount(skin[:, i], area, len(p)) for i in range(3))
    k = np.zeros(len(p))
    out = n.copy()
    for e in ends:
        d = np.linalg.norm(p - e, axis=1)
        # The skin around it, not what turns in between the lips.
        around = (d > 0.05) & (d < 0.32) & (much > 0) & (n[:, 2] > 0.15)
        for i in np.nonzero(d < 0.17)[0]:
            w = much[around] * np.exp(-((np.linalg.norm(p[around] - p[i], axis=1) / 0.09) ** 2))
            k[i] = ct.smoothstep(0.17, 0.08, d[i])
            out[i] = n[i] * (1 - k[i]) + ct.unit((w[:, None] * n[around]).sum(0)[None])[0] * k[i]
    return ct.unit(out), k > 0


def tones(part):
    """What a part's vertices say of themselves: a head how much of it is
    scalp, cloth how near its border is, hair how much of it is there."""
    return getattr(part, "tone", np.zeros(len(part.w)))


def build(only):
    """All the files, the parts in some processes side by side; or the named
    ones, here."""
    t0 = time.time()
    say = lambda *a: print(f"[{time.time() - t0:5.0f}s]", *a, flush=True)
    src = so.Source(SRC)
    kit = ct.Kit(src, rg.Rig(src))
    os.makedirs(OUT, exist_ok=True)
    if not only:
        return build_all(kit, say)
    if "pictures" in only:
        say("pictures", pictures.build(OUT, kit) // 1024, "KB")
        only = [n for n in only if n != "pictures"]
        if not only:
            return
    wanted = make(kit, only)
    need = set(wanted) | {n for o in OUTFITS if set(o) & set(wanted) for n in o}
    made = {n: f() for n, (f, _) in make(kit, need).items()}
    say("cut", {n: len(p.tris) for n, p in made.items()})
    # Shade: on the average grown-up in each outfit; a part takes its first.
    sky = {}
    dirs = raster.directions(110)
    for o in OUTFITS:
        raised = "hood" in o and "hoodie" in wanted
        if not (set(o) & set(wanted)) - set(sky) and not raised:
            continue
        ps, ns, ts, solid, at, where = [], [], [], [], 0, {}
        for n in o:
            p, nr = made[n].shape(kit.ref)
            where[n] = slice(at, at + len(p))
            ps.append(p)
            ns.append(nr)
            ts.append(made[n].tris + at)
            # (A hood that is up does not lie on the back as well.)
            down = n == "hoodie" and "hood" in o
            solid.append(((made[n].band != hr.LOCK) | (n not in hr.STYLES)) & ((made[n].band % ct.INSIDE != tr.HOOD_DOWN) | (not down)))
            at += len(p)
        a = raster.open_sky(np.concatenate(ps), np.concatenate(ns), np.concatenate(ts), np.concatenate(solid), dirs, 40)
        for n in o:
            mine = mo.Smooth(made[n].tris, len(made[n].w)).run(a[where[n]], 2, 0.5)
            if n not in sky:
                sky[n] = mine
            elif n == "hoodie" and raised:
                # The same back is seen under a hood that is up: what lay under
                # the lowered one is as open as it is then, or its shade stayed
                # there, a black blot. (That one keeps its own.)
                own = np.unique(made[n].tris[made[n].band % ct.INSIDE == tr.HOOD_DOWN])
                sky[n] = np.where(np.isin(np.arange(len(mine)), own), sky[n], np.maximum(sky[n], mine))
        say("shade", o[-3:])
    looks = [ct.Shape(kit, v) for v in (src.average("female", "young"), src.average("male", "young"), src.average("male", "child"), src.average("female", "old") + src.build("female", "old", "average", "max"), src.average("male", "young") + src.build("male", "young", "max", "average"), src.average("female", "young") + src.build("female", "young", "average", "max"))]
    bodies = [ct.Shape(kit, corner(src, c)) for c in CORNERS]
    say("corner bodies", len(bodies))
    slid = []
    if set(wanted) & set(FACE_PARTS):
        for _, lo, hi in FACES:
            for end in (lo, hi):
                slid.append(ct.Shape(kit, kit.ref.v + sum(src.target(x) for x in end)) if end else None)
                if end:
                    slid[-1].k = 1.0
    for n, (_, goals) in wanted.items():
        part = made[n]
        who, lv = levels(kit, part, goals, looks)
        lv, ps, vp, uv, band = near_first(who, lv)
        take = lambda x: x[ps]
        if n in FAR:
            # Its far level is built: corners of its own, before all others.
            m, t = FAR[n](part, kit.ref)
            own = len(m)
            lv = [lv[0] + own, lv[1] + own, t]
            vp, uv, band = np.concatenate([np.arange(own), vp + own]), np.concatenate([np.full((own, 2), 0.5), uv]), np.concatenate([np.zeros(own, int), band])
            take = lambda x: np.concatenate([m @ x, x[ps]])
        rows = np.array([take(part.shape(s)[0]).ravel() for s in [kit.ref] + bodies])
        ends = [None if s is None else take(part.shape(s)[0]) - rows[0].reshape(-1, 3) for s in slid] if n in FACE_PARTS else []
        normals, sure = at_mouth_corners(kit, part) if n == "head" else (part.shape(kit.ref)[1], np.zeros(len(part.w), bool))
        # `sure`: normals that hold however far the faces' own are from them.
        of = dict(weights=take(part.w), normals=take(normals), sky=take(sky[n]), tone=take(tones(part)), sure=take(1.0 * (sure | (goals is None))) > 0.5)
        size, dirs_ = write_part(os.path.join(OUT, n + ".ndp"), lv, vp, uv, band, rows, of, ends, 0.02 if n in ("head", "eyes") else 0.035)
        say(f"{n}: {[len(l) for l in lv]} faces, {rows.shape[1] // 3} positions, {len(vp)} vertices, {dirs_} directions, {size // 1024} KB")


HANDS = 4  # processes at once


def build_all(kit, say):
    src = kit.src
    names = list(make(kit))
    # The slow ones apart from each other.
    lots = [names[i::HANDS] for i in range(HANDS)]
    lots[-1].append("pictures")
    jobs = [subprocess.Popen([sys.executable, "-I", os.path.abspath(__file__), "build", *lot]) for lot in lots]
    write_body(kit, [ct.Shape(kit, corner(src, c)) for c in CORNERS])
    # (Everything the parts read, for the lock file.)
    for _, lo, hi in FACES:
        for x in (*lo, *hi):
            src.target(x)
    for sex, age, a, b in (("female", "old", "average", "max"), ("male", "young", "max", "average"), ("female", "young", "average", "max")):
        src.build(sex, age, a, b)
    with open(os.path.join(OUT, "CREDITS.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write(CREDITS.format(version=VERSION))
    with open(LOCK, "w", encoding="utf-8", newline="\n") as f:
        json.dump({"version": VERSION, "files": dict(sorted(src.used.items()))}, f, indent=1)
        f.write("\n")
    if any([j.wait() for j in jobs]):
        sys.exit("a part was not made")
    known = {n + ".ndp" for n in names}
    for f in sorted(os.listdir(OUT)):
        if f.endswith(".ndp") and f not in known:
            say("not made any more:", f)
    say("total", sum(os.path.getsize(os.path.join(OUT, f)) for f in os.listdir(OUT)) // 1024, "KB")


def write_body(kit, bodies):
    """Joints and points on every corner body, and the names of the sliders."""
    b = bytearray(b"NDB1")
    all_ = [kit.ref] + bodies
    b += struct.pack("<IIII", len(all_), len(rg.BONES), len(rg.POINTS), len(FACES))
    for s in all_:
        b += (s.heads * METER).astype("<f4").tobytes()
        b += (kit.rig.points(s.v, s.sole) * METER).astype("<f4").tobytes()
    for name, _, _ in FACES:
        b += struct.pack("<B", len(name)) + name.encode()
    with open(os.path.join(OUT, "body.ndb"), "wb") as f:
        f.write(b)


# ── checks and pictures, from the game's files alone ─────────────────────────


def load():
    names = sorted(f[:-4] for f in os.listdir(OUT) if f.endswith(".ndp"))
    return {n: fl.Part(OUT, n) for n in names}, fl.Body(OUT)


# Simple colors for the pictures here (the game has its own).
COLORS = {
    "hair": [0.030, 0.020, 0.015], "skin": [0.50, 0.31, 0.22], "cloth": [0.30, 0.33, 0.36], "pants": [0.06, 0.08, 0.13], "jeans": [0.05, 0.09, 0.17], "shorts": [0.25, 0.20, 0.13], "skirt": [0.12, 0.06, 0.08],
    "sneakers": [0.55, 0.55, 0.53], "shoes": [0.04, 0.025, 0.018], "boots": [0.09, 0.055, 0.03], "jacket": [0.07, 0.08, 0.11], "coat": [0.16, 0.12, 0.08], "shirtfront": [0.6, 0.6, 0.62], "glasses": [0.02, 0.02, 0.02], "sunglasses": [0.02, 0.02, 0.02],
}


# A face at rest.
REST = {"lids": 0.22, "calm": 0.2, "smile": 0.2}


def paint(part, n, tone):
    c = np.zeros((n, 3))
    band, uv = part.band[:n], part.uv[:n]
    if part.name in SKIN:
        scalp = tone[part.p[:n]][:, None] * (part.name == "head")
        c[:] = np.array(COLORS["skin"]) * (1 - 0.8 * scalp) + np.array(COLORS["hair"]) * 0.8 * scalp
        c[band >= ct.INSIDE] *= 0.5
    elif part.name == "eyes":
        v = uv[:, 1]
        c[:] = np.where((v < 0.2)[:, None], [0.01, 0.01, 0.01], np.where((v < 0.47)[:, None], [0.10, 0.06, 0.03], [0.60, 0.56, 0.53]))
    elif part.name in hr.STYLES and part.name != "hood":
        c[:] = COLORS["hair"]
    else:
        c[:] = COLORS.get(part.name, COLORS["cloth"])
        c[(band > 0) & (band < ct.INSIDE)] *= 0.8
        if part.name == "jacket":
            c[band == 7] = [0.25, 0.02, 0.03]
    return c


def sheet(out):
    import preview

    parts, body = load()

    def pose(kind):
        def f(p, n, bones, weights, heads):
            turns = rg.test_poses(heads / METER)[kind]
            w = np.zeros((len(p), len(rg.BONES)))
            np.add.at(w, (np.arange(len(p))[:, None], bones), weights)
            q = rg.bend(p / METER, w, heads / METER, turns) * METER
            r = rg.bend(n, w, heads * 0, turns)
            return q, r / np.maximum(np.linalg.norm(r, axis=1, keepdims=True), 1e-9)

        return f

    A = ("head", "eyes", "hair_long", "arms", "shins", "dress", "shoes")
    B = ("head", "eyes", "hair_short", "beard", "hands", "jacket", "shirtfront", "pants", "shoes")
    C = ("head", "eyes", "hair_curls", "arms", "shins", "tee", "shorts", "sneakers")
    D = ("head", "eyes", "hair_knot", "glasses", "hands", "coat", "crewfront", "pants", "shoes")
    E = ("head", "eyes", "hair_flat", "cap", "hands", "workjacket", "pants", "boots")
    F = ("head", "eyes", "hair_tail", "hands", "hoodie", "jeans", "sneakers")
    G = ("head", "eyes", "hair_buzz", "hands", "puffer", "jeans", "sneakers")
    rng = np.random.default_rng(3)
    rows = []
    who = [("female", 27, A, 0.0, 0.1), ("male", 34, B, 0.1, 0.4), ("female", 68, D, 0.4, -0.2), ("male", 9, C, 0.0, 0.0), ("male", 52, E, 0.7, 0.2), ("female", 31, F, -0.2, 0.0), ("male", 24, G, 0.1, 0.0)]
    people = []
    for sex, age, wear, weight, muscle in who:
        kinds = rng.dirichlet([0.6] * 3)
        face = [REST.get(n, 0.0) + float(np.clip(rng.normal(0, 0.17), -0.45, 0.45)) * (n not in REST) for n in body.faces]
        people.append((fl.mixing(CORNERS, sex, age, weight, muscle, kinds), wear, face))
    for level in (2, 1, 0):
        ims = []
        for mix, wear, face in people:
            m = fl.dressed(parts, body, wear, mix, level, face, pose(0), paint)
            feet = min(x["v"][:, 1].min() for x in m)
            ims.append(preview.picture(m, 260, 560, (0, feet + 0.9, 0), 285, 0.5))
        rows.append(preview.row(ims))
    ims = []
    for mix, wear, face in people:
        m = fl.dressed(parts, body, wear, mix, 2, face, None, paint)
        c = (mix @ body.heads.reshape(len(mix), -1)).reshape(-1, 3)[rg.INDEX["head"]]
        ims.append(preview.picture(m, 260, 300, c + [0, 0.045, 0], 1000, 0.35))
    rows.append(preview.row(ims))
    ims = []
    for level, zoom in ((2, 1000), (1, 1000), (2, 300), (1, 300), (0, 300)):
        mix, wear, face = people[0]
        m = fl.dressed(parts, body, wear, mix, level, face, None, paint)
        c = (mix @ body.heads.reshape(len(mix), -1)).reshape(-1, 3)
        at = c[rg.INDEX["head"]] + [0, 0.045, 0] if zoom == 1000 else c[rg.INDEX["pelvis"]]
        ims.append(preview.picture(m, 364, 560, at, zoom, 0.35, wire=True))
    rows.append(preview.row(ims))
    from PIL import Image

    s = Image.new("RGB", (max(r.width for r in rows), sum(r.height for r in rows)))
    y = 0
    for r in rows:
        s.paste(r, (0, y))
        y += r.height
    s.save(out)


def lining_seen(part, body, level):
    """What is turned in at a border, or closes an opening, must not come out
    through the cloth before it: how much of it is seen from its back, walking
    around some bodies of all ages, as they stand and in the middle of a step
    (the most of both, in square centimeters)."""
    t = part.faces[level]
    inside = (part.band[t] >= ct.INSIDE).all(1)
    t = part.p[t]
    if not inside.any():
        return 0.0, 0.0
    most, per_m = [0.0, 0.0], 300
    weights = np.zeros((len(part.bones), len(rg.BONES)))
    np.add.at(weights, (np.arange(len(weights))[:, None], part.bones.astype(int)), part.weights)
    for sex in ("female", "male"):
        for age, weight, walks in ((4, 0.0, 0), (9, 0.4, 0), (17, -0.4, 0), (31, 0.0, 0), (45, 0.7, 0), (82, 0.0, 0), (9, 0.0, 1), (31, 0.0, 1), (45, 0.7, 1)):
            mix = fl.mixing(CORNERS, sex, age, weight)
            p = part.shape(mix)
            if walks:
                heads = np.tensordot(mix, body.heads, 1)
                p = rg.bend(p, weights, heads, rg.stride(heads))
            lo, size = p.min(0), np.ptp(p, axis=0)
            w, h = int(max(size[0], size[2]) * 1.5 * per_m) + 4, int(size[1] * per_m) + 4
            for yaw in np.arange(10) / 10 * 2 * np.pi:
                c, s = np.cos(yaw), np.sin(yaw)
                q = p - (lo + size / 2)
                x, z = q[:, 0] * c + q[:, 2] * s, -q[:, 0] * s + q[:, 2] * c
                xy = np.stack([w / 2 + x * per_m, h / 2 - q[:, 1] * per_m], 1)[t]
                a, b, d = xy[:, 0], xy[:, 1], xy[:, 2]
                away = (b[:, 0] - a[:, 0]) * (d[:, 1] - a[:, 1]) - (d[:, 0] - a[:, 0]) * (b[:, 1] - a[:, 1]) >= 0
                seen = raster.nearest(xy, z[t], w, h)[0]
                seen = seen[seen >= 0]
                most[walks] = max(most[walks], (inside & away)[seen].sum() / per_m**2 * 1e4)
    return most


def check():
    """The files against what they promise; the source's hashes if it is here."""
    import hashlib

    parts, body = load()
    bad = []
    size = sum(os.path.getsize(os.path.join(OUT, f)) for f in os.listdir(OUT))
    if size > 10_000_000:
        bad.append(f"{size} bytes of files, over 10 MB")
    for n, p in parts.items():
        for level, name in enumerate(fl.LEVELS):
            t = p.faces[level]
            if len(t) and t.max() >= p.counts[level][1]:
                bad.append(f"{n}: a {name} face beyond its vertices")
        for level in (0, 2):
            t = p.faces[level]
            t = t[p.band[t].max(1) != hr.LOCK] if n in hr.STYLES else t
            holes = len(mo.loops(p.p[t])) - OPEN.get(n, 99) if len(t) else 0
            if holes > 0:
                bad.append(f"{n}: {holes} holes at the {fl.LEVELS[level]} level")
        for level in (1, 2):
            out = inside_out(p, body, level)
            if out:
                bad.append(f"{n}: {out} pieces are inside out at the {fl.LEVELS[level]} level")
        if len(p.sliders) not in (0, len(body.faces)):
            bad.append(f"{n}: {len(p.sliders)} sliders of {len(body.faces)}")
        if n in SKIN and not open_skin(p, body):
            bad.append(f"{n}: skin where clothes should be")
        for level in (1, 2):
            # (A little is the rim itself, seen edge on; more of it in a step.
            # Under a lifted heel one looks into a shoe, but for the foot.)
            stands, walks = lining_seen(p, body, level) if n not in SKIN and n not in UNDER else (0.0, 0.0)
            if stands > 1.2 or walks > 12 and n not in ("sneakers", "shoes", "boots"):
                bad.append(f"{n}: its lining comes through at the {fl.LEVELS[level]} level: {stands:.1f} cm2 standing, {walks:.1f} walking")
    unknown = [n for n in parts if n not in SKIN and n not in NOT_SKIN]
    if unknown:
        bad.append(f"say whether these are skin: {unknown}")
    with open(LOCK, encoding="utf-8") as f:
        lock = json.load(f)
    if os.path.isdir(SRC):
        for rel, want in lock["files"].items():
            with open(os.path.join(SRC, "makehuman", "data", rel), "rb") as f:
                if hashlib.sha256(f.read()).hexdigest() != want:
                    bad.append(f"the source's {rel} is not the one the files were made from")
    print("\n".join(bad) or f"fine: {len(parts)} parts, {size // 1024} KB, {len(lock['files'])} source files")
    return not bad


# Where a part is open, another one begins: a neck, cuffs, hems. More would be
# a hole to look through someone by.
# (Hair is loose locks, collars and lapels are laid on; they are not listed.)
OPEN = {"head": 1, "hands": 2, "arms": 2, "shins": 4, "feet": 2, "tee": 4, "swimtop": 4, "sweater": 4, "dress": 4, "skirt": 2, "pants": 3, "jeans": 3, "shorts": 3, "beanie": 1}
# Worn under something that is open only in front.
UNDER = ("shirtfront", "crewfront")
# Every part is one or the other; skin has a rule for where it may be.
SKIN = ("head", "hands", "arms", "shins", "feet")
NOT_SKIN = ("eyes", "tee", "swimtop", "sweater", "shirt", "hoodie", "workjacket", "puffer", "jacket", "coat", "shirtfront", "crewfront", "dress", "pants", "jeans", "shorts", "skirt", "sneakers", "shoes", "boots", *HATS, "glasses", "sunglasses", *hr.STYLES)


def inside_out(part, body, level):
    """How many of a part's pieces that are closed, or nearly, face inward:
    they would be lit and shaded as an inside is."""
    t = part.p[part.faces[level]]
    if not len(t):
        return 0
    p = part.shape(np.eye(len(body.heads))[0])
    piece = mo.pieces(t)
    n = 0
    for k in np.unique(piece):
        f = t[piece == k]
        e = np.sort(np.concatenate([f[:, [0, 1]], f[:, [1, 2]], f[:, [2, 0]]]), 1)
        _, uses = np.unique(e, axis=0, return_counts=True)
        q = p[f] - p[np.unique(f)].mean(0)
        volume = (np.cross(q[:, 0], q[:, 1]) * q[:, 2]).sum()
        n += int((uses == 1).mean() < 0.1 and volume < 0)
    return n


def open_skin(part, body):
    """Whether a skin part keeps to what clothes leave open: nothing of the
    trunk below the collar bones, no thigh above a hand's width over the knee,
    no arm above a short sleeve's cover. On every corner body."""
    for c in range(len(body.heads)):
        mix = np.zeros(len(body.heads))
        mix[c] = 1
        p, h = part.shape(mix), body.heads[c]
        j = lambda n: h[rg.INDEX[n]]
        size = j("head")[1] - j("pelvis")[1]
        if part.name == "head":
            ok = p[:, 1] > j("clavicle.L")[1] - 0.13 * size
        elif part.name in ("arms", "hands"):
            ok = np.zeros(len(p), bool)
            for s in "LR":
                ok |= ct.along(p, [j(f"{b}.{s}") for b in ct.LIMBS["arm"]])[0] > 0.2
            ok &= np.abs(p[:, 0]) > abs(j("upperarm.L")[0])
        else:
            ok = np.zeros(len(p), bool)
            for s in "LR":
                ok |= ct.along(p, [j(f"{b}.{s}") for b in ct.LIMBS["leg"]])[0] > 0.5
        if not ok.all():
            return False
    return True


if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else ""
    if what == "build":
        build(sys.argv[2:])
    elif what == "check":
        sys.exit(0 if check() else 1)
    elif what == "sheet":
        sheet(sys.argv[2])
    else:
        print(__doc__)
