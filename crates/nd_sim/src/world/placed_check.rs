//! [r40-junction] (PT31-5) A check that nothing placed beside a street
//! stands on a street's asphalt (`RoadNetwork::asphalt_at`): footbridge
//! stairs, their columns and corner decks' columns; food trucks, their
//! queues and the person at the hatch; bike racks on the pavement; bus
//! stops. Harvey rebuilt a junction on the island and a food truck, its
//! queue, bike racks and footbridge stairs were left standing in the new
//! lanes. Used by the tests and the probes, for every save and after
//! junction edits.

use super::*;
use crate::bike_parking::RackKind;
use crate::food_trucks::TruckPlace;

impl World {
    /// The pieces that are the street `own` itself: it and the pieces
    /// running straight on from it through its nodes (a parked truck or a
    /// stop stands on its own street's curb lane, which is asphalt).
    pub fn same_street(&self, own: SegmentId, other: SegmentId) -> bool {
        if own == other {
            return true;
        }
        let (Some(a), Some(b)) = (self.roads.try_segment(own), self.roads.try_segment(other)) else { return false };
        [a.a, a.b].into_iter().filter(|&n| n == b.a || n == b.b).any(|n| self.roads.away_dir(own, n).dot(self.roads.away_dir(other, n)) < -0.94)
    }

    /// The middle and both ends of every rack on the pavement (a loop, a
    /// corner's or a bus stop's).
    fn street_rack_points(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.vehicles.bikes.racks.values().filter(|r| matches!(r.kind, RackKind::Loop | RackKind::Corner | RackKind::BusStop)).flat_map(|r| {
            let half = r.capacity as f32 * crate::bike_parking::SLOT * 0.5;
            [-1.0f32, 0.0, 1.0].map(|k| r.pos + r.along * half * k)
        })
    }

    /// Whether a rack on the pavement stands on a street's asphalt: road
    /// works only work the racks out again then (`refresh_bike_racks`
    /// costs 10-20 ms on a big city).
    pub(in crate::world) fn racks_on_asphalt(&self) -> bool {
        self.street_rack_points().any(|p| self.roads.on_asphalt(p))
    }

    /// Everything placed beside a street that stands on a street's asphalt:
    /// (what, where, the street under it).
    pub fn placed_on_asphalt(&self) -> Vec<(&'static str, Vec2, SegmentId)> {
        let roads = &self.roads;
        let mut out = Vec::new();
        let mut check = |what: &'static str, p: Vec2, own: Option<SegmentId>| {
            if let Some(s) = roads.asphalt_at(p, 0.0, |s| own.is_some_and(|o| self.same_street(o, s))) {
                out.push((what, p, s));
            }
        };
        for f in &self.walk.footbridges {
            for i in 0..2 {
                let st = &f.stairs[i];
                if !f.joined[i] {
                    check("footbridge end", f.top[i], None);
                }
                for &(p, _) in &st.path {
                    check("footbridge stairs", p, None);
                }
                match st.kind {
                    crate::walk::StairKind::Spiral => check("footbridge column", st.centre, None),
                    crate::walk::StairKind::Straight => {
                        let along = (f.foot[i] - f.top[i]).normalize_or_zero();
                        check("footbridge column", f.top[i] + along * 0.6, None);
                    }
                    _ => {}
                }
            }
        }
        for &[p0, p1] in &self.walk.footbridge_links {
            check("footbridge column", (p0 + p1) * 0.5, None);
        }
        for t in self.food_trucks.trucks.values() {
            let TruckPlace::Pitch { pitch, .. } = t.place else { continue };
            let cart = t.kind.cart();
            for q in [pitch.pos + pitch.fwd() * 2.5, pitch.pos, pitch.pos - pitch.fwd() * 2.5] {
                check("food truck", q, Some(pitch.segment));
            }
            // (A van's cook is inside; a cart's stands beside it.)
            if cart {
                check("food truck vendor", pitch.vendor_spot(cart), None);
            }
            for k in 0..crate::food_trucks::QUEUE_MAX {
                check("food truck queue", pitch.queue_spot(k, cart), None);
            }
        }
        for p in self.street_rack_points() {
            check("bike rack", p, None);
        }
        for r in self.transit.routes.values() {
            for s in &r.stops {
                check("bus stop", s.pos, Some(s.segment));
            }
        }
        out
    }
}
