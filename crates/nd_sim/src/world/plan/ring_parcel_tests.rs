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

/// A band a recut left bare (as Harvey's DC2 showed between its outer and
/// middle ring): the Zone tool no longer calls it a scrap, the next road
/// change near it parcels it, and a save from before the fix gets its
/// parcels on load without anything else changing.
#[test]
fn a_band_left_bare_is_explained_and_parcelled_again() {
    let mut w = nested();
    let bare = |w: &mut World| {
        let gone = |p: &Parcel| (78.0..111.0).contains(&p.center.length()) && p.center.y > 10.0;
        w.parcel_cut.raw.retain(|p| !gone(p));
        let left: Vec<Parcel> = w.parcels.parcels.iter().filter(|p| !gone(p)).cloned().collect();
        w.parcels = ParcelMap::new(left, w.parcels.version + 1);
        w.refresh_planned_zoning();
    };
    bare(&mut w);
    let spot = Vec2::new(-40.0, 85.0);
    assert!(w.parcels.at(spot).is_none());
    let why = w.no_parcel_why(spot).expect("a reason");
    assert!(!why.contains("too small"), "{why}");
    assert!(why.contains("missed"), "{why}");
    // A save from before the fix: the migration fills the band.
    let lots_before = w.lots.len();
    let mut old = w.clone();
    old.version = 13;
    let back = World::from_ron(&old.to_ron().unwrap()).expect("loads");
    assert!(back.load_report.as_ref().unwrap().migrations.contains(&"parcels on land a cut left bare"));
    let (f, _) = coverage(&back, Vec2::ZERO, 94.0);
    assert!(f > 0.9, "the band after the load: {f:.2}");
    assert!(back.parcels.at(spot).is_some());
    assert_eq!(back.lots.len(), lots_before, "no lot changed");
    // In play: a road change near it recuts it, and the bare land round
    // the change is filled (the rest waits for a change near it).
    let (bare_f, _) = coverage(&w, Vec2::ZERO, 94.0);
    let mut w2 = w.clone();
    w2.add_road(&[Vec2::new(0.0, 112.0), Vec2::new(0.0, 77.0)], 1, 1);
    w2.implement();
    let (f, _) = coverage(&w2, Vec2::ZERO, 94.0);
    assert!(f > bare_f + 0.15, "the band after a road change near it: {bare_f:.2} -> {f:.2}");
    assert!(w2.parcels.at(spot).is_some(), "the spot by the new road");
    no_scrap_verdicts(&w2, 94.0);
}
