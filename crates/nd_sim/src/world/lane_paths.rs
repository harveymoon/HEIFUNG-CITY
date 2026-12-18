//! [r26-lanepaths] The Intersection editor's lane paths and its
//! "Footbridge all lanes" button, on the world: a path of one lane turned
//! on or off (`set_lane_path`), a lane given a set of moves from its arrow
//! menu (`set_lane_moves`), both with a message saying what changed (a move
//! nobody makes from that street any more is banned there, never handed to
//! another lane), refused when two lanes' paths would cross; and every
//! crosswalk of a junction upgraded (or put back) in one step
//! (`set_all_crossings`). Paths themselves: `traffic/paths.rs`.

use super::*;
use crate::junctions::CrossingUpgrade;
use crate::traffic::{path_verb, turn_bit, LanePath, LEFT};
use crate::walk::CrossingKind;

/// "turning left", "going straight on", ...
fn gerund(turn: i8, uturn: bool) -> &'static str {
    match (uturn, turn) {
        (true, _) => "making a U-turn",
        (_, t) if t < 0 => "turning left",
        (_, 0) => "going straight on",
        _ => "turning right",
    }
}

impl World {
    fn street_name(&self, seg: SegmentId) -> String {
        self.streets.of(seg).map(|s| s.name.clone()).unwrap_or_else(|| format!("street {}", seg.0))
    }

    /// The approach of junction `k` that street `segment` arrives on.
    fn path_approach(&self, k: usize, segment: SegmentId) -> Result<(NodeId, usize), String> {
        let node = self.traffic.net.intersections.get(k).ok_or("no such junction")?.node;
        if self.traffic.net.rings.nodes.contains_key(&node) {
            return Err("a roundabout's lanes follow the ring".into());
        }
        let ai = self.traffic.net.approaches.iter().position(|a| a.segment == segment && a.node == node).ok_or("no lanes arrive on that street there")?;
        Ok((node, ai))
    }

    /// Why `paths` are refused on approach `ai` (lanes crossing), naming
    /// the two moves, with lane `changed` the one being edited.
    fn crossing_reason(&self, ai: usize, paths: &[Vec<SegmentId>], changed: usize) -> Option<String> {
        let net = &self.traffic.net;
        let (i, j) = net.paths_cross(ai, paths)?;
        let pick = |k: usize, highest: bool| -> Option<LanePath> {
            let on: Vec<LanePath> = net.lane_paths(ai, k).into_iter().filter(|p| paths[k].contains(&p.exit)).collect();
            if highest {
                on.into_iter().max_by_key(|p| p.rank)
            } else {
                on.into_iter().min_by_key(|p| p.rank)
            }
        };
        let (a, b) = (pick(i, true)?, pick(j, false)?);
        let (me, mine, other, theirs) = if changed == j { (j, &b, i, &a) } else { (i, &a, j, &b) };
        let rule = if changed == j { format!("a lane may turn this way only if every lane to its left does too; change lane {} first", other + 1) } else { format!("change lane {} first", other + 1) };
        Some(format!("lane {} {} would cross lane {} {} ({rule})", me + 1, gerund(mine.turn, mine.uturn), other + 1, gerund(theirs.turn, theirs.uturn)))
    }

    /// Put `paths` on approach `ai` and say what changed: moves nobody
    /// makes from that street any more ("no one from X turns left here"),
    /// moves allowed again.
    fn apply_lane_paths(&mut self, ai: usize, node: NodeId, paths: Vec<Vec<SegmentId>>) -> Result<String, String> {
        let net = &self.traffic.net;
        let segment = net.approaches[ai].segment;
        let before = net.current_paths(ai);
        let exits = net.approach_exits(ai);
        let lefts = paths.iter().flatten().any(|s| exits.iter().any(|e| e.0 == *s && e.2 < 0));
        self.traffic.set_lane_paths(&self.roads, segment, node, Some(paths))?;
        // A ban on lefts from this street is lifted only when the player
        // gives a lane a left (or U-turn) path again; otherwise the rule
        // keeps it, so "Automatic arrows for this street" later does not
        // bring lefts back unasked (review of r26).
        let k = self.traffic.net.node_intersection.get(node.0 as usize).copied().unwrap_or(usize::MAX);
        if let (true, Some(inter)) = (lefts, self.traffic.net.intersections.get(k)) {
            let at = self.roads.node(inter.node).pos;
            let dir = crate::traffic::exit_dir(&self.roads, segment, node);
            self.traffic.lift_left_ban(at, dir);
        }
        net_exits_full(&mut self.traffic.net, ai);
        let after = self.traffic.net.current_paths(ai);
        let name = self.street_name(segment);
        let reached = |p: &[Vec<SegmentId>], s: SegmentId| p.iter().any(|l| l.contains(&s));
        let mut said: Vec<String> = Vec::new();
        for &(s, uturn, turn) in &exits {
            let onto = if uturn { String::new() } else { format!(" onto {}", self.street_name(s)) };
            match (reached(&before, s), reached(&after, s)) {
                (true, false) => said.push(format!("no one from {name} {}{onto} here now", path_verb(turn, uturn))),
                (false, true) => said.push(format!("drivers from {name} may {}{onto} again", gerund_plain(turn, uturn))),
                _ => {}
            }
        }
        let lanes: Vec<String> = self.traffic.net.approaches[ai].arrows.iter().map(|&a| crate::traffic::arrows_label(a)).collect();
        let mut msg = format!("{name}: lanes {}", lanes.join(" | "));
        for s in said {
            msg.push_str("; ");
            msg.push_str(&s);
        }
        msg.push('.');
        self.events.push(SimEvent::RoadsChanged);
        Ok(msg)
    }

    /// [r26-lanepaths] Turn one path of lane `lane` (leftmost 0) of street
    /// `segment` at junction `k` on or off (`on: None` flips it): the path
    /// into street `exit` (the lane's own street for its U-turn). Turning
    /// off the last path to an exit bans that move from the street (the
    /// message says so); a path that would cross a path of a lane beside it
    /// is refused, saying why; a lane keeps at least one path.
    pub fn set_lane_path(&mut self, k: usize, segment: SegmentId, lane: usize, exit: SegmentId, on: Option<bool>) -> Result<String, String> {
        let (node, ai) = self.path_approach(k, segment)?;
        let net = &self.traffic.net;
        let n = net.approaches[ai].lanes.len();
        if lane >= n {
            return Err(format!("the street has {n} lanes here"));
        }
        let offered = net.lane_paths(ai, lane);
        let p = offered.iter().find(|p| p.exit == exit).ok_or_else(|| format!("lane {} has no path into {}", lane + 1, self.street_name(exit)))?;
        let mut paths = net.current_paths(ai);
        let now = paths[lane].contains(&exit);
        let want = on.unwrap_or(!now);
        if want == now {
            return Ok(format!("lane {} already {} {}.", lane + 1, if now { "may" } else { "may not" }, gerund_plain(p.turn, p.uturn)));
        }
        if want {
            paths[lane].push(exit);
            if let Some(why) = self.crossing_reason(ai, &paths, lane) {
                return Err(why);
            }
        } else {
            paths[lane].retain(|&s| s != exit);
            if paths[lane].is_empty() {
                return Err(format!("lane {} must go somewhere: turn on another of its paths first", lane + 1));
            }
        }
        self.apply_lane_paths(ai, node, paths)
    }

    /// [r26-lanepaths] Lane `lane` of street `segment` at junction `k` gets
    /// the moves `bits` (`LEFT | STRAIGHT | RIGHT`, the arrow menu's
    /// choice): every path of those turns on, the others off (its U-turn
    /// stays as it was while it keeps a left). The other lanes are left
    /// alone: a move no lane has any more is banned from the street.
    pub fn set_lane_moves(&mut self, k: usize, segment: SegmentId, lane: usize, bits: u8) -> Result<String, String> {
        let (node, ai) = self.path_approach(k, segment)?;
        let net = &self.traffic.net;
        let n = net.approaches[ai].lanes.len();
        if lane >= n {
            return Err(format!("the street has {n} lanes here"));
        }
        let mut paths = net.current_paths(ai);
        let offered = net.lane_paths(ai, lane);
        let mine: Vec<SegmentId> = offered.iter().filter(|p| if p.uturn { bits & LEFT != 0 && paths[lane].contains(&p.exit) } else { bits & turn_bit(p.turn) != 0 }).map(|p| p.exit).collect();
        if mine.is_empty() {
            return Err(format!("lane {} has no such move here", lane + 1));
        }
        paths[lane] = mine;
        if let Some(why) = self.crossing_reason(ai, &paths, lane) {
            return Err(why);
        }
        self.apply_lane_paths(ai, node, paths)
    }

    /// [r38-traffic] The approaches of junction `k` set by paths that could
    /// turn left: their street's direction, whether their paths close the
    /// left, and which approach.
    pub(super) fn path_lefts(&self, k: usize) -> Vec<(Vec2, bool, usize)> {
        let net = &self.traffic.net;
        let Some(node) = net.intersections.get(k).map(|i| i.node) else { return Vec::new() };
        let dirs = net.approach_dirs(&self.roads, k);
        net.approaches
            .iter()
            .enumerate()
            .filter(|(ai, a)| a.node == node && a.paths.is_some() && net.left_possible(*ai))
            .filter_map(|(ai, a)| Some((dirs.iter().find(|(s, _)| *s == a.segment)?.1, net.lefts_closed(ai), ai)))
            .collect()
    }

    /// [r26-lanepaths] The player's left ban on approaches set by paths
    /// (`true`: closed): they lose their left paths (and U-turns), or get
    /// their leftmost left back on their left lane.
    pub(super) fn close_or_open_lefts(&mut self, change: &[(usize, bool)]) {
        for &(ai, close) in change {
            let net = &self.traffic.net;
            let (segment, node) = (net.approaches[ai].segment, net.approaches[ai].node);
            let mut paths = net.current_paths(ai);
            if close {
                let lefts: Vec<SegmentId> = net.approach_exits(ai).into_iter().filter(|e| e.2 < 0).map(|e| e.0).collect();
                for p in &mut paths {
                    p.retain(|s| !lefts.contains(s));
                }
                if paths.iter().any(|p| p.is_empty()) {
                    let _ = self.traffic.set_lane_use(&self.roads, segment, node, None);
                    continue;
                }
            } else {
                let first = net.lane_paths(ai, 0).into_iter().find(|p| p.turn < 0 && !p.uturn).map(|p| p.exit);
                match first {
                    Some(s) if !paths[0].contains(&s) => paths[0].push(s),
                    _ => continue,
                }
                if net.paths_cross(ai, &paths).is_some() {
                    continue;
                }
            }
            let _ = self.traffic.set_lane_paths(&self.roads, segment, node, Some(paths));
            net_exits_full(&mut self.traffic.net, ai);
        }
    }

    /// [r26-lanepaths] Every crosswalk of the junction at `at` gets
    /// `upgrade` in one step ("Footbridge all lanes"; `None` puts them all
    /// back to plain crosswalks): one bill for all of them, each under the
    /// rules of a single one (a footbridge where it would stand in another's
    /// way is left out and named; a push button not where the signals give
    /// walk lights). The money is checked crossing by crossing after that
    /// filter, so one left out is never charged for or counted against the
    /// treasury. The step can be taken back whole (`undo_all_crossings`).
    /// Returns what was done.
    pub fn set_all_crossings(&mut self, at: Vec2, upgrade: CrossingUpgrade) -> Result<String, String> {
        let v = self.intersection_view(at).ok_or("no junction there")?;
        if v.node.is_none() {
            return Err("not a junction".into());
        }
        let todo: Vec<CrossingView> = v.crossings.iter().filter(|c| c.upgrade != upgrade && c.kind != CrossingKind::Jay).filter(|c| !(upgrade == CrossingUpgrade::Button && c.signalised)).cloned().collect();
        if todo.is_empty() {
            return Ok(format!("every crosswalk here is already {}.", upgrade_word(upgrade)));
        }
        let each = upgrade.cost();
        let mut done = 0usize;
        let mut short = 0usize;
        let mut skipped: Vec<String> = Vec::new();
        let mut was: Vec<(Vec2, Vec2, CrossingUpgrade)> = Vec::new();
        for c in &todo {
            // The walk graph's index of this crossing now (it is laid again after each).
            let Some(k) = self.crosswalk_at(c.mid, 2.5) else { continue };
            if upgrade == CrossingUpgrade::Footbridge {
                // [r40-junction] No room for one (`footbridge_plan`) is a
                // reason to skip it too.
                let why = match self.walk.footbridge_plan(k, &self.roads) {
                    Some((top, stairs)) => self.footbridge_clash(k, top, &stairs),
                    None => Some("no room for a footbridge here: no pavement beside the street for its stairs".to_string()),
                };
                if let Some(e) = why {
                    let street = self.roads.nearest_where(c.mid, |s| s.is_street()).and_then(|(sid, ..)| self.streets.of(sid).map(|s| s.name.clone())).unwrap_or_else(|| "a street".into());
                    skipped.push(format!("across {street}: {e}"));
                    continue;
                }
            }
            if each > 0.0 && self.economy.treasury < (done + 1) as f32 * each {
                short += 1;
                continue;
            }
            self.crosswalks.set(c.mid, c.dir, upgrade);
            self.rebuild_walk();
            was.push((c.mid, c.dir, c.upgrade));
            done += 1;
        }
        let paid = done as f32 * each;
        if paid > 0.0 {
            self.economy.debit_item(Flow::Construction, paid, Item::Named(format!("{}s", upgrade.label())));
        }
        if done > 0 {
            self.crosswalks.undo = Some(crate::junctions::CrossingsUndo { at: v.at, was, paid, label: upgrade.label().to_string() });
            self.peds.buttons.clear();
            self.refresh_crossings_now();
            self.events.push(SimEvent::RoadsChanged);
        }
        let mut msg = format!("{done} crosswalk{} now {}", if done == 1 { "" } else { "s" }, upgrade_word(upgrade));
        if paid > 0.0 {
            msg.push_str(&format!(" for {paid:.0}"));
        }
        if !skipped.is_empty() {
            msg.push_str(&format!("; left as they were: {}", skipped.join("; ")));
        }
        if short > 0 {
            msg.push_str(&format!("; not enough money for {short} more ({each:.0} each)"));
        }
        msg.push('.');
        if done == 0 {
            return Err(msg);
        }
        Ok(msg)
    }

    /// [r26-lanepaths] Take back the last "Footbridge all lanes" (or
    /// "Crosswalks back on all arms") as one step: every crossing it
    /// changed goes back to what it was and its bill is refunded. Only
    /// while it is the newest step (a change to the plan clears it, so
    /// Ctrl+Z undoes the newest thing first); a crossing that is gone by
    /// then is skipped.
    pub fn undo_all_crossings(&mut self) -> Result<String, String> {
        let u = self.crosswalks.undo.take().ok_or("nothing to undo here")?;
        let mut back = 0usize;
        for &(mid, dir, upgrade) in &u.was {
            if self.crosswalk_at(mid, 2.5).is_some() {
                self.crosswalks.set(mid, dir, upgrade);
                back += 1;
            }
        }
        self.rebuild_walk();
        if u.paid > 0.0 {
            self.economy.credit_item(Flow::Construction, u.paid, Item::Named(format!("{}s", u.label)));
        }
        self.peds.buttons.clear();
        self.refresh_crossings_now();
        self.events.push(SimEvent::RoadsChanged);
        let mut msg = format!("undone: {back} crosswalk{} as they were", if back == 1 { "" } else { "s" });
        if u.paid > 0.0 {
            msg.push_str(&format!(", {:.0} refunded", u.paid));
        }
        msg.push('.');
        Ok(msg)
    }

    /// The junction the pending crossings undo is for, if any.
    pub fn crossings_undo_at(&self) -> Option<Vec2> {
        self.crosswalks.undo.as_ref().map(|u| u.at)
    }
}

/// After paths are set the approach offers every move its lanes have
/// (a banned left lives in the paths now).
fn net_exits_full(net: &mut crate::traffic::LaneNetwork, ai: usize) {
    let lanes = net.approaches[ai].lanes.clone();
    net.approaches[ai].exits = net.exits_of(&lanes);
}

fn gerund_plain(turn: i8, uturn: bool) -> &'static str {
    match (uturn, turn) {
        (true, _) => "make a U-turn",
        (_, t) if t < 0 => "turn left",
        (_, 0) => "go straight on",
        _ => "turn right",
    }
}

fn upgrade_word(u: CrossingUpgrade) -> &'static str {
    match u {
        CrossingUpgrade::None => "plain crosswalks",
        CrossingUpgrade::Button => "push-button crossings",
        CrossingUpgrade::Footbridge => "footbridges",
        CrossingUpgrade::Removed => "removed",
    }
}
