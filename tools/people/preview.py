"""[r45-people] Pictures of the game's people for whoever works on them: a
list of meshes (always dressed: the game's files hold nothing else) lit by a
sun and a sky, no game needed."""

import numpy as np
from PIL import Image

import raster

SUN = np.array([0.45, 0.65, 0.62]) / np.linalg.norm([0.45, 0.65, 0.62])


def smooth_normals(v, t):
    n = np.zeros_like(v)
    c = np.cross(v[t[:, 1]] - v[t[:, 0]], v[t[:, 2]] - v[t[:, 0]])
    for i in range(3):
        for k in range(3):
            n[:, k] += np.bincount(t[:, i], c[:, k], len(v))
    return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)


def picture(meshes, w, h, center, scale, yaw=0.0, pitch=0.0, wire=False, aa=2):
    """`meshes`: dicts of `v` (N, 3), `t` (T, 3), `c` colors (3,) or (N, 3)
    linear, optional `n` normals. The camera looks along -Z, `scale` pixels to
    the unit, `center` in the middle; `yaw` turns the people."""
    W, H = w * aa, h * aa
    cy, sy, cp, sp = np.cos(yaw), np.sin(yaw), np.cos(pitch), np.sin(pitch)
    R = np.array([[1, 0, 0], [0, cp, -sp], [0, sp, cp]]) @ np.array([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]])
    P, N, C, T, at = [], [], [], [], 0
    for m in meshes:
        v, t = np.asarray(m["v"], float), np.asarray(m["t"], int)
        n = m.get("n")
        n = smooth_normals(v, t) if n is None else np.asarray(n, float)
        c = np.broadcast_to(np.asarray(m["c"], float), v.shape)
        P.append((v - np.asarray(center, float)) @ R.T)
        N.append(n @ R.T)
        C.append(c)
        T.append(t + at)
        at += len(v)
    P, N, C, T = np.concatenate(P), np.concatenate(N), np.concatenate(C), np.concatenate(T)
    xy = np.stack([W / 2 + P[:, 0] * scale * aa, H / 2 - P[:, 1] * scale * aa], 1)
    # Both sides, as the game draws them; the inside of a cloth sees little sky.
    a, b, c = xy[T[:, 0]], xy[T[:, 1]], xy[T[:, 2]]
    inside = ((b[:, 0] - a[:, 0]) * (c[:, 1] - a[:, 1]) - (c[:, 0] - a[:, 0]) * (b[:, 1] - a[:, 1])) >= 0
    tri, u, v, _ = raster.nearest(xy[T], P[:, 2][T], W, H)
    img = np.ones((H, W, 3)) * [0.62, 0.66, 0.70]
    m = tri >= 0
    f = T[tri[m]]
    wts = np.stack([1 - u[m] - v[m], u[m], v[m]], 1)[:, :, None]
    n = (N[f] * wts).sum(1)
    n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-9)
    col = (C[f] * wts).sum(1)
    away = inside[tri[m]]
    n[away] *= -1
    col[away] *= 0.35
    hv = SUN + [0, 0, 1]
    hv = hv / np.linalg.norm(hv)
    d = np.clip(n @ SUN, 0, 1)[:, None]
    sky = 0.5 + 0.5 * n[:, 1:2]
    img[m] = col * (d * [1.05, 0.98, 0.88] + sky * [0.36, 0.40, 0.46] + 0.10) + np.clip(n @ hv, 0, 1)[:, None] ** 24 * 0.05
    if wire:
        edge = np.minimum(np.minimum(u, v), 1 - u - v) < 0.06
        img[m & edge] *= 0.45
    img = np.clip(img, 0, 1) ** (1 / 2.2)
    img = img.reshape(h, aa, w, aa, 3).mean((1, 3))
    return Image.fromarray((img * 255).astype("uint8"))


def row(images):
    s = Image.new("RGB", (sum(i.width for i in images), max(i.height for i in images)))
    x = 0
    for i in images:
        s.paste(i, (x, 0))
        x += i.width
    return s
