//! Pictures of what a fetch got, projected to the site's local frame (the
//! same `to_local_grid` the converter can use): heights with hillshade,
//! water mask and HydroRIVERS lines; WorldCover; the far land with GEBCO.
//!
//! ```text
//! cargo run -p wi_fetch --example preview -- <lat> <lon> <size_m> <out_dir> [fixture.wifa]
//! ```
//! Without a fixture it fetches through the cache (set WI_OFFLINE=1 to be
//! sure nothing is downloaded).

use std::io::Write;
use wi_fetch::{FetchRequest, FetchedArea, Resample};
use wi_site::{Area, GridSpec};

fn png(path: &std::path::Path, w: u32, h: u32, rgb: &[u8]) -> anyhow::Result<()> {
    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(data);
        out.extend(&c);
        out.extend(crc(&c).to_be_bytes());
    }
    let mut raw = Vec::with_capacity((w * 3 + 1) as usize * h as usize);
    for row in rgb.chunks(w as usize * 3) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&raw)?;
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend(w.to_be_bytes());
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z.finish()?);
    chunk(&mut out, b"IEND", &[]);
    std::fs::write(path, out)?;
    Ok(())
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Height colour: sea blues below 0, greens to browns to white above.
fn height_colour(h: f32, hmax: f32) -> [f32; 3] {
    if h < 0.0 {
        lerp([90.0, 150.0, 200.0], [20.0, 50.0, 110.0], (-h / 60.0).clamp(0.0, 1.0))
    } else {
        let t = (h / hmax.max(20.0)).clamp(0.0, 1.0);
        if t < 0.5 {
            lerp([90.0, 140.0, 80.0], [190.0, 170.0, 110.0], t * 2.0)
        } else {
            lerp([190.0, 170.0, 110.0], [245.0, 245.0, 240.0], (t - 0.5) * 2.0)
        }
    }
}

fn worldcover_colour(c: u8) -> [u8; 3] {
    match c {
        10 => [0, 100, 0],
        20 => [255, 187, 34],
        30 => [255, 255, 76],
        40 => [240, 150, 255],
        50 => [250, 0, 0],
        60 => [180, 180, 180],
        70 => [240, 240, 240],
        80 => [0, 100, 200],
        90 => [0, 150, 160],
        95 => [0, 207, 117],
        100 => [250, 230, 160],
        _ => [0, 0, 0],
    }
}

/// Shaded height image of a grid, north up.
fn render_heights(g: &wi_site::Grid<f32>, water: Option<&wi_site::Grid<f32>>) -> Vec<u8> {
    let (nx, ny) = (g.spec.nx, g.spec.ny);
    let hmax = g.data.iter().copied().filter(|v| v.is_finite()).fold(0.0f32, f32::max);
    let s = g.spec.spacing_m as f32;
    let mut rgb = vec![0u8; (nx * ny * 3) as usize];
    for j in 0..ny {
        for i in 0..nx {
            let h = g.get(i, j);
            let hx = g.get((i + 1).min(nx - 1), j) - g.get(i.saturating_sub(1), j);
            let hy = g.get(i, (j + 1).min(ny - 1)) - g.get(i, j.saturating_sub(1));
            // Light from the north-west.
            let (nxv, nyv) = (-hx / (2.0 * s), -hy / (2.0 * s));
            let shade = ((-nxv + nyv) * 0.7 / (1.0 + nxv * nxv + nyv * nyv).sqrt() + 0.8).clamp(0.35, 1.25);
            let mut c = height_colour(h, hmax).map(|v| v * shade);
            if let Some(w) = water {
                match w.get(i, j) as u8 {
                    1 => c = lerp(c, [30.0, 80.0, 170.0], 0.55),
                    2 => c = [60.0, 120.0, 220.0],
                    3 => c = [40.0, 160.0, 230.0],
                    _ => {}
                }
            }
            let o = (((ny - 1 - j) * nx + i) * 3) as usize;
            rgb[o..o + 3].copy_from_slice(&c.map(|v| v.clamp(0.0, 255.0) as u8));
        }
    }
    rgb
}

fn draw_rivers(rgb: &mut [u8], spec: GridSpec, tm: &wi_site::LocalTm, d: &FetchedArea) {
    let (nx, ny) = (spec.nx as i64, spec.ny as i64);
    for r in &d.rivers {
        let pts: Vec<(f64, f64)> = r.points.iter().map(|&(lat, lon)| tm.to_local(lat, lon)).collect();
        let width = 1 + (r.order as i64 / 3);
        for w in pts.windows(2) {
            let ((x0, y0), (x1, y1)) = (w[0], w[1]);
            let n = (((x1 - x0).hypot(y1 - y0)) / (spec.spacing_m * 0.5)).ceil().max(1.0) as i64;
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
                let i = ((x - spec.origin_x) / spec.spacing_m).round() as i64;
                let j = ((y - spec.origin_y) / spec.spacing_m).round() as i64;
                for di in -width / 2..=width / 2 {
                    for dj in -width / 2..=width / 2 {
                        let (ii, jj) = (i + di, j + dj);
                        if ii >= 0 && jj >= 0 && ii < nx && jj < ny {
                            let o = (((ny - 1 - jj) * nx + ii) * 3) as usize;
                            rgb[o..o + 3].copy_from_slice(&[0, 220, 255]);
                        }
                    }
                }
            }
        }
    }
}

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    anyhow::ensure!(a.len() >= 5, "usage: preview <lat> <lon> <size_m> <out_dir> [fixture.wifa]");
    let (lat, lon, size): (f64, f64, f64) = (a[1].parse()?, a[2].parse()?, a[3].parse()?);
    let out = std::path::PathBuf::from(&a[4]);
    std::fs::create_dir_all(&out)?;
    let area = Area::new(lat, lon, size);
    let req = FetchRequest::new(area.clone());
    let d = match a.get(5) {
        Some(f) => FetchedArea::load(std::path::Path::new(f))?,
        None => wi_fetch::fetch(&req, &wi_fetch::cache::Cache::from_env())?,
    };
    let tm = area.projection();
    let tag = format!("{}_{:.0}", area.label().replace(['°', ' '], "").replace('.', "p"), size);
    // Map: 10 m grid (the site's main grid).
    let spec = area.main_grid();
    let h = d.dem.to_local_grid(&tm, spec, Resample::Bilinear, f32::NAN);
    let wm = d.dem_water_mask.to_local_grid(&tm, spec, Resample::Nearest, 0.0);
    let mut rgb = render_heights(&h, Some(&wm));
    draw_rivers(&mut rgb, spec, &tm, &d);
    let p = out.join(format!("{tag}_heights_water_rivers.png"));
    png(&p, spec.nx, spec.ny, &rgb)?;
    println!("{}", p.display());
    // Land cover.
    let lc = d.land_cover.to_local_grid(&tm, spec, Resample::Nearest, 0.0);
    let mut rgb = vec![0u8; spec.len() * 3];
    for j in 0..spec.ny {
        for i in 0..spec.nx {
            let o = (((spec.ny - 1 - j) * spec.nx + i) * 3) as usize;
            rgb[o..o + 3].copy_from_slice(&worldcover_colour(lc.get(i, j) as u8));
        }
    }
    let p = out.join(format!("{tag}_landcover.png"));
    png(&p, spec.nx, spec.ny, &rgb)?;
    println!("{}", p.display());
    // Far land: GLO-90 on land, GEBCO at sea, 90 m grid; map square outlined.
    if !d.far_dem.is_empty() {
        let fspec = GridSpec::centered(2.0 * area.far_radius_m, 90.0);
        let fh = d.far_dem.to_local_grid(&tm, fspec, Resample::Bilinear, f32::NAN);
        let fw = d.far_water_mask.to_local_grid(&tm, fspec, Resample::Nearest, 0.0);
        let gb = d.bathymetry.to_local_grid(&tm, fspec, Resample::Bilinear, 0.0);
        let mut g = fh.clone();
        for k in 0..g.data.len() {
            if fw.data[k] as u8 == 1 || !g.data[k].is_finite() {
                g.data[k] = gb.data[k].min(-0.5);
            }
        }
        let mut rgb = render_heights(&g, None);
        let half = size / 2.0;
        for j in 0..fspec.ny {
            for i in 0..fspec.nx {
                let (x, y) = fspec.pos(i, j);
                let edge = (x.abs() - half).abs() < 90.0 && y.abs() <= half || (y.abs() - half).abs() < 90.0 && x.abs() <= half;
                if edge {
                    let o = (((fspec.ny - 1 - j) * fspec.nx + i) * 3) as usize;
                    rgb[o..o + 3].copy_from_slice(&[255, 40, 40]);
                }
            }
        }
        let p = out.join(format!("{tag}_far_gebco.png"));
        png(&p, fspec.nx, fspec.ny, &rgb)?;
        println!("{}", p.display());
    }
    Ok(())
}
