//! [home] The game's home folder: where `saves/`, `flags/`, `screenshots/`,
//! `exports/`, `assets/` (palette and building rules), `settings.ron`,
//! `committee_settings.ron`, `building_notes.ron` and `talk_usage.ron`
//! live. Every path the game reads or writes is relative to it.
//!
//! [r23-saves] (GAP-4) It is the player's own folder, not the build
//! folder: `%APPDATA%\HEIFUNG_CITY` on Windows (`$XDG_DATA_HOME` or
//! `~/.local/share/HEIFUNG_CITY` elsewhere). AppData rather than
//! Documents: Documents is often redirected into OneDrive, which would
//! upload every save (20-25 MB each) and the committee's API key; AppData
//! is never synced to the cloud, is where Windows games keep their data,
//! and survives `cargo clean` or a moved build folder. `ND_USER_DIR`
//! stands in for that folder (tests of the move), and `ND_HOME` overrides
//! the whole choice (test instances and agents: `ND_HOME=.` keeps the
//! working directory).
//!
//! Before r23 the home was the exe's folder (cargo's `target/release`).
//! The first run with an empty user folder COPIES the player's data from
//! the exe's folder into it ([`migrate_with`]), once: nothing is moved or
//! deleted, the old files stay where they were, and `home_migration.log`
//! in the new home lists what was copied (names and sizes only). A copy
//! cut off part way resumes at the next start (`home_migration.inprogress`).
//!
//! [r23-saves] Only the player's own build (the main checkout's
//! `target/release`) uses the player's folder: any other exe started
//! without `ND_HOME` (an agent's, a test's, a worktree's, one built under
//! BUILD_CACHE) keeps its own folder as the home, as before r23, and warns.
//!
//! `main` makes the home the working directory before anything else runs,
//! so the relative paths throughout (`saves::DIR`, `flags::FLAG_FILE`, ...)
//! resolve inside it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The folder's name under the user's data folder.
pub const FOLDER: &str = "HEIFUNG_CITY";
/// Written in the new home when the one-time copy has finished: only its
/// presence means the copy is done.
pub const MIGRATION_LOG: &str = "home_migration.log";
/// [r23-saves] Written in the new home before the copy starts and removed
/// when it finishes: while it is there the copy resumes at the next start
/// (files already copied are skipped).
pub const MIGRATION_MARK: &str = "home_migration.inprogress";
/// What the game keeps in its home: folders, then files. Build output
/// beside the exe (deps, .pdb, ...) is never copied.
pub const PLAYER_DIRS: [&str; 5] = ["saves", "flags", "screenshots", "exports", "assets"];
pub const PLAYER_FILES: [&str; 4] = ["settings.ron", "committee_settings.ron", "building_notes.ron", "talk_usage.ron"];
/// [r23-saves] What the one-time copy takes: not `assets/` (the palette and
/// building rules the old build dumped beside itself; the new home starts
/// from this build's, so built-in changes show).
const COPIED_DIRS: [&str; 4] = ["saves", "flags", "screenshots", "exports"];
/// Room left on the new home's drive after the copy, at least.
const SPARE_BYTES: u64 = 2 << 30;
/// [r23-saves] The source checkout this exe was built from (`crates/nd_app`
/// up two): the player's own build is `<it>/target/release`.
const BUILD_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The player's data folder for this OS (`%APPDATA%\HEIFUNG_CITY`), or
/// `ND_USER_DIR` when set. None when the OS gives no such folder.
pub fn user_dir() -> Option<PathBuf> {
    user_dir_from(|k| std::env::var_os(k).map(PathBuf::from).filter(|p| !p.as_os_str().is_empty()))
}

fn user_dir_from(var: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    if let Some(p) = var("ND_USER_DIR") {
        return Some(p);
    }
    if cfg!(windows) {
        return var("APPDATA").map(|a| a.join(FOLDER));
    }
    var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local").join("share"))).map(|d| d.join(FOLDER))
}

/// The home folder for an `ND_HOME` value, the user folder and the exe's
/// path: `ND_HOME` if set and not blank (relative to `cwd`), else the user
/// folder, else the exe's folder, else `cwd`.
pub fn resolve(nd_home: Option<&str>, user: Option<&Path>, exe: Option<&Path>, cwd: &Path) -> PathBuf {
    if let Some(h) = nd_home.map(str::trim).filter(|h| !h.is_empty()) {
        let p = Path::new(h);
        return if p.is_absolute() { p.to_path_buf() } else { cwd.join(p) };
    }
    if let Some(u) = user {
        return if u.is_absolute() { u.to_path_buf() } else { cwd.join(u) };
    }
    exe_dir(exe).unwrap_or_else(|| cwd.to_path_buf())
}

fn exe_dir(exe: Option<&Path>) -> Option<PathBuf> {
    exe.and_then(Path::parent).filter(|d| !d.as_os_str().is_empty()).map(Path::to_path_buf)
}

/// A path for comparing: absolute when it can be, `/` separators, no `.`
/// or `..`, no trailing `/`, lower case on Windows.
fn norm(p: &Path) -> String {
    let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let mut parts: Vec<String> = Vec::new();
    for c in p.to_string_lossy().replace('\\', "/").trim_start_matches("//?/").split('/') {
        match c {
            "." => {}
            ".." if parts.len() > 1 => {
                parts.pop();
            }
            _ => parts.push(c.to_string()),
        }
    }
    let s = parts.join("/").trim_end_matches('/').to_string();
    if cfg!(windows) { s.to_lowercase() } else { s }
}

/// [r23-saves] Whether an exe in `exe_dir` may use the player's own folder
/// (and fill it from its own folder): only the player's build, the main
/// checkout's `target/release` (`build_root` is the checkout the exe was
/// built from). An agent's or a test's exe (a git worktree under
/// `.claude/worktrees`, a `CARGO_TARGET_DIR` such as BUILD_CACHE, another
/// profile, a copy elsewhere) keeps the old exe-folder home: it must never
/// read, write or fill Harvey's saves. `Err` says why, for the log.
pub fn user_home_allowed(exe_dir: &Path, build_root: &Path) -> Result<(), String> {
    let (dir, root) = (norm(exe_dir), norm(build_root));
    for (bad, what) in [("/.claude/worktrees/", "a git worktree"), ("/build_cache/", "a BUILD_CACHE build folder")] {
        if format!("{}/", dir.to_lowercase()).contains(bad) {
            return Err(format!("{} is in {what}", exe_dir.display()));
        }
        if format!("{}/", root.to_lowercase()).contains(bad) {
            return Err(format!("this exe was built from {what} ({root})"));
        }
    }
    if dir != format!("{root}/target/release") {
        return Err(format!("{} is not this checkout's target/release ({root}/target/release)", exe_dir.display()));
    }
    Ok(())
}

/// [r23-saves] Why the home is not the player's folder this run (an
/// agent's exe, no room for the copy), for the Settings window.
static NOTE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// [r23-saves] Why the home is not the player's own folder, if it is not.
pub fn note() -> Option<String> {
    NOTE.lock().ok().and_then(|n| n.clone())
}

fn set_note(msg: String) {
    eprintln!("{msg}");
    *NOTE.lock().unwrap_or_else(|e| e.into_inner()) = Some(msg);
}

/// Make the home folder the working directory (see the module docs),
/// copying the old exe-folder home into a new, empty user folder first.
/// Returns the home and what the copy did (None: no copy), or why the
/// home could not be entered (the game then runs where it was started).
pub fn enter() -> Result<(PathBuf, Option<String>), String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().ok();
    let nd_home = std::env::var("ND_HOME").ok().filter(|h| !h.trim().is_empty());
    let old = exe_dir(exe.as_deref());
    let mut user = user_dir();
    // [r23-saves] Only the player's own build uses the player's folder
    // (ND_USER_DIR, a stand-in for tests, is always allowed).
    if nd_home.is_none() && std::env::var_os("ND_USER_DIR").is_none_or(|v| v.is_empty()) {
        if let Err(why) = old.as_deref().map_or(Err("no exe path".to_string()), |d| user_home_allowed(d, Path::new(BUILD_ROOT))) {
            set_note(format!("WARNING: ND_HOME is not set and this is not the player's build ({why}): the home is the exe's folder, not the player's folder; set ND_HOME"));
            user = None;
        }
    }
    let mut home = resolve(nd_home.as_deref(), user.as_deref(), exe.as_deref(), &cwd);
    std::fs::create_dir_all(&home).map_err(|e| format!("{}: {e}", home.display()))?;
    // The copy only when the user folder is the home (not under ND_HOME).
    let mut copied = None;
    if let (None, Some(old), Some(_)) = (&nd_home, &old, &user) {
        match migrate_with(old, &home, true) {
            Ok(c) => copied = c,
            Err(e) => {
                set_note(format!("WARNING: the old home was not copied ({e}): using the old home {} for now", old.display()));
                home = old.clone();
            }
        }
    }
    std::env::set_current_dir(&home).map_err(|e| format!("{}: {e}", home.display()))?;
    Ok((home, copied))
}

/// What the one-time copy has to do in `new`.
#[derive(Debug, PartialEq)]
enum CopyState {
    /// Finished before (the log is there), or the folder is already in use.
    Done,
    /// Started and cut off: carry on.
    Resume,
    Fresh,
}

fn copy_state(new: &Path) -> CopyState {
    if new.join(MIGRATION_LOG).exists() {
        CopyState::Done
    } else if new.join(MIGRATION_MARK).exists() {
        CopyState::Resume
    } else if PLAYER_DIRS.iter().chain(PLAYER_FILES.iter()).any(|n| new.join(n).exists()) {
        // Player data that did not come from a copy: never fill it.
        CopyState::Done
    } else {
        CopyState::Fresh
    }
}

/// [r23-saves] The background part of the copy: bytes copied, bytes in
/// all, running.
static COPY_DONE: AtomicU64 = AtomicU64::new(0);
static COPY_TOTAL: AtomicU64 = AtomicU64::new(0);
static COPYING: AtomicBool = AtomicBool::new(false);

/// [r23-saves] The one-time copy's background part (old history,
/// screenshots, exports) while it runs: (bytes copied, bytes in all). The
/// title screen shows it; pruning history and deleting cities wait for it.
pub fn copy_progress() -> Option<(u64, u64)> {
    COPYING.load(Ordering::SeqCst).then(|| (COPY_DONE.load(Ordering::Relaxed), COPY_TOTAL.load(Ordering::Relaxed)))
}

/// [r23-saves] Copy the player's data from the old home (`old`, the exe's
/// folder) into the new one, once, all of it before returning (tests; the
/// game uses [`migrate_with`] in the background). See [`migrate_with`].
#[cfg(test)]
pub fn migrate(old: &Path, new: &Path) -> Option<String> {
    migrate_with(old, new, false).ok().flatten()
}

/// [r23-saves] The one-time copy from the old home: only when the new home
/// has no player data of its own (or holds a copy cut off part way, which
/// resumes) and the old one has some. Copies, never moves; never
/// overwrites; each file goes to `<name>.part` first and is renamed when
/// whole, so a cut-off copy leaves no half file under a real name.
/// [`MIGRATION_MARK`] is written first, [`MIGRATION_LOG`] (what was copied,
/// sizes, failures) last. With `background`, the settings, flags and the
/// saves folder's own files are copied now and the rest (history,
/// screenshots, exports: several GB) on a thread ([`copy_progress`]).
/// `Err` when the new home's drive has no room for it (nothing copied).
pub fn migrate_with(old: &Path, new: &Path, background: bool) -> Result<Option<String>, String> {
    if same_dir(old, new) {
        return Ok(None);
    }
    let state = copy_state(new);
    if state == CopyState::Done {
        return Ok(None);
    }
    let present: Vec<&str> = COPIED_DIRS.iter().chain(PLAYER_FILES.iter()).copied().filter(|n| old.join(n).exists()).collect();
    if present.is_empty() {
        return Ok(None);
    }
    // Now (the title screen needs them) and later (on a thread).
    let mut first: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut later: Vec<(PathBuf, PathBuf)> = Vec::new();
    for name in &present {
        let (from, to) = (old.join(name), new.join(name));
        if !background || PLAYER_FILES.contains(name) || *name == "flags" {
            first.push((from, to));
        } else if *name == "saves" {
            for e in std::fs::read_dir(&from).into_iter().flatten().flatten() {
                let pair = (e.path(), to.join(e.file_name()));
                if e.path().is_dir() { later.push(pair) } else { first.push(pair) }
            }
        } else {
            later.push((from, to));
        }
    }
    // What is left to copy, against the room on the new home's drive.
    let need_first: u64 = first.iter().map(|(f, t)| left_to_copy(f, t)).sum();
    let need_later: u64 = later.iter().map(|(f, t)| left_to_copy(f, t)).sum();
    if let Some(free) = free_bytes(new) {
        if free < (need_first + need_later).saturating_add(SPARE_BYTES) {
            return Err(format!("{:.1} GB to copy but {:.1} GB free on the drive of {}", (need_first + need_later) as f64 / 1e9, free as f64 / 1e9, new.display()));
        }
    }
    let resumed = state == CopyState::Resume;
    let head = format!("HEIFUNG://CITY home folder: one-time copy from the old home\nfrom: {}\nto:   {}\nunix time: {}\nThe old files were copied, not moved: they are still in the old folder (it can be deleted once the game runs from here).\nassets/ (palette, building rules) was not copied: this build's are written fresh.\n", old.display(), new.display(), now_secs());
    std::fs::create_dir_all(new).map_err(|e| format!("{}: {e}", new.display()))?;
    std::fs::write(new.join(MIGRATION_MARK), format!("{head}{}\n", if resumed { "resumed" } else { "started" })).map_err(|e| format!("{}: {e}", new.display()))?;
    let mut log = Log { text: head + if resumed { "(resumed after an earlier copy was cut off)\n\n" } else { "\n" }, ..Log::default() };
    for (from, to) in &first {
        log.copy(old, from, to, &mut |_| {});
    }
    let first_summary = format!("copied {} file(s), {:.1} MB from the old home {} into {}", log.files, log.bytes as f64 / 1e6, old.display(), new.display());
    let (old, new) = (old.to_path_buf(), new.to_path_buf());
    let has_later = !later.is_empty();
    let finish = move |mut log: Log| {
        for (from, to) in &later {
            log.copy(&old, from, to, &mut |n| {
                COPY_DONE.fetch_add(n, Ordering::Relaxed);
            });
        }
        let summary = format!("copied {} file(s), {:.1} MB ({}) from the old home {} into {}{}", log.files, log.bytes as f64 / 1e6, present.join(", "), old.display(), new.display(), if log.failed > 0 { format!("; {} failed (see {MIGRATION_LOG})", log.failed) } else { String::new() });
        log.text += &format!("\n{summary}\n");
        // The log first: from then on the copy counts as done.
        if std::fs::write(new.join(MIGRATION_LOG), &log.text).is_ok() {
            let _ = std::fs::remove_file(new.join(MIGRATION_MARK));
        }
        summary
    };
    if !background || !has_later {
        return Ok(Some(finish(log)));
    }
    COPY_TOTAL.store(need_later, Ordering::Relaxed);
    COPY_DONE.store(0, Ordering::Relaxed);
    COPYING.store(true, Ordering::SeqCst);
    let spawned = std::thread::Builder::new().name("nd-home-copy".into()).spawn(move || {
        crate::crash::survivable_thread();
        let s = finish(log);
        eprintln!("home folder: {s}");
        COPYING.store(false, Ordering::SeqCst);
        crate::ui::saves::disk_changed();
    });
    if spawned.is_err() {
        COPYING.store(false, Ordering::SeqCst);
        return Ok(Some(format!("{first_summary}; the rest could not start (it resumes next time)")));
    }
    Ok(Some(format!("{first_summary}; the old history, screenshots and exports ({:.1} MB) follow in the background", need_later as f64 / 1e6)))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The copy's tally and log text.
#[derive(Default)]
struct Log {
    text: String,
    files: usize,
    bytes: u64,
    failed: usize,
}

impl Log {
    fn copy(&mut self, old: &Path, from: &Path, to: &Path, progress: &mut dyn FnMut(u64)) {
        let (f, b, errs) = copy_tree(from, to, progress);
        self.files += f;
        self.bytes += b;
        self.failed += errs.len();
        let name = from.strip_prefix(old).unwrap_or(from).display().to_string().replace('\\', "/");
        if f > 0 || !errs.is_empty() {
            self.text += &format!("{name}: {f} file{} copied, {:.1} MB\n", if f == 1 { "" } else { "s" }, b as f64 / 1e6);
        }
        for e in errs {
            self.text += &format!("  FAILED {e}\n");
        }
        crate::ui::saves::disk_changed();
    }
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Files the copy skips: half-written saves and its own unfinished parts.
fn skipped(from: &Path) -> bool {
    from.extension().is_some_and(|e| e == "tmp" || e == "part")
}

fn part_of(to: &Path) -> PathBuf {
    let mut s = to.as_os_str().to_os_string();
    s.push(".part");
    PathBuf::from(s)
}

/// Bytes under `from` that `to` does not have yet.
fn left_to_copy(from: &Path, to: &Path) -> u64 {
    let Ok(meta) = std::fs::metadata(from) else { return 0 };
    if meta.is_file() {
        return if to.exists() || skipped(from) { 0 } else { meta.len() };
    }
    std::fs::read_dir(from).into_iter().flatten().flatten().map(|e| left_to_copy(&e.path(), &to.join(e.file_name()))).sum()
}

/// Free bytes for the user on the drive of `dir` (None: unknown).
#[cfg(windows)]
fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(dir: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut avail = 0u64;
    // SAFETY: a NUL-terminated wide path and one out-pointer; the others may be null.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(avail)
}

#[cfg(not(windows))]
fn free_bytes(_dir: &Path) -> Option<u64> {
    None
}

/// Copy a file or a folder (recursively) to `to`, skipping anything that
/// already exists there and half-written `.tmp` files; each file is
/// written as `<to>.part` and renamed when whole. Returns the files
/// copied, their bytes and the failures (paths and errors; never
/// contents); `progress` hears each file's bytes.
fn copy_tree(from: &Path, to: &Path, progress: &mut dyn FnMut(u64)) -> (usize, u64, Vec<String>) {
    let mut out = (0, 0, Vec::new());
    let Ok(meta) = std::fs::metadata(from) else { return out };
    if meta.is_file() {
        if to.exists() || skipped(from) {
            return out;
        }
        if let Some(parent) = to.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let part = part_of(to);
        match std::fs::copy(from, &part).and_then(|n| std::fs::rename(&part, to).map(|()| n)) {
            Ok(n) => {
                out.0 += 1;
                out.1 += n;
                progress(n);
            }
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                out.2.push(format!("{}: {e}", from.display()));
            }
        }
        return out;
    }
    if let Err(e) = std::fs::create_dir_all(to) {
        out.2.push(format!("{}: {e}", to.display()));
        return out;
    }
    let Ok(rd) = std::fs::read_dir(from) else { return out };
    for entry in rd.flatten() {
        let (f, b, e) = copy_tree(&entry.path(), &to.join(entry.file_name()), progress);
        out.0 += f;
        out.1 += b;
        out.2.extend(e);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_the_user_folder_unless_nd_home_says() {
        let cwd = Path::new("/work/repo");
        let exe = Path::new("/games/nd/target/release/heifung_city.exe");
        let user = std::env::temp_dir().join(FOLDER);
        assert_eq!(resolve(None, Some(&user), Some(exe), cwd), user, "the user folder by default");
        assert_eq!(resolve(None, None, Some(exe), cwd), PathBuf::from("/games/nd/target/release"), "no user folder: the exe's");
        assert_eq!(resolve(Some("  "), None, Some(exe), cwd), PathBuf::from("/games/nd/target/release"), "blank is unset");
        assert_eq!(resolve(Some("."), Some(&user), Some(exe), cwd), cwd.join("."));
        assert_eq!(resolve(Some("mine"), Some(&user), Some(exe), cwd), cwd.join("mine"));
        let abs = std::env::temp_dir();
        assert_eq!(resolve(Some(abs.to_str().unwrap()), Some(&user), Some(exe), cwd), abs);
        assert_eq!(resolve(None, None, None, cwd), cwd);
        assert_eq!(resolve(None, None, Some(Path::new("heifung_city.exe")), cwd), cwd, "no folder in the exe path");
    }

    #[test]
    fn user_folder_comes_from_the_os_or_nd_user_dir() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| PathBuf::from(v));
        assert_eq!(user_dir_from(env(&[("ND_USER_DIR", "/t/u"), ("APPDATA", "/a")])), Some(PathBuf::from("/t/u")));
        if cfg!(windows) {
            assert_eq!(user_dir_from(env(&[("APPDATA", "C:/Users/x/AppData/Roaming")])), Some(PathBuf::from("C:/Users/x/AppData/Roaming").join(FOLDER)));
            assert_eq!(user_dir_from(env(&[])), None);
        }
    }

    /// The old home is copied once, file for file, and left as it was; a
    /// second run (or a home that has data) copies nothing.
    #[test]
    fn the_old_home_is_copied_once_and_kept() {
        let base = std::env::temp_dir().join(format!("nd_home_migrate_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (old, new) = (base.join("old"), base.join("new"));
        std::fs::create_dir_all(old.join("saves/history/g1")).unwrap();
        std::fs::create_dir_all(old.join("flags")).unwrap();
        std::fs::create_dir_all(old.join("deps")).unwrap();
        std::fs::write(old.join("saves/city.ron"), "city").unwrap();
        std::fs::write(old.join("saves/history/g1/1-day2.ron"), "entry").unwrap();
        std::fs::write(old.join("saves/x.ron.123-0.tmp"), "half").unwrap();
        std::fs::write(old.join("flags/claude_flags.jsonl"), "{}\n").unwrap();
        std::fs::write(old.join("settings.ron"), "()").unwrap();
        std::fs::write(old.join("deps/libfoo.rlib"), "build output").unwrap();
        std::fs::write(old.join("heifung_city.exe"), "exe").unwrap();
        let summary = migrate(&old, &new).expect("copied");
        assert!(summary.contains("copied 4 file(s)"), "{summary}");
        assert_eq!(std::fs::read_to_string(new.join("saves/history/g1/1-day2.ron")).unwrap(), "entry");
        assert_eq!(std::fs::read_to_string(new.join("flags/claude_flags.jsonl")).unwrap(), "{}\n");
        assert!(new.join("settings.ron").exists());
        assert!(!new.join("deps").exists() && !new.join("heifung_city.exe").exists(), "build output stays");
        assert!(!new.join("saves/x.ron.123-0.tmp").exists(), "half-written files stay");
        assert!(new.join(MIGRATION_LOG).exists());
        // The old home is untouched.
        assert_eq!(std::fs::read_to_string(old.join("saves/city.ron")).unwrap(), "city");
        assert!(old.join("settings.ron").exists());
        // Once only.
        std::fs::write(old.join("saves/new.ron"), "later").unwrap();
        assert_eq!(migrate(&old, &new), None);
        assert!(!new.join("saves/new.ron").exists());
        // A user folder that already has saves is never filled from an old home.
        let other = base.join("other");
        std::fs::create_dir_all(other.join("saves")).unwrap();
        assert_eq!(migrate(&old, &other), None);
        // Nothing to copy: nothing written.
        let empty = base.join("empty_old");
        std::fs::create_dir_all(&empty).unwrap();
        assert_eq!(migrate(&empty, &base.join("new2")), None);
        assert!(!base.join("new2").join(MIGRATION_LOG).exists());
        let _ = std::fs::remove_dir_all(&base);
    }
    /// [r23-saves] Only the main checkout's target/release may use the
    /// player's folder: worktrees, BUILD_CACHE targets, other profiles and
    /// copies elsewhere keep their exe folder.
    #[test]
    fn only_the_players_build_uses_the_player_folder() {
        let root = Path::new("C:/CODE/Neon_District");
        assert_eq!(user_home_allowed(Path::new("C:/CODE/Neon_District/target/release"), root), Ok(()));
        assert_eq!(user_home_allowed(Path::new("C:\\CODE\\Neon_District\\target\\release\\"), root), Ok(()), "backslashes and a trailing slash");
        if cfg!(windows) {
            assert_eq!(user_home_allowed(Path::new("c:/code/neon_district/target/release"), Path::new("C:/CODE/Neon_District/crates/nd_app/../..")), Ok(()), "case and .. as BUILD_ROOT has them");
        }
        for agent in [
            "Q:/BUILD_CACHE/Heifung_District/targets/r23-saves/release",
            "Q:/BUILD_CACHE/Heifung_District/targets/r23-saves/fast",
            "Q:/BUILD_CACHE/Heifung_District/runs/r23-saves",
            "Q:/BUILD_CACHE/Heifung_District/delivery",
            "C:/CODE/Neon_District/.claude/worktrees/r23-saves/target/release",
            "C:/CODE/Neon_District/target/fast",
            "C:/CODE/Neon_District/target/debug",
            "C:/CODE/Neon_District/target/release/deps",
            "D:/games/heifung",
        ] {
            assert!(user_home_allowed(Path::new(agent), root).is_err(), "{agent}");
        }
        // An exe built in a worktree, even in its own target/release.
        let wt = Path::new("C:/CODE/Neon_District/.claude/worktrees/x");
        assert!(user_home_allowed(&wt.join("target/release"), wt).is_err());
        // A checkout under BUILD_CACHE.
        let bc = Path::new("Q:/BUILD_CACHE/src");
        assert!(user_home_allowed(&bc.join("target/release"), bc).is_err());
    }

    /// [r23-saves] A copy cut off part way (the mark there, no log) resumes
    /// next time and skips what it already has; a half-copied file
    /// (`.part`) never counts as copied.
    #[test]
    fn a_cut_off_copy_resumes() {
        let base = std::env::temp_dir().join(format!("nd_home_resume_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (old, new) = (base.join("old"), base.join("new"));
        std::fs::create_dir_all(old.join("saves/history/g1")).unwrap();
        std::fs::write(old.join("saves/city.ron"), "city").unwrap();
        std::fs::write(old.join("saves/history/g1/1-day2.ron"), "entry").unwrap();
        std::fs::write(old.join("saves/history/g1/2-day3.ron"), "entry3").unwrap();
        std::fs::write(old.join("settings.ron"), "()").unwrap();
        // The earlier run: mark written, two files in, one cut off half way.
        std::fs::create_dir_all(new.join("saves/history/g1")).unwrap();
        std::fs::write(new.join(MIGRATION_MARK), "started").unwrap();
        std::fs::write(new.join("settings.ron"), "()").unwrap();
        std::fs::write(new.join("saves/city.ron"), "city").unwrap();
        std::fs::write(new.join("saves/history/g1/2-day3.ron.part"), "ent").unwrap();
        assert_eq!(copy_state(&new), CopyState::Resume);
        let summary = migrate(&old, &new).expect("resumed");
        assert!(summary.contains("copied 2 file(s)"), "{summary}");
        assert_eq!(std::fs::read_to_string(new.join("saves/history/g1/2-day3.ron")).unwrap(), "entry3");
        assert_eq!(std::fs::read_to_string(new.join("saves/history/g1/1-day2.ron")).unwrap(), "entry");
        assert!(!new.join("saves/history/g1/2-day3.ron.part").exists() || std::fs::read_to_string(new.join("saves/history/g1/2-day3.ron")).unwrap() == "entry3");
        assert!(new.join(MIGRATION_LOG).exists() && !new.join(MIGRATION_MARK).exists(), "done: log in, mark gone");
        assert_eq!(copy_state(&new), CopyState::Done);
        assert_eq!(migrate(&old, &new), None);
        // A fresh copy writes the mark before anything else: a folder with
        // only data and no mark or log is never filled (in use).
        let used = base.join("used");
        std::fs::create_dir_all(used.join("flags")).unwrap();
        assert_eq!(copy_state(&used), CopyState::Done);
        // The background copy: the first part now, the history after.
        let bg = base.join("bg");
        let first = migrate_with(&old, &bg, true).unwrap().expect("copied");
        assert!(first.contains("follow in the background"), "{first}");
        assert!(bg.join("saves/city.ron").exists() && bg.join("settings.ron").exists());
        let t = std::time::Instant::now();
        while copy_progress().is_some() && t.elapsed().as_secs() < 20 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(bg.join(MIGRATION_LOG).exists() && !bg.join(MIGRATION_MARK).exists());
        assert_eq!(std::fs::read_to_string(bg.join("saves/history/g1/2-day3.ron")).unwrap(), "entry3");
        let _ = std::fs::remove_dir_all(&base);
    }
}
