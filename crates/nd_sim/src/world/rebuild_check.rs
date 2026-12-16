//! [r33-edit] (refactor Step 6.3) Tests and probes: what an implement
//! rebuilt only where the works touched, against the same things rebuilt
//! whole from the same roads and lots.

use super::*;

/// How far the incrementally regraded ground may be from the ground graded
/// whole, metres: the whole grading stops a step at 0.1 mm, and a bound far
/// behind the land is not followed (`REGRADE_REACH`).
pub const GROUND_TOLERANCE: f32 = 0.01;

impl World {
    /// [r33-edit] Rebuild on a copy of this world, whole, what follows the
    /// roads (the ground and road heights, the lanes, the walk graph and its
    /// crossings, the kerbs, the bus stops) and list every way the copy
    /// differs from this world as it stands: empty when the incremental
    /// rebuilds of the last implement gave exactly the whole ones (the
    /// ground within `GROUND_TOLERANCE`).
    pub fn incremental_vs_full(&self) -> Vec<String> {
        let mut full = self.exact_copy();
        let was = crate::roads::set_full_rebuild(true);
        full.rebuild_ground();
        full.traffic.rebuild(&full.roads);
        full.build_walk_graph();
        full.refresh_kerbs();
        // [r38-edit] Snapped again, every bus stop is where it is.
        full.resnap_bus_stops();
        crate::roads::set_full_rebuild(was);
        let mut out = Vec::new();
        // Road heights by node.
        let z_gap = self.road_z.iter().zip(&full.road_z).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        if self.road_z.len() != full.road_z.len() || z_gap > 0.0 {
            out.push(format!("road heights: {} vs {} nodes, largest gap {z_gap} m", self.road_z.len(), full.road_z.len()));
        }
        match self.ground.gap_to(&full.ground, GROUND_TOLERANCE) {
            None => out.push("ground: another raster".into()),
            Some((worst, over, fixes, same)) => {
                if over > 0 || fixes > 0 || !same {
                    out.push(format!("ground: {over} cells off by more than {GROUND_TOLERANCE} m (largest {worst:.4} m), {fixes} held otherwise, pads/decks/walls the same: {same}"));
                }
            }
        }
        // Lanes, as their geometry and links.
        let lanes = |w: &World| {
            let mut v: Vec<(Vec<(u32, u32)>, u32, Vec<(u32, u32)>)> = w
                .traffic
                .net
                .lanes
                .iter()
                .map(|l| {
                    let pts = l.points.iter().map(|p| (p.x.to_bits(), p.y.to_bits())).collect();
                    let next = l.next.iter().filter_map(|&n| w.traffic.net.lanes.get(n as usize)).filter_map(|n| n.points.first()).map(|p| (p.x.to_bits(), p.y.to_bits())).collect();
                    (pts, l.length.to_bits(), next)
                })
                .collect();
            v.sort_unstable();
            v
        };
        let (la, lb) = (lanes(self), lanes(&full));
        if la != lb {
            let diff = la.iter().filter(|x| lb.binary_search(x).is_err()).count() + lb.iter().filter(|x| la.binary_search(x).is_err()).count();
            out.push(format!("lanes: {} vs {} ({diff} unmatched)", la.len(), lb.len()));
        }
        // The walk graph: nodes, edges and crossings by place.
        let walk = |w: &World| {
            let g = &w.walk;
            let key = |i: u32| {
                let n = &g.nodes[i as usize];
                (n.pos.x.to_bits(), n.pos.y.to_bits())
            };
            let mut nodes: Vec<(u32, u32, u32, bool, bool, Option<LotId>)> = g.nodes.iter().map(|n| (n.pos.x.to_bits(), n.pos.y.to_bits(), n.level.to_bits(), n.deck, n.lifted, n.lot)).collect();
            nodes.sort_unstable();
            let mut edges: Vec<((u32, u32), (u32, u32), u32, u8, Option<(u8, bool, bool)>)> = Vec::new();
            for (i, adj) in g.adj.iter().enumerate() {
                for e in adj {
                    let cross = g.crossings.get(e.cross as usize).map(|c| (c.kind as u8, c.button, c.bridged));
                    edges.push((key(i as u32), key(e.to), e.len.to_bits(), e.interior as u8 | (e.park as u8) << 1 | (e.raised as u8) << 2 | (e.gate as u8) << 3, cross));
                }
            }
            edges.sort_unstable();
            let mut crossings: Vec<((u32, u32), (u32, u32), u8, bool, bool)> = g.crossings.iter().map(|c| (key(c.a), key(c.b), c.kind as u8, c.button, c.bridged)).collect();
            crossings.sort_unstable();
            (nodes, edges, crossings)
        };
        let ((na, ea, ca), (nb, eb, cb)) = (walk(self), walk(&full));
        if na != nb {
            // One of those only here and one only there, to say where.
            let show = |n: Option<&(u32, u32, u32, bool, bool, Option<LotId>)>| n.map(|n| (f32::from_bits(n.0), f32::from_bits(n.1), f32::from_bits(n.2), n.5));
            let (only_a, only_b) = (na.iter().find(|x| nb.binary_search(x).is_err()), nb.iter().find(|x| na.binary_search(x).is_err()));
            out.push(format!("walk nodes: {} vs {}, such as {:?} and {:?} (x, y, level, lot)", na.len(), nb.len(), show(only_a), show(only_b)));
        }
        if ea != eb {
            out.push(format!("walk edges: {} vs {}", ea.len(), eb.len()));
        }
        if ca != cb {
            out.push(format!("crossings: {} vs {}", ca.len(), cb.len()));
        }
        // Kerbs: every parked car's slot.
        let kerbs = |w: &World| {
            let mut v: Vec<(u32, u32, Option<SegmentId>, u8, u16)> = w.vehicles.cars.values().filter_map(|c| c.spot()).filter(|s| s.kind.on_street()).map(|s| (s.pos.x.to_bits(), s.pos.y.to_bits(), s.segment, s.side, s.slot)).collect();
            v.sort_unstable();
            v
        };
        if kerbs(self) != kerbs(&full) {
            out.push("kerb slots differ".into());
        }
        let stops = |w: &World| w.transit.routes.iter().map(|(id, r)| (id, r.stops.iter().map(|s| (s.segment, s.pos.x.to_bits(), s.pos.y.to_bits())).collect())).collect::<Vec<(RouteId, Vec<_>)>>();
        let (sa, sb) = (stops(self), stops(&full));
        if sa != sb {
            let count = |v: &[(RouteId, Vec<(SegmentId, u32, u32)>)]| v.iter().map(|r| r.1.len()).sum::<usize>();
            out.push(format!("bus stops: {} vs {}", count(&sa), count(&sb)));
        }
        out
    }
}
