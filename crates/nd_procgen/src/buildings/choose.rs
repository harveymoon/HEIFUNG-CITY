//! Which style a building is drawn in.

use super::*;

/// The style `generate_building` draws for these inputs: forced by the
/// extras for plants, car parks, depots and rail, otherwise picked by weight,
/// site and neighbours. The [`StyleBook`] calls this too, so the style it
/// records for a building is the one that is drawn.
#[allow(clippy::too_many_arguments)]
pub fn choose_style(lot: &Lot, land_use: LandUse, floors: u8, tier: Tier, seed: u64, rules: &BuildingRules, extras: &Extras) -> Style {
    let style = pick_style(lot, land_use, floors, tier, seed, rules, extras);
    // [r25-tall] (Harvey flag 10) Nothing built on dear land is in a
    // bottom-tier style, whatever the tier, the district's look or a stack
    // developer's boxes.
    let style = if extras.prime_site && bottom_tier(style) { prime_alternative(lot, land_use, floors, tier, seed, rules, extras).unwrap_or(style) } else { style };
    // [r17-fixes] (photo 2026-11-24 F4) A container yard in the depot look
    // keeps its stacks between the front bays and a warehouse along the
    // back: on a lot too shallow or narrow for both it laid none, so the
    // yard's room was 0 while it held boxes. Such a lot is drawn as an open
    // container yard instead (same draw, the look only).
    if style == Style::Depot && extras.business == Some(nd_sim::BusinessKind::ContainerYard) && !(lot.depth() >= DEPOT_YARD_MIN_DEPTH && lot.width() >= DEPOT_YARD_MIN_WIDTH) {
        return Style::ContainerYard;
    }
    style
}

/// [r25-tall] (Harvey flag 10) The bottom-tier styles: the slum family (the
/// Stacks, walled blocks, capsule hotels, tin shacks, stilt houses, self-
/// built stacks) and the one-storey shacks, trailers and huts. Never
/// chosen for a building on dear land (`Extras::prime_site`).
pub fn bottom_tier(style: Style) -> bool {
    adjacency::traits(style).0 == adjacency::Family::Slum || matches!(style, Style::Shacks | Style::TrailerPark | Style::Huts)
}

/// [r25-tall] What stands in for a bottom-tier pick on dear land: the first
/// of the district look's menu for the tier, the look's menu a tier up,
/// the land use's menu for the tier and that menu a tier up which has
/// anything else, picked by weight, fit and neighbours. (Cheap homes on
/// dear land come out as walk-up tenements; in a Kowloon district as
/// pencil towers and twin slabs.)
fn prime_alternative(lot: &Lot, land_use: LandUse, floors: u8, tier: Tier, seed: u64, rules: &BuildingRules, extras: &Extras) -> Option<Style> {
    let site = adjacency::Site { floors, frontage: lot.width() };
    let mut rng = rng_for(seed, 12);
    let mut menus: Vec<Vec<(Style, f32)>> = Vec::new();
    for t in [tier, tier.up()] {
        if let Some(m) = extras.look.and_then(|l| district::look_styles(l, land_use, t)) {
            menus.push(m.to_vec());
        }
    }
    for t in [tier, tier.up()] {
        menus.push(rules.options(land_use, t).into_iter().map(|o| (o.style, o.weight)).collect());
    }
    for menu in menus {
        let ok: Vec<(Style, f32)> = menu.into_iter().filter(|(s, _)| !bottom_tier(*s)).collect();
        if ok.is_empty() {
            continue;
        }
        let weights: Vec<f32> = ok.iter().map(|(s, w)| w * adjacency::site_fit(*s, &site) * adjacency::neighbour_factor(*s, extras.neighbours)).collect();
        return Some(weighted_index(&weights, &mut rng).map_or(ok[0].0, |i| ok[i].0));
    }
    None
}

/// [r17-fixes] The smallest lot (depth, frontage, metres) the depot look
/// lays a container yard's stacks on: 14 m of front apron and bays, the
/// stacks, 4 m of dock apron and a warehouse of 40 % of the depth.
pub const DEPOT_YARD_MIN_DEPTH: f32 = 40.0;
pub const DEPOT_YARD_MIN_WIDTH: f32 = 20.0;

#[allow(clippy::too_many_arguments)]
fn pick_style(lot: &Lot, land_use: LandUse, floors: u8, tier: Tier, seed: u64, rules: &BuildingRules, extras: &Extras) -> Style {
    let mut rng = rng_for(seed, 11);
    match (extras.plant, extras.parking) {
        _ if extras.service.is_some() => Style::for_service(extras.service.unwrap()),
        // [r46-estates] A block of an estate is the estate's design.
        _ if extras.housing.is_some() => super::housing::style_of(extras.housing.unwrap().estate.design.plan),
        // [K34] A stack developer's home is the Stacks, built of its boxes.
        _ if extras.boxes_of.is_some() && land_use == LandUse::Residential => Style::Stacks,
        // [waterfront] A public beach is sand, not a lawn. [K19] Before the
        // annexes: a campus that took a beach over as a "plaza" drew a lawn
        // over the sand, its towel spots sunk under the grass.
        _ if land_use == LandUse::Park && lot.shore.beach => Style::Beach,
        // [megacorp] A campus annex has its kind's look; an HQ is a tower.
        _ if extras.annex.is_some_and(|a| Style::for_annex(a).is_some()) => Style::for_annex(extras.annex.unwrap()).unwrap(),
        _ if extras.brand.is_some_and(|m| m.role == nd_sim::corp::BrandRole::Headquarters) && land_use == LandUse::Commercial && extras.tower.is_none() => {
            if seed % 2 == 0 { Style::TwistTower } else { Style::SlabTower }
        }
        // [r4-brick] A family's big house or a billionaire's estate in
        // Foundry Row is a converted warehouse: the loft estate.
        _ if extras.form.is_some_and(|f| f.owner_occupied()) && extras.look == Some(nd_sim::districts::Look::BrickSteel) => Style::LoftEstate,
        // [lantern] In Lantern Lanes it is a courtyard shophouse compound.
        _ if extras.form.is_some_and(|f| f.owner_occupied()) && extras.look == Some(nd_sim::districts::Look::Lantern) => Style::LanternCompound,
        // [garden] A family's or a billionaire's house in a district look
        // that has its own (the story's mansion).
        _ if extras.form.is_some_and(|f| f.owner_occupied()) && extras.look.and_then(district::look_mansion).is_some() => district::look_mansion(extras.look.unwrap()).unwrap(),
        // [r42-density] The Empire District's dense block is New York's: a
        // setback tower filling its lot, shops at its foot.
        _ if extras.form == Some(nd_sim::estate::Form::PodiumTower) && extras.look == Some(nd_sim::districts::Look::Empire) => Style::DecoSetback,
        // [land] McMansions, mansions, mega hotels and museums.
        _ if Style::for_form(extras.form).is_some() => Style::for_form(extras.form).unwrap(),
        // [subway] Before the depot: the Central Station is a bus terminal too.
        _ if extras.rail.is_some_and(|r| r.kind == RailFacility::Central) => Style::CentralStation,
        _ if extras.metro => Style::MetroEntrance,
        // [bike-parking] The city's bike parks.
        _ if extras.bike_park == Some(nd_sim::bike_parking::BikeParkSize::Small) => Style::BikePark,
        _ if extras.bike_park == Some(nd_sim::bike_parking::BikeParkSize::Large) => Style::BikeShelter,
        // [r34-wild] a campground
        _ if extras.campground => Style::Campground,
        _ if extras.cable => Style::CableStation,
        _ if extras.depot => Style::BusDepot,
        _ if extras.port == Some(nd_sim::ports::PortKind::ShippingPort) => Style::ShippingPort,
        _ if extras.port.is_some_and(|k| k.is_ferry()) => Style::FerryTerminal,
        // [economy] Waterfront docks: each kind has its own land side.
        _ if extras.port == Some(nd_sim::ports::PortKind::MarinaSmall) => Style::MarinaSmall,
        _ if extras.port == Some(nd_sim::ports::PortKind::MarinaLarge) => Style::MarinaLarge,
        _ if extras.port == Some(nd_sim::ports::PortKind::FishingPortSmall) => Style::FishingPortSmall,
        _ if extras.port == Some(nd_sim::ports::PortKind::FishingPortLarge) => Style::FishingPortLarge,
        _ if extras.rail.is_some_and(|r| r.kind == RailFacility::Station) => Style::Station,
        _ if extras.rail.is_some_and(|r| r.kind == RailFacility::FreightYard) => Style::FreightYard,
        _ if extras.battery.is_some() => Style::PowerBattery,
        (Some(PowerPlantKind::Coal), _) => Style::PowerCoal,
        (Some(PowerPlantKind::Solar), _) => Style::PowerSolar,
        (Some(PowerPlantKind::Wind), _) => Style::PowerWind,
        (Some(PowerPlantKind::Nuclear), _) => Style::PowerNuclear,
        (Some(PowerPlantKind::Hydro), _) => Style::PowerHydro,
        (Some(PowerPlantKind::Tidal), _) => Style::PowerTidal,
        (Some(PowerPlantKind::Geothermal), _) => Style::PowerGeothermal,
        (None, Some(_)) if tier == Tier::Low || floors < 2 => Style::ParkingLot,
        (None, Some(_)) => Style::CarPark,
        // [r25-stories] A height-limited story's landmark (its district's
        // biggest shop or hall) in the story's landmark style.
        (None, None) if !extras.rooftop_pad && extras.landmark.is_some() => extras.landmark.unwrap(),
        // [economy] The new trades wear their own look whatever the zone or
        // the district: a car dealer is a car dealer in any architecture.
        // [r4-harbour] The front's own hotel, seafood shack and fish market
        // hall in a Harbour Pastel district (other trades keep theirs).
        (None, None) if !extras.rooftop_pad && extras.look == Some(nd_sim::districts::Look::HarbourPastel) && harbour::trade_style(extras.business).is_some() => harbour::trade_style(extras.business).unwrap(),
        // [r4-solarpunk] Eco Village's vertical farm and repair café (farms
        // keep their farmsteads, other trades their own looks).
        (None, None) if !extras.rooftop_pad && extras.look == Some(nd_sim::districts::Look::SolarpunkGreen) && solarpunk::trade_style(extras.business).is_some() => solarpunk::trade_style(extras.business).unwrap(),
        // [r4-glass] On Founders' Campus the assembly halls are server halls.
        (None, None) if !extras.rooftop_pad && extras.look == Some(nd_sim::districts::Look::GlassCampus) && glasscampus::trade_style(extras.business, tier).is_some() => glasscampus::trade_style(extras.business, tier).unwrap(),
        // [r4-patchwork] The Shantytown's mechanic and bike repairer under a
        // lean-to, its tow yard a scrap yard (other trades keep theirs).
        (None, None) if !extras.rooftop_pad && extras.look == Some(nd_sim::districts::Look::Patchwork) && patchwork::trade_style(extras.business).is_some() => patchwork::trade_style(extras.business).unwrap(),
        // [r4-skyline] In Neo Tokyo Heights a hotel is a tower with a helipad
        // (a pad of its own, so a flagged one keeps it too).
        (None, None) if extras.look == Some(nd_sim::districts::Look::SkylineLuxe) && skyline::trade_style(extras.business).is_some() => skyline::trade_style(extras.business).unwrap(),
        // [r25-stories] The Empire District's diner is the chrome diner, its
        // grocer and baker the corner bodega (other trades keep theirs).
        (None, None) if !extras.rooftop_pad && extras.look == Some(nd_sim::districts::Look::Empire) && empire_trade(extras.business).is_some() => empire_trade(extras.business).unwrap(),
        // [r25-empireind] Its light industry in the Empire look: makers in
        // lofts and workshops, food plants in the market hall, warehouses
        // with loading docks, the studio block (yards and the town's own
        // trades keep their looks).
        (None, None) if !extras.rooftop_pad && land_use == LandUse::Industrial && extras.look == Some(nd_sim::districts::Look::Empire) && extras.business.and_then(empire_works).is_some() => {
            pick_industry_style(empire_works(extras.business.unwrap()).unwrap(), extras.neighbours, &mut rng)
        }
        (None, None) if extras.business.is_some_and(business_look_wins) => {
            let options = industry_styles(extras.business.unwrap(), tier).unwrap();
            pick_industry_style(options, extras.neighbours, &mut rng)
        }
        // [waterfront] A hotel on the water: balconies facing it, a roof pool.
        (None, None) if extras.business == Some(nd_sim::BusinessKind::Hotel) && lot.shore.is_waterfront() => Style::WaterfrontHotel,
        // [r25-walled] The Walled Quarter's and Afterglow Mile's own menus,
        // over their looks' (drawing only: the sim's look and floors stay).
        (None, None) if !extras.rooftop_pad && extras.story.is_some_and(|s| district::story_styles(s, land_use, tier).is_some()) => {
            let menu = district::story_styles(extras.story.unwrap(), land_use, tier).unwrap();
            district::pick(menu, &adjacency::Site { floors, frontage: lot.width() }, extras.neighbours, &mut rng)
        }
        // [districts] A district's look, then hotels, before the land use's menu.
        // [r4-brick] (Works with a look of their own, a refinery or a fish
        // plant, keep it in a Brick & Steel or [lantern] Lantern
        // Alley district.)
        (None, None) if !extras.rooftop_pad && extras.look.is_some_and(|l| district::look_styles(l, land_use, tier).is_some()) && !(land_use == LandUse::Industrial && extras.business.is_some_and(|k| industry_styles(k, tier).is_some())) => {
            let menu = district::look_styles(extras.look.unwrap(), land_use, tier).unwrap();
            // [r13-leftovers] Boathouses only where the lot meets the water
            // (r4-harbour LEFT: they went up inland too). [r14-photofix]
            // Lighthouse corner blocks too (photo report 2026-11-20 F5: 38
            // in Signal Wharf, 2 on the water). The style is chosen each
            // time the building is drawn, so this holds for the buildings
            // of an old save as well.
            let wet_only = |s: Style| matches!(s, Style::Boathouses | Style::LighthouseCorner);
            let dry: Vec<(Style, f32)>;
            let menu = if !lot.shore.is_waterfront() && menu.iter().any(|(s, _)| wet_only(*s)) && menu.iter().any(|(s, _)| !wet_only(*s)) {
                dry = menu.iter().copied().filter(|(s, _)| !wet_only(*s)).collect();
                &dry[..]
            } else {
                menu
            };
            district::pick(menu, &adjacency::Site { floors, frontage: lot.width() }, extras.neighbours, &mut rng)
        }
        // [capsule] A tower with a pad in the Capsule district keeps the
        // look: its towers carry their own round deck. [r4-skyline] So does
        // one in Neo Tokyo Heights (the helipad tower).
        (None, None) if extras.rooftop_pad && matches!(extras.look, Some(nd_sim::districts::Look::Capsule | nd_sim::districts::Look::SkylineLuxe)) && district::look_styles(extras.look.unwrap(), land_use, tier).is_some_and(|m| m.iter().any(|(s, _)| s.pad_capable())) => {
            let menu: Vec<(Style, f32)> = district::look_styles(extras.look.unwrap(), land_use, tier).unwrap().iter().copied().filter(|(s, _)| s.pad_capable()).collect();
            let weights: Vec<f32> = menu.iter().map(|(s, w)| w * adjacency::neighbour_factor(*s, extras.neighbours)).collect();
            weighted_index(&weights, &mut rng).map_or(menu[0].0, |i| menu[i].0)
        }
        (None, None) if !extras.rooftop_pad && extras.business == Some(nd_sim::BusinessKind::Hotel) => {
            district::pick(district::hotel_styles(tier), &adjacency::Site { floors, frontage: lot.width() }, extras.neighbours, &mut rng)
        }
        (None, None) if extras.business.is_some_and(|k| industry_styles(k, tier).is_some()) => {
            let options = industry_styles(extras.business.unwrap(), tier).unwrap();
            pick_industry_style(options, extras.neighbours, &mut rng)
        }
        (None, None) => {
            let site = adjacency::Site { floors, frontage: lot.width() };
            let mut style = rules.pick_style_near(land_use, tier, &site, extras.neighbours, &mut rng);
            // A tower with a pad is one that can carry a helideck.
            let mut tries = 0;
            while extras.rooftop_pad && !style.pad_capable() && tries < 12 {
                style = rules.pick_style_near(land_use, tier, &site, extras.neighbours, &mut rng);
                tries += 1;
            }
            if extras.rooftop_pad && !style.pad_capable() {
                style = if land_use == LandUse::Commercial { Style::SlabTower } else { Style::Crystal };
            }
            style
        }
    }
}

/// The looks of an industry business, weighted, or `None` to draw from the
/// land use's own menu (parts fabs keep the generic industrial styles).
pub fn industry_styles(kind: nd_sim::BusinessKind, tier: Tier) -> Option<&'static [(Style, f32)]> {
    use nd_sim::BusinessKind as B;
    Some(match kind {
        B::GrainFarm | B::Dairy | B::Mill => &[(Style::Farmstead, 1.0)],
        // Every farm looks like one: a vertical farm is greenhouses and
        // barns on the ground, not a factory the inspector calls a farm.
        B::VertFarm => &[(Style::Farmstead, 1.0)],
        B::ProteinVat => &[(Style::TankFarm, 0.6), (Style::Farmstead, 0.4)],
        B::OilWell => &[(Style::OilField, 1.0)],
        B::Refinery => &[(Style::Refinery, 0.8), (Style::TankFarm, 0.2)],
        B::ContainerYard => &[(Style::ContainerYard, 0.7), (Style::Depot, 0.3)],
        B::FleetLot => &[(Style::TruckLot, 1.0)],
        // [r8] A freight forwarder: its lorries' lot and a shed.
        B::FreightForwarder => &[(Style::TruckLot, 0.6), (Style::Depot, 0.4)],
        // [parking] A tow company: its trucks and the pound.
        B::TowYard => &[(Style::TruckLot, 1.0)],
        // A cargo hub: container stacks, a gantry crane, lorries in bays.
        B::CargoHub => &[(Style::ContainerYard, 1.0)],
        // [K34] A scrap yard: the junk piles, and boxes waiting to be cut up.
        B::ScrapYard => &[(Style::Junkyard, 1.0)],
        B::Fishery | B::FishPlant => &[(Style::FishProcessing, 1.0)],
        // [economy] One look per new trade, whatever the land use.
        B::Mechanic => &[(Style::Mechanic, 1.0)],
        B::CarDealer => &[(Style::CarDealer, 1.0)],
        B::TrashCompany => &[(Style::TrashCompany, 1.0)],
        B::BikeShop => &[(Style::BikeShop, 1.0)],
        B::CowFarm => &[(Style::CowFarm, 1.0)],
        B::ChickenFarm => &[(Style::ChickenFarm, 1.0)],
        B::Slaughterhouse => &[(Style::Slaughterhouse, 1.0)],
        B::StripMine => &[(Style::StripMine, 1.0)],
        // [dirty-industry]
        B::Smelter => &[(Style::Smelter, 1.0)],
        B::Feedlot => &[(Style::Feedlot, 1.0)],
        B::ChemicalWorks => &[(Style::ChemicalWorks, 1.0)],
        // [waterfront]
        B::BeachResort => &[(Style::BeachResort, 1.0)],
        B::PierRestaurant => &[(Style::PierRestaurant, 1.0)],
        B::BeachBar => &[(Style::BeachBar, 1.0)],
        B::BoatRental => &[(Style::BoatRental, 1.0)],
        B::FishGutting => &[(Style::FishGutting, 1.0)],
        B::FishStickFactory => &[(Style::FishStickFactory, 1.0)],
        B::FishMarket => &[(Style::FishMarket, 1.0)],
        B::SeafoodRestaurant => &[(Style::SeafoodRestaurant, 1.0)],
        B::GolfRange => &[(Style::GolfRange, 1.0)],
        B::ArtStudio => &[(Style::ArtStudio, 1.0)],
        B::Gallery => &[(Style::Gallery, 1.0)],
        // [r4-leisure-places] one look per place to eat or go out
        B::Diner => &[(Style::Diner, 1.0)],
        B::NoodleBar => &[(Style::NoodleBar, 1.0)],
        B::PizzaPlace => &[(Style::PizzaPlace, 1.0)],
        B::FastFood => &[(Style::DriveThrough, 1.0)],
        B::FoodHall => &[(Style::FoodHallShed, 1.0)],
        B::StreetFood => &[(Style::StreetFoodLot, 1.0)],
        B::FineDining => &[(Style::FineDining, 1.0)],
        B::BubbleTea => &[(Style::BubbleTea, 1.0)],
        B::Bar => &[(Style::Pub, 1.0)],
        B::KaraokeBox => &[(Style::KaraokeBoxes, 1.0)],
        B::Cinema => &[(Style::Multiplex, 1.0)],
        B::Theatre => &[(Style::Theatre, 1.0)],
        B::ConcertHall => &[(Style::MusicHall, 1.0)],
        B::BowlingAlley => &[(Style::BowlingAlley, 1.0)],
        B::Arcade => &[(Style::GameArcade, 1.0)],
        B::Gym => &[(Style::Gym, 1.0)],
        B::ComedyClub => &[(Style::ComedyClub, 1.0)],
        // [r14-builders] the building trade
        B::Contractor => &[(Style::BuildersYard, 1.0)],
        B::BuildersMerchant => &[(Style::BuildersMerchant, 1.0)],
        // [r17-goods] the new chains
        B::Brewery => &[(Style::Brewery, 1.0)],
        B::Distillery => &[(Style::Distillery, 1.0)],
        B::Bottler => &[(Style::BottlingPlant, 1.0)],
        B::DrugMaker => &[(Style::DrugPlant, 1.0)],
        B::Quarry => &[(Style::StripMine, 1.0)],
        B::CementWorks => &[(Style::CementWorks, 1.0)],
        B::BatchingPlant => &[(Style::BatchingPlant, 1.0)],
        B::SawMill => &[(Style::SawMill, 1.0)],
        B::TextileMill => &[(Style::TextileMill, 1.0)],
        // Sweatshop floors in the old workshops and flatted factories.
        B::GarmentWorkshop => &[(Style::FlattedFactory, 0.5), (Style::Workshops, 0.3), (Style::BrickWorkshop, 0.2)],
        B::FashionWholesaler => &[(Style::FashionWholesale, 1.0)],
        // A dock's operator: normally drawn by its port kind (`extras.port`);
        // this is the fallback when the port is not passed.
        B::Marina => match tier {
            Tier::High => &[(Style::MarinaLarge, 1.0)],
            _ => &[(Style::MarinaSmall, 1.0)],
        },
        B::FishingPort => match tier {
            Tier::High => &[(Style::FishingPortLarge, 1.0)],
            _ => &[(Style::FishingPortSmall, 1.0)],
        },
        B::Assembly => match tier {
            Tier::Low => &[(Style::FlattedFactory, 0.6), (Style::Workshops, 0.4)],
            _ => &[(Style::FabPlant, 0.6), (Style::Datacenter, 0.4)],
        },
        _ => return None,
    })
}

/// [r25-stories] The Empire District's own trade looks.
fn empire_trade(kind: Option<nd_sim::BusinessKind>) -> Option<Style> {
    use nd_sim::BusinessKind as B;
    match kind? {
        B::Diner => Some(Style::ChromeDiner),
        B::Grocery | B::Bakery => Some(Style::Bodega),
        _ => None,
    }
}

/// [r25-empireind] The Empire District's light industry, trade by trade:
/// `None` keeps the trade's own look (a truck lot, a tow yard, a brewery,
/// the batching plant, the town's own trades).
pub fn empire_works(kind: nd_sim::BusinessKind) -> Option<&'static [(Style, f32)]> {
    use nd_sim::BusinessKind as B;
    Some(match kind {
        // Small makers: the cast-iron lofts and the brick workshops.
        B::Fab | B::GarmentWorkshop => &[(Style::CastIronLoft, 0.4), (Style::BrickWorkshop, 0.35), (Style::WarehouseLoft, 0.25)],
        // Clean tech and media: the studio block, lofts.
        B::Assembly | B::DrugMaker => &[(Style::StudioBlock, 0.5), (Style::CastIronLoft, 0.25), (Style::WarehouseLoft, 0.25)],
        // Warehouses and last-mile depots.
        B::ContainerYard => &[(Style::NyWarehouse, 0.75), (Style::ContainerYard, 0.25)],
        // Food processing and the fish market on the water.
        B::Mill | B::ProteinVat | B::Bottler | B::VertFarm => &[(Style::FoodMarket, 0.5), (Style::NyWarehouse, 0.5)],
        B::Fishery | B::FishPlant | B::FishGutting | B::FishStickFactory => &[(Style::FoodMarket, 0.7), (Style::NyWarehouse, 0.3)],
        _ => return None,
    })
}

/// [economy] Businesses whose own look wins over a district's look and
/// the land use's menu: the trades the economy opens by pressure.
pub fn business_look_wins(kind: nd_sim::BusinessKind) -> bool {
    // [r25-stories] The list lives in the sim (a story's landmark is never
    // one of these trades).
    kind.wears_own_look()
}

/// Weighted pick among an industry's looks, clustering by neighbours (not
/// weighed by the site: a business's look is what it is).
pub(crate) fn pick_industry_style(options: &[(Style, f32)], near: &[Neighbour], rng: &mut impl Rng) -> Style {
    let weights: Vec<f32> = options.iter().map(|(s, w)| w * adjacency::neighbour_factor(*s, near)).collect();
    weighted_index(&weights, rng).map_or(options[0].0, |i| options[i].0)
}

/// One draw from `rng` picks an index by weight: `None` (and no draw) when
/// the weights do not add up to a positive finite total. Every weighted
/// style pick (the land use menus, district menus, industry looks) goes
/// through here.
pub(crate) fn weighted_index(weights: &[f32], rng: &mut impl Rng) -> Option<usize> {
    let total: f32 = weights.iter().sum();
    if !(total > 0.0 && total.is_finite()) {
        return None;
    }
    let mut r = rng.random_range(0.0..total);
    for (i, w) in weights.iter().enumerate() {
        if r < *w {
            return Some(i);
        }
        r -= w;
    }
    Some(weights.len() - 1)
}
