//! `wi`: the world import from the command line (tests and batch runs).
//!
//! ```text
//! wi fetch   --lat 22.3 --lon 114.2 --size 10800 [--plan]     fetch into the cache
//! wi convert --lat 22.3 --lon 114.2 --size 10800 -o x.hfsite  fetch (cached) + convert
//! wi convert --synthetic --size 3600 -o test.hfsite           made-up site, no network
//! wi info    x.hfsite [--full]                                 summary (+ verify)
//! wi preview x.hfsite [--out DIR]                               preview PNGs + summary
//! wi preview --synthetic --size 10800                         same for a made-up site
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
        /// Write a made-up site instead (no network); place defaults to 22.3N 114.2E.
        #[arg(long)]
        synthetic: bool,
        #[arg(short, long)]
        out: PathBuf,
        #[arg(long)]
        cache: Option<PathBuf>,
        #[arg(long, default_value_t = 1.0)]
        vertical_scale: f32,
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
    /// Show a site file's header and check it.
    Info {
        file: PathBuf,
        /// Decode every section and verify the fingerprint.
        #[arg(long)]
        full: bool,
    },
}

fn cache(p: &Option<PathBuf>) -> wi_fetch::cache::Cache {
    p.as_ref().map(wi_fetch::cache::Cache::at).unwrap_or_else(wi_fetch::cache::Cache::from_env)
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Fetch { place, plan, cache: c } => {
            let req = wi_fetch::FetchRequest::new(place.area()?);
            let b = req.map_bounds();
            println!("{}  map {:.0} m  bounds S{:.4} W{:.4} N{:.4} E{:.4}", req.area.label(), req.area.size_m, b.south, b.west, b.north, b.east);
            if plan {
                for r in wi_fetch::plan(&req) {
                    println!("  [{}] {}\n      {}", r.source, r.what, r.url);
                }
                return Ok(());
            }
            wi_fetch::fetch(&req, &cache(&c))?;
        }
        Cmd::Convert { lat, lon, size, far, synthetic, out, cache: c, vertical_scale } => {
            let site = if synthetic {
                let place = Place { lat: lat.unwrap_or(22.3), lon: lon.unwrap_or(114.2), size, far };
                wi_convert::synthetic(&place.area()?)
            } else {
                let (Some(lat), Some(lon)) = (lat, lon) else { anyhow::bail!("--lat and --lon are needed (or --synthetic)") };
                let place = Place { lat, lon, size, far };
                let req = wi_fetch::FetchRequest::new(place.area()?);
                let data = wi_fetch::fetch(&req, &cache(&c))?;
                let opts = wi_convert::ConvertOptions { vertical_scale, ..Default::default() };
                wi_convert::convert(&req.area, &data, &opts)?
            };
            site.write_file(&out)?;
            println!("wrote {} ({} bytes)", out.display(), std::fs::metadata(&out)?.len());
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
