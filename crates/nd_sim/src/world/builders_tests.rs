//! [r14-builders] Builder companies and the builders' merchant: a site is
//! let to a contractor in town with a crew free, else to a firm from out of
//! town at a markup; the contractor is paid by instalments and buys the
//! site's materials; the merchant restocks and sells to builders and to
//! residents; a builder with no work goes bust and its job is let again.

use super::*;
use crate::buildings::SiteBuilder;
use crate::world::test_util::{rect as square, tick};

/// A street with homes, shops and industry along it.
fn town() -> World {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.economy.treasury = 1_000_000.0;
    w.add_road(&[Vec2::new(-600.0, 0.0), Vec2::new(600.0, 0.0)], 1, 1);
    w.add_zone(square(-550.0, 10.0, 400.0, 60.0), LandUse::Residential);
    w.add_zone(square(-100.0, 10.0, 250.0, 70.0), LandUse::Commercial);
    w.add_zone(square(200.0, 10.0, 350.0, 90.0), LandUse::Industrial);
    tick(&mut w, 2);
    w
}

fn free_lot(w: &World, lu: LandUse) -> LotId {
    w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == lu && l.building.is_none() && l.car_access()).map(|(id, _)| id).next().expect("a free lot")
}

/// A business of `kind` open on a free lot of `lu`, with `staff` people
/// on its books.
fn open(w: &mut World, lu: LandUse, kind: BusinessKind, staff: usize) -> BuildingId {
    let lot = free_lot(w, lu);
    let id = w.open_business(lot, kind, true).expect("opens");
    w.buildings[id].jobs = w.buildings[id].jobs.max(staff as u16);
    for k in 0..staff {
        let at = w.lots[lot].center;
        let c = w.citizens.insert(Citizen::newcomer(format!("Hand {k}"), 900 + k as u64, 30, None, None, at, 0));
        w.assign_job(c, id);
    }
    id
}

/// A building site on a free home lot.
fn site(w: &mut World) -> BuildingId {
    let lot = free_lot(w, LandUse::Residential);
    w.build_on(lot);
    let id = w.lots[lot].building.expect("a site");
    assert!(w.buildings[id].construction.is_some());
    id
}

fn contract(w: &World, site: BuildingId) -> crate::buildings::SiteContract {
    w.buildings[site].construction.as_ref().and_then(|c| c.contract.clone()).expect("a contract")
}

#[test]
fn a_site_is_let_to_a_contractor_in_town_who_brings_its_crew_and_buys_the_materials() {
    let mut w = town();
    let yard = open(&mut w, LandUse::Industrial, BusinessKind::Contractor, 8);
    assert_eq!(w.contractor_crews(yard), 2);
    // (Its own yard was built by a firm from out of town.)
    let imports0 = w.builders.today.import_loads;
    // The job is let as the site opens (its first order goes in at once).
    let s = site(&mut w);
    let k = contract(&w, s);
    assert_eq!(k.builder, SiteBuilder::Local(yard));
    let (materials, labour) = w.job_estimate(s);
    assert!((k.price - (materials + labour) * crate::builders::LOCAL_MARGIN).abs() < 1.0, "priced at the local margin: {} vs {}", k.price, (materials + labour) * crate::builders::LOCAL_MARGIN);
    assert_eq!(w.buildings[s].jobs, 0, "the contractor's own crew: the site hires nobody");
    assert_eq!(w.site_builder(s).map(|x| x.0), Some(w.buildings[yard].name.clone()));
    assert_eq!(w.builders.today.let_local, 1);
    // Tendering again changes nothing.
    w.tender_site(s);
    assert_eq!(w.builders.today.let_local, 1);
    // Its crews go to the site, not the yard.
    let hand = w.buildings[yard].workers[0];
    assert_eq!(w.crew_site(hand), Some(s));
    // The first quarter's order: the developer paid an instalment, the
    // contractor bought the stage's lines (imported, on one lorry: nobody
    // in town makes building materials).
    let z = w.buildings[yard].business().unwrap();
    assert!((k.paid - k.price / 4.0).abs() < 1.0, "a quarter of the price paid: {}", k.paid);
    assert!(z.revenue_today >= k.paid - 1.0, "the contractor took it");
    assert!(z.spend_today > 0.0, "the contractor paid for the materials");
    let c = w.buildings[s].construction.as_ref().unwrap();
    assert!(c.ordered && !c.due.is_empty(), "the stage's loads booked on the site");
    assert_eq!(w.builders.today.import_loads, imports0 + 1);
    // The site gets built and the books say who built it. [r34-builders]
    // A site goes only with its crew on it: these hands have no homes to
    // set out from, so they are put on site in the working day.
    for _ in 0..(20 * 1440) {
        if w.buildings[s].construction.is_none() {
            break;
        }
        if w.clock.is_work_hours() {
            let crew = w.site_crew(s);
            at_work(&mut w, &crew, s);
        }
        tick(&mut w, 1);
    }
    assert!(w.buildings[s].construction.is_none(), "the site opened");
    let done = w.builders.today.finished_local + w.builders.days.iter().map(|d| d.finished_local).sum::<u32>();
    assert!(done >= 1, "a site finished by a builder in town");
}

#[test]
fn with_no_crew_free_the_job_goes_to_a_firm_from_out_of_town_at_a_markup() {
    let mut w = town();
    // No contractor at all: out of town.
    let a = site(&mut w);
    let k = contract(&w, a);
    let SiteBuilder::OutOfTown { name, .. } = &k.builder else { panic!("out of town: {:?}", k.builder) };
    assert!(!name.is_empty());
    let (materials, labour) = w.job_estimate(a);
    assert!((k.price - (materials + labour * crate::builders::OUT_OF_TOWN_MARKUP)).abs() < 1.0);
    assert_eq!(w.buildings[a].jobs, crate::builders::CREW_SIZE, "its labourers are hired at the gate");
    // [r34-builders] A contractor with one crew takes one job (one crew a
    // site); the next goes out of town.
    let yard = open(&mut w, LandUse::Industrial, BusinessKind::Contractor, 3);
    assert_eq!(w.contractor_crews(yard), 1);
    // (a, and the yard itself, went out of town.)
    assert_eq!((w.builders.today.let_local, w.builders.today.let_outside), (0, 2));
    let b = site(&mut w);
    let c = site(&mut w);
    w.tender_site(b);
    w.tender_site(c);
    assert_eq!(contract(&w, b).builder, SiteBuilder::Local(yard));
    assert!(matches!(contract(&w, c).builder, SiteBuilder::OutOfTown { .. }), "no crew free");
    assert_eq!((w.builders.today.let_local, w.builders.today.let_outside), (1, 3));
    assert_eq!(w.buildings[b].jobs, 0, "its own crew: the site hires nobody");
    assert_eq!(w.site_crew(b), w.buildings[yard].workers, "its one crew is on it");
    // The firms from out of town were paid their fee as the materials were ordered.
    assert!(w.builders.today.outside_paid > 0.0);
    // A job let stays let: tendering again changes nothing.
    w.tender_site(c);
    assert!(matches!(contract(&w, c).builder, SiteBuilder::OutOfTown { .. }));
}

/// [r34-builders] Puts `who` on site at `at`, at work.
fn at_work(w: &mut World, who: &[CitizenId], at: BuildingId) {
    for &c in who {
        w.citizens[c].inside = Some(at);
        w.citizens[c].activity = Activity::Working;
    }
}

#[test]
fn a_site_goes_at_the_pace_of_the_hands_on_it_and_stands_still_with_none() {
    let mut w = town();
    let yard = open(&mut w, LandUse::Industrial, BusinessKind::Contractor, 4);
    let s = site(&mut w);
    assert_eq!(contract(&w, s).builder, SiteBuilder::Local(yard));
    // Its materials are in, the working day.
    {
        let c = w.buildings[s].construction.as_mut().unwrap();
        c.deliveries = 4;
        c.ordered = false;
        c.due.clear();
    }
    while !w.clock.is_work_hours() {
        w.clock.tick += 60;
    }
    let crew = w.site_crew(s);
    assert_eq!(crew.len(), 4);
    // Nobody there: it stands still.
    assert_eq!(w.site_hands(s), 0);
    assert_eq!(w.site_pace(s), 0.0);
    assert_eq!(w.site_holdup(s).map(|h| h.0), Some("crew"));
    // Two of the crew: half pace; all four: the full pace.
    at_work(&mut w, &crew[..2], s);
    assert_eq!(w.site_hands(s), 2);
    assert!((w.site_pace(s) - 0.5).abs() < 1e-6);
    at_work(&mut w, &crew, s);
    assert!((w.site_pace(s) - 1.0).abs() < 1e-6);
    // A firm from out of town: its own crew, and the labourers it hired
    // at the gate, at its slower pace.
    let o = site(&mut w);
    assert!(matches!(contract(&w, o).builder, SiteBuilder::OutOfTown { .. }));
    assert_eq!(w.site_hands(o), crate::builders::OUT_OF_TOWN_OWN_HANDS);
    assert!((w.site_pace(o) - Construction::OUT_OF_TOWN_PACE).abs() < 1e-6, "slower: the town has a trade of its own");
    // The site steps on only with its crew there.
    let slot = super::construction::site_slot(s);
    let step = |w: &mut World| {
        while (w.clock.tick / 10) % super::construction::SITE_SLOTS != slot {
            w.clock.tick += 1;
        }
        let p = w.buildings[s].construction.as_ref().unwrap().progress;
        w.step_construction();
        w.clock.tick += 1;
        w.buildings[s].construction.as_ref().unwrap().progress - p
    };
    let full = step(&mut w);
    assert!(full > 0.0, "the crew at work: it goes on");
    for &c in &crew {
        w.citizens[c].inside = None;
        w.citizens[c].activity = Activity::Idle;
    }
    assert_eq!(step(&mut w), 0.0, "no crew on site: it stands still");
}

#[test]
fn contractors_take_on_crews_in_a_boom_and_let_them_go_in_a_slump() {
    let mut w = town();
    let yard = open(&mut w, LandUse::Industrial, BusinessKind::Contractor, 4);
    w.buildings[yard].business_mut().unwrap().money = 50_000.0;
    // One crew on its books.
    w.buildings[yard].business_mut().unwrap().crews = 1;
    w.buildings[yard].recompute_capacity();
    assert_eq!(w.buildings[yard].jobs, crate::builders::CREW_SIZE);
    let s = site(&mut w);
    assert_eq!(contract(&w, s).builder, SiteBuilder::Local(yard));
    // Its one crew is on a site and work went out of town today: it takes
    // on another crew (its posts grow by one crew, open to the job search).
    w.builders_daily();
    assert_eq!(w.buildings[yard].business().unwrap().crews, 2, "a crew taken on");
    assert_eq!(w.buildings[yard].jobs, 2 * crate::builders::CREW_SIZE);
    assert_eq!(w.builders.yesterday().unwrap().crews_hired, 1);
    // Still filling the new crew's posts: no third yet.
    w.builders.today.let_outside = 5;
    w.builders_daily();
    assert_eq!(w.buildings[yard].business().unwrap().crews, 2, "not while the last one is being filled");
    // Its posts filled by the town's job search, with builders who move in.
    for k in 0..4 {
        let at = w.lots[w.buildings[yard].lot].center;
        let c = w.citizens.insert(Citizen::newcomer(format!("New hand {k}"), 7000 + k, 30, None, None, at, 0));
        w.assign_job(c, yard);
        assert!(w.is_builder(c), "a builder now");
    }
    // A slump: its site done, nothing let for days. Two crews idle for
    // SLACK_DAYS: one is let go, back into the job search.
    w.finish_construction(s);
    w.refresh_builder_sites();
    assert!(w.contractor_jobs(yard).is_empty());
    let staff = w.buildings[yard].workers.clone();
    // (One idle crew of two is kept: a yard keeps a crew.)
    let mut let_go = 0;
    for _ in 0..crate::builders::SLACK_DAYS {
        w.builders_daily();
        let_go += w.builders.yesterday().unwrap().crews_let_go;
    }
    assert_eq!(let_go, 1, "a crew let go");
    assert_eq!(w.buildings[yard].business().unwrap().crews, 1);
    assert_eq!(w.buildings[yard].workers.len(), 4, "its staff cut to its one crew");
    let gone: Vec<CitizenId> = staff.iter().copied().filter(|c| !w.buildings[yard].workers.contains(c)).collect();
    assert_eq!(gone.len(), 4);
    assert!(gone.iter().all(|c| w.citizens[*c].work.is_none()), "laid off, looking for work");
    assert_eq!(w.builders.days.iter().map(|d| d.laid_off).sum::<u32>(), 4);
}

#[test]
fn a_contractor_short_of_crews_hands_its_newest_job_back() {
    let mut w = town();
    let yard = open(&mut w, LandUse::Industrial, BusinessKind::Contractor, 8);
    let a = site(&mut w);
    let b = site(&mut w);
    assert_eq!(contract(&w, b).builder, SiteBuilder::Local(yard));
    // Half its staff walk out: one crew for two sites.
    for c in w.buildings[yard].workers.clone().into_iter().skip(4) {
        w.leave_job(c, yard, None);
    }
    assert_eq!(w.site_crew(a).len(), 4);
    assert!(w.site_crew(b).is_empty(), "no crew for the second");
    for _ in 0..crate::builders::SHORT_DAYS {
        w.builders_daily();
    }
    assert!(w.builders.days.iter().any(|d| d.no_crew_sites > 0));
    assert!(matches!(contract(&w, b).builder, SiteBuilder::OutOfTown { .. }), "back to tender: out of town");
    assert_eq!(contract(&w, a).builder, SiteBuilder::Local(yard));
}

#[test]
fn builders_out_of_work_go_back_to_the_trade_take_work_out_of_town_or_move_away() {
    let mut w = town();
    let yard = open(&mut w, LandUse::Industrial, BusinessKind::Contractor, 4);
    let hand = w.buildings[yard].workers[0];
    assert!(w.is_builder(hand));
    // Let go: looking for work.
    w.leave_job(hand, yard, Some("Let go.".into()));
    w.builders_labour_daily();
    let day = w.clock.day() as u32;
    assert_eq!(w.builders.out_of_work.get(&hand), Some(&day));
    // The job search puts a builder back in the trade first.
    w.job_search();
    assert_eq!(w.citizens[hand].work, Some(yard), "back on the crew");
    assert!(!w.builders.out_of_work.contains_key(&hand));
    // Let go again, and no work in town: after LOOK_DAYS days, site work
    // out of town (the region has it): not counted out of work.
    w.leave_job(hand, yard, None);
    w.buildings[yard].jobs = w.buildings[yard].workers.len() as u16;
    w.builders_labour_daily();
    w.clock.tick += crate::builders::LOOK_DAYS as u64 * 1440;
    let posts = crate::builders::region_posts(w.citizens.len(), w.clock.day());
    // (a town this small: make the region's trade count for it)
    if posts > 0 {
        w.builders_labour_daily();
        assert!(w.away_work(hand), "site work out of town");
        assert!(w.citizens[hand].income > GIG_INCOME);
        w.update_economy();
        let jobless_away = w.economy.unemployed;
        w.builders.away.clear();
        w.builders.out_of_work.insert(hand, day);
        w.update_economy();
        assert_eq!(w.economy.unemployed, jobless_away + 1, "away at work is not out of work");
    }
    // Nothing in the region: after MOVE_AWAY_DAYS, with no other earner at
    // home, the household moves away.
    let home = w.buildings.iter().find(|(_, b)| b.land_use == LandUse::Residential && b.operating()).map(|(id, _)| id);
    if let Some(home) = home {
        let hid = w.households.insert(Household { members: vec![hand], home: Some(home), money: 10.0, groceries: 1.0, rent_stress_days: 0, moved_day: 0, notice: None });
        w.citizens[hand].household = Some(hid);
        w.builders.away.clear();
        w.builders.out_of_work.insert(hand, 0);
        w.clock.tick = (crate::builders::MOVE_AWAY_DAYS as u64 + 1) * 1440;
        // No posts out of town that day.
        let mut day = w.clock.day();
        while crate::builders::region_posts(w.citizens.len(), day) > 0 {
            day += 1;
        }
        w.clock.tick = day * 1440 + 30;
        w.builders_labour_daily();
        assert!(!w.citizens.contains_key(hand), "moved away");
        assert_eq!(w.economy.left_for(crate::economy::LeaveReason::NoWork), 1);
    }
}

#[test]
fn the_regions_building_trade_rises_and_falls() {
    let all: Vec<u32> = (0..90).map(|d| crate::builders::region_posts(30_000, d)).collect();
    let (lo, hi) = (*all.iter().min().unwrap(), *all.iter().max().unwrap());
    assert!(lo < 30 && hi > 150, "{lo}..{hi}");
}

#[test]
fn newcomers_come_for_a_contractors_posts() {
    let mut w = town();
    let yard = open(&mut w, LandUse::Industrial, BusinessKind::Contractor, 0);
    w.buildings[yard].business_mut().unwrap().crews = 2;
    w.buildings[yard].recompute_capacity();
    assert_eq!(w.buildings[yard].free_jobs(), 8);
    let home = site(&mut w);
    w.finish_construction(home);
    w.buildings[home].homes = 40;
    w.buildings[home].rent = 1.0;
    for _ in 0..10 {
        w.immigrate();
    }
    let came: u32 = w.builders.today.moved_in_for_work;
    assert!(came >= 2, "builders moved in for the work: {came}");
    assert!(w.buildings[yard].workers.len() as u32 >= came);
}

#[test]
fn a_ground_clean_up_is_let_to_a_contractor_whose_crew_digs_it() {
    let mut w = town();
    let yard = open(&mut w, LandUse::Industrial, BusinessKind::Contractor, 4);
    let at = w.lots[w.buildings[yard].lot].center + Vec2::new(0.0, 40.0);
    w.contamination.add(at, 40.0, 0.8);
    let q = w.start_cleanup(at, 30.0).expect("a clean-up");
    let j = w.cleanups[0].clone();
    assert_eq!(j.contractor, Some(yard), "let to the contractor in town");
    assert!(j.anchor.is_some());
    assert_eq!(j.hours, (q.days as f32 * crate::clock::WORK_HOURS_PER_DAY) as u32);
    // Its crew report at the muster point.
    let crew = w.cleanup_crew(j.id);
    assert_eq!(crew.len(), 4);
    assert_eq!(w.crew_site(crew[0]), j.anchor);
    // No crew there: no digging; the crew at work: an hour's dig.
    while !w.clock.is_work_hours() {
        w.clock.tick += 60;
    }
    w.hourly_cleanups();
    assert_eq!(w.cleanups[0].done, 0);
    at_work(&mut w, &crew, j.anchor.unwrap());
    w.hourly_cleanups();
    assert_eq!(w.cleanups[0].done, 1);
    // Its crew is busy: a second one goes to a firm from out of town.
    let far = at + Vec2::new(200.0, 0.0);
    w.contamination.add(far, 40.0, 0.8);
    if w.start_cleanup(far, 30.0).is_ok() {
        let k = w.cleanups.last().unwrap();
        assert!(k.contractor.is_none() && !k.firm.is_empty());
    }
}

#[test]
fn an_older_saves_contractors_get_their_crews_on_the_books() {
    let mut w = town();
    let yard = open(&mut w, LandUse::Industrial, BusinessKind::Contractor, 6);
    let s = site(&mut w);
    // An r31 site run with labourers hired at its gate.
    let at = w.lots[w.buildings[s].lot].center;
    let lab = w.citizens.insert(Citizen::newcomer("Gate hand".into(), 99, 30, None, None, at, 0));
    w.citizens[lab].work = Some(s);
    w.buildings[s].workers.push(lab);
    w.buildings[yard].business_mut().unwrap().crews = 0;
    w.migrate(17, super::migrations::Stage::Data);
    let z = w.buildings[yard].business().unwrap();
    assert_eq!(z.crews, 2, "seven hands: two crews");
    assert_eq!(w.citizens[lab].work, Some(yard), "the labourer joined its crews");
    assert!(w.buildings[s].workers.is_empty() && w.buildings[s].jobs == 0);
    assert!(w.is_builder(lab));
}

#[test]
fn the_merchant_restocks_and_sells_to_builders_and_residents() {
    let mut w = town();
    let merchant = open(&mut w, LandUse::Commercial, BusinessKind::BuildersMerchant, 4);
    // Cement: every site's foundations take some, and nobody makes it here.
    let parts = Resource::Cement;
    assert!(crate::catalogue::site_materials().contains(&parts));
    // It restocks its trade stock (a bulk import).
    w.builders_hourly();
    assert!(w.buildings[merchant].business().unwrap().inbound_of(parts) > 0.0, "parts on order");
    for _ in 0..3000 {
        if w.buildings[merchant].business().unwrap().stock_of(parts) > 5.0 {
            break;
        }
        tick(&mut w, 1);
    }
    let stock = w.buildings[merchant].business().unwrap().stock_of(parts);
    assert!(stock > 5.0, "the racks filled: {stock}");
    // Its trade price beats a site's own import.
    let jobs = w.buildings[merchant].jobs;
    let price = w.buildings[merchant].business().unwrap().sell_price(parts, jobs);
    assert!(price < parts.base_price() * IMPORT_MARKUP, "{price}");
    // A builder's site buys its load over the trade counter.
    // (The seller index is built on the hour: one opened this hour is in it from the next.)
    w.seller_index_hour = None;
    let yard = open(&mut w, LandUse::Industrial, BusinessKind::Contractor, 4);
    let rev0 = w.buildings[merchant].business().unwrap().revenue_today;
    let loads0 = w.builders.today.merchant_loads;
    let s = site(&mut w);
    assert_eq!(contract(&w, s).builder, SiteBuilder::Local(yard));
    assert!(w.builders.today.merchant_loads > loads0, "bought from the merchant, not imported");
    assert!(w.buildings[merchant].business().unwrap().revenue_today > rev0);
    assert!(w.builders.today.trade_sales > 0.0);
    // The builder fills its yard from the merchant in the morning.
    let sales0 = w.builders.today.trade_sales;
    // (Loads that were on their way to its own site when it opened.)
    w.buildings[yard].business_mut().unwrap().stock.clear();
    w.buildings[yard].business_mut().unwrap().inbound.clear();
    while w.clock.hour() != 7 {
        w.clock.tick += 60 - w.clock.tick % 60;
    }
    w.builders_hourly();
    let yard_in = w.buildings[yard].business().unwrap().inbound_of(parts) + w.buildings[yard].business().unwrap().stock_of(parts);
    assert!(yard_in > 0.0, "the yard's stock on its way");
    assert!(w.builders.today.trade_sales > sales0, "bought over the merchant's counter");
    // Residents shop there too: DIY goods off its shop floor.
    w.buildings[merchant].business_mut().unwrap().add(Resource::Goods, 10.0);
    assert!(w.buildings[merchant].business().unwrap().sells(Resource::Goods));
    let at = w.lots[w.buildings[merchant].lot].center;
    let shopper = w.citizens.insert(Citizen::newcomer("Shopper".into(), 4242, 35, None, None, at, 0));
    w.citizens[shopper].savings = 500.0;
    let rev1 = w.buildings[merchant].business().unwrap().revenue_today;
    w.buy(shopper, merchant, Resource::Goods);
    assert!(w.buildings[merchant].business().unwrap().revenue_today > rev1, "a resident bought something");
    // Other trades restocking find it in the market too.
    w.refresh_seller_index();
    let found = w.best_seller(parts, at, 2.0, BuildingId::default());
    assert_eq!(found.map(|f| f.0), Some(merchant));
}

/// [r38-load] What a merchant takes between midnight and its own books a few
/// minutes later is in the builders' books too.
#[test]
fn a_merchants_takings_reach_the_days_books_whole() {
    let mut w = town();
    let merchant = open(&mut w, LandUse::Commercial, BusinessKind::BuildersMerchant, 4);
    let sell = |w: &mut World, x: f32| w.buildings[merchant].business_mut().unwrap().revenue_today += x;
    sell(&mut w, 100.0);
    w.builders_daily();
    sell(&mut w, 20.0);
    w.daily_businesses();
    assert_eq!(w.builders.yesterday().unwrap().merchant_takings, 120.0);
}

#[test]
fn a_builder_with_no_work_goes_bust_and_its_job_is_let_again() {
    let mut w = town();
    let yard = open(&mut w, LandUse::Industrial, BusinessKind::Contractor, 4);
    let s = site(&mut w);
    assert_eq!(contract(&w, s).builder, SiteBuilder::Local(yard));
    // Deep in debt for five nights: it shuts.
    for _ in 0..6 {
        w.buildings[yard].business_mut().unwrap().money = -5_000.0;
        w.daily_businesses();
    }
    assert!(w.buildings[yard].business().unwrap().closed, "bust");
    assert!(w.builders.today.busts >= 1);
    // Its site goes back out to tender (out of town now).
    assert!(w.needs_tender(s));
    w.tender_site(s);
    assert!(matches!(contract(&w, s).builder, SiteBuilder::OutOfTown { .. }));
}

#[test]
fn a_contract_survives_a_save_and_old_sites_load_without_one() {
    let mut w = town();
    let yard = open(&mut w, LandUse::Industrial, BusinessKind::Contractor, 4);
    let s = site(&mut w);
    let untendered = site(&mut w);
    // A site from before the builders: no contract.
    w.buildings[untendered].construction.as_mut().unwrap().contract = None;
    assert!(w.needs_tender(untendered));
    let k = contract(&w, s);
    let back = World::from_ron(&w.to_ron().unwrap()).expect("loads");
    assert_eq!(back.buildings[s].construction.as_ref().unwrap().contract.as_ref(), Some(&k));
    assert!(back.buildings[untendered].construction.as_ref().unwrap().contract.is_none());
    assert_eq!(back.builders, w.builders);
    assert_eq!(back.buildings[yard].business().unwrap().kind, BusinessKind::Contractor);
}

#[test]
fn the_pressures_ask_for_a_contractor_and_a_merchant_when_jobs_go_out_of_town() {
    let mut s = crate::pressure::Signals::default();
    s.outside_contracts = 6.0;
    s.site_material_units = 900.0;
    let supply = crate::pressure::Supply::default();
    let r = crate::pressure::assess(&s, &supply);
    let get = |k: crate::pressure::PressureKind| r.iter().find(|p| p.kind == k).unwrap().clone();
    assert!(get(crate::pressure::PressureKind::Contractor).wants_more());
    assert!(get(crate::pressure::PressureKind::BuildersMerchant).wants_more());
    assert_eq!(crate::pressure::PressureKind::Contractor.business(), Some(BusinessKind::Contractor));
}


/// [r37-econ] (audit item 53) One "open contractor" test: `contractors()`
/// lists exactly the yards `is_contractor` accepts, and a shut yard is in
/// neither (nor is the trade "local" any more).
#[test]
fn contractors_lists_the_open_yards_only() {
    let mut w = town();
    let yard = open(&mut w, LandUse::Industrial, BusinessKind::Contractor, 4);
    let ids: Vec<BuildingId> = w.contractors().map(|(id, _)| id).collect();
    let open_ones: Vec<BuildingId> = w.buildings.keys().filter(|b| w.is_contractor(*b)).collect();
    assert_eq!(ids, open_ones);
    assert!(ids.contains(&yard) && w.has_local_trade());
    w.buildings[yard].business_mut().unwrap().closed = true;
    assert!(!w.is_contractor(yard) && !w.contractors().any(|(id, _)| id == yard));
    assert!(!w.has_local_trade());
}
