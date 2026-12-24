"""[r45-people] Mesh work in numpy for people.py: surfaces cut out of the source
mesh as linear mixes of its vertices (so one cut follows every shape), and a
decimation that keeps vertices of the full mesh and watches many shapes and
poses at once (so one topology fits everyone)."""

import heapq

import numpy as np


class Mix:
    """Vertices as linear mixes of a source's: `idx` and `w` are (N, k)."""

    def __init__(self, idx, w):
        self.idx, self.w = np.asarray(idx, int), np.asarray(w, float)

    @staticmethod
    def of(ids):
        ids = np.asarray(ids, int)
        return Mix(ids[:, None], np.ones((len(ids), 1)))

    def __call__(self, a):
        """`a`: per source vertex values (M,) or (M, d)."""
        a = np.asarray(a, float)
        return (a[self.idx] * (self.w if a.ndim == 1 else self.w[..., None])).sum(1)

    def then(self, other):
        """`other` mixes our vertices: the mix straight from the source."""
        idx = self.idx[other.idx].reshape(len(other.idx), -1)
        w = (self.w[other.idx] * other.w[..., None]).reshape(len(other.idx), -1)
        return Mix(idx, w).pack()

    def pack(self):
        """Equal sources joined, zero ones dropped."""
        order = np.argsort(self.idx, 1, kind="stable")
        idx, w = np.take_along_axis(self.idx, order, 1), np.take_along_axis(self.w, order, 1).copy()
        for k in range(idx.shape[1] - 1, 0, -1):
            same = idx[:, k] == idx[:, k - 1]
            w[same, k - 1] += w[same, k]
            w[same, k] = 0
        o = np.argsort(-np.abs(w), 1, kind="stable")
        idx, w = np.take_along_axis(idx, o, 1), np.take_along_axis(w, o, 1)
        keep = max(1, int((np.abs(w) > 1e-12).sum(1).max()))
        return Mix(idx[:, :keep], w[:, :keep])

    def take(self, ids):
        return Mix(self.idx[ids], self.w[ids])


def stack(a, b):
    k = max(a.idx.shape[1], b.idx.shape[1])
    pad = lambda m: (np.pad(m.idx, ((0, 0), (0, k - m.idx.shape[1]))), np.pad(m.w, ((0, 0), (0, k - m.w.shape[1]))))
    (ai, aw), (bi, bw) = pad(a), pad(b)
    return Mix(np.concatenate([ai, bi]), np.concatenate([aw, bw]))


def tris_of(quads):
    return np.concatenate([quads[:, [0, 1, 2]], quads[:, [0, 2, 3]]])


def compact(faces):
    """Faces renumbered to the vertices they use: (ids, faces)."""
    ids, inv = np.unique(faces, return_inverse=True)
    return ids, inv.reshape(faces.shape)


def catmull_clark(quads, n):
    """One Catmull-Clark step on `n` vertices: (Mix of the old ones, quads).
    Borders follow the border curve."""
    e = np.sort(np.concatenate([quads[:, [i, (i + 1) % 4]] for i in range(4)]), 1)
    edges, inv, cnt = np.unique(e, axis=0, return_inverse=True, return_counts=True)
    inv = inv.reshape(-1)
    F, E = len(quads), len(edges)
    fe = inv.reshape(4, F).T
    rows = [dict() for _ in range(n + E + F)]

    def add(r, i, w):
        rows[r][i] = rows[r].get(i, 0.0) + w

    ef = [[] for _ in range(E)]
    for f in range(F):
        for k in range(4):
            ef[fe[f, k]].append(f)
            add(n + E + f, int(quads[f, k]), 0.25)
    border = cnt == 1
    vb = [[] for _ in range(n)]
    ve = [[] for _ in range(n)]
    for i, (a, b) in enumerate(edges):
        ve[a].append(i)
        ve[b].append(i)
        if border[i]:
            vb[a].append(int(b))
            vb[b].append(int(a))
            add(n + i, int(a), 0.5)
            add(n + i, int(b), 0.5)
        else:
            add(n + i, int(a), 0.25)
            add(n + i, int(b), 0.25)
            for f in ef[i]:
                for q in quads[f]:
                    add(n + i, int(q), 0.0625)
    vf = [[] for _ in range(n)]
    for f in range(F):
        for k in range(4):
            vf[quads[f, k]].append(f)
    for v in range(n):
        if vb[v]:
            if len(vb[v]) == 2:
                add(v, v, 0.75)
                for b in vb[v]:
                    add(v, b, 0.125)
            else:
                add(v, v, 1.0)
        elif vf[v]:
            m = len(vf[v])
            add(v, v, (m - 3) / m)
            for i in ve[v]:
                a, b = edges[i]
                add(v, int(a), 1.0 / (m * m))
                add(v, int(b), 1.0 / (m * m))
            for f in vf[v]:
                for q in quads[f]:
                    add(v, int(q), 0.25 / (m * m))
        else:
            add(v, v, 1.0)
    k = max(len(r) for r in rows)
    idx, w = np.zeros((len(rows), k), int), np.zeros((len(rows), k))
    for r, d in enumerate(rows):
        idx[r, : len(d)] = list(d.keys())
        w[r, : len(d)] = list(d.values())
    a, b, c, d = quads.T
    ab, bc, cd, da = (n + fe).T
    m = n + E + np.arange(F)
    out = np.concatenate([np.stack(x, 1) for x in ([a, ab, m, da], [ab, b, bc, m], [m, bc, c, cd], [da, m, cd, d])])
    return Mix(idx, w), out


def split(tris, n, times=1):
    """Every triangle in four, flat: (Mix of the old vertices, triangles)."""
    mix = Mix.of(np.arange(n))
    for _ in range(times):
        e = np.sort(np.concatenate([tris[:, [0, 1]], tris[:, [1, 2]], tris[:, [2, 0]]]), 1)
        edges, inv = np.unique(e, axis=0, return_inverse=True)
        ab, bc, ca = inv.reshape(3, -1) + len(mix.idx)
        half = Mix(np.concatenate([np.stack([np.arange(len(mix.idx))] * 2, 1), edges]), np.concatenate([np.tile([1.0, 0.0], (len(mix.idx), 1)), np.full((len(edges), 2), 0.5)]))
        a, b, c = tris.T
        tris = np.concatenate([np.stack(x, 1) for x in ([a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca])])
        mix = mix.then(half)
    return mix, tris


def cut_along(tris, f, n, snap=0.16, move=True):
    """The triangles cut along the zero line of the vertex field `f`: (Mix of
    the old vertices, triangles, whether each is on the side where `f` is
    positive, old triangle of each). A vertex within `snap` of an edge's length
    of the line goes onto it (or, without `move`, counts as on it where it
    is), so no slivers are left along the cut."""
    f = np.asarray(f, float)
    ins = f >= 0
    e = np.unique(np.sort(np.concatenate([tris[:, [i, (i + 1) % 3]] for i in range(3)]), 1), axis=0)
    e = e[ins[e[:, 0]] != ins[e[:, 1]]]
    a, b = np.where(ins[e[:, 0]], e[:, 0], e[:, 1]), np.where(ins[e[:, 0]], e[:, 1], e[:, 0])
    t = f[a] / np.maximum(f[a] - f[b], 1e-30)
    idx, w = np.stack([np.arange(n)] * 2, 1), np.tile([1.0, 0.0], (n, 1))
    side, near = np.where(ins, 1, -1), np.full(n, snap)
    for x, y, d in list(zip(a, b, t)) + list(zip(b, a, 1 - t)):
        if d < near[x]:
            near[x], side[x] = d, 0
            if move:
                idx[x], w[x] = [x, y], [1 - d, d]
    new, extra = {}, []

    def cut(x, y):
        k = (x, y) if ins[x] else (y, x)
        if k not in new:
            new[k] = n + len(extra)
            d = f[k[0]] / (f[k[0]] - f[k[1]])
            extra.append((k[0], k[1], 1 - d, d))
        return new[k]

    st = side[tris]
    lo, hi = st.min(1), st.max(1)
    whole = lo * hi >= 0
    # (One wholly on the line belongs where its middle was.)
    up = np.where(hi > 0, True, np.where(lo < 0, False, f[tris].mean(1) >= 0))
    out, pos, src = [tris[whole]], [up[whole]], [np.nonzero(whole)[0]]
    part, ppos, psrc = [], [], []
    for i in np.nonzero(~whole)[0]:
        q, s = [int(x) for x in tris[i]], st[i]
        if (s == 0).any():
            k = int(np.nonzero(s == 0)[0][0])
            z, x, y = q[k], q[(k + 1) % 3], q[(k + 2) % 3]
            c = cut(x, y)
            part += [[z, x, c], [z, c, y]]
            ppos += [side[x] > 0, side[y] > 0]
            psrc += [i, i]
        else:
            k = int(np.nonzero(s == (1 if (s > 0).sum() == 1 else -1))[0][0])
            x, y, z = q[k], q[(k + 1) % 3], q[(k + 2) % 3]
            xy, xz = cut(x, y), cut(x, z)
            part += [[x, xy, xz], [xy, y, z], [xy, z, xz]]
            ppos += [side[x] > 0, side[y] > 0, side[y] > 0]
            psrc += [i, i, i]
    if part:
        out.append(np.array(part))
        pos.append(np.array(ppos))
        src.append(np.array(psrc))
    if extra:
        x = np.array(extra)
        idx, w = np.concatenate([idx, x[:, :2].astype(int)]), np.concatenate([w, x[:, 2:]])
    return Mix(idx, w), np.concatenate(out), np.concatenate(pos), np.concatenate(src)


def clip(tris, f, n, move=True):
    """The part of the triangles where the vertex field `f` is >= 0, cut along
    its zero line: (Mix of the old vertices, triangles, old triangle of each)."""
    mix, t, pos, src = cut_along(tris, f, n, move=move)
    ids, t = compact(t[pos])
    return mix.take(ids), t, src[pos]


def largest(tris, n):
    """Only the biggest piece that hangs together: a mask of the faces."""
    lab = np.arange(n)
    while True:
        m = lab[tris].min(1)
        new = lab.copy()
        for i in range(3):
            np.minimum.at(new, tris[:, i], m)
        if (new == lab).all():
            break
        lab = new
    f = lab[tris[:, 0]]
    return f == np.bincount(f).argmax()


def pieces(tris):
    """Which connected piece each face is of (a vertex of it)."""
    to = np.arange(tris.max() + 1)
    while True:
        new = to.copy()
        low = to[tris].min(1)
        for i in range(3):
            np.minimum.at(new, tris[:, i], low)
        new = new[new]
        if (new == to).all():
            return to[tris[:, 0]]
        to = new


def loops(tris):
    """Border loops, each a list of vertices in the direction of its faces."""
    e = np.concatenate([tris[:, [i, (i + 1) % 3]] for i in range(3)])
    have = set(map(tuple, e.tolist()))
    nxt = {}
    for a, b in e.tolist():
        if (b, a) not in have:
            nxt.setdefault(a, []).append(b)
    out = []
    while nxt:
        a = next(iter(nxt))
        loop = [a]
        while True:
            l = nxt.get(loop[-1])
            if not l:
                break
            b = l.pop()
            if not l:
                del nxt[loop[-1]]
            if b == loop[0]:
                break
            loop.append(b)
        out.append(loop)
    return out


def wrap(a):
    return (a + np.pi) % (2 * np.pi) - np.pi


def slit(tris, p, ang, seam, off):
    """The edges to cut a tube open along: from one of the borders that go
    around it to the other (or, if it has a bottom, to where that is nearest
    the axis: `off` is each vertex's way from it), as near the angle `seam` as
    the edges allow. A set of (smaller, larger) vertices."""
    ends = [l for l in loops(tris) if abs(wrap(np.diff(ang[l + l[:1]])).sum()) > np.pi]
    e = np.unique(np.sort(np.concatenate([tris[:, [i, (i + 1) % 3]] for i in range(3)]), 1), axis=0)
    far = np.abs(wrap(ang - seam)) * np.minimum(off, 1.0)
    cost = np.linalg.norm(p[e[:, 0]] - p[e[:, 1]], axis=1) * (1 + 40 * far[e].mean(1) ** 2) + 1e-6
    to = {}
    for (a, b), c in zip(e.tolist(), cost.tolist()):
        to.setdefault(a, []).append((b, c))
        to.setdefault(b, []).append((a, c))
    first = ends[0][int(np.argmin(far[ends[0]]))]
    ids = np.unique(tris)
    goal = set(ends[1]) if len(ends) > 1 else {int(ids[np.argmin(off[ids])])}
    best, back, heap = {first: 0.0}, {}, [(0.0, first)]
    while heap:
        d, a = heapq.heappop(heap)
        if a in goal:
            break
        if d > best[a]:
            continue
        for b, c in to[a]:
            if d + c < best.get(b, 1e30):
                best[b], back[b] = d + c, a
                heapq.heappush(heap, (d + c, b))
    out = set()
    while a != first:
        out.add((min(a, back[a]), max(a, back[a])))
        a = back[a]
    return out


def unroll(tris, ang, slit, front):
    """The angle at every face corner, going on without a jump from face to
    face but over the edges of `slit`; about `front` in the middle."""
    of = {}
    for i, t in enumerate(tris.tolist()):
        for k in range(3):
            a, b = t[k], t[(k + 1) % 3]
            of.setdefault((min(a, b), max(a, b)), []).append(i)
    out = np.full(tris.shape, np.nan)
    order = np.argsort(np.abs(wrap(ang[tris] - front)).max(1))
    for i in order.tolist():
        if not np.isnan(out[i, 0]):
            continue
        mid = front + wrap(ang[tris[i]] - front).mean()
        out[i] = mid + wrap(ang[tris[i]] - mid)
        todo = [i]
        while todo:
            f = todo.pop()
            t = tris[f].tolist()
            for k in range(3):
                a, b = t[k], t[(k + 1) % 3]
                e = (min(a, b), max(a, b))
                if e in slit:
                    continue
                for g in of[e]:
                    if np.isnan(out[g, 0]):
                        mid = (out[f, k] + out[f, (k + 1) % 3]) / 2
                        out[g] = mid + wrap(ang[tris[g]] - mid)
                        todo.append(g)
    return out


def face_normals(v, t):
    return np.cross(v[t[:, 1]] - v[t[:, 0]], v[t[:, 2]] - v[t[:, 0]])


def vertex_normals(v, t):
    n = np.zeros_like(v)
    c = face_normals(v, t)
    for i in range(3):
        for k in range(3):
            n[:, k] += np.bincount(t[:, i], c[:, k], len(v))
    return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)


class Smooth:
    """Neighbor averages on a mesh (borders average along the border)."""

    def __init__(self, tris, n):
        e = np.unique(np.sort(np.concatenate([tris[:, [i, (i + 1) % 3]] for i in range(3)]), 1), axis=0)
        cnt = {}
        for i in range(3):
            for a, b in np.sort(tris[:, [i, (i + 1) % 3]], 1).tolist():
                cnt[(a, b)] = cnt.get((a, b), 0) + 1
        rim = np.array([cnt[tuple(x)] == 1 for x in e.tolist()])
        self.border = np.zeros(n, bool)
        self.border[e[rim].ravel()] = True
        use = ~(self.border[e].any(1)) | rim
        # A border vertex listens only along the border, an inner one to all.
        a, b = np.concatenate([e[:, 0], e[:, 1]]), np.concatenate([e[:, 1], e[:, 0]])
        r = np.concatenate([rim, rim])
        ok = ~self.border[a] | r
        self.a, self.b, self.n = a[ok], b[ok], n
        self.deg = np.maximum(np.bincount(self.a, minlength=n), 1)
        self.edges = e
        del use

    def mean(self, v):
        if v.ndim == 1:
            return np.bincount(self.a, v[self.b], self.n) / self.deg
        return np.stack([np.bincount(self.a, v[self.b, k], self.n) for k in range(v.shape[1])], 1) / self.deg[:, None]

    def run(self, v, steps, k=0.5, keep=None):
        for _ in range(steps):
            d = (self.mean(v) - v) * k
            if keep is not None:
                d = d * (1 - keep)[:, None] if v.ndim > 1 else d * (1 - keep)
            v = v + d
        return v


# ── decimation ───────────────────────────────────────────────────────────────


def zip_shut(loop, p):
    """Triangles that close a hole along its length (lips, a nostril): indices
    into `loop`, whose order is that of the faces around the hole."""
    q = p[loop]
    d = ((q[:, None] - q[None]) ** 2).sum(2)
    a, b = np.unravel_index(np.argmax(d), d.shape)
    n = len(loop)
    one = [(a + i) % n for i in range((b - a) % n + 1)]
    two = [(a - i) % n for i in range((a - b) % n + 1)]
    out, i, j = [], 0, 0
    while i < len(one) - 1 or j < len(two) - 1:
        up = i < len(one) - 1 and (j == len(two) - 1 or d[one[i + 1], two[j]] <= d[one[i], two[j + 1]])
        t = [one[i + 1], one[i], two[j]] if up else [one[i], two[j], two[j + 1]]
        i, j = (i + 1, j) if up else (i, j + 1)
        if len(set(t)) == 3:
            out.append(t)
    return np.array(out, int).reshape(-1, 3)


def partners(p, near=2e-3):
    """The vertex on the other side of the body from each: itself in the
    middle, -1 where there is none."""
    q = p * [-1.0, 1.0, 1.0]
    out = np.empty(len(p), int)
    for i in range(0, len(p), 400):
        d = ((q[i : i + 400, None] - p[None]) ** 2).sum(2)
        j = d.argmin(1)
        out[i : i + 400] = np.where(d[np.arange(len(j)), j] < near**2, j, -1)
    return out


def decimate(shapes, tris, goals, weight=None, corner=None, lock=None, attr=None, attr_k=0.0, loose=None, mirror=None, quiet=True):
    """Halve edges until each of `goals` triangle counts is met.

    `shapes` is (K, N, 3): the same mesh in K shapes and poses; the error of a
    step is summed over all of them. A vertex always goes to a neighbor, so
    what is left are vertices of the full mesh. `corner` (T, 3): an id for each
    face corner (its texture vertex); where a vertex has two, the seam between
    them stays a seam. `weight`: how much a vertex's error counts. `attr`
    (N, d): values that should not be smeared (bone weights, masks). `loose`:
    for the few faces of far away, how far they may turn (a cosine) and no
    care for needles. `mirror`: the `partners`: what is done on one side is
    done on the other, or a face comes out crooked.
    Returns for each goal (triangles, corner ids)."""
    K, N, _ = shapes.shape
    H = np.concatenate([shapes, np.ones((K, N, 1))], 2).transpose(1, 0, 2)  # N K 4
    faces = [list(map(int, t)) for t in tris]
    corner = np.asarray(tris if corner is None else corner)
    cor = [list(map(int, t)) for t in corner]
    alive = [True] * len(faces)
    vf = [set() for _ in range(N)]
    for i, t in enumerate(faces):
        for v in t:
            vf[v].add(i)
    weight = np.ones(N) if weight is None else np.asarray(weight, float)
    # Quadrics: area-weighted planes of every shape.
    T = np.asarray(tris)
    P = shapes[:, T]  # K T 3 3
    fn = np.cross(P[:, :, 1] - P[:, :, 0], P[:, :, 2] - P[:, :, 0])
    ar = np.linalg.norm(fn, axis=2)
    un = fn / np.maximum(ar, 1e-12)[..., None]
    pl = np.concatenate([un, -(un * P[:, :, 0]).sum(2)[..., None]], 2)  # K T 4
    q = np.einsum("kti,ktj->tkij", pl, pl) * (ar.T / 6.0)[..., None, None]
    Q = np.zeros((N, K, 4, 4))
    for i in range(3):
        np.add.at(Q, T[:, i], q)
    va = np.zeros(N)
    for i in range(3):
        va += np.bincount(T[:, i], ar.mean(0) / 6.0, N)
    first = un.transpose(1, 0, 2).copy()  # T K 3, what a face faced at first
    # Feature edges: borders and texture seams.
    ed = {}
    for i, t in enumerate(faces):
        for k in range(3):
            a, b = t[k], t[(k + 1) % 3]
            ca, cb = cor[i][k], cor[i][(k + 1) % 3]
            ed.setdefault((min(a, b), max(a, b)), []).append((i, (ca, cb) if a < b else (cb, ca)))
    feat = [set() for _ in range(N)]
    for (a, b), l in ed.items():
        if len(l) != 2 or l[0][1] != l[1][1]:
            feat[a].add(b)
            feat[b].add(a)
            for i, _ in l:
                # A plane through the edge, square to the face.
                d = shapes[:, b] - shapes[:, a]
                m = np.cross(d, un[:, i])
                ln = np.linalg.norm(m, axis=1, keepdims=True)
                m = m / np.maximum(ln, 1e-12)
                p = np.concatenate([m, -(m * shapes[:, a]).sum(1)[:, None]], 1)
                e = np.einsum("ki,kj->kij", p, p) * (ln[:, 0] ** 2)[:, None, None] * (1.0 if len(l) == 1 else 0.3)
                Q[a] += e
                Q[b] += e
    fixed = np.zeros(N, bool) if lock is None else np.asarray(lock, bool).copy()
    for v in range(N):
        if feat[v] and len(feat[v]) != 2:
            fixed[v] = True
    if attr is not None:
        attr = np.asarray(attr, float)

    def around(v):
        s = set()
        for f in vf[v]:
            s.update(faces[f])
        s.discard(v)
        return s

    def best(v):
        if fixed[v] or not vf[v]:
            return None
        near = around(v)
        cand = [u for u in (feat[v] if feat[v] else near) if u in near]
        if not cand:
            return None
        hs = H[cand]
        e = np.einsum("mki,kij,mkj->m", hs, Q[v], hs)
        # A little for length, so flat cloth thins evenly.
        e = np.maximum(e, 0) + 1e-5 * K * va[v] * ((hs[..., :3] - H[v][None, :, :3]) ** 2).sum((1, 2)) / K
        if attr is not None:
            e = e + attr_k * K * va[v] * ((attr[cand] - attr[v]) ** 2).sum(1)
        e = e * weight[v]
        for j in np.argsort(e):
            if can(v, cand[j], near):
                return float(e[j]), cand[j]
        return None

    def can(v, u, near):
        """Whether `v` can go to `u`, one of those `near` it."""
        fs = list(vf[v])
        both = [f for f in fs if u in faces[f]]
        if len(near & around(u)) != len(both) or len(both) > 2 or not both:
            return False
        rest = [f for f in fs if u not in faces[f]]
        if not rest:
            return False
        tr = np.array([[u if x == v else x for x in faces[f]] for f in rest])
        p = H[tr][..., :3]  # F 3 K 3
        n = np.cross(p[:, 1] - p[:, 0], p[:, 2] - p[:, 0])
        ln = np.linalg.norm(n, axis=2)
        dot = (n * first[rest]).sum(2)
        if (dot < (0.15 if loose is None else loose) * ln).any() or (ln < 1e-9).any():
            return False
        # No needles: the longest side against the height on it.
        s = np.stack([p[:, 1] - p[:, 0], p[:, 2] - p[:, 1], p[:, 0] - p[:, 2]])
        long2 = (s ** 2).sum(-1).max(0)
        return loose is not None or not (ln.mean(1) < 0.035 * long2.mean(1)).any()

    heap, ver = [], [0] * N
    for v in range(N):
        b = best(v)
        if b:
            heapq.heappush(heap, (b[0], v, b[1], 0))
    left = len(faces)
    out = []
    for goal in goals:
        while left > goal and heap:
            c, v, u, k = heapq.heappop(heap)
            if k != ver[v] or not vf[v]:
                continue
            # Which corner of `u` each side of `v` becomes.
            to = {}
            for f in vf[v]:
                if u in faces[f]:
                    to[cor[f][faces[f].index(v)]] = cor[f][faces[f].index(u)]
            touched = around(v) | around(u)
            touched.discard(v)
            ok = all(cor[f][faces[f].index(v)] in to for f in vf[v])
            if not ok:
                fixed[v] = True
                ver[v] += 1
                continue
            for f in list(vf[v]):
                t = faces[f]
                if u in t:
                    alive[f] = False
                    left -= 1
                    for x in t:
                        vf[x].discard(f)
                else:
                    i = t.index(v)
                    t[i] = u
                    cor[f][i] = to[cor[f][i]]
                    vf[u].add(f)
            vf[v].clear()
            Q[u] += Q[v]
            va[u] += va[v]
            weight[u] = max(weight[u], weight[v] * 0.5)
            if feat[v]:
                o = [x for x in feat[v] if x != u]
                feat[u].discard(v)
                for x in o:
                    feat[x].discard(v)
                    feat[x].add(u)
                    feat[u].add(x)
                feat[v] = set()
                if len(feat[u]) == 1:
                    fixed[u] = True
            ver[v] += 1
            touched.add(u)
            for x in touched:
                ver[x] += 1
                b = best(x)
                if b:
                    heapq.heappush(heap, (b[0], x, b[1], ver[x]))
            if mirror is not None:
                # The same on the other side, next.
                a, b = int(mirror[v]), int(mirror[u])
                if min(a, b) >= 0 and a != v and not fixed[a] and vf[a] and (b in feat[a] or not feat[a]):
                    near = around(a)
                    if b in near and can(a, b, near):
                        heapq.heappush(heap, (-1.0, a, b, ver[a]))
        if not quiet:
            print("  goal", goal, "got", left)
        out.append((np.array([faces[i] for i in range(len(faces)) if alive[i]]), np.array([cor[i] for i in range(len(faces)) if alive[i]])))
    return out
