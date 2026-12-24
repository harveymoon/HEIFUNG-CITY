//! [r41-civic] The civic family's detail pass: civic and service buildings,
//! transit, parks and plazas, car parks. Detail goes into the shared bands
//! (no glow in a detail layer), the same seed draws the same building, and
//! the new detail adds no wall clashes.

use super::coplanar_tests::{clash_list, test_lots};
use super::*;
use crate::surface::Lod;

/// The kinds this pass dressed, with the land use they are drawn on.
pub(super) const DRESSED: [(Style, LandUse); 46] = [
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
    // [r41-civic third pass] The park lots were dressed in the second pass
    // but never checked.
    (Style::Plaza, LandUse::Park),
    (Style::Garden, LandUse::Park),
    (Style::ScrubLot, LandUse::Park),
];

fn draw(lot: &Lot, style: Style, lu: LandUse, floors: u8, tier: Tier, condition: f32, seed: u64) -> Geometry {
    // The kinds with grounds walk the plan the sim lays out for them (made
    // here as for a preview), as in the city and the viewer.
    let service = style.grounds_service();
    let extras = Extras { dynamic_lights: true, service, ..Extras::default() };
    generate_styled_extras(lot, lu, floors, tier, condition, seed, style, &BuildingRules::default(), &Palette::default(), &extras)
}

/// A middling lot of the test street (about 30 x 40 m), where the viewer's
/// civic buildings are drawn at their usual size.
fn mid_lot(lu: LandUse) -> Lot {
    nth_mid_lot(lu, 0)
}

/// The `n`-th lot of the test street nearest 1,200 m2.
fn nth_mid_lot(lu: LandUse, n: usize) -> Lot {
    let lots = test_lots(lu);
    let mut by_area: Vec<&Lot> = lots.iter().collect();
    by_area.sort_by(|a, b| (nd_sim::geom::polygon_area(&a.polygon).abs() - 1200.0).abs().total_cmp(&(nd_sim::geom::polygon_area(&b.polygon).abs() - 1200.0).abs()));
    by_area[n.min(by_area.len() - 1)].clone()
}

/// [r41-civic] The tiers the city draws a kind at: the park kinds each at
/// their own (`rules.rs`: a scrub lot is a poor park, a garden a middling
/// one, a plaza a dear one; the park's plan follows the tier), the rest at
/// every tier.
fn city_tiers(style: Style) -> &'static [Tier] {
    match style {
        Style::ScrubLot => &[Tier::Low],
        Style::Garden => &[Tier::Mid],
        Style::Plaza => &[Tier::High],
        _ => &[Tier::Low, Tier::Mid, Tier::High],
    }
}

/// [r41-civic] The lot a kind is drawn on in these tests: the park kinds
/// each on a lot of their own (on one lot at one tier they drew the same
/// park), the rest on the middling lot.
fn lot_for(style: Style, lu: LandUse) -> Lot {
    match style {
        Style::ScrubLot => nth_mid_lot(lu, 0),
        Style::Garden => nth_mid_lot(lu, 1),
        Style::Plaza => nth_mid_lot(lu, 2),
        _ => mid_lot(lu),
    }
}

/// [r45-people] A stadium's crowd are people, each on a seat of their own up
/// the rows and facing the pitch, about half in the home side's shirt and
/// some in the visitors', most of them seated; the two teams are on the grass
/// in their kits, and the grass takes the light: only the lamps glow (a green
/// sheet that glowed lay over it, and nobody had a shadow on it).
#[test]
fn a_stadiums_crowd_sits_on_its_rows() {
    use crate::people::{Duty, Stance};
    let lot = lot_for(Style::Stadium, LandUse::Civic);
    let g = draw(&lot, Style::Stadium, LandUse::Civic, 3, Tier::Mid, 1.0, 5);
    let rig = g.games.first().expect("a stadium has its game");
    let count = |of: &[crate::people::StandIn], f: &dyn Fn(&crate::people::StandIn) -> bool| of.iter().filter(|s| f(s)).count();
    let all = rig.stands.len();
    assert!(all > 150, "{all} in the stands");
    let (home, away) = (count(&rig.stands, &|s| s.key.duty == Duty::HomeFan), count(&rig.stands, &|s| s.key.duty == Duty::AwayFan));
    assert!(home * 100 > all * 30 && home * 100 < all * 60 && away > 0 && away * 3 < home, "{home} for the home side and {away} for the visitors of {all}");
    assert!(count(&rig.stands, &|s| s.key.stance == Stance::Bench) * 4 > all * 3);
    let middle = rig.stands.iter().map(|s| s.at).sum::<Vec3>() / all as f32;
    // The floodlights reach everyone.
    let (light, _, rim) = rig.light.expect("floodlights");
    assert!(rig.stands.iter().chain(&rig.players).all(|s| (s.at - light).angle_between(Vec3::NEG_Y) < rim), "someone sits in the dark");
    for (i, a) in rig.stands.iter().enumerate() {
        assert!(rig.stands[..i].iter().all(|b| a.at.distance(b.at) > 0.42), "two on the seat at {}", a.at);
        let double = |b: &crate::people::StandIn| crate::people::PersonKey { stance: a.key.stance, ..b.key } == a.key;
        assert!(!rig.stands[..i].iter().any(|b| a.at.distance(b.at) < 0.9 && double(b)), "someone at {} beside their double", a.at);
        let to = (middle - a.at) * Vec3::new(1.0, 0.0, 1.0);
        assert!(to.normalize().dot(Vec3::new(a.yaw.cos(), 0.0, a.yaw.sin())) > 0.8, "someone at {} looks away from the pitch", a.at);
    }
    assert_eq!((count(&rig.players, &|s| s.key.duty == Duty::Home), count(&rig.players, &|s| s.key.duty == Duty::Away)), (11, 11));
    let top = rig.stands.iter().map(|s| s.at.y).fold(0.0, f32::max);
    let lit: Vec<f32> = rig.pitch.iter().filter(|(s, _)| s.is_glow()).flat_map(|(_, m)| m.positions.iter().map(|p| p[1])).collect();
    assert!(!lit.is_empty() && lit.iter().all(|y| *y > top), "something other than the lamps glows");
}

/// Not a check: the triangles of each dressed kind per band (base, mid,
/// near, close) at each tier, for the round's before/after table
/// (`cargo test -p nd_procgen civic_triangle_table -- --ignored --nocapture`).
#[test]
#[ignore]
fn civic_triangle_table() {
    for (style, lu) in DRESSED {
        let lot = lot_for(style, lu);
        for &tier in city_tiers(style) {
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
        let lot = lot_for(style, lu);
        for &tier in city_tiers(style) {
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
        let lot = lot_for(style, lu);
        let tier = city_tiers(style)[city_tiers(style).len() / 2];
        let a = draw(&lot, style, lu, 3, tier, 0.6, 3);
        let b = draw(&lot, style, lu, 3, tier, 0.6, 4);
        assert!(a != b, "{style:?}: seeds 3 and 4 draw the same building");
    }
}

/// The new detail adds no clash on a wall: the wall clashes of the whole
/// building are those of its base mesh alone.
#[test]
fn civic_detail_adds_no_wall_clashes() {
    let mut bad = Vec::new();
    for (style, lu) in DRESSED {
        let lot = lot_for(style, lu);
        let tiers: Vec<Tier> = city_tiers(style).iter().copied().filter(|t| *t != Tier::Mid || city_tiers(style).len() == 1).collect();
        for tier in tiers {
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

/// [r41-civic] The three park kinds, each on its own lot at its own tier,
/// are three different parks.
#[test]
fn park_kinds_draw_their_own_parks() {
    let tris: Vec<usize> = [Style::ScrubLot, Style::Garden, Style::Plaza].iter().map(|&s| draw(&lot_for(s, LandUse::Park), s, LandUse::Park, 3, city_tiers(s)[0], 0.6, 11).triangle_count()).collect();
    assert!(tris[0] != tris[1] && tris[1] != tris[2] && tris[0] != tris[2], "scrub lot, garden and plaza draw alike: {tris:?}");
}

/// [r41-civic] The ministry draws its porte-cochere on a civic lot: a slab
/// 4.8-5.7 m up out over the front (it never showed: it wanted more room
/// than the civic setback gives).
#[test]
fn ministry_draws_its_porte_cochere() {
    let lot = mid_lot(LandUse::Civic);
    let g = draw(&lot, Style::Ministry, LandUse::Civic, 3, Tier::Mid, 0.6, 11);
    let m = g.get(crate::surface::Surface::Concrete);
    let slab = m.positions.iter().filter(|p| (p[1] - 5.7).abs() < 0.002).count();
    assert!(slab >= 4, "no porte-cochere slab top at 5.7 m");
}
