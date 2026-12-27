//! [r46-trees] BC3 written at run time: the pictures the far trees are drawn
//! with (`nd_procgen::tree_pictures`) are taken while a city loads, and go to
//! the graphics card a quarter the size they are taken at.

/// One level of `w` x `h` RGBA texels as BC3 blocks, row by row: a color and
/// how much of it there is.
pub fn encode_bc3(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    blocks(rgba, w, h, |t| (line_block(t, 3), color_block(t)))
}

/// Two channels of it as BC5 blocks: numbers that have nothing to do with
/// each other (a normal's two, on one of BC3's lines, came back up to a half
/// turn off).
pub fn encode_bc5(rgba: &[u8], w: usize, h: usize, channels: [usize; 2]) -> Vec<u8> {
    blocks(rgba, w, h, |t| (line_block(t, channels[0]), line_block(t, channels[1])))
}

fn blocks(rgba: &[u8], w: usize, h: usize, block: impl Fn(&[[u8; 4]; 16]) -> ([u8; 8], [u8; 8])) -> Vec<u8> {
    let mut out = Vec::with_capacity(w.div_ceil(4) * h.div_ceil(4) * 16);
    for by in 0..h.div_ceil(4) {
        for bx in 0..w.div_ceil(4) {
            let (a, b) = block(&std::array::from_fn(|i| {
                let k = ((by * 4 + i / 4).min(h - 1) * w + (bx * 4 + i % 4).min(w - 1)) * 4;
                [rgba[k], rgba[k + 1], rgba[k + 2], rgba[k + 3]]
            }));
            out.extend_from_slice(&a);
            out.extend_from_slice(&b);
        }
    }
    out
}

/// One channel: its ends and six steps between them.
fn line_block(t: &[[u8; 4]; 16], c: usize) -> [u8; 8] {
    let (lo, hi) = t.iter().fold((255u8, 0u8), |(lo, hi), t| (lo.min(t[c]), hi.max(t[c])));
    let mut bits = 0u64;
    if hi > lo {
        let d = (hi - lo) as u32;
        for (i, t) in t.iter().enumerate() {
            let step = ((hi - t[c]) as u32 * 14 + d) / (2 * d);
            let code = match step { 0 => 0, 7 => 1, s => s as u64 + 1 };
            bits |= code << (3 * i);
        }
    }
    let b = bits.to_le_bytes();
    [hi, lo, b[0], b[1], b[2], b[3], b[4], b[5]]
}

/// The first three channels: two ends on the line the sixteen lie along
/// best, and two steps between them.
fn color_block(t: &[[u8; 4]; 16]) -> [u8; 8] {
    let c: [[f32; 3]; 16] = std::array::from_fn(|i| [t[i][0] as f32, t[i][1] as f32, t[i][2] as f32]);
    let mut mean = [0.0f32; 3];
    let (mut lo, mut hi) = ([255.0f32; 3], [0.0f32; 3]);
    for p in &c {
        for k in 0..3 {
            mean[k] += p[k] / 16.0;
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let widest = (0..3).max_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b]))).unwrap_or(0);
    let (mut a, mut b) = (mean, mean);
    if hi[widest] - lo[widest] > 0.5 {
        let mut m = [[0.0f32; 3]; 3];
        for p in &c {
            let d = [p[0] - mean[0], p[1] - mean[1], p[2] - mean[2]];
            for i in 0..3 {
                for j in i..3 {
                    m[i][j] += d[i] * d[j];
                }
            }
        }
        (m[1][0], m[2][0], m[2][1]) = (m[0][1], m[0][2], m[1][2]);
        // (Starting along the widest channel's own spread.)
        let mut v = m[widest];
        for _ in 0..4 {
            let w = [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2]);
            let l = w.iter().fold(1e-9f32, |a, x| a.max(x.abs()));
            v = w.map(|x| x / l);
        }
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
        let v = v.map(|x| x / l);
        let (mut t0, mut t1) = (f32::MAX, f32::MIN);
        for p in &c {
            let s = (p[0] - mean[0]) * v[0] + (p[1] - mean[1]) * v[1] + (p[2] - mean[2]) * v[2];
            t0 = t0.min(s);
            t1 = t1.max(s);
        }
        // (A little inside the farthest two: less error over all sixteen.)
        let inset = (t1 - t0) / 32.0;
        a = [0, 1, 2].map(|k| mean[k] + v[k] * (t1 - inset));
        b = [0, 1, 2].map(|k| mean[k] + v[k] * (t0 + inset));
    }
    let pack = |p: [f32; 3]| {
        let q = |v: f32, n: f32| (v.clamp(0.0, 255.0) / 255.0 * n + 0.5) as u16;
        q(p[0], 31.0) << 11 | q(p[1], 63.0) << 5 | q(p[2], 31.0)
    };
    let wide = |p: u16| [(p >> 11) as f32 * 255.0 / 31.0, (p >> 5 & 63) as f32 * 255.0 / 63.0, (p & 31) as f32 * 255.0 / 31.0];
    let (p0, p1) = (pack(a), pack(b));
    let (e0, e1) = (wide(p0), wide(p1));
    let d = [e0[0] - e1[0], e0[1] - e1[1], e0[2] - e1[2]];
    let l = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    let mut bits = 0u32;
    if l > 0.0 {
        for (i, p) in c.iter().enumerate() {
            let s = ((p[0] - e1[0]) * d[0] + (p[1] - e1[1]) * d[1] + (p[2] - e1[2]) * d[2]) / l;
            // (Of the first end: none, a third, two thirds, all.)
            bits |= [1u32, 3, 2, 0][(s.clamp(0.0, 1.0) * 3.0 + 0.5) as usize] << (2 * i);
        }
    }
    let (x, y, z) = (p0.to_le_bytes(), p1.to_le_bytes(), bits.to_le_bytes());
    [x[0], x[1], y[0], y[1], z[0], z[1], z[2], z[3]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decode_rgba8, level_bytes, Dds, Format};

    /// What is written reads back: a smooth picture within a few steps of
    /// 255, one color exactly to the format's own grain, a hard edge kept.
    #[test]
    fn a_written_picture_reads_back() {
        let (w, h) = (36usize, 20usize);
        let off = |f: &dyn Fn(usize, usize) -> [u8; 4]| {
            let rgba: Vec<u8> = (0..w * h).flat_map(|i| f(i % w, i / w)).collect();
            let data = encode_bc3(&rgba, w, h);
            assert_eq!(data.len(), level_bytes(Format::Bc3Srgb, w as u32, h as u32));
            let back = decode_rgba8(&Dds { width: w as u32, height: h as u32, mips: 1, format: Format::Bc3Srgb, data: &data });
            rgba.iter().zip(&back).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
        };
        // (A color that goes two ways at once lies off a block's one line:
        // by half of the shorter way, 6 of 12 here, and the format's grain.)
        let two_ways = off(&|x, y| [(40 + x * 4) as u8, (60 + y * 5) as u8, (30 + x * 2) as u8, (x * 7) as u8]);
        assert!(two_ways <= 12, "{two_ways}");
        let one_way = off(&|x, _| [(40 + x * 4) as u8, (60 + x * 4) as u8, (30 + x * 2) as u8, (x * 7) as u8]);
        assert!(one_way <= 6, "{one_way}");
        assert!(off(&|_, _| [90, 131, 57, 200]) <= 4);
        assert!(off(&|x, _| if x % 4 < 2 { [20, 40, 10, 0] } else { [120, 160, 90, 255] }) <= 8);
        // Two channels that go their own ways.
        let rgba: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 7) as u8, 0, (200 - i / w * 9) as u8, (i * 37 % 251) as u8]).collect();
        let data = encode_bc5(&rgba, w, h, [0, 2]);
        let back = decode_rgba8(&Dds { width: w as u32, height: h as u32, mips: 1, format: Format::Bc5, data: &data });
        let worst = rgba.chunks(4).zip(back.chunks(4)).map(|(a, b)| a[0].abs_diff(b[0]).max(a[2].abs_diff(b[1]))).max().unwrap();
        assert!(worst <= 2, "{worst}");
    }
}
