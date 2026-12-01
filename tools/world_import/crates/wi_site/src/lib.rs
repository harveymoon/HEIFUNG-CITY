//! # wi_site: the HEIFUNG://CITY site file
//!
//! A site file (`*.hfsite`) holds one real place, cleaned up and converted
//! into what the game's landscape needs. It is the contract between the
//! import tool (fetch + convert), the world-select app and, later, the game
//! (plan R1a: the landscape reads heights from it; saves keep a copy, so a
//! city loads without the network and always gets the same ground).
//!
//! What is in it:
//! - **Area** ([`Area`]): centre latitude/longitude, the square map's side in
//!   metres, the far-land radius and the local projection ([`projection`]:
//!   Transverse Mercator on WGS84 centred on the site; x east, y north,
//!   metres, origin at the centre: the game's `Vec2` frame).
//! - **Height** at 10 m spacing, metres above *local sea level* (the game's
//!   water is at 0 m), with the source, its resolution, datum and offset
//!   ([`HeightInfo`]). Under water the grid holds the bed.
//! - **Water**: a [`WaterKind`] grid (land, sea, lake, river, tidal), a lake
//!   id grid with [`Lake`] levels, and [`River`] centre lines with width,
//!   surface and bed heights, discharge and Strahler order.
//! - **Land cover** (ESA WorldCover codes) and **tree cover** (0-100 %).
//! - **Sea floor** near the coast (GEBCO, coarse, optional).
//! - **Climate** ([`Climate`]): Köppen class and monthly normals.
//! - **Far land** out to ~20 km at ~90 m (optional).
//! - **Credits** with source versions, and a content **fingerprint**.
//!
//! Byte layout, sections and fingerprint: see [`io`]. Grid layout: see
//! [`grid`].
//!
//! ```no_run
//! use wi_site::{Area, Site};
//! let mut site = Site::blank(Area::new(22.3, 114.2, 3600.0));
//! site.height.set(10, 10, 4.5);
//! site.write_file("example.hfsite").unwrap();
//! let back = Site::read_file("example.hfsite").unwrap();
//! assert_eq!(back, site);
//! ```

pub mod climate;
pub mod credits;
pub mod grid;
pub mod io;
mod model;
pub mod projection;

pub use climate::{koppen_class, koppen_code, Climate, Monthly, KOPPEN_CODES};
pub use credits::Credit;
pub use grid::{DType, Grid, GridSpec, Sample};
pub use io::{parse_header, read_header, Encoding, Section, SiteHeader, EXTENSION, FORMAT_MAJOR, FORMAT_MINOR, MAGIC};
pub use model::*;
pub use projection::{GeoBounds, LocalTm, Projection};

/// A small made-up site with every section filled: a coast to the south, a
/// lake, a river, a wood, sea floor and far land. For tests here, in the
/// other lanes and in the game's loader tests. Deterministic.
pub fn example_site(size_m: f64) -> Site {
    let mut s = Site::blank(Area::new(22.3, 114.2, size_m));
    s.notes.push("synthetic example site, not real data".into());
    let spec = s.height.spec;
    let half = size_m / 2.0;
    s.lakes.push(Lake { id: 1, level_m: 0.0, area_m2: 0.0, max_depth_m: 6.0, source: "esa-worldcover".into() });
    let (lx, ly, lr) = (0.25 * half, 0.3 * half, 0.12 * half);
    let mut lake_cells = 0u32;
    for j in 0..spec.ny {
        for i in 0..spec.nx {
            let (x, y) = spec.pos(i, j);
            let coast = -0.45 * half + 0.08 * half * (x / half * 3.0).sin();
            let d_lake = ((x - lx).powi(2) + (y - ly).powi(2)).sqrt();
            let mut h = 1.2 + (y - coast).max(0.0) * 0.01 + 3.0 * (x * 0.004).sin() * (y * 0.003).cos();
            let mut w = WaterKind::Land;
            if y < coast {
                w = WaterKind::Sea;
                h = -(coast - y) * 0.02 - 1.0;
            } else if d_lake < lr {
                w = WaterKind::Lake;
                h = -6.0 * (1.0 - d_lake / lr);
                s.lake_id.set(i, j, 1);
                lake_cells += 1;
            }
            s.height.set(i, j, h as f32);
            s.water.set(i, j, w as u8);
            let wood = x < -0.3 * half && y > 0.0;
            s.land_cover.set(
                i,
                j,
                match w {
                    WaterKind::Land if wood => land_cover::TREES,
                    WaterKind::Land => land_cover::GRASSLAND,
                    _ => land_cover::WATER,
                },
            );
            s.tree_cover.set(i, j, if wood && w == WaterKind::Land { 40 + ((i * 7 + j * 13) % 50) as u8 } else { 0 });
        }
    }
    s.lakes[0].area_m2 = lake_cells as f32 * (spec.spacing_m * spec.spacing_m) as f32;
    s.rivers.push(River {
        source_id: 40_000_001,
        stream: false,
        order: 4,
        mean_flow_m3s: 35.0,
        upstream_area_km2: 900.0,
        points: (0..=10)
            .map(|k| {
                let t = k as f32 / 10.0;
                RiverPoint { x: (-0.1 * half) as f32 + 200.0 * (t * 6.0).sin(), y: half as f32 * (1.0 - 1.4 * t), width_m: 30.0 + 20.0 * t, surface_m: 0.0, bed_m: -2.5 }
            })
            .collect(),
        ..Default::default()
    });
    let sea = GridSpec::centered(size_m + 4000.0, SEA_FLOOR_SPACING_M);
    let mut sea_floor = Grid::filled(sea, 0.0f32);
    for j in 0..sea.ny {
        for i in 0..sea.nx {
            let (_, y) = sea.pos(i, j);
            sea_floor.set(i, j, ((-0.45 * half - y) * 0.02).max(0.0) as f32);
        }
    }
    s.sea_floor = Some(sea_floor);
    let far = GridSpec::centered(2.0 * DEFAULT_FAR_RADIUS_M, FAR_SPACING_M * 4.0);
    let mut fh = Grid::filled(far, 0.0f32);
    let mut fw = Grid::filled(far, 0u8);
    for j in 0..far.ny {
        for i in 0..far.nx {
            let (x, y) = far.pos(i, j);
            let r = (x * x + y * y).sqrt();
            let sea_here = y < -0.45 * half;
            fh.set(i, j, if sea_here { (-(-0.45 * half - y) * 0.02 - 1.0) as f32 } else { (2.0 + (r - half).max(0.0) * 0.02) as f32 });
            fw.set(i, j, if sea_here { WaterKind::Sea as u8 } else { 0 });
        }
    }
    s.far = Some(FarLand { height: fh, water: fw });
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_is_exact() {
        let site = example_site(1200.0);
        let bytes = site.to_bytes().unwrap();
        let back = Site::from_bytes(&bytes).unwrap();
        assert_eq!(back, site);
    }

    #[test]
    fn bytes_are_deterministic() {
        let a = example_site(1200.0).to_bytes().unwrap();
        let b = example_site(1200.0).to_bytes().unwrap();
        assert_eq!(a, b);
        // Writing what was read gives the same bytes again.
        let c = Site::from_bytes(&a).unwrap().to_bytes().unwrap();
        assert_eq!(a, c);
    }

    #[test]
    fn fingerprint_tracks_content() {
        let site = example_site(600.0);
        let (h1, _) = parse_header(&site.to_bytes().unwrap()).unwrap();
        let mut moved = site.clone();
        moved.height.set(3, 3, 99.0);
        let (h2, _) = parse_header(&moved.to_bytes().unwrap()).unwrap();
        assert!(h1.fingerprint.starts_with("sha256:") && h1.fingerprint.len() == 7 + 64);
        assert_ne!(h1.fingerprint, h2.fingerprint);
    }

    #[test]
    fn corruption_is_caught() {
        let bytes = example_site(600.0).to_bytes().unwrap();
        let mut bad = bytes.clone();
        bad[0] = b'X';
        assert!(Site::from_bytes(&bad).is_err());
        let mut bad = bytes.clone();
        bad.truncate(bytes.len() - 3);
        assert!(Site::from_bytes(&bad).is_err());
        let mut bad = bytes.clone();
        bad[8] = 9; // newer major
        assert!(Site::from_bytes(&bad).is_err());
        let mut bad = bytes.clone();
        let last = bad.len() - 1;
        bad.push(0);
        bad.swap(last, last + 1);
        assert!(Site::from_bytes(&bad).is_err());
    }

    /// A file written by the 1.0 tool (2026-11-30, `wi convert --synthetic
    /// --size 600`) must keep reading and verifying, whatever is added later.
    #[test]
    fn v1_0_files_still_verify() {
        let bytes = include_bytes!("../tests/fixtures/v1_0_example_600.hfsite");
        let (h, _) = parse_header(bytes).unwrap();
        assert_eq!((h.format_major, h.format_minor), (1, 0));
        let site = Site::from_bytes(bytes).expect("a 1.0 file reads and its fingerprint verifies");
        assert_eq!(site.rivers.len(), 1);
        assert!(!site.rivers[0].seasonal && site.rivers[0].next_down == 0);
        // And it is still checked: one changed height byte is caught.
        let mut bad = bytes.to_vec();
        let n = bad.len();
        bad[n / 2] ^= 0x55;
        assert!(Site::from_bytes(&bad).is_err());
    }

    /// A later minor version may add header fields and sections this reader
    /// does not know: the file must still read and verify (the fingerprint
    /// covers the stored header bytes), and tampering is still caught.
    #[test]
    fn newer_minor_with_unknown_fields_verifies() {
        let site = example_site(600.0);
        let bytes = site.to_bytes().unwrap();
        let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let text = std::str::from_utf8(&bytes[16..16 + len]).unwrap();
        // What a 1.2 writer would do: a new field before `sections`, a new
        // minor, and a fingerprint over its own header bytes.
        let text = text.replace("format_minor: 1,", "format_minor: 2,").replace(
            "
  sections: [",
            "
  future_field: \"hello\",
  sections: [",
        );
        let old_fp = parse_header(&bytes).unwrap().0.fingerprint;
        let rebuild = |text: &str| {
            let mut out = bytes[..12].to_vec();
            out[10] = 2;
            out.extend_from_slice(&(text.len() as u32).to_le_bytes());
            out.extend_from_slice(text.as_bytes());
            out.extend_from_slice(&bytes[16 + len..]);
            out
        };
        // With the old fingerprint the changed header is refused...
        let err = Site::from_bytes(&rebuild(&text)).unwrap_err().to_string();
        assert!(err.contains("fingerprint mismatch"), "{err}");
        // ...and with the fingerprint a 1.2 writer would store it reads.
        let new_fp = err.rsplit("content is ").next().unwrap().trim().to_string();
        let fixed = text.replace(&old_fp, &new_fp);
        let back = Site::from_bytes(&rebuild(&fixed)).expect("newer minor reads");
        assert_eq!(back.height, site.height);
    }

    #[test]
    fn river_flags_and_links_round_trip() {
        let mut site = example_site(600.0);
        // Without links the optional section is not written.
        let (h, _) = parse_header(&site.to_bytes().unwrap()).unwrap();
        assert_eq!((h.format_major, h.format_minor), (1, 1));
        assert!(!h.sections.iter().any(|s| s.name == "river_links"));
        let mut second = site.rivers[0].clone();
        second.source_id = 7;
        second.seasonal = true;
        site.rivers[0].next_down = 7;
        site.rivers.push(second);
        let bytes = site.to_bytes().unwrap();
        let (h, _) = parse_header(&bytes).unwrap();
        assert!(h.sections.iter().any(|s| s.name == "river_links"));
        let back = Site::from_bytes(&bytes).unwrap();
        assert_eq!(back, site);
        assert!(back.rivers[1].seasonal && !back.rivers[0].seasonal && back.rivers[0].next_down == 7);
    }

    #[test]
    fn header_is_readable_ron() {
        let bytes = example_site(600.0).to_bytes().unwrap();
        let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let text = std::str::from_utf8(&bytes[16..16 + len]).unwrap();
        assert!(text.contains("koppen_code: \"Cfb\""), "{text}");
        assert!(text.contains("LocalTransverseMercator"));
    }

    #[test]
    fn full_size_map_fits_the_budget() {
        // 10.8 km at 10 m: 1081² samples. The plan budgets ~3-5 MB per save
        // at 15.6 km; a real site compresses worse than this one, so only
        // a loose bound here.
        let site = example_site(10_800.0);
        assert_eq!(site.height.spec.nx, 1081);
        let bytes = site.to_bytes().unwrap();
        assert!(bytes.len() < 12 << 20, "{} bytes", bytes.len());
    }

    #[test]
    fn validate_rejects_bad_sites() {
        let mut s = example_site(600.0);
        s.tree_cover.data[0] = 101;
        assert!(s.to_bytes().is_err());
        let mut s = example_site(600.0);
        s.lake_id.data[0] = 7;
        assert!(s.validate().is_err());
        let mut s = example_site(600.0);
        s.climate.koppen_code = "Af".into();
        assert!(s.validate().is_err());
    }

    #[test]
    fn koppen_table() {
        assert_eq!(koppen_code(1), Some("Af"));
        assert_eq!(koppen_code(15), Some("Cfb"));
        assert_eq!(koppen_code(30), Some("EF"));
        assert_eq!(koppen_code(0), None);
        assert_eq!(koppen_class("Dfc"), Some(27));
    }

    #[test]
    fn grid_layout() {
        let g = GridSpec::centered(3600.0, 10.0);
        assert_eq!((g.nx, g.ny), (361, 361));
        assert_eq!(g.pos(0, 0), (-1800.0, -1800.0));
        assert_eq!(g.pos(360, 360), (1800.0, 1800.0));
        assert_eq!(g.index(1, 2), 2 * 361 + 1);
        let mut h = Grid::filled(g, 0.0f32);
        h.set(1, 0, 10.0);
        assert!((h.sample(-1795.0, -1800.0) - 5.0).abs() < 1e-5);
    }
}
