"""[r45-people] Block-compressed pictures with all their mips, in numpy: BC4
(one channel) and BC5 (two), as `nd_textures` reads them."""

import struct

import numpy as np

BC4, BC5 = 80, 83


def blocks(x):
    """One channel (H, W), 0 to 1, as BC4 blocks."""
    h, w = x.shape
    b = np.clip(np.round(x * 255), 0, 255).astype(int)
    b = np.pad(b, ((0, -h % 4), (0, -w % 4)), mode="edge")
    b = b.reshape(b.shape[0] // 4, 4, b.shape[1] // 4, 4).transpose(0, 2, 1, 3).reshape(-1, 16)
    lo, hi = b.min(1), b.max(1)
    # Eight steps from the highest down to the lowest.
    flat = hi == lo
    step = np.round((hi[:, None] - b) * 7 / np.where(flat, 1, hi - lo)[:, None]).astype(int)
    code = np.where(step == 0, 0, np.where(step == 7, 1, step + 1))
    code[flat] = 0
    bits = (code.astype(np.uint64) << (3 * np.arange(16, dtype=np.uint64))[None]).sum(1, dtype=np.uint64)
    out = np.zeros((len(b), 8), "u1")
    out[:, 0], out[:, 1] = hi, lo
    for i in range(6):
        out[:, 2 + i] = (bits >> np.uint64(8 * i)).astype(np.uint64) & np.uint64(255)
    return out


def half(x):
    """The next mip: every four texels' mean (the last axes are H, W)."""
    h, w = x.shape[-2:]
    x = x[..., : max(h // 2 * 2, 1), : max(w // 2 * 2, 1)]
    if h > 1:
        x = (x[..., 0::2, :] + x[..., 1::2, :]) / 2
    if w > 1:
        x = (x[..., :, 0::2] + x[..., :, 1::2]) / 2
    return x


def packed(channels, below=None):
    """The file of one or two channels (H, W), 0 to 1, with their mips;
    `below(x, level)` may touch up a mip."""
    x = np.stack(channels)
    h, w = x.shape[1:]
    data, levels = b"", 0
    while True:
        y = below(x, levels) if below else x
        b = [blocks(c) for c in y]
        data += np.concatenate(b, 1).tobytes()
        levels += 1
        if x.shape[1] == 1 and x.shape[2] == 1:
            break
        x = half(x)
    head = bytearray(148)
    head[:4] = b"DDS "
    struct.pack_into("<7I", head, 4, 124, 0x1 | 0x2 | 0x4 | 0x1000 | 0x20000 | 0x80000, h, w, len(blocks(channels[0])) * 8 * len(channels), 0, levels)
    struct.pack_into("<3I", head, 76, 32, 0x4, 0x30315844)
    struct.pack_into("<I", head, 108, 0x1000 | 0x400000 | 0x8)
    struct.pack_into("<5I", head, 128, BC4 if len(channels) == 1 else BC5, 3, 0, 1, 0)
    return bytes(head) + data


def write(path, channels, below=None):
    """[`packed`], to a file; how long it is."""
    data = packed(channels, below)
    with open(path, "wb") as f:
        f.write(data)
    return len(data)
