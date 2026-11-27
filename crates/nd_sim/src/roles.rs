//! [r19-staff] Job titles. Every worker holds a role at their workplace
//! ("Truck driver at Vantage Freight", "Cashier at Nova Foods"), and every
//! workplace has a staff mix: how many of its jobs are each role, chosen by
//! the kind of place (a grocer's cashiers and shelf stackers, a cargo hub's
//! drivers, crane operators and dispatchers, a school's teachers and head)
//! and its size.
//!
//! The mix is a sequence of slots (`slot_roles`): the first few are the
//! roles a place cannot open without (a grocer's first cashier, a works'
//! first driver), then the rest by weight, so a half-staffed place has the
//! right half. Hiring fills the open slots in that order, and the most
//! experienced of the new hires take the senior ones (`seniority`, by age
//! and ambition). A role once held is kept while the place still has a slot
//! for it, so nobody is moved round when a colleague leaves.
//!
//! Pure functions here; the world keeps the roles in step in
//! `world/staff.rs`. Old saves get their roles on load, the same way.

use serde::{Deserialize, Serialize};

use crate::buildings::Building;
use crate::market::BusinessKind;
use crate::services::ServiceKind;

/// A job title. Appended only: saves store the variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Role {
    // Shops
    Cashier,
    ShelfStacker,
    ShopAssistant,
    StoreManager,
    Pharmacist,
    Butcher,
    // Food and drink
    Cook,
    Waiter,
    KitchenPorter,
    Baker,
    Barista,
    Bartender,
    RestaurantManager,
    // Going out
    Usher,
    Bouncer,
    Performer,
    VenueManager,
    Trainer,
    Receptionist,
    Housekeeper,
    HotelManager,
    // Offices
    Clerk,
    Analyst,
    Manager,
    // Works and farms
    MachineOperator,
    Technician,
    Engineer,
    ShiftSupervisor,
    PlantManager,
    FarmHand,
    FarmManager,
    Miner,
    // Logistics
    TruckDriver,
    DeliveryDriver,
    CraneOperator,
    WarehouseWorker,
    Dispatcher,
    DepotManager,
    Docker,
    // Vehicles and garages
    Mechanic,
    Salesperson,
    CabDriver,
    TowDriver,
    BinCollector,
    ParkingAttendant,
    // Building
    SiteWorker,
    Tradesperson,
    Foreman,
    // Arts
    Artist,
    Curator,
    Guide,
    Attendant,
    // The water
    Fisher,
    Deckhand,
    Skipper,
    // The city's services
    PoliceOfficer,
    Detective,
    PoliceChief,
    Firefighter,
    FireChief,
    Nurse,
    Doctor,
    Paramedic,
    Teacher,
    TeachingAssistant,
    HeadTeacher,
    Lecturer,
    Professor,
    CallTaker,
    PrisonGuard,
    Warden,
    ParkingOfficer,
    DronePilot,
    GroundCrew,
    // Transport
    BusDriver,
    TrainDriver,
    StationStaff,
    FerryCrew,
    AirTrafficController,
    CheckInAgent,
    SecurityGuard,
    CableOperator,
    PlantOperator,
    Sorter,
}

impl Role {
    pub fn label(self) -> &'static str {
        use Role::*;
        match self {
            Cashier => "Cashier",
            ShelfStacker => "Shelf stacker",
            ShopAssistant => "Shop assistant",
            StoreManager => "Store manager",
            Pharmacist => "Pharmacist",
            Butcher => "Butcher",
            Cook => "Cook",
            Waiter => "Waiter",
            KitchenPorter => "Kitchen porter",
            Baker => "Baker",
            Barista => "Barista",
            Bartender => "Bartender",
            RestaurantManager => "Restaurant manager",
            Usher => "Usher",
            Bouncer => "Bouncer",
            Performer => "Performer",
            VenueManager => "Venue manager",
            Trainer => "Trainer",
            Receptionist => "Receptionist",
            Housekeeper => "Housekeeper",
            HotelManager => "Hotel manager",
            Clerk => "Clerk",
            Analyst => "Analyst",
            Manager => "Manager",
            MachineOperator => "Machine operator",
            Technician => "Technician",
            Engineer => "Engineer",
            ShiftSupervisor => "Shift supervisor",
            PlantManager => "Plant manager",
            FarmHand => "Farm hand",
            FarmManager => "Farm manager",
            Miner => "Miner",
            TruckDriver => "Truck driver",
            DeliveryDriver => "Delivery driver",
            CraneOperator => "Crane operator",
            WarehouseWorker => "Warehouse worker",
            Dispatcher => "Dispatcher",
            DepotManager => "Depot manager",
            Docker => "Docker",
            Mechanic => "Mechanic",
            Salesperson => "Salesperson",
            CabDriver => "Cab driver",
            TowDriver => "Tow truck driver",
            BinCollector => "Bin collector",
            ParkingAttendant => "Parking attendant",
            SiteWorker => "Site worker",
            Tradesperson => "Tradesperson",
            Foreman => "Foreman",
            Artist => "Artist",
            Curator => "Curator",
            Guide => "Guide",
            Attendant => "Attendant",
            Fisher => "Fisher",
            Deckhand => "Deckhand",
            Skipper => "Skipper",
            PoliceOfficer => "Police officer",
            Detective => "Detective",
            PoliceChief => "Police chief",
            Firefighter => "Firefighter",
            FireChief => "Fire chief",
            Nurse => "Nurse",
            Doctor => "Doctor",
            Paramedic => "Paramedic",
            Teacher => "Teacher",
            TeachingAssistant => "Teaching assistant",
            HeadTeacher => "Head teacher",
            Lecturer => "Lecturer",
            Professor => "Professor",
            CallTaker => "911 call taker",
            PrisonGuard => "Prison guard",
            Warden => "Warden",
            ParkingOfficer => "Parking officer",
            DronePilot => "Drone pilot",
            GroundCrew => "Ground crew",
            BusDriver => "Bus driver",
            TrainDriver => "Train driver",
            StationStaff => "Station staff",
            FerryCrew => "Ferry crew",
            AirTrafficController => "Air traffic controller",
            CheckInAgent => "Check-in agent",
            SecurityGuard => "Security guard",
            CableOperator => "Cable car operator",
            PlantOperator => "Plant operator",
            Sorter => "Sorter",
        }
    }

    /// The API key: the label in snake case ("truck_driver").
    pub fn key(self) -> String {
        self.label().to_lowercase().replace([' ', '-'], "_")
    }

    /// Drives the firm's lorries and vans (`world/crews.rs`).
    pub fn drives_trucks(self) -> bool {
        matches!(self, Role::TruckDriver | Role::DeliveryDriver)
    }

    /// How senior the post is, `0..=3`: the most experienced of a batch of
    /// new hires take the senior posts first.
    pub fn seniority(self) -> u8 {
        use Role::*;
        match self {
            StoreManager | RestaurantManager | VenueManager | HotelManager | Manager | PlantManager | FarmManager | DepotManager | PoliceChief | FireChief | HeadTeacher | Professor | Warden => 3,
            Pharmacist | Engineer | ShiftSupervisor | Foreman | Doctor | Detective | Curator | Skipper | Analyst | Dispatcher | AirTrafficController | Lecturer => 2,
            Cashier | ShelfStacker | KitchenPorter | Usher | Housekeeper | FarmHand | WarehouseWorker | BinCollector | Sorter | Attendant | Deckhand | TeachingAssistant | ParkingAttendant | Waiter | SiteWorker => 0,
            _ => 1,
        }
    }
}

/// The kind of workplace, for its staff mix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Workplace {
    Shop,
    Grocer,
    Pharmacy,
    Kitchen,
    Bakery,
    Cafe,
    Bar,
    Show,
    Gym,
    Hotel,
    Office,
    Works,
    Farm,
    Mine,
    Logistics,
    Merchant,
    Builder,
    Site,
    Garage,
    Dealer,
    Taxi,
    Tow,
    Trash,
    Studio,
    Gallery,
    Marina,
    Fishing,
    Parking,
    FoodTruck,
    Police,
    Fire,
    Health,
    School,
    University,
    Dispatch,
    Jail,
    TrashDepot,
    Vertiport,
    Enforcement,
    Attraction,
    WasteWorks,
    Port,
    FerryTerminal,
    Power,
    Airport,
    FreightYard,
    Station,
    BusDepot,
    Cable,
}

impl Workplace {
    /// The workplace a building is (its business, service, port, plant ...).
    pub fn of(b: &Building) -> Workplace {
        if b.construction.is_some() {
            return Workplace::Site;
        }
        if let Some(s) = b.service {
            return Self::of_service(s.kind);
        }
        if let Some(p) = b.port {
            use crate::ports::PortKind;
            return match p {
                PortKind::ShippingPort => Workplace::Port,
                PortKind::FerryTerminal => Workplace::FerryTerminal,
                PortKind::MarinaSmall | PortKind::MarinaLarge => Workplace::Marina,
                _ => Workplace::Fishing,
            };
        }
        if b.airport.is_some() {
            return Workplace::Airport;
        }
        if b.plant.is_some() || b.battery.is_some() {
            return Workplace::Power;
        }
        if let Some(r) = &b.rail {
            return match r.kind {
                crate::rail::RailFacility::FreightYard => Workplace::FreightYard,
                _ => Workplace::Station,
            };
        }
        if b.depot {
            return Workplace::BusDepot;
        }
        if b.metro {
            return Workplace::Station;
        }
        if b.cable {
            return Workplace::Cable;
        }
        match b.business.as_ref().map(|z| z.kind) {
            Some(k) => Self::of_business(k),
            None => Workplace::Office,
        }
    }

    pub fn of_service(k: ServiceKind) -> Workplace {
        use ServiceKind as S;
        match k {
            S::Police => Workplace::Police,
            S::Fire => Workplace::Fire,
            S::Health => Workplace::Health,
            S::School => Workplace::School,
            S::University => Workplace::University,
            S::Dispatch => Workplace::Dispatch,
            S::Jail => Workplace::Jail,
            S::TrashDepot => Workplace::TrashDepot,
            S::Vertiport => Workplace::Vertiport,
            S::ParkingEnforcement => Workplace::Enforcement,
            S::Landfill | S::Incinerator | S::RecyclingPlant | S::TransferStation => Workplace::WasteWorks,
            _ => Workplace::Attraction,
        }
    }

    pub fn of_business(k: BusinessKind) -> Workplace {
        use BusinessKind as K;
        match k {
            K::Grocery | K::FishMarket => Workplace::Grocer,
            K::Pharmacy => Workplace::Pharmacy,
            K::GadgetShop | K::Bookshop | K::BikeShop | K::ClothesShop => Workplace::Shop,
            K::Bakery => Workplace::Bakery,
            K::Cafe | K::BubbleTea => Workplace::Cafe,
            K::SeafoodRestaurant | K::Diner | K::NoodleBar | K::PizzaPlace | K::FastFood | K::FoodHall | K::StreetFood | K::FineDining | K::PierRestaurant => Workplace::Kitchen,
            K::Venue | K::Bar | K::KaraokeBox | K::BeachBar | K::ComedyClub => Workplace::Bar,
            K::Cinema | K::Theatre | K::ConcertHall | K::BowlingAlley | K::Arcade | K::GolfRange => Workplace::Show,
            K::Gym => Workplace::Gym,
            K::Hotel | K::BeachResort => Workplace::Hotel,
            K::Office => Workplace::Office,
            K::Parking => Workplace::Parking,
            K::ContainerYard | K::FleetLot | K::CargoHub | K::FreightForwarder | K::FashionWholesaler => Workplace::Logistics,
            K::BuildersMerchant => Workplace::Merchant,
            K::Contractor => Workplace::Builder,
            K::Mechanic => Workplace::Garage,
            K::CarDealer => Workplace::Dealer,
            K::TaxiCompany => Workplace::Taxi,
            K::TowYard => Workplace::Tow,
            K::TrashCompany => Workplace::Trash,
            K::ArtStudio => Workplace::Studio,
            K::Gallery => Workplace::Gallery,
            K::Marina | K::BoatRental => Workplace::Marina,
            K::Fishery | K::FishingPort => Workplace::Fishing,
            K::FoodTruck => Workplace::FoodTruck,
            K::VertFarm | K::GrainFarm | K::CowFarm | K::ChickenFarm | K::Feedlot => Workplace::Farm,
            K::StripMine | K::Quarry | K::OilWell => Workplace::Mine,
            _ => Workplace::Works,
        }
    }

    /// The roles a place opens with, in order, and the weights of the rest.
    fn template(self) -> (&'static [Role], &'static [(Role, u16)]) {
        use Role::*;
        match self {
            Workplace::Shop => (&[ShopAssistant, Cashier, StoreManager], &[(ShopAssistant, 40), (Cashier, 30), (ShelfStacker, 15), (DeliveryDriver, 8), (StoreManager, 4)]),
            Workplace::Grocer => (&[Cashier, ShelfStacker, StoreManager, Butcher, DeliveryDriver], &[(Cashier, 35), (ShelfStacker, 30), (Butcher, 8), (DeliveryDriver, 8), (ShopAssistant, 12), (StoreManager, 4)]),
            Workplace::Pharmacy => (&[Pharmacist, Cashier, ShopAssistant], &[(Pharmacist, 25), (Cashier, 30), (ShopAssistant, 35), (StoreManager, 5)]),
            Workplace::Kitchen => (&[Cook, Waiter, RestaurantManager, KitchenPorter], &[(Cook, 30), (Waiter, 40), (KitchenPorter, 15), (Cashier, 8), (RestaurantManager, 4)]),
            Workplace::Bakery => (&[Baker, Cashier, StoreManager, DeliveryDriver], &[(Baker, 45), (Cashier, 30), (DeliveryDriver, 10), (StoreManager, 4)]),
            Workplace::Cafe => (&[Barista, Cashier, StoreManager], &[(Barista, 50), (Cashier, 25), (Baker, 10), (StoreManager, 4)]),
            Workplace::Bar => (&[Bartender, Bouncer, VenueManager], &[(Bartender, 45), (Waiter, 20), (Bouncer, 15), (Performer, 10), (VenueManager, 4)]),
            Workplace::Show => (&[Attendant, Usher, VenueManager], &[(Attendant, 30), (Usher, 25), (Cashier, 20), (Technician, 12), (Performer, 8), (VenueManager, 4)]),
            Workplace::Gym => (&[Trainer, Receptionist, Manager], &[(Trainer, 55), (Receptionist, 30), (Manager, 5)]),
            Workplace::Hotel => (&[Receptionist, Housekeeper, HotelManager, Cook], &[(Housekeeper, 40), (Receptionist, 20), (Cook, 15), (Waiter, 15), (SecurityGuard, 5), (HotelManager, 3)]),
            Workplace::Office => (&[Clerk, Manager, Analyst], &[(Clerk, 50), (Analyst, 30), (Receptionist, 8), (Manager, 8)]),
            Workplace::Works => (&[MachineOperator, TruckDriver, ShiftSupervisor, Engineer], &[(MachineOperator, 45), (WarehouseWorker, 15), (TruckDriver, 16), (Technician, 10), (Engineer, 5), (ShiftSupervisor, 4), (PlantManager, 2)]),
            Workplace::Farm => (&[FarmHand, TruckDriver, FarmManager], &[(FarmHand, 65), (TruckDriver, 16), (Technician, 8), (FarmManager, 3)]),
            Workplace::Mine => (&[Miner, TruckDriver, Engineer, ShiftSupervisor], &[(Miner, 50), (TruckDriver, 22), (MachineOperator, 12), (Engineer, 5), (ShiftSupervisor, 4)]),
            Workplace::Logistics => (&[TruckDriver, WarehouseWorker, Dispatcher, CraneOperator, DepotManager], &[(TruckDriver, 45), (WarehouseWorker, 25), (CraneOperator, 10), (Dispatcher, 8), (Mechanic, 5), (DepotManager, 3)]),
            Workplace::Merchant => (&[ShopAssistant, TruckDriver, WarehouseWorker, StoreManager], &[(ShopAssistant, 30), (WarehouseWorker, 30), (TruckDriver, 25), (StoreManager, 4)]),
            Workplace::Builder => (&[Foreman, SiteWorker, TruckDriver, Tradesperson], &[(SiteWorker, 45), (Tradesperson, 25), (TruckDriver, 15), (Foreman, 7)]),
            Workplace::Site => (&[Foreman, SiteWorker], &[(SiteWorker, 70), (Tradesperson, 20), (Foreman, 6)]),
            Workplace::Garage => (&[Mechanic, Receptionist], &[(Mechanic, 70), (Receptionist, 15), (Manager, 5)]),
            Workplace::Dealer => (&[Salesperson, Mechanic, Manager], &[(Salesperson, 55), (Mechanic, 25), (DeliveryDriver, 10), (Manager, 5)]),
            Workplace::Taxi => (&[CabDriver, Dispatcher], &[(CabDriver, 80), (Dispatcher, 8), (Mechanic, 8), (Manager, 3)]),
            Workplace::Tow => (&[TowDriver, Dispatcher], &[(TowDriver, 70), (Mechanic, 15), (Dispatcher, 10)]),
            Workplace::Trash => (&[TruckDriver, BinCollector], &[(BinCollector, 55), (TruckDriver, 30), (Sorter, 10), (DepotManager, 3)]),
            Workplace::Studio => (&[Artist], &[(Artist, 85), (Curator, 5)]),
            Workplace::Gallery => (&[Curator, Attendant], &[(Attendant, 50), (Curator, 20), (Salesperson, 25)]),
            Workplace::Marina => (&[Attendant, Deckhand, Skipper], &[(Deckhand, 40), (Attendant, 30), (Mechanic, 15), (Skipper, 10)]),
            Workplace::Fishing => (&[Fisher, Skipper, TruckDriver], &[(Fisher, 55), (Deckhand, 20), (TruckDriver, 12), (Skipper, 8)]),
            Workplace::Parking => (&[ParkingAttendant], &[(ParkingAttendant, 90), (SecurityGuard, 10)]),
            Workplace::FoodTruck => (&[Cook], &[(Cook, 60), (Cashier, 40)]),
            Workplace::Police => (&[PoliceOfficer, PoliceOfficer, Detective, PoliceChief], &[(PoliceOfficer, 70), (Detective, 15), (Dispatcher, 8), (PoliceChief, 2)]),
            Workplace::Fire => (&[Firefighter, Firefighter, FireChief], &[(Firefighter, 85), (Dispatcher, 5), (FireChief, 3)]),
            Workplace::Health => (&[Nurse, Doctor, Paramedic, Receptionist], &[(Nurse, 45), (Doctor, 20), (Paramedic, 18), (Receptionist, 8), (Manager, 2)]),
            Workplace::School => (&[Teacher, Teacher, HeadTeacher], &[(Teacher, 65), (TeachingAssistant, 20), (Clerk, 6), (HeadTeacher, 2)]),
            Workplace::University => (&[Lecturer, Professor, Clerk], &[(Lecturer, 50), (Professor, 15), (Technician, 10), (Clerk, 20), (Manager, 2)]),
            Workplace::Dispatch => (&[CallTaker, Dispatcher], &[(CallTaker, 60), (Dispatcher, 35), (Manager, 3)]),
            Workplace::Jail => (&[PrisonGuard, Warden], &[(PrisonGuard, 80), (Nurse, 6), (Cook, 8), (Warden, 2)]),
            Workplace::TrashDepot => (&[TruckDriver, BinCollector, DepotManager], &[(BinCollector, 55), (TruckDriver, 30), (Mechanic, 8), (DepotManager, 3)]),
            Workplace::Vertiport => (&[DronePilot, GroundCrew], &[(DronePilot, 40), (GroundCrew, 40), (CheckInAgent, 15)]),
            Workplace::Enforcement => (&[ParkingOfficer, Clerk], &[(ParkingOfficer, 85), (Clerk, 10), (Manager, 3)]),
            Workplace::Attraction => (&[Attendant, Guide, Curator], &[(Attendant, 40), (Guide, 25), (SecurityGuard, 12), (Cashier, 12), (Curator, 6), (Manager, 2)]),
            Workplace::WasteWorks => (&[PlantOperator, TruckDriver, Sorter], &[(Sorter, 40), (PlantOperator, 30), (TruckDriver, 18), (Engineer, 5), (PlantManager, 2)]),
            Workplace::Port => (&[Docker, CraneOperator, TruckDriver, Dispatcher], &[(Docker, 35), (CraneOperator, 20), (TruckDriver, 25), (Dispatcher, 8), (WarehouseWorker, 8), (DepotManager, 2)]),
            Workplace::FerryTerminal => (&[FerryCrew, CheckInAgent], &[(FerryCrew, 55), (CheckInAgent, 25), (Skipper, 10), (Manager, 3)]),
            Workplace::Power => (&[PlantOperator, Engineer, Technician], &[(PlantOperator, 50), (Technician, 30), (Engineer, 15), (PlantManager, 2)]),
            Workplace::Airport => (&[GroundCrew, CheckInAgent, AirTrafficController, SecurityGuard], &[(GroundCrew, 40), (CheckInAgent, 25), (SecurityGuard, 18), (AirTrafficController, 8), (TruckDriver, 6), (Manager, 2)]),
            Workplace::FreightYard => (&[CraneOperator, TruckDriver, Dispatcher, WarehouseWorker], &[(CraneOperator, 25), (TruckDriver, 30), (WarehouseWorker, 25), (Dispatcher, 8), (TrainDriver, 8), (DepotManager, 2)]),
            Workplace::Station => (&[StationStaff, TrainDriver], &[(StationStaff, 55), (TrainDriver, 30), (SecurityGuard, 10), (Manager, 2)]),
            Workplace::BusDepot => (&[BusDriver, Mechanic, Dispatcher], &[(BusDriver, 80), (Mechanic, 10), (Dispatcher, 6), (DepotManager, 2)]),
            Workplace::Cable => (&[CableOperator, Attendant], &[(CableOperator, 50), (Attendant, 40), (Technician, 10)]),
        }
    }
}

/// The role of each of a place's `jobs` slots, in hiring order: the opening
/// roles, then by weight (each next slot to the role furthest below its
/// share).
pub fn slot_roles(place: Workplace, jobs: usize) -> Vec<Role> {
    let (firsts, weights) = place.template();
    let mut out = Vec::with_capacity(jobs);
    let mut counts: Vec<u32> = vec![0; weights.len()];
    let bump = |counts: &mut Vec<u32>, r: Role| {
        if let Some(i) = weights.iter().position(|(x, _)| *x == r) {
            counts[i] += 1;
        }
    };
    for k in 0..jobs {
        let r = if k < firsts.len() {
            firsts[k]
        } else {
            let mut best = 0;
            let mut best_score = f32::MIN;
            for (i, (_, w)) in weights.iter().enumerate() {
                let s = *w as f32 / (counts[i] as f32 + 1.0);
                if s > best_score {
                    best_score = s;
                    best = i;
                }
            }
            weights[best].0
        };
        bump(&mut counts, r);
        out.push(r);
    }
    out
}

/// The staff mix of a place with `jobs` jobs: each role and how many, in
/// the order the roles first appear.
pub fn staff_mix(place: Workplace, jobs: usize) -> Vec<(Role, u16)> {
    let mut out: Vec<(Role, u16)> = Vec::new();
    for r in slot_roles(place, jobs) {
        match out.iter_mut().find(|(x, _)| *x == r) {
            Some(e) => e.1 += 1,
            None => out.push((r, 1)),
        }
    }
    out
}

/// Whether a kind of place has driver posts at any size.
pub fn has_drivers(place: Workplace) -> bool {
    let (firsts, weights) = place.template();
    firsts.iter().any(|r| r.drives_trucks()) || weights.iter().any(|(r, _)| r.drives_trucks())
}

/// Experience for the senior posts: age (to sixty), ambition and a little
/// of the person's own.
pub fn experience(age: u8, seed: u64) -> u32 {
    let ambition = crate::citizens::traits_of(seed)[1];
    age.min(60) as u32 * 10 + (ambition * 150.0) as u32 + (crate::hash::mix(seed, 0x0B5E_7712) % 40) as u32
}

/// Roles for a place's workers. `held` is each worker's current role, in
/// the order of the staff list; `exp` each worker's experience. A role is
/// kept while the place has a slot for it; the rest take the open slots in
/// hiring order, the most experienced the most senior. Returns the new role
/// of every worker, in the same order.
pub fn assign(place: Workplace, jobs: usize, held: &[Option<Role>], exp: &[u32]) -> Vec<Role> {
    let n = held.len();
    let slots = slot_roles(place, jobs.max(n));
    // How many of each role the place has room for.
    let mut room: std::collections::BTreeMap<Role, u32> = std::collections::BTreeMap::new();
    for r in &slots {
        *room.entry(*r).or_default() += 1;
    }
    let mut out: Vec<Option<Role>> = vec![None; n];
    let mut kept: std::collections::BTreeMap<Role, u32> = std::collections::BTreeMap::new();
    for (i, h) in held.iter().enumerate() {
        if let Some(r) = h {
            let left = room.get_mut(r);
            if let Some(left) = left.filter(|l| **l > 0) {
                *left -= 1;
                *kept.entry(*r).or_default() += 1;
                out[i] = Some(*r);
            }
        }
    }
    // The open slots in hiring order (each kept role fills its earliest slot).
    let mut open: Vec<Role> = Vec::new();
    for r in &slots {
        match kept.get_mut(r) {
            Some(k) if *k > 0 => *k -= 1,
            _ => open.push(*r),
        }
    }
    let mut new: Vec<usize> = (0..n).filter(|&i| out[i].is_none()).collect();
    if !new.is_empty() {
        let mut give: Vec<Role> = open.into_iter().take(new.len()).collect();
        // Senior posts to the most experienced (stable, so ties keep order).
        give.sort_by_key(|r| std::cmp::Reverse(r.seniority()));
        new.sort_by_key(|&i| std::cmp::Reverse(exp.get(i).copied().unwrap_or(0)));
        for (k, i) in new.into_iter().enumerate() {
            out[i] = Some(give.get(k).copied().unwrap_or(slots[0]));
        }
    }
    out.into_iter().map(|r| r.unwrap_or(slots[0])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_place_opens_with_its_essential_roles() {
        let g = slot_roles(Workplace::Grocer, 3);
        assert_eq!(g, vec![Role::Cashier, Role::ShelfStacker, Role::StoreManager]);
        let w = slot_roles(Workplace::Works, 2);
        assert_eq!(w, vec![Role::MachineOperator, Role::TruckDriver], "a works ships from its second hire");
        let hub = slot_roles(Workplace::Logistics, 1);
        assert_eq!(hub, vec![Role::TruckDriver]);
    }

    #[test]
    fn a_big_place_has_a_mix_by_weight_and_few_managers() {
        let mix = staff_mix(Workplace::Logistics, 60);
        let count = |r: Role| mix.iter().find(|(x, _)| *x == r).map_or(0, |e| e.1);
        assert_eq!(mix.iter().map(|e| e.1 as usize).sum::<usize>(), 60);
        assert!(count(Role::TruckDriver) >= 20, "{mix:?}");
        assert!(count(Role::DepotManager) <= 3, "{mix:?}");
        assert!(count(Role::CraneOperator) >= 4);
        let school = staff_mix(Workplace::School, 30);
        let heads = school.iter().find(|(r, _)| *r == Role::HeadTeacher).map_or(0, |e| e.1);
        assert_eq!(heads, 1, "{school:?}");
    }

    #[test]
    fn roles_are_kept_and_the_senior_posts_go_to_the_experienced() {
        // A new grocer: three hires, the oldest becomes the manager.
        let r = assign(Workplace::Grocer, 10, &[None, None, None], &[200, 600, 300]);
        assert_eq!(r[1], Role::StoreManager);
        assert!(r.contains(&Role::Cashier) && r.contains(&Role::ShelfStacker));
        // A colleague leaves: the rest keep their posts.
        let r2 = assign(Workplace::Grocer, 10, &[Some(r[1]), Some(r[2])], &[600, 300]);
        assert_eq!(r2, vec![r[1], r[2]]);
        // A role the place has no slot for is replaced.
        let r3 = assign(Workplace::Grocer, 2, &[Some(Role::Teacher), Some(Role::Cashier)], &[100, 100]);
        assert_eq!(r3, vec![Role::ShelfStacker, Role::Cashier]);
        // More managers than slots: one keeps the post.
        let r4 = assign(Workplace::Grocer, 3, &[Some(Role::StoreManager), Some(Role::StoreManager), None], &[1, 1, 1]);
        assert_eq!(r4.iter().filter(|r| **r == Role::StoreManager).count(), 1);
    }

    #[test]
    fn every_role_has_a_label_and_a_key() {
        for r in [Role::TruckDriver, Role::CallTaker, Role::Cashier] {
            assert!(!r.label().is_empty());
        }
        assert_eq!(Role::TruckDriver.key(), "truck_driver");
        assert_eq!(Role::CallTaker.key(), "911_call_taker");
        assert!(has_drivers(Workplace::Works) && has_drivers(Workplace::Grocer) && !has_drivers(Workplace::School));
    }
}
