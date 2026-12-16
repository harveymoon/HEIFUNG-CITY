//! [r26-lanepaths] Lane paths: which streets each lane arriving at a
//! junction may drive into, one path per lane and exit street (the U-turn
//! is the path back into the lane's own street). Harvey's flag of
//! 2026-12-02: with three arrow bits per lane a U-turn could not be told
//! from the left turn, nor two left exits apart; taking the left off the
//! left lane handed it to the right lane; and nothing stopped a right lane
//! turning left across a left lane going straight on.
//!
//! An approach the player has set by paths (`Approach::paths`) drives by
//! them: a connector is permitted when its lane's path into the
//! connector's exit street is on (a U-turn also needs the junction's
//! signals, as before). The painted arrows follow from the paths that are
//! on. An exit no lane has a path to is banned from that approach; it is
//! never handed to another lane. Paths are saved with the junction's
//! settings (`LaneMoves::Paths`, by the direction each exit street leaves
//! the junction) and found again after a rebuild; saves from before keep
//! their arrows exactly as they were.
//!
//! Lanes never cross: a lane may not take a path that runs to the right of
//! a path of a lane to its right (exits ranked leftmost first, the U-turn
//! the leftmost of all), so a right lane turns left only if every lane
//! left of it turns left (or U-turns) only. The automatic arrows keep the
//! same order (`arrows_cross`).

use super::*;
use crate::junctions::LaneMoves;

/// One path out of a lane arriving at a junction: into one exit street.
#[derive(Clone, Debug)]
pub struct LanePath {
    /// The exit street (the lane's own for a U-turn).
    pub exit: SegmentId,
    pub uturn: bool,
    /// -1 left, 0 straight on, 1 right (a U-turn counts as left).
    pub turn: i8,
    /// The exit's place in the approach's exits, leftmost (the U-turn) first.
    pub rank: usize,
    /// The path is on (a U-turn: by its path or arrows, whatever the
    /// signals do now).
    pub on: bool,
    /// The connectors it drives on (one per lane of the exit it reaches).
    pub connectors: Vec<LaneId>,
}

/// The first pair of lanes (left one first) whose paths cross, given each
/// lane's ranks (exits ranked leftmost first), or None.
pub fn ranks_cross(ranks: &[Vec<usize>]) -> Option<(usize, usize)> {
    for i in 0..ranks.len() {
        let Some(&hi) = ranks[i].iter().max() else { continue };
        for (j, r) in ranks.iter().enumerate().skip(i + 1) {
            if r.iter().min().is_some_and(|&lo| lo < hi) {
                return Some((i, j));
            }
        }
    }
    None
}

/// [`ranks_cross`] for arrow bits (left, straight, right in that order).
pub fn arrows_cross(arrows: &[u8]) -> Option<(usize, usize)> {
    let ranks: Vec<Vec<usize>> = arrows.iter().map(|&a| [LEFT, STRAIGHT, RIGHT].iter().enumerate().filter(|(_, b)| a & **b != 0).map(|(k, _)| k).collect()).collect();
    ranks_cross(&ranks)
}

/// The unit direction exit street `seg` leaves the junction at `node` in
/// (from its end nearest the junction, for a merged group's far node too).
pub fn exit_dir(roads: &RoadNetwork, seg: SegmentId, node: NodeId) -> Vec2 {
    let Some(s) = roads.segments.get(seg.0 as usize) else { return Vec2::ZERO };
    if s.a == node || s.b == node {
        return roads.away_dir(seg, node);
    }
    let p = roads.node(node).pos;
    let (a, b) = roads.segment_points(seg);
    (if a.distance(p) < b.distance(p) { b - a } else { a - b }).normalize_or_zero()
}

/// "turns left", "goes straight on", ... for a path.
pub fn path_verb(turn: i8, uturn: bool) -> &'static str {
    match (uturn, turn) {
        (true, _) => "makes a U-turn",
        (_, t) if t < 0 => "turns left",
        (_, 0) => "goes straight on",
        _ => "turns right",
    }
}

impl LaneNetwork {
    /// The street a connector leads into.
    pub fn exit_segment(&self, c: LaneId) -> Option<SegmentId> {
        let out = *self.lanes.get(c as usize)?.next.first()?;
        match self.lanes[out as usize].kind {
            LaneKind::Road { segment, .. } => Some(segment),
            _ => None,
        }
    }

    /// The exits of approach `ai`, leftmost first (the U-turn first of
    /// all): (street, U-turn, turn).
    pub fn approach_exits(&self, ai: usize) -> Vec<(SegmentId, bool, i8)> {
        let Some(ap) = self.approaches.get(ai) else { return Vec::new() };
        let Some(&first) = ap.lanes.first() else { return Vec::new() };
        let d_in = self.lanes[first as usize].end_dir();
        let mut exits: Vec<(SegmentId, bool, i8, f32)> = Vec::new();
        for &l in &ap.lanes {
            for &c in &self.lanes[l as usize].next {
                let Some(seg) = self.exit_segment(c) else { continue };
                if exits.iter().any(|e| e.0 == seg) {
                    continue;
                }
                let con = &self.lanes[c as usize];
                let uturn = con.uturn || seg == ap.segment;
                let out = con.next[0];
                let d_out = self.lanes[out as usize].start_dir();
                let angle = if uturn { -10.0 } else { d_in.perp_dot(d_out).atan2(d_in.dot(d_out)) };
                exits.push((seg, uturn, if uturn { -1 } else { con.turn }, angle));
            }
        }
        exits.sort_by(|a, b| a.3.total_cmp(&b.3).then(a.0.cmp(&b.0)));
        exits.into_iter().map(|(s, u, t, _)| (s, u, t)).collect()
    }

    /// The paths out of lane `k` (leftmost 0) of approach `ai`, leftmost first.
    pub fn lane_paths(&self, ai: usize, k: usize) -> Vec<LanePath> {
        let Some(ap) = self.approaches.get(ai) else { return Vec::new() };
        let Some(&l) = ap.lanes.get(k) else { return Vec::new() };
        let lane = &self.lanes[l as usize];
        let mut out = Vec::new();
        for (rank, (exit, uturn, turn)) in self.approach_exits(ai).into_iter().enumerate() {
            let connectors: Vec<LaneId> = lane.next.iter().copied().filter(|&c| self.exit_segment(c) == Some(exit)).collect();
            if connectors.is_empty() {
                continue;
            }
            let on = match &ap.paths {
                Some(p) => p.get(k).is_some_and(|s| s.contains(&exit)),
                None if uturn => lane.arrows & LEFT != 0 && connectors.iter().any(|&c| self.lanes[c as usize].uturn),
                None => connectors.iter().any(|&c| self.lanes[c as usize].permitted),
            };
            out.push(LanePath { exit, uturn, turn, rank, on, connectors });
        }
        out
    }

    /// The exits each lane of approach `ai` has a path to now, leftmost
    /// lane first (from its arrows where the player has set no paths).
    pub fn current_paths(&self, ai: usize) -> Vec<Vec<SegmentId>> {
        let n = self.approaches.get(ai).map_or(0, |a| a.lanes.len());
        (0..n).map(|k| self.lane_paths(ai, k).into_iter().filter(|p| p.on).map(|p| p.exit).collect()).collect()
    }

    /// [r38-traffic] The junction's shape offers a left into another street
    /// from approach `ai` at all (permitted or not). A U-turn alone is no
    /// left: where there is no street to the left, nothing can be banned.
    pub fn left_possible(&self, ai: usize) -> bool {
        self.approach_exits(ai).iter().any(|&(_, uturn, turn)| !uturn && turn < 0)
    }

    /// [r38-traffic] No one may turn left from approach `ai`, though the
    /// junction offers it: no lane has a left path on (U-turns aside). The one
    /// answer, whether a ban, arrows or paths closed it.
    pub fn lefts_closed(&self, ai: usize) -> bool {
        self.left_possible(ai) && (0..self.approaches[ai].lanes.len()).all(|k| self.lane_paths(ai, k).iter().all(|p| !p.on || p.uturn || p.turn >= 0))
    }

    /// The first two lanes (left one first) of approach `ai` whose `paths`
    /// would cross.
    pub fn paths_cross(&self, ai: usize, paths: &[Vec<SegmentId>]) -> Option<(usize, usize)> {
        let exits = self.approach_exits(ai);
        let ranks: Vec<Vec<usize>> = paths.iter().map(|p| p.iter().filter_map(|s| exits.iter().position(|e| e.0 == *s)).collect()).collect();
        ranks_cross(&ranks)
    }

    /// Put approach `ai`'s paths on its lanes: the arrows from the paths
    /// that are on, and which connectors are permitted. True when anything
    /// changed.
    pub(super) fn apply_paths(&mut self, ai: usize) -> bool {
        let Some(ap) = self.approaches.get(ai) else { return false };
        let Some(paths) = ap.paths.clone() else { return false };
        let lanes = ap.lanes.clone();
        let mut arrows = Vec::with_capacity(lanes.len());
        let mut changed = false;
        for (k, &l) in lanes.iter().enumerate() {
            let on = paths.get(k).cloned().unwrap_or_default();
            let mut bits = 0u8;
            let mut uturn_on = false;
            for c in self.lanes[l as usize].next.clone() {
                let allowed = self.exit_segment(c).is_some_and(|s| on.contains(&s));
                let con = &self.lanes[c as usize];
                if allowed && con.uturn {
                    uturn_on = true;
                } else if allowed {
                    bits |= turn_bit(con.turn);
                }
                let permitted = allowed && (!con.uturn || self.uturn_signalled(c));
                changed |= self.lanes[c as usize].permitted != permitted;
                self.lanes[c as usize].permitted = permitted;
            }
            // A lane that only turns back is drawn (and driven) as a left lane.
            if bits == 0 && uturn_on {
                bits = LEFT;
            }
            changed |= self.lanes[l as usize].arrows != bits;
            self.lanes[l as usize].arrows = bits;
            arrows.push(bits);
        }
        if self.approaches[ai].arrows != arrows {
            self.approaches[ai].arrows = arrows;
            changed = true;
        }
        if changed {
            self.arrows_version += 1;
        }
        changed
    }

    /// [r2-traffic] A U-turn connector's junction is signalled (and no ring).
    pub(super) fn uturn_signalled(&self, c: LaneId) -> bool {
        let LaneKind::Connector { node, .. } = self.lanes[c as usize].kind else { return false };
        let signalled = self.node_intersection.get(node.0 as usize).and_then(|&k| self.intersections.get(k)).is_some_and(|i| i.signalized);
        signalled && !self.rings.nodes.contains_key(&node)
    }

    /// The approach and lane index (leftmost 0) of road lane `l`, if it
    /// arrives at a junction with arrows.
    pub fn approach_lane(&self, l: LaneId) -> Option<(usize, usize)> {
        let ai = self.lanes.get(l as usize)?.approach;
        let ap = self.approaches.get(ai as usize)?;
        Some((ai as usize, ap.lanes.iter().position(|&x| x == l)?))
    }
}

impl Traffic {
    /// Set (or with `None` hand back to the automatic arrows) the paths of
    /// the lanes of `segment` arriving at `node`, leftmost lane first: the
    /// exit streets each may drive into (its own street for the U-turn).
    /// Refused when a lane would have no path, a path is not one the lane
    /// has, or two lanes' paths would cross.
    pub fn set_lane_paths(&mut self, roads: &RoadNetwork, segment: SegmentId, node: NodeId, paths: Option<Vec<Vec<SegmentId>>>) -> Result<(), String> {
        let ai = self.net.approaches.iter().position(|a| a.segment == segment && a.node == node).ok_or("that street does not arrive at a junction there")?;
        if self.net.rings.nodes.contains_key(&node) {
            return Err("a roundabout's lanes follow the ring".into());
        }
        let Some(paths) = paths else {
            return self.set_lane_use(roads, segment, node, None);
        };
        let n = self.net.approaches[ai].lanes.len();
        if paths.len() != n {
            return Err(format!("the approach has {n} lanes, {} given", paths.len()));
        }
        for (k, p) in paths.iter().enumerate() {
            if p.is_empty() {
                return Err(format!("lane {} must go somewhere: turn on another of its paths first", k + 1));
            }
            let offered = self.net.lane_paths(ai, k);
            if let Some(s) = p.iter().find(|s| !offered.iter().any(|o| o.exit == **s)) {
                return Err(format!("lane {} has no path into street {}", k + 1, s.0));
            }
        }
        if let Some((i, j)) = self.net.paths_cross(ai, &paths) {
            return Err(format!("lanes {} and {} would cross each other's paths", i + 1, j + 1));
        }
        let mut paths = paths;
        for p in &mut paths {
            p.sort();
            p.dedup();
        }
        let dirs: Vec<Vec<Vec2>> = paths.iter().map(|p| p.iter().map(|&s| exit_dir(roads, s, node)).collect()).collect();
        let exits: Vec<Vec2> = self.net.approach_exits(ai).into_iter().map(|(s, ..)| exit_dir(roads, s, node)).collect();
        self.net.approaches[ai].fixed = true;
        self.net.approaches[ai].paths = Some(paths);
        self.net.apply_paths(ai);
        self.store_lanes(roads, ai, Some(LaneMoves::Paths { paths: dirs, exits: Some(exits) }));
        self.replan_forbidden_turns();
        Ok(())
    }

    /// Put a saved rule's paths (exit directions per lane) on approach
    /// `ai`; Err (why, in words) when they no longer fit: another lane
    /// count, an exit added or taken away (`exits`, when the rule has
    /// them), a path whose exit turned past matching (about 11 degrees), a
    /// lane left with no path.
    pub(super) fn resolve_paths(&mut self, roads: &RoadNetwork, ai: usize, dirs: &[Vec<Vec2>], saved_exits: Option<&[Vec2]>) -> Result<(), &'static str> {
        let ap = &self.net.approaches[ai];
        if self.net.rings.nodes.contains_key(&ap.node) {
            return Err("it is part of a roundabout now");
        }
        if ap.lanes.len() != dirs.len() {
            return Err("the street has another number of lanes there now");
        }
        let node = ap.node;
        let exits: Vec<(SegmentId, Vec2)> = self.net.approach_exits(ai).into_iter().map(|(s, ..)| (s, exit_dir(roads, s, node))).collect();
        let matches = |a: Vec2, b: Vec2| a.dot(b) > 0.98;
        if let Some(saved) = saved_exits {
            let added = exits.iter().any(|(_, e)| !saved.iter().any(|&d| matches(*e, d)));
            let gone = saved.iter().any(|&d| !exits.iter().any(|(_, e)| matches(*e, d)));
            if added || gone || saved.len() != exits.len() {
                return Err("its exits changed");
            }
        }
        let mut paths: Vec<Vec<SegmentId>> = Vec::with_capacity(dirs.len());
        for (k, ds) in dirs.iter().enumerate() {
            let offered: Vec<SegmentId> = self.net.lane_paths(ai, k).into_iter().map(|p| p.exit).collect();
            let mut p: Vec<SegmentId> = Vec::with_capacity(ds.len());
            for d in ds {
                let Some(s) = exits.iter().filter(|(_, e)| matches(*e, *d)).max_by(|a, b| a.1.dot(*d).total_cmp(&b.1.dot(*d))).map(|(s, _)| *s) else {
                    return Err("one of its exits turned");
                };
                if offered.contains(&s) {
                    p.push(s);
                }
            }
            p.sort();
            p.dedup();
            if p.is_empty() {
                return Err("a lane would have nowhere to go");
            }
            paths.push(p);
        }
        self.net.approaches[ai].fixed = true;
        self.net.approaches[ai].paths = Some(paths);
        self.net.apply_paths(ai);
        Ok(())
    }
}
