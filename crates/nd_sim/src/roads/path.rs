//! Node-graph pathfinding (A*) over the road network, and its leaves.

use super::*;

/// [r18-bikes] A rider's cost per metre of a footpath (`bike_path`).
pub const BIKE_PATH_COST: f32 = 0.85;
/// [r18-bikes] Of an avenue, two lanes or more each way.
pub const BIKE_AVENUE_COST: f32 = 1.15;
/// [r18-bikes] Of a one-way street against its traffic (on the pavement).
pub const BIKE_CONTRAFLOW_COST: f32 = 3.0;

impl RoadNetwork {
    pub fn neighbors(&self, n: NodeId) -> impl Iterator<Item = (NodeId, SegmentId)> + '_ {
        self.node(n).segments.iter().filter_map(move |&sid| {
            let s = self.segment(sid);
            if !s.alive {
                return None;
            }
            Some((if s.a == n { s.b } else { s.a }, sid))
        })
    }

    /// Nodes with a single street or path: the city's entrances and dead ends.
    pub fn leaf_nodes(&self) -> Vec<NodeId> {
        self.leaf_nodes_where(|s| !s.is_rail())
    }

    /// Ends of the railway: where trains enter and leave.
    pub fn rail_leaf_nodes(&self) -> Vec<NodeId> {
        self.leaf_nodes_where(|s| s.is_rail())
    }

    pub(super) fn leaf_nodes_where(&self, keep: impl Fn(&Segment) -> bool) -> Vec<NodeId> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                let mine: Vec<_> = n.segments.iter().filter(|&&s| self.segment(s).alive && keep(self.segment(s))).collect();
                mine.len() == 1 && n.segments.iter().filter(|&&s| self.segment(s).alive).count() == 1
            })
            .map(|(i, _)| NodeId(i as u32))
            .collect()
    }

    /// A* over street and path nodes. Returns the node sequence including both ends.
    pub fn path(&self, from: NodeId, to: NodeId) -> Option<Vec<NodeId>> {
        self.path_where(from, to, |s| !s.is_rail())
    }

    /// A* for walkers and bikes: streets and paths, never a highway or a
    /// slip road (`Segment::walkable`). [walk-networks] Pedestrian tunnels
    /// and Mixed street tunnels are walkable; a rider in one is drawn down
    /// in the bore (`World::way_height_on_leg`) and meets no crossing of
    /// the street above (`World::leg_in_tunnel`).
    pub fn foot_path(&self, from: NodeId, to: NodeId) -> Option<Vec<NodeId>> {
        self.path_where(from, to, Segment::walkable)
    }

    /// [r18-bikes] A* for a bike: the ways `foot_path` takes, costed as a
    /// rider weighs them: a footpath a little cheaper than its length
    /// (`BIKE_PATH_COST`), an avenue (two lanes or more each way) a little
    /// dearer, and a one-way street ridden against its traffic much dearer
    /// (`BIKE_CONTRAFLOW_COST`; ridden on the pavement there, `route_path`).
    /// Bikes went the wrong way up one-way streets and carriageways of
    /// divided roads at the kerb, as the shortest way (trip-review).
    pub fn bike_path(&self, from: NodeId, to: NodeId) -> Option<Vec<NodeId>> {
        self.bike_path_with(from, to, |_| 0.0)
    }

    /// [third fix pass] `bike_path` with `delay(node)` metres more for
    /// riding through each junction on the way (`World::bike_route`: the
    /// waits riders have been having there).
    pub fn bike_path_with(&self, from: NodeId, to: NodeId, delay: impl Fn(NodeId) -> f32) -> Option<Vec<NodeId>> {
        self.path_costed(from, to, BIKE_PATH_COST, delay, |s, at| {
            if !s.walkable() {
                return None;
            }
            Some(match s.kind {
                RoadKind::Path => BIKE_PATH_COST,
                _ if Self::against_one_way(s, at) => BIKE_CONTRAFLOW_COST,
                _ if s.lanes_fwd >= 2 && s.lanes_bwd >= 2 => BIKE_AVENUE_COST,
                _ => 1.0,
            })
        })
    }

    /// [r18-bikes] Is a street ridden from its node `from` against its one
    /// way (no lane runs that way, some run the other)?
    pub fn against_one_way(s: &Segment, from: NodeId) -> bool {
        if s.kind != RoadKind::Street {
            return false;
        }
        let (with, other) = if s.a == from { (s.lanes_fwd, s.lanes_bwd) } else { (s.lanes_bwd, s.lanes_fwd) };
        with == 0 && other > 0
    }

    /// A* with a cost per metre for each way (`cost(segment, node it is
    /// entered from)`, None: not taken); `least` is the cheapest cost per
    /// metre any way has, which scales the straight-line estimate so it
    /// never overestimates. `through(node)`: a cost (0 or more) for passing
    /// through a node on the way (not the ends).
    pub fn path_costed(&self, from: NodeId, to: NodeId, least: f32, through: impl Fn(NodeId) -> f32, cost: impl Fn(&Segment, NodeId) -> Option<f32>) -> Option<Vec<NodeId>> {
        if from == to {
            return Some(vec![from]);
        }
        let goal = self.node(to).pos;
        let h = |n: NodeId| self.node(n).pos.distance(goal) * least;
        let mut open = BinaryHeap::new();
        let mut came_from: crate::hash::FastMap<NodeId, NodeId> = Default::default();
        let mut g: crate::hash::FastMap<NodeId, f32> = Default::default();
        g.insert(from, 0.0);
        open.push(Open { f: h(from), g: 0.0, node: from });
        while let Some(Open { node, g: popped_g, .. }) = open.pop() {
            if popped_g > g[&node] {
                continue;
            }
            if node == to {
                let mut path = vec![to];
                let mut cur = to;
                while let Some(&prev) = came_from.get(&cur) {
                    path.push(prev);
                    cur = prev;
                }
                path.reverse();
                return Some(path);
            }
            let gn = g[&node];
            for (next, sid) in self.neighbors(node) {
                let Some(k) = cost(self.segment(sid), node) else { continue };
                let c = gn + self.node(node).pos.distance(self.node(next).pos) * k + if next == to { 0.0 } else { through(next).max(0.0) };
                if g.get(&next).map_or(true, |&old| c < old) {
                    g.insert(next, c);
                    came_from.insert(next, node);
                    open.push(Open { f: c + h(next), g: c, node: next });
                }
            }
        }
        None
    }

    /// A* along the railway only.
    pub fn rail_path(&self, from: NodeId, to: NodeId) -> Option<Vec<NodeId>> {
        self.path_where(from, to, |s| s.is_rail())
    }

    pub fn path_where(&self, from: NodeId, to: NodeId, keep: impl Fn(&Segment) -> bool) -> Option<Vec<NodeId>> {
        if from == to {
            return Some(vec![from]);
        }
        let goal = self.node(to).pos;
        let mut open = BinaryHeap::new();
        let mut came_from: crate::hash::FastMap<NodeId, NodeId> = Default::default();
        let mut g: crate::hash::FastMap<NodeId, f32> = Default::default();
        g.insert(from, 0.0);
        open.push(Open { f: self.node(from).pos.distance(goal), g: 0.0, node: from });

        while let Some(Open { node, g: popped_g, .. }) = open.pop() {
            // An entry left behind when the node was reached more cheaply.
            if popped_g > g[&node] {
                continue;
            }
            if node == to {
                let mut path = vec![to];
                let mut cur = to;
                while let Some(&prev) = came_from.get(&cur) {
                    path.push(prev);
                    cur = prev;
                }
                path.reverse();
                return Some(path);
            }
            let gn = g[&node];
            for (next, sid) in self.neighbors(node) {
                if !keep(self.segment(sid)) {
                    continue;
                }
                let cost = gn + self.node(node).pos.distance(self.node(next).pos);
                if g.get(&next).map_or(true, |&old| cost < old) {
                    g.insert(next, cost);
                    came_from.insert(next, node);
                    open.push(Open { f: cost + self.node(next).pos.distance(goal), g: cost, node: next });
                }
            }
        }
        None
    }
}

#[derive(PartialEq)]
pub(super) struct Open {
    pub(super) f: f32,
    /// The cost to reach `node` when pushed (stale once it is reached for less).
    pub(super) g: f32,
    pub(super) node: NodeId,
}

impl Eq for Open {}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        // BinaryHeap is a max-heap; invert so the smallest f pops first.
        other.f.total_cmp(&self.f).then_with(|| other.node.cmp(&self.node))
    }
}
