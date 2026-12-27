//! Decks over the hull and what stands on them: their outlines and floors,
//! bulwarks with their gates, houses with windows, wheelhouses, open sides
//! with posts and canvas, rows of benches.

use super::hull::*;
use super::kit::*;
use super::light::lit;
use super::model::*;
use super::sheet::*;
use crate::color::{mix, mul, rgba};
use crate::hash::hash2;
use crate::mesh::MeshData;
use crate::surface::{Lod, Surface};
use glam::Vec3;

/// The outline of a deck or a house: between two `x`, as wide to each side as
/// the hull lets it be, and how each end closes (aft, fore): over how many
/// meters, and how much of its width is left flat at the very end.
#[derive(Clone, Copy)]
pub(super) struct Plan<'a> {
    pub x: [f32; 2],
    pub ends: [(f32, f32); 2],
    pub wide: &'a dyn Fn(f32) -> f32,
}

impl Plan<'_> {
    /// Half its width at `x`.
    pub fn half(&self, x: f32) -> f32 {
        let close = |to: f32, (over, flat): (f32, f32)| {
            let past = ((over - to) / over.max(1e-3)).clamp(0.0, 1.0);
            flat + (1.0 - flat) * (1.0 - past.powf(2.6)).max(0.0).sqrt()
        };
        (self.wide)(x) * close(x - self.x[0], self.ends[0]) * close(self.x[1] - x, self.ends[1])
    }

    /// Close together where an end closes, a meter or so apart between.
    fn stations(&self) -> Vec<f32> {
        let ([a, b], [(ra, _), (rb, _)]) = (self.x, self.ends);
        let bend = |k: i32| 1.0 - (k as f32 / 6.0 * std::f32::consts::FRAC_PI_2).cos();
        let n = ((b - rb - a - ra) / 1.1).ceil().max(1.0) as i32;
        let middle = (1..n).map(|k| a + ra + (b - rb - a - ra) * k as f32 / n as f32);
        (0..=6).map(|k| a + ra * bend(k)).chain(middle).chain((0..=6).rev().map(|k| b - rb * bend(k))).collect()
    }

    /// Itself as a closed line at `y`.
    pub fn line(&self, y: f32) -> Vec<Vec3> {
        let xs = self.stations();
        let mut line: Vec<Vec3> = xs.iter().map(|x| Vec3::new(*x, y, self.half(*x))).chain(xs.iter().rev().map(|x| Vec3::new(*x, y, -self.half(*x)))).collect();
        line.dedup_by(|a, b| a.distance_squared(*b) < 1e-6);
        if line[0].distance_squared(line[line.len() - 1]) > 1e-6 {
            line.push(line[0]);
        }
        line
    }

    /// One side of it from `x0` to `x1`, `inset` in, in a line's order.
    pub fn side(&self, s: f32, x: [f32; 2], inset: f32, y: f32) -> Vec<Vec3> {
        let n = ((x[1] - x[0]) / 0.8).ceil().max(1.0) as usize;
        let row: Vec<Vec3> = (0..=n).map(|k| x[0] + (x[1] - x[0]) * k as f32 / n as f32).map(|x| Vec3::new(x, y, (self.half(x) - inset) * s)).collect();
        if s > 0.0 { row } else { row.into_iter().rev().collect() }
    }

    /// Its floor (`up`) or the ceiling under it at `y`, open over `wells`
    /// (from, to) along its middle, each `well` wide to either side.
    pub fn floor(&self, m: &mut MeshData, y: f32, wells: &[[f32; 2]], well: f32, up: bool, color: Rgb) {
        let face = if up { Vec3::Y } else { -Vec3::Y };
        let xs = self.stations();
        let mut strip = |x: [f32; 2], z: [&dyn Fn(f32) -> f32; 2], across: usize| {
            if x[1] - x[0] < 1e-3 {
                return;
            }
            let at: Vec<f32> = [x[0]].into_iter().chain(xs.iter().copied().filter(|q| *q > x[0] + 1e-3 && *q < x[1] - 1e-3)).chain([x[1]]).collect();
            let row = |z: &dyn Fn(f32) -> f32| -> Vec<Vec3> { at.iter().map(|x| Vec3::new(*x, y, z(*x))).collect() };
            span(m, &row(z[0]), &row(z[1]), across, 0.0, face, color);
        };
        if wells.is_empty() {
            return strip(self.x, [&|x| self.half(x), &|x| -self.half(x)], 4);
        }
        for s in [1.0f32, -1.0] {
            strip(self.x, [&|x| well.min(self.half(x)) * s, &|x| self.half(x) * s], 2);
        }
        let mut from = self.x[0];
        for w in wells.iter().copied().chain([[self.x[1]; 2]]) {
            strip([from, w[0]], [&|x| -well.min(self.half(x)), &|x| well.min(self.half(x))], 1);
            from = w[1];
        }
    }

    /// A deck of it at `y`, `thick` through: a floor of planks or, painted
    /// with grit, of felt, its edge and the ceiling under it.
    #[allow(clippy::too_many_arguments)]
    pub fn deck(&self, b: &mut BoatModel, y: f32, thick: f32, wells: &[[f32; 2]], (cover, tone): (Surface, Rgb), edge: Rgb, under: Rgb) {
        let line = self.line(y);
        let away = outward(&line);
        sheet(b.geo.part(Surface::Trim), &[moved(&line, 0.0, -thick), line.clone()], Grain::Along, |c| away[c], |_, _, _| edge);
        self.floor(b.geo.part(cover), y, wells, 0.5, true, tone);
        self.floor(b.geo.part(Surface::Trim), y - thick, wells, 0.5, false, under);
    }
}

/// A hull's colors from the keel up: its bottom, the boot top at the water, a
/// line over that, and the paint of its sides.
pub(super) fn bands(h: &Hull, bottom: Rgb, line: Rgb, body: Rgb) -> Vec<(At, Rgb)> {
    vec![
        (At::Water(-h.draft), bottom),
        (At::Water(-0.45 * h.draft), bottom),
        (At::Water(-0.1), bottom),
        (At::Water(0.10), SOOT),
        (At::Water(0.26), SOOT),
        (At::Water(0.26), line),
        (At::Water(0.33), line),
        (At::Water(0.33), body),
        (At::Water(0.62), body),
        (At::Deck(-0.10), body),
        (At::Deck(0.0), body),
    ]
}

/// What runs down a steel side, and down a planked one.
pub(super) const RUST: Rgb = [0.16, 0.070, 0.028];
pub(super) const DAMP: Rgb = [0.055, 0.045, 0.035];

/// Streaks from the scuppers, `from` under the deck's edge, down both sides
/// of a hull that is plated with `skin`.
#[allow(clippy::too_many_arguments)]
pub(super) fn scuppers(b: &mut BoatModel, h: &Hull, skin: Surface, x: [f32; 2], step: f32, from: f32, dirt: Rgb, seed: u64) {
    let side = b.geo.get(skin).clone();
    b.geo.lod(Lod::Near, |g| {
        for s in [1.0f32, -1.0] {
            for k in 0..((x[1] - x[0]) / step) as u64 {
                let n = hash2(seed, k * 2 + u64::from(s > 0.0));
                let x = x[0] + step * k as f32 + (n % 100) as f32 * 0.009;
                let (top, end) = (h.sheer(x) - from, 0.36 + (n >> 8 & 63) as f32 * 0.006);
                let here = abreast(&side, x, 0.2);
                run(g.part(skin), |aside, k| spot(&side, &here, x + aside, top + (end - top) * k, s), 0.05 + (n >> 16 & 63) as f32 * 0.001, dirt);
            }
        }
    });
}

/// A bulwark around the deck's edge.
pub(super) struct Bulwark<'a> {
    pub high: f32,
    pub surface: Surface,
    pub grain: Grain,
    pub paint: [Rgb; 2],
    pub cap: Rgb,
    /// Where the gates are on both sides, from aft, and half their width.
    pub gates: &'a [f32],
    pub gate: f32,
    /// How far off the middle the edge of the pier is, and the gangway's
    /// planks and rails.
    pub quay: f32,
    pub wood: Rgb,
    pub iron: Rgb,
}

/// The bulwark `w` all around the deck, with its gates and a gangway in each.
pub(super) fn bulwark(b: &mut BoatModel, h: &Hull, w: &Bulwark) {
    let (Some(first), Some(last)) = (w.gates.first(), w.gates.last()) else { return };
    let mut put = |line: Vec<Vec3>| {
        plate(&mut b.geo, w.surface, &line, w.high, 0.07, w.grain, w.paint);
        fitted(&mut b.geo, Surface::Trim, |m| bar(m, &moved(&line, -0.035, 0.0), 0.15, w.high, 0.05, w.cap));
    };
    put(h.end_line(1.0, last + w.gate, 0.02, 0.0, 14));
    put(h.end_line(-1.0, -(first - w.gate), 0.02, 0.0, 14));
    for s in [1.0f32, -1.0] {
        for g in w.gates.windows(2) {
            put(h.side(s, g[0] + w.gate, g[1] - w.gate, 0.02, 0.0, 0.7));
        }
    }
    for s in [1.0f32, -1.0] {
        for x in w.gates {
            gangway(b, Vec3::new(*x, h.sheer(*x), h.half(*x) * s), 0.95, w.quay, super::PIER, w.wood, w.iron);
        }
    }
}

/// Rows of benches all along a deck, everyone facing the bow.
#[derive(Clone, Copy)]
pub(super) struct Rows<'a> {
    pub x: [f32; 2],
    pub pitch: f32,
    /// Where the ways between them run, and how wide those are.
    pub aisles: &'a [f32],
    pub aisle: f32,
    /// No bench this near to these (a gate, a stair).
    pub clear: &'a [(f32, f32)],
}

/// The benches of a deck `floor` high whose sides are `wide` out.
pub(super) fn benches(b: &mut BoatModel, r: &Rows, floor: &dyn Fn(f32) -> f32, wide: &dyn Fn(f32) -> f32, wood: Rgb, iron: Rgb) {
    let n = ((r.x[1] - r.x[0]) / r.pitch + 1e-3) as i32;
    for k in 0..=n {
        let x = r.x[0] + r.pitch * k as f32;
        if r.clear.iter().any(|(at, by)| (x - at).abs() < *by) {
            continue;
        }
        let w = wide(x);
        let mut from = -w;
        for to in r.aisles.iter().map(|a| Some(*a)).chain([None]) {
            let z1 = to.map_or(w, |a| a - r.aisle * 0.5);
            let len = z1 - from;
            if len > 0.8 {
                bench(b, Vec3::new(x, floor(x), (from + z1) * 0.5), 0.0, len, (len / 0.56) as usize, wood, iron);
            }
            from = to.map_or(w, |a| a + r.aisle * 0.5);
        }
    }
}

/// Canvas along a row of posts `bay` apart, its header at `y` and the sill
/// `sill` over the deck: rolled up, and all of it down in the rain
/// ([`When::Rain`]).
pub(super) fn blinds(b: &mut BoatModel, line: &[Vec3], bay: f32, y: f32, sill: f32, canvas: Rgb, seed: u64) {
    let at = paces(line, bay);
    for (k, w) in at.windows(2).enumerate() {
        let lift = |q: Vec3| Vec3::new(q.x, y, q.z);
        let out = Vec3::Z * w[0].0.z.signum();
        let (a, z) = (lift(w[0].0) + (w[1].0 - w[0].0) * 0.05, lift(w[1].0) - (w[1].0 - w[0].0) * 0.05);
        let room = y - w[0].0.y - sill;
        let tone = 0.88 + 0.2 * (hash2(seed, k as u64) % 100) as f32 * 0.01;
        blind(&mut b.geo, a, z, out, 0.0, mul(canvas, tone));
        blind(b.when(When::Rain), a, z, out, room - 0.04, mul(canvas, tone));
    }
}

/// How a house is walled.
#[derive(Clone, Copy)]
pub(super) struct Wall {
    /// Over its foot: where the windows begin and end, and the wall.
    pub sill: f32,
    pub head: f32,
    pub top: f32,
    /// From one window post to the next.
    pub pane: f32,
    pub surface: Surface,
    pub grain: Grain,
    pub paint: Rgb,
    pub frame: Rgb,
    pub inside: Rgb,
    /// What shows in the windows from afar at night.
    pub lamp: Rgb,
}

/// A house on the deck along a closed line at its foot, with a band of
/// windows all around, seen into; its floor and ceiling.
pub(super) fn house(b: &mut BoatModel, line: &[Vec3], w: &Wall, floor: Rgb) {
    let up = |y: f32| moved(line, 0.0, y);
    let inn = |y: f32| moved(line, -0.06, y);
    let away = outward(line);
    let m = b.geo.part(w.surface);
    sheet(m, &[up(0.0), up(w.sill)], w.grain, |c| away[c], |_, _, _| w.paint);
    sheet(m, &[up(w.head), up(w.top)], w.grain, |c| away[c], |_, _, _| w.paint);
    // (From farther off its panes are dark.)
    b.geo.lod(Lod::Near, |g| {
        let m = g.part(Surface::Trim);
        sheet(m, &[inn(0.02), inn(w.sill)], Grain::Along, |c| -away[c], |_, _, _| w.inside);
        sheet(m, &[inn(w.head), inn(w.top)], Grain::Along, |c| -away[c], |_, _, _| w.inside);
        let n = line.len() - 1;
        m.cap(&inn(w.top - 0.02)[..n], -Vec3::Y, rgba(mul(w.inside, 0.95)));
        g.part(Surface::Wood).cap(&inn(0.02)[..n], Vec3::Y, rgba(floor));
    });
    windows(b, line, w.sill, w.head, w.pane, w.frame, w.lamp);
}

/// A wheelhouse looking out to `face`.
#[derive(Clone, Copy)]
pub(super) struct Cab {
    pub x: f32,
    pub face: f32,
    /// Its length, width, and how far its front bulges.
    pub size: [f32; 3],
    /// What it stands on, and the floor inside.
    pub foot: f32,
    pub floor: f32,
    pub wall: Wall,
    /// Its roof: how far over the walls, its paint and its edge's.
    pub over: f32,
    pub roof: [Rgb; 2],
    /// Someone steers from here.
    pub helm: bool,
}

pub(super) fn wheelhouse(b: &mut BoatModel, c: &Cab, wood: Rgb) {
    let [len, wide, bulge] = c.size;
    let line = round_house(c.x, len, wide, c.face, bulge, c.floor);
    // (No light in it after dark: whoever steers looks out.)
    let w = &Wall { lamp: [0.0; 3], ..c.wall };
    if c.floor > c.foot + 0.05 {
        let away = outward(&line);
        sheet(b.geo.part(w.surface), &[moved(&line, 0.0, c.foot - c.floor), line.clone()], w.grain, |k| away[k], |_, _, _| w.paint);
    }
    house(b, &line, w, mul(wood, 0.6));
    roof(&mut b.geo, Surface::Matte, &moved(&line, 0.0, w.top), c.over, 0.08, 0.07, c.roof[0], c.roof[1], mul(w.paint, 0.9));
    if c.helm {
        helm(b, Vec3::new(c.x + c.face * (len * 0.5 - 1.25), c.floor + 0.02, 0.0), if c.face > 0.0 { 0.0 } else { std::f32::consts::PI }, wood, mix(w.paint, wood, 0.4));
    }
    // Its door at the back, and steps up to it.
    b.geo.lod(Lod::Near, |g| {
        let back = c.x - c.face * (len * 0.5 + 0.01);
        g.part(Surface::Matte).boxed(Vec3::new(back, c.floor + 0.93, 0.0), Vec3::new(0.03, 1.82, 0.72), 0.0, rgba(mul(wood, 0.75)));
        let rise = c.floor - c.foot;
        if (0.16..0.42).contains(&rise) {
            g.part(Surface::Trim).boxed_open(Vec3::new(back - c.face * 0.15, c.foot + rise * 0.25, 0.0), Vec3::new(0.30, rise * 0.5, 0.8), 0.0, rgba(mul(wood, 0.8)));
        } else if rise >= 0.42 {
            stairs(g, Vec3::new(back - c.face * (0.10 + (rise * 0.8).min(1.35)), c.foot, 0.0), Vec3::new(back - c.face * 0.05, c.floor, 0.0), 0.74, mul(wood, 0.8), w.frame);
        }
    });
}

/// The light of a room or a covered deck after dark: lamps in rows under its
/// ceiling at `y`, on its floor and ceiling from side to side (`span`), and as
/// one or two real lights.
#[allow(clippy::too_many_arguments)]
pub(super) fn lamps(b: &mut BoatModel, xs: &[f32], zs: &[f32], y: f32, floor: f32, span: [f32; 2], [wood, ceiling]: [Rgb; 2], rgb: Rgb, k: f32, real: &[f32]) {
    for x in xs {
        for z in zs {
            lamp(b, Vec3::new(*x, y - 0.07, *z), rgb, k);
        }
    }
    let (a, z) = (xs[0] - 2.4, xs[xs.len() - 1] + 2.4);
    lit(b, [a, z], span, floor, true, wood);
    lit(b, [a, z], span, y, false, ceiling);
    for x in real {
        glimmer(b, Vec3::new(*x, y - 0.35, 0.0), rgb, k * 2.3);
    }
}
