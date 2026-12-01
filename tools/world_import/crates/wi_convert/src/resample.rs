//! Project the fetched geographic rasters into the site's local frame.
//!
//! - Heights (bilinear) and the height error mask (nearest) go onto the
//!   30 m *work grid*: the map plus [`WORK_MARGIN_M`] each side, at the
//!   source's own resolution, where the cleanup runs.
//! - Land cover (WorldCover, 10 m) goes straight onto the 10 m main grid
//!   (nearest), and as tree / built-up shares onto the work grid (3 x 3
//!   samples per cell).
//! - The DEM's water body mask, when fetched, goes onto the main grid.
//!
//! Holes stay NaN for [`crate::heights`] to fill.

use crate::util::{sample_bilinear, sample_nearest, GeoLookup};
use crate::Work;
use wi_fetch::FetchedArea;
use wi_site::{land_cover, Grid, GridSpec, Site};

/// Spacing of the work grid (the GLO-30 resolution).
pub const WORK_SPACING_M: f64 = 30.0;
/// The work grid reaches this far past the map edge, so filters and
/// carving see beyond the edge.
pub const WORK_MARGIN_M: f64 = 300.0;

pub fn work_grid(site: &Site) -> GridSpec {
    GridSpec::centered(site.area.size_m + 2.0 * WORK_MARGIN_M, WORK_SPACING_M)
}

pub fn apply(site: &mut Site, data: &FetchedArea) -> anyhow::Result<Work> {
    let spec = work_grid(site);
    let (ex, _) = spec.extent();
    let geo = GeoLookup::new(&site.area.projection(), ex / 2.0 + 60.0);
    let mut coarse = Grid::filled(spec, f32::NAN);
    let mut err = Grid::filled(spec, f32::NAN);
    let mut trees = Grid::filled(spec, 0.0f32);
    let mut built = Grid::filled(spec, 0.0f32);
    let cover = &data.land_cover;
    for j in 0..spec.ny {
        for i in 0..spec.nx {
            let (x, y) = spec.pos(i, j);
            let (lat, lon) = geo.geo(x, y);
            coarse.set(i, j, sample_bilinear(&data.dem, lat, lon));
            err.set(i, j, sample_nearest(&data.dem_error, lat, lon));
            if !cover.is_empty() {
                let (mut t, mut b) = (0u32, 0u32);
                for dy in [-10.0, 0.0, 10.0] {
                    for dx in [-10.0, 0.0, 10.0] {
                        let (la, lo) = geo.geo(x + dx, y + dy);
                        let c = sample_nearest(cover, la, lo);
                        if c == land_cover::TREES as f32 || c == land_cover::MANGROVES as f32 {
                            t += 1;
                        } else if c == land_cover::BUILT_UP as f32 {
                            b += 1;
                        }
                    }
                }
                trees.set(i, j, t as f32 / 9.0);
                built.set(i, j, b as f32 / 9.0);
            }
        }
    }
    let main = site.height.spec;
    if !cover.is_empty() {
        for j in 0..main.ny {
            for i in 0..main.nx {
                let (x, y) = main.pos(i, j);
                let (lat, lon) = geo.geo(x, y);
                let c = sample_nearest(cover, lat, lon);
                let code = if (0.0..=255.0).contains(&c) && land_cover::ALL.contains(&(c as u8)) { c as u8 } else { land_cover::NO_DATA };
                site.land_cover.set(i, j, code);
            }
        }
    }
    let wbm = if data.dem_water_mask.is_empty() {
        None
    } else {
        let mut g = Grid::filled(main, 0u8);
        for j in 0..main.ny {
            for i in 0..main.nx {
                let (x, y) = main.pos(i, j);
                let (lat, lon) = geo.geo(x, y);
                let v = sample_nearest(&data.dem_water_mask, lat, lon);
                g.set(i, j, if v.is_finite() && (1.0..=3.0).contains(&v) { v as u8 } else { 0 });
            }
        }
        Some(g)
    };
    let holes = coarse.data.iter().filter(|h| !h.is_finite()).count();
    anyhow::ensure!(holes < spec.len() * 9 / 10, "the height data covers only {:.0}% of the area", 100.0 - holes as f64 * 100.0 / spec.len() as f64);
    Ok(Work {
        coarse_raw: coarse.clone(),
        coarse,
        coarse_err: err,
        coarse_trees: trees,
        coarse_built: built,
        wbm,
        seed: crate::area_seed(&site.area),
        datum_offset: 0.0,
        has_sea: false,
        koppen_class: data.climate.koppen_class,
    })
}
