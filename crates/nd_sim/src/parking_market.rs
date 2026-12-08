//! [r18-parking] Parking as a market: where drivers could not park near
//! where they were going (the demand), what that opens (paid lots and
//! garages, priced by their ground), the car parks businesses and
//! landlords make on the plot behind them (with an alley when it has no
//! street), and the car-light districts where dense paths, transit and few
//! car parks make residents keep fewer cars.
//!
//! Pure data here; the World side is `world/parking_market.rs`.

use crate::buildings::BuildingId;
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Side of a demand cell, m.
pub const CELL: f32 = 150.0;
/// Side of a car-light cell, m (a neighbourhood).
pub const LIGHT_CELL: f32 = 300.0;
/// Share of today in the smoothed demand.
pub const SMOOTHING: f32 = 0.4;

/// A demand cell's key.
pub fn cell_of(p: Vec2) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32)
}

/// The centre of a demand cell.
pub fn cell_center(k: (i32, i32)) -> Vec2 {
    Vec2::new((k.0 as f32 + 0.5) * CELL, (k.1 as f32 + 0.5) * CELL)
}

/// A car-light cell's key.
pub fn light_cell_of(p: Vec2) -> (i32, i32) {
    ((p.x / LIGHT_CELL).floor() as i32, (p.y / LIGHT_CELL).floor() as i32)
}

/// The counts the market keeps, today and in total.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ParkingStats {
    /// Drivers today who could not park near where they went: squeezed in
    /// on the street, or parked further off than a lot's walk.
    pub missed_today: u32,
    pub missed_yesterday: u32,
    /// Cars parked today in spaces a building lets, and the fees.
    pub let_today: u32,
    pub let_yesterday: u32,
    pub let_fees_today: f32,
    pub let_fees_yesterday: f32,
    /// Parking businesses opened on the demand (surface lots and garages).
    pub lots_opened_total: u32,
    pub garages_opened_total: u32,
    /// Plots businesses and landlords bought for a car park of their own,
    /// and alleys cut to reach one.
    pub back_lots_total: u32,
    pub alleys_total: u32,
    /// Alleys not cut: the trial showed they would take other buildings.
    pub alleys_refused_total: u32,
    /// Of the back lots, plots whose low building was bought out for it.
    pub plots_bought_out_total: u32,
    /// Cars parked today (and yesterday) in a building's own car park on
    /// the plot behind.
    pub back_lot_parked_today: u32,
    pub back_lot_parked_yesterday: u32,
}

/// The parking market's state (kept in `Vehicles::market`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ParkingMarket {
    /// Today's misses per demand cell (where the drivers were going).
    pub today: BTreeMap<(i32, i32), f32>,
    /// Misses a day per cell, smoothed over the days.
    pub demand: BTreeMap<(i32, i32), f32>,
    /// Today's misses per building gone to (its own spaces full or none).
    pub missed_at_today: BTreeMap<BuildingId, f32>,
    /// The same smoothed: what drives a building to buy a back lot.
    pub missed_at: BTreeMap<BuildingId, f32>,
    /// A building's own car park (on a plot it bought), by the car park.
    pub serves: BTreeMap<BuildingId, BuildingId>,
    /// Alleys cut to reach a car park: the road gesture and the building
    /// that cut it.
    pub alleys: BTreeMap<u64, BuildingId>,
    pub stats: ParkingStats,
    /// Buildings an alley is being cut beside: the road works re-cut their
    /// plot and they stay (no eminent domain for their own alley).
    #[serde(skip)]
    pub keep_through_works: std::collections::BTreeSet<BuildingId>,
    /// How car-light each neighbourhood is (0 to 1), by `light_cell_of`;
    /// worked out again each day, and on first use after a load.
    #[serde(skip)]
    pub light: Option<(u64, BTreeMap<(i32, i32), f32>)>,
    /// [r19-fix4] (NR5) Where hunting drivers may turn in: every building
    /// that could open its gate (a parking business, or one with spaces it
    /// may let), by the lane its gate is on (building, distance along the
    /// lane, plot centre), in building order. Built again when the lanes
    /// change, a building comes or goes, or each game hour; whether a gate
    /// is open is asked when a driver passes (`World::hunters_spot_lots`).
    /// [r32-ids] Bound to its lane network (`NetBound`).
    #[serde(skip)]
    pub hunt_gates: crate::traffic::NetBound<Option<(HuntGateKey, std::collections::HashMap<crate::traffic::LaneId, Vec<(BuildingId, f32, Vec2)>>)>>,
}

/// [r19-fix4] (NR5) What the hunters' gate map was built for besides its
/// lane network: the number of buildings and the game hour.
pub type HuntGateKey = (usize, u64);

impl ParkingMarket {
    /// A driver going to `at` (building `to`, if any) could not park near
    /// it: `weight` 1 for a car left far off or squeezed in, less for a
    /// few rounds of the block.
    pub fn note_miss(&mut self, at: Vec2, to: Option<BuildingId>, weight: f32) {
        *self.today.entry(cell_of(at)).or_default() += weight;
        if let Some(b) = to {
            *self.missed_at_today.entry(b).or_default() += weight;
        }
        if weight >= 1.0 {
            self.stats.missed_today += 1;
        }
    }

    /// Midnight: today into the smoothed demand, the day's counts rolled.
    pub fn roll_day(&mut self) {
        roll(&mut self.demand, std::mem::take(&mut self.today));
        roll(&mut self.missed_at, std::mem::take(&mut self.missed_at_today));
        let s = &mut self.stats;
        s.missed_yesterday = std::mem::take(&mut s.missed_today);
        s.let_yesterday = std::mem::take(&mut s.let_today);
        s.let_fees_yesterday = std::mem::take(&mut s.let_fees_today);
        s.back_lot_parked_yesterday = std::mem::take(&mut s.back_lot_parked_today);
    }

    /// Smoothed misses a day at the demand cell of `p`.
    pub fn demand_at(&self, p: Vec2) -> f32 {
        self.demand.get(&cell_of(p)).copied().unwrap_or(0.0)
    }

    /// The cells with at least `min` misses a day, worst first (ties by key).
    pub fn hot_cells(&self, min: f32) -> Vec<((i32, i32), f32)> {
        let mut v: Vec<((i32, i32), f32)> = self.demand.iter().filter(|(_, d)| **d >= min).map(|(k, d)| (*k, *d)).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }

    /// The car park a building keeps for itself, if it has one.
    pub fn car_park_of(&self, b: BuildingId) -> Option<BuildingId> {
        self.serves.iter().find(|(_, o)| **o == b).map(|(p, _)| *p)
    }

    /// A car park kept by a building for its own people (not let to all).
    pub fn is_private(&self, car_park: BuildingId) -> bool {
        self.serves.contains_key(&car_park)
    }
}

/// `smoothed = smoothed * (1 - SMOOTHING) + today * SMOOTHING`, per key;
/// keys fading under 0.05 are dropped.
fn roll<K: Ord + Copy>(smoothed: &mut BTreeMap<K, f32>, today: BTreeMap<K, f32>) {
    for v in smoothed.values_mut() {
        *v *= 1.0 - SMOOTHING;
    }
    for (k, t) in today {
        *smoothed.entry(k).or_default() += t * SMOOTHING;
    }
    smoothed.retain(|_, v| *v >= 0.05);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn misses_smooth_into_demand_and_fade() {
        let mut m = ParkingMarket::default();
        for _ in 0..10 {
            m.note_miss(Vec2::new(10.0, 10.0), None, 1.0);
        }
        m.roll_day();
        assert!((m.demand_at(Vec2::new(20.0, 20.0)) - 4.0).abs() < 1e-4);
        assert_eq!(m.stats.missed_yesterday, 10);
        for _ in 0..12 {
            m.roll_day();
        }
        assert!(m.demand.is_empty(), "a cell with no more misses fades out");
    }
}
