//! (Cloud-Optimized) GeoTIFF reader: header and IFD first, then only the
//! tiles (or strips) that overlap the wanted box.
//!
//! Supports what the sources use: classic TIFF and BigTIFF, little-endian,
//! one sample per pixel, tiles or strips, uncompressed / LZW / deflate /
//! zstd, predictor 1, 2 and 3, u8/i8/u16/i16/u32/i32/f32/f64 samples, the
//! GeoTIFF tags ModelPixelScale + ModelTiepoint (north-up only), the
//! RasterType geo key (pixel-is-area or -point) and GDAL_NODATA. Only the
//! first (full-resolution) image is read.
//!
//! Bytes come from a [`ByteSource`]: an HTTP COG read with cached range
//! requests ([`HttpSource`]), or a local file ([`FileSource`]).

use crate::cache::Cache;
use crate::GeoRaster;
use std::io::Read;
use wi_site::GeoBounds;

/// Where TIFF bytes come from.
pub trait ByteSource: Sync {
    fn read(&self, start: u64, len: u64) -> anyhow::Result<Vec<u8>>;
    /// Short name for errors.
    fn name(&self) -> String;
}

/// A remote COG, read by cached range requests.
pub struct HttpSource<'a> {
    pub url: String,
    pub source_id: &'static str,
    pub cache: &'a Cache,
}

impl ByteSource for HttpSource<'_> {
    fn read(&self, start: u64, len: u64) -> anyhow::Result<Vec<u8>> {
        self.cache.range(self.source_id, &self.url, start, start + len)
    }
    fn name(&self) -> String {
        self.url.clone()
    }
}

/// A local TIFF file.
pub struct FileSource(pub std::path::PathBuf);

impl ByteSource for FileSource {
    fn read(&self, start: u64, len: u64) -> anyhow::Result<Vec<u8>> {
        use std::io::{Seek, SeekFrom};
        let mut f = std::fs::File::open(&self.0)?;
        f.seek(SeekFrom::Start(start))?;
        let mut b = vec![0; len as usize];
        f.read_exact(&mut b)?;
        Ok(b)
    }
    fn name(&self) -> String {
        self.0.display().to_string()
    }
}

/// In-memory bytes (tests).
pub struct MemSource(pub Vec<u8>);

impl ByteSource for MemSource {
    fn read(&self, start: u64, len: u64) -> anyhow::Result<Vec<u8>> {
        let (s, e) = (start as usize, ((start + len) as usize).min(self.0.len()));
        anyhow::ensure!(s < e, "read past the end");
        Ok(self.0[s..e].to_vec())
    }
    fn name(&self) -> String {
        "memory".into()
    }
}

/// How much of the file head to read first (header + IFD for COGs).
const HEAD: u64 = 64 * 1024;

/// The parsed first image of a GeoTIFF.
#[derive(Clone, Debug)]
pub struct Tiff {
    pub width: u32,
    pub height: u32,
    pub bits: u16,
    /// 1 unsigned int, 2 signed int, 3 float.
    pub sample_format: u16,
    pub compression: u16,
    pub predictor: u16,
    /// Block size: tiles, or (width x rows-per-strip) for strips.
    pub block_w: u32,
    pub block_h: u32,
    pub tiled: bool,
    pub offsets: Vec<u64>,
    pub counts: Vec<u64>,
    /// Longitude/latitude of pixel (0, 0)'s centre, and degrees per pixel.
    pub x0: f64,
    pub y0: f64,
    pub dx: f64,
    pub dy: f64,
    pub nodata: Option<f64>,
}

struct Head<'a> {
    src: &'a dyn ByteSource,
    buf: Vec<u8>,
    big: bool,
}

impl Head<'_> {
    fn bytes(&self, off: u64, len: u64) -> anyhow::Result<Vec<u8>> {
        if off + len <= self.buf.len() as u64 {
            Ok(self.buf[off as usize..(off + len) as usize].to_vec())
        } else {
            self.src.read(off, len)
        }
    }
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u64le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn type_size(t: u16) -> u64 {
    match t {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 | 16 | 17 | 18 => 8,
        _ => 1,
    }
}

/// A tag's values as f64 (numbers) and its raw bytes (ASCII).
struct TagVal {
    nums: Vec<f64>,
    raw: Vec<u8>,
}

fn decode_vals(t: u16, raw: &[u8], count: usize) -> Vec<f64> {
    let mut v = Vec::with_capacity(count);
    for i in 0..count {
        let x = match t {
            1 | 7 => raw[i] as f64,
            6 => raw[i] as i8 as f64,
            3 => u16le(raw, i * 2) as f64,
            8 => u16le(raw, i * 2) as i16 as f64,
            4 => u32le(raw, i * 4) as f64,
            9 => u32le(raw, i * 4) as i32 as f64,
            11 => f32::from_le_bytes(raw[i * 4..i * 4 + 4].try_into().unwrap()) as f64,
            12 => f64::from_le_bytes(raw[i * 8..i * 8 + 8].try_into().unwrap()),
            16 => u64le(raw, i * 8) as f64,
            17 => u64le(raw, i * 8) as i64 as f64,
            5 => u32le(raw, i * 8) as f64 / u32le(raw, i * 8 + 4).max(1) as f64,
            _ => 0.0,
        };
        v.push(x);
    }
    v
}

/// Tile offsets need exact u64s (f64 is exact to 2^53, enough for any file
/// here, but keep integers integers).
fn decode_u64s(t: u16, raw: &[u8], count: usize) -> Vec<u64> {
    (0..count)
        .map(|i| match t {
            3 => u16le(raw, i * 2) as u64,
            4 => u32le(raw, i * 4) as u64,
            16 => u64le(raw, i * 8),
            _ => 0,
        })
        .collect()
}

impl Tiff {
    /// Read the header and first IFD.
    pub fn open(src: &dyn ByteSource) -> anyhow::Result<Tiff> {
        // Small local files: read what is there. (Remote short files come
        // back short from the server, which `http::get_range` allows.)
        let head_len = src_len_hint(src).map_or(HEAD, |l| l.min(HEAD));
        let buf = src.read(0, head_len)?;
        anyhow::ensure!(buf.len() >= 16, "{}: too short for a TIFF", src.name());
        anyhow::ensure!(&buf[0..2] == b"II", "{}: only little-endian TIFFs are supported", src.name());
        let magic = u16le(&buf, 2);
        let big = match magic {
            42 => false,
            43 => true,
            m => anyhow::bail!("{}: not a TIFF (magic {m})", src.name()),
        };
        let ifd = if big { u64le(&buf, 8) } else { u32le(&buf, 4) as u64 };
        let head = Head { src, buf, big };
        let (n, entry_size, first) = if head.big {
            let b = head.bytes(ifd, 8)?;
            (u64le(&b, 0), 20u64, ifd + 8)
        } else {
            let b = head.bytes(ifd, 2)?;
            (u16le(&b, 0) as u64, 12u64, ifd + 2)
        };
        anyhow::ensure!(n < 1000, "{}: implausible IFD", src.name());
        let entries = head.bytes(first, n * entry_size)?;
        let mut tags: std::collections::BTreeMap<u16, (u16, u64, Vec<u8>)> = Default::default();
        for k in 0..n as usize {
            let e = &entries[k * entry_size as usize..(k + 1) * entry_size as usize];
            let tag = u16le(e, 0);
            let typ = u16le(e, 2);
            let (count, inline_at, inline_len) = if head.big { (u64le(e, 4), 12usize, 8u64) } else { (u32le(e, 4) as u64, 8usize, 4u64) };
            let size = count * type_size(typ);
            let raw = if size <= inline_len {
                e[inline_at..inline_at + size as usize].to_vec()
            } else {
                let off = if head.big { u64le(e, 12) } else { u32le(e, 8) as u64 };
                head.bytes(off, size)?
            };
            tags.insert(tag, (typ, count, raw));
        }
        let get = |t: u16| -> Option<TagVal> { tags.get(&t).map(|(ty, c, raw)| TagVal { nums: decode_vals(*ty, raw, *c as usize), raw: raw.clone() }) };
        let get_u64s = |t: u16| -> Option<Vec<u64>> { tags.get(&t).map(|(ty, c, raw)| decode_u64s(*ty, raw, *c as usize)) };
        let num = |t: u16, d: f64| get(t).and_then(|v| v.nums.first().copied()).unwrap_or(d);
        let width = num(256, 0.0) as u32;
        let height = num(257, 0.0) as u32;
        let spp = num(277, 1.0) as u16;
        anyhow::ensure!(spp == 1, "{}: {spp} samples per pixel (only 1 supported)", src.name());
        let tiled = tags.contains_key(&322);
        let (block_w, block_h, offsets, counts) = if tiled {
            (num(322, 0.0) as u32, num(323, 0.0) as u32, get_u64s(324).unwrap_or_default(), get_u64s(325).unwrap_or_default())
        } else {
            let rps = num(278, height as f64).min(height as f64) as u32;
            (width, rps.max(1), get_u64s(273).unwrap_or_default(), get_u64s(279).unwrap_or_default())
        };
        anyhow::ensure!(!offsets.is_empty() && offsets.len() == counts.len(), "{}: no tile/strip offsets", src.name());
        let scale = get(33550).map(|v| v.nums).unwrap_or_default();
        let tie = get(33922).map(|v| v.nums).unwrap_or_default();
        anyhow::ensure!(scale.len() >= 2 && tie.len() >= 6, "{}: no GeoTIFF georeferencing", src.name());
        // RasterTypeGeoKey (1025): 1 = PixelIsArea (default), 2 = PixelIsPoint.
        let mut pixel_is_point = false;
        if let Some(gk) = get(34735) {
            let k = &gk.nums;
            let mut i = 4;
            while i + 3 < k.len() {
                if k[i] as u32 == 1025 && k[i + 1] == 0.0 {
                    pixel_is_point = k[i + 3] as u32 == 2;
                }
                i += 4;
            }
        }
        let (dx, dy) = (scale[0], scale[1]);
        let half = if pixel_is_point { 0.0 } else { 0.5 };
        let x0 = tie[3] + (half - tie[0]) * dx;
        let y0 = tie[4] - (half - tie[1]) * dy;
        let nodata = get(42113).and_then(|v| String::from_utf8_lossy(&v.raw).trim_matches(|c: char| c == '\0' || c.is_whitespace()).parse::<f64>().ok());
        Ok(Tiff {
            width,
            height,
            bits: num(258, 8.0) as u16,
            sample_format: num(339, 1.0) as u16,
            compression: num(259, 1.0) as u16,
            predictor: num(317, 1.0) as u16,
            block_w,
            block_h,
            tiled,
            offsets,
            counts,
            x0,
            y0,
            dx,
            dy,
            nodata,
        })
    }

    fn blocks_across(&self) -> u32 {
        self.width.div_ceil(self.block_w)
    }

    /// Pixel window `[c0, c1) x [r0, r1)` covering `b` (plus one pixel), or
    /// `None` if the image does not overlap it.
    pub fn window(&self, b: GeoBounds) -> Option<(u32, u32, u32, u32)> {
        // No overlap at all (the one-pixel margin below must not turn a box
        // on the far side of the globe into a sliver of the edge).
        let x1 = self.x0 + self.width as f64 * self.dx;
        if b.east < self.x0 - self.dx || b.west > x1 + self.dx {
            return None;
        }
        let c0 = ((b.west - self.x0) / self.dx).floor() as i64 - 1;
        let c1 = ((b.east - self.x0) / self.dx).ceil() as i64 + 2;
        let r0 = ((self.y0 - b.north) / self.dy).floor() as i64 - 1;
        let r1 = ((self.y0 - b.south) / self.dy).ceil() as i64 + 2;
        let c0 = c0.clamp(0, self.width as i64) as u32;
        let c1 = c1.clamp(0, self.width as i64) as u32;
        let r0 = r0.clamp(0, self.height as i64) as u32;
        let r1 = r1.clamp(0, self.height as i64) as u32;
        (c1 > c0 && r1 > r0).then_some((c0, c1, r0, r1))
    }

    /// Decode one block into f64 samples (block_w x rows).
    fn decode_block(&self, src: &dyn ByteSource, idx: usize) -> anyhow::Result<Vec<f64>> {
        let bw = self.block_w as usize;
        let rows = if self.tiled {
            self.block_h as usize
        } else {
            let first = idx as u32 * self.block_h;
            (self.height - first).min(self.block_h) as usize
        };
        let bps = (self.bits / 8) as usize;
        let expect = bw * rows * bps;
        let (off, cnt) = (self.offsets[idx], self.counts[idx]);
        if cnt == 0 {
            // Sparse block: all nodata.
            return Ok(vec![self.nodata.unwrap_or(0.0); bw * rows]);
        }
        let raw = src.read(off, cnt)?;
        let mut data = match self.compression {
            1 => raw,
            5 => weezl::decode::Decoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8).decode(&raw).map_err(|e| anyhow::anyhow!("LZW: {e:?}"))?,
            8 | 32946 => {
                let mut out = Vec::with_capacity(expect);
                flate2::read::ZlibDecoder::new(&raw[..]).read_to_end(&mut out)?;
                out
            }
            50000 => {
                let mut out = Vec::with_capacity(expect);
                ruzstd::decoding::StreamingDecoder::new(&raw[..]).map_err(|e| anyhow::anyhow!("zstd: {e}"))?.read_to_end(&mut out)?;
                out
            }
            c => anyhow::bail!("{}: compression {c} is not supported", src.name()),
        };
        anyhow::ensure!(data.len() >= expect, "{}: block {idx} decoded to {} of {expect} bytes", src.name(), data.len());
        data.truncate(expect);
        let row_bytes = bw * bps;
        match self.predictor {
            1 => {}
            2 => {
                for r in 0..rows {
                    let row = &mut data[r * row_bytes..(r + 1) * row_bytes];
                    match bps {
                        1 => {
                            for i in 1..bw {
                                row[i] = row[i].wrapping_add(row[i - 1]);
                            }
                        }
                        2 => {
                            for i in 1..bw {
                                let v = u16le(row, i * 2).wrapping_add(u16le(row, (i - 1) * 2));
                                row[i * 2..i * 2 + 2].copy_from_slice(&v.to_le_bytes());
                            }
                        }
                        4 => {
                            for i in 1..bw {
                                let v = u32le(row, i * 4).wrapping_add(u32le(row, (i - 1) * 4));
                                row[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
                            }
                        }
                        _ => anyhow::bail!("predictor 2 with {bps}-byte samples"),
                    }
                }
            }
            3 => {
                // Floating-point predictor: bytes differenced along the row,
                // stored as byte planes, most significant first.
                let mut tmp = vec![0u8; row_bytes];
                for r in 0..rows {
                    let row = &mut data[r * row_bytes..(r + 1) * row_bytes];
                    for i in 1..row_bytes {
                        row[i] = row[i].wrapping_add(row[i - 1]);
                    }
                    for i in 0..bw {
                        for p in 0..bps {
                            tmp[i * bps + (bps - 1 - p)] = row[p * bw + i];
                        }
                    }
                    row.copy_from_slice(&tmp);
                }
            }
            p => anyhow::bail!("predictor {p} is not supported"),
        }
        let n = bw * rows;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let o = i * bps;
            let v = match (self.sample_format, self.bits) {
                (3, 32) => f32::from_le_bytes(data[o..o + 4].try_into().unwrap()) as f64,
                (3, 64) => f64::from_le_bytes(data[o..o + 8].try_into().unwrap()),
                (2, 8) => data[o] as i8 as f64,
                (2, 16) => u16le(&data, o) as i16 as f64,
                (2, 32) => u32le(&data, o) as i32 as f64,
                (_, 8) => data[o] as f64,
                (_, 16) => u16le(&data, o) as f64,
                (_, 32) => u32le(&data, o) as f64,
                (f, b) => anyhow::bail!("sample format {f} with {b} bits"),
            };
            out.push(v);
        }
        Ok(out)
    }

    /// Read the window covering `bounds`; `None` if the image misses it.
    /// Blocks are fetched up to 4 at a time.
    ///
    /// The +-180 degree line: `bounds` may run past it (`west < -180` or
    /// `east > 180`, see [`GeoBounds`]). The image is then read where the
    /// box lies in its own longitudes (the box moved by 360 degrees either
    /// way), and the result is given back in the box's longitudes, so a
    /// raster that crosses the line is continuous. A global image gives one
    /// part from each side, joined.
    pub fn read_bounds(&self, src: &dyn ByteSource, bounds: GeoBounds) -> anyhow::Result<Option<GeoRaster>> {
        let mut parts = Vec::new();
        for shift in [0.0, -360.0, 360.0] {
            let b = GeoBounds { west: bounds.west + shift, east: bounds.east + shift, ..bounds };
            if let Some(mut r) = self.read_bounds_plain(src, b)? {
                r.west_lon -= shift;
                parts.push(r);
            }
        }
        Ok(match parts.len() {
            0 => None,
            1 => parts.pop(),
            _ => {
                let nodata = self.nodata.map(|v| v as f32);
                Some(GeoRaster::mosaic(&parts, bounds, nodata.unwrap_or(f32::NAN), nodata))
            }
        })
    }

    fn read_bounds_plain(&self, src: &dyn ByteSource, bounds: GeoBounds) -> anyhow::Result<Option<GeoRaster>> {
        let Some((c0, c1, r0, r1)) = self.window(bounds) else { return Ok(None) };
        let (w, h) = (c1 - c0, r1 - r0);
        let nodata = self.nodata.unwrap_or(f64::NAN);
        let mut out = vec![nodata as f32; (w * h) as usize];
        let bx0 = c0 / self.block_w;
        let bx1 = (c1 - 1) / self.block_w;
        let by0 = r0 / self.block_h;
        let by1 = (r1 - 1) / self.block_h;
        let mut jobs = Vec::new();
        for by in by0..=by1 {
            for bx in bx0..=bx1 {
                jobs.push((bx, by));
            }
        }
        type Block = ((u32, u32), Vec<f64>);
        let results: Vec<anyhow::Result<Block>> = parallel_map(&jobs, 4, |&(bx, by)| {
            let idx = if self.tiled { (by * self.blocks_across() + bx) as usize } else { by as usize };
            anyhow::ensure!(idx < self.offsets.len(), "{}: block {idx} out of range", src.name());
            Ok(((bx, by), self.decode_block(src, idx)?))
        });
        for r in results {
            let ((bx, by), block) = r?;
            let bw = self.block_w as usize;
            let rows = block.len() / bw;
            for br in 0..rows {
                let gy = by * self.block_h + br as u32;
                if gy < r0 || gy >= r1 {
                    continue;
                }
                for bc in 0..bw {
                    let gx = bx * self.block_w + bc as u32;
                    if gx < c0 || gx >= c1 {
                        continue;
                    }
                    out[((gy - r0) * w + (gx - c0)) as usize] = block[br * bw + bc] as f32;
                }
            }
        }
        Ok(Some(GeoRaster {
            north_lat: self.y0 - r0 as f64 * self.dy,
            west_lon: self.x0 + c0 as f64 * self.dx,
            dlat: self.dy,
            dlon: self.dx,
            width: w,
            height: h,
            data: out,
            nodata: self.nodata.map(|v| v as f32),
        }))
    }
}

fn src_len_hint(src: &dyn ByteSource) -> Option<u64> {
    // Local files: their length. Remote: unknown.
    let p = std::path::PathBuf::from(src.name());
    std::fs::metadata(p).ok().map(|m| m.len())
}

/// Map `f` over `items` with up to `threads` workers, keeping order.
pub fn parallel_map<T: Sync, R: Send>(items: &[T], threads: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    if items.len() <= 1 || threads <= 1 {
        return items.iter().map(&f).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let slots: Vec<std::sync::Mutex<Option<R>>> = items.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..threads.min(items.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= items.len() {
                    break;
                }
                let r = f(&items[i]);
                *slots[i].lock().unwrap() = Some(r);
            });
        }
    });
    slots.into_iter().map(|m| m.into_inner().unwrap().expect("every item mapped")).collect()
}

/// Read the part of a remote COG covering `bounds` (cached range reads).
/// `Ok(None)` when the file exists but misses the box.
pub fn read_window(url: &str, source_id: &'static str, bounds: GeoBounds, cache: &Cache) -> anyhow::Result<Option<GeoRaster>> {
    let src = HttpSource { url: url.to_string(), source_id, cache };
    let tiff = Tiff::open(&src)?;
    tiff.read_bounds(&src, bounds)
}

/// Write a small tiled, deflated f32 GeoTIFF (tests). `x0_corner`,
/// `y0_corner`: the north-west corner; `d`: degrees per pixel.
#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn write_test_tiff(width: u32, height: u32, block: u32, x0_corner: f64, y0_corner: f64, d: f64, data: &[f32], predictor: u16) -> Vec<u8> {
    use std::io::Write;
    let across = width.div_ceil(block);
    let down = height.div_ceil(block);
    let mut blocks = Vec::new();
    for by in 0..down {
        for bx in 0..across {
            let bw = block as usize;
            let mut raw = vec![0u8; bw * bw * 4];
            for r in 0..bw {
                for c in 0..bw {
                    let (gx, gy) = (bx * block + c as u32, by * block + r as u32);
                    let v = if gx < width && gy < height { data[(gy * width + gx) as usize] } else { 0.0 };
                    raw[(r * bw + c) * 4..(r * bw + c) * 4 + 4].copy_from_slice(&v.to_le_bytes());
                }
            }
            if predictor == 3 {
                let rb = bw * 4;
                for r in 0..bw {
                    let row = raw[r * rb..(r + 1) * rb].to_vec();
                    let mut planes = vec![0u8; rb];
                    for i in 0..bw {
                        for p in 0..4 {
                            planes[p * bw + i] = row[i * 4 + (3 - p)];
                        }
                    }
                    for i in (1..rb).rev() {
                        planes[i] = planes[i].wrapping_sub(planes[i - 1]);
                    }
                    raw[r * rb..(r + 1) * rb].copy_from_slice(&planes);
                }
            }
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            z.write_all(&raw).unwrap();
            blocks.push(z.finish().unwrap());
        }
    }
    // Layout: header(8) | IFD | extra values | blocks.
    let nb = blocks.len();
    let mut entries: Vec<(u16, u16, u32, Vec<u8>)> = Vec::new();
    let short = |v: u16| v.to_le_bytes().to_vec();
    let long = |v: u32| v.to_le_bytes().to_vec();
    entries.push((256, 4, 1, long(width)));
    entries.push((257, 4, 1, long(height)));
    entries.push((258, 3, 1, short(32)));
    entries.push((259, 3, 1, short(8)));
    entries.push((277, 3, 1, short(1)));
    entries.push((317, 3, 1, short(predictor)));
    entries.push((322, 4, 1, long(block)));
    entries.push((323, 4, 1, long(block)));
    entries.push((324, 4, nb as u32, vec![0; nb * 4])); // filled below
    entries.push((325, 4, nb as u32, blocks.iter().flat_map(|b| (b.len() as u32).to_le_bytes()).collect()));
    entries.push((339, 3, 1, short(3)));
    entries.push((33550, 12, 3, [d, d, 0.0].iter().flat_map(|v| v.to_le_bytes()).collect()));
    entries.push((33922, 12, 6, [0.0, 0.0, 0.0, x0_corner, y0_corner, 0.0].iter().flat_map(|v| v.to_le_bytes()).collect()));
    entries.push((42113, 2, 7, b"-9999\0\0".to_vec()));
    let ifd_len = 2 + entries.len() * 12 + 4;
    let extra_off = 8 + ifd_len;
    let mut extras: Vec<u8> = Vec::new();
    let mut offs = Vec::new();
    for e in &entries {
        if e.3.len() > 4 {
            offs.push(Some(extra_off + extras.len()));
            extras.extend_from_slice(&e.3);
            if extras.len() % 2 == 1 {
                extras.push(0);
            }
        } else {
            offs.push(None);
        }
    }
    let blocks_start = extra_off + extras.len();
    // Patch tile offsets inside extras.
    let mut pos = blocks_start;
    let tile_off_entry = entries.iter().position(|e| e.0 == 324).unwrap();
    let mut tile_offsets = Vec::new();
    for b in &blocks {
        tile_offsets.extend_from_slice(&(pos as u32).to_le_bytes());
        pos += b.len();
    }
    if let Some(o) = offs[tile_off_entry] {
        let at = o - extra_off;
        extras[at..at + tile_offsets.len()].copy_from_slice(&tile_offsets);
    } else {
        entries[tile_off_entry].3 = tile_offsets;
    }
    let mut f = Vec::new();
    f.extend_from_slice(b"II");
    f.extend_from_slice(&42u16.to_le_bytes());
    f.extend_from_slice(&8u32.to_le_bytes());
    f.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (e, o) in entries.iter().zip(&offs) {
        f.extend_from_slice(&e.0.to_le_bytes());
        f.extend_from_slice(&e.1.to_le_bytes());
        f.extend_from_slice(&e.2.to_le_bytes());
        match o {
            Some(o) => f.extend_from_slice(&(*o as u32).to_le_bytes()),
            None => {
                let mut v = e.3.clone();
                v.resize(4, 0);
                f.extend_from_slice(&v);
            }
        }
    }
    f.extend_from_slice(&0u32.to_le_bytes());
    f.extend_from_slice(&extras);
    for b in &blocks {
        f.extend_from_slice(b);
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tiff(predictor: u16) -> (Vec<u8>, Vec<f32>) {
        let (w, h) = (50u32, 37u32);
        let data: Vec<f32> = (0..w * h).map(|i| (i % w) as f32 * 1.5 - (i / w) as f32 * 0.25).collect();
        // Corner at 114.0E 23.0N, 0.01° pixels.
        (write_test_tiff(w, h, 16, 114.0, 23.0, 0.01, &data, predictor), data)
    }

    #[test]
    fn reads_a_window() {
        for pred in [1, 3] {
            let (bytes, data) = sample_tiff(pred);
            let src = MemSource(bytes);
            let t = Tiff::open(&src).unwrap();
            assert_eq!((t.width, t.height, t.block_w, t.nodata), (50, 37, 16, Some(-9999.0)));
            assert!((t.x0 - 114.005).abs() < 1e-12 && (t.y0 - 22.995).abs() < 1e-12);
            let b = GeoBounds { south: 22.80, west: 114.10, north: 22.90, east: 114.25 };
            let r = t.read_bounds(&src, b).unwrap().unwrap();
            // Every sample matches the source at its own position.
            for j in 0..r.height {
                for i in 0..r.width {
                    let col = ((r.west_lon + i as f64 * r.dlon - t.x0) / t.dx).round() as u32;
                    let row = ((t.y0 - (r.north_lat - j as f64 * r.dlat)) / t.dy).round() as u32;
                    assert_eq!(r.data[(j * r.width + i) as usize], data[(row * 50 + col) as usize]);
                }
            }
            assert!(r.west_lon <= b.west && r.west_lon + (r.width - 1) as f64 * r.dlon >= b.east);
            assert!(r.north_lat >= b.north && r.north_lat - (r.height - 1) as f64 * r.dlat <= b.south);
            // Outside the image: None.
            assert!(t.read_bounds(&src, GeoBounds { south: 0.0, west: 0.0, north: 1.0, east: 1.0 }).unwrap().is_none());
        }
    }

    #[test]
    fn parallel_map_keeps_order() {
        let v: Vec<u32> = (0..100).collect();
        assert_eq!(parallel_map(&v, 4, |x| x * 2), v.iter().map(|x| x * 2).collect::<Vec<_>>());
    }
}
