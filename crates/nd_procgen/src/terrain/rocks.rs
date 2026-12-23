//! [r34-wild] Rock formations on the open land, by land cover and climate:
//! boulder piles and tors where granite weathers out of a dry plain
//! (Joshua Tree), hoodoos and small buttes on the benches of arid canyon
//! country (the Grand Canyon, Bryce), smooth granite domes up on the bare
//! high ground of a wetter range (Yosemite), lone rocks on bare ground, and
//! talus (fallen blocks) at the foot of every cliff
//! (`nd_sim::landscape::cliffs`).
//!
//! Render side only, as the forests: no world RNG, every pick a hash of its
//! grid cell, so clearing one cell for a road leaves every other rock where
//! it was. The caller says what ground is clear. Each spot is a few
//! instances of a handful of shared unit meshes ([`unit_mesh`], two levels
//! of detail each): the renderer instances them (`nd_app` `render/rocks.rs`).

use crate::mesh::MeshData;
use glam::{Vec2, Vec3};
use nd_sim::geom::smoothstep;
use nd_sim::landscape::cliffs::{CLIFF_SLOPE, ROCK_SLOPE};
use nd_sim::landscape::LandClass;
use nd_sim::Landscape;

/// Grid step of the placement, metres.
pub const ROCK_STEP: f32 = 22.0;
/// The most pieces one map holds (lowest hash kept).
pub const MAX_ROCK_PIECES: usize = 20_000;

/// The shapes every rock is drawn from (one unit mesh each).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RockShape {
    /// A rounded, lumpy boulder (unit: 1 m radius).
    Boulder,
    /// An angular fallen block (talus).
    Block,
    /// A hoodoo: a tapering banded column under a cap rock (unit: 1 m tall).
    Hoodoo,
    /// A small butte: steep banded walls round a flat top (unit: 1 m tall,
    /// 1 m across its top's radius).
    Butte,
    /// A smooth granite dome (unit: 1 m radius, 1 m tall).
    Dome,
}

impl RockShape {
    pub const ALL: [RockShape; 5] = [RockShape::Boulder, RockShape::Block, RockShape::Hoodoo, RockShape::Butte, RockShape::Dome];
    pub fn index(self) -> usize {
        self as usize
    }
}

/// What kind of formation a spot holds (for counts and the tests).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Formation {
    Talus,
    Scattered,
    /// [r43-land] Bedrock breaking through a steep slope: a few big blocks
    /// sunk side by side across it.
    Outcrop,
    BoulderPile,
    Tor,
    Hoodoos,
    Butte,
    Dome,
}

/// The rock a piece is made of (the renderer's material).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RockTone {
    /// Warm buff granite (desert tors).
    Buff,
    /// Red and orange sandstone (canyon country).
    Red,
    /// Pale grey granite (domes, alpine).
    Grey,
    /// Dark weathered rock (talus, lone rocks).
    Dark,
}

impl RockTone {
    pub const ALL: [RockTone; 4] = [RockTone::Buff, RockTone::Red, RockTone::Grey, RockTone::Dark];
    pub fn index(self) -> usize {
        self as usize
    }
    /// Linear colour, gritty and mid-dark.
    pub fn rgb(self) -> [f32; 3] {
        match self {
            // [r43-land] As light as the rock painted on the slopes they
            // stand on (`climate::WildLook::rock`): a gray boulder was twice
            // as light as its own hill.
            RockTone::Buff => [0.235, 0.178, 0.126],
            RockTone::Red => [0.270, 0.135, 0.085],
            RockTone::Grey => [0.175, 0.166, 0.150],
            RockTone::Dark => [0.110, 0.101, 0.091],
        }
    }
}

/// One instance of a unit mesh: where, how big (x/z radius scale, height
/// scale), turned and tipped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RockPiece {
    pub shape: RockShape,
    pub tone: RockTone,
    pub at: Vec3,
    pub scale: Vec3,
    pub yaw: f32,
    /// Tilt about the x axis (radians): a block lying askew.
    pub tilt: f32,
}

/// A formation at a grid cell: its pieces.
#[derive(Clone, Debug, PartialEq)]
pub struct RockSpot {
    pub p: Vec2,
    pub formation: Formation,
    pub pieces: Vec<RockPiece>,
}

/// What the placement reads from the land.
pub struct RockInput<'a> {
    pub land: &'a Landscape,
    /// Half the side of the square to cover.
    pub half: f32,
    /// The drawn ground's height (what the pieces stand on).
    pub draw_y: &'a (dyn Fn(Vec2) -> f32 + Sync),
    /// Is the ground open here (no road, zone, lot or water)?
    pub clear: &'a (dyn Fn(Vec2) -> bool + Sync),
}

fn h01(seed: u64, i: i32, j: i32, salt: u64) -> f32 {
    let k = ((i as u32 as u64) << 32) | j as u32 as u64;
    (crate::hash::hash2_salted(k, seed, salt) >> 40) as f32 / (1u64 << 24) as f32
}

/// A low-frequency value noise in 0..1 from the cell hashes (no noise
/// crate state: the placement runs on threads).
fn patch(seed: u64, p: Vec2, scale: f32, salt: u64) -> f32 {
    let q = p / scale;
    let (i, j) = (q.x.floor() as i32, q.y.floor() as i32);
    let (fx, fy) = (q.x - i as f32, q.y - j as f32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (s(fx), s(fy));
    let a = h01(seed, i, j, salt);
    let b = h01(seed, i + 1, j, salt);
    let c = h01(seed, i, j + 1, salt);
    let d = h01(seed, i + 1, j + 1, salt);
    let top = a + (b - a) * u;
    let bot = c + (d - c) * u;
    top + (bot - top) * v
}

/// What the land offers at a point, for the choice of formation.
#[derive(Clone, Copy, Debug)]
struct Ground {
    slope: f32,
    /// A cliff within ~25 m uphill (0..1).
    cliff_above: f32,
    /// A cliff within ~40 m any way (0..1): a rim or a bench.
    cliff_near: f32,
    class: Option<LandClass>,
    /// Metres above the site's low ground.
    high: f32,
}

fn ground_at(land: &Landscape, p: Vec2) -> Ground {
    let slope = land.natural_slope(p);
    let up = land.uphill(p);
    let cliff = |q: Vec2| smoothstep(CLIFF_SLOPE * 0.9, ROCK_SLOPE, land.natural_slope(q));
    let cliff_above = [12.0, 24.0].iter().map(|d| cliff(p + up * *d)).fold(0.0f32, f32::max);
    let cliff_near = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].iter().map(|d| cliff(p + *d * 35.0)).fold(cliff_above, f32::max);
    Ground { slope, cliff_above, cliff_near, class: land.site_cover(p).map(|c| c.class), high: land.height(p) - land.base_level() }
}

/// The formation (if any) a cell grows, from its ground, the climate and
/// two hashes: `pick` (0..1) and the lithology patch `granite` (0..1).
fn choose(g: &Ground, arid: bool, cold: bool, pick: f32, granite: f32) -> Option<Formation> {
    use LandClass as L;
    // Nothing on a sheer face itself (it is the face).
    if g.slope > ROCK_SLOPE * 1.1 {
        return None;
    }
    // Talus: fallen blocks at the foot of a cliff.
    if g.cliff_above > 0.3 && g.slope < CLIFF_SLOPE {
        return (pick < 0.75 * g.cliff_above).then_some(Formation::Talus);
    }
    let bare = matches!(g.class, Some(L::Bare | L::Moss | L::Snow));
    let dry_open = matches!(g.class, Some(L::Bare | L::Shrub | L::Grass) | None);
    if arid && dry_open {
        // Canyon country: hoodoos on the benches by a rim, a butte now and
        // then out on the plateau's edge.
        if g.cliff_near > 0.25 {
            if pick < 0.07 {
                return Some(Formation::Butte);
            }
            return (pick < 0.45 * g.cliff_near).then_some(Formation::Hoodoos);
        }
        // Granite country (Joshua Tree): piles and tors in patches.
        if granite > 0.55 && g.slope < 0.6 {
            let t = (granite - 0.55) / 0.45;
            if pick < 0.06 * t {
                return Some(Formation::Tor);
            }
            if pick < 0.38 * t {
                return Some(Formation::BoulderPile);
            }
        }
        if bare && pick < 0.12 {
            return Some(Formation::Scattered);
        }
        return outcrop(g, pick);
    }
    // Wetter ranges: smooth domes on bare high ground, tors on ridges.
    if bare && g.high > 120.0 && g.slope < 0.45 && !cold {
        if pick < 0.035 {
            return Some(Formation::Dome);
        }
        if pick < 0.09 {
            return Some(Formation::Tor);
        }
    }
    if bare && pick < 0.2 {
        return Some(Formation::Scattered);
    }
    if g.class.is_none() && g.slope > 0.5 && pick < 0.08 {
        // A generated map's steep hillside: a rock or two.
        return Some(Formation::Scattered);
    }
    outcrop(g, pick)
}

/// [r43-land] Rock breaks through where a slope is steep, whatever grows around
/// it, but not in woods, fields or wet ground; loose stones lie below.
fn outcrop(g: &Ground, pick: f32) -> Option<Formation> {
    use LandClass as L;
    if matches!(g.class, Some(L::Trees | L::Crops | L::BuiltUp | L::Water | L::Wetland | L::Mangrove)) {
        return None;
    }
    // (Counted from the top of the hash, which the picks above leave free.)
    let roll = 0.8 - pick;
    let chance = 0.26 * smoothstep(0.30, 0.85, g.slope);
    if (0.0..chance).contains(&roll) {
        Some(Formation::Outcrop)
    } else {
        (0.0..chance + 0.07 * smoothstep(0.12, 0.35, g.slope)).contains(&roll).then_some(Formation::Scattered)
    }
}

/// The pieces of a formation at `p` standing at `y`.
fn pieces_of(f: Formation, p: Vec2, y: f32, seed: u64, i: i32, j: i32, arid: bool) -> Vec<RockPiece> {
    let r = |salt: u64| h01(seed, i, j, salt);
    let yaw = r(11) * std::f32::consts::TAU;
    let tone_dry = if arid { RockTone::Buff } else { RockTone::Grey };
    let mut out = Vec::new();
    let piece = |shape, tone, at: Vec3, scale: Vec3, yaw: f32, tilt: f32| RockPiece { shape, tone, at, scale, yaw, tilt };
    match f {
        Formation::Talus => {
            let n = 2 + (r(12) * 4.0) as usize;
            for k in 0..n {
                let a = r(20 + k as u64) * std::f32::consts::TAU;
                let d = r(30 + k as u64) * 7.0;
                let s = 0.6 + r(40 + k as u64) * 1.8;
                let q = p + Vec2::from_angle(a) * d;
                out.push(piece(RockShape::Block, if arid { RockTone::Red } else { RockTone::Dark }, Vec3::new(q.x, y - s * 0.3, q.y), Vec3::new(s, s * 0.8, s * 1.2), a, (r(50 + k as u64) - 0.5) * 0.6));
            }
        }
        Formation::Outcrop => {
            // Ribs of bedrock side by side, 2-6 m long, more than half of each
            // in the ground, all lying the same way.
            let n = 3 + (r(12) * 4.0) as usize;
            let along = Vec2::from_angle(yaw);
            let tone = if arid { RockTone::Buff } else if r(13) < 0.6 { RockTone::Grey } else { RockTone::Dark };
            for k in 0..n {
                let s = 1.1 + r(40 + k as u64).powi(2) * 2.6;
                let q = p + along * ((k as f32 - n as f32 * 0.5) * 2.3 + r(20 + k as u64)) + along.perp() * (r(30 + k as u64) - 0.5) * 5.0;
                out.push(piece(RockShape::Block, tone, Vec3::new(q.x, y - s * 0.55, q.y), Vec3::new(s * 1.35, s, s * 0.85), yaw + (r(50 + k as u64) - 0.5) * 0.5, (r(60 + k as u64) - 0.5) * 0.5));
            }
            for k in 0..2 {
                let s = 0.35 + r(70 + k) * 0.6;
                let q = p + Vec2::from_angle(r(80 + k) * std::f32::consts::TAU) * (3.0 + 5.0 * r(90 + k));
                out.push(piece(RockShape::Boulder, tone, Vec3::new(q.x, y - s * 0.35, q.y), Vec3::new(s, s * 0.8, s), yaw, 0.0));
            }
        }
        Formation::Scattered => {
            let s = 0.5 + r(12) * 1.4;
            out.push(piece(RockShape::Boulder, RockTone::Dark, Vec3::new(p.x, y - s * 0.25, p.y), Vec3::new(s, s * 0.7, s * 0.9), yaw, 0.0));
        }
        Formation::BoulderPile => {
            // Rounded boulders heaped together, 3-9 m each (Joshua
            // Tree's monzogranite piles stand 5-30 m).
            let n = 6 + (r(12) * 8.0) as usize;
            let mut top = Vec::new();
            for k in 0..n {
                let a = r(20 + k as u64) * std::f32::consts::TAU;
                let d = r(30 + k as u64) * 11.0;
                let s = 1.6 + r(40 + k as u64) * 3.0;
                let q = p + Vec2::from_angle(a) * d;
                top.push((q, s));
                out.push(piece(RockShape::Boulder, tone_dry, Vec3::new(q.x, y - s * 0.3, q.y), Vec3::new(s, s * 0.85, s), a, 0.0));
            }
            // One or two perched on top.
            for k in 0..(1 + (r(13) * 2.0) as usize) {
                let (q, s) = top[k % top.len()];
                let s2 = s * 0.7;
                out.push(piece(RockShape::Boulder, tone_dry, Vec3::new(q.x, y + s * 0.5, q.y), Vec3::new(s2, s2 * 0.85, s2), yaw + k as f32, 0.0));
            }
        }
        Formation::Tor => {
            // Stacked rounded blocks, 10-25 m high: a granite tor.
            let base = 4.5 + r(12) * 3.5;
            let mut at = y - base * 0.3;
            let mut s = base;
            let mut off = Vec2::ZERO;
            for k in 0..(3 + (r(13) * 3.0) as usize) {
                out.push(piece(RockShape::Boulder, tone_dry, Vec3::new(p.x + off.x, at, p.y + off.y), Vec3::new(s, s * 0.75, s * 0.9), yaw + k as f32 * 0.7, 0.0));
                // The next sits down into this one's rounded top.
                at += s * 0.6;
                s *= 0.74 + r(20 + k as u64) * 0.12;
                off += Vec2::from_angle(r(30 + k as u64) * std::f32::consts::TAU) * s * 0.25;
            }
            // Its own talus round its foot.
            for k in 0..3 {
                let q = p + Vec2::from_angle(r(40 + k) * std::f32::consts::TAU) * (base * 1.6 + r(50 + k) * 3.0);
                let s = 0.8 + r(60 + k) * 1.2;
                out.push(piece(RockShape::Boulder, tone_dry, Vec3::new(q.x, y - s * 0.3, q.y), Vec3::new(s, s * 0.7, s), yaw, 0.0));
            }
        }
        Formation::Hoodoos => {
            // A cluster of 2-6 hoodoos, 6-25 m tall (Bryce's run 1.5-45 m).
            let n = 2 + (r(12) * 5.0) as usize;
            for k in 0..n {
                let a = r(20 + k as u64) * std::f32::consts::TAU;
                let d = if k == 0 { 0.0 } else { 4.0 + r(30 + k as u64) * 9.0 };
                let q = p + Vec2::from_angle(a) * d;
                let h = 6.0 + r(40 + k as u64).powf(1.5) * 19.0;
                let w = h * (0.14 + r(50 + k as u64) * 0.08);
                out.push(piece(RockShape::Hoodoo, RockTone::Red, Vec3::new(q.x, y - 0.5, q.y), Vec3::new(w, h, w), a, 0.0));
            }
        }
        Formation::Butte => {
            // A small butte: 25-45 m tall, 20-45 m across its top.
            let h = 25.0 + r(12) * 20.0;
            let w = 10.0 + r(13) * 12.0;
            out.push(piece(RockShape::Butte, RockTone::Red, Vec3::new(p.x, y - 2.0, p.y), Vec3::new(w, h, w * (0.7 + r(14) * 0.5)), yaw, 0.0));
        }
        Formation::Dome => {
            // An exfoliation dome: 30-70 m across, 12-30 m proud.
            let w = 15.0 + r(12) * 20.0;
            let h = w * (0.4 + r(13) * 0.3);
            out.push(piece(RockShape::Dome, RockTone::Grey, Vec3::new(p.x, y - h * 0.15, p.y), Vec3::new(w, h, w * (0.75 + r(14) * 0.4)), yaw, 0.0));
        }
    }
    out
}

/// Every formation over the open land of `inp`, deterministic for `seed`:
/// [`rock_candidates`] then [`place_rocks`].
pub fn rock_spots(seed: u64, inp: &RockInput) -> Vec<RockSpot> {
    place_rocks(&rock_candidates(seed, inp.land, inp.half), inp.clear, inp.draw_y)
}

/// Every formation the land of a square `half` across holds, whether or
/// not its ground is clear, with its pieces standing at height 0. The
/// pieces are capped at [`MAX_ROCK_PIECES`] (lowest cell hash first)
/// here, before anything is cleared, so clearing ground for a road or a
/// lot only takes away the rocks on it: every other rock stays put. The
/// slow part (the land sampled over the whole map); it depends only on
/// the seed and the land, so the renderer keeps it between edits.
pub fn rock_candidates(seed: u64, land: &Landscape, half: f32) -> Vec<RockSpot> {
    if land.is_flat() {
        return Vec::new();
    }
    let arid = land.is_arid();
    let cold = matches!(land.params.climate, nd_sim::Climate::Arctic);
    let n = (half * 2.0 / ROCK_STEP) as i32;
    let rows: Vec<i32> = (0..n).collect();
    let threads = std::thread::available_parallelism().map_or(1, |t| t.get()).clamp(1, 6);
    let per = rows.len().div_ceil(threads).max(1);
    let mut found: Vec<(f32, RockSpot)> = std::thread::scope(|s| {
        let hs: Vec<_> = rows
            .chunks(per)
            .map(|chunk| {
                s.spawn(move || {
                    let mut out = Vec::new();
                    for &j in chunk {
                        for i in 0..n {
                            let jx = h01(seed, i, j, 1) - 0.5;
                            let jy = h01(seed, i, j, 2) - 0.5;
                            let p = Vec2::new(-half + (i as f32 + 0.5 + jx * 0.8) * ROCK_STEP, -half + (j as f32 + 0.5 + jy * 0.8) * ROCK_STEP);
                            let pick = h01(seed, i, j, 3);
                            // Cheap reject first: most cells hold nothing.
                            if pick > 0.8 || land.water_distance(p) < 8.0 {
                                continue;
                            }
                            let g = ground_at(land, p);
                            let granite = patch(seed, p, 420.0, 7);
                            let Some(f) = choose(&g, arid, cold, pick, granite) else { continue };
                            out.push((h01(seed, i, j, 4), RockSpot { p, formation: f, pieces: pieces_of(f, p, 0.0, seed, i, j, arid) }));
                        }
                    }
                    out
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().expect("rock rows")).collect()
    });
    let total: usize = found.iter().map(|(_, s)| s.pieces.len()).sum();
    if total > MAX_ROCK_PIECES {
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut n = 0;
        found.retain(|(_, s)| {
            n += s.pieces.len();
            n <= MAX_ROCK_PIECES
        });
    }
    found.sort_by(|a, b| (a.1.p.y, a.1.p.x).partial_cmp(&(b.1.p.y, b.1.p.x)).unwrap_or(std::cmp::Ordering::Equal));
    found.into_iter().map(|(_, s)| s).collect()
}

/// The candidates on clear ground (`clear`), lifted onto the drawn ground
/// (`draw_y` at each spot). Cheap: a test per spot.
pub fn place_rocks(cands: &[RockSpot], clear: &(dyn Fn(Vec2) -> bool + Sync), draw_y: &(dyn Fn(Vec2) -> f32 + Sync)) -> Vec<RockSpot> {
    cands
        .iter()
        .filter(|s| clear(s.p))
        .map(|s| {
            let y = draw_y(s.p);
            RockSpot { p: s.p, formation: s.formation, pieces: s.pieces.iter().map(|q| RockPiece { at: q.at + Vec3::Y * y, ..*q }).collect() }
        })
        .collect()
}

/// How a rock's shape is broken out of its smooth profile.
struct Cut {
    /// How far its surface swells and dips, a share of its radius.
    lump: f32,
    /// Flat faces split off it (joints), and how deep into it they lie.
    joints: usize,
    deep: f32,
    /// Bands of harder and softer rock over its height (0: none).
    bands: f32,
    salt: u64,
}

/// [r43-land] A rock around the y axis: `profile` is (radius, height) from the
/// bottom up, `sides` around; its surface swelled and dipped, split along flat
/// joints, shaded face by face, dark and earthy at its foot, streaked, in its
/// `tone`. (It was a smooth lathe-turned dome in one flat color.)
fn stone(profile: &[(f32, f32)], sides: usize, cut: &Cut, tone: [f32; 3]) -> MeshData {
    let h = |k: u64| h01(cut.salt, k as i32, 7, 3);
    let swell = |a: f32, y: f32, k: u64| {
        let f = |n: f32, m: f32, s: u64| (a * n + h(s) * 6.28 + (y * m + h(s + 1) * 6.28).sin() * 1.3).sin();
        f(2.0, 3.0, k) * 0.5 + f(3.0, 5.0, k + 2) * 0.32 + f(5.0, 8.0, k + 4) * 0.18
    };
    let mid = Vec3::Y * 0.42;
    let joints: Vec<(Vec3, f32)> = (0..cut.joints as u64)
        .map(|k| {
            let (a, up) = ((k as f32 + 0.6 * h(k + 40)) / cut.joints as f32 * std::f32::consts::TAU, 0.9 * h(k + 60) - 0.12);
            (Vec3::new(a.cos(), up, a.sin()).normalize(), 1.0 - cut.deep * (0.35 + 0.65 * h(k + 80)))
        })
        .collect();
    let split = |q: Vec3| {
        let mut d = q - mid;
        for (n, far) in &joints {
            // (The reach of the ellipsoid that way: rocks are 1 round, 0.6 up.)
            let over = d.dot(*n) - far * Vec3::new(n.x, n.y * 0.6, n.z).length();
            if over > 0.0 {
                d -= *n * over;
            }
        }
        mid + d
    };
    let rings: Vec<Vec<Vec3>> = profile
        .iter()
        .map(|&(r, y)| {
            (0..sides)
                .map(|k| {
                    let a = k as f32 / sides as f32 * std::f32::consts::TAU;
                    let j = 1.0 + swell(a, y * 4.0, 10) * cut.lump;
                    let q = Vec3::new(a.cos() * r * j, y, a.sin() * r * j);
                    if cut.joints > 0 { split(q) } else { q }
                })
                .collect()
        })
        .collect();
    let mut solid = MeshData::default();
    solid.strip(&rings, [1.0; 4]);
    // A cap, where the profile stops short of a point.
    if let Some(top) = rings.last().filter(|_| profile.last().is_some_and(|p| p.0 > 0.05)) {
        let c = top.iter().sum::<Vec3>() / sides as f32;
        for i in 0..sides {
            solid.tri_facing(top[i], top[(i + 1) % sides], c, Vec3::Y, [1.0; 4]);
        }
    }
    // Face by face: each triangle its own normal, softened a little.
    let mut m = MeshData::default();
    for (n, t) in solid.indices.chunks_exact(3).enumerate() {
        let q = [t[0], t[1], t[2]].map(|i| Vec3::from(solid.positions[i as usize]));
        let c = (q[0] + q[1] + q[2]) / 3.0;
        let mut flat = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or_zero();
        if flat == Vec3::ZERO {
            continue;
        }
        let round = Vec3::from(solid.normals[t[0] as usize]) + Vec3::from(solid.normals[t[1] as usize]) + Vec3::from(solid.normals[t[2] as usize]);
        if flat.dot(round) < 0.0 && flat.dot(c - Vec3::Y * c.y * 0.8) < 0.0 {
            flat = -flat;
        }
        let face = 0.88 + 0.24 * h01(cut.salt, n as i32 / 2, 11, 5);
        for p in q {
            let away = (p - mid).normalize_or(Vec3::Y);
            let normal = (flat * 0.72 + away * 0.28).normalize_or(flat);
            let a = p.z.atan2(p.x);
            let streak = 0.93 + 0.14 * swell(a * 2.0, p.y * 1.5, 30);
            let foot = smoothstep(-0.05, 0.38, p.y);
            let band = if cut.bands > 0.0 { [1.0, 0.76, 1.16][((p.y * cut.bands + 0.25 * swell(a, 0.0, 50)).floor() as i32).rem_euclid(3) as usize] } else { 1.0 };
            let k = face * streak * band * (0.62 + 0.38 * foot);
            let earthy = 0.35 * (1.0 - foot);
            m.positions.push(p.to_array());
            m.normals.push(normal.to_array());
            m.colors.push([(tone[0] * (1.0 - earthy) + 0.095 * earthy) * k, (tone[1] * (1.0 - earthy) + 0.074 * earthy) * k, (tone[2] * (1.0 - earthy) + 0.048 * earthy) * k, 1.0]);
            m.uvs.push([p.x + p.z, p.y]);
            let along = Vec3::Y.cross(normal).normalize_or(Vec3::X);
            m.tangents.push([along.x, along.y, along.z, 1.0]);
            m.indices.push(m.positions.len() as u32 - 1);
        }
    }
    m
}

/// The unit mesh of a shape in a tone at a level of detail (`far`: a few
/// triangles for the distance).
pub fn unit_mesh(shape: RockShape, tone: RockTone, far: bool) -> MeshData {
    let thin = |v: &[(f32, f32)]| if far { v.iter().step_by(2).copied().chain((v.len() % 2 == 0).then(|| v[v.len() - 1])).collect::<Vec<_>>() } else { v.to_vec() };
    let round = |near: usize, away: usize| if far { away } else { near };
    let rgb = tone.rgb();
    match shape {
        RockShape::Boulder => {
            let prof = [(0.60, -0.1), (0.86, 0.06), (0.98, 0.24), (1.0, 0.42), (0.93, 0.60), (0.76, 0.78), (0.50, 0.92), (0.24, 0.99), (0.04, 1.0)];
            stone(&thin(&prof), round(13, 6), &Cut { lump: 0.10, joints: 6, deep: 0.34, bands: 0.0, salt: 0xB0 }, rgb)
        }
        RockShape::Block => {
            let prof = [(0.92, -0.1), (1.0, 0.15), (1.0, 0.45), (0.95, 0.70), (0.80, 0.90), (0.52, 1.0), (0.04, 1.02)];
            stone(&thin(&prof), round(12, 5), &Cut { lump: 0.13, joints: 7, deep: 0.55, bands: 0.0, salt: 0xB1 }, rgb)
        }
        RockShape::Hoodoo => {
            // A bulging, necked column under a wider cap rock.
            let prof = [(1.0, 0.0), (0.82, 0.12), (0.6, 0.28), (0.72, 0.42), (0.5, 0.58), (0.62, 0.72), (0.42, 0.84), (1.05, 0.88), (0.95, 0.97), (0.35, 1.0)];
            stone(&thin(&prof), round(11, 5), &Cut { lump: 0.14, joints: 0, deep: 0.0, bands: 9.0, salt: 0xB2 }, rgb)
        }
        RockShape::Butte => {
            // A talus apron, steep walls, a flat cap.
            let prof = [(1.7, 0.0), (1.42, 0.09), (1.22, 0.18), (1.05, 0.3), (1.03, 0.42), (0.98, 0.55), (1.0, 0.68), (0.94, 0.8), (0.96, 0.97), (0.9, 1.0)];
            stone(&thin(&prof), round(22, 7), &Cut { lump: 0.12, joints: 0, deep: 0.0, bands: 6.0, salt: 0xB3 }, rgb)
        }
        RockShape::Dome => {
            let prof = [(1.05, -0.05), (1.02, 0.08), (0.99, 0.2), (0.93, 0.36), (0.88, 0.5), (0.77, 0.63), (0.68, 0.75), (0.5, 0.86), (0.33, 0.94), (0.16, 0.985), (0.02, 1.0)];
            stone(&thin(&prof), round(26, 8), &Cut { lump: 0.09, joints: 4, deep: 0.2, bands: 0.0, salt: 0xB4 }, rgb)
        }
    }
}

/// How many of each formation a list holds (for the status and tests).
pub fn formation_counts(spots: &[RockSpot]) -> std::collections::BTreeMap<Formation, usize> {
    let mut out = std::collections::BTreeMap::new();
    for s in spots {
        *out.entry(s.formation).or_insert(0) += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(slope: f32, cliff_above: f32, cliff_near: f32, class: Option<LandClass>, high: f32) -> Ground {
        Ground { slope, cliff_above, cliff_near, class, high }
    }

    fn share(f: impl Fn(f32) -> Option<Formation>, want: Formation) -> f32 {
        (0..1000).filter(|k| f(*k as f32 / 1000.0) == Some(want)).count() as f32 / 1000.0
    }

    #[test]
    fn talus_lies_at_the_foot_of_cliffs() {
        let foot = g(0.3, 1.0, 1.0, Some(LandClass::Bare), 30.0);
        assert!(share(|p| choose(&foot, true, false, p, 0.2), Formation::Talus) > 0.5);
        assert!(share(|p| choose(&foot, false, false, p, 0.9), Formation::Talus) > 0.5);
        // Nothing on the face itself.
        let face = g(2.0, 1.0, 1.0, Some(LandClass::Bare), 30.0);
        assert_eq!(choose(&face, true, false, 0.01, 0.9), None);
    }

    #[test]
    fn canyon_country_grows_hoodoos_and_buttes_granite_plains_grow_tors() {
        let rim = g(0.2, 0.0, 1.0, Some(LandClass::Bare), 300.0);
        assert!(share(|p| choose(&rim, true, false, p, 0.2), Formation::Hoodoos) > 0.25);
        assert!(share(|p| choose(&rim, true, false, p, 0.2), Formation::Butte) > 0.03);
        let plain = g(0.1, 0.0, 0.0, Some(LandClass::Shrub), 40.0);
        assert!(share(|p| choose(&plain, true, false, p, 0.95), Formation::BoulderPile) > 0.2);
        assert!(share(|p| choose(&plain, true, false, p, 0.95), Formation::Tor) > 0.03);
        // No hoodoos without arid country, no tors off the granite.
        assert_eq!(share(|p| choose(&rim, false, false, p, 0.2), Formation::Hoodoos), 0.0);
        assert_eq!(share(|p| choose(&plain, true, false, p, 0.1), Formation::Tor), 0.0);
    }

    /// [r43-land] Bedrock breaks through steep slopes, not level ground, woods
    /// or fields; and no gray rock is lighter than the painted rock by more
    /// than a third.
    #[test]
    fn steep_slopes_show_their_rock() {
        for arid in [true, false] {
            let steep = g(0.8, 0.0, 0.0, Some(LandClass::Grass), 200.0);
            assert!(share(|p| choose(&steep, arid, false, p, 0.2), Formation::Outcrop) > 0.12, "arid {arid}");
            for class in [LandClass::Trees, LandClass::Crops] {
                assert_eq!(share(|p| choose(&g(0.8, 0.0, 0.0, Some(class), 200.0), arid, false, p, 0.2), Formation::Outcrop), 0.0);
            }
            assert_eq!(share(|p| choose(&g(0.1, 0.0, 0.0, Some(LandClass::Grass), 200.0), arid, false, p, 0.2), Formation::Outcrop), 0.0);
        }
        let painted = crate::climate::look(nd_sim::Climate::Temperate).wild.rock;
        assert!(RockTone::Grey.rgb()[1] < painted[1] * 1.33);
    }

    #[test]
    fn domes_stand_on_bare_high_ground_of_wetter_ranges() {
        let high = g(0.2, 0.0, 0.0, Some(LandClass::Bare), 400.0);
        assert!(share(|p| choose(&high, false, false, p, 0.5), Formation::Dome) > 0.02);
        let low = g(0.2, 0.0, 0.0, Some(LandClass::Grass), 20.0);
        assert_eq!(share(|p| choose(&low, false, false, p, 0.5), Formation::Dome), 0.0);
        // Forests and fields hold no rocks.
        let wood = g(0.2, 0.0, 0.0, Some(LandClass::Trees), 300.0);
        assert!((0..100).all(|k| choose(&wood, false, false, k as f32 / 100.0, 0.5).is_none()));
    }

    #[test]
    fn pieces_are_deterministic_and_sized_like_the_real_things() {
        let a = pieces_of(Formation::Hoodoos, Vec2::new(10.0, 20.0), 5.0, 7, 3, 4, true);
        let b = pieces_of(Formation::Hoodoos, Vec2::new(10.0, 20.0), 5.0, 7, 3, 4, true);
        assert_eq!(a, b);
        assert!(a.iter().all(|p| p.shape == RockShape::Hoodoo && (6.0..=25.0).contains(&p.scale.y)));
        let tor = pieces_of(Formation::Tor, Vec2::ZERO, 0.0, 7, 1, 1, true);
        let top = tor.iter().map(|p| p.at.y + p.scale.y).fold(0.0f32, f32::max);
        assert!((6.0..=30.0).contains(&top), "a tor 10-25 m high: {top}");
    }

    #[test]
    fn clearing_ground_takes_only_the_rocks_on_it() {
        let cands: Vec<RockSpot> = (0..40)
            .map(|k| {
                let p = Vec2::new(k as f32 * 22.0, 5.0);
                RockSpot { p, formation: Formation::Tor, pieces: pieces_of(Formation::Tor, p, 0.0, 7, k, 0, false) }
            })
            .collect();
        let all = place_rocks(&cands, &|_| true, &|p| p.x * 0.1);
        let some = place_rocks(&cands, &|p| !(100.0..300.0).contains(&p.x), &|p| p.x * 0.1);
        assert_eq!(all.len(), 40);
        assert!(some.len() < all.len());
        // Every rock left is exactly where it was, lifted onto the ground.
        assert!(some.iter().all(|s| all.contains(s)));
        assert!((all[3].pieces[0].at.y - (cands[3].pieces[0].at.y + all[3].p.x * 0.1)).abs() < 1e-4);
    }

    #[test]
    fn unit_meshes_have_a_cheap_far_level() {
        for s in RockShape::ALL {
            let near = unit_mesh(s, RockTone::Grey, false);
            let far = unit_mesh(s, RockTone::Grey, true);
            // [r43-land] A broken surface, not one smooth color.
            let light = |m: &MeshData| m.colors.iter().fold((f32::MAX, 0.0f32), |(a, b), c| (a.min(c[1]), b.max(c[1])));
            let (lo, hi) = light(&near);
            assert!(hi > lo * 1.35, "{s:?}: {lo}..{hi}");
            assert!(!near.indices.is_empty() && !far.indices.is_empty(), "{s:?}");
            assert!(far.indices.len() < near.indices.len(), "{s:?}: far {} near {}", far.indices.len(), near.indices.len());
        }
    }
}
