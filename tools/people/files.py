"""[r45-people] Reads the game's people files back, the way the game does
(crates/nd_people/src/lib.rs has the layout), and puts people together from
them for `people.py check` and `people.py sheet`."""

import os
import struct

import numpy as np

LEVELS = ("far", "near", "closest")


class Reader:
    def __init__(self, path):
        with open(path, "rb") as f:
            self.b = f.read()
        self.at = 0

    def take(self, fmt):
        v = struct.unpack_from("<" + fmt, self.b, self.at)
        self.at += struct.calcsize("<" + fmt)
        return v if len(v) > 1 else v[0]

    def array(self, dtype, *shape):
        n = int(np.prod(shape))
        a = np.frombuffer(self.b, dtype, n, self.at).reshape(shape)
        self.at += a.nbytes
        return a

    def text(self):
        n = self.take("B")
        self.at += n
        return self.b[self.at - n : self.at].decode()


class Part:
    def __init__(self, folder, name):
        r = Reader(os.path.join(folder, name + ".ndp"))
        assert r.b[:4] == b"NDP1", name
        r.at = 4
        self.name, self.size = name, len(r.b)
        P, V, K, C = r.take("IIII")
        self.counts = [r.take("III") for _ in LEVELS]  # positions, vertices, faces
        self.mean = r.take("f") * r.array("<i2", P, 3).astype(float)
        dirs = []
        for _ in range(K):
            two = r.take("B") == 2
            dirs.append(r.array("<i2" if two else "i1", P, 3) / (32767.0 if two else 127.0))
        self.dirs = np.array(dirs)
        self.amounts = r.array("<f4", C, K).astype(float)
        self.bones, self.weights = r.array("u1", P, 4), r.array("u1", P, 4) / 255.0
        u0, v0, su, sv = r.take("4f")
        self.p = r.array("<u2", V).astype(int)
        self.uv = r.array("<u2", V, 2) * [su, sv] + [u0, v0]
        self.band = r.array("u1", V)
        self.faces, self.sky, self.tone, self.lift = [], [], [], []
        for ps, _, n in self.counts:
            self.faces.append(r.array("<u2", n, 3).astype(int))
            self.sky.append(r.array("u1", ps) / 255.0)
            self.tone.append(r.array("u1", ps) / 255.0)
            self.lift.append(r.array("i1", ps, 3) / 64.0)
        # A face's sliders, both ends: (positions, offsets).
        self.sliders = []
        for _ in range(r.take("I")):
            ends = []
            for _ in range(2):
                k, s = r.take("If")
                ends.append((r.array("<u2", k).astype(int), r.array("i1", k, 3) * s))
            self.sliders.append(ends)
        assert r.at == len(r.b), (name, r.at, len(r.b))

    def shape(self, mix, face=()):
        """Positions on a mix of the corner bodies (a weight for each) with
        the sliders of a face (-1 to 1, in the files' order)."""
        a = mix @ self.amounts
        p = self.mean + np.tensordot(a, self.dirs, 1)
        for ends, v in zip(self.sliders, face):
            i, d = ends[1 if v > 0 else 0]
            p[i] += d * abs(v)
        return p


class Body:
    def __init__(self, folder):
        r = Reader(os.path.join(folder, "body.ndb"))
        assert r.b[:4] == b"NDB1"
        r.at = 4
        C, B, N, F = r.take("IIII")
        self.heads, self.points = [], []
        for _ in range(C):
            self.heads.append(r.array("<f4", B, 3))
            self.points.append(r.array("<f4", N, 3))
        self.heads, self.points = np.array(self.heads, float), np.array(self.points, float)
        self.faces = [r.text() for _ in range(F)]
        assert r.at == len(r.b)


# ── people from the files ────────────────────────────────────────────────────

AGES = (("baby", 1.0), ("child", 10.0), ("young", 25.0), ("old", 90.0))


def mixing(corners, sex, age, weight=0.0, muscle=0.0, kinds=(1 / 3, 1 / 3, 1 / 3)):
    """The share of each corner body (the reference, row 0, has none)."""
    m = np.zeros(len(corners) + 1)
    at = {c: i + 1 for i, c in enumerate(corners)}
    ys = [y for _, y in AGES]
    x = float(np.clip(age, ys[0], ys[-1]))
    i = int(np.clip(np.searchsorted(ys, x) - 1, 0, 2))
    f = (x - ys[i]) / (ys[i + 1] - ys[i])
    for (a, _), share in ((AGES[i], 1 - f), (AGES[i + 1], f)):
        add = [(k, s - 1 / 3) for k, s in zip(("african", "asian", "caucasian"), kinds)]
        add += [("maxweight" if weight > 0 else "minweight", abs(weight)), ("maxmuscle" if muscle > 0 else "minmuscle", abs(muscle))]
        m[at[(sex, a, "average")]] += share
        for what, s in add:
            if (sex, a, what) in at and s:
                m[at[(sex, a, what)]] += share * s
                m[at[(sex, a, "average")]] -= share * s
    return m


def vertex_normals(p, t):
    c = np.cross(p[t[:, 1]] - p[t[:, 0]], p[t[:, 2]] - p[t[:, 0]])
    n = np.zeros_like(p)
    for i in range(3):
        for k in range(3):
            n[:, k] += np.bincount(t[:, i], c[:, k], len(p))
    return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)


INSIDE = 9  # the band of linings; from here on, those of trims


def own_sides(p, vp, t, band):
    """The normals of places by the faces of each side they are on: where the
    outside of a hem and its lining meet, each has its own. (outside, lining,
    where there is an outside)"""
    out, lining = (vertex_normals(p, vp[t[s]]) for s in (band[t[:, 0]] < INSIDE, band[t[:, 0]] >= INSIDE))
    return out, lining, np.linalg.norm(out, axis=1) > 0.5


def dressed(parts, body, names, mix, level, face=None, turns=None, colors=None):
    """Meshes for `preview.picture`: the named parts of one person, in meters."""
    out = []
    heads = np.tensordot(mix, body.heads, 1)
    for n in names:
        part = parts[n]
        t = part.faces[level]
        if not len(t):
            continue
        k = part.counts[level]
        p = part.shape(mix, face if face is not None else ())[: k[0]]
        outer, lining, there = own_sides(p, part.p, t, part.band)
        ids = part.p[: k[1]]
        inner = (part.band[: k[1]] >= INSIDE)[:, None]
        nr = np.where(inner, lining[ids], outer[ids]) + np.where(inner & there[ids][:, None], 0, part.lift[level][ids])
        nr /= np.maximum(np.linalg.norm(nr, axis=1, keepdims=True), 1e-9)
        at = p[ids]
        if turns is not None:
            at, nr = turns(at, nr, part.bones[ids].astype(int), part.weights[ids], heads)
        c = np.asarray(colors(part, k[1], part.tone[level]), float) * (0.25 + 0.75 * part.sky[level][ids])[:, None]
        out.append(dict(v=at, n=nr, t=t, c=c))
    return out
