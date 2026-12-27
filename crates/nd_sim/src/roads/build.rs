//! Building the network: polylines laid as segments, their ends snapped
//! onto nodes and roads, crossings split into junctions.

use super::*;

/// [interchange] Where a dropped road end lands (`RoadNetwork::end_target`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum EndTarget {
    /// On an existing node.
    Node(NodeId),
    /// On a way, at this parameter and point (it is split there).
    On(SegmentId, f32, Vec2),
}

/// [r47-small] A point a way is laid through: one it was drawn with, or (`crosses`) the
/// place where its line crosses another way at grade.
#[derive(Clone, Copy, Debug)]
struct LinePoint {
    at: Vec2,
    level: f32,
    crosses: bool,
}

impl RoadNetwork {
    /// May a way at `level` (a highway or not) share node `n`? A node with
    /// no ways yet takes anything; otherwise some way there must be one it
    /// could meet at a junction (not grade-separated from it).
    pub(super) fn node_accepts(&self, n: NodeId, level: f32, class: WayClass) -> bool {
        let node = self.node(n);
        let mut alive = node.segments.iter().map(|&s| self.segment(s)).filter(|s| s.alive).peekable();
        if alive.peek().is_none() {
            return true;
        }
        alive.any(|s| !separated(s.class(), node.level, class, level))
    }

    pub(super) fn push_node(&mut self, p: Vec2, level: f32) -> NodeId {
        self.nodes.push(Node { pos: p, segments: Vec::new(), level });
        self.index_node();
        self.pushed.0 += 1;
        NodeId((self.nodes.len() - 1) as u32)
    }

    /// [r47-small] The points a way is laid through: those it was drawn with, and every
    /// place where its line crosses another way at grade. Two lines cross where they cross,
    /// and neither bends for it: the crossing used to go to the nearest point of either
    /// within `SNAP_RADIUS`, and a curve has a point every few meters. So a track made a
    /// step of up to 4 m toward a curved street, or got no crossing at all where the street
    /// ran right over one of its points; and a street across a curve went through two of the
    /// curve's points, two junctions 5 m apart in place of one, with the signals of both in
    /// the middle of the road. A point of the way's own a step from a crossing gives way to
    /// it, and so does an end with nothing behind it (a track keeps its ends).
    fn line_with_crossings(&self, points: &[Vec2], levels: &[f32], kind: RoadKind, class: WayClass) -> Vec<LinePoint> {
        let level = |i: usize| levels.get(i).copied().filter(|l| l.is_finite()).unwrap_or(0.0);
        let mut out: Vec<LinePoint> = Vec::with_capacity(points.len() + 4);
        let last = points.len().saturating_sub(1);
        // The ends lie where they land.
        let lands = |i: usize| (i == 0 || i == last).then(|| self.end_landing_at(points[i], kind, level(i))).flatten();
        let ends = [lands(0), lands(last)];
        let landed = |i: usize| if i == 0 { ends[0] } else if i == last { ends[1] } else { None };
        let place = |i: usize| landed(i).unwrap_or((points[i], level(i)));
        for i in 0..points.len() {
            // (A roundabout keeps its circle: whatever crosses it meets it at its points.)
            if i > 0 && !self.laying_ring {
                let ((pa, la), (pb, lb)) = (place(i - 1), place(i));
                let mut over: Vec<(f32, LinePoint)> = self
                    .segments_in_box(pa.min(pb), pa.max(pb))
                    .filter_map(|sid| {
                        let (p0, p1) = self.segment_points(sid);
                        let (t, u) = crate::geom::segment_intersection_closed(pa, pb, p0, p1, 1e-4)?;
                        let (at, level) = (pa.lerp(pb, t), la + (lb - la) * t);
                        let crosses = !separated(class, level, self.segment(sid).class(), self.segment_level(sid, u));
                        // (Not the way it ends on.)
                        let end = i == 1 && at.distance(pa) < 0.05 || i == last && at.distance(pb) < 0.05;
                        (crosses && !end).then_some((t, LinePoint { at, level, crosses }))
                    })
                    .collect();
                over.sort_by(|x, y| x.0.total_cmp(&y.0));
                for (_, x) in over {
                    // (One right at a point of either line is found from both sides of it.)
                    if !out.iter().rev().take(2).any(|o| o.crosses && o.at.distance(x.at) < 0.05) {
                        out.push(x);
                    }
                }
            }
            out.push(LinePoint { at: points[i], level: level(i), crosses: false });
        }
        let gives_way = |k: usize| {
            let end = if k == 0 { Some(ends[0]) } else if k + 1 == out.len() { Some(ends[1]) } else { None };
            let beside = |o: Option<&LinePoint>| o.is_some_and(|o| o.crosses && o.at.distance(out[k].at) < WELD_RADIUS);
            !out[k].crosses && !end.is_some_and(|landed| landed.is_some() || kind == RoadKind::Rail || out.len() < 4) && (beside(out.get(k + 1)) || k > 0 && beside(out.get(k - 1)))
        };
        let keep: Vec<bool> = (0..out.len()).map(|k| !gives_way(k)).collect();
        let mut keep = keep.into_iter();
        out.retain(|_| keep.next().unwrap_or(true));
        out
    }

    /// [r47-small] Which way the line runs where it crosses another way next to its point `i`,
    /// if that is within a few meters of it.
    fn across(line: &[LinePoint], i: usize) -> Option<Vec2> {
        /// A way crossed at 25 degrees is within the snap radius for this long, m.
        const NEAR: f32 = 12.0;
        let far = |k: &usize| line[*k].at.distance(line[i].at);
        let near = (0..line.len()).filter(|k| line[*k].crosses && far(k) < NEAR).min_by(|j, k| far(j).total_cmp(&far(k)))?;
        Some((line[(near + 1).min(line.len() - 1)].at - line[near.saturating_sub(1)].at).normalize_or_zero())
    }

    /// [r47-small] Which way the one way at node `n` runs, if the node is nothing but a point
    /// of it: no junction, no end, no roundabout and no corner.
    fn mere_point(&self, n: NodeId) -> Option<Vec2> {
        let mut ways = self.node(n).segments.iter().copied().filter(|&s| self.segment(s).alive);
        let (Some(a), Some(b), None) = (ways.next(), ways.next(), ways.next()) else { return None };
        let (da, db) = (self.away_dir(a, n), self.away_dir(b, n));
        let straight = da.dot(db) < -super::KINK.cos() && !self.segment(a).ring && !self.segment(b).ring;
        straight.then(|| (da - db).normalize_or_zero())
    }

    /// [r47-small] Is node `n` nothing but a point of a way that runs across direction `d`?
    /// Then a way in that direction crosses it where the lines cross, and is not drawn to
    /// its points. (One nearly along it is, as ever.)
    fn runs_across(&self, n: NodeId, d: Vec2) -> bool {
        /// The sine of 25 degrees.
        const ALONG: f32 = 0.42;
        self.mere_point(n).is_some_and(|w| w.perp_dot(d).abs() > ALONG)
    }

    /// [r47-small] Node where the way being laid crosses another at `x` on its line (one of
    /// `line_with_crossings`).
    fn cross_at(&mut self, x: Vec2, kind: RoadKind, level: f32, class: WayClass) -> NodeId {
        let m = Vec2::splat(SNAP_EXACT);
        let over = self
            .segments_in_box(x - m, x + m)
            .filter_map(|sid| {
                let (a, b) = self.segment_points(sid);
                let (t, q) = project_on_segment(x, a, b);
                let meets = q.distance(x) < SNAP_EXACT && !separated(class, level, self.segment(sid).class(), self.segment_level(sid, t));
                meets.then_some((q.distance(x), sid))
            })
            .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        match over {
            Some((_, sid)) => self.crossing_node(sid, x, kind, level, class),
            None => self.push_node(x, level),
        }
    }

    /// [r47-small] Node for the crossing at `x` of piece `sid` and a way of `kind` at
    /// `level`. A junction the piece leads to within `SNAP_RADIUS` is the place (a street
    /// drawn a step beside a junction goes through it), and so is its corner, or a junction
    /// of others a step away. Else no line bends: a mere point of the piece's own way a step
    /// from the crossing slides along to it, and so does its end; with neither the piece is
    /// split right there. It lies at the height of the way that was there first, or of the
    /// track (which can't follow a road down its ramp).
    fn crossing_node(&mut self, sid: SegmentId, x: Vec2, kind: RoadKind, level: f32, class: WayClass) -> NodeId {
        let s = self.segment(sid).clone();
        let rail = !Self::joins(s.kind, kind);
        let ways = |net: &Self, n: NodeId| net.node(n).segments.iter().map(|&o| net.segment(o)).filter(|o| o.alive).fold((0, false), |(k, ring), o| (k + 1, ring || o.ring));
        // (Past a street's corner a track goes on straight, and a street that ends right
        // behind one keeps its end.)
        let fixed = |net: &Self, n: NodeId| match ways(net, n) {
            (3.., _) | (_, true) => true,
            (2, _) => !rail && net.mere_point(n).is_none(),
            _ => false,
        };
        let far = |net: &Self, n: NodeId| net.node(n).pos.distance(x);
        let ends = if far(self, s.a) <= far(self, s.b) { [s.a, s.b] } else { [s.b, s.a] };
        if let Some(&n) = ends.iter().find(|&&n| far(self, n) <= SNAP_RADIUS && fixed(self, n) && self.node_accepts(n, level, class)) {
            return n;
        }
        let beside = self.nodes_near(x, WELD_RADIUS).into_iter().map(NodeId).filter(|&n| far(self, n) < WELD_RADIUS && fixed(self, n) && self.node_accepts(n, level, class));
        let beside = beside.min_by(|&p, &q| far(self, p).total_cmp(&far(self, q)));
        let slides = if ways(self, ends[0]).0 == 1 { !rail && far(self, ends[0]) <= SNAP_RADIUS } else { far(self, ends[0]) <= WELD_RADIUS && self.mere_point(ends[0]).is_some() };
        let level = if rail && kind == RoadKind::Rail {
            level
        } else {
            let (a, b) = self.segment_points(sid);
            self.segment_level(sid, project_on_segment(x, a, b).0)
        };
        if beside.is_none() && slides {
            self.slide(ends[0], x, level);
            return ends[0];
        }
        let n = beside.unwrap_or_else(|| self.push_node(x, level));
        self.split_segment(sid, n);
        n
    }

    /// [r47-small] Move node `n` to `to`, with the ends of its ways.
    fn slide(&mut self, n: NodeId, to: Vec2, level: f32) {
        if self.node(n).pos == to {
            return;
        }
        for s in self.node(n).segments.clone() {
            self.touch(s);
        }
        (self.nodes[n.0 as usize].pos, self.nodes[n.0 as usize].level) = (to, level);
        // (Both grids go by where things are.)
        self.node_index.take();
        self.index.take();
    }

    /// Node for an interior vertex: only a node its kind can join at its
    /// level, so a street vertex passing near the track does not become a
    /// crossing, nor a viaduct vertex over a street a junction. `across`: the
    /// line's direction where it crosses another way near by (`runs_across`).
    fn get_or_add_node_kind(&mut self, p: Vec2, kind: RoadKind, level: f32, class: WayClass, across: Option<Vec2>) -> NodeId {
        if let Some(id) = self.node_near_kind_where(p, SNAP_RADIUS, kind, |net, n| net.node_accepts(n, level, class) && !across.is_some_and(|d| net.runs_across(n, d))) {
            return id;
        }
        // [interchange] A vertex right on a node (the tool snaps a click to
        // it) meets it deliberately: a street's control point on the end of
        // a ramp is the ramp's terminal junction, though the street only
        // passes slip roads it crosses.
        if let Some(id) = self.node_near_kind_where(p, SNAP_EXACT, kind, |net, n| net.node_accepts(n, level, class.snapped())) {
            return id;
        }
        // A vertex lying on a way it may join (a height sample of one road
        // falling on another) splits it there.
        let on = self.nearest_where(p, |s| s.alive && Self::joins(s.kind, kind)).filter(|&(sid, t, q)| q.distance(p) < 0.5 && !separated(self.segment(sid).class(), self.segment_level(sid, t), class.snapped(), level));
        let id = self.push_node(p, level);
        if let Some((sid, _, _)) = on {
            self.split_segment(sid, id);
        }
        id
    }

    /// Node for a road end: an existing node nearby, else a new node on the
    /// nearest road within `radius` (splitting it into a junction), else a
    /// fresh node at `p` at `level`. A dropped end joins whatever it was
    /// dropped on, at that road's level (that is how ramps meet highways).
    /// `own` are the pieces already laid for this same way: its far end
    /// never snaps back onto them (a curve's last sample is closer to the
    /// one before it than the snap radius). See [`RoadNetwork::end_target`]
    /// for which way it picks.
    pub(super) fn end_node(&mut self, p: Vec2, radius: f32, kind: RoadKind, level: f32, own: &[SegmentId]) -> NodeId {
        // Its own start stays a target, so a closed loop (a ring) closes.
        let start = own.first().map(|&s| self.segment(s).a);
        // [r4-flags-look] (flag day 8 at (279,493)) Only the way's own
        // pieces near its end are left out: a road that loops back and
        // ends by an earlier stretch of itself joins it in a junction, as
        // it would join any other road. Its end used to stand 1.9 m from
        // its own vertex, two nodes side by side, the lanes overlapping
        // with no junction (the piece "went underneath the intersection").
        let mut near_end: Vec<NodeId> = Vec::new();
        let mut back = own.last().map_or(0.0, |&s| self.node(self.segment(s).b).pos.distance(p));
        for &s in own.iter().rev() {
            if back > OWN_END_REACH {
                break;
            }
            let sg = self.segment(s);
            near_end.extend([sg.a, sg.b]);
            back += self.node(sg.a).pos.distance(self.node(sg.b).pos);
        }
        let own_nodes: Vec<NodeId> = near_end.into_iter().filter(|&n| Some(n) != start).collect();
        match self.end_target(p, radius, kind, level, &own_nodes) {
            Some(EndTarget::Node(id)) => id,
            Some(EndTarget::On(sid, t, q)) => {
                let at = self.segment_level(sid, t);
                let id = self.push_node(q, at);
                self.split_segment(sid, id);
                id
            }
            None => self.push_node(p, level),
        }
    }

    /// [interchange] Where an end of a way of `kind` drawn at `level` and
    /// dropped at `p` lands: a node within `SNAP_RADIUS`, else a point on a
    /// way within `radius` (a node within `SNAP_RADIUS` of that point if
    /// there is one), else nowhere. A path end reaches a street out to the
    /// back of its pavement, however wide the street. Of what is in reach, a way at about the
    /// end's own level (`GRADE_SEPARATION`) wins: an end dropped where a
    /// viaduct passes over a street joins the one it was drawn at, and a
    /// ramp end at a street under the highway lands on the street, never on
    /// the deck overhead (it used to take the nearest node of any level).
    /// Only with nothing at its level in reach does it come up or down to
    /// a way at another level (a raised road ramps down to the road it is
    /// dropped on). A path lands on the highway or a slip road only with no
    /// other way in reach (a footpath dropped by an on-ramp beside the
    /// street the ramp leaves used to split the ramp, leading walkers onto
    /// it; it now joins the street).
    pub(super) fn end_target(&self, p: Vec2, radius: f32, kind: RoadKind, level: f32, own_nodes: &[NodeId]) -> Option<EndTarget> {
        let foot = kind == RoadKind::Path;
        let seg_ok = |s: &Segment| s.alive && Self::joins(s.kind, kind) && !(own_nodes.contains(&s.a) || own_nodes.contains(&s.b));
        // A node is a target when some way of it may take the end (for a
        // path on the walkers' pass, a way that is not a motorway).
        let node_ok = |net: &Self, n: NodeId, walk: bool| {
            if own_nodes.contains(&n) {
                return false;
            }
            let node = net.node(n);
            let mut alive = node.segments.iter().map(|&s| net.segment(s)).filter(|s| s.alive).peekable();
            alive.peek().is_none() || alive.any(|s| Self::joins(s.kind, kind) && !(walk && s.is_motorway()))
        };
        let at_level = |l: f32| (l - level).abs() < GRADE_SEPARATION;
        let node_level = |net: &Self, n: NodeId| {
            let node = net.node(n);
            if node.segments.iter().any(|&s| net.segment(s).alive) {
                Some(node.level)
            } else {
                None
            }
        };
        // [r10-walk-kerb] A path end on a street's pavement is in reach of
        // that street however wide it is: the Path tool puts it there
        // (`pavement_snap`, the half width plus 1.8 m out), 10.3 m from the
        // centre line of a 2+2 avenue, past `radius`. Harvey's paths to
        // Kessler Avenue (flag day 80) stopped on its kerb with no node, a
        // dead end on foot that looked joined.
        let reach = |s: &Segment| if foot && s.is_street() && !s.is_motorway() { radius.max(s.half_width() + crate::zoning::SIDEWALK) } else { radius };
        let look = if foot { radius.max(PAVEMENT_REACH_MAX) } else { radius };
        // Ways within reach, nearest first: (distance, segment, t, point).
        let lo = p - Vec2::splat(look);
        let hi = p + Vec2::splat(look);
        let mut ways: Vec<(f32, SegmentId, f32, Vec2)> = self
            .segments_in_box(lo, hi)
            .filter(|&sid| seg_ok(self.segment(sid)))
            .map(|sid| {
                let (a, b) = self.segment_points(sid);
                let (t, q) = project_on_segment(p, a, b);
                (q.distance(p), sid, t, q)
            })
            .filter(|w| w.0 <= reach(self.segment(w.1)))
            .collect();
        ways.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        // Passes: at its own level first; for a path, a way that is not
        // the highway or a slip road first (it lands on one only with
        // nothing else in reach; the walk graph stops short of it).
        let passes: &[(bool, bool)] = if foot { &[(true, true), (true, false), (false, true), (false, false)] } else { &[(true, false), (false, false)] };
        for &(same_level, walk) in passes {
            let level_ok = |l: Option<f32>| l.is_none_or(|l| !same_level || at_level(l));
            if let Some(id) = self.node_near_kind_where(p, SNAP_RADIUS, kind, |net, n| node_ok(net, n, walk) && level_ok(node_level(net, n))) {
                return Some(EndTarget::Node(id));
            }
            if let Some(&(_, sid, t, q)) = ways.iter().find(|w| level_ok(Some(self.segment_level(w.1, w.2))) && !(walk && self.segment(w.1).is_motorway())) {
                let l = self.segment_level(sid, t);
                if let Some(id) = self.node_near_kind_where(q, SNAP_RADIUS, kind, |net, n| node_ok(net, n, walk) && node_level(net, n).is_none_or(|nl| (nl - l).abs() < GRADE_SEPARATION)) {
                    return Some(EndTarget::Node(id));
                }
                return Some(EndTarget::On(sid, t, q));
            }
        }
        None
    }

    /// [r4-crossings] Where a path end dropped at `p` (at `level`) should
    /// be put so it meets the street it lands on at one of the street's
    /// nodes: an end of the piece it lands on closer than `MIN_PIECE` (no
    /// stub cut off the street), or one within `PATH_MEETS` where another
    /// path already meets the street (paths to either pavement a few steps
    /// apart meet it at one point and share one crossing). None when it
    /// lands on no street, or the street is cut there as before. The
    /// drawing tools put the end there (`World::add_gesture`), so roads
    /// already drawn lay as they always did.
    pub fn path_end_join(&self, p: Vec2, level: f32) -> Option<Vec2> {
        let Some(EndTarget::On(sid, t, q)) = self.end_target(p, END_SNAP_RADIUS, RoadKind::Path, level, &[]) else { return None };
        let s = self.segment(sid);
        if !s.is_street() || s.is_motorway() {
            return None;
        }
        let l = self.segment_level(sid, t);
        let has_path = |n: NodeId| self.node(n).segments.iter().any(|&o| self.segment(o).alive && self.segment(o).kind == RoadKind::Path);
        [s.a, s.b]
            .into_iter()
            .map(|n| (self.node(n).pos.distance(q), n))
            .filter(|&(d, n)| (d < MIN_PIECE || (d <= PATH_MEETS && has_path(n))) && (self.node(n).level - l).abs() < GRADE_SEPARATION)
            .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)))
            .map(|(_, n)| self.node(n).pos)
    }

    /// [tools] Where an end of a way dropped at `p` lands and the level it
    /// takes there, as `add_polyline_levels` lays it (`end_node`): a node
    /// within `SNAP_RADIUS` (its level), else a point on a road within
    /// `END_SNAP_RADIUS` (that road's level there), else None (the end stays
    /// where and how it was drawn). A raised road dropped on a road at grade
    /// ends on that road: its deck ramps down to it.
    pub fn end_landing(&self, p: Vec2, kind: RoadKind) -> Option<(Vec2, f32)> {
        self.end_landing_at(p, kind, 0.0)
    }

    /// [interchange] [`RoadNetwork::end_landing`] for an end drawn at
    /// `level`: a way at about that level wins over one at another
    /// (`end_target`).
    pub fn end_landing_at(&self, p: Vec2, kind: RoadKind, level: f32) -> Option<(Vec2, f32)> {
        match self.end_target(p, END_SNAP_RADIUS, kind, level, &[])? {
            EndTarget::Node(id) => {
                let n = self.node(id);
                n.segments.iter().any(|&s| self.segment(s).alive).then_some((n.pos, n.level))
            }
            EndTarget::On(sid, t, q) => Some((q, self.segment_level(sid, t))),
        }
    }

    /// [tools] A way's points and levels as the network lays it: each end
    /// that lands on a road (`end_landing`) at that road's point and level.
    pub fn as_built(&self, points: &[Vec2], levels: &[f32], kind: RoadKind) -> (Vec<Vec2>, Vec<f32>) {
        let mut pts = points.to_vec();
        let mut lv: Vec<f32> = (0..points.len()).map(|i| levels.get(i).copied().unwrap_or(0.0)).collect();
        let n = pts.len();
        if n >= 2 {
            for i in [0, n - 1] {
                if let Some((q, l)) = self.end_landing_at(pts[i], kind, lv[i]) {
                    pts[i] = q;
                    lv[i] = l;
                }
            }
        }
        (pts, lv)
    }

    /// Where a road end dropped at `p` would land: a node, a point on a road,
    /// or `p` itself. Used by the tools to show the snap before committing.
    pub fn snap_point(&self, p: Vec2, radius: f32) -> (Vec2, bool) {
        self.snap_point_kind(p, radius, RoadKind::Street)
    }

    /// [r4-ramp] Where a drawing tool's point dropped at `p` snaps onto a
    /// way of `kind`, and that way's level there: a node within `radius`,
    /// else the nearest point on a way within its half width plus `radius`
    /// (the reach of `snap_point_kind`). Of what is in reach, a way at about
    /// `level` (`GRADE_SEPARATION`) wins: a point drawn at grade where a
    /// viaduct passes over a street lands on the street, one drawn at the
    /// deck's level on the deck. With nothing at that level in reach, `any`
    /// takes the nearest way at another level (the end of a ramp or a
    /// portal: it climbs or dips to the road it is put on, as the network
    /// lays it, `end_target`); without `any` the point snaps to nothing (a
    /// road drawn under a viaduct passes under it).
    pub fn snap_point_level(&self, p: Vec2, radius: f32, kind: RoadKind, level: f32, any: bool) -> Option<(Vec2, f32)> {
        let at_level = |l: f32| (l - level).abs() < GRADE_SEPARATION;
        let live = |net: &Self, n: NodeId| net.node(n).segments.iter().any(|&s| net.segment(s).alive);
        let mut ways: Vec<(f32, SegmentId, f32, Vec2)> = self
            .segments_near(p, radius + 30.0)
            .into_iter()
            .filter(|&sid| Self::joins(self.segment(sid).kind, kind))
            .map(|sid| {
                let (a, b) = self.segment_points(sid);
                let (t, q) = project_on_segment(p, a, b);
                (q.distance(p), sid, t, q)
            })
            .filter(|w| w.0 <= self.segment(w.1).half_width() + radius)
            .collect();
        ways.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        let passes: &[bool] = if any { &[true, false] } else { &[true] };
        for &same_level in passes {
            let ok = |l: f32| !same_level || at_level(l);
            if let Some(id) = self.node_near_kind_where(p, radius, kind, |net, n| !live(net, n) || ok(net.node(n).level)) {
                let n = self.node(id);
                return Some((n.pos, if live(self, id) { n.level } else { level }));
            }
            if let Some(&(_, sid, t, q)) = ways.iter().find(|w| ok(self.segment_level(w.1, w.2))) {
                return Some((q, self.segment_level(sid, t)));
            }
        }
        None
    }

    /// Track ends join track; road and path ends join roads and paths.
    pub fn snap_point_kind(&self, p: Vec2, radius: f32, kind: RoadKind) -> (Vec2, bool) {
        if let Some(id) = self.node_near_kind(p, radius, kind) {
            return (self.node(id).pos, true);
        }
        if let Some((sid, _, q)) = self.nearest_of_kind(p, kind) {
            if q.distance(p) <= self.segment(sid).half_width() + radius {
                return (q, true);
            }
        }
        (p, false)
    }

    /// [fix/roads-tools] Where a footpath point dropped at `p` lands when
    /// a street is the nearest way (within its half width plus `reach`):
    /// on that street's pavement, on the side `p` is, not on the street's
    /// centre or its junction node (flag G12: paths ended in the middle of
    /// the junction). With the level of the street there. None when a
    /// path is nearer, or no street in reach.
    pub fn pavement_snap(&self, p: Vec2, reach: f32) -> Option<(Vec2, f32)> {
        let (sid, t, q) = self.nearest_where(p, |s| s.is_street() && !s.fronts_nothing())?;
        let seg = self.segment(sid);
        let hw = seg.half_width();
        let d = q.distance(p);
        if d > hw + crate::zoning::SIDEWALK + reach {
            return None;
        }
        if let Some((_, _, pq)) = self.nearest_where(p, |s| s.kind == RoadKind::Path) {
            if pq.distance(p) < (d - hw).max(0.0) + 0.5 {
                return None;
            }
        }
        let (a, b) = self.segment_points(sid);
        let len = a.distance(b);
        let dir = (b - a).normalize_or_zero();
        let right = Vec2::new(-dir.y, dir.x);
        let side = if (p - q).dot(right) < 0.0 { -1.0 } else { 1.0 };
        // Clear of the junction at either end, so the end is joined to the
        // street beside it, never folded into the junction's node.
        let keep = SNAP_RADIUS + 1.0;
        let along = if len > keep * 2.0 { (t * len).clamp(keep, len - keep) } else { len * 0.5 };
        Some((a + dir * along + right * side * (hw + crate::zoning::SIDEWALK * 0.55), self.segment_level(sid, along / len.max(1e-3))))
    }

    /// [r42-hkbugs] (B8) The end of a street that goes nowhere (a pier's or
    /// a station's stub, a dead end) nearest `p` within `reach`, with its
    /// level: a footpath dropped there carries the street on from its end,
    /// where the "connect here" marker stands, instead of landing on the
    /// sidewalk 6 to 9 m back along its side.
    pub fn dead_end_near(&self, p: Vec2, reach: f32) -> Option<(Vec2, f32)> {
        self.nodes_near(p, reach)
            .into_iter()
            .map(|i| &self.nodes[i as usize])
            .filter(|n| {
                let mut on = n.segments.iter().map(|&s| self.segment(s)).filter(|s| s.alive);
                matches!((on.next(), on.next()), (Some(s), None) if s.is_street() && !s.fronts_nothing())
            })
            .map(|n| (n.pos.distance(p), n))
            .filter(|(d, _)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, n)| (n.pos, n.level))
    }

    /// Whether ways of two kinds may share an end node.
    pub fn joins(a: RoadKind, b: RoadKind) -> bool {
        (a == RoadKind::Rail) == (b == RoadKind::Rail)
    }

    /// Nearest node within `radius` that carries a way `kind` can join
    /// (a node with no ways yet joins anything).
    pub(super) fn node_near_kind(&self, p: Vec2, radius: f32, kind: RoadKind) -> Option<NodeId> {
        self.node_near_kind_where(p, radius, kind, |_, _| true)
    }

    pub(super) fn node_near_kind_where(&self, p: Vec2, radius: f32, kind: RoadKind, keep: impl Fn(&Self, NodeId) -> bool) -> Option<NodeId> {
        let mut best: Option<(f32, NodeId)> = None;
        // [r21-speed] Nodes far off on either axis are passed over without
        // the square root (every road laid scans every node, twice per
        // vertex: a third of laying a big city's roads). The margin keeps
        // it exact: anything it skips is surely further than `radius`.
        let reach = radius * 1.001 + 0.01;
        for i in self.nodes_near(p, radius) {
            let (i, n) = (i as usize, &self.nodes[i as usize]);
            if (n.pos.x - p.x).abs() > reach || (n.pos.y - p.y).abs() > reach {
                continue;
            }
            let d = n.pos.distance(p);
            if d > radius {
                continue;
            }
            let alive: Vec<_> = n.segments.iter().filter(|&&s| self.segment(s).alive).collect();
            if !alive.is_empty() && !alive.iter().any(|&&s| Self::joins(self.segment(s).kind, kind)) {
                continue;
            }
            if best.is_some_and(|(bd, _)| d >= bd) || !keep(self, NodeId(i as u32)) {
                continue;
            }
            best = Some((d, NodeId(i as u32)));
        }
        best.map(|(_, id)| id)
    }

    pub(super) fn find_link(&self, a: NodeId, b: NodeId) -> Option<SegmentId> {
        self.node(a).segments.iter().copied().find(|&sid| {
            let s = self.segment(sid);
            s.alive && ((s.a == a && s.b == b) || (s.a == b && s.b == a))
        })
    }

    pub(super) fn link(&mut self, a: NodeId, b: NodeId, lanes_fwd: u8, lanes_bwd: u8, kind: RoadKind) -> SegmentId {
        if let Some(existing) = self.find_link(a, b) {
            return existing;
        }
        self.segments.push(Segment { a, b, lanes_fwd, lanes_bwd, alive: true, kind, bridge: false, viaduct: false, tunnel: false, ring: self.laying_ring, ramp: false, car_only: self.laying_use, full_headroom: !self.laying_legacy, way: self.laying_way, surface: if kind == RoadKind::Street { self.laying_surface } else { WaySurface::Paved } });
        let id = SegmentId((self.segments.len() - 1) as u32);
        self.pushed.1 += 1;
        self.touch(id);
        // [r28-plancheck] The new piece goes into the segment grid as it is
        // (laying a big city's roads rebuilt the whole grid for every piece:
        // most of `lay_roads`); a piece past its extent rebuilds it.
        let (pa, pb) = (self.node(a).pos, self.node(b).pos);
        if let Some(grid) = self.index.get_mut() {
            if grid.len() + 1 != self.segments.len() || !grid.push((pa.min(pb), pa.max(pb))) {
                self.index.take();
            }
        }
        self.nodes[a.0 as usize].segments.push(id);
        self.nodes[b.0 as usize].segments.push(id);
        id
    }

    /// [r47-small] `pieces` alone, as a network of their own (a planned road's hologram).
    pub fn alone(&self, pieces: &[SegmentId]) -> RoadNetwork {
        let mut net = RoadNetwork::default();
        let mut nodes: std::collections::BTreeMap<NodeId, NodeId> = Default::default();
        for s in pieces.iter().map(|&sid| self.segment(sid)) {
            let [a, b] = [s.a, s.b].map(|n| *nodes.entry(n).or_insert_with(|| net.push_node(self.node(n).pos, self.node(n).level)));
            let id = net.link(a, b, s.lanes_fwd, s.lanes_bwd, s.kind);
            net.segments[id.0 as usize].car_only = s.car_only;
        }
        net.classify();
        net
    }

    /// [r30-roads] Piece `sid` as it is now, in order from its `a` to its
    /// `b`: itself while it is alive; split since (`split_segment`), the
    /// live pieces of its two halves. Empty when it is gone otherwise.
    pub fn live_pieces_of(&self, sid: SegmentId) -> Vec<SegmentId> {
        let Some(s) = self.segments.get(sid.0 as usize) else { return Vec::new() };
        if s.alive {
            return vec![sid];
        }
        // `split_segment` links (a, at) then (at, b) right after it died.
        let n = self.segments.len() as u32;
        let first = (sid.0 + 1..n.saturating_sub(1)).find(|&i| {
            let (x, y) = (&self.segments[i as usize], &self.segments[i as usize + 1]);
            x.a == s.a && y.b == s.b && x.b == y.a && x.way == s.way && y.way == s.way
        });
        match first {
            Some(i) => {
                let mut out = self.live_pieces_of(SegmentId(i));
                out.extend(self.live_pieces_of(SegmentId(i + 1)));
                out
            }
            None => Vec::new(),
        }
    }

    pub(super) fn split_segment(&mut self, sid: SegmentId, at: NodeId) {
        let s = self.segments[sid.0 as usize].clone();
        // The dead piece stays in the grid: every query skips dead pieces.
        self.segments[sid.0 as usize].alive = false;
        self.touch(sid);
        for n in [s.a, s.b] {
            self.nodes[n.0 as usize].segments.retain(|&x| x != sid);
        }
        let first = self.link(s.a, at, s.lanes_fwd, s.lanes_bwd, s.kind);
        let second = self.link(at, s.b, s.lanes_fwd, s.lanes_bwd, s.kind);
        for id in [first, second] {
            // (A piece already there between those nodes is given these too.)
            self.touch(id);
            self.segments[id.0 as usize].bridge = s.bridge;
            self.segments[id.0 as usize].viaduct = s.viaduct;
            self.segments[id.0 as usize].tunnel = s.tunnel;
            self.segments[id.0 as usize].ring = s.ring;
            self.segments[id.0 as usize].ramp = s.ramp;
            // [r19-ramp] The pieces keep the split way's own use. `link`
            // gives a new piece the use of the way being laid, so a car-only
            // slip road ending on a Mixed avenue made the avenue's pieces
            // car-only: they fronted nothing and every lot, zone and site
            // along them went (Harvey's Zenith Esplanade, flag day 7).
            self.segments[id.0 as usize].car_only = s.car_only;
            self.segments[id.0 as usize].full_headroom = s.full_headroom;
            self.segments[id.0 as usize].way = s.way;
            self.segments[id.0 as usize].surface = s.surface;
        }
    }

    /// [r4-flags-sim] Street nodes left a few metres apart at about the
    /// same level become one junction. Harvey's Pylon Boulevard ended on
    /// the start of an on-ramp 2.2 m from where the avenue beside it had a
    /// vertex: the avenue only meets a ramp's node when a vertex lies right
    /// on it (`SNAP_EXACT`), so the boulevard joined the ramp alone and the
    /// avenue ran past "underneath" it (flags day 8), and his bus line
    /// could not turn from one onto the other ("one-way street", day 13).
    /// Two street nodes this close always share asphalt. Whether any were
    /// joined.
    pub fn weld_close_street_nodes(&mut self) -> bool {
        self.weld_close_street_nodes_from(0)
    }

    /// [r30-roads] `weld_close_street_nodes` for the nodes from `from` on
    /// (a way just laid into a network welded already: the preview), each
    /// welded with any node near it: the pairs the whole pass would weld,
    /// without visiting every node of the city.
    pub fn weld_close_street_nodes_from(&mut self, from: usize) -> bool {
        let street_at = |net: &Self, n: usize| net.nodes[n].segments.iter().any(|&s| {
            let g = net.segment(s);
            g.alive && g.is_street() && !g.is_motorway()
        });
        let near = |net: &Self, p: Vec2| -> Vec<usize> {
            net.segments_in_box(p - Vec2::splat(WELD_RADIUS + 1.0), p + Vec2::splat(WELD_RADIUS + 1.0)).flat_map(|s| [net.segment(s).a.0 as usize, net.segment(s).b.0 as usize]).collect()
        };
        let firsts: Vec<usize> = if from == 0 {
            (0..self.nodes.len()).collect()
        } else {
            let mut v: Vec<usize> = (from..self.nodes.len()).flat_map(|n| near(self, self.nodes[n].pos).into_iter().chain([n])).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let mut welded = false;
        for a in firsts {
            if !street_at(self, a) {
                continue;
            }
            let pa = self.nodes[a].pos;
            let la = self.nodes[a].level;
            let close: Vec<usize> = near(self, pa)
                .into_iter()
                .filter(|&b| b > a && (a >= from || b >= from) && self.nodes[b].pos.distance(pa) < WELD_RADIUS && (self.nodes[b].level - la).abs() < 0.5)
                .collect();
            for b in close {
                if self.nodes[b].segments.is_empty() || !street_at(self, b) {
                    continue;
                }
                // Not two ends of one piece (that piece is the street).
                if self.nodes[b].segments.iter().any(|&s| self.nodes[a].segments.contains(&s)) {
                    continue;
                }
                self.drop_way_between(b, a);
                let moved = std::mem::take(&mut self.nodes[b].segments);
                for s in moved {
                    self.dirty.push(s.0);
                    let seg = &mut self.segments[s.0 as usize];
                    if seg.a.0 as usize == b {
                        seg.a = NodeId(a as u32);
                    }
                    if seg.b.0 as usize == b {
                        seg.b = NodeId(a as u32);
                    }
                    self.nodes[a].segments.push(s);
                }
                self.drop_doubles(a);
                self.index.take();
                self.version += 1;
                welded = true;
            }
        }
        welded
    }

    /// [r46-tables] Two nodes about to become one junction: a short street that runs
    /// from the one to the other, with nothing else on its way, goes. A road that bends
    /// right over a crossing has a vertex over each street it passes, some before its
    /// bend and some after. Once those were one, the pieces between them ran there and
    /// back along the same line, and the junction was made as large as two streets
    /// need that part at an angle of nothing: up to 1,800 km. Laying its asphalt never
    /// ended.
    fn drop_way_between(&mut self, b: usize, a: usize) {
        /// About as long as a junction is wide, m.
        const SHORT: f32 = 20.0;
        for first in self.nodes[b].segments.clone() {
            let (mut here, mut sid, mut len, mut way) = (NodeId(b as u32), first, 0.0, Vec::new());
            let short = loop {
                let s = self.segment(sid);
                if !s.alive || !s.is_street() || way.contains(&sid) {
                    break false;
                }
                let on = if s.a == here { s.b } else { s.a };
                len += self.node(here).pos.distance(self.node(on).pos);
                way.push(sid);
                if on.0 as usize == a || len > SHORT {
                    break len <= SHORT;
                }
                let mut others = self.node(on).segments.iter().copied().filter(|&o| o != sid && self.segment(o).alive);
                let (Some(next), None) = (others.next(), others.next()) else { break false };
                (here, sid) = (on, next);
            };
            if short {
                way.into_iter().for_each(|s| self.drop_piece(s));
            }
        }
    }

    /// [r46-tables] Of two streets straight from node `a` to the same other node, which
    /// lie on one another, the one goes that has no lane the other has not.
    fn drop_doubles(&mut self, a: usize) {
        let at = NodeId(a as u32);
        // Where it leads, and its lanes out from `a` and back.
        let leads = |net: &Self, s: SegmentId| {
            let g = net.segment(s);
            (g.alive && g.is_street()).then(|| if g.a == at { (g.b, g.lanes_fwd, g.lanes_bwd) } else { (g.a, g.lanes_bwd, g.lanes_fwd) })
        };
        let mut kept: Vec<SegmentId> = Vec::new();
        for s in self.nodes[a].segments.clone() {
            let Some((to, out, back)) = leads(self, s) else { continue };
            let other = kept.iter().position(|&k| leads(self, k).is_some_and(|k| k.0 == to));
            match other.map(|i| (i, leads(self, kept[i]).expect("a street kept"))) {
                Some((_, (_, o, b))) if out <= o && back <= b => self.drop_piece(s),
                Some((i, (_, o, b))) if o <= out && b <= back => {
                    let gone = std::mem::replace(&mut kept[i], s);
                    self.drop_piece(gone);
                }
                _ => kept.push(s),
            }
        }
    }

    fn drop_piece(&mut self, s: SegmentId) {
        let g = &mut self.segments[s.0 as usize];
        g.alive = false;
        for n in [g.a, g.b] {
            self.nodes[n.0 as usize].segments.retain(|&x| x != s);
        }
        self.touch(s);
    }

    /// Add a road along `points`. Crossing existing segments splits them so
    /// intersections become real nodes. Returns the created segments.
    pub fn add_polyline(&mut self, points: &[Vec2], lanes_fwd: u8, lanes_bwd: u8) -> Vec<SegmentId> {
        self.add_polyline_kind(points, lanes_fwd, lanes_bwd, RoadKind::Street)
    }

    /// Add a road or path along `points`, at grade.
    pub fn add_polyline_kind(&mut self, points: &[Vec2], lanes_fwd: u8, lanes_bwd: u8, kind: RoadKind) -> Vec<SegmentId> {
        self.add_polyline_levels(points, &[], lanes_fwd, lanes_bwd, kind)
    }

    /// [w1-roads] [`RoadNetwork::add_polyline_levels`] for a road with its
    /// use set (`car_only`: see [`Segment::car_only`]).
    pub fn add_polyline_use(&mut self, points: &[Vec2], levels: &[f32], lanes_fwd: u8, lanes_bwd: u8, kind: RoadKind, car_only: Option<bool>) -> Vec<SegmentId> {
        self.laying_use = if kind == RoadKind::Street { car_only } else { None };
        let out = self.add_polyline_levels(points, levels, lanes_fwd, lanes_bwd, kind);
        self.laying_use = None;
        out
    }

    /// Add a way along `points` with a level per point (metres above the
    /// ground; missing levels are 0). Ways it crosses at about its level
    /// are split into junctions; ways it crosses well above or below it
    /// (`grade_separated`) are not: the upper of the two gets a vertex at
    /// the crossing instead, so it can be lifted clear of the lower.
    pub fn add_polyline_levels(&mut self, points: &[Vec2], levels: &[f32], lanes_fwd: u8, lanes_bwd: u8, kind: RoadKind) -> Vec<SegmentId> {
        let mut out = Vec::new();
        self.laying_ring = crate::prof!("ap_ring_way", self.is_ring_way(points, lanes_fwd, lanes_bwd, kind));
        let class = WaySpec { kind, lanes_fwd, lanes_bwd, car_only: self.laying_use, ring: self.laying_ring, surface: self.laying_surface }.laying().class();
        let line = crate::prof!("ap_crossings", self.line_with_crossings(points, levels, kind, class));
        let last = line.len().saturating_sub(1);
        let mut before: Option<NodeId> = None;
        for (i, w) in line.windows(2).enumerate() {
            if w[0].at.distance(w[1].at) < 0.5 {
                continue;
            }
            let a = before.unwrap_or_else(|| crate::prof!("ap_nodes", self.node_of(&line, i, kind, class, &[])));
            let mut b = crate::prof!("ap_nodes", self.node_of(&line, i + 1, kind, class, &out));
            if b == a && i + 1 < last && !w[1].crosses && self.goes_on_from(a, &line, i + 1, kind) {
                b = self.push_node(w[1].at, w[1].level);
            }
            out.extend(crate::prof!("ap_add_segment", self.add_segment_between(a, b, lanes_fwd, lanes_bwd, kind)));
            before = Some(b);
        }
        if kind != RoadKind::Rail {
            crate::prof!("ap_weld_own", self.weld_own_ends(&mut out));
        }
        self.laying_ring = false;
        if !out.is_empty() {
            self.version += 1;
            crate::prof!("ap_classify", self.classify());
        }
        out
    }

    /// The node for point `i` of the way being laid, whose pieces so far are `own`. Road ends
    /// snap onto whatever road they were dropped near so a T-junction forms; interior
    /// points only split roads they cross.
    fn node_of(&mut self, line: &[LinePoint], i: usize, kind: RoadKind, class: WayClass, own: &[SegmentId]) -> NodeId {
        let LinePoint { at, level, crosses } = line[i];
        if crosses {
            self.cross_at(at, kind, level, class)
        } else if i == 0 || i + 1 == line.len() {
            self.end_node(at, END_SNAP_RADIUS, kind, level, own)
        } else {
            self.get_or_add_node_kind(at, kind, level, class, Self::across(line, i))
        }
    }

    /// Is point `i` of the way being laid, within `SNAP_RADIUS` of its last place `a`, a
    /// place of its own: the next point of a curve, or the first one behind a crossing?
    fn goes_on_from(&self, a: NodeId, line: &[LinePoint], i: usize, kind: RoadKind) -> bool {
        if line[i - 1].crosses && line[i - 1].at == self.node(a).pos {
            return line[i - 1].at.distance(line[i].at) >= WELD_RADIUS;
        }
        kind == RoadKind::Street && self.goes_around(a, [i.saturating_sub(2), i - 1, i, i + 1].map(|k| line[k].at))
    }

    /// [r46-bends] Is `on[2]`, laid within `SNAP_RADIUS` of the street's own last place `a`,
    /// a place of its own: the next point of a curve (`on`: the points around it), at least
    /// `WELD_RADIUS` on? Such points became one place, so every curve in pieces of 4 m, as
    /// `around_corners` lays them for a two-lane street, was built from every other point:
    /// it turned by 30 degrees at a time where the plan showed 15. (A curve turns again a
    /// short piece before or after. One bend by itself right behind the end of a bridge is
    /// still laid there: a piece of 4 m between the two is of no use to anyone.)
    fn goes_around(&self, a: NodeId, on: [Vec2; 4]) -> bool {
        let turns = |k: usize| super::bends::turn(on[k] - on[k - 1], on[k + 1] - on[k]).abs() > 0.05;
        let short = |k: usize| on[k].distance(on[k + 1]) < 2.0 * SNAP_RADIUS;
        // (Not where another way joins it: the room of a junction takes a piece that short.)
        let ways = self.node(a).segments.iter().filter(|&&s| self.segment(s).alive).count();
        ways < 2 && self.node(a).pos.distance(on[2]) >= WELD_RADIUS && (on[0] != on[1] && short(0) && turns(1) || short(2) && turns(2))
    }

    /// [r4-flags-look] (flag day 8 at (279,493)) A way just laid (`out`, in
    /// order) whose end landed beside a vertex of its own further back
    /// along it (within `SNAP_RADIUS`, at about its level) meets itself
    /// there: the vertex is welded onto the end's node. Harvey's avenue came
    /// round a loop and ended on the start of a car-only road laid before it,
    /// 1.9 m from its own vertex (which, being a street's, could not join the
    /// car-only road's node): two nodes side by side, the lanes overlapping
    /// with no junction.
    pub(super) fn weld_own_ends(&mut self, out: &mut Vec<SegmentId>) {
        if out.len() < 3 {
            return;
        }
        // The way's nodes in order with their distance along it.
        let mut order: Vec<(NodeId, f32)> = Vec::new();
        let first = self.segment(out[0]);
        let mut at = if out.len() > 1 && [self.segment(out[1]).a, self.segment(out[1]).b].contains(&first.a) { first.b } else { first.a };
        let mut along = 0.0;
        order.push((at, 0.0));
        for &s in out.iter() {
            let sg = self.segment(s);
            let next = if sg.a == at { sg.b } else if sg.b == at { sg.a } else { return };
            along += self.node(sg.a).pos.distance(self.node(sg.b).pos);
            order.push((next, along));
            at = next;
        }
        let total = along;
        let ends = [(order[0].0, true), (order[order.len() - 1].0, false)];
        for (end, from_start) in ends {
            let (p, level) = (self.node(end).pos, self.node(end).level);
            let far = |&(n, d): &(NodeId, f32)| n != end && if from_start { d > OWN_END_REACH } else { total - d > OWN_END_REACH };
            let Some(&(m, _)) = order
                .iter()
                .filter(|o| far(o))
                .filter(|(n, _)| self.node(*n).pos.distance(p) < SNAP_RADIUS && (self.node(*n).level - level).abs() < GRADE_SEPARATION)
                .min_by(|x, y| self.node(x.0).pos.distance(p).total_cmp(&self.node(y.0).pos.distance(p)))
            else {
                continue;
            };
            if self.find_link(m, end).is_some() {
                continue;
            }
            // Move every way at `m` onto `end`.
            let at_m: Vec<SegmentId> = self.node(m).segments.iter().copied().filter(|&s| self.segment(s).alive).collect();
            self.index.take();
            for s in at_m {
                let sg = self.segments[s.0 as usize].clone();
                let (a, b) = if sg.a == m { (end, sg.b) } else { (sg.a, end) };
                self.segments[s.0 as usize].alive = false;
                self.touch(s);
                for n in [sg.a, sg.b] {
                    self.nodes[n.0 as usize].segments.retain(|&x| x != s);
                }
                if a == b {
                    continue;
                }
                let id = self.link(a, b, sg.lanes_fwd, sg.lanes_bwd, sg.kind);
                self.touch(id);
                let seg = &mut self.segments[id.0 as usize];
                (seg.bridge, seg.viaduct, seg.tunnel, seg.ring, seg.ramp, seg.car_only, seg.full_headroom, seg.way, seg.surface) = (sg.bridge, sg.viaduct, sg.tunnel, sg.ring, sg.ramp, sg.car_only, sg.full_headroom, sg.way, sg.surface);
                for o in out.iter_mut().filter(|o| **o == s) {
                    *o = id;
                }
            }
            return;
        }
    }

    pub(super) fn add_segment_between(&mut self, a: NodeId, b: NodeId, lanes_fwd: u8, lanes_bwd: u8, kind: RoadKind) -> Vec<SegmentId> {
        if a == b {
            return Vec::new();
        }
        let pa = self.node(a).pos;
        let pb = self.node(b).pos;
        let (la, lb) = (self.node(a).level, self.node(b).level);
        let level_at = |t: f32| la + (lb - la) * t;

        let mut cuts: Vec<(f32, NodeId)> = Vec::new();
        // Only segments whose box touches the new piece can cross it. The
        // candidates are fixed before splitting starts, in ascending id
        // order, so the junction nodes come out as a full scan makes them.
        let candidates = self.grid().in_box(pa.min(pb), pa.max(pb));
        let class = WaySpec { kind, lanes_fwd, lanes_bwd, car_only: self.laying_use, ring: self.laying_ring, surface: self.laying_surface }.laying().class();
        for i in candidates {
            let s = self.segments[i as usize].clone();
            if !s.alive || s.a == a || s.a == b || s.b == a || s.b == b {
                continue;
            }
            let (p0, p1) = (self.node(s.a).pos, self.node(s.b).pos);
            if let Some((t, u)) = segment_intersection(pa, pb, p0, p1) {
                let x = pa.lerp(pb, t);
                let (mine, theirs) = (level_at(t), self.segment_level(SegmentId(i), u));
                if separated(class, mine, s.class(), theirs) {
                    // A flyover: no junction. The upper way gets a vertex of
                    // its own over the crossing (never shared: it is not
                    // snapped to the lower way's nodes).
                    if passes_over_class(class, mine, s.class(), theirs) {
                        let n = self.push_node(x, mine);
                        cuts.push((t, n));
                    } else if [s.a, s.b].iter().all(|&e| self.node(e).pos.distance(x) >= MIN_PIECE) {
                        let n = self.push_node(x, theirs);
                        self.split_segment(SegmentId(i), n);
                    }
                    // [r4-crossings] (Else the node beside it stands for
                    // the vertex: no stub of street a metre or two long.)
                    continue;
                }
                // ([r47-small] The crossings known before the way was laid are points of it by
                // now: this is one with itself, or with a point that snapped elsewhere.)
                let own = [a, b].into_iter().map(|n| (self.node(n).pos.distance(x), n)).filter(|o| o.0 <= WELD_RADIUS).min_by(|p, q| p.0.total_cmp(&q.0));
                let n = match own {
                    Some((_, n)) => {
                        self.split_segment(SegmentId(i), n);
                        n
                    }
                    None => self.crossing_node(SegmentId(i), x, kind, mine, class),
                };
                cuts.push((t, n));
            }
        }
        // Crossings exactly at an existing node are skipped above (the
        // parametric test excludes the ends), so a way drawn through a
        // junction, or along the vertices of another way, joins it here.
        let len = pa.distance(pb);
        if len > SNAP_RADIUS * 2.0 {
            // [r32-edit] Only nodes in the piece's box (grown by the snap
            // radius) can lie on it; in id order, as the scan of every
            // node visited them.
            let m = Vec2::splat(SNAP_RADIUS * 1.001 + 0.01);
            let near = self.nodes_in_box(pa.min(pb) - m, pa.max(pb) + m).unwrap_or_else(|| (0..self.nodes.len() as u32).collect());
            for i in near {
                let i = i as usize;
                let id = NodeId(i as u32);
                if id == a || id == b || cuts.iter().any(|c| c.1 == id) {
                    continue;
                }
                let n = &self.nodes[i];
                // Geometry first: it is the cheap test, and most nodes fail it.
                let (t, q) = project_on_segment(n.pos, pa, pb);
                let margin = SNAP_RADIUS / len;
                if !(t > margin && t < 1.0 - margin && q.distance(n.pos) <= SNAP_RADIUS) {
                    continue;
                }
                let mut alive = n.segments.iter().copied().filter(|&s| self.segments[s.0 as usize].alive).peekable();
                if alive.peek().is_none() || !alive.any(|s| Self::joins(self.segments[s.0 as usize].kind, kind)) || self.runs_across(id, (pb - pa) / len) {
                    continue;
                }
                // Only a node this way could meet: not one on a highway (or
                // a street, for a highway), nor on a slip road for a street
                // or a path, nor one well above or below.
                if !self.node_accepts(id, level_at(t), class) || n.segments.iter().any(|&s| self.segments[s.0 as usize].alive && separated(self.segments[s.0 as usize].class(), 0.0, class, 0.0)) {
                    continue;
                }
                cuts.push((t, id));
            }
        }
        cuts.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(Ordering::Equal));

        let mut chain = vec![a];
        for (_, n) in cuts {
            if *chain.last().expect("a chain starts with its first node") != n {
                chain.push(n);
            }
        }
        if *chain.last().expect("a chain starts with its first node") != b {
            chain.push(b);
        }
        chain.windows(2).map(|w| self.link(w[0], w[1], lanes_fwd, lanes_bwd, kind)).collect()
    }
}
