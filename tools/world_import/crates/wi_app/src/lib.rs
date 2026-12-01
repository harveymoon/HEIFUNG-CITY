//! # wi_app: the world-select and preview app
//!
//! The window itself is the `wi_app` binary (feature `gui`, on by default).
//! This library part is what does not need a window, so `wi preview` can use
//! it without eframe:
//! - [`preview`]: CPU renders of a [`wi_site::Site`]: a plan view with
//!   shaded relief, water, rivers, tree cover and land cover layers, and an
//!   oblique 3D view of the heightfield; PNG writing.
//! - [`stats`]: the land mix, height range and climate summary the preview
//!   panel shows.
//! - [`places`]: the folder of saved places ("My places"): listing, saving
//!   without overwriting, thumbnails, copying old files in.
//! - [`session`]: flow decisions the window makes (when downloaded data
//!   can be reused, which settings an opened place shows).

pub mod places;
pub mod preview;
pub mod session;
pub mod stats;

/// Where preview pictures go (Harvey's shots folder for this side project).
pub const SHOTS_DIR: &str = "Q:/BUILD_CACHE/Heifung_District/shots/wi";
/// Where the app saved site files before there was a places folder
/// ([`places::places_dir`]); it still offers to copy them from here.
pub const RUNS_DIR: &str = "Q:/BUILD_CACHE/Heifung_District/runs/wi";

/// Where preview pictures go: `WI_SHOTS`, else [`SHOTS_DIR`].
pub fn shots_dir() -> std::path::PathBuf {
    std::env::var_os("WI_SHOTS").filter(|p| !p.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(SHOTS_DIR))
}

/// A file-name-safe stem for a site, from its coordinate label
/// ("22.300°N 114.200°E" -> "22.300N_114.200E").
pub fn file_stem(site: &wi_site::Site) -> String {
    let s: String = site.name.chars().filter(|c| *c != '°').map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    let km = site.area.size_m / 1000.0;
    format!("{s}_{km:.1}km")
}
