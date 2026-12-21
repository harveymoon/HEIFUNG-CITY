//! [land] The market growing the town: densification, firms expanding,
//! homes bought outright and built big.

use super::*;

/// [r25-tall] Where a developer's deal stands after a try: done (the
/// buildings are coming down), waiting on the households' notice, or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DealStep {
    Done,
    Waiting,
    Off,
}

impl World {
    /// Where the city presses for more than stands, developers buy the low
    /// buildings out, pull them down and build bigger: the most pressed
    /// first, a few a day. Residents move, a business closes (the new
    /// building opens as what the market wants).
    pub(in crate::world) fn densify(&mut self) {
        let mut rng = self.erng(erng_salt::DENSIFY);
        // [r25-tall] Yesterday's deals first, where the notice is up.
        self.close_densify_deals(&mut rng);
        if self.estate.pressure.samples < 24 {
            return;
        }
        // A few a day: a town rebuilds a street at a time, not a quarter.
        // [pt-growth] A busy town rebuilds several a day (the old cheap-on-
        // dear-land rule rebuilt whole districts at once on the saturated
        // land value; this is where that growth comes from now).
        let max = (2 + self.buildings.len() / 200).min(6);
        let tick = self.clock.tick;
        let mut cands: Vec<(u8, BuildingId)> = Vec::new();
        let towers_wanted = self.homes_wanted() > 0.0 || self.offices_wanted();
        for (id, b) in self.buildings.iter() {
            // [pt-growth] A developer's own building (a block it assembled
            // or rebuilt before) may be rebuilt taller again as the street
            // gets busier: density feeds on itself. [companies] A local
            // builder's too.
            let developers = b.plot.owner.and_then(|o| self.estate.owners.get(o)).is_some_and(|o| o.kind.builds());
            let free = b.plot.owner.is_none() || developers;
            let form_ok = b.plot.form.is_none() || (developers && b.plot.form == Some(Form::Merged));
            if !matches!(b.land_use, LandUse::Residential | LandUse::Commercial | LandUse::Entertainment) || !form_ok || !free {
                continue;
            }
            if tick.saturating_sub(b.built_tick) < 3 * 1440 || self.may(id, MarketAction::Buy).is_err() {
                continue;
            }
            // [r25-tall] Under another deal already (the land market's
            // offer, a tower's site, a deal of the developers' own).
            if b.notice_until.is_some() || b.redev_offer.is_some() || self.in_densify_deal(id) {
                continue;
            }
            // [r25-dense] Only blocks nobody lives in: an occupied block is
            // the land market's, at its calibrated rate
            // (`redevelopment_pressure`). r25-tall let these developers buy
            // occupied blocks too, outside that rate: redevelopment on the
            // island went from 79 to 141 a month plus 35 assemblies.
            if !b.households.is_empty() {
                continue;
            }
            // [r18-jobs] A firm that has just grown in place is not sold
            // to be pulled down (two groceries were, two days after their
            // new floors).
            if b.extension.is_some_and(|x| x.active || tick < x.done_tick + super::super::job_growth::EXTENSION_COOLDOWN_DAYS * 1440) {
                continue;
            }
            // [pt-growth] Only uses people want more of: a street of homes
            // nobody needs no longer crowds the shops the town is short of
            // out of the day's few tries.
            if self.economy.demand_for(b.land_use) < 0.2 {
                continue;
            }
            // [r42-density] Land for towers wants what it would build at once,
            // where a site can be had and the town would fill it.
            let pf = match if b.floors <= crate::podium::MAX_OLD_FLOORS { self.tall_floors_at(b.lot) } else { None } {
                Some(_) if !towers_wanted => continue,
                Some(_) => match self.podium_plan(b.lot) {
                    Ok((_, floors, _)) => floors,
                    Err(_) => continue,
                },
                None => self.pressure_floors(b.lot),
            };
            if pf >= b.floors.saturating_mul(2).max(b.floors + 3) {
                cands.push((pf - b.floors, id));
            }
        }
        cands.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        // [r25-tall] A block with households in it may be bought too: its
        // households get notice, the deal is kept (`EstateMarket::deals`)
        // and this developer closes it when the notice is up. A deal made
        // counts against the day's few the day it is made, notice or not,
        // so the developers rebuild no faster than before; the land
        // market's own pressure is `redevelopment_pressure`.
        let mut done = 0;
        for (gap, bid) in cands.into_iter().take(max * 3) {
            if done >= max {
                break;
            }
            let (lu, lot, old) = {
                let b = &self.buildings[bid];
                (b.land_use, b.lot, b.floors)
            };
            // Only while people want more of it here.
            let demand = self.economy.demand_for(lu);
            if demand < 0.2 {
                continue;
            }
            let chance = ((gap as f32 / 8.0).min(1.0) * (0.3 + demand)).clamp(0.05, 0.85);
            if rng.random::<f32>() >= chance {
                continue;
            }
            // [r42-density] Land for towers builds the tower, not the next
            // step up to one; while the town has no use for one it waits.
            if self.tall_floors_at(lot).is_some() {
                done += self.raise_podium(lot, &mut rng).is_some() as usize;
                continue;
            }
            let cap = self.height_cap(lot);
            if cap < old + 2 {
                continue;
            }
            // [pt-growth] Small plots are bought up together for one bigger
            // building; a big plot (or one with no small neighbours to buy)
            // is rebuilt on its own.
            let (mut step, mut lots) = self.assemble_step(bid, None, &mut rng);
            if step == DealStep::Off {
                lots.clear();
                step = self.buy_out_step(bid, &mut rng, None);
            }
            match step {
                DealStep::Done => done += 1,
                DealStep::Waiting => {
                    done += 1;
                    let day = self.clock.day();
                    self.estate.deals.insert(bid, crate::estate::DensifyDeal { day, lots });
                    self.estate.stats.densify_deals_total += 1;
                }
                DealStep::Off => {}
            }
        }
    }

    /// [r25-tall] `bid` is a densifying developer's deal or one of the
    /// plots a deal takes in.
    pub(in crate::world) fn in_densify_deal(&self, bid: BuildingId) -> bool {
        if self.estate.deals.is_empty() {
            return false;
        }
        let Some(lot) = self.buildings.get(bid).map(|b| b.lot) else { return false };
        self.estate.deals.contains_key(&bid) || self.estate.deals.values().any(|d| d.lots.contains(&lot))
    }

    /// [r25-tall] The densifying developers' deals waiting on a notice:
    /// closed when it is up (the buildings come down, the new one goes
    /// up); off when a notice lapsed, the deal has run twice the notice,
    /// or the sums no longer work, and its notices are then withdrawn.
    pub(in crate::world) fn close_densify_deals(&mut self, rng: &mut SimRng) {
        let today = self.clock.day();
        let deals: Vec<(BuildingId, crate::estate::DensifyDeal)> = self.estate.deals.iter().map(|(b, d)| (*b, d.clone())).collect();
        for (bid, deal) in deals {
            let blocks: Vec<BuildingId> = std::iter::once(bid).chain(deal.lots.iter().filter_map(|l| self.lots.get(*l).and_then(|l| l.building))).collect();
            let gone = self.buildings.get(bid).is_none_or(|b| !b.operating() || b.redev_offer.is_some());
            let stale = today > deal.day + 2 * crate::citizens::EVICTION_NOTICE_DAYS + 2;
            // A notice withdrawn or lapsed (`daily_update`) with people still in.
            let lapsed = blocks.iter().filter_map(|b| self.buildings.get(*b)).any(|b| b.land_use == LandUse::Residential && !b.households.is_empty() && b.notice_until.is_none());
            let step = if gone || stale || lapsed {
                DealStep::Off
            } else if deal.lots.is_empty() {
                self.buy_out_step(bid, rng, None)
            } else {
                self.assemble_step(bid, Some(&deal.lots), rng).0
            };
            match step {
                DealStep::Waiting => {}
                DealStep::Done => {
                    self.estate.deals.remove(&bid);
                    self.estate.stats.densify_deals_closed_total += 1;
                }
                DealStep::Off => {
                    self.estate.deals.remove(&bid);
                    self.estate.stats.densify_deals_off_total += 1;
                    for b in blocks {
                        // Not a notice another deal stands on (a tower's
                        // site, the land market's offer).
                        let theirs = self.buildings.get(b).is_some_and(|x| x.redev_offer.is_some() || self.estate.reserved.contains_key(&x.lot));
                        if !theirs {
                            self.withdraw_notice(b);
                        }
                    }
                }
            }
        }
    }

    /// [pt-growth] Lot assembly: `bid` stands on a small plot where the
    /// land density asks for at least `ASSEMBLY_MIN_FLOORS`; a developer
    /// buys it with two to four small, low neighbours of the same use
    /// (vacant ones too) that make one compact block, pulls them all down
    /// and puts up one building across them, as tall as the land density
    /// and the neighbours allow. Its residents and its neighbours' move
    /// out (and remember why), businesses pack up to move. True if it went
    /// ahead.
    pub fn assemble_plots(&mut self, bid: BuildingId, rng: &mut SimRng) -> bool {
        self.assemble_step(bid, None, rng).0 == DealStep::Done
    }

    /// [r25-tall] `assemble_plots` as a deal: done, waiting on the
    /// households' notice (with the neighbours' plots it takes, to close
    /// it on later as `fixed`), or off.
    pub(in crate::world) fn assemble_step(&mut self, bid: BuildingId, fixed: Option<&[LotId]>, rng: &mut SimRng) -> (DealStep, Vec<LotId>) {
        let off = (DealStep::Off, Vec::new());
        let Some(b) = self.buildings.get(bid) else { return off };
        let (lu, lot, old_floors) = (b.land_use, b.lot, b.floors);
        if !matches!(lu, LandUse::Residential | LandUse::Commercial) || b.plot.merged() || old_floors > ASSEMBLY_MAX_OLD_FLOORS || self.may(bid, MarketAction::Buy).is_err() {
            return off;
        }
        if self.lots.get(lot).is_none_or(|l| l.area() >= ASSEMBLY_SMALL_LOT || l.landlocked) {
            return off;
        }
        if self.estate.reserved.contains_key(&lot) {
            return off;
        }
        // [r25-tall] On ground since zoned for another use nothing of the
        // old use is assembled: the buy-out clears the lot for its new
        // zone (`buy_out_and_rebuild`; r25-keep's review).
        if self.estate.rezoned.contains_key(&lot) {
            return off;
        }
        let cap = self.height_cap(lot);
        let want = self.pressure_floors(lot).min(cap);
        if want < ASSEMBLY_MIN_FLOORS.max(old_floors + 2) {
            return off;
        }
        let owner = b.plot.owner;
        let tick = self.clock.tick;
        // A plot that may join: small, not promised, not rezoned; its
        // building (if any) no form, not new, open, low and under no other
        // deal (`mine`: a plot of this deal, under its notice already).
        let joinable = |w: &World, l: LotId, mine: bool| -> bool {
            let Some(x) = w.lots.get(l) else { return false };
            if x.area() >= ASSEMBLY_SMALL_LOT * 1.5 || w.estate.reserved.contains_key(&l) || w.estate.rezoned.contains_key(&l) {
                return false;
            }
            let Some(o) = x.building else { return true };
            let Some(ob) = w.buildings.get(o) else { return false };
            if ob.plot.form.is_some() || tick.saturating_sub(ob.built_tick) < 3 * 1440 || ob.redev_offer.is_some() {
                return false;
            }
            // [r25-dense] Nor a block people live in (see `densify`).
            if !ob.households.is_empty() && !mine {
                return false;
            }
            mine || (ob.notice_until.is_none() && !w.in_densify_deal(o))
        };
        let picked: Vec<LotId> = match fixed {
            Some(lots) => {
                // The deal's plots as agreed: all still to be had, of its
                // use, the buildings low and for sale, still one block.
                let ok = lots.iter().all(|l| {
                    joinable(self, *l, true)
                        && self.lots[*l].land_use == lu
                        && self.lots[*l].building.is_none_or(|o| self.buildings.get(o).is_some_and(|ob| ob.operating() && ob.floors <= ASSEMBLY_MAX_OLD_FLOORS) && self.may(o, MarketAction::Buy).is_ok())
                });
                let others: Vec<&Lot> = lots.iter().filter_map(|i| self.lots.get(*i)).collect();
                if !ok || others.len() != lots.len() || merged_lot_within(&self.lots[lot], &others, ASSEMBLY_HULL_SLACK).is_none() {
                    return off;
                }
                lots.to_vec()
            }
            None => {
                // Grow the block a plot at a time, cheapest touching plot first.
                let mut ours = vec![lot];
                while ours.len() < ASSEMBLY_MAX_LOTS {
                    let mut added = false;
                    for (_, l) in self.plots_next_to(&ours, lu, ASSEMBLY_MAX_OLD_FLOORS, owner) {
                        if !joinable(self, l, false) {
                            continue;
                        }
                        let others: Vec<&Lot> = ours.iter().skip(1).chain(std::iter::once(&l)).filter_map(|i| self.lots.get(*i)).collect();
                        if merged_lot_within(&self.lots[lot], &others, ASSEMBLY_HULL_SLACK).is_none() {
                            continue;
                        }
                        ours.push(l);
                        added = true;
                        break;
                    }
                    if !added {
                        break;
                    }
                }
                if ours.len() < ASSEMBLY_MIN_LOTS {
                    return off;
                }
                ours[1..].to_vec()
            }
        };
        let ours: Vec<LotId> = std::iter::once(lot).chain(picked.iter().copied()).collect();
        let value = self.lot_value(lot);
        let mut tier = Tier::for_land_value(value);
        if lu == LandUse::Residential {
            tier = self.residential_tier(tier);
            if self.short_of_cheap_homes_now() {
                tier = tier.min(self.buildings[bid].tier);
            }
        }
        if let Some(l) = self.buildings[bid].look {
            tier = self.look_tier_on(l, lu, tier, lot);
        }
        // [r25-dense] No higher than the assembled block carries.
        let carry = crate::towers::floors_for_plot(ours.iter().filter_map(|l| self.lots.get(*l)).map(|l| l.area()).sum(), lu, true);
        let floors = self.pick_floors(lot, lu, tier).max(want.min(ASSEMBLY_MIN_FLOORS + 2)).clamp(ASSEMBLY_MIN_FLOORS, cap.min(carry).max(ASSEMBLY_MIN_FLOORS));
        // The sum must pay: every plot at its price against the new block
        // (its land and the homes or jobs across all the plots).
        let price = self.sale_price(bid) + self.plots_price(&picked);
        let area: f32 = ours.iter().filter_map(|l| self.lots.get(*l)).map(|l| l.area()).sum();
        let mut n = self.buildings[bid].clone();
        n.tier = tier;
        n.floors = floors;
        n.construction = None;
        n.demolition = None;
        n.put_business(None);
        n.plot.form = Some(Form::Merged);
        n.plot.extra_lots = picked.clone();
        n.ground = area;
        n.recompute_capacity();
        // [r25-dense] No net loss of homes: the new block holds at least
        // the homes standing on its plots.
        if lu == LandUse::Residential {
            let old: u32 = std::iter::once(bid).chain(picked.iter().filter_map(|l| self.lots.get(*l).and_then(|l| l.building))).filter_map(|b| self.buildings.get(b)).map(|b| b.homes as u32).sum();
            if (n.homes as u32) < old {
                return off;
            }
        }
        let worth = Self::worth_new(area, value, &n);
        if worth < price * 1.2 {
            return off;
        }
        // [r21-homeless] Not while its tenants would have nowhere to go.
        let blocks: Vec<BuildingId> = std::iter::once(bid).chain(picked.iter().filter_map(|l| self.lots.get(*l).and_then(|l| l.building))).collect();
        let tenants = blocks.iter().filter_map(|b| self.buildings.get(*b)).map(|b| b.households.len()).sum();
        let noticed = blocks.iter().any(|b| self.buildings.get(*b).is_some_and(|b| b.notice_until.is_some()));
        if !noticed && !self.can_rehouse(tenants) {
            return off;
        }
        // [r21-homeless] Its households get notice first; the deal goes
        // through once they have left or the notice has run out.
        let mut clear = true;
        for b in blocks {
            clear &= self.notice_cleared(b);
        }
        if !clear {
            return (DealStep::Waiting, picked);
        }
        let dev = self.builder_for(lot, rng);
        let dev_name = self.estate.owners.get(dev).map(|o| o.name.clone()).unwrap_or_default();
        let (name, had_business) = (self.buildings[bid].name.clone(), self.buildings[bid].business().is_some());
        let memory = format!("{dev_name} bought up {name} and the houses next to it for a new block of {floors} floors. We had to go.");
        if had_business {
            self.pack_business(bid, &format!("{dev_name}'s new block"));
        }
        self.settle_sale_to(bid, Some(dev));
        self.buildings[bid].plot.form = Some(Form::Merged);
        self.take_plots_for(bid, &picked, &memory, crate::buildings::DemolitionReason::Assembly);
        self.redevelop_with(bid, tier, floors, value, memory, false);
        self.tag_demolition(bid, crate::buildings::DemolitionReason::Assembly);
        if had_business || lu == LandUse::Commercial {
            // [r25-stories] What the rebuild is now (a works rebuilt where
            // no industry may go up is commercial: `redevelop_with`).
            let (jobs, lu) = (self.buildings[bid].planned_capacity().1, self.buildings[bid].land_use);
            let kind = self.pick_business_kind(lu, jobs);
            // [r25-empireind] Not a trade the story bars here.
            let kind = self.allowed_or_light(self.buildings[bid].lot, kind, jobs);
            self.set_business(bid, kind.map(|k| Business::new(k, jobs)));
        }
        self.give_to(bid, dev, price);
        let s = &mut self.estate.stats;
        s.assemblies_total += 1;
        s.assembled_lots_total += ours.len() as u32;
        s.buyouts_total += 1;
        s.buyouts_today += 1;
        let (tick, pos) = (self.clock.tick, self.lots.get(lot).map(|l| l.center).unwrap_or_default());
        self.skyline.push_news(tick, format!("{dev_name} buys {} plots round {name} for {}-floor block", ours.len(), crate::names::a(&floors.to_string())), pos, Some(bid));
        (DealStep::Done, picked)
    }

    /// [r21-homeless] Free homes the town could rehouse tenants in today:
    /// free Low and Mid homes in open buildings, less the households
    /// already on the street waiting for one. A developer may empty a
    /// block of homes (a rebuild, an assembly, a cheap block on dear land
    /// redeveloped) only when its households fit in this room; otherwise
    /// every one of them joins the camps. Harvey's new city: the housing
    /// crisis held back 23 such blocks (492 households) while it lasted,
    /// and the night the homeless fell under its 2% line all of them came
    /// down at once (homeless 167 -> 541).
    pub fn rehousing_room(&self) -> i64 {
        self.housing_slack().rehousing_room()
    }

    /// [r37-econ] (audit item 64) The cheap-homes counts, counted in one
    /// pass: free Low and Mid homes in open blocks and the households on
    /// the street waiting for one. `rehousing_room`, `free_cheap_homes` and
    /// `short_of_cheap_homes` each read their own meaning off it.
    pub fn housing_slack(&self) -> HousingSlack {
        let mut s = HousingSlack::default();
        for b in self.buildings.values() {
            if b.land_use == LandUse::Residential && b.tier < Tier::High && b.construction.is_none() && b.annex.is_none() && b.operating() {
                match b.tier {
                    Tier::Low => s.free_low += b.free_homes() as u32,
                    _ => s.free_mid += b.free_homes() as u32,
                }
            }
        }
        s.waiting = self.households.values().filter(|h| h.home.is_none() && !h.members.is_empty()).count() as u32;
        s
    }

    /// [r21-homeless] Whether `households` put out of their homes today
    /// would find others (see [`World::rehousing_room`]).
    pub fn can_rehouse(&self, households: usize) -> bool {
        households == 0 || self.rehousing_room() >= households as i64
    }

    /// [pt-growth] People in town (on the street, or turned away at the
    /// edge) who could not find a home they can afford.
    /// [r25-tall] ... and only while the cheap homes standing free would
    /// not take them in: households under notice count as demand while
    /// they search, and a town with cheap homes to spare is not short of
    /// them (a cheap block on dear land was rebuilt cheap again and again
    /// on that count: r25-tall's review).
    pub fn short_of_cheap_homes(&self) -> bool {
        let demand = self.economy.housing_demand_by_tier[Tier::Low.index()];
        let homeless = self.homeless_people();
        if demand <= 2.0 && homeless <= 20 {
            return false;
        }
        let s = self.housing_slack();
        (s.free_low as f32) < (s.waiting as f32).max(demand)
    }

    /// [r25-dense] [`World::short_of_cheap_homes`] once a tick: the
    /// builders' and developers' passes ask it for every building they
    /// put up, and it counts every household and building (r25-tall's
    /// review).
    pub(in crate::world) fn short_of_cheap_homes_now(&mut self) -> bool {
        let tick = self.clock.tick;
        if let Some((t, v)) = self.estate.short_cheap_memo {
            if t == tick {
                return v;
            }
        }
        let v = self.short_of_cheap_homes();
        self.estate.short_cheap_memo = Some((tick, v));
        v
    }

    /// [r25-tall] Free homes in open low-tier blocks.
    pub fn free_cheap_homes(&self) -> u32 {
        self.housing_slack().free_low
    }

    /// [r19-housing] A housing crisis: more than 2% of the town (and over
    /// 20 people) on the street. They stay there because nothing free is
    /// cheap enough (the daily search houses anyone who can pay), so new
    /// homes are built cheap until the camps empty (AUD-4). Not while work
    /// is short (`HOUSING_CRISIS_MAX_JOBLESS`): cheap homes then only bring
    /// more people for the jobs there are not.
    pub fn cheap_homes_crisis(&self) -> bool {
        let homeless = self.homeless_people();
        homeless > HOUSING_CRISIS_MIN && homeless as f32 > self.citizens.len() as f32 * HOUSING_CRISIS_SHARE && self.economy.unemployment_share() < HOUSING_CRISIS_MAX_JOBLESS
    }

    /// [pt-growth] Owners can lose their buildings: a block of homes left
    /// mostly empty for `FORECLOSE_DAYS` (the rents too dear for the street,
    /// the tenants gone elsewhere) while people in town wait for a home
    /// they can afford is sold cheap to a developer, who cuts the rent: one
    /// tier down, refitted (the rent follows), or rebuilt bigger where the
    /// land density asks for it. A few a day.
    pub(in crate::world) fn foreclose_empty(&mut self) {
        let mut rng = self.erng(erng_salt::FORECLOSE);
        let waiting = self.economy.waiting_immigrants > 0 || self.homeless_people() > 0;
        let ids: Vec<BuildingId> = self.buildings.keys().collect();
        let mut sold = 0;
        // [r19-housing] In a housing crisis more empty dear blocks go a day.
        let max_sold = if self.cheap_homes_crisis() { FORECLOSE_PER_DAY_CRISIS } else { 2 };
        for bid in ids {
            let b = &self.buildings[bid];
            if b.land_use != LandUse::Residential || b.homes < 4 || !b.operating() || !b.is_grown() || b.plot.form.is_some_and(|f| f.owner_occupied()) {
                continue;
            }
            let full = b.households.len() as f32 / b.homes.max(1) as f32;
            let empty = full <= FORECLOSE_OCCUPANCY && b.tier > Tier::Low;
            let days = if empty { b.empty_days.saturating_add(1) } else { 0 };
            self.buildings[bid].empty_days = days;
            if days < FORECLOSE_DAYS || !waiting || sold >= max_sold || self.may(bid, MarketAction::Buy).is_err() {
                continue;
            }
            let developers = self.buildings[bid].plot.owner.and_then(|o| self.estate.owners.get(o)).is_some_and(|o| o.kind.builds());
            if developers && !rng.random_bool(0.3) {
                // A developer that already holds it tries the market a while.
                continue;
            }
            let price = self.sale_price(bid) * FORECLOSE_DISCOUNT;
            let lot = self.buildings[bid].lot;
            let dev = self.builder_for(lot, &mut rng);
            let name = self.buildings[bid].name.clone();
            let dev_name = self.estate.owners.get(dev).map(|o| o.name.clone()).unwrap_or_default();
            self.settle_sale_to(bid, Some(dev));
            self.give_to(bid, dev, price);
            let tier = self.buildings[bid].tier;
            let b = &mut self.buildings[bid];
            b.empty_days = 0;
            b.tier = tier.down();
            b.condition = b.condition.max(0.8);
            let seed = self.fresh_seed();
            let value = self.lot_value(self.buildings[bid].lot);
            let b = &mut self.buildings[bid];
            b.seed = seed;
            b.recompute_capacity();
            b.update_rent(value);
            self.events.push(SimEvent::BuildingChanged(bid));
            self.estate.stats.foreclosures_total += 1;
            let (tick, pos) = (self.clock.tick, self.building_lot(bid).map(|l| l.center).unwrap_or_default());
            self.skyline.push_news(tick, format!("{name} stood half empty: its owner lost it to {dev_name}, who is cutting the rents"), pos, Some(bid));
            sold += 1;
        }
    }

    /// A developer buys `bid` at its sale price, pulls it down and builds
    /// bigger at the land's tier. True if it went ahead.
    pub fn buy_out_and_rebuild(&mut self, bid: BuildingId, rng: &mut SimRng) -> bool {
        self.buy_out_step(bid, rng, None) == DealStep::Done
    }

    /// [r25-tall] `buy_out_and_rebuild` as a deal: done, waiting on the
    /// households' notice, or off. `at`: the tier a land market sale
    /// rebuilds at (`RedevCase::tier`: the land's, the district's look
    /// counted), not held down while the town is short of cheap homes: a
    /// cheap block sold because it stands on dear land is not put up cheap
    /// on it again (r25-tall's review: it was, and sold again 12 days on).
    pub(in crate::world) fn buy_out_step(&mut self, bid: BuildingId, rng: &mut SimRng, at: Option<Tier>) -> DealStep {
        if self.may(bid, MarketAction::Buy).is_err() {
            return DealStep::Off;
        }
        // [r25-tall] Its plot is promised to a tower's site already.
        if self.buildings.get(bid).is_some_and(|b| self.estate.reserved.contains_key(&b.lot)) {
            return DealStep::Off;
        }
        let price = self.sale_price(bid);
        let (lu, lot, old_floors, name, had_business) = {
            let b = &self.buildings[bid];
            (b.land_use, b.lot, b.floors, b.name.clone(), b.business().is_some())
        };
        let value = self.lot_value(lot);
        let tier = match at {
            Some(t) => t,
            None => {
                let mut tier = Tier::for_land_value(value);
                if lu == LandUse::Residential {
                    tier = self.residential_tier(tier);
                    // [pt-growth] While people cannot afford a home, cheap
                    // homes are rebuilt cheap (taller, more of them).
                    if self.short_of_cheap_homes_now() {
                        tier = tier.min(self.buildings[bid].tier);
                    }
                }
                if let Some(l) = self.buildings[bid].look {
                    tier = self.look_tier_on(l, lu, tier, lot);
                }
                tier
            }
        };
        // [pt-growth] Built towards the land density a step at a time: up
        // to three times as tall (and two floors) as what stood, never past
        // what it and the neighbours allow, so a street of walk-ups becomes
        // mid-rise and only later (rebuilt again as it gets busier) towers.
        // [r25-dense] No higher than the plot carries (a 136 m² plot was
        // rebuilt to 40 floors: r25-tall's review).
        let cap = self.height_cap(lot).min(self.rebuild_floor_cap(bid));
        let want = self.pressure_floors(lot).min(cap).min(old_floors.saturating_mul(3).saturating_add(2));
        let floors = self.pick_floors(lot, lu, tier).max(old_floors + 1).max(want).min(cap.max(old_floors + 1)).min(old_floors.saturating_mul(3).saturating_add(2).max(old_floors + 1));
        // [r25-dense] (Harvey's answer 3) A block of homes is rebuilt at a
        // higher tier only if it keeps at least as many homes; on a dense,
        // full, cheap block it stays Low. No tier keeps them: no sale.
        let Some((tier, floors)) = self.rebuild_keeping_homes(bid, tier, floors, cap.max(old_floors + 1)) else {
            self.estate.stats.held_for_homes_total += 1;
            return DealStep::Off;
        };
        // A better use, or no sale: what the new building is worth (land
        // and structure, no goodwill yet) must clear the price by a fifth.
        // A thriving business's goodwill keeps it off the market.
        if self.value_of_new(bid, tier, floors) < price * 1.2 {
            return DealStep::Off;
        }
        // [r21-homeless] Not while its tenants would have nowhere to go, and
        // only after their notice.
        if self.buildings[bid].notice_until.is_none() && !self.can_rehouse(self.buildings[bid].households.len()) {
            return DealStep::Off;
        }
        if !self.notice_cleared(bid) {
            return DealStep::Waiting;
        }
        // [r42-density] On land for towers, a tower, with the plots next
        // door that can be had.
        if !self.estate.rezoned.contains_key(&lot) && self.raise_podium(lot, rng).is_some() {
            self.estate.stats.buyouts_total += 1;
            self.estate.stats.buyouts_today += 1;
            return DealStep::Done;
        }
        // [companies] Bought by a local builder (the nearest, or a new one).
        let dev = self.builder_for(lot, rng);
        if self.buildings[bid].plot.owner.and_then(|o| self.estate.owners.get(o)).is_some_and(|o| o.kind.builds()) {
            self.estate.stats.redensified_total += 1;
        }
        let dev_name = self.estate.owners.get(dev).map(|o| o.name.clone()).unwrap_or_default();
        let memory = format!("{name} was sold to {dev_name} for ${:.0}k and is coming down for something bigger. We had to go.", price / 1000.0);
        // [relocate] The business looks for a new place.
        if had_business {
            self.pack_business(bid, &format!("{dev_name}'s rebuild"));
        }
        self.settle_sale_to(bid, Some(dev));
        // [r25-keep] (PT30-13) On ground since zoned for another use the
        // developer does not rebuild the old use: the building comes down,
        // the lot takes its new zone (`settle_rezoned_lots`) and what that
        // zone wants is built there. This is how a rezoning arrives.
        if self.estate.rezoned.contains_key(&lot) {
            self.demolish_with(bid, None, Some(&memory));
            self.tag_demolition(bid, crate::buildings::DemolitionReason::Redevelopment);
            self.estate.stats.buyouts_total += 1;
            self.estate.stats.buyouts_today += 1;
            return DealStep::Done;
        }
        self.redevelop_with(bid, tier, floors, value, memory, false);
        self.tag_demolition(bid, crate::buildings::DemolitionReason::Redevelopment);
        if had_business {
            // The old business closes with the sale; the new building
            // opens as what the market wants now ([r25-stories] for what
            // the rebuild is: `redevelop_with` makes a works commercial
            // where no industry may go up).
            let (jobs, lu) = (self.buildings[bid].planned_capacity().1, self.buildings[bid].land_use);
            let kind = self.pick_business_kind(lu, jobs);
            // [r25-empireind] Not a trade the story bars here.
            let kind = self.allowed_or_light(self.buildings[bid].lot, kind, jobs);
            self.set_business(bid, kind.map(|k| Business::new(k, jobs)));
            self.fit_business_name(bid);
        }
        self.give_to(bid, dev, price);
        self.estate.stats.buyouts_total += 1;
        self.estate.stats.buyouts_today += 1;
        DealStep::Done
    }

    /// The "wants to expand" trigger: the business says so itself
    /// (`Business::wants_expand`, set by the economy's pressures: a gallery
    /// with enough donations), or, generically, it is open, has paid its
    /// way for its last three days with room to spare, holds cash for the
    /// move and is mostly staffed.
    pub fn wants_to_expand(&self, bid: BuildingId) -> bool {
        let Some(b) = self.buildings.get(bid) else { return false };
        let Some(z) = &b.business() else { return false };
        if z.wants_expand && !z.closed && b.operating() {
            return true;
        }
        if z.closed || !b.operating() || b.is_derelict() || z.days_open < 6 {
            return false;
        }
        z.trading(3, 1.1, true) && b.staffed_at(0.7) && z.money >= 400.0 + 60.0 * b.jobs as f32
    }

    /// Successful firms grow, two a day at most: branch kinds open a
    /// branch across the city, the rest buy the plot next door; [companies]
    /// shops and fleet yards buy next door first, then open more across
    /// town (`World::grow_firm`).
    pub(in crate::world) fn expand_firms(&mut self) {
        let mut rng = self.erng(erng_salt::EXPAND_FIRMS);
        let mut cands: Vec<(f32, BuildingId)> = self
            .buildings
            .iter()
            .filter(|(_, b)| b.business().is_some() && !b.is_special() && b.plot.pending_lots.is_empty())
            .map(|(id, b)| (b.business().map_or(0.0, |z| z.money), id))
            .collect();
        cands.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut done = 0;
        for (_, bid) in cands {
            if done >= 2 {
                break;
            }
            if !self.wants_to_expand(bid) || !rng.random_bool(0.2) {
                continue;
            }
            // [companies] Shops and yards grow next door, then across town.
            let grew = self.grow_firm(bid);
            if grew {
                done += 1;
            }
        }
    }

    /// A branch of the firm at `bid` on a vacant lot of its land use, as
    /// far as can be from the firm's other properties (at least 450 m), so
    /// the chain scatters across the city. The firm pays 1,500.
    pub fn open_branch(&mut self, bid: BuildingId) -> Option<BuildingId> {
        let (kind, lu) = {
            let b = self.buildings.get(bid)?;
            (b.business()?.kind, b.land_use)
        };
        let owner = self.firm_of(bid)?;
        let mine: Vec<Vec2> = self.estate.owners[owner].properties.iter().filter_map(|p| self.building_lot(*p)).map(|l| l.center).collect();
        let cap = 1 + self.citizens.len() / 1500;
        if mine.len() > cap.min(6) {
            return None;
        }
        let taxi = kind == BusinessKind::TaxiCompany;
        let mut best: Option<(f32, LotId)> = None;
        for (lid, l) in self.lots.iter() {
            if !self.lot_free_for(lid, SiteRule::STREET) {
                continue;
            }
            let ok_use = if taxi { matches!(l.land_use, LandUse::Commercial | LandUse::Industrial) && l.car_segment.is_some() && l.area() >= crate::taxi::YARD_MIN_AREA } else { l.land_use == lu };
            if !ok_use {
                continue;
            }
            let d = mine.iter().map(|m| m.distance(l.center)).fold(f32::MAX, f32::min);
            if d < 450.0 {
                continue;
            }
            if best.is_none_or(|(bd, bl)| d > bd || (d == bd && lid < bl)) {
                best = Some((d, lid));
            }
        }
        let (_, lot) = best?;
        let n = self.estate.owners[owner].properties.len() + 1;
        let firm = self.estate.owners[owner].name.clone();
        let name = format!("{firm} #{n}");
        let branch = if taxi { self.build_taxi_company(lot, name.clone())? } else { self.build_on_as(lot, Some(kind))? };
        if !taxi {
            self.buildings[branch].name = name;
        }
        // [ledger] The fit-out, paid by the firm's first business.
        if self.business_account(bid).is_some() {
            self.transfer(Account::Business(bid), Account::Outside, 1500.0, Kind::Building);
        }
        self.give_to(branch, owner, 1500.0);
        self.estate.stats.branches_total += 1;
        Some(branch)
    }

    /// The firm at `bid` buys the plot next door (two for oil and farms),
    /// even landlocked backland, and rebuilds across them as one: an oil
    /// field without a fence between wells, a bigger factory or datacentre,
    /// a mega hotel, a gallery grown into a museum. True if it bought.
    pub fn expand_into_neighbours(&mut self, bid: BuildingId) -> bool {
        let Some(b) = self.buildings.get(bid) else { return false };
        let Some(kind) = b.business().map(|z| z.kind) else { return false };
        let Some(form) = expansion_form(kind) else { return false };
        if !b.plot.pending_lots.is_empty() || b.construction.is_some() || b.plot.tower.is_some() || b.plot.megablock.is_some() {
            return false;
        }
        // [r25-tall] A firm on ground since zoned for another use does not
        // rebuild bigger in its old use there; [r25-stories] nor a works
        // where no industry may go up (the Empire District).
        if self.estate.rezoned.contains_key(&b.lot) || self.works_barred(bid) {
            return false;
        }
        // [land-assembly] Open-ground trades spread over the land round
        // them without closing.
        if self.grows_over_land(bid) {
            return self.grow_site_in_place(bid);
        }
        // A multi-storey car park does not rebuild over its neighbours.
        if kind == BusinessKind::Parking {
            return false;
        }
        let ours = b.plot.lots(b.lot);
        let cap = crate::estate::site_cap(kind);
        if ours.len() >= cap {
            return false;
        }
        let lu = self.lots.get(b.lot).map_or(b.land_use, |l| l.land_use);
        let floors = b.floors;
        let owner = self.firm_of(bid);
        let want = if matches!(kind, BusinessKind::OilWell | BusinessKind::GrainFarm | BusinessKind::VertFarm | BusinessKind::Dairy) { 2 } else { 1 };
        let mut picked: Vec<LotId> = Vec::new();
        for (_, lid) in self.plots_next_to(&ours, lu, floors.saturating_add(1), owner) {
            if picked.len() >= want || ours.len() + picked.len() >= cap {
                break;
            }
            let all: Vec<&Lot> = ours.iter().chain(picked.iter()).chain(std::iter::once(&lid)).skip(1).filter_map(|l| self.lots.get(*l)).collect();
            if merged_lot(&self.lots[ours[0]], &all).is_none() {
                continue;
            }
            picked.push(lid);
        }
        if picked.is_empty() {
            return false;
        }
        let price: f64 = self.plots_price(&picked);
        let name = self.buildings[bid].name.clone();
        let tier = self.buildings[bid].tier.max(Tier::for_land_value(self.lot_value(self.buildings[bid].lot)));
        let new_floors = match form {
            Form::MegaHotel => floors.max(5) + 3,
            Form::Museum => floors.clamp(2, 4) + 1,
            Form::Tower => floors,
            _ if lu == LandUse::Industrial => floors,
            _ => floors + 1,
        };
        let value = self.lot_value(self.buildings[bid].lot);
        self.buildings[bid].plot.form = Some(form);
        let memory = format!("{name} bought the plot next door to grow. Our building is coming down.");
        self.take_plots(bid, &picked, &memory);
        self.redevelop_with(bid, tier, new_floors, value, format!("{name} is closed while it rebuilds bigger."), true);
        self.tag_demolition(bid, crate::buildings::DemolitionReason::Expansion);
        if let Some(o) = owner {
            if let Some(o) = self.estate.owners.get_mut(o) {
                o.spent += price;
            }
        }
        if let Some(z) = self.buildings.get(bid).and_then(|b| b.business()) {
            let fee = (price as f32 * 0.01).min(z.money.max(0.0));
            self.transfer(Account::Business(bid), Account::Outside, fee, Kind::PropertySale);
        }
        self.estate.stats.merges_total += 1;
        true
    }

    /// A well-off family buys two plots side by side in a quiet, good
    /// suburb and builds one big house with a pool: at most one a day, and
    /// one for every six well-off households.
    pub(in crate::world) fn build_mcmansions(&mut self) {
        let mut rng = self.erng(erng_salt::MCMANSIONS);
        if !rng.random_bool(0.3) {
            return;
        }
        let rich: Vec<(f32, HouseholdId)> = {
            let owners: Vec<HouseholdId> = self.estate.owners.values().filter_map(|o| if let OwnerKind::Household { household } = o.kind { Some(household) } else { None }).collect();
            let mut v: Vec<(f32, HouseholdId)> = self
                .households
                .keys()
                .filter(|h| !owners.contains(h))
                .filter(|h| self.households[*h].members.iter().all(|m| !self.estate.is_elite(*m)))
                .map(|h| (self.household_income(h), h))
                .filter(|(i, _)| *i >= 220.0)
                .collect();
            v.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
            v
        };
        let built = self.buildings.values().filter(|b| b.plot.form == Some(Form::McMansion)).count();
        if rich.is_empty() || built >= 1 + rich.len() / 6 {
            return;
        }
        let Some(pair) = self.mcmansion_site() else { return };
        let hid = rich[0].1;
        let family = self.households[hid].members.first().and_then(|m| self.citizens.get(*m)).map(|c| c.name.split_whitespace().last().unwrap_or("").to_string()).unwrap_or_default();
        let owner = self.new_owner(format!("the {family} family"), OwnerKind::Household { household: hid });
        if self.acquire(&pair, Form::McMansion, owner, Some(hid), 2, &format!("The {family} family bought our place to build a big house. We had to go.")).is_some() {
            self.estate.stats.mcmansions_total += 1;
        }
    }

    /// Two touching residential plots in a low-density, well-valued block,
    /// empty or holding low homes the market may buy, that make one compact
    /// plot. The best valued first.
    pub(in crate::world) fn mcmansion_site(&self) -> Option<Vec<LotId>> {
        let mut cands: Vec<(f32, LotId)> = Vec::new();
        for (lid, l) in self.lots.iter() {
            // [r4-oldstone] In a historic district too, on empty plots only
            // (`World::may` keeps its standing houses): the Old Town's big
            // house is a stone manor.
            if l.land_use != LandUse::Residential || !self.site_clear(lid, SiteRule::ANY) {
                continue;
            }
            if self.pressure_floors(lid) > LOW_DENSITY_FLOORS {
                continue;
            }
            let value = self.land_value.for_use(l.center, LandUse::Residential);
            if value < 0.45 {
                continue;
            }
            let ok = match l.building {
                None => true,
                Some(b) => self.neighbour_building_ok(b, &PlotBar { max_floors: 2, below_high: true, unowned: true, ..PlotBar::ANY }),
            };
            if ok {
                cands.push((value, lid));
            }
        }
        cands.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        cands.truncate(60);
        for i in 0..cands.len() {
            let a = &self.lots[cands[i].1];
            if a.landlocked || !a.car_access() {
                continue;
            }
            for j in 0..cands.len() {
                if i == j {
                    continue;
                }
                let b = &self.lots[cands[j].1];
                if a.center.distance(b.center) < 90.0 && lots_touch(a, b) && merged_lot(a, &[b]).is_some() {
                    return Some(vec![cands[i].1, cands[j].1]);
                }
            }
        }
        None
    }

    /// Buy `plots` for one owner-occupied house of `form`: the first plot
    /// with a building on it is rebuilt (or, all being empty, a site opens
    /// on the first), the rest are cleared and join it. `buyer` moves in
    /// when it is done.
    pub(super) fn acquire(&mut self, plots: &[LotId], form: Form, owner: OwnerId, buyer: Option<HouseholdId>, floors: u8, memory: &str) -> Option<BuildingId> {
        let primary = plots.iter().copied().find(|l| self.lots.get(*l).is_some_and(|x| x.building.is_some() && !x.landlocked)).or_else(|| plots.iter().copied().find(|l| self.lots.get(*l).is_some_and(|x| !x.landlocked)))?;
        let price: f64 = self.plots_price(&plots);
        let value = self.lot_value(primary);
        let bid = match self.lots[primary].building {
            Some(b) => {
                // [relocate] A business on the plot looks for a new place.
                let why = match form {
                    Form::Mansion => "a billionaire's estate".to_string(),
                    _ => "a family's new house".to_string(),
                };
                self.pack_business(b, &why);
                self.settle_sale(b);
                self.buildings[b].plot.form = Some(form);
                self.buildings[b].plot.buyer = buyer;
                self.buildings[b].land_use = LandUse::Residential;
                self.buildings[b].put_business(None);
                self.redevelop_with(b, Tier::High, floors, value, memory.to_string(), false);
                self.tag_demolition(b, crate::buildings::DemolitionReason::Estate);
                b
            }
            None => {
                // [r4-decks] Under a raised road: what fits below its deck.
                let floors = self.deck_cap_plots(plots).map_or(floors, |cap| floors.min(cap.max(1)));
                let seed = self.fresh_seed();
                let name = {
                    let mut rng = self.erng(erng_salt::ACQUIRE_NAME);
                    names::building_name(&mut rng, LandUse::Residential)
                };
                let mut b = Building::new(primary, LandUse::Residential, floors, Tier::High, seed, name, self.clock.tick, value);
                b.plot.form = Some(form);
                b.plot.buyer = buyer;
                b.construction = Some(Construction::new(Construction::days_for(floors + 2, Tier::High)));
                b.recompute_capacity();
                b.update_rent(value);
                let id = self.buildings.insert(b);
                self.lots[primary].building = Some(id);
                self.events.push(SimEvent::BuildingBuilt(id));
                self.order_materials(id);
                id
            }
        };
        // [r4-brick] Built in the district's look from the start (the daily
        // facelift would give it later): a Foundry Row big house is a loft
        // estate, not a McMansion refitted after the fact.
        self.buildings[bid].look = self.district_look_for(primary, LandUse::Residential);
        if form == Form::Mansion {
            let n = self.estate.owners.get(owner).map(|o| o.name.clone()).unwrap_or_default();
            self.buildings[bid].name = format!("{n} Estate");
        }
        let rest: Vec<LotId> = plots.iter().copied().filter(|l| *l != primary).collect();
        self.take_plots_for(bid, &rest, memory, crate::buildings::DemolitionReason::Estate);
        self.give_to(bid, owner, price);
        Some(bid)
    }

    /// A building finished: whoever bought it moves in; a mansion starts
    /// its NIMBY pull. Called from `finish_construction`.
    pub(in crate::world) fn estate_finished(&mut self, bid: BuildingId) {
        // [supertall] A league tower tops out: the record book and the news.
        self.tower_finished(bid);
        let Some(b) = self.buildings.get(bid) else { return };
        let (form, buyer) = (b.plot.form, b.plot.buyer);
        if let Some(hid) = buyer.filter(|h| self.households.contains_key(*h)) {
            if self.households[hid].home != Some(bid) {
                let free = self.buildings[bid].free_homes() > 0;
                if free {
                    self.move_household(hid, bid, "Moved into our own place: {}. Ours, bought outright.");
                }
            }
        }
        if form == Some(Form::Mansion) {
            let center = self.footprint(bid).map(|l| l.center).unwrap_or_default();
            self.estate.nimby.retain(|n| n.mansion != bid);
            self.estate.nimby.push(Nimby { center, radius: NIMBY_RADIUS.min(NIMBY_MAX_RADIUS), strength: NIMBY_LIFT, mansion: bid, price_out_left: NIMBY_PRICE_OUT_CAP });
            self.estate.stats.mansions_total += 1;
        }
        // [rich] The garage fills.
        self.fill_garage(bid);
    }
}

/// [r37-econ] (audit item 64) The town's cheap-housing slack, counted once
/// (`World::housing_slack`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HousingSlack {
    /// Free homes in open Low-tier blocks.
    pub free_low: u32,
    /// Free homes in open Mid-tier blocks.
    pub free_mid: u32,
    /// Households in town with no home, waiting for one.
    pub waiting: u32,
}

impl HousingSlack {
    /// [r21-homeless] Room to rehouse tenants put out today: free Low and
    /// Mid homes less the households already waiting.
    pub fn rehousing_room(&self) -> i64 {
        (self.free_low + self.free_mid) as i64 - self.waiting as i64
    }
}
