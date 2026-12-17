//! [r25-dense] Tests of block density (people living on a block, counted
//! at midnight), and of the rules that read it: dense, full, cheap blocks
//! on dear land stay cheap and get denser (split flats, rooftop storeys),
//! a rebuild at a higher tier only without a net loss of homes, the Stacks
//! only on low-density blocks (and in the Walled Quarter and the
//! Shantytown), towers near towers, holdouts, air rights. Harvey's answers
//! of 2026-12-01 (`docs/review/buildings_density_review_2026-12-01.md`).

use super::*;
use crate::estate::*;
use crate::world::test_util::{built, rect};

pub(super) fn town() -> World {
    World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() })
}

/// A street of cheap walk-ups of `floors` floors on one side of a road,
/// built on day 0, the clock at day 30, the pressure grid ready.
pub(super) fn street(floors: u8) -> (World, Vec<BuildingId>) {
    let mut w = town();
    w.add_road(&[Vec2::new(-700.0, 0.0), Vec2::new(700.0, 0.0)], 1, 1);
    w.add_zone(rect(-600.0, 8.0, 1200.0, 36.0), LandUse::Residential);
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Residential && l.car_access()).map(|(id, _)| id).collect();
    let mut all = Vec::new();
    for l in lots {
        all.extend(built(&mut w, l));
    }
    for &b in &all {
        let x = &mut w.buildings[b];
        x.floors = floors;
        x.tier = Tier::Low;
        x.built_tick = 0;
        x.recompute_capacity();
    }
    w.clock = crate::clock::SimClock::starting_at(30, 1, 0);
    w.estate.pressure = Pressure::new(w.grid_half(PRESSURE_CELL));
    w.estate.pressure.always = true;
    (w, all)
}

/// Fill `b` with `per_home` people in each of `share` of its homes
/// (stand-in households: only the counts are read).
pub(super) fn fill(w: &mut World, b: BuildingId, share: f32, per_home: usize) {
    let x = &mut w.buildings[b];
    let n = (x.homes as f32 * share).round() as usize;
    x.households = (0..n).map(|_| crate::citizens::HouseholdId::default()).collect();
    x.residents = (0..n * per_home).map(|_| CitizenId::default()).collect();
}

#[test]
fn the_block_count_is_people_living_there_not_passers_by() {
    let (mut w, homes) = street(6);
    assert!(w.lot_block(w.buildings[homes[0]].lot).is_none(), "nothing counted before the first midnight");
    for &b in &homes {
        fill(&mut w, b, 1.0, 3);
    }
    w.daily_density();
    let lot = w.buildings[homes[0]].lot;
    let d = w.lot_block(lot).expect("counted");
    // Every home on the cell is Low and taken, three people in each.
    assert!(d.homes > 0 && d.low_homes == d.homes, "{d:?}");
    assert!((d.low_share - 1.0).abs() < 1e-6 && (d.low_full - 1.0).abs() < 1e-6, "{d:?}");
    assert!((d.crowding - 1.0).abs() < 0.05, "three people in homes meant for three: {d:?}");
    assert!((d.per_ha - d.residents as f32 / CELL_HA).abs() < 0.5);
    // Passers-by do not count: a crowd on the street changes nothing.
    let before = w.estate.pressure.blocks.clone();
    let present = vec![500.0; w.estate.pressure.value.len()];
    let stalled = vec![0.0; w.estate.pressure.value.len()];
    w.estate.pressure.sample(&present, &stalled);
    w.daily_density();
    assert_eq!(w.estate.pressure.blocks, before);
    // Half the homes empty: not full.
    for &b in &homes {
        fill(&mut w, b, 0.5, 3);
    }
    w.daily_density();
    let d = w.lot_block(lot).unwrap();
    assert!(d.low_full < FULL_SHARE, "{d:?}");
}

#[test]
fn density_thresholds_read_as_meant() {
    let cell = |res: u16, homes: u16, low: u16, taken: u16| BlockDensity::from_cell(&[res, homes, homes * 3, low, taken]);
    let poor = cell(400, 140, 140, 135);
    assert!(poor.dense() && poor.dense_poor_full() && !poor.low_density());
    assert!(!cell(400, 140, 40, 40).dense_poor_full(), "mostly dearer homes");
    assert!(!cell(400, 140, 140, 90).dense_poor_full(), "the cheap homes are not full");
    assert!(cell(30, 15, 15, 15).low_density() && !cell(30, 15, 15, 15).dense());
}

#[test]
fn an_old_save_without_the_count_loads_and_a_save_keeps_it() {
    let (mut w, homes) = street(4);
    for &b in &homes {
        fill(&mut w, b, 1.0, 2);
    }
    // Not written while empty: a save from before reads the same.
    let ron = w.to_ron().unwrap();
    assert!(!ron::to_string(&w.estate.pressure).unwrap().contains("blocks"));
    assert!(World::from_ron(&ron).unwrap().estate.pressure.blocks.is_empty());
    w.daily_density();
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    let (a, b) = (&back.estate.pressure, &w.estate.pressure);
    assert_eq!((a.blocks.len(), a.n, a.half, a.blocks.iter().map(|c| c[0] as u32).sum::<u32>()), (b.blocks.len(), b.n, b.half, b.blocks.iter().map(|c| c[0] as u32).sum::<u32>()));
}

fn land(w: &mut World, v: f32) {
    w.land_value.fill(v);
    for b in w.buildings.values_mut() {
        b.update_rent(v);
    }
}

/// A street of six-floor cheap walk-ups, full of families of three, on
/// dear land: the Sham Shui Po case.
fn dense_poor_street() -> (World, Vec<BuildingId>) {
    let (mut w, homes) = street(6);
    for &b in &homes {
        fill(&mut w, b, 1.0, 3);
    }
    land(&mut w, 0.9);
    w.daily_density();
    (w, homes)
}

#[test]
fn a_dense_full_cheap_block_on_dear_land_stays_cheap() {
    let (mut w, homes) = dense_poor_street();
    let b = homes[homes.len() / 2];
    let lot = w.buildings[b].lot;
    assert!(w.keeps_cheap(lot), "{:?}", w.lot_block(lot));
    // No pressure to a dearer tier, not first in line.
    let case = w.redev_case(b);
    assert!(case.is_none_or(|c| !c.first_in_line && c.tier == Tier::Low), "{case:?}");
    assert_eq!(w.sale_tier(b), Tier::Low, "a sale rebuilds it cheap");
    // Emptied, the same street on the same land is first in line again.
    for &x in &homes {
        fill(&mut w, x, 0.3, 3);
    }
    w.daily_density();
    assert!(!w.keeps_cheap(lot));
    assert!(w.redev_case(b).is_none_or(|c| c.tier > Tier::Low), "half empty: the land's tier");
}

#[test]
fn a_rebuild_at_a_higher_tier_keeps_at_least_as_many_homes() {
    let (mut w, homes) = street(6);
    land(&mut w, 0.9);
    let b = homes[0];
    assert_eq!(w.buildings[b].homes, 18);
    // Nine floors of High flats hold 9 homes: not allowed; Mid at nine
    // floors holds 18: allowed.
    assert_eq!(w.homes_if_rebuilt(b, Tier::High, 9), 9);
    // (Counted, dense, not quite full: every home stands to be kept.)
    for &x in &homes {
        fill(&mut w, x, 0.8, 4);
    }
    w.daily_density();
    assert!(w.lot_block(w.buildings[b].lot).unwrap().dense());
    assert_eq!(w.rebuild_tier_keeping_homes(b, Tier::High, 9), Some(Tier::Mid));
    // Twenty floors of High flats: 20 homes, allowed.
    assert_eq!(w.rebuild_tier_keeping_homes(b, Tier::High, 20), Some(Tier::High));
    // Fewer floors than stand: no tier keeps them.
    assert_eq!(w.rebuild_tier_keeping_homes(b, Tier::High, 5), None);
    // A shop is not held to it.
    let mut s = w.buildings[b].clone();
    s.land_use = LandUse::Commercial;
    let sid = w.buildings.insert(s);
    assert_eq!(w.rebuild_tier_keeping_homes(sid, Tier::High, 2), Some(Tier::High));
    // On a dense, full, cheap block: Low whatever is asked.
    let (w2, homes2) = dense_poor_street();
    assert_eq!(w2.rebuild_tier_keeping_homes(homes2[3], Tier::High, 20), Some(Tier::Low));
    // [r25-dense fix pass] Off dense blocks too every home counts, taken or
    // free (answer 3): a block a third full is not rebuilt into fewer,
    // dearer flats (it was: only the lived-in homes counted).
    let (mut w3, homes3) = street(6);
    land(&mut w3, 0.9);
    fill(&mut w3, homes3[0], 0.3, 3);
    w3.daily_density();
    assert!(!w3.lot_block(w3.buildings[homes3[0]].lot).unwrap().dense());
    assert_eq!(w3.rebuild_tier_keeping_homes(homes3[0], Tier::High, 9), Some(Tier::Mid), "18 homes stood: nine High flats are too few");
    // A developer may build higher to keep them at the dearer tier, up to
    // the cap; past it, a tier lower.
    assert_eq!(w3.rebuild_keeping_homes(homes3[0], Tier::High, 9, 30), Some((Tier::High, 18)));
    assert_eq!(w3.rebuild_keeping_homes(homes3[0], Tier::High, 9, 12), Some((Tier::Mid, 9)));
}

#[test]
fn the_walled_quarter_keeps_cheap_homes_on_dense_dear_land() {
    use crate::districts::Look;
    let (w, homes) = dense_poor_street();
    let lot = w.buildings[homes[2]].lot;
    assert_eq!(w.look_tier_at(Look::Kowloon, Tier::High, lot), Tier::Low, "dense: the Walled Quarter stays cheap");
    assert_eq!(w.look_tier_at(Look::Patchwork, Tier::High, lot), Tier::Low);
    assert_eq!(w.look_tier_at(Look::Suburban, Tier::Low, lot), Tier::Mid, "other looks as before");
    let (mut w3, homes3) = street(2);
    let lot3 = w3.buildings[homes3[2]].lot;
    assert_eq!(w3.look_tier_at(Look::Kowloon, Tier::High, lot3), Tier::Mid, "not counted yet: as before");
    // [r25-dense fix pass] Counted but empty: as the look builds (the
    // quarters built every new block cheap on any counted block, and the
    // cheap homes stood empty).
    w3.daily_density();
    assert_eq!(w3.look_tier_at(Look::Kowloon, Tier::High, lot3), Tier::Mid);
    w3.buildings[homes3[2]].look = Some(Look::Kowloon);
    land(&mut w3, 0.9);
    assert!(w3.redev_case(homes3[2]).is_none_or(|c| c.tier == Tier::Low && !c.first_in_line), "never sold for a dearer tier");
}

#[test]
fn the_stacks_only_on_low_density_blocks_or_in_their_quarters() {
    use crate::districts::Look;
    let (mut w, homes) = street(2);
    let lot = w.buildings[homes[2]].lot;
    // Not counted yet: by land value, as r25-tall did.
    assert!(w.slum_look_allowed(lot, None, 0.2) && !w.slum_look_allowed(lot, None, 0.8));
    // Low density (empty homes): allowed on cheap land, never on dear
    // land (flag 10; the fix pass: an empty block downtown is low density).
    w.daily_density();
    assert!(w.lot_block(lot).unwrap().low_density());
    assert!(w.slum_look_allowed(lot, None, 0.2));
    assert!(!w.slum_look_allowed(lot, None, 0.9), "low density, dear land: no Stacks");
    // Dense: not, but in the Walled Quarter and the Shantytown always.
    let (w2, homes2) = dense_poor_street();
    let lot2 = w2.buildings[homes2[2]].lot;
    assert!(!w2.slum_look_allowed(lot2, None, 0.1), "dense, cheap land: tenements, not the Stacks");
    assert!(w2.slum_look_allowed(lot2, Some(Look::Kowloon), 0.9));
    assert!(w2.slum_look_allowed(lot2, Some(Look::Patchwork), 0.9));
    // Beside a tower: not, and what stands there is refaced.
    let t = homes[3];
    w.buildings[t].floors = 40;
    assert!(!w.slum_look_allowed(lot, None, 0.1), "within 60 m of a 40-floor building");
    let tp = w.lots[w.buildings[t].lot].center;
    let next = *homes.iter().filter(|x| **x != t && !w.containers.homes.contains_key(*x)).min_by(|a, b| w.lots[w.buildings[**a].lot].center.distance(tp).total_cmp(&w.lots[w.buildings[**b].lot].center.distance(tp))).unwrap();
    assert!(w.lots[w.buildings[next].lot].center.distance(tp) <= TOWER_SHADOW_M);
    assert!(!w.buildings[next].prime_site);
    assert!(w.reface_by_towers() >= 1);
    assert!(w.buildings[next].prime_site, "refaced");
    assert_eq!(w.reface_by_towers(), 0, "once");
}

#[test]
fn split_flats_are_cheaper_a_home_and_dearer_a_m2() {
    let (mut w, homes) = street(6);
    land(&mut w, 0.6);
    let b = homes[0];
    let (h0, r0) = (w.buildings[b].homes, w.buildings[b].rent);
    assert_eq!(h0, 18);
    w.set_split(b, 1);
    let (h1, r1) = (w.buildings[b].homes, w.buildings[b].rent);
    w.set_split(b, 2);
    let (h2, r2) = (w.buildings[b].homes, w.buildings[b].rent);
    assert_eq!((h1, h2), (24, 36), "3, 4, then 6 homes a floor");
    assert!(r1 < r0 && r2 < r1, "cheaper a home: {r0:.1} {r1:.1} {r2:.1}");
    // The same floors: rent a floor (and so a m²) higher.
    assert!(r1 * h1 as f32 > r0 * h0 as f32 && r2 * h2 as f32 > r1 * h1 as f32);
    assert!(w.buildings[b].room_per_home() < 3.0 * 0.6, "less room a home: crowding rises");
    // A save from before the field loads (split 0).
    let ron = w.to_ron().unwrap().replace("split: 2,", "").replace("rooftop: 0,", "");
    let back = World::from_ron(&ron).unwrap();
    assert_eq!(back.buildings[b].split, 0);
}

#[test]
fn landlords_split_full_blocks_while_cheap_homes_are_short_and_join_them_again_slowly() {
    let (mut w, homes) = dense_poor_street();
    w.economy.housing_demand_by_tier = [40.0, 0.0, 0.0];
    w.estate.short_cheap_memo = None;
    assert!(w.short_of_cheap_homes());
    let before: u32 = homes.iter().map(|b| w.buildings[*b].homes as u32).sum();
    for d in 0..60 {
        w.clock = crate::clock::SimClock::starting_at(30 + d, 1, 0);
        w.estate.short_cheap_memo = None;
        w.daily_split();
        // Keep the street full and counted, the shortage on.
        for &b in &homes {
            let hpf = w.buildings[b].homes as f32;
            let _ = hpf;
            fill(&mut w, b, 1.0, 3);
        }
        w.daily_density();
    }
    let split = homes.iter().filter(|b| w.buildings[**b].split > 0).count();
    let after: u32 = homes.iter().map(|b| w.buildings[*b].homes as u32).sum();
    assert!(split >= 2, "some landlords split their flats over 60 days ({split})");
    assert!(after > before, "more homes on the same floors: {before} -> {after}");
    assert!(w.estate.stats.splits_total as usize >= split);
    assert!(homes.iter().all(|b| w.buildings[*b].tier == Tier::Low), "still cheap");
    // Rooftop storeys on some (the street is dense, full and stays cheap).
    let roofs: u32 = homes.iter().map(|b| w.buildings[*b].rooftop as u32).sum();
    assert_eq!(roofs, w.estate.stats.rooftops_total);
    // The shortage over, with room to spare: joined back, slowly, nobody put out.
    w.economy.housing_demand_by_tier = [0.0; 3];
    for &b in &homes {
        fill(&mut w, b, 0.3, 3);
    }
    w.daily_density();
    let mut joined = 0;
    for d in 60..400 {
        w.clock = crate::clock::SimClock::starting_at(30 + d, 1, 0);
        w.estate.short_cheap_memo = None;
        let before = w.estate.stats.unsplits_total;
        w.daily_split();
        joined += w.estate.stats.unsplits_total - before;
    }
    assert!(joined >= 1, "joined back in time");
    assert!(homes.iter().all(|b| w.buildings[*b].households.len() <= w.buildings[*b].homes as usize), "nobody put out");
}

#[test]
fn the_walled_quarters_cheap_blocks_stack_up_instead_of_being_cleared() {
    use crate::districts::Look;
    let (mut w, homes) = street(3);
    for &b in &homes {
        w.buildings[b].look = Some(Look::Kowloon);
        fill(&mut w, b, 1.0, 5);
    }
    land(&mut w, 0.9);
    w.daily_density();
    let lot = w.buildings[homes[0]].lot;
    assert!(w.lot_block(lot).unwrap().dense(), "{:?}", w.lot_block(lot));
    let floors0: u32 = homes.iter().map(|b| w.buildings[*b].floors as u32).sum();
    for d in 0..80 {
        w.clock = crate::clock::SimClock::starting_at(30 + d, 1, 0);
        w.estate.short_cheap_memo = None;
        w.daily_split();
        for &b in &homes {
            fill(&mut w, b, 1.0, 5);
        }
        w.daily_density();
    }
    let floors1: u32 = homes.iter().map(|b| w.buildings[*b].floors as u32).sum();
    assert!(w.estate.stats.stacks_grown_total >= 1 && floors1 > floors0, "stacked up: {floors0} -> {floors1} floors");
    assert!(homes.iter().all(|b| w.buildings[*b].tier == Tier::Low), "never torn down for a dearer tier");
    assert!(homes.iter().all(|b| w.redev_case(*b).is_none_or(|c| c.tier == Tier::Low)));
}

#[test]
fn households_round_a_site_are_counted_and_most_must_agree_to_sell() {
    let (mut w, homes) = street(6);
    for &b in &homes {
        fill(&mut w, b, 1.0, 3);
    }
    let p = w.lots[w.buildings[homes[3]].lot].center;
    let grid = w.households_by_cell(crate::towers::TOWER_MOVERS_M);
    let near = World::households_near(&grid, p, crate::towers::TOWER_MOVERS_M);
    assert!(near >= 18, "at least the block's own 18 households: {near}");
    // Consent: an empty site always; a forced order always; a full one
    // is refused on some days, and on some of those built round (holdout).
    let plots: Vec<LotId> = homes[2..6].iter().map(|b| w.buildings[*b].lot).collect();
    assert_eq!(w.site_consent(&plots, true).map(|(p, h)| (p.len(), h)), Some((plots.len(), None)));
    let (mut refused, mut held) = (0, 0);
    for d in 0..200 {
        w.clock = crate::clock::SimClock::starting_at(30 + d, 1, 0);
        match w.site_consent(&plots, false) {
            None => refused += 1,
            Some((rest, Some(h))) => {
                held += 1;
                assert_eq!(rest.len(), plots.len() - 1);
                assert!(!rest.contains(&w.buildings[h].lot));
            }
            Some((rest, None)) => assert_eq!(rest.len(), plots.len()),
        }
    }
    assert!(refused > 20, "full blocks often refuse: {refused}/200");
    assert!(held < refused, "a holdout is rarer than a refusal: {held} vs {refused}");
    let empty = street(6);
    assert!(empty.0.site_consent(&empty.1[2..6].iter().map(|b| empty.0.buildings[*b].lot).collect::<Vec<_>>(), false).is_some_and(|(_, h)| h.is_none()));
}

#[test]
fn a_holdout_sells_in_the_end_at_a_premium() {
    let (mut w, homes) = street(6);
    for &b in &homes {
        fill(&mut w, b, 1.0, 3);
    }
    let (hold, tower) = (homes[2], homes[3]);
    w.buildings[tower].floors = 60;
    w.start_holdout(hold, tower);
    let h = w.estate.holdouts[&hold];
    assert!(h.sell_day >= h.day + crate::towers::HOLDOUT_MIN_DAYS);
    assert!(w.skyline.news.iter().any(|n| n.headline.contains("Holdout")), "a news item");
    assert!(w.redev_case(hold).is_none(), "the land market leaves it to its tower");
    assert!(w.reface_by_towers() == 0 || !w.buildings[hold].prime_site, "it keeps its look");
    // Not before its day.
    w.settle_holdouts();
    assert!(w.estate.holdouts.contains_key(&hold));
    w.clock = crate::clock::SimClock::starting_at(h.sell_day, 1, 0);
    w.settle_holdouts();
    assert!(!w.estate.holdouts.contains_key(&hold));
    assert_eq!(w.estate.stats.holdouts_sold_total, 1);
    assert!(w.skyline.news.iter().any(|n| n.headline.contains("the money won")));
    let lot = w.buildings[hold].lot;
    assert_eq!(w.estate.reserved.get(&lot), Some(&tower), "its plot goes to the tower");
    // A save keeps a holdout.
    w.start_holdout(homes[4], tower);
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert_eq!(back.estate.holdouts, w.estate.holdouts);
}

#[test]
fn air_rights_districts_make_a_supertall_buy_the_air_over_its_neighbours() {
    let (mut w, homes) = street(3);
    let lots: Vec<LotId> = homes.iter().map(|b| w.buildings[*b].lot).collect();
    let site = vec![lots[4]];
    let air = w.air_rights_for(&site).expect("all for sale");
    assert!(!air.is_empty() && !air.contains(&lots[4]), "{air:?}");
    // One neighbour not for sale (a firm growing into a plot next door):
    // no supertall there.
    let n = w.lots[air[0]].building.unwrap();
    w.buildings[n].plot.pending_lots.push(lots[0]);
    assert!(w.air_rights_for(&site).is_none());
    // The district policy: off by default, set by the toggle, saved.
    assert!(!w.air_rights_at(lots[4]));
    let d = w.create_district(Some("Midtown".into())).unwrap();
    let p = w.lots[lots[4]].center;
    w.paint_district_circle(p, 60.0, d).unwrap();
    assert!(!w.air_rights_at(lots[4]), "off by default");
    w.set_district_air_rights(d, true).unwrap();
    assert!(w.air_rights_at(lots[4]));
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert!(back.air_rights_at(lots[4]), "saved");
}

/// [r25-dense] A full block of homes refitted a tier up keeps its homes:
/// a Low floor of 3 becomes a Mid floor of 3 (split once); a Mid block is
/// not refitted to High (one flat a floor). r25-tall's lost homes and
/// dearer rents were mostly such refits.
#[test]
fn a_refit_up_keeps_the_homes() {
    let (mut w, homes) = street(6);
    let b = &mut w.buildings[homes[0]];
    let mut split_for = |tier: Tier, floors: u8, split: u8, to: Tier| {
        (b.tier, b.floors, b.split) = (tier, floors, split);
        b.recompute_capacity();
        let (had, got) = (b.homes, b.refit_split(to));
        if let Some(s) = got {
            let mut n = b.clone();
            (n.tier, n.split) = (to, s);
            n.recompute_capacity();
            assert!(n.homes >= had, "{tier:?} {floors} floors split {split} to {to:?}: {had} homes, then {}", n.homes);
        }
        got
    };
    assert_eq!(split_for(Tier::Low, 3, 0, Tier::Mid), Some(1));
    assert_eq!(split_for(Tier::Low, 3, 1, Tier::Mid), Some(2));
    assert_eq!(split_for(Tier::Low, 3, 2, Tier::Mid), None, "six a floor: no Mid split holds them");
    assert_eq!(split_for(Tier::Mid, 3, 0, Tier::High), None);
    assert_eq!(split_for(Tier::Mid, 3, 0, Tier::Mid), Some(0));
    // [r39-hunt] (BH-7) One storey of cheap homes is six of them.
    assert_eq!(split_for(Tier::Low, 1, 0, Tier::Mid), None, "six homes on one floor");
}

/// [r25-dense fix pass] A quarter of dear residential blocks either side
/// of an avenue, `floors` high, `share` of their homes taken (stand-in
/// households of three), all owned by one landlord; a tower developer
/// with money. For driving `start_tower` itself.
fn dear_quarter(floors: u8, share: f32) -> (World, Vec<BuildingId>, OwnerId) {
    let mut w = town();
    w.add_road(&[Vec2::new(-760.0, 0.0), Vec2::new(760.0, 0.0)], 2, 2);
    w.add_zone(rect(-700.0, 10.0, 1400.0, 90.0), LandUse::Residential);
    w.add_zone(rect(-700.0, -100.0, 1400.0, 90.0), LandUse::Residential);
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Residential && l.car_access()).map(|(id, _)| id).collect();
    let mut all = Vec::new();
    for l in lots {
        all.extend(built(&mut w, l));
    }
    let o = w.new_owner("Harbour Lettings".into(), OwnerKind::Developer);
    for &b in &all {
        let x = &mut w.buildings[b];
        x.floors = floors;
        x.tier = Tier::Mid;
        x.built_tick = 0;
        x.recompute_capacity();
        w.give_to(b, o, 0.0);
        fill(&mut w, b, share, 3);
    }
    land(&mut w, 0.9);
    w.clock = crate::clock::SimClock::starting_at(30, 1, 0);
    w.skyline.always = true;
    w.skyline.last_start_day = Some(30);
    w.daily_towers();
    for d in &mut w.skyline.developers {
        d.capital = 5e9;
    }
    (w, all, o)
}

/// [r25-dense fix pass] The whole path (answer 6): `start_tower` meets a
/// block that will not sell, rises round it, and the holdout sells to it
/// days later at twice the asking price, paid through the ledger (the
/// asking from the sale, the premium from the tower's developer).
#[test]
fn a_tower_rises_round_a_holdout_which_sells_in_the_end_at_twice_its_price() {
    let (base, _, o) = dear_quarter(10, 0.35);
    let mut found = None;
    for k in 0..300u64 {
        let mut w = base.clone();
        w.clock = crate::clock::SimClock::starting_at(30 + k, 1, 0);
        if let Ok(bid) = w.start_tower(TowerOrder { height: Some(200.0), near: None, force: false, design: None }) {
            if let Some((h, x)) = w.estate.holdouts.iter().map(|(h, x)| (*h, *x)).next() {
                assert_eq!(x.tower, bid);
                found = Some((w, bid, h, x));
                break;
            }
        }
    }
    let (mut w, tower, hold, x) = found.expect("some day a block refuses and the tower rises round it");
    let lot = w.buildings[hold].lot;
    let site: Vec<LotId> = std::iter::once(w.buildings[tower].lot).chain(w.buildings[tower].plot.extra_lots.iter().copied()).chain(w.buildings[tower].plot.pending_lots.iter().copied()).collect();
    assert!(!site.contains(&lot) && !w.estate.reserved.contains_key(&lot), "the holdout is not part of the site");
    assert!(w.buildings[hold].operating() && w.buildings[hold].demolition.is_none());
    assert!(w.skyline.news.iter().any(|n| n.headline.starts_with("Holdout")), "a news item");
    assert!(x.sell_day >= x.day + crate::towers::HOLDOUT_MIN_DAYS);
    // Its day comes: it sells at twice the asking price.
    w.clock = crate::clock::SimClock::starting_at(x.sell_day, 1, 0);
    let asking = w.sale_price(hold);
    let (earned0, bal0) = (w.estate.owners[o].earned, w.economy.bank.balance(w.owner_account(o)));
    let dev0 = w.economy.bank.balance(w.tower_account(tower));
    w.settle_holdouts();
    assert_eq!(w.estate.stats.holdouts_sold_total, 1);
    let earned = w.estate.owners[o].earned - earned0;
    let paid = w.economy.bank.balance(w.owner_account(o)) - bal0;
    assert!((earned - 2.0 * asking).abs() < asking * 0.01 + 1.0, "earned {earned:.0} for an asking price of {asking:.0}");
    assert!((paid - 2.0 * asking).abs() < asking * 0.01 + 1.0, "paid {paid:.0} for an asking price of {asking:.0}");
    assert!((w.estate.stats.holdout_premiums_paid - asking).abs() < asking * 0.01 + 1.0);
    let dev = dev0 - w.economy.bank.balance(w.tower_account(tower));
    assert!((dev - asking).abs() < asking * 0.01 + 1.0, "the premium came from the tower's developer: {dev:.0}");
    assert_eq!(w.estate.reserved.get(&lot), Some(&tower), "its plot goes to the tower");
    assert!(w.buildings[tower].plot.pending_lots.contains(&lot));
    assert!(w.skyline.news.iter().any(|n| n.headline.contains("the money won")));
    // Its households' notice runs; then it comes down and its plot joins
    // the tower's.
    for _ in 0..crate::citizens::EVICTION_NOTICE_DAYS + 1 {
        w.clock.tick += 1440;
        w.redevelopment_pressure();
    }
    assert!(w.buildings.get(hold).is_none_or(|b| b.demolition.is_some()), "the holdout comes down at last");
}

/// [r25-dense fix pass] Air rights through `start_tower` (answer 7): in an
/// air-rights district a supertall pays each neighbour's owner
/// `AIR_RIGHTS_SHARE` of its building's price (not out of town); with the
/// policy off nothing is paid. The same city, the same tower, both ways.
#[test]
fn a_supertall_pays_its_neighbours_for_their_air_rights_only_where_the_district_asks() {
    let (base, all, o) = dear_quarter(10, 0.0);
    let d = {
        let mut w = base.clone();
        w.create_district(Some("Midtown".into())).unwrap()
    };
    let near = base.lots[base.buildings[all[all.len() / 2]].lot].center;
    let raise = |air: bool| {
        let mut w = base.clone();
        let id = w.create_district(Some("Midtown".into())).unwrap();
        assert_eq!(id, d);
        w.paint_district_circle(near, 900.0, id).unwrap();
        w.set_district_air_rights(id, air).unwrap();
        let earned0 = w.estate.owners[o].earned;
        let bid = w.start_tower(TowerOrder { height: Some(330.0), near: Some(near), force: true, design: None }).expect("a supertall");
        let earned = w.estate.owners[o].earned - earned0;
        (w, bid, earned)
    };
    let (off, toff, earned_off) = raise(false);
    let (on, ton, earned_on) = raise(true);
    assert_eq!(off.estate.stats.air_rights_plots_total, 0);
    assert_eq!(off.estate.stats.air_rights_paid, 0.0);
    assert!(!off.skyline.news.iter().any(|n| n.headline.contains("air rights")));
    assert_eq!(off.buildings[toff].lot, on.buildings[ton].lot, "the same site both ways");
    let n = on.estate.stats.air_rights_plots_total;
    let paid = on.estate.stats.air_rights_paid;
    assert!(n > 0 && paid > 0.0, "{n} plots, {paid:.0}");
    assert!(on.skyline.news.iter().any(|x| x.headline.contains("air rights")), "a news item");
    // The neighbours' owner got exactly the air rights on top of the sale.
    assert!(((earned_on - earned_off) - paid).abs() < paid * 0.01 + 1.0, "{earned_on:.0} - {earned_off:.0} vs {paid:.0}");
}
