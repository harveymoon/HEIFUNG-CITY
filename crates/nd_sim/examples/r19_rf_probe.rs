//! [r19-rf] Probe for the citizen-follow leftovers RF5, RF6, RF8, RF9, RF11
//! on a save: per day population, treasury, shift attendance (hourly at
//! :30), homeless people, and a count for each bug:
//! - RF8 homeless workers on shift at 10:30 and how many are at work;
//! - RF9 trips that set off from a park to the same park (and any from==to);
//! - RF11 tourists due to leave still out (or in the hotel) from noon;
//! - RF5 rides begun with the bike at home, further than 60 m from home;
//! - RF6 bikes locked away from home over 12 h at noon (not at a station).
//! Not part of the game.
//!
//! `r19_rf_probe <save.ron> [days=2]`
use nd_minds::{HybridMind, MockBackend};
use nd_sim::bike_parking::BikeSpot;
use nd_sim::citizens::TravelMode;
use nd_sim::tourism::{Goal, TouristState};
use nd_sim::zoning::LandUse;
use nd_sim::{Activity, CitizenId, Purpose, World};
use std::collections::{BTreeMap, BTreeSet};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("save path");
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2);
    let text = std::fs::read(path).expect("read save");
    let mut w = World::from_save_bytes(&text).expect("load");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    println!("loaded: day {} {} pop {} treasury {:.0}", w.clock.day(), w.clock.format_hhmm(), w.citizens.len(), w.economy.treasury);
    let t0 = std::time::Instant::now();
    for _ in 0..days {
        let day = w.clock.day();
        let (mut due, mut inn) = (0usize, 0usize);
        let (mut hl_due, mut hl_in) = (0usize, 0usize);
        let mut tourists_late = 0usize;
        let mut tourists_late_peak = 0usize;
        let mut from_home = 0usize;
        let mut rides = 0usize;
        let mut stranded_noon = 0usize;
        let mut homeless_sum = 0usize;
        let mut samples = 0usize;
        loop {
            // RF5: bike owners not riding before the tick: bike at home
            // while they are away from home, and where they stand.
            let before: BTreeMap<CitizenId, (bool, glam::Vec2)> = w
                .citizens
                .iter()
                .filter(|(_, c)| c.owns_bike && !(c.mode == TravelMode::Bike && c.activity.is_traveling()))
                .map(|(id, c)| (id, (w.vehicles.bikes.bikes.get(&id).is_none() && c.home.is_some() && !(c.inside == c.home || matches!(c.activity, Activity::AtHome)), c.pos)))
                .collect();
            w.tick(&mut minds);
            for (id, (home_bike, pos)) in &before {
                let Some(c) = w.citizens.get(*id) else { continue };
                if c.mode == TravelMode::Bike && c.activity.is_traveling() {
                    rides += 1;
                    let door = c.home.and_then(|h| w.building_entrance(h));
                    if *home_bike && door.is_some_and(|d| d.distance(*pos) > 60.0) {
                        from_home += 1;
                    }
                }
            }
            let hour = w.clock.hour();
            if w.clock.minute_of_day() % 60 == 30 {
                let (d, i) = attendance(&w);
                due += d;
                inn += i;
                samples += 1;
                homeless_sum += w.citizens.values().filter(|c| c.home.is_none()).count();
                if hour == 10 {
                    let (d, i) = homeless_at_work(&w);
                    hl_due += d;
                    hl_in += i;
                }
                if hour >= 12 {
                    let today = w.clock.day();
                    let n = w
                        .tourism
                        .tourists
                        .values()
                        .filter(|t| t.commuter.is_none() && today >= t.leave_day)
                        .filter(|t| match &t.state {
                            TouristState::Sightseeing { .. } | TouristState::Inside { .. } | TouristState::InHotel => true,
                            TouristState::Walking { goal, .. } | TouristState::Riding { goal, .. } => !matches!(goal, Goal::Depart | Goal::Hotel),
                            _ => false,
                        })
                        .count();
                    tourists_late += n;
                    tourists_late_peak = tourists_late_peak.max(n);
                }
                if hour == 12 {
                    let bp = &w.vehicles.bikes;
                    stranded_noon = bp
                        .bikes
                        .iter()
                        .filter(|(_, b)| b.at != BikeSpot::Along && w.clock.tick.saturating_sub(b.since) > 12 * 60)
                        .filter(|(_, b)| !matches!(b.at, BikeSpot::Rack(k) if bp.racks.get(&k).is_some_and(|r| r.kind.transit())))
                        .count();
                }
            }
            if w.clock.minute_of_day() == 1439 {
                break;
            }
        }
        // RF9: today's trips from a place to itself.
        let start = day * 1440;
        let (mut same_park, mut same_any, mut park_trips) = (0usize, 0usize, 0usize);
        for (id, _) in w.citizens.iter() {
            for t in w.travel.trips(id).filter(|t| t.depart >= start && t.depart < start + 1440) {
                let park = matches!(t.purpose, Purpose::Visit(LandUse::Park) | Purpose::Sit);
                park_trips += park as usize;
                if t.from.is_some() && t.from == t.to {
                    same_any += 1;
                    same_park += park as usize;
                }
            }
        }
        let bp = &w.vehicles.bikes;
        println!(
            "day {} pop {} treasury {:.0} | attendance {:.1}% | homeless mean {:.0} | RF8 homeless workers on shift 10:30 {hl_due}, at work {hl_in} | RF9 park trips {park_trips}, same park {same_park}, from==to any {same_any} | RF11 tourists due still out from noon (hourly sum {tourists_late}, peak {tourists_late_peak}) | RF5 rides begun {rides}, with the bike at home >60 m {from_home} | RF6 bikes away >12 h at noon (not at a station) {stranded_noon}; today fetched {} left {} walked_no_bike {} no_bike_home {} | hunger now {} [{:.0}s]",
            w.clock.day(),
            w.citizens.len(),
            w.economy.treasury,
            pct(inn, due),
            homeless_sum as f32 / samples.max(1) as f32,
            bp.today.fetched,
            bp.today.left,
            bp.today.walked_no_bike,
            bp.today.no_bike_home,
            w.citizens.values().filter(|c| c.satiety < 0.25).count(),
            t0.elapsed().as_secs_f32()
        );
    }
}

fn pct(a: usize, b: usize) -> f32 {
    a as f32 * 100.0 / b.max(1) as f32
}

/// Who is due at work now and who is there.
fn attendance(w: &World) -> (usize, usize) {
    let hour = w.clock.hour() as u8;
    let driving: BTreeSet<_> = w.economy.crews.drivers.values().copied().collect();
    let (mut due, mut inn) = (0, 0);
    for (id, c) in w.citizens.iter() {
        let Some(wk) = c.work else { continue };
        let Some(b) = w.buildings.get(wk) else { continue };
        if b.business.as_ref().is_some_and(|z| z.closed) || !b.shift_of(c.seed, c.role).contains(hour) {
            continue;
        }
        due += 1;
        if c.inside == Some(wk) || matches!(c.activity, Activity::Working) || driving.contains(&id) {
            inn += 1;
        }
    }
    (due, inn)
}

/// RF8: homeless people on shift now, and those at work.
fn homeless_at_work(w: &World) -> (usize, usize) {
    let hour = w.clock.hour() as u8;
    let (mut due, mut inn) = (0, 0);
    for c in w.citizens.values().filter(|c| c.home.is_none()) {
        let Some(wk) = c.work else { continue };
        let Some(b) = w.buildings.get(wk) else { continue };
        if b.business.as_ref().is_some_and(|z| z.closed) || !b.shift_of(c.seed, c.role).contains(hour) {
            continue;
        }
        due += 1;
        if c.inside == Some(wk) || matches!(c.activity, Activity::Working) {
            inn += 1;
        }
    }
    (due, inn)
}
