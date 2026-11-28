//! [r19-nature] The world side of nature parks (`crate::nature_park`): which
//! parcels the plan paints as one and the lots that become one. Hooks
//! elsewhere (one line each): `plan/parcels.rs` lets the Zone tool paint
//! the sub-zone; `shore.rs` marks the lots (`mark_shore_lots`);
//! `water/heights.rs` leaves them out of the steepness check
//! (`grade_lots`); `landscape/built_ground.rs` leaves their ground alone;
//! `mod.rs`/`save.rs` lay them out after the parks are planned.

use super::*;
use crate::nature_park::NATURE_SUBZONE;

impl World {
    /// Which parcels the plan paints as nature park: the newest stroke over
    /// a parcel wins (a later zone or stroke of anything else clears it).
    pub(super) fn parcel_natures(&self, plan: &Plan) -> Vec<bool> {
        let mut out = vec![false; self.parcels.len()];
        for g in plan.gestures.values() {
            match g {
                Gesture::Zone { polygon, .. } => {
                    if polygon.len() >= 3 && !crate::geom::self_intersects(polygon) {
                        for i in self.parcels.in_polygon(polygon) {
                            out[i] = false;
                        }
                    }
                }
                Gesture::ParcelZone { parcels, land_use, industry } => {
                    let nature = *land_use == Some(LandUse::Park) && industry.as_deref() == Some(NATURE_SUBZONE);
                    for k in parcels {
                        if let Some(i) = self.parcels.find(k) {
                            out[i] = nature;
                        }
                    }
                }
                Gesture::Road { .. } | Gesture::Roundabout { .. } => {}
            }
        }
        out
    }

    /// Parcels the effective plan (with the active project) paints as
    /// nature park, for the zoning layer and the hover.
    pub fn planned_natures(&self) -> Vec<bool> {
        self.parcel_natures(self.effective_plan())
    }

    /// The lots of parcels the master plan paints as nature park.
    pub(super) fn nature_lots_planned(&self) -> std::collections::HashSet<LotId> {
        let natures = self.parcel_natures(&self.master);
        self.parcels.parcels.iter().enumerate().filter(|(i, _)| natures.get(*i).copied().unwrap_or(false)).filter_map(|(_, p)| p.lot).collect()
    }

    /// Mark the nature park lots (after lots are rebuilt or loaded): those
    /// painted as one, and any park lot on ground too steep to level (a
    /// cliff, or more fall than a terrace takes): left as it lies rather
    /// than shelved, and built and picked like any park (on Harvey's new
    /// city 16 park lots up a mountainside were never built, so a click on
    /// them picked nothing, and their ground was walled into shelves).
    pub(super) fn mark_nature_lots(&mut self) {
        let nature = self.nature_lots_planned();
        let land = &self.landscape;
        for (id, l) in self.lots.iter_mut() {
            l.shore.nature = l.land_use == LandUse::Park && !l.shore.beach && l.polygon.len() >= 3 && (nature.contains(&id) || too_steep_to_level(land, l));
        }
    }

    /// The lots marked as nature parks now.
    pub(super) fn nature_lots_now(&self) -> std::collections::BTreeSet<LotId> {
        self.lots.iter().filter(|(_, l)| l.shore.nature).map(|(id, _)| id).collect()
    }

    /// On load, after the lots are marked: if the nature parks are not the
    /// save's (an older save's park lots too steep to level), lay them out
    /// as nature parks and build the ground and the walks again.
    pub(super) fn nature_changed_on_load(&mut self, before: &std::collections::BTreeSet<LotId>) {
        if self.nature_lots_now() == *before {
            return;
        }
        crate::nature_park::plan_nature_parks(&mut self.lots, &self.landscape);
        self.rebuild_ground();
        self.build_walk_graph();
    }

    /// Is the lot a nature park?
    pub fn is_nature_park(&self, lot: LotId) -> bool {
        self.lots.get(lot).is_some_and(|l| l.shore.nature)
    }
}

/// Is the lot's ground too steep to level (not under water)?
pub(super) fn too_steep_to_level(land: &crate::landscape::Landscape, l: &Lot) -> bool {
    !land.is_flat() && !land.is_water(l.center) && land.lot_ground_problem(&l.polygon, l.center).is_some()
}
