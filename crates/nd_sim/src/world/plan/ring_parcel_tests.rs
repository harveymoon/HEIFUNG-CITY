//! [r30-ringlots] (PT31-30) Parcels along ring roads and in the bands
//! between nested rings, and the Zone tool's reason where there is none.

use super::*;

fn flat() -> World {
    World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() })
}

/// Fraction of points round a circle of radius `r` about `c` that lie on a
/// parcel, and the reasons given where none is.
fn coverage(w: &World, c: Vec2, r: f32) -> (f32, Vec<(Vec2, Option<&'static str>)>) {
    let n = 144;
    let mut hit = 0;
    let mut why = Vec::new();
    for k in 0..n {
        let p = c + Vec2::from_angle(k as f32 / n as f32 * std::f32::consts::TAU) * r;
        if w.parcels.at(p).is_some() {
            hit += 1;
        } else {
            why.push((p, w.no_parcel_why(p)));
        }
    }
    (hit as f32 / n as f32, why)
}

fn nested() -> World {
    let mut w = flat();
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(0.0, -400.0), Vec2::new(0.0, 400.0)], 1, 1);
    w.add_roundabout(Vec2::ZERO, 120.0, 2).unwrap();
    w.implement();
    w.add_roundabout(Vec2::ZERO, 69.0, 2).unwrap();
    w.implement();
    w.add_roundabout(Vec2::ZERO, 22.0, 2).unwrap();
    w.implement();
    w
}

/// The bands of `nested`: between the rings 22 and 69, and 69 and 120
/// (mid radius of each), and just outside the outer ring.
const BANDS: [f32; 3] = [45.0, 94.0, 140.0];

/// No point of a band reads as a scrap: where there is no parcel (the
/// radial roads) it is a road.
fn no_scrap_verdicts(w: &World, r: f32) {
    let (_, why) = coverage(w, Vec2::ZERO, r);
    for (p, y) in why {
        assert!(y.is_none_or(|y| !y.contains("too small")), "{y:?} at {p} (r {r})");
    }
}

/// Parcels whose centre lies between radii `r0` and `r1`.
fn in_band(w: &World, r0: f32, r1: f32) -> Vec<usize> {
    (0..w.parcels.len()).filter(|&i| (r0..r1).contains(&w.parcels.parcels[i].center.length())).collect()
}

#[test]
fn nested_rings_and_the_bands_between_them_are_parcelled() {
    let w = nested();
    assert_eq!(w.roads.rings.len(), 3);
    for r in BANDS {
        let (f, _) = coverage(&w, Vec2::ZERO, r);
        assert!(f > 0.9, "band at r {r}: {f:.2} covered");
        no_scrap_verdicts(&w, r);
    }
    // Between the outer and middle ring: wedges fronting the rings, the
    // depth meeting in the middle of the band, homes may go on them.
    let band = in_band(&w, 77.0, 112.0);
    let usable: Vec<&usize> = band.iter().filter(|&&i| w.parcels.parcels[i].accepts(LandUse::Residential) && w.parcels.parcels[i].path_frontage).collect();
    assert!(usable.len() >= 30, "{} usable parcels in the band", usable.len());
    let area: f32 = band.iter().map(|&i| w.parcels.parcels[i].area).sum();
    let ring_band = std::f32::consts::PI * (111.8f32.powi(2) - 77.2f32.powi(2));
    assert!(area > ring_band * 0.8, "{area:.0} of {ring_band:.0} m2 parcelled");
}

#[test]
fn a_single_ring_is_parcelled_inside_and_out() {
    let mut w = flat();
    w.add_road(&[Vec2::new(150.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_roundabout(Vec2::ZERO, 100.0, 2).unwrap();
    w.implement();
    w.add_road(&[Vec2::new(-90.0, 0.0), Vec2::new(-200.0, 0.0)], 1, 1);
    w.implement();
    assert_eq!(w.roads.rings.len(), 1);
    for r in [70.0, 120.0] {
        let (f, _) = coverage(&w, Vec2::ZERO, r);
        assert!(f > 0.9, "r {r}: {f:.2} covered");
        no_scrap_verdicts(&w, r);
    }
}

/// Takes the parcels of the band between the outer and middle ring north
/// of the radial road, as recuts before r30 left Harvey's band bare.
fn bare_band(w: &mut World) {
    let gone = |p: &Parcel| (78.0..111.0).contains(&p.center.length()) && p.center.y > 10.0;
    w.parcel_cut.raw.retain(|p| !gone(p));
    let left: Vec<Parcel> = w.parcels.parcels.iter().filter(|p| !gone(p)).cloned().collect();
    w.parcels = ParcelMap::new(left, w.parcels.version + 1);
    w.refresh_planned_zoning();
}

/// A band left bare (as Harvey's DC2 showed between its outer and middle
/// ring; made by hand here): the Zone tool no longer calls it a scrap but
/// says what the player can do, the debug text why it is bare, and a
/// junction's or a road's own ground gets no reason at all. The app keeps
/// the gaps in its own cache, which a new copy of the world (the screen's,
/// after every batch of ticks) still finds.
#[test]
fn a_band_left_bare_is_explained() {
    let mut w = nested();
    bare_band(&mut w);
    let spot = Vec2::new(-40.0, 85.0);
    assert!(w.parcels.at(spot).is_none());
    let why = w.no_parcel_why(spot).expect("a reason");
    assert!(!why.contains("too small"), "{why}");
    assert_eq!(why, crate::zoning::GAP_RECUT);
    assert!(w.no_parcel_debug(spot).is_some_and(|d| d.contains("recut")));
    let cache = crate::zoning::GapCache::default();
    assert_eq!(w.no_parcel_why_cached(spot, &cache), Some(why));
    assert_eq!(cache.len(), 1);
    let copy = w.clone();
    assert_eq!(copy.no_parcel_why_cached(spot, &cache), Some(why));
    assert_eq!(cache.len(), 1, "the copy's hover is a cache hit");
    no_scrap_verdicts(&w, 94.0);
    // Where the radial road meets the middle ring: a junction, no gap.
    for r in [69.0, 120.0] {
        let at = Vec2::new(0.0, r);
        assert!(w.no_parcel_why(at).is_none_or(|y| !y.contains("too small")), "{:?} at {at}", w.no_parcel_why(at));
    }
}

/// [r30-ringlots] (PT31-30) An older save with land a recut left bare gets
/// parcels there on its load (migration 17), and every parcel it had keeps
/// its key and outline.
#[test]
fn bare_land_is_parcelled_once_on_load() {
    let mut w = nested();
    bare_band(&mut w);
    let spot = Vec2::new(-40.0, 85.0);
    let had: Vec<(crate::zoning::ParcelKey, Vec<Vec2>)> = w.parcels.parcels.iter().map(|p| (p.key, p.polygon.clone())).collect();
    w.version = 16;
    let back = World::from_ron(&w.to_ron().unwrap()).expect("loads");
    assert!(back.load_report.as_ref().unwrap().migrations.contains(&"parcels on land a recut left bare"));
    assert!(back.parcels.at(spot).is_some(), "the bare band has parcels");
    let (f, _) = coverage(&back, Vec2::ZERO, 94.0);
    assert!(f > 0.9, "band {f:.2} covered");
    for (k, poly) in &had {
        let i = back.parcels.find(k).unwrap_or_else(|| panic!("parcel {k:?} kept"));
        assert_eq!(back.parcels.parcels[i].key, *k);
        assert_eq!(&back.parcels.parcels[i].polygon, poly);
    }
    // Saved again: no second fill.
    let again = World::from_ron(&back.to_ron().unwrap()).unwrap();
    assert_eq!(again.parcels.len(), back.parcels.len());
}

/// [r30-ringlots] (PT31-30) A recut that takes a parcel with a
/// self-crossing outline cuts its ground again: such an outline used to
/// make the union of all the ground the recut took come out empty, and the
/// land stayed bare (20,000 m2 for one dead-end street on DC2).
#[test]
fn a_recut_gives_back_the_ground_of_a_twisted_parcel() {
    let mut w = flat();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(-300.0, 120.0), Vec2::new(300.0, 120.0)], 1, 1);
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(-300.0, 120.0)], 1, 1);
    w.add_road(&[Vec2::new(300.0, 0.0), Vec2::new(300.0, 120.0)], 1, 1);
    w.implement();
    // Twist every parcel between the streets near x = 0 (two neighbouring
    // corners swapped: a bow-tie), as the cutter left some on Harvey's
    // saves (69 on DC2 day 63).
    let mut twisted = 0;
    let twist = |p: &mut Parcel| {
        if p.center.x.abs() < 60.0 && p.center.y > 0.0 && p.center.y < 120.0 && p.polygon.len() >= 4 {
            for i in 0..p.polygon.len() - 1 {
                let mut q = p.polygon.clone();
                q.swap(i, i + 1);
                if crate::geom::self_intersects(&q) {
                    p.polygon = q;
                    return true;
                }
            }
        }
        false
    };
    for p in w.parcel_cut.raw.iter_mut() {
        twisted += twist(p) as usize;
    }
    let raw = w.parcel_cut.raw.clone();
    w.parcels = ParcelMap::new(raw, w.parcels.version + 1);
    assert!(twisted >= 2, "{twisted} twisted");
    w.add_road(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, 60.0)], 1, 1);
    let (water, clip, shore) = w.cut_inputs();
    let lots: Vec<&[Vec2]> = w.lots.values().map(|l| l.polygon.as_slice()).collect();
    let covered: Vec<&[Vec2]> = w.parcels.parcels.iter().map(|p| p.polygon.as_slice()).chain(lots).collect();
    let bare: Vec<_> = crate::zoning::parcel_gaps(&w.roads, &water, clip, shore, &covered, Some((Vec2::new(-200.0, -60.0), Vec2::new(200.0, 180.0)))).into_iter().filter(|g| g.why == crate::zoning::GAP_RECUT).map(|g| (g.area, crate::geom::polygon_centroid(&g.outline))).collect();
    assert!(bare.is_empty(), "bare land after the recut: {bare:?}");
}
