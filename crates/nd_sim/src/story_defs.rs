//! [r25-stories] **The one place that defines each district story** (Harvey
//! 2026-12-01: "make sure the district definition is in one place so its
//! easy to work with"). One [`StoryDef`] per [`Story`] in [`STORIES`]: its
//! name and pitch, the looks and building styles it builds in, its height
//! limit and Historic freeze, its starting policies (air rights among
//! them), its street kit, its night palette, its skyline (three supertall
//! designs of its own, or a big landmark where a height limit stops
//! towers) and the gameplay factors the sim reads. The rest of the code
//! reads this table instead of matching on the story.
//!
//! Where each field is used:
//! - looks, industry, Historic, height limit, policies: `District::apply_story`
//!   (`districts.rs`), the District tool and the remote API (`stories.rs`
//!   `Story::preset`, `Story::sets`);
//! - `styles`: the story's own menus over its looks' (`nd_procgen`
//!   `buildings/district.rs` `story_styles`, by style name, resolved once);
//!   the looks' own menus stay with each look's style file;
//! - `street_kit`: `nd_procgen` `street/kit.rs` (how its streets are drawn);
//! - `night`: `nd_procgen` `buildings/adjacency.rs` (`night_story`) and
//!   `buildings/mod.rs` (the sign, window and awning colours);
//! - `skyline`: the league towers' designs (`towers.rs` `TowerDesign`) or the
//!   district's landmark;
//! - `factors`: malls (`world/malls.rs`), the leisure lean
//!   (`world/commercial.rs`), the Stacks and self-built homes
//!   (`world/estate/density.rs`), old saves' dials (`Story::matching`),
//!   [r25-empireind] the industry policy (`world/districts.rs`
//!   `World::trade_allowed`, read by every path that opens or keeps a works).
//! - `policies`: [r29-cycling] also whether cyclists may turn right (or go
//!   straight on at the top of a T) at a red, giving way (`world/riders.rs`
//!   `World::red_give_way`); every story allows it, as most of Europe signs
//!   it; a district can take Montreal's rule (`no_bike_turn_on_red`).
//!
//! Each story's design doc is `docs/districts/<key>.md`; its "Facts" block is
//! written from this table and kept in step by the doc guard
//! (`nd_procgen` `story_docs_match_the_table`; `ND_BLESS_DOCS=1` rewrites it).

use crate::buildings::Tier;
use crate::districts::{CommercialSpec, ResidentialSpec};
use crate::industry::IndustryKind;
use crate::stories::{Policies, Story};
use crate::towers::TowerDesign;
use crate::zoning::LandUse;

/// One story, everything about it.
#[derive(Clone, Copy, Debug)]
pub struct StoryDef {
    pub story: Story,
    /// Saved and API key ("eco_village").
    pub key: &'static str,
    /// The name shown everywhere ("Eco Village").
    pub name: &'static str,
    /// The short backstory shown in the picker and on the New Game screen.
    pub pitch: &'static str,
    /// The name of the story's architecture ("Solarpunk Green").
    pub look_name: &'static str,
    /// The homes' look (`None`: homes as anywhere).
    pub residential: Option<ResidentialSpec>,
    /// The shops' look (`None`: shops as anywhere).
    pub commercial: Option<CommercialSpec>,
    /// The industry sub-zone its industrial land takes.
    pub industry: Option<IndustryKind>,
    /// The Historic freeze (no upgrades, no redevelopment).
    pub historic: bool,
    /// Nothing new rises over this (m).
    pub height_limit: Option<f32>,
    /// Its policies to start with (the player fine-tunes them).
    pub policies: Policies,
    /// The story's own style menus over its looks' (most stories have
    /// none: their looks' menus are theirs alone).
    pub styles: &'static [StoryMenu],
    /// How its streets are dressed (`None`: the plain street).
    pub street_kit: Option<StreetKit>,
    /// Its own light after dark.
    pub night: NightPalette,
    /// [r25-stories] Its skyline: three supertall designs of its own (no
    /// height limit), or one big landmark (a height limit stops towers).
    pub skyline: Skyline,
    /// The gameplay factors the sim reads.
    pub factors: Factors,
    /// Building-type dials the story had before it got its own look, so a
    /// district saved then still finds its story (`Story::fitted_before`).
    pub old_dials: &'static [OldDials],
}

/// [r25-stories] A story's skyline (Harvey 2026-12-02: "every district type
/// gets its own special buildings, if it has a height limit it can be
/// something else that is big, otherwise each district can have 3 supertall
/// building styles with no overlaps").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skyline {
    /// Its league towers rise in one of these three designs, shared with no
    /// other story (`TowerDesign::for_story`; drawn in `nd_procgen`
    /// buildings/supertall.rs and supertall_more.rs).
    Supertalls([TowerDesign; 3]),
    /// Its biggest shop or hall is drawn as this landmark style (`style` as
    /// `nd_procgen`'s `Style` variant; `World::story_landmark`).
    Landmark { style: &'static str, label: &'static str },
}

/// A story's own menu for a land use (and a tier, or every tier): style
/// names as `nd_procgen`'s `Style` variants, with weights. The first row
/// that fits is taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StoryMenu {
    pub land_use: LandUse,
    pub tier: Option<Tier>,
    pub styles: &'static [(&'static str, f32)],
}

/// Building-type dials an older save may hold for a story.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OldDials {
    pub residential: Option<ResidentialSpec>,
    pub commercial: Option<CommercialSpec>,
    pub industry: Option<IndustryKind>,
}

/// The light a story has of its own after dark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NightPalette {
    /// Its windows keep the look's own colours (not the room-by-room lamps
    /// of `RoomLight`): the stories with a light of their own.
    pub own_light: bool,
    /// Sign colours over whatever look a building was built in (linear,
    /// over 1 to glow); LEDs take them a tenth brighter.
    pub signs: Option<&'static [[f32; 3]]>,
    /// Lit window colours over the look's.
    pub windows: Option<&'static [[f32; 3]]>,
    /// Awning colours over the look's.
    pub awnings: Option<&'static [[f32; 3]]>,
}

impl NightPalette {
    pub const PLAIN: NightPalette = NightPalette { own_light: false, signs: None, windows: None, awnings: None };
    pub const OWN: NightPalette = NightPalette { own_light: true, signs: None, windows: None, awnings: None };

    /// Whether it re-tints signs, windows or awnings.
    pub fn tints(&self) -> bool {
        self.signs.is_some() || self.windows.is_some() || self.awnings.is_some()
    }
}

/// What a story changes in the sim beyond its looks and policies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Factors {
    /// How readily strip malls and malls go up (1: as with no story).
    pub mall_bias: f32,
    /// A nightlife story: commercial land on auto leans to the leisure
    /// sub-zone.
    pub nightlife: bool,
    /// Cheap self-built homes stand here on dense blocks (the Stacks and
    /// the shacks may stay, whatever the land: `world/estate/density.rs`).
    pub self_built: bool,
    /// [r25-empireind] Which industry may go up here ([`IndustryPolicy`]):
    /// every story that had industry keeps it all; the Empire District takes
    /// New York's light industry only (`World::trade_allowed`).
    pub industry: IndustryPolicy,
    /// [r34-trees] The share of its wild trees a development keeps outside
    /// its footprint, yard and drive (`World::keep_trees_share`); `None`
    /// keeps by land use and density. Eco Village and Quiet Acres build in
    /// the woods.
    pub keep_trees: Option<f32>,
}

/// [r25-empireind] What industry a story lets go up (Harvey 2026-12-02,
/// "Ya let's do that": New York's real industrial areas today). Read
/// through `World::trade_allowed` by every path that opens, moves, grows,
/// retools or rebuilds a works. (A "None" policy was dropped: no story
/// needs it.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndustryPolicy {
    /// Every kind of industry, as anywhere in the city.
    All,
    /// New York's modern mix only ([`IndustryPolicy::light_trade`]):
    /// warehouses and last-mile depots, food processing and drinks, small
    /// makers and fabs, clean tech, waste transfer, concrete and builders'
    /// supply, auto repair; no refineries, wells, mines, smelters, feedlots,
    /// open fields or big mills.
    Light,
}

impl IndustryPolicy {
    /// May a business of `kind` open (or stand as a works) here? Trades
    /// that are not industry (shops, the mechanic, the builders' merchant,
    /// the scrap yard, parking, taxis) are always allowed.
    pub fn allows(self, kind: crate::market::BusinessKind) -> bool {
        match self {
            IndustryPolicy::All => true,
            IndustryPolicy::Light => kind.industry().is_none() || Self::light_trade(kind),
        }
    }

    /// May any business of this industry kind open here?
    pub fn allows_kind(self, kind: IndustryKind) -> bool {
        kind.businesses().iter().any(|b| self.allows(*b))
    }

    /// [r25-empireind] The light industry kinds (the call for every
    /// industry business, listed in `docs/districts/empire_district.md`).
    pub fn light_trade(kind: crate::market::BusinessKind) -> bool {
        use crate::market::BusinessKind as B;
        match kind {
            // Food processing and drinks (Hunts Point, Brooklyn's
            // breweries), rooftop and indoor farms (a vertical farm is the
            // game's greenhouse farm), a flour mill as a food plant.
            B::VertFarm | B::ProteinVat | B::Mill | B::Brewery | B::Distillery | B::Bottler => true,
            // Small makers and fabs (Brooklyn Navy Yard, Industry City),
            // garment makers.
            B::Fab | B::GarmentWorkshop => true,
            // Warehouses, last-mile depots, truck yards, tow yards, waste
            // transfer (Red Hook, Sunset Park, the Bronx).
            B::ContainerYard | B::FleetLot | B::TowYard | B::TrashCompany => true,
            // The fish market and fish plants on the water.
            B::Fishery | B::FishPlant | B::FishGutting | B::FishStickFactory => true,
            // Clean tech: electronics assembly, drug makers.
            B::Assembly | B::DrugMaker => true,
            // Concrete: the ready-mix plants of the waterfront.
            B::BatchingPlant => true,
            // Heavy: fields and livestock, wells, refineries and chemical
            // works, big mills, quarries and cement kilns, mines, smelters,
            // feedlots.
            B::GrainFarm | B::Dairy | B::CowFarm | B::ChickenFarm | B::Slaughterhouse | B::OilWell | B::Refinery | B::ChemicalWorks | B::SawMill | B::TextileMill | B::StripMine | B::Quarry | B::CementWorks | B::Smelter | B::Feedlot => false,
            // Not industry at all.
            _ => kind.industry().is_none(),
        }
    }

    /// In words, for the story card, the District panel and the docs.
    pub fn label(self) -> &'static str {
        match self {
            IndustryPolicy::All => "all industry",
            IndustryPolicy::Light => "light industry only: warehouses, food, makers, studios; no heavy industry",
        }
    }
}

// ── street kits ─────────────────────────────────────────────────────────────
// [r25-walled] How a story dresses its streets (looks only). Drawn by
// `nd_procgen` `street/kit.rs`, which says which street takes which kit.

/// A street lamp's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LampModel {
    /// A concrete pole with a cobra head out over the road (sodium).
    Cobra,
    /// A steel pipe on a short bracket with a bare fluorescent tube.
    Tube,
    /// A black post with a crossbar, two warm globes and a banner.
    Lanterns,
}

/// How a kit lights its street.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampKit {
    /// The models used, by weight (picked per lamp by a hash of its place).
    pub models: &'static [(LampModel, f32)],
    /// Light colour (linear) per model, in `models` order.
    pub rgb: &'static [[f32; 3]],
    /// Brightness against a plain street lamp (1).
    pub brightness: f32,
    /// Metres between lamps along the street (lamps alternate sides),
    /// low and high: each gap is picked between them.
    pub spacing: (f32, f32),
    /// Share of lamps that are dead (a post, no light).
    pub dead: f32,
    /// Share of lamps that flicker.
    pub flicker: f32,
    /// Both sides at each stop (a lit strip) instead of alternating.
    pub paired: bool,
}

/// Overhead wires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wires {
    None,
    /// Festoons of bulbs and banners strung across the street.
    Festoons,
    /// Poles both sides, cables along and across, service drops to the
    /// facades, transformers and junction boxes: a tangle.
    Tangle,
}

/// What stands on the pavement besides the plain furniture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clutter {
    None,
    /// Rubbish bags, crates, stacked stools, gas bottles, hand carts and
    /// water pipes along the walls.
    Alley,
    /// Lit sign boards, vending machines, bollards with lit tops, planters.
    Strip,
    /// [r25-stories] New York's: fire hydrants, newspaper boxes, rubbish
    /// bags at the kerb, an orange-and-white steam stack over a manhole,
    /// yellow cabs pulled in at the kerb.
    Grid,
}

/// The gate a kit raises over a street where it enters the district.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// Rough concrete piers and a steel lintel hung with hand-painted boards.
    Walled,
    /// A tall lit arch with the district's name.
    Neon,
}

/// A story's street kit (looks only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreetKit {
    pub story: Story,
    /// Multipliers on the palette's asphalt, paving and kerb colours.
    pub asphalt: [f32; 3],
    pub paving: [f32; 3],
    pub kerb: [f32; 3],
    /// Worn surfaces (cracks, patches, grit) whatever the land value.
    pub worn: bool,
    /// Kerb grime at least this (0..1).
    pub grime: f32,
    /// Road paint brightness (1: fresh).
    pub markings: f32,
    /// Puddles per 100 m of street.
    pub puddles: f32,
    pub lamp: LampKit,
    pub wires: Wires,
    pub clutter: Clutter,
    pub gate: Option<Gate>,
    /// Street trees as on a plain street of that land value.
    pub trees: bool,
    /// The plain street's wooden poles on a cheap street.
    pub plain_poles: bool,
}

/// Sodium orange.
pub const SODIUM: [f32; 3] = [1.0, 0.52, 0.16];
/// Cold fluorescent, a little green.
pub const FLUORESCENT: [f32; 3] = [0.72, 0.95, 0.86];
/// Warm amber.
pub const AMBER: [f32; 3] = [1.0, 0.62, 0.28];

/// [r25-walled] The Walled Quarter: dark and scary, lots of wires. Few dim
/// lamps 25-40 m apart, a quarter dead and some flickering; dark, worn,
/// wet ground with puddles; faded paint; a tangle of cables overhead.
pub const WALLED_KIT: StreetKit = StreetKit {
    story: Story::WalledQuarter,
    asphalt: [0.55, 0.56, 0.58],
    paving: [0.52, 0.52, 0.5],
    kerb: [0.6, 0.6, 0.58],
    worn: true,
    grime: 0.85,
    markings: 0.3,
    puddles: 7.0,
    lamp: LampKit { models: &[(LampModel::Cobra, 0.55), (LampModel::Tube, 0.45)], rgb: &[SODIUM, FLUORESCENT], brightness: 0.45, spacing: (25.0, 40.0), dead: 0.25, flicker: 0.2, paired: false },
    wires: Wires::Tangle,
    clutter: Clutter::Alley,
    gate: Some(Gate::Walled),
    trees: false,
    plain_poles: false,
};

/// [r25-walled] Afterglow Mile: warm bright lamps in pairs, lit sign boards
/// and busy pavements, festoons across the strip, an arch at each end.
pub const AFTERGLOW_KIT: StreetKit = StreetKit {
    story: Story::AfterglowMile,
    asphalt: [0.62, 0.58, 0.6],
    paving: [0.95, 0.82, 0.78],
    kerb: [0.9, 0.85, 0.82],
    worn: false,
    grime: 0.0,
    markings: 1.0,
    puddles: 0.0,
    lamp: LampKit { models: &[(LampModel::Lanterns, 1.0)], rgb: &[AMBER], brightness: 1.35, spacing: (18.0, 22.0), dead: 0.0, flicker: 0.0, paired: true },
    wires: Wires::Festoons,
    clutter: Clutter::Strip,
    gate: Some(Gate::Neon),
    trees: true,
    plain_poles: false,
};

/// [r25-stories] The Empire District: cobra-head lamps on both sides of a
/// wide street, fresh paint (crosswalks and lane lines), grey paving,
/// street trees, the grid's clutter (hydrants, newspaper boxes, rubbish
/// bags, steam stacks over the manholes, yellow cabs at the kerb), no wires.
pub const EMPIRE_KIT: StreetKit = StreetKit {
    story: Story::EmpireDistrict,
    asphalt: [0.62, 0.62, 0.64],
    paving: [0.86, 0.86, 0.84],
    kerb: [0.8, 0.8, 0.78],
    worn: false,
    grime: 0.35,
    markings: 1.0,
    puddles: 1.5,
    lamp: LampKit { models: &[(LampModel::Cobra, 1.0)], rgb: &[[1.0, 0.78, 0.5]], brightness: 1.05, spacing: (24.0, 30.0), dead: 0.03, flicker: 0.02, paired: false },
    wires: Wires::None,
    clutter: Clutter::Grid,
    gate: None,
    trees: true,
    plain_poles: false,
};

// ── night palettes ──────────────────────────────────────────────────────────

/// [r25-walled] Afterglow Mile's warm signs and windows (amber, red,
/// magenta), set apart from Neo Tokyo Heights' cold blues and cyans.
const AFTERGLOW_NIGHT: NightPalette = NightPalette {
    own_light: true,
    signs: Some(&[[2.8, 1.2, 0.25], [2.8, 0.3, 0.25], [2.6, 0.4, 1.8], [2.8, 0.7, 0.8], [2.7, 2.0, 0.5]]),
    windows: Some(&[[1.45, 0.85, 0.4], [1.4, 0.55, 0.45], [1.35, 0.5, 0.95]]),
    awnings: Some(&[[0.6, 0.08, 0.1], [0.75, 0.4, 0.06], [0.5, 0.06, 0.35]]),
};

// ── the table ───────────────────────────────────────────────────────────────

const P: Policies = Policies { rent_support: 0.0, nightlife_levy: 0.0, late_hours: false, pollution_levy: 0.0, heritage_grant: 0.0, business_rate: 0.0, bed_levy: 0.0, air_rights: false, no_bike_turn_on_red: false };

const fn factors(mall_bias: f32) -> Factors {
    Factors { mall_bias, nightlife: false, self_built: false, industry: IndustryPolicy::All, keep_trees: None }
}

const fn old(residential: Option<ResidentialSpec>, commercial: Option<CommercialSpec>, industry: Option<IndustryKind>) -> OldDials {
    OldDials { residential, commercial, industry }
}

const fn menu(land_use: LandUse, tier: Option<Tier>, styles: &'static [(&'static str, f32)]) -> StoryMenu {
    StoryMenu { land_use, tier, styles }
}

use CommercialSpec as C;
use ResidentialSpec as R;

/// Every story, in [`Story::ALL`] order (a test checks it).
pub static STORIES: [StoryDef; Story::COUNT] = [
    StoryDef {
        story: Story::Capsule,
        key: "capsule",
        name: "Capsule",
        pitch: "An eccentric inventor won this land in a grant and swore to build the future on it, domes and all, after the ship that came down in the hills. Only high tech opens here; start-ups get rate relief.",
        look_name: "Capsule",
        residential: Some(R::Capsule),
        commercial: Some(C::Capsule),
        industry: None,
        historic: false,
        height_limit: None,
        policies: Policies { business_rate: -0.03, ..P },
        styles: &[],
        street_kit: None,
        night: NightPalette::OWN,
        skyline: Skyline::Supertalls([TowerDesign::PodTower, TowerDesign::SaucerSpire, TowerDesign::BubbleStack]),
        factors: factors(0.5),
        old_dials: &[],
    },
    // [r4-solarpunk] Its own look, Solarpunk Green, for homes, shops and its
    // small industry; still a farming district (its farms keep their
    // farmsteads).
    StoryDef {
        story: Story::EcoVillage,
        key: "eco_village",
        name: "Eco Village",
        pitch: "A co-op of growers and engineers bought out the old allotments: planted towers, solar roofs, vertical farms. Dirty industry pays a stiff levy to stay.",
        look_name: "Solarpunk Green",
        residential: Some(R::SolarpunkGreen),
        commercial: Some(C::SolarpunkGreen),
        industry: Some(IndustryKind::Farming),
        historic: false,
        height_limit: Some(40.0),
        policies: Policies { pollution_levy: 0.10, ..P },
        styles: &[],
        street_kit: None,
        night: NightPalette::PLAIN,
        skyline: Skyline::Landmark { style: "TimberTower", label: "a timber tower under planted terraces" },
        factors: Factors { keep_trees: Some(0.85), ..factors(0.5) },
        // Eco homes, shops as they come, farming industry.
        old_dials: &[old(Some(R::Eco), None, Some(IndustryKind::Farming))],
    },
    // [r25-walled] Its own menus over the Kowloon and night-market looks.
    // It keeps the Stacks (Harvey 2026-12-01).
    StoryDef {
        story: Story::WalledQuarter,
        key: "walled_quarter",
        name: "The Walled Quarter",
        pitch: "Nobody planned it and nobody inspects it: flats stacked on flats, stalls in every stairwell, open all hours. Cheap to live in, cheap to trade in.",
        look_name: "Kowloon stacks",
        residential: Some(R::Kowloon),
        commercial: Some(C::NightMarket),
        industry: None,
        historic: false,
        height_limit: None,
        policies: Policies { late_hours: true, business_rate: -0.02, ..P },
        styles: &[
            menu(LandUse::Residential, Some(Tier::Low), &[("FusedBlock", 0.6), ("Stacks", 0.3), ("WalledCity", 0.1)]),
            menu(LandUse::Residential, Some(Tier::Mid), &[("FusedBlock", 0.65), ("Stacks", 0.2), ("WalledCity", 0.15)]),
            menu(LandUse::Residential, Some(Tier::High), &[("FusedBlock", 0.6), ("Megastructure", 0.25), ("PencilTower", 0.15)]),
            menu(LandUse::Commercial, None, &[("ClinicRow", 0.6), ("NightMarket", 0.25), ("MarketHall", 0.15)]),
            menu(LandUse::Entertainment, None, &[("ClinicRow", 0.4), ("NightMarket", 0.4), ("ShackBar", 0.2)]),
        ],
        street_kit: Some(WALLED_KIT),
        night: NightPalette::PLAIN,
        skyline: Skyline::Supertalls([TowerDesign::Megastack, TowerDesign::SpineCluster, TowerDesign::Fortress]),
        factors: Factors { self_built: true, ..factors(0.4) },
        old_dials: &[],
    },
    // [r25-walled] Its own menus (bar flats, venue towers, karaoke towers)
    // and its warm night.
    StoryDef {
        story: Story::AfterglowMile,
        key: "afterglow_mile",
        name: "Afterglow Mile",
        pitch: "The strip that never sleeps: karaoke towers, signs over every door, a late licence and a levy on every round to pay for the street cleaners.",
        look_name: "Neon strip",
        residential: None,
        commercial: Some(C::NeonStrip),
        industry: None,
        historic: false,
        height_limit: None,
        policies: Policies { late_hours: true, nightlife_levy: 0.08, ..P },
        styles: &[
            menu(LandUse::Residential, Some(Tier::Low), &[("BarFlats", 0.8), ("VenueTower", 0.2)]),
            menu(LandUse::Residential, Some(Tier::Mid), &[("BarFlats", 0.6), ("VenueTower", 0.4)]),
            menu(LandUse::Residential, Some(Tier::High), &[("VenueTower", 0.5), ("BarFlats", 0.3), ("NeonTower", 0.2)]),
            menu(LandUse::Commercial, Some(Tier::Low), &[("VenueTower", 0.45), ("BarFlats", 0.3), ("KaraokeTower", 0.25)]),
            menu(LandUse::Commercial, None, &[("VenueTower", 0.5), ("KaraokeTower", 0.35), ("NeonTower", 0.15)]),
            menu(LandUse::Entertainment, None, &[("KaraokeTower", 0.5), ("VenueTower", 0.5)]),
        ],
        street_kit: Some(AFTERGLOW_KIT),
        night: AFTERGLOW_NIGHT,
        skyline: Skyline::Supertalls([TowerDesign::Needle, TowerDesign::RingStack, TowerDesign::ScreenSlab]),
        factors: Factors { nightlife: true, ..factors(1.3) },
        old_dials: &[],
    },
    // [r4-glass] Its own look, Glass Campus, for homes, the campus and its
    // small industry.
    StoryDef {
        story: Story::FoundersCampus,
        key: "founders_campus",
        name: "Founders' Campus",
        pitch: "Two dropouts' garage became a campus, and the campus became a district. Glass offices and labs; the city pays part of students' and starters' rent.",
        look_name: "Glass Campus",
        residential: Some(R::GlassCampus),
        commercial: Some(C::GlassCampus),
        industry: None,
        historic: false,
        height_limit: None,
        policies: Policies { rent_support: 0.15, business_rate: -0.02, ..P },
        styles: &[],
        street_kit: None,
        night: NightPalette::PLAIN,
        skyline: Skyline::Supertalls([TowerDesign::Twist, TowerDesign::Diagrid, TowerDesign::SlantTop]),
        factors: factors(0.8),
        // Eco homes and the Tech campus.
        old_dials: &[old(Some(R::Eco), Some(C::TechCampus), None)],
    },
    // [r4-oldstone] Historic is the Old Stone look.
    StoryDef {
        story: Story::OldTownCharter,
        key: "old_town_charter",
        name: "Old Town Charter",
        pitch: "The old town's charter freezes what stands: no towers, no redevelopment, just repairs. Owners get heritage grants; visitors pay a small bed levy.",
        look_name: "Old Stone",
        residential: None,
        commercial: None,
        industry: None,
        historic: true,
        height_limit: Some(24.0),
        policies: Policies { heritage_grant: 40.0, bed_levy: 0.05, ..P },
        styles: &[],
        street_kit: None,
        night: NightPalette::PLAIN,
        skyline: Skyline::Landmark { style: "TownHallClock", label: "the town hall and its clock tower" },
        factors: factors(0.0),
        old_dials: &[],
    },
    // [garden] The Garden Suburb, homes and shops.
    StoryDef {
        story: Story::QuietAcres,
        key: "quiet_acres",
        name: "Quiet Acres",
        pitch: "Front gardens, cul-de-sacs, porch lights and dark streets. Low houses only, and venues pay a noise levy to keep the nights quiet.",
        look_name: "Garden Suburb",
        residential: Some(R::Garden),
        commercial: Some(C::Garden),
        industry: None,
        historic: false,
        height_limit: Some(18.0),
        policies: Policies { nightlife_levy: 0.10, ..P },
        styles: &[],
        street_kit: None,
        night: NightPalette::PLAIN,
        skyline: Skyline::Landmark { style: "Glasshouse", label: "a park glasshouse" },
        factors: Factors { keep_trees: Some(0.8), ..factors(1.6) },
        // Suburban homes, shops as they come.
        old_dials: &[old(Some(R::Suburban), None, None)],
    },
    // [r4-harbour] Its own look, Harbour Pastel, for homes, the front and its
    // small industry.
    StoryDef {
        story: Story::Promenade,
        key: "promenade",
        name: "The Promenade",
        pitch: "The harbour front made over for visitors: hotels first, shops for strollers, planted terraces. A bed levy pays for the boardwalk.",
        look_name: "Harbour Pastel",
        residential: Some(R::HarbourPastel),
        commercial: Some(C::HarbourPastel),
        industry: None,
        historic: false,
        height_limit: Some(60.0),
        policies: Policies { bed_levy: 0.05, ..P },
        styles: &[],
        street_kit: None,
        night: NightPalette::PLAIN,
        skyline: Skyline::Landmark { style: "LighthouseHotel", label: "a lighthouse hotel" },
        factors: factors(1.0),
        // Eco homes and the Tourist quarter.
        old_dials: &[old(Some(R::Eco), Some(C::Tourist), None)],
    },
    // [r25-stories] The Empire District replaced Foundry Row (Harvey
    // 2026-12-01): a New York story. Homes, shops, offices and services;
    // [r25-empireind] New York's light industry on the land zoned for it
    // (warehouses, food, makers, studios), no heavy industry, no pollution
    // levy. Rent support stays as rent-stabilised flats; air rights on
    // (density item 7).
    StoryDef {
        story: Story::EmpireDistrict,
        key: "empire_district",
        name: "Empire District",
        pitch: "Brownstones and stoops, walk-ups with fire escapes, a bodega on every corner and Deco towers over the grid. A lot of people, a lot of shops; on the industrial land warehouses, food plants and makers' lofts, no heavy industry. Rent-stabilised flats keep some rents down; towers must buy their neighbours' air rights.",
        look_name: "Empire",
        residential: Some(R::Empire),
        commercial: Some(C::Empire),
        industry: None,
        historic: false,
        height_limit: None,
        policies: Policies { rent_support: 0.10, air_rights: true, ..P },
        styles: &[],
        street_kit: Some(EMPIRE_KIT),
        night: NightPalette::OWN,
        skyline: Skyline::Supertalls([TowerDesign::DecoSpire, TowerDesign::SlabSetback, TowerDesign::Pencil]),
        factors: Factors { industry: IndustryPolicy::Light, ..factors(0.6) },
        old_dials: &[],
    },
    // [lantern] Lantern Alley.
    StoryDef {
        story: Story::LanternLanes,
        key: "lantern_lanes",
        name: "Lantern Lanes",
        pitch: "Paper lanterns over narrow lanes, stalls under tarps, kitchens open late. Stallholders pay a lower rate and the night market keeps going past midnight.",
        look_name: "Lantern Alley",
        residential: Some(R::Lantern),
        commercial: Some(C::Lantern),
        industry: None,
        historic: false,
        height_limit: None,
        policies: Policies { late_hours: true, business_rate: -0.02, ..P },
        styles: &[],
        street_kit: None,
        night: NightPalette::PLAIN,
        skyline: Skyline::Supertalls([TowerDesign::Pagoda, TowerDesign::LanternTower, TowerDesign::GateTowers]),
        factors: Factors { nightlife: true, ..factors(0.3) },
        old_dials: &[],
    },
    // [r4-patchwork] Its own look, Patchwork, for homes, its trade and its
    // small industry; the 12 m limit and rent support kept.
    StoryDef {
        story: Story::Shantytown,
        key: "shantytown",
        name: "Riverbank Shantytown",
        pitch: "The riverbank homes nobody planned: low shacks and stilt houses, water tanks on every roof. The city helps with the rent until something better comes.",
        look_name: "Patchwork",
        residential: Some(R::Patchwork),
        commercial: Some(C::Patchwork),
        industry: None,
        historic: false,
        height_limit: Some(12.0),
        policies: Policies { rent_support: 0.20, ..P },
        styles: &[],
        street_kit: None,
        night: NightPalette::PLAIN,
        skyline: Skyline::Landmark { style: "WaterTowerMarket", label: "a market hall under a water tower" },
        factors: Factors { self_built: true, ..factors(0.5) },
        // Kowloon homes, shops as they come.
        old_dials: &[old(Some(R::Kowloon), None, None)],
    },
    // [r4-skyline] Its own look, Skyline Luxe, for the towers and the street
    // under them.
    StoryDef {
        story: Story::NeoTokyoHeights,
        key: "neo_tokyo_heights",
        name: "Neo Tokyo Heights",
        pitch: "Glass towers for the rich over a hectic street: sky bridges, rooftop pools, neon at their feet. Shops pay a luxury rate; the street runs late.",
        look_name: "Skyline Luxe",
        residential: Some(R::SkylineLuxe),
        commercial: Some(C::SkylineLuxe),
        industry: None,
        historic: false,
        height_limit: None,
        policies: Policies { business_rate: 0.03, late_hours: true, ..P },
        styles: &[],
        street_kit: None,
        night: NightPalette::OWN,
        skyline: Skyline::Supertalls([TowerDesign::Bundled, TowerDesign::SkyTwins, TowerDesign::Antenna]),
        factors: factors(1.3),
        // Eco homes and the Neon strip.
        old_dials: &[old(Some(R::Eco), Some(C::NeonStrip), None)],
    },
];

impl Story {
    /// Everything about the story: its row in [`STORIES`].
    pub fn def(self) -> &'static StoryDef {
        &STORIES[self as usize]
    }
}

impl StoryDef {
    /// The story's own menu for a land use and tier, by style name.
    pub fn menu(&self, lu: LandUse, tier: Tier) -> Option<&'static [(&'static str, f32)]> {
        self.styles.iter().find(|m| m.land_use == lu && m.tier.is_none_or(|t| t == tier)).map(|m| m.styles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r25-stories] No supertall design is shared between two stories, no
    /// landmark either, and all seventeen new designs have a story.
    #[test]
    fn no_two_stories_share_a_skyline() {
        let mut seen: Vec<(TowerDesign, Story)> = Vec::new();
        let mut marks: Vec<&str> = Vec::new();
        for d in &STORIES {
            match d.skyline {
                Skyline::Supertalls(three) => {
                    for t in three {
                        assert!(!seen.iter().any(|(x, _)| *x == t), "{t:?} is {:?}'s and {:?}'s", seen.iter().find(|(x, _)| *x == t).map(|x| x.1), d.story);
                        seen.push((t, d.story));
                    }
                }
                Skyline::Landmark { style, .. } => {
                    assert!(!marks.contains(&style), "{style}");
                    marks.push(style);
                }
            }
        }
        assert_eq!(seen.len(), 21, "seven stories without a limit, three each");
        for t in TowerDesign::ALL {
            assert!(seen.iter().any(|(x, _)| *x == t), "{t:?} belongs to no story");
        }
        // A tower takes its story's designs; plain land the neutral four.
        for seed in 0..40u64 {
            let d = TowerDesign::for_story(seed, 400.0, Some(Story::EmpireDistrict));
            assert!(matches!(d, TowerDesign::DecoSpire | TowerDesign::SlabSetback | TowerDesign::Pencil), "{d:?}");
            assert!(TowerDesign::NEUTRAL.contains(&TowerDesign::for_story(seed, 400.0, None)));
            assert_eq!(TowerDesign::for_story(seed, 400.0, None), TowerDesign::for_seed(seed, 400.0));
            assert!(TowerDesign::NEUTRAL.contains(&TowerDesign::for_story(seed, 400.0, Some(Story::OldTownCharter))));
        }
    }

    /// [r25-stories] The table is in `Story::ALL` order, keys and names are
    /// unique, every street kit belongs to its own story, and every menu's
    /// weights are positive.
    #[test]
    fn the_table_is_in_order_and_whole() {
        for (i, s) in Story::ALL.iter().enumerate() {
            let d = &STORIES[i];
            assert_eq!(d.story, *s, "row {i}");
            assert_eq!(s.def().key, d.key);
            assert!(!d.pitch.is_empty() && !d.look_name.is_empty());
            if let Some(k) = &d.street_kit {
                assert_eq!(k.story, *s, "{s:?}'s kit");
            }
            for m in d.styles {
                assert!(!m.styles.is_empty() && m.styles.iter().all(|(_, w)| *w > 0.0), "{s:?} {m:?}");
            }
            for o in &STORIES[i + 1..] {
                assert!(o.key != d.key && o.name != d.name, "{s:?} and {:?}", o.story);
            }
            // [r25-stories] Three supertalls of its own without a height
            // limit, a landmark with one.
            match d.skyline {
                Skyline::Supertalls(three) => {
                    assert!(d.height_limit.is_none(), "{s:?} has a limit and supertalls");
                    assert!(three[0] != three[1] && three[1] != three[2] && three[0] != three[2], "{s:?}");
                }
                Skyline::Landmark { style, label } => {
                    assert!(d.height_limit.is_some(), "{s:?} has no limit and a landmark");
                    assert!(!style.is_empty() && !label.is_empty());
                }
            }
        }
    }
}
