//! A made-up place delivered the way `wi_fetch` delivers a real one
//! ([`FetchedArea`]: geographic rasters north row first, river lines in
//! lat/lon), with a known bare ground ([`truth_ground`]) so tests can
//! measure the cleanup. It has the faults real data has:
//!
//! - a coast to the south; the DEM reads the sea at +0.8 m (the geoid is
//!   not local sea level), GEBCO depths offshore;
//! - a river from the north edge to the sea in a floodplain, its DEM
//!   surface noisy (it does not flow downhill), and a small tributary the
//!   DEM does not show at all; HydroRIVERS lines for both, with jitter;
//! - a lake at 2 m with a noisy surface;
//! - a forest reading [`CANOPY_M`] too high with ragged edges, a built-up
//!   block with 6-25 m building bumps;
//! - ±1.5 m noise, 25 spikes of ±40 m, a void, and a patch of garbage
//!   flagged by the height error mask.
//!
//! Deterministic (hash noise only).

use crate::util::{hash2, smoothstep};
use wi_fetch::{FetchRequest, FetchedArea, GeoClimate, GeoRaster, GeoRiver};
use wi_site::{land_cover, Area, GeoBounds, LocalTm};

/// DEM height of local sea level (EGM2008 vs local mean sea level).
pub const GEOID_OFFSET_M: f32 = 0.8;
pub const LAKE_LEVEL_M: f32 = 2.0;
/// How much too high the fixture's forest reads in the DEM.
pub const CANOPY_M: f32 = 9.0;
/// Mean flows of the main river (upper, lower reach) and the tributary.
pub const FLOWS: [f32; 3] = [45.0, 60.0, 6.0];
const SEED: u64 = 0xF1C5;

pub struct Fixture {
    pub area: Area,
    pub data: FetchedArea,
}

pub fn coast_y(x: f64, half: f64) -> f64 {
    -0.35 * half + 0.08 * half * (x / half * 2.3).sin()
}

pub fn river_x(y: f64, half: f64) -> f64 {
    -0.3 * half + 0.1 * half * (y / 900.0).sin()
}

pub fn lake(half: f64) -> (f64, f64, f64) {
    (0.32 * half, 0.3 * half, 0.1 * half)
}

/// River water surface (truth), metres above local sea level.
pub fn river_surface(y: f64, half: f64) -> f64 {
    (y - coast_y(river_x(y, half), half)).max(0.0) * 0.0004
}

pub fn in_forest(x: f64, y: f64, half: f64) -> bool {
    let rag = 60.0 * hash2(SEED ^ 7, (x / 60.0).floor() as i64, (y / 60.0).floor() as i64);
    x < -0.3 * half + rag && y > rag && y >= coast_y(x, half)
}

pub fn in_built(x: f64, y: f64, half: f64) -> bool {
    (0.05 * half..0.3 * half).contains(&x) && (-0.15 * half..0.05 * half).contains(&y)
}

/// The bare ground (or sea / lake / river bed), metres above local sea level.
pub fn truth_ground(x: f64, y: f64, half: f64) -> f32 {
    let c = coast_y(x, half);
    if y < c {
        return (-(c - y) * 0.015 - 0.5) as f32;
    }
    let mut g = 1.0 + (y - c) * 0.006 + 18.0 * ((x / 650.0).sin() * (y / 800.0).cos()).max(0.0) + 40.0 * smoothstep(0.5, 1.0, (y / half) as f32) as f64;
    let rs = river_surface(y, half);
    let dr = (x - river_x(y, half)).abs();
    let (w, depth) = crate::water::hydraulic_geometry(if y > 0.2 * half { FLOWS[0] } else { FLOWS[1] });
    g = rs + 1.5 + (g - rs - 1.5) * smoothstep(0.0, 400.0, dr as f32) as f64;
    if dr < w as f64 / 2.0 {
        g = rs - depth as f64;
    }
    let (lx, ly, lr) = lake(half);
    let dl = ((x - lx).powi(2) + (y - ly).powi(2)).sqrt();
    if dl < lr {
        return LAKE_LEVEL_M - 3.0 * (1.0 - dl / lr) as f32;
    }
    let lake_shore = LAKE_LEVEL_M as f64 + 0.8;
    g = lake_shore + (g - lake_shore) * smoothstep(lr as f32, (lr + 250.0) as f32, dl as f32) as f64;
    g as f32
}

#[derive(Clone, Copy, PartialEq)]
enum Water {
    Land,
    Sea,
    Lake,
    River,
}

fn water_at(x: f64, y: f64, half: f64) -> Water {
    if y < coast_y(x, half) {
        return Water::Sea;
    }
    let (lx, ly, lr) = lake(half);
    if ((x - lx).powi(2) + (y - ly).powi(2)).sqrt() < lr {
        return Water::Lake;
    }
    let (w, _) = crate::water::hydraulic_geometry(if y > 0.2 * half { FLOWS[0] } else { FLOWS[1] });
    if (x - river_x(y, half)).abs() < w as f64 / 2.0 {
        return Water::River;
    }
    Water::Land
}

/// The surface model the DEM would deliver at a point.
fn dem_at(x: f64, y: f64, half: f64, px: (i64, i64)) -> f32 {
    let n = |s: u64| hash2(SEED ^ s, px.0, px.1) as f32;
    let water = water_at(x, y, half);
    let mut v = match water {
        Water::Sea => GEOID_OFFSET_M + 0.2 * n(1),
        Water::Lake => LAKE_LEVEL_M + GEOID_OFFSET_M + 0.3 * n(1),
        Water::River => river_surface(y, half) as f32 + GEOID_OFFSET_M + 2.0 * n(1),
        Water::Land => truth_ground(x, y, half) + GEOID_OFFSET_M + 1.5 * n(1),
    };
    if water == Water::Land {
        if in_forest(x, y, half) {
            v += CANOPY_M + 2.0 * n(2);
        }
        if in_built(x, y, half) {
            let b = hash2(SEED ^ 3, (x / 40.0).floor() as i64, (y / 40.0).floor() as i64);
            if b > 0.0 {
                v += 6.0 + 19.0 * b as f32;
            }
        }
        // Garbage the error mask flags.
        if ((x + 0.5 * half).powi(2) + (y - 0.55 * half).powi(2)).sqrt() < 80.0 {
            v += 35.0;
        }
        if hash2(SEED ^ 4, px.0, px.1) > 0.9985 {
            v += 40.0 * n(5).signum();
        }
    }
    v
}

fn raster(b: GeoBounds, step_deg: f64, tm: &LocalTm, f: impl Fn(f64, f64, (i64, i64)) -> f32) -> GeoRaster {
    let width = ((b.east - b.west) / step_deg).ceil() as u32 + 1;
    let height = ((b.north - b.south) / step_deg).ceil() as u32 + 1;
    let (north_lat, west_lon) = (b.north, b.west);
    let mut data = Vec::with_capacity((width * height) as usize);
    for r in 0..height {
        for c in 0..width {
            let lat = north_lat - r as f64 * step_deg;
            let lon = west_lon + c as f64 * step_deg;
            let (x, y) = tm.to_local(lat, lon);
            data.push(f(x, y, (c as i64 + (west_lon / step_deg) as i64, r as i64 - (north_lat / step_deg) as i64)));
        }
    }
    GeoRaster { north_lat, west_lon, dlat: step_deg, dlon: step_deg, width, height, data, nodata: Some(-32767.0) }
}

/// The fixture for a map of `size_m` at 22.3N 114.2E. `wbm`: also deliver
/// the DEM's water body mask (real GLO-30 COGs on AWS do not carry it).
pub fn build(size_m: f64, wbm: bool) -> Fixture {
    let area = Area::new(22.3, 114.2, size_m);
    let half = size_m / 2.0;
    let req = FetchRequest::new(area.clone());
    let tm = area.projection();
    let mb = req.map_bounds();
    let arcsec = 1.0 / 3600.0;
    let dem = raster(mb, arcsec, &tm, |x, y, px| {
        if ((x - 0.5 * half).powi(2) + (y - 0.6 * half).powi(2)).sqrt() < 70.0 {
            return -32767.0;
        }
        dem_at(x, y, half, px)
    });
    let dem_error = raster(mb, arcsec, &tm, |x, y, _| if ((x + 0.5 * half).powi(2) + (y - 0.55 * half).powi(2)).sqrt() < 90.0 { 20.0 } else { 1.0 });
    let dem_water_mask = if wbm {
        raster(mb, arcsec, &tm, |x, y, _| match water_at(x, y, half) {
            Water::Land => 0.0,
            Water::Sea => 1.0,
            Water::Lake => 2.0,
            Water::River => 3.0,
        })
    } else {
        GeoRaster::default()
    };
    let land_cover = raster(mb, 1.0 / 12000.0, &tm, |x, y, _| {
        (match water_at(x, y, half) {
            Water::Land if in_forest(x, y, half) => land_cover::TREES,
            Water::Land if in_built(x, y, half) => land_cover::BUILT_UP,
            Water::Land if y < 0.0 => land_cover::CROPLAND,
            Water::Land => land_cover::GRASSLAND,
            _ => land_cover::WATER,
        }) as f32
    });
    let fb = req.far_bounds();
    let far_dem = raster(fb, 3.0 * arcsec, &tm, |x, y, _| if water_at(x, y, half) == Water::Sea { GEOID_OFFSET_M } else { truth_ground(x, y, half) + GEOID_OFFSET_M });
    let bathymetry = raster(fb, 15.0 * arcsec, &tm, |x, y, _| truth_ground(x, y, half));

    // HydroRIVERS-like lines, every 90 m with jitter, upstream to downstream.
    let geo = |x: f64, y: f64| tm.to_geo(x, y);
    let jit = |k: i64, s: u64| 10.0 * hash2(SEED ^ s, k, 0);
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    let mut y = half + 1000.0;
    let mut k = 0;
    let split = 0.2 * half;
    while y > coast_y(river_x(y, half), half) - 600.0 {
        let p = geo(river_x(y, half) + jit(k, 11), y + jit(k, 12));
        if y >= split {
            upper.push(p);
        }
        if y <= split + 90.0 {
            lower.push(p);
        }
        y -= 90.0;
        k += 1;
    }
    let join = *lower.first().unwrap();
    let (jx, jy) = tm.to_local(join.0, join.1);
    let mut trib = Vec::new();
    let start = (-0.02 * half, half + 500.0);
    for m in 0..=40 {
        let t = m as f64 / 40.0;
        let x = start.0 + (jx - start.0) * t + 120.0 * (t * 9.0).sin() * (1.0 - t);
        let y = start.1 + (jy - start.1) * t;
        trib.push(if m == 40 { join } else { geo(x + jit(m, 13), y + jit(m, 14)) });
    }
    let rivers = vec![
        GeoRiver { hyriv_id: 1001, next_down: 1002, order: 4, dis_av_cms: FLOWS[0], upland_skm: 900.0, points: upper },
        GeoRiver { hyriv_id: 1002, next_down: 0, order: 4, dis_av_cms: FLOWS[1], upland_skm: 1100.0, points: lower },
        GeoRiver { hyriv_id: 1003, next_down: 1002, order: 2, dis_av_cms: FLOWS[2], upland_skm: 90.0, points: trib },
    ];
    let climate = GeoClimate {
        koppen_class: wi_site::koppen_class("Cfa").unwrap(),
        tmax_c: [18.6, 18.9, 21.4, 25.1, 28.4, 30.4, 31.3, 31.1, 30.1, 27.8, 24.2, 20.3],
        tmin_c: [14.1, 14.6, 16.9, 20.5, 23.6, 25.9, 26.6, 26.4, 25.6, 23.6, 19.6, 15.6],
        ppt_mm: [33.0, 35.0, 68.0, 136.0, 298.0, 456.0, 376.0, 432.0, 327.0, 100.0, 38.0, 26.0],
        swe_mm: [0.0; 12],
        ws_ms: [4.2, 4.0, 3.8, 3.5, 3.4, 3.6, 3.7, 3.4, 3.6, 4.1, 4.3, 4.3],
        srad_wm2: [140.0, 135.0, 145.0, 160.0, 190.0, 195.0, 220.0, 205.0, 195.0, 190.0, 160.0, 145.0],
        elevation_m: 40.0,
        sample_lat: area.center_lat_deg,
        sample_lon: area.center_lon_deg,
    };
    let data = FetchedArea { dem, dem_water_mask, dem_error, far_dem, land_cover, bathymetry, rivers, climate, credits: Vec::new(), ..Default::default() };
    Fixture { area, data }
}
