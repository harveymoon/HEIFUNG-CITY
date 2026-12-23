//! [r43-land] The shape water cuts into a slope: ridges and gullies, drawn
//! over the sim's smooth ground.
//!
//! The sim's ground is a height every 8 or 10 m, and between those heights a
//! mountainside is one smooth sheet. Real slopes are cut by the water that
//! runs down them: gullies that start near the crest, run straight down the
//! slope and join as they go, with sharp ridges left between them. This is
//! that shape as a pure function of a place and the slope there ([`carve`]):
//! stripes across the slope, so their valleys run down it, from the broadest
//! to the finest. Each finer set follows the ground the coarser ones already
//! cut, so a small gully runs into the side of a large one: they branch.
//!
//! Nothing here is noise laid over the map: turn the slope and the gullies
//! turn with it, and level ground has none. The sim's heights are never
//! changed. The result is drawn three ways: as the bend of the ground's normal
//! and as its colors (`wild_ground`), and, away from everything built, as a
//! few meters of real depth in the ground mesh ([`Relief::depth`]).

use glam::Vec2;
use nd_sim::geom::smoothstep;

/// The gullies' spacings, broadest first, meters.
pub const SPACINGS: [f32; 6] = [340.0, 165.0, 80.0, 38.0, 18.0, 9.0];
/// How steep each set's sides are, rise over run, on a full slope.
const SIDES: [f32; 6] = [0.20, 0.30, 0.34, 0.32, 0.26, 0.20];
/// The slope where cutting begins, and where it is full.
const FROM: f32 = 0.09;
const FULL: f32 = 0.40;
/// The deepest the ground mesh itself is cut, meters.
pub const MAX_DEPTH: f32 = 5.0;

/// What running water made of the ground at one place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Relief {
    /// Rise over run the relief adds, by world x and z.
    pub grad: Vec2,
    /// -1 in the bed of a gully, 1 on the crest between two, 0 where the
    /// ground is not cut.
    pub crest: f32,
    /// How strongly the ground is cut, 0..1 (by its slope).
    pub cut: f32,
    /// How far the ground mesh is lowered here where nothing is built,
    /// 0..=[`MAX_DEPTH`] meters.
    pub depth: f32,
}

/// One set of stripes at `p`, `spacing` apart, their phase running along
/// `across`: (cosine, sine) of the phase, shorter than 1 where stripes meet
/// out of step. Each lattice cell carries a scrap of plain stripes around a
/// point of its own; the scraps nearby are blended, so the stripes can turn
/// with the slope without ever being stretched.
fn stripes(seed: u64, p: Vec2, spacing: f32, across: Vec2) -> Vec2 {
    let q = p / spacing;
    let cell = q.floor();
    let f = q - cell;
    let mut sum = Vec2::ZERO;
    let mut weight = 0.0;
    for j in -1..=2 {
        for i in -1..=2 {
            let c = Vec2::new(i as f32, j as f32);
            let h = nd_sim::hash::lattice(seed, cell.x as i64 + i as i64, cell.y as i64 + j as i64);
            let jitter = Vec2::new((h & 0xffff) as f32, ((h >> 16) & 0xffff) as f32) / 65535.0 - 0.5;
            let d = f - c - jitter * 0.8;
            let w = ((-2.0 * d.length_squared()).exp() - 0.0111).max(0.0);
            let phase = d.dot(across) * std::f32::consts::TAU;
            sum += Vec2::new(phase.cos(), phase.sin()) * w;
            weight += w;
        }
    }
    if weight > 0.0 { sum / weight } else { Vec2::ZERO }
}

/// The relief at `p` on ground whose own slope is `slope` (rise over run by
/// x and z), standing `lift` meters over the low ground. Sets of gullies
/// closer than `finest` meters are left out (a coarse grid cannot show them).
pub fn carve(seed: u64, p: Vec2, slope: Vec2, lift: f32, finest: f32) -> Relief {
    let steep = slope.length();
    let cut = smoothstep(FROM, FULL, steep) * (0.4 + 0.6 * smoothstep(4.0, 60.0, lift));
    if cut <= 0.0 {
        return Relief::default();
    }
    let mut ground = slope;
    let (mut grad, mut crest, mut share, mut depth) = (Vec2::ZERO, 0.0, 0.0, 0.0);
    for (k, (&spacing, &side)) in SPACINGS.iter().zip(&SIDES).enumerate() {
        if spacing < finest {
            break;
        }
        // The broadest sets only where a mountain is big enough to hold them.
        let room = smoothstep(spacing * 0.10, spacing * 0.42, lift);
        let across = Vec2::new(-ground.y, ground.x).normalize_or_zero();
        let s = stripes(seed.wrapping_add(k as u64 * 0x9E37), p, spacing, across);
        let len = s.length();
        if len < 1e-4 || room <= 0.0 {
            continue;
        }
        let (c, sn) = (s.x / len, s.y / len);
        // A sharp crest at phase 0 and a rounded bed at half a turn.
        let h = 1.0 - 2.0 * ((1.0 - c) * 0.5).max(0.0).sqrt();
        let dh = -sn.signum() * ((1.0 + c) * 0.5).max(0.0).sqrt();
        // Where the stripes meet out of step the cut fades out (a gully's head).
        let k_here = smoothstep(0.05, 0.45, len) * room * cut;
        let add = across * (dh * side * k_here);
        grad += add;
        ground += add;
        let w = side * spacing.sqrt();
        crest += h * w * k_here;
        share += w;
        let height = side * spacing / std::f32::consts::TAU;
        depth += (1.0 - h) * height * k_here;
    }
    let crest = if share > 0.0 { (crest / share * 1.7).clamp(-1.0, 1.0) } else { 0.0 };
    Relief { grad, crest, cut, depth: MAX_DEPTH * (depth * 0.32 / MAX_DEPTH).tanh() }
}

/// The slope of `height` at `p` (rise over run by x and z) over `step`
/// meters each way.
pub fn slope_of(height: &dyn Fn(Vec2) -> f32, p: Vec2, step: f32) -> Vec2 {
    Vec2::new(height(p + Vec2::X * step) - height(p - Vec2::X * step), height(p + Vec2::Y * step) - height(p - Vec2::Y * step)) / (2.0 * step)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gullies run down the slope whichever way it faces: along the way
    /// down the relief hardly changes, across it it does.
    #[test]
    fn gullies_run_down_the_slope() {
        for turn in 0..8 {
            let a = turn as f32 * std::f32::consts::FRAC_PI_4 + 0.2;
            let down = Vec2::new(a.cos(), a.sin());
            let side = Vec2::new(-down.y, down.x);
            let (mut along, mut across) = (0.0, 0.0);
            for k in 0..900 {
                let p = Vec2::new((k % 30) as f32 * 23.0, (k / 30) as f32 * 31.0);
                let at = |q: Vec2| carve(5, q, down * -0.6, 200.0, 60.0).crest;
                along += (at(p + down * 12.0) - at(p)).abs();
                across += (at(p + side * 12.0) - at(p)).abs();
            }
            assert!(across > along * 1.8, "facing {a}: across {across}, along {along}");
        }
    }

    /// Level ground is left alone, and steeper ground is cut more; nothing
    /// is ever raised, and nothing cut deeper than the cap.
    #[test]
    fn only_slopes_are_cut() {
        let mean = |s: f32| (0..400).map(|k| carve(9, Vec2::new(k as f32 * 7.3, k as f32 * 3.1), Vec2::new(s, 0.0), 150.0, 0.0)).map(|r| r.grad.length()).sum::<f32>() / 400.0;
        assert_eq!(mean(0.05), 0.0);
        assert!(mean(0.2) > 0.03 && mean(0.5) > mean(0.2) * 1.5, "{} {}", mean(0.2), mean(0.5));
        for k in 0..2000 {
            let r = carve(3, Vec2::new(k as f32 * 5.7, k as f32 * 1.9), Vec2::new(0.4, -0.5), 400.0, 0.0);
            assert!((0.0..=MAX_DEPTH).contains(&r.depth) && r.crest.abs() <= 1.0);
        }
    }

    /// Both beds and crests come out, and the same place always the same.
    #[test]
    fn crests_and_beds_and_no_surprises() {
        let all: Vec<Relief> = (0..3000).map(|k| carve(1, Vec2::new((k % 60) as f32 * 6.0, (k / 60) as f32 * 6.0), Vec2::new(0.5, 0.1), 250.0, 0.0)).collect();
        let beds = all.iter().filter(|r| r.crest < -0.25).count();
        let crests = all.iter().filter(|r| r.crest > 0.25).count();
        assert!(beds > 300 && crests > 200, "{beds} beds, {crests} crests of 3000");
        assert_eq!(all[77], carve(1, Vec2::new(17.0 * 6.0, 6.0), Vec2::new(0.5, 0.1), 250.0, 0.0));
    }
}
