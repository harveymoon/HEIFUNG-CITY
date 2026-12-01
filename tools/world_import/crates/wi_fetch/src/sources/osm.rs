//! OpenStreetMap waterways, as a **guide** for the converter's own rivers.
//!
//! What is asked for: the `waterway` ways (river, stream, tidal_channel,
//! canal, drain, ditch) inside the map's box plus 2 km, with their geometry
//! and tags, in one Overpass API request per area. Only the box's
//! coordinates are sent. The answer is cached like every other download,
//! so an area is asked for once.
//!
//! What it is used for (see `wi_convert::osm`): which valley and which
//! channel a traced river takes across flat ground and through towns,
//! where a mapped river is a real river and not a drain or a canal, and
//! where the map shows no river at all. **The lines themselves never go
//! into a site file**: the site holds the converter's own traced rivers.
//! Of each way only its class, the `intermittent` and `tunnel` tags and its
//! points are kept in memory; names and other tags are dropped on reading.
//!
//! Licence: © OpenStreetMap contributors, Open Database License (ODbL)
//! 1.0, <https://www.openstreetmap.org/copyright>. Credit line: "©
//! OpenStreetMap contributors". Every site made with the guide carries
//! that credit and says so in its notes; `FetchRequest::osm = false` (and
//! the converter's own setting) turns the guide off.
//!
//! Usage policy of the public Overpass instance (read 2026-12-01,
//! <https://dev.overpass-api.de/overpass-doc/en/preface/commons.html> and
//! <https://wiki.openstreetmap.org/wiki/Overpass_API>): under about 10 000
//! requests and 1 GB a day, an identifying User-Agent, no parallel
//! requests, cache the answers, pause 30 s after an error such as 429; it
//! is **not** to be the backend of an app for the public, and "commercial
//! use should use self-hosted or paid Overpass servers". This tool sends
//! one request of a few hundred kB per new area, one at a time, with its
//! User-Agent, and waits 30 s before its single retry. That fits a
//! developer making places by hand. If the import is ever run for players
//! or in bulk, point `WI_OVERPASS_URL` at an own or a paid server first.

use super::{PlannedRequest, Source};
use crate::cache::Cache;
use crate::{http, FetchRequest, FetchedArea, GeoWaterway};
use wi_site::GeoBounds;

pub const VERSION: &str = "live database, read through the Overpass API when the area was first fetched";
const ID: &str = "osm-waterways";
const DEFAULT_URL: &str = "https://overpass-api.de/api/interpreter";
/// The box asked for is the map's box grown by this, degrees (about 2 km).
const GROW_DEG: f64 = 0.02;
/// No answer may be larger than this, bytes.
const MAX_BYTES: u64 = 40_000_000;

/// Way classes, as stored in [`GeoWaterway::kind`].
pub const RIVER: u8 = 1;
pub const STREAM: u8 = 2;
pub const TIDAL_CHANNEL: u8 = 3;
pub const CANAL: u8 = 4;
pub const DRAIN: u8 = 5;
pub const DITCH: u8 = 6;

fn endpoint() -> String {
    std::env::var("WI_OVERPASS_URL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| DEFAULT_URL.to_string())
}

/// The box asked for: the map's, grown, rounded outward to 0.001°.
pub fn query_bounds(req: &FetchRequest) -> GeoBounds {
    let b = super::grow(req.map_bounds(), GROW_DEG);
    let (dn, up) = (|v: f64| (v * 1000.0).floor() / 1000.0, |v: f64| (v * 1000.0).ceil() / 1000.0);
    GeoBounds { south: dn(b.south), west: dn(b.west), north: up(b.north), east: up(b.east) }
}

/// The Overpass QL query for a box.
pub fn query(b: GeoBounds) -> String {
    format!(
        "[out:json][timeout:60][maxsize:67108864];way[\"waterway\"~\"^(river|stream|tidal_channel|canal|drain|ditch)$\"]({:.3},{:.3},{:.3},{:.3});out tags geom;",
        b.south, b.west, b.north, b.east
    )
}

fn url_encode(s: &str) -> String {
    let mut o = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

pub fn request_url(b: GeoBounds) -> String {
    format!("{}?data={}", endpoint(), url_encode(&query(b)))
}

fn cache_key(b: GeoBounds) -> String {
    format!("waterways_{:.3}_{:.3}_{:.3}_{:.3}.json", b.south, b.west, b.north, b.east).replace('-', "m")
}

pub struct OsmWaterways;

impl Source for OsmWaterways {
    fn id(&self) -> &'static str {
        ID
    }
    fn plan(&self, req: &FetchRequest) -> Vec<PlannedRequest> {
        if !req.osm {
            return Vec::new();
        }
        let b = query_bounds(req);
        vec![PlannedRequest { source: ID, what: "waterway lines of the box (one Overpass request)".into(), url: request_url(b), bounds: b }]
    }
}

/// Is the answer for this request's box in the cache?
pub fn in_cache(req: &FetchRequest, cache: &Cache) -> bool {
    cache.path(ID, &cache_key(query_bounds(req))).exists()
}

/// The waterways of the map's box. A box across the +-180° line is not
/// asked for (the guide is then simply off for that site).
pub fn fetch(req: &FetchRequest, cache: &Cache, out: &mut FetchedArea) -> anyhow::Result<()> {
    fetch_via(req, cache, out, &|url| http::get_politely(url, MAX_BYTES, std::time::Duration::from_secs(30)))
}

/// [`fetch`] with the download as an argument (tests answer it themselves).
fn fetch_via(req: &FetchRequest, cache: &Cache, out: &mut FetchedArea, download: &dyn Fn(&str) -> anyhow::Result<Vec<u8>>) -> anyhow::Result<()> {
    let b = query_bounds(req);
    if b.west < -180.0 || b.east > 180.0 || b.west >= b.east {
        return Ok(());
    }
    let key = cache_key(b);
    // A cached answer is used only when it is a complete one: an older
    // build could store a timeout answer (see `parse`); such a file is
    // asked for again and replaced.
    let cached = cache.get(ID, &key).and_then(|body| parse(&body).ok());
    out.waterways = match cached {
        Some(ways) => {
            http::count_cache_hit();
            ways
        }
        None => {
            let body = download(&request_url(b))?;
            // Only a complete answer is kept: not an error page, and not a
            // timeout or out-of-memory answer (HTTP 200 with a "remark").
            let ways = parse(&body)?;
            cache.put(ID, &key, &body)?;
            ways
        }
    };
    out.waterways_asked = true;
    Ok(())
}

/// Read an Overpass JSON answer (`out tags geom`): the ways with their
/// class, two tags and geometry. Everything else is skipped.
///
/// An answer with a top-level `remark` is refused, whatever its elements:
/// when a query runs out of time or memory the server still answers HTTP
/// 200, with the ways it had so far (often none) and a remark such as
/// "runtime error: Query timed out". That is not the area's waterways.
pub fn parse(body: &[u8]) -> anyhow::Result<Vec<GeoWaterway>> {
    let text = std::str::from_utf8(body).map_err(|_| anyhow::anyhow!("OpenStreetMap answer is not UTF-8"))?;
    let v = json::parse(text).map_err(|e| anyhow::anyhow!("OpenStreetMap answer is not JSON: {e}"))?;
    if let Some(remark) = v.get("remark") {
        let text: String = remark.as_str().unwrap_or("(no text)").chars().take(120).collect();
        anyhow::bail!("the OpenStreetMap server did not finish the query (incomplete answer, not kept): {text}");
    }
    let elements = v.get("elements").and_then(|e| e.as_array()).ok_or_else(|| anyhow::anyhow!("OpenStreetMap answer has no elements"))?;
    let mut ways = Vec::new();
    for e in elements {
        if e.get("type").and_then(|t| t.as_str()) != Some("way") {
            continue;
        }
        let tags = e.get("tags");
        let tag = |k: &str| tags.and_then(|t| t.get(k)).and_then(|t| t.as_str());
        let kind = match tag("waterway") {
            Some("river") => RIVER,
            Some("stream") => STREAM,
            Some("tidal_channel") => TIDAL_CHANNEL,
            Some("canal") => CANAL,
            Some("drain") => DRAIN,
            Some("ditch") => DITCH,
            _ => continue,
        };
        let points: Vec<(f64, f64)> =
            e.get("geometry").and_then(|g| g.as_array()).map(|g| g.iter().filter_map(|p| Some((p.get("lat")?.as_f64()?, p.get("lon")?.as_f64()?))).collect()).unwrap_or_default();
        if points.len() < 2 {
            continue;
        }
        ways.push(GeoWaterway {
            kind,
            intermittent: tag("intermittent") == Some("yes") || tag("seasonal").is_some_and(|s| s != "no"),
            tunnel: tag("tunnel").is_some_and(|s| s != "no"),
            points,
        });
    }
    Ok(ways)
}

/// A small JSON reader (the workspace has no JSON crate; the answers are
/// plain objects, arrays, strings and numbers).
mod json {
    #[derive(Debug, Clone, PartialEq)]
    pub enum Value {
        Null,
        Bool(bool),
        Num(f64),
        Str(String),
        Arr(Vec<Value>),
        Obj(Vec<(String, Value)>),
    }

    impl Value {
        pub fn get(&self, key: &str) -> Option<&Value> {
            match self {
                Value::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
                _ => None,
            }
        }
        pub fn as_array(&self) -> Option<&Vec<Value>> {
            match self {
                Value::Arr(a) => Some(a),
                _ => None,
            }
        }
        pub fn as_str(&self) -> Option<&str> {
            match self {
                Value::Str(s) => Some(s),
                _ => None,
            }
        }
        pub fn as_f64(&self) -> Option<f64> {
            match self {
                Value::Num(n) => Some(*n),
                _ => None,
            }
        }
    }

    pub fn parse(s: &str) -> Result<Value, String> {
        let b = s.as_bytes();
        let mut p = 0;
        let v = value(b, &mut p, 0)?;
        ws(b, &mut p);
        if p != b.len() {
            return Err(format!("text after the value at byte {p}"));
        }
        Ok(v)
    }

    fn ws(b: &[u8], p: &mut usize) {
        while *p < b.len() && matches!(b[*p], b' ' | b'\n' | b'\r' | b'\t') {
            *p += 1;
        }
    }

    fn value(b: &[u8], p: &mut usize, depth: u32) -> Result<Value, String> {
        if depth > 64 {
            return Err("nested too deep".into());
        }
        ws(b, p);
        match b.get(*p) {
            None => Err("unexpected end".into()),
            Some(b'{') => {
                *p += 1;
                let mut m = Vec::new();
                loop {
                    ws(b, p);
                    if b.get(*p) == Some(&b'}') {
                        *p += 1;
                        break;
                    }
                    if !m.is_empty() {
                        expect(b, p, b',')?;
                        ws(b, p);
                    }
                    let k = string(b, p)?;
                    ws(b, p);
                    expect(b, p, b':')?;
                    m.push((k, value(b, p, depth + 1)?));
                }
                Ok(Value::Obj(m))
            }
            Some(b'[') => {
                *p += 1;
                let mut a = Vec::new();
                loop {
                    ws(b, p);
                    if b.get(*p) == Some(&b']') {
                        *p += 1;
                        break;
                    }
                    if !a.is_empty() {
                        expect(b, p, b',')?;
                    }
                    a.push(value(b, p, depth + 1)?);
                }
                Ok(Value::Arr(a))
            }
            Some(b'"') => Ok(Value::Str(string(b, p)?)),
            Some(b't') => word(b, p, "true", Value::Bool(true)),
            Some(b'f') => word(b, p, "false", Value::Bool(false)),
            Some(b'n') => word(b, p, "null", Value::Null),
            Some(_) => {
                let s0 = *p;
                while *p < b.len() && matches!(b[*p], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                    *p += 1;
                }
                std::str::from_utf8(&b[s0..*p]).ok().and_then(|t| t.parse().ok()).map(Value::Num).ok_or_else(|| format!("bad number at byte {s0}"))
            }
        }
    }

    fn expect(b: &[u8], p: &mut usize, c: u8) -> Result<(), String> {
        if b.get(*p) == Some(&c) {
            *p += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at byte {}", c as char, *p))
        }
    }

    fn word(b: &[u8], p: &mut usize, w: &str, v: Value) -> Result<Value, String> {
        if b[*p..].starts_with(w.as_bytes()) {
            *p += w.len();
            Ok(v)
        } else {
            Err(format!("bad word at byte {}", *p))
        }
    }

    fn string(b: &[u8], p: &mut usize) -> Result<String, String> {
        expect(b, p, b'"')?;
        let mut out: Vec<u8> = Vec::new();
        loop {
            match b.get(*p) {
                None => return Err("unterminated string".into()),
                Some(b'"') => {
                    *p += 1;
                    break;
                }
                Some(b'\\') => {
                    *p += 1;
                    match b.get(*p) {
                        Some(b'n') => out.push(b'\n'),
                        Some(b't') => out.push(b'\t'),
                        Some(b'r') => out.push(b'\r'),
                        Some(b'b') => out.push(8),
                        Some(b'f') => out.push(12),
                        Some(b'u') => {
                            let hex = b.get(*p + 1..*p + 5).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u32::from_str_radix(h, 16).ok()).ok_or("bad \\u escape")?;
                            // Surrogate halves are replaced; names are not kept anyway.
                            let c = char::from_u32(hex).unwrap_or('\u{fffd}');
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                            *p += 4;
                        }
                        Some(&c) => out.push(c),
                        None => return Err("unterminated escape".into()),
                    }
                    *p += 1;
                }
                Some(&c) => {
                    out.push(c);
                    *p += 1;
                }
            }
        }
        String::from_utf8(out).map_err(|_| "string is not UTF-8".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wi_site::Area;

    const ANSWER: &str = r#"{"version":0.6,"generator":"Overpass API","osm3s":{"copyright":"The data included in this document is from www.openstreetmap.org. The data is made available under ODbL."},
      "elements":[
       {"type":"way","id":1,"bounds":{"minlat":1.0,"minlon":2.0,"maxlat":1.1,"maxlon":2.1},
        "geometry":[{"lat":1.0,"lon":2.0},{"lat":1.05,"lon":2.05},{"lat":1.1,"lon":2.1}],
        "tags":{"name":"Río \"Grande\"","waterway":"river"}},
       {"type":"way","id":2,"geometry":[{"lat":-1.5e0,"lon":2.0},{"lat":-1.6,"lon":2.0}],"tags":{"waterway":"drain","tunnel":"culvert","intermittent":"yes"}},
       {"type":"way","id":3,"geometry":[{"lat":1.0,"lon":2.0}],"tags":{"waterway":"stream"}},
       {"type":"way","id":4,"geometry":[{"lat":1.0,"lon":2.0},{"lat":1.0,"lon":2.1}],"tags":{"waterway":"dam"}},
       {"type":"node","id":5,"lat":1.0,"lon":2.0}
      ]}"#;

    #[test]
    fn reads_ways_and_drops_the_rest() {
        let w = parse(ANSWER.as_bytes()).unwrap();
        assert_eq!(w.len(), 2);
        assert_eq!((w[0].kind, w[0].intermittent, w[0].tunnel, w[0].points.len()), (RIVER, false, false, 3));
        assert_eq!((w[1].kind, w[1].intermittent, w[1].tunnel), (DRAIN, true, true));
        assert_eq!(w[1].points[0], (-1.5, 2.0));
        assert!(parse(b"<html>429 Too Many Requests</html>").is_err());
        assert!(parse(b"{\"remark\":\"runtime error\"}").is_err());
    }

    /// A timeout or out-of-memory answer is HTTP 200 with a remark and the
    /// ways found so far: it must be refused, with or without elements.
    #[test]
    fn an_answer_with_a_remark_is_refused_even_with_elements() {
        let partial = ANSWER.replacen(
            "\"elements\":[",
            "\"remark\":\"runtime error: Query timed out in \\\"query\\\" at line 1 after 61 seconds.\",
 \"elements\":[",
            1,
        );
        assert_ne!(partial, ANSWER);
        let e = parse(partial.as_bytes()).unwrap_err().to_string();
        assert!(e.contains("did not finish") && e.contains("Query timed out"), "{e}");
        // The remark after the elements, and with an empty list.
        let after = ANSWER.trim_end().strip_suffix('}').unwrap().to_string() + ",\"remark\":\"runtime error: Query run out of memory using about 64 MB of RAM.\"}";
        assert!(parse(after.as_bytes()).is_err());
        assert!(parse(br#"{"version":0.6,"elements":[],"remark":"runtime error: Query timed out"}"#).is_err());
        // An honest empty answer (no waterways in the box) is fine.
        assert!(parse(br#"{"version":0.6,"elements":[]}"#).unwrap().is_empty());
    }

    /// A timeout answer is not cached, and one already in the cache (stored
    /// by an older build) is not used: it is asked for again.
    #[test]
    fn an_answer_with_a_remark_is_neither_cached_nor_used() {
        const TIMEOUT: &[u8] = br#"{"elements":[{"type":"way","id":1,"geometry":[{"lat":1.0,"lon":2.0},{"lat":1.1,"lon":2.1}],"tags":{"waterway":"river"}}],"remark":"runtime error: Query timed out"}"#;
        let dir = std::env::temp_dir().join(format!("wi_osm_remark_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = Cache::at(&dir);
        let req = FetchRequest::new(Area::new(40.0, 0.5, 3_600.0));
        let key = cache_key(query_bounds(&req));
        let asked = std::cell::Cell::new(0);
        // The server times out: an error, nothing cached, the guide not claimed.
        let mut out = FetchedArea::default();
        let r = fetch_via(&req, &cache, &mut out, &|_| {
            asked.set(asked.get() + 1);
            Ok(TIMEOUT.to_vec())
        });
        assert!(r.is_err() && !out.waterways_asked && out.waterways.is_empty());
        assert!(!in_cache(&req, &cache) && asked.get() == 1);
        // A poisoned file from an older build: asked again, replaced by the good answer.
        cache.put(ID, &key, TIMEOUT).unwrap();
        let mut out = FetchedArea::default();
        fetch_via(&req, &cache, &mut out, &|_| {
            asked.set(asked.get() + 1);
            Ok(ANSWER.as_bytes().to_vec())
        })
        .unwrap();
        assert!(out.waterways_asked && out.waterways.len() == 2 && asked.get() == 2);
        assert_eq!(cache.get(ID, &key).unwrap(), ANSWER.as_bytes());
        // Now it comes from the cache.
        let mut out = FetchedArea::default();
        fetch_via(&req, &cache, &mut out, &|_| anyhow::bail!("must not be asked")).unwrap();
        assert!(out.waterways.len() == 2 && asked.get() == 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_request_sends_only_a_box() {
        let req = FetchRequest::new(Area::new(40.715, 0.78, 10_800.0));
        let b = query_bounds(&req);
        assert!(b.south < 40.66 && b.north > 40.77 && b.east - b.west < 0.25);
        let q = query(b);
        assert!(q.starts_with("[out:json]") && q.ends_with("out tags geom;"), "{q}");
        let url = request_url(b);
        assert!(url.starts_with("https://overpass-api.de/api/interpreter?data=%5Bout%3Ajson%5D"), "{url}");
        assert!(!url.contains(' ') && !url.contains('"'));
        assert!(cache_key(GeoBounds { south: -1.0, west: -2.0, north: 1.0, east: 2.0 }).starts_with("waterways_m1.000_m2.000_"));
        // Turned off: nothing is planned.
        let mut off = req.clone();
        off.osm = false;
        assert!(OsmWaterways.plan(&off).is_empty() && OsmWaterways.plan(&req).len() == 1);
    }
}
