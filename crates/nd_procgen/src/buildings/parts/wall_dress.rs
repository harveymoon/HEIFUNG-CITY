//! [r41-industry] Walls that read as material and windows that read as
//! set into them, from a few blocks away (`Lod::Mid`, 700 m), not only up
//! close. The first detail pass put its depth in `Lod::Near`: from two
//! blocks a building still looked like flat color with flat squares.
//!
//! - [`dressed_window`]: a punched window in a deep reveal (Mid, 18 cm), a
//!   lintel over it and a projecting sill under it (Mid), the shadow of the
//!   head on the glass (Mid), glazing bars (Near). One window in eight is a
//!   mismatched white replacement without bars. [`dressed_window_grid`] lays rows of
//!   them; lit or dark and the light's color are hashed per window.
//! - [`wall_dress`]: what a wall is made of, at a size that reads: brick
//!   with rebuilt and repointed patches (base) and stone string courses at
//!   the floors (Mid); render with mottled repaint patches, a damp foot
//!   (base), a band at the first floor (Mid) and cracks (Near); precast
//!   concrete panels each its own shade (base) with dark joints (Mid) and
//!   rain marks under them; coursed stone with its bed joints (Mid); timber
//!   boarding with board lines (Mid) and grayed boards (base).
//! - [`corbel_cornice`]: a stepped brick or stone cornice under a parapet.
//!
//! Picks are hashes of the building seed and a salt (`h01`), never draws
//! from the style's stream, so a building keeps its layout. Decal depths
//! over the wall: the industry kit's streaks 2.1/2.9 mm, the damp foot
//! 3.4 mm, patches 5.3-7.7 mm, joints and course lines 8.8-9.6 mm, cracks
//! 11.4 mm; all under the window frames (3 cm).

use super::*;

/// What a wall is built of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WallMat {
    Brick,
    Render,
    Concrete,
    Stone,
    /// Vertical boards (sheds, barns, net stores).
    Timber,
    /// Horizontal weatherboard (houses, boathouses, shacks).
    Clapboard,
}

impl WallMat {
    /// The surface the wall's own patches are drawn in.
    pub fn surface(self) -> Surface {
        match self {
            WallMat::Brick => Brick,
            WallMat::Render => Plaster,
            WallMat::Concrete => Concrete,
            WallMat::Stone => Stone,
            WallMat::Timber | WallMat::Clapboard => Wood,
        }
    }
}

/// How a family of windows looks.
#[derive(Clone, Copy, Debug)]
pub struct WinLook {
    /// The surround around the opening, and how far it stands out (the
    /// reveal's depth back to the glass).
    pub border: f32,
    pub depth: f32,
    /// Frame and glazing-bar color.
    pub frame: [f32; 3],
    /// The sill's color (`None`: no projecting sill).
    pub sill: Option<[f32; 3]>,
    /// The lintel's color (`None`: no lintel, e.g. a window in render).
    pub lintel: Option<[f32; 3]>,
    /// Glazing bars: panes across and up (1, 1 for none).
    pub bars: (u8, u8),
    /// Never lit (a works office whose style counts no storeys).
    pub unlit: bool,
}

impl WinLook {
    /// A sash or casement window in brick: stone sill, brick lintel, a
    /// two-by-two sash.
    pub fn brick(frame: [f32; 3], brick: [f32; 3]) -> WinLook {
        WinLook { border: 0.1, depth: 0.18, frame, sill: Some(SILL_STONE), lintel: Some(mul(brick, 0.78)), bars: (2, 2), unlit: false }
    }
    /// A window in render: a painted surround, a sill, no lintel.
    pub fn render(frame: [f32; 3], wall: [f32; 3]) -> WinLook {
        WinLook { border: 0.12, depth: 0.16, frame, sill: Some(mix(wall, SILL_STONE, 0.6)), lintel: None, bars: (2, 1), unlit: false }
    }
    /// A steel works window: many small panes, a concrete sill.
    pub fn works(frame: [f32; 3]) -> WinLook {
        WinLook { border: 0.08, depth: 0.2, frame, sill: Some([0.55, 0.54, 0.52]), lintel: Some([0.5, 0.49, 0.47]), bars: (4, 3), unlit: false }
    }
    /// A plain window in concrete or cladding: a deep plain reveal, an
    /// aluminum sill, one transom.
    pub fn plain(frame: [f32; 3]) -> WinLook {
        WinLook { border: 0.06, depth: 0.2, frame, sill: Some(GALVANIZED), lintel: None, bars: (1, 2), unlit: false }
    }
    /// The same look, its windows never lit.
    pub fn unlit(self) -> WinLook {
        WinLook { unlit: true, ..self }
    }
}

/// White uPVC: the replacement window someone fitted.
pub const UPVC: [f32; 3] = [0.86, 0.86, 0.84];

/// A face's key for the per-window hashes: its middle to the decimeter.
pub fn fkey(face: &Face) -> u64 {
    let m = face.mid();
    ((m.x * 10.0).round() as i64 as u64).wrapping_mul(0x9E37_79B9) ^ ((m.y * 10.0).round() as i64 as u64)
}

/// A punched window `w` by `h` centered `t` along `face` at height `y`:
/// the frame and `pane` (base), the reveal, lintel, sill and head shadow
/// (Mid), the glazing bars (Near). `k` keys the window's own picks.
#[allow(clippy::too_many_arguments)]
pub fn dressed_window(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, look: &WinLook, pane: Pane, k: u64) {
    if w < 0.3 || h < 0.3 {
        return;
    }
    let f = &c.frame;
    let replaced = h01(c, 0x5EED_0F, k) < 0.125;
    let frame = if replaced { UPVC } else { look.frame };
    face.window_frame(g, c, t, y, w, h, 0.16, frame);
    face.glaze(g, c, t, y, PANE, w, h, pane);
    let (hw, hh, b) = (w * 0.5, h * 0.5, look.border);
    let room = c.reach_out(face) > -0.25;
    g.lod(Lod::Mid, |g| {
        if room {
            face.reveal(g, c, t, y, w, h, b, look.depth, mix(frame, look.lintel.unwrap_or(frame), 0.5));
            if let Some(col) = look.lintel {
                // Over the surround, standing out past it.
                face.bx(g, f, Concrete, t, y + hh + b + 0.09, 0.115, Vec3::new(w + 2.0 * b + 0.16, 0.18, 0.25), col);
            }
            if let Some(col) = look.sill {
                face.bx(g, f, Concrete, t, y - hh - b - 0.04, 0.125, Vec3::new(w + 2.0 * b + 0.12, 0.08, 0.27), col);
            }
        }
        // The head's shadow on the glass: what says "deep" from afar.
        face.decal(g, f, Matte, t, y + hh - h * 0.09, PANE + 0.0043, w, h * 0.18, [0.035, 0.037, 0.04]);
    });
    let (nu, nv) = if replaced { (1, 2) } else { look.bars };
    if nu > 1 || nv > 1 {
        g.lod(Lod::Near, |g| {
            for i in 1..nu {
                let bt = t - hw + w * i as f32 / nu as f32;
                face.decal(g, f, Matte, bt, y, PANE + 0.0081, 0.05, h, frame);
            }
            for j in 1..nv {
                let by = y - hh + h * j as f32 / nv as f32;
                face.decal(g, f, Matte, t, by, PANE + 0.0093, w, 0.05, frame);
            }
        });
    }
}

/// Rows of [`dressed_window`]s across a face: `floors` storeys from `y0`, one
/// a bay of about `spacing`, each `w` by `h` with its middle `sill_up +
/// h / 2` over the floor. Lit (by the building's lit chance) and the light's
/// color are hashed per window; `boarded` of them are boarded up.
#[allow(clippy::too_many_arguments)]
pub fn dressed_window_grid(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, spacing: f32, w: f32, h: f32, sill_up: f32, look: &WinLook, boarded: f32, salt: u64) {
    let usable = face.len - 1.2;
    let n = (usable / spacing).floor() as i32;
    if n < 1 || floors < 1 {
        return;
    }
    let step = usable / n as f32;
    let w = w.min(step * 0.72);
    let lit = c.lit_chance();
    let k0 = fkey(face) ^ salt;
    for fl in 0..floors {
        let y = y0 + fl as f32 * fh + sill_up + h * 0.5;
        for i in 0..n {
            let t = -usable * 0.5 + (i as f32 + 0.5) * step;
            let k = k0.wrapping_add((fl * 97 + i) as u64);
            let r = h01(c, salt, k);
            let pane = if r < boarded {
                Pane::Boarded
            } else if !look.unlit && h01(c, salt ^ 0x11, k) < lit {
                let colors = &c.style.window_colors;
                let wc = if colors.is_empty() { c.palette.window_warm } else { colors[((h01(c, salt ^ 0x22, k) * colors.len() as f32) as usize).min(colors.len() - 1)] };
                Pane::Lit(mul(wc, 0.55 + 0.4 * h01(c, salt ^ 0x33, k)))
            } else {
                Pane::Dark
            };
            dressed_window(g, c, face, t, y, w, h, look, pane, k);
        }
    }
}

/// A wall's material on `face` from `y0` to `y1` (floors `fh` apart), in
/// the wall's `color`. See the module notes for what each kind draws.
#[allow(clippy::too_many_arguments)]
pub fn wall_dress(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, y1: f32, fh: f32, wall: WallMat, color: [f32; 3], salt: u64) {
    let f = &c.frame;
    let h = y1 - y0;
    if face.len < 2.0 || h < 1.0 {
        return;
    }
    let s = wall.surface();
    let k0 = fkey(face) ^ salt;
    let hk = |i: u64| h01(c, salt, k0.wrapping_add(i));
    let len = face.len;
    let floors = ((h / fh.max(1.0)).round() as i32).max(1);
    // Bands and courses stop 3 cm short of the corners.
    let tall = band_skew(face);
    // Patches: rebuilt brick, repainted render, a replaced board run,
    // re-faced stone; more on a worn wall.
    let patches = match wall {
        WallMat::Concrete => 0,
        _ => (2.0 + hk(1) * 2.0 + c.wear * 3.0) as i32,
    };
    // Each patch its own depth, 0.7 mm apart (they may overlap).
    for i in 0..patches.min(5) {
        let j = 10 + 5 * i as u64;
        let pw = (1.2 + hk(j) * 0.18 * len).min(len - 0.4);
        let ph = (0.9 + hk(j + 1) * 0.45 * h).min(h - 0.2);
        let t = (hk(j + 2) - 0.5) * (len - pw);
        let y = y0 + 0.1 + ph * 0.5 + hk(j + 3) * (h - ph - 0.2).max(0.0);
        let shade = 0.84 + 0.3 * hk(j + 4);
        let col = match wall {
            WallMat::Brick => mul(mix(color, [0.55, 0.3, 0.22], 0.25), shade),
            // Weathered or re-stained boards: a shade off, a little grayer
            // (a dark tarred wall stays dark).
            WallMat::Timber | WallMat::Clapboard => mix(mul(color, shade), mul([0.45, 0.44, 0.42], (color[0] + color[1] + color[2]) / 1.4), 0.15),
            _ => mul(color, shade),
        };
        face.decal(g, f, s, t, y, 0.0053 + 0.0007 * i as f32, pw, ph, col);
    }
    match wall {
        WallMat::Brick => {
            // Stone string courses at the floors (not at the foot or top).
            g.lod(Lod::Mid, |g| {
                for fl in 1..floors {
                    let y = y0 + fl as f32 * fh;
                    face.bx(g, f, Stone, 0.0, y, 0.032, Vec3::new(len - 0.06, 0.15 + tall, 0.084), mix(color, SILL_STONE, 0.7));
                }
            });
        }
        WallMat::Render => {
            // Damp and splash at the foot.
            face.decal(g, f, s, 0.0, y0 + 0.4, 0.0040, len - 0.04, 0.8, mul(color, 0.72));
            g.lod(Lod::Mid, |g| {
                if floors > 1 {
                    face.bx(g, f, Plaster, 0.0, y0 + fh, 0.027, Vec3::new(len - 0.06, 0.22 + tall, 0.074), mul(color, 0.9));
                }
            });
            g.lod(Lod::Near, |g| {
                // Cracks: stepped runs down from a high point.
                for i in 0..(2 + (c.wear * 4.0) as u64) {
                    let mut t = (hk(60 + i) - 0.5) * (len - 1.0);
                    let mut y = y0 + h * (0.35 + 0.55 * hk(70 + i));
                    for st in 0..4u64 {
                        let seg = (0.35 + 0.4 * hk(80 + i * 4 + st)).min(y - y0 - 0.1);
                        face.decal(g, f, Plaster, t, y - seg * 0.5, 0.0114, 0.025, seg, mul(color, 0.45));
                        y -= seg;
                        t += (hk(90 + i * 4 + st) - 0.5) * 0.3;
                        if y < y0 + 0.3 {
                            break;
                        }
                    }
                }
            });
        }
        WallMat::Concrete => {
            // Precast panels, each cast a shade apart, dark joints between.
            let pw = 2.4 + 1.2 * hk(2);
            let nu = ((len / pw).round() as i32).max(1).min(40);
            let pw = len / nu as f32;
            let nv = floors.min(30);
            let ph = h / nv as f32;
            for i in 0..nu {
                for j in 0..nv {
                    let r = hk(200 + (i * 31 + j) as u64);
                    if (r - 0.5).abs() < 0.17 {
                        continue;
                    }
                    let t = -len * 0.5 + (i as f32 + 0.5) * pw;
                    let y = y0 + (j as f32 + 0.5) * ph;
                    face.decal(g, f, s, t, y, 0.0055, pw - 0.06, ph - 0.1, mul(color, 0.86 + 0.28 * r));
                }
            }
            g.lod(Lod::Mid, |g| {
                for i in 1..nu {
                    let t = -len * 0.5 + i as f32 * pw;
                    face.decal(g, f, s, t, y0 + h * 0.5, 0.0092, 0.05, h, mul(color, 0.5));
                }
                for j in 1..nv {
                    face.decal(g, f, s, 0.0, y0 + j as f32 * ph, 0.0100, len, 0.05, mul(color, 0.5));
                }
            });
            streaks(g, c, face, y1 - 0.2, (nu / 2).max(1), s, color, false, salt ^ 0x5A);
        }
        WallMat::Stone => {
            g.lod(Lod::Mid, |g| {
                let course = 0.55 + 0.15 * hk(3);
                let n = ((h / course) as i32).min(40);
                for j in 1..n {
                    face.decal(g, f, s, 0.0, y0 + j as f32 * course, 0.0092, len, 0.035, mul(color, 0.62));
                }
            });
        }
        WallMat::Clapboard => {
            // The lap's shadow under each board, 22 cm apart.
            g.lod(Lod::Mid, |g| {
                let n = ((h / 0.22) as i32).min(60);
                for j in 1..n {
                    face.decal(g, f, s, 0.0, y0 + j as f32 * h / n as f32, 0.0092, len - 0.04, 0.025, mul(color, 0.62));
                }
            });
        }
        WallMat::Timber => {
            g.lod(Lod::Mid, |g| {
                let n = ((len / 0.3) as i32).min(120);
                for i in 1..n {
                    let t = -len * 0.5 + len * i as f32 / n as f32;
                    face.decal(g, f, s, t, y0 + h * 0.5, 0.0092, 0.03, h, mul(color, 0.6));
                }
            });
        }
    }
}

/// Bands on faces looking one way are drawn 6 mm taller than on those
/// looking the other, so two bands that meet (at a corner, or back to back
/// on a party wall) never share the plane of their top or bottom.
fn band_skew(face: &Face) -> f32 {
    if face.out.x + 0.37 * face.out.y > 0.0 { 0.006 } else { 0.0 }
}

/// A stepped cornice under a roof edge at `y` round `poly`: two courses
/// corbelled out (Mid), in `s` and `color`.
pub fn corbel_cornice(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, s: Surface, color: [f32; 3]) {
    g.lod(Lod::Mid, |g| {
        for face in c.faces(poly) {
            if face.len < 1.5 || c.reach_out(&face) < -0.25 {
                continue;
            }
            let k = band_skew(&face);
            face.bx(g, &c.frame, s, 0.0, y - 0.45, 0.045, Vec3::new(face.len + 0.08, 0.2 + k, 0.12), mul(color, 0.92));
            face.bx(g, &c.frame, s, 0.0, y - 0.2, 0.09, Vec3::new(face.len + 0.18, 0.3 + k, 0.22), color);
        }
    });
}

/// [`dressed_window`] drawing from the style's stream exactly as
/// `kit::pane` does (lit by its chance, a warm or a style color), so a
/// style can swap its flat panes for deep ones and keep the rest of its
/// layout.
#[allow(clippy::too_many_arguments)]
pub fn deep_pane(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y: f32, w: f32, h: f32, warm: bool, look: &WinLook) {
    let pane = if coin(rng, c.lit_chance()) {
        let col = if warm { mul(c.palette.window_warm, rng.random_range(0.6..1.0)) } else { mul(pick(rng, &c.style.window_colors), rng.random_range(0.55..0.95)) };
        Pane::Lit(col)
    } else {
        Pane::Dark
    };
    let k = fkey(face).wrapping_add(((t * 10.0).round() as i64 as u64).wrapping_mul(31)).wrapping_add((y * 10.0).round() as i64 as u64);
    dressed_window(g, c, face, t, y, w, h, look, pane, k);
}

/// `kit::pane_row` with [`deep_pane`]s (the same draws from the stream).
#[allow(clippy::too_many_arguments)]
pub fn deep_pane_row(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y0: f32, floors: i32, fh: f32, spacing: f32, w: f32, h: f32, warm: bool, look: &WinLook) {
    let n = ((face.len - 1.0) / spacing).floor() as i32;
    if n < 1 {
        return;
    }
    let step = (face.len - 1.0) / n as f32;
    for k in 0..floors {
        for i in 0..n {
            let t = -(face.len - 1.0) * 0.5 + (i as f32 + 0.5) * step;
            deep_pane(g, c, rng, face, t, y0 + k as f32 * fh + fh * 0.55, w.min(step * 0.8), h, warm, look);
        }
    }
}

/// [`wall_dress`] on every face of `poly` at least 2 m long, and rain
/// streaks from its top (`streaks`, base) on a worn building.
#[allow(clippy::too_many_arguments)]
pub fn dress_block(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y0: f32, y1: f32, fh: f32, wall: WallMat, color: [f32; 3], salt: u64) {
    for (i, face) in c.faces(poly).iter().enumerate() {
        if face.len < 2.0 {
            continue;
        }
        wall_dress(g, c, face, y0, y1, fh, wall, color, salt.wrapping_add(i as u64 * 7));
        if wall != WallMat::Concrete && c.wear > 0.3 {
            streaks(g, c, face, y1 - 0.1, (face.len / 6.0) as i32 + 1, wall.surface(), color, false, salt ^ (i as u64 + 0x77));
        }
    }
}

/// [r41-industry] The mid-distance frame for a ribbon of glazing drawn by
/// `band_windows` (same span and heights): see [`ribbon_frame`].
pub fn band_frame(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, color: [f32; 3]) {
    for k in 0..floors {
        ribbon_frame(g, c, face, y0 + k as f32 * fh + fh * 0.55, face.len * 0.92, fh * 0.46, color);
    }
}

/// [r41-industry] A ribbon window `len` x `h` centered at `y` set into the
/// wall at mid distance: a deep head and a sill standing proud of the
/// wall, a mullion every 3 m (where `band_windows` splits its lit
/// segments) and a jamb at each end (Mid).
pub fn ribbon_frame(g: &mut Geometry, c: &Ctx, face: &Face, y: f32, len: f32, h: f32, color: [f32; 3]) {
    if c.reach_out(face) < 0.3 {
        return;
    }
    let f = &c.frame;
    let n = ((len / 3.0).floor() as i32).max(1);
    g.lod(Lod::Mid, |g| {
        face.bx(g, f, Matte, 0.0, y + h * 0.5 + 0.11, 0.11, Vec3::new(len + 0.3, 0.22, 0.22), mul(color, 0.9));
        face.bx(g, f, Matte, 0.0, y - h * 0.5 - 0.06, 0.13, Vec3::new(len + 0.2, 0.18, 0.26), color);
        for i in 0..=n {
            let t = -len * 0.5 + len * i as f32 / n as f32;
            let w = if i == 0 || i == n { 0.16 } else { 0.08 };
            face.bx(g, f, Metal, t, y, 0.06, Vec3::new(w, h, 0.12), mul(color, 0.55));
        }
    });
}
