//! [r42-transit] Bus lanes: the curb lane of a street, each way that has two
//! lanes or more, painted for the buses. The player gives one to a street as
//! drawn (`World::set_bus_lane`) or to every street a bus line drives
//! (`set_line_bus_lanes`); which ways have one is `World::bus_lanes`, put on
//! the lanes after every rebuild (`apply_bus_lanes`, `Lane::bus`).
//!
//! Buses and lights and sirens drive it; everyone else drives in the lanes
//! beside it and moves over only to turn right or stop at the curb
//! (`traffic/routing.rs`, `traffic/lane_change.rs`). Streets that wide have no
//! legal curb parking, but a driver who finds nowhere else leaves the car at
//! the curb all the same (`ParkKind::Overflow`), partly in the bus lane, and
//! the buses drive through it (todo.md: tow cars parked in a bus lane).

use super::*;
use crate::roads::SegmentId;
use std::collections::BTreeSet;

/// What marking a meter of bus lane costs (red surfacing, a solid line, signs).
pub const BUS_LANE_COST_PER_M: f32 = 9.0;

/// Why a street takes no bus lane.
const NO_ROOM: &str = "no room for a bus lane: it takes the curb lane, so the street needs two lanes or more in one direction";

/// [r42-transit] A street's bus lane for the road card and the remote API.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BusLaneInfo {
    pub way: u64,
    pub on: bool,
    /// Meters of curb lane it has or would have (both ways counted).
    pub meters: f32,
    pub cost: f32,
    /// Bus lines that drive the street.
    pub lines: Vec<String>,
}

impl World {
    /// The meters of curb lane a bus lane takes on piece `sid` (each
    /// direction with two lanes or more), 0 where it cannot have one.
    fn bus_lane_meters(&self, sid: SegmentId) -> f32 {
        let Some(s) = self.roads.try_segment(sid).filter(|s| s.alive && s.is_street() && !s.is_highway() && !s.ramp && !s.ring && !s.tunnel && !s.is_track()) else { return 0.0 };
        let (a, b) = self.roads.segment_points(sid);
        a.distance(b) * ((s.lanes_fwd >= 2) as u8 + (s.lanes_bwd >= 2) as u8) as f32
    }

    /// Way `way`'s meters of bus lane, had or possible.
    fn way_bus_lane_meters(&self, way: u64) -> f32 {
        self.roads.alive_segments().filter(|(_, s)| s.way == Some(way)).map(|(sid, _)| self.bus_lane_meters(sid)).sum()
    }

    /// Has piece `sid` a bus lane?
    pub fn has_bus_lane(&self, sid: SegmentId) -> bool {
        self.roads.try_segment(sid).and_then(|s| s.way).is_some_and(|w| self.bus_lanes.contains(&w)) && self.bus_lane_meters(sid) > 0.0
    }

    /// The bus lane of the street piece `sid` is of, had or possible; None
    /// where there is no room for one.
    pub fn bus_lane_info(&self, sid: SegmentId) -> Option<BusLaneInfo> {
        let way = self.roads.try_segment(sid)?.way?;
        if self.bus_lane_meters(sid) <= 0.0 {
            return None;
        }
        let meters = self.way_bus_lane_meters(way);
        let lines = self.transit.routes.iter().filter(|(id, _)| self.line_ways(*id).contains(&way)).map(|(_, r)| r.name.clone()).collect();
        Some(BusLaneInfo { way, on: self.bus_lanes.contains(&way), meters, cost: meters * BUS_LANE_COST_PER_M, lines })
    }

    /// Give the street way `way` was drawn as a bus lane (paid from the
    /// treasury) or take it away (free). What was done, in words, or why not.
    pub fn set_bus_lane(&mut self, way: u64, on: bool) -> Result<String, String> {
        self.set_bus_lanes(&[way], on)
    }

    /// The streets bus line `route` drives, by way.
    fn line_ways(&self, route: RouteId) -> BTreeSet<u64> {
        let Some(r) = self.transit.routes.get(route) else { return BTreeSet::new() };
        let lanes = r.leg_lanes.iter().flatten().flat_map(|(lanes, ..)| lanes.iter());
        lanes
            .filter_map(|&l| match self.traffic.net.lanes.get(l as usize)?.kind {
                crate::traffic::LaneKind::Road { segment, .. } => self.roads.try_segment(segment)?.way,
                _ => None,
            })
            .collect()
    }

    /// The streets bus line `route` drives that have or could have a bus
    /// lane: (with one already, without, what the rest would cost).
    pub fn line_bus_lanes(&self, route: RouteId) -> (Vec<u64>, Vec<u64>, f32) {
        let (have, lack): (Vec<u64>, Vec<u64>) = self.line_ways(route).into_iter().filter(|&w| self.way_bus_lane_meters(w) > 0.0).partition(|w| self.bus_lanes.contains(w));
        let cost = lack.iter().map(|&w| self.way_bus_lane_meters(w)).fold(0.0, |a, m| a + m) * BUS_LANE_COST_PER_M;
        (have, lack, cost)
    }

    /// Bus lanes on every street line `route` drives that has room for one,
    /// or none on any of them.
    pub fn set_line_bus_lanes(&mut self, route: RouteId, on: bool) -> Result<String, String> {
        let (have, lack, _) = self.line_bus_lanes(route);
        if have.is_empty() && lack.is_empty() {
            return Err(format!("{NO_ROOM}; none on this line has"));
        }
        self.set_bus_lanes(if on { &lack } else { &have }, on)
    }

    fn set_bus_lanes(&mut self, ways: &[u64], on: bool) -> Result<String, String> {
        let ways: Vec<u64> = ways.iter().copied().filter(|w| self.bus_lanes.contains(w) != on).collect();
        if ways.is_empty() {
            return Err(if on { "it has a bus lane already" } else { "it has no bus lane" }.into());
        }
        let meters: f32 = ways.iter().map(|&w| self.way_bus_lane_meters(w)).sum();
        let parts = ways.iter().flat_map(|&w| self.way_parts(w)).collect::<Vec<u64>>();
        if on {
            if meters <= 0.0 {
                return Err(NO_ROOM.into());
            }
            let cost = meters * BUS_LANE_COST_PER_M;
            if self.economy.treasury < cost {
                return Err(format!("the treasury has {:.0}; {meters:.0} m of bus lane costs {cost:.0}", self.economy.treasury.max(0.0)));
            }
            self.economy.debit_item(Flow::Construction, cost, Item::Named("Bus lanes".into()));
            self.bus_lanes.extend(parts);
        } else {
            self.bus_lanes.retain(|w| !parts.contains(w));
        }
        self.apply_bus_lanes();
        // Turns the new arrows no longer allow; and everyone on the way
        // plans by the lanes as they are now at their next turn.
        self.traffic.replan_forbidden_turns();
        self.transit.refresh_legs(&self.traffic.net);
        Ok(if on { format!("{meters:.0} m of bus lane marked for {:.0}", meters * BUS_LANE_COST_PER_M) } else { format!("{meters:.0} m of bus lane given back to all traffic") })
    }

    /// Put the bus lanes on the lanes (after a rebuild, a load, a change).
    pub(crate) fn apply_bus_lanes(&mut self) {
        if self.bus_lanes.is_empty() && !self.traffic.net.has_bus_lanes {
            return;
        }
        let (roads, ways) = (&self.roads, &self.bus_lanes);
        self.traffic.net.apply_bus_lanes(|sid| roads.try_segment(sid).is_some_and(|s| !s.tunnel && !s.is_track() && s.way.is_some_and(|w| ways.contains(&w))));
    }
}

#[cfg(test)]
#[path = "bus_lanes_tests.rs"]
mod tests;
