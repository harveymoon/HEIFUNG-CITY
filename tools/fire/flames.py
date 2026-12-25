"""[r45-fire] A fire filmed from the side: a small fluid simulation of burning
gas in a box (96 wide, 64 deep, 192 high), 64 pictures of it as they repeat
without a jump. The game puts them on cards that turn to the camera
(`nd_app/src/render/flames.rs`).

    python tools/fire/flames.py <folder for the raw film>     # some minutes
    python tools/fire/flames.py <folder> pictures             # assets/fire/flames.reel

Everything here is worked out by this script; nothing is taken from anywhere.

Lengths count in widths of the box, and time so that what burns is lifted at one
width per unit of time squared. What burns carries how much of it is left to
burn (`left`, 1 to 0, going down evenly): the flame ends where that is nothing,
which is what gives it tips instead of fading out.
"""

import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from scipy import fft
from scipy.ndimage import gaussian_filter, map_coordinates, spline_filter, zoom

sys.path.append(str(Path(__file__).parents[1] / "people"))
import dds  # noqa: E402

ASSETS = Path(__file__).parents[2] / "assets" / "fire"

NZ, NY, NX = 192, 64, 96
CELL = 1.0 / NX
DT = 0.02
#: Pictures in the film, steps from one to the next, and how many at its end
#: melt into its beginning.
FRAMES, STEPS, MELT = 64, 3, 10
WARM_UP = 130
BURN = 0.54  # of `left` in a unit of time
LIFT = 1.25
CURL = 0.30
THREADS = 8
SIDE = 128  # how wide a picture is

pool = ThreadPoolExecutor(THREADS)


def sample(f, at, order):
    """`f` at `at` (cells), a part of it to each thread."""
    c = spline_filter(f, 3, output=np.float32, mode="nearest") if order == 3 else f
    out = np.empty(f.shape, np.float32)

    def part(k):
        a, b = NZ * k // THREADS, NZ * (k + 1) // THREADS
        map_coordinates(c, [x[a:b] for x in at], output=out[a:b], order=order, mode="grid-wrap", prefilter=False)

    list(pool.map(part, range(THREADS)))
    return out


def d(f, axis):
    """How `f` changes along an axis, per width."""
    return (np.roll(f, -1, axis) - np.roll(f, 1, axis)) * (0.5 / CELL)


def wave_numbers():
    k = [fft.fftfreq(NZ), fft.fftfreq(NY), fft.rfftfreq(NX)]
    kz, ky, kx = np.meshgrid(*[a.astype(np.float32) for a in k], indexing="ij", sparse=True)
    kk = kz * kz + ky * ky + kx * kx
    kk[0, 0, 0] = 1.0
    return kz, ky, kx, kk


K = wave_numbers()


def without_sources(v):
    """The flow with nothing coming from nowhere (periodic all around)."""
    kz, ky, kx, kk = K
    f = [fft.rfftn(c, workers=THREADS) for c in v]
    p = (f[0] * kz + f[1] * ky + f[2] * kx) / kk
    return [fft.irfftn(c - p * k, s=(NZ, NY, NX), workers=THREADS).astype(np.float32) for c, k in zip(f, (kz, ky, kx))]


def film(out):
    rng = np.random.default_rng(45)
    z, y, x = np.meshgrid(np.arange(NZ, dtype=np.float32), np.arange(NY, dtype=np.float32), np.arange(NX, dtype=np.float32), indexing="ij")
    X, Y, Z = (x + 0.5) * CELL - 0.5, (y + 0.5) * CELL - NY * CELL / 2, (z + 0.5) * CELL
    v = [np.zeros((NZ, NY, NX), np.float32) for _ in range(3)]
    left, hot = np.zeros((NZ, NY, NX), np.float32), np.zeros((NZ, NY, NX), np.float32)
    # The bed: a few places that burn harder, moving about.
    places = rng.uniform([-0.27, -0.14, 0.09], [0.27, 0.14, 0.17], (7, 3))
    waves = rng.uniform(0, 2 * np.pi, (7, 4))
    # Calm air at the top, where the box repeats at its foot.
    calm = np.clip((Z - 1.72) / 0.24, 0, 1) ** 2
    frames = []
    total = WARM_UP + STEPS * (FRAMES + MELT)
    for n in range(total):
        t = n * DT
        # ── what comes in ──
        bed = np.zeros((NY, NX), np.float32)
        for (px, py, r), w in zip(places, waves):
            at = (px + 0.07 * np.sin(1.3 * t + w[0]), py + 0.05 * np.sin(1.7 * t + w[1]))
            size = r * (0.85 + 0.35 * np.sin(2.9 * t + w[2]))
            bed = np.maximum(bed, 1.2 - ((X[0] - at[0]) ** 2 + (Y[0] - at[1]) ** 2) / max(size, 0.03) ** 2)
        bed += gaussian_filter(rng.standard_normal((NY, NX)), 2.2, mode="wrap") * 1.1
        # (Its sides are bare: a card must not end in a flame.)
        bed *= np.clip(1.3 - (X[0] / 0.37) ** 2 - (Y[0] / 0.27) ** 2, 0, 1)
        on = np.clip(bed * 1.6, 0, 1)[None] * np.clip(1.3 - np.abs(Z - 0.05) / 0.035, 0, 1)
        left = np.maximum(left, on)
        hot = np.maximum(hot, on * 0.45)
        v[0] += on * (0.34 - v[0]) * 0.5
        for a in (1, 2):
            v[a] += on * gaussian_filter(rng.standard_normal((NY, NX)), 3.0, mode="wrap")[None] * 1.3
        # ── lift, and curls kept alive ──
        v[0] += DT * LIFT * hot
        wz, wy, wx = d(v[1], 2) - d(v[2], 1), d(v[2], 0) - d(v[0], 2), d(v[0], 1) - d(v[1], 0)
        m = np.sqrt(wz * wz + wy * wy + wx * wx)
        gz, gy, gx = (d(m, a) for a in range(3))
        # (Toward the middle of a curl, across its axis: the way it turns.)
        s = CURL * CELL * DT * 12 / (np.sqrt(gz * gz + gy * gy + gx * gx) + 1e-3)
        v[0] += s * (gx * wy - gy * wx)
        v[1] += s * (gz * wx - gx * wz)
        v[2] += s * (gy * wz - gz * wy)
        for a in range(3):
            v[a] *= 1 - 0.35 * calm
            v[a][:2] *= 0.2
        v = without_sources(v)
        # ── everything goes with the flow ──
        k = DT / CELL
        half = [z - 0.5 * k * v[0], y - 0.5 * k * v[1], x - 0.5 * k * v[2]]
        half[0] = np.clip(half[0], 0, NZ - 1)
        mid = [sample(c, half, 1) for c in v]
        back = [np.clip(z - k * mid[0], 0, NZ - 1), y - k * mid[1], x - k * mid[2]]
        v = [sample(c, back, 1) for c in v]
        left = np.clip(sample(left, back, 3), 0, 1)
        hot = np.clip(sample(hot, back, 3), 0, 1.2)
        # ── burning ──
        burning = left > 0.02
        left = np.clip(left - BURN * DT, 0, 1)
        hot = np.where(burning, np.maximum(hot, 1 - 0.55 * left), hot - DT * 1.9 * hot**4 - DT * 0.35 * hot)
        left *= 1 - calm
        if n >= WARM_UP and (n - WARM_UP) % STEPS == 0:
            frames.append(left.astype(np.float16))
        if n % 20 == 0:
            tops = np.nonzero((left > 0.05).any((1, 2)))[0]
            print(f"{n}/{total}: up to {tops.max() * CELL if len(tops) else 0:.2f}, fastest {np.abs(v[0]).max():.2f}, {(left > 0.05).mean():.3f} of it burns", flush=True)
    np.save(out, np.stack(frames))


def seen(left):
    """One picture of the burning gas from the front: how bright what is seen
    is (0 to 1) and how much of what is behind it is covered."""
    # (Finer than it was worked out: the gas is smooth, its edge is not.)
    r = np.clip(zoom(left.astype(np.float32), (SIDE / NX, 1, SIDE / NX), order=3), 0, 1)
    # Brightest where most is left to burn; the last of it is a dull red.
    bright = np.clip(r / 0.95, 0, 1) ** 0.9
    thick = np.clip(r / 0.25, 0, 1) * 0.30
    through = np.exp(-np.cumsum(thick, 1))
    before = np.concatenate([np.ones_like(through[:, :1]), through[:, :-1]], 1)
    share = before - through
    cover = 1 - through[:, -1]
    glow = (share * bright).sum(1) / np.maximum(cover, 1e-4)
    return glow[::-1], cover[::-1]


def pictures(raw):
    glow, cover = np.stack(list(pool.map(lambda f: np.stack(seen(f)), np.load(raw))), 1)
    # The end melts into the beginning.
    k = (np.arange(MELT) + 0.5) / MELT
    for a in (glow, cover):
        w = k[:, None, None]
        a[:MELT] = a[:MELT] * w + a[FRAMES : FRAMES + MELT] * (1 - w)
    return glow[:FRAMES], cover[:FRAMES]


if __name__ == "__main__":
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    raw = folder / "flames.npy"
    if len(sys.argv) < 3:
        film(raw)
    else:
        ASSETS.mkdir(exist_ok=True)
        size = (ASSETS / "flames.reel").write_bytes(b"".join(dds.packed(p) for p in zip(*pictures(raw))))
        print(f"{FRAMES} pictures, {size / 1e6:.1f} MB")
