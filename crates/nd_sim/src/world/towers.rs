//! [supertall] The skyscraper league on the `World` (`crate::towers`):
//! height limits (the city's, a district's, the clear approach round a
//! vertiport), the tower developers' money, where a tower may go and the
//! site it needs, starting a project (buying out the plots next door and
//! putting up a podium and tower over months), topping out (the record book
//! and the news), the skyline ranking, and the lift a landmark gives the
//! land round it.
//!
//! Costs: one pass over the lots and the buildings a day. Draws come from
//! hash-seeded generators (`erng`), never the world's own stream.

use super::*;
use slotmap::Key;
use crate::estate::{lots_touch, merged_lot_within, Form, OwnerId, OwnerKind};
use crate::land_value::LandValueBuilder;
use crate::services::ServiceKind;
use crate::towers::*;

/// What a project should be: everything optional (the dev command and the
/// tests force what is otherwise left to the market).
#[derive(Clone, Debug, Default)]
pub struct TowerOrder {
    /// Height to build (m); otherwise the developer decides.
    pub height: Option<f32>,
    pub design: Option<TowerDesign>,
    /// Build as near here as a site allows.
    pub near: Option<Vec2>,
    /// Skip the money, demand, population and downtown tests (the height
    /// limits and the site rules still hold).
    pub force: bool,
}

/// A place a tower could go: its primary plot and the score that ranks it.
#[derive(Clone, Debug)]
pub struct TowerSite {
    pub lot: LotId,
    pub score: f32,
    pub value: f32,
    pub neighbour_floors: u32,
    /// The limit there (m), if any.
    pub limit: Option<f32>,
}

impl World {
    // ── heights ────────────────────────────────────────────────────────────

    /// How tall a building stands (m): a league tower to its tip, anything
    /// else by its floors (the renderer's floor heights; roofs and masts
    /// aside).
    pub fn building_height(&self, bid: BuildingId) -> f32 {
        let Some(b) = self.buildings.get(bid) else { return 0.0 };
        if let Some(t) = &b.plot.tower {
            return t.height;
        }
        if b.land_use == LandUse::Park {
            return 0.0;
        }
        b.floors as f32 * FLOOR_M[b.land_use.index()]
    }

    /// Standing buildings, tallest first (ties by id): the skyline.
    /// Building sites, demolitions, parks, car parks and plants are left out.
    pub fn skyline_ranking(&self) -> Vec<(BuildingId, f32)> {
        let mut v: Vec<(BuildingId, f32)> = self
            .buildings
            .iter()
            .filter(|(_, b)| b.operating() && b.land_use != LandUse::Park && !b.is_parking() && !b.is_power())
            .map(|(id, _)| (id, self.building_height(id)))
            .collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }

    /// A standing building's place in the skyline (1 = the tallest).
    pub fn skyline_rank(&self, bid: BuildingId) -> Option<usize> {
        let h = self.building_height(bid);
        let b = self.buildings.get(bid)?;
        if !b.operating() {
            return None;
        }
        Some(1 + self.skyline_ranking().iter().take_while(|(id, x)| *x > h || (*x == h && *id < bid)).count())
    }

    /// The tallest standing building (m), 0 in an empty town.
    pub fn tallest_standing(&self) -> Option<(BuildingId, f32)> {
        self.skyline_ranking().first().copied()
    }

    /// The tallest standing or rising: what a record attempt has to beat.
    pub fn tallest_planned(&self) -> f32 {
        let rising = self.buildings.values().filter_map(|b| b.plot.tower.as_ref().filter(|_| b.demolition.as_ref().is_none_or(|d| !d.clear_lot)).map(|t| t.height)).fold(0.0, f32::max);
        rising.max(self.tallest_standing().map_or(0.0, |x| x.1))
    }

    /// League towers, tallest first, standing or rising.
    pub fn league_towers(&self) -> Vec<BuildingId> {
        let mut v: Vec<(BuildingId, f32)> = self.buildings.iter().filter_map(|(id, b)| b.plot.tower.map(|t| (id, t.height))).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        v.into_iter().map(|x| x.0).collect()
    }

    // ── the rules ──────────────────────────────────────────────────────────

    /// The height limit on a lot (m): the city's, the district's, and the
    /// clear approach round the player's vertiports, the lowest of them;
    /// `None` for no limit.
    pub fn height_limit_at(&self, lot: LotId) -> Option<f32> {
        let l = self.lots.get(lot)?;
        let mut lim = self.skyline.limit;
        // [r25-stories] the city story's limit outside the districts
        if let Some(d) = self.districts.story_at(l.center).and_then(|d| d.height_limit) {
            lim = Some(lim.map_or(d, |x| x.min(d)));
        }
        // [airport] Under an approach surface: the surface's height over the lot.
        if let Some(top) = self.airport_height_limit(l.center) {
            let m = (top - self.lot_pad(lot)).max(0.0);
            lim = Some(lim.map_or(m, |x| x.min(m)));
        }
        // [cable] Under a cable line: what the cabins clear.
        if let Some(m) = self.cable_height_limit(lot) {
            lim = Some(lim.map_or(m, |x| x.min(m)));
        }
        if self.skyline.vertiport_clearance {
            let near_pad = self.buildings.values().any(|b| b.service.is_some_and(|s| s.kind == ServiceKind::Vertiport) && self.lots.get(b.lot).is_some_and(|p| p.center.distance(l.center) < VERTIPORT_CLEARANCE_M));
            if near_pad {
                lim = Some(lim.map_or(VERTIPORT_CLEARANCE_CAP_M, |x| x.min(VERTIPORT_CLEARANCE_CAP_M)));
            }
        }
        lim
    }

    /// The city-wide height limit (m), or none. Standing towers stay; it
    /// holds what is planned from now on.
    pub fn set_height_limit(&mut self, limit: Option<f32>) {
        self.skyline.limit = limit.filter(|m| m.is_finite()).map(|m| m.clamp(10.0, TOWER_MAX_M));
    }

    // ── the day ────────────────────────────────────────────────────────────

    /// Once a day after the land market: the tower developers' money grows
    /// with the city, and maybe one of them breaks ground.
    pub(super) fn daily_towers(&mut self) {
        let pop = self.citizens.len();
        let gate = self.skyline.always || pop >= TOWER_MIN_POP;
        // Owner records the estate dropped (owners of nothing) are made
        // again with the next project.
        let owners = &self.estate.owners;
        for d in &mut self.skyline.developers {
            if d.owner.is_some_and(|o| !owners.contains_key(o)) {
                d.owner = None;
            }
        }
        if !gate {
            return;
        }
        // Investors follow a growing city with demand for space.
        let want = (1 + pop / 5000).min(4);
        while self.skyline.developers.len() < want {
            self.new_tower_developer();
        }
        let demand = self.tower_demand();
        let inflow = pop.max(TOWER_MIN_POP) as f64 * CAPITAL_PER_PERSON * (0.4 + demand.clamp(0.0, 1.0) as f64);
        let cap = structure_cost(TOWER_MAX_M) * 1.5;
        // [ledger] Investors' money from out of town, up to the cap.
        for i in 0..self.skyline.developers.len() {
            let d = &self.skyline.developers[i];
            let add = ((d.capital + inflow * d.pull as f64).min(cap) - d.capital).max(0.0);
            self.transfer64(Account::Outside, Account::Tower(i as u16), add, Kind::Investment);
        }
        let day = self.clock.day() as u32;
        if self.skyline.last_start_day.is_some_and(|d| day < d + TOWER_START_GAP_DAYS) {
            return;
        }
        // Projects at once: one, and another per 10,000 people (three at most).
        let rising = self.buildings.values().filter(|b| b.plot.tower.is_some() && b.construction.is_some()).count();
        if rising >= (1 + pop / 10_000).min(3) {
            return;
        }
        if demand < TOWER_MIN_DEMAND {
            return;
        }
        let mut rng = self.erng(0x70_3E5);
        if !rng.random_bool(TOWER_DAILY_CHANCE) {
            return;
        }
        let _ = self.start_tower(TowerOrder::default());
    }

    /// Demand for tower space: the stronger of offices' (commercial) and
    /// homes'.
    pub fn tower_demand(&self) -> f32 {
        self.economy.demand_for(LandUse::Commercial).max(self.economy.demand_for(LandUse::Residential))
    }

    /// [companies] A new tower developer: a local firm, its founder and
    /// name given by `localise_tower_developers` (a town with nobody in it
    /// yet, the tests, gets one named from a hash).
    fn new_tower_developer(&mut self) -> usize {
        let n = self.skyline.developers.len() as u64;
        let pull = 0.7 + 0.6 * unit(self.config.seed ^ (n + 1).wrapping_mul(0x51ED));
        let surname = crate::names::family_name(&mut crate::rng_for(self.config.seed ^ 0xDE7E_10, n));
        let name = crate::companies::tower_firm_name(&surname, self.config.seed ^ n);
        self.skyline.developers.push(TowerDeveloper { name, owner: None, capital: 0.0, pull, founder: None });
        self.localise_tower_developers();
        self.skyline.developers.len() - 1
    }

    // ── where ──────────────────────────────────────────────────────────────

    /// The floors round a tower site that count (`TOWER_DENSITY_RADIUS`):
    /// the grown buildings standing open, no parks. Sorted into a grid
    /// once for a whole `tower_sites` pass.
    fn neighbour_floors_grid(&self) -> super::floors_grid::FloorsGrid {
        let items = self
            .buildings
            .values()
            .filter(|b| b.land_use != LandUse::Park && b.is_grown() && b.operating())
            .filter_map(|b| self.lots.get(b.lot).map(|l| (b.lot, l.center, b.floors as u32)));
        super::floors_grid::FloorsGrid::new(TOWER_DENSITY_RADIUS, items)
    }

    /// May the market build on this plot as part of a tower site? Vacant,
    /// or a grown building it may buy (never the city's, a home bought
    /// outright, a billionaire's or another tower), not under a facility,
    /// not promised to anyone, not in a historic district.
    pub(super) fn tower_plot_ok(&self, lid: LotId, lu: LandUse) -> bool {
        let Some(l) = self.lots.get(lid) else { return false };
        // [r4-decks] Nor under a raised road.
        // [r25-tall] Nor ground since zoned for another use.
        // [r26-backlots] Backland a neighbour keeps as a yard or a garden is
        // up for grabs too (bought from it).
        if l.land_use != lu || !self.site_clear_for_growth(lid, SiteRule::ANY_NOT_HISTORIC) || self.under_a_deck(lid) || self.estate.rezoned.contains_key(&lid) {
            return false;
        }
        match l.building {
            None => true,
            Some(b) => self.buyable(b) && self.buildings.get(b).is_some_and(|x| !x.plot.merged() && x.plot.form.is_none() && x.business.as_ref().is_none_or(|z| !matches!(z.kind, BusinessKind::TaxiCompany | BusinessKind::CargoHub))),
        }
    }

    /// Where a tower could go, best first: offices or homes on the dearest,
    /// densest land (unless `force`), with room under the height limit for
    /// a skyscraper at least.
    pub fn tower_sites(&self, force: bool) -> Vec<TowerSite> {
        let pressure = self.pressure_active();
        let mut out: Vec<TowerSite> = Vec::new();
        let towers: Vec<Vec2> = self.buildings.values().filter(|b| b.plot.tower.is_some()).filter_map(|b| self.lots.get(b.lot).map(|l| l.center)).collect();
        // [r25-dense] Towers and buildings of 30 floors and up (the
        // cluster bonus), and the households living round each site (the
        // movers), bucketed once.
        let tall: Vec<Vec2> = self.tower_spots().into_iter().map(|(_, p)| p).collect();
        let movers = self.households_by_cell(crate::towers::TOWER_MOVERS_M);
        let mut grid = None;
        for (lid, l) in self.lots.iter() {
            if !matches!(l.land_use, LandUse::Commercial | LandUse::Residential) || !l.usable() || !l.car_access() || l.landlocked {
                continue;
            }
            if !self.tower_plot_ok(lid, l.land_use) {
                continue;
            }
            let value = self.lot_value(lid);
            if !force && value < TOWER_MIN_VALUE {
                continue;
            }
            let pf = if pressure { self.pressure_floors(lid) } else { PRESSURE_MAX_FLOORS_SITE };
            if !force && pf < TOWER_MIN_PRESSURE_FLOORS {
                continue;
            }
            let limit = self.height_limit_at(lid);
            if limit.is_some_and(|m| m < SKYSCRAPER_M) {
                continue;
            }
            // Not on top of another tower.
            if towers.iter().any(|t| t.distance(l.center) < 45.0) {
                continue;
            }
            let nf = grid.get_or_insert_with(|| self.neighbour_floors_grid()).floors_within(l.center, TOWER_DENSITY_RADIUS, lid);
            if !force && nf < TOWER_MIN_NEIGHBOUR_FLOORS {
                continue;
            }
            let score = value * (pf.min(40) as f32 + nf as f32 / 12.0) * if l.land_use == LandUse::Commercial { 1.15 } else { 1.0 };
            // [r25-dense] (Harvey's answer 7) Near other towers, and (the
            // review) away from blocks full of families.
            let cluster = tall.iter().filter(|t| t.distance(l.center) <= crate::towers::TOWER_CLUSTER_M).count().min(4) as f32;
            let moving = Self::households_near(&movers, l.center, crate::towers::TOWER_MOVERS_M) as f32;
            let score = score * (1.0 + crate::towers::TOWER_CLUSTER_BONUS * cluster) / (1.0 + moving / crate::towers::TOWER_MOVERS_HALF);
            out.push(TowerSite { lot: lid, score, value, neighbour_floors: nf, limit });
        }
        out.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.lot.cmp(&b.lot)));
        out
    }

    /// The plots a tower of `league` on `primary` would stand on: a site
    /// of the class's least area ([`World::tower_site`]). `None` if no such
    /// site can be put together.
    pub fn assemble_tower_site(&self, primary: LotId, league: League) -> Option<Vec<LotId>> {
        let plots = self.tower_site(primary, league.min_area(), league.min_lots())?;
        let area: f32 = plots.iter().filter_map(|l| self.lots.get(*l)).map(|l| l.area()).sum();
        (area >= league.min_area()).then_some(plots)
    }

    /// [r25-tall] A low-rise the market built standing on `lid`, a plot of
    /// `lu`: up to `LOW_RISE_FLOORS`, open, not the city's (a park, a
    /// station or a school beside a tower is as it should be). Only plots
    /// of the site's own use are bought into a site, so only those count
    /// against it: a walk-up of another use beside a tower stays, under
    /// the land market's pressure (`redev_case`'s tower shadow).
    pub(super) fn low_rise_on(&self, lid: LotId, lu: LandUse) -> bool {
        self.lots.get(lid).filter(|l| l.land_use == lu).and_then(|l| l.building).and_then(|b| self.buildings.get(b)).is_some_and(|b| b.is_grown() && b.operating() && b.construction.is_none() && b.floors <= super::estate::LOW_RISE_FLOORS)
    }

    /// [r25-dense] Households in residential buildings, bucketed in cells
    /// of `cell` m (for [`World::households_near`]).
    pub(super) fn households_by_cell(&self, cell: f32) -> (f32, std::collections::HashMap<(i32, i32), Vec<(Vec2, u32)>>) {
        let mut m: std::collections::HashMap<(i32, i32), Vec<(Vec2, u32)>> = std::collections::HashMap::new();
        for b in self.buildings.values().filter(|b| b.land_use == LandUse::Residential && !b.households.is_empty()) {
            if let Some(l) = self.lots.get(b.lot) {
                m.entry(((l.center.x / cell).floor() as i32, (l.center.y / cell).floor() as i32)).or_default().push((l.center, b.households.len() as u32));
            }
        }
        (cell, m)
    }

    /// [r25-dense] Households living within `r` of `p` (r up to the cell).
    pub(super) fn households_near(grid: &(f32, std::collections::HashMap<(i32, i32), Vec<(Vec2, u32)>>), p: Vec2, r: f32) -> u32 {
        let (cell, m) = grid;
        let (cx, cy) = ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32);
        let mut n = 0;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for (q, h) in m.get(&(cx + dx, cy + dy)).map(|v| v.as_slice()).unwrap_or(&[]) {
                    if q.distance(p) <= r {
                        n += h;
                    }
                }
            }
        }
        n
    }

    /// [r25-dense] (Harvey's answer 6) Do the households on a tower's site
    /// agree to sell? Each plot with homes on it refuses with a chance that
    /// grows with its households (`REFUSE_PER_HOUSEHOLD`, at most
    /// `REFUSE_MAX`; a hash of the plot and the day, no draws). One
    /// refusal off the primary plot is, now and then (`HOLDOUT_SHARE`),
    /// built round: the site without it, if it is still one compact block
    /// big enough for a skyscraper, and the refusing block is the holdout.
    /// Otherwise the site is passed over. A forced order always agrees.
    pub(super) fn site_consent(&self, plots: &[LotId], force: bool) -> Option<(Vec<LotId>, Option<BuildingId>)> {
        if force {
            return Some((plots.to_vec(), None));
        }
        let day = self.clock.day();
        let seed = self.stream_seed(Stream::Estate) ^ 0xC0_5E47;
        let mut refusing: Vec<LotId> = Vec::new();
        for &l in plots {
            let Some(b) = self.lots.get(l).and_then(|x| x.building).and_then(|b| self.buildings.get(b)) else { continue };
            if b.land_use != LandUse::Residential || b.households.is_empty() {
                continue;
            }
            let p = (b.households.len() as f32 * crate::towers::REFUSE_PER_HOUSEHOLD).min(crate::towers::REFUSE_MAX);
            if crate::hash::hash01(seed, l.data().as_ffi(), day) < p {
                refusing.push(l);
            }
        }
        if refusing.is_empty() {
            return Some((plots.to_vec(), None));
        }
        let primary = plots[0];
        if refusing.len() > 1 || refusing[0] == primary || crate::hash::hash01(seed ^ 0x401D, refusing[0].data().as_ffi(), day) >= crate::towers::HOLDOUT_SHARE {
            return None;
        }
        let rest: Vec<LotId> = plots.iter().copied().filter(|l| *l != refusing[0]).collect();
        let others: Vec<&Lot> = rest.iter().skip(1).filter_map(|l| self.lots.get(*l)).collect();
        let area: f32 = rest.iter().filter_map(|l| self.lots.get(*l)).map(|l| l.area()).sum();
        if merged_lot_within(&self.lots[primary], &others, TOWER_HULL_SLACK).is_none() || area < crate::towers::site_area_for(SKYSCRAPER_M) {
            return None;
        }
        let hold = self.lots[refusing[0]].building?;
        Some((rest, Some(hold)))
    }

    /// [r25-dense] (answer 7) The plots whose air rights a supertall on
    /// `plots` must buy: every plot against the site with a building on it
    /// (the city's own and parks need none). `None` if one is not for sale.
    pub(super) fn air_rights_for(&self, plots: &[LotId]) -> Option<Vec<LotId>> {
        let mine: Vec<&Lot> = plots.iter().filter_map(|l| self.lots.get(*l)).collect();
        let mut out = Vec::new();
        for (lid, l) in self.lots.iter() {
            if plots.contains(&lid) || !mine.iter().any(|m| m.center.distance(l.center) < 140.0 && lots_touch(m, l)) {
                continue;
            }
            let Some((bid, b)) = l.building.and_then(|b| self.buildings.get(b).map(|x| (b, x))) else { continue };
            if !b.is_grown() || b.land_use == LandUse::Park || b.plot.tower.is_some() {
                continue;
            }
            if !self.air_rights_sellable(bid) {
                return None;
            }
            out.push(lid);
        }
        Some(out)
    }

    /// [r25-dense] `hold` would not sell to `tower`'s site: the tower rises
    /// round it. It sells in the end (`settle_holdouts`).
    pub(super) fn start_holdout(&mut self, hold: BuildingId, tower: BuildingId) {
        let day = self.clock.day();
        let extra = (crate::hash::hash01(self.stream_seed(Stream::Estate) ^ 0x401D_5E11, hold.data().as_ffi(), day) * crate::towers::HOLDOUT_MIN_DAYS as f32) as u64;
        self.estate.holdouts.insert(hold, crate::estate::Holdout { tower, day, sell_day: day + crate::towers::HOLDOUT_MIN_DAYS + extra });
        self.estate.stats.holdouts_total += 1;
        let (tick, pos) = (self.clock.tick, self.building_lot(hold).map(|l| l.center).unwrap_or_default());
        let (name, tname) = (self.buildings[hold].name.clone(), self.buildings[tower].name.clone());
        let n = self.buildings[hold].households.len();
        self.skyline.push_news(tick, format!("Holdout: the {n} households of {name} would not sell to {tname}. The tower will rise round them."), pos, Some(hold));
    }

    /// [r25-dense] Every midnight: a holdout whose day has come sells, at
    /// a premium, to the tower round it (its households get the usual
    /// notice; the plot joins the tower's plaza). A holdout whose tower is
    /// gone is let be.
    pub(in crate::world) fn settle_holdouts(&mut self) {
        let today = self.clock.day();
        let due: Vec<(BuildingId, crate::estate::Holdout)> = self.estate.holdouts.iter().map(|(b, h)| (*b, *h)).filter(|(b, h)| today >= h.sell_day || !self.buildings.contains_key(*b) || !self.buildings.contains_key(h.tower)).collect();
        for (hold, h) in due {
            self.estate.holdouts.remove(&hold);
            if !self.buildings.contains_key(hold) || !self.buildings.contains_key(h.tower) || !self.buyable(hold) {
                continue;
            }
            let lot = self.buildings[hold].lot;
            // The asking price is paid as in every sale (`settle_sale_to`,
            // inside `take_plots_for`); the premium over it comes out of
            // the tower developer's own money, to the holdout's owner.
            let asking = self.sale_price(hold);
            let premium = asking * (crate::towers::HOLDOUT_PREMIUM - 1.0);
            let seller = self.buildings[hold].plot.owner;
            let (tname, name) = (self.buildings[h.tower].name.clone(), self.buildings[hold].name.clone());
            let memory = format!("We held out against {tname} for {} days. In the end they paid twice the asking.", today - h.day);
            self.take_plots_for(h.tower, &[lot], &memory, crate::buildings::DemolitionReason::Landmark);
            if let Some(o) = seller.filter(|o| Some(*o) != self.buildings[h.tower].plot.owner) {
                let from = self.tower_account(h.tower);
                let to = self.owner_account(o);
                let paid = self.transfer64(from, to, premium, Kind::PropertySale);
                if let Some(x) = self.estate.owners.get_mut(o) {
                    x.earned += paid;
                }
                if let Some(t) = self.buildings[h.tower].plot.owner.and_then(|t| self.estate.owners.get_mut(t)) {
                    t.spent += paid;
                }
                self.estate.stats.holdout_premiums_paid += paid;
            }
            self.estate.stats.holdouts_sold_total += 1;
            let (tick, pos) = (self.clock.tick, self.lots.get(lot).map(|l| l.center).unwrap_or_default());
            self.skyline.push_news(tick, format!("{name} sells to {tname} after {} days, for twice the asking: the money won", today - h.day), pos, Some(h.tower));
        }
    }

    /// [r25-dense] The account a tower's developer pays from (its firm's
    /// `Account::Tower`), out of town when no developer owns it.
    pub(in crate::world) fn tower_account(&self, tower: BuildingId) -> Account {
        let owner = self.buildings.get(tower).and_then(|b| b.plot.owner);
        match owner.and_then(|o| self.skyline.developers.iter().position(|d| d.owner == Some(o))) {
            Some(dev) => Account::Tower(dev as u16),
            None => Account::Outside,
        }
    }

    /// [r25-dense] Low-rises of another use the market built (a shop row
    /// beside a residential tower, a walk-up beside an office tower) left
    /// hard against `plots`: the ring buys only plots of the site's own use
    /// (a building stands on plots of one use), so a site with these
    /// against it is taken only when no clean one can be assembled
    /// (r25-tall's review: a residential tower rose beside a commercial
    /// walk-up).
    pub fn other_use_low_rises_against(&self, plots: &[LotId]) -> usize {
        let Some(lu) = plots.first().and_then(|l| self.lots.get(*l)).map(|l| l.land_use) else { return 0 };
        let mine: Vec<&Lot> = plots.iter().filter_map(|l| self.lots.get(*l)).collect();
        self.lots
            .iter()
            .filter(|(lid, l)| !plots.contains(lid) && l.land_use != lu && matches!(l.land_use, LandUse::Residential | LandUse::Commercial | LandUse::Entertainment | LandUse::Industrial))
            .filter(|(lid, _)| self.low_rise_on(*lid, self.lots[*lid].land_use))
            .filter(|(_, l)| mine.iter().any(|m| m.center.distance(l.center) < 140.0 && lots_touch(m, l)))
            .count()
    }

    /// [r25-tall] (Harvey flag 10) The site for a tower on `primary`: the
    /// primary and touching plots of its land use (vacant first, then the
    /// cheapest; the buildings on them are bought), until it has
    /// `want_area` m² and `min_lots` plots, as long as they make one
    /// compact block. Then every low-rise left hard against the site is
    /// bought into it too (its ground becomes the plaza round the podium):
    /// no tower rises with a walk-up against its wall. A site that cannot
    /// reach `want_area` is returned as far as it got if it carries a
    /// skyscraper at least (the caller builds lower on it); `None` if not,
    /// or if a low-rise against it cannot be bought.
    pub fn tower_site(&self, primary: LotId, want_area: f32, min_lots: usize) -> Option<Vec<LotId>> {
        let p = self.lots.get(primary)?;
        let lu = p.land_use;
        let mut ours = vec![primary];
        let mut area = p.area();
        // Touching plots that may join, cheapest first (`low_only`: the
        // ring of low-rises).
        let next = |ours: &[LotId], low_only: bool| -> Option<LotId> {
            let mine: Vec<&Lot> = ours.iter().filter_map(|l| self.lots.get(*l)).collect();
            let mut cands: Vec<(f64, LotId)> = Vec::new();
            for (lid, l) in self.lots.iter() {
                if ours.contains(&lid) || !mine.iter().any(|m| m.center.distance(l.center) < 140.0 && lots_touch(m, l)) || !self.tower_plot_ok(lid, lu) {
                    continue;
                }
                if low_only && !self.low_rise_on(lid, lu) {
                    continue;
                }
                let cost = l.building.map_or(0.0, |b| self.sale_price(b));
                cands.push((cost, lid));
            }
            cands.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            cands.into_iter().map(|(_, lid)| lid).find(|lid| {
                let others: Vec<&Lot> = ours.iter().skip(1).chain(std::iter::once(lid)).filter_map(|l| self.lots.get(*l)).collect();
                merged_lot_within(p, &others, TOWER_HULL_SLACK).is_some()
            })
        };
        while ours.len() < min_lots || area < want_area {
            let Some(lid) = (ours.len() < TOWER_MAX_LOTS).then(|| next(&ours, false)).flatten() else { break };
            area += self.lots[lid].area();
            ours.push(lid);
        }
        if ours.len() < min_lots || area < crate::towers::site_area_for(SKYSCRAPER_M) {
            return None;
        }
        // The ring: low-rises hard against the site join it, or it is no
        // site for a tower.
        loop {
            let mine: Vec<&Lot> = ours.iter().filter_map(|l| self.lots.get(*l)).collect();
            let against = self.lots.iter().any(|(lid, l)| !ours.contains(&lid) && self.low_rise_on(lid, lu) && mine.iter().any(|m| m.center.distance(l.center) < 140.0 && lots_touch(m, l)));
            if !against {
                return Some(ours);
            }
            let lid = (ours.len() < TOWER_MAX_LOTS).then(|| next(&ours, true)).flatten()?;
            ours.push(lid);
        }
    }

    // ── building one ───────────────────────────────────────────────────────

    /// A developer breaks ground on a league tower: picks the height (over
    /// the record when demand and money allow, under every limit), the
    /// best site that can be assembled for it, buys the plots (the grown
    /// buildings on them come down; residents move out with a memory) and
    /// starts a long build. Returns the tower's building.
    pub fn start_tower(&mut self, order: TowerOrder) -> Result<BuildingId, String> {
        let pop = self.citizens.len();
        if !order.force && !self.skyline.always && pop < TOWER_MIN_POP {
            return Err(format!("the city needs {TOWER_MIN_POP} people for a tower (has {pop})"));
        }
        if self.skyline.developers.is_empty() {
            self.new_tower_developer();
        }
        // The richest developer moves first.
        let dev = (0..self.skyline.developers.len()).max_by(|a, b| self.skyline.developers[*a].capital.total_cmp(&self.skyline.developers[*b].capital).then(b.cmp(a))).expect("there are developers");
        let capital = self.skyline.developers[dev].capital;
        let demand = self.tower_demand();
        let record = self.tallest_planned();
        let pop_cap = if order.force || self.skyline.always { TOWER_MAX_M } else { height_for_population(pop) };
        let salt = self.skyline.projects_total as u64;
        let roll = unit(self.config.seed ^ 0x5EED_70 ^ salt.wrapping_mul(0x9E37) ^ self.clock.tick);
        let mut sites = self.tower_sites(order.force);
        if let Some(p) = order.near {
            sites.sort_by(|a, b| {
                let da = self.lots[a.lot].center.distance(p);
                let db = self.lots[b.lot].center.distance(p);
                da.total_cmp(&db).then(a.lot.cmp(&b.lot))
            });
        }
        if sites.is_empty() {
            return Err("no site: towers need dense, dear downtown land (commercial or residential, land value 0.6+, busy streets, tall neighbours)".into());
        }
        let mut why = String::from("no site could be assembled");
        // [r25-dense] Two passes: first only sites with no low-rise of
        // another use against them, then any (`other_use_low_rises_against`).
        for clean in [true, false] {
        for site in sites.iter().take(40) {
            let limit = site.limit.unwrap_or(TOWER_MAX_M).min(pop_cap);
            // Land: roughly what the plots will cost (the primary's own
            // building and its neighbours), for the money test.
            let affordable = if order.force { TOWER_MAX_M } else { affordable_height(capital * 0.8) };
            let (height, record_bid) = match order.height {
                Some(h) => (h.clamp(SKYSCRAPER_M, TOWER_MAX_M), h > record),
                None => {
                    let step = RECORD_STEP.0 + (RECORD_STEP.1 - RECORD_STEP.0) * roll;
                    let beat = (record * step).max(SKYSCRAPER_M + 30.0 * roll);
                    if beat <= limit && beat <= affordable && (demand >= RECORD_MIN_DEMAND || order.force) {
                        (beat, true)
                    } else {
                        // A tower that does not chase the record: somewhere
                        // in the skyscraper class under the record.
                        let top = limit.min(affordable).min(record.max(SKYSCRAPER_M + 40.0) * 0.92);
                        if top < SKYSCRAPER_M {
                            why = if limit < SKYSCRAPER_M { "the height limit holds every site under 150 m".into() } else { format!("no developer can afford a skyscraper yet (richest has ${:.0}M)", capital / 1e6) };
                            continue;
                        }
                        (SKYSCRAPER_M + (top - SKYSCRAPER_M) * unit(salt ^ 0xA11), false)
                    }
                }
            };
            if height > limit + 0.01 {
                why = format!("the height limit ({limit:.0} m) is under {height:.0} m");
                continue;
            }
            // [r25-tall] The site its base and podium need, low-rises
            // against it bought in; on a smaller site the tower is lower.
            let league = League::for_height(height).unwrap_or(League::Skyscraper);
            let Some(plots) = self.tower_site(site.lot, crate::towers::site_area_for(height), 1) else {
                why = format!("no {} site could be assembled (a tower needs about {:.0} m² for its base and podium, and no low building left against it)", league.label(), crate::towers::site_area_for(height));
                continue;
            };
            if clean && self.other_use_low_rises_against(&plots) > 0 {
                why = format!("every {} site has a low building of another use against it", league.label());
                continue;
            }
            // [r25-dense] The households on the site must mostly agree to
            // sell; one that will not is, rarely, built round (a holdout).
            let Some((plots, holdout)) = self.site_consent(&plots, order.force) else {
                why = "the families on every site would not sell".into();
                continue;
            };
            // [r25-dense] (answer 7) In an air-rights district a supertall
            // buys the air over every building against its site.
            let air = if height >= crate::towers::SUPERTALL_FROM_M && self.air_rights_at(site.lot) {
                match self.air_rights_for(&plots) {
                    Some(n) => n,
                    None => {
                        why = "air rights: a neighbour of the site will not sell its air rights".into();
                        continue;
                    }
                }
            } else {
                Vec::new()
            };
            let site_area: f32 = plots.iter().filter_map(|l| self.lots.get(*l)).map(|l| l.area()).sum();
            let height = height.min(crate::towers::height_for_site(site_area));
            if height < SKYSCRAPER_M {
                why = "no site big enough for a skyscraper could be assembled".into();
                continue;
            }
            let record_bid = record_bid && height > record;
            // Each neighbour's owner is paid its share (`AIR_RIGHTS_SHARE` of
            // what its building sells for).
            let air_shares: Vec<(Option<OwnerId>, f64)> = air.iter().filter_map(|l| self.lots.get(*l).and_then(|x| x.building)).map(|b| (self.buildings.get(b).and_then(|x| x.plot.owner), self.sale_price(b) * crate::towers::AIR_RIGHTS_SHARE)).collect();
            let air_price: f64 = air_shares.iter().map(|a| a.1).sum();
            let price: f64 = self.plots_price(&plots) + air_price;
            let cost = structure_cost(height) + price;
            if !order.force && cost > capital {
                why = format!("the richest developer has ${:.0}M of the ${:.0}M it would take", capital / 1e6, cost / 1e6);
                continue;
            }
            let bid = self.break_ground(dev, &plots, height, order.design, record_bid && height > record, price);
            let mut air_paid = 0.0;
            for (o, share) in air_shares.iter().filter_map(|(o, p)| o.map(|o| (o, *p))) {
                let to = self.owner_account(o);
                let paid = self.transfer64(Account::Tower(dev as u16), to, share, Kind::PropertySale);
                if let Some(x) = self.estate.owners.get_mut(o) {
                    x.earned += paid;
                }
                air_paid += paid;
            }
            self.estate.stats.air_rights_paid += air_paid;
            if !air.is_empty() {
                self.estate.stats.air_rights_plots_total += air.len() as u32;
                let (tick, pos, name) = (self.clock.tick, self.lots[site.lot].center, self.buildings[bid].name.clone());
                self.skyline.push_news(tick, format!("{name} buys the air rights over {} neighbouring plots for ${:.1}M", air.len(), air_price / 1e6), pos, Some(bid));
            }
            if let Some(h) = holdout {
                self.start_holdout(h, bid);
            }
            // [ledger] The plots and the build, paid out of town (what a
            // forced order cannot afford, the bank covers).
            // (The air rights were paid to their owners above.)
            let pay = (cost - air_paid).max(0.0).min(self.skyline.developers[dev].capital.max(0.0));
            self.transfer64(Account::Tower(dev as u16), Account::Outside, pay, Kind::Building);
            return Ok(bid);
        }
        }
        Err(why)
    }

    /// The developer's owner record, made on first use.
    fn tower_owner(&mut self, dev: usize) -> OwnerId {
        if let Some(o) = self.skyline.developers[dev].owner.filter(|o| self.estate.owners.contains_key(*o)) {
            return o;
        }
        let name = self.skyline.developers[dev].name.clone();
        // [companies] A local firm's record, run by its founder.
        let founder = self.skyline.developers[dev].founder.unwrap_or_default();
        let o = self.new_owner(name, OwnerKind::Builder { founder });
        self.note_owner(o, "broke ground on its first tower".to_string());
        // A tower firm keeps its name (it is not a builder growing up).
        self.estate.owners[o].grown = true;
        self.skyline.developers[dev].owner = Some(o);
        o
    }

    fn break_ground(&mut self, dev: usize, plots: &[LotId], height: f32, design: Option<TowerDesign>, record_bid: bool, price: f64) -> BuildingId {
        let primary = plots[0];
        let owner = self.tower_owner(dev);
        let dev_name = self.skyline.developers[dev].name.clone();
        let seed = self.fresh_seed();
        let name = tower_name(seed ^ 0x70E2);
        let lu = self.lots[primary].land_use;
        let value = self.lot_value(primary);
        let day = self.clock.day() as u32;
        // [r25-stories] The story's own supertalls (the neutral four on plain land).
        let story = self.district_of_lot(primary).and_then(|d| d.story);
        let tower = Tower { height, design: design.unwrap_or_else(|| TowerDesign::for_story(seed, height, story)), seed, started_day: day, topped_out_day: None, record_bid };
        let floors = tower.floors();
        let memory = format!("Our block was bought by {dev_name} for {name}. We had to go.");
        let bid = match self.lots[primary].building {
            Some(b) => {
                // [review] Its owner is paid and its business moves out
                // first, as in every other acquisition (both were lost).
                self.pack_business(b, &name);
                self.settle_sale(b);
                self.redevelop_with(b, Tier::High, floors, value, memory.clone(), false);
                self.tag_demolition(b, crate::buildings::DemolitionReason::Landmark);
                let bld = &mut self.buildings[b];
                bld.land_use = lu;
                bld.look = None;
                b
            }
            None => {
                let mut b = Building::new(primary, lu, floors, Tier::High, seed, name.clone(), self.clock.tick, value);
                b.construction = Some(Construction::new(1.0));
                b.recompute_capacity();
                b.update_rent(value);
                let id = self.buildings.insert(b);
                self.lots[primary].building = Some(id);
                self.events.push(SimEvent::BuildingBuilt(id));
                self.order_materials(id);
                id
            }
        };
        {
            let b = &mut self.buildings[bid];
            b.name = name.clone();
            b.plot.form = Some(Form::Tower);
            b.plot.tower = Some(tower);
            b.high_land_days = 0;
            if let Some(c) = b.construction.as_mut() {
                c.days = build_days(height);
            }
            b.business = (lu == LandUse::Commercial).then(|| Business::new(BusinessKind::Office, 0));
            b.recompute_capacity();
            b.update_rent(value);
        }
        if lu == LandUse::Commercial {
            let jobs = self.buildings[bid].planned_capacity().1;
            self.set_business(bid, Some(Business::new(BusinessKind::Office, jobs)));
        }
        let rest: Vec<LotId> = plots[1..].to_vec();
        self.take_plots_for(bid, &rest, &memory, crate::buildings::DemolitionReason::Landmark);
        self.give_to(bid, owner, price);
        self.skyline.projects_total += 1;
        self.skyline.plots_bought_total += plots.iter().filter(|l| **l != primary).count() as u32;
        self.skyline.last_start_day = Some(day);
        let pos = self.lots[primary].center;
        let headline = if record_bid {
            format!("{dev_name} breaks ground on {name}: {height:.0} m planned, set to be the city's tallest")
        } else {
            format!("{dev_name} breaks ground on {name}, a {height:.0} m {}", tower.league().label())
        };
        let tick = self.clock.tick;
        self.skyline.push_news(tick, headline, pos, Some(bid));
        self.events.push(SimEvent::BuildingChanged(bid));
        self.events.push(SimEvent::LotsChanged);
        bid
    }

    /// A league tower topped out: its day, the record book if it is the
    /// tallest, and a line of news either way.
    pub(super) fn tower_finished(&mut self, bid: BuildingId) {
        let Some(b) = self.buildings.get(bid) else { return };
        let Some(t) = b.plot.tower else { return };
        if t.topped_out_day.is_some() {
            return;
        }
        let day = self.clock.day() as u32;
        let name = b.name.clone();
        let dev = self.owner_of(bid).map(|(_, o)| o.name.clone()).unwrap_or_else(|| "A developer".into());
        let pos = self.footprint(bid).map(|l| l.center).unwrap_or_default();
        if let Some(t) = self.buildings[bid].plot.tower.as_mut() {
            t.topped_out_day = Some(day);
        }
        self.skyline.topped_total += 1;
        let rank = self.skyline_rank(bid).unwrap_or(1);
        let tallest_other = self.skyline_ranking().into_iter().filter(|(id, _)| *id != bid).map(|x| x.1).fold(0.0, f32::max);
        let headline = if rank == 1 && t.height > tallest_other {
            self.skyline.records.push(RecordEntry { day, name: name.clone(), developer: dev.clone(), height: t.height, building: Some(bid) });
            if self.skyline.records.len() > 60 {
                self.skyline.records.remove(0);
            }
            format!("{dev} tops out {name} at {:.0} m, the city's tallest", t.height)
        } else {
            format!("{dev} tops out {name} at {:.0} m, the city's {} tallest", t.height, ordinal(rank))
        };
        let tick = self.clock.tick;
        self.skyline.push_news(tick, headline, pos, Some(bid));
    }

    /// Land value: an address by a landmark tower is worth more, the
    /// taller the tower the further it reaches. Called from the land
    /// value's strip 3.
    pub(super) fn splat_towers(&self, b: &mut LandValueBuilder) {
        for (id, bld) in self.buildings.iter() {
            let Some(t) = &bld.plot.tower else { continue };
            if !bld.operating() {
                continue;
            }
            let Some(c) = self.footprint(id).map(|l| l.center) else { continue };
            let r = (140.0 + t.height * 0.4).min(460.0);
            let w = (0.04 + 0.08 * (t.height / MEGATALL_M)).min(0.14);
            b.splat(c, r, w);
        }
    }

    /// Finish every tower site at once (dev): demolitions cleared, the
    /// plots joined, the towers topped out.
    pub fn finish_towers(&mut self) -> usize {
        let ids: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| b.plot.tower.is_some() && b.construction.is_some()).map(|(id, _)| id).collect();
        for &id in &ids {
            let pending = self.buildings[id].plot.pending_lots.clone();
            for l in pending {
                if let Some(other) = self.lots.get(l).and_then(|x| x.building).filter(|o| *o != id) {
                    if self.buildings.get(other).is_some_and(|o| o.demolition.is_some()) {
                        self.finish_demolition(other);
                    }
                }
                self.claim_reserved(l);
            }
            self.finish_construction(id);
        }
        ids.len()
    }
}

/// Pressure floors to assume where pressure does not cap heights yet (a
/// small or new town): enough for a tower.
const PRESSURE_MAX_FLOORS_SITE: u8 = 40;
