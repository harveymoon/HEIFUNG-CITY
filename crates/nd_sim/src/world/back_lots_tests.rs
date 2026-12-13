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
    let z = w.buildings[id].business_mut().unwrap();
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
    let money = w.buildings[shop].business().unwrap().money;
    let near = w.back_lot_neighbours(back);
    let n = near.iter().find(|n| n.building == shop).expect("the shop is a neighbour");
    // [r26-backlots] A store reached by car makes it its own car park
    // (Harvey 2026-12-02); r23 gave it a stock yard.
    assert_eq!(n.use_, BackUse::CarPark, "a store wants parking");
    assert!(n.why_not.is_none(), "it would buy: {:?}", n.why_not);
    assert!(w.back_lot_note(back).unwrap().contains("would buy it"));
    assert!(w.take_back_lot(shop, back, BackUse::Yard));
    assert!(w.buildings[shop].business().is_some_and(|z| !z.closed) && w.buildings[shop].operating(), "it trades on");
    assert!(w.buildings[shop].business().unwrap().money < money, "it paid for the land");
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
    // [r26-backlots] A block of flats' garden, a house's yard or granny flat.
    let home_use = h.back_lot_neighbours(back).iter().find(|n| n.building == id).map(|n| n.use_);
    assert!(matches!(home_use, Some(BackUse::Garden | BackUse::Playground | BackUse::Pool | BackUse::Adu | BackUse::Annex)), "{home_use:?}");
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
        let z = w.buildings[shop].business_mut().unwrap();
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


// ── [r26-backlots] each building grows in its own way ───────────────────────

/// Homes on `lot`, finished, `households` of them let (stand-in households
/// so the block counts as let).
fn homes_on(w: &mut World, lot: LotId, floors: u8, tier: Tier, let_all: bool) -> BuildingId {
    let id = w.build_on_as(lot, None).expect("homes");
    w.finish_construction(id);
    let b = &mut w.buildings[id];
    b.floors = floors;
    b.tier = tier;
    b.recompute_capacity();
    let n = if let_all { b.homes as u64 } else { 1 };
    b.households = (1..=n).map(|i| HouseholdId::from(slotmap::KeyData::from_ffi(i | (1 << 32)))).collect();
    id
}

/// A middling two-storey house on `front` (a cheap two-storey block holds
/// six flats: not a house) whose seed makes it want a yard, not a granny
/// flat, on `back`.
fn house_wanting_a_yard(w: &mut World, front: LotId, back: LotId) -> (BuildingId, super::back_lots::BackNeighbour) {
    let house = homes_on(w, front, 2, Tier::Mid, true);
    assert!(World::is_house(&w.buildings[house]), "a two-storey house: {} homes", w.buildings[house].homes);
    for seed in 0..64u64 {
        w.buildings[house].seed = seed;
        let u = w.back_lot_neighbours(back).into_iter().find(|n| n.building == house).expect("a neighbour");
        if matches!(u.use_, BackUse::Playground | BackUse::Pool) {
            return (house, u);
        }
        assert_eq!(u.use_, BackUse::Adu, "a middling house: a yard or, by its seed, a granny flat");
    }
    panic!("no seed gave a yard");
}

/// A house takes the plot behind it as a fenced back yard (a playground or
/// a pool, by its seed); a rich one builds a granny flat: one more home,
/// kept through a recompute and a save, gone with the house. The city
/// sells the land and its treasury takes the price.
#[test]
fn houses_take_back_yards_and_rich_ones_a_granny_flat() {
    let mut w = block(LandUse::Residential);
    let (front, back) = front_with_backland(&w, LandUse::Residential);
    let (house, u) = house_wanting_a_yard(&mut w, front, back);
    // [r26-backlots] (re-review) Its owner must have the deposit to hand
    // (the independent landlords only past the float that pays dividends).
    let payer = w.landlord_of(house);
    let float = if payer == Account::Landlords { super::ledger::OUT_OF_TOWN_FLOAT } else { 0.0 };
    if w.economy.bank.balance(payer) < float + 1_000.0 {
        assert!(u.why_not.as_deref().is_some_and(|r| r.starts_with("its owner has")), "an owner with no money buys nothing: {:?}", u.why_not);
        let top_up = float + 50_000.0 - w.economy.bank.balance(payer);
        w.transfer(Account::Outside, payer, top_up as f32, Kind::Investment);
    }
    let u = w.back_lot_neighbours(back).into_iter().find(|n| n.building == house).expect("a neighbour");
    assert!(u.why_not.is_none(), "{:?}", u.why_not);
    let mut rich = w.clone();
    let treasury = w.economy.treasury;
    assert!(w.take_back_lot(house, back, u.use_));
    assert!(w.economy.treasury > treasury, "the city sold the land");
    assert!(w.estate.backlots[&back].from_city);
    assert_eq!(w.reconcile_ledger(), 0);
    // A dear house: a granny flat in its style, one more home.
    rich.buildings[house].tier = Tier::High;
    rich.buildings[house].recompute_capacity();
    let homes = rich.buildings[house].homes;
    assert_eq!(rich.back_lot_neighbours(back).iter().find(|n| n.building == house).map(|n| n.use_), Some(BackUse::Adu));
    assert!(rich.take_back_lot(house, back, BackUse::Adu));
    let r = rich.back_lot_use(back).expect("in use").clone();
    assert_eq!((r.use_, r.homes), (BackUse::Adu, 1));
    assert!(r.floors >= 1);
    assert_eq!(rich.buildings[house].homes, homes + 1, "one more home");
    rich.buildings[house].recompute_capacity();
    assert_eq!(rich.buildings[house].homes, homes + 1, "kept through a recompute");
    let w2 = World::from_ron(&rich.to_ron().unwrap()).unwrap();
    assert_eq!(w2.buildings[house].back_homes, 1, "kept in the save");
    rich.demolish(house);
    rich.prune_back_lots();
    assert!(rich.back_lot_use(back).is_none());
}

/// A grocer makes the plot behind it its own car park: the spaces add to
/// its parking; a hotel builds a second block (more beds, some jobs); a
/// block of flats full to the last home builds a second block (more homes).
#[test]
fn stores_take_car_parks_and_hotels_and_full_blocks_a_second_block() {
    let mut w = block(LandUse::Commercial);
    let (front, back) = front_with_backland(&w, LandUse::Commercial);
    let mut g = w.clone();
    let grocer = trading(&mut g, front, BusinessKind::Grocery, 20.0);
    let n = g.back_lot_neighbours(back).into_iter().find(|n| n.building == grocer).expect("a neighbour");
    assert_eq!(n.use_, BackUse::CarPark, "a store wants parking");
    let cap = g.buildings[grocer].parking_capacity;
    assert!(g.take_back_lot(grocer, back, BackUse::CarPark));
    let r = g.back_lot_use(back).unwrap().clone();
    assert!(r.spaces >= super::back_lots::CAR_PARK_MIN_SPACES, "{} spaces", r.spaces);
    assert_eq!(g.buildings[grocer].parking_capacity, cap + r.spaces, "its own spaces grow");
    assert_eq!(g.reconcile_ledger(), 0);
    // A hotel.
    let hotel = trading(&mut w, front, BusinessKind::Hotel, 50.0);
    w.buildings[hotel].floors = 5;
    w.buildings[hotel].recompute_capacity();
    let beds = w.hotel_beds(hotel);
    assert_eq!(w.back_lot_neighbours(back).iter().find(|n| n.building == hotel).map(|n| n.use_), Some(BackUse::Annex));
    assert!(w.take_back_lot(hotel, back, BackUse::Annex));
    let r = w.back_lot_use(back).unwrap().clone();
    assert!(r.beds >= 4 && r.floors >= 1 && r.jobs >= 1, "{r:?}");
    assert_eq!(w.hotel_beds(hotel), beds + r.beds, "its rooms grow with it");
    // A block of flats, every home let.
    let mut h = block(LandUse::Residential);
    let (front, back) = front_with_backland(&h, LandUse::Residential);
    let flats = homes_on(&mut h, front, 5, Tier::Mid, true);
    let homes = h.buildings[flats].homes;
    assert_eq!(h.back_lot_neighbours(back).iter().find(|n| n.building == flats).map(|n| n.use_), Some(BackUse::Annex));
    assert!(h.take_back_lot(flats, back, BackUse::Annex));
    let r = h.back_lot_use(back).unwrap().clone();
    assert!(r.homes >= 2, "{r:?}");
    assert_eq!(h.buildings[flats].homes, homes + r.homes, "its homes grow");
    // Half let: a garden, no second block.
    let mut half = block(LandUse::Residential);
    let (front, back) = front_with_backland(&half, LandUse::Residential);
    let flats = homes_on(&mut half, front, 5, Tier::Mid, false);
    assert_eq!(half.back_lot_neighbours(back).iter().find(|n| n.building == flats).map(|n| n.use_), Some(BackUse::Garden));
}

/// Who gets it: the first buys from the city; a neighbour that would build
/// buys a yard from its holder at the holder's price (the holder is paid);
/// when the business holding a plot goes under, the city takes it back.
#[test]
fn a_neighbour_buys_a_yard_from_its_holder_and_the_city_takes_back_a_failed_ones() {
    let mut w = block(LandUse::Commercial);
    let (front, back) = front_with_backland(&w, LandUse::Commercial);
    // Another road plot touching the same back plot.
    let other = w.lots.iter().filter(|(id, l)| *id != front && !l.landlocked && l.car_access() && l.building.is_none() && crate::estate::lots_touch(l, &w.lots[back])).map(|(id, _)| id).min().expect("a second neighbour");
    let works = trading(&mut w, front, BusinessKind::Office, 0.0);
    assert!(w.take_back_lot(works, back, BackUse::Garden));
    let hotel = trading(&mut w, other, BusinessKind::Hotel, 50.0);
    w.buildings[hotel].floors = 5;
    w.buildings[hotel].recompute_capacity();
    assert!(w.back_lot_sellable(back), "a garden is for sale");
    let held = w.buildings[works].business().unwrap().money;
    let n = w.back_lot_neighbours(back).into_iter().find(|n| n.building == hotel).expect("the hotel is a neighbour");
    assert_eq!(n.use_, BackUse::Annex);
    assert!(n.why_not.is_none(), "{:?}", n.why_not);
    assert!(w.take_back_lot_from(hotel, back, BackUse::Annex));
    let r = w.back_lot_use(back).unwrap();
    assert_eq!((r.by, r.use_, r.from_city), (hotel, BackUse::Annex, false));
    assert!(w.buildings[works].business().unwrap().money > held, "the holder was paid");
    assert_eq!(w.estate.stats.back_resales_total, 1);
    assert!(!w.back_lot_sellable(back), "a block on it is not for sale");
    assert_eq!(w.reconcile_ledger(), 0);
    // The hotel goes under: the city takes the plot back.
    w.buildings[hotel].business_mut().unwrap().closed = true;
    w.prune_back_lots();
    assert!(w.back_lot_use(back).is_none());
    assert_eq!(w.estate.stats.back_returned_total, 1);
    assert_eq!(w.buildings[hotel].back_beds, 0, "its beds went with it");
    assert!(w.back_lot_free(back), "a meadow the city offers again");
}

/// A plot with a sliver under a low raised road is built on the rest: the
/// strip under the deck is cut off and the rest takes no refusal.
#[test]
fn a_plot_with_a_sliver_under_a_low_deck_is_cut_free_of_it() {
    let mut w = block(LandUse::Commercial);
    let poly = vec![Vec2::new(0.0, 0.0), Vec2::new(30.0, 0.0), Vec2::new(30.0, 30.0), Vec2::new(0.0, 30.0)];
    assert!(w.clip_off_decks(&poly).is_some_and(|c| (crate::geom::polygon_area(&c).abs() - 900.0).abs() < 1.0) || w.deck_cap_of(&poly).is_none(), "no deck: nothing to cut");
    // A column standing just inside the plot's edge.
    w.pillars.push(crate::pillars::Pillar { at: Vec2::new(15.0, 0.5), dir: Vec2::X, half_width: 5.0, level: 6.0, way: 0 });
    assert!(w.pillars_on(&poly));
    let rest = w.clip_off_decks(&poly).expect("built on the rest");
    let area = crate::geom::polygon_area(&rest).abs();
    assert!(area > 800.0 && area < 900.0, "a strip cut off: {area}");
    assert!(!w.pillars_on(&rest), "clear of the column");
    // A column in the middle: no plot.
    w.pillars.clear();
    w.pillars.push(crate::pillars::Pillar { at: Vec2::new(15.0, 15.0), dir: Vec2::X, half_width: 5.0, level: 6.0, way: 0 });
    assert!(w.clip_off_decks(&poly).is_none_or(|r| crate::geom::polygon_area(&r).abs() >= 450.0 && !w.pillars_on(&r)));
}

/// [r26-backlots] (review) A field spreading over a plot a neighbour holds
/// as its yard buys it from that neighbour when it reserves it: the yard
/// is on offer to the site, the holder is paid (by the farm's deposit and
/// its bank's loan), its use ends, the plot joins the field, the ledger
/// reconciles, and the nightly prune does not pay twice.
#[test]
fn a_field_buys_a_held_yard_from_its_holder_when_it_spreads_over_it() {
    let mut w = block(LandUse::Industrial);
    let (front, back) = front_with_backland(&w, LandUse::Industrial);
    let other = w.lots.iter().filter(|(id, l)| *id != front && !l.landlocked && l.car_access() && l.building.is_none() && crate::estate::lots_touch(l, &w.lots[back])).map(|(id, _)| id).min().expect("a second neighbour");
    let works = trading(&mut w, front, BusinessKind::Fab, 0.0);
    assert!(w.take_back_lot(works, back, BackUse::Yard));
    let farm = trading(&mut w, other, BusinessKind::GrainFarm, 50.0);
    let held = w.buildings[works].business().unwrap().money;
    let cash = w.buildings[farm].business().unwrap().money;
    let resales = w.estate.stats.back_resales_total;
    assert!(w.site_clear_for_growth(back, SiteRule::ANY), "a held yard is for sale to a site");
    // The plots a site may buy round the farm (the field's, a works', a
    // tower's search) list the held yard ...
    let ours = w.buildings[farm].plot.lots(w.buildings[farm].lot);
    assert!(w.plots_next_to(&ours, LandUse::Industrial, 2, None).iter().any(|(_, l)| *l == back), "the yard is on offer to the field");
    // ... and the site that reserves it (`take_plots`, the path fields,
    // works and towers buy through) pays its holder there and then.
    w.take_plots(farm, &[back], "spread");
    assert!(w.buildings[farm].plot.lots(w.buildings[farm].lot).contains(&back), "the field is over the yard");
    assert!(w.back_lot_use(back).is_none(), "the yard is gone");
    assert!(w.buildings[works].business().unwrap().money > held, "the holder was paid");
    assert!(w.buildings[farm].business().unwrap().money < cash, "the farm paid");
    assert_eq!(w.estate.stats.back_resales_total, resales + 1);
    assert_eq!(w.reconcile_ledger(), 0);
    w.prune_back_lots();
    assert_eq!(w.estate.stats.back_resales_total, resales + 1, "not paid twice");
}

/// [r26-backlots] (review) A house's yard from the city: its owner puts the
/// deposit down from its own money, booked as a land sale (not property
/// tax); the bank's loan for the rest moves no money from out of town.
#[test]
fn a_house_yard_is_a_land_sale_paid_by_its_owner() {
    let mut w = block(LandUse::Residential);
    let (front, back) = front_with_backland(&w, LandUse::Residential);
    let (house, u) = house_wanting_a_yard(&mut w, front, back);
    let price = w.back_land_price(back);
    let deposit = price * super::land_assembly::LAND_DEPOSIT;
    let outside = w.economy.bank.balance(Account::Outside);
    let tax = w.economy.ledger.today_of(crate::economy::Flow::PropertyTax);
    assert!(w.take_back_lot(house, back, u.use_));
    let sold = w.economy.ledger.today_of(crate::economy::Flow::LandSales) as f64;
    assert!((sold - deposit).abs() < 1.0, "the deposit booked as a land sale: {sold} vs {deposit}");
    assert_eq!(w.economy.bank.balance(Account::Outside), outside, "no money from out of town");
    assert_eq!(w.economy.ledger.today_of(crate::economy::Flow::PropertyTax), tax, "not property tax");
    assert!((w.estate.backlots[&back].paid as f64 - price).abs() < 1.0);
    assert_eq!(w.reconcile_ledger(), 0);
    // [r26-backlots] (re-review) Run down but lived in: it keeps its yard
    // (it has not gone under); emptied as well, the city takes it back.
    w.buildings[house].condition = 0.1;
    w.prune_back_lots();
    assert!(w.back_lot_use(back).is_some(), "a run-down house still lived in keeps its yard");
    w.buildings[house].households.clear();
    let back_to_city = w.prune_back_lots();
    assert_eq!(back_to_city, vec![back], "a run-down empty house's yard goes back to the city");
}

/// [r26-backlots] (review) A farm spreads over the backland behind it even
/// when the two plots' outlines leave a hairline gap (as on Harvey's
/// cities, where their exact union is half their area): for a field a
/// shared edge is enough.
#[test]
fn a_farm_takes_the_backland_behind_it_across_a_hairline_gap() {
    let mut w = block(LandUse::Industrial);
    let (front, back) = front_with_backland(&w, LandUse::Industrial);
    // Pull the back plot 0.3 m away from the front one.
    let away = (w.lots[back].center - w.lots[front].center).normalize_or_zero() * 0.3;
    {
        let l = w.lots.get_mut(back).unwrap();
        for p in l.polygon.iter_mut() {
            *p += away;
        }
        l.center += away;
    }
    let polys = vec![w.lots[front].polygon.clone(), w.lots[back].polygon.clone()];
    let area: f32 = polys.iter().map(|p| crate::geom::polygon_area(p).abs()).sum();
    let union = crate::zoning::joined_outline(&polys).map_or(0.0, |u| crate::geom::polygon_area(&u).abs());
    assert!(union < area * 0.97, "the outlines do not union into one piece: {union} of {area}");
    assert!(crate::estate::lots_touch(&w.lots[front], &w.lots[back]), "but they share an edge");
    let farm = trading(&mut w, front, BusinessKind::GrainFarm, 50.0);
    assert!(w.grow_site_in_place(farm), "the field spreads");
    let b = &w.buildings[farm];
    assert!(b.plot.lots(b.lot).contains(&back) || b.plot.pending_lots.contains(&back), "over the backland behind it");
    assert_eq!(w.reconcile_ledger(), 0);
}

/// A low raised street (level 6 m: no storey fits under it) whose deck
/// reaches `into` metres over the bottom edge of a 30 m square plot at
/// (1000, 1000), far from the block's streets; and the plot.
fn low_deck_over_a_plot_edge(w: &mut World, into: f32) -> (Vec<Vec2>, f32) {
    let hw = crate::roads::WaySpec::street(1, 1).widths().deck;
    let y = 1000.0 - hw + into;
    w.roads.add_polyline_levels(&[Vec2::new(960.0, y), Vec2::new(1070.0, y)], &[6.0, 6.0], 1, 1, crate::roads::RoadKind::Street);
    (vec![Vec2::new(1000.0, 1000.0), Vec2::new(1030.0, 1000.0), Vec2::new(1030.0, 1030.0), Vec2::new(1000.0, 1030.0)], hw)
}

/// [r26-backlots] (re-review) A plot whose edge lies under a real low deck
/// (not only a column) is cut free of it: what is left starts
/// `DECK_CLEAR_M` past the deck's edge, has the area that leaves, and no
/// deck too low for a storey over it.
#[test]
fn a_plot_with_a_sliver_under_a_real_low_deck_keeps_the_rest() {
    let mut w = block(LandUse::Commercial);
    let (poly, _) = low_deck_over_a_plot_edge(&mut w, 4.0);
    assert_eq!(w.deck_cap_of(&poly), Some(0), "the deck is too low for a storey over the plot's edge");
    let rest = w.clip_off_decks(&poly).expect("built on the rest");
    let want = 30.0 * (30.0 - 4.0 - super::pillars::DECK_CLEAR_M);
    let area = crate::geom::polygon_area(&rest).abs();
    assert!((area - want).abs() < 1.0, "the strip under the deck cut off: {area} m2, want {want}");
    assert!(rest.iter().all(|p| p.y >= 1000.0 + 4.0 + super::pillars::DECK_CLEAR_M - 0.01), "the cut runs past the deck's edge: {rest:?}");
    assert_ne!(w.deck_cap_of(&rest), Some(0), "nothing too low over what is left");
    // Most of the plot under the deck: no plot.
    let mut w = block(LandUse::Commercial);
    let (poly, _) = low_deck_over_a_plot_edge(&mut w, 20.0);
    assert!(w.clip_off_decks(&poly).is_none(), "under half left: no plot");
}

/// [r26-backlots] (re-review) Only parcels a road change cut anew are cut
/// free of a deck: a parcel carried over (and so every parcel of a loaded
/// save) keeps its outline, its key and its lot.
#[test]
fn only_fresh_parcels_are_cut_free_of_a_deck() {
    let mut w = block(LandUse::Commercial);
    let (poly, _) = low_deck_over_a_plot_edge(&mut w, 4.0);
    let mut p = w.parcels.parcels[0].clone();
    p.polygon = poly.clone();
    p.center = Vec2::new(1015.0, 1015.0);
    p.rough = false;
    let mut kept = vec![p.clone()];
    assert_eq!(w.clip_fresh_under_decks(&mut kept, &[false]), 0);
    assert_eq!(kept[0].polygon, poly, "a parcel carried over keeps its outline");
    let mut fresh = vec![p];
    assert_eq!(w.clip_fresh_under_decks(&mut fresh, &[true]), 1);
    assert!(crate::geom::polygon_area(&fresh[0].polygon).abs() < 900.0 - 100.0 && !fresh[0].under_deck, "a fresh one is cut: {:?}", fresh[0].polygon);
}

/// [r26-backlots] (re-review) A saved city with a low deck over the edge of
/// a zoned plot and back plots in neighbours' use loads with every lot
/// under its key and outline, every parcel's outline as saved, and every
/// back plot with its holder: the deck cut never runs on a load (r26's
/// first cut re-keyed lots on Harvey's big city at load).
#[test]
fn a_save_with_a_low_deck_and_held_back_plots_loads_with_the_same_lots() {
    let mut w = block(LandUse::Commercial);
    let (front, back) = front_with_backland(&w, LandUse::Commercial);
    let shop = trading(&mut w, front, BusinessKind::GadgetShop, 0.0);
    assert!(w.take_back_lot(shop, back, BackUse::Yard));
    // A low deck laid over the edge of a zoned plot of the block (the
    // parcels as they stand: only a recut would cut it free).
    let edge = w.lots.iter().filter(|(_, l)| l.building.is_none() && !l.landlocked && l.center.y > 20.0).map(|(id, l)| (id, l.center)).min_by(|a, b| a.0.cmp(&b.0)).expect("a zoned plot");
    let (lo, hi) = crate::geom::bounds(&w.lots[edge.0].polygon);
    let hw = crate::roads::WaySpec::street(1, 1).widths().deck;
    let x = lo.x - hw + 3.0;
    w.roads.add_polyline_levels(&[Vec2::new(x, lo.y - 40.0), Vec2::new(x, hi.y + 40.0)], &[6.0, 6.0], 1, 1, crate::roads::RoadKind::Street);
    assert_eq!(w.deck_cap_of(&w.lots[edge.0].polygon), Some(0), "the plot's edge is under the low deck");
    let lots = |w: &World| -> Vec<(LotId, Vec<Vec2>, Option<BuildingId>)> { w.lots.iter().map(|(id, l)| (id, l.polygon.clone(), l.building)).collect() };
    let parcels = |w: &World| -> Vec<Vec<Vec2>> { w.parcels.parcels.iter().map(|p| p.polygon.clone()).collect() };
    let held = |w: &World| -> Vec<(LotId, BuildingId, BackUse)> { w.estate.backlots.iter().map(|(l, r)| (*l, r.by, r.use_)).collect() };
    let w2 = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert_eq!(lots(&w2), lots(&w), "every lot under its key and outline");
    assert_eq!(parcels(&w2), parcels(&w), "every parcel as saved");
    assert_eq!(held(&w2), held(&w), "every back plot with its holder");
    assert_eq!(w2.back_lot_use(back).map(|r| r.by), Some(shop));
}

/// [r37-econ] (audit item 50) One car park a store: a store with a back
/// plot paved as its car park buys no plot next door for another, and a
/// store with one bought next door paves no back plot.
#[test]
fn a_store_holds_one_car_park_not_one_of_each_kind() {
    let w = block(LandUse::Commercial);
    let (front, back) = front_with_backland(&w, LandUse::Commercial);
    let mut g = w.clone();
    let grocer = trading(&mut g, front, BusinessKind::Grocery, 20.0);
    assert!(!g.has_own_car_park(grocer));
    assert!(g.take_back_lot(grocer, back, BackUse::CarPark));
    assert!(g.has_own_car_park(grocer), "its back car park counts");
    assert!(g.buy_back_lot(grocer).is_none(), "no second car park next door");
    // The other way round: a car park of its own bought next door.
    let mut h = w.clone();
    let grocer = trading(&mut h, front, BusinessKind::Grocery, 20.0);
    let other = h.buildings.keys().find(|b| *b != grocer).expect("another building");
    h.vehicles.market.serves.insert(other, grocer);
    assert!(h.has_own_car_park(grocer));
    assert!(h.back_lot_neighbours(back).iter().filter(|n| n.building == grocer).all(|n| n.use_ != BackUse::CarPark), "no back car park beside it");
}
