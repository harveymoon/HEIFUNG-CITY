//! [r41-shops] The downtown kit: what a real office or residence tower has
//! that a glass extrusion does not. A curtain wall's frame with depth
//! (mullions standing proud, a transom at every slab edge, a post at each
//! corner) and its grit (blinds drawn to different heights, a replacement
//! pane of another tint); the window-cleaning gantry on its rails (BMU) and
//! the davits round a tower roof; a lobby at the foot (a stone surround,
//! double-height glass, a revolving door, a canopy with its downlights,
//! the house number, planters).
//!
//! Every new pick is a hash of the building's seed and the place, never a
//! draw from the style's stream, so a style that adds this kit keeps every
//! other thing it drew where it was. Bands (`docs/rendering_detail.md`):
//! the frame reads from a few blocks (`Lod::Mid`), blinds, panes and the
//! lobby's small parts are street grain (`Lod::Near`); the lobby's mass,
//! canopy and lit glass stay in the base mesh.

use super::parts::*;
use super::{Ctx, Face};
use crate::depth::PANE;
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};

/// A 0..1 pick from the building's seed and a place.
pub(crate) fn pick01(c: &Ctx, a: u64, b: u64) -> f32 {
    nd_sim::hash::mix2_01(nd_sim::hash::mix(c.seed, a), b)
}

/// Salt for a face: its middle, so two faces of one building differ.
fn face_salt(face: &Face, y0: f32) -> u64 {
    let m = face.mid();
    ((m.x * 8.0) as i32 as u32 as u64) << 32 ^ ((m.y * 8.0) as i32 as u32 as u64) ^ ((y0 * 4.0) as i32 as u64) << 48
}

/// Blind colors: off-white, gray, beige, a dark roller.
const BLINDS: [[f32; 3]; 4] = [[0.78, 0.77, 0.72], [0.55, 0.56, 0.57], [0.70, 0.64, 0.52], [0.22, 0.22, 0.24]];

/// A curtain wall's frame on one face of a glass mass from `y0`, `floors`
/// storeys of `fh`: mullions every `module` metres standing 14 cm proud
/// with a post at the face's far corner (mid), a transom at every slab edge
/// and one at the head of the vision glass (mid); behind the glass, blinds
/// drawn to different heights in a share of the bays and now and then a
/// replacement pane of another tint (near). `col` is the frame's finish.
#[allow(clippy::too_many_arguments)]
pub(crate) fn curtain_grid(g: &mut Geometry, c: &Ctx, face: &Face, y0: f32, floors: i32, fh: f32, module: f32, col: [f32; 3]) {
    let f = &c.frame;
    if face.len < 1.5 || floors < 1 || c.reach_out(face) < -0.25 {
        return;
    }
    let h = floors as f32 * fh;
    let n = ((face.len / module).round() as i32).max(1);
    let m = face.len / n as f32;
    // Frames are set 1 cm into the wall: no face of theirs lies in its plane.
    let salt = face_salt(face, y0);
    let cap = mul(col, 0.8);
    g.lod(Lod::Mid, |g| {
        for i in 1..n {
            let t = -face.len * 0.5 + i as f32 * m;
            face.bx(g, f, Metal, t, y0 + h * 0.5, 0.06, Vec3::new(0.07, h, 0.14), col);
        }
        // One corner post per face, on its far corner (wrapping it, so no
        // side of it lies in the next face's plane): each corner gets one.
        face.bx(g, f, Metal, face.len * 0.5, y0 + h * 0.5, 0.07, Vec3::new(0.18, h, 0.18), cap);
        for k in 1..=floors {
            let y = y0 + k as f32 * fh;
            face.bx(g, f, Metal, 0.0, y - 0.04, 0.045, Vec3::new(face.len - 0.02, 0.1, 0.11), cap);
        }
    });
    g.lod(Lod::Near, |g| {
        for k in 0..floors {
            let yb = y0 + k as f32 * fh;
            // The vision glass: above the spandrel (0.6 m) to a little under
            // the slab over it.
            let (lo, hi) = (yb + 0.62, yb + fh - 0.12);
            for i in 0..n {
                let t = -face.len * 0.5 + (i as f32 + 0.5) * m;
                let r = pick01(c, salt ^ 0xB11D, (k as u64) << 16 | i as u64);
                // A floor is one tenant: its blinds are one kind and drawn
                // to much the same height, and only some floors draw them.
                let row = pick01(c, salt ^ 0xB12D, k as u64);
                if row < 0.45 && r < 0.6 {
                    // Seen through the glass, a blind is a shade of the
                    // glass (drawn as glass: smooth, not a painted panel).
                    let drop = (0.25 + 0.6 * row / 0.45 + 0.1 * (r / 0.6)).min(0.95) * (hi - lo);
                    let blind = mix(BLINDS[(row * 17.0) as usize % BLINDS.len()], [0.30, 0.33, 0.36], 0.45);
                    face.decal(g, f, Glass, t, hi - drop * 0.5, 0.042, m - 0.12, drop, mul(blind, 0.9 - 0.25 * c.wear));
                } else if r > 0.985 {
                    // A replacement pane: a shade off its neighbours.
                    let tint = if r > 0.993 { [0.10, 0.16, 0.15] } else { [0.20, 0.19, 0.17] };
                    face.decal(g, f, Glass, t, (lo + hi) * 0.5, 0.044, m - 0.1, hi - lo, tint);
                }
            }
        }
        // Weathering: dirt runs down from each transom at the corners
        // and under the coping (the rain's own paths).
        let streaks = ((1.0 + 3.0 * c.wear) * face.len / 10.0).ceil() as i32;
        for s in 0..streaks.min(5) {
            let t = (pick01(c, salt ^ 0x57EA, s as u64) - 0.5) * (face.len - 0.6);
            let len = (0.25 + 0.6 * pick01(c, salt ^ 0x57EB, s as u64)) * h;
            face.decal(g, f, Matte, t, y0 + h - len * 0.5, 0.0205, 0.18, len, mix([0.24, 0.23, 0.21], col, 0.3));
        }
    });
}

/// Window-cleaning gear on a flat tower roof `poly` (lot-local, a
/// rectangle's corners or any outline) at `y`: a track round the roof just
/// in from its edge on sleepers, a gantry on it with its mast and jib
/// reaching out over the edge and the cradle parked on the roof under it
/// (mid; the cradle's rails and the track's sleepers near). On a roof too
/// small for a gantry, davit sockets at the corners. `col` is its paint.
pub(crate) fn bmu(g: &mut Geometry, c: &Ctx, poly: &[Vec2], y: f32, col: [f32; 3]) {
    let f = &c.frame;
    let (lo, hi) = bounds(poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    if w < 6.0 || d < 6.0 {
        g.lod(Lod::Near, |g| {
            for p in poly {
                let q = toward(*p, poly_center(poly), 0.6);
                f.bx(g, Metal, q.x, y + 0.6, q.y, Vec3::new(0.12, 1.2, 0.12), col);
            }
        });
        return;
    }
    let inset = 1.1;
    let ring = [Vec2::new(lo.x + inset, lo.y + inset), Vec2::new(hi.x - inset, lo.y + inset), Vec2::new(hi.x - inset, hi.y - inset), Vec2::new(lo.x + inset, hi.y - inset)];
    // Only on a roof that holds the whole track (a slanted or cut roof
    // gets none rather than a rail out in the air).
    if !ring.iter().all(|p| c.inside_local(*p) && nd_sim::zoning::point_in_polygon(*p, poly) && distance_to_boundary(*p, poly) > 0.6) {
        return;
    }
    let rail = mul(col, 0.55);
    g.lod(Lod::Mid, |g| {
        for i in 0..4 {
            let (a, b) = (ring[i], ring[(i + 1) % 4]);
            let m = (a + b) * 0.5;
            let dv = b - a;
            f.bx_yaw(g, Metal, m.x, y + 0.12, m.y, Vec3::new(dv.length() + 0.12, 0.12, 0.12), rail, dv.y.atan2(dv.x));
        }
    });
    g.lod(Lod::Near, |g| {
        for i in 0..4 {
            let (a, b) = (ring[i], ring[(i + 1) % 4]);
            let n = (a.distance(b) / 1.5).floor() as i32;
            let dv = (b - a).normalize_or_zero();
            for k in 0..=n {
                let p = a.lerp(b, k as f32 / n.max(1) as f32);
                f.bx_yaw(g, Concrete, p.x, y + 0.03, p.y, Vec3::new(0.25, 0.06, 0.5), [0.5, 0.5, 0.48], dv.y.atan2(dv.x));
            }
        }
    });
    // The gantry parks on the side the seed picks, its jib over the edge.
    let side = (nd_sim::hash::mix(c.seed, 0xB4D) % 4) as usize;
    let (a, b) = (ring[side], ring[(side + 1) % 4]);
    let along = (b - a).normalize_or_zero();
    let outward = Vec2::new(along.y, -along.x);
    let outward = if outward.dot(a - poly_center(poly)) < 0.0 { -outward } else { outward };
    let at = a.lerp(b, 0.3 + 0.4 * pick01(c, 0xB4E, 0));
    let yaw = along.y.atan2(along.x);
    let jib = inset + 1.4;
    g.lod(Lod::Mid, |g| {
        // The carriage astride the track, a counterweight on its back, the
        // mast; the jib from behind the mast out over the edge.
        let body = at - outward * 0.35;
        f.bx_yaw(g, Metal, body.x, y + 0.7, body.y, Vec3::new(2.2, 1.0, 1.3), col, yaw);
        f.bx_yaw(g, Metal, body.x, y + 1.45, body.y, Vec3::new(1.2, 0.5, 1.0), mul(col, 0.85), yaw);
        f.bx(g, Metal, body.x, y + 3.0, body.y, Vec3::new(0.42, 3.0, 0.42), col);
        let top = y + 4.4;
        g.part(Metal).beam(f.at2(at - outward * 1.2, top), f.at2(at + outward * jib, top), 0.3, rgba(col));
        // The hoist's ropes hanging a little way off the jib's end.
        g.part(Matte).beam(f.at2(at + outward * (jib - 0.15), top - 0.1), f.at2(at + outward * (jib - 0.15), top - 1.6), 0.03, rgba(DARK));
    });
    g.lod(Lod::Near, |g| {
        // Hazard stripes on the counterweight's sides.
        let body = at - outward * 0.35;
        for s in [-1.0f32, 1.0] {
            let face = Face::new(body + outward * s * 0.51 - along * 0.6, body + outward * s * 0.51 + along * 0.6, outward * s);
            face.decal(g, f, Matte, 0.0, y + 1.45, 0.01, 1.1, 0.14, [0.85, 0.70, 0.10]);
        }
    });
}

/// A tower's lobby on `face`, centred `t` along it, `w` wide and `h` tall
/// (a storey and a half to two): the opening framed in `stone` piers and a
/// head beam standing proud (base), double-height glass lit warm, a
/// revolving door's drum between two swing doors (mid), a thin canopy with
/// downlights over the door (base, never past the lot), the house number
/// on the head, planters either side of the door inside the opening and a
/// mat at the door (near).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tower_lobby(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, w: f32, h: f32, stone: [f32; 3], lit: bool) {
    let f = &c.frame;
    if w < 3.0 || h < 3.0 {
        return;
    }
    let pier = 0.55;
    for s in [-1.0f32, 1.0] {
        face.bx(g, f, Stone, t + s * (w * 0.5 + pier * 0.5), h * 0.5, 0.19, Vec3::new(pier, h + 0.2, 0.42), stone);
    }
    face.bx(g, f, Stone, t, h + 0.35, 0.22, Vec3::new(w + pier * 2.0 + 0.1, 0.7, 0.46), mul(stone, 0.95));
    // The glass: dark by day, warm when the lobby is lit (always after dark).
    face.glaze(g, c, t, h * 0.5, PANE, w, h, Pane::Dark);
    if lit {
        face.glaze(g, c, t, h * 0.5 + 0.2, PANE + 0.006, w - 0.3, h - 0.6, Pane::Lit(mul(c.palette.window_warm, 0.8)));
    }
    // The canopy: as deep as the forecourt allows.
    let depth = 2.6f32.min(c.reach_out(face) - 0.3);
    if depth > 0.8 {
        // Clear of the revolving door's drum (2.6 m) on a low lobby.
        let cy = (h - 0.4).max(2.8);
        face.bx(g, f, Metal, t, cy, depth * 0.5 + 0.2, Vec3::new(w + 0.4, 0.18, depth), mul(stone, 0.5));
        let from = g.part(Glow).positions.len();
        for k in 0..3 {
            let tt = t + (k as f32 - 1.0) * w * 0.3;
            face.bx(g, f, Glow, tt, cy - 0.1, depth * 0.6 + 0.2, Vec3::new(0.3, 0.03, 0.3), mul(c.palette.lamp, 0.9));
        }
        mark_glow(g, from, crate::buildings::NIGHT_MARK);
    }
    let frame = mul(stone, 0.35);
    g.lod(Lod::Mid, |g| {
        // Mullions of the big glass, a transom at the door head.
        let n = ((w / 1.5).round() as i32).max(2);
        for i in 1..n {
            let tt = t - w * 0.5 + i as f32 * w / n as f32;
            face.bx(g, f, Metal, tt, h * 0.5, 0.08, Vec3::new(0.08, h, 0.12), frame);
        }
        face.bx(g, f, Metal, t, 2.5, 0.08, Vec3::new(w, 0.12, 0.13), frame);
        // The revolving door's drum and canopy disc, half out of the glass.
        let p = face.at(t, 0.25);
        let wp = f.to_world(p.x, p.y);
        g.part(Glass).cylinder(wp, 1.1, 1.1, 0.0, 2.4, 12, rgba(mul(c.palette.glass_dark, 1.2)));
        g.part(Metal).cylinder_capped(wp, 1.15, 1.15, 2.4, 2.6, 12, false, true, rgba(frame));
    });
    g.lod(Lod::Near, |g| {
        // The number on the head, a mat, planters with clipped shrubs.
        let no = 1 + (nd_sim::hash::mix(c.seed, 0x1088) % 98) as i32;
        super::eatout::face_words(g, c, face, t, h + 0.35, 0.42, 1.2, 0.42, &no.to_string(), Metal, [0.78, 0.66, 0.36], 0.16, 0.0);
        face.bx(g, f, Matte, t, 0.02, 1.2f32.min(c.reach_out(face) - 0.2).max(0.3) * 0.5, Vec3::new(2.4, 0.03, 1.2f32.min(c.reach_out(face) - 0.2).max(0.3)), [0.08, 0.08, 0.08]);
        // The planters stand inside the opening, between the drum and the
        // piers, so they never block the shop bays either side.
        if c.reach_out(face) > 1.4 && w > 3.9 {
            for s in [-1.0f32, 1.0] {
                let tt = t + s * (w * 0.5 - 0.4);
                face.bx(g, f, Stone, tt, 0.4, 0.6, Vec3::new(0.7, 0.8, 0.9), mul(stone, 0.8));
                face.bx(g, f, Foliage, tt, 1.05, 0.6, Vec3::new(0.55, 0.6, 0.7), mul(c.palette.foliage, 0.8 - 0.3 * c.wear));
            }
        }
    });
}
