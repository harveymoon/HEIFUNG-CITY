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

/// The least and the most corner of `m`'s points, or `None` with no point.
fn corners<'m>(meshes: impl Iterator<Item = &'m crate::mesh::MeshData>) -> Option<(Vec3, Vec3)> {
    let mut points = meshes.flat_map(|m| m.positions.iter().map(|p| Vec3::from(*p)));
    let first = points.next()?;
    Some(points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
}

/// Each industrial fixture draws in the bands `parts::industry` names (what
/// reads from afar in the base, frames and shelters in Mid, rungs and slats
/// in Near), never under the ground nor over the height it was asked for,
/// and keeps on its lot; one with no room for itself draws nothing.
#[test]
fn industrial_fixtures_draw_in_their_bands_and_keep_to_their_place() {
    let rules = BuildingRules::default();
    let palette = Palette::default();
    let lot = lot_of(&rect(40.0, 30.0), 0.0, Vec2::ZERO);
    let finish = Finish { rules: rules.for_land_use(LandUse::Industrial), style: rules.style(Tier::Mid), palette: &palette };
    let c = Ctx::new(&lot, Style::Factory, LandUse::Industrial, 2, Tier::Mid, 0.5, 7, finish, &Extras::default());
    let front = Face::new(Vec2::new(-8.0, 0.0), Vec2::new(8.0, 0.0), Vec2::new(0.0, -1.0));
    let steel = [0.5, 0.5, 0.52];
    let ground: Vec<Vec3> = c.lot_poly.iter().map(|p| c.frame.to_world(p.x, p.y)).map(|w| Vec3::new(w.x, 0.0, w.y)).collect();
    let span = |at: fn(&Vec3) -> f32| ground.iter().map(at).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let ((west, east), (north, south)) = (span(|p| p.x), span(|p| p.z));
    let edge = c.lot_poly.iter().fold(f32::MIN, |m, p| m.max(p.x));
    type Draw<'a> = Box<dyn Fn(&mut Geometry) + 'a>;
    let dock = parts::Dock { sill: 1.2, shelter: true, bollards: false, apron: 7.0 };
    // name, bands (base, Mid, Near), its top, and the call.
    let fixtures: Vec<(&str, [bool; 3], f32, Draw)> = vec![
        ("drive-in door", [true, true, true], 4.8, Box::new(|g| parts::dock_door(g, &c, &front, 0.0, 3.6, 4.0, steel, parts::Dock::DRIVE_IN, 1))),
        ("dock door", [true, true, true], 5.0, Box::new(|g| parts::dock_door(g, &c, &front, 0.0, 2.8, 3.0, steel, dock, 1))),
        ("service door", [true, true, true], 2.7, Box::new(|g| parts::service_door(g, &c, &front, 0.0, steel, 1))),
        ("wall services", [true, false, true], 8.0, Box::new(|g| parts::fixture_services(g, &c, &front, 0.0, 8.0, 1))),
        ("tank ladder", [false, true, true], 10.2, Box::new(|g| parts::tank_ladder(g, &c, Vec2::ZERO, 3.0, 0.0, 9.0, Vec2::NEG_Y, steel))),
        ("pipe rack", [true, true, false], 5.6, Box::new(|g| parts::pipe_rack(g, &c, Vec2::new(-12.0, 0.0), Vec2::new(12.0, 0.0), 5.0, &[(0.2, steel), (0.15, steel)], steel))),
        ("eaves gutter", [false, true, true], 6.05, Box::new(|g| parts::eaves_gutter(g, &c, &front, 6.0, steel))),
        ("oil drums", [false, false, true], 0.92, Box::new(|g| parts::drums(g, &c, Vec2::ZERO, 6, 1))),
        ("windsock", [true, true, false], 6.4, Box::new(|g| parts::windsock(g, &c.frame, &palette, Vec2::ZERO, 0.0, 6.0, 2.0, steel))),
    ];
    let mut wrong = Vec::new();
    for (name, bands, top, draw) in &fixtures {
        let mut g = Geometry::default();
        draw(&mut g);
        let drawn = [g.base_triangle_count() > 0, g.detail_triangle_count(Lod::Mid) > 0, g.detail_triangle_count(Lod::Near) > 0];
        if drawn != *bands {
            wrong.push(format!("{name}: drawn in (base, Mid, Near) {drawn:?}, not {bands:?}"));
        }
        let (lo, hi) = corners(g.parts.iter().chain(g.detail.iter().flatten())).unwrap();
        if lo.y < -0.05 || hi.y > *top {
            wrong.push(format!("{name}: from {:.2} m to {:.2} m up, not 0 to {top}", lo.y, hi.y));
        }
        if lo.x < west - 0.1 || hi.x > east + 0.1 || lo.z < north - 0.1 || hi.z > south + 0.1 {
            wrong.push(format!("{name}: off its lot, {lo} to {hi}"));
        }
    }
    // No room: a ladder whose cage would hang over the lot's edge, and
    // drums past it.
    let mut g = Geometry::default();
    parts::tank_ladder(&mut g, &c, Vec2::new(edge - 3.4, 0.0), 3.0, 0.0, 9.0, Vec2::X, steel);
    parts::drums(&mut g, &c, Vec2::new(edge + 3.0, 0.0), 6, 1);
    if corners(g.parts.iter().chain(g.detail.iter().flatten())).is_some() {
        wrong.push("a ladder or drums with no room for them were drawn".into());
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
