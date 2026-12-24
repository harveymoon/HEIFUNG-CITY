"""[r45-people] The pictures people wear, made here from noise and from the
source's own shapes, no photo of anyone: folds of cloth, strands of hair,
pores, and a face unrolled (brows, lashes, beard, blood, lips, lines, spots)."""

import os

import numpy as np

import dds
import meshops as mo
import raster


def wave_noise(rng, size, wavelength, spread, tilt=0.0, turn=np.pi):
    """Noise that repeats, of waves about `wavelength` texels long (give or
    take `spread`) whose crests run within `turn` of the direction `tilt`."""
    f = np.fft.fft2(rng.normal(size=(size, size)))
    fy, fx = np.meshgrid(np.fft.fftfreq(size), np.fft.fftfreq(size), indexing="ij")
    r = np.hypot(fx, fy)
    band = np.exp(-(np.log(np.maximum(r, 1e-9) * wavelength) ** 2) / (2 * spread**2))
    # Crests along `tilt`: the wave goes across it.
    a = np.arctan2(fy, fx) - tilt - np.pi / 2
    a = (a + np.pi / 2) % np.pi - np.pi / 2
    x = np.fft.ifft2(f * band * np.exp(-((a / turn) ** 2))).real
    return x / x.std()


def slopes(h, per):
    """The lean of a repeating height field along x and y; `per`: how much a
    texel's step leans."""
    return (np.roll(h, -1, 1) - np.roll(h, 1, 1)) * per / 2, (np.roll(h, -1, 0) - np.roll(h, 1, 0)) * per / 2


def folds(path, size=512):
    """Half a meter of cloth that has been worn: soft folds across the way it
    hangs, here and there, with sharper crests than hollows."""
    rng = np.random.default_rng(45)
    warp = wave_noise(rng, size, size / 3, 0.5) * size * 0.022
    y, x = np.mgrid[0:size, 0:size]
    h = np.zeros((size, size))
    for wavelength, tilt, turn, much in ((size / 9, 0.28, 0.45, 1.0), (size / 9, -0.30, 0.45, 1.0), (size / 17, 0.0, 0.8, 0.40)):
        n = wave_noise(rng, size, wavelength, 0.35, tilt, turn)
        n = 1.0 - np.sqrt(0.06 + n * n)
        where = np.clip(wave_noise(rng, size, size / 2.4, 0.6) * 0.7 + 0.35, 0, 1.2)
        h += much * n * where * wavelength / (size / 9)
    i = lambda v: np.round(v).astype(int) % size
    h = h[i(y + warp), i(x + np.roll(warp, size // 2, 1))]
    # (The warp steps by whole texels: smooth it.)
    f = np.fft.fft2(h)
    fy, fx = np.meshgrid(np.fft.fftfreq(size), np.fft.fftfreq(size), indexing="ij")
    h = np.fft.ifft2(f * np.exp(-((np.hypot(fx, fy) * 14) ** 2))).real
    sx, sy = slopes(h, 1.0)
    k = 0.30 / max(sx.std(), sy.std())
    sx, sy = np.tanh(sx * k), np.tanh(sy * k)
    n = np.sqrt(1 + sx**2 + sy**2)
    return dds.write(path, [0.5 - 0.5 * sx / n, 0.5 - 0.5 * sy / n])


def even(x):
    """The same picture with every value as common as any other, 0 to 1."""
    r = np.empty(x.size)
    r[np.argsort(x.ravel(), kind="stable")] = (np.arange(x.size) + 0.5) / x.size
    return r.reshape(x.shape)


def strands(path, seed, along, bend, turns, coarse, size=512):
    """Six centimeters of hair, strands running down: their lean across, and
    how high each lies (every height as common, so a share of the hair is a
    share of its strands). `along`: how long the locks are, `bend`: how far
    they wander, `turns`: waves on the way down, `coarse`: how much its locks
    count beside its strands."""
    rng = np.random.default_rng(seed)
    y, x = np.mgrid[0:size, 0:size]

    def streaks(across, along):
        f = np.fft.fft2(rng.normal(size=(size, size)))
        fy, fx = np.meshgrid(np.fft.fftfreq(size), np.fft.fftfreq(size), indexing="ij")
        r = np.abs(fx) * across
        f = f * np.exp(-((np.abs(fy) * along) ** 2)) * r * np.exp(-(r**2))
        n = np.fft.ifft2(f).real
        return n / n.std()

    h = streaks(3.5, along) + streaks(9, along * 1.6) * 0.70 * coarse + streaks(36, along * 2.2) * 0.42 * coarse
    # Waves, a little behind each other from lock to lock. (Strands that lie
    # side by side wave together: any more and it is wood.)
    calm = lambda: wave_noise(rng, size, size / 1.4, 0.3)
    way = bend * np.sin(2 * np.pi * turns * y / size + 0.30 * calm()) * bool(turns) + (2.5 + 0.12 * bend) * calm()
    at = (x + way) % size
    i = np.floor(at).astype(int)
    f = at - i
    h = h[y, i % size] * (1 - f) + h[y, (i + 1) % size] * f
    sx, _ = slopes(h, 1.0)
    sx = np.tanh(sx * 0.42 / sx.std())
    return dds.write(path, [0.5 - 0.5 * sx / np.sqrt(1 + sx**2), even(h)])


def coils(path, size=512):
    """Six centimeters of tight coils: little rings, some over others."""
    rng = np.random.default_rng(77)
    y, x = np.mgrid[0:size, 0:size].astype(float)
    top, cover = np.zeros((size, size)), np.zeros((size, size))
    for k in range(1500):
        cx, cy, r, wide = rng.uniform(0, size), rng.uniform(0, size), rng.uniform(6, 13), rng.uniform(1.3, 2.2)
        rise = 0.25 + 0.75 * k / 1500
        n = int(r + 5)
        yy, xx = np.mgrid[int(cy) - n : int(cy) + n + 1, int(cx) - n : int(cx) + n + 1]
        d = np.abs(np.hypot((xx - cx) * rng.uniform(0.8, 1.2), yy - cy) - r) / wide
        z = rise * np.clip(1 - d * d, 0, 1) ** 0.5
        i, j = yy % size, xx % size
        top[i, j] = np.maximum(top[i, j], z)
    h = top + 0.12 * wave_noise(rng, size, 70, 0.5)
    sx, _ = slopes(h, 3.2)
    return dds.write(path, [0.5 - 0.5 * sx / np.sqrt(1 + sx**2), even(h + rng.normal(size=h.shape) * 1e-4)])


def pores(path, size=512):
    """Six centimeters of skin: pores and the fine net between them."""
    rng = np.random.default_rng(5)
    h = -(np.maximum(wave_noise(rng, size, 11, 0.30), 0.4) ** 1.5) * 1.0 + wave_noise(rng, size, 7, 0.35, 0.6, 0.6) * 0.30 + wave_noise(rng, size, 7, 0.35, -0.7, 0.6) * 0.30 + wave_noise(rng, size, 60, 0.6) * 0.45
    sx, sy = slopes(h, 1.0)
    k = 0.22 / max(sx.std(), sy.std())
    sx, sy = np.tanh(sx * k), np.tanh(sy * k)
    n = np.sqrt(1 + sx**2 + sy**2)
    return dds.write(path, [0.5 - 0.5 * sx / n, 0.5 - 0.5 * sy / n])


# ── the face ─────────────────────────────────────────────────────────────────

# The head is unrolled around its axis: a face's own chart, 120 degrees to each
# side of the nose, from the crown's front down to the throat.
AXIS, HALF = 0.42, 120.0
TOP, BOTTOM = 8.2, 5.7
SIZE = 768
OVER = 2  # drawn this much finer


def chart(p):
    """The face's texture coordinates of places on the reference head."""
    return np.stack([0.5 + np.degrees(np.arctan2(p[..., 0], p[..., 2] - AXIS)) / (2 * HALF), (TOP - p[..., 1]) / (TOP - BOTTOM)], -1)


def unrolled(kit, n):
    """The place on the reference head that each texel of the chart shows."""
    v = kit.ref.v
    t = np.concatenate([kit.body_tris, mo.tris_of(kit.src.quads["helper-l-eye"]), mo.tris_of(kit.src.quads["helper-r-eye"])])
    c = v[t].mean(1)
    t = t[(c[:, 1] > BOTTOM - 0.4) & (np.abs(c[:, 0]) < 1.3)]
    uv = chart(v)
    t = t[np.ptp(uv[t][..., 0], 1) < 0.5]
    r = np.hypot(v[:, 0], v[:, 2] - AXIS)
    tri, a, b, _ = raster.nearest(uv[t] * n, r[t], n, n)
    f = t[tri]
    p = v[f[..., 0]] * (1 - a - b)[..., None] + v[f[..., 1]] * a[..., None] + v[f[..., 2]] * b[..., None]
    # (A nostril looks nowhere: what is beside it.)
    for r in range(n):
        ok = tri[r] >= 0
        if not ok.all():
            i = np.arange(n)
            for k in range(3):
                p[r, :, k] = np.interp(i, i[ok], p[r, ok, k]) if ok.any() else p[r - 1, :, k]
    return p


def lid_edges(kit, per=500):
    """The outline of each eye's opening as seen from the front: the left one's
    upper and lower edge, then the right one's."""
    v = kit.ref.v
    out = []
    for s in "lr":
        eye = mo.tris_of(kit.src.quads[f"helper-{s}-eye"])
        c = v[np.unique(eye)].mean(0)
        body = kit.body_tris
        body = body[(np.abs(v[body].mean(1) - c) < 0.8).all(1)]
        t = np.concatenate([body, eye])
        w = int(0.9 * per)
        xy = np.stack([(v[:, 0] - c[0]) * per + w / 2, w / 2 - (v[:, 1] - c[1]) * per], 1)
        tri = raster.nearest(xy[t], v[:, 2][t], w, w)[0]
        see = tri >= len(body)
        cols = np.nonzero(see.sum(0) > 1)[0]
        up = np.array([np.nonzero(see[:, x])[0].min() for x in cols])
        lo = np.array([np.nonzero(see[:, x])[0].max() + 1 for x in cols])
        x = (cols + 0.5 - w / 2) / per + c[0]
        some = np.linspace(0, len(cols) - 1, 24).astype(int)
        out.append(tuple(np.stack([x, c[1] + (w / 2 - y) / per], 1)[some] for y in (up, lo)))
    return out


class Face:
    """The reference face unrolled: where each texel lies, and drawing on it."""

    def __init__(self, kit):
        self.kit = kit
        self.n = n = SIZE * OVER
        self.at = unrolled(kit, n)
        self.x, self.y, self.z = self.at[..., 0], self.at[..., 1], self.at[..., 2]
        self.ang = np.broadcast_to((np.arange(n) + 0.5) / n * 2 * HALF - HALF, (n, n))
        self.eye = kit.ref.v[np.unique(kit.src.quads["helper-l-eye"])].mean(0)
        self.lids = lid_edges(kit)
        self.rng = np.random.default_rng(12)

    def px(self, x, y):
        """Pixels of places given as they are seen from the front."""
        n = self.n
        x, y = np.asarray(x, float), np.asarray(y, float)
        row = np.clip((TOP - y) / (TOP - BOTTOM) * n - 0.5, 0, n - 1)
        out = np.empty(x.shape)
        for i in np.ndindex(x.shape):
            line = self.x[int(round(row[i]))]
            a, b = n // 6, n * 5 // 6  # Not around the ears.
            out[i] = a + np.interp(x[i], np.maximum.accumulate(line[a:b]), np.arange(b - a))
        return np.stack([out, row], -1)

    def hairs(self, strokes, wide):
        """Strokes (each some places seen from the front), thinner to their
        ends, as a coverage picture."""
        from PIL import Image, ImageDraw

        k = 2
        im = Image.new("L", (self.n * k, self.n * k), 0)
        d = ImageDraw.Draw(im)
        for s, w in zip(strokes, wide):
            q = self.px(s[:, 0], s[:, 1]) * k + k / 2
            for a, b, f in zip(q, q[1:], np.linspace(1, 0.45, len(q) - 1)):
                d.line([tuple(a), tuple(b)], fill=255, width=max(1, int(round(w * f * k))))
        return np.asarray(im.resize((self.n, self.n), Image.BOX), float) / 255

    def small(self, a):
        return a.reshape(SIZE, OVER, SIZE, OVER).mean((1, 3))

    def blob(self, x, y, rx, ry, power=2.0):
        """A soft spot on both sides, seen from the front."""
        d = np.hypot((np.abs(self.x) - x) / rx, (self.y - y) / ry)
        return np.exp(-(d**power)) * (self.z > 0.6)


def smooth(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0, 1)
    return t * t * (3 - 2 * t)


def brow(x):
    """A brow's middle over the eye and half its height, by how far outward of
    the eye's middle."""
    return np.interp(x, [-0.20, -0.06, 0.08, 0.17, 0.27], [0.183, 0.210, 0.234, 0.232, 0.198]), np.interp(x, [-0.19, -0.12, 0.05, 0.27], [0.038, 0.056, 0.044, 0.010])


def brows(f):
    """Brows hair by hair: up at the inner end, then along, the tail thin."""
    e, rng = f.eye, f.rng
    out, wide = [], []
    for m in (1, -1):
        for _ in range(600):
            u = rng.beta(1.05, 1.25)  # from the inner end to the tail
            x = -0.185 + 0.455 * u
            mid, half = brow(x)
            y = e[1] + mid + half * np.clip(rng.normal(0, 0.55), -1, 1)
            # The upper hairs lean down, the lower ones up.
            lean = np.interp(u, [0, 0.18, 0.5, 1], [1.25, 0.62, 0.16, -0.38]) - (y - e[1] - mid) / max(half, 1e-3) * 0.30 + rng.normal(0, 0.12)
            long = np.interp(u, [0, 0.3, 1], [0.05, 0.075, 0.055]) * rng.uniform(0.7, 1.2)
            t = np.linspace(0, 1, 5)
            a = lean - 0.35 * t
            q = np.stack([x + np.cumsum(np.cos(a)) * long / 5, y + np.cumsum(np.sin(a)) * long / 5], 1)
            out.append(np.stack([(q[:, 0] + e[0]) * m, q[:, 1]], 1))
            wide.append(rng.uniform(1.0, 2.0))
    a = f.hairs(out, wide)
    # Thin skin of shade between the hairs.
    x = np.abs(f.x) - e[0]
    mid, half = brow(x)
    under = smooth(1.3, 0.3, np.abs(f.y - e[1] - mid) / half) * smooth(-0.22, -0.08, x) * smooth(0.27, 0.12, x) * (f.z > 0.8)
    return np.maximum(a, 0.45 * under)


def lashes(f):
    """The line of the upper lashes, fuller outward, and a hint of the lower
    ones."""
    rng = f.rng
    out, wide = [], []
    line = np.zeros((f.n, f.n))
    for m, (upper, lower) in zip((1, -1), f.lids):
        for edge, up, long, many, w in ((upper, 1, 0.050, 85, 1.5), (lower, -1, 0.018, 34, 0.9)):
            x0, x1 = edge[:, 0].min(), edge[:, 0].max()
            for _ in range(many):
                u = rng.uniform(0.04, 1)
                x = x0 + (x1 - x0) * u if m > 0 else x1 - (x1 - x0) * u
                y = np.interp(x, edge[:, 0], edge[:, 1])
                l = long * (0.35 + 0.75 * u) * rng.uniform(0.7, 1.2)
                a = np.pi / 2 - (u - 0.42) * 1.35
                q = np.array([[x, y - up * 0.006], [x + m * np.cos(a) * l * 0.5, y + up * np.sin(a) * l * 0.42], [x + m * np.cos(a - 0.3) * l, y + up * np.sin(a) * l * 0.85]])
                out.append(q)
                wide.append(w * rng.uniform(0.7, 1.2))
            # The edge itself.
            for a, b in zip(edge, edge[1:]):
                out.append(np.array([a + [0, up * 0.004], b + [0, up * 0.004]]))
                wide.append(3.2 if up > 0 else 1.1)
    return f.hairs(out, wide)


def beard(f):
    """Where a beard grows, as hairs a day or a week old: every texel's order
    of coming, so a strength is a share of the hairs."""
    e, k = f.eye[1], f.kit
    a = np.abs(f.ang)
    upper = e + np.interp(a, [0, 9, 17, 24, 34, 50, 62, 72, 84], [-0.47, -0.47, -0.53, -0.66, -0.75, -0.60, -0.36, -0.10, 0.10])
    lower = np.interp(a, [0, 25, 50, 68, 84], [6.10, 6.12, 6.24, 6.45, 6.72])
    # (Under the nose it begins at once.)
    where = smooth(0.02, np.interp(a, [14, 26], [-0.04, -0.12]), f.y - upper) * smooth(-0.04, 0.16, f.y - lower) * smooth(88, 78, a)
    lip = lips(f)
    where = where * smooth(0.5, 0.0, lip)
    # Thinner on the cheeks and beside the mouth.
    where = where * (0.55 + 0.45 * np.maximum(smooth(0.06, 0.20, np.abs(f.y - upper)), smooth(24, 14, a)))
    rng = f.rng
    dots = np.zeros((f.n, f.n))
    n = 26000
    r, c = rng.integers(0, f.n, n), rng.integers(0, f.n, n)
    s = rng.uniform(0.55, 1.0, n)
    ok = where[r, c] > rng.uniform(0, 1, n)
    for y, x, v in zip(r[ok], c[ok], s[ok]):
        l = rng.integers(3, 7)
        d = rng.integers(-1, 2)
        for i in range(l):
            yy, xx = min(y + i, f.n - 1), min(max(x + d * i // 3, 0), f.n - 1)
            dots[yy, xx] = max(dots[yy, xx], v)
            dots[yy, min(xx + 1, f.n - 1)] = max(dots[yy, min(xx + 1, f.n - 1)], v * 0.6)
    return where * (0.30 + 0.70 * dots)


def lips(f):
    """How much each texel is lips: a bow above, a bowl below."""
    qx, qy = f.x, f.y - f.kit.mouth[1] - 0.05
    x = np.abs(qx) / 0.243
    up = 0.103 * (1 - x**1.9) - 0.016 * np.exp(-((qx / 0.035) ** 2))
    down = -0.142 * (1 - x**2.3)
    d = np.minimum(up - qy, qy - down)
    return np.where((x < 1.08) & (f.z > 0.9), smooth(-0.014, 0.016, d), 0.0)


def lip_color(f):
    """Lips with paler edges, up to 0.75; more is the line between them and
    the shade in the corners, where one tucks under the other."""
    l = lips(f)
    y = f.y - f.kit.mouth[1] - 0.05
    line = np.exp(-((y / 0.012) ** 2)) * smooth(0.25, 0.21, np.abs(f.x)) * (f.z > 0.9)
    line = np.maximum(line, 0.94 * np.exp(-(((np.abs(f.x) - 0.222) / 0.034) ** 2) - (((y + 0.006) / 0.024) ** 2)) * (f.z > 0.9))
    fine = wave_noise(np.random.default_rng(8), f.n, 9 * OVER, 0.4, np.pi / 2, 0.35)
    return np.maximum(np.clip(l * (0.68 + 0.05 * fine), 0, 0.75), line)


def redness(f):
    """Where blood shows: cheeks, the nose, ears, lids, knees of the chin."""
    e = f.eye[1]
    n = wave_noise(np.random.default_rng(3), f.n, 60 * OVER, 0.7) * 0.10 + wave_noise(np.random.default_rng(4), f.n, 16 * OVER, 0.6) * 0.06
    r = 0.55 * f.blob(0.46, e - 0.36, 0.26, 0.20) + 0.60 * np.exp(-((f.x / 0.15) ** 2) - (((f.y - e + 0.36) / 0.16) ** 2)) + 0.35 * f.blob(0.30, e - 0.02, 0.24, 0.13)
    r = r + 0.45 * smooth(74, 82, np.abs(f.ang)) * smooth(112, 104, np.abs(f.ang)) * smooth(6.75, 6.9, f.y) * smooth(7.66, 7.5, f.y)
    r = r + 0.25 * np.exp(-((f.x / 0.20) ** 2) - (((f.y - 6.33) / 0.10) ** 2)) + 0.12
    return np.clip(r + n * (0.4 + r), 0, 1)


def tired(f):
    """The shade under the eyes and in the folds beside the nose."""
    e = f.eye
    x = np.abs(f.x) - e[0]
    under = np.exp(-(((x + 0.05) / 0.20) ** 2) - (((f.y - e[1] + 0.150 - 0.18 * np.abs(x) ** 1.5) / 0.055) ** 2)) * (f.z > 0.7)
    corner = np.exp(-(((x + 0.20) / 0.07) ** 2) - (((f.y - e[1] - 0.01) / 0.09) ** 2)) * (f.z > 0.7)
    fold = np.exp(-(((np.abs(f.x) - 0.165) / 0.035) ** 2) - (((f.y - e[1] + 0.47) / 0.07) ** 2)) * (f.z > 0.7)
    return np.clip(0.60 * under + 0.35 * corner + 0.40 * fold, 0, 1)


def freckles(f):
    """Freckles over the nose and cheeks (fine ones), and a few spots of age."""
    e, rng = f.eye[1], np.random.default_rng(21)
    out = np.zeros((f.n, f.n))
    yy, xx = np.mgrid[0 : f.n, 0 : f.n]
    where = np.exp(-((np.abs(f.x) / 0.62) ** 4) - (((f.y - e + 0.30) / 0.26) ** 2)) * (f.z > 0.6) + 0.10 * smooth(110, 60, np.abs(f.ang))
    n = 0
    while n < 620:
        r, c = rng.integers(0, f.n), rng.integers(0, f.n)
        if where[r, c] < rng.uniform(0, 1):
            continue
        n += 1
        s = rng.gamma(2.2, 0.75) * OVER * 0.8 + 0.8
        k = int(s * 2.5) + 2
        a, b = slice(max(r - k, 0), r + k + 1), slice(max(c - k, 0), c + k + 1)
        d = np.hypot((yy[a, b] - r) * rng.uniform(0.8, 1.3), xx[a, b] - c) / s
        out[a, b] = np.maximum(out[a, b], np.exp(-(d**2.4)) * rng.uniform(0.35, 1.0))
    return out


def lines(f):
    """The lines of age as a height: across the forehead, beside the eyes, from
    the nose past the mouth, under the eyes, between the brows, on the throat."""
    e, rng = f.eye, np.random.default_rng(31)
    h = np.zeros((f.n, f.n))

    def crease(pts, deep, wide):
        nonlocal h
        q = f.px(pts[:, 0], pts[:, 1])
        n = max(int(np.linalg.norm(np.diff(q, axis=0), axis=1).sum() / 2), 2)
        t = np.linspace(0, len(q) - 1, n)
        q = np.stack([np.interp(t, np.arange(len(q)), q[:, i]) for i in (0, 1)], 1)
        s = wide * f.n / 2.5
        k = int(3 * s) + 2
        m = np.zeros_like(h)
        for (x, y), w in zip(q, np.sin(np.pi * np.clip(np.linspace(0.04, 0.96, n), 0, 1)) ** 0.6):
            r, c = int(y), int(x)
            a, b = slice(max(r - k, 0), min(r + k + 1, f.n)), slice(max(c - k, 0), min(c + k + 1, f.n))
            yy, xx = np.mgrid[a, b]
            m[a, b] = np.maximum(m[a, b], w * np.exp(-(((yy - y) ** 2 + (xx - x) ** 2) / s**2)))
        h = h - deep * m

    x = np.linspace(-1, 1, 15)
    for i, y in enumerate((0.37, 0.45, 0.535, 0.61)):
        crease(np.stack([x * (0.44 - 0.03 * i), e[1] + y - 0.05 * x**2 + 0.012 * np.sin(x * 7 + i * 2) + 0.018 * np.exp(-((x / 0.25) ** 2))], 1), 1.0 - 0.12 * i, 0.012)
    for m in (1, -1):
        for lean, out in ((0.42, 0.20), (0.10, 0.22), (-0.22, 0.21), (-0.55, 0.18)):
            t = np.linspace(0, 1, 6)
            crease(np.stack([m * (e[0] + 0.215 + t * out), e[1] - 0.01 + lean * (0.045 + t * out) - 0.03 * t**2], 1), 0.75, 0.009)
        t = np.linspace(0, 1, 10)
        crease(np.stack([m * (0.155 + 0.135 * t**0.8), e[1] - 0.44 - 0.33 * t], 1), 1.5, 0.018)
        crease(np.stack([m * (0.265 + 0.03 * t), e[1] - 0.78 - 0.17 * t], 1), 0.8, 0.014)
        crease(np.stack([m * (e[0] - 0.20 + 0.36 * t), e[1] - 0.155 - 0.06 * np.sin(np.pi * t)], 1), 0.8, 0.014)
        crease(np.stack([m * (e[0] - 0.17 + 0.30 * t), e[1] - 0.205 - 0.075 * np.sin(np.pi * t * 0.9)], 1), 0.6, 0.012)
        crease(np.stack([m * (0.045 + 0.006 * t), e[1] + 0.13 + 0.12 * t], 1), 0.8, 0.010)
    for y in (6.05, 5.93):
        crease(np.stack([x * 0.45, y + 0.05 * x**2 + 0.0 * x], 1), 0.9, 0.014)
    # And a fine net all over.
    h = h + 0.05 * wave_noise(rng, f.n, 14 * OVER, 0.5) + 0.05 * wave_noise(rng, f.n, 9 * OVER, 0.4, 0.5, 0.5)
    return h


def face(kit, out):
    """The four pictures of a face, two values each: brows and lashes, beard;
    redness, lips; the lines of age (their lean); shade under the eyes,
    freckles."""
    f = Face(kit)
    y = (np.arange(SIZE) + 0.5) / SIZE
    edge = smooth(0, 0.015, np.minimum(y, 1 - y))
    edge = edge[:, None] * edge[None]
    h = f.small(lines(f))
    # A texel is about half a millimeter wide and a third high.
    sx, sy = slopes(h, 0.55 * 0.6)[0], slopes(h, 0.55)[1]
    n = np.sqrt(1 + sx**2 + sy**2)
    size = 0
    pair = lambda a, b: [np.clip(f.small(a) * edge, 0, 1), np.clip(f.small(b) * edge, 0, 1)]
    for name, two in (("face_hair", pair(np.maximum(brows(f), lashes(f)), beard(f))), ("face_blood", pair(redness(f), lip_color(f))), ("face_lines", [0.5 - 0.5 * sx / n * edge, 0.5 - 0.5 * sy / n * edge]), ("face_marks", pair(tired(f), freckles(f)))):
        size += dds.write(os.path.join(out, name + ".dds"), two)
    return size


def build(out, kit):
    """All of them. Returns their size."""
    p = lambda n: os.path.join(out, n + ".dds")
    return folds(p("folds")) + pores(p("pores")) + strands(p("hair_straight"), 61, 330, 0, 0, 0.9) + strands(p("hair_wavy"), 62, 300, 11, 1, 0.80) + coils(p("hair_coily")) + face(kit, out)
