//! [r23-life] (GAP-2) The life cycle, day by day: ages from birth days,
//! coming of age and retiring, deaths (the life table, and illness left
//! untreated), births, grown children moving out and singles pairing up.
//! The rates and the game year are in `crate::life`.

use super::*;
use crate::citizens::{LifeStage, PENSION};
use crate::estate::OwnerKind;
use crate::hash::{mix, unit};
use crate::life::*;
use crate::services::{IncidentKind, Outcome};
use std::collections::BTreeSet;

const DEATH_SALT: u64 = 0xDEAD_11FE;
const BIRTH_SALT: u64 = 0xB127_4D00;
const MOVE_SALT: u64 = 0x0E70_0115;
const PAIR_SALT: u64 = 0x0C0F_1E55;
const ILL_SALT: u64 = 0x111_0E55;

impl World {
    /// Midnight: everyone's age from their birth day, then deaths, births,
    /// grown children moving out and couples moving in together. Runs
    /// before the households' day (`daily_update`), so a home freed by a
    /// death is let the same night and nobody pays rent for the dead.
    pub(in crate::world) fn daily_life(&mut self) {
        if !self.config.life {
            return;
        }
        let today = self.clock.day();
        let keep = crate::prof!("life.exempt", self.life_exempt());
        crate::prof!("life.age", self.age_everyone(today));
        let dying: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(id, c)| !keep.contains(id) && unit(mix(c.seed ^ DEATH_SALT, today)) < per_day(mortality_per_year(c.age)))
            .map(|(id, _)| id)
            .collect();
        crate::prof!("life.deaths", for cid in dying {
            self.die(cid, DeathCause::Natural);
        });
        crate::prof!("life.pair_ups", self.pair_ups(today, &keep));
        crate::prof!("life.move_outs", self.move_outs(today, &keep));
        crate::prof!("life.births", self.births(today));
        self.society.life.roll();
    }

    /// [r23-life] Old saves, newcomers: a birth day from the age they have
    /// (spread over the year by the seed). Also run on load.
    pub(in crate::world) fn fill_birth_days(&mut self) {
        let today = self.clock.day();
        for c in self.citizens.values_mut() {
            if c.born_day.is_none() {
                c.born_day = Some(born_day_for(c.age, today, c.seed));
            }
        }
        self.link_children();
    }

    /// [r23-life] A child (under 18) with no parents on record, living
    /// with grown-ups 16-55 years older: those are the parents (at most
    /// two, the second within 15 years of the first). Children who arrive
    /// with a family, and every child on an old save, get their links here
    /// (on load and each midnight). Adults are never linked this way, so a
    /// couple is never taken for parent and child.
    pub(in crate::world) fn link_children(&mut self) {
        let mut links: Vec<(CitizenId, Vec<CitizenId>)> = Vec::new();
        for (id, c) in self.citizens.iter() {
            if c.age >= crate::citizens::ADULT_AGE || !c.parents.is_empty() {
                continue;
            }
            let Some(h) = c.household.and_then(|h| self.households.get(h)) else { continue };
            let mut ps: Vec<(CitizenId, u8)> = Vec::new();
            for &m in &h.members {
                let Some(o) = self.citizens.get(m).filter(|_| m != id) else { continue };
                let gap = o.age.saturating_sub(c.age);
                if o.age >= crate::citizens::ADULT_AGE && (16..=55).contains(&gap) && ps.len() < 2 && ps.first().is_none_or(|f| f.1.abs_diff(o.age) <= 15) {
                    ps.push((m, o.age));
                }
            }
            if !ps.is_empty() {
                links.push((id, ps.into_iter().map(|p| p.0).collect()));
            }
        }
        for (id, ps) in links {
            self.citizens[id].parents = ps;
        }
    }

    /// True when `a` and `b` are parent and child, or share a parent.
    fn kin(&self, a: CitizenId, b: CitizenId) -> bool {
        let (Some(x), Some(y)) = (self.citizens.get(a), self.citizens.get(b)) else { return false };
        x.parents.contains(&b) || y.parents.contains(&a) || x.parents.iter().any(|p| y.parents.contains(p))
    }

    /// Ages advance with the calendar: a child of 18 is a grown-up who
    /// looks for work (or studies, `Citizen::is_student`: the campus enrols only those), a worker of
    /// 67 retires on a pension.
    pub(in crate::world) fn age_everyone(&mut self, today: u64) {
        self.fill_birth_days();
        let tick = self.clock.tick;
        let ids: Vec<CitizenId> = self.citizens.keys().collect();
        for cid in ids {
            let c = &mut self.citizens[cid];
            let age = age_on(c.born_day.unwrap_or_default(), today);
            if age == c.age {
                continue;
            }
            let was = c.stage();
            c.age = age;
            match (was, c.stage()) {
                (LifeStage::Child, LifeStage::Adult) => {
                    if studies_on(c.seed) {
                        // Further study first: part-time pay, no job search.
                        c.studies_until = STUDY_UNTIL;
                        if c.work.is_none() && c.income <= 0.0 {
                            c.income = GIG_INCOME * STUDY_PAY;
                        }
                        c.remember(tick, "Turned 18. College first, then a real job.");
                    } else {
                        if c.work.is_none() && c.income <= 0.0 {
                            c.income = GIG_INCOME * Self::skill_of(c.seed);
                        }
                        c.remember(tick, "Turned 18. Time to find work.");
                    }
                    self.society.life.today.came_of_age += 1;
                }
                (LifeStage::Adult, LifeStage::Adult) if c.studies_until > 0 && age == c.studies_until => {
                    if c.work.is_none() {
                        c.income = GIG_INCOME * Self::skill_of(c.seed);
                    }
                    c.remember(tick, "Done with studying. Looking for work now.");
                    self.society.life.today.graduated += 1;
                }
                (LifeStage::Adult, LifeStage::Retiree) => self.retire(cid),
                _ => {}
            }
        }
    }

    /// A worker of retirement age leaves their job for a pension.
    fn retire(&mut self, cid: CitizenId) {
        let tick = self.clock.tick;
        let Some(c) = self.citizens.get_mut(cid) else { return };
        let job = c.work.take();
        c.role = None;
        c.income = PENSION;
        c.remember(tick, "Retired. The pension will have to do.");
        if let Some(j) = job {
            if let Some(b) = self.buildings.get_mut(j) {
                b.workers.retain(|w| *w != cid);
            }
            self.staff_roles_of(j);
        }
        self.society.life.today.retired += 1;
    }

    /// People whose death would leave property or a firm without an heir
    /// the game can name (owners, founders, billionaires and their
    /// households): they live on. Succession is not modelled (todo.md).
    fn life_exempt(&self) -> BTreeSet<CitizenId> {
        let mut out = BTreeSet::new();
        for o in self.estate.owners.values() {
            match &o.kind {
                OwnerKind::Person { citizen } | OwnerKind::Elite { citizen } => {
                    out.insert(*citizen);
                }
                OwnerKind::Company { founder } | OwnerKind::Builder { founder } => {
                    out.insert(*founder);
                }
                OwnerKind::Household { household } => {
                    out.extend(self.households.get(*household).map(|h| h.members.clone()).unwrap_or_default());
                }
                _ => {}
            }
        }
        out.extend(self.buildings.values().filter_map(|b| b.business()?.owner));
        out
    }

    /// [`Self::life_exempt`] for one person (an illness at a time; no set).
    fn is_life_exempt(&self, cid: CitizenId) -> bool {
        let hid = self.citizens.get(cid).and_then(|c| c.household);
        self.estate.owners.values().any(|o| match &o.kind {
            OwnerKind::Person { citizen } | OwnerKind::Elite { citizen } => *citizen == cid,
            OwnerKind::Company { founder } | OwnerKind::Builder { founder } => *founder == cid,
            OwnerKind::Household { household } => Some(*household) == hid,
            _ => false,
        }) || self.buildings.values().any(|b| b.business().is_some_and(|x| x.owner == Some(cid)))
    }

    /// Someone dies: their pocket money goes to the household, the family
    /// mourns, home and job are free. Children left with no grown-up go to
    /// family out of town.
    pub(in crate::world) fn die(&mut self, cid: CitizenId, cause: DeathCause) {
        let tick = self.clock.tick;
        let Some(c) = self.citizens.get(cid) else { return };
        let first = c.name.split_whitespace().next().unwrap_or("them").to_string();
        let (hid, savings) = (c.household, c.savings);
        let others: Vec<CitizenId> = hid.and_then(|h| self.households.get(h)).map(|h| h.members.iter().copied().filter(|m| *m != cid).collect()).unwrap_or_default();
        if let Some(h) = hid.filter(|_| !others.is_empty() && savings > 0.0) {
            self.transfer(Account::Person(cid), Account::Household(h), savings, Kind::Gifts);
        }
        for &m in &others {
            if let Some(o) = self.citizens.get_mut(m) {
                o.remember(tick, format!("Lost {first}. The flat is so quiet now."));
                o.mood = (o.mood - 0.25).max(0.0);
            }
        }
        if !self.remove_citizen(cid) {
            return;
        }
        self.society.life.today.deaths[cause.index()] += 1;
        let orphans = !others.is_empty() && others.iter().all(|m| self.citizens.get(*m).is_none_or(|o| o.age < crate::citizens::ADULT_AGE));
        if orphans {
            for m in others {
                if self.remove_citizen(m) {
                    self.society.life.today.orphans_left += 1;
                }
            }
        }
    }

    /// [r23-life] A medical incident closes: did the patient die of it?
    /// Nobody came: [`untreated_death_chance`]; help came late (over half
    /// an hour from the call): [`late_death_chance`]. The death waits for
    /// the end of the services' step (`settle_deaths`).
    pub(in crate::world) fn medical_fate(&mut self, id: u32, outcome: Outcome) -> Outcome {
        if !self.config.life {
            return outcome;
        }
        let Some(inc) = self.services.incident(id) else { return outcome };
        if inc.kind != IncidentKind::Medical || !inc.active() {
            return outcome;
        }
        let Some(cid) = inc.citizen else { return outcome };
        let Some(c) = self.citizens.get(cid) else { return outcome };
        // Owners and founders live on, as with old age (no heirs yet).
        if self.is_life_exempt(cid) {
            return outcome;
        }
        let called = inc.reported.unwrap_or(inc.started);
        let (chance, cause) = match outcome {
            Outcome::Recovered => (untreated_death_chance(c.age), DeathCause::Untreated),
            Outcome::Admitted | Outcome::TreatedOnSite => (late_death_chance(c.age, inc.arrived.unwrap_or(called).saturating_sub(called)), DeathCause::LateHelp),
            _ => return outcome,
        };
        if unit(mix(c.seed ^ ILL_SALT, id as u64)) >= chance {
            return outcome;
        }
        if !self.society.life.pending.iter().any(|(p, _)| *p == cid) {
            self.society.life.pending.push((cid, cause));
        }
        Outcome::Died
    }

    /// The deaths of the tick's incidents, once the services are done.
    pub(in crate::world) fn settle_deaths(&mut self) {
        if self.society.life.pending.is_empty() {
            return;
        }
        for (cid, cause) in std::mem::take(&mut self.society.life.pending) {
            self.die(cid, cause);
        }
    }

    /// Couples at home have children: partners of 18-55 living together
    /// (or, in a household with no partners on record, two grown-ups of
    /// 18-55 within 15 years who are not parent and child or siblings); the younger
    /// partner's age sets the rate (real fertility by age, per game day).
    /// No births to people on their own, nor to students. Fewer once
    /// there are children in the house already.
    pub(in crate::world) fn births(&mut self, today: u64) {
        let hids: Vec<HouseholdId> = self.households.keys().collect();
        for hid in hids {
            let hh = &self.households[hid];
            let Some(home) = hh.home.filter(|h| self.buildings.contains_key(*h)) else { continue };
            if hh.members.len() >= MAX_HOUSEHOLD {
                continue;
            }
            let people: Vec<(CitizenId, u8)> = hh.members.iter().filter_map(|m| self.citizens.get(*m).map(|c| (*m, c.age))).collect();
            let Some(couple) = self.birth_couple(&people) else { continue };
            let kids = people.iter().filter(|p| p.1 < crate::citizens::ADULT_AGE).count();
            let rate = fertility_per_year(couple[0].1.min(couple[1].1)) * [1.0, 1.0, 0.5, 0.25][kids.min(3)];
            if rate <= 0.0 || unit(mix(key64(hid) ^ BIRTH_SALT, today)) >= per_day(rate) {
                continue;
            }
            if couple.iter().any(|p| self.citizens.get(p.0).is_some_and(|c| c.is_student())) {
                continue;
            }
            self.born(hid, home, &couple, today);
        }
    }

    /// The couple of a household of `people` (id, age) who may have a baby:
    /// [r37-people] (audit #6) the partners living here, both 18-55; only
    /// with none on record (a household that came to town together, or an
    /// old save) two grown-ups of 18-55 within 15 years who are not kin.
    /// [r37-merge] That guess passes over only those with a partner on
    /// record (who lives elsewhere): parents who paired before partner ties,
    /// living with a grown child who courts someone outside, are still a
    /// couple.
    pub(in crate::world) fn birth_couple(&self, people: &[(CitizenId, u8)]) -> Option<[(CitizenId, u8); 2]> {
        let grown: Vec<(CitizenId, u8)> = people.iter().copied().filter(|p| (18..=55).contains(&p.1)).collect();
        let partners = grown.iter().find_map(|a| {
            let p = self.social.circles.get(&a.0).and_then(|k| k.partner())?;
            grown.iter().find(|b| b.0 == p).map(|b| [*a, *b])
        });
        if partners.is_some() {
            return partners;
        }
        let single: Vec<(CitizenId, u8)> = grown.into_iter().filter(|p| self.social.circles.get(&p.0).is_none_or(|k| k.partner().is_none())).collect();
        for (i, a) in single.iter().enumerate() {
            if let Some(b) = single[i + 1..].iter().find(|b| a.1.abs_diff(b.1) <= 15 && !self.kin(a.0, b.0)) {
                return Some([*a, *b]);
            }
        }
        None
    }

    /// A baby is born at home.
    pub(in crate::world) fn born(&mut self, hid: HouseholdId, home: BuildingId, parents: &[(CitizenId, u8)], today: u64) {
        let tick = self.clock.tick;
        // A hash of the household and the day (one birth a day at most),
        // not `fresh_seed`: births leave newcomers' seeds as they were.
        let seed = mix(key64(hid) ^ BIRTH_SALT ^ self.config.seed, today ^ 0xB0_12);
        let p0 = &self.citizens[parents[0].0];
        let family = p0.name.split_whitespace().last().unwrap_or("Doe").to_string();
        let mut rng = crate::rng_for(seed ^ BIRTH_SALT, tick);
        let mut name = names::member_name(&mut rng, &family);
        // No street handle for a newborn.
        for _ in 0..4 {
            if !name.contains('"') {
                break;
            }
            name = names::member_name(&mut rng, &family);
        }
        let mut kin: Vec<(u64, u8)> = parents.iter().map(|(p, a)| (self.citizens[*p].seed, *a)).collect();
        kin.push((seed, 0));
        let look = crate::looks::family_looks(&kin, self.household_tier(hid)).pop();
        let pos = self.building_entrance(home).unwrap_or_default();
        let home_name = self.buildings[home].name.clone();
        let mut c = Citizen { thought: "Waaah.".to_string(), mood: 0.8, look, ..Citizen::newcomer(name.clone(), seed, 0, Some(home), Some(hid), pos, tick) };
        c.born_day = Some(today as i32);
        c.parents = parents.iter().map(|p| p.0).collect();
        c.activity = Activity::AtHome;
        c.inside = Some(home);
        c.remember(tick, format!("Born at home in {home_name}."));
        let id = self.citizens.insert(c);
        self.households[hid].members.push(id);
        self.buildings[home].residents.push(id);
        let first = name.split_whitespace().next().unwrap_or("the baby").to_string();
        for (p, _) in parents {
            if let Some(o) = self.citizens.get_mut(*p) {
                o.remember(tick, format!("{first} was born today. Ours."));
                o.mood = (o.mood + 0.2).min(1.0);
            }
        }
        // The same event as a newcomer's (the render side spawns them
        // alike); `status.life` counts the births.
        self.events.push(SimEvent::CitizenArrived(id));
        self.society.life.today.births += 1;
    }

    /// Grown children with a job, living with a parent (a real link:
    /// `Citizen::parents`, so a couple never splits here), move out into a
    /// home of their own (the move-in search immigrants use, near the job)
    /// with a send-off from the family purse. No free home they can
    /// afford: they stay, and are counted.
    pub(in crate::world) fn move_outs(&mut self, today: u64, keep: &BTreeSet<CitizenId>) {
        let mut movers: Vec<CitizenId> = Vec::new();
        for (id, c) in self.citizens.iter() {
            if !MOVE_OUT_AGES.contains(&c.age) || c.work.is_none() || c.home.is_none() || keep.contains(&id) {
                continue;
            }
            let Some(h) = c.household.and_then(|h| self.households.get(h)) else { continue };
            let parent = c.parents.iter().any(|p| h.members.contains(p));
            if parent && unit(mix(c.seed ^ MOVE_SALT, today)) < per_day(move_out_per_year(c.age)) && !c.is_student() {
                movers.push(id);
            }
        }
        let tick = self.clock.tick;
        let day = today;
        for cid in movers.into_iter().take(MOVE_OUTS_PER_DAY) {
            let c = &self.citizens[cid];
            let (income, work, old, seed) = (c.income, c.work, c.household.expect("a mover has a household"), c.seed);
            let near = work.and_then(|j| self.job_spot(j)).filter(|_| self.commute_counts());
            // The home search picks among equals with dice: the mover's
            // own (a hash), so the world's random stream is left as it was.
            let held = std::mem::replace(&mut self.rng, crate::rng_for(seed ^ MOVE_SALT, today));
            let found = self.choose_home_near(income, None, false, near, &|_, _| true);
            self.rng = held;
            let Some(home) = found else {
                self.society.life.today.no_home += 1;
                continue;
            };
            let send_off = (self.households[old].money * 0.1).clamp(0.0, 300.0);
            self.households[old].members.retain(|m| *m != cid);
            if let Some(b) = self.citizens[cid].home.and_then(|h| self.buildings.get_mut(h)) {
                b.residents.retain(|r| *r != cid);
            }
            let hid = self.households.insert(Household { members: vec![cid], home: Some(home), money: 0.0, groceries: 2.0, rent_stress_days: 0, moved_day: day, notice: None });
            self.transfer(Account::Household(old), Account::Household(hid), send_off, Kind::Gifts);
            let name = self.buildings[home].name.clone();
            {
                let c = &mut self.citizens[cid];
                c.home = Some(home);
                c.household = Some(hid);
                c.rent_stress_days = 0;
                c.thought = "A place of my own.".to_string();
                c.remember(tick, format!("Moved out of the family home into {name}."));
                c.next_decision_tick = c.next_decision_tick.min(tick + 1);
            }
            let b = &mut self.buildings[home];
            b.households.push(hid);
            b.residents.push(cid);
            self.society.life.today.moved_out += 1;
        }
    }

    /// Singles of about the same age pair up and move in together: the
    /// one with the thinner purse moves to the other's home. [r37-people]
    /// (audit #6) A couple like any other: the partner tie
    /// (`World::pair_off`), the one age rule (`life::may_pair`), and the
    /// move the social side uses (`move_into_household`: money and debts
    /// and groceries come along, an owner of property stays put, someone
    /// at home walks over). Nobody already with a partner looks.
    pub(in crate::world) fn pair_ups(&mut self, today: u64, keep: &BTreeSet<CitizenId>) {
        let mut lookers: Vec<(u8, CitizenId, HouseholdId)> = self
            .households
            .iter()
            .filter(|(_, h)| h.members.len() == 1 && h.home.is_some_and(|b| self.buildings.contains_key(b)))
            .filter_map(|(hid, h)| {
                let cid = h.members[0];
                let c = self.citizens.get(cid)?;
                let single = self.social.circles.get(&cid).and_then(|k| k.partner()).is_none();
                (PAIR_AGES.contains(&c.age) && !keep.contains(&cid) && unit(mix(c.seed ^ PAIR_SALT, today)) < per_day(PAIR_PER_YEAR) && !c.is_student() && single).then_some((c.age, cid, hid))
            })
            .collect();
        lookers.sort();
        let tick = self.clock.tick;
        let mut i = 0;
        let mut pairs = 0;
        while i + 1 < lookers.len() && pairs < COUPLES_PER_DAY {
            let (a, b) = (lookers[i], lookers[i + 1]);
            if !may_pair(a.0, b.0) {
                i += 1;
                continue;
            }
            i += 2;
            let (host, mover) = if self.households[a.2].money >= self.households[b.2].money { (a, b) } else { (b, a) };
            let home = self.households[host.2].home.expect("a looker has a home");
            if !self.move_into_household(mover.1, host.2) {
                continue;
            }
            pairs += 1;
            self.pair_off(host.1, mover.1);
            let home_name = self.buildings[home].name.clone();
            let (hn, mn) = (self.citizens[host.1].name.clone(), self.citizens[mover.1].name.clone());
            let first = |n: &str| n.split_whitespace().next().unwrap_or("them").to_string();
            {
                let c = &mut self.citizens[mover.1];
                c.remember(tick, format!("Moved in with {} at {home_name}.", first(&hn)));
                c.mood = (c.mood + 0.15).min(1.0);
                c.next_decision_tick = c.next_decision_tick.min(tick + 1);
            }
            let c = &mut self.citizens[host.1];
            c.remember(tick, format!("{} moved in with me.", first(&mn)));
            c.mood = (c.mood + 0.15).min(1.0);
            self.society.life.today.couples += 1;
        }
    }

    /// [r23-life] Citizens per ten years of age (0-9, 10-19, ... 100+).
    pub fn age_pyramid(&self) -> [u32; 11] {
        let mut out = [0u32; 11];
        for c in self.citizens.values() {
            out[(c.age as usize / 10).min(10)] += 1;
        }
        out
    }
}
