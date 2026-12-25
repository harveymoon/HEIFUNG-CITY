"""[r45-fire] Puffs of smoke, four of them, each in sixteen pictures from the
moment it leaves the fire until it is gone: how much of what is behind is
covered, and how it takes light from the sides, from above and below. The game
(`nd_app/src/render/flames.rs`) lights them with the sun, the sky and the fire
under them, whichever way each is turned.

    python tools/fire/smoke.py          # assets/fire/puffs.reel, puffs_lit.reel

Everything here is worked out by this script; nothing is taken from anywhere.

A puff is a ball with bulges on it and smaller ones on those, sharp creases
between them: at every size the absolute value of a noise, which goes on
changing, the small bulges sooner than the large. Light is dimmed on its way in
from each of six sides, and what is left of it is seen through what is in front.
"""

import sys
from pathlib import Path

import numpy as np
from scipy import fft

sys.path.append(str(Path(__file__).parents[1] / "people"))
import dds  # noqa: E402

ASSETS = Path(__file__).parents[2] / "assets" / "fire"
PUFFS, AGES = 4, 16
SIDE, DEEP = 128, 96
#: Bulges: how many across a puff, how far out they stand (widths).
BULGES = [(1.6, 0.070), (3.4, 0.070), (7.0, 0.043), (14.0, 0.026), (28.0, 0.014)]
THREADS = 8


def grid():
    a = [(np.arange(n, dtype=np.float32) + 0.5) / SIDE - n / SIDE / 2 for n in (DEEP, SIDE, SIDE)]
    return np.meshgrid(*a, indexing="ij")


def noises(rng, count, waves):
    """Noise of about `waves` to a width, that can be asked for at a time."""
    kz, ky, kx = np.meshgrid(fft.fftfreq(DEEP, 1 / SIDE), fft.fftfreq(SIDE, 1 / SIDE), fft.rfftfreq(SIDE, 1 / SIDE), indexing="ij")
    k = np.sqrt(kz * kz + ky * ky + kx * kx).astype(np.float32)
    band = np.exp(-((np.log2(np.maximum(k, 1e-3) / waves)) ** 2) * 2.2)
    out = []
    for _ in range(count):
        f = fft.rfftn(rng.standard_normal((DEEP, SIDE, SIDE)).astype(np.float32), workers=THREADS) * band
        turn = rng.standard_normal(k.shape).astype(np.float32) * (waves**0.67) * 1.1

        def at(t, f=f, turn=turn):
            n = fft.irfftn(f * np.exp(1j * turn * t), s=(DEEP, SIDE, SIDE), workers=THREADS)
            return (n / n.std()).astype(np.float32)

        out.append(at)
    return out


def puff(seed):
    """Its pictures: covered, how light it is on average, and how much lighter
    from the right than from the left and from above than from below."""
    rng = np.random.default_rng(seed)
    z, y, x = grid()
    bulge = [noises(rng, 1, w)[0] for w, _ in BULGES]
    sway = noises(rng, 3, 1.3)
    squeeze = rng.uniform(0.9, 1.12, 3)
    out = []
    for k in range(AGES):
        age = k / (AGES - 1)
        t = 0.55 * age
        warp = [0.05 * (0.5 + age) * s(t) for s in sway]
        r = np.sqrt(((x + warp[0]) * squeeze[0]) ** 2 + ((y + warp[1]) * squeeze[1]) ** 2 + ((z + warp[2]) * squeeze[2]) ** 2)
        s = 0.265 + 0.02 * age - r
        for n, (_, far) in zip(bulge, BULGES):
            s += far * (1 + 0.35 * age) * (np.abs(n(t)) - 0.8)
        # Older smoke has softer edges and holes in it.
        s -= 0.06 * age**1.5
        edge = 0.035 + 0.10 * age
        thick = np.clip(s / edge, 0, 1) * (34.0 * (1 - age) ** 1.4 + 5.0) / SIDE
        # (Nothing reaches the sides of its picture, where it would be cut
        # along a line.)
        thick *= np.clip((0.49 - np.sqrt(x * x + y * y)) / 0.10, 0, 1)
        out.append(lit(thick))
    return np.stack(out)


def lit(thick):
    # Light bounces about inside: it gets in farther than one sees.
    dim = 0.34 * thick

    def inward(axis, backward):
        a = np.flip(dim, axis) if backward else dim
        a = np.cumsum(a, axis) - 0.5 * a
        return np.exp(-(np.flip(a, axis) if backward else a))

    through = np.exp(-np.cumsum(thick, 0))
    before = np.concatenate([np.ones_like(through[:1]), through[:-1]])
    share = before - through
    cover = 1 - through[-1]
    seen = lambda light: (share * light).sum(0) / np.maximum(cover, 1e-4)
    left, right = seen(inward(2, False)), seen(inward(2, True))
    top, bottom = seen(inward(1, False)), seen(inward(1, True))
    front, back = seen(inward(0, False)), seen(inward(0, True))
    return np.stack([cover, left, right, top, bottom, front, back])


if __name__ == "__main__":
    film = np.stack([puff(100 + v) for v in range(PUFFS)])
    if len(sys.argv) > 1:
        np.save(Path(sys.argv[1]) / "smoke.npy", film.astype(np.float16))
    ASSETS.mkdir(exist_ok=True)
    cover, left, right, top, bottom, front, back = film.reshape(-1, 7, SIDE, SIDE).transpose(1, 0, 2, 3)
    light = (left + right + top + bottom + front + back) / 6
    size = (ASSETS / "puffs.reel").write_bytes(b"".join(dds.packed(p) for p in zip(cover, light)))
    lean = [0.5 + 0.25 * (a - b) for a, b in ((right, left), (top, bottom))]
    size += (ASSETS / "puffs_lit.reel").write_bytes(b"".join(dds.packed(p) for p in zip(*lean)))
    # How much more there is from the front than on average, by how well it covers.
    share = np.polyfit(cover[cover > 0.05], ((front - back) / 2)[cover > 0.05], 1)
    print(f"{len(cover)} pictures, {size / 1e6:.1f} MB; toward the eye {share[0]:.2f} * cover {share[1]:+.2f}")
