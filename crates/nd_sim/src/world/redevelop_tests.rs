//! [r25-tall] (Harvey flag 10) Tests of the redevelopment pressure: which
//! buildings the land market presses on and how hard, that it sells a few
//! a year and not a street in a night, the tenants' notice, cheap and
//! thriving businesses, tower and headquarters sites taking in the
//! low-rises against them (with notice), nothing bottom-tier on dear
//! land, rezoned ground cleared for its new zone, saves and determinism.

use super::*;
use crate::buildings::{DemolitionReason, SLUM_MAX_LAND_VALUE};
use crate::estate::*;
use crate::market::DayBook;
use crate::towers::*;
use crate::world::test_util::{built, rect, run};
use crate::world::estate::DealStep;

fn town() -> World {
    World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() })
}

/// Land worth `v` everywhere, and every building's books at it.
fn land(w: &mut World, v: f32) {
    w.land_value.fill(v);
    for b in w.buildings.values_mut() {
        b.update_rent(v);
    }
}

/// A street of one-storey cheap houses (both sides when `both`), built on
/// day 0, the clock at day 30: old enough for the market to look at.
fn old_street(lu: LandUse, both: bool) -> (World, Vec<BuildingId>) {
    let mut w = town();
    w.add_road(&[Vec2::new(-700.0, 0.0), Vec2::new(700.0, 0.0)], 1, 1);
    w.add_zone(rect(-600.0, 8.0, 1200.0, 36.0), lu);
    if both {
        w.add_zone(rect(-600.0, -44.0, 1200.0, 36.0), lu);
    }
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == lu && l.car_access()).map(|(id, _)| id).collect();
    let mut all = Vec::new();
    for l in lots {
        all.extend(built(&mut w, l));
    }
    for &b in &all {
        let x = &mut w.buildings[b];
        x.floors = 1;
        x.tier = Tier::Low;
        x.built_tick = 0;
        x.recompute_capacity();
    }
    w.clock = crate::clock::SimClock::starting_at(30, 1, 0);
    w.economy.demand[lu.index()] = 0.8;
    (w, all)
}

/// [r25-dense fix pass] `old_street` on both sides, the far side twelve
/// floors of dear flats: room for a rebuild at the land's tier to keep the
/// near side's cheap houses' homes (Harvey's answer 3: no net loss, every
/// home counted). The near side is returned.
fn old_street_by_flats() -> (World, Vec<BuildingId>) {
    let (mut w, all) = old_street(LandUse::Residential, true);
    let mut near = Vec::new();
    for b in all {
        if w.lots[w.buildings[b].lot].center.y < 0.0 {
            let x = &mut w.buildings[b];
            x.floors = 12;
            x.tier = Tier::High;
            x.recompute_capacity();
        } else {
            near.push(b);
        }
    }
    (w, near)
}

fn coming_down(w: &World, b: BuildingId) -> bool {
    w.buildings.get(b).is_none_or(|x| x.demolition.is_some())
}

// ── 1. who is under pressure, and how hard ───────────────────────────────

#[test]
fn a_cheap_building_on_dear_land_is_under_pressure_and_first_in_line() {
    let (mut w, homes) = old_street_by_flats();
    assert!(homes.len() >= 10, "a street: {}", homes.len());
    // Cheap land: what stands is what the land supports.
    land(&mut w, 0.3);
    assert!(homes.iter().all(|b| w.redev_case(*b).is_none()), "no pressure on cheap land");
    assert!(homes.iter().all(|b| w.redev_note(*b).is_none()));
    // Middle land: a tier up at most, never first in line (and no case at
    // all where a rebuild would not be worth twice the price).
    land(&mut w, 0.5);
    assert!(w.redev_case(homes[3]).is_none_or(|c| !c.first_in_line && c.tier == Tier::Mid && c.gain >= REDEV_MIN_GAIN));
    // Dear land: the bottom tier on high-tier land is first in line.
    land(&mut w, 0.9);
    let dear = w.redev_case(homes[3]).expect("a cheap house on dear land");
    assert!(dear.first_in_line && dear.tier == Tier::High && dear.floors > 1, "{dear:?}");
    assert!((dear.rate_per_year - (redev_base_rate(dear.gain) * REDEV_FIRST_IN_LINE).min(REDEV_RATE_MAX)).abs() < 1e-6, "first to go: twice the rate for its gain");
    // The real level: between 1.5% and 15% a year, a quarter of it a game day.
    let cases: Vec<RedevCase> = homes.iter().filter_map(|b| w.redev_case(*b)).collect();
    assert!(cases.len() * 2 > homes.len(), "most of the street: {} of {}", cases.len(), homes.len());
    for c in cases {
        assert!(c.rate_per_year >= REDEV_RATE_AT_LINE && c.rate_per_year <= REDEV_RATE_MAX, "{c:?}");
        assert!((c.rate_per_day() - c.rate_per_year / crate::life::DAYS_PER_YEAR as f32).abs() < 1e-6);
    }
    assert!(w.redev_note(homes[3]).is_some_and(|n| n.contains("bottom tier on high-value land") && n.contains("% a year")), "{:?}", w.redev_note(homes[3]));
    assert_eq!(redev_base_rate(REDEV_MIN_GAIN), REDEV_RATE_AT_LINE);
    assert_eq!(redev_base_rate(50.0), REDEV_RATE_FULL);
}

#[test]
fn new_buildings_towers_parks_and_the_citys_own_are_never_under_pressure() {
    let (mut w, homes) = old_street_by_flats();
    land(&mut w, 0.9);
    // Built this year: nobody pulls down a new building.
    let tick = w.clock.tick;
    w.buildings[homes[0]].built_tick = tick - (REDEV_MIN_AGE_DAYS - 1) * 1440;
    assert!(w.redev_case(homes[0]).is_none(), "under three game years old");
    w.buildings[homes[0]].built_tick = tick - REDEV_MIN_AGE_DAYS * 1440;
    assert!(w.redev_case(homes[0]).is_some());
    // A home bought outright, a league tower.
    w.buildings[homes[1]].plot.form = Some(Form::McMansion);
    assert!(w.redev_case(homes[1]).is_none(), "a family's own house");
    w.buildings[homes[2]].plot.tower = Some(Tower { height: 200.0, design: TowerDesign::Needle, seed: 1, started_day: 0, topped_out_day: Some(1), record_bid: false });
    assert!(w.redev_case(homes[2]).is_none(), "a league tower");
    // The city's own building and a park.
    let lot = w.buildings[homes[4]].lot;
    let _ = w.bulldoze_building(homes[4]);
    w.finish_demolition(homes[4]);
    let police = w.build_service(lot, crate::services::ServiceKind::Police, Tier::Low).expect("a police station");
    w.finish_construction(police);
    w.buildings[police].built_tick = 0;
    assert!(w.redev_case(police).is_none(), "the city's own");
    // However many nights pass, none of them is sold.
    for _ in 0..400 {
        w.clock.tick += 1440;
        land(&mut w, 0.9);
        w.redevelopment_pressure();
    }
    for b in [homes[1], homes[2], police] {
        assert!(w.buildings.get(b).is_some_and(|x| x.demolition.is_none() && x.redev_offer.is_none()), "never by pressure");
    }
}

// ── 2. the pace ──────────────────────────────────────────────────────────

#[test]
fn the_market_rebuilds_a_few_a_year_not_the_street_in_a_night() {
    let (mut w, homes) = old_street(LandUse::Residential, true);
    let n = homes.len();
    assert!(n >= 40, "two sides of a long street: {n}");
    land(&mut w, 0.9);
    let per_year: f32 = homes.iter().filter_map(|b| w.redev_case(*b)).map(|c| c.rate_per_year).sum();
    assert!(per_year > n as f32 * REDEV_RATE_AT_LINE && per_year <= n as f32 * REDEV_RATE_MAX, "expected sales a real year: {per_year} of {n}");
    let sold = |w: &World| homes.iter().filter(|b| coming_down(w, **b) || w.buildings[**b].construction.is_some() || w.buildings[**b].floors > 1).count();
    // The first night: the old rule (three days on high-tier land) took
    // the whole street; now a building or two at most.
    w.clock.tick += 1440;
    w.redevelopment_pressure();
    assert!(sold(&w) <= (n / 8).max(2), "the first night: {} of {n}", sold(&w));
    // One game year (4 days): about the yearly rate.
    for _ in 0..3 {
        w.clock.tick += 1440;
        land(&mut w, 0.9);
        w.redevelopment_pressure();
    }
    let year1 = sold(&w);
    assert!((year1 as f32) <= per_year * 2.5 + 3.0, "a year: {year1} sold, the rate says {per_year:.1}");
    // Ten game years: a good part of the street has turned over, a
    // building at a time, and some of it still stands.
    for _ in 0..36 {
        w.clock.tick += 1440;
        land(&mut w, 0.9);
        w.redevelopment_pressure();
    }
    let decade = sold(&w);
    assert!(decade as f32 >= n as f32 * 0.15 && decade < n, "ten years: {decade} of {n} sold");
    assert!(decade > year1, "it goes on: {year1} then {decade}");
    assert_eq!(w.estate.stats.redev_sales_total as usize, decade, "every one a sale of the market's");
    assert!(w.skyline.news.iter().any(|x| x.headline.contains("sold to a developer")), "the news says so");
    // What replaced them is what the land supports: taller, not cheap.
    for b in homes.iter().filter(|b| w.buildings[**b].construction.is_some()) {
        let x = &w.buildings[*b];
        assert!(x.floors > 1 && x.tier > Tier::Low && x.prime_site, "{} floors {:?}", x.floors, x.tier);
        assert_eq!(x.demolition.as_ref().map(|d| d.reason).or(Some(DemolitionReason::Redevelopment)), Some(DemolitionReason::Redevelopment));
    }
}

#[test]
fn the_draws_are_the_same_twice() {
    let (mut a, homes) = old_street(LandUse::Residential, true);
    land(&mut a, 0.9);
    let mut b = World::from_ron(&a.to_ron().unwrap()).unwrap();
    for _ in 0..24 {
        for w in [&mut a, &mut b] {
            w.clock.tick += 1440;
            land(w, 0.9);
            w.redevelopment_pressure();
        }
    }
    let state = |w: &World| homes.iter().map(|h| w.buildings.get(*h).map(|x| (x.floors, x.tier, x.demolition.is_some(), x.redev_offer))).collect::<Vec<_>>();
    assert_eq!(state(&a), state(&b));
    assert!(a.estate.stats.redev_sales_total > 0 && a.estate.stats.redev_sales_total == b.estate.stats.redev_sales_total);
}

// ── 3. tenants: notice first, and only with somewhere to go ──────────────

#[test]
fn tenants_get_notice_and_the_block_goes_when_it_is_up() {
    let (mut w, homes) = old_street(LandUse::Residential, false);
    land(&mut w, 0.2);
    run(&mut w, 900);
    let bid = *homes.iter().find(|b| !w.buildings[**b].households.is_empty()).expect("people moved into the street");
    let tenants = w.buildings[bid].households.clone();
    let free: usize = homes.iter().filter(|b| **b != bid).map(|b| w.buildings[*b].free_homes() as usize).sum();
    assert!(free >= tenants.len(), "homes for them elsewhere: {free}");
    land(&mut w, 0.9);
    let day = w.clock.day();
    assert!(!w.make_offer(bid), "not sold from under them the same day");
    let b = &w.buildings[bid];
    assert!(b.demolition.is_none() && b.redev_offer == Some(day) && b.notice_until == Some(day + crate::citizens::EVICTION_NOTICE_DAYS));
    assert!(tenants.iter().all(|h| w.households[*h].notice.is_some_and(|n| n.reason == crate::citizens::NoticeReason::Redevelopment)));
    assert!(w.redev_note(bid).is_some_and(|n| n.contains("sold to a developer") && n.contains("notice")), "{:?}", w.redev_note(bid));
    // The nights of the notice: it stands.
    for _ in 0..crate::citizens::EVICTION_NOTICE_DAYS - 1 {
        w.clock.tick += 1440;
        land(&mut w, 0.9);
        w.redevelopment_pressure();
        assert!(w.buildings[bid].demolition.is_none(), "still under notice");
    }
    w.clock.tick += 1440;
    land(&mut w, 0.9);
    w.redevelopment_pressure();
    let b = &w.buildings[bid];
    assert_eq!(b.demolition.as_ref().map(|d| d.reason), Some(DemolitionReason::Redevelopment), "the notice is up: sold and coming down");
    assert!(b.redev_offer.is_none() && b.notice_until.is_none() && b.households.is_empty());
    assert!(tenants.iter().all(|h| w.households.get(*h).is_none_or(|x| x.home != Some(bid))));
}

#[test]
fn no_block_of_homes_is_sold_when_its_tenants_have_nowhere_to_go() {
    let (mut w, homes) = old_street(LandUse::Residential, false);
    land(&mut w, 0.2);
    run(&mut w, 900);
    let bid = *homes.iter().find(|b| !w.buildings[**b].households.is_empty()).expect("people moved in");
    // Every other home in town is a dear one: nowhere to rehouse them.
    for b in homes.iter().filter(|b| **b != bid) {
        w.buildings[*b].tier = Tier::High;
    }
    land(&mut w, 0.9);
    // ... and its own are all let.
    w.buildings[bid].homes = w.buildings[bid].households.len() as u16;
    assert!(!w.can_rehouse(w.buildings[bid].households.len()));
    assert!(!w.make_offer(bid));
    let b = &w.buildings[bid];
    assert!(b.demolition.is_none() && b.notice_until.is_none() && b.redev_offer.is_none(), "the developer walks away: nobody gets notice");
    // (200 nights, and on until its lot is drawn for an offer.)
    for night in 0..5000 {
        if night >= 200 && w.estate.stats.redev_held_total > 0 {
            break;
        }
        w.clock.tick += 1440;
        w.redevelopment_pressure();
    }
    assert!(w.buildings[bid].demolition.is_none() && !w.buildings[bid].households.is_empty(), "it stands while they have nowhere to go");
    assert!(w.estate.stats.redev_held_total > 0, "held, and counted");
}

// ── 4. businesses: cheap ones are bought out, thriving ones are dear ─────

#[test]
fn a_cheap_business_is_bought_out_at_its_price_and_a_thriving_one_is_too_dear() {
    let (mut w, shops) = old_street(LandUse::Commercial, false);
    land(&mut w, 0.9);
    let with: Vec<BuildingId> = shops.iter().copied().filter(|b| w.buildings[*b].business().is_some()).collect();
    assert!(with.len() >= 2, "shops on the street: {}", with.len());
    let (cheap, thriving) = (with[0], with[1]);
    w.buildings[cheap].business_mut().unwrap().books = vec![DayBook { revenue: 100.0, spend: 100.0, ..Default::default() }; 4];
    w.buildings[thriving].business_mut().unwrap().books = vec![DayBook { revenue: 9000.0, spend: 1000.0, ..Default::default() }; 4];
    // [r25-dense fix pass] A cheap business on dear land is rebuilt on its
    // third day there (`daily_update`, as main), not by the land market.
    assert!(w.redev_case(cheap).is_none() && w.redev_case(thriving).is_none(), "a business on dear land is not the market's");
    // Its goodwill is in the price.
    assert!(w.sale_price(thriving) > w.sale_price(cheap) * 3.0, "{:.0} against {:.0}", w.sale_price(thriving), w.sale_price(cheap));
    // The cheap one is bought at its price by a builder, who pays for it.
    let price = w.sale_price(cheap);
    let buyouts = w.estate.stats.buyouts_total;
    assert!(w.make_offer(cheap), "no tenants to give notice to: sold today");
    let b = &w.buildings[cheap];
    assert_eq!(b.demolition.as_ref().map(|d| d.reason), Some(DemolitionReason::Redevelopment));
    assert!(matches!(w.owner_of(cheap).map(|o| &o.1.kind), Some(OwnerKind::Builder { .. })), "a builder bought it");
    assert!(price > 0.0 && w.estate.stats.buyouts_total == buyouts + 1);
    assert_eq!(w.estate.stats.redev_sales_total, 1);
}

// ── 5. tower and headquarters sites ──────────────────────────────────────

#[test]
fn a_tower_site_is_as_big_as_its_base_and_podium_need() {
    // The base as drawn: a fifteenth of the height each way, a 5 m lobby.
    assert!((site_area_for(150.0) - 900.0).abs() < 1.0);
    assert!(site_area_for(320.0) > 2700.0 && site_area_for(320.0) < 2850.0);
    // One Vanderbilt (427 m) stands on a 4,092 m² block.
    let ov = site_area_for(427.0);
    assert!((ov - 4092.0).abs() / 4092.0 < 0.12, "{ov}");
    assert_eq!(site_area_for(900.0), TOWER_SITE_MAX_M2);
    for h in [150.0f32, 200.0, 320.0, 400.0] {
        assert!((height_for_site(site_area_for(h)) - h).abs() < 0.5, "{h}");
    }
    assert!(height_for_site(500.0) < SKYSCRAPER_M, "one small lot carries no skyscraper");
    assert_eq!(height_for_site(TOWER_SITE_MAX_M2), TOWER_MAX_M);
    assert!(League::Skyscraper.min_area() < League::Supertall.min_area() && League::Supertall.min_area() < League::Megatall.min_area());
}

/// A downtown of ten-floor offices on dear land, both sides of an avenue.
fn downtown() -> World {
    let mut w = town();
    w.add_road(&[Vec2::new(-760.0, 0.0), Vec2::new(760.0, 0.0)], 2, 2);
    w.add_zone(rect(-700.0, 10.0, 1400.0, 90.0), LandUse::Commercial);
    w.add_zone(rect(-700.0, -100.0, 1400.0, 90.0), LandUse::Commercial);
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Commercial && l.car_access()).map(|(id, _)| id).collect();
    for lot in lots {
        if let Some(b) = built(&mut w, lot) {
            let bld = &mut w.buildings[b];
            bld.floors = 10;
            bld.tier = Tier::High;
            bld.built_tick = 0;
            bld.recompute_capacity();
        }
    }
    land(&mut w, 0.9);
    w.clock = crate::clock::SimClock::starting_at(30, 1, 0);
    w.economy.demand[LandUse::Commercial.index()] = 0.8;
    w.skyline.always = true;
    w.daily_towers();
    for d in &mut w.skyline.developers {
        d.capital = 5e9;
    }
    w
}

/// The lots touching any of `plots` (not in it) with a building on them.
fn against(w: &World, plots: &[LotId]) -> Vec<LotId> {
    w.lots.iter().filter(|(id, l)| !plots.contains(id) && l.building.is_some() && plots.iter().any(|p| lots_touch(&w.lots[*p], l))).map(|(id, _)| id).collect()
}

#[test]
fn a_tower_site_takes_in_the_low_rises_against_it_or_is_passed_over() {
    let mut w = downtown();
    let primary = w.lots.iter().filter(|(_, l)| l.center.y > 0.0 && l.center.x.abs() < 100.0 && l.building.is_some()).map(|(id, _)| id).next().expect("a plot mid-street");
    let plain = w.tower_site(primary, site_area_for(200.0), 1).expect("a site among the offices");
    let area: f32 = plain.iter().map(|l| w.lots[*l].area()).sum();
    assert!(area >= site_area_for(200.0), "its base and podium fit: {area}");
    let next = against(&w, &plain);
    assert!(!next.is_empty(), "it has neighbours");
    // One neighbour is a two-storey walk-up: the site takes it in.
    let low = next[0];
    let lb = w.lots[low].building.unwrap();
    w.buildings[lb].floors = 2;
    w.buildings[lb].tier = Tier::Low;
    w.buildings[lb].recompute_capacity();
    assert!(w.low_rise_on(low, LandUse::Commercial));
    let ringed = w.tower_site(primary, site_area_for(200.0), 1).expect("still a site");
    assert!(ringed.contains(&low), "the low-rise against it is bought into the site");
    assert!(against(&w, &ringed).iter().all(|l| !w.low_rise_on(*l, LandUse::Commercial)), "nothing low left hard against it");
    // The walk-up is a family's own house, not for sale: no tower here.
    w.buildings[lb].plot.form = Some(Form::McMansion);
    assert!(!w.tower_plot_ok(low, LandUse::Commercial));
    assert!(w.tower_site(primary, site_area_for(200.0), 1).is_none(), "a tower is not built with a walk-up it cannot buy against its wall");
    // ... and a tower ordered near it goes up elsewhere, on a site with no
    // low-rise against it.
    let near = w.lots[primary].center;
    let bid = w.start_tower(TowerOrder { height: Some(200.0), near: Some(near), force: true, design: None }).expect("a tower on another site");
    let b = &w.buildings[bid];
    let plots: Vec<LotId> = std::iter::once(b.lot).chain(b.plot.extra_lots.iter().copied()).chain(b.plot.pending_lots.iter().copied()).collect();
    assert!(!plots.contains(&low));
    assert!(against(&w, &plots).iter().all(|l| *l != low && !w.low_rise_on(*l, LandUse::Commercial)), "no low-rise hard against the new tower");
    let site: f32 = plots.iter().map(|l| w.lots[*l].area()).sum();
    let t = b.plot.tower.unwrap();
    assert!(site >= site_area_for(t.height) - 1.0, "a {:.0} m tower on {site:.0} m²", t.height);
}

#[test]
fn a_tower_is_no_taller_than_its_site_carries() {
    let mut w = downtown();
    // Most of the street is the city's: little can be assembled.
    let keep: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.center.y > 0.0 && l.center.x.abs() < 60.0).map(|(id, _)| id).collect();
    let all: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| !keep.contains(&b.lot)).map(|(id, _)| id).collect();
    for b in all {
        w.buildings[b].plot.form = Some(Form::Merged);
    }
    let room: f32 = keep.iter().map(|l| w.lots[*l].area()).sum();
    let near = w.lots[keep[0]].center;
    match w.start_tower(TowerOrder { height: Some(600.0), near: Some(near), force: true, design: None }) {
        Ok(bid) => {
            let t = w.buildings[bid].plot.tower.unwrap();
            assert!(t.height < 600.0 && t.height <= height_for_site(room) + 0.5, "{:.0} m on at most {room:.0} m²", t.height);
            assert!(t.height >= SKYSCRAPER_M);
        }
        Err(why) => assert!(room < site_area_for(SKYSCRAPER_M) && why.contains("site"), "{why} (room {room})"),
    }
}

#[test]
fn homes_bought_for_a_tower_site_get_notice_before_they_come_down() {
    let (mut w, homes) = old_street(LandUse::Residential, false);
    land(&mut w, 0.2);
    run(&mut w, 900);
    let i = homes.iter().position(|b| !w.buildings[*b].households.is_empty()).expect("people moved in");
    let (home, site) = (homes[i], homes[if i == 0 { 1 } else { i - 1 }]);
    let lot = w.buildings[home].lot;
    let tenants = w.buildings[home].households.clone();
    let day = w.clock.day();
    w.take_plots_for(site, &[lot], "Our block was bought for the tower. We had to go.", DemolitionReason::Landmark);
    let b = &w.buildings[home];
    assert!(b.demolition.is_none() && b.notice_until == Some(day + crate::citizens::EVICTION_NOTICE_DAYS), "notice, not the wreckers");
    assert!(tenants.iter().all(|h| w.households[*h].home == Some(home) && w.households[*h].notice.is_some()));
    assert_eq!(w.estate.reserved.get(&lot), Some(&site), "the plot is promised to the site");
    assert!(w.buildings[site].plot.pending_lots.contains(&lot));
    // Nobody else's deal meanwhile.
    assert!(w.redev_case(home).is_none());
    let mut rng = crate::rng_for(1, 2);
    assert!(!w.buy_out_and_rebuild(home, &mut rng));
    for _ in 0..crate::citizens::EVICTION_NOTICE_DAYS {
        assert!(w.buildings[home].demolition.is_none());
        w.clock.tick += 1440;
        w.redevelopment_pressure();
    }
    assert_eq!(w.buildings[home].demolition.as_ref().map(|d| (d.reason, d.clear_lot)), Some((DemolitionReason::Landmark, true)), "the notice is up: it comes down for the site");
    assert!(tenants.iter().all(|h| w.households.get(*h).is_none_or(|x| x.home != Some(home))));
    // An empty building on a site plot comes down at once, as before.
    let empty = *homes.iter().find(|b| **b != home && **b != site && w.buildings[**b].households.is_empty() && w.buildings[**b].demolition.is_none()).expect("an empty house");
    let l2 = w.buildings[empty].lot;
    w.take_plots_for(site, &[l2], "x", DemolitionReason::Landmark);
    assert!(coming_down(&w, empty));
}

#[test]
fn a_headquarters_takes_in_the_low_rises_against_its_site() {
    let mut w = downtown();
    let plots = w.hq_site().expect("a site downtown: among ten-floor offices there is nothing low against it");
    let area: f32 = plots.iter().map(|l| w.lots[*l].area()).sum();
    assert!(area >= 450.0);
    // A walk-up against the site: taken in (or another site is chosen).
    let next = against(&w, &plots);
    let low = next[0];
    let lb = w.lots[low].building.unwrap();
    w.buildings[lb].floors = 2;
    w.buildings[lb].recompute_capacity();
    let plots2 = w.hq_site().expect("still a site");
    assert!(plots2.contains(&low) || against(&w, &plots2).iter().all(|l| !w.low_rise_on(*l, LandUse::Commercial)), "no low-rise left against the headquarters");
}

// ── 6. nothing bottom-tier on dear land ──────────────────────────────────

#[test]
fn what_is_built_on_dear_land_is_marked_and_what_stood_before_is_not() {
    let (mut w, homes) = old_street(LandUse::Residential, false);
    // As loaded from a save made before the rule: not marked.
    assert!(homes.iter().all(|b| !w.buildings[*b].prime_site));
    let lot = w.buildings[homes[0]].lot;
    let cheap = Building::new(lot, LandUse::Residential, 3, Tier::Low, 1, "a".into(), 0, SLUM_MAX_LAND_VALUE - 0.01);
    let dear = Building::new(lot, LandUse::Residential, 3, Tier::Low, 1, "b".into(), 0, SLUM_MAX_LAND_VALUE);
    assert!(!cheap.prime_site && dear.prime_site);
    assert!(SLUM_MAX_LAND_VALUE > Tier::MID_FROM && SLUM_MAX_LAND_VALUE < Tier::HIGH_FROM);
    // Rebuilt by the market on dear land: marked, whatever tier it got.
    land(&mut w, 0.9);
    assert!(w.make_offer(homes[0]));
    assert!(w.buildings[homes[0]].prime_site);
    // Rebuilt on cheap land: not.
    land(&mut w, 0.2);
    w.redevelop(homes[1], Tier::Low, 2, 0.2);
    assert!(!w.buildings[homes[1]].prime_site);
}

// ── 7. rezoned ground is cleared for its new zone ────────────────────────

#[test]
fn a_non_conforming_building_is_pressed_and_its_lot_cleared_for_the_new_zone() {
    let (mut w, homes) = old_street(LandUse::Residential, false);
    // Middle land: a cheap house of two floors where the land asks for no
    // more would stand for ever...
    land(&mut w, 0.3);
    let bid = homes[5];
    let lot = w.buildings[bid].lot;
    assert!(w.redev_case(bid).is_none());
    // ... but its ground is zoned commercial now.
    w.estate.rezoned.insert(lot, Rezoned { to: LandUse::Commercial, day: 20 });
    let c = w.redev_case(bid).expect("non-conforming: the market presses on it");
    assert!(c.non_conforming && c.gain >= REDEV_MIN_GAIN_REZONED);
    assert!(w.redev_note(bid).is_some_and(|n| n.contains("non-conforming")));
    // No developer assembles the old use on it.
    let mut rng = crate::rng_for(5, 6);
    let at = w.lots[lot].center;
    let p = &mut w.estate.pressure;
    let present: Vec<f32> = (0..p.value.len()).map(|i| if p.cell_center(i).distance(at) < 200.0 { 80.0 } else { 0.0 }).collect();
    let zeros = vec![0.0f32; present.len()];
    p.sample(&present, &zeros);
    p.samples = 48;
    p.always = true;
    assert!(!w.assemble_plots(bid, &mut rng), "not assembled for more homes");
    let nb = homes[6];
    if w.assemble_plots(nb, &mut rng) {
        let x = &w.buildings[nb];
        assert!(!x.plot.extra_lots.contains(&lot) && !x.plot.pending_lots.contains(&lot), "nor taken into a neighbour's block of homes");
    }
    // Sold: the building comes down and the lot is left clear; at midnight
    // it takes the new zone.
    if w.buildings[bid].demolition.is_none() {
        assert!(w.make_offer(bid));
    }
    let d = w.buildings[bid].demolition.clone().expect("coming down");
    assert!(d.clear_lot, "nothing of the old use follows");
    w.finish_demolition(bid);
    w.settle_rezoned_lots();
    assert_eq!(w.lots[lot].land_use, LandUse::Commercial, "the new zone is in");
    assert!(w.estate.rezoned.is_empty());
    // A billionaire's pricing-out and a tower's site leave rezoned ground alone.
    let other = w.buildings[homes[8]].lot;
    w.estate.rezoned.insert(other, Rezoned { to: LandUse::Commercial, day: 20 });
    assert!(!w.tower_plot_ok(other, LandUse::Residential));
}

#[test]
fn no_other_buyer_takes_rezoned_ground_into_the_old_use() {
    // A firm growing next door, a family's house, an assembly and a mall
    // all find their plots through `plots_next_to`: a plot under a
    // non-conforming building is not among them.
    let (mut w, homes) = old_street(LandUse::Residential, false);
    land(&mut w, 0.2);
    let ours = w.buildings[homes[0]].lot;
    let next = w.plots_next_to(&[ours], LandUse::Residential, u8::MAX, None);
    let (_, neighbour) = *next.first().expect("a plot next door");
    w.estate.rezoned.insert(neighbour, Rezoned { to: LandUse::Commercial, day: 20 });
    assert!(w.plots_next_to(&[ours], LandUse::Residential, u8::MAX, None).iter().all(|(_, l)| *l != neighbour), "the rezoned plot is not offered");
}

// ── 8. saves ─────────────────────────────────────────────────────────────

#[test]
fn offers_survive_save_and_load_and_old_saves_load() {
    let (mut w, homes) = old_street(LandUse::Residential, false);
    land(&mut w, 0.2);
    run(&mut w, 900);
    let bid = *homes.iter().find(|b| !w.buildings[**b].households.is_empty()).expect("people moved in");
    land(&mut w, 0.9);
    assert!(!w.make_offer(bid));
    w.buildings[homes[0]].prime_site = true;
    w.estate.stats.redev_held_total = 3;
    let text = w.to_ron().unwrap();
    let back = World::from_ron(&text).unwrap();
    assert_eq!(back.buildings[bid].redev_offer, w.buildings[bid].redev_offer);
    assert_eq!(back.buildings[bid].notice_until, w.buildings[bid].notice_until);
    assert!(back.buildings[homes[0]].prime_site);
    assert_eq!(back.estate.stats.redev_held_total, 3);
    // A building as saved before the fields existed.
    let b = ron::to_string(&w.buildings[bid]).unwrap();
    let offer = format!("redev_offer:Some({}),", w.buildings[bid].redev_offer.unwrap());
    let prime = format!("prime_site:{},", w.buildings[bid].prime_site);
    assert!(b.contains(&offer) && b.contains(&prime), "{}", &b[..b.len().min(900)]);
    let old = b.replace(&offer, "").replace(&prime, "");
    let loaded: Building = ron::from_str(&old).expect("an old building loads");
    assert!(loaded.redev_offer.is_none() && !loaded.prime_site);
}

#[test]
fn a_save_from_before_the_rule_has_its_old_notices_withdrawn_not_carried_out() {
    let (mut w, homes) = old_street(LandUse::Residential, false);
    land(&mut w, 0.2);
    run(&mut w, 900);
    let bid = *homes.iter().find(|b| !w.buildings[**b].households.is_empty()).expect("people moved in");
    let tenants = w.buildings[bid].households.clone();
    // As the three-day rule left it in a save: notice given, no offer.
    assert!(!w.notice_cleared(bid));
    assert!(w.buildings[bid].notice_until.is_some() && w.buildings[bid].redev_offer.is_none() && !w.estate.redev_market);
    w.clock.tick += crate::citizens::EVICTION_NOTICE_DAYS * 1440;
    w.redevelopment_pressure();
    let b = &w.buildings[bid];
    assert!(w.estate.redev_market && b.demolition.is_none() && b.notice_until.is_none(), "nothing comes down because the save was loaded");
    assert!(tenants.iter().all(|h| w.households[*h].home == Some(bid) && w.households[*h].notice.is_none()));
    // In a city under the market a bare notice is still nobody's deal: the
    // land market closes only its own offers and tower sites (a densifying
    // developer keeps and closes its own, `close_densify_deals`).
    land(&mut w, 0.9);
    assert!(!w.notice_cleared(bid));
    w.clock.tick += crate::citizens::EVICTION_NOTICE_DAYS * 1440;
    land(&mut w, 0.9);
    w.redevelopment_pressure();
    assert!(!coming_down(&w, bid), "not the land market's deal: it does not close it");
}

// ── r25-tall review fixes ────────────────────────────────────────────────

#[test]
fn a_pressure_sale_rebuilds_at_the_lands_tier_even_while_cheap_homes_are_short() {
    let (mut w, homes) = old_street_by_flats();
    land(&mut w, 0.9);
    let bid = homes[3];
    let case = w.redev_case(bid).expect("a cheap house on dear land");
    assert!(case.first_in_line && case.tier == Tier::High, "{case:?}");
    // Low-income demand and no cheap home free: the town is short of them.
    w.economy.housing_demand_by_tier = [1.0e6, 0.0, 0.0];
    assert!(w.short_of_cheap_homes());
    assert!(w.make_offer(bid), "an empty house is sold at once");
    let b = &w.buildings[bid];
    assert_eq!(b.demolition.as_ref().map(|d| d.reason), Some(DemolitionReason::Redevelopment));
    assert_eq!(b.tier, Tier::High, "rebuilt at the land's tier, not cheap on dear land again (and sold again 12 days on)");
    assert!(b.prime_site);
}

#[test]
fn the_town_is_not_short_of_cheap_homes_while_cheap_homes_stand_free() {
    let (mut w, _) = old_street(LandUse::Residential, false);
    let free = w.free_cheap_homes();
    assert!(free > 10, "a street of empty cheap houses: {free}");
    // Some households searching (those under notice count too): homes for them.
    w.economy.housing_demand_by_tier = [5.0, 0.0, 0.0];
    assert!(!w.short_of_cheap_homes(), "{free} cheap homes free for 5 searching");
    w.economy.housing_demand_by_tier = [free as f32 + 10.0, 0.0, 0.0];
    assert!(w.short_of_cheap_homes(), "more searching than there are free cheap homes");
    w.economy.housing_demand_by_tier = [0.0; 3];
    assert!(!w.short_of_cheap_homes(), "nobody searching");
}

#[test]
fn a_densifying_developers_notice_is_its_own_deal_not_the_land_markets() {
    let (mut w, homes) = old_street(LandUse::Residential, false);
    land(&mut w, 0.2);
    run(&mut w, 900);
    let lived: Vec<BuildingId> = homes.iter().copied().filter(|b| !w.buildings[*b].households.is_empty()).collect();
    assert!(lived.len() >= 2, "people moved into the street");
    let (bid, other) = (lived[0], lived[1]);
    land(&mut w, 0.9);
    w.economy.housing_demand_by_tier = [0.0; 3];
    let mut rng = crate::rng_for(3, 4);
    let day = w.clock.day();
    // Two developers' deals wait on their tenants' notice.
    for b in [bid, other] {
        assert_eq!(w.buy_out_step(b, &mut rng, None), DealStep::Waiting, "notice first");
        w.estate.deals.insert(b, crate::estate::DensifyDeal { day, lots: Vec::new() });
    }
    assert!(w.buildings[bid].notice_until.is_some() && w.buildings[bid].redev_offer.is_none());
    // The land market's midnights neither close them nor offer on them
    // (it used to take every notice for a deal of its own, r25-tall's review).
    for _ in 0..crate::citizens::EVICTION_NOTICE_DAYS {
        w.clock.tick += 1440;
        land(&mut w, 0.9);
        w.redevelopment_pressure();
        assert!(w.buildings[bid].demolition.is_none() && w.buildings[bid].redev_offer.is_none(), "not the land market's deal");
    }
    assert_eq!(w.estate.stats.redev_sales_total, 0);
    // One deal's notice was withdrawn meanwhile (the plan fell through):
    // that deal is off and nothing of it comes down.
    w.withdraw_notice(other);
    // The developer closes its own deal when the notice is up.
    let before = w.estate.deals.clone();
    w.close_densify_deals(&mut rng);
    assert!(w.buildings[bid].demolition.is_some(), "{before:?} -> {:?}, closed {} off {}, notice {:?} today {} households {}", w.estate.deals, w.estate.stats.densify_deals_closed_total, w.estate.stats.densify_deals_off_total, w.buildings[bid].notice_until, w.clock.day(), w.buildings[bid].households.len());
    assert_eq!(w.buildings[bid].demolition.as_ref().map(|d| d.reason), Some(DemolitionReason::Redevelopment), "the developer's deal closes");
    assert!(w.buildings[other].demolition.is_none() && w.buildings[other].notice_until.is_none());
    assert!(w.estate.deals.is_empty());
    assert_eq!((w.estate.stats.densify_deals_closed_total, w.estate.stats.densify_deals_off_total), (1, 1));
    // A deal survives a save.
    let (mut w2, homes2) = old_street(LandUse::Residential, false);
    w2.estate.deals.insert(homes2[0], crate::estate::DensifyDeal { day: 3, lots: vec![w2.buildings[homes2[1]].lot] });
    let back = World::from_ron(&w2.to_ron().unwrap()).unwrap();
    assert_eq!(back.estate.deals, w2.estate.deals);
}

#[test]
fn a_site_is_not_spoiled_by_a_low_rise_of_another_use_and_hq_and_towers_agree() {
    let mut w = downtown();
    let primary = w.lots.iter().filter(|(_, l)| l.center.y > 0.0 && l.center.x.abs() < 100.0 && l.building.is_some()).map(|(id, _)| id).next().expect("a plot mid-street");
    let plain = w.tower_site(primary, site_area_for(200.0), 1).expect("a site among the offices");
    // A neighbour is a residential walk-up: not the tower's use, not bought
    // into the site, and no reason to give the site up.
    let low = against(&w, &plain)[0];
    let lb = w.lots[low].building.unwrap();
    w.lots[low].land_use = LandUse::Residential;
    w.buildings[lb].land_use = LandUse::Residential;
    w.buildings[lb].floors = 2;
    w.buildings[lb].tier = Tier::Low;
    w.buildings[lb].recompute_capacity();
    assert!(!w.low_rise_on(low, LandUse::Commercial) && w.low_rise_on(low, LandUse::Residential));
    let site = w.tower_site(primary, site_area_for(200.0), 1).expect("still a site: a walk-up of another use beside it does not spoil it");
    assert!(!site.contains(&low));
    // [r25-dense] ... but it counts against the site: a tower or a
    // headquarters takes such a site only when no clean one is found.
    assert!(w.other_use_low_rises_against(&site) >= 1, "the walk-up of another use is counted against the site");
    let clean = w.lots.iter().filter(|(_, l)| l.center.y > 0.0 && l.center.x > 400.0 && l.building.is_some()).map(|(id, _)| id).next().expect("a plot far down the street");
    let far = w.tower_site(clean, site_area_for(200.0), 1).expect("a site far from the walk-up");
    assert_eq!(w.other_use_low_rises_against(&far), 0);
    assert!(w.hq_site().is_some(), "a headquarters site too, by the same rule");
    let hq = w.hq_site().unwrap();
    assert_eq!(w.other_use_low_rises_against(&hq), 0, "the headquarters takes a clean site while there is one");
    // A commercial walk-up against the site that cannot be bought: the
    // tower site is passed over, and so is any headquarters site with it
    // against its wall (no 18-floor fallback beside it any more).
    let low2 = *against(&w, &plain).iter().find(|l| **l != low).expect("another neighbour");
    let lb2 = w.lots[low2].building.unwrap();
    w.buildings[lb2].floors = 2;
    w.buildings[lb2].recompute_capacity();
    w.buildings[lb2].plot.form = Some(Form::McMansion);
    assert!(w.low_rise_on(low2, LandUse::Commercial) && !w.tower_plot_ok(low2, LandUse::Commercial) && !w.hq_plot_ok(low2));
    if w.tower_site(primary, site_area_for(200.0), 1).is_some_and(|s| !s.contains(&low2)) {
        let s = w.tower_site(primary, site_area_for(200.0), 1).unwrap();
        assert!(!against(&w, &s).contains(&low2), "not with it against its wall");
    }
    if let Some(hq) = w.hq_site() {
        assert!(!hq.contains(&low2) && !against(&w, &hq).contains(&low2), "no headquarters against a walk-up it could not buy");
    }
}

/// [r25-dense] A market rebuild goes no higher than its plot carries:
/// r25-tall rebuilt a 136 m² plot to 40 floors. 30 floors and up only on
/// an assembled site.
#[test]
fn a_rebuild_is_held_to_what_its_plot_carries() {
    assert_eq!(floors_for_plot(136.0, LandUse::Residential, false), PENCIL_FLOORS);
    assert!(floors_for_plot(400.0, LandUse::Residential, false) > PENCIL_FLOORS);
    assert_eq!(floors_for_plot(2_000.0, LandUse::Residential, false), ONE_PLOT_MAX_FLOORS);
    assert!(floors_for_plot(2_000.0, LandUse::Residential, true) >= 30, "an assembled block may go to 30 and over");
    // The land market's case and a buy-out on a small plot keep to it.
    let mut w = downtown();
    let bid = w.buildings.iter().find(|(_, b)| b.land_use == LandUse::Commercial).map(|(id, _)| id).unwrap();
    assert!(w.rebuild_floor_cap(bid) <= ONE_PLOT_MAX_FLOORS);
    let lot = w.buildings[bid].lot;
    let area = w.lots[lot].area();
    assert_eq!(w.rebuild_floor_cap(bid), floors_for_plot(area, LandUse::Commercial, false));
    w.estate.pressure.always = true;
    if let Some(c) = w.redev_case(bid) {
        assert!(c.floors <= w.rebuild_floor_cap(bid).max(w.buildings[bid].floors + 1), "{c:?}");
    }
}

/// [r25-dense] (Harvey's answer 7) Towers prefer to stand near towers:
/// a site's score rises with the tall buildings within 300 m.
#[test]
fn a_tower_site_near_other_towers_scores_higher() {
    let mut w = downtown();
    w.skyline.always = true;
    let sites = w.tower_sites(true);
    let a = sites.iter().find(|s| w.lots[s.lot].center.x.abs() < 60.0).expect("a site mid-street").clone();
    let before = a.score;
    // A 40-floor building 150-250 m away.
    let pa = w.lots[a.lot].center;
    let far = w.buildings.iter().find(|(_, b)| w.lots.get(b.lot).is_some_and(|l| (150.0..250.0).contains(&l.center.distance(pa)))).map(|(id, _)| id).expect("a building 150-250 m away");
    w.buildings[far].floors = 40;
    let after = w.tower_sites(true).into_iter().find(|s| s.lot == a.lot).expect("the same site").score;
    assert!(after > before * 1.2, "near a tower: {before:.1} -> {after:.1}");
}

/// [r25-dense fix pass] (the demo town's unemployment, bisected) A cheap
/// shop on high-tier land is rebuilt at the land's tier on its third day
/// there, as on main; a block of homes waits for the land market.
#[test]
fn a_cheap_business_on_dear_land_is_rebuilt_on_its_third_day_as_on_main() {
    let (mut w, shops) = old_street(LandUse::Commercial, false);
    let (mut h, homes) = old_street(LandUse::Residential, false);
    land(&mut w, 0.9);
    land(&mut h, 0.9);
    for _ in 0..REDEVELOP_DAYS {
        land(&mut w, 0.9);
        w.daily_update();
        land(&mut h, 0.9);
        h.daily_update();
    }
    let rebuilt = shops.iter().filter(|b| w.buildings.get(**b).is_none_or(|x| x.demolition.is_some() || x.construction.is_some())).count();
    assert!(rebuilt * 2 > shops.len(), "the cheap shops on dear land are rebuilt: {rebuilt} of {}", shops.len());
    assert_eq!(w.estate.stats.business_rebuilds_total as usize, rebuilt);
    assert!(homes.iter().all(|b| !coming_down(&h, *b)), "homes are the land market's, a few a year");
    assert_eq!(h.estate.stats.business_rebuilds_total, 0);
}

/// [r33-fixes] (r32 review (a), behaviour change named) A cargo hub rebuilt
/// bigger stays a cargo hub, like a taxi yard: `reopen_after_rebuild` leaves
/// every kind whose `market_role` is not Ordinary alone. Before 0c6c0b7e
/// only Office, Parking and TaxiCompany were left alone, so a cargo hub
/// losing money reopened as whatever trade the market wanted. In practice
/// the market never rebuilds a kept yard (`World::may` refuses Retier), so
/// the fingerprints of demo, dc2_d68, big82 and blas62 after a day did not
/// move; the change only shows where a rebuild is forced, as here. An
/// ordinary trade losing money still changes.
#[test]
fn a_cargo_hub_rebuilt_bigger_stays_a_cargo_hub() {
    use crate::market::{Business, BusinessKind};
    for (kind, stays) in [(BusinessKind::CargoHub, true), (BusinessKind::TaxiCompany, true), (BusinessKind::Bakery, false)] {
        let (mut w, shops) = old_street(LandUse::Commercial, false);
        let b = shops[0];
        let jobs = w.buildings[b].jobs.max(4);
        w.set_business(b, Some(Business::new(kind, jobs)));
        // The trade loses money: cover seen and under break-even.
        let i = kind.index();
        w.economy.business_cover_seen[i] = true;
        w.economy.business_cover[i] = 0.4;
        w.redevelop(b, Tier::Mid, 3, 0.5);
        let now = w.buildings[b].business().map(|z| z.kind);
        if stays {
            assert_eq!(now, Some(kind), "{kind:?} keeps its trade through a rebuild");
        } else {
            assert_ne!(now, Some(kind), "{kind:?} losing money reopens as another trade");
        }
    }
}
