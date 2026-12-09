//! Carrying vehicles and player lane arrows across a lane-network rebuild.
//!
//! Lane ids are indices into a network rebuilt from scratch whenever a road
//! changes, so after a rebuild an old id names some other lane (or none).
//! Taking every vehicle off the road at each edit (what the rebuild used to
//! do) made a single new street empty the whole city of traffic. Instead
//! each vehicle is matched by geometry: a lane whose points did not change
//! is the same lane, and the vehicle keeps its place and route on it; a lane
//! that was reshaped (a new junction split it, a widened street moved it)
//! hands the vehicle to the new lane under it, which plans a fresh route to
//! the same destination. Only a vehicle with no lane left under it (its
//! street was removed) or no way on from there is given back to the world
//! (`World::rebuild_from_master` parks or strands it).
//!
//! Player lane arrows (`LaneUseRule`) are anchored the same way: by the
//! junction's position and the direction the street leaves it in, not by
//! the segment and node ids that a rebuild renumbers.

use super::*;

/// How far (m) a vehicle may stand from a reshaped lane and still be on
/// it: a street widened from one lane each way to two moves its lanes by
/// half a lane width, a car mid lane change sits between two.
const CARRY_REACH: f32 = LANE_WIDTH;
/// How far (m) from the old destination a new lane may end the route: the
/// stop or kerb it was driving to moved with a reshaped street.
const GOAL_REACH: f32 = 25.0;
/// The direction of a lane under a vehicle must agree with the vehicle's
/// own (cosine): never the oncoming lane of the same street.
const SAME_WAY: f32 = 0.7;

/// What became of the vehicles when the lanes were rebuilt.
#[derive(Debug, Default)]
pub struct CarryReport {
    /// On the very same lane geometry, at the same place, same route.
    pub kept: usize,
    /// On a reshaped lane under them, or with a route planned afresh.
    pub rerouted: usize,
    /// Taken off the road: no lane left under them, or no way on from
    /// there. Removed from `Traffic::cars`; the world parks or strands them.
    pub lost: Vec<(CarId, Car)>,
}

/// A lane's geometry to the centimetre: its ends and length. Unchanged
/// lanes are rebuilt bit for bit from unchanged roads, so this finds them
/// whatever their new id.
type LaneKey = (i32, i32, i32, i32, i32);

fn lane_key(l: &Lane) -> LaneKey {
    let q = |v: f32| (v * 100.0).round() as i32;
    let (a, b) = (l.points[0], *l.points.last().expect("points[0] is there"));
    (q(a.x), q(a.y), q(b.x), q(b.y), q(l.length))
}

/// [r32-edit] The lanes' bounding boxes and a grid over them, made once per
/// carry: finding the lanes near a car scanned every lane in the city for
/// each of the hundreds of cars an edit reroutes.
pub(super) struct LaneBoxes {
    boxes: Vec<(Vec2, Vec2)>,
    cells: HashMap<(i32, i32), Vec<u32>>,
}

const LANE_BOX_CELL: f32 = 32.0;

impl LaneBoxes {
    fn cell(p: Vec2) -> (i32, i32) {
        ((p.x / LANE_BOX_CELL).floor() as i32, (p.y / LANE_BOX_CELL).floor() as i32)
    }

    pub(super) fn new(lanes: &[Lane]) -> Self {
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        let boxes: Vec<(Vec2, Vec2)> = lanes.iter().map(|l| l.points.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(lo, hi), q| (lo.min(*q), hi.max(*q)))).collect();
        for (i, (l, &(lo, hi))) in lanes.iter().zip(&boxes).enumerate() {
            if l.points.len() < 2 {
                continue;
            }
            let (c0, c1) = (Self::cell(lo), Self::cell(hi));
            for x in c0.0..=c1.0 {
                for y in c0.1..=c1.1 {
                    cells.entry((x, y)).or_default().push(i as u32);
                }
            }
        }
        LaneBoxes { boxes, cells }
    }

    /// Lanes whose box may come within `reach` of `p`, ascending.
    fn near(&self, p: Vec2, reach: f32) -> Vec<u32> {
        let m = Vec2::splat(reach + 0.01);
        let (c0, c1) = (Self::cell(p - m), Self::cell(p + m));
        let mut out: Vec<u32> = Vec::new();
        for x in c0.0..=c1.0 {
            for y in c0.1..=c1.1 {
                if let Some(v) = self.cells.get(&(x, y)) {
                    out.extend_from_slice(v);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

impl LaneNetwork {
    /// Can a vehicle go straight from `a` to `b` on this network: through
    /// a connector or by changing into the lane beside it?
    fn steps_to(&self, a: LaneId, b: LaneId) -> bool {
        let l = &self.lanes[a as usize];
        l.next.contains(&b) || l.is_beside(b)
    }

    /// Lanes running the way of `dir` within `reach` of `p`, nearest first,
    /// as `(lane, distance along, distance from)`. [r32-edit] Only the lanes
    /// whose box is in reach (`LaneBoxes`), as a scan of every lane finds them.
    fn lanes_near(&self, boxes: &LaneBoxes, p: Vec2, dir: Vec2, reach: f32) -> Vec<(LaneId, f32, f32)> {
        crate::prof_scope!("tr.lanes_near");
        let mut out: Vec<(LaneId, f32, f32)> = Vec::new();
        for i in boxes.near(p, reach) {
            let l = &self.lanes[i as usize];
            if l.points.len() < 2 {
                continue;
            }
            // Cheap reject on the bounding box first.
            let (lo, hi) = boxes.boxes[i as usize];
            if p.x < lo.x - reach || p.y < lo.y - reach || p.x > hi.x + reach || p.y > hi.y + reach {
                continue;
            }
            let (s, d) = l.project(p);
            if d > reach || l.point_at(s).1.dot(dir) < SAME_WAY {
                continue;
            }
            out.push((i as LaneId, s, d));
        }
        // Nearest first, ties by id, so the choice depends on nothing but
        // the geometry.
        out.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
        out
    }
}

impl Traffic {
    /// Rebuild the lanes for a changed road network and carry every vehicle
    /// across (see the module notes). Cars keep their ids, so whoever holds
    /// one (a driver, a service unit, a taxi firm) still finds it.
    pub fn rebuild_carrying(&mut self, roads: &RoadNetwork) -> CarryReport {
        let old = std::mem::take(&mut self.net.lanes);
        crate::prof!("tr.rebuild", self.rebuild(roads));
        crate::prof!("tr.carry", self.carry_from(&old, false))
    }

    /// [r30-junctions] Carry every vehicle from the lanes `old` (on which
    /// its route was planned) onto the network as now built, as
    /// `rebuild_carrying` does across an edit: by geometry. With
    /// `renumber` (a load, `World::rebuild_derived`), a car keeps its route
    /// numbered anew, with only the lanes that changed spliced over by the
    /// new lanes between the ones kept (`splice`); a route is kept as saved
    /// even where it does not join up on the lanes a load builds (many
    /// saved routes do not, on main too). A car that cannot be spliced is
    /// carried as across an edit.
    pub fn carry_from(&mut self, old: &[Lane], renumber: bool) -> CarryReport {
        for lane in &mut self.net.lanes {
            lane.cars.clear();
        }
        let mut by_key: HashMap<LaneKey, LaneId> = HashMap::with_capacity(self.net.lanes.len());
        for (i, l) in self.net.lanes.iter().enumerate() {
            if l.points.len() >= 2 {
                by_key.entry(lane_key(l)).or_insert(i as LaneId);
            }
        }
        // [r32-edit] Each old lane's new id, once (it was worked out again
        // for every lane of every car's route).
        let same_of: Vec<Option<LaneId>> = old.iter().map(|l| if l.points.len() >= 2 { by_key.get(&lane_key(l)).copied() } else { None }).collect();
        let same = |lane: LaneId| same_of.get(lane as usize).copied().flatten();
        let boxes = LaneBoxes::new(&self.net.lanes);
        let mut report = CarryReport::default();
        let ids: Vec<CarId> = self.cars.keys().collect();
        // [r33-edit] Each car's way on is worked out on its own (it reads
        // only its own state and the new lanes, whose queues are empty until
        // every car is placed below), so the cars are shared out over a few
        // threads and the answers taken in car order: the same cars on the
        // same routes as one after another.
        let carried = self.carry_all(old, &boxes, &ids, &same, renumber);
        for (id, way) in ids.into_iter().zip(carried) {
            match way {
                Some((route, s, s_end, rerouted)) => {
                    let car = &mut self.cars[id];
                    let lane = route[0];
                    car.route = route;
                    car.idx = 0;
                    car.s = s;
                    car.s_end = s_end;
                    car.blocked_by = None;
                    car.drive.running = None;
                    // [r23-roads] Lane ids are renumbered: a stop line
                    // stood at is forgotten with them.
                    car.drive.stopped_at = None;
                    car.drive.lane = Some(lane);
                    // The ways it gave up on, on the lanes as built now (a
                    // lane that changed is a new way, tried afresh).
                    car.avoided.retain_mut(|(l, _)| same(*l).map(|n| *l = n).is_some());
                    if rerouted {
                        car.age = 0.0;
                        report.rerouted += 1;
                    } else {
                        report.kept += 1;
                    }
                }
                None => {
                    if let Some(car) = self.cars.remove(id) {
                        report.lost.push((id, car));
                    }
                }
            }
        }
        // Into the new lanes' lists, as after a load: not a car waiting at
        // the kerb, nor one in a stunt off the lanes.
        let ids: Vec<CarId> = self.cars.keys().filter(|&id| !self.cars[id].entering && !self.cars[id].in_stunt()).collect();
        for id in ids {
            let lane = self.cars[id].route[0];
            self.insert_sorted(lane, id);
        }
        report
    }

    /// [r33-edit] `carry` for every car of `ids`, in that order, on up to
    /// four threads (one for a few hundred cars or fewer).
    #[allow(clippy::type_complexity)]
    fn carry_all(&self, old: &[Lane], boxes: &LaneBoxes, ids: &[CarId], same: &(impl Fn(LaneId) -> Option<LaneId> + Sync), renumber: bool) -> Vec<Option<(Vec<LaneId>, f32, f32, bool)>> {
        let threads = std::thread::available_parallelism().map_or(1, |x| x.get()).clamp(1, 4).min(ids.len() / 256 + 1);
        if threads <= 1 {
            return ids.iter().map(|&id| self.carry(old, boxes, id, same, renumber)).collect();
        }
        let chunk = ids.len().div_ceil(threads);
        let parts: Vec<Option<Vec<_>>> = std::thread::scope(|s| {
            let jobs: Vec<_> = ids
                .chunks(chunk)
                .map(|part| std::thread::Builder::new().name("nd-carry".into()).stack_size(16 << 20).spawn_scoped(s, move || part.iter().map(|&id| self.carry(old, boxes, id, same, renumber)).collect::<Vec<_>>()))
                .collect();
            jobs.into_iter().map(|j| j.ok().and_then(|h| h.join().ok())).collect()
        });
        if parts.iter().any(Option::is_none) {
            // A thread could not start: one after another, as before.
            return ids.iter().map(|&id| self.carry(old, boxes, id, same, renumber)).collect();
        }
        parts.into_iter().flatten().flatten().collect()
    }

    /// Where car `id` goes on the new lanes: `(route, s, s_end, rerouted)`,
    /// or None when there is no lane left under it or no way on.
    fn carry(&self, old: &[Lane], boxes: &LaneBoxes, id: CarId, same: &impl Fn(LaneId) -> Option<LaneId>, renumber: bool) -> Option<(Vec<LaneId>, f32, f32, bool)> {
        let car = &self.cars[id];
        let &here = car.route.get(car.idx)?;
        // The lane under it: the same one, or the lanes running its way
        // under it, nearest first ([r30-junctions] a car inside a junction
        // stands over every turn's connector: the first of them that keeps
        // its route; else a new route from the nearest, as before, trying
        // the others only when there is no way on from it).
        let under: Vec<(LaneId, f32, bool)> = match same(here) {
            Some(l) => vec![(l, car.s.min(self.net.lanes[l as usize].length), false)],
            None => {
                let heading = Vec2::new(car.heading.cos(), car.heading.sin());
                self.net.lanes_near(boxes, car.pos, heading, CARRY_REACH).into_iter().take(4).map(|(l, s, _)| (l, s, true)).collect()
            }
        };
        if renumber {
            if let Some(carried) = self.splice(car, &under, same) {
                return Some(carried);
            }
        }
        // The rest of the route, if every lane of it is still there and
        // still joined up; otherwise a new route to where it was going.
        // (A car on its last lane that was reshaped measures its end anew.)
        let rest: Option<Vec<LaneId>> = car.route[car.idx + 1..].iter().map(|&l| same(l)).collect();
        for &(lane, s, moved) in &under {
            let joined = rest.as_ref().filter(|r| (!moved || !r.is_empty()) && std::iter::once(lane).chain(r.iter().copied()).zip(r.iter().copied()).all(|(a, b)| self.net.steps_to(a, b)));
            if let Some(r) = joined {
                let mut route = Vec::with_capacity(r.len() + 1);
                route.push(lane);
                route.extend(r.iter().copied());
                return Some((route, s, car.s_end, moved));
            }
        }
        // A new route to where it was going: from the nearest lane as
        // before r30, and only if there is none from there, from the next.
        under.iter().find_map(|&(lane, s, _)| self.route_to_old_goal(old, boxes, car, lane, s, same).map(|(route, s_end)| (route, s, s_end, true)))
    }

    /// [r30-junctions] The car's route ahead on the new lanes, numbered
    /// anew: each lane still there (same geometry) kept, and each run of
    /// lanes that changed (at a junction now built over short pieces)
    /// replaced by the shortest way on the new lanes from the lane before
    /// it to the lane after it. A run at the car itself starts from the
    /// lane under it (`under`). None when a run is at the route's end or
    /// has no way through: the car is carried as across an edit.
    fn splice(&self, car: &Car, under: &[(LaneId, f32, bool)], same: &impl Fn(LaneId) -> Option<LaneId>) -> Option<(Vec<LaneId>, f32, f32, bool)> {
        let ahead: Vec<Option<LaneId>> = car.route[car.idx..].iter().map(|&l| same(l)).collect();
        if ahead.last()?.is_none() {
            return None;
        }
        let changed = ahead.iter().any(|l| l.is_none());
        let mut route: Vec<LaneId> = Vec::with_capacity(ahead.len() + 4);
        let mut k;
        let s = match ahead[0] {
            Some(l) => {
                route.push(l);
                k = 1;
                car.s.min(self.net.lanes[l as usize].length)
            }
            None => {
                // From the lane under the car to the next lane kept.
                let next = ahead.iter().position(|l| l.is_some())?;
                let goal = ahead[next]?;
                let (path, s) = under.iter().find_map(|&(l, s, _)| self.net.route_lanes(l, s, goal, 0.0).map(|(r, _, _)| (r, s)))?;
                route.extend(path);
                k = next + 1;
                s
            }
        };
        while k < ahead.len() {
            match ahead[k] {
                Some(l) => {
                    route.push(l);
                    k += 1;
                }
                None => {
                    let next = k + ahead[k..].iter().position(|l| l.is_some())?;
                    let from = *route.last()?;
                    let to = ahead[next]?;
                    let (path, _, _) = self.net.route_lanes(from, self.net.lanes[from as usize].length, to, 0.0)?;
                    if path.first() != Some(&from) || path.last() != Some(&to) {
                        return None;
                    }
                    route.extend_from_slice(&path[1..]);
                    k = next + 1;
                }
            }
        }
        Some((route, s, car.s_end, changed))
    }

    /// A route from `lane` at `s` to where the car's old route ended: the
    /// same last lane if it survived, else the nearest lanes running the
    /// same way near the old end point.
    fn route_to_old_goal(&self, old: &[Lane], boxes: &LaneBoxes, car: &Car, lane: LaneId, s: f32, same: &impl Fn(LaneId) -> Option<LaneId>) -> Option<(Vec<LaneId>, f32)> {
        crate::prof_scope!("tr.old_goal");
        let last = *car.route.last()?;
        let old_last = old.get(last as usize)?;
        let (goal_pt, goal_dir) = old_last.point_at(car.s_end);
        let mut goals: Vec<(LaneId, f32)> = Vec::new();
        if let Some(g) = same(last) {
            goals.push((g, car.s_end));
        }
        for (g, gs, _) in self.net.lanes_near(boxes, goal_pt, goal_dir, GOAL_REACH).into_iter().take(6) {
            if !goals.iter().any(|&(x, _)| x == g) {
                goals.push((g, gs));
            }
        }
        goals.into_iter().find_map(|(g, gs)| self.net.route_lanes(lane, s, g, gs).map(|(r, _, s1)| (r, s1)))
    }

    /// Before the roads are replaced: note where each player arrow rule
    /// stands (its junction's position and the way its street leaves it),
    /// so `rebuild` can find it again on the renumbered network.
    pub fn anchor_lane_use(&mut self, roads: &RoadNetwork) {
        for r in &mut self.lane_use {
            if let Some((at, away)) = approach_geometry(roads, self.net.arm_at(roads, r.segment, r.node), r.node) {
                r.at = Some(at);
                r.away = Some(away);
            }
        }
    }

    /// Put the player's arrow rules on the approaches they belong to after
    /// a rebuild: found by geometry when anchored (by id for a rule from a
    /// save that predates anchoring, which loads onto the same network it
    /// was made on). A rule is kept only while it still fits: the same
    /// number of lanes, every lane with a movement the junction offers,
    /// every exit reachable (the checks `set_lane_use` makes). A rule that
    /// fits nowhere is dropped and the approach goes back to defaults.
    pub(super) fn resolve_lane_use(&mut self, roads: &RoadNetwork) {
        let rules = std::mem::take(&mut self.lane_use);
        for mut r in rules {
            let found = match (r.at, r.away) {
                (Some(at), Some(away)) => self.net.approaches.iter().position(|a| {
                    approach_geometry(roads, self.net.arm_at(roads, a.segment, a.node), a.node).is_some_and(|(p, d)| p.distance(at) < 1.0 && d.dot(away) > 0.98)
                }),
                _ => self.net.approaches.iter().position(|a| a.segment == r.segment && a.node == r.node),
            };
            let Some(ai) = found else { continue };
            // [r26-lanepaths] A rule by paths: its paths, where they still fit.
            if let Some(dirs) = r.paths.clone() {
                let ap = &self.net.approaches[ai];
                if self.lane_use.iter().any(|o| o.segment == ap.segment && o.node == ap.node) {
                    continue;
                }
                // (Review of r26) Paths that no longer fit go, and the
                // player is told: a new street is never banned unasked.
                if let Err(why) = self.resolve_paths(roads, ai, &dirs, r.exits.as_deref()) {
                    let ap = &self.net.approaches[ai];
                    self.dropped_lane_paths.push((roads.node(ap.node).pos, ap.segment, why));
                    continue;
                }
                let ap = &self.net.approaches[ai];
                r.segment = ap.segment;
                r.node = ap.node;
                r.arrows = ap.arrows.clone();
                if let Some((at, away)) = approach_geometry(roads, self.net.arm_at(roads, ap.segment, ap.node), ap.node) {
                    r.at = Some(at);
                    r.away = Some(away);
                }
                self.lane_use.push(r);
                continue;
            }
            let ap = &self.net.approaches[ai];
            let fits = ap.lanes.len() == r.arrows.len() && r.arrows.iter().all(|&x| x & ap.exits != 0) && r.arrows.iter().fold(0, |acc, &x| acc | x) & ap.exits == ap.exits;
            if !fits || self.lane_use.iter().any(|o| o.segment == ap.segment && o.node == ap.node) {
                continue;
            }
            r.segment = ap.segment;
            r.node = ap.node;
            if let Some((at, away)) = approach_geometry(roads, self.net.arm_at(roads, ap.segment, ap.node), ap.node) {
                r.at = Some(at);
                r.away = Some(away);
            }
            self.net.approaches[ai].fixed = true;
            // [tools] A banned left takes the movement off the arrows too
            // (the rule keeps it, should the ban be lifted).
            let exits = self.net.approaches[ai].exits;
            self.net.set_arrows(ai, r.arrows.iter().map(|&x| x & exits).collect());
            self.lane_use.push(r);
        }
    }
}

/// Where an approach is: its junction's position, and the unit direction
/// its street leaves the junction in.
fn approach_geometry(roads: &RoadNetwork, segment: SegmentId, node: NodeId) -> Option<(Vec2, Vec2)> {
    let seg = roads.segments.get(segment.0 as usize).filter(|s| s.alive)?;
    let at = roads.nodes.get(node.0 as usize)?.pos;
    let far = if seg.a == node {
        seg.b
    } else if seg.b == node {
        seg.a
    } else {
        return None;
    };
    let away = (roads.nodes.get(far.0 as usize)?.pos - at).normalize_or_zero();
    (away != Vec2::ZERO).then_some((at, away))
}
