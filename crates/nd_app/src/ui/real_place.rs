//! [r25-site] New Game, "Real place": start a city on a site file made by
//! the import tool (`tools/world_import`, `.hfsite`).
//!
//! The player picks a file (the `sites` folder in the game's home, which
//! is where the import app saves "My places"; one more folder from
//! `settings.ron` (`sites_dir`) when set; or any path typed in),
//! sees the place (relief, water, trees) with the 3.6 km starting map drawn
//! on it as a square, drags or nudges the square, and reads the checks
//! (dry land, a dry centre, a way out by land), the climate and the data
//! credits before starting. Places are named by their coordinates only.

use bevy_egui::egui;
use nd_sim::landscape::site_file::Site;
use nd_sim::landscape::site_info::{self, SiteSummary, StartChecks};
use nd_sim::landscape::{SiteStart, LAND_HALF};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{hint, section, GOLD, WARN};

/// Site files live here, in the game's home folder.
pub const SITES_DIR: &str = "sites";
// [r25-site2] The import app saves its places into `sites` in the game's
// home (`%APPDATA%/HEIFUNG_CITY/sites`, `wi_app::places::places_dir`): the
// same folder as `SITES_DIR` for the player's game. No folder of one
// machine is named here; another one can be given in `settings.ron`
// (`sites_dir: Some("D:/my places")`) or in `ND_SITES_DIRS`.
/// More folders to list, separated by `;` (optional).
pub const SITES_ENV: &str = "ND_SITES_DIRS";
/// Side of the site picture, pixels.
const PICTURE: usize = 384;
/// Side it is drawn at, points.
pub const SHOWN: f32 = 400.0;

/// A site file found in a folder.
#[derive(Clone, Debug, PartialEq)]
pub struct SiteFile {
    pub path: PathBuf,
    /// Coordinates and size: "33.792°N 118.380°W, 15.6 km".
    pub label: String,
    pub koppen: String,
    pub folder: String,
}

/// A site file opened for the screen.
#[derive(Clone)]
pub struct Loaded {
    pub path: PathBuf,
    pub bytes: Arc<Vec<u8>>,
    pub site: Arc<Site>,
    /// [r25-site2] The water the game will have on it (derived once).
    pub water: Arc<nd_sim::landscape::site::SiteWater>,
    pub summary: Arc<SiteSummary>,
    pub picture: egui::TextureHandle,
}

/// The Real place half of the New Game draft.
#[derive(Clone)]
pub struct RealPlace {
    files: Arc<Vec<SiteFile>>,
    scanned: bool,
    pub path_text: String,
    pub loaded: Option<Loaded>,
    /// The start square's centre: metres east and north of the site's.
    pub offset: [f32; 2],
    pub vertical_scale: f32,
    checks: Option<Arc<StartChecks>>,
    pub error: Option<String>,
}

impl Default for RealPlace {
    fn default() -> Self {
        Self { files: Arc::default(), scanned: false, path_text: String::new(), loaded: None, offset: [0.0, 0.0], vertical_scale: 1.0, checks: None, error: None }
    }
}

/// The folders site files are listed from: (shown name, path).
pub fn site_folders() -> Vec<(String, PathBuf)> {
    let mut out = vec![("sites".to_string(), PathBuf::from(SITES_DIR))];
    if let Some(more) = super::theme::saved_sites_dir().map(PathBuf::from).filter(|d| d.is_dir()) {
        out.push(("my folder".to_string(), more));
    }
    if let Ok(more) = std::env::var(SITES_ENV) {
        for (k, d) in more.split(';').map(str::trim).filter(|d| !d.is_empty()).enumerate() {
            out.push((format!("folder {}", k + 1), PathBuf::from(d)));
        }
    }
    out
}

/// The site files in `folders`, each read by its header only (fast), by
/// folder then name. Files that are not site files are left out.
pub fn scan(folders: &[(String, PathBuf)]) -> Vec<SiteFile> {
    let mut out = Vec::new();
    for (name, dir) in folders {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("hfsite"))).collect();
        paths.sort();
        for path in paths {
            let Ok(h) = nd_sim::landscape::site_file::read_header(&path) else { continue };
            out.push(SiteFile { label: format!("{}, {:.1} km", h.area.label(), h.area.size_m / 1000.0), koppen: h.climate.koppen_code.clone(), folder: name.clone(), path });
        }
    }
    out
}

/// The picture of a site with nothing drawn on it.
fn picture(ctx: &egui::Context, site: &Site, water: &nd_sim::landscape::site::SiteWater) -> egui::TextureHandle {
    let rgba = site_info::preview_rgba_with(site, water, PICTURE);
    ctx.load_texture("new_game_site", egui::ColorImage::from_rgba_unmultiplied([PICTURE, PICTURE], &rgba), egui::TextureOptions::LINEAR)
}

impl RealPlace {
    /// Open the site file at `path`: read, check, summarise and draw it.
    /// The start square goes to the site's centre, or the nearest spot to
    /// it that passes the checks.
    pub fn open(&mut self, ctx: &egui::Context, path: &Path) {
        self.error = None;
        let read = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display())).and_then(|bytes| {
            let site = Site::from_bytes(&bytes).map_err(|e| format!("{} is not a usable site file: {e:#}", path.display()))?;
            let fp = nd_sim::landscape::site_file::parse_header(&bytes).map(|h| h.0.fingerprint).unwrap_or_default();
            // [r25-site2] The game's own water, derived once: the picture
            // and the checks show what the city will get.
            let water = nd_sim::landscape::site::SiteWater::of(&site);
            let summary = site_info::summary_with(&site, &water, &fp)?;
            Ok((bytes, site, water, summary))
        });
        match read {
            Ok((bytes, site, water, summary)) => {
                let tex = picture(ctx, &site, &water);
                self.path_text = path.display().to_string();
                self.offset = site_info::best_start_with(&site, &water, [0.0, 0.0]).unwrap_or([0.0, 0.0]);
                self.checks = None;
                self.loaded = Some(Loaded { path: path.to_path_buf(), bytes: Arc::new(bytes), site: Arc::new(site), water: Arc::new(water), summary: Arc::new(summary), picture: tex });
            }
            Err(e) => {
                self.loaded = None;
                self.checks = None;
                self.error = Some(e);
            }
        }
    }

    /// The checks of the start square where it is now.
    pub fn checks(&mut self) -> Option<Arc<StartChecks>> {
        let l = self.loaded.as_ref()?;
        if self.checks.as_ref().is_none_or(|c| c.offset != self.offset) {
            self.offset = site_info::snap_offset(&l.site, self.offset);
            self.checks = Some(Arc::new(site_info::start_checks_with(&l.site, &l.water, self.offset)));
        }
        self.checks.clone()
    }

    /// A site is open and its start square passes the checks.
    pub fn ready(&mut self) -> bool {
        self.checks().is_some_and(|c| c.ok())
    }

    /// What `Start` needs: the file's bytes and where to start.
    pub fn start(&self, seed: u64) -> Option<(Arc<Vec<u8>>, SiteStart)> {
        let l = self.loaded.as_ref()?;
        Some((l.bytes.clone(), SiteStart { offset: self.offset, vertical_scale: self.vertical_scale, seed, highway: true }))
    }

    /// One line for the review step.
    pub fn review(&self) -> Option<String> {
        let l = self.loaded.as_ref()?;
        Some(format!("{} ({:.1} km site), start {:.0} m east, {:.0} m north of its centre", l.summary.label, l.summary.size_m / 1000.0, self.offset[0], self.offset[1]))
    }
}

/// The left column of step 1: the file list, the path box, the start
/// square's place, the checks, the climate and the credits.
pub fn pick_ui(ui: &mut egui::Ui, rp: &mut RealPlace) {
    hint(ui, "A real place, made by the import tool from open data: its ground, water, tree cover and climate. The city is yours to build: no real roads or buildings, and places go by their coordinates.");
    section(ui, "SITE FILE");
    if !rp.scanned {
        rp.files = Arc::new(scan(&site_folders()));
        rp.scanned = true;
    }
    let mut open: Option<PathBuf> = None;
    let files = rp.files.clone();
    if files.is_empty() {
        hint(ui, &format!("No site files found. The import tool (tools/world_import) writes them; copy one into the \"{SITES_DIR}\" folder of the game's home, or type its path below."));
    }
    egui::ScrollArea::vertical().id_salt("site_files").max_height(132.0).show(ui, |ui| {
        let mut folder = "";
        for f in files.iter() {
            if f.folder != folder {
                folder = &f.folder;
                ui.label(egui::RichText::new(folder).small().weak());
            }
            let on = rp.loaded.as_ref().is_some_and(|l| l.path == f.path);
            if ui.selectable_label(on, format!("{}  ·  {}", f.label, f.koppen)).on_hover_text(f.path.display().to_string()).clicked() && !on {
                open = Some(f.path.clone());
            }
        }
    });
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut rp.path_text).desired_width(170.0).hint_text("path to a .hfsite file"));
        if ui.small_button("Open").clicked() && !rp.path_text.trim().is_empty() {
            open = Some(PathBuf::from(rp.path_text.trim().trim_matches('"')));
        }
        if ui.small_button("⟳").on_hover_text("look for site files again").clicked() {
            rp.scanned = false;
        }
    });
    if let Some(path) = open {
        rp.open(ui.ctx(), &path);
    }
    if let Some(e) = &rp.error {
        ui.colored_label(WARN, e);
    }
    let Some(l) = rp.loaded.clone() else { return };
    let s = &l.summary;
    ui.label(egui::RichText::new(&s.label).color(GOLD).strong());
    hint(ui, &format!("{:.1} km across; {:.0}% dry land, {:.0} to {:.0} m; land can be bought out to the site's edge (ring {}).", s.size_m / 1000.0, s.land_share * 100.0, s.height_range.0, s.height_range.1, s.rings));

    section(ui, "STARTING MAP (3.6 KM)");
    hint(ui, "Drag the square on the picture, or nudge it here.");
    let room = s.room_m;
    ui.horizontal(|ui| {
        let step = if ui.input(|i| i.modifiers.shift) { 500.0 } else { 100.0 };
        for (label, d, tip) in [("◀", [-1.0, 0.0], "west"), ("▶", [1.0, 0.0], "east"), ("▲", [0.0, 1.0], "north"), ("▼", [0.0, -1.0], "south")] {
            if ui.small_button(label).on_hover_text(format!("{step:.0} m {tip} (Shift: 500 m)")).clicked() {
                rp.offset = [rp.offset[0] + d[0] * step, rp.offset[1] + d[1] * step];
            }
        }
        if ui.small_button("Centre").clicked() {
            rp.offset = [0.0, 0.0];
        }
        if ui.small_button("Find a good start").on_hover_text("the nearest square that passes the checks, with a way out by land on two sides if there is one").clicked() {
            match site_info::best_start_with(&l.site, &l.water, rp.offset) {
                Some(o) => rp.offset = o,
                None => rp.error = Some("no 3.6 km square of this site passes the checks".into()),
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("east");
        ui.add_enabled(room > 0.0, egui::DragValue::new(&mut rp.offset[0]).speed(10.0).range(-room..=room).suffix(" m"));
        ui.label("north");
        ui.add_enabled(room > 0.0, egui::DragValue::new(&mut rp.offset[1]).speed(10.0).range(-room..=room).suffix(" m"));
    });
    ui.add(egui::Slider::new(&mut rp.vertical_scale, 0.25..=3.0).text("height scale")).on_hover_text("1 is the true height. Lower flattens steep places; what is water does not change.");

    if let Some(c) = rp.checks() {
        section(ui, "CHECKS");
        let mark = |ui: &mut egui::Ui, ok: bool, text: String| {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(if ok { "✔" } else { "✖" }).color(if ok { super::theme::GOOD } else { WARN }));
                ui.label(egui::RichText::new(text).small());
            });
        };
        mark(ui, c.dry_share >= site_info::MIN_DRY_SHARE, format!("dry land: {:.0}% of the starting map (needs {:.0}%)", c.dry_share * 100.0, site_info::MIN_DRY_SHARE * 100.0));
        mark(ui, c.dry_centre, "a dry centre".to_string());
        mark(
            ui,
            c.sides_by_land >= 2,
            match c.sides_by_land {
                0 => "no way out by land (an island): no highway or railway".to_string(),
                1 => "one way out by land: no highway or railway yet".to_string(),
                n => format!("connects to elsewhere by land on {n} sides: a highway and a railway are laid"),
            },
        );
        ui.label(egui::RichText::new(format!("ground {:.0} to {:.0} m; {:.0}% steeper than 1 in 5{}", c.height_range.0, c.height_range.1, c.steep_share * 100.0, if c.sea { "; open sea in reach (ships)" } else { "; no sea in reach" })).small().weak());
        for p in &c.problems {
            ui.colored_label(WARN, p);
        }
        for w in &c.warnings {
            ui.label(egui::RichText::new(w).small().color(super::theme::AMBER));
        }
    }

    section(ui, "CLIMATE");
    for line in &s.climate_lines {
        ui.label(egui::RichText::new(line).small());
    }
    section(ui, "LAND COVER");
    let cover: Vec<String> = s.cover.iter().take(6).map(|(c, share)| format!("{} {:.0}%", c.label(), share * 100.0)).collect();
    ui.label(egui::RichText::new(format!("{}. Tree cover {:.0}% of the land.", cover.join(", "), s.tree_cover * 100.0)).small());
    ui.label(
        egui::RichText::new(format!("{} lakes and {} rivers; {} lakes too high above the sea and {} seasonal rivers stay dry (all water is at sea level for now).", s.lakes.0, s.rivers.0 - s.rivers.1, s.lakes.1, s.rivers.1))
            .small()
            .weak(),
    );
    egui::CollapsingHeader::new(egui::RichText::new("DATA CREDITS").small().color(GOLD)).default_open(true).show(ui, |ui| {
        super::credits::site_credits(ui, &s.credits);
    });
}

/// The right column: the site's picture with the start square, which a
/// click or drag on the picture moves.
pub fn picture_ui(ui: &mut egui::Ui, rp: &mut RealPlace) {
    let Some(l) = rp.loaded.clone() else {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(SHOWN, SHOWN), egui::Sense::hover());
        ui.painter().rect_filled(rect, 4.0, egui::Color32::from_gray(26));
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "pick a site file", egui::FontId::proportional(14.0), egui::Color32::from_gray(140));
        return;
    };
    let size = l.summary.size_m;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(SHOWN, SHOWN), egui::Sense::click_and_drag());
    ui.painter().image(l.picture.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    // Picture point of a site point (east, north of the centre): north up.
    let to_px = |e: f32, n: f32| egui::pos2(rect.left() + (e / size + 0.5) * rect.width(), rect.top() + (0.5 - n / size) * rect.height());
    if resp.dragged() || resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let e = ((p.x - rect.left()) / rect.width() - 0.5) * size;
            let n = (0.5 - (p.y - rect.top()) / rect.height()) * size;
            rp.offset = site_info::snap_offset(&l.site, [e, n]);
        }
    }
    let ok = rp.checks().is_none_or(|c| c.ok());
    let (e, n) = (rp.offset[0], rp.offset[1]);
    let sq = egui::Rect::from_two_pos(to_px(e - LAND_HALF, n + LAND_HALF), to_px(e + LAND_HALF, n - LAND_HALF));
    let colour = if ok { GOLD } else { WARN };
    ui.painter().rect_stroke(sq, 0.0, egui::Stroke::new(3.5, egui::Color32::from_black_alpha(160)), egui::StrokeKind::Middle);
    ui.painter().rect_stroke(sq, 0.0, egui::Stroke::new(1.8, colour), egui::StrokeKind::Middle);
    ui.painter().circle_filled(sq.center(), 2.5, colour);
    // North and a scale bar.
    let bar_m = if size > 12_000.0 { 2000.0 } else { 1000.0 };
    let (a, b) = (egui::pos2(rect.left() + 10.0, rect.bottom() - 12.0), egui::pos2(rect.left() + 10.0 + bar_m / size * rect.width(), rect.bottom() - 12.0));
    ui.painter().line_segment([a, b], egui::Stroke::new(3.0, egui::Color32::from_black_alpha(190)));
    ui.painter().line_segment([a, b], egui::Stroke::new(1.5, egui::Color32::WHITE));
    ui.painter().text(egui::pos2(b.x + 5.0, b.y), egui::Align2::LEFT_CENTER, format!("{:.0} km", bar_m / 1000.0), egui::FontId::proportional(11.0), egui::Color32::WHITE);
    ui.painter().text(egui::pos2(rect.right() - 12.0, rect.top() + 12.0), egui::Align2::CENTER_CENTER, "N ▲", egui::FontId::proportional(12.0), egui::Color32::WHITE);
    hint(ui, &format!("{} · the square is the 3.6 km starting map; the rest of the picture can be bought tile by tile later. Blue: water kept at sea level. Pale: lakes and streams too high above the sea (dry for now).", l.summary.label));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nd_real_place_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// The file list reads site files by their header, names them by
    /// coordinates and size, and skips what is not a site file.
    #[test]
    fn the_site_list_names_files_by_coordinates_and_skips_others() {
        let d = temp_dir("scan");
        let site = nd_sim::landscape::site_file::example_site(3600.0);
        site.write_file(d.join("b_place.hfsite")).unwrap();
        site.write_file(d.join("a_place.hfsite")).unwrap();
        std::fs::write(d.join("broken.hfsite"), b"not a site").unwrap();
        std::fs::write(d.join("notes.txt"), b"hello").unwrap();
        let found = scan(&[("mine".to_string(), d.clone()), ("missing".to_string(), d.join("nope"))]);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].path.ends_with("a_place.hfsite") && found[1].path.ends_with("b_place.hfsite"));
        assert_eq!(found[0].folder, "mine");
        assert!(found[0].label.contains('°') && found[0].label.ends_with("3.6 km"), "{}", found[0].label);
        assert!(!found[0].label.chars().any(|c| c.is_alphabetic() && !"NSEWkm".contains(c)), "coordinates only: {}", found[0].label);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// "Find a good start" lands on a square that passes the checks, and
    /// stays put when the square already does.
    #[test]
    fn a_good_start_is_found_on_the_example_site() {
        let site = nd_sim::landscape::site_file::example_site(10800.0);
        let o = site_info::best_start(&site, [0.0, 0.0]).expect("the example site has a dry square");
        let c = site_info::start_checks(&site, o);
        assert!(c.ok(), "{c:?}");
        // From a corner that is all sea (the example's coast is to the
        // south) the search still finds dry land.
        let south = site_info::best_start(&site, [0.0, -3600.0]).expect("a start near the south coast");
        assert!(site_info::start_checks(&site, south).ok());
    }
}
