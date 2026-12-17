//! [tools] The player's junction settings on the lane network
//! (`crate::junctions::JunctionSettings`): applied after every rebuild of the
//! lanes, found again by the junction's position and the directions its
//! streets leave it in.
//!
//! - Signals: forced on (where two phases can run) or off; otherwise the
//!   junction's shape decides.
//! - Greens: each phase runs the longest green set for its approaches.
//! - The protected left arrow: as demand calls it, always, or never, and
//!   its length.
//! - No left turn from an approach: its left movement is taken out of what
//!   the junction offers there, so its lane arrows lose it and routes
//!   never use its left-turn connectors.
//! - [r38-traffic] The lanes of an approach, by arrows or by paths
//!   (`JunctionSettings::lanes`): after the rest, where they still fit.

use super::*;
use crate::junctions::{JunctionSettings, LaneMoves, SignalMode, ARM_REACH};

/// How far a rule's anchor may be from its junction and still apply.
pub const RULE_REACH: f32 = 1.5;

impl LaneNetwork {
    /// The intersection at (or within `RULE_REACH` of) `at`.
    pub fn intersection_at(&self, roads: &RoadNetwork, at: Vec2) -> Option<usize> {
        self.intersections
            .iter()
            .enumerate()
            .filter_map(|(k, i)| roads.nodes.get(i.node.0 as usize).map(|n| (k, n.pos.distance(at))))
            .filter(|&(_, d)| d < RULE_REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| k)
    }

    /// The unit direction each approach's street leaves its junction in,
    /// as the junction lists them (`Intersection::approaches` order: the
    /// node's alive streets).
    pub fn approach_dirs(&self, roads: &RoadNetwork, k: usize) -> Vec<(SegmentId, Vec2)> {
        let Some(inter) = self.intersections.get(k) else { return Vec::new() };
        // [r30-junctions] An arm taken into the junction stands for the
        // street arriving in its place.
        roads.streets_at(inter.node).map(|s| (self.lanes_of(s), roads.away_dir(s, inter.node))).collect()
    }

    /// [r23-roads] (GAP-6) Priority by road class at every junction: where
    /// two or more streets of the biggest class there meet smaller ones,
    /// the big road is the main road and the others give way; equal
    /// roads (and roundabouts) stay first come, first served. At most two
    /// approaches are the main road, the pair most nearly straight across
    /// (`main_pair`): two crossing main roads never both have priority.
    pub fn assign_controls(&mut self, roads: &RoadNetwork) {
        // The approaches of each node, found once (not a scan of every
        // approach per junction).
        let mut at: HashMap<NodeId, Vec<usize>> = HashMap::new();
        for (ai, a) in self.approaches.iter().enumerate() {
            at.entry(a.node).or_default().push(ai);
        }
        for k in 0..self.intersections.len() {
            let aps = at.get(&self.intersections[k].node).map_or(&[][..], |v| &v[..]);
            self.assign_controls_with(roads, k, aps);
        }
    }

    /// [`Self::assign_controls`] for intersection `k`.
    pub fn assign_controls_at(&mut self, roads: &RoadNetwork, k: usize) {
        let node = self.intersections[k].node;
        let aps: Vec<usize> = (0..self.approaches.len()).filter(|&ai| self.approaches[ai].node == node).collect();
        self.assign_controls_with(roads, k, &aps);
    }

    /// [`Self::assign_controls_at`] given the junction's approaches.
    fn assign_controls_with(&mut self, roads: &RoadNetwork, k: usize, aps: &[usize]) {
        let node = self.intersections[k].node;
        let ring = self.rings.nodes.contains_key(&node);
        let ranks: Vec<(SegmentId, u8)> = roads.streets_at(node).map(|s| (s, road_rank(roads, s))).collect();
        let top = ranks.iter().map(|r| r.1).max().unwrap_or(0);
        let main = ranks.iter().filter(|r| r.1 == top).count();
        let ruled = !ring && self.intersections[k].approaches >= 3 && main >= 2 && main < ranks.len();
        let majors = if ruled { main_pair(&ranks.iter().filter(|r| r.1 == top).map(|&(s, _)| (s, roads.away_dir(s, node))).collect::<Vec<_>>()) } else { Vec::new() };
        let majors: Vec<SegmentId> = majors.into_iter().map(|s| self.lanes_of(s)).collect();
        for &ai in aps {
            let ap = &mut self.approaches[ai];
            ap.control = if !ruled {
                Control::Open
            } else if majors.contains(&ap.segment) {
                Control::Major
            } else {
                Control::GiveWay
            };
        }
    }

    /// [r23-roads] The control of the approach a road lane belongs to.
    pub fn control_of(&self, lane: &Lane) -> Control {
        self.approaches.get(lane.approach as usize).map_or(Control::Open, |a| a.control)
    }
}

/// [r23-roads] (GAP-6) Which of these approaches (street, direction away
/// from the junction) are the main road: all of them when two or fewer,
/// else the pair most nearly straight across from each other.
fn main_pair(arms: &[(SegmentId, Vec2)]) -> Vec<SegmentId> {
    if arms.len() <= 2 {
        return arms.iter().map(|a| a.0).collect();
    }
    let mut best = (f32::INFINITY, 0, 1);
    for i in 0..arms.len() {
        for j in i + 1..arms.len() {
            let d = arms[i].1.dot(arms[j].1);
            if d < best.0 {
                best = (d, i, j);
            }
        }
    }
    vec![arms[best.1].0, arms[best.2].0]
}

impl Traffic {
    /// The player's rule for the junction at `at`, if any.
    pub fn junction_rule(&self, at: Vec2) -> Option<&JunctionSettings> {
        self.junctions.iter().find(|r| r.at.distance(at) < RULE_REACH)
    }

    /// Set (or with a default rule, clear) the rule of a junction and apply
    /// it at once. The lanes keep their ids: only signals, greens and
    /// which connectors are permitted change. The lanes of its approaches
    /// stay as they are set (`set_lane_use`, `set_lane_paths`).
    pub fn set_junction_rule(&mut self, roads: &RoadNetwork, mut rule: JunctionSettings) {
        rule.lanes = self.junction_rule(rule.at).map(|r| r.lanes.clone()).unwrap_or_default();
        self.junctions.retain(|r| r.at.distance(rule.at) >= RULE_REACH);
        if !rule.is_default() {
            self.junctions.push(rule.clone());
        }
        self.refresh_arms(roads);
        if let Some(k) = self.net.intersection_at(roads, rule.at) {
            rule.arms = arms_of(roads, self.net.intersections[k].node);
            let was = self.net.intersections[k].signalized;
            let node = self.net.intersections[k].node;
            let controls = |net: &LaneNetwork| net.approaches.iter().filter(|a| a.node == node).map(|a| a.control).collect::<Vec<_>>();
            let had = controls(&self.net);
            self.reset_junction(roads, k);
            self.apply_rule(roads, k, &rule);
            // The player's own arrows go back on where they still fit.
            self.apply_lanes(roads);
            self.net.apply_signals();
            // [r2-traffic] Signals off closes the junction's U-turns (and
            // on opens them); cars routed through a closed one plan again.
            if self.net.refresh_uturns() {
                self.replan_forbidden_turns();
            }
            // [fix/roads-tools] Signals switched on or off: the heads and
            // poles are drawn again (a timing change redraws nothing).
            // [r23-roads] (GAP-6) So do new give-way and stop signs.
            if self.net.intersections[k].signalized != was || controls(&self.net) != had {
                self.net.signals_version += 1;
            }
        }
    }

    /// Back to what the rebuild made: signals by shape, default greens and
    /// arrow, every movement offered.
    fn reset_junction(&mut self, roads: &RoadNetwork, k: usize) {
        let node = self.net.intersections[k].node;
        let (approaches, two_way, phases) = {
            let inter = &self.net.intersections[k];
            let streets: Vec<SegmentId> = roads.streets_at(node).collect();
            let two_way = streets.iter().filter(|&&s| roads.segment(s).lanes_fwd > 0 && roads.segment(s).lanes_bwd > 0).count();
            (inter.approaches, two_way, inter.phases.len())
        };
        let ring = self.net.rings.nodes.contains_key(&node);
        let inter = &mut self.net.intersections[k];
        inter.signalized = !ring && default_signalized(approaches, two_way, phases);
        inter.greens = vec![GREEN_SECONDS; phases];
        inter.arrow_mode = Default::default();
        inter.arrow_len = ARROW_SECONDS;
        inter.ruled = false;
        self.net.assign_controls_at(roads, k);
        // Every movement back: exits from the connectors there are.
        for ai in 0..self.net.approaches.len() {
            if self.net.approaches[ai].node != node {
                continue;
            }
            let lanes = self.net.approaches[ai].lanes.clone();
            let exits = self.net.exits_of(&lanes);
            if exits != self.net.approaches[ai].exits {
                self.net.approaches[ai].exits = exits;
                self.net.approaches[ai].fixed = false;
                self.net.approaches[ai].paths = None;
                let a = default_arrows(lanes.len(), exits, None, None);
                // Force the connectors to follow even if the arrows match.
                self.net.approaches[ai].arrows.clear();
                self.net.set_arrows(ai, a);
            }
        }
    }

    /// Apply one rule to intersection `k`.
    fn apply_rule(&mut self, roads: &RoadNetwork, k: usize, rule: &JunctionSettings) {
        let dirs = self.net.approach_dirs(roads, k);
        let node = self.net.intersections[k].node;
        {
            let inter = &mut self.net.intersections[k];
            match rule.signal {
                SignalMode::Auto => {}
                SignalMode::Signals => {
                    inter.signalized = inter.phases.len() >= 2;
                    inter.ruled = true;
                }
                SignalMode::Unsignalised => {
                    inter.signalized = false;
                    inter.ruled = true;
                }
            }
            let greens: Vec<f32> = inter
                .phases
                .iter()
                .map(|g| g.iter().filter_map(|&ap| dirs.get(ap).and_then(|(_, d)| rule.green_for(*d))).fold(0.0, f32::max))
                .map(|g| if g > 0.0 { g } else { GREEN_SECONDS })
                .collect();
            inter.greens = greens;
            inter.arrow_mode = rule.left_arrow;
            if rule.arrow_seconds > 0.0 {
                inter.arrow_len = rule.arrow_seconds.clamp(crate::junctions::ARROW_MIN_SECONDS, crate::junctions::ARROW_MAX_SECONDS);
            }
            if inter.arrow > 0.0 && rule.left_arrow == crate::junctions::LeftArrow::Never {
                inter.arrow = 0.0;
            }
        }
        // [r23-roads] (GAP-6) Priority and stops, then the rest fitted
        // round them: a main road set makes the others give way; a give
        // way or stop set makes the others the main road.
        if rule.all_way_stop || !rule.priority.is_empty() {
            use crate::junctions::ApproachPriority as P;
            let mut set = false;
            for ap in self.net.approaches.iter_mut().filter(|a| a.node == node) {
                let Some(dir) = dirs.iter().find(|(s, _)| *s == ap.segment).map(|(_, d)| *d) else { continue };
                let p = if rule.all_way_stop { P::Stop } else { rule.priority_for(dir) };
                match p {
                    P::Auto => continue,
                    P::Priority => ap.control = Control::Major,
                    P::GiveWay => ap.control = Control::GiveWay,
                    P::Stop => ap.control = Control::Stop,
                }
                set = true;
            }
            if set && !rule.all_way_stop {
                // The rest fitted round the player's settings. A main road
                // named: every unset approach but the one straight across
                // from it (`partner`) gives way, the roads' own
                // main road too (two crossing main roads never both have
                // priority). Only give ways and stops named: the unset
                // approaches keep the roads' own main road where one is
                // left; else the straightest pair of them is the main road
                // and any others give way.
                let unset = |ap: &Approach| dirs.iter().find(|(s, _)| *s == ap.segment).is_none_or(|(_, d)| rule.priority_for(*d) == P::Auto);
                let named_major = self.net.approaches.iter().filter(|a| a.node == node).any(|a| a.control == Control::Major && !unset(a));
                let auto_major = self.net.approaches.iter().any(|a| a.node == node && unset(a) && a.control == Control::Major);
                let free: Vec<(SegmentId, Vec2)> = self.net.approaches.iter().filter(|a| a.node == node && unset(a)).filter_map(|a| dirs.iter().find(|(s, _)| *s == a.segment).copied()).collect();
                let pair = if named_major || auto_major { Vec::new() } else { main_pair(&free) };
                // [r23-roads] One arm named the main road: the unset arm
                // straight across from it (within 60 degrees) stays the
                // main road with it, as the editor names one arm per click.
                let named: Vec<Vec2> = self.net.approaches.iter().filter(|a| a.node == node && a.control == Control::Major && !unset(a)).filter_map(|a| dirs.iter().find(|(s, _)| *s == a.segment).map(|(_, d)| *d)).collect();
                let partner = match named[..] {
                    [d] => free.iter().map(|&(s, f)| (s, f.dot(d))).filter(|&(_, x)| x < -0.5).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(s, _)| s),
                    _ => None,
                };
                for ap in self.net.approaches.iter_mut().filter(|a| a.node == node) {
                    if unset(ap) {
                        ap.control = if named_major && partner == Some(ap.segment) {
                            Control::Major
                        } else if named_major {
                            Control::GiveWay
                        } else if auto_major {
                            ap.control
                        } else if pair.contains(&ap.segment) {
                            Control::Major
                        } else {
                            Control::GiveWay
                        };
                    }
                }
            }
        }
        // Banned lefts.
        for ai in 0..self.net.approaches.len() {
            let ap = &self.net.approaches[ai];
            if ap.node != node {
                continue;
            }
            let Some(dir) = dirs.iter().find(|(s, _)| *s == ap.segment).map(|(_, d)| *d) else { continue };
            if !rule.left_forbidden(dir) || ap.exits & LEFT == 0 {
                continue;
            }
            let exits = ap.exits & !LEFT;
            if exits == 0 {
                continue; // a left-only approach keeps its left
            }
            let n = ap.lanes.len();
            self.net.approaches[ai].exits = exits;
            self.net.approaches[ai].fixed = false;
            self.net.set_arrows(ai, default_arrows(n, exits, None, None));
        }
    }

    /// Every rule onto the freshly rebuilt network.
    pub(super) fn apply_junction_rules(&mut self, roads: &RoadNetwork) {
        if self.junctions.is_empty() {
            return;
        }
        self.refresh_arms(roads);
        let rules = self.junctions.clone();
        for r in &rules {
            if let Some(k) = self.net.intersection_at(roads, r.at) {
                self.apply_rule(roads, k, r);
            }
        }
    }

    /// [r39-crash] Every junction's settings know the streets it has now.
    fn refresh_arms(&mut self, roads: &RoadNetwork) {
        for r in &mut self.junctions {
            if let Some(k) = self.net.intersection_at(roads, r.at) {
                r.arms = arms_of(roads, self.net.intersections[k].node);
            }
        }
    }

    /// [r38-traffic] Where approach `ai` is: its junction's position and
    /// the direction its street leaves it in.
    fn approach_at(&self, roads: &RoadNetwork, ai: usize) -> Option<(Vec2, Vec2)> {
        let a = &self.net.approaches[ai];
        super::remap::approach_geometry(roads, self.net.arm_at(roads, a.segment, a.node), a.node)
    }

    /// [r38-traffic] Keep (or with `None` forget) what the player set the
    /// lanes of approach `ai` to.
    pub(super) fn store_lanes(&mut self, roads: &RoadNetwork, ai: usize, moves: Option<LaneMoves>) {
        let a = &self.net.approaches[ai];
        let (at, away) = self.approach_at(roads, ai).unwrap_or_else(|| (roads.node(a.node).pos, exit_dir(roads, a.segment, a.node)));
        let arms = arms_of(roads, a.node);
        self.keep_lanes(at, away, arms, moves);
    }

    /// [`Self::store_lanes`] by place: the approach whose street leaves the
    /// junction at `at` along `away`, one of the junction's streets `arms`.
    fn keep_lanes(&mut self, at: Vec2, away: Vec2, arms: Vec<Vec2>, moves: Option<LaneMoves>) {
        let k = self.junctions.iter().position(|r| r.at.distance(at) < RULE_REACH);
        let Some(k) = k.or_else(|| moves.is_some().then(|| {
            self.junctions.push(JunctionSettings::new(at));
            self.junctions.len() - 1
        })) else { return };
        let r = &mut self.junctions[k];
        r.arms = arms;
        if moves.is_some() {
            r.at = at;
        }
        r.set_lanes(away, moves);
        if r.is_default() {
            self.junctions.remove(k);
        }
    }

    /// [r38-traffic] The player lifted the left ban on the approach leaving
    /// the junction at `at` along `dir`.
    pub(crate) fn lift_left_ban(&mut self, at: Vec2, dir: Vec2) {
        for r in self.junctions.iter_mut().filter(|r| r.at.distance(at) < RULE_REACH) {
            r.set_left_forbidden(dir, false);
        }
        self.junctions.retain(|r| !r.is_default());
    }

    /// Approaches whose lanes the player has set.
    pub fn lanes_set(&self) -> usize {
        self.junctions.iter().map(|r| r.lanes.len()).sum()
    }

    /// Put the lanes the player set on the approaches they belong to, found
    /// by the junction's position and the direction the street leaves it
    /// in (a rebuild renumbers ids). Arrows are kept only while they still
    /// fit: the same number of lanes, every lane with a movement the
    /// junction offers, every exit reachable (the checks `set_lane_use`
    /// makes); paths while `resolve_paths` takes them, else the player is
    /// told: a new street is never banned unasked. What fits nowhere is
    /// dropped and the approach goes back to automatic.
    pub(super) fn apply_lanes(&mut self, roads: &RoadNetwork) {
        if self.junctions.iter().all(|r| r.lanes.is_empty()) {
            return;
        }
        let places: Vec<Option<(Vec2, Vec2)>> = (0..self.net.approaches.len()).map(|ai| self.approach_at(roads, ai)).collect();
        let mut rules = std::mem::take(&mut self.junctions);
        let mut taken: Vec<usize> = Vec::new();
        for r in &mut rules {
            let at = r.at;
            let lanes = std::mem::take(&mut r.lanes);
            // [r39-crash] Each approach's lanes go to the street nearest
            // their direction, the nearest pair first: of two streets leaving
            // side by side each keeps its own.
            let mut pairs: Vec<(f32, f32, usize, usize)> = Vec::new();
            for (li, l) in lanes.iter().enumerate() {
                pairs.extend(places.iter().enumerate().filter_map(|(ai, g)| {
                    let (p, d) = (*g)?;
                    let (far, near) = (p.distance(at), d.dot(l.away));
                    (far < RULE_REACH && near > ARM_REACH).then_some((far, near, li, ai))
                }));
            }
            pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)));
            let mut goes: Vec<Option<usize>> = vec![None; lanes.len()];
            for (_, _, li, ai) in pairs {
                if goes[li].is_none() && !goes.contains(&Some(ai)) && !taken.contains(&ai) {
                    goes[li] = Some(ai);
                }
            }
            for (mut l, ai) in lanes.into_iter().zip(goes) {
                let Some((ai, (p, away))) = ai.and_then(|ai| Some((ai, places[ai]?))) else { continue };
                match &l.moves {
                    LaneMoves::Paths { paths, exits } => {
                        if let Err(why) = self.resolve_paths(roads, ai, paths, exits.as_deref()) {
                            self.dropped_lane_paths.push((p, self.net.approaches[ai].segment, why));
                            continue;
                        }
                    }
                    LaneMoves::Arrows(arrows) => {
                        let ap = &self.net.approaches[ai];
                        let fits = ap.lanes.len() == arrows.len() && arrows.iter().all(|&x| x & ap.exits != 0) && arrows.iter().fold(0, |acc, &x| acc | x) & ap.exits == ap.exits;
                        if !fits {
                            continue;
                        }
                        // [tools] A banned left takes the movement off the
                        // arrows too (the setting keeps it, should the ban
                        // be lifted).
                        let exits = ap.exits;
                        self.net.approaches[ai].fixed = true;
                        self.net.set_arrows(ai, arrows.iter().map(|&x| x & exits).collect());
                    }
                }
                taken.push(ai);
                // The settings follow the junction as it is moved a little.
                (r.at, l.away) = (p, away);
                r.lanes.push(l);
            }
        }
        rules.retain(|r| !r.is_default());
        self.junctions = rules;
    }

    /// [r38-traffic] (refactor Step 8.6) Migration 25: the lane rules kept
    /// apart from the junctions' settings (`lane_use`) join them. A rule set
    /// just before the save, with no place noted yet, is placed by the ids it
    /// was made on. Returns how many name a street that is not there (they
    /// held nothing any more).
    pub(crate) fn take_legacy_lanes(&mut self, roads: &RoadNetwork) -> usize {
        let mut lost = 0;
        let mut net: Option<LaneNetwork> = None;
        for l in std::mem::take(&mut self.legacy_lane_use) {
            let place = l.at.zip(l.away).or_else(|| super::remap::approach_geometry(roads, l.segment, l.node)).or_else(|| {
                // An arm taken into its junction: as the lanes have it.
                let net = net.get_or_insert_with(|| {
                    let mut n = LaneNetwork::default();
                    n.rebuild(roads);
                    n
                });
                super::remap::approach_geometry(roads, net.arm_at(roads, l.segment, l.node), l.node)
            });
            let Some((at, away)) = place else {
                lost += 1;
                continue;
            };
            let moves = match l.paths {
                Some(paths) => LaneMoves::Paths { paths, exits: l.exits },
                None => LaneMoves::Arrows(l.arrows),
            };
            // (The lanes are not built yet: its junction by place.)
            let node = roads.nodes.iter().enumerate().map(|(i, n)| (NodeId(i as u32), n.pos.distance(at))).filter(|&(n, d)| d < RULE_REACH && roads.streets_at(n).next().is_some()).min_by(|a, b| a.1.total_cmp(&b.1));
            let arms = node.map(|(n, _)| arms_of(roads, n)).unwrap_or_default();
            self.keep_lanes(at, away, arms, Some(moves));
        }
        lost
    }
}

/// The unit directions the streets at `node` leave it in.
fn arms_of(roads: &RoadNetwork, node: NodeId) -> Vec<Vec2> {
    roads.streets_at(node).map(|s| roads.away_dir(s, node)).collect()
}

/// [r38-traffic] A lane rule as saves before version 25 kept it, apart from
/// the junction's settings.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct LegacyLaneUse {
    segment: SegmentId,
    node: NodeId,
    arrows: Vec<u8>,
    #[serde(default)]
    at: Option<Vec2>,
    #[serde(default)]
    away: Option<Vec2>,
    #[serde(default)]
    paths: Option<Vec<Vec<Vec2>>>,
    #[serde(default)]
    exits: Option<Vec<Vec2>>,
}
