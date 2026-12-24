//! Buses: depots, routes and stops, dispatch and the bus loop.

use super::*;
use crate::timetable::{self, Kind};

/// [services] How near its depot's driveway a bus going home must stand to
/// be in (metres): farther, it drives there first.
const DEPOT_REACH: f32 = 25.0;

/// [r42-transit] How much further than to the curb across the street a bus
/// must drive to the curb clicked before a new stop goes across
/// (`World::stop_for_line`), meters.
const CURB_SAVES: f32 = 150.0;

impl World {
    /// Place a bus depot on a lot with street access. Whatever grew there
    /// is bought out and pulled down, as for every civic structure.
    pub fn build_depot(&mut self, lot_id: LotId) -> Result<BuildingId, String> {
        let lot = self.lots.get(lot_id).ok_or("no such lot")?;
        if let Some(b) = lot.building.and_then(|b| self.buildings.get(b)) {
            if Self::is_civic_structure(b) {
                return Err(format!("{} stands there; bulldoze it first", b.name));
            }
        }
        if lot.landlocked || !lot.car_access() {
            return Err("a depot needs a street".into());
        }
        if self.under_facility(lot.center) {
            return Err("that ground belongs to a station or yard".into());
        }
        // [free-placement] Any zone, or none: only park land is kept.
        if !crate::services::Placeable::BusDepot.allowed_on(lot.land_use) {
            return Err("that is park land: rezone it for building first (an unzoned park stays a park) before putting a depot there".into());
        }
        if lot.area() < transit::DEPOT_MIN_AREA {
            return Err(format!("too small: a depot needs {:.0} m²", transit::DEPOT_MIN_AREA));
        }
        // [r42-hkbugs] (B11) With what stands there, bought out.
        if let Some(why) = self.cannot_pay("bus depot", transit::DEPOT_COST, &self.buy_outs_on([lot_id])) {
            return Err(why);
        }
        self.take_over_lot(lot_id, "bus depot")?;
        self.economy.debit_item(Flow::Construction, transit::DEPOT_COST, Item::Named("bus depot".into()));
        let name = format!("Depot {}", self.rng.random_range(1..20));
        let id = self.place_special(lot_id, name, transit::DEPOT_JOBS, 0, |b| b.depot = true);
        // [r19-civic] It goes up as a building site first.
        self.start_civic_site(id);
        Ok(id)
    }

    pub fn add_bus_route(&mut self) -> RouteId {
        self.transit.new_route()
    }

    /// Append a stop to a line, snapped to the nearest street (or onto
    /// another line's stop, when the click is on one: lines share stops).
    pub fn add_bus_stop(&mut self, route: RouteId, p: Vec2) -> Result<usize, String> {
        let n = self.transit.routes.get(route).ok_or("no such line")?.stops.len();
        self.insert_bus_stop(route, Some(n), p)
    }

    /// [pt-transit] Put a stop for a click at `p` into a line: at `at`
    /// (0 before the first, the number of stops after the last), or, with
    /// no `at`, where it belongs along the loop (`bus_edit::insert_index`).
    /// Snapped like `add_bus_stop`. Buses, leg timings and riders bound for
    /// later stops shift up with the list. The index it took.
    pub fn insert_bus_stop(&mut self, route: RouteId, at: Option<usize>, p: Vec2) -> Result<usize, String> {
        let (stop, first) = self.stop_for_line(route, at, p).ok_or_else(|| transit::stop_refusal(&self.roads, p))?;
        // [r42-transit] The line's only stop so far, across the street.
        if let Some(f) = first {
            if let Some(r) = self.transit.routes.get_mut(route) {
                r.stops[0] = BusStop { stats: r.stops[0].stats, ..f };
            }
        }
        self.put_bus_stop(route, at, stop)
    }

    /// [r42-transit] The stop a click at `p` puts into line `route` (at `at`,
    /// as `insert_bus_stop`): the stop of another line clicked, else at the
    /// curb clicked, unless the bus would drive `CURB_SAVES` further to reach
    /// it (and the stop after it) than to the curb across the street: then
    /// that one, on the side the line drives. With it, the same for the
    /// line's first stop, which was put down before the line had a
    /// direction. A stop dragged onto a curb (`move_bus_stop`) stays there.
    pub fn stop_for_line(&self, route: RouteId, at: Option<usize>, p: Vec2) -> Option<(BusStop, Option<BusStop>)> {
        let clicked = self.transit.stop_for_click(&self.roads, p)?;
        let r = self.transit.routes.get(route)?;
        let n = r.outbound_len();
        let shared = self.transit.routes.iter().any(|(id, o)| id != route && o.stops.iter().any(|s| s.pos.distance(clicked.pos) < 0.5));
        if n == 0 || shared {
            return Some((clicked, None));
        }
        let across = |s: &BusStop| s.far_kerb(&self.roads).map(|f| BusStop { back: false, ..f });
        let meters = |a: &BusStop, b: &BusStop| {
            let net = &self.traffic.net;
            net.find_bus_leg(a.segment, a.pos, b.segment, b.pos).map_or(f32::INFINITY, |((l, s0, s1), _)| net.route_metres(&l, s0, s1, 0.0))
        };
        if n == 1 {
            let from: Vec<BusStop> = std::iter::once(r.stops[0]).chain(across(&r.stops[0])).collect();
            let to: Vec<BusStop> = std::iter::once(clicked).chain(across(&clicked)).collect();
            let mut best = (meters(&from[0], &to[0]), 0, 0);
            for (i, a) in from.iter().enumerate() {
                for (j, b) in to.iter().enumerate().filter(|&(j, _)| i + j > 0) {
                    let m = meters(a, b);
                    if m + CURB_SAVES < best.0 {
                        best = (m, i, j);
                    }
                }
            }
            return Some((to[best.2], (best.1 == 1).then(|| from[1])));
        }
        let legs: &[Vec<Vec2>] = if r.two_way { &[] } else { &r.legs };
        let idx = at.unwrap_or_else(|| bus_edit::insert_index(&r.stops[..n].iter().map(|s| s.pos).collect::<Vec<_>>(), legs, clicked.pos)).min(n);
        let before = if idx > 0 { Some(r.stops[idx - 1]) } else { None };
        // (The leg home from the last stop of a loop says nothing yet.)
        let after = if idx < n { Some(r.stops[idx]) } else { None };
        let drive = |s: &BusStop| before.map_or(0.0, |b| meters(&b, s)) + after.map_or(0.0, |a| meters(s, &a));
        let stop = across(&clicked).filter(|o| drive(o) + CURB_SAVES < drive(&clicked)).unwrap_or(clicked);
        Some((stop, None))
    }

    /// [lines] Give a line a stop at the very kerb another line's stop
    /// `from` is at, so riders change there; at `at` or where it belongs.
    pub fn share_bus_stop(&mut self, route: RouteId, from: (RouteId, usize), at: Option<usize>) -> Result<usize, String> {
        let src = self.transit.routes.get(from.0).and_then(|r| r.stops.get(from.1)).ok_or("no such stop")?;
        let stop = BusStop { segment: src.segment, pos: src.pos, stats: transit::StopStats::default(), back: false };
        self.put_bus_stop(route, at, stop)
    }

    fn put_bus_stop(&mut self, route: RouteId, at: Option<usize>, stop: BusStop) -> Result<usize, String> {
        let r = self.transit.routes.get_mut(route).ok_or("no such line")?;
        if r.stops.iter().any(|s| s.pos.distance(stop.pos) < 3.0) {
            return Err("this line stops there already".into());
        }
        let was = r.stops.len();
        // [w1] A two-way line takes new stops on its way out; its way back
        // follows them (`resync_two_way`).
        let idx = if r.two_way {
            let out = r.outbound_len();
            at.unwrap_or_else(|| bus_edit::insert_index(&r.stops[..out].iter().map(|s| s.pos).collect::<Vec<_>>(), &[], stop.pos)).min(out)
        } else {
            at.unwrap_or_else(|| bus_edit::insert_index(&r.stops.iter().map(|s| s.pos).collect::<Vec<_>>(), &r.legs, stop.pos)).min(was)
        };
        r.stops.insert(idx, stop);
        // The stop before now drives to the new one.
        let n = r.stops.len();
        if n > 1 {
            r.stops[(idx + n - 1) % n].stats.forget_leg();
        }
        if idx < was {
            self.stop_inserted(route, idx);
        }
        self.resync_two_way(route);
        self.transit.refresh_legs(&self.traffic.net);
        Ok(idx)
    }

    /// [w1] Run line `route` both ways (out along its stops and back along
    /// the far kerbs of the same streets) or round its loop one way. The
    /// way back's stops are made, and kept in step, from the stops on the
    /// way out (`BusStop::far_kerb`): the end stops are served once, the
    /// bus turning there.
    pub fn set_bus_route_two_way(&mut self, route: RouteId, on: bool) -> Result<(), String> {
        let r = self.transit.routes.get_mut(route).ok_or("no such line")?;
        if r.two_way == on {
            return Ok(());
        }
        r.two_way = on;
        self.resync_two_way(route);
        self.transit.refresh_legs(&self.traffic.net);
        self.transit.version += 1;
        Ok(())
    }

    /// [w1] For a stop on a two-way line's way back, the stop on the way out
    /// it mirrors.
    pub fn bus_stop_twin(&self, route: RouteId, idx: usize) -> Option<usize> {
        let r = self.transit.routes.get(route)?;
        let s = r.stops.get(idx).filter(|s| s.back)?;
        let out = r.outbound_len();
        r.stops[..out].iter().position(|o| o.far_kerb(&self.roads).is_some_and(|f| f.pos.distance(s.pos) < 1.0))
    }

    /// [w1] Make a line's way back match its way out: none on a one-way
    /// line; on a two-way line the far kerb of every stop out but the two
    /// ends, in reverse order. Stops on the way back that stay where they
    /// were keep their figures; buses and riders bound for one that goes
    /// are dealt with as for any stop removed.
    pub(super) fn resync_two_way(&mut self, route: RouteId) {
        let Some(r) = self.transit.routes.get(route) else { return };
        let out = r.outbound_len();
        // A far kerb the line already stops at on its way out is not made
        // twice (a loop drawn out and back along one street).
        let want: Vec<BusStop> = if r.two_way && out >= 3 {
            (1..out - 1).rev().filter_map(|k| r.stops[k].far_kerb(&self.roads)).filter(|f| !r.stops[..out].iter().any(|o| o.pos.distance(f.pos) < 3.0)).collect()
        } else {
            Vec::new()
        };
        let have: Vec<BusStop> = r.stops[out..].to_vec();
        if want.len() == have.len() && want.iter().zip(&have).all(|(a, b)| a.pos.distance(b.pos) < 0.5 && a.segment == b.segment) {
            return;
        }
        // Take the old way back off, last first.
        for idx in (out..out + have.len()).rev() {
            self.transit.routes[route].stops.remove(idx);
            self.stop_removed(route, idx);
        }
        let r = &mut self.transit.routes[route];
        for mut s in want {
            if let Some(old) = have.iter().find(|h| h.pos.distance(s.pos) < 1.0) {
                s.stats = old.stats;
                s.stats.forget_leg();
            }
            r.stops.push(s);
        }
        // The last stop out now drives to a different stop next.
        if out > 0 {
            r.stops[out - 1].stats.forget_leg();
        }
    }

    /// [pt-transit] A stop went into a line's list at `idx`: buses, leg
    /// timings and riders bound for it or later shift up with the list. A
    /// bus on the leg the new stop splits keeps driving to the stop it was
    /// going to (it calls at the new one next time round).
    fn stop_inserted(&mut self, route: RouteId, idx: usize) {
        let on_line: Vec<CarId> = self.traffic.cars.iter().filter(|(_, c)| c.bus.as_ref().is_some_and(|b| b.route == route)).map(|(id, _)| id).collect();
        for id in on_line {
            if let Some(bus) = self.traffic.cars[id].bus.as_mut() {
                if bus.next_stop != usize::MAX && bus.next_stop >= idx {
                    bus.next_stop += 1;
                }
            }
            if let Some(d) = self.transit.departures.get_mut(&id) {
                if d.0 >= idx {
                    d.0 += 1;
                }
            }
        }
        for c in self.citizens.values_mut() {
            let Some(t) = c.transit.as_mut() else { continue };
            let TransitLeg::Bus { route: r, board, alight } = &mut t.leg else { continue };
            if *r != route {
                continue;
            }
            if *board >= idx {
                *board += 1;
            }
            if *alight >= idx {
                *alight += 1;
            }
        }
    }

    /// [pt-transit] Set a line's fare (0 to 20). Riders weigh it when they
    /// choose how to travel.
    pub fn set_route_fare(&mut self, route: RouteId, fare: f32) -> Result<(), String> {
        let r = self.transit.routes.get_mut(route).ok_or("no such line")?;
        if !fare.is_finite() {
            return Err("not a fare".into());
        }
        r.fare = fare.clamp(0.0, transit::MAX_FARE);
        self.transit.version += 1;
        Ok(())
    }

    /// [pt-transit] Everything keeping a line from running as drawn, or
    /// worth a warning: its route (`BusRoute::route_problems`), no buses
    /// set, no depot or none that reaches it, more buses wanted than the
    /// depots hold, all depots' buses out, night. Empty when it runs.
    pub fn line_problems(&self, route: RouteId) -> Vec<LineProblem> {
        let Some(r) = self.transit.routes.get(route) else { return Vec::new() };
        let mut out = r.route_problems();
        if r.peak_buses() == 0 {
            out.push(LineProblem::NoBuses);
        }
        let depots: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| b.working_depot()).map(|(id, _)| id).collect();
        if depots.is_empty() {
            out.push(LineProblem::NoDepot);
        } else if r.stops.len() >= 2 {
            let reach = match r.dispatch {
                Some(DispatchProblem::Unreachable) => false,
                Some(_) => true,
                // Not tried yet (or sent fine): look.
                None => self.traffic.cars.values().any(|c| c.bus.as_ref().is_some_and(|b| b.route == route)) || depots.iter().any(|&d| self.depot_reaches(d, r.stops[0])),
            };
            if !reach {
                out.push(LineProblem::DepotUnreachable);
            }
            let (wanted, capacity) = self.fleet_balance();
            if wanted > capacity {
                out.push(LineProblem::FleetShort { wanted, capacity });
            }
            if r.dispatch == Some(DispatchProblem::DepotsFull) {
                out.push(LineProblem::DepotsFull);
            }
        }
        // [r15-freight] Too few buses for the loop.
        let secs = self.config.traffic_seconds_per_tick;
        let peak = r.peak_buses();
        if peak > 0 && r.stops.len() >= 2 && r.headway_with(secs, peak) > transit::INFREQUENT_HEADWAY {
            out.push(LineProblem::Infrequent { headway: r.headway_with(secs, peak) as u32, buses: peak, loop_min: r.loop_minutes(secs).round() as u32 });
        }
        // [r4-timetable] By the line's own hours.
        let t = r.schedule();
        if !t.runs_at(self.clock.minute_of_day() as u32, Kind::Bus) {
            out.push(LineProblem::OutOfService { start: t.start, end: t.end });
        }
        out
    }

    /// [pt-transit] Buses wanted across the lines that can run, and how
    /// many the working depots hold (their own bays and the truck lots
    /// they overflow into).
    pub fn fleet_balance(&self) -> (u32, u32) {
        // [r4-timetable] At the busiest quarter hour of the day: one line's
        // rush may fall in another's quiet evening.
        let lines: Vec<&transit::BusRoute> = self.transit.routes.values().filter(|r| r.runnable()).collect();
        let wanted = (0..timetable::DAY).step_by(timetable::SNAP as usize).map(|m| lines.iter().map(|r| r.buses_at(m)).sum::<u32>()).max().unwrap_or(0);
        let capacity = self.buildings.iter().filter(|(_, b)| b.working_depot()).map(|(id, _)| transit::DEPOT_CAPACITY + self.depot_overflow(id)).sum();
        (wanted, capacity)
    }

    /// Can a bus leave depot `d` and drive to `stop`?
    fn depot_reaches(&self, d: BuildingId, stop: BusStop) -> bool {
        self.car_stop(d).is_some_and(|(seg, pt)| self.traffic.net.find_end_leg(seg, pt, stop.segment, stop.pos).is_some())
    }

    /// [pt-transit] Send out the next bus a line is due, from the nearest
    /// depot with room that can reach its first stop. `running` and
    /// `at_depot` count the buses out (per line, per depot) and are kept
    /// up to date. Returns why none went, if none did.
    fn dispatch_bus(&mut self, route: RouteId, wanted: u32, running: &mut HashMap<RouteId, u32>, at_depot: &mut HashMap<BuildingId, u32>) -> Option<DispatchProblem> {
        let tick = self.clock.tick;
        // [pt-transit] The buses join the loop spread round it: the k-th of
        // n out starts at the stop k/n of the way round, so a long line is
        // served end to end soon after the morning start, evenly spaced.
        let start = {
            let r = &self.transit.routes[route];
            let out = running.get(&route).copied().unwrap_or(0) as usize;
            (out * r.stops.len() / (wanted.max(1) as usize)) % r.stops.len()
        };
        let first = self.transit.routes[route].stops[start];
        let mut depots: Vec<(f32, BuildingId)> = self.buildings.iter().filter(|(_, b)| b.working_depot()).filter_map(|(id, _)| self.building_lot(id).map(|l| (l.car_point.distance(first.pos), id))).collect();
        if depots.is_empty() {
            return Some(DispatchProblem::NoDepot);
        }
        depots.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut any_room = false;
        for (_, depot) in depots {
            // [industry] full depots overflow into truck and bus lots nearby
            if at_depot.get(&depot).copied().unwrap_or(0) >= transit::DEPOT_CAPACITY + self.depot_overflow(depot) {
                continue;
            }
            any_room = true;
            let Some((seg, pt)) = self.car_stop(depot) else { continue };
            // [r37-traffic] (#67) Out of the depot as a bus drives: no U-turn
            // where there is another way. [r42-transit] (Either way out of its
            // gate, as at the end of a line, where one is much the shorter.)
            let Some(((lanes, s0, s1), _)) = self.traffic.net.find_end_leg(seg, pt, first.segment, first.pos) else { continue };
            let color = self.transit.routes[route].color;
            let id = self.traffic.spawn_vehicle(crate::vehicle::VehicleRole::Bus, CitizenId::default(), None, lanes, s0, s1, color);
            self.traffic.cars[id].model = crate::vehicle::VehicleModel::bus(color, &mut crate::vehicle::model_rng(tick, slotmap::Key::data(&id).as_ffi()));
            self.traffic.cars[id].bus = Some(Bus { route, next_stop: start, passengers: Vec::new(), to_depot: false, retiring: false, depot });
            self.transit.last_dispatch_tick = tick;
            *running.entry(route).or_default() += 1;
            *at_depot.entry(depot).or_default() += 1;
            return None;
        }
        Some(if any_room { DispatchProblem::Unreachable } else { DispatchProblem::DepotsFull })
    }

    pub fn move_bus_stop(&mut self, route: RouteId, idx: usize, p: Vec2) -> bool {
        let Some(mut stop) = BusStop::snap(&self.roads, p) else { return false };
        // [w1] A stop on a two-way line's way back moves its twin on the way
        // out to the kerb opposite.
        let mut idx = idx;
        if self.transit.routes.get(route).and_then(|r| r.stops.get(idx)).is_some_and(|s| s.back) {
            let Some(twin) = self.bus_stop_twin(route, idx) else { return false };
            idx = twin;
            if let Some(f) = stop.far_kerb(&self.roads) {
                stop = BusStop { back: false, ..f };
            }
        }
        let Some(r) = self.transit.routes.get_mut(route) else { return false };
        if idx >= r.stops.len() {
            return false;
        }
        // The stop keeps its ridership; the legs into and out of it are new.
        let stats = r.stops[idx].stats;
        r.stops[idx] = stop;
        r.stops[idx].stats = stats;
        let n = r.stops.len();
        r.stops[idx].stats.forget_leg();
        r.stops[(idx + n - 1) % n].stats.forget_leg();
        self.resync_two_way(route);
        self.transit.refresh_legs(&self.traffic.net);
        true
    }

    /// Rename a bus line. Blank names are refused.
    pub fn rename_bus_route(&mut self, route: RouteId, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("a line needs a name".into());
        }
        let r = self.transit.routes.get_mut(route).ok_or("no such line")?;
        r.name = name.chars().take(40).collect();
        self.transit.version += 1;
        Ok(())
    }

    /// Recolour a bus line, buses on the road included, so the line and
    /// its fleet keep matching. `color` indexes the vehicle palette.
    pub fn recolour_bus_route(&mut self, route: RouteId, color: u8) -> Result<(), String> {
        let r = self.transit.routes.get_mut(route).ok_or("no such line")?;
        r.color = color % crate::vehicle::PAINTS;
        let c = r.color;
        for car in self.traffic.cars.values_mut() {
            if car.bus.as_ref().is_some_and(|b| b.route == route) {
                car.color = c;
                car.model.paint = c;
            }
        }
        self.transit.version += 1;
        Ok(())
    }

    /// Remove a stop; a line with no stops left is removed too.
    pub fn remove_bus_stop(&mut self, route: RouteId, idx: usize) {
        // [w1] A stop on a two-way line's way back: its twin on the way out
        // goes (and with it this one).
        let idx = self.bus_stop_twin(route, idx).unwrap_or(idx);
        let Some(r) = self.transit.routes.get_mut(route) else { return };
        if idx < r.stops.len() {
            r.stops.remove(idx);
            // The stop before now drives straight on to the one after.
            let n = r.stops.len();
            if n > 0 {
                r.stops[(idx + n - 1) % n].stats.forget_leg();
            }
        }
        let empty = r.stops.is_empty();
        self.stop_removed(route, idx);
        if empty {
            self.remove_bus_route(route);
        } else {
            self.resync_two_way(route);
            self.transit.refresh_legs(&self.traffic.net);
        }
    }

    /// Stop `idx` of a line has just been taken out of its list (by the
    /// player, or because its street went): buses and riders bound for
    /// later stops shift down with the list. A bus driving to the removed
    /// stop keeps its index, which now names the stop after it (wrapping
    /// to the first), and turns for it from the lane it is on: re-aiming it
    /// at the stop behind it sent it back there by teleport. A rider whose
    /// trip boards or alights at the removed stop decides again.
    pub(super) fn stop_removed(&mut self, route: RouteId, idx: usize) {
        let n = self.transit.routes.get(route).map_or(0, |r| r.stops.len());
        // Leg timings in flight refer to the old numbering: drop them.
        let on_line: Vec<CarId> = self.traffic.cars.iter().filter(|(_, c)| c.bus.as_ref().is_some_and(|b| b.route == route)).map(|(id, _)| id).collect();
        for id in on_line {
            self.transit.departures.remove(&id);
        }
        let mut turn: Vec<CarId> = Vec::new();
        for (id, car) in self.traffic.cars.iter_mut() {
            if let Some(bus) = car.bus.as_mut() {
                if bus.route != route || bus.next_stop == usize::MAX {
                    continue;
                }
                if bus.next_stop > idx {
                    bus.next_stop -= 1;
                } else if bus.next_stop == idx && n > 0 {
                    bus.next_stop = if idx >= n { 0 } else { idx };
                    turn.push(id);
                }
            }
        }
        for id in turn {
            let Some(k) = self.traffic.cars.get(id).and_then(|c| c.bus.as_ref()).map(|b| b.next_stop) else { continue };
            let stop = self.transit.routes[route].stops[k];
            if let Some((goal, s1, _)) = self.traffic.net.nearest_lane_on(stop.segment, stop.pos) {
                if let Some(lanes) = self.traffic.route_from_here(id, goal, s1) {
                    self.traffic.follow(id, lanes, s1);
                }
            }
        }
        // Riders' trips shift with the stops; a trip through the removed
        // stop is cancelled and the rider decides again.
        let tick = self.clock.tick;
        for c in self.citizens.values_mut() {
            let Some(t) = c.transit.as_mut() else { continue };
            let TransitLeg::Bus { route: r, board, alight } = &mut t.leg else { continue };
            if *r != route {
                continue;
            }
            if *board == idx || *alight == idx {
                c.transit = None;
                if matches!(c.activity, Activity::Waiting { .. }) {
                    c.activity = Activity::Idle;
                    c.next_decision_tick = tick + 1;
                }
                continue;
            }
            if *board > idx {
                *board -= 1;
            }
            if *alight > idx {
                *alight -= 1;
            }
        }
    }

    pub fn remove_bus_route(&mut self, route: RouteId) {
        self.transit.routes.remove(route);
        // Its buses let their riders off where they are and go home.
        let buses: Vec<CarId> = self.traffic.cars.iter().filter(|(_, c)| c.bus.as_ref().is_some_and(|b| b.route == route)).map(|(id, _)| id).collect();
        for id in buses {
            self.transit.departures.remove(&id);
            self.bus_home(id);
        }
        let riders: Vec<CitizenId> = self.citizens.iter().filter(|(_, c)| c.transit.is_some_and(|t| matches!(t.leg, TransitLeg::Bus { route: r, .. } if r == route))).map(|(id, _)| id).collect();
        for id in riders {
            self.citizens[id].transit = None;
            if matches!(self.citizens[id].activity, Activity::Waiting { .. }) {
                self.citizens[id].activity = Activity::Idle;
                self.citizens[id].next_decision_tick = self.clock.tick + 1;
            }
        }
        self.transit.refresh_legs(&self.traffic.net);
    }

    /// The line's buses; with a timetable, its day's (the rushes, the
    /// evening and the night keep theirs).
    pub fn set_route_buses(&mut self, route: RouteId, n: u8) {
        if let Some(r) = self.transit.routes.get_mut(route) {
            r.buses = n.min(transit::MAX_LINE_BUSES as u8);
            if let Some(t) = r.timetable.as_mut() {
                t.values[timetable::Part::Day.index()] = r.buses as u32;
                t.follow = false;
            }
            self.transit.version += 1;
        }
    }

    /// Dispatch buses from depots during service, call them home after,
    /// count the system, and let riders who waited too long walk.
    /// [r18-transit] Cyclists waiting with their bikes at stop `stop` of
    /// line `route` (as counted this tick).
    pub(in crate::world) fn bikes_waiting_at(&self, route: RouteId, stop: usize) -> usize {
        self.transit.bike_queue.get(&(route, stop)).copied().unwrap_or(0) as usize
    }

    pub(super) fn step_transit(&mut self) {
        let tick = self.clock.tick;
        let minute = self.clock.minute_of_day();
        // [r18-transit] Who waits with a bike where.
        let mut queue = std::collections::BTreeMap::new();
        for c in self.citizens.values() {
            if let (Activity::Waiting { .. }, Some(t)) = (&c.activity, c.transit) {
                if let (true, TransitLeg::Bus { route, board, .. }) = (t.bike, t.leg) {
                    *queue.entry((route, board)).or_insert(0u32) += 1;
                }
            }
        }
        self.transit.bike_queue = queue;
        let in_service = Transit::in_service(minute as u32);
        // [r4-timetable] Buses each line's timetable wants out now.
        let wanted: HashMap<RouteId, u32> = self.transit.routes.iter().map(|(id, r)| (id, r.buses_at(minute as u32))).collect();
        let want = |id: RouteId| wanted.get(&id).copied().unwrap_or(0);
        // Buses out per line, and per depot.
        let mut running: HashMap<RouteId, u32> = HashMap::new();
        let mut at_depot: HashMap<BuildingId, u32> = HashMap::new();
        // [r4-timetable] Buses being taken off after a rush still carry
        // their riders (and are paid for) but no longer count to the line.
        let mut charged: HashMap<RouteId, u32> = HashMap::new();
        for car in self.traffic.cars.values() {
            if let Some(bus) = &car.bus {
                if !bus.to_depot {
                    *charged.entry(bus.route).or_default() += 1;
                    if !bus.retiring {
                        *running.entry(bus.route).or_default() += 1;
                    }
                }
                *at_depot.entry(bus.depot).or_default() += 1;
            }
        }
        // [pt-transit] Each line's buses for the bus-minutes it is charged.
        for (route, n) in &charged {
            if let Some(r) = self.transit.routes.get_mut(*route) {
                r.bus_minutes_today = r.bus_minutes_today.saturating_add(*n);
            }
        }
        // [pt-transit] Every line short of buses is served, each on its own
        // headway: a line that cannot be served (no depot reaches it) no
        // longer holds up the lines after it, and a line's buses leave the
        // depot a headway apart instead of all at once (they bunched).
        // [r4-timetable] Each line on its own hours: a rush sends extra
        // buses out.
        if tick.saturating_sub(self.transit.last_dispatch_tick) >= transit::DISPATCH_GAP {
            let secs = self.config.traffic_seconds_per_tick;
            let due: Vec<RouteId> = self.transit.routes.iter().filter(|(id, r)| r.runnable() && running.get(id).copied().unwrap_or(0) < want(*id) && tick >= r.next_release).map(|(id, _)| id).collect();
            for route in due {
                // [r18-transit] A bus of the line still on its way home
                // from last night turns back into service first.
                if self.rejoin_bus(route) {
                    *running.entry(route).or_default() += 1;
                    let r = &mut self.transit.routes[route];
                    r.dispatch = None;
                    r.next_release = tick + r.headway_with(secs, want(route)).min(transit::MAX_RELEASE_GAP);
                    break;
                }
                let problem = self.dispatch_bus(route, want(route), &mut running, &mut at_depot);
                let r = &mut self.transit.routes[route];
                r.dispatch = problem;
                r.next_release = tick + if problem.is_some() { transit::DISPATCH_RETRY } else { r.headway_with(secs, want(route)).min(transit::MAX_RELEASE_GAP) };
                // One bus a tick from all the depots at most, as before.
                if problem.is_none() {
                    break;
                }
            }
        }
        for (id, r) in self.transit.routes.iter_mut() {
            let n = running.get(&id).copied().unwrap_or(0);
            if r.dispatch.is_some() && want(id) > 0 && n >= want(id) {
                r.dispatch = None;
            }
            // [r4-timetable] Past a rush: the buses beyond the timetable go
            // home from their next stop (`bus_arrived`).
            r.retire = if want(id) > 0 { n.saturating_sub(want(id)) } else { 0 };
        }
        // Out of hours (the line's own; for a bus whose line has gone, the
        // standard ones): every bus home.
        for car in self.traffic.cars.values_mut() {
            if let Some(bus) = car.bus.as_mut() {
                let home = match wanted.get(&bus.route) {
                    Some(n) => *n == 0,
                    None => !in_service,
                };
                // [r42-transit] With riders aboard it first sets them down
                // at their stops, taking nobody on (as a bus taken off after
                // a rush): the last buses of the night drove their riders to
                // the depot, for hours in the night's queues.
                if home && !bus.to_depot {
                    if bus.passengers.is_empty() {
                        bus.to_depot = true;
                    } else {
                        bus.retiring = true;
                    }
                }
            }
        }
        // [r4-timetable] The timelines' quarter-hour sample: who waits for
        // each line and who rides it.
        if tick % timetable::SAMPLE_EVERY == 0 {
            self.sample_timelines();
        }
        // Riders who gave up: checked every ten ticks, since the limit is
        // hours and the scan is everyone.
        if tick % 10 == 0 {
            // [r4-metroloop] And, once the last bus or train of the night
            // has had `LAST_RUN_GRACE` to come, everyone still waiting for
            // one: nothing more comes until the morning. (Waiting riders
            // used to decide again, and went home or on another way.)
            // [r4-timetable] By each line's own timetable.
            let over = |leg: &TransitLeg| self.leg_service_over(leg, minute as u32);
            let tired: Vec<(CitizenId, bool)> = self
                .citizens
                .iter()
                .filter(|(_, c)| matches!(c.activity, Activity::Waiting { .. }))
                .filter_map(|(id, c)| {
                    let t = c.transit?;
                    let night = over(&t.leg);
                    // [ferry-islands] A ferry rider waits out the night on
                    // the pier for the first boat (no walking it).
                    let limit = match t.leg {
                        TransitLeg::Rail { .. } => transit::WAIT_GIVE_UP * 2,
                        TransitLeg::Ferry { .. } => super::islands::FERRY_GIVE_UP,
                        _ => transit::WAIT_GIVE_UP,
                    };
                    let long = t.since > 0 && tick.saturating_sub(t.since) > limit;
                    (night || long).then_some((id, night && !long))
                })
                .collect();
            self.look_up_walks_on(&tired.iter().map(|t| t.0).collect::<Vec<_>>());
            for (id, night) in tired {
                let Some(trip) = self.citizens[id].transit.take() else { continue };
                if night {
                    if let Some(l) = self.leg_timeline(&trip.leg) {
                        l.miss(minute as u32 / 60, 1);
                    }
                }
                if let Some(p) = self.street_of_stop(&trip.leg) {
                    let c = &mut self.citizens[id];
                    c.pos = p;
                    c.prev_pos = p;
                }
                if night {
                    self.citizens[id].thought = match trip.leg {
                        TransitLeg::Bus { .. } => "Missed the last bus. Walking it.",
                        TransitLeg::Cable { .. } => "The cable car's shut for the night. Walking it.",
                        _ => "Missed the last train. Walking it.",
                    }
                    .to_string();
                } else if matches!(trip.leg, TransitLeg::Ferry { .. }) {
                    self.citizens[id].thought = "No boat came all night. Giving up on the ferry.".to_string();
                    self.ports.missed.remove(&id);
                    self.transit_failed(id);
                } else {
                    self.citizens[id].thought = "No bus is coming. Walking it.".to_string();
                    // [carlife] Remembered when choosing how to travel next time.
                    self.transit_failed(id);
                }
                self.travel_to_impl(id, Some(trip.target), trip.purpose, false, false);
            }
        }
    }

    /// Where someone waiting for `leg` comes out on the street: [pt-transit]
    /// up from the metro's platform, [cable] down from the cable station,
    /// [r45-crowd] off a train's platform. None: they stand on it.
    fn street_of_stop(&self, leg: &TransitLeg) -> Option<Vec2> {
        match *leg {
            TransitLeg::Subway { board, .. } | TransitLeg::Rail { board, .. } => self.building_entrance(board),
            TransitLeg::Cable { board, .. } => self.cable.stations.get(board).map(|s| s.building.and_then(|b| self.building_entrance(b)).unwrap_or(s.entrance)),
            _ => None,
        }
    }

    /// [r44-tick] The walks of everyone done waiting this tick, looked up
    /// side by side before they set off one by one: the walk graph keeps
    /// them (`WalkGraph::route_nodes_with`), and setting off finds them
    /// there. The last bus of the night leaves some 200 people walking in
    /// one tick: 180 ms of searches on Harvey's DC2.
    pub(super) fn look_up_walks_on(&self, ids: &[CitizenId]) {
        crate::par::each(ids, 4, |&id| {
            let c = self.citizens.get(id)?;
            let trip = c.transit.as_ref()?;
            let from = self.kerbside(self.street_of_stop(&trip.leg).unwrap_or(c.pos));
            let to = self.building_lot(trip.target)?.entrance();
            self.walk_route_for(id, from, to, trip.purpose).map(|_| ())
        });
    }

    /// [r18-transit] Put back into service a bus of `route` that is still
    /// driving home empty after the line stopped for the night, aimed at
    /// the line's stop nearest it. On Harvey's day-81 save most buses took
    /// hours to get home through the night's jams (22 of 31 still on the
    /// way at midnight, 6 at 06:00) while the morning sent fresh ones out.
    fn rejoin_bus(&mut self, route: RouteId) -> bool {
        let Some(r) = self.transit.routes.get(route) else { return false };
        let stops: Vec<BusStop> = r.stops.clone();
        if stops.is_empty() {
            return false;
        }
        let homeward: Vec<CarId> = self.traffic.cars.iter().filter(|(_, c)| c.bus.as_ref().is_some_and(|b| b.route == route && b.to_depot && !b.retiring && b.passengers.is_empty())).map(|(id, _)| id).collect();
        for id in homeward {
            let pos = self.traffic.cars[id].pos;
            let Some((k, stop)) = stops.iter().enumerate().min_by(|a, b| a.1.pos.distance(pos).total_cmp(&b.1.pos.distance(pos)).then(a.0.cmp(&b.0))) else { continue };
            let Some((goal, s1, _)) = self.traffic.net.nearest_lane_on(stop.segment, stop.pos) else { continue };
            let Some(lanes) = self.traffic.route_from_here(id, goal, s1) else { continue };
            if !self.traffic.follow(id, lanes, s1) {
                continue;
            }
            if let Some(b) = self.traffic.cars[id].bus.as_mut() {
                b.to_depot = false;
                b.next_stop = k;
            }
            self.transit.departures.remove(&id);
            return true;
        }
        false
    }

    /// [services] Riders get off where the bus stands and decide again.
    fn bus_set_down(&mut self, car_id: CarId) {
        let Some(car) = self.traffic.cars.get_mut(car_id) else { return };
        let pos = car.pos;
        let riders = car.bus.as_mut().map(|b| std::mem::take(&mut b.passengers)).unwrap_or_default();
        for p in riders {
            if let Some(c) = self.citizens.get_mut(p) {
                c.transit = None;
            }
            self.strand_driver(p, pos);
        }
    }

    /// [services] A bus with no line left to run (the line was removed, the
    /// next stop cannot be reached, the depot went): its riders get off,
    /// then it drives to its depot, else the nearest other one, else off
    /// the map. Buses used to vanish where they stood.
    pub(super) fn bus_home(&mut self, car_id: CarId) {
        self.bus_set_down(car_id);
        let Some(car) = self.traffic.cars.get(car_id) else { return };
        let pos = car.pos;
        let own = car.bus.as_ref().map(|b| b.depot).filter(|d| self.buildings.get(*d).is_some_and(|b| b.depot));
        let mut others: Vec<(f32, BuildingId)> = self.buildings.iter().filter(|(id, b)| b.working_depot() && Some(*id) != own).filter_map(|(id, b)| self.lots.get(b.lot).map(|l| (l.car_point.distance(pos), id))).collect();
        others.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let depots: Vec<BuildingId> = own.into_iter().chain(others.into_iter().map(|d| d.1)).collect();
        for d in depots {
            let Some((seg, pt)) = self.car_stop(d) else { continue };
            let Some((goal, s_end, _)) = self.traffic.net.nearest_lane_on(seg, pt) else { continue };
            if self.traffic.redirect(car_id, goal, s_end) {
                if let Some(b) = self.traffic.cars[car_id].bus.as_mut() {
                    b.depot = d;
                    b.to_depot = true;
                    b.next_stop = usize::MAX;
                }
                return;
            }
        }
        // No depot it can reach: off the map, as a plain vehicle.
        self.traffic.cars[car_id].bus = None;
        self.retire_vehicle(car_id);
    }

    /// A bus reached the end of a leg: a stop, or the depot.
    pub(super) fn bus_arrived(&mut self, car_id: CarId) {
        let tick = self.clock.tick;
        // [r16-crash] Not (or no longer) a bus: nothing to do.
        let Some((bus, pos)) = self.traffic.cars.get(car_id).and_then(|car| Some((car.bus.clone()?, car.pos))) else { return };
        let gone = |w: &mut World, car_id: CarId| {
            w.transit.departures.remove(&car_id);
            w.bus_home(car_id)
        };
        if bus.next_stop == usize::MAX {
            // Home at the depot (when that is where it stands: a bus
            // re-aimed at its depot on load or the depot gone meanwhile
            // finds one).
            let stop = self.building_lot(bus.depot).filter(|_| self.buildings.get(bus.depot).is_some_and(|b| b.depot)).and_then(|l| l.car_segment.map(|s| (s, l.car_point)));
            let home = stop.is_some_and(|(seg, p)| self.car_at_stop(car_id, seg, p, DEPOT_REACH));
            if home {
                if let Some(car) = self.traffic.remove_car(car_id) {
                    self.strand_car(car);
                }
            } else {
                self.bus_home(car_id);
            }
            return;
        }
        let stop_idx = bus.next_stop;
        let (here, fare, n) = match self.transit.routes.get(bus.route) {
            Some(r) if stop_idx < r.stops.len() => (r.stops[stop_idx], r.fare, r.stops.len()),
            _ => {
                gone(self, car_id);
                return;
            }
        };
        // Off.
        let mut passengers = bus.passengers.clone();
        // [r4-timetable] A bus the timetable no longer wants (a rush is
        // over) is taken off from here: it takes nobody on, lets its riders
        // off at their stops, and goes home once it is empty.
        let retiring = !bus.to_depot
            && (bus.retiring
                || self.transit.routes.get_mut(bus.route).is_some_and(|r| {
                    let go = r.retire > 0;
                    r.retire = r.retire.saturating_sub(1);
                    go
                }));
        let alighting: Vec<CitizenId> = passengers.iter().copied().filter(|p| self.citizens.get(*p).and_then(|c| c.transit).is_none_or(|t| match t.leg { TransitLeg::Bus { route, alight, .. } => alight == stop_idx || route != bus.route, _ => true })).collect();
        passengers.retain(|p| !alighting.contains(p));
        let home_now = retiring && passengers.is_empty();
        // [lines] Count the stop's riders off, and time the leg that brought
        // the bus here if it came straight from the stop before.
        {
            let r = &mut self.transit.routes[bus.route];
            r.stops[stop_idx].stats.off_today += alighting.len() as u32;
            if let Some((prev, t0)) = self.transit.departures.get(&car_id).copied() {
                if prev < n && (prev + 1) % n == stop_idx && tick > t0 {
                    r.stops[prev].stats.time_leg((tick - t0) as f32);
                }
            }
            self.transit.departures.insert(car_id, (stop_idx, tick));
        }
        for p in alighting {
            let Some(trip) = self.citizens.get_mut(p).and_then(|c| {
                c.pos = here.pos;
                c.prev_pos = here.pos;
                c.activity = Activity::Idle;
                c.transit.take()
            }) else {
                continue;
            };
            // [r18-transit] On from here, by another line too: a trip
            // booked with a change rode its first line to the change and
            // was meant to take the second from here, but riders got off
            // with transit ruled out and walked the rest (Harvey's day-81
            // city: not one change of bus in a day). The metro, cable cars
            // and trains already let riders on to their next ride. Not the
            // line just left (that would be waiting for the next bus of it).
            self.transit.skip_route = Some(bus.route);
            self.travel_to_impl(p, Some(trip.target), trip.purpose, true, false);
            self.transit.skip_route = None;
        }
        // On, up to the capacity.
        let memory = format!("Caught the {} bus.", self.transit.routes[bus.route].name);
        let at_stop = |t: &TransitTrip| !retiring && matches!(t.leg, TransitLeg::Bus { route, board, .. } if route == bus.route && board == stop_idx);
        let mut boarding = self.board_waiting(|t| !t.bike && at_stop(t), transit::BUS_CAPACITY.saturating_sub(passengers.len()), fare, Flow::BusFares, Item::Route(bus.route), &memory);
        // [bike-racks] Cyclists with their bikes, while the front rack has
        // a place; the rest wait for the next bus.
        let racked = passengers.iter().filter(|p| self.citizens.get(**p).and_then(|c| c.transit).is_some_and(|t| t.bike)).count();
        let room = transit::BUS_CAPACITY.saturating_sub(passengers.len() + boarding.len()).min(transit::BUS_BIKE_RACK.saturating_sub(racked));
        let mut racked_now = 0;
        if room > 0 {
            let with_bikes = self.board_waiting(|t| t.bike && at_stop(t), room, fare, Flow::BusFares, Item::Route(bus.route), &format!("Put my bike on the rack of the {} bus.", self.transit.routes[bus.route].name));
            self.transit.bike_rack_rides_total += with_bikes.len() as u64;
            racked_now = with_bikes.len();
            boarding.extend(with_bikes);
        }
        // (Those just boarded still stand at the stop until seated below.)
        let left = self.still_waiting(|t| t.bike && at_stop(t)).saturating_sub(racked_now);
        if left > 0 {
            self.transit.bike_rack_full_total += left as u64;
            // [r18-transit] They have their bikes: they ride on rather than
            // stand there for bus after bus with a full rack (on Harvey's
            // day-81 Red Line 2,600 times a day a cyclist was left at the
            // stop, and hundreds gave up after three hours).
            let name = self.transit.routes[bus.route].name.clone();
            let left_behind: Vec<CitizenId> = self.citizens.iter().filter(|(id, c)| !boarding.contains(id) && matches!(c.activity, Activity::Waiting { .. }) && c.transit.is_some_and(|t| t.bike && matches!(t.leg, TransitLeg::Bus { route, board, .. } if route == bus.route && board == stop_idx))).map(|(id, _)| id).collect();
            for id in left_behind {
                let Some(trip) = self.citizens[id].transit.take() else { continue };
                self.citizens[id].activity = Activity::Idle;
                self.citizens[id].thought = format!("The {name} bus's bike rack was full. Riding it instead.");
                self.travel_to_impl(id, Some(trip.target), trip.purpose, false, false);
            }
        }
        let hour = self.clock.minute_of_day() as u32 / 60;
        for p in boarding {
            // [r4-timetable] On the line's timeline, with the wait.
            let waited = self.citizens[p].transit.map_or(0, |t| if t.since > 0 { tick.saturating_sub(t.since) } else { 0 });
            self.transit.routes[bus.route].timeline.board(hour, 1, waited as u32);
            self.citizens[p].activity = Activity::Riding { bus: car_id };
            passengers.push(p);
            self.economy.transit.fares_today += fare;
            self.economy.transit.riders_today += 1;
            let r = &mut self.transit.routes[bus.route];
            r.riders_today += 1;
            r.fares_today += fare;
            r.stops[stop_idx].stats.on_today += 1;
        }
        // [pt-transit] Spacing: a bus calling less than half a headway
        // after the last one here waits a little, so the buses behind a
        // slow one do not all catch it up.
        // Only where traffic can get past it: a bus standing longer in the
        // only lane holds up everyone behind, ambulances too.
        let passable = self.traffic.cars.get(car_id).map(|c| c.route[c.idx]).and_then(|l| self.traffic.net.lanes.get(l as usize)).is_some_and(|l| l.left.is_some() || l.right.is_some());
        let hold = {
            let secs = self.config.traffic_seconds_per_tick.max(0.1);
            let r = &mut self.transit.routes[bus.route];
            // [r4-timetable] Spaced for the buses out now.
            let now = r.buses_at(self.clock.minute_of_day() as u32);
            let half = r.headway_with(secs, now) as f32 * 0.5;
            let last = r.stops[stop_idx].stats.last_call;
            r.stops[stop_idx].stats.last_call = tick;
            let gap = tick.saturating_sub(last) as f32;
            let extra = if passable && last > 0 && !bus.to_depot && !retiring && now > 1 && gap < half { ((half - gap) * secs).min(transit::HOLD_MAX_SECONDS) } else { 0.0 };
            transit::DWELL_SECONDS + extra
        };
        // On to the next stop, or home.
        let (next_idx, to_seg, to_pos) = if bus.to_depot || home_now {
            match self.car_stop(bus.depot) {
                Some((s, p)) => (usize::MAX, s, p),
                None => {
                    gone(self, car_id);
                    return;
                }
            }
        } else {
            let k = (stop_idx + 1) % n;
            let s = self.transit.routes[bus.route].stops[k];
            (k, s.segment, s.pos)
        };
        // [pt-transit] On along the leg as drawn, when the bus stands on
        // the lane it starts from (it does, having driven the leg before);
        // otherwise from the lane it stands in; only if there is no way
        // from there is it set on a route from the stop's own street.
        let s_here = self.traffic.cars[car_id].s;
        let lane_here = self.traffic.cars[car_id].route[self.traffic.cars[car_id].idx];
        let leg = if next_idx == usize::MAX { None } else { self.transit.routes[bus.route].leg_lanes.get(stop_idx).cloned().flatten() };
        // [r42-transit] A leg that begins at the curb across the street: the
        // bus turns around here (`LaneNetwork::find_end_leg`) and pulls out
        // from there when the way is clear.
        let across = self.traffic.net.across(lane_here, s_here);
        if let Some((lanes, _, s1)) = leg.clone().filter(|(lanes, ..)| lanes.first() != Some(&lane_here) && across.is_some_and(|a| lanes.first() == Some(&a.0))) {
            let s0 = across.map_or(0.0, |a| a.1);
            self.traffic.reroute(car_id, lanes, s0, s1);
            self.traffic.pull_in(car_id, hold + transit::TURN_SECONDS);
            if let Some(b) = self.traffic.cars[car_id].bus.as_mut() {
                b.next_stop = next_idx;
                b.passengers = passengers;
                b.retiring = retiring;
            }
            self.begin_leg(car_id);
            return;
        }
        let drawn = leg.filter(|(lanes, s0, s1)| lanes.first() == Some(&lane_here) && (lanes.len() > 1 || *s1 >= s_here) && *s0 <= s_here + 30.0);
        let goal = self.traffic.net.nearest_lane_on(to_seg, to_pos);
        let from_here = || goal.and_then(|(g, s1, _)| self.traffic.route_from_here(car_id, g, s1).map(|r| (r, s_here, s1)));
        match drawn.map(|(lanes, _, s1)| (lanes, s_here, s1)).or_else(from_here).or_else(|| self.traffic.net.find_route(here.segment, pos, to_seg, to_pos)) {
            Some((lanes, s0, s1)) => {
                self.traffic.reroute(car_id, lanes, s0, s1);
                let car = &mut self.traffic.cars[car_id];
                car.hold = hold;
                if let Some(b) = car.bus.as_mut() {
                    b.next_stop = next_idx;
                    b.passengers = passengers;
                    b.to_depot |= home_now;
                    b.retiring = retiring && !home_now;
                }
                // [pt-transit] Each leg is a drive of its own: timed from
                // this stop (the inspector said "568 min on the road" for
                // a bus out since the morning).
                self.begin_leg(car_id);
            }
            None => gone(self, car_id),
        }
    }
}
