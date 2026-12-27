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
//! closed to them is sent on by an open way; anyone who was down in a
//! tunnel that closed (on the walk graph as it was) comes out at its
//! nearest portal first (or, the portal over `PORTAL_JUMP` away, at the
//! nearest walk node at the surface), and anyone at the surface goes on from where they
//! stand (review: riders at street corners over a Cars-only tunnel were
//! taken for riders in it and moved 115-234 m to its portal on every load
//! of DC2). Counted in `Pedestrians::closed_way_reroutes_total`; the latest
//! moves are kept in `Pedestrians::closed_way_moves` for the probe
//! (`examples/r26_movebugs_probe.rs`).

use super::*;
use crate::citizens::TravelMode;
use std::collections::{HashMap, HashSet};

/// How far (m) a walk node may have moved in a rebuild and still be the
/// same node.
const MATCH: f32 = 0.5;

/// Nodes visited at most looking for a tunnel's portal.
const PORTAL_SEARCH: usize = 4000;

/// The farthest (m) someone down in a bore that closed is moved to its
/// portal; with the portal further (on DC2 riders in the tunnel at (317,
/// 21) were moved up to 380 m), they come up at the nearest walk node at
/// the surface instead, if one is this near.
const PORTAL_JUMP: f32 = 60.0;

/// How near (m) a walkway must be to a tunnel's end for people to come out
/// there.
const PORTAL_WALKWAY: f32 = 60.0;

/// A leg shorter than this (m) has no direction worth testing: a step
/// round a corner or onto the road. On DC2 a rider on a 2 m leg at a
/// street corner above a highway tunnel was taken for one riding along
/// the bore (the street ran across it) and moved 125 m to its portal.
const SHORT_LEG: f32 = 6.0;

/// The walk graph's nodes by a coarse cell, to match a point of someone's
/// path to the node it was laid on (a node laid again a hair off where it
/// was, as the roads are laid again, is the same node) and to test a leg
/// between two of them against the graph.
pub struct NodeCells(Cells<u32>, std::sync::OnceLock<Cells<(u32, u32)>>);

/// What lies in each cell (only ever looked up, never gone through).
type Cells<T> = HashMap<(i32, i32), Vec<T>, crate::hash::BuildFast>;

/// Cell size (m) of the closed streets' cells (`reroute_off_closed_ways`).
const CLOSED_CELL: f32 = 32.0;

/// Where someone sent on sets off, and their way: its points, and which of them they make for
/// first. No way: they stop and decide again.
type WayOn = (Vec2, Option<(Vec<Vec2>, usize)>);

/// Someone to send on.
struct OffWay {
    id: CitizenId,
    /// The closed way they are on now.
    way: Option<SegmentId>,
    /// Their leg or the closed leg ahead, and whether that one is off the new graph.
    leg: (Vec2, Vec2),
    edge_gone: bool,
    /// [r47-cross] The leg they are on, where that is still a way of the walk graph.
    on: Option<(Vec2, Vec2)>,
}

/// [r38-edit] What `World::walkers_on_closed_ways` found.
pub(in crate::world) struct OffWays {
    todo: Vec<OffWay>,
    old_cells: NodeCells,
}

/// [r38-edit] Threads the walkers and riders are judged on at most.
const SCAN_THREADS: usize = 12;

/// Cell size (m) of the edge index.
const EDGE_CELL: f32 = 16.0;

impl NodeCells {
    fn cell(p: Vec2) -> (i32, i32) {
        ((p.x / MATCH).floor() as i32, (p.y / MATCH).floor() as i32)
    }

    pub fn new(walk: &crate::walk::WalkGraph) -> Self {
        let mut at: Cells<u32> = Cells::default();
        for (i, n) in walk.nodes.iter().enumerate() {
            at.entry(Self::cell(n.pos)).or_default().push(i as u32);
        }
        NodeCells(at, std::sync::OnceLock::new())
    }

    /// Every edge, in each cell its box touches (laid the first time it is
    /// wanted).
    fn edges(&self, walk: &crate::walk::WalkGraph) -> &Cells<(u32, u32)> {
        self.1.get_or_init(|| Self::edge_cells(walk))
    }

    fn edge_cells(walk: &crate::walk::WalkGraph) -> Cells<(u32, u32)> {
        let mut edges: Cells<(u32, u32)> = Cells::default();
        let ec = |v: f32| (v / EDGE_CELL).floor() as i32;
        for (i, adj) in walk.adj.iter().enumerate() {
            for e in adj {
                let (a, b) = (walk.nodes[i].pos, walk.nodes[e.to as usize].pos);
                let (lo, hi) = (a.min(b), a.max(b));
                for x in ec(lo.x)..=ec(hi.x) {
                    for y in ec(lo.y)..=ec(hi.y) {
                        edges.entry((x, y)).or_default().push((i as u32, e.to));
                    }
                }
            }
        }
        edges
    }

    /// Is there an edge below ground (a walkway in a bore) within `reach`
    /// of `p`?
    fn bore_edge_near(&self, walk: &crate::walk::WalkGraph, p: Vec2, reach: f32) -> bool {
        let ec = |v: f32| (v / EDGE_CELL).floor() as i32;
        for x in ec(p.x - reach)..=ec(p.x + reach) {
            for y in ec(p.y - reach)..=ec(p.y + reach) {
                let Some(l) = self.edges(walk).get(&(x, y)) else { continue };
                if l.iter().any(|&(a, b)| {
                    let (na, nb) = (&walk.nodes[a as usize], &walk.nodes[b as usize]);
                    (na.level < 0.0 || nb.level < 0.0) && crate::geom::project_on_segment(p, na.pos, nb.pos).1.distance(p) <= reach
                }) {
                    return true;
                }
            }
        }
        false
    }

    /// Is `p` on an edge of the graph running along `u` (within `MATCH`)?
    fn on_edge_along(&self, walk: &crate::walk::WalkGraph, p: Vec2, u: Vec2) -> bool {
        let c = ((p.x / EDGE_CELL).floor() as i32, (p.y / EDGE_CELL).floor() as i32);
        self.edges(walk).get(&c).is_some_and(|l| {
            l.iter().any(|&(a, b)| {
                let (a, b) = (walk.nodes[a as usize].pos, walk.nodes[b as usize].pos);
                (b - a).normalize_or_zero().dot(u).abs() > 0.99 && crate::geom::project_on_segment(p, a, b).1.distance(p) <= MATCH
            })
        })
    }

    /// The nodes within `MATCH` of `p`.
    pub fn near(&self, walk: &crate::walk::WalkGraph, p: Vec2) -> Vec<u32> {
        let (cx, cy) = Self::cell(p);
        let mut v = Vec::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(l) = self.0.get(&(cx + dx, cy + dy)) {
                    v.extend(l.iter().copied().filter(|&i| walk.nodes[i as usize].pos.distance(p) <= MATCH));
                }
            }
        }
        v
    }

    /// Still a way along the graph from p to q: an edge, or edges through
    /// nodes laid on its line (a pavement split by a new crossing, or
    /// running on past where q was). A short search, not a greedy walk:
    /// the nearest node on the line may be a dead end (a stop's or a
    /// crossing's node beside it) while the edge to q runs straight on;
    /// the greedy walk took 1,600 walkers on DC2 for being off the graph
    /// at every load.
    pub fn joined(&self, walk: &crate::walk::WalkGraph, p: Vec2, q: Vec2) -> bool {
        let len = p.distance(q);
        if len < 1e-3 {
            return true;
        }
        let to = self.near(walk, q);
        let u = (q - p) / len;
        let from = self.near(walk, p);
        // An end no longer a node (the pavement laid again with its nodes
        // elsewhere along it): still a way if edges run along the leg at
        // both ends and halfway.
        if from.is_empty() || to.is_empty() {
            return [p, p.lerp(q, 0.5), q].iter().all(|&x| self.on_edge_along(walk, x, u));
        }
        let along = |x: Vec2| (x - p).dot(u);
        let off = |x: Vec2| (x - p - u * along(x)).length();
        let mut stack = from;
        let mut seen: HashSet<u32> = HashSet::new();
        while let Some(at) = stack.pop() {
            if !seen.insert(at) || seen.len() > 48 {
                continue;
            }
            let here = along(walk.nodes[at as usize].pos);
            if to.contains(&at) || here >= len - MATCH {
                return true;
            }
            for e in &walk.adj[at as usize] {
                if to.contains(&e.to) {
                    return true;
                }
                let np = walk.nodes[e.to as usize].pos;
                if off(np) <= MATCH && along(np) > here + 1e-3 {
                    stack.push(e.to);
                }
            }
        }
        false
    }
}

#[cfg(any(test, feature = "probes"))]
thread_local! {
    /// [r32-edit] Tests and probes: judge every walker, as before the
    /// changed area (`walk_changes`), to compare with.
    pub(in crate::world) static FULL_REROUTE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(feature = "probes")]
impl World {
    /// [r32-edit] Probes: judge every walker after a road change (`on`),
    /// as before the changed area, to compare with.
    pub fn probe_full_reroute(on: bool) {
        FULL_REROUTE.with(|f| f.set(on));
    }
}

/// [r32-edit] (Step 6.3) Side of a cell of the walk graph's changed area.
const WALK_DIFF_CELL: f32 = 16.0;

/// [r32-edit] (Step 6.3) Where the walk graph changed from `old` to `new`:
/// the cells (`WALK_DIFF_CELL`) whose nodes differ in place, level, deck or
/// edges (to where, of what kind). None when there is no old graph (a
/// load): everywhere. A leg whose box meets no such cell, and no ground the
/// road works touched, is judged on the new graph exactly as on the old.
pub(in crate::world) fn walk_changes(old: &crate::walk::WalkGraph, new: &crate::walk::WalkGraph) -> Option<HashSet<(i32, i32)>> {
    if old.nodes.is_empty() {
        return None;
    }
    let cell = |p: Vec2| ((p.x / WALK_DIFF_CELL).floor() as i32, (p.y / WALK_DIFF_CELL).floor() as i32);
    let sums = |g: &crate::walk::WalkGraph| {
        let mut m: HashMap<(i32, i32), (u64, u32), crate::hash::BuildFast> = HashMap::default();
        for (i, n) in g.nodes.iter().enumerate() {
            let mut h = crate::hash::FNV_OFFSET;
            let mut eat = |v: u64| {
                h ^= v;
                h = h.wrapping_mul(crate::hash::FNV_PRIME);
            };
            eat(n.pos.x.to_bits() as u64);
            eat(n.pos.y.to_bits() as u64);
            eat(n.level.to_bits() as u64 | (n.deck as u64) << 32 | (n.lifted as u64) << 33);
            let mut edges: Vec<(u32, u32, u8)> = g.adj[i].iter().map(|e| {
                let q = g.nodes[e.to as usize].pos;
                (q.x.to_bits(), q.y.to_bits(), e.interior as u8 | (e.park as u8) << 1 | ((e.cross != crate::walk::NO_CROSSING) as u8) << 2 | (e.raised as u8) << 3 | (e.gate as u8) << 4)
            }).collect();
            edges.sort_unstable();
            for (x, y, f) in edges {
                eat(x as u64 | (y as u64) << 32);
                eat(f as u64);
            }
            let e = m.entry(cell(n.pos)).or_default();
            e.0 = e.0.wrapping_add(h);
            e.1 += 1;
        }
        m
    };
    // [r33-edit] The two graphs summed side by side.
    let (a, b) = std::thread::scope(|s| {
        let a = s.spawn(crate::par::survivable(|| sums(old)));
        let b = sums(new);
        (a.join().unwrap_or_else(|_| sums(old)), b)
    });
    let mut out: HashSet<(i32, i32)> = HashSet::new();
    for (c, v) in &a {
        if b.get(c) != Some(v) {
            out.insert(*c);
        }
    }
    for c in b.keys() {
        if !a.contains_key(c) {
            out.insert(*c);
        }
    }
    Some(out)
}

fn dir_of(a: Vec2, b: Vec2) -> Option<Vec2> {
    let d = b - a;
    (d.length() > SHORT_LEG).then(|| d.normalize())
}

impl World {
    /// The street closed to walkers and riders (a Cars-only tunnel or
    /// street, a highway or ramp: all street-kind ways, `is_street`) that
    /// someone at `p` going `dir` is going along, with no open way (a
    /// pavement, a path, a Mixed street) running the same way there. With
    /// no direction (a short leg), any closed street there, and any open
    /// way there clears them.
    ///
    /// [r33-edit] `at_surface` (`leg_at_surface`): the leg runs up on the
    /// ground, so a closed tunnel under it is not its way (a highway tunnel
    /// reaches 19 m to either side of its line: every walk and ride over
    /// one was sent on again at every rebuild, the same route planned
    /// afresh).
    pub(in crate::world) fn closed_way_along(&self, p: Vec2, dir: Option<Vec2>, at_surface: bool) -> Option<SegmentId> {
        let mut closed: Option<(f32, SegmentId)> = None;
        let near = self.roads.segments_near(p, 16.0);
        for &sid in &near {
            let s = self.roads.segment(sid);
            if !s.is_street() || s.walkable() || (at_surface && s.tunnel) {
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

    /// [r33-edit] Whether a leg from `p` to `q` runs up on the ground: a
    /// walker's ends are not below it on the walk graph as it is or as it
    /// was (`old`; a door or where they stand is not a node, and is up); a
    /// rider's ends and the middle of their leg each have an open way
    /// beside them that is not in a tunnel ([r38-edit] the middle too: a
    /// bore laid in one piece is ridden in one leg from portal to portal, with
    /// a street at both ends). Someone down in a bore that closed has a leg
    /// below (between its walkways' nodes, or along the bore away from the
    /// streets).
    fn leg_at_surface(&self, old: &crate::walk::WalkGraph, p: Vec2, q: Vec2, bike: bool) -> bool {
        if !bike {
            return [p, q].iter().all(|&x| self.walk.level_at_node(x) >= 0.0 && old.level_at_node(x) >= 0.0);
        }
        [p, p.lerp(q, 0.5), q].iter().all(|&x| {
            self.roads.segments_near(x, 16.0).into_iter().any(|o| {
                let s = self.roads.segment(o);
                if s.is_rail() || !s.walkable() || s.tunnel {
                    return false;
                }
                let (a, b) = self.roads.segment_points(o);
                let reach = s.half_width() + if s.is_street() { crate::zoning::SIDEWALK } else { 0.0 } + 1.0;
                crate::geom::project_on_segment(x, a, b).1.distance(x) <= reach
            })
        })
    }

    /// Where someone down in the tunnel `sid` near `pos` comes up: the
    /// nearest place along the bore where the walkways are in reach, on the
    /// walk graph's nearest node there.
    ///
    /// [r42-hkbugs] (B15) Along the open cuttings down to the bore too:
    /// they close with it, and are no tunnel. The joint at the foot of one,
    /// 19 m down and 100 m from any walkway, was taken for the portal, and
    /// 51 people stood on two such points under Hong Kong's harbor for days.
    pub(in crate::world) fn tunnel_portal(&self, sid: SegmentId, pos: Vec2) -> Option<Vec2> {
        let s = self.roads.segment(sid);
        let mut stack: Vec<(NodeId, f32)> = vec![(s.a, pos.distance(self.roads.node(s.a).pos)), (s.b, pos.distance(self.roads.node(s.b).pos))];
        let mut best: HashMap<NodeId, f32> = HashMap::new();
        let mut portal: Option<(f32, NodeId, Vec2)> = None;
        let mut steps = 0;
        while let Some((n, d)) = stack.pop() {
            steps += 1;
            if steps > PORTAL_SEARCH {
                break;
            }
            if best.get(&n).is_some_and(|&b| b <= d) || portal.is_some_and(|(pd, ..)| d > pd) {
                continue;
            }
            best.insert(n, d);
            let node = self.roads.node(n);
            let closed: Vec<(NodeId, bool)> = self
                .roads
                .neighbors(n)
                .filter(|(_, g)| {
                    let g = self.roads.segment(*g);
                    g.is_street() && !g.walkable()
                })
                .map(|(m, g)| (m, self.roads.segment(g).tunnel))
                .collect();
            // Up where the ground is, or a way that is no bore leaves.
            let up = node.level > -1.0 || closed.len() < node.segments.len() || closed.iter().any(|c| !c.1);
            let out = up.then(|| self.walk.nearest(node.pos, PORTAL_WALKWAY)).flatten().map(|i| self.walk.nodes[i as usize].pos);
            if let Some(w) = out {
                if portal.is_none_or(|(pd, pn, _)| d < pd || (d == pd && n < pn)) {
                    portal = Some((d, n, w));
                }
                continue;
            }
            for (m, _) in closed {
                stack.push((m, d + node.pos.distance(self.roads.node(m).pos)));
            }
        }
        portal.map(|(.., w)| w)
    }

    /// [r38-edit] Who `reroute_off_closed_ways` sends on: everyone out on
    /// foot or by bike whose way is closed or gone, now that `old` is the
    /// walk graph as it was. Nothing changes.
    pub(in crate::world) fn walkers_on_closed_ways(&self, old: &crate::walk::WalkGraph) -> OffWays {
        crate::prof_scope!("cw.scan");
        // [r32-edit] (Step 6.3) Only someone with a leg where the walk graph
        // or the roads changed can be on a way that closed: the rest are
        // judged as at the rebuild before, which sent them on already.
        let (cells, (old_cells, walk_changed)) = crate::par::beside(
            || {
                let cells = NodeCells::new(&self.walk);
                cells.edges(&self.walk);
                cells
            },
            || crate::par::beside(|| NodeCells::new(old), || crate::prof!("cw.walk_diff", walk_changes(old, &self.walk))),
        );
        #[cfg(any(test, feature = "probes"))]
        let walk_changed = walk_changed.filter(|_| !FULL_REROUTE.with(|f| f.get()));
        let roads_diff = std::sync::Arc::clone(&self.roads.changed);
        let wc = |p: Vec2| ((p.x / WALK_DIFF_CELL).floor() as i32, (p.y / WALK_DIFF_CELL).floor() as i32);
        // [r33-edit] The box round everything that changed (the roads'
        // touched cells and the walk graph's changed cells, a metre out):
        // a small leg box outside it touches nothing, found without the
        // cell lookups (every leg ahead of everyone out was looked up).
        let changed_box: Option<(Vec2, Vec2)> = match (&walk_changed, roads_diff.everything) {
            (Some(cells), false) => {
                let mut b = roads_diff.bounds();
                for &(x, y) in cells {
                    let (lo, hi) = (Vec2::new(x as f32, y as f32) * WALK_DIFF_CELL - Vec2::splat(1.0), Vec2::new(x as f32 + 1.0, y as f32 + 1.0) * WALK_DIFF_CELL + Vec2::splat(1.0));
                    b = Some(b.map_or((lo, hi), |(a, c): (Vec2, Vec2)| (a.min(lo), c.max(hi))));
                }
                Some(b.unwrap_or((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN))))
            }
            _ => None,
        };
        let touched = |lo: Vec2, hi: Vec2| -> bool {
            let Some(cells) = &walk_changed else { return true };
            // (Only a box small enough that both lookups below look at its
            // cells: a bigger one counts as touched there.)
            if let Some((blo, bhi)) = changed_box {
                let small = hi.x - lo.x < 500.0 && hi.y - lo.y < 500.0;
                if small && (hi.x < blo.x || hi.y < blo.y || lo.x > bhi.x || lo.y > bhi.y) {
                    return false;
                }
            }
            if roads_diff.touches_box(lo, hi) {
                return true;
            }
            let (c0, c1) = (wc(lo - Vec2::splat(1.0)), wc(hi + Vec2::splat(1.0)));
            if (c1.0 as i64 - c0.0 as i64 + 1) * (c1.1 as i64 - c0.1 as i64 + 1) > 4096 {
                return true;
            }
            (c0.0..=c1.0).any(|x| (c0.1..=c1.1).any(|y| cells.contains(&(x, y))))
        };
        let key = |p: Vec2| (p.x.to_bits(), p.y.to_bits());
        let at_node = |p: Vec2| crate::prof!("cw.at_node", !cells.near(&self.walk, p).is_empty());
        let was_node = |p: Vec2| crate::prof!("cw.was_node", !old_cells.near(old, p).is_empty());
        // Where a street closed to walkers and riders runs (with its reach):
        // only a leg there can be along one (most legs of most trips are
        // nowhere near a highway or a Cars-only road).
        let mut closed_cells: HashSet<(i32, i32)> = HashSet::new();
        let cc = |v: f32| (v / CLOSED_CELL).floor() as i32;
        for (sid, s) in self.roads.alive_segments() {
            if !s.is_street() || s.walkable() {
                continue;
            }
            let (a, b) = self.roads.segment_points(sid);
            let r = s.half_width() + crate::zoning::SIDEWALK + 1.0;
            let (lo, hi) = (a.min(b) - Vec2::splat(r), a.max(b) + Vec2::splat(r));
            for x in cc(lo.x)..=cc(hi.x) {
                for y in cc(lo.y)..=cc(hi.y) {
                    closed_cells.insert((x, y));
                }
            }
        }
        let near_closed = |p: Vec2| closed_cells.contains(&(cc(p.x), cc(p.y)));
        // (who, the closed way they are on now, their leg or the closed
        // leg ahead, a leg ahead off the new graph)
        // [r38-edit] Judged on a few threads (each on their own: it reads
        // the world and changes nothing), in order.
        let this = self;
        let out: Vec<(CitizenId, &Citizen)> = this.citizens.iter().filter(|(_, c)| c.inside.is_none() && matches!(c.mode, TravelMode::Walk | TravelMode::Bike)).collect();
        let judge = |some: &[(CitizenId, &Citizen)]| {
        // (Walkers share legs: each tested once.)
        let joined: std::cell::RefCell<HashMap<((u32, u32), (u32, u32)), bool>> = Default::default();
        let edge = |p: Vec2, q: Vec2| crate::prof!("cw.edge", *joined.borrow_mut().entry((key(p), key(q))).or_insert_with(|| cells.joined(&this.walk, p, q)));
        let mut todo: Vec<OffWay> = Vec::new();
        for &(id, c) in some {
            let Activity::Traveling { path, idx, .. } = &c.activity else { continue };
            if *idx >= path.len() {
                continue;
            }
            let from = if *idx > 0 { path[*idx - 1] } else { c.pos };
            // [r32-edit] Nowhere near what changed: as they were.
            let near_works = [(c.pos, from), (c.pos, path[*idx]), (from, path[*idx])].into_iter().chain(path[*idx..].windows(2).map(|w| (w[0], w[1]))).any(|(p, q)| touched(p.min(q), p.max(q)));
            if !near_works {
                continue;
            }
            crate::prof!("cw.near_works", ());
            let walker = c.mode == TravelMode::Walk;
            // A walker's leg between two nodes of the new walk graph joined
            // there is open, whatever runs under it (a path through a lot
            // over a highway tunnel).
            let on_graph = |p: Vec2, q: Vec2| walker && at_node(p) && at_node(q) && edge(p, q);
            // Up on a footbridge's stairs or deck nothing below is in the way.
            let to = path[*idx];
            let here = if this.leg_raised(from, to) || on_graph(from, to) {
                None
            } else {
                // Where they are, and the rest of this leg.
                let mid = c.pos.lerp(to, 0.5);
                let up = || this.leg_at_surface(old, from, to, !walker);
                near_closed(c.pos).then(|| this.closed_way_along(c.pos, dir_of(from, to), up())).flatten().or_else(|| (c.pos.distance(to) > SHORT_LEG && near_closed(mid)).then(|| this.closed_way_along(mid, dir_of(from, to), up())).flatten())
            };
            if let Some(sid) = here {
                todo.push(OffWay { id, way: Some(sid), leg: (from, to), edge_gone: false, on: None });
                continue;
            }
            let mut edge_gone = false;
            // From the leg they are on (between two nodes of the old graph)
            // to the end.
            let broken = (*idx.max(&1)..path.len()).find(|&j| {
                let (p, q) = (path[j - 1], path[j]);
                // [r33-edit] A leg nowhere near what changed is as it was
                // (judged at the rebuild before, as a walker far off is).
                if j > *idx && !touched(p.min(q), p.max(q)) {
                    return false;
                }
                // A leg between two walk nodes, of this graph or the one
                // before (not the last leg, into the door), that the graph
                // no longer joins.
                if walker && j + 1 < path.len() && (at_node(p) || was_node(p)) && (at_node(q) || was_node(q)) && !edge(p, q) {
                    edge_gone = true;
                    return true;
                }
                j > *idx && near_closed(p.lerp(q, 0.5)) && !this.leg_raised(p, q) && !on_graph(p, q) && this.closed_way_along(p.lerp(q, 0.5), dir_of(p, q), this.leg_at_surface(old, p, q, !walker)).is_some()
            });
            if let Some(j) = broken {
                let on = (*idx > 0 && j > *idx && on_graph(from, to)).then_some((from, to));
                todo.push(OffWay { id, way: None, leg: (path[j - 1], path[j]), edge_gone, on });
            }
        }
        todo
        };
        let todo = crate::par::runs(&out, SCAN_THREADS, 128, judge);
        OffWays { todo, old_cells }
    }

    /// Everyone out on foot or riding whose way on uses a way now closed to
    /// them is sent on by an open one (see the module notes). A walker's
    /// leg between two walk nodes that the graph no longer joins (a lot
    /// path built over, a pavement gone with its street) counts as closed
    /// too. `old` is the walk graph before this rebuild (empty on load):
    /// who was down in a tunnel that closed.
    /// Returns how many were sent on.
    pub(in crate::world) fn reroute_off_closed_ways(&mut self, old: &crate::walk::WalkGraph, off: OffWays) -> usize {
        crate::prof_scope!("cw.send");
        let OffWays { todo, old_cells } = off;
        let n = todo.len();
        let version = self.walk.version;
        // [r38-edit] Each one's way on, again on a few threads, then taken in
        // order.
        let this = &*self;
        let ways = crate::par::each(&todo, SCAN_THREADS, |&OffWay { id, way, leg, on, .. }| {
            let (from, bike) = (this.citizens[id].pos, this.citizens[id].mode == TravelMode::Bike);
            // Down in the bore only if they were below ground on the walk
            // graph as it was (a walker's leg between nodes down there, or
            // a rider beside the walkways of a bore that was open): a
            // tunnel always closed to them (a highway's) they were never
            // drawn in, so they go on from where they are, at the surface.
            let bore = way.filter(|&sid| this.roads.segment(sid).tunnel && this.was_down_in(old, &old_cells, sid, from, leg, bike));
            // [r42-hkbugs] (B15) In an open cutting down to the bore, far
            // from every walkway now: they walk out along it.
            let out = way.filter(|_| bore.is_none() && this.walk.nearest(from, PORTAL_WALKWAY).is_none()).and_then(|sid| this.tunnel_portal(sid, from));
            let way_on = match out {
                Some(p) => this.open_way_on(id, None, p, None).map(|(_, rest)| (from, rest.map(|(r, _)| (std::iter::once(p).chain(r).collect(), 0)))),
                None => this.open_way_on(id, bore, from, on),
            };
            (way_on, out)
        });
        for (OffWay { id, way, leg, edge_gone, .. }, (way_on, out)) in todo.into_iter().zip(ways) {
            let (from, bike) = (self.citizens[id].pos, self.citizens[id].mode == TravelMode::Bike);
            let stopped = !self.go_on_by(id, way_on);
            // [r42-hkbugs] No way on from the end of the cutting either: the
            // trip is off, and they walk out bound for nowhere. With their
            // building still to go to they counted as there at the end of
            // it, and stood inside, 2 to 3 km over the harbor.
            if let (true, Some(p)) = (stopped, out) {
                self.make_for(id, p);
            }
            let to = self.citizens.get(id).map_or(from, |c| c.pos);
            self.peds.closed_way_moves.push(crate::pedestrians::ClosedWayMove { id, bike, from, to, leg, way, stopped, edge_gone, version });
        }
        let over = self.peds.closed_way_moves.len().saturating_sub(crate::pedestrians::CLOSED_WAY_MOVES_KEPT);
        self.peds.closed_way_moves.drain(..over);
        self.peds.closed_way_reroutes_total += n as u64;
        n
    }

    /// Was someone at `pos` on `leg` down in the tunnel `sid` on the walk
    /// graph `old` (the one before this rebuild)?
    fn was_down_in(&self, old: &crate::walk::WalkGraph, old_cells: &NodeCells, sid: SegmentId, pos: Vec2, leg: (Vec2, Vec2), bike: bool) -> bool {
        if old.nodes.is_empty() {
            return false;
        }
        if !bike {
            return old.level_at_node(leg.0) < 0.0 || old.level_at_node(leg.1) < 0.0;
        }
        // A rider beside the walkways of the bore (riders keep to the
        // carriageway, the walkways run along its sides).
        old_cells.bore_edge_near(old, pos, self.roads.segment(sid).half_width() + crate::zoning::SIDEWALK + 1.0)
    }

    /// The rest of this walk or ride planned again from where they are (from
    /// the tunnel's portal if they are down in the closed bore `bore`):
    /// where it sets off, and the way, None with no open way to where they
    /// were going. None for someone not on their way. `from`: where to plan
    /// it from; `on`: the leg they are on, if that is still open.
    fn open_way_on(&self, id: CitizenId, bore: Option<SegmentId>, from: Vec2, on: Option<(Vec2, Vec2)>) -> Option<WayOn> {
        let c = self.citizens.get(id)?;
        let Activity::Traveling { path, .. } = &c.activity else { return None };
        let &dest = path.last()?;
        let mode = c.mode;
        let mut pos = from;
        if let Some(sid) = bore {
            let portal = self.tunnel_portal(sid, pos).filter(|p| p.distance(pos) <= PORTAL_JUMP);
            let up = || self.walk.nearest(pos, PORTAL_JUMP).map(|i| self.walk.nodes[i as usize].pos);
            if let Some(p) = portal.or_else(up).or_else(|| self.tunnel_portal(sid, pos)) {
                pos = p;
            }
        }
        // Along the leg they are on, or from the node they are at (down in a tunnel still open to
        // them, too: `route` snaps only to nodes at the surface).
        let walk = || self.walk_on_from(pos, dest).or_else(|| self.walk.route(pos, dest).map(|(p, _)| p)).map(|r| (r, 0));
        let route = match mode {
            TravelMode::Walk => on.and_then(|leg| self.walk_on_along(leg, dest)).map(|r| (r, 1)).or_else(walk).map(|(mut pts, idx)| {
                if pts.last().is_none_or(|p| p.distance(dest) > 1e-3) {
                    pts.push(dest);
                }
                (pts, idx)
            }),
            _ => self.ride_route(pos, dest).map(|r| (r, 0)),
        };
        Some((pos, route.filter(|(r, _)| !r.is_empty())))
    }

    /// Send someone on by `way` (`open_way_on`); with none they stop and
    /// decide again. False when they stopped.
    fn go_on_by(&mut self, id: CitizenId, way: Option<WayOn>) -> bool {
        let Some((pos, route)) = way else { return false };
        self.peds.walkers.remove(&id);
        let Some((route, first)) = route else {
            self.strand_driver(id, pos);
            return false;
        };
        let c = &mut self.citizens[id];
        c.pos = pos;
        c.prev_pos = pos;
        if let Activity::Traveling { path, idx, .. } = &mut c.activity {
            *path = route;
            *idx = first;
        }
        true
    }

    /// [r47-cross] A walk on to `dest` for someone on the leg `a`..`b`, which is still open: on
    /// along it and from its end, or back along it, where the way from there leads back. That leg
    /// comes first, from the point they leave behind. (They went on from the node nearest to them,
    /// if need be over the road, and in the middle of a long tunnel, with none in reach, from one
    /// on the street overhead or not at all.) `None` where it is no longer in one piece.
    fn walk_on_along(&self, (a, b): (Vec2, Vec2), dest: Vec2) -> Option<Vec<Vec2>> {
        let walk = &self.walk;
        let at = |p: Vec2| walk.nodes_in_box(p - Vec2::splat(MATCH), p + Vec2::splat(MATCH));
        let ends = at(b);
        let (from, to) = at(a).into_iter().find_map(|x| walk.adj[x as usize].iter().map(|e| e.to).find(|y| ends.contains(y)).map(|y| (x, y)))?;
        let mut nodes = walk.route_nodes(to, walk.snap_end(dest)?)?;
        if nodes.get(1) != Some(&from) {
            nodes.insert(0, from);
        }
        Some(nodes.into_iter().map(|i| walk.nodes[i as usize].pos).collect())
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
    pub(in crate::world) fn ride_route(&self, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
        let open = |s: &crate::roads::Segment| s.is_street() && s.walkable();
        let a = self.roads.nearest_where(from, open).map(|(sid, t, _)| self.roads.nearest_endpoint(sid, t))?;
        let b = self.roads.nearest_where(to, open).map(|(sid, t, _)| self.roads.nearest_endpoint(sid, t))?;
        let nodes = self.roads.bike_path(a, b)?;
        self.street_path(&nodes, TravelMode::Bike, from, to)
    }
}
