//! [r27-crossings] Mid-block crosswalks are the player's: the Crosswalk
//! tool places a zebra, a push-button crossing or a footbridge on a street
//! (`place_crosswalk`), moves one (`move_crosswalk`) or takes it away
//! (`remove_crosswalk`), each paid for and each one undo step
//! (`undo_crosswalk`). A junction's crosswalks are the Intersection
//! editor's, as before.
//!
//! Harvey: "we should be able to place a crosswalk or footbridge ourselves
//! instead of manually going to each crosswalk and removing them ...
//! crosswalks every N length of road is a part of the problem. LA has lots
//! of road segments with no crosswalks for like a half mile and If I could
//! paint one next to a specific park I would like to do that." New streets
//! get no automatic mid-block zebras; an older save's are taken away on
//! load (`remove_auto_midblock`), except those the player had set up (a
//! push button, a footbridge, a removed marker), which become placed ones
//! with their setting as it was.

use super::*;
use crate::junctions::{CrossingUpgrade, CrosswalkToolUndo, PlacedCrossing};

/// What painting a plain zebra costs.
pub const ZEBRA_COST: f32 = 400.0;
/// A mid-block crosswalk keeps this far from a junction's middle (beyond
/// its crosswalks: those are the Intersection editor's), metres.
pub const CLEAR_OF_JUNCTION_M: f32 = 6.0;
/// ...and this far from another crossing over the same street.
pub const CLEAR_OF_CROSSING_M: f32 = 12.0;
/// A click this close to a placed crosswalk picks it.
pub const PICK_M: f32 = 6.0;

impl World {
    /// [r27-crossings] The automatic mid-block zebras of a save from before
    /// go; those the player set up stay as placed crosswalks (their push
    /// button, footbridge or removed marker as set). Once per save; a
    /// one-time note says what happened.
    pub(super) fn remove_auto_midblock(&mut self) {
        if self.crosswalks.auto_midblock_removed {
            return;
        }
        self.crosswalks.auto_midblock_removed = true;
        let mut removed = 0u32;
        let mut kept = 0u32;
        for (sid, t) in crate::walk::legacy_midblock_crossings(&self.roads) {
            let (a, b) = self.roads.segment_points(sid);
            let (at, dir) = (a.lerp(b, t), (b - a).normalize_or_zero());
            if self.crosswalks.find(at, dir).is_some() {
                if self.crosswalks.placed_near(at, 2.0).is_none() {
                    self.crosswalks.placed.push(PlacedCrossing { at, dir });
                }
                kept += 1;
            } else {
                removed += 1;
            }
        }
        if removed + kept > 0 {
            self.crosswalks.removed_on_load = Some((removed, kept));
            self.events.push(SimEvent::AutoCrosswalksRemoved { removed, kept });
        }
    }

    /// Where on a street a crosswalk at `p` would go: (its middle on the
    /// centre line, the street's direction), or why not.
    pub fn crosswalk_spot(&self, p: Vec2) -> Result<(Vec2, Vec2), String> {
        let (sid, _, _) = self.roads.nearest_street(p).ok_or("no street here")?;
        let seg = self.roads.segment(sid);
        let (a, b) = self.roads.segment_points(sid);
        let (_, q) = crate::geom::project_on_segment(p, a, b);
        if q.distance(p) > seg.half_width() + crate::zoning::SIDEWALK + 1.0 {
            return Err("click on a street".into());
        }
        if !seg.walkable() || seg.viaduct || seg.bridge || seg.tunnel {
            return Err("nobody crosses here on foot (a highway, a bridge, a deck or a tunnel)".into());
        }
        for n in [seg.a, seg.b] {
            if crate::walk::is_junction(&self.roads, n) {
                let reach = crate::walk::crosswalk_setback(&self.roads, n, sid) + CLEAR_OF_JUNCTION_M;
                if self.roads.node(n).pos.distance(q) < reach {
                    return Err("too close to the junction: set its crosswalks in the Intersection editor".into());
                }
            }
        }
        Ok((q, (b - a).normalize_or_zero()))
    }

    fn crossing_too_close(&self, at: Vec2, dir: Vec2, skip: Option<Vec2>) -> bool {
        self.walk.crossings.iter().any(|c| {
            c.kind != crate::walk::CrossingKind::Jay
                && !c.closed
                && c.mid.distance(at) < CLEAR_OF_CROSSING_M
                && skip.is_none_or(|s| c.mid.distance(s) > 2.0)
                && self.roads.try_segment(c.segment).is_some_and(|_| {
                    let (s0, s1) = self.roads.segment_points(c.segment);
                    (s1 - s0).normalize_or_zero().dot(dir).abs() > 0.7
                })
        })
    }

    fn crosswalks_changed(&mut self) {
        self.rebuild_walk();
        self.peds.buttons.clear();
        self.refresh_crossings_now();
        self.events.push(SimEvent::RoadsChanged);
    }

    /// Lay a placed crosswalk of `kind` at `at`: refused (and nothing left
    /// of it) where a footbridge would stand in another's way.
    fn lay_crosswalk(&mut self, at: Vec2, dir: Vec2, kind: CrossingUpgrade) -> Result<(), String> {
        self.crosswalks.placed.push(PlacedCrossing { at, dir });
        self.crosswalks.set(at, dir, kind);
        self.crosswalks_changed();
        if kind == CrossingUpgrade::Footbridge {
            // [r40-junction] Nor where it would stand in the road.
            let clash = self.crosswalk_at(at, 2.5).and_then(|k| match self.walk.footbridge_plan(k, &self.roads) {
                Some((top, stairs)) => self.footbridge_clash(k, top, &stairs),
                None => Some("no room for a footbridge here: no pavement beside the street for its stairs".to_string()),
            });
            if let Some(e) = clash {
                self.take_up_crosswalk(at, dir);
                return Err(e);
            }
        }
        Ok(())
    }

    /// Take up the placed crosswalk at `at` (no rebuild).
    fn take_up_crosswalk(&mut self, at: Vec2, dir: Vec2) {
        self.crosswalks.placed.retain(|p| p.at.distance(at) > 0.5);
        self.crosswalks.set(at, dir, CrossingUpgrade::None);
    }

    fn crosswalk_kind(&self, p: PlacedCrossing) -> CrossingUpgrade {
        self.crosswalks.find(p.at, p.dir).map_or(CrossingUpgrade::None, |r| r.upgrade)
    }

    /// [r27-crossings] Place a crosswalk on the street at `p`: a zebra
    /// (`CrossingUpgrade::None`), a push-button crossing or a footbridge.
    /// Paid for; one undo step. Its middle, on the street's centre line.
    pub fn place_crosswalk(&mut self, p: Vec2, kind: CrossingUpgrade) -> Result<Vec2, String> {
        if kind == CrossingUpgrade::Removed {
            return Err("a crosswalk is a zebra, a push button or a footbridge".into());
        }
        let (at, dir) = self.crosswalk_spot(p)?;
        if self.crossing_too_close(at, dir, None) {
            return Err("there is a crossing over this street just here".into());
        }
        let cost = ZEBRA_COST + kind.cost();
        if self.economy.treasury < cost {
            return Err(format!("not enough money: it costs {cost:.0}"));
        }
        self.lay_crosswalk(at, dir, kind)?;
        self.economy.debit_item(Flow::Construction, cost, Item::Named("crosswalks".into()));
        self.crosswalks.tool_undo = Some(CrosswalkToolUndo { was: None, now: Some(PlacedCrossing { at, dir }), paid: cost, label: kind_label(kind).into() });
        Ok(at)
    }

    /// [r27-crossings] Move the placed crosswalk near `from` to the street
    /// at `to`, keeping its kind: built anew there (the same checks and the
    /// same price as placing it; a footbridge may not stand in another's
    /// way), the old one taken up (half back for its parts, as on removal).
    pub fn move_crosswalk(&mut self, from: Vec2, to: Vec2) -> Result<Vec2, String> {
        let i = self.crosswalks.placed_near(from, PICK_M).ok_or("no placed crosswalk here")?;
        let old = self.crosswalks.placed[i];
        let kind = self.crosswalk_kind(old);
        let (at, dir) = self.crosswalk_spot(to)?;
        if self.crossing_too_close(at, dir, Some(old.at)) {
            return Err("there is a crossing over this street just here".into());
        }
        let cost = ZEBRA_COST + kind.cost() - kind.cost() * 0.5;
        if self.economy.treasury < cost {
            return Err(format!("not enough money: moving it costs {cost:.0}"));
        }
        self.take_up_crosswalk(old.at, old.dir);
        if let Err(e) = self.lay_crosswalk(at, dir, kind) {
            self.crosswalks.placed.insert(i.min(self.crosswalks.placed.len()), old);
            self.crosswalks.set(old.at, old.dir, kind);
            self.crosswalks_changed();
            return Err(e);
        }
        self.economy.debit_item(Flow::Construction, cost, Item::Named("crosswalks".into()));
        self.crosswalks.tool_undo = Some(CrosswalkToolUndo { was: Some((old, kind)), now: Some(PlacedCrossing { at, dir }), paid: cost, label: "move".into() });
        Ok(at)
    }

    /// [r27-crossings] Take away the placed crosswalk near `p` (half its
    /// price back for a footbridge or a push button; paint is not refunded).
    pub fn remove_crosswalk(&mut self, p: Vec2) -> Result<(), String> {
        let i = self.crosswalks.placed_near(p, PICK_M).ok_or("no placed crosswalk here (a junction's crosswalks are set in the Intersection editor)")?;
        let old = self.crosswalks.placed[i];
        let kind = self.crosswalk_kind(old);
        let back = kind.cost() * 0.5;
        self.take_up_crosswalk(old.at, old.dir);
        self.crosswalks_changed();
        if back > 0.0 {
            self.economy.credit_item(Flow::Construction, back, Item::Named("crosswalks".into()));
        }
        self.crosswalks.tool_undo = Some(CrosswalkToolUndo { was: Some((old, kind)), now: None, paid: -back, label: "removal".into() });
        Ok(())
    }

    /// [r27-crossings] Take back the Crosswalk tool's last step (its money
    /// too), and nothing else: other crosswalk edits made since stay.
    pub fn undo_crosswalk(&mut self) -> Result<String, String> {
        let u = self.crosswalks.tool_undo.clone().ok_or("nothing to undo")?;
        if let Some(n) = u.now {
            if self.crosswalks.placed_near(n.at, 0.5).is_none() {
                self.crosswalks.tool_undo = None;
                return Err("that crosswalk has been changed since".into());
            }
        }
        self.crosswalks.tool_undo = None;
        if let Some(n) = u.now {
            self.take_up_crosswalk(n.at, n.dir);
        }
        if let Some((p, kind)) = u.was {
            self.crosswalks.placed.push(p);
            self.crosswalks.set(p.at, p.dir, kind);
        }
        self.crosswalks_changed();
        if u.paid > 0.0 {
            self.economy.credit_item(Flow::Construction, u.paid, Item::Named("crosswalks".into()));
        } else if u.paid < 0.0 {
            self.economy.debit_item(Flow::Construction, -u.paid, Item::Named("crosswalks".into()));
        }
        Ok(format!("undone: the {}", u.label))
    }

    /// [r27-crossings] The placed crosswalks: middle, street direction and
    /// kind, for the tool's markers and the remote API.
    pub fn placed_crosswalks(&self) -> Vec<(Vec2, Vec2, CrossingUpgrade)> {
        self.crosswalks.placed.iter().map(|p| (p.at, p.dir, self.crosswalks.find(p.at, p.dir).map_or(CrossingUpgrade::None, |r| r.upgrade))).collect()
    }

    /// [r27-crossings] For tests written before: the mid-block zebras the
    /// old automatic rule would lay, placed as the player's.
    #[cfg(test)]
    pub(crate) fn place_old_midblock_crosswalks(&mut self) {
        for (sid, t) in crate::walk::legacy_midblock_crossings(&self.roads) {
            let (a, b) = self.roads.segment_points(sid);
            self.crosswalks.placed.push(PlacedCrossing { at: a.lerp(b, t), dir: (b - a).normalize_or_zero() });
        }
        self.crosswalks_changed();
    }

    /// [r27-crossings] The mid-block zebras as laid now (street, where
    /// along it): what the street painter draws.
    pub fn midblock_zebras(&self) -> Vec<(crate::roads::SegmentId, f32)> {
        crate::walk::placed_crossings(&self.roads, &self.crosswalks.placed)
    }
}

fn kind_label(kind: CrossingUpgrade) -> &'static str {
    match kind {
        CrossingUpgrade::Button => "push-button crossing",
        CrossingUpgrade::Footbridge => "footbridge",
        _ => "zebra",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::walk::CrossingKind;

    fn street_world() -> World {
        let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        // A 600 m street, a junction at x = 0.
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.add_road(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, 200.0)], 1, 1);
        w.economy.treasury = 1_000_000.0;
        w
    }

    fn midblock(w: &World) -> Vec<Vec2> {
        w.walk.crossings.iter().filter(|c| c.kind == CrossingKind::Zebra && c.node.is_none() && !c.closed).map(|c| c.mid).collect()
    }

    /// Harvey: "crosswalks every N length of road is a part of the
    /// problem". A new long street gets none between its junctions.
    #[test]
    fn new_streets_get_no_automatic_midblock_crosswalks() {
        let w = street_world();
        assert!(!crate::walk::legacy_midblock_crossings(&w.roads).is_empty(), "the old rule would have put some here");
        assert!(midblock(&w).is_empty(), "none now: {:?}", midblock(&w));
        assert!(w.walk.crossings.iter().any(|c| c.node.is_some() && c.kind == CrossingKind::Junction), "the junction keeps its crosswalks");
    }

    /// An older save loses its automatic mid-block zebras once, keeping
    /// the ones the player set up as placed ones.
    #[test]
    fn an_old_saves_automatic_midblock_crosswalks_go_but_the_players_stay() {
        let mut w = street_world();
        let spots = crate::walk::legacy_midblock_crossings(&w.roads);
        assert!(spots.len() >= 2, "{spots:?}");
        let (sid, t) = spots[0];
        let (a, b) = w.roads.segment_points(sid);
        let (at, dir) = (a.lerp(b, t), (b - a).normalize());
        w.crosswalks.rules.push(crate::junctions::CrossingRule { at, dir, upgrade: CrossingUpgrade::Button, keep_crosswalk: false, anchor: None });
        w.crosswalks.auto_midblock_removed = false;
        w.remove_auto_midblock();
        w.build_walk_graph();
        assert!(w.crosswalks.auto_midblock_removed);
        assert!(w.events.iter().any(|e| matches!(e, SimEvent::AutoCrosswalksRemoved { kept: 1, .. })), "the one-time note");
        let left = midblock(&w);
        assert_eq!(left.len(), 1, "only the player's push button stays: {left:?}");
        assert!(left[0].distance(at) < 1.0);
        assert!(w.walk.crossings.iter().any(|c| c.mid.distance(at) < 1.0 && c.button), "still a push button");
        // Once only.
        w.events.clear();
        w.remove_auto_midblock();
        assert!(w.events.is_empty());
    }

    /// The Crosswalk tool: place, move, take away, undo, with the money.
    #[test]
    fn the_crosswalk_tool_places_moves_removes_and_undoes() {
        let mut w = street_world();
        let cash = w.economy.treasury;
        let at = w.place_crosswalk(Vec2::new(150.0, 3.0), CrossingUpgrade::None).expect("placed");
        assert!(at.distance(Vec2::new(150.0, 0.0)) < 0.5, "on the centre line: {at:?}");
        assert_eq!(midblock(&w).len(), 1);
        assert!((cash - w.economy.treasury - ZEBRA_COST).abs() < 1.0, "paid for");
        assert!(w.place_crosswalk(Vec2::new(155.0, 0.0), CrossingUpgrade::None).is_err(), "not on top of another");
        assert!(w.place_crosswalk(Vec2::new(4.0, 0.0), CrossingUpgrade::None).is_err(), "not at the junction");
        let to = w.move_crosswalk(at, Vec2::new(-150.0, 0.0)).expect("moved");
        assert!(midblock(&w)[0].distance(to) < 1.0);
        w.undo_crosswalk().expect("undo the move");
        assert!(midblock(&w)[0].distance(at) < 1.0, "back where it was");
        w.remove_crosswalk(at).expect("taken away");
        assert!(midblock(&w).is_empty());
        w.undo_crosswalk().expect("undo the removal");
        assert_eq!(midblock(&w).len(), 1);
        // A push button: its light.
        let b = w.place_crosswalk(Vec2::new(-200.0, 0.0), CrossingUpgrade::Button).expect("a button");
        assert!(w.walk.crossings.iter().any(|c| c.mid.distance(b) < 1.0 && c.button));
        assert!((cash - w.economy.treasury - 2.0 * ZEBRA_COST - CrossingUpgrade::Button.cost()).abs() < 1.0);
        w.undo_crosswalk().expect("undo the button");
        assert!((cash - w.economy.treasury - ZEBRA_COST).abs() < 1.0, "its money back");
    }

    /// The review's cases: a footbridge placed, moved under the same checks
    /// and price as placing, and an undo that takes back only its own step.
    #[test]
    fn a_footbridge_is_placed_and_moved_under_the_same_checks_and_undo_keeps_other_edits() {
        let mut w = street_world();
        let cash = w.economy.treasury;
        let price = ZEBRA_COST + CrossingUpgrade::Footbridge.cost();
        let a = w.place_crosswalk(Vec2::new(-150.0, 0.0), CrossingUpgrade::Footbridge).expect("a footbridge");
        assert_eq!(w.walk.footbridges.len(), 1, "built");
        assert!((cash - w.economy.treasury - price).abs() < 1.0, "paid for");
        let b = w.place_crosswalk(Vec2::new(150.0, 0.0), CrossingUpgrade::Footbridge).expect("a second footbridge");
        assert_eq!(w.walk.footbridges.len(), 2);
        // A street running beside the main one, 12 m off: a footbridge on
        // it stands in the way of one on the main street close by (their
        // stairs share the strip between), wherever its middle is.
        w.add_road(&[Vec2::new(-300.0, 12.0), Vec2::new(-60.0, 12.0)], 1, 1);
        let first = a;
        let mut refused = 0;
        for x in (-200..-100).step_by(5) {
            let to = Vec2::new(x as f32, 12.0);
            let Ok((spot, dir)) = w.crosswalk_spot(to) else { continue };
            if w.crossing_too_close(spot, dir, None) {
                continue;
            }
            // Wherever placing one is refused, moving one there is refused
            // too (and the moved one stays, unpaid); where placing is fine,
            // moving costs as placing, less the old one's parts.
            let placed = w.place_crosswalk(to, CrossingUpgrade::Footbridge);
            if placed.is_ok() {
                w.undo_crosswalk().expect("undo the trial");
            }
            let before = w.economy.treasury;
            let moved = w.move_crosswalk(b, to);
            assert_eq!(placed.is_err(), moved.is_err(), "at {to}: place {placed:?} move {moved:?}");
            if let Ok(at) = moved {
                assert!((before - w.economy.treasury - (price - CrossingUpgrade::Footbridge.cost() * 0.5)).abs() < 1.0, "moving costs as placing, less the old parts");
                assert!(w.walk.footbridges.iter().any(|f| w.walk.crossings[f.crossing as usize].mid.distance(at) < 2.0));
                w.undo_crosswalk().expect("undo the move");
                assert!((before - w.economy.treasury).abs() < 1.0, "its money back");
            } else {
                refused += 1;
                assert!(w.walk.footbridges.iter().any(|f| w.walk.crossings[f.crossing as usize].mid.distance(b) < 2.0), "still where it was");
                assert!((before - w.economy.treasury).abs() < 1.0, "nothing paid");
            }
        }
        assert!(refused > 0, "a spot on the street beside where the first footbridge's stairs are in the way");
        assert!(w.crosswalks.placed_near(first, 1.0).is_some());
        assert_eq!(w.walk.footbridges.len(), 2);
        // An edit elsewhere after the tool's last step (here a rule set the
        // way the Intersection editor sets one) survives its undo.
        let c = w.place_crosswalk(Vec2::new(60.0, 0.0), CrossingUpgrade::None).expect("a zebra");
        let other = (Vec2::new(0.0, 12.0), Vec2::Y);
        w.crosswalks.set(other.0, other.1, CrossingUpgrade::Button);
        w.undo_crosswalk().expect("undo the zebra");
        assert!(w.crosswalks.placed_near(c, 1.0).is_none(), "the zebra is gone");
        assert!(w.crosswalks.find(other.0, other.1).is_some_and(|r| r.upgrade == CrossingUpgrade::Button), "the other edit stays");
        assert!(w.crosswalks.placed_near(a, 1.0).is_some() && w.crosswalks.placed_near(b, 1.0).is_some());
    }
}
