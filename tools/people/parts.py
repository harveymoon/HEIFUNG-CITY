"""[r45-people] Everything of a person that is not cloth cut from the suit:
the skin that shows, eyes, shoes, hats, glasses. Each part has faces, texture
coordinates per corner, bone weights, and `shape(body)` -> positions and
normals, so it follows every body as the clothes do.

Only skin that clothes leave open is ever cut out: head and neck to under a
collar, hands and arms to under a sleeve, shins between shorts and shoes, a
bather's feet."""

import numpy as np

import hair
import meshops as mo
import raster
import rig as rg
from cuts import INSIDE, smoothstep, unit
from wardrobe import neckline

EYE_SPOKES = 14


SCALP = 1  # the band of a head that lies well under any hair


class Skin:
    """A piece of the body's own surface, cut along a field on the reference."""

    def __init__(self, kit, name, faces, field, shut=0.0, inner=None):
        self.kit, self.name = kit, name
        src = kit.src
        tris, uvs = mo.tris_of(src.quads["body"]), mo.tris_of(src.quad_uvs["body"])
        tris, uvs = tris[faces], uvs[faces]
        ids, t = mo.compact(tris)
        # (Under the clothes: the edge may be a little uneven, the texture not.)
        mix, t, old = mo.clip(t, field[ids], len(ids), move=False)
        self.mix = mo.Mix.of(ids).then(mix)
        # Texture coordinates at the new corners, from the old face's.
        self.uv = bary_uv(self.mix(kit.ref.v)[t], kit.ref.v[tris[old]], src.uv[uvs[old]])
        self.band = np.zeros(len(t), int) if inner is None else np.where(inner[faces][old], INSIDE, 0)
        p = self.mix(kit.ref.v)
        for loop in mo.loops(t):
            if not shut or np.ptp(p[loop], 0).max() > shut:
                continue
            # A hole that leads inside (mouth, nostril, ear, eye socket):
            # closed by a dark bottom.
            mid = len(self.mix.idx)
            self.mix = mo.stack(self.mix, mo.Mix(self.mix.idx[loop].reshape(1, -1), self.mix.w[loop].reshape(1, -1) / len(loop)).pack())
            a, b = np.array(loop), np.roll(loop, -1)
            fan = np.stack([b, a, np.full(len(a), mid)], 1)
            t = np.concatenate([t, fan])
            self.uv = np.concatenate([self.uv, np.full((len(fan), 3, 2), 0.02)])
            self.band = np.concatenate([self.band, np.full(len(fan), INSIDE)])
        self.tris = t
        self.w = self.mix(kit.rig.w)
        self.w /= self.w.sum(1, keepdims=True)

    def shape(self, s):
        # Smooth over the edge of the cut: normals of the whole body.
        n = mo.vertex_normals(s.v, self.kit.body_tris)
        return self.mix(s.v), unit(self.mix(n))


def bary_uv(p, tri, uv):
    """Texture coordinates of the corners `p` (T, 3, 3) lying in the triangles
    `tri` (T, 3, 3) that have `uv` (T, 3, 2)."""
    a, e1, e2 = tri[:, 0], tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0]
    d11, d12, d22 = (e1 * e1).sum(1), (e1 * e2).sum(1), (e2 * e2).sum(1)
    det = np.maximum(d11 * d22 - d12 * d12, 1e-18)
    out = np.zeros(p.shape[:2] + (2,))
    for i in range(3):
        w = p[:, i] - a
        x, y = (w * e1).sum(1), (w * e2).sum(1)
        b1, b2 = (d22 * x - d12 * y) / det, (d11 * y - d12 * x) / det
        out[:, i] = uv[:, 0] * (1 - b1 - b2)[:, None] + uv[:, 1] * b1[:, None] + uv[:, 2] * b2[:, None]
    return out


def shown(kit):
    """Faces of the head that are ever seen, and the ones behind them (so lips
    and lids roll inward): not the throat, nor behind the eyes. Two masks:
    all of these, and those behind alone."""
    src, tris = kit.src, kit.body_tris
    eyes = np.concatenate([mo.tris_of(src.quads["helper-l-eye"]), mo.tris_of(src.quads["helper-r-eye"])])
    v = kit.ref.v
    c = v[tris].mean(1)
    region = np.nonzero((c[:, 1] > kit.ref.h("neck")[1] - 0.9) & (np.abs(c[:, 0]) < 2.2))[0]
    dirs = raster.directions(90)
    dirs = dirs[dirs[:, 1] > -0.8]
    seen = np.zeros(len(tris), bool)
    for s in (v, src.average("female", "child"), src.average("male", "old")):
        a = raster.seen_from(s, np.concatenate([tris[region], eyes]), dirs, 45)
        seen[region] |= a[: len(region)] > 0.03
    # (One with most of its edges on the outside belongs to it: a lid's
    # corner is too small to be seen by itself.)
    e = np.sort(np.stack([tris, np.roll(tris, -1, 1)], 2), 2) @ [len(v), 1]
    for _ in range(3):
        seen |= np.isin(e, e[seen]).sum(1) > 1
    first = seen.copy()
    mouth = np.linalg.norm(c - kit.mouth, axis=1) < 0.45
    for i in range(4):
        near = np.zeros(len(v), bool)
        near[tris[seen]] = True
        seen |= near[tris].any(1) & (mouth | (i == 0))
    return seen, seen & ~first


def fine(kit, faces, times):
    """Faces of the body, each in 4 ** times."""
    ids, t = mo.compact(kit.body_tris[faces])
    mix, t = mo.split(t, len(ids), times)
    return mo.Mix.of(ids).then(mix), t


class Shell:
    """A smooth shell over the scalp from a line up, `high(p, far)` thick,
    `far` being the way to its edge; `turned`: how far up that a band of
    another cloth ends; `tall(p)`: how far it is drawn up and back."""

    # Where a hat has room: over the crown, toward the back.
    UP = unit(np.array([0.0, 0.90, -0.44]))

    def __init__(self, kit, name, line, high, faces, evens=8, turned=0.0, tall=None):
        self.kit, self.name, self.evens = kit, name, evens
        # Not on the ears.
        self.mix, t = fine(kit, faces[~kit.ear[kit.body_tris[faces]].any(1)], 2)
        p = self.mix(kit.ref.v)
        mix, t, _ = mo.clip(t, hair.inside(kit, p, line), len(p))
        ids, self.tris = mo.compact(t[mo.largest(t, len(mix.idx))])
        self.mix = self.mix.then(mix.take(ids))
        far = self._far(kit)
        self.band = np.zeros(len(self.tris), int)
        if turned:
            mix, self.tris, there, _ = mo.cut_along(self.tris, turned - far, len(far))
            self.mix, self.band = self.mix.then(mix), there.astype(int)
            far = self._far(kit)
        t, p = self.tris, self.mix(kit.ref.v)
        self.thick = high(p, far)
        self.tall = np.zeros(len(p)) if tall is None else tall(p)
        self.relax = mo.Smooth(t, len(p))
        self.w = np.zeros((len(p), len(rg.BONES)))
        self.w[:, rg.INDEX["head"]] = 1

    def _far(self, kit):
        p = self.mix(kit.ref.v)
        rim = p[np.unique(np.concatenate(mo.loops(self.tris)))]
        return np.sqrt(((p[:, None] - rim[None]) ** 2).sum(2)).min(1)

    def shape(self, s):
        p = self.mix(s.v)
        n = unit(self.mix(mo.vertex_normals(s.v, self.kit.body_tris)))
        n = unit(self.relax.run(n, 4))
        q = p + (n * self.thick[:, None] + self.UP * self.tall[:, None]) * s.k ** 0.5
        q = self.relax.run(q, self.evens, 0.5, self.relax.border.astype(float))
        return q, mo.vertex_normals(q, self.tris)


class Eyes:
    """The front of both eyeballs as rings around the pupil: the texture's v
    runs from the pupil's middle (0) to the white behind the lids (1)."""

    IRIS = 0.45  # v where the iris ends

    def __init__(self, kit):
        self.kit, self.name = kit, "eyes"
        self.sets = [np.unique(kit.src.quads[f"helper-{s}-eye"]) for s in "lr"]
        # Angles from the gaze: pupil, iris, its rim, white.
        ang = np.radians([0, 10, 27, 33, 72])
        v = np.array([0, 0.18, self.IRIS, 0.52, 1.0])
        d, uv = [[0, 0, 1.0]], [[0.5, 0.0]]
        for a, r in zip(ang[1:], v[1:]):
            for k in range(EYE_SPOKES):
                f = 2 * np.pi * k / EYE_SPOKES
                # The cornea stands out a little; the last ring stays behind
                # the lids' corners.
                out = 1.0 + 0.035 * smoothstep(33, 15, np.degrees(a)) - 0.03 * (r == 1.0)
                d.append(np.array([np.sin(a) * np.cos(f), np.sin(a) * np.sin(f), np.cos(a)]) * out)
                uv.append([k / EYE_SPOKES, r])
        d[0] = [0, 0, 1.035]
        self.dirs, uv = np.array(d), np.array(uv)
        t = [[0, 1 + k, 1 + (k + 1) % EYE_SPOKES] for k in range(EYE_SPOKES)]
        for r in range(len(ang) - 2):
            a, b = 1 + r * EYE_SPOKES, 1 + (r + 1) * EYE_SPOKES
            for k in range(EYE_SPOKES):
                n = (k + 1) % EYE_SPOKES
                t += [[a + k, b + k, b + n], [a + k, b + n, a + n]]
        t = np.array(t)
        cu = uv[t]
        cu[..., 0] = np.where((cu[..., 0].max(1) - cu[..., 0].min(1) > 0.5)[:, None] & (cu[..., 0] < 0.5), cu[..., 0] + 1, cu[..., 0])
        cu[: EYE_SPOKES, 0, 0] = cu[: EYE_SPOKES, 1:, 0].mean(1)
        self.tris = np.concatenate([t, t + len(self.dirs)])
        self.uv = np.concatenate([cu, cu])
        self.w = np.zeros((2 * len(self.dirs), len(rg.BONES)))
        self.w[:, rg.INDEX["head"]] = 1
        self.band = np.zeros(len(self.tris), int)

    def shape(self, s):
        p, n = [], []
        for ids in self.sets:
            c = s.v[ids].mean(0)
            r = np.linalg.norm(s.v[ids] - c, axis=1).mean()
            p.append(c + self.dirs * r * 0.995)
            n.append(unit(self.dirs))
        return np.concatenate(p), np.concatenate(n)


class Shoes:
    """A pair of low sneakers built around the foot: a sole, a wall, an upper
    that rises from the toes to the ankle, a turned-in collar, laces. Leather
    shoes and boots differ in how thick the `sole` is, how `slim` they are,
    how long the `toe` and how high the `collar`."""

    # Around the sole from the toe outward: (forward 0..1, side -1..1).
    AROUND = 26
    WALL = [0.0, 0.07, 0.17, 0.23]  # heights of the sole's wall
    UP = [0.0, 0.10, 0.24, 0.42, 0.62, 0.82, 1.0]  # from the wall to the collar

    def __init__(self, kit, name="sneakers", collar=0.92, laces=4, sole=1.0, slim=1.0, toe=0.0):
        self.kit, self.name, self.collar, self.sole, self.slim, self.toe = kit, name, collar, sole, slim, toe
        n = self.AROUND
        rings = len(self.WALL) + len(self.UP) + 1
        faces, band, uv = [], [], []
        # Its chart in meters: u around from the toe, to its outer side, v up
        # from where the upper meets the sole.
        up = [h * 0.1 - 0.023 for h in self.WALL] + [h * 0.12 for h in self.UP] + [0.10, 0.0]
        at = lambda r, k, half: ((k - n * half) / n * 0.66, up[r])
        # 0 the sole's wall, 1 the upper, 3 laces; the lining and the
        # underside are inside.
        for r in range(rings - 1):
            for k in range(n):
                a, b, c, d = r * n + k, r * n + (k + 1) % n, (r + 1) * n + (k + 1) % n, (r + 1) * n + k
                faces += [[a, b, c], [a, c, d]]
                band += [0 if r < len(self.WALL) - 1 else 1 if r < rings - 2 else INSIDE] * 2
                q = [at(r, k, k >= n // 2), at(r, k + 1, k >= n // 2), at(r + 1, k + 1, k >= n // 2), at(r + 1, k, k >= n // 2)]
                uv += [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]
        # The sole's underside.
        m = rings * n
        for k in range(1, n - 1):
            faces.append([m, m + k + 1, m + k])
            band.append(INSIDE)
            uv.append([(0.0, 0.0)] * 3)
        m += n
        self.per = m + laces * 8
        self.laces = laces
        for l in range(laces):
            o = m + l * 8
            for q in ([0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6]):
                faces += [[o + q[0], o + q[1], o + q[2]], [o + q[0], o + q[2], o + q[3]]]
                band += [3, 3]
                w = [((i % 4 - 1.5) * 0.013, 0.006 * (i // 4)) for i in q]
                uv += [[w[0], w[1], w[2]], [w[0], w[2], w[3]]]
        t = np.array(faces)
        # The left foot's as built, the right mirrored.
        self.tris = np.concatenate([t, t[:, [0, 2, 1]] + self.per])
        self.band = np.array(band + band)
        base, _ = self.shape(kit.ref)
        uv = np.array(uv)
        self.uv = np.concatenate([uv, uv[:, [0, 2, 1]]])
        self.w = np.zeros((2 * self.per, len(rg.BONES)))
        for i, s in enumerate("LR"):
            sl = slice(i * self.per, (i + 1) * self.per)
            ball, toe = kit.ref.h(f"toes.{s}"), kit.ref.h(f"foot.{s}")
            f = smoothstep(-0.25, 0.25, base[sl, 2] - ball[2] + 0.1) * smoothstep(0.9, 0.7, (base[sl, 1] - kit.ref.sole) / max(collar, 1.0))
            # The collar goes with the shin a little, a boot's shaft with
            # nothing else.
            high = (base[sl, 1] - kit.ref.sole) / (toe[1] - kit.ref.sole + 0.25)
            up = np.maximum(0.35 * smoothstep(0.55, 1.0, high), smoothstep(1.0, 1.45, high) * (collar > 1.2))
            self.w[sl, rg.INDEX[f"toes.{s}"]] = f
            self.w[sl, rg.INDEX[f"shin.{s}"]] = up * (1 - f)
            self.w[sl, rg.INDEX[f"foot.{s}"]] = (1 - f) * (1 - up)

    def one(self, s, side):
        """One shoe in its own frame (forward, up, outward), then in place."""
        ank, ball = s.h(f"foot.{side}"), s.h(f"toes.{side}")
        tip = s.kit.rig.points(s.v, s.sole)[rg.POINTS.index(f"toetip.{side}")]
        k = s.k
        fwd = unit((tip - ank) * [1, 0, 1])
        out = np.array([fwd[2], 0, -fwd[0]])
        if out[0] * (1 if side == "L" else -1) < 0:
            out = -out
        heel = ank * [1, 0, 1] + [0, s.sole, 0] - fwd * 0.62 * k
        length = (tip - heel) @ fwd + (0.20 + self.toe) * k
        ang = np.arange(self.AROUND) * 2 * np.pi / self.AROUND
        # The sole's outline: round toe, waist on the inner side, round heel.
        x = 0.5 + 0.5 * np.cos(ang)
        z = np.sin(ang)
        x = 0.5 + 0.5 * np.sign(np.cos(ang)) * np.abs(np.cos(ang)) ** np.where(np.cos(ang) > 0, 0.62, 0.86)
        wide = np.interp(x, [0, 0.12, 0.35, 0.55, 0.74, 0.9, 1.0], [0.30, 0.35, 0.36, 0.42, 0.48, 0.475, 0.44]) * k
        wide = wide * self.slim * (1 - 1.6 * self.toe * smoothstep(0.82, 1.0, x))
        waist = np.where(z < 0, 0.05 * np.exp(-(((x - 0.42) / 0.16) ** 2)), 0) * k
        zz = np.sign(z) * np.abs(z) ** 0.80 * wide - np.sign(z) * waist
        # The big toe side runs straighter.
        zz = zz - 0.05 * k * smoothstep(0.55, 1.0, x)
        spring = 0.05 * k * smoothstep(0.78, 1.0, x) ** 1.5
        rings = []
        for i, h in enumerate(self.WALL):
            g = [0.93, 1.0, 1.02, 0.99][i]
            rings.append(np.stack([(0.5 + (x - 0.5) * (1.0 + (g - 1) * 0.4)) * length, h * self.sole * k + spring * 1.0, zz * g], 1))
        # The collar: an opening around the ankle, higher at the heel.
        ax = (ank - heel) @ fwd
        cx = ax + 0.10 * k + np.cos(ang) * 0.60 * k
        cz = np.sin(ang) * 0.36 * k
        cy = (self.collar + (0.10 * np.cos(ang) + 0.06 * np.maximum(-np.cos(ang), 0) ** 2 - 0.10 * np.abs(np.sin(ang))) * min(1.0, 1.1 / self.collar)) * k
        w0 = rings[-1]
        for u in self.UP:
            if u == 0.0:
                r = w0 * [1, 1, 0.965] + [0.0, 0.012, 0]
                r[:, 0] = length * 0.5 + (w0[:, 0] - length * 0.5) * 0.985
                rings.append(r)
                continue
            # Up the wall first, then in over the foot; the toe box low and
            # round.
            toe = smoothstep(-0.2, 0.9, np.cos(ang))
            rise = (1 - (1 - u) ** 2.1) * (1 - toe) + toe * (0.46 * (1 - (1 - min(u / 0.36, 1)) ** 2.5) + 0.54 * u ** 1.6)
            go = u ** 1.15 * (1 - toe) + toe * u ** 1.22
            swell = 0.035 * k * np.sin(np.pi * u) * (1 - toe)
            p = np.stack([
                w0[:, 0] * 0.985 + length * 0.0075 + (cx - w0[:, 0]) * go,
                w0[:, 1] + (cy - w0[:, 1]) * rise,
                w0[:, 2] * 0.965 + (cz - w0[:, 2] * 0.965) * go + np.sign(np.sin(ang)) * swell * np.abs(np.sin(ang)),
            ], 1)
            rings.append(p)
        last = rings[-1]
        c = np.array([ax + 0.10 * k, 0, 0])
        rings.append((last - c) * [0.80, 1, 0.80] + c - [0, 0.22 * k, 0])
        rings.append(rings[0])
        pts = list(np.concatenate(rings))
        # Laces lie across the instep, between the toe box and the collar.
        first = len(self.WALL)
        up = np.array(rings[first : first + len(self.UP)])
        for l in range(self.laces):
            u = 0.40 + 0.50 * l / max(self.laces - 1, 1)
            for edge in (-0.028, 0.028):
                for a in (-0.42, -0.15, 0.15, 0.42):
                    pts.append(self._on(up, u + edge, a) + np.array([0.0, 0.022 * k, 0.0]))
        q = np.array(pts)
        return heel + np.outer(q[:, 0], fwd) + np.outer(q[:, 1], [0, 1.0, 0]) + np.outer(q[:, 2], out)

    def _on(self, up, u, a):
        i = np.clip(np.searchsorted(self.UP, u) - 1, 0, len(self.UP) - 2)
        f = (u - self.UP[i]) / (self.UP[i + 1] - self.UP[i])
        k = a / (2 * np.pi) * self.AROUND
        j = int(np.floor(k))
        g = k - j
        r = up[i] * (1 - f) + up[i + 1] * f
        return r[j % self.AROUND] * (1 - g) + r[(j + 1) % self.AROUND] * g

    def shape(self, s):
        p = np.concatenate([self.one(s, "L"), self.one(s, "R")])
        return p, self._normals(p)

    def _normals(self, p):
        # The wall, the upper, the lining and the laces each keep their own.
        n = np.zeros_like(p)
        for b in (INSIDE, 1, 0, 3):
            f = self.tris[self.band == b]
            m = mo.vertex_normals(p, f)
            u = np.unique(f)
            n[u] = np.where(np.linalg.norm(n[u], axis=1, keepdims=True) > 0.5, unit(n[u] + m[u]), m[u])
        return n


class Hat:
    """A shell over the skull that ends at a `line`, `high(p, far)` thick.
    (Hair under a hat is thin: hair.flat.)"""

    def __init__(self, kit, name, faces, line, high, evens=30, turned=0.0, tall=None):
        self.shell = Shell(kit, name, line, high, faces, evens, turned, tall)
        self.kit, self.name = kit, name
        self.tris, self.band, self.w = self.shell.tris, self.shell.band, self.shell.w
        q = self.shell.shape(kit.ref)[0]
        self.uv = np.stack([np.arctan2(q[:, 0], q[:, 2] - 0.42) * 0.095, -q[:, 1] * 0.1], 1)[self.tris]
        self.uv[..., 0] = self.uv[:, :1, 0] + (self.uv[..., 0] - self.uv[:, :1, 0] + 0.2985) % 0.597 - 0.2985

    def add(self, tris, uv, band, place, weight=None):
        """More of it: `place(s, q)` -> positions beside the shell's `q`."""
        n = len(self.w)
        first = getattr(self, "more", None)
        self.more = place
        assert first is None
        count = int(tris.max()) + 1 - n
        self.tris, self.uv, self.band = np.concatenate([self.tris, tris]), np.concatenate([self.uv, uv]), np.concatenate([self.band, band])
        w = np.zeros((count, self.w.shape[1]))
        w[:, rg.INDEX["head"]] = 1
        self.w = np.concatenate([self.w, w])

    def shape(self, s):
        q, _ = self.shell.shape(s)
        if hasattr(self, "more"):
            q = np.concatenate([q, self.more(s, q)])
        return q, mo.vertex_normals(q, self.tris)

    def rim(self, base):
        """The shell's lower edge from the front around, evenly (as shares of
        its vertices), and each point's angle."""
        loop = np.array(max(mo.loops(self.shell.tris), key=len))
        a = np.arctan2(base[loop, 0], base[loop, 2] - 0.42)
        i = int(np.argmin(np.abs(a)))
        loop = np.roll(loop, -i)
        a = np.arctan2(base[loop, 0], base[loop, 2] - 0.42) % (2 * np.pi)
        if a[len(a) // 4] > np.pi:
            loop = np.roll(loop[::-1], 1)
            a = np.arctan2(base[loop, 0], base[loop, 2] - 0.42) % (2 * np.pi)
        a[0] = 0.0
        return loop, np.maximum.accumulate(a)


class Brimmed(Hat):
    """A crown and a stiff edge that stands out from it (band 1), from the
    front to `side` degrees on either side: `out(g)` far at -1..1 of that and
    `bow(g)` lower at its edge. A visor goes ahead all along, a brim (`away`)
    out from the head."""

    def __init__(self, kit, name, faces, line, high, out, bow, side=66, across=18, rows=5, columns=7, away=False, thick=0.030, **k):
        super().__init__(kit, name, faces, line, high, **k)
        self.across, self.rows, self.out, self.bow, self.away, self.thick = across, rows, out, bow, away, thick
        loop, a = self.rim(self.shell.shape(kit.ref)[0])
        self.side = np.radians(side)
        at = np.linspace(-self.side, self.side, across) % (2 * np.pi)
        # On the edge at each angle.
        aa, ids = np.concatenate([a, [2 * np.pi]]), np.append(loop, loop[0])
        i = np.clip(np.searchsorted(aa, at, side="right") - 1, 0, len(loop) - 1)
        f = (at - aa[i]) / np.maximum(aa[i + 1] - aa[i], 1e-9)
        self.on = mo.Mix(np.stack([ids[i], ids[i + 1]], 1), np.stack([1 - f, f], 1))
        self.g = np.linspace(-1, 1, across)
        n, m = across, rows
        n0 = len(self.w)
        # The upper and the lower face, joined along the edge.
        t = []
        for r in range(2 * m - 1):
            for c in range(n - 1):
                x = n0 + r * n + c
                # (Above and below cut along the same diagonal, or they cross.)
                t += [[x, x + 1, x + n + 1], [x, x + n + 1, x + n]] if r < m else [[x, x + 1, x + n], [x + 1, x + n + 1, x + n]]
        t = np.array(t)
        self.add(t, np.zeros((len(t), 3, 2)), np.full(len(t), 1), self._brim)
        q = self.shape(kit.ref)[0]
        # (Its upper face looks up where it goes ahead.)
        front = (n - 1) // 2 * 2
        up = np.cross(q[t[:, 1]] - q[t[:, 0]], q[t[:, 2]] - q[t[:, 0]])[front : front + 2, 1].sum()
        if up < 0:
            self.tris[-len(t):] = t[:, ::-1]
        self.uv[-len(t):] = (q[self.tris[-len(t):]][..., [0, 2]] * 0.1)
        # The near level's: over it, its edge and under it, each in one. (A
        # sheet as thin as this crossed itself when it was thinned.)
        cols, t = np.linspace(0, n - 1, columns).round().astype(int), []
        for a, b, cut in ((0, m - 1, ([0, 1, 2], [0, 2, 3])), (m - 1, m, ([0, 1, 2], [0, 2, 3])), (m, 2 * m - 1, ([0, 1, 3], [1, 2, 3]))):
            for c, d in zip(cols, cols[1:]):
                x = n0 + np.array([a * n + c, a * n + d, b * n + d, b * n + c])
                t += [x[i] for i in cut]
        t = np.array(t)[:, :: 1 if up >= 0 else -1]
        self.near_faces = ((1,), t, q[t][..., [0, 2]] * 0.1, np.full(len(t), 1))

    def _brim(self, s, q):
        e = self.on(q)
        k = s.k ** 0.5
        g = self.g[:, None]
        ahead = np.array([[0, 0, 1.0]])
        if self.away:
            ahead = np.stack([np.sin(self.g * self.side), np.zeros(len(self.g)), np.cos(self.g * self.side)], 1)
        # Level on the reference, and nodding with the head of whoever stoops.
        axis = lambda x: unit(x.h("head") - x.h("neck"))
        w, c = np.cross(axis(self.kit.ref), axis(s)), axis(self.kit.ref) @ axis(s)
        ahead = ahead + np.cross(w, ahead) + np.cross(w, np.cross(w, ahead)) / (1 + c)
        rows = []
        for top in (True, False):
            for r in range(self.rows):
                f = r / (self.rows - 1) if top else 1 - r / (self.rows - 1)
                low = np.array([0, 1.0, 0]) * ((-self.bow(np.abs(g)) * f + (0.0 if top else -self.thick)) * k)
                rows.append(e + ahead * (self.out(np.abs(g)) * f * k) + low - (0 if self.away else np.array([[0.10, 0, 0]]) * g * f * k * 0.3))
        return np.concatenate(rows)


def cap(kit, faces):
    """A baseball cap: a round crown and a curved visor, further out in the
    middle, steeper to the sides and gone into the edge where it ends."""
    crown = kit.ref.v[kit.rig.crown, 1]
    high = lambda p, far: 0.045 + 0.10 * smoothstep(0.0, 0.5, far) * smoothstep(crown - 1.5, crown - 0.4, p[:, 1])
    return Brimmed(kit, "cap", faces, hair.CAP, high, lambda g: 0.72 * (1 - g**2.6) ** 0.55, lambda g: (0.13 + 0.25 * g**2) * (1 - g**2.6) ** 0.55)


def hardhat(kit, faces):
    """A site worker's helmet: a round shell well off the head, three ribs
    along the top, a gutter around it and a short peak."""
    crown = kit.ref.v[kit.rig.crown, 1]

    def high(p, far):
        top = smoothstep(crown - 0.95, crown - 0.45, p[:, 1])
        rib = lambda x: np.exp(-(((np.abs(p[:, 0]) - x) / 0.055) ** 2))
        return 0.155 + 0.085 * smoothstep(0.0, 0.6, far) + top * (0.050 * rib(0.0) + 0.036 * rib(0.26))

    return Brimmed(kit, "hardhat", faces, hair.HARDHAT, high, lambda g: 0.075 + 0.36 * smoothstep(0.42, 0.10, g), lambda g: 0.03 + 0.05 * smoothstep(0.42, 0.10, g), side=179.9, across=41, rows=3, columns=13, away=True, thick=0.035, evens=6)


def firehelmet(kit, faces):
    """A firefighter's: a high crown with a comb, a brim all around that runs
    down over the neck behind."""
    crown = kit.ref.v[kit.rig.crown, 1]

    def high(p, far):
        top = smoothstep(crown - 1.2, crown - 0.5, p[:, 1])
        return 0.17 + 0.13 * smoothstep(0.0, 0.6, far) + top * 0.085 * np.exp(-((p[:, 0] / 0.075) ** 2))

    return Brimmed(kit, "firehelmet", faces, hair.HARDHAT, high, lambda g: 0.30 - 0.06 * smoothstep(0.1, 0.45, g) + 0.52 * smoothstep(0.62, 0.95, g), lambda g: 0.05 + 0.04 * smoothstep(0.1, 0.4, g) + 0.26 * smoothstep(0.6, 0.95, g), side=179.9, across=41, rows=4, columns=13, away=True, thick=0.035, evens=6)


class Beanie(Hat):
    """A knit hat with a turned-up edge (band 1: a thicker ring of it)."""

    def __init__(self, kit, faces):
        crown = kit.ref.v[kit.rig.crown, 1]
        super().__init__(kit, "beanie", faces, hair.BEANIE, lambda p, far: 0.040 + 0.020 * smoothstep(0.0, 0.14, far) + 0.028 * smoothstep(0.46, 0.38, far), evens=8, turned=0.42, tall=lambda p: 0.17 * smoothstep(crown - 0.60, crown, p[:, 1]) ** 1.5)


class Glasses:
    """A frame before the eyes and over the ears; with dark lenses (band 1)
    if they are for the sun."""

    AROUND, SIDES = 20, 5
    ARMS = (0.25, 0.50, 0.72, 0.90)  # places along an arm

    def __init__(self, kit, name, lens):
        self.kit, self.name, self.lens = kit, name, lens
        v = kit.ref.v
        # The top of each ear, where the arms rest.
        self.ears = []
        for m in (1.0, -1.0):
            e = np.nonzero(kit.ear & (v[:, 0] * m > 0))[0]
            top = e[np.argsort(-(v[e, 1] + 0.6 * v[e, 2]))[:6]]
            self.ears.append(top)
        self.eyes = [np.unique(kit.src.quads[f"helper-{s}-eye"]) for s in "lr"]
        # What of the head they pass on the way there.
        skin = np.unique(kit.body_tris)
        skin = skin[~kit.ear[skin] & (np.abs(v[skin, 0]) > 0.45)]
        eye = [v[e].mean(0) for e in self.eyes]
        self.beside = []
        for m, top, e in zip((1.0, -1.0), self.ears, eye):
            on = skin[v[skin, 0] * m > 0]
            to, of = v[top].mean(0), e + [0, 0.12, 0.1]
            self.beside.append([on[np.argsort(((v[on] - of - (to - of) * t)[:, 1:] ** 2).sum(1))[:3]] for t in self.ARMS])
        tris, band = [], []
        self.n = 0

        def tube(m, closed):
            at = self.n
            rows = m if closed else m - 1
            for i in range(rows):
                for k in range(self.SIDES):
                    a, b = at + i * self.SIDES + k, at + i * self.SIDES + (k + 1) % self.SIDES
                    c, d = at + (i + 1) % m * self.SIDES + (k + 1) % self.SIDES, at + (i + 1) % m * self.SIDES + k
                    tris.extend([[a, c, b], [a, d, c]])
                    band.extend([0, 0])
            self.n += m * self.SIDES

        for _ in range(2):
            tube(self.AROUND, True)
        tube(5, False)
        for _ in range(2):
            tube(len(self.ARMS) + 4, False)
        if lens:
            for _ in range(2):
                at = self.n
                for i in range(self.AROUND):
                    tris.append([at + self.AROUND, at + i, at + (i + 1) % self.AROUND])
                    band.append(1)
                self.n += self.AROUND + 1
        self.tris, self.band = np.array(tris), np.array(band)
        self.w = np.zeros((self.n, len(rg.BONES)))
        self.w[:, rg.INDEX["head"]] = 1
        q = self.shape(kit.ref)[0]
        # Lenses face ahead, tubes outward.
        if lens:
            f = self.tris[self.band == 1]
            if np.cross(q[f[:, 1]] - q[f[:, 0]], q[f[:, 2]] - q[f[:, 0]])[:, 2].sum() < 0:
                self.tris[self.band == 1] = f[:, ::-1]
        self.uv = np.stack([q[:, 0], q[:, 1]], 1)[self.tris] * 0.1
        # The near level's: flat ribbons for tubes, half the corners. (Thinned,
        # wire turned into blades across the lenses.)
        ring = self.AROUND * self.SIDES
        flat = [(i * ring + j * self.SIDES, i * ring + (j + 2) % self.AROUND * self.SIDES, 0, 2) for i in range(2) for j in range(0, self.AROUND, 2)]
        flat += [(2 * ring + a * self.SIDES, 2 * ring + b * self.SIDES, 0, 2) for a, b in ((0, 2), (2, 4))]
        flat += [(at + a * self.SIDES, at + b * self.SIDES, 1, 4) for at in (2 * ring + (5 + k * (len(self.ARMS) + 4)) * self.SIDES for k in range(2)) for a, b in ((0, 2), (2, 4), (4, 5))]
        t = [f for a, b, x, y in flat for f in ([a + x, b + x, b + y], [a + x, b + y, a + y])]
        band = [0] * len(t)
        if lens:
            fan = self.tris[self.band == 1]
            at = [int(fan[k * self.AROUND].max()) for k in range(2)]
            t += [[m, m - self.AROUND + j, m - self.AROUND + (j + 2) % self.AROUND] for m in at for j in range(0, self.AROUND, 2)]
            band += [1] * self.AROUND
        t = np.array(t)
        self.near_faces = ((0, 1), t, np.stack([q[:, 0], q[:, 1]], 1)[t] * 0.1, np.array(band))

    def shape(self, s):
        c = np.array([s.v[e].mean(0) for e in self.eyes])
        k = s.k ** 0.5
        apart = np.linalg.norm(c[0] - c[1])
        w, h = 0.395 * apart, 0.285 * apart
        mid = c.mean(0)
        # In front of the lashes, leaning like the face, down a little.
        z = max(e[:, 2].max() for e in (s.v[i] for i in self.eyes)) + 0.115 * k
        ang = np.arange(self.AROUND) * 2 * np.pi / self.AROUND
        sq = lambda x, p: np.sign(x) * np.abs(x) ** p
        rims, out = [], []
        for i, m in enumerate((1.0, -1.0)):
            o = np.array([mid[0] + m * 0.53 * apart, mid[1] - 0.03 * k, z])
            ring = o + np.stack([sq(np.cos(ang), 0.78) * w, sq(np.sin(ang), 0.84) * h * (1 + 0.06 * (np.sin(ang) > 0)), -0.18 * (np.cos(ang) * m * 0.5 + 0.5) ** 2 * k * 0.55 + 0 * ang], 1)
            rims.append(ring)
            out.append(self._tube(ring, 0.014 * k, True))
        a, b = rims[0][np.argmin(rims[0][:, 0])], rims[1][np.argmax(rims[1][:, 0])]
        f = np.linspace(0, 1, 5)[:, None]
        bridge = a * (1 - f) + b * f + [0, 0.05 * k, 0.02 * k] * (4 * f * (1 - f)) + [0, 0.03 * k, 0]
        out.append(self._tube(bridge, 0.013 * k, False))
        for i, m in enumerate((1.0, -1.0)):
            hinge = rims[i][np.argmax(rims[i][:, 0] * m)] + [0, 0.08 * k, 0]
            ear = s.v[self.ears[i]].mean(0) + [m * 0.05 * k, 0.03 * k, 0.0]
            # Straight back from the hinge to the top of the ear, a little off
            # the head on the way, over the ear and down behind it.
            pts = [hinge]
            for t, on in zip(self.ARMS, self.beside[i]):
                q = hinge * (1 - t) + ear * t
                q[0] = m * max(q[0] * m, (s.v[on, 0] * m).max() + 0.028 * k)
                pts.append(q)
            pts = np.array(pts + [ear, ear + np.array([m * -0.03, -0.03, -0.15]) * k, ear + np.array([m * -0.05, -0.20, -0.28]) * k])
            out.append(self._tube(pts, 0.012 * k, False))
        if self.lens:
            for r in rims:
                out.append(np.concatenate([r, r.mean(0, keepdims=True) + [0, 0, 0.03 * k]]))
        q = np.concatenate(out)
        return q, mo.vertex_normals(q, self.tris) if hasattr(self, "tris") and len(self.tris) else q

    def _tube(self, pts, r, closed):
        n = len(pts)
        d = np.roll(pts, -1, 0) - np.roll(pts, 1, 0) if closed else np.gradient(pts, axis=0)
        d = unit(d)
        side = np.cross(d, [0, 0, 1.0])
        thin = np.linalg.norm(side, axis=1) < 0.2
        side[thin] = np.cross(d[thin], [0, 1.0, 0])
        side = unit(side)
        up = np.cross(side, d)
        a = np.arange(self.SIDES) * 2 * np.pi / self.SIDES
        return (pts[:, None] + (side[:, None] * np.cos(a)[None, :, None] + up[:, None] * np.sin(a)[None, :, None]) * r).reshape(n * self.SIDES, 3)


def lips(kit, p):
    """How much of each point is lips (0 to 1), by the lip line on the
    reference: a bow above, a bowl below, up to the corners of the mouth."""
    q = p - kit.mouth - [0, 0.05, 0]
    x = np.abs(q[:, 0]) / 0.236
    up = 0.102 * (1 - x**1.9) - 0.014 * np.exp(-((q[:, 0] / 0.035) ** 2))
    down = -0.138 * (1 - x**2.3)
    f = np.minimum(up - q[:, 1], q[:, 1] - down)
    return np.where((x < 1.05) & (q[:, 2] > -0.5), smoothstep(-0.012, 0.012, f), 0.0)
