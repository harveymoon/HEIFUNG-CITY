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
    /// [r37-traffic] (audit #18) The one profile of a vehicle: of `role`
    /// with this `body`, setting off from a space of `from` (`None`: from
    /// the street, not a parking space). `either`: the trip allows either
    /// side of the street at all (a school run's stop does not). Off-road
    /// permission is `vehicle::offroad_capable` of the role and body, never
    /// a call site's own `true` or `false`; the re-plans read the same rule
    /// off the car (`Car::offroad`).
    pub fn of(role: VehicleRole, body: crate::vehicle::BodyType, from: Option<ParkKind>, either: bool) -> VehicleProfile {
        let private = matches!(role, VehicleRole::Private | VehicleRole::Unset);
        VehicleProfile { either_side: either && private && from != Some(ParkKind::Ferry), offroad: crate::vehicle::offroad_capable(role, body) }
    }

    /// The profile of a fleet vehicle of `role` whose body does not change
    /// what it may do (an emergency unit or the military's: off-road by
    /// their role, `vehicle::offroad_by_role`), from the street.
    pub fn of_role(role: VehicleRole) -> VehicleProfile {
        VehicleProfile { either_side: false, offroad: crate::vehicle::offroad_by_role(role) }
    }

    /// [r37-traffic] (audit #19) The profile as part of a kept ETA's key
    /// (`EtaKey`): two profiles that may plan different routes never share
    /// a time.
    pub fn key(self) -> u8 {
        self.either_side as u8 | (self.offroad as u8) << 1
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
        if req.profile.either_side && self.traffic.net.route_metres(&route.0, route.1, route.2, 0.0) > fpt.distance(tpt) * DETOUR + DETOUR_SLACK {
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
        let p = |r, k| VehicleProfile::of(r, crate::vehicle::BodyType::Sedan, k, true).either_side;
        assert!(p(VehicleRole::Private, Some(ParkKind::Kerb)));
        assert!(!p(VehicleRole::Private, Some(ParkKind::Ferry)), "off a ferry: its own way out");
        assert!(!p(VehicleRole::Taxi, None), "a cab pulls out off the near lane");
        assert!(!VehicleProfile::of(VehicleRole::Private, crate::vehicle::BodyType::Sedan, Some(ParkKind::Kerb), false).either_side, "the trip rules it out");
    }

    /// The near-lane plan is the route a vehicle with no choice of sides
    /// drives (the near lane's own route): the cab's ETA timed the far side
    /// before.
    #[test]
    fn a_plan_without_sides_is_the_near_lane_route() {
        let mut w = crate::world::test_util::TestCity::flat().quiet().build();
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1);
        w.tick(&mut crate::mind::IdleMind);
        let (a, b) = (Vec2::new(200.0, 6.0), Vec2::new(80.0, 6.0));
        let (fseg, _, fpt) = w.roads.nearest_street(a).unwrap();
        let (tseg, _, tpt) = w.roads.nearest_street(b).unwrap();
        let cab = VehicleProfile::of(VehicleRole::Taxi, crate::vehicle::BodyType::Sedan, None, true);
        assert_eq!(w.plan_route(RouteRequest { from: (fseg, fpt), to: (tseg, tpt), profile: cab }), w.traffic.net.find_route(fseg, fpt, tseg, tpt).or_else(|| w.route_off_any_lane(fseg, fpt, tseg, tpt, false)));
        let car = VehicleProfile::of(VehicleRole::Private, crate::vehicle::BodyType::Sedan, Some(ParkKind::Kerb), true);
        let either = w.plan_route(RouteRequest { from: (fseg, fpt), to: (tseg, tpt), profile: car }).expect("a route");
        assert!(w.traffic.net.route_metres(&either.0, either.1, either.2, 0.0) <= 2.0 * a.distance(b) + 160.0, "a private car takes the far side rather than round the block");
    }

    /// [r37-traffic] (audit #18) Who may drive the tracks is one rule of
    /// the role and the body, the same at spawn (`VehicleProfile`) as on
    /// every re-plan (`Car::offroad`): an SUV cab, a tow truck and every
    /// emergency or military vehicle may; a sedan cab, a bus or a semi may
    /// not, and a siren does not change that.
    #[test]
    fn offroad_permission_is_the_role_and_the_body() {
        use crate::vehicle::BodyType as B;
        let off = |r, b| VehicleProfile::of(r, b, None, false).offroad;
        assert!(off(VehicleRole::Taxi, B::Suv), "an SUV cab");
        assert!(!off(VehicleRole::Taxi, B::Sedan), "a sedan cab");
        assert!(off(VehicleRole::Tow, B::TowTruck));
        assert!(off(VehicleRole::Military, B::Curtainsider), "the military by its role");
        assert!(VehicleProfile::of_role(VehicleRole::Emergency).offroad && VehicleProfile::of_role(VehicleRole::Military).offroad);
        assert!(!VehicleProfile::of_role(VehicleRole::Taxi).offroad);
        assert!(!off(VehicleRole::Bus, B::BubbleBus) && !off(VehicleRole::Lorry, B::Semi));
        let mut w = crate::world::test_util::TestCity::flat().quiet().build();
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.tick(&mut crate::mind::IdleMind);
        let (seg, _, pt) = w.roads.nearest_street(Vec2::new(0.0, 6.0)).unwrap();
        let (lane, s0, _) = w.traffic.net.nearest_lane_on(seg, pt).unwrap();
        for (role, body, siren) in [(VehicleRole::Taxi, B::Suv, false), (VehicleRole::Taxi, B::Sedan, true), (VehicleRole::Emergency, B::Sedan, true), (VehicleRole::Lorry, B::Semi, true)] {
            let id = w.traffic.spawn_vehicle(role, Default::default(), None, vec![lane], s0, s0 + 1.0, 0);
            let c = &mut w.traffic.cars[id];
            c.model.body = body;
            c.siren = siren;
            assert_eq!(c.offroad(), off(role, body), "{role:?} {body:?} siren {siren}");
        }
    }

    /// [r37-traffic] (audit #19) A kept ETA is for the profile it was timed
    /// for: a private car's either-side time between two cells is not the
    /// time a cab (near lane only) is given for the same two cells.
    #[test]
    fn a_kept_eta_is_per_profile() {
        let mut w = crate::world::test_util::TestCity::flat().quiet().build();
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1);
        w.tick(&mut crate::mind::IdleMind);
        let (a, b) = (Vec2::new(200.0, 6.0), Vec2::new(80.0, 6.0));
        let (fseg, _, fpt) = w.roads.nearest_street(a).unwrap();
        let (tseg, _, tpt) = w.roads.nearest_street(b).unwrap();
        let car = VehicleProfile::of(VehicleRole::Private, crate::vehicle::BodyType::Sedan, Some(ParkKind::Kerb), true);
        let cab = VehicleProfile::of_role(VehicleRole::Taxi);
        assert_ne!(car.key(), cab.key());
        let mut fresh = Vec::new();
        let by_car = w.drive_eta_secs((fseg, fpt), (tseg, tpt), car, &mut fresh).expect("a time");
        w.keep_etas(fresh);
        let by_cab = w.drive_eta_secs((fseg, fpt), (tseg, tpt), cab, &mut Vec::new()).expect("a time");
        let (r, s0, s1) = w.plan_route(RouteRequest { from: (fseg, fpt), to: (tseg, tpt), profile: cab }).expect("a route");
        assert_eq!(by_cab, w.route_eta(&r, s0, s1), "the cab is timed on its own route");
        assert!(by_cab > by_car, "round the block: {by_cab} vs the car's {by_car}");
    }
}
