//! [r46-estates] The money of an estate (`crate::housing::Sales`), and what
//! becomes of developers who bite off more than they can chew.
//!
//! Homes are sold before they are built, and that money pays for the next
//! phase. The developer and a bank put up the ground and the first load of
//! the first phase; from then on an estate lives on what it sells, and the
//! bank takes its part of every home. Every quarter of a block is paid for as
//! its materials are ordered ([`World::housing_pays`]), and a site that
//! cannot pay for days on end stops.
//!
//! How fast homes sell follows from the households that look for one (the
//! newcomers, those who move anyway, those the town is short of homes for),
//! what else stands free in town, the price, and how the first phases went
//! ([`World::sell_homes`]). Nothing else decides who fails: a big city has
//! families looking for a home every day, a small town that stops growing
//! has none.
//!
//! A site that stopped goes on when homes sell again, when a tower developer
//! with money to spare takes it over for a part of what was sunk into it, or
//! when the city pays for the rest. The city can also pull it down.

use super::*;
use crate::bank::{Account, Kind};
use crate::economy::{Flow, Item};
use crate::world::estate::price::{land_worth, unit_worth};
use crate::world::land_assembly::LAND_DEPOSIT;
use crate::world::trips::AFFORDABLE_SHARE;

/// What a home costs to build, of what it is worth finished
/// (`price::unit_worth`): sold at the full price an estate pays for itself
/// with a quarter of its homes to spare; at the lowest it does not.
pub(super) const BUILD_SHARE: f64 = 0.72;
/// A phase starts once the account holds this share of what it costs, its
/// first load: the rest is to come from the homes that sell meanwhile. The
/// builders of a site that stopped come back for this share of what is left.
const START_SHARE: f64 = 0.25;
const AGAIN_SHARE: f64 = 0.5;
/// On the day a developer signs, the town looks as if it would buy at least
/// this share of the first phase's homes in the days meant for it. (Nobody
/// asks who will want the rest.)
const FIRST_WANTED: f32 = 0.35;
/// Of the homes the town is short of, those somebody looks for in a day, and
/// the households of the town that look for another home on any day.
const SHORT_RATE: f32 = 0.1;
const MOVERS: f32 = 0.0025;
/// A new home at its fair price counts this many times an old one that
/// stands free.
const NEW_HOME: f32 = 1.5;
/// What a home is offered for, of what the town's prices make it worth, and
/// how much that moves in a day.
const PRICE_RANGE: (f32, f32) = (0.7, 1.15);
const PRICE_STEP: f32 = 0.03;
/// Days a developer means to sell a phase in.
const PHASE_DAYS: f32 = 10.0;
/// A site that cannot pay for its next load for this many days stops; one
/// that waits this long to start a phase is given up on.
const SHORT_DAYS: u32 = 3;
const WAIT_DAYS: u32 = 12;
/// Of the homes sold, those bought by families who live in town already, and
/// the most of them that wait for one estate.
const FROM_TOWN: f32 = 0.3;
const WAITING_MOST: usize = 24;
/// Days a site stands still before another developer looks at it, and what
/// they pay of what was sunk into it.
const TAKEOVER_DAYS: u32 = 10;
const TAKEOVER_SHARE: f64 = 0.35;
/// A finished estate lived in less than this, so many days after its last
/// block, stands empty.
const EMPTY_SHARE: f32 = 0.35;
const EMPTY_DAYS: u32 = 10;

impl World {
    // ── what it costs and brings ───────────────────────────────────────────

    /// What putting up one building of `d` costs.
    pub fn housing_block_cost(&self, d: &Design) -> f64 {
        d.homes() as f64 * unit_worth(d.tier) * BUILD_SHARE
    }

    /// What is still to pay for the blocks of `e` up to and with `phase`.
    fn housing_cost_left(&self, e: &HousingEstate, phase: u8) -> f64 {
        let quarters: u32 = e.blocks.iter().filter(|b| b.phase <= phase && b.building.is_some()).map(|b| (Construction::DELIVERIES - b.paid.min(Construction::DELIVERIES)) as u32).sum();
        self.housing_block_cost(&e.design) * quarters as f64 / Construction::DELIVERIES as f64
    }

    /// What a home of `e` is worth by the town's own prices: its share of a
    /// finished building and of the ground.
    fn home_worth(&self, e: &HousingEstate) -> f32 {
        let homes = e.homes().max(1) as f64;
        let value = self.land_value.at(e.center());
        let area = crate::geom::polygon_area(&e.site).abs();
        (unit_worth(e.design.tier) + land_worth(area, value) / homes) as f32
    }

    /// Homes on offer in `e` today: those of the phases up to the one going
    /// up, or to go up next, that nobody has bought.
    fn homes_on_offer(&self, e: &HousingEstate) -> u32 {
        if e.state == HousingState::Clearing {
            return 0;
        }
        let blocks = e.blocks.iter().filter(|b| b.phase <= e.phase && b.building.is_some()).count() as u32;
        (blocks * e.design.homes() as u32).saturating_sub(e.sales.sold)
    }

    /// The finished blocks of `e`.
    fn housing_open<'a>(&'a self, e: &'a HousingEstate) -> impl Iterator<Item = &'a Building> {
        e.blocks.iter().filter_map(move |b| self.buildings.get(b.building?)).filter(|b| b.operating())
    }

    /// Homes in the finished blocks of `e`, and the households living there.
    pub fn housing_lived_in(&self, e: &HousingEstate) -> (u32, u32) {
        self.housing_open(e).fold((0, 0), |(h, l), b| (h + b.homes as u32, l + b.households.len() as u32))
    }

    /// The rent of a home of `e` against its class's ordinary one
    /// (`Building::rent_level`), over all that are let.
    pub(in crate::world) fn housing_rent_level(&self, e: &HousingEstate) -> f32 {
        let (rents, lived) = self.housing_open(e).fold((0.0, 0.0), |(r, l), b| (r + b.rent_level() * b.households.len() as f32, l + b.households.len() as f32));
        rents / f32::max(lived, 1.0)
    }

    /// Finished days ago and still dark.
    pub fn housing_stands_empty(&self, e: &HousingEstate) -> bool {
        let (homes, lived) = self.housing_lived_in(e);
        e.state == HousingState::Finished && self.clock.day() as u32 >= e.finished_day + EMPTY_DAYS && (lived as f32) < homes as f32 * EMPTY_SHARE
    }

    /// Ten days after the last block was finished the town talks about an
    /// estate whose windows are still dark.
    pub(super) fn look_for_lit_windows(&mut self, id: HousingId) {
        let e = &self.estate.housing[id];
        if self.clock.day() as u32 != e.finished_day + EMPTY_DAYS || !self.housing_stands_empty(e) {
            return;
        }
        let (homes, lived) = self.housing_lived_in(e);
        let (text, pos) = (format!("{} is finished and stands empty: people in {lived} of its {homes} homes", e.name), e.center());
        self.estate.housing_log.empty += 1;
        self.skyline.push_news(self.clock.tick, text, pos, None);
    }

    /// Households that look for a home on a day like this one: the
    /// newcomers, those who move anyway, and some of those the town is short
    /// of homes for (`counted` homes on offer here count as the town's
    /// already, `World::homes_wanted`).
    fn home_seekers(&self, counted: u32) -> f32 {
        let e = &self.economy;
        let coming = e.growth_per_day.max(0.0) * e.households as f32;
        coming + self.households.len() as f32 * MOVERS + (self.homes_wanted() + counted as f32).max(0.0) * SHORT_RATE
    }

    /// Would the first phase of an estate, `homes` homes, sell as the town
    /// is today?
    pub(super) fn first_phase_wanted(&self, homes: u32) -> bool {
        let weight = homes as f32 * NEW_HOME;
        self.home_seekers(0) * weight / (weight + self.economy.homes_open() as f32) * PHASE_DAYS >= homes as f32 * FIRST_WANTED
    }

    /// How `e` is doing, in a line, for its card.
    pub fn housing_doing(&self, e: &HousingEstate) -> String {
        let (homes, sold) = (e.homes_left(), e.sales.sold.min(e.homes_left()));
        let (stand, lived) = self.housing_lived_in(e);
        match e.state {
            HousingState::Clearing => format!("{} buys the ground and clears it", e.firm),
            HousingState::Selling => format!("homes are sold off the plan until there is money for phase {}", e.phase + 1),
            HousingState::Building => {
                let n = e.blocks.iter().filter_map(|b| self.buildings.get(b.building?)?.construction.as_ref()).filter(|c| !c.held).count();
                format!("{} going up", e.design.plan.count(n))
            }
            HousingState::Stopped => format!("work stopped on day {}: {} of {homes} homes sold, and {} ran out of money", e.sales.stopped_day + 1, sold, e.firm),
            HousingState::Finished if homes == 0 => "nothing of it is left".into(),
            HousingState::Finished if self.housing_stands_empty(e) => format!("built, and stands empty: people in {lived} of {stand} homes"),
            HousingState::Finished => format!("finished on day {}: people in {lived} of {stand} homes", e.finished_day + 1),
        }
    }

    /// The money for the next load, or for the next phase, has not come for
    /// days.
    pub(super) fn housing_kept_waiting(&self, e: &HousingEstate) -> bool {
        let most = if e.state == HousingState::Selling { WAIT_DAYS } else { SHORT_DAYS };
        e.sales.short_since.is_some_and(|d| self.clock.day() as u32 >= d + most)
    }

    /// How far buyers trust that a home of `e` will be built and be worth
    /// it: the homes that stand there already lived in or dark, whether the
    /// site ever stood still, and the ruins elsewhere in town.
    fn trust_in(&self, e: &HousingEstate) -> f32 {
        let (homes, lived) = self.housing_lived_in(e);
        let first = if homes > 0 { 0.5 + 0.5 * (lived as f32 / homes as f32 * 1.5).min(1.0) } else { 1.0 };
        let still = if e.state == HousingState::Stopped { 0.3 } else { 0.85f32.powi(e.sales.stops.min(3) as i32) };
        let ruins = self.estate.housing.values().filter(|x| x.state == HousingState::Stopped && x.name != e.name).count();
        first * still * 0.85f32.powi(ruins.min(3) as i32)
    }

    // ── the books ──────────────────────────────────────────────────────────

    /// The ground is laid out: the developer puts down its share of the
    /// ground and of the first load, or what it has, a bank out of town lends
    /// the rest, and the ground is paid for.
    pub(super) fn open_housing_books(&mut self, id: HousingId) {
        let Some(e) = self.estate.housing.get(id) else { return };
        let (dev, ground) = (e.developer, e.sales.ground);
        let need = ground + self.housing_cost_left(e, 0) * START_SHARE;
        let price = self.home_worth(e);
        let account = Account::Housing(id);
        let own = dev.map_or(0.0, |o| {
            let has = self.estate.owners.get(o).map_or(0.0, |o| o.money.max(0.0));
            self.transfer64(Account::Owner(o), account, (need * LAND_DEPOSIT).min(has), Kind::Investment)
        });
        let lent = self.transfer64(Account::Outside, account, need - own, Kind::Credit);
        self.transfer64(account, Account::Outside, ground, Kind::PropertySale);
        let s = &mut self.estate.housing[id].sales;
        s.loan = lent;
        s.price = price;
    }

    /// The quarter of block `bid` whose materials are being ordered is paid
    /// for. False when the estate has no money for it: the load is not
    /// ordered today. (Any other building: true.)
    pub(in crate::world) fn housing_pays(&mut self, bid: BuildingId) -> bool {
        let Some((id, e, p)) = self.housing_of(bid) else { return true };
        let Some(c) = self.buildings[bid].construction.as_ref() else { return true };
        let quarter = c.deliveries.min(Construction::DELIVERIES - 1) + 1;
        let (i, paid) = (p.no as usize - 1, e.blocks[p.no as usize - 1].paid);
        if paid >= quarter {
            return true;
        }
        let due = self.housing_block_cost(&e.design) * (quarter - paid) as f64 / Construction::DELIVERIES as f64;
        let day = self.clock.day() as u32;
        if e.sales.money < due - 1.0 {
            let retry = self.clock.tick + 720;
            if let Some(c) = self.buildings[bid].construction.as_mut() {
                c.retry_at = retry;
            }
            let s = &mut self.estate.housing[id].sales;
            s.short_since = s.short_since.or(Some(day));
            return false;
        }
        let due = due.min(e.sales.money);
        self.transfer64(Account::Housing(id), Account::Outside, due, Kind::Building);
        let e = &mut self.estate.housing[id];
        e.blocks[i].paid = quarter;
        e.sales.short_since = None;
        true
    }

    /// The account holds enough to start, or to go on with, what stands
    /// unfinished up to the phase it is at.
    pub(super) fn housing_can_start(&self, e: &HousingEstate) -> bool {
        let share = if e.state == HousingState::Stopped { AGAIN_SHARE } else { START_SHARE };
        e.sales.money >= self.housing_cost_left(e, e.phase) * share
    }

    /// `sum` from the account of estate `id` to those it owes: what the city
    /// put in first, then the bank. What is left of it stays.
    fn pay_back(&mut self, id: HousingId, sum: f64) -> f64 {
        let e = &self.estate.housing[id];
        let (city, name, account) = (sum.min(e.sales.city), e.name.clone(), Account::Housing(id));
        let bank = (sum - city).min(e.sales.loan);
        if city > 0.0 {
            self.pay_city(account, Flow::Housing, city as f32, Some(Item::Named(name)));
            self.estate.housing[id].sales.city -= city;
        }
        if bank > 0.0 {
            self.transfer64(account, Account::Outside, bank, Kind::Loan);
            self.estate.housing[id].sales.loan -= bank;
        }
        sum - city - bank
    }

    /// Money an estate no longer needs goes to those it owes, the rest to the
    /// developer once the last block stands.
    pub(super) fn settle_housing_books(&mut self, id: HousingId) {
        let Some(e) = self.estate.housing.get(id) else { return };
        let (spare, dev) = (e.sales.money - self.housing_cost_left(e, u8::MAX), e.developer);
        if spare < 1.0 {
            return;
        }
        let rest = self.pay_back(id, spare);
        if rest > 0.0 && self.estate.housing[id].state == HousingState::Finished {
            let to = dev.filter(|o| self.estate.owners.contains_key(*o)).map_or(Account::Outside, Account::Owner);
            self.transfer64(Account::Housing(id), to, rest, Kind::Dividend);
        }
    }

    // ── selling ────────────────────────────────────────────────────────────

    /// The day's sales: whoever looks for a home takes one of those that
    /// stand free in town or one of an estate's, by how many each has on
    /// offer; an estate's draw the more the lower its price and the better
    /// its name.
    pub(super) fn sell_homes(&mut self) {
        // Whoever moved into a finished block without waiting for it has
        // bought there too.
        let caught: Vec<(HousingId, u32)> = self.estate.housing.iter().map(|(id, e)| (id, self.housing_lived_in(e).1.saturating_sub(e.sales.sold))).filter(|x| x.1 > 0).collect();
        for (id, n) in caught {
            self.sell(id, n, 0);
        }
        let offers: Vec<(HousingId, u32, f32)> = self
            .estate
            .housing
            .iter()
            .map(|(id, e)| {
                let pull = (self.home_worth(e) / e.sales.price.max(1.0)).powi(2) * self.trust_in(e);
                let offer = self.homes_on_offer(e);
                (id, offer, offer as f32 * NEW_HOME * pull)
            })
            .filter(|x| x.1 > 0)
            .collect();
        let all: f32 = offers.iter().map(|x| x.2).sum();
        if offers.is_empty() {
            return;
        }
        // What stands free or goes up here is no other home to choose.
        let own = |f: fn(&World, &HousingEstate) -> u32| offers.iter().map(|x| x.1.min(f(self, &self.estate.housing[x.0]))).sum::<u32>();
        let others = self.economy.homes_open().saturating_sub(own(|w, e| { let (homes, lived) = w.housing_lived_in(e); homes.saturating_sub(lived) }));
        let buyers = self.home_seekers(own(World::homes_counted)) * all / (all + others as f32).max(1.0);
        let day = self.clock.day();
        for (id, offer, weight) in offers {
            let e = &mut self.estate.housing[id];
            let n = (buyers * weight / all.max(1.0) + e.sales.part).min(offer as f32);
            e.sales.part = n.fract();
            let n = n as u32;
            e.sales.pace += (n as f32 - e.sales.pace) * 0.3;
            // Slow sales bring the price down, a line at the sales office up.
            let phase = e.blocks.iter().filter(|b| b.phase == e.phase).count() as f32 * e.design.homes() as f32;
            let want = (phase / PHASE_DAYS).min(offer as f32);
            let step = if e.sales.pace < want * 0.6 { -PRICE_STEP } else if e.sales.pace > want { PRICE_STEP } else { 0.0 };
            let worth = self.home_worth(&self.estate.housing[id]);
            let s = &mut self.estate.housing[id].sales;
            s.price = (s.price + worth * step).clamp(worth * PRICE_RANGE.0, worth * PRICE_RANGE.1);
            // (One home a day goes to a family of the town now and then.)
            let draw = hash01(self.estate.housing[id].design.seed, day, 0x70F4);
            self.sell(id, n, (n as f32 * FROM_TOWN + draw) as usize);
        }
    }

    /// A home in an estate that somebody out of town has bought and nobody
    /// lives in yet, for a household with `income` that has just come to town
    /// and would have taken `home`: as good a home, in the block with the
    /// most of them dark.
    pub(in crate::world) fn bought_home(&self, home: BuildingId, income: f32) -> Option<BuildingId> {
        let tier = self.buildings.get(home)?.tier;
        let bought = |e: &&HousingEstate| e.design.tier == tier && e.sales.sold > self.housing_lived_in(e).1 + e.sales.buyers.len() as u32;
        let free = |b: &BuildingId| self.buildings.get(*b).filter(|b| self.offers_home(b)).map_or(0, |b| b.free_homes());
        let blocks = self.estate.housing.values().filter(bought).flat_map(|e| e.blocks.iter().filter_map(|b| b.building));
        blocks.filter(|b| free(b) > 0 && self.rent_felt(None, *b) <= income * AFFORDABLE_SHARE).max_by(|a, b| free(a).cmp(&free(b)).then(b.cmp(a)))
    }

    /// Homes of `e` that `homes_wanted` takes for homes the town has: in the
    /// blocks that go up and those that stand.
    fn homes_counted(&self, e: &HousingEstate) -> u32 {
        e.blocks.iter().filter_map(|b| self.buildings.get(b.building?)).filter(|b| b.construction.as_ref().is_none_or(|c| !c.held)).map(|b| if b.operating() { (b.homes as u32).saturating_sub(b.households.len() as u32) } else { b.planned_capacity().0 as u32 }).sum()
    }

    /// `n` homes of estate `id` sold at today's price, up to `families` of
    /// them to households of the town, who put down their share from their
    /// purse and wait for the keys if no home there is finished; the banks
    /// pay the rest at once. Out of each home its part of what the estate owes
    /// is paid back, so money put in to build with stays for that.
    fn sell(&mut self, id: HousingId, n: u32, families: usize) {
        if n == 0 {
            return;
        }
        let e = &self.estate.housing[id];
        let (price, name) = (e.sales.price as f64, e.name.clone());
        let room = WAITING_MOST.saturating_sub(e.sales.buyers.len()).min(families);
        let account = Account::Housing(id);
        let mut from_town = 0.0;
        for h in self.home_buyers(id, room) {
            let put = (price * LAND_DEPOSIT).min(self.households[h].money as f64 * 0.5);
            from_town += self.transfer64(Account::Household(h), account, put, Kind::PropertySale);
            self.tell_household(h, 0.05, &format!("We bought a home in {name}. {} down, the bank has the rest.", crate::fmt::money(put)));
            self.estate.housing[id].sales.buyers.push(h);
        }
        self.transfer64(Account::Outside, account, price * n as f64 - from_town, Kind::PropertySale);
        let e = &self.estate.housing[id];
        let part = n as f64 / e.homes_left().saturating_sub(e.sales.sold).max(n) as f64;
        self.pay_back(id, ((e.sales.city + e.sales.loan) * part).min(price * n as f64));
        self.estate.housing[id].sales.sold += n;
        self.hand_over_keys(id);
    }

    /// Up to `n` households of the town that buy a home in estate `id` off
    /// the plan: they have a home now, a deposit in the purse and no other
    /// home on order.
    fn home_buyers(&self, id: HousingId, n: usize) -> Vec<HouseholdId> {
        if n == 0 {
            return Vec::new();
        }
        let e = &self.estate.housing[id];
        let deposit = (e.sales.price as f64 * LAND_DEPOSIT) as f32;
        let waiting: std::collections::BTreeSet<HouseholdId> = self.estate.housing.values().flat_map(|e| e.sales.buyers.iter().copied()).collect();
        let day = self.clock.day();
        let own: std::collections::BTreeSet<BuildingId> = e.blocks.iter().filter_map(|b| b.building).collect();
        let mut all: Vec<(u64, HouseholdId)> = self
            .households
            .iter()
            .filter(|(h, x)| x.money >= deposit && x.home.is_some_and(|b| !own.contains(&b)) && !waiting.contains(h))
            .map(|(h, _)| (crate::hash::mix(slotmap::Key::data(&h).as_ffi() ^ e.design.seed, day), h))
            .collect();
        all.sort_unstable();
        all.into_iter().take(n).map(|x| x.1).collect()
    }

    /// Every grown-up of a household hears `text`; everybody's mood moves.
    fn tell_household(&mut self, h: HouseholdId, mood: f32, text: &str) {
        let tick = self.clock.tick;
        for m in self.households.get(h).map(|h| h.members.clone()).unwrap_or_default() {
            let Some(c) = self.citizens.get_mut(m) else { continue };
            c.mood = (c.mood + mood).clamp(0.0, 1.0);
            if c.age >= crate::citizens::ADULT_AGE {
                c.remember(tick, text.to_string());
            }
        }
    }

    /// Block `bid` stands: its homes belong to those who bought them now,
    /// and the families of the town who waited get their keys.
    pub(in crate::world) fn housing_block_opens(&mut self, bid: BuildingId) {
        let Some((id, _, _)) = self.housing_of(bid) else { return };
        if let Some(o) = self.buildings[bid].plot.owner.take().and_then(|o| self.estate.owners.get_mut(o)) {
            o.properties.retain(|p| *p != bid);
        }
        self.hand_over_keys(id);
        self.step_housing(id);
    }

    /// The families of the town who bought in estate `id` move into what
    /// stands finished there. The homes are sold in the order they are built:
    /// whoever bought after the finished blocks were sold out waits.
    fn hand_over_keys(&mut self, id: HousingId) {
        let e = &self.estate.housing[id];
        let before_them = (e.sales.sold as usize).saturating_sub(e.sales.buyers.len());
        let mut theirs = (self.housing_lived_in(e).0 as usize).saturating_sub(before_them);
        for bid in e.blocks.iter().filter_map(|b| b.building).collect::<Vec<_>>() {
            let room = self.buildings.get(bid).filter(|b| self.offers_home(b)).map_or(0, |b| b.free_homes() as usize).min(theirs);
            let buyers = &mut self.estate.housing[id].sales.buyers;
            let families: Vec<HouseholdId> = buyers.drain(..room.min(buyers.len())).collect();
            theirs -= families.len();
            for h in families {
                if self.households.contains_key(h) {
                    self.move_household(h, bid, "We got the keys at last: {} is home.");
                    self.tell_household(h, 0.15, "Our own front door. No more landlord.");
                }
            }
        }
    }

    // ── when it goes wrong ─────────────────────────────────────────────────

    /// Nobody pays the crews of estate `id` any more: they go, and every
    /// site of it stands as it is.
    pub(super) fn stop_housing(&mut self, id: HousingId) {
        let day = self.clock.day() as u32;
        let Some(e) = self.estate.housing.get_mut(id).filter(|e| !matches!(e.state, HousingState::Stopped | HousingState::Finished)) else { return };
        e.state = HousingState::Stopped;
        e.sales.stopped_day = day;
        e.sales.short_since = None;
        e.sales.stops = e.sales.stops.saturating_add(1);
        let sites: Vec<BuildingId> = e.blocks.iter().filter_map(|b| b.building).collect();
        for bid in sites {
            self.release_builders(bid);
            self.hold_site(bid, true);
        }
        let e = &self.estate.housing[id];
        let (text, pos) = (format!("Work stops at {}: {} of {} homes sold, and {} has run out of money", e.name, e.sales.sold.min(e.homes_left()), e.homes_left(), e.firm), e.center());
        let buyers = e.sales.buyers.clone();
        let story = format!("The cranes at {} stand still. {} has no money left, and ours is in it.", e.name, e.firm);
        self.estate.housing_log.stopped += 1;
        self.skyline.push_news(self.clock.tick, text, pos, None);
        for h in buyers {
            self.tell_household(h, -0.15, &story);
        }
    }

    /// The families who have paid for a home on a site that stands still:
    /// every day of it wears on them, and every few days they say so.
    pub(super) fn wait_for_homes(&mut self) {
        let day = self.clock.day() as u32;
        let ids: Vec<HousingId> = self.estate.housing.keys().collect();
        for id in ids {
            let households = &self.households;
            let e = &mut self.estate.housing[id];
            e.sales.buyers.retain(|h| households.contains_key(*h));
            if e.state != HousingState::Stopped {
                continue;
            }
            let days = day.saturating_sub(e.sales.stopped_day);
            let (buyers, name) = (e.sales.buyers.clone(), e.name.clone());
            let story = format!("{days} days and nobody has touched {name}. We paid for a home there.");
            for h in buyers {
                if days % 5 == 4 {
                    self.tell_household(h, -0.03, &story);
                } else {
                    self.sadden_household(h, 0.03);
                }
            }
        }
    }

    fn sadden_household(&mut self, h: HouseholdId, by: f32) {
        for m in self.households.get(h).map(|h| h.members.clone()).unwrap_or_default() {
            if let Some(c) = self.citizens.get_mut(m) {
                c.mood = (c.mood - by).max(0.0);
            }
        }
    }

    /// The sites of estate `id` that stand unfinished go on.
    pub(super) fn resume_housing(&mut self, id: HousingId, text: String) {
        let Some(e) = self.estate.housing.get_mut(id) else { return };
        e.state = HousingState::Building;
        e.sales.short_since = None;
        let (pos, name, buyers) = (e.center(), e.name.clone(), e.sales.buyers.clone());
        self.estate.housing_log.resumed += 1;
        self.release_phase(id);
        self.skyline.push_news(self.clock.tick, text, pos, None);
        for h in buyers {
            self.tell_household(h, 0.1, &format!("They are building at {name} again. Our home comes after all."));
        }
    }

    /// Another developer takes over a site that has stood still long enough:
    /// a tower developer that can pay the banks a part of what was sunk into
    /// it and finish the phase out of its own money, once the town wants the
    /// homes again.
    pub(super) fn sell_stopped_housing(&mut self, id: HousingId) -> bool {
        let e = &self.estate.housing[id];
        if (self.clock.day() as u32) < e.sales.stopped_day + TAKEOVER_DAYS {
            return false;
        }
        if !self.first_phase_wanted(self.homes_on_offer(e)) {
            return false;
        }
        let left = self.housing_cost_left(e, e.phase);
        let sunk = e.sales.ground + self.housing_block_cost(&e.design) * e.blocks.iter().map(|b| b.paid as f64).sum::<f64>() / Construction::DELIVERIES as f64;
        let price = sunk * TAKEOVER_SHARE;
        let Some(dev) = (0..self.skyline.developers.len()).filter(|d| self.skyline.developers[*d].capital >= price + left).max_by(|a, b| self.skyline.developers[*a].capital.total_cmp(&self.skyline.developers[*b].capital).then(b.cmp(a))) else { return false };
        let (old, name) = (e.firm.clone(), e.name.clone());
        let blocks: Vec<BuildingId> = e.blocks.iter().filter_map(|b| b.building).filter(|b| self.buildings.get(*b).is_some_and(|b| b.construction.is_some())).collect();
        let owner = self.tower_owner(dev);
        let new = self.skyline.developers[dev].name.clone();
        self.transfer64(Account::Tower(dev as u16), Account::Outside, price, Kind::PropertySale);
        self.transfer64(Account::Tower(dev as u16), Account::Housing(id), left, Kind::Investment);
        for b in blocks {
            self.give_to(b, owner, 0.0);
        }
        let e = &mut self.estate.housing[id];
        e.developer = Some(owner);
        e.before = Some(old.clone());
        e.firm = new.clone();
        e.sales.loan = 0.0;
        self.estate.housing_log.taken_over += 1;
        self.note_owner(owner, format!("took over {name}, unfinished, from {old}"));
        self.resume_housing(id, format!("{new} takes over {name} from {old} for {}: the cranes turn again", crate::fmt::money(price)));
        true
    }

    // ── the city steps in ──────────────────────────────────────────────────

    /// What the city puts down to have estate `id` finished: its share, as
    /// in every buy-out, of what is still to build; the bank carries the
    /// rest. `None` while the estate builds by itself or stands.
    pub fn housing_finish_price(&self, id: HousingId) -> Option<f64> {
        let e = self.estate.housing.get(id).filter(|e| e.state == HousingState::Stopped)?;
        Some(((self.housing_cost_left(e, u8::MAX) - e.sales.money).max(0.0) * LAND_DEPOSIT).round())
    }

    /// The city pays for the rest of a stopped estate. What its homes still
    /// sell for comes back to the treasury first.
    pub fn finish_housing_by_city(&mut self, id: HousingId) -> Result<String, String> {
        let price = self.housing_finish_price(id).ok_or("nothing stands still there")?;
        let name = self.estate.housing[id].name.clone();
        if let Some(why) = self.cannot_pay(&format!("finished {name}"), price as f32, &[]) {
            return Err(why);
        }
        let account = Account::Housing(id);
        let e = &self.estate.housing[id];
        let need = (self.housing_cost_left(e, u8::MAX) - e.sales.money).max(0.0);
        self.city_pays(account, Flow::Housing, price as f32, Some(Item::Named(name.clone())));
        let lent = self.transfer64(Account::Outside, account, need - price, Kind::Credit);
        let e = &mut self.estate.housing[id];
        e.sales.city += price;
        e.sales.loan += lent;
        self.estate.housing_log.city_finished += 1;
        self.resume_housing(id, format!("The city pays to finish {name}: the cranes turn again"));
        Ok(format!("{name}: the city pays {} and the builders come back", crate::fmt::money(price)))
    }

    /// The blocks of estate `id` that would come down: the unfinished ones,
    /// and the finished ones where nobody lives.
    fn housing_ruins(&self, id: HousingId) -> Vec<BuildingId> {
        self.estate.housing.get(id).map_or(Vec::new(), |e| e.blocks.iter().filter_map(|b| b.building).filter(|b| self.buildings.get(*b).is_some_and(|b| b.households.is_empty() && b.demolition.is_none())).collect())
    }

    /// What the city puts down to pull down what stands unfinished or empty
    /// of estate `id`: its share of the ground and of what was built, and
    /// what the families of the town who still wait for a home had put down.
    /// `None` unless the site stands still or the estate empty.
    pub fn housing_clear_price(&self, id: HousingId) -> Option<f64> {
        let e = self.estate.housing.get(id).filter(|e| e.state == HousingState::Stopped || self.housing_stands_empty(e))?;
        let ruins = self.housing_ruins(id);
        if ruins.is_empty() {
            return None;
        }
        let built: f64 = e.blocks.iter().filter(|b| b.building.is_some_and(|b| ruins.contains(&b))).map(|b| b.paid as f64).sum::<f64>() / Construction::DELIVERIES as f64;
        let ground = e.sales.ground * ruins.len() as f64 / e.blocks.len() as f64;
        Some(((ground + built * self.housing_block_cost(&e.design)) * LAND_DEPOSIT + self.housing_refund(e) * e.sales.buyers.len() as f64).round())
    }

    /// What a family that waits gets back.
    fn housing_refund(&self, e: &HousingEstate) -> f64 {
        e.sales.price as f64 * LAND_DEPOSIT
    }

    /// `families` who waited for a home in estate `id` get their money back:
    /// from the city where it pulls the blocks down (`by_city`, the refunds
    /// are in its price), else from the estate as long as it has any, then
    /// from the bank that carried their mortgages. Returns what it came to.
    fn pay_buyers_back(&mut self, id: HousingId, families: Vec<HouseholdId>, by_city: bool) -> f64 {
        let e = &self.estate.housing[id];
        let (refund, name) = (self.housing_refund(e), e.name.clone());
        let what = if by_city { format!("The city pulls down {name}.") } else { format!("The rest of {name} will never be built.") };
        let story = format!("{what} No home for us there, but we got our money back.");
        let all = refund * families.len() as f64;
        for h in families {
            let purse = Account::Household(h);
            if by_city {
                self.city_pays(purse, Flow::Housing, refund as f32, Some(Item::Named(name.clone())));
            } else {
                let own = refund.min(self.estate.housing[id].sales.money.max(0.0));
                self.transfer64(Account::Housing(id), purse, own, Kind::PropertySale);
                self.transfer64(Account::Outside, purse, refund - own, Kind::PropertySale);
            }
            self.tell_household(h, 0.05, &story);
        }
        all
    }

    /// Nothing more is built at estate `id`: whoever still waits for a home
    /// that was never built there gets their money back. The homes are sold
    /// in the order they are built: the last to buy have none.
    pub(super) fn settle_with_buyers(&mut self, id: HousingId) {
        let e = &mut self.estate.housing[id];
        let (left, s) = (e.homes_left(), &mut e.sales);
        let before_them = s.sold.saturating_sub(s.buyers.len() as u32);
        let theirs = (left.saturating_sub(before_them) as usize).min(s.buyers.len());
        let without = s.buyers.split_off(theirs);
        s.sold = s.sold.min(left);
        self.pay_buyers_back(id, without, false);
    }

    /// The city pulls down what stands unfinished or empty of estate `id`;
    /// the families who wait get their money back, and the plots go back to
    /// the market. The blocks people live in stay, an estate finished with
    /// what it has.
    pub fn pull_down_housing(&mut self, id: HousingId) -> Result<String, String> {
        let price = self.housing_clear_price(id).ok_or("nothing of it stands unfinished or empty")?;
        let name = self.estate.housing[id].name.clone();
        if let Some(why) = self.cannot_pay(&format!("demolition of {name}"), price as f32, &[]) {
            return Err(why);
        }
        let ruins = self.housing_ruins(id);
        let pos = self.estate.housing[id].center();
        let buyers = std::mem::take(&mut self.estate.housing[id].sales.buyers);
        let back = self.pay_buyers_back(id, buyers, true);
        self.city_pays(Account::Outside, Flow::Housing, (price - back) as f32, Some(Item::Named(name.clone())));
        let what = self.estate.housing[id].design.plan.count(ruins.len());
        for bid in ruins {
            self.release_builders(bid);
            self.demolish_with(bid, None, None);
            self.tag_demolition(bid, crate::buildings::DemolitionReason::Bulldozed);
        }
        // What is left of it stands finished.
        self.strike_lost_blocks(id);
        let day = self.clock.day() as u32;
        let e = &mut self.estate.housing[id];
        e.state = HousingState::Finished;
        e.finished_day = day;
        self.estate.housing_log.pulled_down += 1;
        self.skyline.push_news(self.clock.tick, format!("The city pulls down {what} of {name}"), pos, None);
        Ok(format!("{name}: {what} pulled down for {}", crate::fmt::money(price)))
    }
}
