//! Roundabouts: the ring geometry, where it clips the roads that meet it,
//! and the layout of every ring on the map.

use super::*;

impl RoadNetwork {
    /// Is this polyline a roundabout's ring: a one-way street with every
    /// point on the circle of one of `rings` with its lane count?
    pub fn is_ring_way(&self, points: &[Vec2], lanes_fwd: u8, lanes_bwd: u8, kind: RoadKind) -> bool {
        kind == RoadKind::Street && lanes_bwd == 0 && lanes_fwd > 0 && points.len() >= 3 && self.rings.iter().any(|r| r.lanes == lanes_fwd && points.iter().all(|&p| r.on_circle(p)))
    }

    /// [r14-cliffs] Is ring piece `s` part of a ring road (a ring of
    /// `RING_ROAD_RADIUS` or more), not a compact roundabout? A compact
    /// roundabout keeps the gentle grade of a structure; a ring road laid on
    /// the land climbs it like any street of its lanes. Harvey's 240 m ring
    /// round the Neon Market hill (land 5-93 m round it) was held to 7% from
    /// its lowest point, so it and every lot and street off it were dug up
    /// to 64 m into the hill.
    pub fn is_ring_road(&self, s: &Segment) -> bool {
        if !s.ring {
            return false;
        }
        let (a, b) = (self.node(s.a).pos, self.node(s.b).pos);
        self.rings.iter().any(|r| r.radius >= RING_ROAD_RADIUS && r.lanes == s.lanes_fwd && r.on_circle(a) && r.on_circle(b))
    }

    /// [r14-cliffs] A piece of a compact roundabout (`is_ring_road` not).
    pub fn is_compact_ring(&self, s: &Segment) -> bool {
        s.ring && !self.is_ring_road(s)
    }

    /// The roundabout whose ring this segment is a piece of: a one-way
    /// street with both ends on the circle.
    pub fn ring_of_segment(&self, sid: SegmentId) -> Option<usize> {
        if self.rings.is_empty() {
            return None;
        }
        let s = self.segments.get(sid.0 as usize)?;
        if !s.alive || !s.is_street() || s.lanes_bwd != 0 || s.lanes_fwd == 0 {
            return None;
        }
        let (a, b) = (self.node(s.a).pos, self.node(s.b).pos);
        self.rings.iter().position(|r| s.lanes_fwd == r.lanes && r.on_circle(a) && r.on_circle(b))
    }

    /// [r30-roads] Where a road's end dropped on `ring`'s circle at `p`
    /// joins the ring already laid, by the one ring-join rule the layout
    /// uses (`Ring::placed_joins`, `Ring::nearest_join`): the ring's joins
    /// (its nodes with a piece of another way) with `p` among them when the
    /// end is one of the ring's own arms (`own`), merged as the layout
    /// merges them; the end goes to the one nearest `toward` (`p` for an
    /// arm). An end kept where the old ring rule built it (`own` false,
    /// `toward` where it was built) goes to the join there. A join not laid yet is
    /// made by splitting the ring piece under it (a ring node within
    /// `SNAP_EXACT` is taken as it is). Returns where the end is laid
    /// (`World::lay_preview`: the ring is not laid again for a preview).
    pub fn pin_ring_join(&mut self, p: Vec2, ring: &Ring, own: bool, toward: Vec2) -> Vec2 {
        let Some(k) = self.rings.iter().position(|r| r == ring) else { return p };
        let is_ring_piece = |net: &Self, s: SegmentId| net.ring_of_segment(s) == Some(k);
        let reach = Vec2::splat(ring.radius + RING_PIECE);
        let mut on_ring: Vec<NodeId> = self.segments_in_box(ring.center - reach, ring.center + reach).filter(|&s| is_ring_piece(self, s)).flat_map(|s| [self.segment(s).a, self.segment(s).b]).collect();
        on_ring.sort();
        on_ring.dedup();
        let joins: Vec<Vec2> = on_ring
            .into_iter()
            .filter(|&n| self.node(n).segments.iter().any(|&s| self.try_segment(s).is_some() && !is_ring_piece(self, s)))
            .map(|n| self.node(n).pos)
            .collect();
        let mut at = joins.clone();
        at.push(if own { p } else { toward });
        let Some(q) = Ring::nearest_join(&ring.placed_joins(&at), toward) else { return p };
        if let Some(j) = joins.iter().find(|j| j.distance(q) <= SNAP_EXACT) {
            return *j;
        }
        let lo = q - Vec2::splat(RING_PIECE * 2.0);
        let hi = q + Vec2::splat(RING_PIECE * 2.0);
        let best = self
            .segments_in_box(lo, hi)
            .filter(|&s| is_ring_piece(self, s))
            .map(|s| {
                let (a, b) = self.segment_points(s);
                let (t, x) = crate::geom::project_on_segment(q, a, b);
                (x.distance(q), s, t, x)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let Some((_, sid, t, x)) = best else { return p };
        let s = self.segment(sid);
        for n in [s.a, s.b] {
            if self.node(n).pos.distance(x) <= SNAP_EXACT {
                return self.node(n).pos;
            }
        }
        let level = self.segment_level(sid, t);
        let id = self.push_node(x, level);
        self.split_segment(sid, id);
        x
    }

    /// The roundabout a node sits on (any node with a ring piece).
    pub fn ring_of_node(&self, n: NodeId) -> Option<usize> {
        if self.rings.is_empty() {
            return None;
        }
        self.node(n).segments.iter().find_map(|&s| self.ring_of_segment(s))
    }
}

/// Roundabout radius limits (centre to the middle of the ring road), metres:
/// 24 to 240 m across.
pub const RING_MIN_RADIUS: f32 = 12.0;

pub const RING_MAX_RADIUS: f32 = 120.0;

/// [r14-cliffs] A ring this wide or wider (80 m across) is a ring road on
/// the land, not a compact roundabout (`RoadNetwork::is_ring_road`).
pub const RING_ROAD_RADIUS: f32 = 40.0;

/// Most lanes a roundabout's ring may have.
pub const RING_MAX_LANES: u8 = 3;

/// Two arms whose joins on the circle are closer than this share one node.
pub(super) const RING_JOIN_MERGE: f32 = 8.0;

/// Target length of a ring piece between joins.
pub(super) const RING_PIECE: f32 = 10.0;

/// A roundabout: a one-way ring road round a central island. Traffic keeps
/// the island on its left (right-hand traffic: anticlockwise seen from
/// above, which is clockwise in the sim plane's x/y, since y maps to
/// world z).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ring {
    pub center: Vec2,
    /// Centre of the island to the middle of the ring road.
    pub radius: f32,
    /// Ring lanes, 1 to [`RING_MAX_LANES`].
    pub lanes: u8,
    /// [w1-roads] Height above the ground (`Gesture::Roundabout::level`).
    #[serde(default)]
    pub level: f32,
}

impl Ring {
    /// A ring with its radius and lanes brought within limits.
    pub fn new(center: Vec2, radius: f32, lanes: u8) -> Self {
        Self { center, radius: radius.clamp(RING_MIN_RADIUS, RING_MAX_RADIUS), lanes: lanes.clamp(1, RING_MAX_LANES), level: 0.0 }
    }

    /// [r17-roundabouts] `ring` with `lanes` ring lanes and its outer
    /// edge (the kerb and pavement round it) where it was: the radius to
    /// the middle of the road moves in or out by the change in half
    /// width, within the radius limits.
    pub fn widened(ring: Ring, lanes: u8) -> Ring {
        let lanes = lanes.clamp(1, RING_MAX_LANES);
        let outer = ring.radius + ring.half_width();
        let hw = WaySpec::ring(lanes).widths().carriageway;
        Ring::new(ring.center, outer - hw, lanes).at_level(ring.level)
    }

    /// [w1-roads] The ring at `level` metres above the ground.
    pub fn at_level(self, level: f32) -> Self {
        Self { level: if level.is_finite() { level } else { 0.0 }, ..self }
    }

    pub fn half_width(&self) -> f32 {
        WaySpec::ring(self.lanes).widths().carriageway
    }

    /// Radius of the ring's inner kerb: inside it the ground is open land.
    pub fn island_radius(&self) -> f32 {
        (self.radius - self.half_width() - 0.3).max(2.0)
    }

    /// Radius inside which the ground is clear of the ring road and its
    /// inner pavement.
    pub fn inner_radius(&self) -> f32 {
        (self.radius - self.half_width() - crate::zoning::SIDEWALK).max(0.0)
    }

    /// Speed on the ring, m/s: about 25 km/h on a small ring, faster on a
    /// big one (what a comfortable sideways pull allows), at most the
    /// street limit.
    pub fn speed(&self) -> f32 {
        (2.0 * self.radius).sqrt().clamp(7.0, 13.0)
    }

    /// Does `inner` sit wholly inside this ring with room between them for
    /// a lane and a pavement?
    pub fn holds(&self, inner: &Ring) -> bool {
        self.center.distance(inner.center) + inner.outer_radius() + LANE_WIDTH + crate::zoning::SIDEWALK <= self.inner_radius()
    }

    /// Radius of the ground the ring takes, pavement included.
    pub fn outer_radius(&self) -> f32 {
        self.radius + self.half_width() + crate::zoning::SIDEWALK
    }

    /// Is `p` on the ring's circle (a ring vertex, or a point a road end
    /// split a ring piece at)?
    pub fn on_circle(&self, p: Vec2) -> bool {
        let d = p.distance(self.center);
        d > self.radius - 1.6 && d < self.radius + 0.6
    }

    /// Do two rings fight over ground? Apart, or one nested inside the
    /// other with clearance, they do not.
    pub fn overlaps(&self, other: &Ring) -> bool {
        self.center.distance(other.center) < self.outer_radius() + other.outer_radius() && !self.holds(other) && !other.holds(self)
    }

    /// Direction of travel at a point of the ring (island on the left).
    pub fn travel_dir(&self, p: Vec2) -> Vec2 {
        let r = (p - self.center).normalize_or_zero();
        Vec2::new(r.y, -r.x)
    }

    /// The angles of the ring's vertices at `joins`, in the direction of
    /// travel: joins closer than `RING_JOIN_MERGE` along the circle share
    /// one (the first met).
    fn join_angles(&self, joins: &[Vec2]) -> Vec<f32> {
        use std::f32::consts::TAU;
        let c = self.center;
        let ang = |p: Vec2| {
            let a = (p - c).y.atan2((p - c).x);
            if a < 0.0 { a + TAU } else { a }
        };
        let mut a: Vec<f32> = joins.iter().map(|&p| ang(p)).collect();
        a.sort_by(|x, y| y.total_cmp(x));
        let min_da = RING_JOIN_MERGE / self.radius;
        let mut merged: Vec<f32> = Vec::new();
        for x in a {
            if merged.last().is_some_and(|&l| l - x < min_da) {
                continue;
            }
            merged.push(x);
        }
        if merged.len() > 1 && (merged[merged.len() - 1] + TAU - merged[0]) < min_da {
            merged.pop();
        }
        merged
    }

    /// [r30-roads] The one ring-join rule, half one: where the ring puts
    /// its joins for the ends at `joins` (`join_angles`). The layout builds
    /// the ring through them (`polyline`), the preview pins to them
    /// (`RoadNetwork::pin_ring_join`).
    pub fn placed_joins(&self, joins: &[Vec2]) -> Vec<Vec2> {
        self.join_angles(joins).into_iter().map(|t| self.center + Vec2::new(t.cos(), t.sin()) * self.radius).collect()
    }

    /// Half two: an end at `p` goes to the nearest placed join.
    pub fn nearest_join(placed: &[Vec2], p: Vec2) -> Option<Vec2> {
        placed.iter().copied().min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
    }

    /// Split a polyline at the circle: the pieces outside (their ends on
    /// the circle where they were cut) and the pieces inside, in order.
    pub fn clip(&self, pts: &[Vec2]) -> (Vec<Vec<Vec2>>, Vec<Vec<Vec2>>) {
        let (c, r) = (self.center, self.radius);
        let inside = |p: Vec2| p.distance(c) < r;
        if pts.len() < 2 {
            return (vec![pts.to_vec()], Vec::new());
        }
        let mut outside_pieces: Vec<Vec<Vec2>> = Vec::new();
        let mut inside_pieces: Vec<Vec<Vec2>> = Vec::new();
        let mut cur: Vec<Vec2> = vec![pts[0]];
        let mut cur_in = inside(pts[0]);
        for w in pts.windows(2) {
            let (p, q) = (w[0], w[1]);
            // Circle crossings strictly inside the leg, in order.
            let d = q - p;
            let f = p - c;
            let (a, b, cc) = (d.dot(d), 2.0 * f.dot(d), f.dot(f) - r * r);
            let disc = b * b - 4.0 * a * cc;
            if a > 1e-6 && disc > 0.0 {
                let sq = disc.sqrt();
                for t in [(-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a)] {
                    if t > 1e-4 && t < 1.0 - 1e-4 {
                        let x = p + d * t;
                        cur.push(x);
                        let piece = std::mem::replace(&mut cur, vec![x]);
                        if cur_in { inside_pieces.push(piece) } else { outside_pieces.push(piece) }
                        cur_in = !cur_in;
                    }
                }
            }
            cur.push(q);
        }
        if cur_in { inside_pieces.push(cur) } else { outside_pieces.push(cur) }
        outside_pieces.retain(|v| path_len(v) > 1.0);
        inside_pieces.retain(|v| v.len() >= 2);
        (outside_pieces, inside_pieces)
    }

    /// The ring road as a closed polyline (first point repeated last) in
    /// the direction of travel, with a vertex at every join (snapped
    /// together where two are closer than a few metres) and pieces of about
    /// ten metres between. Returns the polyline and the joins as placed.
    pub fn polyline(&self, joins: &[Vec2]) -> (Vec<Vec2>, Vec<Vec2>) {
        use std::f32::consts::TAU;
        let (c, r) = (self.center, self.radius);
        let merged = self.join_angles(joins);
        let at = |t: f32| c + Vec2::new(t.cos(), t.sin()) * r;
        let mut out: Vec<Vec2> = Vec::new();
        if merged.is_empty() {
            let n = ((TAU * r / RING_PIECE).round() as usize).max(8);
            for k in 0..=n {
                out.push(at(-TAU * k as f32 / n as f32));
            }
            return (out, Vec::new());
        }
        for i in 0..merged.len() {
            let a0 = merged[i];
            let a1 = if i + 1 < merged.len() { merged[i + 1] } else { merged[0] - TAU };
            let span = a0 - a1; // angles decrease along the ring
            let k = ((span * r / RING_PIECE).floor() as usize).max(1);
            for j in 0..k {
                out.push(at(a0 - span * j as f32 / k as f32));
            }
        }
        out.push(out[0]);
        (out, merged.into_iter().map(at).collect())
    }
}

use crate::geom::path_length as path_len;

/// Roads reshaped by roundabouts, as built.
#[derive(Clone, Debug, Default)]
pub struct RingLayout {
    /// Per ring: the ring, its closed polyline and where roads join it.
    pub rings: Vec<(Ring, Vec<Vec2>, Vec<Vec2>)>,
    /// Pieces of each input road outside every ring, by input index.
    pub kept: Vec<(usize, Vec<Vec2>)>,
    /// Parts of roads inside a ring: what the works take up.
    pub cut: Vec<(usize, Vec<Vec2>)>,
}

/// Lay roundabouts over roads. Each ring cuts away the parts inside its
/// circle of the roads older than it (the old junction goes; the ends left
/// on the circle join the ring); roads newer than the ring are kept whole
/// inside and out and join it where they cross it. Every ring gets a vertex
/// at every join. `rings` and `roads` carry their age (gesture order) and
/// roads whether a ring may cut them at all (railways and grade-separated
/// highways pass untouched). Rings that overlap an earlier one are left out;
/// nested rings with room between them are fine.
pub fn layout_rings(rings: &[(Ring, u64)], roads: &[(Vec<Vec2>, bool, u64)]) -> RingLayout {
    let input: Vec<(Vec<Vec2>, Option<Vec<f32>>, u64)> = roads.iter().map(|(p, c, a)| (p.clone(), c.then(|| vec![0.0; p.len()]), *a)).collect();
    layout_rings_levels(rings, &input)
}

/// [w1-roads] Does a road with these points and levels meet `ring` (be cut
/// and joined to it)? A ring at grade meets the roads at grade, as before
/// (a road drawn above or below the ground anywhere passes it by); a raised
/// or sunken ring meets the roads that come to it at about its level.
pub fn ring_meets(ring: &Ring, pts: &[Vec2], levels: &[f32]) -> bool {
    let raised = levels.iter().any(|l| *l != 0.0);
    if ring.level == 0.0 {
        return !raised;
    }
    if !raised {
        return false;
    }
    // The level where the road comes to the circle.
    let k = (0..pts.len()).min_by(|&a, &b| (pts[a].distance(ring.center) - ring.radius).abs().total_cmp(&(pts[b].distance(ring.center) - ring.radius).abs()));
    k.and_then(|k| levels.get(k)).is_some_and(|l| (l - ring.level).abs() < GRADE_SEPARATION)
}

/// [w1-roads] [`layout_rings`] with each road's levels (None: never cut).
pub fn layout_rings_levels(rings: &[(Ring, u64)], roads: &[(Vec<Vec2>, Option<Vec<f32>>, u64)]) -> RingLayout {
    layout_rings_with(rings, roads, &|_, _| None, false).0
}

/// [r30-roads] (PT31-29) [`layout_rings_levels`] with the road ends the
/// ring rule before laying rules 2 built elsewhere than drawn kept where
/// they were built: `kept(age, end)` is where the end of road `age` drawn
/// at `end` (on the circle of a ring it passes by) was built. The ring
/// keeps a join there and the end goes to it, whatever arms the ring has
/// now (`World::legacy_ways`).
pub fn layout_rings_kept(rings: &[(Ring, u64)], roads: &[(Vec<Vec2>, Option<Vec<f32>>, u64)], kept: &dyn Fn(u64, Vec2) -> Option<Vec2>) -> RingLayout {
    layout_rings_with(rings, roads, kept, false).0
}

/// [r30-roads] (PT31-29) The road ends the rings moved before laying rules
/// 2: an end of a road passing a ring by (another level) lying on its
/// circle, moved onto the ring's nearest join however far. Per move: the
/// road's input index, where the end was, where it was moved to. A save
/// laid by those rules keeps its roads as built: its ways keep the old rule
/// (`World::legacy_ways`, `plan::RULES_R30`) and the load lists them.
pub fn ring_moved_ends(rings: &[(Ring, u64)], roads: &[(Vec<Vec2>, Option<Vec<f32>>, u64)]) -> Vec<(usize, Vec2, Vec2)> {
    layout_rings_with(rings, roads, &|_, _| None, true).1
}

#[allow(clippy::type_complexity)]
fn layout_rings_with(rings: &[(Ring, u64)], roads: &[(Vec<Vec2>, Option<Vec<f32>>, u64)], kept: &dyn Fn(u64, Vec2) -> Option<Vec2>, old_rule: bool) -> (RingLayout, Vec<(usize, Vec2, Vec2)>) {
    let mut moved: Vec<(usize, Vec2, Vec2)> = Vec::new();
    let mut chosen: Vec<(Ring, u64)> = Vec::new();
    for r in rings {
        if !chosen.iter().any(|o| o.0.overlaps(&r.0)) {
            chosen.push(*r);
        }
    }
    let on = |ring: &Ring, p: Vec2| (p.distance(ring.center) - ring.radius).abs() < 1e-2;
    let mut out = RingLayout::default();
    let mut joins: Vec<Vec<Vec2>> = vec![Vec::new(); chosen.len()];
    // [r30-roads] (PT31-29) The rings each road meets: only those join it.
    let mut met: Vec<Vec<usize>> = vec![Vec::new(); roads.len()];
    let mut kept_joins: Vec<(usize, Vec2)> = Vec::new();
    for (i, (pts, levels, age)) in roads.iter().enumerate() {
        let Some(levels) = levels else {
            out.kept.push((i, pts.clone()));
            continue;
        };
        let mut pieces = vec![pts.clone()];
        for (k, (ring, ring_age)) in chosen.iter().enumerate() {
            if !ring_meets(ring, pts, levels) {
                continue;
            }
            met[i].push(k);
            let older = age < ring_age;
            let mut next = Vec::new();
            for p in pieces {
                let (outside, inside) = ring.clip(&p);
                let kept_inside: Vec<Vec<Vec2>> = if older { Vec::new() } else { inside.iter().filter(|v| v.len() >= 2 && path_len(v) > 1.0).cloned().collect() };
                for o in outside.iter().chain(kept_inside.iter()) {
                    for end in [o[0], *o.last().expect("o[0] is there")] {
                        if on(ring, end) {
                            joins[k].push(end);
                        }
                    }
                }
                if older {
                    out.cut.extend(inside.into_iter().map(|c| (i, c)));
                }
                next.extend(outside);
                next.extend(kept_inside);
            }
            pieces = next;
        }
        // [r30-roads] (PT31-29) A kept end keeps its join on the ring it
        // was built to (added below when no arm joins there any more).
        for end in [pts[0], *pts.last().expect("a road")] {
            if let Some(b) = kept(*age, end) {
                if let Some(k) = chosen.iter().position(|(r, _)| on(r, b)).filter(|k| !met[i].contains(k)) {
                    kept_joins.push((k, b));
                }
            }
        }
        out.kept.extend(pieces.into_iter().map(|p| (i, p)));
    }
    // A kept end's join stands unless an arm's join is there already (the
    // ring then places it exactly as it was built).
    for (k, b) in kept_joins {
        if !joins[k].iter().any(|j| j.distance(b) < RING_JOIN_MERGE) {
            joins[k].push(b);
        }
    }
    // Rings get their vertices; arm ends move onto the vertex they share.
    for (k, (ring, _)) in chosen.iter().enumerate() {
        let (poly, placed) = ring.polyline(&joins[k]);
        for (i, pts) in out.kept.iter_mut() {
            // [r30-roads] (PT31-29) Only the ring's own arms: an end of a
            // road that passes the ring by (another level) lying on its
            // circle was moved to the ring's nearest join, Garden Avenue
            // 232 m on to Ferreira Boulevard's, across all three rings.
            let own = met[*i].contains(&k);
            let age = roads[*i].2;
            let last = pts.len() - 1;
            for end in [0, last] {
                let p = pts[end];
                if !on(ring, p) {
                    continue;
                }
                // An arm's end goes to the nearest join; [r30-roads] a kept
                // end to its join as built (the old rule: any end on the
                // circle to the nearest join).
                let toward = if own || old_rule { Some(p) } else { kept(age, p).filter(|b| on(ring, *b)) };
                let Some(t) = toward else { continue };
                if let Some(q) = Ring::nearest_join(&placed, t) {
                    if !own && q != p {
                        moved.push((*i, p, q));
                    }
                    pts[end] = q;
                }
            }
        }
        out.rings.push((*ring, poly, placed));
    }
    (out, moved)
}
