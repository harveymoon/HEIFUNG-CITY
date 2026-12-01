//! The world-select and preview app (egui/eframe, deliberately not Bevy).
//!
//! One flow, top to bottom in the left panel:
//! 1. **Pick a place** (lat/lon, map size; or click the map).
//! 2. **Make this place**: one button. It says first how much has to be
//!    downloaded (asked from the cache, nothing is downloaded for that),
//!    then downloads what is missing, converts and shows a **preview**.
//!    Nothing is written. Changing a setting converts again from the
//!    downloaded data.
//! 3. **Save**: only this writes a site file, into the places folder
//!    ([`wi_app::places`]). **Save as new version** never replaces a file.
//!
//! **My places** lists the saved site files (picture, coordinates, size,
//! date, playable or not): click one to open it, delete it (with a
//! question first). They are drawn as squares on the world map, as are the
//! areas whose data is already in the download cache. A status line above
//! the picture always says what is on screen: an unsaved preview, or the
//! file it is saved as.
//!
//! - centre: tabs **Map** (OSM slippy map; click or drag the square to pick
//!   the area), **Plan** (shaded relief, water, rivers, tree cover, land
//!   cover; hover for values) and **3D** (an oblique CPU render: drag to
//!   turn, wheel to zoom);
//! - right: the climate summary with a monthly chart, the land mix and the
//!   playability checks;
//! - bottom: the credit lines of every source, always visible.
//!
//! Downloads, conversions and picture saving run on worker threads; the
//! window stays live. A GUI app: the window title names it (no console
//! title).
//!
//! Command line (for checks without clicking):
//! `wi_app [--synthetic | --make] [--open x.hfsite] [--lat L --lon L] [--size M]
//! [--zoom Z] [--tab map|plan|3d] [--then ACTION]... [--offer copy|later|never]
//! [--shot out.png]`. `--make` (old name `--convert`) starts "Make this
//! place" at once. `--then` runs an action once a site is on screen: `save`,
//! `save-as=NAME` (empty name: the next number), `vertical=1.5` (moves the
//! vertical scale slider), `ask-delete=FILE_STEM` (opens the question,
//! deletes nothing). `--panel places` shows the My places tab of the left
//! panel. `--offer` answers the first-start
//! import offer. With `--shot` the app saves a picture of its own window
//! once the content is ready, then quits.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod map;
mod tiles;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wi_app::places::{self, Place};
use wi_app::preview::{oblique_view, ColorGrid, Image, Layers, View3d};
use wi_app::session::FetchedWith;
use wi_app::stats::{self, ClimateSummary, LandMix, MONTHS, WATER_KIND_NAMES};
use wi_convert::ConvertOptions;
use wi_fetch::ledger::Probe;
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
    make: bool,
    open: Option<PathBuf>,
    lat: Option<f64>,
    lon: Option<f64>,
    size: Option<f64>,
    zoom: Option<f64>,
    tab: Option<Tab>,
    shot: Option<PathBuf>,
    then: Vec<String>,
    offer: Option<String>,
    panel: Option<LeftTab>,
}

fn parse_args() -> Args {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().unwrap_or_default();
        match k.as_str() {
            "--synthetic" => a.synthetic = true,
            "--make" | "--convert" => a.make = true,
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
            "--then" => a.then.push(v()),
            "--offer" => a.offer = Some(v()),
            "--panel" => a.panel = Some(if v() == "places" { LeftTab::Places } else { LeftTab::Make }),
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

/// The two pages of the left panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeftTab {
    /// Pick, make, save.
    Make,
    /// The saved places.
    Places,
}

enum JobMsg {
    Stage(String),
    /// Downloaded data and what it was fetched with.
    Fetched(Arc<wi_fetch::FetchedArea>, FetchedWith),
    /// A converted preview and the settings it was made with. Nothing was
    /// written.
    Preview(Box<Site>, ConvertOptions),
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

/// A site on its way to the screen.
struct Pending {
    site: Site,
    /// The place file it is (opened from it), or the file a re-converted
    /// preview started from.
    file: Option<PathBuf>,
    unsaved: bool,
    opts: Option<ConvertOptions>,
    synthetic: bool,
    /// What the status line says about its settings (a place whose notes
    /// do not record all of them).
    remark: Option<String>,
}

/// A loaded site and everything the preview derives from it.
struct Loaded {
    site: Arc<Site>,
    /// The place file this is, or (when `unsaved`) the one it started from.
    file: Option<PathBuf>,
    /// What is on screen is not what is in `file` (or was never saved).
    unsaved: bool,
    /// The settings it was converted with (for a file whose notes do not
    /// say: the settings shown when it was opened).
    opts: Option<ConvertOptions>,
    synthetic: bool,
    /// Said in the status line: settings the place's notes do not record.
    remark: Option<String>,
    layers: Layers,
    colors: ColorGrid,
    plan_tex: egui::TextureHandle,
    mix: LandMix,
    climate: ClimateSummary,
    check: wi_convert::checks::Report,
    view_tex: Option<(View3d, [u32; 2], egui::TextureHandle)>,
}

impl Loaded {
    fn new(ctx: &egui::Context, p: Pending, layers: Layers) -> Self {
        let site = p.site;
        let colors = ColorGrid::new(&site, layers);
        let plan_tex = ctx.load_texture("plan", to_color_image(&colors.plan_image()), egui::TextureOptions::LINEAR);
        Loaded {
            mix: stats::land_mix(&site),
            climate: stats::climate_summary(&site),
            check: wi_convert::checks::check(&site),
            site: Arc::new(site),
            file: p.file,
            unsaved: p.unsaved,
            opts: p.opts,
            synthetic: p.synthetic,
            remark: p.remark,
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

    /// Where it came from, in a few words (right panel).
    fn source(&self) -> String {
        match (&self.file, self.unsaved, self.synthetic) {
            (_, _, true) => "made up (not real data)".into(),
            (Some(f), false, _) => file_name(f),
            (Some(f), true, _) => format!("unsaved preview, changed from {}", file_name(f)),
            (None, _, _) => "unsaved preview".into(),
        }
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// What the list knows about a saved place beyond its header.
struct PlaceInfo {
    playable: bool,
    /// The first warning when not playable.
    why: String,
    thumb: Option<egui::TextureHandle>,
}

/// From the thread that reads the saved places: path, playable, why,
/// thumbnail.
type ScanMsg = (PathBuf, bool, String, Option<Image>);

/// Fetch an area through the cache, sending each step as the job's stage,
/// then the cost and any warnings as log lines. `None` after an error
/// (already sent).
fn fetch_reporting(area: &Area, osm: bool, send: &dyn Fn(JobMsg)) -> Option<Arc<wi_fetch::FetchedArea>> {
    let mut req = wi_fetch::FetchRequest::new(area.clone());
    req.osm = osm;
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
    /// Frames in a row in which everything was ready.
    quiet: u32,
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
    left_tab: LeftTab,
    layers: Layers,
    view: View3d,
    convert_opts: ConvertOptions,
    job: Option<Job>,
    /// The data downloaded last and what it was fetched with (the area,
    /// with or without OpenStreetMap's waterways).
    fetched: Option<(Arc<wi_fetch::FetchedArea>, FetchedWith)>,
    loaded: Option<Loaded>,
    pending_site: Option<Pending>,
    open_path: String,
    log: Vec<(LogKind, String)>,
    shot: Option<Shot>,
    /// The folder of saved places and what is in it.
    places_dir: PathBuf,
    places: Vec<Place>,
    place_info: HashMap<PathBuf, PlaceInfo>,
    scan: Option<Receiver<ScanMsg>>,
    /// Areas whose data is in the download cache.
    cached_areas: Vec<Area>,
    /// What "Make this place" would download for an area.
    /// (Asked for an area and with or without OpenStreetMap's waterways.)
    probe: Option<(FetchedWith, Probe)>,
    probing: Option<(FetchedWith, Receiver<Probe>, std::thread::JoinHandle<()>)>,
    /// The area and the settings as last seen, and when they last changed.
    area_seen: (Area, Instant),
    opts_seen: (ConvertOptions, Instant),
    /// The settings the last automatic re-conversion was started with.
    auto_tried: Option<ConvertOptions>,
    version_name: String,
    confirm_delete: Option<PathBuf>,
    confirm_replace: Option<PathBuf>,
    /// Site files in the old output folder, offered for copying in, each
    /// with its tick box (real places ticked, test files not).
    import_offer: Vec<(PathBuf, bool)>,
    /// `--then` actions still to run.
    then: Vec<String>,
}

impl App {
    fn new(ctx: &egui::Context, args: Args) -> Self {
        ctx.set_visuals(egui::Visuals::dark());
        let (lat, lon) = (args.lat.unwrap_or(22.29), args.lon.unwrap_or(114.17));
        let size_m = args.size.unwrap_or(10_800.0);
        let zoom = args.zoom.unwrap_or_else(|| map::MapView::zoom_for(size_m, 420.0, lat));
        let expect_site = args.synthetic || args.open.is_some() || args.make;
        let places_dir = places::places_dir();
        let cache = wi_fetch::cache::Cache::from_env();
        let mut app = App {
            lat,
            lon,
            size_m,
            far_km: wi_site::DEFAULT_FAR_RADIUS_M / 1000.0,
            map: map::MapView::new(lat, lon, zoom),
            cached_areas: wi_fetch::ledger::list(&cache),
            tiles: tiles::Tiles::new(ctx, cache),
            tab: args.tab.unwrap_or(Tab::Map),
            left_tab: args.panel.unwrap_or(LeftTab::Make),
            layers: Layers::default(),
            view: View3d::default(),
            convert_opts: ConvertOptions::default(),
            job: None,
            fetched: None,
            loaded: None,
            pending_site: None,
            open_path: String::new(),
            log: vec![(LogKind::Info, "Pick a place: click the map or drag the red square. Then press Make this place.".into())],
            shot: args.shot.map(|path| Shot { path, frames: 0, requested: false, quiet: 0, started: Instant::now(), expect_site }),
            import_offer: places::import_offer(&places::old_dir(), &places_dir),
            places_dir,
            places: Vec::new(),
            place_info: HashMap::new(),
            scan: None,
            probe: None,
            probing: None,
            area_seen: (Area::new(lat, lon, size_m), Instant::now()),
            opts_seen: (ConvertOptions::default(), Instant::now()),
            auto_tried: None,
            version_name: String::new(),
            confirm_delete: None,
            confirm_replace: None,
            then: args.then,
        };
        match args.offer.as_deref() {
            Some("copy") => app.import_old(ctx),
            Some("never") => app.decline_import(true),
            Some(_) => app.decline_import(false),
            None => {}
        }
        app.refresh_places(ctx);
        if args.synthetic {
            app.start_synthetic();
        }
        if args.make {
            app.start_make(ctx);
        }
        if let Some(p) = args.open {
            app.open_file(&p);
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
        // The cache question forbids the network while it runs: let it end.
        self.finish_probe();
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

    // ---- make, open, save -------------------------------------------------

    /// "Make this place": download what is missing, convert, preview.
    /// Nothing is written to the places folder.
    fn start_make(&mut self, ctx: &egui::Context) {
        let area = self.area();
        let opts = self.convert_opts.clone();
        // Data on hand is used again only when it was fetched with what
        // this conversion needs (the waterways, when the guide is on).
        let have = self.fetched.as_ref().filter(|(_, w)| w.serves(&area, opts.osm_guide)).map(|(d, _)| d.clone());
        self.info(format!("Make {} {:.1} km", area.label(), area.size_m / 1000.0));
        if have.is_none() && self.fetched.as_ref().is_some_and(|(_, w)| w.area == area) {
            self.info("The data on hand was fetched without OpenStreetMap's waterways: asking for them now (everything else comes from the cache).");
        }
        self.spawn(ctx, "make", move |send| {
            let data = match have {
                Some(d) => d,
                None => match fetch_reporting(&area, opts.osm_guide, send) {
                    Some(d) => {
                        send(JobMsg::Fetched(d.clone(), FetchedWith { area: area.clone(), osm: opts.osm_guide }));
                        d
                    }
                    None => return,
                },
            };
            send(JobMsg::Stage("converting: heights, water, rivers, cover, climate, far land".into()));
            let t = Instant::now();
            match wi_convert::convert(&area, &data, &opts) {
                Ok(site) => {
                    send(JobMsg::Info(format!("Converted in {:.1} s. This is a preview: press Save to keep it.", t.elapsed().as_secs_f32())));
                    send(JobMsg::Preview(Box::new(site), opts));
                }
                Err(e) => send(JobMsg::Error(format!("convert: {e:#}"))),
            }
        });
    }

    fn start_synthetic(&mut self) {
        let site = wi_convert::synthetic(&self.area());
        self.info("Synthetic site: made up, not real data.");
        self.pending_site = Some(Pending { site, file: None, unsaved: true, opts: None, synthetic: true, remark: None });
    }

    /// Open a site file (a saved place, or any path).
    fn open_file(&mut self, p: &Path) {
        match Site::read_file(p) {
            Ok(site) => {
                self.lat = site.area.center_lat_deg;
                self.lon = site.area.center_lon_deg;
                self.size_m = site.area.size_m;
                self.far_km = site.area.far_radius_m / 1000.0;
                self.map.look_at(self.lat, self.lon);
                // The sliders show the place's own settings where its notes
                // record them; where they do not, today's defaults, and the
                // status line says so (never the last place's sliders).
                let (opts, remark) = wi_app::session::opened_settings(&site.notes);
                self.convert_opts = opts;
                self.opts_seen = (self.convert_opts.clone(), Instant::now());
                self.auto_tried = None;
                self.info(format!("Opened {}", p.display()));
                if let Some(r) = &remark {
                    self.info(r.clone());
                }
                self.pending_site = Some(Pending { site, file: Some(p.to_path_buf()), unsaved: false, opts: Some(self.convert_opts.clone()), synthetic: false, remark });
            }
            Err(e) => self.error(format!("open {}: {e:#}", p.display())),
        }
    }

    /// The file a plain Save writes: the place file on screen when it is in
    /// the places folder, else the name made from the coordinates.
    fn save_target(&self) -> Option<PathBuf> {
        let l = self.loaded.as_ref()?;
        match &l.file {
            Some(f) if f.parent() == Some(self.places_dir.as_path()) => Some(f.clone()),
            _ => Some(places::default_path(&self.places_dir, &l.site)),
        }
    }

    /// Write what is on screen to `target`. Replacing a file that is not
    /// the one on screen needs a yes first (`replace`).
    fn save_to(&mut self, ctx: &egui::Context, target: PathBuf, replace: bool) {
        let Some(l) = &mut self.loaded else { return };
        if target.exists() && !replace && l.file.as_deref() != Some(target.as_path()) {
            self.confirm_replace = Some(target);
            return;
        }
        match places::save(&l.site, &target) {
            Ok(()) => {
                l.file = Some(target.clone());
                l.unsaved = false;
                self.place_info.remove(&target);
                self.info(format!("Saved as {}", target.display()));
                self.refresh_places(ctx);
            }
            Err(e) => self.error(format!("save {}: {e:#}", target.display())),
        }
    }

    fn save_new_version(&mut self, ctx: &egui::Context) {
        let Some(l) = &self.loaded else { return };
        match places::version_path(&self.places_dir, &l.site, &self.version_name) {
            Ok(p) => {
                self.save_to(ctx, p, false);
                self.version_name.clear();
            }
            Err(e) => self.error(format!("{e:#}")),
        }
    }

    fn start_save_pictures(&mut self, ctx: &egui::Context) {
        let Some(l) = &self.loaded else { return };
        let site = l.site.clone();
        let (layers, view) = (self.layers, self.view);
        self.spawn(ctx, "pictures", move |send| {
            send(JobMsg::Stage("rendering preview pictures".into()));
            let stem = wi_app::file_stem(&site);
            let dir = wi_app::shots_dir();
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

    // ---- my places ----------------------------------------------------------

    /// Read the places folder again; saved places not looked at yet are
    /// read on a thread (playable check and picture).
    fn refresh_places(&mut self, ctx: &egui::Context) {
        self.places = places::list(&self.places_dir);
        let known: Vec<&PathBuf> = self.places.iter().map(|p| &p.path).collect();
        self.place_info.retain(|k, _| known.contains(&k));
        let todo: Vec<PathBuf> = self.places.iter().filter(|p| !self.place_info.contains_key(&p.path)).map(|p| p.path.clone()).collect();
        if todo.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("wi-places".into())
            .spawn(move || {
                for path in todo {
                    let msg = match Site::read_file(&path) {
                        Ok(site) => {
                            let r = wi_convert::checks::check(&site);
                            let thumb = places::thumb_path(&path);
                            let img = std::fs::read(&thumb).ok().and_then(|b| Image::from_png(&b).ok()).unwrap_or_else(|| places::thumbnail(&site));
                            (path, r.playable(), r.warnings.first().cloned().unwrap_or_default(), Some(img))
                        }
                        Err(e) => (path, false, format!("cannot be read: {e:#}"), None),
                    };
                    if tx.send(msg).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .expect("spawn places scan");
        self.scan = Some(rx);
    }

    fn poll_scan(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.scan else { return };
        loop {
            match rx.try_recv() {
                Ok((path, playable, why, img)) => {
                    let thumb = img.map(|i| ctx.load_texture(format!("thumb {}", path.display()), to_color_image(&i), egui::TextureOptions::LINEAR));
                    self.place_info.insert(path, PlaceInfo { playable, why, thumb });
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.scan = None;
                    break;
                }
            }
        }
    }

    fn import_old(&mut self, ctx: &egui::Context) {
        let offer = std::mem::take(&mut self.import_offer);
        let files: Vec<PathBuf> = offer.iter().filter(|(_, ticked)| *ticked).map(|(p, _)| p.clone()).collect();
        let left = offer.len() - files.len();
        match places::import(&files, &self.places_dir).and_then(|n| places::import_offer_done(&self.places_dir).map(|_| n)) {
            Ok(n) => self.info(format!("Copied {n} site files into My places ({}); {left} not ticked were left out; the originals were not touched.", self.places_dir.display())),
            Err(e) => self.error(format!("import: {e:#}")),
        }
        self.refresh_places(ctx);
    }

    /// Close the import offer; `never` remembers the answer in the folder.
    fn decline_import(&mut self, never: bool) {
        self.import_offer.clear();
        if never {
            if let Err(e) = places::import_offer_done(&self.places_dir) {
                self.error(format!("{e:#}"));
            }
        }
    }

    // ---- what would be downloaded ---------------------------------------------

    fn finish_probe(&mut self) {
        if let Some((area, rx, handle)) = self.probing.take() {
            let _ = handle.join();
            if let Ok(p) = rx.try_recv() {
                self.probe = Some((area, p));
            }
        }
    }

    /// Ask the cache what this area would cost, once the area has stopped
    /// changing. Never while a download is running.
    fn poll_probe(&mut self, ctx: &egui::Context) {
        let area = self.area();
        if self.area_seen.0 != area {
            self.area_seen = (area.clone(), Instant::now());
        }
        let asked = FetchedWith { area: area.clone(), osm: self.convert_opts.osm_guide };
        if let Some((_, rx, _)) = &self.probing {
            match rx.try_recv() {
                Ok(p) => {
                    let (a, _, handle) = self.probing.take().expect("probing");
                    let _ = handle.join();
                    if p.in_cache() {
                        self.cached_areas = wi_fetch::ledger::list(&wi_fetch::cache::Cache::from_env());
                    }
                    self.probe = Some((a, p));
                }
                Err(_) => ctx.request_repaint_after(Duration::from_millis(100)),
            }
            return;
        }
        if self.job.is_some() || self.probe.as_ref().is_some_and(|(a, _)| *a == asked) {
            return;
        }
        let settled = self.area_seen.1.elapsed() > Duration::from_millis(400) && !ctx.input(|i| i.pointer.any_down());
        if !settled {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        let (tx, rx) = channel();
        let (a, ctx2, osm) = (area, ctx.clone(), asked.osm);
        let handle = std::thread::Builder::new()
            .name("wi-probe".into())
            .spawn(move || {
                let mut req = wi_fetch::FetchRequest::new(a);
                req.osm = osm;
                let p = wi_fetch::ledger::probe(&req, &wi_fetch::cache::Cache::from_env());
                let _ = tx.send(p);
                ctx2.request_repaint();
            })
            .expect("spawn probe");
        self.probing = Some((asked, rx, handle));
    }

    /// The settings differ from those the place on screen was made with
    /// (and converting with them was not tried yet).
    fn reconvert_due(&self) -> bool {
        let Some(l) = &self.loaded else { return false };
        let changed = !l.synthetic && l.site.area == self.area() && l.opts.as_ref().is_some_and(|o| *o != self.convert_opts);
        changed && self.auto_tried.as_ref() != Some(&self.convert_opts)
    }

    /// A changed setting converts the place on screen again, from the data
    /// already downloaded. Nothing is saved by this.
    fn maybe_reconvert(&mut self, ctx: &egui::Context) {
        if self.opts_seen.0 != self.convert_opts {
            self.opts_seen = (self.convert_opts.clone(), Instant::now());
        }
        if self.job.is_some() || self.pending_site.is_some() {
            return;
        }
        if !self.reconvert_due() {
            return;
        }
        let area = self.area();
        let asked = FetchedWith { area: area.clone(), osm: self.convert_opts.osm_guide };
        let data_ready = self.fetched.as_ref().is_some_and(|(_, w)| w.serves(&area, asked.osm)) || self.probe.as_ref().is_some_and(|(a, p)| *a == asked && p.in_cache());
        let settled = self.opts_seen.1.elapsed() > Duration::from_millis(350) && !ctx.input(|i| i.pointer.any_down());
        if data_ready && settled {
            self.auto_tried = Some(self.convert_opts.clone());
            self.start_make(ctx);
        } else {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// A setting was changed but the place cannot be converted again
    /// because its data is not in the download cache: say so (and what a
    /// download would cost) instead of doing nothing.
    fn blocked_note(&self) -> Option<String> {
        if self.job.is_some() || self.pending_site.is_some() || !self.reconvert_due() {
            return None;
        }
        let area = self.area();
        let osm = self.convert_opts.osm_guide;
        if self.fetched.as_ref().is_some_and(|(_, w)| w.serves(&area, osm)) {
            return None;
        }
        let (_, p) = self.probe.as_ref().filter(|(a, p)| a.area == area && a.osm == osm && !p.in_cache())?;
        Some(format!(
            "Setting changed, but not applied: the data of this place is not in the download cache ({}). Press Make this place to download it and make the place with the new settings.",
            p.summary()
        ))
    }

    /// The second status line: what the user must know about the settings
    /// of the place on screen (not recorded in its notes; a change that
    /// could not be applied).
    fn settings_status(&self) -> Option<String> {
        let remark = self.loaded.as_ref().and_then(|l| l.remark.clone());
        match (self.blocked_note(), remark) {
            (Some(b), Some(r)) => Some(format!("{b} {r}")),
            (b, r) => b.or(r),
        }
    }

    /// What is on screen, in one line, and its colour. `long` adds what
    /// the Save buttons would do.
    fn status(&self, long: bool) -> (String, Color32) {
        let amber = Color32::from_rgb(255, 196, 80);
        match &self.loaded {
            None => (format!("{} yet. Pick a place and press Make this place, or open one of My places.", if long { "Nothing on screen" } else { "nothing" }), Color32::GRAY),
            Some(l) => {
                let what = format!("{}, {:.1} km", l.site.name, l.site.area.size_m / 1000.0);
                match (&l.file, l.unsaved, l.synthetic) {
                    (_, _, true) => (format!("Made-up test site ({what}): not a real place, not saved."), amber),
                    (Some(f), false, _) => (format!("Saved as {}  ({what})", file_name(f)), Color32::LIGHT_GREEN),
                    (Some(f), true, _) if long => {
                        (format!("UNSAVED PREVIEW of {what}: changed since {}. Save replaces that file, Save as new version keeps it.", file_name(f)), amber)
                    }
                    (Some(f), true, _) => (format!("UNSAVED PREVIEW of {what} (changed since {})", file_name(f)), amber),
                    (None, _, _) if long => (format!("UNSAVED PREVIEW of {what}: not in My places yet. Press Save to keep it."), amber),
                    (None, _, _) => (format!("UNSAVED PREVIEW of {what} (not in My places yet)"), amber),
                }
            }
        }
    }

    /// Run the next `--then` action once a site is on screen.
    fn run_then(&mut self, ctx: &egui::Context) {
        if self.then.is_empty() || self.job.is_some() || self.pending_site.is_some() || self.scan.is_some() {
            return;
        }
        let act = self.then.remove(0);
        let (name, arg) = act.split_once('=').unwrap_or((act.as_str(), ""));
        match name {
            "save" => {
                if let Some(t) = self.save_target() {
                    self.save_to(ctx, t, false);
                }
            }
            "save-as" => {
                self.version_name = arg.to_string();
                self.save_new_version(ctx);
            }
            "vertical" => self.convert_opts.vertical_scale = arg.parse().unwrap_or(1.0),
            "osm" => self.convert_opts.osm_guide = arg != "off",
            "coast" => {
                self.convert_opts.coast = match arg {
                    "keep" => wi_convert::coast::CoastMode::Keep,
                    "reclaimed" => wi_convert::coast::CoastMode::RemoveReclaimed,
                    _ => wi_convert::coast::CoastMode::RemoveHarbourWorks,
                }
            }
            "ask-delete" => self.confirm_delete = self.places.iter().find(|p| p.stem == arg).map(|p| p.path.clone()),
            other => self.error(format!("--then: unknown action {other}")),
        }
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
                JobMsg::Fetched(d, with) => {
                    self.info(format!("Data ready for {} ({} height samples) in {secs:.1} s", with.area.label(), d.dem.data.len()));
                    // In the cache from now on (when every source answered):
                    // the cache is asked again.
                    self.probe = if d.warnings.is_empty() { Some((with.clone(), Probe::default())) } else { None };
                    self.cached_areas = wi_fetch::ledger::list(&wi_fetch::cache::Cache::from_env());
                    self.fetched = Some((d, with));
                }
                JobMsg::Preview(site, opts) => {
                    // A new preview of the place on screen keeps the file it
                    // started from (Save would replace that one).
                    let from = self.loaded.as_ref().filter(|l| l.site.area == site.area && !l.synthetic);
                    let (file, remark) = (from.and_then(|l| l.file.clone()), from.and_then(|l| l.remark.clone()));
                    self.pending_site = Some(Pending { site: *site, file, unsaved: true, opts: Some(opts), synthetic: false, remark });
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
        if let Some(p) = self.pending_site.take() {
            self.loaded = Some(Loaded::new(ctx, p, self.layers));
            if self.tab == Tab::Map && self.shot.is_none() {
                self.tab = Tab::Plan;
            }
        }
    }

    fn handle_shot(&mut self, ui: &egui::Ui) {
        let due = self.reconvert_due();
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
        let site_ready = (!shot.expect_site || self.loaded.is_some()) && self.then.is_empty() && self.scan.is_none() && self.probing.is_none() && !due;
        let tiles_ready = self.tab != Tab::Map || self.tiles.pending() == 0;
        let ready = shot.frames > 30 && (sized || waited > 10.0) && self.job.is_none() && site_ready && (tiles_ready || waited > 15.0);
        // A window that has just opened fades in: wait a little longer.
        shot.quiet = if ready { shot.quiet + 1 } else { 0 };
        if !shot.requested && (shot.quiet > 25 || waited > 40.0) {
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
        // Two pages, so the saved places are one click away and never
        // below the fold.
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.left_tab, LeftTab::Make, RichText::new("Make a place").size(15.0).strong());
            ui.selectable_value(&mut self.left_tab, LeftTab::Places, RichText::new(format!("My places ({})", self.places.len())).size(15.0).strong());
        });
        ui.separator();
        if self.left_tab == LeftTab::Places {
            egui::ScrollArea::vertical().show(ui, |ui| self.places_page(ui));
            return;
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading("1. Pick a place");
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
            ui.heading("2. Make it");
            let busy = self.job.is_some();
            let area = self.area();
            let make = egui::Button::new(RichText::new("Make this place").size(16.0).strong()).fill(Color32::from_rgb(38, 104, 66));
            let w = ui.available_width();
            let clicked = ui
                .add_enabled_ui(!busy, |ui| ui.add_sized([w, 34.0], make))
                .inner
                .on_hover_text("Downloads what is missing, converts it and shows a preview. Nothing is saved until you press Save.")
                .clicked();
            if clicked {
                self.auto_tried = None;
                self.start_make(&ctx);
            }
            match &self.probe {
                Some((a, p)) if a.area == area && a.osm == self.convert_opts.osm_guide => {
                    let s = p.summary();
                    let s = format!("{}{}", s[..1].to_uppercase(), &s[1..]);
                    ui.label(RichText::new(s).size(12.5).color(if p.in_cache() { Color32::LIGHT_GREEN } else { Color32::from_rgb(255, 196, 80) }));
                }
                _ if busy => {}
                _ => {
                    ui.label(RichText::new("Checking what is already downloaded...").size(12.5).weak());
                }
            }
            if let Some(job) = &self.job {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(job.what).strong());
                        ui.label(format!("{:.1} s", job.started.elapsed().as_secs_f32()));
                    });
                    ui.label(&job.stage);
                });
                ctx.request_repaint_after(Duration::from_millis(200));
            }
            self.settings(ui);
            note(ui, "Changing a setting converts the place on screen again from the downloaded data. Nothing is saved by that.");
            if let Some(s) = self.settings_status() {
                ui.label(RichText::new(s).size(12.5).color(Color32::from_rgb(255, 196, 80)));
            }

            ui.separator();
            ui.heading("3. Save it");
            let (status, color) = self.status(true);
            ui.label(RichText::new(status).size(12.5).color(color));
            let can_save = self.loaded.is_some() && !busy;
            ui.horizontal(|ui| {
                let target = self.save_target();
                let hint = target.as_ref().map_or(String::new(), |t| format!("Writes {}", t.display()));
                if ui.add_enabled(can_save, egui::Button::new(RichText::new("Save").strong())).on_hover_text(hint).clicked() {
                    if let Some(t) = target {
                        self.save_to(&ctx, t, false);
                    }
                }
                if ui.add_enabled(can_save, egui::Button::new("Save as new version")).on_hover_text("Writes a new file beside the others; never replaces one.").clicked() {
                    self.save_new_version(&ctx);
                }
            });
            ui.horizontal(|ui| {
                note(ui, "Version name or number:");
                ui.add(egui::TextEdit::singleline(&mut self.version_name).desired_width(90.0).hint_text("next number"));
            });
            if ui.link(format!("My places ({}) are on their own tab above", self.places.len())).clicked() {
                self.left_tab = LeftTab::Places;
            }

            ui.separator();
            self.messages(ui);

            ui.separator();
            egui::CollapsingHeader::new("More").show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.add_enabled(!busy, egui::Button::new("Made-up test site")).on_hover_text("A made-up site (no network) to try the preview.").clicked() {
                        self.start_synthetic();
                    }
                    if ui
                        .add_enabled(self.loaded.is_some() && !busy, egui::Button::new("Save pictures"))
                        .on_hover_text(format!("Preview PNGs to {}", wi_app::shots_dir().display()))
                        .clicked()
                    {
                        self.start_save_pictures(&ctx);
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.open_path).desired_width(170.0).hint_text("path to a .hfsite file"));
                    if ui.add_enabled(!busy, egui::Button::new("Open file")).clicked() {
                        let p = PathBuf::from(self.open_path.trim());
                        self.open_file(&p);
                    }
                });
                let mut online = self.tiles.online();
                if ui.checkbox(&mut online, "Download missing map tiles").on_hover_text("Off: only tiles already in the cache show.").changed() {
                    self.tiles.set_online(online);
                }
                let (dl, disk, failed) = self.tiles.counts();
                ui.small(format!("map tiles: {dl} downloaded, {disk} from cache, {failed} failed, {} waiting", self.tiles.pending()));
                if let Some(e) = &self.tiles.last_error {
                    ui.small(RichText::new(e).color(Color32::from_rgb(255, 170, 90)));
                }
            });
        });
    }

    /// The last messages.
    fn messages(&self, ui: &mut egui::Ui) {
        ui.heading("Messages");
        let start = self.log.len().saturating_sub(8);
        for (k, m) in &self.log[start..] {
            match k {
                LogKind::Info => ui.label(RichText::new(m).small()),
                LogKind::Error => ui.label(RichText::new(m).small().color(Color32::from_rgb(255, 110, 100))),
            };
        }
    }

    /// The My places page of the left panel: the saved site files.
    fn places_page(&mut self, ui: &mut egui::Ui) {
        {
            ui.horizontal_wrapped(|ui| {
                note(ui, "Places folder:");
                ui.label(RichText::new(self.places_dir.display().to_string()).size(11.5).monospace());
                if ui.small_button("Open folder").on_hover_text("Shows the folder in the file manager. The game's New Game list reads the same folder.").clicked() {
                    open_folder(&self.places_dir);
                }
            });
            let (status, color) = self.status(false);
            ui.label(RichText::new(format!("On screen: {status}")).size(12.5).color(color));
            ui.separator();
            if self.places.is_empty() {
                note(ui, "No saved places yet. Make a place (the other tab) and press Save.");
            }
            let mut open: Option<PathBuf> = None;
            let mut ask_delete: Option<PathBuf> = None;
            for p in &self.places {
                let info = self.place_info.get(&p.path);
                let current = self.loaded.as_ref().is_some_and(|l| l.file.as_deref() == Some(p.path.as_path()));
                let frame = egui::Frame::group(ui.style()).fill(if current { Color32::from_rgb(34, 52, 44) } else { Color32::TRANSPARENT });
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::click());
                        match info.and_then(|i| i.thumb.as_ref()) {
                            Some(t) => {
                                ui.painter().image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                            }
                            None => {
                                ui.painter().rect_filled(r, 2.0, Color32::from_gray(50));
                            }
                        }
                        if resp.on_hover_text("Open this place").clicked() {
                            open = Some(p.path.clone());
                        }
                        ui.vertical(|ui| {
                            if ui.link(RichText::new(&p.label).strong()).on_hover_text(p.path.display().to_string()).clicked() {
                                open = Some(p.path.clone());
                            }
                            note(ui, format!("{:.1} km · {}", p.size_m / 1000.0, p.date()));
                            ui.horizontal(|ui| {
                                match info {
                                    Some(i) if i.playable => ui.label(RichText::new("playable").size(12.0).color(Color32::LIGHT_GREEN)),
                                    Some(i) => ui.label(RichText::new("not playable").size(12.0).color(Color32::from_rgb(255, 150, 90))).on_hover_text(&i.why),
                                    None => ui.label(RichText::new("checking...").size(12.0).weak()),
                                };
                                if ui.small_button("Delete").clicked() {
                                    ask_delete = Some(p.path.clone());
                                }
                            });
                            ui.label(RichText::new(&p.stem).size(10.5).weak());
                        });
                    });
                });
            }
            if let Some(p) = open {
                self.open_file(&p);
            }
            if ask_delete.is_some() {
                self.confirm_delete = ask_delete;
            }
            ui.separator();
            self.messages(ui);
        }
    }

    /// The converter's settings.
    fn settings(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("convert_opts").num_columns(2).show(ui, |ui| {
            ui.label("Vertical scale");
            ui.add(egui::Slider::new(&mut self.convert_opts.vertical_scale, 0.5..=3.0).step_by(0.05));
            ui.end_row();
            ui.label("Smoothing");
            ui.add(egui::Slider::new(&mut self.convert_opts.smoothing, 0.0..=1.0).step_by(0.05));
            ui.end_row();
            ui.label("Coast").on_hover_text(
                "Man-made shore works: piers, jetties, breakwaters, quay fingers, runways built into the water, dock basins and marinas. The site notes say what was removed.",
            );
            egui::ComboBox::from_id_salt("coast_mode").selected_text(self.convert_opts.coast.label()).width(190.0).show_ui(ui, |ui| {
                for m in wi_convert::coast::CoastMode::ALL {
                    ui.selectable_value(&mut self.convert_opts.coast, m, m.label());
                }
            });
            ui.end_row();
        });
        ui.checkbox(&mut self.convert_opts.osm_guide, "Rivers guided by OpenStreetMap").on_hover_text(
            "The rivers are always traced by this tool on the heights. With this on, OpenStreetMap's waterways guide it: which channel across flat ground and through towns, which mapped channels are drains and not rivers. The lines themselves are not stored; the place then carries the credit \"\u{a9} OpenStreetMap contributors\". Off: nothing is asked of OpenStreetMap.",
        );
    }

    /// The questions: delete a place, replace a file, copy old files in.
    fn dialogs(&mut self, ctx: &egui::Context) {
        let window = |title: &str| egui::Window::new(title.to_string()).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]);
        if let Some(p) = self.confirm_delete.clone() {
            window("Delete this place?").show(ctx, |ui| {
                ui.label(RichText::new(file_name(&p)).monospace().strong());
                ui.label("The file is removed from My places for good.\nThe downloaded data stays in the cache, so the place can be made again.");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Delete").color(Color32::from_rgb(255, 120, 100))).clicked() {
                        match places::delete(&self.places_dir, &p) {
                            Ok(()) => {
                                self.info(format!("Deleted {}", p.display()));
                                // What is on screen is no longer a file.
                                if let Some(l) = self.loaded.as_mut().filter(|l| l.file.as_deref() == Some(p.as_path())) {
                                    l.file = None;
                                    l.unsaved = true;
                                }
                            }
                            Err(e) => self.error(format!("delete: {e:#}")),
                        }
                        self.confirm_delete = None;
                        self.refresh_places(ctx);
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_delete = None;
                    }
                });
            });
        }
        if let Some(p) = self.confirm_replace.clone() {
            window("Replace the saved place?").show(ctx, |ui| {
                ui.label(RichText::new(file_name(&p)).monospace().strong());
                ui.label("A place with this name is saved already.");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Replace it").clicked() {
                        self.confirm_replace = None;
                        self.save_to(ctx, p.clone(), true);
                    }
                    if ui.button("Save as new version").clicked() {
                        self.confirm_replace = None;
                        self.save_new_version(ctx);
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_replace = None;
                    }
                });
            });
        }
        if !self.import_offer.is_empty() {
            let mut answer = 0;
            window("Copy your earlier places in?").show(ctx, |ui| {
                ui.label(format!("{} site files made with the earlier version of this tool are in", self.import_offer.len()));
                ui.label(RichText::new(places::old_dir().display().to_string()).monospace());
                ui.label("Tick the ones to copy into My places. The originals stay where they are.");
                note(ui, "Real places are ticked; test and made-up files (fixture, synthetic, test-set names) are not.");
                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    for (f, ticked) in &mut self.import_offer {
                        ui.checkbox(ticked, RichText::new(file_name(f)).size(12.0).monospace());
                    }
                });
                let n = self.import_offer.iter().filter(|(_, t)| *t).count();
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(n > 0, egui::Button::new(RichText::new(format!("Copy the {n} ticked")).strong())).clicked() {
                        answer = 1;
                    }
                    if ui.button("Not now").clicked() {
                        answer = 2;
                    }
                    if ui.button("Don't ask again").clicked() {
                        answer = 3;
                    }
                });
            });
            match answer {
                1 => self.import_old(ctx),
                2 => self.decline_import(false),
                3 => self.decline_import(true),
                _ => {}
            }
        }
    }

    fn right_panel(&self, ui: &mut egui::Ui) {
        let Some(l) = &self.loaded else {
            ui.heading("Site");
            ui.label("No site yet. Pick a place and press Make this place, or open one of My places.");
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
            note(ui, format!("{:.1} km map, far land {:.0} km, {}", site.area.size_m / 1000.0, site.area.far_radius_m / 1000.0, l.source()));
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

/// Show a folder in the file manager.
fn open_folder(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(dir).spawn();
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.tiles.begin_frame(&ctx);
        self.poll_job(&ctx);
        self.poll_scan(&ctx);
        self.poll_probe(&ctx);
        self.maybe_reconvert(&ctx);
        self.run_then(&ctx);
        if let Some(l) = &mut self.loaded {
            l.set_layers(&ctx, self.layers);
        }

        egui::Panel::bottom("credits").resizable(false).show(ui, |ui| self.credits_panel(ui));
        egui::Panel::left("place").default_size(310.0).resizable(true).show(ui, |ui| self.left_panel(ui));
        egui::Panel::right("site").default_size(350.0).resizable(true).show(ui, |ui| self.right_panel(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            // The status line: what is on screen, always.
            let (status, color) = self.status(false);
            ui.horizontal(|ui| {
                ui.label(RichText::new("On screen:").strong());
                ui.label(RichText::new(status).color(color).strong());
            });
            if let Some(note) = self.settings_status() {
                ui.label(RichText::new(note).color(Color32::from_rgb(255, 196, 80)));
            }
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Map, RichText::new("Map").strong());
                ui.add_enabled_ui(self.loaded.is_some(), |ui| {
                    ui.selectable_value(&mut self.tab, Tab::Plan, RichText::new("Plan").strong());
                    ui.selectable_value(&mut self.tab, Tab::View3d, RichText::new("3D").strong());
                });
                if self.tab == Tab::Map {
                    ui.weak("drag to pan · wheel to zoom · click or drag the red square · green: my places · blue: already downloaded");
                }
            });
            match self.tab {
                Tab::Map => {
                    let area = self.area();
                    let mut marks: Vec<map::Mark> = self.cached_areas.iter().map(|a| map::Mark { area: a.clone(), saved: false, label: String::new() }).collect();
                    marks.extend(self.places.iter().map(|p| map::Mark { area: p.area(), saved: true, label: p.label.clone() }));
                    let r = self.map.show(ui, &mut self.tiles, &area, &marks);
                    if let Some((lat, lon)) = r.new_center {
                        self.lat = (lat * 1e5).round() / 1e5;
                        self.lon = (lon * 1e5).round() / 1e5;
                    }
                }
                Tab::Plan => self.plan_tab(ui),
                Tab::View3d => self.view_tab(ui),
            }
        });
        self.dialogs(&ctx);
        self.handle_shot(ui);
    }
}
