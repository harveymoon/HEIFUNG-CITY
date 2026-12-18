//! [tools] The Intersection editor's side of the world: what a junction
//! (or a lone crosswalk) offers to edit (`IntersectionView`), and the
//! edits: the junction's rule (signals, greens, the left arrow, banned
//! lefts; `Traffic::set_junction_rule`), lane permissions (the player's
//! lane arrows), and crosswalk upgrades (push button, footbridge), paid
//! for and put on the walk graph at once.

use super::*;
use crate::junctions::{CrossingUpgrade, JunctionSettings};
use crate::walk::CrossingKind;

/// [r40-junction] Why a footbridge is refused where it would stand in the road.
pub(super) const FOOTBRIDGE_NO_ROOM: &str = "no room for a footbridge here: no pavement beside the street for its stairs";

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
    pub rule: JunctionSettings,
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
            rule: JunctionSettings::new(c.mid),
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
        let mut rule = self.traffic.junction_rule(at).cloned().unwrap_or_else(|| JunctionSettings::new(at));
        let dirs = net.approach_dirs(&self.roads, k);
        rule.arms = dirs.iter().map(|d| d.1).collect();
        // [r38-traffic] Where the lanes are set by paths, they say whether
        // lefts are closed.
        for (dir, closed, _) in self.path_lefts(k) {
            rule.set_left_forbidden(dir, closed);
        }
        let approaches: Vec<ApproachView> = dirs
            .iter()
            .map(|&(sid, dir)| {
                let ai = net.approaches.iter().position(|a| a.node == inter.node && a.segment == sid);
                let ap = ai.map(|i| &net.approaches[i]);
                ApproachView {
                    segment: sid,
                    dir,
                    name: self.streets.of(sid).map(|st| st.name.clone()).unwrap_or_else(|| format!("Street {}", sid.0)),
                    approach: ai,
                    arrows: ap.map(|a| a.arrows.clone()).unwrap_or_default(),
                    exits: ap.map_or(0, |a| a.exits),
                    fixed: ap.is_some_and(|a| a.fixed),
                    paths: ap.is_some_and(|a| a.paths.is_some()),
                    no_left: ai.is_some_and(|i| net.lefts_closed(i)),
                    priority: if rule.all_way_stop { crate::junctions::ApproachPriority::Stop } else { rule.priority_for(dir) },
                    control: ap.map_or(crate::traffic::Control::Open, |a| a.control),
                    left_possible: ai.is_some_and(|i| net.left_possible(i)),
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
    pub fn set_junction_rule(&mut self, rule: JunctionSettings) -> Result<(), String> {
        let k = self.junction_at(rule.at, 2.0).ok_or("no junction there")?;
        if self.roads.ring_of_node(self.traffic.net.intersections[k].node).is_some() {
            return Err("a roundabout's junctions give way by its own rules".into());
        }
        // [r26-lanepaths] Approaches set by paths follow a left ban, or its
        // lifting, too; a ban kept for when they go back to automatic
        // stays where nothing is asked of their lefts.
        let mut rule = rule;
        let kept = self.traffic.junction_rule(rule.at).cloned().unwrap_or_default();
        let mut change: Vec<(usize, bool)> = Vec::new();
        for (dir, was, ai) in self.path_lefts(k) {
            let now = rule.left_forbidden(dir);
            if now == was {
                rule.set_left_forbidden(dir, kept.left_forbidden(dir));
            } else {
                change.push((ai, now));
            }
        }
        self.traffic.set_junction_rule(&self.roads, rule);
        self.close_or_open_lefts(&change);
        self.refresh_crossings_now();
        self.events.push(SimEvent::RoadsChanged);
        Ok(())
    }

    /// Lane permissions on one approach of junction `k` (leftmost lane
    /// first), or back to the defaults with None.
    pub fn set_lane_permissions(&mut self, k: usize, segment: SegmentId, arrows: Option<Vec<u8>>) -> Result<(), String> {
        let node = self.traffic.net.intersections.get(k).ok_or("no such junction")?.node;
        let auto = arrows.is_none();
        self.traffic.set_lane_use(&self.roads, segment, node, arrows)?;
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
            if let Some(e) = self.footbridge_refusal(k) {
                return Err(e);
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

    /// [r40-junction] Why a footbridge over crossing `k` cannot be built,
    /// if it cannot: no pavement beside the street for its stairs (it
    /// would stand in the road: `footbridge_plan`), or it would stand in
    /// the way of another (`footbridge_clash`). The one check every tool
    /// that builds footbridges asks.
    pub(super) fn footbridge_refusal(&self, k: u32) -> Option<String> {
        match self.walk.footbridge_plan(k, &self.roads) {
            Some((top, stairs)) => self.footbridge_clash(k, top, &stairs),
            None => Some(FOOTBRIDGE_NO_ROOM.to_string()),
        }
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
