//! [dirty-industry] The dirty trades look it (`nd_sim::industry::IndustryKind::is_dirty`):
//! a smelter with its blast furnace, stacks, ore and slag heaps; a factory
//! farm of packed pens, battery sheds and a manure lagoon; a chemical works
//! of cell houses, tank rows and a poisoned settling pond. Stained ground
//! ([`soot_stains`]) goes under these and the older dirty styles (strip
//! mines, oil fields, refineries). Soot and rust, with the neon kept to
//! hot accents: glowing slag, furnace mouths, a toxic green vent.
//!
//! The renderer puts smoke over them from [`dirty_vents`], which knows
//! where each style's stacks stand without drawing it.

use super::Ctx;
use super::kit::{R, block, cow, fit, haul_truck, heap, rail_fence};
use super::parts::*;
use crate::props::{caged_ladder, guard_rail, ring_walk};
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use rand::Rng;
use std::f32::consts::{FRAC_PI_2, TAU};

/// Furnace glow: hot orange, over-bright so it blooms.
const MOLTEN: [f32; 3] = [3.2, 1.2, 0.25];
/// A chemical works' sickly vent light.
const TOXIC: [f32; 3] = [0.9, 2.2, 0.35];
/// Soot.
const SOOT: [f32; 3] = [0.07, 0.065, 0.06];

/// What comes out of a vent, for the renderer's smoke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VentKind {
    /// Thick dark soot from a furnace or a cracker.
    Soot,
    /// A thin yellow-green chemical plume.
    Fumes,
    /// Low tan dust off a pit or a heap.
    Dust,
    /// A low brown haze off pens and a lagoon.
    Stench,
}

/// A vent's top in world coordinates (before the lot's pad) and what it
/// gives off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vent {
    pub pos: Vec3,
    pub kind: VentKind,
}

fn ok_site(p: Vec2, poly: &[Vec2], margin: f32) -> bool {
    nd_sim::zoning::point_in_polygon(p, poly) && distance_to_boundary(p, poly) >= margin
}

/// A smelter's stacks: two or three along the back, pulled in until they
/// stand clear of the lot edge. Lot-local (u, v) and height.
fn smelter_stacks(poly: &[Vec2]) -> Vec<(Vec2, f32)> {
    let (lo, hi) = bounds(poly);
    let c = Vec2::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5);
    let n = if hi.x - lo.x > 50.0 { 3 } else { 2 };
    let mut out = Vec::new();
    for k in 0..n {
        let mut p = Vec2::new(lo.x + (hi.x - lo.x) * (0.25 + 0.5 * k as f32 / (n - 1).max(1) as f32), hi.y - 5.0);
        for _ in 0..6 {
            if ok_site(p, poly, 3.0) {
                break;
            }
            p = p.lerp(c, 0.3);
        }
        if ok_site(p, poly, 3.0) && out.iter().all(|(q, _): &(Vec2, f32)| q.distance(p) > 4.0) {
            out.push((p, 30.0 + 6.0 * k as f32));
        }
    }
    out
}

/// A chemical works' vents: one stack and the vent over the cell house.
fn chemical_vents(poly: &[Vec2]) -> Vec<(Vec2, f32, VentKind)> {
    let (lo, hi) = bounds(poly);
    let c = Vec2::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5);
    let mut out = Vec::new();
    let mut p = Vec2::new(hi.x - 5.0, hi.y - 5.0);
    for _ in 0..6 {
        if ok_site(p, poly, 3.0) {
            break;
        }
        p = p.lerp(c, 0.3);
    }
    if ok_site(p, poly, 3.0) {
        out.push((p, 26.0, VentKind::Fumes));
    }
    out
}

/// Where a dirty business's smoke, fumes and dust come from on `lot`, in
/// world coordinates (add the lot's pad height). Empty for clean kinds.
pub fn dirty_vents(lot: &nd_sim::Lot, kind: nd_sim::BusinessKind) -> Vec<Vent> {
    use nd_sim::BusinessKind as B;
    let (frame, poly) = crate::buildings::Frame::lot_local(lot);
    let at = |p: Vec2, h: f32, kind: VentKind| {
        let w = frame.to_world(p.x, p.y);
        Vent { pos: Vec3::new(w.x, h, w.y), kind }
    };
    let (lo, hi) = bounds(&poly);
    let mid = Vec2::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5);
    match kind {
        B::Smelter => {
            let mut v: Vec<Vent> = smelter_stacks(&poly).into_iter().map(|(p, h)| at(p, h + 1.0, VentKind::Soot)).collect();
            v.push(at(Vec2::new(mid.x, lo.y + (hi.y - lo.y) * 0.2), 3.0, VentKind::Dust));
            v
        }
        B::ChemicalWorks => chemical_vents(&poly).into_iter().map(|(p, h, k)| at(p, h + 1.0, k)).collect(),
        // The furnace stack of the cracking unit (`industrial::refinery`).
        B::Refinery => {
            let p = Vec2::new(lo.x + 7.5, lo.y + 7.5);
            if ok_site(p, &poly, 2.0) { vec![at(p, 22.0, VentKind::Soot)] } else { vec![at(mid, 22.0, VentKind::Soot)] }
        }
        B::StripMine => vec![at(mid, 4.0, VentKind::Dust), at(Vec2::new(mid.x, lo.y + 6.0), 3.0, VentKind::Dust)],
        B::Feedlot => vec![at(Vec2::new(mid.x, hi.y - (hi.y - lo.y) * 0.2), 2.0, VentKind::Stench)],
        _ => Vec::new(),
    }
}

// ── shared ───────────────────────────────────────────────────────────────────

/// Stained ground over the yard: irregular blotches of soot, rust run-off
/// and oily or sickly puddles, each a hair above the last so none share a
/// plane. `amount` scales how many.
pub(super) fn soot_stains(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, yard: &[Vec2], amount: f32, sickly: bool) {
    let f = &c.frame;
    let pal = c.palette;
    // At most eleven, so the layers stay in 0.045..0.115 (each its own
    // height), under the feedlot's pens at 0.125.
    let n = (((4.0 + 6.0 * amount) * (0.8 + 0.4 * c.wear)) as i32).min(11);
    for k in 0..n {
        let Some(p) = random_in_poly(rng, yard, 2.0) else { continue };
        let r = rng.random_range(2.0..6.5) * (0.6 + 0.6 * amount);
        let blob: Vec<Vec2> = ngon(p.x, p.y, r, 9, rng.random_range(0.0..1.0))
            .into_iter()
            .enumerate()
            .map(|(i, q)| p + (q - p) * (0.7 + 0.3 * ((i * 7 + k as usize) % 5) as f32 / 4.0))
            .map(|q| clamp_into(yard, q))
            .collect();
        let col = match k % 4 {
            0 => SOOT,
            1 => mix(pal.rust_stain, SOOT, 0.5),
            2 if sickly => [0.32, 0.36, 0.08],
            _ => mul(pal.dirt, 0.45),
        };
        ground(g, f, Dirt, &blob, 0.045 + 0.007 * k as f32, col);
    }
}

/// A slag heap: a black cone with a crust, and a glowing run of fresh slag
/// down one side.
fn slag_heap(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, r: f32, h: f32) {
    if !c.inside_local(p) || distance_to_boundary(p, &c.lot_poly) < r * 0.8 {
        return;
    }
    let f = &c.frame;
    let w = f.to_world(p.x, p.y);
    g.part(Dirt).cylinder(w, r, r * 0.2, 0.0, h, 10, rgba([0.09, 0.085, 0.08]));
    g.part(Stone).cylinder(w, r * 0.45, r * 0.12, h * 0.6, h * 1.02, 8, rgba([0.16, 0.14, 0.13]));
    // The fresh pour: a hot streak down the flank.
    let a = rng.random_range(0.0..TAU);
    let d = Vec2::new(a.cos(), a.sin());
    let top = f.at(p.x + d.x * r * 0.2, h * 0.92, p.y + d.y * r * 0.2);
    let foot = f.at(p.x + d.x * r * 0.9, 0.25, p.y + d.y * r * 0.9);
    g.part(Glow).beam(top, foot, 0.35, rgba(MOLTEN));
}

/// A rust-streaked hall: block, roof monitor, grime and soot runs down
/// every face.
fn sooty_hall(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, r: &R, h: f32, wall: [f32; 3]) {
    let f = &c.frame;
    block(g, c, Rust, r, 0.0, h, wall);
    // A roof monitor along the ridge, vented.
    let mon = R::new(r.u0 + r.w() * 0.15, r.u1 - r.w() * 0.15, r.c().y - 1.5, r.c().y + 1.5);
    block(g, c, Metal, &mon, h, h + 2.2, mul(wall, 0.7));
    // [r41-districts] The monitor's sides are louvres (the heat goes out
    // there): dark slats down its length (mid).
    g.lod(Lod::Mid, |g| {
        for side in [mon.front(), mon.back()] {
            for k in 0..4 {
                side.decal(g, f, Matte, 0.0, h + 0.45 + k as f32 * 0.42, 0.031, side.len * 0.94, 0.16, mul(SOOT, 1.6));
            }
        }
    });
    for face in r.faces() {
        if face.len < 3.0 {
            continue;
        }
        // [r41-districts] A band of patent glazing under the eaves, grimy
        // (base: it reads from across the works), its glazing bars near;
        // a gutter along the eaves and downpipes off it (mid).
        if face.len > 8.0 && h > 6.0 {
            let gl = face.len * 0.82;
            face.glaze(g, c, 0.0, h - 1.9, 0.05, gl, 1.3, Pane::Dark);
            face.decal(g, f, Matte, 0.0, h - 1.9, 0.03, gl + 0.2, 1.5, mul(wall, 0.55));
            g.lod(Lod::Near, |g| {
                let n = (gl / 1.1) as i32;
                for k in 1..n {
                    face.decal(g, f, Matte, -gl * 0.5 + k as f32 * gl / n as f32, h - 1.9, 0.058, 0.06, 1.3, mul(SOOT, 1.4));
                }
            });
        }
        g.lod(Lod::Mid, |g| {
            face.bx(g, f, Metal, 0.0, h - 0.12, 0.16, Vec3::new(face.len + 0.2, 0.18, 0.2), mul(SOOT, 1.8));
            for e in [-0.5f32, 0.5] {
                face.bx(g, f, Metal, e * (face.len - 0.8), h * 0.5, 0.11, Vec3::new(0.13, h, 0.13), mul(SOOT, 1.8));
            }
        });
        grime(g, c, rng, &face, 0.0, h, 4.0);
        // Soot fanning up from the vents under the eaves.
        let runs = (face.len / 6.0) as i32;
        for k in 0..runs {
            let t = -face.len * 0.5 + (k as f32 + 0.5) * face.len / runs.max(1) as f32;
            face.decal(g, f, Matte, t, h - 1.6, 0.03 + 0.004 * k as f32, 2.4, 3.0, SOOT);
        }
    }
}

/// [r41-districts] A blast furnace's plant, as a real one stands at lot-local
/// `bf` (radius `r` at the hearth, `bh` high): a ring walk with rails at
/// each platform (mid), caged ladders between them (near), the bustle main
/// round its waist with the tuyere legs down into the hearth, and behind it
/// the hot-blast stoves (three tall domed drums: the blast furnace's
/// silhouette) tied in by the hot-blast main, with walks and ladders.
fn furnace_plant(g: &mut Geometry, c: &Ctx, bf: Vec2, r: f32, bh: f32) {
    let f = &c.frame;
    let pal = c.palette;
    let w = f.to_world(bf.x, bf.y);
    // The furnace's radius at a height (it narrows over its lower third).
    let at_y = |y: f32| if y < bh * 0.35 { r * 1.15 - r * 0.15 * y / (bh * 0.35) } else { r - r * 0.3 * (y - bh * 0.35) / (bh * 0.65) };
    let (deck, rail, steel) = (mul(pal.steel, 0.42), mul(pal.warning_light, 0.35), mul(pal.steel, 0.5));
    let out = f.dir3(Vec2::X);
    let platforms: Vec<f32> = (1..(bh / 6.0) as i32).map(|k| k as f32 * 6.0 + 0.2).collect();
    g.lod(Lod::Mid, |g| {
        for &y in &platforms {
            ring_walk(g, w, at_y(y), y, 1.1, 14, deck, rail);
        }
    });
    let mut y0 = 0.0;
    for &y in &platforms {
        let rr = at_y(y0).max(at_y(y)) + 0.06;
        caged_ladder(g, Vec3::new(w.x, y0, w.y) + out * rr, Vec3::new(w.x, y, w.y) + out * rr, out, steel);
        y0 = y;
    }
    // The bustle main (base: a pipe nearly a metre round) and the tuyere
    // legs (mid).
    let yb = bh * 0.3;
    let rb = at_y(yb) + 1.6;
    let ring = |k: usize, rr: f32, y: f32| {
        let a = std::f32::consts::TAU * k as f32 / 14.0;
        Vec3::new(w.x + rr * a.cos(), y, w.y + rr * a.sin())
    };
    for k in 0..14 {
        g.part(Metal).beam(ring(k, rb, yb), ring(k + 1, rb, yb), 0.8, rgba(steel));
    }
    g.lod(Lod::Mid, |g| {
        for k in (0..14).step_by(2) {
            g.part(Metal).beam(ring(k, rb, yb - 0.3), ring(k, at_y(2.6) + 0.05, 2.6), 0.24, rgba(mul(steel, 0.8)));
        }
    });
    // The stoves behind it, where the lot has room.
    let sr = r * 0.75;
    let sh = bh * 0.85;
    let sv = bf.y + r * 1.15 + sr + 2.5;
    let mut row: Vec<Vec2> = Vec::new();
    for k in 0..3 {
        let sp = Vec2::new(bf.x - r * 0.8 + (k as f32 - 1.0) * (sr * 2.0 + 1.2), sv);
        if c.inside_local(sp) && distance_to_boundary(sp, &c.lot_poly) > sr + 1.2 {
            row.push(sp);
        }
    }
    for sp in &row {
        let sw = f.to_world(sp.x, sp.y);
        g.part(Metal).cylinder(sw, sr, sr, 0.0, sh, 14, rgba(mul(pal.steel, 0.48)));
        g.part(Metal).cylinder_capped(sw, sr, sr * 0.22, sh, sh + sr * 0.85, 14, false, true, rgba(mul(pal.steel, 0.42)));
        // Rust bands where the shell plates meet (mid).
        g.lod(Lod::Mid, |g| {
            for k in 1..4 {
                let y = sh * k as f32 / 4.0;
                g.part(Rust).cylinder(sw, sr + 0.02, sr + 0.02, y - 0.25, y + 0.25, 14, rgba(pal.rust_stain));
            }
            ring_walk(g, sw, sr, sh - 0.4, 0.9, 14, deck, rail);
        });
        caged_ladder(g, Vec3::new(sw.x, 0.0, sw.y) + out * (sr + 0.06), Vec3::new(sw.x, sh - 0.4, sw.y) + out * (sr + 0.06), out, steel);
    }
    // The hot-blast main along the stoves and across to the bustle main.
    if row.len() >= 2 {
        let y = yb;
        let (a, b) = (row[0], row[row.len() - 1]);
        let x = bf.x.clamp(a.x, b.x);
        pipe_run(g, f, &[Vec3::new(a.x, y, sv - sr - 0.7), Vec3::new(b.x, y, sv - sr - 0.7)], 0.55, mul(pal.steel, 0.55));
        pipe_run(g, f, &[Vec3::new(x, y, sv - sr - 0.7), Vec3::new(x, y, bf.y + rb * 0.97)], 0.55, mul(pal.steel, 0.55));
        // A pipe bridge's legs under it (mid).
        g.lod(Lod::Mid, |g| {
            for p in [Vec2::new(a.x, sv - sr - 0.7), Vec2::new(b.x, sv - sr - 0.7), Vec2::new(x, (sv - sr - 0.7 + bf.y + rb) * 0.5)] {
                f.bx(g, Matte, p.x, (y - 0.6) * 0.5, p.y, Vec3::new(0.3, y - 0.6, 0.3), mul(SOOT, 1.6));
            }
        });
    }
}

// ── smelter ──────────────────────────────────────────────────────────────────

/// A smelter and foundry: a soot-black yard with an ore heap by the gate,
/// a long rusted casting hall with glowing doors, a blast furnace tower
/// with its skip hoist, two or three tall stacks, slag heaps out back and a
/// haul truck bringing ore.
pub fn smelter(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let t = c.tier.index();
    let lot = yard(g, c, 0.4, Dirt, mix(pal.dirt, SOOT, 0.55));
    soot_stains(g, c, rng, &lot, 1.0, false);
    fence_lot(g, c, &lot, 2.6, true);
    let area = R::of(&c.poly);
    let front = c.front_face(&lot);
    // The casting hall across the middle.
    let hall_d = (area.d() * 0.32).clamp(8.0, 22.0);
    let want = R::new(area.u0 + 2.0, area.u0 + area.w() * 0.62, area.v0 + area.d() * 0.3, area.v0 + area.d() * 0.3 + hall_d);
    let h = [9.0, 11.0, 14.0][t];
    let rust = mix(pal.rust, SOOT, 0.35);
    if let Some(r) = fit(c, want, 6.0) {
        sooty_hall(g, c, rng, &r, h, rust);
        // Doors glowing with the pour inside.
        let fr = r.front();
        let doors = ((fr.len - 2.0) / 7.0).floor().clamp(1.0, 3.0) as i32;
        for k in 0..doors {
            let tt = -fr.len * 0.5 + (k as f32 + 0.5) * fr.len / doors as f32;
            fr.decal(g, f, Matte, tt, 2.6, 0.05, 4.4, 5.2, DARK);
            fr.decal(g, f, Glow, tt, 1.6, 0.08, 3.6, 3.0, mul(MOLTEN, 0.7));
        }
        sign_board(g, c, rng, &fr, fr.len * 0.3, h - 1.5, (fr.len * 0.3).min(7.0), 0.7);
    }
    // The blast furnace: a fat tower with ring platforms and a glowing tap
    // hole, and the inclined skip hoist that feeds it.
    let bf = Vec2::new(area.u0 + area.w() * 0.78, area.v0 + area.d() * 0.48);
    let bf_r = [2.6, 3.2, 4.0][t];
    if c.inside_local(bf) && distance_to_boundary(bf, &c.lot_poly) > bf_r + 2.0 {
        let w = f.to_world(bf.x, bf.y);
        let bh = [18.0, 24.0, 30.0][t];
        g.part(Rust).cylinder(w, bf_r * 1.15, bf_r, 0.0, bh * 0.35, 14, rgba(mul(rust, 0.9)));
        g.part(Metal).cylinder(w, bf_r, bf_r * 0.7, bh * 0.35, bh, 14, rgba(mul(pal.steel, 0.55)));
        for k in 1..(bh / 6.0) as i32 {
            let y = k as f32 * 6.0;
            g.part(Matte).cylinder(w, bf_r + 0.8, bf_r + 0.8, y, y + 0.18, 14, rgba(mul(pal.warning_light, 0.3)));
        }
        // Downcomer pipes off the top, where there is room beside it.
        let down = Vec2::new(bf.x - bf_r - 3.0, bf.y);
        if c.inside_local(down) && distance_to_boundary(down, &c.lot_poly) > 2.0 {
            pipe_run(g, f, &[Vec3::new(bf.x, bh, bf.y), Vec3::new(down.x, bh + 2.0, down.y), Vec3::new(down.x, 4.0, down.y)], 0.7, mul(pal.steel, 0.5));
        }
        // The tap hole, and a ladle of molten iron under it.
        f.bx(g, Glow, bf.x, 1.2, bf.y - bf_r - 0.2, Vec3::new(1.2, 1.0, 0.3), MOLTEN);
        let ladle = Vec2::new(bf.x, bf.y - bf_r - 2.6);
        if c.inside_local(ladle) && distance_to_boundary(ladle, &c.lot_poly) > 1.6 {
            let lw = f.to_world(ladle.x, ladle.y);
            g.part(Metal).cylinder(lw, 1.3, 1.0, 0.0, 2.0, 10, rgba(CHARCOAL));
            g.part(Glow).cylinder(lw, 1.15, 1.15, 2.0, 2.08, 10, rgba(MOLTEN));
        }
        // Skip hoist down to the stock house.
        let foot = Vec2::new(bf.x + bf_r + 9.0, bf.y + 2.0);
        if c.inside_local(foot) {
            let a = f.at(foot.x, 1.0, foot.y);
            let b = f.at(bf.x + bf_r * 0.6, bh * 0.92, bf.y);
            g.part(Metal).slab(a, b, 1.6, 0.6, rgba(mul(pal.steel, 0.6)));
        }
        aviation_light_local(g, f, pal, bf.x, bh + 0.6, bf.y, 0.35);
        furnace_plant(g, c, bf, bf_r, bh);
    }
    // Stacks along the back: tall, soot-streaked, red lights at the top.
    for (p, sh) in smelter_stacks(&c.lot_poly) {
        let w = f.to_world(p.x, p.y);
        g.part(Concrete).cylinder(w, 1.6, 1.1, 0.0, sh, 12, rgba(mix(pal.concrete(0), SOOT, 0.35)));
        g.part(Matte).cylinder(w, 1.12, 1.05, sh * 0.82, sh, 12, rgba(SOOT));
        for y in [sh * 0.45, sh * 0.7] {
            g.part(Matte).cylinder(w, 1.4, 1.35, y, y + 0.5, 12, rgba([0.75, 0.12, 0.08]));
        }
        aviation_light(g, pal, Vec3::new(w.x, sh + 0.4, w.y), 0.4);
        // [r41-districts] A ring walk under the soot band and a caged ladder
        // up to it, on the side away from the street.
        let rail = mul(pal.warning_light, 0.35);
        g.lod(Lod::Mid, |g| ring_walk(g, w, 1.6 + (1.1 - 1.6) * 0.8, sh * 0.8, 0.9, 12, mul(pal.steel, 0.4), rail));
        let out = c.frame.dir3(Vec2::Y);
        caged_ladder(g, Vec3::new(w.x, 0.0, w.y) + out * 1.62, Vec3::new(w.x, sh * 0.8, w.y) + out * 1.2, out, mul(pal.steel, 0.5));
    }
    // Ore heap by the gate, slag heaps at the back.
    let ore = front.at(front.len * 0.28, -(area.d() * 0.14).clamp(5.0, 9.0));
    heap(g, c, ore, (area.d() * 0.12).clamp(3.0, 6.0), 4.5, [0.42, 0.22, 0.14]);
    for k in 0..[1, 2, 3][t] {
        let p = Vec2::new(area.u0 + 5.0 + k as f32 * 9.0, area.v1 - 6.0);
        let (r, h) = (rng.random_range(3.0..5.0), rng.random_range(3.0..6.0));
        slag_heap(g, c, rng, p, r, h);
    }
    // A conveyor from the ore heap to the furnace's stock house.
    let stock = Vec2::new(bf.x + bf_r + 9.0, bf.y + 2.0);
    if c.inside_local(stock) && c.inside_local(ore) {
        let a = f.at(ore.x, 4.0, ore.y);
        let b = f.at(stock.x, 6.0, stock.y);
        g.part(Metal).slab(a, b, 1.0, 0.4, rgba(mul(pal.steel, 0.7)));
    }
    // A haul truck of ore at the gate.
    let tr = front.at(-front.len * 0.2, -4.0);
    if c.inside_local(tr) && distance_to_boundary(tr, &c.lot_poly) > 4.0 {
        haul_truck(g, f, tr, 0.0, 0.0, [0.72, 0.5, 0.1]);
    }
    for p in [front.at(-front.len * 0.45, -1.5), front.at(front.len * 0.45, -1.5)] {
        floodlight(g, c, p, 12.0);
    }
}

// ── factory farm ─────────────────────────────────────────────────────────────

/// A factory farm: long battery sheds with fans and feed silos, a feedlot
/// of bare mud packed with cattle, a brown manure lagoon at the back and a
/// feed mill tower; the whole yard muddy and stained.
pub fn feedlot(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let t = c.tier.index();
    let mud = mix(pal.dirt, [0.2, 0.14, 0.08], 0.55);
    let lot = yard(g, c, 0.4, Dirt, mud);
    soot_stains(g, c, rng, &lot, 0.6, true);
    let area = R::of(&c.poly);
    let rail = mul(pal.steel, 0.7);
    // Battery sheds along the left, long and low.
    let sheds_w = area.w() * 0.42;
    let n = (((sheds_w + 3.0) / 10.0).floor() as i32).clamp(1, 3);
    let wall = mix([0.82, 0.8, 0.74], SOOT, 0.25);
    for k in 0..n {
        let u0 = area.u0 + 1.5 + k as f32 * (sheds_w / n as f32);
        let want = R::new(u0, u0 + sheds_w / n as f32 - 2.5, area.v0 + 6.0, area.v1 - 2.0);
        let Some(r) = fit(c, want, 4.0) else { continue };
        let h = 3.0;
        block(g, c, WornPanel, &r, 0.0, h, wall);
        let rise = (r.w() * 0.12).clamp(0.6, 1.4);
        let bottom = rect(r.c().x, r.c().y, r.w() * 0.5 + 0.2, r.d() * 0.5 + 0.3);
        let top = rect(r.c().x, r.c().y, 0.08, r.d() * 0.5 + 0.3);
        loft(g, f, Metal, &bottom, &top, h, h + rise, mul(pal.steel, 0.5));
        // Extractor fans in the back end, stained grilles down the sides.
        let back = r.back();
        for i in 0..(r.w() / 2.2).floor().max(1.0) as i32 {
            back.decal(g, f, Matte, -r.w() * 0.5 + 1.1 + i as f32 * 2.2, 1.4, 0.05, 1.5, 1.5, DARK);
        }
        for face in [r.left(), r.right()] {
            face.decal(g, f, Matte, 0.0, 1.6, 0.04, face.len * 0.9, 0.6, mul(wall, 0.55));
            face.decal(g, f, Matte, 0.0, 0.5, 0.05, face.len * 0.9, 1.0, mix(mud, SOOT, 0.3));
            // [r41-districts] A gutter along the eaves and a downpipe at
            // each end (mid); the side curtains' winch rails (near).
            g.lod(Lod::Mid, |g| {
                face.bx(g, f, Metal, 0.0, h - 0.1, 0.13, Vec3::new(face.len, 0.14, 0.16), mul(pal.steel, 0.8));
                for e in [-0.5f32, 0.5] {
                    face.bx(g, f, Metal, e * (face.len - 0.5), h * 0.5, 0.09, Vec3::new(0.1, h, 0.1), mul(pal.steel, 0.8));
                }
            });
            g.lod(Lod::Near, |g| face.bx(g, f, Matte, 0.0, 1.95, 0.08, Vec3::new(face.len * 0.9, 0.05, 0.05), DARK));
        }
        // [r41-districts] The ridge vent along the top (mid), the fan
        // hoods on the back end (mid), and the feed auger from the silo
        // into the shed's head (mid).
        g.lod(Lod::Mid, |g| {
            let rv = R::new(r.c().x - 0.35, r.c().x + 0.35, r.v0 + 0.3, r.v1 - 0.3);
            block(g, c, Metal, &rv, h + rise - 0.05, h + rise + 0.35, mul(pal.steel, 0.42));
            for i in 0..(r.w() / 2.2).floor().max(1.0) as i32 {
                back.bx(g, f, Metal, -r.w() * 0.5 + 1.1 + i as f32 * 2.2, 1.4, 0.3, Vec3::new(1.7, 1.7, 0.5), mul(pal.steel, 0.7));
            }
        });
        // A feed silo at its head.
        let p = Vec2::new(r.c().x, r.v0 - 2.0);
        if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.8 {
            let w = f.to_world(p.x, p.y);
            g.part(Metal).cylinder(w, 0.2, 1.3, 0.8, 2.4, 10, rgba(mul(pal.steel, 1.1)));
            g.part(Metal).cylinder(w, 1.3, 1.3, 2.4, 8.0, 10, rgba(mul(pal.steel, 1.1)));
            g.part(Metal).cylinder(w, 1.3, 0.2, 8.0, 8.8, 10, rgba(pal.steel));
            g.lod(Lod::Mid, |g| {
                pipe_run(g, f, &[Vec3::new(p.x, 1.0, p.y), Vec3::new(p.x, 2.6, r.v0 + 0.3), Vec3::new(p.x, 2.6, r.v0 + 1.2)], 0.13, mul(pal.steel, 0.9));
                // Its legs.
                for (du, dv) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    f.bx(g, Matte, p.x + du * 0.85, 1.0, p.y + dv * 0.85, Vec3::new(0.12, 2.0, 0.12), mul(pal.steel, 0.6));
                }
            });
            let out = f.dir3(Vec2::NEG_Y);
            caged_ladder(g, Vec3::new(w.x, 0.0, w.y) + out * 1.32, Vec3::new(w.x, 8.6, w.y) + out * 1.32, out, mul(pal.steel, 0.8));
        }
    }
    // The feedlot: bare mud in pens, packed.
    let pens_want = R::new(area.u0 + sheds_w + 2.0, area.u1 - 1.5, area.v0 + 5.0, area.v0 + area.d() * 0.62);
    if let Some(p) = fit(c, pens_want, 5.0) {
        // Above every soot stain layer (0.045..0.115), not in one of them.
        ground(g, f, Dirt, &p.poly(), 0.125, mix(mud, SOOT, 0.25));
        for face in p.faces() {
            rail_fence(g, c, face.a, face.b, 1.4, rail);
        }
        let cols = ((p.w() / 8.0) as i32).max(1);
        for k in 1..cols {
            let u = p.u0 + k as f32 * p.w() / cols as f32;
            rail_fence(g, c, Vec2::new(u, p.v0), Vec2::new(u, p.v1), 1.4, rail);
        }
        // A feed trough along the front of the pens.
        f.bx(g, Concrete, p.c().x, 0.4, p.v0 + 0.8, Vec3::new(p.w() - 1.0, 0.8, 0.8), mul(pal.concrete(0), 0.7));
        // [r41-districts] Water troughs along the cross fences and, over
        // some pens, a shade cloth on posts (mid).
        g.lod(Lod::Mid, |g| {
            for k in 0..cols {
                let u = p.u0 + (k as f32 + 0.5) * p.w() / cols as f32;
                f.bx(g, Concrete, u, 0.35, p.v1 - 0.8, Vec3::new(2.2, 0.7, 0.7), mul(pal.concrete(0), 0.62));
                f.bx(g, Glass, u, 0.705, p.v1 - 0.8, Vec3::new(2.0, 0.01, 0.5), [0.2, 0.22, 0.14]);
                if (k as usize + t) % 2 == 0 && p.d() > 10.0 {
                    let (cu, cv) = (u, p.v0 + p.d() * 0.55);
                    let (hw, hd) = ((p.w() / cols as f32 * 0.32).min(4.0), (p.d() * 0.18).min(4.0));
                    for (du, dv) in [(-hw, -hd), (hw, -hd), (-hw, hd), (hw, hd)] {
                        f.bx(g, Matte, cu + du, 1.7, cv + dv, Vec3::new(0.1, 3.4, 0.1), mul(pal.steel, 0.55));
                    }
                    let (a, b) = (f.at(cu - hw, 3.3, cv), f.at(cu + hw, 3.5, cv));
                    g.part(Tarp).slab(a, b, hd * 2.0, 0.03, rgba([0.18, 0.2, 0.16]));
                }
            }
        });
        let herd = [10, 16, 24][t];
        let (lo, hi) = (Vec2::new(p.u0 + 1.2, p.v0 + 2.0), Vec2::new(p.u1 - 1.2, p.v1 - 1.2));
        if hi.x > lo.x && hi.y > lo.y {
            for _ in 0..herd {
                let q = Vec2::new(rng.random_range(lo.x..hi.x), rng.random_range(lo.y..hi.y));
                let yaw = if coin(rng, 0.7) { -FRAC_PI_2 + rng.random_range(-0.4..0.4) } else { rng.random_range(0.0..TAU) };
                let coat = if coin(rng, 0.5) { ([0.32, 0.2, 0.12], None) } else { ([0.12, 0.1, 0.09], None) };
                cow(g, f, q, yaw, coat.0, coat.1);
            }
        }
    }
    // The manure lagoon: a brown-green pond with a berm.
    let lagoon_want = R::new(area.u0 + sheds_w + 2.0, area.u1 - 2.0, area.v0 + area.d() * 0.68, area.v1 - 2.0);
    if let Some(l) = fit(c, lagoon_want, 4.0) {
        let pond = ngon(l.c().x, l.c().y, 1.0, 10, 0.3).into_iter().map(|q| l.c() + (q - l.c()) * Vec2::new(l.w() * 0.46, l.d() * 0.42)).collect::<Vec<_>>();
        let berm = scale_poly(&pond, 1.12);
        extrude(g, f, Dirt, &berm, 0.0, 0.7, mix(mud, SOOT, 0.2));
        ground(g, f, Glass, &pond, 0.74, [0.2, 0.17, 0.06]);
        ground(g, f, Matte, &scale_poly(&pond, 0.55), 0.76, [0.26, 0.28, 0.07]);
        // [r41-districts] The pump on the berm, its pipe over the bank into
        // the slurry, and a scum crust in drifts (mid).
        g.lod(Lod::Mid, |g| {
            let e = berm[0];
            let inw = l.c() + (e - l.c()) * 0.8;
            f.bx(g, Metal, e.x, 1.1, e.y, Vec3::new(1.2, 0.8, 0.9), [0.32, 0.42, 0.3]);
            pipe_run(g, f, &[Vec3::new(e.x, 1.2, e.y), Vec3::new(inw.x, 1.0, inw.y), Vec3::new(inw.x, 0.6, inw.y)], 0.14, mul(pal.steel, 0.6));
            for k in 0..4 {
                let q = l.c() + (pond[k * 2 + 1] - l.c()) * 0.7;
                ground(g, f, Matte, &ngon(q.x, q.y, (l.w().min(l.d()) * 0.08).max(0.6), 7, k as f32), 0.772 + 0.002 * k as f32, [0.3, 0.27, 0.12]);
            }
        });
    }
    // The feed mill tower by the gate.
    let front = c.front_face(&lot);
    let mill = front.at(-front.len * 0.32, -4.5);
    if poly_inside(c, &rect(mill.x, mill.y, 2.2, 2.2)) {
        let r = R::new(mill.x - 2.0, mill.x + 2.0, mill.y - 2.0, mill.y + 2.0);
        let mh = [12.0, 15.0, 18.0][t];
        block(g, c, WornPanel, &r, 0.0, mh, mix([0.7, 0.68, 0.62], SOOT, 0.2));
        r.front().decal(g, f, Glow, 0.0, 9.0, 0.05, 3.0, 0.5, [1.4, 0.9, 0.3]);
        // [r41-districts] A real feed mill's outline: the head house on top
        // and the bucket elevator's leg standing over it (base), spouts down
        // to the shed bins and a stair of windows up the front (mid).
        let hh = R::new(r.u0 + 0.4, r.u1 - 0.4, r.v0 + 0.4, r.v1 - 1.2);
        block(g, c, Metal, &hh, mh, mh + 2.6, mul([0.62, 0.6, 0.55], 0.8));
        let leg = R::new(r.u1 - 0.9, r.u1 - 0.1, r.v1 - 1.0, r.v1 - 0.2);
        block(g, c, Metal, &leg, 0.0, mh + 5.0, mul(pal.steel, 0.75));
        g.lod(Lod::Mid, |g| {
            let fr = r.front();
            for k in 0..((mh - 3.0) / 3.0) as i32 {
                let y = 2.5 + k as f32 * 3.0;
                fr.glaze(g, c, -0.9, y, 0.05, 0.7, 0.9, Pane::Dark);
                deep_window(g, c, &fr, -0.9, y, 0.7, 0.9, 0.06, (Matte, [0.4, 0.4, 0.38]), None, Head::None);
            }
            let top = f.at(leg.c().x, mh + 4.2, leg.c().y);
            for (du, dv) in [(-6.0f32, 2.0f32), (5.0, 3.0)] {
                let q = Vec2::new(r.c().x + du, r.c().y + dv);
                if c.inside_local(q) {
                    g.part(Metal).beam(top, f.at(q.x, 4.0, q.y), 0.22, rgba(mul(pal.steel, 0.8)));
                }
            }
        });
    }
    let lorry = front.at(front.len * 0.3, -3.0);
    if vehicle_fits(c, lorry, 0.0, Vehicle::Lorry) {
        vehicle(g, f, pal, rng, lorry, 0.0, 0.0, Vehicle::Lorry, [0.55, 0.42, 0.25]);
    }
    for p in [front.at(-front.len * 0.45, -1.2), front.at(front.len * 0.45, -1.2)] {
        floodlight(g, c, p, 8.0);
    }
}

// ── chemical works ───────────────────────────────────────────────────────────

/// A chemical works (chlor-alkali, mercury cells): long cell houses with a
/// green-lit vent, rows of tanks with hazard bands, pipe racks, a stack
/// with a sickly glow and a poisoned settling pond; the ground stained
/// yellow and black.
pub fn chemical_works(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let t = c.tier.index();
    let lot = yard(g, c, 0.4, Asphalt, mix(pal.asphalt, SOOT, 0.3));
    soot_stains(g, c, rng, &lot, 1.0, true);
    fence_lot(g, c, &lot, 2.8, true);
    let area = R::of(&c.poly);
    // [r41-districts third pass] Each works its own layout, from a hash of
    // its seed (no draw from the stream): the cell house's length, how many
    // tanks a row holds, how far apart and how big, how tall each is, the
    // scrubber column's place and size. (The stack stays where the smoke
    // comes from, `chemical_vents`, which knows only the lot.)
    let lk = nd_sim::hash::mix(c.seed, 0xC4E3_1A55);
    let lu = |s: u32| ((lk >> s) & 0xFFFF) as f32 / 65_536.0;
    // Cell houses along the front half.
    let wall = mix(pick(rng, &pal.panel), [0.55, 0.58, 0.5], 0.4);
    // [r41-districts fix pass] Wider: on about half the works the cell
    // house stands at the other end of the front and the settling pond
    // swaps with it (the control room and the scrubber go with the
    // house); the house's height and the tank farm's rows, count, size,
    // height and paint differ clearly from works to works.
    let mirrored = (lk >> 4) & 1 == 1;
    let hall_w = area.w() * (0.3 + 0.25 * lu(0));
    let want = if mirrored {
        R::new(area.u1 - 2.0 - hall_w, area.u1 - 2.0, area.v0 + 4.0, area.v0 + area.d() * (0.36 + 0.09 * lu(8)))
    } else {
        R::new(area.u0 + 2.0, area.u0 + 2.0 + hall_w, area.v0 + 4.0, area.v0 + area.d() * (0.36 + 0.09 * lu(8)))
    };
    let h = [6.0, 7.5, 9.0][t] * (0.8 + 0.5 * lu(60));
    if let Some(r) = fit(c, want, 6.0) {
        block(g, c, WornPanel, &r, 0.0, h, wall);
        let mon = R::new(r.u0 + 1.0, r.u1 - 1.0, r.c().y - 1.0, r.c().y + 1.0);
        block(g, c, Metal, &mon, h, h + 1.4, mul(wall, 0.6));
        // The roof vent lit an unhealthy green.
        mon.front().decal(g, f, Glow, 0.0, h + 0.7, 0.04, mon.w() * 0.8, 0.35, TOXIC);
        for face in r.faces() {
            if face.len > 4.0 {
                grime(g, c, rng, &face, 0.0, h, 3.0);
            }
        }
        // Hazard diamonds by the doors.
        let fr = r.front();
        for k in 0..2 {
            let tt = (k as f32 - 0.5) * fr.len * 0.5;
            fr.decal(g, f, Matte, tt, 2.0, 0.05, 2.6, 3.2, DARK);
            fr.decal(g, f, Glow, tt + 1.9, 3.0, 0.06, 0.7, 0.7, [1.6, 1.2, 0.1]);
        }
        sign_board(g, c, rng, &fr, fr.len * 0.3, h - 1.0, (fr.len * 0.3).min(6.0), 0.6);
        // [r41-districts] Louvres down the monitor (mid); the control room
        // at the cell house's end, its windows set deep (base glass, mid
        // reveals); a gutter and downpipes; the scrubber column by the
        // house, with its walks and ladder.
        g.lod(Lod::Mid, |g| {
            for side in [mon.front(), mon.back()] {
                for k in 0..3 {
                    side.decal(g, f, Matte, 0.0, h + 0.3 + k as f32 * 0.4, 0.031, side.len * 0.94, 0.15, mul(wall, 0.35));
                }
            }
            for face in r.faces() {
                if face.len > 4.0 {
                    face.bx(g, f, Metal, 0.0, h - 0.1, 0.13, Vec3::new(face.len, 0.14, 0.16), mul(wall, 0.6));
                    face.bx(g, f, Metal, face.len * 0.5 - 0.4, h * 0.5, 0.09, Vec3::new(0.1, h, 0.1), mul(wall, 0.6));
                }
            }
        });
        let cr = if mirrored { R::new(r.u0 - 5.0, r.u0 + 0.2, r.v0 + 0.5, r.v0 + 4.5) } else { R::new(r.u1 - 0.2, r.u1 + 5.0, r.v0 + 0.5, r.v0 + 4.5) };
        if poly_inside(c, &cr.poly()) {
            block(g, c, Concrete, &cr, 0.0, 3.6, mix(pal.concrete(0), [0.8, 0.8, 0.74], 0.3));
            ground(g, f, RoofFelt, &cr.inset(0.15).poly(), 3.62, mul(SOOT, 2.0));
            let cf = cr.front();
            for k in 0..2 {
                let tt = -0.9 + k as f32 * 1.9;
                // Manned round the clock: a cool light that is always on
                // (not a home's window light, which the storey count reads).
                cf.glaze(g, c, tt, 2.0, 0.05, 1.4, 1.0, Pane::Dark);
                cf.decal(g, f, Glow, tt, 2.0, 0.057, 1.3, 0.9, [0.55, 0.6, 0.62]);
                deep_window(g, c, &cf, tt, 2.0, 1.4, 1.0, 0.08, (Matte, [0.6, 0.62, 0.6]), Some([0.62, 0.6, 0.56]), Head::None);
            }
            g.lod(Lod::Mid, |g| chiller(g, c, cr.c(), 3.62, 1.6, 1.0, 0.0, [0.7, 0.72, 0.7]));
        }
        let cr_r = 0.9 + 0.35 * lu(16);
        // The scrubber at the house's outer end; mirrored, past the
        // control room at its inner end.
        let sc = if mirrored { Vec2::new(cr.u0 - 1.1 - cr_r, r.v0 + r.d() * (0.3 + 0.4 * lu(24))) } else { Vec2::new(r.u0 - 1.1 - cr_r, r.v0 + r.d() * (0.3 + 0.4 * lu(24))) };
        if c.inside_local(sc) && distance_to_boundary(sc, &c.lot_poly) > cr_r + 0.9 {
            let sw = f.to_world(sc.x, sc.y);
            let sh = h + 5.0 + 4.0 * lu(32);
            g.part(Metal).cylinder_capped(sw, cr_r, cr_r, 0.0, sh, 12, false, true, rgba(mix(pal.steel, [0.8, 0.8, 0.75], 0.3)));
            let rail = [0.9, 0.72, 0.08];
            g.lod(Lod::Mid, |g| {
                ring_walk(g, sw, cr_r, sh * 0.5, 0.8, 12, mul(pal.steel, 0.5), rail);
                ring_walk(g, sw, cr_r, sh - 0.3, 0.8, 12, mul(pal.steel, 0.5), rail);
                pipe_run(g, f, &[Vec3::new(sc.x, sh - 1.0, sc.y), Vec3::new(r.u0 + 0.5, sh - 1.0, sc.y), Vec3::new(r.u0 + 0.5, h + 0.3, sc.y)], 0.25, mul(pal.steel, 0.7));
            });
            let out = f.dir3(Vec2::NEG_X);
            caged_ladder(g, Vec3::new(sw.x, 0.0, sw.y) + out * (cr_r + 0.02), Vec3::new(sw.x, sh - 0.3, sw.y) + out * (cr_r + 0.02), out, mul(pal.steel, 0.6));
        }
    }
    // Tanks in rows behind, banded yellow and black.
    let (lo, _) = bounds(&offset_poly(&lot, 3.0));
    let rows = 1 + (lk >> 40 & 1) as usize;
    let (kmax, step, r0) = (2 + (lk >> 44) as usize % 5, 5.0 + 2.4 * lu(48), 1.4 + 0.9 * lu(52));
    // The tanks' paint and height: white, silver, a dark green, an oxide
    // red, a pale blue or black; squat or tall.
    const TANK_PAINT: [[f32; 3]; 6] = [[0.85, 0.85, 0.8], [0.62, 0.64, 0.64], [0.2, 0.32, 0.24], [0.46, 0.2, 0.14], [0.52, 0.66, 0.74], [0.14, 0.14, 0.15]];
    let tank_col = mix(pal.steel, TANK_PAINT[(lk >> 36) as usize % TANK_PAINT.len()], 0.75);
    let tank_h = 3.2 + 5.0 * lu(20);
    // [r41-districts] Where each row's bund may run across the lot: clear
    // of the pipe rack's portals in front of the first row, of the next
    // row's tanks (at most 2.4 m round) behind it and of the bund before
    // it, and short of the settling pond's side of the lot.
    let rack_v = area.v0 + area.d() * 0.5;
    let row_v = |row: usize| area.v0 + area.d() * (0.58 + 0.18 * row as f32);
    let mut prev_hi = rack_v + 1.25 + 0.45;
    for row in 0..rows {
        let v = area.v0 + area.d() * (0.58 + 0.18 * row as f32);
        let mut u = lo.x + 3.0;
        let mut k = 0;
        let mut placed: Vec<(Vec2, f32)> = Vec::new();
        while u < area.u0 + area.w() * 0.62 && k < kmax {
            let p = Vec2::new(u, v);
            let r = (r0 + 0.4 * ((k + row) % 2) as f32).min(step * 0.5 - 0.6).min(2.4);
            if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > r + 1.0 {
                let th = tank_h + ((k * 3 + row + (lk >> 56) as usize) % 4) as f32 * 0.6;
                tank_vertical(g, f, p, r, 0.0, th, Metal, tank_col);
                let w = f.to_world(p.x, p.y);
                g.part(Matte).cylinder(w, r * 1.02, r * 1.02, th * 0.55, th * 0.55 + 0.5, 14, rgba([0.95, 0.75, 0.05]));
                // A rust bleed from the valve.
                g.part(Rust).cylinder(w, r * 1.015, r * 1.015, 0.0, 1.2, 14, rgba(pal.rust_stain));
                // [r41-districts] A caged ladder to a rail round the top
                // (near; the rail mid), and a bund wall round the tank
                // (base: the tank farm's low walls read from afar).
                let out = f.dir3(Vec2::NEG_Y);
                caged_ladder(g, Vec3::new(w.x, 0.0, w.y) + out * (r + 0.04), Vec3::new(w.x, th, w.y) + out * (r + 0.04), out, mul(pal.steel, 0.7));
                g.lod(Lod::Mid, |g| {
                    let m = g.part(Matte);
                    for k in 0..12 {
                        let (a0, a1) = (std::f32::consts::TAU * k as f32 / 12.0, std::f32::consts::TAU * (k + 1) as f32 / 12.0);
                        let rr = r * 0.97;
                        guard_rail(m, Vec3::new(w.x + rr * a0.cos(), th, w.y + rr * a0.sin()), Vec3::new(w.x + rr * a1.cos(), th, w.y + rr * a1.sin()), 1.0, 0.045, [0.9, 0.72, 0.08]);
                    }
                });
                placed.push((p, r));
            }
            u += step;
            k += 1;
        }
        // [r41-districts] The row's bund wall (base: the tank farm's low
        // walls read from afar), where it fits the lot.
        // The wall is clipped to the space the row has (see `prev_hi`) and
        // left out where that space no longer holds the tanks with room.
        let rmax = placed.iter().map(|p| p.1).fold(0.0f32, f32::max);
        if let (Some(a), Some(b)) = (placed.first(), placed.last()) {
            // Each row its own size and height: two rows' walls never share a plane.
            let (m, bh) = (3.5 + 0.13 * row as f32, 0.9 + 0.07 * row as f32);
            let hi = if row + 1 < rows { row_v(row + 1) - 2.4 - 0.6 } else { f32::INFINITY };
            let span = bund_span(v, m, rmax, prev_hi + 0.3 * row as f32, hi);
            let hi_u = (b.0.x + m).min(area.u0 + area.w() * 0.66 - 0.4);
            let bund = span.filter(|_| hi_u >= b.0.x + rmax + 0.4).map(|(lo_v, hi_v)| R::new(a.0.x - m, hi_u, lo_v, hi_v).poly());
            if let Some(bund) = bund.filter(|p| poly_inside(c, p)) {
                let hi_v = span.map_or(v + m, |s| s.1);
                for face in c.faces(&bund) {
                    face.bx(g, f, Concrete, 0.0, bh * 0.5, -0.1, Vec3::new(face.len + 0.2, bh, 0.2), mix(pal.concrete(0), SOOT, 0.3));
                }
                prev_hi = hi_v;
            }
        }
        if !placed.is_empty() {
            prev_hi = prev_hi.max(v + rmax + 0.4);
        }
    }
    // Pipe rack from the tanks to the cell houses.
    if let Some(rack) = fit(c, R::new(lo.x + 2.0, area.u0 + area.w() * 0.6, rack_v - 1.5, rack_v + 2.3), 3.0) {
        let (u0, u1) = (rack.u0 + 0.6, rack.u1 - 0.6);
        pipe_run(g, f, &[Vec3::new(u0, 5.0, rack_v), Vec3::new(u1, 5.0, rack_v)], 0.3, mul(pal.steel, 0.75));
        pipe_run(g, f, &[Vec3::new(u0, 4.0, rack_v + 0.8), Vec3::new(u1, 4.0, rack_v + 0.8)], 0.22, [0.7, 0.62, 0.15]);
        // [r41-districts] The rack's portal frames (the pipes floated): two
        // legs and two beams every 5 m (base: they carry the pipes from
        // afar), a third pipe and cable tray (mid).
        let n = ((u1 - u0) / 5.0).ceil().max(1.0) as i32;
        let steel = mul(pal.steel, 0.55);
        for k in 0..=n {
            let u = u0 + (u1 - u0) * k as f32 / n as f32;
            for v in [rack_v - 0.45, rack_v + 1.25] {
                f.bx(g, Matte, u, 2.6, v, Vec3::new(0.22, 5.2, 0.22), steel);
            }
            for y in [3.72, 4.68] {
                f.bx(g, Matte, u, y, rack_v + 0.4, Vec3::new(0.2, 0.18, 1.9), steel);
            }
        }
        g.lod(Lod::Mid, |g| {
            pipe_run(g, f, &[Vec3::new(u0, 4.98, rack_v + 0.9), Vec3::new(u1, 4.98, rack_v + 0.9)], 0.14, [0.75, 0.75, 0.72]);
            f.bx(g, Matte, (u0 + u1) * 0.5, 3.88, rack_v - 0.1, Vec3::new(u1 - u0, 0.1, 0.5), mul(steel, 1.3));
        });
    }
    // The stack, with a sickly light at the top.
    for (p, sh, _) in chemical_vents(&c.lot_poly) {
        chimney(g, f, p, 0.9, 0.0, sh, mix(pal.steel, SOOT, 0.4), TOXIC);
        let w = f.to_world(p.x, p.y);
        g.part(Matte).cylinder(w, 0.95, 0.9, sh * 0.85, sh * 0.85 + 0.6, 10, rgba([0.95, 0.75, 0.05]));
        // [r41-districts] Its sampling platform and caged ladder.
        g.lod(Lod::Mid, |g| ring_walk(g, w, 0.9, sh * 0.7, 0.8, 10, mul(pal.steel, 0.5), [0.9, 0.72, 0.08]));
        let out = f.dir3(Vec2::Y);
        caged_ladder(g, Vec3::new(w.x, 0.0, w.y) + out * 0.93, Vec3::new(w.x, sh * 0.7, w.y) + out * 0.93, out, mul(pal.steel, 0.6));
    }
    // The settling pond: a lurid green-yellow with a dark rim.
    let pond_want = if mirrored { R::new(area.u0 + 2.0, area.u0 + area.w() * 0.34, area.v0 + 4.0, rack_v - 1.8) } else { R::new(area.u0 + area.w() * 0.66, area.u1 - 2.0, area.v0 + 4.0, area.v0 + area.d() * 0.55) };
    if let Some(l) = fit(c, pond_want, 5.0) {
        let pond = ngon(l.c().x, l.c().y, 1.0, 9, 0.2).into_iter().map(|q| l.c() + (q - l.c()) * Vec2::new(l.w() * 0.45, l.d() * 0.42)).collect::<Vec<_>>();
        extrude(g, f, Concrete, &scale_poly(&pond, 1.1), 0.0, 0.6, mix(pal.concrete(0), SOOT, 0.4));
        ground(g, f, Glass, &pond, 0.64, [0.45, 0.6, 0.06]);
        ground(g, f, Glow, &scale_poly(&pond, 0.35), 0.66, [0.35, 0.8, 0.12]);
    }
    let front = c.front_face(&lot);
    for p in [front.at(-front.len * 0.45, -1.5), front.at(front.len * 0.45, -1.5)] {
        floodlight(g, c, p, 10.0);
    }
}

/// [r41-districts] The span across the lot (`v`) of a tank row's bund wall:
/// `m` either side of the row's line `v`, clipped to `lo..hi` (clear of the
/// pipe rack and the bund before, and of the next row's tanks), or none
/// where what is left no longer holds the row's tanks (`rmax` round) with
/// 0.4 m to spare.
pub(super) fn bund_span(v: f32, m: f32, rmax: f32, lo: f32, hi: f32) -> Option<(f32, f32)> {
    let (a, b) = ((v - m).max(lo), (v + m).min(hi));
    (a <= v - rmax - 0.4 && b >= v + rmax + 0.4).then_some((a, b))
}
