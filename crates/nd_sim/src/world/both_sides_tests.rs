//! [r45-crowd] Not a parade: a street's walkers take both of its sidewalks,
//! and people who go somewhere together walk side by side.
use super::test_util::*;
use super::*;

/// A long street with others across it, homes on both sides of it, a park at
/// its east end, and some people.
fn long_street() -> (World, BuildingId) {
    let mut w = TestCity::flat().quiet().build();
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    for x in [-300.0, -150.0, 0.0, 150.0, 300.0] {
        w.add_road(&[Vec2::new(x, -120.0), Vec2::new(x, 120.0)], 1, 1);
    }
    w.add_zone(rect(312.0, 12.0, 70.0, 60.0), LandUse::Park);
    w.add_zone(rect(-290.0, 12.0, 130.0, 60.0), LandUse::Residential);
    w.add_zone(rect(-290.0, -72.0, 130.0, 60.0), LandUse::Residential);
    for (id, _) in w.lots.iter().filter(|(_, l)| l.usable()).map(|(id, l)| (id, l.center)).collect::<Vec<_>>() {
        w.build_on(id);
    }
    finish_all(&mut w);
    for _ in 0..48 {
        if w.citizens.len() >= 12 {
            break;
        }
        run(&mut w, 60);
    }
    assert!(w.citizens.len() >= 12, "people moved in: {}", w.citizens.len());
    let park = w.buildings.iter().find(|(_, b)| b.land_use == LandUse::Park).map(|(id, _)| id).expect("a park");
    (w, park)
}

fn length(way: &[Vec2]) -> f32 {
    way.windows(2).map(|s| s[0].distance(s[1])).sum()
}

/// From south of the street to north of it 600 m on: over the street at any
/// of its corners, both sidewalks are as good. All two hundred went along the
/// same one.
#[test]
fn a_streets_walkers_take_both_of_its_sidewalks() {
    let (mut w, _) = long_street();
    let people = more_people(&mut w, 200);
    for &id in &people {
        w.citizens[id].household = None;
    }
    let (from, to) = (Vec2::new(-300.0, -110.0), Vec2::new(300.0, 110.0));
    let shortest = length(&w.walk.route(from, to).expect("a way").0);
    // All the way there, or to a stop there and from a car.
    let whole = |id: CitizenId| w.walk_route_for(id, from, to, Purpose::Visit(LandUse::Park));
    let to_a_stop = |id: CitizenId| w.walk_path(id, from, to);
    let ways: [&dyn Fn(CitizenId) -> Option<(Vec<Vec2>, Vec<u32>)>; 2] = [&whole, &to_a_stop];
    for walk in ways {
        let mut north = 0;
        for &id in &people {
            let (way, _) = walk(id).expect("a way");
            assert!(length(&way) <= shortest * 1.05 + 15.0, "{:.0} m, where {shortest:.0} m would do", length(&way));
            let (n, s): (Vec<Vec2>, Vec<Vec2>) = way.windows(2).map(|z| (z[0] + z[1]) * 0.5).filter(|p| (30.0..120.0).contains(&p.x) && p.y.abs() < 12.0).partition(|p| p.y > 0.0);
            assert!(n.is_empty() != s.is_empty(), "along one side or the other of the block: {way:?}");
            north += !n.is_empty() as usize;
        }
        assert!((50..=150).contains(&north), "{north} of 200 on the north side");
    }
    // A household keeps to one side.
    for h in w.households.values() {
        let ways: Vec<_> = h.members.iter().filter_map(|&m| w.walk_route_for(m, from, to, Purpose::Visit(LandUse::Park))).map(|(way, _)| length(&way)).collect();
        assert!(ways.windows(2).all(|z| z[0] == z[1]), "one family, two ways: {ways:?}");
    }
}

/// Two friends set off from the same door for the park, 600 m on: `TOGETHER`
/// apart, one beside the other, most of the way (they used to walk one inside
/// the other or one behind the other, each at the pace of the slower). So do
/// two who, alone, would walk at either edge of the sidewalk, 1.2 m from each
/// other.
#[test]
fn friends_walk_side_by_side() {
    let (city, park) = long_street();
    let who_keeps = |r: std::ops::Range<f32>| (1..).find(|&s| r.contains(&super::pedestrians::keep_of(s))).unwrap();
    let (left, right) = (who_keeps(-0.2..-0.15), who_keeps(1.0..1.05));
    for seeds in [[left, right], [right, left], [right, right]] {
        walk_side_by_side(city.clone(), park, seeds);
    }
}

fn walk_side_by_side(mut w: World, park: BuildingId, seeds: [u64; 2]) {
    let home = w.buildings.iter().filter(|(_, b)| b.land_use == LandUse::Residential).map(|(id, _)| id).next().expect("a home");
    let two: Vec<CitizenId> = w.citizens.keys().take(2).collect();
    for (&id, seed) in two.iter().zip(seeds) {
        w.citizens[id].seed = seed;
    }
    for c in w.citizens.values_mut() {
        c.next_decision_tick = u64::MAX;
        c.owns_bike = false;
        c.owns_car = false;
    }
    let door = w.lots[w.buildings[home].lot].center;
    for &id in &two {
        let c = &mut w.citizens[id];
        (c.activity, c.inside, c.pos, c.prev_pos) = (Activity::Visiting(home), Some(home), door, door);
        w.travel_to(id, Some(park), Purpose::Visit(LandUse::Park));
        assert!(w.citizens[id].activity.is_traveling() && w.citizens[id].mode == TravelMode::Walk, "on foot: {:?}", w.citizens[id].activity);
    }
    w.walk_together(two[0], two[1]);
    let mut apart: Vec<Vec2> = Vec::new();
    for _ in 0..200 {
        run(&mut w, 1);
        let (a, b) = (&w.citizens[two[0]], &w.citizens[two[1]]);
        if !a.activity.is_traveling() || !b.activity.is_traveling() {
            break;
        }
        // (Not while they wait at a crossing.)
        if a.pos.distance(a.prev_pos) < 2.0 || b.pos.distance(b.prev_pos) < 2.0 {
            continue;
        }
        let (rel, dir) = (b.pos - a.pos, Vec2::from_angle(a.heading));
        apart.push(Vec2::new(rel.dot(dir), rel.perp_dot(dir)).abs());
        assert!(rel.length() > 0.4, "one inside the other at {}", a.pos);
    }
    assert!(apart.len() > 30, "{seeds:?}: a walk of {} minutes", apart.len());
    // Down the first street each has long come to their place beside the other.
    let street: Vec<f32> = apart[8..12].iter().map(|r| r.y).collect();
    assert!(street.iter().all(|y| (y - crate::pedestrians::TOGETHER).abs() < 0.1), "{seeds:?}: down the street {street:.2?} m apart");
    // (On narrower paths past others the room is what there is.)
    let beside = apart.iter().filter(|r| r.x < 1.2 && (r.y - crate::pedestrians::TOGETHER).abs() < 0.35).count();
    assert!(beside * 10 >= apart.len() * 8, "{seeds:?}: side by side {beside} of {} minutes: {apart:.1?}", apart.len());
}
