//! Buildings coming down: the city taking a lot, demolition, and the people
//! and vehicles it leaves stranded.

use super::*;

impl World {
    /// One of the city's own structures ([`Building::is_city_structure`]):
    /// never taken over by another placement; the player bulldozes it first.
    pub(in crate::world) fn is_civic_structure(b: &Building) -> bool {
        b.is_city_structure()
    }

    /// The city takes a lot for one of its own structures: whatever grew
    /// there (homes, a shop, a site still going up) is bought out and pulled
    /// down, its residents and staff move on with a memory of it. Another
    /// civic structure is not replaced: that is an error the player sees.
    pub(in crate::world) fn take_over_lot(&mut self, lot_id: LotId, for_what: &str) -> Result<(), String> {
        let Some(bid) = self.lots.get(lot_id).and_then(|l| l.building) else { return Ok(()) };
        let Some(b) = self.buildings.get(bid) else { return Ok(()) };
        if Self::is_civic_structure(b) {
            return Err(format!("{} stands there; bulldoze it first", b.name));
        }
        // [r42-hkbugs] The city's already (`join_site_lots`).
        if b.demolition.as_ref().is_some_and(|d| d.clear_lot && d.reason == crate::buildings::DemolitionReason::CityTakeover) {
            return Ok(());
        }
        let memory = format!("The city bought out {} to build {}. Had to move on.", b.name, crate::names::a(for_what));
        let owed = self.buy_outs_owed(&[bid]);
        // [relocate] The business looks for a new place.
        self.pack_business(bid, &format!("the city's new {for_what}"));
        // [r42-hkbugs] (B11) Paid for, as the placement check said.
        self.pay_buy_outs(owed);
        self.buy_out(bid, lot_id, None, &memory);
        self.tag_demolition(bid, crate::buildings::DemolitionReason::CityTakeover);
        Ok(())
    }

    /// [review] The city buys a grown building out and pulls it down (its
    /// business already packed up to move): the `Expropriated` event, then
    /// the demolition, the residents remembering `memory`. `lot` is the key
    /// the event names; `at` where it stood when its lot is already gone
    /// (`demolish_with`). The one way both a take-over and the road works'
    /// eminent domain end.
    pub(in crate::world) fn buy_out(&mut self, bid: BuildingId, lot: LotId, at: Option<Vec2>, memory: &str) {
        if self.buildings.contains_key(bid) {
            self.events.push(SimEvent::Expropriated(bid, lot));
        }
        self.demolish_with(bid, at, Some(memory));
    }

    pub(in crate::world) fn demolish(&mut self, bid: BuildingId) {
        self.demolish_with(bid, None, None);
    }

    /// Take a building down. `at` is where it stood when its lot is already
    /// gone; `memory` replaces the residents' default note about it.
    pub(in crate::world) fn demolish_with(&mut self, bid: BuildingId, at: Option<Vec2>, memory: Option<&str>) {
        // Nothing vanishes: it becomes a demolition site and is cleared over
        // the next days (see `construction.rs`), unless it must go at once.
        // [tenants] A tenant goes alone: its building stands.
        if self.buildings.get(bid).is_some_and(|b| b.is_tenant()) {
            self.retire_tenant(bid, memory.map(str::to_string));
            return;
        }
        if self.buildings.get(bid).is_some_and(|b| !b.units.is_empty()) {
            self.evict_tenants(bid, "its building coming down");
        }
        if self.begin_demolition(bid, at, memory) {
            return;
        }
        let city = self.is_city_building(bid);
        // [r11-lot-memory] Gone at once (a car park, a civic structure):
        // the lot remembers it all the same.
        if at.is_none() {
            self.remember_demolished(bid, None);
        }
        // [r32-econ] Everyone leaves the one way (`empty_building`): the
        // displaced are counted, a notice on the home is done with, and
        // whoever was inside steps out at the door.
        self.empty_building(bid, memory.map(str::to_string), at);
        // [land] Its old key names nothing (or another lot) once the lots
        // are recut: only a building still on its lot frees it.
        let Some(lot) = self.buildings.get(bid).map(|b| if at.is_none() { b.lot } else { LotId::default() }) else { return };
        let freed = self.lots.get(lot).is_some_and(|l| l.building == Some(bid));
        let Some(b) = self.remove_building(bid, lot) else { return };
        // [free-placement] Its ground goes back to the plan.
        if freed && city {
            self.release_city_lot(lot, true);
        }
        if b.rail.is_some() {
            for f in self.facilities.values_mut() {
                if f.building == Some(bid) {
                    f.building = None;
                }
            }
            self.refresh_facility_cache();
        }
    }

    /// Someone loses their job: back to gig money, with a note if there is
    /// a story to it.
    pub(in crate::world) fn lay_off(&mut self, cid: CitizenId, memory: Option<String>) {
        let tick = self.clock.tick;
        if let Some(c) = self.citizens.get_mut(cid) {
            c.work = None;
            c.income = GIG_INCOME;
            if let Some(m) = memory {
                // [concerns] A shop going under hurts; a site crew moving on is routine.
                let s = if m.contains("shut down") { 0.6 } else { 0.15 };
                c.remember(tick, m);
                self.concerns.heard(cid, c, crate::concerns::Concern::Jobs, s);
            }
        }
    }

    /// [r33-fixes] (r31 review (j)) Someone leaving job `w` (for another,
    /// or let go: [r34-builders] one place for both), by the lay-off path:
    /// off its staff list (its wage bill and job slot no longer count them),
    /// out of work (`lay_off`, with `memory` if there is a story to it),
    /// their post given up and the old place's posts dealt again; someone
    /// at work (there, or out on its site) walks out now instead of staying
    /// on to the end of the shift.
    pub(in crate::world) fn leave_job(&mut self, id: CitizenId, w: BuildingId, memory: Option<String>) {
        if let Some(b) = self.buildings.get_mut(w) {
            b.workers.retain(|x| *x != id);
        }
        self.lay_off(id, memory);
        self.citizens[id].role = None;
        self.staff_roles_of(w);
        if self.citizens[id].inside.is_some() && matches!(self.citizens[id].activity, Activity::Working) {
            let out = self.leave_building(id);
            let tick = self.clock.tick;
            let c = &mut self.citizens[id];
            if let Some(p) = out {
                c.pos = p;
                c.prev_pos = p;
            }
            c.activity = Activity::Idle;
            c.next_decision_tick = tick + 1;
        }
    }

    /// Personal skill factor, fixed per person, spreading incomes within a job.
    pub(in crate::world) fn skill_of(seed: u64) -> f32 {
        0.75 + (seed % 1000) as f32 / 1000.0 * 0.6
    }

    /// [review] What a job at `work` pays someone with this seed: the wage
    /// times their skill (before any school bonus, `daily_services`).
    pub(in crate::world) fn base_income(work: &Building, seed: u64) -> f32 {
        work.wage() * Self::skill_of(seed)
    }

    /// A car taken off the road: its driver, or a bus's riders, stand there.
    pub(in crate::world) fn strand_car(&mut self, car: crate::traffic::Car) {
        use crate::vehicle::{CarEvent, CarPlace, Errand};
        // A truck taken off the road still delivers: the buyer already counts
        // the load as inbound and would never reorder it otherwise.
        // [r2-traffic] Not parts for a building site: a site starts on what
        // a truck brought, so its load is sent again (a road edit used to
        // drop every site's load on the spot: K6).
        if let Some(cargo) = car.cargo {
            if self.buildings.get(cargo.to).is_some_and(|b| b.construction.is_some()) && !crate::world::is_return_trip(&cargo) {
                self.queue_truck(crate::world::market::TruckOrigin::CityEdge, cargo, 6);
            } else {
                self.deliver(cargo);
            }
        }
        // [carlife] Trucks and vans are back at their base; private cars
        // park where they stood (cars on their way to be sold or out of
        // town are gone, as they were about to be).
        match car.errand {
            Errand::Haul { base: Some(b) } | Errand::Return(b) if self.buildings.contains_key(b) => {
                *self.vehicles.fleet_parked.entry(b).or_insert(0) += 1;
            }
            _ => {}
        }
        if car.cargo.is_some() {
            return;
        }
        if let Some(vid) = car.owned.filter(|v| self.vehicles.cars.contains_key(*v)) {
            match car.errand {
                // [carlife] Still the dealer's: parked here, fetched again.
                Errand::Sale(d) => {
                    let c = &mut self.vehicles.cars[vid];
                    c.owner = CitizenId::default();
                    c.dealer = Some(c.dealer.unwrap_or(d));
                    c.place = CarPlace::Driving(Default::default());
                    self.park_stranded(vid, car.pos);
                }
                Errand::Leave => self.drop_car(vid, CarEvent::Emigrated),
                _ => self.park_stranded(vid, car.pos),
            }
        }
        if let Some(bus) = &car.bus {
            for &p in &bus.passengers {
                if let Some(c) = self.citizens.get_mut(p) {
                    c.transit = None;
                }
                self.strand_driver(p, car.pos);
            }
        } else {
            self.strand_driver(car.citizen, car.pos);
        }
    }

    /// Whoever was in a vehicle that vanished (network rebuilt, bad save)
    /// stands where it was and decides again.
    pub(in crate::world) fn strand_driver(&mut self, cid: CitizenId, pos: Vec2) {
        // [ped-highway] Out of the vehicle onto the pavement, never the
        // carriageway of a highway or ramp.
        let pos = self.kerbside(pos);
        if let Some(c) = self.citizens.get_mut(cid) {
            c.pos = pos;
            c.inside = None;
            c.activity = Activity::Idle;
            c.pending_footfall.clear();
            c.next_decision_tick = self.clock.tick + 1;
        }
    }
}
