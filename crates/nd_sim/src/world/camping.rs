//! [r34-wild] Campgrounds in the world (`crate::wild`): placing one beside
//! a walking path or trail, its pitches, locals' camping trips (real
//! citizens: they set off in the afternoon, sleep at the campground and go
//! home in the morning), tourists who book a pitch as their bed in town,
//! the nightly fee to the city, and the campfires at the taken pitches.

use super::*;
use crate::services::Placeable;
use crate::wild::{self as wd, CampTrip, Campground, Pitch};

/// Salt for the camping hash rolls (no world RNG draws: a hash of the
/// tick and the citizen).
const SALT: u64 = 0xCA4F_F1E5;

impl World {
    /// [r34-wild] Is ground of this outline beside a walking path (a
    /// footpath drawn with the Path tool) or a nature park's trail (another
    /// lot's)? Within [`wd::PATH_REACH`] of its edge, or through it.
    pub fn beside_path_or_trail(&self, poly: &[Vec2], own: Option<LotId>) -> bool {
        if poly.len() < 3 {
            return false;
        }
        let (lo, hi) = crate::geom::bounds(poly);
        let reach = wd::PATH_REACH;
        let near = |a: Vec2, b: Vec2| -> bool {
            if a.x.max(b.x) < lo.x - reach || a.x.min(b.x) > hi.x + reach || a.y.max(b.y) < lo.y - reach || a.y.min(b.y) > hi.y + reach {
                return false;
            }
            let n = ((a.distance(b) / 3.0).ceil() as usize).max(1);
            (0..=n).any(|k| {
                let p = a.lerp(b, k as f32 / n as f32);
                point_in_polygon(p, poly) || crate::geom::distance_to_outline(p, poly) <= reach
            })
        };
        for (sid, seg) in self.roads.alive_segments() {
            if seg.kind != crate::roads::RoadKind::Path {
                continue;
            }
            let (a, b) = self.roads.segment_points(sid);
            if near(a, b) {
                return true;
            }
        }
        self.lots.iter().filter(|(id, l)| Some(*id) != own && crate::parks::ParkKind::wild_lot(l)).any(|(_, l)| l.park.as_ref().is_some_and(|p| p.paths.iter().any(|w| w.windows(2).any(|s| near(s[0], s[1])))))
    }

    /// [r34-wild] Why a campground cannot go on `lot` (beyond the checks
    /// every placement makes), or None.
    pub(in crate::world) fn campground_problem(&self, lot: &Lot, lot_id: Option<LotId>) -> Option<String> {
        if !self.beside_path_or_trail(&lot.polygon, lot_id) {
            return Some(format!("a campground goes beside a walking path or trail: draw a footpath to this ground (Path tool) or put it by a nature park's trail (none within {:.0} m of it)", wd::PATH_REACH));
        }
        if !self.landscape.is_flat() && self.landscape.is_water(lot.center) {
            return Some("a campground needs dry ground".into());
        }
        None
    }

    /// [r34-wild] Lay a campground out on `lot` and open it: the city's
    /// own ground, paid from the treasury, put up as a building site.
    pub fn build_campground(&mut self, lot_id: LotId) -> Result<BuildingId, String> {
        let what = Placeable::Campground;
        if let Some(problem) = self.placement_problem(what, lot_id) {
            return Err(problem);
        }
        let in_park = self.lots.get(lot_id).is_some_and(|l| l.land_use == LandUse::Park);
        self.take_over_lot(lot_id, "campground")?;
        self.take_for_city(lot_id);
        self.economy.debit_item(Flow::Construction, wd::COST, Item::Named("campground".into()));
        let n = self.fresh_seed();
        const NAMES: [&str; 8] = ["Pine Hollow", "Cedar Flat", "Coyote Wash", "Lantern Creek", "Red Mesa", "Juniper Bench", "Quarry Rim", "Ironwood"];
        let name = format!("{} Campground", NAMES[(n % NAMES.len() as u64) as usize]);
        let (pitches, order) = self.lay_pitches(lot_id, n);
        let parking = (pitches.len() as u16 / 2).max(4);
        let id = self.place_special(lot_id, name, wd::JOBS, parking, |b| {
            b.tier = Tier::Low;
            b.floors = 0;
            // The city's own ground (a road does not buy it out).
            b.city_parking = true;
            b.land_use = LandUse::Civic;
        });
        self.wild.campgrounds.insert(id, Campground { pitches, order, in_park, ..Campground::default() });
        self.start_civic_site(id);
        Ok(id)
    }

    /// The pitches of a campground on `lot_id`: a grid [`wd::PITCH_SPACING`]
    /// apart inside the lot (4.5 m in from its edge), as many as its area
    /// holds; camper pads nearest the gate, tents beyond. And the order
    /// they are let in (a shuffle by hash).
    pub(in crate::world) fn lay_pitches(&self, lot_id: LotId, seed: u64) -> (Vec<Pitch>, Vec<u16>) {
        let Some(lot) = self.lots.get(lot_id) else { return (Vec::new(), Vec::new()) };
        let poly = &lot.polygon;
        let (lo, hi) = crate::geom::bounds(poly);
        let want = ((lot.area() / wd::PITCH_AREA) as usize).clamp(1, wd::MAX_PITCHES);
        let gate = lot.car_point;
        let mut spots: Vec<Vec2> = Vec::new();
        let s = wd::PITCH_SPACING;
        let mut y = lo.y + s * 0.5;
        while y < hi.y {
            let mut x = lo.x + s * 0.5 + if ((y - lo.y) / s) as i32 % 2 == 1 { s * 0.5 } else { 0.0 };
            while x < hi.x {
                let p = Vec2::new(x, y);
                if point_in_polygon(p, poly) && crate::geom::distance_to_outline(p, poly) >= 4.5 && p.distance(gate) > 10.0 {
                    spots.push(p);
                }
                x += s;
            }
            y += s;
        }
        // Keep the ones nearest the middle when there are more than the
        // area holds (the loop road takes the rest).
        let mid = lot.center;
        spots.sort_by(|a, b| a.distance(mid).total_cmp(&b.distance(mid)).then(a.x.total_cmp(&b.x)).then(a.y.total_cmp(&b.y)));
        spots.truncate(want);
        let campers = spots.len() / 3;
        let mut by_gate: Vec<usize> = (0..spots.len()).collect();
        by_gate.sort_by(|&a, &b| spots[a].distance(gate).total_cmp(&spots[b].distance(gate)).then(a.cmp(&b)));
        let mut camper = vec![false; spots.len()];
        for &k in by_gate.iter().take(campers) {
            camper[k] = true;
        }
        let pitches: Vec<Pitch> = spots.iter().enumerate().map(|(k, p)| Pitch { at: *p, facing: (mid - *p).to_angle(), camper: camper[k] }).collect();
        let mut order: Vec<u16> = (0..pitches.len() as u16).collect();
        order.sort_by_key(|k| crate::hash::mix(seed ^ *k as u64, SALT));
        (pitches, order)
    }

    /// Is `b` an open campground?
    pub fn is_campground(&self, b: BuildingId) -> bool {
        self.wild.campgrounds.contains_key(&b)
    }

    /// Locals camping at `b` tonight (there, or on their way).
    pub fn camp_locals(&self, b: BuildingId) -> u16 {
        self.wild.trips.iter().filter(|t| t.ground == b).count() as u16
    }

    /// Tourists whose bed is a pitch at `b`.
    pub fn camp_tourists(&self, b: BuildingId) -> u16 {
        self.tourism.tourists.values().filter(|t| t.commuter.is_none() && t.hotel == b).count() as u16
    }

    /// Pitches taken tonight at `b` (locals and tourists), at most its pitches.
    pub fn pitches_taken(&self, b: BuildingId) -> u16 {
        let n = self.wild.campgrounds.get(&b).map_or(0, |c| c.pitches.len() as u16);
        (self.camp_locals(b) + self.camp_tourists(b)).min(n)
    }

    /// [r34-wild] Pitches open to book at `b` (an open campground's
    /// pitches less the locals': the tourists' beds, `hotel_beds`), at most
    /// [`wd::TOURIST_SHARE`] of them: the rest are first come, first served
    /// for locals who turn up (in a city full of visitors the tourists
    /// booked every pitch and no local ever got one).
    pub fn camp_beds_for_tourists(&self, b: BuildingId) -> u16 {
        let Some(c) = self.wild.campgrounds.get(&b) else { return 0 };
        if !self.buildings.get(b).is_some_and(|x| x.operating()) {
            return 0;
        }
        let n = c.pitches.len() as u16;
        let bookable = ((n as f32 * wd::TOURIST_SHARE).ceil() as u16).min(n);
        n.saturating_sub(self.camp_locals(b)).min(bookable)
    }

    /// Are campfires lit now (the evening, no ban)?
    pub fn campfire_hour(&self) -> bool {
        let h = self.clock.hour() as u8;
        (h >= wd::FIRE_FROM || h < wd::FIRE_OUT) && !self.wild.ban
    }

    /// Recount the pitches taken at every campground (`Wild::taken`).
    pub(in crate::world) fn refresh_camp_counts(&mut self) {
        let counts: std::collections::BTreeMap<BuildingId, u16> = self.wild.campgrounds.keys().map(|&b| (b, self.pitches_taken(b))).collect();
        self.wild.taken = counts;
    }

    /// Pitches taken at `b` as last counted (`Wild::taken`, hourly).
    pub fn pitches_taken_counted(&self, b: BuildingId) -> u16 {
        self.wild.taken.get(&b).copied().unwrap_or(0)
    }

    /// [r34-wild] The campfires burning now at `b`: one at each taken
    /// pitch (as last counted) in the evening, out by morning, none on a
    /// ban day.
    pub fn campfires(&self, b: BuildingId) -> Vec<Vec2> {
        if !self.campfire_hour() {
            return Vec::new();
        }
        let Some(c) = self.wild.campgrounds.get(&b) else { return Vec::new() };
        let taken = self.pitches_taken_counted(b) as usize;
        c.order.iter().take(taken).filter_map(|&k| c.pitches.get(k as usize)).map(|p| p.at + Vec2::from_angle(p.facing) * 3.5).collect()
    }

    /// The taken pitches at `b` as last counted (for the tents and vans
    /// drawn on them).
    pub fn taken_pitches(&self, b: BuildingId) -> Vec<Pitch> {
        let Some(c) = self.wild.campgrounds.get(&b) else { return Vec::new() };
        let taken = self.pitches_taken_counted(b) as usize;
        c.order.iter().take(taken).filter_map(|&k| c.pitches.get(k as usize).copied()).collect()
    }

    /// Every hour: locals set off camping in the afternoon; trips that never
    /// got there are dropped, finished ones closed; campgrounds that are
    /// gone are forgotten. Also the wildfire's hour (`step_wild_hour`).
    pub(super) fn step_camping(&mut self) {
        let tick = self.clock.tick;
        if tick % 60 != 23 {
            return;
        }
        let buildings = &self.buildings;
        self.wild.campgrounds.retain(|b, _| buildings.contains_key(*b));
        if self.wild.campgrounds.is_empty() && self.wild.trips.is_empty() {
            self.wild.taken.clear();
            return;
        }
        // The morning after the last night: pack up and go home.
        let leaving: Vec<(CitizenId, BuildingId)> = self.wild.trips.iter().filter(|t| t.until.is_some_and(|u| u <= tick)).filter(|t| self.citizens.get(t.citizen).is_some_and(|c| matches!(c.activity, Activity::Visiting(b) if b == t.ground))).map(|t| (t.citizen, t.ground)).collect();
        for (id, ground) in leaving {
            let home = self.citizens[id].home;
            let name = self.buildings.get(ground).map(|b| b.name.clone()).unwrap_or_default();
            if let Some(b) = self.buildings.get_mut(ground) {
                b.visitors = b.visitors.saturating_sub(1);
            }
            let c = &mut self.citizens[id];
            c.activity = Activity::Idle;
            c.thought = format!("Packed up the tent at {name}. Home.");
            if home.is_some() {
                self.travel_to(id, home, Purpose::Home);
            }
        }
        // Trips over: set off but never arrived in four hours, or home
        // (no longer at the campground once there).
        let citizens = &self.citizens;
        let grounds = &self.wild.campgrounds;
        self.wild.trips.retain(|t| {
            let Some(c) = citizens.get(t.citizen) else { return false };
            if !grounds.contains_key(&t.ground) {
                return false;
            }
            match t.until {
                None => tick < t.since + 240,
                Some(_) => matches!(c.activity, Activity::Visiting(b) if b == t.ground),
            }
        });
        let hour = self.clock.hour() as u8;
        if (14..21).contains(&hour) {
            self.plan_camp_trips();
        }
        self.refresh_camp_counts();
    }

    /// (14:00 to 20:00, so those home from work set off too.)
    /// Residents with an evening and the next morning free, money for the
    /// nights and a campground within a drive think of camping; a few go.
    fn plan_camp_trips(&mut self) {
        let tick = self.clock.tick;
        let grounds: Vec<(BuildingId, Vec2, u16)> = self
            .wild
            .campgrounds
            .iter()
            .filter(|(b, _)| self.buildings.get(**b).is_some_and(|x| x.operating() && !x.is_derelict()))
            .filter_map(|(b, c)| {
                let free = (c.pitches.len() as u16).saturating_sub(self.pitches_taken(*b));
                // Its gate (a campground has no door: the lot's car point).
                let gate = self.building_entrance(*b).or_else(|| self.buildings.get(*b).and_then(|x| self.lots.get(x.lot)).map(|l| l.car_point));
                (free > 0).then(|| gate.map(|p| (*b, p, free))).flatten()
            })
            .collect();
        if grounds.is_empty() {
            return;
        }
        let mut free: Vec<u16> = grounds.iter().map(|g| g.2).collect();
        let camping: std::collections::HashSet<CitizenId> = self.wild.trips.iter().map(|t| t.citizen).collect();
        let hour = self.clock.hour() as u8;
        let ids: Vec<CitizenId> = self.citizens.keys().collect();
        for id in ids {
            let Some(c) = self.citizens.get(id) else { continue };
            // A cheap roll first: few think of it on any afternoon (the
            // curious more: their traits are only worked out for the few
            // whose roll could pass).
            let roll = crate::hash::mix(c.seed ^ tick.wrapping_mul(0x9E37_79B9), SALT) as f32 / u64::MAX as f32;
            if roll >= 0.02 * 1.4 {
                continue;
            }
            let curiosity = crate::vehicle::traits_of(c.seed)[4];
            if roll >= 0.02 * (0.4 + curiosity) {
                continue;
            }
            let mut nights: u8 = if roll < 0.006 * (0.4 + curiosity) { 2 } else { 1 };
            if !matches!(c.activity, Activity::AtHome) || c.inside.is_none() || c.inside != c.home || c.asleep || c.stage() == crate::citizens::LifeStage::Child || camping.contains(&id) {
                continue;
            }
            // The household's purse and their pocket (`savings` alone is
            // only the pocket: most residents keep little in it).
            if self.spendable_money(id) < wd::NIGHT_FEE * nights as f32 + 30.0 {
                continue;
            }
            // Free tonight: no shift from now to midnight, none starting
            // before six; one with work tomorrow camps one night and packs
            // up in time for it (`camp_arrive`).
            let shift = c.work.and_then(|w| self.buildings.get(w)).map(|b| b.shift_for(c.seed));
            if let Some(s) = shift.filter(|s| !s.always()) {
                if (hour..24).any(|h| s.contains(h)) || s.open < 6 {
                    continue;
                }
                nights = 1;
            } else if shift.is_some() {
                continue;
            }
            let Some(home) = c.home.and_then(|h| self.building_entrance(h)) else { continue };
            // The nearest campground with a free pitch within a drive.
            let Some(k) = (0..grounds.len()).filter(|&k| free[k] > 0 && grounds[k].1.distance(home) <= wd::CATCHMENT).min_by(|&a, &b| grounds[a].1.distance(home).total_cmp(&grounds[b].1.distance(home))) else { continue };
            if self.services.in_custody(id) || self.is_patient(id) {
                continue;
            }
            let ground = grounds[k].0;
            self.travel_to(id, Some(ground), Purpose::Visit(LandUse::Park));
            // On the way: walking, riding or straight into the car
            // (`Driving` is not `is_traveling`).
            let going = self.citizens.get(id).is_some_and(|c| c.activity.is_traveling() || c.to_car.is_some() || matches!(c.activity, Activity::Driving { .. } | Activity::Passenger { .. }));
            if going {
                let name = self.buildings[ground].name.clone();
                self.citizens[id].thought = format!("Off camping at {name} for {}.", if nights == 2 { "two nights" } else { "the night" });
                self.wild.trips.push(CampTrip { citizen: id, ground, nights, since: tick, until: None });
                self.wild.stats.local_trips_total += 1;
                free[k] -= 1;
            }
        }
    }

    /// [r34-wild] Reached the campground on a camping trip: pay the nights
    /// to the city and pitch the tent; home in the morning after the last
    /// night. False when this is not a camping trip's end.
    pub(super) fn camp_arrive(&mut self, id: CitizenId, b: BuildingId) -> bool {
        let Some(k) = self.wild.trips.iter().position(|t| t.citizen == id && t.ground == b && t.until.is_none()) else { return false };
        if !self.buildings.get(b).is_some_and(|x| x.operating()) {
            self.wild.trips.remove(k);
            return false;
        }
        let tick = self.clock.tick;
        let nights = self.wild.trips[k].nights;
        let fee = wd::NIGHT_FEE * nights as f32;
        let paid = self.pay_city(self.purse_of(id), Flow::Tickets, fee, Some(Item::Building(b)));
        if let Some(c) = self.wild.campgrounds.get_mut(&b) {
            c.takings_today += paid;
            c.takings_total += paid as f64;
        }
        // Home the morning after the last night, between 8 and 10, or in
        // time for work (packed up 75 minutes before the shift).
        let day_start = tick - tick % 1440;
        let roll = crate::hash::mix(self.citizens[id].seed ^ tick, SALT ^ 0x5) % 120;
        let mut until = day_start + nights as u64 * 1440 + 8 * 60 + roll;
        let seed = self.citizens[id].seed;
        if let Some(s) = self.citizens[id].work.and_then(|w| self.buildings.get(w)).map(|b| b.shift_for(seed)).filter(|s| !s.always()) {
            until = until.min(day_start + nights as u64 * 1440 + (s.open as u64 * 60).saturating_sub(75));
        }
        self.wild.trips[k].until = Some(until);
        self.settle_footfall(id);
        let name = self.buildings[b].name.clone();
        let c = &mut self.citizens[id];
        c.activity = Activity::Visiting(b);
        c.inside = Some(b);
        c.next_decision_tick = until;
        c.thought = format!("Pitched the tent at {name}. Campfire tonight.");
        c.remember(tick, format!("Went camping at {name}."));
        c.mood = (c.mood + 0.06).min(1.0);
        if let Some(bld) = self.buildings.get_mut(b) {
            bld.visitors += 1;
        }
        true
    }

    /// At midnight: the night's guests counted, tonight's takings booked.
    pub(super) fn daily_camping(&mut self) {
        let ids: Vec<BuildingId> = self.wild.campgrounds.keys().copied().collect();
        let mut nights = 0u32;
        for b in ids {
            let taken = self.pitches_taken(b);
            nights += taken as u32;
            if let Some(c) = self.wild.campgrounds.get_mut(&b) {
                c.guests_last_night = taken;
                c.nights_total += taken as u64;
                c.takings_yesterday = c.takings_today;
                c.takings_today = 0.0;
            }
        }
        self.wild.stats.camp_nights_today = nights;
        self.wild.stats.camp_nights_total += nights as u64;
    }

    /// [r34-wild] A tourist's night at a campground (`daily_tourism`): the
    /// fee to the city. Returns what was paid.
    pub(super) fn camp_tourist_night(&mut self, tourist: crate::tourism::TouristId, b: BuildingId) -> f32 {
        let paid = self.pay_city(Account::Tourist(tourist), Flow::Tickets, wd::NIGHT_FEE, Some(Item::Building(b)));
        if let Some(c) = self.wild.campgrounds.get_mut(&b) {
            c.takings_today += paid;
            c.takings_total += paid as f64;
        }
        paid
    }

    /// [r34-wild] A campground for the inspector and the API.
    pub fn campground_report(&self, b: BuildingId) -> Option<wd::CampReport> {
        let c = self.wild.campgrounds.get(&b)?;
        let taken = self.pitches_taken(b);
        Some(wd::CampReport {
            pitches: c.pitches.len() as u16,
            camper_pitches: c.pitches.iter().filter(|p| p.camper).count() as u16,
            taken,
            free: c.pitches.len() as u16 - taken,
            locals_tonight: self.camp_locals(b),
            tourists_tonight: self.camp_tourists(b),
            guests_last_night: c.guests_last_night,
            night_fee: wd::NIGHT_FEE,
            takings_today: c.takings_today,
            takings_yesterday: c.takings_yesterday,
            takings_total: c.takings_total,
            nights_total: c.nights_total,
            campfires_now: self.campfires(b).len() as u16,
            campfire_ban: self.wild.ban,
            fire_risk: self.wild.risk,
            in_national_park: c.in_park,
        })
    }
}
