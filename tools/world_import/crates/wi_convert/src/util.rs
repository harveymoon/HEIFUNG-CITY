//! Small shared tools: fast local->geo lookup, geographic raster sampling,
//! hash noise, distance transforms, connected components, isotonic fits.
//! Everything here is plain arithmetic in a fixed order, so the same input
//! gives the same output.

use wi_fetch::GeoRaster;
use wi_site::{GridSpec, LocalTm};

/// Local metres to latitude/longitude, fast: the exact projection on a
/// lattice every `STEP` metres, bilinear in between. Over 160 m the
/// projection is flat to well under a millimetre.
pub struct GeoLookup {
    x0: f64,
    y0: f64,
    nx: usize,
    ny: usize,
    lat: Vec<f64>,
    /// Longitude relative to the centre (no antimeridian wrap inside).
    rel_lon: Vec<f64>,
    lon0: f64,
}

const STEP: f64 = 160.0;

impl GeoLookup {
    /// Covers the square `[-half, half]²` (plus one lattice step).
    pub fn new(tm: &LocalTm, half: f64) -> Self {
        let n = (2.0 * half / STEP).ceil() as usize + 3;
        let x0 = -half - STEP;
        let y0 = -half - STEP;
        let (_, lon0) = tm.center();
        let mut lat = Vec::with_capacity(n * n);
        let mut rel_lon = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                let (la, lo) = tm.to_geo(x0 + i as f64 * STEP, y0 + j as f64 * STEP);
                lat.push(la);
                rel_lon.push((lo - lon0 + 540.0).rem_euclid(360.0) - 180.0);
            }
        }
        GeoLookup { x0, y0, nx: n, ny: n, lat, rel_lon, lon0 }
    }

    /// (lat, lon) in degrees; lon may run past ±180 near the antimeridian.
    pub fn geo(&self, x: f64, y: f64) -> (f64, f64) {
        let fx = ((x - self.x0) / STEP).clamp(0.0, (self.nx - 1) as f64 - 1e-9);
        let fy = ((y - self.y0) / STEP).clamp(0.0, (self.ny - 1) as f64 - 1e-9);
        let (i, j) = (fx as usize, fy as usize);
        let (tx, ty) = (fx - i as f64, fy - j as f64);
        let k = j * self.nx + i;
        let bl = |v: &Vec<f64>| {
            let a = v[k] + (v[k + 1] - v[k]) * tx;
            let b = v[k + self.nx] + (v[k + self.nx + 1] - v[k + self.nx]) * tx;
            a + (b - a) * ty
        };
        (bl(&self.lat), self.lon0 + bl(&self.rel_lon))
    }
}

/// Fractional (column, row) of a lat/lon in a raster.
fn raster_pos(r: &GeoRaster, lat: f64, lon: f64) -> (f64, f64) {
    let mut d = (lon - r.west_lon).rem_euclid(360.0);
    if d > 180.0 {
        d -= 360.0;
    }
    (d / r.dlon, (r.north_lat - lat) / r.dlat)
}

fn valid(r: &GeoRaster, v: f32) -> bool {
    v.is_finite() && r.nodata.is_none_or(|nd| v != nd) && v > -1.0e4
}

/// Bilinear sample; NaN outside the raster or when the valid corners carry
/// less than half the weight.
pub fn sample_bilinear(r: &GeoRaster, lat: f64, lon: f64) -> f32 {
    if r.is_empty() {
        return f32::NAN;
    }
    let (c, rw) = raster_pos(r, lat, lon);
    let (w, h) = (r.width as f64, r.height as f64);
    if c < -0.5 || rw < -0.5 || c > w - 0.5 || rw > h - 0.5 {
        return f32::NAN;
    }
    let c = c.clamp(0.0, w - 1.0);
    let rw = rw.clamp(0.0, h - 1.0);
    let (c0, r0) = (c.floor() as usize, rw.floor() as usize);
    let (c1, r1) = ((c0 + 1).min(r.width as usize - 1), (r0 + 1).min(r.height as usize - 1));
    let (tx, ty) = (c - c0 as f64, rw - r0 as f64);
    let mut acc = 0.0f64;
    let mut wsum = 0.0f64;
    for (cc, rr, wt) in [(c0, r0, (1.0 - tx) * (1.0 - ty)), (c1, r0, tx * (1.0 - ty)), (c0, r1, (1.0 - tx) * ty), (c1, r1, tx * ty)] {
        let v = r.data[rr * r.width as usize + cc];
        if valid(r, v) && wt > 0.0 {
            acc += v as f64 * wt;
            wsum += wt;
        }
    }
    if wsum < 0.5 {
        f32::NAN
    } else {
        (acc / wsum) as f32
    }
}

/// Nearest sample; NaN outside or at nodata.
pub fn sample_nearest(r: &GeoRaster, lat: f64, lon: f64) -> f32 {
    if r.is_empty() {
        return f32::NAN;
    }
    let (c, rw) = raster_pos(r, lat, lon);
    let (c, rw) = (c.round(), rw.round());
    if c < 0.0 || rw < 0.0 || c >= r.width as f64 || rw >= r.height as f64 {
        return f32::NAN;
    }
    let v = r.data[rw as usize * r.width as usize + c as usize];
    if valid(r, v) {
        v
    } else {
        f32::NAN
    }
}

/// splitmix64.
pub fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Hash of integer lattice coordinates to [-1, 1].
pub fn hash2(seed: u64, i: i64, j: i64) -> f64 {
    let h = mix(seed ^ mix((i as u64).wrapping_mul(0x1000_0000_01B3) ^ mix(j as u64)));
    (h >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

/// Smooth value noise in [-1, 1] with features `wavelength` metres apart.
pub fn value_noise(seed: u64, x: f64, y: f64, wavelength: f64) -> f64 {
    let (fx, fy) = (x / wavelength, y / wavelength);
    let (i, j) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - i, fy - j);
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let (sx, sy) = (s(tx), s(ty));
    let (i, j) = (i as i64, j as i64);
    let a = hash2(seed, i, j) + (hash2(seed, i + 1, j) - hash2(seed, i, j)) * sx;
    let b = hash2(seed, i, j + 1) + (hash2(seed, i + 1, j + 1) - hash2(seed, i, j + 1)) * sx;
    a + (b - a) * sy
}

/// Chamfer (3-4) distance in metres from every cell to the nearest cell
/// where `source` is true. `INFINITY` where there is none.
pub fn distance_to(spec: GridSpec, source: &[bool]) -> Vec<f32> {
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let d = spec.spacing_m as f32;
    let (a, b) = (d, d * std::f32::consts::SQRT_2);
    let mut out: Vec<f32> = source.iter().map(|&s| if s { 0.0 } else { f32::INFINITY }).collect();
    for j in 0..ny {
        for i in 0..nx {
            let k = j * nx + i;
            let mut v = out[k];
            if i > 0 {
                v = v.min(out[k - 1] + a);
            }
            if j > 0 {
                v = v.min(out[k - nx] + a);
                if i > 0 {
                    v = v.min(out[k - nx - 1] + b);
                }
                if i + 1 < nx {
                    v = v.min(out[k - nx + 1] + b);
                }
            }
            out[k] = v;
        }
    }
    for j in (0..ny).rev() {
        for i in (0..nx).rev() {
            let k = j * nx + i;
            let mut v = out[k];
            if i + 1 < nx {
                v = v.min(out[k + 1] + a);
            }
            if j + 1 < ny {
                v = v.min(out[k + nx] + a);
                if i + 1 < nx {
                    v = v.min(out[k + nx + 1] + b);
                }
                if i > 0 {
                    v = v.min(out[k + nx - 1] + b);
                }
            }
            out[k] = v;
        }
    }
    out
}

/// 4-connected components of the cells where `mask` is true. Returns the
/// label per cell (0 = not in mask) and the cells of each component, in
/// scan order of their first cell.
pub fn components(spec: GridSpec, mask: &[bool]) -> (Vec<u32>, Vec<Vec<usize>>) {
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let mut label = vec![0u32; mask.len()];
    let mut comps = Vec::new();
    let mut stack = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || label[start] != 0 {
            continue;
        }
        let id = comps.len() as u32 + 1;
        let mut cells = Vec::new();
        label[start] = id;
        stack.push(start);
        while let Some(k) = stack.pop() {
            cells.push(k);
            let (i, j) = (k % nx, k / nx);
            let mut push = |n: usize| {
                if mask[n] && label[n] == 0 {
                    label[n] = id;
                    stack.push(n);
                }
            };
            if i > 0 {
                push(k - 1);
            }
            if i + 1 < nx {
                push(k + 1);
            }
            if j > 0 {
                push(k - nx);
            }
            if j + 1 < ny {
                push(k + nx);
            }
        }
        cells.sort_unstable();
        comps.push(cells);
    }
    (label, comps)
}

/// Weighted least-squares fit of a non-increasing sequence (pool adjacent
/// violators).
pub fn fit_non_increasing(v: &[f32], w: &[f32]) -> Vec<f32> {
    // Blocks of (mean, weight, count).
    let mut blocks: Vec<(f64, f64, usize)> = Vec::with_capacity(v.len());
    for (k, &x) in v.iter().enumerate() {
        blocks.push((x as f64, w[k].max(1e-6) as f64, 1));
        while blocks.len() > 1 {
            let n = blocks.len();
            if blocks[n - 2].0 >= blocks[n - 1].0 {
                break;
            }
            let (m2, w2, c2) = blocks.pop().unwrap();
            let (m1, w1, c1) = blocks.pop().unwrap();
            blocks.push(((m1 * w1 + m2 * w2) / (w1 + w2), w1 + w2, c1 + c2));
        }
    }
    blocks.iter().flat_map(|&(m, _, c)| std::iter::repeat_n(m as f32, c)).collect()
}

/// Median of a slice (sorts a copy); NaN when empty.
pub fn median(v: &[f32]) -> f32 {
    percentile(v, 0.5)
}

/// `p`-quantile (0..1) of the finite values; NaN when none.
pub fn percentile(v: &[f32], p: f32) -> f32 {
    let mut s: Vec<f32> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if s.is_empty() {
        return f32::NAN;
    }
    s.sort_by(|a, b| a.total_cmp(b));
    s[((s.len() - 1) as f32 * p).round() as usize]
}

pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isotonic() {
        let f = fit_non_increasing(&[5.0, 6.0, 4.0, 4.5, 1.0], &[1.0; 5]);
        assert!(f.windows(2).all(|w| w[0] >= w[1]), "{f:?}");
        assert_eq!(f[0], 5.5);
        assert_eq!(f[4], 1.0);
    }

    #[test]
    fn chamfer() {
        let spec = GridSpec::centered(100.0, 10.0);
        let mut src = vec![false; spec.len()];
        src[spec.index(0, 0)] = true;
        let d = distance_to(spec, &src);
        assert_eq!(d[spec.index(3, 0)], 30.0);
        assert!((d[spec.index(3, 3)] - 42.43).abs() < 0.1);
    }

    #[test]
    fn lookup_matches_projection() {
        let tm = LocalTm::new(52.1, 5.3);
        let l = GeoLookup::new(&tm, 8000.0);
        for (x, y) in [(0.0, 0.0), (7123.0, -5432.1), (-7999.0, 7999.0)] {
            let (a, b) = l.geo(x, y);
            let (c, d) = tm.to_geo(x, y);
            assert!((a - c).abs() < 1e-8 && (b - d).abs() < 1e-8, "{a} {c} {b} {d}");
        }
    }
}
