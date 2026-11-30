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
//! the exe's folder into it ([`migrate`]), once: nothing is moved or
//! deleted, the old files stay where they were, and `home_migration.log`
//! in the new home lists what was copied (names and sizes only).
//!
//! `main` makes the home the working directory before anything else runs,
//! so the relative paths throughout (`saves::DIR`, `flags::FLAG_FILE`, ...)
//! resolve inside it.

use std::path::{Path, PathBuf};

/// The folder's name under the user's data folder.
pub const FOLDER: &str = "HEIFUNG_CITY";
/// Written in the new home by the one-time copy (and its presence means
/// the copy is done).
pub const MIGRATION_LOG: &str = "home_migration.log";
/// What the game keeps in its home and the copy takes from the old one:
/// folders, then files. Build output beside the exe (deps, .pdb, ...) is
/// never copied.
pub const PLAYER_DIRS: [&str; 5] = ["saves", "flags", "screenshots", "exports", "assets"];
pub const PLAYER_FILES: [&str; 4] = ["settings.ron", "committee_settings.ron", "building_notes.ron", "talk_usage.ron"];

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

/// Make the home folder the working directory (see the module docs),
/// copying the old exe-folder home into a new, empty user folder first.
/// Returns the home and what the copy did (None: no copy), or why the
/// home could not be entered (the game then runs where it was started).
pub fn enter() -> Result<(PathBuf, Option<String>), String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().ok();
    let nd_home = std::env::var("ND_HOME").ok();
    let user = user_dir();
    let home = resolve(nd_home.as_deref(), user.as_deref(), exe.as_deref(), &cwd);
    std::fs::create_dir_all(&home).map_err(|e| format!("{}: {e}", home.display()))?;
    // The copy only when the user folder is the home (not under ND_HOME).
    let copied = match (nd_home.as_deref().map(str::trim).filter(|h| !h.is_empty()), exe_dir(exe.as_deref())) {
        (None, Some(old)) if user.is_some() => migrate(&old, &home),
        _ => None,
    };
    std::env::set_current_dir(&home).map_err(|e| format!("{}: {e}", home.display()))?;
    Ok((home, copied))
}

/// Whether `home` already holds the player's data (or a finished copy).
fn has_player_data(home: &Path) -> bool {
    home.join(MIGRATION_LOG).exists() || PLAYER_DIRS.iter().chain(PLAYER_FILES.iter()).any(|n| home.join(n).exists())
}

/// [r23-saves] Copy the player's data from the old home (`old`, the exe's
/// folder) into the new one, once: only when the new home has none of it
/// and the old one has some. Copies, never moves; never overwrites; writes
/// [`MIGRATION_LOG`] (what was copied, sizes, failures) in the new home.
/// Returns a one-line summary, or None when there was nothing to do.
pub fn migrate(old: &Path, new: &Path) -> Option<String> {
    if same_dir(old, new) || has_player_data(new) {
        return None;
    }
    let present: Vec<&str> = PLAYER_DIRS.iter().chain(PLAYER_FILES.iter()).copied().filter(|n| old.join(n).exists()).collect();
    if present.is_empty() {
        return None;
    }
    let mut log = format!("HEIFUNG://CITY home folder: one-time copy from the old home\nfrom: {}\nto:   {}\nunix time: {}\nThe old files were copied, not moved: they are still in the old folder.\n\n", old.display(), new.display(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()));
    let (mut files, mut bytes, mut failed) = (0usize, 0u64, 0usize);
    for name in &present {
        let (f, b, errs) = copy_tree(&old.join(name), &new.join(name));
        files += f;
        bytes += b;
        failed += errs.len();
        log += &format!("{name}: {f} file{} copied, {:.1} MB\n", if f == 1 { "" } else { "s" }, b as f64 / 1e6);
        for e in errs {
            log += &format!("  FAILED {e}\n");
        }
    }
    let summary = format!("copied {files} file(s), {:.1} MB ({}) from the old home {} into {}{}", bytes as f64 / 1e6, present.join(", "), old.display(), new.display(), if failed > 0 { format!("; {failed} failed (see {MIGRATION_LOG})") } else { String::new() });
    log += &format!("\n{summary}\n");
    let _ = std::fs::write(new.join(MIGRATION_LOG), log);
    Some(summary)
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Copy a file or a folder (recursively) to `to`, skipping anything that
/// already exists there and half-written `.tmp` files. Returns the files
/// copied, their bytes and the failures (paths and errors; never contents).
fn copy_tree(from: &Path, to: &Path) -> (usize, u64, Vec<String>) {
    let mut out = (0, 0, Vec::new());
    let Ok(meta) = std::fs::metadata(from) else { return out };
    if meta.is_file() {
        if to.exists() || from.extension().is_some_and(|e| e == "tmp") {
            return out;
        }
        if let Some(parent) = to.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match std::fs::copy(from, to) {
            Ok(n) => {
                out.0 += 1;
                out.1 += n;
            }
            Err(e) => out.2.push(format!("{}: {e}", from.display())),
        }
        return out;
    }
    if let Err(e) = std::fs::create_dir_all(to) {
        out.2.push(format!("{}: {e}", to.display()));
        return out;
    }
    let Ok(rd) = std::fs::read_dir(from) else { return out };
    for entry in rd.flatten() {
        let (f, b, e) = copy_tree(&entry.path(), &to.join(entry.file_name()));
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
}
