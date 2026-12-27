"""[r45-people] Hair: a style is a grid that follows the strands from where they
part (a pole on the skull) to the hairline, thick or thin as the style is cut.
Its `tone` says how much hair there is (1 all, 0 none): the game cuts the edge
strand by strand. Long hair runs on below the hairline; locks lie loose over
it; a bun and a tail are grids of their own. A raised hood is made the same way.

Every vertex is a place on the head's own surface and an offset from it, so it
sits on every head. The three levels are the same grid, every column or some."""

import numpy as np

import meshops as mo
import rig as rg
import wardrobe as wd
from cuts import INSIDE, piece, smoothstep, unit

CENTER = np.array([0.0, 7.55, 0.40])  # the middle of the skull on the reference
AXIS = 0.42  # and how far ahead its axis is
AROUND = 40  # columns of a shell
LOCK, HOOD = 1, 2  # bands: loose locks (only from close by), a raised hood
# A loose lock's texture u is this many meters at its middle, and that much more
# or less at its edges, however wide it is: there the shader thins it out
# (`there_at` in people_surface.wgsl), so no lock has a cut edge.
LOCK_AT, LOCK_HALF = 4.0, 0.009

# Hairlines, in degrees from the face around to the nape, and their height over
# the eyes: forehead, temple, sideburn, over the ear, behind it, nape.
SHORT = [(0, 0.59), (18, 0.60), (34, 0.60), (45, 0.50), (52, 0.31), (57, 0.10), (62, -0.14), (74, -0.20), (80, -0.02), (87, 0.11), (100, 0.12), (109, -0.08), (117, -0.48), (138, -0.88), (180, -0.96)]
LONGER = [(0, 0.62), (20, 0.62), (36, 0.57), (48, 0.44), (58, 0.31), (75, 0.28), (100, 0.22), (125, -0.10), (150, -0.62), (180, -0.80)]
ROUND = [(0, 0.60), (20, 0.61), (38, 0.57), (50, 0.40), (60, 0.14), (70, -0.10), (100, -0.16), (120, -0.42), (145, -0.80), (180, -0.90)]
# The edges of a cap and of a beanie: one level cut, tilted back, over the ears.
CAP = [(0, 0.60), (40, 0.56), (70, 0.36), (95, 0.24), (130, 0.10), (180, 0.02)]
BEANIE = [(0, 0.41), (45, 0.36), (72, 0.31), (100, 0.27), (125, 0.18), (150, 0.05), (180, -0.02)]
# And of a helmet, which sits level. (Nowhere higher than both of those: hair
# is cut away under them.)
HARDHAT = [(0, 0.44), (45, 0.38), (75, 0.29), (100, 0.22), (130, 0.10), (180, 0.02)]


def eyes(kit):
    return (kit.ref.v[kit.src.quads["helper-l-eye"]].mean((0, 1)) + kit.ref.v[kit.src.quads["helper-r-eye"]].mean((0, 1)))[1] / 2


def inside(kit, p, line):
    """How far inside a hairline each point is, on the reference (outside: less
    than nothing), measured on the unrolled head."""
    ang = np.degrees(np.arctan2(np.abs(p[:, 0]), p[:, 2] - AXIS))
    y = p[:, 1] - eyes(kit)
    a, h = np.array(line, float).T
    at = np.linspace(0, 180, 241)
    # Rounded corners: the line's average over a few degrees.
    soft = np.mean([np.interp(180 - np.abs(180 - np.abs(at + d)), a, h) for d in (-5, -2.5, 0, 2.5, 5)], 0)
    r = 0.72 * np.pi / 180
    d = np.sqrt(((ang[:, None] - at[None]) * r) ** 2 + (y[:, None] - soft[None]) ** 2).min(1)
    return np.where(y > np.interp(ang, at, soft), d, -d)


class Scalp:
    """The head without its ears, to shoot rays at."""

    def __init__(self, kit, faces):
        self.kit = kit
        self.t = kit.body_tris[faces[~kit.ear[kit.body_tris[faces]].any(1)]]

    def hits(self, dirs, o=CENTER):
        """Where rays from the middle of the head leave it: shares of its
        vertices, and the places."""
        v, t = self.kit.ref.v, self.t
        a, e1, e2 = v[t[:, 0]], v[t[:, 1]] - v[t[:, 0]], v[t[:, 2]] - v[t[:, 0]]
        idx, w = np.zeros((len(dirs), 3), int), np.zeros((len(dirs), 3))
        s = o - a
        q = np.cross(s, e1)
        c = v[t].mean(1) - o
        c = c / np.linalg.norm(c, axis=1, keepdims=True)
        for i, d in enumerate(dirs):
            h = np.cross(d, e2)
            det = (e1 * h).sum(1)
            inv = 1 / np.where(np.abs(det) > 1e-12, det, 1e-12)
            x = (s * h).sum(1) * inv
            y = (q @ d) * inv
            far = np.where((x > -1e-3) & (y > -1e-3) & (x + y < 1 + 1e-3), (e2 * q).sum(1) * inv, -1)
            j = int(np.argmax(far))
            if far[j] <= 0:
                # (Through the hole an ear left: the face nearest to the ray.)
                j = int(np.argmax(c @ d))
                x[j], y[j] = 1 / 3, 1 / 3
            idx[i], w[i] = t[j], [1 - x[j] - y[j], x[j], y[j]]
        m = mo.Mix(idx, w)
        return m, m(v)


class Grid:
    """Rows of vertices, the first and the last column the same if it is
    closed; `on`: the cells that are there; `top`: a vertex above the rows."""

    def __init__(self, ids, uv, on, top=None, band=0, whole=None):
        self.ids, self.uv, self.on, self.top, self.band = ids, uv, on, top, band
        # Rows of cells that need all of a wider cell to be there.
        self.whole = np.zeros(len(on), bool) if whole is None else whole

    def faces(self, rows, cols):
        f, uv = [], []
        I, U = self.ids, self.uv
        if self.top is not None:
            for a, b in zip(cols, cols[1:]):
                ua, ub = U[rows[0], a], U[rows[0], b]
                f.append([self.top, I[rows[0], a], I[rows[0], b]])
                uv.append([[(ua[0] + ub[0]) / 2, 0.0], ua, ub])
        for r, s in zip(rows, rows[1:]):
            for a, b in zip(cols, cols[1:]):
                cell = self.on[r:s, a:b]
                if not (cell.all() if self.whole[r] else cell.any()):
                    continue
                q = [(r, a), (r, b), (s, b), (s, a)]
                for tri in ((0, 1, 2), (0, 2, 3)):
                    f.append([I[q[i]] for i in tri])
                    uv.append([U[q[i]] for i in tri])
        return np.array(f, int).reshape(-1, 3), np.array(uv, float).reshape(-1, 3, 2)


class Grow:
    """The making of a head of hair: vertices (shares of the head's, an offset
    that grows as heads do and one that grows as people do), grids of them,
    and locks; texture coordinates in meters (across the strands, along them)."""

    def __init__(self, kit, name, faces):
        self.kit, self.name = kit, name
        self.scalp = Scalp(kit, faces)
        self.idx, self.w_, self.near, self.long, self.out, self.tone_ = [], [], [], [], [], []
        self.grids, self.loose = [], []
        self.n = 0
        self.rng = np.random.default_rng(sum(map(ord, name)))

    def add(self, mix, near, long, out, tone):
        """Vertices; returns the first one's number."""
        at = self.n
        self.idx.append(mix.idx)
        self.w_.append(mix.w)
        for to, x in ((self.near, near), (self.long, long), (self.out, out)):
            to.append(np.broadcast_to(np.asarray(x, float), (len(mix.idx), 3)))
        self.tone_.append(np.broadcast_to(np.asarray(tone, float), (len(mix.idx),)))
        self.n += len(mix.idx)
        return at

    def all(self):
        """Everything so far: shares, offsets, ways out, tone."""
        k = max(i.shape[1] for i in self.idx)
        pad = lambda l: np.concatenate([np.pad(x, ((0, 0), (0, k - x.shape[1]))) for x in l])
        return [mo.Mix(pad(self.idx), pad(self.w_))] + [np.concatenate(x) for x in (self.near, self.long, self.out, self.tone_)]

    def done(self, near=2, far=5):
        """`near`, `far`: every how many columns those levels keep."""
        mix, self.near, self.long, self.out, self.tone = self.all()
        self.mix = mix.pack()
        self.w = np.zeros((self.n, len(rg.BONES)))
        self.w[:, rg.INDEX["head"]] = 1
        q = self.place(self.kit.ref)
        # What hangs below the jaw goes with the neck and the back a little.
        low = 0.75 * smoothstep(6.4, 5.0, q[:, 1])
        self.w[:, rg.INDEX["head"]] -= low
        self.w[:, rg.INDEX["chest"]] += low
        lv = [([], [], []) for _ in range(2)]
        for g in self.grids:
            for l, step in ((0, 1), (1, near)):
                rows = list(range(len(g.ids))) if l == 0 else g.near
                f, uv = g.faces(rows, list(range(0, g.ids.shape[1], step)))
                lv[l][0].append(f), lv[l][1].append(uv), lv[l][2].append(np.full(len(f), g.band))
        for f, uv in self.loose:
            lv[0][0].append(f), lv[0][1].append(uv), lv[0][2].append(np.full(len(f), LOCK))
        self.levels = []
        for l in lv:
            f, uv, band = (np.concatenate(x) for x in l)
            f, uv = self._outward(q, f, uv)
            self.levels.append((f, uv, band))
        self.tris, self.uv, self.band = self.levels[0]
        self._far = far
        return self

    def _outward(self, q, f, uv):
        n = np.cross(q[f[:, 1]] - q[f[:, 0]], q[f[:, 2]] - q[f[:, 0]])
        back = (n * self.out[f].sum(1)).sum(1) < 0
        f, uv = f.copy(), uv.copy()
        f[back], uv[back] = f[back][:, ::-1], uv[back][:, ::-1]
        return f, uv

    def far(self):
        """The far level: a few columns and rows, swelled about the middle of
        the head, as straight sides cut inside a round. (Shares of our
        vertices, faces.)"""
        q = self.place(self.kit.ref)
        rows, tris, at = [], [], 0
        shell = self.grids[0]
        if shell.far is None:
            return np.zeros((0, self.n)), np.zeros((0, 3), int)
        mid = np.zeros(self.n)
        ring = np.unique(shell.ids[min(5, len(shell.ids) - 1)])
        mid[ring] = 1 / len(ring)
        for g in self.grids:
            if g.far is None:
                continue
            n = g.ids.shape[1]
            cols = list(range(0, n, self._far if n > AROUND else max(1, (n - 1) // 4)))
            k, last = 1.11 if g is shell else 1.03, 0
            for i, r in enumerate(g.far):
                m = np.zeros((len(cols), self.n))
                m[np.arange(len(cols)), g.ids[r, cols]] = 1
                if g is not shell:
                    about = m[:-1].mean(0)
                elif i and g.whole[g.far[i - 1]]:
                    # What hangs keeps its distance from what it hangs from.
                    rows.append(m + last)
                    continue
                else:
                    about = mid
                rows.append(about * (1 - k) + m * k)
                last = rows[-1] - m
            n = len(cols)
            for i in range(len(g.far) - 1):
                for c in range(n - 1):
                    cell = g.on[g.far[i] : g.far[i + 1], cols[c] : cols[c + 1]]
                    if cell.all() if g.whole[g.far[i]] else cell.any():
                        a = at + i * n + c
                        tris += [[a, a + 1, a + n + 1], [a, a + n + 1, a + n]]
            m = at + len(g.far) * n
            if g.top is not None:
                x = np.zeros((1, self.n))
                x[0, g.top] = 1
                rows.append(mid * (1 - k) + x * k)
                tris += [[m, at + c, at + c + 1] for c in range(n - 1)]
                m += 1
            at = m
        m, t = np.concatenate(rows), np.array(tris)
        p = m @ q
        # A closed ring's last column is its first.
        _, first, inv = np.unique(np.round(p * 1e6), axis=0, return_index=True, return_inverse=True)
        t = inv.reshape(-1)[t]
        m = m[first]
        t = t[(t[:, 0] != t[:, 1]) & (t[:, 1] != t[:, 2]) & (t[:, 0] != t[:, 2])]
        use, t = mo.compact(t)
        m = m[use]
        p, o = m @ q, m @ self.out
        n = np.cross(p[t[:, 1]] - p[t[:, 0]], p[t[:, 2]] - p[t[:, 0]])
        back = (n * o[t].sum(1)).sum(1) < 0
        t[back] = t[back][:, ::-1]
        return m, t

    def place(self, s):
        return self.mix(s.v) + self.near * s.k**0.5 + self.long * s.k

    def shape(self, s):
        q = self.place(s)
        # Lit as a rounded whole, a little by each lock; a loose one hardly by
        # itself, or it shows as a leaf laid on the hair.
        n = mo.vertex_normals(q, self.tris)
        n = np.where((n * self.out).sum(1, keepdims=True) < 0, -n, n)
        own = np.full((self.n, 1), 0.55)
        for f, _ in self.loose:
            own[f] = 0.12
        return q, unit(n * own + self.out * (1.30 - own))


def noise(rng, n, about, spread=1.0):
    """`n` values around a ring, smooth over `about` of them, of size 1."""
    x = rng.normal(size=n)
    f = np.fft.rfft(x)
    k = np.arange(len(f))
    f *= np.exp(-((k * about / n) ** 2) * spread)
    f[0] = 0
    x = np.fft.irfft(f, n)
    return x / max(np.abs(x).max(), 1e-9)


ROWS = (0.10, 0.24, 0.38, 0.52, 0.66, 0.78, 0.88, 0.95, 1.0)


def shell(g, tilt, thick, line=SHORT, rows=ROWS, aside=0.0, parted=0.0, rough=0.16, ragged=0.03, thin=0.16, hang=None, straight=0.0, ends=0.10, u=0.62, band=0, near=(1, 3, 5, 7, 8), far=(3, 7), below=2):
    """The hair on the skull. `tilt`: how far behind the top the strands start
    (degrees; `aside` to the left); `parted`: how far ahead of and behind that
    place they do, along a parting; `thick(p, far)`: at places on the skull,
    `far` from the hairline; `rough`: how much locks stand out; `thin`: how
    far in the edge is less than all hair. `hang(turn)`: for the columns by
    their angle from the face (0 to 180): None, or rows of (out, down, tone)
    that go on below the hairline; `straight`: how far such hair falls from the
    widest place of the head instead of following the skull in; `ends`: how
    uneven its ends are. `near`, `far`: the rows of those levels (with every
    `below`th of what hangs)."""
    kit, rng, M = g.kit, g.rng, AROUND
    t, a = np.radians(tilt), np.radians(aside)
    pole = unit(np.array([np.sin(a), np.cos(t) * np.cos(a), -np.sin(t) * np.cos(a)]))
    ahead = unit(np.array([0, 0, 1.0]) - pole * pole[2])
    left = np.cross(pole, ahead)
    # (From behind, so the seam of the texture is there.)
    az = np.pi + np.arange(M) * 2 * np.pi / M
    side = np.outer(np.cos(az), ahead) + np.outer(np.sin(az), left)
    along = np.radians(parted) * np.cos(az)[:, None]
    start = pole * np.cos(along) + ahead * np.sin(along)
    side = unit(side - start * (side * start).sum(1, keepdims=True))
    dirs = lambda phi: start * np.cos(phi)[:, None] + side * np.sin(phi)[:, None]
    # Each column ends where it leaves the hairline for good, or for the face.
    steps = np.radians(np.arange(8 if not parted else 2, 168, 2.0))
    been = [g.scalp.hits(dirs(np.full(M, x)))[1] for x in steps]
    above = np.array([inside(kit, p, line) for p in been])
    face = np.array([over_face(p) for p in been]) & (above <= 0)
    end = np.zeros(M)
    for j in range(M):
        i = min(int(np.max(np.nonzero(above[:, j] > 0)[0], initial=0)) + 1, len(steps) - 1)
        if face[:i, j].any():
            i = max(int(np.argmax(face[:, j])), 1)
        lo, hi = above[i - 1, j], above[i, j]
        end[j] = steps[i - 1] + (steps[1] - steps[0]) * np.clip(lo / max(lo - hi, 1e-6), 0, 1)
    uneven = noise(rng, M, 2.0) * ragged
    lock = noise(rng, M, 1.6)
    pm, pp = g.scalp.hits(pole[None])
    top = unit(pp - CENTER)
    top_id = g.add(pm, top * thick(pp, np.array([9.0]))[:, None], 0, top, 1.0)
    ids, tones, mixes, nears, places = [], [], [], [], []
    turn = widest = None
    for r, f in enumerate(rows):
        m, p = g.scalp.hits(dirs(end * f))
        out = unit(p - CENTER)
        way = inside(kit, p, line) + uneven
        far_ = np.maximum(way, 0)
        # Locks run down the strands and drift a little.
        swell = 1 + rough * np.interp(np.arange(M) + 1.2 * np.sin(r * 1.3), np.arange(M + 1), np.append(lock, lock[0]), period=M) * smoothstep(0.0, 0.3, far_)
        if f == 1.0:
            turn = np.abs(np.degrees(np.arctan2(p[:, 0], p[:, 2] - AXIS)))
        off = out * (thick(p, far_) * swell)[:, None]
        if straight:
            # From the widest place it falls, hardly turning in.
            q = p + off
            flat = (q - [0, 0, AXIS]) * [1, 0, 1]
            wide = np.linalg.norm(flat, axis=1)
            if widest is None:
                widest = wide.copy()
            low = smoothstep(8.0, 7.6, q[:, 1]) * straight * smoothstep(48, 62, np.abs(np.degrees(np.arctan2(p[:, 0], p[:, 2] - AXIS))))
            more = np.maximum(widest * 0.985 - wide, 0) * low
            widest = np.maximum(widest * 0.985, wide)
            off = off + flat / np.maximum(wide, 1e-9)[:, None] * more[:, None]
        tone = smoothstep(-0.02, thin, way) if thin else (way > -0.02).astype(float)
        mixes.append(m), tones.append(tone), nears.append(off), places.append(p)
        ids.append(g.add(m, off, 0, out, tone) + np.arange(M))
    span = np.arange(M + 1) * 2 * np.pi / M * u * 0.1
    down = [end * f * 0.09 for f in rows]
    on = [np.maximum(np.maximum(a, np.roll(a, -1)), np.maximum(b, np.roll(b, -1))) > 0.02 for a, b in zip(tones, tones[1:])]
    whole = [False] * len(on)
    keep_near, keep_far = list(near), list(far)
    if hang is not None:
        # The columns whose hair goes on, and what each does.
        spec = [hang(x) for x in turn]
        has = np.array([x is not None for x in spec])
        K = max(len(x) for x in spec if x is not None)
        level = unit((places[-1] - [0, 0, AXIS]) * [1, 0, 1])
        # Hair that goes on has no thin edge at the hairline.
        for r in range(len(rows)):
            g.tone_[r - len(rows)] = np.where(has, 1.0, tones[r])
        on = [o | (has & np.roll(has, -1)) for o in on]
        wave = noise(rng, M, 1.4)
        last = down[-1]
        for k in range(K):
            o = np.array([x[k][0] if x else 0.0 for x in spec]) + 0.055 * wave * np.sin(k * 1.1 + 1)
            d = np.array([x[k][1] if x else 0.0 for x in spec]) + (ends * noise(rng, M, 1.2) if k == K - 1 else 0.0)
            tone = np.array([x[k][2] if x else 0.0 for x in spec])
            # The strands beside the face are fewer.
            edge = has & ~(np.roll(has, 1) & np.roll(has, -1))
            tone = np.where(edge, np.minimum(tone, 0.36), tone)
            ids.append(g.add(mixes[-1], nears[-1], level * o[:, None] - np.outer(d, [0, 1.0, 0]), unit(level + [0, 0.12, 0]), tone) + np.arange(M))
            down.append(last + d * 0.1)
            on.append(has & np.roll(has, -1))
            whole.append(True)
        n = len(rows)
        keep_near += [r for r in range(n, n + K) if (n + K - 1 - r) % below == 0]
        keep_far += [n + K - 1]
    wrap = lambda x: np.append(x, x[0])
    I = np.array([wrap(x) for x in ids])
    U = np.array([np.stack([span, wrap(d)], 1) for d in down])
    grid = Grid(I, U, np.array(on), top_id, band, np.array(whole))
    grid.near, grid.far = keep_near, keep_far
    g.grids.append(grid)
    return ids


def locks(g, at, rows, many, length=3.0, wide=0.17, lift=0.05, where=None, off=(0.0, 0.0), drift=0.6, tip=0.0, bends=4):
    """Loose locks over a shell: each starts at a random place of its grid and
    follows the strands for `length` rows, lifting off a little; past the edge
    it goes on by itself, out and down by `off` a row. It is made of `bends`
    pieces: hair that hangs needs fewer than hair that goes over a head."""
    rng, M = g.rng, AROUND
    mix, near, long, out, tone = g.all()
    idx, w, v = mix.idx, mix.w, g.kit.ref.v
    R = len(at)
    made = 0
    for _ in range(many * 12):
        if made == many:
            break
        c, r = rng.uniform(0, M), rng.uniform(*rows)
        side = rng.normal() * drift
        n = bends + 1
        rows_, past = [], []
        for m in range(n):
            f = m / (n - 1)
            x, y = c + side * f * f, r + length * f
            r0, c0 = min(int(y), R - 2), int(np.floor(x))
            fy, fx = min(y - r0, 1.0), x - c0
            share = [((1 - fy) * (1 - fx), at[r0][c0 % M]), ((1 - fy) * fx, at[r0][(c0 + 1) % M]), (fy * (1 - fx), at[r0 + 1][c0 % M]), (fy * fx, at[r0 + 1][(c0 + 1) % M])]
            rows_.append((np.concatenate([idx[i] for _, i in share]), np.concatenate([w[i] * k for k, i in share]), sum(near[i] * k for k, i in share), sum(long[i] * k for k, i in share), unit(sum(out[i] * k for k, i in share)), sum(tone[i] * k for k, i in share)))
            past.append(max(y - (R - 1), 0.0))
        p = np.array([(v[a] * b[:, None]).sum(0) + x + y for a, b, x, y, _, _ in rows_])
        o = np.array([x[4] for x in rows_])
        # (None over an ear.)
        if (where is not None and not where(p[0])) or rows_[0][5] < 0.6 or min(x[5] for x in rows_[: n - 1]) < 0.05:
            continue
        more = np.array([o[m] * (lift * (0.35 + m / (n - 1)) + off[0] * past[m]) - np.array([0, off[1] * past[m], 0]) for m in range(n)])
        p = p + more
        tan = unit(np.gradient(p, axis=0))
        s = unit(np.cross(tan, o))
        along = lambda x: np.interp(np.linspace(0, 1, n), np.linspace(0, 1, 5), x)
        half = wide * rng.uniform(0.7, 1.25) * along([0.40, 0.52, 0.50, 0.40, 0.16])
        v0 = rng.uniform(0, 0.4)
        run = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(p, axis=0), axis=1))]) * 0.1
        two = lambda i: np.repeat(np.array([x[i] for x in rows_]), 2, 0)
        hx = np.stack([-half, half], 1).reshape(-1, 1)
        uv = np.stack([LOCK_AT + np.sign(hx[:, 0]) * LOCK_HALF, v0 + np.repeat(run, 2)], 1)
        t = np.array([[2 * i, 2 * i + 1, 2 * i + 3] for i in range(n - 1)] + [[2 * i, 2 * i + 3, 2 * i + 2] for i in range(n - 1)])
        a = g.add(mo.Mix(two(0), two(1)).pack(), two(2) + np.repeat(more, 2, 0) + np.repeat(s, 2, 0) * hx, two(3), np.repeat(o, 2, 0), np.repeat(along([0.75, 1.0, 0.9, 0.62, tip]), 2))
        g.loose.append((t + a, uv[t]))
        made += 1


def fuzz(g, lifts):
    """Thinner and thinner shells over one of coils, each `lift` higher and
    with only so `much` of its hair: what stands out of it, so its outline is
    hair and not the shell's own."""
    mix, near, _, out, tone = g.all()
    grid = g.grids[-1]
    f, uv = grid.faces(list(range(len(grid.ids))), list(range(0, grid.ids.shape[1], 2)))
    use, f = mo.compact(f)
    for lift, much in lifts:
        rise = lift * smoothstep(0.0, 0.8, tone[use])
        a = g.add(mix.take(use), near[use] + out[use] * rise[:, None], 0, out[use], tone[use] * much)
        g.loose.append((f + a, uv))


def rows_grid(g, mix, near, long, out, tone, uv, shape, near_rows, far_rows):
    """A grid (closed: its last column on its first) from its vertices."""
    a = g.add(mix, near, long, out, tone)
    I = a + np.arange(shape[0] * shape[1]).reshape(shape)
    grid = Grid(I, np.asarray(uv, float).reshape(*shape, 2), np.ones((shape[0] - 1, shape[1] - 1), bool))
    grid.near, grid.far = near_rows, far_rows
    g.grids.append(grid)


def ball(g, at, r, squash=(1.0, 1.0, 1.0), around=16, rows=8, wind=2.2, rough=0.10):
    """A bun: a lump of wound-up hair about a place on the head (`at`: a
    direction from the middle of the skull, and how far over it)."""
    d, over = unit(np.array(at[0], float)), at[1]
    m, _ = g.scalp.hits(d[None])
    a = unit(np.cross(d, [1.0, 0, 0]) if abs(d[0]) < 0.9 else np.cross(d, [0, 0, 1.0]))
    b = np.cross(d, a)
    lock = noise(g.rng, around, 1.3)
    near, out, uv = [], [], []
    for i in range(rows + 1):
        th = np.pi * (0.02 + 0.86 * i / rows)
        for j in range(around + 1):
            ph = 2 * np.pi * j / around + wind * i / rows
            n = d * np.cos(th) + (a * np.cos(ph) + b * np.sin(ph)) * np.sin(th)
            near.append(d * over + n * r * (1 + rough * lock[j % around] * np.sin(th)) * np.array(squash))
            out.append(n)
            uv.append([j / around * 2 * np.pi * r * 0.1, i / rows * np.pi * r * 0.1])
    n = len(near)
    rows_grid(g, mo.Mix(np.repeat(m.idx, n, 0), np.repeat(m.w, n, 0)), np.array(near), 0, np.array(out), 1.0, uv, (rows + 1, around + 1), [0, 2, 4, 6, 8], [0, 4, 7])


def tail(g, at, way, size, around=8):
    """A tail: a tube from a place on the head (`at`, as a ball's) along `way`
    (offsets), `size` its half width at each."""
    d = unit(np.array(at[0], float))
    m, _ = g.scalp.hits(d[None])
    way = np.array(way, float) + d * at[1]
    tan = unit(np.gradient(way, axis=0))
    a = np.tile([1.0, 0, 0], (len(way), 1))
    b = unit(np.cross(tan, a))
    lock = noise(g.rng, around, 1.3)
    near, long, out, tone, uv = [], [], [], [], []
    run = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(way, axis=0), axis=1))])
    for i in range(len(way)):
        f = i / (len(way) - 1)
        for j in range(around + 1):
            ph = 2 * np.pi * j / around
            k = 1 + 0.22 * lock[j % around] * smoothstep(0.0, 0.3, f)
            n = a[i] * np.cos(ph) + b[i] * np.sin(ph)
            near.append(d * at[1] + n * size[i] * k * [1.0, 1.0, 0.8])
            long.append(way[i] - d * at[1])
            out.append(n)
            tone.append(np.interp(f, [0, 0.62, 1.0], [1.0, 1.0, 0.0]))
            uv.append([j / around * 0.075, run[i] * 0.1])
    n, R = len(near), len(way)
    rows_grid(g, mo.Mix(np.repeat(m.idx, n, 0), np.repeat(m.w, n, 0)), np.array(near), np.array(long), np.array(out), np.array(tone), uv, (R, around + 1), sorted({0, 2, 4, 6, R - 1}), [0, 4, R - 1])


# ── the styles ───────────────────────────────────────────────────────────────

high = lambda p: smoothstep(7.75, 8.25, p[:, 1])
front = lambda p: smoothstep(0.2, 1.1, p[:, 2])
over_face = lambda p: (p[:, 2] > 1.0) & (np.abs(p[:, 0]) < 0.55)


def short(kit, faces):
    """Cropped at the sides, a little longer on top, brushed forward and up."""
    g = Grow(kit, "hair_short", faces)
    rise = lambda far: smoothstep(-0.04, 0.26, far)
    at = shell(g, 24, thin=0.22, thick=lambda p, far: (0.055 + 0.10 * smoothstep(7.45, 8.0, p[:, 1]) + (0.09 + 0.10 * front(p)) * high(p)) * rise(far), rough=0.26)
    locks(g, at, (0.5, 5.4), 58, length=3.1, wide=0.125, lift=0.055, where=lambda p: p[1] > 7.90, off=(0.05, -0.02), drift=0.28)
    return g.done()


def swept(kit, faces):
    """Parted on the left and combed over, longer on top."""
    g = Grow(kit, "hair_swept", faces)
    rise = lambda far: smoothstep(-0.03, 0.22, far)
    at = shell(g, 8, thin=0.24, thick=lambda p, far: (0.07 + 0.09 * smoothstep(7.4, 7.9, p[:, 1]) + (0.12 + 0.16 * front(p) + 0.06 * smoothstep(0.5, -0.6, p[:, 0])) * high(p)) * rise(far), aside=27, rough=0.30)
    locks(g, at, (0.3, 5.8), 58, length=3.5, wide=0.15, lift=0.05, where=lambda p: p[1] > 7.80, off=(0.05, 0.03), drift=0.30)
    return g.done()


def curls(kit, faces):
    """Short curls all over."""
    g = Grow(kit, "hair_curls", faces)
    rise = lambda far: smoothstep(-0.05, 0.24, far)
    at = shell(g, 18, lambda p, far: (0.13 + 0.10 * smoothstep(7.5, 8.1, p[:, 1]) + 0.07 * high(p) * front(p)) * rise(far), rough=0.55, u=0.8)
    locks(g, at, (0.5, 6.6), 92, length=2.1, wide=0.15, lift=0.085, where=lambda p: p[1] > 7.6, off=(0.09, 0.02), drift=0.9)
    return g.done()


def _fringed(p, far):
    """Grown-out hair: fuller beside and behind."""
    return 0.13 + 0.09 * smoothstep(8.2, 7.6, p[:, 1]) * smoothstep(0.9, 0.3, p[:, 2]) + 0.05 * high(p)


def _full(p, far):
    """The same, off the forehead."""
    return _fringed(p, far) * np.where(over_face(p), smoothstep(-0.04, 0.25, far), 1.0)


def bob(kit, faces):
    """To the jaw, with bangs to the brows, the ends turned in a little."""
    g = Grow(kit, "hair_bob", faces)

    def ends(turn):
        if turn < 50:
            low = 1 + 0.12 * smoothstep(25, 50, turn)
            return [(0.05, 0.10 * low, 1.0), (0.09, 0.21 * low, 1.0), (0.11, 0.32 * low, 0.80), (0.11, 0.44 * low, 0.0)]
        back = smoothstep(80, 150, turn)
        low = 1.05 - 0.35 * back + 0.05 * smoothstep(75, 55, turn)
        return [(0.03, 0.30 * low, 1.0), (0.02 - 0.02 * back, 0.58 * low, 1.0), (-0.03 - 0.05 * back, 0.84 * low, 0.92), (-0.13 - 0.09 * back, 1.06 * low, 0.0)]

    at = shell(g, 6, _fringed, line=LONGER, aside=6, rough=0.20, thin=0.24, hang=ends, straight=0.92)
    locks(g, at, (0.6, 5.0), 18, length=3.4, wide=0.21, lift=0.034, where=lambda p: p[1] > 7.95)
    locks(g, at, (6.0, 9.0), 22, length=2.4, wide=0.22, lift=0.034, where=lambda p: p[2] < 0.9, bends=2)
    return g.done()


def _long(turn):
    if turn < 53:
        return None
    back = smoothstep(85, 140, turn)
    # Down beside the neck to the collar bones; onto the back.
    side = [(0.02, 0.35, 1.0), (0.03, 0.75, 1.0), (0.05, 1.15, 1.0), (0.12, 1.50, 1.0), (0.22, 1.80, 0.75), (0.28, 2.08, 0.0)]
    behind = [(0.0, 0.32, 1.0), (0.0, 0.68, 1.0), (0.03, 1.05, 1.0), (0.10, 1.48, 1.0), (0.17, 1.98, 0.85), (0.20, 2.48, 0.0)]
    return [tuple(x * (1 - back) + y * back for x, y in zip(a, b)) for a, b in zip(side, behind)]


def long(kit, faces):
    """Past the shoulders behind, to the collar bones in front."""
    g = Grow(kit, "hair_long", faces)
    # Parted from the hairline to the crown, a little to one side.
    at = shell(g, -20, _full, line=LONGER, aside=7, parted=34, rough=0.20, thin=0.24, hang=_long, straight=1.0, ends=0.30)
    locks(g, at, (0.6, 5.0), 18, length=3.6, wide=0.21, lift=0.034, where=lambda p: p[1] > 7.95)
    locks(g, at, (6.5, 11.5), 28, length=2.8, wide=0.26, lift=0.042, where=lambda p: p[2] < 0.9, bends=2)
    return g.done()


SLICK = lambda p, far: (0.055 + 0.03 * high(p)) * smoothstep(-0.03, 0.14, far)


def ponytail(kit, faces):
    g = Grow(kit, "hair_tail", faces)
    at = shell(g, 72, SLICK, rough=0.35, ragged=0.05, thin=0.30)
    locks(g, at, (3.0, 6.5), 12, length=2.6, wide=0.13, lift=0.03, off=(0.03, 0.10))
    way = [(0, 0.0, 0.0), (0, 0.06, -0.16), (0, 0.0, -0.32), (0, -0.25, -0.44), (0, -0.60, -0.47), (0, -1.00, -0.45), (0, -1.40, -0.43), (0, -1.75, -0.42)]
    tail(g, ([0, 0.30, -0.95], 0.06), way, [0.11, 0.17, 0.24, 0.28, 0.29, 0.26, 0.20, 0.09])
    return g.done()


def bun(kit, faces):
    g = Grow(kit, "hair_bun", faces)
    at = shell(g, 40, SLICK, rough=0.35, ragged=0.05, thin=0.30)
    locks(g, at, (4.0, 6.8), 14, length=2.4, wide=0.12, lift=0.03, off=(0.03, 0.12))
    ball(g, ([0, 0.76, -0.64], 0.20), 0.33, (1.0, 0.92, 1.0))
    return g.done()


def low_bun(kit, faces):
    g = Grow(kit, "hair_knot", faces)
    at = shell(g, 98, SLICK, rough=0.35, ragged=0.05, thin=0.30)
    locks(g, at, (4.0, 6.8), 14, length=2.4, wide=0.12, lift=0.03, off=(0.03, 0.12))
    ball(g, ([0, -0.14, -0.99], 0.17), 0.29, (1.1, 0.95, 0.85))
    return g.done()


def buzz(kit, faces):
    g = Grow(kit, "hair_buzz", faces)
    shell(g, 24, lambda p, far: 0.030 * smoothstep(-0.02, 0.08, far) + 0.012, rough=0.0, ragged=0.02, thin=0.22)
    return g.done()


def crew(kit, faces):
    """Clipped short at the sides, half a finger long on top."""
    g = Grow(kit, "hair_crew", faces)
    top = lambda p: smoothstep(7.70, 8.05, p[:, 1])
    at = shell(g, 24, lambda p, far: (0.026 + (0.075 + 0.045 * front(p)) * top(p)) * smoothstep(-0.03, 0.16, far) + 0.010, rough=0.16, ragged=0.02, thin=0.30)
    locks(g, at, (0.5, 5.0), 30, length=1.4, wide=0.15, lift=0.035, where=lambda p: p[1] > 8.0, off=(0.03, -0.01))
    return g.done()


def hawk(kit, faces):
    """Short all around, brushed up to a ridge along the middle."""
    g = Grow(kit, "hair_hawk", faces)
    crest = lambda p: np.exp(-((p[:, 0] / 0.30) ** 2)) * smoothstep(7.55, 8.05, p[:, 1])
    at = shell(g, 30, lambda p, far: (0.045 + (0.22 + 0.10 * front(p)) * crest(p)) * smoothstep(-0.03, 0.20, far) + 0.008, rough=0.26, thin=0.22)
    locks(g, at, (0.8, 5.6), 56, length=1.2, wide=0.18, lift=0.055, where=lambda p: abs(p[0]) < 0.30 and p[1] > 7.9, off=(0.05, -0.02), drift=0.7)
    return g.done()


def ring(kit, faces):
    """What is left around a bald head."""
    g = Grow(kit, "hair_ring", faces)
    top = [(0, 9.0), (46, 0.50), (62, 0.62), (90, 0.72), (130, 0.68), (180, 0.62)]
    at = shell(g, 24, lambda p, far: 0.075 * smoothstep(-0.02, 0.16, far), rough=0.3, ragged=0.03, rows=(0.10, 0.40, 0.48, 0.56, 0.64, 0.72, 0.81, 0.91, 1.0))
    # Bare above a line around the back of the head.
    v = g.kit.ref.v
    for i, r in enumerate(at):
        p = mo.Mix(g.idx[1 + i], g.w_[1 + i])(v)
        a, h = np.array(top, float).T
        y = p[:, 1] - eyes(kit)
        ang = np.degrees(np.arctan2(np.abs(p[:, 0]), p[:, 2] - AXIS))
        less = smoothstep(0.10, -0.30, y - np.interp(ang, a[1:], h[1:])) * smoothstep(44, 54, ang)
        g.tone_[1 + i] = g.tone_[1 + i] * less
        g.near[1 + i] = g.near[1 + i] * less[:, None]
    g.tone_[0] = np.zeros(1)
    grid = g.grids[-1]
    t = np.concatenate(g.tone_)[grid.ids]
    grid.on = np.maximum(np.maximum(t[:-1, :-1], t[1:, :-1]), np.maximum(t[:-1, 1:], t[1:, 1:])) > 0.02
    grid.top = None
    grid.near, grid.far = [1, 3, 5, 7, 8], [2, 5, 8]
    return g.done()


def _coily(kit, faces, name, line, high, roll, rise):
    """A head of coils `high(p)` thick; its edge rolls under over `roll`; what
    stands out of it, `rise` at a time."""
    g = Grow(kit, name, faces)
    # (A little uneven, but round as a whole.)
    bumps = lambda p: 0.018 * (np.sin(p[:, 0] * 9 + p[:, 1] * 7) + np.sin(p[:, 2] * 8 - p[:, 1] * 6))
    edge = lambda far: np.sqrt(1 - (1 - np.clip(far / roll, 0, 1)) ** 2)
    shell(g, 14, lambda p, far: (high(p) + bumps(p)) * edge(far) + 0.02, line=line, rough=0.03, ragged=0.04, thin=0.10, u=1.0, rows=(0.12, 0.28, 0.44, 0.58, 0.70, 0.80, 0.89, 0.96, 1.0))
    fuzz(g, ((rise, 0.58), (2 * rise, 0.40), (3 * rise, 0.24)))
    return g.done()


def afro(kit, faces):
    """Grown out into a ball."""
    return _coily(kit, faces, "hair_afro", ROUND, lambda p: np.maximum(1.46 - np.linalg.norm(p - CENTER, axis=1), 0.2), 0.42, 0.055)


def coils(kit, faces):
    """Kept short: close at the sides, fuller on top."""
    return _coily(kit, faces, "hair_coils", SHORT, lambda p: 0.11 + 0.13 * smoothstep(7.55, 8.10, p[:, 1]), 0.24, 0.032)


def mohawk(kit, faces):
    """A strip that stands up along the middle over shaved sides."""
    g = Grow(kit, "hair_mohawk", faces)
    shell(g, 24, lambda p, far: 0.030 * smoothstep(-0.02, 0.08, far) + 0.012, rough=0.0, ragged=0.02, thin=0.22)
    n = 25
    # From the hairline to the nape.
    f = np.linspace(0, 1, n)
    tall = lambda f: np.interp(f, [0, 0.08, 0.35, 0.75, 1.0], [0.16, 0.38, 0.52, 0.30, 0.08])
    wide = lambda f: np.interp(f, [0, 0.12, 0.8, 1.0], [0.13, 0.19, 0.16, 0.06])

    def ray(f):
        a = np.radians(52 - 180 * np.asarray(f, float))
        return np.stack([np.zeros(len(a)), np.cos(a), np.sin(a)], 1)

    dirs = ray(f)
    m, p = g.scalp.hits(dirs)
    # (Its top is strands' ends: it thins out from half way up.)
    sec = [(-1.0, -0.02, 0.45), (-1.0, 0.25, 1.0), (-0.80, 0.52, 0.80), (-0.45, 0.78, 0.45), (0.0, 1.0, 0.0), (0.45, 0.78, 0.45), (0.80, 0.52, 0.80), (1.0, 0.25, 1.0), (1.0, -0.02, 0.45)]
    K = len(sec)
    # (Its strands stand: they run up its sides, not along it.)
    run = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(p, axis=0), axis=1))]) * 0.1
    lock = noise(g.rng, n, 0.8)
    near, out, tone, uv = [], [], [], []
    for i in range(n):
        for x, y, t in sec:
            near.append(np.array([x * wide(f[i]), 0, 0]) + dirs[i] * (y * tall(f[i]) * (1 + 0.16 * lock[i] * y)))
            out.append(unit(np.array([x, 0, 0]) + dirs[i] * (0.25 + y)))
            tone.append(t * (1.0 if 0 < i < n - 1 else 0.3))
            uv.append([run[i], y * tall(f[i]) * 0.1])
    rows_grid(g, mo.Mix(np.repeat(m.idx, K, 0), np.repeat(m.w, K, 0)), np.array(near), 0, np.array(out), np.array(tone), uv, (n, K), list(range(0, n, 3)), [1, 9, n - 3])
    # Spikes: blades that stand in it, leaning a little apart.
    many = 80
    at = (np.arange(many) + g.rng.uniform(0.1, 0.9, many)) / many * 0.94 + 0.02
    d = ray(at)
    m, _ = g.scalp.hits(d)
    for i in range(many):
        fore = np.array([0.0, -d[i][2], d[i][1]])
        x = g.rng.uniform(-0.75, 0.75)
        up = unit(d[i] + np.array([0.45 * x, 0, 0]) + fore * g.rng.uniform(-0.16, 0.22))
        s = unit(np.cross(up, g.rng.normal(size=3) * [0.35, 0.35, 0.35] + [1.0, 0, 0]))
        high = tall(at[i]) * g.rng.uniform(0.85, 1.25)
        half = g.rng.uniform(0.07, 0.13)
        root = np.array([x * wide(at[i]), 0, 0])
        pts, uvs, o = [], [], []
        for k, y in enumerate((0.15, 0.50, 0.80, 1.0)):
            for e in (-1, 1):
                pts.append(root + up * high * y + s * e * half * (1.0, 1.0, 0.8, 0.35)[k])
                uvs.append([LOCK_AT + e * LOCK_HALF, at[i] + high * y * 0.1])
                o.append(unit(np.array([np.sign(x) * 0.8, 0, 0]) + d[i] * (0.25 + y)))
        t = np.array([[2 * k, 2 * k + 1, 2 * k + 3] for k in range(3)] + [[2 * k, 2 * k + 3, 2 * k + 2] for k in range(3)])
        a = g.add(mo.Mix(np.repeat(m.idx[i : i + 1], 8, 0), np.repeat(m.w[i : i + 1], 8, 0)), np.array(pts), 0, np.array(o), np.repeat([1.0, 0.9, 0.55, 0.0], 2))
        g.loose.append((t + a, np.array(uvs)[t]))
    return g.done()


def _under_hat(g, far):
    """Nothing of it where any hat covers it."""
    grid, n = g.grids[0], len(ROWS)
    p = g.all()[0](g.kit.ref.v)
    hid = (np.minimum(inside(g.kit, p, CAP), inside(g.kit, p, BEANIE)) > 0)[grid.ids]
    grid.on = grid.on & ~(hid[:-1, :-1] & hid[1:, :-1] & hid[:-1, 1:] & hid[1:, 1:])
    first = int(np.argmax(grid.on.any(1)))
    grid.top, grid.near, grid.far = None, list(range(first, n)) + [r for r in grid.near if r >= n], far


def flat(kit, faces):
    """Short hair under a hat."""
    g = Grow(kit, "hair_flat", faces)
    shell(g, 24, lambda p, far: (0.026 + 0.03 * smoothstep(7.5, 7.1, p[:, 1])) * smoothstep(-0.03, 0.12, far), rough=0.20)
    _under_hat(g, [5, 7])
    return g.done()


def _long_pressed(turn):
    """As `_long`, closer to the neck and none of it before the ears."""
    return None if turn < 62 else [(o - x, d, t) for (o, d, t), x in zip(_long(turn), (0.02, 0.06, 0.09, 0.08, 0.04, 0.02))]


def flat_long(kit, faces):
    """Long hair under a hat."""
    g = Grow(kit, "hair_flatlong", faces)
    shell(g, -20, lambda p, far: 0.026 + 0.12 * smoothstep(7.60, 7.20, p[:, 1]), line=LONGER, aside=0, rough=0.10, hang=_long_pressed, straight=0.45)
    _under_hat(g, [5, len(g.grids[0].ids) - 1])
    return g.done()


def beard(kit, faces):
    """A full beard, trimmed: over the jaw from ear to ear, around the mouth."""
    g = Grow(kit, "beard", faces)
    v, M = kit.ref.v, 33
    o = np.array([0.0, 6.85, 0.55])
    e = eyes(kit)
    turn = np.radians(np.linspace(-77, 77, M))
    a = np.abs(np.degrees(turn))
    # Its upper edge beside the ears, on the cheeks and under the nose; its
    # lower one under the jaw.
    upper = np.interp(a, [0, 9, 17, 24, 34, 50, 68, 84], [-0.47, -0.47, -0.52, -0.66, -0.74, -0.58, -0.26, 0.02]) + e
    lower = np.interp(a, [0, 25, 50, 68, 84], [6.16, 6.20, 6.34, 6.55, 6.80])
    ids, tones, uv = [], [], []
    for r, f in enumerate((0, 0.045, 0.09, 0.14, 0.22, 0.34, 0.48, 0.64, 0.82, 1.0)):
        y = upper * (1 - f) + lower * f
        d = np.stack([np.sin(turn) * 0.95, y - o[1], np.cos(turn) * 0.95], 1)
        m, p = g.scalp.hits(unit(d), o)
        out = unit(p - o)
        side = np.minimum(1.0, (77 - a) / 7)
        lip = np.hypot(p[:, 0] / 0.26, (p[:, 1] - kit.mouth[1] - 0.03) / 0.135)
        # (Under the nose it begins at once: there is little room for it.)
        begin = np.where(a < 24, smoothstep(0, 0.045, f), smoothstep(0, 0.12, f))
        tone = begin * smoothstep(1.0, 0.80, f) * side * smoothstep(0.94, 1.14, lip)
        thick = (0.05 + 0.10 * smoothstep(0.25, 0.7, f) * smoothstep(60, 20, a)) * smoothstep(0, 0.5, tone) + 0.006
        ids.append(g.add(m, out * thick[:, None], 0, out, tone) + np.arange(M))
        tones.append(tone)
        uv.append(np.stack([np.linspace(0, 0.24, M), np.full(M, f * 0.11)], 1))
    t = np.array(tones)
    on = np.maximum(np.maximum(t[:-1, :-1], t[1:, :-1]), np.maximum(t[:-1, 1:], t[1:, 1:])) > 0.02
    grid = Grid(np.array(ids), np.array(uv), on)
    grid.near, grid.far = [0, 2, 4, 6, 7, 9], None  # (Nobody sees one from far.)
    g.grids.append(grid)
    return g.done()


def sewn_on(kit, off, turn):
    """Places on the cloth of the hoodie, `off` outside its neckline and `turn`
    degrees around the neck (0 in front): shares of the source's vertices, the
    way the cloth faces, and the weights of the bones it goes with."""
    suit = kit.ref.cc
    m, tris = piece(kit, wd.neckline(kit, suit, *wd.HOODIE_NECK) - off)
    p = m(suit)
    loop = np.array(max(mo.loops(tris), key=lambda l: p[l, 1].mean()))
    c = kit.ref.h("neck") + [0, 0, 0.10]
    a = np.degrees(np.arctan2(p[loop, 0] - c[0], p[loop, 2] - c[2]))
    order = np.argsort(a)
    a, loop = a[order], loop[order]
    a, loop = np.concatenate([a[-1:] - 360, a, a[:1] + 360]), np.concatenate([loop[-1:], loop, loop[:1]])
    i = np.clip(np.searchsorted(a, turn) - 1, 0, len(a) - 2)
    f = (turn - a[i]) / np.maximum(a[i + 1] - a[i], 1e-9)
    on = m.then(mo.Mix(np.stack([loop[i], loop[i + 1]], 1), np.stack([1 - f, f], 1)))
    return kit.cc.then(on), unit(on(kit.ref.nc)), on(kit.w)


def hood(kit, faces):
    """The hood of a hoodie, up: a dome over the head, its cloth falling from
    there onto the neckline it is sewn to, open around the face."""
    g = Grow(kit, "hood", faces)
    M, e = AROUND, eyes(kit)
    mid = np.array([0.0, 7.45, 0.34])
    az = np.linspace(180, -180, M + 1)[:-1]  # From behind, around by the left.
    a = np.abs(az)
    # Columns nearer to the front end over the forehead. (The last that does
    # not is an even one: the near level has every other.)
    FACE = 50.0
    face = a < FACE
    # How far the dome reaches: ahead over the forehead, aside, behind.
    ahead = np.where(a < 90, 1.27, 1.20)
    wide = lambda rad: np.stack([np.sin(rad) * 1.0, np.cos(rad) * ahead], 1)
    brow = e + np.interp(a, [0, 20, 40, FACE], [0.66, 0.64, 0.46, 0.09])
    rows, ups = [], (0.10, 0.22, 0.34, 0.46, 0.58, 0.70, 0.81, 0.91, 1.0)
    for f in ups:
        # Down the dome to the brow line (or to its middle, beside and behind).
        low = np.arccos(np.clip((np.where(face, brow, mid[1]) - mid[1]) / 1.20, -1, 1))
        phi = low * f
        flat = wide(np.radians(az)) * np.sin(phi)[:, None]
        rows.append(np.stack([flat[:, 0], mid[1] + np.cos(phi) * 1.20 + 0.0 * a, mid[2] + flat[:, 1]], 1))
    # From there down to the seam, where its two edges nearly meet; over the
    # neck band, and into the cloth beyond it, so that no gap opens in any body
    # or pose.
    GAP, v = 13.0, kit.ref.v
    turn = np.sign(az) * (180 - (180 - a) * (180 - GAP) / (180 - FACE))
    turn = np.where(face, np.sign(az + 1e-9) * GAP, turn)
    seams = [(sewn_on(kit, off, turn), lift) for off, lift in ((0.03, 0.27), (0.22, 0.17), (0.32, -0.04))]
    seat = [m(v) + n * lift for (m, n, _), lift in seams]
    d, s = rows[-1], seat[0]
    far = np.linalg.norm(s - d, axis=1, keepdims=True)
    fall = np.array([0, -1.0, 0]) * far
    # (It lands on the shoulders; in front it hangs.)
    lands = unit(np.array([0, -1.0, 0]) + unit((s - kit.ref.h("neck")) * [1, 0, 1]) * (0.75 * smoothstep(40, 110, a))[:, None]) * far * 0.75
    downs = (0.14, 0.29, 0.45, 0.61, 0.76, 0.89, 1.0)
    for f in downs:
        rows.append(d * (1 + 2 * f) * (1 - f) ** 2 + fall * f * (1 - f) ** 2 + s * f * f * (3 - 2 * f) + lands * f * f * (f - 1))
    rows += seat[1:]
    # Where each row goes with the head, and where with the neckline.
    sewn = np.concatenate([np.zeros(len(ups)), smoothstep(0.0, 1.0, np.array(downs)), [1.0, 1.0]])
    follows = np.concatenate([np.zeros(len(ups)), smoothstep(0.10, 0.95, np.array(downs)), [1.0, 1.0]])
    at_seam = lambda r: seams[max(r - (len(rows) - 3), 0)][0]
    weights = []

    def hold(p, r, cols):
        """Each place of row `r` as an offset from the head's surface, the
        lower ones more and more from the seam's."""
        up = p.copy()
        up[:, 1] = np.maximum(p[:, 1], 6.75)
        m, _ = g.scalp.hits(unit(up - CENTER))
        to, _, w = at_seam(r)
        mix = mo.Mix(np.concatenate([m.idx, to.idx[cols]], 1), np.concatenate([m.w * (1 - sewn[r]), to.w[cols] * sewn[r]], 1))
        w = w[cols] * follows[r]
        w[:, rg.INDEX["head"]] += 1 - follows[r]
        weights.append(w)
        return mix, p - mix(v)

    top = np.array([mid + [0, 1.20, 0]])
    mix, off = hold(top, 0, np.array([0]))
    top_id = g.add(mix, off, 0, np.array([[0, 1.0, 0]]), 1.0)
    ids, uv, run = [], [], 0.0
    for r, p in enumerate(rows):
        mix, off = hold(p, r, np.arange(M))
        out = unit((p - mid) * [1, 0.25 if r >= len(ups) else 1.0, 1])
        ids.append(g.add(mix, off, 0, out, 1.0) + np.arange(M))
        run += np.linalg.norm(p - (rows[r - 1] if r else top), axis=1)[~face].mean() * 0.1
        uv.append(np.stack([np.arange(M + 1) * 0.62 / M, np.full(M + 1, run)], 1))
    I = np.array([np.append(x, x[0]) for x in ids])
    has = ~face
    below = len(rows) - len(ups)
    on = np.array([np.ones(M, bool)] * (len(ups) - 1) + [has & np.roll(has, -1)] * below)
    whole = np.array([False] * (len(ups) - 1) + [True] * below)
    grid = Grid(I, np.array(uv), on, top_id, HOOD, whole)
    grid.near, grid.far = [1, 3, 5, 8, 11, 13, 15, 17], None  # (Only near figures put it up.)
    g.grids.append(grid)
    # The edge around the face, turned in.
    c = np.nonzero(face)[0]
    first, last = c.min() - 1, c.max() + 1
    n0 = len(ups) - 1
    path = [(r, first) for r in range(len(rows) - 1, n0, -1)] + [(n0, x) for x in range(first, last + 1)] + [(r, last) for r in range(n0 + 1, len(rows))]
    q = np.array([rows[r][x] for r, x in path])
    inward = unit(np.stack([-q[:, 0], np.clip(q[:, 1], 6.1, mid[1] - 0.3) - q[:, 1], 0 * q[:, 0]], 1))
    n = len(path)
    ring = []
    run = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(q, axis=0), axis=1))]) * 0.1
    for r, (into, back) in enumerate(((0.0, 0.0), (0.03, 0.035), (0.075, 0.01), (0.075, -0.20))):
        x = q + inward * into + np.array([0, 0, 1.0]) * back
        held = [hold(x[i : i + 1], row, np.array([col])) for i, (row, col) in enumerate(path)]
        mix = mo.Mix(np.concatenate([m.idx for m, _ in held]), np.concatenate([m.w for m, _ in held]))
        ring.append(g.add(mix, x - mix(v), 0, unit(np.array([0, 0, 1.0]) + inward * (0.6 if r > 1 else -0.5)), 1.0) + np.arange(n))
    edge = Grid(np.array(ring), np.array([np.stack([run, np.full(n, x)], 1) for x in (0, 0.006, 0.012, 0.03)]), np.ones((3, n - 1), bool), None, HOOD)
    edge.near, edge.far = [0, 2, 3], None
    g.grids.append(edge)
    g.done()
    g.w = np.concatenate(weights)
    g.w /= g.w.sum(1, keepdims=True)
    return g


# Name -> how it is made. The levels come with it.
STYLES = {
    "hair_short": short, "hair_swept": swept, "hair_curls": curls, "hair_bob": bob, "hair_long": long, "hair_tail": ponytail, "hair_bun": bun, "hair_knot": low_bun,
    "hair_buzz": buzz, "hair_ring": ring, "hair_afro": afro, "hair_coils": coils, "hair_mohawk": mohawk, "hair_crew": crew, "hair_hawk": hawk, "hair_flat": flat, "hair_flatlong": flat_long, "beard": beard, "hood": hood,
}
