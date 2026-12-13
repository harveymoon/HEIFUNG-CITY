//! [r33-traffic] (refactor Step 8.2, #4) What a vehicle on the road is
//! (`VehicleRole`), worked out in one place, and what happens when it
//! reaches the end of its route: one match on the role.
//!
//! A vehicle has a role from the fleet that put it on the road (kept on
//! the car, `Car::role`, for the fleets that set it at
//! `Traffic::spawn_vehicle`), or one the systems that track vehicles by car
//! id give it (a chase, a convoy, the airport, a station's unit, a garbage
//! round, a stadium's fans), or the one its own fields say (a bus, a
//! lorry's cargo, its errand). The remote API's `car_kind`, the inspector's
//! title and `World::car_label` all read `World::vehicle_role`.

use super::*;
use crate::vehicle::{CarEvent, Errand, VehicleRole};

mod routes;
pub(in crate::world) use routes::{RouteRequest, VehicleProfile};

impl World {
    /// What vehicle `id` is. The systems that track a vehicle by its car id
    /// first (a vehicle of any fleet can be given one of these jobs), then
    /// the role its fleet gave it, then its own fields.
    pub fn vehicle_role(&self, id: CarId) -> VehicleRole {
        let Some(c) = self.traffic.cars.get(id) else { return VehicleRole::Other };
        if let Some(r) = self.assigned_role(id) {
            return r;
        }
        if c.bus.is_some() {
            return VehicleRole::Bus;
        }
        if c.cargo.is_some() {
            return VehicleRole::Lorry;
        }
        if !c.role.is_unset() {
            return c.role;
        }
        match c.errand {
            Errand::Haul { .. } | Errand::Return(_) => VehicleRole::Van,
            Errand::Patrol(_) => VehicleRole::Patrol,
            Errand::Tow(_) => VehicleRole::Tow,
            Errand::Recover(_) => VehicleRole::Recovery,
            Errand::Taxi(_) => VehicleRole::Taxi,
            Errand::Through => VehicleRole::Through,
            Errand::Out => VehicleRole::CityOut,
            Errand::FoodTruck(_) => VehicleRole::FoodTruck,
            Errand::Leave | Errand::Sale(_) | Errand::Deliver | Errand::Trip | Errand::Search { .. } | Errand::ToLot(_) | Errand::ToKerb => {
                if c.owned.is_some() || self.citizens.contains_key(c.citizen) {
                    VehicleRole::Private
                } else if c.siren {
                    VehicleRole::Emergency
                } else if c.drive.gang.is_some_and(|g| g.pack) {
                    VehicleRole::MotoPack
                } else {
                    VehicleRole::Other
                }
            }
        }
    }

    /// The role a system that tracks vehicles by car id gives `id`, in the
    /// order their claims are settled when it arrives.
    fn assigned_role(&self, id: CarId) -> Option<VehicleRole> {
        if self.services.chases.iter().any(|c| c.car == id) {
            return Some(VehicleRole::Fugitive);
        }
        if self.estate.convoys.iter().any(|c| c.escorts.contains(&id) || c.police == Some(id)) {
            return Some(VehicleRole::Convoy);
        }
        if !self.airports.is_empty() && self.airports.airports.values().any(|a| a.cars.contains(&id)) {
            return Some(VehicleRole::Airport);
        }
        if self.services.unit_of_car(id).is_some() {
            return Some(VehicleRole::Emergency);
        }
        if self.society.trash.truck_of_car(id).is_some() {
            return Some(VehicleRole::Garbage);
        }
        if self.games.driving_in.iter().any(|f| f.car == id) {
            return Some(VehicleRole::Fan);
        }
        None
    }

    /// A vehicle reached the end of its route: what it does there is its
    /// role's, unless it is at a ferry's ramp to cross.
    pub(super) fn vehicle_reached_end(&mut self, car_id: CarId) {
        let role = self.vehicle_role(car_id);
        let handled = match role {
            // [emergency] A fugitive got where it was running: on it runs.
            VehicleRole::Fugitive => self.chase_car_arrived(car_id),
            // [land] A convoy's escort or police car at the end of its run.
            VehicleRole::Convoy => self.convoy_car_arrived(car_id),
            // [airport] Passengers' cars and cabs to and from the terminal.
            VehicleRole::Airport => self.airport_car_arrived(car_id),
            // [r34-offroad] The military base's motor pool: back in its bay,
            // never a business's fleet.
            VehicleRole::Military => self.military_car_arrived(car_id),
            _ => false,
        } || self.car_reached_ramp(car_id)
            || match role {
                // Fire engines, police cars and ambulances: services handle them.
                VehicleRole::Emergency if self.services.unit_of_car(car_id).is_some() => {
                    self.unit_car_arrived(car_id);
                    true
                }
                // (A role kept on the car whose job has ended, a bus off
                // its line or a garbage truck off its round, goes by its
                // errand.)
                VehicleRole::Bus if self.traffic.cars.get(car_id).is_some_and(|c| c.bus.is_some()) => {
                    self.bus_arrived(car_id);
                    true
                }
                // [society] Garbage trucks.
                VehicleRole::Garbage if self.society.trash.truck_of_car(car_id).is_some() => self.society_car_arrived(car_id),
                // Lorries deliver and head back to a truck lot, their
                // business or out of town (`world/industry`).
                VehicleRole::Lorry => {
                    self.lorry_arrived(car_id);
                    true
                }
                // [games] An away fan's car at the ground.
                VehicleRole::Fan => self.fan_car_arrived(car_id),
                // [carlife] By what it is doing: private cars park (or go
                // on looking), vans head back to base, cars sold or
                // emigrating leave, cabs and food trucks do their job.
                _ => self.errand_arrived(car_id),
            }
;
        if !handled {
            self.unclaimed_arrival(car_id);
        }
    }

    /// The end of a route by the vehicle's errand. True when handled.
    pub(in crate::world) fn errand_arrived(&mut self, car_id: CarId) -> bool {
        let Some(car) = self.traffic.cars.get(car_id) else { return true };
        let (errand, owned, citizen) = (car.errand, car.owned, car.citizen);
        match errand {
            Errand::Haul { base } => {
                self.send_back(car_id, base);
                true
            }
            Errand::Return(b) => {
                self.traffic.remove_car(car_id);
                if self.buildings.contains_key(b) {
                    *self.vehicles.fleet_parked.entry(b).or_insert(0) += 1;
                    self.vehicles.stats.fleet_returned_today += 1;
                }
                true
            }
            Errand::Leave => {
                self.traffic.remove_car(car_id);
                if let Some(vid) = owned {
                    self.drop_car(vid, CarEvent::Emigrated);
                }
                true
            }
            // [carlife] Onto the dealer's forecourt, or out of town.
            Errand::Sale(d) => {
                self.sale_arrived(car_id, d, owned);
                true
            }
            Errand::Patrol(office) => {
                self.patrol_arrived(car_id, office);
                true
            }
            Errand::Tow(job) => {
                self.tow_truck_arrived(car_id, job);
                true
            }
            Errand::Recover(wreck) => {
                self.recovery_truck_arrived(car_id, wreck);
                true
            }
            Errand::Taxi(cab) => {
                self.cab_arrived(car_id, cab);
                true
            }
            Errand::Out => {
                self.out_arrived(car_id);
                true
            }
            Errand::FoodTruck(id) => {
                self.food_truck_arrived(car_id, id);
                true
            }
            // Its route ends at a highway exit off the map.
            Errand::Through => {
                self.traffic.remove_car(car_id);
                true
            }
            Errand::Deliver | Errand::Trip | Errand::Search { .. } | Errand::ToLot(_) | Errand::ToKerb => {
                if owned.is_some() || self.citizens.contains_key(citizen) {
                    self.private_arrived(car_id);
                    true
                } else {
                    false
                }
            }
        }
    }

    /// A vehicle in a few words, for the inspector and the remote API:
    /// "Mara Voss's hatchback", "bus on Line 2", "delivery truck".
    pub fn car_label(&self, id: CarId) -> String {
        let Some(c) = self.traffic.cars.get(id) else { return "a vehicle that has gone".into() };
        let role = self.vehicle_role(id);
        let body = c.model.body.label().replace('_', " ");
        let a = crate::names::a(&body);
        // [r2-traffic] A wreck in the road says so, whoever it was (K45:
        // "queued behind an suv passing through" was a write-off).
        if let (Some(cr), false) = (c.drive.crash, matches!(role, VehicleRole::Bus | VehicleRole::Lorry)) {
            let what = if cr.wrecked { "wrecked" } else { "crashed" };
            return match self.citizens.get(c.citizen) {
                Some(p) => format!("{}'s {what} {body}", p.name),
                None => format!("a {what} {body}"),
            };
        }
        match role {
            VehicleRole::Bus => match c.bus.as_ref().and_then(|b| self.transit.routes.get(b.route)) {
                Some(r) => format!("bus on {}", r.name),
                None => "a bus".into(),
            },
            VehicleRole::Lorry => "delivery truck".into(),
            // [r19-flagsS] (Harvey FL13: a cab read "a sedan passing
            // through") A taxi says whose it is.
            _ if matches!(c.errand, Errand::Taxi(_)) || role == VehicleRole::Taxi => match c.errand {
                Errand::Taxi(cab) if self.taxis.cabs.contains_key(cab) => {
                    let k = &self.taxis.cabs[cab];
                    let firm = self.buildings.get(k.company).map_or("a cab company".to_string(), |b| b.name.clone());
                    format!("{firm} taxi (cab {})", k.number)
                }
                _ => format!("a taxi {body}"),
            },
            _ if self.citizens.contains_key(c.citizen) => format!("{}'s {body}", self.citizens[c.citizen].name),
            VehicleRole::Emergency => format!("emergency {body}"),
            VehicleRole::Garbage => format!("{a} on its round"),
            VehicleRole::Convoy => format!("{a} in a convoy"),
            VehicleRole::MotoPack => format!("{a} with the moto pack"),
            // [carlife] Sold, on its way to the dealer or the trade.
            _ if matches!(c.errand, Errand::Sale(_)) => format!("a used {body} being sold"),
            _ if c.errand == Errand::Deliver => format!("{a} being delivered"),
            // [r37-traffic] (audit #20) Only through traffic is "passing
            // through": every other role says what it is.
            VehicleRole::Through => format!("{a} passing through"),
            // [tow] Tow trucks, parking patrols and vans on a job.
            VehicleRole::Tow | VehicleRole::Recovery => format!("{a} on a call"),
            VehicleRole::Patrol | VehicleRole::Van | VehicleRole::CityOut => a,
            _ if c.owned.is_some() => a,
            VehicleRole::FoodTruck => format!("{a} on its way"),
            VehicleRole::Military => format!("a military {body}"),
            VehicleRole::Fugitive => format!("{a} fleeing the police"),
            VehicleRole::Airport => format!("{a} on an airport run"),
            VehicleRole::Fan => format!("an away fan's {body}"),
            VehicleRole::Private | VehicleRole::Unset | VehicleRole::Other | VehicleRole::Taxi => a,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::test_util::TestCity;

    /// [r33-traffic] (Step 8.2, FL13, K45) One classifier names every
    /// vehicle: the role its fleet set at spawn is kept on the car, the
    /// rest are worked out the same way for the label and the remote kind.
    #[test]
    fn one_role_names_each_vehicle() {
        let mut w = TestCity::flat().quiet().build();
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        let lane = w.traffic.net.lanes.iter().position(|l| !l.is_connector()).expect("a lane") as crate::traffic::LaneId;
        let put = |w: &mut World, role: VehicleRole, errand: Errand| {
            let id = w.traffic.spawn_vehicle(role, CitizenId::default(), None, vec![lane], 5.0, 50.0, 0);
            w.traffic.cars[id].errand = errand;
            id
        };
        let through = put(&mut w, VehicleRole::Through, Errand::Through);
        assert_eq!(w.traffic.cars[through].role, VehicleRole::Through, "kept on the car");
        assert_eq!(w.vehicle_role(through).key(), "through");
        assert!(w.car_label(through).ends_with("passing through"), "{}", w.car_label(through));
        // A food truck from before roles were kept: by its errand, and no
        // longer "passing through".
        let food = put(&mut w, VehicleRole::Unset, Errand::FoodTruck(Default::default()));
        assert_eq!(w.vehicle_role(food), VehicleRole::FoodTruck);
        assert!(!w.car_label(food).contains("passing through"), "{}", w.car_label(food));
        // A work van and a city vehicle leaving town.
        let van = put(&mut w, VehicleRole::Unset, Errand::Return(Default::default()));
        assert_eq!(w.vehicle_role(van).key(), "van");
        let out = put(&mut w, VehicleRole::Unset, Errand::Out);
        assert_eq!(w.vehicle_role(out), VehicleRole::CityOut);
        // A role kept on the car is saved, and an unset one is not.
        let ron = w.to_ron().expect("saves");
        assert!(ron.contains("role: Through"), "the through car's role is saved");
        let back = World::from_ron(&ron).expect("loads");
        assert_eq!(back.traffic.cars[through].role, VehicleRole::Through);
        assert_eq!(back.traffic.cars[food].role, VehicleRole::Unset);
        assert_eq!(back.vehicle_role(food), VehicleRole::FoodTruck);
    }

    /// [r37-traffic] (audit #20) Only through traffic reads "passing
    /// through": the military's lorries, airport runs, fleeing cars, fans
    /// and vehicles nobody claims say what they are, by their role.
    #[test]
    fn only_through_traffic_is_passing_through() {
        let mut w = TestCity::flat().quiet().build();
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        let lane = w.traffic.net.lanes.iter().position(|l| !l.is_connector()).expect("a lane") as crate::traffic::LaneId;
        for role in [VehicleRole::Military, VehicleRole::Fugitive, VehicleRole::Airport, VehicleRole::Fan, VehicleRole::Other, VehicleRole::Through] {
            let id = w.traffic.spawn_vehicle(role, CitizenId::default(), None, vec![lane], 5.0, 50.0, 0);
            w.traffic.cars[id].model.body = crate::vehicle::BodyType::Curtainsider;
            let label = w.car_label(id);
            assert_eq!(label.contains("passing through"), role == VehicleRole::Through, "{role:?}: {label}");
        }
        // The class the app draws and counts by comes from the role.
        assert_eq!(VehicleRole::Military.display_class(), crate::vehicle::DisplayClass::Truck);
        assert_eq!(VehicleRole::Garbage.display_class(), crate::vehicle::DisplayClass::Truck);
        assert_eq!(VehicleRole::Taxi.display_class(), crate::vehicle::DisplayClass::Car);
        assert_eq!(VehicleRole::Patrol.display_class(), crate::vehicle::DisplayClass::Service);
    }
}
