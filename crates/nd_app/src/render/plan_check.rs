//! [r28-plancheck] (PT31-25) The one check of the active project.
//!
//! Checking a project means implementing it on a copy of the city
//! (`nd_sim::Trial`): on Harvey's DC2 that is seconds of road laying. It
//! used to run in the frame on every plan change (every frame of an Edit
//! drag), again for the demolition question when nothing came down, and
//! again inside the implement. Now there is one check per (project, plan
//! version, roads version), and it runs off the frame:
//!
//! - The plan view keeps showing the last result until the new one is in.
//!   A changed plan is checked once it has rested `REST` seconds and no
//!   drag or brush stroke is going on: drag and paint frames only draw the
//!   cheap preview.
//! - The demolition question, the toolbar, the plan bar and the remote
//!   `plan` read the result; one that must know now waits for the check
//!   running for this very plan (or runs it), never starts a second.
//! - Implementing takes the trial's world, the city with the project
//!   already built, when it was made from the city as it is now (the
//!   screen's count of edits and batches is the same): nothing is built
//!   twice. Otherwise the city moved on (the clock ran) and implementing
//!   builds it once more on a copy.

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nd_sim::{PlanImpact, ProjectCheck, Trial, World};

use crate::sim_thread::SimCore;

/// How long a changed plan rests before it is checked.
pub const REST: Duration = Duration::from_millis(300);

/// Which plan a check is for: the project, the plan version and the roads.
type PlanKey = (u64, u64, u64);

fn plan_key(w: &World) -> Option<PlanKey> {
    w.project.as_ref().map(|p| (p.id, w.plan_version, w.roads.version))
}

/// A finished check.
struct Done {
    plan: PlanKey,
    /// The screen's change count of the city it was made from.
    changes: u64,
    trial: Trial,
    impact: PlanImpact,
}

/// A check running on its own thread.
struct Job {
    plan: PlanKey,
    changes: u64,
    started: Instant,
    handle: JoinHandle<Option<(Trial, PlanImpact)>>,
}

/// What the checks cost, for `frame_stats`, the remote status and probes.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlanCheckStats {
    /// Checks started off the frame, and run in the frame (someone had
    /// to know at once and none was running).
    pub background: u64,
    pub in_frame: u64,
    /// Implements that took the trial's city, and those that built afresh.
    pub swapped: u64,
    pub rebuilt: u64,
    /// Ms the frame waited for a running check, in total; ms of the last
    /// check (on its thread).
    pub waited_ms: f32,
    pub last_ms: f32,
}

/// The active project's check (in `ToolState::plan`).
#[derive(Default)]
pub struct PlanCheck {
    done: Option<Done>,
    job: Option<Job>,
    /// The plan last seen and when it changed (the rest before a check).
    seen: Option<(PlanKey, Instant)>,
    /// Bumped when a result comes in: the plan view redraws its marks.
    pub generation: u64,
    pub stats: PlanCheckStats,
}

impl PlanCheck {
    /// The latest check of the active project (perhaps of an older version
    /// of its plan, while the new one runs): what the plan view shows.
    pub fn shown(&self, w: &World) -> Option<&ProjectCheck> {
        let id = w.project.as_ref()?.id;
        self.done.as_ref().filter(|d| d.plan.0 == id).map(|d| &d.trial.check)
    }

    /// The check of the plan as it is now, if it is in.
    pub fn current(&self, w: &World) -> Option<(&ProjectCheck, &PlanImpact)> {
        let key = plan_key(w)?;
        self.done.as_ref().filter(|d| d.plan == key).map(|d| (&d.trial.check, &d.impact))
    }

    /// A check is running, or due once the plan rests.
    pub fn pending(&self, w: &World) -> bool {
        plan_key(w).is_some_and(|k| self.done.as_ref().is_none_or(|d| d.plan != k))
    }

    /// The check of the plan as it is now, waiting for the one running
    /// for it, or running it here when there is none.
    pub fn now(&mut self, core: &SimCore) -> Option<(&ProjectCheck, &PlanImpact)> {
        let key = plan_key(core)?;
        if self.done.as_ref().is_none_or(|d| d.plan != key) && self.job.as_ref().is_some_and(|j| j.plan == key) {
            self.collect(core, true);
        }
        if self.done.as_ref().is_none_or(|d| d.plan != key) {
            let t = Instant::now();
            let trial = core.active_trial()?;
            let impact = core.plan_impact(&trial.check);
            self.stats.in_frame += 1;
            self.stats.last_ms = t.elapsed().as_secs_f32() * 1000.0;
            self.land(Done { plan: key, changes: core.changes(), trial, impact }, core.changes());
        }
        self.current(core)
    }

    /// The trial to implement the active project with: the check of the
    /// plan as it is now, made from this very city (waiting for one
    /// running for it). None: implement afresh (`World::try_implement`).
    pub fn take_trial(&mut self, core: &SimCore) -> Option<Trial> {
        let key = plan_key(core)?;
        if self.job.as_ref().is_some_and(|j| j.plan == key && j.changes == core.changes()) {
            self.collect(core, true);
        }
        let d = self.done.as_ref()?;
        if d.plan != key || d.changes != core.changes() {
            return None;
        }
        let d = self.done.take()?;
        self.stats.swapped += 1;
        Some(d.trial)
    }

    /// Implement the active project: with its check's trial city when it
    /// was made from this very city, else afresh. Refused: the reason.
    pub fn implement_active(&mut self, core: &mut SimCore) -> Result<(), String> {
        let trial = self.take_trial(core);
        if trial.is_none() {
            self.stats.rebuilt += 1;
        }
        implement_with(core, trial)
    }

    /// Once a frame (`sync_plan_check`): take in a finished check, and start
    /// one when the plan has rested and none is running. `busy`: a drag or
    /// brush stroke is going on.
    pub fn update(&mut self, core: &SimCore, busy: bool) {
        self.collect(core, false);
        let Some(key) = plan_key(core) else {
            self.seen = None;
            if let Some(d) = self.done.take() {
                drop_off_thread(d.trial);
            }
            return;
        };
        let now = Instant::now();
        if self.seen.as_ref().is_none_or(|s| s.0 != key) {
            self.seen = Some((key, now));
        }
        let rested = self.seen.as_ref().is_some_and(|s| now - s.1 >= REST);
        let wanted = self.done.as_ref().is_none_or(|d| d.plan != key);
        if !wanted || busy || !rested || self.job.is_some() {
            return;
        }
        let base: Arc<World> = core.share();
        let spawned = std::thread::Builder::new().name("nd-plan-check".into()).stack_size(256 << 20).spawn(move || {
            let trial = base.active_trial()?;
            let impact = base.plan_impact(&trial.check);
            Some((trial, impact))
        });
        if let Ok(handle) = spawned {
            self.stats.background += 1;
            self.job = Some(Job { plan: key, changes: core.changes(), started: now, handle });
        }
    }

    /// Take in the running check when it is done (or, with `wait`, wait
    /// for it).
    fn collect(&mut self, core: &SimCore, wait: bool) {
        let Some(job) = self.job.take_if(|j| wait || j.handle.is_finished()) else { return };
        let t = Instant::now();
        let out = job.handle.join();
        if wait {
            self.stats.waited_ms += t.elapsed().as_secs_f32() * 1000.0;
        }
        self.stats.last_ms = job.started.elapsed().as_secs_f32() * 1000.0;
        if let Ok(Some((trial, impact))) = out {
            self.land(Done { plan: job.plan, changes: job.changes, trial, impact }, core.changes());
        }
    }

    /// Keep `d` as the newest result. Its city goes (off the frame) when
    /// the screen's city has moved on since: it can no longer be swapped in.
    fn land(&mut self, mut d: Done, changes_now: u64) {
        if d.changes != changes_now {
            if let Some(w) = d.trial.forget_world() {
                drop_off_thread(w);
            }
        }
        if let Some(old) = self.done.replace(d) {
            drop_off_thread(old.trial);
        }
        self.generation += 1;
    }
}

/// Free a big value (a trial's city) on a thread of its own: freeing a
/// city takes tens of ms.
fn drop_off_thread<T: Send + 'static>(v: T) {
    if let Err(e) = std::thread::Builder::new().name("nd-plan-drop".into()).spawn(move || drop(v)) {
        bevy::log::warn!("[plan-check] freeing on the frame: {e}");
    }
}

/// Implement the active project with `trial` (from `PlanCheck::take_trial`)
/// or, without one, afresh: refused, the reason (also in
/// `implement_refused`).
pub fn implement_with(w: &mut World, trial: Option<Trial>) -> Result<(), String> {
    let Some(trial) = trial else { return w.try_implement() };
    if let Some(new) = w.accept_trial(trial)? {
        drop_off_thread(std::mem::replace(w, *new));
    }
    Ok(())
}

/// Implement project `id` as the tools do: the active one through its
/// check's trial (`PlanCheck::take_trial`), a parked one afresh. The
/// warnings (or the refusal), None for an unknown id.
pub fn implement_project(core: &mut SimCore, plan: &mut PlanCheck, id: u64) -> Option<Vec<String>> {
    if core.project.as_ref().is_some_and(|p| p.id == id) {
        return Some(match plan.implement_active(core) {
            Ok(()) => core.plan_warnings.clone(),
            Err(why) => vec![why],
        });
    }
    core.implement_project(id)
}

/// [r28-plancheck] Keep the active project's check going (holo owns it):
/// see the module notes.
pub fn sync_plan_check(sim: bevy::prelude::Res<crate::sim::Sim>, mut tools: bevy::prelude::ResMut<crate::tools::ToolState>) {
    let _t = crate::frame_stats::span("sync_plan_check");
    let busy = tools.drag.is_some() || tools.joint_drag.is_some() || tools.stroke.is_some();
    tools.plan.update(&sim.world, busy);
}
