//! The bytes of a site file (`.hfsite`).
//!
//! ```text
//! offset  size  what
//! 0       8     magic  b"HFSITE\r\n"   (the CR LF catches text-mode mangling)
//! 8       2     format major, u16 LE  (readers refuse a newer major)
//! 10      2     format minor, u16 LE  (newer minors only add things)
//! 12      4     header length H, u32 LE
//! 16      H     header: UTF-8 RON of [`SiteHeader`]
//! 16+H    ...   sections, back to back, in the order the header lists them;
//!               each `stored_len` bytes; no padding, nothing after the last
//! ```
//!
//! Every section is a deflate stream (zlib framing off: raw deflate). Grids
//! of multi-byte samples are byte-shuffled first ([`Encoding::ShuffleDeflate`]:
//! all first bytes, then all second bytes...), which roughly halves height
//! grids. Sample bytes are little-endian; grid layout is in [`crate::grid`].
//!
//! Sections (name, sample type, grid):
//! - `height`     f32  main grid   metres above local sea level (beds in water)
//! - `water`      u8   main grid   [`WaterKind`] codes
//! - `lake_id`    u16  main grid   0 = none, else [`Lake::id`]
//! - `land_cover` u8   main grid   ESA WorldCover codes ([`crate::land_cover`])
//! - `tree_cover` u8   main grid   percent 0..=100
//! - `rivers`     records          see [`encode_rivers`]
//! - `river_links` records         1.1, optional: see [`encode_river_links`]
//! - `sea_floor`  f32  own grid    depth below sea level, metres (optional)
//! - `far_height` f32  own grid    far land heights (optional, with far_water)
//! - `far_water`  u8   own grid    [`WaterKind`] codes (optional)
//!
//! Readers skip section names they do not know (a newer minor version may
//! add some) and refuse a file missing a required one.
//!
//! **Fingerprint** (format 1.1 on): SHA-256 over `b"HFSITE-FP2\0"`, then the
//! header's *stored bytes* up to (not including) the line that starts the
//! `sections` field, then for each section in order its name, a 0 byte, its
//! raw (uncompressed) length as u64 LE and its raw bytes. It names the
//! content, not the compression, so a different deflate library gives the
//! same fingerprint. Written as `"sha256:<64 hex>"`. Because the stored
//! bytes are hashed, a reader checks files of any minor version, older or
//! newer, without knowing their header fields. Rule for later versions: new
//! header fields go *before* `sections` (which, with `fingerprint`, stays
//! last).
//!
//! Format 1.0 files used `b"HFSITE-FP1\0"` and the header *re-serialized*
//! with `sections` and `fingerprint` empty; they are still checked that way
//! (see [`SiteHeader`]: its 1.0 fields must keep serializing as they did).
//!
//! **Versions**: 1.0 (2026-11-30, first). 1.1: fingerprint FP2; river flags
//! in the river record's reserved word (bit 0: seasonal dry bed); the
//! optional `river_links` section. A 1.0 reader reads a 1.1 file (it skips
//! what it does not know); this reader reads and verifies both.
//!
//! Writing is deterministic: the same [`Site`] gives the same bytes (no
//! timestamps, no hash maps, fixed compression level).

use crate::climate::Climate;
use crate::credits::Credit;
use crate::grid::{DType, Grid, GridSpec, Sample};
use crate::model::*;
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;

pub const MAGIC: [u8; 8] = *b"HFSITE\r\n";
pub const FORMAT_MAJOR: u16 = 1;
pub const FORMAT_MINOR: u16 = 1;
/// File extension, without the dot.
pub const EXTENSION: &str = "hfsite";
const PREFIX_LEN: usize = 16;
/// Refuse headers bigger than this (a corrupt length).
const MAX_HEADER: usize = 16 << 20;

/// The RON header. Small things live here; grids live in sections.
///
/// Compatibility: 1.0 files are verified by serializing this struct again,
/// so the fields below must keep their names, order and formatting. A new
/// field goes before `sections`, with
/// `#[serde(default, skip_serializing_if = ...)]` so that it is left out
/// when it holds its default (the test `v1_0_files_still_verify` guards
/// this with a stored 1.0 file).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SiteHeader {
    pub format_major: u16,
    pub format_minor: u16,
    pub name: String,
    pub generator: String,
    pub area: Area,
    pub height: HeightInfo,
    #[serde(default)]
    pub lakes: Vec<Lake>,
    pub climate: Climate,
    pub credits: Vec<Credit>,
    #[serde(default)]
    pub notes: Vec<String>,
    pub sections: Vec<Section>,
    pub fingerprint: String,
}

/// One binary section.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub name: String,
    pub dtype: DType,
    /// The grid layout; `None` for record sections.
    pub grid: Option<GridSpec>,
    pub encoding: Encoding,
    /// Bytes after decoding.
    pub raw_len: u64,
    /// Bytes in the file.
    pub stored_len: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Encoding {
    /// Raw deflate.
    Deflate,
    /// Byte planes of `dtype.size()`, then raw deflate.
    ShuffleDeflate,
}

const COMPRESSION_LEVEL: u32 = 6;

fn shuffle(raw: &[u8], size: usize) -> Vec<u8> {
    let n = raw.len() / size;
    let mut out = vec![0u8; raw.len()];
    for k in 0..n {
        for b in 0..size {
            out[b * n + k] = raw[k * size + b];
        }
    }
    out
}

fn unshuffle(sh: &[u8], size: usize) -> Vec<u8> {
    let n = sh.len() / size;
    let mut out = vec![0u8; sh.len()];
    for k in 0..n {
        for b in 0..size {
            out[k * size + b] = sh[b * n + k];
        }
    }
    out
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::new(COMPRESSION_LEVEL));
    e.write_all(data).expect("writing to a Vec cannot fail");
    e.finish().expect("writing to a Vec cannot fail")
}

fn inflate(data: &[u8], raw_len: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(raw_len);
    flate2::read::DeflateDecoder::new(data).take(raw_len as u64 + 1).read_to_end(&mut out).context("bad deflate stream")?;
    ensure!(out.len() == raw_len, "section decodes to {} bytes, header says {}", out.len(), raw_len);
    Ok(out)
}

/// A section ready to write: its entry (lengths filled in) and raw bytes.
struct RawSection {
    name: &'static str,
    dtype: DType,
    grid: Option<GridSpec>,
    raw: Vec<u8>,
}

fn grid_section<T: Sample>(name: &'static str, g: &Grid<T>) -> RawSection {
    RawSection { name, dtype: T::DTYPE, grid: Some(g.spec), raw: g.to_bytes() }
}

/// Rivers, little-endian:
/// ```text
/// u32 river count, then per river:
///   u64 source_id, u8 stream (0/1), u8 order, u16 flags (1.0: 0;
///   1.1: bit 0 = seasonal dry bed, other bits 0),
///   f32 mean_flow_m3s, f32 upstream_area_km2, u32 point count,
///   points: f32 x, f32 y, f32 width_m, f32 surface_m, f32 bed_m
/// ```
pub fn encode_rivers(rivers: &[River]) -> Vec<u8> {
    let mut o = Vec::new();
    o.extend_from_slice(&(rivers.len() as u32).to_le_bytes());
    for r in rivers {
        o.extend_from_slice(&r.source_id.to_le_bytes());
        o.push(r.stream as u8);
        o.push(r.order);
        o.extend_from_slice(&(r.seasonal as u16 * RIVER_FLAG_SEASONAL).to_le_bytes());
        o.extend_from_slice(&r.mean_flow_m3s.to_le_bytes());
        o.extend_from_slice(&r.upstream_area_km2.to_le_bytes());
        o.extend_from_slice(&(r.points.len() as u32).to_le_bytes());
        for p in &r.points {
            for v in [p.x, p.y, p.width_m, p.surface_m, p.bed_m] {
                o.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    o
}

pub fn decode_rivers(b: &[u8]) -> Result<Vec<River>> {
    struct Cur<'a>(&'a [u8]);
    impl Cur<'_> {
        fn take(&mut self, n: usize) -> Result<&[u8]> {
            ensure!(self.0.len() >= n, "rivers section ends early");
            let (a, rest) = self.0.split_at(n);
            self.0 = rest;
            Ok(a)
        }
        fn u32(&mut self) -> Result<u32> {
            Ok(u32::from_le_bytes(self.take(4)?.try_into()?))
        }
        fn f32(&mut self) -> Result<f32> {
            Ok(f32::from_le_bytes(self.take(4)?.try_into()?))
        }
    }
    let mut c = Cur(b);
    let n = c.u32()? as usize;
    let mut rivers = Vec::with_capacity(n.min(1 << 16));
    for _ in 0..n {
        let source_id = u64::from_le_bytes(c.take(8)?.try_into()?);
        let head = c.take(4)?;
        let (stream, order) = (head[0] != 0, head[1]);
        let flags = u16::from_le_bytes([head[2], head[3]]);
        let mean_flow_m3s = c.f32()?;
        let upstream_area_km2 = c.f32()?;
        let np = c.u32()? as usize;
        ensure!(np * 20 <= c.0.len(), "river point count past the end");
        let mut points = Vec::with_capacity(np);
        for _ in 0..np {
            points.push(RiverPoint { x: c.f32()?, y: c.f32()?, width_m: c.f32()?, surface_m: c.f32()?, bed_m: c.f32()? });
        }
        rivers.push(River { source_id, stream, order, mean_flow_m3s, upstream_area_km2, points, seasonal: flags & RIVER_FLAG_SEASONAL != 0, next_down: 0 });
    }
    ensure!(c.0.is_empty(), "trailing bytes in rivers section");
    Ok(rivers)
}

/// Bit 0 of a river record's flags word: a seasonal dry bed.
pub const RIVER_FLAG_SEASONAL: u16 = 1;

/// Format 1.1, optional (written when any river has a `next_down`): which
/// reach each river flows into. Little-endian: `u32` river count (the same
/// as in `rivers`), then per river, in the same order, `u64 next_down`.
pub fn encode_river_links(rivers: &[River]) -> Vec<u8> {
    let mut o = Vec::with_capacity(4 + rivers.len() * 8);
    o.extend_from_slice(&(rivers.len() as u32).to_le_bytes());
    for r in rivers {
        o.extend_from_slice(&r.next_down.to_le_bytes());
    }
    o
}

fn apply_river_links(b: &[u8], rivers: &mut [River]) -> Result<()> {
    ensure!(b.len() == 4 + rivers.len() * 8 && u32::from_le_bytes(b[0..4].try_into()?) as usize == rivers.len(), "river_links does not match the rivers section");
    for (k, r) in rivers.iter_mut().enumerate() {
        r.next_down = u64::from_le_bytes(b[4 + k * 8..12 + k * 8].try_into()?);
    }
    Ok(())
}

fn raw_sections(site: &Site) -> Vec<RawSection> {
    let mut s = vec![
        grid_section("height", &site.height),
        grid_section("water", &site.water),
        grid_section("lake_id", &site.lake_id),
        grid_section("land_cover", &site.land_cover),
        grid_section("tree_cover", &site.tree_cover),
        RawSection { name: "rivers", dtype: DType::Records, grid: None, raw: encode_rivers(&site.rivers) },
    ];
    if site.rivers.iter().any(|r| r.next_down != 0) {
        s.push(RawSection { name: "river_links", dtype: DType::Records, grid: None, raw: encode_river_links(&site.rivers) });
    }
    if let Some(g) = &site.sea_floor {
        s.push(grid_section("sea_floor", g));
    }
    if let Some(f) = &site.far {
        s.push(grid_section("far_height", &f.height));
        s.push(grid_section("far_water", &f.water));
    }
    s
}

fn header_ron(h: &SiteHeader) -> Result<String> {
    let cfg = ron::ser::PrettyConfig::new().indentor("  ".to_string()).new_line("\n".to_string());
    Ok(ron::ser::to_string_pretty(h, cfg)?)
}

/// Where the `sections` field starts in a stored header: the fingerprint
/// covers the bytes before it. Strings in RON never hold a raw line break,
/// so this line cannot appear inside a note.
const SECTIONS_LINE: &str = "\n  sections: [";

/// The part of a stored header the 1.1 fingerprint covers.
fn fingerprinted_part(header_text: &str) -> Result<&str> {
    let at = header_text.rfind(SECTIONS_LINE).context("header has no sections field")?;
    Ok(&header_text[..at])
}

/// The 1.0 fingerprint: over the header serialized again.
fn fingerprint_v1_0(canonical: &SiteHeader, sections: &[(String, Vec<u8>)]) -> Result<String> {
    let mut c = canonical.clone();
    c.sections.clear();
    c.fingerprint.clear();
    hash(b"HFSITE-FP1\0", header_ron(&c)?.as_bytes(), sections)
}

/// The 1.1 fingerprint: over the stored header bytes before `sections`.
fn fingerprint(header_text: &str, sections: &[(String, Vec<u8>)]) -> Result<String> {
    hash(b"HFSITE-FP2\0", fingerprinted_part(header_text)?.as_bytes(), sections)
}

fn hash(tag: &[u8], header_part: &[u8], sections: &[(String, Vec<u8>)]) -> Result<String> {
    let mut h = Sha256::new();
    h.update(tag);
    h.update(header_part);
    for (name, raw) in sections {
        h.update(name.as_bytes());
        h.update([0u8]);
        h.update((raw.len() as u64).to_le_bytes());
        h.update(raw);
    }
    let d = h.finalize();
    Ok(format!("sha256:{}", d.iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

impl Site {
    /// The file's bytes. Validates first.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let raws = raw_sections(self);
        let mut header = SiteHeader {
            format_major: FORMAT_MAJOR,
            format_minor: FORMAT_MINOR,
            name: self.name.clone(),
            generator: self.generator.clone(),
            area: self.area.clone(),
            height: self.height_info.clone(),
            lakes: self.lakes.clone(),
            climate: self.climate.clone(),
            credits: self.credits.clone(),
            notes: self.notes.clone(),
            sections: Vec::new(),
            fingerprint: String::new(),
        };
        let named: Vec<(String, Vec<u8>)> = raws.iter().map(|r| (r.name.to_string(), r.raw.clone())).collect();
        // The fingerprint covers the header text before `sections`, which
        // does not change when the sections and the fingerprint are filled in.
        header.fingerprint = fingerprint(&header_ron(&header)?, &named)?;
        let mut stored = Vec::new();
        for r in &raws {
            let size = r.dtype.size();
            let (encoding, body) = if size > 1 { (Encoding::ShuffleDeflate, deflate(&shuffle(&r.raw, size))) } else { (Encoding::Deflate, deflate(&r.raw)) };
            header.sections.push(Section { name: r.name.into(), dtype: r.dtype, grid: r.grid, encoding, raw_len: r.raw.len() as u64, stored_len: body.len() as u64 });
            stored.push(body);
        }
        let ron = header_ron(&header)?;
        let mut out = Vec::with_capacity(PREFIX_LEN + ron.len() + stored.iter().map(Vec::len).sum::<usize>());
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&FORMAT_MAJOR.to_le_bytes());
        out.extend_from_slice(&FORMAT_MINOR.to_le_bytes());
        out.extend_from_slice(&(ron.len() as u32).to_le_bytes());
        out.extend_from_slice(ron.as_bytes());
        for b in stored {
            out.extend_from_slice(&b);
        }
        Ok(out)
    }

    /// Parse and check a whole file (fingerprint included).
    pub fn from_bytes(bytes: &[u8]) -> Result<Site> {
        let (header, mut at) = parse_header(bytes)?;
        let header_text = std::str::from_utf8(&bytes[PREFIX_LEN..at]).context("header is not UTF-8")?;
        let mut raws: Vec<(String, Vec<u8>)> = Vec::new();
        let mut found: std::collections::BTreeMap<String, (Section, Vec<u8>)> = Default::default();
        for s in &header.sections {
            let end = at.checked_add(s.stored_len as usize).filter(|&e| e <= bytes.len()).context("section runs past the end of the file")?;
            let body = &bytes[at..end];
            at = end;
            let raw = match s.encoding {
                Encoding::Deflate => inflate(body, s.raw_len as usize)?,
                Encoding::ShuffleDeflate => unshuffle(&inflate(body, s.raw_len as usize)?, s.dtype.size()),
            };
            raws.push((s.name.clone(), raw.clone()));
            ensure!(found.insert(s.name.clone(), (s.clone(), raw)).is_none(), "section {:?} appears twice", s.name);
        }
        ensure!(at == bytes.len(), "{} stray bytes after the last section", bytes.len() - at);
        // 1.0: the header serialized again. 1.1 and any later minor: the
        // stored header bytes, so new header fields never break the check.
        let fp = if header.format_minor == 0 { fingerprint_v1_0(&header, &raws)? } else { fingerprint(header_text, &raws)? };
        ensure!(fp == header.fingerprint, "fingerprint mismatch: file says {}, content is {}", header.fingerprint, fp);

        fn grid<T: Sample>(found: &mut std::collections::BTreeMap<String, (Section, Vec<u8>)>, name: &str) -> Result<Option<Grid<T>>> {
            let Some((s, raw)) = found.remove(name) else { return Ok(None) };
            ensure!(s.dtype == T::DTYPE, "section {name} is {:?}, expected {:?}", s.dtype, T::DTYPE);
            let spec = s.grid.with_context(|| format!("section {name} has no grid"))?;
            Ok(Some(Grid::from_bytes(spec, &raw).with_context(|| format!("section {name}"))?))
        }
        fn need<T>(v: Option<T>, name: &str) -> Result<T> {
            v.with_context(|| format!("required section {name:?} is missing"))
        }
        let height = need(grid::<f32>(&mut found, "height")?, "height")?;
        let water = need(grid::<u8>(&mut found, "water")?, "water")?;
        let lake_id = need(grid::<u16>(&mut found, "lake_id")?, "lake_id")?;
        let land_cover = need(grid::<u8>(&mut found, "land_cover")?, "land_cover")?;
        let tree_cover = need(grid::<u8>(&mut found, "tree_cover")?, "tree_cover")?;
        let mut rivers = decode_rivers(&need(found.remove("rivers"), "rivers")?.1)?;
        if let Some((_, links)) = found.remove("river_links") {
            apply_river_links(&links, &mut rivers)?;
        }
        let sea_floor = grid::<f32>(&mut found, "sea_floor")?;
        let far = match (grid::<f32>(&mut found, "far_height")?, grid::<u8>(&mut found, "far_water")?) {
            (Some(height), Some(water)) => Some(FarLand { height, water }),
            (None, None) => None,
            _ => bail!("far_height and far_water must come together"),
        };
        // Anything left in `found` is from a newer minor version: skipped.
        let site = Site {
            name: header.name,
            generator: header.generator,
            area: header.area,
            height_info: header.height,
            height,
            water,
            lake_id,
            lakes: header.lakes,
            rivers,
            land_cover,
            tree_cover,
            sea_floor,
            far,
            climate: header.climate,
            credits: header.credits,
            notes: header.notes,
        };
        site.validate()?;
        Ok(site)
    }

    pub fn write_file(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        std::fs::write(path, self.to_bytes()?).with_context(|| format!("writing {}", path.display()))
    }

    pub fn read_file(path: impl AsRef<Path>) -> Result<Site> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        Site::from_bytes(&bytes).with_context(|| format!("site file {}", path.display()))
    }
}

/// Check the prefix and parse the header; returns it and where the
/// sections start.
pub fn parse_header(bytes: &[u8]) -> Result<(SiteHeader, usize)> {
    ensure!(bytes.len() >= PREFIX_LEN && bytes[..8] == MAGIC, "not a site file (bad magic)");
    let major = u16::from_le_bytes([bytes[8], bytes[9]]);
    ensure!(major <= FORMAT_MAJOR, "site file format {major} is newer than this reader ({FORMAT_MAJOR})");
    let len = u32::from_le_bytes(bytes[12..16].try_into()?) as usize;
    ensure!(len <= MAX_HEADER && PREFIX_LEN + len <= bytes.len(), "bad header length {len}");
    let text = std::str::from_utf8(&bytes[PREFIX_LEN..PREFIX_LEN + len]).context("header is not UTF-8")?;
    let header: SiteHeader = ron::from_str(text).context("bad header")?;
    ensure!(header.format_major == major, "header and prefix disagree on the format version");
    Ok((header, PREFIX_LEN + len))
}

/// Read only the header of a file on disk (fast; no grids decoded).
pub fn read_header(path: impl AsRef<Path>) -> Result<SiteHeader> {
    let mut f = std::fs::File::open(path.as_ref()).with_context(|| format!("opening {}", path.as_ref().display()))?;
    let mut prefix = [0u8; PREFIX_LEN];
    f.read_exact(&mut prefix).context("file too short")?;
    let len = u32::from_le_bytes(prefix[12..16].try_into()?) as usize;
    ensure!(len <= MAX_HEADER, "bad header length {len}");
    let mut buf = prefix.to_vec();
    buf.resize(PREFIX_LEN + len, 0);
    f.read_exact(&mut buf[PREFIX_LEN..]).context("file ends inside the header")?;
    Ok(parse_header(&buf)?.0)
}
