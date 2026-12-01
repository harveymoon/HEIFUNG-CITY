//! Surface model to bare ground, on the 30 m work grid, then up to 10 m.
//!
//! Steps, in order (each recorded in `site.height_info.cleanup`):
//! 1. **error-mask**: drop cells whose GLO-30 height error (HEM) is above
//!    [`ERR_MAX_M`] (radar shadow, layover).
//! 2. **canopy-removal**: X-band radar sees part of the canopy, so forest
//!    reads too high. Without a canopy-height layer, subtract a bias
//!    estimated from the climate group ([`canopy_bias_m`]) times the local
//!    tree share (blurred over 90 m so forest edges ramp, not step).
//! 3. **built-up-opening**: a morphological opening (min then max) over
//!    150 m removes building bumps; blended in by the built-up share.
//! 4. **despike**: a cell more than 4 m plus 3 median absolute deviations
//!    from the median of its 5x5 neighbours is dropped (two passes).
//! 5. **void-fill**: holes filled from their edges inward, then relaxed
//!    (Laplace) so the patch is smooth.
//! 6. **bilateral**: edge-keeping smoothing: averages small noise (the
//!    2-4 m of GLO-30) but keeps cliffs and terrace edges. Strength from
//!    `ConvertOptions::smoothing`.
//! 7. **upsample**: Catmull-Rom to the 10 m grid, plus seeded value noise
//!    at 40 m and 20 m whose amplitude follows the local slope: flat ground
//!    stays flat (buildable), slopes get texture, and the added slope is at
//!    most ~a quarter of the slope already there.
//!
//! Heights stay in the source datum here; [`crate::water`] moves 0 m to
//! local sea level.

use crate::util::{median, value_noise};
use crate::{ConvertOptions, Work};
use wi_site::{Grid, Site};

/// Despike: a cell this far (plus 3 MAD) from its 5x5 median is dropped.
pub const SPIKE_M: f32 = 4.0;

/// Height error above which a GLO-30 cell is not trusted, metres.
pub const ERR_MAX_M: f32 = 8.0;

/// How much higher than the ground a full forest reads in GLO-30, by Köppen
/// main group. GLO-30 (TanDEM-X, X-band) sits roughly half to two thirds
/// up the canopy; canopy heights: tropical ~25-30 m, temperate ~15-20 m,
/// boreal ~10-15 m, dry and polar woods lower.
pub fn canopy_bias_m(koppen_class: u8) -> f32 {
    match wi_site::koppen_code(koppen_class).and_then(|c| c.chars().next()) {
        Some('A') => 15.0,
        Some('B') => 4.0,
        Some('C') => 9.0,
        Some('D') => 7.0,
        Some('E') => 3.0,
        _ => 8.0,
    }
}

pub fn apply(site: &mut Site, work: &mut Work, opts: &ConvertOptions) -> anyhow::Result<()> {
    let spec = work.coarse.spec;
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let h = &mut work.coarse.data;
    let log = &mut site.height_info.cleanup;

    // 1. Error mask.
    let mut masked = 0usize;
    for (v, e) in h.iter_mut().zip(&work.coarse_err.data) {
        if e.is_finite() && *e > ERR_MAX_M && v.is_finite() {
            *v = f32::NAN;
            masked += 1;
        }
    }
    log.push(format!("error-mask: HEM > {ERR_MAX_M} m dropped ({masked} cells)"));

    // 2. Canopy.
    let bias = canopy_bias_m(work.koppen_class);
    let tf = box_blur(&work.coarse_trees.data, nx, ny, 1);
    let mut forest_cells = 0usize;
    for (v, t) in h.iter_mut().zip(&tf) {
        if *t > 0.0 && v.is_finite() {
            *v -= bias * t;
            if *t > 0.5 {
                forest_cells += 1;
            }
        }
    }
    log.push(format!("canopy-removal: land-cover estimate {bias} m x tree share ({forest_cells} forest cells)"));

    // 3. Built-up opening.
    let bf = box_blur(&work.coarse_built.data, nx, ny, 1);
    let mut built_cells = 0usize;
    if bf.iter().any(|&b| b > 0.0) {
        let opened = dilate(&erode(h, nx, ny, 2), nx, ny, 2);
        for k in 0..h.len() {
            let w = crate::util::smoothstep(0.0, 0.5, bf[k]);
            if w > 0.0 && h[k].is_finite() && opened[k].is_finite() {
                h[k] += (opened[k] - h[k]) * w;
                if w > 0.5 {
                    built_cells += 1;
                }
            }
        }
    }
    log.push(format!("built-up-opening: 150 m min/max ({built_cells} built-up cells)"));

    // 4. Despike: two passes, 5x5 median and median absolute deviation, so
    // a spike smeared over a few cells by resampling is still caught.
    let mut spikes = 0usize;
    let mut nb = Vec::with_capacity(24);
    let mut dev = Vec::with_capacity(24);
    for _ in 0..2 {
        let snap = h.clone();
        for j in 0..ny {
            for i in 0..nx {
                let k = j * nx + i;
                if !snap[k].is_finite() {
                    continue;
                }
                nb.clear();
                for b in j.saturating_sub(2)..=(j + 2).min(ny - 1) {
                    for a in i.saturating_sub(2)..=(i + 2).min(nx - 1) {
                        let v = snap[b * nx + a];
                        if (a, b) != (i, j) && v.is_finite() {
                            nb.push(v);
                        }
                    }
                }
                if nb.len() < 8 {
                    continue;
                }
                let m = median(&nb);
                dev.clear();
                dev.extend(nb.iter().map(|v| (v - m).abs()));
                let mad = median(&dev);
                if (snap[k] - m).abs() > SPIKE_M + 3.0 * mad {
                    h[k] = f32::NAN;
                    spikes += 1;
                }
            }
        }
    }
    log.push(format!("despike: 2 passes, > {SPIKE_M} m + 3 MAD from the 5x5 median ({spikes} cells)"));

    // 5. Void fill.
    let holes: Vec<usize> = (0..h.len()).filter(|&k| !h[k].is_finite()).collect();
    fill_voids(h, nx, ny);
    for _ in 0..30 {
        let snap = h.clone();
        for &k in &holes {
            let (i, j) = (k % nx, k / nx);
            let mut s = 0.0;
            let mut n = 0.0;
            for (a, b) in [(i.wrapping_sub(1), j), (i + 1, j), (i, j.wrapping_sub(1)), (i, j + 1)] {
                if a < nx && b < ny {
                    s += snap[b * nx + a];
                    n += 1.0;
                }
            }
            h[k] = s / n;
        }
    }
    log.push(format!("void-fill: edges inward + Laplace relax ({} cells)", holes.len()));

    // 6. Bilateral.
    let sm = opts.smoothing.clamp(0.0, 1.0);
    if sm > 0.0 {
        let sigma_s = 0.7 + 1.6 * sm;
        let sigma_r = 1.5 + 4.0 * sm;
        let noise_scale: Vec<f32> = tf.iter().zip(&bf).map(|(t, b)| 1.0 + t + b).collect();
        *h = bilateral(h, nx, ny, sigma_s, sigma_r, &noise_scale);
        log.push(format!("bilateral: spatial {:.0} m, range {sigma_r:.1} m (x2 in forest / built-up)", sigma_s * 30.0));
    }

    // 7. Upsample with detail.
    let coarse = &work.coarse;
    let slope = slope_grid(coarse);
    let main = site.height.spec;
    let seed = work.seed;
    let detail = opts.detail.max(0.0) as f64;
    for j in 0..main.ny {
        for i in 0..main.nx {
            let (x, y) = main.pos(i, j);
            let mut v = catmull_rom(coarse, x, y) as f64;
            if detail > 0.0 {
                let s = (slope.sample(x, y) as f64).min(1.0);
                for (oct, lam) in [(1u64, 40.0), (2, 20.0)] {
                    v += detail * 0.08 * s * lam * value_noise(seed ^ oct, x, y, lam);
                }
            }
            site.height.set(i, j, v as f32);
        }
    }
    log.push(format!("upsample: Catmull-Rom 30 m -> 10 m, slope-scaled detail at 40 m and 20 m (x{detail})"));
    Ok(())
}

/// Mean over a (2r+1)² window (edges use the cells inside).
fn box_blur(v: &[f32], nx: usize, ny: usize, r: usize) -> Vec<f32> {
    let mut out = vec![0.0; v.len()];
    for j in 0..ny {
        for i in 0..nx {
            let (mut s, mut n) = (0.0, 0.0);
            for b in j.saturating_sub(r)..=(j + r).min(ny - 1) {
                for a in i.saturating_sub(r)..=(i + r).min(nx - 1) {
                    s += v[b * nx + a];
                    n += 1.0;
                }
            }
            out[j * nx + i] = s / n;
        }
    }
    out
}

/// Min (erode) or max (dilate) over a square window, separable, NaN-aware.
fn morph(v: &[f32], nx: usize, ny: usize, r: usize, take_min: bool) -> Vec<f32> {
    let pick = |a: f32, b: f32| {
        if !a.is_finite() {
            b
        } else if !b.is_finite() {
            a
        } else if take_min {
            a.min(b)
        } else {
            a.max(b)
        }
    };
    let mut tmp = vec![f32::NAN; v.len()];
    for j in 0..ny {
        for i in 0..nx {
            let mut m = f32::NAN;
            for a in i.saturating_sub(r)..=(i + r).min(nx - 1) {
                m = pick(m, v[j * nx + a]);
            }
            tmp[j * nx + i] = m;
        }
    }
    let mut out = vec![f32::NAN; v.len()];
    for j in 0..ny {
        for i in 0..nx {
            let mut m = f32::NAN;
            for b in j.saturating_sub(r)..=(j + r).min(ny - 1) {
                m = pick(m, tmp[b * nx + i]);
            }
            out[j * nx + i] = m;
        }
    }
    out
}

fn erode(v: &[f32], nx: usize, ny: usize, r: usize) -> Vec<f32> {
    morph(v, nx, ny, r, true)
}

fn dilate(v: &[f32], nx: usize, ny: usize, r: usize) -> Vec<f32> {
    morph(v, nx, ny, r, false)
}

/// Fill NaN cells ring by ring from their valid neighbours (8-connected).
pub fn fill_voids(h: &mut [f32], nx: usize, ny: usize) {
    loop {
        let snap = h.to_vec();
        let mut changed = false;
        let mut left = false;
        for j in 0..ny {
            for i in 0..nx {
                let k = j * nx + i;
                if snap[k].is_finite() {
                    continue;
                }
                let (mut s, mut n) = (0.0f32, 0.0f32);
                for b in j.saturating_sub(1)..=(j + 1).min(ny - 1) {
                    for a in i.saturating_sub(1)..=(i + 1).min(nx - 1) {
                        let v = snap[b * nx + a];
                        if v.is_finite() {
                            s += v;
                            n += 1.0;
                        }
                    }
                }
                if n > 0.0 {
                    h[k] = s / n;
                    changed = true;
                } else {
                    left = true;
                }
            }
        }
        if !left || !changed {
            break;
        }
    }
    for v in h.iter_mut() {
        if !v.is_finite() {
            *v = 0.0;
        }
    }
}

/// Bilateral filter; the range sigma at each centre is scaled by `scale`.
fn bilateral(h: &[f32], nx: usize, ny: usize, sigma_s: f32, sigma_r: f32, scale: &[f32]) -> Vec<f32> {
    let r = (2.0 * sigma_s).ceil() as i32;
    let mut spatial = Vec::new();
    for dj in -r..=r {
        for di in -r..=r {
            spatial.push((di, dj, (-((di * di + dj * dj) as f32) / (2.0 * sigma_s * sigma_s)).exp()));
        }
    }
    let mut out = vec![0.0; h.len()];
    for j in 0..ny as i32 {
        for i in 0..nx as i32 {
            let k = j as usize * nx + i as usize;
            let c = h[k];
            let sr = sigma_r * scale[k];
            let inv = 1.0 / (2.0 * sr * sr);
            let (mut s, mut wsum) = (0.0f32, 0.0f32);
            for &(di, dj, ws) in &spatial {
                let (a, b) = (i + di, j + dj);
                if a < 0 || b < 0 || a >= nx as i32 || b >= ny as i32 {
                    continue;
                }
                let v = h[b as usize * nx + a as usize];
                let d = v - c;
                let w = ws * (-d * d * inv).exp();
                s += v * w;
                wsum += w;
            }
            out[k] = s / wsum;
        }
    }
    out
}

/// Slope (rise over run) of each work cell, central differences.
fn slope_grid(g: &Grid<f32>) -> Grid<f32> {
    let spec = g.spec;
    let (nx, ny) = (spec.nx, spec.ny);
    let mut out = Grid::filled(spec, 0.0f32);
    for j in 0..ny {
        for i in 0..nx {
            let (i0, i1) = (i.saturating_sub(1), (i + 1).min(nx - 1));
            let (j0, j1) = (j.saturating_sub(1), (j + 1).min(ny - 1));
            let dx = (g.get(i1, j) - g.get(i0, j)) / ((i1 - i0).max(1) as f64 * spec.spacing_m) as f32;
            let dy = (g.get(i, j1) - g.get(i, j0)) / ((j1 - j0).max(1) as f64 * spec.spacing_m) as f32;
            out.set(i, j, (dx * dx + dy * dy).sqrt());
        }
    }
    out
}

/// Catmull-Rom bicubic sample at local (x, y), clamped at the edges.
pub fn catmull_rom(g: &Grid<f32>, x: f64, y: f64) -> f32 {
    let s = &g.spec;
    let fx = ((x - s.origin_x) / s.spacing_m).clamp(0.0, (s.nx - 1) as f64);
    let fy = ((y - s.origin_y) / s.spacing_m).clamp(0.0, (s.ny - 1) as f64);
    let (i, j) = (fx.floor() as i64, fy.floor() as i64);
    let (tx, ty) = ((fx - i as f64) as f32, (fy - j as f64) as f32);
    let w = |t: f32| {
        let (t2, t3) = (t * t, t * t * t);
        [(-t3 + 2.0 * t2 - t) * 0.5, (3.0 * t3 - 5.0 * t2 + 2.0) * 0.5, (-3.0 * t3 + 4.0 * t2 + t) * 0.5, (t3 - t2) * 0.5]
    };
    let (wx, wy) = (w(tx), w(ty));
    let at = |a: i64, b: i64| g.get(a.clamp(0, s.nx as i64 - 1) as u32, b.clamp(0, s.ny as i64 - 1) as u32);
    let mut v = 0.0;
    for (m, wyv) in wy.iter().enumerate() {
        let b = j - 1 + m as i64;
        let row = wx[0] * at(i - 1, b) + wx[1] * at(i, b) + wx[2] * at(i + 1, b) + wx[3] * at(i + 2, b);
        v += wyv * row;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voids_fill_smoothly() {
        let (nx, ny) = (10, 10);
        let mut h: Vec<f32> = (0..100).map(|k| (k % 10) as f32).collect();
        for k in [44, 45, 54, 55] {
            h[k] = f32::NAN;
        }
        fill_voids(&mut h, nx, ny);
        assert!(h.iter().all(|v| v.is_finite()));
        assert!((h[44] - 4.0).abs() < 1.0, "{}", h[44]);
    }

    #[test]
    fn opening_removes_bumps_keeps_plain() {
        let (nx, ny) = (20, 20);
        let mut h = vec![5.0f32; 400];
        h[205] = 25.0;
        h[206] = 25.0;
        let o = dilate(&erode(&h, nx, ny, 2), nx, ny, 2);
        assert!(o.iter().all(|&v| v == 5.0));
    }

    #[test]
    fn bilateral_keeps_a_cliff() {
        let (nx, ny) = (20, 20);
        let h: Vec<f32> = (0..400).map(|k| if k % 20 < 10 { 0.0 } else { 30.0 }).collect();
        let out = bilateral(&h, nx, ny, 1.5, 3.5, &[1.0; 400]);
        assert!(out[9].abs() < 0.01 && (out[10] - 30.0).abs() < 0.01);
    }
}
