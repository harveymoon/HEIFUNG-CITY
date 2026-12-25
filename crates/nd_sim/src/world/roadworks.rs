//! [events] Road wear and maintenance (`crate::road_wear`): the traffic
//! over each street piece is sampled every few minutes; at midnight every
//! piece wears by age and that traffic, and the crews resurface what they
//! can out of the day's allowance, in the order the council keeps (dear
//! land first). The lanes then carry each piece's roughness for the
//! traffic model. No random numbers.

use super::*;
use crate::road_wear::{self, lane_metres, priority, repair_cost, roughness, wears, MaintenanceDay, AGE_WEAR, BRIDGE_WEAR, REPAIR_AT, TRAFFIC_WEAR};
use crate::traffic::LaneKind;

/// A worn piece in the crews' queue.
#[derive(Clone, Debug)]
pub struct RepairJob {
    pub segment: SegmentId,
    pub wear: f32,
    pub land_value: f32,
    pub priority: f32,
    pub cost: f32,
}

impl World {
    /// Count the vehicles on each street piece now (lorries and buses as
    /// `HEAVY` cars): the traffic that wears it.
    pub(super) fn sample_road_load(&mut self) {
        self.road_wear.remap(&self.roads);
        let n = self.road_wear.load.len();
        for car in self.traffic.cars.values() {
            if car.in_stunt() || car.out_of_sight() {
                continue;
            }
            let Some(&lane) = car.route.get(car.idx) else { continue };
            let Some(l) = self.traffic.net.lanes.get(lane as usize) else { continue };
            if let LaneKind::Road { segment, .. } = l.kind {
                let i = segment.0 as usize;
                if i < n {
                    self.road_wear.load[i] += road_wear::vehicle_load(car.cargo.as_ref(), car.bus.is_some());
                }
            }
        }
    }

    /// The crews' queue as it stands: every piece worn past `REPAIR_AT`,
    /// first in line first.
    pub fn repair_queue(&self) -> Vec<RepairJob> {
        let mut jobs: Vec<RepairJob> = (0..self.roads.segments.len())
            .filter(|&i| wears(&self.roads, i) && self.road_wear.wear_of(i) >= REPAIR_AT)
            .map(|i| {
                let wear = self.road_wear.wear_of(i);
                let mid = self.road_wear.mids.get(i).copied().unwrap_or_default();
                let lv = self.land_value.at(mid);
                RepairJob { segment: SegmentId(i as u32), wear, land_value: lv, priority: priority(wear, lv), cost: repair_cost(lane_metres(&self.roads, i), wear) }
            })
            .collect();
        jobs.sort_by(|a, b| b.priority.total_cmp(&a.priority).then(a.segment.0.cmp(&b.segment.0)));
        jobs
    }

    /// Midnight: every piece wears a day (age, the day's traffic, bridges
    /// more), then the crews work down the queue until the day's allowance
    /// is spent; the cost is booked as road maintenance.
    pub(super) fn daily_roads(&mut self) {
        self.road_wear.remap(&self.roads);
        let load = std::mem::take(&mut self.road_wear.load);
        self.wear_a_day(&load);
        self.road_wear.load = vec![0.0; load.len()];
        self.road_wear.last_load = load;
        let day = self.crews_work_a_day();
        if day.spent > 0.0 {
            self.economy.debit(Flow::RoadMaintenance, day.spent);
        }
        self.road_wear.days.push(day);
        if self.road_wear.days.len() > 30 {
            self.road_wear.days.remove(0);
        }
        self.road_wear.version += 1;
        self.apply_road_wear();
    }

    /// Dev and remote: age every street `days` days at yesterday's traffic,
    /// with the crews working each night at the funding level (`crews`) or
    /// not; nothing is charged or put in the daily record (the repaired
    /// total counts it). To see in minutes what the budget does over
    /// months.
    pub fn age_roads(&mut self, days: u32, crews: bool) {
        self.road_wear.remap(&self.roads);
        let load = if self.road_wear.last_load.len() == self.roads.segments.len() { self.road_wear.last_load.clone() } else { self.road_wear.load.clone() };
        for _ in 0..days.min(3650) {
            self.wear_a_day(&load);
            if crews {
                self.crews_work_a_day();
            }
        }
        self.road_wear.version += 1;
        self.apply_road_wear();
    }

    /// Every piece wears a day: age, `load` (vehicle samples per piece),
    /// bridges more.
    fn wear_a_day(&mut self, load: &[f32]) {
        let n = self.roads.segments.len();
        for i in 0..n {
            if !wears(&self.roads, i) {
                continue;
            }
            // Traffic per lane per 100 m: a two-lane road carrying the same
            // cars as a one-lane one wears each lane half as much, and a
            // long piece holds more cars at once without more passing.
            let per_100m = (lane_metres(&self.roads, i) / 100.0).max(0.05);
            let traffic = load.get(i).copied().unwrap_or(0.0) / per_100m;
            let mut d = AGE_WEAR + TRAFFIC_WEAR * traffic;
            if self.roads.segments[i].bridge {
                d *= BRIDGE_WEAR;
            }
            self.road_wear.wear[i] = (self.road_wear.wear[i] + d).min(1.0);
        }
    }

    /// The crews work down the queue until the day's allowance is spent:
    /// what they did.
    fn crews_work_a_day(&mut self) -> MaintenanceDay {
        let allowance = self.road_wear.allowance(&self.roads);
        let mut left = allowance;
        let mut day = MaintenanceDay { day: self.clock.day(), allowance, ..Default::default() };
        let mut lv_sum = 0.0;
        let mut worked = 0u32;
        let queue = self.repair_queue();
        for job in &queue {
            if job.cost > left {
                // The queue is the queue: the crews do not skip ahead to a
                // cheaper job, they patch what the money left covers and
                // carry on there tomorrow.
                let i = job.segment.0 as usize;
                let per_wear = lane_metres(&self.roads, i) * road_wear::REPAIR_COST;
                if per_wear > 0.0 && left > 0.0 {
                    self.road_wear.wear[i] = (self.road_wear.wear[i] - left / per_wear).max(0.0);
                    left = 0.0;
                    lv_sum += job.land_value;
                    worked += 1;
                }
                break;
            }
            left -= job.cost;
            let i = job.segment.0 as usize;
            self.road_wear.wear[i] = 0.0;
            day.repaired += 1;
            day.repaired_lane_m += lane_metres(&self.roads, i);
            lv_sum += job.land_value;
            worked += 1;
        }
        day.spent = allowance - left;
        day.waiting = (queue.len() as u32).saturating_sub(day.repaired);
        if worked > 0 {
            day.repaired_land_value = lv_sum / worked as f32;
        }
        self.road_wear.repaired_total += day.repaired;
        day
    }

    /// Give every lane its piece's roughness (after a rebuild, a load and
    /// each night).
    pub(crate) fn apply_road_wear(&mut self) {
        self.road_wear.remap(&self.roads);
        let wear = &self.road_wear;
        // [r34-offroad] A gravel road or dirt track rides rough whatever its
        // wear (and a dirt track rougher in the mud).
        let tracks = !self.way_surfaces.is_empty();
        for k in 0..self.traffic.net.lanes.len() {
            let rough = match self.traffic.net.lanes[k].kind {
                LaneKind::Road { segment, .. } => {
                    let worn = roughness(wear.wear_of(segment.0 as usize));
                    if tracks && self.traffic.net.lanes[k].track { self.roads.try_segment(segment).map_or(worn, |s| worn.max(self.track_rough(s))) } else { worn }
                }
                LaneKind::Connector { .. } => 0.0,
            };
            self.traffic.net.lanes[k].rough = rough;
        }
        self.apply_lane_climbs();
    }

    /// [r4-hillside] Each road lane's climb (`Lane::climb`) from the road's
    /// heights: the mean grade of its piece, steepest third first (a street
    /// eased over a crest climbs harder at one end than on average).
    pub(crate) fn apply_lane_climbs(&mut self) {
        let relief = self.relief;
        for k in 0..self.traffic.net.lanes.len() {
            let climb = match self.traffic.net.lanes[k].kind {
                LaneKind::Road { segment, forward, .. } if relief && self.roads.try_segment(segment).is_some() => {
                    let (a, b) = self.roads.segment_points(segment);
                    let len = a.distance(b);
                    if len < 1.0 {
                        0.0
                    } else {
                        let z = |t: f32| self.road_height(segment, t);
                        // The steepest third of the piece, along the lane.
                        let g = [(0.0, 1.0 / 3.0), (1.0 / 3.0, 2.0 / 3.0), (2.0 / 3.0, 1.0)].iter().map(|&(t0, t1)| (z(t1) - z(t0)) / (len / 3.0)).map(|g| if forward { g } else { -g }).fold(f32::NEG_INFINITY, f32::max);
                        let mean = (z(1.0) - z(0.0)) / len * if forward { 1.0 } else { -1.0 };
                        // Up: the hardest third; down: the mean descent.
                        if g > 0.0 { g } else { mean }
                    }
                }
                _ => 0.0,
            };
            self.traffic.net.lanes[k].climb = climb;
        }
    }

    /// Set the road maintenance funding level (0 to `MAX_FUNDING`, 1 is
    /// what the network needs).
    pub fn set_road_funding(&mut self, funding: f32) -> f32 {
        self.road_wear.funding = funding.clamp(0.0, road_wear::MAX_FUNDING);
        self.road_wear.funding
    }

    /// Wear of the piece `seg` (0..1).
    pub fn road_wear_of(&self, seg: SegmentId) -> f32 {
        self.road_wear.wear_of(seg.0 as usize)
    }

    /// [events] Mean wear over the street pieces whose land value is in each
    /// third (cheap, middle, dear), weighted by lane-metres: who lives with
    /// the potholes.
    pub fn road_wear_by_land_value(&self) -> [(f32, f32); 3] {
        let mut acc = [(0.0f32, 0.0f32); 3];
        for i in 0..self.roads.segments.len() {
            if !wears(&self.roads, i) {
                continue;
            }
            let mid = self.road_wear.mids.get(i).copied().unwrap_or_default();
            let lv = self.land_value.at(mid);
            let k = Tier::for_land_value(lv) as usize;
            let l = lane_metres(&self.roads, i);
            acc[k].0 += self.road_wear.wear_of(i) * l;
            acc[k].1 += l;
        }
        acc.map(|(w, l)| (if l > 0.0 { w / l } else { 0.0 }, l))
    }
}
