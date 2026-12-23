"""[r45-people] The far level of a head and its hair, built instead of thinned:
at some forty triangles thinning leaves wedges, while a few rings around the
skull keep a chin, a brow and a round crown.

Every corner is a place on the part's own surface, written as shares of the
part's vertices, so it is there on every body the part is made for."""

import numpy as np

import meshops as mo
from cuts import INSIDE, unit


class Rings:
    def __init__(self, p, tris):
        self.p, self.t = p, tris
        self.rows, self.rings = [], []

    def _row(self, ids, shares):
        r = np.zeros(len(self.p))
        np.add.at(r, ids, shares)
        return r

    def hit(self, o, d):
        """Where a ray from inside leaves the surface for good."""
        p, t = self.p, self.t
        a, e1, e2 = p[t[:, 0]], p[t[:, 1]] - p[t[:, 0]], p[t[:, 2]] - p[t[:, 0]]
        h = np.cross(d, e2)
        det = (e1 * h).sum(1)
        inv = 1 / np.where(np.abs(det) > 1e-12, det, 1e-12)
        s = o - a
        u = (s * h).sum(1) * inv
        q = np.cross(s, e1)
        v = (q @ d) * inv
        far = np.where((u > -1e-6) & (v > -1e-6) & (u + v < 1 + 1e-6), (e2 * q).sum(1) * inv, -1)
        i = int(np.argmax(far))
        if far[i] <= 0:
            raise ValueError(f"nothing along {d} from {o}")
        return self._row(t[i], [1 - u[i] - v[i], u[i], v[i]])

    def ring(self, spots, swell=1.0):
        """Corners at (angle from the front, height) seen from the axis
        `z(y)`; swelled, as straight sides cut inside a round."""
        rows = [self.hit(np.array([0.0, y, z]), np.array([np.sin(np.radians(a)), 0.0, np.cos(np.radians(a))])) for a, y, z in spots]
        self._add([s[0] for s in spots], rows, swell)

    def rim(self, angles, z, swell=1.0):
        """Corners on the part's widest edge."""
        loop = max(mo.loops(self.t), key=lambda l: np.ptp(self.p[l], 0).max())
        q = self.p[loop]
        a = np.degrees(np.arctan2(q[:, 0], q[:, 2] - z))
        rows = []
        for w in angles:
            d = (a - w + 180) % 360 - 180
            n = np.roll(d, -1)
            # The edge that crosses this angle, not the one behind it.
            i = np.nonzero((d * n <= 0) & (np.abs(d - n) < 180) & (d != n))[0][0]
            f = d[i] / (d[i] - n[i])
            rows.append(self._row([loop[i], loop[(i + 1) % len(loop)]], [1 - f, f]))
        self._add(angles, rows, swell)

    def tip(self, row):
        self._add([0], [row], 1.0)

    def _add(self, angles, rows, swell):
        rows = np.array(rows)
        # The front and the back stay where they are: chin and brow.
        k = np.array([swell if a % 180 else 1.0 for a in angles])[:, None]
        rows = rows.mean(0) * (1 - k) + rows * k
        at = sum(len(r) for r in self.rows)
        self.rows.append(rows)
        self.rings.append([(a % 360, at + i) for i, a in enumerate(angles)])

    def done(self):
        """(shares of the part's vertices for each corner, faces)."""
        m = np.concatenate(self.rows)
        p = m @ self.p
        t = []
        for lo, hi in zip(self.rings, self.rings[1:]):
            lo, hi = sorted(lo), sorted(hi)
            i = j = 0
            # Around both, always on with the one that is behind.
            while i < len(lo) or j < len(hi):
                a, b = lo[i % len(lo)][1], hi[j % len(hi)][1]
                step = lambda r, n: r[(n + 1) % len(r)][0] + 360 * ((n + 1) // len(r)) if n < len(r) else 1e9
                if len(hi) > 1 and (step(hi, j) < step(lo, i)):
                    t.append([a, hi[(j + 1) % len(hi)][1], b])
                    j += 1
                elif i < len(lo):
                    t.append([a, lo[(i + 1) % len(lo)][1], b])
                    i += 1
                else:
                    break
        t = np.array(t)
        n = np.cross(p[t[:, 1]] - p[t[:, 0]], p[t[:, 2]] - p[t[:, 0]])
        out = ((p[t].mean(1) - p.mean(0)) * [1, 0, 1] * n).sum(1)
        t[out < 0] = t[out < 0][:, ::-1]
        return m, t


def head(part, ref):
    """Neck, jaw, brow, the top of the skull, the crown."""
    r = Rings(part.mix(ref.v), part.tris[part.band < INSIDE])
    five, six = (0, 72, 144, 216, 288), (0, 60, 120, 180, 240, 300)
    r.rim(five, 0.30, 1.06)
    r.ring([(a, y, 0.33) for a, y in zip(five, (6.19, 6.24, 6.50, 6.50, 6.24))], 1.06)
    r.ring([(a, y, 0.50) for a, y in zip(six, (6.38, 6.52, 6.74, 6.90, 6.74, 6.52))], 1.06)
    r.ring([(a, y, 0.45) for a, y in zip(six, (7.52, 7.56, 7.62, 7.66, 7.62, 7.56))], 1.08)
    r.ring([(a, 8.10, 0.40) for a in (0, 90, 180, 270)], 1.04)
    r.tip(r.hit(np.array([0, 7.5, 0.42]), np.array([0, 1.0, 0])))
    return r.done()


def hair(part, ref):
    """The hairline, the fullest part, the top."""
    p = part.shape(ref)[0]
    r = Rings(p, part.tris)
    six = (0, 60, 120, 180, 240, 300)
    r.rim(six, 0.45, 1.09)
    up = [np.array([np.sin(np.radians(a)) * 0.68, 0.73, np.cos(np.radians(a)) * 0.68]) for a in six]
    r._add(six, [r.hit(np.array([0, 7.45, 0.42]), unit(d)) for d in up], 1.05)
    r.tip(r.hit(np.array([0, 7.5, 0.42]), np.array([0, 1.0, 0])))
    return r.done()
