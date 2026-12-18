//! [r41-civic] The civic family's detail pass: civic and service buildings,
//! transit, parks and plazas, car parks. Detail goes into the shared bands
//! (no glow in a detail layer), the same seed draws the same building, and
//! the new detail adds no wall clashes.

use super::coplanar_tests::{clash_list, test_lots};
use super::*;
use crate::surface::Lod;

/// The kinds this pass dressed, with the land use they are drawn on.
pub(super) const DRESSED: [(Style, LandUse); 43] = [
    (Style::PoliceStation, LandUse::Civic),
    (Style::FireStation, LandUse::Civic),
    (Style::Hospital, LandUse::Civic),
    (Style::School, LandUse::Civic),
    (Style::DispatchCenter, LandUse::Civic),
    (Style::Precinct, LandUse::Civic),
    (Style::Ministry, LandUse::Civic),
    (Style::Library, LandUse::Civic),
    (Style::Courthouse, LandUse::Civic),
    (Style::Prison, LandUse::Civic),
    (Style::CivicBunker, LandUse::Civic),
    (Style::CivicTower, LandUse::Civic),
    (Style::ParkingLot, LandUse::Commercial),
    (Style::CarPark, LandUse::Commercial),
    (Style::BusDepot, LandUse::Civic),
    (Style::MetroEntrance, LandUse::Civic),
    (Style::BikePark, LandUse::Civic),
    (Style::BikeShelter, LandUse::Civic),
    // The second pass: monuments, attractions, story landmarks, stations.
    (Style::Monument, LandUse::Civic),
    (Style::Landmark, LandUse::Civic),
    (Style::Panopticon, LandUse::Civic),
    (Style::CentralStation, LandUse::Civic),
    (Style::CableStation, LandUse::Civic),
    (Style::Stadium, LandUse::Civic),
    (Style::ArtMuseum, LandUse::Civic),
    (Style::ScienceMuseum, LandUse::Civic),
    (Style::HistoryMuseum, LandUse::Civic),
    (Style::PleasurePier, LandUse::Civic),
    (Style::Zoo, LandUse::Civic),
    (Style::Observatory, LandUse::Civic),
    (Style::Aquarium, LandUse::Civic),
    (Style::BotanicalGarden, LandUse::Civic),
    (Style::ConcertHall, LandUse::Civic),
    (Style::AmusementPark, LandUse::Civic),
    (Style::ConventionCentre, LandUse::Civic),
    (Style::Cathedral, LandUse::Civic),
    (Style::CasinoResort, LandUse::Civic),
    (Style::GrandPark, LandUse::Civic),
    (Style::TownHallClock, LandUse::Civic),
    (Style::Glasshouse, LandUse::Civic),
    (Style::WaterTowerMarket, LandUse::Civic),
    (Style::TimberTower, LandUse::Civic),
    (Style::LighthouseHotel, LandUse::Civic),
];

fn draw(lot: &Lot, style: Style, lu: LandUse, floors: u8, tier: Tier, condition: f32, seed: u64) -> Geometry {
    // The kinds with grounds walk the plan the sim lays out for them (made
    // here as for a preview), as in the city.
    use nd_sim::ServiceKind as K;
    let service = match style {
        Style::GrandPark => Some(K::GrandPark),
        Style::Zoo => Some(K::Zoo),
        Style::BotanicalGarden => Some(K::BotanicalGarden),
        Style::PleasurePier => Some(K::Pier),
        Style::AmusementPark => Some(K::AmusementPark),
        _ => None,
    };
    let extras = Extras { dynamic_lights: true, service, ..Extras::default() };
    generate_styled_extras(lot, lu, floors, tier, condition, seed, style, &BuildingRules::default(), &Palette::default(), &extras)
}

/// A middling lot of the test street (about 30 x 40 m), where the viewer's
/// civic buildings are drawn at their usual size.
fn mid_lot(lu: LandUse) -> Lot {
    let lots = test_lots(lu);
    let mut by_area: Vec<&Lot> = lots.iter().collect();
    by_area.sort_by(|a, b| (nd_sim::geom::polygon_area(&a.polygon).abs() - 1200.0).abs().total_cmp(&(nd_sim::geom::polygon_area(&b.polygon).abs() - 1200.0).abs()));
    by_area[0].clone()
}

/// Not a check: the triangles of each dressed kind per band (base, mid,
/// near, close) at each tier, for the round's before/after table
/// (`cargo test -p nd_procgen civic_triangle_table -- --ignored --nocapture`).
#[test]
#[ignore]
fn civic_triangle_table() {
    for (style, lu) in DRESSED {
        let lot = mid_lot(lu);
        for tier in [Tier::Low, Tier::Mid, Tier::High] {
            let g = draw(&lot, style, lu, 3, tier, 0.6, 11);
            println!(
                "TRI {:?} {:?} area {:.0} base {} mid {} near {} close {}",
                style,
                tier,
                nd_sim::geom::polygon_area(&lot.polygon).abs(),
                g.base_triangle_count(),
                g.detail_triangle_count(Lod::Mid),
                g.detail_triangle_count(Lod::Near),
                g.detail_triangle_count(Lod::Close)
            );
        }
    }
}

/// Every dressed kind draws the same twice from its seed, has mid and near
/// detail, and never puts glow into a detail layer.
#[test]
fn civic_detail_is_banded_and_deterministic() {
    for (style, lu) in DRESSED {
        let lot = mid_lot(lu);
        for tier in [Tier::Low, Tier::Mid, Tier::High] {
            let g = draw(&lot, style, lu, 3, tier, 0.6, 19);
            assert!(g == draw(&lot, style, lu, 3, tier, 0.6, 19), "{style:?} {tier:?}: not the same twice");
            assert!(g.detail_triangle_count(Lod::Near) > 0, "{style:?} {tier:?}: no near detail");
            assert!(g.detail_triangle_count(Lod::Mid) > 0, "{style:?} {tier:?}: no mid detail");
            for l in Lod::DETAIL {
                assert!(g.detail_iter(l).all(|(s, _)| !s.is_glow()), "{style:?} {tier:?}: glow in the {l:?} layer");
            }
        }
    }
}

/// Two buildings of one kind are not the same building: different seeds
/// draw different detail.
#[test]
fn civic_kinds_vary_by_seed() {
    for (style, lu) in DRESSED {
        let lot = mid_lot(lu);
        let a = draw(&lot, style, lu, 3, Tier::Mid, 0.6, 3);
        let b = draw(&lot, style, lu, 3, Tier::Mid, 0.6, 4);
        assert!(a != b, "{style:?}: seeds 3 and 4 draw the same building");
    }
}

/// The new detail adds no clash on a wall: the wall clashes of the whole
/// building are those of its base mesh alone.
#[test]
fn civic_detail_adds_no_wall_clashes() {
    let mut bad = Vec::new();
    for (style, lu) in DRESSED {
        let lot = mid_lot(lu);
        for tier in [Tier::Low, Tier::High] {
            let g = draw(&lot, style, lu, 3, tier, 0.5, 42);
            let mut bare = g.clone();
            bare.detail = Default::default();
            let walls = |g: &Geometry| clash_list(g).into_iter().filter(|c| c.normal[1].abs() < 0.5).collect::<Vec<_>>();
            let (all, base) = (walls(&g), walls(&bare));
            if all.len() > base.len() {
                bad.push(format!("{style:?} {tier:?}: {} new, e.g. {}", all.len() - base.len(), all.iter().filter(|c| !base.iter().any(|b| b.what == c.what)).take(4).map(|c| c.what.clone()).collect::<Vec<_>>().join("\n  ")));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
