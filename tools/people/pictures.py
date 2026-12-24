"""[r45-people] The pictures people wear, made here from noise and from the
source's own shapes, no photo of anyone: folds of cloth."""

import os

import numpy as np

import dds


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


def build(out):
    return {"folds.dds": folds(os.path.join(out, "folds.dds"))}


if __name__ == "__main__":
    import sys

    print(build(sys.argv[1]))
