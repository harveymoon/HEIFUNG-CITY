//! [r23-views] How far out the camera may look: everything the world has
//! (the land owned, every tile that could be bought, the sea's islands, the
//! ferry islands and every lot), not only the land owned. Render side only:
//! nothing in the sim reads it.

use super::*;
use crate::landscape::{FAR_GROUND, GROWN_HALF};

/// The view never goes nearer the drawn ground's edge than this.
const EDGE_KEEP: f32 = 600.0;

impl World {
    /// The box (lowest corner, highest) holding everything there is to look
    /// at or work on. On a landscape that is every tile that could be bought
    /// (the whole outer ring) and every island, wherever it lies; on the flat
    /// map the land owned. Capped well inside the drawn ground.
    pub fn view_extent(&self) -> (Vec2, Vec2) {
        let (mut lo, mut hi) = self.landscape.owned_bounds();
        let mut take = |p: Vec2| {
            lo = lo.min(p);
            hi = hi.max(p);
        };
        if !self.landscape.is_flat() {
            take(Vec2::splat(-GROWN_HALF));
            take(Vec2::splat(GROWN_HALF));
            if let Some(sea) = self.landscape.sea_now() {
                for island in &sea.islands {
                    island.iter().for_each(|p| take(*p));
                }
            }
        }
        for i in &self.connectivity.islands {
            take(i.lo);
            take(i.hi);
        }
        for (_, l) in self.lots.iter() {
            take(l.center);
        }
        let cap = FAR_GROUND - EDGE_KEEP;
        (lo.max(Vec2::splat(-cap)), hi.min(Vec2::splat(cap)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::landscape::{LandscapeParams, LandscapePreset, LAND_HALF};

    /// The flat test town: the land owned. A landscape: every tile that
    /// could be bought and every island, beyond the starting map.
    #[test]
    fn extent_takes_in_buyable_land_and_islands() {
        let flat = World::new(WorldConfig::test_town());
        let (lo, hi) = flat.view_extent();
        assert!(hi.x >= LAND_HALF - 1.0 && lo.x <= -LAND_HALF + 1.0);
        let w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::Islands, 7), ..WorldConfig::test_town() });
        let (lo, hi) = w.view_extent();
        assert!(hi.x >= GROWN_HALF && hi.y >= GROWN_HALF && lo.x <= -GROWN_HALF && lo.y <= -GROWN_HALF, "{lo} {hi}");
        assert!(hi.x <= FAR_GROUND - EDGE_KEEP);
        let cap = FAR_GROUND - EDGE_KEEP;
        for p in w.landscape.sea_now().into_iter().flat_map(|s| s.islands.iter().flatten()) {
            let q = p.clamp(Vec2::splat(-cap), Vec2::splat(cap));
            assert!(q.cmpge(lo).all() && q.cmple(hi).all(), "island point {p} outside {lo} {hi}");
        }
    }
}
