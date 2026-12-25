//! What a vehicle looks like, as the sim sees it: a small description chosen
//! when the vehicle is bought or dispatched (class, body, wear, tuning,
//! livery, paint). The sim never reads it for physics; the renderer turns it
//! into a mesh (`nd_procgen::vehicles`), and the report counts it.
//!
//! Who drives what: the poor run old beat-up cars and scooters, the middle
//! sensible hatchbacks, saloons and SUVs (the young often a motorcycle), the
//! rich sleek coupes, SUVs and cyber-trucks; young, rich hedonists soup
//! theirs up (underglow, spoilers, wide wheels) or ride an Akira bike.
//! Trucks follow their cargo and the seller's trade; shops' delivery vans
//! wear the shop's livery; buses are bubble pods (some articulated).

use crate::buildings::Tier;
use crate::market::{BusinessKind, Resource};
use crate::SimRng;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};

/// Price band of a vehicle; also how sleek or boxy it is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VehicleClass {
    /// Old and boxy: rust, mismatched panels, dents.
    Cheap,
    #[default]
    Mid,
    /// Sleek and glossy.
    Expensive,
}

/// Silhouette family the generator draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BodyType {
    Hatchback,
    #[default]
    Sedan,
    Coupe,
    Suv,
    Pickup,
    /// Faceted stainless wedge.
    CyberTruck,
    BoxVan,
    DeliveryVan,
    PanelTruck,
    /// Tractor unit with a container trailer.
    Semi,
    GarbageTruck,
    /// Rounded driverless pod bus with a glass band and a lidar puck.
    BubbleBus,
    ArticulatedBus,
    Motorcycle,
    /// Long, low, red, with light trails at night.
    AkiraBike,
    Scooter,
    /// Six-wheeled pavement robot with a flag.
    DeliveryBot,
    /// Four ducted-fan eVTOL drone taxi (`crate::air`).
    AirTaxi,
    /// Air ambulance or police helicopter; the main rotor spins apart.
    Helicopter,
    /// [tow] A wrecker: a cab, a boom with its hook and a wheel lift at
    /// the back, an amber light bar.
    TowTruck,
    /// [tow] A heavy three-axle wrecker with a long rotator boom, for
    /// lorries, buses and RVs.
    HeavyTow,
    /// [r14-materials] A flat-deck lorry with a loader crane behind the
    /// cab; its load is drawn on the deck ([`VehicleModel::boxed`] holds a
    /// [`Load`] code).
    Flatbed,
    /// [r14-materials] A concrete mixer: the turning drum.
    Mixer,
    /// [r14-materials] A tipper: an open steel body for sand and gravel.
    Tipper,
    /// [r14-materials] A curtain-sider: a box body with tarpaulin sides,
    /// for pallets.
    Curtainsider,
    /// [r14-foodtrucks] A food truck: a step van with a serving hatch and an
    /// awning, or a three-wheeler cart, by its livery (`Livery::FoodTruck`).
    FoodTruck,
    /// [r17-goods] A drinks lorry: roller-shutter bays down both sides,
    /// kegs and crates showing.
    DrinksTruck,
    /// [r17-goods] A cement tanker: the dry-bulk tank on a rigid lorry,
    /// cement powder from the works to the batching plants.
    CementTanker,
    /// [r17-goods] A low-loader with a shielded nuclear fuel flask, in an
    /// escorted convoy.
    FlaskCarrier,
}

impl BodyType {
    pub const ALL: [BodyType; 29] = [
        BodyType::Hatchback,
        BodyType::Sedan,
        BodyType::Coupe,
        BodyType::Suv,
        BodyType::Pickup,
        BodyType::CyberTruck,
        BodyType::BoxVan,
        BodyType::DeliveryVan,
        BodyType::PanelTruck,
        BodyType::Semi,
        BodyType::GarbageTruck,
        BodyType::BubbleBus,
        BodyType::ArticulatedBus,
        BodyType::Motorcycle,
        BodyType::AkiraBike,
        BodyType::Scooter,
        BodyType::DeliveryBot,
        BodyType::AirTaxi,
        BodyType::Helicopter,
        BodyType::TowTruck,
        BodyType::HeavyTow,
        BodyType::Flatbed,
        BodyType::Mixer,
        BodyType::Tipper,
        BodyType::Curtainsider,
        BodyType::FoodTruck,
        BodyType::DrinksTruck,
        BodyType::CementTanker,
        BodyType::FlaskCarrier,
    ];

    pub fn two_wheeler(self) -> bool {
        matches!(self, BodyType::Motorcycle | BodyType::AkiraBike | BodyType::Scooter)
    }

    pub fn is_bus(self) -> bool {
        matches!(self, BodyType::BubbleBus | BodyType::ArticulatedBus)
    }

    pub fn flies(self) -> bool {
        matches!(self, BodyType::AirTaxi | BodyType::Helicopter)
    }

    pub fn is_truck(self) -> bool {
        matches!(self, BodyType::BoxVan | BodyType::DeliveryVan | BodyType::PanelTruck | BodyType::Semi | BodyType::GarbageTruck | BodyType::TowTruck | BodyType::HeavyTow | BodyType::Flatbed | BodyType::Mixer | BodyType::Tipper | BodyType::Curtainsider | BodyType::DrinksTruck | BodyType::CementTanker | BodyType::FlaskCarrier)
    }

    /// [tow] Too big for an ordinary wrecker's wheel lift: a lorry, a bus,
    /// an RV. A heavy tow truck comes for it.
    pub fn needs_heavy_tow(self) -> bool {
        matches!(self, BodyType::BoxVan | BodyType::PanelTruck | BodyType::Semi | BodyType::GarbageTruck | BodyType::BubbleBus | BodyType::ArticulatedBus | BodyType::HeavyTow | BodyType::Flatbed | BodyType::Mixer | BodyType::Tipper | BodyType::Curtainsider | BodyType::DrinksTruck | BodyType::CementTanker | BodyType::FlaskCarrier)
    }

    pub fn label(self) -> &'static str {
        match self {
            BodyType::Hatchback => "hatchback",
            BodyType::Sedan => "sedan",
            BodyType::Coupe => "coupe",
            BodyType::Suv => "suv",
            BodyType::Pickup => "pickup",
            BodyType::CyberTruck => "cyber_truck",
            BodyType::BoxVan => "box_van",
            BodyType::DeliveryVan => "delivery_van",
            BodyType::PanelTruck => "panel_truck",
            BodyType::Semi => "semi",
            BodyType::GarbageTruck => "garbage_truck",
            BodyType::BubbleBus => "bubble_bus",
            BodyType::ArticulatedBus => "articulated_bus",
            BodyType::Motorcycle => "motorcycle",
            BodyType::AkiraBike => "akira_bike",
            BodyType::Scooter => "scooter",
            BodyType::DeliveryBot => "delivery_bot",
            BodyType::AirTaxi => "air_taxi",
            BodyType::Helicopter => "helicopter",
            BodyType::TowTruck => "tow_truck",
            BodyType::HeavyTow => "heavy_tow_truck",
            BodyType::Flatbed => "flatbed",
            BodyType::Mixer => "concrete_mixer",
            BodyType::Tipper => "tipper",
            BodyType::Curtainsider => "curtainsider",
            BodyType::FoodTruck => "food_truck",
            BodyType::DrinksTruck => "drinks_lorry",
            BodyType::CementTanker => "cement_tanker",
            BodyType::FlaskCarrier => "nuclear_flask_carrier",
        }
    }
}

/// Fleet paint for business vehicles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Livery {
    #[default]
    None,
    /// Bakeries: hot food out of the oven.
    Pizza,
    /// Gadget shops and parcel carriers.
    Parcels,
    Grocery,
    Construction,
    /// Power, water and city services (garbage).
    Utility,
    /// The bus network.
    Transit,
    /// [taxis] A taxi company's cab: neon yellow, a checker band, a lit
    /// roof sign and underglow (`crate::taxi`).
    Taxi,
    /// [megacorp] A mega-corp's fleet: its brand colour (an index into
    /// `crate::corp::BRAND_COLOURS`) and its mark (the logo shape,
    /// `LogoShape as u8`, in the low three bits, the monogram's letter from
    /// A in the rest), lit on the side.
    Corp(u8, u8),
    /// [companies] A local company's fleet: the trade's livery underneath
    /// (`Livery::code` of a plain livery: a cab, a site lorry, a parcel
    /// van) painted in the company's colour (an index into
    /// `crate::companies::FLEET_COLOURS`).
    Fleet(u8, u8),
    /// [r14-foodtrucks] A food truck's paint job by its type
    /// (`food_trucks::TruckKind as u8`): an ice-cream van's pastels and
    /// cone, a taco truck's red and yellow, and so on.
    FoodTruck(u8),
    /// [r17-goods] Breweries' and bottlers' lorries: deep red and gold.
    Drinks,
    /// [r17-goods] Drug makers' and pharmacies' vans: white with a green cross.
    Medical,
    /// [r17-goods] The rag trade's vans: black and hot pink.
    Fashion,
    /// [r17-goods] A nuclear convoy's escort: dark blue, a light bar.
    Escort,
    /// [r34-offroad] The military base's lorries and utility vehicles
    /// (`crate::military`): drab olive, a canvas tilt, black bumpers, no
    /// insignia (fictional, story-neutral).
    Military,
    /// [r45-cars] The emergency services' own vehicles. No car in the sim
    /// wears them, so none is saved: the renderer draws the car a unit
    /// drives as one (`nd_procgen::vehicles::Service::model`).
    Police,
    Ambulance,
    Fire,
}

impl Livery {
    pub const ALL: [Livery; 17] = [Livery::None, Livery::Pizza, Livery::Parcels, Livery::Grocery, Livery::Construction, Livery::Utility, Livery::Transit, Livery::Taxi, Livery::Corp(6, 2), Livery::Fleet(7, 4), Livery::Fleet(4, 1), Livery::FoodTruck(0), Livery::FoodTruck(4), Livery::Drinks, Livery::Medical, Livery::Fashion, Livery::Escort];

    /// [companies] The plain liveries by number, for `Livery::Fleet`.
    const PLAIN: [Livery; 12] = [Livery::None, Livery::Pizza, Livery::Parcels, Livery::Grocery, Livery::Construction, Livery::Utility, Livery::Transit, Livery::Taxi, Livery::Drinks, Livery::Medical, Livery::Fashion, Livery::Escort];

    /// [companies] A plain livery's number (`Fleet`'s first field); a
    /// corp's or fleet's own counts as none.
    pub fn code(self) -> u8 {
        Self::PLAIN.iter().position(|l| *l == self).unwrap_or(0) as u8
    }

    /// [companies] The trade's livery under a company's colours: what a
    /// `Fleet` livery is drawn as (a cab's checker band and roof sign, a
    /// site lorry's beacon); any other livery itself.
    pub fn base(self) -> Livery {
        match self {
            Livery::Fleet(b, _) => Self::PLAIN.get(b as usize).copied().unwrap_or(Livery::None),
            l => l,
        }
    }

    /// [companies] `base` in company colour `colour`.
    pub fn fleet(base: Livery, colour: u8) -> Livery {
        Livery::Fleet(base.base().code(), colour)
    }

    /// The fleet a business sends its deliveries in.
    pub fn for_business(kind: BusinessKind) -> Livery {
        // [r16-tidy] A column of the catalogue now.
        crate::catalogue::business(kind).livery
    }
}

/// How a vehicle looks. Old saves load every car as a plain mid sedan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VehicleModel {
    #[serde(default)]
    pub class: VehicleClass,
    #[serde(default)]
    pub body: BodyType,
    /// Wear `0..=2`: clean, scuffed, beat-up (rust, dents, odd panels).
    #[serde(default)]
    pub wear: u8,
    /// Souped up: underglow, spoiler, wide wheels.
    #[serde(default)]
    pub tuned: bool,
    #[serde(default)]
    pub livery: Livery,
    /// Paint index into the vehicle palette (`0..PAINTS`).
    #[serde(default)]
    pub paint: u8,
    /// [K34] [r8] A semi's trailer: 0 its own (a curtain-sider for goods
    /// not in containers), [`CHASSIS_20`] / [`CHASSIS_40`] a skeletal
    /// container chassis (the real box drawn on it); 1..=50 from older
    /// saves read as the twenty-foot chassis.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub boxed: u8,
    /// [r18-detail] The company whose livery a lorry or van wears, written
    /// on its side beside the mark (`World::fleet_name`); empty for
    /// everything else and for vehicles from older saves.
    #[serde(default, skip_serializing_if = "FleetName::is_empty")]
    pub name: FleetName,
}

fn is_zero(x: &u8) -> bool {
    *x == 0
}

/// [r18-detail] A company's name as a vehicle's livery carries it: a short
/// copyable string (the model is a cache key and is copied about), cut at
/// a word to [`FleetName::MAX`] bytes. Saved as a plain string.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct FleetName {
    len: u8,
    bytes: [u8; FleetName::MAX],
}

impl FleetName {
    pub const MAX: usize = 30;

    /// `name`, cut at the last whole word that fits (or the last whole
    /// character when one word is too long).
    pub fn new(name: &str) -> FleetName {
        let name = name.trim();
        let mut cut = name.len();
        if cut > Self::MAX {
            // [RS1] Walk back to a char boundary before slicing: byte MAX
            // may sit inside a multi-byte character ("Café ...").
            let mut end = Self::MAX + 1;
            while !name.is_char_boundary(end) {
                end -= 1;
            }
            cut = name[..end].rfind(' ').filter(|&i| i > 0).unwrap_or_else(|| {
                let mut i = Self::MAX.min(end);
                while !name.is_char_boundary(i) {
                    i -= 1;
                }
                i
            });
        }
        let s = name[..cut].trim_end();
        let mut bytes = [0u8; Self::MAX];
        bytes[..s.len()].copy_from_slice(s.as_bytes());
        FleetName { len: s.len() as u8, bytes }
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl std::fmt::Debug for FleetName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}

impl Serialize for FleetName {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for FleetName {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(FleetName::new(&String::deserialize(d)?))
    }
}

/// [r8] `VehicleModel::boxed` of a container rig: a tractor with a
/// skeletal chassis for a twenty- or a forty-foot box, drawn bare (the box
/// it carries, if any, is drawn on it as the box itself). Codes 1..=50
/// (older saves: a box drawn into the trailer) read as the twenty.
pub const CHASSIS_20: u8 = 100;
pub const CHASSIS_40: u8 = 101;

/// [r14-materials] What a flatbed carries on its deck, kept in
/// `VehicleModel::boxed` (codes from [`LOAD_BASE`], clear of the
/// container chassis codes so nothing reads a flatbed as a box rig).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    Timber,
    Steel,
    Rebar,
    BrickPallets,
    Glass,
    Pipe,
    Scrap,
    Crates,
    /// [r17-goods] Logs between the stanchions of a log lorry.
    Logs,
}

pub const LOAD_BASE: u8 = 150;

impl Load {
    pub const ALL: [Load; 9] = [Load::Timber, Load::Steel, Load::Rebar, Load::BrickPallets, Load::Glass, Load::Pipe, Load::Scrap, Load::Crates, Load::Logs];

    /// The load a flatbed of `r` shows.
    pub fn of(r: Resource) -> Load {
        match r {
            Resource::Timber => Load::Timber,
            Resource::Steel => Load::Steel,
            Resource::Rebar => Load::Rebar,
            Resource::Bricks => Load::BrickPallets,
            Resource::Glass => Load::Glass,
            Resource::Pipe => Load::Pipe,
            Resource::Metal => Load::Scrap,
            Resource::Logs => Load::Logs,
            _ => Load::Crates,
        }
    }

    pub fn code(self) -> u8 {
        LOAD_BASE + self as u8
    }

    /// The load a `boxed` code stands for, if it is one.
    pub fn from_code(c: u8) -> Option<Load> {
        c.checked_sub(LOAD_BASE).and_then(|i| Load::ALL.get(i as usize).copied())
    }
}

/// [r8] Whether `boxed` is a container chassis, and if so a forty-foot one.
pub fn chassis_of(boxed: u8) -> Option<bool> {
    match boxed {
        CHASSIS_40 => Some(true),
        CHASSIS_20 | 1..=50 => Some(false),
        _ => None,
    }
}

/// The room a vehicle takes on the road and in a line at the curb, bumper to
/// bumper. [r39-cars] (PT31-15) A truck, bus or van takes the length it is
/// drawn (`semi_length`, `body_length`); only semis and buses did, so a line
/// of mixers, garbage trucks and panel trucks 6-10 m long was drawn one
/// inside the next. A car or a bike takes a car's `CAR_LENGTH`, the space
/// cars park in (`body_length` within a meter of it).
pub fn road_length(body: BodyType, boxed: u8) -> f32 {
    match body {
        BodyType::Semi => semi_length(boxed),
        b if b.is_truck() || b.is_bus() || b == BodyType::FoodTruck => body_length(b),
        _ => crate::traffic::CAR_LENGTH,
    }
}

/// [sc-vehicles] A standard (12 m class) city bus, bumper to bumper: the
/// Solaris Urbino 12 is 12.0 m, the Mercedes Citaro 12.1 m, the MAN Lion's
/// City 12 12.2 m.
pub const BUS_LENGTH_12: f32 = 12.0;
/// [sc-vehicles] An articulated city bus: the Mercedes Citaro G is
/// 18.13 m, the MAN Lion's City 18 18.1 m, the Solaris Urbino 18 18.0 m.
/// It was drawn 13.6 m long with four axles.
pub const ARTIC_BUS_LENGTH: f32 = 18.1;
/// [sc-vehicles] An articulated lorry with its own (curtain-sided) trailer:
/// the EU limit, 16.5 m (Directive 96/53/EC, Annex I 1.1), what a standard
/// 13.6 m trailer behind a 4x2 tractor makes. It was 9.6 m.
pub const ARTIC_LORRY_LENGTH: f32 = 16.5;

pub fn semi_length(boxed: u8) -> f32 {
    match chassis_of(boxed) {
        Some(true) => 16.8,
        Some(false) => 11.4,
        None => ARTIC_LORRY_LENGTH,
    }
}

/// [r37-app] (audit 48) A vehicle's length as it is drawn: a semi by its
/// trailer (`semi_length`), every other body by `body_length`.
pub fn model_length(m: &VehicleModel) -> f32 {
    if m.body == BodyType::Semi { semi_length(m.boxed) } else { body_length(m.body) }
}

/// Bumper-to-bumper length of a body, as it is drawn (`nd_procgen::vehicles`)
/// and as it stands in a line.
pub fn body_length(b: BodyType) -> f32 {
    match b {
        BodyType::Hatchback => 3.9,
        BodyType::Sedan => 4.6,
        BodyType::Coupe => 4.6,
        BodyType::Suv => 4.8,
        BodyType::Pickup => 5.3,
        BodyType::CyberTruck => 5.7,
        BodyType::BoxVan => 6.4,
        BodyType::DeliveryVan => 5.4,
        BodyType::PanelTruck => 7.6,
        // [sc-vehicles] An articulated lorry with its own trailer: the EU's
        // 16.5 m (it was 9.6 m, a tractor with a stub of a trailer).
        BodyType::Semi => ARTIC_LORRY_LENGTH,
        BodyType::GarbageTruck => 8.0,
        // [sc-vehicles] A 12 m class city bus and an 18 m articulated one
        // (Citaro 12.1 m, Citaro G 18.13 m; the artic was 13.6 m).
        BodyType::BubbleBus => BUS_LENGTH_12,
        BodyType::ArticulatedBus => ARTIC_BUS_LENGTH,
        BodyType::Motorcycle => 2.1,
        BodyType::AkiraBike => 2.9,
        // [sc-vehicles] A 125 cc scooter: Vespa Primavera 1.85 m, Honda
        // Vision 1.87 m, PCX 1.94 m (it was 1.7 m).
        BodyType::Scooter => 1.85,
        BodyType::DeliveryBot => 0.8,
        BodyType::AirTaxi => 6.8,
        // [sc-vehicles] An H135 with its rotor turning: 12.2 m.
        BodyType::Helicopter => 12.2,
        BodyType::TowTruck => 6.4,
        BodyType::HeavyTow => 9.8,
        BodyType::Flatbed => 8.6,
        BodyType::Mixer => 8.0,
        BodyType::Tipper => 7.4,
        BodyType::Curtainsider => 8.4,
        BodyType::FoodTruck => 6.2,
        BodyType::DrinksTruck => 8.0,
        BodyType::CementTanker => 8.6,
        BodyType::FlaskCarrier => 11.0,
    }
}

/// Daily income from which `Tier::for_income` counts someone rich.
pub const HIGH_INCOME: f32 = 140.0;

/// Paint colours the generator knows.
pub const PAINTS: u8 = 8;

/// A generator for a model choice, kept off the world's random stream so
/// choosing looks never shifts what else the simulation draws.
pub fn model_rng(a: u64, b: u64) -> SimRng {
    crate::rng_for(a ^ 0x7e41_c1e5, b)
}

/// The hedonism trait of a citizen's personality, as `nd_minds::Personality`
/// derives it from the seed (the third draw).
pub fn hedonism_of(seed: u64) -> f32 {
    traits_of(seed)[2]
}

impl VehicleModel {
    pub fn new(class: VehicleClass, body: BodyType) -> Self {
        Self { class, body, wear: 0, tuned: false, livery: Livery::None, paint: 0, boxed: 0, ..Default::default() }
    }

    /// What it costs to buy (and roughly a half back when sold).
    pub fn price(&self) -> f32 {
        let base = match self.body {
            BodyType::Scooter => 60.0,
            BodyType::Motorcycle => 140.0,
            BodyType::AkiraBike => 900.0,
            BodyType::Hatchback => 260.0,
            BodyType::Sedan => 320.0,
            BodyType::Coupe => 600.0,
            BodyType::Suv => 450.0,
            BodyType::Pickup => 300.0,
            BodyType::CyberTruck => 1100.0,
            _ => 800.0,
        };
        let k = match self.class {
            VehicleClass::Cheap => 0.35,
            VehicleClass::Mid => 1.0,
            VehicleClass::Expensive => 2.2,
        };
        base * k * if self.tuned { 1.4 } else { 1.0 }
    }

    /// A private vehicle for a buyer with this daily income, age and
    /// hedonism. The poor get old beat-up cars and scooters; the rich sleek
    /// ones; young rich hedonists tune theirs or ride an Akira bike.
    pub fn for_owner(income: f32, age: u8, hedonism: f32, rng: &mut impl Rng) -> Self {
        let young = age < 32;
        let pick = |rng: &mut dyn rand::RngCore, opts: &[(BodyType, u32)]| -> BodyType {
            let total: u32 = opts.iter().map(|o| o.1).sum();
            let mut r = rng.random_range(0..total.max(1));
            for &(b, w) in opts {
                if r < w {
                    return b;
                }
                r -= w;
            }
            opts[0].0
        };
        let mut m = match Tier::for_income(income) {
            Tier::Low => {
                let body = pick(rng, &[(BodyType::Scooter, 35), (BodyType::Motorcycle, if young { 25 } else { 10 }), (BodyType::Hatchback, 25), (BodyType::Sedan, 20), (BodyType::Pickup, 15)]);
                let mut m = Self::new(VehicleClass::Cheap, body);
                m.wear = if rng.random_bool(0.7) { 2 } else { 1 };
                m
            }
            Tier::Mid => {
                let body = pick(
                    rng,
                    &[(BodyType::Hatchback, 25), (BodyType::Sedan, 30), (BodyType::Suv, 20), (BodyType::Pickup, 10), (BodyType::Motorcycle, if young { 25 } else { 5 }), (BodyType::Scooter, if young { 8 } else { 2 }), (BodyType::CyberTruck, 3)],
                );
                let mut m = Self::new(VehicleClass::Mid, body);
                m.wear = if rng.random_bool(0.3) { 1 } else { 0 };
                // A young hedonist on a middle wage scrapes together a bike.
                if young && hedonism > 0.8 && rng.random_bool(0.2) {
                    m.body = BodyType::AkiraBike;
                }
                m
            }
            Tier::High => {
                let body = pick(rng, &[(BodyType::Coupe, 30), (BodyType::Sedan, 25), (BodyType::Suv, 25), (BodyType::CyberTruck, 15), (BodyType::Motorcycle, if young { 8 } else { 2 })]);
                Self::new(VehicleClass::Expensive, body)
            }
        };
        // Young money with a taste for the night: souped up.
        if young && hedonism > 0.6 && m.class != VehicleClass::Cheap && income >= HIGH_INCOME && rng.random_bool(0.6) {
            if rng.random_bool(0.3) {
                m.body = BodyType::AkiraBike;
            } else {
                m.tuned = !m.body.two_wheeler();
                if m.body.two_wheeler() {
                    m.body = BodyType::AkiraBike;
                }
            }
        }
        if m.body == BodyType::AkiraBike {
            m.class = VehicleClass::Expensive;
            m.wear = 0;
        }
        m.paint = rng.random_range(0..PAINTS);
        m
    }

    /// [r34-offroad] The car a household up a gravel road or dirt track
    /// buys instead (the hybrid rule: the resident decides; a sedan cannot
    /// get home): an ordinary car becomes a pickup for the poor, an SUV
    /// otherwise; a bike or an off-road car stays as it is.
    pub fn for_tracks(mut self) -> Self {
        if !self.body.two_wheeler() && !offroad_capable(VehicleRole::Private, self.body) {
            self.body = if self.class == VehicleClass::Cheap { BodyType::Pickup } else { BodyType::Suv };
            self.tuned = false;
        }
        self
    }

    /// [r25-flagsb] (PT30-16, Harvey: "why does a cement mixer 'drive back
    /// empty' to a cargo hub") A mixer lorry carries ready-mix from a
    /// batching plant (in town, or the one out of town a site is supplied
    /// from by road) and nothing else: concrete sold on by anyone else (the
    /// port, a cargo hub, a freight yard, a merchant) goes as cement in a
    /// bulk tanker, to be mixed on the site.
    pub fn mixer_or_tanker(body: BodyType, seller: Option<BusinessKind>) -> BodyType {
        match (body, seller) {
            (BodyType::Mixer, Some(k)) if k != BusinessKind::BatchingPlant => BodyType::CementTanker,
            _ => body,
        }
    }

    /// The lorry a load travels in: by the goods, the seller's trade, and
    /// whether it comes from out of town or goes to a building site.
    pub fn for_cargo(resource: Resource, seller: Option<BusinessKind>, to_site: bool, long_haul: bool, rng: &mut impl Rng) -> Self {
        let mut m = if to_site {
            // [r14-materials] Building materials come in their own lorry
            // (a mixer, a tipper, a flatbed with the load on its deck);
            // anything else in a panel truck or a pickup, as before.
            let row = resource.row();
            let body = if row.category == crate::catalogue::GoodCategory::BuildingMaterial || resource == Resource::Metal {
                if resource == Resource::Metal {
                    BodyType::Flatbed
                } else {
                    Self::mixer_or_tanker(row.truck, seller)
                }
            } else if rng.random_bool(0.6) {
                BodyType::PanelTruck
            } else {
                BodyType::Pickup
            };
            let mut m = Self::new(VehicleClass::Mid, body);
            m.livery = Livery::Construction;
            if body == BodyType::Flatbed {
                m.boxed = Load::of(resource).code();
            }
            m
        } else if long_haul && !matches!(resource, Resource::Logs | Resource::NuclearFuel | Resource::Concrete) {
            Self::new(VehicleClass::Mid, BodyType::Semi)
        } else {
            // [r13-catalogue] The good's lorry body (`crate::catalogue`).
            // [r17-goods] Logs come in from out of town on log lorries, a
            // nuclear plant's fuel on the flask carrier, ready-mix in a
            // mixer: never in a semi's box.
            let mut m = Self::new(VehicleClass::Mid, Self::mixer_or_tanker(resource.row().truck, seller));
            m.livery = seller.map(Livery::for_business).unwrap_or(Livery::None);
            if m.body == BodyType::Flatbed {
                m.boxed = Load::of(resource).code();
            }
            m
        };
        m.wear = rng.random_range(0..2);
        m.paint = rng.random_range(0..PAINTS);
        m
    }

    /// A shop's home-delivery vehicle in its livery.
    pub fn delivery(kind: BusinessKind, rng: &mut impl Rng) -> Self {
        let livery = Livery::for_business(kind);
        let body = match kind {
            BusinessKind::Bakery => {
                if rng.random_bool(0.6) {
                    BodyType::Scooter
                } else {
                    BodyType::Hatchback
                }
            }
            _ => BodyType::DeliveryVan,
        };
        Self { class: VehicleClass::Mid, body, wear: 0, tuned: false, livery, paint: rng.random_range(0..PAINTS), boxed: 0, ..Default::default() }
    }

    /// A bus for a line drawn in route colour `paint`.
    pub fn bus(paint: u8, rng: &mut impl Rng) -> Self {
        let body = if rng.random_bool(0.25) { BodyType::ArticulatedBus } else { BodyType::BubbleBus };
        Self { class: VehicleClass::Expensive, body, wear: 0, tuned: false, livery: Livery::Transit, paint: paint % PAINTS, boxed: 0, ..Default::default() }
    }

    /// Through traffic crossing the map: anybody's car, a few lorries, the
    /// odd garbage truck.
    pub fn through(rng: &mut impl Rng) -> Self {
        let r: f32 = rng.random();
        let mut m = if r < 0.08 {
            Self::new(VehicleClass::Mid, BodyType::Semi)
        } else if r < 0.12 {
            let mut m = Self::new(VehicleClass::Mid, BodyType::GarbageTruck);
            m.livery = Livery::Utility;
            m
        } else if r < 0.17 {
            let mut m = Self::new(VehicleClass::Mid, BodyType::DeliveryVan);
            m.livery = Livery::Parcels;
            m
        } else {
            let income = rng.random_range(20.0..260.0);
            Self::for_owner(income, rng.random_range(18..80), rng.random(), rng)
        };
        m.paint = rng.random_range(0..PAINTS);
        m
    }

    /// The model a citizen's car falls back to when nobody chose one (old
    /// saves): derived from the seed so it never changes between trips.
    pub fn fallback(seed: u64, income: f32, age: u8) -> Self {
        let mut rng = SimRng::seed_from_u64(seed ^ 0x5eed_ca75);
        Self::for_owner(income, age, hedonism_of(seed), &mut rng)
    }
}

// ── ownership: every private car is a thing with a place ─────────────────

slotmap::new_key_type! {
    /// A privately owned car (or motorcycle, scooter) in the city.
    pub struct VehicleId;
}

/// What kind of space a parked car occupies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ParkKind {
    /// A space of the owner's home building.
    #[default]
    Home,
    /// A space of the building the driver went to (a tower's garage).
    Building,
    /// A paid space at a parking business.
    Lot,
    /// A kerb slot on a street, free.
    Kerb,
    /// Squeezed onto the street with no legal space left (counted as a
    /// shortage); it still has a place, just not a good one.
    Overflow,
    /// On a dealer's forecourt.
    Dealer,
    /// [parking] Hooked onto a tow truck, on its way to the pound (`pos`
    /// follows the truck).
    Hooked,
    /// [parking] In a tow company's pound (`building`; none: a company out
    /// of town), waiting for its owner to pay `fee` and fetch it.
    Pound,
    /// [r18-ferries] In a terminal's marshalling lanes for the car ferry
    /// (`building`), or on its deck (`slot` is `car_ferry::ABOARD_SLOT`,
    /// `building` the terminal it sails for).
    Ferry,
}

impl ParkKind {
    pub fn label(self) -> &'static str {
        match self {
            ParkKind::Home => "home",
            ParkKind::Building => "building",
            ParkKind::Lot => "parking lot",
            ParkKind::Kerb => "kerb",
            ParkKind::Overflow => "street (illegally)",
            ParkKind::Dealer => "dealer",
            ParkKind::Hooked => "on a tow truck",
            ParkKind::Pound => "impounded",
            ParkKind::Ferry => "on the car ferry",
        }
    }

    /// Occupies one of a building's `parking_capacity` spaces.
    pub fn uses_building(self) -> bool {
        matches!(self, ParkKind::Home | ParkKind::Building | ParkKind::Lot)
    }

    /// Stands on a street (drawn at the kerb).
    pub fn on_street(self) -> bool {
        matches!(self, ParkKind::Kerb | ParkKind::Overflow)
    }
}

/// Where a parked car stands. `pos`/`heading` are where it is drawn; a car
/// on a street also holds `slot` on `segment` (`side` 0 is the kerb to the
/// right of a→b, 1 the other kerb).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParkSpot {
    pub kind: ParkKind,
    #[serde(default)]
    pub building: Option<crate::buildings::BuildingId>,
    #[serde(default)]
    pub segment: Option<crate::roads::SegmentId>,
    #[serde(default)]
    pub side: u8,
    #[serde(default)]
    pub slot: u16,
    pub pos: glam::Vec2,
    pub heading: f32,
    /// Tick it was parked.
    #[serde(default)]
    pub since: u64,
    /// [parking] Tick a parking ticket was left on it here (0: none).
    #[serde(default)]
    pub ticketed: u64,
    /// [parking] In the pound: the tow fee owed (storage is added daily).
    #[serde(default)]
    pub fee: f32,
    /// [boot] A wheel clamp is on: the car cannot be driven until the tow
    /// truck has taken it (the hook replaces the spot, clamp and all).
    #[serde(default)]
    pub booted: bool,
    /// [r7-citizen-story] Left at the kerb by its owner coming home: the
    /// residents' permit of the streets round home covers it out to
    /// `RESIDENT_REACH` (a full street by home sent it a block or two
    /// on, past `PERMIT_RADIUS`, onto a two-hour limit).
    #[serde(default)]
    pub resident: bool,
}

/// Where a private car is: parked somewhere, or on the road.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum CarPlace {
    Parked(ParkSpot),
    Driving(crate::traffic::CarId),
}

/// A private car: who owns it, what it is, and where it is right now.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OwnedCar {
    pub owner: crate::citizens::CitizenId,
    pub model: VehicleModel,
    pub place: CarPlace,
    #[serde(default)]
    pub color: u8,
    /// Tick it came into the city (arrived with its household or bought).
    #[serde(default)]
    pub since: u64,
    /// [rich] A car kept in the owner's garage beside the one they drive
    /// (`Citizen::car`): parked in their house's own spaces, never driven.
    #[serde(default)]
    pub spare: bool,
    /// [sweep-sim] The everyday car, left in the garage while a dearer one
    /// is out for the weekend (`World::weekend_cars` swaps it back).
    #[serde(default)]
    pub usual: bool,
    /// [carlife] Sold to a car dealer (`owner` is then nobody): the dealer
    /// it belongs to (a null key: a dealer out of town). Parked where its
    /// old owner left it until the dealer's driver fetches it, then on the
    /// forecourt (`ParkKind::Dealer`) as used stock until it is sold on or
    /// driven out of town to the trade (`World::hourly_dealers`). A sold
    /// car never just vanishes at the dealer's door.
    #[serde(default)]
    pub dealer: Option<crate::buildings::BuildingId>,
}

impl OwnedCar {
    pub fn spot(&self) -> Option<&ParkSpot> {
        match &self.place {
            CarPlace::Parked(s) => Some(s),
            CarPlace::Driving(_) => None,
        }
    }
}

/// [r33-traffic] (refactor Step 8.2, #4) What a vehicle on the road is: who
/// runs it and so what it does at the end of a route, what happens to it
/// when it goes, and what it is called. `World::vehicle_role` is the one
/// place it is worked out (`world/vehicles/`); the fleets that set it when
/// they put the vehicle on the road (`Traffic::spawn_vehicle`) keep it on
/// the car (`Car::role`). What the vehicle is doing right now is its
/// `Errand`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VehicleRole {
    /// Not kept on the car: worked out from what it is doing
    /// (`World::vehicle_role`). Every vehicle from before roles were kept.
    #[default]
    Unset,
    /// A household's car: with its driver, or moving by itself (parking
    /// itself, sold, delivered, leaving town).
    Private,
    /// A bus on a line.
    Bus,
    /// A lorry carrying freight between businesses.
    Lorry,
    /// A fire engine, police car or ambulance of a station.
    Emergency,
    /// A garbage truck on its round.
    Garbage,
    /// A cab of a taxi company.
    Taxi,
    /// Through traffic, from beyond the map to beyond it.
    Through,
    /// A business's van or truck out on a job, or back to base.
    Van,
    /// A parking enforcement car on its rounds.
    Patrol,
    /// A tow truck on a parking job.
    Tow,
    /// A tow truck fetching a wreck from the road.
    Recovery,
    /// A food truck going to a pitch or home.
    FoodTruck,
    /// A city vehicle with nowhere left in town, driving off the map.
    CityOut,
    /// A car escorting a tycoon's convoy.
    Convoy,
    /// A car fleeing the police.
    Fugitive,
    /// A passenger's car or cab to or from the airport terminal.
    Airport,
    /// An away fan's car driving to the ground.
    Fan,
    /// A rider from out of town in a moto pack.
    MotoPack,
    /// Anything else (a street-takeover outsider, a vehicle another system
    /// tracks by car id).
    Other,
    /// [r34-offroad] A lorry or utility vehicle of the military base's motor
    /// pool (`crate::military`): on a run into town and back, or in a convoy.
    Military,
}

/// [r37-traffic] (audit #20) What a vehicle counts as on the map layers,
/// the remote report and the traffic history: one answer from its role
/// (`VehicleRole::display_class`), not guessed from bus, cargo and siren.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DisplayClass {
    /// A car: a household's, a cab, through traffic, a fan's, a convoy's.
    Car,
    Bus,
    /// A lorry or a work truck: freight, garbage, tow and recovery, the
    /// military's, a business's van, a food truck.
    Truck,
    /// A fire engine, police car or ambulance.
    Emergency,
    /// A city vehicle: a parking patrol, one leaving town.
    Service,
}

impl VehicleRole {
    pub fn is_unset(&self) -> bool {
        *self == VehicleRole::Unset
    }

    /// [r37-traffic] (audit #20) What it counts as (`DisplayClass`). The
    /// app reads `World::vehicle_role(id).display_class()`.
    pub fn display_class(self) -> DisplayClass {
        match self {
            VehicleRole::Bus => DisplayClass::Bus,
            VehicleRole::Emergency => DisplayClass::Emergency,
            VehicleRole::Lorry | VehicleRole::Garbage | VehicleRole::Tow | VehicleRole::Recovery | VehicleRole::Military | VehicleRole::Van | VehicleRole::FoodTruck => DisplayClass::Truck,
            VehicleRole::Patrol | VehicleRole::CityOut => DisplayClass::Service,
            VehicleRole::Unset | VehicleRole::Other | VehicleRole::Private | VehicleRole::Taxi | VehicleRole::Through | VehicleRole::Convoy | VehicleRole::Fugitive | VehicleRole::Airport | VehicleRole::Fan | VehicleRole::MotoPack => DisplayClass::Car,
        }
    }

    /// A short machine name, for the remote API (`car_kind`).
    pub fn key(self) -> &'static str {
        match self {
            VehicleRole::Unset | VehicleRole::Other => "other",
            VehicleRole::Private | VehicleRole::Fugitive | VehicleRole::Airport | VehicleRole::Fan => "car",
            VehicleRole::Bus => "bus",
            VehicleRole::Lorry => "truck",
            VehicleRole::Emergency => "emergency",
            VehicleRole::Garbage => "garbage",
            VehicleRole::Taxi => "taxi",
            VehicleRole::Through => "through",
            VehicleRole::Van => "van",
            VehicleRole::Patrol => "patrol",
            VehicleRole::Tow | VehicleRole::Recovery => "tow",
            VehicleRole::FoodTruck => "food_truck",
            VehicleRole::CityOut => "city",
            VehicleRole::Convoy => "convoy",
            VehicleRole::MotoPack => "moto",
            VehicleRole::Military => "military",
        }
    }

    /// What it is, in plain words, for a card title: "Through traffic".
    pub fn label(self) -> &'static str {
        match self {
            VehicleRole::Unset | VehicleRole::Other | VehicleRole::Private => "Car",
            VehicleRole::Bus => "Bus",
            VehicleRole::Lorry => "Delivery truck",
            VehicleRole::Emergency => "Emergency vehicle",
            VehicleRole::Garbage => "Garbage truck",
            VehicleRole::Taxi => "Taxi",
            VehicleRole::Through => "Through traffic",
            VehicleRole::Van => "Work van",
            VehicleRole::Patrol => "Parking patrol",
            VehicleRole::Tow => "Tow truck",
            VehicleRole::Recovery => "Recovery truck",
            VehicleRole::FoodTruck => "Food truck",
            VehicleRole::CityOut => "City vehicle leaving town",
            VehicleRole::Convoy => "Convoy escort",
            VehicleRole::Fugitive => "Fleeing car",
            VehicleRole::Airport => "Airport car",
            VehicleRole::Fan => "Away fan's car",
            VehicleRole::MotoPack => "Moto pack rider",
            VehicleRole::Military => "Military vehicle",
        }
    }
}

/// [r34-offroad] May a vehicle of `role` with this `body` drive gravel roads
/// and dirt tracks (`roads::WaySurface`)? The one rule (Harvey 2026-12-03:
/// "only special trucks and off-road vehicles can ride on these roads"):
/// 4x4s, pickups and SUVs (the cyber-truck too), farm and quarry lorries
/// (tippers, flatbeds, mixers), tow trucks, the emergency services' units
/// and the military's. Ordinary cars, vans, buses, semis and bikes route
/// round them (`traffic::Detour::offroad`).
pub fn offroad_capable(role: VehicleRole, body: BodyType) -> bool {
    offroad_by_role(role) || matches!(body, BodyType::Suv | BodyType::Pickup | BodyType::CyberTruck | BodyType::Tipper | BodyType::Flatbed | BodyType::Mixer | BodyType::TowTruck | BodyType::HeavyTow)
}

/// [r37-traffic] (audit #18) The part of `offroad_capable` that is the role
/// alone: the emergency services' units and the military's, whatever they
/// drive.
pub fn offroad_by_role(role: VehicleRole) -> bool {
    matches!(role, VehicleRole::Emergency | VehicleRole::Military)
}

/// What a vehicle on the road is doing beyond driving its route. The
/// lifecycle (`world/cars.rs`) reads it when the vehicle arrives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Errand {
    /// An ordinary trip: a private car to its owner's destination, or a
    /// city vehicle whose own system (services, trash, tow trucks) tracks
    /// it by car id.
    #[default]
    Trip,
    /// A private car looking for a space: `tries` places checked so far.
    Search { tries: u8 },
    /// Heading for a parking business it means to use.
    ToLot(crate::buildings::BuildingId),
    /// Heading for a free kerb slot it saw.
    ToKerb,
    /// Driven to `dealer` to be sold there (a null dealer: sold out of
    /// town, driven off the map).
    Sale(crate::buildings::BuildingId),
    /// Delivered from the dealer to the new owner's home.
    Deliver,
    /// Leaving town for good with its emigrating owner.
    Leave,
    /// A truck or van out on a job; afterwards it returns to `base` (the
    /// business that keeps it), or leaves town when `None`.
    Haul { base: Option<crate::buildings::BuildingId> },
    /// A truck or van driving back to the business it belongs to.
    Return(crate::buildings::BuildingId),
    /// [parking] A parking enforcement car on its rounds from an office.
    Patrol(crate::buildings::BuildingId),
    /// [parking] A tow truck on job `n` (`crate::enforcement::TowJob`).
    Tow(u32),
    /// [services] A tow truck on its way to the wreck `CarId` (a crash
    /// written off in the road, `World::step_wrecks`), ambers flashing.
    Recover(crate::traffic::CarId),
    /// [taxis] A cab of a taxi company (`crate::taxi`): what it does on
    /// arriving is in its record's job.
    Taxi(crate::taxi::CabId),
    /// Through traffic from elsewhere to elsewhere along the highway. Set
    /// only where through cars are made (`World::step_through_traffic`,
    /// `resume_through_car`), so nothing else (a fire engine, a tow or
    /// garbage truck, a takeover outsider) is counted, capped or re-spawned
    /// as through traffic just because it has no driver or owner.
    Through,
    /// A city vehicle with nowhere left to go in town (its station, office,
    /// depot or line was pulled down): it drives off the map by the nearest
    /// exit it can reach and leaves the world there
    /// (`World::retire_vehicle`). Vehicles never vanish mid-street.
    Out,
    /// [r14-foodtrucks] A food truck on its way to a pitch or home
    /// (`crate::food_trucks`): what it does on arriving is its job.
    FoodTruck(crate::food_trucks::TruckId),
}

/// Why a private car came into or left the city: the only ways it can.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CarEvent {
    /// Drove in with a household moving to town.
    ArrivedWithHousehold,
    /// Bought at a dealer in town.
    Bought,
    /// Bought out of town and driven in from the map edge.
    BoughtOutOfTown,
    /// Given a place on loading a save from before cars were persistent.
    Migrated,
    /// Sold to a dealer.
    Sold,
    /// Scrapped (worth nothing).
    Scrapped,
    /// Driven out of town by an emigrating owner.
    Emigrated,
    /// [r26-movebugs] Ordered from out of town and cancelled before it was
    /// driven in (the owner has no home to bring it to, or left town): the
    /// money back.
    OrderCancelled,
}

impl CarEvent {
    pub fn creates(self) -> bool {
        matches!(self, CarEvent::ArrivedWithHousehold | CarEvent::Bought | CarEvent::BoughtOutOfTown | CarEvent::Migrated)
    }

    pub fn label(self) -> &'static str {
        match self {
            CarEvent::ArrivedWithHousehold => "arrived_with_household",
            CarEvent::Bought => "bought",
            CarEvent::BoughtOutOfTown => "bought_out_of_town",
            CarEvent::Migrated => "migrated",
            CarEvent::Sold => "sold",
            CarEvent::Scrapped => "scrapped",
            CarEvent::Emigrated => "emigrated",
            CarEvent::OrderCancelled => "order_cancelled",
        }
    }
}

/// Trip modes counted per day, indexed by `citizens::TripMode::index`
/// (room for modes added later, such as air taxis). [cable] Nine since the
/// cable cars; a save from before has eight (`de_slots` reads either).
pub const MODE_SLOTS: usize = 9;

/// [cable] Read a per-mode array saved with fewer (or more) slots than
/// there are now: the missing ones start empty, extra ones are dropped.
pub fn de_slots<'de, D, T>(d: D) -> Result<[T; MODE_SLOTS], D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default + Copy,
{
    struct Slots<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de> + Default + Copy> serde::de::Visitor<'de> for Slots<T> {
        type Value = [T; MODE_SLOTS];
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(f, "up to {MODE_SLOTS} per-mode values")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut out = [T::default(); MODE_SLOTS];
            let mut i = 0;
            while let Some(v) = seq.next_element::<T>()? {
                if i < MODE_SLOTS {
                    out[i] = v;
                }
                i += 1;
            }
            Ok(out)
        }
    }
    d.deserialize_tuple(MODE_SLOTS, Slots(std::marker::PhantomData))
}

/// Counts the lifecycle and the mode choice keep, today and in total.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CarStats {
    /// [r22-traffic] (CL14) Minutes lost parking at the end of a drive (the
    /// hunt for a space and the walk from it to the door), a running
    /// average by the destination's 200 m cell (`world/cars/jam.rs`).
    pub parking_by_cell: std::collections::BTreeMap<(i32, i32), f32>,
    /// Private cars created and destroyed since the city began.
    pub created_total: u32,
    pub destroyed_total: u32,
    /// The same by event (`CarEvent::label`).
    pub events_total: std::collections::BTreeMap<String, u32>,
    pub bought_today: u32,
    pub sold_today: u32,
    pub bikes_bought_today: u32,
    pub bikes_sold_today: u32,
    /// Trips begun today and yesterday, by mode.
    #[serde(deserialize_with = "de_slots")]
    pub trips_today: [u32; MODE_SLOTS],
    #[serde(deserialize_with = "de_slots")]
    pub trips_yesterday: [u32; MODE_SLOTS],
    /// [r42-transit] Minutes the trips finished lately took, by mode, and
    /// the minutes their choice had reckoned (halved each midnight):
    /// `World::mode_pace`.
    #[serde(deserialize_with = "de_slots")]
    pub trip_took: [f32; MODE_SLOTS],
    #[serde(deserialize_with = "de_slots")]
    pub trip_reckoned: [f32; MODE_SLOTS],
    /// Drivers who had to look beyond their destination for a space.
    pub circled_today: u32,
    /// [r26-movebugs] (PT31-17) Deliveries left near the owner's home
    /// because they were overdue (`World::finish_overdue_deliveries`).
    pub deliveries_left_near_home_total: u32,
    /// [r26-movebugs] (PT31-17) Deliveries that parked at (or near) the
    /// owner's home on their own.
    pub deliveries_arrived_total: u32,
    /// Traffic seconds spent looking for a space today.
    pub search_seconds_today: f32,
    /// Where arriving cars parked today: [home/building, lot, kerb, overflow].
    pub parked_today: [u32; 4],
    /// Trucks and vans bought by businesses (none was parked at base).
    pub fleet_bought_total: u32,
    /// Trucks and vans back at their base today.
    pub fleet_returned_today: u32,
    /// [r26-traffic] Drives timed today against the navigation ETA they
    /// set off with: how many, the ETAs' clock minutes and the minutes the
    /// drives really took (pulling out to parked, the hunt left out).
    pub eta_drives_today: u32,
    pub eta_minutes_today: f32,
    pub eta_drove_today: f32,
    /// [r26-traffic] Trips walked today a long way (over `WALK_FAR`)
    /// because there was no other way: no car or bike at hand, no line,
    /// no cab.
    pub walked_no_other_way_today: u32,
    /// [r26-traffic] Outings given up today for the same reason (a long
    /// walk for something that could wait).
    pub stayed_no_way_today: u32,
}

/// Every private car in the city, the trucks and vans parked at their
/// businesses, and the counts.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Vehicles {
    pub cars: slotmap::SlotMap<VehicleId, OwnedCar>,
    /// Trucks and vans parked at the business that owns them.
    #[serde(default)]
    pub fleet_parked: std::collections::BTreeMap<crate::buildings::BuildingId, u16>,
    #[serde(default)]
    pub stats: CarStats,
    /// [r26-movebugs] (PT31-24) What was paid for each car still on order
    /// from out of town, refunded if the order is cancelled.
    #[serde(default)]
    pub order_price: std::collections::BTreeMap<VehicleId, f32>,
    /// Kerb slots taken, per street segment: (side, slot) → car. Rebuilt
    /// from `cars` after a load or a road rebuild.
    #[serde(skip)]
    pub kerbs: std::collections::HashMap<crate::roads::SegmentId, std::collections::HashMap<(u8, u16), VehicleId>>,
    /// [r45-apart] Does the traffic know who is parked where
    /// (`World::parked_in_lanes`)?
    #[serde(skip)]
    pub kerbs_told: bool,
    /// Streets with no kerb parking (shopping streets keep their kerbs for
    /// loading), and the (plan version, roads version) they were found for.
    #[serde(skip)]
    pub no_kerb: (Option<(u64, u64)>, std::collections::HashSet<crate::roads::SegmentId>),
    /// [parking] Per-street kerb time limits in minutes, overriding the
    /// default `enforcement::KERB_LIMIT` (0: no limit). The hook for
    /// per-street rules.
    #[serde(default)]
    pub kerb_rules: std::collections::BTreeMap<crate::roads::SegmentId, u16>,
    /// [parking] Parking lots the city placed and runs, with their size and
    /// price.
    #[serde(default)]
    pub city_lots: std::collections::BTreeMap<crate::buildings::BuildingId, crate::enforcement::CityLot>,
    /// [bike-parking] Racks, bike parks and every bike away from home
    /// (`crate::bike_parking`, `world/bike_parking.rs`).
    #[serde(default)]
    pub bikes: crate::bike_parking::BikeParking,
    /// [r18-parking] The parking market: demand, back-lot car parks, alleys.
    #[serde(default)]
    pub market: crate::parking_market::ParkingMarket,
    /// [r19-midnight] Cars the grown-ups chose to buy at midnight
    /// (`World::wheels`), bought a few a tick from 00:01 in the order chosen
    /// (`World::car_buys_due`): 200+ a night on a big city, each routed in
    /// from the map edge, were a fifth of the midnight tick.
    #[serde(default)]
    pub buys_due: std::collections::VecDeque<CarBuy>,
    /// [r26-traffic] (PT31-23) Navigation ETAs lately worked out
    /// (`world/cars/eta.rs`). Saved, so a loaded game weighs its next
    /// trips as the run that never stopped would.
    #[serde(default)]
    pub eta: EtaCache,
    /// [r19-midnight] The road ends cars come in and leave by this tick.
    #[serde(skip)]
    pub edge_ends: Option<EdgeEnds>,
}

/// [r19-midnight] The city's ways in and out at the map's edge: the same
/// for every car that comes or goes in one tick.
#[derive(Clone, Debug)]
pub struct EdgeEnds {
    /// The tick, roads version, lots version and zones they were found for.
    pub key: (u64, u64, u64, usize),
    /// The highway's carriageways onto the map, and off it.
    pub ways_in: Vec<(crate::roads::NodeId, crate::roads::SegmentId)>,
    pub ways_out: Vec<(crate::roads::NodeId, crate::roads::SegmentId)>,
    /// The far ends of the city's own roads.
    pub leaves: Vec<(crate::roads::NodeId, crate::roads::SegmentId)>,
}

/// [r26-traffic] The two 100 m cells an ETA is kept for: where the car
/// pulls out and where it parks; [r37-traffic] (audit #19) and the profile
/// it was timed for (`VehicleProfile::key`: either side of the street,
/// off-road), so a cab is never timed on a private car's route.
pub type EtaKey = ((i32, i32), (i32, i32), u8);

/// [r26-traffic] (PT31-23) Drive times worked out for the mode choice
/// (seconds of driving at the roads' speeds then), by the cells of the two
/// ends, with the tick each was worked out; kept a few clock minutes
/// (`world::cars::eta::ETA_TTL`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EtaCache {
    /// [r37-traffic] (#19) Keyed by the profile too; the old `map` (one
    /// time per cell pair, any profile) is not read: a loaded game times
    /// its first trips afresh.
    pub drives: std::collections::BTreeMap<EtaKey, (u64, f32)>,
    /// The tick the stale ones were last forgotten.
    pub pruned: u64,
    /// [r26-traffic] Each vehicle on the road: the lane it is on, the tick
    /// it got onto it, and whether it came on at the lane's start (from the
    /// lane before on its route): only those time the whole lane.
    pub on: crate::traffic::NetBound<std::collections::BTreeMap<crate::traffic::CarId, (crate::traffic::LaneId, u64, bool)>>,
    /// [r26-traffic] Lanes lately driven end to end: seconds it took (a
    /// running mean of the last few vehicles) and the tick of the latest,
    /// as a navigation app reads the speeds its users' phones report.
    pub lanes: crate::traffic::LaneMap<(f32, u64)>,
    /// [r26-traffic] Every lane ever driven end to end: a slow running
    /// mean of the seconds it takes (the lane's usual time, as a
    /// navigation app knows a road's typical traffic), for lanes with no
    /// fresh time.
    ///
    /// [r32-ids] (#16) `on`, `lanes` and `usual` hold lane ids, so each is
    /// bound to its lane network (`NetBound`, saved as the bare map): never
    /// read on another network. A rebuild carries them onto the new lanes
    /// by each lane's lasting key (`ways`, `World::follow_lanes`).
    pub usual: crate::traffic::LaneMap<f32>,
    /// [r32-ids] (#16) Every lane's lasting key on the network the maps
    /// above are bound to (`LaneNetwork::lane_ways`). Not saved: made again
    /// when a load builds the lanes.
    #[serde(skip)]
    pub ways: crate::traffic::NetBound<Vec<crate::traffic::LaneWay>>,
}

/// [r19-midnight] A car chosen at midnight, bought shortly after
/// (`Vehicles::buys_due`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CarBuy {
    pub citizen: crate::citizens::CitizenId,
    pub household: crate::citizens::HouseholdId,
    pub model: VehicleModel,
    pub price: f32,
    /// The day it was chosen (its `wheels_day` is the next).
    pub day: u64,
    /// A trade-up after selling the old car: nothing more to it.
    pub trade_up: bool,
    /// Why, said once it is bought: transit (true) or the walks and rides.
    pub fed_up: Option<bool>,
    /// The bike goes once the car is bought (riding it is what hurt).
    pub sell_bike: bool,
}

impl Vehicles {
    pub fn note(&mut self, e: CarEvent) {
        *self.stats.events_total.entry(e.label().to_string()).or_insert(0) += 1;
        if e.creates() {
            self.stats.created_total += 1;
        } else {
            self.stats.destroyed_total += 1;
        }
    }

    /// Rebuild the kerb index from where cars stand.
    pub fn reindex_kerbs(&mut self) {
        self.kerbs.clear();
        self.kerbs_told = false;
        for (id, car) in &self.cars {
            if let Some(s) = car.spot().filter(|s| s.kind.on_street()) {
                if let Some(seg) = s.segment {
                    self.kerbs.entry(seg).or_default().insert((s.side, s.slot), id);
                }
            }
        }
    }

    /// Private cars parked, driving, and driving while looking for a space.
    pub fn counts(&self, traffic: &crate::traffic::Traffic) -> (usize, usize, usize) {
        let (mut parked, mut driving, mut searching) = (0, 0, 0);
        for car in self.cars.values() {
            match car.place {
                CarPlace::Parked(_) => parked += 1,
                CarPlace::Driving(cid) => {
                    driving += 1;
                    if traffic.cars.get(cid).is_some_and(|c| matches!(c.errand, Errand::Search { .. } | Errand::ToKerb | Errand::ToLot(_))) {
                        searching += 1;
                    }
                }
            }
        }
        (parked, driving, searching)
    }
}

/// The five traits of `nd_minds::Personality` (sociability, ambition,
/// hedonism, caution, curiosity), drawn from the seed the same way, for
/// choices the sim makes itself (how to travel).
pub use crate::citizens::traits_of;

/// What a bike costs at a shop.
pub const BIKE_PRICE: f32 = 45.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fleet_name_cuts_on_char_boundaries() {
        // [RS1] A multi-byte char across byte 30/31 must not panic.
        for pad in 0..8 {
            let name = format!("{} Café Sōma Kitchen Supplies Ltd", "x".repeat(24 + pad));
            let f = FleetName::new(&name);
            assert!(f.as_str().len() <= FleetName::MAX);
            assert!(name.starts_with(f.as_str()));
        }
        let long = "ō".repeat(40);
        let f = FleetName::new(&long);
        assert!(!f.is_empty() && f.as_str().len() <= FleetName::MAX);
        assert_eq!(FleetName::new("Short Name").as_str(), "Short Name");
    }

    #[test]
    fn hedonism_matches_the_personality() {
        for seed in [1u64, 42, 9_999, 123_456_789] {
            let p = nd_minds::Personality::from_seed(seed);
            assert_eq!(hedonism_of(seed), p.hedonism);
        }
    }

    #[test]
    fn poor_buy_old_and_rich_buy_new() {
        let mut rng = SimRng::seed_from_u64(3);
        for _ in 0..200 {
            let poor = VehicleModel::for_owner(20.0, 45, 0.5, &mut rng);
            assert_eq!(poor.class, VehicleClass::Cheap);
            assert!(poor.wear >= 1 && !poor.tuned);
            let rich = VehicleModel::for_owner(HIGH_INCOME + 50.0, 50, 0.2, &mut rng);
            assert_eq!(rich.class, VehicleClass::Expensive);
            assert_eq!(rich.wear, 0);
            assert!(!rich.tuned, "only the young tune");
        }
    }

    #[test]
    fn young_rich_hedonists_soup_up() {
        let mut rng = SimRng::seed_from_u64(5);
        let n = 400;
        let flashy = (0..n).filter(|_| {
            let m = VehicleModel::for_owner(HIGH_INCOME + 50.0, 24, 0.95, &mut rng);
            m.tuned || m.body == BodyType::AkiraBike
        });
        let k = flashy.count();
        assert!(k > n / 3, "{k} of {n}");
        let old = (0..n).filter(|_| {
            let m = VehicleModel::for_owner(HIGH_INCOME + 50.0, 60, 0.95, &mut rng);
            m.tuned
        });
        assert_eq!(old.count(), 0);
    }

    #[test]
    fn the_young_ride_motorcycles_more() {
        let mut rng = SimRng::seed_from_u64(9);
        let bikes = |age: u8, rng: &mut SimRng| (0..1000).filter(|_| VehicleModel::for_owner(80.0, age, 0.3, rng).body.two_wheeler()).count();
        let young = bikes(22, &mut rng);
        let old = bikes(55, &mut rng);
        assert!(young > old * 2, "young {young} old {old}");
    }

    #[test]
    fn trucks_follow_their_cargo() {
        let mut rng = SimRng::seed_from_u64(1);
        assert_eq!(VehicleModel::for_cargo(Resource::Groceries, Some(BusinessKind::Grocery), false, false, &mut rng).livery, Livery::Grocery);
        assert_eq!(VehicleModel::for_cargo(Resource::Grain, None, false, true, &mut rng).body, BodyType::Semi);
        assert_eq!(VehicleModel::for_cargo(Resource::Parts, None, true, false, &mut rng).livery, Livery::Construction);
        assert_eq!(VehicleModel::delivery(BusinessKind::GadgetShop, &mut rng).livery, Livery::Parcels);
        assert!(VehicleModel::bus(3, &mut rng).body.is_bus());
    }

    #[test]
    fn an_old_car_without_a_model_loads_as_a_mid_sedan() {
        let m: VehicleModel = ron::from_str("()").unwrap();
        assert_eq!(m, VehicleModel::default());
        assert_eq!(m.body, BodyType::Sedan);
        let m2 = VehicleModel { tuned: true, livery: Livery::Pizza, ..Default::default() };
        let back: VehicleModel = ron::from_str(&ron::to_string(&m2).unwrap()).unwrap();
        assert_eq!(back, m2);
    }
}
