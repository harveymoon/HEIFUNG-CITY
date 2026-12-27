//! Setting off: leaving a building, routing, and the mode of travel.

use super::*;

/// [trip-review] A piece of a route shorter than this beside a junction is
/// ridden as part of it (`route_path`), up to `SHORT_RUN` metres of them.
const SHORT_PIECE: f32 = 12.0;
/// [r45-crowd] A sharp turn around the tip of a block starts and ends this far
/// from the corner, meters.
const TIP_EASE: f32 = 3.0;
const SHORT_RUN: f32 = 30.0;
/// [r18-bikes] Where cars park at the curb, the bike line runs this far from
/// it, clear of the parked cars, meters. [r45-crowd] So far that the nearer
/// of two abreast has a hand's width between the handlebars and the cars
/// (they stand 2.1 m out, `World::kerb_pose`): in the lane, with the traffic
/// (`world/beside_cars.rs`). It ran along their doors, 2 m out.
pub(in crate::world) const BESIDE_PARKED: f32 = 2.9;
pub(in crate::world) const BESIDE_PARKED_ONCE: f32 = 2.0;
/// [r45-crowd] The bike line on a footpath, right of its middle: whoever
/// comes the other way, two abreast, has the other half. It ran 0.5 m left of
/// it (`PATH_LINE_ONCE`), so the two ways rode at each other.
pub(in crate::world) const PATH_LINE: f32 = 0.75;
pub(in crate::world) const PATH_LINE_ONCE: f32 = 0.5;

/// [r40-people] Ticks before someone cut off by water (`cut_off_by_water`)
/// thinks again: as long as when the last boat has gone.
const CUT_OFF_RETHINK: u64 = 20;
/// [r40-people] Within this of a walk node someone in the water is on the
/// walkway there (a pier's boards, a quay's edge), not out in it, metres.
const ON_A_WALKWAY: f32 = 4.0;
/// [r40-people] Further than this from any walk node someone is off the
/// walk grid (a walk is snapped onto it from as far: `Walk::snap_end`).
const OFF_THE_GRID: f32 = 60.0;

impl World {
    pub(in crate::world) fn leave_building(&mut self, id: CitizenId) -> Option<Vec2> {
        self.up_from_platform(id);
        if matches!(self.citizens[id].activity, Activity::Waiting { .. }) {
            self.citizens[id].activity = Activity::Idle;
        }
        if let Activity::Sitting { park, at } = self.citizens[id].activity {
            if let Some(b) = self.buildings.get_mut(park) {
                b.leave_visit();
            }
            // [benches] Neighbours may have got talking; the seat is free.
            self.stand_up(id, at, park);
            self.note_left(id, park);
            self.citizens[id].activity = Activity::Idle;
        }
        // [r39-hunt] (BH-1) A visit ends here wherever the visitor was: a
        // lunch guest is at the door, not inside, and was never counted out.
        if let Activity::Visiting(at) = self.citizens[id].activity {
            if let Some(b) = self.buildings.get_mut(at) {
                b.leave_visit();
            }
            self.citizens[id].activity = Activity::Idle;
        }
        let inside = self.citizens[id].inside.take()?;
        // [clarity] Where the trip starts, for "coming from".
        self.note_left(id, inside);
        self.building_entrance(inside)
    }

    /// [r4-metroloop] Someone waiting on a station's platform who goes
    /// anywhere else comes out to its street entrance first: a
    /// trip planned from the platform (under the middle of the lot) set off
    /// from underground and was snapped onto whatever walkway was nearest,
    /// a viaduct's overhead in Harvey's city. The give-up and line-closed
    /// paths did this already; now every way out does.
    pub(in crate::world) fn up_from_platform(&mut self, id: CitizenId) {
        let Some(c) = self.citizens.get(id) else { return };
        // [cable] Down from a cable station's platform, likewise.
        if c.in_cable_station() {
            self.out_of_cable_station(id);
            return;
        }
        // [r45-crowd] And from a train's platform, behind the station.
        let waits = matches!(c.activity, Activity::Waiting { .. });
        let Some(TransitLeg::Subway { board, .. } | TransitLeg::Rail { board, .. }) = c.transit.map(|t| t.leg).filter(|_| waits) else { return };
        if let Some(p) = self.building_entrance(board) {
            let c = &mut self.citizens[id];
            c.pos = p;
            c.prev_pos = p;
        }
    }

    /// Where a citizen currently touches the road network: segment, point, node.
    pub(in crate::world) fn origin_for(&self, id: CitizenId) -> Option<(SegmentId, Vec2, NodeId)> {
        crate::prof_scope!("origin_for");
        let c = &self.citizens[id];
        if let Some(b) = c.inside {
            let lot = self.building_lot(b)?;
            let entrance = lot.entrance();
            return Some((lot.front_segment, entrance, lot.access_node));
        }
        // [ped-highway] From the nearest way people walk: never a highway
        // or ramp (no foot path starts there; standing beside one, every
        // trip used to fail with "No way through").
        let (sid, t, q) = self.roads.nearest_where(c.pos, |s| !s.is_rail() && !s.fronts_nothing()).or_else(|| self.roads.nearest_on_network(c.pos))?;
        // [r40-people] And from a way at the level they stand at: someone on
        // the ground beside (or under) a viaduct or an elevated path set off
        // from its deck, put up there in mid-air at once (a hundred riders
        // half a day on Harvey's island city).
        let (sid, t, q) = self.way_at_their_level(c, (sid, t, q));
        // Nor from an end out on a carriageway (a footpath dropped onto a
        // ramp): a cyclist set off by riding out to the ramp and back.
        let near = self.roads.nearest_endpoint(sid, t);
        let seg = self.roads.segment(sid);
        let far = if near == seg.a { seg.b } else { seg.a };
        let on_motorway = |n: NodeId| self.roads.node(n).segments.iter().any(|&s| self.roads.segment(s).alive && self.roads.segment(s).fronts_nothing());
        let start = if on_motorway(near) && !on_motorway(far) { far } else { near };
        Some((sid, q, start))
    }

    pub(in crate::world) fn travel_to(&mut self, id: CitizenId, target: Option<BuildingId>, purpose: Purpose) {
        crate::prof_scope!("travel_to");
        self.travel_to_impl(id, target, purpose, true, true);
    }

    /// Start a journey: on foot, by bike, by car, or by bus or train with a
    /// walk at each end. `fresh` is false for the legs after a ride, so a
    /// journey's footfall is noted once, for the leg that began it.
    pub(in crate::world) fn travel_to_impl(&mut self, id: CitizenId, target: Option<BuildingId>, purpose: Purpose, allow_bus: bool, fresh: bool) {
        self.travel_with(id, target, purpose, allow_bus, fresh, true);
    }

    /// [carlife] `travel_to_impl`, optionally without the car (it was not
    /// where the citizen walked to). The mode is the citizen's choice
    /// (`choose_mode`); if the best one cannot be done after all (no route
    /// for the car), the next best is taken.
    pub(in crate::world) fn travel_with(&mut self, id: CitizenId, target: Option<BuildingId>, purpose: Purpose, allow_bus: bool, fresh: bool, allow_car: bool) {
        let Some(target) = target else { return };
        self.peds.sent_off.push(id);
        // [under-construction] Nobody goes out to, shops at or sits in a
        // building that is not open yet: whatever chose it should not have.
        if fresh && matches!(purpose, Purpose::Visit(_) | Purpose::Shop(_) | Purpose::Sit) && self.buildings.get(target).is_some_and(|b| !b.operating()) && self.citizens[id].home != Some(target) {
            return;
        }
        self.keep_level(id);
        let origin = self.citizens[id].inside;
        // [r7-citizen-story] Where the travel history says they set off
        // from: at home counts even when not inside.
        let log_from = origin.or_else(|| matches!(self.citizens[id].activity, Activity::AtHome).then_some(self.citizens[id].home).flatten());
        self.up_from_platform(id);
        self.citizens[id].transit = None;
        self.citizens[id].to_car = None;
        if fresh && purpose != Purpose::Home {
            // [lunch] Breakfast first, then a meal packed for later.
            crate::prof!("tt_breakfast", self.breakfast(id));
            crate::prof!("tt_pack_meal", self.pack_meal(id));
        }
        if fresh {
            self.citizens[id].pending_footfall.clear();
        }
        // [megablocks] Within one arcology: a lift ride, not the streets.
        if crate::prof!("tt_megablock", self.trip_inside_megablock(id, origin, target, purpose)) {
            return;
        }
        // [ped-highway] Someone out on a highway or ramp steps onto the
        // pavement before setting off.
        if self.citizens[id].inside.is_none() {
            let p = self.citizens[id].pos;
            let to = crate::prof!("tt_kerbside", self.kerbside(p));
            if to != p {
                let c = &mut self.citizens[id];
                c.pos = to;
                c.prev_pos = to;
            }
        }
        let Some((_from_seg, from_pt, from_node)) = crate::prof!("tt_origin_for", self.origin_for(id)) else {
            self.citizens[id].activity = Activity::Idle;
            return;
        };
        let Some(lot) = self.building_lot(target) else { return };
        let to_node = lot.access_node;
        let entrance = lot.entrance();
        let seated = matches!(self.citizens[id].activity, Activity::Sitting { .. });
        let walk_from = if self.citizens[id].inside.is_some() { from_pt } else { self.citizens[id].pos };
        // [air] The rich fly when pads serve both ends and a drone beats
        // the drive (`world/air.rs` decides); everyone else ranks the
        // ground modes below. Drone trips keep their own statistics.
        if allow_bus {
            if let Some(plan) = crate::prof!("tt_consider_air", self.consider_air(id, target, purpose, walk_from, entrance)) {
                // [r40-people] (review) Unless the pad is over the water
                // from here: then by the ground.
                if self.start_air_trip(id, plan, target, purpose, fresh) {
                    self.record_leg(id, log_from, target, purpose, crate::travel_log::MODE_AIR, fresh, None);
                    return;
                }
            }
        }
        // [bike-parking] Off a bench to a bike left at the park gate: ridden
        // home (it was left behind in the park, and the bike trips with it).
        let q = TripQuery { from: walk_from, to: entrance, target, purpose, allow_transit: allow_bus, allow_car, allow_bike: !seated || self.bike_waiting_here(id, walk_from) };
        let mut ranked = crate::prof!("tt_choose_mode", self.choose_mode(id, &q));
        // [r42-hkbugs] (B14) Out by the metro, a train or a bus only while
        // one will bring them back after a couple of hours there, when it is
        // too far to walk home (as the islands' boats: `ferry_option`).
        let far = self.on_foot(walk_from, entrance);
        if fresh && far > WALK_FAR && !matches!(purpose, Purpose::Home | Purpose::Work) {
            if let Some(door) = self.citizens[id].home.and_then(|h| self.building_entrance(h)).filter(|h| self.on_foot(entrance, *h) > WALK_FAR) {
                let now = self.clock.tick;
                let rides = |o: &ModeOption| matches!(o.mode, TripMode::Bus | TripMode::Train | TripMode::Subway);
                if ranked.iter().any(rides) {
                    let metro = self.metro_doors();
                    ranked.retain(|o| !rides(o) || self.rides_at(&metro, entrance, door, now + o.minutes as u64 + super::super::islands::LAST_BOAT_LEAD as u64));
                }
            }
        }
        // [r26-traffic] (PT31-23) A long walk because there is no other way
        // (no car or bike at hand, no line, no cab): only home, and the trip
        // card says why ([r42-hkbugs] (B14) nobody sets off on one for
        // anything else, below).
        let no_other_way = fresh && far > WALK_FAR && ranked.iter().all(|o| o.mode == TripMode::Walk);
        // [taxis] A trip that would have gone by cab had one been in reach
        // is the demand a taxi company opens on.
        if fresh {
            crate::prof!("tt_taxi_demand", self.note_taxi_demand(id, &q, &ranked));
        }
        let dist = walk_from.distance(entrance);
        // [insight] The ranking, for the citizen's history.
        let modes: Vec<(u8, f32)> = ranked.iter().map(|o| (o.mode.index() as u8, o.minutes)).collect();
        // [bike-parking] A bike owner setting off on a ride-length trip
        // with the bike somewhere else: where it is (for the day's figures).
        let bike_missing = if fresh && self.citizens[id].owns_bike && !self.vehicles.bikes.disabled && dist >= self.config.bike_threshold && !self.bike_here(id, walk_from) {
            Some(match self.vehicles.bikes.bikes.get(&id).map(|b| b.at) {
                None => 0u8,
                Some(crate::bike_parking::BikeSpot::Rack(k)) if self.vehicles.bikes.racks.get(&k).is_some_and(|r| r.kind.transit()) => 1,
                _ => 2,
            })
        } else {
            None
        };
        for (k, opt) in ranked.into_iter().enumerate() {
            match opt.plan {
                ModePlan::Car { car, at } => {
                    // [r40-people] (review) Cut off from the car by water:
                    // the next way, as for no route to drive.
                    let set_off = if at.distance(walk_from) > 25.0 { self.walk_to_car(id, car, at, target, purpose, walk_from) } else { self.start_drive(id, car, target, purpose) };
                    if !set_off {
                        continue;
                    }
                    self.record_leg(id, log_from, target, purpose, crate::travel_log::mode_bit(opt.mode), fresh, Some((modes.as_slice(), k)));
                    if fresh {
                        self.begin_trip(id, opt.mode, dist);
                        self.citizens[id].commute.expected = opt.minutes / self.mode_pace(opt.mode);
                        // [passengers] Coworkers and family setting off
                        // from here the same way come along.
                        crate::prof!("tt_pick_up", self.pick_up(id, origin, target, purpose));
                    }
                    return;
                }
                // [passengers] A seat in someone else's car.
                ModePlan::Lift { driver } => {
                    if !self.join_ride(id, driver, target, purpose, crate::rides::RideKind::Lift, false) {
                        continue;
                    }
                }
                // [r40-people] (review) A stop over the water from here:
                // the next way (the ferry, or "no way through").
                ModePlan::Train { board, alight, stop } => {
                    if !self.walk_to_transit(id, stop, TransitLeg::Rail { board, alight }, target, purpose, fresh) {
                        continue;
                    }
                }
                ModePlan::Bus { route, board, alight, stop, bike: false } => {
                    if !self.walk_to_transit(id, stop, TransitLeg::Bus { route, board, alight }, target, purpose, fresh) {
                        continue;
                    }
                }
                ModePlan::Bus { route, board, alight, stop, bike: true } => {
                    if !self.ride_to_bus_stop(id, stop, TransitLeg::Bus { route, board, alight }, target, purpose, fresh) {
                        continue;
                    }
                }
                ModePlan::Subway { line, board, alight, stop } => {
                    if !self.walk_to_transit(id, stop, TransitLeg::Subway { line, board, alight }, target, purpose, fresh) {
                        continue;
                    }
                }
                // [bike-parking] Ride to the stop, lock up, ride on.
                ModePlan::ParkRide { stop, leg } => {
                    if !self.bike_and_ride(id, stop, leg, target, purpose, fresh) {
                        continue;
                    }
                }
                ModePlan::Cable { line, board, alight, stop } => {
                    if !self.walk_to_transit(id, stop, TransitLeg::Cable { line, board, alight }, target, purpose, fresh) {
                        continue;
                    }
                }
                ModePlan::Taxi { segment, at, wait_at } => {
                    if !self.hail_taxi(id, segment, at, wait_at, target, purpose, fresh) {
                        continue;
                    }
                }
                // [ferry-islands] To the pier, to wait for the boat.
                ModePlan::Ferry { board, alight, stop } => {
                    // [r42-hkbugs] Too far to walk to the pier: they stay.
                    if !self.set_off_for_pier(id, walk_from, board, alight, stop, target, purpose, fresh) {
                        return;
                    }
                }
                // [r18-ferries] The car to the ramp, and across on the car ferry.
                ModePlan::CarFerry { car, at, board, alight } => {
                    if !self.set_off_by_car_ferry(id, car, at, board, alight, target, purpose, walk_from) {
                        continue;
                    }
                }
                // [r42-hkbugs] (B14) Hours on foot, whatever it is for (a
                // park, the shops, a shift, the rest of the way when no cab
                // came): not made. A walk past `WALK_FAR` takes a third of
                // the day by the clock and more, and people starved on them.
                ModePlan::Walk if far > WALK_FAR && self.trip_for(id, purpose) != Purpose::Home && self.walk.linked(walk_from, entrance) => {
                    self.stay_for_want_of_a_way(id, self.trip_for(id, purpose), far);
                    return;
                }
                ModePlan::Walk | ModePlan::Bike => {
                    let mode = if matches!(opt.plan, ModePlan::Bike) { TravelMode::Bike } else { TravelMode::Walk };
                    if !self.walk_or_ride(id, target, purpose, mode, from_node, to_node, walk_from, entrance, fresh) {
                        continue;
                    }
                }
            }
            let mut bits = if matches!(opt.plan, ModePlan::Lift { .. }) { crate::travel_log::MODE_LIFT | crate::travel_log::mode_bit(opt.mode) } else { crate::travel_log::mode_bit(opt.mode) };
            if no_other_way && opt.mode == TripMode::Walk {
                bits |= crate::travel_log::MODE_NO_OTHER_WAY;
                self.vehicles.stats.walked_no_other_way_today += 1;
                self.citizens[id].thought = format!("{:.1} km on foot. No car, no bus, no cab: no other way.", far * crate::walk::USUAL_DETOUR / 1000.0);
            }
            self.record_leg(id, log_from, target, purpose, bits, fresh, Some((modes.as_slice(), k)));
            if fresh {
                self.begin_trip(id, opt.mode, dist);
                self.citizens[id].commute.expected = opt.minutes / self.mode_pace(opt.mode);
            }
            if let (Some(at), TripMode::Walk) = (bike_missing, opt.mode) {
                let d = &mut self.vehicles.bikes.today;
                d.walked_no_bike += 1;
                match at {
                    0 => d.no_bike_home += 1,
                    1 => d.no_bike_station += 1,
                    _ => d.no_bike_town += 1,
                }
            }
            return;
        }
        // [r23-islands] A site crew going to (or home from) a site no road
        // reaches: by the works boat from the quay.
        if self.crew_boat(id, walk_from, target, purpose) {
            return;
        }
        // [r42-hkbugs] (B15) Stranded where no walkway reaches (out in the
        // harbor, left behind in a bore that closed): to the walkways first,
        // whatever the trip; they decide again there.
        if self.citizens[id].inside.is_none() && self.wade_ashore(id, Some(entrance)) {
            return;
        }
        // Nothing gets there.
        if let Some(exit) = self.leave_building(id) {
            self.citizens[id].pos = exit;
        }
        // [pt-walk] Say why (a place cut off from the pedestrian grid, or
        // the walker), log it for the "no route found" alert, and show them
        // as stuck rather than merely loitering.
        let why = self.no_route_reason(walk_from, target);
        // [ferry-islands] Across the water with the boats stopped (or
        // stopping before they could get back): they stay put, no alarm.
        if why == super::super::islands::NO_FERRY {
            let c = &mut self.citizens[id];
            c.thought = "The last boat's too soon. Staying this side of the water tonight.".to_string();
            c.activity = Activity::Idle;
            c.next_decision_tick = self.clock.tick + 20;
            return;
        }
        let thought = match why.as_str() {
            "the grid doesn't connect" => "No way through. The grid doesn't connect.".to_string(),
            w => format!("No way through: {w}."),
        };
        self.note_failed_trip(id, walk_from, target, &why);
        let c = &mut self.citizens[id];
        c.thought = thought.clone();
        c.activity = Activity::Idle;
        let tick = self.clock.tick;
        self.concerns.said(tick, id, &self.citizens[id], crate::concerns::Concern::Commute, 0.5, &thought);
        self.wade_ashore(id, Some(entrance));
    }

    /// On foot or by bike along the streets (walkers through the blocks).
    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn walk_or_ride(&mut self, id: CitizenId, target: BuildingId, purpose: Purpose, mode: TravelMode, from_node: NodeId, to_node: NodeId, walk_from: Vec2, entrance: Vec2, fresh: bool) -> bool {
        crate::prof_scope!("walk_or_ride");
        // A walker's way through the blocks first: the street path (an A*)
        // is only searched when there is none, or for a bike.
        let walk = if mode == TravelMode::Walk { self.walk_route_for(id, walk_from, entrance, purpose) } else { None };
        let mut streets = Vec::new();
        if walk.is_none() {
            // [r18-bikes] A bike by the rider's costs (paths preferred,
            // one-way streets with their traffic).
            let nodes = if mode == TravelMode::Bike { self.bike_route(from_node, to_node) } else { self.roads.foot_path(from_node, to_node) };
            let Some(nodes) = nodes else { return false };
            streets = nodes;
        }
        let exit_pos = self.leave_building(id);
        let path = match walk {
            Some((mut pts, walk_nodes)) => {
                if fresh {
                    self.note_footfall(id, &walk_nodes);
                } else {
                    // [pt-transit] The walk on from a stop or station passes
                    // shops too (it used to count for nothing).
                    self.add_footfall(id, &walk_nodes);
                }
                pts.push(entrance);
                pts
            }
            // [r40-people] None: the way to the first street (or from the
            // last) is over open water, with no walkway round it.
            None => match self.street_path(&streets, mode, exit_pos.unwrap_or(walk_from), entrance) {
                Some(path) => path,
                None => {
                    if let Some(p) = exit_pos {
                        let c = &mut self.citizens[id];
                        c.pos = p;
                        c.prev_pos = p;
                    }
                    return false;
                }
            },
        };
        let c = &mut self.citizens[id];
        if let Some(p) = exit_pos {
            c.pos = p;
            c.prev_pos = p;
        }
        // [r46-fix] They face the way they go: at once when they come out of a
        // door, else they turn to it as they stand. (For a minute they stood,
        // or sat on the bike, with their back to the street as they had gone
        // in. Harvey: "a biker halfway thru a wall", at the top of the steps
        // to a beach, facing the sea.)
        if let Some(d) = path.iter().map(|q| *q - c.pos).find(|d| d.length() > 0.5) {
            c.heading = d.to_angle();
            if exit_pos.is_some() {
                c.prev_heading = c.heading;
            }
        }
        c.mode = mode;
        c.activity = Activity::Traveling { to: Some(target), purpose, path, idx: 0 };
        true
    }

    /// [r42-hkbugs] The meters a walk from `a` to `b` counts as: the one
    /// reading of "how far on foot" (`walk::WaysFrom`).
    pub fn on_foot(&self, a: Vec2, b: Vec2) -> f32 {
        self.walk.ways_from(a).map_or(a.distance(b), |w| w.to(b))
    }

    /// [carlife] Every way this citizen could make this trip, with what
    /// each would cost them (`ModeOption`). Extend here for a new mode (air
    /// taxis, say): push an option with its own `ModePlan`.
    pub fn mode_options(&self, id: CitizenId, q: &TripQuery) -> Vec<ModeOption> {
        self.mode_options_with(id, q, &mut Vec::new())
    }

    /// [r26-traffic] `mode_options`, with the drive ETAs worked out on the
    /// way put in `fresh` (for `keep_etas`).
    pub(in crate::world) fn mode_options_with(&self, id: CitizenId, q: &TripQuery, fresh: &mut crate::world::cars::EtaFresh) -> Vec<ModeOption> {
        let Some(c) = self.citizens.get(id) else { return Vec::new() };
        let dist = q.from.distance(q.to);
        // [r42-hkbugs] As far as it is on foot, not as the crow flies over
        // a harbor (`World::on_foot`): the walk, the ride, the walks to and
        // from the stops, and whether the trip is worth a car.
        let ways = self.walk.ways_from(q.from);
        let way = ways.as_ref().map_or(dist, |w| w.to(q.to));
        let to = |p: Vec2| ways.as_ref().map_or(q.from.distance(p), |w| w.to(p));
        let from = |p: Vec2| self.on_foot(p, q.to);
        let secs = self.config.traffic_seconds_per_tick;
        let walk = self.config.walk_speed.max(0.1);
        let bike = self.config.bike_speed.max(0.1);
        let [sociable, ambition, hedonism, caution, curiosity] = crate::vehicle::traits_of(c.seed);
        let frail = if matches!(c.stage(), LifeStage::Child | LifeStage::Retiree) { 1.5 } else { 1.0 };
        let time_w = time_weight(ambition);
        let money_w = self.money_weight(id);
        let mut out = Vec::new();
        // [r26-traffic] The cheapest option so far (for `CAR_HOPELESS`).
        let cheapest = std::cell::Cell::new(f32::INFINITY);
        let mut push = |mode: TripMode, minutes: f32, money: f32, comfort: f32, plan: ModePlan| {
            let pain = c.commute.pain_of(mode);
            let cost = option_cost(minutes, time_w, money, money_w, comfort, pain);
            cheapest.set(cheapest.get().min(cost + minutes * (self.mode_pace(mode) - 1.0) * time_w));
            out.push(ModeOption { mode, minutes, money, comfort, pain, cost, plan });
        };
        // On foot: always possible, tiring when long.
        let minutes = way * 1.25 / walk;
        push(TripMode::Walk, minutes, 0.0, (minutes - 15.0).max(0.0) * 0.35 * frail * (1.2 - 0.5 * curiosity), ModePlan::Walk);
        // A bike, for owners: quick, a little sweaty, risky to the cautious.
        let park_ride = matches!(q.purpose, Purpose::Visit(LandUse::Park));
        // [bike-parking] Only where the bike is: at home, with them, or
        // locked up within reach. Left at the station or at work this
        // morning, it is ridden on from there, even a short way.
        // [r19-rf] RF5 Not on the way home with the bike at home: it is
        // where they are going ("going home (cycling)" from a diner 420 m
        // off, the bike appearing from nowhere).
        let has_bike = c.owns_bike && self.bike_here(id, q.from) && !(q.purpose == Purpose::Home && self.home_bike_away(id, q.from));
        let bike_waiting = has_bike && self.bike_waiting_here(id, q.from);
        if has_bike && q.allow_bike && (park_ride || bike_waiting || way >= self.config.bike_threshold) {
            let minutes = way * 1.2 / bike + 2.0;
            // Riding to the park is the outing itself.
            let comfort = if park_ride { -30.0 } else { minutes * 0.25 * (0.5 + caution) * frail + 4.0 } - if bike_waiting { 12.0 } else { 0.0 };
            push(TripMode::Bike, minutes, 0.0, comfort, ModePlan::Bike);
        }
        // The bus and the train, for longer trips: the walk to the stop,
        // the wait, the ride, the fare; the unsociable mind the crowd.
        let crowd = 6.0 - 6.0 * sociable;
        // Only while the buses run: at night a rider would stand at the
        // stop until morning (or give up hours later). [r4-timetable] By
        // each line's timetable, when the rider gets to the stop.
        let now = self.clock.minute_of_day() as u32;
        let arrive = |metres: f32| now + (metres * 1.25 / walk).ceil() as u32;
        if q.allow_transit && self.economy.transit.buses > 0 {
            // Buses out when they get there, and still out a headway later
            // (at the end of the evening the buses go home from their next
            // stop, so a rider just before the end would wait in vain).
            let skip = self.transit.skip_route.and_then(|id| self.transit.routes.get(id));
            let runs = |r: &crate::transit::BusRoute, d: f32| {
                if skip.is_some_and(|s| std::ptr::eq(s, r)) {
                    return false;
                }
                let n = r.buses_at(arrive(d));
                n > 0 && r.buses_at(arrive(d) + (r.headway_with(secs, n) as u32).min(transit::MAX_EXPECTED_WAIT as u32 * 2)) > 0
            };
            if let Some((route, board, alight)) = self.transit.plan_trip_when(q.from, q.to, &runs) {
                let r = &self.transit.routes[route];
                let (s0, s1) = (r.stops[board].pos, r.stops[alight].pos);
                // [pt-transit] The wait is half the line's headway (more
                // buses, shorter waits), not a flat twelve minutes.
                // [r4-timetable] With the buses out when the rider gets there.
                let wait = (r.headway_with(secs, r.buses_at(arrive(to(s0)))) as f32 * 0.5).clamp(transit::MIN_EXPECTED_WAIT, transit::MAX_EXPECTED_WAIT);
                // [r18-transit] The ride as this line's buses really run it
                // (timed legs), and the walks the way walking is reckoned.
                let riding = r.ride_minutes(board, alight, secs);
                let minutes = (to(s0) + from(s1)) * 1.25 / walk + wait + riding;
                push(TripMode::Bus, minutes, r.fare, crowd, ModePlan::Bus { route, board, alight, stop: s0, bike: false });
                // [bike-racks] A cyclist facing a long ride may put the bike
                // on the bus's front rack for the long middle of it: quick
                // rides to and from the stops, no slog in between. A rack
                // may be full (another bus, then), so a little worse than a
                // seat alone.
                // [r18-transit] Not when the rack's places are spoken for:
                // as many bikes as it holds already wait at that stop (on
                // Harvey's day-81 Red Line hundreds of cyclists a day stood
                // at a stop while bus after bus came with a full rack, and
                // gave up after three hours).
                if has_bike && q.allow_bike && dist >= self.config.bike_threshold && self.bikes_waiting_at(route, board) < transit::BUS_BIKE_RACK {
                    let ends = to(s0) + from(s1);
                    let minutes = ends * 1.2 / bike + wait + 1.0 + riding;
                    let comfort = crowd + 3.0 + (ends * 1.2 / bike) * 0.25 * (0.5 + caution) * frail;
                    push(TripMode::Bus, minutes, r.fare, comfort, ModePlan::Bus { route, board, alight, stop: s0, bike: true });
                }
                // [bike-parking] Bike and ride: ride to the stop, lock the
                // bike at its rack, take the bus; the bike waits there.
                let to_stop = to(s0);
                if has_bike && q.allow_bike && self.park_ride_on() && to_stop > crate::world::bike_parking::PARK_RIDE_MIN && self.vehicles.bikes.free_near(s0, 40.0) > 0 {
                    let minutes = to_stop * 1.2 / bike + 1.0 + wait + riding + from(s1) * 1.25 / walk;
                    let comfort = crowd + (to_stop * 1.2 / bike) * 0.25 * (0.5 + caution) * frail;
                    push(TripMode::Bus, minutes, r.fare, comfort, ModePlan::ParkRide { stop: s0, leg: TransitLeg::Bus { route, board, alight } });
                }
            } else if let Some((ra, board, x, rb, y, alight)) = self.transit.plan_transfer_when(q.from, q.to, &runs) {
                // [pt-transit] Two lines with a change between: the first
                // leg is booked; at its end the rider decides again and the
                // second line is the direct ride from there.
                let (a, b) = (&self.transit.routes[ra], &self.transit.routes[rb]);
                let wait = |r: &crate::transit::BusRoute| (r.headway_with(secs, r.buses_at(now).max(1)) as f32 * 0.5).clamp(transit::MIN_EXPECTED_WAIT, transit::MAX_EXPECTED_WAIT);
                let walking = to(a.stops[board].pos) + self.on_foot(a.stops[x].pos, b.stops[y].pos) + from(b.stops[alight].pos);
                let riding = a.ride_minutes(board, x, secs) + b.ride_minutes(y, alight, secs);
                let minutes = walking * 1.25 / walk + wait(a) + wait(b) + transit::TRANSFER_PENALTY + riding;
                push(TripMode::Bus, minutes, a.fare + b.fare, crowd, ModePlan::Bus { route: ra, board, alight: x, stop: a.stops[board].pos, bike: false });
            }
        }
        // [r4-timetable] Only if a train still runs (or has started) when
        // the rider reaches the platform.
        if q.allow_transit && (Rail::in_service(now) || self.rail.timetable.is_some()) {
            if let Some((board, alight, stop)) = self.plan_rail_trip(q.from, q.to).filter(|(_, _, stop)| self.rail.headway_at(arrive(q.from.distance(*stop))).is_some()) {
                let end = self.building_entrance(alight).unwrap_or(q.to);
                let wait = match self.rail.stats.next_passenger_in {
                    0 => 30.0,
                    n => (n as f32).min(120.0),
                };
                // [r42-transit] The walks as every walk is reckoned (x 1.25 of
                // the crow's: the train's and the metro's went by the crow).
                let minutes = (to(stop) + from(end)) * 1.25 / walk + wait + dist / (15.0 * secs);
                push(TripMode::Train, minutes, rail::RAIL_FARE, crowd, ModePlan::Train { board, alight, stop });
                // [bike-parking] Bike and ride to the station's racks.
                let to_stop = to(stop);
                if has_bike && q.allow_bike && self.park_ride_on() && to_stop > crate::world::bike_parking::PARK_RIDE_MIN && self.vehicles.bikes.free_near(stop, 60.0) > 0 {
                    let minutes = to_stop * 1.2 / bike + 1.0 + from(end) * 1.25 / walk + wait + dist / (15.0 * secs);
                    let comfort = crowd + (to_stop * 1.2 / bike) * 0.25 * (0.5 + caution) * frail;
                    push(TripMode::Train, minutes, rail::RAIL_FARE, comfort, ModePlan::ParkRide { stop, leg: TransitLeg::Rail { board, alight } });
                }
            }
        }
        // [subway] The metro: the walk to an entrance, the stairs, half a
        // headway on the platform, the ride. Out of the weather and the
        // traffic, so a little kinder than the bus to the crowd-shy.
        // [r4-timetable] Only lines still running when the rider gets to
        // the platform, at the headway they run then.
        if q.allow_transit {
            if let Some(p) = self.plan_subway_trip_now(q.from, q.to) {
                let at = arrive(to(p.entrance));
                let headway = self.subway.lines.get(p.line).map_or(crate::subway::DEFAULT_HEADWAY, |l| l.headway_at(at).unwrap_or(l.headway)) as f32;
                let minutes = (to(p.entrance) + from(p.exit)) * 1.25 / walk + 2.0 + headway * 0.5 + p.minutes_riding;
                let fare = if p.change { 2.0 } else { 1.0 } * crate::subway::FARE;
                push(TripMode::Subway, minutes, fare, crowd * 0.8, ModePlan::Subway { line: p.line, board: p.board, alight: p.alight, stop: p.entrance });
                // [bike-parking] Bike and ride to the metro's racks.
                let to_stop = to(p.entrance);
                if has_bike && q.allow_bike && self.park_ride_on() && to_stop > crate::world::bike_parking::PARK_RIDE_MIN && self.vehicles.bikes.free_near(p.entrance, 50.0) > 0 {
                    let minutes = to_stop * 1.2 / bike + 1.0 + from(p.exit) * 1.25 / walk + 2.0 + headway * 0.5 + p.minutes_riding;
                    let comfort = crowd * 0.8 + (to_stop * 1.2 / bike) * 0.25 * (0.5 + caution) * frail;
                    push(TripMode::Subway, minutes, fare, comfort, ModePlan::ParkRide { stop: p.entrance, leg: TransitLeg::Subway { line: p.line, board: p.board, alight: p.alight } });
                }
            }
        }
        // The car, when it is parked nearby and the trip is worth it: the
        // walk to it, the drive, finding a space (as remembered), fuel and
        // the fee at the far end. A car is a comfortable seat out of the
        // weather; hedonists like driving most.
        // [driving] A drunk leaves the car, unless rebellious enough to drive
        // anyway (`citizens::wants_to_drive_drunk`), and then takes it even
        // for a short hop.
        let drunk_drive = crate::citizens::wants_to_drive_drunk(c);
        let too_drunk = c.drunk >= crate::citizens::DRUNK && !drunk_drive;
        if q.allow_car && !too_drunk && (way >= self.config.drive_threshold || drunk_drive) && self.building_lot(q.target).is_some_and(|l| l.car_segment.is_some()) {
            // [r18-motion] Up to a walk of `CAR_WALK_REACH` to it.
            // [r18-parking] That far only setting off from home (the rescue
            // for a car left away from home); from anywhere else a car
            // within `CAR_REACH`, as before: a shopper 800 m from home no
            // longer walks back past home to fetch the car.
            let from_home = c.home.and_then(|h| self.building_entrance(h)).is_some_and(|h| h.distance(q.from) < 60.0);
            let reach = if from_home { crate::world::cars::CAR_WALK_REACH } else { crate::world::cars::CAR_REACH };
            // [r22-traffic] (CL15) Only a car on a road that joins the
            // destination's: on Harvey's island city 80-90 trips a day walked
            // to a car on another island, found no way to drive and set off
            // again some other way (233 min door to door).
            let ready = self.car_ready_within(id, q.from, reach).filter(|(car, _)| {
                let from = self.vehicles.cars.get(*car).and_then(|v| v.spot()).and_then(|s| self.spot_exit(s));
                let to = self.building_lot(q.target).and_then(|l| l.car_segment);
                matches!((from, to), (Some((a, _)), Some(b)) if self.may_drive_between(a, b))
            });
            // [r26-traffic] (PT31-23) The drive as a navigation app times
            // it: its route at the roads' speeds now, to where it will
            // park (`plan_parking`: its own space, a car park with room
            // near the door, a free kerb slot, else the hunt), and the
            // walk from there. No route, no car: the trip is not offered.
            // (The town-wide "drive overhead" this replaced was two hours
            // on Harvey's DC2, poisoned by a few cars circling for hours.)
            let lots = q.purpose != Purpose::ToStop;
            // [r18-motion] Ridden to, when far and they have a bike.
            let to_car_min = |at: Vec2| {
                let d = at.distance(q.from);
                if c.owns_bike && d > crate::world::cars::RIDE_TO_CAR_OVER {
                    d * 1.2 / bike + 1.0
                } else {
                    d / walk
                }
            };
            // A drive that could not win even at its best (straight there at
            // a highway's pace, no parking) is not planned: most trips in
            // these towns are a few hundred metres, and the route search is
            // the dear part of the choice. The margin covers the day's whim
            // and what leaving the car elsewhere adds to the other ways.
            let best_other = cheapest.get();
            let hopeless = |at: Vec2| {
                let lb = to_car_min(at) + dist / (crate::traffic::HIGHWAY_SPEED * secs);
                option_cost(lb, time_w, dist / 1000.0 * 0.5, money_w, -4.0 - 8.0 * hedonism - 40.0, c.commute.pain_of(TripMode::Car)) > best_other * CAR_HOPELESS + CAR_HOPELESS_MARGIN
            };
            let drive = ready.filter(|&(_, at)| !hopeless(at)).and_then(|(car, at)| crate::prof!("car_trip_eta", self.car_trip_eta(id, car, q.target, q.to, lots, lots, fresh)).map(|(m, plan)| (car, at, m, plan)));
            if let Some((car, at, drive_min, plan)) = drive {
                let to_car = to_car_min(at);
                let minutes = to_car + drive_min + plan.minutes;
                // [taxis] With a cab to be had, fewer drunks risk the wheel.
                let bravado = if !drunk_drive {
                    0.0
                } else if self.taxis_in_service() {
                    -15.0
                } else {
                    -40.0
                };
                // [tolls] The tolls a car trip has cost lately.
                push(TripMode::Car, minutes, dist / 1000.0 * 0.5 + plan.fee + c.commute.toll_avg, -4.0 - 8.0 * hedonism + bravado, ModePlan::Car { car, at });
            }
        }
        // [passengers] A lift: family or a coworker setting off by car from
        // right here to near where this trip goes has a seat. Free, a
        // comfortable seat, and company the sociable enjoy; the drive's
        // jams and the walk from wherever they park are the same.
        if q.allow_car && dist >= self.config.drive_threshold * 0.5 {
            if let Some((driver, dest)) = self.lift_on_offer(id, q) {
                // [r26-traffic] The driver's drive as they will make it
                // (their car's route now and where they will park), then
                // the walk on from their door.
                let lift = self.citizens.get(driver).and_then(|x| x.to_car).and_then(|tc| self.car_trip_eta(driver, tc.car, tc.to, dest, true, true, fresh));
                if let Some((drive_min, plan)) = lift {
                    let minutes = drive_min + plan.minutes + from(dest) * 1.25 / walk;
                    push(TripMode::Car, minutes, 0.0, -6.0 - 6.0 * sociable, ModePlan::Lift { driver });
                }
            }
        }
        // [taxis] A cab, when a company has one on duty within reach.
        if q.allow_transit {
            if let Some(o) = self.taxi_option(id, q, false) {
                out.push(o);
            }
        }
        // [r18-motion] Their own car stands here, away from home: any other
        // way leaves it here, to be come back for.
        if let Some(at) = out.iter().find_map(|o| match o.plan {
            ModePlan::Car { at, .. } => Some(at),
            _ => None,
        }) {
            let home = c.home.and_then(|h| self.building_entrance(h));
            if home.is_some_and(|h| h.distance(at) > crate::world::cars::CAR_REACH) {
                // [r18-parking] Going home without it weighs more, and the
                // drive it will take some day anyway weighs as much as this
                // one: how bad driving has felt counts on both sides. On
                // Harvey's day-81 save the owners who rode or walked home
                // from their car felt the car at 11.6 (the bike at 1.8),
                // which at 20 a point outweighed any cost of leaving it.
                // Only for a car at hand (where the trip starts): one left
                // far off is fetched when it suits, not on the way home.
                let at_hand = at.distance(q.from) <= crate::world::cars::CAR_REACH;
                let cost = match (q.purpose == Purpose::Home, at_hand) {
                    (true, true) => crate::world::cars::LEAVE_CAR_HOME_COST + PAIN_WEIGHT * c.commute.pain_of(TripMode::Car),
                    (true, false) => crate::world::cars::LEAVE_CAR_HOME_COST,
                    _ => crate::world::cars::LEAVE_CAR_COST,
                };
                for o in out.iter_mut().filter(|o| !matches!(o.plan, ModePlan::Car { .. })) {
                    o.cost += cost;
                }
            }
        }
        // [r18-parking] Car-light neighbourhoods (dense paths, transit, few
        // car parks): their people walk, ride and take transit by habit,
        // and driving there means hunting for one of the few spaces.
        let light = {
            let home = c.home.and_then(|h| self.building_entrance(h)).map_or(0.0, |p| self.car_light_at(p));
            home * 0.6 + self.car_light_at(q.to) * 0.4
        };
        if light > 0.0 {
            for o in out.iter_mut() {
                o.cost += light
                    * match o.mode {
                        TripMode::Walk | TripMode::Bike => -LIGHT_FOOT_BONUS,
                        TripMode::Bus | TripMode::Train | TripMode::Subway | TripMode::Cable | TripMode::Ferry => -LIGHT_TRANSIT_BONUS,
                        TripMode::Car | TripMode::Taxi => LIGHT_CAR_COST,
                    };
            }
        }
        // [cable] A gondola or aerial tramway; where one is on offer, the
        // walk, the ride and the drive are reckoned the real way round the
        // water and up the hill (`cable_reprice`).
        if q.allow_transit && !self.cable.lines.is_empty() {
            if let Some(o) = self.cable_option(id, q, time_w, money_w) {
                self.cable_reprice(&mut out, q, time_w);
                out.push(o);
            }
        }
        // [ferry-islands] Across the water to (or from) an island: the
        // ferry, and no walking, riding or cab there (no way joins them).
        if q.allow_transit {
            if let Some(o) = self.ferry_option(id, q, &arrive) {
                out.retain(|o| !matches!(o.mode, TripMode::Walk | TripMode::Bike | TripMode::Taxi) && !matches!(o.plan, ModePlan::Lift { .. }));
                out.push(o);
                // [r18-ferries] Or the car across on the car ferry.
                if q.allow_car && !too_drunk {
                    if let Some((car, at)) = self.car_ready(id, q.from) {
                        if let Some(o) = self.car_ferry_option(id, q, car, at) {
                            out.push(o);
                        }
                    }
                }
            }
        }
        // [r42-transit] Every way at the pace trips by it really go.
        for o in out.iter_mut() {
            let more = o.minutes * (self.mode_pace(o.mode) - 1.0);
            o.minutes += more;
            o.cost += more * time_w;
        }
        // [r26-traffic] (PT31-23) Walking is for short trips, the bike for
        // middling ones (Harvey: "no one will walk voluntarily that long
        // they must use other forms of transit"). Past `WALK_EASY` a walk
        // grows steeply less attractive, and past `WALK_FAR`, with any
        // other way to go, it is out (kept last, should every other way
        // fall through when tried); past `BIKE_EASY` the bike likewise
        // falls off. A walk for its own sake (a stroll, a bench, the park)
        // is exempt, [r42-hkbugs] up to `WALK_FAR`: three hours across a
        // harbor to the park is no stroll.
        let leisure = is_leisure(q.purpose) && way <= WALK_FAR;
        let other_way = out.iter().any(|o| o.mode != TripMode::Walk);
        for o in out.iter_mut() {
            let extra = match o.mode {
                TripMode::Walk if !leisure => (way - WALK_EASY).max(0.0) / 100.0 * WALK_FAR_COST + if other_way && way > WALK_FAR { WALK_RULED_OUT } else { 0.0 },
                TripMode::Bike if !leisure => (way - BIKE_EASY).max(0.0) / 1000.0 * BIKE_FAR_COST,
                _ => 0.0,
            };
            o.comfort += extra;
            o.cost += extra;
        }
        out
    }

    /// [carlife] The options ranked best first, with a little day-to-day
    /// whim so habits are not clockwork.
    pub fn choose_mode(&mut self, id: CitizenId, q: &TripQuery) -> Vec<ModeOption> {
        crate::prof_scope!("choose_mode");
        let mut fresh = Vec::new();
        let mut options = self.mode_options_with(id, q, &mut fresh);
        self.keep_etas(fresh);
        for o in &mut options {
            o.cost *= self.rng.random_range(0.85..1.15f32);
        }
        // [land] A billionaire is driven, or walks a few steps with the
        // guards; never the bus, the train or a bike.
        if self.estate.is_elite(id) {
            options.retain(|o| matches!(o.mode, crate::citizens::TripMode::Car | crate::citizens::TripMode::Walk | crate::citizens::TripMode::Taxi));
            for o in &mut options {
                if o.mode == crate::citizens::TripMode::Car {
                    o.cost *= 0.2;
                }
            }
        }
        options.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        // [r31-people] A mode a chat with the mayor talked them into.
        if !self.talk_effects.nudges.is_empty() {
            self.apply_nudge(id, &mut options);
        }
        options
    }

    /// Remember which lots a journey on foot will pass; they are counted
    /// when the walker gets there.
    pub(in crate::world) fn note_footfall(&mut self, id: CitizenId, walk_nodes: &[u32]) {
        crate::prof_scope!("note_footfall");
        let lots = self.walk.lots_passed(walk_nodes);
        if let Some(c) = self.citizens.get_mut(id) {
            c.pending_footfall = lots;
        }
    }

    /// [r37-people] (audit #92) Set down at `at` (off a drone, out of a
    /// cab): walk the rest of the way to `entrance` of `target`, the
    /// pavement's footfall counted as on any leg of a trip
    /// (`add_footfall`). The one last stretch on foot.
    pub(in crate::world) fn walk_last_stretch(&mut self, id: CitizenId, at: Vec2, entrance: Vec2, target: BuildingId, purpose: Purpose) {
        let path = if at.distance(entrance) > 3.0 { self.walk_path(id, at, entrance) } else { Some((vec![entrance], Vec::new())) };
        let Some((path, nodes)) = path else {
            self.cut_off_by_water(id, at);
            return;
        };
        self.add_footfall(id, &nodes);
        let Some(x) = self.citizens.get_mut(id) else { return };
        x.pos = at;
        x.prev_pos = at;
        x.inside = None;
        x.mode = TravelMode::Walk;
        x.activity = Activity::Traveling { to: Some(target), purpose, path, idx: 0 };
    }

    /// [pt-transit] A later walk of the same journey (after a ride): its
    /// lots join the ones already noted, each counted once.
    pub(in crate::world) fn add_footfall(&mut self, id: CitizenId, walk_nodes: &[u32]) {
        let lots = self.walk.lots_passed(walk_nodes);
        if let Some(c) = self.citizens.get_mut(id) {
            for l in lots {
                if !c.pending_footfall.contains(&l) {
                    c.pending_footfall.push(l);
                }
            }
        }
    }

    /// Everyone on foot who passes a lot is a potential customer: credit
    /// the lots of the journey just completed, once.
    pub(in crate::world) fn settle_footfall(&mut self, id: CitizenId) {
        crate::prof_scope!("settle_footfall");
        let Some(c) = self.citizens.get_mut(id) else { return };
        let lots = std::mem::take(&mut c.pending_footfall);
        if lots.is_empty() {
            return;
        }
        self.economy.walk_trips_today += 1;
        self.credit_footfall(&lots, super::market::Passer::Citizen(id));
    }

    /// [r37-people] (audit #51) Someone walked past `lots`: each counts the
    /// footstep (the hour's and the day's) and [r15-money] keeps a few of
    /// them by name, to pay for what they buy. The one credit, for
    /// citizens (`settle_footfall`) and tourists alike.
    pub(in crate::world) fn credit_footfall(&mut self, lots: &[LotId], who: super::market::Passer) {
        for &lid in lots {
            if let Some(l) = self.lots.get_mut(lid) {
                l.footfall_today += 1;
                l.footfall_hour += 1;
                let seen = self.passers.entry(lid).or_default();
                if seen.len() < super::market::PASSERS_KEPT {
                    seen.push(who);
                }
            }
        }
    }

    /// The ride (or the walk along the streets) from where they are, `from`,
    /// by the street nodes `nodes`, to the door or the stop at `to`.
    /// [r40-people] None when the way from `from` to the first street (or
    /// from the last to `to`) is over open water and no walkway goes round:
    /// it kept the straight line, and people walked across the sea.
    pub(in crate::world) fn street_path(&self, nodes: &[NodeId], mode: TravelMode, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
        let up = self.up_from_the_sand(from).unwrap_or_default();
        let start = up.last().copied().unwrap_or(from);
        let mut path = self.route_path(&self.with_front_streets(nodes, start, to), mode);
        Self::trim_route_ends(&mut path, start, to);
        if let (Some(&first), Some(&last)) = (path.first(), path.last()) {
            path.splice(0..0, self.round_the_water(start, first)?);
            path.extend(self.round_the_water(last, to)?);
        }
        path.splice(0..0, up);
        path.push(to);
        if mode == TravelMode::Bike {
            self.bike_over_footbridges(&mut path);
        }
        Some(path)
    }

    /// [r45-crowd] Who sets out from the sand of a beach under the street
    /// goes up to it by the boardwalk and the steps (`beach_steps`), as on
    /// foot. (Rides took the straight line to the street, and climbed through
    /// the air over the sand and through the wall, theirs or another's.)
    fn up_from_the_sand(&self, from: Vec2) -> Option<Vec<Vec2>> {
        let on_the_sand = |x: &&(LotId, crate::walk::Flight)| {
            let (a, down) = (x.1.a, (x.1.b - x.1.a).normalize_or_zero());
            (from - a).dot(down) > 1.0 && self.lots.get(x.0).is_some_and(|l| crate::zoning::point_in_polygon(from, &l.polygon))
        };
        let (_, steps) = self.walk.steps.all().iter().find(on_the_sand)?;
        // To the sidewalk before them, not to the top step: from there the
        // ride went aslant through the wall beside it.
        let out = (steps.a - steps.b).normalize_or_zero();
        let mut way = self.walk.route(from, steps.a + out)?.0;
        if way.last().is_none_or(|p| (*p - steps.a).dot(out) < 0.0) {
            way.push(steps.a + out);
        }
        Some(way)
    }

    /// [r45-crowd] The street nodes `nodes` of a way from the door at `from`
    /// to the one at `to`, and at either end the far node of the street the
    /// door is on when the route does not come along it: its line is kept to
    /// the door. (From the last corner a rider went straight to the door, a
    /// block on: slantwise through the lane, in the cars' way all along it.)
    fn with_front_streets(&self, nodes: &[NodeId], from: Vec2, to: Vec2) -> Vec<NodeId> {
        let front = |n: NodeId, next: Option<NodeId>, door: Vec2| {
            let at = self.roads.node(n).pos;
            let ways = self.roads.neighbors(n).filter(|(o, s)| Some(*o) != next && self.roads.segment(*s).is_street() && self.roads.segment(*s).walkable());
            let abreast = ways.filter_map(|(o, _)| {
                let line = self.roads.node(o).pos - at;
                let t = (door - at).dot(line) / line.length_squared().max(1.0);
                let off = (at + line * t).distance(door);
                (t > 0.0 && t < 1.0 && off < ABREAST).then_some((off, o))
            });
            // (Not when it is the route's own first street that passes by.)
            let own = next.map_or(f32::INFINITY, |o| {
                let line = self.roads.node(o).pos - at;
                let t = (door - at).dot(line) / line.length_squared().max(1.0);
                if t > 0.0 && t < 1.0 { (at + line * t).distance(door) } else { f32::INFINITY }
            });
            abreast.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).filter(|x| x.0 < own).map(|x| x.1)
        };
        let (Some(&first), Some(&last)) = (nodes.first(), nodes.last()) else { return Vec::new() };
        let k = nodes.len();
        let start = front(first, nodes.get(1).copied(), from);
        let end = front(last, k.checked_sub(2).map(|i| nodes[i]), to);
        if k == 1 && start.is_some() && start == end {
            // Both doors on one street: along it, whichever way that is.
            let far = start.unwrap_or(first);
            let line = self.roads.node(far).pos - self.roads.node(first).pos;
            return if (to - from).dot(line) > 0.0 { vec![first, far] } else { vec![far, first] };
        }
        start.into_iter().chain(nodes.iter().copied()).chain(end).collect()
    }

    /// [r39-people] (PT31-7, Harvey: "this person just rode their bike over
    /// the water! no way!") A route along the streets starts at a street,
    /// and the leg to it from where someone is was the straight line: off a
    /// bench out on a pier, over the water. The way by the walkways from `a`
    /// to `b` where the straight one is wet; nothing where it is dry.
    /// [r40-people] None where it is wet and no walkway goes round.
    /// Someone stranded (`ashore_from`) makes for the walkways first.
    pub(in crate::world) fn round_the_water(&self, a: Vec2, b: Vec2) -> Option<Vec<Vec2>> {
        if !self.wet_between(a, b) {
            return Some(Vec::new());
        }
        if let Some((pts, _)) = self.walk.route(a, b) {
            return Some(pts);
        }
        let shore = self.ashore_from(a, Some(b))?;
        let mut pts = vec![shore];
        pts.extend(self.round_the_water(shore, b)?);
        Some(pts)
    }

    /// [r40-people] Someone whose walk on from `at` would be over open water
    /// with no walkway round: they stay this side, at `at`, and think again
    /// in a while (by ferry, another way, or not at all).
    pub(in crate::world) fn cut_off_by_water(&mut self, id: CitizenId, at: Vec2) {
        let tick = self.clock.tick;
        let Some(x) = self.citizens.get_mut(id) else { return };
        x.pos = at;
        x.prev_pos = at;
        x.inside = None;
        x.mode = TravelMode::Walk;
        x.to_car = None;
        x.transit = None;
        x.activity = Activity::Idle;
        x.thought = "No way across the water from here.".to_string();
        x.next_decision_tick = tick + CUT_OFF_RETHINK;
        let home = x.home.and_then(|h| self.building_entrance(h));
        self.wade_ashore(id, home);
    }

    /// [r40-people] (review) Someone out in open water with nowhere to go
    /// from there (`ashore_from`): they wade to the nearest walkway, and
    /// think again there.
    /// True when they set off.
    fn wade_ashore(&mut self, id: CitizenId, toward: Option<Vec2>) -> bool {
        let Some(c) = self.citizens.get(id).filter(|c| c.inside.is_none()) else { return false };
        let Some(shore) = self.ashore_from(c.pos, toward) else { return false };
        self.make_for(id, shore);
        true
    }

    /// [r42-hkbugs] `id` is off whatever trip they were on (the ride, the car
    /// they were walking to) and walks straight to `at`, bound for nowhere;
    /// they think again there.
    pub(in crate::world) fn make_for(&mut self, id: CitizenId, at: Vec2) {
        let c = &mut self.citizens[id];
        c.mode = TravelMode::Walk;
        c.to_car = None;
        c.transit = None;
        c.activity = Activity::Traveling { to: None, purpose: Purpose::Wander, path: vec![at], idx: 0 };
    }

    /// [r42-hkbugs] What a leg is for: one to a pier or a works boat's quay
    /// is for whatever lies over the water (home, a shift).
    fn trip_for(&self, id: CitizenId, purpose: Purpose) -> Purpose {
        if purpose != Purpose::ToStop {
            return purpose;
        }
        let ferry = self.ports.to_pier.iter().find(|t| t.citizen == id).map(|t| t.purpose);
        ferry.or_else(|| self.boats.crew_rides.iter().find(|r| r.citizen == id).map(|r| r.purpose)).unwrap_or(purpose)
    }

    /// [r42-hkbugs] (B14) `id` stays where they are: `far` meters on foot
    /// is the only way to where they were going. Someone who could not get
    /// to work `NO_WAY_TO_WORK` shifts running gives the job up, for one
    /// they can get to (`job_search`, nearest first).
    ///
    /// Someone refused on the way (the car was not where they left it, the
    /// bus or the cab never came) is on no trip any more: idle where they
    /// stand, and home from there with the next tick (`home_for_want_of_a_way`).
    /// Left as they were, they counted as still walking to work, and stood
    /// at the door a minute later, 3.7 km on; or waited at the stop for a
    /// bus they had given up on, refused again every 90 minutes.
    fn stay_for_want_of_a_way(&mut self, id: CitizenId, purpose: Purpose, far: f32) {
        self.vehicles.stats.stayed_no_way_today += 1;
        let (tick, today) = (self.clock.tick, self.clock.day());
        let c = &mut self.citizens[id];
        c.thought = format!("{:.1} km on foot, and no car, no bus, no cab. Not today.", far * crate::walk::USUAL_DETOUR / 1000.0);
        c.next_decision_tick = c.next_decision_tick.max(tick + STAY_AFTER_NO_WAY);
        if c.inside.is_none() && !matches!(c.activity, Activity::AtHome | Activity::Working | Activity::Sitting { .. } | Activity::Visiting(_)) {
            c.activity = Activity::Idle;
            c.mode = TravelMode::Walk;
            c.pending_footfall.clear();
            c.commute.mode = None;
            if c.home.is_some() {
                c.commute.no_way_home = true;
                c.next_decision_tick = tick + 1;
            }
        }
        // The crossing this was the way to is off too.
        self.ports.to_pier.retain(|t| t.citizen != id);
        if purpose != Purpose::Work {
            return;
        }
        let c = &mut self.citizens[id];
        if c.commute.no_way_day != today + 1 {
            c.commute.no_way_shifts = if c.commute.no_way_day == today { c.commute.no_way_shifts + 1 } else { 1 };
            c.commute.no_way_day = today + 1;
        }
        if c.commute.no_way_shifts < NO_WAY_TO_WORK {
            return;
        }
        c.commute.no_way_shifts = 0;
        if let Some(w) = c.work {
            let name = self.buildings.get(w).map_or_else(String::new, |b| b.name.clone());
            self.leave_job(id, w, Some(format!("No way to get to {name} but hours on foot. Gave the job up for something nearer.")));
        }
    }

    /// [r42-hkbugs] Home, for someone out in the street who could not go on
    /// (`stay_for_want_of_a_way`): however far, going home is never refused.
    /// True when they set off.
    pub(in crate::world) fn home_for_want_of_a_way(&mut self, id: CitizenId) -> bool {
        let c = &mut self.citizens[id];
        if !std::mem::take(&mut c.commute.no_way_home) || c.inside.is_some() {
            return false;
        }
        c.next_decision_tick = self.clock.tick + CUT_OFF_RETHINK;
        let home = c.home;
        self.travel_to(id, home, Purpose::Home);
        self.citizens[id].activity.is_traveling()
    }

    /// [r40-people] The walk from `from` to `to`: along the walkways where
    /// they lead there (the points, ending at `to`, and the walk nodes),
    /// else the straight line where it is dry. None where that line is over
    /// open water: nobody walks across the sea.
    /// Someone stranded (`ashore_from`) makes for the walkways first, and
    /// walks on from there. [r45-crowd] On their own side of the street
    /// (`hand_of`) to a stop and from a car as on any walk.
    pub(in crate::world) fn walk_path(&self, id: CitizenId, from: Vec2, to: Vec2) -> Option<(Vec<Vec2>, Vec<u32>)> {
        let how = crate::walk::Manner { jaywalk: false, hand: Some(self.hand_of(id)) };
        if let Some((mut pts, nodes)) = self.walk.route_with(from, to, how) {
            pts.push(to);
            return Some((pts, nodes));
        }
        if !self.wet_between(from, to) {
            return Some((vec![to], Vec::new()));
        }
        let shore = self.ashore_from(from, Some(to))?;
        let (mut pts, nodes) = self.walk_path(id, shore, to)?;
        pts.insert(0, shore);
        Some((pts, nodes))
    }

    /// Is there open water on the straight line from `a` to `b`?
    fn wet_between(&self, a: Vec2, b: Vec2) -> bool {
        if self.landscape.is_flat() {
            return false;
        }
        let n = (a.distance(b) / 4.0).ceil() as usize;
        (1..n).any(|i| self.open_water_at(a.lerp(b, i as f32 / n as f32)))
    }

    /// [r40-people] Is `p` open water (below the water line)?
    pub(in crate::world) fn open_water_at(&self, p: Vec2) -> bool {
        !self.landscape.is_flat() && self.landscape.is_water(p) && self.ground_height(p) < crate::landscape::WATER_LEVEL
    }

    /// [r40-people] (review) Someone stranded where no walkway reaches:
    /// out in open water on no walkway, deck or pier, or off the walk grid
    /// altogether (DC2 at day 68: ten people in the sea and a dozen on the
    /// bank beyond the east end of the line, all left there by round 39's
    /// trains running off the map). The rule against walking over the
    /// water kept them there all day ("No way through"). Where they make
    /// for, the straight way: the nearest walk node from which the walkways
    /// lead on to `toward` (any, if none does). None for anyone else.
    pub(in crate::world) fn ashore_from(&self, p: Vec2, toward: Option<Vec2>) -> Option<Vec2> {
        let adrift = self.open_water_at(p) && self.walk.nearest(p, ON_A_WALKWAY).is_none() && self.ground.decks_at(p).is_empty() && self.pier_deck_at(p).is_none();
        if !adrift && self.walk.nearest(p, OFF_THE_GRID).is_some() {
            return None;
        }
        let comp = toward.and_then(|q| self.walk_comp_at(q));
        let joined = |i: u32| comp.is_none_or(|k| self.walk.component(i) == Some(k));
        let node = self.walk.nearest_matching(p, f32::INFINITY, joined).or_else(|| self.walk.nearest_matching(p, f32::INFINITY, |_| true))?;
        Some(self.walk.nodes[node as usize].pos)
    }

    /// Route along the right-hand side of each leg: walkers in the middle
    /// of the sidewalk, bikes on the road shoulder; both a little right of the
    /// middle of a path.
    ///
    /// [trip-review] Through a junction (a node of three or more ways) the
    /// ride is a curve: the way in ends level with the junction's radius
    /// (the widest street's half width and a metre, inside the zebra, so a
    /// rider still meets the crosswalk on the straight and stops at its
    /// line), the way out starts as far along it, and between them a
    /// quadratic curve whose control point is the corner where the two
    /// kerb lines meet, or, where that corner lies behind the way in or
    /// past the way out (nearly straight on between ways of different
    /// widths, a sharp turn, a street onto a path), a cubic one leaving
    /// along the way in and arriving along the way out. Joining the pieces
    /// at that corner alone sent a rider forward past the junction and
    /// back, or sideways a few metres in its middle: Harvey saw the bikes
    /// zig-zag through junctions, and with the heading taken from the leg
    /// being ridden, a bike caught on a short back leg at the end of a tick
    /// spun round for a frame. A plain bend of one street (two ways at the
    /// node) keeps its corner, unless that corner is out of order too.
    /// Short pieces beside a junction (`SHORT_PIECE`) are taken in with it.
    ///
    /// [r45-crowd] A sharp turn to the right, from one street into the next
    /// around the tip of the block between them, goes around that tip, where
    /// the two lines meet. On into the junction and back out it crossed its
    /// own line, and once nobody rode through anybody the riders of the one
    /// ride stood in each other's way for good (DC2's (183,25): a thousand).
    pub(in crate::world) fn route_path(&self, nodes: &[NodeId], mode: TravelMode) -> Vec<Vec2> {
        if nodes.len() < 2 {
            return nodes.iter().map(|&n| self.roads.node(n).pos).collect();
        }
        // Each piece of street as a line offset to its kerb side, then
        // joined at the corner where one piece's line meets the next. Ending
        // one piece level with the junction's centre and starting the next
        // from there sent a turning rider (or walker) through the middle of
        // the road: on a right turn, back across the lanes they came in on.
        let mut pieces: Vec<(Vec2, Vec2)> = Vec::with_capacity(nodes.len());
        for w in nodes.windows(2) {
            let a = self.roads.node(w[0]).pos;
            let b = self.roads.node(w[1]).pos;
            let d = (b - a).normalize_or_zero();
            let right = Vec2::new(-d.y, d.x);
            let sid = self.roads.neighbors(w[0]).find(|(n, _)| *n == w[1]).map(|(_, sid)| sid);
            let seg = sid.map(|sid| self.roads.segment(sid));
            let hw = seg.map_or(5.0, |s| s.half_width());
            let offset = match (seg.map_or(RoadKind::Street, |s| s.kind), mode) {
                (RoadKind::Street, TravelMode::Walk) => hw + crate::zoning::SIDEWALK * 0.55,
                // [r18-bikes] Against a one-way street's traffic the rider
                // keeps to the pavement (it used to ride the wrong way up
                // the far kerb).
                (RoadKind::Street, TravelMode::Bike) if seg.is_some_and(|s| crate::roads::RoadNetwork::against_one_way(s, w[0])) => hw + crate::zoning::SIDEWALK * 0.35,
                (RoadKind::Street, TravelMode::Bike) if sid.is_some_and(|sid| self.kerb_parking(sid)) => hw - BESIDE_PARKED,
                (RoadKind::Street, TravelMode::Bike) => hw - crate::roads::SHOULDER * 0.5,
                (RoadKind::Path, TravelMode::Walk) => 0.6,
                (RoadKind::Path, TravelMode::Bike) => PATH_LINE,
                (RoadKind::Rail, _) => 0.0,
            };
            let off = right * offset;
            pieces.push((a + off, b + off));
        }
        let mut out: Vec<Vec2> = Vec::with_capacity(pieces.len() * 2 + 1);
        out.push(pieces[0].0);
        let ways = |n: NodeId| self.roads.neighbors(n).filter(|(_, s)| !self.roads.segment(*s).is_rail()).count();
        let len = |k: usize| pieces[k].0.distance(pieces[k].1);
        let last_inner = nodes.len() - 2;
        let mut j = 1;
        while j <= last_inner {
            // [trip-review] A junction whose arms are cut short (a divided
            // road's two carriageways, a stub of a few metres between two
            // nodes, a footpath's end beside the junction) is one junction
            // to a rider: the pieces shorter than `SHORT_PIECE` next to a
            // junction are ridden as one curve from the way into the first
            // node to the way out of the last. Their kerb lines, offset
            // further than the pieces are long, crossed in nonsense order.
            let j0 = j;
            let mut m = j;
            let mut run = 0.0;
            while m < last_inner && len(m) < SHORT_PIECE && (ways(nodes[m]) >= 3 || ways(nodes[m + 1]) >= 3) && run + len(m) < SHORT_RUN {
                run += len(m);
                m += 1;
            }
            let ((p0, p1), (q0, q1)) = (pieces[j0 - 1], pieces[m]);
            let (d, e) = ((p1 - p0).normalize_or_zero(), (q1 - q0).normalize_or_zero());
            let (first, end) = (self.roads.node(nodes[j0]).pos, self.roads.node(nodes[m]).pos);
            let centre = (first + end) * 0.5;
            let reach = p1.distance(first).max(q0.distance(end)) * 3.0 + 2.0 + run;
            let cross = d.perp_dot(e);
            // The corner, unless the pieces run (nearly) straight on or back
            // the way they came, or it lies implausibly far off the junction.
            let around_a_tip = cross > 0.0 && d.dot(e) < 0.0;
            let corner = (cross.abs() > 0.05).then(|| p1 + d * (q0 - p1).perp_dot(e) / cross).filter(|c| c.distance(centre) < reach || around_a_tip);
            let last = *out.last().unwrap_or(&p0);
            // [trip-review] In order: ahead of where the ride got to on the
            // way in, and short of the way out's far end.
            let ordered = |c: Vec2| (c - last).dot(d) > 0.05 && (q1 - c).dot(e) > 0.05;
            let junction = (j0..=m).any(|x| ways(nodes[x]) >= 3);
            let shift = (q0 - p1).perp_dot(d).abs();
            j = m + 1;
            if !junction {
                // A plain bend of one street: its corner.
                match corner {
                    Some(c) if ordered(c) => {
                        out.push(c);
                        continue;
                    }
                    None if p1.distance(q0) < 0.3 => {
                        out.push(p1);
                        continue;
                    }
                    _ => {}
                }
            } else if cross.abs() < 0.14 && d.dot(e) > 0.0 && shift < 0.3 {
                // Straight over on ways of one width: nothing to bend.
                if m == j0 && (p1 - last).dot(d) > 0.05 {
                    out.push(p1);
                }
                continue;
            }
            // The curve's ends: a junction's radius back along the way in
            // and out along the way out (a plain bend: a few metres), never
            // more than 45% of either piece.
            let radius = |n: NodeId| if ways(n) >= 3 { self.roads.streets_at(n).map(|s| self.roads.segment(s).half_width()).fold(0.0, f32::max) + 1.0 } else { 3.0 };
            let r_in = radius(nodes[j0]).min(p0.distance(p1) * 0.45);
            let r_out = radius(nodes[m]).min(q0.distance(q1) * 0.45);
            let mut from = p1 - d * r_in;
            if (from - last).dot(d) <= 0.05 {
                from = last;
            }
            let mut to = q0 + e * r_out;
            if let Some(c) = corner.filter(|&c| cross > 0.0 && ordered(c) && ((c - from).dot(d) <= 0.05 || (to - c).dot(e) <= 0.05)) {
                from = c - d * TIP_EASE.min((c - last).dot(d) * 0.5).max((c - from).dot(d));
                to = c + e * TIP_EASE.min((q1 - c).dot(e) * 0.5).max((to - c).dot(e));
            }
            let turn = d.angle_to(e).abs();
            let control = corner.filter(|&c| (c - from).dot(d) > 0.05 && (to - c).dot(e) > 0.05);
            if from.distance(last) > 0.05 {
                out.push(from);
            }
            // [r27-crossings] A two-stage left turn at a big signalled
            // junction (Berlin, Montreal): straight over on the way in's
            // green to the turn box on the far side, beside the bike line,
            // then on along the way out on its green
            // (`World::turn_box`, `crate::world::riders::TURN_BOX_SHIFT_M`).
            if mode == TravelMode::Bike && m == j0 {
                if let Some(c) = control.filter(|_| self.two_stage_left(nodes[j0], nodes[j0 - 1], nodes[j0 + 1], d, e)) {
                    out.push(c + Vec2::new(-d.y, d.x) * crate::world::riders::TURN_BOX_SHIFT_M);
                    out.push(to);
                    continue;
                }
            }
            match control {
                Some(c) => {
                    // A turn: the quadratic through the corner turns one
                    // way only, never back.
                    let steps = ((turn.to_degrees() / 15.0).ceil() as usize).clamp(2, 8);
                    for k in 1..steps {
                        let t = k as f32 / steps as f32;
                        let u = 1.0 - t;
                        out.push(from * (u * u) + c * (2.0 * u * t) + to * (t * t));
                    }
                }
                // A hairpin whose ends nearly meet: a sharp corner (a curve
                // between them would be a little loop).
                None if from.distance(to) < 2.0 => {}
                None => {
                    // Leave along the way in, arrive along the way out.
                    let k = from.distance(to) * 0.4;
                    let (c1, c2) = (from + d * k, to - e * k);
                    let steps = ((turn.to_degrees().max(30.0) / 15.0).ceil() as usize).clamp(3, 10);
                    for s in 1..steps {
                        let t = s as f32 / steps as f32;
                        let u = 1.0 - t;
                        out.push(from * (u * u * u) + c1 * (3.0 * u * u * t) + c2 * (3.0 * u * t * t) + to * (t * t * t));
                    }
                }
            }
            out.push(to);
        }
        out.push(pieces[pieces.len() - 1].1);
        out
    }

    /// [trip-review] A ride (or a walk along the streets) set off by going
    /// to the first node of its route, even where that node lay behind the
    /// door along the street it fronts, and back past the door again; and
    /// at the far end on to the destination's access node (the nearer end
    /// of its front street, up to half a block on) and back to the door.
    /// Harvey's cyclists rode up to 98 m past and back. Where the door
    /// lies abreast of the first leg (the last), the route starts (ends)
    /// level with it on that leg. [r46-fix] And where it lies past that leg,
    /// beside the corner the route turns at next, it goes on from there. (It
    /// went back to the start of the block and came by the door again.)
    pub(in crate::world) fn trim_route_ends(path: &mut Vec<Vec2>, start: Vec2, end: Vec2) {
        let past = |p: Vec2, a: Vec2, b: Vec2| (p - b).dot(b - a) >= 0.0 && p.distance(b) < ABREAST;
        while path.len() >= 2 && past(start, path[0], path[1]) {
            path.remove(0);
        }
        while path.len() >= 2 && past(end, path[path.len() - 1], path[path.len() - 2]) {
            path.pop();
        }
        let abreast = |p: Vec2, a: Vec2, b: Vec2| -> Option<Vec2> {
            let ab = b - a;
            let len2 = ab.length_squared();
            if len2 < 1.0 {
                return None;
            }
            let t = (p - a).dot(ab) / len2;
            let at = a + ab * t;
            (t > 0.0 && t < 1.0 && at.distance(p) < ABREAST).then_some(at)
        };
        // [r45-crowd] A route of one leg: both doors along it, or one.
        if let [a, b] = path[..] {
            match (abreast(start, a, b), abreast(end, a, b)) {
                (Some(p), Some(q)) if (q - p).dot(b - a) > 0.0 => (path[0], path[1]) = (p, q),
                (Some(p), None) => path[0] = p,
                (None, Some(q)) => path[1] = q,
                _ => {}
            }
        }
        if path.len() >= 3 {
            if let Some(at) = abreast(start, path[0], path[1]) {
                path[0] = at;
            }
        }
        let n = path.len();
        if n >= 3 {
            if let Some(at) = abreast(end, path[n - 2], path[n - 1]) {
                path[n - 1] = at;
            }
        }
    }
}

/// As far off a street's line a door along it is at the most, at the back of
/// the widest sidewalk, meters.
const ABREAST: f32 = 25.0;

/// [r26-traffic] A drive whose best case costs more than this times the
/// best other way, and this many points on, is not planned (no route
/// search): the day's whim (0.85-1.15) and leaving the car elsewhere (up
/// to `LEAVE_CAR_HOME_COST` and the car's pain) could not turn it round.
const CAR_HOPELESS: f32 = 1.4;
const CAR_HOPELESS_MARGIN: f32 = 60.0;

/// [r26-traffic] (PT31-23) A walk longer than this (crow metres) grows
/// steeply less attractive: `WALK_FAR_COST` cost points every 100 m on.
pub const WALK_EASY: f32 = 1000.0;
pub const WALK_FAR_COST: f32 = 15.0;
/// [r26-traffic] Past this a walk is out when any other way exists
/// (`WALK_RULED_OUT` on its cost: last, kept only for when every other
/// way falls through), and with none the trip is not made, except home.
/// [r42-hkbugs] Crow meters (`World::on_foot`: 2.5 km as walked, half an
/// hour's walk and 7.7 hours by the game's clock; it was 3 km, 11.6 hours).
pub const WALK_FAR: f32 = 2000.0;
pub const WALK_RULED_OUT: f32 = 10_000.0;
/// [r26-traffic] A ride longer than this falls off: `BIKE_FAR_COST` cost
/// points every kilometre on.
pub const BIKE_EASY: f32 = 5000.0;
pub const BIKE_FAR_COST: f32 = 40.0;
/// [r26-traffic] Clock minutes before someone who gave up an outing for
/// want of a way to get there thinks of going out again.
const STAY_AFTER_NO_WAY: u64 = 90;

/// [r26-traffic] A walk or ride for its own sake: a stroll, a bench, the
/// park. No distance makes these less attractive.
pub fn is_leisure(p: Purpose) -> bool {
    matches!(p, Purpose::Wander | Purpose::Sit | Purpose::Visit(LandUse::Park))
}

/// [r42-hkbugs] Days running someone could not get to work before they give
/// the job up (`World::stay_for_want_of_a_way`).
const NO_WAY_TO_WORK: u8 = 2;

/// [r18-parking] What a fully car-light neighbourhood takes off a walk or a
/// ride, off transit, and adds to a drive (cost points, about minutes).
pub const LIGHT_FOOT_BONUS: f32 = 8.0;
pub const LIGHT_TRANSIT_BONUS: f32 = 5.0;
pub const LIGHT_CAR_COST: f32 = 12.0;
