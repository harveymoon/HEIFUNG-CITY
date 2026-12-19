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
use super::super::hk::FlatGrid;
use super::super::{Ctx, Face};
use super::{spot01, Muntins};
use crate::depth::PANE;
use nd_sim::zoning::polygon_area;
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
/// (Its layers sit 0.7 mm apart: the sun fade at `PATCH_D`, the plinth,
/// and worn boards 0.7 mm over it, repainted bands 1.1 mm (the render
/// patches keep off them) and 1.4 mm on boards, the patches 1.4 mm; 0.7 mm
/// apart clashed on a turned lot far from the origin, where a narrow
/// piece's normal is a little off.)
const PATCH_D: f32 = 0.0071;
const JOINT_D: f32 = 0.0093;
const CRACK_D: f32 = 0.0112;
/// A lintel's face over a set-in window: it is flush with the wall, so
/// only its face shows (a decal, 2 triangles where a block was 12).
const LINTEL_D: f32 = 0.0137;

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
        // The lintel over the reveal, flush with the wall: only its face
        // shows.
        let lw = w + 2.0 * border + 0.22;
        match s.lintel {
            Lintel::None => {}
            Lintel::Stone => face.decal(g, f, Stone, t, y + hh + border + 0.11, LINTEL_D, lw, 0.22, mix(SILL_STONE, s.wall, 0.25)),
            Lintel::Soldier => face.decal(g, f, Brick, t, y + hh + border + 0.12, LINTEL_D, lw, 0.24, mul(s.wall, 0.72)),
        }
        // The sill: 7 cm of stone, its nose 7 cm past the reveal.
        sill_ledge(g, c, face, Concrete, t, y - hh - border, w + 2.0 * border + 0.12, SET_IN + 0.07, 0.066, mix(s.frame, SILL_STONE, 0.7));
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
/// glass back behind the wall. 10-16 triangles; a sash's and an upper
/// light's finer bars are `Lod::Near` (4-8 more).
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
            bar(g, 0.0, 0.0, 0.035, h - 2.0 * fw);
            // [r41-homes] (fourth pass) Up close the sash's own bars: a
            // bar across each sash and, on a wide window, two more
            // uprights (four over four, or eight over eight).
            g.lod(Lod::Near, |g| {
                let q = (hh - fw) * 0.5;
                bar(g, 0.0, q, w - 2.0 * fw, 0.03);
                bar(g, 0.0, -q, w - 2.0 * fw, 0.03);
                if w >= 1.0 {
                    let s = (w - 2.0 * fw) * 0.25;
                    bar(g, -s, 0.0, 0.03, h - 2.0 * fw);
                    bar(g, s, 0.0, 0.03, h - 2.0 * fw);
                }
            });
        }
        Muntins::Upper => {
            bar(g, 0.0, h * 0.1, w - 2.0 * fw, 0.06);
            bar(g, 0.0, h * 0.1 + (hh - h * 0.1) * 0.5, 0.035, hh - h * 0.1 - fw);
            // [r41-homes] (fourth pass) The upper light's other two bars up
            // close (a craftsman's four over one).
            g.lod(Lod::Near, |g| {
                let s = (w - 2.0 * fw) * 0.25;
                for dt in [-s, s] {
                    bar(g, dt, h * 0.1 + (hh - h * 0.1) * 0.5, 0.03, hh - h * 0.1 - fw);
                }
            });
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
    /// [r41-homes] (fourth pass) Painted boards or siding: the sun-faded
    /// upper wall, a band or a bay repainted in a fresher or mismatched
    /// coat, peeling paint low down and, up close, the shadow line under
    /// each course.
    Boards,
    /// [r41-homes] (fourth pass) Stone: blocks a shade apart, the coursing
    /// joints, damp and lichen up the foot.
    Stone,
}

/// The parts of the wall rectangle `t0..t1` by `yb..yt` (on a face) clear
/// of the windows: `openings` (each window's `t` and width) on the storeys'
/// sill-to-head `rows`, with `pad` round each. Each part's middle `t`,
/// middle `y`, width and height. With no openings, the rectangle itself.
pub(crate) fn clear_of_windows(t0: f32, t1: f32, yb: f32, yt: f32, openings: &[(f32, f32)], rows: &[(f32, f32)], pad: f32) -> Vec<(f32, f32, f32, f32)> {
    let mut out = Vec::new();
    let mut push = |a: f32, b: f32, lo: f32, hi: f32| {
        if b - a > 0.05 && hi - lo > 0.05 {
            out.push(((a + b) * 0.5, (lo + hi) * 0.5, b - a, hi - lo));
        }
    };
    let mut cut: Vec<(f32, f32)> = rows.iter().map(|&(a, b)| (a - pad, b + pad)).filter(|&(a, b)| b > yb && a < yt).collect();
    if !openings.iter().any(|&(tw, ww)| tw + ww * 0.5 + pad > t0 && tw - ww * 0.5 - pad < t1) {
        cut.clear();
    }
    cut.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut y = yb;
    for (a, b) in cut {
        let (a, b) = (a.max(yb), b.min(yt));
        push(t0, t1, y, a);
        // Along the row, the piers between the windows that cross it.
        let mut wins: Vec<(f32, f32)> = openings.iter().map(|&(tw, ww)| (tw - ww * 0.5 - pad, tw + ww * 0.5 + pad)).filter(|&(l, r)| r > t0 && l < t1).collect();
        wins.sort_by(|p, q| p.0.total_cmp(&q.0));
        let mut t = t0;
        for (l, r) in wins {
            push(t, l.max(t0).max(t), a, b);
            t = t.max(r.min(t1));
        }
        push(t, t1, a, b);
        y = y.max(b);
    }
    push(t0, t1, y, yt);
    out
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
                    // (No taller than the wall less 0.8 m: a one-storey
                    // house's patch stood up past its eaves.)
                    let (pw, ph) = (1.4 + 3.5 * h(0x6B01, k), (1.0 + fh * 1.3 * h(0x6B02, k)).min(y1 - y0 - 0.8));
                    let Some((t, pw)) = slot(face.len, n, k, pw, h(0x6B03, k)) else { continue };
                    if ph < 0.3 {
                        continue;
                    }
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
                let m = (face.len / 5.0) as u64;
                for k in 0..m {
                    if h(0x6B06, k) > 0.35 + 0.4 * c.wear {
                        continue;
                    }
                    let Some((t, pw)) = slot(face.len, m, k, 0.8 + 1.6 * h(0x6B07, k), h(0x6B08, k)) else { continue };
                    super::gradient3(g, s, f.at2(face.at(t, PATCH_D + 0.001), y0 + 0.75 + 0.3 * h(0x6B09, k)), f.dir3(face.tangent), f.dir3(face.out), pw, 0.5, mix(wall, [0.85, 0.84, 0.8], 0.55), wall);
                }
            });
        }
        Grain::Render => {
            g.lod(Lod::Mid, |g| {
                // The upper wall faded by the sun, the plinth painted darker.
                let top = y1 - 0.05;
                super::gradient3(g, s, f.at2(face.at(0.0, PATCH_D), top), f.dir3(face.tangent), f.dir3(face.out), face.len - 0.04, (y1 - y0) * 0.45, mix(wall, [0.92, 0.9, 0.86], 0.22), wall);
                face.decal(g, f, s, 0.0, y0 + 0.32, PATCH_D + 0.0007, face.len - 0.04, 0.64, mul(wall, 0.7));
                // [r41-homes] (fourth pass) What tells one rendered house
                // from the next from a few blocks: on about half the walls
                // the ground storey (or a bay) repainted in a fresher or a
                // near-match coat. (Decided first: the patch repairs keep
                // off it, as the two at near depths clashed.)
                let band = (h(0x6B1A, 0) < 0.4 + 0.3 * c.wear).then(|| {
                    let fresh = if h(0x6B1B, 0) < 0.5 { mix(wall, [0.95, 0.94, 0.9], 0.3) } else { mix(wall, [0.78, 0.7, 0.58], 0.2) };
                    let r = if h(0x6B1C, 0) < 0.5 || face.len < 5.0 {
                        (-half, half, y0 + 0.66, (y0 + fh).min(y1 - 0.4))
                    } else {
                        let bw = (2.0 + 2.5 * h(0x6B1D, 0)).min(face.len * 0.45);
                        let t = -half + bw * 0.5 + (face.len - 0.2 - bw) * h(0x6B1E, 0);
                        (t - bw * 0.5, t + bw * 0.5, y0 + 0.66, y1 - 0.5)
                    };
                    (r, fresh)
                });
                // Patch repairs: newer render, cleaner and paler or a
                // mismatched tint.
                let n = ((face.len * (y1 - y0)) / 50.0 * (0.5 + c.wear)).ceil().min(9.0) as u64;
                for k in 0..n {
                    let (pw, ph) = (0.7 + 2.2 * h(0x6B11, k), (0.5 + 1.6 * h(0x6B12, k)).min(y1 - y0 - 1.0));
                    let Some((t, pw)) = slot(face.len, n, k, pw, h(0x6B13, k)) else { continue };
                    if ph < 0.3 {
                        continue;
                    }
                    let y = y0 + 0.8 + (y1 - y0 - ph - 1.0).max(0.0) * h(0x6B14, k);
                    if band.is_some_and(|((t0, t1, yb, yt), _)| t + pw * 0.5 > t0 && t - pw * 0.5 < t1 && y + ph > yb && y < yt) {
                        continue;
                    }
                    let tone = if h(0x6B15, k) < 0.6 { mix(wall, [0.88, 0.87, 0.82], 0.42) } else { mix(wall, [0.55, 0.5, 0.4], 0.35) };
                    // [r41-homes] (fourth pass) Round the windows, never
                    // over the set-back glass.
                    for (tt, yy, ww, hh) in clear_of_windows(t - pw * 0.5, t + pw * 0.5, y, y + ph, openings, rows, 0.12) {
                        face.decal(g, f, s, tt, yy, PATCH_D + 0.0014, ww, hh, tone);
                    }
                }
                // The eaves' shadow and the damp under the gutter across
                // the wall's head.
                super::gradient3(g, s, f.at2(face.at(0.0, JOINT_D), y1 - 0.01), f.dir3(face.tangent), f.dir3(face.out), face.len - 0.04, 0.55, mix(mul(wall, 0.55), [0.3, 0.32, 0.26], 0.15), mul(wall, 0.94));
                if let Some(((t0, t1, yb, yt), fresh)) = band {
                    for (t, y, w, ph) in clear_of_windows(t0, t1, yb, yt, openings, rows, 0.14) {
                        face.decal(g, f, s, t, y, PATCH_D + 0.0011, w, ph, fresh);
                    }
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
                        crack_line(g, c, face, s, sx, sy, side, up, len, crack, k, half, (y0 + 0.15, y1 - 0.15));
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
                // [r41-homes] (fourth pass) Toned panels and the upright
                // joints stop at the windows (`openings`): a panel is the
                // wall round its window, never over the glass.
                for j in 0..storeys {
                    for i in 0..n {
                        let r = spot01(c, 0x6B21, face.at(-face.len * 0.5 + (i as f32 + 0.5) * pw, 0.0), j as u64);
                        if (r - 0.5).abs() < 0.18 {
                            continue;
                        }
                        let tone = mul(wall, 0.9 + 0.2 * r);
                        let (a, yb) = (-face.len * 0.5 + i as f32 * pw + 0.02, y0 + j as f32 * fh + 0.02);
                        for (t, y, w, ph) in clear_of_windows(a, a + pw - 0.04, yb, yb + fh - 0.04, openings, rows, 0.08) {
                            face.decal(g, f, s, t, y, PATCH_D, w, ph, tone);
                        }
                    }
                }
                for j in 1..storeys {
                    face.decal(g, f, s, 0.0, y0 + j as f32 * fh, JOINT_D, face.len - 0.02, 0.035, joint);
                }
                for i in 1..n {
                    let t = -face.len * 0.5 + i as f32 * pw;
                    for (_, y, _, ph) in clear_of_windows(t - 0.0175, t + 0.0175, y0 + 0.02, y1 - 0.02, openings, rows, 0.08) {
                        face.decal(g, f, s, t, y, JOINT_D + 0.0004, 0.035, ph, joint);
                    }
                }
            });
        }
        Grain::Boards => {
            let (a, b) = (-half, half);
            g.lod(Lod::Mid, |g| {
                // The upper wall faded by the sun, and the eaves' shadow
                // across its head.
                super::gradient3(g, s, f.at2(face.at(0.0, PATCH_D), y1 - 0.3), f.dir3(face.tangent), f.dir3(face.out), face.len - 0.04, (y1 - y0) * 0.5, mix(wall, [0.86, 0.85, 0.82], 0.25), wall);
                super::gradient3(g, s, f.at2(face.at(0.0, JOINT_D), y1 - 0.01), f.dir3(face.tangent), f.dir3(face.out), face.len - 0.04, 0.45, mul(wall, 0.5), mul(wall, 0.92));
                // A bay or the ground storey repainted: a fresher coat, or a
                // near match a shade off, round the windows.
                // [r41-homes] (fifth pass) Stronger, so it reads from a few
                // blocks: a fresh coat a good shade brighter, or a near
                // match that is plainly off (greener, or warmer).
                if h(0x6B31, 0) < 0.5 + 0.3 * c.wear {
                    let fresh = match (h(0x6B32, 0) * 3.0) as u32 {
                        0 => mix(mul(wall, 1.22), [0.92, 0.92, 0.9], 0.14),
                        1 => mix(wall, [0.5, 0.58, 0.48], 0.3),
                        _ => mix(wall, [0.78, 0.66, 0.5], 0.28),
                    };
                    let (t0, t1, yb, yt) = if h(0x6B33, 0) < 0.5 || face.len < 5.0 {
                        (a, b, y0 + 0.05, (y0 + fh).min(y1 - 0.4))
                    } else {
                        let bw = (2.0 + 2.5 * h(0x6B34, 0)).min(face.len * 0.45);
                        let t = a + bw * 0.5 + (face.len - 0.2 - bw) * h(0x6B35, 0);
                        (t - bw * 0.5, t + bw * 0.5, y0 + 0.05, y1 - 0.35)
                    };
                    for (t, y, w, ph) in clear_of_windows(t0, t1, yb, yt, openings, rows, 0.16) {
                        face.decal(g, f, s, t, y, PATCH_D + 0.0014, w, ph, fresh);
                    }
                }
                // The paint worn off the bottom boards by splash and mowers.
                face.decal(g, f, s, 0.0, y0 + 0.22, PATCH_D + 0.0007, face.len - 0.04, 0.36, mix(wall, [0.5, 0.48, 0.44], 0.35));
            });
            // [r41-homes] (fifth pass) The shadow line under every third
            // course, round the windows (the texture draws the courses
            // between), darker and in the mid band: from a few blocks the
            // siding reads as boards, not a flat wall.
            g.lod(Lod::Mid, |g| {
                let line = mul(wall, 0.42);
                let mut y = y0 + 0.4;
                while y < y1 - 0.3 {
                    for (t, yy, w, _) in clear_of_windows(a, b, y - 0.019, y + 0.019, openings, rows, 0.16) {
                        face.decal(g, f, s, t, yy, CRACK_D, w, 0.038, line);
                    }
                    y += 0.42;
                }
            });
            g.lod(Lod::Near, |g| {
                // Peeling paint: bare gray wood showing in a few spots.
                let m = (face.len / 4.0) as u64;
                for k in 0..m {
                    if h(0x6B36, k) > 0.25 + 0.5 * c.wear {
                        continue;
                    }
                    let Some((t, pw)) = slot(face.len, m, k, 0.3 + 0.7 * h(0x6B37, k), h(0x6B38, k)) else { continue };
                    let y = y0 + 0.6 + (y1 - y0 - 1.4).max(0.0) * h(0x6B39, k);
                    if rows.iter().any(|&(yb, yt)| y > yb - 0.3 && y < yt + 0.3) && openings.iter().any(|&(tw, ww)| (t - tw).abs() < (ww + pw) * 0.5 + 0.2) {
                        continue;
                    }
                    face.decal(g, f, s, t, y, CRACK_D + 0.0008, pw, 0.12 + 0.3 * h(0x6B3A, k), [0.56, 0.54, 0.5]);
                }
            });
        }
        Grain::Stone => {
            let (a, b) = (-half, half);
            let course = 0.42;
            g.lod(Lod::Mid, |g| {
                // Blocks a shade apart: darker, paler or rust-stained ones
                // laid in among the rest, round the windows.
                let mut y = y0 + 0.02;
                let mut k = 0u64;
                while y + course < y1 {
                    let mut t = a + 0.5 * h(0x6B41, k);
                    while t < b - 0.3 {
                        k += 1;
                        let bw = 0.6 + 0.7 * h(0x6B42, k);
                        let r = h(0x6B43, k);
                        if r < 0.3 {
                            let tone = match (r * 10.0) as u32 {
                                0 => mul(wall, 0.78),
                                1 => mix(wall, [0.86, 0.84, 0.78], 0.3),
                                _ => mix(wall, [0.55, 0.42, 0.3], 0.2),
                            };
                            for (tt, yy, w, ph) in clear_of_windows(t, (t + bw).min(b), y + 0.02, y + course - 0.02, openings, rows, 0.12) {
                                face.decal(g, f, s, tt, yy, PATCH_D, w, ph, tone);
                            }
                        }
                        t += bw + 0.03;
                    }
                    y += course;
                }
                // Damp and lichen up the foot.
                super::gradient3(g, s, f.at2(face.at(0.0, JOINT_D), y0 + 0.9), f.dir3(face.tangent), f.dir3(face.out), face.len - 0.04, 0.88, wall, mix(mul(wall, 0.7), [0.3, 0.36, 0.24], 0.3));
            });
            g.lod(Lod::Near, |g| {
                // The bed joints, round the windows.
                let joint = mix(mul(wall, 0.62), [0.7, 0.68, 0.62], 0.15);
                let mut y = y0 + 0.02 + course;
                while y < y1 - 0.2 {
                    for (t, yy, w, _) in clear_of_windows(a, b, y - 0.012, y + 0.012, openings, rows, 0.12) {
                        face.decal(g, f, s, t, yy, CRACK_D, w, 0.024, joint);
                    }
                    y += course;
                }
            });
        }
    }
}

/// [r41-homes] (fifth pass) The frieze board under a sided or boarded
/// house's eaves on `face` (`Lod::Mid`), its top at `y1`, in the house's
/// `trim`: with the corner boards (`corner_boards`) it outlines the house
/// from a few blocks. 2 triangles a wall.
pub(crate) fn frieze_board(g: &mut Geometry, c: &Ctx, face: &Face, y1: f32, trim: [f32; 3]) {
    if face.len < 1.2 {
        return;
    }
    let f = &c.frame;
    g.lod(Lod::Mid, |g| face.decal(g, f, Matte, 0.0, y1 - 0.12, LINTEL_D, face.len - 0.2, 0.24, trim));
}

/// [r41-homes] (fifth pass) A house's own coat: painted walls (siding,
/// boards, render) a shade lighter or darker and a touch warmer or cooler
/// than the next house of the same color, and the trim, by `key` (the
/// house's hash). Brick and stone walls keep their color.
/// So a street of houses reads as different houses from a few blocks.
///
/// [r41-homes] (sixth pass) The fifth pass's range barely read at the mid
/// camera (pale walls stayed pale and alike): the shade now runs 0.76 to
/// 1.16, about two in three painted houses are repainted toward a real house
/// paint ([`HOUSE_PAINTS`]: sage, butter, sky, slate, tan, olive, rose,
/// blue-gray, barn red, cream), and seven houses in ten get a colored trim
/// (corner boards, frieze, window frames), so the outline differs too.
pub(crate) fn house_coat(key: u64, wall: (Surface, [f32; 3]), trim: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    const TRIMS: [[f32; 3]; 7] = [[0.84, 0.8, 0.68], [0.17, 0.17, 0.18], [0.13, 0.23, 0.15], [0.34, 0.12, 0.1], [0.12, 0.15, 0.25], [0.55, 0.55, 0.52], [0.4, 0.3, 0.2]];
    let u = |shift: u32| ((key >> shift) & 0xFF) as f32 / 256.0;
    if !matches!(wall.0.base(), Siding | Wood | Plaster | Stucco | Concrete) {
        return (wall.1, trim);
    }
    let base = if u(43) < 0.65 { mix(wall.1, HOUSE_PAINTS[(key >> 51) as usize % HOUSE_PAINTS.len()], 0.72) } else { wall.1 };
    let shade = mul(base, 0.76 + 0.4 * u(3));
    let tint = if u(11) < 0.5 { [0.92, 0.84, 0.7] } else { [0.7, 0.78, 0.86] };
    let wall_c = mix(shade, mul(tint, shade[0].max(shade[1]).max(shade[2])), 0.12 + 0.12 * u(19)).map(|v| v.min(0.93));
    let trim = if u(27) < 0.3 { trim } else { mul(TRIMS[(key >> 35) as usize % TRIMS.len()], (trim[0] + trim[1] + trim[2]) / 3.0 / 0.84 * 0.25 + 0.75) };
    (wall_c, trim)
}

/// [r41-homes] (sixth pass) House paints seen on real streets (linear
/// colors): sage, butter yellow, sky blue, slate gray, tan, olive, dusty
/// rose, blue-gray, barn red, cream. [`house_coat`] mixes a wall toward one.
const HOUSE_PAINTS: [[f32; 3]; 10] = [
    [0.42, 0.5, 0.38],
    [0.8, 0.68, 0.36],
    [0.46, 0.6, 0.72],
    [0.36, 0.38, 0.4],
    [0.62, 0.5, 0.36],
    [0.44, 0.44, 0.28],
    [0.72, 0.5, 0.46],
    [0.3, 0.38, 0.48],
    [0.44, 0.16, 0.12],
    [0.86, 0.8, 0.64],
];

/// Where patch `k` of `n` goes along a face `len` long: in its own slot
/// (patches at one depth must not overlap: they would z-fight), `want`
/// wide or the slot less 0.1 m, placed in it by `r` (0..1). Its middle
/// and width; `None` when the slot is under 0.4 m.
pub(crate) fn slot(len: f32, n: u64, k: u64, want: f32, r: f32) -> Option<(f32, f32)> {
    let sw = (len - 0.2) / n.max(1) as f32;
    let pw = want.min(sw - 0.1);
    if pw < 0.4 {
        return None;
    }
    Some((-len * 0.5 + 0.1 + (k as f32 + 0.5) * sw + (r - 0.5) * (sw - pw - 0.1).max(0.0), pw))
}

/// A hairline crack in render (within `span`, the wall's bottom and top): from (`t`, `y`) out along the face by
/// `side` and up or down by `up`, `len` long, in three kinked runs.
#[allow(clippy::too_many_arguments)]
fn crack_line(g: &mut Geometry, c: &Ctx, face: &Face, s: Surface, t: f32, y: f32, side: f32, up: f32, len: f32, col: [f32; 3], k: u64, half: f32, span: (f32, f32)) {
    let f = &c.frame;
    let (mut pt, mut py) = (t, y);
    let seg = len / 3.0;
    for j in 0..3u64 {
        let a = 0.6 + 0.5 * spot01(c, 0x6B1A, face.mid(), k * 4 + j);
        let (dt, dy) = (side * seg * a.cos(), up * seg * a.sin());
        let (nt, ny) = (pt + dt, py + dy);
        // It stops at the face's ends and within the wall's height (a
        // crack off a ground-floor sill ran into the ground).
        if nt.abs() > half || ny < span.0 || ny > span.1 {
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

/// [r41-homes] (fifth pass) The openings `hk::flat_windows` and
/// [`flat_depth`] lay out on `face` (`spacing` apart, `floors` from `y0`
/// every `fh`): each window's `t` and width, each storey's sill-to-head
/// heights (frame included). For [`wall_grain`] on the walled blocks and
/// megablock towers, so their repaint bands and panels keep off the glass.
pub(crate) fn flat_grid(face: &Face, y0: f32, floors: i32, fh: f32, spacing: f32) -> (Vec<(f32, f32)>, Vec<(f32, f32)>) {
    let Some(grid) = FlatGrid::of(face, fh, spacing).filter(|_| floors >= 1) else {
        return (Vec::new(), Vec::new());
    };
    // The frame round the glass, 8 cm each side.
    let (w, h) = (grid.w + 0.16, grid.h + 0.16);
    let slots = (0..grid.count).map(|i| (grid.t(i), w)).collect();
    let rows = (0..floors).map(|k| FlatGrid::row(y0, k, fh)).map(|y| (y - h * 0.5, y + h * 0.5)).collect();
    (slots, rows)
}

/// A flat roof's covering inside its parapet (`poly` inset by `inset`) at
/// `y`: bitumen felt, grayer and patchier with wear (the roof was the
/// wall's own brick or concrete, which reads wrong from above). Base mesh:
/// the roof is what the far camera sees.
pub(crate) fn felt_roof(g: &mut Geometry, c: &Ctx, poly: &[glam::Vec2], y: f32, inset: f32) {
    let roof = offset_poly(poly, inset);
    // Every edge of a roof inset all round stands under a parapet.
    let walls = vec![inset > 0.0; roof.len()];
    let key = poly_center(&roof);
    felt_cover(g, c, &roof, &walls, y, key);
}

/// [r41-homes] (sixth pass) [`felt_roof`] with an inset per edge of `poly`
/// (`insets[i]` for the edge from vertex `i`; a counter-clockwise outline,
/// as lots are): an edge inset more than nothing stands under a parapet
/// and gets the dirt and moss along its foot, an edge left where it is
/// runs on into the next roof (a courtyard block's wings meet on their
/// diagonal joins, with no parapet there). The pieces of one roof share
/// one felt (its color keyed to the lot, not the piece).
pub(crate) fn felt_roof_edges(g: &mut Geometry, c: &Ctx, poly: &[glam::Vec2], y: f32, insets: &[f32]) {
    if insets.len() != poly.len() {
        return;
    }
    let roof = inset_edges(poly, insets);
    let walls: Vec<bool> = insets.iter().map(|&i| i > 0.0).collect();
    felt_cover(g, c, &roof, &walls, y, glam::Vec2::ZERO);
}

/// [`offset_edges`] inward whichever way `poly` winds (edge `i` of the
/// result is edge `i` of `poly`, moved in by `insets[i]`).
fn inset_edges(poly: &[glam::Vec2], insets: &[f32]) -> Vec<glam::Vec2> {
    let n = poly.len();
    if polygon_area(poly) >= 0.0 || n < 3 {
        return offset_edges(poly, insets);
    }
    // Reversed, edge `j` runs from vertex `n - 1 - j` to `n - 2 - j`: the
    // original edge `n - 2 - j`.
    let rev: Vec<glam::Vec2> = poly.iter().rev().copied().collect();
    let irev: Vec<f32> = (0..n).map(|j| insets[(2 * n - 2 - j) % n]).collect();
    let mut out = offset_edges(&rev, &irev);
    out.reverse();
    out
}

/// The felt itself over `roof` (its edges `walls[i]` under a parapet),
/// its color by the spot `key`.
fn felt_cover(g: &mut Geometry, c: &Ctx, roof: &[glam::Vec2], walls: &[bool], y: f32, key: glam::Vec2) {
    if roof.len() < 3 {
        return;
    }
    // [r41-homes] (fifth pass) Near black when new, sun-grayed when old
    // (it read as a clean light gray from a few blocks).
    let col = mix([0.035, 0.034, 0.033], [0.15, 0.147, 0.14], (0.1 + 0.65 * c.wear + 0.25 * spot01(c, 0xFE00, key, 0)).min(1.0));
    ground(g, &c.frame, RoofFelt, roof, y + 0.031, col);
    felt_dress(g, c, roof, walls, y + 0.031, col);
}

/// [r41-homes] (fourth pass) What a felt roof shows from above, in
/// `Lod::Mid` (it was one flat gray): the seams of the rolls laid along
/// its long side about every metre, strips patched in newer black felt or
/// gone silver, ponding stains where water stands, and a drain or two
/// toward the low corners, each in a darker stain. `roof` is the felt's
/// outline at `y` (`walls[i]`: edge `i` stands under a parapet), `col` its
/// color. By hashes of the spot.
///
/// [r41-homes] (sixth pass) The layers sit at least 1.5 mm apart (patches,
/// seams, stains, the parapet strip, ponds, moss, the drain): 0.2 mm apart
/// they could fight on a lot far from the origin.
fn felt_dress(g: &mut Geometry, c: &Ctx, roof: &[glam::Vec2], walls: &[bool], y: f32, col: [f32; 3]) {
    use glam::Vec2;
    use nd_sim::zoning::point_in_polygon;
    let f = &c.frame;
    let n = roof.len();
    // The long side sets the rolls' direction.
    let (mut ax, mut best) = (Vec2::X, 0.0);
    for i in 0..n {
        let e = roof[(i + 1) % n] - roof[i];
        if e.length() > best {
            (ax, best) = (e.normalize_or_zero(), e.length());
        }
    }
    let ay = ax.perp();
    let cen = poly_center(roof);
    let (lo, hi) = roof.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| {
        let v = (*p - cen).dot(ay);
        (lo.min(v), hi.max(v))
    });
    // Where the line `cen + ay * v + ax * s` runs over the roof: the spans
    // of `s` between its crossings of the outline.
    let spans = |v: f32| -> Vec<(f32, f32)> {
        let o = cen + ay * v;
        let mut xs: Vec<f32> = Vec::new();
        for i in 0..n {
            let (p, q) = (roof[i] - o, roof[(i + 1) % n] - o);
            let (pv, qv) = (p.dot(ay), q.dot(ay));
            if (pv > 0.0) != (qv > 0.0) {
                let k = pv / (pv - qv);
                xs.push(p.dot(ax) + (q.dot(ax) - p.dot(ax)) * k);
            }
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        xs.chunks(2).filter(|w| w.len() == 2).map(|w| (w[0] + 0.15, w[1] - 0.15)).filter(|(a, b)| b > a).collect()
    };
    let quad = |v: f32, s0: f32, s1: f32, half: f32| -> Vec<Vec2> {
        let o = cen + ay * v;
        vec![o + ax * s0 - ay * half, o + ax * s1 - ay * half, o + ax * s1 + ay * half, o + ax * s0 + ay * half]
    };
    let h = |salt: u64, k: u64| spot01(c, salt, cen, k);
    let seam = mul(col, 0.55);
    g.lod(Lod::Mid, |g| {
        // Patched strips first (under the seams): a roll's width, part of
        // its run, in fresh black felt or sun-silvered.
        let rolls = ((hi - lo) / 1.0).floor().max(1.0) as i32;
        let pitch = (hi - lo) / rolls as f32;
        for r in 0..rolls {
            let v = lo + (r as f32 + 0.5) * pitch;
            if h(0xFE01, r as u64) > 0.22 + 0.3 * c.wear {
                continue;
            }
            for (s0, s1) in spans(v) {
                let len = (s1 - s0) * (0.3 + 0.6 * h(0xFE02, r as u64));
                let a = s0 + (s1 - s0 - len) * h(0xFE03, r as u64);
                let tone = if h(0xFE04, r as u64) < 0.55 { mul(col, 0.45) } else { mix(col, [0.3, 0.3, 0.29], 0.25) };
                ground(g, f, RoofFelt, &quad(v, a, a + len, pitch * 0.5 - 0.04), y + 0.003, tone);
            }
        }
        // The seams between the rolls.
        for r in 1..rolls {
            let v = lo + r as f32 * pitch;
            for (s0, s1) in spans(v) {
                ground(g, f, RoofFelt, &quad(v, s0, s1, 0.035), y + 0.0055, seam);
            }
        }
        // A drain or two toward the corners, each in a ponding stain, and
        // a stain or two out on the open roof.
        let corners: Vec<Vec2> = {
            let mut cs: Vec<(f32, Vec2)> = roof.iter().map(|p| ((*p - cen).dot(ax + ay * 0.37), *p)).collect();
            cs.sort_by(|a, b| a.0.total_cmp(&b.0));
            cs.iter().map(|(_, p)| *p).collect()
        };
        let drains = if best > 14.0 { 2 } else { 1 };
        for k in 0..drains {
            let corner = if k == 0 { corners[0] } else { corners[n - 1] };
            let p = corner + (cen - corner).normalize_or_zero() * 1.6;
            if !point_in_polygon(p, roof) {
                continue;
            }
            // [r41-homes] (fifth pass) Bigger and darker: the silt ring
            // round the pond, the pond, the drain's dome.
            let r = (1.4 + 1.2 * h(0xFE05, k as u64)).min(distance_to_boundary(p, roof) - 0.1);
            if r < 0.5 {
                continue;
            }
            let rot = 6.0 * h(0xFE06, k as u64);
            ground(g, f, RoofFelt, &ragged_blob(p.x, p.y, r, rot), y + 0.014, mix(mul(col, 0.9), [0.2, 0.18, 0.13], 0.4));
            ground(g, f, RoofFelt, &ragged_blob(p.x, p.y, r * 0.72, rot + 1.3), y + 0.0155, mul(col, 0.35));
            ground(g, f, Metal, &ngon(p.x, p.y, 0.3, 8, 0.0), y + 0.0185, [0.05, 0.05, 0.05]);
            ground(g, f, Metal, &ngon(p.x, p.y, 0.2, 8, 0.0), y + 0.0215, [0.24, 0.24, 0.22]);
        }
        for k in 0..3u64 {
            let p = cen + ax * (best * 0.35 * (h(0xFE07, k) - 0.5)) + ay * ((hi - lo) * 0.6 * (h(0xFE08, k) - 0.5));
            if h(0xFE09, k) < 0.75 && point_in_polygon(p, roof) && distance_to_boundary(p, roof) > 1.8 {
                let r = (1.0 + 1.1 * h(0xFE0A, k)).min(distance_to_boundary(p, roof) - 0.3);
                ground(g, f, RoofFelt, &ragged_blob(p.x, p.y, r, 6.0 * h(0xFE0B, k)), y + 0.008 + 0.0015 * k as f32, mix(mul(col, 0.7), [0.16, 0.14, 0.1], 0.3));
            }
        }
        // [r41-homes] (fifth pass) Dirt and moss along the parapet's foot,
        // where the wind leaves grit and the water stands last: a dark
        // strip round the edge, greener in the corners the sun misses.
        // [r41-homes] (sixth pass) Only along the edges under a parapet (a
        // courtyard's wings showed dark diagonals where they meet), inward
        // by the outline's winding (the centroid is wrong on a concave
        // roof), and mitred at the corners by one inset outline (the
        // strips overlapped there, 0.2 mm apart); the moss well inside the
        // felt (it poked out through the parapet and the wall).
        let ccw = polygon_area(roof) >= 0.0;
        let widths: Vec<f32> = (0..n).map(|i| if walls.get(i).copied().unwrap_or(false) { 0.35 + 0.3 * h(0xFE0C, i as u64) } else { 0.0 }).collect();
        let inner = inset_edges(roof, &widths);
        let foot = mix(mul(col, 0.6), [0.06, 0.055, 0.03], 0.5);
        for i in 0..n {
            let (a, b) = (roof[i], roof[(i + 1) % n]);
            let e = b - a;
            if widths[i] <= 0.0 || e.length() < 1.0 {
                continue;
            }
            let inward = if ccw { e.perp() } else { -e.perp() }.normalize_or_zero();
            ground(g, f, RoofFelt, &[a, b, inner[(i + 1) % n], inner[i]], y + 0.0125, foot);
            if h(0xFE0D, i as u64) < 0.35 + 0.4 * c.wear {
                let r0 = 0.5 + 0.6 * h(0xFE0F, i as u64);
                let q = a + e * (0.15 + 0.7 * h(0xFE0E, i as u64)) + inward * (r0 + 0.05);
                if point_in_polygon(q, roof) {
                    let r = r0.min(distance_to_boundary(q, roof) - 0.05);
                    if r >= 0.25 {
                        ground(g, f, RoofFelt, &ragged_blob(q.x, q.y, r, 6.0 * h(0xFE10, i as u64)), y + 0.017, mix(col, [0.07, 0.12, 0.03], 0.75));
                    }
                }
            }
        }
    });
}

/// Brackets under a cornice (`Lod::Mid`) on one `face`: the corbels or
/// pressed-metal modillions that carry a walk-up's cornice, about every
/// `spacing`, hanging 0.32 m from `y` and standing `proud` out, on the
/// piers only: none within 0.2 m of a window in `openings` (each window's
/// `t` and width; they crossed the top floor's window heads).
#[allow(clippy::too_many_arguments)]
pub(crate) fn cornice_brackets(g: &mut Geometry, c: &Ctx, face: &Face, y: f32, proud: f32, spacing: f32, s: Surface, color: [f32; 3], openings: &[(f32, f32)]) {
    if face.len < 2.0 {
        return;
    }
    let f = &c.frame;
    let n = (face.len / spacing).floor().max(1.0) as i32;
    g.lod(Lod::Mid, |g| {
        for i in 0..=n {
            let t = -face.len * 0.5 + 0.15 + (face.len - 0.3) * i as f32 / n as f32;
            if openings.iter().any(|&(tw, ww)| (t - tw).abs() < ww * 0.5 + 0.08 + 0.2) {
                continue;
            }
            // Its front, underside and sides (8 triangles; the top is
            // under the cornice, the back in the wall).
            let p = |u: f32, v: f32, d: f32| f.at2(face.at(t + u, d), v);
            let (a, b, d0, d1) = (y - 0.32, y, 0.003, proud + 0.003);
            let along = f.dir3(face.tangent);
            let m = g.part(s);
            m.quad_facing([p(-0.08, a, d1), p(0.08, a, d1), p(0.08, b, d1), p(-0.08, b, d1)], f.dir3(face.out), rgba(color));
            m.quad_facing([p(-0.08, a, d0), p(0.08, a, d0), p(0.08, a, d1), p(-0.08, a, d1)], -Vec3::Y, rgba(mul(color, 0.6)));
            m.quad_facing([p(-0.08, a, d0), p(-0.08, b, d0), p(-0.08, b, d1), p(-0.08, a, d1)], -along, rgba(mul(color, 0.85)));
            m.quad_facing([p(0.08, a, d0), p(0.08, b, d0), p(0.08, b, d1), p(0.08, a, d1)], along, rgba(mul(color, 0.85)));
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
    let Some(grid) = FlatGrid::of(face, fh, spacing) else { return };
    if floors < 1 || c.reach_out(face) < -0.25 {
        return;
    }
    let (w, h) = (grid.w, grid.h);
    let f = &c.frame;
    g.lod(Lod::Mid, |g| {
        for k in 0..floors {
            let y = FlatGrid::row(y0, k, fh);
            for i in 0..grid.count {
                let t = grid.t(i);
                returns(g, c, face, t, y, w - 0.02, h - 0.02, 0.131, mul(wall, 0.8));
                let top = f.at2(face.at(t, SHADOW_D), y + h * 0.5 - 0.01);
                super::gradient3(g, Glass, top, f.dir3(face.tangent), f.dir3(face.out), w - 0.03, (h * 0.2).min(0.25), [0.02, 0.02, 0.025], mul(c.palette.glass_dark, 0.85));
            }
        }
    });
}

/// A sill or ledge on `face` at `t`, its top at `y_top`, `w` wide,
/// standing `proud` out and `thick` deep: its front, top and underside
/// (6 triangles; the ends are a few centimetres and a box's back is in the
/// wall: a box was 12).
#[allow(clippy::too_many_arguments)]
pub(crate) fn sill_ledge(g: &mut Geometry, c: &Ctx, face: &Face, s: Surface, t: f32, y_top: f32, w: f32, proud: f32, thick: f32, color: [f32; 3]) {
    let f = &c.frame;
    let p = |u: f32, v: f32, d: f32| f.at2(face.at(t + u, d), v);
    let (hw, yb) = (w * 0.5, y_top - thick);
    let out = f.dir3(face.out);
    let m = g.part(s);
    m.quad_facing([p(-hw, yb, proud), p(hw, yb, proud), p(hw, y_top, proud), p(-hw, y_top, proud)], out, rgba(color));
    m.quad_facing([p(-hw, y_top, 0.0), p(hw, y_top, 0.0), p(hw, y_top, proud), p(-hw, y_top, proud)], Vec3::Y, rgba(mul(color, 1.08)));
    m.quad_facing([p(-hw, yb, 0.0), p(hw, yb, 0.0), p(hw, yb, proud), p(-hw, yb, proud)], -Vec3::Y, rgba(mul(color, 0.7)));
}

/// The returns of an opening (`w` by `h` at `t`, `y` on `face`) from the
/// glass out to `depth`: the two jambs and the sill's (6 triangles), the
/// depth a block of flats' windows show from a few blocks off without a
/// full surround (16), for the walls of hundreds of windows. The head's
/// shadow on the glass is the caller's.
#[allow(clippy::too_many_arguments)]
pub(crate) fn returns(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, depth: f32, color: [f32; 3]) {
    if w <= 0.05 || h <= 0.05 || depth <= PANE {
        return;
    }
    let f = &c.frame;
    let along = f.dir3(face.tangent);
    let p = |u: f32, v: f32, d: f32| f.at2(face.at(t + u, d), y + v);
    let (hw, hh) = (w * 0.5, h * 0.5);
    let back = PANE - 0.012;
    let inner = rgba(mul(color, 0.72));
    let m = g.part(Matte);
    m.quad_facing([p(-hw, -hh, back), p(hw, -hh, back), p(hw, -hh, depth), p(-hw, -hh, depth)], Vec3::Y, rgba(mul(color, 0.86)));
    m.quad_facing([p(-hw, -hh, back), p(-hw, hh, back), p(-hw, hh, depth), p(-hw, -hh, depth)], along, inner);
    m.quad_facing([p(hw, -hh, back), p(hw, hh, back), p(hw, hh, depth), p(hw, -hh, depth)], -along, inner);
}
