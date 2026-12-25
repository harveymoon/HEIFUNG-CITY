//! [r42-look] The forest floor: what is under the trees of a dense wood.
//! Before, a wood stood on the same bare grass as the meadow beside it.
//!
//! - **The litter** ([`litter`]): dark leaf mold over the ground under a
//!   closed canopy, soft at the wood's edge, mottled; one flat mesh a forest
//!   tile, seen from as far as the ground is between the crowns.
//! - **The undergrowth** ([`clumps`], [`clump_model`]): ferns, low shrubs,
//!   saplings and fallen leaves in clumps of two to three meters, each an
//!   instance of one of [`MODELS`] shared meshes, drawn near the camera only.
//!
//! Both only where tree cover is dense: where the crowns close over the
//! ground ([`Woods::dense`]). Every pick is a hash of the tree's place, as
//! the forest's own (`terrain::forest`): clearing one tree moves nothing else.

use super::forest::{h01, Cover, Species, TreeSpot};
use crate::climate::Flora;
use crate::color::{mix, mul, rgba};
use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::trees::{card, LeafCell};
use glam::{Vec2, Vec3};
use std::collections::HashMap;
use std::f32::consts::TAU;

/// Trees within this of a point close the canopy over it, meters.
pub const REACH: f32 = 13.0;
/// So many of them (weighed by how near they stand and how much ground their
/// crowns cover) close it wholly.
const CLOSED: f32 = 3.6;
/// The crown radius, meters, that closes a stand of the forest's own spacing
/// (`forest::TREE_STEP`): a grown broadleaf's. The slim birches and spruces
/// of a northern wood cover a half of the ground or less, and leaf mold
/// drawn as under a closed canopy lay on the meadow between them as orange
/// stains.
const CLOSING_CROWN: f32 = 5.0;
/// The litter's mesh step, meters.
const STEP: f32 = 4.0;
/// How many clump models each flora has: the woods' first, then the open
/// country's.
pub const MODELS: u8 = 9;
const WOOD_MODELS: u8 = 6;
/// Low plants on open ground are looked for this far apart, meters.
const SCRUB_STEP: f32 = 3.6;
/// How thickly they stand is asked for this far apart, meters.
const THICK_STEP: f32 = 10.0;

/// The trees of some land, binned to ask how closed the canopy is.
pub struct Woods {
    /// Each tree and the share of its ground its crown covers.
    bins: HashMap<(i32, i32), Vec<(Vec2, f32)>>,
}

fn bin(p: Vec2) -> (i32, i32) {
    ((p.x / REACH).floor() as i32, (p.y / REACH).floor() as i32)
}

impl Woods {
    /// Living trees only: a shrub or a burnt snag shades nothing.
    pub fn new<'a>(spots: impl Iterator<Item = &'a TreeSpot>) -> Self {
        let mut bins: HashMap<(i32, i32), Vec<(Vec2, f32)>> = HashMap::new();
        for s in spots.filter(|s| shades(s)) {
            bins.entry(bin(s.p)).or_default().push((s.p, (crown_radius(s) / CLOSING_CROWN).min(1.0).powi(2)));
        }
        Woods { bins }
    }

    /// How closed the canopy over `p` is, 0 open .. 1 a dense wood.
    pub fn dense(&self, p: Vec2) -> f32 {
        let (i, j) = bin(p);
        let mut sum = 0.0;
        for di in -1..=1 {
            for dj in -1..=1 {
                for (q, cover) in self.bins.get(&(i + di, j + dj)).into_iter().flatten() {
                    let k = (1.0 - p.distance_squared(*q) / (REACH * REACH)).max(0.0);
                    sum += cover * k * k * (3.0 - 2.0 * k);
                }
            }
        }
        nd_sim::geom::smoothstep(0.32, 1.0, sum / CLOSED)
    }
}

fn shades(s: &TreeSpot) -> bool {
    s.cover >= Cover::Scattered && !s.burnt && !matches!(s.species, Species::Bush | Species::Dead | Species::Cactus | Species::Yucca)
}

/// A tree's crown radius as drawn (`trees`: a palm's `canopy` is 0, its
/// fronds reach about four meters; a conifer's is kept to its height).
fn crown_radius(s: &TreeSpot) -> f32 {
    match s.species {
        Species::Palm => 4.0,
        Species::Conifer => s.canopy.min(s.h * 0.25),
        _ => s.canopy,
    }
}

/// The litter over the square from `lo`, `size` meters a side: on the ground
/// `height` gives, its alpha how closed the canopy is. The vertices of two
/// squares side by side agree along their edge.
pub fn litter(woods: &Woods, flora: Flora, lo: Vec2, size: f32, height: &dyn Fn(Vec2) -> f32) -> MeshData {
    let n = (size / STEP).round() as i32;
    let mut m = MeshData::default();
    // Leaf mold: brown under broadleaves, redder under needles, near black
    // and wet in the tropics.
    let mold = match flora {
        Flora::Conifers | Flora::Moss => [0.13, 0.09, 0.052],
        Flora::Palms => [0.088, 0.074, 0.044],
        Flora::Leafy | Flora::Dry => [0.12, 0.092, 0.05],
    };
    let mut at: HashMap<(i32, i32), Option<u32>> = HashMap::new();
    let mut vert = |m: &mut MeshData, i: i32, j: i32| -> Option<u32> {
        *at.entry((i, j)).or_insert_with(|| {
            let p = lo + Vec2::new(i as f32, j as f32) * STEP;
            let d = woods.dense(p);
            let (gi, gj) = ((p.x / STEP).round() as i32, (p.y / STEP).round() as i32);
            let a = (d * (0.78 + 0.34 * (h01(0xF1, gi, gj, 1) - 0.5))).clamp(0.0, 0.88);
            if a <= 0.01 {
                return None;
            }
            // Patches of moss and of paler dry leaves.
            let t = h01(0xF1, gi.div_euclid(3), gj.div_euclid(3), 2);
            let c = if t < 0.3 { mix(mold, [0.062, 0.086, 0.032], 0.55) } else if t > 0.8 { mix(mold, [0.2, 0.15, 0.08], 0.5) } else { mold };
            let c = mul(c, 0.8 + 0.4 * h01(0xF1, gi, gj, 3));
            m.positions.push([p.x, height(p) + 0.05, p.y]);
            m.normals.push([0.0, 1.0, 0.0]);
            m.colors.push([c[0], c[1], c[2], a]);
            m.uvs.push([p.x, -p.y]);
            m.tangents.push([1.0, 0.0, 0.0, 1.0]);
            Some(m.positions.len() as u32 - 1)
        })
    };
    for j in 0..n {
        for i in 0..n {
            let q = [vert(&mut m, i, j), vert(&mut m, i + 1, j), vert(&mut m, i, j + 1), vert(&mut m, i + 1, j + 1)];
            if let [Some(a), Some(b), Some(c), Some(d)] = q {
                m.indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
    }
    m
}

/// One clump of undergrowth: which model, where, its turn and its scale, and
/// how light it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clump {
    pub model: u8,
    pub p: Vec2,
    pub turn: f32,
    pub scale: f32,
    pub shade: f32,
}

/// The undergrowth of `spots`: up to four clumps by each tree of a dense
/// wood, within a few steps of its trunk (as clear of roads and lots as the
/// tree is). None in dry country, whose woods stand on bare ground.
pub fn clumps(spots: &[TreeSpot], woods: &Woods, flora: Flora) -> Vec<Clump> {
    if flora == Flora::Dry {
        return Vec::new();
    }
    let mut out = Vec::new();
    for s in spots.iter().filter(|s| shades(s)) {
        let d = woods.dense(s.p);
        let (i, j) = ((s.p.x * 10.0).round() as i32, (s.p.y * 10.0).round() as i32);
        for k in 0..4u64 {
            let h = |salt: u64| h01(0xFE4, i, j, 10 + k * 8 + salt);
            if h(0) > d * 0.9 {
                continue;
            }
            let p = s.p + Vec2::from_angle(h(1) * TAU) * (1.2 + 3.4 * h(2));
            out.push(Clump { model: ((h(3) * WOOD_MODELS as f32) as u8).min(WOOD_MODELS - 1), p, turn: h(4) * TAU, scale: 0.75 + 0.55 * h(5), shade: 0.8 + 0.4 * h(6) });
        }
    }
    out
}

/// [r43-land] The low plants of open country over the square from `lo`: brush
/// and tussocks as thickly as `thick` says (`LandColours::undergrowth_at`),
/// thinner in dry and cold country.
pub fn scrub(flora: Flora, lo: Vec2, size: f32, thick: &dyn Fn(Vec2) -> f32) -> Vec<Clump> {
    let share = match flora {
        Flora::Palms => 0.75,
        Flora::Leafy => 0.7,
        Flora::Dry => 0.4,
        Flora::Conifers | Flora::Moss => 0.35,
    };
    let (i0, j0) = ((lo.x / SCRUB_STEP).ceil() as i32, (lo.y / SCRUB_STEP).ceil() as i32);
    let (i1, j1) = (((lo.x + size) / SCRUB_STEP).ceil() as i32, ((lo.y + size) / SCRUB_STEP).ceil() as i32);
    // How thick, on a coarse lattice of the world's: it is costly to ask.
    let (a, b) = ((lo / THICK_STEP).floor(), ((lo + Vec2::splat(size)) / THICK_STEP).ceil() + 2.0);
    let n = (b - a).as_ivec2();
    let at: Vec<f32> = (0..n.x * n.y).map(|k| thick((a + Vec2::new((k % n.x) as f32, (k / n.x) as f32)) * THICK_STEP)).collect();
    let thick = |p: Vec2| {
        let q = (p / THICK_STEP - a).clamp(Vec2::ZERO, (n - 2).as_vec2());
        let (i, f) = (q.floor().as_ivec2().min(n - 2), q - q.floor());
        let g = |x: i32, y: i32| at[((i.y + y) * n.x + i.x + x) as usize];
        (g(0, 0) * (1.0 - f.x) + g(1, 0) * f.x) * (1.0 - f.y) + (g(0, 1) * (1.0 - f.x) + g(1, 1) * f.x) * f.y
    };
    let mut out = Vec::new();
    for j in j0..j1 {
        for i in i0..i1 {
            let h = |salt: u64| h01(0x5C2B, i, j, salt);
            // (The cheap test first: no place is thicker than 0.85.)
            if h(0) > share * 0.85 {
                continue;
            }
            let p = (Vec2::new(i as f32, j as f32) + Vec2::new(h(1) - 0.5, h(2) - 0.5) * 0.9) * SCRUB_STEP;
            let t = thick(p);
            if h(0) > share * t {
                continue;
            }
            // Tussocks where it is thin, brush where it is thick.
            let brush = h(3) < t * 1.3;
            out.push(Clump { model: if !brush { WOOD_MODELS + 2 } else { WOOD_MODELS + (h(4) * 2.0) as u8 }, p, turn: h(5) * TAU, scale: 0.7 + 0.7 * h(6), shade: 0.8 + 0.4 * h(7) });
        }
    }
    out
}

/// One of the shared clump meshes, standing at the origin: leaf cards of the
/// foliage atlas in the palette's greens (drawn with the foliage material:
/// its wind, its dissolve with distance).
pub fn clump_model(pal: &Palette, flora: Flora, model: u8) -> MeshData {
    let seed = 0xC1u64 + model as u64 * 101;
    let h = |k: u64| nd_sim::hash::mix01(seed, k);
    let mut m = MeshData::default();
    // (ferns, shrubs, saplings, fallen leaves)
    let (ferns, shrubs, saplings, fallen) = match model % MODELS {
        0 => (5, 0, 0, 14),
        1 => (2, 2, 0, 11),
        2 => (3, 0, 1, 13),
        3 => (1, 1, 0, 24),
        4 => (0, 3, 0, 10),
        5 => (2, 0, 2, 12),
        // (The open country's: brush, brush with grass, and grass alone.)
        _ => (0, 0, 0, 0),
    };
    let (bushes, tussocks) = match model % MODELS {
        6 => (4, 0),
        7 => (2, 3),
        8 => (0, 5),
        _ => (0, 0),
    };
    let wet = matches!(flora, Flora::Palms);
    let mut k = 0u64;
    let mut place = |reach: f32| {
        k += 1;
        let (a, r) = (h(k * 7) * TAU, reach * h(k * 7 + 1).sqrt());
        (Vec3::new(a.cos() * r, 0.0, a.sin() * r), k * 97)
    };
    let green = mul(pal.foliage, 0.62);
    for _ in 0..ferns {
        let (at, s) = place(1.7);
        fern(&mut m, at, if wet { 0.95 } else { 0.62 } * (0.8 + 0.5 * h(s)), mix(green, [0.13, 0.2, 0.05], 0.3 * h(s + 1)), &|k| h(s + 10 + k));
    }
    for _ in 0..shrubs {
        let (at, s) = place(1.5);
        shrub(&mut m, at, 0.45 + 0.35 * h(s), mul(green, 0.8 + 0.3 * h(s + 1)), if wet { LeafCell::Tropical } else { LeafCell::Shrub }, &|k| h(s + 10 + k));
    }
    for _ in 0..bushes {
        let (at, s) = place(1.6);
        let c = mix(mul(pal.foliage, 1.1), mul(pal.foliage_dry, 1.25), 0.3 + 0.4 * h(s + 2));
        bush(&mut m, at, 0.8 + 0.8 * h(s), mul(c, 0.85 + 0.3 * h(s + 1)), &|k| h(s + 10 + k));
    }
    for _ in 0..saplings {
        let (at, s) = place(1.2);
        let cell = match flora {
            Flora::Conifers | Flora::Moss => LeafCell::Birch,
            Flora::Palms => LeafCell::Tropical,
            _ => LeafCell::Broadleaf,
        };
        sapling(&mut m, at, 1.5 + 1.3 * h(s), mul(green, 1.1), pal.bark, cell, &|k| h(s + 10 + k));
    }
    for _ in 0..tussocks {
        let (at, s) = place(1.8);
        tussock(&mut m, at, 0.45 + 0.4 * h(s), mix(mix(pal.foliage, pal.foliage_dry, 0.7), [0.2, 0.17, 0.085], 0.3 + 0.35 * h(s + 1)), &|k| h(s + 10 + k));
    }
    let dead = mix([0.2, 0.115, 0.045], pal.foliage_dry, 0.25);
    for _ in 0..fallen {
        let (at, s) = place(2.1);
        // A drift of leaves lying nearly flat.
        let a = h(s) * TAU;
        let dir = Vec3::new(a.cos(), 0.06, a.sin()).normalize();
        let side = Vec3::new(-a.sin(), 0.05 * (h(s + 1) - 0.5), a.cos());
        let size = 0.2 + 0.26 * h(s + 2);
        card(&mut m, at + Vec3::Y * 0.05 - dir * size * 0.5, dir, side, size, size, LeafCell::Broadleaf, false, mul(dead, 0.55 + 0.8 * h(s + 3)), &|_| 1.0, 0.9, &|_| Vec3::Y);
    }
    // The wind's: every plant sways a little by its height, about the clump.
    for (p, c) in m.positions.iter().zip(m.colors.iter_mut()) {
        c[3] = (0.05 * p[1] * p[1]).clamp(0.0, 0.2);
    }
    m.set_aux(0, [0.0, 0.0]);
    m
}

/// A fern: seven or eight arching fronds from one crown, two cards each.
fn fern(m: &mut MeshData, at: Vec3, len: f32, col: [f32; 3], h: &dyn Fn(u64) -> f32) {
    let n = 7 + (h(0) * 2.0) as u64;
    for i in 0..n {
        let a = (i as f32 + 0.4 * h(i + 1)) / n as f32 * TAU;
        let l = len * (0.8 + 0.35 * h(i + 20));
        let dir = Vec3::new(a.cos(), 0.0, a.sin());
        let side = Vec3::new(-a.sin(), 0.0, a.cos());
        let (up, down) = ((dir + Vec3::Y * 0.95).normalize(), (dir - Vec3::Y * 0.12).normalize());
        let knee = at + Vec3::Y * 0.03 + up * l * 0.45;
        // Dark in the crown, light on the arch.
        let light = |p: Vec3| 0.45 + 0.75 * ((p - at).length() / l).clamp(0.0, 1.0);
        let out = |_: Vec3| (Vec3::Y + dir * 0.35).normalize();
        half_frond(m, at + Vec3::Y * 0.03, up, side, l * 0.45, l * 0.42, (0.0, 0.45), col, &light, &out);
        half_frond(m, knee, down, side, l * 0.55, l * 0.42, (0.45, 1.0), col, &light, &out);
    }
}

/// A stretch `t` of a frond card (the frond cell's length from `t.0` to `t.1`).
#[allow(clippy::too_many_arguments)]
fn half_frond(m: &mut MeshData, foot: Vec3, reach: Vec3, across: Vec3, len: f32, wide: f32, t: (f32, f32), col: [f32; 3], light: &dyn Fn(Vec3) -> f32, out: &dyn Fn(Vec3) -> Vec3) {
    let from = m.uvs.len();
    card(m, foot, reach, across, len, wide, LeafCell::Frond, true, col, light, 0.6, out);
    let [u0, _, u1, _] = LeafCell::Frond.rect();
    for uv in &mut m.uvs[from..] {
        let k = (uv[0] - u0) / (u1 - u0);
        uv[0] = u0 + (u1 - u0) * (t.0 + (t.1 - t.0) * k);
    }
}

/// A low shrub: a dozen cards over a flattened dome down to the ground, dark
/// at its foot.
fn shrub(m: &mut MeshData, at: Vec3, r: f32, col: [f32; 3], cell: LeafCell, h: &dyn Fn(u64) -> f32) {
    let c = at + Vec3::Y * r * 0.38;
    let out = |p: Vec3| ((p - c) * Vec3::new(1.0, 1.3, 1.0)).normalize_or(Vec3::Y);
    let light = |p: Vec3| 0.42 + 0.7 * (p.y / (r * 1.3)).clamp(0.0, 1.0);
    for i in 0..14u64 {
        let z = 1.0 - 1.5 * (i as f32 + 0.5) / 14.0;
        let rr = (1.0 - z * z).max(0.0).sqrt();
        let a = i as f32 * 2.399_963 + 0.6 * h(i);
        let q = c + Vec3::new(rr * a.cos(), z * 0.75, rr * a.sin()) * r * 0.8;
        let o = out(q);
        let t0 = o.cross(if o.y.abs() < 0.9 { Vec3::Y } else { Vec3::X }).normalize();
        let reach = (t0 * (h(i + 40) - 0.5) + o * 0.5 + Vec3::Y * 0.6).normalize();
        let side = o.cross(reach).normalize_or(t0);
        let size = r * (0.95 + 0.4 * h(i + 60));
        let foot = q - reach * size * 0.4;
        card(m, Vec3::new(foot.x, foot.y.max(0.02), foot.z), reach, side, size, size, cell, false, col, &light, 0.7, &out);
    }
}

/// [r43-land] A bush of open country, `tall` meters: half a dozen shoots
/// fanning out of one foot, no two as long, each with small sprays up it and
/// gaps between them. (A dome of a few big leaves read as a head of lettuce.)
fn bush(m: &mut MeshData, at: Vec3, tall: f32, col: [f32; 3], h: &dyn Fn(u64) -> f32) {
    const SHOOTS: u64 = 6;
    let turn = h(0) * TAU;
    for i in 0..SHOOTS {
        let a = turn + (i as f32 + 0.7 * h(i + 1)) / SHOOTS as f32 * TAU;
        let long = tall * (0.62 + 0.55 * h(i + 20));
        let shoot = Vec3::new(a.cos(), 1.1 + 1.3 * h(i + 30), a.sin()).normalize();
        for j in 0..4u64 {
            let t = (j as f32 + 0.75) / 4.0;
            let q = at + shoot * long * t;
            let b = a + (h(i * 4 + j + 40) - 0.5) * 3.6;
            let reach = Vec3::new(b.cos() * 0.8, 0.35 + 0.8 * h(i * 4 + j + 70), b.sin() * 0.8).normalize();
            let side = Vec3::new(-b.sin(), 0.5 * (h(i * 4 + j + 100) - 0.5), b.cos()).normalize();
            let size = long * (0.50 - 0.16 * t) * (0.85 + 0.3 * h(i * 4 + j + 130));
            // Dark at the foot and within, light at the tips.
            let light = |p: Vec3| 0.45 + 0.6 * ((p.y - at.y) / tall).clamp(0.0, 1.0) + 0.15 * t;
            card(m, q - reach * size * 0.25 + Vec3::Y * 0.05, reach, side, size, size, LeafCell::Birch, false, col, &light, 0.65, &|p| ((p - at) + Vec3::Y * 0.5 * tall).normalize_or(Vec3::Y));
        }
    }
}

/// [r43-land] A tussock: blades standing up out of one foot and bending over
/// at the tips, `tall` meters.
fn tussock(m: &mut MeshData, at: Vec3, tall: f32, col: [f32; 3], h: &dyn Fn(u64) -> f32) {
    // (Every blade wears the solid patch of a cell that stays green.)
    let ([u, v], _) = LeafCell::Frond.solid();
    for i in 0..13u64 {
        let a = i as f32 * 2.399_963 + 0.8 * h(i);
        let (out, across) = (Vec3::new(a.cos(), 0.0, a.sin()), Vec3::new(-a.sin(), 0.0, a.cos()));
        let (long, lean) = (tall * (0.6 + 0.5 * h(i + 20)), 0.12 + 0.4 * h(i + 40));
        let foot = at + out * 0.09 * h(i + 60);
        let knee = foot + (Vec3::Y + out * lean * 0.6).normalize() * long * 0.6;
        let tip = knee + (Vec3::Y * 0.8 + out * lean * 2.2).normalize() * long * 0.4;
        let from = m.positions.len() as u32;
        let wide = 0.018 + 0.02 * h(i + 80);
        for (p, k) in [(foot - across * wide, 0.42), (foot + across * wide, 0.42), (knee - across * wide * 0.8, 0.95), (knee + across * wide * 0.8, 0.95), (tip, 1.25)] {
            m.positions.push(p.to_array());
            m.normals.push((Vec3::Y + out * 0.6).normalize().to_array());
            m.colors.push(rgba(mul(col, k * (0.85 + 0.3 * h(i + 100)))));
            m.uvs.push([u, v]);
            m.tangents.push([across.x, across.y, across.z, 1.0]);
        }
        m.indices.extend([0, 1, 2, 2, 1, 3, 2, 3, 4].map(|k| from + k));
    }
}

/// A sapling: a thin stem and a few sprays up it.
fn sapling(m: &mut MeshData, at: Vec3, tall: f32, col: [f32; 3], bark: [f32; 3], cell: LeafCell, h: &dyn Fn(u64) -> f32) {
    let lean = Vec3::new(h(0) - 0.5, 0.0, h(1) - 0.5) * 0.3 * tall;
    let top = at + Vec3::Y * tall + lean;
    // The stem wears the cell's solid patch, browned: one mesh, one material.
    let from = m.positions.len();
    m.beam(at, top, 0.045, rgba(mul(bark, 0.8)));
    let ([u, v], _) = cell.solid();
    for uv in &mut m.uvs[from..] {
        *uv = [u, v];
    }
    for i in 0..7u64 {
        let t = 0.35 + 0.65 * (i as f32 + 0.5) / 7.0;
        let q = at.lerp(top, t);
        let a = i as f32 * 2.399_963 + h(i + 4);
        let dir = Vec3::new(a.cos(), 0.55 + 0.4 * h(i + 20), a.sin()).normalize();
        let side = Vec3::new(-a.sin(), 0.0, a.cos());
        let size = tall * (0.42 - 0.18 * t) * (0.85 + 0.3 * h(i + 30));
        card(m, q, dir, side, size, size, cell, false, mul(col, 0.65 + 0.45 * t), &|_| 1.0, 0.7, &|p| ((p - q) + Vec3::Y * 0.4).normalize_or(Vec3::Y));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r43-land] Low plants stand where the ground is brushy, none where it
    /// is bare; two squares side by side share nothing and miss nothing.
    #[test]
    fn scrub_follows_the_brush() {
        let thick = |p: Vec2| if p.x < 62.0 { 0.8 } else { 0.0 };
        let all = scrub(Flora::Leafy, Vec2::ZERO, 120.0, &thick);
        assert!(all.len() > 300 && all.iter().all(|c| c.p.x < 70.0 && (WOOD_MODELS..MODELS).contains(&c.model)), "{}", all.len());
        let halves: usize = [Vec2::ZERO, Vec2::new(60.0, 0.0), Vec2::new(0.0, 60.0), Vec2::splat(60.0)].iter().map(|lo| scrub(Flora::Leafy, *lo, 60.0, &thick).len()).sum();
        assert_eq!(halves, all.len());
    }

    /// [r43-land] The open country's bushes are taller than wide and its
    /// tussocks stand up (they lay on the grass as flat stars).
    #[test]
    fn open_country_plants_stand_up() {
        let none = |_: u64| 0.5;
        let size = |m: &MeshData| {
            let top = m.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
            let reach = m.positions.iter().map(|p| p[0].hypot(p[2])).fold(0.0, f32::max);
            (top, reach)
        };
        let (mut b, mut t) = (MeshData::default(), MeshData::default());
        bush(&mut b, Vec3::ZERO, 1.2, [0.2; 3], &none);
        tussock(&mut t, Vec3::ZERO, 0.6, [0.2; 3], &none);
        let ((bt, br), (tt, tr)) = (size(&b), size(&t));
        assert!(bt > 0.9 && bt > br, "bush {bt} m tall, {br} m out");
        assert!(tt > 0.4 && tt > tr * 1.5, "tussock {tt} m tall, {tr} m out");
    }

    fn wood_of(n: i32, step: f32, cover: Cover, species: Species, canopy: f32) -> Vec<TreeSpot> {
        (0..n * n)
            .map(|k| TreeSpot { p: Vec2::new((k % n) as f32 * step, (k / n) as f32 * step), y: 0.0, species, h: 20.0, canopy, tint: 0.5, cover, burnt: false })
            .collect()
    }

    fn wood(n: i32, step: f32, cover: Cover) -> Vec<TreeSpot> {
        wood_of(n, step, cover, Species::Oak, 5.5)
    }

    /// It is the crowns that close a canopy, not the trunks: slim birches as
    /// close as a forest's oaks leave the grass between them as it is, and
    /// have next to no undergrowth.
    #[test]
    fn slim_trees_do_not_stain_the_meadow() {
        let mid = Vec2::splat(44.0);
        let dense = |species, canopy| Woods::new(wood_of(12, 9.0, Cover::Forest, species, canopy).iter()).dense(mid);
        assert!(dense(Species::Oak, 5.5) > 0.8, "{}", dense(Species::Oak, 5.5));
        let birches = wood_of(12, 9.0, Cover::Forest, Species::Birch, 3.0);
        let w = Woods::new(birches.iter());
        assert!(w.dense(mid) < 0.1, "{}", w.dense(mid));
        let m = litter(&w, Flora::Conifers, Vec2::ZERO, 100.0, &|_| 0.0);
        assert!(m.colors.iter().all(|c| c[3] < 0.1));
        assert!(clumps(&birches, &w, Flora::Conifers).len() * 5 < birches.len());
        assert!(dense(Species::Palm, 0.0) > 0.2, "a palm's canopy is its fronds");
    }

    /// The floor is dark and overgrown in a dense wood only: not by lone
    /// trees, not outside the wood, not in dry country.
    #[test]
    fn only_dense_woods_have_a_forest_floor() {
        let dense = wood(12, 8.0, Cover::Forest);
        let w = Woods::new(dense.iter());
        assert!(w.dense(Vec2::splat(44.0)) > 0.9, "in the wood: {}", w.dense(Vec2::splat(44.0)));
        assert_eq!(w.dense(Vec2::new(-20.0, 44.0)), 0.0);
        let grown = clumps(&dense, &w, Flora::Leafy);
        assert!(grown.len() as f32 > dense.len() as f32 * 2.4, "{} clumps under {} trees", grown.len(), dense.len());
        assert!(grown.iter().all(|c| dense.iter().any(|t| t.p.distance(c.p) < 4.7)));
        assert!(clumps(&dense, &w, Flora::Dry).is_empty());
        let lone = wood(6, 24.0, Cover::Scattered);
        let l = Woods::new(lone.iter());
        assert!(clumps(&lone, &l, Flora::Leafy).is_empty());
        assert!(litter(&l, Flora::Leafy, Vec2::ZERO, 120.0, &|_| 0.0).is_empty());
        let m = litter(&w, Flora::Leafy, Vec2::ZERO, 80.0, &|p| p.x * 0.1);
        assert!(!m.is_empty());
        for (p, c) in m.positions.iter().zip(&m.colors) {
            assert!((p[1] - p[0] * 0.1 - 0.05).abs() < 1e-4, "on its ground");
            assert!(c[0].max(c[1]).max(c[2]) < 0.25, "dark");
        }
    }

    /// The clumps are a few cheap shared meshes, whole and within their size.
    #[test]
    fn clump_models_are_few_and_cheap() {
        for flora in [Flora::Leafy, Flora::Palms, Flora::Conifers, Flora::Moss] {
            for k in 0..MODELS {
                let m = clump_model(&Palette::default(), flora, k);
                let tris = m.indices.len() / 3;
                // [r46-trees] (A card is four triangles since it is cut to its
                // outline, two before.)
                assert!((40..=480).contains(&tris), "{flora:?} {k}: {tris} triangles");
                assert_eq!(m.aux.len(), m.positions.len());
                for p in &m.positions {
                    assert!(p.iter().all(|x| x.is_finite()) && p[0].hypot(p[2]) < 4.2 && (-0.6..4.5).contains(&p[1]), "{flora:?} {k}: {p:?}");
                }
            }
        }
    }
}
