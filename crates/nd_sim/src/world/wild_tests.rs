//! [r34-wild] Tests: campgrounds (beside a path or refused, pitches, a
//! local's night out and its fee, tourists' beds, campfires at night and
//! the ban), National Parks (protected land, park roads only, layout and
//! rangers, sights), wildfire (spread, the fire service's answer, burnt
//! ground and its regrowth, the ban).

use super::*;
use crate::services::{Outcome, Placeable};
use crate::vegetation::{self as veg, loss_cell_centre, TreeLoss};
use crate::wild::{self as wd, CampTrip};
use crate::world::test_util::{run, square};

/// A street east to west, homes north of it; open ground to the south.
fn town() -> World {
    let mut w = World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), emergencies: false, ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1);
    w.add_zone(square(10.0, 10.0, 190.0), LandUse::Residential);
    run(&mut w, 12 * 60);
    let ids: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
    for id in ids {
        w.finish_construction(id);
    }
    run(&mut w, 60);
    w.economy.treasury = 2_000_000.0;
    w
}

/// Where the campground goes: unzoned ground south-west of the cross,
/// beside the street.
const CAMP_AT: Vec2 = Vec2::new(-150.0, -22.0);

/// A footpath along the back of the campground's ground (4 m past it).
fn path_by_camp(w: &mut World) {
    let site = w.placement_site(Placeable::Campground, CAMP_AT).expect("a site there");
    let (lo, hi) = crate::geom::bounds(&site.outline);
    w.add_path(&[Vec2::new(lo.x - 30.0, lo.y - 4.0), Vec2::new(hi.x + 30.0, lo.y - 4.0)]);
}

fn open_camp(w: &mut World) -> BuildingId {
    path_by_camp(w);
    let id = w.place_building(Placeable::Campground, CAMP_AT).expect("a campground beside the path");
    if w.buildings[id].demolition.is_some() {
        w.finish_demolition(id);
    }
    if w.buildings[id].construction.is_some() {
        w.finish_construction(id);
    }
    id
}

#[test]
fn a_campground_goes_only_beside_a_path_or_trail() {
    let mut w = town();
    let err = w.place_building(Placeable::Campground, CAMP_AT).expect_err("no path near");
    assert!(err.contains("walking path or trail"), "{err}");
    let before = w.economy.treasury;
    let id = open_camp(&mut w);
    assert!(w.economy.treasury < before - wd::COST + 1.0, "paid for");
    assert_eq!(w.placed_as(id), Some(Placeable::Campground));
    let c = &w.wild.campgrounds[&id];
    assert!(c.pitches.len() >= 4, "pitches laid out: {}", c.pitches.len());
    assert!(c.pitches.iter().any(|p| p.camper) && c.pitches.iter().any(|p| !p.camper), "camper pads and tent pitches");
    let lot = &w.lots[w.buildings[id].lot];
    assert!(c.pitches.iter().all(|p| lot.contains(p.at)), "pitches on its own ground");
    assert_eq!(c.order.len(), c.pitches.len());
    // Separate from the unhoused street camps.
    assert!(!w.parks.parks.contains_key(&id));
    assert_eq!(Placeable::parse("campground", None), Some(Placeable::Campground));
}

/// A grown-up at home, free from now on (no job), with money.
fn camper(w: &mut World) -> CitizenId {
    let id = w.citizens.iter().filter(|(_, c)| c.home.is_some() && c.stage() != crate::citizens::LifeStage::Child).map(|(id, _)| id).min().expect("someone moved in");
    let home = w.citizens[id].home.unwrap();
    let c = &mut w.citizens[id];
    c.activity = Activity::AtHome;
    c.inside = Some(home);
    c.work = None;
    c.savings = 500.0;
    id
}

#[test]
fn a_local_camps_for_the_night_pays_and_goes_home_in_the_morning() {
    let mut w = town();
    let camp = open_camp(&mut w);
    let id = camper(&mut w);
    let tick = w.clock.tick;
    w.travel_to(id, Some(camp), Purpose::Visit(LandUse::Park));
    w.wild.trips.push(CampTrip { citizen: id, ground: camp, nights: 1, since: tick, until: None });
    let paid_before = w.economy.ledger.today_of(Flow::Tickets);
    for _ in 0..600 {
        if matches!(w.citizens[id].activity, Activity::Visiting(b) if b == camp) {
            break;
        }
        run(&mut w, 1);
    }
    assert!(matches!(w.citizens[id].activity, Activity::Visiting(b) if b == camp), "at the campground: {:?}", w.citizens[id].activity);
    assert!(w.economy.ledger.today_of(Flow::Tickets) >= paid_before + wd::NIGHT_FEE - 0.01, "the night paid to the city");
    let until = w.wild.trips.iter().find(|t| t.citizen == id).and_then(|t| t.until).expect("staying");
    assert!(until % 1440 >= 8 * 60 && until % 1440 < 10 * 60, "home in the morning");
    assert_eq!(w.pitches_taken(camp), 1);
    assert_eq!(w.campground_report(camp).unwrap().locals_tonight, 1);
    // In the evening its campfire burns; by morning it is out.
    let fires_at = |w: &mut World, hour: u64| {
        let now = w.clock.tick;
        let target = (now / 1440) * 1440 + hour * 60;
        let target = if target <= now { target + 1440 } else { target };
        run(w, (target - now) as usize);
        w.campfires(camp).len()
    };
    w.wild.ban = false;
    assert_eq!(fires_at(&mut w, 21), 1, "a campfire at the taken pitch at night");
    w.wild.ban = true;
    assert_eq!(w.campfires(camp).len(), 0, "none on a ban day");
    w.wild.ban = false;
    assert_eq!(fires_at(&mut w, 6), 0, "out by morning");
    // Off home after the night.
    let left = (until + 70).saturating_sub(w.clock.tick) as usize;
    run(&mut w, left);
    assert!(!matches!(w.citizens[id].activity, Activity::Visiting(b) if b == camp), "gone home");
    run(&mut w, 70);
    assert!(w.wild.trips.iter().all(|t| t.citizen != id), "the trip closed");
}

#[test]
fn tourists_can_book_a_pitch_as_their_bed() {
    let mut w = town();
    let camp = open_camp(&mut w);
    let pitches = w.wild.campgrounds[&camp].pitches.len() as u16;
    // Half the pitches (rounded up) may be booked ahead by visitors.
    let bookable = pitches.div_ceil(2);
    assert_eq!(w.hotel_beds(camp), bookable);
    assert_eq!(w.lodging(camp).map(|l| (l.night_price, l.taxed)), Some((wd::NIGHT_FEE, false)));
    // [r37-people] (audit #12) The booking sets aside what the nights charge: no tax on a pitch.
    assert_eq!(w.lodging_quote(camp, 2), 2.0 * wd::NIGHT_FEE);
    assert!(w.hotels().iter().any(|(b, beds, _)| *b == camp && *beds == bookable), "listed as a bed for visitors");
    // A local's pitch is not a tourist's: with locals in all but a few,
    // only what is left can be booked.
    let ids: Vec<CitizenId> = w.citizens.keys().take(pitches as usize - 1).collect();
    for id in ids {
        w.wild.trips.push(CampTrip { citizen: id, ground: camp, nights: 1, since: w.clock.tick, until: None });
    }
    assert_eq!(w.hotel_beds(camp), 1);
}

/// [r34-wild fix] The planner read only a resident's pocket (`savings`),
/// which the ledger keeps small for anyone in a household: it now reads
/// the household's purse as well (`spendable_money`), and the night is paid
/// from it.
#[test]
fn locals_go_camping_by_themselves() {
    let mut w = town();
    open_camp(&mut w);
    // Free evenings (a work shift that covers the evening keeps a
    // resident home; most of this town works). Their money is what the
    // town gave them.
    for c in w.citizens.values_mut() {
        c.work = None;
    }
    for b in w.buildings.values_mut() {
        b.workers.clear();
    }
    run(&mut w, 4 * 1440);
    assert!(w.wild.stats.local_trips_total >= 1, "someone went camping in four days ({} residents)", w.citizens.len());
    assert!(w.wild.stats.camp_nights_total >= 1);
}

#[test]
fn the_ban_comes_on_hot_dry_windy_days() {
    let mut w = town();
    open_camp(&mut w);
    let to = |w: &mut World, hour: u64, minute: u64| {
        let now = w.clock.tick;
        let mut t = (now / 1440) * 1440 + hour * 60 + minute;
        if t <= now {
            t += 1440;
        }
        run(w, (t - now) as usize);
    };
    w.weather.temp_c = 36.0;
    w.weather.wind = 0.95;
    w.weather.cloud = 0.0;
    w.weather.climate = crate::landscape::Climate::Desert;
    w.weather.temp_anomaly = 12.0;
    to(&mut w, 7, 24);
    w.weather.temp_c = 36.0;
    w.weather.wind = 0.95;
    w.weather.cloud = 0.0;
    run(&mut w, 2);
    assert!(w.wild.risk > wd::BAN_RISK, "risk {}", w.wild.risk);
    assert!(w.wild.ban, "campfires banned");
    assert!(w.wild.stats.ban_days >= 1);
}

/// A brush fire on the open ground south of the street, with or without
/// a fire station to answer it, on a dry windy day held for `hours` (the
/// weather's own hourly risk would otherwise replace it). (world, incident)
fn brush_fire(station: bool, hours: usize) -> (World, u32) {
    let mut w = town();
    let camp = open_camp(&mut w);
    if station {
        let fire = w.place_building(Placeable::Service(crate::services::ServiceKind::Fire, Tier::Mid), Vec2::new(60.0, -22.0)).expect("a fire station");
        if w.buildings[fire].construction.is_some() {
            w.finish_construction(fire);
        }
        if w.buildings[fire].demolition.is_some() {
            w.finish_demolition(fire);
        }
        // Its crews: everyone without a job works there.
        let staff: Vec<CitizenId> = w.citizens.iter().filter(|(_, c)| c.work.is_none() && c.stage() != crate::citizens::LifeStage::Child).map(|(id, _)| id).take(12).collect();
        for c in staff {
            w.citizens[c].work = Some(fire);
            w.buildings[fire].workers.push(c);
        }
    }
    let id = w.start_wildfire(Vec2::new(-150.0, -160.0), camp).expect("a fire on open ground");
    if !station {
        // Nobody calls it in (else an engine from the next town comes):
        // the fire left alone.
        if let Some(i) = w.services.incident_mut(id) {
            i.report_at = u64::MAX;
        }
    }
    burn_for(&mut w, hours * 60);
    (w, id)
}

/// Run `ticks` with the day held dry and windy (risk 0.3: a night a
/// campfire can get away on).
fn burn_for(w: &mut World, ticks: usize) {
    for _ in 0..ticks {
        w.wild.risk = 0.3;
        w.weather.wind = 0.7;
        run(w, 1);
    }
}

/// Cells burnt and burning by fire `id`.
fn fire_cells(w: &World, id: u32) -> usize {
    w.wild.fires.iter().find(|f| f.incident == Some(id)).map_or(0, |f| f.burnt as usize + f.burning.len())
}

#[test]
fn a_brush_fire_spreads_slowly_through_open_ground_and_not_into_the_city() {
    let (mut w, id) = brush_fire(false, 1);
    let first_hour = fire_cells(&w, id);
    burn_for(&mut w, 2 * 60);
    let f = w.wild.fires.iter().find(|f| f.incident == Some(id)).expect("the fire");
    let cells = fire_cells(&w, id);
    eprintln!("brush fire unopposed: {first_hour} cells after 1 h, {cells} after 3 h");
    // Left alone on dry grass it grows: a handful of 20 m cells in the
    // first hour, several times that by the third, still burning.
    assert!(first_hour >= 4, "it caught: {first_hour} cells in the first hour");
    assert!(cells >= 3 * first_hour && cells >= 25, "it grew: {first_hour} -> {cells} cells");
    assert!(!f.out && !f.burning.is_empty(), "still burning unopposed after three hours");
    assert!(cells < 400, "slowly: {cells} cells in three hours");
    let burnt: Vec<(i32, i32)> = w.vegetation.cells().map(|(c, _)| c).collect();
    for c in burnt.iter().chain(f.burning.iter().map(|x| &x.0)) {
        let p = loss_cell_centre(*c);
        assert!(!w.lots.values().any(|l| !l.shore.nature && l.contains(p) && !l.building.is_some_and(|b| w.wild.campgrounds.contains_key(&b))), "burnt a city lot at {p}");
    }
    let inc = w.services.incident(id).expect("an incident for it");
    assert_eq!(inc.kind, crate::services::IncidentKind::Fire);
    assert!(inc.on_road, "the engines go to the street nearest the fire");
    assert!(inc.wildfire && w.is_wildfire(id));
    // The campground it started from is not itself on fire.
    assert!(!w.services.is_burning(inc.building));
}

#[test]
fn the_fire_service_puts_a_brush_fire_out() {
    let (fought, id) = brush_fire(true, 8);
    let (free, free_id) = brush_fire(false, 8);
    let f = fought.wild.fires.iter().find(|f| f.incident == Some(id));
    let out = f.is_none_or(|f| f.out);
    let inc = fought.services.incident(id);
    assert!(out, "put out in eight hours: {:?}", f.map(|f| f.burning.len()));
    assert!(inc.is_none_or(|i| i.outcome == Some(Outcome::Extinguished)), "{:?}", inc.map(|i| i.outcome));
    // The same fire left alone was still going (or ran out of ground only
    // after burning far more).
    let burnt_free = fire_cells(&free, free_id);
    let free_fire = free.wild.fires.iter().find(|f| f.incident == Some(free_id)).expect("the free fire");
    assert!(!free_fire.out || burnt_free >= 300, "left alone it keeps burning: {burnt_free} cells, out {}", free_fire.out);
    let burnt_fought = fought.wild.fires.iter().find(|f| f.incident == Some(id)).map_or(0, |f| f.burnt as usize + f.burning.len()).max(1);
    eprintln!("8 h: fought {burnt_fought} cells (out), free {burnt_free} cells (out {})", free_fire.out);
    assert!(burnt_fought * 3 <= burnt_free, "far less burnt with the engines there: {burnt_fought} vs {burnt_free}");
}

#[test]
fn burnt_ground_stays_burnt_grows_back_and_can_burn_again() {
    let (mut w, _) = brush_fire(false, 2);
    let (c, loss) = w.vegetation.cells().next().expect("burnt ground");
    assert_eq!(loss.kind, TreeLoss::Burnt, "a brush fire burns (snags), it does not fell");
    let p = loss_cell_centre(c);
    assert!(w.burn_at(p) > 0.9);
    assert_eq!(w.tree_loss(p), Some(TreeLoss::Burnt), "the trees there stand as snags");
    // Burnt ground does not burn again while it grows back...
    let lots: Vec<&Lot> = Vec::new();
    w.wild.risk = 0.9;
    assert_eq!(w.fuel_at(p, &lots), 0.0);
    for f in w.wild.fires.iter_mut() {
        f.burning.clear();
    }
    w.clock.tick += 30 * 1440;
    assert!(w.burn_at(p) > 0.5, "still burnt a month on");
    // ...and once grown back it is forgotten (the map does not grow
    // without end) and has fuel again.
    w.clock.tick += veg::REGROW_DAYS * 1440;
    assert_eq!(w.burn_at(p), 0.0, "grown back");
    w.regrow_trees();
    assert!(w.vegetation.is_empty(), "grown-back ground forgotten: {}", w.vegetation.len());
    assert!(w.fuel_at(p, &lots) > 0.0, "it can burn again");
}

/// [r35-burn] The one store of lost trees goes through a save and a load
/// whole; a save from round 34 with r34-wild's burnt cells (`wild.burnt`)
/// or r34-trees' discs (`vegetation.clearings`) loads them into it.
#[test]
fn burnt_ground_is_saved_and_old_saves_burnt_ground_loads() {
    let (w, _) = brush_fire(false, 1);
    let cells: Vec<_> = w.vegetation.cells().collect();
    assert!(cells.len() >= 3, "{} cells burnt", cells.len());
    let ron = w.to_ron().unwrap();
    assert!(!ron.contains("clearings:") && !ron.lines().any(|l| l.trim_start().starts_with("burnt: {")), "only the one store is written");
    let back = World::from_ron(&ron).unwrap();
    assert_eq!(back.vegetation.cells().collect::<Vec<_>>(), cells, "the store round-trips");
    // A round-34 save: the same cells as `wild.burnt`, version 19.
    let day = cells[0].1.day;
    let map: String = cells.iter().map(|(c, l)| format!("({}, {}): {}, ", c.0, c.1, l.day)).collect();
    let veg_line = ron.lines().position(|l| l.trim_start().starts_with("vegetation: (")).expect("the vegetation field");
    let mut lines: Vec<String> = ron.lines().map(String::from).collect();
    // Drop the new store (its field to its closing bracket at its depth).
    let depth = lines[veg_line].len() - lines[veg_line].trim_start().len();
    let end = (veg_line + 1..lines.len()).find(|&i| lines[i].len() - lines[i].trim_start().len() == depth).unwrap();
    lines.drain(veg_line..=end);
    let wild_line = lines.iter().position(|l| l.trim_start().starts_with("wild: (")).expect("the wild field");
    lines.insert(wild_line + 1, format!("burnt: {{{map}}},"));
    let ver = lines.iter().position(|l| l.trim_start().starts_with("version: ")).unwrap();
    lines[ver] = "    version: 19,".into();
    let old = World::from_ron(&lines.join("\n")).expect("a round-34 save loads");
    assert!(old.load_report.as_ref().unwrap().migrations.contains(&"burnt and felled ground in one store"));
    assert_eq!(old.vegetation.cells().collect::<Vec<_>>(), cells, "r34-wild's burnt cells in the one store");
    assert_eq!(old.tree_loss(loss_cell_centre(cells[0].0)), Some(TreeLoss::Burnt));
    // r34-trees' discs.
    let disc = format!("vegetation: (clearings: [(at: ({}, {}), radius: 30.0, loss: Burnt, day: {day})]),", 510.0, 510.0);
    let mut lines2 = lines.clone();
    lines2.retain(|l| !l.trim_start().starts_with("burnt: {"));
    lines2.insert(wild_line, disc);
    let old2 = World::from_ron(&lines2.join("\n")).expect("a round-34 save with discs loads");
    assert_eq!(old2.tree_loss(Vec2::new(505.0, 505.0)), Some(TreeLoss::Burnt));
    assert_eq!(old2.vegetation.len(), 9, "a 30 m disc on a cell's centre: the 3 by 3 cells round it");
}

/// Every pitch of `camp` taken (locals' stand-ins on their way), counted.
fn fill_camp(w: &mut World, camp: BuildingId) {
    let n = w.wild.campgrounds[&camp].pitches.len();
    let ids: Vec<CitizenId> = w.citizens.keys().take(n).collect();
    w.wild.trips.clear();
    for c in ids {
        w.wild.trips.push(CampTrip { citizen: c, ground: camp, nights: 1, since: w.clock.tick, until: None });
    }
    w.refresh_camp_counts();
}

/// Brush fires started from `camp`'s campfires over `rolls` evening
/// minutes (21:24 onwards, between the hourly bookkeeping) at `risk`.
fn escapes(w: &mut World, camp: BuildingId, risk: f32, ban: bool, rolls: usize) -> usize {
    let tick = w.clock.tick;
    let at = (tick / 1440 + 1) * 1440 + 21 * 60 + 24;
    run(w, (at - tick) as usize);
    let mut n = 0;
    for _ in 0..rolls.min(55) {
        fill_camp(w, camp);
        w.wild.risk = risk;
        w.wild.ban = ban;
        w.weather.wind = 0.9;
        assert!(!w.campfires(camp).is_empty() || ban, "the campfires are lit");
        let before = w.wild.fires_total;
        w.campfires_escape();
        n += (w.wild.fires_total - before) as usize;
        w.wild.fires.clear();
        run(w, 1);
    }
    n
}

#[test]
fn a_campfire_escapes_only_on_a_risky_night_that_is_not_banned() {
    let mut w = town();
    let camp = open_camp(&mut w);
    assert_eq!(escapes(&mut w, camp, 0.1, false, 55), 0, "a calm, damp night: no escape");
    assert_eq!(escapes(&mut w, camp, 0.9, true, 55), 0, "banned: no campfires to escape");
    // Dry, windy nights that are not banned: now and then one gets away
    // (four evenings, 55 rolls each).
    let n: usize = (0..4).map(|_| escapes(&mut w, camp, 0.4, false, 55)).sum();
    eprintln!("risky evenings: {n} escapes in 220 rolls of {} campfires", w.campfires(camp).len());
    assert!(n >= 1, "a campfire got away on a risky night ({} fires lit)", w.campfires(camp).len());
    assert!(n <= 40, "but rarely: {n} of 220 evening minutes");
}

// ── National Parks ─────────────────────────────────────────────────────────

/// Park ground north of a street painted as a National Park.
fn national_park() -> (World, Vec<LotId>) {
    let mut w = World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), emergencies: false, ..WorldConfig::test_town() });
    w.economy.treasury = 1e9;
    w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
    let ids: Vec<usize> = w.parcels.in_circle(Vec2::new(0.0, 60.0), 160.0).into_iter().filter(|&i| w.parcels.parcels[i].center.y > 3.0).collect();
    assert!(ids.len() >= 2);
    let (_, n) = w.paint_parcels_with(&ids, Some(LandUse::Park), Some(wd::NATIONAL_SUBZONE), None);
    assert!(n >= 2);
    w.implement();
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.land_use == LandUse::Park && l.center.y > 0.0).map(|(id, _)| id).collect();
    for l in &lots {
        w.build_park(*l);
    }
    let ids: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
    for id in ids {
        w.finish_construction(id);
    }
    w.refresh_parks_now();
    w.refresh_national_parks();
    (w, lots)
}

#[test]
fn a_national_park_is_protected_nature_with_a_layout_and_rangers() {
    let (w, lots) = national_park();
    assert!(lots.iter().all(|l| w.lots[*l].shore.national && w.lots[*l].shore.nature), "national and left as it lies");
    assert_eq!(w.wild.parks.len(), 1);
    let (anchor, p) = w.wild.parks.iter().next().unwrap();
    assert!(p.visitor_centre.is_some() && p.car_park.is_some(), "a visitor centre and car park at the entrance");
    assert!(!p.lookouts.is_empty(), "a lookout");
    assert!(p.rangers >= wd::MIN_RANGERS);
    assert_eq!(w.buildings[*anchor].jobs, 1 + p.rangers, "rangers are jobs on its building");
    // Protected: nothing but a campground goes on it.
    let err = w.placement_problem(Placeable::Service(crate::services::ServiceKind::Police, Tier::Mid), lots[0]).expect("refused");
    assert!(err.contains("National Park"), "{err}");
    // Only park roads cross it.
    let wide = crate::roads::WaySpec::new(crate::roads::RoadKind::Street, 2, 2, None);
    let narrow = crate::roads::WaySpec::new(crate::roads::RoadKind::Street, 1, 1, None);
    let across = [Vec2::new(-200.0, 60.0), Vec2::new(200.0, 60.0)];
    let why = w.road_refusal(&across, &[0.0, 0.0], wide).expect("a four-lane road refused");
    assert!(why.contains("National Park"), "{why}");
    assert!(w.national_park_road_refusal(&across, &[0.0, 0.0], narrow).is_none(), "a park road is fine");
    // The report.
    let r = w.national_park_report(*anchor).expect("report");
    assert!(r.area_ha > 0.5 && r.pull > 0.0);
}

#[test]
fn a_national_park_draws_tourists_and_takes_entry_fees() {
    let (mut w, _) = national_park();
    w.refresh_attractions();
    let sight = w.tourism.attractions.iter().find(|a| a.kind == crate::tourism::AttractionKind::NationalPark).expect("a sight");
    assert!(sight.score > 0.0);
    let anchor = *w.wild.parks.keys().next().unwrap();
    let before = w.economy.ledger.today_of(Flow::Tickets);
    let payer = w.citizens.keys().next();
    match payer {
        Some(c) => {
            w.citizens[c].savings = 100.0;
            w.national_park_entry(Account::Person(c), anchor, false);
        }
        None => w.national_park_entry(Account::Outside, anchor, true),
    }
    assert_eq!(w.wild.parks[&anchor].book.visitors_today(), 1);
    assert!(w.economy.ledger.today_of(Flow::Tickets) > before, "the fee to the city");
    // Cabins are beds for visitors.
    if !w.wild.parks[&anchor].cabins.is_empty() {
        assert!(w.hotel_beds(anchor) >= 2);
        // [r37-people] (audit #12) A guest's night is a bed: half the cabin, untaxed, as charged.
        assert_eq!(w.lodging(anchor).map(|l| (l.night_price, l.taxed)), Some((wd::CABIN_FEE * 0.5, false)));
    }
}

#[test]
fn a_campground_may_go_in_a_national_park_beside_its_trail() {
    let (w, lots) = national_park();
    // A lot of the park beside another one's trail.
    let lot = lots.iter().copied().filter(|l| w.lots[*l].area() >= wd::MIN_AREA).find(|l| w.campground_problem(&w.lots[*l].clone(), Some(*l)).is_none());
    if let Some(l) = lot {
        assert!(w.placement_problem(Placeable::Campground, l).is_none_or(|why| !why.contains("National Park")), "campgrounds are allowed");
    }
}


/// [r37-wild] (item 45) A replan of the park grounds (any road, zone or
/// path edit) lays the National Park out again on the trails it planned,
/// keeping its books: before, only a change of its lots did, so a replan
/// that moved the trails left the cabins and lookouts on the old ones.
#[test]
fn a_replan_lays_the_national_park_out_on_its_new_trails() {
    let (mut w, _) = national_park();
    let anchor = *w.wild.parks.keys().next().unwrap();
    let laid = w.wild.parks[&anchor].clone();
    {
        let p = w.wild.parks.get_mut(&anchor).unwrap();
        p.cabins = vec![(Vec2::new(5_000.0, 5_000.0), 0.0)];
        p.lookouts.clear();
        p.book.visits_today = 5;
        p.book.takings_total = 12.0;
    }
    w.rebuild_walk();
    let p = &w.wild.parks[&anchor];
    assert_eq!(p.cabins, laid.cabins, "cabins back on the trails as planned");
    assert_eq!(p.lookouts, laid.lookouts);
    assert_eq!((p.book.visits_today, p.book.takings_total), (5, 12.0), "the books kept");
}

/// [r37-wild] (item 57) A National Park keeps one book (as the landmarks'
/// and the campgrounds'), with yesterday's tourists too; its name is its
/// park's, so a renamed park's National Park follows.
#[test]
fn a_national_park_keeps_one_book_and_its_parks_name() {
    let (mut w, _) = national_park();
    let anchor = *w.wild.parks.keys().next().unwrap();
    w.national_park_entry(Account::Outside, anchor, true);
    w.national_park_entry(Account::Outside, anchor, true);
    let r = w.national_park_report(anchor).unwrap();
    assert_eq!((r.visitors_today, r.tourists_today), (2, 2));
    w.daily_wild();
    let p = &w.wild.parks[&anchor];
    assert_eq!((p.book.visitors_today(), p.book.tourists_yesterday, p.book.visitors_yesterday()), (0, 2, 2));
    assert_eq!(w.national_park_report(anchor).unwrap().fees_yesterday, r.fees_today);
    if let Some(s) = w.parks.parks.get_mut(&anchor) {
        s.name = "Renamed Wilds".into();
    }
    assert_eq!(w.national_park_report(anchor).unwrap().name, "Renamed Wilds");
}

/// [r37-wild] (item 57) An old save's National Park and campground books
/// move into the one book (save migration 21), and a layout again on the
/// way (migration 8 lays the parks out first) keeps them for it.
#[test]
fn old_saves_site_books_move_into_the_one_book() {
    let p: wd::NationalPark = ron::from_str("(name: \"Old Wilds\", visitors_today: 7, tourists_today: 3, visitors_yesterday: 9, fees_today: 105.0, fees_yesterday: 135.0, fees_total: 900.0, cabin_nights_today: 1)").expect("an old park");
    let mut c: wd::Campground = ron::from_str("(takings_today: 40.0, takings_yesterday: 60.0, takings_total: 500.0, nights_total: 30, guests_last_night: 4)").expect("an old ground");
    let laid = wd::NationalPark { rangers: 3, ..Default::default() };
    let mut p = laid.with_books_of(p);
    assert_eq!(p.rangers, 3, "the new layout");
    p.take_legacy_book();
    c.take_legacy_book();
    assert_eq!((p.book.visits_today, p.book.tourists_today, p.book.visits_yesterday), (4, 3, 9));
    assert_eq!((p.book.takings_today, p.book.takings_yesterday, p.book.takings_total), (105.0, 135.0, 900.0));
    assert_eq!((c.book.takings_today, c.book.takings_yesterday, c.book.takings_total, c.book.visits_total, c.guests_last_night), (40.0, 60.0, 500.0, 30, 4));
    let again: wd::NationalPark = ron::from_str(&ron::to_string(&p).unwrap()).unwrap();
    assert_eq!(again.book, p.book, "saved in the new form");
}
