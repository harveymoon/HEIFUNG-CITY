//! [r45-cars] Lamps on vehicles that the sim switches: a cab's roof sign,
//! and the warning lamps of the emergency services, of the police car ahead
//! of a convoy and of a truck on its way to a wreck.
//!
//! A vehicle's body has them dark. Their shining selves
//! (`nd_procgen::vehicles::VehicleMesh::switched`) hang on it, spawned by
//! `VariantMeshes::spawn_lamps`, and are shown and hidden here: a sign while
//! it is on, the two halves of warning lamps by turns. A crashed vehicle's
//! turn signals (`VehicleMesh::hazards`, hung on by `stunts`) blink here too.

use super::*;
use nd_sim::taxi::{CabId, CabPlace};
use nd_sim::UnitId;

/// Whose lamp it is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum LampOf {
    /// A vehicle on the road.
    Car(CarId),
    /// A unit standing on scene or on its beat.
    Unit(UnitId),
    /// A cab at a rank, a curb or in its yard.
    Cab(CabId),
    /// A vehicle set down for a picture (`show_cars`): on.
    Shown,
}

/// What the lamp is there for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum LampKind {
    Sign,
    /// Half of its warning lamps (0 left, 1 right).
    Half(u8),
    /// The turn signals, all four at once: it has crashed.
    Hazard,
}

#[derive(Component)]
pub(super) struct SwitchLamp {
    pub(super) of: LampOf,
    pub(super) kind: LampKind,
}

/// Whether the sim has a vehicle's sign on, or its warning lamps flashing.
fn switched_on(w: &World, of: LampOf) -> bool {
    let free = |c: CabId| w.taxis.cabs.get(c).is_some_and(|c| c.place != CabPlace::Yard && c.job.free());
    let called = |u: UnitId| w.services.units.get(u).is_some_and(|u| u.lights());
    match of {
        LampOf::Shown => true,
        LampOf::Unit(u) => called(u),
        LampOf::Cab(c) => free(c),
        LampOf::Car(id) => w.traffic.cars.get(id).is_some_and(|car| match car.errand {
            nd_sim::Errand::Taxi(c) => free(c),
            _ => car.drive.amber || w.services.unit_of_car(id).is_some_and(called) || leads_a_convoy(w, id),
        }),
    }
}

/// Half-flashes a second, and of the hazard lights.
const FLASH_RATE: f32 = 5.0;
const HAZARD_RATE: f32 = 2.6;

/// Which half of a vehicle's warning lamps is lit at scene time `t`, each
/// vehicle on its own phase.
fn half_at<T: Hash>(t: f32, id: T) -> u8 {
    ((t * FLASH_RATE + phase_of(id)) as i64 % 2) as u8
}

/// Whether `l` shines at scene time `t`.
fn shines(w: &World, l: &SwitchLamp, t: f32) -> bool {
    match l.kind {
        LampKind::Sign => switched_on(w, l.of),
        LampKind::Half(h) => switched_on(w, l.of) && h == half_at(t, l.of),
        LampKind::Hazard => matches!(l.of, LampOf::Car(id) if w.traffic.cars.get(id).is_some_and(|c| c.crashed())) && (t * HAZARD_RATE + phase_of(l.of)) as i64 % 2 == 0,
    }
}

/// A stable phase in `0..1` per thing, so lamps and flames do not beat in
/// step.
pub(super) fn phase_of<T: Hash>(id: T) -> f32 {
    let mut h = DefaultHasher::new();
    id.hash(&mut h);
    (h.finish() % 1000) as f32 / 1000.0
}

pub(super) fn switch_lamps(sim: Res<Sim>, time: Res<Time>, mut lamps: Query<(&SwitchLamp, &mut Visibility)>) {
    let t = time.elapsed_secs();
    for (l, mut v) in &mut lamps {
        v.set_if_neq(if shines(&sim.world, l, t) { Visibility::Inherited } else { Visibility::Hidden });
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use nd_sim::services::UnitState;
    use nd_sim::taxi::{Cab, CabJob};
    use nd_sim::{Unit, UnitKind, VehicleModel};

    /// A town with a street and `n` cars on it.
    pub(in crate::render) fn street(n: usize) -> (World, Vec<CarId>) {
        let mut w = World::new(nd_sim::WorldConfig { landscape: nd_sim::landscape::LandscapeParams::flat(), ..default() });
        w.add_road(&[SVec2::new(-400.0, 0.0), SVec2::new(400.0, 0.0)], 1, 1);
        w.implement();
        let lane = w.traffic.net.lanes.iter().position(|l| matches!(l.kind, nd_sim::traffic::LaneKind::Road { .. }) && l.length > 200.0).expect("a lane");
        let end = w.traffic.net.lanes[lane].length;
        let cars = (0..n).map(|i| w.traffic.spawn_car(default(), None, vec![lane as nd_sim::LaneId], 20.0 + 15.0 * i as f32, end, 0)).collect();
        (w, cars)
    }

    /// A unit of `kind` driving `car`, or standing where it is.
    pub(in crate::render) fn unit(w: &mut World, kind: UnitKind, state: UnitState, car: Option<CarId>) -> UnitId {
        let id = w.services.units.insert(Unit { kind, station: default(), number: 1, state, car, incident: None, pos: SVec2::ZERO, heading: 0.0, hospital: None, patrol_until: 0, leaving: false, packing_until: 0 });
        if let Some(c) = car {
            w.services.by_car.insert(c, id);
            w.traffic.cars[c].unit = Some(kind);
        }
        id
    }

    /// Cab number 1 of nobody's company, on the road as `car`.
    pub(in crate::render) fn cab(w: &mut World, car: CarId, job: CabJob) -> CabId {
        let id = w.taxis.cabs.insert(Cab { company: default(), number: 1, model: nd_sim::taxi::cab_model(1), place: CabPlace::Road(car), job, on_duty: true, last_pos: SVec2::ZERO, since: 0 });
        w.traffic.cars[car].errand = nd_sim::Errand::Taxi(id);
        id
    }

    /// A cab's sign is on while it is free, on the road as at a curb: not on
    /// a call, not with a fare, not in the yard.
    #[test]
    fn a_cabs_sign_is_on_while_it_is_free() {
        let (mut w, cars) = street(1);
        let id = cab(&mut w, cars[0], CabJob::Idle);
        let on = |w: &World| [switched_on(w, LampOf::Car(cars[0])), switched_on(w, LampOf::Cab(id))];
        assert_eq!(on(&w), [true; 2]);
        for job in [CabJob::Pickup { rider: default() }, CabJob::Fare { rider: default(), from: SVec2::ZERO }, CabJob::Leaving] {
            w.taxis.cabs[id].job = job;
            assert_eq!(on(&w), [false; 2], "{}", job.label());
        }
        w.taxis.cabs[id].job = CabJob::ToYard;
        assert_eq!(on(&w), [true; 2]);
        (w.taxis.cabs[id].job, w.taxis.cabs[id].place) = (CabJob::Idle, CabPlace::Yard);
        assert_eq!(on(&w), [false; 2], "put away");
    }

    /// Warning lamps flash on a unit on a call, driving or standing, on the
    /// police car ahead of a convoy and on a truck out to a wreck; not on a
    /// beat, and on no other car.
    #[test]
    fn warning_lamps_flash_on_a_call_only() {
        let (mut w, cars) = street(4);
        let u = unit(&mut w, UnitKind::Ambulance, UnitState::Responding, Some(cars[0]));
        let lit = |w: &World| cars.iter().map(|c| switched_on(w, LampOf::Car(*c))).collect::<Vec<_>>();
        assert_eq!(lit(&w), [true, false, false, false]);
        assert!(switched_on(&w, LampOf::Unit(u)));
        w.services.units[u].state = UnitState::Patrol;
        assert_eq!(lit(&w), [false; 4]);
        w.traffic.cars[cars[1]].drive.amber = true;
        w.estate.convoys.push(nd_sim::estate::Convoy { citizen: default(), boss: cars[3], escorts: Vec::new(), police: Some(cars[2]), stop: None });
        assert_eq!(lit(&w), [false, true, true, false]);
    }

    /// A crashed car blinks its turn signals, on and off by turns; no other
    /// car does.
    #[test]
    fn a_crashed_car_blinks() {
        let (mut w, cars) = street(2);
        w.traffic.cars[cars[0]].drive.crash = Some(nd_sim::traffic::CrashState { id: 1, hold: 0.0, wrecked: false });
        let seen = |id: CarId| (0..120).map(|i| shines(&w, &SwitchLamp { of: LampOf::Car(id), kind: LampKind::Hazard }, i as f32 / 60.0)).collect::<Vec<bool>>();
        let on = seen(cars[0]);
        assert!(on.contains(&true) && on.contains(&false), "{on:?}");
        assert!((4..=6).contains(&on.windows(2).filter(|w| w[0] != w[1]).count()), "{on:?}");
        assert!(!seen(cars[1]).contains(&true));
    }

    /// The car of a unit is drawn as its service's vehicle, whatever body
    /// the traffic drives it with; so is the police car ahead of a convoy.
    #[test]
    fn a_units_car_is_drawn_as_its_services_vehicle() {
        let (mut w, cars) = street(5);
        let kinds = [UnitKind::FireEngine, UnitKind::PoliceCar, UnitKind::Ambulance];
        for (k, c) in kinds.into_iter().zip(&cars) {
            unit(&mut w, k, UnitState::Patrol, Some(*c));
        }
        w.estate.convoys.push(nd_sim::estate::Convoy { citizen: default(), boss: cars[4], escorts: Vec::new(), police: Some(cars[3]), stop: None });
        let drawn: Vec<VehicleModel> = cars.iter().map(|c| super::super::vehicles::car_model(&w, *c, &w.traffic.cars[*c])).collect();
        use nd_sim::Livery::{Ambulance, Fire, Police};
        assert_eq!(drawn[..4].iter().map(|m| m.livery).collect::<Vec<_>>(), [Fire, Police, Ambulance, Police]);
        assert!(![Fire, Police, Ambulance].contains(&drawn[4].livery));
        assert!(nd_procgen::vehicles::drawn_length(&drawn[0]) > 9.0);
    }

    /// The halves take turns, a second long both are seen, and two vehicles
    /// do not flash in step.
    #[test]
    fn the_halves_of_warning_lamps_take_turns() {
        let seen: Vec<u8> = (0..60).map(|i| half_at(i as f32 / 60.0, 7u32)).collect();
        assert!(seen.contains(&0) && seen.contains(&1));
        assert!((4..=6).contains(&seen.windows(2).filter(|w| w[0] != w[1]).count()), "{seen:?}");
        assert!((0..20u32).map(phase_of).fold(0.0, f32::max) - (0..20u32).map(phase_of).fold(1.0, f32::min) > 0.4);
    }
}
