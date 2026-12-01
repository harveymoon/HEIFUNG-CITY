//! Offline tests on a real fetched area: a 3.6 km coastal square at the
//! Mondego mouth (Figueira da Foz, 40.148°N 8.855°W), fetched once with
//! `wi fetch --lat 40.148 --lon -8.855 --size 3600 --save
//! crates/wi_fetch/tests/fixtures/figueira_3600.wifa` and kept in the repo.
//!
//! `live_fetch_matches_fixture` (ignored by default) fetches the same area
//! through the cache: with a warm cache and `WI_OFFLINE=1` it needs no
//! network.

use wi_fetch::{FetchRequest, FetchedArea, Resample};
use wi_site::{Area, GridSpec};

const LAT: f64 = 40.148;
const LON: f64 = -8.855;

fn fixture() -> FetchedArea {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/figueira_3600.wifa");
    FetchedArea::load(&p).expect("fixture")
}

fn area() -> Area {
    Area::new(LAT, LON, 3600.0)
}

#[test]
fn every_layer_is_there_and_covers_the_map() {
    let d = fixture();
    let req = FetchRequest::new(area());
    let mb = req.map_bounds();
    for (name, r) in [("dem", &d.dem), ("water", &d.dem_water_mask), ("error", &d.dem_error), ("edit", &d.dem_edit), ("fill", &d.dem_fill), ("cover", &d.land_cover)] {
        assert!(!r.is_empty(), "{name}");
        let b = r.bounds();
        assert!(b.west <= mb.west && b.east >= mb.east && b.south <= mb.south && b.north >= mb.north, "{name} {b:?} vs {mb:?}");
    }
    let fb = req.far_bounds();
    for (name, r) in [("far", &d.far_dem), ("far water", &d.far_water_mask), ("gebco", &d.bathymetry)] {
        let b = r.bounds();
        assert!(b.west <= fb.west && b.east >= fb.east && b.south <= fb.south && b.north >= fb.north, "{name} {b:?} vs {fb:?}");
    }
    // GLO-30 at 1", WorldCover at 10 m, GLO-90 at 3", GEBCO at 15".
    assert!((d.dem.dlat * 3600.0 - 1.0).abs() < 1e-9);
    assert!((d.land_cover.dlat * 3600.0 - 0.3).abs() < 1e-9);
    assert!((d.far_dem.dlat * 3600.0 - 3.0).abs() < 1e-9);
    assert!((d.bathymetry.dlat * 3600.0 - 15.0).abs() < 1e-9);
}

#[test]
fn the_coast_is_where_it_should_be() {
    // West of the centre is the Atlantic, east is land.
    let d = fixture();
    let tm = area().projection();
    let spec = GridSpec::centered(3600.0, 100.0);
    let wm = d.dem_water_mask.to_local_grid(&tm, spec, Resample::Nearest, 255.0);
    let h = d.dem.to_local_grid(&tm, spec, Resample::Bilinear, f32::NAN);
    assert!(h.data.iter().all(|v| v.is_finite()), "heights cover the whole map");
    assert_eq!(wm.get(1, 18) as u8, 1, "far west is ocean");
    let east_land = (0..spec.ny).filter(|&j| wm.get(spec.nx - 2, j) as u8 == 0).count();
    assert!(east_land > spec.ny as usize / 2, "east edge is mostly land ({east_land})");
    // WorldCover agrees: water in the west.
    let lc = d.land_cover.to_local_grid(&tm, spec, Resample::Nearest, 0.0);
    assert_eq!(lc.get(1, 18) as u8, 80);
    // GEBCO: the sea floor west of the map is below sea level.
    let (lat, lon) = tm.to_geo(-15_000.0, 0.0);
    assert!(d.bathymetry.sample_bilinear(lat, lon).unwrap() < -10.0);
}

#[test]
fn rivers_and_climate() {
    let d = fixture();
    assert!(!d.rivers.is_empty());
    // The Mondego (a big river, Strahler order 5) reaches the sea here.
    assert!(d.rivers.iter().any(|r| r.order >= 5 && r.dis_av_cms > 20.0), "{:?}", d.rivers.iter().map(|r| (r.order, r.dis_av_cms)).collect::<Vec<_>>());
    for r in &d.rivers {
        assert!(r.points.len() >= 2 && r.hyriv_id > 0);
    }
    let c = &d.climate;
    assert_eq!(wi_site::koppen_code(c.koppen_class), Some("Csb"));
    // Mild Atlantic coast: warm dry summers, wet winters.
    assert!(c.tmax_c[7] > c.tmax_c[0] + 5.0 && c.tmin_c[0] > 3.0);
    assert!(c.ppt_mm[11] > 3.0 * c.ppt_mm[6]);
    assert!(c.srad_wm2[6] > 2.0 * c.srad_wm2[11]);
    let ids: Vec<&str> = d.credits.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["copernicus-glo30", "copernicus-glo90", "esa-worldcover", "gebco", "hydrorivers", "koppen-beck2023", "terraclimate"]);
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
}

#[test]
#[ignore = "uses the download cache (network unless warm; set WI_OFFLINE=1 to forbid it)"]
fn live_fetch_matches_fixture() {
    let f = fixture();
    let d = wi_fetch::fetch(&FetchRequest::new(area()), &wi_fetch::cache::Cache::from_env()).unwrap();
    assert_eq!(d.dem.data, f.dem.data);
    assert_eq!(d.land_cover.data, f.land_cover.data);
    assert_eq!(d.rivers.len(), f.rivers.len());
}
