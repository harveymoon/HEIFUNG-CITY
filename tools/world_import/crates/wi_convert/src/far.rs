//! Far land out to `area.far_radius_m` at 90 m from GLO-90 (and GEBCO at
//! sea), into `site.far`.
//!
//! Inside the map the far grids copy the finished main grids (so the two
//! agree where they overlap). Outside: GLO-90 heights moved by the same
//! datum offset as the map; a cell is sea when it is at or below 0.3 m and
//! GEBCO (when fetched) says sea, and then holds GEBCO's depth (at least
//! 1 m). Holes are filled from their edges. Without GLO-90, `far` stays
//! empty.

use crate::util::{sample_bilinear, sample_nearest, GeoLookup};
use crate::Work;
use wi_fetch::FetchedArea;
use wi_site::{FarLand, Grid, GridSpec, Site, WaterKind, FAR_SPACING_M};

pub fn apply(site: &mut Site, work: &Work, data: &FetchedArea) -> anyhow::Result<()> {
    if data.far_dem.is_empty() {
        return Ok(());
    }
    let r = site.area.far_radius_m;
    let spec = GridSpec::centered(2.0 * r, FAR_SPACING_M);
    let geo = GeoLookup::new(&site.area.projection(), r + 200.0);
    let half = site.area.size_m / 2.0;
    let main = site.height.spec;
    let mut h = Grid::filled(spec, f32::NAN);
    let mut w = Grid::filled(spec, WaterKind::Land as u8);
    for j in 0..spec.ny {
        for i in 0..spec.nx {
            let (x, y) = spec.pos(i, j);
            if x.abs() <= half && y.abs() <= half {
                h.set(i, j, site.height.sample(x, y));
                let mi = ((x - main.origin_x) / main.spacing_m).round() as u32;
                let mj = ((y - main.origin_y) / main.spacing_m).round() as u32;
                w.set(i, j, site.water.get(mi.min(main.nx - 1), mj.min(main.ny - 1)));
                continue;
            }
            let (lat, lon) = geo.geo(x, y);
            let d = sample_bilinear(&data.far_dem, lat, lon) + work.datum_offset;
            let g = sample_nearest(&data.bathymetry, lat, lon);
            let sea = if d.is_finite() { d <= 0.3 && (data.bathymetry.is_empty() || (g.is_finite() && g < 0.0)) } else { g.is_finite() && g < 0.0 };
            if sea {
                w.set(i, j, WaterKind::Sea as u8);
                h.set(i, j, if g.is_finite() { g.min(-1.0) } else { -1.0 });
            } else if d.is_finite() {
                h.set(i, j, d.max(0.3));
            }
        }
    }
    crate::heights::fill_voids(&mut h.data, spec.nx as usize, spec.ny as usize);
    site.far = Some(FarLand { height: h, water: w });
    site.height_info.cleanup.push(format!("far land: GLO-90 to {:.0} km at {FAR_SPACING_M} m, GEBCO at sea", r / 1000.0));
    Ok(())
}
