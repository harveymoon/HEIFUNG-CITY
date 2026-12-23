//! [r42-hkbugs] The bugs the 40-day Hong Kong run met: how far it is on
//! foot across a harbor, people left in a tunnel that closed, what a
//! buy-out costs and who must move, crews, a tunnel's walkways, shops with
//! an office's name, the cable tool's land and the starting railway.

use super::*;
use crate::services::{Placeable, ServiceKind};
use crate::world::test_util::{finish_all, rect, run, TestCity};

const T: f32 = crate::roads::TUNNEL_DEPTH;

fn flat() -> World {
    TestCity::flat().quiet().treasury(2_000_000.0).build()
}

/// Two streets 200 m apart (a harbor between them, say), joined only by a
/// road around the far east end. Plots along both (a sidewalk has a node at
/// each).
fn two_banks() -> World {
    let mut w = flat();
    w.add_road(&[Vec2::new(-800.0, 0.0), Vec2::new(800.0, 0.0), Vec2::new(800.0, 200.0), Vec2::new(-800.0, 200.0)], 1, 1);
    for y in [-58.0, 208.0] {
        w.add_zone(rect(-700.0, y, 390.0, 50.0), LandUse::Residential);
    }
    w
}

fn person(w: &mut World, at: Vec2) -> CitizenId {
    let mut c = Citizen::newcomer("Rook Reyes".into(), 7, 30, None, None, at, 0);
    c.next_decision_tick = u64::MAX;
    w.citizens.insert(c)
}

/// (B14) The far bank counts as far as it is to walk; along the street, as
/// the crow flies.
#[test]
fn how_far_on_foot_goes_around_the_harbor() {
    let w = two_banks();
    let (a, b) = (Vec2::new(-700.0, 8.0), Vec2::new(-700.0, 192.0));
    let (pts, _) = w.walk.route(a, b).expect("a way around");
    let walked = crate::geom::path_length(&pts);
    assert!(walked > 2800.0, "{walked}");
    let d = w.on_foot(a, b);
    assert!(d > walked / crate::walk::USUAL_DETOUR * 0.9 && d <= walked / crate::walk::USUAL_DETOUR * 1.02, "{d} for a walk of {walked}");
    let c = Vec2::new(-400.0, 8.0);
    assert!((w.on_foot(a, c) - a.distance(c)).abs() < 1.0, "{}", w.on_foot(a, c));
}

/// (B14) Of a near shop over the water and a further one on this side, the
/// one on this side is the nearer to walk to.
#[test]
fn a_shop_over_the_water_is_not_the_near_one() {
    let mut w = two_banks();
    w.add_zone(rect(-790.0, 208.0, 60.0, 50.0), LandUse::Commercial);
    w.add_zone(rect(-300.0, -58.0, 60.0, 50.0), LandUse::Commercial);
    let shop = |w: &mut World, north: bool| {
        let l = w.lots.iter().find(|(_, l)| l.usable() && l.land_use == LandUse::Commercial && (l.center.y > 100.0) == north).map(|(id, _)| id).expect("a plot");
        w.build_on(l);
        let b = w.lots[l].building.unwrap();
        w.finish_construction(b);
        let mut z = Business::new(BusinessKind::Grocery, 6);
        z.stock.insert(Resource::Groceries, 500.0);
        w.set_business(b, Some(z));
        b
    };
    let (_over, here) = (shop(&mut w, true), shop(&mut w, false));
    let c = person(&mut w, Vec2::new(-700.0, 8.0));
    w.clock.tick = 12 * 60;
    assert_eq!(w.choose_shop(c, Resource::Groceries, Vec2::new(-700.0, 8.0)), Some(here));
}

/// (B14) People out too far from home to walk go home while the metro still
/// runs; and nobody goes out by it when it will not bring them back.
#[test]
fn people_out_over_the_harbor_take_the_last_metro_home() {
    let mut w = two_banks();
    for (x, y) in [(-650.0, 230.0), (-330.0, -30.0)] {
        w.place_building(Placeable::MetroStation, Vec2::new(x, y)).expect("a station");
    }
    w.add_zone(rect(-300.0, -58.0, 100.0, 50.0), LandUse::Commercial);
    let build = |w: &mut World, lu: LandUse, north: bool| {
        // The far ends: homes in the west, the bar in the east.
        let west = |l: &Lot| if north { l.center.x } else { -l.center.x };
        let l = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == lu && l.building.is_none() && (l.center.y > 100.0) == north).min_by(|a, b| west(a.1).total_cmp(&west(b.1))).map(|(id, _)| id).expect("a plot");
        w.build_on(l);
        w.lots[l].building.unwrap()
    };
    let (home, bar) = (build(&mut w, LandUse::Residential, true), build(&mut w, LandUse::Commercial, false));
    finish_all(&mut w);
    let stations: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.metro).map(|(id, _)| id).collect();
    let line = w.add_metro_line(&stations).expect("a line");
    let (door, there) = (w.building_entrance(home).unwrap(), w.building_entrance(bar).unwrap());
    let day = 1440 * 5;
    let runs = |w: &World, m: u64| w.rides_at(&w.metro_doors(), there, door, day + m);
    let last = (12 * 60..25 * 60).rev().find(|m| runs(&w, *m)).expect("the metro takes them home");
    assert!(!runs(&w, last + 1) && w.on_foot(there, door) > 2000.0, "{line:?}");
    let hid = move_in(&mut w, home);
    let c = w.households[hid].members[0];
    let put_out = |w: &mut World| {
        let x = &mut w.citizens[c];
        (x.pos, x.prev_pos, x.inside, x.activity, x.next_decision_tick) = (there, there, None, Activity::Idle, u64::MAX);
    };
    // Three hours before the last ride they stay out; an hour before it, home.
    put_out(&mut w);
    w.clock.tick = day + last - 180;
    w.catch_the_last_train();
    assert!(matches!(w.citizens[c].activity, Activity::Idle), "still early");
    w.clock.tick = day + last - 60;
    w.catch_the_last_train();
    assert!(w.citizens[c].transit.is_some(), "on the way to the metro: {:?}, {}", w.citizens[c].activity, w.citizens[c].thought);
    // Nor does a crew that answers 911 calls leave its shift for it; anyone
    // else at work does.
    w.buildings[bar].service = Some(crate::services::ServiceSite { kind: ServiceKind::Fire, tier: Tier::Low });
    let at_work = |w: &mut World| {
        put_out(w);
        let x = &mut w.citizens[c];
        (x.work, x.inside, x.activity, x.transit) = (Some(bar), Some(bar), Activity::Working, None);
        w.catch_the_last_train();
        matches!(w.citizens[c].activity, Activity::Working)
    };
    assert!(at_work(&mut w), "the fire crew sees its shift out");
    w.buildings[bar].service = None;
    assert!(!at_work(&mut w), "the bar's staff do not");
    w.citizens[c].work = None;
    // At home then, an outing over there is not made: no ride back.
    let x = &mut w.citizens[c];
    (x.pos, x.inside, x.activity, x.transit) = (door, Some(home), Activity::AtHome, None);
    w.travel_to(c, Some(bar), Purpose::Visit(LandUse::Commercial));
    assert!(matches!(w.citizens[c].activity, Activity::AtHome) && w.citizens[c].thought.contains("Not today"), "{:?}", w.citizens[c].activity);
}

/// A street tunnel with a long cutting at its south end: the joint at the
/// foot of the cutting, deep down and far from any walkway.
fn harbor_tunnel() -> (World, GestureId) {
    let mut w = flat();
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(-400.0, 900.0), Vec2::new(400.0, 900.0)], 1, 1);
    let had = w.project.take();
    let id = w.add_gesture(Gesture::Road {
        points: vec![Vec2::new(0.0, 0.0), Vec2::new(0.0, 250.0), Vec2::new(0.0, 700.0), Vec2::new(0.0, 900.0)],
        lanes_fwd: 1,
        lanes_bwd: 1,
        curved: false,
        kind: RoadKind::Street,
        elevation: vec![0.0, 2.0 * T, 2.0 * T, 0.0],
        car_only: Some(false),
    });
    w.implement();
    w.project = had;
    (w, id)
}

/// People on foot down in the tunnel of `harbor_tunnel`, one on each leg of
/// the way from its south end to `to`'s door (or the far street).
fn people_down(w: &mut World, to: Option<BuildingId>) -> Vec<CitizenId> {
    let north = to.and_then(|b| w.building_entrance(b)).unwrap_or(Vec2::new(20.0, 892.0));
    let (mut path, _) = w.walk.route(Vec2::new(-20.0, 8.0), north).expect("a walk through the tunnel");
    path.push(north);
    let mut down = Vec::new();
    for idx in 1..path.len() {
        let at = path[idx - 1].lerp(path[idx], 0.5);
        if at.y > 60.0 && at.y < 840.0 {
            let c = person(w, at);
            let x = &mut w.citizens[c];
            x.mode = TravelMode::Walk;
            x.activity = Activity::Traveling { to, purpose: if to.is_some() { Purpose::Home } else { Purpose::Wander }, path: path.clone(), idx };
            down.push(c);
        }
    }
    assert!(down.len() >= 3, "people down in the bore and the cuttings: {}", down.len());
    down
}

/// The road `id` set to Cars only.
fn close_to_walkers(w: &mut World, id: GestureId) {
    let Some(Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, .. }) = w.gesture(id) else { panic!("a road") };
    let had = w.project.take();
    w.set_gesture(id, Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, car_only: Some(true) }, true);
    w.implement();
    w.project = had;
}

/// (B15) Everyone down in a tunnel that closes to walkers comes up where
/// there is a walkway and goes on; nobody is left standing in the harbor.
#[test]
fn nobody_is_left_in_a_tunnel_that_closes() {
    let (mut w, id) = harbor_tunnel();
    let down = people_down(&mut w, None);
    close_to_walkers(&mut w, id);
    // (Whoever has no way on to the far bank decides again at once.)
    for &c in &down {
        w.citizens[c].next_decision_tick = 0;
    }
    run(&mut w, 120);
    for &c in &down {
        let p = w.citizens[c].pos;
        assert!(w.walk.nearest(p, 60.0).is_some(), "{c:?} is left at {p}, no walkway within 60 m");
    }
}

/// (B15) People on their way home to the far bank when the tunnel closes
/// walk out of it; none is at home the minute they reach the portal
/// (hk_d28: 45 people, 2 to 3 km over the harbor).
#[test]
fn nobody_in_a_tunnel_that_closes_appears_on_the_far_bank() {
    let (mut w, id) = harbor_tunnel();
    w.add_zone(rect(-300.0, 842.0, 200.0, 50.0), LandUse::Residential);
    let l = w.lots.iter().find(|(_, l)| l.usable() && l.land_use == LandUse::Residential).map(|(id, _)| id).expect("a plot");
    w.build_on(l);
    finish_all(&mut w);
    let far = w.lots[l].building.unwrap();
    let down = people_down(&mut w, Some(far));
    close_to_walkers(&mut w, id);
    let at = |w: &World, c: CitizenId| w.citizens[c].inside.and_then(|b| w.building_entrance(b)).unwrap_or(w.citizens[c].pos);
    let mut was: Vec<Vec2> = down.iter().map(|&c| at(&w, c)).collect();
    for minute in 0..60 {
        run(&mut w, 1);
        for (p, &c) in was.iter_mut().zip(&down) {
            let now = at(&w, c);
            assert!(now.distance(*p) < 200.0, "{c:?} went {:.0} m in minute {minute}: {p} to {now}, inside {:?}", now.distance(*p), w.citizens[c].inside);
            *p = now;
        }
    }
    for (p, c) in was.iter().zip(&down) {
        assert!(w.walk.nearest(*p, 60.0).is_some(), "{c:?} is left at {p}, no walkway within 60 m");
    }
}

/// (B14) A terminal too far to walk to with nothing else going there: no
/// outing over the water is made, on foot or otherwise; home it is walked
/// to, and not with "not today" in mind.
#[test]
fn a_ferry_pier_hours_away_is_walked_to_only_for_home() {
    // A street with bends enough on from the town's: some 3 km on foot.
    let bends = |away: f32| {
        let mut s = super::islands_tests::isle();
        let (side, flow) = (-s.out, s.flow * away);
        let w = &mut s.w;
        let foot = w.roads.alive_segments().filter(|(_, x)| x.is_street() && !x.is_motorway()).map(|(id, _)| w.roads.segment_points(id)).flat_map(|(a, b)| [a, b]).filter(|p| (*p - s.at).dot(side) > 0.0 && p.distance(s.at) < 480.0).max_by(|a, b| (*a - s.at).dot(flow).total_cmp(&(*b - s.at).dot(flow)))?;
        let mut pts = vec![foot];
        for k in 1..=12 {
            let near = foot + flow * (45.0 * k as f32) + side * 20.0;
            let far = near + side * 260.0;
            pts.extend(if k % 2 == 1 { [near, far] } else { [far, near] });
        }
        w.add_road(&pts, 1, 1);
        w.refresh_connectivity();
        let end = *pts.last().unwrap();
        let far = w.on_foot(end, w.building_entrance(s.town).unwrap());
        (far > trips::WALK_FAR).then_some((s, end))
    };
    let (mut s, end) = [1.0, -1.0].into_iter().find_map(bends).expect("a pier hours away on foot");
    let w = &mut s.w;
    super::islands_tests::until(w, 11 * 60);
    for (purpose, goes) in [(Purpose::Visit(LandUse::Residential), false), (Purpose::Home, true)] {
        let c = person(w, end);
        w.citizens[c].home = goes.then_some(s.home);
        w.travel_to(c, Some(s.home), purpose);
        let x = &w.citizens[c];
        assert_eq!(x.activity.is_traveling(), goes, "{purpose:?}: {}, {}", x.activity.label(), x.thought);
        assert_eq!(x.thought.contains("Not today"), !goes, "{purpose:?}: {}", x.thought);
        assert_eq!(w.ports.to_pier.iter().any(|t| t.citizen == c), goes);
        assert_eq!(w.travel.trips(c).count() > 0, goes, "a trip not made is not in the history");
    }
}

/// (B15) Someone down in the harbor, off every walkway, who is bound for an
/// island after the last boat: that they must wait for the boat was all
/// they were told, and they stood there. Ashore first, then the boat.
#[test]
fn someone_in_the_harbor_bound_for_an_island_comes_ashore() {
    let mut s = super::islands_tests::isle();
    let w = &mut s.w;
    super::islands_tests::until(w, 2 * 60);
    // Nearer the town's streets than the island's.
    let town_side = |w: &World, p: Vec2| w.roads.nearest_street(p).is_some_and(|(_, _, q)| (q - s.at).dot(s.out) < 0.0);
    let out = (0..60)
        .flat_map(|k| (0..12).map(move |j| (k, j)))
        .map(|(k, j)| s.at + s.flow * (10.0 * k as f32 - 300.0) - s.out * (4.0 * j as f32))
        .find(|p| w.open_water_at(*p) && town_side(w, *p) && w.ashore_from(*p, None).is_some())
        .expect("open water off every walkway");
    let c = person(w, out);
    w.travel_to(c, Some(s.home), Purpose::Visit(LandUse::Residential));
    let shore = match &w.citizens[c].activity {
        Activity::Traveling { path, .. } => *path.last().unwrap(),
        a => panic!("still in the water: {a:?}, {}", w.citizens[c].thought),
    };
    assert!(w.walk.nearest(shore, 5.0).is_some(), "makes for the walkways: {shore}");
}

/// A street of homes with people in them, and a park at its end.
fn homes_and_a_park() -> World {
    let mut w = flat();
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(-400.0, 300.0), Vec2::new(400.0, 300.0)], 1, 1);
    w.add_zone(rect(-300.0, 8.0, 420.0, 50.0), LandUse::Residential);
    w.add_zone(rect(160.0, 8.0, 100.0, 60.0), LandUse::Park);
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none()).map(|(id, _)| id).collect();
    for l in lots {
        w.build_on(l);
    }
    finish_all(&mut w);
    w
}

/// A household of two with work-sized incomes in `home`.
fn move_in(w: &mut World, home: BuildingId) -> HouseholdId {
    let at = w.building_entrance(home).unwrap();
    let hid = w.households.insert(Household { members: Vec::new(), home: Some(home), money: 500.0, groceries: 10.0, rent_stress_days: 0, moved_day: 0, notice: None });
    for k in 0..2 {
        let mut c = Citizen::newcomer(format!("Reyes {k}"), 40 + k, 40, Some(home), Some(hid), at, 0);
        c.income = 150.0;
        c.inside = Some(home);
        c.activity = Activity::AtHome;
        c.next_decision_tick = u64::MAX;
        let id = w.citizens.insert(c);
        w.households[hid].members.push(id);
        w.buildings[home].residents.push(id);
    }
    w.buildings[home].households.push(hid);
    hid
}

/// (B11, B6) What the plan lists for a buy-out is what implementing
/// charges, to the dollar, on a ledger line of its own; a park costs
/// nothing.
#[test]
fn a_plan_charges_the_buy_out_it_shows_and_a_park_costs_nothing() {
    let mut w = homes_and_a_park();
    let park = w.buildings.iter().find(|(_, b)| b.land_use == LandUse::Park).map(|(id, _)| id).expect("a park");
    assert_eq!(w.buy_out_price(park), 0.0, "the city's own ground");
    let home = w.buildings.iter().find(|(_, b)| b.land_use == LandUse::Residential).map(|(id, _)| id).unwrap();
    move_in(&mut w, home);
    let c = w.lots[w.buildings[home].lot].center;
    w.new_project(Some("Side street"));
    w.add_gesture(Gesture::Road { points: vec![Vec2::new(c.x, 0.0), Vec2::new(c.x, 300.0)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
    let impact = w.plan_impact(&w.active_project_check());
    assert!(impact.lost.iter().any(|r| r.building == home && r.households == 1 && r.residents == 2), "{:?}", impact.lost);
    let shown: f64 = impact.lost.iter().map(|r| r.value).sum();
    assert!(shown > 1_000.0 && shown < 100_000.0 * impact.lost.len() as f64, "a price in the city's own scale: {shown}");
    assert!(impact.lost_line().is_some_and(|l| l.contains("1 household (2 people) must move")), "{:?}", impact.lost_line());
    let before = w.economy.treasury;
    let works = w.active_project_check().cost.total() as f64;
    w.try_implement().expect("implemented");
    assert!(((before - w.economy.treasury) as f64 - shown - works).abs() < 1.0, "charged {} for {shown} and {works}", before - w.economy.treasury);
    assert!((w.economy.ledger.today_of(crate::economy::Flow::BuyOuts) as f64 + shown).abs() < 1.0);
}

/// (B11) Road works the treasury cannot pay with their buy-outs are refused,
/// and say so before; the game's own works charge nothing.
#[test]
fn road_works_whose_buy_out_the_city_cannot_pay_are_refused() {
    let mut w = homes_and_a_park();
    let home = w.buildings.iter().find(|(_, b)| b.land_use == LandUse::Residential).map(|(id, _)| id).unwrap();
    let c = w.lots[w.buildings[home].lot].center;
    let road = Gesture::Road { points: vec![Vec2::new(c.x, 0.0), Vec2::new(c.x, 300.0)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None };
    w.new_project(Some("Side street"));
    w.add_gesture(road);
    let check = w.active_project_check();
    // The road works and the buy-outs, in one sum: the treasury has more
    // than either alone, not both.
    let (works, buy_outs) = (check.cost.total() as f64, w.buy_outs_cost(&check.lost));
    let shown = works + buy_outs;
    assert!(works > 100.0 && buy_outs > 1_000.0 && check.refusal.is_none(), "{works}, {buy_outs}, {:?}", check.refusal);
    w.economy.treasury = (shown - works.min(buy_outs) * 0.5) as f32;
    let why = w.active_project_check().refusal.expect("shown as refused");
    assert!(why.contains("the road works cost") && why.contains("buying out") && why.contains("together") && why.contains("the treasury has"), "{why}");
    let had = w.economy.treasury;
    assert_eq!(w.try_implement(), Err(why));
    assert!(w.project.is_some() && w.economy.treasury == had && w.buildings[home].demolition.is_none(), "nothing is built, taken or paid");
    // With just enough it is built, and the city is not in the red for it.
    w.economy.treasury = shown as f32 + 500.0;
    w.try_implement().expect("implemented");
    assert!((w.economy.treasury - 500.0).abs() < 2.0, "{}", w.economy.treasury);
}

/// (B11) A rebuild nobody was shown a price for charges none: the roads a
/// load lays again take a building the save's rules had left standing.
#[test]
fn a_rebuild_on_load_buys_nobody_out() {
    let mut w = homes_and_a_park();
    let home = w.buildings.iter().find(|(_, b)| b.land_use == LandUse::Residential).map(|(id, _)| id).unwrap();
    let c = w.lots[w.buildings[home].lot].center;
    let had = w.economy.treasury;
    w.master.gestures.insert(GestureId(9_999), Gesture::Road { points: vec![Vec2::new(c.x, 0.0), Vec2::new(c.x, 300.0)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
    w.rebuild_from_master();
    assert!(w.buildings.get(home).is_none_or(|b| b.demolition.is_some()), "the road runs over it");
    assert_eq!((w.economy.treasury, w.economy.ledger.today_of(crate::economy::Flow::BuyOuts)), (had, 0.0));
}

/// (B11) A city building over two plots, each with a home on it: what the
/// check shows for them is what is charged (the first was priced on the
/// whole joined site), and what the treasury is held to.
#[test]
fn a_building_over_two_plots_costs_what_the_check_shows() {
    let mut w = homes_and_a_park();
    let what = Placeable::Service(ServiceKind::TrashDepot, Tier::Low);
    let homes: Vec<Vec2> = w.buildings.values().filter(|b| b.land_use == LandUse::Residential).map(|b| w.lots[b.lot].center).collect();
    let (at, site) = homes.into_iter().filter_map(|p| Some((p, w.placement_problem_at(what, p).ok()?))).find(|(_, s)| s.lot.is_some() && !s.joined.is_empty()).expect("homes it joins the plots of");
    let (taken, shown) = w.site_buy_outs(&site);
    assert!(taken.len() >= 2 && shown > 0.0, "{taken:?} {shown}");
    let cost = what.cost();
    w.economy.treasury = cost + shown as f32 - 100.0;
    assert!(w.placement_problem_at(what, at).is_err_and(|e| e.contains("buying out")));
    assert!(w.place_building(what, at).is_err() && w.economy.treasury == cost + shown as f32 - 100.0);
    w.economy.treasury = cost + shown as f32 + 100.0;
    w.place_building(what, at).expect("placed");
    assert!((w.economy.treasury - 100.0).abs() < 2.0, "shown {shown} and {cost}; left with {}", w.economy.treasury);
    assert!((w.economy.ledger.today_of(crate::economy::Flow::BuyOuts) as f64 + shown).abs() < 1.0);
    let told = w.drain_events().into_iter().filter(|e| matches!(e, SimEvent::Expropriated(..))).count();
    assert_eq!(told, taken.len(), "each bought out once");
}

/// (B11) A bus depot put down by the Transit tool on a plot with homes: held
/// to its own price and theirs, like the Build tool's.
#[test]
fn a_depot_counts_what_stands_on_its_plot() {
    let mut w = homes_and_a_park();
    let homes: Vec<LotId> = w.buildings.values().filter(|b| b.land_use == LandUse::Residential).map(|b| b.lot).collect();
    let lot = homes.into_iter().find(|l| w.placement_problem(Placeable::BusDepot, *l).is_none()).expect("homes on a plot big enough");
    let taken = w.buy_outs_on([lot]);
    let shown = w.buy_outs_cost(&taken) as f32;
    assert!(shown > 1_000.0, "{shown}");
    let had = crate::transit::DEPOT_COST + shown - 100.0;
    w.economy.treasury = had;
    assert!(w.build_depot(lot).is_err_and(|e| e.contains("buying out")));
    assert!(w.economy.treasury == had && w.buildings[taken[0]].demolition.is_none(), "nothing taken or paid");
    w.economy.treasury = had + 200.0;
    w.build_depot(lot).expect("a depot");
    assert!((w.economy.treasury - 100.0).abs() < 2.0, "left with {}", w.economy.treasury);
    // Nothing bought out costs 0, not -0 (the remote check printed -0.0).
    assert!(w.buy_outs_cost(&[]).is_sign_positive());
}

/// (B13) A city building over homes: the check says who must move and what
/// it costs, that is charged with its own price, and the household is in
/// another home a minute later.
#[test]
fn a_household_bought_out_for_a_city_building_moves_the_same_minute() {
    let mut w = homes_and_a_park();
    let what = Placeable::Service(ServiceKind::Dispatch, Tier::Low);
    let home = w.buildings.iter().find(|(_, b)| b.land_use == LandUse::Residential && w.placement_problem(what, b.lot).is_none()).map(|(id, _)| id).expect("a home it fits on");
    let hid = move_in(&mut w, home);
    let at = w.lots[w.buildings[home].lot].center;
    let site = w.placement_site(what, at).unwrap();
    assert!(w.site_takes(&site).is_some_and(|s| s.contains("1 household (2 people) must move")), "{:?}", w.site_takes(&site));
    let price = w.buy_out_price(home);
    let before = w.economy.treasury;
    w.place_building(what, at).expect("placed");
    assert!(((before - w.economy.treasury) as f64 - price - what.cost() as f64).abs() < 1.0);
    assert_eq!(w.households[hid].home, None);
    run(&mut w, 1);
    let new = w.households[hid].home.expect("housed the same minute");
    assert!(new != home && w.households[hid].members.iter().all(|m| w.citizens[*m].home == Some(new)));
    // With no money for the buy-out it is refused, and says so.
    let next = w.placement_site(what, w.lots[w.buildings[new].lot].center).unwrap();
    w.economy.treasury = what.cost() + 1.0;
    assert!(w.site_problem(what, &next).is_some_and(|s| s.contains("buying out")), "{:?}", w.site_problem(what, &next));
}

/// (B9) A station still going up has vehicles and no crew: it is not "2 of
/// 4 have a crew", and the way out is not to hire where every post is
/// filled.
#[test]
fn a_station_being_built_is_not_a_station_short_of_crews() {
    let mut w = TestCity::flat().quiet().treasury(2_000_000.0).with(|c| c.civic_sites = true).build();
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    let clinic = w.place_building(Placeable::Service(ServiceKind::Health, Tier::Low), Vec2::new(-200.0, 30.0)).expect("a clinic");
    w.finish_construction(clinic);
    for k in 0..w.buildings[clinic].jobs as u64 {
        let c = person(&mut w, Vec2::new(-200.0, 8.0));
        w.citizens[c].seed = k;
        w.assign_job(c, clinic);
    }
    let hospital = w.place_building(Placeable::Service(ServiceKind::Health, Tier::Mid), Vec2::new(200.0, 30.0)).expect("a hospital");
    assert!(!w.buildings[hospital].operating(), "a building site");
    let f = w.service_fleet(ServiceKind::Health);
    assert_eq!((f.stations, f.units, f.crewed, f.empty_posts), (1, 1, 1, 0), "{f:?}");
    let fix = f.fix("clinic or hospital");
    assert!(fix.contains("opens about day") && !fix.contains("hire"), "{fix}");
    let gone = w.buildings[clinic].workers.pop().unwrap();
    w.citizens[gone].work = None;
    w.buildings[clinic].workers.truncate(1);
    let fix = w.service_fleet(ServiceKind::Health).fix("clinic or hospital");
    assert!(fix.contains("let yours hire"), "{fix}");
    let mut f = w.service_fleet(ServiceKind::Health);
    (f.units, f.crewed, f.empty_posts) = (2, 1, 1);
    assert!(f.fix("clinic").contains("1 post is empty"), "{}", f.fix("clinic"));
}

/// (B5) A street tunnel drawn with no use set is laid with the use it
/// shows, Mixed, walkways and all.
#[test]
fn a_new_tunnel_that_reads_mixed_has_its_walkways() {
    let mut w = flat();
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(-400.0, 400.0), Vec2::new(400.0, 400.0)], 1, 1);
    let pts = vec![Vec2::new(0.0, 0.0), Vec2::new(0.0, 120.0), Vec2::new(0.0, 280.0), Vec2::new(0.0, 400.0)];
    let mut req = DrawRequest::new(pts, vec![0.0, T, T, 0.0], RoadKind::Street, 1, 1, None);
    req.snapped = vec![true, false, false, true];
    let road = w.plan_road(&req).map_err(|e| e.why).expect("a tunnel");
    w.add_gesture(road.gesture);
    w.try_implement().unwrap();
    let bore = w.roads.alive_segments().find(|(_, s)| s.tunnel).expect("a bore").1;
    assert!(bore.walkable() && bore.road_use() == crate::roads::RoadUse::Mixed);
    assert!(w.walk.route(Vec2::new(-20.0, 8.0), Vec2::new(-20.0, 392.0)).is_some(), "people walk through");
}

/// (B8) A path from a dock's stub to a park's gate, and the park's own walks
/// on into town: people can walk to the dock. And a path dropped by the
/// stub's end starts at it.
#[test]
fn a_path_through_a_park_joins_a_pier_to_the_city() {
    let mut w = flat();
    // The town, a park on its south side, and a stub out in the open.
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    w.add_zone(rect(-250.0, 8.0, 150.0, 50.0), LandUse::Residential);
    w.add_zone(rect(-40.0, -68.0, 80.0, 60.0), LandUse::Park);
    let park = w.lots.iter().find(|(_, l)| l.land_use == LandUse::Park).map(|(id, _)| id).expect("a park plot");
    w.build_on(park);
    finish_all(&mut w);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, -330.0)], 1, 1);
    let end = Vec2::new(0.0, -300.0);
    let snapped = w.roads.dead_end_near(Vec2::new(4.0, -296.0), 12.0).expect("the stub's end").0;
    assert!(snapped.distance(end) < 0.1, "{snapped}");
    let stub_walk = w.walk_comp_at(Vec2::new(7.0, -315.0)).expect("the stub's sidewalk");
    assert!(!w.city_walks(|_| true).contains(&stub_walk), "cut off");
    let gate = w.grounds_junctions().iter().map(|j| j.pos).filter(|p| p.x.abs() < 60.0).min_by(|a, b| a.y.total_cmp(&b.y)).expect("a gate on the south side");
    w.add_path(&[end, gate]);
    let (s, t) = (w.roads.nearest_street(end).unwrap().0, w.roads.nearest_street(Vec2::ZERO).unwrap().0);
    assert_ne!(w.road_component(w.roads.segment(s).a), w.road_component(w.roads.segment(t).a), "no street or path leads all the way: the park does");
    let stub_walk = w.walk_comp_at(Vec2::new(7.0, -315.0)).unwrap();
    assert!(w.city_walks(|_| true).contains(&stub_walk), "people walk in through the park");
}

/// (B7) A grocery in an old office takes a grocery's name; a name a player
/// gave, or its own trade's, stays.
#[test]
fn a_grocery_does_not_keep_an_offices_name() {
    use crate::names::name_misfits;
    for n in ["Zenith Capital", "Vellane Analytics", "Aramund Systems", "Fulcrum Partners", "Fulcrum Data"] {
        assert!(name_misfits(n, BusinessKind::Grocery), "{n}");
        assert!(!name_misfits(n, BusinessKind::Office), "{n}");
    }
    for n in ["Lucky Mart", "Kwik-E-Fresh", "Harvey's Corner", "Neon 24/7"] {
        assert!(!name_misfits(n, BusinessKind::Grocery), "{n}");
    }
}

/// (B12) The cable tool takes the city's land, out to its edge.
#[test]
fn a_cable_station_may_stand_anywhere_on_the_citys_land() {
    let w = flat();
    for p in [Vec2::new(-600.0, 1500.0), Vec2::new(1400.0, 1450.0), Vec2::new(-1700.0, -500.0)] {
        let r = w.cable_station_site(p, cable::SiteWant::Auto);
        assert!(!r.as_ref().is_err_and(|e| e.contains("off the")), "{p}: {r:?}");
    }
    assert!(w.cable_station_site(Vec2::new(1900.0, 0.0), cable::SiteWant::Auto).is_err_and(|e| e.contains("off the city's land")));
}

/// (Item 9) A new game's railway is a main line: double track all along, on
/// a generated map. (On a real site: `real_site_tests`.)
#[test]
fn a_new_games_railway_is_double_track() {
    for w in [World::new(WorldConfig::default()), flat()] {
        let trunk: Vec<&crate::roads::Segment> = w.roads.alive_segments().filter(|(id, s)| s.is_rail() && w.on_trunk(w.roads.segment_points(*id).0)).map(|(_, s)| s).collect();
        assert!(!trunk.is_empty() && trunk.iter().all(|s| s.lanes_fwd == 1 && s.lanes_bwd == 1));
    }
}
