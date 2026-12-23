//! [r45-cars] Lamps on vehicles that the sim switches: a cab's roof sign,
//! and the warning lamps of the emergency services, of the police car ahead
//! of a convoy and of a truck on its way to a wreck.
//!
//! A vehicle's body has them dark. Their shining selves
//! (`nd_procgen::vehicles::VehicleMesh::switched`) hang on it, spawned by
//! `VariantMeshes::spawn_lamps`, and are shown and hidden here: a sign while
//! it is on, the two halves of warning lamps by turns.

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

#[derive(Component)]
pub(super) struct SwitchLamp {
    pub(super) of: LampOf,
    /// The half of its warning lamps this is (0 left, 1 right); `None` for a
    /// sign.
    pub(super) half: Option<u8>,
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

/// Half-flashes a second.
const FLASH_RATE: f32 = 5.0;

/// Which half of a vehicle's warning lamps is lit at scene time `t`, each
/// vehicle on its own phase.
fn half_at<T: Hash>(t: f32, id: T) -> u8 {
    ((t * FLASH_RATE + phase_of(id)) as i64 % 2) as u8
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
        let on = switched_on(&sim.world, l.of) && l.half.is_none_or(|h| h == half_at(t, l.of));
        v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
