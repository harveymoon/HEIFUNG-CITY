//! `wi`: the world import from the command line (tests and batch runs).
//!
//! ```text
//! wi fetch   --lat 22.3 --lon 114.2 --size 10800 [--plan]     fetch into the cache
//! wi convert --lat 22.3 --lon 114.2 --size 10800 -o x.hfsite  fetch (cached) + convert
//! wi convert --like old.hfsite -o new.hfsite                 the same area as a site file (exact centre, size, far land)
//! wi convert --synthetic --size 3600 -o test.hfsite           made-up site, no network
//! wi convert --fixture --size 3600 -o f.hfsite --preview f.png  full conversion of fake fetched data
//! wi info    x.hfsite [--full]                                 summary (+ verify)
//! wi preview x.hfsite [--out DIR]                               preview PNGs + summary
//! wi preview --synthetic --size 10800                         same for a made-up site
//! wi testset testset.txt [--size 10800] [--only NAME]           fetch + convert + preview a list of places
//! wi rivers  a.hfsite b.hfsite [--table t.md]                   river quality of site files (see wi_convert::quality)
//! wi coast   before.hfsite after.hfsite [--pair p.png]         what changed along the shore (see wi_convert::coast)
//! wi cache missing [--clear] [--source ID]                      list / forget "this tile does not exist" markers
//! ```

use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;
use wi_site::{Area, Site};

#[derive(Parser)]
#[command(name = "wi", version, about = "HEIFUNG://CITY world import: real places to site files")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Args, Clone)]
struct Place {
    /// Centre latitude, degrees (north positive).
    #[arg(long, allow_negative_numbers = true)]
    lat: f64,
    /// Centre longitude, degrees (east positive).
    #[arg(long, allow_negative_numbers = true)]
    lon: f64,
    /// Side of the square map, metres (3600, 10800 or 15600).
    #[arg(long, default_value_t = 10800.0)]
    size: f64,
    /// Far land radius, metres.
    #[arg(long, default_value_t = wi_site::DEFAULT_FAR_RADIUS_M)]
    far: f64,
}

impl Place {
    fn area(&self) -> Result<Area> {
        anyhow::ensure!((-85.0..=85.0).contains(&self.lat), "latitude must be within +-85");
        anyhow::ensure!((-180.0..=180.0).contains(&self.lon), "longitude must be within +-180");
        anyhow::ensure!(self.size >= 100.0 && (self.size / wi_site::MAIN_SPACING_M).fract() == 0.0, "size must be a multiple of 10 m");
        let mut a = Area::new(self.lat, self.lon, self.size);
        a.far_radius_m = self.far;
        Ok(a)
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// Download the data for an area into the cache.
    Fetch {
        #[command(flatten)]
        place: Place,
        /// Only list what would be requested.
        #[arg(long)]
        plan: bool,
        /// Cache folder (default: WI_CACHE or Q:/BUILD_CACHE/Heifung_District/worlddata).
        #[arg(long)]
        cache: Option<PathBuf>,
        /// Skip the far land (GLO-90 ring; GEBCO then covers only the map).
        #[arg(long)]
        no_far: bool,
        /// Also save what was fetched as a fixture file (offline tests).
        #[arg(long)]
        save: Option<PathBuf>,
    },
    /// Fetch (through the cache) and convert an area into a site file.
    Convert {
        /// Centre latitude, degrees (needed unless --synthetic).
        #[arg(long, allow_negative_numbers = true)]
        lat: Option<f64>,
        /// Centre longitude, degrees (needed unless --synthetic).
        #[arg(long, allow_negative_numbers = true)]
        lon: Option<f64>,
        /// Side of the square map, metres.
        #[arg(long, default_value_t = 10800.0)]
        size: f64,
        /// Far land radius, metres.
        #[arg(long, default_value_t = wi_site::DEFAULT_FAR_RADIUS_M)]
        far: f64,
        /// Take the area from this site file instead of --lat/--lon/--size/--far:
        /// its exact centre, map size and far-land radius (to make a place
        /// again with today's tool; the file is only read).
        #[arg(long, conflicts_with_all = ["lat", "lon", "synthetic", "fixture"])]
        like: Option<PathBuf>,
        /// Write a made-up site instead (no network); place defaults to 22.3N 114.2E.
        #[arg(long)]
        synthetic: bool,
        /// Run the full conversion on the built-in synthetic fixture (fake
        /// fetched rasters with known faults, no network) at 22.3N 114.2E.
        #[arg(long, conflicts_with = "synthetic")]
        fixture: bool,
        /// With --fixture: also deliver the DEM water body mask.
        #[arg(long, requires = "fixture")]
        wbm: bool,
        #[arg(short, long)]
        out: PathBuf,
        #[arg(long)]
        cache: Option<PathBuf>,
        #[arg(long, default_value_t = 1.0)]
        vertical_scale: f32,
        /// 0..1: how much to smooth the ground for building.
        #[arg(long, default_value_t = 0.5)]
        smoothing: f32,
        /// Seeded detail below 30 m (0 = none, 1 = default).
        #[arg(long, default_value_t = 1.0)]
        detail: f32,
        /// Put the lowest lake or river at 0 m on inland maps (the phase 1
        /// game keeps all water at 0 m).
        #[arg(long)]
        lowest_water_datum: bool,
        /// Man-made shore works: keep | harbour (remove them, default) | reclaimed (also large reclaimed land).
        #[arg(long, default_value = "harbour")]
        coast: String,
        /// Do not ask OpenStreetMap for waterways and do not use them as a guide for the rivers.
        #[arg(long)]
        no_osm: bool,
        /// Also write a PNG preview (map | relief); with --fixture also
        /// <name>_raw.png of the uncleaned surface model.
        #[arg(long)]
        preview: Option<PathBuf>,
    },
    /// Render the preview pictures (plan, relief, water, trees, cover, 3D)
    /// and print the land mix and climate summary.
    Preview {
        /// The site file (or --synthetic).
        file: Option<PathBuf>,
        /// Use a made-up site instead (no network).
        #[arg(long)]
        synthetic: bool,
        /// Map size for --synthetic, metres.
        #[arg(long, default_value_t = 10800.0)]
        size: f64,
        /// Output folder (default: Q:/BUILD_CACHE/Heifung_District/shots/wi).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run a list of places end to end (fetch, convert, preview) and
    /// write a Markdown table of the results.
    Testset {
        /// The list: one place per line, `name | kind | lat | lon`; `#` comments.
        list: PathBuf,
        /// Side of the square map, metres.
        #[arg(long, default_value_t = 10800.0)]
        size: f64,
        /// Only run the places whose name contains this.
        #[arg(long)]
        only: Option<String>,
        /// Site files go here (default: Q:/BUILD_CACHE/Heifung_District/runs/wi/testset).
        #[arg(long)]
        runs: Option<PathBuf>,
        /// Pictures go here (default: Q:/BUILD_CACHE/Heifung_District/shots/wi/testset).
        #[arg(long)]
        shots: Option<PathBuf>,
        /// The Markdown table (default: <runs>/testset_table.md).
        #[arg(long)]
        table: Option<PathBuf>,
        #[arg(long)]
        cache: Option<PathBuf>,
        /// Man-made shore works: keep | harbour | reclaimed.
        #[arg(long, default_value = "harbour")]
        coast: String,
        /// Do not ask OpenStreetMap for waterways and do not use them.
        #[arg(long)]
        no_osm: bool,
    },
    /// Compare the shore of two site files of the same area.
    Coast {
        before: PathBuf,
        after: PathBuf,
        /// Write before | after | change side by side.
        #[arg(long)]
        pair: Option<PathBuf>,
        /// Cut the picture to a window: "x,y,width" in metres from the centre.
        #[arg(long, allow_hyphen_values = true)]
        window: Option<String>,
    },
    /// Measure the rivers of site files against the fetched heights and
    /// the water seen from space (fetches the area through the cache).
    Rivers {
        /// Site files.
        files: Vec<PathBuf>,
        /// Also write the rows as a Markdown table here.
        #[arg(long)]
        table: Option<PathBuf>,
        #[arg(long)]
        cache: Option<PathBuf>,
    },
    /// Look after the download cache.
    Cache {
        #[command(subcommand)]
        what: CacheCmd,
        #[arg(long, global = true)]
        cache: Option<PathBuf>,
    },
    /// Show a site file's header and check it.
    Info {
        file: PathBuf,
        /// Decode every section and verify the fingerprint.
        #[arg(long)]
        full: bool,
    },
}

#[derive(Subcommand)]
enum CacheCmd {
    /// The markers that say "the server does not have this tile" (an
    /// all-sea tile). A fetch never asks for a marked tile again, so a
    /// wrong marker turns land into sea: clear them if a place looks wrong.
    Missing {
        /// Forget them: the next fetch asks the server again.
        #[arg(long)]
        clear: bool,
        /// Only this source (a credit id, e.g. copernicus-glo30).
        #[arg(long)]
        source: Option<String>,
    },
}

fn coast_mode(s: &str) -> Result<wi_convert::coast::CoastMode> {
    use wi_convert::coast::CoastMode;
    Ok(match s {
        "keep" => CoastMode::Keep,
        "harbour" | "harbor" => CoastMode::RemoveHarbourWorks,
        "reclaimed" => CoastMode::RemoveReclaimed,
        _ => anyhow::bail!("--coast takes keep, harbour or reclaimed"),
    })
}

/// The header of `wi coast` rows.
const COAST_HEADER: &str =
    "| site | land to water | water to land | share of the map changed | longest straight shore beside built-up land: before | after | shore works (site notes) |\n|---|---|---|---|---|---|---|\n";

fn coast_compare(before: &std::path::Path, after: &std::path::Path, pair: Option<&std::path::Path>, window: Option<&str>) -> Result<String> {
    let (a, b) = (Site::read_file(before)?, Site::read_file(after)?);
    anyhow::ensure!(a.height.spec == b.height.spec, "the two sites are not the same area");
    let (to_water, to_land) = wi_convert::coast::changed_area(&a, &b);
    // Only shore beside built-up land counts: a straight natural beach is not a quay.
    let (sa, sb) = (wi_convert::coast::longest_straight_run_built(&a), wi_convert::coast::longest_straight_run_built(&b));
    let note = b.notes.iter().find(|n| n.starts_with("coast: ")).map(|n| n["coast: ".len()..].to_string()).unwrap_or_else(|| "-".into());
    let name = after.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let map_m2 = a.area.size_m * a.area.size_m;
    if let Some(p) = pair {
        use wi_app::preview::{ColorGrid, Image, Layers};
        let spec = a.height.spec;
        let (ia, ib) = (ColorGrid::new(&a, Layers::default()).plan_image(), ColorGrid::new(&b, Layers::default()).plan_image());
        // The window, in picture pixels (north up).
        let (x0, y0, w) = match window {
            Some(t) => {
                let v: Vec<f64> = t.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                anyhow::ensure!(v.len() == 3, "--window takes x,y,width in metres");
                let w = (v[2] / spec.spacing_m).round().max(8.0) as i64;
                let cx = ((v[0] - spec.origin_x) / spec.spacing_m).round() as i64;
                let cy = spec.ny as i64 - 1 - ((v[1] - spec.origin_y) / spec.spacing_m).round() as i64;
                ((cx - w / 2).clamp(0, spec.nx as i64 - w.min(spec.nx as i64)), (cy - w / 2).clamp(0, spec.ny as i64 - w.min(spec.ny as i64)), w.min(spec.nx as i64))
            }
            None => (0, 0, spec.nx as i64),
        };
        // Small windows are enlarged so a pier is more than a pixel.
        let zoom = (900 / w).clamp(1, 6) as u32;
        let (pw, gap) = (w as u32 * zoom, 8u32);
        let mut out = Image::new(pw * 3 + gap * 2, pw, [20, 20, 20, 255]);
        let land = wi_site::WaterKind::Land as u8;
        for py in 0..pw {
            for px in 0..pw {
                let (sx, sy) = ((x0 + (px / zoom) as i64) as u32, (y0 + (py / zoom) as i64) as u32);
                let (ca, cb) = (ia.get(sx, sy), ib.get(sx, sy));
                out.put(px, py, ca);
                out.put(pw + gap + px, py, cb);
                // Change: the result, greyed, with removed land in red and
                // filled water in green.
                let k = (spec.ny - 1 - sy) as usize * spec.nx as usize + sx as usize;
                let (wa, wb) = (a.water.data[k] != land, b.water.data[k] != land);
                let grey = ((cb[0] as u32 + cb[1] as u32 + cb[2] as u32) / 3) as u8;
                let c = match (wa, wb) {
                    (false, true) => [235, 60, 50, 255],
                    (true, false) => [60, 210, 90, 255],
                    _ => [grey / 2 + 40, grey / 2 + 40, grey / 2 + 40, 255],
                };
                out.put(2 * (pw + gap) + px, py, c);
            }
        }
        out.save_png(p)?;
        println!("wrote {} (before | after | change: red = land removed, green = water filled)", p.display());
    }
    Ok(format!(
        "| {name} | {:.1} ha | {:.1} ha | {:.2}% | {:.0} m | {:.0} m | {} |",
        to_water / 1e4,
        to_land / 1e4,
        (to_water + to_land) * 100.0 / map_m2,
        sa,
        sb,
        note.replace('|', "/")
    ))
}

/// Do two paths name the same file (when both exist)?
fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn cache(p: &Option<PathBuf>) -> wi_fetch::cache::Cache {
    p.as_ref().map(wi_fetch::cache::Cache::at).unwrap_or_else(wi_fetch::cache::Cache::from_env)
}

fn raster_line(name: &str, r: &wi_fetch::GeoRaster) {
    if r.is_empty() {
        println!("  {name:<16} (none)");
        return;
    }
    let (lo, hi) = r.range().unwrap_or((f32::NAN, f32::NAN));
    println!("  {name:<16} {:>5} x {:<5} @ {:.2}\" x {:.2}\"  range {lo:.1} .. {hi:.1}", r.width, r.height, r.dlon * 3600.0, r.dlat * 3600.0);
}

fn print_fetched(d: &wi_fetch::FetchedArea, rep: &wi_fetch::FetchReport) {
    raster_line("dem (GLO-30)", &d.dem);
    raster_line("water mask", &d.dem_water_mask);
    raster_line("height error", &d.dem_error);
    raster_line("edit mask", &d.dem_edit);
    raster_line("fill mask", &d.dem_fill);
    raster_line("far dem (GLO-90)", &d.far_dem);
    raster_line("far water mask", &d.far_water_mask);
    raster_line("land cover", &d.land_cover);
    raster_line("gebco", &d.bathymetry);
    let pts: usize = d.rivers.iter().map(|r| r.points.len()).sum();
    println!("  rivers           {} reaches, {} points, max order {}", d.rivers.len(), pts, d.rivers.iter().map(|r| r.order).max().unwrap_or(0));
    let c = &d.climate;
    let mean = |a: &[f32; 12]| a.iter().sum::<f32>() / 12.0;
    println!(
        "  climate          Koppen {} ({}), tmax {:.1} tmin {:.1} C, rain {:.0} mm/yr, wind {:.1} m/s, srad {:.0} W/m2 at {:.3},{:.3} ({:.0} m)",
        c.koppen_class,
        wi_site::koppen_code(c.koppen_class).unwrap_or("?"),
        mean(&c.tmax_c),
        mean(&c.tmin_c),
        c.ppt_mm.iter().sum::<f32>(),
        mean(&c.ws_ms),
        mean(&c.srad_wm2),
        c.sample_lat,
        c.sample_lon,
        c.elevation_m
    );
    println!("  credits          {}", d.credits.iter().map(|c| format!("{} {}", c.id, c.version)).collect::<Vec<_>>().join("; "));
    for w in &d.warnings {
        println!("  warning: {w}");
    }
    println!("cost: {:.1} s, {:.2} MB downloaded in {} requests, {} cache hits", rep.seconds, rep.net.bytes as f64 / 1e6, rep.net.requests, rep.net.cache_hits);
    for (name, s, b) in &rep.steps {
        println!("  {name:<18} {s:>6.1} s {:>9.2} MB", *b as f64 / 1e6);
    }
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Fetch { place, plan, cache: c, no_far, save } => {
            let mut req = wi_fetch::FetchRequest::new(place.area()?);
            req.far = !no_far;
            let b = req.map_bounds();
            println!("{}  map {:.0} m  bounds S{:.4} W{:.4} N{:.4} E{:.4}", req.area.label(), req.area.size_m, b.south, b.west, b.north, b.east);
            if plan {
                for r in wi_fetch::plan(&req) {
                    println!("  [{}] {}\n      {}", r.source, r.what, r.url);
                }
                return Ok(());
            }
            let (data, rep) = wi_fetch::fetch_with(&req, &cache(&c), &mut |p| eprintln!("[{}/{}] {}", p.done, p.total, p.message))?;
            print_fetched(&data, &rep);
            if let Some(p) = save {
                data.save(&p)?;
                println!("saved {} ({} bytes)", p.display(), std::fs::metadata(&p)?.len());
            }
        }
        Cmd::Convert { lat, lon, size, far, like, synthetic, fixture, wbm, out, cache: c, vertical_scale, smoothing, detail, lowest_water_datum, coast, no_osm, preview } => {
            let opts = wi_convert::ConvertOptions {
                vertical_scale,
                smoothing,
                detail,
                datum: if lowest_water_datum { wi_convert::Datum::LowestWater } else { wi_convert::Datum::SeaLevel },
                coast: coast_mode(&coast)?,
                osm_guide: !no_osm,
            };
            let t0 = std::time::Instant::now();
            let site = if synthetic {
                let place = Place { lat: lat.unwrap_or(22.3), lon: lon.unwrap_or(114.2), size, far };
                wi_convert::synthetic(&place.area()?)
            } else if fixture {
                let f = wi_convert::fixture::build(size, wbm);
                println!("fixture built in {:.2} s", t0.elapsed().as_secs_f64());
                if let Some(p) = &preview {
                    let raw = p.with_file_name(format!("{}_raw.png", p.file_stem().unwrap_or_default().to_string_lossy()));
                    wi_convert::preview::write_png(&wi_convert::preview::raw_site(&f.area, &f.data)?, &raw)?;
                    println!("wrote {}", raw.display());
                }
                let t1 = std::time::Instant::now();
                let s = wi_convert::convert(&f.area, &f.data, &opts)?;
                println!("converted in {:.2} s", t1.elapsed().as_secs_f64());
                s
            } else {
                let area = match &like {
                    Some(f) => {
                        anyhow::ensure!(!same_file(f, &out), "--like and --out are the same file: the site to copy the area from is never replaced");
                        let a = wi_site::read_header(f)?.area;
                        println!("area of {}: centre {}, {}  map {} m  far {} m", f.display(), a.center_lat_deg, a.center_lon_deg, a.size_m, a.far_radius_m);
                        a
                    }
                    None => {
                        let (Some(lat), Some(lon)) = (lat, lon) else { anyhow::bail!("--lat and --lon are needed (or --like / --synthetic / --fixture)") };
                        Place { lat, lon, size, far }.area()?
                    }
                };
                let mut req = wi_fetch::FetchRequest::new(area);
                req.osm = !no_osm;
                let data = wi_fetch::fetch(&req, &cache(&c))?;
                println!("fetched in {:.2} s", t0.elapsed().as_secs_f64());
                let t1 = std::time::Instant::now();
                let s = wi_convert::convert(&req.area, &data, &opts)?;
                println!("converted in {:.2} s", t1.elapsed().as_secs_f64());
                s
            };
            site.write_file(&out)?;
            println!("wrote {} ({} bytes)", out.display(), std::fs::metadata(&out)?.len());
            println!("datum offset {:+.2} m; {} lakes, {} river reaches", site.height_info.datum_offset_m, site.lakes.len(), site.rivers.len());
            for c in &site.height_info.cleanup {
                println!("  {c}");
            }
            for n in &site.notes {
                println!("note: {n}");
            }
            if let Some(p) = &preview {
                wi_convert::preview::write_png(&site, p)?;
                println!("wrote {}", p.display());
            }
        }
        Cmd::Preview { file, synthetic, size, out } => {
            let site = match (file, synthetic) {
                (_, true) => wi_convert::synthetic(&Place { lat: 22.3, lon: 114.2, size, far: wi_site::DEFAULT_FAR_RADIUS_M }.area()?),
                (Some(f), false) => Site::read_file(&f)?,
                (None, false) => anyhow::bail!("give a site file or --synthetic"),
            };
            for l in wi_app::stats::summary_lines(&site) {
                println!("{l}");
            }
            let dir = out.unwrap_or_else(|| PathBuf::from(wi_app::SHOTS_DIR));
            let stem = wi_app::file_stem(&site);
            let t = std::time::Instant::now();
            for (suffix, img) in wi_app::preview::standard_set(&site) {
                let p = dir.join(format!("{stem}_{suffix}.png"));
                img.save_png(&p)?;
                println!("wrote {} ({}x{})", p.display(), img.width, img.height);
            }
            println!("rendered in {:.2} s", t.elapsed().as_secs_f32());
        }
        Cmd::Coast { before, after, pair, window } => {
            let row = coast_compare(&before, &after, pair.as_deref(), window.as_deref())?;
            print!("{COAST_HEADER}");
            println!("{row}");
        }
        Cmd::Testset { list, size, only, runs, shots, table, cache: c, coast, no_osm } => {
            let opts = wi_convert::ConvertOptions { coast: coast_mode(&coast)?, osm_guide: !no_osm, ..Default::default() };
            let runs = runs.unwrap_or_else(|| PathBuf::from(wi_app::RUNS_DIR).join("testset"));
            let shots = shots.unwrap_or_else(|| PathBuf::from(wi_app::SHOTS_DIR).join("testset"));
            let table = table.unwrap_or_else(|| runs.join("testset_table.md"));
            std::fs::create_dir_all(&runs)?;
            std::fs::create_dir_all(&shots)?;
            let text = std::fs::read_to_string(&list)?;
            let mut rows = Vec::new();
            for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
                let f: Vec<&str> = line.split('|').map(str::trim).collect();
                anyhow::ensure!(f.len() == 4, "bad line (want name | kind | lat | lon): {line}");
                if only.as_deref().is_some_and(|o| !f[0].contains(o)) {
                    continue;
                }
                let place = Place { lat: f[2].parse()?, lon: f[3].parse()?, size, far: wi_site::DEFAULT_FAR_RADIUS_M };
                println!("=== {} ({}) {} {}", f[0], f[1], place.lat, place.lon);
                let row = match testset_one(f[0], f[1], &place, &cache(&c), &runs, &shots, &opts) {
                    Ok(r) => r,
                    Err(e) => {
                        println!("FAILED: {e:#}");
                        format!("| {} | {} | {:.3}, {:.3} | FAILED: {} |||||||", f[0], f[1], place.lat, place.lon, format!("{e:#}").replace('|', "/"))
                    }
                };
                println!("{row}");
                rows.push(row);
            }
            let mut md = String::from(TESTSET_HEADER);
            for r in &rows {
                md.push_str(r);
                md.push('\n');
            }
            std::fs::write(&table, md)?;
            println!("wrote {}", table.display());
        }
        Cmd::Rivers { files, table, cache: c } => {
            anyhow::ensure!(!files.is_empty(), "give at least one site file");
            let mut md = String::from(wi_convert::quality::RiverQuality::TABLE_HEADER);
            for f in &files {
                let site = Site::read_file(f)?;
                // The measure uses heights and seen water only.
                let mut req = wi_fetch::FetchRequest::new(site.area.clone());
                req.osm = false;
                let data = wi_fetch::fetch(&req, &cache(&c))?;
                let q = wi_convert::quality::river_quality(&site, &data);
                let name = f.file_stem().unwrap_or_default().to_string_lossy();
                let row = q.row(&name);
                println!("{row}");
                md.push_str(&row);
                md.push('\n');
            }
            if let Some(t) = table {
                std::fs::write(&t, md)?;
                println!("wrote {}", t.display());
            }
        }
        Cmd::Cache { what: CacheCmd::Missing { clear, source }, cache: c } => {
            let c = cache(&c);
            let markers = c.missing_markers(source.as_deref());
            for m in &markers {
                println!("{}", m.strip_prefix(&c.root).unwrap_or(m).parent().unwrap_or(m).display());
            }
            if clear {
                println!("cleared {} markers", c.clear_missing(source.as_deref())?);
            } else {
                println!("{} tiles marked missing (wi cache missing --clear forgets them)", markers.len());
            }
        }
        Cmd::Info { file, full } => {
            let h = wi_site::read_header(&file)?;
            println!("{}  format {}.{}  by {}", h.name, h.format_major, h.format_minor, h.generator);
            println!("centre {:.5}, {:.5}  map {:.0} m  far {:.0} m  {:?}", h.area.center_lat_deg, h.area.center_lon_deg, h.area.size_m, h.area.far_radius_m, h.area.projection);
            println!(
                "height: {} ({} m source, {} + {:.2} m, x{})",
                h.height.source, h.height.source_resolution_m, h.height.vertical_datum, h.height.datum_offset_m, h.height.vertical_scale
            );
            println!("climate: {} (class {}), {}", h.climate.koppen_code, h.climate.koppen_class, h.climate.period);
            println!("lakes: {}", h.lakes.len());
            for s in &h.sections {
                let g = s.grid.map(|g| format!("{}x{} @ {} m", g.nx, g.ny, g.spacing_m)).unwrap_or_else(|| "records".into());
                println!("  {:<11} {:<8} {:<20} {:>10} -> {:>10} bytes", s.name, format!("{:?}", s.dtype), g, s.raw_len, s.stored_len);
            }
            println!("credits: {}", h.credits.iter().map(|c| c.id.as_str()).collect::<Vec<_>>().join(", "));
            println!("fingerprint {}", h.fingerprint);
            for n in &h.notes {
                println!("note: {n}");
            }
            if full {
                let site = Site::read_file(&file)?;
                let r = wi_convert::checks::check(&site);
                println!("verified: all sections decode, fingerprint matches; {} rivers", site.rivers.len());
                println!("dry land {:.0}%, dry centre {}, playable {}", r.dry_share * 100.0, r.dry_centre, r.playable());
                for w in r.warnings {
                    println!("warning: {w}");
                }
            }
        }
    }
    Ok(())
}

const TESTSET_HEADER: &str = "| Place | Kind | Centre | Köppen | Download | Fetch | Convert | Land / sea / lake / river | Trees | Land heights | Checks and warnings |\n|---|---|---|---|---|---|---|---|---|---|---|\n";

/// One test-set place: fetch with a cost report, convert, write the site
/// file and the preview pictures; returns the Markdown table row.
fn testset_one(
    name: &str,
    kind: &str,
    place: &Place,
    cache: &wi_fetch::cache::Cache,
    runs: &std::path::Path,
    shots: &std::path::Path,
    opts: &wi_convert::ConvertOptions,
) -> Result<String> {
    let mut req = wi_fetch::FetchRequest::new(place.area()?);
    req.osm = opts.osm_guide;
    let (data, rep) = wi_fetch::fetch_with(&req, cache, &mut |p| eprintln!("  [{}/{}] {}", p.done, p.total, p.message))?;
    print_fetched(&data, &rep);
    let t1 = std::time::Instant::now();
    let site = wi_convert::convert(&req.area, &data, opts)?;
    let conv_s = t1.elapsed().as_secs_f64();
    let out = runs.join(format!("{name}.hfsite"));
    site.write_file(&out)?;
    println!("wrote {} ({} bytes), converted in {conv_s:.1} s", out.display(), std::fs::metadata(&out)?.len());
    for c in &site.height_info.cleanup {
        println!("  {c}");
    }
    for (suffix, img) in wi_app::preview::standard_set(&site) {
        let p = shots.join(format!("{name}_{suffix}.png"));
        img.save_png(&p)?;
    }
    println!("pictures {}/{name}_*.png", shots.display());
    let mix = wi_app::stats::land_mix(&site);
    let r = wi_convert::checks::check(&site);
    let pct = |v: f32| format!("{:.0}", v * 100.0);
    let mut checks = vec![format!("dry {}%, centre {}", pct(r.dry_share), if r.dry_centre { "dry" } else { "WET" })];
    checks.extend(r.warnings.iter().cloned());
    checks.extend(data.warnings.iter().map(|w| format!("fetch: {w}")));
    let checks = checks.join("; ").replace('|', "/");
    Ok(format!(
        "| {name} | {kind} | {:.3}, {:.3} | {} | {:.1} MB | {:.1} s | {conv_s:.1} s | {} / {} / {} / {} % | {:.0}% | {:.0} .. {:.0} m | {checks} |",
        place.lat,
        place.lon,
        site.climate.koppen_code,
        rep.net.bytes as f64 / 1e6,
        rep.seconds,
        pct(mix.water_kinds[0]),
        pct(mix.water_kinds[1]),
        pct(mix.water_kinds[2]),
        pct(mix.water_kinds[3]),
        mix.tree_mean_pct,
        mix.land_min_m,
        mix.land_max_m,
    ))
}
