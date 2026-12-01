//! "My places": the folder of saved site files.
//!
//! Converting only previews. A place exists once it is **saved** here:
//! - the folder is `sites` inside the game's home
//!   (`%APPDATA%/HEIFUNG_CITY/sites`, the folder the game's New Game "Real
//!   place" list reads), or `WI_PLACES` when that is set;
//! - **Save** writes `<coordinates>_<size>km.hfsite`; **Save as new
//!   version** writes `<coordinates>_<size>km_v2.hfsite` (the next free
//!   number) or `..._<name>.hfsite`, so trying settings never replaces a
//!   saved place;
//! - a small picture of each place is kept in `thumbs/` beside the files;
//! - site files found in the tool's old output folder can be **copied** in
//!   (never moved; nothing in the old folder is changed).
//!
//! No window code here: the app and the tests both use it.

use crate::preview::{ColorGrid, Image, Layers};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use wi_site::Site;

/// Side of a thumbnail, pixels.
pub const THUMB_PX: u32 = 96;
/// Written into the places folder once the import of old files was offered
/// and answered, so the offer is made once.
const OFFER_DONE: &str = "import_offer_done.txt";

/// The places folder: `WI_PLACES`, else `%APPDATA%/HEIFUNG_CITY/sites`
/// (`./sites` when there is no `APPDATA`).
pub fn places_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("WI_PLACES").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    match std::env::var_os("APPDATA").filter(|p| !p.is_empty()) {
        Some(a) => PathBuf::from(a).join("HEIFUNG_CITY").join("sites"),
        None => PathBuf::from("sites"),
    }
}

/// Where the tool saved site files before there was a places folder
/// (`WI_OLD_PLACES` to point somewhere else).
pub fn old_dir() -> PathBuf {
    std::env::var_os("WI_OLD_PLACES").filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(crate::RUNS_DIR))
}

/// One saved place, from its file's header.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub path: PathBuf,
    /// File name without the extension.
    pub stem: String,
    /// The site's own name: its coordinates.
    pub label: String,
    pub lat: f64,
    pub lon: f64,
    pub size_m: f64,
    pub far_radius_m: f64,
    pub modified: Option<SystemTime>,
    pub bytes: u64,
}

impl Place {
    pub fn area(&self) -> wi_site::Area {
        let mut a = wi_site::Area::new(self.lat, self.lon, self.size_m);
        a.far_radius_m = self.far_radius_m;
        a
    }

    /// "2026-12-01 09:14 UTC", or "" when the file has no date.
    pub fn date(&self) -> String {
        self.modified.map(format_date).unwrap_or_default()
    }
}

fn site_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case(wi_site::EXTENSION))).collect(),
        Err(_) => Vec::new(),
    };
    v.sort();
    v
}

/// The saved places in `dir`, newest first. Files that are not site files
/// (a bad header) are left out.
pub fn list(dir: &Path) -> Vec<Place> {
    let mut out: Vec<Place> = site_files(dir)
        .into_iter()
        .filter_map(|path| {
            let h = wi_site::read_header(&path).ok()?;
            let meta = std::fs::metadata(&path).ok();
            Some(Place {
                stem: path.file_stem()?.to_string_lossy().into_owned(),
                label: h.name,
                lat: h.area.center_lat_deg,
                lon: h.area.center_lon_deg,
                size_m: h.area.size_m,
                far_radius_m: h.area.far_radius_m,
                modified: meta.as_ref().and_then(|m| m.modified().ok()),
                bytes: meta.map_or(0, |m| m.len()),
                path,
            })
        })
        .collect();
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.stem.cmp(&b.stem)));
    out
}

/// The file a plain **Save** of this site writes.
pub fn default_path(dir: &Path, site: &Site) -> PathBuf {
    dir.join(format!("{}.{}", crate::file_stem(site), wi_site::EXTENSION))
}

/// Letters, digits, `.`, `-` and `_` only, at most 40 characters.
pub fn safe_name(s: &str) -> String {
    let t: String = s.trim().chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' }).take(40).collect();
    t.trim_matches(|c| c == '_' || c == '.').to_string()
}

/// The file **Save as new version** writes: with a name,
/// `<stem>_<name>.hfsite` (a bare number becomes `v<number>`); without one
/// the next free `<stem>_v2`, `_v3`... Never an existing file.
pub fn version_path(dir: &Path, site: &Site, name: &str) -> anyhow::Result<PathBuf> {
    let stem = crate::file_stem(site);
    let name = safe_name(name);
    if !name.is_empty() {
        let name = if name.chars().all(|c| c.is_ascii_digit()) { format!("v{name}") } else { name };
        let p = dir.join(format!("{stem}_{name}.{}", wi_site::EXTENSION));
        anyhow::ensure!(!p.exists(), "{} exists already: choose another name", p.file_name().unwrap_or_default().to_string_lossy());
        return Ok(p);
    }
    for n in 2..10_000 {
        let p = dir.join(format!("{stem}_v{n}.{}", wi_site::EXTENSION));
        if !p.exists() {
            return Ok(p);
        }
    }
    anyhow::bail!("no free version number for {stem}")
}

/// Where the thumbnail of a site file lives.
pub fn thumb_path(site_file: &Path) -> PathBuf {
    let dir = site_file.parent().unwrap_or(Path::new("."));
    dir.join("thumbs").join(format!("{}.png", site_file.file_stem().unwrap_or_default().to_string_lossy()))
}

/// A small plan picture of a site.
pub fn thumbnail(site: &Site) -> Image {
    let plan = ColorGrid::new(site, Layers::default()).plan_image();
    let mut out = Image::new(THUMB_PX, THUMB_PX, [0, 0, 0, 255]);
    for y in 0..THUMB_PX {
        for x in 0..THUMB_PX {
            // Mean of the block of source pixels.
            let (x0, x1) = (x * plan.width / THUMB_PX, ((x + 1) * plan.width / THUMB_PX).max(x * plan.width / THUMB_PX + 1));
            let (y0, y1) = (y * plan.height / THUMB_PX, ((y + 1) * plan.height / THUMB_PX).max(y * plan.height / THUMB_PX + 1));
            let (mut s, mut n) = ([0u32; 3], 0u32);
            let step = ((x1 - x0) / 4).max(1) as usize;
            for yy in (y0..y1.min(plan.height)).step_by(step) {
                for xx in (x0..x1.min(plan.width)).step_by(step) {
                    let c = plan.get(xx, yy);
                    for k in 0..3 {
                        s[k] += c[k] as u32;
                    }
                    n += 1;
                }
            }
            let n = n.max(1);
            out.put(x, y, [(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8, 255]);
        }
    }
    out
}

/// Write a site into the places folder (through a temporary file, so a
/// failed write never leaves half a place) with its thumbnail.
pub fn save(site: &Site, path: &Path) -> anyhow::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, site.to_bytes()?)?;
    std::fs::rename(&tmp, path)?;
    // The thumbnail is a convenience: the place is saved without it too.
    let _ = thumbnail(site).save_png(thumb_path(path));
    Ok(())
}

/// Delete a saved place and its thumbnail. Only files directly inside
/// `dir` with the site extension can be deleted this way.
pub fn delete(dir: &Path, path: &Path) -> anyhow::Result<()> {
    anyhow::ensure!(
        path.parent() == Some(dir) && path.extension().is_some_and(|e| e.eq_ignore_ascii_case(wi_site::EXTENSION)),
        "{} is not a place in {}",
        path.display(),
        dir.display()
    );
    std::fs::remove_file(path)?;
    let _ = std::fs::remove_file(thumb_path(path));
    Ok(())
}

/// Site files in the old output folder that the places folder does not
/// have yet (by file name). Empty once the offer was answered, or when the
/// two folders are the same.
pub fn import_candidates(old: &Path, dir: &Path) -> Vec<PathBuf> {
    if dir.join(OFFER_DONE).exists() || old == dir {
        return Vec::new();
    }
    site_files(old).into_iter().filter(|p| wi_site::read_header(p).is_ok() && p.file_name().is_some_and(|n| !dir.join(n).exists())).collect()
}

/// Words in a file name that mark a test or made-up file.
const TEST_WORDS: [&str; 8] = ["fixture", "synthetic", "test", "example", "sample", "demo", "figueira", "kauai_hanalei"];

/// The names of the tool's test set (`testset.txt`: `name | kind | lat | lon`).
fn test_set_names() -> impl Iterator<Item = &'static str> {
    include_str!("../../../testset.txt").lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(|l| l.split('|').next()).map(str::trim)
}

/// Does a file name start the way the tool names a place:
/// `<lat>N|S_<lon>E|W_<size>km`, for example `9.364N_79.874W_10.8km`?
fn starts_with_coordinates(stem: &str) -> bool {
    let mut parts = stem.split('_');
    let number_then = |part: Option<&str>, ends: &[&str]| {
        part.is_some_and(|p| ends.iter().any(|e| p.strip_suffix(e).is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '.') && n.parse::<f64>().is_ok())))
    };
    number_then(parts.next(), &["N", "S"]) && number_then(parts.next(), &["E", "W"]) && number_then(parts.next(), &["km"])
}

/// Is this file, by its name, a real place somebody made (ticked in the
/// import offer), and not a test or made-up file (offered unticked)? A
/// real place is named by its coordinates and carries no test word; files
/// named fixture, synthetic or after a test-set place are not.
pub fn looks_like_a_real_place(path: &Path) -> bool {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let lower = stem.to_lowercase();
    let test = TEST_WORDS.iter().any(|w| lower.contains(w)) || test_set_names().any(|n| lower.contains(&n.to_lowercase()));
    !test && starts_with_coordinates(&stem)
}

/// The import offer: every candidate ([`import_candidates`]) with its tick
/// box as first shown: real places ticked, test and made-up files not.
pub fn import_offer(old: &Path, dir: &Path) -> Vec<(PathBuf, bool)> {
    import_candidates(old, dir).into_iter().map(|p| (looks_like_a_real_place(&p), p)).map(|(t, p)| (p, t)).collect()
}

/// Remember that the import offer was answered (imported or declined).
pub fn import_offer_done(dir: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(OFFER_DONE), "The import of site files from the tool's old output folder was offered and answered.\n")?;
    Ok(())
}

/// Copy site files into the places folder. The originals stay where they
/// are; a file name the folder already has is skipped. Returns how many
/// were copied.
pub fn import(files: &[PathBuf], dir: &Path) -> anyhow::Result<usize> {
    std::fs::create_dir_all(dir)?;
    let mut n = 0;
    for f in files {
        let Some(name) = f.file_name() else { continue };
        let dest = dir.join(name);
        if dest.exists() {
            continue;
        }
        // Read first: only whole, verified site files are taken in.
        let Ok(site) = Site::read_file(f) else { continue };
        std::fs::copy(f, &dest)?;
        let _ = thumbnail(&site).save_png(thumb_path(&dest));
        n += 1;
    }
    Ok(n)
}

/// "2026-12-01 09:14 UTC".
pub fn format_date(t: SystemTime) -> String {
    let secs = t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02} UTC", rem / 3600, rem % 3600 / 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wi_places_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn save_never_overwrites_with_a_new_version() {
        let dir = temp("save");
        let site = wi_site::example_site(600.0);
        let p = default_path(&dir, &site);
        assert_eq!(p.file_name().unwrap().to_string_lossy(), "22.300N_114.200E_0.6km.hfsite");
        save(&site, &p).unwrap();
        assert!(thumb_path(&p).exists());
        let v2 = version_path(&dir, &site, "").unwrap();
        assert!(v2.ends_with("22.300N_114.200E_0.6km_v2.hfsite"));
        let mut changed = site.clone();
        changed.height.set(2, 2, 50.0);
        save(&changed, &v2).unwrap();
        // The first file is as it was; the next number is 3.
        assert_eq!(Site::read_file(&p).unwrap(), site);
        assert_eq!(Site::read_file(&v2).unwrap(), changed);
        assert!(version_path(&dir, &site, "").unwrap().ends_with("22.300N_114.200E_0.6km_v3.hfsite"));
        // Names: cleaned, numbers become v<n>, a taken name is refused.
        assert!(version_path(&dir, &site, "steep hills!").unwrap().ends_with("22.300N_114.200E_0.6km_steep_hills.hfsite"));
        assert!(version_path(&dir, &site, "7").unwrap().ends_with("22.300N_114.200E_0.6km_v7.hfsite"));
        assert!(version_path(&dir, &site, "2").is_err());
        let l = list(&dir);
        assert_eq!(l.len(), 2);
        assert!(l.iter().all(|p| p.label == site.name && p.size_m == 600.0 && p.date().len() == 20));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn delete_only_inside_the_folder() {
        let dir = temp("delete");
        let other = temp("delete_other");
        let site = wi_site::example_site(600.0);
        let p = default_path(&dir, &site);
        save(&site, &p).unwrap();
        let outside = default_path(&other, &site);
        save(&site, &outside).unwrap();
        assert!(delete(&dir, &outside).is_err());
        assert!(outside.exists());
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        assert!(delete(&dir, &dir.join("notes.txt")).is_err());
        delete(&dir, &p).unwrap();
        assert!(!p.exists() && !thumb_path(&p).exists());
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&other).unwrap();
    }

    #[test]
    fn import_copies_and_leaves_the_originals() {
        let old = temp("old");
        let dir = temp("new");
        let site = wi_site::example_site(600.0);
        let a = old.join("a.hfsite");
        site.write_file(&a).unwrap();
        site.write_file(old.join("b.hfsite")).unwrap();
        std::fs::write(old.join("broken.hfsite"), b"not a site").unwrap();
        std::fs::write(old.join("log.txt"), b"x").unwrap();
        let before = std::fs::read(&a).unwrap();
        let c = import_candidates(&old, &dir);
        assert_eq!(c.len(), 2, "{c:?}");
        assert_eq!(import(&c, &dir).unwrap(), 2);
        assert_eq!(std::fs::read(&a).unwrap(), before);
        assert_eq!(std::fs::read(dir.join("a.hfsite")).unwrap(), before);
        assert!(old.join("b.hfsite").exists());
        // Nothing left to offer; and once answered, never offered again.
        assert!(import_candidates(&old, &dir).is_empty());
        site.write_file(old.join("c.hfsite")).unwrap();
        assert_eq!(import_candidates(&old, &dir).len(), 1);
        import_offer_done(&dir).unwrap();
        assert!(import_candidates(&old, &dir).is_empty());
        assert_eq!(list(&dir).len(), 2);
        std::fs::remove_dir_all(&old).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_offer_ticks_real_places_only() {
        for real in ["9.364N_79.874W_10.8km.hfsite", "33.792N_118.380W_15.6km.hfsite", "62.740N_7.168E_10.8km_v2.hfsite", "12.548S_81.710E_3.6km_steep.hfsite"] {
            assert!(looks_like_a_real_place(Path::new(real)), "{real}");
        }
        for not in [
            "figueira_3600.hfsite",
            "fixture_10800.hfsite",
            "fixture_3600.hfsite",
            "synthetic_10800.hfsite",
            "ebro_delta.hfsite",
            "the_wash.hfsite",
            "kauai_hanalei.hfsite",
            "22.300N_114.200E_0.6km_test.hfsite",
            "22.300N_114.200E_10.8km_Fixture.hfsite",
            "my_town.hfsite",
            "N_E_km.hfsite",
        ] {
            assert!(!looks_like_a_real_place(Path::new(not)), "{not}");
        }
        // The offer lists every file, each with its tick.
        let old = temp("offer_old");
        let dir = temp("offer_new");
        let site = wi_site::example_site(600.0);
        for name in ["9.364N_79.874W_10.8km.hfsite", "fixture_3600.hfsite", "synthetic_10800.hfsite"] {
            site.write_file(old.join(name)).unwrap();
        }
        let offer = import_offer(&old, &dir);
        let ticks: Vec<(String, bool)> = offer.iter().map(|(p, t)| (p.file_name().unwrap().to_string_lossy().into_owned(), *t)).collect();
        assert_eq!(ticks, [("9.364N_79.874W_10.8km.hfsite".to_string(), true), ("fixture_3600.hfsite".to_string(), false), ("synthetic_10800.hfsite".to_string(), false)]);
        // Only the ticked files are copied.
        let chosen: Vec<PathBuf> = offer.iter().filter(|(_, t)| *t).map(|(p, _)| p.clone()).collect();
        assert_eq!(import(&chosen, &dir).unwrap(), 1);
        assert_eq!(list(&dir).len(), 1);
        std::fs::remove_dir_all(&old).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dates() {
        let t = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_796_116_440);
        assert_eq!(format_date(t), "2026-12-01 09:14 UTC");
        assert_eq!(format_date(SystemTime::UNIX_EPOCH), "1970-01-01 00:00 UTC");
        assert_eq!(format_date(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(951_782_400)), "2000-02-29 00:00 UTC");
    }
}
