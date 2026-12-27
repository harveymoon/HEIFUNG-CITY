//! The fishing boats, built as the district their port stands in builds, in
//! four ways: a junk with a high stern and battened sails, a small wooden
//! boat with its wheelhouse aft, a steam drifter with a funnel, a steel
//! trawler with a high bow and a gantry; and the sampans that lie about the
//! junks. All of the ship kind's one size.

use super::decks::*;
use super::hull::*;
use super::kit::*;
use super::light::{lit, shine};
use super::model::*;
use super::plating;
use super::sheet::*;
use crate::color::{mix, mul, rgba};
use crate::hash::hash2;
use crate::people::BENCH_SEAT;
use crate::surface::{Geometry, Lod, Surface};
use glam::Vec3;
use nd_sim::livery::{Livery, Paint};
use std::f32::consts::PI;

/// How many paints the fishing boats of a look come in.
pub const FISHING_PAINTS: u8 = 4;

/// How a look's fishing boats are built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Build {
    Junk,
    Wooden,
    Drifter,
    Steel,
}

pub fn fishing_build(l: Livery) -> Build {
    match l {
        Livery::Kowloon => Build::Junk,
        Livery::Harbor | Livery::Solar | Livery::Patchwork => Build::Wooden,
        Livery::Steam | Livery::Empire => Build::Drifter,
        Livery::Plain | Livery::Glass | Livery::Neon => Build::Steel,
    }
}

/// A fishing boat of a look, in one of its [`FISHING_PAINTS`].
pub fn fishing_boat(l: Livery, paint: u8) -> BoatModel {
    let p = l.paint();
    shine(match fishing_build(l) {
        Build::Junk => junk(&p, paint),
        Build::Wooden => wooden(l, &p, paint),
        Build::Drifter => drifter(l, &p, paint),
        Build::Steel => steel(l, &p, paint),
    })
}

const NETS: [Rgb; 4] = [[0.050, 0.150, 0.110], [0.045, 0.105, 0.200], [0.240, 0.115, 0.045], [0.150, 0.130, 0.090]];

/// The parts of its work every fishing boat has: the booms, the nets, the
/// warps, floats.
struct Gear {
    /// Where the booms are hinged on their mast, how high that reaches, how
    /// long they are.
    at: Vec3,
    top: f32,
    boom: f32,
    /// The rail the nets go over, and the deck there.
    stern: Vec3,
    deck: f32,
    /// Where the net that is not hung up lies in a heap, and how big.
    heap: (Vec3, f32),
    wood: Rgb,
    net: Rgb,
}

/// A net spread from one line to another with as many points.
fn net(g: &mut Geometry, a: &[Vec3], z: &[Vec3], rows: usize, color: Rgb) {
    g.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        let c = rgba(color);
        for (p, q) in a.iter().zip(z) {
            m.wire(*p, *q, 0.12, 0.012, c);
        }
        for r in 1..rows {
            let t = r as f32 / rows as f32;
            let sag = 0.12 * 4.0 * t * (1.0 - t);
            let line: Vec<Vec3> = a.iter().zip(z).map(|(p, q)| p.lerp(*q, t) - Vec3::Y * sag).collect();
            line.windows(2).for_each(|w| m.wire(w[0], w[1], 0.03, 0.010, c));
        }
    });
}

/// A heap of net on a deck.
fn heap(g: &mut Geometry, at: Vec3, r: f32, color: Rgb, seed: u64) {
    let m = g.part(Surface::Tarp);
    for k in 0..3u64 {
        let n = hash2(seed, k);
        let o = Vec3::new((n % 100) as f32 * 0.008 - 0.4, 0.0, (n >> 8 & 63) as f32 * 0.010 - 0.32) * r;
        let s = r * (0.62 + (n >> 16 & 31) as f32 * 0.010);
        // Its lumps lean on one another.
        let q = |up: f32| at + o * (1.0 - 0.5 * up) + Vec3::Y * s * up;
        swept(m, &[(at + o - Vec3::Y * 0.02, s), (q(0.34), s * 0.92), (q(0.60), s * 0.58), (q(0.70), 0.02)], 9, mul(color, 0.85 + 0.12 * k as f32));
    }
    g.lod(Lod::Near, |g| {
        for k in 0..5u64 {
            let n = hash2(seed ^ 0xF1, k);
            let (z, x) = (k as f32 * 1.26 + (n % 100) as f32 * 0.008).sin_cos();
            let on = stood(g, at + Vec3::new(x, 0.0, z) * r * (0.25 + (n >> 8 & 63) as f32 * 0.008) + Vec3::Y * r, 0.0);
            buoy(g, on + Vec3::Y * 0.045, 0.075, [0.70, 0.20, 0.03]);
        }
    });
}

fn buoy(g: &mut Geometry, at: Vec3, r: f32, color: Rgb) {
    swept(g.part(Surface::Matte), &[(at - Vec3::Y * r, 0.0), (at - Vec3::Y * r * 0.5, r * 0.87), (at + Vec3::Y * r * 0.5, r * 0.87), (at + Vec3::Y * r, 0.0)], 7, color);
}

impl Gear {
    fn fit(&self, b: &mut BoatModel) {
        let (at, wood) = (self.at, self.wood);
        // Out: the booms swung to both sides, the warps down into the sea
        // astern, the net's floats behind them.
        let g = b.when(When::NetsOut);
        for s in [-1.0f32, 1.0] {
            let tip = at + Vec3::new(-0.5, 1.5, s * self.boom);
            pole(g.part(Surface::Trim), (at + Vec3::Z * 0.05 * s, 0.085), (tip, 0.05), 6, wood);
            let sea = Vec3::new(self.stern.x - 9.0, -0.05, s * (self.boom + 1.0));
            let m = g.part(Surface::Matte);
            m.wire(tip, sea, 0.5, 0.022, rgba(STEEL));
            m.wire(Vec3::new(at.x, self.top - 0.3, 0.0), tip, 0.05, 0.016, rgba(STEEL));
            m.wire(self.stern + Vec3::Z * 0.8 * s, Vec3::new(self.stern.x - 6.0, -0.05, s * 1.6), 0.2, 0.022, rgba(ROPE));
        }
        let wide = self.boom + 1.0;
        for k in 0..=14 {
            let t = k as f32 / 7.0 - 1.0;
            buoy(g, Vec3::new(self.stern.x - 9.0 - 6.5 * (1.0 - t * t), 0.03, t * wide), 0.16, if k % 5 == 0 { [0.72, 0.72, 0.66] } else { [0.72, 0.19, 0.025] });
        }
        // Over the rail the net's own end, wet.
        let row = |x: f32, y: f32, w: f32| -> Vec<Vec3> { (0..=6).map(|k| Vec3::new(x, y, w * (k as f32 / 3.0 - 1.0))).collect() };
        net(g, &row(self.stern.x + 0.6, self.stern.y + 0.10, 1.1), &row(self.stern.x - 1.6, -0.10, 1.4), 6, self.net);

        // In: the booms topped up, the net on them to dry, the rest in a heap.
        let g = b.when(When::NetsIn);
        let peak = |s: f32| Vec3::new(at.x - self.boom * 0.55, (at.y + self.boom * 0.80).min(self.top - 0.2), s * 0.85);
        for s in [-1.0f32, 1.0] {
            pole(g.part(Surface::Trim), (at + Vec3::Z * 0.05 * s, 0.085), (peak(s), 0.05), 6, wood);
            g.part(Surface::Matte).wire(Vec3::new(at.x, self.top - 0.3, 0.0), peak(s), 0.03, 0.016, rgba(STEEL));
        }
        let hang: Vec<Vec3> = (0..=8).map(|k| (at + Vec3::Y * 0.7).lerp(peak(1.0), 0.25 + 0.75 * k as f32 / 8.0)).collect();
        let low: Vec<Vec3> = hang.iter().map(|q| Vec3::new(q.x - 0.25, self.deck + 0.95 + 0.10 * (q.x * 3.0).sin(), q.z + 0.45)).collect();
        net(g, &hang, &low, 8, self.net);
        heap(g, self.heap.0, self.heap.1, self.net, 5);
    }
}

/// A box to sit on and the place on it, facing `yaw`.
fn mender(b: &mut BoatModel, at: Vec3, yaw: f32, wood: Rgb) {
    b.geo.part(Surface::Wood).boxed(at + Vec3::Y * BENCH_SEAT * 0.5, Vec3::new(0.44, BENCH_SEAT, 0.56), yaw, rgba(wood));
    b.places.push(Place { at, yaw, post: Post::Mend });
}

/// Where the crew stand to haul, looking aft over the rail.
fn haulers(b: &mut BoatModel, x: f32, y: f32, z: f32) {
    for s in [1.0f32, -1.0] {
        b.places.push(Place { at: Vec3::new(x, y, z * s), yaw: PI - 0.25 * s, post: Post::Haul });
    }
}

/// The boxes a port's catch is landed in, their paints.
const BOXES: [Rgb; 4] = [[0.030, 0.125, 0.300], [0.480, 0.170, 0.020], [0.520, 0.520, 0.480], [0.040, 0.220, 0.130]];

/// A box of fish on ice, its foot at `at`.
fn fish_box(g: &mut Geometry, at: Vec3, yaw: f32, r: u64) {
    let (l, w, h) = (0.74f32, 0.48f32, 0.25f32);
    let paint = BOXES[(r % 4) as usize];
    g.part(Surface::Matte).boxed(at + Vec3::Y * h * 0.5, Vec3::new(l, h, w), yaw, rgba(paint));
    g.lod(Lod::Near, |g| {
        // Its rim, and what lies in it, level with the rim.
        let (f, side) = ahead(yaw);
        let m = g.part(Surface::Matte);
        for s in [-1.0f32, 1.0] {
            m.boxed(at + side * s * (w * 0.5 - 0.015) + Vec3::Y * (h + 0.025), Vec3::new(l, 0.05, 0.03), yaw, rgba(mul(paint, 1.2)));
            m.boxed(at + f * s * (l * 0.5 - 0.015) + Vec3::Y * (h + 0.025), Vec3::new(0.03, 0.05, w - 0.06), yaw, rgba(mul(paint, 1.2)));
        }
        m.boxed(at + Vec3::Y * (h + 0.012), Vec3::new(l - 0.06, 0.024, w - 0.06), yaw, rgba([0.50, 0.54, 0.57]));
        for k in 0..5u64 {
            let n = hash2(r, k);
            let q = at + f * (-0.24 + 0.12 * k as f32) + side * ((n % 9) as f32 * 0.02 - 0.08) + Vec3::Y * (h + 0.034);
            let nose = (side + f * ((n >> 8 & 7) as f32 * 0.08 - 0.28)) * if n & 1024 == 0 { 0.13 } else { -0.13 };
            swept(g.part(Surface::Matte), &[(q - nose, 0.008), (q - nose * 0.4, 0.026), (q + nose * 0.5, 0.024), (q + nose, 0.0)], 5, [0.26, 0.30, 0.33]);
        }
    });
}

/// Boxes `n` along `f` from `at`, `wide` abreast and `high` up, a quarter of
/// them there at each quarter of a day's catch ([`When::Laden`]).
fn stow(b: &mut BoatModel, at: Vec3, [n, wide, high]: [usize; 3], seed: u64) {
    let all = n * wide * high;
    for k in 0..all {
        let (up, rest) = (k / (n * wide), k % (n * wide));
        let r = hash2(seed, k as u64);
        let q = at + Vec3::new(0.80 * (rest / wide) as f32, 0.302 * up as f32, 0.54 * ((rest % wide) as f32 - (wide as f32 - 1.0) * 0.5));
        fish_box(b.when(When::Laden((k * 4 / all) as u8 + 1)), q, ((r >> 8 & 15) as f32 - 7.5) * 0.006, r >> 16);
    }
}

/// The boxes landed on the quay beside a boat that unloads, on two pallets:
/// foot at y 0, along x.
pub fn landed_boxes() -> BoatModel {
    let mut b = BoatModel::default();
    for (k, x) in [-1.4f32, 1.4].into_iter().enumerate() {
        let at = Vec3::new(x, 0.0, 0.0);
        let m = b.when(When::Laden(k as u8 * 2 + 1)).part(Surface::Wood);
        for z in [-0.62f32, 0.0, 0.62] {
            m.boxed(at + Vec3::new(0.0, 0.05, z), Vec3::new(2.45, 0.10, 0.10), 0.0, rgba([0.23, 0.16, 0.085]));
        }
        for i in 0..7 {
            m.boxed(at + Vec3::new(-1.12 + i as f32 * 0.373, 0.115, 0.0), Vec3::new(0.20, 0.03, 1.40), 0.0, rgba([0.28, 0.20, 0.11]));
        }
        for i in 0..24usize {
            let (up, rest) = (i / 6, i % 6);
            let r = hash2(77 + k as u64, i as u64);
            let q = at + Vec3::new(-0.80 + 0.80 * (rest / 2) as f32, 0.13 + 0.302 * up as f32, if rest % 2 == 0 { -0.29 } else { 0.29 });
            fish_box(b.when(When::Laden((k * 2 + i / 12) as u8 + 1)), q, ((r >> 8 & 15) as f32 - 7.5) * 0.008, r >> 16);
        }
    }
    b
}

/// A winch across the deck: a drum between two cheeks with warp on it.
fn winch(b: &mut BoatModel, at: Vec3, wide: f32, paint: Rgb) {
    let m = b.geo.part(Surface::Matte);
    for s in [-1.0f32, 1.0] {
        m.boxed(at + Vec3::new(0.0, 0.36, wide * 0.5 * s), Vec3::new(0.52, 0.72, 0.10), 0.0, rgba(paint));
    }
    swept(m, &[(at + Vec3::new(0.0, 0.46, -wide * 0.5), 0.24), (at + Vec3::new(0.0, 0.46, wide * 0.5), 0.24)], 12, mul(ROPE, 0.55));
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        for s in [-1.0f32, 0.0, 1.0] {
            ring(m, at + Vec3::new(0.0, 0.46, wide * 0.46 * s), Vec3::Z, 0.285, 0.05, 0.7, [16, 6], |_| paint);
        }
        rod(m, at + Vec3::new(0.0, 0.46, -wide * 0.5 - 0.35), at + Vec3::new(0.0, 0.46, wide * 0.5 + 0.35), 0.05, 7, STEEL);
    });
}

/// How bright a lamp to work by is.
const WORK: f32 = 0.080;

/// One battened sail about a mast at `x`: its throat and peak, foot and size
/// told by `high` (the peak) and `chord`. Set, and rolled up along its boom.
fn battens(b: &mut BoatModel, x: f32, foot: f32, high: f32, chord: f32, cloth: Rgb, seed: u64) {
    let n = 6usize;
    // The luff from tack to throat and the leech from clew to peak: a batten
    // joins them at each step, steeper the higher it stands.
    let luff = |t: f32| Vec3::new(x + chord * 0.26 * (1.0 - 0.35 * t), foot + (high - foot) * 0.74 * t, 0.0);
    let leech = |t: f32| Vec3::new(x - chord * (0.74 + 0.16 * (t * PI).sin() - 0.36 * t * t), foot + 0.25 + (high - foot - 0.25) * t, 0.0);
    // Sheeted out a little, filled between the battens.
    let sheeted = |q: Vec3, belly: f32| { let d = (x - q.x) * 0.20; Vec3::new(q.x, q.y, d + belly) };
    let g = b.when(When::UnderWay);
    for k in 0..n {
        let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
        let r = hash2(seed, k as u64);
        let tone = if r % 5 == 0 { mix(cloth, [0.42, 0.36, 0.26], 0.55) } else { mul(cloth, 0.86 + (r >> 8 & 31) as f32 * 0.008) };
        for (f, o) in [(1.0f32, 0.008f32), (-1.0, -0.008)] {
            let rows: Vec<Vec<Vec3>> = (0..=3).map(|i| { let u = i as f32 / 3.0; let t = t0 + (t1 - t0) * u; (0..=5).map(|c| { let v = c as f32 / 5.0; sheeted(luff(t).lerp(leech(t), v), 0.11 * (u * PI).sin() * (v * PI).sin() + o) }).collect() }).collect();
            sheet(g.part(Surface::Tarp), &rows, Grain::Along, |_| Vec3::Z * f, |_, _, _| mul(tone, if f > 0.0 { 1.0 } else { 0.8 }));
        }
    }
    let m = g.part(Surface::Trim);
    for k in 0..=n {
        let t = k as f32 / n as f32;
        let r = if k == 0 || k == n { 0.055 } else { 0.028 };
        rod(m, sheeted(luff(t) + Vec3::X * 0.12, 0.0), sheeted(leech(t) - Vec3::X * 0.12, 0.0), r, 5, [0.30, 0.19, 0.09]);
    }
    g.lod(Lod::Near, |g| {
        // A sheet from each batten's end down to the deck.
        for k in 0..n {
            g.part(Surface::Matte).wire(sheeted(leech(k as f32 / n as f32), 0.0), Vec3::new(x - chord * 0.80, foot - 0.6, 0.35), 0.1, 0.010, rgba(ROPE));
        }
    });
    // Down: the cloth in folds between its battens on the boom.
    let g = b.when(When::AtRest);
    let (a, z) = (luff(0.0) + Vec3::X * 0.1, leech(0.0) + Vec3::new(-0.1, -0.02, 0.0));
    let along = |t: f32| a.lerp(z, t);
    let roll: Vec<(Vec3, f32)> = (0..=8).map(|k| k as f32 / 8.0).map(|t| (along(t) + Vec3::Y * 0.18, 0.05 + 0.17 * (t * PI).sin().max(0.0).sqrt())).collect();
    swept(g.part(Surface::Tarp), &roll, 8, mul(cloth, 0.9));
    let m = g.part(Surface::Trim);
    for k in 0..4 {
        let o = Vec3::new(0.0, 0.02 + 0.12 * k as f32, 0.13 * if k % 2 == 0 { 1.0 } else { -1.0 });
        rod(m, along(0.0) + o, along(1.0) + o, 0.026, 5, [0.30, 0.19, 0.09]);
    }
    g.lod(Lod::Near, |g| {
        for t in [0.18f32, 0.42, 0.66, 0.86] {
            ring(g.part(Surface::Matte), along(t) + Vec3::Y * 0.18, (z - a).normalize(), 0.24, 0.018, 1.0, [10, 4], |_| ROPE);
        }
    });
}

/// The working junk: planked, square at both ends, its stern high over a
/// cabin, a mat roof over the steersman. Two of its paints still carry
/// battened sails, tan or red; all have a motor.
fn junk(p: &Paint, paint: u8) -> BoatModel {
    let mut b = BoatModel::default();
    let h = Hull {
        len: 14.6,
        beam: 4.7,
        draft: 1.3,
        deck: 0.98,
        waist: 0.80,
        bow: End { full: 3.2, round: 0.60, square: 0.34, rake: 2.1, rise: 1.15 },
        stern: End { full: 5.5, round: 0.50, square: 0.66, rake: 0.8, rise: 0.75 },
    };
    // Oiled teak gone brown and gray, each boat its own way.
    let teak: Rgb = [[0.150, 0.088, 0.048], [0.115, 0.066, 0.038], [0.200, 0.135, 0.084], [0.140, 0.100, 0.068]][paint as usize % 4];
    let edge: Rgb = [p.body, [0.300, 0.050, 0.032], [0.040, 0.105, 0.165], [0.330, 0.225, 0.070]][paint as usize % 4];
    let skin = [
        (At::Water(-1.3), [0.13, 0.045, 0.03]),
        (At::Water(-0.5), [0.13, 0.045, 0.03]),
        (At::Water(0.04), [0.13, 0.045, 0.03]),
        (At::Water(0.18), SOOT),
        (At::Water(0.18), teak),
        (At::Water(0.55), teak),
        (At::Deck(-0.22), teak),
        (At::Deck(-0.22), edge),
        (At::Deck(0.0), edge),
    ];
    h.clad(b.geo.part(Surface::Siding), 26, &skin, Grain::Up, Wear { grime: 0.9, streak: DAMP, seed: 0x3A2 + paint as u64 });
    h.floor(b.geo.part(Surface::Wood), 26, 0.0, 0.03, mul(teak, 0.9));
    fitted(&mut b.geo, Surface::Trim, |m| h.strake(m, 26, -0.28, 0.12, 0.10, mul(teak, 0.6)));
    // A low bulwark, higher forward; the bow's beam with its anchor.
    for s in [1.0f32, -1.0] {
        let line = h.side(s, -2.6, 6.7, 0.04, 0.0, 0.7);
        plate(&mut b.geo, Surface::Siding, &line, 0.42, 0.05, Grain::Up, [teak, mul(teak, 0.8)]);
        fitted(&mut b.geo, Surface::Trim, |m| bar(m, &moved(&line, -0.025, 0.0), 0.12, 0.42, 0.05, edge));
        for x in [-4.6f32, -1.2, 2.2] {
            tire(&mut b.geo, h.side(s, x - 0.01, x + 0.01, 0.0, 0.0, 1.0)[0] + Vec3::new(0.0, -0.28, 0.08 * s), Vec3::Z * s, 0.30);
        }
        // An eye to find the way by.
        let q = h.skin(0.80, 0.98, s);
        let out = (h.skin(0.80, 0.98, s) - h.skin(0.80, 0.98, 0.0)).normalize_or(Vec3::Z * s) * 0.9 + Vec3::X * 0.35;
        b.geo.lod(Lod::Mid, |g| {
            let m = g.part(Surface::Matte);
            swept(m, &[(q + out * 0.01, 0.17), (q + out * 0.05, 0.16), (q + out * 0.05, 0.0)], 12, WHITISH);
            swept(m, &[(q + out * 0.052, 0.085), (q + out * 0.075, 0.075), (q + out * 0.075, 0.0)], 10, SOOT);
        });
        bitts(&mut b, Vec3::new(6.1, h.sheer(6.1) + 0.03, 0.55 * s), 0.0);
        bitts(&mut b, Vec3::new(-2.35, h.deck + 0.05, 1.75 * s), 0.0);
    }
    b.geo.part(Surface::Trim).boxed(Vec3::new(6.78, h.sheer(7.0) + 0.24, 0.0), Vec3::new(0.24, 0.44, 2.0 * h.half(6.7)), 0.0, rgba(edge));

    // ── the cabin under the high stern ──
    let poop = 2.62f32;
    let wide = |x: f32| h.half(x) - 0.05;
    let stern = Plan { x: [-7.1, -2.9], ends: [(0.25, 0.9), (0.10, 0.98)], wide: &wide };
    let foot = stern.line(1.0);
    let away = outward(&foot);
    // Its sides flare out to the deck over it.
    let top: Vec<Vec3> = foot.iter().zip(&away).map(|(q, a)| Vec3::new(q.x, poop - 0.10, q.z) + Vec3::new(a.x * if a.x < 0.0 { 0.35 } else { 0.0 }, 0.0, a.z * 0.10)).collect();
    sheet(b.geo.part(Surface::Siding), &[foot.clone(), top.clone()], Grain::Along, |c| away[c], |_, _, _| teak);
    // The stern's own paint, over its boards.
    let aft: Vec<usize> = (0..foot.len()).filter(|&k| foot[k].x < -7.09).collect();
    let paint_on = |line: &[Vec3], y: f32| -> Vec<Vec3> { aft.iter().map(|&k| line[k] - Vec3::X * 0.015 + Vec3::Y * y).collect() };
    sheet(b.geo.part(Surface::Siding), &[paint_on(&foot, 0.45), paint_on(&top, -0.02)], Grain::Along, |_| -Vec3::X, |_, _, _| edge);
    b.geo.part(Surface::Wood).cap(&moved(&top, 0.0, 0.10)[..top.len() - 1], Vec3::Y, rgba(mul(teak, 0.95)));
    sheet(b.geo.part(Surface::Trim), &[top.clone(), moved(&top, 0.0, 0.10)], Grain::Along, |c| away[c], |_, _, _| edge);
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Trim);
        // The cabin's door and two shuttered ports a side.
        m.boxed(Vec3::new(-2.88, 1.75, 0.55), Vec3::new(0.05, 1.40, 0.72), 0.0, rgba(mul(teak, 0.5)));
        for s in [-1.0f32, 1.0] {
            for x in [-4.2f32, -5.6] {
                m.boxed(Vec3::new(x, 1.88, (wide(x) + 0.07) * s), Vec3::new(0.62, 0.46, 0.05), 0.0, rgba(edge));
            }
        }
    });
    let rim = moved(&top, -0.06, 0.10);
    let back: Vec<Vec3> = rim.iter().copied().filter(|q| q.x < -3.3).collect();
    // (The rail starts and ends at the ladder.)
    let split = back.windows(2).position(|w| w[0].distance(w[1]) > 1.5);
    let back: Vec<Vec3> = match split { Some(k) => back[k + 1..].iter().chain(&back[..=k]).copied().collect(), None => back };
    rail(&mut b.geo, &back, 0.62, 2, 0.9, mul(teak, 0.8), edge);
    stairs(&mut b.geo, Vec3::new(-1.7, 1.02, -0.95), Vec3::new(-2.85, poop, -0.95), 0.6, teak, mul(teak, 0.7));
    // The mat roof over it, arched.
    let arch = |x: f32, r: f32| -> Vec<Vec3> { (0..=8).map(|k| k as f32 / 8.0 * PI).map(|a| Vec3::new(x, 4.30 + 0.62 * a.sin() * r, 1.92 * a.cos() * r)).collect() };
    let mat: Rgb = [[0.36, 0.27, 0.14], p.canvas, [0.09, 0.20, 0.42], [0.30, 0.25, 0.17]][paint as usize % 4];
    let rows = [arch(-7.3, 1.0), arch(-5.2, 1.0), arch(-3.1, 1.0)];
    sheet(b.geo.part(Surface::Tarp), &rows, Grain::Up, |_| Vec3::Y, |_, _, _| mat);
    let under = [arch(-7.3, 0.985), arch(-5.2, 0.985), arch(-3.1, 0.985)];
    sheet(b.geo.part(Surface::Tarp), &under, Grain::Up, |_| -Vec3::Y, |_, _, _| mul(mat, 0.55));
    for (x, s) in [(-7.0f32, 1.0f32), (-7.0, -1.0), (-3.3, 1.0), (-3.3, -1.0)] {
        b.geo.part(Surface::Trim).beam(Vec3::new(x, poop, 1.74 * s), Vec3::new(x, 4.40, 1.88 * s), 0.08, rgba(teak));
    }
    helm(&mut b, Vec3::new(-5.35, poop + 0.01, 0.0), 0.0, teak, mul(teak, 0.8));
    // The motor's exhaust, up through the poop's edge.
    let pipe = Vec3::new(-3.4, poop, 1.35);
    swept(b.geo.part(Surface::Rust), &[(pipe, 0.07), (pipe + Vec3::Y * 2.5, 0.07)], 7, [0.10, 0.06, 0.045]);

    // ── amidships ──
    let deck = h.deck + 0.03;
    b.geo.part(Surface::Wood).boxed(Vec3::new(2.9, deck + 0.22, 0.0), Vec3::new(2.2, 0.44, 1.7), 0.0, rgba(mul(teak, 1.1)));
    winch(&mut b, Vec3::new(-0.75, deck, 0.0), 1.3, edge);
    stow(&mut b, Vec3::new(0.35, deck, -1.40), [3, 2, 2], paint as u64);
    heap(&mut b.geo, Vec3::new(5.0, h.sheer(5.0) + 0.02, 0.1), 0.62, NETS[paint as usize % 4], paint as u64);
    let sails = paint % 4 < 2;
    let main = 8.55f32;
    pole(b.geo.part(Surface::Trim), (Vec3::new(1.0, deck, 0.0), 0.15), (Vec3::new(0.85, main, 0.0), 0.07), 8, mul(teak, 1.25));
    if sails {
        let cloth = if paint % 4 == 0 { [0.44, 0.250, 0.095] } else { [0.40, 0.080, 0.045] };
        pole(b.geo.part(Surface::Trim), (Vec3::new(5.6, h.sheer(5.6), 0.0), 0.10), (Vec3::new(6.1, 6.6, 0.0), 0.05), 7, mul(teak, 1.25));
        battens(&mut b, 0.95, 3.0, 8.40, 4.3, cloth, 3 + paint as u64);
        battens(&mut b, 5.85, 3.0, 6.55, 2.5, cloth, 9 + paint as u64);
    }
    mast(&mut b.geo, Vec3::new(0.85, main - 0.05, 0.0), 0.22, 0.03, STEEL);
    Gear { at: Vec3::new(0.9, 2.5, 0.0), top: main, boom: if sails { 3.4 } else { 4.6 }, stern: Vec3::new(-7.3, poop + 0.5, 0.0), deck, heap: (Vec3::new(0.55, deck, 1.30), 0.50), wood: mul(teak, 1.15), net: NETS[paint as usize % 4] }.fit(&mut b);
    // The net on the booms is worked from the waist here, not over the poop,
    // forward of the ladder.
    for s in [1.0f32, -1.0] {
        b.places.push(Place { at: Vec3::new(-1.35, deck, 1.35 * s), yaw: PI * 0.5 * s, post: Post::Haul });
    }
    mender(&mut b, Vec3::new(4.35, deck + 0.02, 1.15), PI * 0.9, teak);
    mender(&mut b, Vec3::new(3.9, deck + 0.02, -1.25), PI * 0.55, teak);
    side_lights(&mut b.geo, -3.35, 3.75, 1.86);
    lamp(&mut b, Vec3::new(-3.25, 4.45, 0.0), p.lamp, WORK);
    // (Clear of the sail.)
    arm_lamp(&mut b, Vec3::new(0.93, 4.20, 0.0), Vec3::new(0.93, 4.0, 0.48), p.lamp, WORK);
    lit(&mut b, [-2.6, 4.6], [-1.9, 1.9], deck, true, mul(teak, 0.9));
    glimmer(&mut b, Vec3::new(-1.0, 3.6, 0.0), p.lamp, 0.180);
    b
}

/// A sampan: a plank boat with a mat arched over its middle, an oar over the
/// stern. Someone lives half their day on it.
pub fn sampan(paint: u8) -> BoatModel {
    let p = Livery::Kowloon.paint();
    let mut b = BoatModel::default();
    let h = Hull {
        len: 6.4,
        beam: 1.85,
        draft: 0.45,
        deck: 0.42,
        waist: 0.74,
        bow: End { full: 2.6, round: 0.65, square: 0.30, rake: 1.2, rise: 0.42 },
        stern: End { full: 3.4, round: 0.60, square: 0.46, rake: 0.7, rise: 0.26 },
    };
    let teak = mul(p.wood, [0.80, 0.62, 0.95][paint as usize % 3]);
    let edge = [mul(p.wood, 0.5), [0.045, 0.16, 0.22], [0.38, 0.07, 0.04]][paint as usize % 3];
    let skin = [(At::Water(-0.45), SOOT), (At::Water(-0.1), SOOT), (At::Water(0.07), SOOT), (At::Water(0.07), teak), (At::Deck(-0.12), teak), (At::Deck(-0.12), edge), (At::Deck(0.0), edge)];
    h.clad(b.geo.part(Surface::Siding), 16, &skin, Grain::Up, Wear { grime: 0.8, streak: DAMP, seed: 0x5A3 + paint as u64 });
    fitted(&mut b.geo, Surface::Trim, |m| bar(m, &h.rim(18, 0.02, 0.0), 0.07, 0.0, 0.05, edge));
    h.floor(b.geo.part(Surface::Wood), 16, -0.14, 0.0, mul(teak, 0.9));
    // The mat, in two pieces that slide over each other.
    let mat: Rgb = [[0.40, 0.30, 0.16], [0.09, 0.20, 0.42], [0.33, 0.27, 0.17]][paint as usize % 3];
    for (x0, x1, r, c) in [(-1.75f32, 0.25f32, 1.0f32, mat), (0.05, 1.45, 0.94, mul(mat, 0.85))] {
        let arch = |x: f32, r: f32| -> Vec<Vec3> { (0..=10).map(|k| k as f32 / 10.0 * PI).map(|a| Vec3::new(x, 0.42 + 1.12 * a.sin().max(0.0).powf(0.75) * r, 0.86 * a.cos() * r)).collect() };
        sheet(b.geo.part(Surface::Tarp), &[arch(x0, r), arch((x0 + x1) * 0.5, r), arch(x1, r)], Grain::Up, |_| Vec3::Y, |_, _, _| c);
        sheet(b.geo.part(Surface::Tarp), &[arch(x0, r * 0.97), arch(x1, r * 0.97)], Grain::Up, |_| -Vec3::Y, |_, _, _| mul(c, 0.5));
        b.geo.lod(Lod::Near, |g| {
            for x in [x0, x1] {
                let hoop: Vec<(Vec3, f32)> = arch(x, r * 1.01).into_iter().map(|q| (q, 0.022)).collect();
                swept(g.part(Surface::Trim), &hoop, 5, mul(teak, 0.7));
            }
        });
    }
    let y = h.deck - 0.12;
    b.geo.lod(Lod::Near, |g| {
        // The oar on its pin, a pole, a bucket, a stove, baskets.
        let m = g.part(Surface::Trim);
        rod(m, Vec3::new(-2.0, 1.45, 0.35), Vec3::new(-4.3, 0.05, -0.25), 0.03, 5, mul(teak, 1.2));
        rod(m, Vec3::new(1.2, 1.555, 0.25), Vec3::new(-2.9, 1.555, 0.25), 0.022, 5, mul(teak, 1.3));
        m.beam(Vec3::new(-2.75, h.sheer(-2.75) - 0.16, 0.13), Vec3::new(-2.75, 0.98, 0.155), 0.05, rgba(edge));
        let m = g.part(Surface::Matte);
        swept(m, &[(Vec3::new(2.0, y, -0.35), 0.13), (Vec3::new(2.0, y + 0.28, -0.35), 0.16), (Vec3::new(2.0, y + 0.28, -0.35), 0.13), (Vec3::new(2.0, y + 0.10, -0.35), 0.10)], 10, [0.42, 0.07, 0.05]);
        for (x, z, r) in [(1.85f32, 0.30f32, 0.24f32), (2.35, 0.12, 0.20)] {
            swept(g.part(Surface::Tarp), &[(Vec3::new(x, y, z), r * 0.7), (Vec3::new(x, y + 0.20, z), r), (Vec3::new(x, y + 0.20, z), r * 0.86), (Vec3::new(x, y + 0.08, z), r * 0.6)], 11, [0.42, 0.31, 0.16]);
        }
    });
    let stern = Vec3::new(-2.25, h.sheer(-2.25) - 0.12, 0.0);
    b.geo.part(Surface::Wood).boxed(stern + Vec3::Y * BENCH_SEAT * 0.5, Vec3::new(0.40, BENCH_SEAT, 0.9), 0.0, rgba(teak));
    b.places.push(Place { at: stern, yaw: 0.0, post: Post::Mend });
    b.cleats.push(Vec3::new(2.85, h.sheer(2.85) + 0.05, 0.0));
    lamp(&mut b, Vec3::new(1.40, 1.32, 0.0), p.lamp, 0.032);
    glimmer(&mut b, Vec3::new(1.2, 1.1, 0.0), p.lamp, 0.048);
    b
}

/// The small wooden boat of a pastel harbor, its wheelhouse aft; under cells
/// and with timber left bare in a green district, with odd plates, tires and
/// a tarp in a patchwork one.
fn wooden(l: Livery, p: &Paint, paint: u8) -> BoatModel {
    let mut b = BoatModel::default();
    let h = Hull {
        len: 14.6,
        beam: 4.6,
        draft: 1.3,
        deck: 0.96,
        waist: 0.80,
        bow: End { full: 2.1, round: 0.86, square: 0.0, rake: 1.5, rise: 1.35 },
        stern: End { full: 2.8, round: 0.64, square: 0.30, rake: 0.8, rise: 0.55 },
    };
    let k = paint as usize % 4;
    let body = match l {
        Livery::Harbor => [p.body, [0.72, 0.42, 0.34], [0.14, 0.32, 0.52], [0.74, 0.62, 0.30]][k],
        Livery::Solar => [p.body, mul(p.body, 0.8), mix(p.body, p.accent, 0.35), mul(p.body, 1.15)][k],
        _ => [p.body, [0.17, 0.29, 0.20], [0.34, 0.16, 0.09], mul(p.upper, 0.8)][k],
    };
    let (cream, accent) = (p.upper, if l == Livery::Harbor { [p.accent, [0.10, 0.26, 0.34], p.accent, [0.16, 0.38, 0.40]][k] } else { p.accent });
    let skin = [
        (At::Water(-1.3), mul(accent, 0.45)),
        (At::Water(-0.5), mul(accent, 0.45)),
        (At::Water(0.04), mul(accent, 0.45)),
        (At::Water(0.18), SOOT),
        (At::Water(0.18), body),
        (At::Water(0.5), body),
        (At::Deck(-0.34), body),
        (At::Deck(-0.34), accent),
        (At::Deck(-0.27), accent),
        (At::Deck(-0.27), cream),
        (At::Deck(0.0), cream),
    ];
    h.clad(b.geo.part(Surface::Siding), 28, &skin, Grain::Up, Wear { grime: if l == Livery::Patchwork { 1.0 } else { 0.6 }, streak: if l == Livery::Patchwork { RUST } else { DAMP }, seed: 0x300D + paint as u64 });
    fitted(&mut b.geo, Surface::Trim, |m| h.strake(m, 28, -0.09, 0.11, 0.09, mul(p.wood, 0.8)));
    h.floor(b.geo.part(Surface::Wood), 28, 0.0, 0.03, mul(p.wood, 0.95));
    let line = h.end_line(1.0, 0.0, 0.03, 0.0, 14);
    let rear = h.end_line(-1.0, 0.0, 0.03, 0.0, 12);
    for (line, high) in [(line, 0.52f32), (rear, 0.46)] {
        plate(&mut b.geo, Surface::Siding, &line, high, 0.05, Grain::Up, [cream, mix(body, cream, 0.5)]);
        fitted(&mut b.geo, Surface::Trim, |m| bar(m, &moved(&line, -0.025, 0.0), 0.12, high, 0.05, p.wood));
    }
    let stem: Vec<Vec3> = [-0.3f32, 0.3, 1.0].iter().map(|k| h.skin(1.0, h.sheer(7.3) * k, 1.0).with_z(0.0)).collect();
    let m = b.geo.part(Surface::Trim);
    stem.windows(2).for_each(|w| m.beam(w[0], w[1], 0.15, rgba(p.wood)));
    m.beam(stem[2], stem[2] + Vec3::new(0.06, 0.78, 0.0), 0.15, rgba(p.wood));
    for s in [1.0f32, -1.0] {
        bitts(&mut b, Vec3::new(5.3, h.sheer(5.3) + 0.03, 0.55 * s), 0.0);
        bitts(&mut b, Vec3::new(-4.4, h.sheer(-4.4) + 0.03, (h.half(-4.4) - 0.28) * s), 0.0);
        for x in [-4.2f32, -0.6, 2.8] {
            let q = h.side(s, x - 0.01, x + 0.01, 0.0, 0.0, 1.0)[0];
            if l == Livery::Patchwork {
                tire(&mut b.geo, q + Vec3::new(0.0, -0.26, 0.08 * s), Vec3::Z * s, 0.30);
            } else {
                b.geo.lod(Lod::Near, |g| {
                    let q = q + Vec3::new(0.0, -0.10, 0.12 * s);
                    swept(g.part(Surface::Matte), &[(q, 0.02), (q - Vec3::Y * 0.10, 0.10), (q - Vec3::Y * 0.46, 0.10), (q - Vec3::Y * 0.56, 0.02)], 8, if k % 2 == 0 { [0.74, 0.74, 0.70] } else { [0.74, 0.30, 0.05] });
                    rod(g.part(Surface::Matte), q, q + Vec3::new(0.0, 0.52, -0.14 * s), 0.012, 4, ROPE);
                });
            }
        }
        if l == Livery::Patchwork {
            for i in 0..5u64 {
                let r = hash2(0x7A2 + paint as u64, i * 2 + u64::from(s > 0.0));
                let t = -0.75 + 1.4 * (i as f32 + 0.5) / 5.0;
                let (y, w, tall) = (0.36 + (r >> 8 & 31) as f32 * 0.008, 0.035 + (r >> 14 & 31) as f32 * 0.0012, 0.22 + (r >> 20 & 31) as f32 * 0.007);
                let rows: Vec<Vec<Vec3>> = [0.0f32, 1.0].iter().map(|u| (0..=3).map(|c| h.skin(t - w + 2.0 * w * c as f32 / 3.0, y + tall * u, s) + Vec3::Z * 0.022 * s).collect()).collect();
                sheet(b.geo.part(Surface::Rust), &rows, Grain::Up, |_| Vec3::Z * s, |_, _, _| super::patchwork::scrap(p, r >> 26));
            }
        }
    }

    // ── the wheelhouse aft ──
    let deck = h.deck + 0.04;
    let house_paint = match l { Livery::Harbor => cream, Livery::Solar => p.wood, _ => super::patchwork::scrap(p, 2 + paint as u64) };
    let cab = Wall { sill: 1.05, head: 1.80, top: 2.08, pane: 0.62, surface: if l == Livery::Patchwork { Surface::Wood } else { Surface::Siding }, grain: Grain::Up, paint: house_paint, frame: if l == Livery::Harbor { accent } else { p.trim }, inside: mul(p.wood, 1.1), lamp: mul(p.lamp, 0.45) };
    wheelhouse(&mut b, &Cab { x: -3.1, face: 1.0, size: [2.5, 2.35, 0.40], foot: deck, floor: deck + 0.18, wall: cab, over: 0.24, roof: [if l == Livery::Harbor { accent } else { mul(cream, 0.9) }, cream], helm: true }, p.wood);
    let crown = deck + 0.18 + 2.08 + 0.10;
    if l == Livery::Solar {
        // Its roof runs on forward over the work deck, all cells.
        let m = b.geo.part(Surface::Trim);
        m.boxed(Vec3::new(-1.7, crown + 0.06, 0.0), Vec3::new(6.4, 0.10, 3.9), 0.0, rgba(mul(cream, 0.85)));
        for s in [-1.0f32, 1.0] {
            m.beam(Vec3::new(1.2, h.sheer(1.2) + 0.5, 1.95 * s), Vec3::new(1.2, crown, 1.80 * s), 0.09, rgba(p.wood));
        }
        super::solar::cells(&mut b, [-4.9, 1.5], &[-0.95, 0.95], crown + 0.10, 4);
        super::solar::trough(&mut b, Vec3::new(-5.4, h.sheer(-5.4) + 0.03, 0.0), mul(p.wood, 0.7), p.accent);
    } else {
        cowl(&mut b.geo, Vec3::new(-3.9, crown - 0.02, 0.6), 0.55, 0.10, 0.0, cream, accent);
        let pipe = Vec3::new(-4.55, deck, -0.75);
        swept(b.geo.part(Surface::Rust), &[(pipe, 0.07), (pipe + Vec3::Y * 3.4, 0.07)], 7, [0.10, 0.06, 0.045]);
    }
    side_lights(&mut b.geo, -2.7, deck + 2.12, 1.20);

    // ── mast, gear, deck ──
    let top = 7.2f32;
    let foot = Vec3::new(-0.9, deck, 0.0);
    pole(b.geo.part(Surface::Trim), (foot, 0.12), (foot.with_y(top), 0.06), 7, mul(p.wood, 1.2));
    mast(&mut b.geo, foot.with_y(top - 0.05), 0.24, 0.03, STEEL);
    b.geo.lod(Lod::Near, |g| {
        for (x, z) in [(1.6f32, 2.05f32), (1.6, -2.05), (6.6, 0.0)] {
            g.part(Surface::Matte).wire(foot.with_y(top - 0.3), Vec3::new(x, h.sheer(x) + 0.5, z * if x > 6.0 { 1.0 } else { h.half(x) / 2.1 }), 0.02, 0.014, rgba(STEEL));
        }
    });
    Gear { at: foot + Vec3::Y * 1.5, top, boom: 3.9, stern: Vec3::new(-6.9, h.sheer(-6.9) + 0.45, 0.0), deck, heap: (Vec3::new(-5.4, h.sheer(-5.4) + 0.02, 0.75), 0.72), wood: mul(p.wood, 1.1), net: NETS[k] }.fit(&mut b);
    winch(&mut b, Vec3::new(0.65, deck, 0.0), 1.2, accent);
    b.geo.part(Surface::Wood).boxed(Vec3::new(2.6, deck + 0.20, 0.0), Vec3::new(1.5, 0.40, 1.5), 0.0, rgba(mul(p.wood, 1.1)));
    stow(&mut b, Vec3::new(1.55, deck, 1.30), [3, 2, 2], paint as u64);
    heap(&mut b.geo, Vec3::new(4.55, h.sheer(4.55) + 0.02, 0.0), 0.60, NETS[(k + 1) % 4], 20 + paint as u64);
    haulers(&mut b, -5.6, h.sheer(-5.6) + 0.04, 0.72);
    mender(&mut b, Vec3::new(3.75, h.sheer(3.75) + 0.03, 1.05), PI * 0.8, p.wood);
    mender(&mut b, Vec3::new(1.6, deck, -1.35), PI * 0.4, p.wood);
    if l == Livery::Patchwork {
        // A tarp over the work deck, on two poles.
        let a = [Vec3::new(4.9, 3.35, 1.25), Vec3::new(1.2, 3.10, 1.95), Vec3::new(-1.5, 3.30, 1.6)];
        let cloth: Vec<Vec<Vec3>> = (0..=4).map(|r| r as f32 / 4.0).map(|t| a.iter().map(|q| Vec3::new(q.x, q.y + 0.22 * (1.0 - (2.0 * t - 1.0).abs()), q.z * (1.0 - 2.0 * t))).collect()).collect();
        sheet(b.geo.part(Surface::Tarp), &cloth, Grain::Up, |_| Vec3::Y, |_, _, _| p.canvas);
        let under: Vec<Vec<Vec3>> = cloth.iter().map(|r| moved(r, 0.0, 0.0).iter().map(|q| *q - Vec3::Y * 0.02).collect()).collect();
        sheet(b.geo.part(Surface::Tarp), &under, Grain::Up, |_| -Vec3::Y, |_, _, _| mul(p.canvas, 0.6));
        for s in [-1.0f32, 1.0] {
            for q in a {
                let q = q.with_z(q.z * s);
                b.geo.part(Surface::Trim).beam(Vec3::new(q.x, h.sheer(q.x), q.z), q, 0.08, rgba(mul(p.wood, 0.9)));
            }
        }
    }
    let high = match l {
        // Under its roof, or its tarp.
        Livery::Solar => crown - 0.12,
        Livery::Patchwork => 3.0,
        _ => 3.9,
    };
    if matches!(l, Livery::Solar | Livery::Patchwork) {
        lamp(&mut b, Vec3::new(0.6, high, 0.0), p.lamp, WORK);
    } else {
        arm_lamp(&mut b, foot.with_y(high + 0.15), Vec3::new(-0.45, high, 0.0), p.lamp, WORK);
    }
    lit(&mut b, [-1.6, 4.4], [-1.8, 1.8], deck, true, mul(p.wood, 0.95));
    glimmer(&mut b, Vec3::new(0.6, high - 0.35, 0.0), p.lamp, 0.120);
    b
}

/// The steam drifter of an old or a big town: a straight stem, a tall funnel
/// before a small wheelhouse, a brown sail aft to steady it.
fn drifter(l: Livery, p: &Paint, paint: u8) -> BoatModel {
    let mut b = BoatModel::default();
    let h = Hull {
        len: 15.2,
        beam: 4.5,
        draft: 1.5,
        deck: 1.10,
        waist: 0.88,
        bow: End { full: 2.4, round: 0.84, square: 0.0, rake: 0.30, rise: 1.30 },
        stern: End { full: 3.0, round: 0.68, square: 0.0, rake: 1.3, rise: 0.45 },
    };
    let k = paint as usize % 4;
    let body = [p.body, [0.055, 0.085, 0.060], [0.16, 0.040, 0.030], [0.040, 0.060, 0.105]][k];
    let band = [p.accent, [0.60, 0.40, 0.11], WHITISH, p.accent][k];
    h.clad(b.geo.part(plating(l)), 28, &bands(&h, mul(p.accent, 0.5), p.upper, body), Grain::Up, Wear { grime: 1.0, streak: RUST, seed: 0xD21F + paint as u64 });
    fitted(&mut b.geo, Surface::Trim, |m| h.strake(m, 28, -0.17, 0.14, 0.10, mul(p.wood, 0.55)));
    scuppers(&mut b, &h, plating(l), [-6.2, 6.0], 1.7, 0.20, RUST, 0xD2 + paint as u64);
    h.floor(b.geo.part(Surface::Wood), 28, 0.0, 0.03, mul(p.wood, 0.8));
    for (e, high) in [(1.0f32, 0.66f32), (-1.0, 0.58)] {
        let line = h.end_line(e, 0.0, 0.03, 0.0, 14);
        plate(&mut b.geo, plating(l), &line, high, 0.05, Grain::Up, [body, mix(body, p.upper, 0.7)]);
        fitted(&mut b.geo, Surface::Trim, |m| bar(m, &moved(&line, -0.025, 0.0), 0.12, high, 0.05, mul(p.wood, 0.8)));
    }
    for s in [1.0f32, -1.0] {
        bitts(&mut b, Vec3::new(6.0, h.sheer(6.0) + 0.03, 0.5 * s), 0.0);
        bitts(&mut b, Vec3::new(-5.3, h.sheer(-5.3) + 0.03, (h.half(-5.3) - 0.28) * s), 0.0);
        for x in [-4.4f32, -1.0, 2.4] {
            tire(&mut b.geo, h.side(s, x - 0.01, x + 0.01, 0.0, 0.0, 1.0)[0] + Vec3::new(0.0, -0.32, 0.085 * s), Vec3::Z * s, 0.30);
        }
    }
    // The casing with the funnel before the wheelhouse, a cabin aft of it.
    let deck = h.deck + 0.03;
    let trim = if l == Livery::Empire { p.upper } else { mul(p.wood, 1.3) };
    let casing = round_rect([-5.4, 0.3], 2.0, 0.25, deck);
    let away = outward(&casing);
    let low = deck + 1.12;
    sheet(b.geo.part(Surface::Trim), &[casing.clone(), moved(&casing, 0.0, 1.12)], Grain::Along, |c| away[c], |_, _, _| trim);
    roof(&mut b.geo, Surface::Matte, &moved(&casing, 0.0, 1.10), 0.06, 0.06, 0.03, [0.30, 0.29, 0.26], p.trim, trim);
    let cab = Wall { sill: 0.95, head: 1.68, top: 1.90, pane: 0.50, surface: Surface::Siding, grain: Grain::Up, paint: trim, frame: if l == Livery::Empire { p.trim } else { mul(p.wood, 1.8) }, inside: p.wood, lamp: mul(p.lamp, 0.4) };
    wheelhouse(&mut b, &Cab { x: -2.5, face: 1.0, size: [1.9, 1.9, 0.45], foot: low, floor: low + 0.10, wall: cab, over: 0.18, roof: [[0.42, 0.40, 0.35], band], helm: true }, p.wood);
    let (foot, tall) = (Vec3::new(-0.65, low - 0.02, 0.0), 7.0 - low);
    let (r, paint_of) = if l == Livery::Empire { (0.46, p.body) } else { (0.36, [0.62, 0.36, 0.10]) };
    stack(b.geo.part(Surface::Matte), foot, 0.04, &[(0.0, r + 0.12, r + 0.12, SOOT), (0.22, r, r, paint_of), (tall * 0.50, r, r, band), (tall * 0.68, r, r, SOOT), (tall - 0.12, r, r, SOOT), (tall - 0.11, r + 0.07, r + 0.07, SOOT), (tall, r + 0.07, r + 0.07, SOOT)], 0.05, 14);
    cowl(&mut b.geo, Vec3::new(-4.3, low, 0.55), 0.7, 0.13, 0.0, trim, p.accent);
    side_lights(&mut b.geo, -2.3, low + 2.28, 0.92);

    // Masts: a tall one forward with the derrick, a short one aft with its sail.
    let fore = Vec3::new(3.6, deck, 0.0);
    let top = 8.3f32;
    let m = b.geo.part(Surface::Trim);
    pole(m, (fore, 0.13), (fore + Vec3::new(-0.1, top - deck, 0.0), 0.06), 7, mul(p.wood, 1.2));
    let aft = Vec3::new(-6.0, h.sheer(-6.0), 0.0);
    pole(m, (aft, 0.09), (aft + Vec3::new(-0.15, 5.6, 0.0), 0.045), 7, mul(p.wood, 1.2));
    mast(&mut b.geo, fore + Vec3::new(-0.1, top - deck - 0.05, 0.0), 0.24, 0.03, STEEL);
    let cloth: Rgb = [0.27, 0.085, 0.040];
    let (tack, throat, peak, clew) = (aft + Vec3::new(-0.115, 1.5, 0.0), aft + Vec3::new(-0.16, 4.0, 0.0), aft + Vec3::new(-1.15, 5.1, 0.12), aft + Vec3::new(-1.55, 1.7, 0.22));
    let m = b.geo.part(Surface::Tarp);
    for (f, o) in [(1.0f32, 0.008f32), (-1.0, -0.008)] {
        let rows: Vec<Vec<Vec3>> = (0..=4).map(|r| r as f32 / 4.0).map(|t| (0..=4).map(|c| c as f32 / 4.0).map(|u| tack.lerp(throat, t).lerp(clew.lerp(peak, t), u) + Vec3::Z * (0.13 * (t * PI).sin() * (u * PI).sin() + o)).collect()).collect();
        sheet(m, &rows, Grain::Up, |_| Vec3::Z * f, |_, _, _| mul(cloth, if f > 0.0 { 1.0 } else { 0.8 }));
    }
    let m = b.geo.part(Surface::Trim);
    rod(m, tack - Vec3::Y * 0.03, clew - Vec3::new(0.12, 0.05, 0.0), 0.04, 6, mul(p.wood, 1.2));
    rod(m, throat, peak + Vec3::new(-0.10, 0.10, 0.0), 0.032, 6, mul(p.wood, 1.2));
    b.geo.lod(Lod::Near, |g| {
        for (x, z) in [(1.8f32, 1.0f32), (1.8, -1.0), (7.3, 0.0)] {
            g.part(Surface::Matte).wire(fore + Vec3::new(-0.1, top - deck - 0.4, 0.0), Vec3::new(x, h.sheer(x) + 0.6, z * h.half(x)), 0.02, 0.014, rgba(STEEL));
        }
        g.part(Surface::Matte).wire(fore + Vec3::new(-0.1, top - deck - 0.4, 0.0), aft + Vec3::new(-0.15, 5.4, 0.0), 0.15, 0.010, rgba(STEEL));
    });
    Gear { at: fore + Vec3::Y * 1.4, top, boom: 4.2, stern: Vec3::new(-7.4, h.sheer(-7.3) + 0.6, 0.0), deck, heap: (Vec3::new(-5.9, h.sheer(-5.9) + 0.02, 0.75), 0.60), wood: mul(p.wood, 1.1), net: NETS[(k + 2) % 4] }.fit(&mut b);
    winch(&mut b, Vec3::new(4.8, h.sheer(4.8) + 0.02, 0.0), 1.1, p.trim);
    b.geo.part(Surface::Wood).boxed(Vec3::new(2.0, deck + 0.20, 0.0), Vec3::new(1.7, 0.40, 1.6), 0.0, rgba(mul(p.wood, 1.1)));
    stow(&mut b, Vec3::new(1.0, deck, -1.40), [3, 2, 2], paint as u64);
    haulers(&mut b, -6.35, h.sheer(-6.3) + 0.03, 0.85);
    mender(&mut b, Vec3::new(3.0, h.sheer(3.0) + 0.02, 1.35), PI * 0.8, p.wood);
    mender(&mut b, Vec3::new(5.6, h.sheer(5.6) + 0.02, -0.05), PI, p.wood);
    arm_lamp(&mut b, Vec3::new(3.56, 4.15, 0.0), Vec3::new(3.15, 4.0, 0.0), p.lamp, WORK);
    arm_lamp(&mut b, Vec3::new(-6.05, 3.15, 0.0), Vec3::new(-5.68, 3.0, 0.0), p.lamp, WORK);
    lit(&mut b, [0.6, 5.4], [-1.8, 1.8], deck, true, mul(p.wood, 0.8));
    glimmer(&mut b, Vec3::new(2.6, 3.6, 0.0), p.lamp, 0.120);
    b
}

/// The steel trawler of a new or a plain town: a high flared bow with the
/// wheelhouse behind it, the work deck and its gantry aft; with rows of
/// lamps for squid along both sides in a district of signs.
fn steel(l: Livery, p: &Paint, paint: u8) -> BoatModel {
    let mut b = BoatModel::default();
    let h = Hull {
        len: 15.0,
        beam: 4.75,
        draft: 1.6,
        deck: 1.12,
        waist: 0.84,
        bow: End { full: 2.7, round: 0.76, square: 0.0, rake: 1.9, rise: 1.75 },
        stern: End { full: 9.0, round: 0.55, square: 0.84, rake: 0.15, rise: 0.05 },
    };
    let k = paint as usize % 4;
    let body = match l {
        Livery::Plain => [p.body, [0.070, 0.180, 0.120], [0.300, 0.060, 0.040], [0.030, 0.034, 0.040]][k],
        Livery::Glass => [p.body, p.accent, mul(p.trim, 0.7), p.body][k],
        _ => [p.body, [0.070, 0.030, 0.060], [0.020, 0.060, 0.080], [0.085, 0.030, 0.035]][k],
    };
    let white = if l == Livery::Neon { mul([0.62, 0.60, 0.62], 0.7) } else { p.upper };
    let accent = [p.accent, [0.70, 0.30, 0.04], p.accent, [0.12, 0.34, 0.46]][k];
    h.clad(b.geo.part(plating(l)), 28, &bands(&h, [0.22, 0.040, 0.028], white, body), Grain::Up, Wear { grime: if l == Livery::Glass { 0.4 } else { 0.9 }, streak: RUST, seed: 0x57EE + paint as u64 });
    fitted(&mut b.geo, Surface::Matte, |m| h.strake(m, 28, -0.16, 0.10, 0.07, mul(body, 1.3)));
    if l != Livery::Glass {
        scuppers(&mut b, &h, plating(l), [-7.0, 5.5], 1.5, 0.22, RUST, 0x57 + paint as u64);
    }
    let plate_gray: Rgb = [0.130, 0.165, 0.140];
    h.floor(b.geo.part(Surface::RoofFelt), 28, 0.0, 0.03, plate_gray);
    let line = h.end_line(1.0, -1.2, 0.03, 0.0, 16);
    plate(&mut b.geo, plating(l), &line, 0.72, 0.05, Grain::Up, [body, mix(body, white, 0.6)]);
    fitted(&mut b.geo, Surface::Matte, |m| bar(m, &moved(&line, -0.025, 0.0), 0.10, 0.72, 0.04, white));
    for s in [1.0f32, -1.0] {
        let line = h.side(s, -7.3, -1.2, 0.03, 0.0, 0.8);
        plate(&mut b.geo, plating(l), &line, 0.62, 0.05, Grain::Up, [body, mix(body, white, 0.6)]);
        fitted(&mut b.geo, Surface::Matte, |m| bar(m, &moved(&line, -0.025, 0.0), 0.10, 0.62, 0.04, white));
        bitts(&mut b, Vec3::new(5.6, h.sheer(5.6) + 0.03, 0.6 * s), 0.0);
        bitts(&mut b, Vec3::new(-7.0, h.sheer(-7.0) + 0.03, 1.25 * s), 0.0);
        for x in [-5.2f32, -2.4, 0.4, 3.0] {
            tire(&mut b.geo, h.side(s, x - 0.01, x + 0.01, 0.0, 0.0, 1.0)[0] + Vec3::new(0.0, -0.36, 0.08 * s), Vec3::Z * s, 0.30);
        }
    }

    // ── the house behind the bow, the wheelhouse on it ──
    let deck = h.deck + 0.03;
    let low = 1.98f32;
    let base = round_house(2.5, 3.9, 3.2, 1.0, 0.7, deck);
    let away = outward(&base);
    sheet(b.geo.part(Surface::Matte), &[base.clone(), moved(&base, 0.0, low)], Grain::Up, |c| away[c], |_, _, _| white);
    roof(&mut b.geo, Surface::Matte, &moved(&base, 0.0, low - 0.02), 0.06, 0.06, 0.03, plate_gray, accent, white);
    let cab = Wall { sill: 0.72, head: 1.52, top: 1.80, pane: 0.62, surface: Surface::Matte, grain: Grain::Up, paint: white, frame: mul(p.trim, 0.6), inside: mul(white, 0.7), lamp: mul(p.lamp, 0.4) };
    wheelhouse(&mut b, &Cab { x: 2.75, face: 1.0, size: [2.6, 2.6, 0.55], foot: deck + low, floor: deck + low + 0.04, wall: cab, over: 0.22, roof: [white, accent], helm: true }, p.wood);
    let crown = deck + low + 0.04 + 1.80 + 0.10;
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Matte);
        m.boxed(Vec3::new(0.52, deck + 0.98, 0.7), Vec3::new(0.05, 1.8, 0.75), 0.0, rgba(accent));
        for s in [-1.0f32, 1.0] {
            for x in [1.4f32, 2.3, 3.0] {
                let q = Vec3::new(x, deck + 1.25, 1.60 * s);
                ring(g.part(Surface::Matte), q + Vec3::Z * 0.01 * s, Vec3::Z, 0.17, 0.03, 0.8, [12, 5], |_| mul(p.trim, 0.8));
                swept(g.part(Surface::Glass), &[(q, 0.15), (q + Vec3::Z * 0.012 * s, 0.15), (q + Vec3::Z * 0.012 * s, 0.0)], 12, [0.03, 0.045, 0.05]);
            }
        }
        // The radar on its post, floodlights.
        rod(g.part(Surface::Matte), Vec3::new(3.0, crown, 0.0), Vec3::new(3.0, crown + 0.5, 0.0), 0.05, 6, white);
        g.part(Surface::Matte).boxed(Vec3::new(3.0, crown + 0.58, 0.0), Vec3::new(0.14, 0.12, 1.4), 0.0, rgba(WHITISH));
    });
    raft(&mut b.geo, Vec3::new(1.15, deck + low + 0.06, 0.0), 0.0);
    side_lights(&mut b.geo, 2.8, deck + low + 1.70, 1.33);
    let top = 8.35f32;
    let foot = Vec3::new(1.75, crown - 0.02, 0.0);
    pole(b.geo.part(Surface::Matte), (foot, 0.08), (foot.with_y(top), 0.05), 7, white);
    mast(&mut b.geo, foot.with_y(top - 0.05), 0.24, 0.03, STEEL);

    // ── the gantry aft and the drum under it ──
    let m = b.geo.part(Surface::Matte);
    let gantry = if l == Livery::Glass { p.accent } else { accent };
    for s in [-1.0f32, 1.0] {
        m.beam(Vec3::new(-6.6, deck, 1.85 * s), Vec3::new(-6.9, 4.7, 1.45 * s), 0.17, rgba(gantry));
        m.beam(Vec3::new(-5.2, deck, 1.85 * s), Vec3::new(-6.85, 4.2, 1.5 * s), 0.11, rgba(gantry));
    }
    m.beam(Vec3::new(-6.9, 4.7, -1.55), Vec3::new(-6.9, 4.7, 1.55), 0.19, rgba(gantry));
    winch(&mut b, Vec3::new(-5.7, deck, 0.0), 2.0, gantry);
    b.geo.lod(Lod::Near, |g| {
        swept(g.part(Surface::Tarp), &[(Vec3::new(-5.7, deck + 0.46, -0.9), 0.36), (Vec3::new(-5.7, deck + 0.46, 0.9), 0.36)], 12, NETS[k]);
        for s in [-1.0f32, 1.0] {
            // Blocks under the beam, the otter boards at the rail.
            ring(g.part(Surface::Matte), Vec3::new(-6.95, 4.45, 0.9 * s), Vec3::X, 0.14, 0.05, 1.0, [12, 5], |_| STEEL);
            g.part(Surface::Rust).boxed(Vec3::new(-7.0, deck + 0.75, 1.75 * s), Vec3::new(0.9, 1.2, 0.12), 0.25 * s, rgba([0.28, 0.12, 0.06]));
        }
    });
    b.geo.part(Surface::Matte).boxed(Vec3::new(-1.6, deck + 0.22, 0.0), Vec3::new(1.6, 0.44, 1.6), 0.0, rgba(mix(plate_gray, white, 0.3)));
    stow(&mut b, Vec3::new(-4.0, deck, 1.35), [3, 2, 2], paint as u64);
    Gear { at: Vec3::new(0.35, 3.4, 0.0), top: 6.6, boom: 4.4, stern: Vec3::new(-7.45, deck + 0.62, 0.0), deck, heap: (Vec3::new(-3.9, deck, -0.55), 0.62), wood: gantry, net: NETS[k] }.fit(&mut b);
    b.geo.part(Surface::Matte).beam(Vec3::new(0.35, deck, 0.0), Vec3::new(0.35, 6.6, 0.0), 0.15, rgba(white));
    if l == Livery::Neon {
        // Lamps the squid come up to, in rows along both sides.
        for s in [-1.0f32, 1.0] {
            let m = b.geo.part(Surface::Matte);
            m.beam(Vec3::new(-5.2, 4.05, 1.75 * s), Vec3::new(0.4, 4.05, 1.75 * s), 0.06, rgba(STEEL));
            for x in [-4.9f32, -2.2, 0.3] {
                m.beam(Vec3::new(x, deck - 0.01, 2.1 * s), Vec3::new(x, 4.05, 1.75 * s), 0.06, rgba(STEEL));
            }
            for i in 0..8 {
                let q = Vec3::new(-4.8 + 0.68 * i as f32, 3.82, 1.75 * s);
                let ball = [(q + Vec3::Y * 0.21, 0.035), (q + Vec3::Y * 0.06, 0.13), (q - Vec3::Y * 0.08, 0.15), (q - Vec3::Y * 0.20, 0.0)];
                b.geo.lod(Lod::Near, |g| swept(g.part(Surface::Matte), &ball, 8, [0.72, 0.74, 0.72]));
                let m = b.geo.part(Surface::Glow);
                let from = m.colors.len();
                swept(m, &ball.map(|(q, r)| (q, r * 1.08)), 6, p.signs[1].map(|c| c.max(1.2)));
                m.colors[from..].iter_mut().for_each(|c| c[3] = crate::NIGHT_MARK);
            }
            glimmer(&mut b, Vec3::new(-2.4, 3.4, 1.9 * s), [0.8, 1.0, 1.0], 0.216);
        }
        neon(&mut b.geo, &moved(&round_house(2.75, 2.6, 2.6, 1.0, 0.55, crown - 0.05), 0.24, 0.0), 0.022, p.signs[0]);
    }
    haulers(&mut b, -4.7, deck, 0.95);
    mender(&mut b, Vec3::new(-0.3, deck, 1.30), PI * 0.9, p.wood);
    mender(&mut b, Vec3::new(-2.9, deck, -1.15), PI * 0.35, p.wood);
    lamp(&mut b, Vec3::new(-6.9, 4.45, 0.0), p.lamp, WORK);
    arm_lamp(&mut b, Vec3::new(0.35, 3.35, 0.0), Vec3::new(-0.05, 3.2, 0.0), p.lamp, WORK);
    lit(&mut b, [-6.8, 0.4], [-2.0, 2.0], deck, true, plate_gray);
    glimmer(&mut b, Vec3::new(-3.0, 3.6, 0.0), p.lamp, 0.120);
    b
}
