//! Vehicle routes: driving off from a spot, out of town or in from the map
//! edge, and retiring a vehicle (shared by every system with vehicles).

use super::*;

impl World {
    /// Where a parked car joins the road: its street and the point beside it.
    pub(in crate::world) fn spot_exit(&self, spot: &ParkSpot) -> Option<(SegmentId, Vec2)> {
        if spot.kind.on_street() {
            if let Some(s) = spot.segment.filter(|s| self.kerb_allowed(*s)) {
                return Some((s, spot.pos));
            }
        } else if let Some(stop) = spot.building.and_then(|b| self.truck_stop(b)) {
            return Some(stop);
        }
        self.roads.nearest_street(spot.pos).map(|(s, _, q)| (s, q))
    }

    /// Drive a parked car to `to` on `to_seg`: it pulls out of its space
    /// into the first lane. `None` (the car stays put) without a route.
    pub(in crate::world) fn drive_from_spot(&mut self, vid: VehicleId, to_seg: SegmentId, to_pt: Vec2, driver: CitizenId, errand: Errand) -> Option<CarId> {
        self.drive_from_spot_with(vid, to_seg, to_pt, driver, errand, false)
    }

    /// `drive_from_spot`; with `either`, the shorter way off either side of
    /// a two-way street, to either side at the far end (`route_either_side_from`).
    pub(in crate::world) fn drive_from_spot_with(&mut self, vid: VehicleId, to_seg: SegmentId, to_pt: Vec2, driver: CitizenId, errand: Errand, either: bool) -> Option<CarId> {
        let spot = *self.vehicles.cars.get(vid)?.spot()?;
        let (fseg, fpt) = self.spot_exit(&spot)?;
        // [r33-traffic] (Step 8.3) The route its driver's ETA timed
        // (`plan_route`); [r22-traffic] not off a ferry's deck or lanes to
        // the far side (they have their own way out).
        let body = self.vehicles.cars.get(vid).map_or(crate::vehicle::BodyType::Sedan, |c| c.model.body);
        let profile = VehicleProfile::of(crate::vehicle::VehicleRole::Private, body, Some(spot.kind), either);
        let (route, s0, s1) = self.plan_route(RouteRequest { from: (fseg, fpt), to: (to_seg, to_pt), profile })?;
        let across = self.traffic.net.nearest_lane_on(fseg, fpt).is_some_and(|(l, _, _)| l != route[0]);
        let car = self.launch(vid, spot, route, s0, s1, driver, errand)?;
        // Pulling out across the street: drawn coming from the kerb on the
        // car's left (the near lane has it on the right).
        if across {
            if let Some(c) = self.traffic.cars.get_mut(car) {
                c.comes_from(-c.lateral.abs());
            }
        }
        Some(car)
    }

    /// [r22-traffic] (CL15) A private car's route that may pull out into
    /// the far side of a two-way street (up to two lanes each way, not a
    /// highway: a turn across from a driveway or a kerb) and stop on either
    /// side of the street it is going to, whichever is the shortest drive.
    /// The plain route always set off the near way and stopped on the
    /// destination's side: on Harvey's day-82 city a drive under 500 m
    /// crow went 3.9 times that far, round the block at both ends.
    /// `None` when the streets offer no choice (the caller routes as before).
    /// [r32-ids] With the near-lane route already searched (`near`: what
    /// `LaneNetwork::find_route` gave for the same two points, the first
    /// pair tried) not searched again. Planned through `plan_route`.
    pub(in crate::world) fn route_either_side_from(&self, fseg: SegmentId, fpt: Vec2, to_seg: SegmentId, to_pt: Vec2, near: Option<&Option<(Vec<LaneId>, f32, f32)>>) -> Option<(Vec<LaneId>, f32, f32)> {
        let net = &self.traffic.net;
        let sides = |seg: SegmentId, p: Vec2| -> Vec<(LaneId, f32, f32)> {
            let near = net.nearest_lane_on(seg, p);
            let two_way = self.roads.try_segment(seg).is_some_and(|s| s.is_street() && !s.is_highway() && !s.ring && (1..=2).contains(&s.lanes_fwd) && (1..=2).contains(&s.lanes_bwd));
            let mut out: Vec<(LaneId, f32, f32)> = near.into_iter().map(|(l, s, _)| (l, s, 0.0)).collect();
            if let (true, Some(n), Some(lanes)) = (two_way, near, net.lanes_on(&seg)) {
                // The near lane's own direction (it and the lanes beside it)...
                let mut same = vec![n.0];
                for step in [true, false] {
                    let mut cur = n.0;
                    while let Some(x) = if step { net.lanes[cur as usize].left } else { net.lanes[cur as usize].right } {
                        if same.contains(&x) {
                            break;
                        }
                        same.push(x);
                        cur = x;
                    }
                }
                // ...and the nearest lane the other way, across the street.
                let far = lanes.iter().filter(|l| !same.contains(l) && net.lanes[**l as usize].permitted).map(|&l| (l, net.lanes[l as usize].project(p))).min_by(|a, b| a.1 .1.total_cmp(&b.1 .1));
                if let Some((l, (s, _))) = far {
                    out.push((l, s, CROSS_STREET_COST * same.len() as f32));
                }
            }
            out
        };
        let starts = sides(fseg, fpt);
        let goals = sides(to_seg, to_pt);
        if starts.len() < 2 && goals.len() < 2 {
            return None;
        }
        let mut best: Option<(f32, (Vec<LaneId>, f32, f32))> = None;
        for (i, &(start, s0, c0)) in starts.iter().enumerate() {
            for (j, &(goal, s1, c1)) in goals.iter().enumerate() {
                // The near lanes come first on both sides: that pair is
                // `find_route`'s own search.
                let found = match near {
                    Some(r) if i == 0 && j == 0 => r.clone(),
                    _ => net.route_lanes(start, s0, goal, s1),
                };
                let Some(r) = found else { continue };
                let metres = net.route_metres(&r.0, s0, s1, crate::traffic::LANE_CHANGE_COST) + c0 + c1;
                if best.as_ref().is_none_or(|(m, _)| metres < *m) {
                    best = Some((metres, r));
                }
            }
        }
        best.map(|(_, r)| r)
    }

    /// [parking] A route once the near lane found none (`plan_route`): from
    /// any lane of the street (pulling out the other way: the goal may lie
    /// behind on the near lane with no turning place); `offroad`: the
    /// vehicle may drive the tracks (`VehicleProfile::offroad`).
    pub(in crate::world) fn route_off_any_lane(&self, fseg: SegmentId, fpt: Vec2, to_seg: SegmentId, to_pt: Vec2, offroad: bool) -> Option<(Vec<LaneId>, f32, f32)> {
        let (goal, s_end, _) = self.traffic.net.nearest_lane_on(to_seg, to_pt)?;
        let lanes = self.traffic.net.lanes_on(&fseg)?.clone();
        lanes.into_iter().find_map(|l| {
            let (s, _) = self.traffic.net.lanes[l as usize].project(fpt);
            self.traffic.net.route_lanes_for(l, s, goal, s_end, offroad)
        })
    }

    /// Drive a parked car off the map (sold out of town, emigrating).
    pub(in crate::world) fn drive_out_of_town(&mut self, vid: VehicleId, errand: Errand) -> Option<CarId> {
        self.keep_edge_ends();
        let spot = *self.vehicles.cars.get(vid)?.spot()?;
        let from = self.spot_exit(&spot)?;
        let (route, s0, s1) = self.route_out(from, spot.pos, false)?;
        self.launch(vid, spot, route, s0, s1, CitizenId::default(), errand)
    }

    pub(in crate::world) fn launch(&mut self, vid: VehicleId, spot: ParkSpot, route: Vec<LaneId>, s0: f32, s1: f32, driver: CitizenId, errand: Errand) -> Option<CarId> {
        // [boot] Clamped: it stays where it is until the tow truck comes.
        if spot.booted {
            return None;
        }
        self.unpark(vid);
        // [r45-apart] (Its front is where it stood, not half a length back.)
        let s0 = if spot.kind.on_street() {
            let most = if route.len() == 1 { s1.max(s0) } else { self.traffic.net.lanes[route[0] as usize].length };
            (s0 + crate::traffic::CAR_LENGTH * 0.5).min(most)
        } else {
            s0
        };
        let (model, color) = {
            let c = &self.vehicles.cars[vid];
            (c.model, c.color)
        };
        let car = self.traffic.spawn_car(driver, None, route, s0, s1, color);
        let free = self.traffic.curb_is_free(car);
        let c = &mut self.traffic.cars[car];
        c.model = model;
        c.owned = Some(vid);
        c.errand = errand;
        // Drawn pulling out from the kerb or the driveway, not appearing in
        // the lane. ([r45-crew] From a space on the street it is seen all the
        // time; in a garage or on a lot it waits there until it can come out, and
        // past one standing before the driveway it comes straight into the lane.)
        let kerb_lane = self.traffic.net.lanes.get(c.route[0] as usize).is_some_and(|l| l.right.is_none());
        c.inside &= !spot.kind.on_street();
        let beside = (spot.pos - c.pos).perp_dot(Vec2::from_angle(c.heading)).abs().min(2.6);
        c.comes_from(if spot.kind.on_street() { beside } else if kerb_lane && free && !c.inside { 2.0 } else { 0.0 });
        self.vehicles.cars[vid].place = CarPlace::Driving(car);
        // (Nobody else takes the space before it has pulled out.)
        if let Some(seg) = spot.segment.filter(|_| spot.kind.on_street()) {
            let zone = self.traffic.cars[car].zone();
            self.traffic.at_curbs.entry(seg).or_default().push(crate::traffic::SceneZone { pos: spot.pos, ..zone });
        }
        Some(car)
    }

    /// [r37-traffic] (audit #93) The city's road ends off the map
    /// (`city_leaves`), each with the street piece that leads off there:
    /// the one list every fleet coming in or leaving by a road end reads.
    pub(in crate::world) fn street_leaves(&self) -> Vec<(NodeId, SegmentId)> {
        self.city_leaves().into_iter().filter_map(|n| self.roads.node(n).segments.iter().copied().find(|&s| self.roads.segment(s).alive && self.roads.segment(s).is_street()).map(|s| (n, s))).collect()
    }

    /// [r37-traffic] (audit #93) A route off the map from `from` (a point
    /// beside a street): from its nearest lane to the first exit it can
    /// reach of those nearest `near` (`edge_exits`: where the vehicle
    /// stands or is parked); `offroad`: by the tracks too
    /// (`VehicleProfile::offroad`). Every fleet sending a vehicle out of
    /// town from a kerb, a space or a gate plans it here.
    pub(in crate::world) fn route_out(&self, from: (SegmentId, Vec2), near: Vec2, offroad: bool) -> Option<(Vec<LaneId>, f32, f32)> {
        let (start, s0, _) = self.traffic.net.nearest_lane_on(from.0, from.1)?;
        self.edge_exits(near).into_iter().find_map(|(goal, s_end)| self.traffic.net.route_lanes_for(start, s0, goal, s_end, offroad))
    }

    fn edge_ends_key(&self) -> (u64, u64, u64, usize) {
        (self.clock.tick, self.roads.version(), self.lots.version(), self.zones.len())
    }

    /// The ways in and out of town at the map's edge: the highway's, and
    /// the far ends of the city's roads, as people walking in use.
    fn find_edge_ends(&self) -> crate::vehicle::EdgeEnds {
        let (ways_in, ways_out) = crate::prof!("rfe_highway_ends", self.highway_ends());
        let mut leaves: Vec<(NodeId, SegmentId)> = crate::prof!("rfe_city_leaves", self.street_leaves());
        let max = leaves.iter().map(|(n, _)| self.roads.node(*n).pos.length()).fold(0.0, f32::max);
        leaves.retain(|(n, _)| self.roads.node(*n).pos.length() >= max * 0.6);
        crate::vehicle::EdgeEnds { key: self.edge_ends_key(), ways_in, ways_out, leaves }
    }

    /// [r19-midnight] The road ends, found once a tick (a night's 200+ cars
    /// bought out of town each looked them all up; [r38-load] and the cars
    /// of everyone leaving town at midnight).
    fn keep_edge_ends(&mut self) {
        if self.vehicles.edge_ends.as_ref().is_none_or(|e| e.key != self.edge_ends_key()) {
            self.vehicles.edge_ends = Some(self.find_edge_ends());
        }
    }

    /// Exits off the map for a car near `from`, nearest first: highway
    /// carriageways leaving the map, then road ends at the city's edge.
    /// Each is a lane and where on it the car is gone.
    pub(in crate::world) fn edge_exits(&self, from: Vec2) -> Vec<(LaneId, f32)> {
        let (mut ends, mut leaves) = match &self.vehicles.edge_ends {
            Some(e) if e.key == self.edge_ends_key() => (e.ways_out.clone(), e.leaves.clone()),
            _ => {
                let e = self.find_edge_ends();
                (e.ways_out, e.leaves)
            }
        };
        let near = |a: &(NodeId, SegmentId), b: &(NodeId, SegmentId)| self.roads.node(a.0).pos.distance(from).total_cmp(&self.roads.node(b.0).pos.distance(from));
        ends.sort_by(near);
        ends.truncate(3);
        leaves.sort_by(near);
        ends.extend(leaves.into_iter().take(3));
        ends.into_iter()
            .filter_map(|(n, sid)| {
                let at = self.roads.node(n).pos;
                let lanes = self.traffic.net.lanes_on(&sid)?;
                let lane = *lanes.iter().min_by(|a, b| self.traffic.net.lanes[**a as usize].end().distance(at).total_cmp(&self.traffic.net.lanes[**b as usize].end().distance(at)))?;
                Some((lane, (self.traffic.net.lanes[lane as usize].length - 1.0).max(0.0)))
            })
            .collect()
    }

    /// [services] `edge_exits`, then every other road end leading off the
    /// map (the nearer ends `edge_exits` leaves to walkers), nearest first:
    /// for a tow that must get away from wherever a wreck lies.
    pub(in crate::world) fn any_exits(&self, from: Vec2) -> Vec<(LaneId, f32)> {
        let mut out = self.edge_exits(from);
        let mut leaves: Vec<NodeId> = self.city_leaves();
        leaves.sort_by(|a, b| self.roads.node(*a).pos.distance(from).total_cmp(&self.roads.node(*b).pos.distance(from)).then(a.0.cmp(&b.0)));
        for n in leaves {
            let at = self.roads.node(n).pos;
            let Some(sid) = self.roads.node(n).segments.iter().copied().find(|&s| self.roads.segment(s).alive && self.roads.segment(s).is_street()) else { continue };
            let Some(lanes) = self.traffic.net.lanes_on(&sid) else { continue };
            let Some(&lane) = lanes.iter().min_by(|a, b| self.traffic.net.lanes[**a as usize].end().distance(at).total_cmp(&self.traffic.net.lanes[**b as usize].end().distance(at))) else { continue };
            if !out.iter().any(|&(l, _)| l == lane) {
                out.push((lane, (self.traffic.net.lanes[lane as usize].length - 1.0).max(0.0)));
            }
        }
        out
    }

    /// Send a car on the road off the map by the first exit it can reach.
    pub(in crate::world) fn redirect_out(&mut self, car: CarId) -> bool {
        let pos = self.traffic.cars[car].pos;
        self.keep_edge_ends();
        self.edge_exits(pos).into_iter().any(|(goal, s_end)| self.traffic.redirect(car, goal, s_end))
    }

    /// [services] A city vehicle with nowhere left to go in town (its
    /// station, office, depot or line is gone, or no road leads back to
    /// it) drives off the map by the nearest exit it can reach, as
    /// `Errand::Out`, and leaves the world there (`out_arrived`). With no
    /// road out from where it stands it pulls in and tries again in a
    /// while. Vehicles only ever leave the world at the map edge or into a
    /// parking place or base: deleting one mid-street made fire engines,
    /// buses and tow trucks blink out in front of the player.
    pub(in crate::world) fn retire_vehicle(&mut self, car: CarId) {
        let Some(c) = self.traffic.cars.get_mut(car) else { return };
        c.siren = false;
        c.errand = Errand::Out;
        if !self.redirect_out(car) {
            // [r4-flags-sim] No road out of the pocket it stands in.
            self.rescue_trapped(car);
            self.traffic.pull_over(car, RETIRE_RETRY_SECONDS);
            if let Some(c) = self.traffic.cars.get_mut(car) {
                c.set_stranded();
            }
        }
    }

    /// [services] An `Errand::Out` vehicle at the end of its route: gone
    /// at the map edge, else (a vehicle that could not route out and held)
    /// it tries again from here.
    pub(in crate::world) fn out_arrived(&mut self, car: CarId) {
        if self.at_map_edge(car) {
            self.traffic.remove_car(car);
        } else {
            self.retire_vehicle(car);
        }
    }

    /// [services] Has `car` stopped where a route to `pt` on `seg` ends (the
    /// lane `nearest_lane_on` gives for it, at that place), or within
    /// `reach` metres of `pt`? Asked before a vehicle is taken off the road
    /// "at" a base, so one re-aimed elsewhere drives on instead.
    pub(in crate::world) fn car_at_stop(&self, car: CarId, seg: SegmentId, pt: Vec2, reach: f32) -> bool {
        let Some(c) = self.traffic.cars.get(car) else { return true };
        if c.pos.distance(pt) < reach {
            return true;
        }
        self.traffic.net.nearest_lane_on(seg, pt).is_some_and(|(goal, s_end, _)| c.route.last() == Some(&goal) && (c.s - s_end).abs() < 3.0)
    }

    /// [services] A route off the map for a vehicle standing at `from` (a
    /// unit parked on scene, a truck at a kerb): from the street beside it
    /// to the nearest exit it can reach.
    pub(in crate::world) fn route_out_from(&self, from: Vec2) -> Option<(Vec<LaneId>, f32, f32)> {
        let (seg, _, q) = self.roads.nearest_street(from)?;
        self.route_out((seg, q), from, false)
    }

    /// A route onto the map from out of town to `to` on `to_seg`: in on a
    /// highway carriageway entering the map when one leads there, else
    /// along a road from the city's edge.
    pub(in crate::world) fn route_from_edge(&mut self, to_seg: SegmentId, to_pt: Vec2) -> Option<(Vec<LaneId>, f32, f32)> {
        let (goal, s_end, _) = self.traffic.net.nearest_lane_on(to_seg, to_pt)?;
        self.route_from_edge_to(goal, s_end)
    }

    /// `route_from_edge` to a given lane: `s_end` metres along `goal`.
    pub(in crate::world) fn route_from_edge_to(&mut self, goal: LaneId, s_end: f32) -> Option<(Vec<LaneId>, f32, f32)> {
        self.keep_edge_ends();
        let ends = self.vehicles.edge_ends.as_ref().expect("just set");
        let (mut highway, mut leaves) = (ends.ways_in.clone(), ends.leaves.clone());
        highway.shuffle(&mut self.rng);
        leaves.shuffle(&mut self.rng);
        for (n, sid) in highway.into_iter().take(3).chain(leaves.into_iter().take(3)) {
            if let Some(r) = crate::prof!("rfe_route_in_from", self.route_in_from(n, sid, goal, s_end)) {
                return Some(r);
            }
        }
        // [services] Then any road end leading off the map, nearest first:
        // a recovery truck must get to a wreck however it can.
        crate::prof_scope!("rfe_fallback");
        let to = self.traffic.net.lanes.get(goal as usize)?.point_at(s_end).0;
        let mut all = self.street_leaves();
        all.sort_by(|a, b| self.roads.node(a.0).pos.distance(to).total_cmp(&self.roads.node(b.0).pos.distance(to)).then(a.0 .0.cmp(&b.0 .0)));
        all.into_iter().find_map(|(n, sid)| self.route_in_from(n, sid, goal, s_end))
    }

    /// A route in from the road end `n` (segment `sid`) to `s_end` on `goal`:
    /// from the lane that comes in there with the fewest waiting to do so, the
    /// nearest to the road's middle of several. ([r45-crew] Everyone from out of
    /// town came in by that one lane, however many the road had: up to 167 cars
    /// waited there while the lanes beside it lay empty.)
    pub(in crate::world) fn route_in_from(&self, n: NodeId, sid: SegmentId, goal: LaneId, s_end: f32) -> Option<(Vec<LaneId>, f32, f32)> {
        let at = self.roads.node(n).pos;
        let lane_of = |l: LaneId| &self.traffic.net.lanes[l as usize];
        let mut lanes: Vec<LaneId> = self.traffic.net.lanes_on(&sid)?.iter().copied().filter(|&l| lane_of(l).start().distance(at) < lane_of(l).end().distance(at)).collect();
        lanes.sort_by(|&a, &b| lane_of(a).start().distance(at).total_cmp(&lane_of(b).start().distance(at)));
        let waiting = |l: LaneId| self.traffic.cars.values().filter(|c| c.entering && c.route.get(c.idx) == Some(&l)).count();
        let lane = if lanes.len() > 1 { lanes.into_iter().min_by_key(|&l| waiting(l))? } else { *lanes.first()? };
        let s0 = 1.0f32.min(self.traffic.net.lanes[lane as usize].length * 0.5);
        self.traffic.net.route_lanes(lane, s0, goal, s_end)
    }
}
