use super::*;
use crate::mind::IdleMind;
use crate::crossing_rule::Control;
use crate::pedestrians::CAUTIOUS;
use crate::world::test_util::more_people;

fn square(x0: f32, y0: f32, size: f32) -> Vec<Vec2> {
    vec![Vec2::new(x0, y0), Vec2::new(x0 + size, y0), Vec2::new(x0 + size, y0 + size), Vec2::new(x0, y0 + size)]
}

pub(super) fn run(w: &mut World, ticks: usize) {
    let mut minds = IdleMind;
    for _ in 0..ticks {
        w.tick(&mut minds);
    }
}

/// A signalised crossroads with a few homes, everyone indoors and
/// deciding nothing, so only the riders we set off move.
pub(super) fn town() -> World {
    town_with(&[])
}

/// `town` with extra arms from the junction out to each of `arms`.
fn town_with(arms: &[Vec2]) -> World {
    let mut roads = vec![(vec![Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1), (vec![Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1)];
    roads.extend(arms.iter().map(|&a| (vec![Vec2::ZERO, a], 1, 1)));
    town_of(&roads)
}

/// `town` on these roads (points, lanes forward, lanes back).
fn town_of(roads: &[(Vec<Vec2>, u8, u8)]) -> World {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    for (pts, f, b) in roads {
        w.add_road(pts, *f, *b);
    }
    w.add_zone(square(10.0, 10.0, 180.0), LandUse::Residential);
    run(&mut w, 8 * 60);
    let sites: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
    for id in sites {
        w.finish_construction(id);
    }
    let mut guard = 0;
    while w.citizens.len() < 4 && guard < 24 {
        run(&mut w, 60);
        guard += 1;
    }
    assert!(w.citizens.len() >= 4, "people moved in: {}", w.citizens.len());
    for c in w.citizens.values_mut() {
        if let Some(h) = c.home {
            c.activity = Activity::AtHome;
            c.inside = Some(h);
        }
        c.next_decision_tick = u64::MAX;
    }
    run(&mut w, 1);
    w
}

fn seeds(f: impl Fn(f32, f32) -> bool, n: usize) -> Vec<u64> {
    (1u64..)
        .filter(|&s| {
            let (c, h) = driver_traits(s);
            f(c, h)
        })
        .take(n)
        .collect()
}

/// A signalised crosswalk across an arm of the crossroads: crossing,
/// intersection, approach, the junction's centre, and the unit vector
/// from the junction out along the arm.
pub(super) fn arm(w: &World) -> (u32, usize, usize, Vec2, Vec2) {
    let (cr, info) = w.peds.crossings.iter().enumerate().find(|(_, i)| i.signal.is_some()).expect("a signalised crosswalk");
    let (k, ap) = info.signal.unwrap();
    let c = &w.walk.crossings[cr];
    let centre = w.roads.node(c.node.unwrap()).pos;
    let out = (c.mid - centre).normalize();
    (cr as u32, k as usize, ap as usize, centre, out)
}

/// A bike path on the shoulder along the arm: `from` metres out to
/// `to` metres out (negative: past the junction), riding toward `to`.
pub(super) fn shoulder(w: &World, centre: Vec2, out: Vec2, from: f32, to: f32) -> Vec<Vec2> {
    let d = if to < from { -out } else { out };
    let right = Vec2::new(-d.y, d.x);
    let sid = w.walk.crossings.iter().find(|c| c.node.is_some_and(|n| w.roads.node(n).pos.distance(centre) < 1.0) && (c.mid - centre).normalize().dot(out) > 0.9).map(|c| c.segment).unwrap();
    let off = right * (w.roads.segment(sid).half_width() - crate::roads::SHOULDER * 0.5);
    vec![centre + out * from + off, centre + out * to + off]
}

pub(super) fn rider(w: &mut World, id: CitizenId, seed: u64, path: Vec<Vec2>) {
    w.peds.riders.remove(&id);
    let c = &mut w.citizens[id];
    c.seed = seed;
    c.age = 30;
    c.drunk = 0.0;
    c.inside = None;
    c.mode = TravelMode::Bike;
    c.pos = path[0];
    c.prev_pos = path[0];
    c.activity = Activity::Traveling { to: None, purpose: Purpose::Wander, path, idx: 0 };
    c.next_decision_tick = u64::MAX;
}

/// Run until the approach has just turned red.
pub(super) fn until_red(w: &mut World, k: usize, ap: usize) {
    let mut guard = 0;
    while !w.approach_green(k, ap) && guard < 400 {
        run(w, 1);
        guard += 1;
    }
    while w.approach_green(k, ap) && guard < 800 {
        run(w, 1);
        guard += 1;
    }
    assert!(!w.approach_green(k, ap), "the light turned red");
}

/// [r27-walkjam] `walker` out on crossing `cr` at `at` (stepped onto
/// it, standing still there), as last tick's occupants say.
fn on_crosswalk(w: &mut World, walker: CitizenId, cr: u32, at: Vec2) {
    let c = &mut w.citizens[walker];
    c.mode = TravelMode::Walk;
    c.pos = at;
    c.prev_pos = at;
    w.peds.walkers.insert(walker, crate::pedestrians::Walker { crossing: Some((cr, 1)), ..Default::default() });
    w.peds.occupants = vec![(cr, walker)];
}

/// Where a rider on `path` (a straight shoulder line) meets crossing `cr`.
fn meets(w: &World, path: &[Vec2], cr: u32) -> Vec2 {
    let c = &w.walk.crossings[cr as usize];
    let (a, b) = (w.walk.nodes[c.a as usize].pos, w.walk.nodes[c.b as usize].pos);
    let d = (path[1] - path[0]).normalize();
    let t = ray_hits(path[0], d, 1000.0, a, b).expect("the ride meets the crosswalk");
    path[0] + d * t
}

/// How far out along the arm a point is.
pub(super) fn out_of(p: Vec2, centre: Vec2, out: Vec2) -> f32 {
    (p - centre).dot(out)
}

#[test]
fn a_cyclist_stops_at_the_red_before_the_crosswalk_and_goes_on_green() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    until_red(&mut w, k, ap);
    let id = w.citizens.keys().next().unwrap();
    let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0, -80.0);
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
    let (mut waited, mut passed_on) = (0, None);
    for _ in 0..300 {
        let green_before = w.approach_green(k, ap);
        run(&mut w, 1);
        let at = out_of(w.citizens[id].pos, centre, out);
        if w.peds.riders.get(&id).is_some_and(|r| r.waiting.is_some()) {
            waited += 1;
            assert!(at > mid_out + CROSSWALK_HALF, "waits short of the zebra: {at} m out, zebra at {mid_out}");
        }
        if passed_on.is_none() && at < mid_out {
            passed_on = Some(green_before || w.approach_green(k, ap));
        }
        if !matches!(w.citizens[id].activity, Activity::Traveling { .. }) {
            break;
        }
    }
    assert!(waited >= 1, "had to wait at the red");
    assert_eq!(passed_on, Some(true), "went over on the green");
    assert_eq!(w.peds.red_lights_run_total, 0, "a cautious rider never runs the red");
    assert!(!matches!(w.citizens[id].activity, Activity::Traveling { .. }), "arrived");
}

/// [r14-photofix] Three riders setting off together on one path (a
/// household, a shop trip) rode on inside each other on one exact
/// point, and riders meeting at a red light all stopped on its line
/// (photo report 2026-11-22, finding 2). Now they queue a bike's length
/// apart, leave one after another and keep the gap.
#[test]
fn cyclists_on_one_path_keep_a_gap_and_queue_at_the_red() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    until_red(&mut w, k, ap);
    let ids: Vec<CitizenId> = w.citizens.keys().take(3).collect();
    let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0, -80.0);
    let cautious = seeds(|c, _| c > 0.85, 3);
    for (n, &id) in ids.iter().enumerate() {
        rider(&mut w, id, cautious[n], path.clone());
    }
    // [r18-motion] Of two in one place abreast (`bike_slot`).
    let apart = |w: &World| {
        let riding: Vec<(Vec2, u8)> = ids.iter().filter(|&&id| w.citizens[id].activity.is_traveling()).map(|&id| (w.citizens[id].pos, w.rider_slot(id))).collect();
        let mut least = f32::MAX;
        for i in 0..riding.len() {
            for j in i + 1..riding.len() {
                if riding[i].1 == riding[j].1 {
                    least = least.min(riding[i].0.distance(riding[j].0));
                }
            }
        }
        least
    };
    // Set down on one point at the line, they wait there through the
    // red; once they have pulled apart they keep the gap.
    let (mut queued, mut spread) = (false, false);
    for t in 0..400 {
        run(&mut w, 1);
        if spread {
            assert!(apart(&w) >= FOLLOW_GAP - 0.05, "tick {t}: two riders {} m apart", apart(&w));
        }
        spread |= apart(&w) >= FOLLOW_GAP - 0.05;
        if ids.iter().all(|&id| w.citizens[id].activity.is_traveling() && w.citizens[id].pos.distance(w.citizens[id].prev_pos) < 0.01) {
            queued = true;
        }
        if ids.iter().all(|&id| !w.citizens[id].activity.is_traveling()) {
            break;
        }
    }
    assert!(queued, "all three stood in a queue at the red");
    assert!(spread, "they pulled apart");
    assert!(ids.iter().all(|&id| !w.citizens[id].activity.is_traveling()), "all three got there");
}

/// [r18-motion] A column of riders a gap apart rides on together,
/// whichever of them the tick moves first. Measured from where the one
/// ahead stood, the riders behind one not yet moved stood "held" until
/// their patience ran out and then rode through each other: Harvey's
/// bike jams of 2026-11-26 (columns of a hundred standing in pulses).
#[test]
fn a_column_of_riders_rides_on_together_whoever_moves_first() {
    let mut w = town();
    let (_, _, _, centre, out) = arm(&w);
    let ids: Vec<CitizenId> = w.citizens.keys().take(4).collect();
    let path = shoulder(&w, centre, out, 60.0, 290.0);
    let dir = (path[1] - path[0]).normalize();
    let cautious = seeds(|c, _| c > 0.5, 4);
    // The first id (moved first each tick) at the back.
    for (n, &id) in ids.iter().enumerate() {
        let start = path[0] + dir * (n as f32 * (FOLLOW_GAP + 0.2));
        rider(&mut w, id, cautious[n], vec![start, path[1]]);
    }
    let speed = w.config.bike_speed;
    run(&mut w, 1);
    // Over five ticks every rider of the column keeps going: none
    // stands while those ahead ride on (before, each stood "held"
    // for six ticks behind one not yet moved).
    let start: Vec<Vec2> = ids.iter().map(|&id| w.citizens[id].pos).collect();
    for t in 0..5 {
        run(&mut w, 1);
        for &id in &ids {
            let c = &w.citizens[id];
            assert!(c.pos.distance(c.prev_pos) > 0.5, "tick {t}: {id:?} stood");
        }
    }
    for (k, &id) in ids.iter().enumerate() {
        let rode = w.citizens[id].pos.distance(start[k]);
        assert!(rode > speed * 5.0 * 0.6, "{id:?} rode {rode} m in five ticks");
    }
    let mut least = f32::MAX;
    for i in 0..ids.len() {
        for j in i + 1..ids.len() {
            if w.rider_slot(ids[i]) == w.rider_slot(ids[j]) {
                least = least.min(w.citizens[ids[i]].pos.distance(w.citizens[ids[j]].pos));
            }
        }
    }
    assert!(least >= FOLLOW_GAP - 0.05, "kept the gap: {least} m");
}

/// [r4-hunger] Coming into a signalised junction along a one-way
/// street out of it (on its pavement), no light faces the rider: no
/// lane comes in that way and no phase serves it. They used to wait for
/// that arm's green, which never comes; 2,200 riders stood at such a T
/// in Harvey's day-62 city until they starved and left. Now they go in
/// a gap in the cross traffic.
#[test]
fn a_cyclist_coming_in_against_a_one_way_is_not_held_for_good() {
    let mut w = town_of(&[
        (vec![Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1),
        (vec![Vec2::new(0.0, -300.0), Vec2::ZERO], 1, 1),
        (vec![Vec2::ZERO, Vec2::new(0.0, 300.0)], 1, 0),
    ]);
    let (cr, k, ap) = w
        .peds
        .crossings
        .iter()
        .enumerate()
        .find_map(|(cr, i)| i.signal.filter(|&(k, ap)| w.approach_unlit(k as usize, ap as usize)).map(|(k, ap)| (cr as u32, k as usize, ap as usize)))
        .expect("a signalised junction with an arm no light faces (the one-way out)");
    assert!(!(0..400).any(|_| {
        run(&mut w, 1);
        w.approach_green(k, ap)
    }), "that arm is never green");
    let c = &w.walk.crossings[cr as usize];
    let centre = w.roads.node(c.node.unwrap()).pos;
    let out = (c.mid - centre).normalize();
    let mid_out = out_of(c.mid, centre, out);
    let id = w.citizens.keys().next().unwrap();
    let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0, -80.0);
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
    for _ in 0..600 {
        run(&mut w, 1);
        if !matches!(w.citizens[id].activity, Activity::Traveling { .. }) {
            break;
        }
    }
    assert!(out_of(w.citizens[id].pos, centre, out) < -60.0 || !matches!(w.citizens[id].activity, Activity::Traveling { .. }), "rode through the junction: {} m out", out_of(w.citizens[id].pos, centre, out));
    assert_eq!(w.peds.red_lights_run_total, 0, "and ran no light doing it");
}

#[test]
fn a_cyclist_gives_way_to_a_walker_on_the_crosswalk() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    // Leaving the junction along this arm (no light applies that way):
    // over the zebra while someone is on it.
    let mut ids = w.citizens.keys();
    let (id, walker) = (ids.next().unwrap(), ids.next().unwrap());
    let _ = (k, ap);
    let path = shoulder(&w, centre, out, mid_out - 6.0, mid_out + 60.0);
    let at = meets(&w, &path, cr);
    rider(&mut w, id, seeds(|c, _| c < 0.1, 1)[0], path);
    for _ in 0..4 {
        on_crosswalk(&mut w, walker, cr, at);
        run(&mut w, 1);
        let at = out_of(w.citizens[id].pos, centre, out);
        assert!(at < mid_out - CROSSWALK_HALF, "held short of the occupied zebra: {at} m out, zebra at {mid_out}");
    }
    run(&mut w, 3);
    assert!(out_of(w.citizens[id].pos, centre, out) > mid_out + CROSSWALK_HALF || !matches!(w.citizens[id].activity, Activity::Traveling { .. }), "rode on once the zebra was clear");
}

/// [r27-walkjam] Riding along the street over a crosswalk, a rider
/// gives way to someone out on it in the rider's own way, not to people
/// across the street at its far end, nor to those waiting at its kerb:
/// a zebra over Signal Circus (eight lanes) always had someone on it,
/// and 99 riders stood behind it on Harvey's DC2.
#[test]
fn a_cyclist_rides_on_past_walkers_out_of_its_way() {
    let mut w = town();
    let (cr, _, _, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    let mut ids = w.citizens.keys();
    let (id, walker) = (ids.next().unwrap(), ids.next().unwrap());
    let path = shoulder(&w, centre, out, mid_out - 6.0, mid_out + 60.0);
    let at = meets(&w, &path, cr);
    // The far end of the crosswalk: the other side of the street.
    let c = &w.walk.crossings[cr as usize];
    let (a, b) = (w.walk.nodes[c.a as usize].pos, w.walk.nodes[c.b as usize].pos);
    let far = if a.distance(at) > b.distance(at) { a } else { b };
    assert!(far.distance(at) > YIELD_REACH + 1.0, "a crosswalk wider than a lane: {}", far.distance(at));
    rider(&mut w, id, seeds(|c, _| c < 0.1, 1)[0], path.clone());
    for _ in 0..3 {
        on_crosswalk(&mut w, walker, cr, far);
        run(&mut w, 1);
    }
    assert!(out_of(w.citizens[id].pos, centre, out) > mid_out + CROSSWALK_HALF, "rode on past the walker across the street");
    // One waiting at the kerb right beside the ride is not in the road.
    rider(&mut w, id, seeds(|c, _| c < 0.1, 1)[0], path);
    for _ in 0..3 {
        on_crosswalk(&mut w, walker, cr, at);
        w.peds.walkers.insert(walker, crate::pedestrians::Walker { waiting: Some((cr, 1, 0)), ..Default::default() });
        run(&mut w, 1);
    }
    assert!(out_of(w.citizens[id].pos, centre, out) > mid_out + CROSSWALK_HALF, "rode on past one waiting at the kerb");
}

/// [r27-walkjam] Riders queued on one point at a crosswalk someone
/// stays on keep counting their wait while one in front of them is the
/// one held: each goes through after `RIDER_YIELD_PATIENCE_TICKS`, not one in turn
/// for good. Cleared every tick a rider was held by another on the
/// same point, no rider at the zebra over Signal Circus ever went.
#[test]
fn riders_stacked_at_a_busy_crosswalk_all_get_through() {
    let mut w = town();
    let (cr, _, _, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    let ids: Vec<CitizenId> = w.citizens.keys().take(4).collect();
    assert_eq!(ids.len(), 4);
    let walker = ids[3];
    let path = shoulder(&w, centre, out, mid_out - 6.0, mid_out + 60.0);
    let at = meets(&w, &path, cr);
    for (k, &id) in ids[..3].iter().enumerate() {
        rider(&mut w, id, seeds(|c, _| c < 0.1, 3)[k], path.clone());
    }
    let mut through = 0;
    for t in 0..40u64 {
        on_crosswalk(&mut w, walker, cr, at);
        run(&mut w, 1);
        through = ids[..3].iter().filter(|&&id| out_of(w.citizens[id].pos, centre, out) > mid_out + CROSSWALK_HALF || !matches!(w.citizens[id].activity, Activity::Traveling { .. })).count();
        if through == 3 {
            assert!(t >= RIDER_YIELD_PATIENCE_TICKS - 1, "gave way first ({t} ticks)");
            break;
        }
    }
    assert_eq!(through, 3, "all three riders got past the walker standing on the crosswalk");
}

/// [r27-walkjam] A rider waiting at a crosswalk who is held a tick by
/// another that came up onto the same point (a lower id goes first)
/// keeps its wait: on Harvey's DC2 each newcomer at the zebra over
/// Signal Circus wiped the wait of the one before, none reached
/// `RIDER_YIELD_PATIENCE_TICKS`, and the queue behind grew to 99.
#[test]
fn a_rider_held_at_the_stop_keeps_its_wait() {
    let mut w = town();
    let (cr, _, _, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    let mut ids: Vec<CitizenId> = w.citizens.keys().take(3).collect();
    ids.sort();
    let (low, high, walker) = (ids[0], ids[1], ids[2]);
    let path = shoulder(&w, centre, out, mid_out - 6.0, mid_out + 60.0);
    let at = meets(&w, &path, cr);
    let dir = (path[1] - path[0]).normalize();
    let stop = at - dir * (CROSSWALK_HALF + STOP_SHORT);
    let tick = w.clock.tick;
    for (id, k) in [(high, 1u64), (low, 2)] {
        rider(&mut w, id, seeds(|c, _| c < 0.1, 2)[k as usize - 1], vec![stop, path[1]]);
    }
    // Both on the stop point, in one place abreast; the higher id has
    // waited three ticks, the lower one has just come up.
    let lane_low = 0;
    let lane_high = bike_slot(low, 0) ^ bike_slot(high, 0);
    w.peds.riders.insert(high, Rider { waiting: Some((cr, tick - 3)), lane: lane_high, ..Default::default() });
    w.peds.riders.insert(low, Rider { waiting: Some((cr, tick)), lane: lane_low, queue: 0, ..Default::default() });
    assert_eq!(w.rider_slot(low), w.rider_slot(high));
    on_crosswalk(&mut w, walker, cr, at);
    run(&mut w, 1);
    let r = w.peds.riders[&high];
    assert_eq!(r.waiting.map(|x| x.1), Some(tick - 3), "kept its wait: {r:?}");
}

/// [r27-walkjam] A rider crossing a street on a footpath's line does not
/// stop at a closed crosswalk laid beside an open one (a footbridge's
/// old crosswalk 2 m from the new): a driver standing there for the
/// riders on the open one is no reason to hold back in the road before
/// it. At Harvey's DC2 (-5,624) 140 bikes stood so, and the cars.
#[test]
fn a_rider_crossing_ignores_a_closed_twin_crosswalk() {
    let mut w = town();
    let (cr, _, _, _, _) = arm(&w);
    let open = w.walk.crossings[cr as usize].clone();
    let (s0, s1) = w.roads.segment_points(open.segment);
    let along = (s1 - s0).normalize();
    let mut twin = open.clone();
    twin.closed = true;
    twin.mid += along * 2.0;
    w.walk.crossings.push(twin);
    let twin_cr = (w.walk.crossings.len() - 1) as u32;
    w.refresh_crossings_now();
    // A car before the crosswalks, standing for good, held by the twin.
    let (l, s) = w.peds.crossings[twin_cr as usize].lanes[0];
    let driver = w.citizens.keys().next().unwrap();
    let car = w.traffic.spawn_car(driver, None, vec![l], (s - 5.0).max(0.0), s + 20.0, 0);
    {
        let c = &mut w.traffic.cars[car];
        c.v = 0.0;
        c.stalled = 900.0;
        c.wait = crate::traffic::Wait::Yield;
        c.reason = crate::traffic::StopReason::Pedestrians { crossing: Some(twin_cr) };
    }
    let mut holds = std::collections::BTreeMap::new();
    holds.insert(l, vec![crate::traffic::Hold { s: s - 1.0, depth: 4.0, crossing: twin_cr }]);
    w.traffic.peds.holds = holds;
    assert!(w.driver_held_by_crossing_for(twin_cr, crate::crossing_rule::ZEBRA_PATIENCE_S), "the twin holds the driver");
    // A rider about to cross the street on the open crosswalk's line.
    let (a, b) = (w.walk.nodes[open.a as usize].pos, w.walk.nodes[open.b as usize].pos);
    let dir = (b - a).normalize();
    let id = w.citizens.keys().nth(1).unwrap();
    let mut r = crate::pedestrians::Rider::default();
    let pos = a - dir * 1.5;
    let mut feet = w.feet_begin();
    let stop = w.rider_stop(id, &mut r, pos, dir, 10.0, false, &[pos - dir * 20.0, b + dir * 20.0], 1, &mut feet).map(|s| s.cr);
    assert_ne!(stop, Some(twin_cr), "no stop for the closed twin (the open one's light may stop it)");
}

/// [walk-networks] A rider gives way to people on a crossing, not to
/// another bike standing on it: two bikes each waiting for the other's
/// crossing locked a roundabout in Harvey's city for days.
#[test]
fn a_cyclist_does_not_wait_for_another_bike_on_the_crosswalk() {
    let mut w = town();
    let (cr, _, _, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    let mut ids = w.citizens.keys();
    let (id, other) = (ids.next().unwrap(), ids.next().unwrap());
    let path = shoulder(&w, centre, out, mid_out - 6.0, mid_out + 60.0);
    rider(&mut w, id, seeds(|c, _| c < 0.1, 1)[0], path);
    // The other is a cyclist standing on the zebra.
    let at = w.walk.crossings[cr as usize].mid;
    {
        let o = &mut w.citizens[other];
        o.mode = TravelMode::Bike;
        o.inside = None;
        o.pos = at;
        o.prev_pos = at;
        o.activity = Activity::Traveling { to: None, purpose: Purpose::Wander, path: vec![at], idx: 0 };
    }
    let mut passed = false;
    for _ in 0..6 {
        w.peds.occupants = vec![(cr, other)];
        w.citizens[other].mode = TravelMode::Bike;
        run(&mut w, 1);
        passed |= out_of(w.citizens[id].pos, centre, out) > mid_out + CROSSWALK_HALF || !matches!(w.citizens[id].activity, Activity::Traveling { .. });
    }
    assert!(passed, "rode over a zebra only a bike stood on");
}

/// [review] At a five-arm junction a neighbouring arm's crosswalk lies
/// within 45 degrees of a rider coming in; the rider obeyed both lights,
/// which are never green together, and waited for good (a thousand
/// riders held at one junction starved and left town).
#[test]
fn a_cyclist_gets_through_a_five_arm_junction_from_every_arm() {
    let diag = Vec2::from_angle(35f32.to_radians()) * 300.0;
    let mut w = town_with(&[diag]);
    let node = w.walk.crossings.iter().filter_map(|c| c.node).find(|n| w.roads.node(*n).pos.length() < 1.0).expect("the junction");
    let centre = w.roads.node(node).pos;
    let arms: Vec<(u32, Vec2)> = w.walk.crossings.iter().enumerate().filter(|(i, c)| c.node == Some(node) && w.peds.crossings.get(*i).is_some_and(|x| x.signal.is_some())).map(|(i, c)| (i as u32, (c.mid - centre).normalize())).collect();
    assert_eq!(arms.len(), 5, "five signalised crosswalks");
    let id = w.citizens.keys().next().unwrap();
    let seed = seeds(|c, _| c > CAUTIOUS, 1)[0];
    for (cr, out) in arms {
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        // In along this arm and straight on past the centre.
        let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0, -12.0);
        rider(&mut w, id, seed, path);
        let mut ticks = 0;
        while matches!(w.citizens[id].activity, Activity::Traveling { .. }) && ticks < 600 {
            run(&mut w, 1);
            ticks += 1;
        }
        assert!(!matches!(w.citizens[id].activity, Activity::Traveling { .. }), "a rider in along {out:?} got through within ten minutes (held at {:?})", w.citizens[id].pos);
        w.citizens[id].activity = Activity::Idle;
    }
    assert_eq!(w.peds.red_lights_run_total, 0, "lawfully");
}

#[test]
fn cautious_cyclists_never_run_reds_and_rebels_sometimes_do() {
    let trials = |seeds: &[u64]| {
        let mut w = town();
        let (cr, k, ap, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        let id = w.citizens.keys().next().unwrap();
        for &seed in seeds {
            until_red(&mut w, k, ap);
            let path = shoulder(&w, centre, out, mid_out + 8.0, -80.0);
    rider(&mut w, id, seed, path);
            run(&mut w, 3);
            w.citizens[id].activity = Activity::Idle;
            w.peds.riders.remove(&id);
        }
        w.peds.red_lights_run_total
    };
    assert_eq!(trials(&seeds(|c, _| c > CAUTIOUS, 20)), 0, "the cautious wait");
    // [r27-crossings] Cyclists obey the signals: running a red is a
    // rare offence (Harvey's DC2: 2,193 a day before).
    let bold = trials(&seeds(|c, h| c < 0.15 && h > 0.8, 30));
    assert!(bold <= 2, "even rebels all but never run a red: {bold} of 30");
}

/// [r27-crossings] Flag 19: once inside a junction a rider clears it.
/// Set down in the middle of the crossroads heading for an arm whose
/// approach is red, it rides out, never waiting inside.
#[test]
fn a_cyclist_inside_a_junction_clears_it_on_a_red() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    until_red(&mut w, k, ap);
    let id = w.citizens.keys().next().unwrap();
    // From just past the middle out over this arm's crosswalk (the
    // shoulder line, riding out: the arm's light faces riders coming in,
    // so this is a rider who came in on another arm's green).
    let mut path = shoulder(&w, centre, -out, -2.0, -(mid_out + 30.0));
    path[0] = centre + (path[0] - centre) * 0.3;
    assert!(w.in_junction_box(path[0]), "set down inside the junction");
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
    for t in 0..6 {
        run(&mut w, 1);
        let c = &w.citizens[id];
        if !c.activity.is_traveling() {
            break;
        }
        assert!(!(w.in_junction_box(c.pos) && c.pos.distance(c.prev_pos) < 0.01), "tick {t}: stood inside the junction at {:?}", c.pos);
    }
}

/// [r27-crossings] Inside a junction a rider riding out over an arm's
/// crosswalk still gives way to a walker in its path there (it rode
/// through them after one tick before).
#[test]
fn a_cyclist_leaving_a_junction_gives_way_to_a_walker_in_its_path() {
    let mut w = town();
    let (cr, _, _, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    let mut ids = w.citizens.keys();
    let (id, walker) = (ids.next().unwrap(), ids.next().unwrap());
    let mut path = shoulder(&w, centre, out, 1.0, mid_out + 60.0);
    path[0] = centre + (path[0] - centre) * 0.5;
    assert!(w.in_junction_box(path[0]), "set down inside the junction");
    let at = meets(&w, &path, cr);
    rider(&mut w, id, seeds(|c, _| c < 0.1, 1)[0], path);
    for t in 0..3 {
        on_crosswalk(&mut w, walker, cr, at);
        run(&mut w, 1);
        let o = out_of(w.citizens[id].pos, centre, out);
        assert!(o < mid_out - CROSSWALK_HALF, "tick {t}: held short of the walker: {o} m out, crosswalk at {mid_out}");
    }
}

/// [r27-crossings] Flag 19: riders waiting at a red stand a bike's
/// length apart, not drawn on one spot.
#[test]
fn riders_waiting_at_a_red_queue_a_bike_length_apart() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    until_red(&mut w, k, ap);
    let cautious = seeds(|c, _| c > 0.85, 40);
    let ids: Vec<CitizenId> = w.citizens.keys().take(6).collect();
    // One after another up to the line, a tick apart.
    let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 30.0, -80.0);
    for (n, &id) in ids.iter().enumerate() {
        rider(&mut w, id, cautious[n], path.clone());
        run(&mut w, 1);
    }
    let mut most = 0;
    for _ in 0..12 {
        run(&mut w, 1);
        if w.approach_green(k, ap) {
            break;
        }
        let standing: Vec<(Vec2, u8)> = ids.iter().filter(|&&id| w.citizens[id].activity.is_traveling() && w.citizens[id].pos.distance(w.citizens[id].prev_pos) < 0.01).map(|&id| (w.citizens[id].pos, w.rider_slot(id))).collect();
        most = most.max(standing.len());
        // One behind the other in a place abreast (the bike line, or a
        // column of the bike box beside it), a bike's length apart.
        let d = (path[1] - path[0]).normalize();
        for i in 0..standing.len() {
            for j in i + 1..standing.len() {
                let rel = standing[i].0 - standing[j].0;
                if standing[i].1 == standing[j].1 && rel.perp_dot(d).abs() < BIKE_BOX_COLUMN_M * 0.5 {
                    let gap = rel.length();
                    assert!(gap >= FOLLOW_GAP - 0.3, "two waiting riders in one place abreast {gap} m apart");
                }
            }
        }
    }
    assert!(most >= 2 || w.approach_green(k, ap), "riders queued at the red: at most {most} stood at once");
}

/// The point `v` metres out along the arm on a straight shoulder `path`.
pub(super) fn on_path(path: &[Vec2], centre: Vec2, out: Vec2, v: f32) -> Vec2 {
    let d = (path[1] - path[0]).normalize();
    path[0] + d * ((out_of(path[0], centre, out) - v) / -d.dot(out))
}

/// Two riders standing at `at`, one in each place abreast (set back
/// there before every tick, as a queue standing still would be).
pub(super) fn stand(w: &mut World, ids: &[CitizenId], at: Vec2, d: Vec2) {
    for (n, &b) in ids.iter().enumerate() {
        rider(w, b, 7 + n as u64, vec![at, at + d * 200.0]);
        // Facing on along the way out, as a queue does.
        w.citizens[b].heading = d.y.atan2(d.x);
        if w.rider_slot(b) as usize != n % 2 {
            let (caution, hedonism) = driver_traits(7 + n as u64);
            w.peds.riders.insert(b, Rider { caution, hedonism, lane: 1, ..Default::default() });
        }
    }
}

/// [r27-crossings] Flag 19, don't block the box: with riders standing
/// just past the far side of the junction in both places abreast, a
/// rider with the green waits at its own stop line, never inside the
/// junction; once there is room it rides on. [r29-cycling] However long
/// the far side stays full (a queue at the next red), not six ticks.
#[test]
fn a_rider_waits_at_the_stop_line_while_the_far_side_of_the_junction_is_full() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    let mut guard = 0;
    while !w.approach_green(k, ap) && guard < 400 {
        run(&mut w, 1);
        guard += 1;
    }
    let ids: Vec<CitizenId> = w.citizens.keys().take(3).collect();
    let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 8.0, -80.0);
    let d = (path[1] - path[0]).normalize();
    let far = on_path(&path, centre, out, -(mid_out + CROSSWALK_HALF + 1.0));
    rider(&mut w, ids[0], seeds(|c, _| c > 0.85, 1)[0], path);
    let (mut held_on_green, mut room_waits) = (0, 0);
    for t in 0..BOX_RING_TICKS + 20 {
        stand(&mut w, &ids[1..], far, d);
        let green = w.approach_green(k, ap);
        run(&mut w, 1);
        let c = &w.citizens[ids[0]];
        assert!(!w.in_junction_box(c.pos), "tick {t}: rode into the junction with no room past it, at {:?}", c.pos);
        assert!(out_of(c.pos, centre, out) > mid_out + CROSSWALK_HALF - 0.1, "tick {t}: stands at its own stop line");
        if green && c.pos.distance(c.prev_pos) < 0.01 {
            held_on_green += 1;
            // [third fix pass] Waiting for room while the room check holds
            // it (set afresh each tick: not left over from an earlier one).
            room_waits += w.peds.riders[&ids[0]].box_wait.is_some() as u32;
        }
    }
    assert!(held_on_green >= 10, "held at the line on its greens for want of room: {held_on_green} ticks");
    assert!(room_waits >= 10, "waiting for room past the junction: {room_waits} ticks");
    // The far side clears: on it goes.
    for &b in &ids[1..] {
        w.citizens[b].activity = Activity::Idle;
        w.peds.riders.remove(&b);
    }
    let mut passed = false;
    for _ in 0..120 {
        run(&mut w, 1);
        let c = &w.citizens[ids[0]];
        if !c.activity.is_traveling() || out_of(c.pos, centre, out) < -(mid_out + CROSSWALK_HALF + 2.0) {
            passed = true;
            break;
        }
    }
    assert!(passed, "rode on once there was room");
}

/// [r29-cycling] Gridlock, not a red: the riders past the junction have
/// stood longer than any light keeps a queue (a ring of queues each
/// waiting for the next). A rider that has waited as long goes in, so
/// the ring can move; before that it waits at its line.
#[test]
fn a_ring_of_full_streets_is_broken_after_a_long_stand() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    let mut guard = 0;
    while !w.approach_green(k, ap) && guard < 400 {
        run(&mut w, 1);
        guard += 1;
    }
    let ids: Vec<CitizenId> = w.citizens.keys().take(3).collect();
    let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 8.0, -80.0);
    let d = (path[1] - path[0]).normalize();
    let far = on_path(&path, centre, out, -(mid_out + CROSSWALK_HALF + 1.0));
    rider(&mut w, ids[0], seeds(|c, _| c > 0.85, 1)[0], path);
    let since = w.clock.tick;
    let mut went = None;
    for t in 0..BOX_RING_TICKS * 3 {
        stand(&mut w, &ids[1..], far, d);
        for (n, &b) in ids[1..].iter().enumerate() {
            let lane = w.peds.riders.get(&b).map_or(0, |r| r.lane);
            w.peds.riders.insert(b, Rider { stood_since: since.saturating_sub(2 * BOX_RING_TICKS), lane, ..Default::default() });
            let _ = n;
        }
        run(&mut w, 1);
        let c = &w.citizens[ids[0]];
        if out_of(c.pos, centre, out) < mid_out - CROSSWALK_HALF {
            went = Some(t);
            break;
        }
    }
    let t = went.expect("went in to break the ring");
    assert!(t + 2 >= BOX_RING_TICKS, "not before it had waited {BOX_RING_TICKS} ticks: went after {t}");
}

/// [r29-cycling] Riders waiting at their line for room past a junction go
/// in before one who comes up later (`claim_room`).
#[test]
fn riders_waiting_for_room_go_first_when_it_opens() {
    let mut w = town();
    let node = w.walk.crossings[arm(&w).0 as usize].node.unwrap();
    let out = 0u8;
    let key = (node.0, out);
    let tick = w.clock.tick;
    // Ranked by where each stands (metres back from its own stop line), then
    // by how long it has waited (`box_rank`).
    let waiting = box_rank(8.0, tick - 5);
    let mut feet = w.feet_begin();
    feet.box_waiters.insert(key, (vec![waiting], 0));
    let (mut newcomer, mut waiter) = (Rider::default(), Rider { box_wait: Some(key), ..Default::default() });
    // One place opens: the newcomer, coming up behind, leaves it to the one waiting.
    assert!(!World::claim_room(&mut feet, key, [1, 0], &mut newcomer, 0, box_rank(14.0, tick), false), "the newcomer waits");
    assert_eq!(newcomer.box_wait, Some(key), "and now waits for room itself");
    assert!(World::claim_room(&mut feet, key, [1, 0], &mut waiter, 0, waiting, true), "the one waiting goes");
    assert_eq!(waiter.box_wait, None);
    // Two places: once the one waiting has taken its, the newcomer too.
    let mut feet = w.feet_begin();
    feet.box_waiters.insert(key, (vec![waiting], 0));
    let (mut newcomer, mut waiter) = (Rider::default(), Rider { box_wait: Some(key), ..Default::default() });
    assert!(World::claim_room(&mut feet, key, [2, 0], &mut waiter, 0, waiting, true));
    assert!(World::claim_room(&mut feet, key, [2, 0], &mut newcomer, 0, box_rank(14.0, tick), false), "room for both");
    // Side by side at the line, the longest waiting first, whoever rides first.
    let mut feet = w.feet_begin();
    let (old_r, young_r) = (box_rank(8.0, tick - 40), box_rank(8.0, tick - 3));
    feet.box_waiters.insert(key, (vec![old_r, young_r], 0));
    let (mut old, mut young) = (Rider { box_wait: Some(key), ..Default::default() }, Rider { box_wait: Some(key), ..Default::default() });
    assert!(!World::claim_room(&mut feet, key, [1, 0], &mut young, 0, young_r, true), "the later one leaves the place to the earlier");
    assert!(World::claim_room(&mut feet, key, [1, 0], &mut old, 0, old_r, true), "the one waiting longest goes");
    // But the head of a queue before one further back in it that began to
    // wait earlier (it cannot use the place: the head stands in its way),
    // and before a rider at the line that is no waiter yet.
    let mut feet = w.feet_begin();
    let (head, back) = (box_rank(8.0, tick - 3), box_rank(16.0, tick - 40));
    feet.box_waiters.insert(key, (vec![head, back], 0));
    let (mut h, mut b) = (Rider { box_wait: Some(key), ..Default::default() }, Rider { box_wait: Some(key), ..Default::default() });
    assert!(!World::claim_room(&mut feet, key, [1, 0], &mut b, 0, back, true), "the one further back leaves the place to the head");
    let mut first = Rider::default();
    assert!(World::claim_room(&mut feet, key, [2, 0], &mut first, 0, box_rank(7.0, tick), false), "a rider at the line, ahead of every waiter, goes");
    assert!(World::claim_room(&mut feet, key, [2, 0], &mut h, 0, head, true), "the head of the queue goes");
}

/// [r29 box fairness] Two approaches share one way out, one stop line about
/// 9.5 m from the junction's middle (a narrow street), the other 12 m
/// further out (a wide avenue with an advanced stop line). One place opens at a time past the
/// junction. Through the real room check (`room_past_junction`, each rider
/// at its own place in its queue) and the real waiters' places
/// (`feet_begin`, from `Rider::box_rank`): the heads of both queues rank by
/// how long each has stood at its line, not by how far its line is from the
/// middle, so both approaches get turns; within each queue the head still
/// goes before the riders behind it. Ranked by distance to the middle (as
/// before), the nearer approach took every place.
#[test]
fn two_approaches_at_different_stop_line_distances_share_a_way_out_fairly() {
    let mut w = town();
    let (cr, ..) = arm(&w);
    let node = w.walk.crossings[cr as usize].node.unwrap();
    let centre = w.roads.node(node).pos;
    let (_, radius) = w.junction_box(node).unwrap();
    // The narrow street's stop line at its crosswalk's outer edge (about
    // 9.5 m out in this town); the avenue's 12 m further out.
    let near = radius + 2.0 * CROSSWALK_HALF;
    let lines = [near, near + 12.0];
    // Approach 0 from the west, straight on east; approach 1 from the north,
    // turning right onto it (the near corner: from the south it would be a
    // two-stage left turn, waiting in the turn box). Both leave on the east
    // arm's shoulder.
    let outs = [-Vec2::X, Vec2::Y];
    let offs: Vec<Vec2> = (0..2).map(|a| shoulder(&w, centre, outs[a], lines[a], -80.0)[0] - (centre + outs[a] * lines[a])).collect();
    let east = |m: f32| centre + Vec2::X * m + offs[0];
    let rests = [vec![east(80.0)], vec![Vec2::new(centre.x + offs[1].x, east(0.0).y), east(80.0)]];
    let place = |a: usize, i: usize| centre + outs[a] * (lines[a] + i as f32 * FOLLOW_GAP) + offs[a];
    // People enough: two queues of four and two riders standing past the
    // junction (one in each place abreast).
    const Q: usize = 4;
    let mut k = 0;
    while w.citizens.len() < 2 * Q + 2 {
        w.citizens.insert(Citizen::newcomer(format!("Rider {k}"), 7000 + k, 30, None, None, centre, 0));
        k += 1;
    }
    let ids: Vec<CitizenId> = w.citizens.keys().take(2 * Q + 2).collect();
    let (blockers, riders) = ids.split_at(2);
    for (s, &b) in blockers.iter().enumerate() {
        let at = east(radius + 1.5);
        rider(&mut w, b, 7 + s as u64, vec![at, at + Vec2::X * 200.0]);
        w.citizens[b].heading = 0.0;
        if w.rider_slot(b) as usize != s {
            w.peds.riders.insert(b, Rider { lane: 1, ..Default::default() });
        }
    }
    let start = w.clock.tick;
    // Each queue, head first: (rider, since when it has stood at its place).
    let mut queues: Vec<Vec<(CitizenId, u64)>> = (0..2).map(|a| riders[a * Q..(a + 1) * Q].iter().map(|&id| (id, start)).collect()).collect();
    for a in 0..2 {
        for (i, &(id, _)) in queues[a].iter().enumerate() {
            let p = place(a, i);
            rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], std::iter::once(p).chain(rests[a].iter().copied()).collect());
            w.citizens[id].heading = (-outs[a].y).atan2(-outs[a].x);
        }
    }
    let mut turns = [0u32; 2];
    for step in 0..21u64 {
        let now = start + step;
        // The first tick the far side is full (every rider starts to wait
        // for room); then one place opens past it each tick.
        // One place: the rider standing there a bike's length past where
        // the ride leaves the box (it rides along the shoulder, off the
        // middle) and the far crosswalk (`far_side_room`).
        let leaves = ((radius - 0.3).powi(2) - offs[0].y.powi(2)).max(0.0).sqrt() - radius;
        let gap = if step == 0 { 1.5 } else { leaves + 1.2 + 2.0 * CROSSWALK_HALF + 1.25 * FOLLOW_GAP };
        // (The one in place abreast 0; the other stays a metre and a half
        // past the junction, its place full.)
        let at = east(radius + gap);
        w.citizens[blockers[0]].pos = at;
        w.citizens[blockers[0]].prev_pos = at;
        for a in 0..2 {
            for (i, &(id, since)) in queues[a].iter().enumerate() {
                let p = place(a, i);
                w.citizens[id].pos = p;
                w.citizens[id].prev_pos = p;
                let r = w.peds.riders.entry(id).or_default();
                r.waiting = Some((cr, since));
            }
        }
        let mut feet = w.feet_begin();
        if step == 1 {
            assert_eq!(feet.box_waiters.len(), 1, "one way out for both approaches: {:?}", feet.box_waiters.keys().collect::<Vec<_>>());
            assert_eq!(feet.box_waiters.values().next().unwrap().0.len(), 2 * Q, "every rider waits for room");
        }
        let mut went = Vec::new();
        for a in [1usize, 0] {
            for (i, &(id, _)) in queues[a].iter().enumerate() {
                let mut r = w.peds.riders[&id];
                let pos = place(a, i);
                let enter = (pos.distance(centre) - radius - CROSSWALK_HALF).max(0.0);
                if w.room_past_junction(id, &mut r, node, pos, enter, i as f32 * FOLLOW_GAP, &rests[a], 0, false, &mut feet) {
                    went.push((a, i));
                }
                w.peds.riders.insert(id, r);
            }
        }
        if step == 0 {
            assert!(went.is_empty(), "no room past the junction: {went:?}");
            continue;
        }
        assert_eq!(went.len(), 1, "one place, one rider: {went:?}");
        let (a, i) = went[0];
        assert_eq!(i, 0, "the head of its queue goes, not a rider behind it (approach at {} m)", lines[a]);
        turns[a] += 1;
        // The queue moves up; the new head has stood at its line from now,
        // and the one that went comes round again at the back.
        let (id, _) = queues[a].remove(0);
        queues[a][0].1 = now;
        queues[a].push((id, now));
    }
    assert!(turns[0] >= 8 && turns[1] >= 8, "both approaches get turns: {turns:?} (stop lines {lines:?} m from the middle)");
}

/// [r29-cycling] A queue at a red leaves on the green one after another,
/// at about the rate real bike queues do (`START_UP_S`), not all in one
/// block: the first rider gets going, those behind follow a moment later.
#[test]
fn a_bike_queue_leaves_the_green_one_after_another() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    until_red(&mut w, k, ap);
    let ids = more_people(&mut w, 28);
    let cautious = seeds(|c, _| c > 0.85, ids.len());
    let line = mid_out + CROSSWALK_HALF;
    // A column on the shoulder just short of the line, two abreast, set down
    // at once as close as they stand.
    for (n, &id) in ids.iter().enumerate() {
        let path = shoulder(&w, centre, out, line + STOP_SHORT + FOLLOW_GAP * (n / 2) as f32, -120.0);
        rider(&mut w, id, cautious[n], path);
        w.peds.riders.insert(id, Rider { lane: bike_slot(id, 0) ^ (n % 2) as u8, ..Default::default() });
    }
    let speed = w.config.bike_speed;
    let mut all_stood = false;
    let mut checked = false;
    for _ in 0..400 {
        let before: Vec<f32> = ids.iter().map(|&id| out_of(w.citizens[id].pos, centre, out)).collect();
        run(&mut w, 1);
        let rode: Vec<f32> = ids.iter().enumerate().map(|(n, &id)| before[n] - out_of(w.citizens[id].pos, centre, out)).collect();
        let most = rode.iter().copied().fold(0.0f32, f32::max);
        if all_stood && w.approach_green(k, ap) {
            // The first tick of the green.
            assert!(most > speed * 0.5, "the front got going: {most} m");
            assert!(most < speed - 1.0, "getting going takes a moment: {most} m of {speed}");
            let over = ids.iter().enumerate().filter(|&(n, &id)| before[n] > line && out_of(w.citizens[id].pos, centre, out) <= line).count();
            assert!((1..ids.len()).contains(&over), "some, not all, crossed the line in the first tick of green: {over} of {}", ids.len());
            checked = true;
            break;
        }
        // (At most moving up, the first into the bike box beside the line.)
        all_stood = most < speed * 0.25 && ids.iter().enumerate().all(|(n, _)| before[n] - rode[n] > line);
    }
    assert!(checked, "the queue stood at the red and left on the green");
}

/// [r27-crossings] The bike box: riders waiting at a red fill the
/// place in front of the cars beside the bike line, so the queue on the
/// line is shorter, and nobody stands inside the junction.
#[test]
fn riders_at_a_red_fill_the_bike_box_beside_the_line() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    until_red(&mut w, k, ap);
    let cautious = seeds(|c, _| c > 0.85, 40);
    let ids: Vec<CitizenId> = w.citizens.keys().take(6).collect();
    let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 30.0, -80.0);
    let d = (path[1] - path[0]).normalize();
    for (n, &id) in ids.iter().enumerate() {
        rider(&mut w, id, cautious[n], path.clone());
        run(&mut w, 1);
    }
    let (mut in_box, mut deepest) = (0, 0.0f32);
    for _ in 0..4 {
        if w.approach_green(k, ap) {
            break;
        }
        run(&mut w, 1);
        for &id in &ids {
            let c = &w.citizens[id];
            if !c.activity.is_traveling() || c.pos.distance(c.prev_pos) > 0.01 {
                continue;
            }
            assert!(!w.in_junction_box(c.pos), "a waiting rider stood inside the junction");
            let side = (c.pos - path[0]).perp_dot(d).abs();
            if side > BIKE_BOX_COLUMN_M - 0.2 {
                in_box += 1;
            }
            deepest = deepest.max(out_of(c.pos, centre, out) - (mid_out + CROSSWALK_HALF));
        }
    }
    assert!(in_box >= 1 || w.approach_green(k, ap), "riders took places in the bike box");
    // Six riders, two abreast, on the line alone stand three deep (6 m
    // back); with the box beside it, at most two.
    assert!(deepest < STOP_SHORT + 2.0 * FOLLOW_GAP + 0.2, "the queue reached {deepest} m back");
    // [r29-cycling] The cars wait behind the box: their stop line stands
    // `BIKE_BOX_DEPTH_M` short of the crosswalk.
    let node = w.walk.crossings[cr as usize].node.unwrap();
    let mut seen = 0;
    for &(l, s) in &w.peds.crossings[cr as usize].lanes {
        if w.traffic.net.lanes[l as usize].end_node == node {
            let line = w.traffic.peds.stop_lines.get(&w.traffic.net).expect("for these lanes")[&l];
            assert!(line <= s - BIKE_BOX_DEPTH_M + 0.01, "the cars' stop line {line} m along, the crosswalk at {s}");
            seen += 1;
        }
    }
    assert!(seen >= 1, "a lane into the junction");
}

/// [r27-crossings] A rider's stand (`Rider::stood_since`) runs from
/// when it came to a stand in a queue, through inching up it, to when
/// it rides on: at a crossing taken as a walker that is how long it has
/// waited for it.
#[test]
fn a_rider_in_a_queue_keeps_its_stand_time_until_it_rides_on() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    until_red(&mut w, k, ap);
    let cautious = seeds(|c, _| c > 0.85, 10);
    let ids: Vec<CitizenId> = w.citizens.keys().take(4).collect();
    let mut since: std::collections::HashMap<CitizenId, u64> = Default::default();
    let check = |w: &World, since: &mut std::collections::HashMap<CitizenId, u64>| {
        for &id in &ids {
            let Some(r) = w.peds.riders.get(&id) else { continue };
            if w.citizens[id].activity.is_traveling() && w.citizens[id].pos.distance(w.citizens[id].prev_pos) < 0.01 {
                assert!(r.stood_since > 0, "a standing rider has a stand time");
                let first = *since.entry(id).or_insert(r.stood_since);
                assert_eq!(r.stood_since, first, "the stand time holds while it stands");
            }
        }
    };
    // All four set off at once, a few metres apart, just short of the line.
    for (n, &id) in ids.iter().enumerate() {
        let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 4.0 + 3.0 * n as f32, -80.0);
        rider(&mut w, id, cautious[n], path);
    }
    while !w.approach_green(k, ap) {
        run(&mut w, 1);
        check(&w, &mut since);
    }
    assert!(!since.is_empty(), "riders stood at the red");
    let mut rode = 0;
    for _ in 0..6 {
        run(&mut w, 1);
        for &id in &ids {
            let c = &w.citizens[id];
            if c.activity.is_traveling() && c.pos.distance(c.prev_pos) > STAND_INCH_M + 0.1 {
                assert_eq!(w.peds.riders[&id].stood_since, 0, "riding on ends the stand");
                rode += 1;
            }
        }
    }
    assert!(rode >= 1, "riders rode on at the green");
}

/// [r27-crossings] A two-stage left turn at a big signalled junction
/// (three lanes each way): over on its own green to the turn box, where
/// it waits for the cross street's green, then on. A turn to the kerb
/// side is one curve as before.
#[test]
fn a_cyclist_turns_across_a_big_junction_in_two_stages() {
    let mut w = town_of(&[(vec![Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 3, 3), (vec![Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 3, 3)]);
    let near = |w: &World, p: Vec2| NodeId(w.roads.nodes.iter().position(|n| n.pos.distance(p) < 1.0 && !n.segments.is_empty()).unwrap() as u32);
    let centre = Vec2::ZERO;
    let mut two_stage = Vec::new();
    for to in [Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)] {
        let nodes = w.roads.foot_path(near(&w, Vec2::new(-300.0, 0.0)), near(&w, to)).unwrap();
        let path = w.route_path(&nodes, TravelMode::Bike);
        let turn = (1..path.len() - 1).find(|&i| w.turn_box(path[i - 1], path[i], path[i + 1]).is_some());
        two_stage.push((path, turn));
    }
    assert_eq!(two_stage.iter().filter(|x| x.1.is_some()).count(), 1, "one of the two turns (the one across the traffic) is in two stages");
    let (path, v) = two_stage.into_iter().find_map(|(p, t)| t.map(|i| (p.clone(), p[i]))).unwrap();
    let (cross_cr, ck, cap) = {
        let i = path.iter().position(|&p| p == v).unwrap();
        w.turn_box(path[i - 1], v, path[i + 1]).unwrap()
    };
    assert!(w.walk.crossings[cross_cr as usize].node.is_some());
    assert!(v.distance(centre) < 20.0, "the turn box is at the junction");
    assert!(!w.in_junction_box(v), "the turn box is in the junction's corner, out of the way through it");
    // In on the west arm's green, from its start: the rider gets to the
    // turn box well before that green can end.
    let (_, k, ap) = w.junction_signal_towards(near(&w, centre), Vec2::NEG_X).expect("the west arm has lights");
    until_red(&mut w, k, ap);
    let mut guard = 0;
    while !w.approach_green(k, ap) && guard < 400 {
        run(&mut w, 1);
        guard += 1;
    }
    // From just short of the turn box, along the way in to it.
    let i = path.iter().position(|&p| p == v).unwrap();
    let ride: Vec<Vec2> = std::iter::once(v - (v - path[i - 1]).normalize() * 8.0).chain(path[i..].iter().copied()).collect();
    let id = w.citizens.keys().next().unwrap();
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], ride);
    let mut waited = 0;
    let mut arrived = false;
    // [final pass] It stands in the turn box through at least one whole
    // tick of the cross street's red (it gets there early in the west
    // arm's green, which runs its minimum before the rider's call for the
    // cross street can end it).
    for t in 0..200 {
        let cross_green = w.approach_green(ck, cap);
        run(&mut w, 1);
        let c = &w.citizens[id];
        if !c.activity.is_traveling() {
            arrived = true;
            break;
        }
        if c.pos.distance(c.prev_pos) < 0.01 {
            assert!(!w.in_junction_box(c.pos), "tick {t}: stood in the junction at {:?}", c.pos);
            if c.pos.distance(v) < 0.5 {
                assert!(!cross_green || !w.approach_green(ck, cap), "tick {t}: waited in the turn box on the cross street's green");
                waited += (!cross_green && !w.approach_green(ck, cap)) as u32;
            }
        }
    }
    assert!(waited >= 1, "waited in the turn box on the cross street's red");
    assert!(arrived, "and rode on to the end");
}

/// [r29-cycling] Review finding 4: a turn box that never empties holds a
/// rider at its stop line no longer than a far side that never empties: it
/// waits for room there (`Rider::box_wait`), never inside the junction, and
/// goes in at the last resort (`BOX_STARVE_TICKS`), not never; [r45-crowd] or
/// walks the bike over the crosswalks before that.
#[test]
fn a_turn_box_that_stays_full_holds_a_rider_at_its_line_only_so_long() {
    let mut w = town_of(&[(vec![Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 3, 3), (vec![Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 3, 3)]);
    let near = |w: &World, p: Vec2| NodeId(w.roads.nodes.iter().position(|n| n.pos.distance(p) < 1.0 && !n.segments.is_empty()).unwrap() as u32);
    let centre = Vec2::ZERO;
    let (path, i) = [Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)]
        .into_iter()
        .find_map(|to| {
            let nodes = w.roads.foot_path(near(&w, Vec2::new(-300.0, 0.0)), near(&w, to)).unwrap();
            let path = w.route_path(&nodes, TravelMode::Bike);
            (1..path.len() - 1).find(|&i| w.turn_box(path[i - 1], path[i], path[i + 1]).is_some()).map(|i| (path, i))
        })
        .expect("a two-stage turn");
    let (v, d) = (path[i], (path[i] - path[i - 1]).normalize());
    let (_, radius) = w.junction_box(near(&w, centre)).unwrap();
    // From 60 m out on the way in.
    let ride: Vec<Vec2> = std::iter::once(path[i - 1] - d * 60.0).chain(path[i - 1..].iter().copied()).collect();
    // Enough people for the turn box full in both places abreast.
    let want = 1 + 2 * TURN_BOX_ROWS as usize;
    let mut guard = 0;
    while w.citizens.len() < want && guard < 48 {
        run(&mut w, 60);
        guard += 1;
    }
    for c in w.citizens.values_mut() {
        if let Some(h) = c.home {
            c.activity = Activity::AtHome;
            c.inside = Some(h);
        }
        c.next_decision_tick = u64::MAX;
    }
    let ids: Vec<CitizenId> = w.citizens.keys().take(want).collect();
    assert_eq!(ids.len(), want, "people enough");
    rider(&mut w, ids[0], seeds(|c, _| c > 0.85, 1)[0], ride);
    let mut went = None;
    let (mut waited_for_room, mut walked) = (false, false);
    for t in 0..BOX_STARVE_TICKS + 60 {
        // The turn box full: riders standing on its spot and in a line back
        // from it, in both places abreast, as if they had just come.
        let now = w.clock.tick;
        for (n, &b) in ids[1..].iter().enumerate() {
            let at = v - d * ((n / 2) as f32 * FOLLOW_GAP);
            rider(&mut w, b, 7 + n as u64, vec![at, at + d * 0.01]);
            w.citizens[b].heading = d.y.atan2(d.x);
            let lane = if w.rider_slot(b) as usize != n % 2 { 1 } else { 0 };
            w.peds.riders.insert(b, Rider { lane, stood_since: now, waiting: Some((0, now)), ..Default::default() });
        }
        run(&mut w, 1);
        let c = &w.citizens[ids[0]];
        if w.peds.riders.get(&ids[0]).is_some_and(|r| r.afoot.is_some()) {
            walked = true;
            break;
        }
        if !c.activity.is_traveling() || c.pos.distance(centre) < radius {
            went = Some(t);
            break;
        }
        if c.pos.distance(c.prev_pos) < 0.01 {
            assert!(!w.in_junction_box(c.pos), "tick {t}: stood in the junction at {:?} with the turn box full", c.pos);
        }
        waited_for_room |= w.peds.riders.get(&ids[0]).is_some_and(|r| r.box_wait.is_some());
    }
    assert!(waited_for_room, "waited at its line for room in the turn box");
    let t = went.or(walked.then_some(u64::MAX)).expect("went in at last, or walked across");
    assert!(t >= BOX_RING_TICKS - 2, "not at once: went after {t} ticks");
}

/// [trip-review] Over a left turn at the crossroads a rider's heading
/// only ever swings one way (it used to flip round on a short leg of
/// the path: forward past the junction and back).
#[test]
fn a_cyclist_rides_a_turn_with_a_heading_that_never_swings_back() {
    let mut w = town();
    let near = |w: &World, p: Vec2| NodeId(w.roads.nodes.iter().position(|n| n.pos.distance(p) < 1.0 && !n.segments.is_empty()).unwrap() as u32);
    for (from, to) in [(Vec2::new(-300.0, 0.0), Vec2::new(0.0, -300.0)), (Vec2::new(-300.0, 0.0), Vec2::new(0.0, 300.0))] {
        let nodes = w.roads.foot_path(near(&w, from), near(&w, to)).unwrap();
        let path = w.route_path(&nodes, TravelMode::Bike);
        let turn = (path[1] - path[0]).angle_to(path[path.len() - 1] - path[path.len() - 2]);
        let id = w.citizens.keys().next().unwrap();
        rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
        w.citizens[id].heading = 0.0;
        let mut last = 0.0f32;
        for _ in 0..200 {
            run(&mut w, 1);
            if !matches!(w.citizens[id].activity, Activity::Traveling { .. }) {
                break;
            }
            let h = w.citizens[id].heading;
            let swing = (h - last + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            assert!(swing * turn.signum() > -0.01, "{from} to {to}: the heading swung back {:.1} degrees", swing.to_degrees());
            last = h;
        }
    }
}

/// [r29-cycling] A ride in along `out`'s arm to the stop line and round the
/// corner to the right, out along the next arm: (path, the right arm's
/// unit vector out of the junction).
pub(super) fn right_turn(w: &World, centre: Vec2, out: Vec2, from: f32) -> (Vec<Vec2>, Vec2) {
    let d = -out;
    let right = Vec2::new(-d.y, d.x);
    let a = shoulder(w, centre, out, from, 2.0);
    let b = shoulder(w, centre, right, 2.0, 80.0);
    (vec![a[0], a[1], b[0], b[1]], right)
}

/// [r29-cycling] Right on red for cyclists, as a give-way (France's M12,
/// Germany's sign 721, Denmark): a careful rider turning right at a red
/// goes on when nobody is on the crosswalk and the street it turns into is
/// clear, lawfully (not a red light run).
#[test]
fn a_cyclist_turns_right_on_red_giving_way() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    until_red(&mut w, k, ap);
    let id = w.citizens.keys().next().unwrap();
    let (path, right) = right_turn(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0);
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
    let line = mid_out + CROSSWALK_HALF;
    let (mut over_on_red, mut round) = (None, false);
    for _ in 0..30 {
        let red = !w.approach_green(k, ap);
        let before = out_of(w.citizens[id].pos, centre, out);
        run(&mut w, 1);
        let c = &w.citizens[id];
        if over_on_red.is_none() && before > line && out_of(c.pos, centre, out) <= line {
            over_on_red = Some(red && !w.approach_green(k, ap));
        }
        round |= (c.pos - centre).dot(right) > 15.0;
        if !c.activity.is_traveling() {
            break;
        }
    }
    assert_eq!(over_on_red, Some(true), "went over its stop line while its light was red");
    assert!(round, "and round the corner");
    assert!(w.peds.bike_red_give_ways_total >= 1, "counted as a lawful give-way");
    assert_eq!(w.peds.red_lights_run_total, 0, "not a red light run");
}

/// [r29-cycling] Turning right on red, the rider gives way to someone on
/// the crosswalk it rides over (their walk light is on), then goes.
#[test]
fn a_cyclist_turning_right_on_red_waits_for_a_walker_on_the_crosswalk() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    until_red(&mut w, k, ap);
    let mut ids = w.citizens.keys();
    let (id, walker) = (ids.next().unwrap(), ids.next().unwrap());
    let (path, right) = right_turn(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0);
    let at = meets(&w, &path[..2], cr);
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
    for t in 0..3 {
        on_crosswalk(&mut w, walker, cr, at);
        run(&mut w, 1);
        if w.approach_green(k, ap) {
            break;
        }
        let c = &w.citizens[id];
        assert!(out_of(c.pos, centre, out) > mid_out + CROSSWALK_HALF - 0.1, "tick {t}: waits short of the crosswalk for the walker");
    }
    w.citizens[walker].pos = Vec2::new(-500.0, -500.0);
    w.peds.walkers.remove(&walker);
    w.peds.occupants.clear();
    let mut gone = false;
    for _ in 0..6 {
        run(&mut w, 1);
        if (w.citizens[id].pos - centre).dot(right) > 15.0 {
            gone = true;
            break;
        }
    }
    assert!(gone, "turned once the crosswalk was clear");
    assert_eq!(w.peds.red_lights_run_total, 0);
}

/// [r29-cycling] Montreal's rule (`Policies::no_bike_turn_on_red`): a
/// careful rider turning right waits for its green like everyone else.
#[test]
fn under_montreals_rule_a_careful_cyclist_waits_to_turn_right() {
    let mut w = town();
    w.set_city_story(Some(crate::stories::Story::QuietAcres));
    w.set_district_no_bike_turn_on_red(0, true).unwrap();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    until_red(&mut w, k, ap);
    let id = w.citizens.keys().next().unwrap();
    let (path, _) = right_turn(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0);
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
    let line = mid_out + CROSSWALK_HALF;
    let (mut waited, mut over) = (0, None);
    for _ in 0..200 {
        let red = !w.approach_green(k, ap);
        let before = out_of(w.citizens[id].pos, centre, out);
        run(&mut w, 1);
        let c = &w.citizens[id];
        let now = out_of(c.pos, centre, out);
        if over.is_none() && before > line && now <= line {
            over = Some(red && !w.approach_green(k, ap));
        }
        if over.is_none() && red && c.pos.distance(c.prev_pos) < 0.01 {
            waited += 1;
        }
        if over.is_some() {
            break;
        }
    }
    assert!(waited >= 1, "waited at the red");
    assert_eq!(over, Some(false), "went over its line on a green, not the red");
    assert_eq!(w.peds.bike_red_give_ways_total, 0, "no lawful turn on red here");
    assert_eq!(w.peds.red_lights_run_total, 0, "and a careful rider runs none");
}

/// [r29-cycling] The right hook: a rider moving off straight on into the
/// junction on its green holds the right turn from its own way (the
/// drivers turning across its line give way); the straight lanes go on.
#[test]
fn drivers_turning_right_give_way_to_a_cyclist_going_straight_on() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    let mut guard = 0;
    while !w.approach_green(k, ap) && guard < 400 {
        run(&mut w, 1);
        guard += 1;
    }
    let id = w.citizens.keys().next().unwrap();
    let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0, -80.0);
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
    run(&mut w, 1);
    let inter = &w.traffic.net.intersections[k];
    let right: Vec<crate::traffic::LaneId> = inter.connectors.iter().filter(|&&(l, a)| a == ap && w.traffic.net.lanes[l as usize].turn > 0).map(|&(l, _)| l).collect();
    let straight: Vec<crate::traffic::LaneId> = inter.connectors.iter().filter(|&&(l, a)| a == ap && w.traffic.net.lanes[l as usize].turn == 0).map(|&(l, _)| l).collect();
    assert!(!right.is_empty() && !straight.is_empty());
    assert!(right.iter().all(|l| w.traffic.peds.holds.get(l).is_some_and(|h| h.iter().any(|h| h.crossing == cr))), "the right turn from its way waits for the rider");
    assert!(straight.iter().all(|l| w.traffic.peds.holds.get(l).is_none_or(|h| !h.iter().any(|h| h.crossing == cr))), "straight on is not held");
    // Gone through: the hold is let go.
    for _ in 0..6 {
        run(&mut w, 1);
    }
    assert!(right.iter().all(|l| w.traffic.peds.holds.get(l).is_none_or(|h| !h.iter().any(|h| h.crossing == cr))), "let go once the rider is through");
}

/// [r29-cycling] Held behind a rider stopped inside a junction (one giving
/// way to a walker on the way out), a rider goes round it after
/// `BOX_GAP_PATIENCE` ticks, not after the half minute it waits its turn
/// in a queue outside a junction: riders squeeze past to clear the box.
#[test]
fn a_rider_held_inside_a_junction_goes_round_soon() {
    let mut w = town();
    let (cr, _, _, centre, out) = arm(&w);
    let mut ids = w.citizens.keys();
    let (front, back, walker) = (ids.next().unwrap(), ids.next().unwrap(), ids.next().unwrap());
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    let mut path = shoulder(&w, centre, out, 1.0, mid_out + 60.0);
    path[0] = centre + (path[0] - centre) * 0.5;
    let d = (path[1] - path[0]).normalize();
    let at = meets(&w, &path, cr);
    let riders = seeds(|c, _| c < 0.1, 2);
    rider(&mut w, front, riders[0], path.clone());
    let back_path = vec![path[0] - d * FOLLOW_GAP, path[1]];
    assert!(w.in_junction_box(back_path[0]), "set down inside the junction");
    rider(&mut w, back, riders[1], back_path);
    if w.rider_slot(back) != w.rider_slot(front) {
        let (caution, hedonism) = driver_traits(riders[1]);
        w.peds.riders.insert(back, Rider { caution, hedonism, lane: 1, ..Default::default() });
    }
    assert_eq!(w.rider_slot(back), w.rider_slot(front), "one behind the other");
    let lane0 = w.peds.riders.get(&back).map_or(0, |r| r.lane);
    let mut went_round = None;
    for t in 0..10u16 {
        on_crosswalk(&mut w, walker, cr, at);
        run(&mut w, 1);
        if w.peds.riders.get(&back).is_some_and(|r| r.lane != lane0) {
            went_round = Some(t);
            break;
        }
    }
    let t = went_round.expect("went round the rider stopped ahead");
    assert!(t <= BOX_GAP_PATIENCE + 2, "after about {BOX_GAP_PATIENCE} ticks held: {t}");
}

/// [r29-cycling] A junction sign in the Intersection editor forbids the
/// right turn on red for cyclists there: a careful rider waits for the
/// green (elsewhere it may turn, giving way).
#[test]
fn a_junction_sign_forbids_a_cyclists_right_turn_on_red() {
    let mut w = town();
    let centre = arm(&w).3;
    w.set_junction_rule(crate::junctions::JunctionSettings { no_bike_turn_on_red: true, ..crate::junctions::JunctionSettings::new(centre) }).unwrap();
    assert!(w.traffic.junction_rule(centre).is_some_and(|j| j.no_bike_turn_on_red), "the sign is up");
    run(&mut w, 1);
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    until_red(&mut w, k, ap);
    let id = w.citizens.keys().next().unwrap();
    let (path, _) = right_turn(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0);
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
    let line = mid_out + CROSSWALK_HALF;
    let mut over = None;
    for _ in 0..200 {
        let red = !w.approach_green(k, ap);
        let before = out_of(w.citizens[id].pos, centre, out);
        run(&mut w, 1);
        if over.is_none() && before > line && out_of(w.citizens[id].pos, centre, out) <= line {
            over = Some(red && !w.approach_green(k, ap));
            break;
        }
    }
    assert_eq!(over, Some(false), "went over its line on a green, not the red");
    assert_eq!(w.peds.bike_red_give_ways_total, 0, "no lawful turn on red at a signed junction");
}

/// [r29-cycling] The right hook (StVO 9(3)): a rider rolling straight on
/// through the green (never stopped) holds the right turn from its own way
/// as it rides in, not only one moving off from a stand.
#[test]
fn drivers_turning_right_give_way_to_a_cyclist_rolling_straight_through() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    // The tick its light turns green.
    until_red(&mut w, k, ap);
    let mut guard = 0;
    while !w.approach_green(k, ap) && guard < 400 {
        run(&mut w, 1);
        guard += 1;
    }
    let id = w.citizens.keys().next().unwrap();
    let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 12.0, -80.0);
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
    let inter = &w.traffic.net.intersections[k];
    let right: Vec<crate::traffic::LaneId> = inter.connectors.iter().filter(|&&(l, a)| a == ap && w.traffic.net.lanes[l as usize].turn > 0).map(|&(l, _)| l).collect();
    assert!(!right.is_empty());
    let (mut held, mut stood) = (false, false);
    for _ in 0..3 {
        run(&mut w, 1);
        let c = &w.citizens[id];
        stood |= c.pos.distance(c.prev_pos) < 0.05 && c.activity.is_traveling();
        held |= right.iter().all(|l| w.traffic.peds.holds.get(l).is_some_and(|h| h.iter().any(|h| h.crossing == cr)));
    }
    assert!(!stood, "the rider rode on through the green");
    assert!(held, "the right turn from its way waited while it rode in");
}

/// Close every junction crosswalk round `centre` (a signalled junction
/// with none: `Pedestrians::cores`).
fn without_crosswalks(w: &mut World, centre: Vec2) {
    for c in w.walk.crossings.iter_mut() {
        if c.kind == CrossingKind::Junction && c.node.is_some_and(|n| w.roads.node(n).pos.distance(centre) < 1.0) {
            c.closed = true;
        }
    }
    w.refresh_crossings_now();
}

/// [r29-cycling] Every way into a signalled junction has a stop line: with
/// no crosswalk to stop at, a rider waits for its green at the edge of the
/// junction's core, never inside it, and rides through on the green (it
/// used to ride through every red there).
#[test]
fn a_rider_waits_at_the_edge_of_a_signalled_junction_with_no_crosswalk() {
    let mut w = town();
    let (_, _, _, centre, out) = arm(&w);
    let path = shoulder(&w, centre, out, 20.0, -80.0);
    without_crosswalks(&mut w, centre);
    let n = w.peds.cores.iter().find(|c| c.1.distance(centre) < 1.0 && c.3).map(|c| c.0).expect("a core with no crosswalk");
    let radius = w.peds.cores.iter().find(|c| c.0 == n).unwrap().2;
    let arm_seg = w.arm_ridden_in(n, path[0], (path[1] - path[0]).normalize()).expect("rides in along a street");
    let (k, ap) = w.arm_signal(n, arm_seg).expect("signalled");
    until_red(&mut w, k, ap);
    let id = w.citizens.keys().next().unwrap();
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
    let (mut waited, mut through) = (0, false);
    for t in 0..200 {
        let red = !w.approach_green(k, ap);
        run(&mut w, 1);
        let c = &w.citizens[id];
        if red && !w.approach_green(k, ap) {
            assert!(c.pos.distance(centre) > radius - 0.35 && out_of(c.pos, centre, out) > 0.0, "tick {t}: never inside the junction on its red, at {:?}", c.pos);
            // Stopped at the edge (riding up to it, or standing there).
            waited += (c.pos.distance(centre) < radius + 2.0) as u32;
        }
        if out_of(c.pos, centre, out) < -radius - 2.0 || !c.activity.is_traveling() {
            through = true;
            break;
        }
    }
    assert!(waited >= 1, "waited at the core's edge");
    assert!(through, "and rode through on the green");
    assert_eq!(w.peds.red_lights_run_total, 0);
}

/// [r29-cycling] Don't block the box at a signalled junction with no
/// crosswalk: with riders standing just past it, a rider with the green
/// waits at the edge of its core, not inside.
#[test]
fn a_rider_waits_outside_a_junction_with_no_crosswalk_while_its_far_side_is_full() {
    let mut w = town();
    let (_, _, _, centre, out) = arm(&w);
    let path = shoulder(&w, centre, out, 40.0, -80.0);
    without_crosswalks(&mut w, centre);
    let n = w.peds.cores.iter().find(|c| c.1.distance(centre) < 1.0 && c.3).map(|c| c.0).expect("a core");
    let radius = w.peds.cores.iter().find(|c| c.0 == n).unwrap().2;
    let arm_seg = w.arm_ridden_in(n, path[0], (path[1] - path[0]).normalize()).unwrap();
    let (k, ap) = w.arm_signal(n, arm_seg).unwrap();
    let mut guard = 0;
    while !w.approach_green(k, ap) && guard < 400 {
        run(&mut w, 1);
        guard += 1;
    }
    let ids: Vec<CitizenId> = w.citizens.keys().take(3).collect();
    let d = (path[1] - path[0]).normalize();
    let far = on_path(&path, centre, out, -(radius + 1.0));
    rider(&mut w, ids[0], seeds(|c, _| c > 0.85, 1)[0], path);
    let mut held_on_green = 0;
    for t in 0..30 {
        stand(&mut w, &ids[1..], far, d);
        let green = w.approach_green(k, ap);
        run(&mut w, 1);
        let c = &w.citizens[ids[0]];
        assert!(c.pos.distance(centre) > radius - 0.35 && out_of(c.pos, centre, out) > 0.0, "tick {t}: rode into the junction with no room past it, at {:?}", c.pos);
        if green && c.pos.distance(c.prev_pos) < 0.01 {
            held_on_green += 1;
        }
    }
    assert!(held_on_green >= 5, "held at the core's edge on its greens: {held_on_green}");
}

/// [r29-cycling] Review rule 4.4: a wait for room is keyed by a node id, so
/// it is forgotten when the network changes (and never saved).
#[test]
fn a_wait_for_room_is_forgotten_when_the_roads_change() {
    let mut w = town();
    let id = w.citizens.keys().next().unwrap();
    w.peds.riders.insert(id, Rider { box_wait: Some((3, 4)), waiting: Some((RIDER_CORE_STOP | 3, 1)), ..Default::default() });
    w.refresh_crossings_now();
    let r = w.peds.riders[&id];
    assert_eq!(r.box_wait, None);
    assert_eq!(r.waiting, None, "a wait at a junction core is keyed by node too");
    w.peds.riders.insert(id, Rider { box_wait: Some((3, 4)), ..Default::default() });
    let ron = ron::to_string(&w.peds.riders[&id]).unwrap();
    assert!(!ron.contains("box_wait"), "not saved: {ron}");
}


/// [r29-cycling] Riders waiting for room past a junction are keyed by the
/// street they leave by, not the bearing their own ride leaves the box at:
/// a right turn and a straight ride into one street share the wait.
#[test]
fn riders_into_one_street_from_two_arms_share_the_wait_for_room() {
    let w = town();
    let (_, _, _, centre, out) = arm(&w);
    let n = w.roads.nodes.iter().position(|x| x.pos.distance(centre) < 1.0).map(|i| NodeId(i as u32)).unwrap();
    let side = Vec2::new(-out.y, out.x);
    let a = w.exit_arm(n, out * 9.0 + side * 2.5);
    let b = w.exit_arm(n, out * 9.0 - side * 2.5);
    assert_eq!(a, b, "one street, one key");
    assert_ne!(a, w.exit_arm(n, side * 9.0), "another street, another key");
}

/// [r29-cycling] No stop inside another junction: a stop that would stand
/// inside the core of a junction the rider has not entered (a close next
/// junction's stop line, the tail of its queue) is that core's edge; its
/// own junction's stop line is where it is.
#[test]
fn a_stop_inside_another_junction_is_moved_to_its_edge() {
    let w = town();
    let (_, _, _, centre, out) = arm(&w);
    let n = w.peds.cores.iter().find(|c| c.1.distance(centre) < 1.0).map(|c| c.0).expect("the crossroads' core");
    let r = w.peds.cores.iter().find(|c| c.0 == n).unwrap().2;
    let path = shoulder(&w, centre, out, 40.0, -40.0);
    let d = (path[1] - path[0]).normalize();
    let to_centre = (centre - path[0]).dot(d);
    // A stop just short of the middle: inside the core.
    let at = to_centre - 1.0;
    let short = w.short_of_cores(path[0], d, at, None);
    assert!(short < at - 1.0, "moved back: {short} < {at}");
    assert!((path[0] + d * short).distance(centre) >= r - 0.3, "to the core's edge");
    assert!((path[0] + d * (short + STOP_SHORT + 0.5)).distance(centre) < r + 0.5, "a metre short of it");
    assert_eq!(w.short_of_cores(path[0], d, at, Some(n)), at, "the junction's own stop stays");
}

/// [third fix pass] A compound junction: two signalled junctions with no
/// crosswalk 20 m apart on a street, where two avenues cross it, their
/// cores overlapping over the street's bike line. A rider at
/// the first one's edge sees the second one's red as no room past the
/// first (it would stand inside the first at the second's edge: DC2's node
/// 391 and (159,155)), and room once it is green.
#[test]
fn a_close_junctions_red_holds_a_rider_at_the_first_ones_edge() {
    let mut w = town_of(&[
        (vec![Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1),
        (vec![Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 3, 3),
        (vec![Vec2::new(20.0, -300.0), Vec2::new(20.0, 300.0)], 3, 3),
    ]);
    without_crosswalks(&mut w, Vec2::ZERO);
    without_crosswalks(&mut w, Vec2::new(20.0, 0.0));
    let core = |w: &World, p: Vec2| w.peds.cores.iter().find(|c| c.1.distance(p) < 1.0 && c.3).map(|c| (c.0, c.2)).expect("a core with no crosswalk");
    let ((n1, r1), (n2, r2)) = (core(&w, Vec2::ZERO), core(&w, Vec2::new(20.0, 0.0)));
    assert!(r1 + r2 > 20.0, "the cores overlap: {r1} + {r2}");
    // Eastbound on the avenue's shoulder.
    let d = Vec2::X;
    let street = w.roads.segment(w.roads.nearest_where(Vec2::new(-40.0, 0.0), |s| s.is_street()).expect("the street").0).half_width();
    let side = Vec2::new(-d.y, d.x) * (street - crate::roads::SHOULDER * 0.5);
    let edge = |r: f32| (r * r - side.length_squared()).max(0.0).sqrt();
    assert!(20.0 - edge(r2) < edge(r1), "the second's edge on the bike line lies inside the first");
    let start = Vec2::new(-edge(r1) - 1.5, 0.0) + side;
    let rest = vec![Vec2::new(120.0, 0.0) + side];
    let into2 = Vec2::new(20.0 - edge(r2) + 0.5, 0.0) + side;
    let arm2 = w.arm_ridden_in(n2, into2, d).expect("rides into the second along the avenue");
    let (k, ap) = w.arm_signal(n2, arm2).expect("the second is signalled");
    let id = w.citizens.keys().next().unwrap();
    until_red(&mut w, k, ap);
    // At the first one's edge (in the tick's snapshot of riders).
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], vec![start, rest[0]]);
    assert!(w.red_into(n2, into2, d), "the second's light is red for the ride");
    let mut feet = w.feet_begin();
    let mut r = Rider::default();
    assert!(!w.room_past_junction(id, &mut r, n1, start, 1.0, 0.0, &rest, 0, false, &mut feet), "no room past the first: the ride would stop inside it");
    assert!(r.box_wait.is_some(), "it waits for room at its edge (bounded by the safety nets)");
    let mut guard = 0;
    while !w.approach_green(k, ap) && guard < 400 {
        run(&mut w, 1);
        guard += 1;
    }
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], vec![start, rest[0]]);
    let mut feet = w.feet_begin();
    let mut r = Rider::default();
    assert!(w.room_past_junction(id, &mut r, n1, start, 1.0, 0.0, &rest, 0, false, &mut feet), "room on the second's green");
}

/// [third fix pass] A wait for room lasts only while the room check holds
/// the rider: one that waited for room and now stands at a red (no room
/// check) is no longer among those waiting, so it holds no place past the
/// junction against riders on the green.
#[test]
fn a_rider_at_a_red_holds_no_place_past_the_junction() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    until_red(&mut w, k, ap);
    let id = w.citizens.keys().next().unwrap();
    let node = w.walk.crossings[cr as usize].node.unwrap();
    let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 3.0, -80.0);
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
    w.peds.riders.insert(id, Rider { box_wait: Some((node.0, 0)), ..Default::default() });
    run(&mut w, 1);
    assert!(!w.approach_green(k, ap), "still red");
    assert_eq!(w.peds.riders[&id].box_wait, None, "waiting at the red, not for room");
    assert!(!w.feet_begin().box_rank.contains_key(&id), "not among those waiting for room");
}

/// [third fix pass] Route choice round a chronic jam: a junction where the
/// riders who stopped have been waiting several light cycles costs a ride
/// through it as much riding as the wait (`World::bike_route`); one that
/// keeps nobody longer than a cycle costs nothing, and the cost fades.
#[test]
fn riders_choose_a_way_round_a_junction_that_keeps_them_waiting() {
    let mut w = town_of(&[
        (vec![Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1),
        (vec![Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1),
        (vec![Vec2::new(-100.0, 0.0), Vec2::new(-100.0, 60.0), Vec2::new(100.0, 60.0), Vec2::new(100.0, 0.0)], 1, 1),
    ]);
    let near = |w: &World, p: Vec2| NodeId(w.roads.nodes.iter().position(|n| n.pos.distance(p) < 1.0 && !n.segments.is_empty()).expect("a node there") as u32);
    let (a, b, mid) = (near(&w, Vec2::new(-100.0, 0.0)), near(&w, Vec2::new(100.0, 0.0)), near(&w, Vec2::ZERO));
    let straight = w.bike_route(a, b).expect("a way");
    assert!(straight.contains(&mid), "straight through the crossroads");
    // A wait of about a light cycle: no cost.
    w.note_junction_wait(RIDER_CORE_STOP | mid.0, JAM_FREE_TICKS - 2.0);
    assert_eq!(w.junction_delay_m(mid), 0.0);
    assert!(w.bike_route(a, b).unwrap().contains(&mid));
    // Riders there wait an hour: the way round.
    for _ in 0..20 {
        w.note_junction_wait(RIDER_CORE_STOP | mid.0, 60.0);
    }
    assert!(w.junction_delay_m(mid) > 120.0, "worth more than the way round: {}", w.junction_delay_m(mid));
    assert!(!w.bike_route(a, b).unwrap().contains(&mid), "round the jam");
    // Forgotten a day later with nobody stopping there.
    run(&mut w, 24 * 60);
    assert!(w.junction_delay_m(mid) < 1.0, "faded: {}", w.junction_delay_m(mid));
    assert!(w.bike_route(a, b).unwrap().contains(&mid));
}

/// [fourth fix pass] The junctions' smoothed rider waits steer the riders'
/// routes, so a saved and loaded game keeps them (as the running game does),
/// and loses them only when the roads change.
#[test]
fn junction_waits_survive_a_save_and_go_with_a_road_change() {
    let mut w = town_of(&[
        (vec![Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1),
        (vec![Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1),
        (vec![Vec2::new(-100.0, 0.0), Vec2::new(-100.0, 60.0), Vec2::new(100.0, 60.0), Vec2::new(100.0, 0.0)], 1, 1),
    ]);
    run(&mut w, 2);
    let mid = NodeId(w.roads.nodes.iter().position(|n| n.pos.distance(Vec2::ZERO) < 1.0 && !n.segments.is_empty()).expect("the crossroads") as u32);
    for _ in 0..20 {
        w.note_junction_wait(RIDER_CORE_STOP | mid.0, 60.0);
    }
    let before = w.peds.junction_wait.clone();
    let mut back = World::from_ron(&w.to_ron().expect("saves")).expect("loads");
    run(&mut back, 1);
    run(&mut w, 1);
    assert_eq!(back.peds.junction_wait.get(&mid.0), w.peds.junction_wait.get(&mid.0), "the loaded game kept the junction's wait");
    assert!(back.peds.junction_wait.get(&mid.0).is_some_and(|x| x.0 > 30.0), "{before:?}");
    // A new street: node ids may name other junctions now.
    back.add_road(&[Vec2::new(-200.0, -150.0), Vec2::new(200.0, -150.0)], 1, 1);
    run(&mut back, 1);
    assert!(back.peds.junction_wait.get(&mid.0).is_none_or(|x| x.0 < 30.0), "forgotten with the road change");
}

/// [final pass] The escape (`dismount_across`): a rider held at a
/// junction's stop line two cycles (here: standing in its queue that long
/// before it reached the line) gets off at the red, walks the bike over the
/// crosswalks as a walker (onto each only on its walk light, waiting at the
/// kerb while it is off), and gets back on past the junction to ride on.
#[test]
fn a_rider_held_two_cycles_walks_across_on_the_walk_light_and_rides_on() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    let node = w.walk.crossings[cr as usize].node.unwrap();
    let (_, radius) = w.junction_box(node).expect("a junction box");
    until_red(&mut w, k, ap);
    let id = w.citizens.keys().next().unwrap();
    let line = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + STOP_SHORT + 0.5, -80.0);
    let path = vec![line[0], on_path(&line, centre, out, 0.0), on_path(&line, centre, out, -(radius + DISMOUNT_OUT_M + 2.0)), line[1]];
    let seed = seeds(|c, _| c > 0.85, 1)[0];
    rider(&mut w, id, seed, path);
    let (caution, hedonism) = driver_traits(seed);
    let tick = w.clock.tick;
    w.peds.riders.insert(id, Rider { caution, hedonism, stood_since: tick.saturating_sub(200).max(1), ..Default::default() });
    let (mut got_off, mut back_on, mut steps_on, mut on_now) = (None, None, 0, Vec::new());
    for t in 0..120 {
        run(&mut w, 1);
        let c = &w.citizens[id];
        if !c.activity.is_traveling() {
            break;
        }
        let afoot = w.peds.riders.get(&id).and_then(|r| r.afoot);
        if got_off.is_none() && afoot.is_some() {
            got_off = Some(t);
            assert!(!w.approach_green(k, ap), "got off at the red it was held at");
            assert_eq!((w.peds.dismounts_total, w.peds.dismounts_room_total), (1, 0), "counted as a dismount at a red");
        }
        // Onto a crosswalk only on its walk light.
        let now: Vec<u32> = w.peds.occupants.iter().filter(|x| x.1 == id).map(|x| x.0).collect();
        for &x in &now {
            if !on_now.contains(&x) && afoot.is_some() {
                steps_on += 1;
                assert!(matches!(w.crossing_control(x), Control::Signal { walk: true }), "tick {t}: stepped onto crosswalk {x} on its walk light");
            }
        }
        on_now = now;
        if got_off.is_some() && back_on.is_none() && afoot.is_none() {
            back_on = Some(t);
            assert!(out_of(c.pos, centre, out) < -radius, "back on past the junction: {:?}", c.pos);
        }
    }
    assert!(got_off.is_some(), "got off after two cycles held");
    assert!(steps_on >= 1, "walked over a crosswalk");
    assert!(back_on.is_some(), "got back on");
    assert!(!w.citizens[id].activity.is_traveling(), "and rode on to the end");
}

/// [final pass] Off the bike only for the walk across it got off for: a
/// ride replaced part way over (a closed way's reroute, a new trip) drops
/// the point it was to get back on at, and it rides at a bike's pace again.
#[test]
fn a_rider_whose_ride_is_replaced_mid_walk_gets_back_on() {
    let mut w = town();
    let id = w.citizens.keys().next().unwrap();
    let path = vec![Vec2::new(-150.0, -40.0), Vec2::new(-150.0, -140.0)];
    rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
    w.peds.riders.insert(id, Rider { afoot: Some(Vec2::new(5.0, 5.0)), ..Default::default() });
    run(&mut w, 1);
    assert_eq!(w.peds.riders.get(&id).and_then(|r| r.afoot), None, "no longer afoot");
    let c = &w.citizens[id];
    assert!(c.pos.distance(c.prev_pos) > w.config.walk_speed * 1.5, "rides at a bike's pace: {} m a tick", c.pos.distance(c.prev_pos));
}

/// [final pass] Held for room past the junction, a rider gets off and walks
/// across only where it would not get back on in the queue that held it.
#[test]
fn a_rider_held_for_room_does_not_walk_into_the_queue_that_held_it() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    let node = w.walk.crossings[cr as usize].node.unwrap();
    let (_, radius) = w.junction_box(node).expect("a junction box");
    let mut guard = 0;
    while !w.approach_green(k, ap) && guard < 400 {
        run(&mut w, 1);
        guard += 1;
    }
    let ids: Vec<CitizenId> = w.citizens.keys().take(3).collect();
    let line = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + STOP_SHORT + 0.5, -80.0);
    let path = vec![line[0], on_path(&line, centre, out, 0.0), on_path(&line, centre, out, -(radius + DISMOUNT_OUT_M + 2.0)), line[1]];
    let d = (line[1] - line[0]).normalize();
    // The queue that holds it: just past the junction, in both places abreast.
    stand(&mut w, &ids[1..], on_path(&line, centre, out, -(mid_out + CROSSWALK_HALF + 1.0)), d);
    rider(&mut w, ids[0], seeds(|c, _| c > 0.85, 1)[0], path.clone());
    let feet = w.feet_begin();
    let mut r = Rider { waiting: Some((cr, 0)), stood_since: 1, ..Default::default() };
    let pos = line[0];
    let mut p = path.clone();
    assert!(!w.dismount_across(ids[0], &mut r, cr, pos, &mut p, 1, true, &feet), "no walk across into the queue");
    assert!(r.afoot.is_none() && p == path);
    // [r45-crowd] Nor at a red: it is the same queue. Once that has cleared
    // off the way it does walk across.
    assert!(!w.dismount_across(ids[0], &mut r, cr, pos, &mut p, 1, false, &feet), "nor at a red");
    for &id in &ids[1..] {
        w.citizens[id].activity = Activity::Idle;
        w.peds.riders.remove(&id);
    }
    let feet = w.feet_begin();
    assert!(w.dismount_across(ids[0], &mut r, cr, pos, &mut p, 1, false, &feet), "walks across once it is clear");
    assert!(r.afoot.is_some());
}

/// [r45-crowd] Riders each in the way of the next, all the way around: streams
/// that cross without a light where every way on is full. Out of patience they
/// go on among each other, and all get away; at one such crossing of Harvey's
/// big city 1,300 riders stood in line for good.
#[test]
fn riders_each_in_the_way_of_the_next_all_get_away() {
    let mut w = town();
    let (middle, radius) = (Vec2::new(-150.0, 150.0), 16.0);
    let rows = (std::f32::consts::TAU * radius / FOLLOW_GAP) as usize;
    let mut row = [0; 2];
    let mut ids = more_people(&mut w, rows * 3);
    ids.retain(|&id| {
        let n = &mut row[bike_slot(id, 0) as usize];
        *n += 1;
        *n <= rows
    });
    assert!(row.iter().all(|&n| n >= rows), "both places abreast are full: {row:?} of {rows}");
    row = [0; 2];
    let start: Vec<Vec2> = ids.iter().enumerate().map(|(k, &id)| {
        let n = &mut row[bike_slot(id, 0) as usize];
        let first = std::f32::consts::TAU * *n as f32 / rows as f32;
        *n += 1;
        // Three quarters of the way around, and out.
        let mut path: Vec<Vec2> = (0..=40).map(|j| middle + Vec2::from_angle(first + j as f32 * 0.12) * radius).collect();
        path.push(middle + (path[40] - middle) * 12.0);
        let at = path[0];
        rider(&mut w, id, 1 + k as u64, path);
        // (Under way, not just out of a door.)
        if let Activity::Traveling { idx, .. } = &mut w.citizens[id].activity {
            *idx = 1;
        }
        at
    }).collect();
    run(&mut w, 3);
    let stood = ids.iter().zip(&start).filter(|(&id, at)| w.citizens[id].pos.distance(**at) < 0.5).count();
    assert!(stood > ids.len() / 2, "each in the way of the next: {stood} of {} stand", ids.len());
    run(&mut w, 60);
    let left = ids.iter().filter(|&&id| w.citizens[id].activity.is_traveling() && w.citizens[id].pos.distance(middle) < radius + 5.0).count();
    assert_eq!(left, 0, "of {} riders, still in the ring", ids.len());
}

/// [r45-apart] A driver who has waited `TURN_GAP_WAIT_S` to turn right across a stream of
/// bikes that never ends goes before the next of them (in Hong Kong one stood there for
/// 15 minutes, the queue behind it back to the corner before).
#[test]
fn a_driver_held_by_a_stream_of_bikes_gets_to_turn_right() {
    let mut w = town();
    let (cr, k, ap, centre, out) = arm(&w);
    let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
    let net = &w.traffic.net;
    let right = net.intersections[k].connectors.iter().find(|&&(l, a)| a == ap && net.lanes[l as usize].turn > 0).expect("a right turn").0;
    let (from, on) = (net.lanes[right as usize].prev[0], net.lanes[right as usize].next[0]);
    let (len, end) = (net.lanes[from as usize].length, net.lanes[on as usize].length * 0.5);
    let car = w.traffic.spawn_car(CitizenId::default(), None, vec![from, right, on], len - 30.0, end, 0);
    let id = w.citizens.keys().next().unwrap();
    let seed = seeds(|c, _| c > 0.85, 1)[0];
    let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0, -80.0);
    let (mut waited, mut turned): (f32, bool) = (0.0, false);
    for _ in 0..120 {
        // There is always one more riding straight in.
        rider(&mut w, id, seed, path.clone());
        run(&mut w, 1);
        let c = &w.traffic.cars[car];
        turned = c.route[c.idx] == right && c.s > 4.0 || c.route[c.idx] == on;
        if turned {
            break;
        }
        if matches!(w.traffic.stop_reason(car), crate::traffic::StopReason::Pedestrians { .. }) {
            waited = waited.max(c.stalled);
        }
    }
    assert!(turned, "it got to turn (it gave way for {waited:.0} s)");
    assert!(waited >= crate::crossing_rule::TURN_GAP_WAIT_S - 5.0, "after giving way for a while: {waited:.0} s");
    assert!(w.peds.rider_wait_why[WaitWhy::Turner as usize] > 0, "a rider let it go first");
}
