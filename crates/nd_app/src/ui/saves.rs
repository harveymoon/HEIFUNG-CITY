//! The Saves window, the city name row, the save settings and the
//! autosave system: the UI over the save storage in `crate::saves` (named
//! saves, quick save slots, autosaves, rescue saves; see there).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bevy::prelude::*;
use bevy_egui::egui;
use nd_sim::SimEvent;

use super::{hint, section, UiFlags, GOLD, IVORY, WARN};
use crate::saves::*;
use crate::sim::Sim;

/// [identity] A game's history entries, newest first, each with its file time.
pub type HistoryList = std::sync::Arc<Vec<(super::history::Entry, Option<SystemTime>)>>;

#[derive(Resource)]
pub struct Saves {
    slots: Vec<Slot>,
    /// The directory listing is stale: rescan before showing it.
    dirty: bool,
    /// A load the player clicked that still needs confirming.
    pending_load: Option<PathBuf>,
    /// The autosave being written on a worker thread: the day and how long
    /// the write took, or why it failed.
    autosave: Option<std::thread::JoinHandle<Result<(u64, f64, bool), String>>>,
    /// [saves] The quick save being written on a worker thread: the
    /// message to show when it is done.
    quick: Option<std::thread::JoinHandle<Result<String, String>>>,
    /// [r38-load] The save being read on a worker thread ([`start_load`]).
    loading: Option<Loading>,
    /// [r38-load] How the last load ended (its message), until the remote
    /// API has answered with it.
    pub load_result: Option<Result<String, String>>,
    /// Pictures to render (PNG paths); `render/thumbs.rs` takes them.
    shots: Vec<PathBuf>,
    /// [saves] Pictures that are copies of another being rendered (the
    /// autosave's is its history entry's): (rendered, copy), copied when the
    /// rendered one is written, so the city is filmed once, not twice.
    picture_copies: Vec<(PathBuf, PathBuf)>,
    /// Pictures loaded as egui textures, by path, with the file time they
    /// were read at.
    pictures: HashMap<PathBuf, (Option<SystemTime>, egui::TextureHandle)>,
    /// When each picture's file was last looked at, as a [`disk_generation`],
    /// and whether it had one: the lists ask every frame, the disk is asked
    /// again only after the game wrote to the folder.
    pictures_checked: HashMap<PathBuf, (u64, bool)>,
    /// Pictures asked for and not yet seen on disk newer than the asking
    /// (the renderer writes them a few frames later): looked at every frame
    /// until they land.
    pictures_due: HashMap<PathBuf, SystemTime>,
    /// [identity] The game history listing (`history::list`) with each
    /// entry's file time, for the game id and [`disk_generation`] it was
    /// read at; the Game history window shows it every frame.
    history: Option<(u64, String, HistoryList)>,
    /// [title] Every game with its saves and history ([`games`]), as of
    /// the [`disk_generation`] it was read at.
    games: Option<(u64, std::sync::Arc<Vec<Game>>)>,
    /// The name typed into "Save as".
    pub name: String,
    /// The title screen is up (at startup unless `ND_TITLE=0`).
    pub title: bool,
    /// [identity] Open (true) or close the Game history window on the next
    /// UI pass (the remote API's `window {name: "history"}`).
    pub history_requested: Option<bool>,
    /// [identity] The name typed on the title screen for "Play this map".
    pub new_city_name: String,
    /// [r23-saves] When the last autosave (daily or timed) started, and the
    /// city as it was then (generation, tick, writes): the timed one waits
    /// for something new.
    last_auto: Option<std::time::Instant>,
    auto_mark: (u64, u64, u64),
    /// [r23-saves] The city a quick save being written holds (generation,
    /// tick, writes): marked saved when the write lands.
    quick_mark: Option<(u64, u64, u64)>,
    /// [r23-saves] A quit waiting for the save's picture since then.
    pub quit_wait: Option<std::time::Instant>,
}

impl Default for Saves {
    fn default() -> Self {
        // [r25-site] Started on a site file: straight into it.
        let title = !std::env::var("ND_TITLE").is_ok_and(|v| v == "0") && crate::sim::site_switch().is_none();
        Self { slots: Vec::new(), dirty: true, pending_load: None, autosave: None, quick: None, loading: None, load_result: None, shots: Vec::new(), picture_copies: Vec::new(), pictures: HashMap::new(), pictures_checked: HashMap::new(), pictures_due: HashMap::new(), history: None, games: None, name: String::new(), title, history_requested: None, new_city_name: String::new(), last_auto: None, auto_mark: (u64::MAX, 0, 0), quick_mark: None, quit_wait: None }
    }
}

impl Saves {
    /// The directory changed (a save, a picture, the remote API): rescan
    /// before the lists show it again.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        disk_changed();
    }

    /// Ask for a save's picture: rendered offscreen and written a few frames
    /// later (`render/thumbs.rs`).
    fn want_picture(&mut self, png: PathBuf) {
        self.pictures_due.insert(png.clone(), SystemTime::now());
        self.shots.push(png);
    }

    /// [identity] Every entry of a game's history, newest first, with the
    /// entry's file time: read from disk once per [`disk_generation`] (and
    /// after [`Self::forget_history`]), not every frame.
    pub fn history(&mut self, game_id: &str) -> HistoryList {
        let gen = disk_generation();
        if !self.history.as_ref().is_some_and(|(g, id, _)| *g == gen && id == game_id) {
            let entries = super::history::list(Path::new(DIR), game_id).into_iter().map(|e| {
                let modified = std::fs::metadata(&e.path).and_then(|m| m.modified()).ok();
                (e, modified)
            });
            self.history = Some((gen, game_id.to_string(), std::sync::Arc::new(entries.collect())));
        }
        self.history.as_ref().map_or_else(Default::default, |(_, _, v)| v.clone())
    }

    /// [title] Every game, newest first, with its save states (the saves
    /// folder and every game's history): read once per [`disk_generation`].
    pub fn games(&mut self) -> std::sync::Arc<Vec<Game>> {
        let gen = disk_generation();
        if self.dirty || !self.games.as_ref().is_some_and(|(g, _)| *g == gen) {
            let history = scan_history(Path::new(DIR));
            let games = games(self.slots(), &history);
            self.games = Some((gen, std::sync::Arc::new(games)));
        }
        self.games.as_ref().map_or_else(Default::default, |(_, v)| v.clone())
    }

    /// [r23-saves] A save's picture asked for in the last 10 s that is not
    /// on disk yet (a quit waits a moment for it).
    pub fn pictures_pending(&self) -> bool {
        !self.shots.is_empty()
            || self.pictures_due.iter().any(|(p, asked)| {
                asked.elapsed().is_ok_and(|e| e.as_secs() < 10) && std::fs::metadata(p).and_then(|m| m.modified()).map_or(true, |m| m < *asked)
            })
    }

    /// [r23-saves] Wait for an autosave or quick save still being written
    /// (before quitting: the process ending would cut it off).
    pub fn wait_for_writers(&mut self) {
        if let Some(j) = self.autosave.take() {
            let _ = j.join();
        }
        if let Some(j) = self.quick.take() {
            let _ = j.join();
        }
    }

    /// [identity] Drop the cached history listing: the next look reads the
    /// folder again (the window does this while closed, so it opens fresh).
    pub fn forget_history(&mut self) {
        self.history = None;
    }

    /// [saves] Ask for `copy` to be `png`'s picture once that is rendered.
    fn want_picture_copy(&mut self, png: PathBuf, copy: PathBuf) {
        self.pictures_due.insert(copy.clone(), SystemTime::now());
        self.picture_copies.retain(|(_, c)| *c != copy);
        self.picture_copies.push((png, copy));
    }

    /// [saves] The copies waiting for `rendered` (written now): taken.
    pub fn take_picture_copies(&mut self, rendered: &Path) -> Vec<PathBuf> {
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.picture_copies).into_iter().partition(|(r, _)| r == rendered);
        self.picture_copies = rest;
        mine.into_iter().map(|(_, c)| c).collect()
    }

    /// The pictures asked for since the last call.
    pub fn take_shots(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.shots)
    }

    /// Every save, newest first (rescanning if stale).
    pub fn slots(&mut self) -> &[Slot] {
        if self.dirty {
            self.dirty = false;
            self.slots = scan();
        }
        &self.slots
    }

    /// The picture of a save as an egui texture, loaded once per file time.
    /// The file is looked at again only after the game wrote to the saves
    /// folder ([`disk_generation`]), or every frame while a picture asked
    /// for has not landed yet.
    pub fn picture(&mut self, ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
        let gen = disk_generation();
        if !self.pictures_due.contains_key(path) {
            if let Some(&(checked, found)) = self.pictures_checked.get(path) {
                if checked == gen {
                    return if found { self.pictures.get(path).map(|(_, tex)| tex.clone()) } else { None };
                }
            }
        }
        let tex = self.load_picture(ctx, path);
        self.pictures_checked.insert(path.to_path_buf(), (gen, tex.is_some()));
        tex
    }

    /// [`Self::picture`] from disk: the file's time, and the texture again
    /// when it changed.
    fn load_picture(&mut self, ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
        let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
        if self.pictures_due.get(path).is_some_and(|asked| mtime >= *asked) {
            self.pictures_due.remove(path);
        }
        let mtime = Some(mtime);
        if let Some((t, tex)) = self.pictures.get(path) {
            if *t == mtime {
                return Some(tex.clone());
            }
        }
        let image = load_png(path)?;
        let tex = ctx.load_texture(format!("save_picture:{}", path.display()), image, egui::TextureOptions::LINEAR);
        self.pictures.insert(path.to_path_buf(), (mtime, tex.clone()));
        Some(tex)
    }

    /// Delete the oldest dated slots beyond `SLOTS_KEPT`.
    fn prune(&self) {
        prune_slots();
    }
}

/// Write `path` (a .ron save), its sidecar, and ask for its picture.
fn write_save(sim: &mut Sim, saves: &mut Saves, path: &Path, name: &str) -> Result<(), String> {
    crate::saves::write(sim, path, name)?;
    saves.want_picture(path.with_extension("png"));
    saves.mark_dirty();
    Ok(())
}

/// Save the city under a name: `saves/<file_stem(name)>.ron`, its sidecar
/// and picture. Returns the save's path.
pub fn save_as(sim: &mut Sim, saves: &mut Saves, flags: &mut UiFlags, name: &str) -> Result<PathBuf, String> {
    let name = if name.trim().is_empty() { "City".to_string() } else { name.trim().to_string() };
    let path = PathBuf::from(DIR).join(format!("{}.ron", file_stem(&name)));
    match write_save(sim, saves, &path, &name) {
        Ok(()) => {
            flags.message = format!("saved \"{name}\" ({})", path.display());
            Ok(path)
        }
        Err(e) => {
            flags.message = format!("save failed: {e}");
            Err(e)
        }
    }
}

/// Write the latest slot and a dated copy of it.
pub fn save_now(sim: &mut Sim, saves: &mut Saves, flags: &mut UiFlags) {
    saves.mark_dirty();
    flags.message = match write_save(sim, saves, Path::new(LATEST), "") {
        Ok(()) => {
            let slot = format!("{DIR}/city-{:012}-day{}.ron", now_unix(), sim.world.clock.day() + 1);
            match std::fs::copy(LATEST, &slot) {
                Ok(_) => {
                    let _ = std::fs::copy(meta_path(Path::new(LATEST)), meta_path(Path::new(&slot)));
                    saves.prune();
                    format!("saved {LATEST} and slot {}", slot_label(Path::new(&slot)))
                }
                Err(e) => format!("saved {LATEST}; slot copy failed: {e}"),
            }
        }
        Err(e) => format!("save failed: {e}"),
    };
}

/// [saves] Quick save without stopping the game: the frame pays for a copy
/// of the world (about 90 ms for 17,000 people); the latest slot, its dated
/// copy and their sidecars are written on a worker thread, and the message
/// comes when they are on disk (`autosave` looks in every frame). The Saves
/// window's button; the remote API's `save` stays [`save_now`], done when
/// it answers. A second press while one is writing waits for it.
pub fn save_now_in_background(sim: &mut Sim, saves: &mut Saves, flags: &mut UiFlags) {
    if saves.quick.is_some() {
        flags.message = "still writing the last quick save".into();
        return;
    }
    if !sim.world.identity.has_id() {
        ensure_game_id(&mut sim.world);
    }
    // [r7-sim-thread] Shared, not copied: the screen's city is only ever
    // replaced, never written while the save holds it (an edit copies).
    let world = sim.world.share();
    // [r23-saves] Counted as saved only once it is on disk (`autosave`
    // looks): a failed write keeps the quit question.
    saves.quick_mark = Some((sim.generation, sim.world.clock.tick, sim.world.stats_edits()));
    let meta = serde_json::to_string_pretty(&meta_of(sim, "")).ok();
    let slot = format!("{DIR}/city-{:012}-day{}.ron", now_unix(), sim.world.clock.day() + 1);
    let job = std::thread::Builder::new().name("nd-quicksave".into()).spawn(move || {
        nd_sim::par::set_caught(true);
        crate::sim::save_world(&world, Path::new(LATEST))?;
        drop(world);
        if let Some(text) = &meta {
            let _ = std::fs::write(meta_path(Path::new(LATEST)), text);
        }
        crate::sim::copy_atomic(Path::new(LATEST), Path::new(&slot)).map_err(|e| format!("saved {LATEST}; slot copy failed: {e}"))?;
        if let Some(text) = &meta {
            let _ = std::fs::write(meta_path(Path::new(&slot)), text);
        }
        prune_slots();
        Ok(format!("saved {LATEST} and slot {}", slot_label(Path::new(&slot))))
    });
    match job {
        Ok(j) => {
            saves.quick = Some(j);
            flags.message = "saving…".into();
            saves.want_picture(Path::new(LATEST).with_extension("png"));
        }
        Err(e) => flags.message = format!("save failed: {e}"),
    }
}

/// [r38-load] A save being read on a worker thread, under the loading card
/// (`load_card`), the running city held still.
struct Loading {
    path: PathBuf,
    /// Going back to a moment of the game's history: its day, if listed.
    revert: Option<Option<u64>>,
    job: std::thread::JoinHandle<Result<nd_sim::World, String>>,
}

impl Saves {
    /// [r38-load] A save is being read.
    pub fn loading(&self) -> bool {
        self.loading.is_some()
    }
}

/// [r38-load] Start loading a save: read, parsed and set up on a worker
/// thread (2-3 s for a big city, which used to freeze the window), then put
/// on screen by [`finish_load`]. The caller has asked first. `revert`: the
/// save is a moment of the running game's history. An error (one already
/// loading) also goes in `flags.message`.
pub fn start_load(path: &Path, revert: bool, sim: &Sim, saves: &mut Saves, flags: &mut UiFlags) -> Result<(), String> {
    let started = if saves.loading.is_some() {
        Err("a save is being loaded already".to_string())
    } else if let Err(e) = crate::memory::room_for("this city", crate::memory::need_of_save(path)) {
        Err(format!("load failed: {e}"))
    } else {
        saves.load_result = None;
        let revert = revert.then(|| revert_day(path, sim));
        let p = path.to_path_buf();
        // (A deep stack: the parser goes down the save's nesting.)
        let job = std::thread::Builder::new().name("nd-load".into()).stack_size(64 << 20).spawn(move || {
            nd_sim::par::set_caught(true);
            crate::sim::read_city(&p)
        });
        job.map(|job| saves.loading = Some(Loading { path: path.to_path_buf(), revert, job })).map_err(|e| format!("load failed: {e}"))
    };
    if let Err(e) = &started {
        flags.message = e.clone();
    }
    started
}

/// [r38-load] Put the city read by [`start_load`] on screen once it is in.
/// A failed load leaves everything as it was, the title screen too, with
/// the message saying why.
pub fn finish_load(mut sim: ResMut<Sim>, mut saves: ResMut<Saves>, mut flags: ResMut<UiFlags>) {
    if !saves.loading.as_ref().is_some_and(|l| l.job.is_finished()) {
        return;
    }
    let l = saves.loading.take().expect("checked above");
    let read = l.job.join().unwrap_or_else(|_| Err("the loading thread panicked".into()));
    let result = take_in(&l.path, read, l.revert, &mut sim, &mut flags);
    if result.is_ok() {
        saves.title = false;
        saves.mark_dirty();
    }
    saves.load_result = Some(result);
}

/// The day of the history entry `path` of the running game, if listed.
fn revert_day(path: &Path, sim: &Sim) -> Option<u64> {
    super::history::list(Path::new(DIR), &sim.world.identity.game_id).into_iter().find(|e| e.path == path).map(|e| e.meta.day)
}

/// Replace the city with one read from `path` ([`crate::saves::take_in`]);
/// the message (or why the read failed) also goes in `flags.message`.
/// [identity] `revert`: back to a moment of the game's history, of the day
/// given.
fn take_in(path: &Path, read: Result<nd_sim::World, String>, revert: Option<Option<u64>>, sim: &mut Sim, flags: &mut UiFlags) -> Result<String, String> {
    // [r39-crash] A panic here is this load failing, not the game (off the
    // remote API's own containment since loads wait for a thread).
    let result = read.and_then(|w| crate::crash::contain_logged("putting a loaded city on screen", || crate::saves::take_in(path, w, sim)).map_err(|m| format!("the city could not be put on screen ({m}); details in saves/crash.log"))).map_err(|e| format!("load failed: {e}"));
    // [r30-roads] (PT31-29) Each road kept as built across rings goes in
    // the Alerts window with its place (the message lists the first few);
    // the toast's Zoom to goes to the first.
    if result.is_ok() {
        let kept = sim.world.load_report.as_ref().map(|r| r.ring_kept.clone()).unwrap_or_default();
        let tick = sim.world.clock.tick;
        for k in &kept {
            super::alerts::push(&mut flags.log, super::alerts::Logged { text: k.line(), tick, at: Some(Vec2::new(k.drawn.x, k.drawn.y)), street: None });
        }
        flags.message_at = kept.first().map(|k| Vec2::new(k.drawn.x, k.drawn.y));
    }
    let result = result.map(|m| match revert {
        Some(Some(d)) => format!("reverted to day {d} (paused)"),
        Some(None) => format!("reverted to {} (paused)", path.display()),
        None => m,
    });
    flags.message = match &result {
        Ok(m) | Err(m) => m.clone(),
    };
    result
}

/// [identity] Save the city now into its game history with a name for the
/// moment ([`crate::saves::mark`]) and ask for its picture.
pub fn mark_now(sim: &mut Sim, saves: &mut Saves, label: &str) -> Result<PathBuf, String> {
    let path = crate::saves::mark(sim, label)?;
    saves.want_picture(path.with_extension("png"));
    saves.mark_dirty();
    Ok(path)
}

/// [identity] The city's name with a Rename control: shown at the top of
/// the City and Saves windows.
pub fn city_name_row(ui: &mut egui::Ui, sim: &mut Sim, flags: &mut UiFlags) {
    let id = egui::Id::new("city_rename");
    let mut editing: Option<String> = ui.ctx().data(|d| d.get_temp(id));
    ui.horizontal(|ui| match editing.as_mut() {
        Some(text) => {
            let r = ui.add(egui::TextEdit::singleline(text).desired_width(180.0).hint_text("name your city"));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.small_button("OK").clicked() || enter {
                let kept = rename_city(&mut sim.world, text);
                flags.message = format!("the city is now called {}", if kept.is_empty() { nd_sim::identity::UNNAMED } else { &kept });
                editing = None;
            } else if ui.small_button("Cancel").clicked() {
                editing = None;
            }
        }
        None => {
            ui.label(egui::RichText::new(sim.world.identity.display_name()).color(GOLD).strong().font(crate::ui::theme::lead()));
            if ui.small_button("Rename").on_hover_text("Change the city's name; saves from now on carry it").clicked() {
                editing = Some(sim.world.identity.name.clone());
            }
        }
    });
    ui.ctx().data_mut(|d| match &editing {
        Some(t) => {
            d.insert_temp(id, t.clone());
        }
        None => {
            d.remove::<String>(id);
        }
    });
}

/// A PNG as an egui image.
fn load_png(path: &Path) -> Option<egui::ColorImage> {
    use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
    let bytes = std::fs::read(path).ok()?;
    let img = Image::from_buffer(&bytes, ImageType::Extension("png"), CompressedImageFormats::NONE, true, ImageSampler::Default, bevy::asset::RenderAssetUsages::MAIN_WORLD).ok()?;
    let rgba = img.try_into_dynamic().ok()?.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

/// How long ago, in words.
pub fn age(modified: Option<SystemTime>) -> String {
    super::fmt::age_since(modified, SystemTime::now())
}

/// The body of the Saves window: save as a name, quick save, the list with
/// pictures, the load confirmation.
pub fn panel(ui: &mut egui::Ui, sim: &mut Sim, saves: &mut Saves, flags: &mut UiFlags) {
    section(ui, "CITY");
    city_name_row(ui, sim, flags);
    if ui.button("Game history…").on_hover_text("This game's autosaves: mark key moments, revert to an earlier day").clicked() {
        saves.history_requested = Some(true);
    }
    section(ui, "SAVE AS");
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut saves.name).desired_width(170.0).hint_text("name your city"));
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (ui.button(egui::RichText::new("Save").strong()).on_hover_text("Writes saves/<name>.ron with a map picture; the title screen lists it").clicked() || enter) && !saves.name.trim().is_empty() {
            let name = saves.name.clone();
            let _ = save_as(sim, saves, flags, &name);
        }
    });
    if !saves.name.trim().is_empty() {
        let stem = file_stem(&saves.name);
        let exists = Path::new(DIR).join(format!("{stem}.ron")).exists();
        hint(ui, &format!("→ saves/{stem}.ron{}", if exists { " (replaces the save of that name)" } else { "" }));
    }
    ui.horizontal(|ui| {
        if ui.button("Quick save").on_hover_text(format!("Writes {LATEST} and a dated slot; the newest {SLOTS_KEPT} slots are kept")).clicked() {
            save_now_in_background(sim, saves, flags);
        }
        if ui.small_button("refresh list").clicked() {
            saves.mark_dirty();
        }
        if ui.small_button("title screen").on_hover_text("Back to the list of saved games").clicked() {
            saves.title = true;
        }
    });
    let s = save_settings();
    hint(ui, &if s.autosave_minutes > 0.0 { format!("autosave at the start of each day and every {} min of play or building → {AUTOSAVE}", s.autosave_minutes) } else { format!("autosave at the start of each day → {AUTOSAVE}") });

    if let Some(pending) = saves.pending_load.clone() {
        // Confirmation: a running city would be thrown away.
        let label = saves.slots().iter().find(|s| s.path == pending).map_or_else(|| slot_label(&pending), |s| s.label.clone());
        ui.label(egui::RichText::new(format!("Load {label}? The running city (day {}, {}) is lost unless saved.", sim.world.clock.day() + 1, sim.world.clock.format_hhmm())).color(WARN));
        ui.horizontal(|ui| {
            if ui.button("Load it").clicked() {
                let _ = start_load(&pending, false, sim, saves, flags);
                saves.pending_load = None;
            }
            if ui.button("Cancel").clicked() {
                saves.pending_load = None;
            }
        });
        return;
    }

    section(ui, "SAVED GAMES");
    if saves.slots().is_empty() {
        hint(ui, "No saves yet.");
    }
    let mut load: Option<PathBuf> = None;
    let groups = group_by_city(saves.slots());
    let rows: Vec<(PathBuf, String, SlotKind, String, Option<SystemTime>, Option<PathBuf>)> = saves.slots().iter().map(|s| (s.path.clone(), s.label.clone(), s.kind, s.figures(), s.modified, s.picture.clone())).collect();
    let ordered: Vec<(Option<(String, usize)>, usize)> = groups.iter().flat_map(|(city, members)| members.iter().enumerate().map(move |(k, &i)| ((k == 0).then(|| (city.clone(), members.len())), i))).collect();
    for (header, i) in ordered {
        let (path, label, kind, figures, modified, picture) = rows[i].clone();
        if let Some((city, n)) = header {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(format!("{city}  ({n})")).color(GOLD).small().strong());
        }
        ui.horizontal(|ui| {
            let pic = picture.as_deref().and_then(|p| saves.picture(ui.ctx(), p));
            match pic {
                Some(tex) => {
                    ui.add(egui::Image::new(&tex).fit_to_exact_size(egui::vec2(44.0, 44.0)).corner_radius(3.0));
                }
                None => {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 3.0, super::theme::NO_PICTURE);
                }
            }
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    if ui.small_button("Load").clicked() {
                        load = Some(path.clone());
                    }
                    let text = egui::RichText::new(&label).color(if kind == SlotKind::Named { GOLD } else { IVORY });
                    ui.label(if kind == SlotKind::Named { text.strong() } else { text.small() });
                });
                hint(ui, &format!("{figures}{}{}", if figures.is_empty() { "" } else { " · " }, age(modified)));
            });
        });
    }
    if let Some(path) = load {
        // A fresh, untouched city has nothing to lose: load straight away.
        if sim.world.clock.tick > 0 {
            saves.pending_load = Some(path);
        } else {
            let _ = start_load(&path, false, sim, saves, flags);
        }
    }
}

/// Autosave when the sim rolls over to a new day, and [r23-saves] every
/// [`SaveSettings::autosave_minutes`] real minutes (paused too) when the
/// city changed since the last autosave and holds unsaved work. Runs in
/// `SimSet::Sync`, where `Sim::events` holds this frame's events for every
/// reader.
///
/// The frame pays only for a share of the world; serialising it to RON (the
/// slow part, hundreds of milliseconds for a big city) and writing it
/// happen on a worker thread, and the write is atomic. One autosave at a
/// time: one due while the last one is still writing (1024x on a slow
/// disk) is skipped, and the next catches up.
pub fn autosave(mut sim: ResMut<Sim>, mut saves: ResMut<Saves>, mut flags: ResMut<UiFlags>) {
    // [saves] A quick save written in the background, landed.
    if saves.quick.as_ref().is_some_and(|j| j.is_finished()) {
        let job = saves.quick.take().expect("checked above");
        saves.mark_dirty();
        let mark = saves.quick_mark.take();
        flags.message = match job.join() {
            Ok(Ok(m)) => {
                if let Some((_, tick, edits)) = mark.filter(|m| m.0 == sim.generation) {
                    sim.mark_saved_as(tick, edits);
                }
                m
            }
            Ok(Err(e)) => format!("save failed: {e}"),
            Err(_) => "save failed: the writer thread panicked".into(),
        };
    }
    let settings = save_settings();
    if saves.autosave.as_ref().is_some_and(|j| j.is_finished()) {
        let job = saves.autosave.take().expect("checked above");
        saves.mark_dirty();
        flags.message = match job.join() {
            Ok(Ok((day, ms, timed))) => {
                debug!("autosave of day {day} written in {ms:.0} ms off the main thread");
                if timed {
                    format!("autosaved to {AUTOSAVE} (every {} min)", settings.autosave_minutes)
                } else {
                    // [identity] The game's history keeps its newest autosaves
                    // and every marked one.
                    // [r23-saves] Not while the old history is still being copied in.
                    let pruned = if crate::home::copy_progress().is_some() { 0 } else { super::history::prune_thinned(Path::new(DIR), &sim.world.identity.game_id, settings.history_kept, settings.history_spaced, super::history::SPACING) };
                    if pruned > 0 {
                        debug!("game history: {pruned} old autosave(s) pruned");
                    }
                    format!("autosaved day {day} to {AUTOSAVE}")
                }
            }
            Ok(Err(e)) => format!("autosave failed: {e}"),
            Err(_) => "autosave failed: the writer thread panicked".into(),
        };
    }
    let now = std::time::Instant::now();
    let last = *saves.last_auto.get_or_insert(now);
    let mark = (sim.generation, sim.world.clock.tick, sim.world.stats_edits());
    let daily = sim.events.iter().any(|e| matches!(e, SimEvent::NewDay(_)));
    let timed = !daily && settings.autosave_minutes > 0.0 && now.duration_since(last).as_secs_f32() >= settings.autosave_minutes * 60.0 && mark != saves.auto_mark && sim.unsaved_work();
    if !daily && !timed {
        return;
    }
    if saves.autosave.is_some() {
        warn!("autosave skipped: the previous one is still being written");
        return;
    }
    if !sim.world.identity.has_id() {
        ensure_game_id(&mut sim.world);
    }
    saves.last_auto = Some(now);
    saves.auto_mark = (sim.generation, sim.world.clock.tick, sim.world.stats_edits());
    // [r23-saves] The older autosaves step down one.
    rotate_autosaves(Path::new(DIR), settings.autosaves_kept);
    let start = std::time::Instant::now();
    // [r7-sim-thread] Shared, not copied (the 90 ms hitch every day).
    let world = sim.world.share();
    let hitch = start.elapsed().as_secs_f64() * 1000.0;
    debug!("autosave: world copied in {hitch:.1} ms on the main thread");
    let day = world.clock.day() + 1;
    let meta = serde_json::to_string_pretty(&meta_of(&sim, "")).ok();
    if timed {
        // [r23-saves] Straight to the autosave: the history keeps days.
        let job = std::thread::Builder::new().name("nd-autosave".into()).spawn(move || {
            nd_sim::par::set_caught(true);
            let t = std::time::Instant::now();
            // [r25-site2] The place's data is kept once, not in every autosave.
            crate::sim::save_world_apart(&world, Path::new(AUTOSAVE), &Path::new(DIR).join(SITE_STORE))?;
            Ok((day, t.elapsed().as_secs_f64() * 1000.0, true))
        });
        match job {
            Ok(j) => saves.autosave = Some(j),
            Err(e) => flags.message = format!("autosave failed: {e}"),
        }
        if let Some(text) = &meta {
            let _ = std::fs::write(meta_path(Path::new(AUTOSAVE)), text);
        }
        saves.want_picture(Path::new(AUTOSAVE).with_extension("png"));
        saves.mark_dirty();
        return;
    }
    // [identity] The same autosave into the game's history: serialised
    // once, then copied.
    let entry = super::history::entry_path(Path::new(DIR), &world.identity.game_id, day, now_unix_ms());
    let entry_bg = entry.clone();
    let job = std::thread::Builder::new().name("nd-autosave".into()).spawn(move || {
        nd_sim::par::set_caught(true);
        let t = std::time::Instant::now();
        // [memory] Streamed to the history entry, then copied: never the
        // whole save as one string (over 128 MiB for a big city).
        crate::sim::save_world_apart(&world, &entry_bg, &Path::new(DIR).join(SITE_STORE))?;
        drop(world);
        crate::sim::copy_atomic(&entry_bg, Path::new(AUTOSAVE)).map_err(|e| e.to_string())?;
        Ok((day, t.elapsed().as_secs_f64() * 1000.0, false))
    });
    match job {
        Ok(j) => saves.autosave = Some(j),
        Err(e) => flags.message = format!("autosave failed: {e}"),
    }
    // [saves] The sidecar (name, day, population) and the map picture,
    // as every save gets; the picture is rendered a frame or two later.
    if let Some(text) = meta {
        let _ = std::fs::write(meta_path(Path::new(AUTOSAVE)), &text);
        if let Some(parent) = entry.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(meta_path(&entry), text);
    }
    saves.want_picture(entry.with_extension("png"));
    saves.want_picture_copy(entry.with_extension("png"), Path::new(AUTOSAVE).with_extension("png"));
    saves.mark_dirty();
}

/// [r23-saves] The Settings window's SAVES section: the timed autosave, how
/// many autosaves and history days are kept, and where the saves live.
/// The keep counts are edited as a draft and take effect with Apply, which
/// asks first when it would delete saves; Tidy history now asks first too.
pub fn settings_ui(ui: &mut egui::Ui) {
    section(ui, "SAVES");
    let mut s = save_settings();
    ui.horizontal(|ui| {
        ui.label("Autosave every");
        let r = ui.add(egui::DragValue::new(&mut s.autosave_minutes).range(0.0..=120.0).speed(0.25).suffix(" min"));
        if r.changed() {
            set_save_settings(s.clone(), false);
        }
        // Written to settings.ron once the drag or the typing ends.
        if r.drag_stopped() || r.lost_focus() {
            set_save_settings(save_settings(), true);
        }
    }).response.on_hover_text("Real minutes, paused or not, when the city changed since the last autosave (0: only the one at the start of each day)");
    let draft_id = egui::Id::new("save_keep_draft");
    let mut draft: SaveSettings = ui.ctx().data(|d| d.get_temp(draft_id)).unwrap_or_else(|| s.clone());
    ui.horizontal(|ui| {
        ui.label("Autosaves kept");
        ui.add(egui::DragValue::new(&mut draft.autosaves_kept).range(1..=20));
    }).response.on_hover_text("autosave.ron and the older ones, autosave.1.ron, autosave.2.ron, ...");
    ui.horizontal(|ui| {
        ui.label("History per city: newest days");
        ui.add(egui::DragValue::new(&mut draft.history_kept).range(1..=500));
        ui.label("+ older");
        ui.add(egui::DragValue::new(&mut draft.history_spaced).range(0..=500));
    }).response.on_hover_text(format!("Each game's daily autosaves: the newest days every one, then older ones {} days apart; marked moments are always kept. A big city's day is 20-25 MB.", super::history::SPACING));
    let keep = |v: &SaveSettings| (v.autosaves_kept, v.history_kept, v.history_spaced);
    let confirm_id = egui::Id::new("save_keep_confirm");
    if keep(&draft) != keep(&s) {
        let lower = draft.autosaves_kept < s.autosaves_kept || draft.history_kept < s.history_kept || draft.history_spaced < s.history_spaced;
        let asked = ui.ctx().data(|d| d.get_temp::<bool>(confirm_id)).unwrap_or(false);
        ui.horizontal(|ui| {
            if asked {
                let gone = count_all_histories(draft.history_kept, draft.history_spaced) + autosaves_beyond(Path::new(DIR), draft.autosaves_kept);
                ui.label(egui::RichText::new(format!("Keep fewer? {gone} save{} would be deleted at the next autosave.", if gone == 1 { "" } else { "s" })).color(crate::ui::WARN));
                if ui.small_button("Yes, keep fewer").clicked() {
                    s = SaveSettings { autosaves_kept: draft.autosaves_kept, history_kept: draft.history_kept, history_spaced: draft.history_spaced, ..s.clone() };
                    set_save_settings(s.clone(), true);
                    ui.ctx().data_mut(|d| d.remove::<bool>(confirm_id));
                }
            } else if ui.small_button("Apply").clicked() {
                if lower {
                    ui.ctx().data_mut(|d| d.insert_temp(confirm_id, true));
                } else {
                    s = SaveSettings { autosaves_kept: draft.autosaves_kept, history_kept: draft.history_kept, history_spaced: draft.history_spaced, ..s.clone() };
                    set_save_settings(s.clone(), true);
                }
            }
            if ui.small_button("Cancel").clicked() {
                draft = s.clone();
                ui.ctx().data_mut(|d| d.remove::<bool>(confirm_id));
            }
        });
    }
    if keep(&draft) == keep(&s) {
        ui.ctx().data_mut(|d| {
            d.remove::<SaveSettings>(draft_id);
            d.remove::<bool>(confirm_id);
        });
    } else {
        ui.ctx().data_mut(|d| d.insert_temp(draft_id, draft));
    }
    let tidy_id = egui::Id::new("tidy_confirm");
    ui.horizontal(|ui| {
        let copying = crate::home::copy_progress().is_some();
        if ui.ctx().data(|d| d.get_temp::<bool>(tidy_id)).unwrap_or(false) {
            let n = count_all_histories(s.history_kept, s.history_spaced);
            ui.label(egui::RichText::new(format!("Delete {n} old history entr{} of every city now?", if n == 1 { "y" } else { "ies" })).color(crate::ui::WARN));
            if ui.small_button("Delete them").clicked() {
                let n = prune_all_histories();
                ui.ctx().data_mut(|d| {
                    d.insert_temp(egui::Id::new("tidy_result"), format!("{n} old history entr{} removed", if n == 1 { "y" } else { "ies" }));
                    d.remove::<bool>(tidy_id);
                });
            }
            if ui.small_button("Cancel").clicked() {
                ui.ctx().data_mut(|d| d.remove::<bool>(tidy_id));
            }
        } else if ui.add_enabled(!copying, egui::Button::new("Tidy history now…").small()).on_hover_text("Thin every city's history to these numbers now, asking first (it happens anyway at each city's next daily autosave)").on_disabled_hover_text("Waiting for the old history to finish copying").clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(tidy_id, true));
        }
        if let Some(t) = ui.ctx().data(|d| d.get_temp::<String>(egui::Id::new("tidy_result"))) {
            hint(ui, &t);
        }
    });
    let home = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default();
    hint(ui, &format!("Saves, settings and flags live in {home}"));
    if let Some(n) = crate::home::note() {
        ui.label(egui::RichText::new(n).color(crate::ui::WARN));
    }
    if let Some((done, total)) = crate::home::copy_progress() {
        hint(ui, &format!("Copying the old history in: {:.0} of {:.0} MB", done as f64 / 1e6, total as f64 / 1e6));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [identity] Revert puts back the moment saved, with its game id, and
    /// leaves the history as it was (the newer entries stay).
    #[test]
    fn revert_restores_an_earlier_autosave() {
        let dir = std::env::temp_dir().join(format!("nd_revert_test_{}_{}", std::process::id(), new_game_id()));
        let mut sim = Sim::new();
        sim.set_city_name("Revert Town");
        let game = sim.world.identity.game_id.clone();
        sim.step_ticks(30);
        let early_tick = sim.world.clock.tick;
        let early = super::super::history::entry_path(&dir, &game, sim.world.clock.day() + 1, 1_000);
        sim.save(&early).unwrap();
        sim.step_ticks(90);
        let late = super::super::history::entry_path(&dir, &game, sim.world.clock.day() + 1, 2_000);
        sim.save(&late).unwrap();
        sim.set_city_name("Renamed later");
        assert_ne!(sim.world.clock.tick, early_tick);
        let mut flags = UiFlags::default();
        let generation = sim.generation;
        take_in(&early, crate::sim::read_city(&early), Some(Some(1)), &mut sim, &mut flags).unwrap();
        assert!(flags.message.starts_with("reverted"), "{}", flags.message);
        assert_eq!(sim.world.clock.tick, early_tick);
        assert_eq!(sim.world.identity.game_id, game, "the same game");
        assert_eq!(sim.world.identity.name, "Revert Town", "as it was then");
        assert!(sim.paused);
        assert!(sim.generation > generation, "renderers rebuild");
        assert_eq!(super::super::history::list(&dir, &game).len(), 2, "the later entry stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// [r38-load] A load runs off the frame: the running city stays until
    /// it is in; a damaged or missing save leaves the city, the title screen
    /// and the pause as they were, with the message.
    #[test]
    fn a_load_runs_off_the_frame_and_a_failed_one_changes_nothing() {
        let dir = std::env::temp_dir().join(format!("nd_load_test_{}_{}", std::process::id(), new_game_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new();
        app.insert_resource(Sim::new()).insert_resource(Saves { title: true, ..Saves::default() }).init_resource::<UiFlags>().add_systems(Update, finish_load);
        let good = dir.join("good.ron");
        let saved;
        {
            let mut sim = app.world_mut().resource_mut::<Sim>();
            sim.set_city_name("Threadville");
            sim.step_ticks(5);
            sim.save(&good).unwrap();
            saved = sim.world.clock.tick;
            sim.step_ticks(5);
        }
        let bad = dir.join("bad.ron");
        let bytes = std::fs::read(&good).unwrap();
        std::fs::write(&bad, &bytes[..bytes.len() / 2]).unwrap();
        // [r39-crash] An empty one, a newer game's, and one that reads but
        // panics as it is put on screen (`settle_in`).
        let (empty, newer, panics) = (dir.join("empty.ron"), dir.join("newer.ron"), dir.join("panics.ron"));
        std::fs::write(&empty, b"").unwrap();
        let text = nd_sim::world::save_text(&bytes).unwrap();
        std::fs::write(&newer, text.replacen("version: ", "version: 9", 1)).unwrap();
        std::fs::write(&panics, &bytes).unwrap();
        let load = |app: &mut App, path: &Path| {
            app.world_mut().resource_scope(|w, mut saves: Mut<Saves>| {
                w.resource_scope(|w, mut flags: Mut<UiFlags>| {
                    start_load(path, false, w.resource::<Sim>(), &mut saves, &mut flags).unwrap();
                    assert!(start_load(path, false, w.resource::<Sim>(), &mut saves, &mut flags).is_err(), "one at a time");
                });
            });
            while app.world().resource::<Saves>().loading() {
                app.update();
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            app.world_mut().resource_mut::<Saves>().load_result.take().expect("ended")
        };
        for (path, why) in [(&bad, "cut off"), (&dir.join("none.ron"), "no such file"), (&empty, "is empty"), (&newer, "newer version"), (&panics, "a test panic")] {
            let (generation, tick) = (app.world().resource::<Sim>().generation, app.world().resource::<Sim>().world.clock.tick);
            let e = load(&mut app, path).unwrap_err();
            assert!(e.starts_with("load failed") && e.contains(why), "{e}");
            let sim = app.world().resource::<Sim>();
            assert_eq!((sim.generation, sim.world.clock.tick), (generation, tick), "the city stays");
            assert!(app.world().resource::<Saves>().title, "the title screen stays");
            assert_eq!(app.world().resource::<UiFlags>().message, e);
        }
        let generation = app.world().resource::<Sim>().generation;
        load(&mut app, &good).unwrap();
        let sim = app.world().resource::<Sim>();
        assert_eq!((sim.generation, sim.world.clock.tick, sim.paused), (generation + 1, saved, true));
        assert_eq!(sim.world.identity.name, "Threadville");
        assert!(!app.world().resource::<Saves>().title);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
