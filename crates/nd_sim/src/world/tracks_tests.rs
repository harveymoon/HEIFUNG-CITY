//! [r34-offroad] Gravel roads and dirt tracks: who may drive them, the lots
//! along them, paving one, and saving them.

use super::*;
use crate::roads::WaySurface;
use crate::traffic::LaneKind;

/// Two streets 600 m apart, east and west (dead ends to the north), joined
/// by a gravel road at y 100 and (`detour`) far to the south by a long
/// paved street.
fn town(detour: bool) -> (World, GestureId) {
    let mut w = crate::world::test_util::TestCity::flat().quiet().treasury(5_000_000.0).build();
    w.add_road(&[Vec2::new(-300.0, -500.0), Vec2::new(-300.0, 300.0)], 1, 1);
    w.add_road(&[Vec2::new(300.0, -500.0), Vec2::new(300.0, 300.0)], 1, 1);
    if detour {
        w.add_road(&[Vec2::new(-300.0, -500.0), Vec2::new(300.0, -500.0)], 1, 1);
    }
    let g = w.add_track(&[Vec2::new(-300.0, 100.0), Vec2::new(300.0, 100.0)], WaySurface::Gravel);
    w.tick(&mut crate::mind::IdleMind);
    (w, g)
}

fn ends(w: &World) -> ((SegmentId, Vec2), (SegmentId, Vec2)) {
    // The west street's northbound lane, to the east street's southbound
    // (reached from the north: across by the gravel, or round by the
    // dead end at the top).
    let a = Vec2::new(-301.75, 0.0);
    let b = Vec2::new(298.25, 0.0);
    let (fa, _, pa) = w.roads.nearest_street(a).unwrap();
    let (fb, _, pb) = w.roads.nearest_street(b).unwrap();
    ((fa, pa), (fb, pb))
}

fn on_track(w: &World, route: &[crate::traffic::LaneId]) -> bool {
    route.iter().any(|&l| w.traffic.net.lanes[l as usize].track)
}

#[test]
fn a_track_is_laid_gravel_with_its_own_limit_and_no_pavement() {
    let (w, g) = town(false);
    let pieces: Vec<_> = w.roads.alive_segments().filter(|(_, s)| s.way == Some(g.0)).collect();
    assert!(!pieces.is_empty());
    for (sid, s) in &pieces {
        assert_eq!(s.surface, WaySurface::Gravel);
        let p = s.profile();
        assert!(p.is_track() && !p.kerb_parking() && !p.stops() && p.widths().pavement == 0.0 && !p.motorway);
        for &l in w.traffic.net.lanes_on(sid).unwrap() {
            let lane = &w.traffic.net.lanes[l as usize];
            assert!(lane.track);
            assert!((lane.speed_limit - 40.0 / 3.6).abs() < 0.01, "gravel is 40 km/h");
            assert!(lane.rough >= WaySurface::Gravel.roughness() - 1e-3, "and rides rough");
        }
    }
    // The streets either side are paved as ever.
    assert!(w.roads.alive_segments().filter(|(_, s)| s.way != Some(g.0) && s.is_street()).all(|(_, s)| s.surface == WaySurface::Paved));
}

/// Harvey 2026-12-03: "only special trucks and off-road vehicles can ride
/// on these roads". With only the gravel road between the two streets, a
/// car finds no route; a pickup (an off-road vehicle) takes the gravel.
#[test]
fn a_car_refuses_a_gravel_only_route_and_a_pickup_takes_it() {
    let (w, _) = town(false);
    let (start, s0) = lane_heading(&w, Vec2::new(-300.0, 0.0), 1.0);
    let (goal, s1) = lane_heading(&w, Vec2::new(300.0, 0.0), -1.0);
    let net = &w.traffic.net;
    assert!(net.route_lanes(start, s0, goal, s1).is_none(), "an ordinary car may not cross by the gravel road");
    let r = net.route_lanes_for(start, s0, goal, s1, true).expect("a pickup crosses by the gravel road");
    assert!(on_track(&w, &r.0));
    // And by the points either side, as the world plans a drive.
    let ((fa, pa), (fb, pb)) = ends(&w);
    assert!(net.find_route(fa, pa, fb, pb).is_none());
    // The rule by body: a sedan and a bus are not off-road vehicles; a
    // pickup, an SUV, a tipper and any fire engine or military lorry are.
    use crate::vehicle::{offroad_capable, BodyType, VehicleRole};
    assert!(!offroad_capable(VehicleRole::Private, BodyType::Sedan) && !offroad_capable(VehicleRole::Bus, BodyType::BubbleBus));
    assert!(offroad_capable(VehicleRole::Private, BodyType::Pickup) && offroad_capable(VehicleRole::Private, BodyType::Suv) && offroad_capable(VehicleRole::Lorry, BodyType::Tipper));
    assert!(offroad_capable(VehicleRole::Emergency, BodyType::BoxVan) && offroad_capable(VehicleRole::Military, BodyType::Curtainsider));
}

/// The lane of the street at `p` heading `dir` (+1 north, -1 south), and
/// how far along it `p` is.
fn lane_heading(w: &World, p: Vec2, dir: f32) -> (crate::traffic::LaneId, f32) {
    let (sid, _, _) = w.roads.nearest_street(p).unwrap();
    let net = &w.traffic.net;
    let l = *net.lanes_on(&sid).unwrap().iter().find(|&&l| {
        let pts = &net.lanes[l as usize].points;
        (pts[pts.len() - 1].y - pts[0].y) * dir > 0.0
    }).expect("a lane that way");
    (l, net.lanes[l as usize].project(p).0)
}

/// With a long paved way round as well, the car drives round and the
/// pickup takes the shorter gravel road: from the west street heading
/// north to the east street heading south.
#[test]
fn a_car_routes_round_a_gravel_road_a_pickup_cuts_through() {
    let (w, _) = town(true);
    let (start, s0) = lane_heading(&w, Vec2::new(-300.0, 0.0), 1.0);
    let (goal, s1) = lane_heading(&w, Vec2::new(300.0, 0.0), -1.0);
    let net = &w.traffic.net;
    let car = net.route_lanes_for(start, s0, goal, s1, false).expect("a car goes round by the paved streets");
    assert!(!on_track(&w, &car.0), "the car keeps off the gravel");
    let pickup = net.route_lanes_for(start, s0, goal, s1, true).expect("the pickup's route");
    assert!(on_track(&w, &pickup.0), "the pickup cuts through on the gravel");
    let len = |r: &[crate::traffic::LaneId]| r.iter().map(|&l| net.lanes[l as usize].length).sum::<f32>();
    assert!(len(&pickup.0) + 500.0 < len(&car.0), "the gravel is the short way: {} against {}", len(&pickup.0), len(&car.0));
}

/// A car going to (or from) a place on the gravel road may drive it: a
/// home or a farm up a track is never cut off.
#[test]
fn a_car_may_drive_a_track_to_a_place_on_it() {
    let (w, _) = town(false);
    let ((fa, pa), _) = ends(&w);
    let (ts, _, tp) = w.roads.nearest_street(Vec2::new(0.0, 106.0)).unwrap();
    assert!(w.roads.segment(ts).is_track());
    let r = w.traffic.net.find_route(fa, pa, ts, tp).expect("a car may drive up the track to a place on it");
    assert!(on_track(&w, &r.0));
    // Weighed four times, so it drives as little of the track as it can.
    assert_eq!(crate::traffic::TRACK_ACCESS_COST, 4.0);
}

/// Harvey: "fancy districts cant zone on it". Along a gravel road only
/// homes, works and parks zone; in an upmarket district nothing does.
#[test]
fn only_low_tier_uses_zone_along_a_track() {
    let mut w = crate::world::test_util::TestCity::flat().quiet().treasury(5_000_000.0).build();
    w.add_road(&[Vec2::new(-400.0, -300.0), Vec2::new(-400.0, 300.0)], 1, 1);
    w.add_track(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], WaySurface::Dirt);
    let along: Vec<usize> = (0..w.parcels.parcels.len()).filter(|&i| w.parcels.parcels[i].track_only && w.parcels.parcels[i].center.x > -300.0).collect();
    assert!(along.len() >= 4, "parcels front the dirt track: {}", along.len());
    let i = along[0];
    assert!(w.parcel_refusal(i, Some(LandUse::Commercial)).is_some_and(|why| why.contains("gravel road or dirt track")));
    assert!(w.parcel_refusal(i, Some(LandUse::Civic)).is_some());
    for lu in [LandUse::Residential, LandUse::Industrial, LandUse::Park] {
        assert_eq!(w.parcel_refusal(i, Some(lu)), None, "{lu:?} may line a track");
    }
    // The paved street's own parcels take anything.
    let street = (0..w.parcels.parcels.len()).find(|&i| !w.parcels.parcels[i].track_only && w.parcels.parcels[i].street_frontage && w.parcels.parcels[i].center.y.abs() > 60.0).expect("a street parcel");
    assert_eq!(w.parcel_refusal(street, Some(LandUse::Commercial)), None);
    // An upmarket district over the track: nothing zones along it.
    let d = w.create_district(Some("Hilltop".into())).unwrap();
    w.paint_district_circle(w.parcels.parcels[i].center, 60.0, d).unwrap();
    w.set_district_policy(d, crate::world::districts::PolicyChange { story: Some(Some(crate::stories::Story::FoundersCampus)), ..Default::default() }).unwrap();
    assert!(w.parcel_refusal(i, Some(LandUse::Residential)).is_some_and(|why| why.contains("upmarket")));
    assert!(crate::stories::Story::FoundersCampus.upmarket() && crate::stories::Story::AfterglowMile.upmarket() && crate::stories::Story::EmpireDistrict.upmarket());
    assert!(!crate::stories::Story::Shantytown.upmarket() && !crate::stories::Story::EcoVillage.upmarket());
}

/// The land along a track is worth less, and a lot on one no more than
/// the Low tier's.
#[test]
fn land_along_a_track_is_cheap() {
    let mut w = crate::world::test_util::TestCity::flat().quiet().treasury(5_000_000.0).build();
    w.add_road(&[Vec2::new(-400.0, -300.0), Vec2::new(-400.0, 300.0)], 1, 1);
    w.add_road(&[Vec2::new(-400.0, -200.0), Vec2::new(400.0, -200.0)], 1, 1);
    w.add_track(&[Vec2::new(-400.0, 200.0), Vec2::new(400.0, 200.0)], WaySurface::Gravel);
    w.update_land_value();
    let street = w.land_value.at(Vec2::new(100.0, -180.0));
    let track = w.land_value.at(Vec2::new(100.0, 180.0));
    assert!(track + 0.05 < street, "land on the gravel ({track:.3}) is worth less than on the street ({street:.3})");
    assert!(super::tracks::TRACK_LOT_CAP < crate::buildings::Tier::MID_FROM);
}

/// Harvey: "fancy districts cant zone on it". Homes built on a lot along a
/// track come out Low tier on dear land, and in a district whose look
/// builds a step up (Suburban: never Low elsewhere) as well.
#[test]
fn nothing_above_low_tier_is_built_on_a_track() {
    use crate::districts::{Look, ResidentialSpec};
    use crate::world::test_util::square;
    let mut w = crate::world::test_util::TestCity::flat().quiet().treasury(5_000_000.0).build();
    w.add_road(&[Vec2::new(-400.0, -300.0), Vec2::new(-400.0, 300.0)], 1, 1);
    w.add_track(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], WaySurface::Gravel);
    w.add_zone(square(-300.0, 4.0, 300.0), LandUse::Residential);
    w.land_value.fill(0.9);
    let mut lots: Vec<(LotId, f32)> = w.lots.iter().filter(|(id, l)| l.usable() && l.building.is_none() && l.land_use == LandUse::Residential && w.lot_on_track(*id)).map(|(id, l)| (id, l.center.x)).collect();
    lots.sort_by(|a, b| a.1.total_cmp(&b.1));
    assert!(lots.len() >= 2, "homes' lots on the gravel: {}", lots.len());
    assert!(crate::buildings::Tier::for_land_value(w.land_value.at(w.lots[lots[0].0].center)) == Tier::High, "the land itself is dear");
    // Plain: the lot's value is capped.
    let b = w.build_on_as(lots[0].0, None).expect("a home goes up");
    assert_eq!(w.buildings[b].tier, Tier::Low, "no dear homes on a gravel road");
    // A Suburban district (its look builds Low land a step up) over it.
    let d = w.create_district(Some("Pinewood".into())).unwrap();
    w.paint_district_polygon(&square(-400.0, -100.0, 800.0), d).unwrap();
    w.set_district_policy(d, crate::world::districts::PolicyChange { residential: Some(Some(ResidentialSpec::Suburban)), ..Default::default() }).unwrap();
    let b = w.build_on_as(lots[1].0, None).expect("a home goes up");
    assert_eq!(w.buildings[b].look, Some(Look::Suburban));
    assert_eq!(w.buildings[b].tier, Tier::Low, "the look does not lift it on a track");
    assert_eq!(w.sale_tier(b), Tier::Low, "nor does the land market");
}

/// Paving a track costs money and makes it a street every vehicle uses.
#[test]
fn paving_a_track_makes_a_street() {
    let (mut w, g) = town(false);
    let cost = w.pave_cost(g);
    assert!(cost > 600.0 * crate::roads::PAVE_COST_PER_M_LANE, "about 600 m of two lanes: {cost}");
    let before = w.economy.treasury;
    let msg = w.pave_way(g).expect("paved");
    assert!(msg.contains("paved"), "{msg}");
    assert!((before - w.economy.treasury - cost).abs() < 1.0);
    assert!(w.roads.alive_segments().all(|(_, s)| s.surface == WaySurface::Paved));
    assert!(w.traffic.net.lanes.iter().all(|l| !l.track));
    w.tick(&mut crate::mind::IdleMind);
    let ((fa, pa), (fb, pb)) = ends(&w);
    assert!(w.traffic.net.find_route(fa, pa, fb, pb).is_some(), "now a car crosses");
    assert!(w.pave_way(g).is_err(), "paved once");
}

/// [r42-transit] A block bulldozed out of a gravel road leaves gravel on both
/// sides of the gap (the part past it used to come back as a paved street),
/// and paving the road while the cut is still waiting paves both.
#[test]
fn a_track_cut_in_two_keeps_its_surface_on_both_parts() {
    let cut = |pave: bool| {
        let mut w = crate::world::test_util::TestCity::flat().quiet().build();
        let g = w.add_track(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], WaySurface::Gravel);
        for x in [-100.0, 100.0] {
            w.add_road(&[Vec2::new(x, -200.0), Vec2::new(x, 200.0)], 1, 1);
        }
        w.economy.treasury = 1_000_000.0;
        assert_eq!(w.remove_road_piece(g, 200.0, 400.0), 2);
        if pave {
            w.pave_way(g).expect("paved");
        }
        w.implement();
        [-200.0, 200.0].map(|x| {
            let s = w.roads.segment(w.roads.nearest_street(Vec2::new(x, 0.0)).unwrap().0);
            (s.way == Some(g.0), s.surface)
        })
    };
    assert_eq!(cut(false), [(true, WaySurface::Gravel), (false, WaySurface::Gravel)]);
    assert_eq!(cut(true), [(true, WaySurface::Paved), (false, WaySurface::Paved)]);
}

/// A dirt track turns to mud in the rain and rides rougher.
#[test]
fn a_dirt_track_turns_to_mud_in_rain() {
    let mut w = crate::world::test_util::TestCity::flat().quiet().build();
    w.add_road(&[Vec2::new(-300.0, -300.0), Vec2::new(-300.0, 300.0)], 1, 1);
    w.add_track(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], WaySurface::Dirt);
    let rough = |w: &World| w.traffic.net.lanes.iter().filter(|l| l.track && matches!(l.kind, LaneKind::Road { .. })).map(|l| l.rough).fold(0.0, f32::max);
    w.weather.cloud = 0.2;
    w.apply_road_wear();
    let dry = rough(&w);
    w.weather.cloud = 0.9;
    w.weather.temp_c = 12.0;
    // [r37-wild] The test town is a desert: its heavy sky stays dry (the
    // one rain rule, `Weather::precip`), a temperate one's rains.
    assert!(!w.tracks_muddy(), "no rain in a desert");
    w.weather.climate = crate::landscape::Climate::Temperate;
    w.hourly_tracks();
    assert!(w.tracks_muddy());
    assert!(rough(&w) > dry + 0.2, "mud: {} against {dry}", rough(&w));
}

/// A city with tracks saves and loads them; a street's pieces write no
/// surface (old saves load paved).
#[test]
fn tracks_survive_a_save() {
    let (w, g) = town(false);
    let text = w.to_ron().expect("saves");
    let back = World::from_ron(&text).expect("loads");
    assert_eq!(back.way_surface(g), WaySurface::Gravel);
    assert!(back.roads.alive_segments().any(|(_, s)| s.surface == WaySurface::Gravel));
    assert!(back.traffic.net.lanes.iter().any(|l| l.track));
    let street = ron::to_string(&w.roads.segments.iter().find(|s| s.alive && s.surface.is_paved()).unwrap()).unwrap();
    assert!(!street.contains("surface"), "a paved piece writes no surface: {street}");
}
