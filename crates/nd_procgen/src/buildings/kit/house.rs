//! [r36-houses] The house kit: the parts every pitched-roof house is built
//! from, at real scale, in one place. Harvey (2026-12-09), showing a
//! Cities: Skylines II suburb: "How come we can't get this sort of
//! fidelity?". Our houses were boxes under prisms; a real house reads by its
//! roof overhang, fascia and soffit, gutters and downpipes, ridge tiles, a
//! chimney with a cap and flashing, a porch on posts with steps, windows
//! with frames, sills, glazing bars and shutters, a door in its surround,
//! the foundation it stands on and painted corner boards. Each is drawn
//! here once; the house styles (`garden`, `estates`, `rural`, the terraces)
//! choose sizes, kinds and colours.
//!
//! Level of detail follows `docs/rendering_detail.md`: what makes the
//! silhouette (roof planes with their fascia and soffit, porches, chimney
//! stacks, steps, panes and frames) is in the base mesh; gutters, ridge
//! caps, sills, shutters, surrounds, rails and corner boards are `Lod::Mid`;
//! glazing bars, reveals, door panels, balusters and chimney pots are
//! `Lod::Near`.
//!
//! Surfaces are the caller's (r36-tex owns the choice of cover, wall and
//! trim materials); trim defaults to [`TRIM_S`].

use super::super::parts::*;
use super::super::{Ctx, Face, Frame};
use super::dress::{dirt_band, roof_solar, sill_streak, soil_vent, spot01, wall_services};
use crate::surface::{Geometry, Gutter, Lod, Surface, Surface::*};
use glam::{Vec2, Vec3};
use rand::Rng;

/// Painted wood trim: fascias, soffits, barge boards, casings, posts.
pub(crate) const TRIM_S: Surface = Trim;
/// Gutters and downpipes (dark painted metal or PVC).
pub(crate) const GUTTER_C: [f32; 3] = [0.17, 0.17, 0.18];
/// Lead flashing.
const LEAD: [f32; 3] = [0.30, 0.31, 0.33];
/// A roof's thickness (deck, rafters and covering) at its edges.
const ROOF_T: f32 = 0.16;
/// A fascia board's depth below the roof's edge.
const FASCIA: f32 = 0.2;
/// Shutters stand between the frame (0.03) and the pane (0.05).
const SHUTTER_D: f32 = 0.0415;

// ── the roof ─────────────────────────────────────────────────────────────────

/// A rectangle for a roof: its centre (lot-local), the ridge's direction
/// `ax` (unit), half its length `l` along the ridge and half its span `s`
/// across it. `b` coordinates run across (positive on `ax.perp()`'s side).
#[derive(Clone, Copy, Debug)]
pub(crate) struct RoofSpan {
    pub cen: Vec2,
    pub ax: Vec2,
    pub l: f32,
    pub s: f32,
}

impl RoofSpan {
    /// The rectangle `r` with its ridge along `u` (`along_u`) or `v`.
    pub fn of(r: &super::R, along_u: bool) -> RoofSpan {
        if along_u {
            RoofSpan { cen: r.c(), ax: Vec2::X, l: r.w() * 0.5, s: r.d() * 0.5 }
        } else {
            RoofSpan { cen: r.c(), ax: Vec2::Y, l: r.d() * 0.5, s: r.w() * 0.5 }
        }
    }
    /// Lot-local point `a` along the ridge, `b` across.
    pub fn at(&self, a: f32, b: f32) -> Vec2 {
        self.cen + self.ax * a + self.ax.perp() * b
    }
    fn p(&self, f: &Frame, a: f32, y: f32, b: f32) -> Vec3 {
        f.at2(self.at(a, b), y)
    }
    fn dir(&self, f: &Frame, a: f32, b: f32) -> Vec3 {
        f.dir3(self.ax * a + self.ax.perp() * b)
    }
}

/// Gabled (two slopes over gable ends) or hipped (four slopes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HouseRoof {
    Gable,
    Hip,
}

/// What a roof is made of and how far it overhangs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RoofLook {
    /// The covering (tiles, slates, shingles, sheet).
    pub cover: (Surface, [f32; 3]),
    /// The gable ends (the walls' own surface and colour).
    pub wall: (Surface, [f32; 3]),
    /// Fascia, soffit and barge boards.
    pub trim: [f32; 3],
    /// Eaves overhang past the walls, along the slopes' feet.
    pub eave: f32,
    /// Overhang past the gable ends.
    pub verge: f32,
    /// Gutters along the eaves (and so downpipes, `footing::dress`).
    pub gutters: bool,
}

impl RoofLook {
    pub fn new(cover: (Surface, [f32; 3]), wall: (Surface, [f32; 3]), trim: [f32; 3]) -> Self {
        RoofLook { cover, wall, trim, eave: 0.45, verge: 0.3, gutters: true }
    }
}

/// A pitched roof on the walls of `m`, the eaves at `y` (the walls' top)
/// and the ridge `rise` over them. A gable roof is a pair of slabs with a
/// sloped soffit under the overhang, a fascia board along each eave and a
/// barge board up each verge, the gable triangles in the walls' surface; a
/// hipped roof has four slopes over a boxed eave (a level soffit back to
/// the walls). Ridge and hip caps and the gutters (each recorded for the
/// downpipes) are mid detail. Returns the roof as drawn ([`HostRoof`]: its
/// ridge, and its underside for what has to fit below it).
pub(crate) fn house_roof(g: &mut Geometry, c: &Ctx, m: &RoofSpan, y: f32, rise: f32, kind: HouseRoof, look: &RoofLook) -> HostRoof {
    match kind {
        HouseRoof::Hip if m.l >= m.s * 0.98 => hip_roof(g, &c.frame, m, y, rise, look),
        HouseRoof::Hip => {
            // A hip runs its ridge along the longer side.
            let turned = RoofSpan { cen: m.cen, ax: m.ax.perp(), l: m.s, s: m.l };
            hip_roof(g, &c.frame, &turned, y, rise * m.l / m.s.max(0.1), look)
        }
        HouseRoof::Gable => gable_roof(g, &c.frame, m, y, rise, look),
    }
}

/// [r36-houses fix] A roof as [`house_roof`] drew it, returned by it (the
/// one description of it: there is no second model): its ridge, and where
/// its underside (soffit, fascia, gutter, barge boards) is, so a hood,
/// porch or veranda roof is drawn below it and never through the eave.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HostRoof {
    /// The span as drawn (a hip turned to run along the longer side).
    span: RoofSpan,
    /// The walls' top (the eaves' line at the wall).
    y: f32,
    /// The slopes' pitch (rise over run).
    k: f32,
    eave: f32,
    verge: f32,
    hip: bool,
    ridge: f32,
}

impl HostRoof {
    /// [r41-homes] The span as drawn (a hip turned to run along its longer side).
    pub fn span(&self) -> RoofSpan {
        self.span
    }

    /// The ridge's height.
    pub fn ridge(&self) -> f32 {
        self.ridge
    }

    /// The top of the roof's covering over the lot-local point `p` (its
    /// slopes, not the ridge tiles); `None` off the roof.
    pub fn cover_at(&self, p: Vec2) -> Option<f32> {
        let m = &self.span;
        let d = p - m.cen;
        let (aa, bb) = (d.dot(m.ax).abs(), d.dot(m.ax.perp()).abs());
        let ye = self.y - self.eave * self.k;
        if self.hip {
            let o = self.eave;
            if aa > m.l + o || bb > m.s + o {
                return None;
            }
            // Distance in from the nearest eave line, on the slopes.
            let rl = (m.l - m.s).max(0.04);
            let run = (m.s + o - bb).min(rl + m.s + o - aa).max(0.0);
            Some((ye + self.k * run).min(self.ridge))
        } else {
            if aa > m.l + self.verge || bb > m.s + self.eave {
                return None;
            }
            Some(self.y + self.k * (m.s - bb))
        }
    }

    /// The lowest part of the roof over the lot-local point `p` (the
    /// soffit, or the fascia and gutter near the eaves, or a barge board
    /// near a verge); infinity where the roof does not reach.
    pub fn underside(&self, p: Vec2) -> f32 {
        let m = &self.span;
        let d = p - m.cen;
        let (aa, bb) = (d.dot(m.ax).abs(), d.dot(m.ax.perp()).abs());
        let ye = self.y - self.eave * self.k;
        // The gutter hangs 16 cm past the fascia.
        let reach = 0.17;
        if self.hip {
            let o = self.eave + reach;
            if aa > m.l + o || bb > m.s + o {
                f32::INFINITY
            } else if aa > m.l - 0.01 || bb > m.s - 0.01 {
                // (The boxed soffit, level back to the walls' faces.)
                ye - FASCIA
            } else {
                self.y
            }
        } else {
            if aa > m.l + self.verge + 0.05 || bb > m.s + self.eave + reach {
                return f32::INFINITY;
            }
            let cover = self.y + self.k * (m.s - bb);
            // The slab's underside; past its edge only the gutter.
            let mut u = if bb > m.s + self.eave { f32::INFINITY } else { cover - ROOF_T };
            if bb > m.s + self.eave - 0.1 {
                u = u.min(ye - FASCIA);
            }
            if aa > m.l - 0.05 {
                u = u.min(cover - FASCIA - 0.03);
            }
            u
        }
    }
}

/// The lowest underside of `hosts` over `p`.
fn under(hosts: &[HostRoof], p: Vec2) -> f32 {
    hosts.iter().map(|h| h.underside(p)).fold(f32::INFINITY, f32::min)
}

fn gable_roof(g: &mut Geometry, f: &Frame, m: &RoofSpan, y: f32, rise: f32, look: &RoofLook) -> HostRoof {
    let (l, s) = (m.l, m.s);
    let k = rise / s.max(0.3);
    let (ll, ss) = (l + look.verge, s + look.eave);
    let ye = y - look.eave * k;
    let yr = y + rise;
    let p = |a: f32, yy: f32, b: f32| m.p(f, a, yy, b);
    let wall = rgba(look.wall.1);
    let trim = rgba(look.trim);
    let under = rgba(mul(look.trim, 0.82));
    // The gable ends, under the slabs.
    for e in [-1.0f32, 1.0] {
        g.part(look.wall.0).tri_facing(p(e * l, y, -s), p(e * l, y, s), p(e * l, yr, 0.0), m.dir(f, e, 0.0), wall);
    }
    for sd in [-1.0f32, 1.0] {
        let out = m.dir(f, 0.0, sd);
        let n_top = (out * k + Vec3::Y).normalize_or_zero();
        // The covering: its first edge along the eave, so courses run level.
        g.part(look.cover.0).quad_facing([p(-ll, ye, sd * ss), p(ll, ye, sd * ss), p(ll, yr, 0.0), p(-ll, yr, 0.0)], n_top, rgba(look.cover.1));
        // The soffit under the slab (the rafters' boarding), painted.
        g.part(TRIM_S).quad_facing([p(-ll, ye - ROOF_T, sd * ss), p(ll, ye - ROOF_T, sd * ss), p(ll, yr - ROOF_T, 0.0), p(-ll, yr - ROOF_T, 0.0)], -n_top, under);
        // The fascia board along the eave, 2 cm out from the slab's edge.
        let fb = sd * (ss + 0.021);
        g.part(TRIM_S).quad_facing([p(-ll - 0.021, ye - FASCIA, fb), p(ll + 0.021, ye - FASCIA, fb), p(ll + 0.021, ye + 0.024, fb), p(-ll - 0.021, ye + 0.024, fb)], out, trim);
        // Its underside, back to the soffit.
        g.part(TRIM_S).quad_facing([p(-ll - 0.021, ye - FASCIA, fb), p(ll + 0.021, ye - FASCIA, fb), p(ll + 0.021, ye - FASCIA, sd * (ss - 0.06)), p(-ll - 0.021, ye - FASCIA, sd * (ss - 0.06))], -Vec3::Y, under);
        // Barge boards up the verges, over the slabs' ends (the kit's one
        // barge board).
        for e in [-1.0f32, 1.0] {
            verge_board(g, &p, m.dir(f, e, 0.0), e * ll, e, sd * (ss + 0.021), ye + 0.012, 0.0, yr + 0.018, look.trim);
        }
        if look.gutters {
            g.lod(Lod::Mid, |g| {
                let pf = |a: f32, yy: f32, b: f32| m.p(f, a, yy, sd * b);
                gutter_run(g, &pf, out, -ll, ll, ss + 0.021, ye, GUTTER_C);
            });
        }
    }
    // Ridge tiles.
    g.lod(Lod::Mid, |g| ridge_cap(g, f, m, -ll - 0.03, ll + 0.03, yr, k, look.cover));
    HostRoof { span: *m, y, k, eave: look.eave, verge: look.verge, hip: false, ridge: yr }
}

fn hip_roof(g: &mut Geometry, f: &Frame, m: &RoofSpan, y: f32, rise: f32, look: &RoofLook) -> HostRoof {
    let (l, s) = (m.l, m.s);
    let k = rise / s.max(0.3);
    let o = look.eave;
    let (la, ss) = (l + o, s + o);
    let ye = y - o * k;
    let yr = y + rise;
    let rl = (l - s).max(0.04);
    let p = |a: f32, yy: f32, b: f32| m.p(f, a, yy, b);
    let cover = rgba(look.cover.1);
    let trim = rgba(look.trim);
    let under = rgba(mul(look.trim, 0.82));
    let ys = ye - FASCIA;
    for sd in [-1.0f32, 1.0] {
        let out = m.dir(f, 0.0, sd);
        g.part(look.cover.0).quad_facing([p(-la, ye, sd * ss), p(la, ye, sd * ss), p(rl, yr, 0.0), p(-rl, yr, 0.0)], (out * k + Vec3::Y).normalize_or_zero(), cover);
        let end = m.dir(f, sd, 0.0);
        g.part(look.cover.0).tri_facing(p(sd * la, ye, -ss), p(sd * la, ye, ss), p(sd * rl, yr, 0.0), (end * k + Vec3::Y).normalize_or_zero(), cover);
        // The boxed eave: a level soffit back to the walls, the fascia.
        g.part(TRIM_S).quad_facing([p(-la, ys, sd * ss), p(la, ys, sd * ss), p(l, ys, sd * s), p(-l, ys, sd * s)], -Vec3::Y, under);
        g.part(TRIM_S).quad_facing([p(sd * la, ys, -ss), p(sd * la, ys, ss), p(sd * l, ys, s), p(sd * l, ys, -s)], -Vec3::Y, under);
        g.part(TRIM_S).quad_facing([p(-la, ys, sd * ss), p(la, ys, sd * ss), p(la, ye + 0.024, sd * ss), p(-la, ye + 0.024, sd * ss)], out, trim);
        g.part(TRIM_S).quad_facing([p(sd * la, ys, -ss), p(sd * la, ys, ss), p(sd * la, ye + 0.024, ss), p(sd * la, ye + 0.024, -ss)], end, trim);
    }
    if look.gutters {
        g.lod(Lod::Mid, |g| {
            for sd in [-1.0f32, 1.0] {
                let pf = |a: f32, yy: f32, b: f32| m.p(f, a, yy, sd * b);
                gutter_run(g, &pf, m.dir(f, 0.0, sd), -la - 0.13, la + 0.13, ss, ye, GUTTER_C);
                let pe = |a: f32, yy: f32, b: f32| m.p(f, sd * b, yy, a);
                gutter_run(g, &pe, m.dir(f, sd, 0.0), -ss, ss, la, ye, GUTTER_C);
            }
        });
    }
    g.lod(Lod::Mid, |g| {
        ridge_cap(g, f, m, -rl - 0.05, rl + 0.05, yr, k, look.cover);
        // Hip tiles: a bar down each hip.
        let col = rgba(mul(look.cover.1, 0.8));
        for (ea, eb) in [(-1.0f32, -1.0f32), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            let top = p(ea * rl, yr + 0.05, 0.0);
            let foot = p(ea * la, ye + 0.05, eb * ss);
            g.part(look.cover.0).beam(top, foot, 0.13, col);
        }
    });
    HostRoof { span: *m, y, k, eave: o, verge: o, hip: true, ridge: yr }
}

/// Ridge tiles: two narrow boards meeting over the ridge from `a0` to
/// `a1`, on slopes of pitch `k`.
#[allow(clippy::too_many_arguments)]
fn ridge_cap(g: &mut Geometry, f: &Frame, m: &RoofSpan, a0: f32, a1: f32, yr: f32, k: f32, cover: (Surface, [f32; 3])) {
    let w = 0.15;
    let col = rgba(mul(cover.1, 0.78));
    let top = yr + 0.07;
    for sd in [-1.0f32, 1.0] {
        let low = yr - w * k + 0.035;
        let out = (m.dir(f, 0.0, sd) * 0.6 + Vec3::Y).normalize_or_zero();
        g.part(cover.0).quad_facing([m.p(f, a0, low, sd * w), m.p(f, a1, low, sd * w), m.p(f, a1, top, 0.0), m.p(f, a0, top, 0.0)], out, col);
    }
}

/// A gutter hung on a fascia: an open box from `a0` to `a1`, its inner
/// side at `be` out from the line the roof's points run on, its lip just
/// under the roof's edge at `ye`. `p(a, y, b)` turns roof coordinates into
/// world points (b positive outward). Recorded for the downpipes.
/// [r36-houses] Replaces harbour's `eave_trim` (r20-photo) and the
/// lofted kit roofs' own gutter box.
#[allow(clippy::too_many_arguments)]
pub(crate) fn gutter_run(g: &mut Geometry, p: &dyn Fn(f32, f32, f32) -> Vec3, out: Vec3, a0: f32, a1: f32, be: f32, ye: f32, col: [f32; 3]) {
    let (g0, g1) = (be + 0.008, be + 0.135);
    let (y0, y1) = (ye - 0.15, ye - 0.035);
    gutter_box(g, p, out, a0, a1, g0, g1, y0, y1, col);
}

/// The gutter's box (top lip, face with its bead, bottom and ends) and its
/// record in [`Geometry::gutters`] for `footing::dress`'s downpipes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn gutter_box(g: &mut Geometry, p: &dyn Fn(f32, f32, f32) -> Vec3, out: Vec3, a0: f32, a1: f32, g0: f32, g1: f32, y0: f32, y1: f32, col: [f32; 3]) {
    let m = g.part(Matte);
    let c = rgba(col);
    let along = (p(a1, y0, g1) - p(a0, y0, g1)).normalize_or_zero();
    m.quad_facing([p(a0, y1, g0), p(a1, y1, g0), p(a1, y1, g1), p(a0, y1, g1)], Vec3::Y, c);
    m.quad_facing([p(a0, y0, g1), p(a1, y0, g1), p(a1, y1, g1), p(a0, y1, g1)], out, c);
    // The rolled bead along the front edge, catching the light.
    m.quad_facing([p(a0, y1 - 0.025, g1 + 0.012), p(a1, y1 - 0.025, g1 + 0.012), p(a1, y1 + 0.006, g1 + 0.012), p(a0, y1 + 0.006, g1 + 0.012)], out, rgba(mul(col, 1.35)));
    m.quad_facing([p(a0, y0, g0), p(a1, y0, g0), p(a1, y0, g1), p(a0, y0, g1)], -Vec3::Y, c);
    m.quad_facing([p(a0, y0, g0), p(a0, y0, g1), p(a0, y1, g1), p(a0, y1, g0)], -along, c);
    m.quad_facing([p(a1, y0, g0), p(a1, y0, g1), p(a1, y1, g1), p(a1, y1, g0)], along, c);
    g.gutters.push(Gutter { a: p(a0, y0, g1), b: p(a1, y0, g1), out: Vec2::new(out.x, out.z).normalize_or_zero() });
}

/// [r20-arch] A barge board up one verge of a pitched roof (PD9): a board
/// 21 cm deep under the slope's edge from the eave (`be`, `ye`) to the
/// ridge (`bm`, `yr`), standing 2.2 cm out past `a` along `out` (the way
/// the gable faces), with its underside. `sa` is +1 or -1, the side of `a`
/// the gable faces. Four triangles. [r36-houses fix 2] The one barge board:
/// the house roofs', the lofted roofs' ([`roof_trim`]) and old stone's,
/// painted timber.
#[allow(clippy::too_many_arguments)]
pub(crate) fn verge_board(g: &mut Geometry, p: &dyn Fn(f32, f32, f32) -> Vec3, out: Vec3, a: f32, sa: f32, be: f32, ye: f32, bm: f32, yr: f32, col: [f32; 3]) {
    let m = g.part(TRIM_S);
    let a1 = a + sa * 0.022;
    let (top, drop) = (0.012, 0.21);
    m.quad_facing([p(a1, ye + top, be), p(a1, yr + top, bm), p(a1, yr - drop, bm), p(a1, ye - drop, be)], out, rgba(col));
    let down = (p(a, ye - drop, be) - p(a, yr - drop, bm)).cross(out).normalize_or_zero();
    let down = if down.y > 0.0 { -down } else { down };
    m.quad_facing([p(a, ye - drop, be), p(a1, ye - drop, be), p(a1, yr - drop, bm), p(a, yr - drop, bm)], down, rgba(mul(col, 0.7)));
}

// ── chimney ──────────────────────────────────────────────────────────────────

/// A brick chimney stack at `p` (lot-local) from inside the roof (`y0`) to
/// `y1`, `w` wide along `ax` and `d` deep: the stack and its concrete cap in
/// the base mesh, a corbelled band near the top and lead flashing where it
/// leaves the roof at `y_roof` (mid detail), the pots (near).
#[allow(clippy::too_many_arguments)]
pub(crate) fn house_chimney(g: &mut Geometry, c: &Ctx, p: Vec2, ax: Vec2, y0: f32, y1: f32, y_roof: f32, w: f32, d: f32, brick: [f32; 3]) {
    let f = &c.frame;
    let yaw = ax.y.atan2(ax.x);
    f.bx_yaw(g, Brick, p.x, (y0 + y1) * 0.5, p.y, Vec3::new(w, y1 - y0, d), brick, yaw);
    f.bx_yaw(g, Concrete, p.x, y1 + 0.06, p.y, Vec3::new(w + 0.14, 0.12, d + 0.14), [0.56, 0.55, 0.52], yaw);
    g.lod(Lod::Mid, |g| {
        f.bx_yaw(g, Brick, p.x, y1 - 0.33, p.y, Vec3::new(w + 0.1, 0.16, d + 0.1), mul(brick, 0.92), yaw);
        if y_roof > y0 + 0.1 && y_roof < y1 - 0.5 {
            f.bx_yaw(g, Matte, p.x, y_roof - 0.08, p.y, Vec3::new(w + 0.07, 0.46, d + 0.07), LEAD, yaw);
        }
    });
    g.lod(Lod::Near, |g| {
        let n = if w > 0.95 { 2 } else { 1 };
        for k in 0..n {
            let q = p + ax * ((k as f32 - (n - 1) as f32 * 0.5) * (w * 0.45));
            g.part(Concrete).cylinder_capped(f.to_world(q.x, q.y), 0.12, 0.095, y1 + 0.12, y1 + 0.58, 8, false, true, rgba([0.55, 0.33, 0.24]));
            g.part(Concrete).cylinder(f.to_world(q.x, q.y), 0.135, 0.135, y1 + 0.5, y1 + 0.56, 8, rgba([0.50, 0.30, 0.22]));
        }
    });
}

// ── windows and doors ────────────────────────────────────────────────────────

/// Glazing bars across a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Muntins {
    /// One big pane (a modern or cheap window).
    None,
    /// A cross: four lights (a casement).
    Cross,
    /// A sash: a meeting rail and bars, six over six.
    Sash,
    /// Bars in the upper light only (a craftsman's three over one).
    Upper,
}

/// How a house's windows are dressed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Glazing {
    pub trim: [f32; 3],
    pub muntins: Muntins,
    /// Louvred shutters either side, in this colour.
    pub shutters: Option<[f32; 3]>,
    /// A casing board over the head.
    pub head: bool,
    /// [r36-houses fix 2] The share of windows boarded up with plywood (the
    /// grit of a run-down street), each by a hash of its place.
    pub boarded: f32,
}

/// A house window on `face`, `t` along it with its middle at `y`, `w` by
/// `h`: the pane (lit or dark) and its flat frame in the base mesh; the
/// sill, head casing and shutters mid detail; the reveal and glazing bars
/// near. A share of them (`gl.boarded`, by a hash of the window's place) are
/// boarded up: plywood over the opening, no glazing bars. Draws two values
/// from `rng` (lit, and the lamp's warmth).
#[allow(clippy::too_many_arguments)]
pub(crate) fn house_window(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y: f32, w: f32, h: f32, gl: &Glazing) {
    let lit = coin(rng, c.lit_chance() * 0.85);
    let warm = mul(c.palette.window_warm, rng.random_range(0.6..0.95));
    let boarded = gl.boarded > 0.0 && {
        let at = face.at(t, 0.0);
        let spot = ((at.x * 10.0).round() as i64 as u64) ^ (((at.y * 10.0).round() as i64 as u64) << 21) ^ (((y * 10.0).round() as i64 as u64) << 42);
        (crate::hash::hash2_salted(c.seed, spot, 0xB0A2D) & 0xFFFF) as f32 / 65_536.0 < gl.boarded
    };
    face.glaze(g, c, t, y, crate::depth::PANE, w, h, if boarded { Pane::Boarded } else if lit { Pane::Lit(warm) } else { Pane::Dark });
    let f = &c.frame;
    face.window_frame(g, c, t, y, w, h, 0.14, gl.trim);
    let (hw, hh) = (w * 0.5, h * 0.5);
    // [r41-homes] (third pass) The window set into its casing reads from a
    // few blocks: the reveal (deeper, 12 cm), the frame, the glazing bars
    // and the head's shadow on the glass are mid detail now (they were
    // near). A share of the sashes are later replacements (white plastic or
    // bronze, one pane), more on a worn street.
    let (frame, bars) = super::replaced_frame(c, face, t, y, 0.06 + 0.3 * c.wear, gl.trim, gl.muntins);
    g.lod(Lod::Mid, |g| {
        // The sill: a board 15 cm proud with its nose, under the surround.
        face.bx(g, f, Concrete, t, y - hh - 0.115, 0.083, Vec3::new(w + 0.26, 0.055, 0.146), mul(gl.trim, 0.93));
        if gl.head {
            face.bx(g, f, TRIM_S, t, y + hh + 0.15, 0.077, Vec3::new(w + 0.3, 0.09, 0.134), gl.trim);
        }
        if let Some(sc) = gl.shutters {
            for s in [-1.0f32, 1.0] {
                face.decal(g, f, TRIM_S, t + s * (hw + 0.12 + hw * 0.28), y, SHUTTER_D, hw * 0.56, h + 0.08, sc);
            }
        }
        face.reveal(g, c, t, y, w, h, 0.075, HOUSE_SET_IN, gl.trim);
        if !boarded {
            super::glass_dress(g, c, face, t, y, w, h, frame, bars);
        }
    });
    g.lod(Lod::Near, |g| {
        if let Some(sc) = gl.shutters {
            // Louvre bands on each shutter.
            for s in [-1.0f32, 1.0] {
                let st = t + s * (hw + 0.12 + hw * 0.28);
                for k in 0..4 {
                    let yy = y - hh + (k as f32 + 0.5) * h / 4.0;
                    face.decal(g, f, Matte, st, yy, SHUTTER_D + 0.006, hw * 0.44, h / 4.0 - 0.09, mul(sc, 0.78));
                }
            }
        }
    });
}

/// [r41-homes] The grain a house wall of `s` shows ([`super::wall_grain`]):
/// brick, render (pebbledash is render too), boards and siding ([r41-homes]
/// fourth pass: they had none, and a suburb of them read the same from a
/// few blocks), stone.
pub(crate) fn house_grain(s: Surface) -> Option<super::Grain> {
    match s.base() {
        Brick => Some(super::Grain::Brick),
        Plaster | Stucco | Concrete => Some(super::Grain::Render),
        Siding | Wood => Some(super::Grain::Boards),
        Stone => Some(super::Grain::Stone),
        _ => None,
    }
}

/// [r41-homes] How far a house window's casing stands proud of its wall
/// (the glass at `depth::PANE`): 12 cm of reveal round the glass.
const HOUSE_SET_IN: f32 = 0.123;

/// A front door.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DoorLook {
    pub door: [f32; 3],
    pub trim: [f32; 3],
    /// Glass in the top of the leaf and a fanlight over it.
    pub glazed: bool,
    /// Pilasters and a cornice round the casing.
    pub surround: bool,
}

/// The casing (frame) and leaf of a front door over a threshold at `y0`
/// (the floor: a plinth's top): base mesh. Panels, a fanlight, the knob
/// and letter plate near; a surround mid. Steps up to it are the caller's
/// ([`steps`]) or a porch's.
pub(crate) fn house_door(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y0: f32, dl: &DoorLook) {
    let f = &c.frame;
    let (w, h) = (0.96, 2.05);
    let yc = y0 + h * 0.5;
    face.decal(g, f, Matte, t, yc + 0.07, 0.072, w + 0.26, h + 0.2, dl.trim);
    face.decal(g, f, Wood, t, yc, 0.081, w, h, dl.door);
    if dl.glazed {
        face.glaze(g, c, t, y0 + h + 0.2, 0.0835, w - 0.1, 0.22, Pane::Dark);
    }
    g.lod(Lod::Mid, |g| {
        if dl.surround {
            for s in [-1.0f32, 1.0] {
                face.bx(g, f, TRIM_S, t + s * (w * 0.5 + 0.2), y0 + (h + 0.35) * 0.5, 0.067, Vec3::new(0.17, h + 0.35, 0.114), dl.trim);
            }
            face.bx(g, f, TRIM_S, t, y0 + h + 0.44, 0.087, Vec3::new(w + 0.66, 0.16, 0.154), dl.trim);
        }
    });
    g.lod(Lod::Near, |g| {
        let panel = mul(dl.door, 0.8);
        if dl.glazed {
            face.decal(g, f, Glass, t, y0 + h * 0.74, 0.087, w * 0.6, h * 0.3, c.palette.glass_dark);
        } else {
            for s in [-1.0f32, 1.0] {
                face.decal(g, f, Wood, t + s * w * 0.21, y0 + h * 0.72, 0.086, w * 0.3, h * 0.34, panel);
            }
        }
        for s in [-1.0f32, 1.0] {
            face.decal(g, f, Wood, t + s * w * 0.21, y0 + h * 0.27, 0.086, w * 0.3, h * 0.36, panel);
        }
        face.bx(g, f, Metal, t + w * 0.36, y0 + 1.0, 0.1, Vec3::new(0.05, 0.05, 0.05), [0.72, 0.62, 0.36]);
        face.decal(g, f, Metal, t, y0 + h * 0.5, 0.0865, 0.3, 0.06, [0.70, 0.60, 0.34]);
    });
}

/// Steps up from the ground to `y0` in front of `face` at `t`, `w` wide:
/// one per 17 cm, treads 30 cm, base mesh.
pub(crate) fn house_steps(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y0: f32, w: f32, d0: f32, col: [f32; 3]) {
    let f = &c.frame;
    // (A door at ground level, a shop's: no steps.)
    if y0 < 0.06 {
        return;
    }
    let n = (y0 / 0.17).round().max(1.0) as i32;
    let rise = y0 / n as f32;
    for k in 0..n {
        // Each step a block from the ground to its tread, the top one a
        // little under the floor it leads to (never in its plane).
        let top = y0 - 0.013 - k as f32 * rise;
        let d = d0 + 0.3 * k as f32;
        face.bx(g, f, Concrete, t, top * 0.5, d + 0.15, Vec3::new(w, top, 0.3), mul(col, 1.0 - 0.04 * k as f32));
    }
}

/// [garden] A carriage lantern on a wall: dark by day; after dark
/// (`NIGHT_MARK`) its glass glows warm round the dark body.
pub(crate) fn porch_light(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32) {
    let f = &c.frame;
    face.bx(g, f, Matte, t, y, 0.16, Vec3::new(0.14, 0.24, 0.14), CHARCOAL);
    face.bx(g, f, Matte, t, y + 0.16, 0.16, Vec3::new(0.22, 0.06, 0.22), CHARCOAL);
    let from = g.get(Glow).colors.len();
    face.bx(g, f, Glow, t, y - 0.01, 0.16, Vec3::new(0.18, 0.2, 0.18), mul(c.palette.window_warm, 1.3));
    mark_glow(g, from, NIGHT_MARK);
}

// ── porches ──────────────────────────────────────────────────────────────────

/// What stands over a front door.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PorchKind {
    /// A little gabled hood on brackets, steps below.
    Hood,
    /// A gabled porch on two posts over a deck with rails and steps.
    Gabled,
    /// A veranda: a lean-to roof on posts along the front over a deck.
    Veranda,
    /// Columns, an entablature and a pediment (the big houses).
    Portico,
}

/// A porch's materials.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PorchLook {
    pub cover: (Surface, [f32; 3]),
    pub trim: [f32; 3],
    /// The deck or slab.
    pub floor: (Surface, [f32; 3]),
}

/// A porch of `kind` on `face`, centred `t` along it, `w` wide and `depth`
/// out, its floor at `y0` (the house's floor) and its eaves at `y_eave`
/// or, where that would reach the roofs `hosts` (the house's own eaves),
/// lower and flatter until it fits under their soffits, fascias and
/// gutters. Returns the eaves it got and the top of its roof at the wall,
/// or `None`
/// (drawing nothing) when the lot has no room in front or the porch
/// cannot fit under the eaves with headroom.
#[allow(clippy::too_many_arguments)]
pub(crate) fn house_porch(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, w: f32, depth: f32, y0: f32, y_eave: f32, kind: PorchKind, look: &PorchLook, hosts: &[HostRoof]) -> Option<(f32, f32)> {
    let f = &c.frame;
    // Room on the lot for the porch, its overhangs and the steps out front.
    let (hw, reach) = (w * 0.5 + 0.45, depth + 0.45 + if kind == PorchKind::Hood { 0.3 } else { 0.9 });
    let clear = (0..=6).all(|k| {
        let tt = t - hw + 2.0 * hw * k as f32 / 6.0;
        c.inside_local(face.at(tt, reach)) && c.inside_local(face.at(tt, depth * 0.5)) && c.inside_local(face.at(tt, 0.05))
    });
    if !clear {
        return None;
    }
    // [r36-houses fix] Under the house's eaves: the eaves (posts' tops) and
    // the rise, from the defaults down to the least headroom.
    let (e, rise) = porch_fit(kind, w, depth, y0, y_eave, &|dt, b| under(hosts, face.at(t + dt, b)))?;
    let trim = look.trim;
    let roof_look = |eave: f32| RoofLook { cover: look.cover, wall: (TRIM_S, trim), trim, eave, verge: 0.18, gutters: false };
    match kind {
        PorchKind::Hood => {
            let m = RoofSpan { cen: face.at(t, depth * 0.5), ax: face.out, l: depth * 0.5, s: w * 0.5 };
            house_roof(g, c, &m, e, rise, HouseRoof::Gable, &roof_look(0.06));
            g.lod(Lod::Mid, |g| {
                for s in [-1.0f32, 1.0] {
                    face.bx(g, f, TRIM_S, t + s * (w * 0.5 - 0.1), e - 0.22, depth * 0.45, Vec3::new(0.08, 0.4, depth * 0.85), trim);
                }
            });
            house_steps(g, c, face, t, y0, (w - 0.2).max(1.2), 0.0, look.floor.1);
        }
        PorchKind::Gabled | PorchKind::Veranda => {
            // The deck, its edge a board's depth proud of the steps.
            let deck = y0 - 0.008;
            face.bx(g, f, look.floor.0, t, deck * 0.5, depth * 0.5, Vec3::new(w, deck, depth), look.floor.1);
            // Posts at the front corners (and between them on a veranda).
            let n = if kind == PorchKind::Veranda { ((w / 2.6).round() as i32).max(1) } else { 1 };
            let post = 0.15;
            for i in 0..=n {
                let pt = t - w * 0.5 + post * 0.6 + (w - post * 1.2) * i as f32 / n as f32;
                face.bx(g, f, TRIM_S, pt, (y0 + e) * 0.5, depth - post * 0.6, Vec3::new(post, e - y0, post), trim);
                g.lod(Lod::Mid, |g| {
                    face.bx(g, f, TRIM_S, pt, y0 + 0.12, depth - post * 0.6, Vec3::new(post + 0.06, 0.24, post + 0.06), mul(trim, 0.95));
                    face.bx(g, f, TRIM_S, pt, e - 0.1, depth - post * 0.6, Vec3::new(post + 0.05, 0.12, post + 0.05), mul(trim, 0.95));
                });
            }
            // The beam over the posts.
            face.bx(g, f, TRIM_S, t, e + 0.09, depth - post * 0.6, Vec3::new(w, 0.18, post + 0.02), trim);
            if kind == PorchKind::Gabled {
                let m = RoofSpan { cen: face.at(t, depth * 0.5), ax: face.out, l: depth * 0.5, s: w * 0.5 };
                house_roof(g, c, &m, e + 0.18, rise, HouseRoof::Gable, &roof_look(0.22));
            } else {
                lean_to_roof(g, f, face, t, w, depth, e + 0.18, rise, &roof_look(0.25));
            }
            // Rails along the sides and the front, a gap for the steps.
            let sw = 1.3f32.min(w - 0.6);
            let rail_h = 0.913;
            g.lod(Lod::Mid, |g| {
                let runs: [(f32, f32, f32, f32); 4] = [
                    (t - w * 0.5 + post, 0.15, t - w * 0.5 + post, depth - post),
                    (t + w * 0.5 - post, 0.15, t + w * 0.5 - post, depth - post),
                    (t - w * 0.5 + post, depth - post * 0.6, t - sw * 0.5, depth - post * 0.6),
                    (t + sw * 0.5, depth - post * 0.6, t + w * 0.5 - post, depth - post * 0.6),
                ];
                for (ta, da, tb, db) in runs {
                    porch_rail(g, f, face, ta, da, tb, db, y0, rail_h, trim);
                }
            });
            house_steps(g, c, face, t, y0, sw, depth, look.floor.1);
        }
        PorchKind::Portico => {
            face.bx(g, f, Stone, t, (y0 - 0.008) * 0.5, depth * 0.5, Vec3::new(w, y0 - 0.008, depth), look.floor.1);
            let n = if w > 5.0 { 4 } else { 2 };
            for i in 0..n {
                let pt = t - w * 0.5 + 0.35 + (w - 0.7) * i as f32 / (n - 1) as f32;
                let q = f.to_world(face.at(pt, depth - 0.35).x, face.at(pt, depth - 0.35).y);
                g.part(Stone).cylinder(q, 0.2, 0.17, y0, e, 12, rgba(trim));
                g.lod(Lod::Mid, |g| {
                    face.bx(g, f, Stone, pt, y0 + 0.1, depth - 0.35, Vec3::new(0.5, 0.2, 0.5), trim);
                    face.bx(g, f, Stone, pt, e - 0.08, depth - 0.35, Vec3::new(0.44, 0.16, 0.44), trim);
                });
            }
            face.bx(g, f, Stone, t, e + 0.2, depth * 0.5 + 0.012, Vec3::new(w + 0.3, 0.4, depth), trim);
            let m = RoofSpan { cen: face.at(t, depth * 0.5 - 0.05), ax: face.tangent, l: w * 0.5 + 0.15, s: depth * 0.5 + 0.05 };
            let ped = RoofLook { cover: look.cover, wall: (Stone, trim), trim, eave: 0.12, verge: 0.12, gutters: false };
            // The pediment: a low gable facing the street.
            let mp = RoofSpan { cen: m.cen, ax: face.out, l: m.s, s: m.l };
            house_roof(g, c, &mp, e + 0.4, rise, HouseRoof::Gable, &ped);
            house_steps(g, c, face, t, y0, w * 0.8, depth, look.floor.1);
        }
    }
    Some((e, porch_top(kind, w, depth, e, rise, 0.0, 0.0)))
}

/// The top of a porch's roof of `kind` (eaves `e`, rise `rise`) over the
/// point `dt` along the face from its middle and `b` out from the wall,
/// with its ridge tiles, fascia and barge boards (a little over).
fn porch_top(kind: PorchKind, w: f32, depth: f32, e: f32, rise: f32, dt: f32, b: f32) -> f32 {
    let gable = |base: f32, s: f32| base + (rise / s.max(0.3) * (s - dt.abs())).max(-0.1) + 0.08;
    match kind {
        PorchKind::Hood => gable(e, w * 0.5),
        PorchKind::Gabled => gable(e + 0.18, w * 0.5),
        PorchKind::Veranda => e + 0.18 + rise * (1.0 - b.max(0.0) / depth.max(0.5)) + 0.03,
        PorchKind::Portico => gable(e + 0.4, w * 0.5 + 0.15).max(e + 0.4),
    }
}

/// [r36-houses fix] The eaves and rise a porch of `kind` gets under a
/// house's roofs (`under(dt, b)`: their lowest underside over a point on
/// its footprint): the defaults (`y_eave` and the kind's pitch) where they
/// fit; else lower eaves, down to the least headroom over the floor `y0`;
/// else a flatter roof, down to the least that sheds rain (on a veranda,
/// high enough at the wall to clear the door and the windows' heads).
/// `None` when even that reaches the eaves.
fn porch_fit(kind: PorchKind, w: f32, depth: f32, y0: f32, y_eave: f32, under: &dyn Fn(f32, f32) -> f32) -> Option<(f32, f32)> {
    let (rise, e_min, r_min) = match kind {
        PorchKind::Hood => (w * 0.28, y0 + 2.3, 0.2),
        PorchKind::Gabled => ((w * 0.375).min(1.6), y0 + 2.15, 0.45),
        // (A veranda at its lowest, posts 2.1 m and a 6 degree roof, keeps
        // its soffit at the wall 2.36 m over the floor: clear of the door's
        // fanlight and the windows' head casings.)
        PorchKind::Veranda => (0.9f32.min(depth * 0.35), y0 + 2.1, 0.24),
        PorchKind::Portico => ((w * 0.12).min(1.2), y0 + 2.45, 0.25),
    };
    let fits = |e: f32, r: f32| {
        // Every 10 cm or so out from the wall (the fascia and gutter are a
        // narrow band), across the porch and its overhangs.
        let half = w * 0.5 + 0.35;
        let nb = ((depth + 0.3) / 0.1).ceil() as i32;
        (0..=12).all(|i| {
            let dt = -half + 2.0 * half * i as f32 / 12.0;
            (0..=nb).all(|j| {
                let b = 0.01 + (depth + 0.3) * j as f32 / nb as f32;
                porch_top(kind, w, depth, e, r, dt, b) <= under(dt, b) - 0.03
            })
        })
    };
    let mut e = y_eave;
    loop {
        if fits(e, rise) {
            return Some((e, rise));
        }
        if e <= e_min {
            break;
        }
        e = (e - 0.05).max(e_min);
    }
    (1..=8).map(|i| rise - (rise - r_min).max(0.0) * i as f32 / 8.0).find(|&r| fits(e, r)).map(|r| (e, r))
}

/// What [`front_porch`] built: its kind, its span along the face (with
/// its overhangs) and the top of its roof.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Porch {
    pub kind: PorchKind,
    /// The posts' (or columns') tops.
    pub eave: f32,
    pub t0: f32,
    pub t1: f32,
    pub top: f32,
}

impl Porch {
    /// Whether the porch's roof stands in front of a window `w` wide at
    /// `t` along the face whose sill is at `sill` (with its sill board).
    pub fn covers(&self, t: f32, w: f32, sill: f32) -> bool {
        t + w * 0.5 > self.t0 && t - w * 0.5 < self.t1 && sill - 0.2 < self.top
    }
}

/// [r36-houses fix] A door's look under `porch`: its surround (pilasters
/// and a cornice up to 2.6 m over the floor `y0`) only in the open or
/// under a portico high enough; under a hood, porch or veranda roof the
/// door is plain.
pub(crate) fn door_under(dl: &DoorLook, porch: Option<Porch>, y0: f32) -> DoorLook {
    let surround = dl.surround && porch.is_none_or(|p| p.kind == PorchKind::Portico && p.eave >= y0 + 2.6);
    DoorLook { surround, ..*dl }
}

/// [r36-houses fix] A house's front porch, the one sizing for every style:
/// `want` (a veranda across the face, the others over the door at
/// `door_t`) with its floor at `y0`, fitted under the house's roofs
/// `hosts`; where it does not fit (no room on the lot, or the eaves too
/// low) the next smaller kind (a portico a gabled porch, any other a
/// hood); where nothing fits, just steps up to the door.
#[allow(clippy::too_many_arguments)]
pub(crate) fn front_porch(g: &mut Geometry, c: &Ctx, face: &Face, door_t: f32, y0: f32, want: Option<PorchKind>, hosts: &[HostRoof], look: &PorchLook) -> Option<Porch> {
    #[cfg(test)]
    let before = porch_check::sizes(g);
    let built = porch_or_steps(g, c, face, door_t, y0, want, hosts, look);
    #[cfg(test)]
    porch_check::record(g, c, &before, hosts, built);
    built
}

#[allow(clippy::too_many_arguments)]
fn porch_or_steps(g: &mut Geometry, c: &Ctx, face: &Face, door_t: f32, y0: f32, want: Option<PorchKind>, hosts: &[HostRoof], look: &PorchLook) -> Option<Porch> {
    let mut next = want;
    while let Some(kind) = next {
        let (w, depth, eave, t) = match kind {
            PorchKind::Hood => (1.7, 0.9, y0 + 2.38, door_t),
            PorchKind::Gabled => (2.8, 1.9, y0 + 2.45, door_t),
            PorchKind::Veranda => ((face.len - 0.4).min(10.0), 2.3, y0 + 2.4, 0.0),
            PorchKind::Portico => (3.6, 2.4, y0 + 2.6, door_t),
        };
        if let Some((e, top)) = house_porch(g, c, face, t, w, depth, y0, eave, kind, look, hosts) {
            return Some(Porch { kind, eave: e, t0: t - w * 0.5 - 0.3, t1: t + w * 0.5 + 0.3, top });
        }
        next = match kind {
            PorchKind::Hood => None,
            PorchKind::Portico => Some(PorchKind::Gabled),
            _ => Some(PorchKind::Hood),
        };
    }
    if c.reach_out(face) > 1.2 {
        house_steps(g, c, face, door_t, y0, 1.5, 0.0, look.floor.1);
    }
    None
}

/// [r36-houses fix 2] Test only: every porch any style builds, checked
/// against the roofs it was fitted under (points over each of its
/// triangles, not just their corners), so a style that passes the wrong
/// roof, or a porch kind that climbs into the eaves, shows in
/// `house_kit_tests::porches_stay_under_the_eaves_in_every_style`.
#[cfg(test)]
pub(crate) mod porch_check {
    use super::*;
    use std::cell::RefCell;

    /// A porch: the kind built (None: steps only), how far its highest
    /// point over the roofs' underside rises above it (negative: clear).
    #[derive(Clone, Copy, Debug)]
    pub(crate) struct Seen {
        pub kind: Option<PorchKind>,
        pub over: f32,
    }

    thread_local! {
        pub(crate) static SEEN: RefCell<Vec<Seen>> = const { RefCell::new(Vec::new()) };
    }

    /// The meshes by layer (base, then each detail band).
    fn layers(g: &Geometry) -> impl Iterator<Item = &Vec<crate::mesh::MeshData>> {
        std::iter::once(&g.parts).chain(g.detail.iter())
    }

    pub(super) fn sizes(g: &Geometry) -> Vec<Vec<usize>> {
        layers(g).map(|l| l.iter().map(|m| m.indices.len()).collect()).collect()
    }

    pub(super) fn record(g: &Geometry, c: &Ctx, before: &[Vec<usize>], hosts: &[HostRoof], built: Option<Porch>) {
        let mut over = f32::MIN;
        for (l, layer) in layers(g).enumerate() {
            for (i, m) in layer.iter().enumerate() {
                let b = before.get(l).and_then(|v| v.get(i)).copied().unwrap_or(0);
                for t in m.indices[b..].chunks_exact(3) {
                    let [a, p1, p2] = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
                    for i in 0..=6 {
                        for j in 0..=(6 - i) {
                            let p = a + (p1 - a) * (i as f32 / 6.0) + (p2 - a) * (j as f32 / 6.0);
                            over = over.max(p.y - under(hosts, c.frame.to_local(Vec2::new(p.x, p.z))));
                        }
                    }
                }
            }
        }
        SEEN.with(|s| s.borrow_mut().push(Seen { kind: built.map(|p| p.kind), over }));
    }

    /// What was seen since the last take.
    pub(crate) fn take() -> Vec<Seen> {
        SEEN.with(|s| std::mem::take(&mut *s.borrow_mut()))
    }
}

/// A lean-to roof over a porch: from the wall at `y + rise` down to the
/// posts at `y`, `depth` out, with fascia, soffit, barge ends and a gutter.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lean_to_roof(g: &mut Geometry, f: &Frame, face: &Face, t: f32, w: f32, depth: f32, y: f32, rise: f32, look: &RoofLook) {
    let p = |a: f32, yy: f32, b: f32| f.at2(face.at(t + a, b), yy);
    let (hw, dd) = (w * 0.5 + look.verge, depth + look.eave);
    let k = rise / depth.max(0.5);
    let (yw, ye) = (y + rise, y - look.eave * k);
    let out = f.dir3(face.out);
    let n_top = (out * k + Vec3::Y).normalize_or_zero();
    g.part(look.cover.0).quad_facing([p(-hw, ye, dd), p(hw, ye, dd), p(hw, yw, 0.0), p(-hw, yw, 0.0)], n_top, rgba(look.cover.1));
    g.part(TRIM_S).quad_facing([p(-hw, ye - ROOF_T, dd), p(hw, ye - ROOF_T, dd), p(hw, yw - ROOF_T, 0.0), p(-hw, yw - ROOF_T, 0.0)], -n_top, rgba(mul(look.trim, 0.82)));
    g.part(TRIM_S).quad_facing([p(-hw - 0.02, ye - FASCIA, dd + 0.02), p(hw + 0.02, ye - FASCIA, dd + 0.02), p(hw + 0.02, ye + 0.024, dd + 0.02), p(-hw - 0.02, ye + 0.024, dd + 0.02)], out, rgba(look.trim));
    for e in [-1.0f32, 1.0] {
        let a = e * (hw + 0.02);
        g.part(TRIM_S).quad_facing([p(a, ye + 0.024, dd + 0.02), p(a, yw + 0.024, 0.0), p(a, yw - FASCIA, 0.0), p(a, ye - FASCIA, dd + 0.02)], f.dir3(face.tangent * e), rgba(look.trim));
    }
    g.lod(Lod::Mid, |g| {
        let pf = |a: f32, yy: f32, b: f32| f.at2(face.at(t + a, b), yy);
        gutter_run(g, &pf, out, -hw, hw, dd + 0.02, ye, GUTTER_C);
    });
}

/// A porch rail from (`ta`, `da`) to (`tb`, `db`) on `face` (along, out):
/// top and bottom rails mid detail, balusters near.
#[allow(clippy::too_many_arguments)]
fn porch_rail(g: &mut Geometry, f: &Frame, face: &Face, ta: f32, da: f32, tb: f32, db: f32, y0: f32, h: f32, col: [f32; 3]) {
    let (a, b) = (face.at(ta, da), face.at(tb, db));
    let len = a.distance(b);
    if len < 0.3 {
        return;
    }
    let tan = (b - a) / len;
    let yaw = tan.y.atan2(tan.x);
    let m = (a + b) * 0.5;
    let fy = |g: &mut Geometry, y: f32, sz: Vec3| f.bx_yaw(g, TRIM_S, m.x, y, m.y, sz, col, yaw);
    fy(g, y0 + h, Vec3::new(len, 0.07, 0.1));
    fy(g, y0 + 0.1, Vec3::new(len, 0.06, 0.07));
    g.lod(Lod::Near, |g| {
        let n = (len / 0.13).floor() as i32;
        let side = Face::from_edge(a, b);
        for i in 0..n {
            let s = -len * 0.5 + (i as f32 + 0.5) * len / n as f32;
            for sd in [-1.0f32, 1.0] {
                side.decal(g, f, TRIM_S, s, y0 + 0.1 + h * 0.5 - 0.05, sd * 0.019, 0.04, h - 0.12, col);
            }
        }
    });
}

// ── the walls' foot and corners ──────────────────────────────────────────────

/// The foundation a house stands on: `poly` grown `proud` and raised to
/// `h`, in brick, block or render. The walls start on its top, so the
/// base course (`footing::dress`) leaves them alone.
pub(crate) fn foundation(g: &mut Geometry, f: &Frame, poly: &[Vec2], h: f32, proud: f32, s: Surface, col: [f32; 3]) {
    extrude(g, f, s, &offset_poly(poly, -proud), 0.0, h, col);
}

/// [r41-homes] (sixth pass) The detached house's window layout on `face`
/// (at least one window, about 2.6 m apart over the face less 0.4 m each
/// end; `storeys` rows): each window's middle and width, each row's sill
/// and head. The windows and the wall's grain both read it.
fn house_grid(face: &Face, storeys: u8) -> (Vec<(f32, f32)>, Vec<(f32, f32)>) {
    let n = ((face.len - 0.8) / 2.6).floor().max(1.0) as i32;
    let step = (face.len - 0.8) / n as f32;
    let w = (step * 0.5).clamp(0.7, 1.25);
    let slots = (0..n).map(|i| (-(face.len - 0.8) * 0.5 + (i as f32 + 0.5) * step, w)).collect();
    let rows = (0..storeys.max(1) as i32).map(|k| HOUSE_PLINTH + k as f32 * HOUSE_STOREY + WINDOW_Y).map(|y| (y - WINDOW_H * 0.5, y + WINDOW_H * 0.5)).collect();
    (slots, rows)
}

/// Painted corner boards up every outside corner of a clapboard mass
/// `poly` (counter-clockwise or not) from `y0` to `y1`: mid detail, each
/// two boards 12 cm wide, 2.6 cm proud.
pub(crate) fn corner_boards(g: &mut Geometry, f: &Frame, poly: &[Vec2], y0: f32, y1: f32, col: [f32; 3]) {
    let n = poly.len();
    if n < 3 {
        return;
    }
    let ccw = nd_sim::zoning::polygon_area(poly) > 0.0;
    g.lod(Lod::Mid, |g| {
        for i in 0..n {
            let (prev, v, next) = (poly[(i + n - 1) % n], poly[i], poly[(i + 1) % n]);
            let (ti, tj) = ((v - prev).normalize_or_zero(), (next - v).normalize_or_zero());
            // Outward normals of the two edges.
            let (oi, oj) = if ccw { (Vec2::new(ti.y, -ti.x), Vec2::new(tj.y, -tj.x)) } else { (-Vec2::new(ti.y, -ti.x), -Vec2::new(tj.y, -tj.x)) };
            // Outside corners only.
            if ti.dot(oj) < 0.2 {
                continue;
            }
            let (arm, d) = (0.12, 0.026);
            let m = g.part(TRIM_S);
            let c4 = rgba(col);
            let w = |p: Vec2, y: f32| f.at2(p, y);
            let a0 = v - ti * arm + oi * d;
            let a1 = v + oi * d + oj * d;
            let b1 = v + tj * arm + oj * d;
            m.quad_facing([w(a0, y0), w(a1, y0), w(a1, y1), w(a0, y1)], f.dir3(oi), c4);
            m.quad_facing([w(a1, y0), w(b1, y0), w(b1, y1), w(a1, y1)], f.dir3(oj), c4);
            // The boards' edges back to the wall.
            m.quad_facing([w(v - ti * arm, y0), w(a0, y0), w(a0, y1), w(v - ti * arm, y1)], -f.dir3(ti), rgba(mul(col, 0.8)));
            m.quad_facing([w(b1, y0), w(v + tj * arm, y0), w(v + tj * arm, y1), w(b1, y1)], f.dir3(tj), rgba(mul(col, 0.8)));
        }
    });
}

// ── a whole house ────────────────────────────────────────────────────────────

/// The floor of a detached house over its foundation, and its storey: a
/// 2.6 m ceiling and the floor or ceiling joists over it.
pub(crate) const HOUSE_PLINTH: f32 = 0.5;
pub(crate) const HOUSE_STOREY: f32 = 2.9;
/// [r36-houses fix 2] The walls of a one-storey house that wants a veranda
/// or a gabled porch: the top of real bungalows' range (eaves 2.8-3.2 m
/// over the floor), so the porch's roof hangs under the soffit at a low
/// pitch with headroom under its beam.
pub(crate) const PORCH_WALL: f32 = 3.2;
/// A house window's middle over its storey's floor and its height: the
/// head (2.15 m) in line with the door's, the sill at 0.75 m.
pub(crate) const WINDOW_Y: f32 = 1.45;
pub(crate) const WINDOW_H: f32 = 1.4;

/// The walls' height over the floor: `storeys` storeys of `storey` (eaves
/// 2.8-2.9 m over the floor on one storey), or [`PORCH_WALL`] on one storey
/// under a veranda or gabled porch (`porch`, the kind wanted).
pub(crate) fn wall_height(storeys: u8, storey: f32, porch: Option<PorchKind>) -> f32 {
    if storeys <= 1 && matches!(porch, Some(PorchKind::Veranda | PorchKind::Gabled)) {
        PORCH_WALL.max(storey)
    } else {
        storey * storeys.max(1) as f32
    }
}

/// One house's look, chosen per house by its style so a street is varied:
/// walls and roof, the trim, how the windows are dressed, the door, what
/// stands over it and the roof's form.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HouseLook {
    pub wall: (Surface, [f32; 3]),
    pub roof: (Surface, [f32; 3]),
    pub trim: [f32; 3],
    pub gl: Glazing,
    pub door: DoorLook,
    pub porch: Option<PorchKind>,
    pub kind: HouseRoof,
    /// The ridge runs back from the street (a gable to the front).
    pub front_gable: bool,
    /// Rise over half the span.
    pub pitch: f32,
    /// The door in the middle of the front (a symmetric facade: the big
    /// houses, a portico); otherwise off to one side.
    pub centred_door: bool,
}

/// How far a window's middle keeps from the door's: the door's casing and
/// its lantern (0.95 m out to the side), and the window's shutters.
fn door_keep_out(w: f32, gl: &Glazing) -> f32 {
    let shutters = if gl.shutters.is_some() { w * 0.28 + 0.12 } else { 0.0 };
    w * 0.5 + shutters + 1.2
}

/// A detached house on the rectangle `r` (lot-local, on the lot): a
/// foundation, walls (corner boards on clapboard), a pitched roof with its
/// trim, the front door (on the face toward the street) with what stands
/// over it (fitted under the eaves) or steps up to it and a lantern,
/// windows round every storey and a chimney on the ridge. Draws from
/// `rng`: the door's place and the chimney's end, and two values per
/// window.
pub(crate) fn detached_house(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, r: &super::R, storeys: u8, look: &HouseLook, door: bool) {
    let f = &c.frame;
    let p = r.poly();
    let top = HOUSE_PLINTH + wall_height(storeys, HOUSE_STOREY, look.porch.filter(|_| door));
    foundation(g, f, &p, HOUSE_PLINTH, 0.05, Concrete, [0.58, 0.57, 0.54]);
    extrude(g, f, look.wall.0, &p, HOUSE_PLINTH, top, look.wall.1);
    if matches!(look.wall.0, Wood | Siding) {
        corner_boards(g, f, &p, HOUSE_PLINTH, top, look.trim);
    }
    let span = RoofSpan::of(r, !look.front_gable);
    let rise = (span.s * look.pitch).clamp(1.0, 5.5);
    let roof_look = RoofLook::new(look.roof, look.wall, look.trim);
    let host = house_roof(g, c, &span, top, rise, look.kind, &roof_look);
    let ridge = host.ridge();
    let front = c.front_face(&p);
    let off = rng.random::<f32>();
    let door_t = if !door {
        f32::MAX
    } else if look.centred_door {
        0.0
    } else {
        // (In the middle of a front too narrow to keep it off the corners.)
        let room = (front.len * 0.5 - 1.2).max(0.0);
        ((off - 0.5) * front.len * 0.3).clamp(-room, room)
    };
    // The door, what stands over it (under the eaves) and its lantern.
    let mut porch = None;
    if door {
        let porch_look = PorchLook { cover: look.roof, trim: look.trim, floor: (Concrete, mul(c.palette.paving, 1.12)) };
        porch = front_porch(g, c, &front, door_t, HOUSE_PLINTH, look.porch, &[host], &porch_look);
        house_door(g, c, &front, door_t, HOUSE_PLINTH, &door_under(&look.door, porch, HOUSE_PLINTH));
        porch_light(g, c, &front, door_t + 0.95, HOUSE_PLINTH + 1.95);
    }
    // Windows round every storey; the front leaves room for the door and
    // the upper floors for the porch's roof.
    for face in c.faces(&p) {
        if face.len < 2.5 {
            continue;
        }
        let is_front = face.mid().distance(front.mid()) < 0.1;
        // [r41-homes] (sixth pass) One layout for the windows and the
        // wall's grain that keeps off them.
        let (slots, rows) = house_grid(&face, storeys);
        let w = slots[0].1;
        let keep = door_keep_out(w, &look.gl);
        for (k, &(yb, yt)) in rows.iter().enumerate() {
            let (k, y) = (k as i32, (yb + yt) * 0.5);
            for &(t, _) in &slots {
                if is_front && k == 0 && (t - door_t).abs() < keep {
                    continue;
                }
                if is_front && k > 0 && porch.is_some_and(|pc: Porch| pc.covers(t, w, y - WINDOW_H * 0.5)) {
                    continue;
                }
                house_window(g, c, rng, &face, t, y, w, WINDOW_H, &look.gl);
                // [r41-homes] Rain off the sill streaks the wall under it.
                sill_streak(g, c, &face, look.wall.0, look.wall.1, t, y - WINDOW_H * 0.5 - 0.143, w);
            }
        }
        // [r41-homes] (third pass) The wall's material, readable from a few
        // blocks: brick patches, render repairs and cracks.
        if let Some(grain) = house_grain(look.wall.0) {
            super::wall_grain(g, c, &face, look.wall.0, look.wall.1, HOUSE_PLINTH, top, HOUSE_STOREY, grain, &slots, &rows);
            if grain == super::Grain::Boards {
                super::frieze_board(g, c, &face, top, look.trim);
            }
        }
        // [r41-homes] Splashed dirt up the wall's foot and on the plinth.
        dirt_band(g, c, &face, look.wall.0, look.wall.1, HOUSE_PLINTH, 0.0, 1.0);
        dirt_band(g, c, &face, Concrete, [0.58, 0.57, 0.54], 0.0, 0.05, HOUSE_PLINTH - 0.01);
    }
    // [r41-homes] The meters, the tap and the AC condenser on a side wall
    // (the back where the house has no side long enough).
    let faces = c.faces(&p);
    let sides: Vec<&Face> = faces.iter().filter(|x| x.out.dot(front.out).abs() < 0.5 && x.len >= 3.0).collect();
    let pick_side = if spot01(c, 0x5E00, front.mid(), 0) < 0.5 { sides.first() } else { sides.last() };
    let back = faces.iter().find(|x| x.out.dot(front.out) < -0.5);
    if let Some(face) = pick_side.copied().or(back) {
        let ac = match c.tier {
            nd_sim::Tier::Low => 0.35,
            nd_sim::Tier::Mid => 0.6,
            nd_sim::Tier::High => 0.85,
        };
        wall_services(g, c, face, HOUSE_PLINTH, top, ac);
    }
    // A chimney on the ridge near one end.
    let end = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
    let (l, s) = if look.kind == HouseRoof::Hip && span.l < span.s { (span.s, span.l) } else { (span.l, span.s) };
    let along = if look.kind == HouseRoof::Hip { (l - s).max(0.0) * 0.8 } else { l - 0.6 };
    let ax = if look.kind == HouseRoof::Hip && span.l < span.s { span.ax.perp() } else { span.ax };
    if l > 2.5 {
        let at = span.cen + ax * end * along;
        house_chimney(g, c, at, ax, ridge - 1.5, ridge + 0.85, host.cover_at(at).unwrap_or(ridge), 0.85, 0.6, c.palette.brick(0));
    }
    // [r41-homes] A soil vent through the back slope, toward the other end
    // from the chimney, and on some houses solar panels on a slope.
    let hs = host.span();
    let back_b = if (hs.at(0.0, 1.0) - hs.cen).dot(front.out) > 0.0 { -1.0 } else { 1.0 };
    let vp = hs.at(-end * hs.l * 0.82, back_b * hs.s * 0.45);
    if let Some(y) = host.cover_at(vp) {
        soil_vent(g, c, vp, y);
    }
    let solar = match c.tier {
        nd_sim::Tier::Low => 0.12,
        nd_sim::Tier::Mid => 0.3,
        nd_sim::Tier::High => 0.4,
    };
    if spot01(c, 0x501A, hs.cen, 0) < solar && hs.l > 3.0 {
        let side_b = if spot01(c, 0x501B, hs.cen, 0) < 0.6 { -back_b } else { back_b };
        let nu = ((hs.l * 1.2) / 1.04).floor().clamp(2.0, 6.0) as i32;
        let nv = if hs.s > 3.6 { 2 } else { 1 };
        let at = hs.at(-end * hs.l * 0.1, side_b * hs.s * 0.5);
        roof_solar(g, c, &|q| host.cover_at(q), at, hs.ax, nu, nv);
    }
}
