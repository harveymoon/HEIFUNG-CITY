//! [tools] Implementing, and what would refuse it: the structures a
//! project's roads take and the columns its raised roads need room for,
//! found on a trial rebuild.

use super::*;

/// [r28-plancheck] The city a check was made on: the project, the plan's
/// version, the clock and the change counts of the roads, lots and
/// buildings. A check (and its trial world) answers for a city with the
/// same key; the game also holds it to its own count of edits, which sees
/// every change (`Trial`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CheckKey {
    pub project: u64,
    pub plan_version: u64,
    pub tick: u64,
    pub roads: u64,
    pub lots: u64,
    pub buildings: u64,
}

/// [r28-plancheck] A project implemented on an exact copy of the city: what
/// implementing it does (`check`), and the copy as it stands after, ready
/// to become the city (`World::accept_trial`). The one trial there is: the
/// plan view, the plan bar's list, the remote `plan` and implementing all
/// read it, so a plan shown clear always implements, and implementing the
/// plan checked costs nothing more.
pub struct Trial {
    pub key: CheckKey,
    pub check: ProjectCheck,
    /// Why implementing refuses (the check's refusal first), if it does.
    pub refusal: Option<String>,
    /// [r42-bridges] The player's works, paid for by the city (`try_implement`);
    /// else the game's own or a script's (`implement`).
    paid: bool,
    /// The city after implementing; None when the project changes no road
    /// (zoning only: implementing in place is cheap and needs no copy).
    world: Option<Box<World>>,
}

impl Trial {
    /// Whether it carries the city after implementing.
    pub fn has_world(&self) -> bool {
        self.world.is_some()
    }

    /// Drop the city it carries (on the caller's thread), keeping the check.
    pub fn forget_world(&mut self) -> Option<Box<World>> {
        self.world.take()
    }
}

impl World {
    /// Apply the project to the master plan and rebuild roads, zones, lots and
    /// lanes. Buildings whose lot survives are kept; the rest are demolished.
    ///
    /// Refused (the project stays pending, the reason in
    /// `implement_refused`) while the project's roads would take one of
    /// the city's own structures: see `try_implement`.
    ///
    /// [r42-bridges] For the game's own works (a dock's stub, the highway, a
    /// generated city, whose price is elsewhere) and for scripts: nothing is
    /// charged, and a way over water stands on girders unless a bridge was
    /// picked for it. What the player plans goes through `try_implement`.
    pub fn implement(&mut self) {
        let _ = self.implement_own();
    }

    /// `implement`, saying why when it refuses.
    pub(in crate::world) fn implement_own(&mut self) -> Result<(), String> {
        self.implement_trial_of(false)
    }

    /// Implement the player's project: its road works (`ProjectCheck::cost`)
    /// and what it buys out (`pay_buy_outs`) paid for out of the treasury,
    /// its bridges picked, saying why when it refuses. Road works may buy
    /// out and pull down what grew, but never a depot, station, plant, service
    /// building, dock, metro station or cargo hub the player placed: a
    /// project that would take one (its roads run over the lot, or leave it
    /// with no street to stand on) is refused until the road is moved or
    /// the structure bulldozed. The tools outline those structures in red
    /// while the road is planned (`project_blockers`).
    ///
    /// [r28-plancheck] Implemented once, on a copy (`active_trial`), which
    /// then becomes the city: the trial is the implement.
    pub fn try_implement(&mut self) -> Result<(), String> {
        self.implement_trial_of(true)
    }

    fn implement_trial_of(&mut self, paid: bool) -> Result<(), String> {
        match self.active_trial_paid(paid) {
            Some(trial) => {
                if let Some(world) = self.accept_trial(trial)? {
                    crate::par::drop_aside(std::mem::replace(self, *world));
                }
                Ok(())
            }
            None => self.implement_now(false, None),
        }
    }

    /// [r28-plancheck] The key of the active project's check (None: no
    /// project).
    pub fn check_key(&self) -> Option<CheckKey> {
        let p = self.project.as_ref()?;
        Some(CheckKey { project: p.id, plan_version: self.plan_version, tick: self.clock.tick, roads: self.roads.version(), lots: self.lots.version(), buildings: self.buildings.version() })
    }

    /// [r28-plancheck] The active project implemented on a copy of the city
    /// (`Trial`). None when there is no project.
    pub fn active_trial(&self) -> Option<Trial> {
        self.active_trial_paid(true)
    }

    fn active_trial_paid(&self, paid: bool) -> Option<Trial> {
        let key = self.check_key()?;
        let project = self.project.as_ref()?;
        Some(self.trial_of(project, key, paid))
    }

    /// [r28-plancheck] Make `trial` (of this very city: the caller vouches
    /// for it, the key is checked) the outcome of implementing. Refused: the
    /// reason, also in `implement_refused`, and the project stays pending.
    /// Else the city to put in this one's place (`Some`: the copy the
    /// project was implemented on), or None when the project changes no
    /// road and was implemented here in place.
    pub fn accept_trial(&mut self, mut trial: Trial) -> Result<Option<Box<World>>, String> {
        if self.check_key() != Some(trial.key) {
            // Not this city's: implement afresh (a fresh trial has its key).
            let paid = trial.paid;
            drop(trial);
            return match self.active_trial_paid(paid) {
                Some(t) => self.accept_trial(t),
                None => self.implement_now(false, None).map(|_| None),
            };
        }
        if let Some(why) = trial.refusal.take() {
            // A plan the build itself refused (a point off the map) leaves
            // the warnings the build made, as implementing here did.
            if let Some(w) = trial.world.as_ref().filter(|_| trial.check.refusal.is_none()) {
                self.plan_warnings = w.plan_warnings.clone();
            }
            self.implement_refused = Some(why.clone());
            crate::par::drop_aside(trial);
            return Err(why);
        }
        // [r42-hkbugs] (B11) What the check lists is what is paid.
        let owed = if trial.paid { self.buy_outs_owed(&trial.check.lost) } else { Vec::new() };
        match trial.world.take() {
            Some(mut world) => {
                world.settle_works(&trial);
                world.pay_buy_outs(owed);
                Ok(Some(world))
            }
            None => {
                self.implement_now(false, None)?;
                self.settle_works(&trial);
                self.pay_buy_outs(owed);
                Ok(None)
            }
        }
    }

    /// [r42-bridges] The works of `trial` are built in this city: pay for
    /// them, and say what they did to its bridges.
    fn settle_works(&mut self, trial: &Trial) {
        if trial.paid {
            self.pay_road_works(&trial.check.cost);
        }
        self.plan_warnings.extend(trial.check.notes.iter().map(|n| format!("{n}.")));
    }

    /// [r28-plancheck] `project` implemented on an exact copy of the city
    /// (as the active project: a parked one is checked the same way), when
    /// it changes roads that something could be lost to; else checked
    /// without a copy (zoning alone is worked out from the plan).
    fn trial_of(&self, project: &Project, key: CheckKey, paid: bool) -> Trial {
        let pv = preview(&self.master, project);
        if project.is_empty() || !self.needs_trial(&pv) {
            let check = self.check_with(project, &pv, None, paid);
            return Trial { key, refusal: check.refusal.clone(), check, paid, world: None };
        }
        // [r38-edit] What it builds is worked out beside the copy.
        let (works, copy) = crate::prof!("check.copy", crate::par::beside(|| self.works_of(project, true), || self.exact_copy()));
        let mut world = Box::new(copy);
        if world.project.as_ref().map(|p| p.id) != Some(project.id) {
            world.project = Some(project.clone());
        }
        let built = world.implement_now(false, Some(works));
        let check = crate::prof!("check.with", self.check_with(project, &pv, Some(&world), paid));
        let refusal = check.refusal.clone().or(built.err());
        Trial { key, check, refusal, paid, world: Some(world) }
    }

    /// [r28-plancheck] Whether checking takes a trial: the project changes
    /// roads, and there are buildings they could take or columns to place.
    fn needs_trial(&self, pv: &PlanPreview) -> bool {
        let roads_change = !pv.planned_roads.is_empty() || !pv.removed_roads.is_empty() || !pv.planned_rings.is_empty() || !pv.removed_rings.is_empty();
        let raised_new = pv.planned_levels.iter().any(|l| crate::pillars::is_raised(l));
        roads_change && (!self.buildings.is_empty() || raised_new || !self.pillars.is_empty())
    }

    /// [r19-midnight] `implement` without the project check (no copy, no
    /// trial): for works that check the outcome themselves and undo it
    /// (`cut_alley`).
    pub(in crate::world) fn implement_unchecked(&mut self) {
        let _ = self.implement_now(false, None);
    }

    /// [r19-midnight] `implement_unchecked` only as far as the lots and
    /// buildings (`rebuild_from_master_with(true)`): what a trial asks of
    /// the works, on a world that is put back after (`cut_alley`).
    pub(in crate::world) fn implement_trial(&mut self) {
        let _ = self.implement_now(true, None);
    }

    /// Implement the active project here, unchecked (a plan with a point off
    /// the map is still refused). `trial`: only as far as the lots and
    /// buildings. `works`: its works on this very city, when they are
    /// worked out already.
    fn implement_now(&mut self, trial: bool, works: Option<Result<works::Works, String>>) -> Result<(), String> {
        let Some(project) = self.project.take() else {
            self.implement_refused = None;
            return Ok(());
        };
        self.implement_refused = None;
        self.plan_warnings = crate::prof!("impl.conflicts", self.conflict_warnings(&project));
        if project.is_empty() {
            self.plan_changed();
            return Ok(());
        }
        let works = match works.unwrap_or_else(|| self.works_of(&project, !trial)) {
            Ok(w) => w,
            Err(why) => {
                self.project = Some(project);
                self.implement_refused = Some(why.clone());
                return Err(why);
            }
        };
        self.master = works.master;
        self.legacy_ways = works.legacy;
        // [r5-fixes] Pockets of streets with no way out the works make.
        let traps_before = crate::prof!("impl.traps", self.roads.traps());
        let laid_again = self.rebuild_from_master_laid(trial, Some(works.laid));
        // [r25-site2] Roads the build had to leave out say so.
        self.plan_warnings.extend(self.roads.faults.iter().map(|f| format!("Warning: {f}.")));
        if trial {
            return Ok(());
        }
        // [fix/roads-tools] Roads meeting at a junction share one point
        // there: as worked out, unless the rebuild laid the roads a second
        // time (a path cut back with its park, `settle_path_links`).
        match works.mends {
            Some(mends) if !laid_again && !crate::roads::full_rebuild() => self.put_mends(mends),
            _ => crate::prof!("impl.mend_junctions", self.mend_junctions()),
        };
        crate::prof!("impl.industry", self.apply_industry_strokes(&project));
        self.let_picks_go(&project);
        let made = crate::prof!("impl.traps", new_traps(&traps_before, &self.roads.traps()));
        self.plan_warnings.extend(made.iter().map(|t| format!("Warning: {}.", crate::roads::trap_warning(t))));
        Ok(())
    }

    /// [r5-fixes] The Road tool's warning while a street is drawn: the
    /// pockets of streets with no way out (one-way streets leading into
    /// streets nothing leads out of) that laying it would make, in words.
    /// Traffic is never routed into such a pocket (`LaneNetwork::trap`),
    /// so whatever stands there gets no deliveries, visits or services.
    /// [r30-roads] The road's use is laid with it (a one-way street set to
    /// Mixed never becomes a slip road).
    /// It is judged on the road as the build lays it (`lay_preview`).
    pub fn road_trap_warnings(&self, points: &[Vec2], levels: &[f32], spec: crate::roads::WaySpec) -> Vec<String> {
        let laid = self.lay_preview(None, points, levels, spec);
        self.traps_made_in(&laid.roads, spec).iter().map(crate::roads::trap_warning).collect()
    }

    /// [r5-fixes] The pockets a street of `spec` laid into `roads` (the
    /// city's network with it, `lay_preview`) makes that the city has not.
    pub fn traps_made_in(&self, roads: &crate::roads::RoadNetwork, spec: crate::roads::WaySpec) -> Vec<crate::roads::Trap> {
        if spec.kind != RoadKind::Street || spec.lanes() == 0 {
            return Vec::new();
        }
        new_traps(&self.roads.traps(), &roads.traps())
    }

    /// The city's own structures (`is_civic_structure`) that the active
    /// project's roads run over: what the road tools outline in red. A
    /// quick test of the planned roads' asphalt against the structures'
    /// lots, cheap enough to run whenever the plan changes.
    pub fn project_blockers(&self) -> Vec<BuildingId> {
        match &self.project {
            Some(p) => self.road_blockers(p),
            None => Vec::new(),
        }
    }

    /// [tools] `project_check` of the active project (none: all clear).
    pub fn active_project_check(&self) -> ProjectCheck {
        let Some(mut trial) = self.active_trial() else { return Default::default() };
        // (Its city is not wanted.)
        if let Some(w) = trial.world.take() {
            crate::par::drop_aside(w);
        }
        trial.check
    }

    /// Whether a stretch with no room for a column lies on or under one of
    /// `roads` (within a wide deck's width of it).
    pub(in crate::world) fn gap_touches(g: &crate::pillars::Gap, roads: &[&[Vec2]]) -> bool {
        const NEAR: f32 = 16.0;
        roads.iter().any(|pts| {
            if pts.len() == 1 {
                return crate::geom::segment_distance_between(g.a, g.b, pts[0], pts[0]) < NEAR;
            }
            pts.windows(2).any(|w| crate::geom::segment_distance_between(g.a, g.b, w[0], w[1]) < NEAR)
        })
    }

    /// Everything that would refuse `project`, as implementing checks it:
    /// the structures its roads would take, and [tools] the stretches of
    /// its raised roads (or of a viaduct a road it lays runs under) with no
    /// room for a column. The raised roads are planned as the Road tool
    /// previews them, then [r28-plancheck] the project is implemented on a
    /// copy of the world (`Trial`), so the plan view, the hologram and the
    /// refusal all say the same thing. A parked project is checked as if it
    /// were active.
    pub fn project_check(&self, project: &Project) -> ProjectCheck {
        let key = self.check_key().unwrap_or(CheckKey { project: project.id, plan_version: self.plan_version, tick: self.clock.tick, roads: 0, lots: 0, buildings: 0 });
        self.trial_of(project, key, true).check
    }

    /// The check of `project` (previewed as `pv`) against `trial`, the city
    /// after implementing it (None: no roads change, nothing to try).
    /// `paid`: the player's works (`try_implement`).
    fn check_with(&self, project: &Project, pv: &PlanPreview, trial: Option<&World>, paid: bool) -> ProjectCheck {
        let mut out = ProjectCheck { blocks: self.road_blocks(pv), ..Default::default() };
        let roads_change = !pv.planned_roads.is_empty() || !pv.removed_roads.is_empty() || !pv.planned_rings.is_empty() || !pv.removed_rings.is_empty();
        out.roads = pv.planned_roads.len();
        let raised_new = pv.planned_levels.iter().any(|l| crate::pillars::is_raised(l));
        let replaced: Vec<Vec<Vec2>> = pv.removed_roads.iter().map(|(_, pts, ..)| pts.clone()).collect();
        if roads_change && raised_new {
            for ((gid, pts, f, b, k), levels) in pv.planned_roads.iter().zip(&pv.planned_levels) {
                let spec = crate::roads::WaySpec::new(*k, *f, *b, project.car_only(&self.master, *gid));
                out.pillar_gaps.extend(self.road_pillar_plan_replacing(pts, levels, spec, &replaced).gaps);
            }
        }
        // [fix/roads-tools] Any building: the trial also says which grown
        // buildings the works would take, for the red outlines.
        let check_pillars = raised_new || !self.pillars.is_empty();
        if let Some(trial) = trial {
            for (id, b) in self.buildings.iter() {
                if Self::is_civic_structure(b) && !trial.buildings.contains_key(id) && !out.blocks.iter().any(|k| k.building == id) {
                    out.blocks.push(self.lost_block(id, pv));
                } else if !Self::is_civic_structure(b) && !trial.buildings.get(id).is_some_and(|t| t.demolition.is_none()) && b.demolition.is_none() {
                    out.lost.push(id);
                }
            }
            if check_pillars {
                // Only gaps the project's own roads touch refuse it: a
                // viaduct already built over buildings that grew under it
                // later is the city's, and must not block every road drawn
                // anywhere else (Harvey's day-9 save: no road could be
                // implemented at all).
                let changed: Vec<&[Vec2]> = pv.planned_roads.iter().map(|(_, pts, ..)| &pts[..]).chain(replaced.iter().map(|p| &p[..])).collect();
                for g in trial.pillar_gaps.iter().filter(|g| Self::gap_touches(g, &changed)) {
                    if !out.pillar_gaps.iter().any(|o| o.a.distance(g.a) < 3.0 && o.b.distance(g.b) < 3.0) {
                        out.pillar_gaps.push(*g);
                    }
                }
            }
        }
        // [r25-keep] (PT30-13) What the zoning alone does: a repaint pulls
        // nothing down (the buildings stay, non-conforming); an erased
        // zone clears what stood on it. With roads in the project the
        // trial above has already found everything that goes.
        if !project.is_empty() {
            let (unzoned, rezoned) = self.zoning_effects(&project.apply_to(&self.master));
            for b in unzoned {
                if roads_change {
                    if out.lost.contains(&b) {
                        out.unzoned.push(b);
                    }
                } else {
                    out.lost.push(b);
                    out.unzoned.push(b);
                }
            }
            out.rezoned = rezoned.into_iter().filter(|(b, _)| !out.lost.contains(b)).collect();
        }
        // [r25-roadfix] (A5) Losses far from every road the project changes.
        if roads_change {
            let changed: Vec<&[Vec2]> = pv.planned_roads.iter().map(|(_, pts, ..)| &pts[..]).chain(replaced.iter().map(|p| &p[..])).filter(|p| !p.is_empty()).collect();
            for &b in out.lost.iter().filter(|b| !out.unzoned.contains(b)) {
                let Some(at) = self.buildings.get(b).and_then(|x| self.lots.get(x.lot)).map(|l| l.center) else { continue };
                let d = changed.iter().map(|p| if p.len() == 1 { p[0].distance(at) } else { crate::geom::distance_to_polyline(at, p) }).fold(f32::INFINITY, f32::min);
                if d.is_finite() && d >= super::FAR_LOSS {
                    out.far_lost.push((b, d));
                }
            }
        }
        out.blocks.sort_by_key(|k| k.building);
        out.blockers = out.blocks.iter().map(|k| k.building).collect();
        // An end left in the air is the plainer problem: say it first.
        out.pillar_gaps.sort_by_key(|g| !g.end);
        out.pillar_refusal = out.pillar_gaps.first().map(|g| format!("Not implemented: {}.", g.reason()));
        // [dams] (H1) No road on a dam: dams carry footpaths only.
        out.dam_refusal = pv.planned_roads.iter().enumerate().find_map(|(i, (_, pts, f, b, k))| {
            let levels = pv.planned_levels.get(i).map_or(&[][..], |l| &l[..]);
            self.road_over_dam(pts, levels, *k, crate::roads::WaySpec::new(*k, *f, *b, None).widths().carriageway)
        });
        // [r1-roads] (K12, K13) A road changed in the Edit tool (raised,
        // lowered) is held to the Road tool's rules: where it crosses a way
        // at a height that is neither a junction nor clear of it, it is
        // refused with the reason, not built through the other.
        out.crossing_refusal = pv.planned_roads.iter().enumerate().find_map(|(i, (gid, pts, f, b, k))| {
            let levels = pv.planned_levels.get(i).map_or(&[][..], |l| &l[..]);
            self.crossing_refusal(pts, levels, crate::roads::WaySpec::new(*k, *f, *b, project.car_only(&self.master, *gid)), &replaced).map(|why| format!("Not implemented: {} ({}).", why, self.planned_road_label(pts)))
        });
        // [r42-bridges] The water, the bridges and the price.
        if paid && roads_change {
            self.check_water_and_cost(project, pv, trial, &mut out);
        }
        // [r42-hkbugs] (B11) What it buys out, and whether the city can pay
        // for that and the road works together.
        if paid {
            out.cost_refusal = self.works_unpayable(&out);
        }
        out.refusal = Self::blocks_refusal(&out.blocks)
            .or_else(|| out.dam_refusal.clone())
            .or_else(|| out.water_refusal.as_ref().map(|w| w.0.clone()))
            .or_else(|| out.crossing_refusal.clone())
            .or_else(|| out.pillar_refusal.clone())
            .or_else(|| out.cost_refusal.clone());
        out
    }

    /// [r42-bridges] What the player's works cost, and why the water
    /// refuses them: judged on the roads as they would be built.
    fn check_water_and_cost(&self, project: &Project, pv: &PlanPreview, trial: Option<&World>, out: &mut ProjectCheck) {
        let laid;
        let (roads, spans) = match trial {
            Some(t) => (&*t.roads, &t.bridges.spans),
            None => {
                let (mut roads, _) = self.lay_roads(&project.apply_to(&self.master));
                Self::mark_bridges_on(&self.landscape, &mut roads);
                let spans = crate::bridges::spans_of(&self.landscape, &roads, |b| self.kind_of_span(b), |_| true, |n| self.planned_deck(&roads, n), &roads.grade_crossings());
                laid = (roads, spans);
                (&laid.0, &laid.1)
            }
        };
        let planned: std::collections::BTreeSet<u64> = pv.planned_roads.iter().map(|r| r.0 .0).chain(pv.planned_rings.iter().map(|r| r.0 .0)).collect();
        let ours = |w: Option<u64>| w.is_some_and(|w| planned.contains(&w));
        let of = |way: u64| spans.iter().filter(move |s| s.way == Some(way)).collect::<Vec<_>>();
        out.crossings = pv.planned_roads.iter().map(|(gid, ..)| (*gid, self.to_bridge(&of(gid.0)))).filter(|c| !c.1.is_empty()).collect();
        out.water_refusal = self
            .tunnel_refusal(roads, ours)
            .or_else(|| self.water_end_refusal(roads, (0..roads.nodes.len()).map(|k| NodeId(k as u32))))
            .or_else(|| out.crossings.iter().find_map(|(gid, c)| Self::bridge_refusal(c, self.way_bridge(*gid))))
            .or_else(|| self.spoiled_bridge(spans, |w| ours(w) || w.is_some_and(|w| pv.removed_roads.iter().any(|r| r.0 .0 == w))))
            .map(|(why, at)| (format!("Not implemented: {why}."), at));
        out.notes = self.bridge_notes(spans);
        // What it takes the place of is built already.
        let ring = |r: &crate::roads::Ring| {
            let line = r.polyline(&[]).0;
            let levels = vec![r.level; line.len()];
            (line, levels, crate::roads::WaySpec::ring(r.lanes))
        };
        let old: Vec<crate::world::water::bridges::WayLine> = pv
            .removed_roads
            .iter()
            .map(|(gid, pts, f, b, k)| (pts.clone(), self.master.gestures.get(gid).map(|g| g.road_levels()).unwrap_or_default(), crate::roads::WaySpec::new(*k, *f, *b, self.master.car_only(*gid))))
            .chain(pv.removed_rings.iter().map(|(_, r)| ring(r)))
            .collect();
        for ((gid, pts, f, b, k), levels) in pv.planned_roads.iter().zip(&pv.planned_levels) {
            let line = (pts.clone(), levels.clone(), crate::roads::WaySpec::new(*k, *f, *b, project.car_only(&self.master, *gid)));
            out.cost.add(self.road_works_cost(&line, &of(gid.0), &old));
        }
        for (gid, r) in pv.planned_rings.iter().filter_map(|(id, e)| Some((id, e.ring?))) {
            out.cost.add(self.road_works_cost(&ring(&r), &of(gid.0), &old));
        }
    }

    /// Why the treasury cannot pay for a project's road works and buy-outs,
    /// in words (None: it can). One sum: each alone may fit and both not.
    fn works_unpayable(&self, check: &ProjectCheck) -> Option<String> {
        let (works, buy_outs) = (f64::from(check.cost.total()), self.buy_outs_cost(&check.lost));
        let treasury = f64::from(self.economy.treasury);
        let total = works + buy_outs;
        if total < 1.0 || total <= treasury {
            return None;
        }
        let n = check.lost.len();
        let taken = format!("buying out {n} building{} costs {}", if n == 1 { "" } else { "s" }, crate::fmt::dollars(buy_outs));
        let what = match (works >= 1.0, buy_outs >= 1.0) {
            (true, true) => format!("the road works cost {}, {taken}, together {},", check.cost.line(), crate::fmt::dollars(total)),
            (false, true) => taken,
            _ => format!("the road works cost {}", check.cost.line()),
        };
        Some(format!("Not implemented: {what} and the treasury has {}.", crate::fmt::dollars(treasury)))
    }

    /// The refusal for structures a project would take, naming the first
    /// with the road that takes it.
    pub(super) fn blocks_refusal(blocks: &[Blocker]) -> Option<String> {
        let first = blocks.first()?;
        let more = match blocks.len() {
            1 => String::new(),
            2 => " (and 1 more structure)".to_string(),
            n => format!(" (and {} more structures)", n - 1),
        };
        let hint = if first.runs_over { "Move the road clear of it (outlined in red) or bulldoze it first." } else { "Leave it a street to front, or bulldoze it first (outlined in red)." };
        Some(format!("Not implemented: {}{more}. {hint}", first.reason()))
    }

    /// [tools] A planned road in words for a refusal: "the new road off
    /// Pylon Drive (from (x, y))" when it joins a named street, else where
    /// it starts.
    pub(super) fn planned_road_label(&self, pts: &[Vec2]) -> String {
        let start = pts.first().copied().unwrap_or_default();
        let joins = |p: Vec2| {
            self.roads
                .nearest_where(p, |s| !s.is_rail())
                .filter(|(sid, _, q)| q.distance(p) < self.roads.segment(*sid).half_width() + 2.0)
                .and_then(|(sid, _, _)| self.streets.of(sid))
                .map(|st| st.name.clone())
        };
        match pts.iter().copied().find_map(joins) {
            Some(name) => format!("the new road off {name} (from ({:.0}, {:.0}))", start.x, start.y),
            None => format!("the new road from ({:.0}, {:.0})", start.x, start.y),
        }
    }

    /// [tools] A road the project takes out, in words: "taking out Pylon
    /// Drive" (the street it is today), else where it starts.
    pub(super) fn removed_road_label(&self, pts: &[Vec2]) -> String {
        let start = pts.first().copied().unwrap_or_default();
        let mid = match pts {
            [a, b, ..] => a.lerp(*b, 0.5),
            _ => start,
        };
        let name = self.roads.nearest_where(mid, |s| !s.is_rail()).filter(|(_, _, q)| q.distance(mid) < 3.0).and_then(|(sid, _, _)| self.streets.of(sid)).map(|st| st.name.clone());
        match name {
            Some(name) => format!("taking out {name}"),
            None => format!("taking out the road from ({:.0}, {:.0})", start.x, start.y),
        }
    }

    /// A structure the trial rebuild loses: the planned (or removed) road
    /// nearest it.
    pub(super) fn lost_block(&self, id: BuildingId, pv: &PlanPreview) -> Blocker {
        let b = &self.buildings[id];
        let at = self.lots.get(b.lot).map_or(Vec2::ZERO, |l| l.center);
        let nearest = pv
            .planned_roads
            .iter()
            .map(|r| (r, true))
            .chain(pv.removed_roads.iter().map(|r| (r, false)))
            .map(|((gid, pts, ..), new)| (gid, pts, new, closest_on(at, pts)))
            .min_by(|x, y| x.3.distance(at).total_cmp(&y.3.distance(at)));
        let (road, road_label, q) = match nearest {
            Some((gid, pts, true, q)) => (Some(*gid), self.planned_road_label(pts), q),
            Some((gid, pts, false, q)) => (Some(*gid), self.removed_road_label(pts), q),
            None => (None, "the project".to_string(), at),
        };
        Blocker { building: id, name: b.name.clone(), at, road, road_label, a: q, b: q, runs_over: false }
    }

    /// The city's own structures whose lots the asphalt of one road would
    /// cover (`pts` drawn at `levels`, as the road tool and the preview
    /// give them): what the road tools outline in red, and what refuses
    /// implementing. Points on a road already built are skipped (a junction
    /// onto the street in front is no trespass), and so are bored tunnels,
    /// which leave the ground alone.
    /// [r30-roads] `spec`: the road's kind, lanes and use.
    pub fn structures_in_way(&self, pts: &[Vec2], levels: &[f32], spec: crate::roads::WaySpec) -> Vec<BuildingId> {
        self.structures_in_way_at(pts, levels, spec).into_iter().map(|(id, ..)| id).collect()
    }

    /// `structures_in_way`, each with the stretch of the road over it
    /// (the first and last points found on its ground).
    pub fn structures_in_way_at(&self, pts: &[Vec2], levels: &[f32], spec: crate::roads::WaySpec) -> Vec<(BuildingId, Vec2, Vec2)> {
        let civic: Vec<(BuildingId, &Lot)> = self
            .buildings
            .iter()
            .filter(|(_, b)| Self::is_civic_structure(b))
            .filter_map(|(id, b)| self.lots.get(b.lot).filter(|l| l.building == Some(id) && l.polygon.len() >= 3).map(|l| (id, l)))
            .collect();
        let mut out: Vec<(BuildingId, Vec2, Vec2)> = Vec::new();
        if civic.is_empty() {
            return out;
        }
        let hw = spec.widths().carriageway;
        for (i, w) in pts.windows(2).enumerate() {
            let (la, lb) = (levels.get(i).copied().unwrap_or(0.0), levels.get(i + 1).copied().unwrap_or(0.0));
            let n = (w[0].distance(w[1]).ceil() as usize).max(1);
            for k in 0..=n {
                let f = k as f32 / n as f32;
                if la + (lb - la) * f <= crate::roads::TUNNEL_LEVEL {
                    continue;
                }
                let p = w[0].lerp(w[1], f);
                if self.roads.nearest_where(p, |s| !s.is_rail()).is_some_and(|(sid, _, q)| q.distance(p) < self.roads.segment(sid).half_width()) {
                    continue;
                }
                for (id, l) in &civic {
                    if l.center.distance(p) > hw + l.polygon.iter().map(|c| c.distance(l.center)).fold(0.0, f32::max) {
                        continue;
                    }
                    if point_in_polygon(p, &l.polygon) || crate::geom::distance_to_outline(p, &l.polygon) < hw - 0.5 {
                        // [tools] A deck spanning over it passes over if
                        // it is low enough to fit under (a building of
                        // storeys: a plant, a station or a dock is taller
                        // than its floors say, and is never built over).
                        let storeys = |b: &Building| b.service.is_some() || b.depot || b.metro || b.business().is_some_and(|z| z.kind == BusinessKind::CargoHub);
                        if la.min(lb) >= crate::pillars::SPAN_LEVEL && self.buildings.get(*id).is_some_and(|b| storeys(b) && b.floors <= crate::pillars::floors_under(la.min(lb))) {
                            continue;
                        }
                        match out.iter_mut().find(|(o, ..)| o == id) {
                            Some(hit) => hit.2 = p,
                            None => out.push((*id, p, p)),
                        }
                    }
                }
            }
        }
        out
    }

    /// Civic structures `project`'s new or changed roads (or roundabouts)
    /// would run over (`structures_in_way` for each).
    pub(super) fn road_blockers(&self, project: &Project) -> Vec<BuildingId> {
        let mut out: Vec<BuildingId> = self.road_blocks(&preview(&self.master, project)).into_iter().map(|k| k.building).collect();
        out.sort();
        out
    }

    /// [r30-roads] The use set on planned road `gid`: its newest version in
    /// the open or a parked project, else the master plan's.
    fn planned_car_only(&self, gid: GestureId) -> Option<bool> {
        let road = |g: &Gesture| match g {
            Gesture::Road { car_only, .. } => Some(*car_only),
            _ => None,
        };
        self.project
            .iter()
            .chain(self.parked_projects.iter())
            .find_map(|p| p.steps.iter().rev().find_map(|s| s.get(&gid).and_then(|g| g.as_ref()).and_then(road)))
            .unwrap_or_else(|| self.master.car_only(gid))
    }

    /// `road_blockers`, each with the road that takes it and where.
    pub(super) fn road_blocks(&self, pv: &PlanPreview) -> Vec<Blocker> {
        let mut out: Vec<Blocker> = Vec::new();
        let at = |id: BuildingId| self.buildings.get(id).and_then(|b| self.lots.get(b.lot)).map_or(Vec2::ZERO, |l| l.center);
        let name = |id: BuildingId| self.buildings.get(id).map(|b| b.name.clone()).unwrap_or_default();
        for ((gid, pts, fwd, bwd, kind), levels) in pv.planned_roads.iter().zip(&pv.planned_levels) {
            let spec = crate::roads::WaySpec::new(*kind, *fwd, *bwd, self.planned_car_only(*gid));
            for (id, a, b) in self.structures_in_way_at(pts, levels, spec) {
                if !out.iter().any(|k| k.building == id) {
                    out.push(Blocker { building: id, name: name(id), at: at(id), road: Some(*gid), road_label: self.planned_road_label(pts), a, b, runs_over: true });
                }
            }
        }
        let civic = |b: &BuildingId| self.buildings.get(*b).is_some_and(Self::is_civic_structure);
        for (gid, effect) in &pv.planned_rings {
            if let Some(ring) = effect.ring {
                for lot in self.roundabout_takes(ring) {
                    if let Some(id) = self.lots[lot].building.filter(|b| civic(b) && !out.iter().any(|k| k.building == *b)) {
                        let label = format!("the new roundabout at ({:.0}, {:.0})", ring.center.x, ring.center.y);
                        let q = closest_on(ring.center, &self.lots[lot].polygon);
                        out.push(Blocker { building: id, name: name(id), at: at(id), road: Some(*gid), road_label: label, a: q, b: q, runs_over: true });
                    }
                }
            }
        }
        out
    }
}

/// [r5-fixes] The pockets in `after` that were not there in `before` (a
/// pocket's middle is the same however its streets are cut up).
fn new_traps(before: &[crate::roads::Trap], after: &[crate::roads::Trap]) -> Vec<crate::roads::Trap> {
    let old: Vec<Vec2> = before.iter().map(|t| t.at).collect();
    after.iter().filter(|t| !old.iter().any(|o| o.distance(t.at) < 1.0)).cloned().collect()
}
