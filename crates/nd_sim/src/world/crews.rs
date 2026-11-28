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
    /// [r19-flagsS] (Harvey FL13) Cabs that left with one of their
    /// company's cab drivers at the wheel, and with a contract driver from
    /// out of town (no cab driver of the company's on shift and free).
    pub cabs_crewed: u32,
    pub cabs_contract: u32,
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
    /// [r19-flagsS] (Harvey FL13) The cab driver named for each cab on the
    /// road: one of its company's cab drivers on shift. Kept apart from
    /// `drivers` (they stay at the yard on the sim's books: a ride-along
    /// changed the society demo's numbers), for the cards only.
    pub cabs: BTreeMap<CarId, CitizenId>,
    /// [r19-flagsS] (Harvey FL21) Lorries that drove into their firm's own
    /// yard today and yesterday (off the map: no truck lot with room near),
    /// by firm.
    pub home_today: BTreeMap<BuildingId, u16>,
    pub home_yesterday: BTreeMap<BuildingId, u16>,
    /// The truck yard each firm parks its fleet at: one it opened, or a
    /// truck lot near it whose bays it rents (firm -> yard).
    pub truck_yards: BTreeMap<BuildingId, BuildingId>,
}

/// [r19-flagsS] (FL21) Lorries a firm sends into its own yard in a day
/// before it opens a truck yard for them nearby.
pub const TRUCK_YARD_AFTER: u16 = 4;
/// [r19-flagsS] (FL21) How far from the firm its truck yard may be (an
/// industrial plot first, else a commercial one): its lorries drive there
/// instead of home (`drive_lorry_on`).
pub const TRUCK_YARD_REACH: f32 = 1200.0;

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
        self.release_cab_drivers();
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
        self.open_truck_yards();
        let c = &mut self.economy.crews;
        c.yesterday = std::mem::take(&mut c.today);
        c.home_yesterday = std::mem::take(&mut c.home_today);
        let buildings = &self.buildings;
        c.truck_yards.retain(|f, y| buildings.contains_key(*y) && buildings.contains_key(*f));
    }

    /// [r19-flagsS] (Harvey FL21: "if it has a bunch of trucks why didn't it
    /// buy out the land behind it and make a parking lot, or buy another
    /// part of town to park its trucks") At midnight every firm that sent
    /// `TRUCK_YARD_AFTER` or more lorries into its own yard today rents the
    /// bays of a truck lot with room within `FLEET_REACH` of it; the one
    /// that sent the most with no such lot opens a truck yard
    /// (a fleet lot) on the nearest free industrial plot within
    /// `TRUCK_YARD_REACH` (else a commercial one): its lorries park there in
    /// sight from then on (`drive_lorry_on` sends them to it before any
    /// other lot or their firm). One a night.
    fn open_truck_yards(&mut self) {
        let mut firms: Vec<(u16, BuildingId)> = self.economy.crews.home_today.iter().filter(|(_, n)| **n >= TRUCK_YARD_AFTER).map(|(b, n)| (*n, *b)).collect();
        firms.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        for (n, firm) in firms {
            if self.economy.crews.truck_yards.contains_key(&firm) {
                continue;
            }
            let Some(at) = self.building_lot(firm).map(|l| l.center) else { continue };
            // A truck lot with room near the firm (its lorries came home
            // from deliveries too far from it): it rents bays there.
            if let Some(lot) = self.fleet_lot_with_room(at, super::industry::FLEET_REACH) {
                self.economy.crews.truck_yards.insert(firm, lot);
                continue;
            }
            let lot = self
                .lots
                .iter()
                .filter(|(id, l)| matches!(l.land_use, LandUse::Industrial | LandUse::Commercial) && l.building.is_none() && l.usable() && l.car_access() && l.area() >= crate::taxi::YARD_MIN_AREA && l.center.distance(at) <= TRUCK_YARD_REACH && self.lot_free_for(*id, super::SiteRule::STREET))
                .map(|(id, l)| (l.land_use != LandUse::Industrial, l.center.distance(at), id))
                .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)))
                .map(|x| x.2);
            let Some(lot) = lot else { continue };
            let firm_name = self.buildings.get(firm).map_or(String::new(), |b| crate::names::trading_name(&b.name).to_string());
            let Some(yard) = self.build_on_named(lot, Some(BusinessKind::FleetLot), Some(format!("{firm_name} Truck Yard"))) else { continue };
            if self.buildings.get(yard).and_then(|b| b.business.as_ref()).is_none_or(|z| z.kind != BusinessKind::FleetLot) {
                continue;
            }
            if let Some(z) = self.buildings.get_mut(yard).and_then(|b| b.business.as_mut()) {
                z.origin = Some(format!("Opened by {firm_name} for its lorries: {n} of them drove into its own yard in a day, with no truck lot near."));
            }
            self.economy.crews.truck_yards.insert(firm, yard);
            break;
        }
    }

    /// [r19-flagsS] (FL21) A lorry drove into its firm's own yard (off the
    /// map).
    pub(super) fn lorry_home(&mut self, firm: BuildingId) {
        *self.economy.crews.home_today.entry(firm).or_default() += 1;
    }

    /// [r19-flagsS] (FL21) The truck yard a firm opened for its lorries.
    pub fn truck_yard_of(&self, firm: BuildingId) -> Option<BuildingId> {
        self.economy.crews.truck_yards.get(&firm).copied()
    }

    /// [r19-flagsS] (Harvey FL13: "taxis need a business they are working
    /// for and a person who works driving it") A cab just on the road is
    /// named to one of its company's cab drivers on shift and free (in
    /// `Crews::cabs`, for the cards: they stay at the yard on the sim's
    /// books); with none, a contract driver from out of town drives it
    /// (counted).
    pub(super) fn crew_cab(&mut self, car: CarId, company: BuildingId) {
        let taken: BTreeSet<CitizenId> = self.economy.crews.cabs.values().chain(self.economy.crews.drivers.values()).copied().collect();
        let hour = self.clock.hour() as u8;
        let pick = self.buildings.get(company).and_then(|b| {
            b.workers.iter().copied().find(|&cid| {
                self.citizens.get(cid).is_some_and(|c| {
                    c.work == Some(company) && c.inside == Some(company) && matches!(c.activity, Activity::Working) && !c.asleep && !taken.contains(&cid) && c.role == Some(roles::Role::CabDriver) && b.shift_of(c.seed, c.role).contains(hour)
                })
            })
        });
        match pick {
            Some(cid) => {
                self.economy.crews.cabs.insert(car, cid);
                self.economy.crews.today.cabs_crewed += 1;
            }
            None => self.economy.crews.today.cabs_contract += 1,
        }
    }

    /// [r19-flagsS] A cab's named driver goes off it when the cab leaves
    /// the road, or their shift (or their job) ends: a contract driver
    /// from out of town takes the wheel for the rest of its run.
    fn release_cab_drivers(&mut self) {
        if self.economy.crews.cabs.is_empty() {
            return;
        }
        let hour = self.clock.hour() as u8;
        let (cars, citizens, buildings) = (&self.traffic.cars, &self.citizens, &self.buildings);
        self.economy.crews.cabs.retain(|car, cid| {
            let on_road = cars.get(*car).is_some_and(|c| matches!(c.errand, crate::vehicle::Errand::Taxi(_)));
            on_road && citizens.get(*cid).is_some_and(|c| matches!(c.activity, Activity::Working) && c.work.and_then(|w| buildings.get(w)).is_some_and(|b| b.shift_of(c.seed, c.role).contains(hour)))
        });
    }

    /// [r19-flagsS] The cab driver named for cab `car`.
    pub fn cab_driver(&self, car: CarId) -> Option<CitizenId> {
        self.economy.crews.cabs.get(&car).copied().filter(|c| self.citizens.contains_key(*c))
    }

    /// [r19-flagsS] The cab citizen `id` is named as driving.
    pub fn cab_of_driver(&self, id: CitizenId) -> Option<CarId> {
        self.economy.crews.cabs.iter().find(|(_, c)| **c == id).map(|(car, _)| *car)
    }

    /// [r19-flagsS] "driving cab 3 for Neon Cabs, picking up Mira Diallo",
    /// for a cab driver at the wheel.
    fn cab_driving_line(&self, car: CarId) -> Option<String> {
        let crate::vehicle::Errand::Taxi(cab) = self.traffic.cars.get(car)?.errand else { return None };
        let c = self.taxis.cabs.get(cab)?;
        let firm = self.buildings.get(c.company).map_or("the cab company".to_string(), |b| b.name.clone());
        let name = |r: CitizenId| self.citizens.get(r).map_or("a fare".to_string(), |p| p.name.clone());
        let doing = match c.job {
            crate::taxi::CabJob::Pickup { rider } => format!("picking up {}", name(rider)),
            crate::taxi::CabJob::Fare { rider, .. } => format!("carrying {}", name(rider)),
            crate::taxi::CabJob::ToYard => "going back to the yard".to_string(),
            crate::taxi::CabJob::Leaving => "taking it out of town, sold".to_string(),
            _ => "looking for a fare".to_string(),
        };
        Some(format!("driving cab {} for {firm}, {doing}", c.number))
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
        if let Some(cab) = self.cab_of_driver(id) {
            return self.cab_driving_line(cab);
        }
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
