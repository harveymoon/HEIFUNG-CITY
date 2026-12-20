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
        if w >= INSET_MIN && h >= INSET_MIN {
            inset_frame(g, c, face, t, y, w, h, side);
        }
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

/// Openings this size and up (both ways, metres) get the real inset frame
/// at `Lod::Mid` ([`inset_frame`]); smaller ones only the painted shadow.
pub(crate) const INSET_MIN: f32 = 0.7;
/// The inset frame's depth range: its back 8 mm in front of the punched
/// windows' glass ([`PANE`]), its front 6 mm behind the reveal's face
/// ([`REVEAL`]), so it sits inside the reveal up close and stands on the
/// glass from a few blocks.
const INSET_BACK: f32 = PANE + 0.008;
const INSET_FRONT: f32 = REVEAL - 0.006;
/// The inset frame's paint: a dark bronze, the tone of a shaded opening.
const INSET_COL: [f32; 3] = [0.075, 0.072, 0.07];
/// A window band's head soffit ([`band_depth`]): from 4 mm in front of the
/// painted shadow to 1.2 cm behind the band's reveal (11.7 cm, near).
const BAND_HEAD_BACK: f32 = SHADE_D + 0.004;
const BAND_HEAD_FRONT: f32 = 0.105;

/// The real depth of an opening from a few blocks (`Lod::Mid`, 8
/// triangles): the frame set back in it, its head rail across the top of
/// the glass and its jamb down the shaded side (`side`), each a front and
/// the one return the street sees (the head's underside, the jamb's inner
/// side), standing 3 cm out from the glass inside the opening's edges (4 to
/// 12 mm clear of the reveal's returns, so no face shares a plane with
/// them). The painted shadow ([`opening`]) carries on below the head and
/// beside the jamb: the depth from a few blocks is this frame plus that
/// paint.
#[allow(clippy::too_many_arguments)]
fn inset_frame(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, side: f32) {
    let (hw, hh) = (w * 0.5, h * 0.5);
    let hd = (h * 0.08).clamp(0.07, 0.12);
    let (top, bot) = (hh - 0.004, hh - 0.004 - hd);
    let x = hw - 0.012;
    let col = INSET_COL;
    soffit(g, c, face, t, y, (-x, x), (bot, top), (INSET_BACK, INSET_FRONT), col);
    // The jamb: under the head rail (a gap, no shared plane), clear of a
    // sill that rises up to 2.5 cm over the opening's bottom, 3 mm
    // shallower than the head.
    let jw = (w * 0.06).clamp(0.05, 0.09);
    let (lo, hi) = (-hh + 0.03, bot - 0.006);
    if hi - lo > 0.2 {
        let (x_out, x_in) = (side * (hw - 0.004), side * (hw - 0.004 - jw));
        let fr = INSET_FRONT - 0.003;
        let f = &c.frame;
        let p = |u: f32, v: f32, d: f32| f.at2(face.at(t + u, d), y + v);
        let m = g.part(Matte);
        let jc = rgba(mul(col, 1.2));
        let (a, b) = if side > 0.0 { (x_in, x_out) } else { (x_out, x_in) };
        m.quad_facing([p(a, lo, fr), p(b, lo, fr), p(b, hi, fr), p(a, hi, fr)], f.dir3(face.out), jc);
        let inward = f.dir3(face.tangent) * -side;
        m.quad_facing([p(x_in, lo, INSET_BACK), p(x_in, hi, INSET_BACK), p(x_in, hi, fr), p(x_in, lo, fr)], inward, rgba(mul(col, 0.8)));
    }
}

/// A head across an opening on `face` centred at (`t`, `y`): its front at
/// depth `d.1` from `u.0` to `u.1` along and `v.0` to `v.1` up (relative to
/// the centre), and its underside back to depth `d.0` (4 triangles).
#[allow(clippy::too_many_arguments)]
fn soffit(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, u: (f32, f32), v: (f32, f32), d: (f32, f32), col: [f32; 3]) {
    let f = &c.frame;
    let p = |a: f32, b: f32, dd: f32| f.at2(face.at(t + a, dd), y + b);
    let m = g.part(Matte);
    m.quad_facing([p(u.0, v.0, d.1), p(u.1, v.0, d.1), p(u.1, v.1, d.1), p(u.0, v.1, d.1)], f.dir3(face.out), rgba(col));
    m.quad_facing([p(u.0, v.0, d.0), p(u.1, v.0, d.0), p(u.1, v.0, d.1), p(u.0, v.0, d.1)], -Vec3::Y, rgba(mul(col, 0.7)));
}

/// One opening in a window layout: its centre (`t` along the face, `y`
/// up), its size and the border of its reveal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slot {
    pub t: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub border: f32,
}

/// `count` openings spread evenly over a face `len` long less `margin`,
/// about `spacing` apart: (the usable length, the count, the step); `None`
/// when not one fits. The rule every punched row below shares.
fn row(len: f32, margin: f32, spacing: f32) -> Option<(f32, i32, f32)> {
    let usable = len - margin;
    let count = (usable / spacing).floor() as i32;
    (count >= 1).then(|| (usable, count, usable / count as f32))
}

/// Every opening of `floors` rows on a face `len` long, floor `k`'s centred
/// at `y(k)`, sized from the step by `size(step)` (w, h, border).
fn grid(len: f32, margin: f32, spacing: f32, floors: i32, y: impl Fn(i32) -> f32, size: impl Fn(f32) -> (f32, f32, f32)) -> Vec<Slot> {
    let Some((usable, count, step)) = row(len, margin, spacing) else { return Vec::new() };
    let (w, h, border) = size(step);
    let mut v = Vec::with_capacity((count * floors.max(0)) as usize);
    for k in 0..floors {
        for i in 0..count {
            v.push(Slot { t: -usable * 0.5 + (i as f32 + 0.5) * step, y: y(k), w, h, border });
        }
    }
    v
}

/// The openings [`windows`] (parts) glazes on a face `len` long with
/// `spec`. Its layout is worked out here again (it draws from the style's
/// stream, so it cannot be run for the layout alone); the test
/// `kit_openings_sit_on_the_glass` holds the two together.
pub(crate) fn punched_slots(len: f32, y0: f32, floors: i32, fh: f32, spec: &WindowSpec) -> Vec<Slot> {
    grid(len, 1.4, spec.spacing, floors, |k| y0 + k as f32 * fh + spec.sill + spec.h * 0.5, |step| {
        let w = spec.w.min(step * 0.8);
        (w, spec.h, (0.12f32).min((step - w) * 0.35).max(0.04))
    })
}

/// The openings `hk::flat_windows` glazes on a face `len` long (`spacing`
/// apart); held to it by the same test.
pub(crate) fn flat_slots(len: f32, y0: f32, floors: i32, fh: f32, spacing: f32) -> Vec<Slot> {
    grid(len, 0.8, spacing, floors, |k| y0 + k as f32 * fh + fh * 0.52, |step| ((step * 0.62).min(1.3), (fh * 0.45).min(1.5), 0.08))
}

/// The panes `kit::pane_row` glazes on a face `len` long; held to it by the
/// same test.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pane_row_slots(len: f32, y0: f32, floors: i32, fh: f32, spacing: f32, w: f32, h: f32) -> Vec<Slot> {
    grid(len, 1.0, spacing, floors, |k| y0 + k as f32 * fh + fh * 0.55, |step| (w.min(step * 0.8), h, 0.1))
}

/// The band [`band_windows`] (parts) glazes on floor `k` of a face `len`
/// long; held to it by the same test.
pub(crate) fn band_slot(len: f32, y0: f32, k: i32, fh: f32) -> Slot {
    Slot { t: 0.0, y: y0 + k as f32 * fh + fh * 0.55, w: len * 0.92, h: fh * 0.46, border: 0.06 }
}

/// The openings of the windows [`windows`] lays on `face` with `spec`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn windows_depth(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, spec: &WindowSpec, lintel: Option<(Surface, [f32; 3])>) {
    for s in punched_slots(face.len, y0, floors, fh, spec) {
        opening(g, c, face, s.t, s.y, s.w, s.h, s.border, lintel);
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
    let band = band_slot(face.len, y0, 0, fh);
    let (len, bh) = (band.w, band.h);
    let n = ((len / module).round() as i32).max(1);
    let m = len / n as f32;
    let s0 = salt(face, y0);
    g.lod(Lod::Mid, |g| {
        for k in 0..floors {
            let y = band_slot(face.len, y0, k, fh).y;
            face.decal(g, f, Matte, 0.0, y + bh * 0.5 - bh * 0.09, SHADE_D, len, bh * 0.18, SHADE);
            // The real depth: the band's head, a soffit 14 cm tall standing
            // 5 cm out from the shadow, along the top of the glass (its front
            // and underside a floor), 12 mm in from the ends and 4 mm under the head of the
            // reveal (near) so no face shares a plane with it.
            let top = bh * 0.5 - 0.004;
            soffit(g, c, face, 0.0, y, (-len * 0.5 + 0.012, len * 0.5 - 0.012), (top - 0.14, top), (BAND_HEAD_BACK, BAND_HEAD_FRONT), INSET_COL);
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
                let y = band_slot(face.len, y0, k, fh).y;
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
    for s in flat_slots(face.len, y0, floors, fh, spacing) {
        opening(g, c, face, s.t, s.y, s.w, s.h, s.border, None);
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
    for s in pane_row_slots(face.len, y0, floors, fh, spacing, w, h) {
        opening(g, c, face, s.t, s.y, s.w, s.h, s.border, lintel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buildings::sweep_tests::{lot_of, rect};
    use crate::buildings::{BuildingRules, Extras, Finish, LandUse, Palette, Style, Tier};
    use rand::SeedableRng;

    /// The panes (glass, lit or boarded quads) a helper drew: centre and
    /// size along `face` and up.
    fn panes(g: &Geometry, c: &Ctx, face: &Face) -> Vec<(Vec3, f32, f32)> {
        let along = c.frame.dir3(face.tangent);
        let mut v = Vec::new();
        for s in [Glass, Glow, Wood] {
            for q in g.get(s).positions.chunks(4) {
                let p: Vec<Vec3> = q.iter().map(|a| Vec3::from(*a)).collect();
                let mid = p.iter().copied().sum::<Vec3>() / p.len() as f32;
                let (mut a0, mut a1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
                for x in &p {
                    let a = (*x - mid).dot(along);
                    (a0, a1, y0, y1) = (a0.min(a), a1.max(a), y0.min(x.y), y1.max(x.y));
                }
                v.push((mid, a1 - a0, y1 - y0));
            }
        }
        v
    }

    /// Every slot is the centre and size of a pane the helper drew (1 cm),
    /// and there are as many slots as panes.
    fn check(what: &str, g: &Geometry, c: &Ctx, face: &Face, slots: &[Slot], depth: f32, bad: &mut Vec<String>) {
        let ps = panes(g, c, face);
        if ps.len() != slots.len() {
            bad.push(format!("{what}: {} panes drawn, {} slots", ps.len(), slots.len()));
            return;
        }
        for s in slots {
            let want = c.frame.at2(face.at(s.t, depth), s.y);
            let hit = ps.iter().any(|(p, w, h)| p.distance(want) < 0.01 && (w - s.w).abs() < 0.01 && (h - s.h).abs() < 0.01);
            if !hit {
                bad.push(format!("{what}: no pane at t {:.2} y {:.2} ({:.2} by {:.2})", s.t, s.y, s.w, s.h));
            }
        }
    }

    /// [r41-shops] The kit's opening layouts (`punched_slots`, `flat_slots`,
    /// `pane_row_slots`, `band_slot`) are copies of the layouts of the
    /// helpers that glaze those windows (`parts::windows`,
    /// `hk::flat_windows`, `kit::pane_row`, `parts::band_windows`), which
    /// draw from a style's stream and so cannot be run for the layout alone.
    /// If one of those changes its spacing, margins or sizes, the shadows,
    /// inset frames and lintels would sit off the glass: this fails first.
    #[test]
    fn kit_openings_sit_on_the_glass() {
        let rules = BuildingRules::default();
        let pal = Palette::default();
        let lot = lot_of(&rect(60.0, 60.0), 0.0, Vec2::ZERO);
        let finish = Finish { rules: rules.for_land_use(LandUse::Commercial), style: rules.style(Tier::Mid), palette: &pal };
        let c = Ctx::new(&lot, Style::Tenement, LandUse::Commercial, 4, Tier::Mid, 0.5, 11, finish, &Extras::default());
        let mut bad = Vec::new();
        for len in [2.5f32, 4.0, 7.3, 12.0, 23.7] {
            let face = Face::from_edge(Vec2::new(-len * 0.5, -10.0), Vec2::new(len * 0.5, -10.0));
            for (y0, floors, fh) in [(0.0f32, 1, 3.2f32), (3.6, 4, 3.4)] {
                let mut spec = WindowSpec::from_ctx(&c);
                spec.boarded = 0.3;
                spec.ac = 0.0;
                for spacing in [1.6f32, 2.4, 3.1] {
                    spec.spacing = spacing;
                    let mut g = Geometry::default();
                    windows(&mut g, &c, &mut rand::rngs::StdRng::seed_from_u64(3), &face, y0, floors, fh, &spec);
                    check(&format!("windows len {len} sp {spacing}"), &g, &c, &face, &punched_slots(len, y0, floors, fh, &spec), PANE, &mut bad);
                    let mut g = Geometry::default();
                    let dress = super::super::hk::FlatDress { more_ac: 0.0, ledge_below: false, deep: true };
                    super::super::hk::flat_windows(&mut g, &c, &mut rand::rngs::StdRng::seed_from_u64(3), &face, y0, floors, fh, spacing, 0.0, 0.0, dress);
                    check(&format!("flat_windows len {len} sp {spacing}"), &g, &c, &face, &flat_slots(len, y0, floors, fh, spacing), 0.04, &mut bad);
                    let mut g = Geometry::default();
                    super::super::kit::pane_row(&mut g, &c, &mut rand::rngs::StdRng::seed_from_u64(3), &face, y0, floors, fh, spacing, 1.3, 1.5, false);
                    check(&format!("pane_row len {len} sp {spacing}"), &g, &c, &face, &pane_row_slots(len, y0, floors, fh, spacing, 1.3, 1.5), PANE, &mut bad);
                }
                // The band: its dark glass (the lit segments are Glow).
                let mut g = Geometry::default();
                band_windows(&mut g, &c, &mut rand::rngs::StdRng::seed_from_u64(3), &face, y0, floors, fh);
                g.part(Glow).positions.clear();
                let slots: Vec<Slot> = (0..floors).map(|k| band_slot(len, y0, k, fh)).collect();
                check(&format!("band_windows len {len}"), &g, &c, &face, &slots, crate::depth::FRAME, &mut bad);
            }
        }
        assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad[..bad.len().min(20)].join("\n"));
    }
}
