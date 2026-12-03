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

/// A car this slow (m/s) is standing in the queue, not driving.
const QUEUED: f32 = 1.0;
/// Seconds each car queued ahead takes to clear the end of the lane, by
/// what is there: a junction with signals (half the cycle red), on the
/// main road, a junction of equals, giving way, stopping first; and no
/// junction at all (a bend, the lane on).
const CLEAR_SIGNAL: f32 = 4.5;
const CLEAR_MAJOR: f32 = 2.5;
const CLEAR_OPEN: f32 = 4.0;
const CLEAR_GIVE_WAY: f32 = 5.5;
const CLEAR_STOP: f32 = 7.0;
const CLEAR_PLAIN: f32 = 2.0;

impl Traffic {
    /// [r26-traffic] The speed a driver can expect along `lane` now, m/s:
    /// its free flow (`FREE_FLOW_SHARE` of the limit) where it is empty;
    /// with cars moving on it, the mean of their speeds weighed by how
    /// full of them the lane is (one car at the far end of a long lane
    /// slows it very little; a lane full of crawling cars is a crawl).
    /// The cars standing in a queue are counted by `lane_queue_secs`.
    pub fn lane_speed_now(&self, lane: LaneId) -> f32 {
        let Some(l) = self.net.lanes.get(lane as usize) else { return ROAD_SPEED };
        let limit = (0.5 * (l.speed_limit + l.limit_end)).max(CONNECTOR_SPEED * 0.5);
        let free = limit * FREE_FLOW_SHARE;
        let (mut n, mut v) = (0u32, 0.0f32);
        for &id in &l.cars {
            let Some(c) = self.cars.get(id) else { continue };
            if c.entering || c.bay || c.v < QUEUED {
                continue;
            }
            n += 1;
            v += c.v;
        }
        if n == 0 {
            return free;
        }
        let mean = (v / n as f32).min(free);
        let full = (n as f32 * CAR_ROOM / l.length.max(CAR_ROOM)).min(1.0);
        (free * (1.0 - full) + mean * full).max(limit * MIN_SHARE)
    }

    /// [r26-traffic] Seconds the queue on `lane` beyond `s` adds: each car
    /// standing in it takes its turn through the end of the lane (a
    /// signal's cycle, giving way at a side road), as a driver joining the
    /// back of the queue waits for every one of them. On Harvey's DC2 more
    /// than half the private cars on the road stood in such queues (behind
    /// another car 61%, giving way 19%, the lane beyond full 13%), so a
    /// lane read at its moving cars' speed alone timed drives at a third
    /// of what they took.
    pub fn lane_queue_secs(&self, lane: LaneId, s: f32) -> f32 {
        let Some(l) = self.net.lanes.get(lane as usize) else { return 0.0 };
        let queued = l.cars.iter().filter_map(|&id| self.cars.get(id)).filter(|c| !c.entering && !c.bay && c.v < QUEUED && c.s >= s).count();
        if queued == 0 {
            return 0.0;
        }
        let clear = if !self.net.ends_at_junction(lane) {
            CLEAR_PLAIN
        } else if self.net.node_intersection.get(l.end_node.0 as usize).and_then(|&i| self.net.intersections.get(i)).is_some_and(|i| i.signalized) {
            CLEAR_SIGNAL
        } else {
            match self.net.control_of(l) {
                Control::Major => CLEAR_MAJOR,
                Control::Open => CLEAR_OPEN,
                Control::GiveWay => CLEAR_GIVE_WAY,
                Control::Stop => CLEAR_STOP,
            }
        };
        queued as f32 * clear
    }

    /// [r26-traffic] Seconds to drive `route` from `s0` along its first
    /// lane to `s1` along its last, at the roads' speeds now
    /// (`lane_speed_now`), through the queues standing on it now
    /// (`lane_queue_secs`), with the junction waits a route search counts.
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
            // The queue at the lane's end is waited through only when the
            // route goes on past it.
            if k < last {
                secs += self.lane_queue_secs(l, from);
            }
            if k > 0 {
                secs += net.junction_cost(&net.lanes[route[k - 1] as usize], l) / ROAD_SPEED;
            }
        }
        secs
    }
}
