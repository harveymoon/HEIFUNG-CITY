//! [bridge-riders] Harvey's flag (day 46, Zenith Circus): "i don't see
//! anyone in the road, everyone is taking the footpath", yet the cars under
//! the footbridge braked "for someone crossing the road". The bikes wheeled
//! over the bridge's deck (a step beside the old crosswalk) were taken to
//! be on the crosswalk under it. Nobody above a street (a footbridge, an
//! elevated path) or below it holds its traffic up.

use super::*;
use crate::citizens::TravelMode;
use crate::junctions::CrossingUpgrade;
use crate::walk::CrossingKind;
use crate::world::test_util::{inside_each_other, more_people, rect as square, run};

pub(super) fn flat() -> World {
    World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() })
}

/// A few homes north-west of the avenue with people in them, everyone
/// indoors and still, and no cars.
pub(super) fn people(w: &mut World) {
    w.add_zone(square(-150.0, 10.0, 100.0, 60.0), LandUse::Residential);
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable()).map(|(id, _)| id).collect();
    for lot in lots.into_iter().take(4) {
        w.build_on(lot);
    }
    let ids: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
    for id in ids {
        w.finish_construction(id);
    }
    let mut guard = 0;
    while w.citizens.len() < 2 && guard < 48 {
        run(w, 60);
        guard += 1;
    }
    assert!(w.citizens.len() >= 2, "people moved in: {}", w.citizens.len());
    for c in w.citizens.values_mut() {
        if let Some(h) = c.home {
            c.activity = Activity::AtHome;
            c.inside = Some(h);
        }
        c.next_decision_tick = u64::MAX;
    }
    let cars: Vec<CarId> = w.traffic.cars.keys().collect();
    for c in cars {
        w.traffic.remove_car(c);
    }
    w.peds.walkers.clear();
    w.peds.riders.clear();
}

fn node_at(w: &World, p: Vec2) -> NodeId {
    w.roads.nodes.iter().position(|n| n.pos.distance(p) < 1.0).map(|i| NodeId(i as u32)).expect("a road node there")
}

/// `id` sets off on `path` by `mode`.
fn set_off(w: &mut World, id: CitizenId, mode: TravelMode, path: Vec<Vec2>) {
    w.peds.walkers.remove(&id);
    w.peds.riders.remove(&id);
    let c = &mut w.citizens[id];
    c.inside = None;
    c.mode = mode;
    c.pos = path[0];
    c.prev_pos = path[0];
    c.activity = Activity::Traveling { to: None, purpose: Purpose::Wander, path, idx: 0 };
}

/// A car driving along the avenue through `at`, from `back` metres before it.
fn car_through(w: &mut World, at: Vec2, east: bool, back: f32) -> CarId {
    let d = if east { Vec2::X } else { -Vec2::X };
    let (from, to) = (at - d * back + Vec2::new(0.0, if east { -3.0 } else { 3.0 }), at + d * 150.0);
    let (fs, _, _) = w.roads.nearest_street(from).unwrap();
    let (ts, _, _) = w.roads.nearest_street(to).unwrap();
    let (route, s0, s1) = w.traffic.net.find_route(fs, from, ts, to).expect("a route along the avenue");
    w.traffic.spawn_car(CitizenId::default(), None, route, s0, s1, 0)
}

/// Is any driver told to stop for crossing `cr` this tick?
fn held(w: &World, cr: u32) -> bool {
    w.traffic.peds.holds.values().chain(w.traffic.peds.watch.values()).flatten().any(|h| h.crossing == cr)
}

fn stops_for_people(w: &World, car: CarId) -> bool {
    w.traffic.cars.contains_key(car) && matches!(w.traffic.stop_reason(car), crate::traffic::StopReason::Pedestrians { .. } | crate::traffic::StopReason::Jaywalker { .. })
}

/// A cyclist wheeling the bike over a footbridge is never "on" the
/// crosswalk the bridge replaced, so the cars passing under it drive on.
#[test]
fn a_rider_wheeling_over_a_footbridge_does_not_stop_the_cars_under_it() {
    let mut w = flat();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    w.add_path(&[Vec2::new(0.0, 120.0), Vec2::new(0.0, 0.0)]);
    w.add_path(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, -120.0)]);
    people(&mut w);
    let cr = w.walk.crossings.iter().position(|c| c.kind == CrossingKind::Zebra && c.mid.distance(Vec2::ZERO) < 3.0).expect("the path's zebra") as u32;
    w.economy.treasury = 1.0e6;
    w.set_crossing_upgrade(cr, CrossingUpgrade::Footbridge).unwrap();
    assert!(w.walk.crossings[cr as usize].closed, "the bridge replaced the zebra");
    let nodes = w.roads.foot_path(node_at(&w, Vec2::new(0.0, 120.0)), node_at(&w, Vec2::new(0.0, -120.0))).expect("a way along the path");
    let mut path = w.route_path(&nodes, TravelMode::Bike);
    w.bike_over_footbridges(&mut path);
    assert!(path.iter().any(|&p| w.walk.level_at_node(p) > 0.0), "over the bridge: {path:?}");
    let id = w.citizens.keys().next().unwrap();
    set_off(&mut w, id, TravelMode::Bike, path);
    let mut cars: Vec<CarId> = Vec::new();
    let (mut up, mut on_deck) = (0.0f32, 0);
    for t in 0..160 {
        // Cars both ways under the bridge, a fresh pair now and then.
        if t % 6 == 0 {
            cars.push(car_through(&mut w, Vec2::ZERO, true, 120.0));
            cars.push(car_through(&mut w, Vec2::ZERO, false, 120.0));
        }
        run(&mut w, 1);
        let c = &w.citizens[id];
        let level = w.walker_level(c, c.pos);
        up = up.max(level);
        if level > 3.0 {
            on_deck += 1;
        }
        assert!(!w.peds.occupants.iter().any(|&(k, who)| k == cr || who == id), "tick {t}: the rider at {:?} (up {level:.1} m) is taken to be in the road: {:?}", c.pos, w.peds.occupants);
        assert!(!held(&w, cr), "tick {t}: drivers told to stop for the bridged crossing");
        for &car in &cars {
            assert!(!stops_for_people(&w, car), "tick {t}: {car:?} stops for people: {}", w.stop_reason_text(car));
        }
        if !matches!(w.citizens[id].activity, Activity::Traveling { .. }) {
            break;
        }
    }
    assert!(up > 3.0 && on_deck > 0, "the rider went up onto the bridge: {up} ({on_deck} ticks)");
    assert_eq!(w.peds.uses.get(&cr).map_or(0, |u| u.bridge_bikes), 1, "counted over the bridge");
    assert!(!matches!(w.citizens[id].activity, Activity::Traveling { .. }), "the rider got there");
}

/// A walker and a rider going along an elevated path over a street (right
/// beside a zebra on it) are not in its road: its drivers are never told
/// to stop for them.
#[test]
fn nobody_on_an_elevated_path_over_a_street_holds_up_its_traffic() {
    let mut w = flat();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    // An at-grade footpath over the street a couple of metres beside where
    // the elevated one passes over it: its zebra.
    w.add_path(&[Vec2::new(40.0, 70.0), Vec2::new(2.0, 0.0)]);
    w.add_path(&[Vec2::new(2.0, 0.0), Vec2::new(40.0, -70.0)]);
    // The elevated path, up at 7 m over the street.
    let pts = vec![Vec2::new(0.0, 150.0), Vec2::new(0.0, 45.0), Vec2::new(0.0, -45.0), Vec2::new(0.0, -150.0)];
    let had = w.project.take();
    w.add_gesture(Gesture::Road { points: pts, lanes_fwd: 0, lanes_bwd: 0, curved: false, kind: RoadKind::Path, elevation: vec![0.0, 7.0, 7.0, 0.0], car_only: None });
    w.implement();
    w.project = had;
    people(&mut w);
    let (sid, t, _) = w.roads.nearest_where(Vec2::new(0.0, 0.0), |s| s.kind == RoadKind::Path && s.alive).expect("the elevated path");
    assert!(w.road_height(sid, t) > 5.0, "the path is up over the street: {}", w.road_height(sid, t));
    let zebra = w.walk.crossings.iter().position(|c| !c.closed && c.mid.distance(Vec2::new(2.0, 0.0)) < 3.0).expect("the at-grade path's crossing") as u32;
    let (a, b) = (node_at(&w, Vec2::new(0.0, 150.0)), node_at(&w, Vec2::new(0.0, -150.0)));
    // The rider along the elevated path (laid along its shoulder).
    let nodes = w.roads.foot_path(a, b).expect("a way along the elevated path");
    let mut ride = w.route_path(&nodes, TravelMode::Bike);
    w.bike_over_footbridges(&mut ride);
    // The walker along it too, by the walk graph.
    let (walk, _) = w.walk.route(Vec2::new(0.0, 150.0), Vec2::new(0.0, -150.0)).expect("a walk along the elevated path");
    assert!(walk.windows(2).all(|p| w.walk.crossing_between(p[0], p[1]).is_none()), "the walk crosses no street at grade: {walk:?}");
    let mut ids = w.citizens.keys();
    let (rider, walker) = (ids.next().unwrap(), ids.next().unwrap());
    set_off(&mut w, rider, TravelMode::Bike, ride);
    set_off(&mut w, walker, TravelMode::Walk, walk);
    let mut cars: Vec<CarId> = Vec::new();
    let mut high = [0.0f32; 2];
    for t in 0..400 {
        if t % 6 == 0 {
            cars.push(car_through(&mut w, Vec2::ZERO, true, 120.0));
            cars.push(car_through(&mut w, Vec2::ZERO, false, 120.0));
        }
        run(&mut w, 1);
        for (k, &id) in [rider, walker].iter().enumerate() {
            let c = &w.citizens[id];
            if let Some(z) = w.walker_way_height(c, c.pos) {
                high[k] = high[k].max(z);
            }
            assert!(!w.peds.occupants.iter().any(|&(_, who)| who == id), "tick {t}: {:?} at {:?} is taken to be in the road: {:?}", c.mode, c.pos, w.peds.occupants);
        }
        assert!(!held(&w, zebra), "tick {t}: drivers told to stop at the zebra beside the elevated path");
        for &car in &cars {
            assert!(!stops_for_people(&w, car), "tick {t}: {car:?} stops for people: {}", w.stop_reason_text(car));
        }
        if [rider, walker].iter().all(|&id| !matches!(w.citizens[id].activity, Activity::Traveling { .. })) {
            break;
        }
    }
    assert!(high.iter().all(|&z| z > 5.0), "both went along up on the path: {high:?}");
    for id in [rider, walker] {
        assert!(!matches!(w.citizens[id].activity, Activity::Traveling { .. }), "{:?} got there", w.citizens[id].mode);
    }
}

/// The jam explanation names the person a car stops for.
#[test]
fn a_car_stopping_for_someone_names_them() {
    let mut w = flat();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    w.add_path(&[Vec2::new(0.0, 120.0), Vec2::new(0.0, 0.0)]);
    w.add_path(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, -120.0)]);
    people(&mut w);
    let cr = w.walk.crossings.iter().position(|c| c.kind == CrossingKind::Zebra && c.mid.distance(Vec2::ZERO) < 3.0).expect("the path's zebra") as u32;
    let id = w.citizens.keys().next().unwrap();
    let name = w.citizens[id].name.clone();
    let (walk, _) = w.walk.route(Vec2::new(0.0, 60.0), Vec2::new(0.0, -60.0)).expect("a walk over the zebra");
    set_off(&mut w, id, TravelMode::Walk, walk);
    let mut named = None;
    for _ in 0..120 {
        // [r27-crossings] Out in the road (drivers stop only for someone in
        // their lane).
        if w.peds.occupants.iter().any(|&(k, who)| k == cr && who == id) && w.citizens[id].pos.y.abs() < 3.5 {
            // Slowed to a crawl there, with a car coming up to the zebra.
            w.config.walk_speed = 0.02;
            // [r27-crossings] In the lane the walker stepped into (from
            // the north kerb: the westbound lanes); a driver in another
            // lane does not stop.
            let east = w.citizens[id].pos.y < 0.0;
            let car = car_through(&mut w, Vec2::ZERO, east, 35.0);
            for _ in 0..30 {
                run(&mut w, 1);
                if let Some((p, _)) = w.stopped_for(car).filter(|_| w.traffic.cars[car].v < 0.5) {
                    named = Some((p, w.stop_reason_text(car)));
                    break;
                }
            }
            break;
        }
        run(&mut w, 1);
    }
    let (p, text) = named.expect("a car stopped for the walker on the zebra");
    assert_eq!(p, id);
    assert!(text.contains(&name), "named: {text}");
}

/// [r1-roads] (section C) Footbridges joined round a junction into a ring
/// of decks are ridden over too: a bike crossing an arm goes up and round
/// on the decks as the walkers do (ends joined at a corner deck used to be
/// left out, and the bikes crossed at grade under the ring).
#[test]
fn a_bike_crossing_an_arm_under_a_ring_of_decks_goes_over_it() {
    let mut w = flat();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 2, 2);
    w.economy.treasury = 1.0e7;
    let k = w.junction_at(Vec2::ZERO, 2.0).expect("a junction");
    let arms: Vec<u32> = w.junction_view(k).crossings.iter().map(|c| c.index).collect();
    for &cr in &arms {
        w.set_crossing_upgrade(cr, CrossingUpgrade::Footbridge).unwrap();
        run(&mut w, 1);
    }
    assert_eq!(w.walk.footbridge_links.len(), 4, "a ring of decks");
    // Straight over an arm whose bridge is joined at a corner (no stairs
    // of its own there).
    let f = w.walk.footbridges.iter().find(|f| f.joined.iter().any(|j| *j)).expect("a joined bridge");
    let c = &w.walk.crossings[f.crossing as usize];
    let (s0, s1) = w.roads.segment_points(c.segment);
    let across = (s1 - s0).normalize_or_zero().perp();
    let (from, to) = (c.mid + across * 25.0, c.mid - across * 25.0);
    let mut path = vec![from, to];
    w.bike_over_footbridges(&mut path);
    assert!(path.iter().any(|&p| w.walk.level_at_node(p) > 0.0), "up on the decks: {path:?}");
    assert!(path.len() > 2 && path[0] == from && *path.last().unwrap() == to);
    // Once over, it is not spliced again.
    let again = path.clone();
    w.bike_over_footbridges(&mut path);
    assert_eq!(path, again);
}

/// [r1-roads] (section C) A rider who set off before the footbridge went
/// up (its path straight over the old zebra) takes the bridge once it
/// stands, as a walker re-plans.
#[test]
fn a_rider_on_the_way_when_a_footbridge_goes_up_takes_it() {
    let mut w = flat();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    w.add_path(&[Vec2::new(0.0, 120.0), Vec2::new(0.0, 0.0)]);
    w.add_path(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, -120.0)]);
    people(&mut w);
    let cr = w.walk.crossings.iter().position(|c| c.kind == CrossingKind::Zebra && c.mid.distance(Vec2::ZERO) < 3.0).expect("the path's zebra") as u32;
    let nodes = w.roads.foot_path(node_at(&w, Vec2::new(0.0, 120.0)), node_at(&w, Vec2::new(0.0, -120.0))).expect("a way along the path");
    let path = w.route_path(&nodes, TravelMode::Bike);
    assert!(path.iter().all(|&p| w.walk.level_at_node(p) == 0.0), "planned at grade");
    let id = w.citizens.keys().next().unwrap();
    set_off(&mut w, id, TravelMode::Bike, path);
    run(&mut w, 3);
    w.economy.treasury = 1.0e6;
    w.set_crossing_upgrade(cr, CrossingUpgrade::Footbridge).unwrap();
    let mut up = 0.0f32;
    for _ in 0..200 {
        run(&mut w, 1);
        let c = &w.citizens[id];
        up = up.max(w.walker_level(c, c.pos));
        if !matches!(c.activity, Activity::Traveling { .. }) {
            break;
        }
    }
    assert!(up > 3.0, "over the bridge: highest {up:.1} m");
}

/// [r5-fixes] Harvey's flag 2 (day 64, Delacroix Boulevard): "people
/// walking on grass off of roads or any pathways". Cyclists riding along
/// the boulevard to its end, where it meets a one-way street with a
/// footbridge over that street's crossing by the junction, were sent "over
/// the bridge" they never cross: the long leg along the boulevard passed
/// near the crossing, so the ride was cut from 235 m back straight to the
/// bridge's foot, 15-20 m off the road across the grass. A ride is taken
/// over a footbridge only where it really crosses that street, and it
/// leaves its own line only at the bridge.
#[test]
fn a_rider_turning_onto_a_bridged_street_stays_on_the_road() {
    let mut w = flat();
    let o = Vec2::new(1000.0, 680.0);
    let at = |x: f32, y: f32| Vec2::new(x, y) - o;
    w.add_road(&[at(865.2, 687.8), at(1101.3, 675.7)], 2, 2);
    // A three-lane one-way street (mixed: pavements, crossings), as his.
    let pts = vec![at(1097.0, 600.0), at(1098.5, 665.6), at(1101.3, 675.7), at(1104.7, 685.0), at(1109.0, 694.1), at(1113.9, 702.8), at(1140.0, 760.0)];
    w.add_gesture(crate::plan::Gesture::Road { points: pts, lanes_fwd: 3, lanes_bwd: 0, curved: false, kind: crate::roads::RoadKind::Street, elevation: Vec::new(), car_only: Some(false) });
    w.implement();
    w.add_road(&[at(865.2, 687.8), at(745.0, 680.0)], 2, 2);
    people(&mut w);
    let ramp = w.roads.nearest_street(at(1103.0, 680.0)).unwrap().0;
    let junction = at(1101.3, 675.7);
    let cr = w
        .walk
        .crossings
        .iter()
        .enumerate()
        .filter(|(_, c)| c.segment == ramp)
        .min_by(|a, b| a.1.mid.distance(junction).total_cmp(&b.1.mid.distance(junction)))
        .map(|(i, _)| i as u32)
        .expect("a crossing over the one-way street by the junction");
    w.economy.treasury = 1.0e6;
    w.set_crossing_upgrade(cr, CrossingUpgrade::Footbridge).unwrap();
    // Up the one-way street with its traffic, and against it (riders
    // keep right: the far side, over the bridge).
    for end in [at(1140.0, 760.0), at(1097.0, 600.0)] {
        let nodes = w.roads.foot_path(node_at(&w, at(745.0, 680.0)), node_at(&w, end)).expect("along the boulevard and on along the one-way street");
        let mut path = w.route_path(&nodes, TravelMode::Bike);
        w.bike_over_footbridges(&mut path);
        // Every leg of the ride stays on (or over) a road: its middle and its
        // ends within the road's width of one.
        let near_road = |p: Vec2| w.roads.segments_near(p, 25.0).into_iter().any(|s| {
            let (a, b) = w.roads.segment_points(s);
            crate::geom::segment_distance_between(p, p, a, b) < w.roads.segment(s).half_width() + 3.0
        });
        for leg in path.windows(2) {
            for k in 0..=10 {
                let p = leg[0].lerp(leg[1], k as f32 / 10.0);
                assert!(near_road(p), "the ride leaves the road at ({:.1}, {:.1}) on the leg {:?}: {path:?}", p.x + o.x, p.y + o.y, leg);
            }
        }
    }
}

/// The avenue with a footbridge for a path that goes over it at x = 0 and on
/// both ways, and people to ride there.
pub(super) fn bridged_path() -> World {
    let mut w = flat();
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
    w.add_path(&[Vec2::new(0.0, 160.0), Vec2::new(0.0, 0.0)]);
    w.add_path(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, -160.0)]);
    people(&mut w);
    let cr = w.walk.crossings.iter().position(|c| c.kind == CrossingKind::Zebra && c.mid.distance(Vec2::ZERO) < 3.0).expect("the path's zebra") as u32;
    w.economy.treasury = 1.0e6;
    w.set_crossing_upgrade(cr, CrossingUpgrade::Footbridge).unwrap();
    w
}

/// The ride from the road node at `a` to the one at `b`, over the bridge.
pub(super) fn ride_over(w: &World, a: Vec2, b: Vec2) -> Vec<Vec2> {
    let nodes = w.roads.foot_path(node_at(w, a), node_at(w, b)).expect("a way there");
    let mut path = w.route_path(&nodes, TravelMode::Bike);
    w.bike_over_footbridges(&mut path);
    assert!(path.iter().any(|&p| w.walk.level_at_node(p) > 3.0), "over the bridge: {path:?}");
    path
}

/// [r45-crowd] A rush of riders over one footbridge, both ways at once: they
/// wheel their bikes up, over and down past each other, hardly ever one
/// inside another, and all of them get away. (At the feet of DC2's stairs
/// those coming down and those turning back under the flight stood in each
/// other's way for good, 930 of them.)
#[test]
fn a_rush_of_riders_both_ways_over_a_footbridge_gets_away() {
    let mut w = bridged_path();
    let ways = [Vec2::new(0.0, 160.0), Vec2::new(0.0, -160.0)].map(|a| ride_over(&w, a, -a));
    let ids = more_people(&mut w, 60);
    for (k, &id) in ids.iter().enumerate() {
        let way = &ways[k % 2];
        let d = (way[1] - way[0]).normalize();
        let mut path = way.clone();
        path[0] += d * (crate::standing::BIKE_REACH * 1.5 * (k / 2) as f32);
        set_off(&mut w, id, TravelMode::Bike, path);
        w.citizens[id].next_decision_tick = u64::MAX;
    }
    let (mut ticks, mut under_way, mut stacked) = (0, 0, 0);
    while ids.iter().any(|&id| w.citizens[id].activity.is_traveling()) {
        run(&mut w, 1);
        ticks += 1;
        under_way += ids.iter().filter(|&&id| w.citizens[id].activity.is_traveling()).count();
        stacked += inside_each_other(&w, &ids);
        assert!(ticks < 150, "still under way: {:?}", ids.iter().filter(|&&id| w.citizens[id].activity.is_traveling()).map(|&id| w.citizens[id].pos).collect::<Vec<_>>());
    }
    // (Beside the foot of the stairs there is a strip of sidewalk one bike wide:
    // thirty of them at once are close there for a minute.)
    assert!(stacked * 40 < under_way, "{stacked} pairs inside each other in {under_way} rider-minutes");
}

/// [r45-crowd] Over a footbridge a rider walks the bike up the stairs, over the
/// deck and down again, and rides along the sidewalk to them and on from them.
/// (At a walk there too, a ride over the island's city took a minute and a half
/// longer.)
#[test]
fn a_rider_walks_the_bike_only_on_the_stairs_and_the_deck() {
    let mut w = bridged_path();
    w.add_road(&[Vec2::new(150.0, -100.0), Vec2::new(150.0, 100.0)], 1, 1);
    run(&mut w, 1);
    let way = ride_over(&w, Vec2::new(0.0, -160.0), Vec2::new(300.0, 0.0));
    let me = more_people(&mut w, 1)[0];
    set_off(&mut w, me, TravelMode::Bike, way.clone());
    w.citizens[me].next_decision_tick = u64::MAX;
    let (walk, pace) = (w.config.walk_speed, w.config.bike_speed);
    let raised = |w: &World, k: usize| k > 0 && w.leg_raised(way[k - 1], way[k]);
    let on_the_sidewalk = |w: &World, k: usize| k > 0 && !raised(w, k) && w.leg_on_walk_graph(way[k - 1], way[k]);
    let at = |w: &World| match &w.citizens[me].activity {
        Activity::Traveling { idx, .. } => Some(*idx),
        _ => None,
    };
    let (mut up, mut along) = (0, 0.0f32);
    let mut was = at(&w).unwrap();
    for _ in 0..200 {
        run(&mut w, 1);
        let Some(k) = at(&w) else { break };
        let moved = w.citizens[me].pos.distance(w.citizens[me].prev_pos);
        if raised(&w, was) && raised(&w, k) {
            assert!(moved <= walk + 0.01 && w.wheeling_bike(me), "{moved:.1} m in a minute up there");
            up += 1;
        } else if on_the_sidewalk(&w, was) || on_the_sidewalk(&w, k) {
            along = along.max(moved);
            assert!(w.wheeling_bike(me) == (moved <= walk * 1.4) || raised(&w, k), "{moved:.1} m in a minute");
        }
        was = k;
    }
    assert!(up > 3, "over the bridge: {up} minutes");
    assert!(along > 2.0 * walk && along <= pace + 0.01, "along the sidewalk {along:.1} m in a minute");
}

/// [r45-crowd] A visitor on a footbridge takes up room up on its deck, not in
/// the street under it.
#[test]
fn a_visitor_on_a_footbridge_takes_up_no_room_in_the_street() {
    let mut w = bridged_path();
    let path = ride_over(&w, Vec2::new(0.0, 160.0), Vec2::new(0.0, -160.0));
    let up = |w: &World, k: usize| w.walk.level_at_node(path[k]) > 3.0;
    let step = (1..path.len()).find(|&k| up(&w, k - 1) && up(&w, k)).expect("a deck");
    let pos = path[step - 1].lerp(path[step], 0.3);
    let id = w.tourism.tourists.insert(crate::tourism::Tourist {
        seed: 11,
        age: 35,
        class: crate::buildings::Tier::Mid,
        pos,
        prev_pos: pos,
        heading: 0.0,
        prev_heading: 0.0,
        hotel: Default::default(),
        via: crate::tourism::Arrival::Road,
        port: None,
        arrived_tick: 0,
        leave_day: 9,
        money: 300.0,
        spent: 0.0,
        state: crate::tourism::TouristState::Walking { goal: crate::tourism::Goal::Sight(crate::tourism::AttractionKind::Zoo), path: path.clone(), step },
        next_tick: u64::MAX,
        sights: 0,
        commuter: None,
        passed: 0,
    });
    w.move_tourists();
    let at = w.tourism.tourists[id].pos;
    let level = w.level_over_ground(TravelMode::Walk, &path, step, at);
    assert!(level > 3.0, "still up on the deck: {level:.1}");
    let clear = |level: f32| w.peds.room.clearance(crate::standing::When::End, at, level, 0, 1.0);
    assert!(clear(level) < 0.1, "the visitor takes up room on the deck: {:.2}", clear(level));
    assert!(clear(0.0) >= 1.0, "nobody is in the street under it: {:.2}", clear(0.0));
}

/// [r45-crowd] A ride along the avenue leaves it beside the foot of the
/// stairs it goes up by, when it passes there, and joins it beside the foot
/// it comes down by: it never goes on to the crossing and back again.
#[test]
fn a_ride_along_the_street_leaves_it_beside_the_stairs() {
    let w = bridged_path();
    let f = &w.walk.footbridges[0];
    let mut seen = 0;
    for side in [160.0, -160.0] {
        for end in [300.0, -300.0] {
            let (path_end, street_end) = (Vec2::new(0.0, side), Vec2::new(end, 0.0));
            for (a, b) in [(street_end, path_end), (path_end, street_end)] {
                let nodes = w.roads.foot_path(node_at(&w, a), node_at(&w, b)).expect("a way there");
                let mut ride = w.route_path(&nodes, TravelMode::Bike);
                w.bike_over_footbridges(&mut ride);
                // The stretch of it along the avenue, and the foot it takes.
                if !ride.iter().any(|p| f.foot.iter().any(|q| q.distance(*p) < 0.01)) {
                    continue;
                }
                if a == street_end {
                    ride.reverse();
                }
                let down = ride.iter().rposition(|&p| w.walk.level_at_node(p) > 0.0).unwrap();
                if ride[down + 1].x * end < 0.0 || ride[down].x.abs() > 60.0 {
                    continue;
                }
                seen += 1;
                let on = &ride[down + 1..];
                assert!(on.windows(2).all(|l| (l[1].x - l[0].x) * end.signum() > -0.5), "from the stairs' foot on, never back: {on:?}");
            }
        }
    }
    assert!(seen >= 2, "rides that pass a stairs' foot: {seen}");
}
