//! [ledger] The door money moves by (`transfer`), the accounts behind it,
//! rent to the owners, and the checks that nothing leaks (`crate::bank`).

use super::*;
use crate::bank::{dollars, units, Account, Class, Kind, Mirror};
use crate::estate::{OwnerId, OwnerKind};

/// [ledger] Share of the rent an owner spends on upkeep (repairs, cleaning,
/// insurance, bought from out of town).
pub const RENT_UPKEEP: f32 = 0.30;
/// [ledger] Property tax: a share of the rent collected, to the treasury.
pub const PROPERTY_TAX: f32 = 0.10;
/// [ledger] What a resident investor or a residents' property company pays
/// the bank a day on a property bought with a mortgage, as a share of its
/// rent. With upkeep and tax it leaves the old investor's 45%
/// (`rich::INVEST_RENT_NET`).
pub const RENT_LOAN: f32 = 0.15;
/// [ledger] What an out-of-town owner (a developer) keeps in town before its
/// profit leaves, and [p1-sim] the independent landlords' pool before it
/// shares out the rest: about this many days of its rent roll.
pub const OUT_OF_TOWN_FLOAT: f64 = 20_000.0;
/// [ledger] Share of a residents' property company's day's net paid to its
/// founder's household; the rest stays in the company for the next deposit.
pub const COMPANY_DIVIDEND: f32 = 0.5;
/// [p1-sim] Savings a household has before it counts among the town's
/// small landlords, who share the independent landlords' surplus.
pub const LANDLORD_SAVINGS: f32 = 5_000.0;
/// [r15-money] Share a day of the independent landlords' capital (over the
/// float and the day's rent profit: the price of buildings they sold) the
/// town's savers draw; the rest stays to build with.
pub const LANDLORD_DRAW: f64 = 0.02;

impl World {
    // ── accounts ─────────────────────────────────────────────────────────

    /// The account an owner's money is in: a household or person's own
    /// purse for residents and billionaires, the owner record for the rest.
    pub fn owner_account(&self, oid: OwnerId) -> Account {
        match self.estate.owners.get(oid).map(|o| &o.kind) {
            Some(OwnerKind::Household { household }) => Account::Household(*household),
            Some(OwnerKind::Person { citizen } | OwnerKind::Elite { citizen }) => self.purse_of(*citizen),
            _ => Account::Owner(oid),
        }
    }

    // ── [r37-people] (audit #13) what a person has ──────────────────────

    /// The purse `c` lives from: their household's money, or their own
    /// pocket when they have no household. May be below zero (a debt).
    pub fn purse_money(&self, c: &Citizen) -> f32 {
        c.household.and_then(|h| self.households.get(h)).map_or(c.savings, |h| h.money)
    }

    /// What `c` could spend now (a trip, a night away, a stake in a
    /// business): the household's purse and their pocket, neither counted
    /// below zero. The one answer for every "can they afford it".
    pub fn spendable(&self, c: &Citizen) -> f32 {
        let pocket = if c.household.is_some_and(|h| self.households.contains_key(h)) { c.savings.max(0.0) } else { 0.0 };
        self.purse_money(c).max(0.0) + pocket
    }

    /// What `c` owes: the purse in the red and their pocket in the red.
    /// Pockets go back to the purse at midnight and are drawn again only
    /// from a positive purse, so a household in debt shows its debt here,
    /// not as a pocket of 0.
    pub fn debt_of(&self, c: &Citizen) -> f32 {
        let pocket = if c.household.is_some_and(|h| self.households.contains_key(h)) { (-c.savings).max(0.0) } else { 0.0 };
        (-self.purse_money(c)).max(0.0) + pocket
    }

    /// `c` is in debt ([`debt_of`](Self::debt_of) above zero).
    pub fn in_debt(&self, c: &Citizen) -> bool {
        self.debt_of(c) > 0.0
    }

    /// Where `cid` pays from and is paid into: the household's purse, or
    /// their own pocket when they have no household.
    pub fn purse_of(&self, cid: CitizenId) -> Account {
        match self.citizens.get(cid).and_then(|c| c.household).filter(|h| self.households.contains_key(*h)) {
            Some(h) => Account::Household(h),
            None => Account::Person(cid),
        }
    }

    /// Who the rent of `bid` goes to: its owner's account, or the
    /// independent landlords when no owner record holds it.
    /// [r25-viewdeck] Does the city own and run `bid`: a structure of its
    /// own (a ferry terminal, a service, a civic building) with no owner
    /// record? Rent from units let in it is the city's.
    pub fn city_owns(&self, bid: BuildingId) -> bool {
        self.buildings.get(bid).is_some_and(|b| b.plot.owner.is_none() && (b.port.is_some() || b.service.is_some() || b.land_use == LandUse::Civic))
    }

    pub fn landlord_of(&self, bid: BuildingId) -> Account {
        match self.buildings.get(bid).and_then(|b| b.plot.owner).filter(|o| self.estate.owners.contains_key(*o)) {
            Some(o) => self.owner_account(o),
            None => Account::Landlords,
        }
    }

    /// An account's class, resolved like the door resolves it.
    pub fn account_class(&self, a: Account) -> Class {
        match a {
            Account::Outside => Class::Outside,
            Account::Treasury => Class::City,
            Account::Landlords => Class::Landlords,
            Account::Airline => Class::Airline,
            Account::Household(_) => Class::Household,
            Account::Person(_) => Class::Person,
            Account::Business(_) => Class::Business,
            Account::Tourist(_) => Class::Tourist,
            Account::Tower(_) | Account::Housing(_) => Class::Company,
            Account::Owner(o) => match self.estate.owners.get(o).map(|o| &o.kind) {
                Some(OwnerKind::MegaCorp { .. }) => Class::Corp,
                Some(OwnerKind::University { .. }) => Class::University,
                _ => Class::Company,
            },
        }
    }

    /// The field the rest of the sim reads an account's money from, or
    /// `None` when its holder is gone.
    pub(in crate::world) fn mirror(&self, a: Account) -> Option<Mirror> {
        Some(match a {
            Account::Outside | Account::Landlords => Mirror::None,
            Account::Treasury => Mirror::F32(self.economy.treasury),
            Account::Airline => Mirror::F32(self.air.company.money),
            Account::Household(h) => Mirror::F32(self.households.get(h)?.money),
            Account::Person(c) => Mirror::F32(self.citizens.get(c)?.savings),
            Account::Business(b) => Mirror::F32(self.buildings.get(b)?.business()?.money),
            Account::Tourist(t) => Mirror::F32(self.tourism.tourists.get(t)?.money),
            Account::Tower(i) => Mirror::F64(self.skyline.developers.get(i as usize)?.capital),
            Account::Housing(h) => Mirror::F64(self.estate.housing.get(h)?.sales.money),
            Account::Owner(o) => {
                let ow = self.estate.owners.get(o)?;
                match ow.kind {
                    OwnerKind::MegaCorp { .. } => Mirror::F64(self.corps.corps.iter().find(|c| c.owner == o)?.cash),
                    OwnerKind::University { .. } => Mirror::F64(self.corps.campuses.iter().find(|c| c.owner == o)?.funds),
                    _ => Mirror::F64(ow.money),
                }
            }
        })
    }

    /// Write an account's balance back into its field.
    fn write_mirror(&mut self, a: Account) {
        let d = self.economy.bank.balance(a);
        match a {
            Account::Outside | Account::Landlords => {}
            Account::Treasury => self.economy.treasury = d as f32,
            Account::Airline => self.air.company.money = d as f32,
            Account::Household(h) => {
                if let Some(h) = self.households.get_mut(h) {
                    h.money = d as f32;
                }
            }
            Account::Person(c) => {
                if let Some(c) = self.citizens.get_mut(c) {
                    c.savings = d as f32;
                }
            }
            Account::Business(b) => {
                if let Some(z) = self.buildings.get_mut(b).and_then(|b| b.business_mut()) {
                    z.money = d as f32;
                }
            }
            Account::Tourist(t) => {
                if let Some(t) = self.tourism.tourists.get_mut(t) {
                    t.money = d as f32;
                }
            }
            Account::Tower(i) => {
                if let Some(t) = self.skyline.developers.get_mut(i as usize) {
                    t.capital = d;
                }
            }
            Account::Housing(h) => {
                if let Some(e) = self.estate.housing.get_mut(h) {
                    e.sales.money = d;
                }
            }
            Account::Owner(o) => {
                let kind = self.estate.owners.get(o).map(|o| o.kind.clone());
                match kind {
                    Some(OwnerKind::MegaCorp { .. }) => {
                        if let Some(c) = self.corps.corps.iter_mut().find(|c| c.owner == o) {
                            c.cash = d;
                        }
                    }
                    Some(OwnerKind::University { .. }) => {
                        if let Some(c) = self.corps.campuses.iter_mut().find(|c| c.owner == o) {
                            c.funds = d;
                        }
                    }
                    Some(_) => self.estate.owners[o].money = d,
                    None => {}
                }
            }
        }
    }

    /// The account as the door uses it: owner records of residents turned
    /// into their purse, a gone holder into the outside world, and its
    /// entry in step with its mirror.
    fn settle_account(&mut self, a: Account) -> (Account, Class) {
        let (a, class) = self.sync_account(a);
        // The field shows the booked balance exactly from here on.
        if self.mirror(a).is_some_and(|m| !m.shows(self.economy.bank.balance_units(a))) {
            self.write_mirror(a);
        }
        (a, class)
    }

    /// `settle_account` with the money field left as it is.
    fn sync_account(&mut self, a: Account) -> (Account, Class) {
        let a = match a {
            Account::Owner(o) => self.owner_account(o),
            Account::Person(c) if !self.citizens.contains_key(c) => Account::Outside,
            a => a,
        };
        let Some(m) = self.mirror(a) else {
            self.economy.bank.orphans += 1;
            return (Account::Outside, Class::Outside);
        };
        let class = self.account_class(a);
        self.economy.bank.sync(a, class, m);
        (a, class)
    }

    // ── the door ─────────────────────────────────────────────────────────

    /// Move `amount` dollars from `from` to `to`, booked under `kind`. The
    /// one way money changes hands in the sim: the same amount leaves one
    /// balance and arrives on the other, so nothing is made or lost (a
    /// negative amount moves the other way). Balances may go below zero
    /// (debts, overdrafts), as they always could. Returns what moved.
    pub fn transfer(&mut self, from: Account, to: Account, amount: f32, kind: Kind) -> f32 {
        self.transfer_units(from, to, units(amount as f64), kind) as f32
    }

    /// `transfer` of an `f64` amount (property prices, corporate cash).
    pub fn transfer64(&mut self, from: Account, to: Account, amount: f64, kind: Kind) -> f64 {
        self.transfer_units(from, to, units(amount), kind)
    }

    fn transfer_units(&mut self, from: Account, to: Account, u: i64, kind: Kind) -> f64 {
        if u == 0 {
            return 0.0;
        }
        let (from, to, u) = if u < 0 { (to, from, -u) } else { (from, to, u) };
        let f = self.settle_account(from);
        let t = self.settle_account(to);
        if f.0 == t.0 {
            return 0.0;
        }
        match kind {
            // The treasury's own flows keep the Economy window's ledger.
            Kind::Flow(flow) if t.0 == Account::Treasury => self.economy.credit_from(f.0, f.1, flow, dollars(u) as f32),
            Kind::Flow(flow) if f.0 == Account::Treasury => self.economy.credit_from(t.0, t.1, flow, -dollars(u) as f32),
            _ => self.economy.bank.post(f, t, u, kind),
        }
        self.write_mirror(f.0);
        self.write_mirror(t.0);
        dollars(u)
    }

    /// Someone in town pays the treasury under `flow` (a fare, a fine, a
    /// fee), itemised for the Economy window like `Economy::credit_item`.
    pub fn pay_city(&mut self, from: Account, flow: Flow, amount: f32, item: Option<crate::economy::Item>) -> f32 {
        let paid = self.transfer(from, Account::Treasury, amount, Kind::Flow(flow));
        if let Some(item) = item {
            if paid != 0.0 {
                self.economy.ledger.post_item(flow, item, paid);
            }
        }
        paid
    }

    /// The treasury pays someone in town under `flow` (a gift, a refund).
    pub fn city_pays(&mut self, to: Account, flow: Flow, amount: f32, item: Option<crate::economy::Item>) -> f32 {
        let paid = self.transfer(Account::Treasury, to, amount, Kind::Flow(flow));
        if let Some(item) = item {
            if paid != 0.0 {
                self.economy.ledger.post_item(flow, item, -paid);
            }
        }
        paid
    }

    /// [ledger] Money the player gives the city (a grant, the dev console):
    /// from outside, booked as such.
    pub fn grant_treasury(&mut self, amount: f32) {
        self.transfer(Account::Outside, Account::Treasury, amount, Kind::Grants);
    }

    /// A business's account, when the building has one.
    pub fn business_account(&self, bid: BuildingId) -> Option<Account> {
        self.buildings.get(bid)?.business().map(|_| Account::Business(bid))
    }

    /// [ledger] The business in `bid` is replaced by a new one (`fresh`):
    /// the old till is wound up (out of town) and the new one opens with
    /// the float it was made with (from outside).
    pub(in crate::world) fn replace_business(&mut self, bid: BuildingId, fresh: crate::market::Business) {
        self.set_business(bid, Some(fresh));
    }

    /// [ledger] Put `z` (or nothing) in `bid` in place of whatever business
    /// was there: the old account closes at its booked balance (its money
    /// leaves town), the new one opens at its float (from outside). Every
    /// place a building's business is swapped goes through here, so a new
    /// till is never read as money appearing in the old one.
    pub(in crate::world) fn set_business(&mut self, bid: BuildingId, z: Option<crate::market::Business>) {
        let a = Account::Business(bid);
        if self.economy.bank.has(a) {
            self.economy.bank.close(a, Class::Business);
        }
        let Some(b) = self.buildings.get_mut(bid) else { return };
        let fresh = z.is_some();
        // [r11-lot-memory] A trade that changes in a standing building is
        // remembered (its old sign painted over).
        let was = b.business().map(|o| (o.kind, b.name.clone()));
        let now = z.as_ref().map(|n| n.kind);
        b.put_business(z);
        if fresh {
            self.settle_account(a);
        }
        if let Some((was, name)) = was.filter(|(k, _)| Some(*k) != now) {
            self.remember_change(bid, None, was, name, now);
        }
    }

    // ── rent ─────────────────────────────────────────────────────────────

    /// [ledger] `payer` pays `amount` of rent (`Kind::Rent` for a home,
    /// `Kind::ShopRent` for a unit) for `bid` to its owner, and the owner
    /// pays out of it at once: upkeep (out of town), property tax (to the
    /// treasury) and, for residents and their companies, the mortgage. The
    /// rest is the owner's to keep or reinvest. Rent to oneself (an owner
    /// living in or running their own building) moves nothing but still
    /// carries its upkeep and tax.
    pub fn collect_rent(&mut self, payer: Account, bid: BuildingId, amount: f32, kind: Kind) {
        if amount <= 0.0 {
            return;
        }
        let owner = self.landlord_of(bid);
        self.transfer(payer, owner, amount, kind);
        self.transfer(owner, Account::Outside, amount * RENT_UPKEEP, Kind::Upkeep);
        self.pay_city(owner, Flow::PropertyTax, amount * PROPERTY_TAX, Some(crate::economy::Item::Building(bid)));
        let resident = match self.buildings.get(bid).and_then(|b| b.plot.owner).and_then(|o| self.estate.owners.get(o)) {
            Some(o) => matches!(o.kind, OwnerKind::Household { .. } | OwnerKind::Person { .. } | OwnerKind::Company { .. } | OwnerKind::Builder { .. }),
            None => false,
        };
        if resident {
            self.transfer(owner, Account::Outside, amount * RENT_LOAN, Kind::Loan);
        }
        if let Some(o) = self.buildings.get(bid).and_then(|b| b.plot.owner).and_then(|o| self.estate.owners.get_mut(o)) {
            o.rent_today += amount;
        }
    }

    /// [ledger] [tenants] A business's daily rent for its space: its floor
    /// area (`business_area`: its units, or the whole building when it is
    /// one business) at a share of a home's rent here per m², so by the
    /// building's tier, land value and state (`Building::rent`). A tenant
    /// always pays its building's owner; a building's own business pays
    /// unless it runs its own building (an owner record that is not a
    /// landlord: a firm, a founder, a corp). Nothing for what the city runs.
    pub fn shop_rent(&self, bid: BuildingId) -> f32 {
        let Some(b) = self.buildings.get(bid) else { return 0.0 };
        let Some(z) = &b.business() else { return 0.0 };
        if z.closed || b.land_use == LandUse::Civic || b.land_use == LandUse::Park || b.service.is_some() || b.city_parking || z.kind.market_role().public() {
            return 0.0;
        }
        let host = match b.unit_of {
            Some(h) => match self.buildings.get(h) {
                Some(h) => h,
                None => return 0.0,
            },
            None => b,
        };
        let landlord = b.is_tenant()
            || match host.plot.owner.and_then(|o| self.estate.owners.get(o)) {
                None => true,
                Some(o) => o.kind.lets(),
            };
        if !landlord {
            return 0.0;
        }
        self.business_area(bid) * host.rent / super::tenants::HOME_M2 * super::tenants::UNIT_RENT_SHARE
    }

    /// [ledger] Once a day after the rents: developers (out of town) send
    /// what they hold beyond a float home; residents' property companies pay
    /// their founders a dividend. Owners' day's rent rolls into yesterday's.
    /// [p1-sim] The independent landlords are townspeople: what their pool
    /// holds beyond the float, up to the last day's rent after upkeep and
    /// tax, is paid to the households with savings (`LANDLORD_SAVINGS`), in
    /// proportion to them, and stays in town. Past that it is the price of
    /// buildings they sold: [r15-money] kept in town as their capital (it
    /// used to go back out), building their own sites and drawn down by the
    /// savers a little a day (all of it at once would hand them ~$2M on a
    /// day the builders buy up unowned blocks, as in Harvey's day-62 city).
    pub(in crate::world) fn settle_owners(&mut self) {
        let landlords = self.economy.bank.balance(Account::Landlords);
        if landlords > OUT_OF_TOWN_FLOAT {
            let surplus = landlords - OUT_OF_TOWN_FLOAT;
            let rent_in: f64 = self.economy.bank.yesterday().map_or(0.0, |d| d.cells.iter().filter(|c| c.to == Class::Landlords && matches!(c.kind, Kind::Rent | Kind::ShopRent)).map(|c| c.dollars()).sum());
            let profit = (rent_in * (1.0 - RENT_UPKEEP - PROPERTY_TAX) as f64).min(surplus);
            let savers: Vec<(crate::citizens::HouseholdId, f64)> = self.households.iter().filter(|(_, h)| h.money >= LANDLORD_SAVINGS).map(|(id, h)| (id, h.money as f64)).collect();
            let total: f64 = savers.iter().map(|s| s.1).sum();
            if total > 0.0 && profit > 0.0 {
                for &(hid, money) in &savers {
                    self.transfer64(Account::Landlords, Account::Household(hid), profit * money / total, Kind::Dividend);
                }
            }
            // [r15-money] Past that it is the price of buildings they sold
            // (and what their sites did not spend): their capital, kept in
            // town. It builds the sites they will own (`site_payer`) and a
            // share a day is drawn by the savers (`LANDLORD_DRAW`).
            let rest = surplus - profit.max(0.0);
            if total > 0.0 && rest > 0.0 {
                let draw = rest * LANDLORD_DRAW;
                for (hid, money) in savers {
                    self.transfer64(Account::Landlords, Account::Household(hid), draw * money / total, Kind::Dividend);
                }
            }
        }
        let ids: Vec<OwnerId> = self.estate.owners.keys().collect();
        for oid in ids {
            let o = &self.estate.owners[oid];
            let (kind, money, rent) = (o.kind.clone(), o.money, o.rent_today);
            match kind {
                OwnerKind::Developer if money > OUT_OF_TOWN_FLOAT => {
                    self.transfer64(Account::Owner(oid), Account::Outside, money - OUT_OF_TOWN_FLOAT, Kind::Dividend);
                }
                // [companies] A builder pays its founder as a property
                // company does; one whose founder is gone keeps it all.
                OwnerKind::Builder { founder } if !self.citizens.contains_key(founder) => {}
                OwnerKind::Company { founder } | OwnerKind::Builder { founder } => {
                    let net = rent * (1.0 - RENT_UPKEEP - PROPERTY_TAX - RENT_LOAN) * COMPANY_DIVIDEND;
                    let pay = (net as f64).min(money.max(0.0)) as f32;
                    if pay > 0.0 {
                        let to = self.purse_of(founder);
                        self.transfer(Account::Owner(oid), to, pay, Kind::Dividend);
                        if let Some(o) = self.estate.owners.get_mut(oid) {
                            o.income_day = pay;
                            o.earned += pay as f64;
                        }
                    }
                }
                _ => {}
            }
            if let Some(o) = self.estate.owners.get_mut(oid) {
                o.rent_yesterday = std::mem::take(&mut o.rent_today);
            }
        }
    }

    /// [ledger] Who pays for the materials of a site: a developer, a
    /// residents' company or a builder out of its own money, anyone else's build is
    /// financed from out of town (as it always was).
    /// [r15-money] A site no owner record holds is the independent
    /// landlords' (they collect its rent once it opens): their pool pays for
    /// it while it holds more than its float, the bank out of town after.
    pub fn site_payer(&self, bid: BuildingId) -> Account {
        let Some(b) = self.buildings.get(bid) else { return Account::Outside };
        // [r19-civic] One of the city's own structures: the treasury paid
        // its price up front when it was placed; the builder is paid out of
        // that, never from the treasury a second time.
        if b.construction.as_ref().is_some_and(|c| c.civic.is_some()) {
            return Account::Outside;
        }
        // [r46-estates] A block of an estate is paid out of the estate's books.
        if let Some((id, ..)) = self.housing_of(bid) {
            return Account::Housing(id);
        }
        match b.plot.owner.and_then(|o| self.estate.owners.get(o).map(|x| (o, &x.kind))) {
            Some((o, OwnerKind::Developer | OwnerKind::Company { .. } | OwnerKind::Builder { .. })) => Account::Owner(o),
            None if b.plot.owner.is_none() && self.economy.bank.balance(Account::Landlords) > OUT_OF_TOWN_FLOAT => Account::Landlords,
            _ => Account::Outside,
        }
    }

    // ── checks ───────────────────────────────────────────────────────────

    /// [ledger] Bring every account in step: open the new ones, close the
    /// ones whose holder is gone (their money leaves town), book any mirror
    /// changed outside the door (`Kind::Untracked`). Returns the drifts
    /// found. Daily, and every tick under the debug check.
    pub fn reconcile_ledger(&mut self) -> usize {
        let before = self.economy.bank.untracked_moves;
        self.close_gone_accounts();
        for a in self.all_accounts() {
            self.settle_account(a);
        }
        (self.economy.bank.untracked_moves - before) as usize
    }

    fn close_gone_accounts(&mut self) {
        for a in self.economy.bank.keyed() {
            if self.mirror(a).is_none() {
                let class = self.account_class(a);
                self.economy.bank.close(a, class);
            }
        }
    }

    /// Every account the city has now.
    pub fn all_accounts(&self) -> Vec<Account> {
        let mut v = vec![Account::Treasury, Account::Airline];
        v.extend(self.households.keys().map(Account::Household));
        v.extend(self.citizens.keys().map(Account::Person));
        v.extend(self.buildings.iter().filter(|(_, b)| b.business().is_some()).map(|(id, _)| Account::Business(id)));
        v.extend(
            self.estate
                .owners
                .iter()
                .filter(|(_, o)| !matches!(o.kind, OwnerKind::Household { .. } | OwnerKind::Person { .. } | OwnerKind::Elite { .. }))
                .filter(|(id, _)| self.mirror(Account::Owner(*id)).is_some())
                .map(|(id, _)| Account::Owner(id)),
        );
        v.extend(self.tourism.tourists.keys().map(Account::Tourist));
        v.extend((0..self.skyline.developers.len()).map(|i| Account::Tower(i as u16)));
        v.extend(self.estate.housing.keys().map(Account::Housing));
        v
    }

    /// [ledger] On load (and for a new city): every balance read in from
    /// its money field. A save from before the ledger migrates here.
    pub(in crate::world) fn open_ledger(&mut self) {
        // Books already kept: reading them in is no move of today's.
        let today = self.loads_as_saved().then(|| self.economy.bank.today.clone());
        let bank = &mut self.economy.bank;
        bank.opened = false;
        bank.now = self.clock.tick;
        // The outside world is minus everything in town: the accounts not
        // saved are read in afresh below, each from outside.
        let s = bank.sum_units();
        *bank.outside_units_mut() -= s;
        // [r44-tidy] The fields stay as saved: one no money has moved
        // through yet is rounded to ledger units at its first move, as in
        // play.
        self.close_gone_accounts();
        for a in self.all_accounts() {
            self.sync_account(a);
        }
        if let Some(today) = today {
            self.economy.bank.today = today;
        }
        self.economy.bank.opened = true;
        self.economy.bank.check |= std::env::var_os("ND_LEDGER_CHECK").is_some();
    }

    /// [ledger] The sum of every balance and the outside world, in ledger
    /// units: zero unless something broke the door itself.
    pub fn ledger_sum(&self) -> i64 {
        self.economy.bank.sum_units()
    }

    /// [ledger] Midnight: reconcile, then close the day's totals.
    pub(in crate::world) fn close_ledger_day(&mut self) {
        self.reconcile_ledger();
        let day = self.clock.day().saturating_sub(1);
        self.economy.bank.roll(day);
    }

    /// [ledger] The debug check, after a tick: drifts reported once each.
    pub(in crate::world) fn check_ledger_tick(&mut self) {
        let n = self.reconcile_ledger();
        if n > 0 {
            let tick = self.clock.tick;
            let drifts: Vec<String> = self.economy.bank.drifts.iter().rev().take(n.min(5)).map(|d| format!("{} {:+.4} after {:?}", d.account, d.dollars, d.last_kind)).collect();
            eprintln!("[ledger] tick {tick}: {n} account(s) drifted outside the door: {}", drifts.join("; "));
        }
        let sum = self.ledger_sum();
        if sum != 0 {
            eprintln!("[ledger] tick {}: balances sum to {sum} units, not zero", self.clock.tick);
        }
    }
}
