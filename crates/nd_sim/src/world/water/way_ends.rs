//! [r45-raised] The heights of a way where it leaves another.
//!
//! A way starts in the middle of the road it leaves, and so did its climb: it
//! ran straight from there to its next point, wherever the land or a deck puts
//! that. A slip road lies over the highway's lanes for its first 40 m or so,
//! and a car taking the exit rose out of them, or sank into them, by up to 5 m;
//! a footpath's stairs stood in the middle of the street; and where two streets
//! part at a sharp angle, one lay across the other's lanes like a step. The
//! lesser way keeps the surface of the greater until it is clear of it, and
//! climbs or falls from there.
//!
//! [r46-tables] And a junction is level as far as its corners and crosswalks
//! go, as on the hills of any real town: its streets climb between junctions.
//! They climbed from the very node, each at its own grade, so where two of them
//! share a corner their curbs met up to 2.8 m apart, and the asphalt between
//! stood as a step from the corner to the middle of the junction. So is a sharp
//! bend, as far as the two legs of the street lie on one another. A roundabout
//! is level all around ([`level_rings`]).

use super::*;
use crate::geom::project_on_segment;
use crate::roads::{Crossing, RoadNetwork, SHOULDER, VIADUCT_LEVEL};
use std::collections::{BTreeMap, BTreeSet};

/// Heights within pieces, `(t, z)` in rising `t` (`World::road_inner`).
pub(in crate::world) type Inner = BTreeMap<SegmentId, Vec<(f32, f32)>>;

/// What the ways are laid in.
pub(super) struct Town<'a> {
    pub(super) land: &'a crate::landscape::Landscape,
    pub(super) roads: &'a RoadNetwork,
    /// How low each node may lie (a bridge's end), and any ground.
    pub(super) least: &'a [f32],
    pub(super) floor: f32,
    /// With the height each is to clear.
    pub(super) crossings: &'a [(&'a Crossing, f32)],
}

/// How a way is laid past what it lies beside.
#[derive(Clone, Copy, PartialEq)]
enum Manner {
    /// By the shortest line to its far end.
    Ramp,
    /// Back to its own heights in a while.
    Street,
    /// On foot: up to a deck evenly, or back to its own heights at once.
    Path,
}

/// Between the heights along a way, and on foot.
const STATION: f32 = 4.0;
const STEP: f32 = 2.0;
/// A road's grade changes over this much to either side of a bend. (On foot the
/// steps begin where they begin.)
const ROUNDED: f32 = 6.0;
/// Steepest a ramp gets to make up for the stretch it lies level with the
/// highway, or with the street it joins. With less room than that it leaves that
/// surface sooner.
const OFF_HIGHWAY: f32 = 0.16;
const OFF_STREET: f32 = 0.10;
/// How much steeper than it was a street gets on its way back to its own
/// heights, and at the most, where there is less room.
const GENTLY: f32 = 0.08;
const STEEPLY: f32 = 0.12;
/// [r46-tables] The same, both ends together, for the level ground of the
/// junctions at them: with less room than that a street is level less far.
const FOR_LEVEL: f32 = 0.10;
/// A ramp on the land runs evenly: up to this much of a hump is cut, and of a
/// hollow filled (under `VIADUCT_LEVEL`, past which it would stand on piers).
const EVENED: f32 = 2.0;
/// It is clear of a way with this much between their edge lines.
const CLEAR: f32 = SHOULDER + 0.05;
/// A street or path has its own heights again after about this much.
const REACH: f32 = 60.0;
/// Kept over (or under) a way it crosses, besides the clearance: what the
/// rounding of a crest takes away.
const CREST: f32 = 0.25;
/// [r47-small] A track that lies level across a street has its own heights again this far
/// behind it.
const TRACK_BACK: f32 = 40.0;
/// Two streets that part at less than this angle lie side by side for a while.
const SHARP: f32 = 80.0;
/// A way with its verges, roughly.
const CORRIDOR: f32 = 10.0;

/// A piece of the way, from the end it comes in by to the one it goes on from.
struct Piece {
    sid: SegmentId,
    from: NodeId,
    to: NodeId,
    len: f32,
}

/// [r46-tables] The nodes of a roundabout, which is level all around, and the
/// level it was drawn at.
pub(super) struct LevelRing {
    pub(super) nodes: Vec<usize>,
    pub(super) level: f32,
}

/// Every roundabout: of the pieces `only`, if given. Each node lay as high as the
/// land there, so on a hill the ring tilted, up to 38% from one arm to the next, and
/// its arms met it in steps of up to 3.3 m. (A ring road climbs the land like any
/// street, between its junctions.)
pub(super) fn level_rings(roads: &RoadNetwork, only: Option<&[SegmentId]>) -> Vec<LevelRing> {
    let mut rings: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (sid, s) in roads.alive_segments().filter(|(_, s)| s.ring && roads.is_compact_ring(s)) {
        if let Some(k) = roads.ring_of_segment(sid).filter(|_| only.is_none_or(|only| only.contains(&sid))) {
            rings.entry(k).or_default().extend([s.a.0 as usize, s.b.0 as usize]);
        }
    }
    rings.into_iter().map(|(k, nodes)| LevelRing { nodes: nodes.into_iter().collect(), level: roads.rings[k].level }).collect()
}

impl LevelRing {
    /// How high it lies: at its level over the mean of the land at its nodes (`z`, with
    /// the level each of them has: a raised road that met the ring lifted its node alone).
    pub(super) fn height(&self, roads: &RoadNetwork, z: &[f32]) -> f32 {
        self.nodes.iter().map(|&k| z[k] - roads.nodes[k].level).sum::<f32>() / self.nodes.len().max(1) as f32 + self.level
    }
}

impl Town<'_> {
    /// The heights of every way that leaves a highway, of every street of a
    /// junction and of every footpath that leaves a street, put into `z`;
    /// returned are those between its nodes. Of the pieces `only`, if given (a
    /// road not built yet).
    pub(super) fn settle(&self, z: &mut [f32], only: Option<&[SegmentId]>) -> Inner {
        let roads = self.roads;
        let mut inner = Inner::new();
        let mut laid: BTreeSet<SegmentId> = BTreeSet::new();
        let theirs = only.map(|only| only.iter().map(|&s| roads.segment(s)).flat_map(|s| [s.a, s.b]).collect::<BTreeSet<_>>());
        let nodes: Vec<NodeId> = theirs.map_or_else(|| (0..roads.nodes.len() as u32).map(NodeId).collect(), |n| n.into_iter().collect());
        let nodes = || nodes.iter().copied();
        let lay = |n: NodeId, first: SegmentId, z: &mut [f32], inner: &mut Inner, laid: &mut BTreeSet<SegmentId>| {
            // (One that leaves such a road at both of its ends is met twice.)
            if laid.contains(&first) || only.is_some_and(|only| !only.contains(&first)) {
                return;
            }
            let way = way_from(roads, n, first, reach(roads, n, first));
            laid.extend(way.iter().map(|p| p.sid));
            self.lay(z, &way, inner);
        };
        // (Each after what it may lie beside.)
        let arms = |ramps: bool| nodes().flat_map(|n| lesser_arms(roads, n).into_iter().map(move |s| (n, s))).filter(move |&(_, s)| roads.segment(s).ramp == ramps);
        let greatest = nodes().flat_map(|n| roads.streets_at(n).map(move |s| (n, s))).filter(|&(n, s)| by_junctions_alone(roads, n, s));
        let off_highways = nodes().flat_map(|n| roads.off_highway(n).map(move |s| (n, s)));
        for (n, first) in greatest.chain(arms(false)).chain(off_highways) {
            lay(n, first, z, &mut inner, &mut laid);
        }
        // ([r47-small] One that ends beside a greater street was laid from there, but not
        // always as far back as here: a curve of short pieces right behind a track fell
        // away under the rails.)
        let rest: Vec<_> = nodes().flat_map(|n| roads.streets_at(n).map(move |s| (n, s))).filter(|&(n, s)| !laid.contains(&s) && from_level_ground(roads, n, s)).collect();
        for (n, first) in rest.into_iter().chain(arms(true)) {
            lay(n, first, z, &mut inner, &mut laid);
        }
        // (The hologram of a street leaves the tracks as they are.)
        nodes().filter(|&n| only.is_none() && roads.street_degree(n) > 0).for_each(|n| self.level_tracks(n, z, &mut inner));
        for n in nodes().filter(|&n| roads.street_degree(n) == 0) {
            if let Some(h) = self.on_sidewalk(n, z, &inner) {
                z[n.0 as usize] = h.max(self.least_at(n));
            }
        }
        for n in nodes().filter(|&n| roads.street_degree(n) > 0) {
            paths_at(roads, n).for_each(|s| lay(n, s, z, &mut inner, &mut laid));
        }
        inner
    }

    /// [r47-small] The tracks that cross a street at `n` lie level out to the back of its
    /// sidewalks, as it does (`walk::level_reach`), and climb from there: they are back at
    /// their own heights `TRACK_BACK` on, or midway to the next street. (They ran on
    /// evenly, and ended up to 0.2 m over or under the rails that lie in the road.)
    fn level_tracks(&self, n: NodeId, z: &mut [f32], inner: &mut Inner) {
        let roads = self.roads;
        let Some(dir) = crate::level_crossing::rail_dir_at(roads, n) else { return };
        let half = crate::level_crossing::rail_half_at(roads, n);
        let across = |s: SegmentId| {
            let out = roads.away_dir(s, n);
            (roads.segment(s).corridor_half_width() + half * out.dot(dir).abs()) / out.perp_dot(dir).abs().max(0.35)
        };
        let level = roads.streets_at(n).map(across).fold(0.0, f32::max) + 0.5;
        let rails = |n: NodeId| roads.node(n).segments.iter().copied().filter(|&s| roads.segment(s).alive && roads.segment(s).is_rail());
        let other_end = |sid: SegmentId, from: NodeId| if roads.segment(sid).a == from { roads.segment(sid).b } else { roads.segment(sid).a };
        let len = |sid: SegmentId| roads.segment_points(sid).0.distance(roads.segment_points(sid).1).max(0.01);
        for first in rails(n) {
            // On to the next street, switch, bridge or raised point at most: each piece, the
            // end it comes in by, and how far that is from here.
            let mut way: Vec<(SegmentId, NodeId, f32)> = Vec::new();
            let (mut from, mut sid, mut room) = (n, first, 0.0);
            while room < level + TRACK_BACK {
                let s = roads.segment(sid);
                if s.bridge || s.tunnel || self.crossings.iter().any(|(c, _)| c.upper.0 == sid || c.lower.0 == sid) {
                    break;
                }
                way.push((sid, from, room));
                room += len(sid);
                from = other_end(sid, from);
                if roads.street_degree(from) > 0 {
                    room *= 0.5;
                    break;
                }
                let on: Vec<SegmentId> = rails(from).filter(|&o| o != sid).collect();
                let [next] = on[..] else { break };
                if roads.node(from).level != 0.0 || self.least_at(from) > f32::NEG_INFINITY {
                    break;
                }
                sid = next;
            }
            let back = room.min(level + TRACK_BACK);
            way.retain(|p| p.2 < back);
            let Some(&(last, its_from, start)) = way.last() else { continue };
            // (Along a piece from the end `from`, and as its own `t`: the same both ways.)
            let turned = |sid: SegmentId, from: NodeId, u: f32| if roads.segment(sid).a == from { u } else { 1.0 - u };
            let (z0, z1) = (z[n.0 as usize], self.height(z, inner, last, turned(last, its_from, (back - start) / len(last))));
            if (z1 - z0).abs() < 0.01 && way.iter().all(|&(_, from, _)| (z[from.0 as usize] - z0).abs() < 0.01) {
                continue;
            }
            let flat = level.min(back * 0.6);
            let height = |d: f32| z0 + (z1 - z0) * ((d - flat) / (back - flat)).max(0.0);
            for &(sid, from, start) in &way {
                let end = start + len(sid);
                let mut points = self.between(z, inner, sid);
                points.retain(|&(t, _)| start + turned(sid, from, t) * (end - start) > back);
                let bends = [flat, back].into_iter().filter(|&d| d > start + 0.01 && d < end - 0.01);
                points.extend(bends.map(|d| (turned(sid, from, (d - start) / (end - start)), height(d))));
                points.sort_by(|a, b| a.0.total_cmp(&b.0));
                inner.insert(sid, points);
                if end <= back {
                    z[other_end(sid, from).0 as usize] = height(end);
                }
            }
        }
    }

    /// The height of the street on whose sidewalk a path's node lies, just off
    /// the street's middle. (Up on the bank the street is cut into, it had stairs
    /// climb the sidewalk to it.)
    fn on_sidewalk(&self, n: NodeId, z: &[f32], inner: &Inner) -> Option<f32> {
        let (roads, node) = (self.roads, self.roads.node(n));
        if node.level != 0.0 || node.segments.iter().any(|&s| roads.segment(s).alive && roads.segment(s).kind != RoadKind::Path) {
            return None;
        }
        let ends = paths_at(roads, n).map(|s| roads.segment(s)).map(|s| if s.a == n { s.b } else { s.a });
        ends.flat_map(|m| roads.streets_at(m))
            .filter_map(|o| {
                let (a, b) = roads.segment_points(o);
                let (t, q) = project_on_segment(node.pos, a, b);
                let off = q.distance(node.pos);
                (off < roads.segment(o).corridor_half_width()).then(|| (off, self.height(z, inner, o, t)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
    }

    fn least_at(&self, n: NodeId) -> f32 {
        self.least.get(n.0 as usize).copied().unwrap_or(f32::NEG_INFINITY)
    }

    /// The heights within a piece, as laid already or as the land has them.
    fn between(&self, z: &[f32], inner: &Inner, sid: SegmentId) -> Vec<(f32, f32)> {
        inner.get(&sid).cloned().unwrap_or_else(|| {
            let crossed = |s| self.crossings.iter().any(|(c, _)| c.upper.0 == s || c.lower.0 == s);
            if follows_land(self.roads, sid, crossed) { land_heights(self.land, self.roads, z, self.floor, sid) } else { Vec::new() }
        })
    }

    /// The height of a piece at `t`.
    fn height(&self, z: &[f32], inner: &Inner, sid: SegmentId, t: f32) -> f32 {
        let s = self.roads.segment(sid);
        crate::landscape::height_between(z[s.a.0 as usize], &self.between(z, inner, sid), z[s.b.0 as usize], t)
    }
}

fn paths_at(roads: &RoadNetwork, n: NodeId) -> impl Iterator<Item = SegmentId> + '_ {
    roads.node(n).segments.iter().copied().filter(|&s| roads.segment(s).alive && roads.segment(s).kind == RoadKind::Path)
}

/// The way from `n` by `first`, through every node where it just runs on: to a
/// junction, a sharp bend, a highway or a railway, or for `reach` meters.
fn way_from(roads: &RoadNetwork, n: NodeId, first: SegmentId, reach: f32) -> Vec<Piece> {
    let (mut from, mut sid, mut length) = (n, first, 0.0);
    let mut out: Vec<Piece> = Vec::new();
    loop {
        let s = roads.segment(sid);
        let to = if s.a == from { s.b } else { s.a };
        let len = roads.node(from).pos.distance(roads.node(to).pos);
        length += len;
        out.push(Piece { sid, from, to, len });
        // (A street runs on past a footpath, a highway past its other exits.)
        let mut on = roads.node(to).segments.iter().copied().filter(|&o| o != sid && roads.segment(o).alive).filter(|&o| {
            let o = roads.segment(o);
            o.is_rail() || s.kind == RoadKind::Path || o.is_street() && (!s.is_highway() || o.is_highway())
        });
        let (Some(next), None) = (on.next(), on.next()) else { break };
        let other = roads.segment(next);
        if length >= reach || (other.kind, other.is_highway()) != (s.kind, s.is_highway()) || out.iter().any(|p| p.sid == next) || crate::walk::level_reach(roads, to, sid) > 0.0 {
            break;
        }
        (from, sid) = (to, next);
    }
    out
}

/// How far from `n` a way may have to go back to its own heights: a ramp has all
/// its length, a street or path some way past where it is clear of the others.
fn reach(roads: &RoadNetwork, n: NodeId, sid: SegmentId) -> f32 {
    if roads.off_highway(n).any(|s| s == sid) {
        return f32::INFINITY;
    }
    let out = roads.away_dir(sid, n);
    let beside = roads.streets_at(n).filter(|&o| o != sid && roads.away_dir(o, n).dot(out) > 0.0);
    beside.map(|o| 20.0 / roads.away_dir(o, n).perp_dot(out).abs().max(0.15)).fold(10.0, f32::max) + REACH
}

/// How much a street counts at a junction: of two that part at a sharp angle
/// the lesser is laid by the greater. The highway and a ring lie as they are;
/// then the wider counts more, and the one that runs straight on.
fn counts(roads: &RoadNetwork, n: NodeId, sid: SegmentId) -> (bool, bool, u8, bool, std::cmp::Reverse<u32>) {
    let (s, out) = (roads.segment(sid), roads.away_dir(sid, n));
    let straight = roads.streets_at(n).any(|o| o != sid && roads.away_dir(o, n).dot(out) < -0.95);
    (s.is_highway() || s.ring, !s.ramp, s.lanes_fwd + s.lanes_bwd, straight, std::cmp::Reverse(sid.0))
}

/// [r46-tables] How much of its `len` meters `sid` has to climb in at `grade`: a
/// street of the town no more than between the level ground of its junctions, there
/// up to `FOR_LEVEL` steeper. So two junctions a few meters apart lie at one
/// height; between two local streets' further apart than about 90 m (two avenues'
/// up to 140 m) nothing changes.
pub(super) fn climbs_for(roads: &RoadNetwork, sid: SegmentId, len: f32, grade: f32) -> f32 {
    let s = roads.segment(sid);
    if !s.is_street() || s.is_highway() || roads.is_compact_ring(s) || s.ramp || s.tunnel || s.bridge || [s.a, s.b].iter().any(|&n| roads.off_highway(n).any(|o| o == sid)) {
        return len;
    }
    let level: f32 = [s.a, s.b].iter().map(|&n| crate::walk::level_reach(roads, n, sid)).sum();
    len.min((len - level).max(0.0) * (1.0 + FOR_LEVEL / grade.max(0.01)))
}

/// The greater streets that `sid` parts from at a sharp angle at a junction.
fn greater_beside(roads: &RoadNetwork, n: NodeId, sid: SegmentId) -> Vec<SegmentId> {
    let (out, mine) = (roads.away_dir(sid, n), counts(roads, n, sid));
    let beside = |o: SegmentId| o != sid && roads.away_dir(o, n).dot(out) > SHARP.to_radians().cos();
    roads.streets_at(n).filter(|&o| beside(o) && counts(roads, n, o) > mine).collect()
}

/// The streets of a junction that part from a greater one at a sharp angle, the
/// greatest first.
fn lesser_arms(roads: &RoadNetwork, n: NodeId) -> Vec<SegmentId> {
    if roads.street_degree(n) < 3 {
        return Vec::new();
    }
    let mut out: Vec<SegmentId> = roads.streets_at(n).filter(|&s| !roads.segment(s).is_highway() && !roads.segment(s).ring && !greater_beside(roads, n, s).is_empty()).collect();
    out.sort_by_key(|&s| std::cmp::Reverse(counts(roads, n, s)));
    out
}

/// Does `sid` part from no greater street at `n`? (The two legs of a bend lie beside
/// each other: it is level for both.)
fn beside_none(roads: &RoadNetwork, n: NodeId, sid: SegmentId) -> bool {
    roads.street_degree(n) < 3 || greater_beside(roads, n, sid).is_empty()
}

/// Is `sid` a street of the town (a ring road is one) that has level ground at `n`, a
/// junction's, a sharp bend's or a track's, and lies beside nothing else there?
fn from_level_ground(roads: &RoadNetwork, n: NodeId, sid: SegmentId) -> bool {
    let s = roads.segment(sid);
    let of_town = !(s.is_highway() || roads.is_compact_ring(s) || s.ramp || roads.off_highway(n).any(|o| o == sid));
    of_town && crate::walk::level_reach(roads, n, sid) > 0.0 && beside_none(roads, n, sid)
}

/// And is it the same at the end of its way from there?
fn by_junctions_alone(roads: &RoadNetwork, n: NodeId, sid: SegmentId) -> bool {
    let end = || way_from(roads, n, sid, reach(roads, n, sid)).pop();
    from_level_ground(roads, n, sid) && end().is_none_or(|l| roads.off_highway(l.to).all(|o| o != l.sid) && beside_none(roads, l.to, l.sid))
}

/// From a way's middle to its edge line.
fn edge(roads: &RoadNetwork, sid: SegmentId) -> f32 {
    roads.segment(sid).half_width() - SHOULDER * 0.5
}

/// What a way lies beside at one of its ends: the highway, or a street.
struct Host {
    /// Each piece's ends, their heights and those between, and its edge.
    pieces: Vec<(Vec2, Vec2, f32, f32, Vec<(f32, f32)>, f32)>,
}

impl Host {
    /// How far `p` is outside its edge, and its height there.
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

impl Town<'_> {
    /// The heights of one way, from the road it leaves to its end.
    fn lay(&self, z: &mut [f32], way: &[Piece], inner: &mut Inner) {
        let (roads, crossings) = (self.roads, self.crossings);
        let (Some(first), Some(last)) = (way.first(), way.last()) else { return };
        let path = roads.segment(first.sid).kind == RoadKind::Path;
        let ramp = way.iter().all(|p| roads.segment(p.sid).ramp);
        let manner = if path { Manner::Path } else if ramp { Manner::Ramp } else { Manner::Street };
        let (station, rounded) = if path { (STEP, 0.0) } else { (STATION, ROUNDED) };
        let at_node = |n: NodeId| z.get(n.0 as usize).copied().unwrap_or(0.0);
        let between = |sid: SegmentId| self.between(z, inner, sid);
        // Where each piece starts, measured along the way, and where it ends.
        let mut starts = vec![0.0f32];
        for p in way {
            starts.push(starts[starts.len() - 1] + p.len);
        }
        let len = starts[way.len()];
        if len < 2.0 * station {
            return;
        }
        let piece_at = |s: f32| (0..way.len()).rfind(|&i| starts[i] <= s).unwrap_or(0);
        let point = |s: f32| {
            let i = piece_at(s);
            roads.node(way[i].from).pos.lerp(roads.node(way[i].to).pos, ((s - starts[i]) / way[i].len.max(0.01)).clamp(0.0, 1.0))
        };
        let within: Vec<Vec<(f32, f32)>> = way.iter().map(|p| between(p.sid)).collect();
        // Its height as the land, the levels it was drawn at and the grades of
        // the whole network have it.
        let as_drawn = |i: usize, u: f32| {
            let s = roads.segment(way[i].sid);
            crate::landscape::height_between(at_node(s.a), &within[i], at_node(s.b), if s.a == way[i].from { u } else { 1.0 - u })
        };

        // What it lies beside at either end, and for how far.
        let beside = |n: NodeId, arms: Vec<SegmentId>, reach: f32| Host {
            pieces: arms
                .into_iter()
                .flat_map(|arm| way_from(roads, n, arm, reach))
                .map(|p| {
                    let ((a, b), s) = (roads.segment_points(p.sid), roads.segment(p.sid));
                    // (A path runs on over the sidewalk.)
                    (a, b, at_node(s.a), at_node(s.b), between(p.sid), if path { s.corridor_half_width() } else { edge(roads, p.sid) })
                })
                .collect(),
        };
        let off_highway = |n: NodeId, me: &Piece| roads.off_highway(n).any(|s| s == me.sid);
        let host = |n: NodeId, me: &Piece| {
            let arms: Vec<SegmentId> = if path {
                roads.streets_at(n).collect()
            } else if off_highway(n, me) {
                roads.streets_at(n).filter(|&s| roads.segment(s).is_highway()).collect()
            } else if roads.street_degree(n) >= 3 {
                greater_beside(roads, n, me.sid)
            } else {
                Vec::new()
            };
            let mut host = beside(n, arms, len + 50.0);
            // [r46-tables] And the junction itself, as far as it is level.
            let level = if path || off_highway(n, me) { 0.0 } else { crate::walk::level_reach(roads, n, me.sid) };
            if level > 0.0 {
                let (p, h) = (roads.node(n).pos, at_node(n));
                host.pieces.push((p, p, h, h, Vec::new(), level - edge(roads, me.sid) - CLEAR));
            }
            host
        };
        let hosts = [host(first.from, first), host(last.to, last)];
        let from_end = |k: usize, d: f32| if k == 0 { d } else { len - d };
        let clear = |k: usize, me: &Piece| {
            let far = if path { roads.segment(me.sid).half_width() } else { edge(roads, me.sid) + CLEAR };
            let steps = (len / 0.5) as usize;
            (0..steps).map(|i| i as f32 * 0.5).find(|&d| hosts[k].beside(point(from_end(k, d))).0 >= far).unwrap_or(len)
        };
        let lies = [clear(0, first), clear(1, last)].map(|d| if d > 0.0 { d + rounded } else { 0.0 });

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
        // (A path keeps the heights its points were raised to.)
        let mut held: Vec<bool> = (0..=way.len()).map(|k| path && roads.node(if k == 0 { first.from } else { way[k - 1].to }).level != 0.0).collect();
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
        let floor_of = |k: usize| self.least_at(if k == 0 { first.from } else { way[k - 1].to });

        // It lies on its hosts as far as it is beside them (`lie`), or less where the
        // rest would get too steep.
        let on = |k: usize, d: f32| hosts[k].beside(point(from_end(k, d))).1;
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
        // As far as it is beside the hosts `which`, or the largest share of that
        // which `fits`.
        let fit = |lie: [f32; 2], which: [bool; 2], fits: &dyn Fn([f32; 2]) -> bool| {
            (1..=40)
                .rev()
                .flat_map(|share| [true, false].map(|on| [0, 1].map(|k| if which[k] { whole(k, lies[k] * share as f32 / 40.0, on) } else { lie[k] })))
                .find(|l| l[0] + l[1] < len - station && fits(*l))
                .unwrap_or(lie)
        };
        // Where its height is given, of a ramp or path (`s`, low, high), and the
        // steepest it must get between.
        let points = |lies: [f32; 2]| -> Vec<(f32, f32, f32)> {
            let mut out = vec![(0.0, node_z(0), node_z(0))];
            if lies[0] > 0.0 {
                out.push((lies[0], on(0, lies[0]), on(0, lies[0])));
            }
            let nodes = (1..way.len()).filter(|&k| held[k]).map(|k| (starts[k], node_z(k), node_z(k)));
            out.extend(nodes.chain(limits.iter().copied()).filter(|p| p.0 > lies[0] && p.0 < len - lies[1]));
            if lies[1] > 0.0 {
                out.push((len - lies[1], on(1, lies[1]), on(1, lies[1])));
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
        let own = |s: f32| {
            let i = piece_at(s);
            as_drawn(i, ((s - starts[i]) / way[i].len.max(0.01)).clamp(0.0, 1.0))
        };
        // From one end to the first node on, if that is at a level it was drawn at (a
        // deck, a cutting): up there it climbs evenly, all the way. (It made up what it
        // lay level at the junction right behind the crosswalk: a ramp drawn at 7% began
        // with 14.)
        let climb = |lie: [f32; 2], k: usize| {
            let nodes = (0..=way.len()).map(|j| (from_end(k, starts[j]), if j == 0 { first.from } else { way[j - 1].to }));
            nodes.filter(|x| x.0 > lie[k] + 0.1).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|x| roads.node(x.1).level != 0.0).map(|x| x.0 - lie[k])
        };
        let room = |lie: [f32; 2], k: usize| (1..way.len()).filter(|&j| held[j]).map(|j| from_end(k, starts[j])).filter(|d| *d > lie[k]).fold(len - lie[1 - k], f32::min) - lie[k];
        // How far a street that lies on its hosts for so long is off its own
        // heights where it leaves each of them, and over how much of its way that
        // fades out, evenly, in the room it has up to the next point given. Where
        // one end is too low and the other too high and there is no room for one
        // after the other (a short block up a hill) both take all there is between
        // them: where they overlapped it got steeper by both.
        let fade = |lie: [f32; 2]| -> [(f32, f32); 2] {
            let there = [0, 1].map(|k| if lie[k] > 0.0 { on(k, lie[k]) - own(from_end(k, lie[k])) } else { 0.0 });
            let (rooms, all) = ([0, 1].map(|k| room(lie, k)), len - lie[0] - lie[1]);
            let both = there[0] * there[1] < 0.0 && rooms[0] > all - 0.1 && (there[0].abs() + there[1].abs()) / GENTLY > all;
            [0, 1].map(|k| (there[k], if both { all } else { climb(lie, k).unwrap_or((there[k].abs() / GENTLY).max(3.0 * ROUNDED)).min(rooms[k]) }.max(0.1)))
        };
        // And how far at `s`.
        let off = |lie: [f32; 2], fade: &[(f32, f32); 2], s: f32| -> f32 {
            let one = |k: usize| {
                let (d, (there, over)) = (from_end(k, s), fade[k]);
                if lie[k] <= 0.0 {
                    0.0
                } else if d <= lie[k] {
                    on(k, d) - own(s)
                } else {
                    there * (1.0 - (d - lie[k]) / over).max(0.0)
                }
            };
            one(0) + one(1)
        };
        let steeper = |lie: [f32; 2], k: usize| if lie[k] > 0.0 { (on(k, lie[k]) - own(from_end(k, lie[k]))).abs() / room(lie, k).max(0.1) } else { 0.0 };
        let clears = |lie: [f32; 2]| {
            let fade = fade(lie);
            limits.iter().all(|&(s, lo, hi)| (lo - 0.01..=hi + 0.01).contains(&(own(s) + off(lie, &fade, s))))
        };
        let most = [(first.from, first), (last.to, last)].map(|(n, me)| if path { PATH_GRADE } else if off_highway(n, me) { OFF_HIGHWAY } else { OFF_STREET });
        let no_steeper = |lie: [f32; 2], most: f32| {
            let most = most.max(steepness(&points(lie))) * 1.001;
            move |l: [f32; 2]| steepness(&points(l)) <= most
        };
        let lie = if manner == Manner::Street {
            let alone = hosts.iter().all(|h| h.pieces.iter().all(|p| p.0 == p.1));
            let most = |l: [f32; 2]| if alone { steeper(l, 0) + steeper(l, 1) <= FOR_LEVEL } else { steeper(l, 0) <= STEEPLY && steeper(l, 1) <= STEEPLY };
            fit([0.0; 2], [true, true], &|l| most(l) && clears(l))
        } else if most[0] == most[1] {
            fit([0.0; 2], [true, true], &no_steeper([0.0; 2], most[0]))
        } else {
            // (The highway's end first.)
            let lie = fit([0.0; 2], [true, false], &no_steeper([0.0; 2], most[0]));
            fit(lie, [false, true], &no_steeper(lie, most[1]))
        };
        let grade = steepness(&points(lie)).max(if path { PATH_GRADE } else { STREET_GRADE }) * 1.001;

        // The stations along it: `(s, piece, along the piece)`, the nodes first of
        // their piece.
        let mut stations: Vec<(f32, usize, f32)> = Vec::new();
        for (i, p) in way.iter().enumerate() {
            stations.push((starts[i], i, 0.0));
            if straight[i] || p.len < 1.0 {
                continue;
            }
            let m = (p.len / station).ceil() as usize;
            let mut us: Vec<f32> = (1..m).map(|k| k as f32 / m as f32).collect();
            // (Twice as many beside its hosts, which have bends of their own.)
            let beside = (0..m).map(|k| starts[i] + p.len * (k as f32 + 0.5) / m as f32).filter(|&s| s < lie[0] || s > len - lie[1]);
            for s in [lie[0], len - lie[1], lie[0] - rounded, len - lie[1] + rounded].into_iter().chain(limits.iter().map(|l| l.0)).chain(beside) {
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
        let fade = fade(lie);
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
                    (manner == Manner::Street).then(|| drawn[j] + off(lie, &fade, s))
                }
            })
            .collect();
        let bound = |j: usize| limits.iter().filter(|l| (l.0 - stations[j].0).abs() < 0.6).fold((f32::NEG_INFINITY, f32::INFINITY), |b, l| (b.0.max(l.1), b.1.min(l.2)));
        let mut reach: Vec<(f32, f32)> = (0..n).map(|j| given[j].map_or(bound(j), |h| (h, h))).collect();
        // (A path goes back to its own heights as soon as it can, however steep
        // those are further on.)
        for k in [0, 1].into_iter().filter(|&k| path && lie[k] > 0.0) {
            for j in (0..n).filter(|&j| given[j].is_none()) {
                let (h, d) = (on(k, lie[k]), (from_end(k, stations[j].0) - lie[k]).abs() * grade);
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
        // How far a piece may leave its old heights: a ramp on the land runs
        // evenly, and a path up to a deck does all the way.
        let loose = |i: usize| {
            let level = [way[i].from, way[i].to].map(|n| roads.node(n).level.abs()).into_iter().fold(0.0, f32::max);
            if path && level > 0.0 { f32::INFINITY } else if ramp && level < VIADUCT_LEVEL { EVENED } else { 0.0 }
        };
        let band: Vec<(f32, f32)> = (0..n)
            .map(|j| {
                let (_, i, u) = stations[j];
                let ((lo, hi), e) = (reach[j], if u == 0.0 && i > 0 { loose(i).min(loose(i - 1)) } else { loose(i) });
                if lo > hi { (0.5 * (lo + hi), 0.5 * (lo + hi)) } else { ((drawn[j] - e).clamp(lo, hi), (drawn[j] + e).clamp(lo, hi)) }
            })
            .collect();
        let s: Vec<f32> = stations.iter().map(|x| x.0).collect();
        let line = taut(&s, &band);

        // Its bends rounded, but not at a point given (nor where it lies on a
        // host already clear of the bend), nor a street's along the land.
        let still = |j: usize| {
            let on_host = s[j] <= lie[0] - rounded + 0.01 || s[j] >= len - lie[1] + rounded - 0.01;
            let as_it_was = || (0..n).filter(|&k| (s[k] - s[j]).abs() <= rounded).all(|k| (line[k] - drawn[k]).abs() < 0.005);
            s[j] <= 0.0 || s[j] >= len || on_host || node_at(j).is_some_and(|k| held[k] && given[j].is_some()) || !ramp && as_it_was()
        };
        let stops: Vec<f32> = (0..n).filter(|&j| still(j)).map(|j| s[j]).collect();
        let heights: Vec<f32> = (0..n)
            .map(|j| {
                let w = stops.iter().map(|x| (x - s[j]).abs()).fold(rounded, f32::min);
                let h = if w < 0.1 { line[j] } else { mean(&s, &line, s[j], w) };
                if (h - drawn[j]).abs() < 0.005 { drawn[j] } else { h }
            })
            .collect();

        for (i, p) in way.iter().enumerate() {
            let on: Vec<usize> = (0..n).filter(|&j| stations[j].1 == i || j == n - 1 || j > 0 && stations[j].2 == 0.0 && stations[j].1 == i + 1).filter(|&j| s[j] >= starts[i] && s[j] <= starts[i + 1]).collect();
            // A street or path keeps the heights the land gives it where nothing
            // moved.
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
