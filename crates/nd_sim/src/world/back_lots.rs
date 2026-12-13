//! [r23-backlots] Neighbours grow onto the landlocked plots behind them
//! (Harvey 2026-11-30: "Nearby businesses should be able to use that land
//! anyway if they are next to it and they buy it to expand their
//! business"). A plot with no street or path at any edge cannot be built
//! on alone; until now only open-ground trades, industry rebuilding over
//! it and r18's car parks ever took one, so most stayed meadows.
//!
//! Once a night a few such plots (hash picks) are offered to the
//! buildings whose plots touch them, whatever they are zoned (works stay
//! off homes' plots). A business open a few days and not losing money
//! buys one when it has the cash, and uses it without closing:
//!
//! - **extension**: a firm doing well and short of room (`wants_to_expand`)
//!   puts a low wing over it: more jobs (`Building::back_jobs`);
//! - **yard**: works, workshops, yard trades and shops: open storage and
//!   loading;
//! - **terrace**: places to eat or go out, and hotels: tables outside;
//! - **garden**: offices and civic halls; a block of homes, mostly let,
//!   takes one as its residents' courtyard garden.
//!
//! [r26-backlots] Pass 2 (Harvey 2026-12-02: "I was hoping it would
//! extend each architecture in a similar way ... It seems like you just
//! generated new 'back lot' architecture instead of considering the
//! origon"): each building grows in its own way.
//!
//! - **houses**: a fenced back yard with a playground or a pool; a richer
//!   home a granny flat in its own style (one more home);
//! - **stores and grocers**: their own car park (`Building::back_spaces`),
//!   the normal store use, not only when drivers miss a space;
//! - **hotels and blocks of flats**: a second block in the same style,
//!   joined by a link block (a skybridge when both are tall); more homes
//!   or beds (`Building::back_homes`, `back_beds`).
//!
//! Who gets it: any neighbour may buy; the first buys from the city (the
//! buyer's deposit goes to the treasury as a land sale), a later one from the neighbour holding it
//! (`resell_back_lots`, at [`BACK_RESALE_MARKUP`] over the land price),
//! when it would use it for more (a building or a car park over a yard or
//! a garden). A tower's, a works' or a field's site may take a plot in
//! such a use too (`World::back_lot_sellable`), paying the holder. The city
//! takes the plot back when the business holding it goes under.
//!
//! The land is paid at a quarter of its street value (`World::back_land_price`): the business
//! puts [`LAND_DEPOSIT`](super::land_assembly::LAND_DEPOSIT) down (the bank
//! lends the rest, out of town), a wing's build on top; a garden is
//! bought by the building's landlord (out of town). Car parks stay r18's
//! (`buy_back_lots`). No draws from the world's stream.

use super::*;
use crate::estate::{grows_in_place, lots_touch, BackLot, BackUse};
use crate::hash::hash01;
use crate::economy::{Flow, Item};

/// Towns smaller than this are still filling their road plots: backland
/// waits (in the demo's fast growth a business's deposit and wing cost
/// pushed late unemployment from under 8% to 8.9%).
pub const BACK_LOTS_FROM_PEOPLE: usize = 5000;
/// Backland plots looked at a night, at most, and taken a night.
/// [r26-backlots] 60 and 10 in r23: a month took about 150 of Harvey's
/// 600 meadows.
pub const BACK_LOT_LOOKS: usize = 90;
pub const BACK_LOTS_A_NIGHT: usize = 14;
/// Days of books a buyer is judged on: a week, so one slack day (a
/// restock, a wage day, a rainy day) does not rule a sound firm out.
pub const BACK_LOT_BOOK_DAYS: usize = 7;
/// Backland with no way in sells for this share of what the same ground
/// on a street fetches (`World::land_price`): only a neighbour can use it.
pub const BACK_LAND_SHARE: f64 = 0.25;
/// The chance a night a given meadow is offered.
pub const BACK_LOT_CHANCE: f32 = 0.25;
/// A business open at least this many days may buy.
pub const BACK_LOT_MIN_DAYS: u16 = 5;
/// Back plots one building may hold.
pub const BACK_LOTS_EACH: usize = 2;
/// A wing's build per m² of the plot, on top of the deposit.
pub const BACK_WING_COST_M2: f64 = 4.0;
/// Floor area a job in a wing (55% of the plot covered): works halls are
/// roomier than shop and office floors.
pub const BACK_WING_M2_PER_JOB: f32 = 30.0;
pub const BACK_WING_M2_PER_JOB_WORKS: f32 = 60.0;
pub const BACK_WING_MAX_JOBS: u16 = 40;
/// [r26-backlots] Resales between neighbours a night, at most, and the
/// mark-up over the land price the holder asks.
pub const BACK_RESALES_A_NIGHT: usize = 3;
pub const BACK_RESALE_MARKUP: f64 = 1.5;
/// [r26-backlots] Yards, gardens and house yards a night (cheap uses that
/// would otherwise fill the night before anyone who wants to build).
pub const BACK_YARDS_A_NIGHT: usize = 6;
/// [r26-backlots] A house: one or two storeys and at most this many homes
/// (or a family's own house, `Form::owner_occupied`).
pub const HOUSE_MAX_HOMES: u16 = 4;
/// [r26-backlots] Floor area a granny flat needs (the rectangle that fits
/// the plot), and a second block.
pub const ADU_MIN_M2: f32 = 36.0;
pub const ANNEX_MIN_M2: f32 = 140.0;
/// [r26-backlots] A block of flats this tall or taller builds a second
/// block; a second block stands at most this tall.
pub const ANNEX_MIN_FLOORS: u8 = 3;
pub const ANNEX_MAX_FLOORS: u8 = 16;
/// [r26-backlots] A second block's build per m² of floor (the bank lends
/// all but [`super::land_assembly::LAND_DEPOSIT`] of it), and a granny
/// flat's, paid by the household's lender out of town.
pub const ANNEX_COST_M2: f64 = 20.0;
/// [r26-backlots] A store's car park needs room for this many cars.
pub const CAR_PARK_MIN_SPACES: u16 = 6;
/// How far apart two lots' centres may be and still touch (a quick cut).
const TOUCH_REACH: f32 = 170.0;
const SALT: u64 = 0xBAC_C107;
/// [r26-backlots] (review) Wall time spent in the nightly back-lot pass
/// (prune, offers, resales), for probes; not saved, not read by the sim.
#[cfg(feature = "probes")]
static NIGHT_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A neighbour of a back plot and what it would make of it: `why_not`
/// is None when it would buy tonight if offered.
#[derive(Clone, Debug)]
pub struct BackNeighbour {
    pub building: BuildingId,
    pub name: String,
    pub use_: BackUse,
    pub why_not: Option<String>,
}

impl World {
    /// A backland meadow: true backland (landlocked for want of a street
    /// or path at any edge, not for its shape: a narrow or sharp street
    /// plot is no one's back garden), on sound ground (not under water,
    /// on a cliff or too steep), empty, not rubble, a park or a beach,
    /// nobody's promised it, and nobody uses it.
    pub fn back_lot_free(&self, lid: LotId) -> bool {
        let Some(l) = self.lots.get(lid) else { return false };
        l.landlocked
            && l.building.is_none()
            && l.park.is_none()
            && l.land_use != LandUse::Park
            && !l.shore.beach
            && !self.estate.reserved.contains_key(&lid)
            && !self.estate.backlots.contains_key(&lid)
            && !self.services.is_rubble(lid)
            && !self.under_facility(l.center)
            && self.landscape.lot_ground_problem(&l.polygon, l.center).is_none()
            && crate::zoning::landlocked_why(l.land_use, &l.polygon, &self.roads) == Some("no_frontage")
    }

    /// The neighbour's use of back plot `lid`, if a living one holds it.
    pub fn back_lot_use(&self, lid: LotId) -> Option<&BackLot> {
        let r = self.estate.backlots.get(&lid)?;
        let b = self.buildings.get(r.by)?;
        // The plot is still a back plot: empty, landlocked, not made a
        // park or a beach (what the renderer draws it as).
        let plot = self.lots.get(lid).is_some_and(|l| l.building.is_none() && l.landlocked && l.park.is_none() && l.land_use != LandUse::Park && !l.shore.beach);
        (b.demolition.is_none() && plot).then_some(r)
    }

    /// What the building at `bid` would make of a back plot zoned `lu`
    /// (None: it takes none). A wing only on plot `lid` when it is busy
    /// and one fits there ([`crate::estate::back_wing_rect`], the test the
    /// renderer draws by); with no plot (a parcel), no wing.
    /// [r26-backlots] Each building in its own way: a house a back yard
    /// (a playground or a pool) or a granny flat, a full block of flats or
    /// a hotel a second block, a store its car park.
    pub(crate) fn back_use_for(&self, bid: BuildingId, lu: LandUse, lid: Option<LotId>) -> Option<BackUse> {
        let b = self.buildings.get(bid)?;
        if b.is_special() || b.is_tenant() || b.is_city_structure() || b.plot.tower.is_some() || b.plot.megablock.is_some() || b.is_parking() {
            return None;
        }
        let room = |min: f32| lid.is_some_and(|l| self.back_wing_area(bid, l).is_some_and(|a| a >= min));
        let Some(z) = &b.business() else {
            if b.homes == 0 || b.land_use != LandUse::Residential {
                return None;
            }
            if Self::is_house(b) {
                if lu != LandUse::Industrial && Self::house_is_rich(b) && room(ADU_MIN_M2) {
                    return Some(BackUse::Adu);
                }
                return Some(if Self::house_pool(b) { BackUse::Pool } else { BackUse::Playground });
            }
            if b.floors >= ANNEX_MIN_FLOORS && lu != LandUse::Industrial && Self::flats_full(b) && room(ANNEX_MIN_M2) {
                return Some(BackUse::Annex);
            }
            return Some(BackUse::Garden);
        };
        let kind = z.kind;
        // Pits, fields and car parks spread over it themselves.
        if grows_in_place(kind) {
            return None;
        }
        let works = b.land_use == LandUse::Industrial || kind.industry().is_some();
        // No works' yard on a plot zoned for homes.
        if works && lu == LandUse::Residential {
            return None;
        }
        // [r26-backlots] A hotel's second block in its own style.
        if kind == BusinessKind::Hotel && lu != LandUse::Industrial && b.floors >= 2 && room(ANNEX_MIN_M2) {
            return Some(BackUse::Annex);
        }
        // [r26-backlots] A store's own car park, where people drive to it.
        if lid.is_some_and(|l| self.store_car_park_spaces(bid, l) >= CAR_PARK_MIN_SPACES) {
            return Some(BackUse::CarPark);
        }
        if b.jobs > 0 && (self.wants_to_expand(bid) || self.back_busy(bid)) && lid.is_some_and(|l| self.back_wing_area(bid, l).is_some()) {
            return Some(BackUse::Extension);
        }
        Some(if kind.is_eat_or_go_out() || matches!(kind, BusinessKind::Hotel | BusinessKind::Venue | BusinessKind::Cafe | BusinessKind::Bakery) || b.land_use == LandUse::Entertainment {
            BackUse::Terrace
        } else if works || crate::companies::yard_trade(kind) {
            BackUse::Yard
        } else if kind == BusinessKind::Office || b.land_use == LandUse::Civic {
            BackUse::Garden
        } else {
            BackUse::Yard
        })
    }

    /// [r26-backlots] A house: homes only, one or two storeys and a few
    /// homes, or a family's own house.
    pub fn is_house(b: &Building) -> bool {
        b.business().is_none() && b.land_use == LandUse::Residential && b.homes > 0 && (b.plot.form.is_some_and(|f| f.owner_occupied()) || (b.floors <= 2 && b.homes.saturating_sub(b.back_homes) <= HOUSE_MAX_HOMES))
    }

    /// [r26-backlots] A house rich enough for a granny flat: a family's own
    /// house, a dear one, or (by its seed) a third of the middling ones.
    fn house_is_rich(b: &Building) -> bool {
        b.plot.form.is_some_and(|f| f.owner_occupied()) || b.tier == Tier::High || (b.tier == Tier::Mid && hash01(b.seed, 1, SALT) < 0.35)
    }

    /// [r26-backlots] A house's yard has a pool rather than a playground:
    /// most dear houses, some middling ones, a few cheap ones (by its seed).
    fn house_pool(b: &Building) -> bool {
        let share = match b.tier {
            Tier::High => 0.75,
            Tier::Mid => 0.45,
            Tier::Low => 0.12,
        };
        hash01(b.seed, 2, SALT) < share
    }

    /// [r26-backlots] A block of flats with (almost) every home let: room
    /// for a second block.
    fn flats_full(b: &Building) -> bool {
        b.homes > 0 && b.households.len() + 1 >= b.homes as usize
    }

    /// [r26-backlots] A store (a shop or a grocer that serves customers at
    /// the door, not a place to eat or go out) reached by car and not in a
    /// car-light neighbourhood: the spaces its car park on back plot `lid`
    /// would hold (0: it wants none).
    fn store_car_park_spaces(&self, bid: BuildingId, lid: LotId) -> u16 {
        let Some(b) = self.buildings.get(bid) else { return 0 };
        let Some(z) = &b.business() else { return 0 };
        let store = b.land_use == LandUse::Commercial && z.kind.customers_per_job().is_some() && !z.kind.is_eat_or_go_out() && !z.kind.is_lodging() && !matches!(z.kind, BusinessKind::Venue | BusinessKind::Office | BusinessKind::Cafe);
        if !store || b.plot.form.is_some_and(|f| f.is_mall()) {
            return 0;
        }
        // [r37-econ] (audit item 50) Not beside a car park bought next door
        // (`World::has_own_car_park`: one car park a store).
        if self.vehicles.market.car_park_of(bid).is_some() {
            return 0;
        }
        let Some(l) = self.lots.get(b.lot) else { return 0 };
        if l.car_segment.is_none() || self.car_light_at(l.center) >= super::parking_market::LIGHT_NO_CAR_PARKS {
            return 0;
        }
        self.lots.get(lid).map_or(0, crate::parking_layout::surface_capacity)
    }

    /// [r26-backlots] What a granny flat or a second block on back plot
    /// `lid` holds for the building at `bid`: (storeys, homes, beds, jobs).
    pub fn back_build_size(&self, bid: BuildingId, lid: LotId, use_: BackUse) -> (u8, u16, u16, u16) {
        let Some(b) = self.buildings.get(bid) else { return (0, 0, 0, 0) };
        let Some(area) = self.back_wing_area(bid, lid) else { return (0, 0, 0, 0) };
        match use_ {
            BackUse::Adu => (self.deck_fit(lid, if area >= 70.0 { 2 } else { 1 }), 1, 0, 0),
            BackUse::Annex => {
                let floors = self.deck_fit(lid, b.floors.clamp(1, ANNEX_MAX_FLOORS)).max(1);
                // Its floor plate against the first block's (a lot is about
                // 60% built over).
                let own: f32 = b.plot.lots(b.lot).iter().filter_map(|l| self.lots.get(*l)).map(|l| l.area()).sum::<f32>() * 0.6;
                let k = (area / own.max(1.0)).clamp(0.25, 1.0) * floors as f32 / b.floors.max(1) as f32;
                if b.business().is_some_and(|z| z.kind == BusinessKind::Hotel) {
                    let beds = ((b.floors.max(1) as u16 * crate::tourism::beds_per_floor(b.tier)) as f32 * k).round().max(4.0) as u16;
                    (floors, 0, beds, (beds / 4).max(1))
                } else {
                    let homes = (b.homes.saturating_sub(b.back_homes) as f32 * k).round().max(2.0) as u16;
                    (floors, homes, 0, 0)
                }
            }
            _ => (0, 0, 0, 0),
        }
    }

    /// Its last [`BACK_LOT_BOOK_DAYS`] closed days: revenue, spend.
    fn back_week(z: &crate::market::Business) -> (f32, f32) {
        z.books.iter().rev().take(BACK_LOT_BOOK_DAYS).fold((0.0, 0.0), |(r, s), d| (r + d.revenue, s + d.spend))
    }

    /// Busy and short of room, on a week's books: open a week, took a
    /// tenth more than it paid out over it, mostly staffed. (The estate's
    /// `wants_to_expand` needs each of the last three days 10% up, which
    /// one restocking day spoils.)
    fn back_busy(&self, bid: BuildingId) -> bool {
        let Some(b) = self.buildings.get(bid) else { return false };
        let Some(z) = &b.business() else { return false };
        if z.closed || !b.operating() || b.is_derelict() || (z.days_open as usize) < BACK_LOT_BOOK_DAYS || z.books.len() < BACK_LOT_BOOK_DAYS {
            return false;
        }
        let (rev, spend) = Self::back_week(z);
        rev > 0.0 && rev >= spend * 1.1 && b.jobs > 0 && b.staffing() >= 0.7
    }

    /// The floor area of the wing that fits back plot `lid` for the
    /// building at `bid` (None: none fits, it is a yard).
    fn back_wing_area(&self, bid: BuildingId, lid: LotId) -> Option<f32> {
        let l = self.lots.get(lid)?;
        let toward = self.buildings.get(bid).and_then(|b| self.lots.get(b.lot)).map_or(l.center, |o| o.center);
        crate::estate::back_wing_rect(&l.polygon, toward).map(|(_, half, _)| 4.0 * half.x * half.y)
    }

    /// What backland `lid` sells for: [`BACK_LAND_SHARE`] of its land at
    /// street value.
    pub fn back_land_price(&self, lid: LotId) -> f64 {
        self.land_price(lid) * BACK_LAND_SHARE
    }

    /// What back plot `lid` costs the business at `bid` for `use_` now,
    /// from its own till: the deposit on the land (`price`, from the city
    /// or the neighbour holding it) and its share of what it builds (a
    /// wing all of it, a car park its paving, a second block the deposit
    /// on the build; a granny flat the same). Homes pay from their owner's
    /// account (`World::landlord_of`).
    pub fn back_lot_cost(&self, bid: BuildingId, lid: LotId, use_: BackUse, price: f64) -> f64 {
        let dep = super::land_assembly::LAND_DEPOSIT;
        let land = price * dep;
        let build = match use_ {
            BackUse::Extension => self.lots.get(lid).map_or(0.0, |l| l.area() as f64 * BACK_WING_COST_M2),
            BackUse::CarPark => self.store_car_park_spaces(bid, lid) as f64 * super::parking_market::PAVE_PER_SPACE as f64,
            BackUse::Annex | BackUse::Adu => {
                let (floors, ..) = self.back_build_size(bid, lid, use_);
                // A granny flat is at most 9 m by 8 m (as drawn).
                let area = self.back_wing_area(bid, lid).unwrap_or(0.0).min(if use_ == BackUse::Adu { 72.0 } else { f32::MAX });
                area as f64 * floors as f64 * ANNEX_COST_M2 * dep
            }
            _ => 0.0,
        };
        land + build
    }

    /// Why the building at `bid` does not buy back plot `lid` for `use_`
    /// tonight, in plain words; None if it would.
    fn back_lot_why_not(&self, bid: BuildingId, lid: LotId, use_: BackUse) -> Option<String> {
        let b = self.buildings.get(bid)?;
        if !b.operating() {
            return Some("it is being built or pulled down".into());
        }
        if b.is_derelict() {
            return Some("it is run down".into());
        }
        if self.estate.backlots.iter().filter(|(l, r)| r.by == bid && **l != lid).count() >= BACK_LOTS_EACH {
            return Some(format!("it already uses {BACK_LOTS_EACH} back plots"));
        }
        let Some(z) = &b.business() else {
            if b.households.is_empty() {
                return Some("nobody lives in it".into());
            }
            if use_ == BackUse::Garden && b.households.len() * 4 < b.homes as usize * 3 {
                return Some("its flats are not mostly let".into());
            }
            // [r26-backlots] (re-review) Homes buy with their owner's money
            // (`World::landlord_of`): the owner must have the deposit (and
            // its share of a build) to hand; the independent landlords spend
            // only what they hold past the float that pays their dividends.
            let payer = self.landlord_of(bid);
            let cost = self.back_lot_cost(bid, lid, use_, self.back_lot_price_for(lid, bid));
            let have = self.economy.bank.balance(payer) - if payer == Account::Landlords { super::ledger::OUT_OF_TOWN_FLOAT } else { 0.0 };
            return (have < cost + 200.0).then(|| format!("its owner has ${:.0} to spend and needs ${:.0}", have.max(0.0), cost + 200.0));
        };
        if z.closed {
            return Some("it is closed".into());
        }
        if z.days_open < BACK_LOT_MIN_DAYS || z.books.len() < 3 {
            return Some(format!("it has been open under {BACK_LOT_MIN_DAYS} days"));
        }
        let (rev, spend) = Self::back_week(z);
        if rev < spend {
            return Some(format!("it lost money over its last {} days", z.books.len().min(BACK_LOT_BOOK_DAYS)));
        }
        // An office's or hall's garden is its landlord's to buy.
        let cost = self.back_lot_cost(bid, lid, use_, self.back_lot_price_for(lid, bid));
        if use_ != BackUse::Garden && (z.money as f64) < cost + 200.0 {
            return Some(format!("it has ${:.0} and needs ${:.0}", z.money.max(0.0), cost + 200.0));
        }
        None
    }

    /// [r26-backlots] What back plot `lid` costs the building at `bid`:
    /// the city's price for a meadow, the holder's (with its mark-up) for
    /// a plot a neighbour uses.
    pub fn back_lot_price_for(&self, lid: LotId, bid: BuildingId) -> f64 {
        match self.estate.backlots.get(&lid) {
            Some(r) if r.by != bid => self.back_land_price(lid) * BACK_RESALE_MARKUP,
            _ => self.back_land_price(lid),
        }
    }

    /// [r26-backlots] A back plot a neighbour uses for open ground (a yard,
    /// a terrace, a garden, a house's yard, a car park; nothing built on
    /// it), its holder standing: a neighbour that would build, or a
    /// tower's, a works' or a field's site, may buy it from the holder.
    pub fn back_lot_sellable(&self, lid: LotId) -> bool {
        self.back_lot_use(lid).is_some_and(|r| !r.use_.builds())
    }

    /// [r26-backlots] How much a use wants a plot (lower first): a
    /// building, then a car park, then a yard or a terrace, then a garden
    /// or a house's yard.
    fn back_rank(u: BackUse) -> u8 {
        match u {
            BackUse::Extension | BackUse::Adu | BackUse::Annex => 0,
            BackUse::CarPark => 1,
            BackUse::Yard | BackUse::Terrace => 2,
            BackUse::Garden | BackUse::Playground | BackUse::Pool => 3,
        }
    }

    /// The buildings whose plots touch back plot `lid` and what each would
    /// make of it, the ready ones first (an extension before other uses,
    /// a business before homes), then by id. [r26-backlots] Not its holder.
    pub fn back_lot_neighbours(&self, lid: LotId) -> Vec<BackNeighbour> {
        let Some(l) = self.lots.get(lid) else { return Vec::new() };
        let holder = self.estate.backlots.get(&lid).map(|r| r.by);
        let mut seen: Vec<BuildingId> = Vec::new();
        for (_, m) in self.lots.iter() {
            let Some(bid) = m.building else { continue };
            if Some(bid) == holder || seen.contains(&bid) || m.center.distance(l.center) > TOUCH_REACH || !lots_touch(l, m) {
                continue;
            }
            seen.push(bid);
        }
        let mut out: Vec<BackNeighbour> = seen
            .into_iter()
            .filter_map(|bid| {
                let use_ = self.back_use_for(bid, l.land_use, Some(lid))?;
                Some(BackNeighbour { building: bid, name: self.buildings[bid].name.clone(), use_, why_not: self.back_lot_why_not(bid, lid, use_) })
            })
            .collect();
        let rank = |n: &BackNeighbour| (n.why_not.is_some(), Self::back_rank(n.use_), self.buildings[n.building].business().is_none());
        out.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.building.cmp(&b.building)));
        out
    }

    /// Jobs a wing over back plot `lid` adds to the building at `bid`.
    fn back_wing_jobs(&self, bid: BuildingId, lid: LotId) -> u16 {
        let Some(area) = self.back_wing_area(bid, lid) else { return 0 };
        let works = self.buildings.get(bid).is_some_and(|b| b.land_use == LandUse::Industrial);
        let per = if works { BACK_WING_M2_PER_JOB_WORKS } else { BACK_WING_M2_PER_JOB };
        ((area / per) as u16).clamp(2, BACK_WING_MAX_JOBS)
    }

    /// The building at `bid` buys back plot `lid` (a meadow, from the
    /// city) and uses it as `use_`.
    pub fn take_back_lot(&mut self, bid: BuildingId, lid: LotId, use_: BackUse) -> bool {
        self.take_back_lot_from(bid, lid, use_)
    }

    /// [r26-backlots] The building at `bid` buys back plot `lid` from the
    /// city (a meadow) or from the neighbour using it (a plot in open-ground
    /// use, at the holder's price) and uses it as `use_`.
    pub(super) fn take_back_lot_from(&mut self, bid: BuildingId, lid: LotId, use_: BackUse) -> bool {
        let holder = self.estate.backlots.get(&lid).map(|r| r.by);
        let ok = match holder {
            None => self.back_lot_free(lid),
            Some(h) => h != bid && self.back_lot_sellable(lid),
        };
        if !ok || !self.buildings.contains_key(bid) {
            return false;
        }
        // What is drawn decides: no wing, flat or block fits, it is open
        // ground; too few bays, a yard.
        let use_ = match use_ {
            BackUse::Extension if self.back_wing_area(bid, lid).is_none() => BackUse::Yard,
            BackUse::Adu if self.back_build_size(bid, lid, use_).0 == 0 => BackUse::Playground,
            BackUse::Annex if self.back_build_size(bid, lid, use_).0 == 0 => BackUse::Garden,
            BackUse::CarPark if self.store_car_park_spaces(bid, lid) < CAR_PARK_MIN_SPACES => BackUse::Yard,
            u => u,
        };
        let business = self.buildings[bid].business().is_some();
        let price = self.back_lot_price_for(lid, bid);
        let till = self.back_lot_cost(bid, lid, use_, price);
        // [ledger] (review) As in land assembly, the buyer puts
        // [`LAND_DEPOSIT`](super::land_assembly::LAND_DEPOSIT) of the price
        // down from its own money and its bank lends the rest (not moved:
        // no money from out of town). The deposit goes to the city (a
        // meadow, booked as a land sale) or to the holder; the build out of
        // town. A house or a block pays from its owner's account
        // (`World::landlord_of`). r26's first cut booked the whole price,
        // 90% of it from out of town, as property tax: on Harvey's big city
        // the treasury grew 520k a day more than on main.
        let payer = if business { Account::Business(bid) } else { self.landlord_of(bid) };
        let deposit = price * super::land_assembly::LAND_DEPOSIT;
        match holder {
            None => {
                let item = || Some(Item::Named("back plots sold to their neighbours".into()));
                let a = self.pay_city(payer, Flow::LandSales, deposit as f32, item());
                self.estate.stats.back_land_to_city_total += a as f64;
            }
            Some(h) => {
                self.pay_back_lot_holder(lid, h, payer, price);
                let (hname, bname) = (self.buildings.get(h).map_or(String::new(), |x| x.name.clone()), self.buildings[bid].name.clone());
                self.estate.backlots.remove(&lid);
                if let Some(o) = self.buildings.get(h).and_then(|x| x.plot.owner).filter(|o| self.estate.owners.contains_key(*o)) {
                    self.note_owner(o, format!("sold the plot behind {hname} to {bname}"));
                }
            }
        }
        // The build (its share put down now) is paid to the builders out
        // of town, by the business or (homes) its owner.
        if till > deposit {
            self.transfer64(payer, Account::Outside, till - deposit, Kind::Building);
        }
        let jobs = if use_ == BackUse::Extension { self.back_wing_jobs(bid, lid) } else { 0 };
        let (floors, homes, beds, more_jobs) = self.back_build_size(bid, lid, use_);
        let jobs = jobs + more_jobs;
        let spaces = if use_ == BackUse::CarPark { self.store_car_park_spaces(bid, lid) } else { 0 };
        let day = self.clock.day();
        self.estate.backlots.insert(lid, BackLot { by: bid, use_, since_day: day, jobs, homes, beds, spaces, floors, paid: price as f32, from_city: holder.is_none() });
        let i = use_.index();
        let st = &mut self.estate.stats;
        if i < st.back_lots_by_use.len() {
            st.back_lots_by_use[i] += 1;
        }
        if st.back_uses_total.len() < BackUse::ALL.len() {
            st.back_uses_total.resize(BackUse::ALL.len(), 0);
        }
        st.back_uses_total[i] += 1;
        st.back_lot_jobs_total += jobs as u32;
        st.back_homes_total += homes as u32;
        st.back_beds_total += beds as u32;
        // Every building's back jobs, homes, beds and spaces from what it holds.
        self.refit_back_capacity();
        let name = self.buildings[bid].name.clone();
        if let Some(o) = self.buildings[bid].plot.owner.filter(|o| self.estate.owners.contains_key(*o)) {
            self.note_owner(o, format!("bought the plot behind {name} for its {}", use_.label()));
        }
        self.events.push(SimEvent::BuildingChanged(bid));
        true
    }

    /// Once a night, in a big enough town (the prune,
    /// `World::prune_back_lots`, runs every night before it): offer a few
    /// meadows to their neighbours. [r26-backlots] Then a few plots in
    /// open-ground use to neighbours that would build on them.
    #[cfg(test)]
    pub(super) fn use_back_lots(&mut self) {
        self.use_back_lots_with(&[]);
    }

    /// [`use_back_lots`](Self::use_back_lots), offering first the plots the
    /// city took back tonight (`returned`, from `prune_back_lots`).
    /// [r26-backlots] (re-review) On DC2, with about 35 closures a day, 69
    /// plots went back to the city in 30 days and waited for the nightly
    /// hash to offer them again: the other neighbours (or the business that
    /// moved into the building) now get the first look the same night.
    pub(super) fn use_back_lots_with(&mut self, returned: &[LotId]) {
        #[cfg(feature = "probes")]
        let t = std::time::Instant::now();
        self.use_back_lots_inner(returned);
        #[cfg(feature = "probes")]
        NIGHT_NS.fetch_add(t.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
    }

    /// [r26-backlots] For probes: milliseconds spent in the nightly
    /// back-lot pass so far in this process (`use_back_lots`, `prune_back_lots`).
    #[doc(hidden)]
    #[cfg(feature = "probes")]
    pub fn back_lots_night_ms() -> f64 {
        NIGHT_NS.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1e6
    }

    fn use_back_lots_inner(&mut self, returned: &[LotId]) {
        let day = self.clock.day();
        let mut offered: Vec<LotId> = returned.iter().copied().filter(|id| self.back_lot_free(*id)).collect();
        let hashed: Vec<LotId> = self
            .lots
            .iter()
            .filter(|(id, _)| hash01(slotmap::Key::data(id).as_ffi(), day, SALT) < BACK_LOT_CHANCE)
            .map(|(id, _)| id)
            .filter(|id| !returned.contains(id) && self.back_lot_free(*id))
            .take(BACK_LOT_LOOKS)
            .collect();
        offered.extend(hashed);
        // The ready buyer of each, a building first, then a car park, then
        // a yard or terrace, then a garden or a house's yard (capped a
        // night); in offer order within.
        let mut picks: Vec<(u8, LotId, BuildingId, BackUse)> = offered
            .into_iter()
            .filter_map(|lid| {
                let n = self.back_lot_neighbours(lid).into_iter().find(|n| n.why_not.is_none())?;
                Some((Self::back_rank(n.use_), lid, n.building, n.use_))
            })
            .collect();
        picks.sort_by_key(|p| p.0);
        let (mut taken, mut yards) = (0, 0);
        for (rank, lid, bid, use_) in picks {
            if taken >= BACK_LOTS_A_NIGHT {
                break;
            }
            if rank >= 3 && yards >= BACK_YARDS_A_NIGHT {
                continue;
            }
            // Judged again: an earlier pick tonight may have spent its cash
            // or taken its last place.
            if self.back_lot_why_not(bid, lid, use_).is_some() {
                continue;
            }
            if self.take_back_lot_from(bid, lid, use_) {
                taken += 1;
                yards += (rank >= 3) as usize;
            }
        }
        self.resell_back_lots();
    }

    /// [r26-backlots] (review) Holder `h` of back plot `lid` is paid for
    /// it at `price`: `payer` hands over the deposit
    /// ([`LAND_DEPOSIT`](super::land_assembly::LAND_DEPOSIT) of it) from its
    /// own money, to the holder (its till, or its owner's account for
    /// homes); the buyer's bank lends the rest, which moves no money in
    /// town (as in land assembly). Counted as a resale.
    fn pay_back_lot_holder(&mut self, _lid: LotId, h: BuildingId, payer: Account, price: f64) {
        let seller = if self.buildings.get(h).is_some_and(|x| x.business().is_some()) { Account::Business(h) } else { self.landlord_of(h) };
        self.transfer64(payer, seller, price * super::land_assembly::LAND_DEPOSIT, Kind::PropertySale);
        self.estate.stats.back_resales_total += 1;
    }

    /// [r26-backlots] (review) A site (a tower's, a works', a field's, a
    /// firm's rebuild) reserves back plot `lid` that a neighbour holds as
    /// open ground: the site's buyer `bid` pays the holder (at the
    /// holder's price, [`BACK_RESALE_MARKUP`]) there and then, and the
    /// holder's use ends. Called by `World::take_plots_for`.
    pub(in crate::world) fn buy_back_lot_for_site(&mut self, lid: LotId, bid: BuildingId) {
        let Some(by) = self.estate.backlots.get(&lid).map(|r| r.by) else { return };
        if by == bid {
            self.estate.backlots.remove(&lid);
            self.refit_back_capacity();
            return;
        }
        let price = self.back_land_price(lid) * BACK_RESALE_MARKUP;
        let payer = if self.buildings.get(bid).is_some_and(|b| b.business().is_some()) { Account::Business(bid) } else { self.landlord_of(bid) };
        if self.buildings.contains_key(by) {
            self.pay_back_lot_holder(lid, by, payer, price);
            let (hname, bname) = (self.buildings[by].name.clone(), self.buildings.get(bid).map_or(String::new(), |b| b.name.clone()));
            if let Some(o) = self.buildings[by].plot.owner.filter(|o| self.estate.owners.contains_key(*o)) {
                self.note_owner(o, format!("sold the plot behind {hname} to {bname}'s site"));
            }
        }
        self.estate.backlots.remove(&lid);
        self.refit_back_capacity();
    }

    /// [r26-backlots] Plots in open-ground use offered tonight (the same
    /// hash picks) go to a neighbour that would build on them or make them
    /// its car park, at the holder's price; [`BACK_RESALES_A_NIGHT`] at most.
    fn resell_back_lots(&mut self) {
        let day = self.clock.day();
        let held: Vec<LotId> = self
            .estate
            .backlots
            .keys()
            .copied()
            .filter(|id| hash01(slotmap::Key::data(id).as_ffi(), day, SALT ^ 0x5E11) < BACK_LOT_CHANCE)
            .filter(|id| self.back_lot_sellable(*id))
            .take(BACK_LOT_LOOKS)
            .collect();
        let mut sold = 0;
        for lid in held {
            if sold >= BACK_RESALES_A_NIGHT {
                break;
            }
            let have = self.estate.backlots.get(&lid).map_or(3, |r| Self::back_rank(r.use_));
            let Some(n) = self.back_lot_neighbours(lid).into_iter().find(|n| n.why_not.is_none() && Self::back_rank(n.use_) <= 1 && Self::back_rank(n.use_) < have) else { continue };
            if self.take_back_lot_from(n.building, lid, n.use_) {
                sold += 1;
            }
        }
    }

    /// [r26-backlots] Every building's back jobs, homes, beds and car park
    /// spaces from the back plots it holds.
    fn refit_back_capacity(&mut self) {
        let mut want: BTreeMap<BuildingId, (u16, u16, u16, u16)> = BTreeMap::new();
        for r in self.estate.backlots.values() {
            let e = want.entry(r.by).or_default();
            e.0 = e.0.saturating_add(r.jobs);
            e.1 = e.1.saturating_add(r.homes);
            e.2 = e.2.saturating_add(r.beds);
            e.3 = e.3.saturating_add(r.spaces);
        }
        let fix: Vec<BuildingId> = self.buildings.iter().filter(|(id, b)| (b.back_jobs, b.back_homes, b.back_beds, b.back_spaces) != want.get(id).copied().unwrap_or_default()).map(|(id, _)| id).collect();
        for bid in fix {
            let w = want.get(&bid).copied().unwrap_or_default();
            let b = &mut self.buildings[bid];
            (b.back_jobs, b.back_homes, b.back_beds, b.back_spaces) = w;
            b.recompute_capacity();
            self.events.push(SimEvent::BuildingChanged(bid));
        }
    }

    /// Uses whose plot is gone or built on, or whose building is gone or
    /// coming down, are dropped; every building's wing jobs follow what it
    /// still holds. [r26-backlots] A plot a site was built over (a tower,
    /// a works, a field) was bought from its holder; a plot whose business
    /// went under (closed, run down) goes back to the city.
    /// Returns the plots the city took back tonight (in key order).
    pub(super) fn prune_back_lots(&mut self) -> Vec<LotId> {
        #[cfg(feature = "probes")]
        let t = std::time::Instant::now();
        let back = self.prune_back_lots_inner();
        #[cfg(feature = "probes")]
        NIGHT_NS.fetch_add(t.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
        back
    }

    fn prune_back_lots_inner(&mut self) -> Vec<LotId> {
        let mut dead: Vec<LotId> = Vec::new();
        let mut sold: Vec<(LotId, BuildingId, BuildingId)> = Vec::new();
        let mut returned = 0u32;
        let mut back: Vec<LotId> = Vec::new();
        for (lid, r) in self.estate.backlots.iter() {
            if self.back_lot_use(*lid).is_none() {
                dead.push(*lid);
                let over = self.lots.get(*lid).and_then(|l| l.building).filter(|o| *o != r.by && self.buildings.contains_key(*o));
                if let Some(o) = over.filter(|_| self.buildings.get(r.by).is_some_and(|b| b.demolition.is_none())) {
                    sold.push((*lid, r.by, o));
                }
                continue;
            }
            let b = &self.buildings[r.by];
            // [r26-backlots] (re-review) Gone under: the business closed, or
            // homes with nobody left in them. A run-down building still
            // trading or lived in keeps its plot: on DC2 that rule alone
            // handed 46 plots a month back to the city (30 of them houses'
            // gardens), and their neighbours, run down too, took none.
            let gone_under = b.business().is_some_and(|z| z.closed) || (b.business().is_none() && (b.homes == 0 || (b.is_derelict() && b.households.is_empty())));
            if gone_under {
                dead.push(*lid);
                back.push(*lid);
                returned += 1;
            }
        }
        for (lid, h, over) in sold {
            // [ledger] A building put over a held plot by a path that did
            // not buy it first (`buy_back_lot_for_site` pays at the
            // reservation): its owner pays the holder now.
            // [r26-backlots] (re-review) Only a business or an owner's site
            // pays: a city structure (or a building nobody owns) takes the
            // plot back for the city, moving no money between accounts
            // that never bought it.
            let Some(o) = self.buildings.get(over) else { continue };
            let payer = if o.business().is_some() && !self.city_owns(over) {
                Account::Business(over)
            } else if o.plot.owner.is_some_and(|x| self.estate.owners.contains_key(x)) && !self.city_owns(over) {
                self.landlord_of(over)
            } else {
                continue;
            };
            let price = self.back_land_price(lid) * BACK_RESALE_MARKUP;
            self.pay_back_lot_holder(lid, h, payer, price);
        }
        self.estate.stats.back_returned_total += returned;
        for l in dead {
            self.estate.backlots.remove(&l);
        }
        self.refit_back_capacity();
        back
    }

    /// [r23-backlots] The lot card's line on a landlocked plot: whose it is
    /// and what for, or who could use it and why it is still empty, or
    /// that nobody touches it and what would open it.
    pub fn back_lot_note(&self, lid: LotId) -> Option<String> {
        let l = self.lots.get(lid)?;
        if let Some(r) = self.back_lot_use(lid) {
            let name = &self.buildings[r.by].name;
            let jobs = if r.jobs > 0 { format!(", {} jobs", r.jobs) } else { String::new() };
            // [r26-backlots] What it added and whom it was bought from.
            let homes = match (r.homes, r.beds, r.spaces) {
                (0, 0, 0) => String::new(),
                (h, 0, 0) => format!(", {h} home{}", if h == 1 { "" } else { "s" }),
                (0, b, 0) => format!(", {b} beds"),
                (_, _, c) => format!(", {c} spaces"),
            };
            let from = if r.from_city { "from the city" } else { "from a neighbour" };
            return Some(format!("{name}'s {} (bought {from} on day {} for ${:.0}{jobs}{homes})", r.use_.label(), r.since_day + 1, r.paid));
        }
        if !self.back_lot_free(lid) || l.building.is_some() {
            return None;
        }
        let near = self.back_lot_neighbours(lid);
        let price = self.back_land_price(lid);
        Some(match near.first() {
            None => "no street or path along any edge, and no building next door that could take it in: a road or footpath to it, or a business or block built beside it, would open it".to_string(),
            Some(n) if n.why_not.is_none() => format!("{} next door would buy it for its {} (land ${:.0}): businesses and blocks beside backland take it in as they grow", n.name, n.use_.label(), price),
            Some(n) => {
                let more = if near.len() > 1 { format!(" ({} neighbours could)", near.len()) } else { String::new() };
                format!("{} next door could use it as its {}, but {}{more}", n.name, n.use_.label(), n.why_not.as_deref().unwrap_or(""))
            }
        })
    }

    /// [r23-backlots] The Zone tool's line on an unzoned landlocked parcel:
    /// whose building it lies behind (and the use to zone it so they can
    /// take it in), or that nothing touches it.
    pub fn parcel_back_note(&self, i: usize) -> Option<String> {
        let p = self.parcels.parcels.get(i)?;
        if p.lot.is_some() || !p.landlocked() || p.rough {
            return None;
        }
        let mut best: Option<(BuildingId, LandUse)> = None;
        for (_, m) in self.lots.iter() {
            let Some(bid) = m.building else { continue };
            if m.center.distance(p.center) > TOUCH_REACH || crate::geom::shared_boundary(&p.polygon, &m.polygon) < 3.0 {
                continue;
            }
            // Only a building that really could buy (no car park, tower,
            // pit or city building), as the night pass judges it.
            if self.back_use_for(bid, m.land_use, None).is_none() {
                continue;
            }
            let b = &self.buildings[bid];
            let biz = b.business().is_some();
            if best.is_none_or(|(o, _)| (biz && self.buildings[o].business().is_none()) || (biz == self.buildings[o].business().is_some() && bid < o)) {
                best = Some((bid, m.land_use));
            }
        }
        Some(match best {
            Some((bid, lu)) => format!("backland behind {}: zone it {} and {} can buy it as it grows", self.buildings[bid].name, lu.label().to_lowercase(), self.buildings[bid].name),
            None => "backland nothing is built beside: zoned, it waits as a meadow until a road, a footpath or a neighbour's building reaches it".to_string(),
        })
    }

    /// For probes: back plots in use, by use, and the wing jobs.
    /// [r26-backlots] All nine uses, the homes, beds and spaces they hold,
    /// sales between neighbours, plots back to the city, land sold.
    #[doc(hidden)]
    pub fn backland_summary(&self) -> String {
        let mut n = vec![0u32; BackUse::ALL.len()];
        let (mut jobs, mut homes, mut beds, mut spaces) = (0u32, 0u32, 0u32, 0u32);
        for r in self.estate.backlots.values() {
            n[r.use_.index()] += 1;
            jobs += r.jobs as u32;
            homes += r.homes as u32;
            beds += r.beds as u32;
            spaces += r.spaces as u32;
        }
        let st = &self.estate.stats;
        let uses: Vec<String> = BackUse::ALL.iter().map(|u| format!("{} {}", u.label(), n[u.index()])).collect();
        let total: Vec<String> = BackUse::ALL.iter().map(|u| format!("{} {}", u.label(), st.back_uses_total.get(u.index()).copied().unwrap_or(0))).collect();
        format!(
            "in use {} ({}; jobs {jobs}, homes {homes}, beds {beds}, car park spaces {spaces}); bought in all: {}; resold {}, back to the city {}, land sold by the city ${:.0}",
            n.iter().sum::<u32>(),
            uses.join(", "),
            total.join(", "),
            st.back_resales_total,
            st.back_returned_total,
            st.back_land_to_city_total
        )
    }
}
