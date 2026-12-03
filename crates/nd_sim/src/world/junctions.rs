//! [tools] The Intersection editor's side of the world: what a junction
//! (or a lone crosswalk) offers to edit (`IntersectionView`), and the
//! edits: the junction's rule (signals, greens, the left arrow, banned
//! lefts; `Traffic::set_junction_rule`), lane permissions (the player's
//! lane arrows), and crosswalk upgrades (push button, footbridge), paid
//! for and put on the walk graph at once.

use super::*;
use crate::junctions::{CrossingUpgrade, JunctionRule};
use crate::walk::CrossingKind;

/// One street arriving at the junction.
#[derive(Clone, Debug)]
pub struct ApproachView {
    pub segment: SegmentId,
    /// Unit direction the street leaves the junction in.
    pub dir: Vec2,
    /// The street's name.
    pub name: String,
    /// Index into the lane network's approaches (lanes arriving with
    /// arrows), None for a one-way street leaving the junction.
    pub approach: Option<usize>,
    /// Arrows per arriving lane, leftmost first.
    pub arrows: Vec<u8>,
    /// Movements the junction offers from here (after banned lefts).
    pub exits: u8,
    /// Arrows set by the player.
    pub fixed: bool,
    /// [r26-lanepaths] Set by the player path by path (`Approach::paths`).
    pub paths: bool,
    /// Left turns forbidden from here by the player.
    pub no_left: bool,
    /// [r23-roads] (GAP-6) Who goes first from here without signals: the
    /// player's setting, and what it comes to (Open for a one-way exit).
    pub priority: crate::junctions::ApproachPriority,
    pub control: crate::traffic::Control,
    /// The junction's shape offers a left from here at all.
    pub left_possible: bool,
    /// Cars queued on its lanes.
    pub queued: usize,
    /// [pt-ux] Its arriving lanes, leftmost first (as `arrows`): where each
    /// meets the junction and the moves out of it, for the editor's
    /// on-road arrows.
    pub lanes: Vec<LaneView>,
}

/// [pt-ux] One lane arriving at a junction.
#[derive(Clone, Debug)]
pub struct LaneView {
    /// Its stop line (the lane's end).
    pub end: Vec2,
    /// Unit direction of travel there.
    pub dir: Vec2,
    /// Every move the lane network has out of it.
    pub moves: Vec<MoveView>,
}

/// [pt-ux] A move from a lane through the junction: its arrow bit
/// (`LEFT`, `STRAIGHT`, `RIGHT`), whether the lane's arrows allow it, and
/// the way it drives (through the junction and a little into the exit).
#[derive(Clone, Debug)]
pub struct MoveView {
    pub bit: u8,
    pub permitted: bool,
    pub path: Vec<Vec2>,
    /// [r26-lanepaths] The street it leads into (the lane's own for a U-turn).
    pub exit: SegmentId,
    pub uturn: bool,
    /// [r26-lanepaths] Its path is on (a U-turn may be on and still closed
    /// while the junction has no signals).
    pub on: bool,
}

/// One signal phase: the approaches (indices into `approaches`) that share
/// a green, and its length.
#[derive(Clone, Debug)]
pub struct PhaseView {
    pub approaches: Vec<usize>,
    pub green: f32,
    pub running: bool,
}

/// One crosswalk.
#[derive(Clone, Debug)]
pub struct CrossingView {
    /// Index into the walk graph's crossings.
    pub index: u32,
    pub mid: Vec2,
    /// Unit direction of the street it crosses.
    pub dir: Vec2,
    /// Its two kerb ends.
    pub ends: [Vec2; 2],
    pub upgrade: CrossingUpgrade,
    /// Across an arm of a signalised junction: it has walk lights already.
    pub signalised: bool,
    /// The street crossed is a highway or the like (no footbridge stairs
    /// on a hard shoulder).
    pub kind: CrossingKind,
    /// For a push-button crossing: its light now.
    pub light: Option<crate::pedestrians::ButtonLight>,
    /// Its footbridge, if it has one: the walkway's ends, the stairs' feet
    /// and the width.
    pub footbridge: Option<([Vec2; 2], [Vec2; 2], f32)>,
    /// [footbridge] Under a footbridge: the crosswalk kept at grade (the
    /// player's choice) rather than replaced by the bridge.
    pub kept: bool,
    /// [footbridge] Replaced by its footbridge: no paint, no walk light,
    /// nobody crosses here at grade.
    pub closed: bool,
    /// [walk-crossings] Over a highway slip road's mouth.
    pub ramp: bool,
    /// [walk-crossings] Shut to walkers now (a slip road's mouth with no
    /// walk lights, button or bridge).
    pub shut: bool,
    /// [r4-edge-bridges] Its upgrade's junction (the upgrade follows it
    /// when the junction is moved): the junction's middle and the name of
    /// the street crossed. None with no upgrade, or on a lone zebra.
    pub belongs_to: Option<(Vec2, String)>,
}

/// What the Intersection editor shows and edits.
#[derive(Clone, Debug)]
pub struct IntersectionView {
    /// The junction, None for a lone crosswalk.
    pub node: Option<NodeId>,
    pub at: Vec2,
    /// Index into the lane network's intersections.
    pub intersection: Option<usize>,
    pub radius: f32,
    pub signalized: bool,
    pub roundabout: bool,
    pub rule: JunctionRule,
    pub approaches: Vec<ApproachView>,
    pub phases: Vec<PhaseView>,
    pub crossings: Vec<CrossingView>,
}

impl World {
    /// The junction (three or more streets) whose middle is within `r` of
    /// `p`, nearest first.
    pub fn junction_at(&self, p: Vec2, r: f32) -> Option<usize> {
        let net = &self.traffic.net;
        net.intersections
            .iter()
            .enumerate()
            .filter(|(_, i)| i.approaches >= 3)
            .filter_map(|(k, i)| self.roads.nodes.get(i.node.0 as usize).map(|n| (k, n.pos.distance(p), i.radius)))
            .filter(|&(_, d, rad)| d <= r.max(rad + 2.0))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, ..)| k)
    }

    /// The crosswalk (junction or zebra, not a jaywalk) within `r` of `p`.
    pub fn crosswalk_at(&self, p: Vec2, r: f32) -> Option<u32> {
        let nodes = &self.walk.nodes;
        self.walk
            .crossings
            .iter()
            .enumerate()
            .filter(|(_, c)| c.kind != CrossingKind::Jay)
            .map(|(k, c)| {
                let (a, b) = (nodes[c.a as usize].pos, nodes[c.b as usize].pos);
                (k as u32, crate::roads::project_on_segment(p, a, b).1.distance(p))
            })
            .filter(|&(_, d)| d <= r)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| k)
    }

    /// The editor's view of whatever is at `p`: a junction (with its
    /// crosswalks), else a lone crosswalk.
    pub fn intersection_view(&self, p: Vec2) -> Option<IntersectionView> {
        if let Some(cr) = self.crosswalk_at(p, 3.0) {
            // A crosswalk of a junction opens the junction.
            if let Some(n) = self.walk.crossings[cr as usize].node {
                if let Some(k) = self.traffic.net.node_intersection.get(n.0 as usize).copied().filter(|&k| k != usize::MAX && self.traffic.net.intersections[k].approaches >= 3) {
                    return Some(self.junction_view(k));
                }
            }
            if self.junction_at(p, 0.0).is_none() {
                return Some(self.crosswalk_view(cr));
            }
        }
        self.junction_at(p, 0.0).map(|k| self.junction_view(k))
    }

    fn crossing_view(&self, k: u32) -> Option<CrossingView> {
        let c = self.walk.crossings.get(k as usize)?;
        self.roads.try_segment(c.segment)?;
        let (s0, s1) = self.roads.segment_points(c.segment);
        let dir = (s1 - s0).normalize_or_zero();
        let nodes = &self.walk.nodes;
        let upgrade = if c.bridged {
            CrossingUpgrade::Footbridge
        } else if c.button {
            CrossingUpgrade::Button
        } else {
            self.crosswalks.find(c.mid, dir).map_or(CrossingUpgrade::None, |r| r.upgrade)
        };
        let signalised = self.peds.crossings.get(k as usize).is_some_and(|i| i.signal.is_some());
        Some(CrossingView {
            index: k,
            mid: c.mid,
            dir,
            ends: [nodes[c.a as usize].pos, nodes[c.b as usize].pos],
            upgrade,
            signalised,
            kind: c.kind,
            light: c.button.then(|| self.button_light(k)),
            footbridge: self.walk.footbridges.iter().find(|f| f.crossing == k).map(|f| (f.top, f.foot, f.width)),
            kept: c.bridged && !c.closed,
            closed: c.closed,
            ramp: c.ramp,
            shut: c.shut,
            belongs_to: self.crossing_junction(k),
        })
    }

    /// [footbridge] Keep crosswalk `k` at grade under its footbridge, or
    /// let the bridge replace it (the default). Free either way.
    pub fn set_crosswalk_kept(&mut self, k: u32, keep: bool) -> Result<(), String> {
        let v = self.crossing_view(k).ok_or("no such crosswalk")?;
        if v.upgrade != CrossingUpgrade::Footbridge {
            return Err("only a crosswalk under a footbridge can be kept or removed".into());
        }
        if v.kept == keep {
            return Ok(());
        }
        if !self.crosswalks.set_keep_crosswalk(v.mid, v.dir, keep) {
            return Err("no footbridge rule there".into());
        }
        self.rebuild_walk();
        self.peds.buttons.clear();
        self.refresh_crossings_now();
        self.events.push(SimEvent::RoadsChanged);
        Ok(())
    }

    /// [footbridge] Middles of the crosswalks replaced by footbridges: the
    /// street painter leaves their zebras (and walk lights) out.
    pub fn closed_crosswalks(&self) -> Vec<Vec2> {
        self.walk.crossings.iter().filter(|c| c.closed).map(|c| c.mid).collect()
    }

    fn crosswalk_view(&self, k: u32) -> IntersectionView {
        let c = &self.walk.crossings[k as usize];
        IntersectionView {
            node: None,
            at: c.mid,
            intersection: None,
            radius: 6.0,
            signalized: false,
            roundabout: false,
            rule: JunctionRule::new(c.mid),
            approaches: Vec::new(),
            phases: Vec::new(),
            crossings: self.crossing_view(k).into_iter().collect(),
        }
    }

    /// The editor's view of intersection `k`.
    pub fn junction_view(&self, k: usize) -> IntersectionView {
        let net = &self.traffic.net;
        let inter = &net.intersections[k];
        let at = self.roads.node(inter.node).pos;
        let rule = self.traffic.junction_rule(at).cloned().unwrap_or_else(|| JunctionRule::new(at));
        let dirs = net.approach_dirs(&self.roads, k);
        let approaches: Vec<ApproachView> = dirs
            .iter()
            .map(|&(sid, dir)| {
                let ai = net.approaches.iter().position(|a| a.node == inter.node && a.segment == sid);
                let ap = ai.map(|i| &net.approaches[i]);
                // Left possible: some connector from its lanes turns left
                // (whether permitted or not).
                let left_possible = ap.is_some_and(|a| a.lanes.iter().any(|&l| net.lanes[l as usize].next.iter().any(|&c| net.lanes[c as usize].turn < 0)));
                ApproachView {
                    segment: sid,
                    dir,
                    name: self.streets.of(sid).map(|st| st.name.clone()).unwrap_or_else(|| format!("Street {}", sid.0)),
                    approach: ai,
                    arrows: ap.map(|a| a.arrows.clone()).unwrap_or_default(),
                    exits: ap.map_or(0, |a| a.exits),
                    fixed: ap.is_some_and(|a| a.fixed),
                    paths: ap.is_some_and(|a| a.paths.is_some()),
                    // [r26-lanepaths] Set by paths: no lane with a left path left.
                    no_left: rule.left_forbidden(dir) || (left_possible && ai.is_some_and(|i| net.approaches[i].paths.is_some() && net.current_paths(i).iter().enumerate().all(|(k, p)| net.lane_paths(i, k).iter().all(|lp| lp.turn >= 0 || !p.contains(&lp.exit))))),
                    priority: if rule.all_way_stop { crate::junctions::ApproachPriority::Stop } else { rule.priority_for(dir) },
                    control: ap.map_or(crate::traffic::Control::Open, |a| a.control),
                    left_possible,
                    queued: ap.map_or(0, |a| a.lanes.iter().map(|&l| net.lanes[l as usize].cars.len()).sum()),
                    lanes: ai.map(|i| (0..net.approaches[i].lanes.len()).map(|k| lane_view(net, i, k)).collect()).unwrap_or_default(),
                }
            })
            .collect();
        let phases = inter.phases.iter().enumerate().map(|(p, g)| PhaseView { approaches: g.clone(), green: inter.green_of(p), running: inter.signalized && p == inter.phase }).collect();
        let crossings = self.walk.crossings.iter().enumerate().filter(|(_, c)| c.node == Some(inter.node) && c.kind != CrossingKind::Jay).filter_map(|(i, _)| self.crossing_view(i as u32)).collect();
        IntersectionView {
            node: Some(inter.node),
            at,
            intersection: Some(k),
            radius: inter.radius,
            signalized: inter.signalized,
            roundabout: self.roads.ring_of_node(inter.node).is_some(),
            rule,
            approaches,
            phases,
            crossings,
        }
    }

    /// Set a junction's rule (signals, greens, arrow, banned lefts) and
    /// apply it now.
    pub fn set_junction_rule(&mut self, rule: JunctionRule) -> Result<(), String> {
        let k = self.junction_at(rule.at, 2.0).ok_or("no junction there")?;
        if self.roads.ring_of_node(self.traffic.net.intersections[k].node).is_some() {
            return Err("a roundabout's junctions give way by its own rules".into());
        }
        let before = self.traffic.junction_rule(rule.at).cloned().unwrap_or_else(|| JunctionRule::new(rule.at));
        self.traffic.set_junction_rule(&self.roads, rule.clone());
        // [r26-lanepaths] Approaches set by paths follow a left ban too.
        self.fit_paths_to_left_bans(k, &before, &rule);
        self.refresh_crossings_now();
        self.events.push(SimEvent::RoadsChanged);
        Ok(())
    }

    /// Lane permissions on one approach of junction `k` (leftmost lane
    /// first), or back to the defaults with None.
    pub fn set_lane_permissions(&mut self, k: usize, segment: SegmentId, arrows: Option<Vec<u8>>) -> Result<(), String> {
        let node = self.traffic.net.intersections.get(k).ok_or("no such junction")?.node;
        let auto = arrows.is_none();
        self.traffic.set_lane_use(segment, node, arrows)?;
        // [r26-lanepaths] Back to automatic arrows: the junction's own rule
        // (a left ban the player set) goes on again, so lefts do not come
        // back unasked (review of r26).
        if auto {
            let at = self.roads.node(node).pos;
            if let Some(rule) = self.traffic.junction_rule(at).cloned() {
                self.traffic.set_junction_rule(&self.roads, rule);
            }
        }
        Ok(())
    }

    /// Upgrade crosswalk `k` (or take its upgrade away), paying for it.
    pub fn set_crossing_upgrade(&mut self, k: u32, upgrade: CrossingUpgrade) -> Result<(), String> {
        let v = self.crossing_view(k).ok_or("no such crosswalk")?;
        if v.upgrade == upgrade {
            return Ok(());
        }
        match upgrade {
            CrossingUpgrade::Button if v.signalised => return Err("this crosswalk already has walk lights with the junction's signals".into()),
            // [walk-crossings] An unmarked crossing (a roundabout's lanes,
            // a slip road's mouth, a dead end) may become a proper one: a
            // push button or a footbridge, or be removed.
            CrossingUpgrade::Button | CrossingUpgrade::Footbridge | CrossingUpgrade::Removed if v.kind == CrossingKind::Jay => return Err("not a crossing".into()),
            _ => {}
        }
        // Two footbridges may not stand in each other's way (at a corner
        // where two arms' stairs would meet). [pt-walk] Ends that meet at a
        // corner are joined by a deck instead (`walk::CORNER_JOIN`), the
        // new bridge's end without stairs there: only what stands clear
        // of such a corner must keep its distance.
        if upgrade == CrossingUpgrade::Footbridge {
            if let Some((top, stairs)) = self.walk.footbridge_plan(k, &self.roads) {
                if let Some(e) = self.footbridge_clash(k, top, &stairs) {
                    return Err(e);
                }
            }
        }
        let cost = upgrade.cost();
        if cost > 0.0 && self.economy.treasury < cost {
            return Err(format!("not enough money: {} costs {cost:.0}", crate::names::a(upgrade.label())));
        }
        if cost > 0.0 {
            self.economy.debit_item(Flow::Construction, cost, Item::Named(format!("{}s", upgrade.label())));
        }
        self.crosswalks.set(v.mid, v.dir, upgrade);
        self.rebuild_walk();
        self.peds.buttons.clear();
        self.refresh_crossings_now();
        self.events.push(SimEvent::RoadsChanged);
        Ok(())
    }

    /// [pt-walk] Would a footbridge with walkway `top` and `stairs` (their
    /// walk lines, [r5-stairs]) over crossing `k` stand in the way of
    /// another? Ends within
    /// `CORNER_JOIN` of another's end join it (no stairs there), and the
    /// ground round such a corner is shared, so it is not counted.
    pub(super) fn footbridge_clash(&self, k: u32, top: [Vec2; 2], stairs: &[crate::walk::Stair; 2]) -> Option<String> {
        use crate::walk::CORNER_JOIN;
        let clear = crate::junctions::FOOTBRIDGE_WIDTH + 0.5;
        let others: Vec<&crate::walk::Footbridge> = self.walk.footbridges.iter().filter(|f| f.crossing != k).collect();
        // My ends that join another's, and the corners they make.
        let mut corners: Vec<Vec2> = Vec::new();
        let mut joined = [false; 2];
        for i in 0..2 {
            if let Some(q) = others.iter().flat_map(|f| f.top).filter(|q| q.distance(top[i]) < CORNER_JOIN).min_by(|a, b| a.distance(top[i]).total_cmp(&b.distance(top[i]))) {
                joined[i] = true;
                corners.push((q + top[i]) * 0.5);
            }
        }
        for f in &others {
            for i in 0..2 {
                for j in 0..2 {
                    if f.joined[j] && f.top[j].distance(top[i]) < CORNER_JOIN * 2.0 {
                        corners.push(f.top[j]);
                    }
                }
            }
        }
        let pieces = |s: &crate::walk::Stair| s.path.windows(2).map(|w| (w[0].0, w[1].0)).collect::<Vec<_>>();
        let mut mine = vec![(top[0], top[1])];
        for i in 0..2 {
            if !joined[i] {
                mine.extend(pieces(&stairs[i]));
            }
        }
        let shared = |p: Vec2| corners.iter().any(|c| c.distance(p) < CORNER_JOIN * 0.5 + clear);
        for f in others {
            let mut theirs = vec![(f.top[0], f.top[1])];
            for j in 0..2 {
                if !f.joined[j] {
                    theirs.extend(pieces(&f.stairs[j]));
                }
            }
            // Sample my pieces every half metre, away from shared corners.
            for &(a, b) in &mine {
                let n = (a.distance(b) / 0.5).ceil().max(1.0) as usize;
                for s in 0..=n {
                    let p = a.lerp(b, s as f32 / n as f32);
                    if shared(p) {
                        continue;
                    }
                    if theirs.iter().any(|&(c, d)| crate::geom::project_on_segment(p, c, d).1.distance(p) < clear) {
                        return Some("it would stand in the way of the footbridge next to it".into());
                    }
                }
            }
        }
        None
    }

    /// Dev: send a citizen out on foot from `from` (default: where they
    /// are) to `to`, by the walk graph (raised walkways included). Returns
    /// the number of points on the route.
    pub fn dev_walk(&mut self, id: CitizenId, from: Option<Vec2>, to: Vec2) -> Result<usize, String> {
        let c = self.citizens.get(id).ok_or("no such citizen")?;
        let start = from.unwrap_or(c.pos);
        let (path, _) = self.walk.route(start, to).ok_or("no walking route there")?;
        let n = path.len();
        self.peds.walkers.remove(&id);
        let c = &mut self.citizens[id];
        c.inside = None;
        c.mode = crate::citizens::TravelMode::Walk;
        c.pos = path[0];
        c.prev_pos = path[0];
        c.activity = Activity::Traveling { to: None, purpose: Purpose::Wander, path, idx: 0 };
        c.next_decision_tick = self.clock.tick + 120;
        Ok(n)
    }

    /// [footbridge] The height (absolute, as `road_height`) of the raised
    /// way a walker or rider at `pos` is going along: an elevated path or
    /// street, a viaduct, a bridge over the water, a cutting. None at grade
    /// (and in a flat city), where they stand on the ground as before.
    ///
    /// Harvey's flag: people on an elevated path were drawn on the ground
    /// (on the water) beside it. They were lifted onto whatever surface was
    /// nearest their last height, so whoever came onto the path where it
    /// was already up, or stepped half a metre off its narrow deck,
    /// stayed down. Now the leg they walk names the way: a raised way
    /// running along the leg, with them on its corridor.
    pub fn walker_way_height(&self, c: &Citizen, pos: Vec2) -> Option<f32> {
        // [r25-flags] (PT30-9) Standing or walking on a dock's pier: on
        // its deck (they were drawn on the water under it).
        let Activity::Traveling { path, idx, .. } = &c.activity else { return if c.inside.is_none() { self.pier_deck_at(pos) } else { None } };
        let Some(&to) = path.get(*idx) else { return self.pier_deck_at(pos) };
        let from = if *idx > 0 { path[*idx - 1] } else { pos };
        self.mode_way_height_on_leg(c.mode, from, to, pos).or_else(|| self.pier_deck_at(pos))
    }

    /// [r22-fix] `walker_way_height` for someone travelling in `mode` at
    /// `pos` on the leg from `from` to `to` (any leg of their path, so a
    /// drawn route ahead takes the same heights the figure will).
    pub fn mode_way_height_on_leg(&self, mode: crate::citizens::TravelMode, from: Vec2, to: Vec2, pos: Vec2) -> Option<f32> {
        // [walk-networks] A rider's path is laid along the roads (offset
        // to the shoulder), not through walk nodes: found in a tunnel by
        // the way it runs along.
        if mode == crate::citizens::TravelMode::Bike && self.leg_in_tunnel(from, to, pos, true) {
            return self.bore_height_on_leg(from, to, pos);
        }
        self.way_height_on_leg(from, to, pos)
    }

    /// [footbridge] `walker_way_height` for someone at `pos` on the leg
    /// from `from` to `to`.
    pub fn way_height_on_leg(&self, from: Vec2, to: Vec2, pos: Vec2) -> Option<f32> {
        // [walk-networks] A leg of the walk graph down in a tunnel (an end
        // node below ground, `WalkNode::level`): the bore's height.
        if self.walk.level_at_node(from) < 0.0 || self.walk.level_at_node(to) < 0.0 {
            if let Some(z) = self.bore_height_on_leg(from, to, pos) {
                return Some(z);
            }
        }
        if !self.relief {
            return None;
        }
        let leg = to - from;
        let len = leg.length();
        let dir = (len > 0.5).then(|| leg / len);
        // [r4-metroloop] A leg of the walk graph at grade (a node laid on
        // the ground at one end, the other not along a raised way either)
        // is on the ground, whatever runs overhead or alongside: the loop
        // round a station lot a viaduct's ramp passes over was drawn up on
        // the ramp, people "jumping up and down on an elevated road".
        let (lf, lt) = (self.walk.lifted_at_node(from), self.walk.lifted_at_node(to));
        if (lf == Some(false) && lt != Some(true)) || (lt == Some(false) && lf != Some(true)) {
            return None;
        }
        let mut best: Option<(f32, f32)> = None;
        for sid in self.roads.segments_near(pos, 12.0) {
            let s = self.roads.segment(sid);
            if s.is_rail() || s.tunnel {
                continue;
            }
            let (na, nb) = (self.roads.node(s.a), self.roads.node(s.b));
            if !(s.bridge || s.viaduct || na.level.abs() > 0.3 || nb.level.abs() > 0.3) {
                continue;
            }
            let (a, b) = self.roads.segment_points(sid);
            let along = (b - a).normalize_or_zero();
            // Along the way, not across it (a street under a viaduct).
            if dir.is_some_and(|d| d.dot(along).abs() < 0.7) {
                continue;
            }
            let reach = s.half_width() + if s.is_street() { crate::zoning::SIDEWALK } else { 0.0 } + 1.5;
            let (t, q) = crate::geom::project_on_segment(pos, a, b);
            let d = q.distance(pos);
            if d > reach {
                continue;
            }
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, self.road_height(sid, t)));
            }
        }
        best.map(|(_, z)| z)
    }

    /// [walk-networks] The height of the walkable tunnel (a pedestrian
    /// tunnel, a Mixed street tunnel) running along the leg at `pos`.
    fn bore_height_on_leg(&self, from: Vec2, to: Vec2, pos: Vec2) -> Option<f32> {
        let leg = to - from;
        let dir = (leg.length() > 0.5).then(|| leg.normalize());
        let mut best: Option<(f32, f32)> = None;
        for sid in self.roads.segments_near(pos, 12.0) {
            let s = self.roads.segment(sid);
            if !s.tunnel || !s.walkable() {
                continue;
            }
            let (a, b) = self.roads.segment_points(sid);
            if dir.is_some_and(|d| d.dot((b - a).normalize_or_zero()).abs() < 0.7) {
                continue;
            }
            let (t, q) = crate::geom::project_on_segment(pos, a, b);
            let d = q.distance(pos);
            if d <= s.half_width() + crate::zoning::SIDEWALK + 1.5 && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, self.road_height(sid, t)));
            }
        }
        best.map(|(_, z)| z)
    }

    /// [r6-perf] Is the leg `from`..`to` plain: both ends at grade, and no
    /// tunnel, bridge, viaduct or way off the ground within `reach` of it?
    /// Then for anyone within `reach - 12` m of the leg (the reach the
    /// height queries look round them) [`walker_way_height`] is None,
    /// [`citizen_in_tunnel`] false and [`walker_level`] 0: the renderer
    /// checks a leg once instead of searching the roads round every
    /// walker every frame.
    ///
    /// [`walker_way_height`]: Self::walker_way_height
    /// [`citizen_in_tunnel`]: Self::citizen_in_tunnel
    /// [`walker_level`]: Self::walker_level
    pub fn leg_is_plain(&self, from: Vec2, to: Vec2, reach: f32) -> bool {
        if self.walk.level_at_node(from) != 0.0 || self.walk.level_at_node(to) != 0.0 {
            return false;
        }
        // [r25-flags] A leg onto a pier is not plain: its deck is up.
        if self.leg_near_pier(from, to, reach) {
            return false;
        }
        let r = Vec2::splat(reach);
        self.roads.segments_near_box(from.min(to) - r, from.max(to) + r).into_iter().all(|sid| {
            let s = self.roads.segment(sid);
            !s.tunnel && !s.bridge && !s.viaduct && self.roads.node(s.a).level.abs() <= 0.3 && self.roads.node(s.b).level.abs() <= 0.3
        })
    }

    /// [walk-networks] Is this walker or rider down in a tunnel now (shown
    /// in the underground view, like someone on a metro platform)?
    pub fn citizen_in_tunnel(&self, c: &Citizen) -> bool {
        match &c.activity {
            Activity::Traveling { path, idx, .. } if *idx > 0 && *idx < path.len() && c.inside.is_none() => self.leg_in_tunnel(path[*idx - 1], path[*idx], c.pos, c.mode == crate::citizens::TravelMode::Bike),
            _ => false,
        }
    }

    /// [walk-networks] Is someone at `pos` on the leg `from`..`to` down in a
    /// tunnel, so the crossings, level crossings and traffic of the ways
    /// above are nothing to them? A walk-graph leg is when an end node is
    /// below ground. With `along_roads` (a rider's path, laid along the
    /// roads' shoulders), also when the leg runs closely along a walkable
    /// tunnel and along no way at the surface there.
    pub fn leg_in_tunnel(&self, from: Vec2, to: Vec2, pos: Vec2, along_roads: bool) -> bool {
        if self.walk.level_at_node(from) < 0.0 || self.walk.level_at_node(to) < 0.0 {
            return true;
        }
        if !along_roads {
            return false;
        }
        let leg = to - from;
        let len = leg.length();
        let dir = (len > 0.5).then(|| leg / len);
        let mut bore = false;
        for sid in self.roads.segments_near(pos, 12.0) {
            let s = self.roads.segment(sid);
            if s.is_rail() {
                continue;
            }
            let (a, b) = self.roads.segment_points(sid);
            if dir.is_some_and(|d| d.dot((b - a).normalize_or_zero()).abs() < 0.9) {
                continue;
            }
            let reach = s.half_width() + if s.is_street() { crate::zoning::SIDEWALK } else { 0.0 } + 0.5;
            if crate::geom::project_on_segment(pos, a, b).1.distance(pos) > reach {
                continue;
            }
            if !s.tunnel {
                return false;
            }
            bore |= s.walkable();
        }
        bore
    }

    /// [bridge-riders] Is the leg `from`..`to` part of a raised walkway (a
    /// footbridge's stairs or deck, a ring of decks round a junction)? Up
    /// there nobody is in the street below, whatever is under them.
    /// [r4-crossings] A cyclist on a footbridge's stairs or deck (a raised
    /// walkway leg): the bike is wheeled there (`step_rider` slows them to
    /// a walk), so the figure is drawn on foot, not riding up the steps.
    pub fn wheeling_bike(&self, c: &Citizen) -> bool {
        match &c.activity {
            Activity::Traveling { path, idx, .. } if c.mode == crate::citizens::TravelMode::Bike && *idx > 0 && *idx < path.len() => self.leg_raised(path[*idx - 1], path[*idx]),
            _ => false,
        }
    }

    /// [r25-roadfix] (A1) Is the leg `from`..`to` a leg of the walk graph
    /// (both ends exactly on walk nodes)? A bike's own ride runs along the
    /// roads, offset to the shoulder, never through walk nodes; only the
    /// part spliced in to take it over a footbridge (`bike_over_footbridges`:
    /// the stairs, the decks, and round a ring of decks the walkers' way,
    /// pavements included) does. There the rider goes as a walker.
    pub fn leg_on_walk_graph(&self, from: Vec2, to: Vec2) -> bool {
        self.walk.lifted_at_node(from).is_some() && self.walk.lifted_at_node(to).is_some()
    }

    pub fn leg_raised(&self, from: Vec2, to: Vec2) -> bool {
        !self.walk.raised.is_empty() && (self.walk.level_at_node(from) > 0.0 || self.walk.level_at_node(to) > 0.0)
    }

    /// [bridge-riders] The height (absolute, as `road_height`) of someone
    /// at `pos` on the leg `from`..`to` that is not on a raised walkway or
    /// in a tunnel: the raised way they go along (an elevated path or
    /// street, a viaduct, a bridge, a dam's crest), else the ground. None
    /// in a flat city, where every way is at grade.
    ///
    /// [r25-roadfix] (A1) Up a footbridge's stairs or on its deck (or a ring
    /// of decks): the ground plus the walkway's level there, in a flat city
    /// too, so a crossing under the deck is at another level from them.
    /// Coming down the stairs they are back at the street's level near the
    /// foot (within `LEVEL_APART`), so the crossings they really use there
    /// still count.
    pub fn leg_way_height(&self, from: Vec2, to: Vec2, pos: Vec2) -> Option<f32> {
        if self.leg_raised(from, to) {
            let ground = if self.relief { self.ground_height(pos) } else { 0.0 };
            return Some(ground + self.walk.level_on_leg(from, to, pos).max(0.0));
        }
        if !self.relief {
            return None;
        }
        Some(self.way_height_on_leg(from, to, pos).unwrap_or_else(|| self.ground_height(pos)))
    }

    /// [bridge-riders] Is crossing `cr`'s street at another level from
    /// someone at height `z` (`leg_way_height`): a street under the
    /// elevated path or viaduct they ride, or one up on a viaduct over
    /// the street they ride? Then they are not in its road, and its
    /// drivers have nobody there to stop for.
    pub fn crossing_apart_from(&self, cr: u32, z: f32) -> bool {
        let Some(c) = self.walk.crossings.get(cr as usize) else { return false };
        if self.roads.try_segment(c.segment).is_none() {
            return false;
        }
        let (a, b) = self.roads.segment_points(c.segment);
        let (t, _) = crate::geom::project_on_segment(c.mid, a, b);
        (self.road_height(c.segment, t) - z).abs() > crate::pedestrians::LEVEL_APART
    }

    /// How high a walker stands above the ground: up the stairs and on the
    /// deck of a raised walkway, 0 elsewhere.
    pub fn walker_level(&self, c: &Citizen, pos: Vec2) -> f32 {
        if self.walk.raised.is_empty() {
            return 0.0;
        }
        // [walk-networks] Down in a tunnel the way's own height says how
        // deep (`walker_way_height`); this is only ever a lift.
        match &c.activity {
            Activity::Traveling { path, idx, .. } if *idx > 0 && *idx < path.len() => self.walk.level_on_leg(path[*idx - 1], path[*idx], pos).max(0.0),
            _ => 0.0,
        }
    }
}

/// [pt-ux] Lane `k` of approach `ai`: its end and its moves, for the editor.
fn lane_view(net: &crate::traffic::LaneNetwork, ai: usize, k: usize) -> LaneView {
    let l = net.approaches[ai].lanes[k];
    let paths = net.lane_paths(ai, k);
    let lane = &net.lanes[l as usize];
    let n = lane.points.len();
    let end = lane.points.last().copied().unwrap_or_default();
    let dir = if n >= 2 { (lane.points[n - 1] - lane.points[n - 2]).normalize_or_zero() } else { Vec2::ZERO };
    let moves = lane
        .next
        .iter()
        .map(|&c| {
            let con = &net.lanes[c as usize];
            let mut path = con.points.clone();
            // A few metres into the street it leads to, for the direction.
            if let Some(&out) = con.next.first() {
                let exit = &net.lanes[out as usize];
                let mut run = 0.0;
                for w in exit.points.windows(2) {
                    path.push(w[1]);
                    run += w[0].distance(w[1]);
                    if run > 8.0 {
                        break;
                    }
                }
            }
            let p = paths.iter().find(|p| p.connectors.contains(&c));
            MoveView { bit: crate::traffic::turn_bit(con.turn), permitted: con.permitted, path, exit: p.map_or(SegmentId(u32::MAX), |p| p.exit), uturn: con.uturn, on: p.is_some_and(|p| p.on) }
        })
        .collect();
    LaneView { end, dir, moves }
}
