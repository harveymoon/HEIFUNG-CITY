//! Koppen-Geiger classes 1991-2020 at 1 km (Beck et al. 2023, V2, CC BY
//! 4.0) from figshare. The zip (about 130 MB) holds every period and
//! resolution; we read its directory and then only the one member we need,
//! by range requests. If that member is stored (not deflated) we even read
//! only the area's tiles of it; otherwise it is extracted once into the
//! cache.

use super::{PlannedRequest, Source};
use crate::cache::Cache;
use crate::cog::{ByteSource, FileSource, HttpSource, Tiff};
use crate::{zip, FetchRequest, FetchedArea};
use wi_site::GeoBounds;

pub const VERSION: &str = "V2 (2023), 1991-2020, 0.0083333° (1 km)";
const ID: &str = "koppen-beck2023";
/// figshare article of the dataset.
pub const ARTICLE_API: &str = "https://api.figshare.com/v2/articles/21789074";
const ZIP_NAME: &str = "koppen_geiger_tif.zip";

pub struct Koppen;

impl Source for Koppen {
    fn id(&self) -> &'static str {
        ID
    }
    fn plan(&self, req: &FetchRequest) -> Vec<PlannedRequest> {
        vec![PlannedRequest { source: ID, what: "Koppen 1991-2020 1 km: zip directory + one member, once, then cached".into(), url: ARTICLE_API.into(), bounds: req.map_bounds() }]
    }
}

/// A slice of another source (a stored zip member).
struct Offset<'a> {
    inner: &'a dyn ByteSource,
    base: u64,
}

impl ByteSource for Offset<'_> {
    fn read(&self, start: u64, len: u64) -> anyhow::Result<Vec<u8>> {
        self.inner.read(self.base + start, len)
    }
    fn name(&self) -> String {
        format!("{} @{}", self.inner.name(), self.base)
    }
}

/// The zip's download URL and size, from the figshare API (cached).
fn zip_location(cache: &Cache) -> anyhow::Result<(String, u64)> {
    let json = cache.whole(ID, ARTICLE_API, "article.json", 1 << 20)?;
    let text = String::from_utf8_lossy(&json);
    // Tiny scan instead of a JSON dependency: find the file object by name.
    let at = text
        .find(&format!("\"name\":\"{ZIP_NAME}\""))
        .or_else(|| text.find(&format!("\"name\": \"{ZIP_NAME}\"")))
        .ok_or_else(|| anyhow::anyhow!("{ZIP_NAME} not listed in the figshare article"))?;
    let obj_start = text[..at].rfind('{').unwrap_or(0);
    let obj_end = at + text[at..].find('}').unwrap_or(text.len() - at);
    let obj = &text[obj_start..obj_end];
    let field = |k: &str| -> Option<String> {
        let i = obj.find(&format!("\"{k}\""))? + k.len() + 2;
        let rest = obj[i..].trim_start_matches([':', ' ']);
        Some(if let Some(r) = rest.strip_prefix('"') { r[..r.find('"')?].to_string() } else { rest.split([',', '}']).next()?.trim().to_string() })
    };
    let url = field("download_url").ok_or_else(|| anyhow::anyhow!("no download_url for {ZIP_NAME}"))?;
    let size: u64 = field("size").and_then(|s| s.parse().ok()).ok_or_else(|| anyhow::anyhow!("no size for {ZIP_NAME}"))?;
    Ok((url, size))
}

/// Pick the 1991-2020 1 km member.
fn pick(entries: &[zip::Entry]) -> Option<&zip::Entry> {
    entries.iter().find(|e| e.name.contains("1991_2020") && e.name.contains("0p00833333") && e.name.ends_with(".tif") && !e.name.contains("conf"))
}

/// Read the class raster over `b`.
pub fn read_classes(b: GeoBounds, cache: &Cache) -> anyhow::Result<crate::GeoRaster> {
    let extracted = cache.path(ID, "koppen_geiger_1991_2020_0p00833333.tif");
    if extracted.exists() {
        let src = FileSource(extracted);
        return Tiff::open(&src)?.read_bounds(&src, b)?.ok_or_else(|| anyhow::anyhow!("Koppen map misses the area"));
    }
    let (url, size) = zip_location(cache)?;
    let http = HttpSource { url, source_id: ID, cache };
    let entries = zip::entries(&http, size)?;
    let e = pick(&entries).ok_or_else(|| anyhow::anyhow!("no 1991-2020 1 km member in {ZIP_NAME}"))?.clone();
    if e.method == 0 {
        let lh = http.read(e.local_offset, 30)?;
        let base = e.local_offset + 30 + u16::from_le_bytes([lh[26], lh[27]]) as u64 + u16::from_le_bytes([lh[28], lh[29]]) as u64;
        let src = Offset { inner: &http, base };
        Tiff::open(&src)?.read_bounds(&src, b)?.ok_or_else(|| anyhow::anyhow!("Koppen map misses the area"))
    } else {
        let bytes = zip::read_member(&http, &e)?;
        let p = cache.put(ID, "koppen_geiger_1991_2020_0p00833333.tif", &bytes)?;
        let src = FileSource(p);
        Tiff::open(&src)?.read_bounds(&src, b)?.ok_or_else(|| anyhow::anyhow!("Koppen map misses the area"))
    }
}

/// The class at the centre: the centre cell, or if that is sea (0) the
/// most common class within ~5 km.
pub fn fetch(req: &FetchRequest, cache: &Cache, out: &mut FetchedArea) -> anyhow::Result<()> {
    let (lat, lon) = (req.area.center_lat_deg, req.area.center_lon_deg);
    let r = 0.05;
    let b = GeoBounds { south: lat - r, west: lon - r, north: lat + r, east: lon + r };
    let g = read_classes(b, cache)?;
    let centre = g.sample_nearest(lat, lon).unwrap_or(0.0) as u8;
    let class = if (1..=30).contains(&centre) {
        centre
    } else {
        let mut counts = [0u32; 31];
        for v in &g.data {
            let c = *v as usize;
            if (1..=30).contains(&c) {
                counts[c] += 1;
            }
        }
        let (best, n) = counts.iter().enumerate().max_by_key(|(_, n)| **n).map(|(i, n)| (i, *n)).unwrap_or((0, 0));
        anyhow::ensure!(n > 0, "no Koppen class within 5 km (open sea?)");
        out.warnings.push(format!("Koppen: centre is sea; used the most common class nearby ({best})"));
        best as u8
    };
    out.climate.koppen_class = class;
    Ok(())
}
