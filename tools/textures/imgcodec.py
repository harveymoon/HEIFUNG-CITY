"""[r36-tex] Image codecs for the texture pipeline, in the standard library only.

- PNG: decode (8 and 16 bit, grey, grey+alpha, RGB, RGBA, palette; not
  interlaced) and encode (8-bit RGB/RGBA, for previews and contact sheets).
- Block compression: BC1 (colour, 4 bits a texel) and BC5 (two channels, 8
  bits a texel: the normal map's x and y), with a full mip chain.
- DDS: written with the DX10 header (the game reads it, `nd_textures::dds`).

Images are kept as flat lists of floats, one list per channel (`Img`), which
is slow but simple; a 1K set takes a few tens of seconds.
"""

import math
import struct
import zlib

PNG_SIG = b"\x89PNG\r\n\x1a\n"


class Img:
    """A `w` x `h` image as one list of floats (0..1) per channel."""

    def __init__(self, w, h, chans):
        self.w, self.h, self.ch = w, h, chans

    def channel(self, k):
        return self.ch[min(k, len(self.ch) - 1)]


def decode_png(data):
    """PNG bytes -> Img (channels as stored: 1 grey, 2 grey+alpha, 3 RGB, 4 RGBA)."""
    if data[:8] != PNG_SIG:
        raise ValueError("not a PNG")
    pos, idat, plte = 8, [], None
    w = h = depth = ctype = 0
    while pos < len(data):
        (n,) = struct.unpack(">I", data[pos:pos + 4])
        kind = data[pos + 4:pos + 8]
        body = data[pos + 8:pos + 8 + n]
        pos += 12 + n
        if kind == b"IHDR":
            w, h, depth, ctype, _, _, inter = struct.unpack(">IIBBBBB", body)
            if inter:
                raise ValueError("interlaced PNG")
        elif kind == b"PLTE":
            plte = body
        elif kind == b"IDAT":
            idat.append(body)
        elif kind == b"IEND":
            break
    if w <= 0 or h <= 0 or w > 16384 or h > 16384:
        raise ValueError("bad PNG size")
    comps = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[ctype]
    bpp = max(1, comps * depth // 8)
    stride = (w * comps * depth + 7) // 8
    raw = zlib.decompress(b"".join(idat))
    out = bytearray(stride * h)
    prev = bytearray(stride)
    p = 0
    for y in range(h):
        ft = raw[p]
        line = bytearray(raw[p + 1:p + 1 + stride])
        p += 1 + stride
        if ft == 1:
            for i in range(bpp, stride):
                line[i] = (line[i] + line[i - bpp]) & 255
        elif ft == 2:
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 255
        elif ft == 3:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + ((a + prev[i]) >> 1)) & 255
        elif ft == 4:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[i] = (line[i] + pr) & 255
        out[y * stride:(y + 1) * stride] = line
        prev = line
    n = w * h
    if ctype == 3:
        if depth != 8:
            raise ValueError("palette PNG must be 8 bit")
        chans = [[0.0] * n for _ in range(3)]
        for i in range(n):
            k = out[i] * 3
            for c in range(3):
                chans[c][i] = plte[k + c] / 255.0
        return Img(w, h, chans)
    if depth == 8:
        chans = [[v / 255.0 for v in out[c::comps]] for c in range(comps)]
    elif depth == 16:
        vals = struct.unpack(">%dH" % (n * comps), bytes(out))
        chans = [[v / 65535.0 for v in vals[c::comps]] for c in range(comps)]
    else:
        raise ValueError("PNG bit depth %d" % depth)
    return Img(w, h, chans)


def encode_png(img):
    """Img (3 or 4 channels) -> 8-bit PNG bytes (no filtering)."""
    comps = min(4, max(3, len(img.ch)))
    ctype = 6 if comps == 4 else 2
    rows = bytearray()
    chans = [img.channel(c) for c in range(comps)]
    for y in range(img.h):
        rows.append(0)
        base = y * img.w
        for x in range(img.w):
            for c in range(comps):
                v = chans[c][base + x]
                rows.append(0 if v <= 0 else 255 if v >= 1 else int(v * 255 + 0.5))

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)

    return PNG_SIG + chunk(b"IHDR", struct.pack(">IIBBBBB", img.w, img.h, 8, ctype, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(bytes(rows), 6)) + chunk(b"IEND", b"")


def srgb_to_linear(v):
    return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4


def linear_to_srgb(v):
    if v <= 0.0:
        return 0.0
    if v >= 1.0:
        return 1.0
    return v * 12.92 if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055


def resize_box(chan, w, h, nw, nh):
    """Box-filter one channel from w x h down to nw x nh (integer factor)."""
    fx, fy = w // nw, h // nh
    k = 1.0 / (fx * fy)
    out = [0.0] * (nw * nh)
    for y in range(nh):
        for x in range(nw):
            s = 0.0
            for j in range(fy):
                row = (y * fy + j) * w + x * fx
                s += sum(chan[row:row + fx])
            out[y * nw + x] = s * k
    return out


def half(chan, w, h):
    """One mip step: 2x2 box (a 1-texel side stays 1)."""
    nw, nh = max(1, w // 2), max(1, h // 2)
    if w == 1 or h == 1:
        out = [0.0] * (nw * nh)
        for y in range(nh):
            for x in range(nw):
                a = chan[min(y * 2, h - 1) * w + min(x * 2, w - 1)]
                b = chan[min(y * 2 + (h > 1), h - 1) * w + min(x * 2 + (w > 1), w - 1)]
                out[y * nw + x] = (a + b) * 0.5
        return out, nw, nh
    out = [0.0] * (nw * nh)
    for y in range(nh):
        r0 = 2 * y * w
        r1 = r0 + w
        for x in range(nw):
            i = 2 * x
            out[y * nw + x] = (chan[r0 + i] + chan[r0 + i + 1] + chan[r1 + i] + chan[r1 + i + 1]) * 0.25
    return out, nw, nh


def mip_chain(chans, w, h, renorm_normal=False):
    """[(w, h, chans)] from full size down to 1x1. Channels are averaged as
    given (pass linear colour); with `renorm_normal` the first two channels
    are a tangent normal's x, y in -1..1 and are renormalised each level."""
    levels = [(w, h, chans)]
    while w > 1 or h > 1:
        nxt = []
        for c in chans:
            o, nw, nh = half(c, w, h)
            nxt.append(o)
        w, h, chans = nw, nh, nxt
        if renorm_normal:
            xs, ys = chans[0], chans[1]
            for i in range(len(xs)):
                x, y = xs[i], ys[i]
                z2 = max(0.0, 1.0 - x * x - y * y)
                # The average of unit vectors is shorter; z from the average.
                ln = math.sqrt(x * x + y * y + z2) or 1.0
                xs[i], ys[i] = x / ln, y / ln
        levels.append((w, h, chans))
    return levels


def _block(chan, w, h, bx, by):
    out = []
    for j in range(4):
        row = min(by * 4 + j, h - 1) * w
        for i in range(4):
            out.append(chan[row + min(bx * 4 + i, w - 1)])
    return out


def _q(v, bits):
    m = (1 << bits) - 1
    return 0 if v <= 0 else m if v >= 1 else int(v * m + 0.5)


def bc1(r, g, b, w, h):
    """BC1 blocks (opaque, 4-colour mode) of an image in 0..1 (encode in the
    space the texture is sampled in: sRGB bytes for colour)."""
    out = bytearray()
    for by in range((h + 3) // 4):
        for bx in range((w + 3) // 4):
            R, G, B = _block(r, w, h, bx, by), _block(g, w, h, bx, by), _block(b, w, h, bx, by)
            mr, mg, mb = sum(R) / 16, sum(G) / 16, sum(B) / 16
            # Principal axis by a few power iterations of the covariance.
            cxx = cxy = cxz = cyy = cyz = czz = 0.0
            for i in range(16):
                x, y, z = R[i] - mr, G[i] - mg, B[i] - mb
                cxx += x * x; cxy += x * y; cxz += x * z; cyy += y * y; cyz += y * z; czz += z * z
            ax, ay, az = 0.577, 0.577, 0.577
            for _ in range(4):
                nx = cxx * ax + cxy * ay + cxz * az
                ny = cxy * ax + cyy * ay + cyz * az
                nz = cxz * ax + cyz * ay + czz * az
                ln = math.sqrt(nx * nx + ny * ny + nz * nz)
                if ln < 1e-12:
                    break
                ax, ay, az = nx / ln, ny / ln, nz / ln
            ts = [(R[i] - mr) * ax + (G[i] - mg) * ay + (B[i] - mb) * az for i in range(16)]
            lo, hi = min(ts), max(ts)
            # Inset the ends a little (less error for the middle texels).
            inset = (hi - lo) / 16
            lo += inset
            hi -= inset
            c0 = (mr + ax * hi, mg + ay * hi, mb + az * hi)
            c1 = (mr + ax * lo, mg + ay * lo, mb + az * lo)
            p0 = (_q(c0[0], 5) << 11) | (_q(c0[1], 6) << 5) | _q(c0[2], 5)
            p1 = (_q(c1[0], 5) << 11) | (_q(c1[1], 6) << 5) | _q(c1[2], 5)
            if p0 == p1:
                out += struct.pack("<HHI", p0, p1, 0)
                continue
            if p0 < p1:
                p0, p1 = p1, p0
            # The four colours as decoded.
            def un(p):
                return (((p >> 11) & 31) / 31, ((p >> 5) & 63) / 63, (p & 31) / 31)
            e0, e1 = un(p0), un(p1)
            pal = [e0, e1, tuple((2 * a + b_) / 3 for a, b_ in zip(e0, e1)), tuple((a + 2 * b_) / 3 for a, b_ in zip(e0, e1))]
            bits = 0
            for i in range(16):
                best, bi = 1e9, 0
                for k in range(4):
                    pc = pal[k]
                    d = (R[i] - pc[0]) ** 2 + (G[i] - pc[1]) ** 2 + (B[i] - pc[2]) ** 2
                    if d < best:
                        best, bi = d, k
                bits |= bi << (2 * i)
            out += struct.pack("<HHI", p0, p1, bits)
    return bytes(out)


def bc4(c, w, h):
    """BC4 blocks (unsigned, 8-value mode) of one channel in 0..1."""
    out = bytearray()
    remap = [1, 7, 6, 5, 4, 3, 2, 0]
    for by in range((h + 3) // 4):
        for bx in range((w + 3) // 4):
            v = _block(c, w, h, bx, by)
            lo, hi = min(v), max(v)
            a0, a1 = _q(hi, 8), _q(lo, 8)
            if a0 == a1:
                out += bytes([a0, a1, 0, 0, 0, 0, 0, 0])
                continue
            span = (a0 - a1) / 255.0
            bits = 0
            for i in range(16):
                k = int((v[i] - a1 / 255.0) / span * 7 + 0.5)
                k = 0 if k < 0 else 7 if k > 7 else k
                bits |= remap[k] << (3 * i)
            out += bytes([a0, a1]) + bits.to_bytes(6, "little")
    return bytes(out)


def bc5(x, y, w, h):
    """BC5: two BC4 blocks (x then y) per 4x4."""
    a, b = bc4(x, w, h), bc4(y, w, h)
    out = bytearray()
    for i in range(0, len(a), 8):
        out += a[i:i + 8] + b[i:i + 8]
    return bytes(out)


DXGI_BC1_UNORM, DXGI_BC1_UNORM_SRGB, DXGI_BC5_UNORM = 71, 72, 83


def dds(w, h, mips, dxgi, payload):
    """A DDS file with the DX10 header around `payload` (all mips, largest first)."""
    block = 8 if dxgi in (DXGI_BC1_UNORM, DXGI_BC1_UNORM_SRGB) else 16
    pitch = max(1, (w + 3) // 4) * block
    flags = 0x1 | 0x2 | 0x4 | 0x1000 | 0x20000 | 0x80000  # caps height width pixelformat mipmapcount linearsize
    pf = struct.pack("<II4sIIIII", 32, 0x4, b"DX10", 0, 0, 0, 0, 0)
    head = struct.pack("<IIIIIII", 124, flags, h, w, pitch * ((h + 3) // 4), 0, mips) + b"\0" * 44 + pf + struct.pack("<IIIII", 0x1000 | 0x400000 | 0x8, 0, 0, 0, 0)
    dx10 = struct.pack("<IIIII", dxgi, 3, 0, 1, 0)
    return b"DDS " + head + dx10 + payload


def read_dds_header(data):
    """(w, h, mips, dxgi) of a DDS written by `dds`."""
    if data[:4] != b"DDS ":
        raise ValueError("not a DDS")
    h, w = struct.unpack("<II", data[12:20])
    (mips,) = struct.unpack("<I", data[28:32])
    (dxgi,) = struct.unpack("<I", data[128:132])
    return w, h, mips, dxgi


# [r36-trees] BC3 (colour + a BC4 alpha block) for the foliage atlas's
# alpha-tested leaves.
DXGI_BC3_UNORM_SRGB = 78


def bc3(r, g, b, a, w, h):
    """BC3 blocks: the alpha as a BC4 block, then the colour as a BC1 block
    (always read in its four-colour mode)."""
    al, col = bc4(a, w, h), bc1(r, g, b, w, h)
    out = bytearray()
    for i in range(0, len(al), 8):
        out += al[i:i + 8] + col[i:i + 8]
    return bytes(out)
