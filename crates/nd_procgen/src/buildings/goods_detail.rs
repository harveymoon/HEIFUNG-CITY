//! [r18-detail] The goods works' working parts: what says "brewery" or
//! "saw mill" from the street once the plain halls of r17-goods are up.
//! Conveyors on legs, silos with coned tops, cage ladders and a catwalk,
//! tanks on legs with pipes between them, loading bays with dock shelters
//! and bumpers, stacks of sawn boards with their sticks between the
//! layers, log ends, a log loader, a clinker dome, aggregate hoppers, a
//! control cabin, bale stacks, clothes rails and the works' name in lit
//! letters. Drawn into the near and mid detail layers where they are small
//! (a pipe, a ladder, a bumper), the big shapes in the base mesh.

use super::parts::*;
use super::{Ctx, Face};
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};

/// Safety yellow (rails, bumpers' frames, bollards).
pub(super) const YELLOW: [f32; 3] = [0.85, 0.65, 0.08];
/// Galvanised steel.
pub(super) const GALV: [f32; 3] = [0.55, 0.56, 0.58];
/// Rubber and dark plastic.
const BLACK: [f32; 3] = [0.05, 0.05, 0.055];

/// Whether lot-local point `p` is on the lot `m` clear of its edge.
pub(super) fn clear(c: &Ctx, p: Vec2, m: f32) -> bool {
    c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > m
}

/// The works' name in lit letters on a dark board on `face` (`t` along,
/// `y` up): the business's own name when it has one, else `word`.
pub(super) fn name_sign(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, word: &str, color: [f32; 3]) {
    let f = &c.frame;
    face.bx(g, f, Matte, t, y, 0.1, Vec3::new(w, h, 0.14), [0.03, 0.03, 0.035]);
    let from = g.get(Glow).colors.len();
    match c.own {
        Some(a) => {
            let out = f.dir3(face.out).normalize_or_zero();
            let read = (-out).cross(Vec3::Y).normalize_or_zero();
            let paint = crate::logo::Paint::lit(&a.mark, 2.0 * (1.0 - 0.35 * c.wear));
            crate::logo::sign_line(g.part(Glow), f.at2(face.at(t, 0.19), y), read, out, w * 0.92, h * 0.85, Some(&a.mark), &a.name.to_uppercase(), &paint, crate::logo::Ink::Brand);
        }
        None => {
            super::eatout::face_words(g, c, face, t, y, 0.19, w * 0.88, h * 0.6, word, Glow, color, 0.14, 0.0);
        }
    }
    mark_glow(g, from, NEON_MARK);
}

/// An inclined belt conveyor from `a` to `b` (world points of the belt):
/// the trough, the belt on it, a side rail, legs down to the ground every
/// few metres and a drive drum at the top.
pub(super) fn conveyor(g: &mut Geometry, a: Vec3, b: Vec3, w: f32, frame: [f32; 3], load: [f32; 3]) {
    let d = b - a;
    let len = d.length();
    if len < 1.0 {
        return;
    }
    let side = Vec3::new(-d.z, 0.0, d.x).normalize_or_zero() * (w * 0.5);
    g.part(Metal).slab(a, b, w + 0.2, 0.3, rgba(frame));
    g.part(Matte).slab(a + Vec3::Y * 0.18, b + Vec3::Y * 0.18, w * 0.8, 0.06, rgba(load));
    g.lod(Lod::Mid, |g| {
        for s in [-1.0f32, 1.0] {
            g.part(Metal).beam(a + side * s * 1.25 + Vec3::Y * 1.0, b + side * s * 1.25 + Vec3::Y * 1.0, 0.05, rgba(YELLOW));
        }
        let n = (len / 3.5).floor() as i32;
        for k in 1..=n {
            let p = a + d * (k as f32 / (n + 1) as f32);
            if p.y > 0.8 {
                for s in [-1.0f32, 1.0] {
                    let top = p + side * s * 0.9 - Vec3::Y * 0.15;
                    g.part(Metal).beam(top, Vec3::new(top.x, 0.0, top.z), 0.14, rgba(frame));
                }
            }
        }
    });
    let dir = d / len;
    g.part(Metal).tube_capped(b - side * 1.3 + dir * 0.2, b + side * 1.3 + dir * 0.2, 0.4, 8, true, true, rgba(BLACK));
}

/// Silos along `a`..`b` (lot-local) with coned tops, two bands each, a cage
/// ladder up the first and a catwalk along the tops; `on_legs` stands them
/// on a frame with a discharge cone under each.
#[allow(clippy::too_many_arguments)]
pub(super) fn silo_row(g: &mut Geometry, c: &Ctx, a: Vec2, b: Vec2, n: i32, rad: f32, h: f32, color: [f32; 3], on_legs: bool) {
    let f = &c.frame;
    let base = if on_legs { 4.0 } else { 0.0 };
    let mut tops: Vec<Vec3> = Vec::new();
    for k in 0..n {
        let p = a.lerp(b, if n > 1 { k as f32 / (n - 1) as f32 } else { 0.5 });
        if !clear(c, p, rad + 0.4) {
            continue;
        }
        let w = f.to_world(p.x, p.y);
        tank_vertical(g, f, p, rad, base, h - base, Metal, color);
        g.part(Metal).cylinder_capped(w, rad, rad * 0.18, h, h + rad * 0.55, 12, false, true, rgba(mul(color, 0.92)));
        if on_legs {
            g.part(Metal).cylinder_capped(w, rad * 0.98, 0.25, base - 1.8, base, 12, true, false, rgba(mul(color, 0.85)));
            for (du, dv) in [(1.0f32, 1.0f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                f.bx(g, Metal, p.x + du * rad * 0.7, base * 0.5, p.y + dv * rad * 0.7, Vec3::new(0.25, base, 0.25), mul(GALV, 0.7));
            }
        }
        g.lod(Lod::Mid, |g| {
            for t in [0.33f32, 0.66] {
                let y = base + (h - base) * t;
                g.part(Metal).cylinder(w, rad + 0.04, rad + 0.04, y, y + 0.25, 12, rgba(mul(color, 0.75)));
            }
        });
        tops.push(f.at(p.x, h + rad * 0.3, p.y));
    }
    if let (Some(&first), Some(&last)) = (tops.first(), tops.last()) {
        g.lod(Lod::Near, |g| {
            // The cage ladder up the first silo's street side.
            let foot = Vec3::new(first.x, base + 0.2, first.z);
            let out = f.dir3(Vec2::new(0.0, -1.0)) * (rad + 0.35);
            let (p0, p1) = (foot + out, Vec3::new(first.x, h, first.z) + out);
            let across = Vec3::new(-out.z, 0.0, out.x).normalize_or_zero() * 0.25;
            for s in [-1.0f32, 1.0] {
                g.part(Metal).beam(p0 + across * s, p1 + across * s, 0.05, rgba(GALV));
            }
            let hoops = ((h - base) / 1.2) as i32;
            for i in 2..hoops {
                let y = base + i as f32 * 1.2;
                let ring: Vec<Vec3> = (0..7).map(|k| {
                    let a = std::f32::consts::PI * k as f32 / 6.0;
                    Vec3::new(p0.x, y, p0.z) + across.normalize_or_zero() * (a.cos() * 0.4) + out.normalize_or_zero() * (a.sin() * 0.45)
                }).collect();
                for s in ring.windows(2) {
                    g.part(Metal).beam(s[0], s[1], 0.035, rgba(GALV));
                }
            }
        });
        if tops.len() > 1 {
            // The catwalk along the tops, with its rail.
            let up = Vec3::Y * 0.1;
            g.part(Metal).slab(first + up, last + up, 0.9, 0.1, rgba(mul(GALV, 0.8)));
            g.lod(Lod::Mid, |g| {
                let across = (last - first).cross(Vec3::Y).normalize_or_zero() * 0.45;
                for s in [-1.0f32, 1.0] {
                    g.part(Metal).beam(first + across * s + Vec3::Y * 1.1, last + across * s + Vec3::Y * 1.1, 0.04, rgba(YELLOW));
                }
            });
        }
    }
}

/// A loading bay on `face` at `t`: a dock shelter (dark frame round the
/// door), black bumpers, a yellow leveller lip, a lamp over it and two
/// bollards; the roller door itself is the caller's.
pub(super) fn loading_bay(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, w: f32, h: f32) {
    let f = &c.frame;
    for s in [-1.0f32, 1.0] {
        face.bx(g, f, Tarp, t + s * (w * 0.5 + 0.25), h * 0.5 + 0.43, 0.33, Vec3::new(0.5, h + 0.74, 0.6), BLACK);
    }
    face.bx(g, f, Tarp, t, h + 0.6, 0.33, Vec3::new(w + 0.98, 0.5, 0.6), BLACK);
    g.lod(Lod::Near, |g| {
        for s in [-1.0f32, 1.0] {
            face.bx(g, f, Matte, t + s * (w * 0.5 - 0.3), 1.45, 0.21, Vec3::new(0.3, 0.45, 0.3), BLACK);
            let p = face.at(t + s * (w * 0.5 + 0.9), 1.6);
            if clear(c, p, 0.3) {
                let pw = f.to_world(p.x, p.y);
                g.part(Metal).cylinder(pw, 0.14, 0.14, 0.0, 1.0, 8, rgba(YELLOW));
            }
        }
        face.bx(g, f, Metal, t, 1.33, 0.42, Vec3::new(w - 0.6, 0.06, 0.7), YELLOW);
    });
    let from = g.get(Glow).colors.len();
    face.bx(g, f, Glow, t, h + 1.2, 0.35, Vec3::new(0.5, 0.15, 0.3), [2.4, 2.0, 1.4]);
    mark_glow(g, from, NIGHT_MARK);
}

/// A tank on four legs at `p` (lot-local) with a coned bottom, a top
/// manhole and a ladder, `h` tall from its base at `y0`.
pub(super) fn tank_on_legs(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, y0: f32, h: f32, color: [f32; 3]) -> bool {
    let f = &c.frame;
    if !clear(c, p, r + 0.3) {
        return false;
    }
    let w = f.to_world(p.x, p.y);
    tank_vertical(g, f, p, r, y0, h, Metal, color);
    g.part(Metal).cylinder_capped(w, r * 0.98, 0.2, y0 - r * 0.8, y0, 12, true, false, rgba(mul(color, 0.85)));
    g.part(Metal).cylinder_capped(w, r, r * 0.3, y0 + h, y0 + h + r * 0.3, 12, false, true, rgba(mul(color, 0.95)));
    for (du, dv) in [(1.0f32, 1.0f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        f.bx(g, Metal, p.x + du * r * 0.68, y0 * 0.5, p.y + dv * r * 0.68, Vec3::new(0.16, y0, 0.16), mul(GALV, 0.8));
    }
    true
}

/// A pipe bridge from `a` to `b` (world, at their heights) with a drop at
/// each end.
pub(super) fn pipe_bridge(g: &mut Geometry, a: Vec3, b: Vec3, color: [f32; 3]) {
    g.lod(Lod::Mid, |g| {
        for (k, off) in [(0, 0.0f32), (1, 0.35)] {
            let o = Vec3::Y * off;
            let col = if k == 0 { color } else { mul(color, 0.8) };
            g.part(Metal).tube_capped(a + o, b + o, 0.12, 6, true, true, rgba(col));
        }
    });
}

/// A pack of sawn boards at `p` (lot-local), `len` long along `angle`:
/// layers of boards with sticks between, two straps.
pub(super) fn board_pack(g: &mut Geometry, c: &Ctx, p: Vec2, len: f32, layers: i32, wood: [f32; 3]) {
    let f = &c.frame;
    if !clear(c, p, len * 0.5 + 0.3) {
        return;
    }
    let w = 1.1;
    for k in 0..layers {
        let y = 0.2 + k as f32 * 0.3;
        f.bx(g, Wood, p.x, y + 0.11, p.y, Vec3::new(len, 0.22, w), mul(wood, 1.0 - 0.04 * (k % 2) as f32));
        if k + 1 < layers {
            g.lod(Lod::Near, |g| {
                for s in 0..4 {
                    let u = p.x - len * 0.4 + s as f32 * len * 0.8 / 3.0;
                    f.bx(g, Wood, u, y + 0.255, p.y, Vec3::new(0.06, 0.07, w + 0.06), mul(wood, 0.55));
                }
            });
        }
    }
    f.bx(g, Wood, p.x, 0.07, p.y, Vec3::new(len * 0.9, 0.14, w * 0.8), mul(wood, 0.5));
    g.lod(Lod::Near, |g| {
        for s in [-0.3f32, 0.3] {
            f.bx(g, Matte, p.x + s * len, 0.2 + layers as f32 * 0.15, p.y, Vec3::new(0.04, layers as f32 * 0.3 + 0.04, w + 0.04), [0.1, 0.25, 0.6]);
        }
    });
}

/// A log loader at `p`: tracks, a cab, a boom raised and a grapple.
pub(super) fn log_loader(g: &mut Geometry, c: &Ctx, p: Vec2, angle: f32) {
    let f = &c.frame;
    let dir = Vec2::from_angle(angle);
    if !clear(c, p, 3.0) || !clear(c, p + dir * 6.0, 2.8) {
        return;
    }
    let yel = [0.86, 0.62, 0.06];
    f.bx_yaw(g, Metal, p.x, 0.5, p.y, Vec3::new(3.6, 1.0, 2.8), BLACK, angle);
    f.bx_yaw(g, Metal, p.x, 1.6, p.y, Vec3::new(2.8, 1.2, 2.4), yel, angle);
    let cab = p + dir * 0.6 + dir.perp() * 0.6;
    f.bx_yaw(g, Metal, cab.x, 2.95, cab.y, Vec3::new(1.2, 1.5, 1.1), yel, angle);
    let glass = cab + dir * 0.63;
    f.bx_yaw(g, Glass, glass.x, 3.15, glass.y, Vec3::new(0.04, 0.7, 0.9), [0.12, 0.16, 0.2], angle);
    let a = f.at(p.x - dir.x * 0.2, 2.4, p.y - dir.y * 0.2);
    let knee = f.at(p.x + dir.x * 3.5, 6.5, p.y + dir.y * 3.5);
    let tip = f.at(p.x + dir.x * 6.0, 3.0, p.y + dir.y * 6.0);
    g.part(Metal).beam(a, knee, 0.4, rgba(yel));
    g.part(Metal).beam(knee, tip, 0.3, rgba(yel));
    // The grapple: two curved tines, closed on a log.
    g.part(Metal).beam(tip, tip - Vec3::Y * 1.0, 0.18, rgba(BLACK));
    g.part(Wood).tube_capped(tip - Vec3::Y * 1.4 - Vec3::new(dir.perp().x, 0.0, dir.perp().y) * 2.5, tip - Vec3::Y * 1.4 + Vec3::new(dir.perp().x, 0.0, dir.perp().y) * 2.5, 0.3, 7, true, true, rgba([0.3, 0.21, 0.13]));
}

/// A drum of `r` lying at `p` along `angle` (a debarker, a mixer drum).
pub(super) fn drum(g: &mut Geometry, c: &Ctx, p: Vec2, angle: f32, len: f32, r: f32, y: f32, color: [f32; 3]) {
    let f = &c.frame;
    if !clear(c, p, len * 0.5 + 0.5) {
        return;
    }
    let d = Vec2::from_angle(angle) * (len * 0.5);
    let (a, b) = (f.at(p.x - d.x, y, p.y - d.y), f.at(p.x + d.x, y, p.y + d.y));
    g.part(Metal).tube_capped(a, b, r, 14, true, true, rgba(color));
    for t in [0.15f32, 0.85] {
        let q = a.lerp(b, t);
        let dd = (b - a).normalize() * 0.2;
        g.part(Metal).tube_capped(q - dd, q + dd, r + 0.12, 14, true, true, rgba(mul(color, 0.6)));
        f.bx(g, Concrete, p.x - d.x + 2.0 * d.x * t, (y - r) * 0.5, p.y - d.y + 2.0 * d.y * t, Vec3::new(0.8, y - r, r * 1.6), [0.55, 0.54, 0.5]);
    }
}

/// A rail of clothes on a stand at `p` along `angle`, garments in `cols`.
pub(super) fn clothes_rail(g: &mut Geometry, c: &Ctx, p: Vec2, angle: f32, cols: &[[f32; 3]]) {
    let f = &c.frame;
    if !clear(c, p, 1.0) {
        return;
    }
    let d = Vec2::from_angle(angle);
    let (a, b) = (p - d * 0.8, p + d * 0.8);
    g.part(Metal).beam(f.at(a.x, 1.6, a.y), f.at(b.x, 1.6, b.y), 0.04, rgba(GALV));
    for q in [a, b] {
        g.part(Metal).beam(f.at(q.x, 0.0, q.y), f.at(q.x, 1.6, q.y), 0.04, rgba(GALV));
    }
    for i in 0..6 {
        let q = a.lerp(b, (i as f32 + 0.5) / 6.0);
        f.bx_yaw(g, Tarp, q.x, 1.1, q.y, Vec3::new(0.08, 0.95, 0.55), cols[i % cols.len()], angle);
    }
}

/// A round bale stack: bales of fibre (or rolls of cloth) at `p`.
pub(super) fn bales(g: &mut Geometry, c: &Ctx, p: Vec2, n: i32, col: [f32; 3]) {
    let f = &c.frame;
    for k in 0..n {
        let q = p + Vec2::new((k % 3) as f32 * 1.3, (k / 3) as f32 * 1.3);
        if !clear(c, q, 0.8) {
            continue;
        }
        let tall = 1 + (k % 2);
        for l in 0..tall {
            f.bx(g, Tarp, q.x, 0.55 + l as f32 * 1.05, q.y, Vec3::new(1.15, 1.0, 1.15), mul(col, 1.0 - 0.06 * l as f32));
        }
        g.lod(Lod::Near, |g| {
            for s in [-0.3f32, 0.3] {
                f.bx(g, Matte, q.x + s, 0.55 + (tall - 1) as f32 * 0.52, q.y, Vec3::new(0.03, tall as f32 * 1.05 + 0.03, 1.19), [0.25, 0.25, 0.27]);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::coplanar_tests::clash_list;
    use super::super::sweep_tests::{lot_of, rect};
    use super::super::*;
    use crate::surface::Lod;

    /// [r18-detail] The goods works are dressed (more triangles than the
    /// plain r17 looks, small parts in the detail layers), within budget,
    /// without coplanar faces, on a two-plot and a four-plot lot; the
    /// garment workshop gets its rails and name only when it is one.
    #[test]
    fn goods_works_are_dressed_within_budget() {
        let rules = BuildingRules::default();
        let pal = Palette::default();
        let lots = [("two plots", lot_of(&rect(44.0, 38.0), 0.21, Vec2::new(-80.0, 40.0))), ("four plots", lot_of(&rect(75.0, 65.0), -0.6, Vec2::new(120.0, 260.0)))];
        let styles = [(Style::Brewery, nd_sim::BusinessKind::Brewery), (Style::Distillery, nd_sim::BusinessKind::Distillery), (Style::BottlingPlant, nd_sim::BusinessKind::Bottler), (Style::DrugPlant, nd_sim::BusinessKind::DrugMaker), (Style::CementWorks, nd_sim::BusinessKind::CementWorks), (Style::BatchingPlant, nd_sim::BusinessKind::BatchingPlant), (Style::SawMill, nd_sim::BusinessKind::SawMill), (Style::TextileMill, nd_sim::BusinessKind::TextileMill), (Style::FlattedFactory, nd_sim::BusinessKind::GarmentWorkshop)];
        let mut report = Vec::new();
        for (name, lot) in &lots {
            for (style, kind) in styles {
                let e = Extras { business: Some(kind), ..Extras::default() };
                let g = generate_styled_extras(lot, LandUse::Industrial, 2, Tier::Mid, 0.6, 5, style, &rules, &pal, &e);
                let (tris, base) = (g.triangle_count(), g.base_triangle_count());
                report.push(format!("{style:?} on {name}: {tris} tris ({base} base, {} mid, {} near)", g.detail_triangle_count(Lod::Mid), g.detail_triangle_count(Lod::Near)));
                assert!(tris < 60_000, "{style:?} on {name}: {tris} triangles");
                assert!(tris > base, "{style:?} on {name}: nothing in the detail layers");
                let clashes = clash_list(&g);
                assert!(clashes.is_empty(), "{style:?} on {name}: {} coplanar clashes, e.g. {:?}", clashes.len(), clashes.first().map(|c| c.what.clone()));
            }
            let plain = generate_styled_extras(lot, LandUse::Industrial, 2, Tier::Mid, 0.6, 5, Style::FlattedFactory, &rules, &pal, &Extras::default());
            let garment = generate_styled_extras(lot, LandUse::Industrial, 2, Tier::Mid, 0.6, 5, Style::FlattedFactory, &rules, &pal, &Extras { business: Some(nd_sim::BusinessKind::GarmentWorkshop), ..Extras::default() });
            assert!(garment.triangle_count() > plain.triangle_count() + 100, "{name}: the garment workshop is dressed");
        }
        eprintln!("{}", report.join("\n"));
    }
}
