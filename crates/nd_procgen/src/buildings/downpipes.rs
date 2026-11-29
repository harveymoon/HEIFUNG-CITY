//! [r21-detail] Downpipes from the gutters (PD9's Left): every gutter a
//! style draws along an eave records itself in [`Geometry::gutters`]; this
//! pass (run from `footing::dress` on the finished mesh) finds the wall
//! under each end of it and runs a pipe from the gutter's outlet, through a
//! swan neck back to the wall, down the wall (and the walls stacked under
//! it, a tower drawn floor by floor) to its foot, with a shoe kicking out at
//! the bottom and a bracket every two metres or so.
//!
//! No wall under an end (an open shed's eave, a canopy), no pipe. Pure
//! function of the mesh and the building seed: the same from every camera.
//! Mid detail, Matte (a surface the Mid layer already has: no new draw).

use super::footing::Wall;
use crate::surface::{Geometry, Gutter, Lod, Surface};
use glam::{Vec2, Vec3};

/// The pipe's radius (a 75 mm pipe).
const R: f32 = 0.04;
/// The pipe's centre off its wall: clear in front of the base course
/// (3.4 cm), corner beads and quoins (3.7 cm).
const OFF: f32 = 0.088;
/// How far in from its wall's end the pipe stands (past a bead's or a
/// quoin's arm).
const IN_FROM_END: f32 = 0.5;

fn w3(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

/// A wall under the gutter at `q` (world x/z), facing `out`, its top near
/// the gutter's height `ye`: the closest behind the gutter line.
fn wall_under<'a>(walls: &'a [Wall], q: Vec2, out: Vec2, ye: f32) -> Option<(&'a Wall, f32)> {
    let mut best: Option<(&Wall, f32)> = None;
    for w in walls {
        if w.out.dot(out) < 0.95 || w.top < ye - 1.6 || w.top > ye + 0.4 {
            continue;
        }
        let t = (w.b - w.a).normalize_or_zero();
        let r = q - w.a;
        let d = r.dot(w.out);
        let u = r.dot(t);
        if !(0.05..=1.6).contains(&d) || u < -0.3 || u > w.a.distance(w.b) + 0.3 {
            continue;
        }
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((w, d));
        }
    }
    best
}

/// Follow the wall plane of `w` down from its foot through the walls
/// stacked under it that cover `u` along it: where the pipe ends.
fn foot_of(walls: &[Wall], w: &Wall, at: Vec2) -> f32 {
    let mut foot = w.y;
    for _ in 0..64 {
        let next = walls.iter().find(|v| {
            if v.out.dot(w.out) < 0.99 || (v.top - foot).abs() > 0.06 || v.y >= foot - 0.5 {
                return false;
            }
            let r = at - v.a;
            let t = (v.b - v.a).normalize_or_zero();
            let u = r.dot(t);
            r.dot(v.out).abs() < 0.03 && u > 0.1 && u < v.a.distance(v.b) - 0.1
        });
        match next {
            Some(v) => foot = v.y,
            None => break,
        }
    }
    foot
}

/// Where along a gutter of length `len` the pipes go: an end on a short
/// run (which one by hash), both ends on a longer one, and one every
/// ~12 m between on a long terrace row.
fn spots(len: f32, h: u64) -> Vec<f32> {
    if len < 1.5 {
        return Vec::new();
    }
    if len < 7.0 {
        return vec![if h & 1 == 0 { 0.0 } else { len }];
    }
    let n = (len / 12.0).floor() as i32;
    let mut v = vec![0.0, len];
    for k in 1..n {
        v.push(len * k as f32 / n as f32);
    }
    v
}

/// One downpipe: where it meets its wall (world x/z), the wall's outward
/// direction and tangent, its foot, the gutter's underside height and how
/// far the gutter's outer edge stands off the wall.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pipe {
    pub at: Vec2,
    pub out: Vec2,
    pub tan: Vec2,
    pub foot: f32,
    pub top: f32,
    pub reach: f32,
}

/// Where the pipes go for `gutters` on a building with `walls`.
pub(super) fn plan(gutters: &[Gutter], walls: &[Wall], seed: u64) -> Vec<Pipe> {
    let mut pipes: Vec<Pipe> = Vec::new();
    for (i, gt) in gutters.iter().enumerate() {
        let (a, b) = (Vec2::new(gt.a.x, gt.a.z), Vec2::new(gt.b.x, gt.b.z));
        let len = a.distance(b);
        let ye = gt.a.y.min(gt.b.y);
        if len < 1.5 || gt.out == Vec2::ZERO || (gt.a.y - gt.b.y).abs() > 0.05 {
            continue;
        }
        let tan = (b - a) / len;
        let h = crate::hash::hash2(seed, i as u64 + 0x9e37);
        for s in spots(len, h) {
            let q = a + tan * s.clamp(0.3, len - 0.3);
            let Some((w, d)) = wall_under(walls, q, gt.out, ye) else { continue };
            let wt = (w.b - w.a).normalize_or_zero();
            let wl = w.a.distance(w.b);
            if wl < 2.0 * IN_FROM_END {
                continue;
            }
            // Along the wall, kept in from its ends and under the gutter.
            let u = (q - w.a).dot(wt).clamp(IN_FROM_END, wl - IN_FROM_END);
            let at = w.a + wt * u;
            let along_g = (at - a).dot(tan);
            if along_g < 0.1 || along_g > len - 0.1 {
                continue;
            }
            // Two pipes from one gutter end on the same spot (two runs
            // meeting at a corner): keep one.
            if pipes.iter().any(|p| p.at.distance(at) < 0.4) {
                continue;
            }
            let foot = foot_of(walls, w, at);
            if ye - foot < 2.0 {
                continue;
            }
            pipes.push(Pipe { at, out: w.out, tan: wt, foot, top: ye, reach: d });
        }
    }
    pipes
}

/// Run the downpipes for every recorded gutter (and empty the list).
pub(super) fn dress(g: &mut Geometry, walls: &[Wall], seed: u64) {
    let gutters: Vec<Gutter> = std::mem::take(&mut g.gutters);
    let pipes = plan(&gutters, walls, seed);
    if pipes.is_empty() {
        return;
    }
    let col = [0.2, 0.2, 0.21, 1.0];
    g.lod(Lod::Mid, |g| {
        let m = g.part(Surface::Matte);
        for &Pipe { at, out, tan: wt, foot, top: ye, reach: d } in &pipes {
            let c = at + out * OFF;
            // The outlet under the gutter's middle (6.5 cm in from its
            // outer edge), then the swan neck back to the wall.
            let og = at + out * (d - 0.065).max(OFF);
            let y_neck = ye - 0.12 - ((d - 0.065 - OFF).max(0.0)).min(0.6);
            let y_top = ye - 0.12;
            m.tube_capped(w3(og, ye + 0.01), w3(og, y_top), R * 0.9, 6, false, false, col);
            m.tube_capped(w3(og, y_top), w3(c, y_neck), R, 6, false, false, col);
            // Down the wall to the shoe.
            let y_shoe = foot + 0.22;
            m.tube_capped(w3(c, y_neck), w3(c, y_shoe), R, 6, false, false, col);
            m.tube_capped(w3(c, y_shoe), w3(c + out * 0.12, foot + 0.06), R, 6, false, true, col);
            // Brackets: a band round the pipe every ~2 m, on the wall.
            let n = ((y_neck - y_shoe) / 2.0).floor() as i32;
            for k in 1..=n {
                let y = y_shoe + (y_neck - y_shoe) * k as f32 / (n + 1) as f32;
                m.boxed(w3(at + out * (OFF * 0.5 + 0.01), y), Vec3::new(0.1, 0.03, OFF + 0.04), wt.y.atan2(wt.x), col);
            }
        }
    });
}
