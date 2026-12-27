//! The vehicles on the lanes: cars, their cargo and buses, why they wait,
//! and where one is drawn.

use super::*;

/// Freight carried by a truck between two businesses.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Cargo {
    /// The seller; a null key for goods imported from out of town.
    pub from: BuildingId,
    pub to: BuildingId,
    pub resource: Resource,
    pub amount: f32,
    /// Money the buyer owes on delivery.
    pub price: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Car {
    /// Driver for private cars; a null key for trucks.
    pub citizen: CitizenId,
    pub cargo: Option<Cargo>,
    pub route: Vec<LaneId>,
    pub idx: usize,
    pub s: f32,
    pub s_end: f32,
    pub v: f32,
    pub pos: Vec2,
    pub heading: f32,
    pub prev_pos: Vec2,
    pub prev_heading: f32,
    pub color: u8,
    /// Seconds since the route was last planned; a very long one is
    /// replanned from where the car stands (never removed).
    #[serde(default)]
    pub age: f32,
    /// A bus on a line.
    #[serde(default)]
    pub bus: Option<Bus>,
    /// Seconds left standing still (a bus at a stop).
    #[serde(default)]
    pub hold: f32,
    /// Sideways offset (metres, + to the right) from the lane centre while
    /// drifting into a new lane; decays to zero.
    #[serde(default)]
    pub lateral: f32,
    /// Seconds the car has stood still without a reason of its own (a bus
    /// dwelling at a stop is not counted).
    #[serde(default)]
    pub stalled: f32,
    /// What held the car back on the last physics step.
    #[serde(default)]
    pub wait: Wait,
    /// Why it is held up, in plain terms: recorded with `wait` where the
    /// step decides it (`traffic/why.rs` reads it). Not saved: worked out
    /// again on load (`Traffic::refresh_reasons`).
    #[serde(skip)]
    pub reason: StopReason,
    /// Seconds before the car may change lanes by choice or replan again.
    #[serde(default)]
    pub cooldown: f32,
    /// Waiting at the kerb for a gap to pull out into its first lane; not
    /// yet in the lane's list, so nobody queues behind it.
    #[serde(default)]
    pub entering: bool,
    /// [r45-crew] Waiting (`entering`) out of sight to come out to the curb: in its
    /// garage or yard, beyond the map's edge (`Traffic::come_out`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inside: bool,
    /// The vehicle this one is waiting for (its leader, the tail of a full
    /// exit, the car it lets out of the kerb, the car covering its kerb
    /// spot), for finding wait-for cycles.
    #[serde(skip)]
    pub blocked_by: Option<CarId>,
    /// Tries at another way since it last moved (backs the next one off).
    #[serde(default)]
    pub replans: u8,
    /// [r2-traffic] Ways this car gave up on (full exits, turns it could
    /// not get into) and the traffic seconds it still remembers each, so a
    /// re-plan does not send it straight back into them (K52). Lane ids:
    /// a rebuild carries each to the same lane as built anew and forgets
    /// the ones that changed (`Traffic::carry_from`).
    #[serde(default)]
    pub avoided: Vec<(LaneId, f32)>,
    /// Squeezing past a left turner waiting at the head of a one-lane
    /// approach, on the shoulder to its right.
    #[serde(default)]
    pub passing: bool,
    /// Seconds stood waiting before the left turn ahead (reset once made).
    #[serde(default)]
    pub turn_wait: f32,
    /// Of those, seconds at the stop line yielding to oncoming traffic.
    #[serde(default)]
    pub yielded: f32,
    /// [services] An emergency vehicle with lights and sirens: it runs red
    /// lights and passes queues, and the cars ahead of it pull aside.
    #[serde(default)]
    pub siren: bool,
    /// What it looks like (body, class, wear, livery); drawing only.
    #[serde(default)]
    pub model: crate::vehicle::VehicleModel,
    /// [driving] Who is at the wheel and what has happened to the car:
    /// driver profile, crash, takeover role, stunt, weave.
    #[serde(default)]
    pub drive: DriveState,
    /// [carlife] The private car this is (`World::vehicles`), if any.
    #[serde(default)]
    pub owned: Option<crate::vehicle::VehicleId>,
    /// [r33-traffic] What it is (`VehicleRole`), as the fleet that put it
    /// on the road set it (`Traffic::spawn_vehicle`); unset for the fleets
    /// that do not yet, and in older saves (`World::vehicle_role` works it
    /// out).
    #[serde(default, skip_serializing_if = "crate::vehicle::VehicleRole::is_unset")]
    pub role: crate::vehicle::VehicleRole,
    /// [carlife] What it is doing beyond its route: looking for a space,
    /// going to be sold, a truck going back to base (`world/cars.rs`).
    #[serde(default)]
    pub errand: crate::vehicle::Errand,
    /// [tolls] The booth whose lanes the car is on (0: none), and whether
    /// it has paid there. Reset once it is on an untolled lane, so passing
    /// the same booth on a later trip pays again.
    #[serde(default)]
    pub toll_booth: u32,
    #[serde(default)]
    pub toll_paid: bool,
    /// The glide of a lane change: the sideways offset it began with
    /// (0: none under way, the offset simply settles), the metres it takes
    /// and the metres driven so far. The offset eases out and back in
    /// along a half cosine over that distance, the nose turned along it.
    #[serde(default)]
    pub glide_from: f32,
    #[serde(default)]
    pub glide_len: f32,
    #[serde(default)]
    pub glide_done: f32,
    /// [r5-fixes] Standing at the kerb with nowhere it can drive (set by
    /// the world; a new route clears it): shown as stranded, not as
    /// unloading.
    #[serde(default)]
    pub stranded: bool,
    /// [r8] Standing in a depot's lorry bay, off the street (drawn in the
    /// bay; it takes no room at the kerb).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bay: bool,
    /// [r39-cars] The emergency unit this car is, for its length. Not
    /// saved: the unit knows its car (`World::unit_on_road`).
    #[serde(skip)]
    pub unit: Option<crate::services::UnitKind>,
    /// [passengers] Everyone riding along besides the driver (`citizen`),
    /// kept by `World::step_passengers`.
    #[serde(default)]
    pub occupants: Vec<CitizenId>,
}

/// Why a car is not driving freely.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wait {
    #[default]
    Free,
    /// Following (or queued behind) another vehicle.
    Leader,
    /// At a red light.
    Signal,
    /// Yielding at an unsignalled junction.
    Yield,
    /// The lane beyond the junction is full.
    ExitFull,
    /// At the end of its lane, waiting for a gap to change lanes.
    LaneChange,
    /// A bus standing at a stop.
    Dwell,
    /// At the kerb, waiting for a gap to pull out.
    Entering,
    /// Pulling up at the destination.
    Arriving,
    /// [driving] Stopped after a crash.
    Crashed,
    /// [driving] The junction ahead is blocked (a street takeover).
    Blocked,
    /// [rail-crossing] At a level crossing's stop line: a train is coming.
    RailCrossing,
}

impl Car {
    /// [r37-traffic] (audit #21) A heavy vehicle: one carrying freight, or
    /// any lorry body (`BodyType::is_truck`) bar a delivery van, loaded or
    /// not (the military's lorries, garbage and tow trucks, a fleet lorry
    /// going back empty). The one rule for driving below the limit, climbing
    /// as a lorry, a lorry's width beside a hazard and the lorry toll.
    pub fn heavy(&self) -> bool {
        self.cargo.is_some() || (self.model.body.is_truck() && self.model.body != crate::vehicle::BodyType::DeliveryVan)
    }

    /// [r38-traffic] What the vehicle is by its own fields: a bus on its
    /// line, a lorry with a load, else the role its fleet gave it. The part
    /// of `World::vehicle_role` the traffic model can read itself.
    pub fn own_role(&self) -> crate::vehicle::VehicleRole {
        if self.bus.is_some() {
            crate::vehicle::VehicleRole::Bus
        } else if self.cargo.is_some() {
            crate::vehicle::VehicleRole::Lorry
        } else {
            self.role
        }
    }

    /// [r34-offroad] May it drive gravel roads and dirt tracks
    /// (`vehicle::offroad_capable`, of its role and body: every unit of the
    /// emergency services by its role, siren or not). [r37-traffic] (#18)
    /// The same rule its first route was planned by (`VehicleProfile::of`).
    pub fn offroad(&self) -> bool {
        crate::vehicle::offroad_capable(self.role, self.model.body)
    }

    /// Where to draw the car a fraction `f` of the way through the last
    /// tick. A tick is several seconds of driving (`traffic_seconds_per_tick`),
    /// so a straight line from the old pose to the new one cuts every
    /// corner by metres; this follows the poses recorded at each physics
    /// substep instead, with a cubic tangent to the car's heading between
    /// them, so a car turning at a junction is drawn on its arc.
    pub fn pose_at(&self, f: f32) -> (Vec2, f32) {
        self.pose_on(f.clamp(0.0, 1.0) * self.way().1)
    }

    /// [r47-small] How much is known of the way it has driven, counted in moments
    /// written down (`DriveState::poses`): so many before the last step, so many in it.
    pub fn way(&self) -> (f32, f32) {
        let (n, wake) = (self.drive.poses.len(), self.drive.wake);
        if n < wake + 2 { (0.0, 1.0) } else { (wake as f32, (n - 1 - wake) as f32) }
    }

    /// Where its nose was and which way it faced `x` moments into the last step
    /// (negative: before it).
    pub fn pose_on(&self, x: f32) -> (Vec2, f32) {
        let (poses, wake) = (&self.drive.poses, self.drive.wake);
        let n = poses.len();
        if n < wake + 2 {
            return (self.prev_pos.lerp(self.pos, x), lerp_angle(self.prev_heading, self.heading, x));
        }
        let x = (x + wake as f32).clamp(0.0, (n - 1) as f32);
        let k = (x.floor() as usize).min(n - 2);
        let t = x - k as f32;
        if t == 0.0 {
            return poses[k];
        }
        let ((p0, h0), (p1, h1)) = (poses[k], poses[k + 1]);
        let d = p0.distance(p1);
        let heading = lerp_angle(h0, h1, t);
        if d > 30.0 {
            return (p1, h1);
        }
        let (m0, m1) = (Vec2::new(h0.cos(), h0.sin()) * d, Vec2::new(h1.cos(), h1.sin()) * d);
        let chord = (p1 - p0) / d.max(1e-4);
        // Hermite only where the car moves the way it points (not a donut,
        // not reversing out of a ring).
        if d < 0.05 || self.drive.stunt.is_some() || m0.dot(chord) < 0.5 * d || m1.dot(chord) < 0.5 * d {
            return (p0.lerp(p1, t), heading);
        }
        let (t2, t3) = (t * t, t * t * t);
        let p = p0 * (2.0 * t3 - 3.0 * t2 + 1.0) + m0 * (t3 - 2.0 * t2 + t) + p1 * (-2.0 * t3 + 3.0 * t2) + m1 * (t3 - t2);
        (p, heading)
    }

    /// [sc-vehicles] Where to draw the middle of the body: `pose_at` is the
    /// car's front (`s`; the sim's body runs from `s - length()` to `s`), so
    /// the middle is half its length behind along the heading. Drawn at the
    /// front point itself, every car stood half a length ahead of where the
    /// sim had it: noses over the stop line, and a semi or a bus (longer
    /// than a car) drawn into the vehicle ahead. Rendering only; the sim
    /// never reads it. [sc-cross] A car doing donuts or circling a ring
    /// show is placed by the show itself (`step_stunt`: its middle on the
    /// circle), not by a lane's `s`, so it is drawn where it is; drawn half
    /// a length back it ran 2.25 m off its circle and its tyre marks.
    pub fn body_pose_at(&self, f: f32) -> (Vec2, f32) {
        let (p, h) = self.pose_at(f);
        if self.by_its_middle() {
            return (p, h);
        }
        (p - Vec2::from_angle(h) * (self.length() * 0.5), h)
    }

    /// Is `pos` its middle, as in a show, and not its front?
    pub(super) fn by_its_middle(&self) -> bool {
        self.drive.stunt.is_some_and(|s| !matches!(s.kind, super::StuntKind::Manoeuvre { .. }))
    }

    /// [r47-small] It sets off from beside its lane, `aside` meters to the right of the middle
    /// (negative: to the left, from across the street): there it stands now. (It was put into the
    /// middle of the lane, and jumped over to where it came from as it began to roll.)
    pub(crate) fn comes_from(&mut self, aside: f32) {
        self.pos += Vec2::from_angle(self.heading).perp() * (aside - self.lateral);
        (self.prev_pos, self.prev_heading, self.lateral) = (self.pos, self.heading, aside);
    }

    /// [r47-small] It stands at its place along `lane` as of now, and has not driven there: as one
    /// comes into sight, or where a rule sets it down somewhere else. (Drawn as if it had, it shot
    /// back along the street by up to 40 m in half a second.)
    pub(crate) fn is_put_there(&mut self, lane: &super::Lane) {
        let (p, d) = lane.point_at(self.s);
        (self.pos, self.heading) = (p + d.perp() * self.lateral, d.y.atan2(d.x));
        (self.prev_pos, self.prev_heading) = (self.pos, self.heading);
        (self.drive.wake, self.drive.poses, self.drive.side, self.drive.slant) = (0, Vec::new(), None, 0.0);
    }

    /// `pos` along the vehicle by `by` meters, and where it has been: from its front to its
    /// middle as a show begins, and back.
    pub(super) fn shift(&mut self, by: f32) {
        self.pos += Vec2::from_angle(self.heading) * by;
        self.prev_pos += Vec2::from_angle(self.prev_heading) * by;
        for (p, h) in &mut self.drive.poses {
            *p += Vec2::from_angle(*h) * by;
        }
    }

    /// How far (m) a long vehicle swings out at the middle of a turn.
    pub(super) fn swing(&self) -> f32 {
        use crate::vehicle::BodyType as B;
        if self.bus.is_some() {
            return 1.0;
        }
        match self.model.body {
            B::Semi | B::ArticulatedBus => 1.1,
            B::BubbleBus => 1.0,
            B::GarbageTruck | B::PanelTruck | B::BoxVan => 0.6,
            _ => 0.0,
        }
    }

    /// Why it waits to pull out: at the curb, or behind its gate.
    pub(super) fn waiting_reason(&self) -> StopReason {
        let waiting_for = self.blocked_by;
        if self.inside { StopReason::Inside { waiting_for } } else { StopReason::AtKerb { waiting_for } }
    }

    /// The reason a car standing at the kerb on purpose gives: a bus at
    /// its stop, a private car pulled over, a lorry unloading, in a depot's
    /// bay or in line at its gate, or one with nowhere it can drive.
    pub(super) fn dwell_reason(&self) -> StopReason {
        if self.stranded {
            StopReason::Stranded
        } else if self.bus.is_some() {
            StopReason::BusStop
        } else if self.bay {
            StopReason::InBay
        } else if self.hold > OPEN_HOLD * 0.5 {
            StopReason::AtGate
        } else if self.cargo.is_none() && self.owned.is_some() {
            StopReason::PulledOver
        } else {
            StopReason::Unloading
        }
    }

    /// [r5-fixes] Standing at the kerb with nowhere it can drive (a new
    /// route clears it): its reason says so from now.
    pub fn set_stranded(&mut self) {
        self.stranded = true;
        if self.hold > 0.0 || self.wait == Wait::Dwell {
            self.reason = StopReason::Stranded;
        }
    }

    /// Stopped by a crash (minor or written off).
    pub fn crashed(&self) -> bool {
        self.drive.crash.is_some()
    }

    /// [r45-crew] Behind its gate, not on the street: nobody sees it, and it is
    /// in nobody's way.
    pub fn out_of_sight(&self) -> bool {
        self.entering && self.inside && !self.bay
    }

    /// Off the lanes, in a takeover show.
    pub fn in_stunt(&self) -> bool {
        self.drive.stunt.is_some()
    }

    /// [rage] Traffic seconds the rest of the route should take in free
    /// flow: every lane at 90% of its limit, plus a few seconds per
    /// junction for lights and turns and a little for pulling out.
    pub fn expected_seconds(&self, net: &LaneNetwork) -> f32 {
        let mut t = 15.0;
        for (k, &l) in self.route.iter().enumerate().skip(self.idx) {
            let Some(lane) = net.lanes.get(l as usize) else { continue };
            let len = if k == self.idx { (lane.length - self.s).max(0.0) } else { lane.length };
            t += len / (lane.speed_limit * 0.9).max(2.0);
            if lane.is_connector() {
                t += 10.0;
            }
        }
        t
    }

    /// The room it takes on the road and at the curb, bumper to bumper, as
    /// long as it is drawn: a unit of the emergency services by its kind
    /// (`UnitKind::length`), a bus or any other by its body
    /// (`vehicle::road_length`).
    pub fn length(&self) -> f32 {
        if let Some(k) = self.unit {
            return k.length();
        }
        if self.bus.is_some() && !self.model.body.is_bus() {
            return BUS_LENGTH;
        }
        crate::vehicle::road_length(self.model.body, self.model.boxed)
    }

    /// Desired speed on a lane with this limit.
    pub(super) fn desired_speed(&self, limit: f32) -> f32 {
        if self.siren {
            return limit * if self.drive.chasing.is_some() { PURSUIT_SPEED_FACTOR } else { SIREN_SPEED_FACTOR };
        }
        let base = if self.heavy() { limit * TRUCK_SPEED_FACTOR } else { limit };
        base * self.drive.profile.speed
    }

    /// IDM acceleration with this driver's headway and acceleration.
    pub(super) fn idm(&self, v0: f32, gap: f32, dv: f32) -> f32 {
        let p = &self.drive.profile;
        idm_with(self.v, v0, gap, dv, p.headway, p.accel)
    }

    /// The sideways offset a glide under way puts the car at now.
    /// [r47-small] How far (m) it goes to the side in `dt` seconds: as it steers and rolls, at
    /// `most` meters a second; `least` for one that has to edge over even standing.
    pub(super) fn steers_aside(&self, least: f32, most: f32, dt: f32) -> f32 {
        (STEERS_ASIDE * self.v).clamp(least, most) * dt
    }

    /// [r47-small] How far (m, + right) it goes in `dt` seconds toward a place `d` meters to its
    /// right, `within` some meters and at `most` meters a second: it steers over as it rolls, and
    /// comes in straight. (It went over at one steep slant. One in a hundred of all who waited in
    /// a street stood there 15 to 35 degrees askew, stopped on the way.)
    pub(super) fn eases_over(&self, d: f32, within: f32, most: f32, dt: f32) -> f32 {
        if d.abs() < 0.005 {
            return d;
        }
        let over = d.abs() * (1.0 - (-self.v * dt / within).exp());
        over.min(self.steers_aside(0.0, most, dt)).copysign(d)
    }

    /// [r47-small] This close (m) to the middle of its new lane, one that changes lanes leaves
    /// room for a car in the lane it comes from.
    pub(super) fn clear_of_the_lane_it_left(&self) -> f32 {
        LANE_WIDTH - (super::hazard::body_width(self) + CAR_WIDTH) * 0.5 - 0.2
    }

    pub(super) fn glide_at(&self) -> f32 {
        let u = (self.glide_done / self.glide_len.max(0.1)).min(1.0);
        self.glide_from * 0.5 * (1.0 + (std::f32::consts::PI * u).cos())
    }

    /// The route asks for a change into the lane beside this one next.
    pub(super) fn change_pending(&self, net: &LaneNetwork) -> Option<LaneId> {
        let next = *self.route.get(self.idx + 1)?;
        net.lanes[self.route[self.idx] as usize].is_beside(next).then_some(next)
    }
}

/// What a bus is doing on its line.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bus {
    pub route: crate::transit::RouteId,
    /// Stop the bus is driving to; `usize::MAX` when heading for the depot.
    pub next_stop: usize,
    pub passengers: Vec<CitizenId>,
    /// Finish the loop at the next stop and go home.
    pub to_depot: bool,
    /// [r4-timetable] Taken off the line as a busier part of the day ends:
    /// it takes nobody on and goes home once its riders are off.
    #[serde(default)]
    pub retiring: bool,
    pub depot: crate::buildings::BuildingId,
}

#[cfg(test)]
mod tests {
    use crate::vehicle::{BodyType as B, VehicleRole};
    use glam::Vec2;

    /// [r37-traffic] (audit #21) Heavy is the body or the load, not only
    /// the load: a military curtainsider or a garbage truck drives, climbs
    /// and pays as a lorry; a delivery van or a sedan only with freight.
    #[test]
    fn heavy_is_the_body_or_the_load() {
        let mut w = crate::world::test_util::TestCity::flat().quiet().build();
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.tick(&mut crate::mind::IdleMind);
        let (seg, _, pt) = w.roads.nearest_street(Vec2::new(0.0, 6.0)).unwrap();
        let (lane, s0, _) = w.traffic.net.nearest_lane_on(seg, pt).unwrap();
        for (body, heavy) in [(B::Curtainsider, true), (B::GarbageTruck, true), (B::TowTruck, true), (B::DeliveryVan, false), (B::Sedan, false), (B::Suv, false)] {
            let id = w.traffic.spawn_vehicle(VehicleRole::Military, Default::default(), None, vec![lane], s0, s0 + 1.0, 0);
            let c = &mut w.traffic.cars[id];
            c.model.body = body;
            assert_eq!(c.heavy(), heavy, "{body:?}");
            assert_eq!(c.desired_speed(20.0) < 20.0 * c.drive.profile.speed, heavy, "{body:?} below the limit");
        }
    }
}
