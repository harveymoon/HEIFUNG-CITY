//! [land] The land market: population pressure and the density it allows,
//! sale prices, who owns what (firms with branches and merged plots, people
//! with several homes), the forms merged plots are built in, and the
//! super-elite (fictional billionaires) with their mansions, NIMBY pull and
//! escorted convoys. The data lives here; the `World` side is
//! `world/estate.rs`.
//!
//! Everything is saved with serde defaults: a save from before this module
//! loads with an empty market, no owners and a cold pressure grid that
//! warms on its first hourly sample.

use crate::buildings::BuildingId;
use crate::catalogue::Growth;
use crate::citizens::{CitizenId, HouseholdId};
use crate::market::BusinessKind;
use crate::traffic::CarId;
use crate::vehicle::VehicleModel;
use crate::zoning::{polygon_area, LandUse, Lot, LotId};
use glam::Vec2;
use serde::{Deserialize, Serialize};
use slotmap::{new_key_type, SlotMap};
use std::collections::BTreeMap;

new_key_type! {
    /// A firm or a person owning one or more properties.
    pub struct OwnerId;
}

// ── tuning ───────────────────────────────────────────────────────────────────

/// Side of a pressure cell, metres.
pub const PRESSURE_CELL: f32 = 64.0;
/// Weight of one hourly sample in the running average while pressure
/// falls: about two days of memory, so a quiet weekend does not empty a
/// district's prospects.
pub const PRESSURE_ALPHA: f32 = 1.0 / 48.0;
/// ... and while it rises: half a day, so a town growing fast is not built
/// a week behind its people (a single rush hour still moves it little).
pub const PRESSURE_ALPHA_UP: f32 = 1.0 / 12.0;
/// Pressure (people present plus people moving through a cell, smoothed)
/// below which land stays low: one or two storeys.
pub const PRESSURE_FLOOR0: f32 = 4.0;
/// Pressure for each floor above two, at a mobility of one.
pub const PRESSURE_PER_FLOOR: f32 = 2.5;
/// [pt-growth] People out on foot (walking, cycling, waiting at a stop,
/// on a bench, loitering, sightseeing) per cell, smoothed: about a day and
/// a half to rise and four days to fall, so a busy main street is a busy
/// main street all week, not just at rush hour.
pub const FOOT_ALPHA_UP: f32 = 1.0 / 36.0;
pub const FOOT_ALPHA_DOWN: f32 = 1.0 / 96.0;
/// What one person out on foot adds to the land density, over what they
/// add as someone present: the street life developers build for.
pub const FOOT_WEIGHT: f32 = 2.0;
/// Floors pressure can justify at most.
pub const PRESSURE_MAX_FLOORS: u8 = 40;
/// Floors over the old neighbour-density cap pressure may add: towers rise
/// beside other buildings, not in a field.
pub const PRESSURE_OVER_NEIGHBOURS: u8 = 5;
/// People a town needs before pressure caps its heights: a hamlet keeps
/// the neighbour rule alone (and small test towns build as they always did).
pub const PRESSURE_MIN_POP: usize = 300;
/// Height at or under which a block counts as low density (shacks,
/// trailer parks, suburbs, McMansions, mansions).
pub const LOW_DENSITY_FLOORS: u8 = 3;

/// [pt-growth] Lot assembly: where the land density asks for at least
/// `ASSEMBLY_MIN_FLOORS`, developers buy a row of small, low plots (each
/// under `ASSEMBLY_SMALL_LOT` m², at most `ASSEMBLY_MAX_OLD_FLOORS` high,
/// three to `ASSEMBLY_MAX_LOTS` of them in a compact block) and put one
/// bigger building across them: five bungalows become a block of flats.
pub const ASSEMBLY_MIN_FLOORS: u8 = 4;
pub const ASSEMBLY_SMALL_LOT: f32 = 1100.0;
pub const ASSEMBLY_MAX_OLD_FLOORS: u8 = 3;
pub const ASSEMBLY_MIN_LOTS: usize = 3;
pub const ASSEMBLY_MAX_LOTS: usize = 5;
/// The assembled block may be this much less compact than a merge.
pub const ASSEMBLY_HULL_SLACK: f32 = 1.15;
/// [pt-growth] Foreclosure: a block of homes at most this full ...
pub const FORECLOSE_OCCUPANCY: f32 = 0.35;
/// ... for this many days in a row while people wait for homes they can
/// afford is sold cheap to a developer, who cuts the rent (or rebuilds).
pub const FORECLOSE_DAYS: u8 = 5;
/// What a foreclosed building sells for, against its price.
pub const FORECLOSE_DISCOUNT: f64 = 0.6;
/// [r19-housing] Foreclosures a day in a housing crisis
/// (`World::cheap_homes_crisis`; 2 otherwise).
pub const FORECLOSE_PER_DAY_CRISIS: u32 = 6;
/// [r19-housing] A housing crisis: over this many people on the street ...
pub const HOUSING_CRISIS_MIN: usize = 20;
/// ... and over this share of the town.
pub const HOUSING_CRISIS_SHARE: f32 = 0.02;
/// ... while under this share of the working-age adults are out of work.
pub const HOUSING_CRISIS_MAX_JOBLESS: f32 = 0.08;

/// Most properties merged into one building (the primary lot included).
pub const MAX_MERGED_LOTS: usize = 4;
/// [land-assembly] An open-ground site (a strip mine's pit, an oil field,
/// fields, a car park) grows to at most this many plots...
pub const BIG_SITE_LOTS: usize = 8;
/// ... the rest of industry (a factory, a refinery) to this many.
/// [r26-backlots] (re-review) Kept at 6 until the Empire District's
/// industry rule is done: r26 raised it to 8 without measuring it.
pub const INDUSTRY_SITE_LOTS: usize = 6;
/// [r26-backlots] Farms (fields, pasture, pens) spread over many plots:
/// Harvey 2026-12-02 "factories and farms grow much larger".
pub const FARM_SITE_LOTS: usize = 16;
/// [land-assembly] An open-ground site need not be a neat block: its plots'
/// hull may be this much bigger than they are (it is drawn on the plots
/// themselves, `World::footprint`).
pub const SITE_HULL_SLACK: f32 = 1.4;
/// A merged footprint whose convex hull is more than this much bigger than
/// its plots is refused (the plots do not form one compact block).
pub const MERGE_HULL_SLACK: f32 = 1.06;

/// Billionaires need this many people in town...
pub const ELITE_MIN_POP: usize = 900;
/// ...and inequality at least this high (Gini of earners' incomes)...
pub const ELITE_MIN_GINI: f32 = 0.40;
/// ...and the top twentieth earning at least this many times the median.
pub const ELITE_MIN_TOP_RATIO: f32 = 3.5;
/// Chance per day one arrives (or a local makes it big) when all holds.
pub const ELITE_DAILY_CHANCE: f64 = 0.05;
/// People per billionaire the town can carry, and the hard cap.
pub const ELITE_PEOPLE_EACH: usize = 2500;
pub const ELITE_MAX: usize = 6;
/// Quiet land: pressure at most this much, or this share of the median
/// pressure on the town's built lots if that is more (a city of ten
/// thousand hums everywhere; quiet is relative), and nuisance and fouled
/// ground at most these.
pub const ELITE_QUIET_PRESSURE: f32 = 4.0;
pub const ELITE_QUIET_SHARE: f32 = 0.3;
pub const ELITE_MAX_NUISANCE: f32 = 0.03;
pub const ELITE_MAX_CONTAMINATION: f32 = 0.05;
/// Floors of other buildings within `ELITE_DENSITY_RADIUS` at most.
pub const ELITE_MAX_NEARBY_FLOORS: u32 = 150;
pub const ELITE_DENSITY_RADIUS: f32 = 150.0;
/// No industry or nightlife this close.
pub const ELITE_NUISANCE_CLEARANCE: f32 = 160.0;
/// The grounds a mansion wants: plots are added (up to `MAX_MERGED_LOTS`)
/// until the estate is at least this big, and a site under the minimum
/// is passed over.
pub const ELITE_MIN_AREA: f32 = 1400.0;
pub const ELITE_WANT_AREA: f32 = 2600.0;
/// Billionaires like company: a site this close to another mansion is
/// preferred.
pub const ELITE_ATTRACT_RADIUS: f32 = 650.0;

/// NIMBY: the land value lift round a mansion, its reach (capped), how
/// fast it fades per day, and how many cheap homes nearby are priced out
/// at most (two a day).
pub const NIMBY_RADIUS: f32 = 200.0;
pub const NIMBY_MAX_RADIUS: f32 = 260.0;
pub const NIMBY_LIFT: f32 = 0.22;
pub const NIMBY_DECAY: f32 = 0.96;
pub const NIMBY_PRICE_OUT_CAP: u8 = 6;
pub const NIMBY_PRICE_OUT_PER_DAY: u8 = 2;
/// Inside a NIMBY radius nothing is redeveloped taller than this.
pub const NIMBY_HEIGHT_CAP: u8 = 3;

/// Net worth (dollars) from which the richest billionaire gets a police
/// escort in front of the convoy.
pub const POLICE_ESCORT_WORTH: f64 = 20e9;

// ── forms ────────────────────────────────────────────────────────────────────

/// What a building on merged or bought plots was built as, for the
/// renderer and the inspector. Ordinary buildings have none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Form {
    /// A family bought two plots and built one big house with a pool.
    McMansion,
    /// A billionaire's house with grounds and a garden.
    Mansion,
    /// A firm's plots merged under one building of its usual kind (an oil
    /// field across every plot, a bigger factory or datacentre).
    Merged,
    /// A hotel grown over its neighbours: valet parking, a roof pool and
    /// sky-bridges.
    MegaHotel,
    /// A gallery grown into a museum.
    Museum,
    /// [supertall] A league tower (skyscraper, supertall or megatall) on a
    /// site its developer assembled; `Plot::tower` has its height and form.
    Tower,
    /// [malls] An LA-style strip mall: two or three storeys, a row of
    /// shopfronts with a sign over each door and a small car park in front.
    StripMall,
    /// [malls] One building holding many shops (tenants) round its own car
    /// park.
    Mall,
    /// [malls] A mall grown over the land round it: anchor stores, a food
    /// court, a parking structure; draws shoppers from across town.
    MegaMall,
    /// [megablocks] A mega-corp's arcology over a block of plots: homes,
    /// shops, offices and sky gardens in one (`Plot::megablock`).
    MegaBlock,
    /// [r42-density] A podium of shops filling the plot with a slender tower
    /// of apartments or offices on it (`crate::podium`).
    PodiumTower,
    /// [r46-estates] One of a housing estate's apartment blocks, the same as
    /// the rest of them (`crate::housing`, `Plot::housing`).
    EstateBlock,
    /// [r46-estates] ... or one of its houses.
    EstateHouse,
}

impl Form {
    pub fn label(self) -> &'static str {
        match self {
            Form::McMansion => "McMansion",
            Form::Mansion => "mansion",
            Form::Merged => "merged plots",
            Form::MegaHotel => "mega hotel",
            Form::Museum => "museum",
            Form::Tower => "tower",
            Form::StripMall => "strip mall",
            Form::Mall => "mall",
            Form::MegaMall => "mega-mall",
            Form::MegaBlock => "mega-block",
            Form::PodiumTower => "podium tower",
            Form::EstateBlock => "estate block",
            Form::EstateHouse => "estate house",
        }
    }

    /// [r46-estates] One of an estate's buildings (`crate::housing`).
    pub fn is_housing(self) -> bool {
        matches!(self, Form::EstateBlock | Form::EstateHouse)
    }

    /// [malls] A strip mall, mall or mega-mall: shops let as units.
    pub fn is_mall(self) -> bool {
        matches!(self, Form::StripMall | Form::Mall | Form::MegaMall)
    }

    /// Lived in by the household that owns it: no rent.
    pub fn owner_occupied(self) -> bool {
        matches!(self, Form::McMansion | Form::Mansion)
    }
}

/// The form a business grows into when it buys its neighbours, by kind.
/// `None` for kinds that open branches instead, or do neither. Galleries
/// (added by the economy branch) are matched by label, so this keeps
/// working whichever lands first.
pub fn expansion_form(kind: BusinessKind) -> Option<Form> {
    use BusinessKind as K;
    match kind {
        K::Hotel => Some(Form::MegaHotel),
        K::OilWell | K::Refinery | K::Fab | K::Assembly | K::GrainFarm | K::VertFarm | K::Dairy | K::ProteinVat | K::Mill | K::ContainerYard => Some(Form::Merged),
        K::GadgetShop | K::Office | K::Venue | K::Grocery => Some(Form::Merged),
        // [companies] Fleet yards: a bigger yard runs more vehicles.
        K::TowYard | K::TrashCompany | K::FleetLot => Some(Form::Merged),
        K::Gallery => Some(Form::Museum),
        // [land-assembly] Most industry grows over the land behind it (a
        // strip mine's pit, a feedlot's pens), and a car park over the
        // plots behind its road plot.
        K::Parking => Some(Form::Merged),
        _ if kind.industry().is_some() => Some(Form::Merged),
        _ => None,
    }
}

/// [land-assembly] Plots a business's site may grow to (the road plot
/// included): open-ground trades (pits, fields, wells, pens, car parks)
/// spread furthest, the rest of industry further than a shop.
pub fn site_cap(kind: BusinessKind) -> usize {
    if is_farm(kind) {
        FARM_SITE_LOTS
    } else if grows_in_place(kind) {
        BIG_SITE_LOTS
    } else if kind.industry().is_some() {
        INDUSTRY_SITE_LOTS
    } else {
        MAX_MERGED_LOTS
    }
}

/// [r26-backlots] A farm: fields, pastures, pens (`FARM_SITE_LOTS`).
pub fn is_farm(kind: BusinessKind) -> bool {
    kind.growth() == Growth::Farm
}

/// Spreads over the plots it buys while it stays open (the catalogue's
/// `growth` column: in place, or a farm).
pub fn grows_in_place(kind: BusinessKind) -> bool {
    matches!(kind.growth(), Growth::InPlace | Growth::Farm)
}

/// Grows by opening branches across the city rather than by buying the
/// plots next door (the catalogue's `growth` column).
pub fn branches(kind: BusinessKind) -> bool {
    kind.growth() == Growth::Branches
}

// ── per-building record ──────────────────────────────────────────────────────

/// A building's place in the land market: the extra plots it stands on,
/// the form it was built in and who owns it. Default for every building
/// from before (one plot, no form, independently owned).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plot {
    /// Plots beyond `Building::lot` the building spans. Each stays a lot
    /// for zoning and points at this building.
    #[serde(default)]
    pub extra_lots: Vec<LotId>,
    #[serde(default)]
    pub form: Option<Form>,
    /// `None`: an independent owner (the residents' landlord, the business
    /// itself).
    #[serde(default)]
    pub owner: Option<OwnerId>,
    /// Plots bought and waiting for the building on them to come down
    /// before this one is rebuilt across them.
    #[serde(default)]
    pub pending_lots: Vec<LotId>,
    /// The form to build in once the pending plots are clear.
    #[serde(default)]
    pub pending_form: Option<Form>,
    /// The household that bought it and moves in when it is done (McMansions
    /// and mansions).
    #[serde(default)]
    pub buyer: Option<HouseholdId>,
    /// [supertall] A league tower: its height, form and developer.
    #[serde(default)]
    pub tower: Option<crate::towers::Tower>,
    /// [megablocks] A mega-corp's arcology: its plan and its tallies.
    #[serde(default)]
    pub megablock: Option<crate::megablock::MegaBlock>,
    /// [r46-estates] The housing estate it is a block of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub housing: Option<crate::housing::HousingPlot>,
}

impl Plot {
    pub fn merged(&self) -> bool {
        !self.extra_lots.is_empty()
    }

    /// Every plot including `primary`.
    pub fn lots(&self, primary: LotId) -> Vec<LotId> {
        std::iter::once(primary).chain(self.extra_lots.iter().copied()).collect()
    }
}

// ── owners ───────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum OwnerKind {
    /// A business with branches or merged plots.
    Firm { kind: BusinessKind },
    /// A developer buying out low buildings where the city presses for more.
    Developer,
    /// A household owning its home (a McMansion).
    Household { household: HouseholdId },
    /// A billionaire.
    Elite { citizen: CitizenId },
    /// A citizen who owns what they founded (a taxi firm's founder).
    Person { citizen: CitizenId },
    /// [megacorp] A mega-corporation grown out of a company of `kind`
    /// (`crate::corp::MegaCorp`, found by this owner's id).
    MegaCorp { kind: BusinessKind },
    /// [megacorp] A university and the buildings round its campus
    /// (`crate::corp::Campus`).
    University { campus: BuildingId },
    /// [ledger] A resident's property company: what they buy to let is the
    /// company's, the tenants pay it, it pays the founder a dividend
    /// (`World::settle_owners`).
    Company { founder: CitizenId },
    /// [companies] A local builder and landlord firm founded by a resident:
    /// buys low buildings where the town presses for more, rebuilds them
    /// bigger and lets them (`crate::companies`). Took the out-of-town
    /// developers' place; its money works like a property company's.
    Builder { founder: CitizenId },
}

impl OwnerKind {
    /// The citizen behind the owner, for a person or a billionaire.
    pub fn citizen(&self) -> Option<CitizenId> {
        match self {
            OwnerKind::Elite { citizen } | OwnerKind::Person { citizen } => Some(*citizen),
            _ => None,
        }
    }

    /// [companies] The resident behind the owner: the person or billionaire
    /// themselves, or the founder of a property company or builder.
    pub fn founder(&self) -> Option<CitizenId> {
        match self {
            OwnerKind::Elite { citizen } | OwnerKind::Person { citizen } | OwnerKind::Company { founder: citizen } | OwnerKind::Builder { founder: citizen } => Some(*citizen),
            _ => None,
        }
    }

    /// [companies] A landlord that lets what it owns (its businesses pay it
    /// rent): a developer, the university, a property company, a builder.
    pub fn lets(&self) -> bool {
        matches!(self, OwnerKind::Developer | OwnerKind::University { .. } | OwnerKind::Company { .. } | OwnerKind::Builder { .. })
    }

    /// [companies] A firm that buys and rebuilds where the town presses for
    /// more: a local builder, or an old save's out-of-town developer.
    pub fn builds(&self) -> bool {
        matches!(self, OwnerKind::Developer | OwnerKind::Builder { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Owner {
    pub name: String,
    pub kind: OwnerKind,
    /// Every property, oldest first.
    pub properties: Vec<BuildingId>,
    /// Paid for properties, cumulative.
    #[serde(default)]
    pub spent: f64,
    pub since_day: u32,
    /// [sweep-sim] What an investor's holdings paid them yesterday (rent
    /// from tenants, a share of a business's profit), and in all.
    #[serde(default)]
    pub income_day: f32,
    #[serde(default)]
    pub earned: f64,
    /// [ledger] The owner's own money (firms, developers, residents'
    /// property companies): the mirror of its ledger account. Mega-corps
    /// keep theirs in `MegaCorp::cash`, the university in `Campus::funds`,
    /// residents in their household's purse.
    #[serde(default)]
    pub money: f64,
    /// [ledger] Rent collected today and yesterday.
    #[serde(default)]
    pub rent_today: f32,
    #[serde(default)]
    pub rent_yesterday: f32,
    /// [companies] Its fleet livery (an index into
    /// `crate::companies::FLEET_COLOURS`), once it runs vehicles.
    #[serde(default)]
    pub livery: Option<u8>,
    /// [companies] What happened to it, oldest first (founded, grew,
    /// renamed, merged, sold up), at most `HISTORY_MAX` lines.
    #[serde(default)]
    pub history: Vec<crate::companies::OwnerNote>,
    /// [companies] A builder that has taken its grown-up name.
    #[serde(default)]
    pub grown: bool,
}

// ── the super-elite ──────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EliteOrigin {
    /// A local who made a fortune.
    Local,
    /// Visited and stayed.
    Visitor,
}

/// A billionaire: a citizen with a fortune, an owner record, a mansion
/// (once built) and a garage of supercars. Fictional people only: names
/// come from the town's own generator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Elite {
    pub citizen: CitizenId,
    pub owner: OwnerId,
    /// Dollars.
    pub net_worth: f64,
    pub origin: EliteOrigin,
    pub mansion: Option<BuildingId>,
    pub cars: Vec<VehicleModel>,
    /// Black escort cars round the supercar (2..5 by net worth).
    pub escorts: u8,
    /// The very richest ride behind a police car.
    pub police: bool,
    pub since_day: u32,
}

impl Elite {
    /// Escort cars for a fortune: two from a billion, five from forty.
    pub fn escorts_for(net_worth: f64) -> u8 {
        let b = (net_worth / 1e9).max(1.0);
        (2.0 + (b.log10() / 40f64.log10()) * 3.0).round().clamp(2.0, 5.0) as u8
    }

    /// Bodyguards on foot: one per escort car.
    pub fn guards(&self) -> u8 {
        self.escorts
    }
}

/// The pull of a mansion on the land round it, fading day by day.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Nimby {
    pub center: Vec2,
    pub radius: f32,
    /// Land value lift at the centre, fading.
    pub strength: f32,
    pub mansion: BuildingId,
    /// Cheap homes still allowed to be priced out (counts down).
    pub price_out_left: u8,
}

/// A billionaire on the road: the supercar, the black cars behind it and
/// the police car in front.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Convoy {
    pub citizen: CitizenId,
    pub boss: CarId,
    pub escorts: Vec<CarId>,
    pub police: Option<CarId>,
    /// Where the boss got out, and until when the guards stand there.
    #[serde(default)]
    pub stop: Option<(Vec2, u64)>,
}

impl Convoy {
    pub fn cars(&self) -> impl Iterator<Item = CarId> + '_ {
        self.escorts.iter().copied().chain(self.police)
    }
}

// ── statistics ───────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EstateStats {
    /// [r25-stories] Works in the Empire District rebuilt as shops by their
    /// owners (`World::convert_works`).
    pub works_converted_total: u32,
    pub buyouts_total: u32,
    pub merges_total: u32,
    pub branches_total: u32,
    pub mcmansions_total: u32,
    pub mansions_total: u32,
    pub elites_total: u32,
    pub priced_out_total: u32,
    pub convoys_total: u32,
    pub buyouts_today: u32,
    /// [relocate] Businesses that moved after a buyout, and those that
    /// found nowhere they could afford.
    pub relocated_total: u32,
    pub relocate_failed_total: u32,
    /// [rich] Second homes and businesses the well-off bought.
    pub investments_total: u32,
    /// [pt-growth] Rows of small plots developers bought together and
    /// rebuilt as one bigger building, and the plots that went into them.
    pub assemblies_total: u32,
    pub assembled_lots_total: u32,
    /// [pt-growth] Developer-owned buildings rebuilt taller again.
    pub redensified_total: u32,
    /// [pt-growth] Half-empty blocks their owners lost to a developer.
    pub foreclosures_total: u32,
    /// [land-assembly] Plots open-ground sites (pits, oil fields, car
    /// parks) bought round them and spread over, and the backland among them.
    pub site_plots_total: u32,
    pub backland_plots_total: u32,
    /// [malls] Stores rebuilt as malls, and malls grown into mega-malls.
    pub malls_total: u32,
    pub mega_malls_total: u32,
    /// [malls] Old low shop buildings rebuilt as strip malls.
    pub strip_malls_rebuilt_total: u32,
    /// [r23-backlots] Landlocked plots neighbours bought and used, by use
    /// (`BackUse::ALL` order), and the jobs the extensions added.
    pub back_lots_by_use: [u32; 4],
    pub back_lot_jobs_total: u32,
    /// [r26-backlots] Back plots taken, by use in `BackUse::ALL` order (all
    /// nine), homes and beds added, sales between neighbours, plots the
    /// city took back from an owner gone under, and what the city sold
    /// backland for.
    pub back_uses_total: Vec<u32>,
    pub back_homes_total: u32,
    pub back_beds_total: u32,
    pub back_resales_total: u32,
    pub back_returned_total: u32,
    pub back_land_to_city_total: f64,
    /// [r25-tall] Redevelopment pressure (`world/estate/redevelop.rs`):
    /// offers accepted, sales closed (the building came down), offers that
    /// fell through, and offers not made because the tenants would have
    /// had nowhere to go.
    pub redev_offers_total: u32,
    pub redev_sales_total: u32,
    pub redev_lapsed_total: u32,
    pub redev_held_total: u32,
    /// [r25-tall] Densifying developers' deals that waited on a notice:
    /// made, closed (the buildings came down) and off (the notice lapsed or
    /// the sums stopped working).
    #[serde(default)]
    pub densify_deals_total: u32,
    #[serde(default)]
    pub densify_deals_closed_total: u32,
    #[serde(default)]
    pub densify_deals_off_total: u32,
    /// [r25-dense] Rebuilds of homes called off because no tier would
    /// keep as many homes as stood (no net loss, Harvey's answer 3).
    #[serde(default)]
    pub held_for_homes_total: u32,
    /// [r42-density] Podium towers started (`World::raise_podium`).
    #[serde(default)]
    pub podium_towers_total: u32,
    /// [r25-dense] Flats split (a building one step further) and joined
    /// again; rooftop storeys added; the Stacks of the Walled Quarter and
    /// the Shantytown grown into denser blocks.
    #[serde(default)]
    pub splits_total: u32,
    #[serde(default)]
    pub unsplits_total: u32,
    #[serde(default)]
    pub rooftops_total: u32,
    #[serde(default)]
    pub stacks_grown_total: u32,
    /// [r25-dense] Tower sites with a holdout left standing, holdouts sold
    /// in the end, and plots bought for air rights.
    #[serde(default)]
    pub holdouts_total: u32,
    #[serde(default)]
    pub holdouts_sold_total: u32,
    #[serde(default)]
    pub air_rights_plots_total: u32,
    /// [r25-dense] Dollars paid: holdouts' premiums over the asking price,
    /// and air rights, each from the tower's developer to the owners.
    #[serde(default)]
    pub holdout_premiums_paid: f64,
    /// [r25-dense fix pass] Cheap businesses on high-tier land rebuilt at
    /// the land's tier on their third day there (`daily_update`, as main).
    #[serde(default)]
    pub business_rebuilds_total: u32,
    /// [r25-dense] Homes built of real boxes within a tower's shadow
    /// reclad as walk-ups (`World::reface_by_towers`).
    #[serde(default)]
    pub box_homes_reclad_total: u32,
    #[serde(default)]
    pub air_rights_paid: f64,
}

// ── the pressure grid ────────────────────────────────────────────────────────

/// People present plus people moving through, per 64 m cell, as a running
/// average of hourly samples; and how well each cell moves people.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pressure {
    pub half: f32,
    pub n: usize,
    pub value: Vec<f32>,
    /// Share of cars standing in traffic, averaged like `value`.
    pub congestion: Vec<f32>,
    /// How well the cell moves people, `0.5..1.5`: transit near, traffic
    /// flowing. Recomputed daily.
    pub mobility: Vec<f32>,
    pub samples: u32,
    /// [pt-growth] People out on foot per cell, smoothed over days
    /// (`FOOT_ALPHA_UP` / `FOOT_ALPHA_DOWN`). Empty in old saves until the
    /// next hourly sample.
    #[serde(default)]
    pub foot: Vec<f32>,
    /// Apply the caps however small the town (tests); otherwise they
    /// wait for `PRESSURE_MIN_POP` people.
    #[serde(default)]
    pub always: bool,
    /// [r25-dense] Who lives on each cell, counted once a day
    /// (`World::daily_density`): see [`BlockCell`]. People living here,
    /// not people passing (Harvey's answer 2: footfall still sets height,
    /// `value` and `foot`). Empty until the first midnight (an old save).
    /// Not written while empty, so a save without it reads the same.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<BlockCell>,
}

/// [r25-dense] One cell's homes and the people in them, as counted at
/// midnight: residents, homes, room (people the homes are meant for: 3 /
/// 4 / 5 a home by tier, less in split flats), low-tier homes and the
/// households in them. Saturating counts.
pub type BlockCell = [u16; 5];
pub const BLOCK_RESIDENTS: usize = 0;
pub const BLOCK_HOMES: usize = 1;
pub const BLOCK_ROOM: usize = 2;
pub const BLOCK_LOW_HOMES: usize = 3;
pub const BLOCK_LOW_TAKEN: usize = 4;

/// [r25-dense] A cell's area in hectares (64 m x 64 m).
pub const CELL_HA: f32 = PRESSURE_CELL * PRESSURE_CELL / 10_000.0;
/// [r25-dense] Residents a hectare from which a block counts as dense
/// (gross, over the whole 64 m cell, streets included). Harvey's cities:
/// lived-in hectares average 75-320; Low blocks of 17-20 floors reach
/// 400-600; Mong Kok was about 1,300.
pub const DENSE_PER_HA: f32 = 250.0;
/// [r25-dense] ... and from which it counts as low density (where the
/// Stacks, shacks and huts may stand).
pub const LOW_DENSITY_PER_HA: f32 = 120.0;
/// [r25-dense] A cell is mostly cheap homes from this share of Low homes.
pub const POOR_LOW_SHARE: f32 = 0.6;
/// [r25-dense] ... and its cheap homes full from this share taken.
pub const FULL_SHARE: f32 = 0.9;

/// [r25-dense] How a block is lived in (`Pressure::block_at`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlockDensity {
    /// Residents a hectare (gross, over the 64 m cell).
    pub per_ha: f32,
    /// Residents over the room their homes are meant for (1: as meant).
    pub crowding: f32,
    /// Share of the homes that are Low tier.
    pub low_share: f32,
    /// Share of the Low homes with a household in.
    pub low_full: f32,
    pub residents: u32,
    pub homes: u32,
    pub low_homes: u32,
}

impl BlockDensity {
    pub fn from_cell(c: &BlockCell) -> Self {
        let r = c[BLOCK_RESIDENTS] as f32;
        let homes = c[BLOCK_HOMES] as f32;
        let low = c[BLOCK_LOW_HOMES] as f32;
        Self {
            per_ha: r / CELL_HA,
            crowding: if c[BLOCK_ROOM] > 0 { r / c[BLOCK_ROOM] as f32 } else { 0.0 },
            low_share: if homes > 0.0 { low / homes } else { 0.0 },
            low_full: if low > 0.0 { c[BLOCK_LOW_TAKEN] as f32 / low } else { 0.0 },
            residents: c[BLOCK_RESIDENTS] as u32,
            homes: c[BLOCK_HOMES] as u32,
            low_homes: c[BLOCK_LOW_HOMES] as u32,
        }
    }

    /// Dense (`DENSE_PER_HA`).
    pub fn dense(&self) -> bool {
        self.per_ha >= DENSE_PER_HA
    }

    /// Dense, mostly cheap homes, and those full: the Sham Shui Po case
    /// (Harvey's answer 3: it stays cheap, and gets denser).
    pub fn dense_poor_full(&self) -> bool {
        self.dense() && self.low_share >= POOR_LOW_SHARE && self.low_full >= FULL_SHARE
    }

    /// Low density: the only blocks the Stacks, shacks and huts go up on
    /// outside the Walled Quarter and the Shantytown (answer 5).
    pub fn low_density(&self) -> bool {
        self.per_ha < LOW_DENSITY_PER_HA
    }
}

impl Pressure {
    pub fn new(half: f32) -> Self {
        let n = ((half * 2.0) / PRESSURE_CELL).ceil().max(1.0) as usize;
        Self { half, n, value: vec![0.0; n * n], congestion: vec![0.0; n * n], mobility: vec![1.0; n * n], samples: 0, foot: vec![0.0; n * n], always: false, blocks: Vec::new() }
    }

    /// [sweep-sim] Grow the grid to `half` (an old save's smaller grid),
    /// cells kept in place when the growth is whole cells; new cells start
    /// cold. Returns whether it changed.
    pub fn grow_to(&mut self, half: f32) -> bool {
        let off = (half - self.half) / PRESSURE_CELL;
        if !self.ready() || off < 0.5 || (off - off.round()).abs() > 1e-3 {
            return false;
        }
        let off = off.round() as usize;
        let n = ((half * 2.0) / PRESSURE_CELL).ceil().max(1.0) as usize;
        let pad = crate::land_value::pad_square;
        self.value = pad(&self.value, self.n, n, off, 0.0);
        self.congestion = pad(&self.congestion, self.n, n, off, 0.0);
        self.mobility = pad(&self.mobility, self.n, n, off, 1.0);
        self.foot = pad(&self.foot, self.n, n, off, 0.0);
        // [r25-dense] Counted again at midnight.
        self.blocks.clear();
        self.half = half;
        self.n = n;
        true
    }

    pub fn ready(&self) -> bool {
        self.n > 0 && self.value.len() == self.n * self.n && self.mobility.len() == self.n * self.n && self.congestion.len() == self.n * self.n
    }

    pub fn index(&self, p: Vec2) -> Option<usize> {
        if !self.ready() || !p.is_finite() {
            return None;
        }
        let x = ((p.x + self.half) / PRESSURE_CELL).floor();
        let y = ((p.y + self.half) / PRESSURE_CELL).floor();
        if x < 0.0 || y < 0.0 || x >= self.n as f32 || y >= self.n as f32 {
            return None;
        }
        Some(y as usize * self.n + x as usize)
    }

    pub fn cell_center(&self, i: usize) -> Vec2 {
        let (x, y) = (i % self.n, i / self.n);
        Vec2::new(-self.half + (x as f32 + 0.5) * PRESSURE_CELL, -self.half + (y as f32 + 0.5) * PRESSURE_CELL)
    }

    /// Fold one hour's counts (people present, people moving, cars, cars
    /// standing) into the averages. The first sample sets them outright,
    /// so an old save is warm after one hour.
    pub fn sample(&mut self, present: &[f32], stalled_share: &[f32]) {
        if !self.ready() || present.len() != self.value.len() {
            return;
        }
        let first = self.samples == 0;
        for (v, s) in self.value.iter_mut().zip(present) {
            let a = if first { 1.0 } else if *s > *v { PRESSURE_ALPHA_UP } else { PRESSURE_ALPHA };
            *v += (s - *v) * a;
        }
        let a = if first { 1.0 } else { PRESSURE_ALPHA };
        for (v, s) in self.congestion.iter_mut().zip(stalled_share) {
            *v += (s - *v) * a;
        }
        self.samples = self.samples.saturating_add(1);
    }

    /// [pt-growth] Fold one hour's people out on foot into `foot`. An old
    /// save's empty grid starts from this sample.
    pub fn sample_foot(&mut self, on_foot: &[f32]) {
        if !self.ready() || on_foot.len() != self.value.len() {
            return;
        }
        if self.foot.len() != on_foot.len() {
            self.foot = on_foot.to_vec();
            return;
        }
        for (v, s) in self.foot.iter_mut().zip(on_foot) {
            let a = if *s > *v { FOOT_ALPHA_UP } else { FOOT_ALPHA_DOWN };
            *v += (s - *v) * a;
        }
    }

    /// A cell blended with its eight neighbours (half and half), so a
    /// block and the street beside it agree.
    fn blended(&self, grid: &[f32], p: Vec2) -> f32 {
        let Some(i) = self.index(p) else { return 0.0 };
        if grid.len() != self.n * self.n {
            return 0.0;
        }
        let (x, y) = ((i % self.n) as i64, (i / self.n) as i64);
        let mut sum = 0.0;
        let mut k = 0.0;
        for dy in -1..=1i64 {
            for dx in -1..=1i64 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= self.n as i64 || ny >= self.n as i64 {
                    continue;
                }
                sum += grid[ny as usize * self.n + nx as usize];
                k += 1.0;
            }
        }
        let ring = if k > 0.0 { sum / k } else { 0.0 };
        grid[i] * 0.5 + ring * 0.5
    }

    /// [pt-growth] People out on foot at `p`, smoothed over days.
    pub fn foot_at(&self, p: Vec2) -> f32 {
        self.blended(&self.foot, p)
    }

    /// [pt-growth] The land density score at `p`: the people present
    /// (`at`) plus the street life (`FOOT_WEIGHT` x `foot_at`). Developers
    /// build to it (`floors_at`); the Land density map layer shows it.
    pub fn density_at(&self, p: Vec2) -> f32 {
        self.at(p) + FOOT_WEIGHT * self.foot_at(p)
    }

    /// Smoothed pressure at `p`: the cell blended with its eight
    /// neighbours, so a block and the street beside it agree.
    pub fn at(&self, p: Vec2) -> f32 {
        self.blended(&self.value, p)
    }

    /// [r42-density] People living within about `r` of `p`, as counted at
    /// midnight (the blocks whose middle lies within it); 0 before the first
    /// count.
    pub fn residents_near(&self, p: Vec2, r: f32) -> f32 {
        let Some(i) = self.index(p).filter(|_| self.blocks.len() == self.n * self.n) else { return 0.0 };
        let (x, y) = ((i % self.n) as i64, (i / self.n) as i64);
        let k = (r / PRESSURE_CELL).ceil() as i64;
        let mut sum = 0u32;
        for cy in (y - k).max(0)..=(y + k).min(self.n as i64 - 1) {
            for cx in (x - k).max(0)..=(x + k).min(self.n as i64 - 1) {
                let j = cy as usize * self.n + cx as usize;
                if self.cell_center(j).distance(p) <= r {
                    sum += self.blocks[j][BLOCK_RESIDENTS] as u32;
                }
            }
        }
        sum as f32
    }

    /// [r25-dense] How the block at `p` is lived in (its cell, not
    /// blended: a block is its own); `None` before the first count.
    pub fn block_at(&self, p: Vec2) -> Option<BlockDensity> {
        let i = self.index(p)?;
        self.blocks.get(i).map(BlockDensity::from_cell)
    }

    pub fn mobility_at(&self, p: Vec2) -> f32 {
        self.index(p).map_or(1.0, |i| self.mobility[i])
    }

    /// Floors the pressure at `p` justifies: two in a quiet place, one
    /// more per `PRESSURE_PER_FLOOR` over `PRESSURE_FLOOR0`, scaled by how
    /// well the city moves people there.
    pub fn floors_at(&self, p: Vec2) -> u8 {
        if self.samples == 0 {
            // Not measured yet (an old save, the first hour): no opinion.
            return PRESSURE_MAX_FLOORS;
        }
        // [pt-growth] The land density: people present and street life.
        let over = (self.density_at(p) - PRESSURE_FLOOR0).max(0.0);
        let floors = 2.0 + over / PRESSURE_PER_FLOOR * self.mobility_at(p);
        floors.clamp(2.0, PRESSURE_MAX_FLOORS as f32) as u8
    }
}

// ── the market ───────────────────────────────────────────────────────────────

/// Everything the land market keeps (`World::estate`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EstateMarket {
    pub pressure: Pressure,
    pub owners: SlotMap<OwnerId, Owner>,
    pub elites: Vec<Elite>,
    pub nimby: Vec<Nimby>,
    pub convoys: Vec<Convoy>,
    /// Plots bought and waiting to be cleared, by the building that will
    /// span them.
    pub reserved: BTreeMap<LotId, BuildingId>,
    pub stats: EstateStats,
    /// [relocate] Businesses that lost their building to a buyout and are
    /// looking for a new place (`World::relocate_waiting`).
    pub moving: Vec<Moving>,
    /// [r23-backlots] Landlocked plots a neighbour bought and uses without
    /// rebuilding (a works hall, a yard, a terrace, a garden), by plot.
    #[serde(default)]
    pub backlots: BTreeMap<LotId, BackLot>,
    /// [r25-keep] (PT30-13) Lots whose building stands on ground since
    /// zoned for another use: the lot keeps its outline and its building's
    /// use while the building stands, and takes the new zone when it is
    /// gone (`World::settle_rezoned_lots`). Made again by every rebuild.
    #[serde(default)]
    pub rezoned: BTreeMap<LotId, Rezoned>,
    /// [r25-tall] The land market's redevelopment pressure has run in this
    /// city (false in a save from before it: its standing notices, given
    /// under the old three-day rule, are withdrawn on the first midnight).
    #[serde(default)]
    pub redev_market: bool,
    /// [r25-tall] Densifying developers' deals waiting on the tenants'
    /// notice, by the building they are rebuilding (`World::densify`):
    /// closed by the same developer when the notice is up, off if it
    /// lapses. Each counts against the day's few on the day it is made.
    #[serde(default)]
    pub deals: BTreeMap<BuildingId, DensifyDeal>,
    /// [r25-dense] `World::short_of_cheap_homes` worked out once a tick
    /// (it counts every household and building): the tick and the answer.
    /// Not saved: worked out again on the first call after a load.
    #[serde(skip)]
    pub short_cheap_memo: Option<(u64, bool)>,
    /// [r25-dense] (Harvey's answer 6) Blocks that would not sell to a
    /// tower's site: the tower rose round them. Each sells in the end, at
    /// a premium, on its `sell_day` ("the money eventually wins").
    #[serde(default)]
    pub holdouts: BTreeMap<BuildingId, Holdout>,
    /// [r42-density] Empty home plots on land for towers that a builder came
    /// for and left to wait for one, and the day of the first
    /// (`World::waits_for_tower`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tower_waits: BTreeMap<LotId, u64>,
    /// [r46-estates] Housing estates: one developer, one design, many
    /// buildings (`crate::housing`, `World::daily_housing`), and what became
    /// of them all.
    #[serde(default, skip_serializing_if = "SlotMap::is_empty")]
    pub housing: SlotMap<crate::housing::HousingId, crate::housing::HousingEstate>,
    #[serde(default, skip_serializing_if = "crate::housing::HousingLog::is_empty")]
    pub housing_log: crate::housing::HousingLog,
}

/// [r25-dense] A block that would not sell to a tower's site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holdout {
    /// The tower built round it.
    pub tower: BuildingId,
    /// The day it refused, and the day it sells.
    pub day: u64,
    pub sell_day: u64,
}

/// [r25-tall] A densifying developer's deal on `World::densify`'s anchor
/// building: agreed on `day`, the households given notice; `lots` the
/// neighbours' plots an assembly takes with it (empty: a rebuild of the
/// one building).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DensifyDeal {
    pub day: u64,
    #[serde(default)]
    pub lots: Vec<LotId>,
}

/// [r25-keep] (PT30-13) A standing building on ground the plan has since
/// zoned for another use: non-conforming. It stays, on its lot as it is,
/// until it goes by itself (sold to a developer, abandoned, burned down,
/// bought out); the lot then takes the new zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rezoned {
    /// What the ground is zoned for now.
    pub to: LandUse,
    /// The game day the zoning changed under it (as shown: the first is 1).
    pub day: u64,
}

/// [r23-backlots] What a neighbour does with the landlocked plot it bought.
/// [r26-backlots] Each building grows in its own way (Harvey 2026-12-02):
/// a house a fenced back yard (a playground or a pool) or, a richer one, a
/// granny flat in its own style; a store its own car park; a hotel or a
/// block of flats a second block in its style, joined to the first.
/// Appended, so saved uses keep their names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BackUse {
    /// A one- or two-storey wing over the plot: more room, more jobs.
    Extension,
    /// Open storage and a loading yard (works, shops, yard trades).
    Yard,
    /// Tables outside: a beer garden or a terrace (places to eat or go
    /// out, hotels).
    Terrace,
    /// A garden: the residents' courtyard, an office's lawn.
    Garden,
    /// [r26-backlots] A house's back yard: a white fence round a lawn and
    /// a children's playground.
    Playground,
    /// [r26-backlots] A house's back yard with a swimming pool.
    Pool,
    /// [r26-backlots] A granny flat (an accessory dwelling unit) in the
    /// house's own style: one more home.
    Adu,
    /// [r26-backlots] A store's own car park: paved bays for its customers
    /// (`Building::back_spaces`).
    CarPark,
    /// [r26-backlots] A hotel's or a block of flats' second building in its
    /// own style, joined by a link block (a skybridge when both are tall):
    /// more homes or rooms (`Building::back_homes`, `back_beds`).
    Annex,
}

impl BackUse {
    pub const ALL: [BackUse; 9] = [BackUse::Extension, BackUse::Yard, BackUse::Terrace, BackUse::Garden, BackUse::Playground, BackUse::Pool, BackUse::Adu, BackUse::CarPark, BackUse::Annex];

    pub fn label(self) -> &'static str {
        match self {
            BackUse::Extension => "extension",
            BackUse::Yard => "yard",
            BackUse::Terrace => "terrace",
            BackUse::Garden => "garden",
            BackUse::Playground => "back yard with a playground",
            BackUse::Pool => "back yard with a pool",
            BackUse::Adu => "granny flat",
            BackUse::CarPark => "car park",
            BackUse::Annex => "second block",
        }
    }

    /// [r26-backlots] A building stands on the plot (a wing, a granny flat,
    /// a second block): the land is not sold on while it stands.
    pub fn builds(self) -> bool {
        matches!(self, BackUse::Extension | BackUse::Adu | BackUse::Annex)
    }

    /// [r26-backlots] Its index in [`BackUse::ALL`].
    pub fn index(self) -> usize {
        BackUse::ALL.iter().position(|u| *u == self).unwrap_or(0)
    }
}

/// [r23-backlots] The wing a neighbour can put on back plot `poly` (its
/// own plot's centre at `toward`): the biggest of a few rectangles,
/// shrinking about the plot's middle, its long side across the way to the
/// owner, that sits inside the plot 0.5 m from its edge (a notched or
/// triangular plot fits a long thin one). Its centre, half sizes (across,
/// along the way to the owner) and yaw; None: no wing fits, the plot is a
/// yard. The sim decides a wing (and its jobs) by this and the renderer
/// draws by it, so the two agree.
pub fn back_wing_rect(poly: &[Vec2], toward: Vec2) -> Option<(Vec2, Vec2, f32)> {
    if poly.len() < 3 {
        return None;
    }
    let mut poly = poly.to_vec();
    if polygon_area(&poly) < 0.0 {
        poly.reverse();
    }
    let c0 = crate::zoning::inner_center(&poly);
    let to_owner = (toward - c0).normalize_or(Vec2::Y);
    let across = to_owner.perp();
    let inside = |p: Vec2, m: f32| {
        crate::geom::point_in_polygon(p, &poly)
            && (0..poly.len()).all(|i| {
                let (_, q) = crate::geom::project_on_segment(p, poly[i], poly[(i + 1) % poly.len()]);
                p.distance(q) >= m
            })
    };
    let (mut u0, mut u1, mut v0, mut v1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for p in &poly {
        let d = *p - c0;
        u0 = u0.min(d.dot(across));
        u1 = u1.max(d.dot(across));
        v0 = v0.min(d.dot(to_owner));
        v1 = v1.max(d.dot(to_owner));
    }
    let mid = c0 + across * ((u0 + u1) * 0.5) + to_owner * ((v0 + v1) * 0.5);
    let full = Vec2::new((u1 - u0) * 0.5 - 0.8, (v1 - v0) * 0.5 - 0.8);
    let pts = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)];
    let mut best: Option<(f32, Vec2, Vec2)> = None;
    let steps = [1.0f32, 0.85, 0.7, 0.55, 0.45, 0.35, 0.25];
    for t in [0.0f32, 0.5, 1.0] {
        let c = mid.lerp(c0, t);
        for kx in steps {
            for ky in steps {
                let half = Vec2::new(full.x * kx, full.y * ky);
                if half.x < 2.0 || half.y < 2.0 || best.is_some_and(|(a, _, _)| half.x * half.y <= a) {
                    continue;
                }
                if pts.iter().all(|(a, b)| inside(c + across * (half.x * a) + to_owner * (half.y * b), 0.5)) {
                    best = Some((half.x * half.y, c, half));
                }
            }
        }
    }
    best.map(|(_, c, half)| (c, half, across.y.atan2(across.x)))
}

/// [r23-backlots] A landlocked plot in a neighbour's use.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BackLot {
    /// The building whose plot it touches and that bought it.
    pub by: BuildingId,
    pub use_: BackUse,
    pub since_day: u64,
    /// Jobs the use adds to the building (an extension's).
    #[serde(default)]
    pub jobs: u16,
    /// [r26-backlots] Homes it adds (a granny flat's one, a second block's),
    /// hotel beds (a hotel's second block), car park spaces (a store's
    /// car park), and the storeys of what it built.
    #[serde(default)]
    pub homes: u16,
    #[serde(default)]
    pub beds: u16,
    #[serde(default)]
    pub spaces: u16,
    #[serde(default)]
    pub floors: u8,
    /// [r26-backlots] What it paid for the land (from the city, or from
    /// the neighbour that held it before), and from whom.
    #[serde(default)]
    pub paid: f32,
    #[serde(default)]
    pub from_city: bool,
}

/// [relocate] A business bought out of its building (road works, a city
/// building, a developer's rebuild, a neighbour's expansion), packed up
/// with its cash, books and owner, looking for a vacant lot of its land
/// use nearby. Kept a couple of days; if nothing turns up it is gone.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Moving {
    pub business: crate::market::Business,
    /// The building's name, kept for the new one.
    pub name: String,
    pub land_use: crate::zoning::LandUse,
    /// Where it stood and how much ground it had.
    pub from: Vec2,
    pub area: f32,
    pub jobs: u16,
    /// Its owner record (not a developer's), to hand the new building to.
    pub owner: Option<OwnerId>,
    /// Its staff, hired back when the new place opens.
    pub staff: Vec<CitizenId>,
    /// "road works", "a developer's rebuild", ...
    pub why: String,
    /// Where it stood, in words, taken when it packed up ("next to Lucky
    /// Bodega"), while the old neighbours still stood.
    #[serde(default)]
    pub from_words: String,
    pub since_tick: u64,
}

impl EstateMarket {
    /// [r33-fixes] (r32 review (i)) After a re-cut, each densifying deal's
    /// neighbour plots follow `same` (the same lot: kept, or the new key of
    /// the lot its building was carried onto); a plot cut away drops out.
    /// Before, a carried neighbour's old key found nothing, so the deal lost
    /// it and never withdrew its eviction notice when called off.
    pub fn remap_deal_lots(&mut self, same: impl Fn(crate::zoning::LotId) -> Option<crate::zoning::LotId>) {
        for d in self.deals.values_mut() {
            d.lots = d.lots.iter().filter_map(|l| same(*l)).collect();
        }
    }

    pub fn elite_of(&self, c: CitizenId) -> Option<&Elite> {
        self.elites.iter().find(|e| e.citizen == c)
    }

    pub fn is_elite(&self, c: CitizenId) -> bool {
        self.elite_of(c).is_some()
    }

    pub fn in_nimby(&self, p: Vec2) -> bool {
        self.nimby.iter().any(|n| p.distance(n.center) < n.radius)
    }
}

/// The social class of a citizen: the three income classes, plus the
/// super-elite on top. Income-class counts and the Gini are untouched: a
/// billionaire is counted as High there and adds their income to the Gini.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Class {
    Low,
    Middle,
    High,
    Elite,
}

impl Class {
    pub fn label(self) -> &'static str {
        match self {
            Class::Low => "low income",
            Class::Middle => "middle class",
            Class::High => "high income",
            Class::Elite => "super-elite",
        }
    }
}

// ── geometry ─────────────────────────────────────────────────────────────────

/// Do two plots share an edge (not just a corner)? At least 3 m of
/// common outline (`geom::shared_boundary`).
pub fn lots_touch(a: &Lot, b: &Lot) -> bool {
    a.polygon.len() >= 3 && b.polygon.len() >= 3 && crate::geom::shared_boundary(&a.polygon, &b.polygon) >= 3.0
}

/// Convex hull, counter-clockwise (Andrew's monotone chain).
pub use crate::geom::convex_hull;

/// One plot standing for several: the convex hull of their outlines,
/// framed along the primary plot's frontage and entered by its front edge.
/// `None` when the plots do not make one compact block (the hull is more
/// than `MERGE_HULL_SLACK` times their area).
pub fn merged_lot(primary: &Lot, others: &[&Lot]) -> Option<Lot> {
    merged_lot_within(primary, others, MERGE_HULL_SLACK)
}

/// `merged_lot` with the compactness test at `slack` (a tower's site may
/// be a little less compact: `towers::TOWER_HULL_SLACK`).
pub fn merged_lot_within(primary: &Lot, others: &[&Lot], slack: f32) -> Option<Lot> {
    if others.is_empty() {
        return Some(primary.clone());
    }
    let all: Vec<Vec2> = primary.polygon.iter().chain(others.iter().flat_map(|l| l.polygon.iter())).copied().collect();
    let hull = convex_hull(&all);
    if hull.len() < 3 {
        return None;
    }
    let area: f32 = primary.area() + others.iter().map(|l| l.area()).sum::<f32>();
    let hull_area = polygon_area(&hull).abs();
    if hull_area > area * slack {
        return None;
    }
    let along = (primary.corners[1] - primary.corners[0]).normalize_or_zero();
    if along == Vec2::ZERO {
        return None;
    }
    let inward = Vec2::new(-along.y, along.x);
    let o = primary.corners[0];
    let (mut u0, mut u1, mut v0, mut v1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for p in &hull {
        let d = *p - o;
        let (u, v) = (d.dot(along), d.dot(inward));
        u0 = u0.min(u);
        u1 = u1.max(u);
        v0 = v0.min(v);
        v1 = v1.max(v);
    }
    let at = |u: f32, v: f32| o + along * u + inward * v;
    let corners = [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)];
    let center = crate::geom::polygon_centroid(&hull);
    let mut lot = primary.clone();
    lot.polygon = hull;
    lot.corners = corners;
    lot.center = center;
    lot.landlocked = false;
    Some(lot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escorts_scale_with_net_worth() {
        assert_eq!(Elite::escorts_for(1.0e9), 2);
        assert!(Elite::escorts_for(8.0e9) >= 3);
        assert_eq!(Elite::escorts_for(40.0e9), 5);
        assert_eq!(Elite::escorts_for(400.0e9), 5);
    }

    #[test]
    fn hull_of_two_squares_is_their_rectangle() {
        let pts = [Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0), Vec2::new(0.0, 10.0), Vec2::new(20.0, 0.0), Vec2::new(20.0, 10.0), Vec2::new(5.0, 5.0)];
        let h = convex_hull(&pts);
        assert_eq!(h.len(), 4, "{h:?}");
        assert!((polygon_area(&h) - 200.0).abs() < 1e-3, "counter-clockwise, 200 m²");
    }

    #[test]
    fn a_cold_grid_has_no_opinion_and_warms_in_one_sample() {
        let mut p = Pressure::new(300.0);
        let busy = Vec2::new(10.0, 10.0);
        assert_eq!(p.floors_at(busy), PRESSURE_MAX_FLOORS);
        let mut present = vec![0.0; p.n * p.n];
        let i = p.index(busy).unwrap();
        present[i] = 60.0;
        let zeros = vec![0.0; p.n * p.n];
        p.sample(&present, &zeros);
        assert!(p.floors_at(busy) > 6, "busy cell justifies height: {}", p.floors_at(busy));
        assert_eq!(p.floors_at(Vec2::new(-250.0, -250.0)), 2, "a quiet corner stays low");
    }
}
