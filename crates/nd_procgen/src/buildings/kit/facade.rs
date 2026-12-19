//! [r41-homes] (third pass) What makes a home's facade read from a few
//! blocks away, not only up close: windows set back into the wall (a deep
//! reveal, the frame at the glass, glazing bars, the lintel's shadow on the
//! glass, a lintel and a sill: `Lod::Mid`) and walls that read as their
//! material (brick with rebuilt and repointed patches, render with patch
//! repairs, cracks off the window corners and a sun-faded top, concrete
//! panels with their joints and each panel a shade apart: `Lod::Mid`, the
//! hairline grain `Lod::Near`).
//!
//! Harvey (2026-12-18) on the first pass's sheets: up close the change was
//! real, but from a few blocks the homes looked the same, because their
//! windows were flat squares and their walls one flat color. Everything
//! here is placed by a hash of the lot's seed and the spot (`spot01`), never
//! a draw from the style's stream, so it moves nothing else and the same
//! seed draws the same home. See `docs/rendering_detail.md`.

use super::super::parts::*;
use super::super::{Ctx, Face};
use super::{spot01, Muntins};
use crate::depth::PANE;
use crate::surface::{Geometry, Lod, Surface, Surface::*};
use glam::Vec3;
use rand::Rng;

/// How deep a home's window sits: the reveal's front stands this far proud
/// of the wall plane, the glass at [`PANE`] (so 12 cm of return reads round
/// every opening). Off the round centimetres other boxes use.
pub(crate) const SET_IN: f32 = 0.171;
/// The frame's width round the glass, and its depth just over the pane.
const FRAME_W: f32 = 0.06;
const FRAME_D: f32 = PANE + 0.0043;
const BARS_D: f32 = PANE + 0.0061;
/// The lintel's shadow on the glass sits between the pane and the frame.
const SHADOW_D: f32 = PANE + 0.0027;
/// Wall-grain decals: under the dirt (`DIRT_D` 0.0183), streaks and grime.
const PATCH_D: f32 = 0.0071;
const JOINT_D: f32 = 0.0093;
const CRACK_D: f32 = 0.0112;

/// What spans the head of an opening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lintel {
    /// Nothing proud: render, concrete and panel walls.
    None,
    /// A cast-stone or concrete lintel a shade off the sill's stone.
    Stone,
    /// A soldier course of brick on end, darker than the wall.
    Soldier,
}

/// How a home's windows are set into its wall.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SetIn {
    /// The window frame's color (the style's).
    pub frame: [f32; 3],
    /// The wall's color: the reveal's returns are the wall turning in.
    pub wall: [f32; 3],
    pub muntins: Muntins,
    pub lintel: Lintel,
    /// The share of frames that are later replacements (white plastic or
    /// dark aluminum, one big pane): more on a worn or cheap block.
    pub replaced: f32,
}

impl SetIn {
    /// A walk-up's or block's windows on a wall of `s` in `wall`: brick gets
    /// soldier lintels, stone and render stone ones, concrete none; old
    /// frames are sashes or casements by the hash; a worn block has more
    /// replaced frames.
    pub(crate) fn for_wall(c: &Ctx, s: Surface, wall: [f32; 3], frame: [f32; 3]) -> Self {
        let lintel = match s {
            Brick | WornBrick => Lintel::Soldier,
            Stone | Plaster | WornPlaster | Stucco => Lintel::Stone,
            _ => Lintel::None,
        };
        let old = matches!(s, Brick | WornBrick | Stone);
        let muntins = match (old, (crate::hash::hash2_salted(c.seed, 0x5E71, 0x3A) & 3) as u8) {
            (true, 0 | 1) => Muntins::Sash,
            (true, _) => Muntins::Cross,
            (false, 0) => Muntins::Cross,
            _ => Muntins::None,
        };
        SetIn { frame, wall, muntins, lintel, replaced: 0.1 + 0.35 * c.wear }
    }
}

/// White plastic and anodized bronze: the frames that replace old ones.
const UPVC: [f32; 3] = [0.84, 0.84, 0.82];
const BRONZE: [f32; 3] = [0.2, 0.17, 0.13];

/// The depth round one glazed opening on `face` (`t` along, middle at `y`,
/// `w` by `h`; its pane drawn by the caller at [`PANE`]), all in
/// `Lod::Mid`: a reveal [`SET_IN`] deep in the wall's color, the frame at
/// the glass and its glazing bars (a replaced frame, by the hash: white or
/// bronze, one pane), the lintel's shadow across the head of the glass, the
/// lintel and a sill. `boarded` openings get the reveal, lintel and sill
/// only. About 60 triangles.
#[allow(clippy::too_many_arguments)]
pub(crate) fn set_in_window(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, s: &SetIn, boarded: bool) {
    if w < 0.3 || h < 0.3 {
        return;
    }
    let f = &c.frame;
    let hh = h * 0.5;
    let (frame, bars) = replaced_frame(c, face, t, y, s.replaced, s.frame, s.muntins);
    let room = c.reach_out(face) > -0.25;
    g.lod(Lod::Mid, |g| {
        let border = 0.07;
        face.reveal(g, c, t, y, w, h, border, SET_IN, mul(s.wall, 0.86));
        if !boarded {
            glass_dress(g, c, face, t, y, w, h, frame, bars);
        }
        if !room {
            return;
        }
        // The lintel over the reveal, flush with its front.
        let lw = w + 2.0 * border + 0.22;
        match s.lintel {
            Lintel::None => {}
            Lintel::Stone => face.bx(g, f, Stone, t, y + hh + border + 0.11, SET_IN * 0.5 + 0.004, Vec3::new(lw, 0.22, SET_IN + 0.008), mix(SILL_STONE, s.wall, 0.25)),
            Lintel::Soldier => face.bx(g, f, Brick, t, y + hh + border + 0.12, SET_IN * 0.5 + 0.004, Vec3::new(lw, 0.24, SET_IN + 0.008), mul(s.wall, 0.72)),
        }
        // The sill: 7 cm of stone, its nose 7 cm past the reveal.
        face.bx(g, f, Concrete, t, y - hh - border - 0.033, (SET_IN + 0.07) * 0.5, Vec3::new(w + 2.0 * border + 0.12, 0.066, SET_IN + 0.07), mix(s.frame, SILL_STONE, 0.7));
    });
}

/// The frame a window on `face` (`t` along, middle at `y`) has now: a
/// share `replaced` of them (by a hash of the spot) are later replacements
/// in white plastic or dark bronze with one big pane; the rest keep
/// `frame` and `bars`.
pub(crate) fn replaced_frame(c: &Ctx, face: &Face, t: f32, y: f32, replaced: f32, frame: [f32; 3], bars: Muntins) -> ([f32; 3], Muntins) {
    let roll = spot01(c, 0x5E70, face.at(t, 0.0), (y * 10.0) as u64);
    if roll < replaced * 0.65 {
        (UPVC, Muntins::None)
    } else if roll < replaced {
        (BRONZE, Muntins::None)
    } else {
        (frame, bars)
    }
}

/// What reads in a glazed opening from a few blocks (the caller's band,
/// `Lod::Mid`): the frame round the glass, its glazing bars and the head's
/// shadow on the glass, dark at the head and fading out, which sets the
/// glass back behind the wall. 10-16 triangles.
#[allow(clippy::too_many_arguments)]
pub(crate) fn glass_dress(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, frame: [f32; 3], bars: Muntins) {
    let f = &c.frame;
    let (hw, hh) = (w * 0.5, h * 0.5);
    let fw = FRAME_W.min(hw * 0.2);
    face.decal(g, f, Matte, t, y + hh - fw * 0.5, FRAME_D, w, fw, frame);
    face.decal(g, f, Matte, t, y - hh + fw * 0.5, FRAME_D, w, fw, frame);
    face.decal(g, f, Matte, t - hw + fw * 0.5, y, FRAME_D, fw, h - 2.0 * fw, frame);
    face.decal(g, f, Matte, t + hw - fw * 0.5, y, FRAME_D, fw, h - 2.0 * fw, frame);
    let bar = |g: &mut Geometry, dt: f32, dy: f32, bw: f32, bh: f32| face.decal(g, f, Matte, t + dt, y + dy, BARS_D, bw, bh, frame);
    match bars {
        Muntins::None => {}
        Muntins::Cross => {
            bar(g, 0.0, 0.0, 0.05, h - 2.0 * fw);
            bar(g, 0.0, h * 0.18, w - 2.0 * fw, 0.05);
        }
        Muntins::Sash => {
            bar(g, 0.0, 0.0, w - 2.0 * fw, 0.07);
            bar(g, 0.0, hh * 0.5, 0.035, hh - fw);
            bar(g, 0.0, -hh * 0.5, 0.035, hh - fw);
        }
        Muntins::Upper => {
            bar(g, 0.0, h * 0.1, w - 2.0 * fw, 0.06);
            bar(g, 0.0, h * 0.1 + (hh - h * 0.1) * 0.5, 0.035, hh - h * 0.1 - fw);
        }
    }
    let sh = (h * 0.16).min(0.22);
    let top = f.at2(face.at(t, SHADOW_D), y + hh - fw);
    super::gradient3(g, Glass, top, f.dir3(face.tangent), f.dir3(face.out), w - 2.0 * fw, sh, [0.02, 0.02, 0.025], mul(c.palette.glass_dark, 0.85));
}

/// [`windows`]' punched openings, set into the wall: the same layout, the
/// same draws from `rng` (boarded, lit and its color, the AC unit), the
/// flat frame in the base mesh for distance, and [`set_in_window`] for the
/// depth in place of [`set_in`]'s thin near reveal. For the homes' walk-ups
/// and blocks of flats.
#[allow(clippy::too_many_arguments)]
pub(crate) fn home_windows(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y0: f32, floors: i32, fh: f32, spec: &WindowSpec, look: &SetIn) {
    let usable = face.len - 1.4;
    let count = (usable / spec.spacing).floor() as i32;
    if count < 1 || floors < 1 {
        return;
    }
    let step = usable / count as f32;
    let w = spec.w.min(step * 0.8);
    for k in 0..floors {
        let y = y0 + k as f32 * fh + spec.sill + spec.h * 0.5;
        for i in 0..count {
            let t = -usable * 0.5 + (i as f32 + 0.5) * step;
            // The flat frame (for distance) hides behind the reveal's front.
            face.window_frame(g, c, t, y, w, spec.h, 0.14, spec.frame);
            let r: f32 = rng.random();
            let boarded = r < spec.boarded;
            if boarded {
                face.glaze(g, c, t, y, PANE, w, spec.h, Pane::Boarded);
            } else if coin(rng, spec.lit) {
                let wc = pick(rng, &c.style.window_colors);
                let col = mul(wc, rng.random_range(0.55..1.0));
                face.glaze(g, c, t, y, PANE, w, spec.h, Pane::Lit(col));
            } else {
                face.glaze(g, c, t, y, PANE, w, spec.h, Pane::Dark);
            }
            set_in_window(g, c, face, t, y, w, spec.h, look, boarded);
            if coin(rng, spec.ac) {
                ac_unit(g, c, face, t + w * 0.25, y - spec.h * 0.5 - 0.35, 0.32);
            }
        }
    }
}

/// What a wall is built of, for [`wall_grain`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Grain {
    /// Brick: rebuilt and repointed patches a shade off, white salt bloom
    /// low down.
    Brick,
    /// Render or stucco: patch repairs, cracks off the window corners, a
    /// sun-faded upper wall and a darker painted plinth.
    Render,
    /// Precast panels `w` wide, a storey high: the joints and each panel a
    /// shade apart.
    Panels { w: f32 },
}

/// A wall's material, readable from a few blocks: on `face`, walls of `s`
/// in `wall` from `y0` to `y1`, storeys `fh` high. `openings` (each
/// window's `t` and width, the rows' sill-to-head `(y_bottom, y_top)` per
/// storey) keeps cracks starting at real window corners and panel tones
/// off the glass. The patches and joints are `Lod::Mid`, the hairline
/// cracks and salt `Lod::Near`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn wall_grain(g: &mut Geometry, c: &Ctx, face: &Face, s: Surface, wall: [f32; 3], y0: f32, y1: f32, fh: f32, grain: Grain, openings: &[(f32, f32)], rows: &[(f32, f32)]) {
    if face.len < 2.5 || y1 - y0 < 1.0 {
        return;
    }
    let f = &c.frame;
    let h = |salt: u64, k: u64| spot01(c, salt, face.mid(), k);
    let half = face.len * 0.5 - 0.1;
    match grain {
        Grain::Brick => {
            // Patches rebuilt or repointed in other brick: a shade redder,
            // darker or paler, some of them a storey high.
            let n = ((face.len * (y1 - y0)) / 60.0 * (0.6 + c.wear)).ceil().min(10.0) as u64;
            g.lod(Lod::Mid, |g| {
                for k in 0..n {
                    let (pw, ph) = (1.4 + 3.5 * h(0x6B01, k), 1.0 + fh * 1.3 * h(0x6B02, k));
                    let t = (h(0x6B03, k) - 0.5) * (face.len - pw - 0.2).max(0.0);
                    let y = y0 + 0.5 + (y1 - y0 - ph - 0.8).max(0.0) * h(0x6B04, k);
                    let tone = match (h(0x6B05, k) * 3.0) as u32 {
                        0 => mix(wall, [0.55, 0.22, 0.15], 0.22),
                        1 => mul(wall, 0.82),
                        _ => mix(wall, [0.72, 0.62, 0.52], 0.2),
                    };
                    face.decal(g, f, s, t, y + ph * 0.5, PATCH_D, pw, ph, tone);
                }
            });
            // Salt bloom: white tide marks over the first course of the wall.
            g.lod(Lod::Near, |g| {
                for k in 0..(face.len / 5.0) as u64 {
                    if h(0x6B06, k) > 0.35 + 0.4 * c.wear {
                        continue;
                    }
                    let pw = 0.8 + 1.6 * h(0x6B07, k);
                    let t = (h(0x6B08, k) - 0.5) * (face.len - pw - 0.2).max(0.0);
                    super::gradient3(g, s, f.at2(face.at(t, PATCH_D + 0.001), y0 + 0.75 + 0.3 * h(0x6B09, k)), f.dir3(face.tangent), f.dir3(face.out), pw, 0.5, mix(wall, [0.85, 0.84, 0.8], 0.55), wall);
                }
            });
        }
        Grain::Render => {
            g.lod(Lod::Mid, |g| {
                // The upper wall faded by the sun, the plinth painted darker.
                let top = y1 - 0.05;
                super::gradient3(g, s, f.at2(face.at(0.0, PATCH_D), top), f.dir3(face.tangent), f.dir3(face.out), face.len - 0.04, (y1 - y0) * 0.45, mix(wall, [0.92, 0.9, 0.86], 0.16), wall);
                face.decal(g, f, s, 0.0, y0 + 0.32, PATCH_D + 0.0006, face.len - 0.04, 0.64, mul(wall, 0.7));
                // Patch repairs: newer render, cleaner and paler or a
                // mismatched tint.
                let n = ((face.len * (y1 - y0)) / 50.0 * (0.5 + c.wear)).ceil().min(9.0) as u64;
                for k in 0..n {
                    let (pw, ph) = (0.7 + 2.2 * h(0x6B11, k), 0.5 + 1.6 * h(0x6B12, k));
                    let t = (h(0x6B13, k) - 0.5) * (face.len - pw - 0.2).max(0.0);
                    let y = y0 + 0.8 + (y1 - y0 - ph - 1.0).max(0.0) * h(0x6B14, k);
                    let tone = if h(0x6B15, k) < 0.6 { mix(wall, [0.86, 0.85, 0.8], 0.3) } else { mix(wall, [0.6, 0.55, 0.45], 0.25) };
                    face.decal(g, f, s, t, y + ph * 0.5, PATCH_D + 0.0012, pw, ph, tone);
                }
            });
            // Cracks: off a window's corners on the diagonal, as render
            // really cracks, and a few across open wall.
            let crack = mul(wall, 0.45);
            g.lod(Lod::Near, |g| {
                let mut k = 0u64;
                for &(yb, yt) in rows {
                    for &(tw, ww) in openings {
                        k += 1;
                        if h(0x6B16, k) > 0.12 + 0.3 * c.wear {
                            continue;
                        }
                        let side = if h(0x6B17, k) < 0.5 { -1.0 } else { 1.0 };
                        let (sx, sy) = if h(0x6B18, k) < 0.5 { (tw + side * ww * 0.5, yt + 0.07) } else { (tw + side * ww * 0.5, yb - 0.07) };
                        let up = if sy > yb + 0.1 { 1.0 } else { -1.0 };
                        let len = 0.4 + 0.9 * h(0x6B19, k);
                        crack_line(g, c, face, s, sx, sy, side, up, len, crack, k, half);
                    }
                }
            });
        }
        Grain::Panels { w } => {
            let w = w.max(1.2);
            let n = (face.len / w).round().max(1.0) as i32;
            let pw = face.len / n as f32;
            let storeys = ((y1 - y0) / fh).round().max(1.0) as i32;
            let joint = mul(wall, 0.55);
            g.lod(Lod::Mid, |g| {
                // Each panel a shade apart (cast in different pours, some
                // replaced or cleaned), then the joints over them.
                for j in 0..storeys {
                    for i in 0..n {
                        let r = spot01(c, 0x6B21, face.at(-face.len * 0.5 + (i as f32 + 0.5) * pw, 0.0), j as u64);
                        if (r - 0.5).abs() < 0.18 {
                            continue;
                        }
                        let tone = mul(wall, 0.9 + 0.2 * r);
                        face.decal(g, f, s, -face.len * 0.5 + (i as f32 + 0.5) * pw, y0 + (j as f32 + 0.5) * fh, PATCH_D, pw - 0.04, fh - 0.04, tone);
                    }
                }
                for j in 1..storeys {
                    face.decal(g, f, s, 0.0, y0 + j as f32 * fh, JOINT_D, face.len - 0.02, 0.035, joint);
                }
                for i in 1..n {
                    face.decal(g, f, s, -face.len * 0.5 + i as f32 * pw, (y0 + y1) * 0.5, JOINT_D + 0.0004, 0.035, y1 - y0 - 0.04, joint);
                }
            });
        }
    }
}

/// A hairline crack in render: from (`t`, `y`) out along the face by
/// `side` and up or down by `up`, `len` long, in three kinked runs.
#[allow(clippy::too_many_arguments)]
fn crack_line(g: &mut Geometry, c: &Ctx, face: &Face, s: Surface, t: f32, y: f32, side: f32, up: f32, len: f32, col: [f32; 3], k: u64, half: f32) {
    let f = &c.frame;
    let (mut pt, mut py) = (t, y);
    let seg = len / 3.0;
    for j in 0..3u64 {
        let a = 0.6 + 0.5 * spot01(c, 0x6B1A, face.mid(), k * 4 + j);
        let (dt, dy) = (side * seg * a.cos(), up * seg * a.sin());
        let (nt, ny) = (pt + dt, py + dy);
        if nt.abs() > half {
            return;
        }
        let (a3, b3) = (f.at2(face.at(pt, CRACK_D), py), f.at2(face.at(nt, CRACK_D), ny));
        let along = (b3 - a3).normalize_or_zero();
        let across = f.dir3(face.out).cross(along).normalize_or_zero() * (0.012 - 0.003 * j as f32);
        let out = f.dir3(face.out);
        g.part(s).quad_facing([a3 - across, b3 - across, b3 + across, a3 + across], out, rgba(col));
        (pt, py) = (nt, ny);
    }
}

/// The openings [`windows`] and [`home_windows`] lay out on `face` for
/// `spec`: each window's `t` and width; and each storey's sill-to-head
/// heights over `floors` from `y0`. For [`wall_grain`].
pub(crate) fn window_grid(face: &Face, spec: &WindowSpec, y0: f32, floors: i32, fh: f32) -> (Vec<(f32, f32)>, Vec<(f32, f32)>) {
    let usable = face.len - 1.4;
    let count = (usable / spec.spacing).floor() as i32;
    if count < 1 {
        return (Vec::new(), Vec::new());
    }
    let step = usable / count as f32;
    let w = spec.w.min(step * 0.8);
    let slots = (0..count).map(|i| (-usable * 0.5 + (i as f32 + 0.5) * step, w)).collect();
    let rows = (0..floors).map(|k| {
        let y = y0 + k as f32 * fh + spec.sill;
        (y, y + spec.h)
    });
    (slots, rows.collect())
}

/// A flat roof's covering inside its parapet (`poly` inset by `inset`) at
/// `y`: bitumen felt, grayer and patchier with wear (the roof was the
/// wall's own brick or concrete, which reads wrong from above). Base mesh:
/// the roof is what the far camera sees.
pub(crate) fn felt_roof(g: &mut Geometry, c: &Ctx, poly: &[glam::Vec2], y: f32, inset: f32) {
    let roof = offset_poly(poly, inset);
    if roof.len() < 3 {
        return;
    }
    let col = mix([0.15, 0.145, 0.14], [0.34, 0.33, 0.31], 0.25 + 0.5 * c.wear);
    ground(g, &c.frame, RoofFelt, &roof, y + 0.031, col);
}

/// Brackets under a cornice (`Lod::Mid`): the corbels or pressed-metal
/// modillions that carry a walk-up's cornice, every `spacing` along each
/// face of `poly`, hanging from `y` and standing `proud` out.
pub(crate) fn cornice_brackets(g: &mut Geometry, c: &Ctx, poly: &[glam::Vec2], y: f32, proud: f32, spacing: f32, s: Surface, color: [f32; 3]) {
    let f = &c.frame;
    g.lod(Lod::Mid, |g| {
        for face in c.faces(poly) {
            if face.len < 2.0 {
                continue;
            }
            let n = (face.len / spacing).floor().max(1.0) as i32;
            for i in 0..=n {
                let t = -face.len * 0.5 + 0.15 + (face.len - 0.3) * i as f32 / n as f32;
                face.bx(g, f, s, t, y - 0.19, proud * 0.5 + 0.003, Vec3::new(0.16, 0.38, proud), color);
            }
        }
    });
}

/// [`band_windows`]' strip windows read from a few blocks (`Lod::Mid`): the
/// head's shadow along each strip and an aluminum mullion every 1.4 m or
/// so, on `floors` storeys from `y0` (the same strips: `face.len * 0.92`
/// long, `fh * 0.46` high, centered `fh * 0.55` up each storey).
pub(crate) fn band_dress(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, frame: [f32; 3]) {
    let f = &c.frame;
    let (len, bh) = (face.len * 0.92, fh * 0.46);
    let n = (len / 1.4).round().max(1.0) as i32;
    g.lod(Lod::Mid, |g| {
        for k in 0..floors {
            let y = y0 + k as f32 * fh + fh * 0.55;
            for i in 1..n {
                face.decal(g, f, Matte, -len * 0.5 + len * i as f32 / n as f32, y, BARS_D, 0.06, bh, frame);
            }
            face.decal(g, f, Matte, 0.0, y - bh * 0.5 + 0.03, BARS_D, len, 0.06, frame);
            let top = f.at2(face.at(0.0, SHADOW_D), y + bh * 0.5);
            super::gradient3(g, Glass, top, f.dir3(face.tangent), f.dir3(face.out), len, (bh * 0.2).min(0.3), [0.02, 0.02, 0.025], mul(c.palette.glass_dark, 0.85));
        }
    });
}

/// The depth `hk::flat_windows` gives its crammed windows only within 140
/// m (`Lod::Close`) or low down, from a few blocks (`Lod::Mid`): a deeper
/// reveal in the wall's color (`wall`) just inside the close one, and the
/// head's shadow on the glass. The same layout (`spacing` apart, `floors`
/// from `y0` every `fh`): for the homes' walled blocks and megablock
/// towers. 18 triangles a window.
#[allow(clippy::too_many_arguments)]
pub(crate) fn flat_depth(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, spacing: f32, wall: [f32; 3]) {
    let usable = face.len - 0.8;
    let count = (usable / spacing).floor() as i32;
    if count < 1 || floors < 1 || c.reach_out(face) < -0.25 {
        return;
    }
    let step = usable / count as f32;
    let (w, h) = ((step * 0.62).min(1.3), (fh * 0.45).min(1.5));
    let f = &c.frame;
    g.lod(Lod::Mid, |g| {
        for k in 0..floors {
            let y = y0 + k as f32 * fh + fh * 0.52;
            for i in 0..count {
                let t = -usable * 0.5 + (i as f32 + 0.5) * step;
                face.reveal(g, c, t, y, w - 0.02, h - 0.02, 0.09, 0.131, mul(wall, 0.8));
                let top = f.at2(face.at(t, SHADOW_D), y + h * 0.5 - 0.01);
                super::gradient3(g, Glass, top, f.dir3(face.tangent), f.dir3(face.out), w - 0.03, (h * 0.2).min(0.25), [0.02, 0.02, 0.025], mul(c.palette.glass_dark, 0.85));
            }
        }
    });
}
