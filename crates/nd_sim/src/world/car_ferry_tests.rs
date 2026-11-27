//! [r18-ferries] The car ferry queues (most tests sit in `islands_tests.rs`, by its island fixture).

use super::*;

#[test]
fn car_ferry_counters_start_fresh_each_day() {
    // [RS3] daily_ports zeroes the car-ferry "today" counters.
    let mut w = World::new(WorldConfig { emergencies: false, ..WorldConfig::default() });
    let s = &mut w.ports.stats;
    s.cars_ferried_today = 5;
    s.resident_cars_ferried_today = 4;
    s.units_ferried_today = 1;
    s.car_queue_peak_today = 9;
    s.car_wait_min_today = 120;
    s.extra_sailings_today = 3;
    s.extra_sailing_cost_today = 120.0;
    s.changes_today = 2;
    w.daily_ports();
    let s = &w.ports.stats;
    assert_eq!((s.cars_ferried_today, s.resident_cars_ferried_today, s.units_ferried_today, s.car_queue_peak_today), (0, 0, 0, 0));
    assert_eq!((s.car_wait_min_today, s.extra_sailings_today, s.changes_today), (0, 0, 0));
    assert_eq!(s.extra_sailing_cost_today, 0.0);
}
