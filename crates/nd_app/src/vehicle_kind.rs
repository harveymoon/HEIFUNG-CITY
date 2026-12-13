//! [r37-app] (audit 20, Step 8.2 leftovers) The app's one reading of what a
//! vehicle on the road is and how big it is: the class from the sim's
//! `World::vehicle_role` (not guessed from `bus` / `cargo`), the size from
//! its body. The map layers, the route view, the selection outline, the
//! camera and the remote counts all ask here.

use nd_procgen::overlay::VehicleClass;
use nd_sim::traffic::Car;
use nd_sim::vehicle::VehicleRole;
use nd_sim::{CarId, World};

/// The map's class of vehicle `id`: emergency while its siren runs, a bus
/// on a line, a truck (freight lorries and every truck-bodied fleet:
/// garbage, tow, military, works), else a car.
pub fn class_of(w: &World, id: CarId, car: &Car) -> VehicleClass {
    if car.siren {
        return VehicleClass::Emergency;
    }
    match w.vehicle_role(id) {
        VehicleRole::Bus => VehicleClass::Bus,
        VehicleRole::Emergency => VehicleClass::Emergency,
        VehicleRole::Lorry => VehicleClass::Truck,
        _ if car.model.body.is_truck() => VehicleClass::Truck,
        _ => VehicleClass::Car,
    }
}

/// A big vehicle (bus or truck body): wider, its driver sits higher, the
/// camera stands further off.
pub fn big(car: &Car) -> bool {
    car.bus.is_some() || car.model.body.is_bus() || car.model.body.is_truck()
}

/// Half length and half width of its outline on the road.
pub fn half_extent(car: &Car) -> (f32, f32) {
    (car.length() * 0.5, if big(car) { 1.35 } else { 1.05 })
}

/// A household's car (the remote reports count these as "cars"; buses,
/// lorries and the fleets are counted apart, by `VehicleRole::key`).
pub fn is_private(w: &World, id: CarId) -> bool {
    w.vehicle_role(id).key() == "car"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One reading for the map, the outline and the counts: in a running
    /// demo district no truck-bodied or fleet vehicle is drawn or counted
    /// as a car, and the outline is the body's own length.
    #[test]
    fn classes_come_from_the_role_and_the_body() {
        let mut sim = crate::sim::Sim::new();
        sim.seed_demo_district();
        for _ in 0..480 {
            sim.world.tick(&mut sim.minds);
        }
        let w = &sim.world;
        assert!(w.traffic.cars.len() > 10);
        for (id, car) in w.traffic.cars.iter() {
            let class = class_of(w, id, car);
            if car.model.body.is_truck() && !car.siren && w.vehicle_role(id) != VehicleRole::Bus {
                assert_eq!(class, VehicleClass::Truck, "{:?}", car.model.body);
            }
            if is_private(w, id) {
                assert!(matches!(w.vehicle_role(id), VehicleRole::Private | VehicleRole::Fugitive | VehicleRole::Airport | VehicleRole::Fan));
            }
            assert!((half_extent(car).0 * 2.0 - car.length()).abs() < 1e-4);
        }
    }
}
