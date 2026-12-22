//! [r13-catalogue] The goods and business catalogue: the one place where
//! the facts about every good (`market::Resource`) and every kind of
//! business (`market::BusinessKind`) are written down. Everything else
//! reads them from here: `Resource::label`/`base_price`, the box a good
//! ships in (`rail::BoxKind::for_resource`), the lorry body
//! (`vehicle::VehicleModel::for_cargo`), what flies, recipes, opening
//! hours, the land uses a kind grows on, the inspector's line about it.
//!
//! Two tables, one row per variant, in the enums' order: [`GOODS`] and
//! [`BUSINESSES`]; and the building sites' bill of materials,
//! bills of materials ([`BUILD_MIXES`], [`site_bill`]). Adding a good or a kind of business means adding its
//! variant at the end of its enum and a row here; the exhaustive matches in
//! [`good_index`] and [`business_index`] fail to compile until the row is
//! there, and `tests` checks each row sits at its variant's index.
//! `docs/catalogue.md` has the checklist.
//!
//! Who makes and who uses a good is not written twice: it is read off the
//! recipes ([`makers`], [`users`]); flows outside the recipes (scrap steel
//! cut from old boxes, recovered plastics) are in the good's `note`.

use crate::clock::Hours;
use crate::market::{BusinessKind, Resource};
use crate::rail::BoxKind;
use crate::vehicle::BodyType;
use crate::zoning::LandUse;
use crate::food_trucks::{SpotKind, TruckKind};
use crate::companies::Specialty;
use crate::shore::JettyKind;
use crate::tax::TaxCategory;
use crate::pressure::PressureKind;
use crate::vehicle::Livery;

use BusinessKind as K;
use Resource as R;

// ── goods ──────────────────────────────────────────────────────────────────

/// What sort of thing a good is, for the UI's grouping and the coming
/// supplies review (round 14 adds `BuildingMaterial`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GoodCategory {
    /// Crops and animals off the farms.
    Farm,
    /// Food made from them, for the shops and kitchens.
    Food,
    /// The catch and what is cut from it.
    Seafood,
    /// Oil and what is refined from it.
    Petrochemical,
    /// Rock, ore and metal.
    Minerals,
    /// Parts and electronics for the plants and shops.
    Manufactured,
    /// Finished goods sold to citizens.
    Consumer,
    /// Paintings and sculpture.
    Culture,
    /// [r14-materials] What buildings are built of: cement, sand and
    /// gravel, brick, glass, steel, timber and the fit-out.
    BuildingMaterial,
    /// [r17-goods] Drinks: beer, spirits, soft drinks.
    Drinks,
    /// [r17-goods] Medicines.
    Pharmaceutical,
    /// [r17-goods] Logs off the forests.
    Forestry,
    /// [r17-goods] Cloth and clothes.
    Textiles,
    /// [r17-goods] Nuclear fuel.
    Nuclear,
}

impl GoodCategory {
    pub fn label(self) -> &'static str {
        match self {
            GoodCategory::Farm => "farm",
            GoodCategory::Food => "food",
            GoodCategory::Seafood => "seafood",
            GoodCategory::Petrochemical => "petrochemical",
            GoodCategory::Minerals => "minerals",
            GoodCategory::Manufactured => "manufactured",
            GoodCategory::Consumer => "consumer",
            GoodCategory::Culture => "culture",
            GoodCategory::BuildingMaterial => "building material",
            GoodCategory::Drinks => "drinks",
            GoodCategory::Pharmaceutical => "pharmaceutical",
            GoodCategory::Forestry => "forestry",
            GoodCategory::Textiles => "textiles",
            GoodCategory::Nuclear => "nuclear",
        }
    }
}

/// What one unit of a good stands for (the sim counts plain units; this is
/// what the inspector can call them).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit {
    Tonne,
    Crate,
    Pallet,
    Kilolitre,
    Head,
    Piece,
}

impl Unit {
    pub fn label(self) -> &'static str {
        match self {
            Unit::Tonne => "t",
            Unit::Crate => "crates",
            Unit::Pallet => "pallets",
            Unit::Kilolitre => "kL",
            Unit::Head => "head",
            Unit::Piece => "pieces",
        }
    }
}

/// One good: every fact about it.
#[derive(Clone, Copy, Debug)]
pub struct GoodRow {
    pub resource: Resource,
    /// Its name in the UI, the remote API and the reports.
    pub label: &'static str,
    pub category: GoodCategory,
    pub unit: Unit,
    /// Reference price per unit; the outer market trades around it.
    pub base_price: f32,
    /// The container it travels in by rail, sea and box lorry.
    pub ships: BoxKind,
    /// The lorry body a local delivery of it comes in (long hauls come
    /// by semi, building sites by the builders' trucks).
    pub truck: BodyType,
    /// Hours of its own output a business keeps before shipping the rest
    /// out of town.
    pub export_keep_hours: f32,
    /// How much harder than an ordinary load a lorry full of it is on the
    /// road (`crate::road_wear::HEAVY` times this).
    pub road_wear: f32,
    /// Sold to citizens directly, not to other businesses.
    pub retail: bool,
    /// Flown in when an airport can take it: dear and wanted fast.
    pub by_air: bool,
    /// Flows outside the recipes: where else it comes from and goes.
    pub note: &'static str,
    /// [r14-materials] A local maker of this good sells its stock as this
    /// one (the smelter's billets as structural steel, the strip mine's
    /// rock as sand and gravel, the refinery's plastics as pipe): who makes
    /// it in town without a recipe of its own ([`makers`] counts them).
    pub local_from: Option<Resource>,
}

const GOOD_BASE: GoodRow = GoodRow {
    resource: R::Produce,
    label: "",
    category: GoodCategory::Food,
    unit: Unit::Crate,
    base_price: 1.0,
    ships: BoxKind::Dry,
    truck: BodyType::BoxVan,
    export_keep_hours: 48.0,
    road_wear: 1.0,
    retail: false,
    by_air: false,
    note: "",
    local_from: None,
};

/// Every good, in `Resource` order.
pub const GOODS: [GoodRow; Resource::COUNT] = [
    GoodRow {
        resource: R::Produce,
        label: "produce",
        category: GoodCategory::Farm,
        unit: Unit::Crate,
        base_price: 2.0,
        ships: BoxKind::Reefer,
        truck: BodyType::PanelTruck,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: false,
        by_air: false,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Grain,
        label: "grain",
        category: GoodCategory::Farm,
        unit: Unit::Tonne,
        base_price: 1.0,
        ships: BoxKind::OpenTop,
        truck: BodyType::PanelTruck,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: false,
        by_air: false,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Flour,
        label: "flour",
        category: GoodCategory::Food,
        unit: Unit::Pallet,
        base_price: 2.4,
        ships: BoxKind::Dry,
        truck: BodyType::PanelTruck,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: false,
        by_air: false,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::BakedGoods,
        label: "baked goods",
        category: GoodCategory::Food,
        unit: Unit::Crate,
        base_price: 4.5,
        ships: BoxKind::Dry,
        truck: BodyType::DeliveryVan,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: true,
        by_air: false,
        note: "Also every meal the eateries cook and sell over the counter.",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Meat,
        label: "meat",
        category: GoodCategory::Food,
        unit: Unit::Crate,
        base_price: 7.0,
        ships: BoxKind::Reefer,
        truck: BodyType::BoxVan,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: false,
        by_air: false,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Dairy,
        label: "dairy",
        category: GoodCategory::Food,
        unit: Unit::Crate,
        base_price: 3.0,
        ships: BoxKind::Reefer,
        truck: BodyType::BoxVan,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: false,
        by_air: false,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Groceries,
        label: "groceries",
        category: GoodCategory::Consumer,
        unit: Unit::Pallet,
        base_price: 6.0,
        ships: BoxKind::Dry,
        truck: BodyType::DeliveryVan,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: true,
        by_air: false,
        note: "Bought in from outside at no markup when the grocers' shelves run bare.",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Parts,
        label: "parts",
        category: GoodCategory::Manufactured,
        unit: Unit::Pallet,
        base_price: 9.0,
        ships: BoxKind::Dry,
        truck: BodyType::Semi,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: false,
        by_air: false,
        note: "Sold to building sites as wiring and fixtures (their `local_from`); also the stand-in cargo of rubble lorries.",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Electronics,
        label: "electronics",
        category: GoodCategory::Manufactured,
        unit: Unit::Pallet,
        base_price: 45.0,
        ships: BoxKind::Dry,
        truck: BodyType::BoxVan,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: false,
        by_air: true,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Goods,
        label: "goods",
        category: GoodCategory::Consumer,
        unit: Unit::Pallet,
        base_price: 60.0,
        ships: BoxKind::Dry,
        truck: BodyType::DeliveryVan,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: true,
        by_air: false,
        note: "Partly flown in at international airports (`airport::GOODS_BY_AIR`); the stand-in cargo of cargo-hub runs.",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Crude,
        label: "crude oil",
        category: GoodCategory::Petrochemical,
        unit: Unit::Kilolitre,
        base_price: 4.0,
        ships: BoxKind::Tank,
        truck: BodyType::Semi,
        export_keep_hours: 48.0,
        road_wear: 2.0,
        retail: false,
        by_air: false,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Fuel,
        label: "fuel",
        category: GoodCategory::Petrochemical,
        unit: Unit::Kilolitre,
        base_price: 12.0,
        ships: BoxKind::Tank,
        truck: BodyType::Semi,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: false,
        by_air: false,
        note: "The stand-in cargo of fuel runs to yards and lots (`world/industry.rs`).",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Plastics,
        label: "plastics",
        category: GoodCategory::Petrochemical,
        unit: Unit::Tonne,
        base_price: 16.0,
        ships: BoxKind::Dry,
        truck: BodyType::BoxVan,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: false,
        by_air: false,
        note: "Pellets in bags, in a dry box (a tank container until r13). Also recovered from waste.",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Fish,
        label: "fish",
        category: GoodCategory::Seafood,
        unit: Unit::Crate,
        base_price: 3.0,
        ships: BoxKind::Reefer,
        truck: BodyType::BoxVan,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: false,
        by_air: false,
        note: "Also landed by the fishing boats (`world/fishing.rs`).",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Livestock,
        label: "livestock",
        category: GoodCategory::Farm,
        unit: Unit::Head,
        base_price: 3.5,
        ships: BoxKind::Dry,
        truck: BodyType::Semi,
        export_keep_hours: 48.0,
        road_wear: 1.6,
        retail: false,
        by_air: false,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Ore,
        label: "ore",
        category: GoodCategory::Minerals,
        unit: Unit::Tonne,
        base_price: 6.0,
        ships: BoxKind::OpenTop,
        truck: BodyType::Semi,
        export_keep_hours: 48.0,
        road_wear: 2.5,
        retail: false,
        by_air: false,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Fillets,
        label: "fish fillets",
        category: GoodCategory::Seafood,
        unit: Unit::Crate,
        base_price: 6.0,
        ships: BoxKind::Reefer,
        truck: BodyType::BoxVan,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: false,
        by_air: false,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Art,
        label: "art",
        category: GoodCategory::Culture,
        unit: Unit::Piece,
        base_price: 30.0,
        ships: BoxKind::Dry,
        truck: BodyType::BoxVan,
        export_keep_hours: 48.0,
        road_wear: 1.0,
        retail: false,
        by_air: true,
        note: "Galleries sell it on to visitors (`world/pressure.rs`).",
        ..GOOD_BASE
    },
    // Dear enough that a smelter on local ore pays its way shipping ingots out
    // of town at the export discount; ingots have no local buyer, so they go as
    // soon as a lorryload stands in the yard.
    GoodRow {
        resource: R::Metal,
        label: "metal",
        category: GoodCategory::Minerals,
        unit: Unit::Tonne,
        base_price: 75.0,
        ships: BoxKind::Dry,
        truck: BodyType::Semi,
        export_keep_hours: 8.0,
        road_wear: 2.5,
        retail: false,
        by_air: false,
        note: "Also steel cut from worn-out containers at scrap yards (`World::cut_up_boxes`) and recovered from waste; scrap steel goes to building sites first (structural steel, rebar and a shack's scrap, `site_bill`).",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Cement,
        label: "cement",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Tonne,
        base_price: 6.0,
        ships: BoxKind::Bulk,
        truck: BodyType::CementTanker,
        export_keep_hours: 24.0,
        road_wear: 2.0,
        note: "[r17-goods] Burnt from limestone at a cement works in town, else imported. Powder in bulk boxes or a cement tanker, to the batching plants (which mix it into ready-mix concrete for the sites) and bagged at the builders' merchant.",
        local_from: None,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Aggregate,
        label: "sand and gravel",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Tonne,
        base_price: 4.0,
        ships: BoxKind::OpenTop,
        truck: BodyType::Tipper,
        export_keep_hours: 24.0,
        road_wear: 2.0,
        note: "Dug by the strip mines (sold from their rock stock) or imported. Tipped at building sites for foundations, concrete and paths.",
        local_from: Some(R::Ore),
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Bricks,
        label: "bricks and blocks",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Tonne,
        base_price: 5.0,
        ships: BoxKind::Dry,
        truck: BodyType::Flatbed,
        export_keep_hours: 24.0,
        road_wear: 1.8,
        note: "Imported for now (no brickworks yet). Pallets on a flatbed. The walls of brick rows and the block infill of concrete frames.",
        local_from: None,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Glass,
        label: "glass",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Tonne,
        base_price: 20.0,
        ships: BoxKind::Dry,
        truck: BodyType::Flatbed,
        export_keep_hours: 24.0,
        road_wear: 1.2,
        note: "Imported for now. Panes on A-frame racks. Windows everywhere; the curtain walls of glass towers.",
        local_from: None,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Steel,
        label: "structural steel",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Tonne,
        base_price: 80.0,
        ships: BoxKind::FlatRack,
        truck: BodyType::Flatbed,
        export_keep_hours: 24.0,
        road_wear: 2.5,
        note: "Rolled from the smelters' billets or cut from old boxes at scrap yards (scrap first), else imported. On flat racks. Frames of glass towers, sheds and plants.",
        local_from: Some(R::Metal),
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Rebar,
        label: "rebar",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Tonne,
        base_price: 72.0,
        ships: BoxKind::FlatRack,
        truck: BodyType::Flatbed,
        export_keep_hours: 24.0,
        road_wear: 2.5,
        note: "From the smelters and scrap yards like structural steel, else imported. Bundles of bar on flat racks. Inside every concrete foundation and frame.",
        local_from: Some(R::Metal),
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Timber,
        label: "timber",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Tonne,
        base_price: 8.0,
        ships: BoxKind::FlatRack,
        truck: BodyType::Flatbed,
        export_keep_hours: 24.0,
        road_wear: 1.4,
        note: "[r17-goods] Sawn from logs at the saw mills in town (boards sold straight to the builders and the merchants), else imported. Floors and roofs of brick rows, the frames of houses and shacks.",
        local_from: None,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Roofing,
        label: "roofing",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Pallet,
        base_price: 10.0,
        ships: BoxKind::Dry,
        truck: BodyType::Curtainsider,
        export_keep_hours: 24.0,
        road_wear: 1.0,
        note: "Imported for now. Tiles, slates and metal sheet: every roof.",
        local_from: None,
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Insulation,
        label: "insulation",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Pallet,
        base_price: 12.0,
        ships: BoxKind::Dry,
        truck: BodyType::Curtainsider,
        export_keep_hours: 24.0,
        road_wear: 1.0,
        note: "Foam board from the refinery's or chemical works' plastics, else imported. Bulky and light. In walls and roofs.",
        local_from: Some(R::Plastics),
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Pipe,
        label: "pipe and plumbing",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Pallet,
        base_price: 14.0,
        ships: BoxKind::FlatRack,
        truck: BodyType::Flatbed,
        export_keep_hours: 24.0,
        road_wear: 1.0,
        note: "Plastic pipe from the refinery's or chemical works' plastics, else imported. Water, drains and gas in the fit-out; process pipe at plants.",
        local_from: Some(R::Plastics),
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Wiring,
        label: "wiring and electrical",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Crate,
        base_price: 14.0,
        ships: BoxKind::Dry,
        truck: BodyType::BoxVan,
        export_keep_hours: 24.0,
        road_wear: 1.0,
        note: "Cable and switchgear from the parts fabs, else imported. The electrical fit-out.",
        local_from: Some(R::Parts),
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Fixtures,
        label: "fixtures and fittings",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Crate,
        base_price: 12.0,
        ships: BoxKind::Dry,
        truck: BodyType::PanelTruck,
        export_keep_hours: 24.0,
        road_wear: 1.0,
        note: "Doors, kitchens, sanitaryware and lifts from the parts fabs, else imported. The last stage of every building.",
        local_from: Some(R::Parts),
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Paint,
        label: "paint",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Crate,
        base_price: 14.0,
        ships: BoxKind::Dry,
        truck: BodyType::BoxVan,
        export_keep_hours: 24.0,
        road_wear: 1.0,
        note: "Tins of paint and finishes from the refinery's or chemical works' plastics, else imported. The fit-out.",
        local_from: Some(R::Plastics),
        ..GOOD_BASE
    },
    // -- [r17-goods] new goods and chains (Harvey 2026-11-22) --
    GoodRow {
        resource: R::Drinks,
        label: "drinks",
        category: GoodCategory::Drinks,
        unit: Unit::Crate,
        base_price: 5.0,
        ships: BoxKind::Dry,
        truck: BodyType::DrinksTruck,
        road_wear: 1.2,
        note: "Beer, spirits and soft drinks, imported until a brewery, distillery or bottling plant opens (`PressureKind::Brewery`). Kegs and crates on a side-loading drinks lorry. The bars and clubs pour them; restaurants and grocers stock them.",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Medicine,
        label: "medicine",
        category: GoodCategory::Pharmaceutical,
        unit: Unit::Crate,
        base_price: 30.0,
        ships: BoxKind::Reefer,
        truck: BodyType::BoxVan,
        by_air: true,
        note: "Also bought by the hospitals for their wards (`World::hospital_supplies`): from a drug maker in town, else imported at the city's cost.",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Limestone,
        label: "limestone",
        category: GoodCategory::Minerals,
        unit: Unit::Tonne,
        base_price: 3.0,
        ships: BoxKind::OpenTop,
        truck: BodyType::Tipper,
        road_wear: 2.5,
        note: "Quarried in town or imported, for the cement works' kilns.",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Concrete,
        label: "ready-mix concrete",
        category: GoodCategory::BuildingMaterial,
        unit: Unit::Tonne,
        base_price: 6.0,
        ships: BoxKind::Bulk,
        truck: BodyType::Mixer,
        export_keep_hours: 6.0,
        road_wear: 2.0,
        note: "Mixed at a batching plant from cement and sand and gravel, and driven to the sites in mixer lorries; from a batching plant out of town until one opens (`PressureKind::BatchingPlant`). Every building site's foundations, frames and slabs (`site_bill`).",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Logs,
        label: "logs",
        category: GoodCategory::Forestry,
        unit: Unit::Tonne,
        base_price: 3.5,
        ships: BoxKind::FlatRack,
        truck: BodyType::Flatbed,
        road_wear: 1.8,
        note: "Felled in the forests out of town: always imported, by log train (flat wagons) where a freight yard is, else by log lorry. Sawn into timber at the saw mills.",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Cloth,
        label: "cloth",
        category: GoodCategory::Textiles,
        unit: Unit::Pallet,
        base_price: 8.0,
        ships: BoxKind::Dry,
        truck: BodyType::Curtainsider,
        note: "Bolts of cotton and synthetic cloth from the textile mills, else imported.",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::Clothing,
        label: "clothing",
        category: GoodCategory::Textiles,
        unit: Unit::Crate,
        base_price: 18.0,
        ships: BoxKind::Dry,
        truck: BodyType::BoxVan,
        note: "Sewn in the garment workshops, else imported; sold by the clothes shops and the fashion district's wholesalers.",
        ..GOOD_BASE
    },
    GoodRow {
        resource: R::NuclearFuel,
        label: "nuclear fuel",
        category: GoodCategory::Nuclear,
        unit: Unit::Piece,
        base_price: 4000.0,
        ships: BoxKind::Dry,
        truck: BodyType::FlaskCarrier,
        road_wear: 2.5,
        note: "Fuel assemblies for a nuclear plant, never sold in town: brought in from out of town in a shielded flask by an escorted convoy when a plant is built and when it needs refuelling (`World::nuclear_fuel_hourly`), paid by the city.",
        ..GOOD_BASE
    },
];

// ── businesses ─────────────────────────────────────────────────────────────

/// One kind of business: every fact about it the economy, the UI and the
/// places to go out read.
#[derive(Clone, Copy, Debug)]
pub struct BusinessRow {
    pub kind: BusinessKind,
    /// Its name in the UI; the remote API's key is this in snake case.
    pub label: &'static str,
    /// What it buys and makes, per filled job per hour.
    pub inputs: &'static [(Resource, f32)],
    pub outputs: &'static [(Resource, f32)],
    /// When the doors are open (and the shifts run).
    pub hours: Hours,
    /// Serves citizens at the door: how many at once per job.
    pub customers_per_job: Option<u16>,
    /// Most floors a building of this kind goes up with.
    pub max_floors: Option<u8>,
    /// Stock it tries to keep of each input, in hours of production.
    pub stock_hours: f32,
    /// Sells what it makes over the counter to whoever walks in.
    pub walk_in: Option<Resource>,
    /// What a household's delivery bot orders from it, and how much.
    pub home_order: Option<(Resource, f32)>,
    /// Starting money against an ordinary business's (heavy industry
    /// starts with a bigger float).
    pub start_capital: f32,
    /// Part of the food chain, farm to shelf: staffed first, orders ahead.
    pub food: bool,
    /// A place people go out to and pay at the door by the hour, besides
    /// the places to eat and go out (`crate::leisure`), which always are.
    pub outing: bool,
    /// Sleeps visitors from out of town.
    pub lodging: bool,
    /// Opens only on a lot that runs down to the water.
    pub waterfront: bool,
    /// Opened only where its site or a pressure calls for it, never the
    /// market's pick for a plain lot.
    pub needs_site: bool,
    /// Students drop in by campus.
    pub student_trade: bool,
    /// Parks lorries in bays.
    pub truck_lot: bool,
    /// Fouls the air (the inspector says so).
    pub fouls_air: bool,
    /// What an hour's tab costs here against a nightclub round.
    pub tab: f32,
    /// [leisure] Share of an hour's takings paid out of town for what is
    /// on (the film, the touring company, the band, the comic).
    pub booking_share: f32,
    /// [leisure] Somewhere a parent takes the children before nine.
    pub family_friendly: bool,
    /// [leisure] Somewhere for a date.
    pub date_spot: bool,
    /// [leisure] How loud it is out on the street, `0..1`.
    pub loudness: f32,
    /// [leisure] Trash a worker's day leaves here against its land use's
    /// rate.
    pub trash: f32,
    /// [leisure] Land value it lifts round it beyond its land use's
    /// splat: `(radius, weight)`.
    pub land_value_lift: Option<(f32, f32)>,
    /// The word over its shopfront (a tenant's sign); `None` keeps the
    /// plain lit board.
    pub sign: Option<&'static [u8]>,
    /// The inspector's line about what it does for the town; `{dirt}`
    /// becomes the pollution clause for the dirty ones. `None`: the
    /// inspector says it by its industry.
    pub about: Option<&'static str>,
    // ── [r16-tidy] facts that were lists keyed on the kind elsewhere ──
    /// Its vans' livery (was `vehicle.rs` `Livery::for_business`).
    pub livery: Livery,
    /// Runs vehicles of its own (cabs, tow trucks, bin lorries, trucking)
    /// besides the liveried vans (`companies::runs_fleet` is this or a
    /// livery).
    pub fleet: bool,
    /// Grows a yard of vehicles: a bigger yard first, then depots across
    /// town (was `companies::yard_trade`).
    pub grows_yards: bool,
    /// A shop that grows a store into a chain (was `companies::shop_chain`).
    pub chain: bool,
    /// Least lot area its site needs, m² (a forecourt of cars, a yard; was
    /// `companies::min_area`).
    pub min_area: f32,
    /// The specialty of a corp grown out of it (was
    /// `Specialty::of_origin`).
    pub specialty: Specialty,
    /// Tied to its ground (a farm, a well, a port, a mine): never packs up
    /// to move when its building is bought out (was `world/relocate.rs`
    /// `rooted`).
    pub rooted: bool,
    /// Fits a shop unit in a tenanted building (was `world/tenants.rs`
    /// `fits_shopfront`).
    pub shopfront: bool,
    /// One of the places to eat or go out (was the `leisure::EATERIES` and
    /// `NIGHTS_OUT` lists, now read off this column).
    pub leisure: LeisureGroup,
    /// Its line in the business tax schedule (was
    /// `TaxCategory::of_business`).
    pub tax: TaxLine,
    /// The jetty it builds on the water (was `World::jetty_kind_for`).
    pub jetty: Option<JettyKind>,
    /// What the land market may do with it (was the TaxiCompany/CargoHub
    /// lists in the buyers).
    pub market_role: MarketRole,
    /// How it grows once it does well (was `estate::branches`'s label match
    /// and the in-place lists).
    pub growth: Growth,
    /// Share of its output ground contamination costs, per unit of
    /// contamination (`World::industry_hourly`; the inspector says it).
    pub soil_loss: f32,
    /// [r37-econ] (audit item 59, refactor review Step 7.1) The pressure
    /// that asks for one more of it (was `PressureKind::business`'s match).
    pub pressure: Option<PressureKind>,
    /// [r42-density] Gross floor area one post takes here, m2 (a real place of
    /// its kind fully staffed: an office 14, a shop 25-30, a kitchen 15, a
    /// works 35-60). 0: it works its ground, not its floors (a farm, a pit,
    /// a yard, a parking lot), and its posts go by the plot (`crate::posts`).
    pub floor_per_post: f32,
}

/// A kind's place in the land market: an ordinary trade, or one the
/// market leaves standing as it is or treats apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketRole {
    /// An ordinary trade: bought, sold, rebuilt and grown by the market.
    Ordinary,
    /// The city's own trade (a cargo hub): paid for by the city, never
    /// bought or torn down by the market.
    CityRun,
    /// A yard of vehicles that is what it is (a taxi company): never bought
    /// or torn down by the market.
    Fleet,
    /// Office work (the city's offices): paid for by the city, keeps its
    /// trade when rebuilt.
    Office,
    /// A car park: bought like any plot, but no going concern a corp buys
    /// or a trade that extends.
    CarPark,
}

impl MarketRole {
    /// Stands as what it is: the market never buys it, nor tears it down
    /// for a new tier.
    pub const fn kept(self) -> bool {
        matches!(self, MarketRole::Fleet | MarketRole::CityRun)
    }

    /// A going concern a corp buys, or a trade that extends its building:
    /// not a kept yard or a car park.
    pub const fn going_concern(self) -> bool {
        matches!(self, MarketRole::Ordinary | MarketRole::Office)
    }

    /// Its staff are paid for by the city, not out of the takings.
    pub const fn public(self) -> bool {
        matches!(self, MarketRole::Office | MarketRole::CityRun)
    }
}

/// How a kind grows once it does well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Growth {
    /// Closes and rebuilds across the plots it buys.
    Rebuild,
    /// Spreads over the empty plots it buys while it stays open (a pit dug
    /// wider, more wells, more bays).
    InPlace,
    /// A farm: fields, pastures and pens, spread in place furthest
    /// (`FARM_SITE_LOTS`).
    Farm,
    /// Opens branches across the city rather than buying the plots next
    /// door (taxi firms, bakeries' pizza, tow and repair yards).
    Branches,
}

/// [r16-tidy] Which of the places to eat or go out a kind is
/// (`crate::leisure`; the nightclub, `Venue`, keeps its own rules).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeisureGroup {
    None,
    /// A place to eat (`leisure::EATERIES`).
    Eatery,
    /// A place to go out (`leisure::NIGHTS_OUT`).
    NightOut,
}

/// [r16-tidy] A kind's line in the business tax schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaxLine {
    /// Not taxed as a business (homes, the city's own places).
    None,
    /// Always this line.
    Fixed(TaxCategory),
    /// The nightlife line of its building's tier.
    Nightlife,
}

/// [r16-tidy] The kinds of a [`LeisureGroup`], in `BusinessKind` order (`N`
/// must be their count: checked at compile time).
pub const fn kinds_in<const N: usize>(g: LeisureGroup) -> [BusinessKind; N] {
    let mut out = [K::Office; N];
    let (mut i, mut n) = (0, 0);
    while i < BusinessKind::COUNT {
        if BUSINESSES[i].leisure as u8 == g as u8 {
            assert!(n < N, "more kinds in the group than N");
            out[n] = BUSINESSES[i].kind;
            n += 1;
        }
        i += 1;
    }
    assert!(n == N, "fewer kinds in the group than N");
    out
}

const BASE: BusinessRow = BusinessRow {
    kind: K::Office,
    label: "",
    inputs: &[],
    outputs: &[],
    hours: Hours::ALWAYS,
    customers_per_job: None,
    max_floors: None,
    stock_hours: 24.0,
    walk_in: None,
    home_order: None,
    start_capital: 1.0,
    food: false,
    outing: false,
    lodging: false,
    waterfront: false,
    needs_site: false,
    student_trade: false,
    truck_lot: false,
    fouls_air: false,
    tab: 1.0,
    booking_share: 0.0,
    family_friendly: false,
    date_spot: false,
    loudness: 0.1,
    trash: 1.0,
    land_value_lift: None,
    sign: None,
    about: None,
    livery: Livery::None,
    fleet: false,
    grows_yards: false,
    chain: false,
    min_area: 0.0,
    // (Every row sets its own.)
    specialty: Specialty::Industry,
    rooted: false,
    shopfront: false,
    leisure: LeisureGroup::None,
    tax: TaxLine::None,
    jetty: None,
    market_role: MarketRole::Ordinary,
    growth: Growth::Rebuild,
    soil_loss: 0.0,
    pressure: None,
    floor_per_post: 0.0,
};

// Inspector lines shared by several kinds.
const FARMING: &str = "Farming: grows food for the mills, dairies and shops, with lorries in and out.";
const FISH_PROCESSING: &str = "Fish processing: takes in the catch and sends food on to the shops, with lorries in and out{dirt}.";
const FOOD_PROCESSING: &str = "Food processing: farm produce in, food out to the bakeries and shops{dirt}.";
const CORNER_SHOP: &str = "Feeds the neighbourhood: people on foot drop in to shop, and a street of shops draws more.";
const GOING_OUT: &str = "Somewhere to go out: draws crowds (and some noise) in the evenings.";

/// Every kind of business, in `BusinessKind` order.
pub const BUSINESSES: [BusinessRow; BusinessKind::COUNT] = [
    // hours: Plants run two shifts.
    BusinessRow {
        kind: K::VertFarm,
        floor_per_post: 50.0,
        label: "vertical farm",
        outputs: &[(R::Produce, 3.0)],
        hours: Hours::new(6, 22),
        food: true,
        about: Some(FARMING),
        livery: Livery::Grocery,
        specialty: Specialty::Food,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Farming),
        soil_loss: 0.5,
        ..BASE
    },
    BusinessRow {
        kind: K::GrainFarm,
        label: "grain farm",
        outputs: &[(R::Grain, 4.0)],
        hours: Hours::new(6, 22),
        food: true,
        about: Some(FARMING),
        livery: Livery::Utility,
        specialty: Specialty::Food,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Farming),
        growth: Growth::Farm,
        soil_loss: 0.9,
        ..BASE
    },
    BusinessRow {
        kind: K::ProteinVat,
        floor_per_post: 60.0,
        label: "protein vat",
        inputs: &[(R::Grain, 1.0)],
        outputs: &[(R::Meat, 1.0)],
        hours: Hours::new(6, 22),
        food: true,
        about: Some(FARMING),
        livery: Livery::Grocery,
        specialty: Specialty::Food,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Farming),
        ..BASE
    },
    BusinessRow {
        kind: K::Dairy,
        floor_per_post: 60.0,
        label: "dairy",
        inputs: &[(R::Grain, 0.5)],
        outputs: &[(R::Dairy, 1.5)],
        hours: Hours::new(6, 22),
        food: true,
        about: Some(FARMING),
        livery: Livery::Grocery,
        specialty: Specialty::Food,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Farming),
        growth: Growth::Farm,
        soil_loss: 0.7,
        ..BASE
    },
    // Milling is automated: a hand runs six of grain an hour. At two the mill added too little to
    // what it bought to pay its wages.
    BusinessRow {
        kind: K::Mill,
        floor_per_post: 60.0,
        label: "mill",
        inputs: &[(R::Grain, 6.0)],
        outputs: &[(R::Flour, 6.0)],
        hours: Hours::new(6, 22),
        food: true,
        about: Some(FOOD_PROCESSING),
        livery: Livery::Utility,
        specialty: Specialty::Food,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Farming),
        jetty: Some(JettyKind::Cargo),
        ..BASE
    },
    BusinessRow {
        kind: K::Fab,
        floor_per_post: 40.0,
        label: "parts fab",
        outputs: &[(R::Parts, 1.0)],
        hours: Hours::new(6, 22),
        livery: Livery::Utility,
        specialty: Specialty::Industry,
        tax: TaxLine::Fixed(TaxCategory::Manufacturing),
        jetty: Some(JettyKind::Cargo),
        ..BASE
    },
    // Two parts (18 at base) make 0.8 electronics (36); at 0.4 the plant added nothing to what it
    // bought and could never pay wages.
    BusinessRow {
        kind: K::Assembly,
        floor_per_post: 35.0,
        label: "assembly plant",
        inputs: &[(R::Parts, 2.0)],
        outputs: &[(R::Electronics, 0.8)],
        hours: Hours::new(6, 22),
        livery: Livery::Parcels,
        specialty: Specialty::Logistics,
        tax: TaxLine::Fixed(TaxCategory::Tech),
        jetty: Some(JettyKind::Cargo),
        ..BASE
    },
    // Shops pay town wages, so what a job adds to its inputs at base price covers its share of
    // them: a grocer's job adds about 80 a day against 54, a baker's about 59, a gadget seller's
    // about 84.
    BusinessRow {
        kind: K::Grocery,
        floor_per_post: 25.0,
        label: "grocery",
        inputs: &[(R::Produce, 1.0), (R::Flour, 0.4), (R::Meat, 0.3), (R::Dairy, 0.4), (R::Drinks, 0.3)],
        outputs: &[(R::Groceries, 4.0)],
        hours: Hours::new(7, 22),
        customers_per_job: Some(3),
        stock_hours: 36.0,
        walk_in: Some(R::Groceries),
        food: true,
        home_order: Some((R::Groceries, 4.0)),
        about: Some(CORNER_SHOP),
        livery: Livery::Grocery,
        chain: true,
        specialty: Specialty::Food,
        shopfront: true,
        tax: TaxLine::Fixed(TaxCategory::Grocery),
        ..BASE
    },
    BusinessRow {
        kind: K::Bakery,
        floor_per_post: 20.0,
        label: "bakery",
        inputs: &[(R::Flour, 1.2)],
        outputs: &[(R::BakedGoods, 4.0)],
        hours: Hours::new(6, 19),
        customers_per_job: Some(3),
        stock_hours: 36.0,
        walk_in: Some(R::BakedGoods),
        food: true,
        student_trade: true,
        home_order: Some((R::BakedGoods, 2.0)),
        about: Some(CORNER_SHOP),
        livery: Livery::Pizza,
        specialty: Specialty::Food,
        shopfront: true,
        tax: TaxLine::Fixed(TaxCategory::Bakery),
        growth: Growth::Branches,
        ..BASE
    },
    BusinessRow {
        kind: K::GadgetShop,
        floor_per_post: 30.0,
        label: "gadget shop",
        inputs: &[(R::Electronics, 0.5)],
        outputs: &[(R::Goods, 0.8)],
        hours: Hours::new(9, 20),
        customers_per_job: Some(3),
        stock_hours: 36.0,
        walk_in: Some(R::Goods),
        student_trade: true,
        home_order: Some((R::Goods, 1.0)),
        about: Some("Sells to the people round about; its customers come on foot and by car."),
        livery: Livery::Parcels,
        chain: true,
        specialty: Specialty::Logistics,
        shopfront: true,
        tax: TaxLine::Fixed(TaxCategory::GadgetShop),
        ..BASE
    },
    BusinessRow {
        kind: K::Venue,
        floor_per_post: 25.0,
        label: "venue",
        inputs: &[(R::Drinks, 0.36)],
        hours: Hours::new(18, 3),
        customers_per_job: Some(8),
        stock_hours: 36.0,
        outing: true,
        loudness: 0.9,
        about: Some(GOING_OUT),
        specialty: Specialty::Leisure,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    BusinessRow {
        kind: K::Office,
        floor_per_post: 14.0,
        label: "office",
        hours: Hours::new(8, 18),
        about: Some("Office work: steady, well-paid jobs. Its staff buy lunch and coffee nearby."),
        specialty: Specialty::Property,
        market_role: MarketRole::Office,
        ..BASE
    },
    BusinessRow {
        kind: K::Parking,
        label: "parking",
        hours: Hours::ALWAYS,
        about: Some("Drivers coming to this street pay to park here instead of circling the block."),
        specialty: Specialty::Motors,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Parking),
        market_role: MarketRole::CarPark,
        growth: Growth::InPlace,
        ..BASE
    },
    BusinessRow {
        kind: K::OilWell,
        label: "oil well",
        outputs: &[(R::Crude, 2.5)],
        hours: Hours::ALWAYS,
        fouls_air: true,
        specialty: Specialty::Energy,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Oil),
        growth: Growth::InPlace,
        ..BASE
    },
    BusinessRow {
        kind: K::Refinery,
        floor_per_post: 100.0,
        label: "refinery",
        inputs: &[(R::Crude, 1.5)],
        outputs: &[(R::Fuel, 0.8), (R::Plastics, 0.4)],
        hours: Hours::new(6, 22),
        fouls_air: true,
        specialty: Specialty::Energy,
        tax: TaxLine::Fixed(TaxCategory::Refinery),
        jetty: Some(JettyKind::Cargo),
        ..BASE
    },
    // Fuel is burnt by the hour in `World::industry_hourly`, which also pays the handling and bay
    // fees.
    BusinessRow {
        kind: K::ContainerYard,
        pressure: Some(PressureKind::ContainerStorage),
        label: "container yard",
        inputs: &[(R::Fuel, 0.15)],
        hours: Hours::ALWAYS,
        about: Some("Stores and loads containers for the freight trade: handling fees, and lorries in and out."),
        fleet: true,
        min_area: 500.0,
        specialty: Specialty::Logistics,
        tax: TaxLine::Fixed(TaxCategory::Logistics),
        jetty: Some(JettyKind::Cargo),
        ..BASE
    },
    BusinessRow {
        kind: K::FleetLot,
        label: "truck and bus lot",
        inputs: &[(R::Fuel, 0.1)],
        hours: Hours::ALWAYS,
        truck_lot: true,
        about: Some("Parks idle lorries and buses for a fee, with fuel and noise from the yard."),
        fleet: true,
        grows_yards: true,
        min_area: 500.0,
        specialty: Specialty::Logistics,
        tax: TaxLine::Fixed(TaxCategory::Logistics),
        ..BASE
    },
    BusinessRow {
        kind: K::Fishery,
        label: "fishery",
        outputs: &[(R::Fish, 2.5)],
        hours: Hours::new(4, 16),
        food: true,
        about: Some("Boats landing fish for the processing plants and markets: part of the local fishing economy."),
        specialty: Specialty::Food,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Fishing),
        jetty: Some(JettyKind::Fishing),
        soil_loss: 0.5,
        ..BASE
    },
    BusinessRow {
        kind: K::FishPlant,
        floor_per_post: 40.0,
        label: "fish processing plant",
        inputs: &[(R::Fish, 1.5)],
        outputs: &[(R::Meat, 1.0)],
        hours: Hours::new(6, 22),
        food: true,
        about: Some(FISH_PROCESSING),
        specialty: Specialty::Food,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Fishing),
        jetty: Some(JettyKind::Fishing),
        ..BASE
    },
    BusinessRow {
        kind: K::TowYard,
        pressure: Some(PressureKind::TowCompany),
        label: "tow company",
        hours: Hours::ALWAYS,
        about: Some("Tows broken-down and illegally parked cars to its pound; owners pay to get them back."),
        fleet: true,
        grows_yards: true,
        min_area: 500.0,
        specialty: Specialty::Motors,
        tax: TaxLine::Fixed(TaxCategory::Logistics),
        growth: Growth::Branches,
        ..BASE
    },
    // [tourism] Breakfast: a little of the town's groceries. Rooms are paid for by the night
    // (`World::tourism_nightly`).
    BusinessRow {
        kind: K::Hotel,
        floor_per_post: 40.0,
        label: "hotel",
        inputs: &[(R::Groceries, 0.15)],
        hours: Hours::ALWAYS,
        lodging: true,
        about: Some("Rooms for visitors: tourists sleep here and spend in the shops, bars and sights round it."),
        specialty: Specialty::Leisure,
        ..BASE
    },
    // Lives on fares (`world/taxis.rs`).
    BusinessRow {
        kind: K::TaxiCompany,
        label: "taxi company",
        hours: Hours::ALWAYS,
        about: Some("Runs taxis: people without a car get a ride, for a fare."),
        fleet: true,
        specialty: Specialty::Motors,
        rooted: true,
        market_role: MarketRole::Fleet,
        growth: Growth::Branches,
        ..BASE
    },
    // Handling fees (`world/cargo_hubs.rs`).
    BusinessRow {
        kind: K::CargoHub,
        label: "cargo hub",
        hours: Hours::ALWAYS,
        truck_lot: true,
        about: Some("Freight terminal: businesses nearby import through it in shared trucks instead of one lorry each."),
        livery: Livery::Parcels,
        specialty: Specialty::Logistics,
        rooted: true,
        jetty: Some(JettyKind::Cargo),
        market_role: MarketRole::CityRun,
        ..BASE
    },
    // [economy] Services paid by the job (`world/pressure.rs`), car and bike sales
    // (`world/cars.rs`) and contracts (`trash.rs`).
    BusinessRow {
        kind: K::Mechanic,
        floor_per_post: 45.0,
        pressure: Some(PressureKind::Mechanic),
        label: "car repair shop",
        hours: Hours::new(8, 18),
        max_floors: Some(1),
        needs_site: true,
        about: Some("Fixes the town's cars."),
        min_area: 350.0,
        specialty: Specialty::Motors,
        tax: TaxLine::Fixed(TaxCategory::GadgetShop),
        growth: Growth::Branches,
        ..BASE
    },
    BusinessRow {
        kind: K::CarDealer,
        pressure: Some(PressureKind::CarDealer),
        label: "car dealership",
        hours: Hours::new(9, 19),
        max_floors: Some(1),
        needs_site: true,
        about: Some("Sells cars: more people drive, and more cars need parking."),
        min_area: 700.0,
        specialty: Specialty::Motors,
        tax: TaxLine::Fixed(TaxCategory::GadgetShop),
        ..BASE
    },
    BusinessRow {
        kind: K::TrashCompany,
        pressure: Some(PressureKind::TrashCompany),
        label: "trash company",
        hours: Hours::new(6, 18),
        max_floors: Some(1),
        needs_site: true,
        about: Some("A private hauler: empties the bins of whoever pays."),
        fleet: true,
        grows_yards: true,
        specialty: Specialty::Industry,
        tax: TaxLine::Fixed(TaxCategory::Logistics),
        growth: Growth::Branches,
        ..BASE
    },
    BusinessRow {
        kind: K::BikeShop,
        floor_per_post: 40.0,
        pressure: Some(PressureKind::BikeShop),
        label: "bike shop",
        hours: Hours::new(9, 19),
        customers_per_job: Some(3),
        max_floors: Some(1),
        needs_site: true,
        about: Some("Sells and mends bikes: more people ride."),
        specialty: Specialty::Motors,
        shopfront: true,
        tax: TaxLine::Fixed(TaxCategory::GadgetShop),
        growth: Growth::Branches,
        ..BASE
    },
    // A job adds about 50 a day at base prices (7 an hour of value added at `JOB_RATE`), like the
    // farms and plants it sits with.
    BusinessRow {
        kind: K::CowFarm,
        label: "cattle farm",
        inputs: &[(R::Grain, 1.0)],
        outputs: &[(R::Livestock, 2.2)],
        hours: Hours::new(6, 22),
        max_floors: Some(1),
        food: true,
        needs_site: true,
        about: Some(FARMING),
        specialty: Specialty::Food,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Farming),
        growth: Growth::Farm,
        soil_loss: 0.7,
        ..BASE
    },
    BusinessRow {
        kind: K::ChickenFarm,
        label: "chicken farm",
        inputs: &[(R::Grain, 0.8)],
        outputs: &[(R::Livestock, 1.8)],
        hours: Hours::new(6, 22),
        max_floors: Some(1),
        food: true,
        needs_site: true,
        about: Some(FARMING),
        specialty: Specialty::Food,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Farming),
        growth: Growth::Farm,
        soil_loss: 0.5,
        ..BASE
    },
    BusinessRow {
        kind: K::Slaughterhouse,
        floor_per_post: 40.0,
        pressure: Some(PressureKind::Slaughterhouse),
        label: "slaughterhouse",
        inputs: &[(R::Livestock, 2.0)],
        outputs: &[(R::Meat, 2.0)],
        hours: Hours::new(6, 22),
        max_floors: Some(3),
        food: true,
        needs_site: true,
        fouls_air: true,
        about: Some(FOOD_PROCESSING),
        specialty: Specialty::Food,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Farming),
        ..BASE
    },
    // Sold out of town at the export discount.
    BusinessRow {
        kind: K::StripMine,
        label: "strip mine",
        outputs: &[(R::Ore, 2.0)],
        hours: Hours::new(6, 22),
        max_floors: Some(1),
        needs_site: true,
        fouls_air: true,
        specialty: Specialty::Industry,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Oil),
        growth: Growth::InPlace,
        ..BASE
    },
    // Berth fees (`world/waterfront.rs`).
    // tab_factor: A drink at the clubhouse or the marina café.
    BusinessRow {
        kind: K::Marina,
        pressure: Some(PressureKind::Marina),
        label: "marina",
        hours: Hours::ALWAYS,
        outing: true,
        needs_site: true,
        tab: 1.3,
        about: Some("Lets berths to boat owners and keeps a cafe on the water: a place to go out."),
        specialty: Specialty::Leisure,
        rooted: true,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    BusinessRow {
        kind: K::FishingPort,
        label: "fishing port",
        outputs: &[(R::Fish, 3.0)],
        hours: Hours::new(4, 16),
        food: true,
        needs_site: true,
        about: Some("Adds to the local fishing economy and provides a dock for the fishing fleet: its trawlers land fish for the gutting sheds and markets."),
        specialty: Specialty::Food,
        rooted: true,
        ..BASE
    },
    BusinessRow {
        kind: K::FishGutting,
        floor_per_post: 40.0,
        pressure: Some(PressureKind::FishGutting),
        label: "fish gutting shed",
        inputs: &[(R::Fish, 2.0)],
        outputs: &[(R::Fillets, 2.0)],
        hours: Hours::new(5, 17),
        max_floors: Some(2),
        food: true,
        needs_site: true,
        about: Some(FISH_PROCESSING),
        specialty: Specialty::Food,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Fishing),
        jetty: Some(JettyKind::Fishing),
        ..BASE
    },
    BusinessRow {
        kind: K::FishStickFactory,
        floor_per_post: 40.0,
        pressure: Some(PressureKind::FishStickFactory),
        label: "fish-stick factory",
        inputs: &[(R::Fillets, 1.5)],
        outputs: &[(R::Meat, 2.2)],
        hours: Hours::new(6, 22),
        max_floors: Some(3),
        food: true,
        needs_site: true,
        about: Some(FISH_PROCESSING),
        specialty: Specialty::Food,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Fishing),
        jetty: Some(JettyKind::Fishing),
        ..BASE
    },
    BusinessRow {
        kind: K::FishMarket,
        floor_per_post: 25.0,
        pressure: Some(PressureKind::FishMarket),
        label: "fish market",
        inputs: &[(R::Fish, 2.0)],
        outputs: &[(R::Groceries, 3.0)],
        hours: Hours::new(5, 14),
        customers_per_job: Some(3),
        max_floors: Some(2),
        stock_hours: 36.0,
        food: true,
        needs_site: true,
        about: Some("Sells the catch to the public: fresh fish for the neighbourhood."),
        specialty: Specialty::Food,
        tax: TaxLine::Fixed(TaxCategory::Grocery),
        jetty: Some(JettyKind::Fishing),
        ..BASE
    },
    // Diners and golfers pay at the door (`World::venue_tabs`).
    BusinessRow {
        kind: K::SeafoodRestaurant,
        floor_per_post: 18.0,
        pressure: Some(PressureKind::SeafoodRestaurant),
        label: "seafood restaurant",
        inputs: &[(R::Fillets, 0.3), (R::Drinks, 0.1)],
        hours: Hours::new(11, 23),
        customers_per_job: Some(6),
        max_floors: Some(2),
        stock_hours: 36.0,
        outing: true,
        needs_site: true,
        tab: 1.5,
        about: Some(GOING_OUT),
        specialty: Specialty::Leisure,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    // hours: Floodlit until late.
    BusinessRow {
        kind: K::GolfRange,
        pressure: Some(PressureKind::GolfRange),
        label: "golf driving range",
        hours: Hours::new(8, 23),
        customers_per_job: Some(6),
        max_floors: Some(1),
        outing: true,
        needs_site: true,
        tab: 1.7,
        about: Some(GOING_OUT),
        min_area: 2800.0,
        specialty: Specialty::Leisure,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    BusinessRow {
        kind: K::ArtStudio,
        floor_per_post: 40.0,
        pressure: Some(PressureKind::ArtStudio),
        label: "artists' studios",
        outputs: &[(R::Art, 0.5)],
        hours: Hours::new(10, 20),
        max_floors: Some(2),
        needs_site: true,
        about: Some("Artists make art in cheap space here; the galleries nearby sell it."),
        specialty: Specialty::Leisure,
        tax: TaxLine::Fixed(TaxCategory::GadgetShop),
        ..BASE
    },
    // Hangs art bought from the studios; sells it to visitors.
    // tab_factor: Entry is free; sales and donations pay (`world/pressure.rs`).
    BusinessRow {
        kind: K::Gallery,
        floor_per_post: 60.0,
        pressure: Some(PressureKind::Gallery),
        label: "gallery",
        inputs: &[(R::Art, 0.1)],
        hours: Hours::new(11, 22),
        customers_per_job: Some(8),
        max_floors: Some(2),
        stock_hours: 36.0,
        outing: true,
        needs_site: true,
        tab: 0.4,
        about: Some("Hangs and sells art and holds openings: a place to go out, free at the door."),
        specialty: Specialty::Leisure,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    // [dirty-industry] One and a half of ore (9 at base) and a little fuel make an ingot (75):
    // exported at the discount (34) it clears local ore and the wages, as the mine's ore does; on
    // imported ore the margin is thin, so smelters stay by the mines.
    BusinessRow {
        kind: K::Smelter,
        floor_per_post: 90.0,
        label: "smelter",
        inputs: &[(R::Ore, 1.5), (R::Fuel, 0.1)],
        outputs: &[(R::Metal, 1.0)],
        hours: Hours::new(6, 22),
        max_floors: Some(2),
        needs_site: true,
        start_capital: 5.0,
        fouls_air: true,
        specialty: Specialty::Industry,
        tax: TaxLine::Fixed(TaxCategory::Refinery),
        jetty: Some(JettyKind::Cargo),
        ..BASE
    },
    // Intensive: five times the livestock per hand of a cattle farm (the whole point of it), so it
    // pays its way even selling out of town.
    BusinessRow {
        kind: K::Feedlot,
        label: "factory farm",
        inputs: &[(R::Grain, 2.0)],
        outputs: &[(R::Livestock, 12.0)],
        hours: Hours::new(6, 22),
        max_floors: Some(1),
        food: true,
        needs_site: true,
        start_capital: 5.0,
        fouls_air: true,
        about: Some("Factory farming: livestock out by the lorryload for the slaughterhouses{dirt}."),
        specialty: Specialty::Food,
        tax: TaxLine::Fixed(TaxCategory::Farming),
        growth: Growth::Farm,
        ..BASE
    },
    BusinessRow {
        kind: K::ChemicalWorks,
        floor_per_post: 90.0,
        label: "chemical works",
        inputs: &[(R::Crude, 1.2)],
        outputs: &[(R::Plastics, 0.7)],
        hours: Hours::new(6, 22),
        max_floors: Some(2),
        needs_site: true,
        start_capital: 5.0,
        fouls_air: true,
        specialty: Specialty::Energy,
        tax: TaxLine::Fixed(TaxCategory::Refinery),
        jetty: Some(JettyKind::Cargo),
        ..BASE
    },
    // [waterfront] Breakfasts and the bar; rooms are paid by the night (`World::daily_tourism`).
    BusinessRow {
        kind: K::BeachResort,
        floor_per_post: 60.0,
        pressure: Some(PressureKind::BeachResort),
        label: "beach resort",
        inputs: &[(R::Groceries, 0.25)],
        hours: Hours::ALWAYS,
        max_floors: Some(5),
        lodging: true,
        waterfront: true,
        needs_site: true,
        about: Some("Rooms down to the sand: tourists sleep here, pay well by the night and spend in town."),
        specialty: Specialty::Leisure,
        ..BASE
    },
    // Diners, drinkers and renters pay at the door (`World::venue_tabs`).
    // tab_factor: [waterfront] White tablecloths over the water; a drink in the sand; an hour in a
    // pedalo.
    BusinessRow {
        kind: K::PierRestaurant,
        floor_per_post: 18.0,
        pressure: Some(PressureKind::PierRestaurant),
        label: "pier restaurant",
        inputs: &[(R::Groceries, 0.35), (R::Drinks, 0.15)],
        hours: Hours::new(12, 24),
        customers_per_job: Some(6),
        max_floors: Some(2),
        stock_hours: 36.0,
        outing: true,
        waterfront: true,
        needs_site: true,
        tab: 2.4,
        about: Some(GOING_OUT),
        specialty: Specialty::Leisure,
        jetty: Some(JettyKind::Pier),
        ..BASE
    },
    // max_floors: [waterfront] Low on the shore: a resort spreads, it does not climb.
    BusinessRow {
        kind: K::BeachBar,
        floor_per_post: 18.0,
        pressure: Some(PressureKind::BeachBar),
        label: "beach bar",
        inputs: &[(R::Drinks, 0.24)],
        hours: Hours::new(10, 2),
        customers_per_job: Some(10),
        max_floors: Some(1),
        stock_hours: 36.0,
        outing: true,
        waterfront: true,
        needs_site: true,
        tab: 1.1,
        about: Some(GOING_OUT),
        specialty: Specialty::Leisure,
        ..BASE
    },
    BusinessRow {
        kind: K::BoatRental,
        pressure: Some(PressureKind::BoatRental),
        label: "boat rental",
        inputs: &[(R::Fuel, 0.05)],
        hours: Hours::new(8, 20),
        customers_per_job: Some(5),
        max_floors: Some(1),
        outing: true,
        waterfront: true,
        needs_site: true,
        tab: 1.8,
        about: Some(GOING_OUT),
        specialty: Specialty::Leisure,
        jetty: Some(JettyKind::Pontoon),
        ..BASE
    },
    // [sweep-sim] A job adds about 9 an hour at base prices, a baker's 15 (the café sells fewer,
    // sits people down), a bookseller's about 17 against a gadget seller's 25.
    BusinessRow {
        kind: K::Cafe,
        floor_per_post: 15.0,
        label: "cafe",
        inputs: &[(R::Flour, 0.6), (R::Dairy, 0.3)],
        outputs: &[(R::BakedGoods, 2.5)],
        hours: Hours::new(7, 21),
        customers_per_job: Some(3),
        stock_hours: 36.0,
        walk_in: Some(R::BakedGoods),
        needs_site: true,
        student_trade: true,
        sign: Some(b"CAFE"),
        home_order: Some((R::BakedGoods, 1.0)),
        about: Some("Coffee and pastries, a place to sit: students and office workers drop in."),
        livery: Livery::Pizza,
        specialty: Specialty::Food,
        shopfront: true,
        tax: TaxLine::Fixed(TaxCategory::Bakery),
        ..BASE
    },
    BusinessRow {
        kind: K::Bookshop,
        floor_per_post: 35.0,
        label: "bookshop",
        inputs: &[(R::Plastics, 0.25)],
        outputs: &[(R::Goods, 0.35)],
        hours: Hours::new(9, 20),
        customers_per_job: Some(3),
        stock_hours: 36.0,
        walk_in: Some(R::Goods),
        needs_site: true,
        student_trade: true,
        home_order: Some((R::Goods, 1.0)),
        about: Some("Books and stationery: students and downtown browsers drop in."),
        livery: Livery::Parcels,
        specialty: Specialty::Logistics,
        shopfront: true,
        tax: TaxLine::Fixed(TaxCategory::GadgetShop),
        ..BASE
    },
    // [K34] Its steel comes from the boxes it cuts up (`World::cut_up_boxes`); the trickle here is
    // the other scrap brought in over the gate (cars, sheet, appliances).
    BusinessRow {
        kind: K::ScrapYard,
        pressure: Some(PressureKind::ScrapYard),
        label: "scrap yard",
        outputs: &[(R::Metal, 0.04)],
        hours: Hours::new(7, 18),
        max_floors: Some(1),
        needs_site: true,
        about: Some("Cuts worn-out shipping containers (and other scrap) into steel: sold to building sites in town and out of town."),
        specialty: Specialty::Industry,
        ..BASE
    },
    // [r4-leisure-places] Kitchens cook meals (sold as baked goods: over the counter, at lunch and
    // to diners in) from the farms' and mills' produce, meat, flour and milk; a job adds about
    // 7-10 an hour at base prices, as a cafe's. The rest take their stock (drinks and snacks from
    // the grocers, a fine kitchen's produce) by the visitor-hour (`World::venue_tabs`).
    // max_floors: [r4-leisure-places] A diner and a drive-through are one storey; halls and alleys
    // stay low; karaoke stacks its boxes.
    BusinessRow {
        kind: K::Diner,
        floor_per_post: 15.0,
        label: "diner",
        inputs: &[(R::Meat, 0.3), (R::Dairy, 0.3), (R::Flour, 0.4), (R::Produce, 0.4), (R::Drinks, 0.08)],
        outputs: &[(R::BakedGoods, 2.5)],
        hours: Hours::new(6, 23),
        customers_per_job: Some(4),
        max_floors: Some(1),
        stock_hours: 36.0,
        walk_in: Some(R::BakedGoods),
        tab: 0.9,
        family_friendly: true,
        trash: 1.3,
        land_value_lift: Some((80.0, 0.02)),
        sign: Some(b"DINER"),
        about: Some("Breakfast all day and a booth for the family: the neighbourhood drops in morning, noon and night."),
        specialty: Specialty::Food,
        shopfront: true,
        leisure: LeisureGroup::Eatery,
        tax: TaxLine::Fixed(TaxCategory::Bakery),
        ..BASE
    },
    BusinessRow {
        kind: K::NoodleBar,
        floor_per_post: 15.0,
        label: "noodle bar",
        inputs: &[(R::Flour, 0.5), (R::Meat, 0.25), (R::Produce, 0.4), (R::Drinks, 0.08)],
        outputs: &[(R::BakedGoods, 2.6)],
        hours: Hours::new(11, 2),
        customers_per_job: Some(5),
        max_floors: Some(3),
        stock_hours: 36.0,
        walk_in: Some(R::BakedGoods),
        student_trade: true,
        tab: 0.8,
        date_spot: true,
        trash: 1.3,
        land_value_lift: Some((80.0, 0.02)),
        sign: Some(b"NOODLES"),
        about: Some("Noodles at the counter: lunch for the office crowd, a late bowl after a night out. Cooks with the mills' flour and the farms' meat and greens."),
        specialty: Specialty::Food,
        shopfront: true,
        leisure: LeisureGroup::Eatery,
        tax: TaxLine::Fixed(TaxCategory::Bakery),
        ..BASE
    },
    BusinessRow {
        kind: K::PizzaPlace,
        floor_per_post: 15.0,
        label: "pizza place",
        inputs: &[(R::Flour, 0.6), (R::Dairy, 0.4), (R::Meat, 0.15), (R::Produce, 0.2), (R::Drinks, 0.08)],
        outputs: &[(R::BakedGoods, 2.6)],
        hours: Hours::new(11, 23),
        customers_per_job: Some(4),
        max_floors: Some(2),
        stock_hours: 36.0,
        walk_in: Some(R::BakedGoods),
        student_trade: true,
        tab: 0.9,
        family_friendly: true,
        trash: 1.6,
        sign: Some(b"PIZZA"),
        about: Some("Pizza by the slice and by the pie: families and students. Buys flour, milk and toppings from the mills and farms."),
        specialty: Specialty::Food,
        shopfront: true,
        leisure: LeisureGroup::Eatery,
        tax: TaxLine::Fixed(TaxCategory::Bakery),
        ..BASE
    },
    BusinessRow {
        kind: K::FastFood,
        floor_per_post: 15.0,
        label: "fast-food drive-through",
        inputs: &[(R::Meat, 0.4), (R::Flour, 0.4), (R::Produce, 0.3)],
        outputs: &[(R::BakedGoods, 3.2)],
        hours: Hours::new(6, 2),
        customers_per_job: Some(6),
        max_floors: Some(1),
        stock_hours: 36.0,
        walk_in: Some(R::BakedGoods),
        student_trade: true,
        tab: 0.6,
        family_friendly: true,
        loudness: 0.5,
        trash: 2.0,
        sign: Some(b"BURGERS"),
        about: Some("A drive-through on the main road: cheap and quick, open till late, and its takeaway boxes fill the bins."),
        specialty: Specialty::Food,
        leisure: LeisureGroup::Eatery,
        tax: TaxLine::Fixed(TaxCategory::Bakery),
        ..BASE
    },
    BusinessRow {
        kind: K::FoodHall,
        floor_per_post: 15.0,
        label: "food hall",
        inputs: &[(R::Groceries, 0.3), (R::Meat, 0.2), (R::Produce, 0.4), (R::Drinks, 0.08)],
        outputs: &[(R::BakedGoods, 2.4)],
        hours: Hours::new(10, 22),
        customers_per_job: Some(8),
        max_floors: Some(2),
        stock_hours: 36.0,
        walk_in: Some(R::BakedGoods),
        tab: 0.9,
        family_friendly: true,
        loudness: 0.2,
        trash: 1.6,
        land_value_lift: Some((120.0, 0.035)),
        sign: Some(b"FOOD HALL"),
        about: Some("Many kitchens under one roof: the lunch crowd from the offices and visitors in from out of town."),
        specialty: Specialty::Food,
        shopfront: true,
        leisure: LeisureGroup::Eatery,
        tax: TaxLine::Fixed(TaxCategory::Bakery),
        ..BASE
    },
    BusinessRow {
        kind: K::StreetFood,
        label: "street-food stalls",
        inputs: &[(R::Meat, 0.3), (R::Produce, 0.4), (R::Flour, 0.3)],
        outputs: &[(R::BakedGoods, 2.4)],
        hours: Hours::new(11, 2),
        customers_per_job: Some(8),
        max_floors: Some(1),
        stock_hours: 36.0,
        walk_in: Some(R::BakedGoods),
        tab: 0.6,
        loudness: 0.5,
        trash: 2.0,
        sign: Some(b"EATS"),
        about: Some("Food trucks and stalls on an open lot, busiest after dark: cheap eats, visitors love it, the bins overflow."),
        specialty: Specialty::Food,
        leisure: LeisureGroup::Eatery,
        tax: TaxLine::Fixed(TaxCategory::Bakery),
        ..BASE
    },
    BusinessRow {
        kind: K::FineDining,
        floor_per_post: 15.0,
        label: "fine-dining restaurant",
        inputs: &[(R::Meat, 0.3), (R::Produce, 0.3), (R::Dairy, 0.2), (R::Drinks, 0.15)],
        hours: Hours::new(18, 24),
        customers_per_job: Some(3),
        max_floors: Some(2),
        stock_hours: 36.0,
        tab: 3.0,
        date_spot: true,
        land_value_lift: Some((110.0, 0.05)),
        sign: Some(b"DINING"),
        about: Some("A long dinner for those who can pay: dates and anniversaries, rich regulars. Lifts the street's land value."),
        specialty: Specialty::Leisure,
        shopfront: true,
        leisure: LeisureGroup::Eatery,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    BusinessRow {
        kind: K::BubbleTea,
        floor_per_post: 12.0,
        label: "bubble-tea bar",
        inputs: &[(R::Dairy, 0.4), (R::Produce, 0.3)],
        outputs: &[(R::BakedGoods, 2.2)],
        hours: Hours::new(10, 22),
        customers_per_job: Some(6),
        max_floors: Some(2),
        stock_hours: 36.0,
        walk_in: Some(R::BakedGoods),
        student_trade: true,
        tab: 0.5,
        family_friendly: true,
        trash: 1.6,
        land_value_lift: Some((80.0, 0.02)),
        sign: Some(b"BOBA"),
        about: Some("Bubble tea and juice: the young, the afternoon, the walk home from school."),
        specialty: Specialty::Food,
        shopfront: true,
        leisure: LeisureGroup::Eatery,
        tax: TaxLine::Fixed(TaxCategory::Bakery),
        ..BASE
    },
    BusinessRow {
        kind: K::Bar,
        floor_per_post: 18.0,
        label: "bar",
        inputs: &[(R::Drinks, 0.36)],
        hours: Hours::new(16, 2),
        customers_per_job: Some(8),
        max_floors: Some(3),
        stock_hours: 36.0,
        date_spot: true,
        loudness: 0.6,
        trash: 1.3,
        sign: Some(b"BAR"),
        about: Some("A drink after work and into the night: beer and spirits from the breweries and distilleries, regulars at the bar, some noise."),
        specialty: Specialty::Leisure,
        shopfront: true,
        leisure: LeisureGroup::NightOut,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    BusinessRow {
        kind: K::KaraokeBox,
        floor_per_post: 30.0,
        label: "karaoke box",
        inputs: &[(R::Drinks, 0.36)],
        hours: Hours::new(19, 5),
        customers_per_job: Some(6),
        max_floors: Some(4),
        stock_hours: 36.0,
        tab: 1.2,
        loudness: 0.7,
        trash: 1.3,
        sign: Some(b"KARAOKE"),
        about: Some("Private rooms to sing in by the hour, late into the night: friends in groups, and loud."),
        specialty: Specialty::Leisure,
        shopfront: true,
        leisure: LeisureGroup::NightOut,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    BusinessRow {
        kind: K::Cinema,
        floor_per_post: 70.0,
        label: "cinema",
        inputs: &[(R::Groceries, 0.12)],
        hours: Hours::new(12, 24),
        customers_per_job: Some(25),
        max_floors: Some(4),
        stock_hours: 36.0,
        tab: 1.3,
        booking_share: 0.45,
        family_friendly: true,
        date_spot: true,
        loudness: 0.2,
        trash: 1.2,
        land_value_lift: Some((120.0, 0.035)),
        sign: Some(b"CINEMA"),
        about: Some("Films in the evening and matinees by day: families, dates. A share of each ticket goes to the film's distributor."),
        specialty: Specialty::Leisure,
        leisure: LeisureGroup::NightOut,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    BusinessRow {
        kind: K::Theatre,
        floor_per_post: 50.0,
        label: "theatre",
        inputs: &[(R::Groceries, 0.12)],
        hours: Hours::new(14, 23),
        customers_per_job: Some(20),
        max_floors: Some(5),
        stock_hours: 36.0,
        tab: 2.2,
        booking_share: 0.3,
        date_spot: true,
        land_value_lift: Some((160.0, 0.06)),
        sign: Some(b"THEATRE"),
        about: Some("Shows booked from touring companies: older and richer theatregoers and visitors. Lifts the street round it."),
        specialty: Specialty::Leisure,
        leisure: LeisureGroup::NightOut,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    BusinessRow {
        kind: K::ConcertHall,
        floor_per_post: 50.0,
        label: "live-music hall",
        inputs: &[(R::Drinks, 0.14)],
        hours: Hours::new(19, 1),
        customers_per_job: Some(25),
        max_floors: Some(5),
        stock_hours: 36.0,
        tab: 2.0,
        booking_share: 0.4,
        date_spot: true,
        loudness: 0.8,
        trash: 1.2,
        land_value_lift: Some((160.0, 0.06)),
        sign: Some(b"LIVE"),
        about: Some("Bands every night: the young, loud, the band's share of the door paid out of town."),
        specialty: Specialty::Leisure,
        leisure: LeisureGroup::NightOut,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    BusinessRow {
        kind: K::BowlingAlley,
        floor_per_post: 80.0,
        label: "bowling alley",
        inputs: &[(R::Groceries, 0.12)],
        hours: Hours::new(10, 24),
        customers_per_job: Some(8),
        max_floors: Some(2),
        stock_hours: 36.0,
        tab: 1.2,
        family_friendly: true,
        loudness: 0.4,
        trash: 1.2,
        sign: Some(b"BOWL"),
        about: Some("Lanes for families and friends, afternoon to late, with a snack bar."),
        specialty: Specialty::Leisure,
        leisure: LeisureGroup::NightOut,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    // Machines wear out: a little electronics for spares.
    BusinessRow {
        kind: K::Arcade,
        floor_per_post: 40.0,
        label: "arcade",
        inputs: &[(R::Electronics, 0.02)],
        hours: Hours::new(10, 24),
        customers_per_job: Some(10),
        max_floors: Some(3),
        stock_hours: 36.0,
        tab: 0.8,
        family_friendly: true,
        loudness: 0.4,
        trash: 1.2,
        sign: Some(b"ARCADE"),
        about: Some("Game cabinets and VR booths: teenagers and the young after school and at night."),
        specialty: Specialty::Leisure,
        shopfront: true,
        leisure: LeisureGroup::NightOut,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    BusinessRow {
        kind: K::Gym,
        floor_per_post: 55.0,
        label: "gym",
        hours: Hours::new(6, 23),
        customers_per_job: Some(12),
        max_floors: Some(3),
        stock_hours: 36.0,
        tab: 0.7,
        loudness: 0.2,
        trash: 0.6,
        land_value_lift: Some((80.0, 0.02)),
        sign: Some(b"GYM"),
        about: Some("Early mornings before work and evenings after: its regulars come most days."),
        specialty: Specialty::Leisure,
        shopfront: true,
        leisure: LeisureGroup::NightOut,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    BusinessRow {
        kind: K::ComedyClub,
        floor_per_post: 25.0,
        label: "comedy club",
        inputs: &[(R::Drinks, 0.14)],
        hours: Hours::new(19, 1),
        customers_per_job: Some(12),
        max_floors: Some(3),
        stock_hours: 36.0,
        tab: 1.5,
        booking_share: 0.25,
        date_spot: true,
        loudness: 0.4,
        sign: Some(b"COMEDY"),
        about: Some("Stand-up in a basement: couples and friends, late evenings. The comics take a share of the door."),
        specialty: Specialty::Leisure,
        shopfront: true,
        leisure: LeisureGroup::NightOut,
        tax: TaxLine::Nightlife,
        ..BASE
    },
    // [r8] Its lorries burn fuel; its trade is the fees.
    BusinessRow {
        kind: K::FreightForwarder,
        floor_per_post: 40.0,
        pressure: Some(PressureKind::FreightForwarder),
        label: "freight forwarder",
        inputs: &[(R::Fuel, 0.1)],
        hours: Hours::new(6, 22),
        about: Some("A shipping company in town: leases empty containers, sends its lorries round the firms to fill each box with their exports, and ships the full boxes from the port or the freight yard, charging each firm a fee per load."),
        fleet: true,
        specialty: Specialty::Logistics,
        ..BASE
    },
    // [r14-builders] A builder's yard: no recipe, it lives on its contracts (`world/builders.rs`):
    // paid by the developer in instalments, it pays its crews and buys each site's materials.
    BusinessRow {
        kind: K::Contractor,
        pressure: Some(PressureKind::Contractor),
        label: "building contractor",
        hours: Hours::new(7, 18),
        max_floors: Some(2),
        needs_site: true,
        // [r14-builders] Enough to carry its first crews until the first instalment.
        start_capital: 3.0,
        about: Some("A builder: crews, vans and lorries out of a yard. Hired per job to put up the city's buildings; buys each site's materials from the builders' merchant, the makers in town or imports, and fetches them in its own lorries or hires a haulier."),
        livery: Livery::Construction,
        min_area: 450.0,
        specialty: Specialty::Property,
        ..BASE
    },
    // [r14-builders] The builders' merchant: its trade stock (every good a site bill names,
    // `site_materials`) is bought and sold outside the recipe (`World::merchants_hourly`); the
    // recipe is the DIY floor: paint, tools and garden things (goods) for residents.
    BusinessRow {
        kind: K::BuildersMerchant,
        floor_per_post: 60.0,
        pressure: Some(PressureKind::BuildersMerchant),
        label: "builders' merchant",
        inputs: &[(R::Plastics, 0.3)],
        outputs: &[(R::Goods, 0.45)],
        hours: Hours::new(7, 20),
        customers_per_job: Some(4),
        max_floors: Some(2),
        stock_hours: 36.0,
        walk_in: Some(R::Goods),
        needs_site: true,
        sign: Some(b"HARDWARE"),
        // [r14-builders] It opens with its racks to fill (thirteen materials):
        // at 1.0 its first bulk order put it in the red and it never restocked.
        start_capital: 12.0,
        about: Some("A builders' merchant and hardware store: timber, bricks, steel and parts by the pallet for the builders and the trades over the trade counter, delivered by its own lorries; paint, tools and garden things for everyone else."),
        livery: Livery::Construction,
        min_area: 900.0,
        specialty: Specialty::Industry,
        ..BASE
    },
    // [r14-foodtrucks] A household's truck, van, cart or stand: no lot, no
    // building; its menu, prices and ingredients by type are in
    // `FOOD_TRUCKS` below, its days in `crate::food_trucks`.
    BusinessRow {
        kind: K::FoodTruck,
        label: "food truck",
        inputs: &[(R::Meat, 0.2), (R::Produce, 0.3), (R::Flour, 0.2), (R::Dairy, 0.2)],
        outputs: &[(R::BakedGoods, 2.0)],
        hours: Hours::new(7, 3),
        customers_per_job: Some(10),
        max_floors: Some(1),
        stock_hours: 12.0,
        needs_site: true,
        tab: 0.6,
        loudness: 0.3,
        trash: 1.5,
        sign: Some(b"EATS"),
        about: Some("A food truck run by a household: buys its ingredients from the town's grocers and farms each morning, drives out to where the crowds are (parks and beaches on warm days, offices at lunch, the stadium on game nights, the bars late), parks at the kerb, opens the hatch and sells meals to whoever queues."),
        specialty: Specialty::Food,
        ..BASE
    },

    // ── [r17-goods] new goods and chains (Harvey 2026-11-22) ──
    // Drinks. A brewer's hand turns a tonne of grain (1) into three crates of beer (15).
    BusinessRow {
        kind: K::Brewery,
        floor_per_post: 60.0,
        pressure: Some(PressureKind::Brewery),
        label: "brewery",
        inputs: &[(R::Grain, 1.0)],
        outputs: &[(R::Drinks, 3.0)],
        hours: Hours::new(6, 22),
        max_floors: Some(3),
        food: true,
        start_capital: 3.0,
        about: Some("A brewery: grain in from the farms, beer out to the bars, restaurants and grocers in drinks lorries."),
        livery: Livery::Drinks,
        min_area: 600.0,
        specialty: Specialty::Food,
        tax: TaxLine::Fixed(TaxCategory::Manufacturing),
        jetty: Some(JettyKind::Cargo),
        ..BASE
    },
    BusinessRow {
        kind: K::Distillery,
        floor_per_post: 60.0,
        label: "distillery",
        inputs: &[(R::Grain, 0.8), (R::Produce, 0.4)],
        outputs: &[(R::Drinks, 2.6)],
        hours: Hours::new(6, 22),
        max_floors: Some(3),
        food: true,
        start_capital: 3.0,
        about: Some("A distillery: grain and fruit through the pot stills, spirits aged in a bonded warehouse and sent to the bars."),
        livery: Livery::Drinks,
        min_area: 600.0,
        specialty: Specialty::Food,
        tax: TaxLine::Fixed(TaxCategory::Manufacturing),
        jetty: Some(JettyKind::Cargo),
        ..BASE
    },
    BusinessRow {
        kind: K::Bottler,
        floor_per_post: 55.0,
        label: "bottling plant",
        inputs: &[(R::Produce, 1.0), (R::Plastics, 0.1)],
        outputs: &[(R::Drinks, 3.0)],
        hours: Hours::new(6, 22),
        max_floors: Some(2),
        food: true,
        start_capital: 3.0,
        about: Some("A bottling plant: fruit and syrup into soft drinks and bottled water, by the crate to the shops and bars."),
        livery: Livery::Drinks,
        min_area: 600.0,
        specialty: Specialty::Food,
        tax: TaxLine::Fixed(TaxCategory::Manufacturing),
        ..BASE
    },
    // Medicine: four tenths of plastics (6.4) make half a crate of medicine (15).
    BusinessRow {
        kind: K::DrugMaker,
        floor_per_post: 45.0,
        pressure: Some(PressureKind::DrugMaker),
        label: "drug maker",
        inputs: &[(R::Plastics, 0.4)],
        outputs: &[(R::Medicine, 0.5)],
        hours: Hours::new(6, 22),
        max_floors: Some(4),
        start_capital: 3.0,
        about: Some("A pharmaceutical plant: chemicals in, medicines out to the pharmacies and the hospitals' wards."),
        livery: Livery::Medical,
        min_area: 500.0,
        specialty: Specialty::Industry,
        tax: TaxLine::Fixed(TaxCategory::Tech),
        ..BASE
    },
    // A chemist: a fifth of a crate of medicine (6) an hour sold with the sundries as goods (21).
    BusinessRow {
        kind: K::Pharmacy,
        floor_per_post: 25.0,
        label: "pharmacy",
        inputs: &[(R::Medicine, 0.2)],
        outputs: &[(R::Goods, 0.35)],
        hours: Hours::new(8, 21),
        customers_per_job: Some(3),
        max_floors: Some(3),
        stock_hours: 36.0,
        walk_in: Some(R::Goods),
        sign: Some(b"PHARMACY"),
        about: Some("A pharmacy: prescriptions and remedies over the counter, stocked from the drug makers."),
        livery: Livery::Medical,
        chain: true,
        specialty: Specialty::Logistics,
        shopfront: true,
        tax: TaxLine::Fixed(TaxCategory::GadgetShop),
        ..BASE
    },
    // Cement and concrete.
    BusinessRow {
        kind: K::Quarry,
        pressure: Some(PressureKind::Quarry),
        label: "limestone quarry",
        outputs: &[(R::Limestone, 4.0)],
        hours: Hours::new(6, 22),
        max_floors: Some(1),
        start_capital: 3.0,
        fouls_air: true,
        about: Some("A limestone quarry: blasting and dust, the rock out by tipper to the cement works{dirt}."),
        livery: Livery::Construction,
        min_area: 2500.0,
        specialty: Specialty::Industry,
        rooted: true,
        tax: TaxLine::Fixed(TaxCategory::Manufacturing),
        ..BASE
    },
    // One and a half of limestone (4.5) and a little fuel (0.6) make 1.2 of cement (7.2).
    BusinessRow {
        kind: K::CementWorks,
        floor_per_post: 90.0,
        pressure: Some(PressureKind::CementWorks),
        label: "cement works",
        inputs: &[(R::Limestone, 1.5), (R::Fuel, 0.05)],
        outputs: &[(R::Cement, 1.2)],
        hours: Hours::new(6, 22),
        max_floors: Some(2),
        start_capital: 5.0,
        fouls_air: true,
        about: Some("A cement works: limestone burnt in a long rotary kiln under a preheater tower, the powder out in cement tankers to the batching plants{dirt}."),
        livery: Livery::Construction,
        min_area: 1500.0,
        specialty: Specialty::Industry,
        tax: TaxLine::Fixed(TaxCategory::Manufacturing),
        jetty: Some(JettyKind::Cargo),
        ..BASE
    },
    // Four tenths of cement (2.4) and a tonne of sand and gravel (4) make 1.6 of ready-mix (9.6).
    BusinessRow {
        kind: K::BatchingPlant,
        pressure: Some(PressureKind::BatchingPlant),
        label: "concrete batching plant",
        inputs: &[(R::Cement, 0.4), (R::Aggregate, 1.0)],
        outputs: &[(R::Concrete, 1.6)],
        hours: Hours::new(6, 20),
        max_floors: Some(1),
        stock_hours: 36.0,
        start_capital: 3.0,
        about: Some("A concrete batching plant: cement silos and aggregate bins over a mixer; ready-mix out to the building sites in mixer lorries."),
        livery: Livery::Construction,
        min_area: 700.0,
        specialty: Specialty::Industry,
        tax: TaxLine::Fixed(TaxCategory::Manufacturing),
        ..BASE
    },
    // Timber: one and a half of logs (5.25) saw into 1.2 of boards (9.6).
    BusinessRow {
        kind: K::SawMill,
        floor_per_post: 60.0,
        pressure: Some(PressureKind::SawMill),
        label: "saw mill",
        inputs: &[(R::Logs, 1.5)],
        outputs: &[(R::Timber, 1.2)],
        hours: Hours::new(6, 20),
        max_floors: Some(2),
        start_capital: 3.0,
        about: Some("A saw mill: logs in by log train and log lorry onto the log yard, sawn into boards sold straight to the builders and the builders' merchants; sawdust and the whine of the saws."),
        livery: Livery::Construction,
        min_area: 1200.0,
        specialty: Specialty::Industry,
        tax: TaxLine::Fixed(TaxCategory::Manufacturing),
        jetty: Some(JettyKind::Cargo),
        ..BASE
    },
    // Textiles and clothing.
    BusinessRow {
        kind: K::TextileMill,
        floor_per_post: 50.0,
        pressure: Some(PressureKind::TextileMill),
        label: "textile mill",
        inputs: &[(R::Produce, 0.6), (R::Plastics, 0.15)],
        outputs: &[(R::Cloth, 1.2)],
        hours: Hours::new(6, 22),
        max_floors: Some(4),
        start_capital: 2.0,
        about: Some("A textile mill: cotton and synthetic yarn spun and woven into cloth for the garment workshops."),
        livery: Livery::Fashion,
        min_area: 600.0,
        specialty: Specialty::Industry,
        tax: TaxLine::Fixed(TaxCategory::Manufacturing),
        ..BASE
    },
    BusinessRow {
        kind: K::GarmentWorkshop,
        floor_per_post: 25.0,
        pressure: Some(PressureKind::GarmentWorkshop),
        label: "garment workshop",
        inputs: &[(R::Cloth, 0.8)],
        outputs: &[(R::Clothing, 0.8)],
        hours: Hours::new(7, 21),
        max_floors: Some(5),
        about: Some("A garment workshop: rows of sewing machines on cheap floors, cutting and stitching cloth into clothes for the wholesalers and shops."),
        livery: Livery::Fashion,
        specialty: Specialty::Industry,
        tax: TaxLine::Fixed(TaxCategory::Manufacturing),
        ..BASE
    },
    // A clothes seller's job adds about what a gadget seller's does: 0.4 of clothing (7.2) out as 0.35 of goods (21).
    BusinessRow {
        kind: K::ClothesShop,
        floor_per_post: 30.0,
        label: "clothes shop",
        inputs: &[(R::Clothing, 0.4)],
        outputs: &[(R::Goods, 0.35)],
        hours: Hours::new(10, 21),
        customers_per_job: Some(3),
        max_floors: Some(3),
        stock_hours: 36.0,
        walk_in: Some(R::Goods),
        student_trade: true,
        sign: Some(b"FASHION"),
        about: Some("A clothes shop: the season's clothes on rails, stocked from the garment workshops and wholesalers."),
        livery: Livery::Fashion,
        chain: true,
        specialty: Specialty::Logistics,
        shopfront: true,
        tax: TaxLine::Fixed(TaxCategory::GadgetShop),
        ..BASE
    },
    BusinessRow {
        kind: K::FashionWholesaler,
        floor_per_post: 35.0,
        pressure: Some(PressureKind::FashionDistrict),
        label: "fashion wholesaler",
        inputs: &[(R::Clothing, 0.6)],
        outputs: &[(R::Goods, 0.45)],
        hours: Hours::new(8, 18),
        customers_per_job: Some(5),
        max_floors: Some(3),
        stock_hours: 36.0,
        walk_in: Some(R::Goods),
        // Opened by the fashion district's pressure, next to the others.
        needs_site: true,
        sign: Some(b"WHOLESALE"),
        about: Some("A fashion wholesaler in the fashion district: racks and stalls out on the pavement, bolts and boxes stacked to the ceiling, bargains for the trade and anyone passing."),
        livery: Livery::Fashion,
        specialty: Specialty::Logistics,
        tax: TaxLine::Fixed(TaxCategory::GadgetShop),
        ..BASE
    },
];

// ── food trucks ────────────────────────────────────────────────────────────

/// [r14-foodtrucks] One type of food truck (`crate::food_trucks`): its
/// menu, what a meal costs and fills, what goes into one, when it trades,
/// and how much it likes each kind of crowd.
#[derive(Clone, Copy, Debug)]
pub struct TruckRow {
    pub kind: TruckKind,
    /// Its name in the UI.
    pub label: &'static str,
    /// The remote API's key.
    pub key: &'static str,
    pub menu: &'static str,
    /// What one serving costs a customer (before their means: the rich pay
    /// a little more for the extras).
    pub price: f32,
    /// What one serving fills (`Citizen::satiety`).
    pub satiety: f32,
    /// What goes into one serving, bought each morning.
    pub ingredients: &'static [(Resource, f32)],
    /// When it trades: from, to (past midnight as 24..).
    pub hours: (u8, u8),
    /// The longest stint (hours) it stands at one spot.
    pub max_len: u8,
    /// How much it likes each kind of crowd, in `SpotKind` order: park,
    /// beach, stadium, nightlife, offices, event.
    pub affinity: [f32; SpotKind::COUNT],
    /// Only when warm and dry (ice cream: not in the snow).
    pub warm_only: bool,
    /// Busier in the cold (hot coffee).
    pub cold_lift: bool,
    /// Servings it loads for a day, at most.
    pub stock: f32,
    /// A three-wheeler cart with an umbrella and stools, not a step van.
    pub cart: bool,
    /// The word on its sign board.
    pub sign: &'static [u8],
    /// Plays a jingle as it drives (the ice-cream van).
    pub jingle: bool,
}

/// Every type of food truck, in `TruckKind` order.
pub const FOOD_TRUCKS: [TruckRow; TruckKind::COUNT] = [
    TruckRow {
        kind: TruckKind::IceCream,
        label: "ice-cream van",
        key: "ice_cream",
        menu: "soft-serve cones, lollies, sundaes",
        price: 4.0,
        satiety: 0.15,
        ingredients: &[(R::Dairy, 0.12), (R::Produce, 0.03), (R::Flour, 0.02)],
        hours: (11, 20),
        max_len: 6,
        affinity: [1.0, 1.4, 0.6, 0.1, 0.3, 0.8],
        warm_only: true,
        cold_lift: false,
        stock: 120.0,
        cart: false,
        sign: b"ICE CREAM",
        jingle: true,
    },
    TruckRow {
        kind: TruckKind::Taco,
        label: "taco truck",
        key: "taco",
        menu: "tacos al pastor, burritos, horchata",
        price: 8.0,
        satiety: 0.5,
        ingredients: &[(R::Meat, 0.1), (R::Produce, 0.1), (R::Flour, 0.08)],
        hours: (11, 24),
        max_len: 5,
        affinity: [0.6, 0.5, 1.3, 1.0, 1.0, 1.0],
        warm_only: false,
        cold_lift: false,
        stock: 90.0,
        cart: false,
        sign: b"TACOS",
        jingle: false,
    },
    TruckRow {
        kind: TruckKind::Noodle,
        label: "noodle truck",
        key: "noodle",
        menu: "wok-fried noodles, dumplings, bubble tea",
        price: 7.0,
        satiety: 0.55,
        ingredients: &[(R::Flour, 0.1), (R::Meat, 0.06), (R::Produce, 0.08)],
        hours: (11, 26),
        max_len: 5,
        affinity: [0.3, 0.2, 0.8, 1.3, 1.1, 0.9],
        warm_only: false,
        cold_lift: false,
        stock: 90.0,
        cart: false,
        sign: b"NOODLES",
        jingle: false,
    },
    TruckRow {
        kind: TruckKind::Kebab,
        label: "kebab van",
        key: "kebab",
        menu: "doner wraps, chips, garlic sauce",
        price: 8.0,
        satiety: 0.55,
        ingredients: &[(R::Meat, 0.14), (R::Produce, 0.06), (R::Flour, 0.06)],
        hours: (17, 27),
        max_len: 6,
        affinity: [0.2, 0.3, 1.2, 1.5, 0.4, 1.0],
        warm_only: false,
        cold_lift: false,
        stock: 80.0,
        cart: false,
        sign: b"KEBAB",
        jingle: false,
    },
    TruckRow {
        kind: TruckKind::Coffee,
        label: "coffee cart",
        key: "coffee",
        menu: "espresso, flat whites, pastries",
        price: 4.0,
        satiety: 0.12,
        ingredients: &[(R::Dairy, 0.06), (R::Flour, 0.03)],
        hours: (7, 16),
        max_len: 5,
        affinity: [0.8, 0.3, 0.3, 0.0, 1.4, 0.5],
        warm_only: false,
        cold_lift: true,
        stock: 120.0,
        cart: true,
        sign: b"COFFEE",
        jingle: false,
    },
    TruckRow {
        kind: TruckKind::HotDog,
        label: "hot-dog stand",
        key: "hot_dog",
        menu: "hot dogs, pretzels, soda",
        price: 5.0,
        satiety: 0.35,
        ingredients: &[(R::Meat, 0.08), (R::Flour, 0.06)],
        hours: (11, 23),
        max_len: 5,
        affinity: [1.0, 0.8, 1.5, 0.6, 0.7, 1.0],
        warm_only: false,
        cold_lift: false,
        stock: 110.0,
        cart: true,
        sign: b"HOT DOGS",
        jingle: false,
    },
    TruckRow {
        kind: TruckKind::Fruit,
        label: "fruit stand",
        key: "fruit",
        menu: "cut mango and pineapple, fresh juice",
        price: 4.0,
        satiety: 0.2,
        ingredients: &[(R::Produce, 0.2)],
        hours: (9, 18),
        max_len: 6,
        affinity: [1.0, 1.0, 0.3, 0.0, 0.9, 0.6],
        warm_only: false,
        cold_lift: false,
        stock: 100.0,
        cart: true,
        sign: b"FRUIT",
        jingle: false,
    },
];

/// A food truck type's row.
pub fn truck(k: TruckKind) -> &'static TruckRow {
    &FOOD_TRUCKS[k.index()]
}

// ── where kinds grow ───────────────────────────────────────────────────────

/// Industrial lots choose through `crate::industry` (ground, neighbours,
/// the player's bias); this is the full menu.
pub const INDUSTRIAL: &[BusinessKind] = &[K::VertFarm, K::GrainFarm, K::ProteinVat, K::Dairy, K::Mill, K::Fab, K::Assembly, K::OilWell, K::Refinery, K::ContainerYard, K::FleetLot, K::Fishery, K::FishPlant, K::TowYard, K::CowFarm, K::ChickenFarm, K::Slaughterhouse, K::StripMine, K::FishGutting, K::FishStickFactory, K::TrashCompany, K::Smelter, K::Feedlot, K::ChemicalWorks, K::Brewery, K::Distillery, K::Bottler, K::DrugMaker, K::Quarry, K::CementWorks, K::BatchingPlant, K::SawMill, K::TextileMill, K::GarmentWorkshop];
/// [r4-leisure-places] Every commercial sub-zone's menu but leisure's
/// (`CommercialSub::menu`): neighbourhood, retail, offices. The grocer is
/// listed twice: twice as likely.
pub const COMMERCIAL: &[BusinessKind] = &[K::Grocery, K::Grocery, K::Bakery, K::GadgetShop, K::Office, K::Diner, K::NoodleBar, K::PizzaPlace, K::BubbleTea, K::FastFood, K::FoodHall, K::Gym, K::Pharmacy, K::ClothesShop];
/// Leisure land: the nightclub and the rest of the nights out.
pub const ENTERTAINMENT: &[BusinessKind] = &[K::Venue, K::Bar, K::KaraokeBox, K::Cinema, K::Theatre, K::ConcertHall, K::BowlingAlley, K::Arcade, K::ComedyClub, K::FineDining, K::StreetFood, K::NoodleBar];
pub const CIVIC: &[BusinessKind] = &[K::Office];

/// Candidate kinds for a land use, picked at construction.
pub fn candidates(land_use: LandUse) -> &'static [BusinessKind] {
    match land_use {
        LandUse::Industrial => INDUSTRIAL,
        LandUse::Commercial => COMMERCIAL,
        LandUse::Entertainment => ENTERTAINMENT,
        LandUse::Civic => CIVIC,
        _ => &[],
    }
}

// ── building sites ─────────────────────────────────────────────────────────

/// [r14-materials] The four stages of a build, one per quarter of the
/// work (`Construction::stage`): each stage's materials are ordered ahead
/// and its work waits until they are all on site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Stage {
    Foundations,
    Frame,
    Envelope,
    FitOut,
}

impl Stage {
    pub const ALL: [Stage; 4] = [Stage::Foundations, Stage::Frame, Stage::Envelope, Stage::FitOut];

    /// The stage of quarter `q` (`0..=3`; later quarters are the fit-out).
    pub fn of_quarter(q: u8) -> Stage {
        Stage::ALL[(q as usize).min(3)]
    }

    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn label(self) -> &'static str {
        match self {
            Stage::Foundations => "foundations",
            Stage::Frame => "frame",
            Stage::Envelope => "envelope",
            Stage::FitOut => "fit-out",
        }
    }
}

/// [r14-materials] How a building is built, which decides its bill of
/// materials: the construction family behind the procgen styles (a glass
/// tower, a brick row, a shack...). Chosen in the sim by [`build_type`]
/// from what also chooses the drawn style (district look, land use, tier,
/// floors, trade, plant, rail, port), since the sim cannot see procgen's
/// styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuildType {
    /// Steel frame and curtain-wall glass on a concrete core.
    GlassTower,
    /// Reinforced-concrete frame tower, block infill, punched windows.
    ConcreteTower,
    /// Low and mid-rise concrete frame: shops, offices, walk-ups.
    ConcreteBlock,
    /// Brick walls, timber floors and a tiled roof: rows, lofts, shophouses.
    BrickRow,
    /// Timber frame: houses, bungalows, eco terraces, boathouses.
    TimberHouse,
    /// Self-built: timber, scrap steel and tin.
    Shack,
    /// Steel portal frame, slab and cladding: works, warehouses, yards.
    SteelShed,
    /// Power stations, refineries, smelters: heavy concrete, steel, pipe.
    HeavyPlant,
    /// Stations, depots, ports, car parks, service buildings.
    Infrastructure,
    /// Parks and grounds: gravel, timber, paths, benches.
    Landscape,
    /// Container homes: the boxes themselves, on pads, fitted out.
    BoxStack,
}

impl BuildType {
    pub const COUNT: usize = 11;
    pub const ALL: [BuildType; Self::COUNT] = [
        BuildType::GlassTower,
        BuildType::ConcreteTower,
        BuildType::ConcreteBlock,
        BuildType::BrickRow,
        BuildType::TimberHouse,
        BuildType::Shack,
        BuildType::SteelShed,
        BuildType::HeavyPlant,
        BuildType::Infrastructure,
        BuildType::Landscape,
        BuildType::BoxStack,
    ];

    pub fn mix(self) -> &'static BuildMix {
        &BUILD_MIXES[self as usize]
    }

    pub fn label(self) -> &'static str {
        self.mix().label
    }
}

/// One material line of a [`BuildMix`]: `base + per_floor * floors` units
/// of `good` for `stage`, before the size and tier factors.
#[derive(Clone, Copy, Debug)]
pub struct MixLine {
    pub good: Resource,
    pub stage: Stage,
    pub base: f32,
    pub per_floor: f32,
}

const fn ml(good: Resource, stage: Stage, base: f32, per_floor: f32) -> MixLine {
    MixLine { good, stage, base, per_floor }
}

/// What a kind of building is made of, per stage.
#[derive(Clone, Copy, Debug)]
pub struct BuildMix {
    pub build: BuildType,
    pub label: &'static str,
    pub lines: &'static [MixLine],
}

use Stage::{Envelope as EN, FitOut as FO, Foundations as FD, Frame as FR};

/// [r14-materials] THE table of what each kind of building is made of
/// (Harvey: "every building should have different requirements for
/// materials. glass, brick, concrete, steel, wood, ect for each size/type
/// of architecture"). One row per [`BuildType`], in its order. Units are
/// the goods' own (tonnes, pallets, crates); [`site_bill`] scales them by
/// the lot and the tier. A good appears at most once per stage.
pub const BUILD_MIXES: [BuildMix; BuildType::COUNT] = [
    BuildMix {
        build: BuildType::GlassTower,
        label: "glass tower (steel frame, curtain wall)",
        lines: &[
            ml(R::Concrete, FD, 4.0, 0.5),
            ml(R::Rebar, FD, 0.4, 0.08),
            ml(R::Aggregate, FD, 6.0, 0.6),
            ml(R::Steel, FR, 1.0, 0.35),
            ml(R::Concrete, FR, 2.0, 0.3),
            ml(R::Glass, EN, 2.0, 0.6),
            ml(R::Insulation, EN, 1.0, 0.15),
            ml(R::Wiring, FO, 1.0, 0.25),
            ml(R::Fixtures, FO, 1.0, 0.3),
            ml(R::Pipe, FO, 0.5, 0.15),
        ],
    },
    BuildMix {
        build: BuildType::ConcreteTower,
        label: "concrete tower (concrete frame, block infill)",
        lines: &[
            ml(R::Concrete, FD, 4.0, 0.5),
            ml(R::Rebar, FD, 0.4, 0.08),
            ml(R::Aggregate, FD, 6.0, 0.6),
            ml(R::Concrete, FR, 3.0, 0.6),
            ml(R::Rebar, FR, 0.5, 0.15),
            ml(R::Aggregate, FR, 3.0, 0.8),
            ml(R::Bricks, EN, 3.0, 1.0),
            ml(R::Glass, EN, 1.0, 0.25),
            ml(R::Wiring, FO, 1.0, 0.2),
            ml(R::Fixtures, FO, 1.0, 0.3),
            ml(R::Pipe, FO, 0.5, 0.15),
            ml(R::Paint, FO, 0.5, 0.15),
        ],
    },
    BuildMix {
        build: BuildType::ConcreteBlock,
        label: "concrete block (frame, block walls, shopfront glass)",
        lines: &[
            ml(R::Concrete, FD, 3.0, 0.4),
            ml(R::Aggregate, FD, 5.0, 0.5),
            ml(R::Rebar, FD, 0.3, 0.05),
            ml(R::Concrete, FR, 2.0, 0.5),
            ml(R::Rebar, FR, 0.4, 0.12),
            ml(R::Bricks, EN, 3.0, 1.2),
            ml(R::Glass, EN, 1.0, 0.3),
            ml(R::Roofing, EN, 1.0, 0.0),
            ml(R::Wiring, FO, 0.8, 0.2),
            ml(R::Fixtures, FO, 0.8, 0.25),
            ml(R::Paint, FO, 0.5, 0.15),
        ],
    },
    BuildMix {
        build: BuildType::BrickRow,
        label: "brick row (brick walls, timber floors, tiled roof)",
        lines: &[
            ml(R::Concrete, FD, 2.0, 0.2),
            ml(R::Aggregate, FD, 3.0, 0.3),
            ml(R::Bricks, FR, 6.0, 3.0),
            ml(R::Timber, FR, 2.0, 0.8),
            ml(R::Roofing, EN, 2.0, 0.1),
            ml(R::Glass, EN, 0.5, 0.2),
            ml(R::Insulation, EN, 0.5, 0.2),
            ml(R::Pipe, FO, 0.5, 0.15),
            ml(R::Wiring, FO, 0.5, 0.15),
            ml(R::Fixtures, FO, 0.6, 0.2),
            ml(R::Paint, FO, 0.4, 0.1),
        ],
    },
    BuildMix {
        build: BuildType::TimberHouse,
        label: "timber frame (houses, eco terraces)",
        lines: &[
            ml(R::Concrete, FD, 1.5, 0.1),
            ml(R::Aggregate, FD, 2.0, 0.2),
            ml(R::Timber, FR, 4.0, 2.0),
            ml(R::Roofing, EN, 1.5, 0.2),
            ml(R::Glass, EN, 0.6, 0.25),
            ml(R::Insulation, EN, 0.8, 0.3),
            ml(R::Pipe, FO, 0.4, 0.15),
            ml(R::Wiring, FO, 0.4, 0.15),
            ml(R::Fixtures, FO, 0.5, 0.2),
            ml(R::Paint, FO, 0.4, 0.15),
        ],
    },
    BuildMix {
        build: BuildType::Shack,
        label: "self-built (timber, scrap steel and tin)",
        lines: &[
            ml(R::Aggregate, FD, 1.0, 0.1),
            ml(R::Timber, FR, 1.5, 0.6),
            ml(R::Metal, FR, 0.3, 0.1),
            ml(R::Roofing, EN, 1.0, 0.3),
            ml(R::Fixtures, FO, 0.2, 0.05),
        ],
    },
    BuildMix {
        build: BuildType::SteelShed,
        label: "steel shed (portal frame, slab, cladding)",
        lines: &[
            ml(R::Concrete, FD, 4.0, 0.5),
            ml(R::Aggregate, FD, 6.0, 0.5),
            ml(R::Rebar, FD, 0.4, 0.05),
            ml(R::Steel, FR, 1.5, 0.5),
            ml(R::Roofing, EN, 3.0, 0.6),
            ml(R::Insulation, EN, 0.5, 0.1),
            ml(R::Wiring, FO, 0.8, 0.2),
            ml(R::Pipe, FO, 0.4, 0.1),
        ],
    },
    BuildMix {
        build: BuildType::HeavyPlant,
        label: "heavy plant (concrete, steel and process pipe)",
        lines: &[
            ml(R::Concrete, FD, 6.0, 0.6),
            ml(R::Rebar, FD, 0.8, 0.1),
            ml(R::Aggregate, FD, 8.0, 0.6),
            ml(R::Steel, FR, 2.5, 0.6),
            ml(R::Roofing, EN, 2.0, 0.4),
            ml(R::Pipe, EN, 1.5, 0.3),
            ml(R::Wiring, FO, 1.5, 0.3),
            ml(R::Paint, FO, 0.5, 0.1),
        ],
    },
    BuildMix {
        build: BuildType::Infrastructure,
        label: "infrastructure (concrete decks, steel roofs)",
        lines: &[
            ml(R::Concrete, FD, 5.0, 0.6),
            ml(R::Rebar, FD, 0.6, 0.12),
            ml(R::Aggregate, FD, 8.0, 0.8),
            ml(R::Concrete, FR, 2.0, 0.6),
            ml(R::Steel, FR, 0.8, 0.2),
            ml(R::Roofing, EN, 1.5, 0.2),
            ml(R::Glass, EN, 0.5, 0.15),
            ml(R::Wiring, FO, 0.8, 0.15),
            ml(R::Paint, FO, 0.4, 0.1),
        ],
    },
    BuildMix {
        build: BuildType::Landscape,
        label: "landscape (gravel, timber, paths, benches)",
        lines: &[
            ml(R::Aggregate, FD, 4.0, 0.0),
            ml(R::Timber, FR, 1.0, 0.0),
            ml(R::Concrete, EN, 0.5, 0.0),
            ml(R::Fixtures, FO, 0.3, 0.0),
        ],
    },
    BuildMix {
        build: BuildType::BoxStack,
        label: "container homes (boxes on pads, fitted out)",
        lines: &[
            ml(R::Concrete, FD, 1.5, 0.1),
            ml(R::Steel, FR, 0.2, 0.05),
            ml(R::Glass, EN, 0.3, 0.1),
            ml(R::Insulation, EN, 0.4, 0.1),
            ml(R::Wiring, FO, 0.3, 0.1),
            ml(R::Fixtures, FO, 0.4, 0.1),
            ml(R::Pipe, FO, 0.2, 0.05),
        ],
    },
];

/// [r14-materials] What the sim knows about a site that decides how it is
/// built (the same inputs procgen's `choose_style` keys on).
#[derive(Clone, Copy, Debug)]
pub struct SiteFacts {
    pub land_use: LandUse,
    pub tier: crate::buildings::Tier,
    pub floors: u8,
    pub business: Option<BusinessKind>,
    pub look: Option<crate::districts::Look>,
    /// A power plant or a grid battery.
    pub plant: bool,
    /// A station, depot, port, metro or cable-car stop, a placed service,
    /// a car park.
    pub infrastructure: bool,
    /// A stack developer's home of real boxes.
    pub boxes: bool,
    /// An arcology or a corp's tower.
    pub megastructure: bool,
}

/// [r14-materials] How a site with these facts is built.
pub fn build_type(f: &SiteFacts) -> BuildType {
    use crate::buildings::Tier;
    use crate::districts::Look as L;
    use BuildType as B;
    let n = f.floors;
    if f.boxes {
        return B::BoxStack;
    }
    if f.land_use == LandUse::Park {
        return B::Landscape;
    }
    if f.plant || matches!(f.business, Some(K::Refinery | K::Smelter | K::ChemicalWorks | K::OilWell)) {
        return B::HeavyPlant;
    }
    if f.infrastructure || f.business == Some(K::Parking) {
        return B::Infrastructure;
    }
    if f.megastructure {
        return if f.tier == Tier::High { B::GlassTower } else { B::ConcreteTower };
    }
    let tall = |glass: bool| if glass { B::GlassTower } else { B::ConcreteTower };
    if f.land_use == LandUse::Industrial {
        return match f.look {
            Some(L::Patchwork) => B::Shack,
            Some(L::BrickSteel | L::Historic) => B::BrickRow,
            _ => B::SteelShed,
        };
    }
    match f.look {
        Some(L::Patchwork) => {
            if n <= 3 {
                B::Shack
            } else {
                B::ConcreteBlock
            }
        }
        Some(L::GlassCampus | L::SkylineLuxe | L::TechCampus) if n >= 3 => B::GlassTower,
        // [r25-stories] Brownstones and walk-ups in brick; the towers stone.
        Some(L::Empire) if n <= 7 => B::BrickRow,
        Some(L::Empire) => B::ConcreteTower,
        Some(L::BrickSteel | L::Historic | L::Lantern | L::NightMarket) if n <= 5 => B::BrickRow,
        Some(L::Garden | L::Suburban) if n <= 3 => B::TimberHouse,
        Some(L::SolarpunkGreen | L::Eco) if n <= 8 => B::TimberHouse,
        Some(L::HarbourPastel | L::Tourist) if n <= 2 => B::TimberHouse,
        Some(L::HarbourPastel | L::Tourist) if n <= 5 => B::BrickRow,
        Some(L::Capsule | L::Kowloon) if n >= 5 => B::ConcreteTower,
        Some(L::NeonStrip) if n >= 6 => tall(f.tier != Tier::Low),
        _ => match f.land_use {
            LandUse::Residential => match n {
                0..=2 if f.tier == Tier::Low => B::TimberHouse,
                0..=3 => B::BrickRow,
                4..=6 => B::ConcreteBlock,
                _ => tall(f.tier == Tier::High),
            },
            _ => match n {
                0..=5 => B::ConcreteBlock,
                _ => tall(f.tier != Tier::Low),
            },
        },
    }
}

/// [r14-materials] One line of a site's bill of materials: so much of a
/// good for a stage. A plain list of these is the whole bill, for the
/// site's own orders and for anyone who buys a bill for it (builder
/// companies, the hardware store).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BillLine {
    pub good: Resource,
    pub qty: f32,
    pub stage: Stage,
}

/// [r14-materials] The lot area a mix's numbers are written for; bigger
/// lots scale up (to [`SIZE_MAX`]), smaller ones down (to [`SIZE_MIN`]).
pub const MIX_LOT_AREA: f32 = 500.0;
pub const SIZE_MIN: f32 = 0.6;
pub const SIZE_MAX: f32 = 2.5;

/// [r14-materials] A site's bill of materials: its build type's mix for
/// `floors` floors on a lot of `lot_area` m², at its tier (a smart
/// building is fitted out better, a cheap one skimps), every stage, lines
/// rounded to a tenth of a unit, empty ones dropped.
pub fn site_bill(build: BuildType, floors: u8, lot_area: f32, tier: crate::buildings::Tier) -> Vec<BillLine> {
    use crate::buildings::Tier;
    let size = (lot_area / MIX_LOT_AREA).clamp(SIZE_MIN, SIZE_MAX);
    let tier_f = match tier {
        Tier::Low => 0.85,
        Tier::Mid => 1.0,
        Tier::High => 1.2,
    };
    build
        .mix()
        .lines
        .iter()
        .map(|l| BillLine { good: l.good, qty: ((l.base + l.per_floor * floors as f32) * size * tier_f * 10.0).round() / 10.0, stage: l.stage })
        .filter(|l| l.qty > 0.0)
        .collect()
}

/// [r14-materials] The lines of `bill` for `stage`.
pub fn stage_lines(bill: &[BillLine], stage: Stage) -> impl Iterator<Item = &BillLine> {
    bill.iter().filter(move |l| l.stage == stage)
}

/// [r14-materials] "14 t structural steel, 3 pallets insulation": a load
/// or a pile, what and how much, in each good's unit.
pub fn describe_load(lines: &[(Resource, f32)]) -> String {
    let parts: Vec<String> = lines.iter().filter(|(_, n)| *n > 0.0).map(|(r, n)| format!("{:.0} {} {}", n.max(1.0), good(*r).unit.label(), good(*r).label)).collect();
    if parts.is_empty() { "empty".to_string() } else { parts.join(", ") }
}

/// [r14-materials] What a bill is worth at base prices.
pub fn bill_value(bill: &[BillLine]) -> f32 {
    bill.iter().map(|l| l.qty * l.good.base_price()).sum()
}

/// The stand-in cargo a rubble lorry carries (nothing is sold or stocked).
pub const RUBBLE: Resource = R::Parts;

/// [r14-builders] Every good a building site's bill can name (every
/// `BuildingMaterial`): what the builders' merchant stocks for the trade and
/// a builder keeps in its yard.
pub fn site_materials() -> Vec<Resource> {
    Resource::ALL.into_iter().filter(|r| good(*r).category == GoodCategory::BuildingMaterial).collect()
}

/// [r17-goods] What a builders' merchant stocks and a builder keeps in its
/// yard: every site material but ready-mix concrete, which goes straight
/// from a batching plant to the site in a mixer.
pub fn merchant_stock() -> Vec<Resource> {
    site_materials().into_iter().filter(|r| *r != R::Concrete).collect()
}

/// [r17-goods] The good a buyer of `r` in town takes from a maker: what it
/// is made from (`local_from`), else `r` itself when some recipe makes it
/// (a saw mill's timber, a batching plant's concrete, a cement works'
/// cement).
pub fn local_source(r: Resource) -> Option<Resource> {
    good(r).local_from.or_else(|| BUSINESSES.iter().any(|b| b.outputs.iter().any(|(x, _)| *x == r)).then_some(r))
}

// ── lookups ────────────────────────────────────────────────────────────────

/// The row index of a good. Exhaustive on purpose: a new `Resource`
/// variant does not compile until it is given its place (and its row).
pub const fn good_index(r: Resource) -> usize {
    match r {
        R::Produce => 0,
        R::Grain => 1,
        R::Flour => 2,
        R::BakedGoods => 3,
        R::Meat => 4,
        R::Dairy => 5,
        R::Groceries => 6,
        R::Parts => 7,
        R::Electronics => 8,
        R::Goods => 9,
        R::Crude => 10,
        R::Fuel => 11,
        R::Plastics => 12,
        R::Fish => 13,
        R::Livestock => 14,
        R::Ore => 15,
        R::Fillets => 16,
        R::Art => 17,
        R::Metal => 18,
        R::Cement => 19,
        R::Aggregate => 20,
        R::Bricks => 21,
        R::Glass => 22,
        R::Steel => 23,
        R::Rebar => 24,
        R::Timber => 25,
        R::Roofing => 26,
        R::Insulation => 27,
        R::Pipe => 28,
        R::Wiring => 29,
        R::Fixtures => 30,
        R::Paint => 31,
        R::Drinks => 32,
        R::Medicine => 33,
        R::Limestone => 34,
        R::Concrete => 35,
        R::Logs => 36,
        R::Cloth => 37,
        R::Clothing => 38,
        R::NuclearFuel => 39,
    }
}

/// The row index of a kind of business. Exhaustive on purpose, like
/// [`good_index`].
pub const fn business_index(k: BusinessKind) -> usize {
    match k {
        K::VertFarm => 0,
        K::GrainFarm => 1,
        K::ProteinVat => 2,
        K::Dairy => 3,
        K::Mill => 4,
        K::Fab => 5,
        K::Assembly => 6,
        K::Grocery => 7,
        K::Bakery => 8,
        K::GadgetShop => 9,
        K::Venue => 10,
        K::Office => 11,
        K::Parking => 12,
        K::OilWell => 13,
        K::Refinery => 14,
        K::ContainerYard => 15,
        K::FleetLot => 16,
        K::Fishery => 17,
        K::FishPlant => 18,
        K::TowYard => 19,
        K::Hotel => 20,
        K::TaxiCompany => 21,
        K::CargoHub => 22,
        K::Mechanic => 23,
        K::CarDealer => 24,
        K::TrashCompany => 25,
        K::BikeShop => 26,
        K::CowFarm => 27,
        K::ChickenFarm => 28,
        K::Slaughterhouse => 29,
        K::StripMine => 30,
        K::Marina => 31,
        K::FishingPort => 32,
        K::FishGutting => 33,
        K::FishStickFactory => 34,
        K::FishMarket => 35,
        K::SeafoodRestaurant => 36,
        K::GolfRange => 37,
        K::ArtStudio => 38,
        K::Gallery => 39,
        K::Smelter => 40,
        K::Feedlot => 41,
        K::ChemicalWorks => 42,
        K::BeachResort => 43,
        K::PierRestaurant => 44,
        K::BeachBar => 45,
        K::BoatRental => 46,
        K::Cafe => 47,
        K::Bookshop => 48,
        K::ScrapYard => 49,
        K::Diner => 50,
        K::NoodleBar => 51,
        K::PizzaPlace => 52,
        K::FastFood => 53,
        K::FoodHall => 54,
        K::StreetFood => 55,
        K::FineDining => 56,
        K::BubbleTea => 57,
        K::Bar => 58,
        K::KaraokeBox => 59,
        K::Cinema => 60,
        K::Theatre => 61,
        K::ConcertHall => 62,
        K::BowlingAlley => 63,
        K::Arcade => 64,
        K::Gym => 65,
        K::ComedyClub => 66,
        K::FreightForwarder => 67,
        K::Contractor => 68,
        K::BuildersMerchant => 69,
        K::FoodTruck => 70,
        K::Brewery => 71,
        K::Distillery => 72,
        K::Bottler => 73,
        K::DrugMaker => 74,
        K::Pharmacy => 75,
        K::Quarry => 76,
        K::CementWorks => 77,
        K::BatchingPlant => 78,
        K::SawMill => 79,
        K::TextileMill => 80,
        K::GarmentWorkshop => 81,
        K::ClothesShop => 82,
        K::FashionWholesaler => 83,
    }
}

/// A good's row.
pub fn good(r: Resource) -> &'static GoodRow {
    &GOODS[good_index(r)]
}

/// A kind of business's row.
pub fn business(k: BusinessKind) -> &'static BusinessRow {
    &BUSINESSES[business_index(k)]
}

/// [r25-quickfix] PT31-18: what a business's counter sells of the good `r`,
/// as its card says it. Every eatery's walk-in trade is the one good
/// `BakedGoods` (food made on the premises), so a bubble-tea bar's card read
/// "sells baked goods"; each kind names its own wares here. The good itself
/// (its stock, its price, the trade between kinds) is unchanged.
pub fn sold_as(k: BusinessKind, r: Resource) -> &'static str {
    if r != R::BakedGoods {
        return r.label();
    }
    match k {
        K::BubbleTea => "bubble tea and juice",
        K::Cafe => "coffee and pastries",
        K::Diner => "meals",
        K::NoodleBar => "noodles",
        K::PizzaPlace => "pizza",
        K::FastFood => "burgers and fries",
        K::FoodHall => "hot food",
        K::StreetFood | K::FoodTruck => "street food",
        _ => r.label(),
    }
}

/// The kinds that make `r` (it is among their recipe's outputs), and
/// [r14-materials] those whose output is sold as it (`local_from`).
pub fn makers(r: Resource) -> impl Iterator<Item = BusinessKind> {
    let alt = good(r).local_from;
    BUSINESSES.iter().filter(move |b| b.outputs.iter().any(|(x, _)| *x == r || Some(*x) == alt)).map(|b| b.kind)
}

/// The kinds that use `r` (it is among their recipe's inputs).
pub fn users(r: Resource) -> impl Iterator<Item = BusinessKind> {
    BUSINESSES.iter().filter(move |b| b.inputs.iter().any(|(x, _)| *x == r)).map(|b| b.kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r25-quickfix] PT31-18: a bubble-tea bar sells bubble tea, not baked
    /// goods; a bakery still sells baked goods and a shop its own good.
    #[test]
    fn a_counter_names_its_own_wares() {
        assert_eq!(sold_as(K::BubbleTea, R::BakedGoods), "bubble tea and juice");
        assert_eq!(sold_as(K::Bakery, R::BakedGoods), R::BakedGoods.label());
        assert_eq!(sold_as(K::Grocery, R::Groceries), R::Groceries.label());
        for b in BUSINESSES {
            for (r, _) in b.outputs {
                assert!(!sold_as(b.kind, *r).is_empty());
            }
        }
    }

    /// Every good has its row, at its own index, with a name, a price and
    /// a sensible place in the chains.
    #[test]
    fn every_good_has_a_complete_row() {
        assert_eq!(GOODS.len(), Resource::ALL.len());
        for (i, r) in Resource::ALL.into_iter().enumerate() {
            assert_eq!(good_index(r), i, "{r:?} out of order in Resource::ALL");
            let g = good(r);
            assert_eq!(g.resource, r, "row {i} is {:?}, not {r:?}", g.resource);
            assert!(!g.label.is_empty(), "{r:?} has no label");
            assert!(g.base_price > 0.0, "{r:?} has no price");
            assert!(g.export_keep_hours > 0.0 && g.road_wear >= 1.0, "{r:?}");
            // Someone makes it, or it comes from outside the recipes.
            assert!(makers(r).next().is_some() || !g.note.is_empty(), "{r:?}: nobody makes it and no note says where it comes from");
        }
        let mut labels: Vec<&str> = GOODS.iter().map(|g| g.label).collect();
        labels.sort();
        labels.dedup();
        assert_eq!(labels.len(), GOODS.len(), "two goods share a label");
    }

    /// Every kind of business has its row, at its own index, with a name.
    #[test]
    fn every_business_has_a_complete_row() {
        assert_eq!(BUSINESSES.len(), BusinessKind::ALL.len());
        for (i, k) in BusinessKind::ALL.into_iter().enumerate() {
            assert_eq!(business_index(k), i, "{k:?} out of order in BusinessKind::ALL");
            assert_eq!(k.index(), i, "{k:?}: ALL is not in declaration order");
            let b = business(k);
            assert_eq!(b.kind, k, "row {i} is {:?}, not {k:?}", b.kind);
            assert!(!b.label.is_empty(), "{k:?} has no label");
            assert!(b.stock_hours > 0.0 && b.tab > 0.0 && b.start_capital > 0.0, "{k:?}");
            if let Some(r) = b.walk_in {
                assert!(b.outputs.iter().any(|(x, _)| *x == r), "{k:?} sells {r:?} over the counter but does not make it");
            }
            if let Some((r, n)) = b.home_order {
                assert!(n > 0.0 && b.walk_in == Some(r), "{k:?} delivers {r:?} it does not sell");
            }
        }
        let mut labels: Vec<&str> = BUSINESSES.iter().map(|b| b.label).collect();
        labels.sort();
        labels.dedup();
        assert_eq!(labels.len(), BUSINESSES.len(), "two kinds share a label");
    }

    /// [r14-foodtrucks] Every food-truck type has its row in order, a
    /// price, a filling meal, ingredients someone makes, and hours.
    #[test]
    fn every_food_truck_has_a_complete_row() {
        for (i, k) in TruckKind::ALL.into_iter().enumerate() {
            let r = truck(k);
            assert_eq!(r.kind, k, "row {i} out of order");
            assert!(!r.label.is_empty() && !r.key.is_empty() && !r.menu.is_empty(), "{k:?}");
            assert!(r.price > 0.0 && r.satiety > 0.0 && r.stock > 0.0 && r.hours.1 > r.hours.0 && r.max_len >= crate::food_trucks::MIN_STINT, "{k:?}");
            assert!(!r.ingredients.is_empty());
            for (res, n) in r.ingredients {
                assert!(*n > 0.0 && makers(*res).next().is_some(), "{k:?}: nobody makes {res:?}");
            }
        }
        assert!(truck(TruckKind::IceCream).warm_only && truck(TruckKind::IceCream).jingle);
    }

    /// [r13-catalogue] Plastics travel as pellets in bags: a dry box, not
    /// the round tank container (Harvey: "some containers are round like
    /// fluid ones"). Only liquids go in tanks.
    #[test]
    fn only_liquids_ship_in_tanks() {
        let tanks: Vec<Resource> = Resource::ALL.into_iter().filter(|r| good(*r).ships == BoxKind::Tank).collect();
        assert_eq!(tanks, vec![R::Crude, R::Fuel]);
        assert!(tanks.iter().all(|r| good(*r).unit == Unit::Kilolitre));
        assert_eq!(BoxKind::for_resource(Some(R::Plastics)), BoxKind::Dry);
    }

    /// Every good someone uses can be had: made in town, or it is a site
    /// material or comes from outside the recipes.
    #[test]
    fn every_used_good_has_a_source() {
        for r in Resource::ALL {
            if users(r).next().is_some() {
                assert!(makers(r).next().is_some() || !good(r).note.is_empty(), "{r:?} is used but never made");
            }
        }
        // Every material a bill asks for can be had: made in town, or a
        // note says where it comes from.
        for m in BUILD_MIXES.iter() {
            for l in m.lines {
                assert!(makers(l.good).next().is_some() || !good(l.good).note.is_empty(), "{:?}", l.good);
            }
        }
    }

    /// [r14-materials] Every build type has its mix, in order, with
    /// something for every stage and each good once per stage.
    #[test]
    fn every_build_type_has_a_bill_for_every_stage() {
        for (i, t) in BuildType::ALL.into_iter().enumerate() {
            let m = t.mix();
            assert_eq!(m.build, t, "mix {i} is {:?}, not {t:?}", m.build);
            assert!(!m.label.is_empty());
            for st in Stage::ALL {
                let goods: Vec<Resource> = m.lines.iter().filter(|l| l.stage == st).map(|l| l.good).collect();
                assert!(!goods.is_empty(), "{t:?} orders nothing for its {}", st.label());
                let mut d = goods.clone();
                d.sort();
                d.dedup();
                assert_eq!(d.len(), goods.len(), "{t:?} lists a good twice for its {}", st.label());
            }
            for l in m.lines {
                assert!(l.base >= 0.0 && l.per_floor >= 0.0 && l.base + l.per_floor > 0.0, "{t:?} {:?}", l.good);
            }
            // Every bill, at any size, still has a line per stage.
            for floors in [0u8, 1, 4, 30] {
                let bill = site_bill(t, floors, 120.0, crate::buildings::Tier::Low);
                for st in Stage::ALL {
                    assert!(stage_lines(&bill, st).next().is_some(), "{t:?} at {floors} floors: empty {}", st.label());
                }
            }
        }
    }

    /// [r14-materials] Bills grow with the building: more floors, a
    /// bigger lot or a better tier never ask for less of anything, and
    /// buildings with floors ask for more.
    #[test]
    fn bills_scale_with_floors_lot_and_tier() {
        use crate::buildings::Tier;
        for t in BuildType::ALL {
            let small = site_bill(t, 2, 400.0, Tier::Mid);
            let tall = site_bill(t, 10, 400.0, Tier::Mid);
            let wide = site_bill(t, 2, 1200.0, Tier::Mid);
            let posh = site_bill(t, 2, 400.0, Tier::High);
            for (a, b) in small.iter().zip(tall.iter()).chain(small.iter().zip(wide.iter())).chain(small.iter().zip(posh.iter())) {
                assert_eq!((a.good, a.stage), (b.good, b.stage));
                assert!(b.qty >= a.qty, "{t:?}: {:?} shrank from {} to {}", a.good, a.qty, b.qty);
            }
            assert!(bill_value(&wide) > bill_value(&small) * 1.5, "{t:?}: a lot three times the size costs more");
            if t.mix().lines.iter().any(|l| l.per_floor > 0.0) {
                assert!(bill_value(&tall) > bill_value(&small) * 1.5, "{t:?}: ten floors cost more than two");
            }
        }
        // A glass tower is mostly steel and glass; a brick row bricks; a
        // shack timber; a shed steel.
        let main = |t: BuildType| {
            let bill = site_bill(t, 8, 500.0, Tier::Mid);
            let mut v: Vec<(Resource, f32)> = Vec::new();
            for l in &bill {
                match v.iter_mut().find(|(r, _)| *r == l.good) {
                    Some(e) => e.1 += l.qty * l.good.base_price(),
                    None => v.push((l.good, l.qty * l.good.base_price())),
                }
            }
            v.sort_by(|a, b| b.1.total_cmp(&a.1));
            v.into_iter().take(2).map(|(r, _)| r).collect::<Vec<_>>()
        };
        assert!(main(BuildType::GlassTower).contains(&R::Steel) && main(BuildType::GlassTower).contains(&R::Glass), "{:?}", main(BuildType::GlassTower));
        assert!(main(BuildType::BrickRow).contains(&R::Bricks), "{:?}", main(BuildType::BrickRow));
        assert!(main(BuildType::Shack).contains(&R::Timber), "{:?}", main(BuildType::Shack));
        assert!(main(BuildType::SteelShed).contains(&R::Steel), "{:?}", main(BuildType::SteelShed));
    }

    /// [r14-materials] A building costs about what it did when every site
    /// ordered generic parts (4 loads of 4 + 2 per floor at 9): the
    /// economy keeps its scale. Within a factor of two either way for the
    /// ordinary town buildings at a typical lot.
    #[test]
    fn bills_cost_about_what_parts_did() {
        use crate::buildings::Tier;
        for t in [BuildType::GlassTower, BuildType::ConcreteTower, BuildType::ConcreteBlock, BuildType::BrickRow, BuildType::TimberHouse, BuildType::SteelShed] {
            for floors in [2u8, 5, 12] {
                let old = 4.0 * (4.0 + 2.0 * floors as f32) * 9.0;
                let new = bill_value(&site_bill(t, floors, MIX_LOT_AREA, Tier::Mid));
                assert!(new > old * 0.4 && new < old * 2.0, "{t:?} at {floors} floors: {new:.0} against {old:.0}");
            }
        }
    }

    /// [r14-materials] Building materials ship as they would: steel,
    /// rebar and timber on flat racks, cement in bulk boxes, sand and
    /// gravel in open tops; none in tanks; a lorry for each.
    #[test]
    fn building_materials_ship_sensibly() {
        let mats: Vec<Resource> = Resource::ALL.into_iter().filter(|r| good(*r).category == GoodCategory::BuildingMaterial).collect();
        assert!(mats.len() >= 13, "{mats:?}");
        for r in &mats {
            assert_ne!(good(*r).ships, BoxKind::Tank, "{r:?}");
            assert!(good(*r).truck.is_truck(), "{r:?} comes in a {:?}", good(*r).truck);
            assert!(!good(*r).note.is_empty(), "{r:?}: say where it comes from");
        }
        for r in [R::Steel, R::Rebar, R::Timber] {
            assert_eq!(good(r).ships, BoxKind::FlatRack, "{r:?}");
        }
        assert_eq!(good(R::Cement).ships, BoxKind::Bulk);
        assert_eq!(good(R::Aggregate).ships, BoxKind::OpenTop);
        // Local makers: the smelter makes steel, the strip mine sand and
        // gravel, the refinery pipe.
        assert!(makers(R::Steel).any(|k| k == K::Smelter));
        assert!(makers(R::Aggregate).any(|k| k == K::StripMine));
        assert!(makers(R::Pipe).any(|k| k == K::Refinery));
    }

    /// [r14-materials] Build types follow the architecture.
    #[test]
    fn build_types_follow_the_district_and_the_size() {
        use crate::buildings::Tier;
        use crate::districts::Look;
        let f = |land_use, floors, tier, look| SiteFacts { land_use, tier, floors, business: None, look, plant: false, infrastructure: false, boxes: false, megastructure: false };
        assert_eq!(build_type(&f(LandUse::Commercial, 20, Tier::High, Some(Look::GlassCampus))), BuildType::GlassTower);
        assert_eq!(build_type(&f(LandUse::Residential, 3, Tier::Low, Some(Look::BrickSteel))), BuildType::BrickRow);
        assert_eq!(build_type(&f(LandUse::Residential, 1, Tier::Low, Some(Look::Patchwork))), BuildType::Shack);
        assert_eq!(build_type(&f(LandUse::Residential, 2, Tier::Mid, Some(Look::Garden))), BuildType::TimberHouse);
        assert_eq!(build_type(&f(LandUse::Industrial, 1, Tier::Mid, None)), BuildType::SteelShed);
        assert_eq!(build_type(&f(LandUse::Residential, 14, Tier::Mid, None)), BuildType::ConcreteTower);
        assert_eq!(build_type(&f(LandUse::Commercial, 14, Tier::High, None)), BuildType::GlassTower);
        assert_eq!(build_type(&f(LandUse::Park, 0, Tier::Mid, None)), BuildType::Landscape);
        assert_eq!(build_type(&SiteFacts { plant: true, ..f(LandUse::Industrial, 2, Tier::Mid, None) }), BuildType::HeavyPlant);
        assert_eq!(build_type(&SiteFacts { boxes: true, ..f(LandUse::Residential, 3, Tier::Low, None) }), BuildType::BoxStack);
    }

    /// [r16-docs] The two lists in `docs/catalogue.md` ("Every good and
    /// every kind of business"), as this catalogue makes them.
    fn catalogue_md_lists() -> String {
        let names = |ks: &mut dyn Iterator<Item = BusinessKind>| {
            let v: Vec<String> = ks.map(|k| format!("{k:?}")).collect();
            if v.is_empty() { "-".to_string() } else { v.join(", ") }
        };
        let goods = |gs: &[(Resource, f32)]| {
            let v: Vec<String> = gs.iter().map(|(r, _)| format!("{r:?}")).collect();
            if v.is_empty() { "-".to_string() } else { v.join(", ") }
        };
        let mut s = String::from("| Good | Label | Category | Unit | Made by |
|---|---|---|---|---|
");
        for g in GOODS.iter() {
            s += &format!("| `{:?}` | {} | {} | {} | {} |
", g.resource, g.label, g.category.label(), g.unit.label(), names(&mut makers(g.resource)));
        }
        s += "
| Kind | API key | Grows on | Uses | Makes |
|---|---|---|---|---|
";
        for b in BUSINESSES.iter() {
            let mut on: Vec<&str> = Vec::new();
            for (list, name) in [(INDUSTRIAL, "industrial"), (COMMERCIAL, "commercial"), (ENTERTAINMENT, "leisure"), (CIVIC, "civic")] {
                if list.contains(&b.kind) {
                    on.push(name);
                }
            }
            let on = if on.is_empty() { "- (its own system)".to_string() } else { on.join(", ") };
            s += &format!("| `{:?}` | `{}` | {} | {} | {} |
", b.kind, b.kind.key(), on, goods(b.inputs), goods(b.outputs));
        }
        s
    }

    /// [r16-docs] Doc guard: `docs/catalogue.md` lists every good and every
    /// kind of business, as the catalogue has them, between its
    /// `doc-guard` markers. After adding a good or a kind (or changing a
    /// recipe's goods), rewrite the lists with
    /// `ND_BLESS_DOCS=1 cargo test -p nd_sim catalogue_md_lists_every_good_and_kind`.
    #[test]
    fn catalogue_md_lists_every_good_and_kind() {
        const START: &str = "<!-- doc-guard: catalogue lists start -->
";
        const END: &str = "<!-- doc-guard: catalogue lists end -->";
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/catalogue.md");
        // [r16-tidy] Escapes, not literal line breaks (see the REMOTE.md guard).
        let doc = std::fs::read_to_string(&path).expect("docs/catalogue.md").replace("\r\n", "\n");
        let a = doc.find(START).expect("docs/catalogue.md has no doc-guard start marker") + START.len();
        let b = a + doc[a..].find(END).expect("docs/catalogue.md has no doc-guard end marker");
        let want = catalogue_md_lists();
        if doc[a..b] != want {
            if std::env::var_os("ND_BLESS_DOCS").is_some() {
                std::fs::write(&path, format!("{}{}{}", &doc[..a], want, &doc[b..])).expect("write docs/catalogue.md");
                return;
            }
            panic!("docs/catalogue.md's lists of goods and kinds are out of date; run with ND_BLESS_DOCS=1 to rewrite them. Wanted:
{want}");
        }
        for r in Resource::ALL {
            assert!(doc.contains(&format!("| `{r:?}` |")), "{r:?} not listed");
        }
        for k in BusinessKind::ALL {
            assert!(doc.contains(&format!("| `{k:?}` |")), "{k:?} not listed");
        }
    }

    /// [r14-materials] The table of example bills, for the docs and the
    /// report: `cargo test -p nd_sim print_example_bills -- --nocapture`.
    #[test]
    fn print_example_bills() {
        use crate::buildings::Tier;
        for (t, floors) in [(BuildType::GlassTower, 20u8), (BuildType::ConcreteTower, 12), (BuildType::BrickRow, 3), (BuildType::TimberHouse, 2), (BuildType::Shack, 1), (BuildType::SteelShed, 1)] {
            let bill = site_bill(t, floors, MIX_LOT_AREA, Tier::Mid);
            println!("{} at {floors} floors, worth {:.0} (parts bill was {:.0}):", t.label(), bill_value(&bill), 4.0 * (4.0 + 2.0 * floors as f32) * 9.0);
            for st in Stage::ALL {
                let v: Vec<(Resource, f32)> = stage_lines(&bill, st).map(|l| (l.good, l.qty)).collect();
                println!("  {}: {}", st.label(), describe_load(&v));
            }
        }
    }

    /// [r32-econ] The market roles and growth column say what the old
    /// lists said (the TaxiCompany/CargoHub lists in the buyers, the label
    /// match in `estate::branches`, the in-place and farm lists).
    #[test]
    fn market_role_and_growth_columns_match_the_old_lists() {
        use BusinessKind as K;
        for b in BUSINESSES.iter() {
            let k = b.kind;
            assert_eq!(b.market_role.kept(), matches!(k, K::TaxiCompany | K::CargoHub), "{k:?}");
            assert_eq!(!b.market_role.going_concern(), matches!(k, K::Parking | K::TaxiCompany | K::CargoHub), "{k:?}");
            assert_eq!(b.market_role.public(), matches!(k, K::Office | K::CargoHub), "{k:?}");
            assert_eq!(b.growth == Growth::Farm, matches!(k, K::GrainFarm | K::Dairy | K::CowFarm | K::ChickenFarm | K::Feedlot), "{k:?}");
            assert_eq!(matches!(b.growth, Growth::InPlace | Growth::Farm), matches!(k, K::StripMine | K::OilWell | K::GrainFarm | K::Dairy | K::CowFarm | K::ChickenFarm | K::Feedlot | K::Parking), "{k:?}");
            assert_eq!(b.growth == Growth::Branches, matches!(k, K::TaxiCompany | K::Bakery | K::TowYard) || matches!(b.label, "car repair shop" | "bike shop" | "trash company"), "{k:?}");
            assert!((0.0..=1.0).contains(&b.soil_loss), "{k:?}");
        }
    }

    /// [r32-econ] Refactor rule 1: what the market may do with a kind is
    /// its `market_role` column, not a `matches!` list of kinds in the
    /// buyers.
    #[test]
    fn no_taxi_and_cargo_hub_lists_outside_the_catalogue() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![root];
        let mut bad = Vec::new();
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("catalogue.rs") {
                    let text = std::fs::read_to_string(&p).unwrap();
                    // [r33-fixes] Each `matches!(...)` whole, to its closing
                    // bracket: a list spread over lines is caught too.
                    for (at, _) in text.match_indices("matches!(") {
                        let body = matches_body(&text[at + "matches!".len()..]);
                        if body.contains("TaxiCompany") && body.contains("CargoHub") {
                            bad.push(format!("{}:{}", p.display(), text[..at].lines().count().max(1)));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "use `BusinessKind::market_role` instead: {bad:?}");
    }

    /// The text of a bracketed group starting at `s` ("(...)"), to its
    /// matching close (or the end).
    fn matches_body(s: &str) -> &str {
        let mut depth = 0i32;
        for (i, ch) in s.char_indices() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return &s[..=i];
                    }
                }
                _ => {}
            }
        }
        s
    }

    /// [r33-fixes] (r32 review (d)) The guard above sees a list spread over
    /// lines, and not two lists that each name one of the kinds.
    #[test]
    fn the_kind_list_guard_sees_lists_over_several_lines() {
        let multi = "matches!(
    k,
    BusinessKind::TaxiCompany
        | BusinessKind::CargoHub
)";
        let body = matches_body(&multi["matches!".len()..]);
        assert!(body.contains("TaxiCompany") && body.contains("CargoHub"));
        let apart = "matches!(k, K::TaxiCompany) || matches!(k, K::CargoHub)";
        assert!(apart.match_indices("matches!(").all(|(at, _)| {
            let b = matches_body(&apart[at + "matches!".len()..]);
            !(b.contains("TaxiCompany") && b.contains("CargoHub"))
        }));
    }
}
