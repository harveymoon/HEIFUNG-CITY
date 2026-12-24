//! [parks] (D5) The city's parks as places that are kept or let go.
//!
//! - **One park, one name.** Park lots side by side are one park (as
//!   `park::plan_parks` lays them out): the oldest park building of the
//!   group holds the park's state, and every lot of it carries its name.
//! - **Run down.** Visitors drop litter that a trash service clears; a park
//!   people sleep rough in, or by, and one on cheap land the police seldom
//!   reach draws dealers. Litter, campers and dealers wear a park down: a
//!   run-down park lifts the land round it less (it sours it, past a
//!   point), and people would rather sit somewhere else.
//! - **Clean-up.** The player pays a crew to clear the litter, move the
//!   dealers on and find the campers somewhere else to go: the park is kept
//!   again, and dealers stay away for a while ([`CLEAN_GRACE_DAYS`]).
//! - **Nature preserves.** A park can be left wild: meadow and woodland
//!   with a trail, no lawns, rides or courts. It drops little litter and
//!   never draws dealers; it lifts the land round it a little less than a
//!   kept park, and its trees are a boon for the air.
//!
//! Pure data here; the world side is `world/parks.rs`.

use crate::buildings::BuildingId;
use crate::zoning::LotId;
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// A park with `kept` under this is run down.
pub const RUN_DOWN_BELOW: f32 = 0.5;
/// Litter a day per visitor-hour on a park's every 50 m² of ground.
pub const LITTER_PER_VISIT: f32 = 0.01;
/// Litter cleared a day with a trash depot in reach, and without.
pub const LITTER_CLEARED: f32 = 0.12;
pub const LITTER_CLEARED_UNSERVED: f32 = 0.03;
/// Land value under which a park can draw dealers (with little police).
pub const DEALER_LV: f32 = 0.42;
/// Most dealers in one park.
pub const MAX_DEALERS: u8 = 4;
/// Campers this close to a park's lots count as camping in it, metres.
pub const CAMP_REACH: f32 = 30.0;
/// Days dealers keep away after a clean-up.
pub const CLEAN_GRACE_DAYS: u64 = 10;
/// What a clean-up costs: a crew call-out, and by the park's size and how
/// bad it is.
pub const CLEANUP_BASE: f32 = 300.0;
pub const CLEANUP_PER_M2: f32 = 0.3;

/// [r37-wild] (item 15) What kind of park a park lot is: the one answer
/// for "is this park wild?". Three things made a wild park before and each
/// reader asked one of them (the forest, the animals, the fire and the
/// rocks the nature sub-zone; the litter, the dealers and the crowds the
/// Preserve button), so a nature park drew dealers and full litter and a
/// preserve never burnt. Read from the lot's own marks: the National Park
/// and nature sub-zones (`LotShore::national`, `nature`, set from the zone
/// plan by `World::mark_nature_lots`), the Preserve button (the park plan's
/// `preserve`, laid from [`Parks::preserves`]) and the beach sub-zone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ParkKind {
    /// Lawns, paths, rides and courts, kept by the city.
    #[default]
    Kept,
    /// A public beach (the beach sub-zone).
    Beach,
    /// A park the player left wild (the Preserve button).
    Preserve,
    /// A nature park (the nature sub-zone, or ground too steep to level):
    /// the ground left as it lies, trails.
    Nature,
    /// A National Park: a nature park that is protected land.
    National,
}

impl ParkKind {
    /// The kind of park lot `l`, None when it is no park.
    pub fn of_lot(l: &crate::zoning::Lot) -> Option<ParkKind> {
        if l.shore.national {
            Some(ParkKind::National)
        } else if l.shore.nature {
            Some(ParkKind::Nature)
        } else if l.park.as_ref().is_some_and(|p| p.preserve) {
            Some(ParkKind::Preserve)
        } else if l.shore.beach {
            Some(ParkKind::Beach)
        } else if l.land_use == crate::LandUse::Park {
            Some(ParkKind::Kept)
        } else {
            None
        }
    }

    /// Left to the wild: meadow and woodland with trails. It drops little
    /// litter, draws no dealers and no crowds, holds the densest wild
    /// trees and the most animals, keeps its rocks, and its grass and
    /// trees burn in a brush fire.
    pub fn is_wild(self) -> bool {
        matches!(self, ParkKind::Preserve | ParkKind::Nature | ParkKind::National)
    }

    /// Is lot `l` a wild park ([`ParkKind::is_wild`])?
    pub fn wild_lot(l: &crate::zoning::Lot) -> bool {
        ParkKind::of_lot(l).is_some_and(ParkKind::is_wild)
    }

    pub fn label(self) -> &'static str {
        match self {
            ParkKind::Kept => "park",
            ParkKind::Beach => "beach",
            ParkKind::Preserve => "nature preserve",
            ParkKind::Nature => "nature park",
            ParkKind::National => "national park",
        }
    }
}

/// How one park is doing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParkState {
    pub name: String,
    /// The other park buildings of a park of several lots (this one, the
    /// anchor, holds the state), and all its lots.
    pub members: Vec<BuildingId>,
    pub lots: Vec<LotId>,
    pub area: f32,
    /// Litter on the ground, `0..1`.
    pub trash: f32,
    /// Dealers working it now.
    pub dealers: u8,
    /// People camping in or by it (at the last count), and homeless people
    /// whiling the day away in it (most at once today).
    pub campers: u16,
    pub homeless_today: u16,
    pub homeless: u16,
    /// How well kept it is, `0..1` (1: spotless).
    pub kept: f32,
    /// Visitor-hours today and yesterday.
    pub visits_today: u32,
    pub visits_yesterday: u32,
    /// Tick of the last clean-up, and how many there have been.
    pub cleaned: Option<u64>,
    pub cleanups: u32,
    /// [r31-people] Lit and kept safe at night: open round the clock
    /// (`World::park_hours`). Old saves load unlit.
    pub lit: bool,
}

impl Default for ParkState {
    fn default() -> Self {
        Self { name: String::new(), members: Vec::new(), lots: Vec::new(), area: 0.0, trash: 0.0, dealers: 0, campers: 0, homeless_today: 0, homeless: 0, kept: 1.0, visits_today: 0, visits_yesterday: 0, cleaned: None, cleanups: 0, lit: false }
    }
}

impl ParkState {
    pub fn run_down(&self) -> bool {
        self.kept < RUN_DOWN_BELOW
    }

    /// What wears it down, in words ("litter, 2 dealers, 5 campers").
    pub fn troubles(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.trash >= 0.25 {
            v.push(if self.trash >= 0.6 { "litter everywhere".to_string() } else { "litter".to_string() });
        }
        if self.dealers > 0 {
            v.push(format!("{} dealer{}", self.dealers, if self.dealers == 1 { "" } else { "s" }));
        }
        if self.campers > 0 {
            v.push(format!("{} camping", self.campers));
        }
        if self.homeless > 0 {
            v.push(format!("{} homeless by day", self.homeless));
        }
        v
    }

    /// How kept a park is with this much litter, dealers and campers.
    pub fn kept_for(trash: f32, dealers: u8, campers: u16, homeless: u16) -> f32 {
        let people = (campers as f32 + 0.5 * homeless as f32) / 8.0;
        (1.0 - 0.45 * trash - 0.3 * (dealers as f32 / 3.0).min(1.0) - 0.25 * people.min(1.0)).clamp(0.0, 1.0)
    }

    /// What a clean-up of it costs now.
    pub fn cleanup_cost(&self) -> f32 {
        let bad = 0.3 + self.trash + 0.2 * self.dealers as f32 + 0.05 * (self.campers as f32).min(10.0);
        (CLEANUP_BASE + self.area * CLEANUP_PER_M2 * bad).round()
    }
}

/// The saved state of the parks (`World::parks`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Parks {
    /// Parks by the park building that holds each one's state.
    pub parks: BTreeMap<BuildingId, ParkState>,
    /// Points inside the parks left as nature preserves (a park whose lots
    /// hold one is planned wild, whatever its lots become).
    pub preserves: Vec<Vec2>,
    /// Bumped when a park's look changes (litter, dealers, preserve).
    pub version: u64,
    /// Member building to the building holding its park's state.
    #[serde(skip)]
    pub anchor_of: HashMap<BuildingId, BuildingId>,
    /// [r31-people] People sent out of a park at closing, and turned away
    /// at a shut gate, all time.
    pub closing_left_total: u32,
    pub closed_turned_away_total: u32,
    /// [r45-crowd] Who waits out the rain under a roof, and under which
    /// (`world/time_to_go.rs`).
    pub under_roofs: Vec<(crate::citizens::CitizenId, Vec2)>,
}

/// [r31-people] When most parks open and shut.
pub const PARK_OPENS: u8 = 6;
pub const PARK_CLOSES: u8 = 22;
/// [r31-people] The quiet stories' parks shut at dusk.
pub const PARK_CLOSES_AT_DUSK: u8 = 20;

impl Parks {
    /// The park a park building is part of: its state's holder.
    pub fn anchor(&self, b: BuildingId) -> Option<BuildingId> {
        if self.parks.contains_key(&b) {
            return Some(b);
        }
        match self.anchor_of.get(&b) {
            Some(a) => Some(*a),
            None if self.anchor_of.is_empty() => self.parks.iter().find(|(_, s)| s.members.contains(&b)).map(|(a, _)| *a),
            None => None,
        }
    }

    pub fn of(&self, b: BuildingId) -> Option<&ParkState> {
        self.parks.get(&self.anchor(b)?)
    }

    pub(crate) fn reindex(&mut self) {
        self.anchor_of.clear();
        for (a, s) in &self.parks {
            for m in &s.members {
                self.anchor_of.insert(*m, *a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn litter_dealers_and_campers_wear_a_park_down() {
        assert_eq!(ParkState::kept_for(0.0, 0, 0, 0), 1.0);
        assert!(ParkState::kept_for(0.8, 0, 0, 0) > RUN_DOWN_BELOW, "litter alone does not ruin it");
        assert!(ParkState::kept_for(0.8, 2, 4, 0) < RUN_DOWN_BELOW);
        let s = ParkState { area: 2000.0, trash: 0.8, dealers: 2, ..Default::default() };
        assert!(s.cleanup_cost() > CLEANUP_BASE && s.troubles().len() == 2);
    }
}
