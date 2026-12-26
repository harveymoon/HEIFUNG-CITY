//! [r34-offroad] The military base: placed behind a street, stepped up (its
//! footprint grows and what grew there is bought out), jobs, the fee, its
//! noise on the land, the motor pool on the roads, the Chinook basing.

use super::*;
use crate::military::{EventKind, STEPS};

/// A long street east-west with homes zoned along its south side, open
/// land to the north.
fn town() -> World {
    let mut w = crate::world::test_util::TestCity::flat().quiet().treasury(5_000_000.0).build();
    w.add_road(&[Vec2::new(-900.0, 0.0), Vec2::new(900.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(-900.0, -300.0), Vec2::new(-900.0, 300.0)], 1, 1);
    w.add_road(&[Vec2::new(900.0, -300.0), Vec2::new(900.0, 300.0)], 1, 1);
    w.add_zone(crate::world::test_util::rect(-880.0, -60.0, 1760.0, 52.0), LandUse::Residential);
    w
}

#[test]
fn a_base_is_placed_behind_its_street_and_steps_up() {
    let mut w = town();
    let before = w.economy.treasury;
    let id = w.place_military_base(Vec2::new(0.0, 150.0)).expect("a base north of the street");
    assert!(w.buildings[id].military && w.is_military_base(id));
    assert!((before - w.economy.treasury - crate::military::PLACE_COST).abs() < 1.0);
    let base = w.military.base.clone().unwrap();
    assert_eq!(base.step, 1);
    assert!(base.center().y > 0.0, "behind the street, towards the click");
    let lot = base.lot.expect("its lot");
    assert_eq!(w.buildings[id].lot, lot);
    assert!((crate::geom::polygon_area(&w.lots[lot].polygon).abs() - STEPS[0].1 * STEPS[0].2).abs() < 1.0, "its lot is its footprint");
    assert_eq!(w.buildings[id].jobs, crate::military::JOBS[0]);
    assert!(w.place_military_base(Vec2::new(500.0, 150.0)).is_err(), "one per city");
    // Up a step: the footprint grows, the jobs with it, the city pays.
    let t = w.economy.treasury;
    let msg = w.upgrade_military_base().expect("stepped up");
    assert!(msg.contains("garrison"), "{msg}");
    let b = w.military.base.clone().unwrap();
    assert_eq!(b.step, 2);
    assert!((t - w.economy.treasury - crate::military::UPGRADE_COST[0]).abs() < 1.0);
    let lot2 = b.lot.unwrap();
    assert_eq!(w.buildings[id].lot, lot2);
    assert!(crate::geom::polygon_area(&w.lots[lot2].polygon).abs() > STEPS[0].1 * STEPS[0].2 * 1.5);
    assert_eq!(w.buildings[id].jobs, crate::military::JOBS[1]);
    // Nothing else stands inside it.
    let fp = b.footprint();
    assert!(w.lots.iter().filter(|(l, _)| *l != lot2).all(|(_, l)| !crate::geom::point_in_polygon(l.center, &fp)));
    assert!(w.under_facility(b.center()));
}

#[test]
fn a_step_up_buys_out_what_grew_on_the_new_ground() {
    let mut w = town();
    w.place_military_base(Vec2::new(0.0, 150.0)).unwrap();
    // Homes zoned beside the base where the next step will reach.
    let b = w.military.base.clone().unwrap();
    let next = b.corners_at(2).to_vec();
    w.add_zone(next.clone(), LandUse::Residential);
    for _ in 0..3 {
        w.develop();
    }
    let homes_in = |w: &World| w.buildings.values().filter(|x| !x.military && w.lots.get(x.lot).is_some_and(|l| crate::geom::point_in_polygon(l.center, &next))).count();
    // Whatever the market did not build, built by hand.
    let empty: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.building.is_none() && l.land_use == LandUse::Residential && crate::geom::point_in_polygon(l.center, &next)).map(|(id, _)| id).take(4).collect();
    for lot in empty {
        w.build_on(lot);
    }
    let had = homes_in(&w);
    assert!(had > 0, "homes stand on the ground the next step takes");
    // [r42-hkbugs] (B11) The card says what they cost before the step, and
    // that the city cannot pay when it can pay for the step alone.
    let price = w.buy_outs_cost(&w.buy_outs_under(&next)) as f32;
    let step = w.base_report().unwrap().upgrade_cost.unwrap();
    assert!(price > 1_000.0 && w.base_report().unwrap().upgrade_takes.is_some_and(|t| t.contains("buys out")));
    w.economy.treasury = step + 50.0;
    let why = w.base_report().unwrap().upgrade_problem.expect("cannot be paid");
    assert!(why.contains("buying out"), "{why}");
    assert_eq!(w.upgrade_military_base(), Err(why));
    w.economy.treasury = step + price + 100.0;
    w.upgrade_military_base().expect("stepped up over the homes");
    assert!((w.economy.treasury - 100.0).abs() < 2.0, "left with {}", w.economy.treasury);
    assert_eq!(homes_in(&w), 0, "the {had} buildings on the new ground were bought out");
}

#[test]
fn the_base_pays_a_fee_and_employs_townspeople_its_noise_lowers_land() {
    let mut w = town();
    w.update_land_value();
    let near = Vec2::new(0.0, -40.0);
    let far = Vec2::new(-800.0, -40.0);
    let (n0, f0) = (w.land_value.for_use(near, LandUse::Residential), w.land_value.for_use(far, LandUse::Residential));
    let id = w.place_military_base(Vec2::new(0.0, 150.0)).unwrap();
    w.update_land_value();
    let (n1, f1) = (w.land_value.for_use(near, LandUse::Residential), w.land_value.for_use(far, LandUse::Residential));
    assert!(n1 + 0.02 < n0, "homes across the street lose value to the noise: {n0:.3} -> {n1:.3}");
    assert!((f1 - f0).abs() < 0.02, "homes 800 m off do not: {f0:.3} -> {f1:.3}");
    // The fee at midnight, on the fees line under the base.
    let t = w.economy.treasury;
    w.daily_military();
    assert!(w.economy.treasury - t >= crate::military::FEE_PER_DAY[0] - 0.5);
    assert_eq!(w.military.base.as_ref().unwrap().fee_today, crate::military::FEE_PER_DAY[0]);
    let pt = w.economy.ledger.today_of(Flow::PropertyTax);
    assert!(w.economy.ledger.today_of(Flow::Fees) >= crate::military::FEE_PER_DAY[0] - 0.5, "the fee on its own ledger line");
    assert_eq!(w.economy.ledger.today_of(Flow::PropertyTax), pt, "not on the property tax");
    // Its jobs are real jobs the job search fills from the town, and its
    // staff are paid from away, not by the city.
    assert!(w.buildings[id].jobs > 0 && w.buildings[id].business().is_none());
    let home = crate::world::test_util::lot_near(&w, Vec2::new(0.0, -30.0), LandUse::Residential);
    w.build_on(home);
    w.finish_construction(w.lots[home].building.unwrap());
    for _ in 0..600 {
        if !w.citizens.is_empty() {
            break;
        }
        w.tick(&mut crate::mind::IdleMind);
    }
    let c = w.citizens.keys().next().expect("someone moved in");
    if let Some(old) = w.citizens[c].work {
        w.buildings[old].workers.retain(|&x| x != c);
    }
    w.lay_off(c, None);
    for (b, x) in w.buildings.iter_mut() {
        if b != id {
            x.jobs = 0;
        }
    }
    w.job_search();
    assert_eq!(w.citizens[c].work, Some(id), "a townsperson took a job at the base");
    assert!(w.buildings[id].workers.contains(&c) && w.citizens[c].income > 0.0);
    assert_eq!(w.earnings_payer(c), super::market::Payer::Outside, "the forces pay the wage");
    if let Some(hid) = w.citizens[c].household {
        let wages = w.economy.ledger.today_of(Flow::StaffWages);
        w.pay_earnings(c, crate::bank::Account::Household(hid));
        assert_eq!(w.economy.ledger.today_of(Flow::StaffWages), wages, "not on the city's staff wages");
    }
    assert!(w.base_report().is_some_and(|r| r.workers >= 1));
    assert!(w.base_report().is_some_and(|r| r.jobs == 60 && r.fleet == 6 && r.chinooks == 1));
}

#[test]
fn the_motor_pool_drives_into_town_and_a_convoy_leaves_by_the_map_edge() {
    let mut w = town();
    let id = w.place_military_base(Vec2::new(0.0, 150.0)).unwrap();
    // A business in town to drive to.
    w.add_zone(crate::world::test_util::rect(300.0, -60.0, 300.0, 52.0), LandUse::Industrial);
    for _ in 0..4 {
        w.develop();
    }
    while w.clock.minute_of_day() / 60 != 8 {
        w.tick(&mut crate::mind::IdleMind);
    }
    w.hourly_military();
    let n = w.send_base_convoy().expect("a convoy sets off");
    assert!(n >= 5);
    let out = w.military.base.as_ref().unwrap().out.clone();
    assert!(out.len() >= n as usize);
    for c in &out {
        let car = &w.traffic.cars[*c];
        assert_eq!(car.role, crate::vehicle::VehicleRole::Military);
        assert_eq!(car.model.livery, crate::vehicle::Livery::Military);
        assert!(car.offroad(), "military vehicles may drive the tracks");
        assert_eq!(w.vehicle_role(*c).key(), "military");
    }
    // They drive off by the map edge; two hours on they come back in from
    // it, to the gate.
    let mut returning = 0;
    for _ in 0..240 {
        w.tick(&mut crate::mind::IdleMind);
        returning = returning.max(w.traffic.cars.values().filter(|c| c.role == crate::vehicle::VehicleRole::Military && c.errand == crate::vehicle::Errand::Return(id)).count());
    }
    assert!(out.iter().all(|c| !w.traffic.cars.get(*c).is_some_and(|x| x.errand == crate::vehicle::Errand::Out)), "the convoy left by the map edge");
    let b = w.military.base.as_ref().unwrap();
    assert!(b.convoy_back.is_none() && b.convoys_total >= 1);
    assert!(returning >= n as usize, "the convoy came back in: {returning} of {n}");
    // Back in their bays, never counted in a business's fleet.
    for _ in 0..600 {
        w.tick(&mut crate::mind::IdleMind);
    }
    assert_eq!(w.vehicles.fleet_parked.get(&id).copied().unwrap_or(0), 0, "the base is not a business's truck lot");
}

#[test]
fn the_airlift_chinook_flies_from_the_base_and_back() {
    let mut w = town();
    w.place_military_base(Vec2::new(0.0, 150.0)).unwrap();
    assert_eq!(w.parked_chinooks().len(), 1);
    let pad = w.parked_chinooks()[0].1;
    // A car on the road to lift.
    let (seg, _, q) = w.roads.nearest_street(Vec2::new(-500.0, 0.0)).unwrap();
    let (route, s0, s1) = w.traffic.net.find_route(seg, q, seg, q + Vec2::new(300.0, 0.0)).or_else(|| w.traffic.net.find_route(seg, q + Vec2::new(300.0, 0.0), seg, q)).unwrap();
    let car = w.traffic.spawn_vehicle(crate::vehicle::VehicleRole::Other, CitizenId::default(), None, route, s0, s1, 0);
    w.airlift(car).expect("lifted");
    let a = w.airlifts().last().unwrap().clone();
    assert_eq!(a.from, pad, "from the base's pad");
    assert_eq!(a.home, Some(pad), "and back to it");
    assert!(w.parked_chinooks().is_empty(), "its Chinook is up");
    let end = a.pose(a.end_tick(), 0.0, 0.0);
    assert!(end.done && end.pos == pad && end.height < 1.0, "landed on its pad");
    // A flyover needs a free pad: none while the airlift is out.
    assert!(!w.base_flyover());
    for _ in 0..(a.end_tick() - w.clock.tick + 1) {
        w.tick(&mut crate::mind::IdleMind);
    }
    assert_eq!(w.parked_chinooks().len(), 1, "home again");
    assert!(w.set_base_event(EventKind::Flyover).is_ok());
    assert!(w.parked_chinooks().is_empty(), "up on a flyover");
}

#[test]
fn a_base_survives_a_save_and_old_saves_have_none() {
    let mut w = town();
    w.place_military_base(Vec2::new(0.0, 150.0)).unwrap();
    w.upgrade_military_base().unwrap();
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    let b = back.military.base.as_ref().expect("the base");
    assert_eq!(b.step, 2);
    let bid = b.building.unwrap();
    assert!(back.buildings[bid].military && back.lots[back.buildings[bid].lot].polygon.len() == 4);
    let legacy = World::from_ron(&crate::world::legacy_save_text()).unwrap();
    assert!(legacy.military.base.is_none());
}

/// [r46-tables] A base gives the street along it its strip when that is widened, and steps
/// up beside it as well.
#[test]
fn a_base_on_a_widened_street_steps_up() {
    let mut w = town();
    w.place_military_base(Vec2::new(0.0, 150.0)).unwrap();
    let runs = |g: &Gesture| matches!(g, Gesture::Road { points, .. } if points[0] == Vec2::new(-900.0, 0.0) && points[1] == Vec2::new(900.0, 0.0));
    let street = w.master.gestures.iter().find(|(_, g)| runs(g)).map(|(id, _)| *id).expect("its street");
    let mut g = w.gesture(street).unwrap();
    if let Gesture::Road { lanes_fwd, lanes_bwd, .. } = &mut g {
        (*lanes_fwd, *lanes_bwd) = (3, 3);
    }
    w.set_gesture(street, g, true);
    w.try_implement().expect("widened");
    let walk = w.roads.segment(w.roads.nearest_street(Vec2::ZERO).unwrap().0).corridor_half_width();
    assert!(walk > 15.0, "three lanes each way: {walk}");
    let front = |w: &World| w.lots[w.military.base.as_ref().unwrap().lot.unwrap()].corners.iter().map(|c| c.y).fold(f32::MAX, f32::min);
    assert!(front(&w) > walk - 0.1, "its ground from {} m on, the sidewalk goes to {walk}", front(&w));
    assert_eq!(w.base_upgrade_problem(), None);
    w.upgrade_military_base().expect("stepped up");
    assert_eq!(w.military.base.as_ref().unwrap().step, 2);
    assert!(front(&w) > walk - 0.1, "its ground from {} m on, the sidewalk goes to {walk}", front(&w));
}
