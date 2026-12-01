//! End to end on real fetched data, offline: wi_fetch's Figueira da Foz
//! fixture (3.6 km at the Mondego mouth, 40.148°N 8.855°W) through the
//! whole conversion into a site file and back.

use wi_fetch::FetchedArea;
use wi_site::{Area, Site, WaterKind};

fn fixture() -> FetchedArea {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../wi_fetch/tests/fixtures/figueira_3600.wifa");
    FetchedArea::load(&p).expect("fixture")
}

#[test]
fn figueira_converts_into_a_playable_site() {
    let area = Area::new(40.148, -8.855, 3600.0);
    let data = fixture();
    let site = wi_convert::convert(&area, &data, &wi_convert::ConvertOptions::default()).expect("convert");

    // Sea on the west edge; the east edge is mostly land (the estuary and
    // the salt pans south of it reach it, so not all).
    let spec = site.water.spec;
    let col = |i: u32, w: WaterKind| (0..spec.ny).filter(|&j| site.water.get(i, j) == w as u8).count() as f32 / spec.ny as f32;
    assert!(col(0, WaterKind::Sea) > 0.8, "west edge sea share {}", col(0, WaterKind::Sea));
    assert!(col(spec.nx - 1, WaterKind::Land) > 0.5, "east edge land share {}", col(spec.nx - 1, WaterKind::Land));

    // Sea below 0, land at least 0.3 m, a sane height range.
    for (k, &w) in site.water.data.iter().enumerate() {
        let h = site.height.data[k];
        if w == WaterKind::Sea as u8 {
            assert!(h < 0.0, "sea cell {k} at {h}");
        } else if w == WaterKind::Land as u8 {
            assert!((0.3..400.0).contains(&h), "land cell {k} at {h}");
        }
    }

    // The Mondego is carved as a river, its surface falling to the sea.
    assert!(site.water.data.contains(&(WaterKind::River as u8)), "no river cells");
    let big = site.rivers.iter().max_by(|a, b| a.mean_flow_m3s.total_cmp(&b.mean_flow_m3s)).expect("a river");
    let s: Vec<f32> = big.points.iter().map(|p| p.surface_m).collect();
    assert!(s.windows(2).all(|w| w[1] <= w[0] + 1e-4), "surface rises downstream");

    // Climate and credits come through.
    assert_eq!(site.climate.koppen_code, "Csb");
    assert!(site.credits.iter().any(|c| c.id.starts_with("copernicus")));

    // The file round-trips.
    let r = wi_convert::checks::check(&site);
    assert!(r.dry_share > 0.3, "dry share {}", r.dry_share);
    let p = std::env::temp_dir().join(format!("wi_real_fixture_{}.hfsite", std::process::id()));
    site.write_file(&p).expect("write");
    let back = Site::read_file(&p).expect("read");
    let _ = std::fs::remove_file(&p);
    assert_eq!(back.height.data, site.height.data);
}
