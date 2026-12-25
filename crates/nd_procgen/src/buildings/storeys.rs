//! [r30-junctions] (PT31-32) How many storeys each style draws for the
//! floors the sim gives a building. Most styles draw the floors they are
//! given; many low ones cap them (a garden suburb's houses are two storeys
//! and an attic however many floors the plot is counted at) and the towers
//! start at a height of their own. Harvey's Lotus Block card said "5 floors"
//! over a three-storey house: the sim's floors (homes, rent, the height
//! cap) stay as they are, and the card shows the storeys that stand
//! (`drawn_storeys`). The table is the generators' own: it was measured from
//! their meshes (the highest lit window row, `storeys_tests.rs`), and the
//! test there checks every style against it, so a style that changes what
//! it draws must change its row here.

use super::Style;
use Style as S;

/// The storeys `style` draws for a building the sim counts `floors` on;
/// `None` for a style with no storeys to count (yards, plants, parks,
/// landmarks, sheds without windows) or none that follow its floors.
pub fn drawn_storeys(style: Style, floors: u8) -> Option<u8> {
    if UNCOUNTED.contains(&style) || IRREGULAR.contains(&style) {
        return None;
    }
    Some(match RANGES.iter().find(|r| r.0 == style) {
        Some(&(_, lo, hi)) => floors.clamp(lo, hi),
        None => floors,
    })
}

/// Styles that draw `floors.clamp(lo, hi)` storeys (to a storey, as
/// measured at a middling lot); every style not listed draws its floors.
pub(crate) const RANGES: &[(Style, u8, u8)] = &[
    (S::Stacks, 2, 7), (S::Tenement, 3, 7), (S::BalconySlab, 4, 255), (S::Courtyard, 3, 8), (S::Crystal, 8, 255), (S::Villas, 2, 2),
    (S::Shophouse, 2, 4), (S::PodiumOffice, 6, 255), (S::SlabTower, 10, 255), (S::TwistTower, 12, 255), (S::RustyWarehouse, 1, 3),
    (S::Factory, 1, 1), (S::Datacenter, 1, 1), (S::Depot, 2, 2), (S::Club, 1, 1), (S::Cinema, 2, 2), (S::Precinct, 2, 2), (S::Library, 3, 3),
    (S::Courthouse, 3, 5), (S::PowerNuclear, 1, 1), (S::BusDepot, 2, 2), (S::Station, 2, 2), (S::WalledCity, 6, 255), (S::PencilTower, 3, 255),
    (S::NeonTower, 3, 255), (S::FabPlant, 1, 1), (S::PowerHydro, 3, 3), (S::PowerTidal, 2, 2), (S::FerryTerminal, 1, 1), (S::PoliceStation, 2, 2),
    (S::FireStation, 2, 2), (S::Hospital, 4, 4), (S::School, 2, 2), (S::DispatchCenter, 1, 1), (S::FishProcessing, 1, 1), (S::Vertiport, 1, 1),
    (S::CentralStation, 1, 1), (S::Mechanic, 1, 1), (S::CarDealer, 1, 1), (S::TrashCompany, 1, 1), (S::BikeShop, 1, 3), (S::CowFarm, 1, 1),
    (S::ChickenFarm, 1, 1), (S::FishGutting, 1, 1), (S::FishStickFactory, 3, 3), (S::SeafoodRestaurant, 1, 1), (S::GolfRange, 2, 2),
    (S::ArtStudio, 2, 5), (S::Gallery, 1, 1), (S::MarinaSmall, 1, 1), (S::MarinaLarge, 2, 2), (S::FishingPortSmall, 1, 1),
    (S::FishingPortLarge, 1, 1), (S::TrailerPark, 1, 1), (S::Suburb, 1, 2), (S::McMansion, 2, 2), (S::Mansion, 3, 3), (S::Museum, 3, 3),
    (S::Supertall, 10, 255), (S::University, 3, 3), (S::BeachResort, 1, 7), (S::WaterfrontHotel, 2, 255), (S::CivicTower, 4, 12),
    (S::ArtMuseum, 1, 1), (S::ScienceMuseum, 1, 1), (S::HistoryMuseum, 3, 3), (S::Observatory, 1, 1), (S::Aquarium, 1, 1),
    (S::ConventionCentre, 1, 1), (S::Cathedral, 1, 1), (S::CasinoResort, 1, 1), (S::DomeHouse, 2, 8), (S::SaucerHouse, 1, 8),
    (S::PopsicleDome, 5, 255), (S::TwinDomes, 2, 6), (S::DomePods, 2, 6), (S::CapsuleTower, 4, 255), (S::StiltTower, 9, 255), (S::DomeCampus, 1, 1),
    (S::StripMall, 2, 3), (S::Mall, 4, 4), (S::MegaMall, 4, 4), (S::BrickRow, 2, 4), (S::WarehouseLoft, 2, 12), (S::BrickWorkshop, 1, 2),
    (S::CornerPub, 2, 3), (S::UnionHall, 5, 7), (S::SawtoothFactory, 1, 1), (S::GasWorks, 1, 1), (S::LoftEstate, 5, 7), (S::AlleyWalkups, 2, 255),
    (S::StallRows, 1, 1), (S::FoodCourt, 1, 5), (S::TeaHouse, 2, 3), (S::LanternMarket, 2, 4), (S::AlleyWorkshops, 1, 2), (S::BackKitchens, 1, 1),
    (S::LanternCompound, 3, 3), (S::GardenHouse, 2, 3), (S::Bungalow, 1, 1), (S::CulDeSac, 2, 3), (S::ShoppingParade, 2, 3), (S::GardenCentre, 1, 1),
    (S::CornerCafe, 1, 2), (S::GardenManor, 3, 3), (S::PastelTerrace, 2, 6), (S::Boathouses, 1, 4), (S::BoardwalkCafe, 1, 2),
    (S::SeafoodShack, 1, 1), (S::AwningArcade, 2, 4), (S::BoutiqueHotel, 3, 7), (S::FishMarketHall, 1, 1), (S::NetSheds, 1, 1),
    (S::PastelVilla, 2, 2), (S::StoneHouse, 2, 5), (S::GabledRow, 2, 6), (S::CourtyardHouse, 2, 3), (S::MarketArcade, 2, 6), (S::GuildHall, 2, 5),
    (S::ClockTower, 3, 3), (S::OldInn, 2, 3), (S::WaterMill, 1, 4), (S::Tannery, 1, 1), (S::CobbledYard, 1, 2), (S::StoneManor, 2, 3),
    (S::TimberTerrace, 2, 4), (S::SolarTownhouses, 3, 3), (S::VineTower, 4, 10), (S::GlassMarketHall, 2, 2), (S::CoopStore, 1, 2),
    (S::RepairCafe, 1, 1), (S::BikeDepot, 1, 1), (S::SolarVilla, 2, 2), (S::CoLivingTower, 3, 255), (S::GlassLab, 1, 8), (S::AtriumOffice, 3, 255),
    (S::CampusQuad, 1, 8), (S::ResearchLab, 1, 8), (S::GlassPavilion, 1, 1), (S::TinShacks, 1, 2), (S::StiltHouses, 1, 2), (S::PatchStack, 2, 6),
    (S::TarpMarket, 1, 2), (S::CornerKiosk, 1, 2), (S::Shebeen, 1, 2), (S::ScrapYard, 1, 1), (S::LeanToWorkshop, 1, 1), (S::BigManCompound, 2, 2),
    (S::Diner, 1, 1), (S::NoodleBar, 2, 3), (S::PizzaPlace, 1, 2), (S::DriveThrough, 1, 1), (S::FoodHallShed, 1, 1), (S::FineDining, 1, 4),
    (S::BubbleTea, 1, 2), (S::Pub, 2, 3), (S::KaraokeBoxes, 3, 7), (S::Multiplex, 1, 1), (S::Theatre, 1, 6), (S::MusicHall, 1, 1),
    (S::BowlingAlley, 1, 1), (S::GameArcade, 1, 1), (S::Gym, 1, 5), (S::ComedyClub, 2, 3), (S::LedgeHouse, 2, 2), (S::PrairieHall, 3, 3),
    (S::FanLibrary, 2, 2), (S::CultureHouse, 3, 3), (S::BuildersYard, 1, 1), (S::BuildersMerchant, 1, 1), (S::FashionWholesale, 2, 5),
    (S::BarFlats, 3, 9), (S::Brownstone, 3, 7), (S::WalkUp, 4, 7), (S::PreWarBlock, 6, 255), (S::DecoSetback, 7, 255), (S::Bodega, 2, 5),
    (S::ChromeDiner, 1, 1), (S::TownHallClock, 3, 3), (S::TimberTower, 12, 12), (S::LighthouseHotel, 6, 6), (S::NyWarehouse, 1, 6),
    (S::FoodMarket, 1, 1), (S::StudioBlock, 2, 2), (S::PodiumTower, 2, 255), (S::EstateHouse, 1, 2),
];
/// Styles with no storeys to count: no lit window rows (yards, plants, parks,
/// landmarks, sheds).
pub(crate) const UNCOUNTED: &[Style] = &[
    S::MarketHall, S::Junkyard, S::TankFarm, S::ShackBar, S::Monument, S::ScrubLot, S::Garden, S::Plaza, S::ParkingLot, S::CarPark, S::PowerCoal,
    S::PowerSolar, S::PowerWind, S::FreightYard, S::PowerGeothermal, S::ShippingPort, S::Landmark, S::Stadium, S::Prison, S::Farmstead, S::OilField,
    S::Refinery, S::ContainerYard, S::TruckLot, S::TrashDepot, S::MetroEntrance, S::PowerBattery, S::Slaughterhouse, S::StripMine, S::FishMarket,
    S::Shacks, S::Huts, S::Smelter, S::Feedlot, S::ChemicalWorks, S::Beach, S::PierRestaurant, S::BeachBar, S::BoatRental, S::CivicBunker,
    S::Panopticon, S::PleasurePier, S::GrandPark, S::Zoo, S::BotanicalGarden, S::ConcertHall, S::AmusementPark, S::FoundryWorks, S::VerticalFarm,
    S::GreenhouseRows, S::ServerHall, S::StreetFoodLot, S::Landfill, S::Incinerator, S::RecyclingPlant, S::TransferStation, S::HillChapel,
    S::CableStation, S::Brewery, S::Distillery, S::BottlingPlant, S::CementWorks, S::BatchingPlant, S::SawMill, S::BikePark, S::BikeShelter,
    S::Campground,
    S::Glasshouse, S::WaterTowerMarket,
];
/// Styles whose storeys do not follow their floors in a simple range (towers
/// on podiums, crowns, domes, stepped forms): the card keeps the sim's floors.
pub(crate) const IRREGULAR: &[Style] = &[
    S::Fortress, S::CantileverMall, S::Casino, S::Arena, S::Megastructure, S::CapsuleHotel, S::NightMarket, S::Workshops, S::FlattedFactory,
    S::MegaHotel, S::SaucerStack, S::MillLofts, S::LighthouseCorner, S::StartupSheds, S::HelipadTower, S::SkyVilla, S::MegaBlock, S::SkySlab,
    S::DrugPlant, S::TextileMill, S::FusedBlock, S::ClinicRow, S::VenueTower, S::KaraokeTower, S::CastIronLoft,
];
