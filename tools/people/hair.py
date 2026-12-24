"""[r45-people] Hair: a style is a grid that follows the strands from where they
part (a pole on the skull) to the hairline, thick or thin as the style is cut,
its edge thinning out strand by strand (the shader cuts it by `tone`: 1 all of
the hair, 0 none). Long hair runs on below the hairline; locks lie loose over
it; a bun and a tail are grids of their own.

Every vertex is a place on the head's own surface and an offset from it, so it
sits on every head."""

import numpy as np

import meshops as mo
import rig as rg
from cuts import smoothstep, unit
from parts import SHORT, fine, hairline

CENTER = np.array([0.0, 7.55, 0.40])  # the middle of the skull on the reference
EYES = 7.356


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
                c = v[t].mean(1) - o
                j = int(np.argmax((c @ d) / np.linalg.norm(c, axis=1)))
                x[j], y[j] = 1 / 3, 1 / 3
            idx[i], w[i] = t[j], [1 - x[j] - y[j], x[j], y[j]]
        m = mo.Mix(idx, w)
        return m, m(v)


class Grow:
    """The making of a head of hair: vertices (shares of the head's, an offset
    that grows as heads do and one that grows as people do), faces with
    texture coordinates in meters (across the strands, along them)."""

    def __init__(self, kit, name, faces):
        self.kit, self.name = kit, name
        self.scalp = Scalp(kit, faces)
        self.idx, self.w_, self.near, self.long, self.out, self.tone_ = [], [], [], [], [], []
        self.f, self.uv_, self.b = [], [], []
        self.n = 0
        self.rng = np.random.default_rng(sum(map(ord, name)))

    def add(self, mix, near, long, out, tone, faces, uv, band=0):
        """`faces` count from the new vertices; `uv` per vertex, or per face
        corner. Returns the first new vertex."""
        at = self.n
        self.idx.append(mix.idx)
        self.w_.append(mix.w)
        for to, x in ((self.near, near), (self.long, long), (self.out, out)):
            to.append(np.broadcast_to(np.asarray(x, float), (len(mix.idx), 3)))
        self.tone_.append(np.broadcast_to(np.asarray(tone, float), (len(mix.idx),)))
        faces = np.asarray(faces, int)
        self.f.append(faces + at)
        self.uv_.append(uv[faces] if uv.ndim == 2 else uv)
        self.b.append(np.full(len(faces), band))
        self.n += len(mix.idx)
        return at

    def done(self):
        k = max(i.shape[1] for i in self.idx)
        pad = lambda l: np.concatenate([np.pad(x, ((0, 0), (0, k - x.shape[1]))) for x in l])
        self.mix = mo.Mix(pad(self.idx), pad(self.w_)).pack()
        self.near, self.long, self.out = (np.concatenate(x) for x in (self.near, self.long, self.out))
        self.tone, self.tris, self.uv, self.band = (np.concatenate(x) for x in (self.tone_, self.f, self.uv_, self.b))
        self.w = np.zeros((self.n, len(rg.BONES)))
        self.w[:, rg.INDEX["head"]] = 1
        # What hangs below the jaw goes with the neck and the back a little.
        y = self.mix(self.kit.ref.v)[:, 1] + self.near[:, 1] + self.long[:, 1]
        low = 0.75 * smoothstep(6.4, 5.0, y)
        self.w[:, rg.INDEX["head"]] -= low
        self.w[:, rg.INDEX["chest"]] += low
        q = self.place(self.kit.ref)
        # Faces look out, as their vertices do.
        n = np.cross(q[self.tris[:, 1]] - q[self.tris[:, 0]], q[self.tris[:, 2]] - q[self.tris[:, 0]])
        back = (n * self.out[self.tris].sum(1)).sum(1) < 0
        self.tris[back], self.uv[back] = self.tris[back][:, ::-1], self.uv[back][:, ::-1]
        return self

    def place(self, s):
        return self.mix(s.v) + self.near * s.k**0.5 + self.long * s.k

    def shape(self, s):
        q = self.place(s)
        # Lit as a rounded whole, a little by each lock.
        n = mo.vertex_normals(q, self.tris)
        n = np.where((n * self.out).sum(1, keepdims=True) < 0, -n, n)
        return q, unit(n * 0.55 + self.out * 0.75)


def noise(rng, n, about, spread=1.0):
    """`n` values around a ring, smooth over `about` of them, of size 1."""
    x = rng.normal(size=n)
    f = np.fft.rfft(x)
    k = np.arange(len(f))
    f *= np.exp(-((k * about / n) ** 2) * spread)
    f[0] = 0
    x = np.fft.irfft(f, n)
    return x / max(np.abs(x).max(), 1e-9)


def shell(g, tilt, thick, line=SHORT, columns=40, rows=(0.10, 0.24, 0.38, 0.52, 0.66, 0.78, 0.88, 0.95, 1.0), aside=0.0, rough=0.16, ragged=0.03, thin=0.16, hang=None, u=0.62):
    """The hair on the skull. `tilt`: how far behind the top the strands start
    (degrees; `aside` to the left); `thick(p, far)`: at places on the skull,
    `far` from the hairline; `rough`: how much locks stand out; `thin`: how
    far in the edge is less than all hair. `hang(turn)`: for the columns by
    their angle from the face (0 to 180): None, or rows of (out, down, tone)
    that go on below the hairline."""
    kit, rng = g.kit, g.rng
    t, a = np.radians(tilt), np.radians(aside)
    pole = unit(np.array([np.sin(a), np.cos(t) * np.cos(a), -np.sin(t) * np.cos(a)]))
    ahead = unit(np.array([0, 0, 1.0]) - pole * pole[2])
    left = np.cross(pole, ahead)
    M = columns
    # (From behind, so the seam of the texture is there.)
    az = np.pi + np.arange(M) * 2 * np.pi / M
    side = np.outer(np.cos(az), ahead) + np.outer(np.sin(az), left)
    dirs = lambda phi: pole * np.cos(phi)[:, None] + side * np.sin(phi)[:, None]
    # Each column ends at the hairline.
    steps = np.radians(np.arange(8, 150, 2.0))
    above = np.array([hairline(kit, g.scalp.hits(dirs(np.full(M, x)))[1], line) for x in steps])
    end = np.zeros(M)
    for j in range(M):
        i = int(np.argmax(above[:, j] < 0)) if (above[:, j] < 0).any() else len(steps) - 1
        lo, hi = above[max(i - 1, 0), j], above[i, j]
        end[j] = steps[max(i - 1, 0)] + (steps[1] - steps[0]) * np.clip(lo / max(lo - hi, 1e-6), 0, 1)
    end = end + noise(rng, M, 2.0) * ragged
    lock = noise(rng, M, 1.6)
    pm, pp = g.scalp.hits(pole[None])
    top = unit(pp - CENTER)
    g.add(pm, top * thick(pp, np.array([9.0]))[:, None], 0, top, 1.0, np.zeros((0, 3), int), np.zeros((1, 2)))
    at, mixes, tones = [], [], []
    turn = None
    for r, f in enumerate(rows):
        m, p = g.scalp.hits(dirs(end * f))
        out = unit(p - CENTER)
        far = end * (1 - f) * 0.9
        # Locks run down the strands and drift a little.
        swell = 1 + rough * np.interp(np.arange(M) + 1.2 * np.sin(r * 1.3), np.arange(M + 1), np.append(lock, lock[0]), period=M) * smoothstep(0.0, 0.3, far)
        if f == 1.0:
            turn = np.abs(np.degrees(np.arctan2(p[:, 0], p[:, 2] - 0.42)))
        tone = smoothstep(-0.02, thin, far)
        mixes.append(m)
        at.append(g.add(m, out * (thick(p, far) * swell)[:, None], 0, out, tone, np.zeros((0, 3), int), np.zeros((1, 2))))
        tones.append(tone)
    span = np.arange(M + 1) * 2 * np.pi / M * u * 0.1
    down = [end * f * 0.09 for f in rows]
    faces, uvs = [], []

    def join(a, b, va, vb, keep=None):
        for j in range(M):
            if keep is not None and not keep[j]:
                continue
            k = (j + 1) % M
            q = [(a + j, (span[j], va[j])), (a + k, (span[j + 1], va[k])), (b + k, (span[j + 1], vb[k])), (b + j, (span[j], vb[j]))]
            for tri in ((0, 1, 2), (0, 2, 3)):
                faces.append([q[i][0] for i in tri])
                uvs.append([q[i][1] for i in tri])

    first = at[0]
    for j in range(M):
        faces.append([first - 1, first + j, first + (j + 1) % M])
        uvs.append([(span[j] + span[1] / 2, 0.0), (span[j], down[0][j]), (span[j + 1], down[0][(j + 1) % M])])
    for r in range(len(rows) - 1):
        join(at[r], at[r + 1], down[r], down[r + 1])
    if hang is not None:
        # The columns whose hair goes on, and what each does.
        spec = [hang(x) for x in turn]
        on = np.array([x is not None for x in spec])
        K = max(len(x) for x in spec if x is not None)
        q0 = mixes[-1](kit.ref.v)
        level = unit((q0 - CENTER) * [1, 0, 1])
        # Hair that goes on has no thin edge at the hairline.
        for r in range(len(rows)):
            g.tone_[-len(rows) + r] = np.where(on, 1.0, tones[r])
        last, vlast = at[-1], down[-1]
        wave = noise(rng, M, 1.4)
        for k in range(K):
            o = np.array([x[k][0] if x else 0.0 for x in spec]) + 0.035 * wave * np.sin(k * 1.1 + 1)
            d = np.array([x[k][1] if x else 0.0 for x in spec]) + (0.10 * noise(rng, M, 1.2) if k == K - 1 else 0.0)
            tone = np.array([x[k][2] if x else 0.0 for x in spec])
            # The strands beside the face are fewer.
            edge = on & ~(np.roll(on, 1) & np.roll(on, -1))
            tone = np.where(edge, np.minimum(tone, 0.55), tone)
            here = g.add(mixes[-1], g.near[-1] * 0 + _of(g, at[-1], M), level * o[:, None] - np.outer(d, [0, 1.0, 0]), unit(level + [0, 0.12, 0]), tone, np.zeros((0, 3), int), np.zeros((1, 2)))
            v = down[-1] + d * 0.1
            join(last, here, vlast, v, on & np.roll(on, -1))
            last, vlast = here, v
    g.f.append(np.array(faces))
    g.uv_.append(np.array(uvs, float))
    g.b.append(np.zeros(len(faces), int))
    return at


def _of(g, first, count):
    """The offsets of vertices already there."""
    near = np.concatenate(g.near)
    return near[first : first + count]


def locks(g, at, columns, rows, many, length=3.0, wide=0.17, lift=0.05, where=None, off=(0.0, 0.0), drift=0.6, band=0, tip=0.0):
    """Loose locks over a shell: each starts at a random place of its grid and
    follows the strands for `length` rows, lifting off a little; past the edge
    it goes on by itself, out and down by `off` a row."""
    rng = g.rng
    idx, w, near, long = (np.concatenate([np.pad(x, ((0, 0), (0, 4 - x.shape[1]))) if x.shape[1] < 4 else x[:, :4] for x in l]) for l in (g.idx, g.w_, g.near, g.long))
    out = np.concatenate(g.out)
    v = g.kit.ref.v
    R = len(at)
    row_of = lambda r, c: at[r] + c % columns
    made = 0
    for _ in range(many * 12):
        if made == many:
            break
        c, r = rng.uniform(0, columns), rng.uniform(*rows)
        side = rng.normal() * drift
        pts = []
        n = 5
        for m in range(n):
            f = m / (n - 1)
            x, y = c + side * f * f, r + length * f
            r0, c0 = min(int(y), R - 2), int(np.floor(x))
            fy, fx = min(y - r0, 1.0), x - c0
            share = [((1 - fy) * (1 - fx), row_of(r0, c0)), ((1 - fy) * fx, row_of(r0, c0 + 1)), (fy * (1 - fx), row_of(r0 + 1, c0)), (fy * fx, row_of(r0 + 1, c0 + 1))]
            past = max(y - (R - 1), 0.0)
            pts.append((share, past, f))
        base = lambda share: (np.concatenate([idx[i] for _, i in share]), np.concatenate([w[i] * k for k, i in share]), sum(near[i] * k for k, i in share), sum(long[i] * k for k, i in share), unit(sum(out[i] * k for k, i in share)))
        rows_ = [base(s) for s, _, _ in pts]
        p = np.array([(v[a] * b[:, None]).sum(0) + x + y for a, b, x, y, _ in rows_])
        o = np.array([x[4] for x in rows_])
        if where is not None and not where(p[0]):
            continue
        more = np.array([o[m] * (lift * (0.35 + 1.0 * f) + off[0] * past) + np.array([0, -off[1] * past, 0]) for m, (_, past, f) in enumerate(pts)])
        p = p + more
        tan = unit(np.gradient(p, axis=0))
        s = unit(np.cross(tan, o))
        half = wide * rng.uniform(0.7, 1.25) * np.array([0.40, 0.52, 0.50, 0.40, 0.16])
        u0, v0 = rng.uniform(0, 0.4), rng.uniform(0, 0.4)
        run = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(p, axis=0), axis=1))]) * 0.1
        a = np.repeat(np.array([x[0] for x in rows_]), 2, 0)
        b = np.repeat(np.array([x[1] for x in rows_]), 2, 0)
        hx = np.stack([-half, half], 1).reshape(-1, 1)
        nr = np.repeat(np.array([x[2] for x in rows_]) + more, 2, 0) + np.repeat(s, 2, 0) * hx
        lg = np.repeat(np.array([x[3] for x in rows_]), 2, 0)
        uv = np.stack([u0 + (hx[:, 0] + half.max()) * 0.1, v0 + np.repeat(run, 2)], 1)
        t = [[2 * i, 2 * i + 1, 2 * i + 3] for i in range(n - 1)] + [[2 * i, 2 * i + 3, 2 * i + 2] for i in range(n - 1)]
        g.add(mo.Mix(a, b).pack(), nr, lg, np.repeat(o, 2, 0), np.repeat([0.75, 1.0, 0.9, 0.62, tip], 2), t, uv, band)
        made += 1


def ball(g, at, r, squash=(1.0, 1.0, 1.0), around=14, rows=8, wind=2.2, rough=0.10):
    """A bun: a lump of wound-up hair about a place on the head (`at`: a
    direction from the middle of the skull, and how far over it)."""
    d, over = unit(np.array(at[0], float)), at[1]
    m, p = g.scalp.hits(d[None])
    up = d
    a = unit(np.cross(up, [1.0, 0, 0]) if abs(up[0]) < 0.9 else np.cross(up, [0, 0, 1.0]))
    b = np.cross(up, a)
    lock = noise(g.rng, around, 1.3)
    idx, w, near, out, tone, uv = [], [], [], [], [], []
    for i in range(rows + 1):
        th = np.pi * (0.06 + 0.82 * i / rows)
        for j in range(around + 1):
            ph = 2 * np.pi * j / around + wind * i / rows
            k = 1 + rough * lock[j % around] * np.sin(th)
            n = up * np.cos(th) + (a * np.cos(ph) + b * np.sin(ph)) * np.sin(th)
            idx.append(m.idx[0])
            w.append(m.w[0])
            near.append(up * over + n * r * k * np.array(squash))
            out.append(n)
            tone.append(1.0)
            uv.append([j / around * 2 * np.pi * r * 0.1, i / rows * np.pi * r * 0.1])
    f = []
    n1 = around + 1
    for i in range(rows):
        for j in range(around):
            f += [[i * n1 + j, i * n1 + j + 1, (i + 1) * n1 + j + 1], [i * n1 + j, (i + 1) * n1 + j + 1, (i + 1) * n1 + j]]
    f += [[0, j + 1, j] for j in range(1, around - 1)]
    g.add(mo.Mix(np.array(idx), np.array(w)), np.array(near), 0, np.array(out), np.array(tone), f, np.array(uv))


def tail(g, at, way, size, around=10):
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
    n1 = around + 1
    f = []
    for i in range(len(way) - 1):
        for j in range(around):
            f += [[i * n1 + j, i * n1 + j + 1, (i + 1) * n1 + j + 1], [i * n1 + j, (i + 1) * n1 + j + 1, (i + 1) * n1 + j]]
    n = len(near)
    g.add(mo.Mix(np.repeat(m.idx, n, 0), np.repeat(m.w, n, 0)), np.array(near), np.array(long), np.array(out), np.array(tone), f, np.array(uv))


# ── the styles ───────────────────────────────────────────────────────────────

# The hairline of grown-out hair: over the ears, low at the nape.
LONGER = [(0, 0.70), (20, 0.70), (36, 0.66), (48, 0.52), (58, 0.36), (75, 0.28), (100, 0.22), (125, -0.10), (150, -0.62), (180, -0.80)]
high = lambda p: smoothstep(7.75, 8.25, p[:, 1])
front = lambda p: smoothstep(0.2, 1.1, p[:, 2])


def short(kit, faces):
    """Cropped at the sides, a little longer on top, brushed forward and up."""
    g = Grow(kit, "hair_short", faces)
    rise = lambda far: smoothstep(-0.04, 0.26, far)
    at = shell(g, 24, lambda p, far: (0.055 + 0.10 * smoothstep(7.45, 8.0, p[:, 1]) + (0.09 + 0.10 * front(p)) * high(p)) * rise(far), rough=0.26)
    locks(g, at, 40, (0.5, 5.6), 46, length=2.6, wide=0.20, lift=0.055, where=lambda p: p[1] > 7.95, off=(0.05, -0.02))
    return g.done()


def swept(kit, faces):
    """Parted on the left and combed over, longer on top."""
    g = Grow(kit, "hair_swept", faces)
    rise = lambda far: smoothstep(-0.03, 0.22, far)
    at = shell(g, 8, lambda p, far: (0.07 + 0.09 * smoothstep(7.4, 7.9, p[:, 1]) + (0.12 + 0.16 * front(p) + 0.06 * smoothstep(0.5, -0.6, p[:, 0])) * high(p)) * rise(far), aside=27, rough=0.30)
    locks(g, at, 40, (0.3, 6.0), 48, length=3.2, wide=0.24, lift=0.05, where=lambda p: p[1] > 7.85, off=(0.05, 0.03))
    return g.done()


def curls(kit, faces):
    """Short curls all over."""
    g = Grow(kit, "hair_curls", faces)
    rise = lambda far: smoothstep(-0.05, 0.24, far)
    at = shell(g, 18, lambda p, far: (0.13 + 0.10 * smoothstep(7.5, 8.1, p[:, 1]) + 0.07 * high(p) * front(p)) * rise(far), rough=0.55, columns=38, u=0.8)
    locks(g, at, 38, (0.5, 7.0), 60, length=1.3, wide=0.30, lift=0.09, where=lambda p: p[1] > 7.6, off=(0.10, 0.02), drift=1.6)
    return g.done()


def _sides(turn, face, ends):
    """`ends`: rows for hair at the angle `turn`, from beside the face on."""
    return None if turn < face else ends(turn)


def bob(kit, faces):
    """To the jaw, parted near the middle, the ends turned in a little."""
    g = Grow(kit, "hair_bob", faces)
    body = lambda p, far: (0.13 + 0.10 * smoothstep(8.2, 7.6, p[:, 1]) * smoothstep(0.9, 0.3, p[:, 2]) + 0.05 * high(p)) * np.where((p[:, 2] > 1.0) & (np.abs(p[:, 0]) < 0.55), smoothstep(-0.04, 0.25, far), 1.0)

    def ends(turn):
        back = smoothstep(80, 150, turn)
        low = 1.05 - 0.35 * back + 0.05 * smoothstep(75, 55, turn)
        return [(0.10 - 0.02 * back, 0.30 * low, 1.0), (0.09 - 0.05 * back, 0.55 * low, 1.0), (0.05 - 0.10 * back, 0.80 * low, 0.92), (-0.04 - 0.14 * back, 1.06 * low, 0.0)]

    at = shell(g, -18, body, line=LONGER, aside=9, rough=0.14, columns=44, hang=lambda t: _sides(t, 54, ends))
    locks(g, at, 44, (1.0, 7.0), 26, length=3.0, wide=0.26, lift=0.035, off=(0.02, 0.14))
    return g.done()


def long(kit, faces):
    """Past the shoulders behind, to the collar bones in front."""
    g = Grow(kit, "hair_long", faces)
    body = lambda p, far: (0.12 + 0.11 * smoothstep(8.2, 7.6, p[:, 1]) * smoothstep(0.9, 0.3, p[:, 2]) + 0.04 * high(p)) * np.where((p[:, 2] > 1.0) & (np.abs(p[:, 0]) < 0.55), smoothstep(-0.04, 0.25, far), 1.0)

    def ends(turn):
        back = smoothstep(85, 140, turn)
        # Down the neck, out over the collar and onto the back.
        side = [(0.10, 0.35, 1.0), (0.11, 0.75, 1.0), (0.12, 1.15, 1.0), (0.20, 1.50, 1.0), (0.32, 1.78, 0.75), (0.36, 2.05, 0.0)]
        behind = [(0.08, 0.35, 1.0), (0.12, 0.70, 1.0), (0.30, 1.05, 1.0), (0.55, 1.45, 1.0), (0.74, 1.95, 0.85), (0.80, 2.45, 0.0)]
        return [tuple(x * (1 - back) + y * back for x, y in zip(a, b)) for a, b in zip(side, behind)]

    at = shell(g, -20, body, line=LONGER, aside=7, rough=0.14, columns=44, hang=lambda t: _sides(t, 53, ends))
    locks(g, at, 44, (1.0, 7.0), 26, length=3.0, wide=0.28, lift=0.035, off=(0.02, 0.16))
    return g.done()


SLICK = lambda p, far: (0.055 + 0.03 * high(p)) * smoothstep(-0.03, 0.14, far)


def ponytail(kit, faces):
    g = Grow(kit, "hair_tail", faces)
    d = ([0, 0.30, -0.95], 0.06)
    at = shell(g, 72, SLICK, rough=0.35, columns=40)
    locks(g, at, 40, (3.0, 6.5), 12, length=2.6, wide=0.13, lift=0.03, off=(0.03, 0.10))
    way = [(0, 0.0, 0.0), (0, 0.06, -0.16), (0, 0.0, -0.32), (0, -0.25, -0.44), (0, -0.60, -0.47), (0, -1.00, -0.45), (0, -1.40, -0.43), (0, -1.75, -0.42)]
    tail(g, d, way, [0.10, 0.13, 0.18, 0.21, 0.21, 0.19, 0.15, 0.06])
    return g.done()


def bun(kit, faces):
    g = Grow(kit, "hair_bun", faces)
    at = shell(g, 40, SLICK, rough=0.35, columns=40)
    locks(g, at, 40, (4.0, 6.8), 14, length=2.4, wide=0.12, lift=0.03, off=(0.03, 0.12))
    ball(g, ([0, 0.76, -0.64], 0.20), 0.33, (1.0, 0.92, 1.0))
    return g.done()


def low_bun(kit, faces):
    g = Grow(kit, "hair_knot", faces)
    at = shell(g, 98, SLICK, rough=0.35, columns=40)
    locks(g, at, 40, (4.0, 6.8), 14, length=2.4, wide=0.12, lift=0.03, off=(0.03, 0.12))
    ball(g, ([0, -0.14, -0.99], 0.17), 0.29, (1.1, 0.95, 0.85))
    return g.done()


def buzz(kit, faces):
    g = Grow(kit, "hair_buzz", faces)
    shell(g, 24, lambda p, far: 0.026 * smoothstep(-0.02, 0.08, far) + 0.006, rough=0.0, ragged=0.02, thin=0.22, columns=34, rows=(0.14, 0.32, 0.50, 0.68, 0.84, 0.94, 1.0))
    return g.done()


def _afro(kit, faces, name, big):
    g = Grow(kit, name, faces)
    # Round as a whole: thicker where the skull is flatter.
    def thick(p, far):
        r = np.linalg.norm(p - CENTER, axis=1)
        whole = 0.92 + big + 0.03 * np.sin(p[:, 0] * 9 + p[:, 1] * 7) + 0.03 * np.sin(p[:, 2] * 8 - p[:, 1] * 6)
        return np.maximum(whole - r, 0.08) * smoothstep(-0.10, 0.55, far) ** 0.7 + 0.02

    shell(g, 14, thick, rough=0.10, ragged=0.04, thin=0.10, columns=36, u=1.0)
    return g.done()


def afro(kit, faces):
    return _afro(kit, faces, "hair_afro", 0.62)


def cropped_afro(kit, faces):
    return _afro(kit, faces, "hair_coils", 0.22)


def mohawk(kit, faces):
    """A strip that stands up along the middle; the sides are shaved
    (`buzz` under it)."""
    g = Grow(kit, "hair_mohawk", faces)
    n = 15
    # From over the forehead to the nape.
    ang = np.radians(np.linspace(38, -128, n))
    dirs = np.stack([np.zeros(n), np.cos(ang), np.sin(ang)], 1)
    m, p = g.scalp.hits(dirs)
    f = np.linspace(0, 1, n)
    tall = np.interp(f, [0, 0.08, 0.35, 0.75, 1.0], [0.16, 0.42, 0.62, 0.34, 0.10])
    wide = np.interp(f, [0, 0.12, 0.8, 1.0], [0.10, 0.17, 0.15, 0.06])
    sec = [(-1.0, -0.02, 0.45), (-0.95, 0.22, 1.0), (-0.62, 0.66, 0.85), (-0.12, 1.0, 0.0), (0.12, 1.0, 0.0), (0.62, 0.66, 0.85), (0.95, 0.22, 1.0), (1.0, -0.02, 0.45)]
    K = len(sec)
    run = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(p, axis=0), axis=1))]) * 0.1
    lock = noise(g.rng, n, 1.2)
    near, out, tone, uv = [], [], [], []
    for i in range(n):
        for x, y, t in sec:
            near.append([x * wide[i], 0, 0] + dirs[i] * (y * tall[i] * (1 + 0.14 * lock[i] * y)))
            out.append(unit(np.array([x, 0, 0]) + dirs[i] * (0.25 + y)))
            tone.append(t)
            uv.append([run[i], y * tall[i] * 0.1])
    faces = [q for i in range(n - 1) for k in range(K - 1) for q in ([i * K + k, i * K + k + 1, (i + 1) * K + k + 1], [i * K + k, (i + 1) * K + k + 1, (i + 1) * K + k])]
    g.add(mo.Mix(np.repeat(m.idx, K, 0), np.repeat(m.w, K, 0)), np.array(near), 0, np.array(out), np.array(tone), faces, np.array(uv))
    return g.done()


# Name -> (how it is made, faces at the closest, near and far level).
STYLES = {
    "hair_short": (short, (1100, 210, 26)), "hair_swept": (swept, (1150, 210, 26)), "hair_curls": (curls, (1150, 230, 26)),
    "hair_bob": (bob, (1250, 260, 36)), "hair_long": (long, (1350, 290, 40)), "hair_tail": (ponytail, (1050, 260, 36)),
    "hair_bun": (bun, (1100, 270, 36)), "hair_knot": (low_bun, (1100, 270, 36)), "hair_buzz": (buzz, (470, 150, 24)),
    "hair_afro": (afro, (640, 200, 32)), "hair_coils": (cropped_afro, (640, 190, 28)), "hair_mohawk": (mohawk, (200, 90, 16)),
}
