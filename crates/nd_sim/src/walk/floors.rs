//! [r45-crowd] What there is to stand on: how high the surfaces drawn on the
//! ground stand over it, and the floors of the footbridges, deck and step by
//! step, worked out once for the walk graph as laid. The bridge as drawn
//! (`nd_procgen::footbridge`) and the feet of whoever is on it
//! (`rider_pose::footing`) both read them here. (People followed a slope of
//! their own between the levels of the walk graph's nodes over the ground
//! under each: a meter low on a deck between two sidewalks at different
//! heights, and up to the chest in the steps of a stair.)

use super::*;

/// The top of a sidewalk's paving, of the asphalt and of a footpath over
/// their street's height, meters (`nd_procgen::depth` draws them so); and of
/// open ground, between a leveled lot's bare earth (3 cm under it) and its
/// lawns and yards (4 cm over it).
pub const SIDEWALK_TOP: f32 = 0.155;
pub const ASPHALT_TOP: f32 = 0.05;
pub const GROUND_TOP: f32 = 0.005;

/// The curb: how wide it is, and how far it is dropped where a crosswalk
/// meets it, with a sloped flare either side, a landing behind it and a ramp
/// back up from there, meters ([sc-street]: the flare 1:10 and the ramp 1:12,
/// the steepest ADA 2010 allows).
pub const CURB_WIDTH: f32 = 0.3;
pub const CURB_DROP: f32 = 0.085;
pub const CUT_FLARE: f32 = 0.85;
pub const CUT_LANDING: f32 = 0.9;
pub const CUT_RAMP: f32 = 1.02;

/// [r45-crowd] How far under its full height a sidewalk lies by a crosswalk's
/// curb cut: `off` meters in from the curb's face, `along` meters along the
/// street from the middle of the crosswalk. (Drawn so by `nd_procgen`'s
/// `street::kerb`; everybody who waited to cross stood 8 cm over it.)
pub fn curb_cut(off: f32, along: f32) -> f32 {
    let flare = 1.0 - (along.abs() - CROSSWALK_HALF) / CUT_FLARE;
    let ramp = 1.0 - (off - CURB_WIDTH - CUT_LANDING) / CUT_RAMP;
    CURB_DROP * flare.clamp(0.0, 1.0) * ramp.clamp(0.0, 1.0)
}

/// One step up a flight and up a spiral, meters (about: each stair takes a
/// whole number of them). [r19-photo] Was 0.3 m, half again a real riser.
pub const STEP_RISE: f32 = 0.175;
pub const SPIRAL_STEP_RISE: f32 = 0.2;
/// The paving over a deck's concrete, meters.
pub const DECK_PAVING: f32 = 0.02;
/// The stringer along each side of a flight, meters wide.
pub const STRINGER: f32 = 0.12;
/// This near the edge between two steps a foot is on its way from one to the
/// other, meters.
const STEP_OVER: f32 = 0.03;
/// Half a walker's width: how far they keep from a stringer or a rail.
pub(crate) const HALF_BODY: f32 = 0.25;

/// How far below its top someone `s` meters down a stair stands, of `n`
/// steps `r` high and `t` deep (the last of them the floor at its foot).
fn stepped(s: f32, t: f32, r: f32, n: usize) -> f32 {
    let edge = (s / t).round().clamp(0.0, n as f32 - 1.0);
    let past = ((s - edge * t) / STEP_OVER).clamp(-1.0, 1.0);
    r * (edge + 0.5 + 0.5 * past)
}

/// A flight of steps from the edge `a`, its top at `za`, down to `b` on the
/// floor at `zb`, never the higher one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub a: Vec2,
    pub za: f32,
    pub b: Vec2,
    pub zb: f32,
}

impl Flight {
    pub fn run(&self) -> f32 {
        self.a.distance(self.b)
    }

    /// How many steps it takes, how high each is and how deep.
    pub fn steps(&self) -> (usize, f32, f32) {
        let rise = self.za - self.zb;
        let n = (rise / STEP_RISE).round().max(1.0) as usize;
        (n, rise / n as f32, self.run() / n as f32)
    }

    /// How high someone at `p` on it stands: on the step there (before `a`
    /// on the floor it leaves, past `b` on the one it leads to).
    pub fn height(&self, p: Vec2) -> f32 {
        let (n, r, t) = self.steps();
        let along = (self.b - self.a).normalize_or_zero();
        self.za - stepped((p - self.a).dot(along), t.max(1e-3), r, n)
    }
}

/// Half as wide as the steps down to a beach, meters.
pub const BEACH_STEPS_HALF: f32 = 1.2;

/// The flights of steps down from the street to the beaches
/// (`World::beach_steps`), by the cells of `STEPS_CELL` meters they are in,
/// and all of them with the lot each is on.
#[derive(Clone, Debug, Default)]
pub struct GroundSteps {
    cells: crate::hash::FastMap<(i32, i32), Vec<Flight>>,
    all: Vec<(crate::zoning::LotId, Flight)>,
}

const STEPS_CELL: f32 = 16.0;
/// How deep the wall is they go down from, meters.
const WALL_DEEP: f32 = 0.4;

impl GroundSteps {
    pub fn of(flights: impl Iterator<Item = (crate::zoning::LotId, Flight)>) -> Self {
        let mut cells: crate::hash::FastMap<(i32, i32), Vec<Flight>> = Default::default();
        let c = |v: f32| (v / STEPS_CELL).floor() as i32;
        let all: Vec<_> = flights.collect();
        for &(_, f) in &all {
            let (lo, hi) = (f.a.min(f.b) - Vec2::splat(BEACH_STEPS_HALF), f.a.max(f.b) + Vec2::splat(BEACH_STEPS_HALF));
            for x in c(lo.x)..=c(hi.x) {
                for y in c(lo.y)..=c(hi.y) {
                    cells.entry((x, y)).or_default().push(f);
                }
            }
        }
        GroundSteps { cells, all }
    }

    pub fn all(&self) -> &[(crate::zoning::LotId, Flight)] {
        &self.all
    }

    /// How far to the left (below 0) and the right of the line from `a` to
    /// `b` there is room to walk, when it goes up or down one of them or
    /// through the gap in the wall at its top.
    pub fn room_on_leg(&self, a: Vec2, b: Vec2) -> Option<(f32, f32)> {
        let dir = (b - a).normalize_or_zero();
        self.all.iter().find_map(|(_, f)| {
            let down = (f.b - f.a).normalize_or_zero();
            let ((s0, x0), (s1, x1)) = (((a - f.a).dot(down), (a - f.a).dot(down.perp())), ((b - f.a).dot(down), (b - f.a).dot(down.perp())));
            let (from, to) = (s0.min(s1).max(-WALL_DEEP), s0.max(s1).min(f.run()));
            if to - from < 0.1 || dir.dot(down).abs() < 0.7 {
                return None;
            }
            let x = x0 + (x1 - x0) * (0.5 * (from + to) - s0) / (s1 - s0);
            let (half, aside) = (BEACH_STEPS_HALF - HALF_BODY, x * dir.dot(down).signum());
            (x.abs() <= BEACH_STEPS_HALF).then_some(((-half - aside).min(0.0), (half - aside).max(0.0)))
        })
    }

    /// How high someone at `p` stands who is on one of them.
    pub fn at(&self, p: Vec2) -> Option<f32> {
        if self.cells.is_empty() {
            return None;
        }
        let on = |f: &&Flight| {
            let (d, rel) = ((f.b - f.a).normalize_or_zero(), p - f.a);
            (0.0..=f.run()).contains(&rel.dot(d)) && rel.perp_dot(d).abs() <= BEACH_STEPS_HALF
        };
        self.cells.get(&((p.x / STEPS_CELL).floor() as i32, (p.y / STEPS_CELL).floor() as i32))?.iter().find(on).map(|f| f.height(p))
    }
}

/// A spiral stair (`StairKind::Spiral`) from a deck at `z` down to the
/// sidewalk at `gz`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpiralFlight {
    pub center: Vec2,
    pub along: Vec2,
    pub out: Vec2,
    pub z: f32,
    pub gz: f32,
}

impl SpiralFlight {
    /// How many steps it takes and how high each is.
    pub fn steps(&self) -> (usize, f32) {
        let rise = self.z - self.gz;
        let n = (rise / SPIRAL_STEP_RISE).ceil().max(2.0) as usize;
        (n, rise / n as f32)
    }

    /// The share of the way down someone at `p` is, on the turn nearest
    /// `about` (it goes around more than once).
    fn share(&self, p: Vec2, about: f32) -> f32 {
        let q = p - self.center;
        let turn = q.dot(self.along).atan2(q.dot(self.out)) / (SPIRAL_TURNS * std::f32::consts::TAU);
        let once = 1.0 / SPIRAL_TURNS;
        turn + ((about - turn) / once).round() * once
    }

    fn height(&self, p: Vec2, about: f32) -> f32 {
        let (n, r) = self.steps();
        let length = SPIRAL_TURNS * std::f32::consts::TAU * SPIRAL_WALK;
        self.z - stepped(self.share(p, about) * length, length / n as f32, r, n)
    }
}

/// The floor along one leg of the walk over a footbridge.
#[derive(Clone, Copy, Debug)]
enum Floor {
    /// Level, or evenly from one height to the other: a deck, a landing, the
    /// way on to a raised path.
    Deck { a: Vec2, za: f32, b: Vec2, zb: f32 },
    Steps(Flight),
    /// About this share of the way down it.
    Spiral(SpiralFlight, f32),
}

/// The floors of a walk graph's footbridges.
#[derive(Clone, Debug, Default)]
pub struct BridgeFloors {
    /// The height of each deck at its points (`Footbridge::top`), by their
    /// exact position.
    decks: crate::hash::PosMap<(u32, u32), f32>,
    /// The sidewalk at the foot of each end's stairs.
    feet: Vec<[f32; 2]>,
    /// By a leg's exact ends, either way: its floor, and how far to the side
    /// of the line there is room to walk.
    legs: crate::hash::PosMap<[u32; 4], (Floor, f32)>,
}

fn at(p: Vec2) -> (u32, u32) {
    (p.x.to_bits(), p.y.to_bits())
}

fn between(a: Vec2, b: Vec2) -> [u32; 4] {
    [a.x.to_bits(), a.y.to_bits(), b.x.to_bits(), b.y.to_bits()]
}

impl BridgeFloors {
    /// The floors of `walk`'s footbridges, where `ground` is the height of
    /// what a walk node stands on (the ground, or a raised path's deck) and
    /// `sidewalk` the top of the paving at a foot.
    pub fn of(walk: &WalkGraph, ground: impl Fn(Vec2) -> f32, sidewalk: impl Fn(Vec2) -> f32) -> Self {
        use crate::junctions::{FOOTBRIDGE_LEVEL, FOOTBRIDGE_WIDTH};
        let mut f = Self::default();
        // The bridges and corner decks joined end to end are one level
        // walkway, `FOOTBRIDGE_LEVEL` over the highest street it crosses
        // (two runs where three meet at one point).
        let runs = walk.deck_runs();
        for p in runs.iter().flat_map(|r| &r.0) {
            f.decks.insert(at(*p), ground(*p) + FOOTBRIDGE_LEVEL);
        }
        let mut level = false;
        while !level {
            level = true;
            for (pts, _) in &runs {
                let z = pts.iter().map(|&p| f.deck(p)).fold(f32::MIN, f32::max);
                for p in pts {
                    level &= f.decks.insert(at(*p), z) == Some(z);
                }
            }
        }
        let on_deck = FOOTBRIDGE_WIDTH * 0.5 - HALF_BODY - 0.1;
        for fb in &walk.footbridges {
            let z = f.deck(fb.top[0]).max(f.deck(fb.top[1]));
            f.level(fb.top[0], fb.top[1], z + DECK_PAVING, on_deck);
            let mut feet = [z; 2];
            for i in 0..2 {
                let (st, top) = (&fb.stairs[i], fb.top[i]);
                if fb.joined[i] {
                    continue;
                }
                let gz = sidewalk(fb.foot[i]);
                feet[i] = gz;
                let flights = st.flights(top, fb.foot[i], z, gz);
                match st.kind {
                    StairKind::Switchback if st.path.len() >= 8 => {
                        let p: Vec<Vec2> = st.path.iter().map(|x| x.0).collect();
                        let side = SWITCHBACK_FLIGHT * 0.5 - STRINGER - HALF_BODY;
                        for k in 0..2 {
                            f.level(p[k], p[k + 1], z + DECK_PAVING, side);
                        }
                        f.leg(p[2], p[3], Floor::Steps(flights[0]), side);
                        for k in 3..6 {
                            f.level(p[k], p[k + 1], flights[0].zb, side);
                        }
                        f.leg(p[6], p[7], Floor::Steps(flights[1]), side);
                    }
                    StairKind::Spiral if st.path.len() > 3 => {
                        for k in 0..2 {
                            f.level(st.path[k].0, st.path[k + 1].0, z + DECK_PAVING, SPIRAL_ASIDE);
                        }
                        let spiral = st.spiral(z, gz);
                        let pieces = (st.path.len() - 3) as f32;
                        for k in 3..st.path.len() {
                            f.leg(st.path[k - 1].0, st.path[k].0, Floor::Spiral(spiral, (k as f32 - 2.5) / pieces), SPIRAL_ASIDE);
                        }
                    }
                    _ => {
                        if let Some(flight) = flights.first() {
                            f.leg(top, fb.foot[i], Floor::Steps(*flight), fb.width * 0.5 - STRINGER - HALF_BODY);
                        }
                    }
                }
            }
            f.feet.push(feet);
        }
        for &[a, b] in &walk.footbridge_links {
            f.level(a, b, f.deck(a) + DECK_PAVING, on_deck);
        }
        // On to a raised path's deck (`Footbridge::path_join`).
        for &(m, n) in &walk.raised {
            let (a, b) = (walk.nodes[m as usize].pos, walk.nodes[n as usize].pos);
            if !f.legs.contains_key(&between(a, b)) {
                let [za, zb] = [a, b].map(|p| f.decks.get(&at(p)).copied().unwrap_or_else(|| ground(p)));
                let [a1, b1] = level_ends(a, b);
                f.leg(a, b, Floor::Deck { a: a1, za, b: b1, zb }, on_deck);
            }
        }
        f
    }

    fn leg(&mut self, a: Vec2, b: Vec2, floor: Floor, side: f32) {
        self.legs.insert(between(a, b), (floor, side));
        self.legs.insert(between(b, a), (floor, side));
    }

    fn level(&mut self, a: Vec2, b: Vec2, z: f32, side: f32) {
        self.leg(a, b, Floor::Deck { a, za: z, b, zb: z }, side);
    }

    /// The height of the deck through `top`, a point of its line (its
    /// concrete: the paving is `DECK_PAVING` over it).
    pub fn deck(&self, top: Vec2) -> f32 {
        self.decks.get(&at(top)).copied().unwrap_or(crate::junctions::FOOTBRIDGE_LEVEL)
    }

    /// The top of the sidewalk at the foot of footbridge `k`'s stairs at
    /// end `i`.
    pub fn foot(&self, k: usize, i: usize) -> f32 {
        self.feet.get(k).map_or(0.0, |f| f[i])
    }

    /// How high someone at `p` stands on the leg from `a` to `b` of a walk
    /// over a footbridge. None: it is no such leg.
    pub fn on_leg(&self, a: Vec2, b: Vec2, p: Vec2) -> Option<f32> {
        if self.legs.is_empty() {
            return None;
        }
        Some(match self.legs.get(&between(a, b))?.0 {
            Floor::Deck { a, za, b, zb } => za + (zb - za) * geom::project_on_segment(p, a, b).0,
            Floor::Steps(flight) => flight.height(p),
            Floor::Spiral(spiral, about) => spiral.height(p, about),
        })
    }

    /// How far to the side of that leg's line there is room to walk.
    pub fn room_on_leg(&self, a: Vec2, b: Vec2) -> Option<f32> {
        self.legs.get(&between(a, b)).map(|l| l.1)
    }
}

/// Between which two points the deck from the end `a` of a footbridge to the
/// raised path it joins at `b` (or the other way) goes up or down, evenly:
/// level over the bridge's own end, and around the corner on to the path.
pub fn level_ends(a: Vec2, b: Vec2) -> [Vec2; 2] {
    let level = (b - a).normalize_or_zero() * JOIN_LEVEL.min(a.distance(b) * 0.25);
    [a + level, b - level]
}

/// How far the deck between a footbridge and a raised path is level from
/// either end, meters.
const JOIN_LEVEL: f32 = 2.0;

/// How far to the side of a spiral's walk line there is room: between its
/// column and its rail.
const SPIRAL_ASIDE: f32 = SPIRAL_OUTER - SPIRAL_WALK - HALF_BODY;

impl Stair {
    /// The flights of steps of these stairs, from the paving of a deck at `z`
    /// with its end at `top` down to the sidewalk at `foot`, at `gz`: one, two
    /// with a landing between them (a switchback's), none for a spiral.
    pub fn flights(&self, top: Vec2, foot: Vec2, z: f32, gz: f32) -> Vec<Flight> {
        let z = z + DECK_PAVING;
        match self.kind {
            StairKind::Spiral => Vec::new(),
            StairKind::Switchback if self.path.len() >= 8 => {
                let p = &self.path;
                let half_way = gz + (z - gz) * p[3].1 / p[2].1.max(0.1);
                vec![Flight { a: p[2].0, za: z, b: p[3].0, zb: half_way }, Flight { a: p[6].0, za: half_way, b: p[7].0, zb: gz }]
            }
            _ => {
                let run = top.distance(foot);
                if run < 0.5 {
                    return Vec::new();
                }
                // [r19-photo] From the deck's edge (`head` on from the top
                // node), not from under the deck: the first steps were inside
                // the slab and the flight came out under it a meter below the
                // deck's top.
                let head = top + (foot - top) / run * self.head.min(run * 0.5);
                // (By a slope the sidewalk may lie higher than the deck.)
                vec![if z < gz { Flight { a: foot, za: gz, b: head, zb: z } } else { Flight { a: head, za: z, b: foot, zb: gz } }]
            }
        }
    }

    /// These stairs as a spiral from the paving of a deck at `z` to the
    /// sidewalk at `gz`.
    pub fn spiral(&self, z: f32, gz: f32) -> SpiralFlight {
        SpiralFlight { center: self.center, along: self.along, out: self.out, z: z + DECK_PAVING, gz }
    }
}

impl WalkGraph {
    /// [walk-crossings] The footbridges' decks joined end to end into runs:
    /// each a line of points (the tops of the bridges, in order) and whether
    /// it closes on itself (a ring around a junction).
    pub fn deck_runs(&self) -> Vec<(Vec<Vec2>, bool)> {
        let mut pieces: Vec<[Vec2; 2]> = self.footbridges.iter().map(|f| f.top).collect();
        pieces.extend(self.footbridge_links.iter().copied());
        pieces.retain(|p| p[0].distance(p[1]) > 1e-3);
        let mut by_point: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (i, p) in pieces.iter().enumerate() {
            for q in p {
                by_point.entry(at(*q)).or_default().push(i);
            }
        }
        let mut used = vec![false; pieces.len()];
        let mut runs = Vec::new();
        // Walk on from `from` along unused pieces until the run ends or closes.
        let extend = |start: usize, from: Vec2, used: &mut Vec<bool>| -> (Vec<Vec2>, bool) {
            let mut pts = vec![from];
            let mut i = start;
            let mut here = from;
            loop {
                used[i] = true;
                let p = pieces[i];
                let next = if at(p[0]) == at(here) { p[1] } else { p[0] };
                pts.push(next);
                here = next;
                if at(here) == at(from) {
                    pts.pop();
                    return (pts, true);
                }
                let Some(&j) = by_point.get(&at(here)).and_then(|v| v.iter().find(|&&j| !used[j])) else { return (pts, false) };
                i = j;
            }
        };
        // Open runs first, from their free ends (points with one piece).
        for (i, p) in pieces.iter().enumerate() {
            for q in p {
                if !used[i] && by_point.get(&at(*q)).is_some_and(|v| v.len() == 1) {
                    let (pts, closed) = extend(i, *q, &mut used);
                    runs.push((pts, closed));
                }
            }
        }
        for i in 0..pieces.len() {
            if !used[i] {
                let (pts, closed) = extend(i, pieces[i][0], &mut used);
                runs.push((pts, closed));
            }
        }
        runs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a step the foot is on the step, at its edge on the way to the next
    /// one, and past either end on the floor there.
    #[test]
    fn a_foot_on_a_flight_is_on_a_step() {
        let f = Flight { a: Vec2::ZERO, za: 6.0, b: Vec2::new(9.0, 0.0), zb: 0.05 };
        let (n, r, t) = f.steps();
        assert_eq!(n, 34);
        assert_eq!(f.height(Vec2::new(-0.5, 0.0)), 6.0);
        assert!((f.height(Vec2::new(9.5, 0.3)) - 0.05).abs() < 1e-4);
        for k in 0..n {
            let mid = Vec2::new(t * (k as f32 + 0.5), 0.4);
            assert!((f.height(mid) - (6.0 - r * (k + 1) as f32)).abs() < 1e-3, "step {k}");
        }
        assert!((f.height(Vec2::new(t * 3.0, 0.0)) - (6.0 - r * 3.5)).abs() < 1e-3, "half way over at the edge");
    }

    /// Once around and a quarter: each turn at its own height.
    #[test]
    fn a_foot_on_a_spiral_is_on_the_step_of_its_turn() {
        let st = Stair::plan(Vec2::ZERO, Vec2::X, Vec2::Y, SPIRAL_NEEDS, 6.0);
        assert_eq!(st.kind, StairKind::Spiral);
        let s = st.spiral(6.0 - DECK_PAVING, 0.0);
        let (n, r) = s.steps();
        for k in 0..n {
            let share = (k as f32 + 0.5) / n as f32;
            for out in [0.8, SPIRAL_WALK, 1.4] {
                let h = s.height(st.spiral_point(share, out), share + 0.05);
                assert!((h - (6.0 - r * (k + 1) as f32)).abs() < 1e-2, "step {k}: {h}");
            }
        }
    }
}
