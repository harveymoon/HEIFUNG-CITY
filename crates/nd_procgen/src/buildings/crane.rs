//! [r25-art] The one tower crane (Harvey's flag PT30-2, 2026-11-30: "i
//! notice different looking cranes around? ... lets consolidate").
//!
//! Building sites, arcology towers, league-tower cores and the airfield's
//! terminal each drew their own crane (a lattice mast with a box jib, or
//! just two boxes in a T). They all stand this one now: a hammerhead tower
//! crane at real sizes (a Liebherr EC-H / Potain MD of the 40 to 60 m jib
//! class):
//! - a lattice **mast** 1.75 m across its legs in 3 m sections (legs,
//!   frames and lacing, a ladder up the inside), on a concrete foundation
//!   block with its anchor stools, or on a steel grillage where it stands
//!   on a structure (a core, a slab);
//! - **ties** to the building where the mast is taller than it may stand
//!   free: a collar around the mast and struts to the frame;
//! - the **climbing frame** under the head, with its platform: the mast
//!   gains a section as the building gains floors (the callers give the
//!   mast's height from the height built);
//! - the head, which slews: the **slewing unit** and its platform, the
//!   **cab** hung beside the jib's root, the **tower top** (A-frame) with
//!   its pendant bars, the **jib** (a triangular lattice: two bottom chords
//!   the trolley runs on, one top chord), the **counter-jib** (a walkway
//!   deck with handrails, the hoist winch house, counterweight slabs hung
//!   at its end), the **trolley**, hoist ropes and **hook block**, and red
//!   aviation lights at the apex, the jib's nose and the counter-jib's end.
//!
//! Both parts are drawn in mast coordinates: the origin on the mast's axis
//! at the level the heights are measured from, +x along the jib. The mast
//! is stamped into the site's mesh (`Geometry::append_transformed`); the
//! head goes to the renderer as a `CraneRig` where it animates cranes, or
//! into the mesh at a heading otherwise. The mast's lacing is mid-range
//! detail (the legs and frames are its far shape); the head is one mesh.

use crate::palette::Palette;
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};

/// Mast width across the legs (m). [sc-cross] Potain MC 85 and Liebherr
/// EC-H masts are 1.6 to 2.0 m square.
pub const MAST_W: f32 = 1.75;
/// A mast section's height (m).
pub const MAST_SECTION: f32 = 3.0;
/// From the slewing ring to the jib's bottom chords (m): the slewing unit
/// and its platform.
const SLEW_H: f32 = 1.6;
/// The jib's depth, bottom chords to top chord (m), and half its width.
const JIB_DEPTH: f32 = 1.5;
const JIB_HALF_W: f32 = 0.6;
/// A jib panel's length (m).
const JIB_PANEL: f32 = 2.5;
/// Tallest a mast stands free before it is tied to the building (m).
pub const FREE_STANDING: f32 = 45.0;
/// Spacing of the ties above that (m).
pub const TIE_SPACING: f32 = 18.0;

/// What hangs on the hook.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CraneLoad {
    None,
    /// A bundle of steel 3.6 m long, turned `yaw` from the jib.
    Bundle(f32),
    /// A concrete skip.
    Skip,
}

/// A tower crane's sizes and colors.
#[derive(Clone, Debug)]
pub struct TowerCrane {
    /// Height of the mast's foot (0 on the ground; a crane riding a core
    /// starts near its top).
    pub mast_from: f32,
    /// Height of the slewing ring: the mast's top.
    pub mast_top: f32,
    /// Jib length from the mast's axis (m).
    pub jib: f32,
    /// Counter-jib length from the mast's axis (m).
    pub counter: f32,
    pub paint: [f32; 3],
    pub concrete: [f32; 3],
    pub steel: [f32; 3],
    pub glass: [f32; 3],
    pub light: [f32; 3],
    pub hi_vis: [f32; 3],
    /// Standing on a structure (a grillage of beams), not on its own
    /// foundation block.
    pub on_deck: bool,
    /// Ties to the building: the height of each and, in the mast's own
    /// axes (x, z), the way to the wall and how far.
    pub ties: Vec<(f32, Vec2)>,
    /// Where the trolley stands along the jib, 0..1.
    pub trolley: f32,
    /// Height of the hook block.
    pub hook_y: f32,
    pub load: CraneLoad,
    /// Side of the foundation block (m): [`FOOT`] where there is room, less
    /// on a tight site.
    pub foot: f32,
    /// How far to the side of the jib the cab hangs (m, signed): beside
    /// the jib's root as built ([`CAB_OUT`]), or 0 for a cab tucked under
    /// the jib's root where a crane drawn standing still has no room
    /// beside it.
    pub cab_z: f32,
    /// [r34-builders] The cab's front is left open for the renderer to glaze
    /// with clear glass (`CraneRig::cab`): its operator is seen inside, and
    /// its light at night. Off for a crane drawn standing still.
    pub clear_cab: bool,
}

/// Side of a tower crane's foundation block (m).
pub const FOOT: f32 = MAST_W + 3.4;
/// The cab's place beside the jib, from the mast's axis (m).
pub const CAB_OUT: f32 = MAST_W * 0.5 + 0.95;

impl TowerCrane {
    /// A crane in `paint` with its slewing ring at `mast_top` and a jib of
    /// `jib` m: the counter-jib a third of the jib, the trolley two thirds
    /// out, the hook 8 m under the jib, standing on its own foundation.
    pub fn new(pal: &Palette, paint: [f32; 3], mast_top: f32, jib: f32) -> TowerCrane {
        let jib = jib.max(3.0);
        TowerCrane {
            mast_from: 0.0,
            mast_top,
            jib,
            counter: (jib * 0.35).clamp(5.0, 14.0),
            paint,
            concrete: crate::color::mul(pal.concrete(0), 0.8),
            steel: crate::color::mul(pal.steel, 0.75),
            glass: pal.glass_dark,
            light: pal.aviation_light,
            hi_vis: pal.hi_vis,
            on_deck: false,
            ties: Vec::new(),
            trolley: 0.66,
            hook_y: mast_top + SLEW_H - 8.0,
            load: CraneLoad::None,
            foot: FOOT,
            cab_z: CAB_OUT,
            clear_cab: false,
        }
    }

    /// [r34-builders] The middle of the cab, in mast coordinates (the cab
    /// is 1.9 m long, 2 m high, 1.45 m wide; its front faces +x).
    pub fn cab_centre(&self) -> Vec3 {
        let (hw, jy) = (MAST_W * 0.5, self.jib_y());
        if self.cab_z.abs() < 0.5 { Vec3::new(hw + 1.15, jy - 1.3, 0.0) } else { Vec3::new(hw + 1.15, jy - 0.55, self.cab_z) }
    }

    /// Height of the jib's bottom chords (the trolley's rails).
    pub fn jib_y(&self) -> f32 {
        self.mast_top + SLEW_H
    }

    /// Height of the tower top's apex.
    pub fn apex_y(&self) -> f32 {
        self.jib_y() + JIB_DEPTH + (self.jib * 0.11).clamp(3.5, 7.5)
    }

    /// The heights ties are wanted at for a mast beside a building `built`
    /// m high: none while it may stand free, then every [`TIE_SPACING`]
    /// from 22 m, each on finished frame and clear of the climbing frame.
    pub fn tie_heights(&self, built: f32) -> Vec<f32> {
        let mut out = Vec::new();
        if self.mast_top - self.mast_from <= FREE_STANDING {
            return out;
        }
        let mut y = self.mast_from + 22.0;
        while y < built - 2.0 && y < self.mast_top - 10.0 {
            out.push(y);
            y += TIE_SPACING;
        }
        out
    }

    /// The part that stands still: foundation or grillage, mast, ties and
    /// the climbing frame, in mast coordinates.
    pub fn mast(&self) -> Geometry {
        let mut g = Geometry::default();
        let rgba = crate::color::rgba;
        let mul = crate::color::mul;
        let paint = rgba(self.paint);
        let shade = rgba(mul(self.paint, 0.82));
        let steel = rgba(self.steel);
        let (y0, y1) = (self.mast_from, self.mast_top.max(self.mast_from + MAST_SECTION));
        let hw = MAST_W * 0.5;
        let corner = [Vec2::new(-hw, -hw), Vec2::new(hw, -hw), Vec2::new(hw, hw), Vec2::new(-hw, hw)];
        let v3 = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
        // What it stands on.
        if self.on_deck {
            // A grillage: two pairs of beams under the legs.
            for s in [-hw, hw] {
                g.part(Metal).boxed(Vec3::new(0.0, y0 + 0.2, s), Vec3::new(MAST_W + 2.6, 0.4, 0.34), 0.0, steel);
                g.part(Metal).boxed(Vec3::new(s, y0 + 0.2, 0.0), Vec3::new(0.34, 0.4, MAST_W + 2.6), 0.0, steel);
            }
        } else {
            // The foundation block, and the anchor stools the legs bolt to.
            g.part(Concrete).boxed(Vec3::new(0.0, y0 + 0.45, 0.0), Vec3::new(self.foot, 0.9, self.foot), 0.0, rgba(self.concrete));
            for p in corner {
                g.part(Metal).boxed(v3(p, y0 + 1.05), Vec3::new(0.42, 0.3, 0.42), 0.0, steel);
            }
        }
        let foot = y0 + if self.on_deck { 0.4 } else { 0.9 };
        // The legs: one bar each, foot to slewing ring.
        for p in corner {
            g.part(Matte).beam(v3(p, foot), v3(p, y1), 0.16, paint);
        }
        // Sections: a frame at each joint (the mast's far shape with the
        // legs), the lacing between (mid range), one diagonal a face,
        // leaning the other way on the next section.
        let n = (((y1 - foot) / MAST_SECTION).round() as i32).max(1);
        let sh = (y1 - foot) / n as f32;
        for k in 0..n {
            let (a, b) = (foot + k as f32 * sh, foot + (k + 1) as f32 * sh);
            for i in 0..4 {
                let (p, q) = (corner[i], corner[(i + 1) % 4]);
                // (flat bars in the face, as the lacing: a 170 m mast has 57
                // sections, and square bars took a tall site over its
                // triangle budget)
                let rung = [v3(p, b - 0.06), v3(q, b - 0.06), v3(q, b + 0.06), v3(p, b + 0.06)];
                g.part(Matte).quad(rung, paint);
                g.part(Matte).quad([rung[3], rung[2], rung[1], rung[0]], paint);
                let (lo, hi) = if (k + i as i32) % 2 == 0 { (p, q) } else { (q, p) };
                // The lacing: flat bars in the face, seen from both sides.
                g.lod(Lod::Mid, |g| {
                    let bar = [v3(lo, a - 0.05), v3(hi, b - 0.11), v3(hi, b - 0.01), v3(lo, a + 0.05)];
                    g.part(Matte).quad(bar, shade);
                    g.part(Matte).quad([bar[3], bar[2], bar[1], bar[0]], shade);
                });
            }
        }
        // The ladder up the inside, as one dark strip, and a rest platform
        // every fourth section (mid range).
        g.lod(Lod::Mid, |g| {
            g.part(Metal).boxed(Vec3::new(hw - 0.3, (foot + y1) * 0.5, 0.0), Vec3::new(0.05, y1 - foot, 0.42), 0.0, steel);
            for k in (3..n).step_by(4) {
                let y = foot + k as f32 * sh;
                g.part(Metal).boxed(Vec3::new(-0.2, y, 0.0), Vec3::new(MAST_W - 0.75, 0.05, MAST_W - 0.2), 0.0, steel);
            }
        });
        // Ties: a collar around the mast and three struts to the frame.
        for (y, to) in &self.ties {
            let len = to.length();
            if len < 0.5 || *y <= foot + 1.0 || *y >= y1 - 3.0 {
                continue;
            }
            let d = *to / len;
            let nrm = Vec2::new(-d.y, d.x);
            let c = hw + 0.14;
            for i in 0..4 {
                let (p, q) = (corner[i] * (c / hw), corner[(i + 1) % 4] * (c / hw));
                g.part(Matte).beam(v3(p, *y), v3(q, *y), 0.2, shade);
            }
            let wall = *to;
            for (from, at) in [(nrm * c + d * c, wall + nrm * 1.6), (-nrm * c + d * c, wall - nrm * 1.6), (d * c, wall)] {
                g.part(Matte).beam(v3(from, *y), v3(at, *y), 0.16, shade);
            }
            // The plate each strut lands on.
            g.part(Metal).boxed(v3(wall - d * 0.06, *y), Vec3::new(0.12, 0.5, 3.6), d.y.atan2(d.x), steel);
        }
        // The climbing frame under the head: a cage a section and a half
        // tall around the mast, its working platform with a guard rail.
        let (c0, c1) = ((y1 - MAST_SECTION * 1.5).max(foot + 0.5), y1 - 0.25);
        let cw = hw + 0.42;
        let cage = [Vec2::new(-cw, -cw), Vec2::new(cw, -cw), Vec2::new(cw, cw), Vec2::new(-cw, cw)];
        for i in 0..4 {
            let (p, q) = (cage[i], cage[(i + 1) % 4]);
            g.part(Matte).beam(v3(p, c0), v3(p, c1), 0.12, shade);
            g.part(Matte).tube(v3(p, c1), v3(q, c1), 0.06, 3, shade);
            g.part(Matte).tube(v3(p, c0), v3(q, c0), 0.06, 3, shade);
        }
        // (the platform narrower on a tight site, as the foundation is)
        let walk = (self.foot * 0.5 - cw).clamp(0.1, 0.75);
        g.part(Metal).boxed(Vec3::new(0.0, c0 - 0.05, 0.0), Vec3::new((cw + walk) * 2.0, 0.08, (cw + walk) * 2.0), 0.0, steel);
        g.lod(Lod::Mid, |g| {
            let r = cw + walk - 0.03;
            let rail = [Vec2::new(-r, -r), Vec2::new(r, -r), Vec2::new(r, r), Vec2::new(-r, r)];
            for i in 0..4 {
                let (p, q) = (rail[i], rail[(i + 1) % 4]);
                g.part(Metal).beam(v3(p, c0 + 1.05), v3(q, c0 + 1.05), 0.05, steel);
                g.part(Metal).beam(v3(p, c0), v3(p, c0 + 1.05), 0.05, steel);
            }
        });
        g
    }

    /// The part that slews: everything from the slewing ring up, in mast
    /// coordinates with the jib along +x.
    pub fn head(&self) -> Geometry {
        let mut g = Geometry::default();
        let rgba = crate::color::rgba;
        let mul = crate::color::mul;
        let paint = rgba(self.paint);
        let shade = rgba(mul(self.paint, 0.82));
        let steel = rgba(self.steel);
        let dark = rgba(crate::color::DARK);
        let hw = MAST_W * 0.5;
        let ring = self.mast_top;
        let jy = self.jib_y();
        let top_y = jy + JIB_DEPTH;
        let apex = Vec3::new(0.25, self.apex_y(), 0.0);
        let (jib, back) = (self.jib, self.counter);
        // The slewing unit: the ring and the platform that turns on it.
        g.part(Metal).cylinder_capped(Vec2::ZERO, hw * 1.25, hw * 1.25, ring - 0.2, ring + 0.45, 8, false, true, steel);
        g.part(Matte).boxed(Vec3::new(0.0, ring + 0.45 + (SLEW_H - 0.45) * 0.5, 0.0), Vec3::new(MAST_W + 0.7, SLEW_H - 0.45, MAST_W + 0.7), 0.0, shade);
        // The cab, hung beside the jib's root: the driver looks down the
        // jib and over the hook.
        let cab = self.cab_centre();
        if self.clear_cab {
            // [r34-builders] The back half shut, a floor and a roof; the
            // front glazed by the renderer, so its operator shows.
            g.part(Matte).boxed(cab + Vec3::new(-0.5, 0.0, 0.0), Vec3::new(0.9, 2.0, 1.45), 0.0, rgba([0.86, 0.86, 0.83]));
            g.part(Matte).boxed(cab + Vec3::new(0.0, -0.97, 0.0), Vec3::new(1.9, 0.06, 1.45), 0.0, rgba(crate::color::DARK));
            for z in [-0.7f32, 0.7] {
                g.part(Matte).boxed(cab + Vec3::new(0.92, 0.0, z), Vec3::new(0.06, 2.0, 0.06), 0.0, rgba([0.86, 0.86, 0.83]));
            }
        } else {
            g.part(Matte).boxed(cab, Vec3::new(1.9, 2.0, 1.45), 0.0, rgba([0.86, 0.86, 0.83]));
            g.part(Glass).boxed(cab + Vec3::new(0.52, 0.12, 0.0), Vec3::new(0.92, 1.3, 1.49), 0.0, rgba(self.glass));
            g.part(Glass).boxed(cab + Vec3::new(0.3, -0.72, 0.0), Vec3::new(1.2, 0.6, 1.2), 0.0, rgba(self.glass));
        }
        g.part(Matte).boxed(cab + Vec3::new(0.0, 1.04, 0.0), Vec3::new(2.0, 0.1, 1.55), 0.0, paint);
        // The tower top: an A-frame over the head, the pendants' anchor.
        for (x, z) in [(-hw, -hw), (hw, -hw), (hw, hw), (-hw, hw)] {
            g.part(Matte).beam(Vec3::new(x, jy, z), apex + Vec3::new(x.signum() * 0.18, 0.0, z.signum() * 0.18), 0.16, paint);
        }
        let mid = (jy + apex.y) * 0.5;
        let k = 0.5;
        let m = |x: f32, z: f32| Vec3::new(x * k + apex.x * (1.0 - k), mid, z * k);
        for (a, b) in [((-hw, -hw), (hw, -hw)), ((hw, -hw), (hw, hw)), ((hw, hw), (-hw, hw)), ((-hw, hw), (-hw, -hw))] {
            g.part(Matte).beam(m(a.0, a.1), m(b.0, b.1), 0.08, shade);
        }
        // The jib: two bottom chords (the trolley's rails) and a top chord,
        // laced in panels; the top chord comes down to the nose.
        let x0 = hw + 0.15;
        let nose = jib;
        let taper_from = (jib - JIB_PANEL * 2.0).max(x0 + JIB_PANEL);
        let top_at = |x: f32| if x <= taper_from { top_y } else { top_y - (JIB_DEPTH - 0.55) * ((x - taper_from) / (nose - taper_from).max(0.1)).clamp(0.0, 1.0) };
        for z in [-JIB_HALF_W, JIB_HALF_W] {
            g.part(Matte).beam(Vec3::new(-hw, jy, z), Vec3::new(nose, jy, z), 0.14, paint);
        }
        g.part(Matte).beam(Vec3::new(0.0, top_y, 0.0), Vec3::new(taper_from, top_y, 0.0), 0.16, paint);
        g.part(Matte).beam(Vec3::new(taper_from, top_y, 0.0), Vec3::new(nose, top_at(nose), 0.0), 0.16, paint);
        let panels = (((nose - x0) / JIB_PANEL).round() as i32).max(2);
        let pl = (nose - x0) / panels as f32;
        for i in 0..panels {
            let (xa, xb) = (x0 + i as f32 * pl, x0 + (i + 1) as f32 * pl);
            let xm = (xa + xb) * 0.5;
            let t = Vec3::new(xm, top_at(xm), 0.0);
            for z in [-JIB_HALF_W, JIB_HALF_W] {
                // Flat bars, seen from both sides (as the mast's lacing).
                for (p, q) in [(Vec3::new(xa, jy, z), t), (t, Vec3::new(xb, jy, z))] {
                    let up = Vec3::Y * 0.05;
                    let bar = [p - up, q - up, q + up, p + up];
                    g.part(Matte).quad(bar, shade);
                    g.part(Matte).quad([bar[3], bar[2], bar[1], bar[0]], shade);
                }
            }
            g.part(Matte).tube(Vec3::new(xb, jy, -JIB_HALF_W), Vec3::new(xb, jy, JIB_HALF_W), 0.045, 3, shade);
        }
        // The nose: the rope's return sheave.
        g.part(Metal).boxed(Vec3::new(nose - 0.1, jy + 0.3, 0.0), Vec3::new(0.5, 0.6, JIB_HALF_W * 2.0 + 0.2), 0.0, steel);
        // The counter-jib: a walkway deck with handrails, the hoist winch
        // house on it, the counterweight slabs hung at its end.
        g.part(Matte).boxed(Vec3::new(-(back + hw) * 0.5, jy - 0.05, 0.0), Vec3::new(back - hw, 0.38, 1.5), 0.0, paint);
        for z in [-0.78f32, 0.78] {
            g.part(Metal).beam(Vec3::new(-hw - 0.2, jy + 1.15, z), Vec3::new(-back, jy + 1.15, z), 0.05, steel);
            let posts = ((back - hw) / 3.6).ceil().max(1.0) as i32;
            for i in 0..=posts {
                let x = -hw - 0.2 - (back - hw - 0.2) * i as f32 / posts as f32;
                g.part(Metal).beam(Vec3::new(x, jy + 0.14, z), Vec3::new(x, jy + 1.15, z), 0.05, steel);
            }
        }
        let winch = -(hw + (back - hw) * 0.42);
        g.part(Matte).boxed(Vec3::new(winch, jy + 0.95, 0.0), Vec3::new((back * 0.24).clamp(1.6, 2.8), 1.6, 1.25), 0.0, rgba([0.80, 0.80, 0.78]));
        g.part(Metal).cylinder_capped(Vec2::new(winch + (back * 0.12).clamp(0.8, 1.4) + 0.55, 0.0), 0.42, 0.42, jy + 0.14, jy + 1.0, 8, false, true, steel);
        let slabs = ((jib / 11.0).round() as i32).clamp(2, 6);
        for i in 0..slabs {
            let x = -back + 0.35 + i as f32 * 0.62;
            g.part(Concrete).boxed(Vec3::new(x, jy - 0.95, 0.0), Vec3::new(0.5, 2.3, 1.9), 0.0, rgba(self.concrete));
        }
        // Pendant bars: the apex to the jib (two points) and to the
        // counter-jib's end.
        for x in [jib * 0.38, jib * 0.74] {
            g.part(Matte).tube(apex, Vec3::new(x, top_at(x) + 0.06, 0.0), 0.04, 4, dark);
        }
        for z in [-0.6f32, 0.6] {
            g.part(Matte).tube(apex, Vec3::new(-back + 0.4, jy + 0.2, z), 0.04, 4, dark);
        }
        // The trolley on the bottom chords, the ropes and the hook block.
        let tx = (x0 + 1.5 + (nose - x0 - 3.0) * self.trolley.clamp(0.0, 1.0)).min(nose - 1.0);
        g.part(Matte).boxed(Vec3::new(tx, jy - 0.25, 0.0), Vec3::new(1.5, 0.3, JIB_HALF_W * 2.0 + 0.3), 0.0, dark);
        let hook_y = self.hook_y.min(jy - 2.5);
        for z in [-0.2f32, 0.2] {
            g.part(Matte).tube(Vec3::new(tx, jy - 0.4, z), Vec3::new(tx, hook_y + 0.4, z), 0.022, 4, dark);
        }
        g.part(Matte).boxed(Vec3::new(tx, hook_y, 0.0), Vec3::new(0.34, 0.85, 0.6), 0.0, rgba(self.hi_vis));
        g.part(Metal).boxed(Vec3::new(tx, hook_y - 0.6, 0.0), Vec3::new(0.14, 0.4, 0.14), 0.0, dark);
        match self.load {
            CraneLoad::None => {}
            CraneLoad::Bundle(yaw) => {
                let y = hook_y - 2.3;
                g.part(Metal).boxed(Vec3::new(tx, y, 0.0), Vec3::new(3.6, 0.5, 1.0), yaw, steel);
                let (s, c) = yaw.sin_cos();
                for e in [-1.3f32, 1.3] {
                    g.part(Matte).tube(Vec3::new(tx, hook_y - 0.8, 0.0), Vec3::new(tx + e * c, y + 0.25, e * s), 0.02, 4, dark);
                }
            }
            CraneLoad::Skip => {
                let y = hook_y - 2.0;
                g.part(Metal).cylinder_capped(Vec2::new(tx, 0.0), 0.35, 0.75, y - 0.7, y + 0.5, 8, true, false, rgba(mul(self.paint, 0.9)));
                for (dx, dz) in [(0.6f32, 0.0f32), (-0.6, 0.0), (0.0, 0.6), (0.0, -0.6)] {
                    g.part(Matte).tube(Vec3::new(tx, hook_y - 0.8, 0.0), Vec3::new(tx + dx, y + 0.5, dz), 0.02, 4, dark);
                }
            }
        }
        // Aviation lights: the apex, the nose, the counter-jib's end.
        let light = rgba(self.light);
        g.part(Glow).boxed(apex + Vec3::Y * 0.35, Vec3::splat(0.34), 0.0, light);
        g.part(Glow).boxed(Vec3::new(nose - 0.1, top_at(nose) + 0.3, 0.0), Vec3::splat(0.3), 0.0, light);
        g.part(Glow).boxed(Vec3::new(-back + 0.2, jy + 1.35, 0.0), Vec3::splat(0.26), 0.0, light);
        g
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(g: &Geometry) -> (Vec3, Vec3) {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        let mut g = g.clone();
        for (_, m) in g.meshes_mut() {
            for p in &m.positions {
                lo = lo.min(Vec3::from(*p));
                hi = hi.max(Vec3::from(*p));
            }
        }
        (lo, hi)
    }

    /// The crane's parts are where a real one has them, at real sizes.
    #[test]
    fn a_tower_crane_has_real_proportions() {
        let pal = Palette::default();
        let mut crane = TowerCrane::new(&pal, [0.9, 0.4, 0.05], 48.0, 45.0);
        crane.load = CraneLoad::Skip;
        let (mast, head) = (crane.mast(), crane.head());
        let (mlo, mhi) = bounds(&mast);
        // The mast: on the ground, up to the slewing ring, 1.75 m across
        // its legs with a foundation wider than it.
        assert!(mlo.y.abs() < 0.01 && (mhi.y - 48.0).abs() < 0.2, "mast {mlo:?}..{mhi:?}");
        assert!(mhi.x > MAST_W * 0.5 + 1.0 && mhi.x < 4.0);
        let (hlo, hhi) = bounds(&head);
        // The head: the jib 45 m out along +x, the counter-jib about a
        // third of it behind, the apex 5 to 9 m over the jib, the hook
        // under the jib, nothing below the hook's load.
        assert!((hhi.x - 45.0).abs() < 0.5, "jib to {}", hhi.x);
        assert!(hlo.x < -12.0 && hlo.x > -17.0, "counter-jib to {}", hlo.x);
        let over = hhi.y - crane.jib_y();
        assert!((5.0..=10.0).contains(&over), "apex {over} m over the jib");
        assert!(hlo.y > 30.0 && hlo.y < crane.jib_y() - 8.0, "hook and load at {}", hlo.y);
        assert!(hhi.z < 3.5 && hlo.z > -3.5, "the head is slim: {}..{}", hlo.z, hhi.z);
        // A light for aircraft at the apex, the nose and the tail.
        assert_eq!(head.get(Glow).positions.len(), 3 * 24);
        // Cheap enough for a dozen on screen.
        assert!(head.triangle_count() < 2500, "head {}", head.triangle_count());
        assert!(mast.base_triangle_count() < 1600 && mast.triangle_count() < 3200, "mast {} / {}", mast.base_triangle_count(), mast.triangle_count());
    }

    /// A short mast stands free; a tall one is tied to finished frame only.
    #[test]
    fn tall_masts_are_tied_to_the_building() {
        let pal = Palette::default();
        let short = TowerCrane::new(&pal, [0.9, 0.4, 0.05], 40.0, 40.0);
        assert!(short.tie_heights(30.0).is_empty());
        let mut tall = TowerCrane::new(&pal, [0.9, 0.4, 0.05], 96.0, 40.0);
        let ys = tall.tie_heights(80.0);
        assert_eq!(ys, vec![22.0, 40.0, 58.0, 76.0]);
        let free = tall.mast().triangle_count();
        tall.ties = ys.iter().map(|y| (*y, Vec2::new(0.0, 3.5))).collect();
        assert!(tall.mast().triangle_count() > free, "the ties are drawn");
        // A crane riding a core starts up there, on a grillage.
        let mut jump = TowerCrane::new(&pal, [0.9, 0.4, 0.05], 222.0, 50.0);
        jump.mast_from = 196.0;
        jump.on_deck = true;
        let (lo, _) = bounds(&jump.mast());
        assert!((lo.y - 196.0).abs() < 0.01);
    }
}
