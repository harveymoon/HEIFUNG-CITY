//! Pictures of a converted site, for checking the conversion by eye
//! (`wi convert ... --preview x.png`): left the map (hillshade, height
//! tints, trees, built-up, sea / lake / river, 10 m contours), right the
//! bare relief alone (grey hillshade), so smoothing and detail show.

use std::io::Write;
use wi_site::{land_cover, Site, WaterKind};

pub struct Image {
    pub width: u32,
    pub height: u32,
    /// RGB, top row first.
    pub rgb: Vec<u8>,
}

fn shade(site: &Site, i: u32, j: u32) -> f32 {
    let g = &site.height;
    let s = g.spec;
    let (i0, i1) = (i.saturating_sub(1), (i + 1).min(s.nx - 1));
    let (j0, j1) = (j.saturating_sub(1), (j + 1).min(s.ny - 1));
    let dx = (g.get(i1, j) - g.get(i0, j)) / ((i1 - i0) as f32 * s.spacing_m as f32);
    let dy = (g.get(i, j1) - g.get(i, j0)) / ((j1 - j0) as f32 * s.spacing_m as f32);
    // Sun from the north-west, 45° up; z exaggerated x2 to show detail.
    let (nx, ny, nz) = (-2.0 * dx, -2.0 * dy, 1.0);
    let l = (nx * nx + ny * ny + nz * nz).sqrt();
    let (lx, ly, lz) = (-0.5f32, 0.5f32, std::f32::consts::FRAC_1_SQRT_2);
    ((nx * lx + ny * ly + nz * lz) / l).clamp(0.0, 1.0)
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn tint(h: f32) -> [f32; 3] {
    let stops: [(f32, [f32; 3]); 5] = [(0.0, [0.55, 0.68, 0.42]), (20.0, [0.72, 0.74, 0.50]), (80.0, [0.76, 0.66, 0.48]), (250.0, [0.62, 0.52, 0.42]), (700.0, [0.95, 0.95, 0.95])];
    for w in stops.windows(2) {
        if h <= w[1].0 {
            return lerp3(w[0].1, w[1].1, ((h - w[0].0) / (w[1].0 - w[0].0)).clamp(0.0, 1.0));
        }
    }
    stops[4].1
}

/// The two panels side by side, one pixel per main-grid sample.
pub fn render(site: &Site) -> Image {
    let s = site.height.spec;
    let (w, h) = (s.nx * 2 + 8, s.ny);
    let mut rgb = vec![255u8; (w * h * 3) as usize];
    for row in 0..s.ny {
        let j = s.ny - 1 - row;
        for i in 0..s.nx {
            let k = s.index(i, j);
            let z = site.height.data[k];
            let sh = shade(site, i, j);
            let water = site.water.data[k];
            let c = if water == WaterKind::Sea as u8 || water == WaterKind::Tidal as u8 {
                let d = (-z).max(0.0);
                lerp3([0.45, 0.70, 0.85], [0.10, 0.22, 0.45], (d / 40.0).sqrt().min(1.0))
            } else if water == WaterKind::Lake as u8 {
                [0.30, 0.55, 0.80]
            } else if water == WaterKind::River as u8 {
                [0.20, 0.45, 0.85]
            } else {
                let mut c = tint(z);
                let t = site.tree_cover.data[k] as f32 / 100.0;
                c = lerp3(c, [0.16, 0.38, 0.18], t * 0.8);
                if site.land_cover.data[k] == land_cover::BUILT_UP {
                    c = lerp3(c, [0.55, 0.52, 0.55], 0.6);
                }
                let l = 0.55 + 0.6 * sh;
                c = [c[0] * l, c[1] * l, c[2] * l];
                // 10 m contours.
                let band = |v: f32| (v / 10.0).floor();
                if i + 1 < s.nx && band(z) != band(site.height.get(i + 1, j)) || j + 1 < s.ny && band(z) != band(site.height.get(i, j + 1)) {
                    c = lerp3(c, [0.25, 0.2, 0.15], 0.35);
                }
                c
            };
            let p = ((row * w + i) * 3) as usize;
            for (q, v) in c.iter().enumerate() {
                rgb[p + q] = (v.clamp(0.0, 1.0) * 255.0) as u8;
            }
            let g = (40.0 + 210.0 * sh) as u8;
            let p2 = ((row * w + s.nx + 8 + i) * 3) as usize;
            rgb[p2..p2 + 3].copy_from_slice(&[g, g, g]);
        }
    }
    Image { width: w, height: h, rgb }
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// Encode as PNG (8-bit RGB).
pub fn png(img: &Image) -> Vec<u8> {
    let mut raw = Vec::with_capacity(img.rgb.len() + img.height as usize);
    for row in img.rgb.chunks_exact(img.width as usize * 3) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    z.write_all(&raw).unwrap();
    let idat = z.finish().unwrap();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(body);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&img.width.to_be_bytes());
    ihdr.extend_from_slice(&img.height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &idat);
    chunk(b"IEND", &[]);
    out
}

/// The fetched surface model as it comes (bicubic onto the 10 m grid,
/// holes filled, no other cleanup, WorldCover water only), for a
/// before / after picture.
pub fn raw_site(area: &wi_site::Area, data: &wi_fetch::FetchedArea) -> anyhow::Result<Site> {
    let mut site = Site::blank(area.clone());
    let mut work = crate::resample::apply(&mut site, data)?;
    let spec = work.coarse.spec;
    crate::heights::fill_voids(&mut work.coarse.data, spec.nx as usize, spec.ny as usize);
    let main = site.height.spec;
    for j in 0..main.ny {
        for i in 0..main.nx {
            let (x, y) = main.pos(i, j);
            site.height.set(i, j, crate::heights::catmull_rom(&work.coarse, x, y));
        }
    }
    for k in 0..main.len() {
        if site.land_cover.data[k] == land_cover::WATER {
            site.water.data[k] = WaterKind::Lake as u8;
        }
    }
    Ok(site)
}

pub fn write_png(site: &Site, path: impl AsRef<std::path::Path>) -> anyhow::Result<()> {
    std::fs::write(path, png(&render(site)))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn crc_known() {
        assert_eq!(super::crc32(b"IEND"), 0xAE42_6082);
    }
}
