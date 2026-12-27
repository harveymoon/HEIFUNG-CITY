//! [carlife] Parking and unparking: the spots a car stands in, kept valid
//! when the streets change.

use super::*;
use crate::services::{UnitKind, UnitState};
use crate::traffic::SceneZone;

/// [r2-traffic] Which band of fullness a car park is in: the cars drawn on
/// it (baked into its mesh, `parking_visual`) are redrawn when it changes.
/// Every car counts while few stand there, then every 1/24 of the bays:
/// in eighths a 109-bay lot "2/109 taken" was still drawn empty (K44).
pub(in crate::world) fn parking_band(used: u16, capacity: u16) -> u32 {
    let (used, cap) = (used as u32, capacity.max(1) as u32);
    if used <= 12 {
        used
    } else {
        13 + used * 24 / cap
    }
}

/// [r38-traffic] The band building `b`'s car park is drawn in. A mall's
/// goes by quarters: its few bays by the shops fill and empty all day, and
/// each redraw builds the whole block again (by the car, malls alone made
/// half as many parking redraws again as every car park together).
pub(in crate::world) fn fill_band(b: &Building) -> u32 {
    if b.plot.form.is_some_and(|f| f.is_mall()) {
        (b.parking_used > 0) as u32 + b.parking_used as u32 * 4 / b.parking_capacity.max(1) as u32
    } else {
        parking_band(b.parking_used, b.parking_capacity)
    }
}

impl World {
    /// Put a car in a space: the building's count, the kerb index, the
    /// owner's `parked_at`.
    pub(in crate::world) fn park_at(&mut self, vid: VehicleId, spot: ParkSpot) {
        let Some(car) = self.vehicles.cars.get_mut(vid) else { return };
        car.place = CarPlace::Parked(spot);
        let owner = car.owner;
        if spot.kind.uses_building() {
            if let Some(b) = spot.building.and_then(|b| self.buildings.get_mut(b)) {
                let before = fill_band(b);
                b.parking_used = b.parking_used.saturating_add(1);
                if b.parking_visual().is_some() && before != fill_band(b) {
                    self.events.push(SimEvent::BuildingChanged(spot.building.expect("found above")));
                }
            }
        }
        if spot.kind.on_street() && spot.slot != u16::MAX {
            if let Some(seg) = spot.segment {
                self.vehicles.kerbs.entry(seg).or_default().insert((spot.side, spot.slot), vid);
                self.parked_along(seg);
            }
        }
        if let Some(c) = self.citizens.get_mut(owner).filter(|c| c.car == Some(vid)) {
            c.parked_at = if spot.kind.uses_building() { spot.building } else { None };
        }
    }

    /// Take a car out of its space (it is about to drive, or to go).
    pub(in crate::world) fn unpark(&mut self, vid: VehicleId) -> Option<ParkSpot> {
        let spot = *self.vehicles.cars.get(vid)?.spot()?;
        if spot.kind.uses_building() {
            if let Some(b) = spot.building.and_then(|b| self.buildings.get_mut(b)) {
                let before = fill_band(b);
                b.parking_used = b.parking_used.saturating_sub(1);
                if b.parking_visual().is_some() && before != fill_band(b) {
                    self.events.push(SimEvent::BuildingChanged(spot.building.expect("found above")));
                }
            }
        }
        if spot.kind.on_street() {
            if let Some(m) = spot.segment.and_then(|s| self.vehicles.kerbs.get_mut(&s)) {
                if m.get(&(spot.side, spot.slot)) == Some(&vid) {
                    m.remove(&(spot.side, spot.slot));
                }
            }
            if let Some(seg) = spot.segment {
                self.parked_along(seg);
            }
        }
        let owner = self.vehicles.cars[vid].owner;
        if let Some(c) = self.citizens.get_mut(owner).filter(|c| c.car == Some(vid)) {
            c.parked_at = None;
        }
        Some(spot)
    }

    /// [r45-apart] Who stands along the streets, for the vehicles beside them
    /// (`Traffic::parked`): kept up by `park_at` and `unpark`, looked up here where
    /// a cab, a food truck or a police car came or went, and everywhere after a load
    /// or when the lanes were laid anew.
    pub(in crate::world) fn parked_in_lanes(&mut self) {
        let others = self.others_at_curbs();
        let laid = self.traffic.net.version;
        let parked = &mut self.traffic.parked;
        let mut streets: Vec<SegmentId> = Vec::new();
        if !std::mem::replace(&mut self.vehicles.kerbs_told, true) || parked.laid != laid {
            parked.lanes.clear();
            streets.extend(self.vehicles.kerbs.keys());
            streets.extend(others.iter().map(|o| o.0));
        } else if others != parked.others {
            streets.extend(others.iter().chain(&parked.others).map(|o| o.0));
        }
        (parked.others, parked.laid) = (others, laid);
        streets.sort_unstable();
        streets.dedup();
        for seg in streets {
            self.parked_along(seg);
        }
    }

    /// Food trucks at their pitches, cabs waiting at ranks and curbs, police cars and
    /// ambulances at a call or on their beat (an engine at a fire has a zone of its
    /// own: `Traffic::scenes`).
    fn others_at_curbs(&self) -> Vec<(SegmentId, SceneZone)> {
        let half = |body| crate::vehicle::body_length(body) * 0.5;
        let trucks = self.food_trucks.trucks.values().filter_map(|t| Some((t.model.body, t.place.pitch()?)));
        let mut out: Vec<(SegmentId, SceneZone)> = trucks.map(|(body, p)| (p.segment, SceneZone::new(p.pos, p.heading, half(body), 1.1))).collect();
        let cabs = self.taxis.cabs.values().filter_map(|c| Some((c.model.body, c.place.at_curb()?)));
        out.extend(cabs.map(|(body, (seg, pos, heading))| (seg, SceneZone::new(pos, heading, half(body), PARKED_HALF_WIDTH))));
        let before = &self.traffic.parked.others;
        for u in self.services.units.values().filter(|u| u.car.is_none() && u.kind != UnitKind::FireEngine && matches!(u.state, UnitState::OnScene | UnitState::Patrol)) {
            let zone = SceneZone::new(u.pos, u.heading, u.kind.length() * 0.5, 1.1);
            // (Its street, looked up as it stops.)
            let street = before.iter().find(|o| o.1 == zone).map(|o| o.0).or_else(|| self.roads.nearest_street(u.pos).map(|n| n.0));
            out.extend(street.map(|s| (s, zone)));
        }
        out
    }

    /// [r45-apart] Those about to stop at the curb look for a free place as they come
    /// up to it (`Traffic::aim_for_curb`), rather than from where they stopped. [r47-small]
    /// Drivers about to park there roll into the very place.
    pub(in crate::world) fn aim_for_curbs(&mut self) {
        let near = |c: &crate::traffic::Car| c.route.len() - c.idx < 8 && !c.entering && c.hold <= 0.0;
        let (parks, ids): (Vec<CarId>, Vec<CarId>) =
            self.traffic.cars.iter().filter(|&(id, c)| near(c) && (c.errand == Errand::ToKerb || self.stops_at_curb(id, c))).map(|(id, _)| id).partition(|&id| self.traffic.cars[id].errand == Errand::ToKerb);
        let slot = |id: CarId| {
            let c = &self.traffic.cars[id];
            let (end, ahead) = self.traffic.net.lanes[*c.route.last()? as usize].point_at(c.s_end);
            let near = self.free_kerb_near(end, KERB_PITCH).filter(|k| Vec2::from_angle(k.heading).dot(ahead) > 0.9);
            near.filter(|_| c.has_its_place().is_none()).map(|k| (id, k.pos))
        };
        let parks = parks.into_iter().filter_map(slot).collect();
        self.traffic.aim_for_curbs(ids, parks);
    }

    /// Does this vehicle stop at the curb at the end of its way: a truck or van with a
    /// delivery, a cab, a police car or an ambulance, or a car with someone to let out?
    fn stops_at_curb(&self, id: CarId, c: &crate::traffic::Car) -> bool {
        use crate::taxi::CabJob;
        if let Some(load) = &c.cargo {
            return !crate::world::industry::is_return_trip(load) && self.buildings.contains_key(load.to) && self.bay_depot(load.to).is_none();
        }
        match c.errand {
            Errand::Haul { .. } => true,
            Errand::Taxi(cab) => self.taxis.cabs.get(cab).is_some_and(|k| matches!(k.job, CabJob::Pickup { .. } | CabJob::Fare { .. } | CabJob::ToRank { .. })),
            Errand::Trip if self.rides.onward.iter().any(|l| l.driver == c.citizen) => true,
            _ => self.services.unit_of_car(id).and_then(|u| self.services.units.get(u)).is_some_and(|u| u.pulls_in()),
        }
    }

    /// Who stands along `seg`, told to the traffic anew.
    fn parked_along(&mut self, seg: SegmentId) {
        let net = &self.traffic.net;
        let Some(lanes) = net.lanes_on(&seg).cloned() else { return };
        let cars = self.vehicles.kerbs.get(&seg).into_iter().flat_map(|m| m.values()).filter_map(|v| self.vehicles.cars.get(*v)?.spot());
        let cars = cars.map(|s| (s.pos, s.heading, PARKED_HALF_LEN));
        let others = self.traffic.parked.others.iter().filter(|o| o.0 == seg).map(|(_, z)| (z.pos, z.heading, z.half_len));
        let mut there: Vec<(LaneId, (f32, f32))> = Vec::new();
        for (pos, heading, half) in cars.chain(others) {
            // The lane at the curb there, going the way it faces.
            let ahead = Vec2::from_angle(heading);
            let beside = lanes.iter().filter(|&&l| net.lanes[l as usize].right.is_none()).map(|&l| (l, net.lanes[l as usize].project(pos)));
            let beside = beside.filter(|&(l, (s, _))| net.lanes[l as usize].point_at(s).1.dot(ahead) > 0.0);
            if let Some((l, (s, _))) = beside.min_by(|a, b| a.1 .1.total_cmp(&b.1 .1)) {
                there.push((l, (s - half, s + half)));
            }
        }
        let parked = &mut self.traffic.parked.lanes;
        for l in &lanes {
            parked.remove(l);
        }
        for (l, at) in there {
            parked.entry(l).or_default().push(at);
        }
    }

    /// A spot in a building's spaces (home, garage, lot, forecourt).
    pub(in crate::world) fn building_spot(&self, kind: ParkKind, b: BuildingId) -> Option<ParkSpot> {
        // [r8-parks] A park's car park: a bay of its own, out in the open.
        if let Some(s) = self.park_bay_spot(kind, b) {
            return Some(s);
        }
        let lot = self.building_lot(b)?;
        let pos = if lot.car_segment.is_some() { lot.car_point } else { lot.entrance() };
        Some(ParkSpot { kind, building: Some(b), segment: lot.car_segment, side: 0, slot: 0, pos, heading: 0.0, since: self.clock.tick, ..Default::default() })
    }

    /// A kerb slot as a parking spot: legal, or `Overflow` (parked where
    /// it is not allowed) when the street bans parking.
    pub(in crate::world) fn kerb_spot(&self, k: KerbSlot) -> ParkSpot {
        let kind = if self.kerb_allowed(k.segment) { ParkKind::Kerb } else { ParkKind::Overflow };
        ParkSpot { kind, building: None, segment: Some(k.segment), side: k.side, slot: k.slot, pos: k.pos, heading: k.heading, since: self.clock.tick, ..Default::default() }
    }

    /// [parking] Nowhere legal: the nearest free slot on a street where
    /// parking is banned, else a legal one further off. Always a slot of
    /// its own (it used to be the nearest kerb point, so cars that gave up
    /// near the same place stood on top of each other).
    pub(super) fn overflow_spot(&self, p: Vec2) -> Option<ParkSpot> {
        let k = self
            .free_illegal_slots_near(p, KERB_WALK, 1)
            .into_iter()
            .next()
            .or_else(|| self.free_kerbs_near(p, 700.0, 1).into_iter().next())
            .or_else(|| self.free_illegal_slots_near(p, 700.0, 1).into_iter().next())?;
        Some(self.kerb_spot(k))
    }

    /// [r18-parking] Nowhere legal near `target` (where the driver is
    /// going): a banned slot within a kerb's walk of it, a legal one within
    /// twice that, a squeeze place within [`NEAR_TARGET`]; only then
    /// [`overflow_spot`] round `pos`, where the car is.
    pub(in crate::world) fn overflow_spot_near(&self, target: Vec2, pos: Vec2) -> Option<ParkSpot> {
        let k = self
            .free_illegal_slots_near(target, KERB_WALK, 1)
            .into_iter()
            .next()
            .or_else(|| self.free_kerbs_near(target, KERB_WALK * 2.0, 1).into_iter().next())
            .or_else(|| self.free_squeeze_near(target, NEAR_TARGET));
        match k {
            Some(k) if k.slot >= SQUEEZE_SLOT => Some(ParkSpot { kind: ParkKind::Overflow, segment: Some(k.segment), side: k.side, slot: k.slot, pos: k.pos, heading: k.heading, since: self.clock.tick, ..Default::default() }),
            Some(k) => Some(self.kerb_spot(k)),
            None => self.overflow_spot(pos),
        }
    }

    /// The best place to leave a car near `p` with nobody to pay: the
    /// owner's home if `home` has room, a kerb slot, else the street.
    pub(in crate::world) fn place_near(&self, p: Vec2, home: Option<BuildingId>) -> Option<ParkSpot> {
        if let Some(h) = home.filter(|h| self.buildings.get(*h).is_some_and(|b| b.parking_free() > 0)) {
            if self.building_lot(h).is_some_and(|l| l.entrance().distance(p) < 60.0) {
                return self.building_spot(ParkKind::Home, h);
            }
        }
        if let Some(k) = self.free_kerb_near(p, KERB_WALK) {
            return Some(self.kerb_spot(k));
        }
        self.overflow_spot(p)
    }

    /// A car taken off the road by the world (roads rebuilt, a bad save):
    /// it parks where it stood.
    pub(in crate::world) fn park_stranded(&mut self, vid: VehicleId, pos: Vec2) {
        let Some(car) = self.vehicles.cars.get(vid) else { return };
        // [boot] A clamped car is only shifted along the kerb, clamp and all.
        let booted = car.spot().is_some_and(|s| s.booted);
        if car.spot().is_some() {
            self.unpark(vid);
        }
        let home = self.citizens.get(self.vehicles.cars[vid].owner).and_then(|c| c.home);
        let near = if booted { self.boot_spot(pos) } else { self.place_near(pos, home) };
        let mut spot = near.unwrap_or_else(|| self.squeezed_spot(pos));
        spot.booted = booted;
        self.park_at(vid, spot);
    }

    /// [boot] Where a car pulls over to be clamped: a free kerb slot close
    /// by (legal or not), else the street's edge right here, off the lanes.
    pub(in crate::world) fn boot_spot(&self, pos: Vec2) -> Option<ParkSpot> {
        let k = self.free_kerb_near(pos, 60.0).or_else(|| self.free_illegal_slots_near(pos, 60.0, 1).into_iter().next())?;
        Some(self.kerb_spot(k))
    }

    /// Roads changed: kerb slots on streets that are gone or reshaped are
    /// re-found near where the car stands.
    pub(in crate::world) fn refresh_kerbs(&mut self) {
        self.refresh_no_kerb();
        // [r44-tidy] A load: these are the roads the cars were parked on. A
        // car left at a full street's edge stays there, as in play.
        if self.loads_as_saved() {
            self.vehicles.reindex_kerbs();
            return;
        }
        self.remap_kerb_slots();
        let moved: Vec<(VehicleId, Vec2)> = self
            .vehicles
            .cars
            .iter()
            .filter_map(|(id, c)| c.spot().filter(|s| s.kind.on_street()).map(|s| (id, *s)))
            .filter(|(_, s)| !self.street_spot_valid(s))
            .map(|(id, s)| (id, s.pos))
            .collect();
        for (vid, pos) in moved {
            self.park_stranded(vid, pos);
        }
        self.vehicles.reindex_kerbs();
        self.recount_malls(false);
    }

    /// [r2-traffic] Roads rebuilt renumber their pieces: a car whose kerb
    /// slot is still there, under another id or number, keeps it (found by
    /// where it stands); then the kerb index is rebuilt. Done before any
    /// car is re-parked: with the stale ids the index marked slots taken on
    /// whichever streets now had those numbers, and cars were moved, slot
    /// free by slot, onto the empty kerbs of a road just built (K41).
    pub(in crate::world) fn remap_kerb_slots(&mut self) {
        let stale: Vec<(VehicleId, ParkSpot)> = self.vehicles.cars.iter().filter_map(|(id, c)| c.spot().filter(|s| s.kind.on_street() && s.slot != u16::MAX).map(|s| (id, *s))).filter(|(_, s)| !self.street_spot_valid(s)).collect();
        for (vid, s) in stale {
            if let Some((seg, side, slot)) = self.slot_at(s.pos) {
                if let Some(CarPlace::Parked(sp)) = self.vehicles.cars.get_mut(vid).map(|c| &mut c.place) {
                    (sp.segment, sp.side, sp.slot) = (Some(seg), side, slot);
                }
            }
        }
        self.vehicles.reindex_kerbs();
    }

    /// [r2-traffic] The kerb slot whose place is `p` (within a metre).
    fn slot_at(&self, p: Vec2) -> Option<(SegmentId, u8, u16)> {
        let segs: Vec<SegmentId> = self.roads.segments_in_box(p - Vec2::splat(12.0), p + Vec2::splat(12.0)).collect();
        for sid in segs {
            let count = self.slot_count(sid);
            if count == 0 {
                continue;
            }
            let (a, b) = self.roads.segment_points(sid);
            let len = a.distance(b).max(0.01);
            let d = (b - a) / len;
            let along = (p - a).dot(d);
            for side in 0..2u8 {
                if !self.kerb_sides(sid)[side as usize] {
                    continue;
                }
                let at = if side == 0 { along } else { len - along };
                let k = ((at - KERB_MARGIN) / KERB_PITCH - 0.5).round();
                if k < 0.0 || k >= count as f32 {
                    continue;
                }
                let slot = k as u16;
                if self.slot_pose(sid, side, slot).0.distance(p) < 1.0 {
                    return Some((sid, side, slot));
                }
            }
        }
        None
    }

    /// Does a car on the street still stand where its slot is?
    pub(in crate::world) fn street_spot_valid(&self, s: &ParkSpot) -> bool {
        // [parking] Slot-less spots (saves from before every street car had
        // a slot of its own) are re-found too.
        let Some(seg) = s.segment.filter(|seg| self.kerb_physical(*seg)) else { return false };
        if !self.kerb_sides(seg)[s.side.min(1) as usize] {
            return false;
        }
        // [r11-parking] A squeeze place (a corner, or along a short street)
        // is a place of its own too; either kind only while it is clear of
        // the ways meeting the street (an older save's cars in slots that
        // ran into the next street's lanes move on load).
        let pose = if s.slot >= SQUEEZE_SLOT && s.slot != u16::MAX {
            let k = s.slot - SQUEEZE_SLOT;
            (k < self.squeeze_count(seg)).then(|| self.squeeze_pose(seg, s.side, k))
        } else {
            (s.slot < self.slot_count(seg)).then(|| self.slot_pose(seg, s.side, s.slot))
        };
        pose.is_some_and(|(p, h)| p.distance(s.pos) < 1.0 && self.kerb_clear(seg, p, h))
    }
}
