//! [r23-fix] Which lanes a car can drive to from which: the lane graph's
//! strongly connected components and the one-way links between them,
//! worked out once per network (and again after the arrows change).
//!
//! A street network joined at its nodes (`World::drive_component`) is not
//! always one a car can drive both ways: on Harvey's island city the west
//! island's only road out is a slip onto a one-way highway that leaves the
//! map, so its cars cannot reach the mainland at all. People there chose
//! the car, walked to it, found no route and went another way (about 100
//! car trips a day that never drove, 229 min door to door).

use super::{LaneId, LaneNetwork};
use crate::roads::SegmentId;

/// The components and their links.
#[derive(Default)]
pub(crate) struct Reach {
    /// Component of each lane.
    comp: Vec<u32>,
    /// The components each one leads straight into (not itself).
    out: Vec<Vec<u32>>,
}

impl Reach {
    fn build(net: &LaneNetwork) -> Reach {
        let n = net.lanes.len();
        // The ways on from a lane: its permitted connectors / next lanes,
        // and a change to the lanes beside it.
        let succ = |l: usize| -> Vec<usize> {
            let lane = &net.lanes[l];
            let mut v: Vec<usize> = lane.next.iter().map(|&x| x as usize).filter(|&x| net.lanes[x].permitted).collect();
            v.extend(lane.left.map(|x| x as usize));
            v.extend(lane.right.map(|x| x as usize));
            v
        };
        // Tarjan's algorithm without recursion.
        const NONE: u32 = u32::MAX;
        let mut index = vec![NONE; n];
        let mut low = vec![0u32; n];
        let mut on_stack = vec![false; n];
        let mut comp = vec![NONE; n];
        let mut stack: Vec<usize> = Vec::new();
        let mut next_index = 0u32;
        let mut ncomp = 0u32;
        for root in 0..n {
            if index[root] != NONE {
                continue;
            }
            let mut work: Vec<(usize, Vec<usize>, usize)> = vec![(root, succ(root), 0)];
            index[root] = next_index;
            low[root] = next_index;
            next_index += 1;
            stack.push(root);
            on_stack[root] = true;
            while let Some(top) = work.last_mut() {
                let v = top.0;
                if top.2 < top.1.len() {
                    let w = top.1[top.2];
                    top.2 += 1;
                    if index[w] == NONE {
                        index[w] = next_index;
                        low[w] = next_index;
                        next_index += 1;
                        stack.push(w);
                        on_stack[w] = true;
                        work.push((w, succ(w), 0));
                    } else if on_stack[w] {
                        low[v] = low[v].min(index[w]);
                    }
                    continue;
                }
                work.pop();
                if let Some(parent) = work.last() {
                    let p = parent.0;
                    low[p] = low[p].min(low[v]);
                }
                if low[v] == index[v] {
                    while let Some(w) = stack.pop() {
                        on_stack[w] = false;
                        comp[w] = ncomp;
                        if w == v {
                            break;
                        }
                    }
                    ncomp += 1;
                }
            }
        }
        let mut out: Vec<Vec<u32>> = vec![Vec::new(); ncomp as usize];
        for l in 0..n {
            for w in succ(l) {
                let (a, b) = (comp[l], comp[w]);
                if a != b && !out[a as usize].contains(&b) {
                    out[a as usize].push(b);
                }
            }
        }
        Reach { comp, out }
    }

    /// Can a car on lane `from` drive onto lane `to`?
    fn lane_reaches(&self, from: LaneId, to: LaneId) -> bool {
        let (Some(&a), Some(&b)) = (self.comp.get(from as usize), self.comp.get(to as usize)) else { return true };
        if a == b {
            return true;
        }
        let mut seen = vec![false; self.out.len()];
        let mut q = vec![a];
        seen[a as usize] = true;
        while let Some(c) = q.pop() {
            for &d in &self.out[c as usize] {
                if d == b {
                    return true;
                }
                if !seen[d as usize] {
                    seen[d as usize] = true;
                    q.push(d);
                }
            }
        }
        false
    }
}

/// [`Reach`] for a network, rebuilt when its lanes or arrows change.
#[derive(Default)]
pub(crate) struct ReachCache(std::sync::Mutex<Option<((u64, u64, usize), std::sync::Arc<Reach>)>>);

impl Clone for ReachCache {
    fn clone(&self) -> Self {
        ReachCache::default()
    }
}

impl std::fmt::Debug for ReachCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReachCache")
    }
}

impl LaneNetwork {
    fn reach(&self) -> std::sync::Arc<Reach> {
        let stamp = (self.version, self.arrows_version, self.lanes.len());
        let Ok(mut m) = self.reach.0.lock() else { return Default::default() };
        if let Some((s, r)) = m.as_ref() {
            if *s == stamp {
                return r.clone();
            }
        }
        let r = std::sync::Arc::new(Reach::build(self));
        *m = Some((stamp, r.clone()));
        r
    }

    /// [r23-fix] Can a car on some lane of `from` drive to some lane of
    /// `to`, following one-way streets and turn arrows? (Street networks
    /// joined at their nodes may still not be: a one-way slip road out.)
    /// True when either has no lanes (nothing to say).
    pub fn may_reach(&self, from: SegmentId, to: SegmentId) -> bool {
        let (Some(a), Some(b)) = (self.segment_lanes.get(&from), self.segment_lanes.get(&to)) else { return true };
        if a.is_empty() || b.is_empty() {
            return true;
        }
        let r = self.reach();
        a.iter().any(|&x| b.iter().any(|&y| r.lane_reaches(x, y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roads::RoadNetwork;
    use glam::Vec2;

    #[test]
    fn a_one_way_street_reaches_only_downstream() {
        // A one-way street east into a two-way street running north.
        let mut roads = RoadNetwork::default();
        let one_way = roads.add_polyline(&[Vec2::new(0.0, 0.0), Vec2::new(200.0, 0.0)], 1, 0);
        let two_way = roads.add_polyline(&[Vec2::new(200.0, 0.0), Vec2::new(200.0, 200.0)], 1, 1);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let (ow, tw) = (one_way[0], two_way[0]);
        assert!(net.may_reach(ow, tw), "downstream");
        assert!(!net.may_reach(tw, ow), "against the one-way");
        assert!(net.may_reach(tw, tw));
    }
}
