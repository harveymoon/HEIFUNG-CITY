//! [r38-edit] (refactor Step 6.3) What implementing a project builds,
//! worked out before anything in the city changes: the plan after it, its
//! roads laid once, and the control points the joints put in (curves before
//! the laying, junctions after it). It only reads the city, so a trial
//! works it out beside its copy of the world (`trial_of`), and the rebuild
//! lays nothing again.

use super::*;
use std::collections::BTreeSet;

/// See the module notes.
pub(in crate::world) struct Works {
    /// The plan with the project in it, curves mended through the junctions
    /// they run through (`mend_curves`).
    pub master: Plan,
    /// The ways still laid by older rules: a built way the player redraws
    /// is laid by today's.
    pub legacy: Option<LaidBy>,
    /// Its roads.
    pub laid: rebuild::LaidRoads,
    /// The roads whose junctions get their control points once it is built
    /// (`junction_mends_kept`); None: not worked out (a trial that stops at
    /// the lots).
    pub mends: Option<Vec<(GestureId, Gesture)>>,
}

impl World {
    /// The works of `project` (with `mends`, its junctions' mends too), or
    /// why the plan cannot be built.
    pub(in crate::world) fn works_of(&self, project: &Project, mends: bool) -> Result<Works, String> {
        crate::prof_scope!("impl.works");
        let before = &self.master;
        let mut master = project.apply_to(before);
        let touched: BTreeSet<GestureId> = master.gestures.iter().filter(|(id, g)| before.gestures.get(*id) != Some(*g)).map(|(id, _)| *id).collect();
        // [r25-site2] A changed road or zone with a point that is not on
        // the map (not a number, or hundreds of kilometres out) is refused
        // here, in words, before anything is built from it.
        if let Some(why) = touched.iter().find_map(|id| crate::plan::line_fault(master.gestures[id].points())) {
            return Err(format!("The plan cannot be built: {why}."));
        }
        // [sc-street] A way of an older save the player redraws is laid by
        // today's rules from now on (`legacy_ways`). [r30-roads] Only
        // built roads are in it (`mark_ways_laid_by`): a new road of the
        // project is laid by today's rules, as its preview showed it.
        let mut legacy = self.legacy_ways.clone();
        if let Some(legacy) = legacy.as_mut() {
            for id in touched.iter().filter(|id| before.gestures.contains_key(id)) {
                legacy.forget(*id);
            }
        }
        // [w1-roads] Curved roads through the project's junctions get their
        // point there before they are built.
        let mut laid = self.lay_roads_by(&master, legacy.as_ref());
        if Self::mend_curves(&laid.0, &mut master, &touched) > 0 {
            laid = self.lay_roads_by(&master, legacy.as_ref());
        }
        // [fix/roads-tools] Roads meeting at a junction share one point
        // there. Beside it, the land the parcels near the works are cut
        // from again (kept for the recut, `warm_recut`).
        let changed = !same_layout(&self.roads, &laid.0);
        let (mends, ()) = crate::par::beside(
            || {
                mends.then(|| {
                    if !changed {
                        return Vec::new();
                    }
                    self.junction_mends_kept(&laid.0, &master, &crate::roads::RoadDiff::between(&self.roads, &laid.0), legacy.as_ref())
                })
            },
            || {
                if changed {
                    let mut roads = laid.0.clone();
                    Self::mark_bridges_on(&self.landscape, &mut roads);
                    let (water, clip, shore) = self.cut_inputs();
                    crate::zoning::warm_recut(&self.parcel_cut.basis, &roads, &water, clip, shore);
                }
            },
        );
        Ok(Works { master, legacy, laid, mends })
    }
}
