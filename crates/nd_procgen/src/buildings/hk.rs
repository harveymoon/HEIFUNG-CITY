//! [r4-style] The Hong Kong detail pass for the walled blocks and pencil
//! towers (docs/STYLE_REFERENCE.md, section 1): a deep ledge over the
//! shops, a different frame per flat, AC units under most windows with
//! damp streaks below, steel cages, a stair and lift core up one side with
//! pipes on it, tile bands, roller shutters and striped awnings, a podium
//! billboard, corner neon and a roof of railings, aerials, tanks and shacks.
//!
//! Everything here is drawn from the building's own seed: the street level
//! and the roof from [`stream`] (a stream of its own, so the building's
//! main stream, and with it its windows, signs and mass, runs as it did
//! before the detail existed), and the per-flat choices from a hash of the
//! seed, the face, the floor and the column. Small parts go into the
//! detail layers ([`Lod`]) that the renderer drops with distance.

use super::kit::*;
use super::parts::*;
use super::{Ctx, Face};
use crate::hash::hash2_salted;
use crate::surface::{Geometry, Lod, Surface, Surface::*};
use glam::{Vec2, Vec3};
use rand::Rng;

/// Salt of the detail stream.
const DETAIL_STREAM: u64 = 0x4B10_0D;
/// Salt of the per-flat hash.
const FLAT_SALT: u64 = 0x4B_F1A7;

/// Depths off the wall (see `crate::depth`): tile bands under the frames,
/// the frames under the grime (0.02), streaks between the grime and the
/// graffiti (0.024), mullions just proud of the glazing (0.04).
const BAND: f32 = 0.008;
const FRAME: f32 = 0.012;
const STREAK: f32 = 0.0215;
const MULLION: f32 = 0.046;

/// The colour of damp run down a wall from a drip.
fn damp(c: &Ctx) -> [f32; 3] {
    mul(mix(c.palette.rust_stain, [0.30, 0.32, 0.28], 0.65), 0.75)
}

/// The building's detail stream.
pub fn stream(c: &Ctx) -> nd_sim::SimRng {
    nd_sim::rng_for(c.seed, DETAIL_STREAM)
}

/// A face's identity for the per-flat hash: its middle, to the decimetre.
fn face_key(face: &Face) -> u64 {
    let m = face.mid();
    hash2_salted((m.x * 10.0).round() as i64 as u64, (m.y * 10.0).round() as i64 as u64, FLAT_SALT)
}

/// 0..1 from sixteen bits of a hash, from bit `shift`.
fn unit(h: u64, shift: u32) -> f32 {
    ((h >> shift) & 0xFFFF) as f32 / 65_536.0
}

/// A box against a face with no back: `t` along, centred at height `y`,
/// its back `d` proud of the wall and `size` (along, up, out). Ten
/// triangles where a closed box spends twelve on a face pressed to the wall.
#[allow(clippy::too_many_arguments)]
pub fn wall_box(g: &mut Geometry, c: &Ctx, s: Surface, face: &Face, t: f32, y: f32, d: f32, size: Vec3, color: [f32; 3]) {
    let f = &c.frame;
    let (hx, hy, hz) = (size.x * 0.5, size.y * 0.5, size.z * 0.5);
    let centre = f.at2(face.at(t, d + hz), y);
    let along = f.dir3(face.tangent);
    let out = f.dir3(face.out);
    let col = rgba(color);
    let m = g.part(s);
    m.decal(centre + out * hz, along, Vec3::Y, size.x, size.y, out, col);
    m.decal(centre + Vec3::Y * hy, along, out, size.x, size.z, Vec3::Y, col);
    m.decal(centre - Vec3::Y * hy, along, out, size.x, size.z, -Vec3::Y, col);
    m.decal(centre + along * hx, out, Vec3::Y, size.z, size.y, along, col);
    m.decal(centre - along * hx, out, Vec3::Y, size.z, size.y, -along, col);
}

// ── windows ──────────────────────────────────────────────────────────────────

/// Window frame colours: white aluminium, grey aluminium, green-painted
/// steel, dark timber, faded red, black.
const FRAMES: [[f32; 3]; 6] = [[0.80, 0.80, 0.76], [0.56, 0.57, 0.58], [0.26, 0.38, 0.31], [0.30, 0.22, 0.16], [0.55, 0.26, 0.22], [0.12, 0.12, 0.13]];

/// What dresses the windows of a face.
#[derive(Clone, Copy)]
pub struct FlatDress {
    /// Chance of an AC unit under a window on top of the facade's own.
    pub more_ac: f32,
    /// Leave the bottom floor's AC units out: a ledge runs under it.
    pub ledge_below: bool,
    /// [r20-photo] Set the lower windows in reveals with sills (below
    /// `REVEAL_UP_TO`); the walled city's rough cells keep flat frames.
    pub deep: bool,
}

/// [`dense_windows`] in the Hong Kong way: the same glazing, cages and AC
/// units at the same windows from the same draws of `rng`, and then from the
/// per-flat hash a frame (and mullion, transom or sill) that changes from
/// flat to flat, more AC units, a damp streak under some. Cages and AC units
/// are detail ([`Lod::Mid`], [`Lod::Near`]); the glazing is the base mesh.
/// [r41-homes] (sixth pass) The one layout of a block of flats' crammed
/// windows on a face, for [`flat_windows`] and everything that keeps to
/// its glass (the depth from a few blocks, the wall's grain): `count`
/// windows `w` by `h`, `step` apart across the face less 0.4 m each end.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatGrid {
    pub usable: f32,
    pub count: i32,
    pub step: f32,
    pub w: f32,
    pub h: f32,
}

impl FlatGrid {
    /// The windows on `face`, about `spacing` apart, storeys `fh` high;
    /// `None` where not one fits.
    pub(crate) fn of(face: &Face, fh: f32, spacing: f32) -> Option<FlatGrid> {
        let usable = face.len - 0.8;
        let count = (usable / spacing).floor() as i32;
        if count < 1 {
            return None;
        }
        let step = usable / count as f32;
        Some(FlatGrid { usable, count, step, w: (step * 0.62).min(1.3), h: (fh * 0.45).min(1.5) })
    }
    /// Window `i`'s middle along the face.
    pub(crate) fn t(&self, i: i32) -> f32 {
        -self.usable * 0.5 + (i as f32 + 0.5) * self.step
    }
    /// Storey `k`'s window middle, the rows starting from `y0`.
    pub(crate) fn row(y0: f32, k: i32, fh: f32) -> f32 {
        y0 + k as f32 * fh + fh * 0.52
    }
}

#[allow(clippy::too_many_arguments)]
pub fn flat_windows(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y0: f32, floors: i32, fh: f32, spacing: f32, ac: f32, cages: f32, dress: FlatDress) {
    flat_windows_at(g, c, rng, face, y0, floors, fh, spacing, ac, cages, dress, None, false);
}

/// [r41-districts] [`flat_windows`] on a wall whose surface and colour
/// the caller knows (`wall`): the sill streaks are drawn in it and fade
/// into it ([`sill_streaks`]). Without it they take the look's mean wall
/// tone.
#[allow(clippy::too_many_arguments)]
pub fn flat_windows_on(
    g: &mut Geometry,
    c: &Ctx,
    rng: &mut impl Rng,
    face: &Face,
    y0: f32,
    floors: i32,
    fh: f32,
    spacing: f32,
    ac: f32,
    cages: f32,
    dress: FlatDress,
    wall: Option<(Surface, [f32; 3])>,
) {
    flat_windows_at(g, c, rng, face, y0, floors, fh, spacing, ac, cages, dress, wall, true);
}

/// The flats' windows. `mid`: the district styles' (r41-districts) deep
/// reveal and cast sill on every floor from a few blocks off
/// ([`flat_windows_on`]); without it the floors over `REVEAL_UP_TO` keep
/// main's shallow reveal within 140 m (`Lod::Close`), as the mega-blocks'
/// towers ([`flat_windows`]), whose hundreds of windows stay in budget.
#[allow(clippy::too_many_arguments)]
fn flat_windows_at(
    g: &mut Geometry,
    c: &Ctx,
    rng: &mut impl Rng,
    face: &Face,
    y0: f32,
    floors: i32,
    fh: f32,
    spacing: f32,
    ac: f32,
    cages: f32,
    dress: FlatDress,
    wall: Option<(Surface, [f32; 3])>,
    mid: bool,
) {
    let Some(grid) = FlatGrid::of(face, fh, spacing) else { return };
    if floors < 1 {
        return;
    }
    let (count, w, h) = (grid.count, grid.w, grid.h);
    let lit = c.lit_chance();
    let room = c.reach_out(face);
    let key = face_key(face) ^ c.seed;
    let wear = c.wear;
    let (cage_s, cage_c) = outdoor_steel(c, mul(c.palette.steel, 0.55));
    let ac_cols = [mul(c.palette.steel, 0.9), mul([0.78, 0.77, 0.72], 1.0 - 0.3 * wear), mul([0.66, 0.68, 0.66], 1.0 - 0.25 * wear)];
    // Damp reads as a soft darkening of the wall, not a rust texture.
    let streak = damp(c);
    // Two windows to a flat, more on a long face.
    let per_flat = if count > 6 { 3 } else { 2 };
    for k in 0..floors {
        let y = FlatGrid::row(y0, k, fh);
        for i in 0..count {
            let t = grid.t(i);
            // The glazing and the cage and AC draws, exactly as
            // `dense_windows` makes them.
            let r: f32 = rng.random();
            if r < c.wear * 0.25 {
                face.glaze(g, c, t, y, 0.04, w, h, Pane::Boarded);
            } else if coin(rng, lit) {
                let wc = pick(rng, &c.style.window_colors);
                let col = mul(wc, rng.random_range(0.45..0.95));
                face.glaze(g, c, t, y, 0.04, w, h, Pane::Lit(col));
            } else {
                face.glaze(g, c, t, y, 0.04, w, h, Pane::Dark);
            }
            let caged = room > -0.3 && coin(rng, cages);
            let boxed = !caged && room > -0.3 && coin(rng, ac);
            // The flat's own look, and this window's.
            let flat = hash2_salted(key, ((k as u64) << 20) | (i / per_flat) as u64, FLAT_SALT);
            let win = hash2_salted(flat, i as u64, FLAT_SALT + 1);
            let fc = mul(FRAMES[(flat % FRAMES.len() as u64) as usize], 1.0 - 0.35 * wear * unit(flat, 40));
            let kind = (flat >> 8) % 5;
            // [r20-photo] Set into the wall (near), and on about a third of the
            // flats a cast sill under the opening (mid).
            // (The reveal's face covers the old flat frame.) Only up to the
            // fourth floor or so (`REVEAL_UP_TO`), where the street sees it:
            // a tower of these is hundreds of windows, and its detail stays
            // in budget; higher up the flat frame stays.
            let deep = dress.deep && y < REVEAL_UP_TO && room > -0.25;
            // [r20-arch] Higher up (and on the walled city's cells) the same
            // reveal and sill come in within 140 m (`Lod::Close`, PD12): the
            // flat frame carries them from further off.
            let close = !deep && room > -0.25;
            // [r41-districts] Every floor's windows set deep in the wall
            // from a few blocks off (a tower of flat squares read as a
            // printed wall): the deep reveal in `Lod::Mid` wherever the
            // window has the room, the cast sill on a third of the flats.
            if !mid {
                // [r41 merge] Not a district style (the mega-blocks' towers):
                // main's draws, as before this round.
                if deep || close {
                    g.lod(if deep { Lod::Near } else { Lod::Close }, |g| face.reveal(g, c, t, y, w, h, 0.08, 0.087, fc));
                }
                if (deep || close) && kind != 4 && (flat >> 12) % 3 == 0 {
                    g.lod(if deep { Lod::Mid } else { Lod::Close }, |g| face.bx(g, &c.frame, Concrete, t, y - h * 0.5 - 0.05, 0.071, Vec3::new(w + 0.26, 0.07, 0.166), mix(fc, SILL_STONE, 0.6)));
                }
            } else if deep || close {
                g.lod(Lod::Mid, |g| face.deep_reveal(g, c, t, y, w, h, 0.08, (Matte, fc)));
                if kind != 4 && (flat >> 12) % 3 == 0 {
                    g.lod(Lod::Mid, |g| face.bx(g, &c.frame, Concrete, t, y - h * 0.5 - 0.115, 0.119, Vec3::new(w + 0.28, 0.08, 0.262), mix(fc, SILL_STONE, 0.6)));
                }
            } else if close {
                g.lod(Lod::Close, |g| face.reveal(g, c, t, y, w, h, 0.08, 0.087, fc));
                if kind != 4 && (flat >> 12) % 3 == 0 {
                    g.lod(Lod::Close, |g| face.bx(g, &c.frame, Concrete, t, y - h * 0.5 - 0.05, 0.071, Vec3::new(w + 0.26, 0.07, 0.166), mix(fc, SILL_STONE, 0.6)));
                }
            }
            g.lod(Lod::Near, |g| {
                if !deep {
                    face.decal(g, &c.frame, Matte, t, y, FRAME, w + 0.16, h + 0.16, fc);
                }
                if kind == 1 || kind == 3 {
                    face.decal(g, &c.frame, Matte, t, y, MULLION, 0.05, h, fc);
                }
                if kind == 2 || kind == 3 {
                    face.decal(g, &c.frame, Matte, t, y + h * 0.22, MULLION, w, 0.05, fc);
                }
                if kind == 4 {
                    // A painted sill under it.
                    face.decal(g, &c.frame, Matte, t, y - h * 0.5 - 0.14, MULLION, w + 0.3, 0.1, mul(fc, 0.9));
                }
            });
            // [r41-districts] Dirt washed off the sill down the wall (the
            // shared weathering), clear of the window below.
            if mid && room > -0.3 {
                sill_streaks(g, c, face, t, y - h * 0.5 - 0.12, w + 0.1, fh - h - 0.3, wall, win ^ flat.rotate_left(7));
            }
            if caged {
                g.lod(Lod::Mid, |g| cage(g, c, face, t, y, w, h, cage_s, cage_c));
                continue;
            }
            let more = room > -0.3 && unit(win, 0) < dress.more_ac;
            if !(boxed || more) || (k == 0 && dress.ledge_below) {
                continue;
            }
            let (ty, ya) = (t + w * 0.3, y - h * 0.5 - 0.3);
            if ya < 0.6 {
                continue;
            }
            // A window box or a split unit's condenser, on the wall.
            let split = unit(win, 16) < 0.4;
            let size = if split { Vec3::new(0.82, 0.56, 0.32) } else { Vec3::new(0.66, 0.44, 0.42) };
            let col = ac_cols[(win >> 32) as usize % ac_cols.len()];
            let ya = ya.min(y - h * 0.5 - size.y * 0.5 - 0.02);
            g.lod(Lod::Near, |g| {
                wall_box(g, c, Metal, face, ty, ya, 0.03, size, col);
                // [r41-districts] The two steel brackets it sits on, each an
                // arm under it and a strut back to the wall, on the floors
                // the street sees under them (`REVEAL_UP_TO`, as the
                // reveals); higher up the unit's own shadow hides them.
                let steel = mul(c.palette.steel, 0.45);
                let yb = ya - size.y * 0.5 - 0.025;
                if mid && ya < REVEAL_UP_TO {
                    for side in [-0.32f32, 0.32] {
                        let tb = ty + side * size.x;
                        // The arm: an angle under the unit (open to the wall);
                        // the strut: a flat bar, edge on to the street.
                        wall_box(g, c, Matte, face, tb, yb, 0.0, Vec3::new(0.035, 0.035, 0.03 + size.z + 0.05), steel);
                        flat_bar(g.part(Matte), c.frame.at2(face.at(tb, 0.0), yb - 0.32), c.frame.at2(face.at(tb, size.z * 0.8), yb), 0.035, c.frame.dir3(face.tangent), steel);
                    }
                }
                // On some a condensate hose down to the next sill, or a tray.
                if unit(win, 56) < 0.3 {
                    let len = (0.5 + 0.9 * unit(win, 40)).min(ya - size.y * 0.5 - 0.15);
                    if len > 0.2 {
                        let hx = ty - size.x * 0.4;
                        flat_bar(g.part(Matte), c.frame.at2(face.at(hx, 0.06), yb), c.frame.at2(face.at(hx, 0.06), yb - len), 0.025, c.frame.dir3(face.out), [0.85, 0.85, 0.82]);
                    }
                }
                // The grille (a split unit's fan).
                let gw = if split { 0.42 } else { 0.5 };
                face.decal(g, &c.frame, Matte, ty + if split { 0.12 } else { 0.0 }, ya, 0.03 + size.z + 0.008, gw, size.y * 0.7, DARK);
                // Damp down the wall from its drip.
                if unit(win, 48) < 0.25 + 0.45 * wear {
                    let len = 0.8 + 2.4 * unit(win, 24);
                    // Clear of the unit on the floor below.
                    let len = len.min(ya - size.y * 0.5 - 0.1).min(fh - 2.0 * size.y);
                    if len > 0.3 {
                        face.decal(g, &c.frame, Plaster, ty, ya - size.y * 0.5 - len * 0.5, STREAK, 0.22 + 0.25 * unit(win, 8), len, streak);
                    }
                }
            });
        }
    }
    // [r41-districts] The signs hung out over the street from the lower
    // flats, and a scaffold now and then: only on a street front, whose lot
    // edge is near so the street lies past it (`street_front`). A face
    // inside the lot (an alley, a court, the gap to the next cell) has the
    // building's other walls in front of it, not a street.
    if mid && street_front(c, face) {
        let scaffold = bamboo_scaffold(g, c, face, y0, floors, fh);
        if y0 < 12.0 {
            sign_forest(g, c, face, y0, y0 + floors as f32 * fh, fh, scaffold);
        }
    }
}

/// [r41-districts] How far a street front may stand back from its lot edge:
/// further back, what lies in front of the wall is the lot's own ground
/// (a forecourt, an alley, another cell of the block), not the street.
const STREET_ROOM: f32 = 2.4;

/// [r41-districts] Whether `face` looks onto the street: it faces the road
/// (-v) and its lot edge is within [`STREET_ROOM`]. A face across an alley
/// or a court inside the lot never is: the lot edge lies past the cell
/// opposite, at least an alley and a cell (over 5 m) away.
pub fn street_front(c: &Ctx, face: &Face) -> bool {
    face.is_front && c.reach_out(face) <= STREET_ROOM
}

/// A steel cage over a window: a floor and a tin roof on the wall, a post
/// at each side and bars across the front, open so a lit window shows.
#[allow(clippy::too_many_arguments)]
fn cage(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, s: Surface, col: [f32; 3]) {
    let d = 0.6;
    let (bot, top) = (y - h * 0.5 - 0.3, y + h * 0.5 + 0.25);
    wall_box(g, c, s, face, t, bot, 0.0, Vec3::new(w + 0.4, 0.08, d), col);
    wall_box(g, c, Metal, face, t, top, 0.0, Vec3::new(w + 0.5, 0.06, d + 0.1), mul(col, 0.85));
    for side in [-1.0f32, 1.0] {
        wall_box(g, c, s, face, t + side * (w * 0.5 + 0.17), (bot + top) * 0.5, 0.0, Vec3::new(0.05, top - bot, d), col);
    }
    for b in [-0.25f32, 0.25] {
        face.decal(g, &c.frame, Matte, t + b * w, (bot + top) * 0.5, d + 0.01, 0.035, top - bot, col);
    }
    face.decal(g, &c.frame, Matte, t, bot + 0.9, d + 0.012, w + 0.36, 0.04, col);
}

/// Tile bands between the window rows (the stained pink or brown tile on
/// one wing and bare render on the next): a flat band per floor, in the
/// base mesh since they read from afar.
pub fn tile_bands(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, color: [f32; 3]) {
    for k in 1..=floors {
        face.decal(g, &c.frame, Panel, 0.0, y0 + k as f32 * fh - fh * 0.02, BAND, face.len - 0.05, fh * 0.4, color);
    }
}

/// The tile a Hong Kong wing is faced in: stained pink, brown, pale green or
/// white, from the walls of the look so a district tint carries.
pub fn tile_tone(c: &Ctx, rng: &mut impl Rng) -> [f32; 3] {
    let base = pick(rng, &c.palette.plaster);
    let hue = [[0.66, 0.45, 0.43], [0.50, 0.33, 0.28], [0.52, 0.60, 0.54], [0.80, 0.79, 0.76]][rng.random_range(0..4)];
    mul(mix(base, hue, 0.6), 1.0 - 0.3 * c.wear)
}

// ── street level ─────────────────────────────────────────────────────────────

/// The deep ledge over the shops: a concrete slab out over the pavement
/// at `y` (its underside), `depth` deep, running `ext` (start, end) past the
/// face's ends where the ledge turns a corner, with lights under it.
#[allow(clippy::too_many_arguments)]
pub fn ledge(g: &mut Geometry, c: &Ctx, face: &Face, y: f32, depth: f32, ext: (f32, f32), color: [f32; 3]) {
    let f = &c.frame;
    let thick = 0.45;
    let len = face.len + ext.0 + ext.1;
    let mid = (ext.1 - ext.0) * 0.5;
    face.bx(g, f, Concrete, mid, y + thick * 0.5, depth * 0.5 - 0.05, Vec3::new(len, thick, depth + 0.1), color);
    // A darker drip band along its edge, and a row of lamps under it.
    face.decal(g, f, Matte, mid, y + thick * 0.5, depth + 0.012, len, thick * 0.5, mul(color, 0.55));
    let n = (face.len / 2.6).floor().max(1.0) as i32;
    let under = f.dir3(face.out);
    let along = f.dir3(face.tangent);
    for i in 0..n {
        let t = -face.len * 0.5 + (i as f32 + 0.5) * face.len / n as f32;
        let p = f.at2(face.at(t, depth * 0.6), y - 0.01);
        g.part(Glow).decal(p, along, under, 0.5, 0.1, -Vec3::Y, rgba(mul(c.palette.lamp, 0.7)));
    }
}

/// Which faces of a footprint get the ledge (the street faces) and how far
/// each runs on round its corners: `(face index, (start, end))`.
pub fn ledge_faces(c: &Ctx, poly: &[Vec2], outer: &[Vec2], depth: f32) -> Vec<(usize, (f32, f32))> {
    let faces = c.faces(poly);
    let on: Vec<bool> = faces.iter().map(|fc| fc.len > 3.0 && face_is_outer(fc, outer) && (fc.is_front || c.reach_out(fc) > 3.5)).collect();
    let n = faces.len();
    (0..n).filter(|&i| on[i]).map(|i| (i, (if on[(i + n - 1) % n] { depth } else { 0.0 }, if on[(i + 1) % n] { depth } else { 0.0 }))).collect()
}

/// Shops under the ledge: roller shutters (down, half up or open on a lit
/// shop), the shutter's drum, a lit fascia sign and a striped awning on
/// steel arms. Draws only from `rng` (the detail stream).
pub fn shops(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y0: f32, h: f32) {
    let f = &c.frame;
    let pal = c.palette;
    let len = face.len * 0.92;
    let units = (len / 4.6).floor().max(1.0) as i32;
    let unit_w = len / units as f32;
    let room = c.reach_out(face);
    let (shut_h, drum_y) = (h * 0.66, y0 + h * 0.72);
    for i in 0..units {
        let t = -len * 0.5 + (i as f32 + 0.5) * unit_w;
        let state = rng.random::<f32>() - 0.4 * c.wear;
        let shutter = mul(pick(rng, &pal.metal_paint), 0.75 - 0.25 * c.wear);
        let w = unit_w * 0.86;
        if state > 0.25 {
            // Open: the lit shop behind the glass, the shutter rolled up.
            face.glaze(g, c, t, y0 + shut_h * 0.5, 0.04, w, shut_h, Pane::Dark);
            if coin(rng, 0.55 + 0.4 * c.lit_chance()) {
                let wc = pick(rng, &pal.glow_colors);
                face.glaze(g, c, t, y0 + shut_h * 0.5, 0.06, w * 0.96, shut_h * 0.92, Pane::Lit(mul(wc, 0.6)));
            }
            if state < 0.55 {
                // Half down.
                face.decal(g, f, Metal, t, y0 + shut_h * 0.8, 0.075, w, shut_h * 0.4, shutter);
            }
        } else {
            face.decal(g, f, Metal, t, y0 + shut_h * 0.5, 0.075, w, shut_h, shutter);
            if coin(rng, 0.5 + c.wear) {
                graffiti(g, c, rng, face, y0, y0 + shut_h, 0.6);
            }
        }
        // Pillar between the shops.
        face.decal(g, f, Concrete, t - unit_w * 0.5, y0 + h * 0.5, 0.03, unit_w - w - 0.04, h, mul(pick(rng, &pal.concrete), 0.8));
        g.lod(Lod::Mid, |g| wall_box(g, c, Metal, face, t, drum_y, 0.0, Vec3::new(w, 0.3, 0.26), mul(shutter, 0.8)));
        // The shop's name over it.
        if coin(rng, 0.85) {
            sign_board(g, c, rng, face, t, y0 + h * 0.9, unit_w * 0.78, h * 0.1);
        }
        let reach = (room + 0.6).min(1.6);
        if reach > 0.7 && coin(rng, 0.6) {
            let col = mul(pick(rng, &pal.awning_colors), 1.0 - 0.4 * c.wear);
            let stripe = if coin(rng, 0.6) { Some(mix(col, [0.85, 0.84, 0.8], 0.7)) } else { None };
            g.lod(Lod::Mid, |g| awning(g, c, face, t, drum_y + 0.15, unit_w * 0.84, reach, col, stripe));
        }
    }
}

/// A canvas awning sloping out from the wall at `y` to `reach`, with a
/// valance at its edge, stripes and two steel arms.
#[allow(clippy::too_many_arguments)]
pub(crate) fn awning(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, reach: f32, col: [f32; 3], stripe: Option<[f32; 3]>) {
    let f = &c.frame;
    let drop = reach * 0.42;
    let a = f.at2(face.at(t, 0.3), y);
    let b = f.at2(face.at(t, 0.3 + reach), y - drop);
    g.part(Tarp).slab(a, b, w, 0.05, rgba(col));
    let along = f.dir3(face.tangent);
    let down = (b - a).normalize_or_zero();
    let n = along.cross(down);
    let n = if n.y < 0.0 { -n } else { n };
    if let Some(sc) = stripe {
        let k = 4;
        let sw = w / (2 * k) as f32;
        for s in 0..k {
            let off = -w * 0.5 + (2 * s) as f32 * sw + sw * 0.5;
            g.part(Tarp).decal((a + b) * 0.5 + along * off + n * 0.006, along, down, sw, a.distance(b), n, rgba(sc));
        }
    }
    let out = f.dir3(face.out);
    g.part(Tarp).decal(b + out * 0.01 - Vec3::Y * 0.15, along, Vec3::Y, w, 0.3, out, rgba(mul(stripe.unwrap_or(col), 0.92)));
    // The arms, from the wall under the drum to the front corners.
    for side in [-1.0f32, 1.0] {
        let pa = f.at2(face.at(t + side * w * 0.48, 0.05), y - drop - 0.25);
        let pb = f.at2(face.at(t + side * w * 0.48, 0.3 + reach - 0.05), y - drop - 0.06);
        g.part(Matte).slab(pa, pb, 0.04, 0.04, rgba(CHARCOAL));
    }
}

/// A billboard on the podium: a framed board on brackets, its face a
/// poster in sign colours with lit lettering, and lamps on arms over it.
#[allow(clippy::too_many_arguments)]
pub fn podium_billboard(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y: f32, w: f32, h: f32) {
    let f = &c.frame;
    let pal = c.palette;
    let d = 0.35;
    face.bx(g, f, Matte, t, y, d, Vec3::new(w + 0.3, h + 0.3, 0.2), DARK);
    let poster = mul(pick(rng, &pal.sign_colors), 0.55 * (1.0 - 0.4 * c.wear));
    face.decal(g, f, Plaster, t, y, d + 0.11, w, h, mix(poster, [0.85, 0.82, 0.6], 0.35));
    let ink = mul(pick(rng, &pal.sign_colors), 1.0 - 0.5 * c.wear);
    let lines = if h > 2.2 { 2 } else { 1 };
    for l in 0..lines {
        let ly = y + h * (0.18 - 0.36 * l as f32) * (lines - 1) as f32;
        let n = ((w * 0.8) / (h * 0.32)).floor().clamp(2.0, 9.0) as i32;
        for i in 0..n {
            if coin(rng, 0.1 + 0.3 * c.wear) {
                continue;
            }
            let lt = t - w * 0.4 + (i as f32 + 0.5) * w * 0.8 / n as f32;
            face.decal(g, f, Glow, lt, ly, d + 0.125, w * 0.8 / n as f32 * 0.72, h * 0.26, ink);
        }
    }
    g.lod(Lod::Near, |g| {
        for k in 0..3 {
            let lt = t + (k as f32 - 1.0) * w * 0.35;
            face.bx(g, f, Matte, lt, y + h * 0.5 + 0.25, d + 0.35, Vec3::new(0.05, 0.05, 0.8), CHARCOAL);
        }
    });
    for k in 0..3 {
        let lt = t + (k as f32 - 1.0) * w * 0.35;
        face.bx(g, f, Glow, lt, y + h * 0.5 + 0.2, d + 0.72, Vec3::new(0.3, 0.08, 0.16), mul(pal.lamp, 0.8));
    }
}

// ── the core and its pipes ───────────────────────────────────────────────────

/// A run of pipes up a face from `y0` to `y1`: `n` risers side by side at
/// `t`, a bracket band every few floors and a branch into the wall now and
/// then, the "ladder" of pipes on a Hong Kong core. Near detail.
#[allow(clippy::too_many_arguments)]
pub fn pipe_run(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y0: f32, y1: f32, fh: f32, n: i32) {
    if y1 - y0 < 1.0 || n < 1 {
        return;
    }
    let pipe = mul(mix(c.style.trim_color, c.palette.steel, 0.5), 0.75 - 0.2 * c.wear);
    let rust = damp(c);
    let gap = 0.24;
    let h = y1 - y0;
    g.lod(Lod::Near, |g| {
        for k in 0..n {
            let tk = t + (k as f32 - (n - 1) as f32 * 0.5) * gap;
            let r = if k == 0 { 0.16 } else { 0.1 };
            wall_box(g, c, Metal, face, tk, y0 + h * 0.5, 0.04, Vec3::new(r, h, r), pipe);
        }
        let floors = (h / fh).floor() as i32;
        let w = (n - 1) as f32 * gap + 0.3;
        for fl in (1..floors).step_by(2) {
            let y = y0 + fl as f32 * fh;
            // Bracket band across the risers.
            face.decal(g, &c.frame, Matte, t, y, 0.22, w, 0.06, mul(pipe, 0.6));
            if coin(rng, 0.25 + 0.4 * c.wear) {
                let dt = rng.random_range(-0.2..0.2);
                face.decal(g, &c.frame, Plaster, t + dt, y - 0.6, STREAK, 0.3, 1.2, rust);
            }
        }
    });
}

/// A stair and lift core standing against one side of a tower (lot-local
/// `tower`), on the roof of the podium at `y0` and a storey over the
/// tower's `top`: a narrow shaft in a material of its own with slit
/// windows, a lift motor room on top and pipes up its outer face. Returns
/// the core's footprint, or `None` where the podium has no room for it.
#[allow(clippy::too_many_arguments)]
pub fn side_core(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, tower: &[Vec2], y0: f32, top: f32, fh: f32, color: [f32; 3]) -> Option<Vec<Vec2>> {
    let f = &c.frame;
    let (tlo, thi) = bounds(tower);
    let (plo, phi) = bounds(&c.poly);
    let (left, right) = (tlo.x - plo.x, phi.x - thi.x);
    let room = left.max(right);
    if room < 2.6 || thi.y - tlo.y < 5.0 {
        return None;
    }
    let cw = (room - 0.4).clamp(2.2, 3.6);
    let cd = ((thi.y - tlo.y) * 0.4).clamp(3.0, 5.0);
    let cv = tlo.y + (thi.y - tlo.y) * rng.random_range(0.45..0.6);
    let (u0, u1) = if right >= left { (thi.x - 0.2, thi.x + cw) } else { (tlo.x - cw, tlo.x + 0.2) };
    let core = clip_box(&c.poly, u0, u1, cv - cd * 0.5, cv + cd * 0.5);
    if core.is_empty() || !poly_inside(c, &core) {
        return None;
    }
    let h1 = top + fh * 0.8;
    extrude(g, f, Concrete, &core, y0, h1, color);
    parapet(g, c, &core, h1, 0.6, 0.15, Concrete, mul(color, 0.9));
    let outer_u = if right >= left { 1.0 } else { -1.0 };
    let floors = ((top - y0) / fh).floor() as i32;
    for face in c.faces(&core) {
        // The face against the tower is inside it.
        if face.len < 1.5 || face.out.x * outer_u < -0.5 {
            continue;
        }
        let side = face.out.x * outer_u > 0.5;
        // Slit windows up the stair, one a landing.
        for k in 0..floors {
            let y = y0 + k as f32 * fh + fh * 0.55;
            let pane = if coin(rng, c.lit_chance() * 0.6) { Pane::Lit(mul(c.palette.window_cold, 0.55)) } else { Pane::Dark };
            face.glaze(g, c, if side { 0.0 } else { face.len * 0.2 }, y, 0.04, 0.45, fh * 0.55, pane);
        }
        grime(g, c, rng, &face, y0, h1, 1.5);
        if side {
            // The pipe ladder up the outside.
            pipe_run(g, c, rng, &face, -face.len * 0.32, y0, h1, fh, 3);
            pipe_run(g, c, rng, &face, face.len * 0.34, y0, top, fh, 1);
        }
    }
    // Lift motor room.
    let room_poly = fit_inside(c, &scale_poly(&core, 0.7));
    // [sc-buildings] 2.5 m: the 2.1 m clear height EN 81-20 (5.2.6.3.2)
    // asks of a lift machine room, and its roof slab (it was 2.2 m).
    extrude(g, f, Concrete, &room_poly, h1, h1 + 2.5, mul(color, 0.92));
    g.lod(Lod::Near, |g| {
        let (p, h) = (poly_center(&room_poly), rng.random_range(2.0..3.5));
        yagi(g, c, rng, p, h1 + 2.5, h);
    });
    Some(core)
}

// ── the roof ─────────────────────────────────────────────────────────────────

/// A TV aerial: a mast with a boom and three to five elements across it.
fn yagi(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, y: f32, h: f32) {
    let f = &c.frame;
    let col = mul(c.palette.steel, 0.55);
    f.bx(g, Matte, p.x, y + h * 0.5, p.y, Vec3::new(0.05, h, 0.05), col);
    let yaw = rng.random_range(0.0..std::f32::consts::PI);
    let boom = rng.random_range(1.0..1.8);
    let (bx, bz) = (yaw.cos(), yaw.sin());
    f.bx_yaw(g, Matte, p.x, y + h - 0.2, p.y, Vec3::new(boom, 0.04, 0.04), col, yaw);
    let n = rng.random_range(3..=5);
    for k in 0..n {
        let s = (k as f32 / (n - 1) as f32 - 0.5) * boom * 0.9;
        let len = 0.9 - 0.12 * k as f32;
        f.bx_yaw(g, Matte, p.x + bx * s, y + h - 0.2, p.y + bz * s, Vec3::new(0.03, 0.03, len), col, yaw);
    }
}

/// A railing round a roof edge, inside it: posts and a top rail.
fn railing(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, color: [f32; 3]) {
    let f = &c.frame;
    for face in c.faces(poly) {
        if face.len < 1.0 {
            continue;
        }
        let n = (face.len / 1.8).ceil() as i32;
        for i in 0..=n {
            let t = -face.len * 0.5 + i as f32 * face.len / n as f32;
            let p = face.at(t, -0.1);
            g.part(Matte).boxed_open(f.at2(p, y + 0.5), Vec3::new(0.05, 1.0, 0.05), f.yaw(), rgba(color));
        }
        face.bx(g, f, Matte, 0.0, y + 1.02, -0.1, Vec3::new(face.len, 0.05, 0.05), color);
        face.bx(g, f, Matte, 0.0, y + 0.55, -0.1, Vec3::new(face.len, 0.03, 0.03), color);
    }
}

/// The clutter on a Hong Kong roof at `y`: a railing round it on top of
/// its parapet (`rail_y` over the roof), TV aerials and a dish (the tanks
/// and shacks are `antenna_forest`'s). Near detail but the dish (mid).
pub fn roof_clutter(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, roof: &[Vec2], y: f32, rail_y: f32) {
    let f = &c.frame;
    let pal = c.palette;
    let area = nd_sim::zoning::polygon_area(roof).abs();
    if area < 6.0 {
        return;
    }
    let inner = offset_poly(roof, 0.5);
    let (s, rail) = outdoor_steel(c, mul(pal.steel, 0.6));
    let rail = if s == Rust { mul(pal.rust, 0.8) } else { rail };
    g.lod(Lod::Near, |g| {
        railing(g, c, roof, y + rail_y, rail);
        let n = ((area / 30.0) as i32).clamp(1, 5);
        for _ in 0..n {
            if let Some(p) = random_in_poly(rng, &inner, 0.4) {
                let h = rng.random_range(2.2..4.5);
                yagi(g, c, rng, p, y, h);
            }
        }
    });
    if coin(rng, 0.45) {
        if let Some(p) = random_in_poly(rng, &inner, 1.0) {
            let r = rng.random_range(0.4..0.8);
            g.lod(Lod::Mid, |g| dish(g, f, p, y, r, pal.steel));
        }
    }
}

/// A vertical neon sign on the corner of a face near `end` (+1 the face's
/// `b` end, -1 its `a` end), running up `floors` storeys from `y0`.
pub fn corner_neon(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, end: f32, y0: f32, h: f32) {
    if face.len < 3.0 || c.reach_out(face) < 0.6 || h < 3.0 {
        return;
    }
    vertical_sign(g, c, rng, face, end * (face.len * 0.5 - 0.9), y0, h);
}

/// The end of a face nearer the street (the lot's -v side): +1 its `b`
/// end, -1 its `a` end.
pub fn street_end(face: &Face) -> f32 {
    if face.b.y < face.a.y { 1.0 } else { -1.0 }
}

// ── [r41-districts] the street's signs, scaffolds, brackets and roof huts ───

/// Salt of the per-face stream for the signs over the street.
const SIGN_SALT: u64 = 0x41_5167;
/// Salt of the per-face stream for a bamboo scaffold.
const SCAFFOLD_SALT: u64 = 0x41_5CAF;
/// Salt of the roof's own stream (huts, tanks, pots).
const ROOF_SALT: u64 = 0x41_2007;
/// Bamboo: a dry straw yellow, grayer with age.
const BAMBOO: [f32; 3] = [0.62, 0.55, 0.34];
/// Scaffold nets: the green, blue and orange nylon of Hong Kong sites.
const NETS: [[f32; 3]; 3] = [[0.16, 0.38, 0.22], [0.14, 0.26, 0.44], [0.62, 0.32, 0.12]];

/// How far a bamboo scaffold stands off the wall: clear of the cages
/// (0.7 m) and AC units.
const SCAFFOLD_D: f32 = 1.0;
/// How far past the lot edge a sign or a scaffold hung over the street may
/// reach (over the pavement, from the first floor up).
const OVER_STREET: f32 = 0.6;

/// A per-face stream: the face's identity, the building's seed and a salt,
/// so a new kind of detail never moves what the building's streams draw.
fn face_stream(c: &Ctx, face: &Face, salt: u64) -> nd_sim::SimRng {
    nd_sim::rng_for(c.seed ^ face_key(face), salt)
}

/// [r41-districts] A Chinese-looking character in a cell `s` square centered
/// at `(t, y)` on `face`, `d` proud: three to six strokes (bars across, posts
/// up, a box on one side) from the bits of `h`. Not a word: from across the
/// street it reads as a sign's lettering, as a real one does to most.
#[allow(clippy::too_many_arguments)]
pub(crate) fn glyph(g: &mut Geometry, c: &Ctx, s: Surface, face: &Face, t: f32, y: f32, d: f32, cell: f32, h: u64, col: [f32; 3]) {
    let f = &c.frame;
    let w = cell * 0.12;
    let half = cell * 0.42;
    let mut n = 0;
    // Bars across: top, middle, bottom, full width or short.
    for (k, dy) in [(0u32, 0.8f32), (1, 0.0), (2, -0.8)] {
        if (h >> k & 1 == 1) || (h >> (k + 16) & 1 == 1) || (k == 1 && n == 0) {
            let len = if (h >> (k + 3)) & 1 == 1 { half * 2.0 } else { half * 1.3 };
            face.decal(g, f, s, t, y + dy * half, d, len, w, col);
            n += 1;
        }
    }
    // Posts up: left, center, right, full height or hanging from the top.
    for (k, dt) in [(6u32, -0.75f32), (7, 0.0), (8, 0.75)] {
        if h >> k & 1 == 1 || (k == 7 && n < 3) {
            let len = if (h >> (k + 3)) & 1 == 1 { half * 2.0 } else { half * 1.1 };
            face.decal(g, f, s, t + dt * half, y + half - len * 0.5, d + 0.0005, w, len, col);
            n += 1;
        }
    }
    // Two short dots or ticks, as the strokes of many characters.
    if h >> 20 & 1 == 1 {
        for e in [-0.45f32, 0.45] {
            face.decal(g, f, s, t + e * half, y - half * 0.55, d + 0.001, w * 1.4, half * 0.5, col);
        }
    }
    // A small box (a "mouth" radical) on one side.
    if h >> 12 & 3 == 0 {
        let bt = t + if h >> 14 & 1 == 1 { -0.5 } else { 0.5 } * half;
        let b = half * 0.6;
        for (dt, dy, bw, bh) in [(0.0, b * 0.5, b, w), (0.0, -b * 0.5, b, w), (-b * 0.5, 0.0, w, b), (b * 0.5, 0.0, w, b)] {
            face.decal(g, f, s, bt + dt, y - half * 0.35 + dy, d + 0.001, bw, bh, col);
        }
    }
}

/// [r41-districts] A Hong Kong street sign hung out from the wall at right
/// angles on a steel frame: a box `reach` out from `gap` off the wall and
/// `h` high, centered `t` along `face` at height `y`, lit on both faces, and
/// lettered in characters stacked down it (a tall sign) or along it. Its
/// look, from `salt`: a lightbox (a pale lit panel, dark red or black
/// characters), neon (lit strokes and a lit border on a dark board) or a
/// painted board with neon letters. `dead[i]` leaves character `i` dark (a
/// worn sign's tubes out). The box and letters are the base mesh (signs read
/// from across the city); the steel frame and tie rod are [`Lod::Mid`].
#[allow(clippy::too_many_arguments)]
pub fn street_sign(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, gap: f32, reach: f32, h: f32, sc: [f32; 3], k: f32, dead: &[bool], salt: u64) {
    let f = &c.frame;
    let len = reach - gap;
    if len < 0.5 || h < 0.4 {
        return;
    }
    let side = Face::from_edge(face.at(t, gap), face.at(t, reach));
    // A little thicker or thinner sign by sign, so two hung one over the
    // other never share a face's plane.
    let thick = 0.24 + 0.06 * ((salt >> 24) & 0xFF) as f32 / 255.0;
    side.bx(g, f, Matte, 0.0, y, 0.0, Vec3::new(len, h, thick), mul(DARK, 1.2));
    // [r41-districts] (fix) A stub of the bracket in the base mesh, from the
    // wall into the board's top edge, so past the mid band (where the steel
    // frame goes) the board does not float off the wall.
    let stub = Face::from_edge(face.at(t, 0.0), face.at(t, gap + 0.06));
    stub.bx(g, f, Matte, 0.0, y + h * 0.5 - 0.06, 0.0, Vec3::new(gap + 0.06, 0.08, 0.08), mul(c.palette.steel, 0.45));
    let look = salt % 3;
    let tall = h > len * 1.15;
    let (long, short) = if tall { (h, len) } else { (len, h) };
    let cell = (short * 0.72).min(long * 0.9);
    let n = ((long * 0.9) / (cell * 1.08)).floor().max(1.0) as i32;
    let pitch = long * 0.9 / n as f32;
    let (panel, ink, ink_s) = match look {
        0 => (mul(mix(sc, [1.0, 0.97, 0.9], 0.72), k), mix([0.42, 0.04, 0.04], DARK, (salt >> 8 & 1) as f32), Matte),
        1 => (mul(mix(sc, DARK, 0.85), 1.0), mul(sc, k), Glow),
        _ => (mul(mix(pick_tone(salt), DARK, 0.35), 1.0 - 0.3 * c.wear), mul(mix(sc, [1.0, 1.0, 1.0], 0.3), k), Glow),
    };
    for sf in [side, side.reversed()] {
        let d = thick * 0.5 + 0.004;
        sf.decal(g, f, if look == 0 { Glow } else { Matte }, 0.0, y, d, len - 0.08, h - 0.08, panel);
        if look == 1 {
            // A neon tube round the board's edge.
            let e = 0.05;
            for (dt, dy, w, hh) in [(0.0, h * 0.5 - 0.1, len - 0.2, e), (0.0, -h * 0.5 + 0.1, len - 0.2, e), (-len * 0.5 + 0.1, 0.0, e, h - 0.2), (len * 0.5 - 0.1, 0.0, e, h - 0.2)] {
                sf.decal(g, f, Glow, dt, y + dy, d + 0.003, w, hh, ink);
            }
        }
        for i in 0..n {
            if dead.get(i as usize).copied().unwrap_or(false) {
                continue;
            }
            let along = -long * 0.45 + (i as f32 + 0.5) * pitch;
            // Read from the wall outward and from the top down.
            let (ct, cy) = if tall { (0.0, y - along) } else { (along * if sf.a == side.a { 1.0 } else { -1.0 }, y) };
            glyph(g, c, ink_s, &sf, ct, cy, d + 0.004, cell, nd_sim::hash::mix(salt, i as u64), ink);
        }
    }
    // The steel: an arm over the box from the wall, a tie rod from higher up
    // the wall to its tip, and a hanger at each end.
    g.lod(Lod::Mid, |g| {
        let steel = mul(c.palette.steel, 0.5 - 0.15 * c.wear);
        let top = y + h * 0.5 + 0.12;
        let a = f.at2(face.at(t, 0.0), top);
        let b = f.at2(face.at(t, reach + 0.05), top);
        g.part(Matte).beam(a, b, 0.07, rgba(steel));
        g.part(Matte).beam(f.at2(face.at(t, 0.0), top + (reach * 0.45).clamp(0.6, 1.6)), b, 0.035, rgba(steel));
        for e in [gap + 0.15, reach - 0.15] {
            let p = face.at(t, e);
            g.part(Matte).beam(f.at2(p, top), f.at2(p, y + h * 0.5), 0.03, rgba(steel));
        }
    });
}

/// A board color for a painted sign: red, green, blue or yellow enamel.
fn pick_tone(salt: u64) -> [f32; 3] {
    [[0.55, 0.08, 0.07], [0.07, 0.32, 0.18], [0.08, 0.16, 0.42], [0.70, 0.55, 0.08]][(salt >> 16) as usize % 4]
}

/// [r41-districts] The forest of signs over a Hong Kong street: on a street
/// face's flats (from `y0`, over the ledge, up to the wall's `top`) one sign every five
/// or six meters or so, hung out at right angles on steel frames, at
/// different heights and reaches, a few tall ones running down two or three
/// floors. Drawn from the face's own stream; none where the street is too
/// close for a sign to hang over it. None in front of a scaffold (`skip`,
/// its run along the face, from [`bamboo_scaffold`]); the others stay put.
#[allow(clippy::too_many_arguments)]
pub fn sign_forest(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, top: f32, fh: f32, skip: Option<(f32, f32)>) {
    let room = c.reach_out(face);
    if face.len < 5.0 || room < 0.6 {
        return;
    }
    let mut r = face_stream(c, face, SIGN_SALT);
    let pal = c.palette;
    let n = ((face.len / 5.5).floor() as i32).clamp(1, 6);
    let slot = face.len * 0.86 / n as f32;
    for i in 0..n {
        let busy = 0.55 + 0.25 * c.style.clutter.min(1.0) + 0.15 * c.wear;
        if !coin(&mut r, busy) {
            continue;
        }
        let t = -face.len * 0.43 + (i as f32 + r.random_range(0.25..0.75)) * slot;
        let tall = coin(&mut r, 0.45);
        let (h, reach): (f32, f32) = if tall { (r.random_range(fh * 1.2..fh * 2.6), r.random_range(1.4..2.2)) } else { (r.random_range(0.9..1.6), r.random_range(2.0..3.6)) };
        let reach = reach.min(room + OVER_STREET);
        // Clear of the cages (0.7 m) and AC units on the wall behind it.
        let gap = 0.8;
        if reach - gap < 0.7 {
            continue;
        }
        let y = y0 + 1.2 + h * 0.5 + r.random_range(0.0..fh * 1.5);
        // Hung off the wall, never over its top.
        if y + h * 0.5 + 0.4 > top {
            continue;
        }
        let sc = pick(&mut r, &pal.sign_colors);
        let k = 1.0 - 0.5 * c.wear * r.random::<f32>();
        let dead: Vec<bool> = (0..8).map(|_| coin(&mut r, 0.05 + 0.3 * c.wear)).collect();
        let salt = r.random::<u64>();
        if skip.is_some_and(|(a, b)| t > a - 0.6 && t < b + 0.6) {
            continue;
        }
        street_sign(g, c, face, t, y, gap, reach, h, sc, k, &dead, salt);
    }
}

/// [r41-districts] A bamboo scaffold up part of a face, as a Hong Kong
/// block under repair stands in it: a grid of bamboo poles a meter off the
/// wall (posts every 1.2 m, ledgers every meter, a brace across each lift),
/// putlogs back to the wall, a catch fan sloping out at its foot and nylon
/// nets over some of its bays. From the face's own stream; on about one face
/// in twelve, more on a worn block. Poles near, nets and the fan mid.
/// Returns its run along the face (`t` from, to), if one was put up.
pub fn bamboo_scaffold(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32) -> Option<(f32, f32)> {
    // A meter of scaffold and its catch fan, hung over the pavement from
    // the first floor up as a real one is, reach at most `OVER_STREET` past
    // the lot edge (as the signs). Only on a street front (`street_front`).
    let room = c.reach_out(face);
    if face.len < 6.0 || floors < 3 || room + OVER_STREET < SCAFFOLD_D + 0.4 {
        return None;
    }
    let mut r = face_stream(c, face, SCAFFOLD_SALT);
    if !coin(&mut r, 0.06 + 0.12 * c.wear) {
        return None;
    }
    let f = &c.frame;
    let span = (face.len * r.random_range(0.35..0.7)).min(18.0);
    let t0 = r.random_range(-face.len * 0.5 + 0.4..face.len * 0.5 - 0.4 - span);
    let lifts = r.random_range(3..=floors.min(9));
    let out = (room + OVER_STREET - SCAFFOLD_D - 0.1).clamp(0.3, 1.6);
    // Its outer corners and its fan's no further past the lot edge than
    // that, at both ends (a face near a corner of the lot).
    let reach = SCAFFOLD_D + out + 0.1;
    if ![t0 - 0.25, t0 + span + 0.25].iter().all(|&t| c.inside_local(face.at(t, reach)) || distance_to_boundary(face.at(t, reach), &c.lot_poly) < OVER_STREET + 0.05) {
        return None;
    }
    let (yb, yt) = (y0, y0 + lifts as f32 * fh + 1.0);
    let d = SCAFFOLD_D;
    let pole = mul(BAMBOO, 1.0 - 0.3 * c.wear * r.random::<f32>());
    let posts = (span / 1.2).ceil() as i32;
    let ledgers = ((yt - yb) / 1.0).floor() as i32;
    g.lod(Lod::Near, |g| {
        for i in 0..=posts {
            let t = t0 + i as f32 * span / posts as f32;
            let p = face.at(t, d);
            g.part(Wood).beam(f.at2(p, yb), f.at2(p, yt), 0.07, rgba(mul(pole, 0.95 + 0.1 * (i % 2) as f32)));
        }
        for j in 0..=ledgers {
            let y = yb + j as f32 * (yt - yb) / ledgers as f32;
            g.part(Wood).beam(f.at2(face.at(t0 - 0.2, d + 0.06), y), f.at2(face.at(t0 + span + 0.2, d + 0.06), y), 0.06, rgba(pole));
            // Putlogs back to the wall every other lift.
            if j % 2 == 0 {
                for i in (0..=posts).step_by(2) {
                    let t = t0 + i as f32 * span / posts as f32;
                    g.part(Wood).beam(f.at2(face.at(t, 0.02), y), f.at2(face.at(t, d), y), 0.05, rgba(mul(pole, 0.9)));
                }
            }
        }
        // A brace across the face, lift by lift.
        let step = (yt - yb) / 3.0;
        for k in 0..3 {
            let (ya, yb2) = (yb + k as f32 * step, yb + (k + 1) as f32 * step);
            let (ta, tb) = if k % 2 == 0 { (t0, t0 + span) } else { (t0 + span, t0) };
            g.part(Wood).beam(f.at2(face.at(ta, d + 0.12), ya), f.at2(face.at(tb, d + 0.12), yb2), 0.05, rgba(pole));
        }
    });
    g.lod(Lod::Mid, |g| {
        let net = mul(NETS[r.random_range(0..NETS.len())], 1.0 - 0.3 * c.wear);
        let bays = (span / 2.4).ceil() as i32;
        let bw = span / bays as f32;
        for i in 0..bays {
            if !coin(&mut r, 0.55) {
                continue;
            }
            let from = r.random_range(0..lifts.max(1));
            let up = r.random_range(1..=(lifts - from).max(1));
            let (ya, yb2) = (yb + from as f32 * fh, (yb + (from + up) as f32 * fh).min(yt));
            face.decal(g, f, Tarp, t0 + (i as f32 + 0.5) * bw, (ya + yb2) * 0.5, d + 0.16, bw - 0.05, yb2 - ya, mul(net, 0.9 + 0.2 * r.random::<f32>()));
        }
        // The catch fan: sheet sloping out and up at the scaffold's foot.
        let a = f.at2(face.at(t0 + span * 0.5, d + 0.1), yb + 0.4);
        let b = f.at2(face.at(t0 + span * 0.5, d + out), yb + 0.4 + out * 0.55);
        g.part(Metal).slab(a, b, span, 0.04, rgba(mul(c.palette.steel, 0.55)));
    });
    Some((t0 - 0.25, t0 + span + 0.25))
}

/// [r41-districts] What really stands on a Hong Kong roof besides the
/// aerials: a squatter hut of sheet steel or painted block with a lean-to
/// roof, a door and a lit window; the block's water tank on a plinth with a
/// cat ladder; polystyrene boxes of greens and a few pots. From the roof's
/// own stream, so the railings and aerials stand where they did. The hut and
/// tank are [`Lod::Mid`] (they shape the skyline from a few blocks); the
/// pots, ladder and door furniture are [`Lod::Near`].
///
/// (fix) Called by the style after everything else it puts on this roof:
/// a hut or tank only goes where nothing drawn so far stands
/// ([`RoofTaken`]: stair huts, billboards and their legs, tanks, plant,
/// aerials), trying a few spots. The roof's stream takes in where the roof
/// is, so two equal cells of one building do not put their huts in the
/// same place.
pub fn roof_huts(g: &mut Geometry, c: &Ctx, roof: &[Vec2], y: f32) {
    let area = nd_sim::zoning::polygon_area(roof).abs();
    if area < 30.0 {
        return;
    }
    let f = &c.frame;
    let pal = c.palette;
    let mid = poly_center(roof);
    let cell = crate::hash::hash2_salted((mid.x * 10.0).round() as i64 as u64, (mid.y * 10.0).round() as i64 as u64, ROOF_SALT);
    let mut r = nd_sim::rng_for(c.seed ^ (area * 10.0) as u64 ^ cell, ROOF_SALT);
    let inner = offset_poly(roof, 1.3);
    let taken = RoofTaken::new(g, f, roof, y, 3.0);
    let spot = |r: &mut nd_sim::SimRng, taken: &RoofTaken, hw: f32, hd: f32, margin: f32| -> Option<Vec2> {
        (0..6).find_map(|_| random_in_poly(r, &inner, hw + margin).filter(|p| taken.free(*p, hw + 0.3, hd + 0.3)))
    };
    // The hut: more on a cheap, worn block.
    let hut_chance = match c.tier {
        nd_sim::Tier::Low => 0.75,
        nd_sim::Tier::Mid => 0.5,
        nd_sim::Tier::High => 0.2,
    } + 0.2 * c.wear;
    if coin(&mut r, hut_chance) {
        let (w, dpt) = (r.random_range(2.4..4.2), r.random_range(2.0..3.0));
        // Its boxes of greens stand 0.9 m out from its front.
        if let Some(p) = spot(&mut r, &taken, w * 0.5, dpt * 0.5 + 0.5, 0.0).map(|p| p + Vec2::new(0.0, 0.5)) {
            let fp = rect(p.x, p.y, w * 0.5, dpt * 0.5);
            if super::kit::poly_inside_poly(&fp, roof) {
                let sheet = coin(&mut r, 0.55);
                let (s, wall) = if sheet {
                    (if c.wear > 0.5 { Rust } else { Metal }, mul(pick(&mut r, &pal.metal_paint), 0.75 - 0.2 * c.wear))
                } else {
                    (Plaster, mul(pick(&mut r, &pal.plaster), 0.85 - 0.2 * c.wear))
                };
                let hh = 2.3;
                g.lod(Lod::Mid, |g| {
                    extrude(g, f, s, &fp, y, y + hh, wall);
                    // A lean-to roof of corrugated sheet, over the walls all round.
                    let a = f.at(p.x, y + hh + 0.22, p.y + dpt * 0.5 + 0.25);
                    let b = f.at(p.x, y + hh + 0.06, p.y - dpt * 0.5 - 0.3);
                    g.part(Metal).slab(a, b, w + 0.4, 0.05, rgba(mul(pal.steel, 0.62 - 0.2 * c.wear)));
                });
                // Door and window on its -v face (towards the street side).
                let front = Face::from_edge(Vec2::new(p.x - w * 0.5, p.y - dpt * 0.5), Vec2::new(p.x + w * 0.5, p.y - dpt * 0.5));
                let lit = coin(&mut r, c.lit_chance() * 0.8);
                let door = mul(pick(&mut r, &pal.metal_paint), 0.6);
                g.lod(Lod::Mid, |g| front.decal(g, f, Wood, -w * 0.25, y + 1.0, 0.012, 0.85, 2.0, door));
                // Its window: dark glass, a bulb's light behind it after dark
                // (night glow, not a flat's window light: the hut is no
                // story). Glow is never detail.
                front.glaze(g, c, w * 0.2, y + 1.45, 0.012, 0.8, 0.6, Pane::Dark);
                if lit {
                    let from = g.part(Glow).positions.len();
                    front.decal(g, f, Glow, w * 0.2, y + 1.45, 0.016, 0.7, 0.5, mul(c.palette.window_warm, 0.7));
                    mark_glow(g, from, NIGHT_MARK);
                }
                g.lod(Lod::Near, |g| {
                    // A wall unit's AC box on its side wall and a hose bib.
                    let sidef = Face::from_edge(Vec2::new(p.x + w * 0.5, p.y - dpt * 0.5), Vec2::new(p.x + w * 0.5, p.y + dpt * 0.5));
                    wall_box(g, c, Metal, &sidef, 0.0, y + 1.7, 0.0, Vec3::new(0.62, 0.42, 0.38), mul([0.78, 0.77, 0.72], 1.0 - 0.3 * c.wear));
                    // Polystyrene boxes of greens along the front.
                    for i in 0..r.random_range(2..6) {
                        let q = Vec2::new(p.x - w * 0.5 + 0.35 + i as f32 * 0.62, p.y - dpt * 0.5 - 0.45);
                        if !super::kit::poly_inside_poly(&rect(q.x, q.y, 0.3, 0.22), roof) {
                            continue;
                        }
                        f.bx(g, Plaster, q.x, y + 0.15, q.y, Vec3::new(0.58, 0.3, 0.4), [0.86, 0.86, 0.84]);
                        f.bx(g, Foliage, q.x, y + 0.34, q.y, Vec3::new(0.5, 0.1, 0.32), mul([0.22, 0.42, 0.16], 0.8 + 0.3 * r.random::<f32>()));
                    }
                });
            }
        }
    }
    // The block's water tank on its plinth (clear of the hut, too).
    if area > 60.0 && coin(&mut r, 0.7) {
        let (w, dpt, th) = (r.random_range(2.0..3.6), r.random_range(1.6..2.6), r.random_range(1.2..1.8));
        let taken = RoofTaken::new(g, f, roof, y, 3.0);
        if let Some(p) = spot(&mut r, &taken, w * 0.5 + 0.3, dpt * 0.5 + 0.3, 0.0) {
            let fp = rect(p.x, p.y, w * 0.5, dpt * 0.5);
            if super::kit::poly_inside_poly(&rect(p.x, p.y, w * 0.5 + 0.3, dpt * 0.5 + 0.3), roof) {
                let conc = mul(pick(&mut r, &pal.concrete), 0.85 - 0.2 * c.wear);
                let plinth = 0.6;
                g.lod(Lod::Mid, |g| {
                    for (du, dv) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        f.bx(g, Concrete, p.x + du * (w * 0.5 - 0.25), y + plinth * 0.5, p.y + dv * (dpt * 0.5 - 0.25), Vec3::new(0.4, plinth, 0.4), mul(conc, 0.9));
                    }
                    extrude(g, f, Concrete, &fp, y + plinth, y + plinth + th, conc);
                    // A dark band of damp at the tank's foot.
                    let tf = Face::from_edge(Vec2::new(p.x - w * 0.5, p.y - dpt * 0.5), Vec2::new(p.x + w * 0.5, p.y - dpt * 0.5));
                    tf.decal(g, f, Plaster, 0.0, y + plinth + 0.25, 0.01, w - 0.02, 0.5, damp(c));
                });
                g.lod(Lod::Near, |g| {
                    let tf = Face::from_edge(Vec2::new(p.x - w * 0.5, p.y - dpt * 0.5), Vec2::new(p.x + w * 0.5, p.y - dpt * 0.5));
                    ladder(g, c, &tf, w * 0.3, y, y + plinth + th + 0.9, mul(pal.steel, 0.5));
                    // The inlet and overflow pipes down to the roof.
                    let pipe = mul(pal.steel, 0.6);
                    for dt in [-w * 0.2, -w * 0.05] {
                        tf.bx(g, f, Metal, dt, y + (plinth + th * 0.6) * 0.5, 0.08, Vec3::new(0.08, plinth + th * 0.6, 0.08), pipe);
                    }
                    // A manhole lid on top.
                    f.bx(g, Metal, p.x, y + plinth + th + 0.03, p.y, Vec3::new(0.6, 0.06, 0.6), mul(pal.steel, 0.45));
                });
            }
        }
    }
}

/// [r41-districts] (fix) What already stands on a roof at `y`: the
/// triangles drawn so far (base and every detail layer) that rise into the
/// `h` meters over it and lie over the roof's outline, in lot coordinates.
/// [`RoofTaken::free`] says whether a rectangle on the roof is clear of
/// them, so a hut or a tank is not put into a stair hut, a billboard's legs
/// or a tank the style drew there.
pub struct RoofTaken {
    tris: Vec<[Vec2; 3]>,
}

impl RoofTaken {
    pub fn new(g: &Geometry, f: &super::Frame, roof: &[Vec2], y: f32, h: f32) -> Self {
        let (lo, hi) = bounds(roof);
        let mut tris = Vec::new();
        let layers = std::iter::once(g.parts.as_slice()).chain(g.detail.iter().map(|l| l.as_slice()));
        for m in layers.flat_map(|l| l.iter()) {
            for t in m.indices.chunks_exact(3) {
                let ps = [m.positions[t[0] as usize], m.positions[t[1] as usize], m.positions[t[2] as usize]];
                let (ymin, ymax) = ps.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
                // On the roof's own plane or under it (the roof, its walls
                // and the parapet's foot), or over the height asked about.
                if ymax < y + 0.08 || ymin > y + h {
                    continue;
                }
                let q = ps.map(|p| f.to_local(Vec2::new(p[0], p[2])));
                if q.iter().all(|p| p.x < lo.x) || q.iter().all(|p| p.x > hi.x) || q.iter().all(|p| p.y < lo.y) || q.iter().all(|p| p.y > hi.y) {
                    continue;
                }
                tris.push(q);
            }
        }
        Self { tris }
    }

    /// Whether the rectangle `hw` by `hd` (half sizes) round `p` is clear of
    /// everything found: a separating axis test of each triangle (or wall,
    /// seen from above as a line) against the rectangle.
    pub fn free(&self, p: Vec2, hw: f32, hd: f32) -> bool {
        let (lo, hi) = (p - Vec2::new(hw, hd), p + Vec2::new(hw, hd));
        let corners = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)];
        !self.tris.iter().any(|t| {
            if t.iter().all(|q| q.x <= lo.x) || t.iter().all(|q| q.x >= hi.x) || t.iter().all(|q| q.y <= lo.y) || t.iter().all(|q| q.y >= hi.y) {
                return false;
            }
            // The triangle's edge normals.
            (0..3).all(|i| {
                let e = t[(i + 1) % 3] - t[i];
                let n = Vec2::new(-e.y, e.x);
                if n.length_squared() < 1e-10 {
                    return true;
                }
                let (a0, a1) = t.iter().fold((f32::MAX, f32::MIN), |(a, b), q| (a.min(n.dot(*q)), b.max(n.dot(*q))));
                let (b0, b1) = corners.iter().fold((f32::MAX, f32::MIN), |(a, b), q| (a.min(n.dot(*q)), b.max(n.dot(*q))));
                a1 > b0 && b1 > a0
            })
        })
    }
}
