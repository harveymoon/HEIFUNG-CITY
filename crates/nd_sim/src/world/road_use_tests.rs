//! [w1-roads] A road's use is set on the road, not read from its lanes:
//! a three-lane one-way street set to Mixed keeps its pavements and the
//! lots along it; a road from before keeps what its lanes made it.

use super::*;
use crate::world::test_util::TestCity;
use crate::roads::{RoadUse, WaySpec};

fn one_way(car_only: Option<bool>) -> Gesture {
    Gesture::Road { points: vec![Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], lanes_fwd: 3, lanes_bwd: 0, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only }
}

fn build(w: &mut World, g: Gesture) -> GestureId {
    let id = w.add_gesture(g);
    w.try_implement().expect("implemented");
    id
}

fn the_street(w: &World) -> &crate::roads::Segment {
    let (sid, _, _) = w.roads.nearest_street(Vec2::new(0.0, 0.0)).expect("a street");
    w.roads.segment(sid)
}

#[test]
fn a_three_lane_one_way_mixed_street_keeps_its_pavements_and_lots() {
    let mut w = TestCity::flat().quiet().treasury(5_000_000.0).build();
    build(&mut w, one_way(Some(false)));
    let s = the_street(&w);
    assert_eq!(s.road_use(), RoadUse::Mixed);
    assert!(!s.is_highway() && !s.is_motorway() && !s.fronts_nothing(), "a street, not a highway");
    // Lots along it: zoning beside it takes.
    w.add_zone(vec![Vec2::new(-380.0, 8.0), Vec2::new(380.0, 8.0), Vec2::new(380.0, 60.0), Vec2::new(-380.0, 60.0)], LandUse::Residential);
    assert!(w.lots.values().any(|l| l.land_use == LandUse::Residential && l.car_access()), "lots front the mixed street");
    // A street crossing it meets it at a junction, as streets do.
    w.add_gesture(Gesture::Road { points: vec![Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: Some(false) });
    w.try_implement().unwrap();
    let n = w.roads.node_near(Vec2::ZERO, 1.0).expect("a junction");
    assert_eq!(w.roads.node(n).segments.iter().filter(|&&s| w.roads.try_segment(s).is_some()).count(), 4);
}

#[test]
fn the_same_road_set_to_cars_only_is_a_highway_and_fronts_nothing() {
    let mut w = TestCity::flat().quiet().treasury(5_000_000.0).build();
    build(&mut w, one_way(Some(true)));
    let s = the_street(&w);
    assert_eq!(s.road_use(), RoadUse::CarOnly);
    assert!(s.is_highway() && s.fronts_nothing());
    // Two lanes, cars only: still no pavements, though not a highway.
    let mut w2 = TestCity::flat().quiet().treasury(5_000_000.0).build();
    build(&mut w2, Gesture::Road { points: vec![Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], lanes_fwd: 2, lanes_bwd: 0, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: Some(true) });
    let s = the_street(&w2);
    assert!(!s.is_highway() && s.is_motorway() && s.fronts_nothing());
}

#[test]
fn an_older_road_keeps_the_use_its_lanes_gave_it_and_loads_so() {
    let mut w = TestCity::flat().quiet().treasury(5_000_000.0).build();
    let id = build(&mut w, one_way(None));
    assert!(the_street(&w).is_highway(), "a 3-lane one-way road from before is a highway");
    // A save from before the field: no car_only anywhere.
    let ron = w.to_ron().expect("saved");
    assert!(!ron.contains("car_only"), "unset uses are not written");
    let w2 = World::from_ron(&ron).expect("loaded");
    assert!(the_street(&w2).is_highway(), "still a highway after loading");
    // Switching it to Mixed (the Edit panel) brings its pavements back.
    let mut w = w;
    let Some(Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, .. }) = w.gesture(id) else { panic!() };
    w.set_gesture(id, Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, car_only: Some(false) }, true);
    w.try_implement().unwrap();
    assert!(!the_street(&w).fronts_nothing(), "pavements back");
    let ron = w.to_ron().expect("saved");
    let w3 = World::from_ron(&ron).expect("loaded");
    assert_eq!(the_street(&w3).road_use(), RoadUse::Mixed, "the use set is saved");
}

#[test]
fn road_use_is_read_as_before_when_unset() {
    assert_eq!(WaySpec::new(RoadKind::Street, 3, 0, None).road_use(), RoadUse::CarOnly);
    assert_eq!(WaySpec::new(RoadKind::Street, 2, 0, None).road_use(), RoadUse::Mixed);
    assert_eq!(WaySpec::new(RoadKind::Street, 3, 0, Some(false)).road_use(), RoadUse::Mixed);
    assert_eq!(WaySpec::new(RoadKind::Street, 1, 1, Some(true)).road_use(), RoadUse::CarOnly);
    assert_eq!(WaySpec::new(RoadKind::Path, 0, 0, None).road_use(), RoadUse::Pedestrian);
    assert_eq!(RoadUse::parse("car_only"), Some(RoadUse::CarOnly));
    assert_eq!(RoadUse::parse("Mixed"), Some(RoadUse::Mixed));
    assert_eq!(RoadUse::parse("pedestrian"), Some(RoadUse::Pedestrian));
}

/// [r19-ramp] A car-only slip road ending on a Mixed avenue leaves the
/// avenue Mixed: its zoning, lots and the right to zone it again stay; only
/// the lots under the ramp go. The ramp's end splits the avenue, and the
/// split pieces took the use of the ramp being laid (Harvey's Zenith
/// Esplanade, flag day 7: "it just erased the whole industrial zoning").
#[test]
fn a_car_only_ramp_onto_a_zoned_avenue_keeps_the_avenue_and_its_lots() {
    let mut w = TestCity::flat().quiet().treasury(5_000_000.0).build();
    build(&mut w, Gesture::Road { points: vec![Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], lanes_fwd: 2, lanes_bwd: 2, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: Some(false) });
    build(&mut w, Gesture::Road { points: vec![Vec2::new(-400.0, 160.0), Vec2::new(400.0, 160.0)], lanes_fwd: 3, lanes_bwd: 0, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: Some(true) });
    w.add_zone(vec![Vec2::new(-380.0, 8.0), Vec2::new(380.0, 8.0), Vec2::new(380.0, 60.0), Vec2::new(-380.0, 60.0)], LandUse::Industrial);
    w.add_zone(vec![Vec2::new(-380.0, -8.0), Vec2::new(380.0, -8.0), Vec2::new(380.0, -60.0), Vec2::new(-380.0, -60.0)], LandUse::Industrial);
    let count = |w: &World, f: &dyn Fn(Vec2) -> bool| w.lots.values().filter(|l| l.land_use == LandUse::Industrial && l.usable() && f(l.center)).count();
    let south = |p: Vec2| p.y < 0.0;
    let far_north = |p: Vec2| p.y > 0.0 && p.x < -80.0;
    let (s0, n0) = (count(&w, &south), count(&w, &far_north));
    assert!(s0 > 4 && n0 > 2, "lots along the avenue first: south {s0}, north {n0}");
    // An off-ramp, cars only (the Ramp tool's use), from the highway down
    // onto the avenue.
    build(&mut w, Gesture::Road { points: vec![Vec2::new(120.0, 160.0), Vec2::new(60.0, 90.0), Vec2::new(20.0, 0.0)], lanes_fwd: 1, lanes_bwd: 0, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: Some(true) });
    let ramp_end = w.roads.node_near(Vec2::new(20.0, 0.0), 3.0).expect("the ramp meets the avenue");
    assert!(w.roads.node(ramp_end).segments.iter().any(|&s| w.roads.try_segment(s).is_some_and(|g| g.ramp)), "a slip road ends there");
    for (_, s) in w.roads.alive_segments().filter(|(_, s)| s.lanes_fwd == 2 && s.lanes_bwd == 2) {
        assert_eq!(s.road_use(), RoadUse::Mixed, "the avenue stays Mixed");
        assert!(!s.fronts_nothing());
    }
    let (s1, n1) = (count(&w, &south), count(&w, &far_north));
    assert_eq!(s1, s0, "the far side of the avenue keeps every lot ({s0} -> {s1}; north {n0} -> {n1})");
    // (The new junction re-slices the block beside it: a lot may split.)
    assert!(n1 >= n0, "lots away from the ramp stay ({n0} -> {n1})");
    // And the avenue can be zoned again past the zone's end.
    let p = w.parcels.at(Vec2::new(-200.0, 30.0)).expect("a parcel along the avenue");
    assert!(w.parcel_refusal(p, Some(LandUse::Industrial)).is_none(), "zoning along it is allowed");
    // A save the bug already hit: the avenue's pieces car-only though the
    // road is set to Mixed (the Edit panel read "Mixed" and could not set
    // it back, Harvey's second flag). Loading lays the roads from the plan
    // again, so the avenue fronts its lots once more.
    let mut hit = w;
    for s in hit.roads.segments.iter_mut().filter(|s| s.alive && s.lanes_fwd == 2 && s.lanes_bwd == 2) {
        s.car_only = Some(true);
    }
    hit.as_old_save();
    let fixed = World::from_ron(&hit.to_ron().expect("saved")).expect("loaded");
    for (_, s) in fixed.roads.alive_segments().filter(|(_, s)| s.lanes_fwd == 2 && s.lanes_bwd == 2) {
        assert_eq!(s.road_use(), RoadUse::Mixed, "the avenue is Mixed again after loading");
    }
    assert_eq!(count(&fixed, &south), s0, "and keeps its lots");
}

/// [r19-ramp] A road set to Car-only whose pieces were all built open (the
/// setting never reached them) keeps what was built when a save is loaded:
/// laid again from its setting it would front nothing and pull down every
/// building along it (Harvey's day-82 Neon Parade: a fire station, a
/// precinct, a medical centre and three schools). Its setting goes back to
/// Mixed.
#[test]
fn a_car_only_setting_that_never_reached_its_pieces_keeps_the_road_open_on_load() {
    let mut w = TestCity::flat().quiet().treasury(5_000_000.0).build();
    let id = build(&mut w, Gesture::Road { points: vec![Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], lanes_fwd: 2, lanes_bwd: 2, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: Some(false) });
    w.add_zone(vec![Vec2::new(-380.0, 8.0), Vec2::new(380.0, 8.0), Vec2::new(380.0, 60.0), Vec2::new(-380.0, 60.0)], LandUse::Industrial);
    let lots = w.lots.values().filter(|l| l.land_use == LandUse::Industrial && l.usable()).count();
    assert!(lots > 4);
    // The setting says Car-only, the built pieces are open (an old save).
    if let Some(Gesture::Road { car_only, .. }) = w.master.gestures.get_mut(&id) {
        *car_only = Some(true);
    }
    let loaded = World::from_ron(&w.to_ron().expect("saved")).expect("loaded");
    assert_eq!(the_street(&loaded).road_use(), RoadUse::Mixed, "the road stays as built");
    assert!(matches!(loaded.gesture(id), Some(Gesture::Road { car_only: Some(false), .. })), "its setting reads Mixed");
    assert_eq!(loaded.lots.values().filter(|l| l.land_use == LandUse::Industrial && l.usable()).count(), lots, "every lot along it stays");
}

/// [r30-roads] One profile for a road being drawn and for its built
/// pieces: the same spec answers alike, and the use set wins over lanes.
#[test]
fn the_profile_of_a_drawn_road_matches_its_built_pieces() {
    use crate::roads::WayClass;
    for car_only in [None, Some(false), Some(true)] {
        let mut w = TestCity::flat().build();
        build(&mut w, one_way(car_only));
        let s = the_street(&w).clone();
        let drawn = WaySpec::new(RoadKind::Street, 3, 0, car_only).laying();
        let built = s.profile();
        assert_eq!(drawn.highway, built.highway, "{car_only:?}: highway");
        assert_eq!(drawn.motorway, built.motorway, "{car_only:?}: cars only");
        assert_eq!(drawn.fronts_lots(), built.fronts_lots(), "{car_only:?}: fronts lots");
        assert_eq!(drawn.walkable(), built.walkable(), "{car_only:?}: walkable");
        assert_eq!(drawn.widths(), built.widths(), "{car_only:?}: widths");
    }
    let mixed = WaySpec::new(RoadKind::Street, 3, 0, Some(false)).laying();
    assert!(!mixed.highway && mixed.class() == WayClass::Street && mixed.widths().pavement > 0.0);
    let cars = WaySpec::new(RoadKind::Street, 1, 1, Some(true)).laying();
    assert!(cars.motorway && cars.widths().pavement == 0.0 && cars.widths().deck < WaySpec::street(1, 1).widths().deck);
    assert!(WaySpec::ring(3).laying().ring_cuts() && !WaySpec::ring(3).laying().highway);
}

/// [r30-roads] The rule functions read the use: a three-lane one-way
/// street set to Mixed is a street (it meets the streets it crosses at a
/// junction and climbs as a local street), not a highway.
#[test]
fn a_mixed_three_lane_one_way_is_not_refused_as_a_highway() {
    use crate::roads::{separated, WayClass};
    let mut w = TestCity::flat().build();
    w.add_gesture(Gesture::Road { points: vec![Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: Some(false) });
    w.try_implement().expect("the cross street");
    let pts = [Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)];
    let mixed = WaySpec::new(RoadKind::Street, 3, 0, Some(false));
    let cars = WaySpec::new(RoadKind::Street, 3, 0, Some(true));
    assert_eq!(w.crossing_refusal(&pts, &[], mixed, &[]), None, "a Mixed one-way meets the street at grade");
    assert!(!separated(mixed.laying().class(), 0.0, WayClass::Street, 0.0), "Mixed: a junction with the street");
    assert!(separated(cars.laying().class(), 0.0, WayClass::Street, 0.0), "cars only: a highway passes over");
    assert_eq!(super::water::land_grade(mixed), super::water::LOCAL_STREET_GRADE);
    assert_eq!(super::water::land_grade(cars), super::water::STREET_GRADE);
    assert_eq!(super::water::land_grade(WaySpec::new(RoadKind::Street, 3, 0, None)), super::water::STREET_GRADE);
}
