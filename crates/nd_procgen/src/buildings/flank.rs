//! [r20-arch] Big blank walls (PD3 in `todo.md`): the party and flank walls
//! a building turns to its neighbours, which stand over lower roofs as one
//! flat colour. Found from the finished mesh (a tall wall with nothing in
//! front of it: no window, sign or pipe), and dressed (in the base mesh,
//! in the wall's own surface: no extra draw) with
//! what such a wall collects: render joints at the floor lines and panel
//! joints, patched repairs a shade off, rain staining down from the top,
//! the scar of a demolished neighbour's gable, or a faded painted sign.
//!
//! All decals in the wall's own surface (the texture runs on through
//! them), a centimetre proud (behind grime, graffiti and frames), placed
//! from a hash of the wall: no RNG draws, the same from every camera.

use super::footing::{Wall, rgba};
use crate::color::{mix, mul};
use crate::hash::rank01;
use crate::surface::{Geometry, Lod, Surface};
use Surface::*;
use glam::{Vec2, Vec3};
use std::cell::RefCell;

/// A wall must be this tall and this long to count.
const MIN_H: f32 = 7.0;
const MIN_LEN: f32 = 5.0;
/// Depths of the dressing off the wall (kept off each other and off the
/// round centimetres other decals use).
const PATCH: f32 = 0.0062;
const SCAR: f32 = 0.0052;
const SCAR_LINE: f32 = 0.0071;
const STAIN: f32 = 0.0083;
const JOINT: f32 = 0.0104;
const SIGN: f32 = 0.0117;
const SIGN_TEXT: f32 = 0.0131;

/// A tall wall with its full height: stacked quads of one face (a tower
/// drawn floor by floor) merged into one.
#[derive(Clone, Copy, Debug)]
pub(super) struct Flank {
    pub w: Wall,
    pub y1: f32,
}

/// Merge stacked walls of one face into runs.
pub(super) fn runs(walls: &[Wall]) -> Vec<Flank> {
    let mut sorted: Vec<Wall> = walls.to_vec();
    sorted.sort_by(|a, b| (a.a.x, a.a.y, a.b.x, a.b.y, a.y).partial_cmp(&(b.a.x, b.a.y, b.b.x, b.b.y, b.y)).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<Flank> = Vec::new();
    for w in sorted {
        if let Some(last) = out.last_mut() {
            if last.w.a.distance(w.a) < 0.03 && last.w.b.distance(w.b) < 0.03 && w.y <= last.y1 + 0.05 && last.w.surface == w.surface {
                last.y1 = last.y1.max(w.top);
                continue;
            }
        }
        out.push(Flank { w, y1: w.top });
    }
    out
}

/// How much of a wall's face (square metres) things in front of it cover:
/// windows, signs, pipes, balconies (anything parallel up to 1.5 m out),
/// and how much another wall facing it hides (back to back within a metre:
/// cells of one block, a neighbour built against it).
fn covered(g: &Geometry, f: &Flank) -> (f32, f32) {
    let w = &f.w;
    let t = (w.b - w.a).normalize_or_zero();
    let len = w.a.distance(w.b);
    let (mut area, mut hidden) = (0.0, 0.0);
    for layer in [None, Some(Lod::Mid), Some(Lod::Near)] {
        let meshes: Vec<&crate::mesh::MeshData> = match layer {
            None => Surface::ALL.iter().map(|s| g.get(*s)).collect(),
            Some(l) => g.detail_iter(l).map(|(_, m)| m).collect(),
        };
        for m in meshes {
            for tri in m.indices.chunks_exact(3) {
                let p = [tri[0], tri[1], tri[2]].map(|i| Vec3::from_array(m.positions[i as usize]));
                let n = (p[1] - p[0]).cross(p[2] - p[0]);
                let a2 = n.length();
                if a2 < 1e-5 {
                    continue;
                }
                let n = n / a2;
                let facing = Vec2::new(n.x, n.z).dot(w.out);
                if n.y.abs() > 0.3 || facing.abs() < 0.7 {
                    continue;
                }
                let reach = if facing > 0.0 { 1.5 } else { 1.0 };
                let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
                let mut front = true;
                for q in p {
                    let r = Vec2::new(q.x, q.z) - w.a;
                    let d = r.dot(w.out);
                    if !(0.003..=reach).contains(&d) {
                        front = false;
                        break;
                    }
                    let uv = Vec2::new(r.dot(t), q.y);
                    lo = lo.min(uv);
                    hi = hi.max(uv);
                }
                if !front || hi.x < 0.0 || lo.x > len || hi.y < w.y || lo.y > f.y1 {
                    continue;
                }
                if facing > 0.0 {
                    area += a2 * 0.5;
                } else {
                    hidden += a2 * 0.5;
                }
            }
        }
    }
    (area, hidden)
}

/// At most this many walls of a building are dressed (the biggest).
const MAX_WALLS: usize = 4;

/// The walls of a finished building that are big and blank.
pub(super) fn blank(g: &Geometry, walls: &[Wall]) -> Vec<Flank> {
    let face = |f: &Flank| (f.y1 - f.w.y) * f.w.a.distance(f.w.b);
    let mut out: Vec<Flank> = runs(walls)
        .into_iter()
        .filter(|f| matches!(f.w.surface, Plaster | WornPlaster | Concrete | WornConcrete | Panel | WornPanel | Brick | WornBrick | Stone))
        .filter(|f| f.y1 - f.w.y >= MIN_H && f.w.a.distance(f.w.b) >= MIN_LEN)
        .filter(|f| {
            let (front, hidden) = covered(g, f);
            front < 0.02 * face(f) && hidden < 0.3 * face(f)
        })
        .collect();
    out.sort_by(|a, b| face(b).total_cmp(&face(a)));
    out.truncate(MAX_WALLS);
    out
}

/// Dress every big blank wall.
pub(super) fn dress(g: &mut Geometry, flanks: &[Flank], seed: u64) {
    if flanks.is_empty() {
        return;
    }
    // In the base mesh, in the wall's own surface: no mesh (draw call) of
    // its own, and it reads from afar as a wall's weathering does.
    for (i, f) in flanks.iter().enumerate() {
        wall(g, f, seed, i);
    }
}

/// [r41-districts] Depths of the wall finish's grain (off the dressing's
/// own and the round centimetres): a stone's or a panel's own tone, the
/// rising damp, a cladding rib's highlight, a crack in render, a tie plate.
///
/// The finish goes on walls the styles have drawn on, at round millimetres
/// (0.008, 0.01, 0.012 ...), so its layers sit under all of those, 0.6 mm
/// apart (the coplanar tests' tolerance is 0.5 mm): crack, patch, grain,
/// damp, stain, joint, then rib and tie plate (never on the same wall).
const CRACK: f32 = 0.0006;
const F_PATCH: f32 = 0.0012;
const GRAIN: f32 = 0.0018;
const DAMP: f32 = 0.0024;
const F_STAIN: f32 = 0.0030;
const F_JOINT: f32 = 0.0036;
const RIB: f32 = 0.0042;
const TIE: f32 = 0.0042;

/// [r41-districts] The finish of every wall of a building (not only the
/// blank ones), so a wall reads as its material from a few blocks off and
/// not as one flat colour: patched repairs, render and panel joints at the
/// floor lines and rain stains as [`dress`] gives a blank wall, then each
/// material's own grain: ashlar stones a shade apart, cladding ribs, cracks
/// and spalled render, tie plates on brick, rising damp at the foot. All
/// `Lod::Mid` (cracks and tie plates `Near`), in the wall's own surface so
/// its texture runs on through them, a hash of the wall deciding (the same
/// from every camera). Drawn for the styles that ask for it
/// ([`super::Style::finished_walls`]); walls [`blank`] already dressed keep
/// theirs and get only the grain.
pub(super) fn finish(g: &mut Geometry, walls: &[Wall], dressed: &[Flank], seed: u64, wear: f32, fh: f32) {
    let fh = if fh > 2.4 { fh } else { 3.0 };
    // Rectangles only: a gable's triangle would have its patches and
    // stains stand out over the roof's slope.
    let rects: Vec<Wall> = walls.iter().copied().filter(|w| w.rect).collect();
    let runs: Vec<Flank> = runs(&rects).into_iter().filter(|f| f.w.a.distance(f.w.b) >= 1.2).collect();
    // Everything already standing a few millimetres off a wall (the
    // styles' own bands, infill, signs), and what the finish draws as it
    // goes: a piece of the finish never goes where one of those lies in its
    // plane (they would z-fight).
    let near = near_faces(g, &runs);
    let drawn: RefCell<Vec<Occ>> = RefCell::new(Vec::new());
    for (i, f) in runs.iter().enumerate() {
        // A wall drawn twice, or a box's face in the plane of another's:
        // the first run takes it (two finishes there would z-fight).
        let twin = runs[..i].iter().any(|e| {
            let ta = e.w.tangent();
            e.w.out.dot(f.w.out) > 0.999 && (f.w.a - e.w.a).dot(e.w.out).abs() < 0.002 && f.w.y < e.y1 && e.w.y < f.y1 && {
                let (e0, e1) = (0.0f32, e.w.a.distance(e.w.b));
                let (f0, f1) = ((f.w.a - e.w.a).dot(ta), (f.w.b - e.w.a).dot(ta));
                f0.min(f1) < e1 && f0.max(f1) > e0
            }
        });
        if twin {
            continue;
        }
        let done = dressed.iter().any(|d| d.w.a.distance(f.w.a) < 0.03 && d.w.b.distance(f.w.b) < 0.03 && (d.w.y - f.w.y).abs() < 0.05);
        // Only what lies in this wall's planes can clash with its pieces:
        // the other runs' pieces facing its way within 2 cm of it.
        let in_plane = |o: &&Occ| o.run != i && o.out.dot(f.w.out) > 0.999 && (o.pt - f.w.a).dot(f.w.out).abs() < 0.02;
        let occ: RefCell<Vec<Occ>> = RefCell::new(near[i].iter().chain(drawn.borrow().iter().filter(in_plane)).copied().collect());
        let p = Paint { d: [F_PATCH, F_JOINT, F_STAIN], occ: Some((&occ, i)), ..Paint::new(f, seed ^ 0x41D1_5747, i + 101) };
        let s = f.w.surface;
        g.lod(Lod::Mid, |g| {
            if !done && !matches!(s, Metal | WornMetal | Rust | Wood | Siding) {
                patches_toned(g, &p, 0.16 + 0.24 * wear, 0.82, 1.13);
                if !p.masonry() {
                    joints(g, &p, fh);
                }
                stains(g, &p);
            }
            match s {
                Stone => ashlar(g, &p),
                Concrete | WornConcrete | Panel | WornPanel => panels(g, &p, fh, wear),
                Metal | WornMetal | Rust => ribs(g, &p, wear),
                Wood => boards(g, &p),
                _ => {}
            }
            if matches!(s, Plaster | WornPlaster | Stucco) && wear > 0.25 {
                spalls(g, &p, wear);
            }
            if f.w.y.abs() < 0.05 && !matches!(s, Metal | WornMetal | Rust | Wood | Siding) {
                damp(g, &p, wear);
            }
        });
        g.lod(Lod::Near, |g| {
            if matches!(s, Plaster | WornPlaster | Stucco | Concrete | WornConcrete) {
                cracks(g, &p, wear);
            }
            if matches!(s, Brick | WornBrick) && p.h() > 5.0 {
                ties(g, &p, fh);
            }
        });
        drawn.borrow_mut().extend(occ.borrow().iter().filter(|o| o.run == i));
    }
}

/// A piece in a wall's plane: `out` and the plane's offset along it, its
/// extent along the plane (`s`, world, across `out`) and up, and the run
/// that drew it (`usize::MAX`: the style's own).
#[derive(Clone, Copy)]
struct Occ {
    out: Vec2,
    /// A point of its plane near the piece (world, on the ground plane).
    pt: Vec2,
    s: (f32, f32),
    y: (f32, f32),
    run: usize,
}

/// The coordinate along a plane facing `out`.
fn along(out: Vec2, p: Vec2) -> f32 {
    p.dot(Vec2::new(-out.y, out.x))
}

/// For each run, the faces already drawn (any surface, any band) that
/// face its way from 0.1 to 6.5 mm in front of it over its extent.
fn near_faces(g: &Geometry, runs: &[Flank]) -> Vec<Vec<Occ>> {
    let mut out: Vec<Vec<Occ>> = vec![Vec::new(); runs.len()];
    if runs.is_empty() {
        return out;
    }
    // The runs by bearing in 2-degree bins: a face is only tested against
    // the runs within two bins of its own (cos 0.999 is 2.6 degrees), so
    // the cost grows with the triangles, not triangles times walls.
    const BINS: i32 = 180;
    let bin = |o: Vec2| ((o.y.atan2(o.x).to_degrees() / 2.0).floor() as i32).rem_euclid(BINS);
    let mut by_bin: Vec<Vec<usize>> = vec![Vec::new(); BINS as usize];
    for (k, f) in runs.iter().enumerate() {
        by_bin[bin(f.w.out) as usize].push(k);
    }
    let meshes: Vec<&crate::mesh::MeshData> = Surface::ALL.iter().map(|s| g.get(*s)).chain([Lod::Mid, Lod::Near, Lod::Close].into_iter().flat_map(|l| g.detail_iter(l).map(|(_, m)| m))).collect();
    for m in meshes {
        for tri in m.indices.chunks_exact(3) {
            let p = [tri[0], tri[1], tri[2]].map(|i| Vec3::from_array(m.positions[i as usize]));
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            let l = n.length();
            if l < 1e-6 || (n.y / l).abs() > 0.02 {
                continue;
            }
            let o = Vec2::new(n.x, n.z).normalize_or_zero();
            let b = bin(o);
            for k in (-2..=2).flat_map(|d| by_bin[(b + d).rem_euclid(BINS) as usize].iter().copied()) {
                let f = &runs[k];
                let cos = o.dot(f.w.out);
                if cos < 0.999 {
                    continue;
                }
                // Its plane's distance in front of the wall's middle (along
                // the wall's normal: a long face a hair off parallel is
                // measured where the two meet, not at its far corner).
                let mid = (f.w.a + f.w.b) * 0.5;
                let d = (Vec2::new(p[0].x, p[0].z) - mid).dot(o) / cos;
                if !(0.0001..0.0065).contains(&d) {
                    continue;
                }
                let ss = p.map(|q| along(f.w.out, Vec2::new(q.x, q.z)));
                let (s0, s1) = (ss[0].min(ss[1]).min(ss[2]), ss[0].max(ss[1]).max(ss[2]));
                let (y0, y1) = (p[0].y.min(p[1].y).min(p[2].y), p[0].y.max(p[1].y).max(p[2].y));
                let (wa, wb) = (along(f.w.out, f.w.a), along(f.w.out, f.w.b));
                if s1 <= wa.min(wb) || s0 >= wa.max(wb) || y1 <= f.w.y || y0 >= f.y1 {
                    continue;
                }
                out[k].push(Occ { out: o, pt: mid + f.w.out * d, s: (s0, s1), y: (y0, y1), run: usize::MAX });
            }
        }
    }
    out
}

/// Ashlar: about one stone in four a shade lighter or darker than its
/// neighbours, course by course (0.42 m), stones 0.7-1.3 m long.
fn ashlar(g: &mut Geometry, p: &Paint) {
    let course = 0.42;
    let rows = ((p.h() - 0.1) / course).floor() as i32;
    let mut k = 400u32;
    let mut drawn = 0;
    for row in 0..rows {
        let ya = p.y0 + 0.05 + row as f32 * course;
        let mut u = 0.05 + 0.5 * p.r(k);
        while u < p.len - 0.3 && drawn < 90 {
            k += 2;
            let sl = 0.7 + 0.6 * p.r(k);
            if p.r(k + 1) < 0.27 {
                let tone = 0.86 + 0.26 * p.r(k + 1) / 0.27;
                p.rect(g, p.w.surface, u + 0.012, u + sl - 0.012, ya + 0.012, ya + course - 0.012, GRAIN, mul(p.w.col, tone));
                drawn += 1;
            }
            u += sl;
        }
    }
}

/// Precast panels: one panel in three a shade off (each was cast on its
/// own day), and on a worn block rust bleeding from a few joints.
fn panels(g: &mut Geometry, p: &Paint, fh: f32, wear: f32) {
    let span = 4.0 + 2.0 * p.r(90);
    let n = (p.len / span).round().max(1.0) as i32;
    let pw = p.len / n as f32;
    let rows = (p.h() / fh).ceil().max(1.0) as i32;
    let mut k = 500u32;
    for row in 0..rows.min(40) {
        for j in 0..n {
            k += 3;
            let (u0, ya) = (j as f32 * pw, p.y0 + row as f32 * fh);
            if p.r(k) < 0.33 {
                let tone = 0.9 + 0.18 * p.r(k + 1);
                p.rect(g, p.w.surface, u0 + 0.03, u0 + pw - 0.03, ya + 0.03, ya + fh - 0.03, GRAIN, mul(p.w.col, tone));
            }
            if j > 0 && p.r(k + 2) < 0.12 * wear {
                let drop = fh * (0.4 + 0.6 * p.r(k + 1));
                p.rect(g, p.w.surface, u0 - 0.06, u0 + 0.06, ya + fh - drop, ya + fh - 0.05, RIB, mix(p.w.col, [0.42, 0.24, 0.13], 0.45));
            }
        }
    }
}

/// Profiled cladding: a highlight and a shadow line for every rib (0.5 m
/// apart), and rust from the foot on a worn shed.
fn ribs(g: &mut Geometry, p: &Paint, wear: f32) {
    let pitch = 0.6;
    let n = ((p.len - 0.2) / pitch).floor() as i32;
    let (hi, lo) = (mul(p.w.col, 1.25), mul(p.w.col, 0.58));
    for j in 0..n.min(160) {
        let u = 0.15 + j as f32 * pitch;
        p.rect(g, p.w.surface, u, u + 0.05, p.y0 + 0.05, p.y1 - 0.05, RIB, hi);
        p.rect(g, p.w.surface, u + 0.05, u + 0.12, p.y0 + 0.05, p.y1 - 0.05, RIB, lo);
    }
    if wear > 0.3 {
        let mut k = 600u32;
        let mut u = 0.2;
        while u < p.len - 0.5 {
            k += 2;
            let w = 0.8 + 2.0 * p.r(k);
            if p.r(k + 1) < wear * 0.6 {
                let top = p.y0 + 0.3 + 1.2 * p.r(k + 1);
                p.rect(g, Rust, u, u + w, p.y0 + 0.06, top, GRAIN, mul([0.36, 0.2, 0.12], 0.8 + 0.4 * p.r(k)));
            }
            u += w + 0.6;
        }
    }
}

/// Board cladding: the shadow line of each board's edge every 0.4 m, and
/// one board in six a shade off (replaced, or weathered on its own).
fn boards(g: &mut Geometry, p: &Paint) {
    let pitch = 0.4;
    let n = ((p.len - 0.1) / pitch).floor() as i32;
    let lo = mul(p.w.col, 0.62);
    for j in 1..n.min(200) {
        let u = j as f32 * pitch;
        p.rect(g, p.w.surface, u - 0.018, u + 0.018, p.y0 + 0.05, p.y1 - 0.05, RIB, lo);
        if p.r(1100 + j as u32) < 0.17 {
            p.rect(g, p.w.surface, u + 0.02, u + pitch - 0.02, p.y0 + 0.05, p.y1 - 0.05, GRAIN, mul(p.w.col, 0.85 + 0.3 * p.r(1300 + j as u32)));
        }
    }
}

/// Render come away: a few patches showing the brick under it.
fn spalls(g: &mut Geometry, p: &Paint, wear: f32) {
    let n = ((p.len * p.h() / 30.0) * wear).ceil().min(6.0) as u32;
    // Each in its own slot along the wall: two never overlap.
    let slot = p.len / n.max(1) as f32;
    for j in 0..n {
        let k = 700 + j * 4;
        let (w, h) = ((0.4 + 1.1 * p.r(k)).min(slot - 0.1), 0.3 + 0.7 * p.r(k + 1));
        let u = j as f32 * slot + (slot - w).max(0.0) * p.r(k + 2);
        let y = p.y0 + 0.6 + (p.h() - h - 0.8).max(0.0) * p.r(k + 3);
        p.rect(g, Brick, u, u + w, y, y + h, GRAIN, [0.40 + 0.06 * p.r(k), 0.22, 0.16]);
    }
}

/// Rising damp: a ragged darker band up the foot of a wall on the ground,
/// over the base course, in pieces of their own heights.
fn damp(g: &mut Geometry, p: &Paint, wear: f32) {
    let mut u = 0.05;
    let mut k = 800u32;
    let col = mul(p.w.col, 0.8 - 0.08 * wear);
    while u < p.len - 0.1 {
        k += 2;
        let w = 0.9 + 1.6 * p.r(k);
        let top = p.y0 + 0.62 + (0.25 + 0.7 * wear) * p.r(k + 1);
        p.rect(g, p.w.surface, u, (u + w).min(p.len - 0.05), p.y0 + 0.5, top, DAMP, col);
        u += w;
    }
}

/// Cracks in render and concrete: a few runs of three slanting pieces.
fn cracks(g: &mut Geometry, p: &Paint, wear: f32) {
    let n = ((p.len * p.h() / 40.0) * (0.3 + wear)).ceil().min(5.0) as u32;
    let col = mul(p.w.col, 0.45);
    for j in 0..n {
        let k = 900 + j * 7;
        let mut u = 0.4 + (p.len - 0.8) * p.r(k);
        let mut y = p.y0 + 0.8 + (p.h() - 1.6).max(0.0) * p.r(k + 1);
        for s in 0..3 {
            let l = 0.35 + 0.6 * p.r(k + 2 + s);
            let lean = (p.r(k + 5 + s) - 0.5) * 0.9;
            let (u1, y1) = (u + lean * l, y - l);
            if u1 < 0.1 || u1 > p.len - 0.1 || y1 < p.y0 + 0.3 {
                break;
            }
            if !p.claim(u.min(u1) - 0.015, u.max(u1) + 0.015, y1, y, CRACK) {
                break;
            }
            let (a, b) = (p.at(u, y, CRACK), p.at(u1, y1, CRACK));
            let side = p.t3() * 0.012;
            g.part(p.w.surface).quad_facing([a - side, a + side, b + side, b - side], p.out3, rgba(col));
            (u, y) = (u1, y1);
        }
    }
}

/// Iron tie plates (pattress plates) at the floor lines of a tall brick
/// wall: two to four, where its floors were tied back in.
fn ties(g: &mut Geometry, p: &Paint, fh: f32) {
    if p.r(1000) > 0.55 {
        return;
    }
    let floor = (1 + (p.r(1001) * (p.h() / fh - 1.0).max(1.0)) as i32).max(1) as f32;
    let y = p.y0 + floor * fh - 0.25;
    let n = 2 + (p.r(1002) * 3.0) as i32;
    for j in 0..n {
        let u = p.len * (j as f32 + 0.5) / n as f32;
        p.rect(g, Matte, u - 0.13, u + 0.13, y - 0.13, y + 0.13, TIE, [0.12, 0.1, 0.09]);
    }
}

/// One wall's place and its hash, which every piece of its dressing draws
/// from (no RNG: the same from every camera).
struct Paint<'a> {
    w: &'a Wall,
    len: f32,
    t: Vec2,
    y0: f32,
    y1: f32,
    out3: Vec3,
    key: [f32; 3],
    /// The depths of its patches, joints and stains.
    d: [f32; 3],
    /// The finish's record of what lies in the wall's planes, and its run.
    occ: Option<(&'a RefCell<Vec<Occ>>, usize)>,
}

impl<'a> Paint<'a> {
    fn new(f: &'a Flank, seed: u64, i: usize) -> Self {
        let w = &f.w;
        let len = w.a.distance(w.b);
        // A hash of the wall (its place, the building's seed, the k-th draw).
        let key = [w.a.x + w.b.y * 0.37, w.a.y + w.b.x * 0.61, (seed % 9973) as f32 + i as f32 * 13.0];
        Paint { w, len, t: (w.b - w.a) / len, y0: w.y, y1: f.y1, out3: Vec3::new(w.out.x, 0.0, w.out.y), key, d: [PATCH, JOINT, STAIN], occ: None }
    }
    fn r(&self, k: u32) -> f32 {
        rank01([self.key[0] + k as f32 * 1.618, self.key[1] - k as f32 * 2.414, self.key[2] + k as f32 * 0.577])
    }
    fn h(&self) -> f32 {
        self.y1 - self.y0
    }
    fn at(&self, u: f32, y: f32, d: f32) -> Vec3 {
        let p = self.w.a + self.t * u + self.w.out * d;
        Vec3::new(p.x, y, p.y)
    }
    #[allow(clippy::too_many_arguments)]
    fn rect(&self, g: &mut Geometry, s: Surface, u0: f32, u1: f32, ya: f32, yb: f32, d: f32, col: [f32; 3]) {
        let len = self.len;
        let (u0, u1) = (u0.clamp(0.05, len - 0.05), u1.clamp(0.05, len - 0.05));
        let (ya, yb) = (ya.max(self.y0 + 0.05), yb.min(self.y1 - 0.05));
        if u1 - u0 < 0.02 || yb - ya < 0.02 || !self.claim(u0, u1, ya, yb, d) {
            return;
        }
        g.part(s).quad_facing([self.at(u0, ya, d), self.at(u1, ya, d), self.at(u1, yb, d), self.at(u0, yb, d)], self.out3, rgba(col));
    }
    /// Whether the piece from `u0` to `u1` and `ya` to `yb` at depth `d`
    /// is clear of everything recorded in its plane (then recorded too).
    /// Always clear outside the finish.
    fn claim(&self, u0: f32, u1: f32, ya: f32, yb: f32, d: f32) -> bool {
        let Some((occ, run)) = self.occ else { return true };
        let out = self.w.out;
        let (pa, pb) = (self.w.a + self.t * u0 + out * d, self.w.a + self.t * u1 + out * d);
        let (sa, sb) = (along(out, pa), along(out, pb));
        let me = Occ { out, pt: (pa + pb) * 0.5, s: (sa.min(sb), sa.max(sb)), y: (ya.min(yb), ya.max(yb)), run };
        let hit = occ
            .borrow()
            .iter()
            .any(|o| o.out.dot(out) > 0.999 && (o.pt - me.pt).dot(out).abs() < 0.0006 && o.s.0 < me.s.1 && me.s.0 < o.s.1 && o.y.0 < me.y.1 && me.y.0 < o.y.1 && (o.run != run || o.run == usize::MAX));
        if !hit {
            occ.borrow_mut().push(me);
        }
        !hit
    }
    fn t3(&self) -> Vec3 {
        Vec3::new(self.t.x, 0.0, self.t.y)
    }
    fn masonry(&self) -> bool {
        matches!(self.w.surface, Brick | WornBrick | Stone)
    }
}

/// One wall's dressing.
fn wall(g: &mut Geometry, f: &Flank, seed: u64, i: usize) {
    let p = Paint::new(f, seed, i);
    patches(g, &p, 0.22);
    if !p.masonry() {
        joints(g, &p, 3.0);
    }
    stains(g, &p);
    scar_or_sign(g, &p, seed, i);
}

/// Patched repairs: a few rectangles a shade off, one per cell of a coarse
/// grid so no two overlap; `chance` of a cell.
fn patches(g: &mut Geometry, p: &Paint, chance: f32) {
    patches_toned(g, p, chance, 0.9, 1.08);
}

/// [`patches`] with their own tones: `dark` and `light` of the wall.
fn patches_toned(g: &mut Geometry, p: &Paint, chance: f32, dark: f32, light: f32) {
    let (len, h, col, s) = (p.len, p.h(), p.w.col, p.w.surface);
    let (cu, cv) = ((len / 4.5).floor().max(1.0) as i32, (h / 4.0).floor().max(1.0) as i32);
    let mut k = 1u32;
    for gu in 0..cu {
        for gv in 0..cv {
            k += 3;
            if p.r(k) > chance {
                continue;
            }
            let (cw, ch) = (len / cu as f32, h / cv as f32);
            let (pw, ph) = (cw * (0.3 + 0.5 * p.r(k + 1)), ch * (0.25 + 0.45 * p.r(k + 2)));
            let u = gu as f32 * cw + (cw - pw) * p.r(k + 1);
            let y = p.y0 + gv as f32 * ch + (ch - ph) * p.r(k + 2);
            let tone = if p.r(k) < chance * 0.5 { light } else { dark };
            p.rect(g, s, u, u + pw, y, y + ph, p.d[0], mul(col, tone));
        }
    }
}

/// Render joints: a dark line at every floor (`fh`) and a panel joint every
/// 4-6 m (render and concrete only; brick and stone show theirs).
fn joints(g: &mut Geometry, p: &Paint, fh: f32) {
    let (len, s) = (p.len, p.w.surface);
    let jc = mul(p.w.col, 0.74);
    let mut y = p.y0 + fh;
    while y < p.y1 - 0.6 {
        p.rect(g, s, 0.08, len - 0.08, y - 0.016, y + 0.016, p.d[1], jc);
        y += fh;
    }
    let span = 4.0 + 2.0 * p.r(90);
    let n = (len / span).round().max(1.0) as i32;
    for j in 1..n {
        let u = len * j as f32 / n as f32;
        p.rect(g, s, u - 0.013, u + 0.013, p.y0 + 0.1, p.y1 - 0.1, p.d[1], jc);
    }
}

/// Rain staining down from the top edge: streaks dark at the top fading
/// into the wall, in their own slots along the wall.
fn stains(g: &mut Geometry, p: &Paint) {
    let (len, h, col, s) = (p.len, p.h(), p.w.col, p.w.surface);
    let slots = (len / 1.6).floor().max(1.0) as i32;
    for j in 0..slots {
        let k = 200 + j as u32 * 5;
        if p.r(k) > 0.45 {
            continue;
        }
        let sw = 1.6 * (0.25 + 0.6 * p.r(k + 1));
        let u = j as f32 * 1.6 + (1.6 - sw) * p.r(k + 2);
        let drop = (h * (0.15 + 0.5 * p.r(k + 3))).min(14.0);
        let top = p.y1 - 0.15;
        let dark = mul(col, 0.66 + 0.12 * p.r(k + 4));
        let d = p.d[2];
        if !p.claim(u, u + sw, top - drop, top, d) {
            continue;
        }
        let m = g.part(s);
        let first = m.positions.len();
        m.quad_facing([p.at(u, top - drop, d), p.at(u + sw, top - drop, d), p.at(u + sw, top, d), p.at(u, top, d)], p.out3, rgba(col));
        // Dark at the top, the wall's colour where it fades out.
        for v in first..m.positions.len() {
            let f = ((m.positions[v][1] - (top - drop)) / drop).clamp(0.0, 1.0);
            m.colors[v] = rgba(mix(col, dark, f));
        }
    }
}

/// The scar of a demolished neighbour's gable (the old house's walls and
/// roof left cleaner render and a line of flashing), or a faded painted
/// sign high up.
fn scar_or_sign(g: &mut Geometry, p: &Paint, seed: u64, i: usize) {
    let (len, h, col, s, y0, y1) = (p.len, p.h(), p.w.col, p.w.surface, p.y0, p.y1);
    let (out3, at) = (p.out3, |u: f32, y: f32, d: f32| p.at(u, y, d));
    let r = |k: u32| p.r(k);
    let w = p.w;
    if h >= 9.0 && len >= 7.0 && r(300) < 0.45 {
        let span = (len * (0.5 + 0.3 * r(301))).min(11.0);
        let u0 = (len - span) * r(302);
        let eave = y0 + (5.0 + 2.5 * r(303)).min(h - 3.5);
        let ridge = (eave + span * (0.25 + 0.15 * r(304))).min(y1 - 0.4);
        let mid = u0 + span * 0.5;
        let clean = mul(col, 1.06);
        let m = g.part(s);
        m.quad_facing([at(u0, y0 + 0.06, SCAR), at(u0 + span, y0 + 0.06, SCAR), at(u0 + span, eave, SCAR), at(u0, eave, SCAR)], out3, rgba(clean));
        m.tri_facing(at(u0, eave, SCAR), at(u0 + span, eave, SCAR), at(mid, ridge, SCAR), out3, rgba(clean));
        // The flashing line up both slopes.
        let line = mul(col, 0.62);
        for (ua, ya, ub, yb) in [(u0, eave, mid, ridge), (mid, ridge, u0 + span, eave)] {
            let up = 0.11;
            m.quad_facing([at(ua, ya, SCAR_LINE), at(ub, yb, SCAR_LINE), at(ub, yb + up, SCAR_LINE), at(ua, ya + up, SCAR_LINE)], out3, rgba(line));
        }
    } else if h >= 10.0 && len >= 6.0 && r(310) < 0.5 {
        let sw = (len * 0.6).min(9.0);
        let sh = (sw * 0.45).min(h * 0.3);
        let u0 = (len - sw) * (0.2 + 0.6 * r(311));
        let top = y1 - 1.2 - (h * 0.2) * r(312);
        let ground = [[0.62, 0.58, 0.5], [0.55, 0.38, 0.3], [0.36, 0.42, 0.5], [0.4, 0.46, 0.36]][(r(313) * 4.0) as usize % 4];
        // Faded: most of the way back to the wall.
        let panel = mix(ground, col, 0.55);
        p.rect(g, s, u0, u0 + sw, top - sh, top, SIGN, panel);
        let ink = mix([0.9, 0.88, 0.8], col, 0.55);
        // [r21-detail] Real words (were blocks): a fictional trade name big,
        // a line under it smaller, in the logo font, strokes flaked away by
        // a hash. In the wall's own surface (its texture shows through the
        // paint), the base mesh: no draw of its own.
        let name = WALL_NAMES[(r(314) * WALL_NAMES.len() as f32) as usize % WALL_NAMES.len()];
        let line = WALL_LINES[(r(315) * WALL_LINES.len() as f32) as usize % WALL_LINES.len()];
        let fade = 0.12 + 0.22 * r(316);
        let mid = u0 + sw * 0.5;
        // Read left to right from outside (as `eatout::face_words`).
        let read = Vec2::new(w.out.y, -w.out.x);
        let words_seed = (seed ^ (i as u64 * 0x9E37_79B9)).wrapping_add((r(317) * 1e6) as u64);
        wall_words(g.part(s), at(mid, top - sh * 0.36, SIGN_TEXT), read, out3, sw * 0.86, sh * 0.36, name, ink, 0.15, fade, words_seed);
        wall_words(g.part(s), at(mid, top - sh * 0.76, SIGN_TEXT), read, out3, sw * 0.62, sh * 0.17, line, ink, 0.13, fade, words_seed ^ 0x51);
    }
}

/// [r21-detail] Fictional trade names for the faded painted wall signs.
const WALL_NAMES: [&str; 16] = [
    "KWAN TONIC",
    "GOLDEN CARP SOAP",
    "MEI LING TEA",
    "HARBOUR ALES",
    "OKAFOR & SONS",
    "LUCKY STAR",
    "RED LANTERN RICE",
    "TAI FUNG RADIO",
    "PEARL COLA",
    "DRAGON BISCUITS",
    "SAMPAN STOUT",
    "IRONSIDE PAINTS",
    "JADE MOTOR OIL",
    "BLUE CRANE CIGARS",
    "WING ON SILK",
    "NINE DRAGONS INK",
];
const WALL_LINES: [&str; 10] = ["SINCE 1931", "BEST IN TOWN", "ASK FOR IT", "FINEST QUALITY", "SOLD HERE", "EST. 1958", "DRINK IT COLD", "FOR HEALTH", "ALL DAY", "BY THE CASE"];

/// One line of painted words `w` x `h` (letters as large as fit), centred
/// at `centre`, read along `read` (world), facing `out`; strokes dropped
/// where the paint has flaked (`fade` of them, by `seed`).
#[allow(clippy::too_many_arguments)]
fn wall_words(m: &mut crate::mesh::MeshData, centre: Vec3, read: Vec2, out: Vec3, w: f32, h: f32, text: &str, color: [f32; 3], weight: f32, fade: f32, seed: u64) {
    use crate::logo::{Ink, Paint, Place, Prim, Tess, Type, emit, text_prims, text_w};
    let ty = Type { slant: 0.0, weight, underline: false };
    let th = (w / text_w(text, 1.0, ty).max(0.01)).min(h);
    if th < 0.1 {
        return;
    }
    let tw = text_w(text, th, ty);
    let (prims, _) = text_prims(text, -tw * 0.5, -th * 0.5, th, ty, Ink::Brand);
    let prims: Vec<Prim> = prims.into_iter().enumerate().filter(|(k, _)| rank01([*k as f32 * 3.17, (seed % 7919) as f32, 0.37]) >= fade).map(|(_, p)| p).collect();
    let mut tess = Tess::default();
    tess.add(&prims);
    let paint = Paint { brand: color, deep: color, accent: color, light: color, dark: color };
    let first = m.positions.len();
    emit(m, &tess, &Place { centre, right: Vec3::new(read.x, 0.0, read.y), up: Vec3::Y, normal: out, lift: 0.0004 }, &paint, 1.0);
    // The wall's own texture under the paint: world-projected UVs as
    // `MeshData::quad` gives a vertical face (emit lays the design's).
    let u = Vec3::Y.cross(out).normalize_or_zero();
    let v = out.cross(u);
    for k in first..m.positions.len() {
        let p = Vec3::from(m.positions[k]);
        m.uvs[k] = [p.dot(u), p.dot(v)];
        m.tangents[k] = [u.x, u.y, u.z, 1.0];
    }
}
