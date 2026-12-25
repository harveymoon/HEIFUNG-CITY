//! [r46-estates] An estate from the first plot to the last block: a
//! developer takes the ground, clears it by the rules every buyer keeps
//! (notice first, `World::notice_cleared`), lays it out anew, and the
//! city's builders put the blocks up phase by phase.

use super::*;
use crate::bank::{Account, Kind};
use crate::housing::names;

/// Days a developer waits for a street's families to leave and its houses to
/// come down before the deal is off.
const CLEAR_DAYS: u32 = 16;
/// The blocks of a phase have got this far before the next one starts: the
/// frames topped out, the crews free.
const TOPPED_OUT: f32 = 0.7;
/// The chance that a developer looks at open ground before the day's next
/// houses go up on it, and the chance a night, while the town is short of
/// homes, that one looks at a street of old houses instead.
const FIRST_LOOK: f32 = 0.5;
const LIVED_IN_CHANCE: f32 = 0.1;

/// What kind of estate, and where.
#[derive(Clone, Debug, Default)]
pub struct HousingOrder {
    /// Only within so many meters of here.
    pub near: Option<(Vec2, f32)>,
    pub plan: Option<BlockPlan>,
    /// What may stand on the ground.
    pub bar: HousingBar,
    /// Most blocks.
    pub most: Option<usize>,
    /// Decides what is left to luck.
    pub seed: u64,
}

impl World {
    // ── starting one ───────────────────────────────────────────────────────

    /// May a developer start another estate? Only a few at a time are going
    /// up, stand still or stand empty.
    fn housing_may_start(&self) -> bool {
        let busy = self.estate.housing.values().filter(|e| e.state != HousingState::Finished || self.housing_stands_empty(e)).count();
        busy < going_up(self.citizens.len())
    }

    /// Open ground where estates are built: before its plots go one by one
    /// to whoever builds a house, a developer looks whether it holds one.
    /// True when one has signed for a part of `vacant`.
    pub(in crate::world) fn housing_first_pick(&mut self, vacant: &[LotId]) -> bool {
        let fits = |l: &&LotId| self.lots[**l].land_use == LandUse::Residential && custom(self.district_look_for(**l, LandUse::Residential)).is_some();
        if vacant.len() < MIN_BLOCKS || !self.housing_may_start() || vacant.iter().filter(fits).take(MIN_BLOCKS).count() < MIN_BLOCKS {
            return false;
        }
        let seed = crate::hash::mix(self.config.seed ^ 0x0E57_A7E5, self.clock.tick);
        hash01(seed, 1, 0) < FIRST_LOOK && self.sign_for_housing(HousingBar::Empty, seed)
    }

    /// Once a night: a street of old houses, now and then while the town is
    /// short of homes, by the rules for buying people out.
    pub(super) fn buy_street_for_housing(&mut self) {
        let seed = crate::hash::mix(self.config.seed ^ 0x0E57_01D5, self.clock.day());
        if hash01(seed, 2, 0) < LIVED_IN_CHANCE && self.homes_wanted() > 0.0 && self.housing_may_start() {
            self.sign_for_housing(HousingBar::Old, seed);
        }
    }

    /// The best ground there is under `bar`, within the limits. The homes of
    /// the first phase would sell; what comes after nobody asks.
    fn sign_for_housing(&mut self, bar: HousingBar, seed: u64) -> bool {
        let room = self.housing_tally();
        let site = self.housing_site(&HousingOrder { seed, bar, ..Default::default() }, Some(&room));
        let Some(site) = site.filter(|s| self.first_phase_wanted(s.first_phase_homes())) else { return false };
        self.start_housing(site, seed);
        true
    }

    /// Households living on the plots of `s`.
    pub(super) fn living_on(&self, s: &HousingSite) -> usize {
        s.lots.iter().filter_map(|l| self.lots.get(*l).and_then(|l| l.building)).filter_map(|b| self.buildings.get(b)).map(|b| b.households.len()).sum()
    }

    /// A developer signs for `site`: the estate has its name, its design and
    /// its ground.
    pub fn start_housing(&mut self, site: HousingSite, seed: u64) -> HousingId {
        let mut rng = crate::rng_for(seed, 0x0E57);
        let dev = self.builder_for(site.lots[0], &mut rng);
        let firm = self.estate.owners.get(dev).map(|o| o.name.clone()).unwrap_or_default();
        let design = site.design(self.fresh_seed(), hash01(seed, 3, 0) < site.custom.same);
        let taken: std::collections::BTreeSet<&str> = self.estate.housing.values().map(|e| e.name.as_str()).collect();
        let name = names::name(site.plan, Some(site.look), design.seed, |n| taken.contains(n));
        let phase = phases(site.plots.len());
        let blocks: Vec<Block> = site.plots.iter().zip(phase).map(|(p, phase)| Block { building: None, at: p.at, facing: p.facing, plot: p.plot.clone(), phase, paid: 0 }).collect();
        let what = site.plan.count(blocks.len());
        let pos = site.center();
        let sales = Sales { ground: self.plots_price(&site.lots), ..Default::default() };
        let e = HousingEstate {
            name: name.clone(),
            developer: Some(dev),
            firm: firm.clone(),
            before: None,
            design,
            state: HousingState::Clearing,
            blocks,
            site: site.outline,
            walk: site.walk,
            gate: site.gate,
            phase: 0,
            started_day: self.clock.day() as u32,
            finished_day: 0,
            sales,
        };
        let floors = e.design.floors;
        let id = self.estate.housing.insert(e);
        self.estate.housing_log.started += 1;
        self.note_owner(dev, format!("started {name}: {what}, all alike"));
        let text = if site.plan.is_house() { format!("{firm} lays out {name}: {what} to one plan") } else { format!("{firm} starts {name}: {what} of {floors} floors, all alike") };
        self.skyline.push_news(self.clock.tick, text, pos, None);
        self.step_housing(id);
        id
    }

    // ── the day ────────────────────────────────────────────────────────────

    /// The next step of one estate.
    pub(super) fn step_housing(&mut self, id: HousingId) {
        let day = self.clock.day() as u32;
        self.strike_lost_blocks(id);
        let Some(e) = self.estate.housing.get(id) else { return };
        let site = |b: &Block| b.building.and_then(|b| self.buildings.get(b)).is_some_and(|b| b.construction.is_some());
        if !matches!(e.state, HousingState::Clearing | HousingState::Finished) && !e.blocks.iter().any(site) {
            self.housing_done(id);
        }
        let Some(e) = self.estate.housing.get(id) else { return };
        match e.state {
            HousingState::Clearing => {
                if self.clear_housing_ground(id) && self.lay_out_housing(id) {
                    self.open_housing_books(id);
                    self.step_housing(id);
                } else if self.estate.housing.get(id).is_some_and(|e| day > e.started_day + CLEAR_DAYS) {
                    self.drop_housing_deal(id);
                }
            }
            HousingState::Selling => {
                if self.housing_can_start(e) {
                    self.estate.housing[id].state = HousingState::Building;
                    self.release_phase(id);
                } else if self.housing_kept_waiting(e) {
                    self.stop_housing(id);
                }
            }
            HousingState::Building => {
                let blocks: Vec<(u8, f32)> = e.blocks.iter().filter_map(|b| Some((b.phase, self.buildings.get(b.building?)?.construction.as_ref().map_or(1.0, |c| c.progress)))).collect();
                if e.phase + 1 < e.phases() && blocks.iter().filter(|(k, _)| *k <= e.phase).all(|(_, p)| *p >= TOPPED_OUT) {
                    let e = &mut self.estate.housing[id];
                    e.phase += 1;
                    e.state = HousingState::Selling;
                    e.sales.short_since = Some(day);
                    self.open_gate(id);
                    self.step_housing(id);
                } else if self.housing_kept_waiting(e) {
                    self.stop_housing(id);
                }
            }
            HousingState::Stopped => {
                if self.housing_can_start(e) {
                    let text = format!("Homes sell again at {}: the cranes turn", e.name);
                    self.resume_housing(id, text);
                } else {
                    self.sell_stopped_housing(id);
                }
            }
            HousingState::Finished => self.look_for_lit_windows(id),
        }
        self.settle_housing_books(id);
    }

    /// Buy what stands on the estate's ground and pull it down, its families
    /// given notice first. True once the ground is clear.
    fn clear_housing_ground(&mut self, id: HousingId) -> bool {
        let e = &self.estate.housing[id];
        let (dev, name, firm) = (e.developer, e.name.clone(), e.firm.clone());
        let bounds = crate::geom::bounds(&e.site);
        let mut standing: Vec<BuildingId> = self.lots.values().filter(|l| l.building.is_some() && crate::geom::boxes_overlap(bounds, (l.center, l.center), 0.5) && point_in_polygon(l.center, &e.site)).filter_map(|l| l.building).collect();
        standing.sort();
        standing.dedup();
        if standing.is_empty() {
            return true;
        }
        let up: Vec<BuildingId> = standing.into_iter().filter(|b| self.buildings.get(*b).is_some_and(|b| b.demolition.is_none())).collect();
        let mut clear = true;
        for b in &up {
            clear &= self.notice_cleared(*b);
        }
        if !clear {
            return false;
        }
        for bid in up {
            let old = self.buildings[bid].name.clone();
            if self.buildings[bid].business().is_some() {
                self.pack_business(bid, &format!("{firm}'s {name}"));
            }
            self.settle_sale_to(bid, dev);
            self.demolish_with(bid, None, Some(&format!("{firm} bought {old} and the houses next to it for {name}. We had to go.")));
            self.tag_demolition(bid, crate::buildings::DemolitionReason::Assembly);
            self.estate.stats.buyouts_total += 1;
            self.estate.stats.buyouts_today += 1;
        }
        false
    }

    /// The deal is off: the ground could not be had. Families under notice
    /// stay.
    fn drop_housing_deal(&mut self, id: HousingId) {
        let Some(e) = self.estate.housing.remove(id) else { return };
        let standing: Vec<BuildingId> = self.lots.values().filter(|l| point_in_polygon(l.center, &e.site)).filter_map(|l| l.building).collect();
        for b in standing {
            self.withdraw_notice(b);
        }
        self.skyline.push_news(self.clock.tick, format!("{} gives up on {}: the ground could not be had", e.firm, e.name), e.center(), None);
    }

    /// The ground is clear: the plots are laid out and every block is a
    /// building site, waiting for its phase. False when it could not be.
    fn lay_out_housing(&mut self, id: HousingId) -> bool {
        let e = &self.estate.housing[id];
        let plots: Vec<(Vec<Vec2>, Vec2)> = e.blocks.iter().map(|b| (b.plot.clone(), e.outlook(b))).collect();
        let lots: Option<Vec<LotId>> = if e.design.plan.is_house() {
            // Houses stand on the plots there are.
            let ats: Vec<Vec2> = e.blocks.iter().map(|b| b.at).collect();
            ats.iter().map(|at| self.lots.iter().find(|(_, l)| l.building.is_none() && l.contains(*at)).map(|(id, _)| id)).collect()
        } else {
            let site = e.site.clone();
            self.replat(&site, &plots, LandUse::Residential)
        };
        let Some(lots) = lots else {
            self.drop_housing_deal(id);
            return false;
        };
        let e = &mut self.estate.housing[id];
        e.state = HousingState::Selling;
        e.sales.short_since = Some(self.clock.day() as u32);
        for b in &mut e.blocks {
            b.plot = Vec::new();
        }
        // Shops along the street the gate is on, where the market would open
        // any.
        let e = &self.estate.housing[id];
        let front: Vec<bool> = e.blocks.iter().map(|b| e.in_front(b)).collect();
        let trade = !e.design.plan.is_house() && self.street_shops_wanted();
        let shops = self.estate.housing[id].design.plan.shops();
        for (i, lot) in lots.into_iter().enumerate() {
            self.stake_block(id, i, lot, if trade && front[i] { shops } else { 0 });
        }
        self.level_gardens();
        true
    }

    /// Would the market open any shop on a street today?
    fn street_shops_wanted(&self) -> bool {
        self.kinds_viable(BusinessKind::candidates(LandUse::Commercial), None).into_iter().any(super::super::tenants::fits_shopfront)
    }

    /// Block `i` of the estate, staked out on `lot`: a building site that
    /// waits for its phase.
    fn stake_block(&mut self, id: HousingId, i: usize, lot: LotId, shops: u8) {
        let e = &self.estate.housing[id];
        let (d, no, dev) = (e.design.clone(), (i + 1) as u8, e.developer);
        let name = if d.plan.is_house() { format!("{no} {}", e.name) } else { format!("{}, {} {no}", e.name, capital(d.plan.unit())) };
        let value = self.lot_value(lot);
        let mut b = Building::new(lot, LandUse::Residential, d.floors, d.tier, self.fresh_seed(), name, self.clock.tick, value);
        b.look = d.look;
        b.prime_site = true;
        b.plot.form = Some(if d.plan.is_house() { Form::EstateHouse } else { Form::EstateBlock });
        b.plot.housing = Some(HousingPlot { estate: id, no, shops });
        b.ground = if d.plan.is_house() { self.lots[lot].area() } else { d.floor_m2() };
        let mut site = Construction::new(Construction::days_for(d.floors, d.tier));
        site.held = true;
        b.construction = Some(site);
        b.recompute_capacity();
        let bid = self.buildings.insert(b);
        self.lots[lot].building = Some(bid);
        self.estate.housing[id].blocks[i].building = Some(bid);
        if let Some(o) = dev {
            self.give_to(bid, o, 0.0);
        }
        self.events.push(SimEvent::BuildingBuilt(bid));
    }

    /// The builders start on the blocks of the estate's phase, or go on
    /// with what stands unfinished.
    pub(super) fn release_phase(&mut self, id: HousingId) {
        let Some(e) = self.estate.housing.get_mut(id) else { return };
        e.sales.short_since = None;
        let ids: Vec<BuildingId> = e.blocks.iter().filter(|b| b.phase <= e.phase).filter_map(|b| b.building).filter(|b| self.buildings.get(*b).is_some_and(|b| b.construction.as_ref().is_some_and(|c| c.held))).collect();
        for bid in ids {
            self.hold_site(bid, false);
            self.economy.homes_building += self.buildings[bid].planned_capacity().0 as u32;
            self.order_materials(bid);
        }
    }

    /// A site of an estate stands still (its phase has not come, or the
    /// money ran out), or goes on. The one place that says so.
    pub(super) fn hold_site(&mut self, bid: BuildingId, held: bool) {
        let Some(b) = self.buildings.get_mut(bid) else { return };
        let Some(c) = b.construction.as_mut().filter(|c| c.held != held) else { return };
        c.held = held;
        b.recompute_capacity();
        self.events.push(SimEvent::BuildingChanged(bid));
    }

    /// Why block `bid` stands still, for its card.
    pub fn housing_holdup(&self, bid: BuildingId) -> (&'static str, String) {
        match self.housing_of(bid) {
            Some((_, e, _)) if e.state == HousingState::Stopped => ("stopped", format!("{} has run out of money for {}: nobody works here.", e.firm, e.name)),
            Some((_, e, p)) => {
                let k = e.blocks.get(p.no as usize - 1).map_or(0, |b| b.phase);
                let why = if e.state == HousingState::Selling && k == e.phase { "the crews start once enough of its homes are sold" } else { "the phase before it goes up first" };
                ("phase", format!("{} of {} goes up in phase {} of {}: {why}.", capital(&e.block_label(p.no)), e.name, k + 1, e.phases()))
            }
            None => ("stopped", "Nobody works here.".into()),
        }
    }

    /// The gate stands: the sites beside it are fenced off anew, and a car
    /// left across it is moved along.
    fn open_gate(&mut self, id: HousingId) {
        let e = &self.estate.housing[id];
        if e.gateway().is_some() {
            self.events.extend(e.blocks.iter().filter_map(|b| b.building).map(SimEvent::BuildingChanged));
            self.refresh_kerbs();
        }
    }

    /// Nothing is left to build: the last block stands, or a fire, a road or
    /// the bulldozer took what was still to come. The town hears of the
    /// blocks that stand, and nothing where none does.
    fn housing_done(&mut self, id: HousingId) {
        let day = self.clock.day() as u32;
        let e = &mut self.estate.housing[id];
        e.state = HousingState::Finished;
        e.finished_day = day;
        if e.blocks_left() > 0 {
            let (text, pos) = (format!("{} finishes {}: {}, {} homes", e.firm, e.name, e.design.plan.count(e.blocks_left()), e.homes_left()), e.center());
            self.estate.housing_log.finished += 1;
            self.skyline.push_news(self.clock.tick, text, pos, None);
        }
        self.open_gate(id);
        self.settle_with_buyers(id);
    }

    // ── tools ──────────────────────────────────────────────────────────────

    /// The developer tools' estate: the best place under `order`, whatever
    /// the town needs, the limits say or stands there, cleared and laid out
    /// at once.
    pub fn force_housing(&mut self, order: &HousingOrder) -> Result<HousingId, String> {
        let site = self.housing_site(order, None).ok_or_else(|| self.why_no_housing(order))?;
        let id = self.start_housing(site, order.seed);
        for _ in 0..3 {
            let Some(e) = self.estate.housing.get(id).filter(|e| e.state == HousingState::Clearing) else { break };
            let standing: Vec<BuildingId> = self.lots.values().filter(|l| point_in_polygon(l.center, &e.site)).filter_map(|l| l.building).collect();
            for b in standing {
                if let Some(x) = self.buildings.get_mut(b) {
                    x.notice_until = Some(0);
                }
                if self.buildings.get(b).is_some_and(|b| b.demolition.is_some()) {
                    self.finish_demolition(b);
                }
            }
            self.step_housing(id);
        }
        self.estate.housing.contains_key(id).then_some(id).ok_or_else(|| "its ground could not be cleared or laid out".into())
    }

    /// The developer tools: families of the town move into the blocks that
    /// stand, until `share` of their homes are lived in.
    pub fn people_housing(&mut self, id: HousingId, share: f32) -> usize {
        let Some(e) = self.estate.housing.get(id) else { return 0 };
        let blocks: Vec<BuildingId> = e.blocks.iter().filter_map(|b| b.building).filter(|b| self.buildings.get(*b).is_some_and(|b| b.operating())).collect();
        let mut from: Vec<(u64, crate::citizens::HouseholdId)> = self.households.iter().filter(|(_, h)| h.home.is_some_and(|b| !blocks.contains(&b))).map(|(h, _)| (crate::hash::mix(slotmap::Key::data(&h).as_ffi(), 0x0E57), h)).collect();
        from.sort_unstable();
        let mut moved = 0;
        for b in blocks {
            let want = (self.buildings[b].homes as f32 * share.clamp(0.0, 1.0)) as usize;
            while self.buildings[b].households.len() < want {
                let Some((_, h)) = from.pop() else { return moved };
                self.move_household(h, b, "We moved into {}.");
                moved += 1;
            }
        }
        moved
    }

    /// The developer tools: the builders are at the estate's phase, whatever
    /// its books say, and its blocks have come so far (0 to 1, short of
    /// finished).
    pub fn raise_housing(&mut self, id: HousingId, progress: f32) {
        let progress = progress.clamp(0.0, 0.99);
        let Some(e) = self.estate.housing.get_mut(id).filter(|e| matches!(e.state, HousingState::Selling | HousingState::Building | HousingState::Stopped)) else { return };
        e.state = HousingState::Building;
        self.release_phase(id);
        let e = &mut self.estate.housing[id];
        for block in &mut e.blocks {
            let Some(bid) = block.building else { continue };
            let Some(c) = self.buildings.get_mut(bid).and_then(|b| b.construction.as_mut()).filter(|c| !c.held) else { continue };
            c.progress = progress;
            c.deliveries = c.stage() + 1;
            block.paid = block.paid.max(c.deliveries);
            self.events.push(SimEvent::BuildingChanged(bid));
        }
    }

    /// The developer tools: the money of estate `id` is gone, and work stops.
    pub fn break_housing(&mut self, id: HousingId) {
        let Some(money) = self.estate.housing.get(id).map(|e| e.sales.money) else { return };
        self.transfer64(Account::Housing(id), Account::Outside, money, Kind::Building);
        self.stop_housing(id);
    }

    /// The developer tools: every block up to the end of `phase` (from 0)
    /// stands finished.
    pub fn finish_housing(&mut self, id: HousingId, phase: u8) {
        let Some(e) = self.estate.housing.get(id) else { return };
        let ids: Vec<BuildingId> = e.blocks.iter().filter(|b| b.phase <= phase).filter_map(|b| b.building).collect();
        for bid in ids {
            self.hold_site(bid, false);
            if self.buildings.get(bid).is_some_and(|b| b.construction.is_some()) {
                self.finish_construction(bid);
            }
        }
        for b in self.estate.housing[id].blocks.iter_mut().filter(|b| b.phase <= phase) {
            b.paid = Construction::DELIVERIES;
        }
        self.step_housing(id);
    }
}

/// "block" -> "Block".
fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}
