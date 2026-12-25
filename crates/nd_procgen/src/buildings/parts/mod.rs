//! The parts toolkit every style is assembled from: footprint helpers,
//! facades, roofs, site furniture and props. Everything is placed in parcel
//! coordinates through the [`Frame`], except the `*_world` variants used by
//! the street generator (and by parks and rail, which lay out from world
//! polygons and pass [`Frame::world`]).
//!
//! Flat detail that is only ever seen from one side (panes, frames, signs,
//! stains, painted lines) is a [`decal`]: one quad lifted a few centimetres
//! off its wall, not a closed box. A box spends twelve triangles where two
//! do the job, and a tower has thousands of these.

use super::{Ctx, Face, Frame};
use crate::depth::{FRAME, PANE};
use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::surface::{Geometry, Lod, Surface};
use glam::{Vec2, Vec3};
use nd_sim::zoning::{point_in_polygon, polygon_area, polygon_centroid};
use rand::Rng;

use Surface::*;

// ── colours and chance ───────────────────────────────────────────────────────

/// Lot-local (u, y, v).
pub fn p3(u: f32, y: f32, v: f32) -> Vec3 {
    Vec3::new(u, y, v)
}

/// `random_bool` with the probability clamped: rule files and wear
/// arithmetic can produce chances a little over one, and `random_bool`
/// panics on them.
pub fn coin(rng: &mut impl Rng, p: f32) -> bool {
    let p = if p.is_finite() { p.clamp(0.0, 1.0) } else { 0.0 };
    rng.random_bool(p as f64)
}

/// Vertex alpha at or above this marks a window light in the Glow mesh; the
/// fraction above it is the window's rank in `0..1`. The renderer lights a
/// building's windows whose rank is below its lit share and swaps the mark
/// for that share's lookup (opaque glow ignores alpha anyway).
pub const WINDOW_LIGHT_MARK: f32 = 2.0;
/// [w1-render] Vertex alpha marking a landmark's neon in the Glow mesh:
/// the renderer dims it by day like the signs (it is drawn far brighter, to
/// carry at night, and glared on through the afternoon).
pub const NEON_MARK: f32 = 1.5;
/// Vertex alpha marking glow lit only after dark (an observatory's beam):
/// the renderer leaves it out by day.
pub const NIGHT_MARK: f32 = 1.75;

/// Mark the glow drawn since vertex `from` with `mark` ([`NEON_MARK`],
/// [`NIGHT_MARK`]), leaving window lights and anything marked already.
pub fn mark_glow(g: &mut Geometry, from: usize, mark: f32) {
    for c in g.part(Glow).colors.iter_mut().skip(from) {
        // [r17-logos] An ad frame's mark (below zero) stays.
        if c[3] >= 0.0 && c[3] < NEON_MARK - 0.01 {
            c[3] = mark;
        }
    }
}

pub use crate::depth::LIGHT_GLASS_BEHIND;

/// What fills one window opening.
#[derive(Clone, Copy, Debug)]
pub enum Pane {
    /// A light in this colour (switched by the renderer with dynamic lights).
    Lit([f32; 3]),
    /// Dark glass.
    Dark,
    /// Plywood over the opening.
    Boarded,
}

impl Face {
    /// One window opening `w` by `h`, centred `t` along the face at height
    /// `y` and `d` proud of it: a light (through [`window_light`]), dark
    /// glass or plywood. Every facade's glazing goes through here, so the
    /// light's dark glass, its mark and the depths are decided in one place.
    #[allow(clippy::too_many_arguments)]
    pub fn glaze(&self, g: &mut Geometry, c: &Ctx, t: f32, y: f32, d: f32, w: f32, h: f32, pane: Pane) {
        let f = &c.frame;
        match pane {
            Pane::Lit(col) => window_light(g, c, |g| self.decal(g, f, Glow, t, y, d, w, h, col)),
            Pane::Dark => self.decal(g, f, Glass, t, y, d, w, h, c.palette.glass_dark),
            Pane::Boarded => self.decal(g, f, Wood, t, y, d, w, h, c.palette.plywood),
        }
    }

    /// A window's frame: `pad` wider and taller than its opening, at the
    /// frame depth.
    #[allow(clippy::too_many_arguments)]
    pub fn window_frame(&self, g: &mut Geometry, c: &Ctx, t: f32, y: f32, w: f32, h: f32, pad: f32, color: [f32; 3]) {
        self.decal(g, &c.frame, Matte, t, y, crate::depth::FRAME, w + pad, h + pad, color);
    }

    /// [r20-photo] A window's reveal: a surround `border` wide standing
    /// `depth` proud of the wall round a `w` by `h` opening, with its inner
    /// returns (the jambs, head and sill board, a shade darker) running back
    /// to just behind the glass, so the pane (at [`PANE`]) reads as set into
    /// the wall instead of stuck on it. 16 triangles (the outer edges, a
    /// sliver at this depth, are left out), drawn in the current detail
    /// layer (callers put it in `Lod::Near`; the flat [`Face::window_frame`]
    /// stays in the base mesh for distance). Not drawn on a face that already
    /// stands more than 0.25 m past its lot's edge (nothing more may lean
    /// out there: the AC units and cages keep off it too).
    #[allow(clippy::too_many_arguments)]
    pub fn reveal(&self, g: &mut Geometry, c: &Ctx, t: f32, y: f32, w: f32, h: f32, border: f32, depth: f32, color: [f32; 3]) {
        self.reveal_shaded(g, c, t, y, w, h, border, depth, Matte, color, [0.72, 0.72, 0.864], false);
    }

    /// [r41-districts] A window's reveal deep enough to read from a few
    /// blocks off ([`DEEP_REVEAL`], 18.7 cm): the same surround and returns
    /// as [`Face::reveal`], the head's return in deep shadow, the jambs half
    /// lit, the sill board catching the sky, and the shadow the head and
    /// one jamb cast on the glass (a dark band across the top of the pane
    /// and down its side, [`REVEAL_SHADOW`]): from a few blocks off the
    /// returns are slivers and that shadow is what tells a hole in the wall
    /// from a square stuck on it. Callers draw it in `Lod::Mid` (through
    /// [`deep_window`] or on its own); pass the wall's own colour as
    /// `color` where the reveal is the wall's thickness (brick, render,
    /// stone) and the frame's where it is a cased surround. `finish` is
    /// the surround's surface and colour: the wall's own (`Brick`, `Stone`,
    /// `Plaster`) where the reveal is the wall's thickness, so its texture
    /// carries on round the opening, `Matte` for a painted or cased frame.
    /// The surround is closed: its outer edges return to the wall (at this
    /// depth an open edge read as a plate floating off the wall), on the
    /// floors the street sees (`REVEAL_UP_TO`).
    #[allow(clippy::too_many_arguments)]
    pub fn deep_reveal(&self, g: &mut Geometry, c: &Ctx, t: f32, y: f32, w: f32, h: f32, border: f32, finish: (Surface, [f32; 3])) {
        if w <= 0.05 || h <= 0.05 || c.reach_out(self) < -0.25 {
            return;
        }
        // Closed up to the floors the street sees (`REVEAL_UP_TO`): higher
        // up a tower the outer edges are slivers no one sees, and there are
        // hundreds of windows.
        let closed = y - h * 0.5 < REVEAL_UP_TO;
        self.reveal_shaded(g, c, t, y, w, h, border, DEEP_REVEAL, finish.0, finish.1, [0.3, 0.48, 0.85], closed);
        // The cast shadow: as deep as the reveal under a high sun (about
        // 0.2 m, a fifth of a small pane at most) across the head, a third
        // of that down the jamb, which side from the face's bearing.
        let f = &c.frame;
        let (sh, sw) = ((DEEP_REVEAL + 0.03).min(h * 0.2), (DEEP_REVEAL * 0.45).min(w * 0.12));
        let side = if self.out.x + self.out.y >= 0.0 { -1.0 } else { 1.0 };
        let shade = mul(c.palette.glass_dark, 0.45);
        self.decal(g, f, Matte, t, y + h * 0.5 - sh * 0.5, REVEAL_SHADOW, w, sh, shade);
        self.decal(g, f, Matte, t + side * (w - sw) * 0.5, y - sh * 0.5, REVEAL_SHADOW, sw, h - sh, shade);
    }

    /// A reveal in surface `s` with its returns shaded `shade` of the
    /// surround: head, jambs, sill board; with `closed` also the four outer
    /// edges back to the wall (8 triangles).
    #[allow(clippy::too_many_arguments)]
    fn reveal_shaded(&self, g: &mut Geometry, c: &Ctx, t: f32, y: f32, w: f32, h: f32, border: f32, depth: f32, s: Surface, color: [f32; 3], shade: [f32; 3], closed: bool) {
        if w <= 0.05 || h <= 0.05 || border <= 0.0 || depth <= PANE || c.reach_out(self) < -0.25 {
            return;
        }
        let f = &c.frame;
        let along = f.dir3(self.tangent);
        let out = f.dir3(self.out);
        let p = |u: f32, v: f32, d: f32| f.at2(self.at(t + u, d), y + v);
        let (hw, hh) = (w * 0.5, h * 0.5);
        let (ow, oh) = (hw + border, hh + border);
        let face_col = rgba(color);
        let inner = rgba(mul(color, shade[0]));
        let jamb = rgba(mul(color, shade[1]));
        let board = rgba(mul(color, shade[2]));
        let back = PANE - 0.012;
        let m = g.part(s);
        // The surround's front: head, sill board, then the two jambs between.
        m.quad_facing([p(-ow, hh, depth), p(ow, hh, depth), p(ow, oh, depth), p(-ow, oh, depth)], out, face_col);
        m.quad_facing([p(-ow, -oh, depth), p(ow, -oh, depth), p(ow, -hh, depth), p(-ow, -hh, depth)], out, face_col);
        m.quad_facing([p(-ow, -hh, depth), p(-hw, -hh, depth), p(-hw, hh, depth), p(-ow, hh, depth)], out, face_col);
        m.quad_facing([p(hw, -hh, depth), p(ow, -hh, depth), p(ow, hh, depth), p(hw, hh, depth)], out, face_col);
        // The returns into the opening, back to the glass.
        m.quad_facing([p(-hw, hh, back), p(hw, hh, back), p(hw, hh, depth), p(-hw, hh, depth)], -Vec3::Y, inner);
        m.quad_facing([p(-hw, -hh, back), p(hw, -hh, back), p(hw, -hh, depth), p(-hw, -hh, depth)], Vec3::Y, board);
        m.quad_facing([p(-hw, -hh, back), p(-hw, hh, back), p(-hw, hh, depth), p(-hw, -hh, depth)], along, jamb);
        m.quad_facing([p(hw, -hh, back), p(hw, hh, back), p(hw, hh, depth), p(hw, -hh, depth)], -along, jamb);
        if closed {
            // The outer edges, from just inside the wall to the front: the
            // top catching the sky, the sides half lit, the underside dark.
            // (6 mm inside the surround's edge: a window at a corner keeps
            // its return out of the next wall's plane.)
            let wall = -0.01;
            let (ow, oh) = (ow - 0.006, oh - 0.006);
            let (top, side, under) = (rgba(mul(color, shade[2])), rgba(mul(color, shade[1])), rgba(mul(color, shade[0])));
            m.quad_facing([p(-ow, oh, wall), p(ow, oh, wall), p(ow, oh, depth), p(-ow, oh, depth)], Vec3::Y, top);
            m.quad_facing([p(-ow, -oh, wall), p(ow, -oh, wall), p(ow, -oh, depth), p(-ow, -oh, depth)], -Vec3::Y, under);
            m.quad_facing([p(-ow, -oh, wall), p(-ow, oh, wall), p(-ow, oh, depth), p(-ow, -oh, depth)], -along, side);
            m.quad_facing([p(ow, -oh, wall), p(ow, oh, wall), p(ow, oh, depth), p(ow, -oh, depth)], along, side);
        }
    }
}

/// Draw a window light with `emit` (which adds Glow). With
/// [`Ctx::dynamic_lights`] the new glow vertices are marked with
/// [`WINDOW_LIGHT_MARK`] plus a rank hashed from their position, and a
/// copy in dark glass is laid just behind them, so the window still reads as
/// glazing when the renderer switches the light off. Without it this is
/// just `emit`.
pub fn window_light(g: &mut Geometry, c: &Ctx, emit: impl FnOnce(&mut Geometry)) {
    let (vstart, istart) = (g.get(Glow).positions.len(), g.get(Glow).indices.len());
    emit(g);
    if g.get(Glow).positions.len() == vstart {
        return;
    }
    // [r25-art] The lamp of the room behind it: the colour of real light
    // for the building's use, at the brightness the style drew.
    if c.room_light != super::RoomLight::Own {
        let glow = g.part(Glow);
        let at = glow.positions[vstart];
        let low = glow.positions[vstart..].iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        for col in &mut glow.colors[vstart..] {
            let t = c.room_light.tint(c.seed, at, low, c.light_accent, [col[0], col[1], col[2]]);
            *col = [t[0], t[1], t[2], col[3]];
        }
    }
    if !c.dynamic_lights {
        return;
    }
    let (glow, glass) = glow_and_glass(g);
    let rank = crate::hash::rank01(glow.positions[vstart]);
    for col in &mut glow.colors[vstart..] {
        col[3] = WINDOW_LIGHT_MARK + rank;
    }
    // The dark glass copy goes straight onto the glass mesh, no temporary.
    let dark = rgba(c.palette.glass_dark);
    let base = glass.positions.len() as u32;
    for i in vstart..glow.positions.len() {
        let (p, n) = (glow.positions[i], glow.normals[i]);
        glass.positions.push([p[0] - n[0] * LIGHT_GLASS_BEHIND, p[1] - n[1] * LIGHT_GLASS_BEHIND, p[2] - n[2] * LIGHT_GLASS_BEHIND]);
        glass.normals.push(n);
        glass.colors.push(dark);
        glass.uvs.push(glow.uvs[i]);
        glass.tangents.push(glow.tangents[i]);
    }
    glass.indices.extend(glow.indices[istart..].iter().map(|i| i - vstart as u32 + base));
}

/// The glow and glass meshes of a geometry, both borrowed at once.
fn glow_and_glass(g: &mut Geometry) -> (&mut MeshData, &mut MeshData) {
    let (a, b) = (Glow.index(), Glass.index());
    if a < b {
        let (lo, hi) = g.parts.split_at_mut(b);
        (&mut lo[a], &mut hi[0])
    } else {
        let (lo, hi) = g.parts.split_at_mut(a);
        (&mut hi[0], &mut lo[b])
    }
}

pub use crate::color::{mix, mul, pick, rgba, CHARCOAL, DARK};

/// A red aviation light: a glowing cube of side `size` centred on the world
/// point `at`, square to the world axes.
pub fn aviation_light(g: &mut Geometry, pal: &Palette, at: Vec3, size: f32) {
    g.part(Glow).boxed(at, Vec3::splat(size), 0.0, rgba(pal.aviation_light));
}

/// A red aviation light at lot-local (u, y, v), turned with the frame.
#[allow(clippy::too_many_arguments)]
pub fn aviation_light_local(g: &mut Geometry, f: &Frame, pal: &Palette, u: f32, y: f32, v: f32, size: f32) {
    f.bx(g, Glow, u, y, v, Vec3::splat(size), pal.aviation_light);
}

pub(crate) use super::kit::{fence, fence_lot, fence_lot_open, fence_poly, gate, hedge};

mod polygons;
mod solids;
mod facades;
mod roofs;
mod site;
mod plant;
mod boxes;
mod props;
mod basin;
mod graffiti;
mod ground;
// [r41-industry] industrial fixtures (docks, doors, roof kit, ladders, racks)
mod industry;
// [r41-industry] walls that read as material, windows set into them (Mid)
mod wall_dress;

pub use polygons::*;
pub use solids::*;
pub use facades::*;
pub use roofs::*;
pub use site::*;
pub use plant::*;
pub use boxes::*;
pub use props::*;
pub use basin::*;
pub use graffiti::*;
pub use ground::*;
pub use industry::*;
pub use wall_dress::*;
