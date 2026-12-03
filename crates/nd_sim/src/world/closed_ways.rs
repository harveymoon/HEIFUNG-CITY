//! [r26-movebugs] (PT31-22) Walkers and riders off ways that closed to them.
//!
//! A walker's or rider's trip is a list of points planned when they set
//! off. When a way they were going along closes to them (a street tunnel
//! set to Cars only, a street made a highway, a lot path built over), the
//! walk graph is laid again without it, but their planned points stayed:
//! on Harvey's DC2 (day 53) people kept walking and riding the line of a
//! tunnel he had just set to Cars only, over the ground and through the
//! buildings above it (the height lookups no longer found the tunnel, so
//! they were drawn and wore a trail on the surface). Whenever the walk
//! graph is laid again (any road, road-use or lot change, and on load),
//! everyone out on foot or on a bike whose rest of the way uses a way now
//! closed to them is sent on by an open way; anyone down in a closed tunnel
//! comes out at its nearest portal first.

use super::*;
use crate::citizens::TravelMode;
use std::collections::{HashMap, HashSet};

/// How far (m) a walk node may have moved in a rebuild and still be the
/// same node.
const MATCH: f32 = 0.5;

/// Nodes visited at most looking for a tunnel's portal.
const PORTAL_SEARCH: usize = 4000;

fn key(p: Vec2) -> (u32, u32) {
    (p.x.to_bits(), p.y.to_bits())
}

fn dir_of(a: Vec2, b: Vec2) -> Option<Vec2> {
    let d = b - a;
    (d.length() > 0.5).then(|| d.normalize())
}

impl World {
    /// The street closed to walkers and riders (a Cars-only tunnel or
    /// street, a highway or ramp) that someone at `p` going `dir` is going
    /// along, with no open way (a pavement, a path, a Mixed street) running
    /// the same way there.
    pub(in crate::world) fn closed_way_along(&self, p: Vec2, dir: Option<Vec2>) -> Option<SegmentId> {
        let mut closed: Option<(f32, SegmentId)> = None;
        let near = self.roads.segments_near(p, 16.0);
        for &sid in &near {
            let s = self.roads.segment(sid);
            if !s.is_street() || s.walkable() {
                continue;
            }
            let (a, b) = self.roads.segment_points(sid);
            if dir.is_some_and(|d| d.dot((b - a).normalize_or_zero()).abs() < 0.9) {
                continue;
            }
            let d = crate::geom::project_on_segment(p, a, b).1.distance(p);
            // On its carriageway (a rider's line is on the shoulder, a
            // pavement's would be just outside).
            if d <= s.half_width() + crate::zoning::SIDEWALK + 0.5 && closed.is_none_or(|(bd, _)| d < bd) {
                closed = Some((d, sid));
            }
        }
        let (_, sid) = closed?;
        let open_here = near.iter().any(|&o| {
            let s = self.roads.segment(o);
            if s.is_rail() || !s.walkable() {
                return false;
            }
            let (a, b) = self.roads.segment_points(o);
            if dir.is_some_and(|d| d.dot((b - a).normalize_or_zero()).abs() < 0.7) {
                return false;
            }
            let reach = s.half_width() + if s.is_street() { crate::zoning::SIDEWALK } else { 0.0 } + 1.0;
            crate::geom::project_on_segment(p, a, b).1.distance(p) <= reach
        });
        (!open_here).then_some(sid)
    }

    /// Where someone down in the tunnel `sid` near `pos` comes up: the
    /// nearest portal along the bore (a node where it meets a way at the
    /// surface), on the walk graph's nearest node there.
    pub(in crate::world) fn tunnel_portal(&self, sid: SegmentId, pos: Vec2) -> Option<Vec2> {
        let s = self.roads.segment(sid);
        let mut stack: Vec<(NodeId, f32)> = vec![(s.a, pos.distance(self.roads.node(s.a).pos)), (s.b, pos.distance(self.roads.node(s.b).pos))];
        let mut best: HashMap<NodeId, f32> = HashMap::new();
        let mut portal: Option<(f32, NodeId)> = None;
        let mut steps = 0;
        while let Some((n, d)) = stack.pop() {
            steps += 1;
            if steps > PORTAL_SEARCH {
                break;
            }
            if best.get(&n).is_some_and(|&b| b <= d) {
                continue;
            }
            best.insert(n, d);
            let node = self.roads.node(n);
            let mut up = node.level > -1.0;
            for (m, sg) in self.roads.neighbors(n) {
                let g = self.roads.segment(sg);
                if g.is_rail() {
                    continue;
                }
                if !g.tunnel {
                    up = true;
                    continue;
                }
                stack.push((m, d + node.pos.distance(self.roads.node(m).pos)));
            }
            if up && portal.is_none_or(|(pd, pn)| d < pd || (d == pd && n < pn)) {
                portal = Some((d, n));
            }
        }
        let (_, n) = portal?;
        let at = self.roads.node(n).pos;
        let w = self.walk.nearest(at, 60.0).map(|i| self.walk.nodes[i as usize].pos);
        Some(w.unwrap_or_else(|| self.kerbside(at)))
    }

    /// Everyone out on foot or riding whose way on uses a way now closed to
    /// them is sent on by an open one (see the module notes). `old` is the
    /// walk graph before this rebuild (empty on load): a walker's leg
    /// between two of its nodes that is no longer an edge (a lot path built
    /// over, a pavement gone with its street) counts as closed too.
    /// Returns how many were sent on.
    pub(in crate::world) fn reroute_off_closed_ways(&mut self, old: &crate::walk::WalkGraph) -> usize {
        crate::prof_scope!("reroute_off_closed_ways");
        let old_nodes: HashSet<(u32, u32)> = old.nodes.iter().map(|n| key(n.pos)).collect();
        // The new graph's nodes by a coarse cell: a node laid again a hair
        // off where it was (the roads re-laid elsewhere) is the same node.
        let cell = |p: Vec2| ((p.x / MATCH).floor() as i32, (p.y / MATCH).floor() as i32);
        let mut new_at: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        if !old_nodes.is_empty() {
            for (i, n) in self.walk.nodes.iter().enumerate() {
                new_at.entry(cell(n.pos)).or_default().push(i as u32);
            }
        }
        let near = |p: Vec2| -> Vec<u32> {
            let (cx, cy) = cell(p);
            let mut v = Vec::new();
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if let Some(l) = new_at.get(&(cx + dx, cy + dy)) {
                        v.extend(l.iter().copied().filter(|&i| self.walk.nodes[i as usize].pos.distance(p) <= MATCH));
                    }
                }
            }
            v
        };
        // Still a way along the graph from p to q: an edge, or edges through
        // nodes laid on its line (a pavement split by a new crossing, or
        // running on past where q was).
        let edge = |p: Vec2, q: Vec2| -> bool {
            let to = near(q);
            let len = p.distance(q);
            if len < 1e-3 {
                return true;
            }
            let u = (q - p) / len;
            let along = |x: Vec2| (x - p).dot(u);
            let off = |x: Vec2| (x - p - u * along(x)).length();
            near(p).into_iter().any(|a| {
                let mut at = a;
                for _ in 0..32 {
                    let here = along(self.walk.nodes[at as usize].pos);
                    if to.contains(&at) || here >= len - MATCH {
                        return true;
                    }
                    let next = self.walk.adj[at as usize].iter().map(|e| e.to).filter(|&n| {
                        let np = self.walk.nodes[n as usize].pos;
                        off(np) <= MATCH && along(np) > here + 1e-3
                    }).min_by(|&x, &y| along(self.walk.nodes[x as usize].pos).total_cmp(&along(self.walk.nodes[y as usize].pos)).then(x.cmp(&y)));
                    match next {
                        Some(n) => at = n,
                        None => return false,
                    }
                }
                false
            })
        };
        // (who, the closed tunnel they are down in now)
        let mut todo: Vec<(CitizenId, Option<SegmentId>)> = Vec::new();
        for (id, c) in self.citizens.iter() {
            if c.inside.is_some() || !matches!(c.mode, TravelMode::Walk | TravelMode::Bike) {
                continue;
            }
            let Activity::Traveling { path, idx, .. } = &c.activity else { continue };
            if *idx >= path.len() {
                continue;
            }
            let from = if *idx > 0 { path[*idx - 1] } else { c.pos };
            // Up on a footbridge's stairs or deck nothing below is in the way.
            let here = if self.leg_raised(from, path[*idx]) { None } else { self.closed_way_along(c.pos, dir_of(from, path[*idx])) };
            if let Some(sid) = here {
                todo.push((id, self.roads.segment(sid).tunnel.then_some(sid)));
                continue;
            }
            let walker = c.mode == TravelMode::Walk;
            let broken = (*idx + 1..path.len()).any(|j| {
                let (p, q) = (path[j - 1], path[j]);
                if walker && !old_nodes.is_empty() && old_nodes.contains(&key(p)) && old_nodes.contains(&key(q)) && !edge(p, q) {
                    return true;
                }
                !self.leg_raised(p, q) && self.closed_way_along(p.lerp(q, 0.5), dir_of(p, q)).is_some()
            });
            if broken {
                todo.push((id, None));
            }
        }
        let n = todo.len();
        for (id, bore) in todo {
            self.send_on_by_open_ways(id, bore);
        }
        self.peds.closed_way_reroutes_total += n as u64;
        n
    }

    /// Plan the rest of this walk or ride again from where they are (from
    /// the tunnel's portal if they are down in the closed bore `bore`);
    /// with no open way to where they were going, they stop and decide
    /// again.
    fn send_on_by_open_ways(&mut self, id: CitizenId, bore: Option<SegmentId>) {
        let Some(c) = self.citizens.get(id) else { return };
        let Activity::Traveling { path, .. } = &c.activity else { return };
        let Some(&dest) = path.last() else { return };
        let mode = c.mode;
        let mut pos = c.pos;
        if let Some(p) = bore.and_then(|sid| self.tunnel_portal(sid, pos)) {
            pos = p;
        }
        let route: Option<Vec<Vec2>> = match mode {
            // From the node they are at (down in a tunnel still open to
            // them, too: `route` snaps only to nodes at the surface).
            TravelMode::Walk => self.walk_on_from(pos, dest).or_else(|| self.walk.route(pos, dest).map(|(p, _)| p)).map(|mut pts| {
                if pts.last().is_none_or(|p| p.distance(dest) > 1e-3) {
                    pts.push(dest);
                }
                pts
            }),
            _ => self.ride_route(pos, dest),
        };
        self.peds.walkers.remove(&id);
        let Some(route) = route.filter(|r| !r.is_empty()) else {
            self.strand_driver(id, pos);
            return;
        };
        let c = &mut self.citizens[id];
        c.pos = pos;
        c.prev_pos = pos;
        if let Activity::Traveling { path, idx, .. } = &mut c.activity {
            *path = route;
            *idx = 0;
        }
    }

    /// A walk on from the walk node nearest `pos` (at any level), to `dest`.
    fn walk_on_from(&self, pos: Vec2, dest: Vec2) -> Option<Vec<Vec2>> {
        let r = Vec2::splat(30.0);
        let from = self.walk.nodes_in_box(pos - r, pos + r).into_iter().min_by(|&a, &b| self.walk.nodes[a as usize].pos.distance(pos).total_cmp(&self.walk.nodes[b as usize].pos.distance(pos)).then(a.cmp(&b)))?;
        let to = self.walk.snap_end(dest)?;
        let nodes = self.walk.route_nodes(from, to)?;
        Some(nodes.iter().map(|&i| self.walk.nodes[i as usize].pos).collect())
    }

    /// A ride from `from` to `to` by the streets a bike may use, laid as a
    /// trip's ride is (`walk_or_ride`).
    fn ride_route(&self, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
        let open = |s: &crate::roads::Segment| s.is_street() && s.walkable();
        let a = self.roads.nearest_where(from, open).map(|(sid, t, _)| self.roads.nearest_endpoint(sid, t))?;
        let b = self.roads.nearest_where(to, open).map(|(sid, t, _)| self.roads.nearest_endpoint(sid, t))?;
        let nodes = self.roads.bike_path(a, b)?;
        let mut path = self.route_path(&nodes, TravelMode::Bike);
        Self::trim_route_ends(&mut path, from, to);
        path.push(to);
        self.bike_over_footbridges(&mut path);
        Some(path)
    }
}
