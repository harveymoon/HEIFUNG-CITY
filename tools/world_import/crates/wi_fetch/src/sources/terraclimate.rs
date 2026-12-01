//! TerraClimate v1.1 monthly climate, 1991-2020 normals, from the
//! Climatology Lab's THREDDS server by OPeNDAP: per variable one small
//! ASCII query of 5x5 cells (~4 km each) x 360 months around the centre.
//! The nearest cell with data (land) is used and its months averaged.
//!
//! Why not the server's ready-made 1991-2020 "climatology" files: on
//! 2026-11-30 they held January only (other months fill values).
//!
//! Licence: the files say CC BY 4.0 (v1.1); the plan's "CC0" was the old
//! version. Commercial use is fine with the credit line.

use super::{PlannedRequest, Source};
use crate::cache::Cache;
use crate::{FetchRequest, FetchedArea};

pub const VERSION: &str = "v1.1, 1991-2020 mean of monthly data";
pub const LICENCE: &str = "CC BY 4.0";
pub const CREDIT_LINE: &str = "Climate normals: TerraClimate v1.1 (Abatzoglou, J.T. et al. 2018, Scientific Data 5, 170191; Abatzoglou et al. 2026, TerraClimate v1.1).";
const ID: &str = "terraclimate";
/// The same THREDDS server answers over https on the standard port
/// (checked 2026-11-30; before, plain http on port 8080 was used). Cached
/// replies are keyed by variable and cell, so the older cache still hits.
const BASE: &str = "https://thredds.northwestknowledge.net/thredds/dodsC";
/// Months since 1950-01 of 1991-01 and 2020-12.
const T0: usize = (1991 - 1950) * 12;
const T1: usize = (2020 - 1950) * 12 + 11;
/// Half-width of the cell window searched for land.
const R: i64 = 2;

pub const VARS: [&str; 6] = ["tmax", "tmin", "ppt", "swe", "ws", "srad"];

pub fn dataset_url(var: &str) -> String {
    format!("{BASE}/agg_terraclimate_{var}_1950_CurrentYear_GLOBE.nc")
}

pub struct TerraClimate;

impl Source for TerraClimate {
    fn id(&self) -> &'static str {
        ID
    }
    fn plan(&self, req: &FetchRequest) -> Vec<PlannedRequest> {
        VARS.iter().map(|v| PlannedRequest { source: ID, what: format!("{v}: 5x5 cells x 360 months (OPeNDAP ASCII)"), url: dataset_url(v), bounds: req.map_bounds() }).collect()
    }
}

/// Numbers after the `name[...]` header line of an OPeNDAP ASCII reply,
/// for one array (stops at the next blank line).
pub fn parse_ascii_array(text: &str, name: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut on = false;
    for line in text.lines() {
        let t = line.trim();
        if !on {
            if t.starts_with(name) && t.contains('[') && !t.contains('=') {
                on = true;
                // `lat[1]` style replies put values on the next line; a
                // header line never holds values after a comma.
            }
            continue;
        }
        if t.is_empty() {
            break;
        }
        // Lines like "[0][1], 1, 2, 3" or "1.5, 2.5".
        let body = if t.starts_with('[') { t.split_once(',').map(|x| x.1).unwrap_or("") } else { t };
        out.extend(body.split(',').filter_map(|s| s.trim().parse::<f64>().ok()));
    }
    out
}

/// `scale_factor`, `add_offset`, `_FillValue` of a variable from its DAS.
fn attributes(das: &str, var: &str) -> (f64, f64, f64) {
    let mut scale = 1.0;
    let mut offset = 0.0;
    let mut fill = f64::NAN;
    let mut inside = false;
    for line in das.lines() {
        let t = line.trim();
        if t == format!("{var} {{") {
            inside = true;
            continue;
        }
        if inside {
            if t == "}" {
                break;
            }
            let val = || t.split_whitespace().last().and_then(|s| s.trim_end_matches(';').parse::<f64>().ok());
            if t.contains(" scale_factor ") {
                scale = val().unwrap_or(1.0);
            } else if t.contains(" add_offset ") {
                offset = val().unwrap_or(0.0);
            } else if t.contains(" _FillValue ") {
                fill = val().unwrap_or(f64::NAN);
            }
        }
    }
    (scale, offset, fill)
}

fn get_text(cache: &Cache, url: &str, key: &str) -> anyhow::Result<String> {
    Ok(String::from_utf8_lossy(&cache.whole(ID, url, key, 8 << 20)?).into_owned())
}

/// The grid axes: (lat of row 0, lat step, lon of col 0, lon step, rows, cols).
fn axes(cache: &Cache) -> anyhow::Result<(f64, f64, f64, f64)> {
    let u = dataset_url("tmax");
    let t = get_text(cache, &format!("{u}.ascii?lat%5B0:1:1%5D,lon%5B0:1:1%5D,time%5B{T0}%5D"), "axes.txt")?;
    let lat = parse_ascii_array(&t, "lat");
    let lon = parse_ascii_array(&t, "lon");
    let time = parse_ascii_array(&t, "time");
    anyhow::ensure!(lat.len() == 2 && lon.len() == 2 && time.len() == 1, "TerraClimate: unexpected axes reply");
    // 1991-01-01 is 33237 days after 1900-01-01.
    anyhow::ensure!((time[0] - 33237.0).abs() < 32.0, "TerraClimate: month {T0} is day {} (expected Jan 1991)", time[0]);
    Ok((lat[0], lat[1] - lat[0], lon[0], lon[1] - lon[0]))
}

/// Row and column of the cell at the middle of the 5x5 window for a place.
/// The grid goes once round the globe from 180 W; next to the +-180 degree
/// line the window is moved inward so that it stays on the grid (at most
/// two cells, about 7 km: nothing for a climate normal), instead of asking
/// the server for columns that do not exist. (Rows: the grid starts near
/// 81.5 N; further north there is no data.)
pub fn window_centre(lat: f64, lon: f64, lat0: f64, dlat: f64, lon0: f64, dlon: f64) -> anyhow::Result<(i64, i64)> {
    let cols = (360.0 / dlon.abs()).round() as i64;
    let row = ((lat - lat0) / dlat).round() as i64;
    let col = (((lon - lon0) / dlon).round() as i64).rem_euclid(cols);
    anyhow::ensure!(row - R >= 0, "TerraClimate: no data this far north");
    Ok((row, col.clamp(R, cols - 1 - R)))
}

pub fn fetch(req: &FetchRequest, cache: &Cache, out: &mut FetchedArea) -> anyhow::Result<()> {
    let (lat0, dlat, lon0, dlon) = axes(cache)?;
    let (lat, lon) = (req.area.center_lat_deg, req.area.center_lon_deg);
    let (row, col) = window_centre(lat, lon, lat0, dlat, lon0, dlon)?;
    let n = (2 * R + 1) as usize;
    // Per variable: 12 monthly means for each of the n*n cells (None = sea).
    let mut per_var: Vec<Vec<Option<[f32; 12]>>> = Vec::new();
    for var in VARS {
        let u = dataset_url(var);
        let das = get_text(cache, &format!("{u}.das"), &format!("{var}.das"))?;
        let (scale, offset, fill) = attributes(&das, var);
        let q = format!("{u}.ascii?{var}%5B{T0}:1:{T1}%5D%5B{}:1:{}%5D%5B{}:1:{}%5D", row - R, row + R, col - R, col + R);
        let key = format!("{var}_r{row}_c{col}_R{R}_{T0}-{T1}.txt");
        let text = get_text(cache, &q, &key)?;
        let v = parse_ascii_array(&text, &format!("{var}.{var}"));
        let months = T1 - T0 + 1;
        anyhow::ensure!(v.len() == months * n * n, "TerraClimate {var}: {} values, expected {}", v.len(), months * n * n);
        let mut cells = Vec::new();
        for k in 0..n * n {
            let mut sum = [0.0f64; 12];
            let mut cnt = [0u32; 12];
            for t in 0..months {
                let raw = v[t * n * n + k];
                if raw == fill || raw.is_nan() {
                    continue;
                }
                sum[t % 12] += raw * scale + offset;
                cnt[t % 12] += 1;
            }
            // A cell counts if every month has most of its 30 years.
            cells.push(cnt.iter().all(|&c| c >= 25).then(|| std::array::from_fn(|m| (sum[m] / cnt[m] as f64) as f32)));
        }
        per_var.push(cells);
    }
    // Nearest cell where every variable has data.
    let mut best: Option<(i64, usize)> = None;
    for k in 0..n * n {
        if per_var.iter().all(|c| c[k].is_some()) {
            let (dr, dc) = ((k / n) as i64 - R, (k % n) as i64 - R);
            let d2 = dr * dr + dc * dc;
            if best.is_none_or(|(bd, _)| d2 < bd) {
                best = Some((d2, k));
            }
        }
    }
    let (_, k) = best.ok_or_else(|| anyhow::anyhow!("TerraClimate: no land cell within ~10 km of the centre"))?;
    let get = |i: usize| per_var[i][k].unwrap();
    let c = &mut out.climate;
    c.tmax_c = get(0);
    c.tmin_c = get(1);
    c.ppt_mm = get(2);
    c.swe_mm = get(3);
    c.ws_ms = get(4);
    c.srad_wm2 = get(5);
    c.sample_lat = lat0 + (row + (k / n) as i64 - R) as f64 * dlat;
    c.sample_lon = lon0 + (col + (k % n) as i64 - R) as f64 * dlon;
    // Height at the sample from the DEM fetched before (GLO-30, else GLO-90).
    c.elevation_m = out.dem.sample_bilinear(c.sample_lat, c.sample_lon).or_else(|| out.far_dem.sample_bilinear(c.sample_lat, c.sample_lon)).unwrap_or(0.0).max(0.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_stays_on_the_grid_at_the_date_line() {
        // The v1.1 axes: 1/30 degree, first cell centre 81.517N 179.983W.
        let (lat0, dlat, lon0, dlon) = (81.51652777766667, -1.0 / 30.0, -179.98347222222134, 1.0 / 30.0);
        // Just east of the line the middle column would be the last one
        // (10799): the window moves two columns in.
        let (row, col) = window_centre(-16.85, 179.99, lat0, dlat, lon0, dlon).unwrap();
        assert_eq!((row, col), (2951, 10797));
        // Just west of it (also when given as a longitude past 180).
        assert_eq!(window_centre(-16.85, -179.98, lat0, dlat, lon0, dlon).unwrap().1, R);
        assert_eq!(window_centre(-16.85, 180.02, lat0, dlat, lon0, dlon).unwrap().1, R);
        // Away from the line nothing moves; too far north is an error.
        assert_eq!(window_centre(40.0, 0.0, lat0, dlat, lon0, dlon).unwrap(), (1245, 5400));
        assert!(window_centre(83.0, 0.0, lat0, dlat, lon0, dlon).is_err());
    }

    #[test]
    fn parses_ascii() {
        let t = "Dataset {\n    Grid {\n     ARRAY:\n        Int16 tmax[time = 2][lat = 1][lon = 2];\n    } tmax;\n} x;\n---------------------------------------------\ntmax.tmax[2][1][2]\n[0][0], 11750, 11730\n[1][0], 11880, -32768\n\ntmax.time[2]\n1.0, 2.0\n";
        assert_eq!(parse_ascii_array(t, "tmax.tmax"), vec![11750.0, 11730.0, 11880.0, -32768.0]);
        assert_eq!(parse_ascii_array(t, "tmax.time"), vec![1.0, 2.0]);
        let a = "lat[2]\n81.5, 81.4\n\nlon[2]\n-179.9, -179.8\n";
        assert_eq!(parse_ascii_array(a, "lat"), vec![81.5, 81.4]);
        assert_eq!(parse_ascii_array(a, "lon"), vec![-179.9, -179.8]);
    }

    #[test]
    fn das_attributes() {
        let das = "Attributes {\n    lat {\n    }\n    tmax {\n        Float64 add_offset -99.0;\n        Int16 _FillValue -32768;\n        Float64 scale_factor 0.01;\n    }\n}";
        assert_eq!(attributes(das, "tmax"), (0.01, -99.0, -32768.0));
    }
}
