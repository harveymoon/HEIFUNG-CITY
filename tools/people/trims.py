"""[r45-people] What is sewn onto a cut: collars, lapels, a hood lying on the
back, a tie. Each is a strip with a cross-section of its own that runs along a
path on the cloth, so it follows every body as the cloth under it does."""

import numpy as np

import meshops as mo
from cuts import INSIDE, smoothstep, unit


class Trim:
    """Vertices beside a cut's own: `place(shape, q, nq)` puts them where they
    go once the cut lies on a body (`q`, `nq`: its cloth and the way it faces)."""

    def __init__(self, tris, uv, band, w, place, care=3.0):
        self.tris, self.uv, self.band, self.w, self.place = tris, uv, band, w, place
        self.care, self.tone = np.full(len(w), care), np.ones(len(w))


def neck(cut, base):
    """The border around the neck, starting in front and going to the person's
    left: vertex ids and their angles around it (0 in front, to 2 pi)."""
    loop = max((last for _, last, _, _ in cut.turn if cut.part[last[0]] == 0), key=lambda l: base[l, 1].mean())
    p = base[loop]
    # (Around the neck itself: a V reaches far down the front of it.)
    c = cut.kit.ref.h("neck") + [0, 0, 0.10]
    a = np.arctan2(p[:, 0] - c[0], p[:, 2] - c[2]) % (2 * np.pi)
    if np.sum((np.roll(a, -1) - a + np.pi) % (2 * np.pi) - np.pi) < 0:
        loop, a = loop[::-1], a[::-1]
    i = int(np.argmin(np.minimum(a, 2 * np.pi - a) - 0.5 * (p[:, 1] < p[:, 1].min() + 1e-6)))
    loop, a = np.roll(loop, -i), np.roll(a, -i)
    return loop, a


def evenly(ids, base, m, closed=False):
    """`m` points evenly along a line of vertices: shares of them, and how far
    along each is (0 to 1)."""
    if closed:
        ids = np.append(ids, ids[0])
    d = np.concatenate([[0.0], np.cumsum(np.linalg.norm(np.diff(base[ids], axis=0), axis=1))])
    at = np.linspace(0, d[-1], m, endpoint=not closed)
    i = np.clip(np.searchsorted(d, at, side="right") - 1, 0, len(ids) - 2)
    f = (at - d[i]) / np.maximum(d[i + 1] - d[i], 1e-9)
    return mo.Mix(np.stack([ids[i], ids[i + 1]], 1), np.stack([1 - f, f], 1)), at / d[-1]


def down_front(cut, base, x, top, bottom, m):
    """`m` points down the front of the cloth at `x`, between two heights over
    the hips: shares of its vertices."""
    p, t = base[: cut.n1], cut.cloth
    a, b, c = p[t[:, 0]], p[t[:, 1]], p[t[:, 2]]
    idx, w = [], []
    for y in np.linspace(top, bottom, m) + cut.kit.hip:
        # Where the line along z through (x, y) meets each face.
        d = (b[:, 1] - c[:, 1]) * (a[:, 0] - c[:, 0]) + (c[:, 0] - b[:, 0]) * (a[:, 1] - c[:, 1])
        d = np.where(np.abs(d) < 1e-12, 1e-12, d)
        u = ((b[:, 1] - c[:, 1]) * (x - c[:, 0]) + (c[:, 0] - b[:, 0]) * (y - c[:, 1])) / d
        v = ((c[:, 1] - a[:, 1]) * (x - c[:, 0]) + (a[:, 0] - c[:, 0]) * (y - c[:, 1])) / d
        on = (u > -1e-6) & (v > -1e-6) & (u + v < 1 + 1e-6)
        z = np.where(on, u * a[:, 2] + v * b[:, 2] + (1 - u - v) * c[:, 2], -99)
        i = int(np.argmax(z))
        idx.append(t[i])
        w.append([u[i], v[i], 1 - u[i] - v[i]])
    return mo.Mix(np.array(idx), np.array(w))


def strip(cut, base, path, section, side, band, inner, closed=False, chart=5.5, over=None, rim=None):
    """A closed tube along `path` (shares of the cut's vertices). `section`: (M,
    K, 3) for its M points: how far each of the K corners of the section there
    is along `side(s, p, n)` (away from the edge the path is), out of the
    cloth, and up the neck. `inner`: its sides (from that corner to the next)
    that face the wearer or lie on the cloth: its lining, which goes when it
    does.
    `over`: (edge, under, middle, least): its corners at the outer edge, on
    the underside there and halfway to it stay `least` over the cloth.
    `rim`: the corner that is its outer edge, 10 cm down in cloth coordinates
    whatever the trim is, so the shader finds where to stitch."""
    M, K, _ = section.shape
    rows = M if closed else M - 1
    i, k = np.meshgrid(np.arange(rows), np.arange(K), indexing="ij")
    i, k = i.ravel(), k.ravel()
    at = lambda i, k: (i % M) * K + k % K
    tris = np.concatenate([np.stack([at(i, k), at(i, k + 1), at(i + 1, k + 1)], 1), np.stack([at(i, k), at(i + 1, k + 1), at(i + 1, k)], 1)])
    bands = np.tile(np.where(np.isin(k, inner), INSIDE + band, band), 2)
    if not closed:
        for e, o in ((0, 1), (M - 1, -1)):
            cap = np.array([[at(e, 0), at(e, j + 1), at(e, j)][::o] for j in range(1, K - 1)])
            tris, bands = np.concatenate([tris, cap]), np.concatenate([bands, np.full(len(cap), band)])

    def place(s, q, nq):
        p, n = path(q[: cut.n1]), unit(path(nq))
        axis = unit(s.h("head") - s.h("neck"))
        a = side(s, p, n)
        x = p[:, None] + (section[..., :1] * a[:, None] + section[..., 1:2] * n[:, None] + section[..., 2:] * axis) * s.k
        if over:
            edge, under, middle, least = over

            def lift(k):
                near = ((x[:, k, None] - q[None, : cut.n1]) ** 2).sum(2).argmin(1)
                high = ((x[:, k] - q[near]) * nq[near]).sum(1)
                return nq[near] * np.maximum(least * s.k - high, 0)[:, None]

            up = lift(edge)
            x[:, [edge, under]] += up[:, None]
            x[:, middle] += 0.5 * up
            x[:, middle] += lift(middle)
        return x.reshape(-1, 3)

    p = place(cut.kit.ref, base, mo.vertex_normals(base[: cut.n1], cut.cloth))
    # Inside out? A closed thing has a volume with a sign.
    if (np.cross(p[tris[:, 0]], p[tris[:, 1]]) * p[tris[:, 2]]).sum() < 0:
        tris = tris[:, ::-1]
    # Cloth coordinates: along the path, and around the section.
    q = p.reshape(M, K, 3)
    u = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(q.mean(1), axis=0), axis=1))])
    v = np.concatenate([np.zeros((M, 1)), np.cumsum(np.linalg.norm(np.diff(q, axis=1), axis=2), 1)], 1).mean(0)
    if rim is not None:
        v = v - v[rim] + 1.0
    grid = np.stack(np.meshgrid(u, v, indexing="ij"), 2).reshape(-1, 2) * 0.1
    uv = grid[tris]
    uv[..., 0] += chart - 0.05 * u.max()
    w = path(cut.w[: cut.n1])
    w = np.repeat(w / w.sum(1, keepdims=True), K, 0)
    return Trim(tris, uv, bands, w, place)


def _neck_side(s, p, n):
    """Along the cloth, away from the neck."""
    axis = unit(s.h("head") - s.h("neck"))
    out = p - s.h("neck") - np.array([0, 0, 0.10]) * s.k
    out = unit(out - np.outer(out @ axis, axis))
    # Out over the shoulder and down the back. (By the way out alone, a collar
    # turned up wherever the cloth behind the neck faced down a little.)
    a = out - axis
    return unit(a - n * (a * n).sum(1, keepdims=True))


def _spread(a, gap, much):
    """`_neck_side`, but the two points of a collar turned apart by `much` in
    front (`a`: each point's angle around the neck, 0 in front)."""
    from_front = np.minimum(a, 2 * np.pi - a) - gap
    turn = much * np.exp(-((from_front / 0.60) ** 2)) * np.where(a < np.pi, 1.0, -1.0)

    def side(s, p, n):
        down = _neck_side(s, p, n)
        t = np.cross(unit(s.h("head") - s.h("neck")), down)
        t = unit(t - n * (t * n).sum(1, keepdims=True))
        return down * np.cos(turn)[:, None] + t * np.sin(turn)[:, None]

    return side


def shirt_collar(cut, base, stand=0.23, fall=0.17, tip=0.60, gap=0.10, hug=(0.07, 0.28, 0.17), spread=0.62, over=0.025, band=5, m=26):
    """A turned-down collar with two points, open a little at the throat.
    `hug`: how far its stand leans to the neck, in front, beside it and behind;
    `over`: how far its points lie over the cloth."""
    loop, a = neck(cut, base)
    keep = (a > gap) & (a < 2 * np.pi - gap)
    path, t = evenly(loop[keep], base, m)
    a = np.interp(t, np.linspace(0, 1, keep.sum()), a[keep])
    from_front = np.minimum(a, 2 * np.pi - a) - gap
    front = np.exp(-((from_front / 0.42) ** 2))
    f = fall + (tip - fall) * np.exp(-((from_front / 0.62) ** 2))
    # (Higher behind, where the border is lower: its upper edge runs level.)
    st = stand * (1 - 0.35 * front) + 0.12 * smoothstep(1.6, 2.7, np.minimum(a, 2 * np.pi - a))
    o = np.ones(m)
    # The stand follows the neck in, the fall lies close over it and its
    # points on the chest.
    lean = -np.interp(from_front, [0.0, 0.9, 1.9, 3.0], [hug[0], hug[1], hug[1], hug[2]])
    sec = np.stack([
        np.stack([0 * o, 0.012 * o, 0 * o], 1), np.stack([lean, 0.02 * o, st], 1),
        np.stack([lean + 0.030, 0.034 * o, st + 0.03], 1), np.stack([lean * 0.75 + 0.075, 0.055 * o, st * 0.72], 1),
        np.stack([0.5 * (f + lean * 0.75 + 0.075), 0.074 + 1.5 * over * front, st * 0.35], 1),
        np.stack([f, 0.052 + over * front, 0.0 * st], 1), np.stack([f - 0.03, 0.028 + over * front, -0.02 * o], 1),
        np.stack([lean * 0.4 + 0.030, 0.022 * o, st * 0.4], 1),
    ], 1)
    return strip(cut, base, path, sec, _spread(a, gap, spread), band, (0, 6, 7), over=(5, 6, 4, 0.05), rim=5)


def stand_collar(cut, base, high=0.42, thick=0.045, gap=0.05, band=5, m=28, lean=0.05):
    """A collar that stands up around the neck, closed or open in front."""
    loop, a = neck(cut, base)
    keep = (a > gap) & (a < 2 * np.pi - gap)
    path, t = evenly(loop[keep], base, m)
    a = np.interp(t, np.linspace(0, 1, keep.sum()), a[keep])
    h = high * (0.82 + 0.18 * np.cos(a + np.pi) ** 2 * (np.abs(a - np.pi) < 1.6))
    o = np.ones(m)
    sec = np.stack([
        np.stack([0 * o, 0.01 * o, 0 * o], 1), np.stack([lean * o, 0.02 * o, h], 1),
        np.stack([lean * o + thick, 0.03 * o, h + 0.02], 1), np.stack([lean * 1.2 * o + thick * 1.6, 0.03 * o, h * 0.5], 1),
        np.stack([thick * 2.2 * o, 0.035 * o, 0.0 * o], 1), np.stack([thick * 1.2 * o, 0.005 * o, 0.0 * o], 1),
    ], 1)
    return strip(cut, base, path, sec, _neck_side, band, (0, 4, 5), rim=2)


def lapels(cut, base, bottom, notch, wide=0.82, band=5, m=14):
    """The two turned-back edges of an open front: from `bottom` up to the
    notch (heights over the hips), `wide` just below it."""
    out = []
    y0, y1 = cut.kit.hip + bottom, cut.kit.hip + notch
    loop, _ = neck(cut, base)
    p = base[loop]
    for s in (1.0, -1.0):
        on = np.nonzero((p[:, 0] * s > 0) & (p[:, 1] > y0 + 0.02) & (p[:, 1] < y1) & (p[:, 2] > 0.2))[0]
        ids = loop[on[np.argsort(p[on, 1])]]
        path, t = evenly(ids, base, m)
        w = wide * np.interp(t, [0, 0.08, 0.86, 0.95, 1.0], [0.10, 0.22, 1.0, 1.05, 0.96])
        lift = np.interp(t, [0, 0.12, 0.6, 1.0], [0.01, 0.045, 0.075, 0.09])
        o = np.ones(m)
        sec = np.stack([
            np.stack([-0.01 * o, 0.02 * o, 0 * o], 1), np.stack([0.01 * o, lift + 0.02, 0 * o], 1),
            np.stack([w * 0.5, lift + 0.035, 0 * o], 1), np.stack([w, lift * 0.45 + 0.02, 0 * o], 1),
            np.stack([w - 0.03, 0.01 * o, 0 * o], 1), np.stack([w * 0.4, 0.012 * o, 0 * o], 1),
        ], 1)

        def side(sh, q, n, s=s):
            # Square to the whole edge, not to each bit of it.
            a = np.cross(n, unit(q[-1] - q[0]))
            return unit(a * np.sign(a[:, :1] * s + 1e-9))

        out.append(strip(cut, base, path, sec, side, band, (4, 5), chart=6.5 if s > 0 else 7.5, rim=3))
    return out


def coat_collar(cut, base, notch, stand=0.34, fall=0.62, front=0.70, band=5, m=26):
    """The collar of a jacket: from one notch around the neck to the other,
    standing at the back and lying down toward the lapels."""
    loop, a = neck(cut, base)
    p = base[loop]
    keep = ~((p[:, 1] < cut.kit.hip + notch - 0.02) & (p[:, 2] > 0.1))
    path, t = evenly(loop[keep], base, m)
    a = np.interp(t, np.linspace(0, 1, keep.sum()), a[keep])
    back = np.exp(-(((a - np.pi) / 1.35) ** 4))
    st = stand * (0.30 + 0.70 * back)
    f = (fall * back + front * (1 - back)) * np.interp(t, [0, 0.05, 0.95, 1], [0.80, 1.0, 1.0, 0.80])
    o = np.ones(m)
    sec = np.stack([
        np.stack([-0.01 * o, 0.012 * o, 0 * o], 1), np.stack([-0.01 * o, 0.03 * o, st], 1),
        np.stack([0.05 * o, 0.07 * o, st + 0.05], 1), np.stack([0.20 * o, 0.13 * o, st * 0.75], 1),
        np.stack([f, 0.085 * o, 0.0 * o], 1), np.stack([f - 0.03, 0.04 * o, -0.01 * o], 1),
        np.stack([0.10 * o, 0.04 * o, st * 0.4], 1),
    ], 1)
    return strip(cut, base, path, sec, _neck_side, band, (0, 5, 6), over=(4, 5, 3, 0.07), rim=4)


HOOD_DOWN = 6  # its band


def hood_down(cut, base, band=HOOD_DOWN, m=30, big=1.0):
    """A hood lying on the back and the shoulders, open to the front."""
    loop, a = neck(cut, base)
    path, t = evenly(loop, base, m, closed=True)
    a = np.interp(t, np.linspace(0, 1, len(loop), endpoint=False), a)
    b = 0.5 - 0.5 * np.cos(a)  # 0 in front, 1 behind
    h = (0.13 + 0.87 * b ** 1.3) * big
    o = np.ones(m)
    sec = np.stack([
        np.stack([0.0 * o, 0.01 * o, 0.0 * o], 1), np.stack([0.02 * o, 0.05 * o, 0.26 * h + 0.08], 1),
        np.stack([0.16 * h + 0.05, 0.12 * h + 0.04, 0.34 * h + 0.09], 1), np.stack([0.42 * h + 0.08, 0.26 * h + 0.05, 0.20 * h + 0.03], 1),
        np.stack([0.95 * h + 0.10, 0.30 * h + 0.03, -0.02 * o], 1), np.stack([1.28 * h + 0.12, 0.14 * h + 0.02, -0.04 * o], 1),
        np.stack([1.15 * h + 0.08, 0.02 * o, 0.0 * o], 1), np.stack([0.30 * h + 0.05, 0.02 * o, 0.0 * o], 1),
    ], 1)
    return strip(cut, base, path, sec, _neck_side, band, (0, 6, 7), closed=True)


def tie(cut, base, bottom, band=7, m=14):
    """A tie down the middle of a shirt: its knot at the throat, and a blade
    that widens."""
    loop, _ = neck(cut, base)
    path = down_front(cut, base, 0.0, base[loop[0], 1] - cut.kit.hip - 0.03, bottom, m)
    t = np.linspace(0, 1, m)
    w = np.interp(t, [0, 0.055, 0.075, 0.12, 0.92, 0.985, 1.0], [0.17, 0.145, 0.10, 0.12, 0.33, 0.36, 0.05])
    high = np.interp(t, [0, 0.055, 0.08, 1.0], [0.13, 0.11, 0.045, 0.035])
    o = np.ones(m)
    sec = np.stack([
        np.stack([-w, 0.012 * o, 0 * o], 1), np.stack([-w * 0.9, high * 0.75 + 0.01, 0 * o], 1), np.stack([0 * o, high + 0.02, 0 * o], 1),
        np.stack([w * 0.9, high * 0.75 + 0.01, 0 * o], 1), np.stack([w, 0.012 * o, 0 * o], 1), np.stack([0 * o, 0.005 * o, 0 * o], 1),
    ], 1)
    side = lambda s, p, n: unit(np.cross(np.gradient(p, axis=0), n) * -1.0)
    return strip(cut, base, path, sec, side, band, (4, 5), chart=8.5)
