//! HydroRIVERS v1.0 river lines (rivers draining at least 10 km², or with
//! at least 0.1 m³/s). The continent shapefile zip (20-110 MB) is
//! downloaded once and its `.shp` and `.dbf` extracted into the cache;
//! each area then scans the record bounding boxes and keeps the reaches
//! that touch the map (whole reaches, not clipped). The result per area is
//! cached too.
//!
//! Licence: "freely available for scientific, educational and commercial
//! use" (HydroSHEDS licence agreement), credit "© HydroSHEDS" + citation.

use super::{PlannedRequest, Source};
use crate::cache::Cache;
use crate::cog::MemSource;
use crate::{zip, FetchRequest, FetchedArea, GeoRiver};
use wi_site::GeoBounds;

pub const VERSION: &str = "v1.0 (shapefile, HydroRIVERS_v10)";
const ID: &str = "hydrorivers";

/// HydroSHEDS regions and rough extents (south, north, west, east). They
/// overlap; every region whose box holds the area is read.
pub const REGIONS: [(&str, f64, f64, f64, f64); 9] = [
    ("af", -36.0, 38.0, -26.0, 64.0),
    ("eu", 12.0, 82.0, -32.0, 70.0),
    ("si", 45.0, 82.0, 58.0, 180.0),
    ("as", -13.0, 56.0, 57.0, 180.0),
    ("au", -56.0, 1.0, 95.0, 180.0),
    ("na", 5.0, 62.0, -180.0, -52.0),
    ("ar", 51.0, 84.0, -180.0, -52.0),
    ("sa", -56.0, 15.0, -93.0, -32.0),
    ("gr", 59.0, 84.0, -74.0, -10.0),
];

pub fn zip_url(region: &str) -> String {
    format!("https://data.hydrosheds.org/file/HydroRIVERS/HydroRIVERS_v10_{region}_shp.zip")
}

/// Regions whose box overlaps `b`.
pub fn regions_for(b: GeoBounds) -> Vec<&'static str> {
    // A box across +-180 is tested moved by 360 degrees either way too.
    REGIONS.iter().filter(|r| b.north >= r.1 && b.south <= r.2 && [0.0, -360.0, 360.0].iter().any(|s| b.east + s >= r.3 && b.west + s <= r.4)).map(|r| r.0).collect()
}

pub struct HydroRivers;

impl Source for HydroRivers {
    fn id(&self) -> &'static str {
        ID
    }
    fn plan(&self, req: &FetchRequest) -> Vec<PlannedRequest> {
        let b = if req.far { req.far_bounds() } else { req.map_bounds() };
        regions_for(b)
            .into_iter()
            .map(|r| PlannedRequest { source: ID, what: format!("river lines, continent file '{r}' once (then cached)"), url: zip_url(r), bounds: b })
            .collect()
    }
}

/// Make sure the region's `.shp` and `.dbf` are in the cache; their paths.
fn region_files(region: &str, cache: &Cache) -> anyhow::Result<(std::path::PathBuf, std::path::PathBuf)> {
    let shp_key = format!("{region}/HydroRIVERS_v10_{region}.shp");
    let dbf_key = format!("{region}/HydroRIVERS_v10_{region}.dbf");
    let (shp, dbf) = (cache.path(ID, &shp_key), cache.path(ID, &dbf_key));
    if shp.exists() && dbf.exists() {
        crate::http::count_cache_hit();
        return Ok((shp, dbf));
    }
    let key = format!("{region}/HydroRIVERS_v10_{region}_shp.zip");
    let bytes = cache.whole(ID, &zip_url(region), &key, 200 << 20)?;
    let len = bytes.len() as u64;
    let src = MemSource(bytes);
    let entries = zip::entries(&src, len)?;
    for (ext, dest) in [(".shp", &shp_key), (".dbf", &dbf_key)] {
        let e = entries.iter().find(|e| e.name.ends_with(ext)).ok_or_else(|| anyhow::anyhow!("no {ext} in {}", zip_url(region)))?;
        let data = zip::read_member(&src, e)?;
        cache.put(ID, dest, &data)?;
    }
    // The zip is no longer needed once extracted.
    let _ = std::fs::remove_file(cache.path(ID, &key));
    Ok((shp, dbf))
}

/// The DBF table: field layout and records.
pub struct Dbf<'a> {
    bytes: &'a [u8],
    header_len: usize,
    record_len: usize,
    pub count: usize,
    fields: Vec<(String, usize, usize)>,
}

impl<'a> Dbf<'a> {
    pub fn parse(bytes: &'a [u8]) -> anyhow::Result<Dbf<'a>> {
        anyhow::ensure!(bytes.len() >= 32, "dbf too short");
        let count = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let header_len = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
        let record_len = u16::from_le_bytes([bytes[10], bytes[11]]) as usize;
        let mut fields = Vec::new();
        let mut off = 1; // deletion flag
        let mut p = 32;
        while p + 32 <= header_len && bytes[p] != 0x0D {
            let name = String::from_utf8_lossy(&bytes[p..p + 11]).trim_end_matches('\0').to_string();
            let len = bytes[p + 16] as usize;
            fields.push((name, off, len));
            off += len;
            p += 32;
        }
        Ok(Dbf { bytes, header_len, record_len, count, fields })
    }

    pub fn field(&self, name: &str) -> Option<usize> {
        self.fields.iter().position(|f| f.0 == name)
    }

    /// A numeric field of record `i`.
    pub fn num(&self, i: usize, field: usize) -> f64 {
        let (_, off, len) = &self.fields[field];
        let start = self.header_len + i * self.record_len + off;
        std::str::from_utf8(&self.bytes[start..start + len]).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0.0)
    }
}

/// Reaches whose bounding box overlaps `b`, from a shapefile + DBF.
pub fn scan(shp: &[u8], dbf: &[u8], b: GeoBounds) -> anyhow::Result<Vec<GeoRiver>> {
    let d = Dbf::parse(dbf)?;
    let f = |n: &str| d.field(n).ok_or_else(|| anyhow::anyhow!("HydroRIVERS dbf has no {n}"));
    let (f_id, f_next, f_ord, f_dis, f_up) = (f("HYRIV_ID")?, f("NEXT_DOWN")?, f("ORD_STRA")?, f("DIS_AV_CMS")?, f("UPLAND_SKM")?);
    anyhow::ensure!(shp.len() >= 100 && u32::from_be_bytes(shp[0..4].try_into().unwrap()) == 9994, "not a shapefile");
    let rd = |o: usize| f64::from_le_bytes(shp[o..o + 8].try_into().unwrap());
    let ri = |o: usize| i32::from_le_bytes(shp[o..o + 4].try_into().unwrap());
    let mut out = Vec::new();
    let mut p = 100;
    let mut rec = 0usize;
    while p + 8 <= shp.len() {
        let words = u32::from_be_bytes(shp[p + 4..p + 8].try_into().unwrap()) as usize;
        let c = p + 8;
        let end = c + words * 2;
        anyhow::ensure!(end <= shp.len(), "truncated shapefile");
        if ri(c) == 3 {
            let (xmin, ymin, xmax, ymax) = (rd(c + 4), rd(c + 12), rd(c + 20), rd(c + 28));
            // The box may run past +-180: test it moved by 360 either way too.
            let lon_hit = [0.0, -360.0, 360.0].iter().any(|s| xmax >= b.west + s && xmin <= b.east + s);
            if lon_hit && ymax >= b.south && ymin <= b.north && rec < d.count {
                let parts = ri(c + 36) as usize;
                let npts = ri(c + 40) as usize;
                let pts_at = c + 44 + 4 * parts;
                let points = (0..npts).map(|k| (rd(pts_at + k * 16 + 8), rd(pts_at + k * 16))).collect();
                out.push(GeoRiver {
                    hyriv_id: d.num(rec, f_id) as u64,
                    next_down: d.num(rec, f_next) as u64,
                    order: d.num(rec, f_ord) as u8,
                    dis_av_cms: d.num(rec, f_dis) as f32,
                    upland_skm: d.num(rec, f_up) as f32,
                    points,
                });
            }
        }
        rec += 1;
        p = end;
    }
    orient(&mut out);
    Ok(out)
}

/// Make every reach run upstream to downstream: its last point should meet
/// the first point of its `next_down` reach (HydroRIVERS lines are drawn
/// that way already; this checks and fixes any that are not).
pub fn orient(rivers: &mut [GeoRiver]) {
    let firsts: std::collections::HashMap<u64, (f64, f64)> = rivers.iter().filter_map(|r| Some((r.hyriv_id, *r.points.first()?))).collect();
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6;
    for r in rivers.iter_mut() {
        let (Some(&first), Some(&last)) = (r.points.first(), r.points.last()) else { continue };
        if let Some(&down) = firsts.get(&r.next_down) {
            if !near(last, down) && near(first, down) {
                r.points.reverse();
            }
        }
    }
}

/// Reaches over the far bounds (the map bounds without far land): the
/// converter routes water over the whole far land and takes from these
/// lines only the flow of the rivers that enter it from outside.
pub fn fetch(req: &FetchRequest, cache: &Cache, out: &mut FetchedArea) -> anyhow::Result<()> {
    let b = if req.far { req.far_bounds() } else { req.map_bounds() };
    let key = format!("areas/{:.5}_{:.5}_{:.5}_{:.5}.bin", b.south, b.west, b.north, b.east);
    if let Some(bytes) = cache.get(ID, &key) {
        crate::http::count_cache_hit();
        out.rivers = bincode::deserialize(&bytes)?;
        return Ok(());
    }
    let mut all: Vec<GeoRiver> = Vec::new();
    for region in regions_for(b) {
        let (shp, dbf) = region_files(region, cache)?;
        let rivers = scan(&std::fs::read(shp)?, &std::fs::read(dbf)?, b)?;
        for r in rivers {
            if !all.iter().any(|a| a.hyriv_id == r.hyriv_id) {
                all.push(r);
            }
        }
    }
    all.sort_by_key(|r| r.hyriv_id);
    cache.put(ID, &key, &bincode::serialize(&all)?)?;
    out.rivers = all;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions() {
        assert_eq!(regions_for(GeoBounds { south: 22.2, west: 114.1, north: 22.4, east: 114.3 }), vec!["as"]);
        assert!(regions_for(GeoBounds { south: 52.0, west: 4.0, north: 52.2, east: 4.3 }).contains(&"eu"));
        assert!(regions_for(GeoBounds { south: -41.4, west: 174.7, north: -41.2, east: 174.9 }).contains(&"au"));
    }

    #[test]
    fn orients_downstream() {
        let mut r = vec![
            GeoRiver { hyriv_id: 1, next_down: 2, points: vec![(1.0, 1.0), (0.0, 0.0)], ..Default::default() },
            GeoRiver { hyriv_id: 2, next_down: 0, points: vec![(1.0, 1.0), (2.0, 2.0)], ..Default::default() },
        ];
        // Reach 1's first point meets reach 2's start: reach 1 is backwards.
        orient(&mut r);
        assert_eq!(r[0].points, vec![(0.0, 0.0), (1.0, 1.0)]);
    }
}
