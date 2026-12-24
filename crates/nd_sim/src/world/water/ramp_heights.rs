//! [r45-raised] The heights of the ways that leave a highway.
//!
//! A slip road is laid from the middle of the highway, and its first 40 m or
//! so lie over the carriageway: its lane widens out of the highway's own. Its
//! height used to run straight from the highway's middle to its next point,
//! wherever the land or the deck it climbs to put that, so a car taking the
//! exit rose out of the lanes, or sank into them, by up to 5 m. A way keeps
//! the surface of the highway until it is clear of it, and climbs or falls
//! from there. The same at its far end, where it comes down beside a street it
//! joins at a sharp angle.

use super::*;
use crate::geom::project_on_segment;
use crate::roads::{Crossing, RoadNetwork, SHOULDER, VIADUCT_LEVEL};
use std::collections::{BTreeMap, BTreeSet};

/// Heights within pieces, `(t, z)` in rising `t` (`World::road_inner`).
type Inner = BTreeMap<SegmentId, Vec<(f32, f32)>>;

/// Steepest a ramp gets to make up for the stretch it lies level with the
/// highway. With less room than that it leaves the highway's surface sooner.
const STEEPEST: f32 = 0.16;
/// The same for the street it joins.
const STEEPEST_JOINING: f32 = 0.10;
/// A ramp on the land runs evenly: up to this much of a hump is cut, and of a
/// hollow filled (under `VIADUCT_LEVEL`, past which it would stand on piers).
const EVENED: f32 = 2.0;
/// Between the heights along it.
const STATION: f32 = 4.0;
/// Its grade changes over this much to either side of a bend.
const ROUNDED: f32 = 6.0;
/// It is clear of a way with this much between their edge lines.
const CLEAR: f32 = SHOULDER + 0.05;
/// Kept over (or under) a way it crosses, besides the clearance: what the
/// rounding of a crest takes away.
const CREST: f32 = 0.25;
/// A street it joins at less than this angle lies beside it for a while.
const SHARP: f32 = 60.0;
/// A way with its verges, roughly.
const CORRIDOR: f32 = 10.0;

/// A piece of the way, from the end it comes in by to the one it goes on from.
struct Piece {
    sid: SegmentId,
    from: NodeId,
    to: NodeId,
    len: f32,
}

/// The heights of every way that leaves a highway, put into `z`; returned are
/// those between its nodes. `least` is how low a node may lie (a bridge's end),
/// `crossings` come with the height each is to clear.
pub(super) fn off_highways(land: &crate::landscape::Landscape, roads: &RoadNetwork, z: &mut [f32], least: &[f32], floor: f32, crossings: &[(&Crossing, f32)]) -> Inner {
    let mut inner = Inner::new();
    let mut laid: BTreeSet<SegmentId> = BTreeSet::new();
    for n in (0..roads.nodes.len() as u32).map(NodeId) {
        for first in roads.off_highway(n) {
            // (One from highway to highway is met at both of its ends.)
            if laid.contains(&first) {
                continue;
            }
            let way = way_from(roads, n, first, f32::INFINITY);
            laid.extend(way.iter().map(|p| p.sid));
            lay(land, roads, z, least, floor, crossings, &way, &mut inner);
        }
    }
    inner
}

/// The way from `n` by `first`, through every node where just two streets
/// meet: to a junction, a highway or a railway, or for `reach` meters.
fn way_from(roads: &RoadNetwork, n: NodeId, first: SegmentId, reach: f32) -> Vec<Piece> {
    let (mut from, mut sid, mut length) = (n, first, 0.0);
    let mut out: Vec<Piece> = Vec::new();
    loop {
        let s = roads.segment(sid);
        let to = if s.a == from { s.b } else { s.a };
        let len = roads.node(from).pos.distance(roads.node(to).pos);
        length += len;
        out.push(Piece { sid, from, to, len });
        // (A highway runs on past its other exits.)
        let mut on = roads.streets_at(to).filter(|&o| o != sid && (!s.is_highway() || roads.segment(o).is_highway()));
        let (Some(next), None) = (on.next(), on.next()) else { break };
        let rail = roads.node(to).segments.iter().any(|&o| roads.segment(o).alive && roads.segment(o).is_rail());
        if rail || length >= reach || roads.segment(next).is_highway() != s.is_highway() || out.iter().any(|p| p.sid == next) {
            break;
        }
        (from, sid) = (to, next);
    }
    out
}

/// From a way's middle to its edge line.
fn edge(roads: &RoadNetwork, sid: SegmentId) -> f32 {
    roads.segment(sid).half_width() - SHOULDER * 0.5
}

/// What a way lies beside at one of its ends: the highway, or a street.
struct Host {
    /// Each piece's ends, their heights and those between, and its edge line.
    pieces: Vec<(Vec2, Vec2, f32, f32, Vec<(f32, f32)>, f32)>,
}

impl Host {
    /// How far `p` is outside its edge line, and its height there.
    fn beside(&self, p: Vec2) -> (f32, f32) {
        self.pieces
            .iter()
            .map(|(a, b, za, zb, between, edge)| {
                let (t, q) = project_on_segment(p, *a, *b);
                (q.distance(p) - edge, crate::landscape::height_between(*za, between, *zb, t))
            })
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .unwrap_or((f32::INFINITY, 0.0))
    }
}

/// The heights of one way, from the highway it leaves to its end.
#[allow(clippy::too_many_arguments)]
fn lay(land: &crate::landscape::Landscape, roads: &RoadNetwork, z: &mut [f32], least: &[f32], floor: f32, crossings: &[(&Crossing, f32)], way: &[Piece], inner: &mut Inner) {
    let (Some(first), Some(last)) = (way.first(), way.last()) else { return };
    let at_node = |n: NodeId| z.get(n.0 as usize).copied().unwrap_or(0.0);
    let between = |sid: SegmentId| {
        let of_land = || if follows_land(roads, sid, |s| crossings.iter().any(|(c, _)| c.upper.0 == s || c.lower.0 == s)) { land_heights(land, roads, z, floor, sid) } else { Vec::new() };
        inner.get(&sid).cloned().unwrap_or_else(of_land)
    };
    // Where each piece starts, measured along the way, and where it ends.
    let mut starts = vec![0.0f32];
    for p in way {
        starts.push(starts[starts.len() - 1] + p.len);
    }
    let len = starts[way.len()];
    if len < 2.0 * STATION {
        return;
    }
    let piece_at = |s: f32| (0..way.len()).rfind(|&i| starts[i] <= s).unwrap_or(0);
    let point = |s: f32| {
        let i = piece_at(s);
        roads.node(way[i].from).pos.lerp(roads.node(way[i].to).pos, ((s - starts[i]) / way[i].len.max(0.01)).clamp(0.0, 1.0))
    };
    let own: Vec<Vec<(f32, f32)>> = way.iter().map(|p| between(p.sid)).collect();
    // Its height as the land, the levels it was drawn at and the grades of
    // the whole network have it.
    let as_drawn = |i: usize, u: f32| {
        let s = roads.segment(way[i].sid);
        crate::landscape::height_between(at_node(s.a), &own[i], at_node(s.b), if s.a == way[i].from { u } else { 1.0 - u })
    };

    // What it lies beside at either end, and for how far.
    let beside = |arms: Vec<(NodeId, SegmentId)>, reach: f32| Host {
        pieces: arms
            .into_iter()
            .flat_map(|(n, arm)| way_from(roads, n, arm, reach))
            .map(|p| {
                let ((a, b), s) = (roads.segment_points(p.sid), roads.segment(p.sid));
                (a, b, at_node(s.a), at_node(s.b), between(p.sid), edge(roads, p.sid))
            })
            .collect(),
    };
    let host = |n: NodeId, me: &Piece| {
        let arms: Vec<(NodeId, SegmentId)> = if roads.off_highway(n).any(|s| s == me.sid) {
            roads.streets_at(n).filter(|&s| roads.segment(s).is_highway()).map(|s| (n, s)).collect()
        } else {
            let out = roads.away_dir(me.sid, n);
            let off = |s: &SegmentId| roads.away_dir(*s, n).dot(out);
            let sharpest = roads.streets_at(n).filter(|&s| s != me.sid).max_by(|a, b| off(a).total_cmp(&off(b)));
            sharpest.filter(|s| roads.street_degree(n) >= 3 && off(s) > SHARP.to_radians().cos()).map(|s| (n, s)).into_iter().collect()
        };
        beside(arms, len + 50.0)
    };
    let hosts = [host(first.from, first), host(last.to, last)];
    let from_end = |k: usize, d: f32| if k == 0 { d } else { len - d };
    let clear = |k: usize, me: &Piece| {
        let far = edge(roads, me.sid) + CLEAR;
        let steps = (len / 0.5) as usize;
        (0..steps).map(|i| i as f32 * 0.5).find(|&d| hosts[k].beside(point(from_end(k, d))).0 >= far).unwrap_or(len)
    };
    let lies = [clear(0, first), clear(1, last)].map(|d| if d > 0.0 { d + ROUNDED } else { 0.0 });

    // Where it crosses other ways: how high it must stay there, or how low
    // (`limits`: where, low, high); and the pieces that run straight from node
    // to node: bridges and tunnels, whose ends stay where they are, and those
    // over or under an at-grade way (its cut is worked out on the straight
    // line, `find_underpasses`).
    let node_z = |k: usize| at_node(if k == 0 { first.from } else { way[k - 1].to });
    let decked = |sid: SegmentId| {
        let s = roads.segment(sid);
        s.tunnel || s.bridge && !s.viaduct || roads.node(s.a).level.max(roads.node(s.b).level) >= VIADUCT_LEVEL
    };
    let mut straight: Vec<bool> = way.iter().map(|p| roads.segment(p.sid)).map(|s| s.tunnel || s.bridge && !s.viaduct).collect();
    let mut held: Vec<bool> = vec![false; way.len() + 1];
    for (i, _) in straight.iter().enumerate().filter(|(_, s)| **s) {
        (held[i], held[i + 1]) = (true, true);
    }
    let mut limits: Vec<(f32, f32, f32)> = Vec::new();
    for (c, clearance) in crossings {
        for ((sid, t), (other, u)) in [(c.upper, c.lower), (c.lower, c.upper)] {
            let Some(i) = way.iter().position(|p| p.sid == sid) else { continue };
            let along = if roads.segment(sid).a == way[i].from { t } else { 1.0 - t };
            let o = roads.segment(other);
            let theirs = at_node(o.a) + (at_node(o.b) - at_node(o.a)) * u;
            // At a node of its own, or somewhere along the piece.
            let node = if along * way[i].len < 1.0 { Some(i) } else if (1.0 - along) * way[i].len < 1.0 { Some(i + 1) } else { None };
            let cut = !decked(sid) && !decked(other);
            if node.is_none() && cut {
                (straight[i], held[i], held[i + 1]) = (true, true, true);
                continue;
            }
            let off = node.map_or_else(|| as_drawn(i, along), node_z) - theirs;
            let keep = off.abs().min(clearance + CREST);
            let s = node.map_or(starts[i] + along * way[i].len, |k| starts[k]);
            limits.push(if off >= 0.0 { (s, theirs + keep, f32::INFINITY) } else { (s, f32::NEG_INFINITY, theirs - keep) });
            if let Some(k) = node.filter(|_| cut) {
                for j in [k.checked_sub(1), Some(k)].into_iter().flatten().filter(|&j| j < way.len()) {
                    straight[j] = true;
                }
            }
        }
    }
    let floor_of = |k: usize| least.get(if k == 0 { first.from } else { way[k - 1].to }.0 as usize).copied().unwrap_or(f32::NEG_INFINITY);

    // It lies on its hosts as far as it is beside them, or less where the
    // rest would get too steep: `points` are where its height is given.
    let points = |lies: [f32; 2]| -> Vec<(f32, f32, f32)> {
        let mut out = vec![(0.0, node_z(0), node_z(0))];
        let on = |k: usize| hosts[k].beside(point(from_end(k, lies[k]))).1;
        if lies[0] > 0.0 {
            out.push((lies[0], on(0), on(0)));
        }
        let nodes = (1..way.len()).filter(|&k| held[k]).map(|k| (starts[k], node_z(k), node_z(k)));
        out.extend(nodes.chain(limits.iter().copied()).filter(|p| p.0 > lies[0] && p.0 < len - lies[1]));
        if lies[1] > 0.0 {
            out.push((len - lies[1], on(1), on(1)));
        }
        out.push((len, node_z(way.len()), node_z(way.len())));
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    };
    let steepness = |p: &[(f32, f32, f32)]| {
        let mut most = 0.0f32;
        for (i, a) in p.iter().enumerate() {
            for b in p[i + 1..].iter().filter(|b| b.0 - a.0 > 0.1) {
                most = most.max((b.1 - a.2).max(a.1 - b.2) / (b.0 - a.0));
            }
        }
        most
    };
    // (Not into a piece that runs straight: on to its end if that is still
    // near, or else not past where it starts.)
    let whole = |k: usize, d: f32, on: bool| {
        let i = piece_at(from_end(k, d));
        if d <= 0.0 || !straight[i] {
            return d;
        }
        let ends = [starts[i], starts[i + 1]].map(|s| from_end(k, s));
        let far = ends[0].max(ends[1]);
        if on && far < d + 2.0 * CORRIDOR { far } else { ends[0].min(ends[1]) }
    };
    // As far as it lies beside the hosts `which`, or the largest share of that
    // with which the rest is no steeper than `most`.
    let fit = |lie: [f32; 2], which: [bool; 2], most: f32| {
        let most = most.max(steepness(&points(lie))) * 1.001;
        (1..=40)
            .rev()
            .flat_map(|share| [true, false].map(|on| [0, 1].map(|k| if which[k] { whole(k, lies[k] * share as f32 / 40.0, on) } else { lie[k] })))
            .find(|l| l[0] + l[1] < len - STATION && steepness(&points(*l)) <= most)
            .unwrap_or(lie)
    };
    let lie = if roads.off_highway(last.to).any(|s| s == last.sid) {
        fit([0.0; 2], [true, true], STEEPEST)
    } else {
        fit(fit([0.0; 2], [true, false], STEEPEST), [false, true], STEEPEST_JOINING)
    };
    let ramp = way.iter().all(|p| roads.segment(p.sid).ramp);
    let grade = steepness(&points(lie)).max(if ramp { STREET_GRADE } else { AVENUE_GRADE }) * 1.001;

    // The stations along it: `(s, piece, along the piece)`, the nodes first of
    // their piece.
    let mut stations: Vec<(f32, usize, f32)> = Vec::new();
    for (i, p) in way.iter().enumerate() {
        stations.push((starts[i], i, 0.0));
        if straight[i] || p.len < 1.0 {
            continue;
        }
        let m = (p.len / STATION).ceil() as usize;
        let mut us: Vec<f32> = (1..m).map(|k| k as f32 / m as f32).collect();
        for s in [lie[0], len - lie[1], lie[0] - ROUNDED, len - lie[1] + ROUNDED].into_iter().chain(limits.iter().map(|l| l.0)) {
            let u = (s - starts[i]) / p.len;
            if u * p.len > 0.5 && (1.0 - u) * p.len > 0.5 && us.iter().all(|v| (v - u).abs() * p.len > 0.3) {
                us.push(u);
            }
        }
        us.sort_by(f32::total_cmp);
        stations.extend(us.into_iter().map(|u| (starts[i] + u * p.len, i, u)));
    }
    stations.push((len, way.len() - 1, 1.0));
    let n = stations.len();
    let node_at = |j: usize| if j + 1 == n { Some(way.len()) } else { (stations[j].2 == 0.0).then_some(stations[j].1) };

    // How high and how low it may lie at each: given outright, within reach of
    // those given, and near where the land has it.
    let drawn: Vec<f32> = stations.iter().map(|&(_, i, u)| as_drawn(i, u)).collect();
    let given: Vec<Option<f32>> = (0..n)
        .map(|j| {
            let (s, k) = (stations[j].0, node_at(j));
            if s <= 0.0 || s >= len || k.is_some_and(|k| held[k] && s > lie[0] && s < len - lie[1]) {
                Some(drawn[j])
            } else if s <= lie[0] + 0.01 || s >= len - lie[1] - 0.01 {
                let h = hosts[(s > lie[0] + 0.01) as usize].beside(point(s)).1;
                Some(k.map_or(h, |k| h.max(floor_of(k))))
            } else {
                None
            }
        })
        .collect();
    let bound = |j: usize| limits.iter().filter(|l| (l.0 - stations[j].0).abs() < 0.6).fold((f32::NEG_INFINITY, f32::INFINITY), |b, l| (b.0.max(l.1), b.1.min(l.2)));
    let mut reach: Vec<(f32, f32)> = (0..n).map(|j| given[j].map_or(bound(j), |h| (h, h))).collect();
    // (A street goes back to its own heights as soon as it can, however steep
    // those are further on.)
    for k in [0, 1].into_iter().filter(|&k| !ramp && lie[k] > 0.0) {
        let h = hosts[k].beside(point(from_end(k, lie[k]))).1;
        for j in (0..n).filter(|&j| given[j].is_none()) {
            let d = (from_end(k, stations[j].0) - lie[k]).abs() * grade;
            reach[j] = (reach[j].0.max(h - d), reach[j].1.min(h + d));
        }
    }
    for back in [false, true].into_iter().filter(|_| ramp) {
        for i in 1..n {
            let (j, o) = if back { (n - 1 - i, n - i) } else { (i, i - 1) };
            if given[j].is_none() {
                let d = (stations[j].0 - stations[o].0).abs() * grade;
                reach[j] = (reach[j].0.max(reach[o].0 - d), reach[j].1.min(reach[o].1 + d));
            }
        }
    }
    let evened = |j: usize| {
        let raised = |i: usize| [way[i].from, way[i].to].iter().any(|&n| roads.node(n).level.abs() >= VIADUCT_LEVEL);
        let i = stations[j].1;
        if !ramp || raised(i) || stations[j].2 == 0.0 && i > 0 && raised(i - 1) { 0.0 } else { EVENED }
    };
    let band: Vec<(f32, f32)> = (0..n)
        .map(|j| {
            let ((lo, hi), e) = (reach[j], evened(j));
            if lo > hi { (0.5 * (lo + hi), 0.5 * (lo + hi)) } else { ((drawn[j] - e).clamp(lo, hi), (drawn[j] + e).clamp(lo, hi)) }
        })
        .collect();
    let s: Vec<f32> = stations.iter().map(|x| x.0).collect();
    let line = taut(&s, &band);

    // Its bends rounded, but not at a point given (nor where it lies on a
    // host already clear of the bend), nor a street's along the land.
    let still = |j: usize| {
        let on_host = s[j] <= lie[0] - ROUNDED + 0.01 || s[j] >= len - lie[1] + ROUNDED - 0.01;
        let as_it_was = || (0..n).filter(|&k| (s[k] - s[j]).abs() <= ROUNDED).all(|k| (line[k] - drawn[k]).abs() < 0.005);
        s[j] <= 0.0 || s[j] >= len || on_host || node_at(j).is_some_and(|k| held[k] && given[j].is_some()) || !ramp && as_it_was()
    };
    let stops: Vec<f32> = (0..n).filter(|&j| still(j)).map(|j| s[j]).collect();
    let heights: Vec<f32> = (0..n)
        .map(|j| {
            let w = stops.iter().map(|x| (x - s[j]).abs()).fold(ROUNDED, f32::min);
            let h = if w < 0.1 { line[j] } else { mean(&s, &line, s[j], w) };
            if (h - drawn[j]).abs() < 0.005 { drawn[j] } else { h }
        })
        .collect();

    for (i, p) in way.iter().enumerate() {
        let on: Vec<usize> = (0..n).filter(|&j| stations[j].1 == i || j == n - 1 || j > 0 && stations[j].2 == 0.0 && stations[j].1 == i + 1).filter(|&j| s[j] >= starts[i] && s[j] <= starts[i + 1]).collect();
        // A street keeps the heights the land gives it where nothing moved.
        if straight[i] || !ramp && on.iter().all(|&j| heights[j] == drawn[j]) {
            continue;
        }
        let mut kept: Vec<usize> = vec![on[0]];
        for w in 1..on.len().saturating_sub(1) {
            let (a, b) = (kept[kept.len() - 1], on[w + 1]);
            let chord = |j: usize| heights[a] + (heights[b] - heights[a]) * (s[j] - s[a]) / (s[b] - s[a]).max(0.01);
            if (a + 1..b).any(|j| (heights[j] - chord(j)).abs() > 0.01) {
                kept.push(on[w]);
            }
        }
        let forward = roads.segment(p.sid).a == p.from;
        let mut samples: Vec<(f32, f32)> = kept[1..].iter().map(|&j| (if forward { stations[j].2 } else { 1.0 - stations[j].2 }, heights[j])).collect();
        if !forward {
            samples.reverse();
        }
        inner.insert(p.sid, samples);
    }
    for j in 1..n - 1 {
        if stations[j].2 == 0.0 {
            z[way[stations[j].1].from.0 as usize] = heights[j];
        }
    }
}

/// The shortest line past every station `s` within its `band` (low, high): it
/// bends only where the band makes it, and is nowhere steeper than it must.
/// The first and the last are given (low = high).
pub(super) fn taut(s: &[f32], band: &[(f32, f32)]) -> Vec<f32> {
    let n = s.len();
    let mut out = vec![0.0; n];
    let (mut from, mut h) = (0, band[0].0);
    out[0] = h;
    while from + 1 < n {
        // The slopes that pass everything so far, and what bounds them.
        let (mut low, mut high) = ((f32::NEG_INFINITY, from), (f32::INFINITY, from));
        let mut next = None;
        for j in from + 1..n {
            let d = (s[j] - s[from]).max(1e-3);
            let (lo, hi) = ((band[j].0 - h) / d, (band[j].1 - h) / d);
            if lo > high.0 {
                next = Some((high.1, band[high.1].1));
                break;
            }
            if hi < low.0 {
                next = Some((low.1, band[low.1].0));
                break;
            }
            if lo >= low.0 {
                low = (lo, j);
            }
            if hi <= high.0 {
                high = (hi, j);
            }
        }
        let (to, at) = next.unwrap_or((n - 1, band[n - 1].0));
        for j in from + 1..=to {
            out[j] = h + (at - h) * (s[j] - s[from]) / (s[to] - s[from]).max(1e-3);
        }
        (from, h) = (to, at);
    }
    out
}

/// The mean of the line through `v` at the stations `s`, over `w` to either
/// side of `at`.
pub(super) fn mean(s: &[f32], v: &[f32], at: f32, w: f32) -> f32 {
    let mut sum = 0.0;
    for (x, y) in s.windows(2).zip(v.windows(2)) {
        let (a, b) = (x[0].max(at - w), x[1].min(at + w));
        if b > a {
            let h = |p: f32| y[0] + (y[1] - y[0]) * (p - x[0]) / (x[1] - x[0]).max(1e-3);
            sum += 0.5 * (h(a) + h(b)) * (b - a);
        }
    }
    sum / (2.0 * w)
}
