//! [r14-builders] Builder companies and the builders' merchant, the
//! `World` side (`crate::builders` has the numbers, names and books).
//!
//! - [`World::tender_site`]: a site's job goes to a contractor in town with
//!   a crew free, else to a firm from out of town.
//! - [`World::buy_site_load`]: the delivery being ordered, line by line of
//!   the site's bill ([`World::site_load`]): the builder's yard, a scrap
//!   yard, the cheapest of the merchant and the makers, else an import.
//! - [`World::builders_hourly`]: merchants restock their trade stock,
//!   contractors fill their yards in the morning, the crews' sites list.
//! - [`World::builders_daily`]: the books, and the builders gone bust;
//!   [r34-builders] each contractor takes on and lets go crews with its
//!   order book (`contractors_review`), and the town's builders out of
//!   work look for work, take site work out of town, or move away
//!   (`builders_labour_daily`).
//! - [`World::crew_site`]: where a contractor's worker goes to work today:
//!   [r34-builders] one crew a job ([`World::crew_job`]), and a site goes
//!   at the pace of the hands at work on it ([`World::site_pace`]).

use super::market::TruckOrigin;
use super::*;
use crate::builders as bld;
use crate::buildings::{SiteBuilder, SiteContract, SiteLoad};

/// Colour index of the lorries the builders send (the trade livery is put
/// on in `dispatch_truck`).
const SITE_LORRY_COLOR: u8 = 7;

/// [r34-builders] A job one of a contractor's crews is on: a building site,
/// or a ground clean-up (`World::cleanups`, by its id).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CrewJob {
    Site(BuildingId),
    Cleanup(u32),
}

impl World {
    // ── reading ─────────────────────────────────────────────────────────────

    /// The site's bill for the delivery it is ordering now: a list of
    /// (good, quantity), the stage's lines still to order
    /// ([`World::site_lines_to_order`], r14-materials' bill by build type).
    pub fn site_load(&self, bid: BuildingId) -> Vec<(Resource, f32)> {
        self.site_lines_to_order(bid).into_iter().map(|l| (l.good, l.qty)).collect()
    }

    /// A contractor's yard that is open for work.
    pub fn is_contractor(&self, bid: BuildingId) -> bool {
        self.buildings.get(bid).is_some_and(Self::open_contractor)
    }

    /// [r37-econ] (audit item 53) The one "open contractor" test: a
    /// standing building whose business is a contractor, not shut.
    fn open_contractor(b: &Building) -> bool {
        b.operating() && b.business().is_some_and(|z| z.kind == BusinessKind::Contractor && !z.closed)
    }

    /// [r37-econ] (audit item 53) Every contractor's yard open for work, in
    /// id order.
    pub fn contractors(&self) -> impl Iterator<Item = (BuildingId, &Building)> + '_ {
        self.buildings.iter().filter(|(_, b)| Self::open_contractor(b))
    }

    /// The crews a contractor runs (its staff in crews of `CREW_SIZE`).
    pub fn contractor_crews(&self, bid: BuildingId) -> u16 {
        self.buildings.get(bid).map_or(0, |b| bld::crews(b.workers.len()))
    }

    /// The sites a contractor is building now.
    pub fn contractor_sites(&self, bid: BuildingId) -> &[BuildingId] {
        self.builder_sites.get(&bid).map_or(&[], |v| v.as_slice())
    }

    /// Who is building site `bid`: the name, and the contractor's yard
    /// when it is a firm in town.
    pub fn site_builder(&self, bid: BuildingId) -> Option<(String, Option<BuildingId>)> {
        let k = self.buildings.get(bid)?.construction.as_ref()?.contract.as_ref()?;
        Some(match &k.builder {
            SiteBuilder::Local(c) => (self.buildings.get(*c).map_or_else(|| "a builder since gone".to_string(), |b| b.name.clone()), Some(*c)),
            SiteBuilder::OutOfTown { name, .. } => (name.clone(), None),
        })
    }

    /// The colour of the site's builder's vans (a `FLEET_COLOURS` index)
    /// and whether it is a firm in town, for the site's look.
    pub fn site_builder_livery(&self, bid: BuildingId) -> Option<(u8, bool)> {
        let k = self.buildings.get(bid)?.construction.as_ref()?.contract.as_ref()?;
        match &k.builder {
            SiteBuilder::Local(c) => Some((self.fleet_colour_or_default(*c), true)),
            SiteBuilder::OutOfTown { livery, .. } => Some((*livery, false)),
        }
    }

    /// The crews' sites, by contractor: rebuilt from the sites' contracts.
    pub(super) fn refresh_builder_sites(&mut self) {
        let mut m: BTreeMap<BuildingId, Vec<BuildingId>> = BTreeMap::new();
        for (id, b) in self.buildings.iter() {
            if b.demolition.is_some() {
                continue;
            }
            if let Some(c) = b.construction.as_ref().and_then(|c| c.contract.as_ref()).and_then(|k| k.local()) {
                m.entry(c).or_default().push(id);
            }
        }
        self.builder_sites = m;
    }

    /// [r34-builders] The jobs a contractor's crews are on, one crew each,
    /// in the order the crews take them: its building sites (as let), then
    /// the ground clean-ups let to it.
    pub fn contractor_jobs(&self, yard: BuildingId) -> Vec<CrewJob> {
        let mut v: Vec<CrewJob> = self
            .builder_sites
            .get(&yard)
            .map(|s| s.iter().copied().filter(|s| self.buildings.get(*s).is_some_and(|b| b.construction.is_some() && b.demolition.is_none())).map(CrewJob::Site).collect())
            .unwrap_or_default();
        v.extend(self.cleanups.iter().filter(|j| j.contractor == Some(yard)).map(|j| CrewJob::Cleanup(j.id)));
        v
    }

    /// [r34-builders] Which of its yard's crews worker `cid` is on: the
    /// staff list in crews of `CREW_SIZE`, a short last crew joining the
    /// one before it (`builders::crews`).
    pub fn crew_number(&self, yard: BuildingId, cid: CitizenId) -> Option<usize> {
        let b = self.buildings.get(yard)?;
        let i = b.workers.iter().position(|w| *w == cid)?;
        let n = bld::crews(b.workers.len()) as usize;
        if n == 0 {
            return None;
        }
        Some((i / bld::CREW_SIZE as usize).min(n - 1))
    }

    /// [r34-builders] The members of crew `k` of a contractor.
    pub fn crew_members(&self, yard: BuildingId, k: usize) -> Vec<CitizenId> {
        let Some(b) = self.buildings.get(yard) else { return Vec::new() };
        let n = bld::crews(b.workers.len()) as usize;
        if k >= n {
            return Vec::new();
        }
        let size = bld::CREW_SIZE as usize;
        let end = if k + 1 == n { b.workers.len() } else { (k + 1) * size };
        b.workers[k * size..end].to_vec()
    }

    /// [r34-builders] The crew on a job (`SiteContract::crew`,
    /// `CleanupJob::crew`).
    fn job_crew(&self, job: CrewJob) -> Option<u8> {
        match job {
            CrewJob::Site(s) => self.buildings.get(s)?.construction.as_ref()?.contract.as_ref()?.crew,
            CrewJob::Cleanup(id) => self.cleanups.iter().find(|j| j.id == id)?.crew,
        }
    }

    fn set_job_crew(&mut self, job: CrewJob, crew: Option<u8>) {
        match job {
            CrewJob::Site(s) => {
                if let Some(k) = self.buildings.get_mut(s).and_then(|b| b.construction.as_mut()).and_then(|c| c.contract.as_mut()) {
                    k.crew = crew;
                }
            }
            CrewJob::Cleanup(id) => {
                if let Some(j) = self.cleanups.iter_mut().find(|j| j.id == id) {
                    j.crew = crew;
                }
            }
        }
    }

    /// [r34-builders] Put a crew on each of a contractor's jobs that has
    /// none (or a crew it no longer has, its staff having shrunk): the
    /// lowest crew free, the oldest job first. A crew keeps its job while
    /// it lasts, so the crews do not swap sites when one is finished.
    pub(super) fn assign_crews(&mut self, yard: BuildingId) {
        let n = self.buildings.get(yard).map_or(0, |b| bld::crews(b.workers.len())) as u8;
        let mut jobs = self.contractor_jobs(yard);
        let since = |w: &World, j: &CrewJob| match j {
            CrewJob::Site(s) => w.buildings.get(*s).and_then(|b| b.construction.as_ref()).and_then(|c| c.contract.as_ref()).map_or(0, |k| k.since),
            CrewJob::Cleanup(id) => w.cleanups.iter().find(|x| x.id == *id).map_or(0, |x| x.start_tick),
        };
        jobs.sort_by_key(|j| (since(self, j), *j));
        let mut used: Vec<bool> = vec![false; n as usize];
        let mut need: Vec<CrewJob> = Vec::new();
        for j in jobs {
            match self.job_crew(j) {
                Some(k) if k < n && !used[k as usize] => used[k as usize] = true,
                _ => need.push(j),
            }
        }
        for j in need {
            let free = used.iter().position(|u| !u);
            if let Some(k) = free {
                used[k] = true;
            }
            self.set_job_crew(j, free.map(|k| k as u8));
        }
    }

    /// [r34-builders] The job contractor's worker `cid` is on: their crew's,
    /// none while their crew has no job.
    pub fn crew_job(&self, cid: CitizenId) -> Option<CrewJob> {
        let yard = self.citizens.get(cid)?.work?;
        if !self.builder_sites.contains_key(&yard) && !self.cleanups.iter().any(|j| j.contractor == Some(yard)) {
            return None;
        }
        let k = self.crew_number(yard, cid)? as u8;
        self.contractor_jobs(yard).into_iter().find(|j| self.job_crew(*j) == Some(k))
    }

    /// [r14-builders] Where contractor's worker `cid` goes to work today:
    /// [r34-builders] their crew's job (a building site, or the muster
    /// point of a ground clean-up), or the yard while it has none.
    pub fn crew_site(&self, cid: CitizenId) -> Option<BuildingId> {
        match self.crew_job(cid)? {
            CrewJob::Site(s) => Some(s),
            CrewJob::Cleanup(id) => self.cleanups.iter().find(|j| j.id == id).and_then(|j| j.anchor),
        }
    }

    /// [r34-builders] The crew of site `bid`: the contractor's crew put on
    /// it, or the labourers a firm from out of town hired at the gate.
    pub fn site_crew(&self, bid: BuildingId) -> Vec<CitizenId> {
        let Some(b) = self.buildings.get(bid) else { return Vec::new() };
        match b.construction.as_ref().and_then(|c| c.contract.as_ref()).and_then(|k| k.local()) {
            Some(yard) => match self.job_crew(CrewJob::Site(bid)) {
                Some(k) => self.crew_members(yard, k as usize),
                None => Vec::new(),
            },
            None => b.workers.clone(),
        }
    }

    /// [r34-builders] The crew of a ground clean-up (its contractor's crew
    /// put on it; none for a firm from out of town, whose men drive in).
    pub fn cleanup_crew(&self, id: u32) -> Vec<CitizenId> {
        let Some(yard) = self.cleanups.iter().find(|j| j.id == id).and_then(|j| j.contractor) else { return Vec::new() };
        match self.job_crew(CrewJob::Cleanup(id)) {
            Some(k) => self.crew_members(yard, k as usize),
            None => Vec::new(),
        }
    }

    /// [r34-builders] Is `cid` at work at `at` now (inside, working)?
    pub fn at_work_on(&self, cid: CitizenId, at: BuildingId) -> bool {
        self.citizens.get(cid).is_some_and(|c| c.inside == Some(at) && matches!(c.activity, Activity::Working))
    }

    /// [r34-builders] Hands at work on site `bid` now: its crew on site,
    /// and a firm from out of town's own men (`OUT_OF_TOWN_OWN_HANDS`, in
    /// the working day).
    pub fn site_hands(&self, bid: BuildingId) -> u16 {
        let Some(c) = self.buildings.get(bid).and_then(|b| b.construction.as_ref()) else { return 0 };
        let here = self.site_crew(bid).into_iter().filter(|m| self.at_work_on(*m, bid)).count() as u16;
        let own = if c.contract.as_ref().is_some_and(|k| k.local().is_none()) && self.clock.is_work_hours() { bld::OUT_OF_TOWN_OWN_HANDS } else { 0 };
        here + own
    }

    /// [r34-builders] Who drives site `bid`'s crane: one of its crew, the
    /// same all through the job (the one its seed picks), or None where a
    /// firm from out of town has hired nobody (its own driver drives it,
    /// [`World::crane_running`]).
    pub fn crane_operator(&self, bid: BuildingId) -> Option<CitizenId> {
        let seed = self.buildings.get(bid)?.seed;
        self.site_crew(bid).into_iter().filter_map(|c| self.citizens.get(c).map(|x| (crate::hash::mix(x.seed, seed ^ 0xC7A1E), c))).min_by_key(|(h, c)| (*h, *c)).map(|(_, c)| c)
    }

    /// [r34-builders] Is site `bid`'s crane at work now: its operator up in
    /// the cab (at work on the site), or a firm from out of town's own
    /// driver in the working day. No operator: the crane stands still.
    pub fn crane_running(&self, bid: BuildingId) -> bool {
        let Some(c) = self.buildings.get(bid).and_then(|b| b.construction.as_ref()) else { return false };
        match self.crane_operator(bid) {
            Some(op) => self.at_work_on(op, bid),
            None => c.contract.as_ref().is_some_and(|k| k.local().is_none()) && self.clock.is_work_hours(),
        }
    }

    /// [r34-builders] How fast site `bid` goes now: the hands at work on it
    /// (`builders::hands_pace`: none, it stands still; a full crew, the
    /// pace it was always built at) times the site's own pace
    /// ([`World::site_factor`]). [r37-econ] (audit item 22) The one pace:
    /// the tick, the inspector and the ETA all read it.
    pub fn site_pace(&self, bid: BuildingId) -> f32 {
        self.site_pace_with(bid, self.has_local_trade())
    }

    /// [`World::site_pace`] with the town's trade known (`has_local_trade`).
    pub(in crate::world) fn site_pace_with(&self, bid: BuildingId, local_trade: bool) -> f32 {
        if !self.buildings.get(bid).is_some_and(|b| b.construction.as_ref().is_some_and(|c| !c.held)) {
            return 0.0;
        }
        bld::hands_pace(self.site_hands(bid)) * self.site_factor(bid, local_trade)
    }

    /// [r37-econ] (audit item 22) Site `bid`'s pace with a full crew on it:
    /// carried up the steps by hand ([`super::construction::CARRY_PACE`]),
    /// times its firm's pace (`Construction::firm_pace`).
    pub fn site_factor(&self, bid: BuildingId, local_trade: bool) -> f32 {
        let Some(c) = self.buildings.get(bid).and_then(|b| b.construction.as_ref()) else { return 0.0 };
        let carry = if self.site_carried(bid) { super::construction::CARRY_PACE } else { 1.0 };
        carry * c.firm_pace(local_trade)
    }

    /// [r37-econ] (audit item 22) Working hours left on site `bid` at its
    /// own pace with a full crew (carrying and the firm counted), for the
    /// inspector's "done about".
    pub fn site_work_hours_left(&self, bid: BuildingId) -> f32 {
        let Some(c) = self.buildings.get(bid).and_then(|b| b.construction.as_ref()) else { return 0.0 };
        c.work_hours_left() / self.site_factor(bid, self.has_local_trade()).max(0.01)
    }

    /// [r34-builders] Is there a building trade in town (a contractor
    /// open)? Firms from out of town are the slower fallback only then: a
    /// new town with none is built by them at the full pace.
    pub fn has_local_trade(&self) -> bool {
        self.contractors().next().is_some()
    }

    // ── tendering ───────────────────────────────────────────────────────────

    /// What the job at `bid` should cost: its materials at the estimate's
    /// price for the whole bill, and its crew's payroll for the days.
    pub fn job_estimate(&self, bid: BuildingId) -> (f32, f32) {
        let Some(b) = self.buildings.get(bid) else { return (0.0, 0.0) };
        let Some(c) = &b.construction else { return (0.0, 0.0) };
        // The whole bill (every stage) at the estimate's price.
        let materials = crate::catalogue::bill_value(&self.site_bill(bid)) * bld::MATERIAL_ESTIMATE;
        // [r37-econ] (audit item 22) One crew a site, as hired.
        let labour = bld::CREW_SIZE as f32 * c.days * Building::SITE_WAGE * bld::LABOUR_SHARE;
        // [r19-flagsS] (FL15) Carried up the steps by hand: the crew is on
        // it a quarter longer.
        let labour = if self.site_carried(bid) { labour / super::construction::CARRY_PACE } else { labour };
        (materials, labour)
    }

    /// Jobs each contractor has on now: [r34-builders] its building sites
    /// and its ground clean-ups (one crew each).
    fn contractor_load(&self) -> BTreeMap<BuildingId, u16> {
        let mut m: BTreeMap<BuildingId, u16> = self.builder_sites.iter().map(|(c, v)| (*c, v.len() as u16)).collect();
        for j in &self.cleanups {
            if let Some(y) = j.contractor {
                *m.entry(y).or_insert(0) += 1;
            }
        }
        m
    }

    /// [r34-builders] The nearest contractor in town with a crew free (its
    /// jobs fewer than its crews at work: one crew a job) within reach of
    /// `at`; one with more of its crews idle bids keener.
    pub(super) fn free_contractor(&self, at: Vec2) -> Option<BuildingId> {
        let load = self.contractor_load();
        let mut best: Option<(f32, BuildingId)> = None;
        for (id, b) in self.contractors() {
            let crews = bld::crews(b.workers.len());
            let busy = load.get(&id).copied().unwrap_or(0);
            if crews == 0 || busy >= crews {
                continue;
            }
            let Some(l) = self.lots.get(b.lot) else { continue };
            let d = l.center.distance(at);
            if d > bld::LOCAL_REACH {
                continue;
            }
            // Nearer first; a contractor with crews idle bids keener.
            let score = d / 1000.0 + busy as f32 / crews as f32;
            if best.is_none_or(|(s, x)| score < s || (score == s && id < x)) {
                best = Some((score, id));
            }
        }
        best.map(|(_, id)| id)
    }

    /// Does `bid` need a builder: no contract yet, or its contractor gone
    /// or shut?
    pub(super) fn needs_tender(&self, bid: BuildingId) -> bool {
        let Some(c) = self.buildings.get(bid).and_then(|b| b.construction.as_ref()) else { return false };
        if c.follows_park || c.held {
            return false;
        }
        match c.contract.as_ref().map(|k| &k.builder) {
            None => true,
            Some(SiteBuilder::Local(y)) => !self.is_contractor(*y),
            Some(SiteBuilder::OutOfTown { .. }) => false,
        }
    }

    /// Put the job at site `bid` out to tender: the nearest contractor in
    /// town with a crew free and the site within reach takes it, else a
    /// firm from out of town. A contractor's crew are its own staff: the
    /// site's labourers go (to the contractor, when it has room).
    pub fn tender_site(&mut self, bid: BuildingId) {
        if !self.needs_tender(bid) {
            return;
        }
        let Some(at) = self.building_lot(bid).map(|l| l.center) else { return };
        let (materials, labour) = self.job_estimate(bid);
        // What is left to build: a job taken over half way costs the rest.
        let (left, deliveries_left) = self.buildings[bid].construction.as_ref().map_or((1.0, 4), |c| ((1.0 - c.progress).clamp(0.1, 1.0), Construction::DELIVERIES.saturating_sub(c.deliveries).max(1)));
        let estimate = (materials * deliveries_left as f32 / Construction::DELIVERIES as f32) + labour * left;
        // [r34-builders] One crew a job: a contractor with a crew free.
        let best = self.free_contractor(at);
        let tick = self.clock.tick;
        let old_paid = 0.0;
        let contract = match best {
            Some(yard) => {
                self.builders.today.let_local += 1;
                SiteContract { builder: SiteBuilder::Local(yard), price: estimate * bld::LOCAL_MARGIN, paid: old_paid, since: tick, crew: None }
            }
            None => {
                self.builders.today.let_outside += 1;
                let seed = self.buildings[bid].seed;
                let h = crate::hash::mix(seed, 0x0B7_70E);
                SiteContract {
                    builder: SiteBuilder::OutOfTown { name: bld::out_of_town_name(h), livery: (crate::hash::mix(h, 0x11) % crate::companies::FLEET_COLOURS.len() as u64) as u8 },
                    price: materials * deliveries_left as f32 / Construction::DELIVERIES as f32 + labour * left * bld::OUT_OF_TOWN_MARKUP,
                    paid: old_paid,
                    since: tick,
                    crew: None,
                }
            }
        };
        // A job taken over keeps its start, for the build time.
        let since = self.buildings[bid].construction.as_ref().and_then(|c| c.contract.as_ref()).map(|k| k.since);
        let local = contract.local();
        let name = local.and_then(|y| self.buildings.get(y)).map(|b| b.name.clone());
        let b = &mut self.buildings[bid];
        if let Some(c) = b.construction.as_mut() {
            let mut k = contract;
            if let Some(s) = since {
                k.since = s;
            }
            c.contract = Some(k);
        }
        b.recompute_capacity();
        // A contractor's own crew: the labourers the site took on go, to
        // the contractor when it has jobs open.
        if let Some(yard) = local {
            let crew = std::mem::take(&mut self.buildings[bid].workers);
            let site_name = self.buildings[bid].name.clone();
            let firm = name.unwrap_or_default();
            for cid in crew {
                if self.citizens.get(cid).is_none_or(|c| c.work != Some(bid)) {
                    continue;
                }
                let room = self.buildings.get(yard).is_some_and(|y| (y.workers.len() as u16) < y.jobs);
                if room {
                    self.citizens[cid].work = None;
                    self.assign_job(cid, yard);
                } else {
                    self.lay_off(cid, Some(format!("{firm} brought its own crew to {site_name}. Looking for the next site.")));
                }
            }
            self.builder_sites.entry(yard).or_default().push(bid);
            self.assign_crews(yard);
        }
        self.events.push(SimEvent::BuildingChanged(bid));
    }

    // ── buying a delivery ───────────────────────────────────────────────────

    /// The delivery site `bid` is ordering now: the next instalment is
    /// paid, then each line of the stage's bill is bought and sent, each
    /// load booked on the site's `due` list before its lorry leaves (a load
    /// handed over on the spot finds it counted out). The stage counts when
    /// the last of them is in (`site_received`).
    pub(super) fn buy_site_load(&mut self, bid: BuildingId) {
        let Some(at) = self.building_lot(bid).map(|l| l.center) else { return };
        // [r46-estates] An estate builds with what its homes have sold for.
        if !self.housing_pays(bid) {
            return;
        }
        if self.needs_tender(bid) {
            self.tender_site(bid);
        }
        let lines = self.site_load(bid);
        let Some(c) = self.buildings[bid].construction.as_mut() else { return };
        let q = c.deliveries.min(Construction::DELIVERIES - 1);
        if lines.is_empty() {
            // Everything for this stage is here (or on the road): an old
            // save's stage, or a bill that shrank. Count it in.
            if c.due.is_empty() {
                c.deliveries = c.deliveries.saturating_add(1);
                c.ordered = false;
            }
            return;
        }
        c.ordered = true;
        let yard = self.buildings[bid].construction.as_ref().and_then(|c| c.contract.as_ref()).and_then(|k| k.local()).filter(|y| self.is_contractor(*y));
        self.pay_instalment(bid);
        let buyer = match yard {
            Some(y) => Account::Business(y),
            None => self.site_payer(bid),
        };
        let mut imports: Vec<(Resource, f32)> = Vec::new();
        for (r, n) in lines {
            self.builders.today.material_units += n;
            let left = self.buy_site_line(bid, at, q, yard, buyer, r, n);
            if left > 0.05 {
                imports.push((r, left));
            }
        }
        // The rest from out of town, all of the stage's imports on one lorry.
        if let Some(&(lead, _)) = imports.first() {
            let cost: f32 = imports.iter().map(|(r, n)| n * r.base_price() * IMPORT_MARKUP).sum();
            let total: f32 = imports.iter().map(|(_, n)| n).sum();
            // [r17-goods] Counted with the town's imports, so the new chains'
            // pressures (a batching plant, a saw mill) see the sites' wants.
            for &(r, n) in &imports {
                self.economy.taxes.note_import(r, n);
            }
            self.economy.materials_today += cost;
            self.pay_for_materials(buyer, yard, Account::Outside, cost);
            if let Some(c) = self.buildings[bid].construction.as_mut() {
                c.due.extend(imports.iter().map(|&(good, qty)| SiteLoad { good, qty, stage: q, via: lead }));
            }
            self.import(bid, lead, total, 0.0);
            self.builders.today.import_loads += 1;
        }
    }

    /// Book a load for the site's stage `q` before its lorry goes.
    fn book_site_load(&mut self, site: BuildingId, q: u8, r: Resource, got: f32) {
        if let Some(c) = self.buildings.get_mut(site).and_then(|b| b.construction.as_mut()) {
            c.due.push(SiteLoad { good: r, qty: got, stage: q, via: r });
        }
    }

    /// One line of a delivery, `want` of good `r`: from the builder's own
    /// yard, a scrap yard (steel), or the cheapest of the merchant (which
    /// stocks the material itself) and the makers of what it is made from in
    /// town (`local_from`). Returns how much is still wanted (imported).
    #[allow(clippy::too_many_arguments)]
    fn buy_site_line(&mut self, site: BuildingId, at: Vec2, q: u8, yard: Option<BuildingId>, buyer: Account, r: Resource, want: f32) -> f32 {
        // The builder's own yard stock, in its own lorry.
        if let Some(y) = yard {
            let have = self.buildings[y].business().map_or(0.0, |z| z.stock_of(r));
            if have >= want {
                let got = self.buildings[y].business_mut().expect("it has stock, so a business").take(r, want);
                self.book_site_load(site, q, r, got);
                self.queue_truck(TruckOrigin::Building(y), Cargo { from: y, to: site, resource: r, amount: got, price: 0.0 }, SITE_LORRY_COLOR);
                self.builders.today.yard_loads += 1;
                return want - got;
            }
        }
        let src = crate::catalogue::local_source(r);
        // [K34] Steel cut from old boxes at a scrap yard goes in first.
        if src == Some(Resource::Metal) {
            if let Some(sy) = self.scrap_steel_for(at, want) {
                let got = self.buildings[sy].business_mut().expect("scrap_steel_for picks a scrap business").take(Resource::Metal, want);
                if got > 0.0 {
                    let cost = got * Resource::Metal.base_price();
                    self.pay_for_materials(buyer, yard, Account::Business(sy), cost);
                    if let Some(z) = self.buildings[sy].business_mut() {
                        z.revenue_today += cost;
                        z.deals += 1;
                    }
                    self.economy.market.deals_today += 1;
                    self.book_site_load(site, q, r, got);
                    self.ship(sy, site, r, got, cost);
                    self.builders.today.scrap_loads += 1;
                    return want - got;
                }
            }
        }
        // The cheapest of the merchant (the material itself) and the makers
        // of what it is made from.
        let merchant = self.merchant_with(r, at, want);
        let maker = src.and_then(|s| self.maker_of(s, at, want, site).map(|(m, p)| (m, p, s)));
        let use_merchant = match (merchant, maker) {
            (Some((_, pm)), Some((_, pk, _))) => pm <= pk,
            (Some(_), None) => true,
            _ => false,
        };
        if let (true, Some((m, price))) = (use_merchant, merchant) {
            let got = self.buildings[m].business_mut().expect("merchant_with picks a business").take(r, want);
            if got > 0.0 {
                let cost = got * price;
                self.pay_for_materials(buyer, yard, Account::Business(m), cost);
                if let Some(z) = self.buildings[m].business_mut() {
                    z.revenue_today += cost;
                    z.deals += 1;
                }
                self.economy.market.deals_today += 1;
                self.builders.today.trade_sales += cost;
                self.builders.today.merchant_loads += 1;
                self.builders.today.merchant_units += got;
                self.book_site_load(site, q, r, got);
                // The merchant delivers in its own lorry.
                self.queue_truck(TruckOrigin::Building(m), Cargo { from: m, to: site, resource: r, amount: got, price: cost }, SITE_LORRY_COLOR);
                return want - got;
            }
        } else if let Some((seller, price, s)) = maker {
            let got = self.buildings[seller].business_mut().expect("maker_of picks a business").take(s, want);
            if got > 0.0 {
                let cost = got * price;
                self.pay_for_materials(buyer, yard, Account::Business(seller), cost);
                if let Some(z) = self.buildings[seller].business_mut() {
                    z.revenue_today += cost;
                    z.deals += 1;
                }
                self.economy.market.deals_today += 1;
                self.builders.today.maker_loads += 1;
                self.book_site_load(site, q, r, got);
                let cargo = Cargo { from: seller, to: site, resource: r, amount: got, price: cost };
                if let Some(y) = yard.filter(|y| bld::lorries(self.contractor_crews(*y)) > 0) {
                    // The builder fetches it in its own lorry.
                    self.builders.today.collected += 1;
                    self.queue_truck(TruckOrigin::Building(y), cargo, SITE_LORRY_COLOR);
                } else {
                    // A haulier brings it.
                    self.ship(seller, site, r, got, cost);
                }
                return want - got;
            }
        }
        want
    }

    /// The nearest open merchant in reach with `want` of `r` on its racks,
    /// and its trade price.
    fn merchant_with(&self, r: Resource, at: Vec2, want: f32) -> Option<(BuildingId, f32)> {
        self.buildings
            .iter()
            .filter(|(_, b)| b.operating() && b.business().is_some_and(|z| z.kind == BusinessKind::BuildersMerchant && !z.closed && z.stock_of(r) >= want))
            .filter_map(|(m, b)| self.lots.get(b.lot).map(|l| (m, b, l.center.distance(at))))
            .filter(|(_, _, d)| *d <= bld::LOCAL_REACH)
            .min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)))
            .map(|(m, b, _)| (m, b.business().map_or(0.0, |z| z.sell_price(r, b.jobs))))
    }

    /// The buyer of a site's materials pays the seller; a contractor books
    /// it as spending.
    fn pay_for_materials(&mut self, buyer: Account, yard: Option<BuildingId>, to: Account, cost: f32) {
        self.transfer(buyer, to, cost, Kind::Building);
        if let Some(z) = yard.and_then(|y| self.buildings.get_mut(y)).and_then(|b| b.business_mut()) {
            z.spend_today += cost;
        }
    }

    /// The instalment due as a delivery is ordered: what is left of the
    /// price over the deliveries still to come. To a contractor in town, or
    /// out of town for a firm from there (its fee: the materials it buys
    /// are paid for as they are bought).
    fn pay_instalment(&mut self, bid: BuildingId) {
        let Some(c) = self.buildings.get(bid).and_then(|b| b.construction.as_ref()) else { return };
        let Some(k) = c.contract.clone() else { return };
        let left = Construction::DELIVERIES.saturating_sub(c.deliveries).max(1) as f32;
        let payer = self.site_payer(bid);
        match k.builder {
            SiteBuilder::Local(y) => {
                let due = ((k.price - k.paid) / left).max(0.0);
                if due <= 0.0 || !self.is_contractor(y) {
                    return;
                }
                self.transfer(payer, Account::Business(y), due, Kind::Building);
                if let Some(z) = self.buildings.get_mut(y).and_then(|b| b.business_mut()) {
                    z.revenue_today += due;
                    z.deals += 1;
                }
                self.builders.today.contracts_paid += due;
                if let Some(k) = self.buildings.get_mut(bid).and_then(|b| b.construction.as_mut()).and_then(|c| c.contract.as_mut()) {
                    k.paid += due;
                }
            }
            SiteBuilder::OutOfTown { .. } => {
                // Its fee is its labour at the markup; materials are paid
                // for line by line.
                let (materials, _) = self.job_estimate(bid);
                let fee_total = (k.price - materials).max(0.0);
                let due = ((fee_total - k.paid) / left).max(0.0);
                if due <= 0.0 {
                    return;
                }
                self.transfer(payer, Account::Outside, due, Kind::Building);
                self.builders.today.outside_paid += due;
                if let Some(k) = self.buildings.get_mut(bid).and_then(|b| b.construction.as_mut()).and_then(|c| c.contract.as_mut()) {
                    k.paid += due;
                }
            }
        }
    }

    /// Site `bid` opened: the books, and the contractor's crew step out.
    pub(super) fn site_finished(&mut self, bid: BuildingId, site: &Construction) {
        let tick = self.clock.tick;
        let Some(k) = &site.contract else { return };
        self.builders.today.finished += 1;
        self.builders.today.build_days += tick.saturating_sub(k.since) as f32 / crate::clock::MINUTES_PER_DAY as f32;
        let Some(yard) = k.local() else { return };
        self.builders.today.finished_local += 1;
        if let Some(v) = self.builder_sites.get_mut(&yard) {
            v.retain(|s| *s != bid);
        }
        let crew: Vec<CitizenId> = self.buildings.get(yard).map_or(Vec::new(), |y| y.workers.clone());
        let name = self.buildings.get(bid).map(|b| b.name.clone()).unwrap_or_default();
        for cid in crew {
            if self.step_out(cid, bid) {
                self.citizens[cid].remember(tick, format!("Topped out {name}. On to the next job."));
            }
        }
    }

    /// Someone at work inside `bid` steps out of its door, nothing to do.
    /// False when they were not in there.
    pub(super) fn step_out(&mut self, cid: CitizenId, bid: BuildingId) -> bool {
        let entrance = self.building_entrance(bid).unwrap_or(Vec2::ZERO);
        let next = self.clock.tick + 1;
        let Some(c) = self.citizens.get_mut(cid).filter(|c| c.inside == Some(bid)) else { return false };
        c.inside = None;
        c.pos = entrance;
        c.prev_pos = entrance;
        c.activity = Activity::Idle;
        c.next_decision_tick = next;
        true
    }

    /// [r46-estates] The builders leave site `bid` as it stands (its money
    /// ran out): the contract is off, a contractor's crew goes on to its next
    /// job, the site's own hands are laid off.
    pub(super) fn release_builders(&mut self, bid: BuildingId) {
        let Some(b) = self.buildings.get_mut(bid) else { return };
        let Some(c) = b.construction.as_mut() else { return };
        let yard = c.contract.take().and_then(|k| k.local());
        let (hands, name) = (std::mem::take(&mut b.workers), b.name.clone());
        for cid in hands {
            if self.citizens.get(cid).is_some_and(|c| c.work == Some(bid)) {
                self.lay_off(cid, Some(format!("No more money at {name}: the whole crew's laid off.")));
            }
            self.step_out(cid, bid);
        }
        let crew = yard.and_then(|y| self.buildings.get(y)).map_or(Vec::new(), |y| y.workers.clone());
        let tick = self.clock.tick;
        for cid in crew {
            if self.step_out(cid, bid) {
                self.citizens[cid].remember(tick, format!("They stopped paying at {name}. We packed up the tools."));
            }
        }
        self.refresh_builder_sites();
    }

    // ── the hour and the day ────────────────────────────────────────────────

    /// Every sim hour: the crews' sites list; the merchants restock their
    /// trade stock; at the start of the working day the contractors fill
    /// their yards from the merchant.
    pub(super) fn builders_hourly(&mut self) {
        self.refresh_builder_sites();
        // [r34-builders] A crew on each job (staff come and go).
        let yards: Vec<BuildingId> = self.builder_sites.keys().copied().chain(self.cleanups.iter().filter_map(|j| j.contractor)).collect();
        for y in yards {
            self.assign_crews(y);
        }
        let ids: Vec<(BuildingId, BusinessKind)> = self
            .buildings
            .iter()
            .filter(|(_, b)| b.operating())
            .filter_map(|(id, b)| b.business().filter(|z| !z.closed && matches!(z.kind, BusinessKind::Contractor | BusinessKind::BuildersMerchant)).map(|z| (id, z.kind)))
            .collect();
        if ids.is_empty() {
            return;
        }
        self.refresh_seller_index();
        let materials = crate::catalogue::merchant_stock();
        let morning = self.clock.hour() == 7;
        for (id, kind) in ids {
            match kind {
                BusinessKind::BuildersMerchant => self.merchant_restock(id, &materials),
                BusinessKind::Contractor if morning => self.yard_restock(id, &materials),
                _ => {}
            }
        }
    }

    /// A merchant tops up each material it trades in: from the makers in
    /// town (not another merchant), else a bulk import.
    fn merchant_restock(&mut self, id: BuildingId, materials: &[Resource]) {
        let Some(at) = self.building_lot(id).map(|l| l.center) else { return };
        let jobs = self.buildings[id].jobs.max(4) as f32;
        let target = bld::MERCHANT_STOCK_PER_JOB * jobs;
        // Its money shared over the materials it is short of, so one dear
        // line does not empty the till before the racks are all stocked.
        let short = materials
            .iter()
            .filter(|r| self.buildings[id].business().is_some_and(|z| z.stock_of(**r) + z.inbound_of(**r) < target * bld::MERCHANT_REORDER))
            .count()
            .max(1) as f32;
        let budget = self.buildings[id].business().map_or(0.0, |z| z.money.max(0.0)) / short;
        for &r in materials {
            let (stock, inbound, money) = {
                let z = self.buildings[id].business().expect("a merchant: a business");
                (z.stock_of(r), z.inbound_of(r), z.money)
            };
            if stock + inbound >= target * bld::MERCHANT_REORDER {
                continue;
            }
            // Nothing bought on money it has not got: what it can afford of
            // the shortfall (a bulk import with its duty is the dearest way).
            let unit = r.base_price() * bld::MERCHANT_BULK_IMPORT * (1.0 + self.economy.taxes.import_duty.max(0.0));
            let want = (target - stock - inbound).min(money.max(0.0).min(budget) / unit.max(0.01)).floor();
            if want < target * 0.1 {
                continue;
            }
            // From a maker of what it is made from (`local_from`), else imported.
            let src = crate::catalogue::local_source(r);
            if let Some((seller, price, s)) = src.and_then(|s| self.maker_of(s, at, want, id).map(|(m, p)| (m, p, s))) {
                let got = self.buildings[seller].business_mut().expect("maker_of picks a business").take(s, want);
                if got > 0.0 {
                    let cost = got * price;
                    self.transfer(Account::Business(id), Account::Business(seller), cost, Kind::Supplies);
                    if let Some(z) = self.buildings[seller].business_mut() {
                        z.revenue_today += cost;
                        z.deals += 1;
                    }
                    if let Some(z) = self.buildings[id].business_mut() {
                        z.spend_today += cost;
                    }
                    self.economy.market.deals_today += 1;
                    self.ship(seller, id, r, got, cost);
                    continue;
                }
            }
            let cost = want * r.base_price() * bld::MERCHANT_BULK_IMPORT;
            // [tax] The import duty on top, as on any business's import.
            let duty = cost * self.economy.taxes.import_duty;
            self.transfer(Account::Business(id), Account::Outside, cost, Kind::Imports);
            if duty > 0.0 {
                self.pay_city(Account::Business(id), Flow::ImportDuty, duty, None);
                self.economy.taxes.duty_today += duty;
            }
            if let Some(z) = self.buildings[id].business_mut() {
                z.spend_today += cost + duty;
            }
            self.economy.taxes.note_import(r, want);
            self.economy.market.imports_today += cost;
            self.import(id, r, want, cost);
        }
    }

    /// The cheapest maker of `r` in town with stock for a buyer at `at`
    /// (no merchant: they buy from the makers).
    fn maker_of(&mut self, r: Resource, at: Vec2, amount: f32, buyer: BuildingId) -> Option<(BuildingId, f32)> {
        self.refresh_seller_index();
        let mut best: Option<(BuildingId, f32)> = None;
        for &(id, pos) in self.seller_index.get(&r).map(|v| v.as_slice()).unwrap_or(&[]) {
            if id == buyer {
                continue;
            }
            let Some(b) = self.buildings.get(id) else { continue };
            let Some(z) = &b.business() else { continue };
            if z.closed || !b.operating() || z.kind == BusinessKind::BuildersMerchant || z.stock_of(r) < amount * 0.5 {
                continue;
            }
            let price = z.sell_price(r, b.jobs) + HAULAGE * pos.distance(at) * r.base_price();
            if best.is_none_or(|(_, p)| price < p) {
                best = Some((id, price));
            }
        }
        best
    }

    /// A contractor's morning run to the merchant: its yard filled to a
    /// load per crew of each material, from the nearest merchant with stock.
    fn yard_restock(&mut self, id: BuildingId, materials: &[Resource]) {
        let crews = self.contractor_crews(id);
        if crews == 0 {
            return;
        }
        let Some(at) = self.building_lot(id).map(|l| l.center) else { return };
        let target = bld::YARD_UNITS_PER_CREW * crews as f32;
        for &r in materials {
            let (stock, inbound, money) = {
                let z = self.buildings[id].business().expect("a builder's yard: a business");
                (z.stock_of(r), z.inbound_of(r), z.money)
            };
            if stock + inbound >= target * 0.5 {
                continue;
            }
            let want = target - stock - inbound;
            let merchant = self
                .buildings
                .iter()
                .filter(|(_, b)| b.operating() && b.business().is_some_and(|z| z.kind == BusinessKind::BuildersMerchant && !z.closed && z.stock_of(r) >= want * 0.5))
                .filter_map(|(m, b)| self.lots.get(b.lot).map(|l| (m, l.center.distance(at))))
                .filter(|(_, d)| *d <= bld::LOCAL_REACH)
                .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
                .map(|(m, _)| m);
            let Some(m) = merchant else { continue };
            let jobs = self.buildings[m].jobs;
            let price = self.buildings[m].business().map_or(0.0, |z| z.sell_price(r, jobs));
            // What it can pay for, of what the racks hold.
            let have = self.buildings[m].business().map_or(0.0, |z| z.stock_of(r));
            let want = want.min(have).min(money.max(0.0) / price.max(0.01)).floor();
            if want < target * 0.25 {
                continue;
            }
            let got = self.buildings[m].business_mut().expect("merchant_with picks a business").take(r, want);
            let cost = got * price;
            self.transfer(Account::Business(id), Account::Business(m), cost, Kind::Supplies);
            if let Some(z) = self.buildings[m].business_mut() {
                z.revenue_today += cost;
                z.deals += 1;
            }
            if let Some(z) = self.buildings[id].business_mut() {
                z.spend_today += cost;
            }
            self.builders.today.trade_sales += cost;
            self.builders.today.merchant_units += got;
            self.economy.market.deals_today += 1;
            // Fetched in its own lorry.
            self.note_inbound(id, r, got);
            self.queue_truck(TruckOrigin::Building(id), Cargo { from: m, to: id, resource: r, amount: got, price: cost }, SITE_LORRY_COLOR);
        }
    }

    /// Midnight: the merchants' and contractors' standing go into the day's
    /// books, which roll. (The merchants' takings follow as they close
    /// their own, `BuildersBook::note_merchant_takings`. Contractors going bust are counted as they shut,
    /// `note_business_closed`.)
    pub(super) fn builders_daily(&mut self) {
        let mut t = self.builders.today;
        t.contractors = 0;
        t.contractor_money = 0.0;
        t.crews = 0;
        t.merchants = 0;
        t.merchant_takings = 0.0;
        for b in self.buildings.values() {
            let Some(z) = &b.business() else { continue };
            if z.closed || !b.operating() {
                continue;
            }
            match z.kind {
                BusinessKind::Contractor => {
                    t.contractors += 1;
                    t.contractor_money += z.money;
                    t.crews += bld::crews(b.workers.len()) as u32;
                }
                BusinessKind::BuildersMerchant => {
                    t.merchants += 1;
                }
                _ => {}
            }
        }
        self.builders.today = t;
        // [r34-builders] Each contractor takes on or lets go a crew with its
        // order book; the town's builders out of work find work, go out of
        // town for it, or move away.
        self.contractors_review(t.let_outside);
        self.builders_labour_daily();
        self.builders.roll(self.clock.day() as u32);
    }

    /// [r34-builders] Midnight: each contractor sizes its crews to its order
    /// book. Every crew on its books has a job and work went out of town
    /// today: it takes on one more crew (its posts, filled by the town's
    /// job search or by builders moving in for the work), if it has the
    /// money and is not still filling the last one. Two or more crews idle
    /// for `SLACK_DAYS` days: it lets one go (back into the job search).
    /// More jobs than crews at work for `SHORT_DAYS` days (staff left): its
    /// newest job goes back to tender. A yard just opened (or from an
    /// older save) starts from the posts it opened with.
    pub(super) fn contractors_review(&mut self, outside_today: u32) {
        let load = self.contractor_load();
        let ids: Vec<BuildingId> = self.contractors().map(|(id, _)| id).collect();
        for id in ids {
            let (staffed, mut book, money, mut slack, mut short, free) = {
                let b = &self.buildings[id];
                let z = b.business().expect("a contractor: a business");
                let book = if z.crews == 0 { (b.jobs / bld::CREW_SIZE).clamp(1, bld::MAX_CREWS) } else { z.crews };
                (bld::crews(b.workers.len()), book, z.money, z.slack_days, z.short_days, b.free_jobs())
            };
            let jobs = load.get(&id).copied().unwrap_or(0);
            // Jobs with no crew to put on them.
            if jobs > staffed {
                self.builders.today.no_crew_sites += (jobs - staffed) as u32;
                short = short.saturating_add(1);
                if short >= bld::SHORT_DAYS {
                    self.hand_back_newest(id);
                    short = 0;
                }
            } else {
                short = 0;
            }
            if jobs >= book && outside_today > 0 && free < bld::CREW_SIZE && book < bld::MAX_CREWS && money >= bld::HIRE_CUSHION * (book + 1) as f32 {
                book += 1;
                slack = 0;
                self.builders.today.crews_hired += 1;
            } else if jobs + 2 <= book && book > 1 {
                slack = slack.saturating_add(1);
                if slack >= bld::SLACK_DAYS {
                    book -= 1;
                    slack = 0;
                    self.builders.today.crews_let_go += 1;
                }
            } else {
                slack = 0;
            }
            if let Some(z) = self.buildings[id].business_mut() {
                z.crews = book;
                z.slack_days = slack;
                z.short_days = short;
            }
            self.buildings[id].recompute_capacity();
            // Staff past its posts are let go: the last taken on (the idle
            // crews' hands: crews take the jobs in order).
            let firm = self.buildings[id].name.clone();
            while self.buildings[id].workers.len() > self.buildings[id].jobs as usize {
                let Some(&cid) = self.buildings[id].workers.last() else { break };
                self.leave_job(cid, id, Some(format!("Let go by {firm}: not enough work for the crews. Looking for the next job.")));
                self.builders.today.laid_off += 1;
            }
        }
    }

    /// [r34-builders] A contractor short of crews hands its newest building
    /// site back to tender (another firm in town with a crew free takes
    /// it, else one from out of town), or its newest clean-up to a firm
    /// from out of town.
    fn hand_back_newest(&mut self, yard: BuildingId) {
        let jobs = self.contractor_jobs(yard);
        let Some(job) = jobs.iter().rev().find(|j| self.job_crew(**j).is_none()).or(jobs.last()).copied() else { return };
        self.builders.today.handed_back += 1;
        match job {
            CrewJob::Site(s) => {
                if let Some(v) = self.builder_sites.get_mut(&yard) {
                    v.retain(|x| *x != s);
                }
                let since = self.buildings.get(s).and_then(|b| b.construction.as_ref()).and_then(|c| c.contract.as_ref()).map(|k| k.since);
                if let Some(c) = self.buildings.get_mut(s).and_then(|b| b.construction.as_mut()) {
                    c.contract = None;
                }
                self.tender_site(s);
                if let (Some(since), Some(k)) = (since, self.buildings.get_mut(s).and_then(|b| b.construction.as_mut()).and_then(|c| c.contract.as_mut())) {
                    k.since = since;
                }
            }
            CrewJob::Cleanup(id) => {
                if let Some(j) = self.cleanups.iter_mut().find(|j| j.id == id) {
                    j.contractor = None;
                    j.crew = None;
                    j.firm = bld::out_of_town_name(crate::hash::mix(id as u64, 0xC1EA));
                }
            }
        }
    }

    /// [r34-builders] Builders who can take a contractor's open post: in
    /// the trade, out of work and looking.
    pub(in crate::world) fn builder_posts_open(&self) -> u32 {
        self.contractors().map(|(_, b)| b.free_jobs() as u32).sum()
    }

    /// [r34-builders] A contractor with posts open, the nearest to `near`
    /// (or any), for a builder looking for work or moving in for it.
    pub(in crate::world) fn contractor_hiring(&self, near: Option<Vec2>) -> Option<BuildingId> {
        self.contractors()
            .filter(|(_, b)| b.free_jobs() > 0)
            .filter_map(|(id, b)| self.lots.get(b.lot).map(|l| (id, near.map_or(0.0, |p| p.distance(l.center)))))
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
            .map(|(id, _)| id)
    }

    /// [r34-builders] Is `cid` one of the town's builders (has worked for a
    /// contractor or on a site)?
    pub fn is_builder(&self, cid: CitizenId) -> bool {
        self.builders.trade.contains(&cid)
    }

    /// [r34-builders] Is `cid` on site work out of town now?
    pub fn away_work(&self, cid: CitizenId) -> bool {
        self.builders.away.contains_key(&cid)
    }

    /// [r34-builders] The town's builders on site work out of town now.
    pub fn commuting_out(&self) -> usize {
        self.builders.away.len()
    }

    /// [r34-builders] Someone took a job at `job`: a contractor's post or a
    /// site's makes them one of the town's builders; any job ends a spell
    /// out of work, or of site work out of town.
    pub(in crate::world) fn note_hired(&mut self, cid: CitizenId, job: BuildingId) {
        let trade = self.buildings.get(job).is_some_and(|b| b.construction.is_some() || b.business().is_some_and(|z| z.kind == BusinessKind::Contractor));
        if trade {
            self.builders.trade.insert(cid);
        }
        self.builders.out_of_work.remove(&cid);
        self.builders.away.remove(&cid);
    }

    /// [r34-builders] Midnight: the town's builders. Those gone from town
    /// are forgotten; one who lost their job starts looking; a spell out of
    /// town that is over ends (looking again); one out of work for
    /// `LOOK_DAYS` takes site work out of town while the region has it
    /// (`builders::region_posts`: a commute out, paid `AWAY_PAY` of the
    /// site wage, and not counted out of work); one out of work for
    /// `MOVE_AWAY_DAYS` with nothing out of town either and no other
    /// earner at home moves away with the household.
    pub(super) fn builders_labour_daily(&mut self) {
        let today = self.clock.day() as u32;
        let citizens = &self.citizens;
        self.builders.trade.retain(|c| citizens.contains_key(*c));
        self.builders.out_of_work.retain(|c, _| citizens.get(*c).is_some_and(|c| c.work.is_none() && c.can_work()));
        self.builders.away.retain(|c, until| *until > today && citizens.get(*c).is_some_and(|c| c.work.is_none() && c.can_work()));
        let looking: Vec<CitizenId> = self.builders.trade.iter().copied().filter(|c| self.citizens[*c].work.is_none() && self.citizens[*c].can_work() && !self.builders.away.contains_key(c) && !self.builders.out_of_work.contains_key(c)).collect();
        for c in looking {
            self.builders.out_of_work.insert(c, today);
            let tick = self.clock.tick;
            self.citizens[c].income = GIG_INCOME * Self::skill_of(self.citizens[c].seed);
            self.citizens[c].remember(tick, "Out of work. Looking for the next site, or anything going.");
        }
        // Site work out of town, the longest looking first.
        let posts = bld::region_posts(self.citizens.len(), today as u64).saturating_sub(self.builders.away.len() as u32);
        let mut long: Vec<(u32, CitizenId)> = self.builders.out_of_work.iter().filter(|(_, d)| today.saturating_sub(**d) >= bld::LOOK_DAYS).map(|(c, d)| (*d, *c)).collect();
        long.sort();
        let tick = self.clock.tick;
        for &(_, c) in long.iter().take(posts as usize) {
            self.builders.out_of_work.remove(&c);
            self.builders.away.insert(c, today + bld::AWAY_DAYS);
            let cz = &mut self.citizens[c];
            cz.income = Building::SITE_WAGE * Self::skill_of(cz.seed) * bld::AWAY_PAY;
            cz.remember(tick, "Nothing going in town. Took site work out of town: an hour's drive each way.");
            self.builders.today.went_to_work_away += 1;
        }
        // Out of work too long, with nothing in the region either.
        let gone: Vec<CitizenId> = self.builders.out_of_work.iter().filter(|(_, d)| today.saturating_sub(**d) >= bld::MOVE_AWAY_DAYS).map(|(c, _)| *c).collect();
        for c in gone {
            let Some(hid) = self.citizens.get(c).and_then(|c| c.household) else { continue };
            let earner = self.households.get(hid).is_some_and(|h| h.members.iter().any(|m| *m != c && self.citizens.get(*m).is_some_and(|x| x.work.is_some() || self.builders.away.contains_key(m))));
            if earner {
                continue;
            }
            self.citizens[c].remember(tick, "No building work here or anywhere near. Moving on to where the work is.");
            self.builders.today.moved_away += 1;
            self.emigrate_household(hid, crate::economy::LeaveReason::NoWork);
        }
    }

    /// A business shut for good today: a contractor going bust gives its
    /// jobs back to tender at their next order.
    pub(super) fn note_business_closed(&mut self, kind: BusinessKind) {
        if kind == BusinessKind::Contractor {
            self.builders.today.busts += 1;
        }
    }
}
