//! Citizens' decisions each tick: the minds' answers applied.

use super::*;

/// [pt-walk] How far a stroll goes, as the crow flies, and how many
/// places are weighed for it.
pub const WANDER_REACH: f32 = 450.0;
pub const WANDER_CANDIDATES: u64 = 12;
/// [r33-play] Trips the citizens' own decisions may start in one tick; those
/// due after it decide on the next tick. Everyone woken on the hour, sent
/// home from a shift or out of a closing venue decided in the same tick: on
/// DC2 (27,000 people) ~3,000 trips at 06:00 (a 1.0 s tick; the day's mean is
/// ~80 a tick), each choosing a mode and a route. Spread over the next
/// minutes they cost a few ms each tick instead. [r38-load] The next tick
/// starts with the first one put off (`World::first_put_off`): always taken
/// in the order of their ids, the newest citizens waited out every rush.
pub const TRIP_STARTS_PER_TICK: u32 = 200;

/// [r19-shift] Whether shift `sh` starts within `lead` minutes of minute
/// `now` of the day (a round-the-clock place has no start).
pub fn shift_starts_within(sh: crate::market::Hours, now: u64, lead: u64) -> bool {
    if sh.always() {
        return false;
    }
    let until = (sh.open as u64 * 60 + crate::clock::MINUTES_PER_DAY - now % crate::clock::MINUTES_PER_DAY) % crate::clock::MINUTES_PER_DAY;
    until <= lead
}

impl World {
    pub(in crate::world) fn step_citizens(&mut self, minds: &mut dyn MindProvider) {
        let tick = self.clock.tick;
        // Tallied by `update_economy`, not every tick.
        let available = self.available;
        // [megablocks] An arcology's residents at home have its sky gardens.
        let arcologies = self.megablocks.opened_total > 0;
        let population = self.citizens.len() as u32;
        let groceries_for_sale = self.groceries_for_sale;
        let meals_for_sale = self.meals_for_sale;
        let hour = self.clock.hour() as u8;
        let minute_of_day = self.clock.minute_of_day();
        let mut ids: Vec<CitizenId> = self.citizens.keys().collect();
        if let Some(first) = self.first_put_off.take() {
            let k = ids.partition_point(|id| *id < first) % ids.len().max(1);
            ids.rotate_left(k);
        }
        // [r44-tick] For everyone who would have taken a cab
        // (`note_taxi_demand`).
        self.taxis.yards = Some(self.taxi_companies());
        // [pedestrians] Walkers keep right, keep their distance and mind the
        // crossings (`world/pedestrians.rs`).
        let mut feet = self.feet_begin();
        // [r45-crowd] The visitors first: the rest keep clear of them.
        crate::prof!("move_tourists", self.move_tourists());
        // [r19-staff] Drivers at the wheel of a firm's lorry stay at work
        // until it is back (`world/crews.rs`).
        let driving: std::collections::BTreeSet<CitizenId> = self.economy.crews.drivers.values().copied().collect();
        // [r33-play] Trips started by decisions this tick (`TRIP_STARTS_PER_TICK`):
        // the citizen who last decided, counted once the next one comes up.
        let mut started = 0u32;
        let mut last_decided: Option<CitizenId> = None;
        let set_off = |w: &World, id: Option<CitizenId>| id.and_then(|id| w.citizens.get(id)).is_some_and(|c| c.activity.is_traveling() || c.waiting_for_ride() || c.to_car.is_some());

        for id in ids {
            self.see_sent_off(&mut feet);
            // Walking.
            let on_foot = self.citizens[id].mode == TravelMode::Walk && matches!(self.citizens[id].activity, Activity::Traveling { .. });
            // [cyclists] Bikes stop for red lights and people on crossings.
            let riding = self.citizens[id].mode == TravelMode::Bike && matches!(self.citizens[id].activity, Activity::Traveling { .. });
            let arrived = if on_foot {
                self.step_walker(id, &mut feet)
            } else if riding {
                self.step_rider(id, &mut feet)
            } else {
                let c = &mut self.citizens[id];
                c.prev_pos = c.pos;
                c.prev_heading = c.heading;
                // (What they do rules out most: whether they are indoors lies
                // elsewhere in the memory.)
                if matches!(c.activity, Activity::Idle | Activity::Waiting { .. } | Activity::Visiting(_) | Activity::Traveling { .. }) && c.inside.is_none() {
                    feet.may_stand.push(id);
                }
                let speed = if c.mode == TravelMode::Bike { self.config.bike_speed } else { self.config.walk_speed };
                if let Activity::Traveling { path, idx, .. } = &mut c.activity {
                    let mut remaining = speed;
                    while remaining > 0.0 && *idx < path.len() {
                        let target = path[*idx];
                        let d = c.pos.distance(target);
                        if d <= remaining {
                            c.pos = target;
                            *idx += 1;
                            remaining -= d;
                        } else {
                            let dir = (target - c.pos) / d;
                            c.pos += dir * remaining;
                            c.heading = dir.y.atan2(dir.x);
                            remaining = 0.0;
                        }
                    }
                    *idx >= path.len()
                } else {
                    false
                }
            };
            if arrived {
                self.arrive(id);
                if riding {
                    if let Some(c) = self.citizens.get(id) {
                        feet.moved_to(id, c.pos);
                    }
                }
                feet.may_stand.push(id);
                continue;
            }

            // Decisions. [r4-metroloop] Not while waiting for a ride either:
            // a rider whose decision fell due on the platform planned the
            // same trip again from there, walked a loop and came back to
            // wait again (Harvey's day-46 city: 3,000 metro riders a day),
            // and the wait that began afresh each time never reached
            // `WAIT_GIVE_UP`.
            if self.citizens[id].next_decision_tick > tick || self.citizens[id].activity.is_traveling() || self.citizens[id].waiting_for_ride() {
                continue;
            }
            if driving.contains(&id) {
                self.citizens[id].next_decision_tick = tick + 5;
                continue;
            }
            if set_off(self, last_decided.take()) {
                started += 1;
            }
            // [r33-play] The tick's trips are spent: decide next tick.
            if started >= TRIP_STARTS_PER_TICK {
                crate::work!("trips_put_off", 1);
                self.first_put_off.get_or_insert(id);
                self.citizens[id].next_decision_tick = tick + 1;
                continue;
            }
            last_decided = Some(id);
            feet.may_stand.push(id);
            // [r42-hkbugs] (B14) No way on from here but hours on foot: home.
            if self.home_for_want_of_a_way(id) {
                continue;
            }
            // [r19-feat2] Lunch over: back to work.
            if !self.economy.market.lunch_out.is_empty() && self.back_from_lunch(id) {
                continue;
            }
            // A late answer that came while they were on their way.
            if let Some((intent, at)) = self.deferred_intents.remove(&id) {
                if tick.saturating_sub(at) <= DEFERRED_INTENT_TTL {
                    self.citizens[id].next_decision_tick = tick + 20 + self.rng.random_range(0..40);
                    self.apply_decision(id, Decision { intent, thought: String::new(), memory: None });
                    continue;
                }
            }
            // [r14-foodtrucks] Someone near an open food truck (in the park,
            // at the game, on a night out, on a lunch break) may get a bite.
            if !self.food_trucks.trucks.is_empty() && self.truck_bite(id, crate::food_trucks::BITE_REACH, 0.12) {
                self.citizens[id].next_decision_tick = self.citizens[id].next_decision_tick.max(tick + 20);
                continue;
            }
            let decision = {
                let c = &self.citizens[id];
                let hh = c.household.and_then(|h| self.households.get(h));
                // [r19-shift] On shift from their commute's length before it
                // starts (`Commute::shift_lead`): they set off in time, not
                // when it has begun (on Harvey's day-82 city the morning
                // shift filled up past noon).
                let on_shift = c.work.and_then(|w| self.buildings.get(w)).is_some_and(|b| {
                    let sh = b.shift_of(c.seed, c.role);
                    b.business().is_none_or(|z| !z.closed) && (sh.contains(hour) || shift_starts_within(sh, minute_of_day, c.shift_lead() as u64))
                });
                let ctx = MindContext {
                    id,
                    citizen: c,
                    clock: &self.clock,
                    has_home: c.home.is_some(),
                    has_work: c.work.is_some(),
                    home_name: c.home.and_then(|h| self.buildings.get(h)).map(|b| b.name.as_str()),
                    work_name: c.work.and_then(|w| self.buildings.get(w)).map(|b| b.name.as_str()),
                    available: {
                        let mut a = available;
                        if arcologies && c.home.is_some() && c.inside == c.home && c.home.and_then(|h| self.megablock_of(h)).is_some() {
                            a[LandUse::Park.index()] = true;
                        }
                        a
                    },
                    population,
                    satiety: c.satiety,
                    groceries: c.groceries,
                    groceries_for_sale,
                    meals_for_sale,
                    stage: c.stage(),
                    wakefulness: c.wakefulness,
                    asleep: c.asleep,
                    at_home: c.home.is_some() && c.inside == c.home,
                    on_shift,
                    household_size: hh.map_or(1, |h| h.size()),
                    pantry_low: hh.is_some_and(|h| h.groceries < h.pantry_target() * 0.5),
                    regular_spot: c.places.regular_of(LandUse::Entertainment).and_then(|p| self.buildings.get(p.place)).filter(|b| b.serves_at(hour)).map(|b| b.name.as_str()),
                    places_known: c.places.known(LandUse::Entertainment),
                    workout: self.gyms_open && crate::leisure::workout_hour(self.clock.hour()) && {
                        let [_, ambition, _, caution, _] = crate::places::traits(c.seed);
                        crate::leisure::gym_goer(c.seed, ambition, caution) && crate::leisure::gym_day(c.seed, self.clock.day())
                    },
                };
                minds.decide(&ctx)
            };
            match decision {
                Some(d) => {
                    self.citizens[id].next_decision_tick = tick + 20 + self.rng.random_range(0..40);
                    self.apply_decision(id, d);
                }
                None => self.citizens[id].next_decision_tick = tick + 5,
            }
        }
        // [r18-motion] Riders put off until the one ahead had ridden.
        self.ride_deferred(&mut feet);
        // [r45-crowd] Everybody has moved: those who stand, each in a place
        // of their own.
        self.step_standing(std::mem::take(&mut feet.may_stand));
        self.feet_end(feet);
        self.taxis.yards = None;
    }

    /// A mind's late answer (`MindProvider::poll`, an LLM thinking it over
    /// while the citizen carried on). Someone driving, riding or walking a
    /// trip cannot act on it now: setting off on foot would leave their car
    /// driving on empty or them still on the bus's list. So they think the
    /// thought now and act at their next decision, if the answer is still
    /// fresh then (`DEFERRED_INTENT_TTL`). [r4-metroloop] So does someone
    /// waiting for a ride.
    pub(in crate::world) fn apply_late_decision(&mut self, id: CitizenId, d: Decision) {
        let busy = self.citizens.get(id).is_some_and(|c| c.activity.is_traveling() || c.to_car.is_some() || c.waiting_for_ride());
        if !busy {
            self.apply_decision(id, d);
            return;
        }
        let tick = self.clock.tick;
        let c = &mut self.citizens[id];
        if !d.thought.is_empty() && d.thought != c.thought {
            c.thought = d.thought;
            self.events.push(SimEvent::NewThought(id));
        }
        if let Some(m) = d.memory {
            c.remember(tick, m);
        }
        self.deferred_intents.insert(id, (d.intent, tick));
    }

    pub(in crate::world) fn apply_decision(&mut self, id: CitizenId, d: Decision) {
        let tick = self.clock.tick;
        {
            let c = &mut self.citizens[id];
            if !d.thought.is_empty() && d.thought != c.thought {
                c.thought = d.thought.clone();
                self.events.push(SimEvent::NewThought(id));
            }
            if let Some(m) = d.memory {
                c.remember(tick, m);
            }
        }
        let (home, work, inside) = {
            let c = &self.citizens[id];
            (c.home, c.work, c.inside)
        };
        match d.intent {
            Intent::Stay => {}
            Intent::GoHome => {
                if let Some(h) = home {
                    if inside != Some(h) {
                        self.travel_to(id, Some(h), Purpose::Home);
                    }
                }
            }
            // [r24-stress] Off sick: a day at home instead.
            Intent::GoWork if self.citizens[id].stress.off_sick(self.clock.day()) => {
                let c = &mut self.citizens[id];
                if c.thought != "Called in sick. Can't face it today." {
                    c.thought = "Called in sick. Can't face it today.".to_string();
                    c.remember(tick, "Called in sick. Couldn't face work today.");
                }
                if let Some(h) = home {
                    if inside != Some(h) {
                        self.travel_to(id, Some(h), Purpose::Home);
                    }
                }
            }
            Intent::GoWork => {
                if let Some(w) = work {
                    // [r14-builders] A contractor's crew go to the site
                    // they are building, not the yard.
                    let w = if self.builder_sites.contains_key(&w) { self.crew_site(id).unwrap_or(w) } else { w };
                    if inside != Some(w) {
                        self.travel_to(id, Some(w), Purpose::Work);
                    }
                }
            }
            // [megablocks] Up to the sky garden instead of out to a park.
            Intent::Visit(LandUse::Park) if self.sky_garden_visit(id) => {}
            Intent::Visit(lu) => {
                // Somewhere that is open: not a site, not a shut business,
                // not a derelict shell.
                // Somewhere that is open now and has room: not a site, not a
                // shut business, not a derelict shell, not packed.
                // [places] Favourites, sometimes somewhere new, never a
                // place sworn off; sometimes with company.
                let target = self.choose_place(id, lu, false);
                if let Some(b) = target {
                    if inside != Some(b) {
                        self.travel_to(id, Some(b), Purpose::Visit(lu));
                        self.bring_company(id, b, Purpose::Visit(lu));
                    }
                }
            }
            Intent::Explore(lu) => match self.choose_place(id, lu, true) {
                Some(b) if inside != Some(b) => self.travel_to(id, Some(b), Purpose::Visit(lu)),
                Some(_) => {}
                None => self.wander(id),
            },
            Intent::Wander => self.wander(id),
            // [r14-foodtrucks] A meal out: from a truck near by, half the time.
            Intent::Shop(Resource::BakedGoods) if self.truck_instead_of_shop(id) => {}
            Intent::Shop(r) => {
                let here = self.citizens[id].pos;
                if let Some(b) = self.choose_shop(id, r, here) {
                    if inside != Some(b) {
                        self.travel_to(id, Some(b), Purpose::Shop(r));
                    } else {
                        self.buy(id, b, r);
                    }
                }
            }
        }
    }

    /// Someone leaving home takes a meal from the pantry for later, if the
    /// pantry has one to spare.
    pub(in crate::world) fn pack_meal(&mut self, id: CitizenId) {
        crate::prof_scope!("pack_meal");
        let c = &self.citizens[id];
        if c.packed_meal >= 1.0 || c.home.is_none() || c.inside != c.home {
            return;
        }
        let Some(hh) = c.household.and_then(|h| self.households.get_mut(h)) else { return };
        if hh.groceries >= 1.0 {
            hh.groceries -= 1.0;
            let left = hh.groceries;
            let c = &mut self.citizens[id];
            c.packed_meal += 1.0;
            c.groceries = left;
        }
    }

    pub(in crate::world) fn wander(&mut self, id: CitizenId) {
        self.up_from_platform(id);
        let Some((_, _, start)) = self.origin_for(id) else { return };
        if self.roads.nodes.is_empty() {
            return;
        }
        // [r5-layered] A stroll may stop at the stalls, the hawkers or the
        // court under a raised road near by.
        if self.under_stroll(id) {
            return;
        }
        // [r14-foodtrucks] Or at a food truck parked near by.
        if self.truck_bite(id, crate::food_trucks::STROLL_REACH, 0.25) {
            return;
        }
        // Bike owners who are comfortable take joy rides to a park when there is one.
        let (owns_bike, class) = {
            let c = &self.citizens[id];
            (c.owns_bike, c.class())
        };
        // [bike-parking] Only with the bike to hand: without it the "joy
        // ride" was a long walk across town to a park and back, hours
        // away from the kitchen at home.
        // [r19-rf] RF5 A ride from where they stand: a bike kept at home
        // only at the home door.
        let bike_at_hand = self.bike_here(id, self.citizens[id].pos) && !self.home_bike_away(id, self.citizens[id].pos);
        if owns_bike && (class == Tier::High || self.rng.random_bool(0.35)) && bike_at_hand {
            if let Some(park) = self.choose_place(id, LandUse::Park, false) {
                self.travel_to(id, Some(park), Purpose::Visit(LandUse::Park));
                return;
            }
        }
        let here = self.citizens[id].pos;
        // [bike-parking] A ride round the block only with the bike to hand.
        let mode = if owns_bike && self.rng.random_bool(0.5) && self.bike_here(id, here) && !self.home_bike_away(id, here) { TravelMode::Bike } else { TravelMode::Walk };
        // [pt-walk] One draw, as before, seeds the choice of where to go
        // (`wander_target`): somewhere pleasant within a stroll, not any
        // node in town (which sent people across the city into the
        // industrial estates).
        let draw = self.rng.random_range(0..self.walk.nodes.len().max(1) as u64);
        let target = self.wander_target(id, here, draw);
        let walk_route = if mode == TravelMode::Walk && !self.walk.nodes.is_empty() {
            target.and_then(|t| self.walk_route_for(id, here, t, Purpose::Wander))
        } else {
            None
        };
        let path = match walk_route {
            Some((pts, walk_nodes)) => {
                self.note_footfall(id, &walk_nodes);
                self.leave_building(id);
                pts
            }
            None => {
                let Some(end) = self.wander_road_end(start, target.unwrap_or(here), draw) else { return };
                let Some(nodes) = self.roads.foot_path(start, end) else { return };
                self.leave_building(id);
                let mut pts = self.route_path(&nodes, mode);
                if let Some(&first) = pts.first() {
                    // [r40-people] Not across open water to the first street.
                    let Some(round) = self.round_the_water(here, first) else { return };
                    pts.splice(0..0, round);
                }
                // [r19-fix3] (flags 21-22) Off at the kerb, not in the junction.
                let seed = self.citizens[id].seed;
                if let Some(kerb) = self.wander_kerb_end(&nodes, seed) {
                    match pts.len() {
                        n if n >= 2 && (kerb - pts[n - 2]).dot(pts[n - 1] - pts[n - 2]) > 0.0 => pts[n - 1] = kerb,
                        _ => pts.push(kerb),
                    }
                }
                pts
            }
        };
        let c = &mut self.citizens[id];
        c.mode = mode;
        c.activity = Activity::Traveling { to: None, purpose: Purpose::Wander, path, idx: 0 };
    }

    /// [pt-walk] Where a stroll from `here` heads: a dozen walk nodes on
    /// the walker's own network within [`WANDER_REACH`], picked by hashes
    /// of `draw`, and the most pleasant of them taken: by a park best, by
    /// shops and night life, homes fine, industry and nuisance (fumes,
    /// noise, fouled ground) shunned. None when nothing is in reach.
    pub(in crate::world) fn wander_target(&self, id: CitizenId, here: Vec2, draw: u64) -> Option<Vec2> {
        let seed = self.citizens.get(id).map_or(0, |c| c.seed);
        let from = self.walk.nearest_within(here, 60.0);
        let comp = from.and_then(|k| self.walk.component(k));
        let r = Vec2::splat(WANDER_REACH);
        let near: Vec<u32> = self
            .walk
            .nodes_in_box(here - r, here + r)
            .into_iter()
            .filter(|&i| {
                let n = &self.walk.nodes[i as usize];
                n.level == 0.0 && !self.walk.adj[i as usize].is_empty() && n.pos.distance(here) <= WANDER_REACH && n.pos.distance(here) >= 40.0 && (comp.is_none() || self.walk.component(i) == comp) && !self.walk.node_closed(i)
            })
            .collect();
        if near.is_empty() {
            return None;
        }
        // [r45-crowd] Not in somebody's yard: where the building fills its
        // lot, that is inside its walls (they stood there until their next
        // idea). Nor in a park or on a beach in the rain.
        let sits_out = self.sits_out(seed);
        let keep_off = |l: LotId| self.lots.get(l).is_some_and(|l| if l.park.is_some() { !sits_out } else { l.building.is_some() });
        let picked = (0..WANDER_CANDIDATES * 4).map(|k| {
            let h = crate::hash::mix2_salted(seed ^ draw, k, 0x3a7d_e7);
            (h, near[(h % near.len() as u64) as usize])
        });
        let ways = self.walk.ways_from(here);
        let mut best: Option<(f32, u32)> = None;
        for (h, i) in picked.filter(|p| !self.walk.nodes[p.1 as usize].lot.is_some_and(keep_off)).take(WANDER_CANDIDATES as usize) {
            // [r42-hkbugs] Not the far bank: near by, but a long way around.
            if ways.as_ref().is_some_and(|w| w.to_node(i) > WANDER_REACH * 2.0) {
                continue;
            }
            let score = self.stroll_appeal(i) + crate::hash::hash01(h, draw, 0x51) * 0.8;
            if best.is_none_or(|(s, _)| score > s) {
                best = Some((score, i));
            }
        }
        best.map(|(_, i)| self.walk.nodes[i as usize].pos)
    }

    /// [pt-walk] How pleasant walk node `i` is to stroll to.
    pub(in crate::world) fn stroll_appeal(&self, i: u32) -> f32 {
        let n = &self.walk.nodes[i as usize];
        let mut s = 0.0f32;
        for l in n.lot.iter().chain(n.near.iter()) {
            let Some(lot) = self.lots.get(*l) else { continue };
            let open = lot.building.and_then(|b| self.buildings.get(b)).is_some_and(|b| b.operating());
            s += match (lot.land_use, open) {
                (LandUse::Park, true) if !self.too_wet_out(lot.shore.beach) => 3.0,
                (LandUse::Entertainment, true) => 1.5,
                (LandUse::Commercial, true) => 1.2,
                (LandUse::Civic, _) => 0.6,
                (LandUse::Residential, _) => 0.3,
                (LandUse::Industrial, _) => -3.0,
                _ => 0.0,
            };
        }
        s - 6.0 * self.land_value.nuisance_at(n.pos)
    }

    /// [r19-fix3] (Harvey's flags 21-22) Where a ride or a walk by the
    /// streets that ends at road node `nodes.last()` stops: on the pavement
    /// of the last street, short of the junction, spread along and across
    /// it by the person's `seed`. The route itself ends on the road
    /// shoulder at the node, and every rider who came in along the same
    /// street got off there, in the junction, on one exact point: Harvey
    /// saw a stack of "loiterers" standing in the middle of the road. None
    /// when the last piece is no street with pavements (a footpath: its
    /// end is fine; a highway).
    pub(in crate::world) fn wander_kerb_end(&self, nodes: &[NodeId], seed: u64) -> Option<Vec2> {
        let [.., a, b] = nodes else { return None };
        let sid = self.roads.neighbors(*a).find(|(n, _)| n == b).map(|(_, s)| s)?;
        let s = self.roads.segment(sid);
        if !s.is_street() || s.fronts_nothing() {
            return None;
        }
        let (pa, pb) = (self.roads.node(*a).pos, self.roads.node(*b).pos);
        let len = pa.distance(pb);
        if len < 2.0 {
            return None;
        }
        let d = (pb - pa) / len;
        let right = Vec2::new(-d.y, d.x);
        // Back out of the junction (its widest street's half width and a
        // metre, where the crossings are) and a few metres more, per person.
        let radius = self.roads.streets_at(*b).map(|x| self.roads.segment(x).half_width()).fold(0.0, f32::max) + 1.0;
        let along = crate::hash::hash01(seed, b.0 as u64, 0x6b_e7d1);
        let across = crate::hash::hash01(seed, b.0 as u64, 0x6b_e7d2);
        let back = (radius + 1.5 + along * 7.0).min(len * 0.45);
        let out = s.half_width() + crate::zoning::SIDEWALK * (0.3 + 0.45 * across);
        Some(pb - d * back + right * out)
    }

    /// [pt-walk] A road node for a ride or a walk by the streets: near
    /// `to`, picked by `draw` among the few closest, on the way from
    /// `start`'s network.
    pub(in crate::world) fn wander_road_end(&self, start: NodeId, to: Vec2, draw: u64) -> Option<NodeId> {
        let comp = self.road_component(start);
        let mut near: Vec<(f32, u32)> = self
            .roads
            .nodes
            .iter()
            .enumerate()
            .filter(|(i, n)| !n.segments.is_empty() && *i as u32 != start.0 && (comp.is_none() || self.road_component(NodeId(*i as u32)) == comp))
            .map(|(i, n)| (n.pos.distance(to), i as u32))
            .filter(|(d, _)| *d <= WANDER_REACH)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        near.truncate(6);
        if near.is_empty() {
            return None;
        }
        Some(NodeId(near[(draw % near.len() as u64) as usize].1))
    }
}
