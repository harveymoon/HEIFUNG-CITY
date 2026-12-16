//! [r30-roads] The ways of a city laid by older laying rules
//! (`World::legacy_ways`): one set, each way with the rules it was laid by.
//! A way laid by older rules keeps what those rules built until the player
//! redraws it (Harvey 2026-12-06: "keep + list them", "keep old decks"):
//!
//! - laid before [`RULES_FULL_HEADROOM`] (the scale pass): where two such
//!   ways cross, the upper keeps the 4.5 m it was built to
//!   (`Segment::full_headroom`);
//! - laid before [`RULES_R30`]: an end lying on a ring's circle that the
//!   ring does not meet (another level) is still moved onto the ring's
//!   nearest join (PT31-29: Garden Avenue built 232 m on, across three
//!   rings), and its deck is measured as it was then
//!   (`WaySpec::legacy_deck`, read through `World::deck_half`).
//!
//! The gesture itself is never changed: the end as drawn stays in the plan,
//! and the load lists every end built elsewhere (`LoadReport::ring_kept`)
//! so the player can redraw the ones he wants. Redrawn, a way is laid by
//! today's rules (`project_check`).

use super::*;
use crate::roads::{RoadKind, Ring};
use crate::world::migrations::LAYING_RULES;
use serde::{Deserialize, Serialize};
use serde::de::{MapAccess, SeqAccess, Visitor};
use std::collections::{BTreeMap, BTreeSet};

/// A way laid by rules older than this keeps the 4.5 m clearance of the
/// time before the scale pass. (Ways an older save listed then are put in
/// as laid by rules 0.)
pub const RULES_FULL_HEADROOM: u32 = 1;

/// A way laid by rules older than this keeps its ends on rings it passes by
/// moved onto the ring's nearest join, and its deck as measured then.
pub const RULES_R30: u32 = 2;

/// Each way laid by older rules, with the laying rules it was laid by. A
/// way not in it is laid by today's rules.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(transparent)]
pub struct LaidBy(pub BTreeMap<GestureId, OldWay>);

/// One way laid by older rules.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OldWay {
    /// The laying rules it was laid by.
    pub rules: u32,
    /// [r30-roads] (PT31-29) Each end of it the old ring rule built
    /// elsewhere than drawn: (as drawn, as built). The build keeps the end
    /// where it was built (the ring keeps a join there), whatever arms are
    /// added to the ring later; the plan keeps the end as drawn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ring_ends: Vec<(Vec2, Vec2)>,
}

impl LaidBy {
    /// Was `way` laid by rules older than `rules`?
    pub fn before(&self, way: GestureId, rules: u32) -> bool {
        self.0.get(&way).is_some_and(|w| w.rules < rules)
    }

    /// Every way laid by rules older than `rules`.
    pub fn ways_before(&self, rules: u32) -> BTreeSet<GestureId> {
        self.0.iter().filter(|(_, w)| w.rules < rules).map(|(id, _)| *id).collect()
    }

    /// `way` was laid by `rules` (kept if it is in already).
    pub fn mark(&mut self, way: GestureId, rules: u32) {
        self.0.entry(way).or_insert(OldWay { rules, ring_ends: Vec::new() });
    }

    /// The end of `way` drawn at `drawn` is built at `built` (a way in
    /// the set only).
    pub fn keep_ring_end(&mut self, way: GestureId, drawn: Vec2, built: Vec2) {
        if let Some(w) = self.0.get_mut(&way) {
            if !w.ring_ends.iter().any(|e| e.0.distance(drawn) < 1e-3) {
                w.ring_ends.push((drawn, built));
            }
        }
    }

    /// Where the end of `way` drawn at `p` is kept built, if it is.
    pub fn ring_end(&self, way: GestureId, p: Vec2) -> Option<Vec2> {
        self.0.get(&way)?.ring_ends.iter().find(|e| e.0.distance(p) < 1e-3).map(|e| e.1)
    }

    /// Every kept ring end: (way, as drawn, as built).
    pub fn ring_ends(&self) -> impl Iterator<Item = (GestureId, Vec2, Vec2)> + '_ {
        self.0.iter().flat_map(|(id, w)| w.ring_ends.iter().map(move |e| (*id, e.0, e.1)))
    }

    /// The player redrew `way`: laid by today's rules from now on.
    pub fn forget(&mut self, way: GestureId) {
        self.0.remove(&way);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }
}

/// A save from before r30 has the list of ways from before the scale pass
/// (a set: each laid by rules 0); one since, the map.
impl<'de> Deserialize<'de> for LaidBy {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = LaidBy;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a list of ways or a map of way to the rules it was laid by")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<LaidBy, A::Error> {
                let mut out = BTreeMap::new();
                while let Some(id) = seq.next_element::<GestureId>()? {
                    out.insert(id, OldWay::default());
                }
                Ok(LaidBy(out))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<LaidBy, A::Error> {
                let mut out = BTreeMap::new();
                while let Some((id, v)) = map.next_entry::<GestureId, OldWay>()? {
                    out.insert(id, v);
                }
                Ok(LaidBy(out))
            }
        }
        d.deserialize_any(V)
    }
}

/// [r30-roads] (PT31-29) A road end the old ring rule builds elsewhere than
/// drawn, kept as built (`World::list_ring_kept`): for the load message.
#[derive(Clone, Debug, PartialEq)]
pub struct RingKept {
    pub way: GestureId,
    /// The road's street name ("" when it has none yet).
    pub name: String,
    /// Where the end was drawn (on a ring's circle) and where it is built.
    pub drawn: Vec2,
    pub built: Vec2,
    /// The ring the end was drawn to, by its street name or centre.
    pub drawn_to: String,
    /// The other rings the road is built across between the two (0: moved
    /// along the ring it was drawn to).
    pub rings_crossed: usize,
    /// None: built in the city; Some: a road of this project, not built
    /// yet (it will be built as its preview shows it).
    pub project: Option<String>,
}

impl RingKept {
    /// One line for the load message.
    pub fn line(&self) -> String {
        let name = if self.name.is_empty() { format!("road {}", self.way.0) } else { self.name.clone() };
        let wher = self.project.as_ref().map(|p| format!(" (project {p})")).unwrap_or_default();
        let (moved, to) = (self.drawn.distance(self.built), (self.built.x, self.built.y));
        // A move round the ring it was drawn to, crossing no other ring.
        let how = match self.rings_crossed {
            0 => format!("moved {moved:.0} m along the ring"),
            n => format!("built {moved:.0} m on across {n} ring{}", if n == 1 { "" } else { "s" }),
        };
        format!("{name}{wher} at ({:.0},{:.0}): drawn to {}, {how} to ({:.0},{:.0}); redraw to fix", self.drawn.x, self.drawn.y, self.drawn_to, to.0, to.1)
    }
}

impl World {
    /// The ring ends `legacy` keeps as built, by way (`Plan::built_roads_levels_by`).
    fn kept_ring_ends(legacy: Option<&LaidBy>) -> BTreeMap<GestureId, Vec<(Vec2, Vec2)>> {
        let mut out: BTreeMap<GestureId, Vec<(Vec2, Vec2)>> = BTreeMap::new();
        for (id, d, b) in legacy.iter().flat_map(|l| l.ring_ends()) {
            out.entry(id).or_default().push((d, b));
        }
        out
    }

    /// `plan`'s roads as built (`Plan::built_roads_levels`), the ring ends
    /// of ways laid by older rules kept where they were built.
    #[allow(clippy::type_complexity)]
    pub(in crate::world) fn built_ways(&self, plan: &Plan) -> (Vec<(GestureId, Vec<Vec2>, Vec<f32>, u8, u8, RoadKind)>, Vec<Ring>) {
        Self::built_ways_by(plan, self.legacy_ways.as_ref())
    }

    /// `built_ways` with `legacy` for the city's `legacy_ways`.
    #[allow(clippy::type_complexity)]
    pub(super) fn built_ways_by(plan: &Plan, legacy: Option<&LaidBy>) -> (Vec<(GestureId, Vec<Vec2>, Vec<f32>, u8, u8, RoadKind)>, Vec<Ring>) {
        plan.built_roads_levels_by(&Self::kept_ring_ends(legacy))
    }

    /// A load of a city laid by older rules: every built way of it (the
    /// master plan's) is put in `legacy_ways` as laid by the save's rules,
    /// unless it is in already; laid before `RULES_R30`, each end the old
    /// ring rule built elsewhere than drawn is kept where it was built.
    /// Harvey's decision ("keep as built", 2026-12-06) covers built roads
    /// only: the roads of the open and parked projects are not built yet
    /// and are laid by today's rules (their hologram shows them so). Before
    /// the caches are rebuilt, so every deck and column is measured as
    /// built.
    pub(in crate::world) fn mark_ways_laid_by(&mut self) {
        if self.laid_by >= LAYING_RULES {
            return;
        }
        let rules = self.laid_by.max(RULES_FULL_HEADROOM);
        let ids: Vec<GestureId> = self.master.gestures.iter().filter(|(_, g)| g.is_road()).map(|(id, _)| *id).collect();
        let moved: Vec<(GestureId, Vec2, Vec2)> = if rules < RULES_R30 { self.master.ring_moved_ends() } else { Vec::new() };
        // A save from before the scale pass has no set yet: its ways keep
        // their old clearance too (laid by rules 0, as migration 3 had it).
        let rules = if self.legacy_ways.is_none() { 0 } else { rules };
        let legacy = self.legacy_ways.get_or_insert_with(Default::default);
        for id in ids {
            legacy.mark(id, rules);
        }
        for (id, drawn, built) in moved {
            if legacy.before(id, RULES_R30) {
                legacy.keep_ring_end(id, drawn, built);
            }
        }
    }

    /// [r30-roads] (PT31-29) The road ends kept where the old ring rule
    /// built them, in the city and in the open and parked projects: what
    /// the load lists (`LoadReport::ring_kept`).
    pub fn ring_kept(&self) -> Vec<RingKept> {
        let Some(legacy) = self.legacy_ways.as_ref() else { return Vec::new() };
        let rings: Vec<Ring> = self.master.roundabouts().map(|(_, r)| r).collect();
        let project_of = |id: GestureId| {
            if self.master.gestures.contains_key(&id) {
                return None;
            }
            self.project.iter().chain(self.parked_projects.iter()).find(|p| p.steps.iter().any(|s| s.contains_key(&id))).map(|p| if p.name.is_empty() { format!("#{}", p.id) } else { p.name.clone() })
        };
        legacy
            .ring_ends()
            .map(|(way, drawn, built)| {
                let ring_at = rings.iter().find(|r| (drawn.distance(r.center) - r.radius).abs() < 1e-2);
                RingKept {
                    way,
                    // Named where it was drawn: past the ring it runs on
                    // as part of the street it was built to.
                    name: self.way_name_near(way, drawn),
                    drawn,
                    built,
                    drawn_to: ring_at.map(|r| self.ring_name(r)).unwrap_or_else(|| "a ring".into()),
                    rings_crossed: rings.iter().filter(|r| Some(*r) != ring_at && crosses_circle(drawn, built, r)).count(),
                    project: project_of(way),
                }
            })
            .collect()
    }

    /// The street name of `way`'s piece nearest `p` ("" when none).
    fn way_name_near(&self, way: GestureId, p: Vec2) -> String {
        let near = self
            .roads
            .alive_segments()
            .filter(|(_, s)| s.way == Some(way.0))
            .map(|(sid, _)| {
                let (a, b) = self.roads.segment_points(sid);
                (crate::geom::project_on_segment(p, a, b).1.distance(p), sid)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        near.and_then(|(_, sid)| self.streets.of(sid)).map(|s| s.name.clone()).unwrap_or_default()
    }

    /// A ring by the street name of its pieces, or "the ring at (x,y)".
    fn ring_name(&self, ring: &Ring) -> String {
        let name = self
            .roads
            .alive_segments()
            .filter(|(_, s)| s.ring)
            .find(|(_, s)| ring.on_circle(self.roads.node(s.a).pos) && ring.on_circle(self.roads.node(s.b).pos))
            .and_then(|(sid, _)| self.streets.of(sid))
            .map(|s| s.name.clone())
            .filter(|n| !n.is_empty());
        match name {
            Some(n) => format!("the ring {n}"),
            None => format!("the ring at ({:.0},{:.0})", ring.center.x, ring.center.y),
        }
    }
}

/// Does the straight line from `a` to `b` cross or touch `ring`'s circle?
fn crosses_circle(a: Vec2, b: Vec2, ring: &Ring) -> bool {
    let near = crate::geom::project_on_segment(ring.center, a, b).1.distance(ring.center);
    let far = a.distance(ring.center).max(b.distance(ring.center));
    near <= ring.radius + 0.5 && far >= ring.radius - 0.5
}
