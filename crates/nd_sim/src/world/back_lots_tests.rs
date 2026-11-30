//! [r23-backlots] Neighbours taking in the landlocked plots behind them
//! (`world/back_lots.rs`).

use super::*;
use crate::bank::Account;
use crate::estate::BackUse;
use crate::market::DayBook;

/// A block between two streets 300 m apart, zoned `lu` all over (its
/// backland too), as in `land_malls_tests`.
fn block(lu: LandUse) -> World {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(-200.0, 300.0), Vec2::new(200.0, 300.0)], 1, 1);
    let ids: Vec<usize> = (0..w.parcels.len())
        .filter(|&i| {
            let c = w.parcels.parcels[i].center;
            c.y > 0.0 && c.y < 300.0 && c.x.abs() < 190.0
        })
        .collect();
    w.project = None;
    w.paint_parcels(&ids, Some(lu), None);
    w.try_implement().expect("implemented");
    w
}

/// A road plot with an empty landlocked plot touching it.
fn front_with_backland(w: &World, lu: LandUse) -> (LotId, LotId) {
    let mut fronts: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.land_use == lu && !l.landlocked && l.car_access()).map(|(id, _)| id).collect();
    fronts.sort();
    for f in fronts {
        let back = w.lots.iter().find(|(id, l)| w.back_lot_free(*id) && crate::estate::lots_touch(l, &w.lots[f])).map(|(id, _)| id);
        if let Some(b) = back {
            return (f, b);
        }
    }
    panic!("no road plot with backland behind it in the block");
}

/// A business open on `lot` a week, paying its way, with cash.
fn trading(w: &mut World, lot: LotId, kind: BusinessKind, profit: f32) -> BuildingId {
    let id = w.build_on_as(lot, Some(kind)).expect("a site");
    w.finish_construction(id);
    w.transfer(Account::Outside, Account::Business(id), 50_000.0, Kind::Investment);
    let z = w.buildings[id].business.as_mut().unwrap();
    z.days_open = 9;
    z.books = (0..4).map(|_| DayBook { revenue: 100.0 + profit, spend: 100.0, ..Default::default() }).collect();
    id
}

/// A shop on the street takes in the meadow behind it as its yard without
/// closing, pays a deposit on the land, and the plot is no longer offered
/// to anyone else; the lot card says whose it is.
#[test]
fn a_shop_takes_the_meadow_behind_it_as_its_yard() {
    let mut w = block(LandUse::Commercial);
    let (front, back) = front_with_backland(&w, LandUse::Commercial);
    let shop = trading(&mut w, front, BusinessKind::GadgetShop, 0.0);
    let money = w.buildings[shop].business.as_ref().unwrap().money;
    let near = w.back_lot_neighbours(back);
    let n = near.iter().find(|n| n.building == shop).expect("the shop is a neighbour");
    assert_eq!(n.use_, BackUse::Yard, "a shop just paying its way keeps stock in a yard");
    assert!(n.why_not.is_none(), "it would buy: {:?}", n.why_not);
    assert!(w.back_lot_note(back).unwrap().contains("would buy it"));
    assert!(w.take_back_lot(shop, back, BackUse::Yard));
    assert!(w.buildings[shop].business.as_ref().is_some_and(|z| !z.closed) && w.buildings[shop].operating(), "it trades on");
    assert!(w.buildings[shop].business.as_ref().unwrap().money < money, "it paid for the land");
    assert!(!w.back_lot_free(back) && !w.site_clear(back, SiteRule::ANY), "nobody else is offered it");
    assert!(w.back_lot_note(back).unwrap().contains("yard"));
    assert_eq!(w.reconcile_ledger(), 0);
    assert_eq!(w.ledger_sum(), 0);
}

/// A firm doing well and short of room puts a wing over the plot: more
/// jobs, kept through a recompute and a save; when the firm's building
/// goes, the plot is a meadow again and the jobs go with it.
#[test]
fn a_busy_firm_builds_a_wing_over_the_back_plot_and_its_jobs_follow_it() {
    let mut w = block(LandUse::Commercial);
    let (front, back) = front_with_backland(&w, LandUse::Commercial);
    let shop = trading(&mut w, front, BusinessKind::Office, 500.0);
    // Fully staffed: the generic "wants to expand" reading.
    let jobs = w.buildings[shop].jobs;
    let staff: Vec<CitizenId> = w.citizens.keys().take(jobs as usize).collect();
    w.buildings[shop].workers = staff;
    assert!(w.back_lot_neighbours(back).iter().any(|n| n.building == shop), "a neighbour");
    assert!(w.take_back_lot(shop, back, BackUse::Extension));
    let r = w.back_lot_use(back).expect("in use").clone();
    assert_eq!(r.use_, BackUse::Extension);
    // (Its jobs split over its units, its own among them.)
    let grown = w.buildings[shop].jobs;
    assert!(r.jobs >= 2 && grown > jobs && w.buildings[shop].back_jobs == r.jobs, "{jobs} -> {grown} jobs (wing {})", r.jobs);
    w.buildings[shop].recompute_capacity();
    assert_eq!(w.buildings[shop].jobs, grown, "the wing's jobs survive a recompute");
    let w2 = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert_eq!(w2.back_lot_use(back).map(|r| r.use_), Some(BackUse::Extension), "kept in the save");
    assert_eq!(w2.buildings[shop].back_jobs, r.jobs);
    // The building comes down: the plot is free again, the jobs gone.
    w.demolish(shop);
    w.prune_back_lots();
    assert!(w.back_lot_use(back).is_none());
    assert!(w.buildings.get(shop).is_none_or(|b| b.back_jobs == 0), "the jobs went with it");
    assert!(w.back_lot_free(back) || w.lots.get(back).is_none_or(|l| l.building.is_some()));
}

/// The nightly pass: a meadow behind a café becomes its terrace, behind a
/// let block of flats the residents' garden; a plot nobody touches says
/// so plainly; a works never takes a plot zoned for homes; the pass is
/// deterministic.
#[test]
fn the_night_offers_meadows_to_their_neighbours() {
    let mut w = block(LandUse::Commercial);
    let (front, back) = front_with_backland(&w, LandUse::Commercial);
    let cafe = trading(&mut w, front, BusinessKind::Cafe, 0.0);
    assert_eq!(w.back_lot_neighbours(back).iter().find(|n| n.building == cafe).map(|n| n.use_), Some(BackUse::Terrace));
    let mut a = w.clone();
    let mut b = w.clone();
    for _ in 0..12 {
        a.clock.tick += 1440;
        b.clock.tick += 1440;
        a.use_back_lots();
        b.use_back_lots();
    }
    assert_eq!(a.estate.backlots, b.estate.backlots, "deterministic");
    assert!(a.estate.backlots.values().any(|r| r.by == cafe && r.use_ == BackUse::Terrace), "the café took a terrace within 12 nights");
    assert_eq!(a.reconcile_ledger(), 0);
    // A plot with no building beside it.
    let lonely = w.lots.iter().find(|(id, _)| w.back_lot_free(*id) && w.back_lot_neighbours(*id).is_empty()).map(|(id, _)| id);
    if let Some(l) = lonely {
        assert!(w.back_lot_note(l).unwrap().contains("road or footpath"));
    }
    // Homes: a works next door is no use for it.
    let mut h = block(LandUse::Residential);
    let (front, back) = front_with_backland(&h, LandUse::Residential);
    let id = h.build_on_as(front, None).expect("homes");
    h.finish_construction(id);
    assert_eq!(h.back_lot_neighbours(back).iter().find(|n| n.building == id).map(|n| n.use_), Some(BackUse::Garden));
    h.lots[front].land_use = LandUse::Industrial;
    h.buildings[id].land_use = LandUse::Industrial;
    h.set_business(id, Some(crate::market::Business::new(BusinessKind::Fab, 8)));
    assert!(h.back_lot_neighbours(back).iter().all(|n| n.building != id), "no works yard on a plot zoned for homes");
}

/// [r23-backlots review] Only true backland on sound ground is offered:
/// not rubble, and not a street plot that is landlocked only for its
/// shape (a narrow sliver along the street).
#[test]
fn only_true_backland_on_sound_ground_is_offered() {
    let mut w = block(LandUse::Commercial);
    let (front, back) = front_with_backland(&w, LandUse::Commercial);
    assert!(w.back_lot_free(back));
    let c = w.lots[back].center;
    w.services.rubble.push((back, c, u64::MAX));
    assert!(!w.back_lot_free(back), "rubble is no one's yard");
    w.services.rubble.clear();
    // A 4 m strip along the street: landlocked for being narrow, not backland.
    let keep = w.lots[back].polygon.clone();
    let f = &w.lots[front].polygon;
    let (x0, y0) = (f.iter().map(|p| p.x).fold(f32::MAX, f32::min), f.iter().map(|p| p.y).fold(f32::MAX, f32::min));
    w.lots[back].polygon = vec![Vec2::new(x0, y0), Vec2::new(x0 + 40.0, y0), Vec2::new(x0 + 40.0, y0 + 4.0), Vec2::new(x0, y0 + 4.0)];
    assert_ne!(crate::zoning::landlocked_why(LandUse::Commercial, &w.lots[back].polygon, &w.roads), Some("no_frontage"));
    assert!(!w.back_lot_free(back), "a narrow street plot is not backland");
    w.lots[back].polygon = keep;
    assert!(w.back_lot_free(back));
}

/// [r23-backlots review] A wing only where one fits (the renderer's test):
/// on a scrap the busy firm takes a yard and no jobs.
#[test]
fn a_scrap_too_small_for_a_wing_is_a_yard_without_jobs() {
    let mut w = block(LandUse::Commercial);
    let (front, back) = front_with_backland(&w, LandUse::Commercial);
    let shop = trading(&mut w, front, BusinessKind::Office, 500.0);
    let jobs = w.buildings[shop].jobs;
    let c = w.lots[back].center;
    w.lots[back].polygon = vec![c + Vec2::new(-2.5, -2.0), c + Vec2::new(2.5, -2.0), c + Vec2::new(0.0, 2.5)];
    assert!(crate::estate::back_wing_rect(&w.lots[back].polygon, w.lots[front].center).is_none());
    assert!(w.back_lot_free(back), "still backland");
    assert!(w.take_back_lot(shop, back, BackUse::Extension));
    let r = w.back_lot_use(back).expect("in use");
    assert_eq!((r.use_, r.jobs), (BackUse::Yard, 0), "a yard, no wing jobs");
    assert_eq!(w.buildings[shop].jobs, jobs);
}

/// [r23-backlots review] A buyer is judged on a week's books: one slack
/// day does not rule out a firm that paid its way over the week; a firm
/// that lost over the week waits. A busy, staffed firm on a week's books
/// wants a wing even when one of its last three days was slack.
#[test]
fn buyers_are_judged_on_a_weeks_books() {
    let mut w = block(LandUse::Commercial);
    let (front, back) = front_with_backland(&w, LandUse::Commercial);
    let shop = trading(&mut w, front, BusinessKind::Office, 0.0);
    let jobs = w.buildings[shop].jobs;
    // (A test town has no people: stand-in ids, only counted.)
    let staff: Vec<CitizenId> = (1..=jobs as u64).map(|i| CitizenId::from(slotmap::KeyData::from_ffi(i | (1 << 32)))).collect();
    w.buildings[shop].workers = staff;
    let set = |w: &mut World, last: f32, rest: f32| {
        let z = w.buildings[shop].business.as_mut().unwrap();
        z.books = (0..7).map(|i| DayBook { revenue: if i == 6 { last } else { rest }, spend: 100.0, ..Default::default() }).collect();
    };
    set(&mut w, 60.0, 150.0);
    let n = w.back_lot_neighbours(back).into_iter().find(|n| n.building == shop).unwrap();
    assert!(n.why_not.is_none(), "{:?}", n.why_not);
    let b = &w.buildings[shop];
    assert_eq!(n.use_, BackUse::Extension, "busy over the week: a wing (staffing {} of {} jobs)", b.staffing(), b.jobs);
    set(&mut w, 150.0, 90.0);
    let n = w.back_lot_neighbours(back).into_iter().find(|n| n.building == shop).unwrap();
    assert!(n.why_not.as_deref().is_some_and(|s| s.contains("lost money")), "{:?}", n.why_not);
}
