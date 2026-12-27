//! Footbridges: a crossing raised over the road, its stairs and the levels
//! walkers climb to.

use super::*;

/// [tools] A footbridge over a crossing: its walkway from `top[0]` to
/// `top[1]` at `level` above the street, and the stairs down from each end
/// to `foot[0]` and `foot[1]` on the pavements.
#[derive(Clone, Debug)]
pub struct Footbridge {
    pub crossing: u32,
    pub top: [Vec2; 2],
    pub foot: [Vec2; 2],
    pub level: f32,
    pub width: f32,
    /// Walk nodes: the two feet and the two tops (a joined end's "foot"
    /// is its top).
    pub nodes: [u32; 4],
    /// [pt-walk] An end that meets another footbridge's end at a corner
    /// joins its deck (`WalkGraph::footbridge_links`) instead of having
    /// stairs of its own: footbridges round a junction make a ring.
    pub joined: [bool; 2],
    /// [r1-roads] (K14) A raised path coming down to the street at the
    /// crossing's node joins the bridge instead: (the end it joins, the
    /// path's last raised node, the node at the street). The path stays up
    /// on its deck to the bridge (`nd_procgen::terrain` draws it so), its
    /// ramp down to the street is not walked, and that end has no stairs.
    pub path_join: Option<(usize, NodeId, NodeId)>,
    /// [r5-stairs] The stairs at each end (`StairKind::None` at a joined
    /// end): a straight flight down the pavement where it has the room, a
    /// switchback or a spiral tower where it is short.
    pub stairs: [Stair; 2],
}

impl Footbridge {
    /// [r5-stairs] The walk over the bridge from end `i`'s foot to the
    /// other end's foot, every point of both stairs on the way (a joined
    /// end gives its top alone).
    pub fn over_from(&self, i: usize) -> Vec<Vec2> {
        let j = 1 - i;
        let mut pts: Vec<Vec2> = self.stairs[i].points_or(self.top[i]).into_iter().rev().collect();
        pts.extend(self.stairs[j].points_or(self.top[j]));
        pts
    }
}

/// [r5-stairs] How a footbridge's stairs come down at one end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StairKind {
    /// No stairs: the end joins another deck or a raised path.
    #[default]
    None,
    /// One flight straight down the pavement (`FOOTBRIDGE_RUN`).
    Straight,
    /// Two flights side by side, down and back with a landing between
    /// them (`SWITCHBACK_NEEDS` of pavement).
    Switchback,
    /// A spiral round a column in a steel cage (`SPIRAL_NEEDS`).
    Spiral,
}

/// [r5-stairs] One end's stairs: their walk line from the deck's end
/// (first, at the bridge's level) down to the foot on the pavement (last,
/// level 0), each point with its level above the street. The walk graph
/// has a node at every point and the renderer draws the flights, landings
/// and the spiral along the same line, so what walkers climb is what is
/// drawn.
#[derive(Clone, Debug, Default)]
pub struct Stair {
    pub kind: StairKind,
    pub path: Vec<(Vec2, f32)>,
    /// Unit direction along the pavement the stairs take.
    pub along: Vec2,
    /// Unit direction across the pavement, away from the road.
    pub out: Vec2,
    /// A spiral's axis (else the deck's end).
    pub center: Vec2,
    /// [r45-crowd] How far on from the deck's end a straight flight leaves
    /// the deck: past the edges of every deck that meets there
    /// (`WalkGraph::fit_stair_heads`), meters.
    pub head: f32,
}

impl Stair {
    /// The walk line's points, top first; `top` alone without stairs.
    pub fn points_or(&self, top: Vec2) -> Vec<Vec2> {
        if self.path.is_empty() {
            vec![top]
        } else {
            self.path.iter().map(|p| p.0).collect()
        }
    }

    /// Length of the walk down the stairs, along the slope.
    pub fn walk_length(&self) -> f32 {
        self.path.windows(2).map(|w| (w[0].0.distance(w[1].0).powi(2) + (w[0].1 - w[1].1).powi(2)).sqrt()).sum()
    }

    /// The foot (None without stairs).
    pub fn foot(&self) -> Option<Vec2> {
        self.path.last().map(|p| p.0)
    }

    /// [r45-crowd] How far on past its end the deck runs over the head of
    /// these stairs, which all leave it through its side: half its width, or
    /// over the quarter of a spiral's tower on this side of its first step.
    pub fn deck_past(&self) -> f32 {
        if self.kind == StairKind::Spiral { SPIRAL_SHIFT + SPIRAL_OUTER } else { crate::junctions::FOOTBRIDGE_WIDTH * 0.5 }
    }

    /// [r45-crowd] The ground the stairs leave no way through, where there is
    /// less than `HEADROOM` under them: the middle of it from end to end, and
    /// half its width. The lower steps of the last flight; all of a spiral.
    pub fn footprint(&self) -> Option<(Vec2, Vec2, f32)> {
        use crate::junctions::FOOTBRIDGE_WIDTH;
        let &[.., (a, la), (b, lb)] = &self.path[..] else { return None };
        let half = match self.kind {
            StairKind::None => return None,
            StairKind::Straight => FOOTBRIDGE_WIDTH * 0.5,
            StairKind::Switchback => SWITCHBACK_FLIGHT * 0.5,
            StairKind::Spiral => return Some((self.center - self.along * SPIRAL_OUTER, self.center + self.along * SPIRAL_OUTER, SPIRAL_OUTER)),
        };
        Some((a.lerp(b, ((la - HEADROOM) / (la - lb).max(0.1)).clamp(0.0, 1.0)), b, half))
    }

    /// [r45-crowd] The ground plan of the stairs where nothing may lie over
    /// them: the middle of it from end to end, and half its width. (The upper
    /// half of a straight flight starts wherever the decks there end.)
    fn ground(&self) -> Option<(Vec2, Vec2, f32)> {
        let half = crate::junctions::FOOTBRIDGE_WIDTH * 0.5;
        let (top, foot) = (self.path.first()?.0, self.foot()?);
        match self.kind {
            StairKind::None => None,
            StairKind::Straight => Some((top.midpoint(foot), foot, half)),
            StairKind::Switchback => Some((top + self.along * half, top + self.along * (SWITCHBACK_NEEDS - 0.8), SWITCHBACK_FLIGHT + SWITCHBACK_GAP * 0.5)),
            StairKind::Spiral => Some((self.center, self.center, SPIRAL_OUTER)),
        }
    }

    /// [r45-crowd] Does the deck `d` lie over them? (One from their own head
    /// lies over a tower only where it goes off on that side.)
    fn under(&self, d: &[Vec2; 2]) -> bool {
        let Some((p, q, half)) = self.ground() else { return false };
        let head = self.path[0].0;
        if let Some(i) = (0..2).find(|&i| d[i].distance(head) < 0.01).filter(|_| self.kind != StairKind::Straight) {
            return (d[1 - i] - head).normalize_or_zero().dot(self.along) > 0.3;
        }
        geom::segment_distance_between(d[0], d[1], p, q) < crate::junctions::FOOTBRIDGE_WIDTH * 0.5 + half - 0.1
    }

    /// [r5-stairs] Lay out stairs from a deck end `top` at `level`, running
    /// along `along` (`out` across the pavement away from the road), in the
    /// `room` of pavement ahead: a straight flight where it fits, else a
    /// switchback, else a spiral.
    pub fn plan(top: Vec2, along: Vec2, out: Vec2, room: f32, level: f32) -> Stair {
        use crate::junctions::FOOTBRIDGE_RUN;
        let kind = if room >= STRAIGHT_NEEDS {
            StairKind::Straight
        } else if room >= SWITCHBACK_NEEDS {
            StairKind::Switchback
        } else {
            StairKind::Spiral
        };
        let mut path = vec![(top, level)];
        let mut center = top;
        match kind {
            StairKind::Straight | StairKind::None => path.push((top + along * FOOTBRIDGE_RUN, 0.0)),
            StairKind::Switchback => {
                // Down the road-side half of the pavement from the deck's
                // edge, round the landing and back down the inner half to a
                // foot beside the deck's end.
                let o = (SWITCHBACK_FLIGHT + SWITCHBACK_GAP) * 0.5;
                let head = crate::junctions::FOOTBRIDGE_WIDTH * 0.5;
                let run = level * 0.5 / STAIR_GRADE;
                let mid = level * 0.5;
                let land = head + run + SWITCHBACK_LANDING * 0.5;
                // ([r45-crowd] Onto a flight straight on, not at an angle over
                // the corner of its first step.)
                path.push((top - out * o + along * (head - HEAD_ON), level));
                path.push((top - out * o + along * head, level));
                path.push((top - out * o + along * (head + run), mid));
                path.push((top - out * o + along * land, mid));
                path.push((top + out * o + along * land, mid));
                path.push((top + out * o + along * (head + run), mid));
                path.push((top + out * o + along * head, 0.0));
            }
            StairKind::Spiral => {
                // [r45-crowd] On over the deck to the outer half of its side,
                // off it there like every other stair (off its end, a corner
                // deck on to the next bridge lay over the first steps), and
                // around the column one and a quarter turns, the walk line
                // `SPIRAL_WALK` from its axis, to a foot on the pavement on
                // the far side of the tower.
                center = top + out * SPIRAL_SHIFT + along * SPIRAL_WALK;
                let start = center + out * SPIRAL_WALK;
                path.push((start - along * HEAD_ON, level));
                path.push((start, level));
                let stair = Stair { kind, path: Vec::new(), along, out, center, head: 0.0 };
                for k in 1..=SPIRAL_PIECES {
                    let f = k as f32 / SPIRAL_PIECES as f32;
                    path.push((stair.spiral_point(f, SPIRAL_WALK), level * (1.0 - f)));
                }
            }
        }
        Stair { kind, path, along, out, center, head: STRAIGHT_HEAD }
    }

    /// [r5-stairs] The point `r` from a spiral's axis a share `f` of the
    /// way round it from the top (0) to the foot (1).
    pub fn spiral_point(&self, f: f32, r: f32) -> Vec2 {
        let a = SPIRAL_TURNS * std::f32::consts::TAU * f;
        self.center + (self.out * a.cos() + self.along * a.sin()) * r
    }
}

/// [r5-stairs] Rise over run of a footbridge's flights (6 m up in 10 m).
pub const STAIR_GRADE: f32 = 0.6;
/// [r45-crowd] The walk onto a switchback or a spiral comes straight on to its
/// first step from this far before it, meters.
const HEAD_ON: f32 = 0.6;
/// [r45-crowd] Lower than this over the sidewalk a flight is in the way of
/// whoever comes along under it (2.2 m clear, and the flight itself), meters.
pub(super) const HEADROOM: f32 = 2.5;
/// [r45-crowd] A raised path's ramp is not everywhere as high as the line
/// between its ends: it is looked at this far to either side of a place, meters.
const RAMP_ABOUT: f32 = 6.0;
/// [r45-crowd] The sidewalk goes past the stairs this far from their side (a
/// spiral's is round, and takes the sidewalk to its curb), and back to its line
/// this far before and behind them, meters.
const PAST_STAIRS: f32 = 0.28;
const PAST_A_TOWER: f32 = 0.08;
const BEFORE_STAIRS: f32 = 0.6;

/// [r45-crowd] Does the way from `p` to `q` come through the ground (or within
/// a shoulder of it) from `from` to `to`, `half` to either side?
fn runs_through(p: Vec2, q: Vec2, from: Vec2, to: Vec2, half: f32) -> bool {
    let len = from.distance(to).max(0.01);
    let d = (to - from) / len;
    let at = |x: Vec2| ((x - from).dot(d), (x - from).perp_dot(d));
    let ((s0, x0), (s1, x1)) = (at(p), at(q));
    let (lo, hi) = (0.1, len - 0.1);
    if s0.max(s1) < lo || s0.min(s1) > hi {
        return false;
    }
    let across = |s: f32| if (s1 - s0).abs() < 1e-3 { x0 } else { x0 + (x1 - x0) * ((s - s0) / (s1 - s0)).clamp(0.0, 1.0) };
    let (y0, y1) = (across(lo), across(hi));
    (y0.min(y1)..=y0.max(y1)).contains(&0.0) || y0.abs().min(y1.abs()) < half + 0.2
}
/// [r5-stairs] Pavement a straight flight takes from the deck's end, with
/// a little to spare.
pub const STRAIGHT_NEEDS: f32 = crate::junctions::FOOTBRIDGE_RUN + 0.8;
/// [r5-stairs] Width of each of a switchback's two flights, the gap
/// between them, and the depth of its landing.
pub const SWITCHBACK_FLIGHT: f32 = 1.4;
pub const SWITCHBACK_GAP: f32 = 0.15;
pub const SWITCHBACK_LANDING: f32 = 1.5;
/// [r5-stairs] Pavement a switchback takes from the deck's end.
pub const SWITCHBACK_NEEDS: f32 = crate::junctions::FOOTBRIDGE_WIDTH * 0.5 + crate::junctions::FOOTBRIDGE_LEVEL * 0.5 / STAIR_GRADE + SWITCHBACK_LANDING + 0.8;
/// [r5-stairs] A spiral's walk line from its axis, its outer and inner
/// edges, its turns, how far it stands out from the road off the deck's
/// end, and the pieces of its walk line (not a divisor of a whole turn's
/// worth, so no two of its points stand at exactly the same place).
pub const SPIRAL_WALK: f32 = 1.1;
pub const SPIRAL_OUTER: f32 = 1.7;
pub const SPIRAL_INNER: f32 = 0.24;
pub const SPIRAL_TURNS: f32 = 1.25;
pub const SPIRAL_SHIFT: f32 = 0.1;
pub const SPIRAL_PIECES: usize = 19;
/// [r5-stairs] Pavement a spiral takes from the deck's end.
pub const SPIRAL_NEEDS: f32 = SPIRAL_WALK + SPIRAL_OUTER + 0.5;

/// [r1-roads] (K14) The raised path coming down onto the street at road
/// node `n`: the path piece from `n` whose other node is up on a deck
/// (`VIADUCT_LEVEL` or more), as (that node, the piece).
pub fn raised_path_down_to(roads: &RoadNetwork, n: NodeId) -> Option<(NodeId, SegmentId)> {
    roads.node(n).segments.iter().copied().filter(|&s| roads.try_segment(s).is_some_and(|sg| sg.kind == RoadKind::Path)).find_map(|s| {
        let sg = roads.segment(s);
        let far = if sg.a == n { sg.b } else { sg.a };
        (roads.node(far).level >= crate::roads::VIADUCT_LEVEL && roads.node(n).level < crate::roads::VIADUCT_LEVEL).then_some((far, s))
    })
}

/// [pt-walk] Two footbridge ends at most this far apart (at a junction's
/// corner) are joined by a corner deck.
pub const CORNER_JOIN: f32 = 9.0;

/// [r39-roads] How much further out along its street than its crossing a
/// footbridge may stand, to be clear of the lanes (m).
const BRIDGE_REACH: f32 = 40.0;

/// [r39-roads] The place `out` meters on from `p` along street `sid`
/// (heading `along`), as far from its middle as `p` is, with the way and
/// the piece there: on over joints into the next piece; none past a
/// junction, a dead end, or where the street leaves the ground.
fn further_along(roads: &RoadNetwork, sid: SegmentId, along: Vec2, p: Vec2, out: f32) -> Option<(Vec2, Vec2, SegmentId)> {
    if out <= 0.0 {
        return Some((p, along, sid));
    }
    let (mut seg, mut dir, mut at, mut left) = (sid, along, p, out);
    for _ in 0..16 {
        let sg = roads.segment(seg);
        let (pa, pb) = roads.segment_points(seg);
        let (far, fp) = if (pb - pa).dot(dir) >= 0.0 { (sg.b, pb) } else { (sg.a, pa) };
        let ahead = (fp - at).dot(dir);
        if ahead >= left {
            return Some((at + dir * left, dir, seg));
        }
        left -= ahead.max(0.0);
        let side = (at - fp).dot(Vec2::new(-dir.y, dir.x));
        let mut on = roads.streets_at(far).filter(|&s| s != seg);
        let next = on.next().filter(|_| on.next().is_none())?;
        let n = roads.segment(next);
        let way = roads.away_dir(next, far);
        if way.dot(dir) < 0.7 || n.tunnel || n.viaduct || n.bridge {
            return None;
        }
        (seg, dir) = (next, way);
        at = fp + Vec2::new(-way.y, way.x) * side;
    }
    None
}

impl WalkGraph {
    /// [tools] Where a footbridge over crossing `k` would stand: its
    /// walkway's ends and the stairs at each (`add_footbridge`); none where
    /// no place has pavement under both.
    ///
    /// [r39-roads] (PT31-5) Both its ends and all of its stairs stand off
    /// the streets' lanes. At a junction whose arm is cut in short pieces,
    /// or beside another arm at a sharp angle, the crossing itself ends on
    /// asphalt: the bridge then stands further out along its street, at the
    /// first place with pavement under both ends (a smaller kind of stairs
    /// before a step further out).
    pub fn footbridge_plan(&self, k: u32, roads: &RoadNetwork) -> Option<([Vec2; 2], [Stair; 2])> {
        use crate::junctions::{FOOTBRIDGE_LEVEL, FOOTBRIDGE_WIDTH};
        let c = self.crossings.get(k as usize)?;
        roads.try_segment(c.segment)?;
        let ways = self.stair_ways(c, roads);
        let usual = [self.nodes[c.a as usize].pos + ways[0].0 * (FOOTBRIDGE_WIDTH + 0.5), self.nodes[c.b as usize].pos + ways[1].0 * (FOOTBRIDGE_WIDTH + 0.5)];
        // One end, `out` meters further along, with the biggest stairs that
        // stand clear (the biggest there is room for when none do).
        let end = |i: usize, out: f32| -> Option<(Vec2, Stair, bool)> {
            let (top, along, sid) = further_along(roads, ways[i].1, ways[i].0, usual[i], out)?;
            // [r45-crowd] Out from under the deck: over a slip road's mouth it
            // may come from the sidewalk's far side, and the top of a spiral
            // there wound back up into it.
            let side = self.away_from_road(top, along, sid, roads);
            let side = if side.dot(usual[i] - usual[1 - i]) < 0.0 { -side } else { side };
            let room = self.stair_room(k, top, along, sid, roads);
            let stairs = [room, room.min(SWITCHBACK_NEEDS), room.min(SPIRAL_NEEDS)].map(|r| Stair::plan(top, along, side, r, FOOTBRIDGE_LEVEL));
            let off_the_road = |s: &Stair| s.path.iter().all(|p| !roads.on_asphalt(p.0));
            // [r45-crowd] The biggest whose foot is still on the sidewalk,
            // around a bend too (one stood 8 m up in the hillside beside it).
            let on_the_walk = |s: &Stair| s.foot().and_then(|p| Some((p, roads.nearest_street(p)?))).is_some_and(|(p, (s, _, q))| q.distance(p) < roads.segment(s).half_width() + crate::zoning::SIDEWALK);
            let clear = stairs.iter().position(|s| off_the_road(s) && on_the_walk(s)).or_else(|| stairs.iter().position(off_the_road));
            let [first, ..] = &stairs;
            Some((top, clear.map_or_else(|| first.clone(), |n| stairs[n].clone()), clear.is_some()))
        };
        // Over a street both ends go together, square across it; over a
        // slip road's mouth each stands on its own street.
        // [r45-crowd] And at the first place where it is in nobody's way, if
        // there is one.
        let steps = BRIDGE_REACH as usize;
        let [near, far] = [0, 1].map(|i| (0..=steps).map(|m| end(i, m as f32).filter(|e| e.2)).collect::<Vec<_>>());
        let pair = |m: usize, n: usize| Some([near.get(m)?.as_ref()?, far.get(n)?.as_ref()?]);
        let pairs: Vec<_> = if ways[0] == ways[1] {
            (0..=steps).filter_map(|m| pair(m, m)).collect()
        } else {
            (0..=steps).flat_map(|sum| (0..=sum).map(move |m| (m, sum - m))).filter_map(|(m, n)| pair(m, n)).collect()
        };
        let found = pairs.iter().find(|[a, b]| !self.in_the_way(k, [(a.0, &a.1), (b.0, &b.1)], roads)).or_else(|| if ways[0] == ways[1] { pairs.first() } else { None }).copied();
        let found = found.or_else(|| Some([near.iter().flatten().next()?, far.iter().flatten().next()?]));
        // [r40-junction] (PT31-5) Nowhere with pavement under both ends (a
        // junction edit left the street too short between two junctions,
        // say): no bridge. It used to stand where its crossing was, with
        // stairs and columns on the asphalt.
        let [a, b] = found?;
        Some(([a.0, b.0], [a.1.clone(), b.1.clone()]))
    }

    /// [pt-walk] Another footbridge's end (its place and node) at the corner
    /// where one with an end at `top` would stand: a corner deck goes over to
    /// it, and there are no stairs of our own. [r40-junction] Not where the
    /// column in its middle would stand in the road.
    fn end_at_corner(&self, top: Vec2, roads: &RoadNetwork) -> Option<(Vec2, u32)> {
        self.footbridges
            .iter()
            .flat_map(|f| [(f.top[0], f.nodes[2]), (f.top[1], f.nodes[3])])
            .map(|(q, n)| (q.distance(top), q, n))
            .filter(|(d, q, _)| *d < CORNER_JOIN && !roads.on_asphalt((*q + top) * 0.5))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, q, n)| (q, n))
    }

    /// [r45-crowd] Would crossing `k`'s bridge with these `ends` (a deck's end
    /// and its stairs) lie over another's stairs or have its own under
    /// another's deck, or would a raised path run through it? (Where a flight
    /// only starts under a deck, it is fitted to it: `fit_stair_heads`.)
    fn in_the_way(&self, k: u32, ends: [(Vec2, &Stair); 2], roads: &RoadNetwork) -> bool {
        use crate::junctions::{FOOTBRIDGE_LEVEL, FOOTBRIDGE_WIDTH};
        let deck = ends.map(|e| e.0);
        // (An end that joins another's has a corner deck and no stairs.)
        let joined = deck.map(|top| self.end_at_corner(top, roads));
        let decks: Vec<[Vec2; 2]> = std::iter::once(deck).chain((0..2).filter_map(|i| Some([joined[i]?.0, deck[i]]))).collect();
        let stairs: Vec<&Stair> = (0..2).filter(|&i| joined[i].is_none()).map(|i| ends[i].1).collect();
        let others = || self.footbridges.iter().filter(|f| f.crossing != k);
        if others().any(|f| f.stairs.iter().any(|st| decks.iter().any(|d| st.under(d))) || stairs.iter().any(|st| st.under(&f.top)) || geom::segments_cross(deck[0], deck[1], f.top[0], f.top[1])) {
            return true;
        }
        let c = &self.crossings[k as usize];
        let node = c.node.filter(|_| c.kind == CrossingKind::Zebra);
        let r = Vec2::splat(FOOTBRIDGE_WIDTH);
        roads.segments_in_box(deck[0].min(deck[1]) - r, deck[0].max(deck[1]) + r).any(|s| {
            let sg = roads.segment(s);
            if !sg.alive || !sg.viaduct || sg.kind != RoadKind::Path || [sg.a, sg.b].iter().any(|n| node == Some(*n)) {
                return false;
            }
            let (a, b) = roads.segment_points(s);
            if geom::segment_distance_between(deck[0], deck[1], a, b) > FOOTBRIDGE_WIDTH * 0.5 + sg.half_width() + 0.6 {
                return false;
            }
            // How high the path is about where it comes nearest the deck.
            let near = (0..=8).map(|i| deck[0].lerp(deck[1], i as f32 / 8.0)).map(|p| (geom::project_on_segment(p, a, b), p)).min_by(|x, y| x.0.1.distance(x.1).total_cmp(&y.0.1.distance(y.1)));
            let (t, about) = (near.map_or(0.0, |n| n.0.0), RAMP_ABOUT / a.distance(b).max(0.1));
            let level = |t: f32| roads.node(sg.a).level * (1.0 - t.clamp(0.0, 1.0)) + roads.node(sg.b).level * t.clamp(0.0, 1.0) - FOOTBRIDGE_LEVEL;
            let (l, m) = (level(t - about), level(t + about));
            l.min(m) < HEADROOM && l.max(m) > -HEADROOM
        })
    }

    /// [r5-stairs] Across the pavement at `p` away from street `sid`'s
    /// middle (a unit vector square to `along`).
    fn away_from_road(&self, p: Vec2, along: Vec2, sid: SegmentId, roads: &RoadNetwork) -> Vec2 {
        let side = Vec2::new(-along.y, along.x);
        let (s0, s1) = roads.segment_points(sid);
        let on = geom::project_on_segment(p, s0, s1).1;
        if (p - on).dot(side) >= 0.0 {
            side
        } else {
            -side
        }
    }

    /// [r5-stairs] How much pavement lies ahead of a deck's end at `top`
    /// along `along` (street `sid`'s pavement) for its stairs: to the next
    /// junction's crosswalk (on along a street running straight on through
    /// a joint), less what other footbridges' stairs and decks there
    /// already take.
    pub(super) fn stair_room(&self, k: u32, top: Vec2, along: Vec2, sid: SegmentId, roads: &RoadNetwork) -> f32 {
        const MOST: f32 = 40.0;
        let mut room = 0.0f32;
        let mut seg = sid;
        let mut from = top;
        let mut dir = along;
        for _ in 0..6 {
            let sg = roads.segment(seg);
            let (pa, pb) = (roads.node(sg.a).pos, roads.node(sg.b).pos);
            let far = if (pb - pa).dot(dir) >= 0.0 { sg.b } else { sg.a };
            let fp = roads.node(far).pos;
            room += (fp - from).dot(dir).max(0.0);
            if room >= MOST {
                break;
            }
            let streets: Vec<SegmentId> = roads.streets_at(far).filter(|&s| s != seg).collect();
            if streets.len() == 1 {
                let next = streets[0];
                let nd = roads.away_dir(next, far);
                if nd.dot(dir) > 0.95 {
                    from = fp;
                    dir = nd;
                    seg = next;
                    continue;
                }
            }
            // The sidewalk ends at the far junction's crosswalk (or its corner), which may lie
            // before the last bend to it, or at a dead end's turn.
            room -= 2.0 + if streets.len() >= 2 { crosswalk_setback(roads, far, seg) } else { mouth_reach(roads, seg, far).unwrap_or(0.0).max(0.0) };
            break;
        }
        let side = Vec2::new(-along.y, along.x);
        for f in &self.footbridges {
            if f.crossing == k {
                continue;
            }
            for q in f.top.iter().copied().chain(f.stairs.iter().flat_map(|s| s.path.iter().map(|p| p.0))) {
                let (d, lat) = ((q - top).dot(along), (q - top).dot(side).abs());
                if d > 0.5 && lat < 4.5 {
                    room = room.min(d - 2.5);
                }
            }
        }
        room.min(MOST)
    }

    /// The way a footbridge's stairs run: along the street away from the
    /// junction (or either way mid-block).
    pub(super) fn stair_dir(c: &Crossing, dir: Vec2, roads: &RoadNetwork) -> Vec2 {
        match c.node {
            Some(n) if (c.mid - roads.node(n).pos).dot(dir) < 0.0 => -dir,
            _ => dir,
        }
    }

    /// [walk-crossings] The way each end's stairs run. Over a street, both
    /// along it away from the junction (`stair_dir`). Over a slip road's
    /// mouth, which has no pavement of its own, each end's stairs run down
    /// the pavement of the street that end stands on, away from the
    /// junction, and the deck spans the mouth from corner to corner.
    /// [r5-stairs] With the street whose pavement each end's stairs stand
    /// on.
    pub(super) fn stair_ways(&self, c: &Crossing, roads: &RoadNetwork) -> [(Vec2, SegmentId); 2] {
        let (s0, s1) = roads.segment_points(c.segment);
        let dir = (s1 - s0).normalize_or_zero();
        let along = Self::stair_dir(c, dir, roads);
        let Some(n) = c.node.filter(|_| c.ramp) else { return [(along, c.segment); 2] };
        let center = roads.node(n).pos;
        let end_dir = |p: Vec2| {
            // The street whose pavement line the end lies on.
            roads
                .node(n)
                .segments
                .iter()
                .copied()
                .filter(|&s| {
                    let sg = roads.segment(s);
                    sg.alive && sg.is_street() && !sg.fronts_nothing()
                })
                .map(|s| {
                    let away = roads.away_dir(s, n);
                    let off = (p - center).perp_dot(away).abs();
                    let want = roads.segment(s).half_width() + crate::zoning::SIDEWALK * 0.55;
                    ((off - want).abs() + if (p - center).dot(away) < 0.0 { 50.0 } else { 0.0 }, s, away)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
                .map_or((along, c.segment), |(_, s, away)| (away, s))
        };
        [end_dir(self.nodes[c.a as usize].pos), end_dir(self.nodes[c.b as usize].pos)]
    }

    /// A footbridge over crossing `k`: the walkway a little to one side of
    /// the crosswalk at `FOOTBRIDGE_LEVEL`, stairs from each end along the
    /// pavement (`along`), and the feet joined to the pavement both ways.
    /// Whether it was built (`footbridge_plan`).
    pub(super) fn add_footbridge(&mut self, k: u32, roads: &RoadNetwork) -> bool {
        self.forget_routes();
        use crate::junctions::{FOOTBRIDGE_LEVEL, FOOTBRIDGE_WIDTH};
        let Some((plan_tops, plans)) = self.footbridge_plan(k, roads) else { return false };
        let along = [plans[0].along, plans[1].along];
        let mut stairs: [Stair; 2] = Default::default();
        let c = self.crossings[k as usize].clone();
        let ends = [c.a, c.b];
        let mut nodes = [0u32; 4];
        let mut tops = [Vec2::ZERO; 2];
        let mut feet = [Vec2::ZERO; 2];
        let mut joined = [false; 2];
        // [r1-roads] (K14) A raised path coming down to the street right
        // here (the crossing is its zebra): the end on its side joins it.
        let mut path_join: Option<(usize, NodeId, NodeId)> = None;
        if let Some(n) = c.node.filter(|_| c.kind == CrossingKind::Zebra) {
            if let Some((r, _)) = raised_path_down_to(roads, n) {
                let rp = roads.node(r).pos;
                let side = |e: u32| (self.nodes[e as usize].pos - roads.node(n).pos).dot(rp - roads.node(n).pos);
                let i = if side(c.a) >= side(c.b) { 0 } else { 1 };
                path_join = Some((i, r, n));
            }
        }
        for (i, &end) in ends.iter().enumerate() {
            let along = along[i];
            let top = plan_tops[i];
            // [r39-roads] The pavement's node the bridge's foot goes back
            // to: the crossing's end, or where the bridge stands further
            // out along the street, the last one before it.
            let end = self.pavement_before(end, top, along);
            let p = self.nodes[end as usize].pos;
            let t = self.add_node(top, None);
            self.nodes[t as usize].level = FOOTBRIDGE_LEVEL;
            // [r39-people] Over a street up on a viaduct or down in a cut,
            // the bridge stands on that street's sidewalk.
            let (lifted, on) = (self.nodes[end as usize].lifted, self.nodes[end as usize].on);
            (self.nodes[t as usize].lifted, self.nodes[t as usize].on) = (lifted, super::build::way_beside(roads, on, top));
            if let Some((_, r, n)) = path_join.filter(|j| j.0 == i) {
                // The deck goes on to the path's deck; the path's ramp down
                // to the street is not walked (nor drawn) any more.
                let (rp, np) = (roads.node(r).pos, roads.node(n).pos);
                let on_ramp = |q: Vec2| crate::geom::project_on_segment(q, rp, np).1.distance(q) < 0.3;
                let ramp: Vec<u32> = (0..self.nodes.len() as u32).filter(|&m| m != t && self.nodes[m as usize].level == 0.0 && on_ramp(self.nodes[m as usize].pos)).collect();
                for &m in &ramp {
                    let pm = self.nodes[m as usize].pos;
                    self.adj[m as usize].retain(|e| !(ramp.contains(&e.to) && pm.distance(rp) > 0.3) && !(ramp.contains(&e.to) && self.nodes[e.to as usize].pos.distance(rp) > 0.3));
                }
                if let Some(&at_r) = ramp.iter().find(|&&m| self.nodes[m as usize].pos.distance(rp) < 0.3) {
                    self.link_raised(t, at_r);
                }
                joined[i] = true;
                nodes[i * 2] = t;
                nodes[i * 2 + 1] = t;
                tops[i] = top;
                feet[i] = top;
                continue;
            }
            // [r45-crowd] Unless its stairs would be under the new decks and
            // ours are not under any: then ours are the corner's.
            let deck = [plan_tops[0], plan_tops[1]];
            let corner = self.end_at_corner(top, roads).map(|(q, n)| (q, n, self.trade_stairs(n, &[deck, [q, top]], &plans[i])));
            if let Some((q, n, _)) = corner {
                self.link_raised(t, n);
                self.footbridge_links.push([q, top]);
            }
            if corner.is_some_and(|c| !c.2) {
                joined[i] = true;
                nodes[i * 2] = t;
                nodes[i * 2 + 1] = t;
                tops[i] = top;
                feet[i] = top;
                continue;
            }
            // [r5-stairs] The stairs, node by node down their walk line
            // (straight, switchback or spiral), each piece as long as the
            // walk along its slope.
            let stair = plans[i].clone();
            let foot = stair.foot().unwrap_or(top);
            let mut prev = t;
            for &(q, level) in &stair.path[1..] {
                let m = self.add_node(q, None);
                self.nodes[m as usize].level = level;
                (self.nodes[m as usize].lifted, self.nodes[m as usize].on) = (lifted, super::build::way_beside(roads, on, q));
                self.link_raised(prev, m);
                prev = m;
            }
            let f = prev;
            stairs[i] = stair;
            // The foot on the pavement: back to the crosswalk's end, and on
            // to the next pavement node beyond it, so nobody doubles back.
            self.link(f, end, false);
            let reach = ((foot - p).dot(along) * 0.5).max(1.0);
            let beyond = self.adj[end as usize]
                .iter()
                .filter(|e| e.cross == NO_CROSSING && !e.raised && e.to != f)
                .map(|e| (e.to, (self.nodes[e.to as usize].pos - p).dot(along), self.nodes[e.to as usize].pos.distance(p)))
                .filter(|&(_, d, _)| d > reach)
                .min_by(|a, b| a.2.total_cmp(&b.2));
            if let Some((q, _, _)) = beyond {
                self.link(f, q, false);
            }
            nodes[i * 2] = f;
            nodes[i * 2 + 1] = t;
            tops[i] = top;
            feet[i] = foot;
        }
        // The walkway.
        self.link_raised(nodes[1], nodes[3]);
        self.crossings[k as usize].bridged = true;
        self.footbridges.push(Footbridge { crossing: k, top: tops, foot: feet, level: FOOTBRIDGE_LEVEL, width: FOOTBRIDGE_WIDTH, nodes: [nodes[0], nodes[2], nodes[1], nodes[3]], joined, path_join, stairs });
        true
    }

    /// [r45-crowd] Take the stairs away from the footbridge's end at node `n`
    /// when one of the new `decks` lies over them and the ones planned there,
    /// `ours`, are clear of every deck. Whether it did.
    fn trade_stairs(&mut self, n: u32, decks: &[[Vec2; 2]], ours: &Stair) -> bool {
        let Some((k, i)) = self.footbridges.iter().enumerate().find_map(|(k, f)| Some((k, (0..2).find(|&i| f.nodes[2 + i] == n && !f.joined[i])?))) else { return false };
        let theirs = &self.footbridges[k].stairs[i];
        let under_any = |st: &Stair| self.footbridges.iter().any(|f| st.under(&f.top)) || self.footbridge_links.iter().chain(decks.iter().skip(1)).any(|d| st.under(d));
        if !decks.iter().any(|d| theirs.under(d)) || under_any(ours) {
            return false;
        }
        // (Their nodes come one after another from the deck's end; nobody is
        // to be snapped onto the one at the foot.)
        let gone = n + 1..n + theirs.path.len() as u32;
        for m in gone.clone() {
            for e in std::mem::take(&mut self.adj[m as usize]) {
                self.adj[e.to as usize].retain(|b| b.to != m);
            }
            self.nodes[m as usize].level = crate::junctions::FOOTBRIDGE_LEVEL;
        }
        self.raised.retain(|(a, b)| !gone.contains(a) && !gone.contains(b));
        let f = &mut self.footbridges[k];
        (f.stairs[i], f.foot[i], f.nodes[i], f.joined[i]) = (Stair::default(), f.top[i], n, true);
        true
    }

    /// [r45-crowd] The sidewalk past a footbridge's stairs, and back from their
    /// foot to the crossing they stand in for, goes around their lower steps,
    /// on the curb's side (free on every street; past the other side there may
    /// be a wall). It ran on through them: walkers were sunk to the chest in
    /// the steps, and riders wheeling their bikes back from the foot stood in
    /// the way of those still coming down, for good.
    pub(super) fn walk_around_stairs(&mut self, roads: &RoadNetwork) {
        // Beside the steps before and past them, the ground they take, and
        // the foot's node.
        let mut blocks: Vec<([u32; 2], (Vec2, Vec2, f32), u32)> = Vec::new();
        for i in 0..self.footbridges.len() * 2 {
            let f = &self.footbridges[i / 2];
            let (stair, foot) = (&f.stairs[i % 2], f.nodes[i % 2]);
            let Some(taken) = stair.footprint() else { continue };
            let (from, to, half) = taken;
            let d = (to - from).normalize_or(stair.along);
            let aside = -stair.out * (half + if stair.kind == StairKind::Spiral { PAST_A_TOWER } else { PAST_STAIRS });
            let beside = [from - d * BEFORE_STAIRS + aside, to + d * BEFORE_STAIRS + aside];
            let (lifted, on) = (self.nodes[foot as usize].lifted, self.nodes[foot as usize].on);
            let beside = beside.map(|p| {
                let n = self.add_node(p, None);
                (self.nodes[n as usize].lifted, self.nodes[n as usize].on) = (lifted, super::build::way_beside(roads, on, p));
                n
            });
            self.link(beside[0], beside[1], false);
            blocks.push((beside, taken, foot));
        }
        if blocks.is_empty() {
            return;
        }
        let near = crate::geom::Grid::new(
            NODE_CELL,
            blocks.iter().map(|&(_, (from, to, half), _)| {
                let r = Vec2::splat(half + 0.5);
                (from.min(to) - r, from.max(to) + r)
            }),
        );
        let sidewalk = |e: &WalkEdge| e.cross == NO_CROSSING && !(e.raised || e.gate || e.park || e.interior);
        let first_new = blocks[0].0[0];
        let mut through: Vec<(u32, u32, usize)> = Vec::new();
        for a in 0..first_new {
            for e in self.adj[a as usize].iter().filter(|e| e.to > a && e.to < first_new && sidewalk(e)) {
                let (p, q) = (self.nodes[a as usize].pos, self.nodes[e.to as usize].pos);
                let in_the_way = near.in_box(p.min(q), p.max(q)).into_iter().map(|k| k as usize).find(|&k| {
                    let (_, (from, to, half), foot) = blocks[k];
                    // From the foot itself: only back beside the steps.
                    let other = if a == foot { Some(q) } else if e.to == foot { Some(p) } else { None };
                    other.map_or_else(|| runs_through(p, q, from, to, half), |o| (o - self.nodes[foot as usize].pos).dot(to - from) < 0.0)
                });
                if let Some(k) = in_the_way {
                    through.push((a, e.to, k));
                }
            }
        }
        for (a, b, k) in through {
            let (beside, _, foot) = blocks[k];
            for (n, o) in [(a, b), (b, a)] {
                self.adj[n as usize].retain(|e| e.to != o || !sidewalk(e));
                let p = self.nodes[n as usize].pos;
                let [d0, d1] = beside.map(|v| self.nodes[v as usize].pos.distance(p));
                let v = beside[(n == foot || d1 < d0) as usize];
                if !self.adj[n as usize].iter().any(|e| e.to == v) {
                    self.link(n, v, false);
                }
            }
        }
    }

    /// [r39-roads] From pavement node `n` on along `along`, the last node
    /// before a footbridge's end at `top` that stands further out than
    /// right beside `n`.
    fn pavement_before(&self, mut n: u32, top: Vec2, along: Vec2) -> u32 {
        let start = self.nodes[n as usize].pos;
        if (top - start).length() < crate::junctions::FOOTBRIDGE_WIDTH + 1.0 {
            return n;
        }
        for _ in 0..64 {
            let here = self.nodes[n as usize].pos;
            let next = self.adj[n as usize]
                .iter()
                .filter(|e| e.cross == NO_CROSSING && !e.raised && !e.interior && !e.park)
                .map(|e| (e.to, self.nodes[e.to as usize].pos))
                .filter(|&(_, q)| (q - here).dot(top - here) > 0.0 && (top - q).dot(along) > 0.0 && q.distance(top) < here.distance(top))
                .min_by(|a, b| a.1.distance(here).total_cmp(&b.1.distance(here)).then(a.0.cmp(&b.0)));
            match next {
                Some((m, _)) => n = m,
                None => break,
            }
        }
        n
    }

    /// [footbridge] Take crossing `k`'s at-grade edge out of the walk graph
    /// (its footbridge stands in for it). The crossing itself stays listed,
    /// `closed`, so indices and the editor's view of it hold.
    pub(super) fn close_crossing(&mut self, k: u32) {
        self.forget_routes();
        let Some(c) = self.crossings.get_mut(k as usize) else { return };
        c.closed = true;
        let (a, b) = (c.a as usize, c.b as usize);
        self.adj[a].retain(|e| e.cross != k);
        self.adj[b].retain(|e| e.cross != k);
    }

    /// Join two nodes by a raised walkway edge (a deck or a flight of
    /// stairs), its length the walk along the slope.
    pub(super) fn link_raised(&mut self, a: u32, b: u32) {
        self.forget_routes();
        if a == b {
            return;
        }
        let (na, nb) = (&self.nodes[a as usize], &self.nodes[b as usize]);
        let len = (na.pos.distance(nb.pos).powi(2) + (na.level - nb.level).powi(2)).sqrt().max(0.05);
        let (lo, hi) = if na.level <= nb.level { (a, b) } else { (b, a) };
        self.adj[a as usize].push(WalkEdge { to: b, len, interior: false, park: false, cross: NO_CROSSING, raised: true, gate: false });
        self.adj[b as usize].push(WalkEdge { to: a, len, interior: false, park: false, cross: NO_CROSSING, raised: true, gate: false });
        self.raised.push((lo, hi));
    }

    /// [walk-crossings] The crossing whose footbridge's deck runs from `a`
    /// to `b` (its two tops, either way round, exactly), if any.
    pub fn footbridge_deck(&self, a: Vec2, b: Vec2) -> Option<u32> {
        if self.level_at_node(a) == 0.0 || self.level_at_node(b) == 0.0 {
            return None;
        }
        self.footbridges.iter().find(|f| (f.top[0] == a && f.top[1] == b) || (f.top[0] == b && f.top[1] == a)).map(|f| f.crossing)
    }

    /// [r4-crossings] Mark the at-grade crossings within `BRIDGE_DRAW` of
    /// a way over the same street off the road (a footbridge, or a path
    /// passing under or over it): walkers pay `BRIDGED_GRADE_PENALTY` to
    /// use them, so they take the bridge or the underpass when it is a
    /// short way round. Run after the footbridges are up.
    pub fn mark_near_bridges(&mut self, roads: &RoadNetwork) {
        self.forget_routes();
        let dir_of = |sid: SegmentId| {
            let (s0, s1) = roads.segment_points(sid);
            (s1 - s0).normalize_or_zero()
        };
        // (where it crosses, the street's direction there)
        let mut over: Vec<(Vec2, Vec2)> = Vec::new();
        for f in &self.footbridges {
            let c = &self.crossings[f.crossing as usize];
            if roads.try_segment(c.segment).is_some() {
                over.push((c.mid, dir_of(c.segment)));
            }
        }
        for x in roads.grade_crossings() {
            let (u, l) = (roads.segment(x.upper.0), roads.segment(x.lower.0));
            let street = match (u.kind, l.kind) {
                (RoadKind::Path, RoadKind::Street) if l.walkable() => x.lower.0,
                (RoadKind::Street, RoadKind::Path) if u.walkable() => x.upper.0,
                _ => continue,
            };
            over.push((x.at, dir_of(street)));
        }
        if over.is_empty() {
            return;
        }
        for c in &mut self.crossings {
            if c.closed || c.bridged || roads.try_segment(c.segment).is_none() {
                continue;
            }
            let d = dir_of(c.segment);
            c.near_bridge = over.iter().any(|&(at, od)| d.dot(od).abs() > 0.8 && c.mid.distance(at) <= BRIDGE_DRAW && (c.mid - at).perp_dot(od).abs() < 6.0);
        }
    }

    /// [r4-metroloop] Is the walk node at exactly `p` (a point of a
    /// walker's path) up on a deck (`WalkNode::deck`)? None when no node
    /// stands there (a stop, a door, a rider's line along the road).
    pub fn deck_at_node(&self, p: Vec2) -> Option<bool> {
        self.on_deck_at.get(&(p.x.to_bits(), p.y.to_bits())).map(|x| x.0)
    }

    /// [r4-metroloop] Is the walk node at exactly `p` laid along a way off
    /// the ground (`WalkNode::lifted`)? None when no node stands there.
    pub fn lifted_at_node(&self, p: Vec2) -> Option<bool> {
        self.on_deck_at.get(&(p.x.to_bits(), p.y.to_bits())).map(|x| x.1)
    }

    /// [r39-people] What the walk node at exactly `p` stands on: whether it
    /// is laid along a way off the ground (`WalkNode::lifted`), and the way
    /// (`WalkNode::on`). None when no node stands there.
    pub fn stands_on(&self, p: Vec2) -> Option<(bool, Option<(SegmentId, f32)>)> {
        self.on_deck_at.get(&(p.x.to_bits(), p.y.to_bits())).map(|x| (x.1, x.2))
    }

    /// [tools] Height above the ground of a walk node at exactly `p` (a
    /// point of a walker's path): 0 off the raised walkways.
    pub fn level_at_node(&self, p: Vec2) -> f32 {
        if self.raised_at.is_empty() {
            return 0.0;
        }
        self.raised_at.get(&(p.x.to_bits(), p.y.to_bits())).copied().unwrap_or(0.0)
    }

    /// [tools] How high a walker at `pos` stands on the leg of its path
    /// from `a` to `b` (node positions): along the stairs, up on the deck.
    pub fn level_on_leg(&self, a: Vec2, b: Vec2, pos: Vec2) -> f32 {
        let (la, lb) = (self.level_at_node(a), self.level_at_node(b));
        if la == 0.0 && lb == 0.0 {
            return 0.0;
        }
        let (t, _) = geom::project_on_segment(pos, a, b);
        // [r19-photo] A straight flight (a leg the length of one, from a
        // deck level down to the pavement) is drawn from the deck's edge,
        // `STRAIGHT_HEAD` on from its top node: walkers keep to the deck's
        // level over that stretch, then go down the steps. Drawing only:
        // nothing in the sim reads a walker's level.
        let len = a.distance(b);
        if (len - crate::junctions::FOOTBRIDGE_RUN).abs() < 0.05 && (la == 0.0) != (lb == 0.0) {
            let h = STRAIGHT_HEAD / len;
            // `u`: the share of the way down from the top end.
            let (top, u) = if la > 0.0 { (la, t) } else { (lb, 1.0 - t) };
            return top * (1.0 - ((u - h) / (1.0 - h)).clamp(0.0, 1.0));
        }
        la + (lb - la) * t
    }
}

/// [r19-photo] How far on from its top node a straight footbridge flight
/// starts: the deck's half width (the deck runs on that far past the top).
pub const STRAIGHT_HEAD: f32 = crate::junctions::FOOTBRIDGE_WIDTH * 0.5;
