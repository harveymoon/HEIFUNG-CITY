//! [r45-crowd] Riders and the cars on the road with them. A rider passes cars
//! that stand in line only where there is a meter of room beside them; else
//! they wait their turn behind the last one, as another car would
//! (`CarBodies::line_ahead`). And nobody ends a tick with the handlebars in a
//! car (`CarBodies::touches`).

use super::*;
use crate::traffic::{hazard_width, LaneKind};

/// Side of the cells the cars are found by, and how far apart the points of a
/// car are that put it in one, meters.
const CELL: f32 = 8.0;
const POINT_STEP: f32 = 4.0;
/// A car slower than this (m/s) stands in line or crawls up it.
const CRAWL: f32 = 1.5;
/// One that has stood this long stands in a jam, not at a light: riders walk
/// their bikes past it, seconds.
const JAM_S: f32 = 60.0;
/// Half the room a rider wants to pass standing cars in, meters.
const PASS_HALF: f32 = 0.5;
/// How far behind a car's bumper a rider in line stops, saddle to bumper.
const BEHIND: f32 = crate::standing::BIKE_REACH + 0.6;
/// Half as wide as a rider's handlebars, with a hand's width of air.
const BARS_HALF: f32 = 0.38;
/// Cars and riders further apart in height than this do not meet.
const LEVELS_APART: f32 = 2.0;

/// A vehicle on the road as those on bikes meet it.
#[derive(Clone, Copy, Debug)]
struct CarBody {
    id: crate::traffic::CarId,
    /// The middle of its front, the way it faces, its length and half its
    /// width.
    front: Vec2,
    fwd: Vec2,
    len: f32,
    half: f32,
}

/// Things by the cells they are in: the first of each cell's list and, with
/// each, the next.
#[derive(Clone, Debug)]
struct Lists<T> {
    first: Vec<u32>,
    all: Vec<(T, u32)>,
}

impl<T> Default for Lists<T> {
    fn default() -> Self {
        Lists { first: vec![u32::MAX; LISTS], all: Vec::new() }
    }
}

impl<T> Lists<T> {
    fn put(&mut self, at: (i32, i32), it: T) {
        let next = std::mem::replace(&mut self.first[crate::standing::list_of(at.0, at.1, LISTS)], self.all.len() as u32);
        self.all.push((it, next));
    }

    /// Those in the cells of the box about `a` and `b`, 2 m wider (and some
    /// others).
    fn in_box(&self, a: Vec2, b: Vec2) -> impl Iterator<Item = &T> {
        let ((x0, y0), (x1, y1)) = (cell(a.min(b) - Vec2::splat(2.0)), cell(a.max(b) + Vec2::splat(2.0)));
        let it = |k: u32| self.all.get(k as usize);
        let lists = (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| crate::standing::list_of(x, y, LISTS)));
        lists.filter_map(move |l| it(self.first[l])).flat_map(move |c| std::iter::successors(Some(c), move |c| it(c.1))).map(|c| &c.0)
    }
}

/// Every vehicle on the road at the end of its tick, in each cell it reaches
/// into; and those that stand in line with the traffic (a red light, a queue:
/// not at the curb with a job there, not wrecked, not in a jam) by their rear.
#[derive(Clone, Debug, Default)]
pub(super) struct CarBodies {
    cars: Lists<CarBody>,
    in_line: Lists<CarBody>,
}

const LISTS: usize = 1 << 12;

fn cell(p: Vec2) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32)
}

impl CarBodies {
    pub(super) fn of(t: &crate::traffic::Traffic) -> Self {
        let mut b = CarBodies::default();
        b.cars.all.reserve(2 * t.cars.len());
        for (id, c) in t.cars.iter().filter(|(_, c)| !c.entering && !c.bay) {
            let fwd = Vec2::from_angle(c.heading);
            let in_line = c.v < CRAWL && c.hold <= 0.0 && !c.stranded && !c.crashed() && !c.in_stunt() && c.stalled < JAM_S;
            let car = CarBody { id, front: c.pos, fwd, len: c.length(), half: hazard_width(c) * 0.5 };
            if in_line {
                b.in_line.put(cell(car.front - fwd * car.len), car);
            }
            let mut last = None;
            let n = (car.len / POINT_STEP).ceil().max(1.0);
            for k in 0..=n as i32 {
                let at = cell(car.front - fwd * (car.len * k as f32 / n));
                if last != Some(at) {
                    b.cars.put(at, car);
                    last = Some(at);
                }
            }
        }
        b
    }

    /// How far a rider at `from` may go along `dir` (within `reach`) before
    /// they stop in line behind a car that leaves them no room to pass, and
    /// which car it is. `level`: that car is at the rider's level.
    pub(super) fn line_ahead(&self, from: Vec2, dir: Vec2, reach: f32, level: impl Fn(crate::traffic::CarId) -> bool) -> Option<(f32, crate::traffic::CarId)> {
        let mut best: Option<(f32, crate::traffic::CarId)> = None;
        for c in self.in_line.in_box(from, from + dir * (reach + BEHIND)) {
            if c.fwd.dot(dir) < 0.8 {
                continue;
            }
            let rel = c.front - c.fwd * c.len - from;
            let along = rel.dot(dir);
            // (Beside it already: on past it.)
            if along < 0.2 || along > reach + BEHIND || rel.perp_dot(dir).abs() > c.half + PASS_HALF || best.is_some_and(|b| b.0 <= along - BEHIND) || !level(c.id) {
                continue;
            }
            best = Some(((along - BEHIND).max(0.0), c.id));
        }
        best
    }

    /// [emergency] Someone on foot on a crossing at `p`: stepped around any
    /// car standing (or crawling) there, out past its nearer end, rather than
    /// through it. [r45-crowd] Whichever lane its front is in: a car that
    /// waits in the junction with its back over the crosswalk too.
    pub(super) fn step_around(&self, mut p: Vec2, level: impl Fn(crate::traffic::CarId) -> bool) -> Vec2 {
        for c in self.cars.in_box(p, p) {
            let half = c.len * 0.5;
            let rel = p - (c.front - c.fwd * half);
            let along = rel.dot(c.fwd);
            if along.abs() < half + 0.45 && rel.perp_dot(c.fwd).abs() < c.half + 0.45 && level(c.id) {
                p += c.fwd * if along >= 0.0 { half + 0.5 - along } else { -(half + 0.5 + along) };
            }
        }
        p
    }

    /// Would a bike at `at` pointing `fwd` stand with its handlebars or a
    /// wheel in a car?
    pub(super) fn touches(&self, at: Vec2, fwd: Vec2, level: impl Fn(crate::traffic::CarId) -> bool) -> bool {
        let r = crate::standing::BIKE_REACH;
        self.cars.in_box(at - fwd * r, at + fwd * r).any(|c| {
            let side = c.fwd.perp();
            let near = [0.0, r, -r].into_iter().any(|k| {
                let rel = at + fwd * k - c.front;
                (-c.len - BARS_HALF..BARS_HALF).contains(&rel.dot(c.fwd)) && rel.dot(side).abs() < c.half + BARS_HALF
            });
            near && level(c.id)
        })
    }
}

impl World {
    /// The street whose parked cars a rider on the leg `a`..`b` goes beside
    /// (`route_path`'s line there), if any.
    pub(super) fn beside_parked_cars(&self, a: Vec2, b: Vec2) -> Option<SegmentId> {
        let (mid, dir) = ((a + b) * 0.5, (b - a).normalize_or_zero());
        self.roads.segments_near(mid, 10.0).into_iter().find(|&sid| {
            let s = self.roads.segment(sid);
            if !s.is_street() {
                return false;
            }
            let (p, q) = self.roads.segment_points(sid);
            let off = crate::geom::project_on_segment(mid, p, q).1.distance(mid);
            (off - (s.half_width() - super::trips::travel::BESIDE_PARKED)).abs() < 0.2 && (q - p).normalize_or_zero().dot(dir).abs() > 0.95
        })
    }

    /// The riders beside parked cars, for the drivers in the same lane
    /// (`Traffic::bikes`).
    pub(super) fn riders_in_lanes(&mut self) {
        let mut bikes = std::mem::take(&mut self.traffic.bikes);
        bikes.clear();
        let s = self.config.traffic_seconds_per_tick.max(0.1);
        for (id, r) in &self.peds.riders {
            let Some(seg) = r.leg.parked else { continue };
            let Some(c) = self.citizens.get(*id).filter(|c| c.mode == TravelMode::Bike && c.activity.is_traveling()) else { continue };
            if let Some((lane, at, _)) = self.traffic.net.nearest_lane_on(seg, c.pos) {
                bikes.entry(lane).or_default().push((at, c.pos.distance(c.prev_pos) / s));
            }
        }
        self.traffic.bikes = bikes;
    }

    /// Is car `id` at the height of someone `over` meters over the ground?
    pub(super) fn car_at_level(&self, id: crate::traffic::CarId, over: f32) -> bool {
        let Some(c) = self.traffic.cars.get(id) else { return false };
        let Some(lane) = c.route.get(c.idx).and_then(|l| self.traffic.net.lanes.get(*l as usize)) else { return over.abs() < LEVELS_APART };
        let z = match lane.kind {
            LaneKind::Road { segment, forward, .. } => {
                let t = (c.s / lane.length.max(0.1)).clamp(0.0, 1.0);
                self.roads.try_segment(segment).map_or(0.0, |_| self.roads.segment_level(segment, if forward { t } else { 1.0 - t }))
            }
            LaneKind::Connector { node, .. } => self.roads.nodes.get(node.0 as usize).map_or(0.0, |n| n.level),
        };
        (z - over).abs() < LEVELS_APART
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A car in line at a red: a rider in its lane stops behind it, one on
    /// the shoulder with a meter of room goes by; nobody stands in it.
    #[test]
    fn a_rider_waits_behind_a_car_with_no_room_beside_it() {
        let mut w = crate::world::test_util::TestCity::flat().quiet().build();
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.tick(&mut crate::mind::IdleMind);
        let (seg, _, pt) = w.roads.nearest_street(Vec2::new(0.0, 6.0)).unwrap();
        let (lane, s, _) = w.traffic.net.nearest_lane_on(seg, pt).unwrap();
        let id = w.traffic.spawn_car(CitizenId::default(), None, vec![lane], s, s + 1.0, 0);
        w.traffic.cars[id].entering = false;
        let (front, dir) = w.traffic.net.lanes[lane as usize].point_at(s);
        (w.traffic.cars[id].pos, w.traffic.cars[id].heading, w.traffic.cars[id].s) = (front, dir.y.atan2(dir.x), s);
        let cars = CarBodies::of(&w.traffic);
        let len = w.traffic.cars[id].length();
        let from = front - dir * (len + 10.0);
        let level = |c| w.car_at_level(c, 0.0);
        let (stop, who) = cars.line_ahead(from + dir.perp() * 0.7, dir, 18.0, level).expect("no room beside it");
        assert!(who == id && (stop - (10.0 - BEHIND)).abs() < 0.05, "{stop}");
        assert!(cars.line_ahead(from + dir.perp() * 2.1, dir, 18.0, level).is_none(), "a meter of room at the curb");
        assert!(cars.line_ahead(from, -dir, 18.0, level).is_none() && cars.line_ahead(from, dir, 5.0, level).is_none());
        assert!(!cars.touches(from + dir * stop, dir, level) && cars.touches(front - dir * 2.0, dir, level) && !cars.touches(front - dir * 2.0 + dir.perp() * 2.1, dir, level));
        assert!(!cars.touches(front - dir * 2.0, dir, |c| w.car_at_level(c, 6.0)), "on a deck over it");
    }
}
