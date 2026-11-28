//! [r19-nature] Nature parks: painted on a hillside they leave its ground as
//! it lies (no pad, no walls, no shelves), their trails keep a walkable
//! grade, they work on flat land too, a plain park too steep to level is one
//! (and is built, so it can be picked), and they survive a save.

use super::*;
use crate::landscape::{LandscapeParams, LandscapePreset, BANK_HEIGHT};
use crate::nature_park::{trail_steepest, NATURE_SUBZONE, WALKABLE_GRADE};

fn hilly_world() -> World {
    let mut w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::Plains, 7), ..WorldConfig::test_town() });
    w.economy.treasury = 1e9;
    w
}

/// A dry spot well clear of the water, 200..700 m out.
fn dry_spot(w: &World) -> Vec2 {
    let mut y = -700.0;
    while y <= 700.0 {
        let mut x = -700.0;
        while x <= 700.0 {
            let p = Vec2::new(x, y);
            if x.abs().max(y.abs()) >= 200.0 && w.landscape.water_distance(p) > 150.0 {
                return p;
            }
            x += 40.0;
        }
        y += 40.0;
    }
    panic!("no dry spot");
}

/// The land round `at` replaced by a plane rising `slope` along +y.
fn plane(w: &mut World, at: Vec2, slope: f32) {
    w.landscape.reshape_for_test(move |p, h| {
        let d = p - at;
        if d.x.abs() > 400.0 || d.y.abs() > 400.0 {
            return h;
        }
        60.0 + slope * d.y.clamp(-350.0, 350.0)
    });
}

fn natural(w: &World, p: Vec2) -> f32 {
    w.landscape.height(p).max(BANK_HEIGHT)
}

/// A street along the contour of a hillside rising `slope` (flat with
/// `slope` None), and the parcels up the hill from it painted park: a
/// nature park, or a plain one.
fn hillside_park(slope: Option<f32>, nature: bool) -> (World, Vec<LotId>) {
    hillside_park_with(slope, Some(nature))
}

/// [`hillside_park`]; `None` leaves the parcels unzoned (the ground as the
/// street alone shapes it).
fn hillside_park_with(slope: Option<f32>, nature: Option<bool>) -> (World, Vec<LotId>) {
    let mut w = match slope {
        Some(_) => hilly_world(),
        None => {
            let mut w = World::new(WorldConfig::test_town());
            w.economy.treasury = 1e9;
            w
        }
    };
    let at = if slope.is_some() { dry_spot(&w) } else { Vec2::new(0.0, 0.0) };
    if let Some(s) = slope {
        plane(&mut w, at, s);
    }
    w.add_road(&[at - Vec2::new(120.0, 0.0), at + Vec2::new(120.0, 0.0)], 1, 1);
    let ids: Vec<usize> = w.parcels.in_circle(at + Vec2::new(0.0, 25.0), 70.0).into_iter().filter(|&i| w.parcels.parcels[i].center.y > at.y + 3.0 && w.parcels.parcels[i].street_frontage).collect();
    assert!(ids.len() >= 2, "parcels up the hill ({})", ids.len());
    if let Some(nature) = nature {
        let (_, n) = w.paint_parcels_with(&ids, Some(LandUse::Park), nature.then_some(NATURE_SUBZONE), None);
        assert!(n >= 2);
    }
    w.implement();
    if nature.is_none() {
        return (w, Vec::new());
    }
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.land_use == LandUse::Park && l.center.y > at.y && l.center.distance(at) < 120.0).map(|(id, _)| id).collect();
    assert!(!lots.is_empty(), "park lots");
    (w, lots)
}

/// Points well inside a lot (3 m in from its edge, 8 m off any way).
fn inner_points(w: &World, lot: LotId) -> Vec<Vec2> {
    let l = &w.lots[lot];
    let (lo, hi) = crate::geom::bounds(&l.polygon);
    let mut out = Vec::new();
    let mut y = lo.y;
    while y <= hi.y {
        let mut x = lo.x;
        while x <= hi.x {
            let p = Vec2::new(x, y);
            if l.contains(p) && crate::geom::distance_to_outline(p, &l.polygon) >= 1.0 && w.roads.segments_near(p, 14.0).is_empty() {
                out.push(p);
            }
            x += 3.0;
        }
        y += 3.0;
    }
    out
}

#[test]
fn a_nature_park_leaves_the_hillside_as_it_lies() {
    let (w, lots) = hillside_park(Some(0.35), true);
    // The same hillside with the parcels left unzoned.
    let (bare, _) = hillside_park_with(Some(0.35), None);
    let mut checked = 0;
    for &id in &lots {
        let l = &w.lots[id];
        assert!(l.shore.nature, "painted nature park");
        assert!(!l.landlocked);
        assert!(l.park.as_ref().is_some_and(|p| p.nature.is_some()), "laid out as one");
        assert!(!crate::landscape::walled_terrace(&w.landscape, l, w.lot_pad(id)), "not a walled terrace");
        assert!(!w.ground.steps.contains_key(&id), "not stepped");
        assert!(!w.ground.retaining.iter().any(|r| r.lot == id), "no retaining wall round it");
        for p in inner_points(&w, id) {
            let moved = (w.ground_height(p) - bare.ground_height(p)).abs();
            assert!(moved < 0.05, "the ground moved {moved:.2} m at {p} (lot {})", l.center);
            // and that is the land itself, but where the street's own
            // earthworks reach (a few tenths of a metre at most)
            assert!((w.ground_height(p) - natural(&w, p)).abs() < 0.5);
            checked += 1;
        }
    }
    assert!(checked >= 10, "points checked ({checked})");
}

/// The same park painted plain on the same hillside: shelved (what Harvey
/// saw), so the test above means something.
#[test]
fn a_plain_park_on_the_same_hillside_is_shelved() {
    let (w, lots) = hillside_park(Some(0.35), false);
    let moved = lots.iter().flat_map(|&id| inner_points(&w, id)).map(|p| (w.ground_height(p) - natural(&w, p)).abs()).fold(0.0f32, f32::max);
    assert!(moved > 1.5, "a plain park is levelled: {moved:.1} m");
    assert!(lots.iter().all(|id| !w.lots[*id].shore.nature));
}

#[test]
fn nature_park_trails_keep_a_walkable_grade_with_benches_and_a_viewpoint() {
    let (w, lots) = hillside_park(Some(0.35), true);
    let mut climbing = 0.0f32;
    for &id in &lots {
        let l = &w.lots[id];
        let p = l.park.as_ref().unwrap();
        let worst = trail_steepest(p, &w.landscape, &l.polygon);
        assert!(worst <= WALKABLE_GRADE, "trail on lot {} ({:.0} m2, planned at {:.3}) climbs {worst:.3}", l.center, l.area(), p.nature.as_ref().unwrap().steepest);
        let n = p.nature.as_ref().unwrap();
        let (vp, _) = n.viewpoint.expect("a viewpoint");
        assert!(l.contains(vp));
        assert!(!p.benches.is_empty(), "benches");
        assert!(p.features.is_empty(), "no lawns' features");
        assert!(p.paths.iter().all(|path| path.len() >= 2));
        climbing = climbing.max(n.relief);
    }
    assert!(climbing > 8.0, "the lots climb the hill ({climbing:.1} m)");
}

#[test]
fn a_nature_park_on_flat_land_has_trails_and_benches() {
    let (w, lots) = hillside_park(None, true);
    for &id in &lots {
        let l = &w.lots[id];
        assert!(l.shore.nature);
        let p = l.park.as_ref().unwrap();
        assert!(p.nature.as_ref().is_some_and(|n| n.viewpoint.is_some()));
        assert!(trail_steepest(p, &w.landscape, &l.polygon) < 0.02);
        assert!(!p.benches.is_empty());
    }
}

/// [r19-nature] Harvey's park lots up a mountainside were too steep to
/// level: landlocked, never built, so a click picked nothing and the
/// ground stood in shelves. Now such a park is a nature park: built, and
/// its ground left alone.
#[test]
fn a_park_too_steep_to_level_is_a_nature_park_and_is_built() {
    let (mut w, lots) = hillside_park(Some(2.2), false);
    let id = *lots.iter().find(|id| w.lots[**id].shore.nature).expect("a steep plain park is a nature park");
    assert!(!w.lots[id].landlocked, "not rough land");
    assert!(w.lots[id].park.as_ref().is_some_and(|p| p.nature.is_some()));
    let street = *lots.iter().find(|id| w.lots[**id].shore.nature && w.lots[**id].building.is_none()).unwrap_or(&id);
    let b = w.build_park(street).expect("the park is built");
    w.finish_construction(b);
    w.refresh_parks();
    assert!(w.parks.of(b).is_some(), "a park the city keeps");
}

#[test]
fn a_nature_park_survives_a_save() {
    let (w, lots) = hillside_park(Some(0.35), true);
    let back = World::from_ron(&w.to_ron().unwrap()).expect("loads");
    for &id in &lots {
        assert!(back.lots[id].shore.nature);
        assert_eq!(back.lots[id].park.as_ref().and_then(|p| p.nature.clone()), w.lots[id].park.as_ref().and_then(|p| p.nature.clone()));
        for p in inner_points(&back, id).into_iter().take(5) {
            assert!((back.ground_height(p) - natural(&back, p)).abs() < 0.15);
        }
    }
}

/// Painting plain park over a nature park makes it a plain park again.
#[test]
fn plain_park_paint_over_a_nature_park_turns_it_back() {
    let (mut w, lots) = hillside_park(Some(0.35), true);
    let ids: Vec<usize> = (0..w.parcels.parcels.len()).filter(|&i| w.parcels.parcels[i].lot.is_some_and(|l| lots.contains(&l))).collect();
    let (_, n) = w.paint_parcels(&ids, Some(LandUse::Park), None);
    assert!(n >= 1, "repainted");
    w.implement();
    assert!(w.lots.values().filter(|l| l.land_use == LandUse::Park).all(|l| !l.shore.nature || crate::world::nature_park::too_steep_to_level(&w.landscape, l)));
}
