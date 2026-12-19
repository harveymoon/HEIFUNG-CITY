//! [r25-stories] The district stories' own supertalls (Harvey 2026-12-02:
//! "each district can have 3 supertall building styles with no overlaps").
//! The four first forms (`supertall.rs`: the Art Deco spire, the bundled
//! tubes, the twisting tower and the needle) went to the stories they fit;
//! these are the other seventeen, three to an unlimited story (the story
//! table's `skyline`, `nd_sim::story_defs`). Each is its own silhouette,
//! crown and facade, read from afar:
//! - Empire District: a slab setback tower (a broad slab stepping in at its
//!   narrow ends, a lit name band at the top) and a pencil tower (super
//!   slender, a grid of square windows, dark mechanical floors);
//! - Neo Tokyo Heights: twin glass towers on a sky bridge, and an antenna
//!   tower (a triangle turning into a circle, an observation ring, a long
//!   lattice mast);
//! - Founders' Campus: a diagrid bullet (round, swelling and rounding off at
//!   the top under a steel lattice), and a slant-top tower (its roof cut at
//!   45 degrees and lit);
//! - Afterglow Mile: a ring-stack (a drum with neon halos standing out from
//!   it) and a screen slab (a slab wrapped in great LED screens);
//! - Capsule: a pod tower (white capsules with portholes round a core), a
//!   saucer spire (a waisted white shaft with a saucer on top) and a
//!   bubble stack (white spheres stacked smaller and smaller);
//! - The Walled Quarter: a megastack (blocks piled off-centre, grimy, an
//!   antenna forest on every ledge), a spine cluster (thin towers of
//!   different heights joined by bridges) and a fortress (sheer concrete,
//!   slit windows, dishes and a red sign on the crown);
//! - Lantern Lanes: a pagoda tower (octagonal tiers under upturned eaves,
//!   lanterns at the corners), a lantern tower (a drum of glowing paper
//!   bands between dark timber ones, a gold finial) and gate towers (two
//!   towers joined at the top by a great red lintel).

use super::*;
use crate::buildings::kit::{ball_profile, revolve, Axis};

/// A lofted glass shaft from `base` to `top` along `plan(k)`, `k` 0..1:
/// rows with their trim and lights, the top rows lit all night. Returns the
/// top plan.
#[allow(clippy::too_many_arguments)]
fn glass_loft(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, plan: &dyn Fn(f32) -> Vec<Vec2>, base: f32, top: f32, glass: [f32; 3], band: [f32; 3], neon: [f32; 3], s: crate::surface::Surface) -> Vec<Vec2> {
    let f = &c.frame;
    let at = |y: f32| plan(((y - base) / (top - base).max(1e-3)).clamp(0.0, 1.0));
    let rows = loft_rows(base, top);
    let n = rows.len().max(1);
    let mut prev = plan(0.0);
    for (ri, &(y0, rh)) in rows.iter().enumerate() {
        let next = at(y0 + rh);
        loft_capped(g, f, s, &prev, &next, y0, y0 + rh, ri == 0, ri + 1 == rows.len(), glass);
        lofted_row_trim(g, c, &prev, &next, y0, rh, band);
        lofted_curtain_lights(g, c, rng, &prev, &next, y0, rh);
        if ri + 3 >= n || (ri > 0 && ri % 28 == 0) {
            lofted_lit_row(g, c, &prev, &next, y0, rh, ri as i32, landmark_light(c, neon));
        }
        prev = next;
    }
    aviation_up(g, c, &at, base, top);
    prev
}

/// A circle of `n` points at `p`, radius `r`, turned by `rot`.
fn circle(p: Vec2, r: f32, n: usize, rot: f32) -> Vec<Vec2> {
    ngon(p.x, p.y, r, n, rot)
}

// ── Empire District ─────────────────────────────────────────────────────────

/// A slab setback tower: a broad limestone slab, much wider than deep,
/// stepping in at its narrow ends in five tiers, piers up its long faces,
/// a lit name band under a flat top.
#[allow(clippy::too_many_arguments)]
pub(super) fn slab_setback(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let top = t.height * 0.97;
    let hw = (t.height / 7.0).max(16.0).min(room * 0.95);
    let hd = (hw * 0.32).max(7.0);
    let stone = mix(c.palette.stone, [0.82, 0.78, 0.68], 0.5);
    let gold = mix(neon, [1.0, 0.8, 0.45], 0.7);
    let shares = [0.3f32, 0.5, 0.68, 0.84, 1.0];
    let mut y0 = base;
    let mut plan = rect(seat.x, seat.y, hw, hd);
    for (i, s) in shares.iter().enumerate() {
        let y1 = base + (top - base) * s;
        let k = 1.0 - 0.14 * i as f32;
        plan = rect(seat.x, seat.y, hw * k, hd * (1.0 - 0.03 * i as f32));
        extrude(g, f, Stone, &plan, y0, y1, stone);
        // [r41-shops] Piers between the window strips, a ledge every four
        // floors, the stone's courses.
        piers(g, c, &plan, y0, y1, 3.0, 4, Stone, mul(stone, 1.05));
        solid_grain(g, c, &plan, y0, y1, stone, crate::buildings::facade_kit::Grain::Courses(1.2));
        for face in c.faces(&plan) {
            let n = ((face.len / 3.0) as i32).max(2);
            let step = face.len / n as f32;
            for j in 0..n {
                let tt = -face.len * 0.5 + (j as f32 + 0.5) * step;
                face.decal(g, f, Glass, tt, (y0 + y1) * 0.5, 0.03, step * 0.5, (y1 - y0) - 0.8, mul(c.palette.glass_dark, 1.1));
            }
        }
        lights(g, c, rng, &plan, y0, y1, None);
        cornice(g, c, &plan, y1, 0.6, 0.25, Stone, mul(stone, 0.9));
        y0 = y1;
    }
    aviation_up(g, c, |_| plan.clone(), base, top);
    // The name band under the top: a lit strip on the long faces.
    for face in c.faces(&plan).iter().filter(|fc| fc.len > hd) {
        face.decal(g, f, Glow, 0.0, top - 4.0, 0.06, face.len * 0.7, 2.4, mul(gold, 1.2));
    }
    lit_band(g, c, &plan, top - 3.0 * FH, 2, landmark_light(c, gold));
    aviation(g, c, &plan, top + 0.8);
}

/// A pencil tower: a super-slender square (one to twelve and more), a grid
/// of big square windows in a white frame, two dark mechanical floors every
/// fifty metres or so, a flat top.
#[allow(clippy::too_many_arguments)]
pub(super) fn pencil(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let top = t.height;
    let hw = (t.height / 26.0).clamp(7.0, 16.0).min(room * 0.9);
    let plan = rect(seat.x, seat.y, hw, hw);
    let white = [0.86, 0.86, 0.84];
    extrude(g, f, Concrete, &plan, base, top, white);
    let mut y = base;
    let mut k = 0;
    while y < top - FH {
        let seg_top = (y + 50.0).min(top);
        for face in c.faces(&plan) {
            let n = ((face.len / 4.5) as i32).max(2);
            let step = face.len / n as f32;
            let floors = ((seg_top - y - 2.0 * FH) / FH).floor().max(0.0) as i32;
            for j in 0..n {
                let tt = -face.len * 0.5 + (j as f32 + 0.5) * step;
                face.decal(g, f, Glass, tt, y + (floors as f32 * FH) * 0.5, 0.03, step * 0.78, floors as f32 * FH - 0.6, mul(c.palette.glass_dark, 1.05));
            }
            // The mechanical floors: open, dark.
            face.decal(g, f, Matte, 0.0, seg_top - FH, 0.04, face.len - 0.4, FH * 1.6, [0.05, 0.05, 0.06]);
        }
        lights(g, c, rng, &plan, y, seg_top - 2.0 * FH, None);
        y = seg_top;
        k += 1;
    }
    let _ = k;
    // [r41-shops] The white frame's grid standing proud over the glass:
    // its piers and a beam at every floor.
    piers(g, c, &plan, base, top, 4.5, 1, Concrete, mul(white, 1.03));
    solid_grain(g, c, &plan, base, top, white, crate::buildings::facade_kit::Grain::Panels(4.5, FH));
    lit_band(g, c, &plan, top - 4.0 * FH, 2, landmark_light(c, neon));
    aviation_up(g, c, |_| plan.clone(), base, top);
    aviation(g, c, &plan, top + 0.6);
}

// ── Neo Tokyo Heights ───────────────────────────────────────────────────────

/// Twin glass towers on a sky bridge: two slim rounded towers side by side,
/// a two-storey bridge at 55% of their height, a lit spire on each.
#[allow(clippy::too_many_arguments)]
pub(super) fn sky_twins(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let top = t.height * 0.85;
    let r = (t.height / 22.0).max(7.0).min(room * 0.42);
    let gap = r * 2.6;
    let glass = mix(pick(rng, &c.palette.glass), [0.3, 0.45, 0.6], 0.5);
    let band = mul(c.palette.steel, 1.2);
    let rot = (t.seed % 90) as f32 / 90.0 * PI;
    let d = Vec2::new(rot.cos(), rot.sin());
    let mut tops = Vec::new();
    for s in [-1.0f32, 1.0] {
        let p = seat + d * gap * 0.5 * s;
        let plan = |k: f32| circle(p, r * (1.0 - 0.3 * k * k), 12, 0.0);
        let last = glass_loft(g, c, rng, &plan, base, top, glass, band, neon, Glass);
        glow_outline(g, c, &offset_poly(&last, -0.2), top + 0.5, 1.0, neon);
        mast(g, c, p, (r * 0.18).clamp(0.6, 2.4), top, t.height, neon, true);
        tops.push(p);
    }
    let yb = base + (top - base) * 0.55;
    let a = tops[0] + d * r * 0.8;
    let b = tops[1] - d * r * 0.8;
    sky_bridge(g, c, a, b, yb, 4.5, 7.0);
    let m = (a + b) * 0.5;
    let yaw = d.y.atan2(d.x);
    f.bx_yaw(g, Glow, m.x, yb - 3.8, m.y, Vec3::new(a.distance(b), 0.5, 4.6), mul(neon, 1.2), yaw);
}

/// An antenna tower: a triangle at the foot rounding into a circle as it
/// rises (the plan of a broadcast tower), a glass observation ring with a
/// cyan band, and a long lattice antenna over it.
#[allow(clippy::too_many_arguments)]
pub(super) fn antenna(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let top = t.height * 0.68;
    let r = (t.height / 13.0).max(10.0).min(room * 0.95);
    let glass = mix(pick(rng, &c.palette.glass), [0.55, 0.6, 0.68], 0.4);
    let band = mul(c.palette.steel, 1.3);
    let rot = (t.seed % 120) as f32 / 120.0 * TAU;
    let plan = |k: f32| -> Vec<Vec2> {
        // 12 points: a triangle's corners pulled to a circle as k grows.
        let rr = r * (1.0 - 0.62 * k);
        (0..12)
            .map(|i| {
                let a = rot + i as f32 / 12.0 * TAU;
                let tri = {
                    let sector = (a - rot).rem_euclid(TAU / 3.0) - TAU / 6.0;
                    0.5 / sector.cos().max(0.5)
                };
                let s = tri + (1.0 - tri) * k.min(1.0).powf(0.6);
                seat + Vec2::new(a.cos(), a.sin()) * rr * s
            })
            .collect()
    };
    let last = glass_loft(g, c, rng, &plan, base, top, glass, band, neon, Glass);
    // The observation ring.
    let ring_r = inradius(&last).max(4.0) * 1.9;
    let ring = circle(seat, ring_r, 16, 0.0);
    extrude(g, f, Glass, &ring, top, top + 9.0, mul(glass, 1.3));
    let lit = scale_poly(&ring, 1.01);
    crate::buildings::parts::band(g, f, Glow, &lit, &lit, top + 3.0, top + 6.0, [0.4, 2.2, 2.6]);
    glow_outline(g, c, &offset_poly(&ring, -0.3), top + 9.4, 1.0, neon);
    // The lattice antenna: four legs closing in, braced, then the mast.
    let ytop = t.height - 12.0;
    let leg0 = inradius(&last).max(3.0) * 0.7;
    for i in 0..4 {
        let a = i as f32 / 4.0 * TAU + rot;
        let p0 = seat + Vec2::new(a.cos(), a.sin()) * leg0;
        g.part(Metal).beam(f.at2(p0, top + 9.0), f.at2(seat, ytop), 0.5, rgba(band));
    }
    let mut y = top + 20.0;
    while y < ytop - 10.0 {
        let k = (y - top - 9.0) / (ytop - top - 9.0);
        let rr = leg0 * (1.0 - k);
        g.part(Metal).band(&f.poly3(&circle(seat, rr + 0.3, 4, rot), y - 0.3), &f.poly3(&circle(seat, rr + 0.3, 4, rot), y + 0.3), rgba(band));
        y += 18.0;
    }
    mast(g, c, seat, 1.2, ytop, t.height, neon, true);
}

// ── Founders' Campus ────────────────────────────────────────────────────────

/// A diagrid bullet: a round glass tower that swells a little and then
/// rounds off to a dome, a steel lattice of diagonals laid over it, a lit
/// dome on top.
#[allow(clippy::too_many_arguments)]
pub(super) fn diagrid(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let top = t.height * 0.94;
    let r = (t.height / 11.0).max(12.0).min(room * 0.95);
    let glass = mix(pick(rng, &c.palette.glass), [0.45, 0.6, 0.55], 0.35);
    let band = mul(c.palette.steel, 1.4);
    let prof = |k: f32| -> f32 {
        // Swells to 1.1 at a third of the height, then rounds off.
        let swell = 1.0 + 0.3 * k * (1.0 - k) * 1.2;
        let round = if k > 0.75 { ((1.0 - k) / 0.25).max(0.0).sqrt() } else { 1.0 };
        r * swell * round.max(0.25)
    };
    let plan = |k: f32| circle(seat, prof(k), 16, 0.0);
    let last = glass_loft(g, c, rng, &plan, base, top, glass, band, neon, Glass);
    // The diagrid: helices both ways, a beam between plan points.
    let n = 8;
    let steps = (((top - base) / 16.0) as i32).max(4);
    for dirn in [1i32, -1] {
        for i in 0..n {
            for s in 0..steps {
                let (k0, k1) = (s as f32 / steps as f32, (s + 1) as f32 / steps as f32);
                let a0 = (i as f32 + dirn as f32 * s as f32 * 0.5) / n as f32 * TAU;
                let a1 = (i as f32 + dirn as f32 * (s + 1) as f32 * 0.5) / n as f32 * TAU;
                let p0 = seat + Vec2::new(a0.cos(), a0.sin()) * (prof(k0) + 0.25);
                let p1 = seat + Vec2::new(a1.cos(), a1.sin()) * (prof(k1) + 0.25);
                g.part(Metal).beam(f.at2(p0, base + (top - base) * k0), f.at2(p1, base + (top - base) * k1), 0.45, rgba(band));
            }
        }
    }
    let ax = Axis::vertical(f, seat, top);
    revolve(g.part(Glow), &ax, &[(inradius(&last).max(1.0), 0.0), (inradius(&last) * 0.6, 3.0), (0.0, 5.0)], 16, None, rgba(mul(neon, 0.9)));
    aviation_light_local(g, f, c.palette, seat.x, top + 6.0, seat.y, 1.0);
    mast(g, c, seat, 0.6, top + 5.0, t.height, neon, false);
}

/// A slant-top tower: a square glass tower whose roof is cut at 45 degrees
/// to one side, the slope lit at night, on four tall stilts at the foot.
#[allow(clippy::too_many_arguments)]
pub(super) fn slant_top(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let hw = (t.height / 14.0).max(11.0).min(room * 0.9);
    let slope = hw * 2.0;
    let top = t.height - slope;
    let glass = mix(pick(rng, &c.palette.glass), [0.7, 0.72, 0.74], 0.5);
    let steel = mul(c.palette.steel, 1.25);
    let plan = rect(seat.x, seat.y, hw, hw);
    shaft(g, c, rng, &plan, base, top, Glass, glass, steel, None);
    // Horizontal bands (alternating glass and aluminium): one per floor pair.
    let mut y = base + FH * 2.0;
    while y < top {
        let e = offset_poly(&plan, -0.08);
        crate::buildings::parts::band(g, f, Metal, &e, &e, y - 0.35, y, steel);
        y += FH * 2.0;
    }
    // The wedge: the roof falling from the back edge to the front.
    let (u0, u1, v0, v1) = (seat.x - hw, seat.x + hw, seat.y - hw, seat.y + hw);
    let p = |u: f32, yy: f32, v: f32| f.at(u, yy, v);
    let col = rgba(mul(glass, 1.1));
    let n = (f.dir3(Vec2::new(0.0, -1.0)) * slope + Vec3::Y * (v1 - v0)).normalize();
    g.part(Glass).quad_facing([p(u0, top, v0), p(u1, top, v0), p(u1, t.height, v1), p(u0, t.height, v1)], n, col);
    g.part(Glass).quad_facing([p(u0, top, v1), p(u1, top, v1), p(u1, t.height, v1), p(u0, t.height, v1)], f.dir3(Vec2::new(0.0, 1.0)), col);
    for (u, s) in [(u0, -1.0f32), (u1, 1.0)] {
        g.part(Glass).tri_facing(p(u, top, v0), p(u, top, v1), p(u, t.height, v1), f.dir3(Vec2::new(s, 0.0)), col);
    }
    // The slope lit: bands of light across it.
    for k in 1..6 {
        let a = k as f32 / 6.0;
        let (yy, vv) = (top + slope * a, v0 + (v1 - v0) * a);
        g.part(Glow).beam(p(u0 + 0.6, yy + 0.2, vv), p(u1 - 0.6, yy + 0.2, vv), 0.5, rgba(landmark_light(c, neon)));
    }
    aviation_up(g, c, |_| plan.clone(), base, top);
    aviation_light_local(g, f, c.palette, seat.x, t.height + 0.8, seat.y + hw, 1.5);
}

// ── Afterglow Mile ──────────────────────────────────────────────────────────

/// A ring-stack: a dark glass drum ringed every thirty metres by a broad
/// neon halo standing out from it, a big double halo for a crown.
#[allow(clippy::too_many_arguments)]
pub(super) fn ring_stack(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let top = t.height * 0.9;
    let r = (t.height / 15.0).max(10.0).min(room * 0.8);
    let glass = mix(pick(rng, &c.palette.glass), [0.12, 0.1, 0.16], 0.6);
    let band = mul(c.palette.steel, 0.9);
    let plan = |k: f32| circle(seat, r * (1.0 - 0.15 * k), 16, 0.0);
    glass_loft(g, c, rng, &plan, base, top, glass, band, neon, Glass);
    let warm = [[2.8, 0.4, 0.9], [2.8, 1.2, 0.25], [0.5, 2.0, 2.8]];
    let mut y = base + 30.0;
    let mut i = 0;
    while y < top {
        let k = (y - base) / (top - base);
        let rr = r * (1.0 - 0.15 * k) + 2.2;
        let col = warm[i % 3];
        g.part(Metal).band(&f.poly3(&circle(seat, rr, 16, 0.0), y - 0.4), &f.poly3(&circle(seat, rr, 16, 0.0), y + 0.4), rgba([0.08, 0.08, 0.1]));
        g.part(Glow).band(&f.poly3(&circle(seat, rr + 0.05, 16, 0.0), y - 0.3), &f.poly3(&circle(seat, rr + 0.05, 16, 0.0), y + 0.3), rgba(col));
        y += 30.0;
        i += 1;
    }
    for (k, dy) in [(1.0f32, 4.0f32), (0.75, 10.0)] {
        let rr = r * 0.85 * k + 3.0;
        g.part(Glow).band(&f.poly3(&circle(seat, rr, 20, 0.0), top + dy - 0.8), &f.poly3(&circle(seat, rr, 20, 0.0), top + dy + 0.8), rgba(mul(neon, 1.3)));
        for p in circle(seat, rr, 8, 0.0) {
            f.bx(g, Metal, p.x, top + dy * 0.5, p.y, Vec3::new(0.4, dy, 0.4), band);
        }
    }
    mast(g, c, seat, (r * 0.08).clamp(0.6, 2.0), top + 10.0, t.height, neon, true);
}

/// A screen slab: a dark slab whose faces carry great LED screens in bands
/// up its height, each its own colour, a billboard crown.
#[allow(clippy::too_many_arguments)]
pub(super) fn screen_slab(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let top = t.height * 0.95;
    let hw = (t.height / 10.0).max(14.0).min(room * 0.92);
    let hd = hw * 0.55;
    let plan = rect(seat.x, seat.y, hw, hd);
    shaft(g, c, rng, &plan, base, top, Glass, [0.08, 0.08, 0.1], [0.15, 0.15, 0.18], None);
    let cols = [[2.8, 0.3, 1.6], [0.3, 2.4, 2.8], [2.6, 2.4, 0.3], [2.8, 0.5, 0.4], [1.4, 0.4, 2.8]];
    let mut y = base + 18.0;
    let mut i = (t.seed % 5) as usize;
    while y + 24.0 < top {
        for (fi, face) in c.faces(&plan).iter().enumerate() {
            let col = mul(cols[(i + fi) % 5], 0.75);
            let w = face.len * 0.82;
            face.bx(g, f, Matte, 0.0, y + 9.0, 0.3, Vec3::new(w + 1.0, 19.0, 0.5), [0.04, 0.04, 0.05]);
            face.decal(g, f, Glow, 0.0, y + 9.0, 0.6, w, 17.0, col);
        }
        y += 46.0;
        i += 1;
    }
    // The crown: a billboard frame on the roof.
    for face in c.faces(&plan).iter().filter(|fc| fc.len > hd) {
        face.bx(g, f, Metal, 0.0, top + 7.0, -1.0, Vec3::new(face.len * 0.9, 13.0, 0.6), [0.1, 0.1, 0.12]);
        face.decal(g, f, Glow, 0.0, top + 7.0, -0.65, face.len * 0.84, 11.0, mul(neon, 1.1));
    }
    aviation(g, c, &plan, top + 14.0);
    aviation_up(g, c, |_| plan.clone(), base, top);
}

// ── Capsule ─────────────────────────────────────────────────────────────────

/// A pod tower: a white core with white capsule pods stacked round it, each
/// pod with a round window, some lit.
#[allow(clippy::too_many_arguments)]
pub(super) fn pod_tower(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let top = t.height * 0.95;
    let core_r = (t.height / 30.0).max(5.0).min(room * 0.4);
    let white = [0.92, 0.91, 0.88];
    let core = circle(seat, core_r, 12, 0.0);
    extrude(g, f, Concrete, &core, base, top, white);
    lights(g, c, rng, &core, base, top, None);
    solid_grain(g, c, &core, base, top, white, crate::buildings::facade_kit::Grain::Panels(3.0, FH * 2.0));
    let pod = (core_r * 0.55).clamp(2.6, 5.0);
    let mut y = base + 2.0;
    let mut row = 0;
    while y + pod < top {
        let n = 8;
        for i in 0..n {
            let h = nd_sim::hash::mix(t.seed, (row * 16 + i) as u64);
            if h % 7 == 0 {
                continue;
            }
            let a = (i as f32 + if row % 2 == 0 { 0.0 } else { 0.5 }) / n as f32 * TAU;
            let d = Vec2::new(a.cos(), a.sin());
            let p = seat + d * (core_r + pod * 0.55);
            let yaw = d.y.atan2(d.x);
            f.bx_yaw(g, Concrete, p.x, y + pod * 0.5, p.y, Vec3::new(pod * 1.1, pod * 0.95, pod * 0.95), mul(white, 0.97 - (h % 5) as f32 * 0.02), yaw);
            // The round window, lit or dark.
            let wp = p + d * (pod * 0.56);
            let lit = (h >> 8) % 3 != 0;
            let col = if lit { mul(c.palette.window_warm, 1.2) } else { mul(c.palette.glass_dark, 1.0) };
            let ax = Axis { origin: f.at2(wp, y + pod * 0.5), dir: f.dir3(d), b1: Vec3::Y, b2: f.dir3(Vec2::new(-d.y, d.x)) };
            revolve(g.part(if lit { Glow } else { Glass }), &ax, &[(pod * 0.3, 0.0), (0.0, 0.01)], 10, None, rgba(col));
        }
        y += pod;
        row += 1;
    }
    aviation_up(g, c, |_| core.clone(), base, top);
    // A cap: a white dome with a coloured stripe and a mast.
    let ax = Axis::vertical(f, seat, top);
    revolve(g.part(Concrete), &ax, &crate::buildings::kit::dome_profile(core_r + pod, 0.0, core_r * 0.8, 6), 16, None, rgba(white));
    g.part(Glow).band(&f.poly3(&circle(seat, core_r + pod + 0.1, 16, 0.0), top + 0.3), &f.poly3(&circle(seat, core_r + pod + 0.1, 16, 0.0), top + 1.1), rgba(mul(neon, 0.9)));
    mast(g, c, seat, 0.8, top + core_r * 0.7, t.height, neon, false);
}

/// A saucer spire: a white shaft pinched at the waist rising to a broad
/// saucer, a glowing rim round it, a needle over it.
#[allow(clippy::too_many_arguments)]
pub(super) fn saucer_spire(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let top = t.height * 0.78;
    let r = (t.height / 22.0).max(7.0).min(room * 0.5);
    let white = [0.93, 0.92, 0.9];
    let plan = |k: f32| {
        let waist = 1.0 - 0.45 * (std::f32::consts::PI * k).sin() + 0.1 * k;
        circle(seat, r * waist, 12, 0.0)
    };
    glass_loft(g, c, rng, &plan, base, top, white, mul(white, 0.85), neon, Concrete);
    // The saucer.
    let sr = (r * 3.2).min(room * 1.6).max(r * 2.0);
    let ax = Axis::vertical(f, seat, top);
    revolve(g.part(Concrete), &ax, &[(r * 0.6, -2.0), (sr * 0.8, 2.0), (sr, 4.5), (sr * 0.85, 7.5), (sr * 0.35, 10.0), (0.0, 11.0)], 24, None, rgba(white));
    g.part(Glow).band(&f.poly3(&circle(seat, sr + 0.05, 24, 0.0), top + 4.0), &f.poly3(&circle(seat, sr + 0.05, 24, 0.0), top + 5.0), rgba(mul(neon, 1.2)));
    // Its windows: a ring of light under the rim.
    let wr = sr * 0.88;
    g.part(Glow).band(&f.poly3(&circle(seat, wr, 24, 0.0), top + 2.6), &f.poly3(&circle(seat, sr * 0.95, 24, 0.0), top + 3.6), rgba(mul(c.palette.window_warm, 1.1)));
    mast(g, c, seat, 1.0, top + 11.0, t.height, neon, true);
    aviation(g, c, &circle(seat, sr, 4, 0.0), top + 5.0);
}

/// A bubble stack: white spheres one on another, each smaller, a lit ring
/// of portholes round each, a glowing pearl on top.
#[allow(clippy::too_many_arguments)]
pub(super) fn bubble_stack(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let white = [0.94, 0.93, 0.91];
    let r0 = (t.height / 12.0).max(10.0).min(room * 0.95);
    // Spheres shrinking by 0.86 each, overlapping a little, to the top.
    let mut radii = Vec::new();
    let mut r = r0;
    let mut total = 0.0;
    while total < (t.height - base) * 0.93 && radii.len() < 24 {
        radii.push(r);
        total += r * 1.7;
        r = (r * 0.88).max(4.0);
    }
    let scale = ((t.height - base) * 0.93 / total.max(1.0)).min(1.4);
    let mut y = base;
    for (i, rr) in radii.iter().enumerate() {
        let rr = rr * scale.sqrt();
        let h = rr * 1.7 * scale;
        let cy = y + h * 0.5;
        let ax = Axis::vertical(f, seat, 0.0);
        revolve(g.part(Concrete), &ax, &ball_profile(rr, h * 0.56, cy, 10), 20, None, rgba(mul(white, 1.0 - 0.015 * i as f32)));
        // The lit ring round its waist.
        let lit = if rng.random_bool(0.85) { mul(c.palette.window_warm, 1.15) } else { mul(neon, 0.8) };
        g.part(Glow).band(&f.poly3(&circle(seat, rr + 0.08, 20, 0.0), cy - 0.6), &f.poly3(&circle(seat, rr + 0.08, 20, 0.0), cy + 0.6), rgba(lit));
        aviation(g, c, &circle(seat, rr, 4, 0.3 * i as f32), cy);
        y += h * 0.88;
    }
    let ax = Axis::vertical(f, seat, 0.0);
    revolve(g.part(Glow), &ax, &ball_profile(2.2, 2.2, y + 2.0, 6), 12, None, rgba(mul(neon, 1.3)));
    // A slim mast from the pearl to the tower's height.
    mast(g, c, seat, 0.5, y + 4.0, t.height.max(y + 8.0), neon, false);
}

// ── The Walled Quarter ──────────────────────────────────────────────────────

/// A megastack: blocks piled off-centre, each a little narrower, in grimy
/// concrete with dense small windows, an antenna forest and water tanks on
/// every ledge, a lit sign on the top block.
#[allow(clippy::too_many_arguments)]
pub(super) fn megastack(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let hw0 = (t.height / 9.0).max(14.0).min(room * 0.9);
    let mut y = base;
    let mut hw = hw0;
    let mut hd = hw0 * 0.8;
    let mut i = 0u64;
    let mut last = rect(seat.x, seat.y, hw, hd);
    while y < t.height * 0.95 - 8.0 {
        let h = (20.0 + 25.0 * nd_sim::towers::unit(nd_sim::hash::mix(t.seed, i))).min(t.height * 0.95 - y);
        let off = Vec2::new(nd_sim::towers::unit(nd_sim::hash::mix(t.seed, i + 100)) - 0.5, nd_sim::towers::unit(nd_sim::hash::mix(t.seed, i + 200)) - 0.5) * hw * 0.35;
        let p = seat + off * (i > 0) as i32 as f32;
        let plan = rect(p.x, p.y, hw, hd);
        let grey = mul([0.5, 0.49, 0.46], 0.8 + 0.25 * nd_sim::towers::unit(nd_sim::hash::mix(t.seed, i + 300)));
        extrude(g, f, Concrete, &plan, y, y + h, grey);
        lights(g, c, rng, &plan, y, y + h, None);
        // [r41-shops] Grime and patched panels, a slab ledge every 3 floors.
        solid_grain(g, c, &plan, y, y + h, grey, crate::buildings::facade_kit::Grain::Panels(2.4, FH));
        piers(g, c, &plan, y, y + h, 0.0, 3, Concrete, mul(grey, 0.92));
        antenna_forest(g, c, rng, &offset_poly(&plan, 1.0), y + h, 0.4);
        y += h;
        hw = (hw * 0.9).max(7.0);
        hd = (hd * 0.9).max(6.0);
        last = plan;
        i += 1;
    }
    // A lit hand-painted board on the top block.
    if let Some(face) = c.faces(&last).first() {
        face.decal(g, f, Glow, 0.0, y - 6.0, 0.08, face.len * 0.6, 5.0, mul(neon, 1.1));
    }
    aviation(g, c, &last, y + 0.6);
    mast(g, c, (last[0] + last[2]) * 0.5, 1.0, y, t.height, neon, false);
}

/// A spine cluster: four to six thin square towers of different heights
/// standing close, joined by enclosed bridges every forty metres.
#[allow(clippy::too_many_arguments)]
pub(super) fn spine_cluster(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let s = (t.height / 30.0).clamp(4.5, 9.0).min(room * 0.3);
    let n = 4 + (t.seed % 3) as usize;
    let mut spots: Vec<(Vec2, f32)> = Vec::new();
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU + (t.seed % 10) as f32 * 0.1;
        let rr = if i == 0 { 0.0 } else { s * 2.4 };
        let p = seat + Vec2::new(a.cos(), a.sin()) * rr;
        let h = if i == 0 { t.height } else { base + (t.height - base) * (0.5 + 0.45 * nd_sim::towers::unit(nd_sim::hash::mix(t.seed, i as u64))) };
        spots.push((p, h));
    }
    for (i, (p, h)) in spots.iter().enumerate() {
        let plan = rect(p.x, p.y, s, s);
        let grey = mul([0.55, 0.53, 0.5], 0.85 + 0.05 * i as f32);
        let top = if i == 0 { h - 25.0 } else { *h };
        extrude(g, f, Concrete, &plan, base, top, grey);
        lights(g, c, rng, &plan, base, top, None);
        solid_grain(g, c, &plan, base, top, grey, crate::buildings::facade_kit::Grain::Panels(3.0, FH * 2.0));
        piers(g, c, &plan, base, top, 0.0, 4, Concrete, mul(grey, 0.94));
        antenna_forest(g, c, rng, &plan, top, 0.6);
        aviation(g, c, &plan, top + 0.5);
        if i == 0 {
            mast(g, c, *p, 1.0, top, *h, neon, true);
        }
    }
    // Bridges from the centre spine to each, every forty metres they share.
    for (p, h) in spots.iter().skip(1) {
        let mut y = base + 40.0;
        while y < h - 10.0 {
            let a = seat + (*p - seat).normalize_or_zero() * s;
            let b = *p - (*p - seat).normalize_or_zero() * s;
            sky_bridge(g, c, a, b, y, 2.6, 3.2);
            y += 40.0;
        }
    }
}

/// A fortress: a broad square of sheer concrete with slit windows, its top
/// a crown of dishes and masts, a red lit sign on one face.
#[allow(clippy::too_many_arguments)]
pub(super) fn fortress(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let top = t.height * 0.9;
    let hw = (t.height / 9.0).max(15.0).min(room * 0.92);
    let plan = rect(seat.x, seat.y, hw, hw);
    let grey = [0.42, 0.41, 0.39];
    extrude(g, f, Concrete, &plan, base, top, grey);
    // [r41-shops] Buttress ribs between the slits' columns, a ledge every
    // ten metres (their rows), the concrete's lifts and streaks.
    solid_grain(g, c, &plan, base, top, grey, crate::buildings::facade_kit::Grain::Panels(4.4, 2.5));
    piers(g, c, &plan, base, top, 4.4, 0, Concrete, mul(grey, 1.06));
    // Slit windows: thin vertical lit strips.
    for face in c.faces(&plan) {
        let n = ((face.len / 2.2) as i32).max(3);
        let step = face.len / n as f32;
        let mut y = base + 6.0;
        while y + 10.0 < top {
            for j in 0..n {
                if (j as u64 + (y as u64 / 10)) % 3 == 0 {
                    continue;
                }
                let tt = -face.len * 0.5 + (j as f32 + 0.5) * step;
                let lit = rng.random_bool(0.5);
                face.decal(g, f, if lit { Glow } else { Glass }, tt, y + 4.0, 0.04, 0.35, 7.5, if lit { mul(c.palette.window_cold, 0.8) } else { c.palette.glass_dark });
            }
            y += 10.0;
        }
    }
    // Corner turrets a little taller.
    for p in &plan {
        let tp = rect(p.x - (p.x - seat.x).signum() * 2.0, p.y - (p.y - seat.y).signum() * 2.0, 2.5, 2.5);
        extrude(g, f, Concrete, &tp, top, top + 6.0, mul(grey, 0.9));
    }
    antenna_forest(g, c, rng, &offset_poly(&plan, 2.0), top, 1.0);
    if let Some(face) = c.faces(&plan).first() {
        face.decal(g, f, Glow, 0.0, top - 10.0, 0.06, face.len * 0.5, 8.0, [2.8, 0.25, 0.2]);
    }
    aviation(g, c, &plan, top + 6.5);
    mast(g, c, seat, 1.4, top, t.height, neon, false);
}

// ── Lantern Lanes ───────────────────────────────────────────────────────────

/// Upturned eaves round a polygon at `y`: a broad roof slab and its corners
/// lifted, with a red lantern hung at each corner.
fn eaves(g: &mut Geometry, c: &Ctx, plan: &[Vec2], y: f32, out: f32, roof: [f32; 3]) {
    let f = &c.frame;
    let wide = offset_poly(plan, -out);
    if wide.len() < 3 {
        return;
    }
    crate::buildings::parts::loft(g, f, Panel, &wide, &offset_poly(plan, out * 0.2), y, y + 1.6, roof);
    let centre = plan.iter().copied().sum::<Vec2>() / plan.len() as f32;
    for p in &wide {
        let d = (*p - centre).normalize_or_zero();
        g.part(Panel).beam(f.at2(*p - d * 1.5, y + 0.2), f.at2(*p + d * 0.8, y + 1.4), 0.5, rgba(roof));
        let l = *p + d * 0.2;
        let from = g.get(Glow).colors.len();
        g.part(Glow).cylinder_capped(f.to_world(l.x, l.y), 0.45, 0.45, y - 1.6, y - 0.6, 8, true, true, rgba([2.6, 0.45, 0.2]));
        mark_glow(g, from, NIGHT_MARK);
    }
}

/// A pagoda tower: octagonal tiers each a little narrower, red columns and
/// dark glass, an upturned eave over every tier with lanterns at its
/// corners, a gold finial.
#[allow(clippy::too_many_arguments)]
pub(super) fn pagoda(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let top = t.height * 0.9;
    let r0 = (t.height / 13.0).max(10.0).min(room * 0.9);
    let tiers = ((top - base) / 28.0).round().clamp(5.0, 16.0) as i32;
    let th = (top - base) / tiers as f32;
    let red = [0.5, 0.08, 0.06];
    let roof = [0.12, 0.2, 0.16];
    let mut plan = circle(seat, r0, 8, PI / 8.0);
    for i in 0..tiers {
        let y0 = base + i as f32 * th;
        let r = r0 * (1.0 - 0.45 * i as f32 / tiers as f32);
        plan = circle(seat, r, 8, PI / 8.0);
        extrude(g, f, Glass, &plan, y0, y0 + th - 1.6, mul(c.palette.glass_dark, 1.1));
        lights(g, c, rng, &plan, y0, y0 + th - 1.6, None);
        for p in &plan {
            f.bx(g, Plaster, p.x, y0 + (th - 1.6) * 0.5, p.y, Vec3::new(0.9, th - 1.6, 0.9), red);
        }
        eaves(g, c, &plan, y0 + th - 1.6, (r * 0.22).clamp(1.5, 4.0), roof);
    }
    let gold = [2.0, 1.4, 0.4];
    let ax = Axis::vertical(f, seat, top);
    revolve(g.part(Metal), &ax, &[(2.0, 0.0), (1.2, 4.0), (0.6, 8.0), (0.0, 12.0)], 8, None, rgba([0.7, 0.55, 0.2]));
    aviation(g, c, &plan, top + 0.5);
    mast(g, c, seat, 0.5, top + 12.0, t.height, gold, false);
    let _ = neon;
}

/// A lantern tower: a drum of glowing paper bands in red and amber between
/// dark timber bands, wider at the top like a lantern, a gold finial.
#[allow(clippy::too_many_arguments)]
pub(super) fn lantern_tower(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let top = t.height * 0.92;
    let r = (t.height / 14.0).max(10.0).min(room * 0.85);
    let wood = [0.16, 0.08, 0.05];
    let paper = [[2.4, 0.5, 0.22], [2.4, 1.2, 0.35]];
    let prof = |k: f32| r * (0.85 + 0.25 * (PI * k).sin());
    let band_h = 12.0;
    let mut y = base;
    let mut i = 0;
    while y < top - 1.0 {
        let y1 = (y + band_h).min(top);
        let (k0, k1) = ((y - base) / (top - base), (y1 - base) / (top - base));
        let a = circle(seat, prof(k0), 16, 0.0);
        let b = circle(seat, prof(k1), 16, 0.0);
        loft(g, f, Panel, &a, &b, y, y1, wood);
        // The paper band: glowing, a little inside the timber ribs.
        let a2 = circle(seat, prof(k0) + 0.1, 16, 0.0);
        let b2 = circle(seat, prof(k1) + 0.1, 16, 0.0);
        let from = g.get(Glow).colors.len();
        g.part(Glow).band(&f.poly3(&a2, y + 1.2), &f.poly3(&b2, y1 - 1.2), rgba(mul(paper[i % 2], 0.75)));
        mark_glow(g, from, NIGHT_MARK);
        for p in a.iter().step_by(2) {
            f.bx(g, Panel, p.x, (y + y1) * 0.5, p.y, Vec3::new(0.5, y1 - y, 0.5), wood);
        }
        y = y1;
        i += 1;
    }
    lights(g, c, rng, &circle(seat, prof(0.0) * 0.98, 16, 0.0), base, base + 12.0, None);
    // The cap and the gold finial with a tassel of light.
    let ax = Axis::vertical(f, seat, top);
    revolve(g.part(Panel), &ax, &crate::buildings::kit::dome_profile(prof(1.0) + 0.5, 0.0, r * 0.5, 5), 16, None, rgba(wood));
    revolve(g.part(Metal), &ax, &[(1.5, r * 0.45), (0.8, r * 0.45 + 6.0), (0.0, r * 0.45 + 10.0)], 8, None, rgba([0.75, 0.58, 0.2]));
    aviation(g, c, &circle(seat, prof(1.0), 4, 0.0), top - 1.0);
    mast(g, c, seat, 0.4, top + r * 0.45 + 10.0, t.height, neon, false);
}

/// Gate towers: two square towers joined at the top by a great red lintel
/// with upturned ends (a gate to the city), a lit name board under it.
#[allow(clippy::too_many_arguments)]
pub(super) fn gate_towers(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, t: &Tower, seat: Vec2, room: f32, base: f32, neon: [f32; 3]) {
    let f = &c.frame;
    let top = t.height * 0.88;
    let s = (t.height / 26.0).max(6.0).min(room * 0.35);
    let gap = s * 3.6;
    let rot = (t.seed % 90) as f32 / 90.0 * PI;
    let d = Vec2::new(rot.cos(), rot.sin());
    let glass = mix(pick(rng, &c.palette.glass), [0.35, 0.3, 0.28], 0.4);
    let red = [0.62, 0.07, 0.05];
    let mut tops = Vec::new();
    for sd in [-1.0f32, 1.0] {
        let p = seat + d * gap * 0.5 * sd;
        let plan = rect_yaw(p, s, s, rot);
        shaft(g, c, rng, &plan, base, top, Glass, glass, mul(c.palette.steel, 1.1), None);
        aviation_up(g, c, |_| plan.clone(), base, top);
        tops.push(p);
    }
    // The lintel: a red beam over both, its ends turned up, a second under it.
    let len = gap + s * 3.4;
    let m = (tops[0] + tops[1]) * 0.5;
    let yaw = d.y.atan2(d.x);
    f.bx_yaw(g, Plaster, m.x, top + 4.0, m.y, Vec3::new(len, 3.0, s * 2.4), red, yaw);
    f.bx_yaw(g, Plaster, m.x, top - 6.0, m.y, Vec3::new(gap + s * 2.0, 2.0, s * 1.6), red, yaw);
    for sd in [-1.0f32, 1.0] {
        let e = m + d * (len * 0.5 - 1.5) * sd;
        g.part(Plaster).beam(f.at2(e - d * 2.0 * sd, top + 5.5), f.at2(e + d * 1.5 * sd, top + 8.5), 1.6, rgba(red));
    }
    let from = g.get(Glow).colors.len();
    f.bx_yaw(g, Glow, m.x, top - 1.5, m.y, Vec3::new(gap * 0.6, 5.0, 0.4), [2.6, 1.6, 0.4], yaw);
    mark_glow(g, from, super::NEON_MARK);
    for p in tops {
        mast(g, c, p, 0.6, top + 5.5, t.height, neon, true);
    }
}

/// A rectangle `hw` by `hd` round `p`, turned by `yaw`.
fn rect_yaw(p: Vec2, hw: f32, hd: f32, yaw: f32) -> Vec<Vec2> {
    let (s, cs) = yaw.sin_cos();
    [(-hw, -hd), (hw, -hd), (hw, hd), (-hw, hd)].iter().map(|(x, y)| p + Vec2::new(x * cs - y * s, x * s + y * cs)).collect()
}
