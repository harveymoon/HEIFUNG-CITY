//! CPU preview renders of a site: no GPU, no window, deterministic.
//!
//! - [`ColorGrid`]: one colour per 10 m cell for the chosen [`Layers`]
//!   (shaded relief, water, rivers, tree cover, land cover). Computed once per
//!   site and layer choice; the plan view is this grid as an image.
//! - [`oblique_view`]: a 3D look at the heightfield from any side, a classic
//!   "voxel space" ray march (front to back, one occlusion line per column),
//!   with the far land beyond the map when the site has it.
//! - [`Image::save_png`]: write any of these as a PNG.

use std::path::Path;
use wi_site::{land_cover, Site, WaterKind};

/// An RGBA8 image, row 0 at the top (north up for the plan view).
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn new(width: u32, height: u32, fill: [u8; 4]) -> Self {
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for _ in 0..width as usize * height as usize {
            rgba.extend_from_slice(&fill);
        }
        Image { width, height, rgba }
    }

    #[inline]
    pub fn put(&mut self, x: u32, y: u32, c: [u8; 4]) {
        let k = (y as usize * self.width as usize + x as usize) * 4;
        self.rgba[k..k + 4].copy_from_slice(&c);
    }

    #[inline]
    pub fn get(&self, x: u32, y: u32) -> [u8; 4] {
        let k = (y as usize * self.width as usize + x as usize) * 4;
        [self.rgba[k], self.rgba[k + 1], self.rgba[k + 2], self.rgba[k + 3]]
    }

    /// Read an 8-bit PNG (as [`Self::save_png`] writes them, or RGB).
    pub fn from_png(bytes: &[u8]) -> anyhow::Result<Image> {
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
        dec.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = dec.read_info()?;
        let mut buf = vec![0u8; reader.output_buffer_size().ok_or_else(|| anyhow::anyhow!("png too large"))?];
        let info = reader.next_frame(&mut buf)?;
        let data = &buf[..info.buffer_size()];
        let rgba: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => data.to_vec(),
            png::ColorType::Rgb => data.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
            other => anyhow::bail!("png colour type {other:?} not handled"),
        };
        anyhow::ensure!(rgba.len() == info.width as usize * info.height as usize * 4, "png size mismatch");
        Ok(Image { width: info.width, height: info.height, rgba })
    }

    /// Write as an 8-bit RGBA PNG (creates the folder).
    pub fn save_png(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let path = path.as_ref();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let f = std::io::BufWriter::new(std::fs::File::create(path)?);
        let mut enc = png::Encoder::new(f, self.width, self.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header()?;
        w.write_image_data(&self.rgba)?;
        w.finish()?;
        Ok(())
    }
}

/// Which layers the preview draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Layers {
    /// Hill shading (light from the north-west).
    pub relief: bool,
    /// Sea, lakes and rivers in blue (off: the bed is shown as ground).
    pub water: bool,
    /// River centre lines, drawn at their width (at least one cell); dry
    /// beds in a sand colour.
    pub rivers: bool,
    /// Tree cover tint.
    pub trees: bool,
    /// ESA WorldCover classes in their legend colours (off: land in natural
    /// colours by cover, see [`natural_cover_color`]).
    pub land_cover: bool,
}

impl Default for Layers {
    fn default() -> Self {
        Layers { relief: true, water: true, rivers: true, trees: true, land_cover: false }
    }
}

impl Layers {
    pub const RELIEF_ONLY: Layers = Layers { relief: true, water: false, rivers: false, trees: false, land_cover: false };
    pub const WATER: Layers = Layers { relief: true, water: true, rivers: true, trees: false, land_cover: false };
    pub const TREES: Layers = Layers { relief: true, water: true, rivers: false, trees: true, land_cover: false };
    pub const COVER: Layers = Layers { relief: true, water: true, rivers: true, trees: false, land_cover: true };
}

/// The official WorldCover legend colours.
pub fn land_cover_color(code: u8) -> [u8; 3] {
    match code {
        land_cover::TREES => [0, 100, 0],
        land_cover::SHRUBLAND => [255, 187, 34],
        land_cover::GRASSLAND => [255, 255, 76],
        land_cover::CROPLAND => [240, 150, 255],
        land_cover::BUILT_UP => [250, 0, 0],
        land_cover::BARE => [180, 180, 180],
        land_cover::SNOW_ICE => [240, 240, 240],
        land_cover::WATER => [0, 100, 200],
        land_cover::WETLAND => [0, 150, 160],
        land_cover::MANGROVES => [0, 207, 117],
        land_cover::MOSS_LICHEN => [250, 230, 160],
        _ => [60, 60, 60],
    }
}

/// Natural colours by land cover for the plan view: a desert reads as sand,
/// farmland as fields, a town as grey, whatever its height. `None` for
/// classes that say nothing about the ground's colour (water, no data).
pub fn natural_cover_color(code: u8) -> Option<[f32; 3]> {
    Some(match code {
        land_cover::TREES | land_cover::MANGROVES => [96.0, 140.0, 84.0],
        land_cover::SHRUBLAND => [150.0, 154.0, 98.0],
        land_cover::GRASSLAND => [134.0, 166.0, 96.0],
        land_cover::CROPLAND => [176.0, 180.0, 112.0],
        land_cover::BUILT_UP => [156.0, 150.0, 146.0],
        land_cover::BARE => [208.0, 190.0, 150.0],
        land_cover::SNOW_ICE => [240.0, 242.0, 246.0],
        land_cover::WETLAND => [104.0, 142.0, 122.0],
        land_cover::MOSS_LICHEN => [172.0, 170.0, 128.0],
        _ => return None,
    })
}

/// Land in the plan view: the cover's natural colour, shifted a little by
/// height so high ground still reads (a quarter of the height colour).
pub fn land_color(cover: u8, h: f32) -> [f32; 3] {
    match natural_cover_color(cover) {
        Some(c) => mix(c, land_height_color(h), 0.25),
        None => land_height_color(h),
    }
}

/// Height colours for land, metres above sea level.
pub fn land_height_color(h: f32) -> [f32; 3] {
    const STOPS: [(f32, [f32; 3]); 7] = [
        (0.0, [112.0, 152.0, 96.0]),
        (40.0, [146.0, 172.0, 104.0]),
        (150.0, [196.0, 184.0, 124.0]),
        (400.0, [176.0, 140.0, 100.0]),
        (900.0, [150.0, 118.0, 96.0]),
        (1800.0, [200.0, 196.0, 192.0]),
        (3000.0, [250.0, 250.0, 252.0]),
    ];
    ramp(&STOPS, h)
}

/// Water colours by depth below the surface, metres.
pub fn water_depth_color(d: f32) -> [f32; 3] {
    const STOPS: [(f32, [f32; 3]); 4] = [(0.0, [128.0, 196.0, 222.0]), (4.0, [72.0, 150.0, 205.0]), (25.0, [34.0, 92.0, 160.0]), (200.0, [14.0, 40.0, 96.0])];
    ramp(&STOPS, d)
}

fn ramp(stops: &[(f32, [f32; 3])], v: f32) -> [f32; 3] {
    if v <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if v <= b {
            let t = (v - a) / (b - a);
            return [ca[0] + (cb[0] - ca[0]) * t, ca[1] + (cb[1] - ca[1]) * t, ca[2] + (cb[2] - ca[2]) * t];
        }
    }
    stops[stops.len() - 1].1
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn to_u8(c: [f32; 3]) -> [u8; 3] {
    [c[0].clamp(0.0, 255.0) as u8, c[1].clamp(0.0, 255.0) as u8, c[2].clamp(0.0, 255.0) as u8]
}

const RIVER_COLOR: [f32; 3] = [40.0, 112.0, 212.0];
/// Dry beds (seasonal rivers): pale sand.
const DRY_BED_COLOR: [f32; 3] = [226.0, 206.0, 160.0];
const TREE_COLOR: [f32; 3] = [30.0, 84.0, 36.0];

/// Hill-shade factor for a surface gradient (light from the north-west,
/// 45° up). 1.0 on flat ground.
fn shade(dzdx: f32, dzdy: f32) -> f32 {
    let (nx, ny, nz) = (-dzdx, -dzdy, 1.0f32);
    let len = (nx * nx + ny * ny + nz * nz).sqrt();
    let (lx, ly, lz) = (-0.5f32, 0.5f32, std::f32::consts::FRAC_1_SQRT_2);
    let d = ((nx * lx + ny * ly + nz * lz) / len).max(0.0);
    0.25 + 0.75 * d / lz
}

/// One colour and one display height per main-grid cell.
#[derive(Clone, Debug)]
pub struct ColorGrid {
    pub nx: u32,
    pub ny: u32,
    /// Row-major like the site grids: south row first.
    pub rgb: Vec<[u8; 3]>,
    /// The visible surface: ground on land, the water surface on water.
    pub surface: Vec<f32>,
}

impl ColorGrid {
    pub fn new(site: &Site, layers: Layers) -> Self {
        let spec = site.height.spec;
        let (nx, ny) = (spec.nx, spec.ny);
        let n = spec.len();
        let sp = spec.spacing_m as f32;
        // The visible surface.
        let mut surface = vec![0.0f32; n];
        for (k, s) in surface.iter_mut().enumerate() {
            let h = site.height.data[k];
            *s = if layers.water { water_surface(site, k).map_or(h, |w| w.max(h)) } else { h };
        }
        let h_at = |i: i64, j: i64| -> f32 {
            let i = i.clamp(0, nx as i64 - 1) as usize;
            let j = j.clamp(0, ny as i64 - 1) as usize;
            surface[j * nx as usize + i]
        };
        // Relief exaggeration for the shading only, so gentle slopes read.
        let zf = 2.5f32;
        let mut rgb = vec![[0u8; 3]; n];
        for j in 0..ny {
            for i in 0..nx {
                let k = spec.index(i, j);
                let h = site.height.data[k];
                let w = site.water.data[k];
                let wet = layers.water && w != WaterKind::Land as u8;
                let mut c = if wet {
                    let surf = surface[k];
                    let mut c = water_depth_color(surf - h);
                    if w == WaterKind::Tidal as u8 {
                        c = mix(c, [150.0, 140.0, 110.0], 0.5);
                    }
                    c
                } else if layers.land_cover {
                    let lc = land_cover_color(site.land_cover.data[k]);
                    [lc[0] as f32, lc[1] as f32, lc[2] as f32]
                } else if h < 0.0 {
                    // Bed below sea level with the water layer off.
                    mix([120.0, 128.0, 120.0], [70.0, 82.0, 96.0], (-h / 40.0).min(1.0))
                } else {
                    land_color(site.land_cover.data[k], h)
                };
                if layers.trees && !wet && !layers.land_cover {
                    let t = site.tree_cover.data[k] as f32 / 100.0;
                    c = mix(c, TREE_COLOR, (t * 0.8).min(0.8));
                }
                if layers.relief && !wet {
                    let (ii, jj) = (i as i64, j as i64);
                    let dzdx = (h_at(ii + 1, jj) - h_at(ii - 1, jj)) / (2.0 * sp) * zf;
                    let dzdy = (h_at(ii, jj + 1) - h_at(ii, jj - 1)) / (2.0 * sp) * zf;
                    let s = shade(dzdx, dzdy);
                    c = [c[0] * s, c[1] * s, c[2] * s];
                }
                rgb[k] = to_u8(c);
            }
        }
        let mut g = ColorGrid { nx, ny, rgb, surface };
        if layers.rivers {
            g.draw_rivers(site, layers.water);
        }
        g
    }

    fn draw_rivers(&mut self, site: &Site, raise_surface: bool) {
        let spec = site.height.spec;
        let sp = spec.spacing_m as f32;
        for r in &site.rivers {
            let c = to_u8(if r.seasonal { DRY_BED_COLOR } else { RIVER_COLOR });
            let raise_surface = raise_surface && !r.seasonal;
            for seg in r.points.windows(2) {
                let (a, b) = (seg[0], seg[1]);
                let len = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
                let steps = (len / (sp * 0.5)).ceil().max(1.0) as u32;
                for s in 0..=steps {
                    let t = s as f32 / steps as f32;
                    let x = a.x + (b.x - a.x) * t;
                    let y = a.y + (b.y - a.y) * t;
                    let wid = a.width_m + (b.width_m - a.width_m) * t;
                    let surf = a.surface_m + (b.surface_m - a.surface_m) * t;
                    let rad = (wid * 0.5 / sp).max(0.5);
                    let ci = (x as f64 - spec.origin_x) / spec.spacing_m;
                    let cj = (y as f64 - spec.origin_y) / spec.spacing_m;
                    let r_cells = rad.ceil() as i64;
                    for dj in -r_cells..=r_cells {
                        for di in -r_cells..=r_cells {
                            let i = ci.round() as i64 + di;
                            let j = cj.round() as i64 + dj;
                            if i < 0 || j < 0 || i >= self.nx as i64 || j >= self.ny as i64 {
                                continue;
                            }
                            let dx = i as f32 - ci as f32;
                            let dy = j as f32 - cj as f32;
                            if dx * dx + dy * dy <= rad * rad + 0.25 {
                                let k = j as usize * self.nx as usize + i as usize;
                                self.rgb[k] = c;
                                if raise_surface {
                                    self.surface[k] = self.surface[k].min(surf.max(site.height.data[k]));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// The plan view: north up, one pixel per cell.
    pub fn plan_image(&self) -> Image {
        let mut img = Image::new(self.nx, self.ny, [0, 0, 0, 255]);
        for j in 0..self.ny {
            let row = self.ny - 1 - j;
            for i in 0..self.nx {
                let c = self.rgb[j as usize * self.nx as usize + i as usize];
                img.put(i, row, [c[0], c[1], c[2], 255]);
            }
        }
        img
    }
}

/// The water surface over cell `k`, if it is water: sea and tidal at 0 m,
/// lakes at their level, rivers at their bed (a river cell's own surface is
/// in the river records, drawn by [`ColorGrid::draw_rivers`]).
fn water_surface(site: &Site, k: usize) -> Option<f32> {
    match WaterKind::from_u8(site.water.data[k])? {
        WaterKind::Land => None,
        WaterKind::Sea | WaterKind::Tidal => Some(0.0),
        WaterKind::Lake => {
            let id = site.lake_id.data[k];
            Some(site.lakes.iter().find(|l| l.id == id).map_or(0.0, |l| l.level_m))
        }
        WaterKind::River => Some(site.height.data[k]),
    }
}

/// Where the 3D camera looks from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View3d {
    /// Direction the camera faces, degrees clockwise from north.
    pub yaw_deg: f32,
    /// How steeply it looks down, degrees (10..80).
    pub pitch_deg: f32,
    /// 1 = the whole map in view; larger is closer.
    pub zoom: f32,
    /// Vertical exaggeration of the heights.
    pub exaggeration: f32,
    /// Draw the far land beyond the map (when the site has it).
    pub far: bool,
}

impl Default for View3d {
    fn default() -> Self {
        View3d { yaw_deg: 20.0, pitch_deg: 32.0, zoom: 1.25, exaggeration: 1.5, far: true }
    }
}

const SKY_TOP: [f32; 3] = [118.0, 160.0, 214.0];
const SKY_HORIZON: [f32; 3] = [214.0, 226.0, 236.0];

/// Far-land colour: like the map's but paler, so the map edge reads.
fn far_color(h: f32, water: u8) -> [f32; 3] {
    let c = if water != WaterKind::Land as u8 { water_depth_color(-h) } else { land_height_color(h.max(0.0)) };
    mix(c, [200.0, 205.0, 210.0], 0.35)
}

/// An oblique 3D view of the site, `width` x `height` pixels.
pub fn oblique_view(site: &Site, colors: &ColorGrid, view: View3d, width: u32, height: u32) -> Image {
    let (w, h) = (width.max(8), height.max(8));
    let mut img = Image::new(w, h, [0, 0, 0, 255]);
    let spec = site.height.spec;
    let size = site.area.size_m as f32;
    let ex = view.exaggeration;
    let yaw = view.yaw_deg.to_radians();
    let pitch = view.pitch_deg.clamp(5.0, 85.0).to_radians();
    let dir = (yaw.sin(), yaw.cos());
    let perp = (yaw.cos(), -yaw.sin());
    let fov_half = 30f32.to_radians();
    let tanf = fov_half.tan();
    let focal = w as f32 * 0.5 / tanf;
    // Fit the map's diagonal into the view at zoom 1.
    let dist = size * 0.5 * std::f32::consts::SQRT_2 / tanf / view.zoom.max(0.1) * 1.05;
    let h_ref = site.height.sample(0.0, 0.0).max(0.0) * ex;
    let cam = (-dir.0 * dist, -dir.1 * dist);
    let hc = h_ref + dist * pitch.tan();
    let horizon = h as f32 * 0.5 - (hc - h_ref) / dist * focal;
    // Sky.
    for y in 0..h {
        let t = ((y as f32 - (horizon - h as f32 * 0.6)) / (h as f32 * 0.6)).clamp(0.0, 1.0);
        let c = to_u8(mix(SKY_TOP, SKY_HORIZON, t));
        for x in 0..w {
            img.put(x, y, [c[0], c[1], c[2], 255]);
        }
    }
    let far = if view.far { site.far.as_ref() } else { None };
    let reach = match far {
        Some(f) => (f.height.spec.extent().0 as f32 * 0.5).max(size),
        None => size * 0.5,
    };
    let z_max = dist + reach * std::f32::consts::SQRT_2;
    let mut ybuf = vec![h as f32; w as usize];
    let (ox, oy, sp) = (spec.origin_x as f32, spec.origin_y as f32, spec.spacing_m as f32);
    let mut z = 1.0f32;
    while z < z_max {
        let fog = ((z - dist * 0.5).max(0.0) / (z_max - dist * 0.5)).powf(1.3) * 0.55;
        for (col, yb) in ybuf.iter_mut().enumerate() {
            if *yb <= 0.0 {
                continue;
            }
            let u = (col as f32 + 0.5) / w as f32 * 2.0 - 1.0;
            let px = cam.0 + dir.0 * z + perp.0 * u * tanf * z;
            let py = cam.1 + dir.1 * z + perp.1 * u * tanf * z;
            let fi = ((px - ox) / sp).round();
            let fj = ((py - oy) / sp).round();
            let (hh, c) = if fi >= 0.0 && fj >= 0.0 && fi < spec.nx as f32 && fj < spec.ny as f32 {
                let k = fj as usize * spec.nx as usize + fi as usize;
                let c = colors.rgb[k];
                (colors.surface[k], [c[0] as f32, c[1] as f32, c[2] as f32])
            } else if let Some(f) = far {
                let fs = f.height.spec;
                let gi = ((px as f64 - fs.origin_x) / fs.spacing_m).round();
                let gj = ((py as f64 - fs.origin_y) / fs.spacing_m).round();
                if gi < 0.0 || gj < 0.0 || gi >= fs.nx as f64 || gj >= fs.ny as f64 {
                    continue;
                }
                let k = fs.index(gi as u32, gj as u32);
                let fh = f.height.data[k];
                let fw = f.water.data[k];
                let surf = if fw != WaterKind::Land as u8 { fh.max(0.0) } else { fh };
                (surf, far_color(fh, fw))
            } else {
                continue;
            };
            let sy = horizon + (hc - hh * ex) / z * focal;
            if sy < *yb {
                let c = to_u8(mix(c, SKY_HORIZON, fog));
                let top = sy.max(0.0) as u32;
                let bottom = yb.min(h as f32) as u32;
                for y in top..bottom {
                    img.put(col as u32, y, [c[0], c[1], c[2], 255]);
                }
                *yb = sy;
            }
        }
        z += (z * 0.004).max(1.0);
    }
    img
}

/// The standard set of preview pictures for a site, as (suffix, image).
pub fn standard_set(site: &Site) -> Vec<(&'static str, Image)> {
    let full = ColorGrid::new(site, Layers::default());
    let mut out = vec![
        ("plan", full.plan_image()),
        ("relief", ColorGrid::new(site, Layers::RELIEF_ONLY).plan_image()),
        ("water", ColorGrid::new(site, Layers::WATER).plan_image()),
        ("trees", ColorGrid::new(site, Layers::TREES).plan_image()),
        ("cover", ColorGrid::new(site, Layers::COVER).plan_image()),
    ];
    out.push(("3d", oblique_view(site, &full, View3d::default(), 1280, 720)));
    out.push(("3d_south", oblique_view(site, &full, View3d { yaw_deg: 200.0, pitch_deg: 24.0, ..View3d::default() }, 1280, 720)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_the_example_site() {
        let site = wi_site::example_site(1200.0);
        let g = ColorGrid::new(&site, Layers::default());
        let plan = g.plan_image();
        assert_eq!((plan.width, plan.height), (121, 121));
        // The south edge is sea (blue-ish), the north is land.
        let s = plan.get(60, 120);
        assert!(s[2] > s[0], "south should be water: {s:?}");
        let n = plan.get(100, 2);
        assert!(n[1] >= n[2], "north-east should be land: {n:?}");
        let v = oblique_view(&site, &g, View3d::default(), 160, 90);
        // Some ground drawn: the bottom row is not sky.
        let b = v.get(80, 89);
        assert_ne!(b, v.get(80, 0));
    }

    #[test]
    fn renders_are_deterministic() {
        let site = wi_site::example_site(1200.0);
        let a = standard_set(&site);
        let b = standard_set(&site);
        assert_eq!(a, b);
    }
}
