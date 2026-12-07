//! [r15-lots] Lots judged by their shape without the booleans' crumbs,
//! backland with no street, and scraps folded into a neighbour.

use super::*;

/// A street along y = 0 and the line its lots front (the corridor's edge).
fn street() -> (RoadNetwork, f32) {
    let mut r = RoadNetwork::default();
    r.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    let (sid, _) = r.alive_segments().next().unwrap();
    let h = r.segment(sid).corridor_half_width();
    (r, h)
}

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

fn lot_of(poly: Vec<Vec2>, roads: &RoadNetwork) -> Lot {
    let c = inner_center(&poly);
    make_lot(ZoneId::default(), LandUse::Residential, poly, c, roads).expect("a lot")
}

/// (F1) A house plot with a half-metre step in its back fence and a
/// hairline tail where a cut slid past: both were "sharp" or a "sliver"
/// and the plot dead ground; judged without the crumbs it is a lot.
#[test]
fn a_lot_is_not_dead_for_its_outlines_crumbs() {
    let (roads, h) = street();
    let step = vec![v(0.0, h), v(20.0, h), v(20.0, h + 30.0), v(10.0, h + 30.0), v(10.0, h + 29.5), v(0.0, h + 29.5)];
    assert!(reflex_vertex(&step, 0.6).is_some(), "the raw step reads as a sharp corner");
    let l = lot_of(step.clone(), &roads);
    assert!(!l.landlocked, "{:?}", landlocked_why(LandUse::Residential, &step, &roads));
    let tail = vec![v(0.0, h), v(20.0, h), v(20.0, h + 30.0), v(10.0, h + 30.0), v(10.3, h + 55.0), v(9.7, h + 30.0), v(0.0, h + 30.0)];
    assert!(reflex_vertex(&tail, 0.6).is_some() || polygon_area(&tail) / perimeter(&tail).powi(2) < MIN_COMPACTNESS, "the raw tail reads as dead");
    let l = lot_of(tail.clone(), &roads);
    assert!(!l.landlocked, "{:?}", landlocked_why(LandUse::Residential, &tail, &roads));
    assert!(l.polygon.iter().all(|p| p.y <= h + 30.01), "the hairline is cut off the lot: {:?}", l.polygon);
    assert!((l.area() - 600.0).abs() < 1.0, "and nothing else: {}", l.area());
    assert!(l.car_access());
}

/// (F1) A real L and a real shard stay what they are.
#[test]
fn a_real_notch_or_shard_is_still_no_lot() {
    let (roads, h) = street();
    let ell = vec![v(0.0, h), v(30.0, h), v(30.0, h + 15.0), v(15.0, h + 15.0), v(15.0, h + 30.0), v(0.0, h + 30.0)];
    assert_eq!(landlocked_why(LandUse::Residential, &ell, &roads), Some("sharp_corner"));
    assert!(lot_of(ell, &roads).landlocked);
    let shard = vec![v(0.0, h), v(40.0, h), v(0.0, h + 3.0)];
    assert!(landlocked_why(LandUse::Residential, &shard, &roads).is_some());
}

/// (F1) Backland with no way at any edge has no car access: its card
/// read `car_access: true` off the nearest street it hangs on.
#[test]
fn backland_has_no_car_access() {
    let (roads, h) = street();
    let back = vec![v(0.0, h + 40.0), v(20.0, h + 40.0), v(20.0, h + 70.0), v(0.0, h + 70.0)];
    let l = lot_of(back.clone(), &roads);
    assert!(l.landlocked);
    assert_eq!(landlocked_why(LandUse::Residential, &back, &roads), Some("no_frontage"));
    assert!(l.car_segment.is_none() && !l.car_access(), "{:?}", l.car_segment);
}

/// (F1, F8) A thin wedge beside a plot and a small piece of backland
/// behind it are folded into it; a plot of its own is left alone.
#[test]
fn scraps_are_folded_into_the_lot_beside_them() {
    let (roads, h) = street();
    let plot = vec![v(0.0, h), v(16.0, h), v(16.0, h + 24.0), v(0.0, h + 24.0)];
    let wedge = vec![v(16.0, h), v(20.0, h), v(16.0, h + 24.0)];
    let other = vec![v(40.0, h), v(56.0, h), v(56.0, h + 24.0), v(40.0, h + 24.0)];
    assert!(landlocked_why(LandUse::Residential, &wedge, &roads).is_some(), "the wedge is no lot alone");
    let out = join_parcels(&[plot.clone(), wedge, other], LandUse::Residential, &roads);
    assert_eq!(out.len(), 2, "{out:?}");
    let joined = out.iter().find(|(m, _)| m.contains(&0)).unwrap();
    assert_eq!(joined.0, vec![0, 1]);
    assert!(landlocked_why(LandUse::Residential, &joined.1, &roads).is_none(), "{:?}", joined.1);
    // Backland behind the plot, under 60% of a lot.
    let back = vec![v(0.0, h + 24.0), v(16.0, h + 24.0), v(16.0, h + 34.0), v(0.0, h + 34.0)];
    let out = join_parcels(&[plot, back], LandUse::Residential, &roads);
    assert_eq!(out.len(), 1, "{out:?}");
}



/// [r30-ringlots] (PT31-30) A band of land round a hole (the ground
/// between two ring roads with nothing crossing it) whose hole starts at
/// its leftmost corner: a cut there only grazes the hole. It is sliced
/// whole, not lost at the depth limit, and every slice is fronted.
#[test]
fn a_band_round_a_hole_is_sliced_whole() {
    let mut roads = RoadNetwork::default();
    let circle = |r: f32, n: usize| -> Vec<Vec2> { (0..=n).map(|k| Vec2::from_angle(std::f32::consts::PI + k as f32 / n as f32 * std::f32::consts::TAU) * r).collect() };
    roads.add_polyline(&circle(120.0, 48), 1, 1);
    roads.add_polyline(&circle(69.0, 32), 1, 1);
    let hw = roads.segment(roads.alive_segments().next().unwrap().0).corridor_half_width();
    let outer: Vec<Vec2> = circle(120.0 - hw, 96).into_iter().take(96).collect();
    // The hole's first corner is its leftmost point: (-77, 0).
    let hole: Vec<Vec2> = circle(69.0 + hw, 64).into_iter().take(64).collect();
    let band = Polygon::new(to_geo(&outer).exterior().clone(), vec![to_geo(&hole).exterior().clone()]);
    let want = area_f(&band);
    let mut rng = crate::rng_for(1, 5);
    let mut out = Vec::new();
    subdivide(band.clone(), PARCEL_USE, &roads, &mut rng, 0, &mut out);
    let got: f32 = out.iter().map(|p| polygon_area(p).abs()).sum();
    assert!(got > want * 0.97, "sliced {got:.0} of {want:.0} m2 in {} pieces", out.len());
    // The holed cut helper opens the hole whatever corner it starts at.
    let pieces = cut_through_hole(&band).expect("a cut through the middle of the hole");
    assert_eq!(holes(&pieces), 0);
    assert!((pieces.iter().map(area_f).sum::<f32>() - want).abs() < want * 0.02);
    // And a chunk sliced for parcels misses nothing either.
    let parcels = slice_chunk(band, &roads, &WaterMask::default(), None, CutRules::CURRENT);
    let got: f32 = parcels.iter().map(|p| p.area).sum();
    assert!(got > want * 0.97, "parcels {got:.0} of {want:.0} m2");
    assert!(parcels.iter().filter(|p| p.path_frontage).count() >= 30, "{} usable", parcels.iter().filter(|p| p.path_frontage).count());
}

/// [r30-ringlots] (PT31-30) The union of a set of outlines with a bow-tie
/// among them keeps all the ground: the bow-tie is untangled into its two
/// loops (`geo::unary_union` of such a set came out empty on Harvey's DC2).
#[test]
fn a_union_with_a_bow_tie_keeps_every_outline() {
    let sq = |x: f32, y: f32| vec![Vec2::new(x, y), Vec2::new(x + 20.0, y), Vec2::new(x + 20.0, y + 20.0), Vec2::new(x, y + 20.0)];
    let bow = vec![Vec2::new(40.0, 0.0), Vec2::new(60.0, 20.0), Vec2::new(60.0, 0.0), Vec2::new(40.0, 20.0)];
    assert!(crate::geom::self_intersects(&bow));
    let loops = untangle(&bow);
    assert_eq!(loops.len(), 2);
    assert!(loops.iter().all(|l| !crate::geom::self_intersects(l)));
    let polys = [sq(0.0, 0.0), sq(20.0, 0.0), bow, sq(80.0, 0.0)];
    let u = union_robust(polys.iter().map(|p| p.as_slice()));
    let a: f32 = u.0.iter().map(area_f).sum();
    assert!(a >= 1200.0 - 1.0 && a <= 1400.0 + 1.0, "{a:.0} m2");
    assert_eq!(untangle(&sq(0.0, 0.0)), vec![sq(0.0, 0.0)]);
}

/// [r30-ringlots] The LEGACY cut (a save from before saved parcels) keeps
/// the old cut of a piece with a hole (`LEGACY_HOLE_CUT`), so its parcels
/// are the ones its lots were made of; the switch is set only while a
/// LEGACY chunk is sliced.
#[test]
fn the_legacy_cut_keeps_the_old_hole_cut() {
    let mut roads = RoadNetwork::default();
    let circle = |r: f32, n: usize| -> Vec<Vec2> { (0..=n).map(|k| Vec2::from_angle(std::f32::consts::PI + k as f32 / n as f32 * std::f32::consts::TAU) * r).collect() };
    roads.add_polyline(&circle(120.0, 48), 1, 1);
    roads.add_polyline(&circle(69.0, 32), 1, 1);
    let hw = roads.segment(roads.alive_segments().next().unwrap().0).corridor_half_width();
    let outer: Vec<Vec2> = circle(120.0 - hw, 96).into_iter().take(96).collect();
    let hole: Vec<Vec2> = circle(69.0 + hw, 64).into_iter().take(64).collect();
    let band = Polygon::new(to_geo(&outer).exterior().clone(), vec![to_geo(&hole).exterior().clone()]);
    let want = area_f(&band);
    // The band as one piece whose hole starts at its leftmost corner: a cut
    // there only grazes the hole.
    let sliced = |legacy: bool| -> f32 {
        let was = LEGACY_HOLE_CUT.with(|l| l.replace(legacy));
        let mut out = Vec::new();
        subdivide(band.clone(), PARCEL_USE, &roads, &mut crate::rng_for(1, 5), 0, &mut out);
        LEGACY_HOLE_CUT.with(|l| l.set(was));
        out.iter().map(|p| polygon_area(p).abs()).sum()
    };
    let (legacy, current) = (sliced(true), sliced(false));
    assert!(current > want * 0.97, "current {current:.0} of {want:.0}");
    // (This band the old cut slices whole too: its first cut splits the
    // outer ring as well. The old cut is kept as it was, not re-proven.)
    assert!(legacy <= current + 1.0, "legacy {legacy:.0}, current {current:.0}");
    // A LEGACY slice of a chunk puts the switch back.
    let _ = slice_chunk(band, &roads, &WaterMask::default(), None, CutRules::LEGACY);
    assert!(!LEGACY_HOLE_CUT.with(|l| l.get()), "the switch is put back");
}
