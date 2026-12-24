//! The tick: the midnight work (`daily`), the staggered periodic jobs
//! (`periodic`), then every system's step in a fixed order; and the traffic
//! step with its arrivals handed to the systems that own them.

use super::*;

/// [r38-load] The night's heavy passes, each a minute of the day and what
/// runs then, in the order they had when they were all part of the midnight
/// tick (half a second of it on a city of 27,000). On minutes clear of the
/// other staggered jobs (`periodic`). The wages and rents are paid before
/// the businesses close their books, which are closed before the owners,
/// towers and corps read them.
///
/// What is left in the midnight tick (`daily`) used to run after the
/// households' day and the businesses' books, and runs before them now:
/// - the day's record has the treasury and the head count as the day ended,
///   without the night's income, deaths and births (those are the new day's);
/// - the pressures (`daily_pressure`) go by households and by shops in debt
///   as the night before left them; a business going under tells them itself
///   (`cool_down`);
/// - the hotels' nights are in the books closed minutes later, not in the
///   next night's;
/// - district work, beaches and parks touch moods and grants only, and the
///   rest roll counts of their own, which no pass here reads.
///
/// No pass here may zero a count the day record or a window calls today's:
/// the new day has booked into it by then (`roll_day_counts`).
pub(super) const NIGHT: [(u64, fn(&mut World)); 13] = [
    // [r23-life] Ages, deaths, births and new households, before the
    // households' day.
    (3, |w| crate::prof!("daily_life", w.daily_life())),
    (4, |w| w.daily_households(0, 4)),
    (5, |w| w.daily_households(1, 4)),
    (6, |w| w.daily_households(2, 4)),
    (8, |w| w.daily_households(3, 4)),
    // [r23-market] Liveability, the unhappy, rents and wages.
    (9, |w| crate::prof!("du_places_and_stress", w.daily_places_and_stress())),
    (11, |w| {
        crate::prof!("du_liveability", w.live_and_markets());
        crate::prof!("du_daily_businesses", w.daily_businesses());
    }),
    // [tenants] Shut tenants out, empty units let, growing businesses into
    // the unit next door.
    (14, |w| crate::prof!("du_daily_tenants", w.daily_tenants())),
    (16, |w| {
        w.fade_commutes();
        w.daily_places();
    }),
    // [social] ties fade, friends help, groups form and make things
    (18, |w| w.daily_social()),
    // [land] Buyouts, branches, merges, McMansions, billionaires.
    (19, |w| w.daily_estate()),
    // [supertall] Tower developers' money, and maybe a new project.
    // [megacorp] Mega-corps and campuses grow.
    (26, |w| {
        crate::prof!("daily_towers", w.daily_towers());
        crate::prof!("daily_corps", w.daily_corps());
    }),
    // [megablocks] Their arcologies: tallies, jobs inside, new projects.
    (28, |w| crate::prof!("daily_megablocks", w.daily_megablocks())),
];

impl World {
    pub fn tick(&mut self, minds: &mut dyn MindProvider) {
        // [park-paths] A path whose park went since the last tick is cut back.
        crate::prof!("settle_path_links", self.settle_path_links());
        // [under-construction] Park walkways and gates shut while their
        // building is a site.
        crate::prof!("refresh_closed_grounds", self.refresh_closed_grounds());
        self.clock.advance();
        let tick = self.clock.tick;
        // [r22-traffic] (CL14) The roads' fill as everyone deciding this
        // tick sees it.
        // [r26-traffic] The lanes driven end to end since, timed (the ETA).
        crate::prof!("clock_lanes", self.clock_lanes());
        // [ledger] Every move this tick is stamped with it.
        self.economy.bank.now = tick;
        if self.clock.minute_of_day() == 0 {
            crate::prof!("daily", self.daily());
        }
        self.periodic(tick);
        self.night();
        // [r42-hkbugs] Whoever just lost their home with its building.
        if !self.society.homeless.displaced.is_empty() {
            crate::prof!("rehouse_displaced", self.rehouse_displaced());
        }
        // [r19-midnight] The cars chosen at midnight, a few a tick after it.
        if !self.vehicles.buys_due.is_empty() && self.clock.minute_of_day() != 0 {
            crate::prof!("car_buys_due", self.car_buys_due());
        }
        // [pt-walk] Stranded areas, when the networks changed (and hourly).
        crate::prof!("step_connectivity", self.step_connectivity());
        // [megacorp] Students to class and out at night.
        crate::prof!("step_campus", self.step_campus());
        // [parking] Drivers worn out by the hunt and stuck in a queue leave
        // the car where it stands.
        if tick % 5 == 2 {
            crate::prof!("hunters_give_up", self.hunters_give_up());
        }
        // [parking] Hunters turn into a lot with room they are passing.
        if tick % 2 == 1 {
            crate::prof!("hunters_spot_lots", self.hunters_spot_lots());
        }
        // Answers a mind worked out in the background (an LLM's) land
        // whenever they are ready. Someone mid-journey (driving, on a bus or
        // train, waiting at the stop) keeps going: only the thought and the
        // memory are taken now, and the next decision asks again (REVIEW2
        // M4: acting on it stranded cars and bus riders).
        for (id, decision) in minds.poll() {
            if self.citizens.contains_key(id) {
                self.apply_late_decision(id, decision);
            }
        }
        // Late answers nobody came back for (they are still out, or gone).
        if tick % 60 == 0 {
            self.deferred_intents.retain(|_, (_, at)| tick.saturating_sub(*at) <= trips::DEFERRED_INTENT_TTL);
        }
        crate::prof!("step_traffic", self.step_traffic());
        // [road-inspect] The vehicles that drove onto each piece, counted.
        crate::prof!("log_road_traffic", self.log_road_traffic());
        // [land] Billionaires' convoys form and follow.
        crate::prof!("step_convoys", self.step_convoys());
        crate::prof!("step_air", self.step_air());
        crate::prof!("step_airports", self.step_airports());
        crate::prof!("step_taxis", self.step_taxis());
        // [r14-foodtrucks] Food trucks out to the crowds and home.
        crate::prof!("step_food_trucks", self.step_food_trucks());
        // [r42-hkbugs] Home by the last metro, train or bus.
        if tick % 30 == 11 {
            crate::prof!("catch_the_last_train", self.catch_the_last_train());
        }
        // [ped-highway] Nobody stands about on a highway or ramp.
        if tick % kerbside::STRANDED_SWEEP_EVERY == 7 {
            crate::prof!("rescue_stranded", self.rescue_stranded());
            // [walk-crossings] Nor in a street's lanes.
            crate::prof!("clear_carriageways", self.clear_carriageways());
        }
        crate::prof!("step_driving", self.step_driving());
        crate::prof!("step_journeys", self.step_journeys());
        // [events] Street races and warehouse raves.
        crate::prof!("step_nights", self.step_nights());
        if tick % crate::road_wear::SAMPLE_EVERY == 3 {
            crate::prof!("sample_road_load", self.sample_road_load());
        }
        crate::prof!("step_enforcement", self.step_enforcement());
        crate::prof!("step_services", self.step_services());
        // [r23-life] Patients who died of an incident this tick.
        self.settle_deaths();
        // [society] Trash trucks.
        crate::prof!("step_society", self.step_society());
        crate::prof!("step_through_traffic", self.step_through_traffic());
        crate::prof!("step_transit", self.step_transit());
        crate::prof!("step_rail", self.step_rail());
        crate::prof!("step_subway", self.step_subway());
        // [cable] Gondolas and aerial tramways.
        crate::prof!("step_cable", self.step_cable());
        crate::prof!("step_ships", self.step_ships());
        // [economy] marina boats out on the water
        crate::prof!("step_boats", self.step_boats());
        // [r18-water] residents' private boats out on trips and home
        crate::prof!("step_private_boats", self.step_private_boats());
        // [fishing] trawlers out to the grounds and home
        crate::prof!("step_fishing", self.step_fishing());
        // [ferries] Day trips out, and anyone stranded abroad.
        crate::prof!("step_ferry_people", self.step_ferry_people());
        // [r34-wild] Camping trips, the fire risk and any wildfire.
        crate::prof!("step_camping", self.step_camping());
        crate::prof!("step_wild", self.step_wild());
        // [ferry-islands] The last boat gone, and riders left aboard.
        crate::prof!("step_ferry_piers", self.step_ferry_piers());
        crate::prof!("step_cargo_hubs", self.step_cargo_hubs());
        // [delivery-hours] Lorries due out now.
        crate::prof!("step_freight_queue", self.step_freight_queue());
        // [r8] Container lorries in the depots' bays, the carriers' moves.
        crate::prof!("step_box_yards", self.step_box_yards());
        // [r19-staff] Drivers in their lorries, and back at the firm.
        crate::prof!("step_crews", self.step_crews());
        // [games] Away fans driving in to a game, and home after.
        crate::prof!("step_games", self.step_games());
        // [airlift] Stuck vehicles lifted off the road.
        crate::prof!("step_airlifts", self.step_airlifts());
        // [watchdog] No service vehicle stands for long on a carriageway.
        crate::prof!("step_watchdog", self.step_watchdog());
        if self.clock.minute_of_day() == 0 {
            self.bots.delivered_today = 0;
            self.bots.van_orders_today = 0;
        }
        if tick % crate::bots::ROUND_TICKS == 11 {
            crate::prof!("dispatch_deliveries", self.dispatch_deliveries());
        }
        crate::prof!("step_bots", self.step_bots());
        // [tourism] Arrivals on the hour, visitors' days, departures.
        crate::prof!("step_tourism", self.step_tourism());
        // [r45-crowd] Off the beaches and out of the parks: the rain, dusk,
        // closing time.
        crate::prof!("pack_up", self.pack_up());
        crate::prof!("step_citizens", self.step_citizens(minds));
        // [passengers] With their drivers, in or out of the car.
        crate::prof!("step_passengers", self.step_passengers());
        // [bike-parking] Bikes taken from their racks and locked up again.
        crate::prof!("step_bikes", self.step_bikes());
        // [r19-staff] A driver taken off work by a later step this tick
        // leaves the lorry now, not next tick.
        self.drop_drivers_off_work();
        // [social] Who gets talking, and friends calling round.
        crate::prof!("step_social", self.step_social());
        // [concerns] Happiness on the hour and at midnight.
        crate::prof!("step_concerns", self.step_concerns());
        // [insight] Everything has moved: the history takes it in.
        crate::prof!("step_insight", self.step_insight());
        // [r10-worn-paths] Every step on foot this tick, into the ground.
        crate::prof!("step_foot_wear", self.step_foot_wear());
        // Every system that moves people has run: lay the breadcrumbs.
        for c in self.citizens.values_mut() {
            c.push_trail();
            // [pt-walk] An "o" on the trail wherever they stopped.
            if c.inside.is_some() || matches!(c.activity, Activity::Sitting { .. } | Activity::Waiting { .. }) {
                c.mark_stop();
            }
        }
        // [r25-flagsb] (PT30-14) No two hulls touch, moving or moored: last,
        // when every boat has moved and every new one is on the water.
        crate::prof!("keep_hulls_clear", self.keep_hulls_clear());
        // [ledger] The debug check: every account against its mirror.
        if self.economy.bank.check {
            self.check_ledger_tick();
        }
    }

    /// [r38-load] The night's next pass ([`NIGHT`]), when its minute has come.
    fn night(&mut self) {
        let Some(next) = NIGHT.len().checked_sub(self.night_left as usize).and_then(|k| NIGHT.get(k)) else { return };
        if self.clock.minute_of_day() >= next.0 {
            self.night_left -= 1;
            next.1(self);
        }
    }

    /// Midnight: the day's work, in order. The city's books close
    /// (`close_day_record`) after the systems that settle into them; the
    /// heavy passes that follow run over the next minutes ([`NIGHT`]).
    fn daily(&mut self) {
        self.events.push(SimEvent::NewDay(self.clock.day()));
        // The day's counters, read before anything below resets them.
        let record = self.open_day_record();
        self.roll_day_counts();
        // Services settle their upkeep before the books close.
        crate::prof!("daily_services", self.daily_services());
        // [subway] Upkeep before the books close.
        crate::prof!("daily_subway", self.daily_subway());
        // [cable] Stations, rope and cabins, before the books close.
        crate::prof!("daily_cable", self.daily_cable());
        // [r25-keep] Rezoned lots whose old building has gone take the new zone.
        self.settle_rezoned_lots();
        // [r4-timetable] Extra runs paid for, then the timelines roll.
        crate::prof!("daily_timetables", self.daily_timetables());
        // [events] Roads wear and the crews resurface, before the books close.
        crate::prof!("daily_roads", self.daily_roads());
        // [road-inspect] Each piece's wear a day and its repairs, read off.
        crate::prof!("note_road_day", self.note_road_day());
        // [society] crime, the street and the bins settle their day.
        crate::prof!("daily_society", self.daily_society());
        // [clarity] Dangerous streets and far hospitals, complained of.
        crate::prof!("daily_dangerous_streets", self.daily_dangerous_streets());
        crate::prof!("daily_healthcare", self.daily_healthcare());
        // [r12-hunger] Who went to bed hungry, and where: demand for food.
        crate::prof!("daily_food_need", self.daily_food_need());
        crate::prof!("daily_food_retool", self.daily_food_retool());
        // [r24-stress] The trains that ran today, before the counts reset.
        self.note_stress_day();
        crate::prof!("daily_update", self.daily_update());
        // [economy] the city's needs read and met, before the vehicles' day rolls
        crate::prof!("daily_pressure", self.daily_pressure());
        crate::prof!("daily_vehicles", self.daily_vehicles());
        // [bike-parking] Bikes left for days fetched home; bike parks' upkeep.
        crate::prof!("daily_bikes", self.daily_bikes());
        // [K34] The scrap yards cut up, the box owners' round.
        crate::prof!("daily_containers", self.daily_containers());
        crate::prof!("industry_daily", self.industry_daily());
        crate::prof!("goods_daily", self.goods_daily());
        self.rides.stats.roll();
        // [r19-staff] the day's driving
        crate::prof!("daily_crews", self.daily_crews());
        // [benches] seats and bench-neighbour tallies
        crate::prof!("daily_benches", self.daily_benches());
        // [r5-layered] bays under the decks
        crate::prof!("daily_undercroft", self.daily_undercroft());
        // [districts] facelifts; [tourism] hotel nights and the books.
        crate::prof!("daily_districts", self.daily_districts());
        // [stories] late licences, noise, heritage grants
        crate::prof!("daily_stories", self.daily_stories());
        crate::prof!("daily_tourism", self.daily_tourism());
        // [r34-wild] Campgrounds' nights and National Parks' books.
        crate::prof!("daily_wild", self.daily_wild());
        crate::prof!("daily_airports", self.daily_airports());
        // [r34-offroad] The base's fee and today's event.
        crate::prof!("daily_military", self.daily_military());
        // [waterfront] beach tallies, and the households near a good one
        crate::prof!("daily_shore", self.daily_shore());
        // [parks] litter, campers, dealers: how kept each park is
        crate::prof!("daily_parks", self.daily_parks());
        crate::prof!("close_day_record", self.close_day_record(record));
        self.night_left = NIGHT.len() as u8;
    }

    /// The periodic jobs by minute of the hour (or of two hours), staggered
    /// so no tick carries more than one heavy job.
    fn periodic(&mut self, tick: u64) {
    // Periodic work is staggered so no tick carries more than one heavy
    // job: the hour starts at :00, sites advance at :30, land value runs
    // in strips from :20, development and immigration sit between.
    if tick % 60 == 0 {
        crate::prof!("hourly_economy", self.hourly_economy());
        // [r12-hunger] Bookings no load answers, written off.
        if tick % (super::inbound_audit::AUDIT_HOURS * 60) == 3 * 60 {
            crate::prof!("audit_inbound", self.audit_inbound());
            self.give_up_hub_loads();
        }
        crate::prof!("industry_hourly", self.industry_hourly());
        // [dirty-industry] Clean-up crews dig on.
        self.hourly_cleanups();
        // [r10-worn-paths] Trodden ground recovers a little.
        crate::prof!("foot_wear_hourly", self.foot_wear.hourly());
        // [economy] repair shops, bike shops, galleries and boats
        crate::prof!("trades_hourly", self.trades_hourly());
        // [r14-builders] merchants restock, builders fill their yards
        crate::prof!("builders_hourly", self.builders_hourly());
        // [r17-goods] hospitals' medicine, nuclear fuel convoys
        self.goods_hourly();
        crate::prof!("record_hour", self.record_hour());
        // [toll-inspect] each booth's hour on its chart
        self.hourly_tolls();
        // [tenants] tenants stand as their buildings do
        self.sync_tenants();
    }
    // [pt-growth] A sixth of the sites every ten minutes (each its own slot).
    if tick % 10 == 0 {
        crate::prof!("step_construction", self.step_construction());
    }
    // [lunch] the hungry at work take a lunch break near by
    if tick % 60 == 12 {
        crate::prof!("lunch_breaks", self.lunch_breaks());
    }
    // [waterfront] beaches (access, weather, crowds), private jetties
    if tick % 60 == 33 {
        crate::prof!("hourly_shore", self.hourly_shore());
    }
    // [parks] the park list (one per park of lots side by side) and who is in each
    if tick % 60 == 37 {
        crate::prof!("hourly_parks", self.hourly_parks());
    }
    // [K34] Shipping containers: lorries and trains gone, stack developers.
    if tick % 60 == 17 {
        crate::prof!("hourly_containers", self.hourly_containers());
        // [r8] The forwarders send their lorries round the firms.
        crate::prof!("forwarder_rounds", self.forwarder_rounds());
    }
    // [r33-play] The parking market's back lots (and any alley trial), in
    // the night's quiet rather than in the midnight tick.
    if self.clock.minute_of_day() == super::parking_market::BACK_LOTS_MINUTE {
        crate::prof!("pm.back_lots", self.buy_back_lots());
    }
    if self.clock.minute_of_day() == super::parking_market::ALLEY_MINUTE {
        crate::prof!("pm.alley", self.end_alley_trial());
    }
    // [land] People present and moving, at :13 clear of the rest.
    if tick % 60 == 13 {
        crate::prof!("hourly_pressure", self.hourly_pressure());
    }
    let lv = tick % 120;
    if (LAND_VALUE_PHASE..LAND_VALUE_PHASE + LAND_VALUE_STRIPS).contains(&lv) {
        crate::prof!("update_land_value_strip", self.update_land_value_strip((lv - LAND_VALUE_PHASE) as u8));
    }
    if tick % 10 == 7 {
        crate::prof!("update_economy", self.update_economy());
    }
    if (tick + 5) % self.config.development_interval == 0 {
        crate::prof!("develop", self.develop());
    }
    if (tick + 15) % self.config.immigration_interval == 0 {
        crate::prof!("immigrate", self.immigrate());
    }
    if tick % 120 == 90 {
        crate::prof!("job_search", self.job_search());
    }
    // [r19-staff] Job titles in step with who works where, at :53.
    if tick % 60 == 53 {
        crate::prof!("staff_roles", self.staff_roles());
    }
    // Fires, crimes and illness roll hourly at :50, clear of the rest.
    if tick % 60 == 50 {
        crate::prof!("hourly_services", self.hourly_services());
    }
    // [society] Bins, camps and crime at :40.
    if tick % 60 == 40 {
        crate::prof!("hourly_society", self.hourly_society());
    }
    if tick % 60 == 45 {
        crate::prof!("hourly_vehicles", self.hourly_vehicles());
    }
    // [social] Outings, group nights, gigs and protests at :25.
    if tick % 60 == 25 {
        self.hourly_social();
    }
    // [r5-layered] Bays under the decks: found again, camps, stallholders.
    if tick % 60 == 29 {
        crate::prof!("hourly_undercroft", self.hourly_undercroft());
    }
    // [r34-offroad] Mud on the dirt tracks; the military base's hour.
    if tick % 60 == 31 {
        crate::prof!("hourly_tracks", self.hourly_tracks());
        crate::prof!("hourly_military", self.hourly_military());
    }
    }

    /// A vehicle no system claimed reached the end of its route. Wreck tow
    /// trucks are home at their yard (or off the map), takeover outsiders
    /// and through cars from older saves are at their exit: they leave the
    /// world. Anything else is not deleted where it stands (that used to
    /// make vehicles vanish mid-street): it drives off the map
    /// (`retire_vehicle`).
    pub(super) fn unclaimed_arrival(&mut self, car_id: CarId) {
        let Some(car) = self.traffic.cars.get(car_id) else { return };
        let gang = car.drive.gang.is_some();
        let tow = self.driving.tows.iter().find(|t| t.truck == car_id).map(|t| t.yard);
        let home = match tow {
            Some(Some(yard)) => self.buildings.contains_key(yard),
            Some(None) => true,
            None => false,
        };
        if home || gang || self.at_map_edge(car_id) {
            self.traffic.remove_car(car_id);
        } else {
            self.retire_vehicle(car_id);
        }
    }

    pub(super) fn step_traffic(&mut self) {
        // [fire-scene] What stands at the roadside for the traffic to pass.
        self.set_traffic_scenes();
        self.riders_in_lanes();
        // [rail-crossing] Lights and barriers for the trains coming.
        self.step_level_crossings();
        // [r25-flagsb] (PT30-16) Who left the road last tick is old news.
        self.traffic.gone.clear();
        self.traffic.drive_ins.clear();
        let arrived = self.traffic.step(self.config.traffic_seconds_per_tick, self.config.traffic_substeps);
        // [tolls] Before anyone arriving is taken off the road.
        self.settle_tolls();
        // Each vehicle at the end of its route does what its role does
        // there (`world/vehicles`).
        for car_id in arrived {
            self.vehicle_reached_end(car_id);
        }
        // Keep citizen positions in sync with their cars for inspection.
        for (cid, car) in self.traffic.cars.iter() {
            // [carlife] Only someone actually in it (not a driver who got
            // out while it was taken elsewhere).
            if let Some(c) = self.citizens.get_mut(car.citizen).filter(|c| matches!(c.activity, Activity::Driving { car, .. } if car == cid)) {
                c.pos = car.pos;
                c.heading = car.heading;
            }
            if let Some(bus) = &car.bus {
                for &p in &bus.passengers {
                    if let Some(c) = self.citizens.get_mut(p) {
                        c.pos = car.pos;
                        c.prev_pos = car.pos;
                        c.heading = car.heading;
                    }
                }
            }
        }
    }
}
