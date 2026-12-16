//! [r23-roads] Routes by travel time (GAP-1) and main-road priority at
//! junctions without signals (GAP-6).

use super::*;
use crate::junctions::{ApproachPriority, JunctionSettings, SignalMode};

/// A street east-west through (-300,0) and (300,0), and a one-way
/// three-lane highway eastbound looping south between those two points:
/// 683 m against the street's 600 m, at nearly twice the limit.
fn street_and_highway() -> RoadNetwork {
    let mut net = RoadNetwork::default();
    net.add_polyline(&[Vec2::new(-500.0, 0.0), Vec2::new(-300.0, 0.0)], 1, 1);
    net.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    net.add_polyline(&[Vec2::new(300.0, 0.0), Vec2::new(500.0, 0.0)], 1, 1);
    net.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(-200.0, -100.0), Vec2::new(200.0, -100.0), Vec2::new(300.0, 0.0)], 3, 0);
    net
}

fn controls_at(t: &Traffic, roads: &RoadNetwork, at: Vec2) -> Vec<(Vec2, Control)> {
    let k = t.net.intersection_at(roads, at).expect("junction");
    let node = t.net.intersections[k].node;
    t.net.approaches.iter().filter(|a| a.node == node).map(|a| (roads.away_dir(a.segment, node), a.control)).collect()
}

fn control_from(c: &[(Vec2, Control)], dir: Vec2) -> Control {
    c.iter().find(|(d, _)| d.dot(dir) > 0.9).map(|(_, c)| *c).expect("approach")
}

#[test]
fn routes_take_the_faster_road_not_the_shorter_one() {
    let roads = street_and_highway();
    assert!(roads.segments.iter().any(|s| s.alive && s.is_highway()), "the loop is a highway");
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let (route, _, _) = t.net.find_route(roads.nearest_street(Vec2::new(-450.0, 0.0)).unwrap().0, Vec2::new(-450.0, 0.0), roads.nearest_street(Vec2::new(450.0, 0.0)).unwrap().0, Vec2::new(450.0, 0.0)).expect("route");
    let on_highway = route.iter().any(|&l| t.net.lanes[l as usize].highway);
    let metres: f32 = route.iter().map(|&l| t.net.lanes[l as usize].length).sum();
    assert!(on_highway, "the quicker way round by the highway ({metres:.0} m)");
    // The heuristic stays admissible: no step costs less than its crow
    // line at the top limit.
    let top = t.net.lanes.iter().map(|l| l.speed_limit).fold(0.0, f32::max);
    for l in &t.net.lanes {
        assert!(t.net.drive_cost(l, l.length) + 1e-3 >= l.start().distance(l.end()) * ROAD_SPEED / top);
    }
}

#[test]
fn junction_waits_cost_time_in_the_search() {
    let roads = avenue_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    t.set_junction_rule(&roads, JunctionSettings { signal: SignalMode::Unsignalised, ..JunctionSettings::new(Vec2::ZERO) });
    let k = t.net.intersection_at(&roads, Vec2::ZERO).unwrap();
    let cost_from = |t: &Traffic, from: LaneId| {
        let l = &t.net.lanes[from as usize];
        let conn = l.next.iter().copied().find(|&c| t.net.lanes[c as usize].turn == 0).expect("straight on");
        t.net.junction_cost(l, conn)
    };
    let avenue = roads.nearest_street(Vec2::new(-200.0, 0.0)).unwrap().0;
    let street = roads.nearest_street(Vec2::new(0.0, -200.0)).unwrap().0;
    let a = lane_of(&t, avenue, Vec2::X, 1);
    let s = lane_of(&t, street, Vec2::Y, 0);
    assert_eq!(cost_from(&t, a), 0.0, "straight along the main road: no wait");
    assert!((cost_from(&t, s) - GIVE_WAY_DELAY * ROAD_SPEED).abs() < 1e-3, "the side road gives way");
    // With signals both wait.
    t.set_junction_rule(&roads, JunctionSettings { signal: SignalMode::Signals, ..JunctionSettings::new(Vec2::ZERO) });
    assert!(t.net.intersections[k].signalized);
    assert!(cost_from(&t, a) > 0.0 && (cost_from(&t, a) - cost_from(&t, s)).abs() < 1e-3);
}

#[test]
fn the_bigger_road_is_the_main_road_and_rules_override_it() {
    let roads = avenue_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    t.set_junction_rule(&roads, JunctionSettings { signal: SignalMode::Unsignalised, ..JunctionSettings::new(Vec2::ZERO) });
    let c = controls_at(&t, &roads, Vec2::ZERO);
    assert_eq!(control_from(&c, Vec2::X), Control::Major);
    assert_eq!(control_from(&c, -Vec2::X), Control::Major);
    assert_eq!(control_from(&c, Vec2::Y), Control::GiveWay);
    assert_eq!(control_from(&c, -Vec2::Y), Control::GiveWay);
    // One street approach made a stop: the other keeps giving way.
    let mut rule = JunctionSettings { signal: SignalMode::Unsignalised, ..JunctionSettings::new(Vec2::ZERO) };
    rule.set_priority(Vec2::Y, ApproachPriority::Stop);
    t.set_junction_rule(&roads, rule.clone());
    let c = controls_at(&t, &roads, Vec2::ZERO);
    assert_eq!(control_from(&c, Vec2::Y), Control::Stop);
    assert_eq!(control_from(&c, -Vec2::Y), Control::GiveWay);
    assert_eq!(control_from(&c, Vec2::X), Control::Major);
    // An all-way stop.
    rule.all_way_stop = true;
    t.set_junction_rule(&roads, rule);
    assert!(controls_at(&t, &roads, Vec2::ZERO).iter().all(|(_, c)| *c == Control::Stop));
    // Kept through a rebuild of the lanes.
    t.rebuild(&roads);
    assert!(controls_at(&t, &roads, Vec2::ZERO).iter().all(|(_, c)| *c == Control::Stop));
    // [r23-roads review] A main road named on the street: the avenue
    // (the roads' own main road) gives way now; no two crossing main roads.
    let mut rule = JunctionSettings { signal: SignalMode::Unsignalised, ..JunctionSettings::new(Vec2::ZERO) };
    rule.set_priority(Vec2::Y, ApproachPriority::Priority);
    rule.set_priority(-Vec2::Y, ApproachPriority::Priority);
    t.set_junction_rule(&roads, rule);
    let c = controls_at(&t, &roads, Vec2::ZERO);
    assert_eq!(control_from(&c, Vec2::Y), Control::Major);
    assert_eq!(control_from(&c, -Vec2::Y), Control::Major);
    assert_eq!(control_from(&c, Vec2::X), Control::GiveWay);
    assert_eq!(control_from(&c, -Vec2::X), Control::GiveWay);
    // Equal streets: first come; a give way on one makes the straightest
    // pair of the rest the main road, and the last one gives way too.
    let roads = street_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    let mut rule = JunctionSettings { signal: SignalMode::Unsignalised, ..JunctionSettings::new(Vec2::ZERO) };
    t.set_junction_rule(&roads, rule.clone());
    assert!(controls_at(&t, &roads, Vec2::ZERO).iter().all(|(_, c)| *c == Control::Open));
    rule.set_priority(-Vec2::Y, ApproachPriority::GiveWay);
    t.set_junction_rule(&roads, rule);
    let c = controls_at(&t, &roads, Vec2::ZERO);
    assert_eq!(control_from(&c, -Vec2::Y), Control::GiveWay);
    assert_eq!(control_from(&c, Vec2::Y), Control::GiveWay);
    assert_eq!(control_from(&c, Vec2::X), Control::Major);
    assert_eq!(control_from(&c, -Vec2::X), Control::Major);
    assert_eq!(c.iter().filter(|(_, c)| *c == Control::Major).count(), 2);
}

#[test]
fn an_old_junction_rule_loads_without_the_new_fields() {
    let r: JunctionSettings = ron::from_str("(at: (1.0, 2.0), signal: Unsignalised)").expect("old rule");
    assert!(r.priority.is_empty() && !r.all_way_stop);
    let mut r2 = r.clone();
    r2.set_priority(Vec2::X, ApproachPriority::Priority);
    let back: JunctionSettings = ron::from_str(&ron::to_string(&r2).unwrap()).unwrap();
    assert_eq!(back, r2);
    assert_eq!(ron::to_string(&r).unwrap().contains("priority"), false, "nothing written when unset");
}

/// A car on the side road at the line and a car coming along the avenue:
/// the side-road car lets it by; the avenue car never yields.
#[test]
fn the_side_road_gives_way_to_the_main_road() {
    let roads = avenue_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    t.set_junction_rule(&roads, JunctionSettings { signal: SignalMode::Unsignalised, ..JunctionSettings::new(Vec2::ZERO) });
    let w = LANE_WIDTH;
    let side = send(&mut t, &roads, Vec2::new(-0.5 * w, -25.0), Vec2::new(-0.5 * w, 300.0));
    let main = send(&mut t, &roads, Vec2::new(-90.0, 1.5 * w), Vec2::new(300.0, 1.5 * w));
    t.cars[main].v = ROAD_SPEED * 0.9;
    let (mut side_yielded, mut main_yielded) = (false, false);
    let (mut main_through, mut side_through) = (None, None);
    for step in 0..60 {
        let arrived = t.step(0.5, 2);
        if let Some(c) = t.cars.get(side) {
            side_yielded |= c.wait == Wait::Yield;
            if side_through.is_none() && c.pos.y > 0.0 {
                side_through = Some(step);
            }
        }
        if let Some(c) = t.cars.get(main) {
            main_yielded |= c.wait == Wait::Yield;
            if main_through.is_none() && c.pos.x > 0.0 {
                main_through = Some(step);
            }
        }
        for id in arrived {
            t.remove_car(id);
        }
    }
    assert!(side_yielded, "the side road gave way");
    assert!(!main_yielded, "the main road did not");
    let (m, s) = (main_through.expect("main car through"), side_through.expect("side car through after"));
    assert!(m < s, "main road first ({m} < {s})");
}

/// At an all-way stop a lone car still stops at the line.
#[test]
fn a_stop_sign_is_stopped_at() {
    let roads = street_cross();
    let mut t = Traffic::default();
    t.rebuild(&roads);
    t.set_junction_rule(&roads, JunctionSettings { signal: SignalMode::Unsignalised, all_way_stop: true, ..JunctionSettings::new(Vec2::ZERO) });
    let w = LANE_WIDTH;
    let car = send(&mut t, &roads, Vec2::new(-120.0, 0.5 * w), Vec2::new(300.0, 0.5 * w));
    let mut stood = false;
    let mut through = false;
    for _ in 0..120 {
        t.step(0.5, 2);
        let Some(c) = t.cars.get(car) else { break };
        if c.pos.x < -2.0 && c.pos.x > -25.0 && c.v < 0.3 {
            stood = true;
        }
        if c.pos.x > 5.0 {
            through = true;
            break;
        }
    }
    assert!(stood && through, "stood at the line ({stood}), then went on ({through})");
}
