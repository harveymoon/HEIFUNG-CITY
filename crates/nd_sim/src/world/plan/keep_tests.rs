//! [r25-keep] (PT30-13) Road works and rezoning never silently demolish:
//! the T-junction, the widened street, the repaint, the preview against
//! what implementing does, and a rebuild with nothing changed.

use super::*;
use crate::world::test_util::{finish_all, rect};
use std::collections::BTreeSet;

fn road(points: Vec<Vec2>, lanes: u8) -> Gesture {
    Gesture::Road { points, lanes_fwd: lanes, lanes_bwd: lanes, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None }
}

/// A street along y = 0 with homes built on every lot of both sides
/// (north: y > 0, south: y < 0), and a second built street at y = 300.
fn built_street() -> (World, GestureId) {
    let mut w = World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    // [r42-hkbugs] Enough to buy out what the works take.
    w.economy.treasury = 10_000_000.0;
    let main = w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(-400.0, 300.0), Vec2::new(400.0, 300.0)], 1, 1);
    w.add_zone(rect(-300.0, 8.0, 600.0, 50.0), LandUse::Residential);
    w.add_zone(rect(-300.0, -58.0, 600.0, 50.0), LandUse::Residential);
    w.add_zone(rect(-300.0, 308.0, 600.0, 50.0), LandUse::Residential);
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none()).map(|(id, _)| id).collect();
    for l in lots {
        w.build_on(l);
    }
    finish_all(&mut w);
    assert!(w.project.as_ref().is_none_or(|p| p.is_empty()));
    (w, main)
}

fn standing(w: &World) -> BTreeSet<BuildingId> {
    w.buildings.iter().filter(|(_, b)| b.demolition.is_none()).map(|(id, _)| id).collect()
}

/// Every standing building with its lot's outline and centre.
fn places(w: &World) -> Vec<(BuildingId, Vec<Vec2>, Vec2)> {
    standing(w).into_iter().map(|b| (b, w.lots[w.buildings[b].lot].polygon.clone(), w.lots[w.buildings[b].lot].center)).collect()
}

/// Implement the active project; (what the preview listed, what went).
fn implement(w: &mut World) -> (BTreeSet<BuildingId>, BTreeSet<BuildingId>) {
    let before = standing(w);
    let check = w.active_project_check();
    assert!(check.refusal.is_none(), "{:?}", check.refusal);
    let listed: BTreeSet<BuildingId> = check.lost.iter().copied().collect();
    assert_eq!(w.plan_impact(&check).lost.len(), listed.len(), "a row for every building listed");
    w.try_implement().expect("implemented");
    let after = standing(w);
    (listed, before.difference(&after).copied().collect())
}

#[test]
fn a_t_junction_into_a_built_street_takes_nothing_on_the_far_side() {
    let (mut w, _) = built_street();
    let before = places(&w);
    let south = before.iter().filter(|(_, _, c)| c.y < 0.0).count();
    let north = before.iter().filter(|(_, _, c)| c.y > 0.0 && c.y < 150.0).count();
    assert!(south >= 8 && north >= 8, "both sides built: {south} south, {north} north");
    // A side street off the north side, into the street.
    let line = vec![Vec2::new(3.0, 0.0), Vec2::new(3.0, 200.0)];
    w.add_gesture(road(line.clone(), 1));
    let (listed, lost) = implement(&mut w);
    assert_eq!(listed, lost, "the plan listed exactly what implementing pulled down");
    for (b, poly, c) in &before {
        let from_road = poly.iter().map(|p| crate::geom::distance_to_polyline(*p, &line)).fold(f32::MAX, f32::min);
        if c.y < 0.0 {
            assert!(!lost.contains(b), "{} on the far side at {c} went down", w.buildings.get(*b).map_or("?", |x| &x.name));
            assert_eq!(&w.lots[w.buildings[*b].lot].polygon, poly, "a far-side lot at {c} was re-cut");
        }
        if lost.contains(b) {
            assert!(c.y > 0.0 && from_road < 9.0, "{c} went down {from_road} m from the new road");
            assert!(w.buildings.get(*b).and_then(|x| x.demolition.as_ref()).is_none_or(|d| d.reason == crate::buildings::DemolitionReason::RoadWorks), "bought out as road works");
        } else {
            let l = &w.lots[w.buildings[*b].lot];
            assert!(l.building == Some(*b) && l.polygon == *poly, "a standing building's lot at {c} changed");
        }
    }
    assert!(lost.len() <= 2, "only what the side street runs over: {}", lost.len());
}

/// [r46-tables] An airfield, a station and the base stand on ground of a
/// fixed shape, laid down again with every rebuild. It gives a wider street
/// its strip like any other lot: an airfield's lawn and wall lay across the
/// sidewalk and into the outer lane of 1,100 m of street in an island city.
/// What stands on it stays where it is, and so does the far side.
#[test]
fn a_widened_street_takes_its_strip_of_an_airfield_a_station_and_the_base() {
    use crate::rail::{Facility, RailFacility, ROAD_GAP, TRUNK_Y};
    let mut w = World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.economy.treasury = 50_000_000.0;
    // A street along the front of a station by the main line, and one with
    // an airfield on one side and the base on the other.
    let by_the_line = Vec2::new(-300.0, TRUNK_Y + 18.0);
    let plan = Facility::plan(RailFacility::Station, by_the_line, &w.roads).0;
    let y = (plan.front_mid() - plan.inward() * ROAD_GAP).y;
    let lines = [vec![Vec2::new(-700.0, y), Vec2::new(700.0, y)], vec![Vec2::new(-880.0, 0.0), Vec2::new(880.0, 0.0)]];
    let streets = [0, 1].map(|k| w.add_road(&lines[k], 1, 1));
    let field = w.place_airport(crate::airport::AirportSize::Airfield, Vec2::new(0.0, 150.0 + ROAD_GAP), Some(180.0)).expect("an airfield along the street");
    let station = w.place_rail_facility(RailFacility::Station, by_the_line).expect("a station between the street and the line");
    let base = w.place_military_base(Vec2::new(0.0, -80.0)).expect("a base across the street from it");
    finish_all(&mut w);
    let placed = [(field, 1), (station, 0), (base, 1)];
    let ground = |w: &World, b: BuildingId| w.lots[w.buildings[b].lot].clone();
    // How far its near and its far side are from the middle of its street.
    let sides = |w: &World, (b, street): (BuildingId, usize)| {
        let l = ground(w, b);
        let off: Vec<f32> = l.polygon.iter().map(|c| (c.y - lines[street][0].y).abs()).collect();
        (off.iter().copied().fold(f32::MAX, f32::min), off.iter().copied().fold(0.0, f32::max))
    };
    let before = placed.map(|p| sides(&w, p));
    for ((near, _), (b, _)) in before.iter().zip(placed) {
        assert!((7.5..9.5).contains(near), "{} stands by its street: {near}", w.buildings[b].name);
    }
    for lanes in [2, 3] {
        for (line, street) in lines.iter().zip(streets) {
            w.set_gesture(street, road(line.clone(), lanes), true);
        }
        let (listed, lost) = implement(&mut w);
        assert!(listed.is_empty() && lost.is_empty(), "a strip takes nothing down: {listed:?} {lost:?}");
        for (p, (_, far)) in placed.into_iter().zip(before) {
            let (name, l) = (w.buildings[p.0].name.clone(), ground(&w, p.0));
            let half = w.roads.segment(l.front_segment).corridor_half_width();
            let (near, still) = sides(&w, p);
            assert!(!crate::zoning::corridor_over(&l.polygon, &w.roads), "{lanes} lanes each way run over {name}");
            assert!((near - half).abs() < 0.05, "{name} ends where the sidewalk does: {near} for {half}");
            assert!((still - far).abs() < 0.01, "the far side of {name} moved: {far} -> {still}");
            assert!((l.entrance().y - lines[p.1][0].y).abs() - near < 0.05, "its door is on the side by the street");
        }
    }
}

#[test]
fn widening_a_street_takes_only_what_the_new_width_takes() {
    // One lane more each way: a 3.5 m strip off every front. The lots
    // shrink; nothing comes down.
    let (mut w, main) = built_street();
    let before = places(&w);
    w.set_gesture(main, road(vec![Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 2), true);
    let (listed, lost) = implement(&mut w);
    assert!(listed.is_empty() && lost.is_empty(), "a lane's strip takes no building: {}", lost.len());
    let mut shrunk = 0;
    for (b, poly, c) in &before {
        let l = &w.lots[w.buildings[*b].lot];
        if c.y.abs() < 150.0 {
            let (was, now) = (crate::zoning::polygon_area(poly).abs(), l.area());
            assert!(now < was && now > was * (1.0 - KEEP_TRIM_AREA), "the lot at {c} lost its front strip: {was} -> {now}");
            assert!(!crate::zoning::corridor_over(&l.polygon, &w.roads), "the street still runs over the lot at {c}");
            shrunk += 1;
        } else {
            assert_eq!(&l.polygon, poly, "a lot on the other street changed");
        }
    }
    assert!(shrunk >= 16);

    // Two lanes more each way takes 7 m: the fronts on that street go
    // (bought out, as road works), the other street's stay as they are.
    let (mut w, main) = built_street();
    let before = places(&w);
    w.set_gesture(main, road(vec![Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 3), true);
    let (listed, lost) = implement(&mut w);
    assert_eq!(listed, lost);
    for (b, poly, c) in &before {
        if c.y.abs() < 150.0 {
            assert!(lost.contains(b), "the building at {c} lost 7 m of its lot and stayed");
        } else {
            assert!(!lost.contains(b) && w.lots[w.buildings[*b].lot].polygon == *poly);
        }
    }
}

#[test]
fn a_repaint_over_built_lots_demolishes_nothing_and_empty_lots_change() {
    let (mut w, _) = built_street();
    // Two homes on the north side come down first: empty lots in the area.
    let north: Vec<BuildingId> = places(&w).into_iter().filter(|(_, _, c)| c.y > 0.0 && c.y < 150.0).map(|(b, ..)| b).collect();
    for b in &north[..2] {
        w.demolish(*b);
        w.finish_demolition(*b);
    }
    w.rebuild_from_plan();
    let before = places(&w);
    let built_north: Vec<&(BuildingId, Vec<Vec2>, Vec2)> = before.iter().filter(|(_, _, c)| c.y > 0.0 && c.y < 150.0).collect();
    let empty_before = w.lots.values().filter(|l| l.building.is_none() && l.center.y > 0.0 && l.center.y < 150.0 && l.land_use == LandUse::Residential).count();
    assert!(empty_before >= 1 && built_north.len() >= 6);
    let day = w.clock.day() + 1;

    // Commercial painted over the whole north side.
    w.add_gesture(Gesture::Zone { polygon: rect(-300.0, 8.0, 600.0, 50.0), land_use: LandUse::Commercial });
    let check = w.active_project_check();
    assert!(check.lost.is_empty(), "a repaint lists nothing to demolish");
    let impact = w.plan_impact(&check);
    assert_eq!(impact.staying.len(), built_north.len(), "every home in the area is listed as staying");
    assert!(impact.staying_line().is_some_and(|l| l.contains("stay")) && impact.lost_line().is_none());
    let (_, lost) = implement(&mut w);
    assert!(lost.is_empty(), "rezoning demolished {} buildings", lost.len());
    for (b, poly, c) in &before {
        let l = &w.lots[w.buildings[*b].lot];
        assert!(l.building == Some(*b) && l.polygon == *poly, "the lot at {c} changed");
        assert_eq!(l.land_use, LandUse::Residential, "a standing home's lot keeps its use");
        if c.y > 0.0 && c.y < 150.0 {
            assert_eq!(w.rezoned_of(*b), Some(crate::estate::Rezoned { to: LandUse::Commercial, day }));
            assert!(w.rezoned_note(*b).is_some_and(|n| n.contains("non-conforming") && n.contains("Commercial")));
        } else {
            assert_eq!(w.rezoned_of(*b), None);
        }
    }
    // The empty ground took the new zone at once.
    let empty: Vec<&Lot> = w.lots.values().filter(|l| l.building.is_none() && l.center.y > 0.0 && l.center.y < 150.0).collect();
    assert!(!empty.is_empty() && empty.iter().all(|l| l.land_use == LandUse::Commercial), "empty lots: {:?}", empty.iter().map(|l| l.land_use).collect::<Vec<_>>());
    // A second rebuild changes nothing and keeps the day it was rezoned.
    w.clock.tick += 3 * 1440;
    w.rebuild_from_plan();
    assert!(standing(&w).len() == before.len());
    assert_eq!(w.rezoned_of(built_north[0].0).map(|r| r.day), Some(day));

    // The new use arrives when a home goes: its lot takes the zone.
    let (gone, poly, _) = built_north[0].clone();
    let lot = w.buildings[gone].lot;
    w.demolish(gone);
    w.settle_rezoned_lots();
    assert_eq!(w.lots[lot].land_use, LandUse::Commercial, "a lot being cleared takes the new zone");
    assert_eq!(w.lots[lot].polygon, poly);
    assert!(!w.estate.rezoned.contains_key(&lot));
    w.finish_demolition(gone);
    assert!(w.lots[lot].building.is_none() && w.lots[lot].usable());

    // It survives a save.
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert_eq!(back.estate.rezoned, w.estate.rezoned);
    assert_eq!(back.rezoned_of(built_north[1].0).map(|r| r.to), Some(LandUse::Commercial));
}

#[test]
fn erasing_a_zone_lists_what_it_clears_before_it_does() {
    let (mut w, _) = built_street();
    let before = places(&w);
    let ids: Vec<usize> = w.parcels.parcels.iter().enumerate().filter(|(_, p)| p.center.y > 300.0 && p.land_use.is_some()).map(|(i, _)| i).collect();
    let (_, n) = w.paint_parcels(&ids, None, None);
    assert!(n > 0);
    let (listed, lost) = implement(&mut w);
    assert!(!lost.is_empty(), "erasing the zone clears it");
    assert_eq!(listed, lost, "and the plan listed exactly those");
    for (b, _, c) in &before {
        assert_eq!(lost.contains(b), c.y > 300.0, "{c}");
    }
    assert!(lost.iter().all(|b| w.buildings.get(*b).and_then(|x| x.demolition.as_ref()).is_none_or(|d| d.reason == crate::buildings::DemolitionReason::Bulldozed)));
}

#[test]
fn a_roundabout_on_a_built_street_takes_only_what_it_covers() {
    let (mut w, _) = built_street();
    let before = places(&w);
    w.add_gesture(Gesture::Roundabout { center: Vec2::new(40.0, 0.0), radius: 14.0, lanes: 1, level: 0.0 });
    let (listed, lost) = implement(&mut w);
    assert_eq!(listed, lost);
    for (b, poly, c) in &before {
        if lost.contains(b) {
            let d = poly.iter().map(|p| p.distance(Vec2::new(40.0, 0.0))).fold(f32::MAX, f32::min);
            assert!(d < 14.0 + 12.0, "{c} went down {d} m from the ring's centre");
        } else if c.distance(Vec2::new(40.0, 0.0)) > 60.0 {
            assert_eq!(&w.lots[w.buildings[*b].lot].polygon, poly, "a lot at {c}, far from the ring, changed");
        }
    }
}

#[test]
fn a_saved_city_rebuilt_with_nothing_changed_keeps_everything() {
    let (w, _) = built_street();
    let mut back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    let before = places(&back);
    assert_eq!(before.len(), standing(&w).len());
    back.rebuild_from_plan();
    let after = places(&back);
    assert_eq!(before, after, "a rebuild with nothing changed moved or took a building");
    assert!(back.estate.rezoned.is_empty());
    // A save from before `rezoned` was kept loads with none.
    let text = w.to_ron().unwrap();
    assert!(text.contains("rezoned"));
    let old: String = text.lines().filter(|l| !l.trim_start().starts_with("rezoned")).collect::<Vec<_>>().join("\n");
    let old = World::from_ron(&old).expect("an older save loads");
    assert!(old.estate.rezoned.is_empty());
}
