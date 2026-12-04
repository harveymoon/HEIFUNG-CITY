//! [r22-traffic] (CL14) What a driver knows when deciding whether to take
//! the car: how long parking takes at the far end
//! (`CarStats::parking_by_cell`). [r26-traffic] The drive itself is timed
//! by its route at the roads' speeds now (`eta.rs`).

use super::*;

/// Weight of each parking in its cell's running average.
const PARKING_RATE: f32 = 0.2;
/// The cells parking costs are learned by, metres.
const PARKING_CELL: f32 = 200.0;

/// The `PARKING_CELL` cell `p` is in.
fn parking_cell(p: Vec2) -> (i32, i32) {
    ((p.x / PARKING_CELL).floor() as i32, (p.y / PARKING_CELL).floor() as i32)
}

impl World {
    /// Minutes the driver expects to lose parking at `to`: what parking
    /// has cost drivers there lately, half and half with their own memory
    /// of hunting for spaces (`own`); their own alone where nobody parked yet.
    /// [r26-traffic] Never more than `PARKING_LEARN_CAP` all told.
    pub(in crate::world) fn expected_parking(&self, to: Vec2, own: f32) -> f32 {
        let own = own.min(PARKING_LEARN_CAP);
        match self.vehicles.stats.parking_by_cell.get(&parking_cell(to)) {
            Some(&there) => 0.5 * there.min(PARKING_LEARN_CAP) + 0.5 * own,
            None => own,
        }
    }

    /// A car parked for a trip to `dest`: the minutes it cost there.
    /// [r26-traffic] Each parking counts for no more than
    /// `PARKING_LEARN_CAP` (an hours-long hunt that ended in the street is
    /// an accident, not what parking there costs); only private drives
    /// with a driver call this (`finish_park`: never a delivered car).
    pub(in crate::world) fn learn_parking(&mut self, dest: Vec2, minutes: f32) {
        let minutes = minutes.min(PARKING_LEARN_CAP);
        let e = self.vehicles.stats.parking_by_cell.entry(parking_cell(dest)).or_insert(minutes);
        *e += (minutes - *e) * PARKING_RATE;
    }
}

impl World {
    /// [r22-traffic] (CL16) How much a car is worth to this grown-up from
    /// where they live and work (0..1): a long commute out of the way of
    /// transit wants one; a home and job close together, or in a dense,
    /// well-served, car-light place (paths, transit, few spaces:
    /// `car_light_at`), hardly. The well-off keep one a little more. The
    /// same for the same home and job, every run.
    pub(in crate::world) fn car_need(&self, m: CitizenId) -> f32 {
        let Some(c) = self.citizens.get(m) else { return 0.5 };
        let Some(home) = c.home.and_then(|h| self.building_entrance(h)) else { return 0.5 };
        let light_home = self.car_light_at(home);
        let (d, light_work) = match c.work.and_then(|w| self.building_entrance(w)) {
            Some(w) => (home.distance(w), self.car_light_at(w)),
            None => (NO_JOB_TRIP, light_home),
        };
        let far = ((d - WALKABLE_COMMUTE) / (CAR_COMMUTE - WALKABLE_COMMUTE)).clamp(0.0, 1.0);
        let rich = if c.class() == crate::buildings::Tier::High { 0.15 } else { 0.0 };
        ((0.3 + 0.7 * far) * (1.0 - 0.8 * light_home) * (1.0 - 0.4 * light_work) + rich).clamp(0.0, 1.0)
    }

    /// [r22-traffic] (CL16) The home and job a car decision is made for:
    /// 0 with no home.
    pub(in crate::world) fn wheels_key(&self, m: CitizenId) -> u64 {
        self.citizens.get(m).map_or(0, |c| c.home_job_key())
    }
}

/// [r22-traffic] (CL16) A commute this short (straight-line metres) is
/// walked or ridden: no car needed for it.
const WALKABLE_COMMUTE: f32 = 600.0;
/// And this long, out of transit's way, is a drive.
const CAR_COMMUTE: f32 = 3000.0;
/// The everyday trip of a grown-up with no job, for `car_need`.
const NO_JOB_TRIP: f32 = 1500.0;
