//! Junction mouths and pads: where each arm's own carriageway stops and the
//! junction's surface takes over, and where its lane markings stop.
//!
//! Every run's carriageway used to be drawn right through to the node, with
//! a round pad of the junction's radius laid over the middle. That drew the
//! lane lines of every arm across the junction box (a grid of edge and
//! centre lines), bulged the round pad out between arms with no corner (a
//! dark disc over the bare ground, into a roundabout's island, past a dead
//! end), and left the arms' strips overlapping, coplanar, wherever two arms
//! meet at a sharp angle. Now each arm stops at its *mouth* (the junction's
//! radius, or further out where a neighbour at a sharp angle still overlaps
//! it), its markings stop at its stop line, and the pad is the polygon
//! through the arms' mouths and the corners' kerb lines: nothing outside the
//! roads, nothing over the corners' aprons.

use super::*;

/// [r45-crew] A bend of a street before its mouth: where it is, how far out from the junction
/// along the street, and the way that goes on from there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bend {
    pub at: Vec2,
    pub out: f32,
    pub on: Vec2,
}

/// One street arriving at a junction drawn with a pad.
#[derive(Clone, Debug)]
pub(crate) struct Mouth {
    pub seg: SegmentId,
    /// Away from the node.
    pub dir: Vec2,
    pub hw: f32,
    /// Distance from the node where the arm's own carriageway begins.
    pub at: f32,
    /// Distance from the node where its lane markings begin: the stop line
    /// beyond its crosswalk, the give-way line at a roundabout, or the mouth
    /// (farther out, where its lanes end before that).
    pub marks: f32,
    /// [r47-cross] How far out its stop line lies where no crosswalk is before
    /// it: just before the end of its lanes, where their drivers wait (on the
    /// junction's own asphalt, where that reaches farther out than they do).
    pub stop: f32,
    /// A roundabout's ring: its centre and radius. The arm follows the
    /// circle (`dir` is its tangent at the node).
    pub ring: Option<(Vec2, f32)>,
    /// Where the street bends before its mouth, from the junction out.
    pub bends: Vec<Bend>,
    /// [sweep-visual] How far out the arm would have to start to clear its
    /// sharpest neighbour, before `at` was held to its first piece: more
    /// than `at` where the overlap runs on past that piece (a ramp drawn
    /// into a street at a sharp angle).
    pub want: f32,
}

impl Mouth {
    /// The middle of the arm's mouth and its direction there (along the
    /// circle for a ring's arm, around the bend for one that bends first).
    pub(super) fn mouth(&self, here: Vec2) -> (Vec2, Vec2) {
        if let Some(b) = self.bends.last() {
            return (b.at + b.on * (self.at - b.out), b.on);
        }
        match self.ring {
            Some((c, r)) if r > 1.0 => {
                let radial = (here - c).normalize_or_zero();
                let s = if radial.perp_dot(self.dir) >= 0.0 { 1.0 } else { -1.0 };
                let a = radial.to_angle() + s * self.at / r;
                let rm = Vec2::from_angle(a);
                (c + rm * r, Vec2::new(-rm.y, rm.x) * s)
            }
            _ => (here + self.dir * self.at, self.dir),
        }
    }

    /// The points of its curb line at those bends, from the junction out, on its counter-clockwise
    /// (`side` 1) or clockwise side (-1), where the two pieces' edges meet: past the corner of the
    /// junction (`tip`), and none where the mouth cuts the inside of a bend off.
    fn bend_corners(&self, here: Vec2, side: f32, tip: Option<Vec2>) -> Vec<Vec2> {
        let mut edge = vec![here + self.dir.perp() * self.hw * side];
        let mut before = self.dir;
        for b in &self.bends {
            let (n, m) = (before.perp(), b.on.perp());
            let p = b.at + (n + m) / (1.0 + n.dot(m)) * self.hw * side;
            if (p - b.at).dot(b.on) < self.at - b.out - 0.05 {
                edge.push(p);
            }
            before = b.on;
        }
        let (mid, on) = self.mouth(here);
        edge.push(mid + on.perp() * self.hw * side);
        let far = |w: &[Vec2], p: Vec2| nd_sim::roads::project_on_segment(p, w[0], w[1]).1.distance(p);
        let from = tip.and_then(|p| (0..edge.len() - 1).min_by(|&a, &b| far(&edge[a..], p).total_cmp(&far(&edge[b..], p)))).unwrap_or(0);
        edge[from + 1..edge.len() - 1].iter().copied().filter(|p| tip.is_none_or(|t| t.distance(*p) > 0.05)).collect()
    }
}

/// How far out along its arms a junction's own marks and poles are looked for, m.
const ARM_MOST: f32 = 60.0;

/// [r47-cross] The middle of arm `s` of junction `n` as it runs, over all of its pieces: beyond
/// what people walk along as one street (`nd_sim::walk::arm_line`), and on a highway.
pub(super) fn arm_way(roads: &RoadNetwork, n: NodeId, s: SegmentId) -> Vec<Vec2> {
    let out = roads.pieces_from(n, s).take_while(|p| p.start < ARM_MOST);
    std::iter::once(roads.node(n).pos).chain(out.map(|p| roads.node(p.far).pos)).collect()
}

/// [r47-cross] How far out along arm `s` of junction `n` the lanes that come in over it end: where
/// their drivers wait. 0 with none. (A highway's end 30 m out, several pieces on, where a street
/// comes in at a narrow angle; the stop line lay across the middle of the junction.)
fn lanes_end(roads: &RoadNetwork, net: &LaneNetwork, n: NodeId, s: SegmentId) -> f32 {
    let Some(lanes) = net.lanes_on(&s) else { return 0.0 };
    let way = arm_way(roads, n, s);
    let out = |p: Vec2| nd_sim::geom::project_on_poly(&way, p).map_or(0.0, |(s, _)| s);
    let ends = lanes.iter().filter(|&&l| net.comes_to(l, n)).map(|&l| &net.lanes[l as usize]).map(|l| (out(l.start()), out(l.end())));
    ends.filter(|(start, end)| end < start).map(|(_, end)| end).fold(0.0, f32::max)
}

/// [r45-crew] Where the street that leaves `n` as `s` bends nearer than `at`, from there out.
/// ([r47-cross] However often: a tight curve is laid in pieces of 4 to 6 m, two or three of them
/// before its mouth. After the first of its bends it was taken to run straight, and slivers of
/// lawn lay in the lanes.)
fn bends_before(roads: &RoadNetwork, n: NodeId, s: SegmentId, at: f32) -> Vec<Bend> {
    let mut bends = Vec::new();
    let (mut near, mut piece, mut out) = (n, s, 0.0);
    // (No street is laid in more pieces than this before its mouth.)
    for _ in 0..24 {
        let (m, fwd, bwd) = oriented(roads, piece, near);
        let (a, b) = (roads.node(near).pos, roads.node(m).pos);
        out += a.distance(b);
        let Some(next) = continuation(roads, m, piece, fwd, bwd).filter(|_| out < at) else { break };
        let on = (roads.node(oriented(roads, next, m).0).pos - b).normalize_or_zero();
        // (Half a degree and it is straight; a hairpin is nothing to go around.)
        let turn = (b - a).normalize_or_zero().dot(on);
        if turn <= 0.0 {
            break;
        }
        if turn < 0.99996 {
            bends.push(Bend { at: b, out, on });
        }
        (near, piece) = (m, next);
    }
    bends
}

/// The ramp of a highway's merge or diverge at `n` (three streets, two of
/// them highway carriageways): drawn as a taper and gore, no pad.
pub(crate) fn gore_ramp(roads: &RoadNetwork, n: NodeId) -> Option<SegmentId> {
    roads.gore_ramp(n)
}

/// Is `n` a junction drawn with a pad: three or more streets, not a ramp's
/// gore and not a level crossing?
pub(crate) fn pad_node(roads: &RoadNetwork, n: NodeId) -> bool {
    roads.street_degree(n) >= 3 && gore_ramp(roads, n).is_none() && !roads.node(n).segments.iter().any(|&s| roads.segment(s).alive && roads.segment(s).is_rail())
}

/// Does the arm `sid` at junction `n` get a marked crosswalk (as
/// `crossing_cuts` and `nd_sim::walk` have it)?
pub(crate) fn has_crosswalk(roads: &RoadNetwork, n: NodeId, sid: SegmentId) -> bool {
    let seg = roads.segment(sid);
    !(seg.fronts_nothing() || (roads.ring_of_node(n).is_some() && roads.ring_of_segment(sid).is_some()))
}

/// [w1-roads] An off-ramp's mouth at a signalled junction: the walk graph
/// opens a crossing there with the junction's walk lights
/// (`World::refresh_crossings`), so it is painted and lit like any arm's
/// crosswalk. An on-ramp's mouth (traffic turns in on every green) and a
/// slip road at an unsignalled junction stay unmarked.
pub(crate) fn lit_ramp_mouth(roads: &RoadNetwork, net: &LaneNetwork, n: NodeId, sid: SegmentId) -> bool {
    let seg = roads.segment(sid);
    if !seg.alive || !seg.is_street() || seg.tunnel || seg.is_highway() || !seg.ramp {
        return false;
    }
    let (arriving, leaving) = if seg.b == n { (seg.lanes_fwd, seg.lanes_bwd) } else { (seg.lanes_bwd, seg.lanes_fwd) };
    if arriving == 0 || leaving > 0 {
        return false;
    }
    net.node_intersection.get(n.0 as usize).and_then(|&k| net.intersections.get(k)).is_some_and(|i| i.signalized)
}

/// Distance along an arm with half width `hw_a`, at an angle `theta` from a
/// neighbour of half width `hw_b`, past which its side toward the
/// neighbour is clear of the neighbour's carriageway (where the two facing
/// kerb lines meet). Zero for arms 90 degrees or more apart.
pub(crate) fn separation(hw_a: f32, hw_b: f32, theta: f32) -> f32 {
    if theta >= std::f32::consts::FRAC_PI_2 - 1e-3 {
        return 0.0;
    }
    let s = theta.sin().max(0.02);
    (hw_b + hw_a * theta.cos()) / s
}

/// The arms of a junction with their mouths, in counter-clockwise order.
pub(crate) fn mouths(roads: &RoadNetwork, net: &LaneNetwork, n: NodeId) -> Vec<Mouth> {
    let here = roads.node(n).pos;
    let r = net.node_radius.get(n.0 as usize).copied().unwrap_or(4.0) + 0.3;
    let on_ring = roads.ring_of_node(n).is_some();
    let mut arms: Vec<(SegmentId, Vec2, f32, f32, Option<(Vec2, f32)>)> = roads
        .node(n)
        .segments
        .iter()
        .copied()
        .filter(|&s| roads.segment(s).alive && roads.segment(s).is_street())
        .filter_map(|s| {
            let seg = roads.segment(s);
            let far = roads.node(if seg.a == n { seg.b } else { seg.a }).pos;
            let len = far.distance(here);
            let mut d = (far - here).normalize_or_zero();
            // A ring's piece leaves along the circle's tangent, not its chord.
            let ring = roads.ring_of_segment(s).and_then(|k| roads.rings.get(k)).map(|r| (r.center, r.radius));
            if let Some((c, _)) = ring {
                let radial = (here - c).normalize_or_zero();
                let t = Vec2::new(-radial.y, radial.x);
                d = if t.dot(d) >= 0.0 { t } else { -t };
            }
            (d != Vec2::ZERO).then_some((s, d, seg.half_width(), len, ring))
        })
        .collect();
    arms.sort_by(|x, y| x.1.y.atan2(x.1.x).total_cmp(&y.1.y.atan2(y.1.x)).then(x.0 .0.cmp(&y.0 .0)));
    arms.iter()
        .map(|&(sid, d, hw, len, ring)| {
            // Out past any neighbour at a sharp angle that still overlaps it,
            // but never past most of the piece itself.
            let sep = arms.iter().filter(|o| o.0 != sid).map(|o| separation(hw, o.2, d.dot(o.1).clamp(-1.0, 1.0).acos())).fold(0.0f32, f32::max);
            let at = r.max(sep.min((len - 1.0).max(r)));
            let lanes = if on_ring { 0.0 } else { lanes_end(roads, net, n, sid) };
            let marks = if on_ring && roads.ring_of_segment(sid).is_none() {
                r + 0.9
            } else if has_crosswalk(roads, n, sid) && !on_ring {
                nd_sim::walk::crosswalk_setback(roads, n, sid) + nd_sim::walk::CROSSWALK_HALF + 0.5
            } else {
                lanes
            };
            let bends = if ring.is_some() { Vec::new() } else { bends_before(roads, n, sid, at) };
            Mouth { seg: sid, dir: d, hw, at, marks: marks.max(at), stop: if lanes > 0.0 { lanes } else { at } + 0.5, ring, bends, want: r.max(sep) }
        })
        .collect()
}

/// [sweep-visual] The `arms` of `node` but `seg`, as polylines with their half
/// widths (only those that front nothing, a ramp or a highway, with
/// `ramps_only`).
pub(super) fn arms_beside(roads: &RoadNetwork, runs: &[Run], arm_run: &HashMap<(u32, u32), usize>, node: NodeId, arms: &[SegmentId], seg: Option<SegmentId>, ramps_only: bool) -> Vec<(Vec<Vec2>, f32)> {
    arms.iter()
        .filter(|&&s| Some(s) != seg && (!ramps_only || roads.segment(s).fronts_nothing()))
        .filter_map(|&s| arm_run.get(&(node.0, s.0)).map(|&ri| (runs[ri].points.clone(), roads.segment(s).half_width())))
        .collect()
}

/// [sweep-visual] How far along its run (`path`, out from the junction) arm
/// `seg` of a junction's arms `m` is a strip of its own: from its mouth, or
/// where its overlap with a neighbor at a sharp angle runs on past its first
/// piece, from where it is clear of the `others`. None where it is no arm.
pub(super) fn strip_start(m: &[Mouth], seg: Option<SegmentId>, path: &[Vec2], hw: f32, others: impl FnOnce() -> Vec<(Vec<Vec2>, f32)>) -> Option<f32> {
    let m = m.iter().find(|m| Some(m.seg) == seg)?;
    Some(if m.want > m.at + 0.5 { clear_along(path, m.at, path_length(path) * 0.45, &[-hw, 0.0, hw], &others()) } else { m.at })
}

/// A point of a pad's outline and the arms whose heights it takes: one arm
/// for a point of a mouth, two for a corner where their kerb lines meet.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PadPoint {
    pub p: Vec2,
    pub arms: [usize; 2],
}

/// The pad of a junction at `here` with arms `m` (counter-clockwise): each
/// arm's mouth across its carriageway, and between neighbours the point
/// where their facing kerb lines meet (the corner's apron lies beyond it),
/// else (arms straight on, or turned away) the straight edge between
/// mouths.
pub(crate) fn pad_outline(here: Vec2, m: &[Mouth]) -> Vec<PadPoint> {
    pad_outline_with(here, m, &|_, _| Vec::new())
}

/// `pad_outline`, taking the point where two neighbours' kerb lines meet
/// from `corner` (the rounded corner's own apron starts there: drawn from
/// the arms' paths it differs a little from the straight arms' on a curved
/// street, and the two used to leave a sliver of bare ground between), or,
/// around the outside of a fork, the curb there from arm to arm (`Corner::pad`).
pub(crate) fn pad_outline_with(here: Vec2, m: &[Mouth], corner: &dyn Fn(SegmentId, SegmentId) -> Vec<Vec2>) -> Vec<PadPoint> {
    let mut out = Vec::new();
    let k = m.len();
    for i in 0..k {
        let a = &m[i];
        let (mid, along) = a.mouth(here);
        let left = Vec2::new(-along.y, along.x);
        // The clockwise side of the arm, then its counter-clockwise side.
        out.push(PadPoint { p: mid - left * a.hw, arms: [i, i] });
        out.push(PadPoint { p: mid + left * a.hw, arms: [i, i] });
        if k < 2 {
            continue;
        }
        let j = (i + 1) % k;
        let b = &m[j];
        // Two pieces of a ring: the circle runs on between them. [r45-crew]
        // (Straight from mouth to mouth, the asphalt lay on the island of a
        // small circle in two flat slivers.)
        if let (Some((c, _)), Some(_)) = (a.ring, b.ring) {
            let (from, (bm, bd)) = (mid + left * a.hw - c, b.mouth(here));
            let to = bm - Vec2::new(-bd.y, bd.x) * b.hw - c;
            let n = (from.distance(to) / 1.5).ceil() as usize;
            let turn = from.angle_to(to);
            out.extend((1..n).map(|k| PadPoint { p: c + Vec2::from_angle(turn * k as f32 / n as f32).rotate(from), arms: [i, j] }));
            continue;
        }
        let edge = corner(a.seg, b.seg);
        let between = if edge.is_empty() { facing(here, a, b).into_iter().collect() } else { edge };
        // [r45-crew] Around the bends of an arm that has some before its mouth:
        // the pad's edge ran straight on past them, beside the street's own
        // asphalt, and a wedge of lawn lay in the lanes.
        out.extend(a.bend_corners(here, 1.0, between.first().copied()).into_iter().rev().map(|p| PadPoint { p, arms: [i, i] }));
        out.extend(between.iter().map(|&p| PadPoint { p, arms: [i, j] }));
        out.extend(b.bend_corners(here, -1.0, between.last().copied()).into_iter().map(|p| PadPoint { p, arms: [j, j] }));
    }
    out
}

/// Where the curb lines of two neighbors that face each other meet: `a`'s
/// counter-clockwise side and `b`'s clockwise side.
fn facing(here: Vec2, a: &Mouth, b: &Mouth) -> Option<Vec2> {
    let left = Vec2::new(-a.dir.y, a.dir.x);
    let lb = Vec2::new(-b.dir.y, b.dir.x);
    let (pa, pb) = (here + left * a.hw, here - lb * b.hw);
    let den = a.dir.perp_dot(b.dir);
    if den.abs() < 0.05 {
        // [r45-crowd] Straight on: a point square to the junction, at its
        // height (`kerb::across_from`).
        return (a.dir.dot(b.dir) < 0.0).then(|| here + left * a.hw.min(b.hw));
    }
    let w = pb - pa;
    let (sa, sb) = (w.perp_dot(b.dir) / den, w.perp_dot(a.dir) / den);
    // Out to it even past one arm's mouth: the chord between the mouths left a
    // sliver of bare ground between it, that arm's curb line and the corner's
    // apron (which begins at the point).
    (sa > 0.05 && sb > 0.05 && sa < 60.0 && sb < 60.0).then(|| pa + a.dir * sa)
}

/// How far along arm `seg` of a junction (arms `m`) a kerb on its
/// counter-clockwise (`ccw`) or clockwise side must stay back for the kerb
/// and the pavement behind it to be clear of every neighbour on that side:
/// its carriageway and its pavement. Arms 90 degrees or more apart never
/// overlap. Used where the side has no rounded corner of its own (one could
/// not be fitted): such a kerb used to start at the junction's radius
/// whatever the angle and ran across a neighbour's lanes.
pub(crate) fn kerb_clearance(m: &[Mouth], seg: SegmentId, ccw: bool) -> f32 {
    let Some(a) = m.iter().find(|x| x.seg == seg) else { return 0.0 };
    m.iter()
        .filter(|o| o.seg != seg && (a.dir.perp_dot(o.dir) > 0.0) == ccw)
        .map(|o| {
            let theta = a.dir.dot(o.dir).clamp(-1.0, 1.0).acos();
            let sw = nd_sim::zoning::SIDEWALK;
            separation(a.hw, o.hw + sw, theta).max(separation(a.hw + sw, o.hw, theta)) + 0.3
        })
        .fold(0.0, f32::max)
}

/// The kerbed end of a street that just stops, at `p` on its centre line
/// with `d` pointing out past the end: a kerb across the carriageway with
/// the pavement behind it, and the two squares of paving that join it to
/// the side pavements. A round pad used to bulge out past the end there.
pub(super) fn cul_de_sac(g: &mut Geometry, p: Vec2, d: Vec2, hw: f32, c: &KerbColours) {
    let right = Vec2::new(-d.y, d.x);
    let sw = nd_sim::zoning::SIDEWALK;
    kerb_ribbon(g, &[p + right * hw, p - right * hw], None, 1.0, sw, true, false, &[], c);
    let top = KERB_H - 0.01;
    for side in [-1.0f32, 1.0] {
        let r = right * side;
        let sq = [p + r * hw, p + r * (hw + sw), p + r * (hw + sw) + d * sw, p + r * hw + d * sw];
        g.part(Paving).ground_polygon(&sq, top, c.paving);
        let v3 = |q: Vec2, y: f32| Vec3::new(q.x, y, q.y);
        for (a, b, out) in [(sq[1], sq[2], r), (sq[2], sq[3], d)] {
            g.part(Paving).quad_facing([v3(a, 0.0), v3(b, 0.0), v3(b, top), v3(a, top)], Vec3::new(out.x, 0.0, out.y), c.paving);
        }
    }
}

/// Where something `off` or nearer to the middle of the street `way`, which leads out from a
/// junction, comes to stand `off` from it on the side it is on. `None` for what stands clear of
/// that street, or behind the junction.
fn moved_off(way: &[Vec2], p: Vec2, off: f32) -> Option<Vec2> {
    let far = |w: &[Vec2]| nd_sim::roads::project_on_segment(p, w[0], w[1]).1.distance_squared(p);
    let w = way.windows(2).min_by(|a, b| far(a).total_cmp(&far(b)))?;
    let dir = (w[1] - w[0]).normalize_or_zero();
    let (along, lat) = ((p - w[0]).dot(dir), (p - w[0]).perp_dot(dir));
    if (w[0] == way[0] && along <= -0.5) || lat.abs() >= off - 1e-3 {
        return None;
    }
    // `perp_dot(dir)` is positive on the clockwise side of the arm.
    let side = if lat >= 0.0 { 1.0 } else { -1.0 };
    Some(w[0] + dir * along + Vec2::new(dir.y, -dir.x) * side * off)
}

/// A pole meant for the pavement by junction `n` (arms `m`), at the arm whose
/// lanes run on `seg`: moved out sideways (to `clear` past the kerb) from any
/// arm's carriageway it stands in. Signal and walk-light poles were placed from
/// their own arm alone, so at a junction of five arms or a sharp fork they
/// stood in a neighbour's lanes. If that leaves it on the junction's own
/// surface (between arms, beyond any kerb), it is moved out along its arm, on
/// the same side, until it stands on the pavement: a signal pole of a five-way
/// junction stood in the middle of the junction. [r47-cross] The arms as they
/// run: on a curve the crosswalk and its poles stand well off the line on which
/// the street leaves the junction.
pub(crate) fn place_pole(roads: &RoadNetwork, net: &LaneNetwork, n: NodeId, m: &[Mouth], seg: SegmentId, p: Vec2, clear: f32) -> Vec2 {
    let here = roads.node(n).pos;
    let way = |a: &Mouth| {
        let line = arm_way(roads, n, a.seg);
        // (A ring's arm goes off on the circle's tangent.)
        (if line.len() > 1 { line } else { vec![here, here + a.dir * 60.0] }, a.hw + clear)
    };
    let ways: Vec<(Vec<Vec2>, f32)> = m.iter().map(way).collect();
    let mut p = p;
    for _ in 0..4 {
        let Some(q) = ways.iter().find_map(|(w, off)| moved_off(w, p, *off)) else { break };
        p = q;
    }
    let pad: Vec<Vec2> = pad_outline(here, m).iter().map(|q| q.p).collect();
    let on_road = |q: Vec2| ways.iter().any(|(w, off)| moved_off(w, q, *off).is_some()) || (pad.len() >= 3 && nd_sim::zoning::point_in_polygon(q, &pad));
    if !on_road(p) {
        return p;
    }
    let Some(k) = m.iter().position(|a| net.lanes_of(a.seg) == net.lanes_of(seg)) else { return p };
    let (way, off) = &ways[k];
    let Some((s, _)) = nd_sim::geom::project_on_poly(way, p) else { return p };
    let (mid, dir) = point_along(way, s);
    let side = if (p - mid).perp_dot(dir) >= 0.0 { 1.0 } else { -1.0 };
    let mut along = s.max(m[k].at);
    for _ in 0..60 {
        let (mid, dir) = point_along(way, along);
        let q = mid + Vec2::new(dir.y, -dir.x) * side * *off;
        if !on_road(q) {
            return q;
        }
        along += 0.5;
    }
    p
}

/// How much further back than the lane's end (the junction's radius) the
/// stop line of arm `seg` at junction `n` is painted, past what an ordinary
/// junction has (4 m: the crosswalk between): the signal's pole and heads
/// go back with it, or at a sharp fork they hang inside the junction.
pub(crate) fn extra_stop_back(roads: &RoadNetwork, net: &LaneNetwork, n: NodeId, seg: SegmentId) -> f32 {
    if !pad_node(roads, n) {
        return 0.0;
    }
    // [interchange] Where the lanes end: the node's radius, further out at a
    // sharp fork (`walk::stop_back`, where the sim now stops cars).
    let r = net.node_radius.get(n.0 as usize).copied().unwrap_or(4.0) + net.stop_back.get(&(n, seg)).copied().unwrap_or(0.0);
    mouths(roads, net, n).iter().find(|m| m.seg == seg).map_or(0.0, |m| (m.marks - r - 4.0).max(0.0))
}

/// Does `p` (at about height `z`) stand on the carriageway of a street:
/// within its half width less `margin`, at its height (a deck overhead or a
/// tunnel under it does not count)? `heights` and `inner` as
/// `StreetInput`'s, empty for a flat city. Street furniture is laid out
/// along each run on its own; at a sharp fork, a five-way junction or round
/// a tight bend a lamp or bin landed in a neighbour's lanes.
pub(crate) fn on_carriageway(roads: &RoadNetwork, heights: &[f32], inner: &[Vec<(f32, f32)>], p: Vec2, z: f32, margin: f32) -> bool {
    roads.segments_in_box(p - Vec2::splat(30.0), p + Vec2::splat(30.0)).any(|o| {
        let os = roads.segment(o);
        if !os.alive || !os.is_street() || os.tunnel {
            return false;
        }
        let (a, b) = roads.segment_points(o);
        let (t, q) = nd_sim::roads::project_on_segment(p, a, b);
        q.distance(p) < os.half_width() - margin && (heights.is_empty() || (nd_sim::landscape::way_height(roads, heights, inner, o, t) - z).abs() < 2.5)
    })
}

/// [fix/buildings-ui] Does a deck pass over `p` (standing at height `z`):
/// some way that is not a tunnel (a street, highway, ramp, path or track)
/// within `reach` of its edge, between 0.8 m and `height` above? Street
/// trees, lamps and poles under a viaduct would poke through it (G15).
pub(crate) fn under_deck(roads: &RoadNetwork, heights: &[f32], inner: &[Vec<(f32, f32)>], p: Vec2, z: f32, reach: f32, height: f32) -> bool {
    if heights.is_empty() {
        return false;
    }
    roads.segments_in_box(p - Vec2::splat(40.0), p + Vec2::splat(40.0)).any(|o| {
        let os = roads.segment(o);
        if !os.alive || os.tunnel {
            return false;
        }
        let (a, b) = roads.segment_points(o);
        let (t, q) = nd_sim::roads::project_on_segment(p, a, b);
        if q.distance(p) >= os.half_width() + reach {
            return false;
        }
        let dz = nd_sim::landscape::way_height(roads, heights, inner, o, t) - z;
        dz > 0.8 && dz < height
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rich() -> LandValue {
        let mut lv = LandValue::new(800.0, 50.0);
        for v in &mut lv.values {
            *v = 0.9;
        }
        lv
    }

    fn draw(roads: &RoadNetwork, net: &LaneNetwork) -> Geometry {
        let lv = rich();
        let pal = Palette::default();
        generate_street(&StreetInput { roads, net, land_value: &lv, palette: &pal, seed: 4, heights: &[], inner: &[], layer: StreetLayer::All, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &[], floors: None })
    }

    /// Junctions of the shapes the QA walk found wrong: a crossroads, a T,
    /// five arms, forks at 25 and 11 degrees, a dead end and a roundabout.
    fn awkward() -> (RoadNetwork, LaneNetwork) {
        use nd_sim::plan::{Gesture, GestureId, Plan};
        let mut plan = Plan::default();
        let mut id = 0;
        let mut road = |plan: &mut Plan, pts: &[Vec2]| {
            id += 1;
            plan.gestures.insert(GestureId(id), Gesture::Road { points: pts.to_vec(), lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        };
        road(&mut plan, &[Vec2::new(-700.0, 0.0), Vec2::new(-500.0, 0.0)]);
        road(&mut plan, &[Vec2::new(-600.0, -100.0), Vec2::new(-600.0, 100.0)]);
        road(&mut plan, &[Vec2::new(-400.0, 0.0), Vec2::new(-250.0, 0.0)]);
        road(&mut plan, &[Vec2::new(-320.0, 0.0), Vec2::new(-320.0, 120.0)]);
        let c = Vec2::new(-100.0, 0.0);
        for k in 0..5 {
            road(&mut plan, &[c, c + Vec2::from_angle((90.0f32 + 72.0 * k as f32).to_radians()) * 120.0]);
        }
        road(&mut plan, &[Vec2::new(60.0, 0.0), Vec2::new(300.0, 0.0)]);
        road(&mut plan, &[Vec2::new(140.0, 0.0), Vec2::new(140.0, 0.0) + Vec2::from_angle(25f32.to_radians()) * 150.0]);
        road(&mut plan, &[Vec2::new(380.0, 0.0), Vec2::new(600.0, 0.0)]);
        road(&mut plan, &[Vec2::new(400.0, 0.0), Vec2::new(400.0, 0.0) + Vec2::from_angle(11f32.to_radians()) * 200.0]);
        road(&mut plan, &[Vec2::new(-200.0, 300.0), Vec2::new(200.0, 300.0)]);
        road(&mut plan, &[Vec2::new(0.0, 200.0), Vec2::new(0.0, 400.0)]);
        plan.gestures.insert(GestureId(99), Gesture::Roundabout { center: Vec2::new(0.0, 300.0), radius: 25.0, lanes: 1, level: 0.0 });
        let (built, rings) = plan.built_roads();
        let mut roads = RoadNetwork::default();
        roads.rings = rings;
        for (_, pts, f, b, k) in built {
            roads.add_polyline_kind(&pts, f, b, k);
        }
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        (roads, net)
    }

    /// How far `p` lies outside the nearest street's carriageway (negative
    /// inside it).
    fn outside_carriageways(roads: &RoadNetwork, p: Vec2) -> f32 {
        roads
            .alive_segments()
            .filter(|(_, s)| s.is_street())
            .map(|(sid, s)| {
                // A ring's pieces follow its circle.
                if let Some(ring) = roads.ring_of_segment(sid).and_then(|k| roads.rings.get(k)) {
                    return (p.distance(ring.center) - ring.radius).abs() - s.half_width();
                }
                let (a, b) = roads.segment_points(sid);
                nd_sim::roads::project_on_segment(p, a, b).1.distance(p) - s.half_width()
            })
            .fold(f32::INFINITY, f32::min)
    }

    /// No lane line of any arm is drawn inside a junction: they stop at the
    /// stop line (the edge and centre lines of every arm used to cross the
    /// junction box in a grid).
    #[test]
    fn lane_markings_stop_at_the_junctions() {
        let (roads, net) = awkward();
        let g = draw(&roads, &net);
        let paint = g.get(Paint);
        let mut checked = 0;
        for (i, node) in roads.nodes.iter().enumerate() {
            let n = NodeId(i as u32);
            if !pad_node(&roads, n) || roads.ring_of_node(n).is_some() {
                continue;
            }
            checked += 1;
            let r = net.node_radius[i] - 0.3;
            let inside: Vec<_> = paint.positions.iter().filter(|p| (p[1] - MARK_Y).abs() < 1e-4 && Vec2::new(p[0], p[2]).distance(node.pos) < r).collect();
            assert!(inside.is_empty(), "junction at {:?}: {} lane-line vertices inside, e.g. {:?}", node.pos, inside.len(), inside.first());
        }
        assert!(checked >= 5, "{checked} junctions");
    }

    /// The junction pads stay on the roads: every vertex drawn at the pads'
    /// height lies on a carriageway or in a corner's apron, never out past
    /// a dead end, into a roundabout's island or over the ground between
    /// two arms (the round pad bulged out at all three).
    #[test]
    fn junction_pads_stay_on_the_roads() {
        let (roads, net) = awkward();
        let g = draw(&roads, &net);
        let corners = junction_corners(&roads, &net, &build_runs(&roads));
        let in_apron = |p: Vec2| corners.by_node.values().flatten().any(|c| c.apron.len() >= 3 && (nd_sim::zoning::point_in_polygon(p, &c.apron) || nd_sim::geom::distance_to_outline(p, &c.apron) < 0.05));
        let mut seen = 0;
        for p in g.get(Asphalt).positions.iter().filter(|p| (p[1] - (ASPHALT_Y + 0.01)).abs() < 1e-4) {
            let q = Vec2::new(p[0], p[2]);
            seen += 1;
            assert!(outside_carriageways(&roads, q) < 0.1 || in_apron(q), "pad vertex off the roads at {q:?}");
        }
        assert!(seen > 50);
        // The roundabout's island is open land: no asphalt over its middle.
        let ring = roads.rings[0];
        let island = ring.radius - ring.half_width() - 0.5;
        let bad: Vec<_> = g.get(Asphalt).positions.iter().filter(|p| Vec2::new(p[0], p[2]).distance(ring.center) < island).collect();
        assert!(bad.is_empty(), "asphalt in the island: {bad:?} (island radius {island}, centre {:?})", ring.center);
    }

    /// Where two arms meet at a sharp angle their carriageways overlap for
    /// tens of metres: nowhere are two pieces of asphalt drawn at the same
    /// height over the same spot (they flickered through each other).
    #[test]
    fn no_coplanar_asphalt_at_forks() {
        let (roads, net) = awkward();
        let g = draw(&roads, &net);
        let m = g.get(Asphalt);
        let tris: Vec<([Vec2; 3], f32)> = m
            .indices
            .chunks(3)
            .filter_map(|t| {
                let p = [t[0], t[1], t[2]].map(|i| m.positions[i as usize]);
                let flat = (p[0][1] - p[1][1]).abs() < 1e-4 && (p[1][1] - p[2][1]).abs() < 1e-4;
                flat.then(|| (p.map(|v| Vec2::new(v[0], v[2])), p[0][1]))
            })
            .collect();
        let inside = |t: &[Vec2; 3], q: Vec2| {
            let s = |a: Vec2, b: Vec2| (b - a).perp_dot(q - a);
            let (d0, d1, d2) = (s(t[0], t[1]), s(t[1], t[2]), s(t[2], t[0]));
            (d0 > 1e-3 && d1 > 1e-3 && d2 > 1e-3) || (d0 < -1e-3 && d1 < -1e-3 && d2 < -1e-3)
        };
        for at in [Vec2::new(140.0, 0.0), Vec2::new(400.0, 0.0), Vec2::new(-100.0, 0.0), Vec2::new(-600.0, 0.0)] {
            for gx in -30..=60 {
                for gy in -15..=30 {
                    let q = at + Vec2::new(gx as f32, gy as f32) * 0.7 + Vec2::splat(0.013);
                    let ys: Vec<f32> = tris.iter().filter(|(t, _)| inside(t, q)).map(|(_, y)| *y).collect();
                    for (i, a) in ys.iter().enumerate() {
                        assert!(!ys[i + 1..].iter().any(|b| (a - b).abs() < 5e-4), "two asphalt surfaces at {a} over {q:?}");
                    }
                }
            }
        }
    }

    /// Nothing that stands up (lamps, poles, bins, trees, signal and walk
    /// light poles) stands on any street's lanes; above head height the
    /// signal arms and heads hang over them on purpose.
    #[test]
    fn no_furniture_on_the_lanes() {
        let (roads, net) = awkward();
        let g = draw(&roads, &net);
        for s in [Matte, Metal, Wood, Glass, Panel, Foliage] {
            for p in &g.get(s).positions {
                if p[1] < 0.3 || p[1] > 3.5 {
                    continue;
                }
                let q = Vec2::new(p[0], p[2]);
                let on = roads.alive_segments().filter(|(_, sg)| sg.is_street()).any(|(sid, sg)| {
                    let (a, b) = roads.segment_points(sid);
                    nd_sim::roads::project_on_segment(q, a, b).1.distance(q) < sg.widths().lanes - 0.2
                });
                assert!(!on, "{s:?} at {:?} stands on the lanes", p);
            }
        }
    }

    /// A street that just ends is kerbed round its end: a kerb across it
    /// and no asphalt out past it.
    #[test]
    fn a_dead_end_is_kerbed_round() {
        let (roads, net) = awkward();
        let g = draw(&roads, &net);
        // The crossroads' west arm ends at x = -700.
        let past = g.get(Asphalt).positions.iter().any(|p| p[0] < -700.05 && p[2].abs() < 8.0);
        assert!(!past, "asphalt past the end");
        let near: Vec<_> = g.get(Concrete).positions.iter().filter(|p| (p[0] + 700.0).abs() < 1.0 && p[2].abs() < 6.0).collect();
        let kerb = near.iter().filter(|p| (p[0] + 700.0).abs() < 0.4 && p[2].abs() < 5.01 && (p[1] - KERB_H).abs() < 1e-3).count();
        assert!(kerb >= 2, "a kerb across the end: {near:?}");
    }

    /// Lane arrows on a short block clear the zebra of the junction behind
    /// them, and at a fork they stand before its stop line, not inside it.
    #[test]
    fn lane_arrows_keep_off_the_crosswalks() {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
        for x in [-15.0f32, 15.0] {
            roads.add_polyline(&[Vec2::new(x, -100.0), Vec2::new(x, 100.0)], 1, 1);
        }
        let fork = Vec2::new(0.0, 300.0);
        roads.add_polyline(&[Vec2::new(-150.0, 300.0), Vec2::new(150.0, 300.0)], 1, 1);
        roads.add_polyline(&[fork, fork + Vec2::from_angle(25f32.to_radians()) * 150.0], 1, 1);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let g = lane_arrows(&roads, &net, &[], &[], &[], &Palette::default());
        let all: Vec<Cut> = crossing_cuts(&roads, &[]).values().flatten().copied().collect();
        let m = g.get(Paint);
        assert!(m.positions.len() > 20, "arrows are drawn");
        for p in &m.positions {
            let q = Vec2::new(p[0], p[2]);
            assert!(!all.iter().any(|k| k.near(q) && k.u(q).abs() < k.half), "arrow on a zebra at {q:?}");
        }
        let n = roads.node_near(fork, 1.0).unwrap();
        let mo = mouths(&roads, &net, n);
        for p in &m.positions {
            let q = Vec2::new(p[0], p[2]) - fork;
            for a in &mo {
                let along = q.dot(a.dir);
                assert!(!(q.perp_dot(a.dir).abs() < a.hw && along > 0.0 && along < a.marks - 0.1), "arrow inside the fork at {q:?} (stop line at {})", a.marks);
            }
        }
    }

    /// A town street narrowing at a joint (an avenue carried on as a
    /// street) brings its kerb in over a taper: no kerb steps across at the
    /// joint, and the ground between the narrower carriageway and the
    /// tapering kerb is asphalt, not bare.
    #[test]
    fn a_narrowing_street_tapers_its_kerb() {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(0.0, 0.0)], 2, 2);
        roads.add_polyline(&[Vec2::new(0.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let g = draw(&roads, &net);
        let (wide, narrow) = (nd_sim::roads::WaySpec::street(2, 2).widths().carriageway, nd_sim::roads::WaySpec::street(1, 1).widths().carriageway);
        // The kerb face: none standing across the joint at its middle.
        let across = g.get(Concrete).positions.iter().filter(|p| (p[1] - KERB_H).abs() < 1e-3 && p[0] > -0.4 && p[0] < 0.4 && p[2].abs() > narrow + 0.3 && p[2].abs() < wide - 0.3).count();
        assert_eq!(across, 0, "the kerb steps across the joint");
        // Covered: asphalt or paving over the taper.
        let flat: Vec<[Vec2; 3]> = [Asphalt, Paving, Concrete]
            .iter()
            .flat_map(|&s| {
                let m = g.get(s);
                m.indices.chunks(3).map(|t| [t[0], t[1], t[2]].map(|i| Vec2::new(m.positions[i as usize][0], m.positions[i as usize][2]))).collect::<Vec<_>>()
            })
            .collect();
        let covered = |q: Vec2| {
            flat.iter().any(|t| {
                let s = |a: Vec2, b: Vec2| (b - a).perp_dot(q - a);
                let (d0, d1, d2) = (s(t[0], t[1]), s(t[1], t[2]), s(t[2], t[0]));
                (d0 >= -1e-4 && d1 >= -1e-4 && d2 >= -1e-4) || (d0 <= 1e-4 && d1 <= 1e-4 && d2 <= 1e-4)
            })
        };
        for x in [0.5f32, 2.0, 4.0, 6.0] {
            for side in [-1.0f32, 1.0] {
                let q = Vec2::new(x, side * (narrow + 0.2));
                assert!(covered(q), "bare ground beside the narrower carriageway at {q:?}");
            }
        }
    }

    /// Where track crosses a street the rails lie flush in the road: no
    /// ballast, sleeper or rail stands over the carriageway or the
    /// pavements; and a path crossing a street stops at its pavements.
    #[test]
    fn a_level_crossing_lies_flush() {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(0.0, -100.0), Vec2::new(0.0, 100.0)], 1, 1);
        roads.add_polyline_kind(&[Vec2::new(-100.0, -20.0), Vec2::new(100.0, 20.0)], 0, 0, RoadKind::Rail);
        roads.add_polyline_kind(&[Vec2::new(-80.0, 50.0), Vec2::new(80.0, 50.0)], 1, 1, RoadKind::Path);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let g = draw(&roads, &net);
        let (road, hw) = (nd_sim::roads::WaySpec::street(1, 1).widths().carriageway, nd_sim::roads::WaySpec::street(1, 1).widths().corridor);
        // [r34-trees] A street tree's limbs reach over the road above the
        // headroom it is pruned to: wood up there passes only inside a
        // crown (leaves within a few metres), not a timber arm on its own.
        // [r36-trees] (A crown is its leaf cards and core: `Leaves`.)
        let leaves: Vec<[f32; 3]> = g.get(Foliage).positions.iter().chain(g.get(crate::surface::Surface::Leaves).positions.iter()).copied().collect();
        let in_crown = |p: &[f32; 3]| leaves.iter().any(|q| (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2) < 3.5 * 3.5);
        for s in [Dirt, Wood, Metal] {
            for p in &g.get(s).positions {
                // Nothing over the carriageway but the flush panel and
                // rails; no ballast or sleepers on the pavements either
                // (trees and benches stand on them).
                if p[0].abs() < road - 0.05 && p[2].abs() < 6.0 && !(s == Wood && p[1] >= crate::trees::ROAD_HEADROOM - 0.05 && in_crown(p)) {
                    assert!(p[1] < MARK_Y + 0.02, "{s:?} at {p:?} stands over the carriageway");
                }
                if s == Dirt && p[0].abs() < hw - 0.05 && p[2].abs() < 6.0 {
                    panic!("ballast at {p:?} on the pavement");
                }
            }
        }
        assert!(g.get(Dirt).positions.iter().any(|p| p[0] > hw + 1.0), "the track runs on beyond");
        assert!(!g.get(Paving).positions.iter().any(|p| p[0].abs() < LANE_WIDTH + SHOULDER - 0.05 && (p[2] - 50.0).abs() < 1.5), "path paving over the carriageway");
    }

    /// [interchange] Two diamonds: the Interchange tool's, and Harvey's own
    /// short one drawn by hand (ramps first, then the street through their
    /// ends and under the highway).
    fn diamonds() -> Vec<(&'static str, nd_sim::World)> {
        use nd_sim::{World, WorldConfig};
        let flat = || World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams::flat(), ..WorldConfig::default() });
        let mut tool = flat();
        tool.add_road(&[Vec2::new(-1500.0, 9.0), Vec2::new(1500.0, 9.0)], 3, 0);
        tool.add_road(&[Vec2::new(1500.0, -9.0), Vec2::new(-1500.0, -9.0)], 3, 0);
        tool.add_diamond(Vec2::new(0.0, -220.0), Vec2::new(0.0, 220.0), (2, 2)).expect("a diamond fits");
        tool.try_implement().expect("built");
        let mut hand = flat();
        hand.add_road(&[Vec2::new(-1500.0, 429.0), Vec2::new(1500.0, 429.0)], 3, 0);
        hand.add_road(&[Vec2::new(1500.0, 411.0), Vec2::new(-1500.0, 411.0)], 3, 0);
        hand.add_road(&[Vec2::new(682.92, 411.0), Vec2::new(632.09, 371.7)], 1, 0);
        hand.add_road(&[Vec2::new(633.51, 371.73), Vec2::new(578.58, 411.0)], 1, 0);
        hand.add_road(&[Vec2::new(566.81, 429.0), Vec2::new(608.12, 472.8)], 1, 0);
        hand.add_road(&[Vec2::new(606.72, 471.3), Vec2::new(668.46, 429.0)], 1, 0);
        hand.add_road(&[Vec2::new(608.12, 472.8), Vec2::new(632.09, 371.7), Vec2::new(635.78, 269.71)], 2, 2);
        vec![("tool", tool), ("hand", hand)]
    }

    /// [interchange] Where ramps meet the cross street and the highway the
    /// drawing is clean: no lane lines inside the terminal junctions, no
    /// paint out on the grass (a gore's hatching used to run on 40 m
    /// straight past a short ramp's bend), and no two asphalt surfaces at
    /// one height over the same spot at a terminal or a join.
    #[test]
    fn ramp_terminals_and_joins_draw_clean() {
        for (name, w) in diamonds() {
            let (roads, net) = (&w.roads, &w.traffic.net);
            let g = draw(roads, net);
            let terminals: Vec<NodeId> = (0..roads.nodes.len() as u32).map(NodeId).filter(|&n| {
                let segs: Vec<_> = roads.node(n).segments.iter().filter(|&&s| roads.segment(s).alive).map(|&s| roads.segment(s)).collect();
                segs.iter().any(|s| s.ramp) && segs.iter().any(|s| s.lanes_fwd > 0 && s.lanes_bwd > 0)
            }).collect();
            assert_eq!(terminals.len(), 2, "{name}: two terminals");
            let joins: Vec<NodeId> = (0..roads.nodes.len() as u32).map(NodeId).filter(|&n| gore_ramp(roads, n).is_some()).collect();
            assert_eq!(joins.len(), 4, "{name}: four joins");
            let paint = g.get(Paint);
            for &n in &terminals {
                assert!(pad_node(roads, n), "{name}: the terminal is a junction with a pad");
                let r = net.node_radius[n.0 as usize] - 0.3;
                let at = roads.node(n).pos;
                let inside = paint.positions.iter().filter(|p| (p[1] - MARK_Y).abs() < 1e-4 && Vec2::new(p[0], p[2]).distance(at) < r).count();
                assert_eq!(inside, 0, "{name}: lane lines inside the terminal at {at:?}");
            }
            // Paint near the ways only (the gore between two edge lines is
            // at most a few metres off either carriageway).
            for p in &paint.positions {
                let q = Vec2::new(p[0], p[2]);
                let off = outside_carriageways(roads, q);
                assert!(off < 6.0, "{name}: paint {off:.1} m out on the grass at {q:?}");
            }
            // No coplanar asphalt round the terminals and the joins (the
            // tool's diamond: Harvey's own leaves its on-ramp 20 degrees off
            // the street at the north terminal, and a piece of the ramp's
            // curve is shorter than the fork needs to part; see the QA notes).
            if name != "tool" {
                continue;
            }
            let m = g.get(Asphalt);
            let tris: Vec<([Vec2; 3], f32)> = m.indices.chunks(3).filter_map(|t| {
                let p = [t[0], t[1], t[2]].map(|i| m.positions[i as usize]);
                let flat = (p[0][1] - p[1][1]).abs() < 1e-4 && (p[1][1] - p[2][1]).abs() < 1e-4;
                flat.then(|| (p.map(|v| Vec2::new(v[0], v[2])), p[0][1]))
            }).collect();
            let inside = |t: &[Vec2; 3], q: Vec2| {
                let s = |a: Vec2, b: Vec2| (b - a).perp_dot(q - a);
                let (d0, d1, d2) = (s(t[0], t[1]), s(t[1], t[2]), s(t[2], t[0]));
                (d0 > 1e-3 && d1 > 1e-3 && d2 > 1e-3) || (d0 < -1e-3 && d1 < -1e-3 && d2 < -1e-3)
            };
            for &n in terminals.iter().chain(&joins) {
                let at = roads.node(n).pos;
                for gx in -30..=30 {
                    for gy in -30..=30 {
                        let q = at + Vec2::new(gx as f32, gy as f32) * 0.8 + Vec2::splat(0.013);
                        let ys: Vec<f32> = tris.iter().filter(|(t, _)| inside(t, q)).map(|(_, y)| *y).collect();
                        for (i, a) in ys.iter().enumerate() {
                            assert!(!ys[i + 1..].iter().any(|b| (a - b).abs() < 5e-4), "{name}: two asphalt surfaces at {a} over {q:?} near {at:?}");
                        }
                    }
                }
            }
        }
    }
}
