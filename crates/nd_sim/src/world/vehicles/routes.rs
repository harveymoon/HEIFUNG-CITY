//! [r33-traffic] (refactor Step 8.3, #17) One way to plan a drive: the
//! route a vehicle setting off takes and the route its driver's ETA timed
//! are the same route, from the same `World::plan_route`.
//!
//! A drive is a `RouteRequest`: from a point beside a street to a point
//! beside another, for a vehicle whose `VehicleProfile` (from its role, and
//! where it sets off from) says what it may do on the way. Before this the
//! ETA searched the near lane and looked at the far side of the street only
//! for a detour, while the car at the wheel always compared both sides; a
//! cab's ETA looked at both sides and the cab drove off the near lane.

use super::*;
use crate::roads::SegmentId;
use crate::traffic::LaneId;
use crate::vehicle::{ParkKind, VehicleRole};

/// A near-lane route longer than this times the crow distance, and
/// `DETOUR_SLACK` metres on, is checked against both sides of the street.
const DETOUR: f32 = 1.6;
const DETOUR_SLACK: f32 = 150.0;

/// What a vehicle may do when its drive is planned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::world) struct VehicleProfile {
    /// Pull out across a quiet two-way street and stop on either side at
    /// the far end (`route_either_side_from`): a private car from a kerb or a
    /// drive, not one rolling off a ferry's deck (it has its own way out).
    pub either_side: bool,
    /// [r34-offroad] May drive the gravel roads and dirt tracks
    /// (`vehicle::offroad_capable`): a pickup, an SUV, a 4x4.
    pub offroad: bool,
}

impl VehicleProfile {
    /// The profile of a vehicle of `role` setting off from a space of
    /// `from` (`None`: from the street, not a parking space). `either`: the
    /// trip allows it at all (a school run's stop does not).
    pub fn of(role: VehicleRole, from: Option<ParkKind>, either: bool) -> VehicleProfile {
        let private = matches!(role, VehicleRole::Private | VehicleRole::Unset);
        VehicleProfile { either_side: either && private && from != Some(ParkKind::Ferry), offroad: matches!(role, VehicleRole::Emergency | VehicleRole::Military) }
    }

    /// [r34-offroad] The profile of a vehicle with this body: off-road
    /// capable or not (`vehicle::offroad_capable`).
    pub fn with_body(self, role: VehicleRole, body: crate::vehicle::BodyType) -> VehicleProfile {
        VehicleProfile { offroad: crate::vehicle::offroad_capable(role, body), ..self }
    }
}

/// A drive to plan: from a point beside street `from.0` to one beside
/// `to.0`.
#[derive(Clone, Copy, Debug)]
pub(in crate::world) struct RouteRequest {
    pub from: (SegmentId, Vec2),
    pub to: (SegmentId, Vec2),
    pub profile: VehicleProfile,
}

impl World {
    /// The route for `req`: from the nearest lane (or any lane of the
    /// street when that one finds none); where the profile allows either
    /// side and that route goes the long way round (a loop round the block
    /// to turn, a far side it cannot reach), the shortest of both sides at
    /// each end. `None`: no route.
    pub(in crate::world) fn plan_route(&self, req: RouteRequest) -> Option<(Vec<LaneId>, f32, f32)> {
        let ((fseg, fpt), (tseg, tpt)) = (req.from, req.to);
        // [r34-offroad] An off-road vehicle may take the tracks.
        let near = crate::prof!("plan_route_near", self.traffic.net.find_route_for(fseg, fpt, tseg, tpt, req.profile.offroad));
        let route = match &near {
            Some(r) => r.clone(),
            None => crate::prof!("plan_route_any", self.route_off_any_lane(fseg, fpt, tseg, tpt, req.profile.offroad))?,
        };
        if req.profile.either_side && self.route_length(&route.0, route.1, route.2) > fpt.distance(tpt) * DETOUR + DETOUR_SLACK {
            // [r32-ids] The near-lane search is kept for the either-side
            // planning, which tries that same pair first.
            if let Some(best) = crate::prof!("plan_route_either", self.route_either_side_from(fseg, fpt, tseg, tpt, Some(&near))) {
                return Some(best);
            }
        }
        Some(route)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r33-traffic] (Step 8.3, #17) Who may use either side of the street
    /// comes from the role and the space: a cab or a car off a ferry's deck
    /// plans (and so is timed) off the near lane, as it drives.
    #[test]
    fn the_profile_comes_from_the_role_and_the_space() {
        let p = |r, k| VehicleProfile::of(r, k, true).either_side;
        assert!(p(VehicleRole::Private, Some(ParkKind::Kerb)));
        assert!(!p(VehicleRole::Private, Some(ParkKind::Ferry)), "off a ferry: its own way out");
        assert!(!p(VehicleRole::Taxi, None), "a cab pulls out off the near lane");
        assert!(!VehicleProfile::of(VehicleRole::Private, Some(ParkKind::Kerb), false).either_side, "the trip rules it out");
    }

    /// The near-lane plan is the route a vehicle with no choice of sides
    /// drives (`route_any_lane`): the cab's ETA timed the far side before.
    #[test]
    fn a_plan_without_sides_is_the_near_lane_route() {
        let mut w = crate::world::test_util::TestCity::flat().quiet().build();
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1);
        w.tick(&mut crate::mind::IdleMind);
        let (a, b) = (Vec2::new(200.0, 6.0), Vec2::new(80.0, 6.0));
        let (fseg, _, fpt) = w.roads.nearest_street(a).unwrap();
        let (tseg, _, tpt) = w.roads.nearest_street(b).unwrap();
        let cab = VehicleProfile::of(VehicleRole::Taxi, None, true);
        assert_eq!(w.plan_route(RouteRequest { from: (fseg, fpt), to: (tseg, tpt), profile: cab }), w.route_any_lane(fseg, fpt, tseg, tpt));
        let car = VehicleProfile::of(VehicleRole::Private, Some(ParkKind::Kerb), true);
        let either = w.plan_route(RouteRequest { from: (fseg, fpt), to: (tseg, tpt), profile: car }).expect("a route");
        assert!(w.route_length(&either.0, either.1, either.2) <= 2.0 * a.distance(b) + 160.0, "a private car takes the far side rather than round the block");
    }
}
