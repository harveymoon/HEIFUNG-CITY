//! [r46-estates] Housing estates on the `World`: one developer puts up the
//! same building four to twelve times (`crate::housing` has the limits, the
//! plans and the record). `ground.rs` finds the plots, `build.rs` buys and
//! lays them out and builds phase by phase, `money.rs` sells the homes and
//! says what becomes of a developer whose money runs out.
//!
//! Costs: one pass over the estates a night; the search for ground runs only
//! while one may start, on open plots enough for one or on a night a street
//! is looked at. Draws come from hashes, never the world's own stream.

use super::may::MarketAction;
use super::*;
use crate::estate::Form;
use crate::hash::hash01;
use crate::housing::*;

mod build;
mod ground;
mod money;
#[cfg(test)]
mod tests;
pub use build::HousingOrder;
pub use ground::{HousingBar, HousingSite, HousingTally};

impl World {
    /// The estate `bid` is a block of, and its number there.
    pub fn housing_of(&self, bid: BuildingId) -> Option<(HousingId, &HousingEstate, HousingPlot)> {
        let p = self.buildings.get(bid)?.plot.housing?;
        Some((p.estate, self.estate.housing.get(p.estate)?, p))
    }

    /// The seed a building's looks come from: its own, or its estate's one
    /// design where every block is the same building.
    pub fn looks_seed(&self, bid: BuildingId) -> u64 {
        match self.housing_of(bid) {
            Some((_, e, _)) if e.design.same => e.design.seed,
            _ => self.buildings.get(bid).map_or(0, |b| b.seed),
        }
    }

    /// The ground block `bid` of an estate with a shared garden covers: its
    /// walls and half a meter around them. The rest of its plot is garden.
    pub(in crate::world) fn housing_walls(&self, bid: BuildingId) -> Option<[Vec2; 4]> {
        let (_, e, p) = self.housing_of(bid).filter(|(_, e, _)| !e.design.plan.is_house())?;
        let b = e.blocks.get((p.no as usize).checked_sub(1)?)?;
        Some(layout::corners(b.at, b.facing, e.design.half + 0.5))
    }

    /// The gates of the estates: no car parks across one (`kerb_clear`), and
    /// nothing stands on the sidewalk there.
    pub fn housing_gates(&self) -> impl Iterator<Item = Gate> + '_ {
        self.estate.housing.values().filter_map(HousingEstate::gateway)
    }

    /// The estate on whose ground `p` lies.
    pub fn housing_at(&self, p: Vec2) -> Option<HousingId> {
        self.estate.housing.iter().find(|(_, e)| point_in_polygon(p, &e.site)).map(|(id, _)| id)
    }

    /// The building sites of estates whose money ran out, each with its walls:
    /// nobody works there, and whoever has nowhere to sleep finds a corner.
    pub(crate) fn deserted_sites(&self) -> BTreeMap<BuildingId, [Vec2; 4]> {
        let site = |b: &BuildingId| self.buildings.get(*b).is_some_and(|b| b.construction.is_some());
        let still = self.estate.housing.values().filter(|e| e.state == HousingState::Stopped);
        still.flat_map(|e| e.blocks.iter().filter_map(move |b| Some((b.building.filter(site)?, layout::corners(b.at, b.facing, e.design.half))))).collect()
    }

    /// Is the ground at `p` being bought for an estate? Nobody else builds
    /// on it meanwhile ([`World::site_clear`]).
    pub(in crate::world) fn sold_for_housing(&self, p: Vec2) -> bool {
        self.estate.housing.values().any(|e| e.state == HousingState::Clearing && point_in_polygon(p, &e.site))
    }

    /// Once a day: every estate takes its next step, and a developer may
    /// buy a street of old houses for another (open ground:
    /// [`World::housing_first_pick`]).
    pub(in crate::world) fn daily_housing(&mut self) {
        crate::prof_scope!("daily_housing");
        let all: Vec<HousingId> = self.estate.housing.keys().collect();
        for id in &all {
            self.strike_lost_blocks(*id);
        }
        self.sell_homes();
        for id in all {
            self.step_housing(id);
        }
        self.wait_for_homes();
        self.forget_housing();
        self.buy_street_for_housing();
    }

    /// The blocks of estate `id` that burned down, or that a road or the
    /// bulldozer took, are off its books.
    fn strike_lost_blocks(&mut self, id: HousingId) {
        let buildings = &self.buildings;
        for b in self.estate.housing.get_mut(id).into_iter().flat_map(|e| &mut e.blocks) {
            b.building = b.building.filter(|x| buildings.get(*x).is_some_and(|x| !x.being_demolished() && x.plot.housing.is_some_and(|p| p.estate == id)));
        }
    }

    /// An estate is forgotten with the last rubble of its last block (what
    /// comes down is drawn as what it was).
    fn forget_housing(&mut self) {
        if self.estate.housing.is_empty() {
            return;
        }
        let known: std::collections::BTreeSet<HousingId> = self.buildings.values().filter_map(|b| b.plot.housing).map(|p| p.estate).collect();
        self.estate.housing.retain(|id, e| e.state == HousingState::Clearing || known.contains(&id));
        let housing = &self.estate.housing;
        for b in self.buildings.values_mut().filter(|b| b.demolition.is_none() && b.plot.housing.is_some_and(|p| !housing.contains_key(p.estate))) {
            b.plot.housing = None;
        }
        // (Its block gone, a plot is level with its own street like any other.)
        self.level_gardens();
    }
}
