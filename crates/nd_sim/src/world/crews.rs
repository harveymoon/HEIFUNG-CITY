//! [r19-staff] Trucks have drivers, and driving is a job.
//!
//! A firm that runs lorries and vans (a works, a farm, a cargo hub, a port,
//! a freight yard, a builders' merchant ...) employs drivers (the role
//! `TruckDriver` or `DeliveryDriver` in its staff mix, `crate::roles`). A
//! lorry leaving with a load takes a driver on shift from the firm whose
//! load it is (`Cargo::from`): the driver is at work, riding in the cab
//! (their position follows the lorry, so selecting them finds it), and
//! their pane says what they are driving where. When the lorry is off the
//! road (parked at a lot, back in the yard, standing in a depot's bay) the
//! driver is back at the firm.
//!
//! No driver on shift: the load waits at the yard (`freight_queue`, tried
//! again every `DRIVER_RETRY` minutes) and the firm's pane says why. A load
//! held `DRIVER_WAIT_MAX` minutes goes with an agency driver from out of
//! town, counted (`CrewDay::agency`), so a city short of workers shows it
//! as a staffing problem and its shops still get stocked. A firm with no
//! staff at all sends a haulier at once (counted the same way). Lorries
//! put on the road by other systems (container rigs, lorries leaving a
//! truck lot) take a driver on shift when one is free, else an agency one.
//!
//! Drivers are skipped by the citizens' decisions while they drive
//! (`step_citizens`), so a shift that ends mid-round ends at the yard.

use super::market::TruckOrigin;
use super::*;
use crate::roles::{self, Workplace};
use std::collections::BTreeSet;

/// Minutes between tries for a driver for a held load.
pub const DRIVER_RETRY: u64 = 10;
/// Minutes a load waits for a driver of the firm's own before an agency
/// driver takes it.
pub const DRIVER_WAIT_MAX: u64 = 120;
/// Minutes a load waits for a driver before a colleague on shift (a
/// warehouse worker, a machine operator) covers the run.
pub const COVER_AFTER: u64 = 30;

/// One day's driving.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CrewDay {
    /// Lorries that set off with a driver of the firm's own.
    pub crewed: u32,
    /// Lorries that went with an agency driver (no driver of the firm's
    /// own on shift, or a firm with no staff at all).
    pub agency: u32,
    /// Loads held at the yard for want of a driver (each counted once).
    pub held: u32,
    /// Of `agency`: loads that waited `DRIVER_WAIT_MAX` for one of the
    /// firm's own; firms with no staff at all; lorries put on the road by
    /// other systems (container rigs, lorries off a truck lot) with nobody
    /// of the firm's on shift.
    pub agency_waited: u32,
    pub agency_unstaffed: u32,
    pub agency_on_road: u32,
    /// Of `crewed`: runs a colleague on shift covered (no driver of the
    /// firm's on shift).
    pub covered: u32,
}

/// Who drives what.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Crews {
    /// The driver at the wheel of each crewed lorry.
    pub drivers: BTreeMap<CarId, CitizenId>,
    /// Lorries driven by an agency driver from out of town.
    pub agency: BTreeSet<CarId>,
    pub today: CrewDay,
    pub yesterday: CrewDay,
}

/// A driver for a firm's load.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DriverPick {
    Driver(CitizenId),
    /// Staff, but no driver of theirs on shift and free.
    NoneOnShift,
    /// Not a firm of the city's, or one with no staff at all.
    NotAFirm,
}

/// Who takes a load that is about to set off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Crew {
    Driver(CitizenId),
    Agency,
    /// An import or a lorry nobody in the city employs.
    Outsider,
}

/// A truck's owner, for the inspector.
#[derive(Clone, Debug, PartialEq)]
pub struct TruckOwner {
    pub firm: BuildingId,
    pub name: String,
    /// What the firm is ("parts fab", "cargo hub", "shipping port").
    pub kind: String,
    /// The company behind it, when it is part of one (its fleet name).
    pub company: Option<String>,
    /// Its lorries on the road (and in depot bays), and parked at lots.
    pub on_road: usize,
    pub parked: usize,
    /// Its driver posts and how many are filled.
    pub driver_posts: u16,
    pub drivers: u16,
}

impl World {
    /// Drivers at the wheel now.
    fn driving_set(&self) -> BTreeSet<CitizenId> {
        self.economy.crews.drivers.values().copied().collect()
    }

    /// A driver on shift at `firm` and free: one holding a driver's role
    /// where the place has driver posts, else anyone on shift (the baker
    /// takes the van).
    pub fn pick_driver(&self, firm: BuildingId) -> DriverPick {
        self.pick_driver_with(firm, &self.driving_set(), false).0
    }

    /// A driver for `firm`, and whether it is a colleague covering (only
    /// when `cover`: anyone on shift will do once no driver is).
    fn pick_driver_with(&self, firm: BuildingId, driving: &BTreeSet<CitizenId>, cover: bool) -> (DriverPick, bool) {
        let p = self.pick_driver_role(firm, driving, true);
        match p {
            DriverPick::NoneOnShift if cover => match self.pick_driver_role(firm, driving, false) {
                DriverPick::Driver(c) => (DriverPick::Driver(c), true),
                other => (other, false),
            },
            other => (other, false),
        }
    }

    fn pick_driver_role(&self, firm: BuildingId, driving: &BTreeSet<CitizenId>, by_role: bool) -> DriverPick {
        let Some(b) = self.buildings.get(firm) else { return DriverPick::NotAFirm };
        if b.workers.is_empty() {
            return DriverPick::NotAFirm;
        }
        let posts = by_role && roles::has_drivers(Workplace::of(b));
        for &cid in &b.workers {
            let Some(c) = self.citizens.get(cid) else { continue };
            if c.work != Some(firm) || c.inside != Some(firm) || !matches!(c.activity, Activity::Working) || c.asleep || driving.contains(&cid) {
                continue;
            }
            if posts && !c.role.is_some_and(|r| r.drives_trucks()) {
                continue;
            }
            return DriverPick::Driver(cid);
        }
        DriverPick::NoneOnShift
    }

    /// The crew for a load about to leave `origin`; `None` when it is held
    /// at the yard for a driver (queued again; `held` is the tick it was
    /// first held, 0 when it never was).
    pub(super) fn crew_for_load(&mut self, origin: TruckOrigin, cargo: Cargo, color: u8, held: u64) -> Option<Crew> {
        let TruckOrigin::Building(from) = origin else { return Some(Crew::Outsider) };
        let tick = self.clock.tick;
        let cover = held > 0 && tick.saturating_sub(held) >= COVER_AFTER;
        let (pick, covered) = self.pick_driver_with(cargo.from, &self.driving_set(), cover);
        match pick {
            DriverPick::Driver(c) => {
                if covered {
                    self.economy.crews.today.covered += 1;
                }
                Some(Crew::Driver(c))
            }
            DriverPick::NotAFirm if self.buildings.get(cargo.from).is_some_and(|b| b.jobs > 0) => {
                self.economy.crews.today.agency_unstaffed += 1;
                Some(Crew::Agency)
            }
            DriverPick::NotAFirm => Some(Crew::Outsider),
            DriverPick::NoneOnShift => {
                let since = if held == 0 { tick } else { held };
                if tick.saturating_sub(since) >= DRIVER_WAIT_MAX {
                    self.economy.crews.today.agency_waited += 1;
                    return Some(Crew::Agency);
                }
                if held == 0 {
                    self.economy.crews.today.held += 1;
                }
                self.freight_queue.push(super::delivery_hours::QueuedTruck { due: tick + DRIVER_RETRY, from: Some(from), cargo, color, held: since.max(1) });
                None
            }
        }
    }

    /// Put the crew in lorry `car`, just on the road.
    pub(super) fn crew_truck(&mut self, car: CarId, crew: Crew) {
        match crew {
            Crew::Driver(c) => self.board_truck(car, c),
            Crew::Agency => {
                self.economy.crews.agency.insert(car);
                self.economy.crews.today.agency += 1;
            }
            Crew::Outsider => {}
        }
    }

    fn board_truck(&mut self, car: CarId, cid: CitizenId) {
        let Some(pos) = self.traffic.cars.get(car).map(|c| (c.pos, c.heading)) else { return };
        self.economy.crews.drivers.insert(car, cid);
        self.economy.crews.today.crewed += 1;
        if let Some(c) = self.citizens.get_mut(cid) {
            c.pos = pos.0;
            c.prev_pos = pos.0;
            c.heading = pos.1;
        }
    }

    fn release_driver(&mut self, car: CarId, cid: CitizenId) {
        self.economy.crews.drivers.remove(&car);
        let at = self.citizens.get(cid).and_then(|c| c.inside).and_then(|b| self.building_entrance(b));
        if let (Some(c), Some(p)) = (self.citizens.get_mut(cid), at) {
            c.pos = p;
            c.prev_pos = p;
        }
    }

    /// Drivers whose lorry left the road (or stands in a bay), or who are
    /// no longer at work, are let go. [bike-parking] Also at the end of the
    /// tick (`tick`), so a driver whom a later step took off work that tick
    /// (a trip, a lift) is not left on the lorry.
    pub(super) fn drop_drivers_off_work(&mut self) {
        let gone: Vec<(CarId, CitizenId)> = self
            .economy
            .crews
            .drivers
            .iter()
            .filter(|(car, cid)| {
                let on_road = self.traffic.cars.get(**car).is_some_and(|c| c.cargo.is_some() && !c.bay);
                let at_work = self.citizens.get(**cid).is_some_and(|c| c.work.is_some() && matches!(c.activity, Activity::Working));
                !(on_road && at_work)
            })
            .map(|(a, b)| (*a, *b))
            .collect();
        for (car, cid) in gone {
            self.release_driver(car, cid);
        }
    }

    /// Every tick: drivers off lorries that left the road (or that stand in
    /// a depot's bay) are back at the firm; the rest ride along; lorries
    /// put on the road elsewhere take a driver on shift (every few ticks).
    pub(super) fn step_crews(&mut self) {
        self.drop_drivers_off_work();
        for (car, cid) in &self.economy.crews.drivers {
            if let (Some(v), Some(c)) = (self.traffic.cars.get(*car), self.citizens.get_mut(*cid)) {
                c.prev_pos = c.pos;
                c.pos = v.pos;
                c.heading = v.heading;
            }
        }
        let cars = &self.traffic.cars;
        self.economy.crews.agency.retain(|id| cars.get(*id).is_some_and(|c| c.cargo.is_some() && !c.bay));
        if self.clock.tick % 5 != 0 {
            return;
        }
        let crews = &self.economy.crews;
        let fresh: Vec<(CarId, BuildingId)> = self
            .traffic
            .cars
            .iter()
            .filter(|(id, c)| c.cargo.is_some() && !c.bay && c.bus.is_none() && !crews.drivers.contains_key(id) && !crews.agency.contains(id))
            .filter_map(|(id, c)| c.cargo.map(|g| (id, g.from)))
            .filter(|(_, from)| self.buildings.contains_key(*from))
            .collect();
        if fresh.is_empty() {
            return;
        }
        let mut driving = self.driving_set();
        for (car, firm) in fresh {
            match self.pick_driver_with(firm, &driving, true) {
                (DriverPick::Driver(c), covered) => {
                    driving.insert(c);
                    if covered {
                        self.economy.crews.today.covered += 1;
                    }
                    self.board_truck(car, c);
                }
                (DriverPick::NoneOnShift, _) => {
                    self.economy.crews.today.agency_on_road += 1;
                    self.crew_truck(car, Crew::Agency);
                }
                (DriverPick::NotAFirm, _) if self.buildings.get(firm).is_some_and(|b| b.jobs > 0) => {
                    self.economy.crews.today.agency_unstaffed += 1;
                    self.crew_truck(car, Crew::Agency);
                }
                (DriverPick::NotAFirm, _) => {}
            }
        }
    }

    /// Midnight: the day's driving rolls over.
    pub(super) fn daily_crews(&mut self) {
        let c = &mut self.economy.crews;
        c.yesterday = std::mem::take(&mut c.today);
    }

    /// The driver at the wheel of lorry `car`.
    pub fn truck_driver(&self, car: CarId) -> Option<CitizenId> {
        self.economy.crews.drivers.get(&car).copied().filter(|c| self.citizens.contains_key(*c))
    }

    /// Driven by an agency driver from out of town.
    pub fn truck_has_agency_driver(&self, car: CarId) -> bool {
        self.economy.crews.agency.contains(&car)
    }

    /// The lorry citizen `id` is driving, if any.
    pub fn truck_of_driver(&self, id: CitizenId) -> Option<CarId> {
        self.economy.crews.drivers.iter().find(|(_, c)| **c == id).map(|(car, _)| *car)
    }

    /// Loads waiting at a yard for a driver now (all firms, or `firm`'s).
    pub fn loads_waiting_for_driver(&self, firm: Option<BuildingId>) -> usize {
        self.freight_queue.iter().filter(|q| q.held > 0 && firm.is_none_or(|f| q.cargo.from == f)).count()
    }

    /// Why `firm`'s loads wait, for its pane: "2 loads waiting at the yard:
    /// no truck driver on shift (1 of 3 driver posts filled)".
    pub fn driver_shortage(&self, firm: BuildingId) -> Option<String> {
        let n = self.loads_waiting_for_driver(Some(firm));
        if n == 0 {
            return None;
        }
        let lines = self.staff_lines(firm);
        let posts: u16 = lines.iter().filter(|l| l.role.drives_trucks()).map(|l| l.posts).sum();
        let filled: u16 = lines.iter().filter(|l| l.role.drives_trucks()).map(|l| l.filled).sum();
        let loads = if n == 1 { "1 load waits".to_string() } else { format!("{n} loads wait") };
        Some(if posts == 0 {
            format!("{loads} at the yard: nobody on shift to drive")
        } else if filled == 0 {
            format!("{loads} at the yard: no drivers hired ({posts} driver post{} open)", if posts == 1 { "" } else { "s" })
        } else {
            format!("{loads} at the yard: no driver on shift ({filled} of {posts} driver posts filled)")
        })
    }

    /// The firm a lorry works for, its fleet and its drivers.
    pub fn truck_owner(&self, car: CarId) -> Option<TruckOwner> {
        let firm = self.traffic.cars.get(car)?.cargo?.from;
        let b = self.buildings.get(firm)?;
        let kind = if let Some(z) = &b.business {
            z.kind.label().to_string()
        } else if let Some(s) = b.service {
            s.kind.label().to_string()
        } else if let Some(p) = b.port {
            p.label().to_string()
        } else if let Some(r) = &b.rail {
            r.kind.label().to_string()
        } else {
            b.land_use.label().to_lowercase()
        };
        let fleet = self.fleet_name(firm);
        let company = Some(fleet.as_str().to_string()).filter(|n| !n.is_empty() && *n != crate::names::trading_name(&b.name));
        let on_road = self.traffic.cars.values().filter(|c| c.cargo.is_some_and(|g| g.from == firm)).count();
        let parked = self.buildings.values().filter_map(|x| x.business.as_ref()).filter(|z| z.kind.is_truck_lot()).map(|z| z.fleet_log.iter().filter(|l| l.home == firm).count()).sum();
        let lines = self.staff_lines(firm);
        let driver_posts = lines.iter().filter(|l| l.role.drives_trucks()).map(|l| l.posts).sum();
        let drivers = lines.iter().filter(|l| l.role.drives_trucks()).map(|l| l.filled).sum();
        Some(TruckOwner { firm, name: b.name.clone(), kind, company, on_road, parked, driver_posts, drivers })
    }

    /// "driving the delivery truck for Vantage Freight, carrying 12 pallets
    /// of parts to Nova Foods", for a driver at the wheel.
    pub fn driving_line(&self, id: CitizenId) -> Option<String> {
        let car = self.truck_of_driver(id)?;
        let v = self.traffic.cars.get(car)?;
        let cargo = v.cargo?;
        let firm = self.buildings.get(cargo.from).map_or("the firm".to_string(), |b| b.name.clone());
        let to = self.buildings.get(cargo.to).map(|b| b.name.clone());
        let what = if v.model.body == crate::vehicle::BodyType::DeliveryVan { "delivery van" } else { "delivery truck" };
        Some(if super::industry::is_return_trip(&cargo) {
            match to {
                Some(t) if cargo.to == cargo.from => format!("driving the empty {what} back to {t}"),
                Some(t) => format!("driving the empty {what} for {firm} back to {t}"),
                None => format!("driving the empty {what} for {firm} out of town"),
            }
        } else {
            let load = crate::catalogue::describe_load(&self.load_manifest(&cargo));
            format!("driving the {what} for {firm}, carrying {load} to {}", to.unwrap_or_else(|| "out of town".into()))
        })
    }
}
