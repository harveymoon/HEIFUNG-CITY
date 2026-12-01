//! The world-select and preview app (egui/eframe, deliberately not Bevy).
//!
//! - left: the place (lat/lon, map size, far radius), the pipeline buttons
//!   (Fetch, Convert, Synthetic, Open, Save pictures) with progress and
//!   errors, and the converter's sliders;
//! - centre: tabs **Map** (OSM slippy map; click or drag the square to pick
//!   the area), **Plan** (shaded relief, water, rivers, tree cover, land
//!   cover; hover for values) and **3D** (an oblique CPU render: drag to
//!   turn, wheel to zoom);
//! - right: the climate summary with a monthly chart, the land mix and the
//!   playability checks;
//! - bottom: the credit lines of every source, always visible.
//!
//! Fetch, convert and picture saving run on a worker thread; the window
//! stays live. A GUI app: the window title names it (no console title).
//!
//! Command line (for checks without clicking):
//! `wi_app [--synthetic | --convert] [--open x.hfsite] [--lat L --lon L] [--size M]
//! [--zoom Z] [--tab map|plan|3d] [--shot out.png]`. `--convert` starts a
//! fetch + convert of the place at once. With `--shot` the app saves a
//! picture of its own window once the content is ready, then quits.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod map;
mod tiles;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Instant;
use wi_app::preview::{oblique_view, ColorGrid, Image, Layers, View3d};
use wi_app::stats::{self, ClimateSummary, LandMix, MONTHS, WATER_KIND_NAMES};
use wi_site::{land_cover, Area, Site, WaterKind, MAP_SIZES_M};

const TITLE: &str = "HEIFUNG world import";

/// Coordinates to try. The labels are for this list only: sites are named by
/// their coordinates, never by a place name.
const PLACES: [(&str, f64, f64); 8] = [
    ("Harbour 22.3N 114.2E", 22.29, 114.17),
    ("Harbour 41.3S 174.8E", -41.29, 174.78),
    ("Fjord 60.4N 5.3E", 60.39, 5.32),
    ("Bay 37.8N 122.4W", 37.80, -122.42),
    ("Alpine valley 46.0N 7.7E", 46.02, 7.75),
    ("River delta 30.0N 31.2E", 30.04, 31.24),
    ("Lakes 61.5N 23.8E", 61.50, 23.76),
    ("Coast 33.9S 151.2E", -33.86, 151.21),
];

#[derive(Default)]
struct Args {
    synthetic: bool,
    convert: bool,
    open: Option<PathBuf>,
    lat: Option<f64>,
    lon: Option<f64>,
    size: Option<f64>,
    zoom: Option<f64>,
    tab: Option<Tab>,
    shot: Option<PathBuf>,
}

fn parse_args() -> Args {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().unwrap_or_default();
        match k.as_str() {
            "--synthetic" => a.synthetic = true,
            "--convert" => a.convert = true,
            "--open" => a.open = Some(v().into()),
            "--lat" => a.lat = v().parse().ok(),
            "--lon" => a.lon = v().parse().ok(),
            "--size" => a.size = v().parse().ok(),
            "--zoom" => a.zoom = v().parse().ok(),
            "--tab" => {
                a.tab = Some(match v().as_str() {
                    "plan" => Tab::Plan,
                    "3d" => Tab::View3d,
                    _ => Tab::Map,
                })
            }
            "--shot" => a.shot = Some(v().into()),
            _ => eprintln!("wi_app: unknown argument {k}"),
        }
    }
    a
}

fn main() -> eframe::Result<()> {
    let args = parse_args();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(TITLE).with_inner_size([1600.0, 900.0]).with_min_inner_size([1100.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(TITLE, opts, Box::new(move |cc| Ok(Box::new(App::new(&cc.egui_ctx, args)))))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Map,
    Plan,
    View3d,
}

enum JobMsg {
    Stage(String),
    Fetched(Arc<wi_fetch::FetchedArea>, Area),
    Site(Box<Site>, String),
    Info(String),
    /// Shown in red, but the job goes on.
    Warn(String),
    Error(String),
}

struct Job {
    what: &'static str,
    stage: String,
    started: Instant,
    rx: Receiver<JobMsg>,
}

/// A loaded site and everything the preview derives from it.
struct Loaded {
    site: Arc<Site>,
    source: String,
    layers: Layers,
    colors: ColorGrid,
    plan_tex: egui::TextureHandle,
    mix: LandMix,
    climate: ClimateSummary,
    check: wi_convert::checks::Report,
    view_tex: Option<(View3d, [u32; 2], egui::TextureHandle)>,
}

impl Loaded {
    fn new(ctx: &egui::Context, site: Site, source: String, layers: Layers) -> Self {
        let colors = ColorGrid::new(&site, layers);
        let plan_tex = ctx.load_texture("plan", to_color_image(&colors.plan_image()), egui::TextureOptions::LINEAR);
        Loaded {
            mix: stats::land_mix(&site),
            climate: stats::climate_summary(&site),
            check: wi_convert::checks::check(&site),
            site: Arc::new(site),
            source,
            layers,
            colors,
            plan_tex,
            view_tex: None,
        }
    }

    fn set_layers(&mut self, ctx: &egui::Context, layers: Layers) {
        if layers != self.layers {
            self.colors = ColorGrid::new(&self.site, layers);
            self.plan_tex = ctx.load_texture("plan", to_color_image(&self.colors.plan_image()), egui::TextureOptions::LINEAR);
            self.layers = layers;
            self.view_tex = None;
        }
    }
}

/// Fetch an area through the cache, sending each step as the job's stage,
/// then the cost and any warnings as log lines. `None` after an error
/// (already sent).
fn fetch_reporting(area: &Area, send: &dyn Fn(JobMsg)) -> Option<Arc<wi_fetch::FetchedArea>> {
    let req = wi_fetch::FetchRequest::new(area.clone());
    let r = wi_fetch::fetch_with(&req, &wi_fetch::cache::Cache::from_env(), &mut |p| send(JobMsg::Stage(format!("fetch {}/{}: {}", p.done + 1, p.total, p.message))));
    match r {
        Ok((data, rep)) => {
            send(JobMsg::Info(format!(
                "Fetch cost: {:.1} MB downloaded in {} requests ({} from the cache), {:.1} s",
                rep.net.bytes as f64 / 1e6,
                rep.net.requests,
                rep.net.cache_hits,
                rep.seconds
            )));
            for w in &data.warnings {
                send(JobMsg::Warn(format!("fetch warning: {w}")));
            }
            Some(Arc::new(data))
        }
        Err(e) => {
            send(JobMsg::Error(format!("fetch: {e:#}")));
            None
        }
    }
}

fn to_color_image(img: &Image) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &img.rgba)
}

#[derive(Clone, Copy, PartialEq)]
enum LogKind {
    Info,
    Error,
}

/// `--shot`: picture of the window once ready, then quit.
struct Shot {
    path: PathBuf,
    frames: u32,
    requested: bool,
    started: Instant,
    expect_site: bool,
}

struct App {
    lat: f64,
    lon: f64,
    size_m: f64,
    far_km: f64,
    map: map::MapView,
    tiles: tiles::Tiles,
    tab: Tab,
    layers: Layers,
    view: View3d,
    convert_opts: wi_convert::ConvertOptions,
    job: Option<Job>,
    fetched: Option<(Arc<wi_fetch::FetchedArea>, Area)>,
    loaded: Option<Loaded>,
    pending_site: Option<(Site, String)>,
    open_path: String,
    log: Vec<(LogKind, String)>,
    shot: Option<Shot>,
}

impl App {
    fn new(ctx: &egui::Context, args: Args) -> Self {
        ctx.set_visuals(egui::Visuals::dark());
        let (lat, lon) = (args.lat.unwrap_or(22.29), args.lon.unwrap_or(114.17));
        let size_m = args.size.unwrap_or(10_800.0);
        let zoom = args.zoom.unwrap_or_else(|| map::MapView::zoom_for(size_m, 420.0, lat));
        let expect_site = args.synthetic || args.open.is_some();
        let convert = args.convert;
        let mut app = App {
            lat,
            lon,
            size_m,
            far_km: wi_site::DEFAULT_FAR_RADIUS_M / 1000.0,
            map: map::MapView::new(lat, lon, zoom),
            tiles: tiles::Tiles::new(ctx, wi_fetch::cache::Cache::from_env()),
            tab: args.tab.unwrap_or(Tab::Map),
            layers: Layers::default(),
            view: View3d::default(),
            convert_opts: wi_convert::ConvertOptions::default(),
            job: None,
            fetched: None,
            loaded: None,
            pending_site: None,
            open_path: format!("{}/", wi_app::RUNS_DIR),
            log: vec![(LogKind::Info, "Pick a place: click the map or drag the red square.".into())],
            shot: args.shot.map(|path| Shot { path, frames: 0, requested: false, started: Instant::now(), expect_site }),
        };
        if args.synthetic {
            app.start_synthetic();
        }
        if convert {
            app.start_convert(ctx);
        }
        if let Some(p) = args.open {
            app.open_path = p.display().to_string();
            app.start_open();
        }
        app
    }

    fn area(&self) -> Area {
        let mut a = Area::new(self.lat, self.lon, self.size_m);
        a.far_radius_m = self.far_km * 1000.0;
        a
    }

    fn info(&mut self, s: impl Into<String>) {
        self.log.push((LogKind::Info, s.into()));
    }

    fn error(&mut self, s: impl Into<String>) {
        self.log.push((LogKind::Error, s.into()));
    }

    fn spawn(&mut self, ctx: &egui::Context, what: &'static str, f: impl FnOnce(&dyn Fn(JobMsg)) + Send + 'static) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name(format!("wi-{what}"))
            .spawn(move || {
                let send = |m: JobMsg| {
                    let _ = tx.send(m);
                    ctx.request_repaint();
                };
                f(&send);
            })
            .expect("spawn job");
        self.job = Some(Job { what, stage: "starting".into(), started: Instant::now(), rx });
    }

    fn start_fetch(&mut self, ctx: &egui::Context) {
        let area = self.area();
        self.info(format!("Fetch {} {:.1} km", area.label(), area.size_m / 1000.0));
        self.spawn(ctx, "fetch", move |send| {
            if let Some(data) = fetch_reporting(&area, send) {
                send(JobMsg::Fetched(data, area));
            }
        });
    }

    fn start_convert(&mut self, ctx: &egui::Context) {
        let area = self.area();
        let opts = self.convert_opts.clone();
        let have = self.fetched.as_ref().filter(|(_, a)| *a == area).map(|(d, _)| d.clone());
        self.info(format!("Convert {} {:.1} km", area.label(), area.size_m / 1000.0));
        self.spawn(ctx, "convert", move |send| {
            let data = match have {
                Some(d) => d,
                None => match fetch_reporting(&area, send) {
                    Some(d) => {
                        send(JobMsg::Fetched(d.clone(), area.clone()));
                        d
                    }
                    None => return,
                },
            };
            send(JobMsg::Stage("converting: resample, heights, water, cover, climate, far land".into()));
            let t = Instant::now();
            let site = match wi_convert::convert(&area, &data, &opts) {
                Ok(s) => s,
                Err(e) => return send(JobMsg::Error(format!("convert: {e:#}"))),
            };
            send(JobMsg::Info(format!("Conversion took {:.1} s", t.elapsed().as_secs_f32())));
            send(JobMsg::Stage("writing the site file".into()));
            let path = PathBuf::from(wi_app::RUNS_DIR).join(format!("{}.hfsite", wi_app::file_stem(&site)));
            let note = match std::fs::create_dir_all(wi_app::RUNS_DIR).map_err(anyhow::Error::from).and_then(|_| site.write_file(&path)) {
                Ok(()) => path.display().to_string(),
                Err(e) => format!("converted, not saved: {e}"),
            };
            send(JobMsg::Site(Box::new(site), note));
        });
    }

    fn start_synthetic(&mut self) {
        let site = wi_convert::synthetic(&self.area());
        self.info("Synthetic site: made up, not real data.");
        self.pending_site = Some((site, "synthetic (made up)".into()));
    }

    fn start_open(&mut self) {
        let p = PathBuf::from(self.open_path.trim());
        match Site::read_file(&p) {
            Ok(site) => {
                self.lat = site.area.center_lat_deg;
                self.lon = site.area.center_lon_deg;
                self.size_m = site.area.size_m;
                self.far_km = site.area.far_radius_m / 1000.0;
                self.map.look_at(self.lat, self.lon);
                self.info(format!("Opened {}", p.display()));
                self.pending_site = Some((site, p.display().to_string()));
            }
            Err(e) => self.error(format!("open {}: {e:#}", p.display())),
        }
    }

    fn start_save_pictures(&mut self, ctx: &egui::Context) {
        let Some(l) = &self.loaded else { return };
        let site = l.site.clone();
        let (layers, view) = (self.layers, self.view);
        self.spawn(ctx, "pictures", move |send| {
            send(JobMsg::Stage("rendering preview pictures".into()));
            let stem = wi_app::file_stem(&site);
            let dir = PathBuf::from(wi_app::SHOTS_DIR);
            let mut set = wi_app::preview::standard_set(&site);
            let cur = ColorGrid::new(&site, layers);
            set.push(("current_plan", cur.plan_image()));
            set.push(("current_3d", oblique_view(&site, &cur, view, 1600, 900)));
            let mut n = 0;
            for (suffix, img) in &set {
                let p = dir.join(format!("{stem}_{suffix}.png"));
                if let Err(e) = img.save_png(&p) {
                    return send(JobMsg::Error(format!("save {}: {e:#}", p.display())));
                }
                n += 1;
            }
            send(JobMsg::Info(format!("Saved {n} pictures to {}/{stem}_*.png", dir.display())));
        });
    }

    fn poll_job(&mut self, ctx: &egui::Context) {
        self.take_pending_site(ctx);
        let Some(job) = &mut self.job else { return };
        let mut msgs = Vec::new();
        let mut finished = false;
        loop {
            match job.rx.try_recv() {
                Ok(m) => msgs.push(m),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    finished = true;
                    break;
                }
            }
        }
        let secs = job.started.elapsed().as_secs_f32();
        let what = job.what;
        for m in msgs {
            match m {
                JobMsg::Stage(s) => {
                    if let Some(j) = &mut self.job {
                        j.stage = s;
                    }
                }
                JobMsg::Fetched(d, a) => {
                    self.info(format!("Fetched {} ({} height samples, {} rivers) in {secs:.1} s", a.label(), d.dem.data.len(), d.rivers.len()));
                    self.fetched = Some((d, a));
                }
                JobMsg::Site(site, note) => {
                    self.info(format!("Converted in {secs:.1} s: {note}"));
                    self.pending_site = Some((*site, note));
                }
                JobMsg::Info(s) => self.info(s),
                JobMsg::Warn(s) => self.error(s),
                JobMsg::Error(e) => self.error(format!("{what} failed after {secs:.1} s: {e}")),
            }
        }
        if finished {
            self.job = None;
        }
        self.take_pending_site(ctx);
    }

    fn take_pending_site(&mut self, ctx: &egui::Context) {
        if let Some((site, src)) = self.pending_site.take() {
            self.loaded = Some(Loaded::new(ctx, site, src, self.layers));
            if self.tab == Tab::Map && self.shot.is_none() {
                self.tab = Tab::Plan;
            }
        }
    }

    fn handle_shot(&mut self, ui: &egui::Ui) {
        let Some(shot) = &mut self.shot else { return };
        let ctx = ui.ctx();
        shot.frames += 1;
        if std::env::var_os("WI_SHOT_DEBUG").is_some() {
            eprintln!("frame {} at {:.2} s, size {:?}", shot.frames, shot.started.elapsed().as_secs_f32(), ctx.content_rect().size());
        }
        // A tiling window manager may resize a new window; pictures are
        // taken at 1600x900 (asked for again until it sticks).
        let want = Vec2::new(1600.0, 900.0);
        let sized = (ctx.content_rect().size() - want).length() < 2.0;
        if !sized && shot.frames % 10 == 3 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(want));
        }
        let waited = shot.started.elapsed().as_secs_f32();
        if let Some(img) = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        }) {
            let mut out = Image::new(img.size[0] as u32, img.size[1] as u32, [0, 0, 0, 255]);
            for (k, c) in img.pixels.iter().enumerate() {
                out.rgba[k * 4..k * 4 + 4].copy_from_slice(&[c.r(), c.g(), c.b(), 255]);
            }
            match out.save_png(&shot.path) {
                Ok(()) => eprintln!("wi_app: saved {}", shot.path.display()),
                Err(e) => eprintln!("wi_app: could not save {}: {e:#}", shot.path.display()),
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let site_ready = !shot.expect_site || self.loaded.is_some();
        let tiles_ready = self.tab != Tab::Map || self.tiles.pending() == 0;
        let ready = shot.frames > 30 && (sized || waited > 10.0) && self.job.is_none() && site_ready && (tiles_ready || waited > 15.0);
        if !shot.requested && (ready || waited > 40.0) {
            shot.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        if waited > 60.0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }

    // ---- panels ---------------------------------------------------------

    fn credits_panel(&self, ui: &mut egui::Ui) {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Data credits").strong());
            ui.weak("(shown with every site; full lines in CREDITS.md)");
        });
        let credits = self.loaded.as_ref().map(|l| l.site.credits.clone()).unwrap_or_else(wi_site::credits::standard);
        egui::ScrollArea::vertical().max_height(96.0).auto_shrink([false, true]).show(ui, |ui| {
            for c in &credits {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.hyperlink_to(RichText::new(format!("{} {}", c.name, c.version)).small().strong(), &c.url);
                    ui.small(format!("({})", c.licence));
                    ui.small(&c.line);
                });
            }
            ui.horizontal_wrapped(|ui| {
                ui.hyperlink_to(RichText::new("OpenStreetMap map tiles").small().strong(), "https://www.openstreetmap.org/copyright");
                ui.small("Map background © OpenStreetMap contributors (ODbL); tiles used under the OSM tile usage policy, cached, not part of any site.");
            });
        });
    }

    fn left_panel(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Place");
            egui::Grid::new("place").num_columns(2).show(ui, |ui| {
                ui.label("Latitude");
                ui.add(egui::DragValue::new(&mut self.lat).range(-85.0..=85.0).speed(0.001).max_decimals(5).suffix("°"));
                ui.end_row();
                ui.label("Longitude");
                ui.add(egui::DragValue::new(&mut self.lon).range(-180.0..=180.0).speed(0.001).max_decimals(5).suffix("°"));
                ui.end_row();
                ui.label("Map size");
                ui.horizontal(|ui| {
                    for s in MAP_SIZES_M {
                        ui.selectable_value(&mut self.size_m, s, format!("{:.1} km", s / 1000.0));
                    }
                });
                ui.end_row();
                ui.label("Far land");
                ui.add(egui::DragValue::new(&mut self.far_km).range(5.0..=40.0).speed(0.1).suffix(" km"));
                ui.end_row();
            });
            ui.label(RichText::new(self.area().label()).monospace().strong());
            ui.horizontal(|ui| {
                if ui.button("Show on map").clicked() {
                    self.map.look_at(self.lat, self.lon);
                    self.tab = Tab::Map;
                }
                egui::ComboBox::from_id_salt("places").selected_text("Try a place").show_ui(ui, |ui| {
                    for (name, lat, lon) in PLACES {
                        if ui.selectable_label(false, name).clicked() {
                            self.lat = lat;
                            self.lon = lon;
                            self.map.look_at(lat, lon);
                            self.map.zoom = map::MapView::zoom_for(self.size_m, 420.0, lat);
                            self.tab = Tab::Map;
                        }
                    }
                });
            });

            ui.separator();
            ui.heading("Import");
            let busy = self.job.is_some();
            let fetched_here = self.fetched.as_ref().is_some_and(|(_, a)| *a == self.area());
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy, egui::Button::new("Fetch")).on_hover_text("Download this area's data into the cache (nothing is downloaded twice).").clicked() {
                    self.start_fetch(&ctx);
                }
                if ui.add_enabled(!busy, egui::Button::new("Convert")).on_hover_text("Fetch (cached) and convert into a site file, then preview it.").clicked() {
                    self.start_convert(&ctx);
                }
                if fetched_here {
                    ui.colored_label(Color32::LIGHT_GREEN, "data fetched");
                }
            });
            egui::Grid::new("convert_opts").num_columns(2).show(ui, |ui| {
                ui.label("Vertical scale");
                ui.add(egui::Slider::new(&mut self.convert_opts.vertical_scale, 0.5..=3.0).step_by(0.05));
                ui.end_row();
                ui.label("Smoothing");
                ui.add(egui::Slider::new(&mut self.convert_opts.smoothing, 0.0..=1.0).step_by(0.05));
                ui.end_row();
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy, egui::Button::new("Synthetic preview")).on_hover_text("A made-up site (no network) to try the preview.").clicked() {
                    self.start_synthetic();
                }
                if ui.add_enabled(self.loaded.is_some() && !busy, egui::Button::new("Save pictures")).on_hover_text(format!("Preview PNGs to {}", wi_app::SHOTS_DIR)).clicked() {
                    self.start_save_pictures(&ctx);
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.open_path).desired_width(190.0).hint_text("path to .hfsite"));
                if ui.add_enabled(!busy, egui::Button::new("Open")).clicked() {
                    self.start_open();
                }
            });

            if let Some(job) = &self.job {
                ui.add_space(4.0);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(job.what).strong());
                        ui.label(format!("{:.1} s", job.started.elapsed().as_secs_f32()));
                    });
                    ui.label(&job.stage);
                });
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }

            ui.separator();
            ui.heading("Messages");
            let start = self.log.len().saturating_sub(10);
            for (k, m) in &self.log[start..] {
                match k {
                    LogKind::Info => ui.label(RichText::new(m).small()),
                    LogKind::Error => ui.label(RichText::new(m).small().color(Color32::from_rgb(255, 110, 100))),
                };
            }

            ui.separator();
            ui.heading("Map tiles");
            let mut online = self.tiles.online();
            if ui.checkbox(&mut online, "Download missing tiles").on_hover_text("Off: only tiles already in the cache show.").changed() {
                self.tiles.set_online(online);
            }
            let (dl, disk, failed) = self.tiles.counts();
            ui.small(format!("{dl} downloaded, {disk} from cache, {failed} failed, {} waiting", self.tiles.pending()));
            if let Some(e) = &self.tiles.last_error {
                ui.small(RichText::new(e).color(Color32::from_rgb(255, 170, 90)));
            }
        });
    }

    fn right_panel(&self, ui: &mut egui::Ui) {
        let Some(l) = &self.loaded else {
            ui.heading("Site");
            ui.label("No site yet. Convert an area, open a .hfsite file or try the synthetic preview.");
            ui.separator();
            let area = self.area();
            let b = area.projection().geo_bounds(area.size_m / 2.0);
            ui.label(RichText::new("Selected area").strong());
            note(ui, format!("{}  ·  {:.1} km square", area.label(), area.size_m / 1000.0));
            note(ui, format!("S {:.4}  N {:.4}\nW {:.4}  E {:.4}", b.south, b.north, b.west, b.east));
            note(ui, format!("{} x {} samples at 10 m, far land to {:.0} km", area.main_grid().nx, area.main_grid().ny, area.far_radius_m / 1000.0));
            return;
        };
        let site = &l.site;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading(&site.name);
            note(ui, format!("{:.1} km map, far land {:.0} km, {}", site.area.size_m / 1000.0, site.area.far_radius_m / 1000.0, l.source));
            note(ui, format!("heights: {} ({} m), vertical x{:.2}", site.height_info.source, site.height_info.source_resolution_m, site.height_info.vertical_scale));

            ui.separator();
            let c = &l.climate;
            ui.label(RichText::new(format!("Climate {} ({})", c.koppen, c.group_name)).strong());
            note(ui, format!("mean {:.1} °C · warmest {} {:.1} · coldest {} {:.1}", c.annual_mean_c, MONTHS[c.warmest.0], c.warmest.1, MONTHS[c.coldest.0], c.coldest.1));
            note(ui, format!("rain {:.0} mm/yr · wettest {} {:.0} · driest {} {:.0}", c.annual_precip_mm, MONTHS[c.wettest.0], c.wettest.1, MONTHS[c.driest.0], c.driest.1));
            note(ui, format!("snow months {} · wind {:.1} m/s · sun {:.0} h/yr", c.snow_months, c.mean_wind_ms, c.sunshine_h_year));
            climate_chart(ui, &site.climate);

            ui.separator();
            ui.label(RichText::new("Land mix").strong());
            let m = &l.mix;
            let kind_colors = [
                Color32::from_rgb(140, 170, 100),
                Color32::from_rgb(40, 90, 170),
                Color32::from_rgb(70, 140, 210),
                Color32::from_rgb(40, 112, 212),
                Color32::from_rgb(150, 140, 110),
            ];
            stacked_bar(ui, &m.water_kinds.iter().zip(kind_colors).map(|(&s, c)| (s, c)).collect::<Vec<_>>());
            ui.horizontal_wrapped(|ui| {
                for (k, name) in WATER_KIND_NAMES.iter().enumerate() {
                    if m.water_kinds[k] > 0.0 {
                        ui.label(RichText::new(format!("■ {name} {:.0}%", m.water_kinds[k] * 100.0)).color(kind_colors[k]));
                    }
                }
            });
            ui.add_space(4.0);
            note(ui, "Land cover (share of land)");
            for &(code, share) in &m.cover {
                ui.horizontal(|ui| {
                    let lc = wi_app::preview::land_cover_color(code);
                    let (r, _) = ui.allocate_exact_size(Vec2::new(110.0, 10.0), Sense::hover());
                    ui.painter().rect_filled(r, 2.0, Color32::from_gray(50));
                    ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * share, r.height())), 2.0, Color32::from_rgb(lc[0], lc[1], lc[2]));
                    note(ui, format!("{} {:.0}%", land_cover::name(code), share * 100.0));
                });
            }
            note(ui, format!("tree cover on land {:.0}%", m.tree_mean_pct));
            note(
                ui,
                format!(
                    "land {:.0}..{:.0} m (mean {:.0}) · steep {:.0}% · below 2 m {:.0}%",
                    m.land_min_m,
                    m.land_max_m,
                    m.land_mean_m,
                    m.steep_share * 100.0,
                    m.low_share * 100.0
                ),
            );
            note(ui, format!("{} lakes · {} rivers", site.lakes.len(), site.rivers.len()));

            ui.separator();
            ui.label(RichText::new("Checks").strong());
            let ok = |b: bool| if b { RichText::new("ok").color(Color32::LIGHT_GREEN) } else { RichText::new("no").color(Color32::from_rgb(255, 110, 100)) };
            ui.horizontal(|ui| {
                note(ui, format!("dry land {:.0}% (need {:.0}%)", l.check.dry_share * 100.0, wi_convert::checks::MIN_DRY_SHARE * 100.0));
                ui.label(ok(l.check.dry_share >= wi_convert::checks::MIN_DRY_SHARE));
            });
            ui.horizontal(|ui| {
                note(ui, format!("dry centre ({:.0} m)", wi_convert::checks::DRY_CENTRE_RADIUS_M));
                ui.label(ok(l.check.dry_centre));
            });
            ui.horizontal(|ui| {
                note(ui, format!("highest water {:.1} m", l.check.max_water_surface_m));
                ui.label(ok(l.check.max_water_surface_m <= 3.0));
            });
            for w in &l.check.warnings {
                ui.colored_label(Color32::YELLOW, format!("⚠ {w}"));
            }
            if l.check.playable() {
                ui.colored_label(Color32::LIGHT_GREEN, "Playable.");
            }
            if !site.notes.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new("Notes").strong());
                for n in &site.notes {
                    note(ui, n);
                }
            }
        });
    }

    fn layer_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Layers:");
            ui.checkbox(&mut self.layers.relief, "relief");
            ui.checkbox(&mut self.layers.water, "water");
            ui.checkbox(&mut self.layers.rivers, "rivers");
            ui.checkbox(&mut self.layers.trees, "trees");
            ui.checkbox(&mut self.layers.land_cover, "land cover");
        });
    }

    fn plan_tab(&mut self, ui: &mut egui::Ui) {
        self.layer_bar(ui);
        let Some(l) = &self.loaded else {
            ui.centered_and_justified(|ui| ui.label("No site loaded."));
            return;
        };
        let avail = ui.available_rect_before_wrap();
        let side = avail.width().min(avail.height());
        let rect = Rect::from_center_size(avail.center(), Vec2::splat(side));
        let resp = ui.allocate_rect(avail, Sense::hover());
        let p = ui.painter_at(avail);
        p.image(l.plan_tex.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        p.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::GRAY), egui::StrokeKind::Outside);
        let site = &l.site;
        let size = site.area.size_m as f32;
        let to_screen = |x: f32, y: f32| Pos2::new(rect.center().x + x / size * side, rect.center().y - y / size * side);
        // The start area that must be dry.
        let r = wi_convert::checks::DRY_CENTRE_RADIUS_M as f32 / size * side;
        p.circle_stroke(to_screen(0.0, 0.0), r.max(3.0), Stroke::new(1.0, Color32::from_white_alpha(160)));
        // Scale bar: 1 km.
        let km = 1000.0 / size * side;
        let base = rect.left_bottom() + Vec2::new(12.0, -14.0);
        p.line_segment([base, base + Vec2::X * km], Stroke::new(3.0, Color32::WHITE));
        p.text(base + Vec2::new(km / 2.0, -4.0), Align2::CENTER_BOTTOM, "1 km", FontId::proportional(12.0), Color32::WHITE);
        p.text(rect.center_top() + Vec2::new(0.0, 4.0), Align2::CENTER_TOP, "N", FontId::proportional(14.0), Color32::WHITE);
        if let Some(h) = resp.hover_pos().filter(|h| rect.contains(*h)) {
            let x = (h.x - rect.center().x) / side * size;
            let y = (rect.center().y - h.y) / side * size;
            let spec = site.height.spec;
            let i = (((x as f64 - spec.origin_x) / spec.spacing_m).round() as i64).clamp(0, spec.nx as i64 - 1) as u32;
            let j = (((y as f64 - spec.origin_y) / spec.spacing_m).round() as i64).clamp(0, spec.ny as i64 - 1) as u32;
            let (lat, lon) = site.area.projection().to_geo(x as f64, y as f64);
            let w = WaterKind::from_u8(site.water.get(i, j)).map_or("?".into(), |w| format!("{w:?}").to_lowercase());
            let text = format!(
                "x {x:.0} m, y {y:.0} m   {lat:.5}, {lon:.5}\nheight {:.1} m · {w} · {} · trees {}%",
                site.height.get(i, j),
                land_cover::name(site.land_cover.get(i, j)),
                site.tree_cover.get(i, j)
            );
            let g = p.layout_no_wrap(text, FontId::monospace(12.0), Color32::WHITE);
            let br = Rect::from_min_size(avail.left_top() + Vec2::new(6.0, 6.0), g.size() + Vec2::new(10.0, 6.0));
            p.rect_filled(br, 4.0, Color32::from_black_alpha(190));
            p.galley(br.min + Vec2::new(5.0, 3.0), g, Color32::WHITE);
        }
    }

    fn view_tab(&mut self, ui: &mut egui::Ui) {
        self.layer_bar(ui);
        ui.horizontal(|ui| {
            ui.label("Height x");
            ui.add(egui::Slider::new(&mut self.view.exaggeration, 0.5..=6.0).step_by(0.1));
            ui.checkbox(&mut self.view.far, "far land");
            ui.add(egui::Slider::new(&mut self.view.pitch_deg, 8.0..=80.0).text("tilt"));
            if ui.button("Reset view").clicked() {
                self.view = View3d::default();
            }
            ui.weak("drag to turn, wheel to zoom");
        });
        let ctx = ui.ctx().clone();
        let Some(l) = &mut self.loaded else {
            ui.centered_and_justified(|ui| ui.label("No site loaded."));
            return;
        };
        let avail = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(avail, Sense::drag());
        if resp.dragged() {
            let d = resp.drag_delta();
            self.view.yaw_deg = (self.view.yaw_deg - d.x * 0.35).rem_euclid(360.0);
            self.view.pitch_deg = (self.view.pitch_deg + d.y * 0.2).clamp(8.0, 80.0);
        }
        if resp.hovered() {
            let s = ui.input(|i| i.smooth_scroll_delta.y);
            if s != 0.0 {
                self.view.zoom = (self.view.zoom * (s / 300.0).exp()).clamp(0.5, 12.0);
            }
        }
        // Half resolution while dragging keeps it smooth.
        let ppp = ctx.pixels_per_point();
        let div = if resp.dragged() { 2.0 } else { 1.0 };
        let px = [((avail.width() * ppp / div) as u32).clamp(16, 2000), ((avail.height() * ppp / div) as u32).clamp(16, 1200)];
        let stale = l.view_tex.as_ref().is_none_or(|(v, s, _)| *v != self.view || *s != px);
        if stale {
            let img = oblique_view(&l.site, &l.colors, self.view, px[0], px[1]);
            let tex = ctx.load_texture("view3d", to_color_image(&img), egui::TextureOptions::LINEAR);
            l.view_tex = Some((self.view, px, tex));
        }
        if let Some((_, _, tex)) = &l.view_tex {
            ui.painter_at(avail).image(tex.id(), avail, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        let label = format!("looking {:.0}° · tilt {:.0}° · zoom {:.1} · height x{:.1}", self.view.yaw_deg, self.view.pitch_deg, self.view.zoom, self.view.exaggeration);
        ui.painter_at(avail).text(avail.left_bottom() + Vec2::new(8.0, -8.0), Align2::LEFT_BOTTOM, label, FontId::proportional(12.0), Color32::from_black_alpha(200));
    }
}

/// Readable small text for the side panels.
fn note(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    ui.label(RichText::new(text.into()).size(12.5))
}

/// Monthly bars (rain) and lines (mean, min, max temperature).
fn climate_chart(ui: &mut egui::Ui, c: &wi_site::Climate) {
    let w = ui.available_width().min(330.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 120.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, Color32::from_gray(28));
    let inner = rect.shrink2(Vec2::new(26.0, 14.0));
    let col_w = inner.width() / 12.0;
    let pmax = c.precip_mm.iter().cloned().fold(50.0f32, f32::max);
    let tmin = c.t_min_c.iter().cloned().fold(0.0f32, f32::min).floor();
    let tmax = c.t_max_c.iter().cloned().fold(20.0f32, f32::max).ceil();
    let ty = |t: f32| inner.bottom() - (t - tmin) / (tmax - tmin).max(1.0) * inner.height();
    for (m, name) in MONTHS.iter().enumerate() {
        let x0 = inner.left() + m as f32 * col_w;
        let hgt = c.precip_mm[m] / pmax * inner.height();
        p.rect_filled(Rect::from_min_max(Pos2::new(x0 + 2.0, inner.bottom() - hgt), Pos2::new(x0 + col_w - 2.0, inner.bottom())), 1.0, Color32::from_rgb(60, 120, 200));
        p.text(Pos2::new(x0 + col_w / 2.0, rect.bottom() - 1.0), Align2::CENTER_BOTTOM, &name[..1], FontId::proportional(10.0), Color32::GRAY);
    }
    let line = |v: &[f32; 12], color: Color32, width: f32| {
        let pts: Vec<Pos2> = (0..12).map(|m| Pos2::new(inner.left() + (m as f32 + 0.5) * col_w, ty(v[m]))).collect();
        p.add(egui::Shape::line(pts, Stroke::new(width, color)));
    };
    line(&c.t_max_c, Color32::from_rgb(230, 120, 80), 1.0);
    line(&c.t_min_c, Color32::from_rgb(120, 170, 230), 1.0);
    line(&c.t_mean_c, Color32::from_rgb(250, 200, 80), 2.0);
    if tmin < 0.0 {
        p.line_segment([Pos2::new(inner.left(), ty(0.0)), Pos2::new(inner.right(), ty(0.0))], Stroke::new(0.5, Color32::GRAY));
    }
    p.text(Pos2::new(rect.left() + 2.0, inner.top()), Align2::LEFT_CENTER, format!("{tmax:.0}°"), FontId::proportional(10.0), Color32::from_rgb(250, 200, 80));
    p.text(Pos2::new(rect.left() + 2.0, inner.bottom()), Align2::LEFT_CENTER, format!("{tmin:.0}°"), FontId::proportional(10.0), Color32::from_rgb(250, 200, 80));
    p.text(Pos2::new(rect.right() - 2.0, inner.top()), Align2::RIGHT_CENTER, format!("{pmax:.0}"), FontId::proportional(10.0), Color32::from_rgb(90, 150, 230));
    p.text(Pos2::new(rect.right() - 2.0, inner.bottom()), Align2::RIGHT_CENTER, "mm", FontId::proportional(10.0), Color32::from_rgb(90, 150, 230));
}

fn stacked_bar(ui: &mut egui::Ui, parts: &[(f32, Color32)]) {
    let w = ui.available_width().min(330.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 12.0), Sense::hover());
    let mut x = rect.left();
    for &(share, color) in parts {
        let dx = share * rect.width();
        if dx > 0.0 {
            ui.painter().rect_filled(Rect::from_min_max(Pos2::new(x, rect.top()), Pos2::new(x + dx, rect.bottom())), 0.0, color);
        }
        x += dx;
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.tiles.begin_frame(&ctx);
        self.poll_job(&ctx);
        if let Some(l) = &mut self.loaded {
            l.set_layers(&ctx, self.layers);
        }

        egui::Panel::bottom("credits").resizable(false).show(ui, |ui| self.credits_panel(ui));
        egui::Panel::left("place").default_size(300.0).resizable(true).show(ui, |ui| self.left_panel(ui));
        egui::Panel::right("site").default_size(350.0).resizable(true).show(ui, |ui| self.right_panel(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Map, RichText::new("Map").strong());
                ui.add_enabled_ui(self.loaded.is_some(), |ui| {
                    ui.selectable_value(&mut self.tab, Tab::Plan, RichText::new("Plan").strong());
                    ui.selectable_value(&mut self.tab, Tab::View3d, RichText::new("3D").strong());
                });
                if self.tab == Tab::Map {
                    ui.weak("drag to pan · wheel to zoom · click or drag the square to pick the area");
                }
            });
            match self.tab {
                Tab::Map => {
                    let area = self.area();
                    let r = self.map.show(ui, &mut self.tiles, &area);
                    if let Some((lat, lon)) = r.new_center {
                        self.lat = (lat * 1e5).round() / 1e5;
                        self.lon = (lon * 1e5).round() / 1e5;
                    }
                }
                Tab::Plan => self.plan_tab(ui),
                Tab::View3d => self.view_tab(ui),
            }
        });
        self.handle_shot(ui);
    }
}
