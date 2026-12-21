//! Households day by day: income, rent, moving home, leaving town.

use super::*;
use crate::citizens::NoticeReason;

/// [r19-flagsS] (Harvey FL14b) A home this far above its street (m: about
/// three storeys of steps) is a hard climb: households that can afford
/// only cheap homes do not choose it while a flatter one is free.
pub const STEEP_HOME_CLIMB: f32 = 8.0;
/// [r19-flagsS] (FL14b) The rich take the higher half of the homes they can
/// choose from only where those stand this much apart in height (m).
pub const VIEW_SPREAD_M: f32 = 3.0;

/// [carlife] Days a car bought or sold is kept (or done without) before
/// its owner trades again.
pub(in crate::world) const WHEELS_HOLD_DAYS: u64 = 14;
/// [r7-citizen-story] Days a car may stand undriven before a poor owner sells it.
pub(in crate::world) const UNUSED_CAR_DAYS: u64 = 4;
/// [r19-midnight] Cars chosen at midnight bought per tick from 00:01
/// (`World::car_buys_due`): 200+ a night take about half an hour.
pub(in crate::world) const CAR_BUYS_PER_TICK: usize = 8;

impl World {
    /// [r37-people] (audit #10) A home anyone moving could take: a
    /// residential building that is open, has a free home, is no campus
    /// dorm and is not cut off from the walk grid. Every mover (the rent
    /// and debt moves, moving up, islanders, families near a school,
    /// workers near their job, artists, a friend's tip, corp staff) starts
    /// from this and keeps only its own ranking.
    pub fn offers_home(&self, b: &Building) -> bool {
        b.land_use == LandUse::Residential && b.operating() && b.free_homes() > 0 && b.annex.is_none() && !self.home_cut_off(b)
    }

    /// [r37-people] (audit #10) The day's rent of `bid` as household `hid`
    /// feels it: what it is charged (`rent_due`: a corp's staff and a
    /// campus's students pay less; the asking rent with no household) net
    /// of the district's rent support. The one reading of rent for moving
    /// and for strain.
    pub fn rent_felt(&self, hid: Option<HouseholdId>, bid: BuildingId) -> f32 {
        let Some(b) = self.buildings.get(bid) else { return 0.0 };
        let due = hid.map_or(b.rent, |h| self.rent_due(h, bid));
        if self.any_district_policy() {
            due * (1.0 - self.rent_support_of(bid))
        } else {
            due
        }
    }

    pub(in crate::world) fn daily_citizens(&mut self) {
        let cids: Vec<CitizenId> = self.citizens.keys().collect();
        for cid in cids {
            self.daily_citizen(cid);
        }
    }

    /// Once a day, per citizen: tax on the day's income, hunger days and
    /// what they do to mood. Four hungry days and they leave. Children left
    /// without a grown-up keep the home until the rent runs them out of
    /// money (`daily_household`), which is soon.
    pub(in crate::world) fn daily_citizen(&mut self, cid: CitizenId) {
        let tick = self.clock.tick;
        // [tax] Income tax at the rate of the home's tier: [r15-money] held
        // back from the pay by whoever pays it (`pay_earnings`, in the
        // household's pass just after).
        let cat = self.income_tax_category(cid);
        let rate = self.economy.taxes.rate(cat);
        let surcharge = self.economy.taxes.surcharge(cat);
        let Some(c) = self.citizens.get_mut(cid) else { return };
        // [r19-housing] Pensions rose (`PENSION`): retirees from an older
        // save draw the new rate.
        if c.stage() == LifeStage::Retiree && c.work.is_none() && (0.0..PENSION).contains(&c.income) {
            c.income = PENSION;
        }
        // [tax] A rate well over the standard is felt: a little mood a day,
        // and now and then a word about it.
        if surcharge > 0.02 && c.income > 0.0 {
            c.mood = (c.mood - surcharge * 0.25).max(0.0);
            if (tick / 1440 + super::key64(cid)) % 5 == 0 {
                let pct = rate * 100.0;
                c.remember(tick, format!("{pct:.0}% of my pay goes to the city now. Hard to get ahead."));
                self.concerns.said(tick, cid, c, crate::concerns::Concern::Other, (surcharge * 3.0).clamp(0.2, 0.7), "Taxes eat half the paycheque.");
            }
        }
        if c.satiety < 0.25 {
            c.hungry_days = c.hungry_days.saturating_add(1);
            c.mood = (c.mood - 0.1).max(0.0);
            // [concerns]
            let days = c.hungry_days;
            let text = if days > 1 { format!("Hungry for {days} days now. No proper meal.") } else { "Went to bed hungry.".to_string() };
            self.concerns.said(tick, cid, c, crate::concerns::Concern::Food, 0.3 + 0.15 * days as f32, text);
        } else {
            c.hungry_days = 0;
        }
        // [concerns] Grown-ups on gig money a day after arriving.
        if c.can_work() && c.work.is_none() && tick.saturating_sub(c.arrived_tick) > 1440 {
            self.concerns.said(tick, cid, c, crate::concerns::Concern::Jobs, 0.3, "Still no steady work. Gigs don't pay the bills.");
        }
        if c.hungry_days < 4 {
            return;
        }
        c.remember(tick, "Couldn't keep myself fed here. Leaving.".to_string());
        self.concerns.heard(cid, c, crate::concerns::Concern::Food, 0.9);
        self.emigrate(cid, crate::economy::LeaveReason::Hunger);
    }

    /// Everyone's daily earnings: wages, gig money or a pension.
    pub fn household_income(&self, hid: HouseholdId) -> f32 {
        self.households.get(hid).map_or(0.0, |h| h.members.iter().filter_map(|m| self.citizens.get(*m)).map(|c| c.income).sum())
    }

    /// Rent of the household's home over its income (infinite with no
    /// income), or `None` when it has no home.
    pub fn household_rent_share(&self, hid: HouseholdId) -> Option<f32> {
        let home = self.households.get(hid)?.home.filter(|b| self.buildings.contains_key(*b))?;
        let rent = self.rent_due(hid, home);
        let income = self.household_income(hid);
        Some(if income > 0.0 { rent / income } else { f32::INFINITY })
    }

    /// The rent share of the household a citizen belongs to.
    pub fn rent_share_of(&self, cid: CitizenId) -> Option<f32> {
        self.household_rent_share(self.citizens.get(cid)?.household?)
    }

    /// Once a day, per household: earnings in, rent and living costs out,
    /// pocket money for the grown-ups, wheels, rent stress and moving.
    pub(in crate::world) fn daily_household(&mut self, hid: HouseholdId) {
        let tick = self.clock.tick;
        let today = self.clock.day();
        let Some(hh) = self.households.get(hid) else { return };
        let members: Vec<CitizenId> = hh.members.iter().copied().filter(|m| self.citizens.contains_key(*m)).collect();
        if members.is_empty() {
            self.remove_household(hid);
            return;
        }
        let home = hh.home.filter(|h| self.buildings.contains_key(*h));
        // [r19-audit] Children left with no grown-up (the parents left town
        // hungry, or were killed) do not keep house alone: family out of town
        // takes them in. Harvey's day-82 city had 92 such households (110
        // children; a baby living alone, a 7-year-old with $397k).
        if members.iter().all(|m| self.citizens[*m].stage() == LifeStage::Child) {
            for m in members {
                self.remove_citizen(m);
            }
            self.remove_household(hid);
            return;
        }
        let any_policy = self.any_district_policy();
        // [megacorp] Staff in company housing and students in dorms pay less.
        let rent = crate::prof!("dh.rent_due", home.map(|h| self.rent_due(hid, h)).unwrap_or(0.0));
        let income = self.household_income(hid);
        let living: f32 = members.iter().map(|m| if self.citizens[*m].stage() == LifeStage::Child { 10.0 } else { 20.0 }).sum();
        // [ledger] [r15-money] Everyone's earnings from whoever pays them
        // (`pay_earnings`: the employer, an office through its clients'
        // fees, the city for its own staff, a site's owner, pensions and
        // gig money from out of town), the income tax held back for the
        // treasury; the rent goes to the home's owner (`collect_rent`),
        // living costs part to the town's shops, part out of town.
        let purse = Account::Household(hid);
        let mut pay = 0.0;
        for &m in &members {
            pay += crate::prof!("dh.pay", self.pay_earnings(m, purse));
        }
        if let Some(h) = home {
            self.collect_rent(purse, h, rent, Kind::Rent);
        }
        // [stories] A district's rent support: the city pays part of it back.
        let support = match home {
            Some(h) if any_policy => self.pay_rent_support(hid, h, rent),
            _ => 0.0,
        };
        let rent = rent - support;
        // [r15-money] Part at the town's shops and places, the rest away.
        let local = living * super::market::LIVING_LOCAL;
        crate::prof!("dh.spend", self.spend_in_town(purse, local, slotmap::Key::data(&hid).as_ffi(), Kind::Living));
        self.transfer(purse, Account::Outside, living - local, Kind::Living);
        // [r15-money] Out and about: a share of what the day's pay leaves
        // after rent and living costs goes at the town's shops and places,
        // while the purse holds a few days of living costs.
        let spare = (pay - rent - living).max(0.0) * super::market::SPARE_SPEND;
        if spare > 0.0 && self.households[hid].money > living * 3.0 + spare {
            crate::prof!("dh.spend", self.spend_in_town(purse, spare, slotmap::Key::data(&hid).as_ffi() ^ 0x5BE7D, Kind::Shopping));
        }
        // Pockets come back to the shared purse (with any debts run up on
        // them), then the grown-ups draw pocket money again if there is some.
        for &m in &members {
            let s = self.citizens[m].savings;
            self.transfer(Account::Person(m), purse, s, Kind::Pocket);
        }
        let grown: Vec<CitizenId> = members.iter().copied().filter(|m| self.citizens[*m].stage() != LifeStage::Child).collect();
        let money = self.households[hid].money;
        if money > 0.0 {
            let pocket = (money * 0.5 / grown.len().max(1) as f32).min(POCKET_MONEY);
            for &m in &grown {
                self.transfer(purse, Account::Person(m), pocket, Kind::Pocket);
            }
        }
        // [carlife] Wheels: habits follow how travelling has felt. Long
        // walks buy a bike, parking misery or jams sell the car, transit
        // that keeps failing buys one (if it can be afforded); the poor
        // sell a car they cannot keep. Cars come from a dealer and are
        // delivered; sold ones are driven away.
        for &m in &grown {
            crate::prof!("dh.wheels", self.wheels(m, hid, today));
            // [ferry-islands] A job across the water that wore them down.
            self.island_job_quit(m);
        }
        let money = self.households[hid].money;
        let mut stressed = home.is_some() && rent > income * RENT_STRESS_SHARE;
        // [r31-people] A gift from the city carries the shortfall while it lasts.
        if stressed && !self.talk_effects.cushions.is_empty() && self.gift_covers_rent(hid, rent - income * RENT_STRESS_SHARE) {
            stressed = false;
        }
        let stress = {
            let hh = &mut self.households[hid];
            hh.members = members.clone();
            hh.home = home;
            hh.rent_stress_days = if stressed { hh.rent_stress_days.saturating_add(1) } else { 0 };
            hh.rent_stress_days
        };
        for &m in &members {
            let c = &mut self.citizens[m];
            c.rent_stress_days = stress;
            // [r23-market] Mends toward a resting mood (was a flat +0.01).
            c.mood = (c.mood + crate::world::liveability::home_mood_step(c.mood, stressed)).clamp(0.0, 1.0);
            // [concerns]
            if stressed && c.stage() != LifeStage::Child {
                self.concerns.said(tick, m, c, crate::concerns::Concern::Housing, 0.35 + 0.1 * stress.min(5) as f32, "Rent takes more than half of what we bring in.");
            }
        }
        if self.households[hid].moved_day == today && home.is_some() {
            return;
        }
        // Somewhere to live for those who lost theirs.
        let Some(home) = home else {
            match crate::prof!("dh.choose_home", self.choose_home(income, None, self.has_children(hid))) {
                Some(b) => self.move_household(hid, b, "Found a place at {}."),
                None => self.economy.housing_demand_by_tier[Self::tier_affordable(income).index()] += 1.0,
            }
            return;
        };
        // [r21-homeless] Under notice: a home they can afford is looked for
        // every day and taken the day one turns up; behind on the rent, they
        // are put out only when the notice has run out and they still are.
        if let Some(n) = self.households[hid].notice {
            let cheaper = (n.reason == NoticeReason::Arrears).then_some((home, rent));
            if let Some(b) = crate::prof!("dh.choose_home", self.choose_home(income, cheaper, self.has_children(hid))).filter(|b| *b != home) {
                self.move_household(hid, b, "Found a place before the notice ran out: {}.");
                self.economy.displaced_total += members.len() as u32;
                return;
            }
            match n.reason {
                NoticeReason::Arrears if !stressed => {
                    // Caught up with the rent: the notice is withdrawn.
                    self.households[hid].notice = None;
                }
                NoticeReason::Arrears if today >= n.ends_day => {
                    self.economy.housing_demand_by_tier[Self::tier_affordable(income).index()] += 1.0;
                    for &m in &members {
                        self.citizens[m].remember(tick, "Couldn't make the rent anywhere in town. Leaving.");
                        self.concerns.heard(m, &self.citizens[m], crate::concerns::Concern::Housing, 0.9);
                    }
                    // [society] Most stay on the street if there is cheap ground to camp on.
                    if !self.become_homeless(hid) {
                        self.emigrate_household(hid, crate::economy::LeaveReason::Rent);
                    }
                    return;
                }
                _ => {
                    self.economy.housing_demand_by_tier[Self::tier_affordable(income).index()] += 1.0;
                    return;
                }
            }
        }
        // [r23-fix] (Harvey's flag 3 of 2026-11-30) A home cut off from the
        // walk network, with one of them stuck out in town for want of a way
        // back: somewhere they can get to, when one is free.
        if self.buildings.get(home).is_some_and(|b| self.home_cut_off(b)) && members.iter().any(|m| self.connectivity.stuck.contains_key(m)) {
            if let Some(b) = crate::prof!("dh.choose_home", self.choose_home(income, None, self.has_children(hid))).filter(|b| *b != home) {
                self.move_household(hid, b, "Couldn't get home from anywhere: moved to {}.");
                // Those standing about out in town set off for the new one.
                for &m in &members {
                    if self.connectivity.stuck.remove(&m).is_some() {
                        self.citizens[m].next_decision_tick = tick + 1;
                    }
                }
                return;
            }
        }
        // Stressed: somewhere cheaper first, leaving town only when there is
        // nowhere cheaper and the money has run out.
        if stressed {
            match crate::prof!("dh.choose_home", self.choose_home(income, Some((home, rent)), self.has_children(hid))) {
                Some(b) => {
                    self.move_household(hid, b, "Rent got too steep. Moved to {}.");
                    self.economy.displaced_total += members.len() as u32;
                }
                None => {
                    self.economy.housing_demand_by_tier[Self::tier_affordable(income).index()] += 1.0;
                    if stress >= 3 && money < -60.0 * members.len() as f32 {
                        // [r21-homeless] Notice first (`EVICTION_NOTICE_DAYS`):
                        // they are put out when it runs out (above).
                        self.give_notice(hid, NoticeReason::Arrears);
                    }
                }
            }
            return;
        }
        // [r19-housing] Can't make ends meet with the rent not to blame
        // (retirees on a pension, gig money): a cheaper home if one is free,
        // and at the last, family out of town, instead of sinking for ever
        // (AUD-3: Harvey's big city gained ~105 households in debt a day).
        if self.ends_meet_move(hid, home, rent, income, money, members.len()) {
            return;
        }
        // Burdened but not yet stressed: take a cheaper place when one is free.
        if rent > income * AFFORDABLE_SHARE {
            if self.rng.random::<f32>() < 0.25 {
                if let Some(b) = self.choose_home(income, Some((home, rent)), self.has_children(hid)) {
                    if self.rent_felt(Some(hid), b) <= income * AFFORDABLE_SHARE {
                        self.move_household(hid, b, "Found somewhere cheaper: {}.");
                    }
                }
            }
            return;
        }
        // [megacorp] A family out of reach of any school moves near one.
        if self.family_school_move(hid, income) {
            return;
        }
        // [ferry-islands] Worn down by the crossing: to the mainland.
        if self.island_move(hid, income) {
            return;
        }
        // [r18-jobs] A long way from work: somewhere nearer.
        if self.commute_home_move(hid, income) {
            return;
        }
        // The comfortable move up a tier.
        if money > 300.0 && self.rng.random::<f32>() < 0.2 {
            let ct = self.buildings[home].tier;
            if ct < Self::tier_affordable(income) {
                let better: Vec<BuildingId> = self.buildings.iter().filter(|(id, b)| self.offers_home(b) && b.tier > ct && self.rent_felt(Some(hid), *id) <= income * AFFORDABLE_SHARE).map(|(id, _)| id).collect();
                if let Some(&new_home) = better.choose(&mut self.rng) {
                    self.move_household(hid, new_home, "Moving up to {}.");
                }
            }
        }
    }

    /// [r19-housing] A housed household deep in debt that the rent-stress
    /// path never reaches (its rent is under half its income): below
    /// `DEBT_MOVE_PER_HEAD` a head it moves to a cheaper free home, below
    /// `DEBT_LEAVE_PER_HEAD` with nowhere cheaper it leaves town. True if
    /// it moved or left.
    pub(in crate::world) fn ends_meet_move(&mut self, hid: HouseholdId, home: BuildingId, rent: f32, income: f32, money: f32, heads: usize) -> bool {
        let heads = heads.max(1) as f32;
        if money >= -DEBT_MOVE_PER_HEAD * heads {
            return false;
        }
        let family = self.has_children(hid);
        if let Some(b) = self.choose_home(income, Some((home, rent)), family) {
            self.move_household(hid, b, "Couldn't make ends meet. Moved somewhere cheaper: {}.");
            return true;
        }
        if money >= -DEBT_LEAVE_PER_HEAD * heads {
            return false;
        }
        let tick = self.clock.tick;
        let members = self.households.get(hid).map(|h| h.members.clone()).unwrap_or_default();
        for &m in &members {
            if let Some(c) = self.citizens.get_mut(m) {
                c.remember(tick, "The money never stretched to the end of the week here. Moving in with family out of town.");
            }
        }
        self.emigrate_household(hid, crate::economy::LeaveReason::Rent);
        true
    }

    /// The tier whose ordinary rent fits in `AFFORDABLE_SHARE` of `income`.
    pub(in crate::world) fn tier_affordable(income: f32) -> Tier {
        let budget = income * AFFORDABLE_SHARE;
        if budget >= Tier::High.base_rent() {
            Tier::High
        } else if budget >= Tier::Mid.base_rent() {
            Tier::Mid
        } else {
            Tier::Low
        }
    }

    /// A free home for a household earning `income`: the best tier whose
    /// rent is at most `AFFORDABLE_SHARE` of it (any building of that tier),
    /// failing that the cheapest one under `RENT_STRESS_SHARE`. With
    /// `cheaper_than`, only homes elsewhere with a lower rent count.
    /// [megacorp] A family (`family`: children in the household) takes one a
    /// school covers when its tier has one free; dorms and frat houses are
    /// the university's.
    pub(in crate::world) fn choose_home(&mut self, income: f32, cheaper_than: Option<(BuildingId, f32)>, family: bool) -> Option<BuildingId> {
        self.choose_home_where(income, cheaper_than, family, &|_, _| true)
    }

    /// [ferry-islands] `choose_home` among the homes `keep` lets through.
    pub(in crate::world) fn choose_home_where(&mut self, income: f32, cheaper_than: Option<(BuildingId, f32)>, family: bool, keep: &dyn Fn(&World, BuildingId) -> bool) -> Option<BuildingId> {
        self.choose_home_near(income, cheaper_than, family, None, keep)
    }

    /// [r18-jobs] `choose_home_where` for a household working at `near`:
    /// of the homes of the best tier it can afford, one of the nearest
    /// (a sixth of them, four at least) rather than any.
    pub(in crate::world) fn choose_home_near(&mut self, income: f32, cheaper_than: Option<(BuildingId, f32)>, family: bool, near: Option<Vec2>, keep: &dyn Fn(&World, BuildingId) -> bool) -> Option<BuildingId> {
        // [stories] Rent as the household will feel it: net of a district's
        // rent support (`rent_felt`).
        let candidates: Vec<(BuildingId, Tier, f32)> = self
            .buildings
            .iter()
            .filter(|(id, b)| self.offers_home(b) && keep(self, *id))
            .map(|(id, b)| (id, b.tier, self.rent_felt(None, id)))
            .filter(|(id, _, rent)| cheaper_than.is_none_or(|(h, r)| *id != h && *rent < r * 0.95))
            .filter(|(_, _, rent)| *rent <= income * RENT_STRESS_SHARE)
            .collect();
        let comfortable: Vec<(BuildingId, Tier)> = candidates.iter().filter(|(_, _, r)| *r <= income * AFFORDABLE_SHARE).map(|(id, t, _)| (*id, *t)).collect();
        if let Some(best) = comfortable.iter().map(|(_, t)| *t).max() {
            let choices: Vec<BuildingId> = comfortable.iter().filter(|(_, t)| *t == best).map(|(id, _)| *id).collect();
            let choices = if family { self.family_homes(choices) } else { choices };
            let choices = self.hill_homes(best, choices);
            // [r23-market] (GAP-5) The better places of the tier first.
            let choices = self.better_places(choices, family);
            let choices = match near {
                Some(p) if choices.len() > 4 => {
                    let mut by: Vec<(f32, BuildingId)> = choices.iter().map(|b| (self.job_spot(*b).map_or(f32::MAX, |s| s.distance(p)), *b)).collect();
                    by.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                    by.truncate((by.len() / 6).max(4));
                    by.into_iter().map(|x| x.1).collect()
                }
                _ => choices,
            };
            return choices.choose(&mut self.rng).copied();
        }
        candidates.iter().min_by(|a, b| a.2.total_cmp(&b.2)).map(|(id, _, _)| *id)
    }

    /// [r19-flagsS] (Harvey FL14b: "hills are usually not a place poor
    /// people live, it's hard to get up there; rich people pay for the nice
    /// views") Of the homes of the tier a household can best afford: one that
    /// can afford no better than a cheap home leaves out the walk-ups high
    /// above their street (`STEEP_HOME_CLIMB`; all of them when nothing
    /// else is free), one that can afford the best homes takes the higher
    /// half (the views).
    pub(in crate::world) fn hill_homes(&self, best: Tier, choices: Vec<BuildingId>) -> Vec<BuildingId> {
        match best {
            Tier::Low => {
                let flat: Vec<BuildingId> = choices.iter().copied().filter(|b| self.home_climb(*b) < STEEP_HOME_CLIMB).collect();
                if flat.is_empty() {
                    choices
                } else {
                    flat
                }
            }
            Tier::High if choices.len() > 4 => {
                let mut by: Vec<(f32, BuildingId)> = choices.iter().map(|b| (self.building_lot(*b).map_or(0.0, |l| self.ground_height(l.center)), *b)).collect();
                // On level ground there is no view to pay for: as before.
                let (lo, hi) = by.iter().fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x.0), b.max(x.0)));
                if hi - lo < VIEW_SPREAD_M {
                    return choices;
                }
                by.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
                by.truncate((by.len() / 2).max(4));
                by.into_iter().map(|x| x.1).collect()
            }
            _ => choices,
        }
    }

    /// [r19-flagsS] (FL14b) Metres a home stands above the street its people
    /// arrive on (where a car stops for it, else the nearest street to its
    /// door): the climb up the drive or the steps.
    pub fn home_climb(&self, bid: BuildingId) -> f32 {
        let Some(l) = self.building_lot(bid) else { return 0.0 };
        let street = match l.car_segment {
            Some(_) => l.car_point,
            None => match self.roads.nearest_street(l.entrance()) {
                Some((_, _, p)) => p,
                None => return 0.0,
            },
        };
        (self.ground_height(l.center) - self.ground_height(street)).max(0.0)
    }

    /// [r19-flagsS] (FL14b) A household's class (for the probes and cards).
    pub fn household_tier(&self, hid: HouseholdId) -> Tier {
        self.household_class(hid)
    }

    /// [r42-hkbugs] (B13, B10) Households that have just lost their home
    /// with the building it was in (a city building, road works, a rebuild)
    /// move into a free one they can pay for the same minute, near the job
    /// of whoever works. Those with none look again at the daily round and
    /// are on the street meanwhile. Everyone used to wait for midnight: 160
    /// people sat in vans all day beside 1,400 free homes.
    pub(in crate::world) fn rehouse_displaced(&mut self) {
        for hid in std::mem::take(&mut self.society.homeless.displaced) {
            let Some(hh) = self.households.get(hid).filter(|h| h.home.is_none()) else { continue };
            let job = hh.members.iter().find_map(|m| self.citizens.get(*m).and_then(|c| c.work)).and_then(|w| self.job_spot(w));
            let (income, family) = (self.household_income(hid), self.has_children(hid));
            if let Some(home) = self.choose_home_near(income, None, family, job, &|_, _| true) {
                self.move_household(hid, home, "Found a place the same day: {}.");
            }
        }
    }

    /// Move a whole household into `new_home`.
    pub(in crate::world) fn move_household(&mut self, hid: HouseholdId, new_home: BuildingId, template: &str) {
        let tick = self.clock.tick;
        let Some(hh) = self.households.get_mut(hid) else { return };
        let old = hh.home.replace(new_home);
        hh.rent_stress_days = 0;
        hh.notice = None;
        hh.moved_day = self.clock.day();
        let members = hh.members.clone();
        if let Some(b) = old.and_then(|o| self.buildings.get_mut(o)) {
            b.households.retain(|&h| h != hid);
            b.residents.retain(|c| !members.contains(c));
        }
        let b = &mut self.buildings[new_home];
        b.households.push(hid);
        b.residents.extend(members.iter().copied());
        let name = b.name.clone();
        for m in members {
            let Some(c) = self.citizens.get_mut(m) else { continue };
            c.home = Some(new_home);
            c.rent_stress_days = 0;
            c.remember(tick, template.replace("{}", &name));
            if matches!(c.activity, Activity::AtHome) {
                c.next_decision_tick = tick + 1;
            }
        }
    }

    pub(in crate::world) fn remove_household(&mut self, hid: HouseholdId) {
        // [r33-fixes] (r31 review (l)) Its gift's cushion goes with it.
        self.talk_effects.cushions.remove(&hid);
        if let Some(hh) = self.households.remove(hid) {
            if let Some(b) = hh.home.and_then(|h| self.buildings.get_mut(h)) {
                b.households.retain(|&h| h != hid);
            }
        }
    }

    /// The whole household leaves town.
    pub(in crate::world) fn emigrate_household(&mut self, hid: HouseholdId, why: crate::economy::LeaveReason) {
        let members = self.households.get(hid).map(|h| h.members.clone()).unwrap_or_default();
        for m in members {
            self.emigrate(m, why);
        }
        self.remove_household(hid);
    }

    pub(in crate::world) fn emigrate(&mut self, cid: CitizenId, why: crate::economy::LeaveReason) {
        if self.remove_citizen(cid) {
            self.economy.emigrated_total += 1;
            match why {
                crate::economy::LeaveReason::Unhappy => self.economy.emigrated_unhappy += 1,
                crate::economy::LeaveReason::NoWork => self.economy.emigrated_no_work += 1,
                r => self.economy.emigrated_by[r.index()] += 1,
            }
        }
    }

    /// Take a citizen out of the city (with their car), from wherever they
    /// are; false when there was no such citizen. Not counted as leaving.
    pub(in crate::world) fn remove_citizen(&mut self, cid: CitizenId) -> bool {
        if !self.citizens.contains_key(cid) {
            return false;
        }
        // [carlife] The car leaves town with its owner.
        self.car_emigrates(cid);
        let visiting = match self.citizens[cid].activity {
            Activity::Visiting(b) | Activity::Sitting { park: b, .. } => Some(b),
            _ => None,
        };
        if let Some(b) = visiting.and_then(|b| self.buildings.get_mut(b)) {
            b.leave_visit();
        }
        let Some(c) = self.citizens.remove(cid) else { return false };
        // [r33-fixes] (r31 review (l)) A mode a chat talked them into.
        self.talk_effects.nudges.remove(&cid);
        if let Some(h) = c.home {
            if let Some(b) = self.buildings.get_mut(h) {
                b.residents.retain(|&x| x != cid);
            }
        }
        if let Some(w) = c.work {
            if let Some(b) = self.buildings.get_mut(w) {
                b.workers.retain(|&x| x != cid);
            }
        }
        if let Some(hid) = c.household {
            let empty = self.households.get_mut(hid).is_some_and(|h| {
                h.members.retain(|&m| m != cid);
                h.members.is_empty()
            });
            if empty {
                self.remove_household(hid);
            }
        }
        self.events.push(SimEvent::CitizenLeft(cid));
        true
    }

    /// Households whose home was pulled down lose it here, and every
    /// member's `home` follows the household's. Also refreshes the pantry
    /// mirror (`Citizen::groceries`) on each member.
    pub(in crate::world) fn sync_households(&mut self) {
        for (hid, hh) in self.households.iter_mut() {
            if hh.home.is_some_and(|b| !self.buildings.get(b).is_some_and(|b| b.households.contains(&hid))) {
                hh.home = None;
            }
            if hh.home.is_none() {
                hh.notice = None;
            }
            for &m in &hh.members {
                if let Some(c) = self.citizens.get_mut(m) {
                    c.home = hh.home;
                    c.groceries = hh.groceries;
                }
            }
        }
    }

    /// [people] Every load (`World::repair`): a citizen whose household
    /// went missing (a cut or edited save) becomes a household of one, with
    /// their savings as the purse and their groceries as the pantry, and
    /// every building lists exactly the households that live there.
    pub(in crate::world) fn repair_households(&mut self) {
        let ids: Vec<CitizenId> = self.citizens.keys().collect();
        for cid in ids {
            let ok = self.citizens[cid].household.is_some_and(|h| self.households.get(h).is_some_and(|hh| hh.members.contains(&cid)));
            if ok {
                continue;
            }
            let c = &mut self.citizens[cid];
            let home = c.home;
            let hh = Household { members: vec![cid], home, money: std::mem::take(&mut c.savings), groceries: c.groceries, rent_stress_days: c.rent_stress_days, moved_day: 0, notice: None };
            let hid = self.households.insert(hh);
            self.citizens[cid].household = Some(hid);
        }
        // A building lists exactly the households that live there.
        for b in self.buildings.values_mut() {
            b.households.retain(|h| self.households.contains_key(*h));
        }
        let homes: Vec<(HouseholdId, Option<BuildingId>)> = self.households.iter().map(|(id, h)| (id, h.home)).collect();
        for (hid, home) in homes {
            if let Some(b) = home.and_then(|h| self.buildings.get_mut(h)) {
                if !b.households.contains(&hid) {
                    b.households.push(hid);
                }
            }
        }
    }

    /// [r19-midnight] The cars chosen at midnight (`Vehicles::buys_due`),
    /// [`CAR_BUYS_PER_TICK`] a tick in the order chosen, each as `wheels`
    /// bought it before: the car (from a dealer, or driven in from out of
    /// town), the wheels day, why, and the bike sold if riding it hurt.
    pub(in crate::world) fn car_buys_due(&mut self) {
        for _ in 0..CAR_BUYS_PER_TICK {
            let Some(b) = self.vehicles.buys_due.pop_front() else { return };
            let tick = self.clock.tick;
            if self.buy_car(b.citizen, b.model, b.price).is_none() || b.trade_up {
                continue;
            }
            let c = &mut self.citizens[b.citizen];
            c.commute.wheels_day = b.day + 1;
            if let Some(transit) = b.fed_up {
                c.remember(tick, if transit { "Transit let me down once too often. Got a car." } else { "Too far to walk, too far to ride. Got a car." });
            }
            // The bike goes if riding it is what hurt.
            if c.owns_bike && b.sell_bike {
                c.owns_bike = false;
                c.remember(tick, "Sold the bike.");
                self.vehicles.stats.bikes_sold_today += 1;
                if self.households.contains_key(b.household) {
                    self.transfer(Account::Outside, Account::Household(b.household), 15.0, Kind::Cars);
                }
            }
        }
    }

    /// [carlife] Once a day per grown-up: buy or sell wheels by how
    /// travelling has felt (`Commute`) and what the household can afford.
    pub(in crate::world) fn wheels(&mut self, m: CitizenId, hid: HouseholdId, today: u64) {
        let tick = self.clock.tick;
        let money = &self.households[hid].money.clone();
        let Some(c) = self.citizens.get(m) else { return };
        let class = c.class();
        let owns_bike = c.owns_bike;
        let has_car = c.car.is_some();
        let p = &c.commute;
        let (walk_p, bike_p, car_p, park_p) = (p.pain_of(TripMode::Walk), p.pain_of(TripMode::Bike), p.pain_of(TripMode::Car), p.parking_pain);
        let transit_p = p.pain_of(TripMode::Bus).max(p.pain_of(TripMode::Train)).max(p.pain_of(TripMode::Subway));
        let transit_used = p.trips[TripMode::Bus.index()] + p.trips[TripMode::Train.index()] + p.trips[TripMode::Subway.index()] > 0.3;
        let cheap_car = self.citizens[m].car.and_then(|v| self.vehicles.cars.get(v)).is_some_and(|v| v.model.class == VehicleClass::Cheap);
        let wants = VehicleModel::for_owner(c.income, c.age, crate::vehicle::hedonism_of(c.seed), &mut crate::vehicle::model_rng(c.seed, today + 2));
        // [r34-offroad] Home up a track: a car that can drive it.
        let wants = if self.home_on_track(c.home) { wants.for_tracks() } else { wants };
        // [carlife] A car bought or sold lately is kept (or done without)
        // a while before it is traded again.
        let settled = p.wheels_day > 0 && today + 1 < p.wheels_day + WHEELS_HOLD_DAYS;
        // A car the poor cannot keep.
        if has_car && class == Tier::Low && *money < -100.0 {
            if self.sell_car(m, "Sold the car. Couldn't afford to keep it.", 150.0).is_some() {
                self.citizens[m].commute.wheels_day = today + 1;
            }
            return;
        }
        // [r7-citizen-story] A car that has stood a few days without being
        // driven, by someone who gets about otherwise: the poor sell it
        // rather than keep paying for tickets and the pound. (A hash, not
        // the world's dice: the same people every run.)
        let idle_since = self.citizens[m].car.and_then(|v| self.vehicles.cars.get(v)).filter(|v| !v.spare).and_then(|v| v.spot()).filter(|s| !matches!(s.kind, crate::ParkKind::Hooked | crate::ParkKind::Pound | crate::ParkKind::Dealer) && !s.booted).map(|s| s.since);
        if has_car && !settled && class == Tier::Low && idle_since.is_some_and(|t| tick >= t + UNUSED_CAR_DAYS * 1440) && crate::pedestrians::hash01(slotmap::Key::data(&m).as_ffi(), today, 0x5E11) < 0.5 {
            if self.sell_car(m, "Hardly ever drove it. Sold the car.", f32::MAX).is_some() {
                self.citizens[m].commute.wheels_day = today + 1;
            }
            return;
        }
        // Parking misery or endless jams, and another way to get about.
        if has_car && !settled && (park_p > 1.5 || car_p > 2.5) && (owns_bike || transit_used || walk_p < 1.0) && self.rng.random_bool(0.25) {
            let reason = if park_p >= car_p * 0.6 { "Sick of circling for a space every day. Sold the car." } else { "Hours in traffic, every single day. Sold the car." };
            if self.sell_car(m, reason, f32::MAX).is_some() {
                self.citizens[m].commute.wheels_day = today + 1;
            }
            return;
        }
        // The rich trade an old wreck up.
        if has_car && !settled && class == Tier::High && *money > 1500.0 && cheap_car && self.rng.random_bool(0.05) {
            if self.sell_car(m, "Traded the old wreck in.", f32::MAX).is_some() {
                self.citizens[m].commute.wheels_day = today + 1;
                // [r19-midnight] Bought a few minutes on (`car_buys_due`).
                self.vehicles.buys_due.push_back(crate::vehicle::CarBuy { citizen: m, household: hid, model: wants, price: wants.price().min(800.0), day: today, trade_up: true, fed_up: None, sell_bike: false });
            }
            return;
        }
        // Bikes: after long walks, or just because.
        if !owns_bike {
            if walk_p > 1.0 {
                if *money > crate::vehicle::BIKE_PRICE + 15.0 && self.rng.random_bool(0.5) {
                    self.buy_bike(m, "Tired of the long walks.");
                }
            } else if *money > 60.0 && self.rng.random_bool(0.05) {
                self.buy_bike(m, "The city just got smaller.");
            }
        }
        // [r18-parking] How car-light home is: fewer cars there, and a car
        // that stands idle in a car-light place is sold.
        let light = self.citizens[m].home.and_then(|h| self.building_entrance(h)).map_or(0.0, |p| self.car_light_at(p));
        if has_car && !settled && light >= 0.4 && idle_since.is_some_and(|t| tick >= t + 1440) && crate::pedestrians::hash01(slotmap::Key::data(&m).as_ffi(), today, 0x11_6E) < light * 0.3 {
            if self.sell_car(m, "Round here you walk, ride or take the train. Sold the car.", f32::MAX).is_some() {
                self.citizens[m].commute.wheels_day = today + 1;
            }
            return;
        }
        // [r22-traffic] (CL16) Moved home or changed jobs: whether a car is
        // worth owning from here (`car_need`), decided once for this home
        // and job: kept, sold, or bought.
        let key = self.wheels_key(m);
        let old_key = self.citizens[m].commute.wheels_key;
        let need = self.car_need(m);
        if key != old_key {
            self.citizens[m].commute.wheels_key = key;
            // A save from before: the car people have is the one they chose.
            if old_key != 0 && key != 0 && !settled {
                let keep = crate::pedestrians::hash01(self.citizens[m].seed, key, 0xC4_16) < need;
                if has_car && !keep {
                    if self.sell_car(m, "New home, new job: round here I don't need a car. Sold it.", f32::MAX).is_some() {
                        self.citizens[m].commute.wheels_day = today + 1;
                    }
                    return;
                }
                let money = self.households[hid].money;
                let afford = (class != Tier::Low && money > 400.0) || (class == Tier::Low && money > 150.0);
                if !has_car && keep && afford {
                    let price = wants.price().min(if class == Tier::Low { 150.0 } else { 300.0 });
                    self.vehicles.buys_due.push_back(crate::vehicle::CarBuy { citizen: m, household: hid, model: wants, price, day: today, trade_up: false, fed_up: None, sell_bike: false });
                    return;
                }
            }
        }
        // A car: when buses and trains keep failing, or the walks and rides
        // are too long, and it can be afforded; now and then regardless.
        if !has_car && !settled {
            let money = &self.households[hid].money.clone();
            let afford = (class != Tier::Low && *money > 400.0) || (class == Tier::Low && *money > 150.0);
            let fed_up = transit_p > 1.2 || (walk_p > 1.5 && (!self.citizens[m].owns_bike || bike_p > 1.2));
            let chance = if fed_up { 0.4 } else if class != Tier::Low { 0.04 } else { 0.02 };
            // [r18-parking] Fewer in a car-light neighbourhood.
            let chance = chance * (1.0 - 0.85 * light) as f64;
            // [r22-traffic] (CL16) And by how much a car is worth from this
            // home to this job (the draw is made either way: same dice).
            let chance = chance * (0.5 + need) as f64;
            if afford && self.rng.random_bool(chance) {
                let price = wants.price().min(if class == Tier::Low { 150.0 } else { 300.0 });
                // [r19-midnight] Bought a few minutes on (`car_buys_due`).
                let fed_up = fed_up.then_some(transit_p > 1.2);
                self.vehicles.buys_due.push_back(crate::vehicle::CarBuy { citizen: m, household: hid, model: wants, price, day: today, trade_up: false, fed_up, sell_bike: bike_p > 1.5 });
            }
        }
    }
}
