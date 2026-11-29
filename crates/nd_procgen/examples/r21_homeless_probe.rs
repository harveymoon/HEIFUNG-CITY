//! [r21-homeless] Where homeless households come from, hour by hour, on a
//! saved city. Each hour every household that was housed an hour ago and is
//! not now is put down to a cause (its building gone, a building site, not
//! operating, or still standing and open: an eviction or a move out), and
//! every new household that arrives homeless is counted (immigrants and
//! split households). Also logs free homes by tier, the median rent, the
//! jobless, waiting immigrants and housed-again households.
//!
//! `r21_homeless_probe <save.ron> <days> [out.csv]`. Not part of the game.
use nd_minds::{HybridMind, MockBackend};
use nd_sim::zoning::LandUse;
use nd_sim::World;
use std::collections::HashMap;
use std::io::Write;

type Homes = HashMap<nd_sim::HouseholdId, Option<nd_sim::BuildingId>>;

fn homes(w: &World) -> Homes {
    w.households.iter().filter(|(_, h)| !h.members.is_empty()).map(|(id, h)| (id, h.home)).collect()
}

/// Cheap homes on dear land waiting to be redeveloped (the counter past
/// `REDEVELOP_DAYS`), and whether the housing crisis holds them back.
fn pent(w: &World) {
    let (mut n, mut hh) = (0, 0);
    for b in w.buildings.values() {
        if b.land_use == LandUse::Residential && b.construction.is_none() && b.high_land_days >= nd_sim::world::REDEVELOP_DAYS {
            n += 1;
            hh += b.households.len();
        }
    }
    println!("  pent-up redevelopment: {n} buildings, {hh} households; crisis {} homeless {} pop {} jobless {:.3}", w.cheap_homes_crisis(), w.homeless_people(), w.citizens.len(), w.economy.unemployment_share());
    let st = &w.society.homeless.stats;
    let under = w.households.values().filter(|h| h.notice.is_some()).count();
    let noticed_blocks = w.buildings.values().filter(|b| b.notice_until.is_some()).count();
    println!("  notice: {under} households under notice ({noticed_blocks} blocks); notices given {} in all; evicted to the street {} in all; treasury {:.0}", st.notices_total, st.evicted_total, w.economy.treasury);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let days: u64 = args[2].parse().expect("days");
    let mut out = args.get(3).map(|p| std::fs::File::create(p).expect("csv"));
    if let Some(f) = out.as_mut() {
        writeln!(f, "day,hour,pop,hh,homeless_people,homeless_hh,lost_gone,lost_site,lost_closed,lost_open,lost_open_people,arrived_homeless,arrived_homeless_people,arrived_housed,rehoused,homeless_left,free_l,free_m,free_h,median_rent,unemployed,waiting_imm,displaced_total,emigrated_total,priced_out_total,treasury").unwrap();
    }
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    pent(&w);
    let mut prev = homes(&w);
    let mut prev_bld: HashMap<nd_sim::BuildingId, (bool, bool)> = HashMap::new();
    let snap_bld = |w: &World| -> HashMap<nd_sim::BuildingId, (bool, bool)> { w.buildings.iter().map(|(id, b)| (id, (b.construction.is_some(), b.operating()))).collect() };
    prev_bld.extend(snap_bld(&w));
    let end = w.clock.tick + days * 1440;
    // Who lost an open home, by building, over the run.
    let mut open_losses: HashMap<nd_sim::BuildingId, u32> = HashMap::new();
    while w.clock.tick < end {
        w.tick(&mut minds);
        w.drain_events();
        if w.clock.tick % 60 != 0 {
            continue;
        }
        let now = homes(&w);
        let (mut gone, mut site, mut closed, mut open, mut open_people) = (0, 0, 0, 0, 0);
        let mut reasons: std::collections::BTreeMap<String, u32> = Default::default();
        let (mut arr_h, mut arr_hp, mut arr_ok, mut rehoused, mut left) = (0, 0, 0, 0, 0);
        for (id, home) in &now {
            let people = w.households[*id].members.len();
            match (prev.get(id), home) {
                (Some(Some(b)), None) => match w.buildings.get(*b) {
                    None => gone += 1,
                    Some(bb) if bb.construction.is_some() || bb.demolition.is_some() => {
                        site += 1;
                        let r = bb.demolition.as_ref().map(|d| format!("{:?}", d.reason)).unwrap_or_else(|| "site".into());
                        *reasons.entry(r).or_default() += people as u32;
                    }
                    Some(bb) if !bb.operating() => closed += 1,
                    Some(_) => {
                        open += 1;
                        open_people += people;
                        *open_losses.entry(*b).or_default() += 1;
                    }
                },
                (Some(None), Some(_)) => rehoused += 1,
                (None, None) => {
                    arr_h += 1;
                    arr_hp += people;
                }
                (None, Some(_)) => arr_ok += 1,
                _ => {}
            }
        }
        for (id, home) in &prev {
            if home.is_none() && !now.contains_key(id) {
                left += 1;
            }
        }
        let mut free = [0u32; 3];
        let mut rents = Vec::new();
        for b in w.buildings.values() {
            if b.land_use != LandUse::Residential || b.construction.is_some() || !b.operating() || b.annex.is_some() {
                continue;
            }
            free[b.tier.index()] += b.free_homes() as u32;
            rents.push(b.rent);
        }
        rents.sort_by(|a, b| a.total_cmp(b));
        let med = rents.get(rents.len() / 2).copied().unwrap_or(0.0);
        let homeless_hh = now.values().filter(|h| h.is_none()).count();
        let e = &w.economy;
        let line = format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.1},{},{},{},{},{},{:.0}",
            w.clock.day() + 1,
            w.clock.hour(),
            w.citizens.len(),
            now.len(),
            w.homeless_people(),
            homeless_hh,
            gone,
            site,
            closed,
            open,
            open_people,
            arr_h,
            arr_hp,
            arr_ok,
            rehoused,
            left,
            free[0],
            free[1],
            free[2],
            med,
            e.unemployed,
            e.waiting_immigrants,
            e.displaced_total,
            e.emigrated_total,
            e.priced_out_total,
            e.treasury
        );
        if gone + site + closed + open > 5 || arr_h > 5 || w.clock.hour() == 0 {
            println!("{line}");
        }
        if !reasons.is_empty() {
            println!("  sites by reason (people): {reasons:?}");
        }
        if w.clock.hour() == 0 {
            pent(&w);
        }
        if let Some(f) = out.as_mut() {
            writeln!(f, "{line}").unwrap();
        }
        prev = now;
        prev_bld = snap_bld(&w);
    }
    let _ = prev_bld;
    let mut top: Vec<_> = open_losses.into_iter().collect();
    top.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    for (b, n) in top.iter().take(15) {
        if let Some(bb) = w.buildings.get(*b) {
            println!("open-home losses {n:>4} at {:?} {} tier {:?} rent {:.1} homes {} free {}", b, bb.name, bb.tier, bb.rent, bb.homes, bb.free_homes());
        }
    }
}
