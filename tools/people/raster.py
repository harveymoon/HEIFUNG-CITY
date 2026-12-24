"""[r45-people] A small z-buffer in numpy: which faces can be seen (people.py
drops the rest) and the preview sheets (preview.py)."""

import numpy as np


def fragments(xy, z, w, h):
    """Every pixel each triangle covers: (pixel, depth, triangle, b1, b2).
    `xy` is (T, 3, 2) in pixels, y down; both windings are drawn."""
    a, b, c = xy[:, 0], xy[:, 1], xy[:, 2]
    area = (b[:, 0] - a[:, 0]) * (c[:, 1] - a[:, 1]) - (c[:, 0] - a[:, 0]) * (b[:, 1] - a[:, 1])
    lo = np.floor(xy.min(1)).astype(int)
    hi = np.ceil(xy.max(1)).astype(int)
    lo = np.maximum(lo, 0)
    hi = np.minimum(hi, [w, h])
    size = (hi - lo).max(1)
    ok = (np.abs(area) > 1e-9) & (hi > lo).all(1)
    out = []
    s0 = 0
    s1 = 2
    while ok.any() and s0 < max(w, h):
        t = np.nonzero(ok & (size > s0) & (size <= s1))[0]
        for part in np.array_split(t, max(1, len(t) * s1 * s1 // 4_000_000)):
            if len(part) == 0:
                continue
            oy, ox = np.mgrid[0:s1, 0:s1]
            px = lo[part, 0][:, None] + ox.ravel()[None]
            py = lo[part, 1][:, None] + oy.ravel()[None]
            x, y = px + 0.5, py + 0.5
            A, B, C, ar = a[part], b[part], c[part], area[part][:, None]
            b1 = ((x - A[:, :1]) * (C[:, 1:] - A[:, 1:]) - (C[:, :1] - A[:, :1]) * (y - A[:, 1:])) / ar
            b2 = ((B[:, :1] - A[:, :1]) * (y - A[:, 1:]) - (x - A[:, :1]) * (B[:, 1:] - A[:, 1:])) / ar
            m = (b1 >= 0) & (b2 >= 0) & (b1 + b2 <= 1) & (px < hi[part, 0][:, None]) & (py < hi[part, 1][:, None])
            i, j = np.nonzero(m)
            tri = part[i]
            u, v = b1[i, j], b2[i, j]
            d = z[tri, 0] * (1 - u - v) + z[tri, 1] * u + z[tri, 2] * v
            out.append((py[i, j] * w + px[i, j], d, tri, u, v))
        s0, s1 = s1, s1 * 2
    if not out:
        e = np.zeros(0)
        return e.astype(int), e, e.astype(int), e, e
    return tuple(np.concatenate([o[k] for o in out]) for k in range(5))


def nearest(xy, z, w, h):
    """The triangle seen at each pixel (-1: none), its barycentrics and depth;
    greater z is nearer."""
    pix, d, tri, u, v = fragments(xy, z, w, h)
    order = np.argsort(d, kind="stable")
    id_, bu, bv, dd = np.full(w * h, -1), np.zeros(w * h), np.zeros(w * h), np.full(w * h, -np.inf)
    p = pix[order]
    id_[p], bu[p], bv[p], dd[p] = tri[order], u[order], v[order], d[order]
    return id_.reshape(h, w), bu.reshape(h, w), bv.reshape(h, w), dd.reshape(h, w)


def directions(n):
    """`n` directions spread evenly over the sphere."""
    i = np.arange(n) + 0.5
    y = 1 - 2 * i / n
    r = np.sqrt(np.maximum(0, 1 - y * y))
    a = i * np.pi * (3 - np.sqrt(5))
    return np.stack([np.cos(a) * r, y, np.sin(a) * r], 1)


def basis(d):
    up = np.array([0.0, 1.0, 0.0]) if abs(d[1]) < 0.95 else np.array([1.0, 0.0, 0.0])
    r = np.cross(up, d)
    r /= np.linalg.norm(r)
    return np.stack([r, np.cross(d, r), d])


def seen_from(verts, tris, dirs, res):
    """How often each face is seen from outside, over `dirs`, front side only
    (share of the directions it faces), at `res` pixels to the unit."""
    seen = np.zeros(len(tris))
    faced = np.zeros(len(tris))
    n = np.cross(verts[tris[:, 1]] - verts[tris[:, 0]], verts[tris[:, 2]] - verts[tris[:, 0]])
    for d in dirs:
        b = basis(d)
        p = verts @ b.T
        lo = p[:, :2].min(0)
        wh = np.ceil((p[:, :2].max(0) - lo) * res).astype(int) + 2
        xy = (p[:, :2] - lo) * res + 1
        t, _, _, _ = nearest(xy[tris], p[:, 2][tris], int(wh[0]), int(wh[1]))
        ids = np.unique(t[t >= 0])
        front = (n @ d) > 0
        faced += front
        seen[ids[front[ids]]] += 1
    return seen / np.maximum(faced, 1)


def open_sky(verts, normals, tris, solid, dirs, res, bias=0.05):
    """How much of what each vertex faces is open (0 to 1), by a depth picture
    from each of `dirs` of the `solid` faces (loose hair shades nothing).
    Asked of every face around it, a little way in; where they differ (the
    edge of a collar) the open ones count for more: the shade under an edge
    stays under it."""
    corner = verts[tris]
    face = np.cross(corner[:, 1] - corner[:, 0], corner[:, 2] - corner[:, 0])
    size = np.linalg.norm(face, axis=1, keepdims=True)
    face = face / np.maximum(size, 1e-12)
    at = (corner + 0.25 * (corner.mean(1, keepdims=True) - corner)).reshape(-1, 3)
    face, n = np.repeat(face, 3, 0), normals[tris].reshape(-1, 3)
    # (A card of hair goes by the normals it was given.)
    way = np.where(((face * n).sum(1) > 0.25)[:, None], face, 0) + 0.5 * n
    got, full = np.zeros(len(at)), np.zeros(len(at))
    for d in dirs:
        b = basis(d)
        p, a = verts @ b.T, at @ b.T
        lo = p[:, :2].min(0)
        wh = np.ceil((p[:, :2].max(0) - lo) * res).astype(int) + 3
        _, _, _, z = nearest(((p[:, :2] - lo) * res + 1)[tris[solid]], p[:, 2][tris[solid]], int(wh[0]), int(wh[1]))
        i = np.floor((a[:, :2] - lo) * res + 1).astype(int)
        w = np.maximum(way @ d, 0)
        got += w * (a[:, 2] + bias >= z[i[:, 1], i[:, 0]])
        full += w
    return bright(got / np.maximum(full, 1e-9), np.repeat(size[:, 0], 3), tris.ravel(), len(verts))


def bright(x, w, to, n, more=3):
    """The mean of `x` by weights `w` over what goes `to` each of `n`, the
    greater ones counting for `more`."""
    w = w * (x + 0.02) ** more
    return np.bincount(to, w * x, n) / np.maximum(np.bincount(to, w, n), 1e-30)
