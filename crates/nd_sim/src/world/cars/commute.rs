//! [carlife] Setting off by car, and how the trip felt.

use super::*;

/// [r21-trips] Weight of each finished drive in the town's running drive
/// overhead (`CarStats::drive_overhead`): some 4,600 drives a day on
/// Harvey's day-82 city, so about a day's worth sets it.
const DRIVE_OVERHEAD_RATE: f32 = 0.002;
/// [r25-commute] A trip that begins within this of the home's door set
/// off from home (the door, the kerb, the car parked outside).
const FROM_HOME_REACH: f32 = 80.0;
/// [r25-commute] A journey to work begun again in the street this long
/// after it left home is another day's (someone stranded overnight).
const JOURNEY_MAX: u64 = crate::clock::MINUTES_PER_DAY;

impl World {
    /// The citizen's car, if it is parked within reach of `near`.
    pub(in crate::world) fn car_ready(&self, id: CitizenId, near: Vec2) -> Option<(VehicleId, Vec2)> {
        self.car_ready_within(id, near, CAR_REACH)
    }

    /// [r18-motion] `car_ready` within `reach` of `near`.
    pub(in crate::world) fn car_ready_within(&self, id: CitizenId, near: Vec2, reach: f32) -> Option<(VehicleId, Vec2)> {
        // `owns_car` mirrors `car`; a test or a tool clearing it means "no car".
        let c = self.citizens.get(id).filter(|c| c.owns_car)?;
        let vid = c.car?;
        let spot = self.vehicles.cars.get(vid)?.spot()?;
        // [boot] A clamped car goes nowhere.
        (!matches!(spot.kind, ParkKind::Dealer | ParkKind::Hooked | ParkKind::Pound) && !spot.booted && spot.pos.distance(near) <= reach).then_some((vid, spot.pos))
    }

    /// Get in and drive to `target`. False when the car cannot get there
    /// (no route); the citizen is then left as they were.
    pub(in crate::world) fn start_drive(&mut self, id: CitizenId, vid: VehicleId, target: BuildingId, purpose: Purpose) -> bool {
        crate::prof_scope!("start_drive");
        let Some(lot) = self.building_lot(target) else { return false };
        let Some((ct_seg, ct_pt)) = lot.car_segment.map(|s| (s, lot.car_point)) else { return false };
        let spot = self.vehicles.cars.get(vid).and_then(|c| c.spot().copied());
        if spot.is_some_and(|s| s.kind == ParkKind::Hooked) {
            return false;
        }
        // [r22-traffic] (CL15) Off either side of the street, to either
        // side at the far end; not to a pier or a stop (the car ferry's lanes
        // are on their own side).
        let either = purpose != Purpose::ToStop;
        // [r26-traffic] (PT31-23) Parking planned with the route: a car
        // park with room a few minutes' walk from the door is driven to
        // straight away (`plan_parking`), not found after a hunt. Not on
        // a run with a stop on the way (the school) or to a bus stop.
        let lots = either && !self.rides.onward.iter().any(|l| l.driver == id);
        let door = lot.entrance();
        let to_lot = if lots { self.plan_parking(id, target, door, true, spot.and_then(|s| s.building)).and_then(|p| p.lot.map(|b| (p.stop, b))) } else { None };
        let car = match to_lot {
            Some(((seg, pt), b)) => self.drive_from_spot_with(vid, seg, pt, id, Errand::ToLot(b), either),
            None => None,
        };
        let Some(car) = car.or_else(|| self.drive_from_spot_with(vid, ct_seg, ct_pt, id, Errand::Trip, either)) else { return false };
        // [r26-traffic] The ETA of the route it pulls out on, at the roads'
        // speeds now: what the trip card's drive is timed against.
        let eta = self.traffic.cars.get(car).map_or(0.0, |c| self.traffic.route_eta_seconds(&c.route, c.s, c.s_end) / self.config.traffic_seconds_per_tick.max(0.1));
        // [parking] Fetching it from the pound: pay to get it out.
        // [r7-citizen-story] The way there (on foot, by bike, by bus) is a
        // trip of its own, over at the pound: the drive on is the next one,
        // so neither the memories nor the travel history count the ride
        // there and the drive home as one long bike ride.
        if let Some(s) = spot.filter(|s| s.kind == ParkKind::Pound) {
            let origin = self.citizens.get(id).and_then(|c| c.inside).or(s.building);
            if self.citizens.get(id).is_some_and(|c| c.commute.mode.is_some()) {
                self.log_arrived(id, s.building);
                self.end_trip(id);
            }
            // "Coming from" the pound, not wherever they last went indoors.
            if let Some(b) = s.building {
                self.note_left(id, b);
            }
            let from = self.citizens.get(id).map_or(s.pos, |c| c.pos);
            self.log_leg(id, origin, target, purpose, crate::travel_log::mode_bit(TripMode::Car), true);
            let dist = self.building_entrance(target).map_or(0.0, |e| e.distance(from));
            self.begin_trip(id, TripMode::Car, dist);
            self.pay_release(id, s);
        } else {
            self.travel.add_mode(id, crate::travel_log::mode_bit(TripMode::Car));
        }
        self.leave_building(id);
        let (pos, heading, model) = {
            let c = &self.traffic.cars[car];
            (c.pos, c.heading, c.model)
        };
        let c = &mut self.citizens[id];
        c.pos = pos;
        c.prev_pos = pos;
        c.heading = heading;
        c.vehicle = Some(model);
        c.to_car = None;
        c.commute.drive_since = self.clock.tick.max(1);
        c.commute.eta_drive = eta;
        c.activity = Activity::Driving { car, to: Some(target), purpose };
        true
    }

    /// Walk to the parked car first, then drive (`arrive` picks it up).
    pub(in crate::world) fn walk_to_car(&mut self, id: CitizenId, vid: VehicleId, at: Vec2, target: BuildingId, purpose: Purpose, from: Vec2) {
        crate::prof_scope!("walk_to_car");
        let bike_to_hand = self.bike_to_hand_for_car(id, from);
        let exit = self.leave_building(id);
        let start = exit.unwrap_or(from);
        let mut path = match self.walk.route(start, at) {
            Some((pts, _)) => pts,
            None => vec![start],
        };
        path.push(at);
        let c = &mut self.citizens[id];
        c.pos = start;
        c.prev_pos = start;
        // [r18-motion] A bike owner rides to a car parked well off.
        // [r19-follow] Only with the bike to hand (it was ridden from a diner
        // with the bike locked at home, or from a shop with it left at work).
        c.mode = if bike_to_hand && start.distance(at) > RIDE_TO_CAR_OVER { TravelMode::Bike } else { TravelMode::Walk };
        c.to_car = Some(ToCar { car: vid, to: target, purpose });
        c.activity = Activity::Traveling { to: Some(target), purpose, path, idx: 0 };
    }

    /// [r19-follow] Whether a bike owner setting off from `from` to fetch the
    /// car has the bike with them: riding it, locked up within a short walk,
    /// or at home while they set off from home. (`bike_here`'s 600 m reach
    /// round home is for a trip that passes home; the walk to the car goes
    /// straight there, so a bike at home across the road would appear from
    /// nowhere.) With bike parking off, every owner has it, as before.
    pub(in crate::world) fn bike_to_hand_for_car(&self, id: CitizenId, from: Vec2) -> bool {
        let Some(c) = self.citizens.get(id).filter(|c| c.owns_bike) else { return false };
        if self.vehicles.bikes.disabled {
            return true;
        }
        match self.vehicles.bikes.bikes.get(&id).map(|b| b.at) {
            Some(crate::bike_parking::BikeSpot::Along) => true,
            Some(_) => self.bike_waiting_here(id, from),
            None => c.home.is_some_and(|h| c.inside == Some(h) || matches!(c.activity, Activity::AtHome) || self.building_entrance(h).is_some_and(|e| e.distance(from) < BIKE_AT_HOME_DOOR)),
        }
    }

    /// The trip under way began: note its mode and when.
    pub(in crate::world) fn begin_trip(&mut self, id: CitizenId, mode: TripMode, distance: f32) {
        crate::prof_scope!("tt_begin_trip");
        crate::prof_scope!("begin_trip");
        self.clear_stuck(id);
        let tick = self.clock.tick;
        // [r24-stress] Set off from home (for the trip-to-work minutes).
        // [r25-commute] And still at its door: a trip begun out in the
        // street later (the first way failed, a wait, an errand given up)
        // had "left from home" too and was timed from wherever it began.
        let left_home = self.journeys.left_from.get(&id).is_some_and(|b| self.citizens.get(id).is_some_and(|c| c.home == Some(*b)));
        let at_door = left_home && self.citizens.get(id).is_some_and(|c| c.home.and_then(|h| self.building_entrance(h)).is_some_and(|e| e.distance(c.pos) <= FROM_HOME_REACH));
        // [r25-commute] (fix pass) Such a trip, when it is the same
        // journey to work going on (set off from the door for work, not
        // been indoors anywhere since, within `JOURNEY_MAX`), keeps the
        // journey's start: those are the worst commutes, and dropping them
        // read the town's trips shorter than they are.
        let to_work = self.citizens.get(id).is_some_and(|c| c.trip_purpose() == Some(Purpose::Work));
        let c = &mut self.citizens[id];
        let going_on = left_home && to_work && c.commute.journey_since != 0 && tick.saturating_sub(c.commute.journey_since) <= JOURNEY_MAX;
        c.commute.journey_since = match (at_door && to_work, going_on) {
            (true, _) => tick,
            (false, true) => c.commute.journey_since,
            _ => 0,
        };
        c.commute.from_home = at_door || going_on;
        c.commute.mode = Some(mode);
        c.commute.started = tick;
        c.commute.distance = distance;
        c.commute.searched = 0.0;
        c.commute.search_since = 0;
        c.commute.fee = 0.0;
        c.commute.toll = 0.0;
        // [r22-traffic] (CL15) A drive begun from the car at the door was
        // already under way (`start_drive` ran first): its start was wiped
        // here, so its time was never measured (the whole trip counted as
        // the drive, the walk from the car included) and the town's drive
        // overhead learned only from drives fetched from a car further off.
        if !matches!(c.activity, Activity::Driving { .. }) {
            c.commute.drive_since = 0;
        }
        c.commute.drive_minutes = 0.0;
        c.commute.walk_after = 0.0;
        c.commute.rage = 0.0;
        c.commute.expected_drive = 0.0;
        // [r26-traffic] A drive under way already (from the car at the
        // door) keeps the ETA it set off with.
        if !matches!(c.activity, Activity::Driving { .. }) {
            c.commute.eta_drive = 0.0;
        }
        self.vehicles.stats.trips_today[mode.index()] += 1;
    }

    /// Riders who waited for hours and gave up: transit let them down.
    pub(in crate::world) fn transit_failed(&mut self, id: CitizenId) {
        let tick = self.clock.tick;
        let Some(c) = self.citizens.get_mut(id) else { return };
        let mode = c.commute.mode.filter(|m| matches!(m, TripMode::Bus | TripMode::Train | TripMode::Subway | TripMode::Ferry | TripMode::Cable)).unwrap_or(TripMode::Bus);
        c.commute.feel(mode, 3.0);
        c.remember(tick, match mode {
            TripMode::Train => "Waited hours for a train that never came.",
            TripMode::Subway => "Stood on the metro platform for hours. Nothing came.",
            TripMode::Ferry => "A whole night on the pier. The boat never came.",
            TripMode::Cable => "Stood in the cable car station for hours. The cabins never came.",
            _ => "Waited hours for a bus that never came.",
        });
        self.concerns.heard(id, c, crate::concerns::Concern::Commute, 0.5);
        self.travel.note(id, crate::travel_log::ev::TRANSIT_FAILED, 0.0);
    }

    /// The trip is over: how bad was it? Slow trips hurt by mode (a long
    /// walk, a slow ride, a jam), and so do searching for a space and the
    /// fee. Memories of the worst.
    pub(in crate::world) fn end_trip(&mut self, id: CitizenId) {
        let tick = self.clock.tick;
        let secs = self.config.traffic_seconds_per_tick;
        let (walk, bike) = (self.config.walk_speed.max(0.1), self.config.bike_speed.max(0.1));
        let Some(c) = self.citizens.get_mut(id) else { return };
        let Some(mode) = c.commute.mode.take() else { return };
        let mut overhead: Option<f32> = None;
        let mut eta: Option<(f32, f32)> = None;
        let started = c.commute.started;
        let minutes = tick.saturating_sub(c.commute.started) as f32;
        let d = c.commute.distance;
        let frail = matches!(c.stage(), crate::citizens::LifeStage::Child | crate::citizens::LifeStage::Retiree);
        // Minutes over what the trip "should" take, in bad half-hours.
        let pain = match mode {
            TripMode::Walk => (minutes - 25.0).max(0.0) / 30.0 * if frail { 1.4 } else { 1.0 },
            TripMode::Bike => (minutes - 35.0).max(0.0) / 30.0 + (d / bike - 60.0).max(0.0) / 60.0,
            // [pt-transit] Against twice walking pace door to door, plus
            // a wait: the walks to and from the stop are part of any ride,
            // and four times walking pace (the old mark) no bus here could
            // make on a short trip, so every rider came off it hurting and
            // chose the bus less next time.
            TripMode::Bus | TripMode::Train | TripMode::Subway | TripMode::Cable => (minutes - (d / (walk * 2.0) + 25.0)).max(0.0) / 30.0,
            // [taxis] The wait at the kerb and the ride against a drive.
            TripMode::Taxi => (minutes - (d * 1.3 / (9.0 * secs) + 12.0)).max(0.0) / 30.0,
            // [ferry-islands] Islanders expect the crossing to take its time.
            TripMode::Ferry => (minutes - (d / (walk * 2.0) + super::super::islands::FERRY_GRACE)).max(0.0) / 30.0,
            TripMode::Car => {
                // The drive against free flow (about 9 m/s door to door);
                // the hunt for a space, the fee and the walk from the car
                // are the parking's share.
                let free = d * 1.3 / (9.0 * secs) + 4.0;
                let driving = if c.commute.drive_minutes > 0.0 { c.commute.drive_minutes - c.commute.searched / secs } else { minutes };
                // [r21-trips] How much longer than free flow drives here
                // take, for the next driver's estimate (a drive actually
                // timed only).
                if c.commute.drive_minutes > 0.0 {
                    let o = &mut overhead;
                    *o = Some((driving - free).clamp(0.0, super::jam::OVERHEAD_CAP));
                    // [r26-traffic] The drive against the navigation ETA it
                    // set off with (a report: `CarStats::eta_*`).
                    if c.commute.eta_drive > 0.0 {
                        eta = Some((c.commute.eta_drive, driving.max(0.0)));
                    }
                }
                let jam = (driving - free * 2.0 - 5.0).max(0.0) / 30.0;
                let search = c.commute.searched / secs / 20.0;
                let fee = c.commute.fee / 6.0;
                let walk_back = (c.commute.walk_after - 80.0).max(0.0) / 200.0;
                let parking = search + fee + walk_back;
                c.commute.parking_pain += (parking - c.commute.parking_pain) * 0.4;
                // [tolls] Tolls hurt like a fee, and are expected next time.
                let toll = c.commute.toll;
                c.commute.toll_avg += (toll - c.commute.toll_avg) * 0.4;
                // [rage] Losing your temper makes a bad drive feel worse.
                jam + parking + toll / 6.0 + c.commute.rage * 0.8
            }
        };
        c.commute.feel(mode, pain);
        c.commute.last_minutes = minutes as u32;
        if let Some(x) = overhead {
            let st = &mut self.vehicles.stats;
            st.drive_overhead_n = (st.drive_overhead_n + 1).min(500);
            let k = (1.0 / st.drive_overhead_n as f32).max(DRIVE_OVERHEAD_RATE);
            st.drive_overhead += (x - st.drive_overhead) * k;
            self.learn_drive_hour(started, x);
        }
        if let Some((e, d)) = eta {
            let st = &mut self.vehicles.stats;
            st.eta_drives_today += 1;
            st.eta_minutes_today += e;
            st.eta_drove_today += d;
        }
        // [economy] A long walk: a bike would have helped (bike shops).
        if mode == TripMode::Walk && minutes >= 25.0 {
            self.pressure.long_walks_today += 1;
        }
        let Some(c) = self.citizens.get_mut(id) else { return };
        if mode == TripMode::Car && c.commute.rage >= 0.5 {
            // [rage] Always remembered: it is a story they will tell.
            let expected = c.commute.expected_drive.max(1.0);
            c.remember(tick, format!("Lost my temper in traffic: {minutes:.0} minutes for what should be a {expected:.0}-minute drive."));
            self.concerns.heard(id, c, crate::concerns::Concern::Commute, 0.3);
        } else if pain >= 1.5 && (tick + key64(id)) % 3 == 0 {
            let text = match mode {
                TripMode::Car if c.commute.searched / secs > 15.0 => format!("{:.0} minutes hunting for a parking space. Driving here is a chore.", c.commute.searched / secs),
                TripMode::Car => format!("{minutes:.0} minutes stuck in traffic. There has to be a better way."),
                TripMode::Walk => format!("{minutes:.0} minutes on foot. My feet are done."),
                TripMode::Bike => format!("{minutes:.0} minutes in the saddle. Too far to ride."),
                TripMode::Bus | TripMode::Train | TripMode::Subway => format!("{minutes:.0} minutes on transit for that. Crawling."),
                TripMode::Taxi => format!("{minutes:.0} minutes for a cab ride. Waited forever at the kerb."),
                TripMode::Ferry => format!("{minutes:.0} minutes door to door, most of it waiting for the boat. Island life."),
                TripMode::Cable => format!("{minutes:.0} minutes for that, queueing for the cable car."),
            };
            c.remember(tick, text);
            let k = if mode == TripMode::Car && c.commute.searched / secs > 15.0 { crate::concerns::Concern::Parking } else { crate::concerns::Concern::Commute };
            self.concerns.heard(id, c, k, (pain / 4.0).clamp(0.3, 0.8));
        }
    }
}
