//! [r32-edit] (refactor Step 6.1) Laying a road looks only near it: a grid
//! over the nodes for the snaps and junction tests, and the derived flags
//! (`ring`, `ramp`) worked out again only for the pieces a laying touched.
//! Both give exactly what the full scans gave (the same node on a tie, the
//! same flags), so laying stops costing roads x network.

use super::*;

/// Side of a node grid cell, metres.
const NODE_CELL: f32 = 16.0;
/// A query over more cells than this scans the nodes instead.
const MAX_CELLS: i64 = 4096;

/// Nodes by grid cell, kept up to date as nodes are added
/// (`RoadNetwork::push_node`); one that moves (`RoadNetwork::slide`) drops the grid.
#[derive(Clone, Debug, Default)]
pub(super) struct NodeGrid {
    cells: crate::hash::FastMap<(i32, i32), Vec<u32>>,
    /// How many nodes it holds (the first `count` of the network's).
    count: usize,
}

impl NodeGrid {
    fn cell(p: Vec2) -> (i32, i32) {
        ((p.x / NODE_CELL).floor() as i32, (p.y / NODE_CELL).floor() as i32)
    }

    fn new(nodes: &[Node]) -> Self {
        let mut g = NodeGrid::default();
        for n in nodes {
            g.push(n.pos);
        }
        g
    }

    fn push(&mut self, p: Vec2) {
        self.cells.entry(Self::cell(p)).or_default().push(self.count as u32);
        self.count += 1;
    }
}

/// [r32-edit] The network as it stood when its flags were last worked out
/// (`RoadNetwork::classify`): its size and rings. A laying that finds it so
/// may classify only what it touched.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Classified {
    nodes: usize,
    segments: usize,
    rings: u64,
}

impl RoadNetwork {
    /// Node ids whose position lies in the box `lo`..`hi`, ascending (the
    /// order a scan of every node visits them in). None when the grid
    /// cannot answer (a box too big, or nodes added behind its back): scan.
    pub(super) fn nodes_in_box(&self, lo: Vec2, hi: Vec2) -> Option<Vec<u32>> {
        let grid = self.node_index.get_or_init(|| NodeGrid::new(&self.nodes));
        if grid.count != self.nodes.len() {
            return None;
        }
        let (c0, c1) = (NodeGrid::cell(lo), NodeGrid::cell(hi));
        if (c1.0 as i64 - c0.0 as i64 + 1) * (c1.1 as i64 - c0.1 as i64 + 1) > MAX_CELLS {
            return None;
        }
        let mut out: Vec<u32> = Vec::new();
        for x in c0.0..=c1.0 {
            for y in c0.1..=c1.1 {
                if let Some(v) = grid.cells.get(&(x, y)) {
                    out.extend(v.iter().copied().filter(|&i| {
                        let p = self.nodes[i as usize].pos;
                        p.x >= lo.x && p.y >= lo.y && p.x <= hi.x && p.y <= hi.y
                    }));
                }
            }
        }
        out.sort_unstable();
        Some(out)
    }

    /// Node ids that may lie within `r` of `p`, ascending: the grid's
    /// answer, or every node.
    pub(super) fn nodes_near(&self, p: Vec2, r: f32) -> Vec<u32> {
        let m = r * 1.001 + 0.01;
        self.nodes_in_box(p - Vec2::splat(m), p + Vec2::splat(m)).unwrap_or_else(|| (0..self.nodes.len() as u32).collect())
    }

    /// Keep the node grid up to date with a node just pushed.
    pub(super) fn index_node(&mut self) {
        let p = self.nodes.last().map(|n| n.pos);
        if let (Some(grid), Some(p)) = (self.node_index.get_mut(), p) {
            if grid.count + 1 == self.nodes.len() {
                grid.push(p);
            } else {
                self.node_index.take();
            }
        }
    }

    /// Note a piece made, killed or moved since the flags were worked out.
    pub(super) fn touch(&mut self, sid: SegmentId) {
        self.dirty.push(sid.0);
    }

    fn rings_key(&self) -> u64 {
        let mut h = crate::hash::FNV_OFFSET;
        for r in &self.rings {
            for v in [r.center.x.to_bits(), r.center.y.to_bits(), r.radius.to_bits(), r.lanes as u32, r.level.to_bits()] {
                h ^= v as u64;
                h = h.wrapping_mul(crate::hash::FNV_PRIME);
            }
        }
        h ^ self.rings.len() as u64
    }

    fn classified_now(&self) -> Classified {
        Classified { nodes: self.nodes.len(), segments: self.segments.len(), rings: self.rings_key() }
    }

    /// Set the derived flags (`ring`, `ramp`; see [`RoadNetwork::classify_all`]).
    /// When every change since they were last set went through the
    /// network's own laying (`touch`), only the pieces it touched and the
    /// one-way runs they join are worked out again: the same flags.
    pub fn classify(&mut self) {
        let expected = self.classified.map(|c| Classified { nodes: c.nodes + self.pushed.0, segments: c.segments + self.pushed.1, rings: c.rings });
        if expected == Some(self.classified_now()) {
            self.classify_touched();
        } else {
            self.classify_all();
        }
        self.dirty.clear();
        self.pushed = (0, 0);
        self.classified = Some(self.classified_now());
    }

    /// `classify` for the pieces in `dirty`: their ring flag again, and
    /// the slip-road flag over every one-way piece joined to them through
    /// one-way pieces (the only pieces whose flag a change there can move).
    fn classify_touched(&mut self) {
        let mut dirty = std::mem::take(&mut self.dirty);
        dirty.sort_unstable();
        dirty.dedup();
        for &i in &dirty {
            let ring = self.ring_of_segment(SegmentId(i)).is_some();
            let s = &mut self.segments[i as usize];
            s.ring = ring;
            s.ramp = false;
        }
        let one_way = |s: &Segment| s.alive && s.spec().laying().eases_ramp_ends();
        // The one-way runs at the touched nodes.
        let mut seen_node: std::collections::HashSet<u32> = std::collections::HashSet::new();
        let mut run: Vec<SegmentId> = Vec::new();
        let mut in_run: std::collections::HashSet<u32> = std::collections::HashSet::new();
        let mut stack: Vec<NodeId> = dirty.iter().flat_map(|&i| [self.segments[i as usize].a, self.segments[i as usize].b]).collect();
        while let Some(n) = stack.pop() {
            if (n.0 as usize) >= self.nodes.len() || !seen_node.insert(n.0) {
                continue;
            }
            for &s in &self.nodes[n.0 as usize].segments {
                let sg = &self.segments[s.0 as usize];
                if one_way(sg) && in_run.insert(s.0) {
                    run.push(s);
                    stack.push(if sg.a == n { sg.b } else { sg.a });
                }
            }
        }
        for &s in &run {
            self.segments[s.0 as usize].ramp = false;
        }
        // Seeds: run pieces at a node on a highway (as `classify_all` seeds
        // every one-way piece there), then the same spread.
        let highway_at = |net: &Self, n: NodeId| net.node(n).segments.iter().any(|&s| net.segments[s.0 as usize].alive && net.segments[s.0 as usize].is_highway());
        let mut stack: Vec<SegmentId> = run.iter().copied().filter(|&s| [self.segment(s).a, self.segment(s).b].into_iter().any(|n| highway_at(self, n))).collect();
        self.spread_ramps(&mut stack);
    }
}
