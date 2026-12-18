//! [r38-traffic] (refactor Step 8.5, #36) Where a driver parks: the same
//! cost formula and the same reach for the trip being weighed
//! (`plan_parking`, the ETA) and for the car looking for a space
//! (`look_for_space`, `hunters_turn_in`).
//!
//! A building's own space (or the car park it keeps) comes first, wherever
//! it is free (`World::own_space_for`). With none, every place in reach is a
//! `ParkOption` with what it costs the driver: the drive there, the walk
//! back, the fee as they see money, and the trouble it may bring; the
//! cheapest wins (`ParkOption::decide`). The two can still pick different
//! places: the ETA leaves out the drive to each and weighs one kerb slot,
//! the driver at the door adds the real drive and weighs up to five slots
//! and three car parks. Before this the ETA sent drivers to car parks 400 m
//! off with the walk counted at 1.25 of the crow distance, while the driver
//! at the door looked at car parks within 180 m only, nearest first
//! whatever they charged, with the walk counted as the crow flies.

use super::*;
use std::collections::HashMap;

/// The furthest walk from a car park a driver settles for, metres: about
/// five minutes on foot.
pub(in crate::world) const LOT_WALK: f32 = 400.0;
/// A walk over the pavements against the crow distance.
const WALK_DETOUR: f32 = 1.25;
/// Clock minutes to make for a free kerb slot seen by the door when setting
/// off (it may be taken by the time they get there).
const KERB_FIND: f32 = 3.0;
/// What parking where it is banned counts as (a fine, maybe the tow truck),
/// clock minutes.
const BANNED_RISK: f32 = 12.0;

/// A place to leave the car.
#[derive(Clone, Copy, Debug)]
pub(in crate::world) enum ParkPlace {
    /// A free slot at the kerb.
    Kerb(KerbSlot),
    /// A space in a car park or let by a building, and the stop by its gate.
    Lot(BuildingId, (SegmentId, Vec2)),
}

/// A place a driver could park at, and what it costs them.
#[derive(Clone, Copy, Debug)]
pub(in crate::world) struct ParkOption {
    pub place: ParkPlace,
    /// Clock minutes on foot from there to the door.
    pub walk: f32,
    /// The fee there.
    pub fee: f32,
    /// Trouble it may bring, as clock minutes: a slot taken meanwhile, a fine.
    pub risk: f32,
}

impl ParkOption {
    /// What it costs a driver who weighs money at `money_w` minutes a unit
    /// and drives `drive` clock minutes more to get there.
    pub fn cost(&self, money_w: f32, drive: f32) -> f32 {
        drive + self.walk + self.risk + self.fee * money_w
    }

    /// The one to take: the cheapest of `options`, each with the drive to it
    /// (and the route, or whatever the caller drives by); the first on a tie.
    pub fn decide<R>(options: impl IntoIterator<Item = (ParkOption, f32, R)>, money_w: f32) -> Option<(ParkOption, R)> {
        options.into_iter().min_by(|a, b| a.0.cost(money_w, a.1).total_cmp(&b.0.cost(money_w, b.1))).map(|(o, _, r)| (o, r))
    }
}

impl World {
    /// Where a driver going to `target` parks without a hunt: a space of
    /// the building's own, or of the car park it keeps ([r8-parks] a park's
    /// visitors: the park's car park). The building whose space it is.
    /// `for_home`: the driver lives there (`own_space_at`).
    pub(in crate::world) fn own_space_for(&self, target: BuildingId, for_home: bool) -> Option<BuildingId> {
        self.own_space_at(self.park_car_park_for(target).unwrap_or(target), for_home)
    }

    /// Clock minutes on foot between two points `a` and `b` of the streets.
    pub(in crate::world) fn park_walk(&self, a: Vec2, b: Vec2) -> f32 {
        a.distance(b) * WALK_DETOUR / self.config.walk_speed.max(0.1)
    }

    /// Is `b` open to a driver not going there: a parking business with
    /// room, or a building letting spaces it does not use? [r39-cars] A mall
    /// lets none to someone parking for home (`for_home`): a neighbor's car
    /// stood there for days (on Harvey's DC2 60 of the 158 cars in the malls'
    /// lots at night, 107 hours each) in the shoppers' way.
    pub(in crate::world) fn lot_takes(&self, b: BuildingId, for_home: bool) -> bool {
        let mall = || self.buildings.get(b).is_some_and(|x| x.plot.form.is_some_and(|f| f.is_mall()));
        self.lot_open(b) || (self.spaces_to_let(b) > 0 && !(for_home && mall()))
    }

    /// [r39-cars] Is this car on the road being parked for its owner's
    /// home: the driver on the way there, or the car delivered there?
    pub(in crate::world) fn parking_for_home(&self, car_id: CarId) -> bool {
        self.delivery_home(car_id).is_some()
            || self.traffic.cars.get(car_id).and_then(|c| self.citizens.get(c.citizen)).is_some_and(|d| matches!(d.activity, Activity::Driving { to: Some(b), .. } if d.home == Some(b)))
    }

    /// Parking at car park (or letting building) `b`, for `door`.
    pub(in crate::world) fn lot_option(&self, b: BuildingId, door: Vec2) -> Option<ParkOption> {
        let center = self.building_lot(b)?.center;
        Some(ParkOption { place: ParkPlace::Lot(b, self.truck_stop(b)?), walk: self.park_walk(center, door), fee: self.parking_fee_at(b), risk: 0.0 })
    }

    /// [r39-cars] Will `b` still take a car that sets off for it now: more
    /// spaces free than cars already on their way there (`heading`, from
    /// `cars_heading_to_lots`)? With one space left every driver around
    /// picked the same car park, one got it, and the rest drove on to the
    /// next one and the next (on the big city a hunt took up to nine hours
    /// that way).
    fn lot_has_room_for_one_more(&self, b: BuildingId, for_home: bool, heading: &HashMap<BuildingId, usize>) -> bool {
        let free = if self.lot_open(b) { self.buildings[b].parking_free() } else { self.spaces_to_let(b) } as usize;
        self.lot_takes(b, for_home) && heading.get(&b).copied().unwrap_or(0) < free
    }

    /// [r40-parking] The cars on the road making for each car park now
    /// (`Errand::ToLot`). Counted once for a whole look round: every car
    /// was scanned again for each car park in reach (dc2_d68's tick about
    /// 6% slower since round 39).
    fn cars_heading_to_lots(&self) -> HashMap<BuildingId, usize> {
        let mut n: HashMap<BuildingId, usize> = HashMap::new();
        for c in self.traffic.cars.values() {
            if let Errand::ToLot(b) = c.errand {
                *n.entry(b).or_default() += 1;
            }
        }
        n
    }

    /// Car parks with room within `LOT_WALK` of `door` for a car that sets
    /// off there now, except `leaving` (the one the car stands in).
    /// `for_home`: see `lot_takes`.
    pub(in crate::world) fn lots_near(&self, door: Vec2, leaving: Option<BuildingId>, for_home: bool) -> impl Iterator<Item = ParkOption> + '_ {
        let mut heading: Option<HashMap<BuildingId, usize>> = None;
        self.buildings
            .iter()
            // (Only a building with spaces can be either kind: `lot_takes`.)
            .filter(|(_, b)| b.parking_capacity > 0)
            .filter(move |(id, b)| Some(*id) != leaving && self.lots.get(b.lot).is_some_and(|l| l.center.distance(door) <= LOT_WALK) && self.lot_has_room_for_one_more(*id, for_home, heading.get_or_insert_with(|| self.cars_heading_to_lots())))
            .filter_map(move |(id, _)| self.lot_option(id, door))
    }

    /// A free kerb slot `k` for `door`. `there`: the driver is looking at it
    /// now, not planning on it from home.
    pub(in crate::world) fn kerb_option(&self, k: KerbSlot, door: Vec2, there: bool) -> ParkOption {
        let risk = if !self.kerb_allowed(k.segment) {
            BANNED_RISK
        } else if there {
            0.0
        } else {
            KERB_FIND
        };
        ParkOption { place: ParkPlace::Kerb(k), walk: self.park_walk(k.pos, door), fee: 0.0, risk }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cheapest by drive, walk, fee and risk together, the first on a tie.
    #[test]
    fn the_cheapest_place_wins_whatever_kind_it_is() {
        let kerb = |walk, risk| ParkOption { place: ParkPlace::Kerb(KerbSlot { segment: SegmentId(0), side: 0, slot: 0, pos: Vec2::ZERO, heading: 0.0 }), walk, fee: 0.0, risk };
        let lot = |walk, fee| ParkOption { place: ParkPlace::Lot(BuildingId::default(), (SegmentId(0), Vec2::ZERO)), walk, fee, risk: 0.0 };
        let pick = |o: &[(ParkOption, f32)], money_w| ParkOption::decide(o.iter().enumerate().map(|(i, (p, d))| (*p, *d, i)), money_w).map(|(_, i)| i);
        let places = [(kerb(6.0, 3.0), 0.0), (lot(2.0, 5.0), 0.0), (lot(8.0, 0.5), 0.0)];
        assert_eq!(pick(&places, 1.0), Some(1), "7 minutes against 9 and 8.5");
        assert_eq!(pick(&places, 6.0), Some(0), "who counts every coin takes the kerb");
        assert_eq!(pick(&[(kerb(6.0, 0.0), 4.0), (lot(2.0, 5.0), 0.0)], 1.0), Some(1), "the drive there counts");
        assert_eq!(pick(&[(kerb(7.0, 0.0), 0.0), (lot(2.0, 5.0), 0.0)], 1.0), Some(0), "the first on a tie");
        assert_eq!(pick(&[], 1.0), None);
    }
}
