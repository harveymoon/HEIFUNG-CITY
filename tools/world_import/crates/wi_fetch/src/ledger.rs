//! Which areas are already in the cache, and what a fetch would cost.
//!
//! - **Ledger**: every fetch that ended without a failed source leaves a
//!   small record in `<cache>/areas/` (centre, map size, far radius). The
//!   app draws those squares on the world map ("nothing to download here")
//!   and [`list`] reads them back.
//! - **Probe** ([`probe`]): runs the fetch with the network forbidden. What
//!   comes out of the cache is in the cache; every source that fails would
//!   have to be downloaded. The result names the missing sources and gives a
//!   rough size for each ([`estimate_bytes`]), so the app can say how much a
//!   place costs *before* anything is downloaded.

use crate::cache::Cache;
use crate::{FetchRequest, FetchedArea};
use wi_site::Area;

const DIR: &str = "areas";

fn key(area: &Area) -> String {
    format!("{:.5}_{:.5}_{:.0}_{:.0}.txt", area.center_lat_deg, area.center_lon_deg, area.size_m, area.far_radius_m).replace('-', "m")
}

/// Remember that `area` is fully in the cache.
pub fn record(cache: &Cache, area: &Area) -> anyhow::Result<()> {
    let text = format!("{} {} {} {}\n", area.center_lat_deg, area.center_lon_deg, area.size_m, area.far_radius_m);
    cache.put(DIR, &key(area), text.as_bytes())?;
    Ok(())
}

/// Is this exact area (same centre, size and far radius) on record?
pub fn has(cache: &Cache, area: &Area) -> bool {
    cache.path(DIR, &key(area)).exists()
}

/// Every area on record, sorted by file name.
pub fn list(cache: &Cache) -> Vec<Area> {
    let mut names: Vec<std::path::PathBuf> = match std::fs::read_dir(cache.root.join(DIR)) {
        Ok(rd) => rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "txt")).collect(),
        Err(_) => return Vec::new(),
    };
    names.sort();
    names
        .iter()
        .filter_map(|p| {
            let t = std::fs::read_to_string(p).ok()?;
            let v: Vec<f64> = t.split_whitespace().filter_map(|s| s.parse().ok()).collect();
            (v.len() == 4).then(|| {
                let mut a = Area::new(v[0], v[1], v[2]);
                a.far_radius_m = v[3];
                a
            })
        })
        .collect()
}

/// What a fetch of an area still has to download.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Probe {
    /// Sources not (or not fully) in the cache, with a rough size in bytes.
    pub missing: Vec<(String, u64)>,
}

impl Probe {
    pub fn in_cache(&self) -> bool {
        self.missing.is_empty()
    }

    pub fn bytes(&self) -> u64 {
        self.missing.iter().map(|m| m.1).sum()
    }

    /// "nothing to download (in the cache)" or "about 14 MB to download
    /// (heights, land cover)".
    pub fn summary(&self) -> String {
        if self.in_cache() {
            return "nothing to download: this area is in the cache".into();
        }
        let names: Vec<&str> = self.missing.iter().map(|m| plain_name(&m.0)).collect();
        format!("about {:.0} MB to download ({})", (self.bytes() as f64 / 1e6).max(1.0), names.join(", "))
    }
}

/// A source id in plain words.
pub fn plain_name(id: &str) -> &'static str {
    match id {
        "copernicus-glo30" => "heights",
        "copernicus-glo90" => "far land",
        "esa-worldcover" => "land cover",
        "gebco" => "sea floor",
        "jrc-gsw" => "surface water",
        "hydrorivers" => "river flow, once per continent",
        "koppen-beck2023" => "climate map, once",
        "terraclimate" => "climate",
        "osm-waterways" => "OpenStreetMap waterways",
        _ => "other data",
    }
}

/// A rough download size for one source of one area, bytes: typical
/// numbers from the test set (README "Fetching"). The two "once" files
/// cost nothing when they are already in the cache.
pub fn estimate_bytes(id: &str, req: &FetchRequest, cache: &Cache) -> u64 {
    const MB: u64 = 1_000_000;
    match id {
        "copernicus-glo30" => 4 * MB,
        "copernicus-glo90" => 3 * MB,
        "esa-worldcover" => 5 * MB,
        "gebco" | "jrc-gsw" | "terraclimate" | "osm-waterways" => MB / 2,
        "hydrorivers" => {
            let b = if req.far { req.far_bounds() } else { req.map_bounds() };
            let need = crate::sources::hydrorivers::regions_for(b).into_iter().filter(|r| !cache.path("hydrorivers", &format!("{r}/HydroRIVERS_v10_{r}.shp")).exists()).count();
            need as u64 * 60 * MB
        }
        "koppen-beck2023" => {
            if cache.path("koppen-beck2023", "koppen_geiger_1991_2020_0p00833333.tif").exists() {
                MB / 10
            } else {
                8 * MB
            }
        }
        _ => MB,
    }
}

/// Ask the cache what a fetch of `req` would still download. Nothing is
/// downloaded; takes well under a second.
pub fn probe(req: &FetchRequest, cache: &Cache) -> Probe {
    // (An area recorded before the OpenStreetMap guide existed may lack
    // its waterways.)
    if has(cache, &req.area) && (!req.osm || crate::sources::osm::in_cache(req, cache)) {
        return Probe::default();
    }
    let _offline = crate::http::forbid_network();
    let mut missing = Vec::new();
    let mut out = FetchedArea::default();
    for (id, required, f) in crate::steps(req) {
        let _ = required;
        if f(req, cache, &mut out).is_err() {
            missing.push((id.to_string(), estimate_bytes(id, req, cache)));
        }
    }
    let p = Probe { missing };
    if p.in_cache() {
        let _ = record(cache, &req.area);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ledger_round_trip() {
        let dir = std::env::temp_dir().join(format!("wi_ledger_{}", std::process::id()));
        let cache = Cache::at(&dir);
        let mut a = Area::new(-22.67, 14.56, 10_800.0);
        a.far_radius_m = 15_000.0;
        assert!(!has(&cache, &a) && list(&cache).is_empty());
        record(&cache, &a).unwrap();
        record(&cache, &Area::new(33.792, -118.38, 15_600.0)).unwrap();
        assert!(has(&cache, &a));
        assert!(!has(&cache, &Area::new(-22.67, 14.56, 3600.0)));
        let l = list(&cache);
        assert_eq!(l.len(), 2);
        assert!(l.contains(&a));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn probe_of_an_empty_cache_names_every_source() {
        let dir = std::env::temp_dir().join(format!("wi_probe_{}", std::process::id()));
        let cache = Cache::at(&dir);
        let req = FetchRequest::new(Area::new(40.7, 0.78, 3600.0));
        let p = probe(&req, &cache);
        assert!(!p.in_cache());
        assert!(p.missing.iter().any(|m| m.0 == "copernicus-glo30"));
        assert!(p.bytes() > 10_000_000, "{p:?}");
        assert!(p.summary().starts_with("about "), "{}", p.summary());
        assert!(!has(&cache, &req.area));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
