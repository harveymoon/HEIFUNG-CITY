"""[r45-people] Clothes, cut out of the source's close suit: where a cut ends,
how much room it has, how it hangs, its folds and hems. Every step follows
from the shape it is given, so one cut (same vertices, same faces) is made
again on every body: a child's T-shirt and a heavy man's are the same mesh.

Lengths are the source's (0.1 m) on the reference, the average grown-up
everything is marked out on; on another body they grow with its height.
Heights on the torso count from the hip joints."""

import heapq

import numpy as np

import meshops as mo
import rig as rg
from meshops import wrap

LIMBS = {
    "arm": ("upperarm", "forearm", "hand"),
    "leg": ("thigh", "shin", "foot"),
}
# Part numbers: the torso, then each limb.
TORSO, ARM_L, ARM_R, LEG_L, LEG_R = range(5)
LIMB_OF = {ARM_L: ("arm", "L"), ARM_R: ("arm", "R"), LEG_L: ("leg", "L"), LEG_R: ("leg", "R")}
# The band of faces that only show from close by (a hem's inside, a mouth's,
# a shoe's lining); the wrong side of a trim is this and the trim's own band.
# The closest level alone has them.
INSIDE = 9
# About how thick each part is, for cloth coordinates.
GIRTH = {TORSO: 1.35, ARM_L: 0.6, ARM_R: 0.6, LEG_L: 0.85, LEG_R: 0.85}


def smoothstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def unit(v):
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)


def along(p, joints):
    """How far along a three-joint limb: 0 at the first, 1 at the second, 2 at
    the third, straight on past both ends; and the point of its axis there."""
    a, b, c = joints
    u, w = b - a, c - b
    s = ((p - a) @ u) / (u @ u)
    t = ((p - b) @ w) / (w @ w)
    # The bisecting plane of the middle joint parts the two.
    m = u / np.linalg.norm(u) + w / np.linalg.norm(w)
    low = (p - b) @ m > 0
    out = np.where(low, 1 + np.maximum(t, 0), np.minimum(s, 1))
    axis = np.where(low[:, None], b + np.maximum(t, 0)[:, None] * w, a + np.minimum(s, 1)[:, None] * u)
    return out, axis


def round_limb(p, joints):
    """The angle around a limb (0 in front, toward +x to one side)."""
    t, ax = along(p, joints)
    d = unit(joints[2] - joints[0])
    fw = unit(np.array([0, 0, 1.0]) - d * d[2])
    sd = np.cross(d, fw)
    return t, np.arctan2((p - ax) @ sd, (p - ax) @ fw)


def under(points, dirs, v, tris, far=1.2):
    """Where rays from `points` along `dirs` first meet the triangles:
    (triangle or -1, its second and third corner's shares)."""
    a, e1, e2 = v[tris[:, 0]], v[tris[:, 1]] - v[tris[:, 0]], v[tris[:, 2]] - v[tris[:, 0]]
    mid, rad = v[tris].mean(1), None
    hit, b1, b2 = np.full(len(points), -1), np.zeros(len(points)), np.zeros(len(points))
    order = np.argsort(mid[:, 1])
    ys = mid[order, 1]
    del rad
    for i, (o, d) in enumerate(zip(points, dirs)):
        lo, hi = np.searchsorted(ys, [min(o[1], o[1] + d[1] * far) - 0.35, max(o[1], o[1] + d[1] * far) + 0.35])
        f = order[lo:hi]
        f = f[((mid[f] - o) ** 2).sum(1) < (far + 0.4) ** 2]
        h = np.cross(d, e2[f])
        det = (e1[f] * h).sum(1)
        ok = np.abs(det) > 1e-9
        inv = 1 / np.where(ok, det, 1)
        w = o - a[f]
        u = (w * h).sum(1) * inv
        q = np.cross(w, e1[f])
        x = (q @ d) * inv
        t = (e2[f] * q).sum(1) * inv
        ok &= (u > -1e-4) & (x > -1e-4) & (u + x < 1 + 1e-4) & (t > -0.12) & (t < far)
        if ok.any():
            j = np.nonzero(ok)[0][np.argmin(t[ok])]
            hit[i], b1[i], b2[i] = f[j], u[j], x[j]
    return hit, b1, b2


class Lips:
    """Lips that lie together. The source's mouth stands open a crack, more at
    its corners, and some bodies and sliders open it further. The rim of each
    lip goes halfway to the other's and what is around it comes along, the
    less the farther. (Always by the same shares: lips that are shut on two
    bodies are shut on every mix of them.)"""

    RIM = 520  # the source's vertex in the middle of the upper lip's rim
    REACH = 0.15

    def __init__(self, quads, v):
        beside = {}
        for q in quads.tolist():
            for i, a in enumerate(q):
                beside.setdefault(a, []).append((q[i - 1], q[(i + 1) % 4], q[(i + 2) % 4]))
        # Along the rim, from face to face straight on.
        ring = [self.RIM, max((x for q in beside[self.RIM] for x in q[:2]), key=lambda x: v[x, 0])]
        while ring[-1] != ring[0]:
            last, at = ring[-2:]
            shared = {x for q in beside[at] if last in q for x in q}
            ring += [x for x in {x for q in beside[at] for x in q[:2]} if x not in shared]
        self.ring = ring = np.array(ring[:-1])
        x = v[ring, 0]
        n = len(ring)
        # It runs from the upper lip's middle by the left corner to the lower
        # lip and by the right one back.
        left, right = int(np.argmax(x)), int(np.argmin(x))
        rims = [np.arange(left, right + 1), np.concatenate([np.arange(right, n), np.arange(left + 1)])]
        # How each goes halfway to the place across from it.
        go = np.zeros((n, n))
        for one, two in (rims, rims[::-1]):
            two = two[np.argsort(x[two])]
            for i in one[1:-1]:
                j = int(np.clip(np.searchsorted(x[two], x[i]), 1, len(two) - 1))
                f = np.clip((x[i] - x[two[j - 1]]) / max(x[two[j]] - x[two[j - 1]], 1e-9), 0, 1)
                go[i, i] -= 0.5
                go[i, two[j - 1]] += 0.5 * (1 - f)
                go[i, two[j]] += 0.5 * f
        # How far along the skin everything else is from each of them.
        d = {}
        for i, a in enumerate(ring.tolist()):
            todo, seen = [(0.0, a)], set()
            while todo:
                far, b = heapq.heappop(todo)
                if b in seen or far > self.REACH:
                    continue
                seen.add(b)
                d.setdefault(b, {})[i] = far
                for q in beside[b]:
                    for c in q[:2]:
                        heapq.heappush(todo, (far + float(np.linalg.norm(v[c] - v[b])), c))
        self.ids = np.array(sorted(d))
        w = np.zeros((len(self.ids), n))
        for row, b in zip(w, self.ids.tolist()):
            for i, far in d[b].items():
                row[i] = np.exp(-((far / 0.03) ** 2)) + 1e-9
            row *= smoothstep(self.REACH, 0.0, min(d[b].values())) / row.sum()
        w[np.searchsorted(self.ids, ring)] = np.eye(n)
        self.move = w @ go

    def __call__(self, v):
        v = v.copy()
        v[self.ids] += self.move @ v[self.ring]
        return v


class Shape:
    """One body to cut on: the suit made smooth and drawn in to the limbs, and
    where its limbs are."""

    def __init__(self, kit, v):
        if kit.lips is not None:
            v = kit.lips(v)
        self.kit, self.v = kit, v
        self.heads = kit.rig.heads(v)
        self.cc = kit.cc(v)
        self.nc = mo.vertex_normals(self.cc, kit.cc_tris)
        if kit.ref is not None:
            # The source's suit is loose on arms and legs: off with what is
            # over the limb, evened out.
            gap, there = np.zeros(len(self.cc)), np.zeros(len(self.cc))
            on = kit.under(v)
            gap[kit.limbs] = np.clip(((self.cc[kit.limbs] - on) * self.nc[kit.limbs]).sum(1), 0, 0.6)
            there[kit.limbs] = 1
            gap = kit.even.run(gap, 6, 0.5) / np.maximum(kit.even.run(there, 6, 0.5), 0.05) * kit.draw
            self.cc = self.cc - self.nc * gap[:, None]
            self.nc = mo.vertex_normals(self.cc, kit.cc_tris)
        self.sole = v[kit.feet, 1].min()
        # Its size against the reference.
        self.k = 1.0 if kit.ref is None else (v[kit.rig.crown, 1] - self.sole) / (kit.ref.v[kit.rig.crown, 1] - kit.ref.sole)

    def h(self, bone):
        return self.heads[rg.INDEX[bone]]

    def limb(self, which, s):
        return [self.h(f"{b}.{s}") for b in LIMBS[which]]


class Kit:
    """The suit, one step finer, with what every cut asks of it."""

    def __init__(self, src, rig):
        self.src, self.rig, self.ref, self.lips = src, rig, None, None
        ids, quads = mo.compact(src.quads["helper-tights"])
        mix, self.cc_quads = mo.catmull_clark(quads, len(ids))
        self.cc = mo.Mix.of(ids).then(mix)
        self.cc_tris = mo.tris_of(self.cc_quads)
        self.w = self.cc(rig.w)
        self.w /= self.w.sum(1, keepdims=True)
        body = np.unique(src.quads["body"])
        self.feet = body[src.base[body, 1] < -7.6]
        v = (src.average("female", "young") + src.average("male", "young")) / 2
        self.ref = Shape(self, v)
        self.part, self.t = self.parts_of(self.ref.cc, self.w)
        self.share = {k: self.w[:, self.bones_of(k)].sum(1) for k in LIMB_OF}
        # What of the limbs lies under each of the suit's vertices.
        self.limbs = np.nonzero((self.part != TORSO) & (self.t < 2.02))[0]
        self.draw = np.where(self.part != TORSO, smoothstep(0.1, 0.45, self.t), 0.0)
        tris = mo.tris_of(src.quads["body"])
        hit, b1, b2 = under(self.ref.cc[self.limbs] + self.ref.nc[self.limbs] * 0.05, -self.ref.nc[self.limbs], v, tris)
        self.hip = self.ref.h("thigh.L")[1]
        self.limbs, hit, b1, b2 = (x[hit >= 0] for x in (self.limbs, hit, b1, b2))
        self.under = mo.Mix(tris[hit], np.stack([1 - b1 - b2, b1, b2], 1))
        self.even = mo.Smooth(self.cc_tris, len(self.cc.idx))
        self.body_tris = tris
        self.mouth = v[np.linalg.norm(src.target("mouth/mouth-lowerlip-volume-incr"), axis=1) > 0.02].mean(0)
        # The ears, by what moves them.
        self.ear = sum(np.linalg.norm(src.target(f"ears/{s}-ear-{n}"), axis=1) for s in "lr" for n in ("scale-incr", "wing-incr"))
        self.ear = self.ear > 0.45 * self.ear.max()
        self.lips = Lips(src.quads["body"], v)
        self.ref = Shape(self, v)
        self.ref.k = 1.0

    @staticmethod
    def bones_of(k):
        l, s = LIMB_OF[k]
        names = ("upperarm", "forearm", "twist", "hand", "fingers", "tips", "thumb") if l == "arm" else ("thigh", "shin", "foot", "toes")
        return [rg.INDEX[f"{b}.{s}"] for b in names]

    def parts_of(self, p, w):
        """Which part of the reference's body each point is of, and how far
        along its limb."""
        part, t = np.zeros(len(p), int), np.zeros(len(p))
        for k, (l, s) in LIMB_OF.items():
            m = w[:, self.bones_of(k)].sum(1) > 0.5
            part[m] = k
            t[m] = along(p[m], self.ref.limb(l, s))[0]
        return part, t


def to_line(p, a, b):
    """How far points are from the nearest of the pieces of line from `a` to
    `b`."""
    e, d = b - a, np.full(len(p), 9.0)
    k = np.maximum((e * e).sum(1), 1e-12)
    for i in range(len(a)):
        t = np.clip((p - a[i]) @ e[i] / k[i], 0, 1)
        d = np.minimum(d, np.linalg.norm(p - (a[i] + t[:, None] * e[i]), axis=1))
    return d


def piece(kit, field):
    """The suit where `field` is >= 0, without scraps beside it: (Mix of its
    vertices, triangles)."""
    mix, tris, _ = mo.clip(kit.cc_tris, field, len(kit.ref.cc))
    ids, tris = mo.compact(tris[mo.largest(tris, len(mix.idx))])
    return mix.take(ids), tris


def from_edge(kit, field):
    """How far each of the suit's vertices is from the line where a cut by
    `field` ends, on the reference: a band along it is as wide everywhere."""
    mix, tris = piece(kit, field)
    p, d = mix(kit.ref.cc), np.full(len(kit.ref.cc), 9.0)
    for loop in mo.loops(tris):
        d = np.minimum(d, to_line(kit.ref.cc, p[loop], p[np.roll(loop, -1)]))
    return np.where(field >= 0, d, -d)


def hull(points, ang, n=48):
    """The radius of the points' convex outline (around the origin) at angles."""
    th = np.arange(n) * 2 * np.pi / n
    h = (points @ np.stack([np.cos(th), np.sin(th)])).max(0)
    c = np.cos(ang[:, None] - th[None])
    return np.where(c > 0.05, h[None] / np.maximum(c, 0.05), 99.0).min(1)


class Hem:
    """How a border ends: cloth of a `thick`ness turned `deep` inside (a little:
    beyond that one sees the cloth's own other side), after running on for
    `longer` in `rings` steps, each with `room` over what is under it (a
    number, or by how far it has run on)."""

    def __init__(self, thick=0.035, deep=0.12, longer=0.0, rings=3, room=0.1, close=0.05):
        self.thick, self.deep, self.longer, self.rings, self.close = thick, deep, longer, rings, close
        self.room = [room(longer * (i + 1) / rings) if callable(room) else room for i in range(rings)]


class Cut:
    """A piece of clothing: `field` is >= 0 on the suit's vertices where it is,
    `ease` the room over the body, `hang`: per part, how fast cloth may close
    in again below a wide spot; `folds`; `hem_of(middle, part)` the `Hem` of
    each border. `lines`: (number, field) of each band of another cloth (ribs,
    cuffs), >= 0 where it is: the cloth is cut along its edge, so that runs
    straight; `rim` the band of a border that runs on. `care(cut, p)`: how much
    each vertex counts when faces are thinned (a neckline must stay round)."""

    def __init__(self, kit, name, field, ease, least=0.05, hang=None, folds=(), hem_of=None, smooth=(25, 6), lines=(), rim=0, care=None, over_legs=False, halves=False, trims=()):
        self.kit, self.name, self.hang = kit, name, hang or {}
        r = kit.ref
        self.mix, tris = piece(kit, field)
        band, chart = np.zeros(len(tris), int), np.zeros(len(tris), int)
        # Each limb has cloth coordinates of its own, from where a vertex is
        # more the limb's than the torso's; pants are two halves that meet in
        # the middle, where their rise seam is.
        if halves:
            mix, tris, there, old = mo.cut_along(tris, self.mix(r.cc[:, 0]), len(self.mix.idx))
            self.mix, band, chart = self.mix.then(mix), band[old], np.where(there, LEG_L, LEG_R)
        else:
            for k, share in kit.share.items():
                g = self.mix(share) - 0.5
                if (g > 0).any() and not (over_legs and k >= LEG_L):
                    mix, tris, there, old = mo.cut_along(tris, g, len(self.mix.idx))
                    self.mix, band, chart = self.mix.then(mix), band[old], np.where(there, k, chart[old])
        for number, g in lines:
            mix, tris, there, old = mo.cut_along(tris, self.mix(g), len(self.mix.idx))
            self.mix, band, chart = self.mix.then(mix), np.where(there, number, band[old]), chart[old]
        n0 = len(self.mix.idx)
        self.n0 = n0
        # Where two cloths meet.
        lo, hi = np.full(n0, 99), np.full(n0, -1)
        for i in range(3):
            np.minimum.at(lo, tris[:, i], band)
            np.maximum.at(hi, tris[:, i], band)
        self.edge = np.nonzero(lo < hi)[0]
        near = self.mix.idx[np.arange(n0), np.argmax(self.mix.w, 1)]
        part = kit.part[near]
        if over_legs:
            # A top hangs around the hips as one, not around each leg.
            part = np.where(part > 2, 0, part)
        t, ease, w = self.mix(kit.t), self.mix(ease), self.mix(kit.w)
        self.least = self.mix(np.broadcast_to(np.asarray(least, float), len(r.cc)))
        # Borders that run on.
        self.on, self.hems, n, faces, bands, charts = [], [], n0, [tris], [band], [chart]
        for loop in mo.loops(tris):
            loop = np.array(loop)
            h = hem_of(r.cc[near[loop]].mean(0) - [0, kit.hip, 0], part[loop[0]])
            last = loop
            if h.longer:
                rings = []
                for _ in range(h.rings):
                    ring = np.arange(n, n + len(loop))
                    n += len(loop)
                    faces += self._band(last, ring)
                    bands.append(np.full(2 * len(loop), rim))
                    charts.append(np.full(2 * len(loop), part[loop[0]]))
                    rings.append(ring)
                    last = ring
                self.on.append((h, loop, rings))
                m = len(loop) * h.rings
                part, t = np.concatenate([part, np.repeat(part[loop[0]], m)]), np.concatenate([t, np.repeat(t[loop].max(), m)])
                ease = np.concatenate([ease, np.repeat(h.room, len(loop))])
                w = np.concatenate([w, np.tile(w[loop], (h.rings, 1))])
            self.hems.append((h, last))
        self.part, self.t, self.ease, self.n1 = part, t, ease, n
        # Cloth spans the body's hollows: the torso's more than a sleeve, and
        # the bend of an elbow or a knee more than the rest of it.
        self.evens = np.where(part == TORSO, smooth[0], smooth[1] + 26 * np.exp(-(((t - 1) / 0.22) ** 2)))
        self.cloth = np.concatenate(faces)
        self.relax = mo.Smooth(self.cloth, n)
        # And turn in.
        self.turn, faces = [], [self.cloth]
        for h, last in self.hems:
            a, b = np.arange(n, n + len(last)), np.arange(n + len(last), n + 2 * len(last))
            n += 2 * len(last)
            faces += self._band(last, a) + self._band(a, b)
            at = np.concatenate(charts)[self._beside(last)] if halves else np.full(len(last), part[last[0]])
            charts.append(np.concatenate([at, at, at, at]))
            self.turn.append((h, last, a, b))
        self.n, self.tris = n, np.concatenate(faces)
        self.fold, self.trims = np.zeros(self.n1), []
        base = self.shape(r, folds=False)[0]
        self._follow(base, w)
        self.uv = self._unwrap(base, np.concatenate(charts))
        for f in folds:
            self.fold += f(self, base[: self.n1])
        # What is turned in shows only from close by.
        self.band = np.concatenate(bands + [np.full(len(self.tris) - len(self.cloth), INSIDE)])
        self.care = np.ones(self.n) if care is None else care(self, base)
        self.tone = self._rims(base)
        # Collars, a hood, a tie, buttons: cloth laid on this one.
        for make in trims:
            t = make(self, base)
            t.at = self.n
            self.trims.append(t)
            self.tris = np.concatenate([self.tris, t.tris + self.n])
            self.n += len(t.w)
            self.uv, self.band = np.concatenate([self.uv, t.uv]), np.concatenate([self.band, t.band])
            self.w = np.concatenate([self.w, t.w])
            self.care, self.tone = np.concatenate([self.care, t.care]), np.concatenate([self.tone, t.tone])

    def _beside(self, last):
        """For each edge of a border: a face of the cloth it belongs to."""
        of = {}
        for i, t in enumerate(self.cloth.tolist()):
            for k in range(3):
                of[(t[k], t[(k + 1) % 3])] = i
        l = last.tolist()
        return np.array([of[(a, b)] if (a, b) in of else of[(b, a)] for a, b in zip(l, l[1:] + l[:1])])

    def _rims(self, base):
        """How far each vertex is from where the cloth ends (its neck, hems
        and cuffs), 1 for five centimeters or more."""
        p, d = base[: self.n1], np.full(self.n1, 9.0)
        for _, last, _, _ in self.turn:
            d = np.minimum(d, to_line(p, p[last], p[np.roll(last, -1)]))
        return np.concatenate([np.clip(d / 0.5, 0, 1), np.zeros(self.n - self.n1)])

    @staticmethod
    def _band(last, ring):
        nx = np.roll(np.arange(len(last)), -1)
        return [np.stack([last[nx], last, ring], 1), np.stack([last[nx], ring, ring[nx]], 1)]

    def _follow(self, base, w):
        """Bone weights: the suit's own; where cloth runs on below the hips,
        those of the body under it, evened out around the ring: it spans from
        one leg to the other, more of it the further down it is."""
        for h, loop, rings in self.on:
            if self.part[loop[0]] != TORSO:
                continue
            for i, ring in enumerate(rings):
                d = ((base[ring][:, None] - self.kit.ref.cc[None, :, :]) ** 2).sum(2)
                near = np.argsort(d, 1)[:, :12]
                x = self.kit.w[near].mean(1)
                for _ in range(12 + round(12 * h.longer * (i + 1) / len(rings))):
                    x = (x + np.roll(x, 1, 0) + np.roll(x, -1, 0)) / 3
                w[ring] = x
        self.w = np.concatenate([w] + [np.concatenate([w[last], w[last]]) for _, last, _, _ in self.turn])

    def _axis(self, s, p):
        """Each vertex's limb axis point and how far down it is (in lengths)."""
        ax, down = np.zeros_like(p), np.zeros(len(p))
        torso = self.part == TORSO
        y = p[torso, 1]
        c = s.cc[self.kit.part == TORSO]
        bins = np.linspace(c[:, 1].min(), c[:, 1].max(), 14)
        mid = lambda q: (q.min() + q.max()) / 2
        near = [np.abs(c[:, 1] - b) < 0.45 * s.k for b in bins]
        z = np.array([mid(c[m, 2]) if m.any() else 0.0 for m in near])
        ax[torso] = np.stack([np.zeros_like(y), y, np.interp(y, bins, z)], 1)
        down[torso] = -y
        for k, (l, d) in LIMB_OF.items():
            m = self.part == k
            if m.any():
                j = s.limb(l, d)
                t, a = along(p[m], j)
                ax[m] = a
                l0, l1 = np.linalg.norm(j[1] - j[0]), np.linalg.norm(j[2] - j[1])
                down[m] = np.where(t < 1, t * l0, l0 + (t - 1) * l1)
        return ax, down

    def _drape(self, s, q):
        """Cloth hangs: a vertex is at least as far out as the ones above it,
        less what its slope lets it close in. (Above, not beside: a shoulder
        does not push out the chest.)"""
        ax, down = self._axis(s, q)
        rad = q - ax
        r = np.linalg.norm(rad, axis=1)
        e = self.relax.edges
        e = e[(e < self.n0).all(1)]
        a = np.where(down[e[:, 0]] < down[e[:, 1]], e[:, 0], e[:, 1])
        b = e.sum(1) - a
        slope = np.full(len(q), 9.0)
        for k, f in self.hang.items():
            m = self.part == k
            slope[m] = f(self.t[m]) if callable(f) else f
        fall = down[b] - down[a]
        ok = (self.part[a] == self.part[b]) & (slope[b] < 5) & (np.linalg.norm(q[a] - q[b], axis=1) < 1.5 * fall)
        a, b = a[ok], b[ok]
        drop = fall[ok] * slope[b]
        turned = (unit(rad[a]) * unit(rad[b])).sum(1)
        r2 = r.copy()
        for _ in range(70):
            old = r2.copy()
            np.maximum.at(r2, b, old[a] * turned - drop)
            if np.abs(r2 - old).max() < 1e-4:
                break
        return ax + rad * (r2 / np.maximum(r, 1e-6))[:, None]

    def _run_on(self, s, q):
        """The rings of borders that run on: straight down the torso around
        everything under it, or along a limb. Also how far out each ring must
        stay whatever evens it."""
        floor = []
        for h, loop, rings in self.on:
            k = self.part[loop[0]]
            c = q[loop].mean(0)
            if k == TORSO:
                d, u, v = np.array([0, -1.0, 0]), np.array([1.0, 0, 0]), np.array([0, 0, 1.0])
            else:
                j = s.limb(*LIMB_OF[k])
                d = unit(j[2] - j[1])
                u = unit(np.cross(d, [0, 0, 1.0]))
                v = np.cross(d, u)
            o = q[loop] - c
            r, ang, skew = np.hypot(o @ u, o @ v), np.arctan2(o @ v, o @ u), o @ d
            if k == TORSO:
                # Evenly around, so the rings below have no narrow strips.
                on = np.concatenate([[0.0], np.cumsum(wrap(np.diff(ang)))]) + ang[0]
                full = 2 * np.pi * np.sign(on[-1] - on[0])
            for i, ring in enumerate(rings):
                if k == TORSO:
                    for _ in range(10):
                        on = (np.concatenate([[on[-1] - full], on[:-1]]) + 2 * on + np.concatenate([on[1:], [on[0] + full]])) / 4
                    r, ang = np.interp(on, ang, r, period=2 * np.pi), on
                step = h.longer * s.k * (i + 1) / len(rings)
                r = r - h.close * h.longer * s.k / len(rings)
                least = np.zeros(len(r))
                if k == TORSO:
                    under = (s.v_part <= TORSO) | (s.v_part >= LEG_L)
                    m = under & (np.abs(s.cc @ d - (c @ d + step)) < 0.22 * s.k)
                    if m.any():
                        least = hull((s.cc[m] - c) @ np.stack([u, v], 1), ang) + h.room[i] * s.k
                        for _ in range(6):
                            least = (least + np.roll(least, 1) + np.roll(least, -1)) / 3
                        r = np.maximum(r, least)
                else:
                    least = np.full(len(r), h.room[i] * s.k)
                    r = np.maximum(r, least)
                floor.append((ring, c + d * step, u, v, least))
                q[ring] = c + d * step + d * (skew * (1 - (i + 1) / len(rings)))[:, None] + np.outer(np.cos(ang) * r, u) + np.outer(np.sin(ang) * r, v)
        return q, floor

    def shape(self, s, folds=True):
        """This cut on body `s`: positions and normals."""
        s.v_part = self.kit.part
        p, nr = self.mix(s.cc), unit(self.mix(s.nc))
        q = np.zeros((self.n1, 3))
        # Out by the way the cloth faces, not every dent under it: over a
        # hollow the normals meet, and the cloth would cross itself.
        out = np.zeros((self.n1, 3))
        out[: self.n0] = nr
        out = unit(self.relax.run(out, 14, 0.6)[: self.n0] + 0.05 * nr)
        q[: self.n0] = p + out * (self.ease[: self.n0] * s.k)[:, None]
        if self.hang:
            q[: self.n0] = self._drape(s, q)[: self.n0]
        q, floor = self._run_on(s, q)
        low = np.minimum(self.least, self.ease[: self.n0]) * s.k
        for i in range(int(np.ceil(self.evens.max()))):
            was = q
            q = self.relax.run(q, 1, 0.5, np.clip(1 + i - self.evens, 0, 1))
            # The edge of a cuff or a stripe goes in and out, not along the
            # cloth: it stays as straight as it was cut.
            d = (q - was)[self.edge]
            q[self.edge] = was[self.edge] + nr[self.edge] * (d * nr[self.edge]).sum(1, keepdims=True)
            d = ((q[: self.n0] - p) * nr).sum(1)
            q[: self.n0] += nr * np.maximum(low - d, 0)[:, None]
            for h, loop, _ in self.on:
                if self.part[loop[0]] == TORSO:
                    # A waistband's upper edge runs level.
                    for _ in range(12):
                        y = q[loop, 1]
                        q[loop, 1] = (np.roll(y, 1) + 2 * y + np.roll(y, -1)) / 4
            for ring, c, u, v, least in floor:
                x, z = (q[ring] - c) @ u, (q[ring] - c) @ v
                grow = np.maximum(least / np.maximum(np.hypot(x, z), 1e-6) - 1, 0)
                q[ring] += np.outer(x * grow, u) + np.outer(z * grow, v)
        nq = mo.vertex_normals(q, self.cloth)
        if folds:
            q = q + nq * (self.fold * s.k)[:, None]
            nq = mo.vertex_normals(q, self.cloth)
        out = np.concatenate([q, np.zeros((self.n - self.n1, 3))])
        for h, last, a, b in self.turn:
            tan = unit(q[np.roll(last, -1)] - q[np.roll(last, 1)])
            off = np.cross(tan, nq[last])
            off = unit(off + np.roll(off, 1, 0) + np.roll(off, -1, 0))
            out[a] = q[last] - nq[last] * h.thick * s.k + off * 0.01
            # (Well inside: the thinned cloth before it is flatter than here,
            # and in a step it is pulled flatter still.)
            out[b] = out[a] - (off * 0.6 + nq[last] * 0.55) * h.deep * s.k
        if self.trims:
            out = np.concatenate([out[: self.trims[0].at]] + [t.place(s, q, nq) for t in self.trims])
        return out, mo.vertex_normals(out, self.tris)

    def _unwrap(self, p, chart):
        """Cloth coordinates in meters for every face corner, one chart a limb,
        each slit along one line of edges: down the back of the torso and the
        inside of a limb.

        The shader draws pockets and buttons by them, so they count from where
        a tailor would: `u` from the number of the chart (0 the torso, 1 and 2
        the left and right arm, 3 and 4 the legs), which is its middle (the
        front of the torso, the outside of a limb), toward the person's left
        on the torso and the left limbs and toward their right on the right
        ones, i.e. to the front of every limb; `v` down from the joints of the
        hips (torso), the shoulder or the hip."""
        uv = np.zeros((len(self.tris), 3, 2))
        for k in np.unique(chart):
            f = np.nonzero(chart == k)[0]
            t = self.tris[f]
            sign = 1.0
            if k == TORSO:
                o = p - [0, 0, 0.1]
                ang, down, off, seam = np.arctan2(o[:, 0], o[:, 2]), self.kit.hip - p[:, 1], np.hypot(o[:, 0], o[:, 2]), np.pi
            else:
                j = self.kit.ref.limb(*LIMB_OF[k])
                x, ang = round_limb(p, j)
                # (Toward -x: the inside of a left limb.)
                sign = 1.0 if k in (ARM_L, LEG_L) else -1.0
                down, off, seam = x * np.linalg.norm(j[1] - j[0]), np.ones(len(p)), np.pi / 2 * sign
            a = mo.unroll(t, ang, mo.slit(t, p, ang, seam, off), seam + np.pi) - (seam + np.pi)
            uv[f] = np.stack([sign * a * GIRTH[k] * 0.1 + k, down[t] * 0.1], 2)
        return uv


def crease(part, t, ang, tilt, length, width, high):
    """One fold: at `t` along a limb (or, on the torso, at a height) and
    `ang` around it (0 in front), a ridge with a dip on either side."""

    def f(cut, p):
        m = cut.part == part
        out = np.zeros(len(p))
        if not m.any():
            return out
        q = p[m]
        if part == TORSO:
            a, s = np.arctan2(q[:, 0], q[:, 2] - 0.1), t - (q[:, 1] - cut.kit.hip)
        else:
            j = cut.kit.ref.limb(*LIMB_OF[part])
            tt, a = round_limb(q, j)
            s = (tt - t) * np.linalg.norm(j[1] - j[0])
        u = np.angle(np.exp(1j * (a - ang))) * GIRTH[part]
        c, sn = np.cos(tilt), np.sin(tilt)
        x, y = u * c + s * sn, -u * sn + s * c
        g = lambda k: np.exp(-(((y - k * width * 1.7) / width) ** 2))
        out[m] = high * np.exp(-((x / length) ** 2)) * (g(0) - 0.45 * g(1) - 0.45 * g(-1))
        return out

    return f


def folds(seed, spec):
    """A handful of creases about each (part, t, ang, spread_t, spread_ang,
    tilt, length, width, high, how many)."""
    rng = np.random.default_rng(seed)
    out = []
    for part, t, ang, st, sa, tilt, length, width, high, n in spec:
        for i in range(n):
            k = (i + 0.5) / n * 2 - 1 if n > 1 else 0.0
            out.append(crease(part, t + st * (k + rng.uniform(-0.25, 0.25)), ang + sa * rng.uniform(-1, 1), tilt + rng.uniform(-0.25, 0.25), length * rng.uniform(0.7, 1.3), width * rng.uniform(0.8, 1.2), high * rng.uniform(0.6, 1.1)))
    return out
