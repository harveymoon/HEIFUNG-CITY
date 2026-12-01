//! Bridges: what new decks cost, and what passes under them.

use super::*;

/// [sc-cross] Depth of a road bridge's deck under its road surface (m), as
/// drawn (`nd_procgen::terrain::works` `BRIDGE_DECK.thick`).
pub const BRIDGE_DECK_DEPTH: f32 = 1.4;

impl World {
    /// Pay for bridge deck laid since the last rebuild.
    pub(in crate::world) fn charge_bridges(&mut self) {
        let metres = self.bridge_metres_now();
        let new = metres - self.bridge_metres;
        if new > 1.0 {
            self.economy.debit_item(Flow::Construction, new * BRIDGE_COST_PER_M, Item::Named("bridges".into()));
        }
        self.bridge_metres = metres;
    }

    /// Metres of bridge deck on the map now. Only deck on the map is paid
    /// for: the ways run on elsewhere at elsewhere's expense. [r24-tiles]
    /// The map is the city's land: the start map and the tiles bought (deck
    /// on a bought tile was free).
    pub(in crate::world) fn bridge_metres_now(&self) -> f32 {
        let land = &self.landscape;
        self.roads.alive_segments().filter(|(_, s)| s.bridge).map(|(id, _)| {
            let (a, b) = self.roads.segment_points(id);
            let inside = (0..8).filter(|k| land.owns(a.lerp(b, (*k as f32 + 0.5) / 8.0))).count();
            a.distance(b) * inside as f32 / 8.0
        }).sum()
    }

    /// [r24-tiles] Land was just bought (`buy_tile`, the landscape already
    /// grown; `before` is [`bridge_metres_now`](Self::bridge_metres_now) as
    /// it was): deck already standing on it (a way to elsewhere crossing
    /// its water) came with the land and is not charged as new work.
    pub(in crate::world) fn bridges_came_with_land(&mut self, before: f32) {
        let now = self.bridge_metres_now();
        if now > before {
            self.bridge_metres += now - before;
        }
    }

    /// Metres of bridge a road along `points` would need, and the cost.
    pub fn bridge_cost(&self, points: &[Vec2]) -> (f32, f32) {
        let mut wet = 0.0;
        for w in points.windows(2) {
            let len = w[0].distance(w[1]);
            let steps = (len / 4.0).ceil().max(1.0) as usize;
            for k in 0..steps {
                if self.landscape.is_water(w[0].lerp(w[1], (k as f32 + 0.5) / steps as f32)) {
                    wet += len / steps as f32;
                }
            }
        }
        let m = if wet > 0.0 { wet + ABUTMENT * 2.0 } else { 0.0 };
        (m, m * BRIDGE_COST_PER_M)
    }
    /// [sc-cross] The first road bridge over the water that a vessel
    /// standing `air_draft` metres over the waterline cannot pass under on
    /// `path`: the bridge's segment and the room under its deck there (the
    /// deck's top less its `BRIDGE_DECK_DEPTH`). None when it clears them
    /// all (or there are none).
    pub fn low_bridge_on(&self, path: &[Vec2], air_draft: f32) -> Option<(SegmentId, f32)> {
        if path.len() < 2 {
            return None;
        }
        let (lo, hi) = path.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        for (id, s) in self.roads.alive_segments().filter(|(_, s)| s.bridge) {
            let (a, b) = self.roads.segment_points(id);
            if a.max(b).cmplt(lo - Vec2::splat(20.0)).any() || a.min(b).cmpgt(hi + Vec2::splat(20.0)).any() {
                continue;
            }
            // The deck is its width across: the path's crossing of either
            // edge or the centre line counts.
            let side = (b - a).perp().normalize_or_zero() * s.half_width();
            for w in path.windows(2) {
                for off in [Vec2::ZERO, side, -side] {
                    let Some((t, _)) = crate::geom::segment_intersection_closed(a + off, b + off, w[0], w[1], 0.0) else { continue };
                    if !self.landscape.is_water(w[0].lerp(w[1], 0.5)) && !self.landscape.is_water(a.lerp(b, t)) {
                        continue;
                    }
                    let room = self.road_height(id, t) - BRIDGE_DECK_DEPTH - WATER_LEVEL;
                    if room < air_draft {
                        return Some((id, room));
                    }
                }
            }
        }
        None
    }
}
