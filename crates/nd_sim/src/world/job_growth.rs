//! [r18-jobs] Job-side growth: busy works and shops short of room grow in
//! place while they trade (an extra floor, a bigger shed) instead of only
//! by rebuilds that shut them for days; people take jobs near home and
//! move nearer work, so the commute comes down; a mega-block's jobs go to
//! its own residents first and the town's jobless are hired before
//! newcomers off the train.
//!
//! - `extend_busy_firms` (daily, from `daily_estate`): starts extensions on
//!   fully staffed, paying businesses whose land or trade has room, and
//!   finishes those whose works are done (`Building::extension`).
//! - `open_posts` (daily, before them): [r42-density] firms fill the floors
//!   they have (`crate::posts`): an office while the town has people for the
//!   desks, a shop or a factory while it is busy and pays.
//! - `commute_job_moves` (daily): workers with a long way to work take a
//!   free job at least half as far, paying about as well.
//! - `commute_home_move` (per household, from `daily_household`): a
//!   household whose earners travel far moves to a free home it can afford
//!   at half the distance or less.
//! - `megablock_reserved`: the tenants of a mega-block whose residents
//!   still work outside, which outsiders do not take (`pick_job_for`).

use super::*;
use crate::buildings::{Extension, Occupant};
use crate::citizens::HouseholdId;
use crate::hash::{hash01, mix, unit};
use slotmap::Key;

/// Days an extension takes; the business trades throughout.
pub const EXTENSION_DAYS: u64 = 2;
/// Days after one extension before the next may start.
pub const EXTENSION_COOLDOWN_DAYS: u64 = 6;
/// Works grow to at most this many floors (8 jobs a floor).
pub const INDUSTRY_MAX_FLOORS: u8 = 5;
/// Shops grow to what the street allows (`World::height_cap`), and to
/// this many on a quiet one.
pub const SHOP_QUIET_FLOORS: u8 = 3;
/// Chance a day each eligible business starts one.
pub const EXTENSION_CHANCE: f32 = 0.35;
/// A job's score in the job search rises this much a kilometre from home
/// (staffing is 0..1, the food chain's lead 0.3-0.5).
pub const COMMUTE_WEIGHT_PER_KM: f32 = 0.35;
/// A worker this far from work (straight line, metres) looks for a nearer job.
pub const SWITCH_MIN_M: f32 = 800.0;
/// ... one at most this share of the distance ...
pub const SWITCH_SHARE: f32 = 0.5;
/// ... paying at least this share of the old wage.
pub const SWITCH_WAGE: f32 = 0.9;
/// Chance a day each such worker looks.
pub const SWITCH_CHANCE: f32 = 0.3;
/// A household whose earners are this far from work on average moves
/// nearer (to half the distance or less) when it can.
pub const MOVE_MIN_M: f32 = 1000.0;
/// Chance a day each such household looks.
pub const MOVE_CHANCE: f32 = 0.12;
/// Days in a home before a household moves again for the commute.
pub const MOVE_SETTLE_DAYS: u64 = 7;

/// [r42-density] A firm takes on at most this share more people a day.
pub const POSTS_STEP: f32 = 0.15;
/// [r42-density] Takings over costs at which a business with every post
/// filled takes on more people: a factory as soon as it pays; a shop or a
/// kitchen only when it is run off its feet. Between the two its trade
/// pays for a second one (`develop::COVER_TO_EXPAND`), under other homes:
/// when shops hired at the same margin they ate the earnings that brought
/// the next, and shopfronts stood empty.
pub const POSTS_MARGIN: f32 = 1.05;
pub const POSTS_MARGIN_SHOP: f32 = 1.3;
/// [r42-density] The posts opened in a day over the town: this share of the
/// people it has for them, and never more than this many (6% of the jobs of
/// a town of 4,000, 1.3% of a city's of 18,000: a big city loaded with
/// sparse offices fills them over weeks).
pub const POSTS_POOL_SHARE: f32 = 0.25;
pub const POSTS_A_DAY: f32 = 250.0;
/// [r42-density] People out of work between two jobs: not a pool to hire from.
pub const BETWEEN_JOBS: f32 = 0.03;
/// [r42-density] Offices give up empty desks once more than this share of
/// the town's posts stand open, and a firm those over this share of its own.
pub const POSTS_TOWN_VACANT: f32 = 0.08;
pub const POSTS_FIRM_VACANT: f32 = 0.15;

/// [r18-jobs] City-wide tallies of job-side growth. Old saves: zeros.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct JobGrowthStats {
    #[serde(default)]
    pub extensions_started_total: u32,
    #[serde(default)]
    pub extensions_done_total: u32,
    /// Jobs the finished extensions added.
    #[serde(default)]
    pub extension_jobs_total: u32,
    #[serde(default)]
    pub job_moves_total: u32,
    #[serde(default)]
    pub job_moves_today: u32,
    #[serde(default)]
    pub home_moves_total: u32,
    #[serde(default)]
    pub home_moves_today: u32,
    /// Newcomers who arrived without a job because the town's own jobless
    /// came first.
    #[serde(default)]
    pub newcomers_behind_locals_total: u32,
    /// [r42-density] Posts firms opened on the floors they had, and the
    /// empty desks offices gave up.
    #[serde(default)]
    pub posts_opened_total: u32,
    #[serde(default)]
    pub posts_opened_today: u32,
    #[serde(default)]
    pub posts_closed_total: u32,
}

impl World {
    /// [r42-density] Posts the business at `bid` could still open on the
    /// floors it has: a real place of its kind's (`posts::real_m2`) less its
    /// own. 0 for trades that work their ground, sites, the city's places.
    pub fn posts_room(&self, bid: BuildingId) -> u16 {
        let Some(b) = self.buildings.get(bid) else { return 0 };
        let Some(z) = b.business() else { return 0 };
        if z.closed || !b.operating() || b.is_derelict() || (b.is_special() && !b.is_tenant()) || !z.kind.market_role().going_concern() {
            return 0;
        }
        let Some(m2) = crate::posts::real_m2(z.kind) else { return 0 };
        ((self.business_area(bid) / m2).floor() as u16).saturating_sub(b.jobs)
    }

    /// [r42-density] Desks every office in town could still put on the
    /// floors it has (`Economy::posts_room`).
    pub(in crate::world) fn desks_room(&self) -> u32 {
        self.buildings.iter().filter(|(_, b)| b.business().is_some_and(|z| z.kind == BusinessKind::Office)).map(|(id, _)| self.posts_room(id) as u32).sum()
    }

    /// [r42-density] The business at `bid` runs `posts` posts on the floors
    /// it has from now on (a tenant's units are its host's).
    fn set_posts(&mut self, bid: BuildingId, posts: u16) {
        let area = self.business_area(bid);
        let Some(b) = self.buildings.get(bid).filter(|_| area > 0.0 && posts > 0) else { return };
        let m2 = area / posts as f32;
        let (host, who) = match b.unit_of {
            Some(h) => (h, Occupant::Tenant(bid)),
            None => (bid, Occupant::Main),
        };
        let Some(h) = self.buildings.get_mut(host) else { return };
        for u in h.units.iter_mut().filter(|u| u.occupant == who) {
            u.post_m2 = m2;
        }
        if h.units.is_empty() {
            h.post_m2 = m2;
        }
        h.recompute_capacity();
        if host != bid {
            let jobs = self.buildings[host].units.iter().filter(|u| u.occupant == who).map(|u| u.jobs).sum();
            self.buildings[bid].jobs = jobs;
        }
    }

    /// [r42-density] Firms with every post filled take on more people on
    /// the floors they have, before they build or rent more: a shop, a
    /// kitchen or a factory while its trade pays, an office while the town has
    /// people for the desks (its clients are out of town). No more posts a
    /// day than the town's jobless and the grown-ups its empty homes would
    /// bring can fill in a few days, so jobs and homes fill together and a
    /// city saved with sparse offices fills them over weeks. When too many
    /// posts stand open, offices give up empty desks (nobody is let go).
    pub(in crate::world) fn open_posts(&mut self) {
        self.job_growth.posts_opened_today = 0;
        let e = &self.economy;
        let adults = if e.households > 0 { (e.working_age as f32 / e.households as f32).clamp(0.5, 3.0) } else { 1.3 };
        let hands = e.unemployed as f32 - e.working_age as f32 * BETWEEN_JOBS + e.homes_open() as f32 * adults - e.jobs_free as f32;
        let mut budget = (hands * POSTS_POOL_SHARE).min(POSTS_A_DAY).max(0.0) as u32;
        let slack = e.jobs_free as f32 > e.jobs_permanent as f32 * POSTS_TOWN_VACANT;
        let day = self.clock.day();
        let mut firms: Vec<(bool, f32, BuildingId, u16)> = Vec::new();
        let mut spare: Vec<(BuildingId, u16)> = Vec::new();
        for (id, b) in self.buildings.iter() {
            let Some(z) = b.business() else { continue };
            let office = z.kind == BusinessKind::Office;
            let room = self.posts_room(id);
            if office {
                let keep = b.workers.len() as f32 * (1.0 + POSTS_FIRM_VACANT);
                if slack && b.operating() && !z.closed && b.jobs as f32 > keep.max(crate::posts::MIN_POSTS as f32) {
                    spare.push((id, b.jobs - (b.jobs - keep.ceil() as u16).div_ceil(2)));
                    continue;
                }
            }
            let margin = if super::tenants::fits_shopfront(z.kind) { POSTS_MARGIN_SHOP } else { POSTS_MARGIN };
            if room == 0 || b.free_jobs() > 0 || z.days_open < 2 || !(office || z.trading(3, margin, true)) {
                continue;
            }
            firms.push((office, hash01(b.seed, day, 0x9057), id, room));
        }
        for (id, posts) in spare {
            let was = self.buildings[id].jobs;
            self.set_posts(id, posts.max(crate::posts::MIN_POSTS));
            self.job_growth.posts_closed_total += was.saturating_sub(self.buildings[id].jobs) as u32;
        }
        // The shops, kitchens and factories first: the town eats before it types.
        firms.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        for (_, _, id, room) in firms {
            if budget == 0 {
                break;
            }
            let was = self.buildings[id].jobs;
            let more = ((was as f32 * POSTS_STEP).ceil() as u16).max(1).min(room).min(budget.min(u16::MAX as u32) as u16);
            self.set_posts(id, was + more);
            let opened = self.buildings[id].jobs.saturating_sub(was) as u32;
            budget = budget.saturating_sub(opened);
            self.job_growth.posts_opened_today += opened;
            self.job_growth.posts_opened_total += opened;
        }
        self.economy.posts_room = self.desks_room();
    }

    /// [r18-jobs] Is the town big enough for the commute to count
    /// ([`WorldConfig::commute_min_pop`])?
    pub(in crate::world) fn commute_counts(&self) -> bool {
        self.citizens.len() as u32 >= self.config.commute_min_pop
    }

    /// The middle of a building's lot.
    pub(in crate::world) fn job_spot(&self, b: BuildingId) -> Option<Vec2> {
        self.buildings.get(b).and_then(|x| self.lots.get(x.lot)).map(|l| l.center)
    }

    /// [r18-jobs] Floors a busy business at `bid` would add now (1), or
    /// `None` when it is not one that grows in place, not busy, short of
    /// money, waiting out a cooldown or without room.
    pub fn extension_room(&self, bid: BuildingId) -> Option<u8> {
        let b = self.buildings.get(bid)?;
        let z = b.business()?;
        if !matches!(b.land_use, LandUse::Commercial | LandUse::Industrial) || !b.operating() || b.is_special() || b.is_derelict() || z.closed {
            return None;
        }
        if !b.units.is_empty() || b.plot.tower.is_some() || b.plot.megablock.is_some() || !matches!(b.plot.form, None | Some(crate::estate::Form::Merged)) || !b.plot.pending_lots.is_empty() {
            return None;
        }
        if !z.kind.market_role().going_concern() || self.grows_over_land(bid) {
            return None;
        }
        // [r42-density] It fills the floors it has before it adds one.
        if self.posts_room(bid) > 0 {
            return None;
        }
        let tick = self.clock.tick;
        if let Some(x) = b.extension {
            if x.active || tick < x.done_tick + EXTENSION_COOLDOWN_DAYS * 1440 {
                return None;
            }
        }
        // Busy: every post filled, open a while and paying its way.
        if b.jobs == 0 || b.free_jobs() > 0 || z.days_open < 5 || !z.trading(3, 1.05, true) {
            return None;
        }
        // Short of room: the town has people looking for work, or wants
        // more of this use, or the trade is so good it pays to grow.
        let e = &self.economy;
        let jobless = e.unemployed as f32 > e.jobs_free as f32 + 0.01 * e.working_age as f32;
        let thriving = z.trading(3, 1.3, true);
        if !jobless && !thriving && e.demand_for(b.land_use) < 0.3 {
            return None;
        }
        // Room: works up to their own limit (sheds and stacked floors do
        // not need a busy street), shops to what the street allows
        // (`height_cap`) or a few floors; neither over a deck or past a
        // district's height limit.
        let mut cap = match b.land_use {
            LandUse::Industrial => INDUSTRY_MAX_FLOORS,
            _ => self.height_cap(b.lot).max(SHOP_QUIET_FLOORS),
        };
        let lots: Vec<LotId> = std::iter::once(b.lot).chain(b.plot.extra_lots.iter().copied()).collect();
        if let Some(d) = self.deck_cap_plots(&lots) {
            cap = cap.min(d);
        }
        if let Some(m) = self.height_limit_at(b.lot) {
            cap = cap.min((m / crate::towers::FLOOR_M[b.land_use.index()]).floor().clamp(1.0, 255.0) as u8);
        }
        if b.floors >= cap {
            return None;
        }
        if z.money < Self::extension_cost(b, 1) * 1.5 {
            return None;
        }
        // A floor that adds no posts (a trade whose staff do not grow with
        // its floors) is not worth building.
        let mut grown = b.clone();
        grown.floors = b.floors + 1;
        grown.residents = Vec::new();
        grown.workers = Vec::new();
        grown.recompute_capacity();
        if grown.jobs <= b.jobs {
            return None;
        }
        Some(1)
    }

    /// What the works cost the business: by the jobs they add.
    fn extension_cost(b: &Building, floors: u8) -> f32 {
        let k = 1.0 + b.plot.extra_lots.len() as f32;
        let per = match b.land_use {
            LandUse::Industrial => 8.0,
            _ if b.tier == Tier::High => 4.0,
            _ => 3.0,
        };
        200.0 + 45.0 * per * k * floors as f32
    }

    /// [r18-jobs] Start an extension on `bid` if it has room for one. True
    /// if it started.
    pub fn start_extension(&mut self, bid: BuildingId) -> bool {
        let Some(floors) = self.extension_room(bid) else { return false };
        let tick = self.clock.tick;
        let cost = Self::extension_cost(&self.buildings[bid], floors);
        self.transfer(Account::Business(bid), Account::Outside, cost, Kind::Building);
        let b = &mut self.buildings[bid];
        let done_total = b.extension.map_or(0, |x| x.done_total);
        b.extension = Some(Extension { started_tick: tick, done_tick: tick + EXTENSION_DAYS * 1440, floors, active: true, done_total });
        let what = if b.land_use == LandUse::Industrial { "a bigger works" } else { "another floor" };
        let name = b.name.clone();
        for w in b.workers.clone() {
            if let Some(c) = self.citizens.get_mut(w) {
                c.remember(tick, format!("Builders in at {name}: {what}, and we keep working through it."));
            }
        }
        self.job_growth.extensions_started_total += 1;
        true
    }

    /// [r18-jobs] Extensions whose works are done add their floors (and
    /// the jobs with them).
    fn finish_extensions(&mut self) {
        let tick = self.clock.tick;
        let due: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| b.extension.is_some_and(|x| x.active && x.done_tick <= tick)).map(|(id, _)| id).collect();
        for bid in due {
            let b = &mut self.buildings[bid];
            let Some(mut x) = b.extension else { continue };
            x.active = false;
            x.done_total = x.done_total.saturating_add(1);
            b.extension = Some(x);
            // Pulled down or rebuilt meanwhile: the works came to nothing.
            if !b.operating() || b.business().is_none() {
                continue;
            }
            let before = b.jobs;
            b.floors = b.floors.saturating_add(x.floors);
            b.recompute_capacity();
            let added = b.jobs.saturating_sub(before);
            let value = if self.lots.contains_key(self.buildings[bid].lot) { self.lot_value(self.buildings[bid].lot) } else { self.buildings[bid].land_value };
            self.buildings[bid].update_rent(value);
            self.job_growth.extensions_done_total += 1;
            self.job_growth.extension_jobs_total += added as u32;
            self.events.push(SimEvent::BuildingChanged(bid));
        }
    }

    /// [r18-jobs] The day's extensions: finish what is built, then start
    /// new ones on the busiest firms short of room, a few a day.
    pub(in crate::world) fn extend_busy_firms(&mut self) {
        self.finish_extensions();
        let max = (3 + self.buildings.len() / 250).min(14);
        let day = self.clock.day() as u64;
        let mut cands: Vec<(f32, BuildingId)> = self
            .buildings
            .iter()
            .filter(|(_, b)| matches!(b.land_use, LandUse::Commercial | LandUse::Industrial) && b.business().is_some() && b.free_jobs() == 0)
            .map(|(id, b)| (b.business().map_or(0.0, |z| z.money), id))
            .collect();
        cands.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut started = 0;
        for (_, bid) in cands {
            if started >= max {
                break;
            }
            if hash01(bid.data().as_ffi(), day, 0xE47E_2D18) >= EXTENSION_CHANCE {
                continue;
            }
            if self.start_extension(bid) {
                started += 1;
            }
        }
    }

    // ── the commute ────────────────────────────────────────────────────────

    /// [r18-jobs] Workers far from work take a free job nearer home that
    /// pays about as well: at most half the distance, the nearest first.
    /// Up to a fortieth of the workforce a day (20 at least).
    pub(in crate::world) fn commute_job_moves(&mut self) {
        self.job_growth.job_moves_today = 0;
        if !self.commute_counts() {
            return;
        }
        let day = self.clock.day() as u64;
        let reserved = self.megablock_reserved();
        // Free jobs: where, and the base wage.
        let mut open: Vec<(BuildingId, Vec2, f32, u16)> = self
            .buildings
            .iter()
            .filter(|(id, b)| b.operating() && b.free_jobs() > 0 && self.hires_now(*id, b, &reserved))
            .filter_map(|(id, b)| Some((id, self.lots.get(b.lot)?.center, b.wage(), b.free_jobs())))
            .collect();
        if open.is_empty() {
            return;
        }
        let workers = self.citizens.values().filter(|c| c.work.is_some()).count();
        let cap = (workers / 40).max(20);
        let ids: Vec<CitizenId> = self.citizens.keys().collect();
        let mut moved = 0;
        for cid in ids {
            if moved >= cap {
                break;
            }
            let Some(c) = self.citizens.get(cid) else { continue };
            let (Some(home), Some(work)) = (c.home, c.work) else { continue };
            if c.inside == Some(work) || matches!(c.activity, Activity::Traveling { purpose: Purpose::Work, .. }) {
                continue;
            }
            if hash01(c.seed, day, 0x0C0_3417) >= SWITCH_CHANCE {
                continue;
            }
            let Some(wb) = self.buildings.get(work) else { continue };
            // A site crew, an owner's own shop, an island job: as they are.
            if !wb.operating() || wb.business().is_some_and(|z| z.owner == Some(cid)) {
                continue;
            }
            let (Some(h), Some(w)) = (self.job_spot(home), self.job_spot(work)) else { continue };
            // [r42-hkbugs] As far as it is on foot (`World::on_foot`).
            let d = self.on_foot(h, w);
            if d < SWITCH_MIN_M {
                continue;
            }
            if self.island_of(home).is_some() || self.island_of(work).is_some() {
                continue;
            }
            let wage = wb.wage();
            let best = open
                .iter()
                .enumerate()
                .filter(|(_, (id, p, wg, n))| *n > 0 && *id != work && *wg >= wage * SWITCH_WAGE && p.distance(h) <= d * SWITCH_SHARE)
                .min_by(|a, b| a.1 .1.distance(h).total_cmp(&b.1 .1.distance(h)).then(a.1 .0.cmp(&b.1 .0)))
                .map(|(i, _)| i);
            let Some(i) = best else { continue };
            let job = open[i].0;
            if self.island_of(job).is_some() {
                continue;
            }
            open[i].3 -= 1;
            if let Some(b) = self.buildings.get_mut(work) {
                b.workers.retain(|x| *x != cid);
            }
            let old_name = self.buildings.get(work).map_or_else(String::new, |b| b.name.clone());
            self.assign_job(cid, job);
            let tick = self.clock.tick;
            let name = self.buildings[job].name.clone();
            let c = &mut self.citizens[cid];
            c.remember(tick, format!("Left {old_name} for {name}, nearer home. Half the trip."));
            moved += 1;
        }
        self.job_growth.job_moves_today = moved as u32;
        self.job_growth.job_moves_total += moved as u32;
    }

    /// [r18-jobs] A household whose earners travel far moves to a free home
    /// it can afford (a tier no worse) at half the distance or less, the
    /// nearest; now and then (a hash of the household and the day), a few
    /// a day. True if it moved.
    pub(in crate::world) fn commute_home_move(&mut self, hid: HouseholdId, income: f32) -> bool {
        let Some(hh) = self.households.get(hid) else { return false };
        let Some(home) = hh.home else { return false };
        if !self.commute_counts() {
            return false;
        }
        let today = self.clock.day();
        if today < hh.moved_day + MOVE_SETTLE_DAYS || unit(mix(hid.data().as_ffi() ^ 0xC0_3417, today)) >= MOVE_CHANCE {
            return false;
        }
        let cap = (self.households.len() / 150).max(10) as u32;
        if self.job_growth.home_moves_today >= cap || self.island_of(home).is_some() {
            return false;
        }
        let jobs: Vec<Vec2> = hh.members.iter().filter_map(|m| self.citizens.get(*m)?.work).filter_map(|w| self.job_spot(w)).collect();
        if jobs.is_empty() {
            return false;
        }
        let Some(h) = self.job_spot(home) else { return false };
        let far = |p: Vec2| jobs.iter().map(|j| j.distance(p)).sum::<f32>() / jobs.len() as f32;
        let d = far(h);
        if d < MOVE_MIN_M {
            return false;
        }
        let Some(hb) = self.buildings.get(home) else { return false };
        // A mega-block home stays: its corridors are the commute.
        if hb.plot.megablock.is_some() {
            return false;
        }
        let tier = hb.tier;
        let budget = income * trips::AFFORDABLE_SHARE;
        let mut cands: Vec<(f32, BuildingId)> = self
            .buildings
            .iter()
            .filter(|(id, b)| *id != home && self.offers_home(b) && b.tier >= tier && self.rent_felt(Some(hid), *id) <= budget)
            .filter_map(|(id, b)| Some((far(self.lots.get(b.lot)?.center), id)))
            .filter(|(x, id)| *x <= d * SWITCH_SHARE && self.island_of(*id).is_none())
            .collect();
        if cands.is_empty() {
            return false;
        }
        cands.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let near: Vec<BuildingId> = cands.iter().take(6).map(|x| x.1).collect();
        let near = if self.has_children(hid) { self.family_homes(near) } else { near };
        let Some(&to) = near.first() else { return false };
        self.move_household(hid, to, "Moved to {}, nearer work.");
        self.job_growth.home_moves_today += 1;
        self.job_growth.home_moves_total += 1;
        true
    }

    // ── locals first ───────────────────────────────────────────────────────

    /// [r18-jobs] The tenants of every open mega-block some of whose
    /// working residents still work outside it: their free jobs wait for
    /// the block's own people (the daily swap and the job search), not
    /// for outsiders.
    pub(in crate::world) fn megablock_reserved(&self) -> std::collections::BTreeSet<BuildingId> {
        let mut out = std::collections::BTreeSet::new();
        if self.megablocks.opened_total == 0 {
            return out;
        }
        for block in self.megablock_list() {
            if self.megablock_of(block) != Some(block) {
                continue;
            }
            let outside = self.buildings[block].residents.iter().filter_map(|r| self.citizens.get(*r)).any(|c| c.can_work() && c.work.is_none_or(|w| self.megablock_of(w) != Some(block)));
            if outside {
                out.extend(self.tenants_of(block));
            }
        }
        out
    }
}
