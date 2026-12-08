//! [carlife] Arriving: looking for a space, paying, and walking the rest.

use super::*;

impl World {
    /// A vehicle of ours reached the end of its route. True when handled.
    /// (`step_traffic` in `mod.rs` hands through cars, buses,
    /// service units, convoys, garbage trucks and lorries elsewhere first.)
    pub(in crate::world) fn vehicle_arrived(&mut self, car_id: CarId) -> bool {
        let Some(car) = self.traffic.cars.get(car_id) else { return true };
        let (errand, owned, citizen) = (car.errand, car.owned, car.citizen);
        match errand {
            Errand::Haul { base } => {
                self.send_back(car_id, base);
                true
            }
            Errand::Return(b) => {
                self.traffic.remove_car(car_id);
                if self.buildings.contains_key(b) {
                    *self.vehicles.fleet_parked.entry(b).or_insert(0) += 1;
                    self.vehicles.stats.fleet_returned_today += 1;
                }
                true
            }
            Errand::Leave => {
                self.traffic.remove_car(car_id);
                if let Some(vid) = owned {
                    self.drop_car(vid, CarEvent::Emigrated);
                }
                true
            }
            // [carlife] Onto the dealer's forecourt, or out of town.
            Errand::Sale(d) => {
                self.sale_arrived(car_id, d, owned);
                true
            }
            Errand::Patrol(office) => {
                self.patrol_arrived(car_id, office);
                true
            }
            Errand::Tow(job) => {
                self.tow_truck_arrived(car_id, job);
                true
            }
            Errand::Recover(wreck) => {
                self.recovery_truck_arrived(car_id, wreck);
                true
            }
            Errand::Taxi(cab) => {
                self.cab_arrived(car_id, cab);
                true
            }
            Errand::Out => {
                self.out_arrived(car_id);
                true
            }
            Errand::FoodTruck(id) => {
                self.food_truck_arrived(car_id, id);
                true
            }
            // Its route ends at a highway exit off the map.
            Errand::Through => {
                self.traffic.remove_car(car_id);
                true
            }
            Errand::Deliver | Errand::Trip | Errand::Search { .. } | Errand::ToLot(_) | Errand::ToKerb => {
                if owned.is_some() || self.citizens.contains_key(citizen) {
                    self.private_arrived(car_id);
                    true
                } else {
                    false
                }
            }
        }
    }

    /// A truck or van done with its job drives back to `base`, or out of
    /// town. With no road to either it holds at the kerb and tries again
    /// (`retire_vehicle`): it no longer vanishes where it stands.
    pub(super) fn send_back(&mut self, car_id: CarId, base: Option<BuildingId>) {
        if let Some(b) = base.filter(|b| self.buildings.contains_key(*b)) {
            if let Some((seg, pt)) = self.truck_stop(b) {
                if let Some((goal, s_end, _)) = self.traffic.net.nearest_lane_on(seg, pt) {
                    if self.traffic.redirect(car_id, goal, s_end) {
                        self.traffic.cars[car_id].errand = Errand::Return(b);
                        self.traffic.pull_in(car_id, 45.0);
                        return;
                    }
                }
            }
        }
        if self.redirect_out(car_id) {
            self.traffic.cars[car_id].errand = Errand::Leave;
            return;
        }
        self.retire_vehicle(car_id);
    }

    /// The business a truck or van belongs to and returns to: the sender,
    /// when it is a working business with a street. Hook for fleet lots: a
    /// business that keeps its lorries elsewhere can answer that here.
    pub(in crate::world) fn truck_base(&self, from: Option<BuildingId>) -> Option<BuildingId> {
        let b = from?;
        let bld = self.buildings.get(b)?;
        (bld.business.is_some() && bld.operating() && self.building_lot(b).is_some_and(|l| l.car_segment.is_some())).then_some(b)
    }

    /// A truck or van was just put on the road by `from`: it takes one of
    /// the business's parked vehicles (or the business buys one) and will
    /// come back when done.
    pub(crate) fn truck_dispatched(&mut self, car: CarId, from: Option<BuildingId>) {
        let base = self.truck_base(from);
        if let Some(b) = base {
            match self.vehicles.fleet_parked.get_mut(&b) {
                Some(n) if *n > 0 => *n -= 1,
                _ => self.vehicles.stats.fleet_bought_total += 1,
            }
        }
        if let Some(c) = self.traffic.cars.get_mut(car) {
            c.errand = Errand::Haul { base };
        }
    }

    /// A private car at the end of its route: park it, or go on looking.
    pub(super) fn private_arrived(&mut self, car_id: CarId) {
        // [passengers] A stop on the way (a child's school): let them out
        // and drive on.
        if self.traffic.cars.get(car_id).is_some_and(|c| matches!(c.errand, Errand::Trip | Errand::ToLot(_))) && self.drop_off(car_id) {
            return;
        }
        let (vid, driver, errand, pos) = {
            let c = &self.traffic.cars[car_id];
            (c.owned, c.citizen, c.errand, c.pos)
        };
        let Some(vid) = vid.filter(|v| self.vehicles.cars.contains_key(*v)) else {
            // A car with no record (a save from before cars were kept):
            // the driver gets out; the car parks where it is under them.
            self.traffic.remove_car(car_id);
            self.walk_from_car(driver, pos);
            return;
        };
        let owner = self.vehicles.cars[vid].owner;
        let home = self.citizens.get(owner).and_then(|c| c.home);
        // [r26-movebugs] (PT31-17) A delivery still looking for a space at
        // the owner's home (no driver of the city's at the wheel): it looks
        // round the home, not round wherever the last circuit left it (a
        // delivered pickup drove all over Harvey's city for 3.7 days).
        let dest = if errand == Errand::Deliver || self.delivery_hunting(car_id) {
            home
        } else {
            match self.citizens.get(driver).map(|c| &c.activity) {
                Some(Activity::Driving { to, .. }) => *to,
                _ => None,
            }
        };
        let target = dest.and_then(|b| self.building_entrance(b)).unwrap_or(pos);
        // First arrival: the destination's own spaces.
        if matches!(errand, Errand::Trip | Errand::Deliver) {
            if let Some(b) = dest {
                // [r8-parks] A park's visitors leave the car in its car park.
                let b = self.park_car_park_for(b).unwrap_or(b);
                // [r18-parking] Or the car park it keeps on the plot behind.
                if let Some(at) = self.own_space_at(b) {
                    let kind = if Some(b) == home { ParkKind::Home } else { ParkKind::Building };
                    let spot = if at == b { self.building_spot(kind, b) } else { self.car_park_spot(kind, at) };
                    if let Some(spot) = spot {
                        self.finish_park(car_id, vid, spot, 0);
                        return;
                    }
                }
            }
        }
        let tries = match errand {
            Errand::Search { tries } => tries,
            Errand::ToLot(_) | Errand::ToKerb => 1,
            _ => 0,
        };
        if let Errand::ToLot(b) = errand {
            if self.lot_open(b) || self.spaces_to_let(b) > 0 {
                if let Some(spot) = self.building_spot(ParkKind::Lot, b) {
                    self.pay_lot(driver, b);
                    self.finish_park(car_id, vid, spot, tries);
                    return;
                }
            }
        }
        if errand == Errand::ToKerb {
            if let Some(k) = self.free_kerb_near(pos, 16.0).or_else(|| self.free_illegal_slots_near(pos, 16.0, 1).into_iter().next()) {
                let spot = self.kerb_spot(k);
                self.finish_park(car_id, vid, spot, tries);
                return;
            }
        }
        self.look_for_space(car_id, vid, driver, target, tries);
    }

    /// [parking] A driver who has hunted for a space past `HUNT_GIVE_UP`
    /// and is standing in a queue (`HUNT_STUCK` seconds) does not wait to
    /// reach the street it was making for: it leaves the car at the kerb
    /// where it is (a banned kerb nearby, a free one, else squeezed in).
    /// Hunters going round the same blocks filled a dead-end street and
    /// its junction solid in a player's city, each waiting for the next,
    /// for hours; every one that gives up leaves the gap the rest need.
    pub(in crate::world) fn hunters_give_up(&mut self) {
        let tick = self.clock.tick;
        let stuck: Vec<CarId> = self
            .traffic
            .cars
            .iter()
            .filter(|(_, c)| matches!(c.errand, Errand::Search { .. } | Errand::ToKerb | Errand::ToLot(_)) && !c.entering && c.hold <= 0.0 && !c.crashed() && !c.in_stunt())
            .filter(|(_, c)| {
                let hunted = self.hunted_for(c, tick);
                (hunted > HUNT_GIVE_UP && c.v < 0.5 && c.stalled > HUNT_STUCK) || (hunted > HUNT_ABANDON && c.v < HUNT_ABANDON_SPEED)
            })
            .map(|(id, _)| id)
            .collect();
        for id in stuck {
            if let Some(c) = self.traffic.cars.get_mut(id) {
                // Not at the lot or the slot it was making for: a search
                // from here.
                c.errand = Errand::Search { tries: MAX_TRIES };
                self.private_arrived(id);
            }
        }
    }

    /// [parking] A driver hunting for a space (circling the blocks, or
    /// making for a kerb slot further off) who is about to pass the gate of
    /// an open parking lot with room, within reach of where they are going,
    /// turns in there instead of driving on past it (a player's city:
    /// "looking for parking" past three lots with room).
    pub(in crate::world) fn hunters_spot_lots(&mut self) {
        // [r18-parking] Nobody hunting, nothing to do (the gates are many
        // more now buildings let spaces).
        if !self.traffic.cars.values().any(|c| matches!(c.errand, Errand::Search { .. } | Errand::ToKerb) && c.owned.is_some()) {
            return;
        }
        // [r19-fix4] (NR5) The gates' places, from the cache (built again
        // when the lanes change, a building comes or goes, or hourly), and
        // which are open asked now: the same gates, in the same order, as
        // working them all out every second tick.
        let key: crate::parking_market::HuntGateKey = (self.buildings.len(), self.clock.tick / 60);
        let cached = self.vehicles.market.hunt_gates.get(&self.traffic.net).and_then(|g| g.as_ref());
        if cached.is_none_or(|(k, _)| *k != key) {
            let map = self.hunt_gate_map();
            *self.vehicles.market.hunt_gates.for_net(&self.traffic.net) = Some((key, map));
        }
        let all = self.vehicles.market.hunt_gates.for_net(&self.traffic.net).take().map(|(_, m)| m).unwrap_or_default();
        self.hunters_turn_in(&all);
        *self.vehicles.market.hunt_gates.for_net(&self.traffic.net) = Some((key, all));
    }

    /// [parking] The hunters passing an open gate (of `all`, the gate map)
    /// ahead of them turn in there.
    fn hunters_turn_in(&mut self, all: &std::collections::HashMap<LaneId, Vec<(BuildingId, f32, Vec2)>>) {
        let is_open = |w: &World, b: BuildingId| w.lot_open(b) || w.spaces_to_let(b) > 0;
        // Only the lanes the hunters are on are asked which gates are open.
        let mut gates: std::collections::HashMap<LaneId, Vec<(BuildingId, f32, Vec2)>> = std::collections::HashMap::new();
        for c in self.traffic.cars.values() {
            if !(matches!(c.errand, Errand::Search { .. } | Errand::ToKerb) && c.owned.is_some()) {
                continue;
            }
            let Some(&lane) = c.route.get(c.idx) else { continue };
            if gates.contains_key(&lane) {
                continue;
            }
            if let Some(list) = all.get(&lane) {
                let open: Vec<(BuildingId, f32, Vec2)> = list.iter().filter(|(b, _, _)| is_open(self, *b)).copied().collect();
                if !open.is_empty() {
                    gates.insert(lane, open);
                }
            }
        }
        if gates.is_empty() {
            return;
        }
        let hunting: Vec<(CarId, LaneId, f32, Errand, CitizenId, Vec2)> = self
            .traffic
            .cars
            .iter()
            .filter(|(_, c)| matches!(c.errand, Errand::Search { .. } | Errand::ToKerb) && c.owned.is_some() && !c.entering && c.hold <= 0.0 && !c.crashed() && !c.in_stunt())
            .filter(|(_, c)| gates.contains_key(&c.route[c.idx]))
            .map(|(id, c)| {
                let last = *c.route.last().expect("route[idx] is there");
                let end = self.traffic.net.lanes[last as usize].point_at(c.s_end).0;
                (id, c.route[c.idx], c.s, c.errand, c.citizen, end)
            })
            .collect();
        for (id, lane, s, errand, driver, end) in hunting {
            let target = match self.citizens.get(driver).map(|c| &c.activity) {
                Some(Activity::Driving { to: Some(b), .. }) => self.building_entrance(*b),
                // [r26-movebugs] (PT31-17) A delivery: the owner's home.
                _ => self.delivery_home(id).and_then(|b| self.building_entrance(b)),
            };
            let Some(target) = target else { continue };
            let reach = LOT_WALK * 2.0;
            let money_w = self.money_weight(driver);
            let pick = gates[&lane].iter().filter(|(b, gate_s, center)| {
                let ahead = *gate_s - s;
                let fee = self.parking_fee_at(*b) * money_w;
                // Ahead within sight, near enough the destination, and (for
                // a driver making for a free kerb) no further from it than
                // that slot or not dear for this driver.
                (3.0..LOT_SPOT_AHEAD).contains(&ahead) && center.distance(target) <= reach && (matches!(errand, Errand::Search { .. }) || center.distance(target) <= end.distance(target) + 40.0 || fee < 15.0)
            }).min_by(|a, b| a.1.total_cmp(&b.1)).copied();
            let Some((b, gate_s, _)) = pick else { continue };
            if self.traffic.follow(id, vec![lane], gate_s) {
                self.traffic.cars[id].errand = Errand::ToLot(b);
            }
        }
    }

    /// [r19-fix4] (NR5) Every gate a hunting driver might turn in at: the
    /// buildings that could be open to them (a parking business, or one
    /// with enough spaces to let some), by the lane their gate is on.
    pub(in crate::world) fn hunt_gate_map(&self) -> std::collections::HashMap<LaneId, Vec<(BuildingId, f32, Vec2)>> {
        let mut gates: std::collections::HashMap<LaneId, Vec<(BuildingId, f32, Vec2)>> = std::collections::HashMap::new();
        for (b, bld) in self.buildings.iter() {
            let may_open = bld.is_parking() || (!bld.is_special() && bld.homes == 0 && bld.parking_capacity >= crate::world::parking::LET_MIN_SPACES);
            if !may_open {
                continue;
            }
            let Some((seg, pt)) = self.truck_stop(b) else { continue };
            let Some((lane, s, _)) = self.traffic.net.nearest_lane_on(seg, pt) else { continue };
            let Some(center) = self.building_lot(b).map(|l| l.center) else { continue };
            gates.entry(lane).or_default().push((b, s, center));
        }
        gates
    }

    pub(in crate::world) fn lot_open(&self, b: BuildingId) -> bool {
        self.buildings.get(b).is_some_and(|bld| bld.is_parking() && bld.parking_free() > 0 && bld.business.as_ref().is_some_and(|z| !z.closed)) && !self.vehicles.market.is_private(b)
    }

    /// Money per minute of a citizen's time, as they see it: the poor count
    /// every coin. Minute-equivalents per unit of money, as every mode and
    /// parking choice weighs it (`trips::option_cost`).
    /// [r25-realmin] Off the clock for now (`REAL_VALUE_OF_TIME` is off):
    /// see `real_money_weight`.
    pub(in crate::world) fn money_weight(&self, id: CitizenId) -> f32 {
        if REAL_VALUE_OF_TIME {
            self.real_money_weight(id)
        } else {
            Self::value_of_time(self.citizens.get(id).map_or(60.0, |c| c.income))
        }
    }

    /// [r25-realmin] The money weight with the value of time a real one: a
    /// day's income is worth about 300 real minutes (some 3 to 5 minutes a
    /// dollar), so a dollar is weighed against real minutes and returned as
    /// the clock minutes those take (`WorldConfig::clock_minutes`), since
    /// every other part of a choice (the minutes, comfort, remembered pain,
    /// the habit costs) is reckoned on the clock and keeps its balance with
    /// the rest. Read off the clock, a $2 fare weighs like 40 seconds of a
    /// person's real time. Measured over 10 days (r25-realmin): in cities
    /// this small every trip is 2-12 real minutes, so with fares weighed
    /// this way the metro lost 72-86% of its riders and the buses 88-93%,
    /// to bikes; the island city lost twice as many people. Not switched
    /// on until the time scale is decided (todo.md).
    pub(in crate::world) fn real_money_weight(&self, id: CitizenId) -> f32 {
        let income = self.citizens.get(id).map_or(60.0, |c| c.income);
        self.config.clock_minutes(Self::value_of_time(income))
    }

    /// Minutes a unit of money is worth to someone earning `income` a day.
    fn value_of_time(income: f32) -> f32 {
        (300.0 / income.max(25.0)).clamp(1.0, 12.0)
    }

    /// No space where the car stopped: weigh a free kerb slot against a
    /// paid lot near the destination and drive to the better; with neither,
    /// circle the streets around, and after `MAX_TRIES` park anywhere.
    pub(in crate::world) fn look_for_space(&mut self, car_id: CarId, vid: VehicleId, driver: CitizenId, target: Vec2, tries: u8) {
        let pos = self.traffic.cars[car_id].pos;
        if tries > 0 || self.citizens.get(driver).is_some_and(|c| c.commute.search_since == 0) {
            // The search clock starts the first time the driver has to look.
            if let Some(c) = self.citizens.get_mut(driver) {
                if c.commute.search_since == 0 {
                    c.commute.search_since = self.clock.tick.max(1);
                }
            }
        }
        // Candidates: the nearest free kerb slots and parking businesses,
        // each costed as the driver sees it: the drive there (by the route
        // it would really take, round the block if need be), the walk back
        // and the fee.
        let walk = self.config.walk_speed.max(0.1);
        let drive = 9.0 * self.config.traffic_seconds_per_tick;
        let money_w = self.money_weight(driver);
        let mut options: Vec<(f32, Vec<LaneId>, f32, Errand, Option<KerbSlot>)> = Vec::new();
        // [parking] How long this driver has been at it. A driver sent to a
        // kerb slot or a lot that was taken on arrival starts that leg at
        // one try again, so only the clock tells how long the hunt has run.
        // [r26-movebugs] (PT31-17) Counted from the car's own start.
        // A driver already at it on an earlier leg (sent to a kerb slot or
        // a lot that was taken) keeps the clock from then.
        if self.traffic.cars[car_id].drive.hunt_since == 0 {
            let now = self.clock.tick.max(1);
            let began = self.citizens.get(driver).map(|c| c.commute.search_since).filter(|&t| t > 0 && t <= now).unwrap_or(now);
            self.traffic.cars[car_id].drive.hunt_since = began;
        }
        let hunted = self.hunted_for(&self.traffic.cars[car_id], self.clock.tick);
        // After a few fruitless rounds (or a while at it) the driver looks
        // further, and at slots where parking is banned (a fine, maybe the
        // tow truck).
        let desperate = tries >= MAX_TRIES || hunted > HUNT_DESPERATE;
        // [parking] Hours of circling help nobody: past `HUNT_GIVE_UP` the
        // driver stops looking and leaves the car wherever it can.
        let worn_out = hunted > HUNT_GIVE_UP;
        let reach = if desperate { KERB_WALK * 2.0 } else { KERB_WALK };
        let mut slots: Vec<(KerbSlot, f32)> = if worn_out { Vec::new() } else { self.free_kerbs_near(target, reach, 5).into_iter().map(|k| (k, 0.0)).collect() };
        if desperate && !worn_out {
            slots.extend(self.free_illegal_slots_near(target, KERB_WALK, 3).into_iter().map(|k| (k, 12.0)));
        }
        for (k, risk) in slots {
            let walk_min = k.pos.distance(target) / walk + risk;
            if k.pos.distance(pos) < 14.0 {
                // Right here: pull in.
                options.push((walk_min, Vec::new(), 0.0, Errand::ToKerb, Some(k)));
                continue;
            }
            let Some((goal, s_end, _)) = self.traffic.net.nearest_lane_on(k.segment, k.pos) else { continue };
            let Some(route) = self.traffic.route_from_here(car_id, goal, s_end) else { continue };
            let m = self.traffic.route_metres(car_id, &route, s_end);
            options.push((walk_min + m / drive, route, s_end, Errand::ToKerb, None));
        }
        let mut lots: Vec<(f32, BuildingId, f32)> = self
            .buildings
            .iter()
            // [r18-parking] And the spaces buildings let.
            .filter(|(id, _)| self.lot_open(*id) || self.spaces_to_let(*id) > 0)
            .filter_map(|(id, b)| self.lots.get(b.lot).map(|l| (l.center.distance(target), id, self.parking_fee_at(id))))
            // [parking] A driver who has been at it a while walks further
            // from a lot, and a lot still beats leaving the car anywhere.
            .filter(|(d, _, _)| *d <= if desperate { LOT_WALK * 2.0 } else { LOT_WALK })
            .collect();
        lots.sort_by(|a, b| a.0.total_cmp(&b.0));
        // [bridge-riders] Worn out, a driver no longer sets off for a lot
        // across town: that sent hunters who had given up (stuck in a
        // queue) off on another long drive, into the next queue, for hours.
        if worn_out {
            lots.clear();
        }
        for (d, b, fee) in lots.into_iter().take(3) {
            let Some((seg, pt)) = self.truck_stop(b) else { continue };
            let Some((goal, s_end, _)) = self.traffic.net.nearest_lane_on(seg, pt) else { continue };
            let Some(route) = self.traffic.route_from_here(car_id, goal, s_end) else { continue };
            let m = self.traffic.route_metres(car_id, &route, s_end);
            options.push((d / walk + m / drive + fee * money_w, route, s_end, Errand::ToLot(b), None));
        }
        let best = options.into_iter().min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, route, s_end, errand, here)) = best {
            if let Some(k) = here {
                let spot = self.kerb_spot(k);
                self.finish_park(car_id, vid, spot, tries);
                return;
            }
            if self.traffic.follow(car_id, route, s_end) {
                self.traffic.cars[car_id].errand = errand;
                return;
            }
        }
        // Nothing free in sight (or no way to it from here: lanes never
        // lead back onto the one the car is on): drive round the block
        // and look again.
        // [review] One search counts once toward the parking trouble, even
        // when the circling finds no street and it gives up at once.
        let mut counted = false;
        if tries < GIVE_UP && !worn_out {
            let r = if desperate { SEARCH_RADIUS * 2.0 } else { SEARCH_RADIUS };
            let mut segs: Vec<SegmentId> = self.roads.segments_in_box(target - Vec2::splat(r), target + Vec2::splat(r)).filter(|&s| self.roads.try_segment(s).is_some_and(|g| g.is_street() && !g.is_highway() && g.lanes() > 0)).collect();
            segs.sort_by_key(|s| s.0);
            if tries == 0 {
                self.vehicles.stats.circled_today += 1;
                self.economy.parking_street_today += 1;
                self.economy.parking_shortage_at = Some(target);
                counted = true;
            }
            for _ in 0..4 {
                let Some(&sid) = segs.choose(&mut self.rng) else { break };
                let (a, b) = self.roads.segment_points(sid);
                let mid = a.lerp(b, 0.5);
                if mid.distance(pos) < 30.0 {
                    continue;
                }
                if let Some((goal, s_end, _)) = self.traffic.net.nearest_lane_on(sid, mid) {
                    if self.traffic.redirect(car_id, goal, s_end) {
                        self.traffic.cars[car_id].errand = Errand::Search { tries: tries + 1 };
                        return;
                    }
                }
            }
        }
        // Gave up: onto the street, wherever.
        if tries == 0 && !counted {
            self.economy.parking_street_today += 1;
            self.economy.parking_shortage_at = Some(target);
        }
        // [r18-parking] Near where the driver was going, not where the
        // circling left the car: a hunter giving up up to 500 m off left
        // the car there (on Harvey's day-81 save 1,338 of the 2,420 cars
        // stranded beyond 320 m of owner and home stood in such places).
        match self.overflow_spot_near(target, pos) {
            Some(spot) => self.finish_park(car_id, vid, spot, tries.max(1)),
            None if !worn_out => {
                // Not one free slot within reach: keep driving round.
                if let Some(c) = self.traffic.cars.get_mut(car_id) {
                    c.errand = Errand::Search { tries: MAX_TRIES };
                }
                self.circle(car_id, target);
            }
            None => {
                // An hour of it and not one slot free within 700 m: the car
                // is left close by, squeezed in at the kerb (it used to drive
                // round for good: drivers hunting two to ten hours for a
                // space, through the jam they were part of).
                // [r11-parking] At a free corner of a street near where it
                // stands, never in its lane: on a roundabout, a slip road or
                // the highway, with no corner near, it drives on (a car given
                // up in a roundabout's queue was left in the ring, and the
                // traffic drove through it).
                match self.free_squeeze_near(target, SQUEEZE_REACH[1]).or_else(|| self.free_squeeze_near(pos, SQUEEZE_REACH[0])) {
                    Some(k) => {
                        let spot = ParkSpot { kind: ParkKind::Overflow, segment: Some(k.segment), side: k.side, slot: k.slot, pos: k.pos, heading: k.heading, since: self.clock.tick, ..Default::default() };
                        self.finish_park(car_id, vid, spot, tries.max(1));
                    }
                    None => {
                        if let Some(c) = self.traffic.cars.get_mut(car_id) {
                            c.errand = Errand::Search { tries: MAX_TRIES };
                        }
                        self.circle(car_id, target);
                    }
                }
            }
        }
    }

    /// [parking] Drive round the block towards some street near `target`.
    pub(super) fn circle(&mut self, car_id: CarId, target: Vec2) {
        let r = SEARCH_RADIUS * 2.0;
        let mut segs: Vec<SegmentId> = self.roads.segments_in_box(target - Vec2::splat(r), target + Vec2::splat(r)).filter(|&s| self.roads.try_segment(s).is_some_and(|g| g.is_street() && !g.is_highway() && g.lanes() > 0)).collect();
        segs.sort_by_key(|s| s.0);
        for _ in 0..6 {
            let Some(&sid) = segs.choose(&mut self.rng) else { break };
            let (a, b) = self.roads.segment_points(sid);
            if let Some((goal, s_end, _)) = self.traffic.net.nearest_lane_on(sid, a.lerp(b, 0.5)) {
                if self.traffic.redirect(car_id, goal, s_end) {
                    return;
                }
            }
        }
    }

    /// Pay a parking business for a space.
    pub(in crate::world) fn pay_lot(&mut self, driver: CitizenId, b: BuildingId) {
        let tick = self.clock.tick;
        let (fee, name) = (self.parking_fee_at(b), self.buildings[b].name.clone());
        // [ledger] From the driver's pocket.
        let payer = if self.citizens.contains_key(driver) { Account::Person(driver) } else { Account::Outside };
        if self.vehicles.city_lots.contains_key(&b) {
            // [parking] A lot the city runs: the fee goes to the treasury.
            self.pay_city(payer, Flow::ParkingFees, fee, Some(Item::Building(b)));
            self.enforcement.stats.city_lot_fees_today += fee;
            if let Some(bz) = self.buildings[b].business.as_mut() {
                bz.deals += 1;
            }
        } else if let Some(bz) = self.buildings[b].business.as_mut() {
            bz.revenue_today += fee;
            bz.deals += 1;
            self.transfer(payer, Account::Business(b), fee, Kind::Fees);
        } else {
            self.transfer(payer, Account::Outside, fee, Kind::Fees);
        }
        self.economy.parking_fees_today += fee;
        // [r18-parking] A space a building lets.
        if !self.buildings[b].is_parking() {
            self.vehicles.market.stats.let_today += 1;
            self.vehicles.market.stats.let_fees_today += fee;
        }
        let roll = self.rng.random_bool(0.05);
        if let Some(c) = self.citizens.get_mut(driver) {
            c.commute.fee += fee;
            if roll {
                c.remember(tick, format!("Paid {fee:.0} to park at {name}."));
            }
        }
    }

    /// The car is in its space: off the road, into the record; the driver
    /// gets out and walks the rest.
    pub(super) fn finish_park(&mut self, car_id: CarId, vid: VehicleId, spot: ParkSpot, tries: u8) {
        // [r26-movebugs] (PT31-17) A delivery parking on its own.
        if self.traffic.cars.get(car_id).is_some_and(|c| c.errand == Errand::Deliver) || self.delivery_hunting(car_id) {
            self.vehicles.stats.deliveries_arrived_total += 1;
        }
        let Some(car) = self.traffic.remove_car(car_id) else { return };
        // [r7-citizen-story] Its owner home for the night (or the new car
        // delivered there): the residents' permit covers the street it is on.
        let owner_home = self.vehicles.cars.get(vid).and_then(|v| self.citizens.get(v.owner)).and_then(|o| o.home);
        let coming_home = owner_home.is_some() && (car.errand == Errand::Deliver || self.citizens.get(car.citizen).is_some_and(|d| matches!(d.activity, Activity::Driving { to, purpose: Purpose::Home, .. } if to == owner_home)));
        let spot = ParkSpot { resident: coming_home && spot.kind == ParkKind::Kerb, ..spot };
        self.park_at(vid, spot);
        let slot = match spot.kind {
            ParkKind::Home | ParkKind::Building | ParkKind::Dealer | ParkKind::Hooked | ParkKind::Pound | ParkKind::Ferry => 0,
            ParkKind::Lot => 1,
            ParkKind::Kerb => 2,
            ParkKind::Overflow => 3,
        };
        self.vehicles.stats.parked_today[slot] += 1;
        let tick = self.clock.tick;
        if car.errand == Errand::Deliver {
            let owner = self.vehicles.cars[vid].owner;
            if let Some(c) = self.citizens.get_mut(owner) {
                c.remember(tick, "The new wheels were delivered to the door.");
            }
            return;
        }
        let driver = car.citizen;
        // [r18-parking] Parked far off or squeezed in: the parking fell short there.
        self.note_parked(driver, &spot, tries);
        let secs = self.config.traffic_seconds_per_tick;
        let roll = self.rng.random_bool(0.15);
        // [r22-traffic] (CL14) Where the trip was going, for what parking
        // costs there.
        let dest = match self.citizens.get(driver).map(|c| &c.activity) {
            Some(Activity::Driving { to: Some(b), .. }) => self.building_entrance(*b),
            _ => None,
        };
        let walk = self.config.walk_speed.max(0.1);
        let Some(c) = self.citizens.get_mut(driver) else { return };
        if c.commute.search_since > 0 {
            let s = tick.saturating_sub(c.commute.search_since) as f32 * secs;
            c.commute.searched += s;
            c.commute.search_since = 0;
            self.vehicles.stats.search_seconds_today += s;
        }
        if let Some(d) = dest {
            let lost = c.commute.searched / secs + spot.pos.distance(d) / walk;
            self.learn_parking(d, lost);
        }
        let Some(c) = self.citizens.get_mut(driver) else { return };
        if c.commute.drive_since > 0 {
            c.commute.drive_minutes = tick.saturating_sub(c.commute.drive_since) as f32;
            c.commute.drive_since = 0;
        }
        // [rage] How the drive went to their head; the anger stays in the car.
        c.commute.rage = c.commute.rage.max(car.drive.anger_peak);
        if car.drive.expected_min > 0.0 {
            c.commute.expected_drive = car.drive.expected_min;
        }
        if spot.kind == ParkKind::Overflow {
            c.mood = (c.mood - 0.03).max(0.0);
            if roll {
                c.remember(tick, "Circled for ages. Nowhere to park, so I left it on the street.");
            }
            self.concerns.said(tick, driver, c, crate::concerns::Concern::Parking, 0.4, "Circled for ages. Nowhere to park, so I left it on the street.");
            self.travel.note(driver, crate::travel_log::ev::NO_SPACE, 0.0);
        } else if tries >= 2 && roll {
            c.remember(tick, "Went round the block twice before I found a space.");
            self.concerns.heard(driver, c, crate::concerns::Concern::Parking, 0.2);
        }
        self.walk_from_car(driver, spot.pos);
    }

    /// Out of the car at `from`: walk to the destination, or be there.
    pub(in crate::world) fn walk_from_car(&mut self, id: CitizenId, from: Vec2) {
        let Some(c) = self.citizens.get(id) else { return };
        let (to, purpose) = match &c.activity {
            Activity::Driving { to, purpose, .. } => (*to, *purpose),
            _ => return,
        };
        let Some(entrance) = to.and_then(|b| self.building_entrance(b)) else {
            let c = &mut self.citizens[id];
            c.pos = from;
            self.arrive(id);
            return;
        };
        if from.distance(entrance) < GET_OUT {
            let c = &mut self.citizens[id];
            c.pos = from;
            self.arrive(id);
            return;
        }
        let mut path = match self.walk.route(from, entrance) {
            Some((pts, _)) => pts,
            None => vec![from],
        };
        path.push(entrance);
        let c = &mut self.citizens[id];
        c.pos = from;
        c.mode = TravelMode::Walk;
        c.commute.walk_after = from.distance(entrance);
        c.activity = Activity::Traveling { to, purpose, path, idx: 0 };
    }
}

/// [r25-realmin] Weigh money against real minutes in every mode and parking
/// choice (`World::real_money_weight`). Off: measured, it took most riders
/// off the buses and the metro in today's small cities (see the doc there);
/// on once the time scale is decided.
pub(in crate::world) const REAL_VALUE_OF_TIME: bool = false;
