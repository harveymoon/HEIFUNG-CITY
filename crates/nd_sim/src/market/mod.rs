//! Resources, businesses and the market.
//!
//! Every non-residential building hosts a business with a recipe: inputs it
//! buys, outputs it makes, at a rate that scales with how many of its jobs
//! are filled. Stock, money and prices live on the business. The market is
//! just the set of businesses: a buyer asks for the cheapest seller of a
//! resource including haulage, strikes a deal, and a truck carries it. An
//! outer market imports and exports at worse prices so chains never deadlock.

use crate::buildings::BuildingId;
use crate::zoning::LandUse;
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use crate::clock::Hours;

mod business;
mod business_kind;
mod resource;

pub use business::*;
pub use business_kind::*;
pub use resource::*;

/// Throughput of one filled job per hour, in recipe units.
pub const JOB_RATE: f32 = 0.3;
/// Trucks allowed on the road at once; beyond this deliveries are instant.
pub const MAX_TRUCKS: usize = 60;
/// [r15-freight] Residents per lorry the roads take in a town past
/// `MAX_TRUCKS * TRUCK_PEOPLE` people (`World::truck_cap`).
pub const TRUCK_PEOPLE: usize = 150;

/// Import and export with the world outside the city. Imports cost more than
/// local goods, exports pay less, so a local supply chain is worth building.
pub const IMPORT_MARKUP: f32 = 1.7;
/// [r15-money] What a maker's goods (any business of an industry sub-zone)
/// sell for in town over a shop's reading of the same stock, and the most
/// over the base price they may fetch (under `IMPORT_MARKUP`).
pub const MAKER_PRICE: f32 = 1.3;
pub const MAKER_PRICE_CAP: f32 = 1.6;
pub const EXPORT_DISCOUNT: f32 = 0.45;
/// Haulage cost per unit per metre, added to a seller's price when comparing.
pub const HAULAGE: f32 = 0.0012;

/// Best local seller of `r` for a buyer at `at`: cheapest delivered price.
pub fn best_seller<'a>(sellers: impl Iterator<Item = (BuildingId, &'a Business, u16, Vec2)>, r: Resource, at: Vec2, amount: f32) -> Option<(BuildingId, f32)> {
    let mut best: Option<(BuildingId, f32)> = None;
    for (id, b, jobs, pos) in sellers {
        if b.closed || !b.sells(r) || b.stock_of(r) < amount * 0.5 {
            continue;
        }
        let price = b.sell_price(r, jobs) + HAULAGE * pos.distance(at) * r.base_price();
        if best.map_or(true, |(_, p)| price < p) {
            best = Some((id, price));
        }
    }
    best
}

/// Per-resource market statistics for the UI.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MarketStats {
    /// [lunch] Probes' "before" runs (`ND_LUNCH=0`): no breakfast before
    /// leaving and no lunch breaks. Not saved.
    #[serde(skip)]
    pub lunch_off: bool,
    /// [r19-feat2] Probes' "before" runs (`ND_LUNCH_WALK=0`): lunch bought
    /// in place, nobody walks out. Not saved.
    #[serde(skip)]
    pub lunch_walk_off: bool,
    /// [r19-feat2] Workers out on a lunch break and where they went
    /// (`World::lunch_breaks`); back to work from there.
    #[serde(default)]
    pub lunch_out: Vec<(crate::citizens::CitizenId, BuildingId)>,
    /// [r19-feat2] Who walked out to lunch today (once a day each);
    /// cleared at midnight.
    #[serde(default)]
    pub lunch_walked: std::collections::BTreeSet<crate::citizens::CitizenId>,
    pub avg_price: BTreeMap<Resource, f32>,
    pub stock: BTreeMap<Resource, f32>,
    pub deals_today: u32,
    pub imports_today: f32,
    pub exports_today: f32,
    pub businesses: u32,
    pub closed_total: u32,
    pub meals_sold_today: u32,
    pub hungry: u32,
    /// Groceries bought from outside today because local shelves ran short.
    #[serde(default)]
    pub grocery_imports_today: f32,
    /// Shoppers who found a shop shut or full today.
    #[serde(default)]
    pub turned_away_today: u32,
    /// [tenants] Empty units let to a new business, ever.
    #[serde(default)]
    pub tenants_let_total: u32,
    /// [tenants] Empty units taken by a business growing next door, ever.
    #[serde(default)]
    pub units_taken_total: u32,
    /// [r4-leisure-places] Visits to the places to eat and go out, by
    /// kind and hour, and what they paid out for films and acts.
    #[serde(default)]
    pub leisure: crate::leisure::LeisureStats,
    /// [r12-hunger] Where the town's groceries went today and yesterday.
    #[serde(default)]
    pub food: FoodStats,
}

impl MarketStats {
    /// Midnight: the day's counts start again (its record has read them,
    /// `World::open_day_record`).
    pub(crate) fn roll_day(&mut self) {
        self.deals_today = 0;
        self.imports_today = 0.0;
        self.exports_today = 0.0;
        self.meals_sold_today = 0;
        self.grocery_imports_today = 0.0;
        self.turned_away_today = 0;
        self.leisure.roll();
        self.food.roll();
        self.lunch_walked.clear();
    }
}

/// [r12-hunger] The grocers' day: made, sold to the town's households,
/// sold to passers-by, and the shoppers who left with nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FoodDay {
    /// Groceries the grocers made from their produce, flour, meat and milk.
    pub made: f32,
    /// Groceries bought by the town's own shoppers (into their pantries).
    pub bought: f32,
    /// Groceries sold off the shelf to passers-by (untracked walk-in trade).
    pub walk_in: f32,
    /// Groceries bought in from outside for bare shelves.
    pub imported: f32,
    /// Grocery trips that found the shelves bare.
    pub empty_shelves: u32,
    /// Grocery trips that found the shop shut (past its hours or closed
    /// down) or packed when they got there.
    pub shut: u32,
    pub packed: u32,
    /// Inbound bookings (every business, every resource) no load answered,
    /// written off (`world/inbound_audit.rs`).
    pub written_off: f32,
    /// Shops (any taking customers) that repaired their run-down building.
    pub shops_repaired: u32,
    /// [lunch] Lunch breaks that fed someone at work.
    pub lunches: u32,
    /// [lunch] Groceries bought for an empty pantry in the lunch hour.
    pub lunch_shopping: u32,
    /// [r19-feat2] Lunch breaks taken out at a bakery or cafe (walked there).
    pub lunch_walks: u32,
}

/// [r12-hunger] Today's [`FoodDay`] and yesterday's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FoodStats {
    pub today: FoodDay,
    pub yesterday: FoodDay,
}

impl FoodStats {
    /// Midnight: today becomes yesterday.
    pub fn roll(&mut self) {
        self.yesterday = std::mem::take(&mut self.today);
    }
}

#[cfg(test)]
mod tests;
