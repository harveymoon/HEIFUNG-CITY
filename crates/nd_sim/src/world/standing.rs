//! [r45-crowd] Standing room: one rule for everybody who stands and waits
//! outdoors, whatever for: to cross, for a bus, a boat, a train or a cab, at a
//! shop's door for lunch, at a sight, or because a trip came to nothing.
//!
//! Each kind of spot (`Spot`) has its places, in the order they fill. A
//! newcomer takes the first one that is good ground (`Ground`: not on the
//! road, in a bike's way, in a wall, on somebody's lot, in a doorway or in the
//! water) with nobody within `STAND_SPACE` of it (`standing::Room`), and
//! keeps it until they leave. (Every crossing used to fan its people out
//! behind its own curb point, and most others stood on one point each: two
//! crossings, a stop and a station's door at one corner put 205 people inside
//! one another.)

use super::*;
use crate::geom::{distance_to_outline, point_in_polygon, project_on_segment, Grid};
use crate::hash::FastMap;
use crate::pedestrians::RideLeg;
use crate::roads::{RoadNetwork, GRADE_SEPARATION};
use crate::standing::{self, behind_a_curb, beyond_the_knot, knot, CURB_CLEAR};
use crate::transit::TransitLeg;
use crate::zoning::SIDEWALK;

/// Nearer to a building's door than this nobody stands and waits, meters.
const DOORWAY: f32 = 1.1;
/// Off a lot's line (a wall, a fence, a hedge), and the width along a
/// building's that stays free for those who pass while there is other room.
const WALL_CLEAR: f32 = 0.3;
const WAY_PAST: f32 = 0.9;
/// Off a track's middle, meters.
const RAIL_CLEAR: f32 = crate::roads::RAIL_HALF_WIDTH + 0.6;
/// Riders against a one-way street ride along its sidewalk's curb side, this
/// far off the curb (`street_path`); nobody stands this near their line.
const CONTRA_LINE: f32 = 0.35 * SIDEWALK;
const CONTRA_CLEAR: f32 = 0.5;
/// The ground of a spot people stand around is looked up this far about it,
/// and with every place there taken this far; and with none there to stand
/// on, the nearest is looked for this far off, meters.
const KNOT: f32 = 6.5;
const BEYOND: f32 = 16.5;
const FAR_LOOK: f32 = 28.0;
/// No lot further off than this has a say in the room beside a leg of a walk,
/// or in the places of a spot, meters.
const BESIDE_A_LEG: f32 = 6.0;
const ABOUT_A_SPOT: f32 = 2.0 * FAR_LOOK + 2.0;
/// Most spots whose places are kept (they are found again when needed).
const SPOTS_KEPT: usize = 6000;
/// Most lots built on or cleared before everything is found afresh.
const CHANGES_KEPT: usize = 1000;
/// Most legs of walks, and of rides, whose room is kept.
const LEGS_KEPT: usize = 1 << 16;

/// Something to wait at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Spot {
    /// To cross at a crossing, at its end `a` (0) or `b` (1).
    Curb(u32, u8),
    /// For a bus, at the stop on this point.
    Stop(SegmentId, [u32; 2]),
    /// For a boat, on this terminal's pier (in the rain, under its shelter
    /// first).
    Pier(BuildingId, bool),
    /// For a train, on this station's platform.
    Platform(BuildingId),
    /// For anything else, around this point, this high over the ground
    /// (tenths of a meter: a street on an embankment, a viaduct).
    Around([u32; 2], i16),
    /// The same, further off, when all there is around it is taken
    /// (`World::free_place`): six people turned away at a door with a
    /// footbridge's stairs right in front of it stood on one point.
    Beyond([u32; 2], i16),
    /// Just out of a door or off a ride at this point, about to set off.
    Out([u32; 2]),
}

fn bits(p: Vec2) -> [u32; 2] {
    [p.x.to_bits(), p.y.to_bits()]
}

fn point(b: [u32; 2]) -> Vec2 {
    Vec2::new(f32::from_bits(b[0]), f32::from_bits(b[1]))
}

impl Spot {
    pub fn around(p: Vec2, up: f32) -> Spot {
        Spot::Around(bits(p), (up * 10.0).round() as i16)
    }

    pub fn out(p: Vec2) -> Spot {
        Spot::Out(bits(p))
    }
}

/// How good a piece of ground is to stand on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    No,
    /// It would leave no way past along the wall: only when all else is taken.
    Tight,
    Good,
}

/// A carriageway near a spot.
#[derive(Clone, Copy, Debug)]
struct Strip {
    a: Vec2,
    b: Vec2,
    /// Its ends, to know a corner by.
    ends: [NodeId; 2],
    /// How far off its middle nobody stands.
    half: f32,
    /// The curb is this much nearer (`half` less the clear width).
    curb: f32,
    /// Out from its middle to the side whose sidewalk riders ride against a
    /// one-way street; zero: neither.
    contra: Vec2,
}

/// A lot near a spot.
#[derive(Clone, Debug)]
struct Plot {
    outline: Vec<Vec2>,
    built: bool,
}

/// What there is on the ground about a spot, looked up once.
#[derive(Clone, Debug, Default)]
struct Ground {
    strips: Vec<Strip>,
    /// Two of them that meet at a corner, and the radius it is rounded with.
    corners: Vec<(usize, usize, f32)>,
    rails: Vec<(Vec2, Vec2)>,
    plots: Vec<Plot>,
    doors: Vec<Vec2>,
    /// The flights of footbridge stairs, and the bikes locked at a rack: center
    /// lines, and half the width.
    stairs: Vec<(Vec2, Vec2, f32)>,
    /// What a park's own ground is taken up by (`ParkLayout::taken_ground`).
    closed: Vec<(Vec2, f32)>,
    /// Up on a deck: only as wide as the street and its sidewalks there, and
    /// whatever lies below it (lots, water) is nothing to who stands on it.
    deck: bool,
    /// The paths up on a deck (middle line, half the width): along their
    /// railings.
    raised_paths: Vec<(Vec2, Vec2, f32)>,
}

impl Ground {
    fn look(&self, w: &World, p: Vec2) -> Look {
        let mut on_the_way = false;
        for s in &self.strips {
            let q = project_on_segment(p, s.a, s.b).1;
            let d = p.distance(q);
            if d < s.half {
                return Look::No;
            }
            let out = d - s.curb;
            on_the_way |= out < SIDEWALK - WALL_CLEAR;
            if s.contra != Vec2::ZERO && (out - CONTRA_LINE).abs() < CONTRA_CLEAR && (p - q).dot(s.contra) > 0.8 * d {
                return Look::No;
            }
        }
        let by_the_rail = |&(a, b, half): &(Vec2, Vec2, f32)| (half * 0.5..half - CURB_CLEAR).contains(&project_on_segment(p, a, b).1.distance(p));
        if self.deck && !on_the_way && !self.raised_paths.iter().any(by_the_rail) {
            return Look::No;
        }
        for &(i, j, r) in &self.corners {
            // The curb is rounded off where two streets meet, and the
            // asphalt fills the corner outside the curve.
            let (qa, qb) = (project_on_segment(p, self.strips[i].a, self.strips[i].b).1, project_on_segment(p, self.strips[j].a, self.strips[j].b).1);
            let (da, db) = (p.distance(qa) - self.strips[i].curb, p.distance(qb) - self.strips[j].curb);
            if da >= r || db >= r {
                continue;
            }
            let c = (p - qa).normalize_or_zero().dot((p - qb).normalize_or_zero());
            let (x, y) = (r - da, r - db);
            if c.abs() < 0.95 && (x * x + y * y - 2.0 * c * x * y) / (1.0 - c * c) > (r - CURB_CLEAR) * (r - CURB_CLEAR) {
                return Look::No;
            }
        }
        let on_rail = self.rails.iter().any(|&(a, b)| project_on_segment(p, a, b).1.distance(p) < RAIL_CLEAR);
        let on_stairs = self.stairs.iter().any(|&(a, b, half)| project_on_segment(p, a, b).1.distance(p) < half);
        if on_rail || on_stairs || self.doors.iter().any(|d| d.distance(p) < DOORWAY) || self.closed.iter().any(|(c, r)| c.distance(p) < r + WALL_CLEAR) {
            return Look::No;
        }
        let mut look = Look::Good;
        for plot in &self.plots {
            let off = distance_to_outline(p, &plot.outline);
            if off < WALL_CLEAR || (off < 60.0 && point_in_polygon(p, &plot.outline)) {
                return Look::No;
            }
            if plot.built && off < WAY_PAST {
                look = Look::Tight;
            }
        }
        if !self.deck && !w.landscape.is_flat() && w.landscape.is_water(p) && w.pier_deck_at(p).is_none() {
            return Look::No;
        }
        look
    }
}

/// How the places of a spot lie, in the order they fill.
#[derive(Clone, Debug)]
enum Shape {
    /// `behind_a_curb`, along and toward the street.
    Curb(Vec2, Vec2),
    /// Around it (`standing::knot`, `beyond_the_knot`).
    Knot(&'static [Vec2]),
    Own(Vec<Vec2>),
}

/// A spot's places.
#[derive(Clone, Debug)]
struct Table {
    at: Vec2,
    level: f32,
    shape: Shape,
    ground: Ground,
    /// Places of the shape looked at so far.
    looked: usize,
    good: Vec<Vec2>,
    tight: Vec<Vec2>,
    /// As in `Places::changes`.
    seen: usize,
}

impl Table {
    /// Look at the shape's places until one more is good; false when there
    /// are none left.
    fn more(&mut self, w: &World) -> bool {
        loop {
            let k = self.looked;
            let p = match &self.shape {
                Shape::Curb(along, toward) => behind_a_curb().get(k).map(|p| self.at + *along * p.x + *toward * p.y),
                Shape::Knot(places) => places.get(k).map(|p| self.at + *p),
                Shape::Own(v) => v.get(k).copied(),
            };
            let Some(p) = p else { return false };
            self.looked += 1;
            match if matches!(self.shape, Shape::Own(_)) { Look::Good } else { self.ground.look(w, p) } {
                Look::Good => {
                    self.good.push(p);
                    return true;
                }
                Look::Tight => self.tight.push(p),
                Look::No => {}
            }
        }
    }

    /// The first good place `keep` takes.
    fn first(&mut self, w: &World, mut keep: impl FnMut(Vec2) -> bool) -> Option<Vec2> {
        let mut k = 0;
        loop {
            while let Some(&p) = self.good.get(k) {
                k += 1;
                if keep(p) {
                    return Some(p);
                }
            }
            if !self.more(w) {
                return self.tight.iter().copied().find(|p| keep(*p));
            }
        }
    }

    /// May someone stay at `p`, where they stand already?
    fn holds(&self, w: &World, p: Vec2) -> bool {
        match &self.shape {
            Shape::Own(v) => v.iter().any(|q| q.distance_squared(p) < 0.01),
            Shape::Knot(_) if p.distance(self.at) > KNOT => false,
            _ => self.ground.look(w, p) != Look::No,
        }
    }
}

/// What a leg of a walk is like: the room either side of it (`walk_room`), and
/// `Walker::level`.
pub(super) type WalkLeg = ((f32, f32), bool);

/// The places of the spots in use, and what they are found from. Not saved,
/// and worth nothing but time: found again from the city as it is.
#[derive(Clone, Debug, Default)]
pub(crate) struct Places {
    /// What they were found in: the walk graph, the roads, the lots and the
    /// buildings as they were.
    key: (u64, u64, usize, usize),
    tables: FastMap<Spot, Table>,
    /// The lots by where they are, and the lower steps of the footbridges'
    /// stairs (`Stair::footprint`).
    lots: Vec<LotId>,
    lot_grid: Grid,
    /// Which of those lots are built on; and the bounds of each that was built
    /// on or cleared since they were found. Whatever is kept here comes with
    /// how many of these it has seen: it holds as long as none of the rest is
    /// near it (`Places::holds`).
    built: Vec<bool>,
    changes: Vec<(Vec2, Vec2)>,
    steps: Vec<(Vec2, Vec2, f32)>,
    step_grid: Grid,
    /// The room either side of a leg of a walk (`World::walk_room`), by its
    /// ends.
    rooms: FastMap<[u32; 4], (WalkLeg, usize)>,
    /// The legs ridden (`World::ride_leg`), by their ends and the plan.
    rides: FastMap<u64, RideLeg>,
    /// Where each of those who stand was last found to stand well.
    well: slotmap::SecondaryMap<CitizenId, (Vec2, usize)>,
}

impl Places {
    /// Was nothing built or cleared within `by` of the box from `a` to `b` but
    /// for the first `seen` of the changes?
    fn holds(&self, seen: usize, a: Vec2, b: Vec2, by: f32) -> bool {
        self.changes.get(seen..).is_some_and(|new| !new.iter().any(|c| crate::geom::boxes_overlap(*c, (a.min(b), a.max(b)), by)))
    }

    /// What stands on the sidewalks is not what it was.
    pub(super) fn forget(&mut self) {
        self.tables.clear();
        self.well.clear();
    }
}

impl World {
    /// What the places kept were worked out for.
    fn places_key(&self) -> (u64, u64, usize, usize) {
        (self.walk.version, self.roads.version, self.lots.len(), self.buildings.len())
    }

    /// The places kept, up to date with the city: taken out of the world to
    /// work with (`put_places` when done).
    fn take_places(&mut self) -> Places {
        let mut p = std::mem::take(&mut self.peds.places);
        let key = self.places_key();
        if p.key != key || (p.lots.is_empty() && !self.lots.is_empty()) {
            self.look_again(&mut p, key);
        }
        if p.tables.len() > SPOTS_KEPT {
            p.tables.clear();
        }
        if p.rooms.len().max(p.rides.len()) > LEGS_KEPT {
            p.rooms.clear();
            p.rides.clear();
        }
        p
    }

    /// The city has changed since the places were found: forget those it may
    /// have changed. All of them; but when it is only that something was built
    /// or cleared (in a growing city that is every few minutes), those near the
    /// lots it was on, when they are asked for (`Places::holds`). A ride keeps
    /// to the road, whatever is built beside it.
    fn look_again(&self, p: &mut Places, key: (u64, u64, usize, usize)) {
        let built = |id: &LotId| self.lots.get(*id).is_some_and(|l| l.building.is_some());
        let before = p.changes.len();
        if (p.key.0, p.key.1, p.key.2) == (key.0, key.1, key.2) && !p.lots.is_empty() {
            for (id, was) in p.lots.iter().zip(&mut p.built) {
                let now = built(id);
                if std::mem::replace(was, now) != now {
                    p.changes.extend(self.lots.get(*id).map(|l| crate::geom::bounds(&l.polygon)));
                }
            }
        } else {
            p.lots = self.lots.keys().collect();
            p.built = p.lots.iter().map(built).collect();
            p.lot_grid = Grid::new(24.0, self.lots.values().map(|l| crate::geom::bounds(&l.polygon)));
            p.steps = self.walk.footbridges.iter().flat_map(|f| &f.stairs).filter_map(|s| s.footprint()).collect();
            p.step_grid = Grid::new(24.0, p.steps.iter().map(|s| (s.1, s.1)));
        }
        if (p.key.0, p.key.1) != (key.0, key.1) {
            p.rides.clear();
        }
        p.key = key;
        if p.changes.len() == before || p.changes.len() > CHANGES_KEPT {
            p.changes.clear();
            p.tables.clear();
            p.rooms.clear();
            p.well.clear();
        }
    }

    fn lots_in<'a>(&'a self, places: &Places, lo: Vec2, hi: Vec2) -> Vec<&'a Lot> {
        places.lot_grid.in_box(lo, hi).into_iter().filter_map(|k| self.lots.get(*places.lots.get(k as usize)?)).collect()
    }

    /// The ground within `reach` of `at`, at `level`. A lot `at` lies well
    /// inside of (a park, a yard) is where they are, not somebody else's.
    fn standing_ground(&self, places: &Places, at: Vec2, reach: f32, level: f32, doors: bool) -> Ground {
        let mut g = Ground { deck: level.abs() >= GRADE_SEPARATION, ..Default::default() };
        for sid in self.roads.segments_near(at, reach + 20.0) {
            let s = self.roads.segment(sid);
            let (a, b) = self.roads.segment_points(sid);
            let (t, q) = project_on_segment(at, a, b);
            if (self.roads.segment_level(sid, t) - level).abs() >= GRADE_SEPARATION || (s.tunnel && level > -GRADE_SEPARATION) {
                continue;
            }
            let d = q.distance(at) - reach;
            match s.kind {
                crate::roads::RoadKind::Path => {
                    if g.deck && d < s.half_width() {
                        g.raised_paths.push((a, b, s.half_width()));
                    }
                }
                crate::roads::RoadKind::Rail => {
                    if d < RAIL_CLEAR + crate::rail::TRACK_OFFSET {
                        let off = (b - a).normalize_or_zero().perp() * crate::rail::TRACK_OFFSET;
                        if s.tracks() > 1 {
                            g.rails.extend([(a + off, b + off), (a - off, b - off)]);
                        } else {
                            g.rails.push((a, b));
                        }
                    }
                }
                _ => {
                    let curb = s.half_width();
                    if d < curb + SIDEWALK {
                        let along = (b - a).normalize_or_zero();
                        // To the right of the way b to a, and of a to b.
                        let contra = if RoadNetwork::against_one_way(s, s.b) {
                            Vec2::new(along.y, -along.x)
                        } else if RoadNetwork::against_one_way(s, s.a) {
                            Vec2::new(-along.y, along.x)
                        } else {
                            Vec2::ZERO
                        };
                        g.strips.push(Strip { a, b, ends: [s.a, s.b], half: curb + CURB_CLEAR, curb, contra });
                    }
                }
            }
        }
        for i in 0..g.strips.len() {
            for j in 0..i {
                let (s, o) = (&g.strips[i], &g.strips[j]);
                let Some(n) = s.ends.into_iter().find(|n| o.ends.contains(n)) else { continue };
                let away = |x: &Strip| if x.ends[0] == n { x.b - x.a } else { x.a - x.b }.normalize_or_zero();
                let c = away(s).dot(away(o));
                if c.abs() > 0.95 {
                    continue;
                }
                // (As the junction is drawn: `nd_procgen`'s street corners.)
                let r = (0.6 * s.curb.min(o.curb)).clamp(3.0, 6.0).min(crate::walk::CORNER_TANGENT_MAX * ((1.0 - c) / (1.0 + c)).sqrt());
                g.corners.push((i, j, r));
            }
        }
        let lots = if g.deck { Vec::new() } else { self.lots_in(places, at - Vec2::splat(reach), at + Vec2::splat(reach)) };
        for lot in lots {
            if doors && lot.building.is_some() {
                g.doors.push(lot.entrance());
            }
            if let Some(park) = &lot.park {
                g.closed.extend(park.taken_ground());
                g.plots.extend(park.car_park.as_ref().map(|yard| Plot { outline: yard.outline.to_vec(), built: false }));
            }
            if point_in_polygon(at, &lot.polygon) && distance_to_outline(at, &lot.polygon) > 0.5 {
                continue;
            }
            g.plots.push(Plot { outline: lot.polygon.clone(), built: lot.building.is_some() });
        }
        if !g.deck {
            g.stairs.extend(self.vehicles.bikes.near(at, reach + 14.0).into_iter().map(|(_, rack, _)| rack.ground()));
        }
        for fb in &self.walk.footbridges {
            for (i, st) in fb.stairs.iter().enumerate() {
                if fb.foot[i].distance(at) > reach + 14.0 {
                    continue;
                }
                let half = fb.width * 0.5 + 0.3;
                g.stairs.extend(st.path.windows(2).map(|z| (z[0].0, z[1].0, half)));
                if st.path.is_empty() {
                    g.stairs.push((fb.top[i], fb.foot[i], half));
                }
            }
        }
        g
    }

    /// How high over the ground the street `segment` is by `p`, meters.
    fn street_level(&self, segment: SegmentId, p: Vec2) -> f32 {
        self.roads.try_segment(segment).map_or(0.0, |_| {
            let (a, b) = self.roads.segment_points(segment);
            self.roads.segment_level(segment, project_on_segment(p, a, b).0)
        })
    }

    /// The places of `spot`, none looked at yet.
    fn table_of(&self, places: &Places, spot: Spot) -> Option<Table> {
        let (at, level, shape) = match spot {
            Spot::Curb(cr, end) => {
                let c = self.walk.crossings.get(cr as usize)?;
                let (a, b) = (self.walk.nodes.get(c.a as usize)?.pos, self.walk.nodes.get(c.b as usize)?.pos);
                let (at, far) = if end == 0 { (a, b) } else { (b, a) };
                let toward = (far - at).normalize_or_zero();
                (at, self.street_level(c.segment, at), Shape::Curb(Vec2::new(-toward.y, toward.x), toward))
            }
            Spot::Around(p, up) => (point(p), up as f32 * 0.1, Shape::Knot(knot())),
            Spot::Beyond(p, up) => (point(p), up as f32 * 0.1, Shape::Knot(beyond_the_knot())),
            Spot::Out(p) => (point(p), 0.0, Shape::Knot(knot())),
            Spot::Stop(segment, p) => {
                let at = point(p);
                self.roads.try_segment(segment).filter(|s| s.alive)?;
                let (a, b) = self.roads.segment_points(segment);
                let away = (at - project_on_segment(at, a, b).1).normalize_or_zero();
                // The way the bus comes from: traffic keeps right.
                let back = Vec2::new(-away.y, away.x);
                let level = self.street_level(segment, at);
                let ground = self.standing_ground(places, at, 24.0, level, true);
                let all = (0..80).map(|k| {
                    let (along, off) = standing::stop_place(k);
                    let jit = |salt: u64| crate::hash::hash01(k as u64, salt, 0xB05) - 0.5;
                    at + back * (along + 0.12 * jit(1)) + away * (off + 0.08 * jit(2))
                });
                (at, level, Shape::Own(all.filter(|q| ground.look(self, *q) != Look::No).collect()))
            }
            Spot::Pier(b, rain) => {
                let port = self.ports.port_of(b)?;
                let [root, tip] = port.pier;
                (root, 0.0, Shape::Own(pier_places(root, tip, port.berth, port.kind.pier().1, rain)))
            }
            Spot::Platform(b) => {
                let link = self.buildings.get(b)?.rail.as_ref()?;
                let along = link.along();
                let out = link.out();
                let [a, b] = link.waiting_line();
                let (mid, len) = ((a + b) * 0.5, a.distance(b));
                // (Beside a station: from a step back from the edge to the
                // benches at the back.)
                let (lo, hi) = if link.island() { (0.9 - crate::rail::ISLAND_HALF, crate::rail::ISLAND_HALF - 0.9) } else { (-1.2, 1.0) };
                (mid, 0.0, Shape::Own(standing::along_a_platform(len, lo, hi).into_iter().map(|p| mid + along * p.x + out * p.y).collect()))
            }
        };
        let reach = match spot {
            Spot::Curb(..) => 11.0,
            Spot::Beyond(..) => BEYOND,
            _ => KNOT,
        };
        let ground = if matches!(shape, Shape::Own(_)) { Ground::default() } else { self.standing_ground(places, at, reach, level, !matches!(spot, Spot::Out(_))) };
        let mut table = Table { at, level, shape, ground, looked: 0, good: Vec::new(), tight: Vec::new(), seen: 0 };
        // No room at all to stand there (the middle of a wide road, a pond, a
        // yard): around the nearest place that has.
        if matches!(spot, Spot::Around(..)) && !table.more(self) && table.tight.is_empty() {
            let far = self.standing_ground(places, at, FAR_LOOK, level, true);
            let ring = |k: usize| (0..8 + 4 * k).map(move |i| at + Vec2::from_angle(std::f32::consts::TAU * i as f32 / (8 + 4 * k) as f32) * (6.0 + 3.0 * k as f32));
            if let Some(p) = (0..8).flat_map(ring).find(|p| far.look(self, *p) == Look::Good) {
                table = Table { at: p, level, shape: Shape::Knot(knot()), ground: self.standing_ground(places, p, KNOT, level, true), looked: 0, good: Vec::new(), tight: Vec::new(), seen: 0 };
            }
        }
        Some(table)
    }

    /// Work with the places of `spot` (None: it has none, a stop taken away).
    fn with_table<T>(&mut self, spot: Spot, f: impl FnOnce(&World, &mut Table) -> T) -> Option<T> {
        let mut places = self.take_places();
        let kept = places.tables.remove(&spot).filter(|t| places.holds(t.seen, t.at, t.at, ABOUT_A_SPOT));
        let table = kept.or_else(|| self.table_of(&places, spot));
        let out = table.map(|mut t| {
            t.seen = places.changes.len();
            let out = f(self, &mut t);
            places.tables.insert(spot, t);
            out
        });
        self.peds.places = places;
        out
    }

    /// The first free place of `spot` within `reach` of `from`, for `me`.
    pub(super) fn free_place(&mut self, spot: Spot, me: u64, from: Vec2, reach: f32) -> Option<Vec2> {
        let find = |w: &World, t: &mut Table| {
            let level = t.level;
            t.first(w, |p| from.distance_squared(p) <= reach * reach && w.peds.room.free(p, level, me))
        };
        let found = self.with_table(spot, find)?;
        match spot {
            Spot::Around(p, up) if found.is_none() => self.with_table(Spot::Beyond(p, up), find)?,
            _ => found,
        }
    }

    /// Where a visitor who comes to `p` to look at something stands.
    pub(super) fn visitor_place(&mut self, id: crate::tourism::TouristId, p: Vec2) -> Vec2 {
        let me = standing::visitor(id);
        let at = self.free_place(Spot::around(p, 0.0), me, p, f32::INFINITY).unwrap_or(p);
        self.peds.room.anyone(me, at, at, 0.0);
        at
    }

    /// The nth to set off from `p` this tick starts from here.
    pub(super) fn doorstep(&mut self, p: Vec2, n: usize) -> Vec2 {
        if n == 0 {
            return p;
        }
        let mut k = 0;
        self.with_table(Spot::out(p), |w, t| {
            t.first(w, |_| {
                k += 1;
                k > n
            })
        })
        .flatten()
        .unwrap_or(p)
    }

    /// [r46-estates] Where `n` people put out of a building at once stand,
    /// from its door outward. Found from the city as it is this moment, not
    /// from the places kept: a road edit pulls houses down in the middle of
    /// its work.
    pub(super) fn places_outside(&self, door: Vec2, n: usize) -> Vec<Vec2> {
        let mut at: Vec<Vec2> = Vec::with_capacity(n);
        if n > 1 {
            let r = Vec2::splat(ABOUT_A_SPOT);
            let near = |l: &Lot| crate::geom::boxes_overlap(crate::geom::bounds(&l.polygon), (door - r, door + r), 0.0);
            let lots: Vec<LotId> = self.lots.iter().filter(|(_, l)| near(l)).map(|(id, _)| id).collect();
            let lot_grid = Grid::new(24.0, lots.iter().map(|id| crate::geom::bounds(&self.lots[*id].polygon)));
            let here = Places { lots, lot_grid, ..Default::default() };
            for spot in [Spot::out(door), Spot::Beyond(bits(door), 0)] {
                let Some(mut t) = self.table_of(&here, spot).filter(|_| at.len() < n) else { continue };
                t.first(self, |p| {
                    at.push(p);
                    at.len() >= n
                });
            }
        }
        at.resize(n, door);
        at
    }

    /// Where a walker who cannot cross yet waits at the end `curb` of
    /// crossing `cr`: where they stand already (`kept`), closing up when room
    /// opens well nearer the crossing; else the first free place within
    /// `reach`; else, with none left, as near to where they are as there is
    /// room.
    pub(super) fn curb_place(&mut self, id: CitizenId, cr: u32, curb: Vec2, from: Vec2, kept: bool, reach: f32) -> Vec2 {
        let me = standing::who(id);
        let a = self.walk.crossings.get(cr as usize).and_then(|c| self.walk.nodes.get(c.a as usize)).map(|n| n.pos);
        let spot = Spot::Curb(cr, (a != Some(curb)) as u8);
        if kept && self.with_table(spot, |w, t| t.holds(w, from) && w.peds.room.nobody_stands(from, t.level, me)).unwrap_or(false) {
            let far = from.distance(curb);
            if far < CLOSE_UP_FROM || (self.clock.tick + me) % CLOSE_UP_TICKS != 0 {
                return from;
            }
            return self.free_place(spot, me, from, reach).filter(|p| p.distance(curb) + CLOSE_UP_BY < far).unwrap_or(from);
        }
        let level = self.walk.crossings.get(cr as usize).map_or(0.0, |c| self.street_level(c.segment, curb));
        let here = Spot::around(from, level);
        let stays = |w: &World, t: &mut Table| (t.holds(w, from) && w.peds.room.nobody_stands(from, level, me)).then_some(from);
        self.free_place(spot, me, from, reach).or_else(|| self.with_table(here, stays)?).or_else(|| self.free_place(here, me, from, reach)).unwrap_or(from)
    }

    /// What the leg `a` to `b` of a walk is like, kept: every walker of the
    /// day comes by. (But when it is their `own`, from where they stand.)
    pub(super) fn walk_leg(&mut self, a: Vec2, b: Vec2, own: bool) -> WalkLeg {
        let k = [a.x.to_bits(), a.y.to_bits(), b.x.to_bits(), b.y.to_bits()];
        let kept = &self.peds.places;
        if let Some((leg, _)) = kept.rooms.get(&k).filter(|x| !own && kept.key == self.places_key() && kept.holds(x.1, a, b, BESIDE_A_LEG)) {
            return *leg;
        }
        let mut places = self.take_places();
        let (lo, hi) = self.walk_room(a, b);
        let level = self.leg_is_plain(a, b, super::pedestrians::PLAIN_REACH) || self.leg_at_grade(TravelMode::Walk, a, b);
        let leg = (self.between_buildings(&places, a, b, lo, hi), level);
        if !own {
            places.rooms.insert(k, (leg, places.changes.len()));
        }
        self.peds.places = places;
        leg
    }

    /// The same of a ride.
    pub(super) fn ride_leg(&mut self, a: Vec2, b: Vec2, own: bool) -> RideLeg {
        let k = self.ride_key(a, b);
        if let Some(leg) = self.known_leg(k).filter(|_| !own) {
            return leg;
        }
        let leg = self.look_at_leg(a, b);
        if !own {
            let mut places = self.take_places();
            places.rides.insert(k, leg);
            self.peds.places = places;
        }
        leg
    }

    /// The same, for one look at it: not kept.
    pub(super) fn ride_leg_once(&self, a: Vec2, b: Vec2) -> RideLeg {
        self.known_leg(self.ride_key(a, b)).unwrap_or_else(|| self.look_at_leg(a, b))
    }

    fn ride_key(&self, a: Vec2, b: Vec2) -> u64 {
        [a.x, a.y, b.x, b.y].into_iter().fold(self.plan_version, |h, v| crate::hash::mix(h, v.to_bits() as u64))
    }

    fn known_leg(&self, k: u64) -> Option<RideLeg> {
        let kept = &self.peds.places;
        kept.rides.get(&k).filter(|_| kept.key == self.places_key()).copied()
    }

    fn look_at_leg(&self, a: Vec2, b: Vec2) -> RideLeg {
        let plain = self.leg_is_plain(a, b, super::pedestrians::PLAIN_REACH);
        RideLeg { plain, level: plain || self.leg_at_grade(TravelMode::Bike, a, b), walked: self.leg_on_walk_graph(a, b), parked: self.beside_parked_cars(a, b) }
    }

    /// `lo..hi` either side of the leg `a` to `b`, no further than the lots
    /// built on beside it (past their lines are their walls) and the lower
    /// steps of a footbridge's stairs.
    fn between_buildings(&self, places: &Places, a: Vec2, b: Vec2, mut lo: f32, mut hi: f32) -> (f32, f32) {
        let len = a.distance(b);
        if len < 0.5 {
            return (lo, hi);
        }
        let dir = (b - a) / len;
        let right = Vec2::new(-dir.y, dir.x);
        let m = Vec2::splat(hi.max(-lo));
        let built = self.lots_in(places, a.min(b) - m, a.max(b) + m).into_iter().filter(|lot| lot.building.is_some() && lot.park.is_none());
        let mut outlines: Vec<std::borrow::Cow<[Vec2]>> = built.map(|lot| lot.polygon.as_slice().into()).collect();
        if !self.leg_raised(a, b) {
            let near = |p: Vec2| crate::geom::project_on_segment(p, a, b).1.distance(p) < 8.0;
            let r = Vec2::splat(8.0);
            for (from, to, half) in places.step_grid.in_box(a.min(b) - r, a.max(b) + r).into_iter().map(|k| places.steps[k as usize]).filter(|s| near(s.1)) {
                let side = (to - from).normalize_or_zero().perp() * half;
                outlines.push(vec![from - side, to - side, to + side, from + side].into());
            }
        }
        for outline in &outlines {
            let at = |p: Vec2| ((p - a).dot(dir), (p - a).dot(right));
            let n = outline.len();
            let (mut left, mut to_right, mut through) = (f32::INFINITY, f32::INFINITY, false);
            for i in 0..n {
                let ((s0, x0), (s1, x1)) = (at(outline[i]), at(outline[(i + 1) % n]));
                // The part of this side beside the leg.
                let (t0, t1) = if (s1 - s0).abs() < 1e-4 {
                    if !(0.05..=len - 0.05).contains(&s0) {
                        continue;
                    }
                    (0.0, 1.0)
                } else {
                    let (u, v) = ((0.05 - s0) / (s1 - s0), (len - 0.05 - s0) / (s1 - s0));
                    (u.min(v).max(0.0), u.max(v).min(1.0))
                };
                if t0 >= t1 {
                    continue;
                }
                let (y0, y1) = (x0 + (x1 - x0) * t0, x0 + (x1 - x0) * t1);
                through |= y0 * y1 < 0.0;
                if y0 + y1 > 0.0 {
                    to_right = to_right.min(y0.min(y1));
                } else {
                    left = left.min(-y0.max(y1));
                }
            }
            // (A leg that leads into the lot is the way to its own door.)
            if !through {
                hi = hi.min((to_right - WALL_CLEAR).max(0.0));
                lo = lo.max(-(left - WALL_CLEAR).max(0.0));
            }
        }
        (lo, hi)
    }

    /// What citizen `id`, outdoors and not on the way, waits at. None:
    /// where they are is not this rule's to say (on a bench, down on a metro
    /// platform, up in a station's hall).
    fn waits_at(&self, id: CitizenId) -> Option<Spot> {
        let c = self.citizens.get(id)?;
        match c.activity {
            _ if c.inside.is_some() || !c.is_visible() => None,
            Activity::Waiting { at } => Some(match c.transit.as_ref().map(|t| t.leg) {
                Some(TransitLeg::Bus { route, board, .. }) => match self.transit.routes.get(route).and_then(|r| r.stops.get(board)).filter(|s| s.pos.distance(at) < 12.0) {
                    Some(s) => Spot::Stop(s.segment, bits(s.pos)),
                    None => Spot::around(at, c.up),
                },
                Some(TransitLeg::Ferry { board, .. }) if self.ports.port_of(board).is_some_and(|p| p.on_pier(at)) => Spot::Pier(board, self.weather.precip_intensity().is_some()),
                Some(TransitLeg::Rail { board, .. }) if self.buildings.get(board).is_some_and(|b| b.rail.as_ref().is_some_and(|l| l.kind.is_passenger())) => Spot::Platform(board),
                _ => Spot::around(at, c.up),
            }),
            Activity::Visiting(shop) => self.shop_door(shop).map(|door| Spot::around(door, c.up)),
            Activity::Idle => Some(Spot::around(c.pos, c.up)),
            // Just come out, or off a ride: off on the next tick.
            Activity::Traveling { .. } => Some(Spot::out(c.pos)),
            _ => None,
        }
    }

    /// Where the door of `shop` is, on the line of its lot: a shop let in a
    /// bigger building has its own along the front, under its sign.
    pub(crate) fn shop_door(&self, shop: BuildingId) -> Option<Vec2> {
        let host = self.host_of(shop);
        let lot = self.building_lot(host)?;
        let me = if host == shop { crate::buildings::Occupant::Main } else { crate::buildings::Occupant::Tenant(shop) };
        let units = &self.buildings.get(host)?.units;
        let n = units.iter().filter(|u| u.shopfront).count();
        let k = units.iter().filter(|u| u.shopfront).position(|u| u.occupant == me);
        Some(k.map_or_else(|| lot.entrance(), |k| lot.front_edge[0].lerp(lot.front_edge[1], (k as f32 + 0.5) / n as f32)))
    }

    /// Everybody of `ids` who stands outdoors now stands well: where they
    /// are when that is good ground and nobody else's, else on the first free
    /// place of what they wait at. After everyone has moved.
    pub(super) fn step_standing(&mut self, mut ids: Vec<CitizenId>) {
        crate::prof_scope!("step_standing");
        self.peds.places = self.take_places();
        ids.sort_unstable();
        ids.dedup();
        // Who is where they are for a reason of their own: hurt and lying in
        // the road, serving in a food truck at the curb, around the cars of a
        // street takeover.
        let down = self.down_on_street();
        let ring = self.driving.takeovers.active.as_ref().map(|t| t.crowd.clone()).unwrap_or_default();
        ids.retain(|id| !down.contains(id) && !ring.contains(id) && (self.food_trucks.trucks.is_empty() || self.food_trucks.crewed_by(*id).is_none()));
        for id in ids {
            let Some(spot) = self.waits_at(id) else { continue };
            let (pos, prev, setting_off) = {
                let c = &self.citizens[id];
                (c.pos, c.prev_pos, c.activity.is_traveling())
            };
            let me = standing::who(id);
            let level = match spot {
                Spot::Around(_, up) => up as f32 * 0.1,
                Spot::Stop(segment, p) => self.street_level(segment, point(p)),
                _ => 0.0,
            };
            let clear = self.peds.room.nobody_stands(pos, level, me);
            let found = self.peds.places.well.get(id).is_some_and(|w| w.0 == pos && self.peds.places.holds(w.1, pos, pos, ABOUT_A_SPOT));
            let well = clear && (found || setting_off || self.with_table(spot, |w, t| t.holds(w, pos)).unwrap_or(true));
            let seen = self.peds.places.changes.len();
            if well {
                if !setting_off && !found {
                    self.peds.places.well.insert(id, (pos, seen));
                }
                self.peds.room.stand(id, pos, level);
                continue;
            }
            // (A stop's sidewalk full: anywhere around it.)
            let around = if let Spot::Stop(_, p) = spot { Some(Spot::around(point(p), level)) } else { None };
            let at = self.free_place(spot, me, pos, f32::INFINITY).or_else(|| self.free_place(around?, me, pos, f32::INFINITY)).unwrap_or(pos);
            // Out on the platform through the station, not through its wall;
            // out of a door on the place they stand on.
            let far = at.distance(pos);
            let at_once = setting_off && (prev == pos || far > WALK_OVER) || far > WALK_OVER && matches!(spot, Spot::Platform(_) | Spot::Pier(..));
            // [r46-tables] Anybody else with no place nearer walks there, and looks
            // around again on the way.
            let walks = far > WALK_OVER && !at_once;
            let at = if walks { pos + (at - pos) * (self.config.walk_speed * super::pedestrians::STEP_TO_PLACE / far) } else { at };
            let faces = if walks { Some((at - pos).to_angle()) } else { self.faces(spot, at) };
            self.peds.room.stand(id, at, level);
            if !setting_off && !walks {
                self.peds.places.well.insert(id, (at, seen));
            }
            let c = &mut self.citizens[id];
            c.pos = at;
            if at_once {
                c.prev_pos = at;
            }
            if let Some(h) = faces {
                c.heading = h;
            }
        }
    }

    /// The way someone who waits at `spot` faces at place `p`, within a
    /// little: where what they wait for comes from.
    fn faces(&self, spot: Spot, p: Vec2) -> Option<f32> {
        let look = |d: Vec2, spread: f32| {
            let turn = (crate::hash::hash01(bits(p)[0] as u64, bits(p)[1] as u64, 0xFACE) - 0.5) * spread;
            Some(d.y.atan2(d.x) + turn)
        };
        match spot {
            Spot::Stop(segment, at) => {
                let (a, b) = self.roads.segment_points(segment);
                let away = (point(at) - project_on_segment(point(at), a, b).1).normalize_or_zero();
                look(Vec2::new(-away.y, away.x), 1.1)
            }
            Spot::Pier(b, _) => self.ports.port_of(b).and_then(|port| look(port.pier[1] - port.pier[0], 0.6)),
            Spot::Platform(b) => self.buildings.get(b)?.rail.as_ref().and_then(|l| look(-l.out(), 1.4)),
            Spot::Around(at, _) => look(point(at) - p, 0.8),
            Spot::Curb(..) | Spot::Out(_) | Spot::Beyond(..) => None,
        }
    }
}

/// Further than this to their place someone who comes through a station is not seen
/// on the way, and anybody else does not get there in one step.
const WALK_OVER: f32 = 12.0;

/// Standing this far from the crossing, a walker closes up every so often
/// when there is room this much nearer, meters and ticks.
const CLOSE_UP_FROM: f32 = 4.0;
const CLOSE_UP_BY: f32 = 1.5;
const CLOSE_UP_TICKS: u64 = 3;

/// [r25-viewdeck] (PT30-4, Harvey: "people waiting on the docks") The places
/// on a ferry pier: a queue for the gangway, two abreast along the boat's side
/// of the deck from the pier head back toward the land (a second double file
/// beside it when it reaches the root); in the rain first under the shelter
/// (`ports::FERRY_SHELTER`), and the queue starts behind it.
fn pier_places(root: Vec2, tip: Vec2, berth: Vec2, width: f32, rain: bool) -> Vec<Vec2> {
    let len = root.distance(tip);
    let along = (tip - root).normalize_or_zero();
    let across = Vec2::new(-along.y, along.x);
    let boat = if (berth - root).dot(across) >= 0.0 { 1.0 } else { -1.0 };
    let mut out = Vec::new();
    let [s0, s1] = crate::ports::FERRY_SHELTER;
    if rain {
        // Rows across its width.
        let (rows, cols) = (((len * (s1 - s0)) / standing::QUEUE_STEP) as usize, ((width - 1.6) / 0.6).max(1.0) as usize);
        for r in 0..rows {
            for col in 0..cols {
                out.push(root + along * (len * s1 - 0.4 - r as f32 * standing::QUEUE_STEP) + across * ((col as f32 + 0.5) / cols as f32 - 0.5) * (width - 1.6));
            }
        }
    }
    let head = len - 2.0 - if rain { len * (1.0 - s0) - 2.0 } else { 0.0 };
    let per_file = ((head - 1.0) / standing::QUEUE_STEP).max(4.0) as usize;
    out.extend((0..400).map(|i| {
        let (at, lane) = standing::queue_place(i, head, per_file, width);
        root + along * at + across * boat * lane
    }));
    out
}
