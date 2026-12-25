//! [carlife] Private cars as things with a place, and the vehicles that
//! come back to base.
//!
//! Every private car is an `OwnedCar` in `World::vehicles`: parked (at its
//! owner's home, a building's garage, a parking business, a kerb slot, or
//! squeezed onto the street when nothing was free) or on the road as a car
//! of the traffic model (`Car::owned`). Cars come into the city only when a
//! household drives in with one or someone buys one (at a dealer in town,
//! delivered home; or out of town, driven in from the map edge), and leave
//! it only when sold (driven to the dealer), scrapped, or driven out of town
//! by an emigrating owner (`CarEvent`). A trip starts at the car's space:
//! the driver walks to it, the car pulls out of the kerb into a gap, and at
//! the far end it parks: the destination's own spaces, else a kerb slot or a
//! paid lot nearby (whichever costs the driver less in walking and money),
//! else it circles the blocks around looking, and after a few tries squeezes
//! in anywhere. Searching, fees and slow trips are felt (`Commute`) and
//! weigh on how the driver travels next time.
//!
//! Trucks and vans belong to the business that sent them (`Errand::Haul`):
//! after the job they drive back and park in its fleet
//! (`Vehicles::fleet_parked`), or leave town when they came from elsewhere.

use super::*;
use crate::citizens::{ToCar, TripMode};
use crate::traffic::LaneId;
use rand::seq::SliceRandom;
use crate::vehicle::{CarEvent, CarPlace, Errand, OwnedCar, ParkKind, ParkSpot, VehicleId, VehicleModel, BIKE_PRICE};

mod kerbs;
pub(in crate::world) use kerbs::{PARKED_HALF_LEN, SQUEEZE_REACH, SQUEEZE_SLOT};
use kerbs::PARKED_HALF_WIDTH;
mod parking;
#[cfg(test)]
pub(in crate::world) use parking::{fill_band, parking_band};
#[cfg(test)]
pub(in crate::world) use parking_hunt::REAL_VALUE_OF_TIME;
mod vehicle_routes;
mod parking_hunt;
mod parking_choice;
pub(in crate::world) use parking_choice::{ParkOption, ParkPlace, LOT_WALK};
mod car_market;
pub(in crate::world) use car_market::used_car_worth;
mod commute;
mod eta;
pub(in crate::world) use eta::{EtaFresh, PARKING_LEARN_CAP};
#[cfg(test)]
pub(in crate::world) use eta::ETA_TTL;
mod jam;

/// A parked car this close to where a trip starts is walked to and driven.
pub(super) const CAR_REACH: f32 = 320.0;
/// [r18-motion] How far a citizen weighing a trip will walk to their own
/// car (the walk counted in the trip's time). Only cars within
/// `CAR_REACH` were offered: on Harvey's day-81 save 2,420 of 5,334 owners'
/// cars stood beyond it (a squeeze place or a car park a median 760 m from
/// home, for a median 42 hours), so 45% of the owners biked and walked
/// everywhere and the roads emptied.
pub(super) const CAR_WALK_REACH: f32 = 1000.0;
/// [r22-traffic] (CL15) What pulling out across a quiet street, or
/// stopping on its far side, counts as against a longer drive (metres):
/// a turn across the oncoming lane, and the walk over at the far end.
pub(super) const CROSS_STREET_COST: f32 = 40.0;
/// [r18-motion] What leaving one's own car where it stands, away from
/// home, adds to every other way of making the trip (cost points, about
/// minutes): coming back for it. A car driven to work and left there for
/// the bike home stood there, out of reach of home, until fetched.
pub(super) const LEAVE_CAR_COST: f32 = 20.0;
/// [r18-motion] A bike owner whose car stands farther than this rides to
/// it (and back to it, to fetch it home): on foot a car 760 m off was a
/// 135-minute walk.
pub(super) const RIDE_TO_CAR_OVER: f32 = 150.0;
/// [r19-follow] A bike kept at home is to hand for the ride to the car only
/// when setting off this close to the home's door.
pub(super) const BIKE_AT_HOME_DOOR: f32 = 60.0;
/// [r18-parking] Leaving one's own car where it stands, away from home, on
/// the way home: the next trip out starts from a car not there. Weighs more
/// than [`LEAVE_CAR_COST`] (any other trip): on Harvey's day-81 save 476 of
/// the cars stranded over a day had been parked near where the driver went,
/// and then not driven back.
pub(super) const LEAVE_CAR_HOME_COST: f32 = 45.0;
/// [r18-parking] A driver with nowhere legal to park leaves the car within
/// this of where they are going (a corner squeeze place) before anywhere
/// near where the circling left it.
pub(super) const NEAR_TARGET: f32 = 250.0;
/// No kerb parking this close to either end of a street (the junction).
const KERB_MARGIN: f32 = 12.0;
/// [services] Seconds a vehicle with no road off the map waits at the kerb
/// before it looks for one again (`retire_vehicle`).
pub(super) const RETIRE_RETRY_SECONDS: f32 = 300.0;
/// Length of a kerb slot.
const KERB_PITCH: f32 = 6.5;
/// How far from the destination a driver will park at a kerb.
const KERB_WALK: f32 = 170.0;
/// [parking] A hunting driver sees a lot's gate this far ahead (m).
const LOT_SPOT_AHEAD: f32 = 70.0;
/// Streets a driver circles through looking for a space.
const SEARCH_RADIUS: f32 = 240.0;
/// Places checked before parking anywhere at all.
const MAX_TRIES: u8 = 4;
/// [parking] Rounds after which the driver takes any free slot at all.
const GIVE_UP: u8 = 10;
/// [parking] Ticks (sim minutes) of hunting after which a driver looks
/// further and at banned kerbs, however few places it has tried.
const HUNT_DESPERATE: u64 = 20;
/// [parking] Ticks of hunting after which a driver stops looking and
/// leaves the car where it can: a banned kerb nearby, a free one further
/// off, else squeezed in where it stands.
pub(super) const HUNT_GIVE_UP: u64 = 60;
/// [parking] Seconds a worn-out hunter stands in a queue before it leaves
/// the car where it is (`World::hunters_give_up`).
const HUNT_STUCK: f32 = 120.0;
/// [bridge-riders] Ticks of hunting after which a hunter still on the move
/// (crawling round a loop of jams, never standing `HUNT_STUCK` seconds in
/// one go) leaves the car as soon as it is going slowly: Harvey's flag, a
/// driver "raging because it took too long" had circled the same blocks
/// near the cabaret for four hours.
const HUNT_ABANDON: u64 = HUNT_GIVE_UP * 2;
/// [bridge-riders] Slow enough (m/s) for an abandoning hunter to pull in.
const HUNT_ABANDON_SPEED: f32 = 3.0;
/// Walking the last stretch from the car below this is just getting out.
const GET_OUT: f32 = 20.0;

/// A free kerb slot: segment, side, slot, where it stands, heading.
#[derive(Clone, Copy, Debug)]
pub(super) struct KerbSlot {
    pub segment: SegmentId,
    pub side: u8,
    pub slot: u16,
    pub pos: Vec2,
    pub heading: f32,
}

impl World {
    // ── keeping things straight ─────────────────────────────────────────

    /// Building `bid` has `cap` spaces from now on; cars in it beyond them
    /// go to the street nearby.
    pub(in crate::world) fn set_spaces(&mut self, bid: BuildingId, cap: u16) {
        self.buildings[bid].parking_capacity = cap;
        let inside: Vec<VehicleId> = self.vehicles.cars.iter().filter(|(_, c)| c.spot().is_some_and(|s| s.kind.uses_building() && s.building == Some(bid))).map(|(id, _)| id).collect();
        for &vid in inside.iter().skip(cap as usize) {
            // (Off the building's count first: nothing recounts it later.)
            let pos = self.unpark(vid).map(|s| s.pos).unwrap_or_default();
            self.vehicles.cars[vid].place = CarPlace::Driving(CarId::default());
            let spot = self.place_near(pos, None).unwrap_or_else(|| self.squeezed_spot(pos));
            self.park_at(vid, spot);
        }
    }

    /// [r38-traffic] (refactor Step 8.5, audit item 74) Migration 24: malls
    /// counted a number of spaces by their plots or their seed; they are the
    /// bays drawn now (`parking_layout::mall_site`).
    pub(in crate::world) fn migrate_mall_bays(&mut self) {
        self.refresh_no_kerb();
        self.vehicles.reindex_kerbs();
        self.recount_malls(true);
    }

    /// [r38-traffic] Count every mall's bays on its site as it is now; one
    /// whose count changed (`all`: every one) has that many spaces from now
    /// on. Run when the roads are rebuilt too: the works may take a plot
    /// of a mall that stays open (`refresh_kerbs`).
    pub(in crate::world) fn recount_malls(&mut self, all: bool) {
        let malls: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| b.plot.form.is_some_and(|f| f.is_mall())).map(|(id, _)| id).collect();
        for bid in malls {
            let before = self.buildings[bid].mall_bays;
            self.count_mall_bays(bid);
            let b = &self.buildings[bid];
            let opened = b.construction.is_none() && self.lots.get(b.lot).is_some_and(|l| l.car_access());
            if opened && (all || b.mall_bays != before) {
                self.set_spaces(bid, b.mall_bays.saturating_add(b.back_spaces));
            }
        }
    }

    /// After a load: give saves from before persistent cars a car for every
    /// owner (parked at home, or with them on the road), make the building
    /// counts match the cars in them, and rebuild the kerb index.
    pub(super) fn vehicles_after_load(&mut self) {
        // Records whose owner is gone and who are not driving away.
        let orphans: Vec<VehicleId> = self
            .vehicles
            .cars
            .iter()
            .filter(|(id, c)| match c.place {
                CarPlace::Parked(_) => !self.citizens.get(c.owner).is_some_and(|o| o.car == Some(*id)) && !self.spare_kept(c) && c.dealer.is_none(),
                CarPlace::Driving(cid) => !self.traffic.cars.get(cid).is_some_and(|t| t.owned.is_some()),
            })
            .map(|(id, _)| id)
            .collect();
        for vid in orphans {
            let place = self.vehicles.cars[vid].place;
            match place {
                CarPlace::Driving(_) => {
                    // Its traffic car was dropped: park it where its owner is.
                    let owner = self.vehicles.cars[vid].owner;
                    match self.citizens.get(owner).filter(|c| c.car == Some(vid)).map(|c| c.pos) {
                        Some(p) => self.park_stranded(vid, p),
                        None => {
                            self.vehicles.cars.remove(vid);
                            self.vehicles.note(CarEvent::Scrapped);
                        }
                    }
                }
                CarPlace::Parked(_) => {
                    self.vehicles.cars.remove(vid);
                    self.vehicles.note(CarEvent::Scrapped);
                }
            }
        }
        for c in self.citizens.values_mut() {
            if c.car.is_some_and(|v| !self.vehicles.cars.contains_key(v)) {
                c.car = None;
            }
        }
        // [parking] Surface lots from older saves: their spaces are the bays
        // their parcel fits (as drawn); cars beyond them move to the street.
        let surface: Vec<(BuildingId, u16)> = self
            .buildings
            .iter()
            .filter(|(_, b)| b.is_parking() && b.floors == 0 && b.construction.is_none())
            // [land-assembly] Over the whole site of one grown over the plots behind it.
            .filter_map(|(id, _)| self.footprint(id).map(|l| (id, crate::parking_layout::surface_capacity(&l).max(1))))
            .collect();
        if !surface.is_empty() {
            self.refresh_no_kerb();
            self.vehicles.reindex_kerbs();
        }
        for (bid, cap) in surface {
            self.set_spaces(bid, cap);
        }
        // [r7-citizen-story] A park has the bays of its own car park
        // (`sync_park_bays`, run before this) and no others: cars parked in
        // spaces an older save gave it go to the street.
        let parks: Vec<(BuildingId, u16)> = self.buildings.iter().filter(|(_, b)| b.land_use == LandUse::Park).map(|(id, b)| (id, if b.service.is_none() { b.parking_capacity } else { 0 })).collect();
        for (bid, bays) in parks {
            self.set_spaces(bid, bays);
        }
        // Building counts follow the cars in them.
        for b in self.buildings.values_mut() {
            b.parking_used = 0;
        }
        for car in self.vehicles.cars.values() {
            if let Some(s) = car.spot().filter(|s| s.kind.uses_building()) {
                if let Some(b) = s.building.and_then(|b| self.buildings.get_mut(b)) {
                    b.parking_used = b.parking_used.saturating_add(1);
                }
            }
        }
        self.refresh_no_kerb();
        self.vehicles.reindex_kerbs();
        // Old saves: owners without a car record get one where they are.
        let ids: Vec<CitizenId> = self.citizens.iter().filter(|(_, c)| c.owns_car && c.car.is_none()).map(|(id, _)| id).collect();
        for id in ids {
            let model = {
                let c = &mut self.citizens[id];
                *c.vehicle.get_or_insert_with(|| VehicleModel::fallback(c.seed, c.income, c.age))
            };
            let driving = match self.citizens[id].activity {
                Activity::Driving { car, .. } => self.traffic.cars.contains_key(car).then_some(car),
                _ => None,
            };
            match driving {
                Some(car) => {
                    let vid = self.new_car(id, model, CarPlace::Driving(car), CarEvent::Migrated);
                    self.traffic.cars[car].owned = Some(vid);
                }
                None => {
                    let home = self.citizens[id].home;
                    let near = home.and_then(|h| self.building_entrance(h)).unwrap_or(self.citizens[id].pos);
                    let spot = self.place_near(near, home).unwrap_or_else(|| self.squeezed_spot(near));
                    let vid = self.new_car(id, model, CarPlace::Driving(CarId::default()), CarEvent::Migrated);
                    self.park_at(vid, spot);
                }
            }
        }
        for c in self.citizens.values_mut() {
            c.owns_car = c.car.is_some();
        }
        // [parking] Street cars from older saves without a slot of their
        // own (stacked on one point) get one now.
        self.refresh_kerbs();
    }

    /// Hourly: cars parked at a building that has gone are moved to the
    /// street outside; cars still on a dealer's forecourt are delivered;
    /// fleets of businesses that are gone are sold off.
    pub(super) fn hourly_vehicles(&mut self) {
        self.refresh_no_kerb();
        let lost: Vec<(VehicleId, Vec2)> = self
            .vehicles
            .cars
            .iter()
            // [r26-movebugs] (PT31-24) Not a car still on order out of town.
            .filter(|(id, _)| !self.car_on_order(*id))
            .filter_map(|(id, c)| c.spot().map(|s| (id, *s)))
            .filter(|(_, s)| s.kind.uses_building() || s.kind == ParkKind::Dealer)
            .filter(|(_, s)| !s.building.is_some_and(|b| self.buildings.contains_key(b)))
            .map(|(id, s)| (id, s.pos))
            .collect();
        for (vid, pos) in lost {
            self.unpark(vid);
            self.vehicles.cars[vid].place = CarPlace::Driving(CarId::default());
            let spot = self.place_near(pos, None).unwrap_or_else(|| self.squeezed_spot(pos));
            self.park_at(vid, spot);
        }
        self.hourly_dealers();
        let buildings = &self.buildings;
        self.vehicles.fleet_parked.retain(|b, n| *n > 0 && buildings.contains_key(*b));
        // A private car on the road whose record says otherwise, or the
        // other way round, is put right (never deleted).
        let stale: Vec<VehicleId> = self.vehicles.cars.iter().filter(|(id, c)| matches!(c.place, CarPlace::Driving(cid) if self.traffic.cars.get(cid).is_none_or(|t| t.owned != Some(*id)))).map(|(id, _)| id).collect();
        for vid in stale {
            let owner = self.vehicles.cars[vid].owner;
            let pos = self.citizens.get(owner).map(|c| c.pos).unwrap_or_default();
            self.park_stranded(vid, pos);
        }
    }

    /// Midnight: the day's counts start again.
    pub(super) fn daily_vehicles(&mut self) {
        self.daily_city_lots();
        let s = &mut self.vehicles.stats;
        s.trips_yesterday = s.trips_today;
        s.trips_today = Default::default();
        for m in s.trip_took.iter_mut().chain(s.trip_reckoned.iter_mut()) {
            *m *= 0.5;
        }
        s.bought_today = 0;
        s.sold_today = 0;
        s.bikes_bought_today = 0;
        s.bikes_sold_today = 0;
        s.circled_today = 0;
        s.search_seconds_today = 0.0;
        s.parked_today = Default::default();
        s.fleet_returned_today = 0;
        s.eta_drives_today = 0;
        s.eta_minutes_today = 0.0;
        s.eta_drove_today = 0.0;
        s.walked_no_other_way_today = 0;
        s.stayed_no_way_today = 0;
    }

    /// Each night: what people remember of their trips fades. After the
    /// households' day and the stress, which go by the day as it was.
    pub(super) fn fade_commutes(&mut self) {
        for c in self.citizens.values_mut() {
            c.commute.fade();
        }
    }
}

/// [economy] A car dealership sells to buyers this far away; a bike shop
/// to riders this far. Beyond, the old shop down the road will do.
pub const CAR_DEALER_REACH: f32 = 4000.0;
pub const BIKE_SHOP_REACH: f32 = 2500.0;

/// How a citizen names a vehicle, for their memories.
pub(super) fn model_label(m: &VehicleModel) -> String {
    let old = if m.class == crate::vehicle::VehicleClass::Cheap { "beat-up " } else { "" };
    let flash = if m.tuned { "souped-up " } else { "" };
    format!("{old}{flash}{}", m.body.label().replace('_', " "))
}

#[cfg(test)]
impl World {
    /// Tests: give a citizen a car parked near `near` (a purchase).
    pub(super) fn give_car_parked(&mut self, id: CitizenId, near: Vec2) -> VehicleId {
        let model = VehicleModel::fallback(self.citizens[id].seed, self.citizens[id].income, self.citizens[id].age);
        let home = self.citizens[id].home;
        let spot = self.place_near(near, home).expect("a street to park on");
        let vid = self.new_car(id, model, CarPlace::Driving(CarId::default()), CarEvent::Bought);
        self.park_at(vid, spot);
        vid
    }
}
