//! [r26-traffic] (PT31-23) A navigation ETA: the time to drive a route as
//! the roads are right now. Each lane at the speed the cars on it make
//! now (free flow when it is empty), plus the waits the route search
//! expects at each junction (a signal, giving way, a left turn across).
//! Harvey: "at the time they choose to go somewhere the path is picked and
//! the route can look at the current speed on each length and calculate
//! an estimated time at that current road conditions".

use super::*;

/// Drivers on an empty lane keep a little under its limit on average
/// (pulling away, easing into bends and junctions).
const FREE_FLOW_SHARE: f32 = 0.85;
/// The room one car takes on a lane in a queue, metres: a lane this many
/// metres a car is full, and reads at its cars' speed alone.
const CAR_ROOM: f32 = 7.0;
/// However jammed, a lane is read at no less than this share of its limit
/// (a queue standing at a red is moving again within the cycle).
const MIN_SHARE: f32 = 0.08;
/// Seconds a lane change takes.
const CHANGE_SECONDS: f32 = 3.0;

impl Traffic {
    /// [r26-traffic] The speed a driver can expect along `lane` now, m/s:
    /// its free flow (`FREE_FLOW_SHARE` of the limit) where it is empty;
    /// with cars on it, the mean of their speeds weighed by how full the
    /// lane is (one car standing at the far end of a long lane slows the
    /// lane very little; a lane full of crawling cars is a crawl).
    pub fn lane_speed_now(&self, lane: LaneId) -> f32 {
        let Some(l) = self.net.lanes.get(lane as usize) else { return ROAD_SPEED };
        let limit = (0.5 * (l.speed_limit + l.limit_end)).max(CONNECTOR_SPEED * 0.5);
        let free = limit * FREE_FLOW_SHARE;
        let (mut n, mut v) = (0u32, 0.0f32);
        for &id in &l.cars {
            let Some(c) = self.cars.get(id) else { continue };
            if c.entering || c.bay {
                continue;
            }
            n += 1;
            v += c.v.max(0.0);
        }
        if n == 0 {
            return free;
        }
        let mean = (v / n as f32).min(free);
        let full = (n as f32 * CAR_ROOM / l.length.max(CAR_ROOM)).min(1.0);
        (free * (1.0 - full) + mean * full).max(limit * MIN_SHARE)
    }

    /// [r26-traffic] Seconds to drive `route` from `s0` along its first
    /// lane to `s1` along its last, at the roads' speeds now
    /// (`lane_speed_now`), with the junction waits a route search counts.
    pub fn route_eta_seconds(&self, route: &[LaneId], s0: f32, s1: f32) -> f32 {
        let net = &self.net;
        let last = route.len().saturating_sub(1);
        let mut secs = 0.0;
        for (k, &l) in route.iter().enumerate() {
            let Some(lane) = net.lanes.get(l as usize) else { continue };
            if k > 0 && net.lanes[route[k - 1] as usize].is_beside(l) {
                secs += CHANGE_SECONDS;
                continue;
            }
            let from = if k == 0 { s0 } else { 0.0 };
            let to = if k == last { s1.min(lane.length) } else { lane.length };
            secs += (to - from).max(0.0) / self.lane_speed_now(l);
            if k > 0 {
                secs += net.junction_cost(&net.lanes[route[k - 1] as usize], l) / ROAD_SPEED;
            }
        }
        secs
    }
}
