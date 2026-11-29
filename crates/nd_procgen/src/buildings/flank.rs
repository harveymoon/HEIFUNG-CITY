//! [r20-arch] Big blank walls (PD3 in `todo.md`): the party and flank walls
//! a building turns to its neighbours, which stand over lower roofs as one
//! flat colour. Found from the finished mesh (a tall wall with nothing in
//! front of it: no window, sign or pipe), and dressed (in the base mesh,
//! in the wall's own surface: no extra draw) with
//! what such a wall collects: render joints at the floor lines and panel
//! joints, patched repairs a shade off, rain staining down from the top,
//! the scar of a demolished neighbour's gable, or a faded painted sign.
//!
//! All decals in the wall's own surface (the texture runs on through
//! them), a centimetre proud (behind grime, graffiti and frames), placed
//! from a hash of the wall: no RNG draws, the same from every camera.

use super::footing::Wall;
use crate::hash::rank01;
use crate::surface::{Geometry, Lod, Surface};
use glam::{Vec2, Vec3};
use Surface::*;

/// A wall must be this tall and this long to count.
const MIN_H: f32 = 7.0;
const MIN_LEN: f32 = 5.0;
/// Depths of the dressing off the wall (kept off each other and off the
/// round centimetres other decals use).
const PATCH: f32 = 0.0062;
const SCAR: f32 = 0.0052;
const SCAR_LINE: f32 = 0.0071;
const STAIN: f32 = 0.0083;
const JOINT: f32 = 0.0104;
const SIGN: f32 = 0.0117;
const SIGN_TEXT: f32 = 0.0131;

fn mul(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn rgba(c: [f32; 3]) -> [f32; 4] {
    [c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0), 1.0]
}

/// A tall wall with its full height: stacked quads of one face (a tower
/// drawn floor by floor) merged into one.
#[derive(Clone, Copy, Debug)]
pub(super) struct Flank {
    pub w: Wall,
    pub y1: f32,
}

/// Merge stacked walls of one face into runs.
pub(super) fn runs(walls: &[Wall]) -> Vec<Flank> {
    let mut sorted: Vec<Wall> = walls.to_vec();
    sorted.sort_by(|a, b| (a.a.x, a.a.y, a.b.x, a.b.y, a.y).partial_cmp(&(b.a.x, b.a.y, b.b.x, b.b.y, b.y)).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<Flank> = Vec::new();
    for w in sorted {
        if let Some(last) = out.last_mut() {
            if last.w.a.distance(w.a) < 0.03 && last.w.b.distance(w.b) < 0.03 && w.y <= last.y1 + 0.05 && last.w.surface == w.surface {
                last.y1 = last.y1.max(w.top);
                continue;
            }
        }
        out.push(Flank { w, y1: w.top });
    }
    out
}

/// How much of a wall's face (square metres) things in front of it cover:
/// windows, signs, pipes, balconies (anything parallel up to 1.5 m out),
/// and how much another wall facing it hides (back to back within a metre:
/// cells of one block, a neighbour built against it).
fn covered(g: &Geometry, f: &Flank) -> (f32, f32) {
    let w = &f.w;
    let t = (w.b - w.a).normalize_or_zero();
    let len = w.a.distance(w.b);
    let (mut area, mut hidden) = (0.0, 0.0);
    for layer in [None, Some(Lod::Mid), Some(Lod::Near)] {
        let meshes: Vec<&crate::mesh::MeshData> = match layer {
            None => Surface::ALL.iter().map(|s| g.get(*s)).collect(),
            Some(l) => g.detail_iter(l).map(|(_, m)| m).collect(),
        };
        for m in meshes {
            for tri in m.indices.chunks_exact(3) {
                let p = [tri[0], tri[1], tri[2]].map(|i| Vec3::from_array(m.positions[i as usize]));
                let n = (p[1] - p[0]).cross(p[2] - p[0]);
                let a2 = n.length();
                if a2 < 1e-5 {
                    continue;
                }
                let n = n / a2;
                let facing = Vec2::new(n.x, n.z).dot(w.out);
                if n.y.abs() > 0.3 || facing.abs() < 0.7 {
                    continue;
                }
                let reach = if facing > 0.0 { 1.5 } else { 1.0 };
                let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
                let mut front = true;
                for q in p {
                    let r = Vec2::new(q.x, q.z) - w.a;
                    let d = r.dot(w.out);
                    if !(0.003..=reach).contains(&d) {
                        front = false;
                        break;
                    }
                    let uv = Vec2::new(r.dot(t), q.y);
                    lo = lo.min(uv);
                    hi = hi.max(uv);
                }
                if !front || hi.x < 0.0 || lo.x > len || hi.y < w.y || lo.y > f.y1 {
                    continue;
                }
                if facing > 0.0 {
                    area += a2 * 0.5;
                } else {
                    hidden += a2 * 0.5;
                }
            }
        }
    }
    (area, hidden)
}

/// At most this many walls of a building are dressed (the biggest).
const MAX_WALLS: usize = 4;

/// The walls of a finished building that are big and blank.
pub(super) fn blank(g: &Geometry, walls: &[Wall]) -> Vec<Flank> {
    let face = |f: &Flank| (f.y1 - f.w.y) * f.w.a.distance(f.w.b);
    let mut out: Vec<Flank> = runs(walls)
        .into_iter()
        .filter(|f| matches!(f.w.surface, Plaster | WornPlaster | Concrete | WornConcrete | Panel | WornPanel | Brick | WornBrick | Stone))
        .filter(|f| f.y1 - f.w.y >= MIN_H && f.w.a.distance(f.w.b) >= MIN_LEN)
        .filter(|f| {
            let (front, hidden) = covered(g, f);
            front < 0.02 * face(f) && hidden < 0.3 * face(f)
        })
        .collect();
    out.sort_by(|a, b| face(b).total_cmp(&face(a)));
    out.truncate(MAX_WALLS);
    out
}

/// Dress every big blank wall.
pub(super) fn dress(g: &mut Geometry, flanks: &[Flank], seed: u64) {
    if flanks.is_empty() {
        return;
    }
    // In the base mesh, in the wall's own surface: no mesh (draw call) of
    // its own, and it reads from afar as a wall's weathering does.
    for (i, f) in flanks.iter().enumerate() {
        wall(g, f, seed, i);
    }
}

/// One wall's dressing.
fn wall(g: &mut Geometry, f: &Flank, seed: u64, i: usize) {
    let w = &f.w;
    let len = w.a.distance(w.b);
    let t = (w.b - w.a) / len;
    let (y0, y1) = (w.y, f.y1);
    let h = y1 - y0;
    let s = w.surface;
    // A hash of the wall (its place, the building's seed, the k-th draw).
    let key = [w.a.x + w.b.y * 0.37, w.a.y + w.b.x * 0.61, (seed % 9973) as f32 + i as f32 * 13.0];
    let r = |k: u32| rank01([key[0] + k as f32 * 1.618, key[1] - k as f32 * 2.414, key[2] + k as f32 * 0.577]);
    let out3 = Vec3::new(w.out.x, 0.0, w.out.y);
    let at = |u: f32, y: f32, d: f32| {
        let p = w.a + t * u + w.out * d;
        Vec3::new(p.x, y, p.y)
    };
    let rect = |g: &mut Geometry, s: Surface, u0: f32, u1: f32, ya: f32, yb: f32, d: f32, col: [f32; 3]| {
        let (u0, u1) = (u0.clamp(0.05, len - 0.05), u1.clamp(0.05, len - 0.05));
        let (ya, yb) = (ya.max(y0 + 0.05), yb.min(y1 - 0.05));
        if u1 - u0 < 0.02 || yb - ya < 0.02 {
            return;
        }
        g.part(s).quad_facing([at(u0, ya, d), at(u1, ya, d), at(u1, yb, d), at(u0, yb, d)], out3, rgba(col));
    };
    let masonry = matches!(s, Brick | WornBrick | Stone);
    let col = w.col;

    // Patched repairs: a few rectangles a shade off, one per cell of a
    // coarse grid so no two overlap.
    let (cu, cv) = ((len / 4.5).floor().max(1.0) as i32, (h / 4.0).floor().max(1.0) as i32);
    let mut k = 1u32;
    for gu in 0..cu {
        for gv in 0..cv {
            k += 3;
            if r(k) > 0.22 {
                continue;
            }
            let (cw, ch) = (len / cu as f32, h / cv as f32);
            let (pw, ph) = (cw * (0.3 + 0.5 * r(k + 1)), ch * (0.25 + 0.45 * r(k + 2)));
            let u = gu as f32 * cw + (cw - pw) * r(k + 1);
            let y = y0 + gv as f32 * ch + (ch - ph) * r(k + 2);
            let tone = if r(k) < 0.11 { 1.08 } else { 0.9 };
            rect(g, s, u, u + pw, y, y + ph, PATCH, mul(col, tone));
        }
    }

    // Render joints: a dark line at every floor (3 m) and a panel joint
    // every 4-6 m (render and concrete only; brick and stone show theirs).
    if !masonry {
        let jc = mul(col, 0.74);
        let mut y = y0 + 3.0;
        while y < y1 - 0.6 {
            rect(g, s, 0.08, len - 0.08, y - 0.016, y + 0.016, JOINT, jc);
            y += 3.0;
        }
        let span = 4.0 + 2.0 * r(90);
        let n = (len / span).round().max(1.0) as i32;
        for j in 1..n {
            let u = len * j as f32 / n as f32;
            rect(g, s, u - 0.013, u + 0.013, y0 + 0.1, y1 - 0.1, JOINT, jc);
        }
    }

    // Rain staining down from the top edge: streaks dark at the top fading
    // into the wall, in their own slots along the wall.
    let slots = (len / 1.6).floor().max(1.0) as i32;
    for j in 0..slots {
        let k = 200 + j as u32 * 5;
        if r(k) > 0.45 {
            continue;
        }
        let sw = 1.6 * (0.25 + 0.6 * r(k + 1));
        let u = j as f32 * 1.6 + (1.6 - sw) * r(k + 2);
        let drop = (h * (0.15 + 0.5 * r(k + 3))).min(14.0);
        let top = y1 - 0.15;
        let dark = mul(col, 0.66 + 0.12 * r(k + 4));
        let m = g.part(s);
        let first = m.positions.len();
        m.quad_facing([at(u, top - drop, STAIN), at(u + sw, top - drop, STAIN), at(u + sw, top, STAIN), at(u, top, STAIN)], out3, rgba(col));
        // Dark at the top, the wall's colour where it fades out.
        for v in first..m.positions.len() {
            let f = ((m.positions[v][1] - (top - drop)) / drop).clamp(0.0, 1.0);
            m.colors[v] = rgba(mix(col, dark, f));
        }
    }

    // The scar of a demolished neighbour's gable (the old house's walls
    // and roof left cleaner render and a line of flashing), or a faded
    // painted sign high up.
    if h >= 9.0 && len >= 7.0 && r(300) < 0.45 {
        let span = (len * (0.5 + 0.3 * r(301))).min(11.0);
        let u0 = (len - span) * r(302);
        let eave = y0 + (5.0 + 2.5 * r(303)).min(h - 3.5);
        let ridge = (eave + span * (0.25 + 0.15 * r(304))).min(y1 - 0.4);
        let mid = u0 + span * 0.5;
        let clean = mul(col, 1.06);
        let m = g.part(s);
        m.quad_facing([at(u0, y0 + 0.06, SCAR), at(u0 + span, y0 + 0.06, SCAR), at(u0 + span, eave, SCAR), at(u0, eave, SCAR)], out3, rgba(clean));
        m.tri_facing(at(u0, eave, SCAR), at(u0 + span, eave, SCAR), at(mid, ridge, SCAR), out3, rgba(clean));
        // The flashing line up both slopes.
        let line = mul(col, 0.62);
        for (ua, ya, ub, yb) in [(u0, eave, mid, ridge), (mid, ridge, u0 + span, eave)] {
            let up = 0.11;
            m.quad_facing([at(ua, ya, SCAR_LINE), at(ub, yb, SCAR_LINE), at(ub, yb + up, SCAR_LINE), at(ua, ya + up, SCAR_LINE)], out3, rgba(line));
        }
    } else if h >= 10.0 && len >= 6.0 && r(310) < 0.5 {
        let sw = (len * 0.6).min(9.0);
        let sh = (sw * 0.45).min(h * 0.3);
        let u0 = (len - sw) * (0.2 + 0.6 * r(311));
        let top = y1 - 1.2 - (h * 0.2) * r(312);
        let ground = [[0.62, 0.58, 0.5], [0.55, 0.38, 0.3], [0.36, 0.42, 0.5], [0.4, 0.46, 0.36]][(r(313) * 4.0) as usize % 4];
        // Faded: most of the way back to the wall.
        let panel = mix(ground, col, 0.55);
        rect(g, s, u0, u0 + sw, top - sh, top, SIGN, panel);
        let ink = mix([0.9, 0.88, 0.8], col, 0.55);
        // [r21-detail] Real words (were blocks): a fictional trade name big,
        // a line under it smaller, in the logo font, strokes flaked away by
        // a hash. In the wall's own surface (its texture shows through the
        // paint), the base mesh: no draw of its own.
        let name = WALL_NAMES[(r(314) * WALL_NAMES.len() as f32) as usize % WALL_NAMES.len()];
        let line = WALL_LINES[(r(315) * WALL_LINES.len() as f32) as usize % WALL_LINES.len()];
        let fade = 0.12 + 0.22 * r(316);
        let mid = u0 + sw * 0.5;
        // Read left to right from outside (as `eatout::face_words`).
        let read = Vec2::new(w.out.y, -w.out.x);
        let words_seed = (seed ^ (i as u64 * 0x9E37_79B9)).wrapping_add((r(317) * 1e6) as u64);
        wall_words(g.part(s), at(mid, top - sh * 0.36, SIGN_TEXT), read, out3, sw * 0.86, sh * 0.36, name, ink, 0.15, fade, words_seed);
        wall_words(g.part(s), at(mid, top - sh * 0.76, SIGN_TEXT), read, out3, sw * 0.62, sh * 0.17, line, ink, 0.13, fade, words_seed ^ 0x51);
    }
}

/// [r21-detail] Fictional trade names for the faded painted wall signs.
const WALL_NAMES: [&str; 16] = [
    "KWAN TONIC", "GOLDEN CARP SOAP", "MEI LING TEA", "HARBOUR ALES", "OKAFOR & SONS", "LUCKY STAR", "RED LANTERN RICE", "TAI FUNG RADIO",
    "PEARL COLA", "DRAGON BISCUITS", "SAMPAN STOUT", "IRONSIDE PAINTS", "JADE MOTOR OIL", "BLUE CRANE CIGARS", "WING ON SILK", "NINE DRAGONS INK",
];
const WALL_LINES: [&str; 10] = ["SINCE 1931", "BEST IN TOWN", "ASK FOR IT", "FINEST QUALITY", "SOLD HERE", "EST. 1958", "DRINK IT COLD", "FOR HEALTH", "ALL DAY", "BY THE CASE"];

/// One line of painted words `w` x `h` (letters as large as fit), centred
/// at `centre`, read along `read` (world), facing `out`; strokes dropped
/// where the paint has flaked (`fade` of them, by `seed`).
#[allow(clippy::too_many_arguments)]
fn wall_words(m: &mut crate::mesh::MeshData, centre: Vec3, read: Vec2, out: Vec3, w: f32, h: f32, text: &str, color: [f32; 3], weight: f32, fade: f32, seed: u64) {
    use crate::logo::{emit, text_prims, text_w, Ink, Paint, Place, Prim, Tess, Type};
    let ty = Type { slant: 0.0, weight, underline: false };
    let th = (w / text_w(text, 1.0, ty).max(0.01)).min(h);
    if th < 0.1 {
        return;
    }
    let tw = text_w(text, th, ty);
    let (prims, _) = text_prims(text, -tw * 0.5, -th * 0.5, th, ty, Ink::Brand);
    let prims: Vec<Prim> = prims.into_iter().enumerate().filter(|(k, _)| rank01([*k as f32 * 3.17, (seed % 7919) as f32, 0.37]) >= fade).map(|(_, p)| p).collect();
    let mut tess = Tess::default();
    tess.add(&prims);
    let paint = Paint { brand: color, deep: color, accent: color, light: color, dark: color };
    let first = m.positions.len();
    emit(m, &tess, &Place { centre, right: Vec3::new(read.x, 0.0, read.y), up: Vec3::Y, normal: out, lift: 0.0004 }, &paint, 1.0);
    // The wall's own texture under the paint: world-projected UVs as
    // `MeshData::quad` gives a vertical face (emit lays the design's).
    let u = Vec3::Y.cross(out).normalize_or_zero();
    let v = out.cross(u);
    for k in first..m.positions.len() {
        let p = Vec3::from(m.positions[k]);
        m.uvs[k] = [p.dot(u), p.dot(v)];
        m.tangents[k] = [u.x, u.y, u.z, 1.0];
    }
}
