//! What raised streets and tracks stand on: the slab under their lanes,
//! sidewalks, junctions and exits, and the parapet and rail along its open
//! edges (the columns under it are `terrain::viaducts`').
//!
//! [r45-raised] Every piece is cut from the piece of street it carries and lies
//! a little under that. The decks used to be laid by themselves, each arm of a
//! junction to the middle of it: its slab and its parapets ran on, at its own
//! grade, across the lanes of the other arms, and at a highway's exit the
//! ramp's began in the middle of the highway.

use super::draw::*;
use super::*;
use crate::mesh::MeshData;
use crate::terrain::{deck_colors, parapet, unbroken, STREET, VIADUCT_DECK};

/// How far the slab lies under the height the street over it is drawn at.
const DROP: f32 = 0.18;
/// How far in from the slab's edge the parapet stands.
const PARAPET_IN: f32 = 0.2;
/// A way this much higher or lower passes over an edge, or under it.
const PASSES: f32 = 2.0;
/// How much of another way's deck its edge leaves free for the parapet of a way
/// that parts from it.
const PARAPET_ROOM: f32 = 0.25;
/// How far apart the edges of two decks are where the parapets of both begin.
pub(super) const PARTED: f32 = -PARAPET_IN - PARAPET_ROOM;

type Colors = [[f32; 3]; 2];

pub(super) fn raised(roads: &RoadNetwork, s: SegmentId) -> bool {
    let s = roads.segment(s);
    s.alive && s.viaduct && !s.tunnel && s.kind != RoadKind::Path
}

/// The decks under one square's streets (`draw::street_cells`).
pub(super) fn draw_decks(cx: &StreetCtx, it: &CellItems, g: &mut Geometry) {
    if !cx.inp.layer.keeps(false) {
        return;
    }
    let c = deck_colors(cx.pal);
    it.runs.iter().for_each(|&ri| run_deck(cx, g, ri, c));
    it.nodes.iter().for_each(|&n| node_deck(cx, g, NodeId(n), c));
    it.corners.iter().for_each(|&n| corner_decks(cx, g, NodeId(n), c));
}

fn v3(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

/// An upright face of the slab from `p` to `q`, looking `out`: up to the
/// street's own height, so nothing shows between the two.
fn face(m: &mut MeshData, p: Vec2, q: Vec2, out: Vec2, c: [f32; 4]) {
    let foot = -DROP - VIADUCT_DECK.thick;
    m.quad_facing([v3(p, foot), v3(q, foot), v3(q, 0.0), v3(p, 0.0)], v3(out, 0.0), c);
}

/// The slab under the strip of street between the lines `l` and `r`, both ends
/// and the `sides` asked for closed.
fn slab(g: &mut Geometry, [l, r]: [&[Vec2]; 2], sides: [bool; 2], c: [f32; 3]) {
    let (m, c, n) = (g.part(Concrete), rgba(c), l.len().min(r.len()));
    if n < 2 {
        return;
    }
    for i in 0..n - 1 {
        plate(m, &[l[i], l[i + 1], r[i + 1], r[i]], c);
        for (e, o, closed) in [(l, r, sides[0]), (r, l, sides[1])] {
            // (On the inside of a bend points can share one place.)
            if closed && e[i].distance(e[i + 1]) > 0.01 {
                let d = (e[i + 1] - e[i]).perp();
                face(m, e[i], e[i + 1], if d.dot(e[i] - o[i]) < 0.0 { -d } else { d }, c);
            }
        }
    }
    for (i, next) in [(0, 1), (n - 1, n - 2)] {
        face(m, l[i], r[i], (l[i] + r[i]) - (l[next] + r[next]), c);
    }
}

/// The slab under a polygon of street, split as the street's own is
/// (`ground_polygon`: once on its heights, another split of it would cross it).
fn plate(m: &mut MeshData, poly: &[Vec2], c: [f32; 4]) {
    m.ground_polygon(poly, -DROP, c);
    let (v, t) = (m.positions.len(), m.indices.len());
    m.ground_polygon(poly, -DROP - VIADUCT_DECK.thick, c);
    m.indices[t..].chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
    m.normals[v..].fill([0.0, -1.0, 0.0]);
}

/// The parapet along `line` (`z`: how high the street is there), and the rail
/// over it: not across a footpath's deck that comes in there, nor through a
/// footbridge or its stairs on the sidewalk (`terrain::Floors`).
fn rail(cx: &StreetCtx, g: &mut Geometry, line: &[Vec2], z: impl Fn(Vec2) -> f32, [concrete, steel]: Colors) {
    let up = |p: Vec3| p + Vec3::Y * z(Vec2::new(p.x, p.z));
    let stands = |a: Vec3, b: Vec3| cx.inp.floors.map_or_else(|| unbroken(a, b), |f| f.stands(STREET, up(a), up(b)));
    for w in line.windows(2).filter(|w| w[0].distance(w[1]) > 0.02) {
        parapet(g, v3(w[0], -DROP), v3(w[1], -DROP), &VIADUCT_DECK, &stands, concrete, steel);
    }
}

/// Where, from `span.0` to `span.1` along `line`, an edge `off` beside it (left
/// of the way along it) is open: not on the deck, the lanes or the sidewalks of
/// another way that lies about as high there (`z`, the edge's height), or of one
/// of those `joined` to it at a highway's exit, however far that has sunk by
/// there: the lane between the two goes down with it. `own` ways never close it.
fn open_spans(cx: &StreetCtx, line: &[Vec2], off: f32, span: (f32, f32), z: impl Fn(Vec2) -> f32, own: impl Fn(SegmentId) -> bool, joined: &[SegmentId]) -> Vec<(f32, f32)> {
    const STEP: f32 = 0.5;
    // As many steps as look at the same ways.
    const BLOCK: usize = 32;
    let (roads, along) = (cx.roads, Polyline::new(line));
    let at = |s: f32| {
        let (p, d) = along.at(s);
        p + d.perp() * off
    };
    let closed = |s: f32, near: &[(SegmentId, f32)]| {
        let q = at(s);
        near.iter().any(|&(o, reach)| {
            let (a, b) = roads.segment_points(o);
            let (t, on) = nd_sim::roads::project_on_segment(q, a, b);
            on.distance(q) < reach && (joined.contains(&o) || (nd_sim::landscape::way_height(roads, cx.heights, cx.inp.inner, o, t) - z(q)).abs() < PASSES)
        })
    };
    let steps = ((span.1 - span.0) / STEP).ceil().max(0.0) as usize;
    if steps == 0 {
        return Vec::new();
    }
    let s_of = |k: usize| span.0 + (span.1 - span.0) * k as f32 / steps as f32;
    let mut out: Vec<(f32, f32)> = Vec::new();
    let (mut from, mut near) = (None, Vec::new());
    for k in 0..=steps {
        let s = s_of(k);
        if k % BLOCK == 0 {
            let reach = Vec2::splat(BLOCK as f32 * STEP + 20.0);
            let ways = roads.segments_in_box(at(s) - reach, at(s) + reach).filter(|&o| !own(o));
            near = ways.map(|o| (o, roads.segment(o))).filter(|(_, w)| !w.tunnel && w.kind != RoadKind::Path).map(|(o, w)| (o, w.widths().deck - PARAPET_ROOM)).collect();
        }
        let shut = closed(s, &near);
        if shut == from.is_none() {
            continue;
        }
        // Where between the last step and this one it opens or closes.
        let mut edge = s;
        if k > 0 {
            let (mut lo, mut hi) = (s_of(k - 1), s);
            for _ in 0..6 {
                let mid = (lo + hi) * 0.5;
                *(if closed(mid, &near) == shut { &mut hi } else { &mut lo }) = mid;
            }
            edge = hi;
        }
        match from.take() {
            Some(a) => out.push((a, edge)),
            None => from = Some(edge),
        }
    }
    out.extend(from.map(|a| (a, span.1)));
    out.retain(|(a, b)| b - a > 0.05);
    out
}

/// A stretch of a run on its deck, by distance along the run, and at which ends
/// the street goes on past it along the ground (not where a bridge over water
/// begins, which ends square on its bank): there the deck ends on the miter of
/// the bend, as the street's own edges do.
struct Stretch {
    span: (f32, f32),
    on: [bool; 2],
}

/// The stretches of run `ri`, drawn along `pts`, that stand on a deck.
fn stretches(cx: &StreetCtx, ri: usize, pts: &[Vec2]) -> Vec<Stretch> {
    let (roads, run) = (cx.roads, &cx.runs[ri]);
    let pieces: Vec<Option<SegmentId>> = run.nodes.windows(2).map(|w| segment_between(roads, w[0], w[1])).collect();
    let up = |k: usize| pieces[k].is_some_and(|s| raised(roads, s));
    // How far along each of the run's nodes is.
    let (mut at, mut k, mut s) = (Vec::with_capacity(run.nodes.len()), 0, 0.0);
    for p in &run.points {
        while k + 1 < pts.len() && pts[k].distance(*p) > 0.005 {
            s += pts[k].distance(pts[k + 1]);
            k += 1;
        }
        at.push(s);
    }
    let ground = |k: usize| pieces[k].is_some_and(|s| !roads.segment(s).bridge);
    let mut out = Vec::new();
    let mut a = 0;
    while a < pieces.len() {
        let b = (a..pieces.len()).find(|&k| !up(k)).unwrap_or(pieces.len());
        if b > a {
            out.push(Stretch { span: (at[a], at[b]), on: [a > 0 && ground(a - 1), b < pieces.len() && ground(b)] });
        }
        a = b + 1;
    }
    out
}

/// The deck under a run: under its lanes from where they begin at either end
/// (`strip_ends`), under each sidewalk from where that does (`kerb_end`), and
/// where it has none a narrow edge for the parapet.
fn run_deck(cx: &StreetCtx, g: &mut Geometry, ri: usize, c: Colors) {
    let (roads, run) = (cx.roads, &cx.runs[ri]);
    if !run.nodes.windows(2).any(|w| segment_between(roads, w[0], w[1]).is_some_and(|s| raised(roads, s))) {
        return;
    }
    let (from, pts, seg) = (marks(g), cx.path(ri), roads.segment(run.first));
    let (total, hw, deck) = (path_length(&pts), seg.half_width(), seg.widths().deck);
    let bends = cx.climbs(ri).then_some(hw);
    let own: HashSet<NodeId> = run.nodes.iter().copied().collect();
    let in_run = |s: SegmentId| [roads.segment(s).a, roads.segment(s).b].iter().all(|n| own.contains(n));
    // The ways it parts from or joins at a highway's exits.
    let joined: Vec<SegmentId> = run.nodes.iter().filter(|n| cx.gores.contains_key(&n.0)).flat_map(|n| roads.node(*n).segments.iter().copied()).filter(|&s| roads.segment(s).alive && !in_run(s)).collect();
    let [s0, s1] = strip_ends(cx, ri, &pts, hw);
    let lanes = (s0, total - s1);
    for d in stretches(cx, ri, &pts) {
        let clip = |span: (f32, f32)| (span.0.max(d.span.0), span.1.min(d.span.1));
        // The edges of the strip `across` the run over `span`.
        let strip = |span: (f32, f32), across: (f32, f32)| -> Vec<[Vec<Vec2>; 2]> {
            let (a, b) = clip(span);
            if b - a < 0.05 {
                return Vec::new();
            }
            let past = [a < d.span.0 + 0.01 && d.on[0], b > d.span.1 - 0.01 && d.on[1]];
            let start = if past[0] { 0.0 } else { a };
            let line = part(&pts, start, if past[1] { total } else { b });
            let cuts = [(a < 0.01).then(|| cx.joint_cut(ri, true)).flatten(), (b > total - 0.01).then(|| cx.joint_cut(ri, false)).flatten()];
            let mut at = vec![start];
            line.windows(2).for_each(|w| at.push(at[at.len() - 1] + w[0].distance(w[1])));
            let first = at.iter().position(|s| *s > a - 0.01).unwrap_or(0);
            let last = at.iter().rposition(|s| *s < b + 0.01).unwrap_or(at.len() - 1);
            strip_edges(&line, across, cuts, bends).into_iter().map(|e| [e.l, e.r].map(|l| l[e.corners[first]..=e.corners[last]].to_vec())).collect()
        };
        let halves = strip(lanes, (-hw, hw));
        for (k, [l, r]) in halves.iter().enumerate() {
            slab(g, [l, r], [k == 0, k + 1 == halves.len()], c[0]);
        }
        for side in [-1.0f32, 1.0] {
            let across = |a: f32, b: f32| if side > 0.0 { (a, b) } else { (-b, -a) };
            let paved = deck - hw > 1.0;
            let span = if paved { (kerb_end(cx, ri, &pts, hw, side, true).0, total - kerb_end(cx, ri, &pts, hw, side, false).0) } else { lanes };
            let open = open_spans(cx, &pts, side * (deck - PARAPET_IN), clip(span), |p| cx.run_z(ri, p), in_run, &joined);
            for &e in if paved { std::slice::from_ref(&span) } else { &open } {
                strip(e, across(hw, deck)).iter().for_each(|[l, r]| slab(g, [l, r], [side < 0.0, side > 0.0], c[0]));
            }
            for &e in &open {
                strip(e, across(deck - PARAPET_IN, deck - PARAPET_IN)).iter().for_each(|[l, _]| rail(cx, g, l, |p| cx.run_z(ri, p), c));
            }
        }
    }
    lift_since(g, &from, |p| cx.run_z(ri, p));
}

/// The deck under what is drawn at a node: a junction's middle, a highway's
/// exit, or the end of a street that just stops.
fn node_deck(cx: &StreetCtx, g: &mut Geometry, n: NodeId, c: Colors) {
    let (roads, node) = (cx.roads, cx.roads.node(n));
    if !node.segments.iter().any(|&s| raised(roads, s)) {
        return;
    }
    if let Some(arms) = cx.pad_mouths.get(&n.0) {
        let Some(pad) = pad_shape(cx, n, node, arms) else { return };
        let from = marks(g);
        let (m, color) = (g.part(Concrete), rgba(c[0]));
        // (From the asphalt's height down.)
        let [top, foot, street] = [DROP, DROP + VIADUCT_DECK.thick, 0.0].map(|y| Vec3::Y * (y + ASPHALT_Y + 0.01));
        for f in pad.faces() {
            for (under, way) in [(top, Vec3::Y), (foot, -Vec3::Y)] {
                let [a, b, c] = f.map(|p| p - under);
                m.tri_facing(a, b, c, way, color);
            }
        }
        for (&a, &b) in pad.edge().iter().zip(pad.edge().iter().cycle().skip(1)) {
            // (Just behind the skirt of asphalt around it.)
            let out = ((a + b) * 0.5 - pad.middle).with_y(0.0).normalize_or_zero();
            let [a, b] = [a, b].map(|p| p - out * 0.02);
            m.quad_facing([a - foot, b - foot, b - street, a - street], out, color);
        }
        lift_since(g, &from, |_| cx.node_z(n));
        for (a, b) in arms.iter().zip(arms.iter().cycle().skip(1)) {
            bare_edge(cx, g, n, [a, b], c);
        }
    } else if let Some(&(ramp, clear)) = cx.gores.get(&n.0) {
        exit_deck(cx, g, n, ramp, clear, c);
    } else if cx.dead_end(n) {
        end_deck(cx, g, n, c);
    }
}

/// From one arm of a raised junction to the next where neither has a sidewalk
/// (a highway's ramps, which no curb runs around the corner between): the edge
/// of the deck and its parapet.
fn bare_edge(cx: &StreetCtx, g: &mut Geometry, n: NodeId, arms: [&Mouth; 2], c: Colors) {
    let (roads, here) = (cx.roads, cx.roads.node(n).pos);
    let deck = arms.map(|m| roads.segment(m.seg).widths().deck);
    if arms.iter().zip(deck).any(|(m, d)| !raised(roads, m.seg) || m.ring.is_some() || d - m.hw > 1.0) {
        return;
    }
    let [(pa, da), (pb, db)] = arms.map(|m| m.mouth(here));
    // The line `by` past the edge of the lanes, from mouth to mouth.
    let line = |by: f32| -> Vec<Vec2> {
        let (p, q) = (pa + da.perp() * (arms[0].hw + by), pb - db.perp() * (arms[1].hw + by));
        let den = da.perp_dot(db);
        if den.abs() < 0.05 {
            return if da.dot(db) < 0.0 { across_from(here, p, q) } else { Vec::new() };
        }
        // Where the two arms' edges meet, if that is nearer than the mouths.
        let (u, v) = ((q - p).perp_dot(db) / den, (q - p).perp_dot(da) / den);
        if u.min(v) < -40.0 {
            return Vec::new();
        }
        [(u < -0.05).then_some(p), Some(p + da * u), (v < -0.05).then_some(q)].into_iter().flatten().collect()
    };
    let edge = deck[0] - arms[0].hw;
    let (inner, outer) = (line(0.0), line(edge));
    let from = marks(g);
    let poly: Vec<Vec2> = inner.iter().chain(outer.iter().rev()).copied().collect();
    if outer.len() >= 2 && simple_polygon(&poly) {
        let m = g.part(Concrete);
        plate(m, &poly, rgba(c[0]));
        outer.windows(2).for_each(|w| face(m, w[0], w[1], (w[0] + w[1]) * 0.5 - here, rgba(c[0])));
        let runs = arms.map(|m| cx.arm_run.get(&(n.0, m.seg.0)).copied());
        let z = |p: Vec2| if let [Some(a), Some(b)] = runs { cx.between_arms(n, [a, b], p) } else { 0.0 };
        rail(cx, g, &line(edge - PARAPET_IN), z, c);
        lift_since(g, &from, z);
    }
}

/// Where a ramp leaves a raised highway (or joins it): the slab under its
/// widening lane and under the hatched gore, and the ramp's outer edge from
/// where it has left the highway's deck. Its own deck begins with its lanes
/// (`clear` along it), and the highway's parapet leaves the opening
/// (`open_spans`).
fn exit_deck(cx: &StreetCtx, g: &mut Geometry, n: NodeId, ramp: SegmentId, clear: f32, c: Colors) {
    let Some(gl) = gore_lines(cx.roads, n, ramp) else { return };
    let (from, z) = (marks(g), gore_z(cx, n, &gl, ramp));
    for [l, r] in gore_areas(&gl) {
        slab(g, [&l, &r], [true, true], c[0]);
    }
    if raised(cx.roads, ramp) {
        let deck = cx.roads.segment(ramp).widths().deck;
        let left = gl.dr.perp().dot(gl.nr).signum();
        let line = [gl.at, gl.at + gl.dr * clear];
        for (a, b) in open_spans(cx, &line, -left * (deck - PARAPET_IN), (0.0, clear), &z, |s| s == ramp, &cx.roads.node(n).segments) {
            let steps = ((b - a) / 2.0).ceil().max(1.0) as usize;
            let [lane, edge, wall] = [gl.hw_r, deck, deck - PARAPET_IN].map(|o| (0..=steps).map(|k| gl.at + gl.dr * (a + (b - a) * k as f32 / steps as f32) - gl.nr * o).collect::<Vec<_>>());
            slab(g, [&lane, &edge], [false, true], c[0]);
            rail(cx, g, &wall, &z, c);
        }
    }
    lift_since(g, &from, z);
}

/// The end of a raised street that just stops: under the sidewalk across it
/// (`cul_de_sac`), with a parapet around.
fn end_deck(cx: &StreetCtx, g: &mut Geometry, n: NodeId, c: Colors) {
    let (roads, here) = (cx.roads, cx.roads.node(n).pos);
    let Some(sid) = roads.node(n).segments.iter().copied().find(|&s| raised(roads, s)) else { return };
    let (seg, Some(&ri)) = (roads.segment(sid), cx.arm_run.get(&(n.0, sid.0))) else { return };
    let deck = seg.widths().deck;
    if deck - seg.half_width() < 1.0 {
        return;
    }
    let from = marks(g);
    let out = (here - roads.node(if seg.a == n { seg.b } else { seg.a }).pos).normalize_or_zero();
    let corners = |w: f32, l: f32| [(-w, 0.0), (-w, l), (w, l), (w, 0.0)].map(|(x, y)| here + out.perp() * x + out * y);
    let [a, b, d, e] = corners(deck, SIDEWALK);
    slab(g, [&[a, b], &[e, d]], [true, true], c[0]);
    rail(cx, g, &corners(deck - PARAPET_IN, SIDEWALK - PARAPET_IN), |p| cx.run_z(ri, p), c);
    lift_since(g, &from, |p| cx.run_z(ri, p));
}

/// Under the corners of a junction or a joint, from the asphalt within the curb
/// to the back of the sidewalk, with a parapet from the one arm's to the
/// other's where both are raised.
fn corner_decks(cx: &StreetCtx, g: &mut Geometry, n: NodeId, c: Colors) {
    let roads = cx.roads;
    for corner in cx.corners.by_node.get(&n.0).into_iter().flatten() {
        let up = corner.arms.map(|a| raised(roads, a.2));
        if up == [false, false] {
            continue;
        }
        let (from, color) = (marks(g), rgba(c[0]));
        // The pieces of the curb's ribbon (`kerb_ribbon`): between two slopes
        // each bends its own way.
        let cuts = cx.corner_cuts(corner);
        let (curb, out) = cut_points(&corner.kerb, Some(&corner.normals), &cuts);
        let ways = corner.ways();
        let back: Vec<Vec2> = curb.iter().zip(&out).map(|(p, n)| ways.reach(*p, *n, CORNER_RIBBON)).collect();
        for i in 0..curb.len() - 1 {
            let whole = [i, i + 1].iter().all(|&k| cuts.iter().all(|c| c.drop(curb[k]) == 0.0));
            let across: &[f32] = if whole { &[0.0, KERB_W, CORNER_RIBBON] } else { &RIBBON };
            for w in across.windows(2) {
                let [a, b] = [i, i + 1].map(|k| [w[0], w[1]].map(|off| ways.reach(curb[k], out[k], off)));
                let mut piece = vec![a[0], b[0], b[1], a[1]];
                piece.dedup_by(|a, b| a.distance(*b) < 1e-3);
                if piece[0].distance(piece[piece.len() - 1]) < 1e-3 {
                    piece.pop();
                }
                if piece.len() > 2 && nd_sim::geom::polygon_area(&piece).abs() > 1e-4 {
                    plate(g.part(Concrete), &piece, color);
                }
            }
        }
        let m = g.part(Concrete);
        for (i, next) in [(0, 1), (curb.len() - 1, curb.len() - 2)] {
            face(m, curb[i], back[i], (curb[i] + back[i]) - (curb[next] + back[next]), color);
        }
        if corner.rim.is_empty() {
            for (p, n) in back.windows(2).zip(&out).filter(|(p, _)| p[0].distance(p[1]) > 0.02) {
                face(m, p[0], p[1], *n, color);
            }
        }
        corner.fill_parts().iter().chain([&corner.apron]).filter(|p| p.len() >= 3).for_each(|p| plate(m, p, color));
        // Its open side: along the back of the corner, from its second arm to
        // its first, the middle of the junction on the right.
        let open: Vec<Vec2> = back.last().into_iter().chain(&corner.rim).chain(back.first()).copied().collect();
        for w in open.windows(2).filter(|_| !corner.rim.is_empty()) {
            face(m, w[0], w[1], (w[1] - w[0]).perp(), color);
        }
        if up == [true, true] && corner.rim.len() >= 2 {
            let mut line = offset_path(&corner.rim, -PARAPET_IN);
            // To the edge of an arm with no sidewalk.
            let ends = [(0, corner.kerb[0], corner.normals[0]), (1, corner.kerb[corner.kerb.len() - 1], corner.normals[corner.normals.len() - 1])];
            for (k, curb, out) in ends {
                let seg = roads.segment(corner.arms[k].2);
                let edge = seg.widths().deck - seg.half_width();
                if edge < 1.0 {
                    let at = curb + out * (edge - PARAPET_IN);
                    if k == 0 { line.push(at) } else { line.insert(0, at) }
                }
            }
            for (a, b) in open_spans(cx, &line, 0.0, (0.0, path_length(&line)), cx.corner_z(n, corner), |_| false, &[]) {
                rail(cx, g, &part(&line, a, b), cx.corner_z(n, corner), c);
            }
        }
        lift_since(g, &from, cx.corner_z(n, corner));
    }
}
