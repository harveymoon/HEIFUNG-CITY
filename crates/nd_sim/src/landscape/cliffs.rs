//! [r34-wild] Cliffs: where the ground is steep, rock faces with ledges.
//!
//! A real site's heights come from 30 m cells (Copernicus GLO-30) laid on
//! the game's 10 m grid, so a canyon wall, a mesa's rim or a granite face
//! came out as an even steep slope. Where the slope says cliff
//! ([`CLIFF_SLOPE`]) the heights are sharpened ([`sharpen_cliffs`]): within
//! the reach of one source cell each node is pushed towards the top or the
//! foot of the drop round it, so the rim and the foot flatten into ledges
//! and the face between them steepens into rock. In arid canyon country
//! (Köppen B) the face is also stepped into benches ([`STRATA_BAND`]), the
//! layered walls of a canyon. Nothing rises above or sinks below the
//! heights round it, water and its banks are never touched, and it is done
//! once when the site is read ([`super::site`]), so the simulation and the
//! renderer stand on one ground. A city founded before cliffs keeps its
//! ground exactly as it was (`SiteGround::cliffs` 0).
//!
//! The renderer draws the steep ground as rock (`nd_procgen`'s ground
//! colours: banded strata in arid country, grey granite elsewhere) and lays
//! talus at the foot (`nd_procgen::terrain::rocks`).

use super::*;

/// Rise over run at which steep ground starts to be sharpened into a cliff
/// (about 40 degrees: steeper than any slope soil holds for long).
pub const CLIFF_SLOPE: f32 = 0.85;
/// Rise over run at which the renderer draws bare rock in full.
pub const ROCK_SLOPE: f32 = 1.2;
/// How far round a node the drop it belongs to is looked for, in nodes
/// (three 10 m nodes: a 30 m source cell either side).
const REACH: usize = 3;
/// How much of the sharpened height is taken at a full cliff.
const STRENGTH: f32 = 0.85;
/// [r34-wild] The height of one bench of a canyon wall's strata, metres.
pub const STRATA_BAND: f32 = 18.0;
/// Least drop across the reach worth sharpening, metres.
const MIN_DROP: f32 = 8.0;

/// Is a Köppen code arid (group B: desert and steppe)?
pub fn arid_koppen(code: &str) -> bool {
    code.as_bytes().first() == Some(&b'B')
}

/// The contrast curve: 0 and 1 stay, the middle steepens (continuous,
/// flat at both ends: the rim and the foot).
fn contrast(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        0.5 * (2.0 * t).powf(2.4)
    } else {
        1.0 - 0.5 * (2.0 * (1.0 - t)).powf(2.4)
    }
}

/// Rise over run at node `k` of an `n` by `n` grid of `CELL` spacing.
fn slope_at(h: &[f32], n: usize, k: usize) -> f32 {
    let (i, j) = (k % n, k / n);
    let at = |i: usize, j: usize| h[j * n + i];
    let (i0, i1) = (i.saturating_sub(1), (i + 1).min(n - 1));
    let (j0, j1) = (j.saturating_sub(1), (j + 1).min(n - 1));
    let dx = (at(i1, j) - at(i0, j)) / ((i1 - i0).max(1) as f32 * CELL);
    let dy = (at(i, j1) - at(i, j0)) / ((j1 - j0).max(1) as f32 * CELL);
    (dx * dx + dy * dy).sqrt()
}

/// Sharpen the steep ground of a site's height grid (`n` by `n` nodes,
/// `wet` its water) into cliffs; `arid` steps the faces into strata.
/// Returns how many nodes moved. Deterministic: a pure function of the grid.
pub fn sharpen_cliffs(h: &mut [f32], wet: &[bool], n: usize, arid: bool) -> usize {
    if n < 2 * REACH + 1 {
        return 0;
    }
    let src: Vec<f32> = h.to_vec();
    let total = n * n;
    // Water and the nodes within the reach of it stay as they are.
    let mut near_wet = vec![false; total];
    for k in (0..total).filter(|&k| wet[k]) {
        let (i, j) = (k % n, k / n);
        for jj in j.saturating_sub(REACH + 1)..=(j + REACH + 1).min(n - 1) {
            for ii in i.saturating_sub(REACH + 1)..=(i + REACH + 1).min(n - 1) {
                near_wet[jj * n + ii] = true;
            }
        }
    }
    let mut moved = 0;
    for k in 0..total {
        if near_wet[k] {
            continue;
        }
        let s = slope_at(&src, n, k);
        let w = smoothstep(CLIFF_SLOPE * 0.75, CLIFF_SLOPE * 1.35, s);
        if w <= 0.0 {
            continue;
        }
        let (i, j) = (k % n, k / n);
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for jj in j.saturating_sub(REACH)..=(j + REACH).min(n - 1) {
            for ii in i.saturating_sub(REACH)..=(i + REACH).min(n - 1) {
                let v = src[jj * n + ii];
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        let drop = hi - lo;
        if drop < MIN_DROP {
            continue;
        }
        let t = (src[k] - lo) / drop;
        let mut target = lo + drop * contrast(t);
        if arid {
            // Benches: each band's lower part a ledge, its upper part the
            // riser; held between the drop's own top and foot.
            let u = target / STRATA_BAND;
            let f = u - u.floor();
            let stepped = (u.floor() + smoothstep(0.5, 1.0, f)) * STRATA_BAND;
            target = (target + (stepped - target) * 0.7).clamp(lo, hi);
        }
        let new = src[k] + (target - src[k]) * w * STRENGTH;
        if (new - src[k]).abs() > 0.05 {
            h[k] = new.max(SITE_LAND_MIN);
            moved += 1;
        }
    }
    moved
}

impl Landscape {
    /// [r34-wild] Arid country: a real site in Köppen group B, or a
    /// generated desert map. Canyon walls show strata; hoodoos and buttes
    /// stand on its bare ground.
    pub fn is_arid(&self) -> bool {
        match &self.site {
            Some(s) if !s.koppen.is_empty() => arid_koppen(&s.koppen),
            _ => self.params.climate == Climate::Desert,
        }
    }

    /// [r34-wild] The natural ground's rise over run at `p` (over 10 m
    /// either way): a cliff from [`CLIFF_SLOPE`].
    pub fn natural_slope(&self, p: Vec2) -> f32 {
        if self.is_flat() {
            return 0.0;
        }
        let d = CELL;
        let dx = (self.height(p + Vec2::X * d) - self.height(p - Vec2::X * d)) / (2.0 * d);
        let dy = (self.height(p + Vec2::Y * d) - self.height(p - Vec2::Y * d)) / (2.0 * d);
        (dx * dx + dy * dy).sqrt()
    }

    /// [r34-wild] Uphill from `p` (unit vector; zero on level ground).
    pub fn uphill(&self, p: Vec2) -> Vec2 {
        let d = CELL;
        let dx = self.height(p + Vec2::X * d) - self.height(p - Vec2::X * d);
        let dy = self.height(p + Vec2::Y * d) - self.height(p - Vec2::Y * d);
        Vec2::new(dx, dy).normalize_or_zero()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A smooth ramp from 0 to 60 m across 60 m (slope 1), as a 30 m
    /// source laid on the 10 m grid gives a canyon wall.
    fn ramp(n: usize) -> Vec<f32> {
        (0..n * n)
            .map(|k| {
                let x = (k % n) as f32 * CELL;
                let t = ((x - 100.0) / 60.0).clamp(0.0, 1.0);
                5.0 + 60.0 * t
            })
            .collect()
    }

    fn steepest(h: &[f32], n: usize) -> f32 {
        let j = n / 2;
        (0..n - 1).map(|i| (h[j * n + i + 1] - h[j * n + i]).abs() / CELL).fold(0.0, f32::max)
    }

    #[test]
    fn a_steep_ramp_becomes_a_cliff_with_a_rim_and_a_foot() {
        let n = 30;
        let mut h = ramp(n);
        let before = h.clone();
        let wet = vec![false; n * n];
        let moved = sharpen_cliffs(&mut h, &wet, n, false);
        assert!(moved > 0);
        assert!(steepest(&h, n) > steepest(&before, n) * 1.3, "the face steepens: {} -> {}", steepest(&before, n), steepest(&h, n));
        // Nothing rises above the top or sinks below the foot.
        for k in 0..n * n {
            assert!(h[k] >= 5.0 - 1e-3 && h[k] <= 65.0 + 1e-3);
        }
        // The level ground beyond the reach is untouched.
        let j = n / 2;
        assert_eq!(h[j * n + 2], before[j * n + 2]);
        assert_eq!(h[j * n + n - 2], before[j * n + n - 2]);
    }

    #[test]
    fn gentle_ground_and_water_are_left_alone() {
        let n = 30;
        // A gentle hillside: 1 in 4.
        let mut h: Vec<f32> = (0..n * n).map(|k| 3.0 + (k % n) as f32 * CELL * 0.25).collect();
        let before = h.clone();
        assert_eq!(sharpen_cliffs(&mut h, &vec![false; n * n], n, true), 0);
        assert_eq!(h, before);
        // A cliff beside water stays as it is (the banks never move).
        let mut h = ramp(n);
        let before = h.clone();
        let wet: Vec<bool> = (0..n * n).map(|k| (k % n) == 12).collect();
        sharpen_cliffs(&mut h, &wet, n, false);
        let j = n / 2;
        for i in 9..=15 {
            assert_eq!(h[j * n + i], before[j * n + i], "node {i} by the water moved");
        }
    }

    #[test]
    fn arid_walls_are_stepped_into_benches_and_it_is_deterministic() {
        let n = 40;
        let tall: Vec<f32> = (0..n * n)
            .map(|k| {
                let x = (k % n) as f32 * CELL;
                5.0 + 120.0 * ((x - 100.0) / 120.0).clamp(0.0, 1.0)
            })
            .collect();
        let (mut a, mut b, mut c) = (tall.clone(), tall.clone(), tall.clone());
        let wet = vec![false; n * n];
        sharpen_cliffs(&mut a, &wet, n, true);
        sharpen_cliffs(&mut b, &wet, n, true);
        sharpen_cliffs(&mut c, &wet, n, false);
        assert_eq!(a, b, "the same grid sharpens the same way");
        assert_ne!(a, c, "arid walls differ from plain cliffs");
        // A bench: somewhere along the wall a step flatter than the ramp.
        let j = n / 2;
        let steps: Vec<f32> = (10..22).map(|i| (a[j * n + i + 1] - a[j * n + i]) / CELL).collect();
        assert!(steps.iter().any(|s| *s < 0.6), "a ledge on the wall: {steps:?}");
        assert!(steps.iter().any(|s| *s > 1.2), "a riser on the wall: {steps:?}");
    }

    #[test]
    fn arid_is_koppen_b() {
        assert!(arid_koppen("BWh"));
        assert!(arid_koppen("BSk"));
        assert!(!arid_koppen("Csb"));
        assert!(!arid_koppen(""));
    }
}
