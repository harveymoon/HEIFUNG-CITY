//! OpenStreetMap waterways as a guide for the traced rivers.
//!
//! The rivers of a site are always the converter's own: traced on the
//! heights by flow routing ([`crate::hydro`]), shaped by the water seen
//! from space ([`crate::water`]). Where OpenStreetMap was fetched
//! (`wi_fetch::sources::osm`) and the setting is on, its waterway lines
//! *guide* that computation; nothing of them is copied into the site:
//!
//! - **Which channel**: along a mapped river or stream the routing surface
//!   is lowered a little (1.5 m / 1 m) and treated like seen water, so on
//!   flat ground and through towns the traced river takes the mapped
//!   channel instead of a straight guess. On a slope the heights still
//!   decide.
//! - **Which streams exist**: a mapped river or stream counts like seen
//!   water for the stream thresholds, and starts at 1 km² of catchment, so
//!   small streams under forest are drawn where the map has them.
//! - **What is not a river**: a traced channel that for 300 m or more runs
//!   over flat ground where no water was seen and the map shows no river
//!   or stream, or runs along a mapped canal, drain or ditch, is left out
//!   (the water there goes through ditches the site does not model).
//! - **Width and season**: a channel mapped as a river that satellites did
//!   not see (under forest) may be up to 40 m wide instead of 12 m; one
//!   mapped as intermittent is a seasonal bed.
//! - **Estuaries**: water touching the sea that a mapped river runs along
//!   and that is no wider than 400 m on average stays river, not sea.
//!
//! No noise or offset is added to hide anything: the site says in its
//! notes and credits that OpenStreetMap was used, and how.

use crate::util::distance_to;
use wi_fetch::sources::osm::{CANAL, DITCH, DRAIN, RIVER};
use wi_fetch::GeoWaterway;
use wi_site::{GridSpec, LocalTm};

/// A mapped river or stream starts a traced stream at this catchment, km².
pub const MAPPED_KM2: f32 = 1.0;
/// Widest unseen channel when the map calls it a river, metres.
pub const MAPPED_RIVER_MAX_WIDTH_M: f32 = 40.0;
/// A traced line is "on" a mapped waterway within this distance, metres
/// (the routing grid is 30 m).
pub const ON_LINE_M: f32 = 45.0;
/// Runs of unmapped flat channel at least this long are left out, metres.
pub const DROP_RUN_M: f64 = 300.0;
/// Ground falling less than this along the channel is flat.
pub const FLAT_FALL: f32 = 0.0008;

/// The waterways on the main grid.
pub struct Guide {
    /// Distance to the nearest mapped river, stream or tidal channel, m.
    pub near_natural: Vec<f32>,
    /// Distance to the nearest mapped canal, drain or ditch, m.
    pub near_artificial: Vec<f32>,
    /// Distance to the nearest way of class "river", m.
    pub near_river: Vec<f32>,
    /// Distance to the nearest natural way tagged intermittent, m.
    pub near_intermittent: Vec<f32>,
    /// Ways in the box: natural, artificial.
    pub natural_ways: usize,
    pub artificial_ways: usize,
}

impl Guide {
    /// Draw the ways onto `spec` (the site's main grid).
    pub fn build(tm: &LocalTm, spec: GridSpec, ways: &[GeoWaterway]) -> Guide {
        let n = spec.len();
        let mut natural = vec![false; n];
        let mut artificial = vec![false; n];
        let mut river = vec![false; n];
        let mut intermittent = vec![false; n];
        let (mut nn, mut na) = (0, 0);
        for w in ways {
            let art = matches!(w.kind, CANAL | DRAIN | DITCH);
            if art {
                na += 1;
            } else {
                nn += 1;
            }
            let local: Vec<(f64, f64)> = w.points.iter().map(|&(la, lo)| tm.to_local(la, lo)).collect();
            for s in local.windows(2) {
                let (dx, dy) = (s[1].0 - s[0].0, s[1].1 - s[0].1);
                let steps = ((dx * dx + dy * dy).sqrt() / (spec.spacing_m / 2.0)).ceil().max(1.0) as usize;
                for q in 0..=steps {
                    let t = q as f64 / steps as f64;
                    let (x, y) = (s[0].0 + dx * t, s[0].1 + dy * t);
                    let i = ((x - spec.origin_x) / spec.spacing_m).round();
                    let j = ((y - spec.origin_y) / spec.spacing_m).round();
                    if i < 0.0 || j < 0.0 || i >= spec.nx as f64 || j >= spec.ny as f64 {
                        continue;
                    }
                    let k = spec.index(i as u32, j as u32);
                    if art {
                        artificial[k] = true;
                    } else {
                        natural[k] = true;
                        river[k] |= w.kind == RIVER;
                        intermittent[k] |= w.intermittent;
                    }
                }
            }
        }
        Guide {
            near_natural: distance_to(spec, &natural),
            near_artificial: distance_to(spec, &artificial),
            near_river: distance_to(spec, &river),
            near_intermittent: distance_to(spec, &intermittent),
            natural_ways: nn,
            artificial_ways: na,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wi_fetch::sources::osm::STREAM;

    #[test]
    fn ways_are_drawn_by_class() {
        let tm = LocalTm::new(10.0, 20.0);
        let spec = GridSpec::centered(2000.0, 10.0);
        let at = |x: f64, y: f64| tm.to_geo(x, y);
        let ways = vec![
            GeoWaterway { kind: RIVER, intermittent: false, tunnel: false, points: vec![at(-900.0, 0.0), at(900.0, 0.0)] },
            GeoWaterway { kind: STREAM, intermittent: true, tunnel: false, points: vec![at(0.0, 500.0), at(0.0, 0.0)] },
            GeoWaterway { kind: DRAIN, intermittent: false, tunnel: false, points: vec![at(-900.0, -600.0), at(900.0, -600.0)] },
            // Outside the map: ignored.
            GeoWaterway { kind: RIVER, intermittent: false, tunnel: false, points: vec![at(5000.0, 0.0), at(6000.0, 0.0)] },
        ];
        let g = Guide::build(&tm, spec, &ways);
        assert_eq!((g.natural_ways, g.artificial_ways), (3, 1));
        let k = |x: f64, y: f64| spec.index(((x - spec.origin_x) / 10.0).round() as u32, ((y - spec.origin_y) / 10.0).round() as u32);
        assert!(g.near_natural[k(300.0, 0.0)] <= 10.0 && g.near_river[k(300.0, 0.0)] <= 10.0);
        assert!(g.near_natural[k(0.0, 300.0)] <= 10.0 && g.near_intermittent[k(0.0, 300.0)] <= 10.0 && g.near_river[k(0.0, 300.0)] > 250.0);
        assert!(g.near_artificial[k(300.0, -600.0)] <= 10.0 && g.near_natural[k(300.0, -600.0)] > 500.0);
        assert!((g.near_natural[k(300.0, 200.0)] - 200.0).abs() < 15.0);
    }
}
