//! [r28-saves] Save storage: where saves live and what is written beside
//! them, loading, the slots, the autosave rotation, the rescue save, deleting
//! and renaming. The UI (`ui/saves.rs`, `ui/title.rs`, `ui/history.rs`) and
//! the remote API both call this; the windows and the autosave system stay in
//! `ui/saves.rs`.
//!
//! - **Named games**: "Save as" writes `saves/<name>.ron` (the name made
//!   file-safe by [`file_stem`]), a sidecar `saves/<name>.meta.json` with the
//!   name as typed, the day, the population and the treasury, and a top-down
//!   picture of the city, `saves/<name>.png`, rendered offscreen a moment
//!   later (`render/thumbs.rs`).
//! - **Quick save**: `saves/city.ron` is always the latest (the path older
//!   builds and scripts know); every quick save also lands in a dated slot,
//!   `saves/city-<unix seconds>-day<N>.ron`, of which the newest few are
//!   kept. It gets a picture and a sidecar too.
//! - **Autosave**: `saves/autosave.ron` at the start of each day, and the
//!   same into the game's history (`ui/history.rs`). [r23-saves] Also every
//!   few real minutes ([`SaveSettings::autosave_minutes`], 5 by default),
//!   paused or not, when something changed since the last one
//!   (`Sim::unsaved_work`); the older autosaves step down to
//!   `autosave.1.ron`, `autosave.2.ron`, ... ([`SaveSettings::autosaves_kept`]
//!   in all).
//! - **Rescue save** [r23-saves]: when the game crashes (a panic, a lost
//!   GPU device), the city on screen is written to
//!   `saves/rescue-<unix ms>-day<N>.ron`, never over a save
//!   ([`write_rescue`]); the newest [`RESCUES_KEPT`] are kept.
//! - **Delete and rename** [r23-saves]: a save, or a whole city (every save
//!   and history entry of the game), from the title screen, after a
//!   confirmation. Renaming a city rewrites its sidecars; the city takes the
//!   name when one of them is loaded.
//!
//! [identity] Every world carries its city's name and a game id
//! (`nd_sim::CityIdentity`), and every sidecar repeats them. A new game
//! gets an id at once ([`new_game_id`]); a save from before ids gets one
//! when it is next saved ([`ensure_game_id`]). An old named save takes its
//! save name as the city's on load ([`legacy_city_name`]); other old saves
//! are "Unnamed city" until named.
//!
//! The title screen (`ui/title.rs`) and the Saves window list them newest
//! first, grouped by city name ([`group_by_city`]). Saves from before
//! sidecars show their file name and no figures.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::sim::Sim;

pub const DIR: &str = "saves";
pub const LATEST: &str = "saves/city.ron";
pub const AUTOSAVE: &str = "saves/autosave.ron";
/// [r25-site2] The folder in `saves/` that holds, once per place, the site
/// files the autosaves and history snapshots leave out.
pub const SITE_STORE: &str = nd_sim::landscape::site::SITE_STORE;
/// Dated slots kept before the oldest is deleted on the next save.
pub(crate) const SLOTS_KEPT: usize = 8;
/// [r23-saves] Rescue saves kept (the oldest goes when a new one is written).
pub const RESCUES_KEPT: usize = 3;

/// [r23-saves] The player's save settings (Settings window, kept in
/// `settings.ron`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveSettings {
    /// Real minutes between timed autosaves (0: only the daily one).
    pub autosave_minutes: f32,
    /// Autosaves kept in all: `autosave.ron` and the older ones.
    pub autosaves_kept: usize,
    /// A game's history: the newest unmarked days kept, every one.
    pub history_kept: usize,
    /// A game's history: older unmarked days kept beyond those, spaced
    /// [`crate::ui::history::SPACING`] days apart.
    pub history_spaced: usize,
}

impl Default for SaveSettings {
    fn default() -> Self {
        Self { autosave_minutes: 5.0, autosaves_kept: 3, history_kept: crate::ui::history::KEPT, history_spaced: crate::ui::history::KEPT_SPACED }
    }
}

impl SaveSettings {
    /// Within sane bounds (a hand-edited file).
    fn clamped(mut self) -> Self {
        self.autosave_minutes = if self.autosave_minutes.is_finite() { self.autosave_minutes.clamp(0.0, 120.0) } else { 5.0 };
        self.autosaves_kept = self.autosaves_kept.clamp(1, 20);
        self.history_kept = self.history_kept.clamp(1, 500);
        self.history_spaced = self.history_spaced.min(500);
        self
    }
}

static SAVE_SETTINGS: std::sync::Mutex<Option<SaveSettings>> = std::sync::Mutex::new(None);

/// [r23-saves] The save settings (read from `settings.ron` once).
pub fn save_settings() -> SaveSettings {
    let mut g = SAVE_SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(|| crate::ui::theme::saved_save_settings().unwrap_or_default().clamped()).clone()
}

/// [r23-saves] Change the save settings; `keep` writes them for the next run.
pub fn set_save_settings(v: SaveSettings, keep: bool) {
    let v = v.clamped();
    if keep {
        crate::ui::theme::save_save_settings(&v);
    }
    *SAVE_SETTINGS.lock().unwrap_or_else(|e| e.into_inner()) = Some(v);
}

/// What is known about a save without reading the city: written beside it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SaveMeta {
    /// The name as the player typed it ("" for quick saves and autosaves).
    pub name: String,
    /// Day of the city (1-based, as the top bar shows it).
    pub day: u64,
    pub population: usize,
    pub treasury: f32,
    #[serde(default)]
    pub buildings: usize,
    #[serde(default)]
    pub landscape: String,
    pub saved_unix: u64,
    /// [identity] The city's name ("" for none: "Unnamed city").
    #[serde(default)]
    pub city: String,
    /// [identity] The game the save belongs to ("" before ids).
    #[serde(default)]
    pub game_id: String,
    /// [identity] A history entry's name for the moment, if marked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bookmark: Option<String>,
}

impl SaveMeta {
    /// "Day 12 · 340 people · $52,000".
    pub fn figures(&self) -> String {
        format!("Day {} · {} people · {}", self.day, crate::ui::fmt::thousands(self.population as f64), crate::ui::fmt::dollars(self.treasury as f64))
    }

    /// The city's name to show and group by.
    pub fn city_name(&self) -> &str {
        if self.city.trim().is_empty() {
            nd_sim::identity::UNNAMED
        } else {
            &self.city
        }
    }
}

/// What kind of save a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotKind {
    Named,
    Latest,
    Autosave,
    /// A dated backup of a quick save.
    Dated,
    /// [r23-saves] Written when the game crashed.
    Rescue,
}

impl SlotKind {
    pub fn key(self) -> &'static str {
        match self {
            SlotKind::Named => "named",
            SlotKind::Latest => "latest",
            SlotKind::Autosave => "autosave",
            SlotKind::Dated => "dated",
            SlotKind::Rescue => "rescue",
        }
    }
}

pub struct Slot {
    pub path: PathBuf,
    pub label: String,
    pub kind: SlotKind,
    pub modified: Option<SystemTime>,
    pub meta: Option<SaveMeta>,
    /// `saves/<stem>.png` (it may not have been written, or ever be: saves
    /// from before pictures).
    pub picture: Option<PathBuf>,
}

impl Slot {
    /// The city the save is of: its sidecar's; for a named save from
    /// before city names the name it was saved under (as it loads, see
    /// [`legacy_city_name`]); otherwise "Unnamed city".
    pub fn city(&self) -> &str {
        match &self.meta {
            Some(m) if !m.city.trim().is_empty() => &m.city,
            _ if self.kind == SlotKind::Named && !self.label.trim().is_empty() => &self.label,
            _ => nd_sim::identity::UNNAMED,
        }
    }

    /// "Day 12 · 340 people · $52,000" from the sidecar, or "" for an old save.
    pub fn figures(&self) -> String {
        self.meta.as_ref().map_or_else(String::new, SaveMeta::figures)
    }
}

/// Delete the oldest dated slots beyond `SLOTS_KEPT`. The zero-padded
/// timestamp makes the file names sort chronologically.
pub(crate) fn prune_slots() {
    let Ok(dir) = std::fs::read_dir(DIR) else { return };
    let mut dated: Vec<PathBuf> = dir.flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("city-") && n.ends_with(".ron"))).collect();
    dated.sort();
    let excess = dated.len().saturating_sub(SLOTS_KEPT);
    for p in dated.into_iter().take(excess) {
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(meta_path(&p));
    }
    if excess > 0 {
        disk_changed();
    }
}

/// Bumped whenever the game writes, deletes or renames something in the
/// saves folder (a save, its sidecar or picture, a history entry, a
/// bookmark, a prune), so what is read from the folder can be kept until it
/// moves. A process-wide counter: the history functions and the remote API
/// write without a `Saves` at hand.
static DISK_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The saves folder changed: see [`disk_generation`].
pub fn disk_changed() {
    DISK_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// The saves folder's write counter: equal values mean nothing the game
/// wrote has changed there in between.
pub(crate) fn disk_generation() -> u64 {
    DISK_GENERATION.load(std::sync::atomic::Ordering::Relaxed)
}

/// Every save in `saves/`, newest first.
pub fn scan() -> Vec<Slot> {
    let mut slots = Vec::new();
    let Ok(dir) = std::fs::read_dir(DIR) else { return slots };
    for entry in dir.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "ron") {
            continue;
        }
        let modified = entry.metadata().ok().and_then(|m| m.modified().ok());
        let meta = read_meta(&path);
        let kind = slot_kind(&path);
        let label = match (&meta, kind) {
            (Some(m), SlotKind::Named) if !m.name.is_empty() => m.name.clone(),
            _ => slot_label(&path),
        };
        // Kept even before the file exists: the picture lands a moment
        // after the save, and `Saves::picture` picks it up when it does.
        let picture = Some(path.with_extension("png"));
        slots.push(Slot { path, label, kind, modified, meta, picture });
    }
    // Newest first; the fixed names sort by time like the rest.
    slots.sort_by(|a, b| b.modified.cmp(&a.modified));
    slots
}

pub(crate) fn slot_kind(path: &Path) -> SlotKind {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    match stem {
        "city" => SlotKind::Latest,
        "autosave" => SlotKind::Autosave,
        _ if autosave_index(stem).is_some() => SlotKind::Autosave,
        _ if stem.starts_with("rescue-") && stem.contains("-day") => SlotKind::Rescue,
        _ if stem.starts_with("city-") && stem.contains("-day") => SlotKind::Dated,
        _ => SlotKind::Named,
    }
}

/// "Latest quick save", "Autosave", "Quick save, day N" or the stem.
pub(crate) fn slot_label(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    match slot_kind(path) {
        SlotKind::Latest => "Latest quick save".into(),
        SlotKind::Autosave => match autosave_index(stem) {
            Some(n) => format!("Older autosave {n}"),
            None => "Autosave".into(),
        },
        SlotKind::Rescue => match stem.rsplit_once("-day") {
            Some((_, day)) => format!("Rescue save, day {day}"),
            None => stem.to_string(),
        },
        SlotKind::Dated => match stem.rsplit_once("-day") {
            Some((_, day)) => format!("Quick save, day {day}"),
            None => stem.to_string(),
        },
        SlotKind::Named => stem.replace('_', " "),
    }
}

/// The sidecar of a save: `<stem>.meta.json` beside it.
pub fn meta_path(save: &Path) -> PathBuf {
    save.with_extension("meta.json")
}

pub(crate) fn read_meta(save: &Path) -> Option<SaveMeta> {
    let text = std::fs::read_to_string(meta_path(save)).ok()?;
    serde_json::from_str(&text).ok()
}

/// A file-safe stem for a typed name: ASCII letters, digits and `-` kept,
/// anything else made `_`, runs of `_` folded, ends trimmed, at most 48
/// characters; names Windows reserves get a `_` after them. Empty input
/// gives "city".
pub fn file_stem(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        let c = if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' };
        if c == '_' && (out.ends_with('_') || out.is_empty()) {
            continue;
        }
        out.push(c);
        if out.len() >= 48 {
            break;
        }
    }
    let out = out.trim_matches(|c| c == '_' || c == '-').to_string();
    if out.is_empty() {
        return "city".into();
    }
    let reserved = ["con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9"];
    if reserved.contains(&out.to_ascii_lowercase().as_str()) {
        return format!("{out}_");
    }
    out
}

pub(crate) fn now_unix() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub(crate) fn now_unix_ms() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// [identity] A new game id: the time in milliseconds (hex) and 64 bits
/// from a randomly keyed hasher over the time in nanoseconds, the process
/// and a counter. File-safe (hex and one `-`), unique across games and
/// processes without a random crate: `RandomState` is keyed from the OS.
pub fn new_game_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(nanos);
    h.write_u32(std::process::id());
    h.write_u64(SEQ.fetch_add(1, Ordering::Relaxed));
    format!("{:x}-{:016x}", nanos / 1_000_000, h.finish())
}

/// [identity] Give the world a game id if it has none (a save from before
/// ids, loaded): done when it is next saved, so its saves from then on
/// group under one game. True if one was made.
pub fn ensure_game_id(world: &mut nd_sim::World) -> bool {
    if world.identity.has_id() {
        return false;
    }
    world.identity.game_id = new_game_id();
    true
}

/// [identity] Name the city (tidied; "" leaves it unnamed). Returns the
/// name kept.
pub fn rename_city(world: &mut nd_sim::World, name: &str) -> String {
    world.identity.name = nd_sim::identity::clean_name(name);
    world.identity.name.clone()
}

/// The sidecar for the city as it stands.
pub(crate) fn meta_of(sim: &Sim, name: &str) -> SaveMeta {
    meta_of_world(&sim.world, name)
}

/// The sidecar for a world (a rescue save has no `Sim` at hand).
pub(crate) fn meta_of_world(w: &nd_sim::World, name: &str) -> SaveMeta {
    SaveMeta {
        name: name.to_string(),
        day: w.clock.day() + 1,
        population: w.citizens.len(),
        treasury: w.economy.treasury,
        buildings: w.buildings.len(),
        landscape: w.landscape.params.preset.label().to_string(),
        saved_unix: now_unix(),
        city: w.identity.name.clone(),
        game_id: w.identity.game_id.clone(),
        bookmark: None,
    }
}

/// [identity] If a loaded world is a starting city rather than a game in
/// play, the example's name to mention: nobody lives there yet, it is its
/// first day, and it has no game id of its own (examples are written
/// without one, `nd_procgen/examples/perfect_city.rs`) or carries a starting
/// town's name (`CityPreset::label`). A player's own fresh city saved on day
/// one has an id and its own name, and loads as itself.
pub fn starter_of(world: &nd_sim::World) -> Option<String> {
    if !world.citizens.is_empty() || world.clock.day() > 0 {
        return None;
    }
    let name = world.identity.name.trim();
    let preset_name = nd_procgen::citygen::CityPreset::ALL.iter().any(|c| c.label().eq_ignore_ascii_case(name));
    (!world.identity.has_id() || preset_name).then(|| if name.is_empty() { "city".to_string() } else { name.to_string() })
}

/// [identity] The city name an unnamed save takes on load: a named save's
/// name as typed (its sidecar), or else its file name with spaces. None for
/// the quick save slots, the autosave and history entries, which have no
/// name of their own.
pub(crate) fn legacy_city_name(path: &Path) -> Option<String> {
    if path.components().any(|c| c.as_os_str() == crate::ui::history::SUBDIR) || slot_kind(path) != SlotKind::Named {
        return None;
    }
    let typed = read_meta(path).map(|m| m.name).filter(|n| !n.trim().is_empty());
    let name = nd_sim::identity::clean_name(&typed.unwrap_or_else(|| slot_label(path)));
    (!name.is_empty()).then_some(name)
}

/// [identity] Slots grouped by city name: (city, indices into `slots`),
/// the group with the newest save first and each group newest first (the
/// order `slots` is in). "Unnamed city" collects saves without a name.
pub fn group_by_city(slots: &[Slot]) -> Vec<(String, Vec<usize>)> {
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, s) in slots.iter().enumerate() {
        let city = s.city();
        match groups.iter_mut().find(|(c, _)| c == city) {
            Some((_, v)) => v.push(i),
            None => groups.push((city.to_string(), vec![i])),
        }
    }
    groups
}

/// [title] What a save state of a game is, as the title screen lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateKind {
    Named,
    Latest,
    Autosave,
    /// A dated backup of a quick save.
    Dated,
    /// A daily autosave kept in the game's history.
    History,
    /// A history entry the player named.
    Marked,
    /// [r23-saves] Written when the game crashed.
    Rescue,
}

impl StateKind {
    fn of(kind: SlotKind) -> Self {
        match kind {
            SlotKind::Named => StateKind::Named,
            SlotKind::Latest => StateKind::Latest,
            SlotKind::Autosave => StateKind::Autosave,
            SlotKind::Dated => StateKind::Dated,
            SlotKind::Rescue => StateKind::Rescue,
        }
    }
}

/// [title] One saved moment of a game: a save in `saves/` or an entry of
/// its history.
#[derive(Clone, Debug)]
pub struct SaveState {
    pub path: PathBuf,
    pub label: String,
    pub kind: StateKind,
    pub modified: Option<SystemTime>,
    pub meta: Option<SaveMeta>,
    pub picture: PathBuf,
}

impl SaveState {
    /// "Day 12 · 340 people · $52,000", or "" without a sidecar.
    pub fn figures(&self) -> String {
        self.meta.as_ref().map_or_else(String::new, SaveMeta::figures)
    }
}

/// [title] One game (one city as played from its start): every save of it,
/// newest first.
#[derive(Clone, Debug)]
pub struct Game {
    /// The game id, or `city:<name>` for saves from before ids.
    pub key: String,
    /// The city's name as its newest save has it.
    pub city: String,
    pub states: Vec<SaveState>,
}

/// [r23-saves] Why a city-wide delete or rename is refused on the legacy
/// "Unnamed city" group.
pub const MIXED: &str = "these saves are from before city names and may be of different cities: delete or rename them one at a time";

impl Game {
    /// [r23-saves] The legacy group of saves with no game id and no name:
    /// unrelated cities, so no city-wide delete or rename.
    pub fn is_mixed(&self) -> bool {
        self.key == format!("city:{}", nd_sim::identity::UNNAMED)
    }

    pub fn newest(&self) -> Option<&SaveState> {
        self.states.first()
    }
}

/// [title] Saves and history entries grouped by game: by game id where the
/// sidecar has one (two games may share a city name), else by city name.
/// Games newest first, each game's states newest first. `history` is each
/// game id's entries with their file times (`history::list`).
pub fn games(slots: &[Slot], history: &[(String, Vec<(crate::ui::history::Entry, Option<SystemTime>)>)]) -> Vec<Game> {
    let mut out: Vec<Game> = Vec::new();
    let mut add = |key: String, city: &str, state: SaveState| match out.iter_mut().find(|g| g.key == key) {
        Some(g) => g.states.push(state),
        None => out.push(Game { key, city: city.to_string(), states: vec![state] }),
    };
    for s in slots {
        let key = s.meta.as_ref().map(|m| m.game_id.trim()).filter(|id| !id.is_empty()).map_or_else(|| format!("city:{}", s.city()), str::to_string);
        add(key, s.city(), SaveState { path: s.path.clone(), label: s.label.clone(), kind: StateKind::of(s.kind), modified: s.modified, meta: s.meta.clone(), picture: s.path.with_extension("png") });
    }
    for (id, entries) in history {
        for (e, modified) in entries {
            let (kind, label) = match e.bookmark() {
                Some(b) => (StateKind::Marked, format!("★ {b}")),
                None => (StateKind::History, format!("History, day {}", e.meta.day)),
            };
            add(id.clone(), e.meta.city_name(), SaveState { path: e.path.clone(), label, kind, modified: *modified, meta: Some(e.meta.clone()), picture: e.picture() });
        }
    }
    for g in &mut out {
        g.states.sort_by(|a, b| b.modified.cmp(&a.modified));
        // The name the city has now: its newest save's.
        if let Some(n) = g.states.first().and_then(|s| s.meta.as_ref()).map(|m| m.city_name().to_string()) {
            if !g.key.starts_with("city:") {
                g.city = n;
            }
        }
    }
    out.sort_by(|a, b| b.newest().and_then(|s| s.modified).cmp(&a.newest().and_then(|s| s.modified)));
    out
}

/// [title] Every game's history in a saves folder: (game id, entries with
/// their file times), for [`games`].
pub fn scan_history(dir: &Path) -> Vec<(String, Vec<(crate::ui::history::Entry, Option<SystemTime>)>)> {
    let Ok(rd) = std::fs::read_dir(dir.join(crate::ui::history::SUBDIR)) else { return Vec::new() };
    let mut out = Vec::new();
    for d in rd.flatten().filter(|d| d.path().is_dir()) {
        let Some(id) = d.file_name().to_str().map(str::to_string) else { continue };
        let entries: Vec<_> = crate::ui::history::list(dir, &id).into_iter().map(|e| {
            let modified = std::fs::metadata(&e.path).and_then(|m| m.modified()).ok();
            (e, modified)
        }).collect();
        if !entries.is_empty() {
            out.push((id, entries));
        }
    }
    out
}

/// [r23-saves] How many autosaves beyond `kept` are in `dir` (what
/// [`rotate_autosaves`] would delete).
pub(crate) fn autosaves_beyond(dir: &Path, kept: usize) -> usize {
    (kept.max(1)..64).filter(|&n| autosave_path(dir, n).exists()).count()
}

/// [r23-saves] `autosave.<n>` (an older autosave) gives `n`.
pub(crate) fn autosave_index(stem: &str) -> Option<usize> {
    stem.strip_prefix("autosave.")?.parse().ok().filter(|&n| n > 0)
}

/// [r23-saves] The autosave `n` steps old in `dir`: `autosave.ron`, then
/// `autosave.1.ron`, ...
pub(crate) fn autosave_path(dir: &Path, n: usize) -> PathBuf {
    if n == 0 { dir.join("autosave.ron") } else { dir.join(format!("autosave.{n}.ron")) }
}

/// The files of a save: itself, its sidecar and its picture.
pub(crate) fn save_files(save: &Path) -> [PathBuf; 3] {
    [save.to_path_buf(), meta_path(save), save.with_extension("png")]
}

/// [r23-saves] Make room for a new autosave: each older one steps down
/// (`autosave.ron` -> `autosave.1.ron` -> ...), keeping `kept` in all with
/// the new one; anything older goes (with its sidecar and picture).
pub fn rotate_autosaves(dir: &Path, kept: usize) {
    let kept = kept.max(1);
    // The ones beyond what is kept (the setting may have been lowered).
    for n in (kept - 1).max(1)..=20 {
        for f in save_files(&autosave_path(dir, n)) {
            let _ = std::fs::remove_file(f);
        }
    }
    for n in (0..kept - 1).rev() {
        let from = autosave_path(dir, n);
        if from.exists() {
            for (a, b) in save_files(&from).into_iter().zip(save_files(&autosave_path(dir, n + 1))) {
                let _ = std::fs::rename(a, b);
            }
        }
    }
    disk_changed();
}

/// [r23-saves] The crash rescue: write `world` (the city on screen when the
/// game went down) to `saves/rescue-<unix ms>-day<N>.ron` with its sidecar,
/// never over a save, and keep the newest [`RESCUES_KEPT`]. Nothing is
/// written for a city with no buildings. Returns the path written.
pub fn write_rescue(world: &nd_sim::World) -> Option<PathBuf> {
    write_rescue_in(Path::new(DIR), world)
}

pub(crate) fn write_rescue_in(dir: &Path, world: &nd_sim::World) -> Option<PathBuf> {
    if world.buildings.is_empty() {
        return None;
    }
    let day = world.clock.day() + 1;
    let mut path = dir.join(format!("rescue-{:015}-day{day}.ron", now_unix_ms()));
    let mut k = 1;
    while path.exists() {
        path = dir.join(format!("rescue-{:015}{k:03}-day{day}.ron", now_unix_ms()));
        k += 1;
    }
    crate::sim::save_world(world, &path).ok()?;
    if let Ok(text) = serde_json::to_string_pretty(&meta_of_world(world, "")) {
        let _ = std::fs::write(meta_path(&path), text);
    }
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut all: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "ron") && slot_kind(p) == SlotKind::Rescue).collect();
        all.sort();
        let excess = all.len().saturating_sub(RESCUES_KEPT);
        for p in all.into_iter().take(excess) {
            for f in save_files(&p) {
                let _ = std::fs::remove_file(f);
            }
        }
    }
    Some(path)
}

/// [r23-saves] Whether `path` is a save the game may delete or rename: a
/// `.ron` inside the saves folder (or its history).
pub(crate) fn inside_saves(dir: &Path, path: &Path) -> Result<PathBuf, String> {
    let root = std::fs::canonicalize(dir).map_err(|e| format!("no saves folder: {e}"))?;
    let p = std::fs::canonicalize(path).map_err(|_| format!("no save {}", path.display()))?;
    if !p.starts_with(&root) || p.extension().is_none_or(|e| e != "ron") {
        return Err(format!("{} is not a save in {}", path.display(), dir.display()));
    }
    Ok(p)
}

/// [r23-saves] Delete one save: the file, its sidecar and its picture.
pub fn delete_save(path: &Path) -> Result<(), String> {
    delete_save_in(Path::new(DIR), path)
}

pub(crate) fn delete_save_in(dir: &Path, path: &Path) -> Result<(), String> {
    let p = inside_saves(dir, path)?;
    std::fs::remove_file(&p).map_err(|e| format!("could not delete {}: {e}", path.display()))?;
    let _ = std::fs::remove_file(meta_path(&p));
    let _ = std::fs::remove_file(p.with_extension("png"));
    // A game's history folder left empty goes too (remove_dir only takes
    // an empty folder).
    if let Some(parent) = p.parent().filter(|d| d.parent().is_some_and(|g| g.file_name().is_some_and(|n| n == crate::ui::history::SUBDIR))) {
        let _ = std::fs::remove_dir(parent);
    }
    disk_changed();
    Ok(())
}

/// [r23-saves] Delete a whole city: every save of the game (as the title
/// screen lists them). Returns how many went.
pub fn delete_game(game: &Game) -> Result<usize, String> {
    delete_game_in(Path::new(DIR), game)
}

pub(crate) fn delete_game_in(dir: &Path, game: &Game) -> Result<usize, String> {
    if game.is_mixed() || crate::home::copy_progress().is_some() {
        return Err(if game.is_mixed() { MIXED.into() } else { "the old history is still being copied in: try again when it is done".into() });
    }
    let mut gone = 0;
    let mut errors = Vec::new();
    for st in &game.states {
        match delete_save_in(dir, &st.path) {
            Ok(()) => gone += 1,
            Err(e) => errors.push(e),
        }
    }
    if errors.is_empty() { Ok(gone) } else { Err(format!("{gone} deleted; {}", errors.join("; "))) }
}

/// [r23-saves] Rename a city: every save of the game gets the new name in
/// its sidecar (a save from before sidecars gets one); the city in the
/// game takes it when one of them is loaded (`load`). Returns the
/// name kept.
pub fn rename_game(game: &Game, name: &str) -> Result<String, String> {
    let name = nd_sim::identity::clean_name(name);
    if name.is_empty() {
        return Err("a city needs a name".into());
    }
    if game.is_mixed() {
        return Err(MIXED.into());
    }
    // [r23-saves] A save whose sidecar is missing or unreadable keeps it as
    // it is (a new one would say day 0, nobody, and no game).
    let mut skipped = 0;
    for st in &game.states {
        let Some(mut meta) = read_meta(&st.path) else {
            skipped += 1;
            continue;
        };
        meta.city = name.clone();
        let text = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
        crate::sim::write_atomic(&meta_path(&st.path), text.as_bytes()).map_err(|e| format!("could not rename {}: {e}", st.path.display()))?;
    }
    disk_changed();
    if skipped > 0 {
        return Ok(format!("{name} ({skipped} save{} with no readable figures kept the old name)", if skipped == 1 { "" } else { "s" }));
    }
    Ok(name)
}

/// [r23-saves] Rename one save: a named save's label, or a history entry's
/// bookmark (the marked moment's name; empty unmarks it). Other saves have
/// no name of their own: rename the city instead.
pub fn rename_save(st: &SaveState, name: &str) -> Result<(), String> {
    let name = nd_sim::identity::clean_name(name);
    match st.kind {
        StateKind::Named => {
            let mut meta: SaveMeta = read_meta(&st.path).ok_or("this save has no readable figures file to hold a name")?;
            meta.name = name;
            let text = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
            crate::sim::write_atomic(&meta_path(&st.path), text.as_bytes()).map_err(|e| e.to_string())?;
            disk_changed();
            Ok(())
        }
        StateKind::History | StateKind::Marked => crate::ui::history::set_bookmark(&st.path, Some(name.as_str()).filter(|n| !n.is_empty())).map(|_| ()),
        _ => Err("only named saves and history entries have a name of their own: rename the city".into()),
    }
}

/// [r23-saves] How many history entries, of every game, thinning to these
/// numbers would delete (nothing is deleted).
pub fn count_all_histories(kept: usize, spaced: usize) -> usize {
    scan_history(Path::new(DIR)).iter().map(|(id, _)| crate::ui::history::thinned_out(&crate::ui::history::list(Path::new(DIR), id), kept, spaced, crate::ui::history::SPACING).len()).sum()
}

/// [r23-saves] Thin every game's history to the save settings (Settings,
/// "Tidy now"). Returns how many entries went.
pub fn prune_all_histories() -> usize {
    if crate::home::copy_progress().is_some() {
        return 0;
    }
    let s = save_settings();
    scan_history(Path::new(DIR)).iter().map(|(id, _)| crate::ui::history::prune_thinned(Path::new(DIR), id, s.history_kept, s.history_spaced, crate::ui::history::SPACING)).sum()
}

/// Write `path` (a .ron save) and its sidecar; the city gets a game id if
/// it has none. (The UI asks for the picture.)
pub fn write(sim: &mut Sim, path: &Path, name: &str) -> Result<(), String> {
    ensure_game_id(&mut sim.world);
    let shown = path.to_string_lossy().replace('\\', "/");
    sim.save(&shown)?;
    if let Ok(text) = serde_json::to_string_pretty(&meta_of(sim, name)) {
        let _ = std::fs::write(meta_path(path), text);
    }
    disk_changed();
    Ok(())
}

/// Replace the running city with one read from the save `path`
/// (`sim::read_city`); it comes up paused so the player can look first.
/// Returns the message to show (the load's report when it laid the roads
/// again). The tools, the selection and the plan cache refer to the old
/// city's ids: `city_reset` clears them for the new `Sim::generation`.
///
/// [r39-crash] The running city goes last, once there is nothing left that
/// could fail.
pub fn take_in(path: &Path, mut world: nd_sim::World, sim: &mut Sim) -> String {
    let message = settle_in(path, &mut world);
    sim.take_city(world, path);
    sim.paused = true;
    message
}

/// The name and the game a city read from `path` goes on under, and what to
/// say of the load.
fn settle_in(path: &Path, world: &mut nd_sim::World) -> String {
    #[cfg(test)]
    assert!(!path.ends_with("panics.ron"), "a test panic");
    let shown = path.display().to_string();
    if let Some(example) = starter_of(world) {
        // [identity] An example city at its first day (the bundled
        // Perfect AI City): a new game of its own, under a new name,
        // so its saves never pass for the example's.
        world.identity = nd_sim::CityIdentity { name: String::new(), game_id: new_game_id() };
        let name = rename_city(world, &crate::ui::newgame::suggest_name());
        return format!("new game {name} started from the example {example} (paused); rename it in the City or Saves window");
    }
    // [identity] A named save from before city names: the name it was
    // saved under becomes the city's.
    if world.identity.name.trim().is_empty() {
        if let Some(name) = legacy_city_name(path) {
            rename_city(world, &name);
        }
    }
    // [r23-saves] A city renamed on the title screen: its sidecar has the
    // new name.
    if let Some(meta) = read_meta(path).filter(|m| !m.city.trim().is_empty() && m.game_id == world.identity.game_id && m.city != world.identity.name) {
        rename_city(world, &meta.city);
    }
    // [r28-saves] Roads laid again because the laying rules are newer
    // than the save's: said, with what came down.
    let relaid = world.load_report.as_ref().and_then(|r| r.relay.as_ref()).filter(|r| r.relaid).map(|r| format!("; {}", r.line())).unwrap_or_default();
    let kept = world.load_report.as_ref().map(|r| ring_kept_text(&r.ring_kept)).unwrap_or_default();
    format!("loaded {shown} (paused){relaid}{kept}")
}

/// [r30-roads] (PT31-29) The roads the old ring rule built across rings
/// otherwise than drawn, kept as built (Harvey 2026-12-06: "keep + list
/// them"): one line each under the load message (the first eight; every
/// one goes in the Alerts window with its place, `ui::saves::take_in`).
pub fn ring_kept_text(kept: &[nd_sim::RingKept]) -> String {
    if kept.is_empty() {
        return String::new();
    }
    const SHOWN: usize = 8;
    let mut out = format!("
{} road end(s) built across rings otherwise than drawn (kept as built; redraw the ones to fix):", kept.len());
    for k in kept.iter().take(SHOWN) {
        out.push_str("
  ");
        out.push_str(&k.line());
    }
    if kept.len() > SHOWN {
        out.push_str(&format!("
  and {} more (Alerts window)", kept.len() - SHOWN));
    }
    out
}

/// [identity] Save the city now into its game history with a name for the
/// moment ("Mark this moment"). Returns the entry's path.
pub fn mark(sim: &mut Sim, label: &str) -> Result<PathBuf, String> {
    ensure_game_id(&mut sim.world);
    let w = &sim.world;
    let path = crate::ui::history::entry_path(Path::new(DIR), &w.identity.game_id, w.clock.day() + 1, now_unix_ms());
    sim.save(&path)?;
    let mut meta = meta_of(sim, "");
    meta.bookmark = Some(nd_sim::identity::clean_name(label)).filter(|l| !l.is_empty());
    if let Ok(text) = serde_json::to_string_pretty(&meta) {
        let _ = std::fs::write(meta_path(&path), text);
    }
    disk_changed();
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A save read and taken in at once, as the load does over some frames.
    fn load(path: &Path, sim: &mut Sim) -> Result<String, String> {
        crate::sim::read_city(path).map(|world| take_in(path, world, sim))
    }
    use crate::sim::Sim;

    #[test]
    fn names_become_safe_file_stems() {
        assert_eq!(file_stem("Neon Bay"), "Neon_Bay");
        assert_eq!(file_stem("  ../../etc/passwd "), "etc_passwd");
        assert_eq!(file_stem("a:b*c?d\"e<f>g|h"), "a_b_c_d_e_f_g_h");
        assert_eq!(file_stem(""), "city");
        assert_eq!(file_stem("   "), "city");
        assert_eq!(file_stem("CON"), "CON_");
        assert!(file_stem(&"x".repeat(200)).len() <= 48);
    }

    /// [identity] Ids are unique, file-safe and not all alike in shape.
    #[test]
    fn game_ids_are_unique_and_file_safe() {
        let ids: std::collections::HashSet<String> = (0..5000).map(|_| new_game_id()).collect();
        assert_eq!(ids.len(), 5000);
        for id in ids.iter().take(50) {
            assert!(id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'), "{id}");
            assert_eq!(file_stem(id), *id, "an id is its own file stem");
            assert!(id.len() >= 20);
        }
    }

    /// [memory] A save is streamed to its file (never built as one string)
    /// and the autosave's second copy is a file copy: both hold exactly the
    /// RON `to_save_ron` gives ([saves] compressed: unpacked first), and load back.
    #[test]
    fn streamed_saves_are_the_ron_byte_for_byte() {
        let mut sim = Sim::new();
        sim.seed_demo_district();
        for _ in 0..600 {
            sim.world.tick(&mut sim.minds);
        }
        let dir = std::env::temp_dir().join(format!("nd_stream_save_{}_{}", std::process::id(), new_game_id()));
        let a = dir.join("a.ron");
        let b = dir.join("sub").join("b.ron");
        crate::sim::save_world(&sim.world, &a).expect("save");
        crate::sim::copy_atomic(&a, &b).expect("copy");
        let want = sim.world.to_save_ron().unwrap();
        assert!(want.len() < sim.world.to_ron().unwrap().len(), "[saves] not indented");
        let unpack = |p: &Path| nd_sim::world::save_text(&std::fs::read(p).unwrap()).unwrap();
        assert!(nd_sim::world::is_compressed(&std::fs::read(&a).unwrap()), "saves are compressed");
        assert!(std::fs::metadata(&a).unwrap().len() * 4 < want.len() as u64, "and much smaller");
        assert_eq!(unpack(&a), want);
        assert_eq!(unpack(&b), want);
        let back = nd_sim::World::read_save(&b).expect("loads");
        // A plain RON save from before compression still loads.
        let plain = dir.join("plain.ron");
        std::fs::write(&plain, &want).unwrap();
        assert_eq!(nd_sim::World::read_save(&plain).expect("plain loads").clock.tick, sim.world.clock.tick);
        assert_eq!(back.citizens.len(), sim.world.citizens.len());
        assert_eq!(back.buildings.len(), sim.world.buildings.len());
        assert_eq!(back.clock.tick, sim.world.clock.tick);
        let leftovers: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "tmp")).collect();
        assert!(leftovers.is_empty(), "no temporary files left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The RON of a world as a build from before identities wrote it.
    fn legacy_ron(w: &nd_sim::World) -> String {
        let ron = w.to_ron().unwrap();
        let start = ron.rfind("identity: (").expect("identity is saved");
        // To the matching close paren (names and ids hold none), and its comma.
        let mut depth = 0;
        let mut end = start;
        for (k, c) in ron[start..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = start + k + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        if ron[end..].starts_with(',') {
            end += 1;
        }
        let legacy = format!("{}{}", &ron[..start], &ron[end..]);
        assert!(!legacy.contains("game_id"));
        legacy
    }

    /// [identity] A save from before identities loads as "Unnamed city"
    /// without an id, gets one when next saved, and keeps it (and a name
    /// given since) through a save and load.
    #[test]
    fn legacy_saves_load_unnamed_and_get_an_id_when_saved() {
        let sim = Sim::new();
        assert!(sim.world.identity.has_id(), "a new game has an id at once");
        let mut w = nd_sim::World::from_ron(&legacy_ron(&sim.world)).expect("a legacy save loads");
        assert_eq!(w.identity.display_name(), nd_sim::identity::UNNAMED);
        assert!(!w.identity.has_id());
        // Its sidecar from before identities reads as unnamed too.
        let old_meta: SaveMeta = serde_json::from_str(r#"{"name":"Old","day":3,"population":10,"treasury":5.0,"saved_unix":1}"#).unwrap();
        assert_eq!(old_meta.city_name(), nd_sim::identity::UNNAMED);
        assert!(old_meta.game_id.is_empty() && old_meta.bookmark.is_none());
        assert!(ensure_game_id(&mut w));
        let id = w.identity.game_id.clone();
        assert!(!ensure_game_id(&mut w), "an id is made once");
        assert_eq!(rename_city(&mut w, "  Cobalt   Reach "), "Cobalt Reach");
        let back = nd_sim::World::from_ron(&w.to_ron().unwrap()).unwrap();
        assert_eq!(back.identity.game_id, id);
        assert_eq!(back.identity.display_name(), "Cobalt Reach");
    }

    /// [identity] An old named save takes its save name as the city name;
    /// quick saves, the autosave and history entries do not.
    #[test]
    fn legacy_named_saves_take_their_name() {
        let dir = std::env::temp_dir().join(format!("nd_legacy_name_{}_{}", std::process::id(), new_game_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let typed = dir.join("Neon_Bay.ron");
        std::fs::write(meta_path(&typed), r#"{"name":"Neon Bay!","day":3,"population":10,"treasury":5.0,"saved_unix":1}"#).unwrap();
        assert_eq!(legacy_city_name(&typed).as_deref(), Some("Neon Bay!"));
        assert_eq!(legacy_city_name(&dir.join("Old_Town.ron")).as_deref(), Some("Old Town"), "no sidecar: the file name");
        assert_eq!(legacy_city_name(&dir.join("city.ron")), None);
        assert_eq!(legacy_city_name(&dir.join("autosave.ron")), None);
        assert_eq!(legacy_city_name(&dir.join("city-000001700000-day3.ron")), None);
        assert_eq!(legacy_city_name(&dir.join("history").join("g").join("000000000001000-day3.ron")), None);
        // Loaded: the city takes it. (A city played past its first day: an
        // empty day-one save without an id is a starting city, below.)
        let mut sim0 = Sim::new();
        sim0.world.clock.tick = 2 * 1440 + 30;
        let legacy = dir.join("Old_Town.ron");
        std::fs::write(&legacy, legacy_ron(&sim0.world)).unwrap();
        let mut sim = Sim::new();
        let msg = load(&legacy, &mut sim).unwrap();
        assert!(msg.starts_with("loaded"), "{msg}");
        assert_eq!(sim.world.identity.name, "Old Town");
        assert!(!sim.world.identity.has_id(), "the id still comes with the next save");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// [identity] An example city at its first day (no id, nobody living
    /// there: the bundled Perfect AI City) loads as a new game with its own
    /// id and a new name; a player's fresh day-one save loads as itself.
    #[test]
    fn example_cities_load_as_new_games() {
        let dir = std::env::temp_dir().join(format!("nd_starter_{}_{}", std::process::id(), new_game_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut example = Sim::new();
        example.world.identity = nd_sim::CityIdentity { name: "Perfect AI City".into(), game_id: String::new() };
        let path = dir.join("Perfect_AI_City.ron");
        example.save(&path).unwrap();
        let mut sim = Sim::new();
        let msg = load(&path, &mut sim).unwrap();
        assert!(msg.starts_with("new game"), "{msg}");
        assert!(sim.world.identity.has_id());
        assert!(!sim.world.identity.name.is_empty() && sim.world.identity.name != "Perfect AI City", "{}", sim.world.identity.name);
        let first = sim.world.identity.clone();
        load(&path, &mut sim).unwrap();
        assert_ne!(sim.world.identity.game_id, first.game_id, "each start is its own game");
        // The example written with an id, under a starting town's name: still a starter.
        example.world.identity.game_id = new_game_id();
        example.save(&path).unwrap();
        load(&path, &mut sim).unwrap();
        assert_ne!(sim.world.identity.name, "Perfect AI City");
        // A player's own day-one city loads as itself.
        let mut own = Sim::new();
        own.set_city_name("Cobalt Reach");
        let own_path = dir.join("Cobalt_Reach.ron");
        own.save(&own_path).unwrap();
        let msg = load(&own_path, &mut sim).unwrap();
        assert!(msg.starts_with("loaded"), "{msg}");
        assert_eq!(sim.world.identity, own.world.identity);
        // And a played example (people, later days) keeps its name.
        example.world.clock.tick = 3 * 1440;
        assert!(starter_of(&example.world).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// [identity] Grouping by city name: newest group first, unnamed saves
    /// together.
    #[test]
    fn saves_group_by_city() {
        let slot = |city: Option<&str>, n: &str| Slot {
            path: PathBuf::from(format!("saves/{n}.ron")),
            label: n.into(),
            kind: if city.is_some_and(|c| !c.is_empty()) { SlotKind::Named } else { SlotKind::Autosave },
            modified: None,
            meta: city.map(|c| SaveMeta { city: c.into(), ..Default::default() }),
            picture: None,
        };
        let slots = vec![slot(Some("Neon Bay"), "a"), slot(None, "b"), slot(Some("Iron Vale"), "c"), slot(Some("Neon Bay"), "d"), slot(Some(""), "e")];
        let g = group_by_city(&slots);
        let names: Vec<&str> = g.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(names, vec!["Neon Bay", nd_sim::identity::UNNAMED, "Iron Vale"]);
        assert_eq!(g[0].1, vec![0, 3]);
        assert_eq!(g[1].1, vec![1, 4]);
        // An old named save groups under the name it was saved under.
        let old = Slot { path: PathBuf::from("saves/Old_Town.ron"), label: "Old Town".into(), kind: SlotKind::Named, modified: None, meta: None, picture: None };
        assert_eq!(old.city(), "Old Town");
    }

    /// [title] Games group by id (two games of one name stay apart), by
    /// name without one; history entries join their game; newest first.
    #[test]
    fn saves_group_into_games() {
        let t = |s: u64| Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(s));
        let slot = |n: &str, city: &str, id: &str, kind: SlotKind, at: u64| Slot {
            path: PathBuf::from(format!("saves/{n}.ron")),
            label: n.into(),
            kind,
            modified: t(at),
            meta: Some(SaveMeta { city: city.into(), game_id: id.into(), day: at, ..Default::default() }),
            picture: None,
        };
        let slots = vec![
            slot("city", "Neon Bay", "g2", SlotKind::Latest, 50),
            slot("Neon_Bay", "Neon Bay", "g1", SlotKind::Named, 40),
            slot("autosave", "Neon Bay", "g2", SlotKind::Autosave, 30),
            slot("Old", "Old Town", "", SlotKind::Named, 10),
        ];
        let entry = |id: &str, day: u64, mark: Option<&str>| crate::ui::history::Entry { path: PathBuf::from(format!("saves/history/{id}/{day}.ron")), meta: SaveMeta { day, city: "Neon Bay".into(), game_id: id.into(), bookmark: mark.map(String::from), ..Default::default() } };
        let history = vec![("g1".to_string(), vec![(entry("g1", 3, None), t(60)), (entry("g1", 2, Some("bridge")), t(20))])];
        let g = games(&slots, &history);
        let keys: Vec<&str> = g.iter().map(|g| g.key.as_str()).collect();
        assert_eq!(keys, vec!["g1", "g2", "city:Old Town"], "newest game first; same name, two games");
        assert_eq!(g[0].states.len(), 3);
        assert_eq!(g[0].states[0].kind, StateKind::History);
        assert_eq!(g[0].states[2].kind, StateKind::Marked);
        assert_eq!(g[0].states[2].label, "★ bridge");
        assert_eq!(g[1].states.iter().map(|s| s.kind).collect::<Vec<_>>(), vec![StateKind::Latest, StateKind::Autosave]);
        assert_eq!(g[2].city, "Old Town");
    }

    #[test]
    fn kinds_by_file_name() {
        assert_eq!(slot_kind(Path::new("saves/city.ron")), SlotKind::Latest);
        assert_eq!(slot_kind(Path::new("saves/autosave.ron")), SlotKind::Autosave);
        assert_eq!(slot_kind(Path::new("saves/city-000001700000-day3.ron")), SlotKind::Dated);
        assert_eq!(slot_kind(Path::new("saves/Neon_Bay.ron")), SlotKind::Named);
        assert_eq!(meta_path(Path::new("saves/Neon_Bay.ron")), PathBuf::from("saves/Neon_Bay.meta.json"));
        // [r23-saves]
        assert_eq!(slot_kind(Path::new("saves/autosave.2.ron")), SlotKind::Autosave);
        assert_eq!(slot_label(Path::new("saves/autosave.2.ron")), "Older autosave 2");
        assert_eq!(slot_kind(Path::new("saves/rescue-000001700000-day9.ron")), SlotKind::Rescue);
        assert_eq!(slot_label(Path::new("saves/rescue-000001700000-day9.ron")), "Rescue save, day 9");
        assert_eq!(slot_kind(Path::new("saves/autosave.x.ron")), SlotKind::Named);
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nd_{tag}_{}_{}", std::process::id(), new_game_id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// [r23-saves] Autosaves step down and only the newest `kept` stay,
    /// each with its sidecar and picture; lowering the setting drops the rest.
    #[test]
    fn autosaves_rotate_keeping_the_newest() {
        let dir = temp_dir("autorotate");
        let write = |tag: &str| {
            for f in save_files(&autosave_path(&dir, 0)) {
                std::fs::write(f, tag).unwrap();
            }
        };
        for tag in ["a", "b", "c", "d"] {
            rotate_autosaves(&dir, 3);
            write(tag);
        }
        let read = |n: usize| std::fs::read_to_string(autosave_path(&dir, n)).ok();
        assert_eq!((read(0).as_deref(), read(1).as_deref(), read(2).as_deref(), read(3)), (Some("d"), Some("c"), Some("b"), None));
        assert_eq!(std::fs::read_to_string(meta_path(&autosave_path(&dir, 2))).unwrap(), "b", "sidecars move with their saves");
        assert!(autosave_path(&dir, 1).with_extension("png").exists());
        rotate_autosaves(&dir, 1);
        assert!(!autosave_path(&dir, 1).exists() && !autosave_path(&dir, 2).exists(), "kept 1: only autosave.ron, about to be written over");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// [r23-saves] A rescue save is a new file beside the saves (never one
    /// of them), loads, groups with its game, and only the newest few stay.
    #[test]
    fn rescue_saves_are_new_files_and_load() {
        let dir = temp_dir("rescue");
        let mut sim = Sim::new();
        assert_eq!(write_rescue_in(&dir, &sim.world), None, "an empty city: nothing to rescue");
        sim.seed_demo_district();
        sim.set_city_name("Rescue Bay");
        ensure_game_id(&mut sim.world);
        sim.step_ticks(5);
        std::fs::write(dir.join("city.ron"), "not touched").unwrap();
        let mut written = Vec::new();
        for _ in 0..RESCUES_KEPT + 1 {
            written.push(write_rescue_in(&dir, &sim.world).expect("written"));
        }
        assert_eq!(std::fs::read_to_string(dir.join("city.ron")).unwrap(), "not touched");
        let left: Vec<_> = written.iter().filter(|p| p.exists()).collect();
        assert_eq!(left.len(), RESCUES_KEPT, "the oldest went");
        assert!(!written[0].exists());
        let meta = read_meta(&written[RESCUES_KEPT]).expect("a sidecar");
        assert_eq!((meta.city.as_str(), meta.game_id.as_str()), ("Rescue Bay", sim.world.identity.game_id.as_str()));
        let mut other = Sim::new();
        load(&written[RESCUES_KEPT], &mut other).expect("a rescue save loads");
        assert_eq!(other.world.clock.tick, sim.world.clock.tick);
        assert_eq!(other.world.buildings.len(), sim.world.buildings.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// [r23-saves] Delete takes the save, its sidecar and picture, only
    /// inside the saves folder; renaming a city rewrites every sidecar.
    #[test]
    fn saves_delete_and_rename() {
        let dir = temp_dir("delete");
        let outside = temp_dir("outside").join("keep.ron");
        std::fs::write(&outside, "keep").unwrap();
        let a = dir.join("a.ron");
        for f in save_files(&a) {
            std::fs::write(f, "x").unwrap();
        }
        let entry = dir.join("history").join("g1").join("1-day2.ron");
        std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
        std::fs::write(&entry, "x").unwrap();
        assert!(delete_save_in(&dir, &outside).is_err(), "never outside the saves folder");
        assert!(outside.exists());
        assert!(delete_save_in(&dir, &meta_path(&a)).is_err(), "only .ron saves");
        delete_save_in(&dir, &a).unwrap();
        assert!(save_files(&a).iter().all(|f| !f.exists()));
        delete_save_in(&dir, &entry).unwrap();
        assert!(!entry.parent().unwrap().exists(), "an emptied history folder goes");
        assert!(dir.join("history").exists());
        // Rename a city: every save's sidecar.
        let (b, c) = (dir.join("b.ron"), dir.join("c.ron"));
        std::fs::write(&b, "x").unwrap();
        std::fs::write(&c, "x").unwrap();
        std::fs::write(meta_path(&b), serde_json::to_string(&SaveMeta { city: "Old".into(), game_id: "g2".into(), day: 4, ..Default::default() }).unwrap()).unwrap();
        let state = |path: &Path, kind| SaveState { path: path.to_path_buf(), label: String::new(), kind, modified: None, meta: read_meta(path), picture: path.with_extension("png") };
        let game = Game { key: "g2".into(), city: "Old".into(), states: vec![state(&b, StateKind::Named), state(&c, StateKind::Latest)] };
        assert!(rename_game(&game, "  ").is_err());
        let r = rename_game(&game, "New Harbour").unwrap();
        assert!(r.starts_with("New Harbour") && r.contains("1 save with no readable figures"), "{r}");
        let mb = read_meta(&b).unwrap();
        assert_eq!((mb.city.as_str(), mb.day, mb.game_id.as_str()), ("New Harbour", 4, "g2"), "the rest of the sidecar stays");
        assert!(read_meta(&c).is_none(), "a save without a sidecar is left alone (no day-0 sidecar)");
        // The legacy "Unnamed city" group: no city-wide rename or delete.
        let mixed = Game { key: format!("city:{}", nd_sim::identity::UNNAMED), city: nd_sim::identity::UNNAMED.into(), states: vec![state(&b, StateKind::Named)] };
        assert!(rename_game(&mixed, "X").is_err() && delete_game_in(&dir, &mixed).is_err());
        assert!(b.exists());
        rename_save(&state(&b, StateKind::Named), "Before the bridge").unwrap();
        assert_eq!(read_meta(&b).unwrap().name, "Before the bridge");
        assert!(rename_save(&state(&c, StateKind::Latest), "x").is_err(), "a quick save has no name of its own");
        assert_eq!(delete_game_in(&dir, &game).unwrap(), 2);
        assert!(!b.exists() && !c.exists() && !meta_path(&b).exists());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(outside.parent().unwrap());
    }

    /// [r23-saves] Building while paused is unsaved work; a save clears it.
    #[test]
    fn edits_while_paused_are_unsaved_work() {
        let dir = temp_dir("unsaved");
        let mut sim = Sim::new();
        sim.seed_demo_district();
        sim.save(dir.join("x.ron")).unwrap();
        assert!(!sim.unsaved_work(), "just saved");
        sim.paused = true;
        sim.set_city_name("Edited While Paused");
        assert!(!sim.unsaved_play(), "no play time");
        assert!(sim.unsaved_work(), "but an edit");
        sim.save(dir.join("x.ron")).unwrap();
        assert!(!sim.unsaved_work());
        sim.step_ticks(3);
        assert!(sim.unsaved_work(), "play time");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_settings_stay_in_bounds() {
        let s = SaveSettings { autosave_minutes: f32::NAN, autosaves_kept: 0, history_kept: 0, history_spaced: 9999 }.clamped();
        assert_eq!((s.autosave_minutes, s.autosaves_kept, s.history_kept, s.history_spaced), (5.0, 1, 1, 500));
        let old: SaveSettings = ron::from_str("(autosave_minutes: 2.0)").unwrap();
        assert_eq!((old.autosave_minutes, old.autosaves_kept), (2.0, 3), "missing fields take the defaults");
    }
}
