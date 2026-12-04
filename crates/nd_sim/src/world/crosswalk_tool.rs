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

    fn crosswalk_snapshot(&self, paid: f32, label: &str) -> CrosswalkToolUndo {
        CrosswalkToolUndo { placed: self.crosswalks.placed.clone(), rules: self.crosswalks.rules.clone(), paid, label: label.to_string() }
    }

    fn crosswalks_changed(&mut self) {
        self.rebuild_walk();
        self.peds.buttons.clear();
        self.refresh_crossings_now();
        self.events.push(SimEvent::RoadsChanged);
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
        let undo = self.crosswalk_snapshot(cost, kind_label(kind));
        self.crosswalks.placed.push(PlacedCrossing { at, dir });
        self.crosswalks.set(at, dir, kind);
        self.crosswalks_changed();
        // A footbridge that would stand in another's way: not built.
        if kind == CrossingUpgrade::Footbridge {
            let clash = self.crosswalk_at(at, 2.5).and_then(|k| {
                let (top, stairs) = self.walk.footbridge_plan(k, &self.roads)?;
                self.footbridge_clash(k, top, &stairs)
            });
            if let Some(e) = clash {
                self.crosswalks.placed = undo.placed;
                self.crosswalks.rules = undo.rules;
                self.crosswalks_changed();
                return Err(e);
            }
        }
        self.economy.debit_item(Flow::Construction, cost, Item::Named("crosswalks".into()));
        self.crosswalks.tool_undo = Some(undo);
        Ok(at)
    }

    /// [r27-crossings] Move the placed crosswalk near `from` to the street
    /// at `to`, keeping its kind. Free (the paint and the parts move).
    pub fn move_crosswalk(&mut self, from: Vec2, to: Vec2) -> Result<Vec2, String> {
        let i = self.crosswalks.placed_near(from, PICK_M).ok_or("no placed crosswalk here")?;
        let old = self.crosswalks.placed[i];
        let kind = self.crosswalks.find(old.at, old.dir).map_or(CrossingUpgrade::None, |r| r.upgrade);
        let (at, dir) = self.crosswalk_spot(to)?;
        if self.crossing_too_close(at, dir, Some(old.at)) {
            return Err("there is a crossing over this street just here".into());
        }
        let undo = self.crosswalk_snapshot(0.0, "move");
        self.crosswalks.set(old.at, old.dir, CrossingUpgrade::None);
        self.crosswalks.placed[i] = PlacedCrossing { at, dir };
        self.crosswalks.set(at, dir, kind);
        self.crosswalks_changed();
        self.crosswalks.tool_undo = Some(undo);
        Ok(at)
    }

    /// [r27-crossings] Take away the placed crosswalk near `p` (half its
    /// price back for a footbridge or a push button; paint is not refunded).
    pub fn remove_crosswalk(&mut self, p: Vec2) -> Result<(), String> {
        let i = self.crosswalks.placed_near(p, PICK_M).ok_or("no placed crosswalk here (a junction's crosswalks are set in the Intersection editor)")?;
        let old = self.crosswalks.placed[i];
        let kind = self.crosswalks.find(old.at, old.dir).map_or(CrossingUpgrade::None, |r| r.upgrade);
        let back = kind.cost() * 0.5;
        let undo = self.crosswalk_snapshot(-back, "removal");
        self.crosswalks.placed.remove(i);
        self.crosswalks.set(old.at, old.dir, CrossingUpgrade::None);
        self.crosswalks_changed();
        if back > 0.0 {
            self.economy.credit_item(Flow::Construction, back, Item::Named("crosswalks".into()));
        }
        self.crosswalks.tool_undo = Some(undo);
        Ok(())
    }

    /// [r27-crossings] Take back the Crosswalk tool's last step (its money
    /// too).
    pub fn undo_crosswalk(&mut self) -> Result<String, String> {
        let u = self.crosswalks.tool_undo.take().ok_or("nothing to undo")?;
        self.crosswalks.placed = u.placed;
        self.crosswalks.rules = u.rules;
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
}
