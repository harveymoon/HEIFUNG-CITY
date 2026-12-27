//! [r44-ground] What one square of the streets ([`super::street_cells`]) is
//! drawn from, as two numbers: while both are the same the square comes out
//! the same, and need not be drawn to find that out.

use super::draw::{CellItems, StreetCtx, Worth};
use super::*;
use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeSet;
use std::fmt::{Debug, Write};
use std::hash::{Hash, Hasher};

/// How far off a way still counts for what is drawn by it (the farthest a
/// prop looks for a deck over it, `junction::under_deck`, and how far from
/// its own street it stands).
const NEAR: f32 = 60.0;

/// What a square is drawn from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct CellMark {
    /// The ways, the ground they lie on and what the player set on them.
    pub ways: u64,
    /// What play itself changes by them: the land values (`Worth`) and the
    /// bike racks.
    pub play: u64,
}

#[derive(Default)]
struct Mark(DefaultHasher);

impl Mark {
    fn points(&mut self, p: &[Vec2]) {
        p.len().hash(&mut self.0);
        p.iter().for_each(|p| (p.x.to_bits(), p.y.to_bits()).hash(&mut self.0));
    }
    fn floats(&mut self, v: &[f32]) {
        v.iter().for_each(|f| f.to_bits().hash(&mut self.0));
    }
    fn of(&mut self, v: impl Hash) {
        v.hash(&mut self.0);
    }
    fn debug(&mut self, v: impl Debug) {
        write!(self, "{v:?}").expect("a hasher takes it all");
    }
}

impl Write for Mark {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.write(s.as_bytes());
        Ok(())
    }
}

/// The marks of the parts, worked out once for all squares.
pub(super) struct Marks {
    all: u64,
    runs: Vec<u64>,
    nodes: Vec<u64>,
    segments: Vec<u64>,
}

impl Marks {
    pub(super) fn new(cx: &StreetCtx) -> Self {
        let mut all = Mark::default();
        all.of((cx.inp.seed, cx.heights.is_empty()));
        all.debug((cx.inp.layer, cx.pal, cx.inp.joined_ramps));
        let ids: Vec<u32> = (0..cx.roads.segments.len() as u32).collect();
        let nodes: Vec<u32> = (0..cx.roads.nodes.len() as u32).collect();
        let runs: Vec<usize> = (0..cx.runs.len()).collect();
        Marks {
            all: all.0.finish(),
            runs: crate::par::par_map(&runs, 256, |&r| run_mark(cx, r)),
            nodes: crate::par::par_map(&nodes, 256, |&n| node_mark(cx, NodeId(n))),
            segments: crate::par::par_map(&ids, 256, |&s| segment_mark(cx, SegmentId(s))),
        }
    }

    /// The square with `it` in it.
    pub(super) fn cell(&self, cx: &StreetCtx, it: &CellItems) -> CellMark {
        let (mut h, mut play) = (Mark::default(), Mark::default());
        h.of(self.all);
        // The runs and junctions drawn here, and the junctions they reach.
        let posts = it.peds.iter().filter_map(|p| cx.net.intersections.get(p.inter).map(|i| i.node.0));
        let at = it.nodes.iter().chain(&it.corners).copied().chain(posts).chain(it.signals.iter().map(|s| s.node.0)).chain(it.signs.iter().map(|s| s.node.0));
        let mut nodes: BTreeSet<u32> = at.collect();
        let mut near: BTreeSet<u32> = BTreeSet::new();
        let (mut lo, mut hi) = (Vec2::MAX, Vec2::MIN);
        let mut look = |a: Vec2, b: Vec2, r: f32| {
            let (l, m) = (a.min(b) - Vec2::splat(r), a.max(b) + Vec2::splat(r));
            (lo, hi) = (lo.min(l), hi.max(m));
            near.extend(cx.roads.segments_in_box(l, m).map(|s| s.0));
        };
        for run in it.runs.iter().map(|&r| &cx.runs[r]) {
            nodes.extend([run.start_node.0, run.end_node.0]);
            run.points.windows(2).for_each(|w| look(w[0], w[1], NEAR));
        }
        nodes.iter().map(|&n| cx.roads.node(NodeId(n)).pos).for_each(|p| look(p, p, NEAR));
        for ring in it.rings.iter().map(|&r| &cx.roads.rings[r]) {
            h.debug(ring);
            look(ring.center, ring.center, ring.radius + NEAR);
        }
        // Every run at one of those junctions: their corners and mouths are
        // set against each other's.
        let arms = nodes.iter().flat_map(|&n| cx.roads.node(NodeId(n)).segments.iter().filter_map(move |s| cx.arm_run.get(&(n, s.0)).copied()));
        let runs: BTreeSet<usize> = it.runs.iter().copied().chain(arms).collect();
        h.of(it.runs.len());
        it.runs.iter().for_each(|&r| h.of(self.runs[r]));
        // (By mark: a run's index moves when another is laid.)
        let mut others: Vec<(u64, Worth)> = runs.iter().map(|&r| (self.runs[r], cx.worth[r])).collect();
        others.sort_unstable_by_key(|o| o.0);
        for (run, worth) in others {
            h.of(run);
            play.of(worth);
        }
        h.of((&it.nodes, &it.corners));
        for s in near {
            h.of(self.segments[s as usize]);
            let g = cx.roads.segment(SegmentId(s));
            nodes.extend([g.a.0, g.b.0]);
        }
        for &n in &nodes {
            h.of(self.nodes[n as usize]);
            play.of(cx.node_worn(n));
        }
        for &(s, t) in it.midblock.iter().map(|&i| &cx.inp.midblock[i]) {
            h.of((s, t.to_bits()));
        }
        for p in &it.peds {
            h.points(&[p.crosswalk, p.pole]);
            h.floats(&[p.lamp.x, p.lamp.y, p.lamp.z, p.heading]);
        }
        for s in &it.signals {
            h.of((s.node, s.seg));
            h.points(&[s.pole, s.leftmost]);
            h.points(&s.heads);
            h.floats(&[s.heading]);
        }
        h.debug(&it.signs);
        let inside = |p: Vec2| p.cmpge(lo).all() && p.cmple(hi).all();
        cx.inp.closed.iter().filter(|p| inside(**p)).for_each(|p| h.points(&[*p]));
        if let Some(f) = cx.inp.floors.filter(|_| !it.runs.is_empty() || !it.nodes.is_empty()) {
            f.within(lo, hi).for_each(|v| h.floats(&[v]));
        }
        for k in cx.inp.keep_clear.iter().filter(|k| inside(k.a) || inside(k.b)) {
            play.points(&[k.a, k.b]);
            play.floats(&[k.r]);
        }
        CellMark { ways: h.0.finish(), play: play.0.finish() }
    }
}

fn segment_mark(cx: &StreetCtx, sid: SegmentId) -> u64 {
    let mut h = Mark::default();
    let s = cx.roads.segment(sid);
    if s.alive {
        // (Which gesture laid it shows in nothing drawn.)
        h.debug((sid, nd_sim::roads::Segment { way: None, ..s.clone() }));
        h.debug(cx.inp.inner.get(sid.0 as usize));
        h.debug(s.ring.then(|| cx.roads.ring_of_segment(sid).map(|k| cx.roads.rings[k])));
    }
    h.0.finish()
}

fn run_mark(cx: &StreetCtx, ri: usize) -> u64 {
    let mut h = Mark::default();
    let run = &cx.runs[ri];
    h.points(&run.points);
    h.of((&run.nodes, run.first, run.lanes_fwd, run.lanes_bwd, run.start_node, run.end_node, run.end_segs));
    h.debug((run.kind, cx.run_story.get(ri)));
    if let Some((p, z)) = cx.profiles.get(ri) {
        h.points(p);
        h.floats(z);
    }
    for (start, side) in [(false, false), (false, true), (true, false), (true, true)] {
        h.debug(cx.corners.trims.get(&(ri, start, side)));
    }
    h.0.finish()
}

fn node_mark(cx: &StreetCtx, n: NodeId) -> u64 {
    let mut h = Mark::default();
    let node = cx.roads.node(n);
    let live: Vec<SegmentId> = node.segments.iter().copied().filter(|&s| cx.roads.segment(s).alive).collect();
    if live.is_empty() {
        return 0;
    }
    h.of((n, &live));
    h.points(&[node.pos]);
    h.floats(&[cx.node_z(n), cx.node_r(n)]);
    h.debug((cx.pad_mouths.get(&n.0), cx.gores.get(&n.0), cx.node_story.get(&n.0)));
    h.debug(cx.net.node_intersection.get(n.0 as usize).and_then(|&k| cx.net.intersections.get(k)).map(|i| (i.signalized, i.approaches)));
    h.debug(cx.roads.ring_of_node(n).map(|k| cx.roads.rings[k]));
    for s in &live {
        h.debug((cx.controls.get(&(n.0, s.0)), cx.net.stop_back.get(&(n, *s)), cx.cuts.get(&s.0)));
    }
    // (Runs by their first segment: their index moves when another is laid.)
    let run = |r: usize| cx.runs[r].first;
    h.debug(cx.joints.get(&n.0).map(|j| j.map(|(r, start)| (run(r), start))));
    for (_, r, path, a, b) in cx.tapers.iter().filter(|t| t.0 == n) {
        h.of(run(*r));
        h.points(path);
        h.floats(&[*a, *b]);
    }
    for c in cx.corners.by_node.get(&n.0).into_iter().flatten() {
        [&c.kerb, &c.normals, &c.apron, &c.pad, &c.fill, &c.rim].into_iter().for_each(|p| h.points(p));
        c.parted.iter().flat_map(|l| &l.edges).for_each(|e| h.points(&e.iter().map(|p| p.1).collect::<Vec<_>>()));
        h.of((c.arms.map(|(r, start, s)| (run(r), start, s)), c.turn.to_bits(), c.stub));
    }
    h.0.finish()
}
