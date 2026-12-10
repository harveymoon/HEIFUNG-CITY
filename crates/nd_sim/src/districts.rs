//! [districts] Named districts painted over the map, as in Cities: Skylines.
//!
//! A district is a name, a colour and a set of policies: a specialisation
//! for the homes in it (Kowloon stacks, suburban, eco), one for its shops
//! (neon strip, tech campus, night market, tourist quarter), an industry
//! sub-zone and the Historic freeze. Painting does not go through projects:
//! districts change no road, lot or zone, only what grows next and how it
//! looks, so they apply at once (as they do in Cities: Skylines) and the
//! plan's undo history stays about building.
//!
//! The map is a raster ([`DistrictGrid`]) of [`CELL`] metre cells holding a
//! district id (0 = none). A raster rather than polygons because the brush
//! paints and erases freely, painted areas merge and split, borders follow
//! the cells exactly, and "which district is this lot in" is one array read.
//! Saved run-length encoded, so an empty or blocky map costs a few bytes.
//!
//! Pure data and rules here; the world hooks live in `world/districts.rs`,
//! the looks (styles and palettes per [`Look`]) in `nd_procgen`.

use crate::buildings::Tier;
use crate::geom::point_in_polygon;
use crate::industry::IndustryKind;
use crate::market::BusinessKind;
use crate::zoning::LandUse;
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// Side of a district cell in metres: fine enough for a brush to follow a
/// street, coarse enough that the whole map is ~48k cells.
pub const CELL: f32 = 16.0;
/// Half-size of the painted square: the map out to its edge.
pub const HALF: f32 = crate::landscape::MAP_EDGE;
/// At most this many districts at once (ids are `u16`, 0 is "none").
pub const MAX_DISTRICTS: usize = 64;

/// How the homes in a district grow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ResidentialSpec {
    /// Cheap, dense, tall: walled blocks, stacks, pencil towers.
    Kowloon,
    /// Low and spread out: villas, terraces, courtyards, three floors at most.
    Suburban,
    /// Garden towers and planted terraces; lifts the land around.
    Eco,
    /// [capsule] White domes, saucers and pill towers ringed with round
    /// windows. Appended so saved specs keep their names and order.
    Capsule,
    /// [r4-brick] Red-brick worker rows, warehouse lofts with steel
    /// windows and water towers (the Foundry Row story).
    BrickSteel,
    /// [lantern] Lantern Alley: shophouses with flats over the shop and
    /// narrow walk-ups round lantern-strung alleys. Appended.
    Lantern,
    /// [garden] Detached houses in gardens, bungalows, closes round a
    /// turning circle; three floors at most. Appended.
    Garden,
    /// [r4-harbour] Harbour Pastel (The Promenade): salt-weathered pastel
    /// terraces, converted boathouses, lighthouse corner towers. Appended.
    HarbourPastel,
    /// [r4-solarpunk] Solarpunk Green (Eco Village): timber-and-glass
    /// terraces under planted roofs, solar-shingle townhouses, vine-covered
    /// towers with balcony gardens. Appended.
    SolarpunkGreen,
    /// [r4-glass] Glass Campus (Founders' Campus): student flats with
    /// bright panels, co-living towers with glass lounges. Appended.
    GlassCampus,
    /// [r4-patchwork] Patchwork (Riverbank Shantytown): corrugated-iron
    /// shacks grown room by room, stilt houses, self-built storeys stacked
    /// on an old concrete base under water tanks. Appended.
    Patchwork,
    /// [r4-skyline] Skyline Luxe (Neo Tokyo Heights): slim glass towers for
    /// the rich over a hectic podium of shops, twin towers on a sky bridge,
    /// pools on the roofs. Appended.
    SkylineLuxe,
    /// [r25-stories] The Empire District (New York): brownstones with
    /// stoops, brick walk-ups with fire escapes, cast-iron lofts, pre-war
    /// apartment blocks, Art Deco setback towers. Appended.
    Empire,
}

/// How the shops in a district grow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CommercialSpec {
    /// Karaoke towers wrapped in signs; gadget shops; draws tourists at night.
    NeonStrip,
    /// Glass offices and campuses; pulls the tier up.
    TechCampus,
    /// Low arcades of stalls and lanterns: groceries and bakeries.
    NightMarket,
    /// Hotels first, then shops for visitors.
    Tourist,
    /// [capsule] High-tech domes: offices and gadget shops only (where the
    /// market can carry them), in white domes and pill towers.
    Capsule,
    /// [r4-brick] Brick workshops, the corner pub, the union hall.
    BrickSteel,
    /// [lantern] Lantern Alley's night market: stall rows under tarps, food
    /// courts, tea houses and market halls behind lantern gates; its small
    /// industry is workshops and back-alley kitchens. Appended.
    Lantern,
    /// [garden] A small shopping parade, a corner café, a garden centre:
    /// groceries and bakeries first. Appended.
    Garden,
    /// [r4-harbour] Harbour Pastel's front: boardwalk cafés, seafood
    /// shacks, striped-awning arcades, boutique hotels with flags; a tourist
    /// quarter (hotels first); its small industry is the fish market hall
    /// and net sheds. Appended.
    HarbourPastel,
    /// [r4-solarpunk] Solarpunk Green's shops: glass market halls with
    /// rooftop farms, co-op stores, repair cafés; its small industry is
    /// vertical farms, greenhouse rows and the cargo-bike depot. Appended.
    SolarpunkGreen,
    /// [r4-glass] Glass Campus's shops and offices: glass labs, start-up
    /// sheds, atrium offices round shared quads; offices first, the tier a
    /// step up from the cheapest; its small industry is research labs and
    /// fenced server halls. Appended.
    GlassCampus,
    /// [r4-patchwork] Patchwork's trade: a market of stalls under tarps,
    /// corner kiosks, a tin-roofed shebeen; its small industry is the scrap
    /// yard and workshops under lean-tos. Appended.
    Patchwork,
    /// [r4-skyline] Skyline Luxe's shops: a vertical mall podium wrapped in
    /// screens, a boutique row under neon, hotel and office towers with a
    /// helipad; the street level stays the Neon strip's (gadget shops and
    /// bakeries first). A spec of its own: the Neon strip keeps its towers
    /// for Afterglow Mile and custom districts. Appended.
    SkylineLuxe,
    /// [r25-stories] The Empire District's street: bodegas and delis on the
    /// corners, the chrome diner, cast-iron lofts with shops under them,
    /// Art Deco office towers. Appended.
    Empire,
}

impl ResidentialSpec {
    pub const ALL: [ResidentialSpec; 13] = [ResidentialSpec::Kowloon, ResidentialSpec::Suburban, ResidentialSpec::Eco, ResidentialSpec::Capsule, ResidentialSpec::BrickSteel, ResidentialSpec::Lantern, ResidentialSpec::Garden, ResidentialSpec::HarbourPastel, ResidentialSpec::SolarpunkGreen, ResidentialSpec::GlassCampus, ResidentialSpec::Patchwork, ResidentialSpec::SkylineLuxe, ResidentialSpec::Empire];

    pub fn label(self) -> &'static str {
        match self {
            ResidentialSpec::Kowloon => "Kowloon stacks",
            ResidentialSpec::Suburban => "Suburban",
            ResidentialSpec::Eco => "Eco",
            ResidentialSpec::Capsule => "Capsule",
            ResidentialSpec::BrickSteel => "Brick & Steel",
            ResidentialSpec::Lantern => "Lantern Alley",
            ResidentialSpec::Garden => "Garden suburb",
            ResidentialSpec::HarbourPastel => "Harbour Pastel",
            ResidentialSpec::SolarpunkGreen => "Solarpunk Green",
            ResidentialSpec::GlassCampus => "Glass Campus",
            ResidentialSpec::Patchwork => "Patchwork",
            ResidentialSpec::SkylineLuxe => "Skyline Luxe",
            ResidentialSpec::Empire => "Empire",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ResidentialSpec::Kowloon => "kowloon",
            ResidentialSpec::Suburban => "suburban",
            ResidentialSpec::Eco => "eco",
            ResidentialSpec::Capsule => "capsule",
            ResidentialSpec::BrickSteel => "brick_steel",
            ResidentialSpec::Lantern => "lantern_alley",
            ResidentialSpec::Garden => "garden",
            ResidentialSpec::HarbourPastel => "harbour_pastel",
            ResidentialSpec::SolarpunkGreen => "solarpunk_green",
            ResidentialSpec::GlassCampus => "glass_campus",
            ResidentialSpec::Patchwork => "patchwork",
            ResidentialSpec::SkylineLuxe => "skyline_luxe",
            ResidentialSpec::Empire => "empire",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|x| x.key() == s.to_ascii_lowercase() || x.label().eq_ignore_ascii_case(s))
    }
}

impl CommercialSpec {
    pub const ALL: [CommercialSpec; 14] = [CommercialSpec::NeonStrip, CommercialSpec::TechCampus, CommercialSpec::NightMarket, CommercialSpec::Tourist, CommercialSpec::Capsule, CommercialSpec::BrickSteel, CommercialSpec::Lantern, CommercialSpec::Garden, CommercialSpec::HarbourPastel, CommercialSpec::SolarpunkGreen, CommercialSpec::GlassCampus, CommercialSpec::Patchwork, CommercialSpec::SkylineLuxe, CommercialSpec::Empire];

    pub fn label(self) -> &'static str {
        match self {
            CommercialSpec::NeonStrip => "Neon strip",
            CommercialSpec::TechCampus => "Tech campus",
            CommercialSpec::NightMarket => "Night market",
            CommercialSpec::Tourist => "Tourist quarter",
            CommercialSpec::Capsule => "Capsule",
            CommercialSpec::BrickSteel => "Brick & Steel",
            CommercialSpec::Lantern => "Lantern Alley",
            CommercialSpec::Garden => "Garden suburb",
            CommercialSpec::HarbourPastel => "Harbour Pastel",
            CommercialSpec::SolarpunkGreen => "Solarpunk Green",
            CommercialSpec::GlassCampus => "Glass Campus",
            CommercialSpec::Patchwork => "Patchwork",
            CommercialSpec::SkylineLuxe => "Skyline Luxe",
            CommercialSpec::Empire => "Empire",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            CommercialSpec::NeonStrip => "neon_strip",
            CommercialSpec::TechCampus => "tech_campus",
            CommercialSpec::NightMarket => "night_market",
            CommercialSpec::Tourist => "tourist",
            CommercialSpec::Capsule => "capsule",
            CommercialSpec::BrickSteel => "brick_steel",
            CommercialSpec::Lantern => "lantern_alley",
            CommercialSpec::Garden => "garden",
            CommercialSpec::HarbourPastel => "harbour_pastel",
            CommercialSpec::SolarpunkGreen => "solarpunk_green",
            CommercialSpec::GlassCampus => "glass_campus",
            CommercialSpec::Patchwork => "patchwork",
            CommercialSpec::SkylineLuxe => "skyline_luxe",
            CommercialSpec::Empire => "empire",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|x| x.key() == s.to_ascii_lowercase() || x.label().eq_ignore_ascii_case(s))
    }

    /// [r4-harbour] Shops of a tourist quarter (see [`Look::tourist_quarter`]).
    pub fn tourist_quarter(self) -> bool {
        matches!(self, CommercialSpec::Tourist | CommercialSpec::HarbourPastel)
    }
}

/// The architecture a building was put up in, saved on the building
/// (`Building::look`) so it keeps its look when the district's policy
/// changes until it is refitted. `nd_procgen` maps each to a style menu and
/// a colour and sign palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Look {
    Kowloon,
    Suburban,
    Eco,
    NeonStrip,
    TechCampus,
    NightMarket,
    Tourist,
    Historic,
    /// [capsule] White domes of many sizes, domes on stilts, pill towers,
    /// saucers, ringed with portholes: the high-tech dome district.
    /// Appended so saved looks keep their names and order.
    Capsule,
    /// [r4-brick] Brick & Steel (Foundry Row): worker rows, lofts, the pub
    /// and the union hall, and the district's works in brick and steel.
    BrickSteel,
    /// [lantern] Lantern Alley (the Lantern Lanes story): shophouses and
    /// alley walk-ups, stall rows, food courts, tea houses and market
    /// halls, workshops and back-alley kitchens, paper lanterns strung over
    /// the lanes. It also dresses the district's small industry. Appended.
    Lantern,
    /// [garden] The Garden Suburb: detached houses in gardens behind picket
    /// fences and hedges, bungalows, closes, a shopping parade, a garden
    /// centre and a corner café; porch lights and dark streets. Appended.
    Garden,
    /// [r4-harbour] Harbour Pastel (The Promenade): pastel waterfront
    /// terraces, converted boathouses, lighthouse corner towers; boardwalk
    /// cafés, seafood shacks, striped-awning arcades, boutique hotels with
    /// flags; the fish market hall and net sheds for its small industry;
    /// string lights along the front after dark. Appended.
    HarbourPastel,
    /// [r4-solarpunk] Solarpunk Green (Eco Village), lived in rather than
    /// new: weathered timber and glass terraces under planted roofs,
    /// solar-shingle townhouses, vine-covered towers with balcony gardens;
    /// glass market halls with rooftop farms, co-op stores, repair cafés;
    /// vertical farms, greenhouse rows and a cargo-bike depot with wind
    /// trees for its small industry; solar canopies glowing after dark.
    /// Appended.
    SolarpunkGreen,
    /// [r4-glass] Glass Campus (Founders' Campus): student flats with
    /// bright panels, co-living towers; glass labs, start-up sheds, atrium
    /// offices, shared quads; research labs and fenced server halls for its
    /// small industry; smeared tinted curtain walls with lit floors,
    /// screens, and atria lit all night. Appended.
    GlassCampus,
    /// [r4-patchwork] Patchwork (Riverbank Shantytown): the homes nobody
    /// planned, irregular, patched and lived in: corrugated-iron shacks
    /// grown room by room, stilt houses on piles by the water, self-built
    /// storeys on an old concrete base with water tanks on the roof,
    /// laundry lines, dishes and tangled wires; a market under tarps, corner
    /// kiosks, a tin-roofed shebeen; a scrap yard and workshops under
    /// lean-tos; bare bulbs, TV glow and a fire barrel after dark. Appended.
    Patchwork,
    /// [r4-skyline] Skyline Luxe (Neo Tokyo Heights): luxury towers for the
    /// rich over a hectic street. Slim smeared-glass towers on podiums of
    /// noisy shops (signs, awnings, vending machines, scooters), twin
    /// towers on a sky bridge, rooftop pools and cabanas, hotel and office
    /// towers with a helipad, a vertical mall in screens, a boutique row
    /// under neon; a sky villa for its mansions. Floors light one at a time
    /// after dark, big lit brand signs. Appended.
    SkylineLuxe,
    /// [r25-stories] Empire (the Empire District, New York): brownstones
    /// with stoops, walk-ups with fire escapes, cast-iron lofts, pre-war
    /// blocks, Art Deco setback towers, bodegas, delis and diners on the
    /// corners, water towers on the roofs. Appended.
    Empire,
}

impl Look {
    pub const ALL: [Look; 18] = [Look::Kowloon, Look::Suburban, Look::Eco, Look::NeonStrip, Look::TechCampus, Look::NightMarket, Look::Tourist, Look::Historic, Look::Capsule, Look::BrickSteel, Look::Lantern, Look::Garden, Look::HarbourPastel, Look::SolarpunkGreen, Look::GlassCampus, Look::Patchwork, Look::SkylineLuxe, Look::Empire];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Look::Kowloon => "Kowloon stacks",
            Look::Suburban => "suburban",
            Look::Eco => "eco",
            Look::NeonStrip => "neon strip",
            Look::TechCampus => "tech campus",
            Look::NightMarket => "night market",
            Look::Tourist => "tourist quarter",
            Look::Historic => "historic",
            Look::Capsule => "capsule",
            Look::BrickSteel => "brick & steel",
            Look::Lantern => "lantern alley",
            Look::Garden => "garden suburb",
            Look::HarbourPastel => "harbour pastel",
            Look::SolarpunkGreen => "solarpunk green",
            Look::GlassCampus => "glass campus",
            Look::Patchwork => "patchwork",
            Look::SkylineLuxe => "skyline luxe",
            Look::Empire => "empire",
        }
    }

    /// Floors for a new building of this look, from what the land use and
    /// tier drew (`floors`) and the block's density cap (`cap`). Kowloon may
    /// overshoot the cap: the point of the stacks is that they rise anyway.
    pub fn floors(self, floors: u8, cap: u8) -> u8 {
        let f = match self {
            Look::Kowloon => (floors as u16 + 3).min(cap as u16 + 4) as u8,
            Look::Suburban => floors.min(3),
            Look::Eco => floors.min(cap.max(1)).min(10),
            Look::NeonStrip | Look::Tourist => (floors + 1).min(cap.max(1) + 1),
            Look::TechCampus => (floors + 1).min(cap.max(1) + 1),
            Look::NightMarket => floors.min(2),
            Look::Historic => floors.min(4),
            // Domes keep to the block's density, one floor over at most.
            Look::Capsule => floors.min(cap.max(1) + 1),
            // [r4-brick] Low-rise: rows of three or four, lofts to ten.
            Look::BrickSteel => floors.min(cap.max(1) + 1).min(10),
            // [lantern] Two to five storeys: shophouses, walk-ups, halls.
            Look::Lantern => floors.max(2).min(5).min(cap.max(2) + 1),
            // Two storeys and rooms in the roof at most.
            Look::Garden => floors.min(3),
            // [r4-harbour] Two to seven storeys along the front: terraces,
            // boathouses, a boutique hotel at most seven.
            Look::HarbourPastel => floors.max(2).min(7).min(cap.max(2) + 1),
            // [r4-solarpunk] As the Eco homes it replaces in Eco Village:
            // the block's density, ten storeys at most (the vine towers).
            Look::SolarpunkGreen => floors.min(cap.max(1)).min(10),
            // [r4-glass] A campus reaches a floor over the block (as the
            // Tech campus did), twelve at most: flats, co-living, labs.
            Look::GlassCampus => (floors + 1).min(cap.max(1) + 1).min(12),
            // [r4-patchwork] As the Kowloon homes it replaces on the
            // riverbank: self-built over what the block allows (nobody
            // inspects), so the shacks hold as many households as the stacks
            // did; seven storeys at most (the stacked homes; a shack lot
            // counts its rooms).
            Look::Patchwork => (floors as u16 + 3).min(cap as u16 + 4).min(7) as u8,
            // [r4-skyline] Towers: a floor over the block as the Neon strip
            // rose (the Eco homes' ten-storey cap gone), and never under a
            // podium and two floors of flats where the block allows them.
            Look::SkylineLuxe => (floors + 1).max(3).min(cap.max(1) + 1),
            // [r25-stories] Walk-ups and brownstones of three to five
            // storeys at least where the block allows, towers a floor over
            // the block as the old Brick & Steel lofts (no ten-storey cap).
            Look::Empire => floors.max(3).min(cap.max(1) + 1),
        };
        f.max(1)
    }

    /// [r4-patchwork] Floors for a new building of this look on `lu`
    /// ([`Look::floors`]): Patchwork's shops, nights out and works keep to
    /// the block's height as they did before the Shantytown had a look for
    /// them (only its homes rise over it).
    pub fn floors_for(self, lu: LandUse, floors: u8, cap: u8) -> u8 {
        match self {
            Look::Patchwork if lu != LandUse::Residential => floors.min(cap.max(1)).max(1),
            _ => self.floors(floors, cap),
        }
    }

    /// The tier a new building of this look is built at, from the tier the
    /// land supports: the stacks and the market stalls are cheap whatever
    /// the land, a campus is built a step up, suburbs are never slums.
    pub fn tier(self, tier: Tier) -> Tier {
        match self {
            Look::Kowloon if tier == Tier::High => Tier::Mid,
            Look::Kowloon => Tier::Low,
            // [r4-patchwork] Cheap whatever the land, as the Kowloon homes
            // it replaces on the riverbank.
            Look::Patchwork if tier == Tier::High => Tier::Mid,
            Look::Patchwork => Tier::Low,
            Look::NightMarket => tier.down(),
            Look::TechCampus => tier.up(),
            Look::Suburban if tier == Tier::Low => Tier::Mid,
            // Super high tech: never built cheap.
            Look::Capsule if tier == Tier::Low => Tier::Mid,
            // [lantern] Lanes, not towers: dear land builds a good
            // shophouse, never a glass tower.
            Look::Lantern if tier == Tier::High => Tier::Mid,
            // [r4-harbour] The front is never a slum: built a step up from
            // the cheapest land.
            Look::HarbourPastel if tier == Tier::Low => Tier::Mid,
            // [r4-glass] The campus is built a step up from the cheapest
            // land, but its student flats stay within reach on the middle.
            Look::GlassCampus if tier == Tier::Low => Tier::Mid,
            // [r4-skyline] Luxury: built a step up from what the land
            // supports, as the Tech campus is (the street's cheap shops are
            // the trades it favours, not the tier).
            Look::SkylineLuxe => tier.up(),
            _ => tier,
        }
    }

    /// Businesses this look favours among the ones the market says are
    /// viable, and by how much (others weigh 1).
    pub fn favours(self) -> &'static [(BusinessKind, f32)] {
        match self {
            Look::NeonStrip => &[(BusinessKind::GadgetShop, 4.0), (BusinessKind::Bakery, 2.0), (BusinessKind::KaraokeBox, 5.0), (BusinessKind::Bar, 3.0), (BusinessKind::Arcade, 3.0), (BusinessKind::NoodleBar, 3.0), (BusinessKind::Venue, 2.0), (BusinessKind::BubbleTea, 2.0)],
            Look::TechCampus => &[(BusinessKind::Office, 5.0), (BusinessKind::GadgetShop, 2.0), (BusinessKind::FoodHall, 2.0), (BusinessKind::BubbleTea, 2.0), (BusinessKind::Gym, 2.0)],
            Look::NightMarket => &[(BusinessKind::Grocery, 3.0), (BusinessKind::Bakery, 4.0), (BusinessKind::StreetFood, 6.0), (BusinessKind::NoodleBar, 4.0), (BusinessKind::BubbleTea, 3.0), (BusinessKind::KaraokeBox, 2.0)],
            Look::Tourist => &[(BusinessKind::Hotel, 6.0), (BusinessKind::GadgetShop, 2.0), (BusinessKind::Bakery, 2.0), (BusinessKind::Theatre, 4.0), (BusinessKind::FineDining, 3.0), (BusinessKind::FoodHall, 2.0), (BusinessKind::ConcertHall, 2.0)],
            Look::Capsule => &[(BusinessKind::Office, 4.0), (BusinessKind::GadgetShop, 3.0), (BusinessKind::Arcade, 2.0), (BusinessKind::BubbleTea, 2.0)],
            // [r25-stories] The bodega, the deli, the diner and the pizza
            // place; theatres and comedy downtown; offices in the towers.
            Look::Empire => &[(BusinessKind::Grocery, 4.0), (BusinessKind::Bakery, 2.0), (BusinessKind::Diner, 4.0), (BusinessKind::PizzaPlace, 4.0), (BusinessKind::Office, 2.0), (BusinessKind::Theatre, 3.0), (BusinessKind::ComedyClub, 2.0), (BusinessKind::Bar, 2.0), (BusinessKind::ClothesShop, 2.0), (BusinessKind::Bookshop, 1.5), (BusinessKind::Cafe, 2.0)],
            // [r4-brick] Workers' shops: the baker and the grocer.
            Look::BrickSteel => &[(BusinessKind::Bakery, 2.0), (BusinessKind::Grocery, 2.0), (BusinessKind::Bar, 4.0), (BusinessKind::ConcertHall, 3.0), (BusinessKind::Diner, 2.0), (BusinessKind::BowlingAlley, 2.0), (BusinessKind::ComedyClub, 2.0)],
            // [lantern] Food first: grocers, bakers and kitchens open late.
            Look::Lantern => &[(BusinessKind::Bakery, 4.0), (BusinessKind::Grocery, 3.0), (BusinessKind::Venue, 2.0), (BusinessKind::NoodleBar, 5.0), (BusinessKind::StreetFood, 5.0), (BusinessKind::KaraokeBox, 3.0), (BusinessKind::BubbleTea, 3.0)],
            // The parade's grocer and the café-bakery.
            Look::Garden => &[(BusinessKind::Grocery, 3.0), (BusinessKind::Bakery, 3.0), (BusinessKind::Diner, 3.0), (BusinessKind::PizzaPlace, 3.0), (BusinessKind::BowlingAlley, 3.0), (BusinessKind::Cinema, 2.0), (BusinessKind::Gym, 2.0)],
            // [r4-harbour] A tourist quarter's hotels first (as the Tourist
            // look it replaces), then cafés and bars along the front.
            Look::HarbourPastel => &[(BusinessKind::Hotel, 6.0), (BusinessKind::Bakery, 3.0), (BusinessKind::Venue, 2.0), (BusinessKind::FineDining, 3.0), (BusinessKind::Bar, 3.0), (BusinessKind::BubbleTea, 2.0)],
            // [r4-solarpunk] The co-op grocer, the café-bakery, the bike
            // repairers.
            Look::SolarpunkGreen => &[(BusinessKind::Grocery, 3.0), (BusinessKind::Bakery, 2.0), (BusinessKind::BikeShop, 2.0), (BusinessKind::BubbleTea, 3.0), (BusinessKind::Gym, 2.0), (BusinessKind::FoodHall, 2.0)],
            // [r4-glass] Offices first and gadget shops, as the Tech campus.
            Look::GlassCampus => &[(BusinessKind::Office, 5.0), (BusinessKind::GadgetShop, 2.0), (BusinessKind::BubbleTea, 3.0), (BusinessKind::FoodHall, 2.0), (BusinessKind::Gym, 2.0), (BusinessKind::Arcade, 2.0)],
            // [r4-patchwork] The kiosk's groceries, the shebeen, the
            // mechanic under his lean-to.
            Look::Patchwork => &[(BusinessKind::Grocery, 3.0), (BusinessKind::Venue, 2.0), (BusinessKind::Mechanic, 1.5), (BusinessKind::StreetFood, 4.0), (BusinessKind::Bar, 3.0), (BusinessKind::FastFood, 2.0)],
            // [r4-skyline] The hectic street of the Neon strip it replaces:
            // gadget shops and bakeries first; the towers' hotels too.
            Look::SkylineLuxe => &[(BusinessKind::GadgetShop, 4.0), (BusinessKind::Bakery, 2.0), (BusinessKind::Hotel, 2.0), (BusinessKind::FineDining, 4.0), (BusinessKind::Theatre, 3.0), (BusinessKind::Gym, 2.0), (BusinessKind::Bar, 2.0)],
            // [r4-leisure-places] The old town's theatre, inn-bar and supper
            // rooms; the suburbs' diners, pizza and bowling; the walled
            // quarter's noodle bars, stalls and karaoke.
            Look::Historic => &[(BusinessKind::Theatre, 4.0), (BusinessKind::FineDining, 3.0), (BusinessKind::Bar, 3.0), (BusinessKind::ComedyClub, 2.0)],
            Look::Suburban => &[(BusinessKind::Diner, 3.0), (BusinessKind::PizzaPlace, 3.0), (BusinessKind::FastFood, 2.0), (BusinessKind::BowlingAlley, 3.0), (BusinessKind::Cinema, 2.0), (BusinessKind::Gym, 2.0)],
            Look::Kowloon => &[(BusinessKind::NoodleBar, 4.0), (BusinessKind::StreetFood, 3.0), (BusinessKind::KaraokeBox, 3.0), (BusinessKind::Arcade, 2.0)],
            Look::Eco => &[(BusinessKind::BubbleTea, 3.0), (BusinessKind::Gym, 2.0)],
        }
    }

    /// [capsule] Whether the favoured trades are the only ones this look
    /// opens (when the market can carry any of them): the Capsule district
    /// is high tech only. Hotels for a queue of visitors and the trades the
    /// economy opens by pressure (car dealers and the like) still come.
    pub fn favours_only(self) -> bool {
        self == Look::Capsule
    }

    /// [r4-harbour] A tourist quarter: hotels go up twice as eagerly and on
    /// its lots first, and visitors shop there. The Tourist look and Harbour
    /// Pastel, which took its place on The Promenade.
    pub fn tourist_quarter(self) -> bool {
        matches!(self, Look::Tourist | Look::HarbourPastel)
    }

    /// Pull on the land value around each building of this look (radius m,
    /// weight), on top of what its land use already does.
    pub fn land_value(self) -> Option<(f32, f32)> {
        match self {
            Look::Eco => Some((140.0, 0.06)),
            Look::Historic => Some((120.0, 0.05)),
            Look::TechCampus => Some((120.0, 0.03)),
            Look::Capsule => Some((120.0, 0.04)),
            // [r4-harbour] A painted front lifts the land as Eco homes did.
            Look::HarbourPastel => Some((120.0, 0.04)),
            // [r4-solarpunk] Planted roofs lift the land as the Eco homes
            // they replace did.
            Look::SolarpunkGreen => Some((140.0, 0.06)),
            // [r4-glass] Between the Eco homes' lift and the Tech campus's,
            // which it replaces on Founders' Campus.
            Look::GlassCampus => Some((130.0, 0.05)),
            // [r4-skyline] The Eco homes' lift, which it replaces on Neo
            // Tokyo Heights.
            Look::SkylineLuxe => Some((140.0, 0.06)),
            // [r25-stories] Brownstone streets lift the land a little.
            Look::Empire => Some((120.0, 0.04)),
            _ => None,
        }
    }
}

/// A district: what the player painted and named, and its policies.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct District {
    /// Its value in the grid; never 0.
    pub id: u16,
    pub name: String,
    /// Index into [`COLORS`]: border and label colour.
    pub color: u8,
    #[serde(default)]
    pub residential: Option<ResidentialSpec>,
    #[serde(default)]
    pub commercial: Option<CommercialSpec>,
    /// Industry sub-zone the district's industrial land takes (an
    /// `industry_bias` that follows the district's cells).
    #[serde(default)]
    pub industry: Option<IndustryKind>,
    /// No upgrades, no decay of tier, no redevelopment: the district stays
    /// as it stands, and draws visitors for it.
    #[serde(default)]
    pub historic: bool,
    #[serde(default)]
    pub created_tick: u64,
    /// [supertall] Nothing new rises over this (m) here; `None` follows
    /// the city's limit.
    #[serde(default)]
    pub height_limit: Option<f32>,
    /// [stories] The district's story, which set the dials above; `None`
    /// is no story (nothing set) or, with dials set, a custom district
    /// from an older save whose dials no story has.
    #[serde(default)]
    pub story: Option<crate::stories::Story>,
    /// [stories] Its own taxes and levers (the story's to start with; the
    /// player fine-tunes them).
    #[serde(default)]
    pub policies: crate::stories::Policies,
    /// [stories] What the policies moved, today and yesterday.
    #[serde(default)]
    pub books: DistrictBooks,
    /// [r25-stories] Its landmark, in a story with a height limit (the
    /// story table's `Skyline::Landmark`): its biggest shop or hall, drawn as
    /// the story's landmark (`World::daily_landmarks`). Kept while it stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landmark: Option<crate::BuildingId>,
    /// [r25-stories] How readily malls go up here, set on a custom
    /// district (`World::set_district_mall_bias`): over the story's
    /// (`Story::mall_bias`). Picking a story clears it. The demo city's
    /// Eastworks keeps Foundry Row's 0.8 this way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mall_bias: Option<f32>,
    /// [r34-trees] The 'keep trees' dial (0..1): the share of its wild
    /// trees a development keeps outside its footprint, yard and drive
    /// (`World::set_district_keep_trees`); `None` follows the story, else
    /// the land use (`World::keep_trees_share`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_trees: Option<f32>,
}

/// [stories] A district's money from its policies, by policy (positive:
/// to the city; negative: the city paid), today and the whole of yesterday.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DistrictBooks {
    #[serde(default)]
    pub today: [f32; crate::stories::POLICIES],
    #[serde(default)]
    pub yesterday: [f32; crate::stories::POLICIES],
}

impl DistrictBooks {
    /// Levied (to the city) yesterday.
    pub fn levied_yesterday(&self) -> f32 {
        self.yesterday.iter().filter(|x| **x > 0.0).sum()
    }

    /// Paid out by the city yesterday.
    pub fn spent_yesterday(&self) -> f32 {
        -self.yesterday.iter().filter(|x| **x < 0.0).sum::<f32>()
    }

    pub fn roll(&mut self) {
        self.yesterday = self.today;
        self.today = [0.0; crate::stories::POLICIES];
    }
}

impl District {
    /// A new district with nothing set.
    pub fn new(id: u16, name: String, color: u8, tick: u64) -> District {
        District { id, name, color, residential: None, commercial: None, industry: None, historic: false, created_tick: tick, height_limit: None, story: None, policies: Default::default(), books: Default::default(), landmark: None, mall_bias: None, keep_trees: None }
    }

    /// The look a new building of `lu` gets here, if the district gives one.
    pub fn look_for(&self, lu: LandUse) -> Option<Look> {
        // [r4-oldstone] Historic is the Old Stone look, which builds the
        // nights out (the inns) and the works (the mill, the tannery, the
        // yards) too, not only homes and shops.
        if self.historic && matches!(lu, LandUse::Residential | LandUse::Commercial | LandUse::Entertainment | LandUse::Industrial) {
            return Some(Look::Historic);
        }
        match lu {
            LandUse::Residential => self.residential.map(|s| match s {
                ResidentialSpec::Kowloon => Look::Kowloon,
                ResidentialSpec::Suburban => Look::Suburban,
                ResidentialSpec::Eco => Look::Eco,
                ResidentialSpec::Capsule => Look::Capsule,
                ResidentialSpec::BrickSteel => Look::BrickSteel,
                ResidentialSpec::Lantern => Look::Lantern,
                ResidentialSpec::Garden => Look::Garden,
                ResidentialSpec::HarbourPastel => Look::HarbourPastel,
                ResidentialSpec::SolarpunkGreen => Look::SolarpunkGreen,
                ResidentialSpec::GlassCampus => Look::GlassCampus,
                ResidentialSpec::Patchwork => Look::Patchwork,
                ResidentialSpec::SkylineLuxe => Look::SkylineLuxe,
                ResidentialSpec::Empire => Look::Empire,
            }),
            // Nightlife on a strip or in a market takes the street's look.
            LandUse::Commercial | LandUse::Entertainment => self.commercial.and_then(|s| match s {
                CommercialSpec::NeonStrip => Some(Look::NeonStrip),
                CommercialSpec::NightMarket => Some(Look::NightMarket),
                CommercialSpec::TechCampus if lu == LandUse::Commercial => Some(Look::TechCampus),
                CommercialSpec::Tourist if lu == LandUse::Commercial => Some(Look::Tourist),
                // Nights out under a dome too.
                CommercialSpec::Capsule => Some(Look::Capsule),
                // [r4-brick] The pub and the union hall are the nights out.
                CommercialSpec::BrickSteel => Some(Look::BrickSteel),
                CommercialSpec::Lantern => Some(Look::Lantern),
                // [garden] A parade, a café, a garden centre; nights out
                // keep the land use's own looks.
                CommercialSpec::Garden if lu == LandUse::Commercial => Some(Look::Garden),
                // [r4-harbour] Cafés, shacks and the hotels' bars too.
                CommercialSpec::HarbourPastel => Some(Look::HarbourPastel),
                // [r4-solarpunk] The repair café is the night out too.
                CommercialSpec::SolarpunkGreen => Some(Look::SolarpunkGreen),
                // [r4-glass] The quad's café and the sheds' bars too.
                CommercialSpec::GlassCampus => Some(Look::GlassCampus),
                // [r4-patchwork] The shebeen is the night out.
                CommercialSpec::Patchwork => Some(Look::Patchwork),
                // [r4-skyline] The strip's nights out too: the mall's and
                // the boutique row's bars.
                CommercialSpec::SkylineLuxe => Some(Look::SkylineLuxe),
                // [r25-stories] The diner and the bars are the nights out.
                CommercialSpec::Empire => Some(Look::Empire),
                _ => None,
            }),
            // [r4-brick] Brick & Steel builds its works in brick too.
            LandUse::Industrial if self.residential == Some(ResidentialSpec::BrickSteel) || self.commercial == Some(CommercialSpec::BrickSteel) => Some(Look::BrickSteel),
            // [lantern] The lanes' small industry: workshops and kitchens.
            LandUse::Industrial if self.commercial == Some(CommercialSpec::Lantern) => Some(Look::Lantern),
            // [r4-harbour] The front's small industry: fish market and net sheds.
            LandUse::Industrial if self.commercial == Some(CommercialSpec::HarbourPastel) => Some(Look::HarbourPastel),
            // [r4-solarpunk] Vertical farms, greenhouse rows, the bike depot
            // (farms keep their farmsteads: `nd_procgen::buildings::choose`).
            LandUse::Industrial if self.commercial == Some(CommercialSpec::SolarpunkGreen) => Some(Look::SolarpunkGreen),
            // [r4-glass] The campus's: research labs and server halls.
            LandUse::Industrial if self.commercial == Some(CommercialSpec::GlassCampus) => Some(Look::GlassCampus),
            // [r4-patchwork] The scrap yard and the lean-to workshops.
            LandUse::Industrial if self.commercial == Some(CommercialSpec::Patchwork) => Some(Look::Patchwork),
            // [r25-empireind] New York's light industry: brick warehouses with
            // loading docks, the food market, makers' lofts, the studio block.
            LandUse::Industrial if self.commercial == Some(CommercialSpec::Empire) => Some(Look::Empire),
            _ => None,
        }
    }

    /// [stories] Set the story: its architecture, height limit and
    /// policies replace the district's (`None`: no story, nothing set but
    /// the height limit, which stays).
    pub fn apply_story(&mut self, story: Option<crate::stories::Story>) {
        self.story = story;
        self.mall_bias = None;
        match story {
            Some(s) => {
                let p = s.preset();
                self.residential = p.residential;
                self.commercial = p.commercial;
                self.industry = p.industry;
                self.historic = p.historic;
                self.height_limit = p.height_limit;
                self.policies = p.policies;
            }
            None => {
                self.residential = None;
                self.commercial = None;
                self.industry = None;
                self.historic = false;
                self.policies = Default::default();
            }
        }
    }

    /// [stories] A custom district: building-type dials no story has (an
    /// older save's, or set through the API).
    pub fn is_custom(&self) -> bool {
        self.story.is_none() && (self.residential.is_some() || self.commercial.is_some() || self.industry.is_some() || self.historic)
    }

    /// [stories] The story's name, "Custom" or "No story".
    pub fn story_label(&self) -> &'static str {
        match self.story {
            Some(s) => s.label(),
            None if self.is_custom() => "Custom",
            None => "No story",
        }
    }

    /// One line of what the district's policies are, for lists.
    pub fn policy_label(&self) -> String {
        if let Some(s) = self.story {
            return s.label().to_string();
        }
        if !self.is_custom() {
            return "No story".to_string();
        }
        let mut parts: Vec<String> = Vec::new();
        if let Some(r) = self.residential {
            parts.push(r.label().to_string());
        }
        if let Some(c) = self.commercial {
            parts.push(c.label().to_string());
        }
        if let Some(i) = self.industry {
            parts.push(i.label().to_string());
        }
        if self.historic {
            parts.push("Historic".to_string());
        }
        format!("Custom: {}", parts.join(", "))
    }

    /// Draws visitors in its own right: a landmark district.
    pub fn is_landmark(&self) -> bool {
        self.historic || matches!(self.commercial, Some(CommercialSpec::NeonStrip | CommercialSpec::NightMarket | CommercialSpec::Tourist | CommercialSpec::Lantern | CommercialSpec::HarbourPastel | CommercialSpec::SkylineLuxe))
    }
}

/// Border and label colours (linear RGB, a little over 1 to glow).
pub const COLORS: [[f32; 3]; 10] = [
    [1.4, 0.25, 0.9],
    [0.2, 1.2, 1.4],
    [1.4, 0.9, 0.15],
    [0.4, 1.4, 0.35],
    [1.4, 0.35, 0.3],
    [0.55, 0.5, 1.5],
    [1.3, 1.3, 1.3],
    [1.4, 0.55, 0.15],
    [0.2, 1.4, 0.8],
    [1.2, 0.3, 0.55],
];

/// District names drawn from when the player does not give one.
const NAMES_A: [&str; 16] = ["Lantern", "Chrome", "Neon", "Jade", "Copper", "Signal", "Static", "Velvet", "Iron", "Paper", "Glass", "Harbour", "Ember", "Silk", "Cobalt", "Monsoon"];
const NAMES_B: [&str; 12] = ["Row", "Heights", "Quarter", "Flats", "Gardens", "Market", "Reach", "Commons", "Wharf", "Terraces", "Cross", "Hollow"];

/// A name for the `n`th district of a city with `seed`, deterministic.
pub fn default_name(seed: u64, n: u16) -> String {
    let h = crate::hash::quick(seed, n as u64);
    let a = NAMES_A[((h >> 7) % NAMES_A.len() as u64) as usize];
    let b = NAMES_B[((h >> 29) % NAMES_B.len() as u64) as usize];
    format!("{a} {b}")
}

/// The district raster. `ids[row * cols + col]`, row 0 at the smallest y.
///
/// [r24-tiles] The start map's square of cells (`HALF` round the centre)
/// is always in it; with land bought the grid grows out by whole cells on
/// any side (`col0` columns west of the start map's first, `row0` rows
/// south of its first), so every cell of the start map keeps its place
/// and its centre to the bit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(into = "SavedGrid", from = "SavedGrid")]
pub struct DistrictGrid {
    pub cols: u32,
    pub rows: u32,
    /// [r24-tiles] Columns grown out west of the start map's first.
    pub col0: u32,
    /// [r24-tiles] Rows grown out south of the start map's first.
    pub row0: u32,
    pub ids: Vec<u16>,
}

/// [r24-tiles] Cells a loaded or grown grid may hold at most (a corrupt
/// save's sizes are not trusted): a 32 km square.
const MAX_CELLS: u64 = 2000 * 2000;

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// The grid as saved: runs of (id, count).
#[derive(Clone, Serialize, Deserialize)]
struct SavedGrid {
    cols: u32,
    rows: u32,
    /// [r24-tiles] Left out while the grid is the start map's, so such a
    /// save reads as it always did.
    #[serde(default, skip_serializing_if = "is_zero")]
    col0: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    row0: u32,
    runs: Vec<(u16, u32)>,
}

impl From<DistrictGrid> for SavedGrid {
    fn from(g: DistrictGrid) -> Self {
        let mut runs: Vec<(u16, u32)> = Vec::new();
        for &id in &g.ids {
            match runs.last_mut() {
                Some((last, n)) if *last == id => *n += 1,
                _ => runs.push((id, 1)),
            }
        }
        SavedGrid { cols: g.cols, rows: g.rows, col0: g.col0, row0: g.row0, runs }
    }
}

impl From<SavedGrid> for DistrictGrid {
    fn from(s: SavedGrid) -> Self {
        let start = DistrictGrid::default();
        // A save whose grid does not hold the start map's square where it
        // belongs (or is absurdly big: corrupt) loads empty rather than
        // misplacing every district. [r24-tiles] A grid grown over bought
        // land loads as saved.
        let holds_start = s.col0 as u64 + start.cols as u64 <= s.cols as u64 && s.row0 as u64 + start.rows as u64 <= s.rows as u64;
        if !holds_start || s.cols as u64 * s.rows as u64 > MAX_CELLS {
            return start;
        }
        let mut g = DistrictGrid { cols: s.cols, rows: s.rows, col0: s.col0, row0: s.row0, ids: vec![0; (s.cols * s.rows) as usize] };
        let mut i = 0usize;
        for (id, n) in s.runs {
            for _ in 0..n {
                if i < g.ids.len() {
                    g.ids[i] = id;
                }
                i += 1;
            }
        }
        g
    }
}

impl Default for DistrictGrid {
    fn default() -> Self {
        let n = ((2.0 * HALF) / CELL).ceil() as u32;
        Self { cols: n, rows: n, col0: 0, row0: 0, ids: vec![0; (n * n) as usize] }
    }
}

impl DistrictGrid {
    /// Column (from the grid's first) whose cells hold `x`; may be out of
    /// range. The start map's own arithmetic, then whole cells.
    fn col_at(&self, x: f32) -> i64 {
        ((x + HALF) / CELL).floor() as i64 + self.col0 as i64
    }

    fn row_at(&self, y: f32) -> i64 {
        ((y + HALF) / CELL).floor() as i64 + self.row0 as i64
    }

    /// Cell holding `p`, if on the grid.
    pub fn cell_of(&self, p: Vec2) -> Option<(u32, u32)> {
        let (c, r) = (self.col_at(p.x), self.row_at(p.y));
        (c >= 0 && r >= 0 && c < self.cols as i64 && r < self.rows as i64).then_some((c as u32, r as u32))
    }

    /// Lowest corner of cell (col, row). Worked from the start map's first
    /// cell in whole cells, so the start map's corners never move.
    pub fn corner(&self, col: u32, row: u32) -> Vec2 {
        let (c, r) = (col as i64 - self.col0 as i64, row as i64 - self.row0 as i64);
        Vec2::new(-HALF + c as f32 * CELL, -HALF + r as f32 * CELL)
    }

    /// Centre of cell (col, row).
    pub fn center(&self, col: u32, row: u32) -> Vec2 {
        let (c, r) = (col as i64 - self.col0 as i64, row as i64 - self.row0 as i64);
        Vec2::new(-HALF + (c as f32 + 0.5) * CELL, -HALF + (r as f32 + 0.5) * CELL)
    }

    /// [r24-tiles] Lowest and highest corner the grid covers.
    pub fn bounds(&self) -> (Vec2, Vec2) {
        (self.corner(0, 0), self.corner(self.cols, self.rows))
    }

    /// [r24-tiles] Grow the grid by whole cells to cover `lo`..`hi` (it
    /// never shrinks). Every cell keeps its id and its place. Whether it grew.
    pub fn grow_to(&mut self, lo: Vec2, hi: Vec2) -> bool {
        let need = |v: f32| v.max(0.0).ceil() as u32;
        let add_w = need((-HALF - lo.x) / CELL).saturating_sub(self.col0);
        let add_s = need((-HALF - lo.y) / CELL).saturating_sub(self.row0);
        let (east, north) = (self.cols - self.col0, self.rows - self.row0);
        let new_east = east.max(need((hi.x + HALF) / CELL));
        let new_north = north.max(need((hi.y + HALF) / CELL));
        let (cols, rows) = (self.col0 + add_w + new_east, self.row0 + add_s + new_north);
        if (cols == self.cols && rows == self.rows) || cols as u64 * rows as u64 > MAX_CELLS {
            return false;
        }
        let mut ids = vec![0u16; (cols * rows) as usize];
        for r in 0..self.rows {
            let from = (r * self.cols) as usize;
            let to = ((r + add_s) * cols + add_w) as usize;
            ids[to..to + self.cols as usize].copy_from_slice(&self.ids[from..from + self.cols as usize]);
        }
        *self = DistrictGrid { cols, rows, col0: self.col0 + add_w, row0: self.row0 + add_s, ids };
        true
    }

    pub fn get(&self, col: u32, row: u32) -> u16 {
        self.ids[(row * self.cols + col) as usize]
    }

    /// District id at a point (0 = none).
    pub fn at(&self, p: Vec2) -> u16 {
        self.cell_of(p).map_or(0, |(c, r)| self.get(c, r))
    }

    /// Set every cell whose centre is within `radius` of `center` to `id`
    /// (0 erases). Returns the cells changed.
    pub fn paint_circle(&mut self, center: Vec2, radius: f32, id: u16) -> usize {
        self.paint_circle_on(center, radius, id, |_| true)
    }

    /// [r24-tiles] [`paint_circle`](Self::paint_circle), only on cells whose
    /// centre `keep` takes (the city's land).
    pub fn paint_circle_on(&mut self, center: Vec2, radius: f32, id: u16, keep: impl Fn(Vec2) -> bool) -> usize {
        let r = radius.max(CELL * 0.5);
        self.paint_where(center - Vec2::splat(r), center + Vec2::splat(r), id, |p| p.distance_squared(center) <= r * r && keep(p))
    }

    /// Set every cell whose centre is inside `poly` to `id`.
    pub fn paint_polygon(&mut self, poly: &[Vec2], id: u16) -> usize {
        self.paint_polygon_on(poly, id, |_| true)
    }

    /// [r24-tiles] [`paint_polygon`](Self::paint_polygon), only on cells
    /// whose centre `keep` takes.
    pub fn paint_polygon_on(&mut self, poly: &[Vec2], id: u16, keep: impl Fn(Vec2) -> bool) -> usize {
        if poly.len() < 3 {
            return 0;
        }
        let lo = poly.iter().fold(Vec2::splat(f32::MAX), |a, p| a.min(*p));
        let hi = poly.iter().fold(Vec2::splat(f32::MIN), |a, p| a.max(*p));
        self.paint_where(lo, hi, id, |p| point_in_polygon(p, poly) && keep(p))
    }

    fn paint_where(&mut self, lo: Vec2, hi: Vec2, id: u16, inside: impl Fn(Vec2) -> bool) -> usize {
        let to_c = |x: f32| self.col_at(x).clamp(0, self.cols as i64 - 1) as u32;
        let to_r = |y: f32| self.row_at(y).clamp(0, self.rows as i64 - 1) as u32;
        let (c0, c1, r0, r1) = (to_c(lo.x), to_c(hi.x), to_r(lo.y), to_r(hi.y));
        let mut changed = 0;
        for r in r0..=r1 {
            for c in c0..=c1 {
                let i = (r * self.cols + c) as usize;
                if self.ids[i] != id && inside(self.center(c, r)) {
                    self.ids[i] = id;
                    changed += 1;
                }
            }
        }
        changed
    }

    /// Replace every cell of `id` (removing a district).
    pub fn clear_id(&mut self, id: u16) -> usize {
        let mut n = 0;
        for x in self.ids.iter_mut().filter(|x| **x == id) {
            *x = 0;
            n += 1;
        }
        n
    }

    /// Cells, summed centre and bounding box of each id, in one pass.
    pub fn extents(&self) -> std::collections::BTreeMap<u16, Extent> {
        let mut out: std::collections::BTreeMap<u16, Extent> = std::collections::BTreeMap::new();
        for r in 0..self.rows {
            for c in 0..self.cols {
                let id = self.get(c, r);
                if id == 0 {
                    continue;
                }
                let p = self.center(c, r);
                let e = out.entry(id).or_insert(Extent { cells: 0, sum: Vec2::ZERO, lo: p, hi: p });
                e.cells += 1;
                e.sum += p;
                e.lo = e.lo.min(p);
                e.hi = e.hi.max(p);
            }
        }
        out
    }

    /// Every cell edge with a district on at least one side and something
    /// else on the other: the borders, as (a, b, id inside). An edge between
    /// two districts is listed once for each, so each draws its own colour.
    pub fn borders(&self) -> Vec<(Vec2, Vec2, u16)> {
        let mut out = Vec::new();
        let corner = |c: u32, r: u32| self.corner(c, r);
        for r in 0..self.rows {
            for c in 0..self.cols {
                let id = self.get(c, r);
                if id == 0 {
                    continue;
                }
                let left = if c == 0 { 0 } else { self.get(c - 1, r) };
                let right = if c + 1 >= self.cols { 0 } else { self.get(c + 1, r) };
                let down = if r == 0 { 0 } else { self.get(c, r - 1) };
                let up = if r + 1 >= self.rows { 0 } else { self.get(c, r + 1) };
                if left != id {
                    out.push((corner(c, r), corner(c, r + 1), id));
                }
                if right != id {
                    out.push((corner(c + 1, r), corner(c + 1, r + 1), id));
                }
                if down != id {
                    out.push((corner(c, r), corner(c + 1, r), id));
                }
                if up != id {
                    out.push((corner(c, r + 1), corner(c + 1, r + 1), id));
                }
            }
        }
        out
    }
}

/// Where a district lies: its cells, their centre and bounds.
#[derive(Clone, Copy, Debug)]
pub struct Extent {
    pub cells: u32,
    pub sum: Vec2,
    pub lo: Vec2,
    pub hi: Vec2,
}

impl Extent {
    pub fn centroid(&self) -> Vec2 {
        self.sum / self.cells.max(1) as f32
    }

    pub fn area_m2(&self) -> f32 {
        self.cells as f32 * CELL * CELL
    }
}

/// Every district and the map of where they are.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Districts {
    pub list: Vec<District>,
    pub grid: DistrictGrid,
    #[serde(default)]
    pub next_id: u16,
    /// Bumped on every change, so the renderer redraws the layer only then.
    #[serde(skip)]
    pub version: u64,
    /// [r25-stories] The city story (Harvey 2026-12-01: "when we make a new
    /// game we can pick a 'city story' ... every region is in that district
    /// story unless we explicitly create a new district"): a district with
    /// id 0 over every cell no painted district holds, with the story's
    /// dials, height limit and policies (city-wide, in the budget as its own
    /// row). `None`: no story, the plain city (every save from before).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub city: Option<District>,
    /// [r25-stories] The player has picked a city story or been offered
    /// one: a new game sets it; an older save offers the choice once on load.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub city_story_asked: bool,
}

impl Districts {
    pub fn get(&self, id: u16) -> Option<&District> {
        self.list.iter().find(|d| d.id == id)
    }

    pub fn get_mut(&mut self, id: u16) -> Option<&mut District> {
        self.list.iter_mut().find(|d| d.id == id)
    }

    /// The district at a point (a painted one: `None` outside them).
    pub fn at(&self, p: Vec2) -> Option<&District> {
        match self.grid.at(p) {
            0 => None,
            id => self.get(id),
        }
    }

    /// [r25-stories] The district whose story holds at a point: the painted
    /// one, else the city story's (`None`: no story there). What the sim and
    /// the drawing read for looks, policies, limits and kits.
    pub fn story_at(&self, p: Vec2) -> Option<&District> {
        match self.grid.at(p) {
            0 => self.city.as_ref(),
            id => self.get(id),
        }
    }

    /// [r25-stories] A district by id, the city story's being 0.
    pub fn get_story(&self, id: u16) -> Option<&District> {
        if id == 0 { self.city.as_ref() } else { self.get(id) }
    }

    pub fn get_story_mut(&mut self, id: u16) -> Option<&mut District> {
        if id == 0 { self.city.as_mut() } else { self.get_mut(id) }
    }

    /// [r25-stories] Every district and the city story's.
    pub fn all(&self) -> impl Iterator<Item = &District> {
        self.list.iter().chain(self.city.iter())
    }

    pub fn all_mut(&mut self) -> impl Iterator<Item = &mut District> {
        self.list.iter_mut().chain(self.city.iter_mut())
    }

    /// [r25-stories] The city's story (`None`: no story, the plain city).
    pub fn city_story(&self) -> Option<crate::stories::Story> {
        self.city.as_ref().and_then(|d| d.story)
    }

    /// [r25-stories] Set the city story: its dials, height limit and
    /// policies over the whole city outside the painted districts; `None`
    /// back to the plain city. Its books and landmark carry over a change.
    /// Applies to what is built from now on (standing buildings keep their
    /// look until rebuilt).
    pub fn set_city_story(&mut self, story: Option<crate::stories::Story>) {
        match story {
            None => self.city = None,
            Some(s) => {
                let mut d = self.city.take().unwrap_or_else(|| District::new(0, String::new(), 6, 0));
                d.name = format!("City ({})", s.label());
                d.apply_story(Some(s));
                self.city = Some(d);
            }
        }
        self.city_story_asked = true;
        self.version += 1;
    }

    /// By id (as a number or string) or by name, case-insensitive.
    pub fn find(&self, key: &str) -> Option<u16> {
        if let Ok(n) = key.trim().parse::<u16>() {
            if self.get(n).is_some() {
                return Some(n);
            }
        }
        self.list.iter().find(|d| d.name.eq_ignore_ascii_case(key.trim())).map(|d| d.id)
    }

    /// A new, empty district. `None` once [`MAX_DISTRICTS`] exist.
    pub fn create(&mut self, name: Option<String>, seed: u64, tick: u64) -> Option<u16> {
        if self.list.len() >= MAX_DISTRICTS {
            return None;
        }
        self.next_id = self.next_id.max(self.list.iter().map(|d| d.id).max().unwrap_or(0)) + 1;
        let id = self.next_id;
        let name = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| default_name(seed, id));
        self.list.push(District::new(id, name, ((id - 1) as usize % COLORS.len()) as u8, tick));
        self.version += 1;
        Some(id)
    }

    /// Remove a district and erase its cells.
    pub fn remove(&mut self, id: u16) -> bool {
        let before = self.list.len();
        self.list.retain(|d| d.id != id);
        self.grid.clear_id(id);
        self.version += 1;
        self.list.len() != before
    }

    /// Paint by brush (`id` 0 erases). Districts left with no cells are
    /// kept: the player may paint them again; `prune` drops them.
    pub fn paint_circle(&mut self, center: Vec2, radius: f32, id: u16) -> usize {
        self.paint_circle_on(center, radius, id, |_| true)
    }

    pub fn paint_polygon(&mut self, poly: &[Vec2], id: u16) -> usize {
        self.paint_polygon_on(poly, id, |_| true)
    }

    /// [r24-tiles] Paint by brush only where `keep` holds (the city's land).
    pub fn paint_circle_on(&mut self, center: Vec2, radius: f32, id: u16, keep: impl Fn(Vec2) -> bool) -> usize {
        let n = self.grid.paint_circle_on(center, radius, id, keep);
        if n > 0 {
            self.version += 1;
        }
        n
    }

    /// [r24-tiles] Paint a polygon only where `keep` holds.
    pub fn paint_polygon_on(&mut self, poly: &[Vec2], id: u16, keep: impl Fn(Vec2) -> bool) -> usize {
        let n = self.grid.paint_polygon_on(poly, id, keep);
        if n > 0 {
            self.version += 1;
        }
        n
    }

    /// [r24-tiles] Grow the grid to cover `lo`..`hi` (land bought), every
    /// district cell kept where it was. Whether it grew.
    pub fn grow_to(&mut self, lo: Vec2, hi: Vec2) -> bool {
        let grew = self.grid.grow_to(lo, hi);
        if grew {
            self.version += 1;
        }
        grew
    }

    /// [stories] Districts from a save before stories: those whose dials
    /// are exactly a story's take it (their height limit kept, the story's
    /// policies to start with); the rest stay custom, or no story when
    /// nothing was set. Run on every load: it only touches districts with
    /// no story whose dials match one, which a loaded custom one never does.
    /// [r4-brick] A district with a story whose looks changed since the
    /// save (a story that got its own look) takes the story's new ones.
    pub fn adopt_stories(&mut self) -> usize {
        let mut n = 0;
        for d in self.list.iter_mut().filter(|d| d.story.is_none()) {
            if let Some(s) = crate::stories::Story::matching(d) {
                let height = d.height_limit;
                d.apply_story(Some(s));
                d.height_limit = height;
                n += 1;
            }
        }
        // [r4-brick] A story that got its own look since the save (Foundry
        // Row's Brick & Steel, Lantern Lanes' Lantern Alley): the district takes the story's building
        // types now; its policies and height limit stay the player's.
        for d in self.list.iter_mut() {
            if let Some(s) = d.story.filter(|s| !s.fits(d)) {
                let p = s.preset();
                // [r25-stories] A Foundry Row district (its works dials, or
                // the Brick & Steel ones) became the Empire District, a
                // different story: no pollution levy (it has no works to
                // levy) and air rights on; every other dial the player set
                // (rent support, grants, rates, levies) and the height limit
                // stay the player's.
                let replaced = s == crate::stories::Story::EmpireDistrict && d.industry == Some(IndustryKind::Manufacturing);
                d.residential = p.residential;
                d.commercial = p.commercial;
                d.industry = p.industry;
                d.historic = p.historic;
                if replaced {
                    d.policies.pollution_levy = p.policies.pollution_levy;
                    d.policies.air_rights = p.policies.air_rights;
                }
                n += 1;
            }
        }
        for d in self.list.iter_mut().chain(self.city.iter_mut()) {
            d.policies = d.policies.clamped();
        }
        if n > 0 {
            self.version += 1;
        }
        n
    }

    /// [stories] The policies of the district at `p`, when any is set.
    pub fn policies_at(&self, p: Vec2) -> Option<(u16, crate::stories::Policies)> {
        // [r25-stories] the city story's outside the districts
        self.story_at(p).filter(|d| !d.policies.is_none()).map(|d| (d.id, d.policies))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brush_paints_and_erases() {
        let mut d = Districts::default();
        let id = d.create(None, 7, 0).unwrap();
        let n = d.paint_circle(Vec2::new(100.0, 50.0), 40.0, id);
        assert!(n > 15, "a 40 m brush covers some cells: {n}");
        assert_eq!(d.at(Vec2::new(100.0, 50.0)).map(|x| x.id), Some(id));
        assert!(d.at(Vec2::new(300.0, 50.0)).is_none());
        // Painting the same again changes nothing.
        assert_eq!(d.paint_circle(Vec2::new(100.0, 50.0), 40.0, id), 0);
        d.paint_circle(Vec2::new(100.0, 50.0), 10.0, 0);
        assert!(d.at(Vec2::new(100.0, 50.0)).is_none());
    }

    #[test]
    fn polygon_fill_and_area() {
        let mut d = Districts::default();
        let id = d.create(Some("Old Town".into()), 1, 0).unwrap();
        let sq = [Vec2::new(0.0, 0.0), Vec2::new(160.0, 0.0), Vec2::new(160.0, 160.0), Vec2::new(0.0, 160.0)];
        assert_eq!(d.paint_polygon(&sq, id), 100);
        let ext = d.grid.extents();
        let e = ext[&id];
        assert_eq!(e.cells, 100);
        assert!((e.area_m2() - 160.0 * 160.0).abs() < 1.0);
        assert!(e.centroid().distance(Vec2::new(80.0, 80.0)) < 1.0);
        // A closed square has 4 * 10 border edges.
        assert_eq!(d.grid.borders().len(), 40);
        assert_eq!(d.find("old town"), Some(id));
    }

    #[test]
    fn grid_round_trips_through_ron_compactly() {
        let mut d = Districts::default();
        let a = d.create(None, 3, 0).unwrap();
        let b = d.create(None, 3, 0).unwrap();
        d.paint_circle(Vec2::new(-200.0, 0.0), 60.0, a);
        d.paint_circle(Vec2::new(200.0, 30.0), 90.0, b);
        let text = ron::to_string(&d).unwrap();
        assert!(text.len() < 8_000, "run-length encoded: {} bytes", text.len());
        let back: Districts = ron::from_str(&text).unwrap();
        assert_eq!(back.grid, d.grid);
        assert_eq!(back.list.len(), 2);
        assert_ne!(back.list[0].name, "");
    }

    #[test]
    fn looks_follow_policies() {
        let mut d = Districts::default();
        let id = d.create(None, 1, 0).unwrap();
        let dist = d.get_mut(id).unwrap();
        dist.residential = Some(ResidentialSpec::Kowloon);
        dist.commercial = Some(CommercialSpec::TechCampus);
        assert_eq!(dist.look_for(LandUse::Residential), Some(Look::Kowloon));
        assert_eq!(dist.look_for(LandUse::Commercial), Some(Look::TechCampus));
        assert_eq!(dist.look_for(LandUse::Entertainment), None);
        assert_eq!(dist.look_for(LandUse::Industrial), None);
        dist.historic = true;
        assert_eq!(dist.look_for(LandUse::Residential), Some(Look::Historic));
        // Kowloon builds cheap and tall, suburbs low, night markets low.
        assert_eq!(Look::Kowloon.tier(Tier::High), Tier::Mid);
        assert!(Look::Kowloon.floors(4, 3) > 4);
        assert!(Look::Suburban.floors(9, 20) <= 3);
        assert!(Look::NightMarket.floors(6, 20) <= 2);
        assert_eq!(Look::TechCampus.tier(Tier::Mid), Tier::High);
    }

    /// [capsule] The Capsule spec gives the Capsule look to homes, shops and
    /// nights out; it is never cheap, keeps tall buildings tall, parses from
    /// the API's keys, and a district saved before it existed still loads.
    #[test]
    fn capsule_look_and_old_saves() {
        let mut d = Districts::default();
        let id = d.create(None, 1, 0).unwrap();
        let dist = d.get_mut(id).unwrap();
        dist.residential = Some(ResidentialSpec::Capsule);
        dist.commercial = Some(CommercialSpec::Capsule);
        for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment] {
            assert_eq!(dist.look_for(lu), Some(Look::Capsule));
        }
        assert_eq!(dist.look_for(LandUse::Industrial), None);
        assert_eq!(Look::Capsule.tier(Tier::Low), Tier::Mid);
        assert_eq!(Look::Capsule.tier(Tier::High), Tier::High);
        assert_eq!(Look::Capsule.floors(30, 40), 30);
        assert!(Look::Capsule.favours_only() && !Look::TechCampus.favours_only());
        assert_eq!(ResidentialSpec::parse("capsule"), Some(ResidentialSpec::Capsule));
        assert_eq!(CommercialSpec::parse("Capsule"), Some(CommercialSpec::Capsule));
        assert_eq!(Look::ALL[Look::Capsule.index()], Look::Capsule);
        // An old district, as saved, round trips; a new one too.
        let old = "(id: 3, name: \"Jade Row\", color: 2, residential: Some(Eco), commercial: Some(Tourist), industry: None, historic: false)";
        let back: District = ron::from_str(old).expect("old district loads");
        assert_eq!(back.residential, Some(ResidentialSpec::Eco));
        let text = ron::to_string(&*dist).unwrap();
        let again: District = ron::from_str(&text).unwrap();
        assert_eq!(again.residential, Some(ResidentialSpec::Capsule));
        assert_eq!(ron::from_str::<Look>("Historic").unwrap(), Look::Historic);
        assert_eq!(ron::from_str::<Look>("Capsule").unwrap(), Look::Capsule);
    }

    /// [r4-brick] Brick & Steel gives its look to homes, shops, nights out
    /// and the works and keeps the district low (a custom district since
    /// Foundry Row became the Empire District). [r25-stories] A Foundry Row
    /// district saved before (its works dials, or the Brick & Steel ones)
    /// loads as the Empire District: its looks, no industry, no pollution
    /// levy and air rights on; the player's other dials (here a tuned rent
    /// support and heritage grant) and height limit kept.
    #[test]
    fn brick_steel_look_and_old_foundry_row() {
        use crate::stories::Story;
        let mut d = Districts::default();
        let id = d.create(None, 1, 0).unwrap();
        let dist = d.get_mut(id).unwrap();
        dist.residential = Some(ResidentialSpec::BrickSteel);
        dist.commercial = Some(CommercialSpec::BrickSteel);
        for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment, LandUse::Industrial] {
            assert_eq!(dist.look_for(lu), Some(Look::BrickSteel), "{lu:?}");
        }
        assert_eq!(Look::BrickSteel.floors(30, 40), 10);
        assert_eq!(Look::BrickSteel.floors(3, 2), 3);
        assert_eq!(ResidentialSpec::parse("brick_steel"), Some(ResidentialSpec::BrickSteel));
        assert_eq!(CommercialSpec::parse("Brick & Steel"), Some(CommercialSpec::BrickSteel));
        assert_eq!(Look::ALL[Look::BrickSteel.index()], Look::BrickSteel);
        // The Empire District: its looks for homes, shops, nights out and
        // [r25-empireind] its light works, no industry sub-zone, air rights on.
        let e = d.create(None, 3, 0).unwrap();
        let ed = d.get_mut(e).unwrap();
        ed.apply_story(Some(Story::EmpireDistrict));
        for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment, LandUse::Industrial] {
            assert_eq!(ed.look_for(lu), Some(Look::Empire), "{lu:?}");
        }
        assert_eq!(ed.industry, None);
        assert!(ed.policies.air_rights && ed.policies.pollution_levy == 0.0);
        assert_eq!(Story::EmpireDistrict.def().factors.industry, crate::story_defs::IndustryPolicy::Light);
        assert_eq!(Look::ALL[Look::Empire.index()], Look::Empire);
        // Other districts' works keep no look.
        let other = d.create(None, 2, 0).unwrap();
        d.get_mut(other).unwrap().apply_story(Some(Story::Capsule));
        assert_eq!(d.get(other).unwrap().look_for(LandUse::Industrial), None);
        // As saved before the Brick & Steel look (manufacturing alone) and
        // with it: both Foundry Row, both load as the Empire District.
        for old in [
            "(id: 3, name: \"Eastworks\", color: 2, residential: None, commercial: None, industry: Some(Manufacturing), historic: false, height_limit: Some(30.0), story: Some(FoundryRow), policies: (pollution_levy: 0.12, rent_support: 0.17, heritage_grant: 25.0))",
            "(id: 3, name: \"Eastworks\", color: 2, residential: Some(BrickSteel), commercial: Some(BrickSteel), industry: Some(Manufacturing), historic: false, height_limit: Some(30.0), story: Some(FoundryRow), policies: (pollution_levy: 0.12, rent_support: 0.17, heritage_grant: 25.0))",
        ] {
            let back: District = ron::from_str(old).expect("old district loads");
            let mut ds = Districts::default();
            ds.list.push(back);
            assert_eq!(ds.adopt_stories(), 1);
            let got = &ds.list[0];
            assert_eq!(got.story, Some(Story::EmpireDistrict));
            assert!(Story::EmpireDistrict.fits(got));
            assert_eq!(got.residential, Some(ResidentialSpec::Empire));
            assert_eq!(got.industry, None);
            assert_eq!(got.height_limit, Some(30.0));
            assert_eq!(got.policies.pollution_levy, 0.0);
            assert!(got.policies.air_rights);
            assert_eq!((got.policies.rent_support, got.policies.heritage_grant), (0.17, 25.0), "the player's dials are kept");
            // Run again (every load): nothing more to do.
            assert_eq!(ds.adopt_stories(), 0);
        }
        assert_eq!(Story::parse("Foundry Row"), Some(Story::EmpireDistrict));
        assert_eq!(Story::parse("empire_district"), Some(Story::EmpireDistrict));
    }

    /// [lantern] The Lantern spec gives Lantern Alley to homes, shops,
    /// nights out and (the one look that does) small industry; it keeps to
    /// two to five storeys and never builds a high-tier tower. A Lantern
    /// Lanes district saved while the story still borrowed the night
    /// market's look takes its own on load, keeping its height limit and
    /// policies; other stories' districts are left as they were.
    #[test]
    fn lantern_look_and_old_lantern_lanes_saves() {
        use crate::stories::Story;
        let mut d = Districts::default();
        let id = d.create(None, 1, 0).unwrap();
        let dist = d.get_mut(id).unwrap();
        dist.apply_story(Some(Story::LanternLanes));
        for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment, LandUse::Industrial] {
            assert_eq!(dist.look_for(lu), Some(Look::Lantern), "{lu:?}");
        }
        assert_eq!(dist.look_for(LandUse::Civic), None);
        assert_eq!(Look::Lantern.tier(Tier::High), Tier::Mid);
        assert_eq!(Look::Lantern.tier(Tier::Low), Tier::Low);
        assert_eq!(Look::Lantern.floors(1, 1), 2);
        assert_eq!(Look::Lantern.floors(12, 30), 5);
        assert_eq!(Look::ALL[Look::Lantern.index()], Look::Lantern);
        assert_eq!(ResidentialSpec::parse("lantern_alley"), Some(ResidentialSpec::Lantern));
        assert_eq!(CommercialSpec::parse("Lantern Alley"), Some(CommercialSpec::Lantern));
        // Only a Lantern district dresses its industry.
        let mut wq = District { id: 9, ..dist.clone() };
        wq.apply_story(Some(Story::WalledQuarter));
        assert_eq!(wq.look_for(LandUse::Industrial), None);
        // As saved before Lantern Alley: the story, the night market's
        // dials, a height limit and a tuned policy.
        let old = "(id: 3, name: \"Paper Row\", color: 2, residential: None, commercial: Some(NightMarket), industry: None, historic: false, height_limit: Some(30.0), story: Some(LanternLanes), policies: (business_rate: -0.04, late_hours: true))";
        let mut saved = Districts::default();
        saved.list.push(ron::from_str(old).expect("old district loads"));
        saved.list.push(District { id: 4, ..wq.clone() });
        assert!(saved.adopt_stories() >= 1);
        let lanes = &saved.list[0];
        assert_eq!((lanes.residential, lanes.commercial), (Some(ResidentialSpec::Lantern), Some(CommercialSpec::Lantern)));
        assert_eq!(lanes.story, Some(Story::LanternLanes));
        assert_eq!(lanes.height_limit, Some(30.0));
        assert_eq!(lanes.policies.business_rate, -0.04);
        assert!(Story::LanternLanes.fits(lanes));
        // The Walled Quarter keeps the night market.
        assert_eq!(saved.list[1].commercial, Some(CommercialSpec::NightMarket));
        assert_eq!(saved.list[1].residential, Some(ResidentialSpec::Kowloon));
    }

    /// [r4-harbour] Harbour Pastel gives its look to homes, the front's
    /// shops and nights out and its small industry; it is a tourist quarter
    /// like the Tourist look it replaces on The Promenade, keeps to two to
    /// seven storeys and never builds the cheapest tier. A Promenade
    /// district saved with the old dials (Eco homes, Tourist shops) takes
    /// the look on load, keeping its height limit and policies, and so
    /// does an old district with those dials and no story; the Tourist
    /// dials alone stay custom.
    #[test]
    fn harbour_pastel_look_and_old_promenade_saves() {
        use crate::stories::Story;
        let mut d = Districts::default();
        let id = d.create(None, 1, 0).unwrap();
        let dist = d.get_mut(id).unwrap();
        dist.apply_story(Some(Story::Promenade));
        for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment, LandUse::Industrial] {
            assert_eq!(dist.look_for(lu), Some(Look::HarbourPastel), "{lu:?}");
        }
        assert_eq!(dist.look_for(LandUse::Civic), None);
        assert!(dist.is_landmark());
        assert!(Look::HarbourPastel.tourist_quarter() && Look::Tourist.tourist_quarter() && !Look::Lantern.tourist_quarter());
        assert!(CommercialSpec::HarbourPastel.tourist_quarter() && !CommercialSpec::NeonStrip.tourist_quarter());
        assert_eq!(Look::HarbourPastel.favours()[0].0, BusinessKind::Hotel);
        assert_eq!(Look::HarbourPastel.tier(Tier::Low), Tier::Mid);
        assert_eq!(Look::HarbourPastel.tier(Tier::High), Tier::High);
        assert_eq!(Look::HarbourPastel.floors(1, 1), 2);
        assert_eq!(Look::HarbourPastel.floors(20, 40), 7);
        assert_eq!(Look::ALL[Look::HarbourPastel.index()], Look::HarbourPastel);
        assert_eq!(ResidentialSpec::parse("harbour_pastel"), Some(ResidentialSpec::HarbourPastel));
        assert_eq!(CommercialSpec::parse("Harbour Pastel"), Some(CommercialSpec::HarbourPastel));
        assert_eq!(ron::from_str::<Look>("HarbourPastel").unwrap(), Look::HarbourPastel);
        // As saved before the look: the story with Eco homes and the
        // Tourist quarter, a height limit and a tuned bed levy; an older
        // district with those dials and no story; and a custom Tourist one.
        let old = "(id: 3, name: \"Harbour Front\", color: 2, residential: Some(Eco), commercial: Some(Tourist), industry: None, historic: false, height_limit: Some(45.0), story: Some(Promenade), policies: (bed_levy: 0.08))";
        let older = "(id: 4, name: \"Jade Row\", color: 3, residential: Some(Eco), commercial: Some(Tourist), industry: None, historic: false)";
        let custom = "(id: 5, name: \"Signal Wharf\", color: 4, residential: Some(Kowloon), commercial: Some(Tourist), industry: None, historic: false)";
        let mut saved = Districts::default();
        for text in [old, older, custom] {
            saved.list.push(ron::from_str(text).expect("old district loads"));
        }
        assert_eq!(saved.adopt_stories(), 2);
        for (i, height) in [(0, Some(45.0)), (1, None)] {
            let got = &saved.list[i];
            assert_eq!(got.story, Some(Story::Promenade), "{}", got.name);
            assert_eq!((got.residential, got.commercial), (Some(ResidentialSpec::HarbourPastel), Some(CommercialSpec::HarbourPastel)));
            assert_eq!(got.height_limit, height);
            assert!(Story::Promenade.fits(got));
        }
        assert_eq!(saved.list[0].policies.bed_levy, 0.08);
        assert_eq!(saved.list[2].story, None);
        assert_eq!(saved.list[2].commercial, Some(CommercialSpec::Tourist));
        // Every load runs it: nothing more to do.
        assert_eq!(saved.adopt_stories(), 0);
    }

    /// [r4-solarpunk] Solarpunk Green gives its look to homes, shops,
    /// nights out and its small industry; Eco Village keeps the Eco homes'
    /// land value lift, farming industry and ten-storey cap. An Eco Village
    /// saved with the old dials (Eco homes, farming) takes the look on
    /// load, keeping its height limit and policies, and so does an old
    /// district with those dials and no story; Eco homes alone, or with
    /// another industry, stay custom.
    #[test]
    fn solarpunk_green_look_and_old_eco_village_saves() {
        use crate::stories::Story;
        let mut d = Districts::default();
        let id = d.create(None, 1, 0).unwrap();
        let dist = d.get_mut(id).unwrap();
        dist.apply_story(Some(Story::EcoVillage));
        for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment, LandUse::Industrial] {
            assert_eq!(dist.look_for(lu), Some(Look::SolarpunkGreen), "{lu:?}");
        }
        assert_eq!(dist.look_for(LandUse::Civic), None);
        assert_eq!(dist.industry, Some(IndustryKind::Farming));
        assert_eq!(dist.height_limit, Some(40.0));
        assert!(!dist.is_landmark() && !Look::SolarpunkGreen.tourist_quarter());
        assert_eq!(Look::SolarpunkGreen.land_value(), Look::Eco.land_value());
        assert_eq!(Look::SolarpunkGreen.favours()[0].0, BusinessKind::Grocery);
        assert_eq!(Look::SolarpunkGreen.tier(Tier::Low), Tier::Low);
        assert_eq!(Look::SolarpunkGreen.floors(20, 40), 10);
        assert_eq!(Look::SolarpunkGreen.floors(3, 2), Look::Eco.floors(3, 2));
        assert_eq!(Look::ALL[Look::SolarpunkGreen.index()], Look::SolarpunkGreen);
        assert_eq!(ResidentialSpec::parse("solarpunk_green"), Some(ResidentialSpec::SolarpunkGreen));
        assert_eq!(CommercialSpec::parse("Solarpunk Green"), Some(CommercialSpec::SolarpunkGreen));
        assert_eq!(ron::from_str::<Look>("SolarpunkGreen").unwrap(), Look::SolarpunkGreen);
        // As saved before the look: the story with Eco homes and farming,
        // a height limit and a tuned levy; an older district with those
        // dials and no story; Eco homes alone; Eco homes with fishing.
        let old = "(id: 3, name: \"West Farms\", color: 2, residential: Some(Eco), commercial: None, industry: Some(Farming), historic: false, height_limit: Some(18.0), story: Some(EcoVillage), policies: (pollution_levy: 0.15))";
        let older = "(id: 4, name: \"Jade Gardens\", color: 3, residential: Some(Eco), commercial: None, industry: Some(Farming), historic: false)";
        let eco = "(id: 5, name: \"Glass Commons\", color: 4, residential: Some(Eco), commercial: None, industry: None, historic: false)";
        let fish = "(id: 6, name: \"Silk Wharf\", color: 5, residential: Some(Eco), commercial: None, industry: Some(Fishing), historic: false)";
        let mut saved = Districts::default();
        for text in [old, older, eco, fish] {
            saved.list.push(ron::from_str(text).expect("old district loads"));
        }
        assert_eq!(saved.adopt_stories(), 2);
        for (i, height) in [(0, Some(18.0)), (1, None)] {
            let got = &saved.list[i];
            assert_eq!(got.story, Some(Story::EcoVillage), "{}", got.name);
            assert_eq!((got.residential, got.commercial, got.industry), (Some(ResidentialSpec::SolarpunkGreen), Some(CommercialSpec::SolarpunkGreen), Some(IndustryKind::Farming)));
            assert_eq!(got.height_limit, height);
            assert!(Story::EcoVillage.fits(got));
        }
        assert_eq!(saved.list[0].policies.pollution_levy, 0.15);
        for i in [2, 3] {
            assert_eq!(saved.list[i].story, None, "{}", saved.list[i].name);
            assert_eq!(saved.list[i].residential, Some(ResidentialSpec::Eco));
        }
        // Every load runs it: nothing more to do.
        assert_eq!(saved.adopt_stories(), 0);
    }

    /// [r4-patchwork] Patchwork gives its look to homes, its trade, nights
    /// out and its small industry; the Riverbank Shantytown keeps what the
    /// Kowloon homes gave it (cheap whatever the land, as many storeys, no
    /// lift to the land), its 12 m limit and rent support. A Shantytown
    /// saved with the old dials (Kowloon homes, shops as they come) takes
    /// the look on load, keeping its height limit and policies, and so does
    /// an old district with those dials and no story; the Walled Quarter
    /// (Kowloon with the night market) keeps its stacks.
    #[test]
    fn patchwork_look_and_old_shantytown_saves() {
        use crate::stories::Story;
        let mut d = Districts::default();
        let id = d.create(None, 1, 0).unwrap();
        let dist = d.get_mut(id).unwrap();
        dist.apply_story(Some(Story::Shantytown));
        for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment, LandUse::Industrial] {
            assert_eq!(dist.look_for(lu), Some(Look::Patchwork), "{lu:?}");
        }
        assert_eq!(dist.look_for(LandUse::Civic), None);
        assert_eq!(dist.height_limit, Some(12.0));
        assert_eq!(dist.policies.rent_support, 0.20);
        assert!(!dist.is_landmark() && !Look::Patchwork.tourist_quarter());
        assert_eq!(Look::Patchwork.land_value(), Look::Kowloon.land_value());
        for tier in Tier::ALL {
            assert_eq!(Look::Patchwork.tier(tier), Look::Kowloon.tier(tier), "{tier:?}");
        }
        for (f, cap) in [(2, 3), (5, 3), (7, 3), (3, 1), (4, 9)] {
            assert_eq!(Look::Patchwork.floors(f, cap), Look::Kowloon.floors(f, cap), "{f} floors, cap {cap}");
        }
        assert_eq!(Look::Patchwork.floors(20, 40), 7);
        // Its shops, bars and works build as before: to the block's height.
        assert_eq!(Look::Patchwork.floors_for(LandUse::Commercial, 2, 3), 2);
        assert_eq!(Look::Patchwork.floors_for(LandUse::Industrial, 6, 3), 3);
        assert_eq!(Look::Patchwork.floors_for(LandUse::Residential, 2, 3), Look::Kowloon.floors(2, 3));
        assert_eq!(Look::Lantern.floors_for(LandUse::Commercial, 1, 1), Look::Lantern.floors(1, 1));
        assert_eq!(Look::Patchwork.favours()[0].0, BusinessKind::Grocery);
        assert_eq!(Look::ALL[Look::Patchwork.index()], Look::Patchwork);
        assert_eq!(ResidentialSpec::parse("patchwork"), Some(ResidentialSpec::Patchwork));
        assert_eq!(CommercialSpec::parse("Patchwork"), Some(CommercialSpec::Patchwork));
        assert_eq!(ron::from_str::<Look>("Patchwork").unwrap(), Look::Patchwork);
        // As saved before the look: the story with Kowloon homes, a lifted
        // height limit and tuned rent support; an older district with those
        // dials and no story; the Walled Quarter's dials.
        let old = "(id: 3, name: \"Mud Flats\", color: 2, residential: Some(Kowloon), commercial: None, industry: None, historic: false, height_limit: Some(15.0), story: Some(Shantytown), policies: (rent_support: 0.3))";
        let older = "(id: 4, name: \"Reed Bank\", color: 3, residential: Some(Kowloon), commercial: None, industry: None, historic: false)";
        let walled = "(id: 5, name: \"Stack Row\", color: 4, residential: Some(Kowloon), commercial: Some(NightMarket), industry: None, historic: false)";
        let mut saved = Districts::default();
        for text in [old, older, walled] {
            saved.list.push(ron::from_str(text).expect("old district loads"));
        }
        assert_eq!(saved.adopt_stories(), 3);
        for (i, height) in [(0, Some(15.0)), (1, None)] {
            let got = &saved.list[i];
            assert_eq!(got.story, Some(Story::Shantytown), "{}", got.name);
            assert_eq!((got.residential, got.commercial, got.industry), (Some(ResidentialSpec::Patchwork), Some(CommercialSpec::Patchwork), None));
            assert_eq!(got.height_limit, height);
            assert!(Story::Shantytown.fits(got));
        }
        assert_eq!(saved.list[0].policies.rent_support, 0.3);
        assert_eq!(saved.list[2].story, Some(Story::WalledQuarter));
        assert_eq!((saved.list[2].residential, saved.list[2].commercial), (Some(ResidentialSpec::Kowloon), Some(CommercialSpec::NightMarket)));
        // Every load runs it: nothing more to do.
        assert_eq!(saved.adopt_stories(), 0);
    }

    /// [r4-oldstone] Historic is the Old Stone look: it gives its look to
    /// homes, shops, nights out and the works. An Old Town Charter district
    /// as saved before the look loads and builds in it, with nothing to
    /// adopt (the story's dials have not changed).
    #[test]
    fn historic_is_old_stone_for_every_built_use() {
        use crate::stories::Story;
        let old = "(id: 4, name: \"Old Quarter\", color: 3, residential: None, commercial: None, industry: None, historic: true, height_limit: Some(24.0), story: Some(OldTownCharter), policies: (heritage_grant: 40.0, bed_levy: 0.05))";
        let back: District = ron::from_str(old).expect("old district loads");
        let mut ds = Districts::default();
        ds.list.push(back);
        assert_eq!(ds.adopt_stories(), 0);
        let d = &ds.list[0];
        assert!(Story::OldTownCharter.fits(d));
        for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment, LandUse::Industrial] {
            assert_eq!(d.look_for(lu), Some(Look::Historic), "{lu:?}");
        }
        assert_eq!(d.look_for(LandUse::Civic), None);
        assert_eq!(d.look_for(LandUse::Park), None);
    }

    /// [r4-glass] Glass Campus gives its look to homes, the campus's shops,
    /// offices and nights out and its small industry; offices first as the
    /// Tech campus it replaces, a floor over the block and twelve at most,
    /// never the cheapest tier, the land lifted round it. A Founders' Campus
    /// district saved with the old dials (Eco homes, the Tech campus) takes
    /// the look on load keeping its height limit and policies; so does a
    /// district from before stories with exactly those dials; the Tech
    /// campus dial alone stays custom.
    #[test]
    fn glass_campus_look_and_old_founders_saves() {
        use crate::stories::Story;
        let mut d = Districts::default();
        let id = d.create(None, 1, 0).unwrap();
        let dist = d.get_mut(id).unwrap();
        dist.apply_story(Some(Story::FoundersCampus));
        for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment, LandUse::Industrial] {
            assert_eq!(dist.look_for(lu), Some(Look::GlassCampus), "{lu:?}");
        }
        assert_eq!(dist.look_for(LandUse::Civic), None);
        assert!(!dist.is_landmark(), "a campus, not a sight");
        assert_eq!(Look::GlassCampus.favours()[0].0, BusinessKind::Office);
        assert_eq!(Look::GlassCampus.tier(Tier::Low), Tier::Mid);
        assert_eq!(Look::GlassCampus.tier(Tier::High), Tier::High);
        assert_eq!(Look::GlassCampus.floors(4, 3), 4);
        assert_eq!(Look::GlassCampus.floors(30, 40), 12);
        assert!(Look::GlassCampus.land_value().is_some());
        assert!(!Look::GlassCampus.tourist_quarter() && !Look::GlassCampus.favours_only());
        assert_eq!(Look::ALL[Look::GlassCampus.index()], Look::GlassCampus);
        assert_eq!(ResidentialSpec::parse("glass_campus"), Some(ResidentialSpec::GlassCampus));
        assert_eq!(CommercialSpec::parse("Glass Campus"), Some(CommercialSpec::GlassCampus));
        assert_eq!(ron::from_str::<Look>("GlassCampus").unwrap(), Look::GlassCampus);
        // As saved before the look: the story with Eco homes and the Tech
        // campus, a height limit and tuned rent support; an older district
        // with those dials and no story; and a custom Tech campus one.
        let old = "(id: 3, name: \"Jade Terraces\", color: 2, residential: Some(Eco), commercial: Some(TechCampus), industry: None, historic: false, height_limit: Some(90.0), story: Some(FoundersCampus), policies: (rent_support: 0.25, business_rate: -0.03))";
        let older = "(id: 4, name: \"Glass Reach\", color: 3, residential: Some(Eco), commercial: Some(TechCampus), industry: None, historic: false)";
        let custom = "(id: 5, name: \"Cobalt Cross\", color: 4, residential: Some(Kowloon), commercial: Some(TechCampus), industry: None, historic: false)";
        let mut saved = Districts::default();
        for text in [old, older, custom] {
            saved.list.push(ron::from_str(text).expect("old district loads"));
        }
        assert_eq!(saved.adopt_stories(), 2);
        for (i, height) in [(0, Some(90.0)), (1, None)] {
            let got = &saved.list[i];
            assert_eq!(got.story, Some(Story::FoundersCampus), "{}", got.name);
            assert_eq!((got.residential, got.commercial), (Some(ResidentialSpec::GlassCampus), Some(CommercialSpec::GlassCampus)));
            assert_eq!(got.height_limit, height);
            assert!(Story::FoundersCampus.fits(got));
        }
        assert_eq!((saved.list[0].policies.rent_support, saved.list[0].policies.business_rate), (0.25, -0.03), "its own policies kept");
        assert_eq!(saved.list[1].policies, Story::FoundersCampus.preset().policies, "the story's policies to start with");
        assert_eq!(saved.list[2].story, None);
        assert_eq!(saved.list[2].commercial, Some(CommercialSpec::TechCampus));
        // Every load runs it: nothing more to do.
        assert_eq!(saved.adopt_stories(), 0);
    }

    /// [r4-skyline] Skyline Luxe gives its look to homes, shops and nights
    /// out (no industry, as the Neon strip had none); it keeps the Neon
    /// strip's street (gadget shops and bakeries first, a landmark) and the
    /// Eco homes' land lift, rises a floor over the block with no ten-storey
    /// cap, and builds a step up. A Neo Tokyo Heights district saved with
    /// the old dials (Eco homes, the Neon strip) takes the look on load
    /// keeping its height limit and policies; so does a district from
    /// before stories with exactly those dials; the Neon strip alone stays
    /// Afterglow Mile's, Eco homes alone stay custom.
    #[test]
    fn skyline_luxe_look_and_old_neo_tokyo_saves() {
        use crate::stories::Story;
        let mut d = Districts::default();
        let id = d.create(None, 1, 0).unwrap();
        let dist = d.get_mut(id).unwrap();
        dist.apply_story(Some(Story::NeoTokyoHeights));
        for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment] {
            assert_eq!(dist.look_for(lu), Some(Look::SkylineLuxe), "{lu:?}");
        }
        assert_eq!(dist.look_for(LandUse::Industrial), None);
        assert_eq!(dist.look_for(LandUse::Civic), None);
        assert!(dist.is_landmark(), "the street is a sight, as the Neon strip's");
        assert_eq!(Look::SkylineLuxe.favours()[..2], Look::NeonStrip.favours()[..2]);
        assert_eq!(Look::SkylineLuxe.land_value(), Look::Eco.land_value());
        assert_eq!(Look::SkylineLuxe.tier(Tier::Low), Tier::Mid);
        assert_eq!(Look::SkylineLuxe.tier(Tier::Mid), Tier::High);
        assert_eq!(Look::SkylineLuxe.floors(4, 3), 4);
        assert_eq!(Look::SkylineLuxe.floors(1, 6), 3, "a podium and two floors");
        assert_eq!(Look::SkylineLuxe.floors(30, 40), 31, "no ten-storey cap");
        assert_eq!(Look::SkylineLuxe.floors(30, 12), 13, "the block's cap holds");
        assert!(!Look::SkylineLuxe.tourist_quarter() && !Look::SkylineLuxe.favours_only());
        assert_eq!(Look::ALL[Look::SkylineLuxe.index()], Look::SkylineLuxe);
        assert_eq!(ResidentialSpec::parse("skyline_luxe"), Some(ResidentialSpec::SkylineLuxe));
        assert_eq!(CommercialSpec::parse("Skyline Luxe"), Some(CommercialSpec::SkylineLuxe));
        assert_eq!(ron::from_str::<Look>("SkylineLuxe").unwrap(), Look::SkylineLuxe);
        // As saved before the look: the story with Eco homes and the Neon
        // strip, a height limit and tuned business rate; an older district
        // with those dials and no story; the strip alone; Eco homes alone.
        let old = "(id: 3, name: \"Kasumi Heights\", color: 2, residential: Some(Eco), commercial: Some(NeonStrip), industry: None, historic: false, height_limit: Some(120.0), story: Some(NeoTokyoHeights), policies: (business_rate: 0.05, late_hours: true))";
        let older = "(id: 4, name: \"Mirror Row\", color: 3, residential: Some(Eco), commercial: Some(NeonStrip), industry: None, historic: false)";
        let strip = "(id: 5, name: \"Afterglow\", color: 4, residential: None, commercial: Some(NeonStrip), industry: None, historic: false)";
        let eco = "(id: 6, name: \"Jade Commons\", color: 5, residential: Some(Eco), commercial: None, industry: None, historic: false)";
        let mut saved = Districts::default();
        for text in [old, older, strip, eco] {
            saved.list.push(ron::from_str(text).expect("old district loads"));
        }
        assert_eq!(saved.adopt_stories(), 3);
        for (i, height) in [(0, Some(120.0)), (1, None)] {
            let got = &saved.list[i];
            assert_eq!(got.story, Some(Story::NeoTokyoHeights), "{}", got.name);
            assert_eq!((got.residential, got.commercial), (Some(ResidentialSpec::SkylineLuxe), Some(CommercialSpec::SkylineLuxe)));
            assert_eq!(got.height_limit, height);
            assert!(Story::NeoTokyoHeights.fits(got));
        }
        assert_eq!((saved.list[0].policies.business_rate, saved.list[0].policies.late_hours), (0.05, true), "its own policies kept");
        assert_eq!(saved.list[1].policies, Story::NeoTokyoHeights.preset().policies, "the story's policies to start with");
        assert_eq!(saved.list[2].story, Some(Story::AfterglowMile));
        assert_eq!(saved.list[2].commercial, Some(CommercialSpec::NeonStrip));
        assert_eq!(saved.list[3].story, None);
        assert_eq!(saved.list[3].residential, Some(ResidentialSpec::Eco));
        // Every load runs it: nothing more to do.
        assert_eq!(saved.adopt_stories(), 0);
    }
}
