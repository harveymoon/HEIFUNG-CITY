//! How good are a site's rivers? Measured against data the rivers were not
//! drawn from point by point: the source heights as fetched (before any
//! carving) and the water seen from space.
//!
//! - **Beside the water**: for points of rivers at least 20 m wide (wide
//!   enough to be seen in 10 m land cover) within 300 m of observed inland
//!   water (the DEM's lake and river mask, WorldCover's water class, JRC
//!   surface water at 50 % or more; the ocean does not count), the distance
//!   to that water (0 inside it). A river drawn beside its own channel
//!   shows up here.
//! - **Out of the valley**: how far the source ground at a river point
//!   stands above the lowest ground *across* the channel (on the line at
//!   right angles to the river, out to 90 m each side; along the river the
//!   ground falls anyway). A river in its valley floor is within the noise
//!   of the heights (2-3 m); one running along the valley side is not.
//! - **Uphill**: the share of points whose ground is more than 3 m above
//!   the low ground the same river has already passed (the 20th percentile
//!   of it, so that one pit in the heights, a quarry or a noisy water
//!   pixel, does not make everything after it count as uphill).
//!
//!   Both are taken only at points on open ground (land cover not trees,
//!   mangroves or built-up): the source heights are a surface model, so
//!   under trees and between buildings they read the roof, not the ground.
//!   `ground_points` says how many points that left.
//! - **Surface rising**: points of the site's own rivers where the water
//!   surface (the bed, for a dry bed) is higher than at the point before,
//!   or where a reach ends lower than the reach it flows into begins. This
//!   one checks the product, not its place in the world: it must be 0.
//! - **Ending nowhere**: reaches whose last point is not at the sea, a
//!   lake, another river or the map edge, and that are not dry beds ending
//!   in a marked sink ([`crate::water::ends_in_marked_sink`]; counted on
//!   their own as **ending in a sink**). It must be 0.
//!
//! `wi rivers <site.hfsite>` prints it; `TESTSET.md` has the table.

use crate::util::{distance_to, percentile, sample_bilinear, sample_nearest, GeoLookup};
use wi_fetch::FetchedArea;
use wi_site::{land_cover, Site, WaterKind};

/// Ground this far above the lowest ground nearby counts as out of the
/// valley floor, metres (the heights carry 2-3 m of noise).
pub const PERCH_M: f32 = 3.0;
/// River points this close to observed water are compared with it, metres.
pub const NEAR_WATER_M: f32 = 300.0;
/// Rivers at least this wide should show in the observed water, metres.
pub const SEEN_WIDTH_M: f32 = 20.0;
/// An end point this close to a river, lake, sea or the edge is joined.
pub const JOIN_M: f32 = 60.0;

#[derive(Clone, Debug, Default)]
pub struct RiverQuality {
    pub reaches: usize,
    pub dry_beds: usize,
    pub points: usize,
    pub length_km: f32,
    /// Points within [`NEAR_WATER_M`] of observed inland water.
    pub near_water: usize,
    /// Of those: the share inside the water, and the mean and 90th
    /// percentile distance to it, metres.
    pub in_water_share: f32,
    pub water_dist_mean_m: f32,
    pub water_dist_p90_m: f32,
    /// Height above the lowest ground within 100 m: median, 90th
    /// percentile, and the share of points above [`PERCH_M`].
    pub perch_median_m: f32,
    pub perch_p90_m: f32,
    pub perched_share: f32,
    /// Points on open ground, where the two height measures are taken.
    pub ground_points: usize,
    /// Share of points more than 3 m above the low ground already passed.
    pub uphill_share: f32,
    /// Points where the site's own water surface rises downstream.
    pub surface_rises: usize,
    /// Reaches that end at nothing.
    pub ending_nowhere: usize,
    /// Dry beds that end in a marked sink (dry climates only).
    pub ending_in_sink: usize,
}

impl RiverQuality {
    pub const TABLE_HEADER: &'static str =
        "| Site | Reaches (dry beds) | Length | Near seen water: inside / mean / p90 distance | Above the valley floor (open ground): median / p90 / share over 3 m | Uphill (open ground) | Surface rising | Ending nowhere | Dry beds ending in a marked sink |\n|---|---|---|---|---|---|---|---|---|\n";

    /// One Markdown table row.
    pub fn row(&self, name: &str) -> String {
        let near = if self.near_water == 0 {
            "no river near seen water".to_string()
        } else {
            format!("{:.0}% / {:.0} m / {:.0} m ({} pts)", self.in_water_share * 100.0, self.water_dist_mean_m, self.water_dist_p90_m, self.near_water)
        };
        let (floor, up) = if self.ground_points == 0 {
            ("no points on open ground".to_string(), "-".to_string())
        } else {
            (
                format!("{:.1} m / {:.1} m / {:.0}% ({} pts)", self.perch_median_m, self.perch_p90_m, self.perched_share * 100.0, self.ground_points),
                format!("{:.1}%", self.uphill_share * 100.0),
            )
        };
        format!(
            "| {name} | {} ({}) | {:.1} km | {near} | {floor} | {up} | {} | {} | {} |",
            self.reaches, self.dry_beds, self.length_km, self.surface_rises, self.ending_nowhere, self.ending_in_sink
        )
    }
}

/// Measure a site's rivers against the fetched data of the same area.
pub fn river_quality(site: &Site, data: &FetchedArea) -> RiverQuality {
    let spec = site.height.spec;
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let half = site.area.size_m / 2.0;
    let geo = GeoLookup::new(&site.area.projection(), half + 400.0);
    let mut q = RiverQuality { reaches: site.rivers.len(), dry_beds: site.rivers.iter().filter(|r| r.seasonal).count(), ..Default::default() };
    if site.rivers.is_empty() {
        return q;
    }
    // Observed inland water on the main grid.
    let mut seen = vec![false; spec.len()];
    for j in 0..ny {
        for i in 0..nx {
            let (x, y) = spec.pos(i as u32, j as u32);
            let (lat, lon) = geo.geo(x, y);
            let w = sample_nearest(&data.dem_water_mask, lat, lon);
            if w == 1.0 {
                continue;
            }
            let cover = sample_nearest(&data.land_cover, lat, lon);
            let occ = sample_nearest(&data.surface_water, lat, lon);
            seen[j * nx + i] = w == 2.0 || w == 3.0 || cover == land_cover::WATER as f32 || (50.0..=100.0).contains(&occ);
        }
    }
    let to_seen = distance_to(spec, &seen);
    let cell = |x: f64, y: f64| {
        let i = ((x - spec.origin_x) / spec.spacing_m).round();
        let j = ((y - spec.origin_y) / spec.spacing_m).round();
        (i >= 0.0 && j >= 0.0 && i < nx as f64 && j < ny as f64).then(|| j as usize * nx + i as usize)
    };
    let ground = |x: f64, y: f64| {
        let (lat, lon) = geo.geo(x, y);
        sample_bilinear(&data.dem, lat, lon)
    };
    let covered = |k: usize| matches!(site.land_cover.data[k], land_cover::TREES | land_cover::MANGROVES | land_cover::BUILT_UP);
    let debug = std::env::var_os("WI_DEBUG_RIVERS").is_some();
    let mut dist = Vec::new();
    let mut inside = 0usize;
    let mut perch = Vec::new();
    let mut uphill = 0usize;
    let mut length = 0.0f64;
    for r in &site.rivers {
        let mut passed: Vec<f32> = Vec::new();
        let np = r.points.len();
        let (perch0, uphill0) = (perch.iter().filter(|&&v| v > PERCH_M).count(), uphill);
        for (m, p) in r.points.iter().enumerate() {
            let (x, y) = (p.x as f64, p.y as f64);
            if m > 0 {
                let a = r.points[m - 1];
                length += (((p.x - a.x).powi(2) + (p.y - a.y).powi(2)) as f64).sqrt();
            }
            if x.abs() > half || y.abs() > half {
                continue;
            }
            q.points += 1;
            let Some(k) = cell(x, y) else { continue };
            if p.width_m >= SEEN_WIDTH_M && to_seen[k] <= NEAR_WATER_M {
                dist.push((to_seen[k] - spec.spacing_m as f32 / 2.0).max(0.0));
                inside += seen[k] as usize;
            }
            if covered(k) {
                continue;
            }
            // Across the channel: the normal of the line here.
            let (a, b) = (r.points[m.saturating_sub(2)], r.points[(m + 2).min(np - 1)]);
            let (tx, ty) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
            let l = (tx * tx + ty * ty).sqrt();
            if l < 1.0 {
                continue;
            }
            let (ux, uy) = (-ty / l, tx / l);
            let here = ground(x, y);
            if !here.is_finite() {
                continue;
            }
            let mut low = here;
            let mut near = here;
            for s in [-90.0, -60.0, -30.0, 30.0, 60.0, 90.0f64] {
                let g = ground(x + ux * s, y + uy * s);
                if g.is_finite() {
                    low = low.min(g);
                    if s.abs() <= 30.0 {
                        near = near.min(g);
                    }
                }
            }
            perch.push(here - low);
            if !passed.is_empty() && near > percentile(&passed, 0.2) + 3.0 {
                uphill += 1;
            }
            passed.push(near);
        }
        if debug {
            let (a, b) = (r.points[0], r.points[np - 1]);
            eprintln!(
                "reach {}: {:.0} km², {} pts ({} on open ground), {} over the valley floor, {} uphill; ({:.0}, {:.0}) -> ({:.0}, {:.0}), surface {:.1} -> {:.1} m",
                r.source_id,
                r.upstream_area_km2,
                np,
                passed.len(),
                perch.iter().filter(|&&v| v > PERCH_M).count() - perch0,
                uphill - uphill0,
                a.x,
                a.y,
                b.x,
                b.y,
                a.surface_m,
                b.surface_m
            );
        }
    }
    for r in &site.rivers {
        q.surface_rises += r.points.windows(2).filter(|w| w[1].surface_m > w[0].surface_m + 1e-3).count();
        if r.next_down != 0 {
            if let (Some(e), Some(d)) = (r.points.last(), site.rivers.iter().find(|o| o.source_id == r.next_down)) {
                // Where it joins: the nearest point of the reach below.
                let near = d.points.iter().min_by(|a, b| ((a.x - e.x).powi(2) + (a.y - e.y).powi(2)).total_cmp(&((b.x - e.x).powi(2) + (b.y - e.y).powi(2))));
                q.surface_rises += near.is_some_and(|n| n.surface_m > e.surface_m + 0.02) as usize;
                if debug && near.is_some_and(|n| n.surface_m > e.surface_m + 0.02) {
                    eprintln!(
                        "junction rise: {} (seasonal {}, {} km²) ends {e:?}; {} (seasonal {}) nearest {near:?}, starts {:?}",
                        r.source_id, r.seasonal, r.upstream_area_km2, d.source_id, d.seasonal, d.points[0]
                    );
                }
            }
        }
    }
    q.length_km = (length / 1000.0) as f32;
    q.near_water = dist.len();
    if !dist.is_empty() {
        q.in_water_share = inside as f32 / dist.len() as f32;
        q.water_dist_mean_m = dist.iter().sum::<f32>() / dist.len() as f32;
        q.water_dist_p90_m = percentile(&dist, 0.9);
    }
    if !perch.is_empty() {
        q.perch_median_m = percentile(&perch, 0.5);
        q.perch_p90_m = percentile(&perch, 0.9);
        q.perched_share = perch.iter().filter(|&&v| v > PERCH_M).count() as f32 / perch.len() as f32;
    }
    q.ground_points = perch.len();
    q.uphill_share = uphill as f32 / perch.len().max(1) as f32;
    // Ends.
    let edge = half - JOIN_M as f64;
    for (ri, r) in site.rivers.iter().enumerate() {
        let Some(p) = r.points.last() else { continue };
        let (x, y) = (p.x as f64, p.y as f64);
        if x.abs() >= edge || y.abs() >= edge {
            continue;
        }
        // Sea or a lake within two cells.
        let mut joined = false;
        if let Some(k) = cell(x, y) {
            let (i, j) = (k % nx, k / nx);
            'w: for b in j.saturating_sub(2)..=(j + 2).min(ny - 1) {
                for a in i.saturating_sub(2)..=(i + 2).min(nx - 1) {
                    let w = site.water.data[b * nx + a];
                    if w == WaterKind::Sea as u8 || w == WaterKind::Lake as u8 {
                        joined = true;
                        break 'w;
                    }
                }
            }
        }
        if !joined {
            joined = site.rivers.iter().enumerate().any(|(oi, o)| oi != ri && o.points.iter().any(|a| (a.x - p.x).powi(2) + (a.y - p.y).powi(2) <= JOIN_M * JOIN_M));
        }
        if !joined && crate::water::ends_in_marked_sink(r) {
            q.ending_in_sink += 1;
        } else if !joined {
            q.ending_nowhere += 1;
        }
    }
    q
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    #[test]
    fn fixture_rivers_measure_well() {
        let f = fixture::build(3600.0, true);
        let site = crate::convert(&f.area, &f.data, &crate::ConvertOptions::default()).unwrap();
        let q = river_quality(&site, &f.data);
        println!("{}{}", RiverQuality::TABLE_HEADER, q.row("fixture"));
        assert!(q.reaches >= 1 && q.points > 100);
        // The main river is in the water the mask shows.
        assert!(q.near_water > 50 && q.in_water_share > 0.8 && q.water_dist_p90_m <= 20.0, "{q:?}");
        assert_eq!(q.ending_nowhere, 0, "{q:?}");
        assert_eq!(q.surface_rises, 0, "{q:?}");
        // (The fixture's source heights carry spikes, a garbage patch and
        // 9 m of canopy, so a few points read as uphill.)
        assert!(q.uphill_share < 0.08, "{q:?}");
    }

    #[test]
    fn a_river_off_its_channel_scores_badly() {
        let f = fixture::build(3600.0, true);
        let mut site = crate::convert(&f.area, &f.data, &crate::ConvertOptions::default()).unwrap();
        let good = river_quality(&site, &f.data);
        // Push every river 200 m east and cut the last third off each.
        for r in &mut site.rivers {
            for p in &mut r.points {
                p.x += 200.0;
            }
            let keep = (r.points.len() * 2 / 3).max(2);
            r.points.truncate(keep);
        }
        let bad = river_quality(&site, &f.data);
        assert!(bad.water_dist_mean_m > good.water_dist_mean_m + 50.0, "{bad:?}");
        assert!(bad.in_water_share < 0.3);
        assert!(bad.ending_nowhere > good.ending_nowhere);
    }
}
