//! [bike-parking] A day on a save with bike parking on, or off
//! (`ND_BIKE_PARKING=0`: every bike to hand wherever its owner is, as
//! before): trips by mode, transit riders, bikes parked, cyclists who
//! found no rack, bike and ride, population, treasury, sim time.
//!
//! cargo run --profile fast -p nd_sim --example bike_parking_probe -- save.ron [hours] [out.ron]
//! (`out.ron`: the city at the end, for screenshots)

use nd_sim::citizens::TripMode;
use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let off = std::env::var("ND_BIKE_PARKING").is_ok_and(|v| v == "0");
    let mut w = World::read_save(&src).expect("load");
    w.vehicles.bikes.disabled = off;
    w.economy.market.lunch_off = std::env::var("ND_LUNCH").is_ok_and(|v| v == "0");
    let mut minds = nd_minds::RuleBasedMind::default();
    // PERTURB=k: the first k ticks with the idle mind (as `r19_soak_probe`),
    // to tell a run's fate from small nudges.
    let perturb: u64 = std::env::var("PERTURB").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    for _ in 0..perturb {
        w.tick(&mut nd_sim::mind::IdleMind);
        w.drain_events();
    }
    let mut books: std::collections::BTreeMap<String, f64> = std::collections::BTreeMap::new();
    // Incidents by kind, out-of-town calls and their fees, summed by day.
    let (mut incidents, mut ext_calls, mut ext_fees) = ([0u32; 3], 0u32, 0f64);
    // Hungry people (satiety under 0.35), summed at each hour, and food trips.
    let (mut hungry_hours, mut grocery_trips) = (0u64, 0u64);
    let (mut famished_hours, mut lunches) = (0u64, 0u64);
    // Wheels bought and sold (cars, bikes), moves out, and pains.
    let (mut cars_bought, mut cars_sold, mut bikes_bought, mut bikes_sold) = (0u32, 0u32, 0u32, 0u32);
    let (emig0, disp0) = (w.economy.emigrated_total, w.economy.displaced_total);
    let (coll0, crash0) = (w.peds.collisions_total, w.driving.crashes_total);
    let (pop0, cash0) = (w.citizens.len(), w.economy.treasury);
    println!("{src} (perturb {perturb}): day {} {:02}:00, people {pop0}, treasury {cash0:.0}, bike owners {}, bike parking {}", w.clock.day() + 1, w.clock.hour(), w.citizens.values().filter(|c| c.owns_bike).count(), if off { "OFF" } else { "on" });
    let mut total = [0u64; 16];
    let mut last = w.vehicles.stats.trips_today;
    let mut day = nd_sim::bike_parking::BikeDay::default();
    let end = w.clock.tick + hours * 60;
    let t0 = std::time::Instant::now();
    while w.clock.tick < end {
        if w.clock.minute_of_day() == 1439 {
            let st = &w.services.stats;
            for (k, kind) in nd_sim::services::IncidentKind::ALL.iter().enumerate() {
                incidents[k] += st.incidents_today[kind.index()];
            }
            ext_calls += st.out_of_town_calls_today;
            ext_fees += st.out_of_town_fees_today as f64;
            let d = w.vehicles.bikes.today;
            day.parked += d.parked;
            day.walked += d.walked;
            day.no_rack += d.no_rack;
            day.park_ride += d.park_ride;
            day.walked_no_bike += d.walked_no_bike;
            day.no_bike_home += d.no_bike_home;
            day.no_bike_station += d.no_bike_station;
            day.no_bike_town += d.no_bike_town;
        }
        w.tick(&mut minds);
        w.drain_events();
        // The day's books, as closed at midnight.
        if w.clock.minute_of_day() == 1 {
            for (f, x) in w.economy.ledger.yesterday_sorted() {
                *books.entry(f.label().to_string()).or_default() += x as f64;
            }
        }
        if w.clock.minute_of_day() % 60 == 0 {
            hungry_hours += w.citizens.values().filter(|c| c.satiety < 0.35).count() as u64;
            famished_hours += w.citizens.values().filter(|c| c.satiety < 0.25).count() as u64;
        }
        if w.clock.minute_of_day() == 1439 {
            let st = &w.vehicles.stats;
            cars_bought += st.bought_today;
            cars_sold += st.sold_today;
            bikes_bought += st.bikes_bought_today;
            bikes_sold += st.bikes_sold_today;
            grocery_trips += w.economy.market.food.today.bought as u64;
            lunches += w.economy.market.food.today.lunches as u64;
        }
        let now = w.vehicles.stats.trips_today;
        for i in 0..now.len().min(16) {
            total[i] += if now[i] >= last[i] { now[i] - last[i] } else { now[i] } as u64;
        }
        last = now;
    }
    let secs = t0.elapsed().as_secs_f64();
    let d = w.vehicles.bikes.today;
    day.parked += d.parked;
    day.walked += d.walked;
    day.no_rack += d.no_rack;
    day.park_ride += d.park_ride;
    day.walked_no_bike += d.walked_no_bike;
    day.no_bike_home += d.no_bike_home;
    day.no_bike_station += d.no_bike_station;
    day.no_bike_town += d.no_bike_town;
    println!("  walked a ride-length trip with the bike elsewhere: {} (bike at home {}, at a stop or station {}, elsewhere in town {})", day.walked_no_bike, day.no_bike_home, day.no_bike_station, day.no_bike_town);
    let all: u64 = TripMode::ALL.iter().map(|m| total[m.index()]).sum();
    let mut s = String::new();
    for m in TripMode::ALL {
        s += &format!(" {} {} ({:.1}%)", m.key(), total[m.index()], total[m.index()] as f64 * 100.0 / all.max(1) as f64);
    }
    let transit = total[TripMode::Bus.index()] + total[TripMode::Train.index()] + total[TripMode::Subway.index()] + total[TripMode::Cable.index()] + total[TripMode::Ferry.index()];
    println!("after {hours} h: trips {all}:{s}");
    println!("  bike trips {}  transit trips {transit}  bus front-rack rides total {}", total[TripMode::Bike.index()], w.transit.bike_rack_rides_total);
    println!("  bikes locked at racks {}  walked further (near racks full) {}  no rack (pole) {}  bike and ride {}", day.parked, day.walked, day.no_rack, day.park_ride);
    let bp = &w.vehicles.bikes;
    let (at_racks, poles) = bp.parked_counts();
    println!("  now: racks {} places {} at racks {at_racks} on poles {poles} along {}", bp.racks.len(), bp.racks.values().map(|r| r.capacity as u32).sum::<u32>(), bp.bikes.values().filter(|b| b.at == nd_sim::bike_parking::BikeSpot::Along).count());
    for (k, n, c, u) in bp.by_kind() {
        println!("    {:<16} racks {n:>5} places {c:>6} used {u:>5}", k.key());
    }
    println!("  incidents (fire, crime, medical) {incidents:?}; out-of-town calls {ext_calls}, fees {ext_fees:.0}; pedestrians hit {}, crashes {}; hungry people (hourly mean) {:.0}; groceries bought {grocery_trips}", w.peds.collisions_total - coll0, w.driving.crashes_total - crash0, hungry_hours as f64 / hours as f64);
    {
        use nd_sim::citizens::TripMode;
        let n = w.citizens.len().max(1) as f32;
        let pain = |m: TripMode| w.citizens.values().map(|c| c.commute.pain_of(m)).sum::<f32>() / n;
        let hungry2 = w.citizens.values().filter(|c| c.hungry_days >= 2).count();
        let money: f64 = w.households.values().map(|h| h.money as f64).sum();
        let no_food = w.households.values().filter(|h| h.groceries < 0.5).count();
        println!("  lunch: famished (hourly mean) {:.0}; lunch breaks {lunches}; lunch {}", famished_hours as f64 / hours as f64, if w.economy.market.lunch_off { "OFF" } else { "on" });
        println!("  wheels: cars bought {cars_bought} sold {cars_sold}, bikes bought {bikes_bought} sold {bikes_sold}; emigrated {}, displaced {}; hungry 2+ days {hungry2}; households with no groceries {no_food}, money {money:.0}; mean pain walk {:.3} bike {:.3} bus {:.3}", w.economy.emigrated_total - emig0, w.economy.displaced_total - disp0, pain(TripMode::Walk), pain(TripMode::Bike), pain(TripMode::Bus));
    }
    let mut b: Vec<(String, f64)> = books.into_iter().collect();
    b.sort_by(|x, y| y.1.abs().total_cmp(&x.1.abs()));
    println!("  books (closed days, sum): {}", b.iter().map(|(k, v)| format!("{k} {v:.0}")).collect::<Vec<_>>().join("; "));
    if let Some(out) = args.get(3) {
        let f = std::fs::File::create(out).expect("out file");
        w.write_ron(std::io::BufWriter::new(f)).expect("write");
        println!("  saved {out}");
    }
    println!("  people {} ({:+}), treasury {:.0} ({:+.0}), sim {:.1} s ({:.0} ms a sim hour)", w.citizens.len(), w.citizens.len() as i64 - pop0 as i64, w.economy.treasury, w.economy.treasury - cash0, secs, secs * 1000.0 / hours as f64);
}
