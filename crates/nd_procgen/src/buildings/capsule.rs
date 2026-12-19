//! [capsule] The Capsule district's architecture: retro-futurist white
//! domes. Dome houses with a band of round windows, saucers on legs, domes
//! on a single thick stilt like a lolly, clusters joined by glass tubes,
//! pill towers, stacks of saucers round a core, dome halls under curved
//! glass, round office drums with a radar ball, and stilt towers with a
//! big pod on top. Warm white shells, thin pastel stripes (lit softly after
//! dark), round doors and portholes, lawns, round planters and ball trees.
//!
//! Every name and mark here is the city's own: the emblems are plain rings
//! and dots, no lettering.
//!
//! Each style follows the building's floors (`Ctx::height`): a pill tower
//! of thirty floors is thirty rows of portholes; the low styles add drum
//! storeys under their dome. Footprints are circles packed into the
//! buildable outline (`kit::pack_circles`), so a triangle or an L gets its
//! domes where it is widest.

use crate::trees::Species;
use super::kit::*;
use super::parts::*;
use super::Ctx;
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::LandUse;
use rand::Rng;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Warm off-white shells.
const WHITES: [[f32; 3]; 4] = [[0.93, 0.91, 0.86], [0.95, 0.94, 0.90], [0.91, 0.90, 0.87], [0.94, 0.90, 0.83]];
/// The thin stripes: soft yellow, orange, teal, red, sky blue, mint.
const ACCENTS: [[f32; 3]; 6] = [[0.96, 0.76, 0.24], [0.95, 0.50, 0.20], [0.22, 0.66, 0.68], [0.85, 0.26, 0.24], [0.32, 0.55, 0.86], [0.45, 0.80, 0.62]];
/// The coloured crowns of the domes: red, pink, orange, blue, green,
/// yellow, teal.
const CAPS: [[f32; 3]; 7] = [[0.72, 0.08, 0.09], [0.82, 0.22, 0.42], [0.92, 0.36, 0.06], [0.14, 0.28, 0.70], [0.16, 0.52, 0.24], [0.93, 0.68, 0.08], [0.06, 0.48, 0.54]];
/// Pastel shells for the odd dome that is not white.
const PASTELS: [[f32; 3]; 5] = [[0.95, 0.82, 0.42], [0.64, 0.74, 0.90], [0.92, 0.70, 0.76], [0.96, 0.77, 0.58], [0.72, 0.87, 0.77]];
/// Pale tinted glass for tubes, canopies and lobbies.
const GLASS: [f32; 3] = [0.42, 0.60, 0.68];
/// Porthole rims and fittings.
const RIM: [f32; 3] = [0.66, 0.68, 0.72];

/// One building's colours.
#[derive(Clone, Copy)]
struct Paint {
    wall: [f32; 3],
    /// The coloured crown cap of a dome.
    cap: [f32; 3],
    /// Window shape: 1 a round porthole, more a slot that many times as
    /// wide as high (round ended).
    slot: f32,
    accent: [f32; 3],
    accent2: [f32; 3],
    lawn: [f32; 3],
    leaf: [f32; 3],
    bark: [f32; 3],
}

fn paint(c: &Ctx, rng: &mut impl Rng) -> Paint {
    paint_slots(c, rng, 0.45)
}

/// [`paint`] with the chance of slot windows (bands of round-ended slots,
/// as towers have) instead of portholes.
fn paint_slots(c: &Ctx, rng: &mut impl Rng, slots: f32) -> Paint {
    // Mostly white; one in four a pastel shell.
    let wall = if coin(rng, 0.25) { PASTELS[rng.random_range(0..PASTELS.len())] } else { WHITES[rng.random_range(0..WHITES.len())] };
    let cap = CAPS[rng.random_range(0..CAPS.len())];
    let slot = if coin(rng, slots) { 2.6 } else { 1.0 };
    let i = rng.random_range(0..ACCENTS.len());
    let j = (i + rng.random_range(1..ACCENTS.len())) % ACCENTS.len();
    let foliage = c.palette.foliage;
    Paint {
        wall,
        cap,
        slot,
        accent: ACCENTS[i],
        accent2: ACCENTS[j],
        lawn: mix(foliage, [0.34, 0.56, 0.26], 0.55),
        leaf: mix(foliage, [0.30, 0.58, 0.26], 0.5),
        bark: mix(c.palette.bark, [0.42, 0.32, 0.24], 0.5),
    }
}

/// A window's half-width and half-height for half-height `pr`.
fn win<P: std::borrow::Borrow<Paint>>(pt: P, pr: f32) -> Vec2 {
    let pt = pt.borrow();
    Vec2::new(pr * pt.slot, if pt.slot > 1.0 { pr * 0.8 } else { pr })
}

/// A shell turned from `prof` (bottom to crown): the last `crown` points
/// (from the ring where the cap starts) in the cap's colour, the rest in
/// the wall's.
fn shell(g: &mut Geometry, c: &Ctx, p: Vec2, prof: &[(f32, f32)], crown: usize, sides: usize, pt: &Paint) {
    let f = &c.frame;
    let k = prof.len().saturating_sub(crown.max(2));
    turn(g, f, Matte, p, &prof[..=k], sides, pt.wall);
    // Smooth painted shells (Matte): clean and high tech, as drawn in the anime.
    turn(g, f, Matte, p, &prof[k..], sides, pt.cap);
}

/// The direction from `p` a door faces: the street (lot-local -v) if the
/// pod fits there, else the nearer side, else the back.
fn door_dirs() -> [Vec2; 4] {
    [Vec2::NEG_Y, Vec2::X, Vec2::NEG_X, Vec2::Y]
}

/// An entrance pod out of a drum towards the street (or wherever it fits),
/// and the angle (with its half-width) the portholes leave for it.
#[allow(clippy::too_many_arguments)]
fn door(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, r: f32, pod_r: f32, pt: &Paint) -> Option<((f32, f32), Vec2)> {
    for d in door_dirs() {
        if let Some(end) = entry_pod(g, c, rng, p, r, d, pod_r, pt.wall, pt.accent) {
            door_life(g, c, p, r, pod_r, end, pt);
            return Some(((d.y.atan2(d.x), (pod_r + 0.7) / r.max(1.0)), end));
        }
    }
    None
}

/// [r41-homes] What a ground drum gathers: rain-splashed dirt round its
/// foot (a band just outside the shell, `Lod::Mid`), and round the back
/// the services: a meter cabinet with its conduit up the drum and an AC
/// condenser on a pad (`Lod::Near` and `Lod::Mid`), turned to face out.
fn drum_grit(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, pt: &Paint) {
    let f = &c.frame;
    let w = f.to_world(p.x, p.y);
    let rb = r * 1.02 + 0.02;
    g.lod(Lod::Mid, |g| {
        g.part(Plaster).cylinder(w, rb, rb, 0.0, 0.28 + 0.25 * c.wear, sides_for(r), rgba(mix(pt.wall, [0.32, 0.29, 0.25], 0.35 + 0.3 * c.wear)));
    });
    // Round the back, away from the street (-v), by a hash.
    let a = 0.6 + 1.9 * spot01(c, 0xD0E5, p, 0);
    let dir = Vec2::new(a.cos(), a.sin());
    let yaw = dir.y.atan2(dir.x) + FRAC_PI_2;
    let at = |d: f32| p + dir * (r + d);
    let pad = at(0.8);
    if !c.inside_local(pad + dir * 0.6) {
        return;
    }
    g.lod(Lod::Near, |g| {
        let m = p + dir * (r * 0.99 + 0.1);
        f.bx_yaw(g, Metal, m.x, 1.3, m.y, Vec3::new(0.4, 0.55, 0.2), [0.82, 0.82, 0.8], yaw);
        f.bx_yaw(g, Metal, m.x, 2.0, m.y, Vec3::new(0.05, 0.9, 0.05), [0.78, 0.78, 0.76], yaw);
    });
    g.lod(Lod::Mid, |g| {
        f.bx_yaw(g, Concrete, pad.x, 0.04, pad.y, Vec3::new(1.05, 0.08, 0.6), [0.62, 0.62, 0.6], yaw);
        f.bx_yaw(g, Metal, pad.x, 0.44, pad.y, Vec3::new(0.86, 0.72, 0.34), [0.85, 0.85, 0.83], yaw);
    });
}

/// [r41-homes] (third pass) The joint between two storeys' shell panels on
/// a drum (lot-local `p`, radius `r`) at `y`, below `limit`: a thin rib a
/// shade darker than the shell (`Lod::Mid`), so a white drum reads as
/// built of panels from a few blocks, not as one smooth color.
fn shell_seam(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, y: f32, limit: f32, pt: &Paint) {
    if y + 0.05 > limit {
        return;
    }
    let col = mul(mix(pt.wall, [0.45, 0.44, 0.42], 0.35 + 0.25 * c.wear), 0.86);
    g.lod(Lod::Mid, |g| drum_stripe(g, &c.frame, Matte, p, r, y - 0.025, 0.05, col));
}

/// [r41-homes] (third pass) The vertical joints of a drum's shell panels
/// (lot-local `p`, radius `r`, from `y_lo` to `y_hi`): a rib midway between
/// each two of a porthole row's windows (`angles`), none over a door or
/// tube (`skip`), in [`shell_seam`]'s color (`Lod::Mid`, 2 triangles each):
/// a moulded shell is bolted up from panels, and the joints are what make
/// it read as built from a few blocks.
#[allow(clippy::too_many_arguments)]
fn shell_ribs(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, y_lo: f32, y_hi: f32, angles: &[f32], skip: &[(f32, f32)], pt: &Paint) {
    if y_hi - y_lo < 1.0 || angles.len() < 2 || r < 1.5 {
        return;
    }
    let f = &c.frame;
    let col = rgba(mul(mix(pt.wall, [0.45, 0.44, 0.42], 0.35 + 0.25 * c.wear), 0.86));
    let mut a: Vec<f32> = angles.iter().map(|x| x.rem_euclid(TAU)).collect();
    a.sort_by(|x, y| x.total_cmp(y));
    // The joints fall halfway round from one window to the next.
    let gap = TAU / a.len() as f32;
    g.lod(Lod::Mid, |g| {
        let m = g.part(Matte);
        for (i, &x) in a.iter().enumerate() {
            let next = if i + 1 < a.len() { a[i + 1] } else { a[0] + TAU };
            if next - x > gap * 1.6 {
                continue;
            }
            let mid = (x + next) * 0.5;
            if near_angle(mid, &[], 0.0, skip) {
                continue;
            }
            let d = Vec2::from_angle(mid);
            let along = Vec2::new(-d.y, d.x) * 0.03;
            let q = p + d * (r + 0.052);
            m.quad_facing([f.at2(q - along, y_lo), f.at2(q + along, y_lo), f.at2(q + along, y_hi), f.at2(q - along, y_hi)], f.dir3(d), col);
        }
    });
}

/// [r41-homes] (fourth pass) The shell panels of a ball or dome (lot-local
/// `p`, `r` round, `ry` half-height, centre height `cy`, turned through the
/// latitudes `knots`, low to high, with `sides_for(r)` sides), `Lod::Mid`:
/// a seam ring between each two porthole rows (`rows`: each row's latitude
/// and its windows' angles, low to high) and, in the band each row holds
/// (from `lo` up), the joints up the meridians halfway between its
/// windows, so the panels lie staggered like courses and never cross a
/// window. With `crown` more, meridians run on over the last row to
/// latitude `top` (a dome's colored cap starts there). Everything lies 2.2
/// cm off the shell's own facets. A seam is 2 triangles a side, a joint 4.
#[allow(clippy::too_many_arguments)]
fn ball_panels(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, ry: f32, cy: f32, knots: &[f32], rows: &[(f32, Vec<f32>)], lo: f32, top: f32, crown: usize, pt: &Paint) {
    if r < 2.0 || knots.len() < 2 {
        return;
    }
    let f = &c.frame;
    let col = mul(mix(pt.wall, [0.45, 0.44, 0.42], 0.35 + 0.25 * c.wear), 0.86);
    let off = 0.022;
    let sides = sides_for(r);
    let step = TAU / sides as f32;
    // A point on the faceted profile at latitude `phi` (on the chord
    // between the knots round it), pushed `off` out along the chord's
    // normal: (radius, height) at a facet's corner.
    let on = |phi: f32| -> (f32, f32) {
        let phi = phi.clamp(knots[0], knots[knots.len() - 1]);
        let k = knots.windows(2).position(|w| phi <= w[1]).unwrap_or(knots.len() - 2);
        let (a, b) = (ellipse_at(r, ry, cy, knots[k], 0.0), ellipse_at(r, ry, cy, knots[k + 1], 0.0));
        let t = ((phi - knots[k]) / (knots[k + 1] - knots[k]).max(1e-4)).clamp(0.0, 1.0);
        let n = Vec2::new(b.1 - a.1, -(b.0 - a.0)).normalize_or(Vec2::X);
        (a.0 + (b.0 - a.0) * t + n.x * off, a.1 + (b.1 - a.1) * t + n.y * off)
    };
    // The facet's own radius scale at angle `a` (its corners lie on the
    // circle, its middles inside it).
    let fac = |a: f32| {
        let ac = ((a / step).floor() + 0.5) * step;
        (step * 0.5).cos() / (a - ac).cos()
    };
    let mut edges = vec![lo];
    for w in rows.windows(2) {
        edges.push((w[0].0 + w[1].0) * 0.5);
    }
    let last = match rows.last() {
        Some((phi, _)) if crown > 0 => (phi + 0.22).min(top),
        None if crown > 0 => lo,
        _ => top,
    };
    edges.push(last);
    let joint = |m: &mut crate::mesh::MeshData, a: f32, phi0: f32, phi1: f32| {
        let d = Vec2::from_angle(a);
        let side = d.perp() * 0.03;
        let k = fac(a);
        // The run, broken at every knot between (so it lies on the facets).
        let mut ph: Vec<f32> = vec![phi0];
        ph.extend(knots.iter().copied().filter(|x| *x > phi0 && *x < phi1));
        ph.push(phi1);
        for w in ph.windows(2) {
            let ((r0, y0), (r1, y1)) = (on(w[0]), on(w[1]));
            let (a0, a1) = (p + d * r0 * k, p + d * r1 * k);
            let n = (f.dir3(d) * (y1 - y0) - Vec3::Y * (r1 - r0)).normalize_or_zero();
            m.quad_facing([f.at2(a0 - side, y0), f.at2(a0 + side, y0), f.at2(a1 + side, y1), f.at2(a1 - side, y1)], n, rgba(col));
        }
    };
    g.lod(Lod::Mid, |g| {
        for (k, (_, angles)) in rows.iter().enumerate() {
            let (phi0, phi1) = (edges[k], edges[k + 1]);
            if angles.len() >= 2 && phi1 - phi0 > 0.03 {
                let mut a: Vec<f32> = angles.iter().map(|x| x.rem_euclid(TAU)).collect();
                a.sort_by(|x, y| x.total_cmp(y));
                for (i, &x) in a.iter().enumerate() {
                    let next = if i + 1 < a.len() { a[i + 1] } else { a[0] + TAU };
                    joint(g.part(Matte), (x + next) * 0.5, phi0 + 0.01, phi1 - 0.01);
                }
            }
        }
        let crowned = crown > 0 && top - last > 0.05;
        if crowned {
            let a0 = spot01(c, 0xBA11, p, 0) * TAU;
            for i in 0..crown {
                joint(g.part(Matte), a0 + i as f32 / crown as f32 * TAU, last + 0.01, top - 0.01);
            }
        }
        // The seams between the bands (and over the last, under a crown's
        // joints): a thin ring on the facets.
        let inner = if crowned { &edges[1..] } else { &edges[1..edges.len() - 1] };
        for &e in inner {
            let prof = [on(e - 0.006), on(e + 0.006)];
            turn(g, f, Matte, p, &prof, sides, col);
        }
    });
}

/// The latitudes [`ball_profile`] turns a ball through with `segs`
/// segments, and [`dome_profile`] a dome (the ball's upper quarter).
fn ball_knots(segs: usize) -> Vec<f32> {
    (0..=segs).map(|k| -FRAC_PI_2 + k as f32 / segs as f32 * PI).collect()
}
fn dome_knots(segs: usize) -> Vec<f32> {
    (0..=segs).map(|k| k as f32 / segs as f32 * FRAC_PI_2).collect()
}

/// [r41-homes] (fourth pass) Radial joints across a turned ring of shell
/// (lot-local `p`) from radius `r0` at `y0` out to `r1` at `y1`: a saucer's
/// sloping top (`up`) or underside, laid as `n` wedge panels (`Lod::Mid`,
/// 2 triangles each), a shade off the shell, 2.5 cm proud along its normal.
#[allow(clippy::too_many_arguments)]
fn cone_joints(g: &mut Geometry, c: &Ctx, p: Vec2, r0: f32, y0: f32, r1: f32, y1: f32, n: usize, up: bool, pt: &Paint) {
    let f = &c.frame;
    let col = rgba(mul(mix(pt.wall, [0.45, 0.44, 0.42], 0.35 + 0.25 * c.wear), 0.86));
    // The ring's normal in the (radius, height) plane, facing out of the
    // shell: up on a top (`up`), down on an underside.
    let (dr, dy) = (r1 - r0, y1 - y0);
    let mut nrm = Vec2::new(-dy, dr).normalize_or(Vec2::Y);
    if (nrm.y < 0.0) == up {
        nrm = -nrm;
    }
    let off = nrm * 0.025;
    let a0 = spot01(c, 0xC0E1, p, 0) * TAU;
    g.lod(Lod::Mid, |g| {
        let m = g.part(Matte);
        for i in 0..n {
            let d = Vec2::from_angle(a0 + i as f32 / n as f32 * TAU);
            let side = d.perp() * 0.03;
            let (a, b) = (p + d * (r0 + off.x), p + d * (r1 + off.x));
            let n3 = f.dir3(d) * nrm.x + Vec3::Y * nrm.y;
            m.quad_facing([f.at2(a - side, y0 + off.y), f.at2(a + side, y0 + off.y), f.at2(b + side, y1 + off.y), f.at2(b - side, y1 + off.y)], n3, col);
        }
    });
}

// ── [r41-homes] the capsule homes' lived-in layer ───────────────────────────
//
// What a real white shell gathers once people live in it: a gutter at the
// springing and downpipes to drains, rain streaks off the springing and
// under the portholes, the door's lamp, number, mat and bins, a mailbox at
// the path's end, AC units under a tower's windows, rings and a cab on a
// glass lift. Every choice is a hash of the seed and the spot (`spot01`),
// never a draw from the style's stream, so the rest of the building is
// drawn as before.

/// A point on the faceted drum round lot-local `p` (radius `r`, turned with
/// `sides_for(r)` sides from lot +u) at angle `a`: the point on the flat
/// there, the flat's outward normal and level tangent, and how far the
/// flat runs on either side of the point (room for something flat on it).
#[derive(Clone, Copy)]
struct OnDrum {
    at: Vec2,
    out: Vec2,
    along: Vec2,
    room: f32,
}

fn on_drum(p: Vec2, r: f32, a: f32) -> OnDrum {
    let step = TAU / sides_for(r) as f32;
    let ac = ((a / step).floor() + 0.5) * step;
    let out = Vec2::from_angle(ac);
    let inr = r * (step * 0.5).cos();
    let off = inr * (a - ac).tan();
    OnDrum { at: p + out * inr + out.perp() * off, out, along: out.perp(), room: r * (step * 0.5).sin() - off.abs() }
}

/// Whether `a` is within `gap` radians of any of `angles` or of a `skip`.
fn near_angle(a: f32, angles: &[f32], gap: f32, skip: &[(f32, f32)]) -> bool {
    let d = |x: f32| {
        let d = (a - x).rem_euclid(TAU);
        d.min(TAU - d)
    };
    angles.iter().any(|x| d(*x) < gap) || skip.iter().any(|&(s, w)| d(s) < w)
}

/// Rain streaks down a drum from `y_top` (under the springing's stripe),
/// longer on a worn shell, never below `y_low`, in band `lod` (`Near` on a
/// house, `Mid` on a tower, where they read from blocks away); not over a
/// door or a tube (`skip`).
#[allow(clippy::too_many_arguments)]
fn drum_streaks(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, y_top: f32, y_low: f32, wall: [f32; 3], skip: &[(f32, f32)], lod: Lod) {
    let span = y_top - y_low;
    if span < 1.0 {
        return;
    }
    let f = &c.frame;
    let n = ((TAU * r / 3.2) * (0.3 + 0.6 * c.wear)).round().clamp(2.0, 16.0) as u64;
    let (dark, fade) = streak_colors(c, wall, 1.0);
    g.lod(lod, |g| {
        for i in 0..n {
            let a = spot01(c, 0xC5A1, p, i) * TAU;
            if near_angle(a, &[], 0.0, skip) {
                continue;
            }
            let od = on_drum(p, r, a);
            let w = (0.18 + 0.45 * spot01(c, 0xC5A2, p, i)).min(od.room * 2.0 - 0.06);
            if w < 0.12 {
                continue;
            }
            let h = ((0.8 + span * 0.5 * spot01(c, 0xC5A3, p, i)) * (0.5 + 0.5 * c.wear)).min(span);
            gradient3(g, Matte, f.at2(od.at + od.out * STREAK_D, y_top), f.dir3(od.along), f.dir3(od.out), w, h, dark, fade);
        }
    });
}

/// Streaks under the windows of a porthole row at `y` (laid out as
/// [`porthole_row`] lays them, half-size `win`): on some of a clean
/// shell's and most of a worn one's (`Lod::Near`).
#[allow(clippy::too_many_arguments)]
fn porthole_streaks(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, y: f32, win: Vec2, spacing: f32, skip: &[(f32, f32)], wall: [f32; 3]) {
    let f = &c.frame;
    let (dark, fade) = streak_colors(c, wall, 0.8);
    let y_top = y - win.y - 0.1;
    if y_top < 0.9 {
        return;
    }
    g.lod(Lod::Near, |g| {
        for (i, a) in porthole_angles(r, y, win, spacing, skip).into_iter().enumerate() {
            if spot01(c, 0xC5B1, p, i as u64 + (y * 10.0) as u64 * 64) > 0.15 + 0.6 * c.wear {
                continue;
            }
            let od = on_drum(p, r, a);
            let w = (win.x * 1.3).min(od.room * 2.0 - 0.06);
            if w < 0.15 {
                continue;
            }
            let h = (0.35 + 1.2 * spot01(c, 0xC5B2, p, i as u64) * (0.4 + 0.6 * c.wear)).min(y_top - 0.3);
            gradient3(g, Matte, f.at2(od.at + od.out * (STREAK_D + 0.0011), y_top), f.dir3(od.along), f.dir3(od.out), w, h, dark, fade);
        }
    });
}

/// An angle round a drum clear of every window in `rows` (each row's
/// angles), of `skip`, by `gap` radians: the first of 36 tries in an order
/// the hash `salt` picks. Where a downpipe or a riser can run.
fn clear_angle(c: &Ctx, p: Vec2, rows: &[Vec<f32>], gap: f32, skip: &[(f32, f32)], salt: u64) -> Option<f32> {
    let start = spot01(c, salt, p, 0) * TAU;
    (0..36).map(|k| start + k as f32 * TAU / 36.0).find(|a| rows.iter().all(|row| !near_angle(*a, row, gap, &[])) && !near_angle(*a, &[], 0.0, skip))
}

/// The rainwater of a ground drum (lot-local `p`, radius `r`, springing at
/// `top`): a gutter ring under the dome's edge and one or two downpipes
/// down flats clear of the windows (`rows`) and doors (`skip`), each with
/// its shoe and a drain at the foot (`Lod::Mid`; the pipe clips
/// `Lod::Near`).
#[allow(clippy::too_many_arguments)]
fn drum_gutter(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, top: f32, wall: [f32; 3], rows: &[Vec<f32>], win_x: f32, skip: &[(f32, f32)]) {
    let f = &c.frame;
    let metal = mix(mix(wall, RIM, 0.55), [0.35, 0.34, 0.32], 0.3 * c.wear);
    g.lod(Lod::Mid, |g| {
        // Its inner edge sunk into the shell; its lip 13 cm out.
        turn(g, f, Metal, p, &[(r - 0.04, top - 0.03), (r + 0.13, top - 0.03), (r + 0.13, top + 0.08)], sides_for(r), metal);
    });
    let pipes = if r > 5.0 { 2 } else { 1 };
    let gap = (win_x + 0.3) / r.max(1.0);
    let mut used: Vec<f32> = Vec::new();
    for k in 0..pipes {
        let mut skip2: Vec<(f32, f32)> = skip.to_vec();
        skip2.extend(used.iter().map(|a| (*a, 1.4)));
        let Some(a) = clear_angle(c, p, rows, gap, &skip2, 0xC6D0 + k) else { break };
        used.push(a);
        let od = on_drum(p, r, a);
        if od.room < 0.12 {
            continue;
        }
        let at = od.at + od.out * 0.075;
        let yaw = od.along.y.atan2(od.along.x);
        let shoe = at + od.out * 0.12;
        if !c.inside_local(shoe + od.out * 0.3) {
            continue;
        }
        g.lod(Lod::Mid, |g| {
            f.bx_yaw(g, Metal, at.x, (top - 0.03 + 0.2) * 0.5, at.y, Vec3::new(0.09, top - 0.23, 0.09), metal, yaw);
            // The shoe kicking out over the drain.
            f.bx_yaw(g, Metal, shoe.x, 0.17, shoe.y, Vec3::new(0.09, 0.1, 0.25), metal, yaw);
            let d = at + od.out * 0.2;
            f.bx_yaw(g, Metal, d.x, 0.03, d.y, Vec3::new(0.34, 0.06, 0.34), [0.12, 0.12, 0.12], yaw);
        });
        g.lod(Lod::Near, |g| {
            let mut y = 0.9;
            while y < top - 0.4 {
                let q = od.at + od.out * 0.04;
                f.bx_yaw(g, Metal, q.x, y, q.y, Vec3::new(0.13, 0.05, 0.08), mul(metal, 0.8), yaw);
                y += 1.8;
            }
        });
    }
}

/// What a home's front door on a drum gathers (the door at lot-local
/// `end`, out of the drum round `p` of radius `r`, the pod `pod_r` round):
/// a lamp on the drum beside the pod, lit at night, and its number
/// (`Lod::Mid` and `Near`), a mat on the step, and the household's two
/// wheelie bins against the drum on the other side.
fn door_life(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, pod_r: f32, end: Vec2, pt: &Paint) {
    let f = &c.frame;
    let dir = (end - p).normalize_or(Vec2::NEG_Y);
    let a0 = dir.y.atan2(dir.x);
    let side = if spot01(c, 0xD001, p, 0) < 0.5 { 1.0 } else { -1.0 };
    let lamp_a = a0 + side * (pod_r + 0.45) / r.max(1.0);
    let ol = on_drum(p, r, lamp_a);
    let ly = (pod_r * 2.0 + 0.35).max(2.2);
    if ol.room > 0.15 {
        let yaw = ol.along.y.atan2(ol.along.x);
        let q = ol.at + ol.out * 0.07;
        g.lod(Lod::Mid, |g| {
            f.bx_yaw(g, Metal, q.x, ly, q.y, Vec3::new(0.16, 0.22, 0.14), RIM, yaw);
            let from = g.get(Glow).colors.len();
            let gq = ol.at + ol.out * 0.145;
            f.bx_yaw(g, Glow, gq.x, ly - 0.02, gq.y, Vec3::new(0.12, 0.14, 0.012), mul(c.palette.street_lamp, 0.8), yaw);
            mark_glow(g, from, NIGHT_MARK);
        });
        g.lod(Lod::Near, |g| {
            // The number under the lamp.
            let nq = ol.at + ol.out * 0.022;
            m_plate(g, c, nq, ol, ly - 0.45, pt.accent);
        });
    }
    if c.land_use != LandUse::Residential {
        return;
    }
    // The mat on the round step.
    let step = end + dir * 0.55;
    g.lod(Lod::Near, |g| {
        f.flat(g, Matte, step.x, 0.165, step.y, 0.75, 0.48, dir.y.atan2(dir.x) + FRAC_PI_2, [0.16, 0.12, 0.08]);
    });
    // The bins against the drum, on the side away from the lamp.
    let cols = [[0.08, 0.2, 0.1], [0.12, 0.12, 0.13], [0.1, 0.16, 0.35]];
    for k in 0..2 {
        let a = a0 - side * (pod_r + 0.75 + 0.68 * k as f32) / r.max(1.0);
        let d = Vec2::from_angle(a);
        let q = p + d * (r + 0.45);
        if !c.inside_local(q + d * 0.5) {
            continue;
        }
        let w = f.to_world(q.x, q.y);
        crate::props::wheelie_bin(g, w, f.yaw() + d.perp().y.atan2(d.perp().x), cols[(k + (spot01(c, 0xD002, p, 0) * 3.0) as usize) % 3], c.wear);
    }
}

/// A house number: a small plate in `accent` with a dark number on it,
/// on the flat `od` at height `y`, from lot-local `q`.
fn m_plate(g: &mut Geometry, c: &Ctx, q: Vec2, od: OnDrum, y: f32, accent: [f32; 3]) {
    let f = &c.frame;
    g.part(Matte).decal(f.at2(q, y), f.dir3(od.along), Vec3::Y, 0.26, 0.18, f.dir3(od.out), rgba(mix(accent, WHITES[1], 0.5)));
    g.part(Matte).decal(f.at2(q + od.out * 0.004, y), f.dir3(od.along), Vec3::Y, 0.12, 0.11, f.dir3(od.out), rgba([0.1, 0.1, 0.11]));
}

/// A glass lift's frame and cab (the tube round lot-local `q`, radius
/// `lr`, from `y0` to `y1`): a ring at every floor-ish (`Lod::Mid`), and the
/// cab parked at a height the hash picks.
fn lift_frame(g: &mut Geometry, c: &Ctx, q: Vec2, lr: f32, y0: f32, y1: f32) {
    let f = &c.frame;
    if y1 < y0 + 2.0 {
        return;
    }
    let steel = mix(RIM, [0.3, 0.3, 0.3], 0.3 * c.wear);
    g.lod(Lod::Mid, |g| {
        let n = ((y1 - y0) / 3.2).floor() as i32;
        for k in 0..=n {
            let y = (y0 + k as f32 * 3.2).min(y1 - 0.1);
            turn(g, f, Metal, q, &[(lr + 0.05, y - 0.07), (lr + 0.05, y + 0.07)], 10, steel);
        }
        let cab = y0 + 0.2 + (y1 - y0 - 2.8).max(0.0) * spot01(c, 0x11F7, q, 0);
        turn(g, f, Matte, q, &[(0.0, cab), (lr * 0.8, cab), (lr * 0.8, cab + 2.4), (0.0, cab + 2.4)], 10, mul(WHITES[0], 0.9));
    });
}

/// AC condensers hung under some windows of a tower's porthole row at `y`
/// (as [`porthole_row`] lays them, `win` half-size): a box on two
/// brackets, its drip stain down the shell; more on a worn tower
/// (`Lod::Near`).
#[allow(clippy::too_many_arguments)]
fn porthole_ac(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, y: f32, win: Vec2, spacing: f32, wall: [f32; 3], chance: f32) {
    let f = &c.frame;
    let unit = mix([0.82, 0.82, 0.8], [0.45, 0.43, 0.4], 0.5 * c.wear);
    let (dark, fade) = streak_colors(c, wall, 0.7);
    g.lod(Lod::Near, |g| {
        for (i, a) in porthole_angles(r, y, win, spacing, &[]).into_iter().enumerate() {
            if spot01(c, 0xACAC, p, i as u64 + (y * 10.0) as u64 * 64) > chance {
                continue;
            }
            let od = on_drum(p, r, a);
            if od.room < 0.4 {
                continue;
            }
            let yaw = od.along.y.atan2(od.along.x);
            let yb = y - win.y - 0.45;
            let q = od.at + od.out * 0.22;
            f.bx_yaw(g, Metal, q.x, yb, q.y, Vec3::new(0.72, 0.5, 0.36), unit, yaw);
            f.bx_yaw(g, Matte, (od.at + od.out * 0.405).x, yb, (od.at + od.out * 0.405).y, Vec3::new(0.4, 0.4, 0.01), mul(unit, 0.4), yaw);
            for s in [-0.28f32, 0.28] {
                let b = od.at + od.along * s + od.out * 0.2;
                f.bx_yaw(g, Metal, b.x, yb - 0.28, b.y, Vec3::new(0.04, 0.04, 0.4), [0.3, 0.3, 0.3], yaw);
            }
            gradient3(g, Matte, f.at2(od.at + od.out * (STREAK_D + 0.002), yb - 0.25), f.dir3(od.along), f.dir3(od.out), 0.2, 0.9 + 1.4 * c.wear, dark, fade);
        }
    });
}

/// A ring of rail on a deck at height `y`, `rr` round lot-local `p`: a
/// glass balustrade with a steel top rail and posts (`Lod::Near`) that
/// reads as a guard line from a few blocks (the top rail `Lod::Mid`).
fn deck_rail(g: &mut Geometry, c: &Ctx, p: Vec2, rr: f32, y: f32) {
    let f = &c.frame;
    let steel = mix(RIM, [0.35, 0.35, 0.35], 0.25 * c.wear);
    let s = sides_for(rr);
    g.lod(Lod::Mid, |g| {
        turn(g, f, Metal, p, &[(rr - 0.03, y + 1.02), (rr + 0.04, y + 1.02), (rr + 0.04, y + 1.08), (rr - 0.03, y + 1.08)], s, steel);
    });
    g.lod(Lod::Near, |g| {
        turn(g, f, Glass, p, &[(rr, y + 0.06), (rr, y + 1.0)], s, GLASS);
        for k in 0..s {
            let q = p + Vec2::from_angle(k as f32 / s as f32 * TAU) * rr;
            f.bx(g, Metal, q.x, y + 0.53, q.y, Vec3::new(0.05, 1.04, 0.05), steel);
        }
    });
}

/// Steel ribs round a glass link tube from `a` to `b` (lot-local, axis at
/// `y`, `r` round) every 1.6 m, and a pair of short legs under its middle
/// to the ground (`Lod::Mid`).
fn tube_ribs(g: &mut Geometry, c: &Ctx, a: Vec2, b: Vec2, y: f32, r: f32) {
    let len = a.distance(b);
    if len < 2.0 {
        return;
    }
    let ax = Axis::level(&c.frame, a, b, y);
    let steel = mix(RIM, WHITES[1], 0.4);
    let sides = sides_for(r).min(14);
    let n = (len / 1.6).floor() as i32;
    g.lod(Lod::Mid, |g| {
        for k in 1..n {
            let m = len * k as f32 / n as f32;
            revolve(g.part(Metal), &ax, &[(r + 0.035, m - 0.05), (r + 0.035, m + 0.05)], sides, None, rgba(steel));
        }
        if y - r > 0.25 {
            let mid = (a + b) * 0.5;
            let side = (b - a).normalize_or(Vec2::X).perp() * (r * 0.55);
            for s in [side, -side] {
                let q = mid + s;
                c.frame.bx(g, Metal, q.x, (y - r * 0.8) * 0.5, q.y, Vec3::new(0.12, y - r * 0.8, 0.12), steel);
            }
        }
    });
}

/// Lights under an overhang (a saucer's or a pod's underside) at height
/// `y`, `n` of them on a ring `rr` round lot-local `p`, lit after dark
/// (`Lod::Mid`).
fn downlights(g: &mut Geometry, c: &Ctx, p: Vec2, rr: f32, y: f32, n: usize) {
    let f = &c.frame;
    g.lod(Lod::Mid, |g| {
        let from = g.get(Glow).colors.len();
        for k in 0..n {
            let a = (k as f32 + 0.5) / n as f32 * TAU;
            let q = p + Vec2::from_angle(a) * rr;
            g.part(Glow).decal(f.at2(q, y), f.dir3(Vec2::from_angle(a)), f.dir3(Vec2::from_angle(a).perp()), 0.22, 0.22, Vec3::NEG_Y, rgba(mul(c.palette.street_lamp, 0.85)));
        }
        mark_glow(g, from, NIGHT_MARK);
    });
}

/// The walk round a tower's crown at its springing `y` (the shaft `r`
/// round lot-local `p`): a concrete ring 0.9 m wide the window cleaners'
/// cradle runs from (`Lod::Mid`), and its rail.
fn crown_walk(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, y: f32) {
    let f = &c.frame;
    let conc = mix(WHITES[2], [0.5, 0.5, 0.49], 0.25 + 0.3 * c.wear);
    g.lod(Lod::Mid, |g| {
        turn(g, f, Concrete, p, &[(r - 0.05, y - 0.12), (r + 0.92, y - 0.12), (r + 0.92, y + 0.06), (r - 0.05, y + 0.06)], sides_for(r + 0.9), conc);
    });
    deck_rail(g, c, p, r + 0.86, y + 0.06);
}

/// What stands by a block's lobby (lot-local `p`, the lobby `rl` round,
/// its door at `door`): the bin store's wheelie bins and a row of bikes,
/// round the lobby from the door (homes only).
fn lobby_life(g: &mut Geometry, c: &Ctx, p: Vec2, rl: f32, door: Option<Vec2>) {
    if c.land_use != LandUse::Residential {
        return;
    }
    let f = &c.frame;
    let Some(d) = door else { return };
    let a0 = (d - p).y.atan2((d - p).x);
    let side = if spot01(c, 0x10B1, p, 0) < 0.5 { 1.0 } else { -1.0 };
    let cols = [[0.08, 0.2, 0.1], [0.12, 0.12, 0.13], [0.1, 0.16, 0.35], [0.12, 0.12, 0.13]];
    for k in 0..4 {
        let a = a0 + side * (2.4 + 0.68 * k as f32) / rl.max(1.0);
        let dir = Vec2::from_angle(a);
        let q = p + dir * (rl + 0.5);
        if c.inside_local(q + dir * 0.6) {
            crate::props::wheelie_bin(g, f.to_world(q.x, q.y), f.yaw() + dir.perp().y.atan2(dir.perp().x), cols[k % 4], c.wear);
        }
    }
    let bikes = 2 + (spot01(c, 0x10B2, p, 0) * 4.0) as usize;
    let frames = [[0.1, 0.1, 0.11], [0.55, 0.1, 0.08], [0.15, 0.3, 0.55], [0.7, 0.7, 0.68], [0.2, 0.4, 0.2]];
    for k in 0..bikes {
        let a = a0 - side * (2.2 + 0.75 * k as f32) / rl.max(1.0);
        let dir = Vec2::from_angle(a);
        let q = p + dir * (rl + 1.0);
        if !c.inside_local(q + dir * 1.0) {
            continue;
        }
        let w = f.to_world(q.x, q.y);
        crate::props::bicycle(g, crate::props::Pose::along(Vec3::new(w.x, 0.0, w.y), f.to_world(dir.x, dir.y) - f.to_world(0.0, 0.0)), crate::props::Bike::plain(frames[(k + (spot01(c, 0x10B3, p, 0) * 5.0) as usize) % 5]));
    }
}

/// A garage on a drum (lot-local `q`, radius `r`) at angle `a`: a squared
/// portal standing out of the shell with a roller door and its slats, a
/// light over it (`Lod::Mid`, the slats `Lod::Near`). Returns the door's
/// foot for the drive, or `None` when the lot has no room in front.
fn garage_portal(g: &mut Geometry, c: &Ctx, q: Vec2, r: f32, a: f32, pt: &Paint) -> Option<Vec2> {
    let f = &c.frame;
    let dir = Vec2::from_angle(a);
    let front = q + dir * (r + 0.75);
    if !(c.inside_local(front + dir * 1.5) && c.inside_local(front + dir.perp() * 1.6) && c.inside_local(front - dir.perp() * 1.6)) {
        return None;
    }
    let yaw = dir.perp().y.atan2(dir.perp().x);
    let m = q + dir * (r + 0.3);
    let door_col = mix([0.72, 0.72, 0.7], [0.45, 0.44, 0.42], 0.6 * c.wear);
    let n = f.dir3(dir);
    let along = f.dir3(dir.perp());
    f.bx_yaw(g, Matte, m.x, 1.2, m.y, Vec3::new(3.0, 2.4, 0.9), pt.wall, yaw);
    f.bx_yaw(g, Matte, m.x, 2.32, m.y, Vec3::new(3.06, 0.18, 0.96), pt.accent2, yaw);
    g.lod(Lod::Mid, |g| {
        g.part(Metal).decal(f.at2(front + dir * 0.006, 1.06), along, Vec3::Y, 2.5, 2.04, n, rgba(door_col));
        let from = g.get(Glow).colors.len();
        g.part(Glow).decal(f.at2(front + dir * 0.008, 2.15), along, Vec3::Y, 0.5, 0.08, n, rgba(mul(c.palette.street_lamp, 0.8)));
        mark_glow(g, from, NIGHT_MARK);
    });
    g.lod(Lod::Near, |g| {
        let mut y = 0.2;
        while y < 2.0 {
            g.part(Matte).decal(f.at2(front + dir * 0.011, y), along, Vec3::Y, 2.48, 0.025, n, rgba(mul(door_col, 0.7)));
            y += 0.16;
        }
        // Oil and tyre dirt on the drive in front.
        let o = front + dir * 1.1;
        f.flat(g, Matte, o.x, 0.062, o.y, 1.1, 0.7, yaw, [0.12, 0.12, 0.11]);
    });
    Some(front)
}

/// A drum of radius `r` at lot-local `p`, `wall` high from `y0` (a raised
/// drum gets an underside), under a dome `dome_h` high: porthole rows on
/// the drum one a floor, a stripe at the springing with a line of light
/// under it, a row of smaller portholes on the dome when it is tall
/// enough. `skip` keeps portholes off doors and tubes. Returns the crown.
#[allow(clippy::too_many_arguments)]
fn drum_dome(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, r: f32, y0: f32, wall: f32, dome_h: f32, pt: &Paint, skip: &[(f32, f32)]) -> f32 {
    let f = &c.frame;
    let fh = c.fh();
    let mut prof: Vec<(f32, f32)> = Vec::new();
    if y0 > 0.05 {
        prof.push((0.0, y0));
    }
    prof.push((r, y0));
    prof.extend(dome_profile(r, y0 + wall, dome_h, 9));
    shell(g, c, p, &prof, 5, sides_for(r), pt);
    if y0 < 0.05 && r > 2.0 {
        drum_grit(g, c, p, r, pt);
    }
    let pr = (0.4 + r * 0.015).min(0.58);
    let spacing = porthole_spacing(r);
    let top = y0 + wall;
    let mut k = 0;
    let mut rows: Vec<Vec<f32>> = Vec::new();
    loop {
        let y = y0 + k as f32 * fh + fh.min(3.4) * 0.55;
        if y + pr * 1.3 > top - 0.55 {
            break;
        }
        let sk = if k == 0 { skip } else { &[] };
        porthole_row(g, c, rng, p, r, y, win(pt, pr), spacing, sk, RIM);
        porthole_streaks(g, c, p, r, y, win(pt, pr), spacing, sk, pt.wall);
        rows.push(porthole_angles(r, y, win(pt, pr), spacing, sk));
        if k > 0 {
            shell_seam(g, c, p, r, y0 + k as f32 * fh, top - 0.6, pt);
        }
        k += 1;
        if k > 400 {
            break;
        }
    }
    // [r41-homes] (third pass) The shell's vertical panel joints, between
    // the portholes.
    if let Some(row) = rows.first() {
        shell_ribs(g, c, p, r, y0 + 0.45, top - 0.55, row, skip, pt);
    }
    // [r41-homes] Rain: the gutter and its downpipes (clear of the door's
    // lamp and bins), streaks off the springing.
    if y0 < 0.05 && r > 2.0 {
        let wide: Vec<(f32, f32)> = skip.iter().map(|&(a, w)| (a, w + 2.3 / r)).collect();
        drum_gutter(g, c, p, r, top, pt.wall, &rows, win(pt, pr).x, &wide);
        drum_streaks(g, c, p, r, top - 0.5, 0.4, pt.wall, skip, Lod::Near);
    }
    drum_stripe(g, f, Matte, p, r, top - 0.36, 0.3, pt.accent);
    night_ring(g, f, p, r, top - 0.47, 0.08, mul(pt.accent, 1.2));
    // [r21-detail] A shop's name in raised lit letters on the stripe over
    // its door, bent round the drum.
    if trades(c) && r > 2.5 {
        // Over a door that faces the street, else straight to the street
        // (the skips also hold link tubes).
        let a = skip.iter().map(|s| s.0).filter(|a| a.sin() < -0.3).min_by(|x, y| x.sin().total_cmp(&y.sin())).unwrap_or(-FRAC_PI_2);
        collar_sign(g, c, p, r + 0.05, top - 0.21, a, 0.22, mix(pt.accent, [1.0, 1.0, 1.0], 0.5));
    }
    if dome_h > 3.2 && r > 3.0 {
        porthole_row_ball(g, c, rng, p, r, dome_h, top, 0.42, win(pt, pr * 0.85), spacing * 1.15, &[], RIM);
    }
    top + dome_h
}

/// An antenna on a crown: a mast, a little ball, and a red light when it
/// stands high.
fn antenna(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, h: f32, ball: [f32; 3]) {
    let f = &c.frame;
    turn(g, f, Matte, p, &[(0.09, y - 0.2), (0.05, y + h)], 6, c.palette.steel);
    turn(g, f, Matte, p, &ball_profile(0.28, 0.28, y + h * 0.55, 4), 8, ball);
    if y + h > 24.0 {
        aviation_light_local(g, f, c.palette, p.x, y + h + 0.12, p.y, 0.25);
    }
}

/// A round helideck on a short mast over a crown at `y` (the sim gave the
/// tower a pad): a white saucer underside, the pad with its rim lights.
/// The mast is `mast` high: clear of the antenna or radar ball the crown
/// carries without a pad.
fn sky_pad(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, mast: f32, room: f32, pt: &Paint) {
    let f = &c.frame;
    let r = (room * 0.85).clamp(3.0, 6.5);
    let deck = y + mast.max(2.6);
    turn(g, f, Matte, p, &[(0.7, y - 0.5), (0.6, deck - 0.6)], 10, pt.wall);
    turn(g, f, Matte, p, &[(0.6, deck - 1.2), (r * 0.9, deck - 0.45), (r, deck - 0.3)], sides_for(r), pt.wall);
    helipad(g, c, p, deck - 0.3, r);
}

/// A round sign for a shop or office: a white disc on a post facing the
/// street with a lit ring and the shop's name, dimmed by day.
fn emblem(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, near: Vec2) {
    let f = &c.frame;
    let Some(p) = [near + Vec2::new(3.2, -1.0), near + Vec2::new(-3.2, -1.0), near + Vec2::new(2.5, 1.5)].into_iter().find(|q| c.inside_local(*q) && distance_to_boundary(*q, &c.lot_poly) > 1.4) else { return };
    let h = 3.2;
    turn(g, f, Matte, p, &[(0.1, 0.0), (0.1, h)], 6, RIM);
    let n = f.dir3(Vec2::NEG_Y);
    let centre = f.at2(p, h + 0.9) + n * 0.12;
    let t1 = f.dir3(Vec2::X);
    let disc = |rad: f32, off: f32, k: usize| -> Vec<Vec3> { (0..k).map(|i| centre + n * off + (t1 * (i as f32 / k as f32 * TAU).cos() + Vec3::Y * (i as f32 / k as f32 * TAU).sin()) * rad).collect() };
    // The disc is a slab: a white face, a back and a rim.
    let face = disc(0.95, 0.0, 16);
    let back = disc(0.95, -0.16, 16);
    g.part(Matte).frustum(&back, &face, rgba(WHITES[1]));
    let col = pick(rng, &c.palette.sign_colors);
    let from = g.get(Glow).colors.len();
    // A ring (as a band of quads) and an off-centre dot.
    let (ro, ri) = (disc(0.8, 0.03, 16), disc(0.62, 0.03, 16));
    for i in 0..16 {
        let j = (i + 1) % 16;
        g.part(Glow).quad_facing([ri[i], ro[i], ro[j], ri[j]], n, rgba(col));
    }
    // [r21-detail] The name across the middle (was a dot): lit letters.
    let read = (-n).cross(Vec3::Y).normalize_or_zero();
    letters(g, centre + n * 0.035, read, n, 1.0, 0.26, capsule_name(c.seed), mul(col, 0.9));
    mark_glow(g, from, NEON_MARK);
}

/// A small hover car resting on a pad: a white pill with a glass bubble.
fn hover_car(g: &mut Geometry, c: &Ctx, p: Vec2, y: f32, yaw: f32, body: [f32; 3]) {
    let f = &c.frame;
    let d = Vec2::from_angle(yaw);
    let ax = Axis::level(f, p - d * 2.1, p + d * 2.1, y + 0.75);
    revolve(g.part(Matte), &ax, &ball_profile(0.85, 2.1, 2.1, 8), 12, None, rgba(body));
    turn(g, f, Glass, p - d * 0.2, &ball_profile(0.75, 0.55, y + 1.45, 5), 12, GLASS);
    turn(g, f, Matte, p, &[(0.5, y), (0.5, y + 0.2)], 8, RIM);
}

/// The lot's grounds: a lawn, a pale path from each door to the street,
/// globe lamps along it, then round planters, ball trees and palms where
/// there is room outside `keep` (circles the buildings stand in).
fn grounds(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, keep: &[(Vec2, f32)], doors: &[Vec2], pt: &Paint, trees: usize) {
    let f = &c.frame;
    let lawn = offset_poly(&c.lot_poly, 0.3);
    ground(g, f, Foliage, &lawn, 0.03, pt.lawn);
    // Clipped hedges down the sides and back (the street side stays open).
    if coin(rng, 0.5) {
        let edge = offset_poly(&c.lot_poly, 0.7);
        let front = c.front_face_index(&edge);
        for (i, face) in c.faces(&edge).iter().enumerate() {
            if Some(i) != front && face.len > 2.0 && face.out.y > -0.5 {
                hedge(g, c, face.a, face.b, 1.1, 0.8, mul(pt.leaf, 0.85));
            }
        }
    }
    let pave = [0.80, 0.78, 0.73];
    let mut paths: Vec<(Vec2, Vec2)> = Vec::new();
    for d in doors {
        // Straight to the street edge, as far as the lot goes.
        let mut v = d.y;
        while c.inside_local(Vec2::new(d.x, v - 0.5)) && v > d.y - 60.0 {
            v -= 0.5;
        }
        let a = Vec2::new(d.x, d.y + 0.4);
        let b = Vec2::new(d.x, v + 0.3);
        let len = a.y - b.y;
        if len > 0.8 {
            f.flat(g, Paving, d.x, 0.05, (a.y + b.y) * 0.5, 1.8, len, 0.0, pave);
            paths.push((a, b));
            for k in 1..=((len / 7.0) as i32).min(4) {
                let q = Vec2::new(d.x + 1.5, a.y - k as f32 * 7.0 + 2.0);
                if c.inside_local(q) && distance_to_boundary(q, &c.lot_poly) > 0.5 {
                    globe_lamp(g, c, q, 2.6);
                }
            }
        }
    }
    // [r41-homes] A home's mailbox at the street end of its path.
    if c.land_use == LandUse::Residential {
        if let Some(&(_, b)) = paths.first() {
            let q = Vec2::new(b.x + 1.35, b.y + 0.45);
            if c.inside_local(q) && distance_to_boundary(q, &c.lot_poly) > 0.15 {
                crate::props::mailbox(g, f.to_world(q.x, q.y), f.yaw(), mix(pt.accent, WHITES[1], 0.25));
            }
        }
    }
    let near_path = |q: Vec2, r: f32| paths.iter().any(|(a, b)| (q.x - a.x).abs() < r + 1.2 && q.y < a.y + r && q.y > b.y - r);
    let mut placed: Vec<(Vec2, f32)> = Vec::new();
    let mut tries = 0;
    while placed.len() < trees && tries < trees * 6 {
        tries += 1;
        let kind = rng.random_range(0..10);
        let r = match kind {
            0..=4 => rng.random_range(1.6..2.6),
            // A palm's fronds and lean reach about 4 m out.
            5..=7 => 3.9,
            _ => rng.random_range(0.7..1.1),
        };
        let Some(q) = c.random_inside(rng, r + 0.4) else { break };
        if keep.iter().any(|(k, kr)| q.distance(*k) < kr + r + 0.6) || placed.iter().any(|(k, kr)| q.distance(*k) < kr + r + 0.4) || near_path(q, r) {
            continue;
        }
        placed.push((q, r));
        match kind {
            0..=4 => crate::trees::tree(g, f.to_world(q.x, q.y), 0.0, Species::Ball, rng.random_range(3.6..5.8), r, pt.bark, mul(pt.leaf, rng.random_range(0.85..1.1))),
            5..=7 => crate::trees::tree(g, f.to_world(q.x, q.y), 0.0, Species::Palm, rng.random_range(5.0..7.5), r, pt.bark, pt.leaf),
            _ => planter(g, f, q, r, pt.wall, pt.leaf),
        }
    }
}

/// Floors of a storey count: the building's own.
fn floors(c: &Ctx) -> usize {
    c.floors.max(1) as usize
}

/// Floors for the low styles (houses, saucers, pods): six at most, as the
/// villas keep to two; the site fit (`adjacency::site_fit`) leaves taller
/// sites to the towers.
const LOW_MAX: usize = 6;

fn low_floors(c: &Ctx) -> usize {
    floors(c).min(LOW_MAX)
}

/// Whether the land use is a shop, office or night out (gets an emblem).
fn trades(c: &Ctx) -> bool {
    matches!(c.land_use, LandUse::Commercial | LandUse::Entertainment)
}

fn emblem_maybe(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, near: Option<Vec2>) {
    if let Some(d) = near {
        if trades(c) && coin(rng, c.rules.sign_chance.max(0.35)) {
            emblem(g, c, rng, d);
        }
    }
}

/// Fallback when the lot holds no circle worth a dome: a small pod on the
/// lawn, or nothing on a sliver.
fn tiny(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, pt: &Paint) {
    let pk = pack_circles(&c.poly, &[4.0], 1.2, 0.5);
    if let Some(&(p, r)) = pk.first() {
        drum_dome(g, c, rng, p, r, 0.0, 2.6 + (floors(c) as f32 - 1.0).min(3.0) * c.fh(), r * 0.8, pt, &[]);
    }
    grounds(g, c, rng, &pk, &[], pt, 2);
}

// ── dome house ───────────────────────────────────────────────────────────────

/// A dome on a drum with a band of portholes and a round front door, a
/// smaller garage dome or a landing pad beside it, on a lawn.
pub fn dome_house(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pt = paint(c, rng);
    let pk = pack_circles(&c.poly, &[9.5, 5.5, 4.0], 3.2, 2.5);
    let Some(&(p, r)) = pk.first() else { return tiny(g, c, rng, &pt) };
    let fh = c.fh();
    let n = low_floors(c);
    let wall = (n.max(2) - 2) as f32 * fh + 3.2;
    let dome_h = (r * 0.72).max(fh * 1.1);
    let d = door(g, c, rng, p, r, 1.25, &pt);
    let skip: Vec<(f32, f32)> = d.iter().map(|(s, _)| *s).collect();
    let crown = drum_dome(g, c, rng, p, r, 0.0, wall, dome_h, &pt, &skip);
    // A skylight or an antenna on the crown.
    if coin(rng, 0.5) {
        turn(g, &c.frame, Glass, p, &dome_profile(r * 0.22, crown - dome_h * 0.06, r * 0.12, 3), 12, GLASS);
    } else {
        antenna(g, c, p + Vec2::new(r * 0.15, 0.0), crown - 0.3, 2.4, pt.accent);
    }
    let mut keep = vec![(p, r + 1.0)];
    let mut garage = None;
    if let Some(&(q, rq)) = pk.get(1) {
        if coin(rng, 0.55) && rq >= 3.5 {
            // A garage dome with its own stripe.
            let rr = rq.min(4.5);
            let pt2 = Paint { accent: pt.accent2, ..pt };
            // [r41-homes] Its door to the street, and a drive to it.
            let ga = -FRAC_PI_2;
            let gate = garage_portal(g, c, q, rr, ga, &pt2);
            let gskip: Vec<(f32, f32)> = gate.iter().map(|_| (ga, 1.75 / rr)).collect();
            drum_dome(g, c, rng, q, rr, 0.0, 2.6, rr * 0.75, &pt2, &gskip);
            garage = gate;
            keep.push((q, rr + 0.5));
        } else if rq >= 3.0 {
            let rr = rq.min(5.0);
            landing_pad(g, c, q, rr, WHITES[1], pt.accent2);
            if coin(rng, 0.6) {
                hover_car(g, c, q, 0.28, rng.random_range(0.0..TAU), mix(pt.accent2, WHITES[0], 0.3));
            }
            keep.push((q, rr + 0.3));
        }
    }
    let doors: Vec<Vec2> = d.iter().map(|(_, e)| *e).chain(garage).collect();
    grounds(g, c, rng, &keep, &doors, &pt, 6);
}

/// [r41-homes] (fourth pass) A saucer's hatch and its stair (as a Futuro
/// house's): a dark opening in the underside (lot-local `p`, the saucer
/// `rs` round, its underside sloping from `0.38 rs` at `hl` to `0.9 rs`
/// 0.75 m higher) toward lot +u, between the legs, and a stair from it to
/// the lawn: its flight and two stringers (`Lod::Mid`, it reads from
/// blocks off), the treads, the open hatch leaf and the handrails
/// (`Lod::Near`). Returns the stair's foot, or `None` where it would leave
/// the lot.
fn hatch_stair(g: &mut Geometry, c: &Ctx, p: Vec2, rs: f32, hl: f32, pt: &Paint) -> Option<Vec2> {
    let f = &c.frame;
    let d = Vec2::X;
    let rh = rs * 0.55;
    let yh = hl + 0.75 * (rh - rs * 0.38) / (rs * 0.52);
    let run = (yh * 1.15).max(2.5);
    let (top, foot) = (p + d * rh, p + d * (rh + run));
    let side = d.perp();
    if ![foot + d * 0.8, foot + side * 0.8, foot - side * 0.8].iter().all(|q| c.inside_local(*q)) {
        return None;
    }
    let (w, steel) = (1.0, mix(pt.wall, RIM, 0.5));
    let a = |q: Vec2, y: f32| f.at2(q, y);
    g.lod(Lod::Mid, |g| {
        // The opening: dark, just under the underside's slope.
        let (o0, o1) = (p + d * (rh - 0.75), p + d * (rh + 0.35));
        let (y0, y1) = (hl + 0.75 * (rh - 0.75 - rs * 0.38) / (rs * 0.52) - 0.03, yh + 0.75 * 0.35 / (rs * 0.52) - 0.03);
        g.part(Matte).quad_facing([a(o0 - side * 0.6, y0), a(o0 + side * 0.6, y0), a(o1 + side * 0.6, y1), a(o1 - side * 0.6, y1)], -Vec3::Y, rgba([0.05, 0.05, 0.06]));
        // The flight: a slab from the hatch to the lawn, and its stringers.
        g.part(Matte).slab(a(top, yh - 0.12), a(foot, 0.08), w, 0.1, rgba(mul(steel, 0.9)));
        for s in [-1.0f32, 1.0] {
            g.part(Metal).beam(a(top + side * s * (w * 0.5 + 0.04), yh - 0.1), a(foot + side * s * (w * 0.5 + 0.04), 0.1), 0.1, rgba(mul(steel, 0.75)));
        }
    });
    g.lod(Lod::Near, |g| {
        let n = (yh / 0.19).round().max(3.0) as i32;
        for k in 1..n {
            let t = k as f32 / n as f32;
            let q = top + d * (run * t);
            let y = yh - yh * t;
            f.bx(g, Metal, q.x, y + 0.01, q.y, Vec3::new(0.26, 0.04, w - 0.04), mul(RIM, 0.85));
        }
        for s in [-1.0f32, 1.0] {
            let o = side * s * (w * 0.5 + 0.04);
            g.part(Metal).beam(a(top + o, yh + 0.9), a(foot + o, 0.95), 0.04, rgba(RIM));
            g.part(Metal).beam(a(foot + o, 0.0), a(foot + o, 0.95), 0.04, rgba(RIM));
        }
        // The hatch leaf hanging open from its inner hinge.
        let h0 = p + d * (rh - 0.75);
        g.part(Matte).quad_facing([a(h0 - side * 0.55, yh - 0.25), a(h0 + side * 0.55, yh - 0.25), a(h0 + side * 0.55 + d * 0.15, yh - 1.25), a(h0 - side * 0.55 + d * 0.15, yh - 1.25)], f.dir3(d), rgba(pt.wall));
    });
    Some(foot + d * 0.6)
}

// ── saucer house ─────────────────────────────────────────────────────────────

/// A flattened saucer raised on a core and four slim legs, its rim ringed
/// with portholes, a small dome on top; the door is a pod at the core.
pub fn saucer_house(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pt = paint(c, rng);
    let pk = pack_circles(&c.poly, &[10.0, 4.5], 3.5, 2.0);
    let Some(&(p, rs)) = pk.first() else { return tiny(g, c, rng, &pt) };
    let f = &c.frame;
    let fh = c.fh();
    let n = low_floors(c);
    let hl = 2.7;
    let rim = 2.3 + (n.max(1) - 1) as f32 * fh;
    let core = 1.1f32.max(rs * 0.14);
    turn(g, f, Matte, p, &[(core, 0.0), (core, hl + 0.4)], sides_for(core), pt.wall);
    let y1 = hl + 1.1;
    let y2 = y1 + rim;
    let mut prof = vec![(0.0, hl), (rs * 0.38, hl), (rs * 0.9, hl + 0.75), (rs, y1), (rs, y2), (rs * 0.88, y2 + 0.45), (rs * 0.62, y2 + 0.6)];
    prof.extend(dome_profile(rs * 0.62, y2 + 0.6, (rs * 0.34).max(1.6), 7).into_iter().skip(1));
    shell(g, c, p, &prof, 8, sides_for(rs), &pt);
    let pr = (0.42 + rs * 0.012).min(0.55);
    let mut first_row = None;
    for k in 0..n.min(200) {
        let y = y1 + k as f32 * fh + 1.15;
        if y + pr * 1.3 > y2 - 0.45 {
            break;
        }
        porthole_row(g, c, rng, p, rs, y, win(pt, pr), porthole_spacing(rs), &[], RIM);
        porthole_streaks(g, c, p, rs, y, win(pt, pr), porthole_spacing(rs), &[], pt.wall);
        first_row.get_or_insert_with(|| porthole_angles(rs, y, win(pt, pr), porthole_spacing(rs), &[]));
        if k > 0 {
            shell_seam(g, c, p, rs, y1 + k as f32 * fh, y2 - 0.6, &pt);
        }
    }
    // [r41-homes] (fourth pass) The shell bolted up from panels: joints up
    // the rim between the portholes, wedges on the sloping top and
    // underside, meridians up the dome; and the hatch with its stair.
    if let Some(row) = &first_row {
        shell_ribs(g, c, p, rs, y1 + 0.12, y2 - 0.42, row, &[], &pt);
    }
    let wedges = (sides_for(rs) / 2).max(8);
    cone_joints(g, c, p, rs, y2, rs * 0.88, y2 + 0.45, wedges, true, &pt);
    cone_joints(g, c, p, rs * 0.88, y2 + 0.45, rs * 0.62, y2 + 0.6, wedges, true, &pt);
    cone_joints(g, c, p, rs * 0.38, hl, rs * 0.9, hl + 0.75, wedges, false, &pt);
    cone_joints(g, c, p, rs * 0.9, hl + 0.75, rs, y1, wedges, false, &pt);
    let cap = Paint { wall: pt.cap, ..pt };
    ball_panels(g, c, p, rs * 0.62, (rs * 0.34).max(1.6), y2 + 0.6, &dome_knots(7), &[], 0.0, 1.2, 10, &cap);
    let hatch = hatch_stair(g, c, p, rs, hl, &pt);
    drum_stripe(g, f, Matte, p, rs, y2 - 0.36, 0.3, pt.accent);
    night_ring(g, f, p, rs, y1 + 0.02, 0.09, mul(pt.accent, 1.2));
    // [r41-homes] Streaks down the rim, lights under the saucer, gravel
    // where the rain drips off the rim, and the services up the core.
    drum_streaks(g, c, p, rs, y2 - 0.5, y1 + 0.1, pt.wall, &[], Lod::Near);
    downlights(g, c, p, rs * 0.62, hl + 0.75 * (0.62 - 0.38) / 0.52 - 0.04, 6);
    if c.inside_local(p + Vec2::new(rs + 0.6, 0.0)) && c.inside_local(p - Vec2::new(rs + 0.6, 0.0)) && c.inside_local(p + Vec2::new(0.0, rs + 0.6)) && c.inside_local(p - Vec2::new(0.0, rs + 0.6)) {
        g.lod(Lod::Mid, |g| turn(g, f, Gravel, p, &[(rs + 0.55, 0.04), (rs - 0.3, 0.04)], sides_for(rs), mix(c.palette.paving, [0.45, 0.43, 0.4], 0.5)));
    }
    // Four legs from the underside to the lawn.
    for k in 0..4 {
        let a = k as f32 * FRAC_PI_2 + PI / 4.0;
        let top = f.at2(p + Vec2::from_angle(a) * rs * 0.7, hl + 0.55);
        let foot = f.at2(p + Vec2::from_angle(a) * rs * 0.82, 0.0);
        g.part(Matte).tube(foot, top, 0.16, 6, rgba(mix(pt.wall, RIM, 0.4)));
        // [r41-homes] Its footing, and a collar where it meets the saucer.
        let fq = p + Vec2::from_angle(a) * rs * 0.82;
        g.lod(Lod::Mid, |g| {
            f.bx(g, Concrete, fq.x, 0.07, fq.y, Vec3::new(0.6, 0.14, 0.6), mix(c.palette.paving, [0.4, 0.38, 0.35], 0.3 + 0.3 * c.wear));
        });
        g.lod(Lod::Near, |g| {
            g.part(Metal).tube(foot + (top - foot) * 0.04, foot + (top - foot) * 0.1, 0.22, 6, rgba(mul(RIM, 0.8)));
        });
    }
    // The door pod under the saucer.
    let mut doors = Vec::new();
    for d in door_dirs() {
        if let Some(end) = entry_pod(g, c, rng, p, core, d, 1.05, pt.wall, pt.accent2) {
            door_life(g, c, p, core, 1.05, end, &pt);
            doors.push(end);
            break;
        }
    }
    antenna(g, c, p, y2 + 0.6 + (rs * 0.34).max(1.6) - 0.2, 2.0, pt.accent);
    let mut keep = vec![(p, rs + 0.6)];
    keep.extend(hatch.map(|q| (q, 1.4)));
    doors.extend(hatch);
    if let Some(&(q, rq)) = pk.get(1) {
        let rr = rq.min(4.0);
        landing_pad(g, c, q, rr, WHITES[1], pt.accent2);
        keep.push((q, rr + 0.3));
    }
    grounds(g, c, rng, &keep, &doors, &pt, 6);
}

// ── popsicle dome ────────────────────────────────────────────────────────────

/// A ball on a single thick stilt, like a lolly: porthole rows round it,
/// an equator stripe, a glass lift tube up the stilt and a lobby dome at
/// its foot. A second, shorter one where the lot has room.
pub fn popsicle_dome(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pt = paint(c, rng);
    let pk = pack_circles(&c.poly, &[12.0, 7.0], 4.0, 3.0);
    let Some(&(p, r)) = pk.first() else { return tiny(g, c, rng, &pt) };
    let h = c.height();
    let mut keep = Vec::new();
    let mut doors = Vec::new();
    let d = lolly(g, c, rng, p, r, h, &pt);
    doors.extend(d);
    keep.push((p, r + 0.5));
    if let Some(&(q, rq)) = pk.get(1) {
        if rq >= 4.5 {
            let pt2 = Paint { accent: pt.accent2, accent2: pt.accent, ..pt };
            doors.extend(lolly(g, c, rng, q, rq, h * 0.62, &pt2));
            keep.push((q, rq + 0.5));
        } else {
            landing_pad(g, c, q, rq.min(4.5), WHITES[1], pt.accent2);
            keep.push((q, rq.min(4.5) + 0.3));
        }
    }
    grounds(g, c, rng, &keep, &doors, &pt, 7);
}

/// One ball on its stilt in a circle of radius `r` reaching about `h`.
/// Returns the lobby door.
fn lolly(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, r: f32, h: f32, pt: &Paint) -> Option<Vec2> {
    let f = &c.frame;
    let fh = c.fh();
    let rs = (r * 0.95).clamp(3.8, 12.0);
    let ry = rs * 0.92;
    let top = h.max(2.0 * ry + 4.0);
    let cy = top - ry;
    let rc = (rs * 0.24).clamp(1.1, 2.8);
    turn(g, f, Matte, p, &[(rc * 1.25, 0.0), (rc, 1.0), (rc, cy - ry * 0.5)], sides_for(rc), pt.wall);
    shell(g, c, p, &ball_profile(rs, ry, cy, 14), 4, sides_for(rs), pt);
    // Rows of portholes above and below the equator, a stripe on it.
    let pr = (0.4 + rs * 0.012).min(0.55);
    let mut rows: Vec<(f32, Vec<f32>)> = Vec::new();
    for j in 0..40 {
        let dy = (j / 2) as f32 * fh + fh * 0.5;
        let y = if j % 2 == 0 { cy + dy } else { cy - dy };
        let s = (y - cy) / ry;
        if s.abs() > 0.82 {
            if j > 2 {
                break;
            }
            continue;
        }
        porthole_row_ball(g, c, rng, p, rs, ry, cy, s.asin(), win(pt, pr), porthole_spacing(rs), &[], RIM);
        rows.push((s.asin(), porthole_angles_ball(rs, s.asin(), win(pt, pr), porthole_spacing(rs), &[])));
    }
    // [r41-homes] (fourth pass) The ball's shell panels, staggered round
    // the porthole rows, and the joints over the crown; rings up the
    // stilt where its precast sections meet.
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    ball_panels(g, c, p, rs, ry, cy, &ball_knots(14), &rows, -1.25, 1.3, 12, pt);
    let mut ys = 3.2;
    while ys < cy - ry * 0.5 - 0.8 {
        shell_seam(g, c, p, rc, ys, cy - ry * 0.5, pt);
        ys += 3.2;
    }
    ellipse_band(g, f, Matte, p, rs, ry, cy, -0.035, 0.035, 0.05, pt.accent);
    let from = g.get(Glow).colors.len();
    ellipse_band(g, f, Glow, p, rs, ry, cy, -0.075, -0.05, 0.08, mul(pt.accent, 1.2));
    mark_glow(g, from, NIGHT_MARK);
    // The lift: a glass tube up the stilt.
    let lift = p + Vec2::new(rc + 0.7, 0.0);
    let ly0 = 2.0;
    let ly1 = cy - ry * 0.75;
    if ly1 > ly0 + 1.0 {
        turn(g, f, Glass, lift, &[(0.55, ly0), (0.55, ly1)], 10, GLASS);
        lift_frame(g, c, lift, 0.55, ly0, ly1);
    }
    // [r41-homes] Rain off the ball runs down the stilt; a service hatch
    // and vents on the ball's top.
    drum_streaks(g, c, p, rc, cy - ry * 0.98, 5.0, pt.wall, &[(0.0, 0.9 / rc)], Lod::Mid);
    g.lod(Lod::Mid, |g| {
        turn(g, f, Metal, p, &[(0.0, cy + ry + 0.25), (0.75, cy + ry + 0.25), (0.75, cy + ry - 0.2)], 10, mul(RIM, 0.9));
    });
    g.lod(Lod::Near, |g| {
        for k in 0..2 {
            let q = p + Vec2::from_angle(0.8 + k as f32 * 2.4) * (rs * 0.22);
            g.part(Matte).cylinder_capped(f.to_world(q.x, q.y), 0.09, 0.09, cy + ry * (1.0 - 0.03) - 0.25, cy + ry + 0.45, 8, false, true, rgba([0.3, 0.31, 0.33]));
        }
    });
    // The lobby: a low dome round the stilt's foot.
    let rl = (rc + 2.4).min(r - 0.3);
    let mut out = None;
    if rl > rc + 1.0 {
        let d = door(g, c, rng, p, rl, 1.1, pt);
        let skip: Vec<(f32, f32)> = d.iter().map(|(s, _)| *s).collect();
        drum_dome(g, c, rng, p, rl, 0.0, 3.2, 1.6, pt, &skip);
        out = d.map(|(_, e)| e);
    }
    if top > 20.0 {
        antenna(g, c, p, cy + ry - 0.2, 3.0, pt.accent2);
    }
    out
}

// ── twin domes ───────────────────────────────────────────────────────────────

/// Two or three domes of different sizes and heights joined by glass tubes.
pub fn twin_domes(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pt = paint(c, rng);
    let pk = pack_circles(&c.poly, &[9.0, 6.5, 5.0], 3.0, 2.6);
    if pk.is_empty() {
        return tiny(g, c, rng, &pt);
    }
    let fh = c.fh();
    let n = low_floors(c);
    let link_y = 1.6;
    let mut doors = Vec::new();
    let mut keep = Vec::new();
    for (i, &(p, r)) in pk.iter().enumerate() {
        let fl = n.saturating_sub(i).max(1);
        let wall = (fl.max(2) - 2) as f32 * fh + 3.2;
        // Tube angles to the first dome (and from it to the others).
        let mut skip: Vec<(f32, f32)> = Vec::new();
        let links: Vec<Vec2> = if i == 0 { pk.iter().skip(1).map(|(q, _)| *q).collect() } else { vec![pk[0].0] };
        for q in &links {
            let d = *q - p;
            skip.push((d.y.atan2(d.x), 1.5 / r));
        }
        let d = if i == 0 || coin(rng, 0.5) { door(g, c, rng, p, r, 1.15, &pt) } else { None };
        if let Some((s, e)) = d {
            skip.push(s);
            doors.push(e);
        }
        let pti = if i % 2 == 1 { Paint { accent: pt.accent2, ..pt } } else { pt };
        drum_dome(g, c, rng, p, r, 0.0, wall, (r * 0.75).max(fh), &pti, &skip);
        keep.push((p, r + 0.6));
    }
    let (p0, r0) = pk[0];
    for &(q, rq) in pk.iter().skip(1) {
        let d = (q - p0).normalize_or(Vec2::X);
        let gap = p0.distance(q) - r0 - rq;
        if gap < 14.0 {
            link_tube(g, c, p0 + d * (r0 - 0.4), q - d * (rq - 0.4), link_y, 0.95, GLASS, WHITES[1]);
            tube_ribs(g, c, p0 + d * r0, q - d * rq, link_y, 0.95);
        }
    }
    if trades(c) {
        emblem_maybe(g, c, rng, doors.first().copied());
    }
    grounds(g, c, rng, &keep, &doors, &pt, 5);
}

// ── dome with pods ───────────────────────────────────────────────────────────

/// A main dome with two to four small pods round it, each joined by a
/// short glass tube.
pub fn dome_pods(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pt = paint(c, rng);
    let pk = pack_circles(&c.poly, &[8.5], 3.5, 0.0);
    let Some(&(p, r0)) = pk.first() else { return tiny(g, c, rng, &pt) };
    let fh = c.fh();
    let n = low_floors(c);
    let rp = (r0 * 0.42).clamp(2.0, 3.6);
    // The main dome may shrink to leave its pods room.
    let mut pods: Vec<(Vec2, f32)> = Vec::new();
    let mut r = r0;
    for _ in 0..3 {
        pods.clear();
        for k in 0..8 {
            let a = k as f32 / 8.0 * TAU + 0.2;
            let q = p + Vec2::from_angle(a) * (r + rp + 1.3);
            if a.sin() < -0.75 {
                continue; // the street side keeps the door
            }
            if circle_fits(c, q, rp, 0.6) && pods.iter().all(|(o, _)| o.distance(q) > 2.0 * rp + 0.6) {
                pods.push((q, rp));
            }
            if pods.len() >= 4 {
                break;
            }
        }
        if pods.len() >= 2 || r < 4.5 {
            break;
        }
        r *= 0.82;
    }
    let mut skip: Vec<(f32, f32)> = pods.iter().map(|(q, _)| ((q.y - p.y).atan2(q.x - p.x), 1.2 / r)).collect();
    let d = door(g, c, rng, p, r, 1.2, &pt);
    if let Some((s, _)) = d {
        skip.push(s);
    }
    let wall = (n.max(2) - 2) as f32 * fh + 3.2;
    let crown = drum_dome(g, c, rng, p, r, 0.0, wall, (r * 0.75).max(fh * 1.1), &pt, &skip);
    antenna(g, c, p, crown - 0.3, 2.2, pt.accent2);
    let mut keep = vec![(p, r + 0.6)];
    for (i, &(q, rr)) in pods.iter().enumerate() {
        let pti = Paint { accent: if i % 2 == 0 { pt.accent2 } else { pt.accent }, ..pt };
        let dir = (q - p).normalize_or(Vec2::X);
        let back = (-dir.y).atan2(-dir.x);
        let pc = drum_dome(g, c, rng, q, rr, 0.0, 2.6, rr * 0.85, &pti, &[(back, 1.1 / rr)]);
        link_tube(g, c, p + dir * (r - 0.35), q - dir * (rr - 0.35), 1.35, 0.75, GLASS, WHITES[1]);
        tube_ribs(g, c, p + dir * r, q - dir * rr, 1.35, 0.75);
        // [r41-homes] A pod's vent through its crown.
        soil_vent(g, c, q, pc - 0.02);
        keep.push((q, rr + 0.5));
    }
    grounds(g, c, rng, &keep, &d.iter().map(|(_, e)| *e).collect::<Vec<_>>(), &pt, 5);
}

// ── capsule tower ────────────────────────────────────────────────────────────

/// A pill-shaped tower: a white shaft with a row of portholes every floor,
/// a stripe every few floors, a rounded top with an antenna or a radar
/// ball, over a glass lobby. A shorter twin joined by a sky tube where the
/// lot is long.
pub fn capsule_tower(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, pad: bool) {
    let pt = paint_slots(c, rng, 0.75);
    let pk = pack_circles(&c.poly, &[13.0, 8.5], 4.0, 3.0);
    let Some(&(p, r)) = pk.first() else { return tiny(g, c, rng, &pt) };
    let h = c.height();
    let mut doors = Vec::new();
    let mut keep = vec![(p, r + 0.5)];
    let (top0, door0) = pill(g, c, rng, p, r, h, &pt, true, pad);
    doors.extend(door0);
    if let Some(&(q, rq)) = pk.get(1) {
        if rq >= 4.5 && h > 15.0 {
            let pt2 = Paint { accent: pt.accent2, accent2: pt.accent, ..pt };
            let (top1, d1) = pill(g, c, rng, q, rq, h * 0.6, &pt2, false, false);
            doors.extend(d1);
            let gap = p.distance(q) - r - rq;
            if gap < 16.0 {
                let fh = c.fh();
                let y = ((top0.min(top1) * 0.55 - 3.2) / fh).floor().max(1.0) * fh + 3.2 + fh * 0.5;
                let d = (q - p).normalize_or(Vec2::X);
                link_tube(g, c, p + d * (r * 0.9 - 0.4), q - d * (rq * 0.9 - 0.4), y, 1.1, GLASS, WHITES[1]);
            }
            keep.push((q, rq + 0.5));
        } else if rq >= 3.5 {
            landing_pad(g, c, q, rq.min(5.5), WHITES[1], pt.accent2);
            if coin(rng, 0.5) {
                hover_car(g, c, q, 0.28, rng.random_range(0.0..TAU), mix(pt.accent, WHITES[0], 0.3));
            }
            keep.push((q, rq.min(5.5) + 0.3));
        }
    }
    emblem_maybe(g, c, rng, doors.first().copied());
    grounds(g, c, rng, &keep, &doors, &pt, 6);
}

/// One pill tower in a circle of radius `r`, about `h` tall. Returns its
/// top and its door.
#[allow(clippy::too_many_arguments)]
fn pill(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, r: f32, h: f32, pt: &Paint, crown: bool, pad: bool) -> (f32, Option<Vec2>) {
    let f = &c.frame;
    let fh = c.fh();
    let lobby = 3.4;
    let rt = r * 0.88;
    let cap = (rt * 0.8).max(3.0);
    let wall_top = (h - cap * 0.35).max(lobby + 2.0 * fh);
    // The glass lobby under a white canopy ring.
    turn(g, f, Glass, p, &[(r * 0.97, 0.0), (r * 0.97, lobby)], sides_for(r), GLASS);
    turn(g, f, Matte, p, &[(rt, lobby - 0.05), (r, lobby), (r, lobby + 0.35), (rt, lobby + 0.4)], sides_for(r), pt.wall);
    let mut prof = vec![(rt, lobby + 0.3), (rt, wall_top)];
    prof.extend(dome_profile(rt, wall_top, cap, 9).into_iter().skip(1));
    shell(g, c, p, &prof, 5, sides_for(rt), pt);
    let pr = (0.42 + rt * 0.01).min(0.55);
    let spacing = porthole_spacing(rt);
    let y0 = lobby + 0.4;
    let mut k = 0usize;
    let ac = if c.land_use == LandUse::Residential { 0.06 + 0.16 * c.wear } else { 0.02 };
    loop {
        let y = y0 + k as f32 * fh + fh.min(3.6) * 0.55;
        if y + pr * 1.3 > wall_top - 0.5 || k > 400 {
            break;
        }
        porthole_row(g, c, rng, p, rt, y, win(pt, pr), spacing, &[], RIM);
        // [r41-homes] Streaks under the windows, AC units hung under some.
        porthole_streaks(g, c, p, rt, y, win(pt, pr), spacing, &[], pt.wall);
        if k > 0 {
            porthole_ac(g, c, p, rt, y, win(pt, pr), spacing, pt.wall, ac);
        }
        // A stripe at every fifth floor line.
        if k % 5 == 4 {
            let yl = y0 + (k + 1) as f32 * fh;
            if yl + 0.35 < wall_top - 0.4 {
                drum_stripe(g, f, Matte, p, rt, yl + 0.02, 0.26, if (k / 5) % 2 == 0 { pt.accent } else { pt.accent2 });
            }
        } else {
            shell_seam(g, c, p, rt, y0 + (k + 1) as f32 * fh, wall_top - 0.5, pt);
        }
        k += 1;
    }
    drum_stripe(g, f, Matte, p, rt, wall_top - 0.38, 0.3, pt.accent);
    night_ring(g, f, p, rt, wall_top - 0.5, 0.08, mul(pt.accent, 1.2));
    if cap > 4.0 {
        porthole_row_ball(g, c, rng, p, rt, cap, wall_top, 0.4, win(pt, pr), spacing * 1.1, &[], RIM);
    }
    // [r41-homes] Long streaks down the shaft from the crown; the cleaners'
    // walk round the springing.
    drum_streaks(g, c, p, rt, wall_top - 0.55, lobby + 0.6, pt.wall, &[], Lod::Mid);
    if wall_top > 20.0 {
        crown_walk(g, c, p, rt, wall_top);
    }
    let top = wall_top + cap;
    let radar = crown && c.tier == nd_sim::Tier::High && rt > 5.0;
    let rb = (rt * 0.16).clamp(1.2, 2.4);
    if pad {
        let item = if radar { 2.9 * rb + 0.4 } else { 3.4 };
        sky_pad(g, c, p, top - 0.4, item + 0.9, rt.min(r), pt);
    } else if radar {
        radar_ball(g, c, p, top - 0.35, rb, WHITES[1], RIM);
    } else {
        antenna(g, c, p, top - 0.3, 3.0, pt.accent2);
    }
    // The door: a pod out of the lobby.
    let mut door_at = None;
    for d in door_dirs() {
        if let Some(e) = entry_pod(g, c, rng, p, r * 0.97, d, 1.3, pt.wall, pt.accent) {
            door_at = Some(e);
            break;
        }
    }
    lobby_life(g, c, p, r, door_at);
    // [r21-detail] The tenant's name on the lobby's canopy ring over the door.
    if let Some(d) = door_at.filter(|_| trades(c)) {
        let a = (d - p).y.atan2((d - p).x);
        collar_sign(g, c, p, r, lobby + 0.175, a, 0.24, mix(pt.accent, [1.0, 1.0, 1.0], 0.5));
    }
    (top, door_at)
}

// ── saucer stack ─────────────────────────────────────────────────────────────

/// Saucers stacked round a white core, two floors apart, each with a rim
/// of portholes and a line of light under it; a dome, a radar ball and an
/// antenna on top, a glass lobby at the foot.
pub fn saucer_stack(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, pad: bool) {
    let pt = paint_slots(c, rng, 0.75);
    let pk = pack_circles(&c.poly, &[15.0, 5.0], 4.5, 3.0);
    let Some(&(p, r)) = pk.first() else { return tiny(g, c, rng, &pt) };
    let f = &c.frame;
    let fh = c.fh();
    let n = floors(c);
    let rc = (r * 0.28).clamp(2.0, 4.5);
    let ac = if c.land_use == LandUse::Residential { 0.06 + 0.16 * c.wear } else { 0.02 };
    let pitch = 2.0 * fh;
    let decks = n.div_ceil(2).max(1);
    let base = fh * 1.3;
    let rim = (fh * 0.72).max(1.9);
    let mut top = base;
    for k in 0..decks.min(200) {
        let y = base + k as f32 * pitch;
        let taper = 1.0 - 0.18 * k as f32 / decks.max(2) as f32;
        let rs = r * if k % 2 == 0 { 1.0 } else { 0.86 } * taper;
        if rs < rc + 1.5 {
            break;
        }
        let y1 = y + 1.0;
        let y2 = y1 + rim;
        turn(g, f, Matte, p, &[(rc, y), (rs * 0.9, y + 0.7), (rs, y1), (rs, y2), (rs * 0.93, y2 + 0.35), (rc, y2 + 0.9)], sides_for(rs), pt.wall);
        let pr = (rim * 0.24).min(0.52);
        porthole_row(g, c, rng, p, rs, y1 + rim * 0.5, win(pt, pr), porthole_spacing(rs), &[], RIM);
        drum_stripe(g, f, Matte, p, rs, y2 - 0.28, 0.22, if k % 2 == 0 { pt.accent } else { pt.accent2 });
        night_ring(g, f, p, rs, y1 + 0.02, 0.09, mul(pt.accent, 1.2));
        // [r41-homes] The deck on each saucer's top: its rail, a few pots
        // and condensers; streaks and AC units on its rim, lights under it.
        porthole_streaks(g, c, p, rs, y1 + rim * 0.5, win(pt, pr), porthole_spacing(rs), &[], pt.wall);
        porthole_ac(g, c, p, rs, y1 + rim * 0.5, win(pt, pr), porthole_spacing(rs), pt.wall, ac * 0.6);
        drum_streaks(g, c, p, rs, y2 - 0.3, y1 + 0.1, pt.wall, &[], Lod::Near);
        // [r41-homes] (fourth pass) Its shell panels: joints up the rim
        // between the windows, wedges over its top and under it.
        let row = porthole_angles(rs, y1 + rim * 0.5, win(pt, pr), porthole_spacing(rs), &[]);
        shell_ribs(g, c, p, rs, y1 + 0.1, y2 - 0.32, &row, &[], &pt);
        let wedges = (sides_for(rs) / 2).max(8);
        cone_joints(g, c, p, rs * 0.93, y2 + 0.35, rc, y2 + 0.9, wedges, true, &pt);
        cone_joints(g, c, p, rc, y, rs * 0.9, y + 0.7, wedges, false, &pt);
        // The doors out from the core onto the deck below the next saucer
        // (or the core's own top): glazed leaves in frames round it.
        let next = if k + 1 < decks.min(200) { base + (k + 1) as f32 * pitch } else { y2 + 0.9 + 2.6 };
        core_doors(g, c, p, rc, y2 + 0.9, next, k as u64);
        downlights(g, c, p, rs * 0.75, y + 0.7 * (0.75 - rc / rs) / (0.9 - rc / rs) - 0.04, 8);
        let deck_y = |rr: f32| y2 + 0.35 + 0.55 * ((rs * 0.93 - rr) / (rs * 0.93 - rc)).clamp(0.0, 1.0);
        let rr = rs * 0.88;
        deck_rail(g, c, p, rr, deck_y(rr));
        g.lod(Lod::Near, |g| {
            let a0 = spot01(c, 0x5A5C, p, k as u64) * TAU;
            for j in 0..3u64 {
                let a = a0 + j as f32 * TAU / 3.0;
                let rq = rs * 0.7;
                let q = p + Vec2::from_angle(a) * rq;
                let yq = deck_y(rq);
                if j == 0 {
                    f.bx_yaw(g, Metal, q.x, yq + 0.33, q.y, Vec3::new(0.86, 0.72, 0.34), mul(c.palette.steel, 0.95 - 0.25 * c.wear), a + FRAC_PI_2);
                } else {
                    crate::props::planter(g, f.to_world(q.x, q.y), yq - 0.03, crate::props::Planter::Tub, 0.38, mul(WHITES[2], 0.8), pt.leaf);
                }
            }
        });
        top = y2 + 0.9;
    }
    let core_top = top + 1.2;
    let mut prof = vec![(rc, 0.0), (rc, core_top)];
    prof.extend(dome_profile(rc, core_top, rc * 0.8, 6).into_iter().skip(1));
    shell(g, c, p, &prof, 7, sides_for(rc), &pt);
    let crown = core_top + rc * 0.8;
    if pad {
        sky_pad(g, c, p, crown - 0.3, 2.9 * (rc * 0.45).clamp(1.0, 2.0) + 1.3, r * 0.8, &pt);
    } else {
        radar_ball(g, c, p, crown - 0.3, (rc * 0.45).clamp(1.0, 2.0), WHITES[1], RIM);
    }
    // The lobby: glass round the foot of the core, a white roof.
    let rl = (rc + 2.6).min(r * 0.9);
    turn(g, f, Glass, p, &[(rl, 0.0), (rl, base - 0.3)], sides_for(rl), GLASS);
    turn(g, f, Matte, p, &[(rl - 0.1, base - 0.35), (rl + 0.25, base - 0.3), (rl + 0.25, base), (rc, base + 0.05)], sides_for(rl), pt.wall);
    let mut doors = Vec::new();
    for d in door_dirs() {
        if let Some(e) = entry_pod(g, c, rng, p, rl, d, 1.2, pt.wall, pt.accent) {
            doors.push(e);
            break;
        }
    }
    lobby_life(g, c, p, rl + 0.25, doors.first().copied());
    // [r21-detail] The tenant's name round the lobby roof's edge over the door.
    if let Some(&d) = doors.first().filter(|_| trades(c)) {
        collar_sign(g, c, p, rl + 0.25, base - 0.15, (d - p).y.atan2((d - p).x), 0.24, mix(pt.accent, [1.0, 1.0, 1.0], 0.5));
    }
    let mut keep = vec![(p, r + 0.5)];
    if let Some(&(q, rq)) = pk.get(1) {
        landing_pad(g, c, q, rq.min(5.0), WHITES[1], pt.accent2);
        keep.push((q, rq.min(5.0) + 0.3));
    }
    emblem_maybe(g, c, rng, doors.first().copied());
    grounds(g, c, rng, &keep, &doors, &pt, 6);
}

/// [r41-homes] (fourth pass) The way out onto a saucer's deck: glazed
/// doors round a core (lot-local `p`, radius `rc`) standing on the deck at
/// `y0` with `y1` clear over it (none under 2.4 m): about one every 2.4 m
/// round, each on a flat of the core's facets, a dark or lit pane in a
/// frame with its head and a mid rail (`Lod::Mid`, 12 triangles a door).
fn core_doors(g: &mut Geometry, c: &Ctx, p: Vec2, rc: f32, y0: f32, y1: f32, salt: u64) {
    let h = (y1 - y0 - 0.35).min(2.3);
    if h < 2.0 || rc < 1.5 {
        return;
    }
    let f = &c.frame;
    let n = ((TAU * rc / 2.4).floor() as usize).clamp(3, 16);
    let a0 = spot01(c, 0xC0DE, p, salt) * TAU;
    let frame = mul(RIM, 0.7);
    let lit = c.lit_chance();
    // [r41-homes] (fifth pass) The doors' spots, then the lit panes in the
    // base mesh (a lit opening shows from any distance) and the dark glass
    // and frames in `Lod::Mid`.
    let doors: Vec<(super::Face, f32, bool)> = (0..n)
        .filter_map(|i| {
            let od = on_drum(p, rc, a0 + i as f32 / n as f32 * TAU);
            let w = (od.room * 2.0 - 0.12).min(1.4);
            (w >= 0.7).then(|| (super::Face::new(od.at - od.along * (w * 0.5), od.at + od.along * (w * 0.5), od.out), w, spot01(c, 0xC0DF, od.at, salt) < lit * 0.6))
        })
        .collect();
    for (face, w, on) in &doors {
        if *on {
            let from = g.get(Glow).colors.len();
            face.decal(g, f, Glow, 0.0, y0 + h * 0.5, 0.012, w - 0.1, h - 0.1, mul(c.palette.window_warm, 0.8));
            mark_glow(g, from, NIGHT_MARK);
        }
    }
    g.lod(Lod::Mid, |g| {
        for (face, w, on) in &doors {
            let w = *w;
            if !on {
                face.decal(g, f, Glass, 0.0, y0 + h * 0.5, 0.012, w - 0.1, h - 0.1, c.palette.glass_dark);
            }
            face.decal(g, f, Matte, 0.0, y0 + h - 0.04, 0.016, w, 0.08, frame);
            face.decal(g, f, Matte, -w * 0.5 + 0.04, y0 + h * 0.5, 0.016, 0.08, h, frame);
            face.decal(g, f, Matte, w * 0.5 - 0.04, y0 + h * 0.5, 0.016, 0.08, h, frame);
            face.decal(g, f, Matte, 0.0, y0 + 1.0, 0.017, w - 0.1, 0.06, frame);
        }
    });
}

// ── stilt tower ──────────────────────────────────────────────────────────────

/// A tall slender stilt with a big domed pod at the top holding the upper
/// floors, a saucer half way up on taller ones, glass lifts alongside and a
/// lobby dome at the foot.
pub fn stilt_tower(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, pad: bool) {
    let pt = paint_slots(c, rng, 0.75);
    let pk = pack_circles(&c.poly, &[15.0, 5.0], 4.5, 3.0);
    let Some(&(p, r)) = pk.first() else { return tiny(g, c, rng, &pt) };
    let f = &c.frame;
    let fh = c.fh();
    let n = floors(c);
    let h = c.height();
    let rp = (r * 0.95).clamp(4.5, 15.0);
    let pf = (n / 5).clamp(2, 4);
    let wall = pf as f32 * fh;
    let dome_h = rp * 0.32;
    let top = h.max(wall + 2.0 + dome_h + 16.0);
    let yb = top - wall - 2.0 - dome_h;
    let rc = (rp * 0.2).clamp(1.5, 3.0);
    turn(g, f, Matte, p, &[(rc * 1.3, 0.0), (rc, 1.5), (rc, yb + 1.0)], sides_for(rc), pt.wall);
    let mut prof = vec![(rc, yb), (rp * 0.85, yb + 1.2), (rp, yb + 2.0), (rp, yb + 2.0 + wall)];
    prof.extend(dome_profile(rp, yb + 2.0 + wall, dome_h, 8).into_iter().skip(1));
    shell(g, c, p, &prof, 4, sides_for(rp), &pt);
    let pr = (0.42 + rp * 0.01).min(0.55);
    let ac = if c.land_use == LandUse::Residential { 0.06 + 0.16 * c.wear } else { 0.02 };
    let mut first_row = None;
    for k in 0..pf {
        let y = yb + 2.0 + k as f32 * fh + fh.min(3.6) * 0.55;
        if y + pr * 1.3 > yb + 2.0 + wall - 0.5 {
            break;
        }
        porthole_row(g, c, rng, p, rp, y, win(pt, pr), porthole_spacing(rp), &[], RIM);
        porthole_streaks(g, c, p, rp, y, win(pt, pr), porthole_spacing(rp), &[], pt.wall);
        porthole_ac(g, c, p, rp, y, win(pt, pr), porthole_spacing(rp), pt.wall, ac);
        first_row.get_or_insert_with(|| porthole_angles(rp, y, win(pt, pr), porthole_spacing(rp), &[]));
        if k > 0 {
            shell_seam(g, c, p, rp, yb + 2.0 + k as f32 * fh, yb + 2.0 + wall - 0.6, &pt);
        }
    }
    // [r41-homes] (fourth pass) The pod bolted up from panels: joints up
    // its drum between the windows, wedges under it, staggered panels over
    // its dome round the porthole row and meridians to the crown; rings up
    // the stilt where its sections meet; and the legs.
    if let Some(row) = &first_row {
        shell_ribs(g, c, p, rp, yb + 2.1, yb + 2.0 + wall - 0.45, row, &[], &pt);
    }
    cone_joints(g, c, p, rc, yb, rp * 0.85, yb + 1.2, (sides_for(rp) / 2).max(8), false, &pt);
    let dome_win = win(&pt, pr * 0.9);
    let dome_row = vec![(0.45, porthole_angles_ball(rp, 0.45, dome_win, porthole_spacing(rp) * 1.2, &[]))];
    ball_panels(g, c, p, rp, dome_h, yb + 2.0 + wall, &dome_knots(8), &dome_row, 0.02, 1.25, 16, &pt);
    let mut ys = 4.0;
    while ys < yb - 0.8 {
        shell_seam(g, c, p, rc, ys, yb, &pt);
        ys += 3.6;
    }
    let rl_legs = (rc + 3.2).min(r - 0.3);
    let mid_saucer = (yb > 40.0).then(|| ((yb * 0.55 / fh).floor() * fh, rp * 0.62));
    let legs = stilt_legs(g, c, p, rc, rp, yb, mid_saucer, rl_legs.max(rc) + 1.1, &pt);
    // [r41-homes] The pod: streaks down its drum, lights under it, the
    // cleaners' walk round its springing; rain off it down the stilt.
    drum_streaks(g, c, p, rp, yb + 2.0 + wall - 0.55, yb + 2.1, pt.wall, &[], Lod::Mid);
    downlights(g, c, p, rp * 0.6, yb + 1.2 * ((rp * 0.6 - rc) / (rp * 0.85 - rc)).clamp(0.0, 1.0) - 0.04, 10);
    crown_walk(g, c, p, rp, yb + 2.0 + wall);
    drum_streaks(g, c, p, rc, yb - 0.1, 4.0, pt.wall, &[(0.0, 0.9 / rc), (PI, 0.9 / rc)], Lod::Mid);
    drum_stripe(g, f, Matte, p, rp, yb + 2.0 + wall - 0.38, 0.3, pt.accent);
    night_ring(g, f, p, rp, yb + 2.02, 0.09, mul(pt.accent, 1.2));
    porthole_row_ball(g, c, rng, p, rp, dome_h, yb + 2.0 + wall, 0.45, win(pt, pr * 0.9), porthole_spacing(rp) * 1.2, &[], RIM);
    // A saucer half way up a tall one.
    if let Some((ys, rs)) = mid_saucer {
        let rim = (fh * 0.72).max(1.9);
        turn(g, f, Matte, p, &[(rc, ys), (rs * 0.9, ys + 0.7), (rs, ys + 1.0), (rs, ys + 1.0 + rim), (rs * 0.92, ys + 1.35 + rim), (rc, ys + 1.9 + rim)], sides_for(rs), pt.wall);
        porthole_row(g, c, rng, p, rs, ys + 1.0 + rim * 0.5, win(&pt, (rim * 0.24).min(0.5)), porthole_spacing(rs), &[], RIM);
        drum_stripe(g, f, Matte, p, rs, ys + 1.0 + rim - 0.28, 0.22, pt.accent2);
        night_ring(g, f, p, rs, ys + 1.02, 0.09, mul(pt.accent2, 1.2));
        // [r41-homes] Its deck's rail.
        let rr = rs * 0.86;
        deck_rail(g, c, p, rr, ys + 1.35 + rim + (rs * 0.92 - rr) / (rs * 0.92 - rc) * 0.55);
    }
    // Glass lifts up the stilt.
    for s in [1.0f32, -1.0] {
        let q = p + Vec2::new(s * (rc + 0.65), 0.0);
        turn(g, f, Glass, q, &[(0.5, 3.0), (0.5, yb + 0.6)], 10, GLASS);
        lift_frame(g, c, q, 0.5, 3.0, yb + 0.6);
    }
    let crown = yb + 2.0 + wall + dome_h;
    if pad {
        sky_pad(g, c, p, crown - 0.3, 7.2, rp, &pt);
    } else {
        antenna(g, c, p, crown - 0.3, 6.0, pt.accent2);
    }
    if rp > 7.0 && !pad {
        dish_on_post(g, c, p + Vec2::new(rp * 0.45, 0.0), yb + 2.0 + wall + dome_h * 0.55, 1.3, 0.7, 0.4, WHITES[1]);
    }
    // The lobby dome at the foot.
    let rl = (rc + 3.2).min(r - 0.3);
    let mut doors = Vec::new();
    if rl > rc + 1.2 {
        let d = door(g, c, rng, p, rl, 1.15, &pt);
        let skip: Vec<(f32, f32)> = d.iter().map(|(s, _)| *s).collect();
        drum_dome(g, c, rng, p, rl, 0.0, 3.3, 1.8, &pt, &skip);
        doors.extend(d.map(|(_, e)| e));
    }
    let mut keep = vec![(p, rl.max(rc) + 1.0)];
    keep.extend(legs.iter().map(|q| (*q, 1.0)));
    if let Some(&(q, rq)) = pk.get(1) {
        landing_pad(g, c, q, rq.min(5.0), WHITES[1], pt.accent2);
        keep.push((q, rq.min(5.0) + 0.3));
    }
    emblem_maybe(g, c, rng, doors.first().copied());
    grounds(g, c, rng, &keep, &doors, &pt, 7);
}

/// [r41-homes] (fourth pass) A stilt tower's legs: four raking tubes from
/// footings on the lawn `foot_r` out from the stilt (lot-local `p`, radius
/// `rc`) up to the pod's underside (sloping from `rc` at `yb` to `0.85 rp`
/// 1.2 m higher), or to a tall one's saucer half way up (`saucer`: its
/// base height and radius; its underside slopes from `rc` to `0.9 rs` 0.7
/// m up), half way between the lifts, braced to the stilt by a ring of
/// ties a third of the way up. The tubes and footings are base mesh (they
/// make the silhouette); the collars and ties `Lod::Mid`. None unless all
/// four feet stand on the lot. Returns the feet.
#[allow(clippy::too_many_arguments)]
fn stilt_legs(g: &mut Geometry, c: &Ctx, p: Vec2, rc: f32, rp: f32, yb: f32, saucer: Option<(f32, f32)>, foot_r: f32, pt: &Paint) -> Vec<Vec2> {
    let f = &c.frame;
    let dirs: Vec<Vec2> = (0..4).map(|k| Vec2::from_angle(FRAC_PI_2 * k as f32 + PI / 4.0)).collect();
    if yb < 12.0 || !dirs.iter().all(|d| c.inside_local(p + *d * (foot_r + 0.8))) {
        return Vec::new();
    }
    let (rt, yt) = match saucer {
        Some((ys, rs)) => {
            let rt = (rs * 0.7).max(rc + 1.0);
            (rt, ys + 0.7 * ((rt - rc) / (rs * 0.9 - rc).max(0.1)).clamp(0.0, 1.0))
        }
        None => {
            let rt = (rp * 0.55).max(rc + 1.0).min(rp * 0.8);
            (rt, yb + 1.2 * ((rt - rc) / (rp * 0.85 - rc).max(0.1)).clamp(0.0, 1.0))
        }
    };
    let tr = (rp * 0.03).clamp(0.22, 0.4);
    let col = mix(pt.wall, RIM, 0.35);
    let yr = yt * 0.33;
    let mut feet = Vec::new();
    for d in &dirs {
        let (fq, tq) = (p + *d * foot_r, p + *d * rt);
        let (a, b) = (f.at2(fq, 0.0), f.at2(tq, yt + 0.2));
        g.part(Matte).tube(a, b, tr, 8, rgba(col));
        f.bx(g, Concrete, fq.x, 0.2, fq.y, Vec3::new(tr * 4.0, 0.4, tr * 4.0), mix(c.palette.paving, [0.4, 0.38, 0.35], 0.3 + 0.3 * c.wear));
        let at = |y: f32| a + (b - a) * (y / (yt + 0.2));
        g.lod(Lod::Mid, |g| {
            // A collar at the foot and the head, and the tie to the stilt.
            g.part(Metal).tube(at(0.35), at(0.95), tr * 1.25, 8, rgba(mul(RIM, 0.8)));
            g.part(Metal).tube(at(yt - 0.6), at(yt + 0.1), tr * 1.2, 8, rgba(mul(RIM, 0.8)));
            g.part(Metal).beam(at(yr), f.at2(p + *d * (rc + 0.02), yr), tr * 0.6, rgba(mul(col, 0.9)));
        });
        feet.push(fq);
    }
    g.lod(Lod::Mid, |g| drum_stripe(g, f, Matte, p, rc, yr - 0.3, 0.6, mul(pt.wall, 0.9)));
    feet
}

// ── dome hall ────────────────────────────────────────────────────────────────

/// A big shallow dome over a glass drum: a hall, a market, a mall. Lit
/// shop windows round the glass, portholes round the dome and a glass
/// oculus at its crown, a curved glass canopy over the way in, a landing
/// pad on the lawn.
pub fn dome_hall(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pt = paint(c, rng);
    let pk = pack_circles(&c.poly, &[22.0, 6.0, 4.5], 5.0, 3.0);
    let Some(&(p, r)) = pk.first() else { return tiny(g, c, rng, &pt) };
    let f = &c.frame;
    let fh = c.fh();
    let n = floors(c);
    // The dome holds the top floor; a small hall's dome is a full half
    // ball, a great hall's a shallow one.
    let wall = n.saturating_sub(1).max(1) as f32 * fh + 0.9;
    let dome_h = r * (0.75 - 0.025 * (r - 6.0).clamp(0.0, 13.0));
    let glass_top = wall - 0.9;
    let s = sides_for(r);
    turn(g, f, Glass, p, &[(r, 0.0), (r, glass_top)], s, GLASS);
    // The white shell: a band over the glass, then the dome to the oculus.
    let full = dome_profile(r, wall, dome_h, 10);
    let mut prof = vec![(r * 0.985, glass_top - 0.05), (r, glass_top), (r, wall)];
    prof.extend(full[1..8].iter().copied());
    turn(g, f, Matte, p, &prof, s, pt.wall);
    if coin(rng, 0.5) {
        turn(g, f, Glass, p, &full[7..], s, GLASS);
    } else {
        turn(g, f, Matte, p, &full[7..], s, pt.cap);
    }
    // White floor bands across the glass, and lit shopfronts.
    let lit = c.lit_chance();
    for k in 0..n.saturating_sub(1).clamp(1, 60) {
        let y = k as f32 * fh;
        if k > 0 {
            turn(g, f, Matte, p, &[(r + 0.04, y - 0.25), (r + 0.04, y + 0.15)], s, pt.wall);
        }
        let segs = ((TAU * r / 4.0) as usize).clamp(6, 32);
        for i in 0..segs {
            if !coin(rng, lit) {
                continue;
            }
            let a0 = i as f32 / segs as f32 * TAU + 0.04;
            let a1 = (i + 1) as f32 / segs as f32 * TAU - 0.04;
            let col = mul(pick(rng, &c.style.window_colors), rng.random_range(0.55..0.95));
            let ax = Axis::vertical(f, p, 0.0);
            window_light(g, c, |g| revolve(g.part(Glow), &ax, &[(r + 0.12, y + 0.5), (r + 0.12, y + fh * 0.7)], 3, Some((a0, a1)), rgba(col)));
        }
    }
    drum_stripe(g, f, Matte, p, r, wall - 0.4, 0.3, pt.accent);
    night_ring(g, f, p, r, wall - 0.52, 0.09, mul(pt.accent, 1.2));
    porthole_row_ball(g, c, rng, p, r, dome_h, wall, 0.3, win(&pt, 0.55), porthole_spacing(r), &[], RIM);
    // The way in: a glass vault out to the street.
    let mut doors = Vec::new();
    let mut vault = None;
    for d in door_dirs() {
        let a = p + d * (r - 0.6);
        let b = p + d * (r + 5.5);
        let side = Vec2::new(-d.y, d.x) * 2.6;
        if [b + d * 0.6, b + side, b - side].iter().all(|q| c.inside_local(*q) && distance_to_boundary(*q, &c.lot_poly) > 0.4) {
            glass_vault(g, c, a, b, 1.9, 2.3, GLASS, WHITES[1]);
            doors.push(b);
            vault = Some(d.y.atan2(d.x));
            break;
        }
    }
    // Striped awnings round the ground floor's shopfronts.
    if trades(c) && coin(rng, 0.75) {
        let y = fh.min(4.2) - 0.25;
        let segs = ((TAU * r / 1.6) as usize).clamp(12, 72);
        let ax = Axis::vertical(f, p, 0.0);
        for i in 0..segs {
            let a0 = i as f32 / segs as f32 * TAU;
            let a1 = (i + 1) as f32 / segs as f32 * TAU;
            if let Some(v) = vault {
                let m = ((a0 + a1) * 0.5 - v).rem_euclid(TAU);
                if m.min(TAU - m) < 3.2 / r {
                    continue;
                }
            }
            let col = if i % 2 == 0 { WHITES[1] } else { pt.accent };
            revolve(g.part(Matte), &ax, &[(r + 1.5, y - 0.65), (r + 0.06, y)], 2, Some((a0, a1)), rgba(col));
        }
    }
    let mut keep = vec![(p, r + 0.5)];
    for &(q, rq) in pk.iter().skip(1).take(1) {
        landing_pad(g, c, q, rq.min(5.5), WHITES[1], pt.accent2);
        if coin(rng, 0.6) {
            hover_car(g, c, q, 0.28, rng.random_range(0.0..TAU), mix(pt.accent2, WHITES[0], 0.25));
        }
        keep.push((q, rq.min(5.5) + 0.3));
    }
    emblem_maybe(g, c, rng, doors.first().copied());
    grounds(g, c, rng, &keep, &doors, &pt, 8);
}

// ── dome campus ──────────────────────────────────────────────────────────────

/// A round office drum with a ribbon of glass every floor, a shallow dome
/// roof with a radar ball and a dish, a lab dome joined by a tube, and a
/// dish or a landing pad on the lawn.
pub fn dome_campus(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let pt = paint(c, rng);
    let pk = pack_circles(&c.poly, &[16.0, 7.0, 4.5], 4.5, 3.0);
    let Some(&(p, r)) = pk.first() else { return tiny(g, c, rng, &pt) };
    let f = &c.frame;
    let fh = c.fh();
    let n = floors(c);
    let h = n as f32 * fh + 0.6;
    let s = sides_for(r);
    let roof = (r * 0.25).max(1.5);
    let mut prof = vec![(r, 0.0), (r, h)];
    prof.extend(dome_profile(r, h, roof, 6).into_iter().skip(1));
    shell(g, c, p, &prof, 4, s, &pt);
    // A ribbon of glass each floor, lit in stretches.
    let lit = c.lit_chance();
    let ax = Axis::vertical(f, p, 0.0);
    let ribbon = fh * 0.4;
    let segs = ((TAU * r / 3.5) as usize).clamp(6, 28);
    let mut skip_door: Option<(f32, f32)> = None;
    let mut doors = Vec::new();
    for d in door_dirs() {
        if let Some(e) = entry_pod(g, c, rng, p, r, d, 1.3, pt.wall, pt.accent) {
            skip_door = Some((d.y.atan2(d.x), 2.0 / r));
            doors.push(e);
            break;
        }
    }
    for k in 0..n.min(400) {
        let y = k as f32 * fh + fh * 0.32;
        turn(g, f, Glass, p, &[(r + 0.03, y), (r + 0.03, y + ribbon)], s, GLASS);
        for i in 0..segs {
            if !coin(rng, lit) {
                continue;
            }
            let a0 = i as f32 / segs as f32 * TAU + 0.03;
            let a1 = (i + 1) as f32 / segs as f32 * TAU - 0.03;
            if k == 0 {
                if let Some((sa, gap)) = skip_door {
                    let mid = (a0 + a1) * 0.5;
                    let dd = (mid - sa).rem_euclid(TAU);
                    if dd.min(TAU - dd) < gap {
                        continue;
                    }
                }
            }
            let col = mul(pick(rng, &c.style.window_colors), rng.random_range(0.55..0.95));
            window_light(g, c, |g| revolve(g.part(Glow), &ax, &[(r + 0.13, y + 0.06), (r + 0.13, y + ribbon - 0.06)], 2, Some((a0, a1)), rgba(col)));
        }
    }
    drum_stripe(g, f, Matte, p, r, h - 0.42, 0.3, pt.accent);
    // [r21-detail] The campus's name round the top stripe, over its door.
    if trades(c) {
        let a = skip_door.map(|d| d.0).unwrap_or(-FRAC_PI_2);
        collar_sign(g, c, p, r + 0.05, h - 0.27, a, 0.24, mix(pt.accent, [1.0, 1.0, 1.0], 0.5));
    }
    night_ring(g, f, p, r, h - 0.54, 0.08, mul(pt.accent, 1.2));
    let crown = h + roof;
    radar_ball(g, c, p, crown - 0.25, (r * 0.17).clamp(1.3, 3.0), WHITES[1], RIM);
    if r > 6.0 {
        dish_on_post(g, c, p + Vec2::new(-r * 0.5, r * 0.2), h + roof * 0.5, (r * 0.12).clamp(0.9, 1.8), 0.8, -2.2, WHITES[1]);
    }
    let mut keep = vec![(p, r + 0.6)];
    if let Some(&(q, rq)) = pk.get(1) {
        let rr = rq.min(6.5);
        let pt2 = Paint { accent: pt.accent2, ..pt };
        let dir = (q - p).normalize_or(Vec2::X);
        let back = (-dir.y).atan2(-dir.x);
        drum_dome(g, c, rng, q, rr, 0.0, 3.2 + (n.min(2) as f32 - 1.0) * fh, rr * 0.8, &pt2, &[(back, 1.4 / rr)]);
        if p.distance(q) - r - rr < 14.0 {
            link_tube(g, c, p + dir * (r - 0.4), q - dir * (rr - 0.4), 1.6, 1.0, GLASS, WHITES[1]);
        }
        keep.push((q, rr + 0.5));
    }
    if let Some(&(q, rq)) = pk.get(2) {
        if coin(rng, 0.5) {
            dish_on_post(g, c, q, 0.0, rq.min(3.0), 0.75, rng.random_range(0.0..TAU), WHITES[1]);
        } else {
            landing_pad(g, c, q, rq.min(4.5), WHITES[1], pt.accent2);
        }
        keep.push((q, rq.min(4.5) + 0.3));
    }
    emblem_maybe(g, c, rng, doors.first().copied());
    grounds(g, c, rng, &keep, &doors, &pt, 7);
}

/// [r21-detail] Fictional names for the capsule district's shops and offices.
const CAPSULE_NAMES: [&str; 14] = ["ORBIT", "NOVA", "LUNA BAR", "ZENITH", "ATOMIC", "COMET", "PULSAR", "ASTRO", "VEGA", "SATURNA", "STARDUST", "MOONBASE", "IONIC", "ROCKET"];

fn capsule_name(seed: u64) -> &'static str {
    CAPSULE_NAMES[(crate::hash::hash2(seed, 0xCA95) % CAPSULE_NAMES.len() as u64) as usize]
}

/// One line of lit letters (Glow; the caller marks them) at most `w` wide
/// and `h` tall, centred at `centre`, read along `right`, facing `normal`.
#[allow(clippy::too_many_arguments)]
fn letters(g: &mut Geometry, centre: Vec3, right: Vec3, normal: Vec3, w: f32, h: f32, text: &str, col: [f32; 3]) {
    use crate::logo::{emit, text_prims, text_w, Ink, Paint, Place, Tess, Type};
    let ty = Type { slant: 0.0, weight: 0.16, underline: false };
    let th = (w / text_w(text, 1.0, ty).max(0.01)).min(h);
    let tw = text_w(text, th, ty);
    let (prims, _) = text_prims(text, -tw * 0.5, -th * 0.5, th, ty, Ink::Brand);
    let mut t = Tess::default();
    t.add(&prims);
    let paint = Paint { brand: col, deep: col, accent: col, light: col, dark: col };
    emit(g.part(Glow), &t, &Place { centre, right, up: Vec3::Y, normal, lift: 0.002 }, &paint, 1.0);
}

/// [r21-detail] A sign bent round a drum (lot-local centre `p`, outer
/// radius `r`): the business's name in raised lit letters `h` tall at height
/// `y`, centred on lot-local angle `a`, each letter set square to the drum
/// where it stands, 4 cm off it. Lit like the signs (neon mark).
#[allow(clippy::too_many_arguments)]
fn collar_sign(g: &mut Geometry, c: &Ctx, p: Vec2, r: f32, y: f32, a: f32, h: f32, col: [f32; 3]) {
    use crate::logo::{text_w, Type};
    let f = &c.frame;
    let text = capsule_name(c.seed);
    let ty = Type { slant: 0.0, weight: 0.16, underline: false };
    let rr = r + 0.04;
    // At most a quarter of the way round.
    let h = h.min(std::f32::consts::FRAC_PI_2 * rr / text_w(text, 1.0, ty).max(0.01));
    let tw = text_w(text, h, ty);
    let out = |ang: f32| f.dir3(Vec2::from_angle(ang));
    // Which way along the arc reads left to right from outside.
    let right_at = |ang: f32| (-out(ang)).cross(Vec3::Y);
    let tan = f.dir3(Vec2::new(-a.sin(), a.cos()));
    let sgn = if tan.dot(right_at(a)) >= 0.0 { 1.0 } else { -1.0 };
    let from = g.get(Glow).colors.len();
    let k = h / crate::logo_font::GLYPH_H;
    let mut x = -tw * 0.5;
    for ch in text.chars() {
        if ch == ' ' {
            x += crate::logo_font::SPACE * k;
            continue;
        }
        let cw = crate::logo_font::GLYPH_W * k;
        let ang = a + sgn * (x + cw * 0.5) / rr;
        let centre = f.at2(p + Vec2::from_angle(ang) * rr, y);
        letters(g, centre, right_at(ang).normalize_or_zero(), out(ang), cw * 1.05, h, &ch.to_string(), col);
        x += crate::logo_font::ADVANCE * k;
    }
    mark_glow(g, from, NEON_MARK);
}
