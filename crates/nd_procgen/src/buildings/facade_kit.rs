//! [r41-shops] Wall depth and wall grain for the shop, downtown and tower
//! family (the second pass). Harvey on the first pass's sheets: up close the
//! change was real, but from a few blocks off the buildings looked the same,
//! the windows flat squares and every wall one flat color. This kit is what
//! reads from there:
//!
//! - **Openings** (`Lod::Mid`): a punched window gets a lintel over it and
//!   the shadow its head and one jamb throw into the opening (a dark band
//!   over the top of the glass and down one side); a window band gets its
//!   mullions standing proud and the head's shadow along it. With the sill
//!   and the reveal the generic windows already draw, the glass reads as set
//!   back into the wall.
//! - **Wall grain** (`Lod::Mid` for what reads from a few blocks: spandrel
//!   panels in their own tone, patch repairs, rain streaks under ledges;
//!   `Lod::Near` for the joints between panels or stone courses and the
//!   hairline cracks of render).
//! - **Courses** (`Lod::Mid`): string courses round a block; **crowns**
//!   (base mesh, for the silhouette): a cornice with its fascia and, in
//!   `Lod::Mid`, a row of modillions under it.
//! - **Roof drains** (`Lod::Mid`): scupper boxes and downpipes off a flat
//!   roof down the back and side walls.
//!
//! Every pick is a hash of the building's seed and the place (never the
//! style's stream), so a style that adds this keeps everything else it drew.

use super::parts::*;
use super::tower_kit::pick01;
use super::{Ctx, Face};
use crate::depth::PANE;
use crate::surface::{Geometry, Lod, Surface, Surface::*};
use glam::{Vec2, Vec3};

/// Where the shadows in an opening lie: 4.2 mm in front of the glass (off
/// the centimetre grid, behind the reveal's front at 9.3 cm).
pub(crate) const SHADE_D: f32 = PANE + 0.0042;
/// The shadow in an opening: near black with a little sky in it.
const SHADE: [f32; 3] = [0.035, 0.04, 0.047];
/// Wall decals of this kit, between the wall and the grime (2 cm): patch
/// repairs, spandrels, streaks and joints, each on its own layer at least
/// 0.6 mm apart and clear of the styles' own wall layers (1.2 to 1.6 cm:
/// lintels, frames, signs; 1.8 cm: the Deco spandrels; 2 cm: the grime)
/// by at least 0.6 mm.
const PATCH_D: f32 = 0.0167;
const STREAK_D: f32 = 0.0173;
/// The short streak under a window's sill (its own layer: it crosses the
/// wall's long streaks in another tone).
const SILL_STREAK_D: f32 = 0.0188;
const JOINT_D: f32 = 0.0194;

/// A salt for a face from its middle and a height.
fn salt(face: &Face, y: f32) -> u64 {
    let m = face.mid();
    (((m.x * 8.0) as i32 as u32 as u64) << 32) ^ ((m.y * 8.0) as i32 as u32 as u64) ^ (((y * 4.0) as i32 as u64) << 50)
}

/// One punched opening `w` by `h` centred (`t`, `y`) on `face` whose reveal
/// border is `border`: the shadow its head throws across the top of the
/// glass and its jamb down one side (the same side all over a building, as
/// the sun throws it), and with `lintel` a lintel standing 13 cm proud over
/// the reveal (all `Lod::Mid`). Up close (`Lod::Near`) now and then a rain
/// streak runs down from the sill's end.
#[allow(clippy::too_many_arguments)]
pub(crate) fn opening(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, border: f32, lintel: Option<(Surface, [f32; 3])>) {
    if w < 0.3 || h < 0.3 || c.reach_out(face) < -0.25 {
        return;
    }
    let f = &c.frame;
    let hh = h * 0.5;
    let side = if nd_sim::hash::mix(c.seed, 0x51DE) % 2 == 0 { -1.0 } else { 1.0 };
    g.lod(Lod::Mid, |g| {
        let sh = (h * 0.2).min(0.45);
        face.decal(g, f, Matte, t, y + hh - sh * 0.5, SHADE_D, w, sh, SHADE);
        let sw = (w * 0.1).min(0.16);
        face.decal(g, f, Matte, t + side * (w - sw) * 0.5, y - sh * 0.5, SHADE_D, sw, h - sh, mul(SHADE, 1.4));
        if let Some((s, col)) = lintel {
            face.bx(g, f, s, t, y + hh + border + 0.1, 0.06, Vec3::new(w + 2.0 * border + 0.16, 0.2, 0.14), col);
        }
    });
    let k = salt(face, y) ^ ((t * 16.0) as i32 as u64);
    if pick01(c, k, 0x57) < 0.25 + 0.5 * c.wear {
        // The streak stops 5 cm above the ground (a low opening's is short or none).
        let top = y - hh - border - 0.1;
        let len = (0.4 + 1.4 * pick01(c, k, 0x58)).min(top - 0.05);
        let at = t + (pick01(c, k, 0x59) - 0.5) * w;
        if len > 0.2 {
            g.lod(Lod::Near, |g| face.decal(g, f, Matte, at, top - len * 0.5, SILL_STREAK_D, 0.09, len, [0.16, 0.15, 0.14]));
        }
    }
}

/// The openings of the windows [`windows`] lays on `face` with `spec`
/// (the same layout, worked out again: no draw from any stream).
#[allow(clippy::too_many_arguments)]
pub(crate) fn windows_depth(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, spec: &WindowSpec, lintel: Option<(Surface, [f32; 3])>) {
    let usable = face.len - 1.4;
    let count = (usable / spec.spacing).floor() as i32;
    if count < 1 || floors < 1 {
        return;
    }
    let step = usable / count as f32;
    let w = spec.w.min(step * 0.8);
    let border = (0.12f32).min((step - w) * 0.35).max(0.04);
    for k in 0..floors {
        let y = y0 + k as f32 * fh + spec.sill + spec.h * 0.5;
        for i in 0..count {
            let t = -usable * 0.5 + (i as f32 + 0.5) * step;
            opening(g, c, face, t, y, w, spec.h, border, lintel);
        }
    }
}

/// The bands [`band_windows`] lays on `face` (same layout): mullions
/// standing 11 cm proud every `module` metres and the head's shadow along
/// the band (`Lod::Mid`); with `spandrel`, the wall between the bands in its
/// own panels of that tone with a joint now and then (`Lod::Mid`; the
/// joints `Lod::Near`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn band_depth(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, module: f32, mullion: [f32; 3], spandrel: Option<[f32; 3]>) {
    if face.len < 2.0 || floors < 1 || c.reach_out(face) < -0.25 {
        return;
    }
    let f = &c.frame;
    let len = face.len * 0.92;
    let bh = fh * 0.46;
    let n = ((len / module).round() as i32).max(1);
    let m = len / n as f32;
    let s0 = salt(face, y0);
    g.lod(Lod::Mid, |g| {
        for k in 0..floors {
            let y = y0 + k as f32 * fh + fh * 0.55;
            face.decal(g, f, Matte, 0.0, y + bh * 0.5 - bh * 0.09, SHADE_D, len, bh * 0.18, SHADE);
            // Mullions as lines on the glass (a box each cost 12 triangles a
            // bay a floor: 45k on a twin slab); the head's shadow carries
            // the depth.
            for i in 1..n {
                let t = -len * 0.5 + i as f32 * m;
                face.decal(g, f, Matte, t, y, SHADE_D + 0.0015, 0.08, bh - 0.03, mullion);
            }
            if let Some(col) = spandrel {
                // From over this band's reveal to under the next one's.
                let lo = y + bh * 0.5 + 0.08;
                let hi = y + fh - bh * 0.5 - 0.08;
                if hi - lo > 0.3 && k + 1 < floors {
                    let tone = 0.9 + 0.2 * pick01(c, s0, k as u64);
                    face.decal(g, f, Matte, 0.0, (lo + hi) * 0.5, PATCH_D, len, hi - lo, mul(col, tone));
                }
            }
        }
    });
    if spandrel.is_some() {
        g.lod(Lod::Near, |g| {
            let joints = ((len / (module * 2.0)).round() as i32).max(1);
            for k in 0..floors.saturating_sub(1) {
                let y = y0 + k as f32 * fh + fh * 0.55;
                let (lo, hi) = (y + bh * 0.5 + 0.08, y + fh - bh * 0.5 - 0.08);
                if hi - lo <= 0.3 {
                    continue;
                }
                for j in 1..joints {
                    let t = -len * 0.5 + j as f32 * len / joints as f32;
                    face.decal(g, f, Matte, t, (lo + hi) * 0.5, JOINT_D, 0.025, hi - lo, [0.1, 0.1, 0.1]);
                }
            }
        });
    }
}

/// What a wall is made of, for [`wall_grain`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Grain {
    /// Render: patch repairs in a fresher tone (mid), hairline cracks from
    /// the corners of openings (near).
    Render,
    /// Precast or cladding panels `w` by `h`: the joints (near) and now and
    /// then a panel in another tone (mid).
    Panels(f32, f32),
    /// Stone in courses `h` high: the bed joints (near) and darker stones
    /// here and there (mid).
    Courses(f32),
    /// Brick: repointed patches and a soot-darkened patch (mid).
    Brick,
}

/// The grain of a wall on `face` from `y0` to `y1` in `wall`'s tone, and
/// the rain's streaks down from its top (mid): what makes it read as a
/// material and not one flat color from a few blocks.
pub(crate) fn wall_grain(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, y1: f32, wall: [f32; 3], grain: Grain) {
    if face.len < 2.5 || y1 - y0 < 1.5 || c.reach_out(face) < -0.25 {
        return;
    }
    let f = &c.frame;
    let s0 = salt(face, y0) ^ 0x6A1;
    let h = y1 - y0;
    let half = face.len * 0.5 - 0.15;
    g.lod(Lod::Mid, |g| {
        // Rain streaks down from the top, more on a worn wall.
        let streaks = ((face.len / 6.0) * (0.6 + 1.6 * c.wear)).ceil() as i32;
        for s in 0..streaks.min(8) {
            let t = (pick01(c, s0, s as u64) - 0.5) * 2.0 * (half - 0.4);
            let len = (0.15 + 0.5 * pick01(c, s0, 0x100 + s as u64)) * h.min(18.0);
            let w = 0.25 + 0.6 * pick01(c, s0, 0x200 + s as u64);
            face.decal(g, f, Matte, t, y1 - len * 0.5, STREAK_D, w, len, mix(wall, [0.12, 0.115, 0.11], 0.35 + 0.25 * c.wear));
        }
        // Patches: repairs and odd panels or stones.
        let n = match grain {
            Grain::Render | Grain::Brick => ((face.len * h) / 40.0 * (0.5 + c.wear)).ceil() as i32,
            Grain::Panels(..) | Grain::Courses(_) => ((face.len * h) / 30.0).ceil() as i32,
        };
        // Patches never overlap (two at one depth would z-fight).
        let mut placed: Vec<(f32, f32, f32, f32)> = Vec::new();
        for p in 0..n.min(10) {
            let (pw, ph, tone) = match grain {
                Grain::Render => (0.8 + 2.2 * pick01(c, s0, 0x300 + p as u64), 0.6 + 1.6 * pick01(c, s0, 0x400 + p as u64), 1.12),
                Grain::Brick => (0.8 + 1.8 * pick01(c, s0, 0x300 + p as u64), 0.6 + 1.2 * pick01(c, s0, 0x400 + p as u64), 0.82),
                Grain::Panels(pw, ph) => (pw - 0.03, ph - 0.03, if p % 2 == 0 { 0.9 } else { 1.08 }),
                Grain::Courses(ch) => (0.6 + 0.9 * pick01(c, s0, 0x300 + p as u64), ch - 0.02, 0.86),
            };
            if pw > face.len - 0.4 || ph > h - 0.2 {
                continue;
            }
            let (t, y) = match grain {
                Grain::Panels(gw, gh) => {
                    // Snapped to the panel grid.
                    let cols = (face.len / gw).floor().max(1.0);
                    let rows = (h / gh).floor().max(1.0);
                    let i = (pick01(c, s0, 0x500 + p as u64) * cols).floor();
                    let j = (pick01(c, s0, 0x600 + p as u64) * rows).floor();
                    (-face.len * 0.5 + (i + 0.5) * face.len / cols, y0 + (j + 0.5) * h / rows)
                }
                Grain::Courses(ch) => {
                    let rows = (h / ch).floor().max(1.0);
                    let j = (pick01(c, s0, 0x600 + p as u64) * rows).floor();
                    ((pick01(c, s0, 0x500 + p as u64) - 0.5) * (face.len - pw - 0.3), y0 + (j + 0.5) * h / rows)
                }
                _ => ((pick01(c, s0, 0x500 + p as u64) - 0.5) * (face.len - pw - 0.3), y0 + ph * 0.5 + 0.1 + pick01(c, s0, 0x600 + p as u64) * (h - ph - 0.2)),
            };
            if placed.iter().any(|&(pt, py, qw, qh)| (pt - t).abs() * 2.0 < pw + qw + 0.02 && (py - y).abs() * 2.0 < ph + qh + 0.02) {
                continue;
            }
            placed.push((t, y, pw, ph));
            face.decal(g, f, Matte, t, y, PATCH_D, pw, ph, mul(wall, tone * (0.97 + 0.06 * pick01(c, s0, 0x700 + p as u64))));
        }
    });
    g.lod(Lod::Near, |g| {
        let joint = mul(wall, 0.55);
        match grain {
            Grain::Panels(pw, ph) => {
                let cols = (face.len / pw).floor().max(1.0) as i32;
                for i in 1..cols {
                    let t = -face.len * 0.5 + i as f32 * face.len / cols as f32;
                    face.decal(g, f, Matte, t, (y0 + y1) * 0.5, JOINT_D, 0.03, h, joint);
                }
                let rows = (h / ph).floor().max(1.0) as i32;
                for j in 1..rows {
                    face.decal(g, f, Matte, 0.0, y0 + j as f32 * h / rows as f32, JOINT_D, face.len - 0.1, 0.03, joint);
                }
            }
            Grain::Courses(ch) => {
                let rows = (h / ch).floor().max(1.0) as i32;
                for j in 1..rows.min(60) {
                    face.decal(g, f, Matte, 0.0, y0 + j as f32 * h / rows as f32, JOINT_D, face.len - 0.1, 0.022, joint);
                }
            }
            Grain::Render => {
                let cracks = ((face.len * h) / 60.0 * (0.4 + c.wear)).ceil() as i32;
                for k in 0..cracks.min(8) {
                    let t = (pick01(c, s0, 0x800 + k as u64) - 0.5) * (face.len - 1.0);
                    let y = y0 + 0.5 + pick01(c, s0, 0x900 + k as u64) * (h - 1.0);
                    let len = 0.4 + 1.2 * pick01(c, s0, 0xA00 + k as u64);
                    face.decal(g, f, Matte, t, y, JOINT_D, 0.018, len, mul(wall, 0.5));
                    face.decal(g, f, Matte, t + 0.12, y - len * 0.5, JOINT_D, 0.25, 0.018, mul(wall, 0.5));
                }
            }
            Grain::Brick => {}
        }
    });
}

/// String courses round `poly` at the heights `ys`: a band `h` tall
/// standing `proud` (`Lod::Mid`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn courses(g: &mut Geometry, c: &Ctx, poly: &[Vec2], ys: &[f32], h: f32, proud: f32, s: Surface, col: [f32; 3]) {
    g.lod(Lod::Mid, |g| {
        for &y in ys {
            cornice(g, c, poly, y, h, proud, s, col);
        }
    });
}

/// A crowning cornice round `poly` whose top is at `y`: a fascia band and
/// the projecting cornice over it (base mesh: it is the building's
/// silhouette), a row of modillions under the projection (`Lod::Mid`).
pub(crate) fn crown(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, proud: f32, s: Surface, col: [f32; 3]) {
    let f = &c.frame;
    cornice(g, c, poly, y - 0.75, 0.5, 0.12, s, mul(col, 0.95));
    cornice(g, c, poly, y - 0.2, 0.4, proud, s, col);
    g.lod(Lod::Mid, |g| {
        for face in c.faces(poly) {
            if face.len < 1.5 || c.reach_out(&face) < proud {
                continue;
            }
            let n = (face.len / 1.1).floor() as i32;
            for i in 0..n {
                let t = -face.len * 0.5 + (i as f32 + 0.5) * face.len / n as f32;
                face.bx(g, f, s, t, y - 0.52, (proud - 0.04) * 0.5, Vec3::new(0.14, 0.24, proud - 0.04), mul(col, 0.9));
            }
        }
    });
}

/// Rain off a flat roof `poly` at `y`: on each face but the front, a
/// scupper box at the roof line and a downpipe to the ground with a shoe
/// (`Lod::Mid`), one per 12 m of wall.
pub(crate) fn roof_drains(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, col: [f32; 3]) {
    let f = &c.frame;
    if y < 2.5 {
        return;
    }
    g.lod(Lod::Mid, |g| {
        for face in c.faces(poly) {
            if face.is_front || face.len < 4.0 || c.reach_out(&face) < 0.35 {
                continue;
            }
            let n = (face.len / 12.0).floor().max(1.0) as i32;
            for i in 0..n {
                let t = -face.len * 0.5 + (i as f32 + 0.5) * face.len / n as f32 + 0.35;
                face.bx(g, f, Metal, t, y - 0.35, 0.15, Vec3::new(0.36, 0.4, 0.3), col);
                face.bx(g, f, Metal, t, (y - 0.55) * 0.5 + 0.05, 0.09, Vec3::new(0.11, y - 0.6, 0.11), col);
                face.bx(g, f, Metal, t, 0.12, 0.16, Vec3::new(0.13, 0.12, 0.3), col);
            }
        }
    });
}

/// A lit point the street sees at night: a wall lamp at (`t`, `y`) on
/// `face` (its glow lit only after dark), its bracket in `Lod::Near`.
pub(crate) fn wall_lamp(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32) {
    let f = &c.frame;
    if c.reach_out(face) < 0.4 {
        return;
    }
    let from = g.part(Glow).positions.len();
    face.bx(g, f, Glow, t, y, 0.2, Vec3::new(0.18, 0.14, 0.18), mul(c.palette.lamp, 0.9));
    mark_glow(g, from, crate::buildings::NIGHT_MARK);
    g.lod(Lod::Near, |g| face.bx(g, f, Metal, t, y + 0.12, 0.12, Vec3::new(0.08, 0.08, 0.24), CHARCOAL));
}

/// Points along `poly`'s faces (but not the front) for rooftop plant: the
/// middle of the roof pulled `inset` in from its edge.
pub(crate) fn roof_spot(poly: &[Vec2], inset: f32) -> Option<Vec2> {
    let p = offset_poly(poly, inset);
    (p.len() >= 3 && inradius(&p) > 0.5).then(|| poly_center(&p))
}

/// [`opening`] for a window drawn by hand at (`t`, `y`), `w` by `h`, with no
/// reveal of its own: a reveal (near), a sill (mid) and the opening's
/// shadow and lintel, as the generic windows have.
#[allow(clippy::too_many_arguments)]
pub(crate) fn deep_window(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, frame: [f32; 3], lintel: Option<(Surface, [f32; 3])>) {
    set_in(g, c, face, t, y, w, h, 0.08, frame, mix(frame, SILL_STONE, 0.55));
    opening(g, c, face, t, y, w, h, 0.08, lintel);
}

/// The openings of a Hong Kong flat's windows as `hk::flat_windows` lays
/// them on `face` (`spacing` apart; the same layout, no draw from any
/// stream): the shadow in each opening (`Lod::Mid`), no lintel (the flats'
/// windows sit in the tile or render with none).
#[allow(clippy::too_many_arguments)]
pub(crate) fn flat_openings(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, spacing: f32) {
    let usable = face.len - 0.8;
    let count = (usable / spacing).floor() as i32;
    if count < 1 || floors < 1 {
        return;
    }
    let step = usable / count as f32;
    let (w, h) = ((step * 0.62).min(1.3), (fh * 0.45).min(1.5));
    for k in 0..floors {
        let y = y0 + k as f32 * fh + fh * 0.52;
        for i in 0..count {
            let t = -usable * 0.5 + (i as f32 + 0.5) * step;
            opening(g, c, face, t, y, w, h, 0.08, None);
        }
    }
}

/// A curtain wall's frame on a lofted (twisting or tapering) shaft from the
/// outline `bottom` at `y0` to `top` at `y0 + h` (same vertex count), laid
/// on the glass itself ([`LoftFacet`]): mullions every `module` metres and
/// a transom at each of `floors` slab edges, strips 9 cm wide standing 7 cm
/// out of the glass (`Lod::Mid`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn loft_grid(g: &mut Geometry, c: &Ctx, bottom: &[Vec2], top: &[Vec2], y0: f32, h: f32, floors: i32, module: f32, col: [f32; 3]) {
    if bottom.len() < 3 || bottom.len() != top.len() || h <= 0.1 {
        return;
    }
    let f = &c.frame;
    let rgba_col = rgba(col);
    g.lod(Lod::Mid, |g| {
        for i in 0..bottom.len() {
            let facet = LoftFacet::new(bottom, top, i, y0, h);
            if facet.len < 1.0 {
                continue;
            }
            let n = ((facet.len / module).round() as i32).max(1);
            let du = (0.09 / facet.len).min(0.2);
            let m = g.part(Metal);
            for k in 1..n {
                let u = k as f32 / n as f32;
                facet.pane(m, f, u - du * 0.5, u + du * 0.5, 0.0, 1.0, 0.07, rgba_col);
            }
            let ds = (0.11 / h).min(0.2);
            for k in 1..=floors {
                let s = k as f32 / floors as f32;
                facet.pane(m, f, 0.0, 1.0, (s - ds).max(0.0), s.min(1.0), 0.07, rgba_col);
            }
        }
    });
}

/// A fire exit on `face` at `t`: a steel door painted dark in a frame, a
/// lit green exit sign over it, its step and a push-bar (mid; the bar and
/// the frame near).
pub(crate) fn fire_exit(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, paint: [f32; 3]) {
    let f = &c.frame;
    if c.reach_out(face) < 0.6 || face.len < 2.4 {
        return;
    }
    g.lod(Lod::Mid, |g| {
        face.decal(g, f, Metal, t, 1.06, 0.03, 1.2, 2.12, paint);
        face.bx(g, f, Concrete, t, 0.09, 0.3, Vec3::new(1.6, 0.18, 0.6), [0.52, 0.5, 0.47]);
    });
    face.decal(g, f, Glow, t, 2.42, 0.05, 0.42, 0.16, [0.25, 1.3, 0.45]);
    g.lod(Lod::Near, |g| {
        face.decal(g, f, Matte, t, 1.08, 0.025, 1.32, 2.24, mul(paint, 0.6));
        face.bx(g, f, Metal, t, 1.0, 0.06, Vec3::new(0.8, 0.05, 0.05), [0.6, 0.6, 0.6]);
    });
}

/// An extract fan on `face` at (`t`, `y`): a box standing out of the wall
/// with its grille and a duct up to the roof line `top` (mid).
pub(crate) fn extract_fan(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, top: f32) {
    let f = &c.frame;
    if c.reach_out(face) < 0.8 {
        return;
    }
    let steel = mul(c.palette.steel, 0.85 - 0.2 * c.wear);
    g.lod(Lod::Mid, |g| {
        face.bx(g, f, Metal, t, y, 0.3, Vec3::new(0.9, 0.9, 0.6), steel);
        face.decal(g, f, Matte, t, y, 0.605, 0.7, 0.7, mul(steel, 0.35));
        if top > y + 1.0 {
            face.bx(g, f, Metal, t, (y + 0.45 + top + 0.6) * 0.5, 0.22, Vec3::new(0.45, top + 0.6 - y - 0.45, 0.42), mul(steel, 0.9));
        }
    });
}

/// Fly posters pasted on `face` round (`t`, `y`) over a run `w` wide: a
/// few overlapping sheets in faded inks, a torn one (near).
pub(crate) fn posters(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32) {
    let f = &c.frame;
    let inks: [[f32; 3]; 6] = [[0.75, 0.2, 0.15], [0.85, 0.75, 0.25], [0.15, 0.3, 0.6], [0.9, 0.88, 0.82], [0.12, 0.12, 0.12], [0.75, 0.35, 0.6]];
    let s0 = salt(face, y) ^ ((t * 8.0) as i32 as u64) ^ 0xF1E;
    let n = (w / 0.55).floor().max(1.0) as i32;
    g.lod(Lod::Near, |g| {
        for k in 0..n.min(10) {
            let col = inks[(pick01(c, s0, k as u64) * 6.0) as usize % 6];
            let tt = t - w * 0.5 + (k as f32 + 0.5) * w / n as f32 + (pick01(c, s0, 0x10 + k as u64) - 0.5) * 0.2;
            let yy = y + (pick01(c, s0, 0x20 + k as u64) - 0.5) * 0.3;
            let d = 0.017 + 0.0006 * (k % 4) as f32;
            face.decal(g, f, Matte, tt, yy, d, 0.5, 0.72, mul(col, 0.85 - 0.35 * c.wear));
        }
    });
}

/// The openings of the panes `kit::pane_row` lays on `face` (same layout:
/// `spacing`, `w` by `h` from `y0`, `floors` of `fh`), with `lintel`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pane_row_depth(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, spacing: f32, w: f32, h: f32, lintel: Option<(Surface, [f32; 3])>) {
    let n = ((face.len - 1.0) / spacing).floor() as i32;
    if n < 1 {
        return;
    }
    let step = (face.len - 1.0) / n as f32;
    for k in 0..floors {
        for i in 0..n {
            let t = -(face.len - 1.0) * 0.5 + (i as f32 + 0.5) * step;
            opening(g, c, face, t, y0 + k as f32 * fh + fh * 0.55, w.min(step * 0.8), h, 0.1, lintel);
        }
    }
}
