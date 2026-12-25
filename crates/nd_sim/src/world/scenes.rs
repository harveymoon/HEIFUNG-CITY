//! [fire-scene] Where fire engines stand at a fire, the second alarm, and
//! what the traffic is told to slow for and steer round (`Traffic::scenes`,
//! `traffic/scene.rs`).
//!
//! An engine is sent to the building's street, clear of the junctions at
//! either end (`SCENE_JUNCTION_CLEAR`), up whichever side is quicker, and
//! once there pulls in to the curb on the building's side: its body flush with
//! the edge of the road, nose the way it came, so the crew climbs out on the
//! sidewalk side and never stands in a traffic lane. [r45-crew] Cars park there
//! too: it takes the nearest stretch without any, and where the row is full, one
//! with few of them, which are moved to other places (`engine_place`); nobody
//! parks there while it stands (`clear_of_scenes`). A fire
//! still burning hard (`SECOND_ALARM`) once the first engine is on its way
//! sounds a second alarm: the nearest other free engine comes too, with its
//! own crew and hose line, pulls in `SECOND_ENGINE_GAP` behind the first,
//! and the two knock the fire down twice as fast. Passing traffic slows to a
//! crawl past an engine at work and eases out round it.

use super::*;
use crate::services::*;
use crate::traffic::SceneZone;
use crate::VehicleId;

/// [r45-crew] The least room between an engine and what stands at the curb before
/// and behind it, meters.
const ENGINE_ROOM: f32 = 0.6;
/// [r45-crew] How much farther along the street an engine goes rather than have a
/// parked car moved out of its way (meters a car); and rather than stand in what
/// cannot be moved (a food truck, a patrol car).
/// (Two cars off its way are 14 m: its ladder reaches 26.)
const PER_CAR: f32 = 7.0;
const PER_OTHER: f32 = 200.0;

/// [r45-crew] What stands at a curb: its middle along the street and half its
/// length, in meters; a parked car, or something else.
struct AtCurb {
    at: f32,
    half: f32,
    car: Option<VehicleId>,
}

impl AtCurb {
    /// How near to it the middle of an engine may stand.
    fn room(&self) -> f32 {
        self.half + ENGINE_HALF.0 + ENGINE_ROOM
    }

    fn in_the_way(&self, t: f32) -> bool {
        (t - self.at).abs() < self.room() - 0.01
    }
}

/// [r45-crew] Where along the curb the middle of an engine stands (all in meters
/// along the street): as near `want` as may be, from `least` to `most`, clear of
/// what stands `there` already and `SECOND_ENGINE_GAP` from the `first` engine.
fn engine_place(want: f32, least: f32, most: f32, first: Option<f32>, there: &[AtCurb]) -> f32 {
    let cost = |t: f32| {
        let in_the_way: f32 = there.iter().filter(|a| a.in_the_way(t)).map(|a| if a.car.is_some() { PER_CAR } else { PER_OTHER }).sum();
        let too_near = first.map_or(0.0, |f| (1.0 - (t - f).abs() / SECOND_ENGINE_GAP - 0.001).max(0.0));
        (t - want).abs() + in_the_way + 1000.0 * too_near
    };
    let beside = |at: f32, room: f32| [at - room, at + room];
    let places = there.iter().flat_map(|a| beside(a.at, a.room())).chain(first.into_iter().flat_map(|f| beside(f, SECOND_ENGINE_GAP)));
    let places = [want, least, most].into_iter().chain(places).map(|t| t.clamp(least, most));
    places.min_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap_or(want)
}

impl World {
    /// [fire-scene] Where an engine pulls up for a fire in building `b`:
    /// on the street its lot fronts, on the building's side (a point in
    /// that side's lanes), clear of the junctions at either end.
    pub(super) fn fire_access(&self, b: BuildingId) -> Option<(SegmentId, Vec2)> {
        let lot = self.building_lot(b)?;
        let (seg, p) = lot.car_segment.map(|s| (s, lot.car_point))?;
        let (a, e) = self.roads.segment_points(seg);
        let len = a.distance(e);
        if len < 1.0 {
            return Some((seg, p));
        }
        let d = (e - a) / len;
        let clear = SCENE_JUNCTION_CLEAR.min(len * 0.5);
        let q = a + d * (p - a).dot(d).clamp(clear, len - clear);
        let perp = Vec2::new(-d.y, d.x);
        let side = if (lot.center - q).dot(perp) >= 0.0 { 1.0 } else { -1.0 };
        Some((seg, q + perp * side * crate::roads::LANE_WIDTH * 0.5))
    }

    /// [r45-crew] What stands along the curb of `seg` on `side` (0 to the right of
    /// its way from a to b, 1 to the left), measured from `a`.
    fn at_curb(&self, seg: SegmentId, side: u8) -> Vec<AtCurb> {
        let (a, b) = self.roads.segment_points(seg);
        let d = (b - a).normalize_or_zero();
        let along = |p: Vec2| (p - a).dot(d);
        let cars = self.vehicles.cars.iter().filter_map(|(id, c)| Some((id, c.spot()?))).filter(|(_, s)| s.kind.on_street() && s.segment == Some(seg) && s.side == side);
        let mut out: Vec<AtCurb> = cars.map(|(id, s)| AtCurb { at: along(s.pos), half: super::cars::PARKED_HALF_LEN, car: Some(id) }).collect();
        // Food trucks at their pitch, and other units pulled in there.
        let trucks = self.food_trucks.trucks.values().filter_map(|t| match t.place {
            crate::food_trucks::TruckPlace::Pitch { pitch, .. } => Some((pitch.pos, 4.0)),
            _ => None,
        });
        let units = self.services.units.values().filter(|u| u.car.is_none() && u.out() && u.kind != UnitKind::FireEngine).map(|u| (u.pos, 3.5));
        let line = (self.roads.segment(seg).half_width() - 1.15) * if side == 0 { 1.0 } else { -1.0 };
        let len = a.distance(b);
        let here = |p: Vec2| ((p - a).dot(d.perp()) - line).abs() < 1.5 && (0.0..=len).contains(&along(p));
        out.extend(trucks.chain(units).filter(|(p, _)| here(*p)).map(|(p, half)| AtCurb { at: along(p), half, car: None }));
        out
    }

    /// [fire-scene] Pull fire engine `uid`, just arrived at the fire in
    /// `b`, in to the curb on the building's side, clear of the junctions;
    /// a second engine stands behind the first (or ahead, with no room).
    /// [r45-crew] Where no car is parked, as near as there is such a place; a car
    /// or two that stand in its way after all are moved (`engine_place`).
    pub(super) fn park_engine(&mut self, uid: UnitId, b: BuildingId, behind: Option<(Vec2, f32)>) {
        let Some(u) = self.services.units.get(uid) else { return };
        let (pos, heading) = (u.pos, u.heading);
        let toward = self.building_lot(b).map_or(pos, |l| l.center);
        let Some((seg, _, _)) = self.roads.nearest_street(pos) else { return };
        let s = self.roads.segment(seg);
        if !s.is_street() || s.lanes() == 0 {
            return;
        }
        let half = s.half_width();
        let (a, e) = self.roads.segment_points(seg);
        let len = a.distance(e);
        if len < 1.0 {
            return;
        }
        let d = (e - a) / len;
        // Nose the way it came along the street (up the far side, it
        // crosses over and stands nose against the flow at the building's
        // curb, as engines do).
        let ahead = if Vec2::from_angle(heading).dot(d) >= 0.0 { 1.0 } else { -1.0 };
        let clear = (SCENE_JUNCTION_CLEAR + ENGINE_HALF.0).min(len * 0.5);
        let mut t = (pos - a).dot(d);
        let first = behind.map(|(p, _)| (p - a).dot(d));
        let (mut least, mut most) = (clear, len - clear);
        if let Some(ft) = first {
            let back = ft - ahead * SECOND_ENGINE_GAP;
            t = if (least..=most).contains(&back) { back } else { ft + ahead * SECOND_ENGINE_GAP };
            // (In a short street up to the crosswalk, rather than on the first.)
            let to = |n| (crate::walk::crosswalk_setback(&self.roads, n, seg) + 2.5 + ENGINE_HALF.0).min(clear);
            (least, most) = (to(s.a), len - to(s.b));
        }
        let q = a + d * t.clamp(least, most);
        let side = if (toward - q).dot(d.perp()) >= 0.0 { 0 } else { 1 };
        let there = self.at_curb(seg, side);
        let t = engine_place(t, least, most, first, &there);
        let out = if side == 0 { d.perp() } else { -d.perp() };
        let u = &mut self.services.units[uid];
        u.pos = a + d * t + out * (half - ENGINE_HALF.1 - 0.1).max(0.0);
        u.heading = (d * ahead).to_angle();
        // The cars it cannot stand clear of go to other places, away from it.
        self.set_traffic_scenes();
        for c in there.iter().filter(|c| c.in_the_way(t)) {
            let Some((car, pos)) = c.car.and_then(|id| Some((id, self.vehicles.cars.get(id)?.spot()?.pos))) else { continue };
            self.park_stranded(car, pos);
        }
    }

    /// [fire-scene] Sound the second alarm for fire `id` when it burns hard
    /// enough and its first engine is out: the nearest other free engine
    /// comes, lights and sirens. Once a fire.
    pub(super) fn maybe_second_alarm(&mut self, id: u32) {
        let tick = self.clock.tick;
        let Some(inc) = self.services.incident(id) else { return };
        if inc.kind != IncidentKind::Fire || inc.outside || inc.afloat.is_some() || inc.second_alarm.is_some() || inc.intensity < SECOND_ALARM || !matches!(inc.stage, Stage::Dispatched | Stage::OnScene) {
            return;
        }
        let (first, at, b) = (inc.unit, inc.pos, inc.building);
        let Some(to) = self.fire_access(b) else { return };
        let out = self.units_out();
        let mut free: Vec<(f32, UnitId)> = self
            .services
            .units
            .iter()
            .filter(|(uid, u)| Some(*uid) != first && u.kind == UnitKind::FireEngine && self.unit_available(u, &out))
            .map(|(uid, u)| (u.car.and_then(|c| self.traffic.cars.get(c)).map_or(u.pos, |c| c.pos).distance(at), uid))
            .collect();
        free.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        // Sounded either way: with no engine free there is no second.
        if let Some(i) = self.services.incident_mut(id) {
            i.second_alarm = Some(tick);
        }
        for (_, uid) in free {
            if self.send_second(uid, id, to) {
                self.services.stats.second_alarms_today += 1;
                self.services.stats.second_alarms_total += 1;
                return;
            }
        }
    }

    /// [fire-scene] Engines working fire `id` now (on scene, standing).
    pub fn engines_on_scene(&self, id: u32) -> usize {
        self.services.units.values().filter(|u| u.kind == UnitKind::FireEngine && u.state == UnitState::OnScene && u.car.is_none() && u.incident == Some(id) && !u.leaving).count()
    }

    /// [fire-scene] What the traffic slows for and steers round this tick:
    /// fire engines standing at a fire.
    pub(super) fn set_traffic_scenes(&mut self) {
        let zones: Vec<SceneZone> = self
            .services
            .units
            .values()
            .filter(|u| u.kind == UnitKind::FireEngine && u.state == UnitState::OnScene && u.car.is_none())
            .map(|u| SceneZone::new(u.pos, u.heading, ENGINE_HALF.0, ENGINE_HALF.1))
            .collect();
        self.traffic.scenes = zones;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cars 6.5 m apart along the curb of a street 120 m long, but for `free`.
    fn row(free: &[usize]) -> Vec<AtCurb> {
        (0..14).filter(|k| !free.contains(k)).map(|k| AtCurb { at: 12.0 + 6.5 * (k as f32 + 0.5), half: 2.4, car: Some(VehicleId::default()) }).collect()
    }

    /// [r45-crew] An engine stands where it wants if nothing is there, in a gap
    /// it fits in if one is near, else where it has the fewest cars moved; never
    /// in what cannot be moved, nor less than its distance from the first.
    #[test]
    fn an_engine_looks_for_room_at_the_curb() {
        let place = |want: f32, first: Option<f32>, there: &[AtCurb]| engine_place(want, 23.0, 97.0, first, there);
        let in_the_way = |t: f32, there: &[AtCurb]| there.iter().filter(|c| c.in_the_way(t)).count();
        assert_eq!(place(60.0, None, &[]), 60.0);
        // One place is too short for it, two side by side will do.
        for (free, moved) in [(vec![], 2), (vec![8], 1), (vec![8, 9], 0), (vec![5, 6], 0)] {
            let there = row(&free);
            let t = place(60.0, None, &there);
            assert_eq!(in_the_way(t, &there), moved, "free {free:?}: at {t}");
            assert!((t - 60.0).abs() < 14.0, "free {free:?}: at {t}");
        }
        // Not for a gap far off.
        let there = row(&[0, 1, 2]);
        assert_eq!(in_the_way(place(70.0, None, &there), &there), 2);
        // Past a food truck, however many cars that costs.
        let mut there = row(&[7]);
        there.push(AtCurb { at: 60.0, half: 4.0, car: None });
        let t = place(60.0, None, &there);
        assert!((t - 60.0).abs() >= 9.0, "{t}");
        // Behind the first, or ahead of it with no room there; in a street too
        // short for both as far from it as it goes.
        assert_eq!(place(46.0, Some(60.0), &[]), 46.0);
        assert_eq!(place(20.0, Some(30.0), &[]), 44.0);
        assert_eq!(engine_place(30.0, 15.0, 30.0, Some(24.0), &[]), 15.0);
    }
}
