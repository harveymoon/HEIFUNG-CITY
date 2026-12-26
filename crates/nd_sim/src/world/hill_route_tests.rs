//! [r19-hills] Roads up mountains: the route search (`World::hill_route`)
//! up a steep cone keeps every leg within the kind's grade and reaches the
//! top; it never runs over water; a short tunnel is offered through a
//! ridge between ends at about the same height.

use super::*;
use super::water::land_grade;
use crate::landscape::{LandscapeParams, LandscapePreset, BANK_HEIGHT};
use crate::roads::RoadKind;

fn hilly_world() -> World {
    let mut w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::Plains, 7), ..WorldConfig::test_town() });
    w.economy.treasury = 1e9;
    w
}

/// A world with as little water as the generator makes (no highway): the
/// cones and ridges are carved where the water is furthest.
fn dry_world() -> World {
    let land = LandscapeParams { water: 0.0, highway: false, ..LandscapeParams::preset(LandscapePreset::Plains, 7) };
    let mut w = World::new(WorldConfig { landscape: land, ..WorldConfig::test_town() });
    w.economy.treasury = 1e9;
    w
}

/// The spot furthest from any water (at least `clear` m), 200..1200 m out.
fn dry_spot(w: &World, clear: f32) -> Vec2 {
    let mut best = (f32::MIN, Vec2::ZERO);
    for yi in -30..=30 {
        for xi in -30..=30 {
            let p = Vec2::new(xi as f32 * 40.0, yi as f32 * 40.0);
            if p.x.abs().max(p.y.abs()) < 200.0 {
                continue;
            }
            let d = w.landscape.water_distance(p);
            if d > best.0 {
                best = (d, p);
            }
        }
    }
    assert!(best.0 >= clear, "no dry spot: the furthest from water is {} m", best.0);
    best.1
}

/// The land round `at` replaced by a flat plain at 20 m with a cone
/// `height` m tall rising at `slope` to a round summit 20 m across at `at`
/// (a sharp point has no last stretch within any grade).
fn cone(w: &mut World, at: Vec2, height: f32, slope: f32) {
    w.landscape.reshape_for_test(move |p, h| {
        let d = p - at;
        if d.x.abs() > 900.0 || d.y.abs() > 900.0 {
            return h;
        }
        20.0 + (height - slope * (d.length() - 10.0).max(0.0)).max(0.0)
    });
}

fn natural(w: &World, p: Vec2) -> f32 {
    w.landscape.height(p).max(BANK_HEIGHT)
}

/// A way up a steep cone for a local street (48 m tall, 40% flanks) and
/// an avenue (24 m, 22%) to the top, and a highway (16 m, 15%) to a spot
/// on its flank 60 m from the top (a highway's wide curves cannot wind
/// round a summit), each twice its grade or steeper: every leg within the
/// kind's grade on the land as it lies (its steepest 20 m), from the foot
/// to the very top. (The cones fit the driest spot of the test map.)
#[test]
fn a_route_up_a_steep_cone_keeps_each_leg_within_grade_and_reaches_the_top() {
    for (kind, f, b, height, slope, off) in [(RoadKind::Street, 1u8, 1u8, 48.0f32, 0.4f32, 0.0f32), (RoadKind::Street, 2, 2, 24.0, 0.22, 0.0), (RoadKind::Street, 3, 0, 16.0, 0.15, 60.0)] {
        let mut w = dry_world();
        let at = dry_spot(&w, 150.0);
        cone(&mut w, at, height, slope);
        let foot = at + Vec2::new(height / slope + 18.0, 0.0);
        let top = at - Vec2::new(off, 0.0);
        let at = top;
        let grade = land_grade(crate::roads::WaySpec::new(kind, f, b, None));
        // The straight leg is far too steep: warned, and a route offered.
        assert!(w.leg_needs_route(foot, at, crate::roads::WaySpec::new(kind, f, b, None)));
        let t0 = std::time::Instant::now();
        let r = w.hill_route(foot, at, crate::roads::WaySpec::new(kind, f, b, None)).expect("a route is needed").unwrap_or_else(|e| panic!("{kind:?} {f}+{b}: no route: {e}"));
        let ms = t0.elapsed().as_millis();
        assert_eq!(r.points[0], foot);
        assert_eq!(*r.points.last().unwrap(), at, "it reaches the top");
        // [r22-hills] A hairpin's short bend is judged at the grade the
        // network eases it to on its bench (`benched_climb`).
        let eased = w.eased_profile(&r.points, &r.levels, crate::roads::WaySpec::new(kind, f, b, None));
        for (i, leg) in r.points.windows(2).enumerate() {
            let g = w.benched_climb(&r.points, eased.as_deref(), i, crate::roads::WaySpec::new(kind, f, b, None)).unwrap_or_else(|| w.land_climb(leg[0], leg[1]));
            assert!(g <= grade + super::hill_route::LEG_TOLERANCE, "{f}+{b}: a leg climbs {:.1}% (at most {:.0}%)", g * 100.0, grade * 100.0);
        }
        assert!(r.steepest <= grade + super::hill_route::LEG_TOLERANCE);
        assert!((r.rise - (natural(&w, at) - natural(&w, foot))).abs() < 0.5, "rise {}", r.rise);
        // (Its top in the open may be cut into the hill, and its foot is on the land.)
        let climbs = r.rise - super::water::BENCH_EARTHWORK;
        assert!(r.length >= climbs / grade * 0.95, "{f}+{b}: {:.0} m is long enough to climb {climbs:.0} m at {:.0}%", r.length, grade * 100.0);
        // The warning the Road tool shows for the route: no leg steeper
        // than the kind takes.
        let warn = w.road_grade_warnings(&r.points, &[], crate::roads::WaySpec::new(kind, f, b, None));
        assert!(!warn.iter().any(|m| m.contains("steeper than")), "{f}+{b}: {warn:?}");
        assert!(w.road_refusal(&r.points, &[], crate::roads::WaySpec::new(kind, f, b, None)).is_none(), "{f}+{b}: the route is not refused");
        eprintln!("{kind:?} {f}+{b}: {} ({} points, {ms} ms)", r.summary(), r.points.len());
    }
}

/// [r22-hills] Harvey's hills (2026-11-29: "cant get topology aware
/// streets to work on a hill at all"): flanks of 40-150%, far steeper than
/// 1.5 times the grade, where no hairpin held on the land as it lies and
/// no way up was found for any street. Now the bends sit on benches (cut
/// and fill within `BENCH_EARTHWORK`): a local street winds up a cone of
/// 100% flanks and an avenue (the Street preset, two lanes each way) up
/// one of 40%, every leg within the grade the network eases it to, and not
/// refused.
#[test]
fn a_route_winds_up_flanks_far_steeper_than_the_grade_on_benches() {
    for (kind, f, b, height, slope) in [(RoadKind::Street, 1u8, 1u8, 50.0f32, 1.0f32), (RoadKind::Street, 2, 2, 24.0, 0.4)] {
        let mut w = dry_world();
        let at = dry_spot(&w, 150.0);
        cone(&mut w, at, height, slope);
        let foot = at + Vec2::new(height / slope + 25.0, 0.0);
        let grade = land_grade(crate::roads::WaySpec::new(kind, f, b, None));
        let r = w.hill_route(foot, at, crate::roads::WaySpec::new(kind, f, b, None)).expect("a route is needed").unwrap_or_else(|e| panic!("{f}+{b} on {:.0}%: no route: {e}", slope * 100.0));
        assert_eq!(*r.points.last().unwrap(), at, "it reaches the top");
        assert!(r.steepest <= grade + super::hill_route::LEG_TOLERANCE, "{f}+{b}: {}", r.summary());
        let z = w.eased_profile(&r.points, &r.levels, crate::roads::WaySpec::new(kind, f, b, None)).expect("the network can ease it within its bench");
        for i in 0..r.points.len() - 1 {
            let g = (z[i + 1] - z[i]).abs() / r.points[i].distance(r.points[i + 1]);
            assert!(g <= grade + super::hill_route::LEG_TOLERANCE, "{f}+{b}: leg {i} eased to {:.0}%", g * 100.0);
        }
        let warn = w.road_grade_warnings(&r.points, &r.levels, crate::roads::WaySpec::new(kind, f, b, None));
        assert!(!warn.iter().any(|m| m.contains("steeper than")), "{f}+{b}: {warn:?}");
        assert!(w.road_refusal(&r.points, &r.levels, crate::roads::WaySpec::new(kind, f, b, None)).is_none(), "{f}+{b}: the route is not refused");
        eprintln!("{f}+{b} on {:.0}%: {}", slope * 100.0, r.summary());
    }
}

/// [r46-bends] (Harvey 2026-12-26: "it should prevent streets from making these super
/// sharp turns".) From every side of a hill and aslant up a long slope, whatever way up is
/// found is one the road can drive: no turn on a point, no curve tighter than it can take,
/// clear of itself, and not refused.
#[test]
fn no_way_up_turns_more_sharply_than_the_road_can() {
    use crate::roads::{drivable, turn, WaySpec, KINK};
    let mut w = dry_world();
    let at = dry_spot(&w, 150.0);
    for (lanes, height, slope, least) in [(1u8, 40.0f32, 0.5f32, 10), (1, 40.0, 0.8, 9), (2, 24.0, 0.35, 9)] {
        let spec = WaySpec::new(RoadKind::Street, lanes, lanes, None);
        let mut found = 0;
        for case in 0..10 {
            let (from, to) = if case < 6 {
                let side = Vec2::from_angle(case as f32 * std::f32::consts::TAU / 6.0);
                cone(&mut w, at, height, slope);
                (at + side * (height / slope + 25.0), at)
            } else {
                // A long even slope, up along x.
                w.landscape.reshape_for_test(move |p, h| if (p - at).abs().max_element() > 900.0 { h } else { 20.0 + ((p.x - at.x) * slope).clamp(0.0, height) });
                let run = height / slope;
                (at - Vec2::new(25.0, 0.0), at + Vec2::new(run + 25.0, (case as f32 - 7.5) * run))
            };
            let what = format!("{lanes}+{lanes}, {height} m at {:.0}%, case {case}", slope * 100.0);
            let r = match w.hill_route(from, to, spec) {
                None => continue,
                Some(Err(why)) => {
                    assert!(why.contains("no way up fits"), "{what}: {why}");
                    continue;
                }
                Some(Ok(r)) => r,
            };
            found += 1;
            let sharpest = r.points.windows(3).map(|p| turn(p[1] - p[0], p[2] - p[1]).abs()).fold(0.0, f32::max);
            assert!(sharpest <= KINK && drivable(&r.points, &r.levels, spec), "{what}: turns by {sharpest} on a point: {:?}", r.points);
            assert_eq!((r.points[0], r.points[r.points.len() - 1]), (from, to), "{what}");
            assert!(w.road_refusal(&r.points, &r.levels, spec).is_none(), "{what}: refused");
            let warned = w.road_grade_warnings(&r.points, &r.levels, spec);
            assert!(!warned.iter().any(|m| m.contains("steeper than") || m.contains("turns")), "{what}: {warned:?}");
        }
        assert!(found >= least, "{lanes}+{lanes}, {height} m at {:.0}%: only {found} of 10 ways up found", slope * 100.0);
    }
}

/// Along the contour, or for a path (which takes 60%), no route is needed.
#[test]
fn no_route_is_offered_where_the_straight_leg_will_do() {
    let mut w = dry_world();
    let at = dry_spot(&w, 150.0);
    cone(&mut w, at, 24.0, 0.2);
    let foot = at + Vec2::new(110.0, 0.0);
    assert!(w.hill_route(foot, at, crate::roads::WaySpec::new(RoadKind::Street, 1, 1, None)).is_none(), "20% is fine for a local street");
    assert!(w.hill_route(foot, at, crate::roads::WaySpec::new(RoadKind::Path, 0, 0, None)).is_none());
    assert!(w.hill_route(foot, at, crate::roads::WaySpec::new(RoadKind::Street, 2, 2, None)).is_some(), "but not for an avenue");
}

/// A route never runs over water: from the far side of the water, it goes
/// round it on land, or none is offered (with the reason).
#[test]
fn no_route_runs_over_water() {
    let mut w = hilly_world();
    // A spot on land 40-90 m from the water, with the water between it
    // and a point 300 m off on land.
    let mut case = None;
    'scan: for yi in -18..=18 {
        for xi in -18..=18 {
            let c = Vec2::new(xi as f32 * 40.0, yi as f32 * 40.0);
            let dc = w.landscape.water_distance(c);
            if !(40.0..90.0).contains(&dc) {
                continue;
            }
            for k in 0..16 {
                let ang = k as f32 * std::f32::consts::TAU / 16.0;
                let a = c + Vec2::new(ang.cos(), ang.sin()) * 300.0;
                if w.landscape.water_distance(a) < 30.0 {
                    continue;
                }
                let crosses = (1..60).any(|s| w.landscape.is_water(a.lerp(c, s as f32 / 60.0)));
                if crosses {
                    case = Some((c, a));
                    break 'scan;
                }
            }
        }
    }
    let (c, a) = case.expect("a spot across the water");
    // Make the far spot the top of a hill too steep to drive straight up.
    cone(&mut w, c, 60.0, 0.5);
    match w.hill_route(a, c, crate::roads::WaySpec::new(RoadKind::Street, 2, 2, None)) {
        Some(Ok(r)) => {
            for leg in r.points.windows(2) {
                let n = (leg[0].distance(leg[1]) / 2.0).ceil() as usize;
                for s in 0..=n {
                    let p = leg[0].lerp(leg[1], s as f32 / n.max(1) as f32);
                    assert!(!w.landscape.is_water(p), "the route runs over the water at {p:?}");
                }
            }
        }
        Some(Err(why)) => assert!(why.contains("no way up fits") && why.contains("11%"), "{why}"),
        None => panic!("the straight leg crosses water and climbs too steeply: a route or a reason is due"),
    }
}

/// A ridge between two ends at the same height: a tunnel is offered, its
/// bore straight and within a structure's grade, its portals at grade.
#[test]
fn a_tunnel_is_offered_through_a_ridge() {
    let mut w = dry_world();
    let at = dry_spot(&w, 150.0);
    w.landscape.reshape_for_test(move |p, h| {
        let d = p - at;
        if d.x.abs() > 900.0 || d.y.abs() > 900.0 {
            return h;
        }
        // A ridge 40 m tall along y, flanks of 80%.
        20.0 + (40.0 - 0.8 * d.x.abs()).max(0.0)
    });
    let (a, b) = (at - Vec2::new(110.0, 0.0), at + Vec2::new(110.0, 0.0));
    let (pts, levels) = w.hill_tunnel(a, b, crate::roads::WaySpec::new(RoadKind::Street, 2, 2, None)).expect("a tunnel through the ridge");
    assert_eq!(pts.len(), 4);
    assert_eq!((pts[0], pts[3]), (a, b));
    assert_eq!((levels[0], levels[3]), (0.0, 0.0));
    assert!(levels[1] <= crate::roads::TUNNEL_DEPTH + 0.01 && levels[2] <= crate::roads::TUNNEL_DEPTH + 0.01, "{levels:?}");
    assert!(w.steep_legs(&pts, &levels, RoadKind::Street).is_empty());
    // No tunnel from the foot to a summit: the ends are too far apart in height.
    let mut w2 = dry_world();
    let at2 = dry_spot(&w2, 150.0);
    cone(&mut w2, at2, 80.0, 0.6);
    assert!(w2.hill_tunnel(at2 + Vec2::new(145.0, 0.0), at2, crate::roads::WaySpec::new(RoadKind::Street, 1, 1, None)).is_none());
    // And none where the straight leg will do (along the ridge's foot).
    assert!(w.hill_tunnel(a, a + Vec2::new(0.0, 100.0), crate::roads::WaySpec::new(RoadKind::Street, 1, 1, None)).is_none());
    let _ = natural(&w, a);
}
