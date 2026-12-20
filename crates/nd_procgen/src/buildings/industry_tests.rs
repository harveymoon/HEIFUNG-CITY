//! [r41-industry] Industry, port and rail buildings: the triangle table
//! (per kind and band, `--ignored --nocapture industry_triangle_table`) and
//! the checks on the industrial fixtures (`parts::industry`).

use super::sweep_tests::{lot_of, rect};
use super::*;
use crate::surface::Lod;

/// Every kind drawn by the industry, port and rail generators.
pub(crate) const INDUSTRY_KINDS: &[Style] = &[
    Style::Junkyard, Style::RustyWarehouse, Style::Factory, Style::TankFarm, Style::Datacenter, Style::Depot,
    Style::Farmstead, Style::OilField, Style::Refinery, Style::ContainerYard, Style::FishProcessing, Style::TruckLot,
    Style::Workshops, Style::FlattedFactory, Style::FabPlant,
    Style::SawtoothFactory, Style::FoundryWorks, Style::GasWorks,
    Style::Mechanic, Style::CarDealer, Style::BikeShop, Style::FishMarket, Style::SeafoodRestaurant, Style::GolfRange, Style::ArtStudio, Style::Gallery,
    Style::MarinaSmall, Style::MarinaLarge, Style::FishingPortSmall, Style::FishingPortLarge,
    Style::PastelTerrace, Style::Boathouses, Style::LighthouseCorner, Style::BoardwalkCafe, Style::SeafoodShack, Style::AwningArcade, Style::BoutiqueHotel, Style::FishMarketHall, Style::NetSheds, Style::PastelVilla,
    Style::Station, Style::FreightYard,
    Style::PowerCoal, Style::PowerSolar, Style::PowerWind, Style::PowerNuclear, Style::PowerBattery,
    Style::PowerHydro, Style::PowerTidal, Style::PowerGeothermal, Style::ShippingPort, Style::FerryTerminal,
    Style::TrashDepot, Style::Landfill, Style::Incinerator, Style::RecyclingPlant, Style::TransferStation,
    Style::Vertiport,
];

/// Triangles of one kind: base, mid, near and close, summed over a 64 x 48 m
/// and a 36 x 30 m lot at three seeds, tiers and heights.
pub(crate) fn kind_triangles(style: Style) -> [usize; 4] {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let mut t = [0usize; 4];
    for (li, lot) in [lot_of(&rect(64.0, 48.0), 0.3, Vec2::new(40.0, 20.0)), lot_of(&rect(36.0, 30.0), 0.3, Vec2::new(40.0, 20.0))].iter().enumerate() {
        let lu = LandUse::Industrial;
        for (seed, floors, tier) in [(1u64, 2u8, Tier::Low), (7, 4, Tier::Mid), (13, 8, Tier::High)] {
            let g = generate_styled(lot, lu, floors, tier, 0.6, seed + li as u64, style, &rules, &pal);
            let mid = g.detail_triangle_count(Lod::Mid);
            let near = g.detail_triangle_count(Lod::Near);
            let close = g.detail_triangle_count(Lod::Close);
            t[0] += g.base_triangle_count();
            t[1] += mid;
            t[2] += near;
            t[3] += close;
        }
    }
    t.map(|x| x / 6)
}

#[test]
#[ignore]
fn industry_triangle_table() {
    println!("kind | base | mid | near | close (mean of 6 draws)");
    for s in INDUSTRY_KINDS {
        let t = kind_triangles(*s);
        println!("{s:?} | {} | {} | {} | {}", t[0], t[1], t[2], t[3]);
    }
}
