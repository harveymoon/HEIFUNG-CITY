//! [r24-edge] Land taken in, and what is under way at the edge when it is.
//!
//! The ways to elsewhere run out to a reach that follows the land owned
//! (`Landscape::edge_ring`): the fixed 5 km within the first ring of tiles,
//! past it out of sight of the land owned. Taking in land past the first
//! ring moves the reach out. The rebuild lays every way to elsewhere out to
//! the new reach and carries the traffic over; what was heading for an end
//! at the old reach is sent on to the new one, so nothing is taken off the
//! road where the land just bought can see it:
//! - a vehicle leaving the map drives on to the new end of its way;
//! - a ship sailing out (or in) runs on past the old end to the new one;
//! - trains are taken off the line by any rebuild of the track and come
//!   back on the next headway, from the new ends.

use super::*;
use crate::landscape::Tile;

impl World {
    /// Take the tiles in as the city's land: the ground, the grids and the
    /// ways follow, and what is under way at the old edge is carried on to
    /// the new one. The purchase (`buy_tile`) pays and checks first.
    pub(in crate::world) fn take_land(&mut self, tiles: &[Tile]) {
        let old = self.landscape.way_reach();
        let deck = self.bridge_metres_now();
        let land = self.landscape.with_tiles(tiles);
        self.landscape.set(land);
        // [r24-tiles] Deck already on the new land came with it.
        self.bridges_came_with_land(deck);
        self.grow_grids();
        let half = self.landscape.land_half();
        self.contamination.grow_to(half);
        self.rebuild_from_plan();
        self.carry_past_old_reach(old);
    }

    /// Tiles taken in without a purchase: no price, no check that each is
    /// next to the land owned, out to `RING_LIMIT` (not only what can be
    /// bought today). For tests and the map-size probes.
    pub fn grant_tiles(&mut self, tiles: &[Tile]) {
        self.take_land(tiles);
    }

    /// Vehicles and ships bound for a way's end out at `old` (the reach
    /// before the land grew) go on to the end at the new reach.
    pub(in crate::world) fn carry_past_old_reach(&mut self, old: f32) {
        let new = self.landscape.way_reach();
        if new <= old + 1.0 {
            return;
        }
        let traffic = &mut self.traffic;
        let lanes = &traffic.net.lanes;
        for c in traffic.cars.values_mut() {
            let Some(&last) = c.route.last() else { continue };
            let Some(l) = lanes.get(last as usize) else { continue };
            // Bound for the old end: its goal out at the old reach (the last
            // lane of a way stops some way short of the way's end node).
            if chebyshev(l.point_at(c.s_end).0) < old - 200.0 {
                continue;
            }
            // The old end is a point along the way now: drive on along it,
            // outward, to the lane that leads nowhere at the new end.
            let mut route = c.route.clone();
            let mut at = last;
            while route.len() < c.route.len() + 400 {
                let lane = &lanes[at as usize];
                let Some(&on) = lane.next.iter().max_by(|a, b| chebyshev(lanes[**a as usize].end()).total_cmp(&chebyshev(lanes[**b as usize].end())).then(b.cmp(a))) else { break };
                if chebyshev(lanes[on as usize].end()) <= chebyshev(lane.end()) {
                    break;
                }
                route.push(on);
                at = on;
            }
            let end = &lanes[at as usize];
            if end.next.is_empty() && chebyshev(end.end()) >= old + 100.0 {
                c.route = route;
                c.s_end = (end.length - 1.0).max(0.0);
            }
        }
        for ship in self.ports.ships.values_mut() {
            let added = extend_path_ends(&mut ship.path, old, new);
            if added > 0.0 {
                ship.s += added;
                ship.prev_s += added;
                ship.berth_s += added;
            }
        }
    }
}

fn chebyshev(p: Vec2) -> f32 {
    p.x.abs().max(p.y.abs())
}

/// Run each end of `path` that stops at the old reach on straight out to
/// the new one. Returns how much longer the start became (distances along
/// the path move on by that).
pub(in crate::world) fn extend_path_ends(path: &mut Vec<Vec2>, old: f32, new: f32) -> f32 {
    if path.len() < 2 {
        return 0.0;
    }
    let out = |end: Vec2, prev: Vec2| -> Option<Vec2> {
        let r = chebyshev(end);
        if r < old - 50.0 || r >= new - 1.0 {
            return None;
        }
        let d = (end - prev).normalize_or(end.normalize_or(Vec2::NEG_Y));
        // Along `d` until either coordinate reaches the new reach.
        let mut t = f32::INFINITY;
        for (pc, dc) in [(end.x, d.x), (end.y, d.y)] {
            if dc.abs() > 1e-4 {
                let k = (new * dc.signum() - pc) / dc;
                if k > 0.0 {
                    t = t.min(k);
                }
            }
        }
        t.is_finite().then(|| end + d * t)
    };
    let n = path.len();
    if let Some(p) = out(path[n - 1], path[n - 2]) {
        path.push(p);
    }
    if let Some(p) = out(path[0], path[1]) {
        let added = p.distance(path[0]);
        path.insert(0, p);
        return added;
    }
    0.0
}
