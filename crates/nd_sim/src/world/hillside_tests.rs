//! [r4-hillside] Building on mountains like Hong Kong or San Francisco:
//! paths and streets lie on the hillside in a narrow bench held by walls,
//! town streets climb steeper than avenues and highways (and the tool says
//! when the land is steeper still, offering a zig-zag), cars slow on the
//! climb, terraces on a steep hillside are walled rather than graded, and
//! the Zone tool says how steep the ground is and what that allows.

use super::*;
use crate::landscape::{earthwork_hold, held_band, Hold, LandscapeParams, LandscapePreset, BANK_HEIGHT};
use crate::roads::RoadKind;
use super::water::{land_grade, AVENUE_GRADE, LOCAL_STREET_GRADE, PATH_GRADE, STREET_GRADE};

pub(super) fn hilly_world() -> World {
    let mut w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::Plains, 7), ..WorldConfig::test_town() });
    w.economy.treasury = 1e9;
    w
}

/// A dry spot well clear of the water, 200..700 m out.
pub(super) fn dry_spot(w: &World) -> Vec2 {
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
pub(super) fn plane(w: &mut World, at: Vec2, slope: f32) {
    w.landscape.reshape_for_test(move |p, h| {
        let d = p - at;
        if d.x.abs() > 400.0 || d.y.abs() > 400.0 {
            return h;
        }
        60.0 + slope * d.y.clamp(-350.0, 350.0)
    });
}

/// The pieces laid along the line `a`-`b` (the map's highway and trunk
/// line left out).
fn laid(w: &World, a: Vec2, b: Vec2) -> Vec<SegmentId> {
    w.roads.alive_segments().filter(|(id, _)| {
        let (p, q) = w.roads.segment_points(*id);
        let m = p.lerp(q, 0.5);
        crate::geom::project_on_segment(m, a, b).1.distance(m) < 1.0
    }).map(|(id, _)| id).collect()
}

fn natural(w: &World, p: Vec2) -> f32 {
    w.landscape.height(p).max(BANK_HEIGHT)
}

/// Harvey's flag (claude_flags line 135): a path across a mountainside cut
/// the hill up round it. Graded with 1-in-2.5 slopes, a bench on ground
/// steeper than that never met the land again. Now it is held: the path's
/// band at its height, the land just beyond it untouched.
#[test]
fn a_path_across_a_steep_hillside_lies_in_a_narrow_bench() {
    for (kind, lanes, slope) in [(RoadKind::Path, 0u8, 0.6f32), (RoadKind::Path, 0, 0.3), (RoadKind::Street, 1, 0.45)] {
        let mut w = hilly_world();
        let at = dry_spot(&w);
        plane(&mut w, at, slope);
        let pts = [at - Vec2::new(100.0, 0.0), at + Vec2::new(100.0, 0.0)];
        if kind == RoadKind::Path {
            w.add_path(&pts);
        } else {
            w.add_road(&pts, lanes, lanes);
        }
        let mut checked = 0;
        for sid in laid(&w, pts[0], pts[1]) {
            let seg = w.roads.segment(sid);
            assert_eq!(earthwork_hold(&w.landscape, &w.roads, &w.road_z, &w.road_inner, sid), Some(Hold::Bench), "{kind:?} on {slope}: held in a bench");
            let (a, b) = w.roads.segment_points(sid);
            let mid = a.lerp(b, 0.5);
            let z = w.road_height(sid, 0.5);
            assert!((z - natural(&w, mid)).abs() < 0.5, "{kind:?} on {slope}: on the land ({z} vs {})", natural(&w, mid));
            let (_, back) = held_band(seg, Hold::Bench);
            for s in [-1.0f32, 1.0] {
                let beyond = mid + Vec2::Y * s * (back + 6.0);
                let moved = (w.ground_height(beyond) - natural(&w, beyond)).abs();
                assert!(moved < 0.6, "{kind:?} on {slope}: the hill moved {moved:.1} m {} m off the way", back + 6.0);
                checked += 1;
            }
        }
        assert!(checked > 0);
    }
}

/// [r4-hillside] Town streets follow the land: a local street to 25%, an
/// avenue to 11%; highways and rail as before; a ramp off a deck keeps 7%.
#[test]
fn local_streets_climb_steeper_than_avenues_and_highways() {
    assert_eq!(land_grade(crate::roads::WaySpec::new(RoadKind::Street, 1, 1, None)), LOCAL_STREET_GRADE);
    assert_eq!(land_grade(crate::roads::WaySpec::new(RoadKind::Street, 2, 2, None)), AVENUE_GRADE);
    assert_eq!(land_grade(crate::roads::WaySpec::new(RoadKind::Street, 3, 0, None)), STREET_GRADE);
    assert_eq!(land_grade(crate::roads::WaySpec::new(RoadKind::Path, 0, 0, None)), PATH_GRADE);
    for (lanes, follows) in [(1u8, true), (2, false)] {
        let mut w = hilly_world();
        let at = dry_spot(&w);
        plane(&mut w, at, 0.2);
        // Straight up the fall line, 300 m: 60 m of climb.
        let (a0, b0) = (at - Vec2::new(0.0, 150.0), at + Vec2::new(0.0, 150.0));
        w.add_road(&[a0, b0], lanes, lanes);
        let mut worst = 0.0f32;
        let mut steepest = 0.0f32;
        let segs = laid(&w, a0, b0);
        assert!(!segs.is_empty());
        for sid in segs {
            let (a, b) = w.roads.segment_points(sid);
            let len = a.distance(b);
            let mut prev = w.road_height(sid, 0.0);
            for k in 1..=30 {
                let t = k as f32 / 30.0;
                let z = w.road_height(sid, t);
                steepest = steepest.max((z - prev).abs() / (len / 30.0));
                prev = z;
                worst = worst.max((z - natural(&w, a.lerp(b, t))).abs());
            }
        }
        let limit = land_grade(crate::roads::WaySpec::new(RoadKind::Street, lanes, lanes, None));
        if follows {
            assert!(steepest <= limit + 0.01, "{lanes}+{lanes}: climbs {steepest} past its {limit}");
            assert!(worst < 0.5, "a local street lies on a 20% hill ({worst:.1} m off it)");
        } else {
            // [r14-cliffs] Eased onto cuttings and fills up to the cap
            // (`STREET_EARTHWORK_MAX`), steeper than its grade past it.
            assert!(worst > 2.0, "an avenue is eased onto cuttings and fills on a 20% hill ({worst:.1} m)");
            assert!(worst <= super::water::STREET_EARTHWORK_MAX + 0.6, "but no deeper than the cap ({worst:.1} m)");
        }
    }
}

/// [r4-hillside] The Road tool says when the land is steeper than the
/// kind takes, and offers a zig-zag whose legs each climb within it.
#[test]
fn the_tool_warns_past_each_kinds_limit_and_offers_a_switchback() {
    let mut w = hilly_world();
    let at = dry_spot(&w);
    plane(&mut w, at, 0.35);
    let (a, b) = (at - Vec2::new(0.0, 60.0), at + Vec2::new(0.0, 60.0));
    let warn = w.road_grade_warnings(&[a, b], &[], crate::roads::WaySpec::new(RoadKind::Street, 1, 1, None));
    assert!(warn.iter().any(|m| m.contains("steeper than a local street takes (25% at most)") && m.contains("zig-zag up the slope")), "{warn:?}");
    let avenue = w.road_grade_warnings(&[a, b], &[], crate::roads::WaySpec::new(RoadKind::Street, 2, 2, None));
    assert!(avenue.iter().any(|m| m.contains("steeper than an avenue takes (11% at most)")), "{avenue:?}");
    // A path climbs it in flights of steps: no warning.
    let path = w.road_grade_warnings(&[a, b], &[], crate::roads::WaySpec::new(RoadKind::Path, 0, 0, None));
    assert!(!path.iter().any(|m| m.contains("steeper than")), "{path:?}");
    // Along the contour a street is fine.
    let along = w.road_grade_warnings(&[at - Vec2::new(60.0, 0.0), at + Vec2::new(60.0, 0.0)], &[], crate::roads::WaySpec::new(RoadKind::Street, 1, 1, None));
    assert!(!along.iter().any(|m| m.contains("steeper than")), "{along:?}");
    let z = w.hill_route(a, b, crate::roads::WaySpec::new(RoadKind::Street, 1, 1, None)).expect("a way up is needed").expect("a zig-zag is offered").points;
    assert!(z.len() >= 3 && z[0] == a && z[z.len() - 1] == b, "{z:?}");
    // [r22-hills] At the heights the network eases it to (a hairpin's bend
    // on a bench a few metres off the 35% slope).
    let eased = w.eased_profile(&z, &[], crate::roads::WaySpec::new(RoadKind::Street, 1, 1, None)).expect("it fits within its benches");
    for (i, leg) in z.windows(2).enumerate() {
        let g = (eased[i + 1] - eased[i]).abs() / leg[0].distance(leg[1]);
        assert!(g <= LOCAL_STREET_GRADE + 0.01, "a leg climbs {g}");
    }
    assert!(w.hill_route(at - Vec2::new(60.0, 0.0), at + Vec2::new(60.0, 0.0), crate::roads::WaySpec::new(RoadKind::Street, 1, 1, None)).is_none(), "none needed along the contour");
    assert!(w.hill_route(a, b, crate::roads::WaySpec::new(RoadKind::Path, 0, 0, None)).is_none(), "a path takes 35% as it is");
}

/// [r4-hillside] Cars slow on a climb, buses and lorries more, and brake
/// down a steep descent; the lanes of a street up a hill know their climb.
#[test]
fn vehicles_slow_on_steep_streets() {
    use crate::traffic::{climb_factor, LaneKind};
    assert_eq!(climb_factor(0.02, false), 1.0);
    assert!(climb_factor(0.25, false) < 0.65 && climb_factor(0.25, false) > 0.5);
    assert!(climb_factor(0.25, true) < climb_factor(0.25, false));
    assert!(climb_factor(-0.25, false) < 1.0 && climb_factor(-0.25, false) >= 0.65);
    let mut w = hilly_world();
    let at = dry_spot(&w);
    plane(&mut w, at, 0.2);
    let (a0, b0) = (at - Vec2::new(0.0, 150.0), at + Vec2::new(0.0, 150.0));
    w.add_road(&[a0, b0], 1, 1);
    let mine = laid(&w, a0, b0);
    let (mut up, mut down) = (0, 0);
    for lane in &w.traffic.net.lanes {
        let LaneKind::Road { segment, .. } = lane.kind else { continue };
        if !mine.contains(&segment) {
            continue;
        }
        let north = lane.points[lane.points.len() - 1].y > lane.points[0].y;
        if north {
            assert!(lane.climb > 0.15, "uphill lane climbs {}", lane.climb);
            up += 1;
        } else {
            assert!(lane.climb < -0.15, "downhill lane {}", lane.climb);
            down += 1;
        }
    }
    assert!(up > 0 && down > 0);
}

/// [r4-hillside] Lots on a steep hillside are walled terraces: their
/// ground held at the pad, walls where it parts from the land, and the
/// hillside beyond them left as it was (graded, a terrace buried the lots
/// below it); a terrace higher than a wall's cap over the drop stands
/// on a bank below its wall.
#[test]
fn terraces_on_a_steep_hillside_are_walled_not_graded() {
    let mut w = hilly_world();
    let at = dry_spot(&w);
    plane(&mut w, at, 0.5);
    w.add_road(&[at - Vec2::new(120.0, 0.0), at + Vec2::new(120.0, 0.0)], 1, 1);
    let ids: Vec<usize> = w.parcels.in_circle(at, 70.0).into_iter().filter(|&i| w.parcels.parcels[i].street_frontage && w.parcel_refusal(i, Some(LandUse::Residential)).is_none()).collect();
    assert!(ids.len() >= 4, "parcels to zone ({})", ids.len());
    w.paint_parcels(&ids, Some(LandUse::Residential), None);
    w.implement();
    let terraced: Vec<LotId> = w.lots.iter().filter(|(id, l)| crate::landscape::walled_terrace(&w.landscape, l, w.ground.pads[id])).map(|(id, _)| id).collect();
    assert!(terraced.len() >= 2, "walled terraces ({})", terraced.len());
    let walls: Vec<_> = w.ground.retaining.iter().filter(|r| terraced.contains(&r.lot)).collect();
    assert!(walls.iter().any(|r| !r.holds_back && r.top - r.foot_a.max(r.foot_b) > 1.0), "a podium wall over the drop");
    assert!(walls.iter().any(|r| r.holds_back), "a wall holding the hill back");
    for id in &terraced {
        let l = &w.lots[*id];
        // [r5-hillside] (its back pad behind a step)
        let pad = w.ground.pad_near(*id, l.center).unwrap();
        assert!((w.ground_height(l.center) - pad).abs() < 0.3, "the lot's ground is its pad");
        // [r45-homes] And the hill it is walled into is known there still.
        let hill = w.ground.hill_at_terrace(&w.landscape, l.center).filter(|h| h.0 == *id).expect("a walled terrace");
        assert!((hill.1 - natural(&w, l.center).clamp(pad - crate::landscape::BENCH_WALL_MAX, pad + crate::landscape::BENCH_WALL_MAX)).abs() < 0.01, "the hill at {} is {}", l.center, hill.1);
        // The hillside 10 m past the lot's back edge (away from the street)
        // is the land, unless another lot or way is there.
        let back = l.center + (l.center - w.roads.nearest_where(l.center, |s| s.is_street()).unwrap().2).normalize_or_zero() * 10.0;
        // Past the lot's held margin and one cell of the raster.
        let dir = (back - l.center).normalize_or_zero();
        let reach = l.polygon.iter().map(|c| (*c - l.center).dot(dir)).fold(0.0f32, f32::max);
        let p = l.center + dir * (reach + 2.0 + crate::landscape::GROUND_CELL * 1.5);
        if w.lots.values().any(|o| o.contains(p)) || w.roads.segments_near(p, 12.0).len() > 0 {
            continue;
        }
        // Left as the land, unless the hill there stands so far over the
        // pad that it is cut back above the wall's cap (a rock face).
        // (any terrace's within reach: each holds its walls to the cap).
        let pad = w.ground.pad_near(*id, p).unwrap();
        let rock = terraced
            .iter()
            .map(|o| (crate::geom::distance_to_outline(p, &w.lots[*o].polygon), w.ground.pad_near(*o, p).unwrap()))
            .filter(|(edge, _)| *edge <= 2.0 + crate::landscape::BENCH_CAP_REACH)
            .map(|(edge, pad)| pad + crate::landscape::BENCH_WALL_MAX + (edge - 2.0).max(0.0) * crate::landscape::BENCH_ROCK_SLOPE)
            .fold(f32::INFINITY, f32::min);
        // And the bank under a podium higher than the cap.
        let bank = terraced
            .iter()
            .map(|o| (crate::geom::distance_to_outline(p, &w.lots[*o].polygon), w.ground.pad_near(*o, p).unwrap()))
            .filter(|(edge, _)| *edge <= 2.0 + crate::landscape::BENCH_CAP_REACH)
            .map(|(edge, pad)| pad - crate::landscape::BENCH_WALL_MAX - (edge - 2.0).max(0.0) * crate::landscape::BENCH_FILL_SLOPE)
            .fold(f32::NEG_INFINITY, f32::max);
        let want = natural(&w, p).min(rock).max(bank);
        let moved = (w.ground_height(p) - want).abs();
        // (A metre and a half: the grading rounds the bank's toe.)
        assert!(moved < 1.5, "the hillside behind a terrace moved {moved:.1} m from the land (or its rock face): ground {:.1} natural {:.1} rock {rock:.1} pad {pad:.1} at {p} lot {}", w.ground_height(p), natural(&w, p), l.center);
    }
}

/// [r4-hillside] The Zone tool says how steep a hillside is and what it
/// allows, with the numbers.
#[test]
fn zoning_says_how_steep_a_hillside_is_and_what_is_allowed() {
    let mut w = hilly_world();
    let at = dry_spot(&w);
    plane(&mut w, at, 1.1);
    w.add_road(&[at - Vec2::new(120.0, 0.0), at + Vec2::new(120.0, 0.0)], 1, 1);
    let ids: Vec<usize> = w.parcels.in_circle(at, 70.0).into_iter().filter(|&i| w.parcels.parcels[i].street_frontage).collect();
    assert!(!ids.is_empty());
    let mut said = 0;
    for &i in &ids {
        let Some(note) = w.parcel_ground_note(i) else { continue };
        assert!(note.contains('%'), "{note}");
        if w.parcels.parcels[i].hillside {
            assert!(note.contains("70%") && note.contains("180%"), "the limits: {note}");
        }
        said += 1;
    }
    assert!(said * 2 >= ids.len(), "most steep parcels say why ({said}/{})", ids.len());
    // Level ground says nothing.
    let mut flat = hilly_world();
    let at = dry_spot(&flat);
    plane(&mut flat, at, 0.0);
    flat.add_road(&[at - Vec2::new(120.0, 0.0), at + Vec2::new(120.0, 0.0)], 1, 1);
    for i in flat.parcels.in_circle(at, 70.0) {
        assert!(flat.parcel_ground_note(i).is_none());
    }
}

/// [r4-hillside] A bench's retaining walls stand at most `BENCH_WALL_MAX`
/// high: a street eased into a hillside much steeper than it may climb (a
/// 60% slope straight up) cuts deep, and past the cap the hill is cut back
/// as a rock face rather than held by a sheer wall 20 m and more high.
#[test]
fn bench_walls_are_never_taller_than_the_cap() {
    use crate::landscape::{BENCH_ROCK_SLOPE, BENCH_WALL_MAX};
    let mut w = hilly_world();
    let at = dry_spot(&w);
    plane(&mut w, at, 0.6);
    let (a, b) = (at - Vec2::new(0.0, 160.0), at + Vec2::new(0.0, 160.0));
    w.add_road(&[a, b], 1, 1);
    let mut deepest = 0.0f32;
    for sid in laid(&w, a, b) {
        let seg = w.roads.segment(sid);
        let (p, q) = w.roads.segment_points(sid);
        // [r14-cliffs] A street straight up the hill now lies on it (past
        // its grade) wherever it can; a piece that needs no bench must lie
        // within the earthwork cap of the land.
        match earthwork_hold(&w.landscape, &w.roads, &w.road_z, &w.road_inner, sid) {
            Some(Hold::Bench) => {}
            None => {
                for k in 1..10 {
                    let t = k as f32 / 10.0;
                    let off = (w.road_height(sid, t) - natural(&w, p.lerp(q, t))).abs();
                    assert!(off <= super::water::STREET_EARTHWORK_MAX + 0.6, "unbenched piece {off:.1} m off the land");
                }
                continue;
            }
            other => panic!("a town street held as {other:?}"),
        }
        let (_, back) = held_band(seg, Hold::Bench);
        for k in 1..10 {
            let t = k as f32 / 10.0;
            let c = p.lerp(q, t);
            let z = w.road_height(sid, t);
            deepest = deepest.max(natural(&w, c) - z);
            for s in [-1.0f32, 1.0] {
                for out in [1.0f32, 6.0, 12.0] {
                    let x = c + Vec2::X * s * (back + out);
                    let cap = z + BENCH_WALL_MAX + out * BENCH_ROCK_SLOPE + 1.0;
                    assert!(w.ground_height(x) <= cap, "ground {:.1} m over the way {out} m past its wall (cap {:.1})", w.ground_height(x) - z, cap - z);
                }
            }
        }
    }
    // [r14-cliffs] A town street is cut at most `STREET_EARTHWORK_MAX`
    // into the hill now (it used to be eased 20 m and more into it), so the
    // rock face past the cap is left for the hill rising across the way.
    assert!(deepest <= super::water::STREET_EARTHWORK_MAX + 0.6, "cut {deepest:.1} m");
}

/// [r4-hillside] No terrace wall is taller than a bench's cap either.
#[test]
fn terrace_walls_are_never_taller_than_the_cap() {
    let mut w = hilly_world();
    let at = dry_spot(&w);
    plane(&mut w, at, 1.1);
    w.add_road(&[at - Vec2::new(120.0, 0.0), at + Vec2::new(120.0, 0.0)], 1, 1);
    let ids: Vec<usize> = w.parcels.in_circle(at, 70.0).into_iter().filter(|&i| w.parcels.parcels[i].street_frontage && w.parcel_refusal(i, Some(LandUse::Residential)).is_none()).collect();
    assert!(!ids.is_empty(), "terraceable parcels on a 110% hillside");
    w.paint_parcels(&ids, Some(LandUse::Residential), None);
    w.implement();
    assert!(!w.ground.retaining.is_empty());
    for r in &w.ground.retaining {
        for f in [r.foot_a, r.foot_b] {
            assert!((f - r.top).abs() <= crate::landscape::BENCH_WALL_MAX + 0.01, "a wall {:.1} m high", (f - r.top).abs());
        }
    }
}

/// [r5-hillside] A deep plot up a steep hillside stands on two pads, a
/// step across it halfway back: the front one as near its street as its
/// own ground allows (its door at street level, never further from the
/// street than one pad for the whole plot stood), the back one down or up
/// the hill, a wall no taller than the cap between them. The lot's ground
/// is each part's pad, and a building over a lower back pad is drawn with
/// storeys down to it (`nd_procgen::hill_plinth`).
#[test]
fn deep_plots_on_a_steep_hillside_step_onto_two_pads() {
    use crate::landscape::{lot_edges, BENCH_WALL_MAX};
    let mut w = hilly_world();
    let at = dry_spot(&w);
    plane(&mut w, at, 0.8);
    w.add_road(&[at - Vec2::new(120.0, 0.0), at + Vec2::new(120.0, 0.0)], 1, 1);
    let ids: Vec<usize> = w.parcels.in_circle(at, 70.0).into_iter().filter(|&i| w.parcels.parcels[i].street_frontage && w.parcel_refusal(i, Some(LandUse::Residential)).is_none()).collect();
    assert!(!ids.is_empty(), "terraceable parcels on an 80% hillside");
    w.paint_parcels(&ids, Some(LandUse::Residential), None);
    w.implement();
    let stepped: Vec<LotId> = w.ground.steps.keys().copied().filter(|id| w.lots.contains_key(*id)).collect();
    assert!(!stepped.is_empty(), "stepped plots ({} lots)", w.lots.len());
    let mut down = 0;
    for id in stepped {
        let l = &w.lots[id];
        let st = w.ground.steps[&id];
        let front = w.ground.pads[&id];
        assert!((st.back - front).abs() <= BENCH_WALL_MAX + 0.01 && (st.back - front).abs() >= crate::landscape::STEP_MIN - 0.01);
        if st.back < front {
            down += 1;
        }
        // Each part's ground is its pad.
        let mid = st.a.lerp(st.b, 0.5);
        for (p, want) in [(mid - st.back_dir * 3.0, front), (mid + st.back_dir * 3.0, st.back)] {
            assert!(l.contains(p));
            assert!((w.ground_height(p) - want).abs() < 0.3, "ground {:.1} at {p}, pad {want:.1}", w.ground_height(p));
        }
        // The door nearer the street than one pad over the whole plot.
        let street = w.road_height(l.front_segment, l.front_t);
        let n = l.polygon.len();
        let (lo, hi) = (0..n).flat_map(|k| [l.polygon[k], l.polygon[k].lerp(l.polygon[(k + 1) % n], 0.5)]).chain(std::iter::once(l.center)).map(|p| w.landscape.height(p).max(crate::landscape::BANK_HEIGHT)).fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(h), b.max(h)));
        let one = if hi - BENCH_WALL_MAX > lo + BENCH_WALL_MAX { 0.5 * (lo + hi) } else { street.clamp(hi - BENCH_WALL_MAX, lo + BENCH_WALL_MAX) };
        assert!((front - street).abs() <= (one - street).abs() + 0.01, "front pad {front:.1} street {street:.1} one pad {one:.1}");
        // The step is walled.
        assert!(w.ground.retaining.iter().any(|r| r.lot == id && r.a == st.a && r.b == st.b && (r.top - front.max(st.back)).abs() < 1e-3));
        // The outline is cut where the step crosses it.
        assert_eq!(lot_edges(&l.polygon, Some(&st)).len(), n + 2);
    }
    let _ = down;
}

/// [r14-cliffs] Harvey's Neon Market (day-81 city): a 240 m roundabout laid
/// round a hill was held to a structure's 7% from its lowest point, so it,
/// the lots on it and the streets off it were dug up to 64 m into the hill.
/// A ring road follows the land like any street of its lanes, [r46-tables] but
/// by its junctions, which are level; a compact roundabout lies level, on a hill
/// as well, and so do the ends of the streets that meet it.
#[test]
fn a_ring_road_round_a_hill_follows_it() {
    let mut w = hilly_world();
    let at = dry_spot(&w);
    plane(&mut w, at, 0.2);
    w.add_road(&[at - Vec2::new(200.0, 0.0), at + Vec2::new(200.0, 0.0)], 1, 1);
    w.add_roundabout(at, 100.0, 2).expect("ring");
    w.implement();
    let ring: Vec<SegmentId> = w.roads.alive_segments().filter(|(_, s)| s.ring).map(|(id, _)| id).collect();
    assert!(ring.len() >= 8, "the ring's pieces ({})", ring.len());
    let junctions: Vec<Vec2> = w.roads.nodes.iter().enumerate().filter(|(k, _)| w.roads.street_degree(NodeId(*k as u32)) >= 3).map(|(_, n)| n.pos).collect();
    assert!(junctions.len() >= 2, "where the street comes in and goes out");
    let (mut far, mut near, mut on_it) = (0.0f32, 0.0f32, 0);
    for sid in ring {
        assert!(w.roads.is_ring_road(w.roads.segment(sid)));
        let (a, b) = w.roads.segment_points(sid);
        for t in [0.0f32, 0.5, 1.0] {
            let p = a.lerp(b, t);
            let off = (w.road_height(sid, t) - natural(&w, p)).abs();
            if junctions.iter().all(|j| j.distance(p) > 75.0) {
                (far, on_it) = (far.max(off), on_it + 1);
            } else {
                near = near.max(off);
            }
        }
    }
    // The land climbs 40 m across the ring: at 7% from its foot the far
    // side stood 20 m and more under the hill.
    assert!(on_it >= 8 && far < 1.0, "the ring road lies on the hill ({far:.1} m off it, at {on_it} places)");
    assert!(near < 5.0, "and by its junctions as far off as they are level ({near:.1} m)");
}

/// [r46-tables] A compact roundabout lies level all around on a hill, also where avenues
/// meet it, which cannot climb as steeply as the hill does. (Its nodes were eased one by
/// one with theirs: up to 12 m from its lowest to its highest.)
#[test]
fn a_roundabout_on_a_hill_is_level() {
    for (slope, radius, lanes, each) in [(0.15f32, 20.0f32, 1u8, 1u8), (0.15, 28.0, 2, 2), (0.2, 24.0, 2, 1), (0.2, 28.0, 2, 2), (0.25, 32.0, 2, 2)] {
        roundabout_on_a_hill(slope, radius, lanes, each);
    }
}

fn roundabout_on_a_hill(slope: f32, radius: f32, lanes: u8, each: u8) {
    let mut v = hilly_world();
    let at = dry_spot(&v);
    plane(&mut v, at, slope);
    v.add_road(&[at - Vec2::new(200.0, 0.0), at + Vec2::new(200.0, 0.0)], each, each);
    v.add_road(&[at - Vec2::new(0.0, 200.0), at + Vec2::new(0.0, 200.0)], each, each);
    v.add_roundabout(at, radius, lanes).expect("ring");
    v.implement();
    let what = format!("a hill of {slope}, {radius} m, {lanes} lanes, arms of {each} each way");
    let ring: Vec<SegmentId> = v.roads.alive_segments().filter(|(_, s)| s.ring).map(|(id, _)| id).collect();
    assert!(ring.len() >= 8 && ring.iter().all(|&s| v.roads.is_compact_ring(v.roads.segment(s))));
    let heights: Vec<f32> = ring.iter().flat_map(|&s| [v.road_height(s, 0.0), v.road_height(s, 0.5)]).collect();
    let (lo, hi) = heights.iter().fold((f32::MAX, f32::MIN), |r, h| (r.0.min(*h), r.1.max(*h)));
    assert!(hi - lo < 0.02, "{what}: level all around, where the land climbs {:.0} m: {lo:.2} to {hi:.2}", 2.0 * radius * slope);
    assert!((lo - natural(&v, at)).abs() < 2.5, "{what}: at about the land's height in its middle: {lo:.2} on {:.2}", natural(&v, at));
    let mut arms = 0;
    for (sid, s) in v.roads.alive_segments().filter(|(_, s)| !s.ring) {
        for (n, t) in [(s.a, 0.0), (s.b, 1.0)] {
            if v.roads.ring_of_node(n).is_none() {
                continue;
            }
            let (a, b) = v.roads.segment_points(sid);
            let out = 7.0 / a.distance(b);
            let over = v.road_height(sid, if t == 0.0 { out } else { 1.0 - out }) - v.road_height(sid, t);
            assert!(over.abs() < 0.05, "{what}: 7 m out {sid:?} is {over:+.2} m off the ring");
            arms += 1;
        }
    }
    assert_eq!(arms, 4);
}

/// [r14-cliffs] A town street up ground steeper than it may climb is cut
/// into the land (or raised over it) at most `STREET_EARTHWORK_MAX`; past
/// that it climbs steeper than its grade. Its heights used to be eased
/// from its foot up with no limit: 320 m up a 50% hill cut 70 m deep.
#[test]
fn a_street_up_a_hill_steeper_than_its_grade_cuts_no_deeper_than_the_cap() {
    use super::water::STREET_EARTHWORK_MAX;
    for lanes in [1u8, 2] {
        let mut w = hilly_world();
        let at = dry_spot(&w);
        plane(&mut w, at, 0.5);
        let (a, b) = (at - Vec2::new(0.0, 160.0), at + Vec2::new(0.0, 160.0));
        w.add_road(&[a, b], lanes, lanes);
        // A street across its foot, so the climb starts from a junction.
        w.add_road(&[a - Vec2::new(100.0, 0.0), a + Vec2::new(100.0, 0.0)], 1, 1);
        let segs = laid(&w, a, b);
        assert!(!segs.is_empty());
        let mut worst = 0.0f32;
        for sid in segs {
            let (p, q) = w.roads.segment_points(sid);
            for k in 0..=20 {
                let t = k as f32 / 20.0;
                worst = worst.max((w.road_height(sid, t) - natural(&w, p.lerp(q, t))).abs());
            }
        }
        assert!(worst <= STREET_EARTHWORK_MAX + 0.6, "{lanes}+{lanes}: {worst:.1} m into (or over) the hill");
        // And the ground beside it is not dug away either.
        let side = at + Vec2::new(30.0, 0.0);
        assert!((w.ground_height(side) - natural(&w, side)).abs() <= STREET_EARTHWORK_MAX + 0.6, "the hillside beside it moved {:.1} m", (w.ground_height(side) - natural(&w, side)).abs());
    }
}

/// [r14-cliffs] Every lot's floor sits on its ground: a lot whose pad is
/// `TERRACE_DEEP` or more off its natural ground anywhere is a walled
/// terrace (graded, its 1-in-2.5 bank buried the lots behind), its pad
/// within a wall's height of every part of its ground, and wherever its
/// edge stands well over (or under) the ground beyond, a wall is there.
#[test]
fn lot_floors_sit_on_their_ground() {
    use crate::landscape::{walled_terrace, BENCH_WALL_MAX, TERRACE_DEEP};
    let mut w = hilly_world();
    let at = dry_spot(&w);
    // Gentler than a bench's slope: before, lots here were graded, not walled.
    plane(&mut w, at, 0.2);
    // A street across the slope with deep plots up and down the hill.
    w.add_road(&[at - Vec2::new(150.0, 0.0), at + Vec2::new(150.0, 0.0)], 1, 1);
    let ids: Vec<usize> = w.parcels.in_circle(at, 90.0).into_iter().filter(|&i| w.parcels.parcels[i].street_frontage && w.parcel_refusal(i, Some(LandUse::Residential)).is_none()).collect();
    assert!(ids.len() >= 4, "parcels to zone ({})", ids.len());
    w.paint_parcels(&ids, Some(LandUse::Residential), None);
    w.implement();
    let mut deep = 0;
    for (id, l) in w.lots.iter() {
        let Some(&pad) = w.ground.pads.get(&id) else { continue };
        let n = l.polygon.len();
        let step = w.ground.steps.get(&id).copied();
        let off = l.polygon.iter().map(|p| (natural(&w, *p) - step.map_or(pad, |s| s.pad_at(*p, pad))).abs()).fold(0.0f32, f32::max);
        if off >= TERRACE_DEEP {
            deep += 1;
            assert!(walled_terrace(&w.landscape, l, pad), "lot at {} stands {off:.1} m off its ground and is not walled", l.center);
        }
        assert!(off <= BENCH_WALL_MAX + 0.5, "lot at {} stands {off:.1} m off its ground", l.center);
        // No edge hangs over (or sinks under) the ground beyond it unwalled.
        for k in 0..n {
            let (a, b) = (l.polygon[k], l.polygon[(k + 1) % n]);
            if a.distance(b) < 4.0 {
                continue;
            }
            let q = a.lerp(b, 0.5);
            let out = q + (q - l.center).normalize_or_zero() * 3.0;
            if w.roads.segments_near(out, 14.0).len() > 0 {
                continue;
            }
            let z = step.map_or(pad, |s| s.pad_at(q, pad));
            let gap = (z - w.ground_height(out)).abs();
            let walled = w.ground.retaining.iter().any(|r| crate::geom::project_on_segment(q, r.a, r.b).1.distance(q) < 1.5);
            assert!(gap < TERRACE_DEEP || walled, "lot at {}: its edge at {q} stands {gap:.1} m off the ground beyond, with no wall", l.center);
        }
    }
    assert!(deep >= 1, "a lot standing deep off its ground to test");
}
