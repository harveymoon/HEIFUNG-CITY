//! [waterfront] Lots that run down to the water, the trades that want
//! them, private jetties, and public beaches: access, weather and
//! contamination.

use super::*;
use crate::clock::SimClock;
use crate::landscape::{LandscapeParams, LandscapePreset, WaterKind};
use crate::mind::IdleMind;
use crate::pressure::PressureKind;
use crate::shore::JettyKind;
use crate::zoning::{make_lot, LotShore};

/// Distance from the road's centre line to the shore in the coast town.
const SHORE_GAP: f32 = 75.0;

fn coast_world(seed: u64) -> World {
    let mut w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::Coast, seed), ..WorldConfig::test_town() });
    w.economy.treasury = 1_000_000.0;
    w
}

/// A straight stretch of coast near the middle of the map with dry land
/// behind it: a point on the waterline, the unit vector inland and the one
/// along the shore.
fn coast_spot(w: &World) -> (Vec2, Vec2, Vec2) {
    let sea = w.landscape.sea.as_ref().expect("a coast has a sea");
    let mut best: Option<(f32, Vec2, Vec2, Vec2)> = None;
    for seg in sea.coast.windows(2) {
        let (a, b) = (seg[0], seg[1]);
        if a.distance(b) < 1.0 {
            continue;
        }
        let p = (a + b) * 0.5;
        let along = (b - a).normalize();
        let mut inland = Vec2::new(-along.y, along.x);
        if w.landscape.is_water(p + inland * 15.0) {
            inland = -inland;
        }
        // Dry for 220 m inland along 360 m of shore, open sea in front, and
        // the shore straight enough over that stretch.
        let ok = (-4..=4).all(|k| {
            let q = p + along * (k as f32 * 45.0);
            let wet_front = w.landscape.is_water(q - inland * 25.0);
            let dry_back = (1..=11).all(|j| !w.landscape.is_water(q + inland * (j as f32 * 20.0)));
            let shore = w.landscape.nearest_shore(q + inland * 10.0, 40.0).is_some_and(|s| s.water.kind == WaterKind::Sea && s.distance < 25.0);
            wet_front && dry_back && shore
        });
        if !ok {
            continue;
        }
        let d = p.length();
        if best.is_none_or(|(bd, ..)| d < bd) {
            best = Some((d, p, inland, along));
        }
    }
    let (_, p, inland, along) = best.expect("a straight coast near the middle");
    (p, inland, along)
}

/// The land round `at` levelled to a gentle rise inland, so lots by the
/// water are buildable whatever the generator made of the bank.
fn level_shore(w: &mut World, at: Vec2, inland: Vec2) {
    w.landscape.reshape_for_test(move |p, h| {
        let d = p - at;
        if d.length() > 600.0 {
            return h;
        }
        3.5 + 0.01 * d.dot(inland).max(0.0)
    });
}

/// A street along the coast `gap` metres inland, 300 m long. Returns the
/// shore point, inland and along units, and the street's middle.
pub(super) fn coast_town(seed: u64, gap: f32, reach_water: bool) -> (World, Vec2, Vec2, Vec2, Vec2) {
    let mut w = coast_world(seed);
    w.shore.reach_water = reach_water;
    let (p, inland, along) = coast_spot(&w);
    level_shore(&mut w, p, inland);
    let mid = p + inland * gap;
    w.add_road(&[mid - along * 150.0, mid + along * 150.0], 1, 1);
    (w, p, inland, along, mid)
}

/// A zone on both sides of the coast street, from the water to 90 m inland.
pub(super) fn zone_both_sides(w: &mut World, p: Vec2, inland: Vec2, along: Vec2, lu: LandUse) {
    let a = p - inland * 30.0 - along * 140.0;
    let b = p - inland * 30.0 + along * 140.0;
    let far = SHORE_GAP + 90.0;
    w.add_zone(vec![a, b, b + inland * (far + 30.0), a + inland * (far + 30.0)], lu);
}

fn seaside(p: Vec2, inland: Vec2, along: Vec2, c: Vec2) -> bool {
    (c - p).dot(inland) < SHORE_GAP && (c - p).dot(along).abs() < 120.0
}

#[test]
fn parcels_between_a_coastal_road_and_the_sea_run_down_to_the_shoreline() {
    let (w, p, inland, along, _) = coast_town(7, SHORE_GAP, true);
    let sea_side: Vec<&crate::zoning::Parcel> = w.parcels.parcels.iter().filter(|q| seaside(p, inland, along, q.center)).collect();
    assert!(sea_side.len() >= 4, "parcels on the sea side of the road: {}", sea_side.len());
    let wet: Vec<&&crate::zoning::Parcel> = sea_side.iter().filter(|q| q.water_frontage >= LotShore::MIN_FRONTAGE).collect();
    assert!(wet.len() * 3 >= sea_side.len() * 2, "most reach the water: {} of {}", wet.len(), sea_side.len());
    for q in &wet {
        assert!(q.path_frontage && q.street_frontage, "a waterfront parcel fronts the street: {:?}", q.center);
        let far = q.polygon.iter().map(|v| (*v - p).dot(inland)).fold(f32::MAX, f32::min);
        assert!(far < 3.0, "it reaches the waterline ({far:.1} m from it)");
    }
    // Cut as they were before (a save from before): the parcels stop at
    // the usual depth and never meet the water.
    let (old, p, inland, along, _) = coast_town(7, SHORE_GAP, false);
    let dry = old.parcels.parcels.iter().filter(|q| seaside(p, inland, along, q.center)).filter(|q| q.water_frontage >= LotShore::MIN_FRONTAGE).count();
    assert_eq!(dry, 0, "without the shore reach nothing touches the water");
}

#[test]
fn waterfront_lots_know_their_frontage_and_carry_a_land_value_premium() {
    let (mut w, p, inland, along, _) = coast_town(7, SHORE_GAP, true);
    zone_both_sides(&mut w, p, inland, along, LandUse::Residential);
    w.update_land_value();
    let (mut front, mut back) = (Vec::new(), Vec::new());
    for (id, l) in w.lots.iter() {
        if (l.center - p).dot(along).abs() > 110.0 || l.landlocked {
            continue;
        }
        if l.shore.is_waterfront() {
            assert!(l.shore.seaward.dot(-inland) > 0.7, "the water lies seaward: {:?}", l.shore.seaward);
            front.push(w.lot_value(id));
        } else if (l.center - p).dot(inland) > SHORE_GAP {
            back.push(w.lot_value(id));
        }
    }
    assert!(front.len() >= 3 && back.len() >= 3, "lots on both sides: {} on the water, {} inland", front.len(), back.len());
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    assert!(mean(&front) > mean(&back) + 0.04, "a premium on the water: {:.3} against {:.3}", mean(&front), mean(&back));
}

#[test]
fn resorts_and_pier_restaurants_open_on_the_water_and_nowhere_else() {
    let (mut w, p, inland, along, _) = coast_town(7, SHORE_GAP, true);
    zone_both_sides(&mut w, p, inland, along, LandUse::Commercial);
    let vacant: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none()).map(|(id, _)| id).collect();
    assert!(vacant.iter().any(|id| !w.lots[*id].shore.is_waterfront()), "inland lots to choose from too");
    for kind in [PressureKind::BeachResort, PressureKind::PierRestaurant, PressureKind::BoatRental] {
        let lot = w.pressure_lot(kind, &vacant).unwrap_or_else(|| panic!("{kind:?} finds a lot"));
        assert!(w.lots[lot].shore.is_waterfront(), "{kind:?} on the water");
    }
    // Without a lot on the water there is nowhere for them.
    let inland_only: Vec<LotId> = vacant.iter().copied().filter(|id| !w.lots[*id].shore.is_waterfront()).collect();
    assert_eq!(w.pressure_lot(PressureKind::BeachResort, &inland_only), None);
    // By hand, too.
    assert!(w.open_business(inland_only[0], BusinessKind::PierRestaurant, true).is_err());
    let wet = vacant.iter().copied().find(|id| w.lots[*id].shore.is_waterfront()).unwrap();
    let r = w.open_business(wet, BusinessKind::BeachResort, true).expect("a resort on the water");
    assert!(w.hotel_beds(r) > 0, "a resort sleeps visitors");
    assert!(w.lodging(r).unwrap().night_price > crate::tourism::night_price(w.buildings[r].tier), "and charges for the beach");
}

#[test]
fn a_waterfront_pressure_opens_its_trade_and_the_pier_restaurant_builds_its_pier() {
    let (mut w, p, inland, along, _) = coast_town(7, SHORE_GAP, true);
    zone_both_sides(&mut w, p, inland, along, LandUse::Commercial);
    let wet = w.lots.iter().find(|(_, l)| l.shore.is_waterfront() && l.usable() && l.building.is_none()).map(|(id, _)| id).unwrap();
    let r = w.open_business(wet, BusinessKind::PierRestaurant, true).unwrap();
    w.hourly_shore();
    let j = w.shore.jetties.get(&r).expect("a pier over the water");
    assert_eq!(j.kind, JettyKind::Pier);
    assert!(w.landscape.is_water(j.tip) && !w.landscape.is_water(j.root));
}

#[test]
fn a_private_jetty_needs_navigable_water_off_the_lot() {
    // On the sea: a fishing company builds its own jetty and pays for it.
    let (mut w, p, inland, along, _) = coast_town(7, SHORE_GAP, true);
    zone_both_sides(&mut w, p, inland, along, LandUse::Industrial);
    let wet = w.lots.iter().find(|(_, l)| l.shore.is_waterfront() && l.usable() && l.building.is_none()).map(|(id, _)| id).expect("an industrial lot on the water");
    let dry = w.lots.iter().find(|(_, l)| !l.shore.is_waterfront() && l.usable() && l.building.is_none()).map(|(id, _)| id).expect("one inland");
    let f = w.open_business(wet, BusinessKind::Fishery, true).unwrap();
    let g = w.open_business(dry, BusinessKind::Fishery, true).unwrap();
    for b in [f, g] {
        w.buildings[b].business_mut().unwrap().money = 5000.0;
    }
    w.hourly_shore();
    let j = w.shore.jetties.get(&f).expect("the fishery on the water built a jetty").clone();
    assert_eq!(j.kind, JettyKind::Fishing);
    assert!(w.landscape.is_water(j.tip) && w.landscape.is_water(j.berth), "out into open water");
    assert!(w.buildings[f].business().unwrap().money < 5000.0, "the company paid for it");
    assert!(!w.shore.jetties.contains_key(&g), "inland: no water, no jetty");
    // A works' cargo quay lands its imports at the sea price.
    let wet2 = w.lots.iter().find(|(_, l)| l.shore.is_waterfront() && l.usable() && l.building.is_none()).map(|(id, _)| id).expect("another lot on the water");
    let yard = w.open_business(wet2, BusinessKind::Smelter, true).unwrap();
    w.buildings[yard].business_mut().unwrap().money = 50_000.0;
    w.hourly_shore();
    assert_eq!(w.shore.jetties.get(&yard).map(|j| j.kind), Some(JettyKind::Cargo));
    let before = w.buildings[yard].business().unwrap().money;
    w.import(yard, Resource::Ore, 4.0, 100.0);
    assert!(w.shore.inbound.iter().any(|(b, _, _)| *b == yard), "the load comes by its own quay");
    assert!(w.buildings[yard].business().unwrap().money > before, "at the sea price (a refund on the order)");

    // On a stream: no boat can work it, so no jetty.
    let mut found = false;
    for seed in 1..40u64 {
        let mut s = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::Plains, seed), ..WorldConfig::test_town() });
        let Some(stream) = s.landscape.rivers.iter().find(|r| r.kind() == WaterKind::Stream && r.points.len() > 8).cloned() else { continue };
        let k = stream.points.len() / 2;
        let (a, b) = (stream.points[k - 2], stream.points[k + 2]);
        let along = (b - a).normalize_or_zero();
        if along == Vec2::ZERO {
            continue;
        }
        let side = Vec2::new(-along.y, along.x);
        let mid = stream.points[k] + side * (stream.width * 0.5 + 45.0);
        if s.landscape.is_water(mid) {
            continue;
        }
        s.add_road(&[mid - along * 60.0, mid + along * 60.0], 1, 1);
        s.add_zone(vec![mid - along * 60.0 - side * 60.0, mid + along * 60.0 - side * 60.0, mid + along * 60.0 + side * 5.0, mid - along * 60.0 + side * 5.0], LandUse::Industrial);
        let Some(lot) = s.lots.values().find(|l| l.shore.is_waterfront()) else { continue };
        let Some(shore) = s.landscape.nearest_shore(lot.center, 120.0) else { continue };
        if shore.water.kind != WaterKind::Stream {
            continue;
        }
        let why = crate::shore::plan_jetty(lot, &s.landscape, JettyKind::Fishing).expect_err("a stream takes no jetty");
        assert!(why.contains("stream") || why.contains("narrow") || why.contains("too far"), "{why}");
        found = true;
        break;
    }
    assert!(found, "a stream with a lot on it in some map");
}

/// A flat town with a street along y = 0 and, by hand, a lot fronting it
/// (`front`, of `front_use`) and a beach behind it reaching the water.
fn beach_behind(front_use: LandUse) -> (World, LotId, LotId) {
    let mut w = World::new(WorldConfig::test_town());
    w.add_road(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    let zone = w.zones.insert(Zone { polygon: vec![Vec2::new(-10.0, 0.0), Vec2::new(40.0, 0.0), Vec2::new(40.0, 90.0), Vec2::new(-10.0, 90.0)], land_use: front_use });
    let a_poly = vec![Vec2::new(0.0, 9.0), Vec2::new(30.0, 9.0), Vec2::new(30.0, 40.0), Vec2::new(0.0, 40.0)];
    let b_poly = vec![Vec2::new(0.0, 40.0), Vec2::new(30.0, 40.0), Vec2::new(30.0, 80.0), Vec2::new(0.0, 80.0)];
    let a = make_lot(zone, front_use, a_poly, Vec2::new(15.0, 24.0), &w.roads).unwrap();
    assert!(!a.landlocked, "the front lot is on the street");
    let mut b = make_lot(zone, LandUse::Park, b_poly, Vec2::new(15.0, 60.0), &w.roads).unwrap();
    b.landlocked = true;
    b.shore = LotShore { frontage: 30.0, seaward: Vec2::Y, beach: true, nature: false, national: false };
    let a = w.lots.insert(a);
    let b = w.lots.insert(b);
    w.rebuild_walk();
    // A hot afternoon.
    w.clock = SimClock::starting_at(0, 14, 0);
    w.weather.temp_c = 30.0;
    w.weather.cloud = 0.1;
    w.hourly_shore();
    open_beach_sites(&mut w);
    (w, a, b)
}

/// [r19-beach] (BF2) Beaches go up as building sites (`refresh_beach_list`):
/// finish them all now and read the beaches again.
fn open_beach_sites(w: &mut World) {
    let sites: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some() && w.lots.get(b.lot).is_some_and(|l| l.shore.beach)).map(|(id, _)| id).collect();
    for b in sites {
        w.finish_construction(b);
    }
    w.hourly_shore();
}

/// Can someone walk from the street to the beach's first towel spot?
fn walk_to_beach(w: &World, beach: LotId) -> bool {
    let spot = w.lots[beach].park.as_ref().and_then(|p| p.benches.first()).map(|b| b.0).expect("towel spots on the sand");
    w.walk.route(Vec2::new(15.0, -8.0), spot).is_some()
}

#[test]
fn a_beach_without_access_is_shut_off_and_one_through_a_park_is_walked_to() {
    let (mut w, front, beach) = beach_behind(LandUse::Commercial);
    let (bid, s) = w.beach_on(beach).expect("the beach has its park building and a name");
    assert!(!s.access, "behind a shop: no way onto it");
    assert!(s.note.as_deref().is_some_and(|n| n.contains("no access")), "{:?}", s.note);
    assert!(!w.park_open_for_visits(beach), "nobody is sent there");
    assert!(!walk_to_beach(&w, beach), "and nobody can walk there");
    assert!(w.buildings[bid].name == s.name && !s.name.is_empty());
    // The shop becomes a park: the beach opens through it.
    w.lots[front].land_use = LandUse::Park;
    w.rebuild_walk();
    w.hourly_shore();
    let (_, s) = w.beach_on(beach).unwrap();
    assert!(s.access && s.open, "{s:?}");
    assert!(w.park_open_for_visits(beach), "people go on a hot afternoon");
    assert!(walk_to_beach(&w, beach), "they can walk to the sand through the park");
}

#[test]
fn a_fouled_beach_closes_with_a_sign_and_opens_when_it_clears() {
    let (mut w, front, beach) = beach_behind(LandUse::Park);
    let _ = front;
    assert!(w.beach_on(beach).unwrap().1.usable());
    let at = w.lots[beach].center;
    w.contamination.add(at, 120.0, 1.0);
    w.hourly_shore();
    let (_, s) = w.beach_on(beach).unwrap();
    assert!(!s.open && !s.usable(), "fouled water closes it");
    assert!(s.note.as_deref().is_some_and(|n| n.contains("closed")), "{:?}", s.note);
    assert_eq!(s.visitors, 0);
    assert!(!w.park_open_for_visits(beach));
    w.contamination = Default::default();
    w.hourly_shore();
    assert!(w.beach_on(beach).unwrap().1.open, "clean again: open");
}

#[test]
fn beach_crowds_follow_the_weather_and_an_arctic_beach_is_empty() {
    let (mut w, p, inland, along, _) = coast_town(7, SHORE_GAP, true);
    // Homes inland, a beach on the water.
    let a = p + inland * (SHORE_GAP + 8.0) - along * 140.0;
    let b = p + inland * (SHORE_GAP + 8.0) + along * 140.0;
    w.add_zone(vec![a, b, b + inland * 120.0, a + inland * 120.0], LandUse::Residential);
    let ids: Vec<usize> = w.parcels.parcels.iter().enumerate().filter(|(_, q)| seaside(p, inland, along, q.center) && q.water_frontage >= LotShore::MIN_FRONTAGE).map(|(i, _)| i).collect();
    assert!(!ids.is_empty());
    let refused: Vec<usize> = w.parcels.parcels.iter().enumerate().filter(|(_, q)| q.water_frontage == 0.0).map(|(i, _)| i).take(3).collect();
    for i in &refused {
        assert!(w.beach_refusal(*i).is_some(), "a beach must touch the water");
    }
    let (_, n) = w.paint_parcels_with(&ids, Some(LandUse::Park), Some(crate::shore::BEACH_SUBZONE), None);
    assert!(n > 0);
    w.implement();
    assert!(w.lots.values().any(|l| l.shore.beach), "beach lots after the implement");
    assert!(w.lots.values().filter(|l| l.shore.beach).all(|l| l.park.as_ref().is_some_and(|p| !p.benches.is_empty())), "laid out as sand with towel spots");
    // Homes built at once, and people moving in.
    let homes: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.land_use == LandUse::Residential && l.usable() && l.building.is_none()).map(|(id, _)| id).collect();
    for lot in homes {
        w.build_on(lot);
        if let Some(b) = w.lots[lot].building {
            w.finish_construction(b);
        }
    }
    let mut minds = IdleMind;
    for _ in 0..3000 {
        if w.citizens.len() >= 12 {
            break;
        }
        w.tick(&mut minds);
    }
    assert!(w.citizens.len() >= 4, "people moved in near the beach: {}", w.citizens.len());
    // The beaches laid out (a park goes up like any building).
    let beaches: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.shore.beach && l.usable()).map(|(id, _)| id).collect();
    for lot in beaches {
        if w.lots[lot].building.is_none() {
            w.build_on(lot);
        }
        if let Some(b) = w.lots[lot].building {
            w.finish_construction(b);
        }
    }
    w.clock = SimClock::starting_at(w.clock.day(), 14, 0);
    w.weather.temp_c = 31.0;
    w.weather.cloud = 0.1;
    w.weather.spell = crate::weather::Spell::Normal;
    w.hourly_shore();
    let hot: f32 = w.shore.beaches.values().map(|s| s.draw).sum();
    assert!(!w.shore.beaches.is_empty() && w.shore.beaches.values().any(|s| s.access), "a reachable beach: {:?}", w.shore.beaches.values().map(|s| &s.note).collect::<Vec<_>>());
    assert!(hot > 0.1, "people on the sand on a hot afternoon: {:?}", w.shore.beaches.values().map(|s| (s.catchment, s.draw)).collect::<Vec<_>>());
    // An Arctic afternoon: nobody.
    w.weather.temp_c = -6.0;
    w.hourly_shore();
    let cold: f32 = w.shore.beaches.values().map(|s| s.draw).sum();
    assert_eq!(w.shore.beaches.values().map(|s| s.visitors).sum::<u32>(), 0);
    assert_eq!(cold, 0.0);
    assert!(w.shore.beaches.values().any(|s| s.note.as_deref().is_some_and(|n| n.contains("cold"))));
    // Rain keeps most away.
    w.weather.temp_c = 31.0;
    w.weather.cloud = 0.95;
    w.hourly_shore();
    let wet: f32 = w.shore.beaches.values().map(|s| s.draw).sum();
    assert!(wet < hot, "fewer in the rain: {wet} against {hot}");
}

/// Cut every `field:` and the value after it out of a RON save.
fn strip_field(text: &str, field: &str) -> String {
    let mut out = text.to_string();
    while let Some(start) = out.find(field) {
        let mut depth = 0i32;
        let mut end = start + field.len();
        for (i, ch) in out[start + field.len()..].char_indices() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => {
                    if depth == 0 {
                        end = start + field.len() + i;
                        break;
                    }
                    depth -= 1;
                    if depth == 0 {
                        end = start + field.len() + i + 1;
                        break;
                    }
                }
                ',' if depth == 0 => {
                    end = start + field.len() + i;
                    break;
                }
                _ => {}
            }
        }
        let rest = out[end..].trim_start_matches([',', '\n', '\r', ' ']).to_string();
        out = format!("{}{}", &out[..start], rest);
    }
    out
}

#[test]
fn saves_round_trip_and_a_save_from_before_loads_with_its_old_parcels() {
    let (mut w, p, inland, along, _) = coast_town(7, SHORE_GAP, true);
    zone_both_sides(&mut w, p, inland, along, LandUse::Commercial);
    let wet = w.lots.iter().filter(|(_, l)| l.shore.is_waterfront()).count();
    assert!(wet > 0);
    let text = w.to_ron().unwrap();
    let back = World::from_ron(&text).unwrap();
    assert!(back.shore.reach_water);
    assert_eq!(back.lots.values().filter(|l| l.shore.is_waterfront()).count(), wet);
    // From before: no shore anywhere in the file.
    let old = strip_field(&text, "shore:");
    assert!(!old.contains("shore:"));
    let back = World::from_ron(&old).expect("an old save loads");
    assert!(!back.shore.reach_water, "an old city keeps the parcels it was cut with");
    assert_eq!(back.lots.len(), w.lots.len(), "every lot is still there");
    assert!(back.shore.beaches.is_empty() && back.shore.jetties.is_empty());
}

#[test]
fn a_road_close_to_the_shore_gets_lots_that_run_down_to_it_not_a_front_row_and_backland() {
    let gap = 58.0;
    let (w, p, inland, along, _) = coast_town(7, gap, true);
    let sea_side: Vec<&crate::zoning::Parcel> = w.parcels.parcels.iter().filter(|q| (q.center - p).dot(inland) < gap && (q.center - p).dot(along).abs() < 120.0).collect();
    assert!(sea_side.len() >= 4, "{}", sea_side.len());
    let wet = sea_side.iter().filter(|q| q.water_frontage >= LotShore::MIN_FRONTAGE && q.street_frontage).count();
    assert!(wet * 4 >= sea_side.len() * 3, "nearly every parcel between road and sea fronts both: {wet} of {}", sea_side.len());
    assert!(sea_side.iter().all(|q| !q.landlocked()), "no backland behind a front row");
}

#[test]
fn a_beach_is_grounds_a_player_path_can_join() {
    let (w, _, beach) = beach_behind(LandUse::Commercial);
    let g = w.grounds().into_iter().find(|g| g.lot == Some(beach)).expect("the beach is listed as grounds");
    assert_eq!(g.kind, crate::walk::GroundsKind::Beach);
    assert!(!g.gates.is_empty(), "with gates on its edge for the Path tool");
}

/// [beaches] (H2) Two public beaches side by side are one beach: one name,
/// one state (its sand together), the sand planned over the seam, one
/// lifeguard's anchor; the lot alone is still its own beach.
#[test]
fn beaches_side_by_side_merge_into_one() {
    let mut w = World::new(WorldConfig::test_town());
    w.add_road(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    let zone = w.zones.insert(Zone { polygon: vec![Vec2::new(-10.0, 30.0), Vec2::new(200.0, 30.0), Vec2::new(200.0, 90.0), Vec2::new(-10.0, 90.0)], land_use: LandUse::Park });
    let beach = |x0: f32, x1: f32, w: &mut World| {
        let poly = vec![Vec2::new(x0, 40.0), Vec2::new(x1, 40.0), Vec2::new(x1, 80.0), Vec2::new(x0, 80.0)];
        let mut l = make_lot(zone, LandUse::Park, poly, Vec2::new((x0 + x1) * 0.5, 60.0), &w.roads).unwrap();
        l.landlocked = true;
        l.shore = LotShore { frontage: x1 - x0, seaward: Vec2::Y, beach: true, nature: false, national: false };
        w.lots.insert(l)
    };
    let a = beach(0.0, 30.0, &mut w);
    let b = beach(30.0, 60.0, &mut w);
    let lone = beach(120.0, 150.0, &mut w);
    w.rebuild_walk();
    w.hourly_shore();
    open_beach_sites(&mut w);
    assert_eq!(w.shore.beaches.len(), 2, "two beaches: the pair and the lone one");
    let (ba, sa) = w.beach_on(a).expect("a beach");
    let (bb, _) = w.beach_on(b).expect("a beach");
    assert_eq!(ba, bb, "one state for the pair");
    assert_eq!(sa.lots.len(), 2);
    assert!((sa.area - 2400.0).abs() < 50.0, "{}", sa.area);
    let (ia, ib) = (w.lots[a].building.unwrap(), w.lots[b].building.unwrap());
    assert_eq!(w.buildings[ia].name, w.buildings[ib].name, "one name");
    assert_ne!(w.beach_on(lone).unwrap().0, ba);
    // Planned as one: one anchor, the seam shared.
    let (pa, pb) = (w.lots[a].park.as_ref().unwrap(), w.lots[b].park.as_ref().unwrap());
    assert_eq!(pa.cluster_lots, 2);
    assert!(pa.anchor != pb.anchor, "one anchor");
    assert!(!pa.seams.is_empty() && !pb.seams.is_empty());
}

/// [r19-beach] (BF1, Harvey 2026-11-26) A sliver short of frontage between
/// two public beaches may be a beach too (it no longer splits them with a
/// private scrap); one with no beach either side is still refused.
#[test]
fn a_sliver_between_two_beaches_may_be_a_beach() {
    let (mut w, p, inland, along, _) = coast_town(7, SHORE_GAP, true);
    let wet: Vec<usize> = w.parcels.parcels.iter().enumerate().filter(|(_, q)| seaside(p, inland, along, q.center) && q.water_frontage >= LotShore::MIN_FRONTAGE).map(|(i, _)| i).collect();
    // A seaside parcel touching two others on the water: made a sliver.
    let touch = |w: &World, a: usize, b: usize| crate::shore::touching(&w.parcels.parcels[a].polygon, &w.parcels.parcels[b].polygon);
    let (mid, sides) = wet
        .iter()
        .find_map(|&i| {
            let n: Vec<usize> = wet.iter().copied().filter(|&j| j != i && touch(&w, i, j)).collect();
            (n.len() >= 2).then(|| (i, [n[0], n[1]]))
        })
        .expect("three parcels side by side on the water");
    w.parcels.parcels[mid].water_frontage = 1.0;
    assert!(w.beach_refusal(mid).is_some(), "alone it does not reach the water");
    let (_, n) = w.paint_parcels_with(&sides, Some(LandUse::Park), Some(crate::shore::BEACH_SUBZONE), None);
    assert_eq!(n, 2);
    assert_eq!(w.beach_refusal(mid), None, "between two beaches it may be one");
    // [r19-fix4] (NR4) The batch form (the plan's beaches worked out once
    // for a brush step) answers as the one-parcel form, parcel for parcel.
    let mut once = None;
    for i in 0..w.parcels.parcels.len() {
        assert_eq!(w.beach_refusal_with(i, &mut once), w.beach_refusal(i), "parcel {i}");
    }
    assert_eq!(once.as_ref().map(Vec::len), Some(w.parcels.parcels.len()), "worked out once, for the sliver");
    let (_, n) = w.paint_parcels_with(&[mid], Some(LandUse::Park), Some(crate::shore::BEACH_SUBZONE), None);
    assert_eq!(n, 1);
    assert!(w.planned_beaches()[mid], "the plan paints it as beach");
    // Painted in one stroke with its neighbours, too.
    let (mut w2, ..) = coast_town(7, SHORE_GAP, true);
    w2.parcels.parcels[mid].water_frontage = 1.0;
    let (_, n) = w2.paint_parcels_with(&[sides[0], mid, sides[1]], Some(LandUse::Park), Some(crate::shore::BEACH_SUBZONE), None);
    assert_eq!(n, 3, "the sliver joins the stroke");
    // A sliver with one beach beside it stays refused.
    let (mut w3, ..) = coast_town(7, SHORE_GAP, true);
    w3.parcels.parcels[mid].water_frontage = 1.0;
    w3.paint_parcels_with(&sides[..1], Some(LandUse::Park), Some(crate::shore::BEACH_SUBZONE), None);
    assert!(w3.beach_refusal(mid).is_some(), "one beach beside it is not enough");
}

/// Beach lots, and park lots by the water, under a raised shore road.
fn beaches_under_a_street() -> (World, Vec<LotId>, Vec<LotId>) {
    let (mut w, p, inland, along, _) = coast_town(7, SHORE_GAP, true);
    // The shore land raised well over the water, as on a raised shore road.
    w.landscape.reshape_for_test(move |q, h| if (q - p).length() > 600.0 { h } else { 4.5 + 0.01 * (q - p).dot(inland).max(0.0) });
    let ids: Vec<usize> = w.parcels.parcels.iter().enumerate().filter(|(_, q)| seaside(p, inland, along, q.center) && q.water_frontage >= LotShore::MIN_FRONTAGE).map(|(i, _)| i).collect();
    let half = ids.len() / 2;
    w.paint_parcels_with(&ids[..half], Some(LandUse::Park), Some(crate::shore::BEACH_SUBZONE), None);
    w.paint_parcels_with(&ids[half..], Some(LandUse::Park), None, None);
    w.implement();
    let beach: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.shore.beach).map(|(id, _)| id).collect();
    let park: Vec<LotId> = w.lots.iter().filter(|(_, l)| !l.shore.beach && l.land_use == LandUse::Park && l.shore.is_waterfront()).map(|(id, _)| id).collect();
    assert!(!beach.is_empty() && !park.is_empty());
    (w, beach, park)
}

/// The beach `p` is on: its steps, how far in `p` is from the wall along the
/// street, and how far to the steps' side.
fn on_a_beach(w: &World, p: Vec2) -> Option<(crate::walk::Flight, f32, f32)> {
    let (id, steps) = w.walk.steps.all().iter().find(|(id, _)| crate::zoning::point_in_polygon(p, &w.lots[*id].polygon))?;
    let outline = &w.lots[*id].polygon;
    let on_street = |m: Vec2| w.roads.nearest_street(m).is_some_and(|(s, _, q)| q.distance(m) < w.roads.segment(s).half_width() + crate::zoning::SIDEWALK + 1.0);
    let sides = (0..outline.len()).map(|i| (outline[i], outline[(i + 1) % outline.len()]));
    let wall = sides.filter(|(a, b)| on_street((*a + *b) * 0.5)).map(|(a, b)| crate::geom::project_on_segment(p, a, b).1.distance(p));
    Some((*steps, wall.min_by(f32::total_cmp)?, (p - steps.a).perp_dot((steps.b - steps.a).normalize()).abs()))
}

/// [r45-crowd] The way down to a beach under its street is on the steps at
/// its door: no walk between the street and a towel goes through the wall or
/// the side of the steps, nor has room beside them, and the feet are on the
/// step there. (The steps were in the drawing alone; people walked in along
/// the sand under them.) So too where the door is at a junction and the
/// beach's place on the sidewalk further along it: people went aslant from
/// there to the door, through the air behind the wall.
#[test]
fn the_way_down_to_a_beach_is_on_its_steps() {
    let (w, ..) = beaches_under_a_street();
    ways_down_are_on_the_steps(&w);
    let (mut w, beach, _) = beaches_under_a_street();
    let steps = w.beach_steps(beach[beach.len() / 2]).expect("steps");
    let inland = (steps.a - steps.b).normalize();
    let mid = steps.a + inland * (w.roads.nearest_street(steps.a).expect("its street").2.distance(steps.a));
    w.add_road(&[mid, mid + inland * 120.0], 1, 1);
    let aside = |(id, f): &(LotId, crate::walk::Flight)| w.walk.nodes.iter().filter(|n| n.near.contains(id)).map(|n| (n.pos - f.a).perp_dot(inland).abs()).fold(f32::MAX, f32::min);
    let furthest = w.walk.steps.all().iter().map(aside).filter(|x| *x < 1.0e6).fold(0.0f32, f32::max);
    assert!(furthest > 5.0, "a beach whose place on the sidewalk is not at its door: {furthest:.1} m");
    ways_down_are_on_the_steps(&w);
}

/// How far in from the street edge of a lot the guard wall of a street on a
/// slope stands, meters.
const GUARD_WALL: f32 = crate::landscape::BENCH_WALL + 0.05;

fn ways_down_are_on_the_steps(w: &World) {
    use crate::walk::BEACH_STEPS_HALF;
    let beach: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.shore.beach).map(|(id, _)| id).collect();
    let mut walked = 0;
    for l in &beach {
        let steps = w.beach_steps(*l).expect("a wall along the street, and steps down it");
        assert!((steps.zb - w.lot_pad(*l)).abs() < 1e-3 && steps.za > steps.zb + 2.0, "from the sidewalk to the sand: {steps:?}");
        let inward = (steps.b - steps.a).normalize();
        let lot = &w.lots[*l];
        let street = steps.a - inward * 1.5;
        assert!((w.ground_footing(street).way.unwrap() + crate::walk::SIDEWALK_TOP - steps.za).abs() < 0.05, "their top is the sidewalk");
        for (towel, _) in lot.park.as_ref().unwrap().benches.iter().step_by(7) {
            assert!((*towel - steps.a).dot(inward) > steps.run() || (*towel - steps.a).perp_dot(inward).abs() > BEACH_STEPS_HALF + 0.5, "a towel in the steps");
            let by = |p: Vec2| w.walk.nodes.iter().filter(|n| n.on.is_some()).map(|n| n.pos).min_by(|a, b| a.distance(p).total_cmp(&b.distance(p))).expect("a sidewalk");
            for (from, to) in [-40.0, 0.0, 40.0].map(|k| by(street + inward.perp() * k)).into_iter().flat_map(|p| [(p, *towel), (*towel, p)]) {
                let (path, _) = w.walk.route(from, to).expect("a way");
                for leg in path.windows(2) {
                    let dir = (leg[1] - leg[0]).normalize_or_zero();
                    let (left, right) = w.walk_room(leg[0], leg[1]);
                    for k in 0..=40 {
                        let at = leg[0].lerp(leg[1], k as f32 / 40.0);
                        // Along the street, or on the sand past the foot or
                        // clear of the sides.
                        let Some((steps, s, x)) = on_a_beach(w, at).filter(|(f, s, x)| *s < f.run() && (*s < GUARD_WALL || *x < BEACH_STEPS_HALF + 0.25)) else { continue };
                        let inward = (steps.b - steps.a).normalize();
                        assert!(x < BEACH_STEPS_HALF - 0.25, "through the wall or the side of the steps, {s:.1} m in and {x:.1} m aside");
                        if dir.dot(inward).abs() > 0.7 {
                            let most = [left, right].map(|side| (at + dir.perp() * side - steps.a).perp_dot(inward).abs());
                            assert!(most[0].max(most[1]) < BEACH_STEPS_HALF - 0.05, "room to walk {most:?} m aside, {s:.1} m in");
                        }
                        let foot = w.ground_footing(at);
                        assert!(s < 0.05 || foot.top == 0.0 && (foot.way.unwrap() - steps.height(at)).abs() < 1e-3, "off the step at {s:.1} m: {foot:?}");
                        walked += 1;
                    }
                }
            }
        }
    }
    assert!(walked > 200, "{walked} places on steps looked at");
}

/// [r45-crowd] A ride from a towel goes up the steps as well: the straight
/// line to the street went through the wall, and the rider climbed through
/// the air over the sand.
#[test]
fn a_ride_from_the_beach_goes_up_its_steps() {
    use crate::walk::BEACH_STEPS_HALF;
    let (w, beach, _) = beaches_under_a_street();
    let (mut rides, mut up) = (0, 0);
    for l in &beach {
        let steps = w.beach_steps(*l).expect("a wall along the street, and steps down it");
        let inward = (steps.b - steps.a).normalize();
        for (towel, _) in w.lots[*l].park.as_ref().unwrap().benches.iter().step_by(7) {
            for side in [-150.0, 150.0] {
                let Some(path) = w.ride_route(*towel, steps.a - inward * 8.0 + inward.perp() * side) else { continue };
                rides += 1;
                for k in 0..path.len() {
                    let a = k.checked_sub(1).map_or(*towel, |j| path[j]);
                    for i in 0..=40 {
                        let at = a.lerp(path[k], i as f32 / 40.0);
                        let Some((_, s, x)) = on_a_beach(&w, at).filter(|(f, s, _)| (0.1..f.run()).contains(s)) else { continue };
                        // Near the wall only on the steps; and never over
                        // the sand or the step there.
                        assert!(s > GUARD_WALL || x < BEACH_STEPS_HALF, "through the wall, {x:.1} m beside the steps at {at}: from {towel} by {path:?}");
                        let z = |f: super::person_level::Footing| f.height().unwrap_or(w.ground_height(at) + f.top);
                        let (feet, floor) = (z(w.footing_on(TravelMode::Bike, &path, k, at)), z(w.ground_footing(at)));
                        assert!((feet - floor).abs() < 0.05, "{:.2} m off the ground {s:.1} m in and {x:.1} m aside", feet - floor);
                        up += (x < BEACH_STEPS_HALF) as usize;
                    }
                }
            }
        }
    }
    assert!(rides > 5 && up > 50, "{rides} rides, {up} places on steps looked at");
}

/// [r46-fix] (Harvey, 2026-12-25: "a biker halfway thru a wall") Whoever comes
/// out of a beach or a house has their back to it, and goes the shortest way
/// to the street's line: riders sat on their bikes at the top of the steps
/// facing the sea, the front half in the guard wall, and some rode back to the
/// start of the block first, along the wall.
#[test]
fn whoever_sets_off_faces_the_way_they_go() {
    let (mut by_the_sea, ..) = beaches_under_a_street();
    by_the_sea.hourly_shore();
    open_beach_sites(&mut by_the_sea);
    let mut homes = World::new(WorldConfig { landscape: LandscapeParams::flat(), ..WorldConfig::test_town() });
    homes.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    homes.add_road(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], 1, 1);
    homes.add_zone(crate::world::test_util::square(-150.0, -150.0, 300.0), LandUse::Residential);
    let lots: Vec<LotId> = homes.lots.iter().filter(|(_, l)| l.usable() && l.car_access()).map(|(id, _)| id).step_by(3).collect();
    for l in lots {
        homes.build_on(l);
        let b = homes.lots[l].building.expect("a house");
        homes.finish_construction(b);
    }
    all_face_the_way_they_go(by_the_sea, 4);
    all_face_the_way_they_go(homes, 12);
}

/// Somebody sets off from every door of `w` to another one, on foot and by
/// bike: `least` of them.
fn all_face_the_way_they_go(mut w: World, least: usize) {
    let doors: Vec<BuildingId> = w.lots.iter().filter_map(|(_, l)| l.building).collect();
    let mut n = 0;
    for (k, &from) in doors.iter().enumerate() {
        let to = doors[(k + doors.len() / 2) % doors.len()];
        let (Some(at), Some(entrance)) = (w.building_entrance(from), w.building_entrance(to)) else { continue };
        for mode in [TravelMode::Walk, TravelMode::Bike] {
            let mut c = Citizen::newcomer("Ann Example".into(), k as u64, 30, None, None, at, 0);
            c.inside = Some(from);
            c.heading = w.building_lot(from).map_or(0.0, |l| (l.center - at).to_angle());
            c.prev_heading = c.heading;
            let id = w.citizens.insert(c);
            let node = |w: &World, p: Vec2| w.roads.nearest_street(p).map(|(s, t, _)| w.roads.nearest_endpoint(s, t)).expect("a street");
            let (a, b) = (node(&w, at), node(&w, entrance));
            if !w.walk_or_ride(id, to, Purpose::Wander, mode, a, b, at, entrance, true) {
                continue;
            }
            let c = &w.citizens[id];
            let Activity::Traveling { path, .. } = &c.activity else { panic!("on the way") };
            let ahead = path.iter().map(|p| *p - at).find(|d| d.length() > 0.5).expect("somewhere to go").normalize();
            for h in [c.heading, c.prev_heading] {
                assert!(Vec2::from_angle(h).dot(ahead) > 0.99, "{mode:?} from {from:?}: faces {h:.2}, goes {:.2}", ahead.to_angle());
            }
            if mode == TravelMode::Bike {
                let out = w.building_lot(from).map_or(Vec2::ZERO, |l| l.front_dir);
                assert!(ahead.dot(out) > 0.3, "along the wall, not out to the street: {ahead} at {at}, by {path:?}");
            }
            n += 1;
        }
    }
    assert!(n >= least, "{n} set off from {} doors", doors.len());
}

/// [r46-fix] Nobody walks along inside the wall between a street and the lots
/// that lie higher or lower beside it, however far aside of their way they go.
#[test]
fn walkers_keep_off_the_wall_beside_their_way() {
    let (w, beach, park) = beaches_under_a_street();
    let mut legs = 0;
    for (k, n) in w.walk.nodes.iter().enumerate() {
        for e in &w.walk.adj[k] {
            let (a, b) = (n.pos, w.walk.nodes[e.to as usize].pos);
            let on = |p: Vec2| beach.iter().chain(&park).copied().find(|l| crate::zoning::point_in_polygon(p, &w.lots[*l].polygon));
            let Some(lot) = on(a).filter(|l| on(b) == Some(*l) && a.distance(b) > 0.5) else { continue };
            let (inward, front) = (-w.lots[lot].front_dir, w.lots[lot].entrance());
            let dir = (b - a).normalize();
            if dir.dot(inward).abs() > 0.4 || (w.ground_height((a + b) * 0.5) - w.roads.nearest_street(a).map_or(0.0, |(s, t, _)| w.road_height(s, t))).abs() < 1.0 {
                continue;
            }
            let right = Vec2::new(-dir.y, dir.x);
            let (lo, hi) = w.walk_room(a, b);
            for p in [a, a.lerp(b, 0.5), b] {
                for side in [lo, hi] {
                    let s = (p + right * side - front).dot(inward);
                    assert!(s > crate::landscape::BENCH_WALL + 0.2, "{s:.2} m in from the street's edge on the leg {a} to {b}, room {lo:.2} to {hi:.2}");
                }
            }
            legs += 1;
        }
    }
    assert!(legs > 20, "{legs} legs looked at");
}

/// [r19-beach] (BF4, Harvey 2026-11-26) A public beach lies at the water,
/// not at its street's height over a quay wall: its pad is the bank's.
#[test]
fn a_beach_lies_at_the_water_not_at_its_streets_height() {
    let (w, beach, park) = beaches_under_a_street();
    for l in &beach {
        let pad = w.lot_pad(*l);
        assert!(pad < crate::landscape::BANK_HEIGHT + 0.01, "the sand at the bank's height ({pad:.2} m), not the street's");
    }
    assert!(park.iter().any(|l| w.lot_pad(*l) > 3.0), "a plain park keeps its street's height");
}

/// [r19-beach] (BF2, Harvey 2026-11-26/27) One rule for every public beach:
/// the city starts it as a building site on the hour, street front or not
/// (a beach on a street used to wait for the develop round and go up as a
/// site while the one behind it opened at once; Harvey: "buildings we want
/// also need to take time to build"). [BF3] Once open every beach lot has
/// its park building, so a click on the sand picks it.
#[test]
fn every_beach_goes_up_as_a_building_site_on_the_hour() {
    let (mut w, p, inland, along, _) = coast_town(7, SHORE_GAP, true);
    let ids: Vec<usize> = w.parcels.parcels.iter().enumerate().filter(|(_, q)| seaside(p, inland, along, q.center) && q.water_frontage >= LotShore::MIN_FRONTAGE).map(|(i, _)| i).collect();
    w.paint_parcels_with(&ids, Some(LandUse::Park), Some(crate::shore::BEACH_SUBZONE), None);
    w.implement();
    let beach: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.shore.beach).map(|(id, _)| id).collect();
    assert!(beach.iter().any(|l| !w.lots[*l].landlocked), "beaches on the street");
    w.hourly_shore();
    for l in &beach {
        let b = w.lots[*l].building.expect("every beach lot a site on the hour");
        let c = w.buildings[b].construction.as_ref().expect("a building site, not open at once");
        assert!(!w.lots[*l].landlocked || c.follows_park, "one behind the street follows (laid out by its crew)");
        assert!(w.beach_on(*l).is_none(), "not a beach until it opens");
    }
    assert!(beach.iter().any(|l| w.lots[*l].building.and_then(|b| w.buildings[b].construction.as_ref()).is_some_and(|c| !c.follows_park)), "a street lot leads: a builder, its crew, deliveries");
    // The develop round never starts a site of its own on one.
    let mut minds = IdleMind;
    for _ in 0..120 {
        w.tick(&mut minds);
    }
    assert!(beach.iter().all(|l| w.lots[*l].building.is_some_and(|b| w.buildings[b].land_use == LandUse::Park)));
    open_beach_sites(&mut w);
    for l in &beach {
        let b = w.lots[*l].building.unwrap();
        assert!(w.buildings[b].operating(), "open once built");
        assert!(w.beach_on(*l).is_some(), "and part of a beach");
    }
}

/// [QA3-7] One painted strip of beach is one beach: one state, one name on
/// every lot, the sites named once while they go up.
#[test]
fn a_painted_strip_of_beach_is_one_beach_with_one_name() {
    let (mut w, p, inland, along, _) = coast_town(7, SHORE_GAP, true);
    let ids: Vec<usize> = w.parcels.parcels.iter().enumerate().filter(|(_, q)| seaside(p, inland, along, q.center) && q.water_frontage >= LotShore::MIN_FRONTAGE).map(|(i, _)| i).collect();
    w.paint_parcels_with(&ids, Some(LandUse::Park), Some(crate::shore::BEACH_SUBZONE), None);
    w.implement();
    let beach: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.shore.beach).map(|(id, _)| id).collect();
    assert!(beach.len() >= 3, "a strip of lots: {}", beach.len());
    let groups = crate::shore::beach_groups(&w.lots);
    let strict = crate::shore::groups_of(&beach, |a, b| crate::shore::touching(&w.lots[a].polygon, &w.lots[b].polygon)).len();
    eprintln!("{} beach lots: {} runs sharing an edge, {} runs", beach.len(), strict, groups.len());
    w.hourly_shore();
    // [r19-feat2] One name from the start, while still building sites.
    let site_names: std::collections::BTreeSet<String> = beach.iter().filter_map(|l| w.lots[*l].building).map(|b| w.buildings[b].name.clone()).collect();
    assert_eq!(site_names.len(), groups.len(), "one name a run while sites: {site_names:?}");
    open_beach_sites(&mut w);
    let names: std::collections::BTreeSet<String> = beach.iter().filter_map(|l| w.lots[*l].building).map(|b| w.buildings[b].name.clone()).collect();
    assert_eq!(names.len(), groups.len(), "one name a run once open: {names:?}");
    assert_eq!(w.shore.beaches.len(), groups.len(), "one beach a run");
    assert_eq!(groups.len(), 1, "the strip is one run");
}

/// `n` people on the towels of `beach` (none: on all of them), the first
/// `young` of them children.
fn lie_on_the_sand(w: &mut World, beach: LotId, n: Option<usize>, young: usize) -> Vec<CitizenId> {
    let (bid, _) = w.beach_on(beach).expect("the beach");
    let spots: Vec<Vec2> = w.lots[beach].park.as_ref().expect("towel spots").benches.iter().map(|b| b.0).collect();
    assert!(spots.len() >= n.unwrap_or(12), "{} towel spots", spots.len());
    let mut who = Vec::new();
    for (k, at) in spots.iter().take(n.unwrap_or(spots.len())).enumerate() {
        let age = if k < young { 8 } else { 30 };
        let mut c = Citizen::newcomer(format!("Bather {k}"), 7000 + k as u64, age, None, None, *at, 0);
        c.activity = Activity::Sitting { at: *at, park: bid };
        who.push(w.citizens.insert(c));
    }
    who
}

/// Those of `who` who are still on the sand.
fn on_the_sand(w: &World, who: &[CitizenId]) -> Vec<CitizenId> {
    who.iter().filter(|id| matches!(w.citizens[**id].activity, Activity::Sitting { .. })).copied().collect()
}

/// `n` minutes go by: how many of `who` packed up in each.
fn minutes_of_packing(w: &mut World, who: &[CitizenId], n: usize) -> Vec<usize> {
    (0..n)
        .map(|_| {
            let before = on_the_sand(w, who).len();
            w.clock.advance();
            if w.clock.minute_of_day() % 60 == 0 {
                w.beach_fires();
            }
            w.pack_up();
            before - on_the_sand(w, who).len()
        })
        .collect()
}

/// [r31-island] (PT31-8) The sand empties at dusk: children and most of the
/// grown-ups go home, a bonfire group of grown-ups (on a big beach, on a
/// night it has a fire) stays around the fire until it is put out; by day
/// nobody is moved on. [r45-crowd] Each goes at a moment of their own, not
/// all in the one minute of 19:00.
#[test]
fn the_beach_empties_at_dusk_but_for_a_bonfire_group() {
    let (mut w, _, beach) = beach_behind(LandUse::Park);
    let (bid, _) = w.beach_on(beach).expect("the beach");
    // Twelve on the sand: four children, eight grown-ups.
    let sitters = lie_on_the_sand(&mut w, beach, Some(12), 4);
    let spots: Vec<Vec2> = sitters.iter().map(|id| w.citizens[*id].pos).collect();
    // A hot afternoon: everyone stays.
    assert_eq!(minutes_of_packing(&mut w, &sitters, 40).iter().sum::<usize>(), 0);
    // A big beach on a night with a fire.
    let seed = slotmap::Key::data(&bid).as_ffi();
    let day = (1..400).find(|d| crate::shore::bonfire_tonight(seed, *d, 3000.0)).expect("a night with a fire");
    w.shore.beaches.get_mut(&bid).unwrap().area = 3000.0;
    w.clock = SimClock::starting_at(day, 18, 55);
    let gone = minutes_of_packing(&mut w, &sitters, 36);
    assert_eq!(gone[..4].iter().sum::<usize>(), 0, "nobody before 19:00: {gone:?}");
    assert!(gone.iter().all(|n| *n <= 2), "nor all at once: {gone:?}");
    let fire = w.shore.beaches[&bid].fire.expect("a fire tonight");
    let left = on_the_sand(&w, &sitters);
    assert_eq!(left.len(), crate::shore::BONFIRE_GROUP, "the group around the fire: {gone:?}");
    assert!(left.iter().all(|id| w.citizens[*id].age >= 18), "no children out after dark");
    // The ones around it are the nearest the fire.
    let far_in = left.iter().map(|id| w.citizens[*id].pos.distance(fire)).fold(0.0f32, f32::max);
    let gone_near = sitters.iter().filter(|id| !left.contains(id) && w.citizens[**id].age >= 18).map(|id| spots[sitters.iter().position(|s| s == id).unwrap()].distance(fire)).fold(f32::MAX, f32::min);
    assert!(far_in <= gone_near, "{far_in} {gone_near}");
    // A small beach has no fire: everyone goes.
    w.shore.beaches.get_mut(&bid).unwrap().area = 900.0;
    w.beach_fires();
    assert!(w.shore.beaches[&bid].fire.is_none());
    minutes_of_packing(&mut w, &sitters, 10);
    assert!(on_the_sand(&w, &sitters).is_empty(), "a strip of sand empties");
    // The crowd's hour: nobody on the sand by the reckoning after dusk.
    w.hourly_shore();
    let s = &w.shore.beaches[&bid];
    assert_eq!((s.visitors, s.swimmers), (0, 0), "{s:?}");
}

/// [r45-crowd] A storm clears the sand within a quarter of an hour, visitors
/// too: some wait under a footbridge nearby, whoever was on the way turns
/// around, and nobody sets out. When it is over they come back little by
/// little, the towels with them. (90 minutes into a storm 210 of 369 people
/// were still on their towels.)
#[test]
fn a_storm_clears_the_sand_and_people_come_back_little_by_little() {
    use crate::tourism::{AttractionKind, TouristState};
    let (mut w, _, beach) = beach_behind(LandUse::Park);
    let (bid, _) = w.beach_on(beach).expect("the beach");
    w.economy.treasury = 1.0e6;
    w.place_crosswalk(Vec2::new(15.0, 0.0), crate::junctions::CrossingUpgrade::None).expect("a crosswalk");
    let cr = (0..w.walk.crossings.len()).min_by(|a, b| w.walk.crossings[*a].mid.distance(Vec2::new(15.0, 0.0)).total_cmp(&w.walk.crossings[*b].mid.distance(Vec2::new(15.0, 0.0)))).unwrap();
    w.set_crossing_upgrade(cr as u32, crate::junctions::CrossingUpgrade::Footbridge).expect("a footbridge");
    let sitters = lie_on_the_sand(&mut w, beach, None, 3);
    // Every other one came by bike, which stands by the towel.
    for id in sitters.iter().step_by(2) {
        let at = w.citizens[*id].pos + Vec2::new(0.9, 0.4);
        w.citizens[*id].owns_bike = true;
        w.vehicles.bikes.lock_to_pole(*id, at, 0);
    }
    let bikes_left = |w: &World| sitters.iter().filter(|id| w.vehicles.bikes.parked_pos(**id).is_some() && w.citizens[**id].mode != TravelMode::Bike).count();
    let late = w.citizens.insert(Citizen::newcomer("Latecomer".to_string(), 8000, 30, None, None, Vec2::new(-150.0, -8.0), 0));
    w.travel_to(late, Some(bid), Purpose::Visit(LandUse::Park));
    let on_the_way = |w: &World| matches!(w.citizens[late].activity, Activity::Traveling { to: Some(b), .. } if b == bid);
    assert!(on_the_way(&w));
    // One stands about on the boardwalk, one strolls there.
    let walkway = w.walk.nodes.iter().find(|n| n.lot == Some(beach)).expect("the boardwalk").pos;
    let on_foot: Vec<CitizenId> = (0..2).map(|k| w.citizens.insert(Citizen::newcomer(format!("Stroller {k}"), 8100 + k, 30, None, None, if k == 0 { walkway } else { Vec2::new(-150.0, -8.0) }, 0))).collect();
    w.citizens[on_foot[0]].activity = Activity::Idle;
    w.citizens[on_foot[1]].activity = Activity::Traveling { to: None, purpose: Purpose::Wander, path: vec![Vec2::new(-150.0, -8.0), walkway], idx: 1 };
    let strolls = |w: &World, id: CitizenId| match &w.citizens[id].activity {
        Activity::Idle => w.citizens[id].pos == walkway,
        Activity::Traveling { path, .. } => path.last() == Some(&walkway),
        _ => false,
    };
    // Where a stroll from beside the beach would take them.
    let beach_strolls = |w: &World| {
        let on_the_sand = |p: Vec2| w.walk.nearest_within(p, 0.5).is_some_and(|n| w.walk.nodes[n as usize].lot.and_then(|l| w.lots.get(l)).is_some_and(|l| l.shore.beach));
        (0..200).filter(|k| w.wander_target(on_foot[1], walkway, *k).is_some_and(on_the_sand)).count()
    };
    assert!(beach_strolls(&w) > 0, "people stroll there on a fine day");
    let mut rng = crate::rng_for(1, 2);
    let until = w.clock.tick + 500;
    let mut see = |w: &mut World, kind: AttractionKind, seed: u64| {
        let mut t = w.new_tourist(&mut rng, seed, Tier::Mid, bid, crate::tourism::Arrival::Road, None, Vec2::new(15.0, 60.0));
        t.state = TouristState::Sightseeing { kind, until };
        w.tourism.tourists.insert(t)
    };
    let sunning: Vec<_> = (0..8).map(|k| see(&mut w, AttractionKind::Beach, 90 + k)).collect();
    let indoors = see(&mut w, AttractionKind::ArtMuseum, 99);
    let still_there = |w: &World, id: crate::tourism::TouristId| matches!(w.tourism.tourists[id].state, TouristState::Sightseeing { until: u, .. } if u == until);
    // The rest of the crowd is only reckoned.
    let crowd = |w: &World| w.shore.beaches[&bid].visitors;
    w.shore.beaches.get_mut(&bid).unwrap().draw = 80.0;
    w.reckon_beach_crowds();
    assert_eq!((crowd(&w), w.sand_packed()), (80, 0));
    minutes_of_packing(&mut w, &sitters, 10);
    assert!(on_the_sand(&w, &sitters).len() == sitters.len() && on_the_way(&w) && sunning.iter().all(|t| still_there(&w, *t)), "a fine afternoon");
    assert!(on_foot.iter().all(|id| strolls(&w, *id)), "a fine afternoon for a stroll, too");

    w.weather.spell = crate::weather::Spell::Storm;
    w.weather.cloud = 0.95;
    let gone = minutes_of_packing(&mut w, &sitters, 5);
    let left = on_the_sand(&w, &sitters).len();
    assert!(left > sitters.len() / 3 && left < sitters.len(), "they pack up one after another: {gone:?}");
    minutes_of_packing(&mut w, &sitters, 10);
    assert!(on_the_sand(&w, &sitters).is_empty(), "the sand is empty in 15 minutes");
    assert_eq!(bikes_left(&w), 0, "their bikes went with them");
    let under = w.parks.under_roofs.len();
    assert!(under >= 1 && under <= sitters.len() * 2 / 3, "{under} of {} wait under the footbridge", sitters.len());
    assert!(w.parks.under_roofs.iter().all(|(id, at)| at.y.abs() < 14.0 && matches!(w.citizens[*id].activity, Activity::Traveling { to: None, .. })), "on their way there");
    assert!(!on_the_way(&w), "the latecomer turned around");
    assert!(!on_foot.iter().any(|id| strolls(&w, *id)), "so did the strollers");
    assert_eq!(beach_strolls(&w), 0, "nobody strolls there in a storm");
    assert!(!sunning.iter().any(|t| still_there(&w, *t)) && still_there(&w, indoors), "visitors left the sand, not the museum");
    // (Nobody walks in this test: the visitors' next step takes them away.)
    w.tourism.tourists.clear();
    w.reckon_beach_crowds();
    assert_eq!((crowd(&w), w.sand_packed()), (0, 4));
    assert!(!w.park_open_for_visits(beach), "no visits planned");
    assert_eq!(w.choose_place(late, LandUse::Park, false), None, "nobody sets out in a storm");

    w.weather.spell = crate::weather::Spell::Normal;
    w.weather.cloud = 0.1;
    let mut back = Vec::new();
    for _ in 0..12 {
        minutes_of_packing(&mut w, &sitters, 20);
        back.push(crowd(&w));
    }
    assert!(w.park_open_for_visits(beach));
    assert!(back[0] < 35 && (30..60).contains(&back[1]) && back[11] > 75, "little by little: {back:?}");
    assert!(back.windows(2).all(|b| b[0] <= b[1]) && w.sand_packed() == 0, "{back:?}");
    assert!(w.parks.under_roofs.is_empty(), "the last have left the footbridge");
}

/// [r45-crowd] In light rain most pack up, a few stay, each on one of the towels
/// that are still out (they sat on the bare sand: theirs were packed away). The
/// few who don't mind it come all the same, and take one of those towels, and
/// nobody sends them home on the way; everybody else stays away.
#[test]
fn in_a_drizzle_a_few_stay_on_the_sand() {
    let (mut w, _, beach) = beach_behind(LandUse::Park);
    let (bid, _) = w.beach_on(beach).expect("the beach");
    let sitters = lie_on_the_sand(&mut w, beach, None, 0);
    let seed = w.buildings[bid].seed;
    let towels = |w: &World| -> Vec<Vec2> {
        let spots = &w.lots[beach].park.as_ref().unwrap().benches;
        crate::shore::towel_order(spots.len(), seed).into_iter().take(crate::shore::towels_out(spots.len(), w.sand_packed())).map(|i| spots[i].0).collect()
    };
    // (It never rains on the test town's desert.)
    w.weather.climate = crate::landscape::Climate::Temperate;
    w.weather.cloud = 0.68;
    let mut gone = Vec::new();
    for _ in 0..25 {
        gone.extend(minutes_of_packing(&mut w, &sitters, 1));
        let out = towels(&w);
        assert!(on_the_sand(&w, &sitters).iter().all(|id| out.contains(&w.citizens[*id].pos)), "everybody has a towel");
    }
    let left = on_the_sand(&w, &sitters).len();
    assert!(left >= 1 && left * 3 < sitters.len(), "{left} of {} stay: {gone:?}", sitters.len());
    minutes_of_packing(&mut w, &sitters, 60);
    assert_eq!(on_the_sand(&w, &sitters).len(), left, "they don't mind it");
    // Newcomers.
    w.weather.temp_c = 28.0;
    w.hourly_shore();
    let new: Vec<CitizenId> = (0..200u64).map(|k| w.citizens.insert(Citizen::newcomer(format!("Newcomer {k}"), 9000 + k, 30, None, None, Vec2::new(-150.0, -8.0), 0))).collect();
    let (come, stay): (Vec<CitizenId>, Vec<CitizenId>) = new.iter().partition(|id| w.choose_place(**id, LandUse::Park, false) == Some(bid));
    assert!((8..50).contains(&come.len()), "{} of {} still come", come.len(), new.len());
    assert!(stay.iter().all(|id| !w.sits_out(w.citizens[*id].seed)));
    for id in &come {
        w.travel_to(*id, Some(bid), Purpose::Visit(LandUse::Park));
    }
    minutes_of_packing(&mut w, &sitters, 30);
    assert!(come.iter().all(|id| matches!(w.citizens[*id].activity, Activity::Traveling { to: Some(b), .. } if b == bid)), "nobody turns around");
    let out = towels(&w);
    assert!(out.len() * 3 < w.lots[beach].park.as_ref().unwrap().benches.len(), "most towels are packed away");
    for pick in 0..40 {
        let (at, _, _) = w.free_seat(beach, pick).expect("room on the sand");
        assert!(out.iter().any(|t| t.distance(at) < 1.0), "a seat on the bare sand at {at}");
        let at = w.beach_spot(w.lots[beach].center, pick as u64);
        assert!(out.contains(&at), "a visitor on the bare sand at {at}");
    }
}
