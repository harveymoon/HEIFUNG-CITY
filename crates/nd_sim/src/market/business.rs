//! A business on its building: stock, money, prices and its day's books.

use super::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Business {
    pub kind: BusinessKind,
    pub stock: BTreeMap<Resource, f32>,
    pub money: f32,
    /// Revenue and spending today, for the inspector.
    pub revenue_today: f32,
    pub spend_today: f32,
    pub deals: u32,
    /// Days in a row the business could not pay its way.
    pub broke_days: u8,
    pub closed: bool,
    /// Deliveries on their way, so the business does not reorder.
    #[serde(default)]
    pub inbound: BTreeMap<Resource, f32>,
    /// Books closed since opening; the market reading
    /// (`Economy::business_cover`) skips the stocking-up first day.
    #[serde(default)]
    pub days_open: u16,
    /// A truck and bus lot: lorries parked here between jobs.
    #[serde(default)]
    pub fleet_trucks: u16,
    /// The lorries parked here, longest first: whose they are and since when.
    #[serde(default)]
    pub fleet_log: Vec<ParkedLorry>,
    /// The last [`Business::BOOK_DAYS`] days' books, oldest first: what it
    /// took and what it paid out each day (wages, inputs, extra tax), for
    /// the inspector's cash-flow sparkline. Written when the day closes.
    #[serde(default)]
    pub books: Vec<DayBook>,
    /// [economy] Why it opened, in words, when something in the city asked
    /// for it (a pressure, a dock the player built); `None` for businesses
    /// the market picked (`World::why_business` explains those).
    #[serde(default)]
    pub origin: Option<String>,
    /// [economy] Money given by visitors who loved the place (galleries).
    #[serde(default)]
    pub donations: f32,
    /// [economy] Doing well enough to want the plots next door: the land
    /// agent's hook for growth (a gallery into a museum), read by
    /// `World::wants_to_expand` (`world/estate.rs`).
    #[serde(default)]
    pub wants_expand: bool,
    /// [r34-builders] A contractor's crews on its books: its posts are
    /// these crews' (`builders::CREW_SIZE` each), taken on and let go with
    /// its order book (`World::contractors_review`). 0 until it is first
    /// reviewed (a yard just opened, or an older save: migration 18).
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub crews: u16,
    /// [r34-builders] Days in a row with crews idle, and with jobs and no
    /// crew to put on them.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub slack_days: u8,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub short_days: u8,
    /// [camera] The resident who owns it, when one put their money in (a
    /// taxi firm's founder). The inspector pins it among their places.
    #[serde(default)]
    pub owner: Option<crate::citizens::CitizenId>,
    /// [relocate] Where it stood before a buyout moved it, in words
    /// ("Kessler Tower, by Lucky Bodega, after road works").
    #[serde(default)]
    pub moved_from: Option<String>,
    /// [relocate] Its old staff, hired back when the new building opens.
    #[serde(default)]
    pub rehire: Vec<crate::citizens::CitizenId>,
    /// [ledger] The rent it paid for its unit at the last midnight, to the
    /// building's owner (`World::shop_rent`); 0 when it owns or the city
    /// runs the building. Per business, so a building of several tenants
    /// sums its tenants'.
    #[serde(default)]
    pub rent_day: f32,
    /// [companies] Its fleet livery colour (`crate::companies::FLEET_COLOURS`)
    /// when it runs vehicles and has no owner record to carry one.
    #[serde(default)]
    pub livery: Option<u8>,
    /// [stories] Hours past its usual close it stays open (a district's
    /// late licence, set daily).
    #[serde(default)]
    pub late_hours: u8,
}

/// One closed day of a business's books.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DayBook {
    pub revenue: f32,
    pub spend: f32,
}

/// A lorry parked at a truck and bus lot.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParkedLorry {
    /// The business it works for (null when unknown).
    pub home: BuildingId,
    pub since: u64,
    #[serde(default)]
    pub model: crate::vehicle::VehicleModel,
}

impl Business {
    pub const PARKING_KIND: BusinessKind = BusinessKind::Parking;

    pub fn new(kind: BusinessKind, jobs: u16) -> Self {
        Self {
            kind,
            stock: BTreeMap::new(),
            // [dirty-industry] Heavy plant that sells out of town opens
            // with an investor's money: its first loads only leave once two
            // days of output stand in the yard.
            money: (150.0 + jobs as f32 * 40.0) * kind.row().start_capital,
            revenue_today: 0.0,
            spend_today: 0.0,
            deals: 0,
            broke_days: 0,
            closed: false,
            inbound: BTreeMap::new(),
            days_open: 0,
            fleet_trucks: 0,
            fleet_log: Vec::new(),
            books: Vec::new(),
            origin: None,
            donations: 0.0,
            wants_expand: false,
            owner: None,
            moved_from: None,
            rehire: Vec::new(),
            late_hours: 0,
            rent_day: 0.0,
            livery: None,
            crews: 0,
            slack_days: 0,
            short_days: 0,
        }
    }

    /// [r37-econ] (audit item 63) Trading well, the one reading: over its
    /// last `window` closed days it took something, and at least `margin`
    /// times what it paid out, on each of those days (`each_day`) or over
    /// the window as a whole (one restocking day does not spoil a good
    /// week). False with fewer than `window` days on its books. Each caller
    /// keeps its own window and margin.
    pub fn trading(&self, window: usize, margin: f32, each_day: bool) -> bool {
        if window == 0 || self.books.len() < window {
            return false;
        }
        let last = &self.books[self.books.len() - window..];
        let well = |rev: f32, spend: f32| rev > 0.0 && rev >= spend * margin;
        if each_day {
            last.iter().all(|d| well(d.revenue, d.spend))
        } else {
            let (rev, spend) = last.iter().fold((0.0, 0.0), |(r, s), d| (r + d.revenue, s + d.spend));
            well(rev, spend)
        }
    }

    /// [economy] Days of the last `n` closed that took less than they paid out.
    pub fn losing_days(&self, n: usize) -> usize {
        self.books.iter().rev().take(n).filter(|d| d.revenue < d.spend).count()
    }

    /// Days of books kept: a month is enough to read a trend, and the list
    /// stays small in the save.
    pub const BOOK_DAYS: usize = 30;

    /// Close a day's books into the bounded history.
    pub fn close_books(&mut self, revenue: f32, spend: f32) {
        if self.books.len() >= Self::BOOK_DAYS {
            self.books.remove(0);
        }
        self.books.push(DayBook { revenue, spend });
    }

    pub fn inbound_of(&self, r: Resource) -> f32 {
        self.inbound.get(&r).copied().unwrap_or(0.0)
    }

    pub fn stock_of(&self, r: Resource) -> f32 {
        self.stock.get(&r).copied().unwrap_or(0.0)
    }

    pub fn add(&mut self, r: Resource, amount: f32) {
        *self.stock.entry(r).or_insert(0.0) += amount;
    }

    pub fn take(&mut self, r: Resource, amount: f32) -> f32 {
        let have = self.stock_of(r);
        let taken = amount.min(have);
        self.stock.insert(r, have - taken);
        taken
    }

    /// Units of each output the business can make per hour at `staffing` (0..1).
    pub fn hourly_capacity(&self, jobs: u16, staffing: f32) -> f32 {
        jobs as f32 * staffing * JOB_RATE
    }

    /// Target stock of an input: enough for `target_hours` at full staffing.
    pub fn target_input(&self, r: Resource, jobs: u16) -> f32 {
        let per_hour = self.kind.recipe().inputs.iter().find(|(x, _)| *x == r).map(|(_, a)| *a).unwrap_or(0.0);
        per_hour * jobs as f32 * JOB_RATE * self.kind.target_hours()
    }

    /// Selling price of an output: base, up when stock is scarce, down when it
    /// piles up.
    pub fn sell_price(&self, r: Resource, jobs: u16) -> f32 {
        // [r14-builders] A builders' merchant's trade stock, at its trade
        // price (dearer as its racks empty).
        if self.kind == BusinessKind::BuildersMerchant && !self.sells(r) {
            let target = crate::builders::MERCHANT_STOCK_PER_JOB * jobs.max(4) as f32;
            return crate::builders::trade_price(r.base_price(), self.stock_of(r) / target);
        }
        let per_hour = self.kind.recipe().outputs.iter().find(|(x, _)| *x == r).map(|(_, a)| *a).unwrap_or(1.0);
        let target = (per_hour * jobs as f32 * JOB_RATE * 24.0).max(1.0);
        let ratio = (self.stock_of(r) / target).clamp(0.0, 3.0);
        let k = 1.5 - 0.4 * ratio;
        let price = r.base_price() * k.clamp(0.6, 1.5);
        // [r15-money] Farms, mills, works and yards pay their staff the
        // whole wage now (it was 60% of it): what they make sells dearer in
        // town, kept under what an import costs.
        if self.kind.industry().is_some() {
            (price * MAKER_PRICE).min(r.base_price() * MAKER_PRICE_CAP)
        } else {
            price
        }
    }

    pub fn sells(&self, r: Resource) -> bool {
        self.kind.recipe().outputs.iter().any(|(x, _)| *x == r)
    }

    pub fn buys(&self, r: Resource) -> bool {
        self.kind.recipe().inputs.iter().any(|(x, _)| *x == r)
    }

    /// Run one hour of production, limited by inputs on hand.
    pub fn produce(&mut self, jobs: u16, staffing: f32) -> f32 {
        let recipe = self.kind.recipe();
        if recipe.outputs.is_empty() || jobs == 0 {
            return 0.0;
        }
        let cap = self.hourly_capacity(jobs, staffing);
        // Scale by the scarcest input, and by the room left for the output:
        // with full shelves the business stops working its inputs instead of
        // burning stock it bought into output that has nowhere to go.
        let mut scale = 1.0f32;
        for (r, per) in recipe.inputs {
            let need = per * cap;
            // [r18-hunger] A side line (drinks at a grocer) never holds the
            // rest of the work up.
            if need > 0.0 && !self.kind.side_input(*r) {
                scale = scale.min(self.stock_of(*r) / need);
            }
        }
        for (r, per) in recipe.outputs {
            let make = per * cap;
            if make > 0.0 {
                let cap_stock = per * jobs as f32 * JOB_RATE * 96.0;
                scale = scale.min((cap_stock - self.stock_of(*r)).max(0.0) / make);
            }
        }
        let scale = scale.clamp(0.0, 1.0);
        if scale <= 0.0 {
            return 0.0;
        }
        for (r, per) in recipe.inputs {
            self.take(*r, per * cap * scale);
        }
        let mut made = 0.0;
        for (r, per) in recipe.outputs {
            // Outputs cap at a few days of production so stock does not grow forever.
            let cap_stock = per * jobs as f32 * JOB_RATE * 96.0;
            let amount = (per * cap * scale).min((cap_stock - self.stock_of(*r)).max(0.0));
            self.add(*r, amount);
            made += amount;
        }
        made
    }
}

fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

#[cfg(test)]
mod trading_tests {
    use super::*;

    /// [r37-econ] (audit item 63) The one "trading well" reading: each day
    /// or over the window, a margin, and too few days is not trading.
    #[test]
    fn trading_reads_the_books_one_way() {
        let mut z = Business::new(BusinessKind::Grocery, 2);
        let day = |revenue: f32, spend: f32| DayBook { revenue, spend };
        z.books = vec![day(120.0, 100.0), day(80.0, 100.0), day(130.0, 100.0)];
        assert!(!z.trading(3, 1.0, true), "one restocking day spoils each-day");
        assert!(z.trading(3, 1.0, false), "the week as a whole pays");
        assert!(!z.trading(3, 1.2, false), "but not by a fifth");
        assert!(!z.trading(4, 1.0, false), "too few days on its books");
        assert!(z.trading(1, 1.3, true), "the last day alone");
        z.books = vec![day(0.0, 0.0); 3];
        assert!(!z.trading(3, 1.0, false) && !z.trading(3, 1.0, true), "no takings is not trading");
    }
}
