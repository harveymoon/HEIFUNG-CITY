//! # wi_convert: from fetched data to a site file
//!
//! Input: a [`wi_fetch::FetchedArea`] (geographic rasters and lines).
//! Output: a [`wi_site::Site`]. Steps, one module each, run in this order by
//! [`convert`]:
//! 1. [`resample`]: project the rasters into the local frame
//!    ([`wi_site::LocalTm`]): heights and masks onto a 30 m *work grid*
//!    (the source's own resolution, map plus a margin), land cover onto the
//!    10 m main grid.
//! 2. [`heights`]: on the work grid, clean the surface model into bare
//!    ground (error mask, canopy and built-up removal, despike, void fill,
//!    edge-keeping smoothing), then upsample to the 10 m grid with seeded
//!    detail whose slope follows the local slope.
//! 3. [`water`]: man-made shore works taken out ([`coast`]), shores smoothed, local sea level to 0 m, sea / lake / river
//!    classes, lakes flattened to one level, rivers traced on the heights
//!    by flow routing ([`hydro`]) and carved with beds falling downstream
//!    and widths from the flow or the observed channel, dry beds in dry
//!    climates, the coast blended into GEBCO depths along a shelf slope.
//! 4. [`cover`]: land cover made consistent with the water, tree cover %.
//! 5. [`climate`]: Köppen class and TerraClimate normals (sunshine hours
//!    from solar radiation against the clear-sky radiation at the latitude).
//! 6. [`far`]: GLO-90 + GEBCO out to the far radius.
//! 7. vertical scale, then [`checks`]: is the site playable? Warnings go
//!    into `Site::notes`.
//!
//! The same input and options give the same site, byte for byte: no
//! threads, no hash maps, fixed iteration order, noise seeded from the
//! area.

pub mod checks;
pub mod climate;
pub mod coast;
pub mod cover;
pub mod far;
pub mod fixture;
pub mod heights;
pub mod hydro;
pub mod osm;
pub mod preview;
pub mod quality;
pub mod resample;
pub mod stubs;
pub mod util;
pub mod water;

use wi_fetch::FetchedArea;
use wi_site::{Area, Grid, Site};

/// Where 0 m goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Datum {
    /// Local mean sea level (from the sea in the data, else EGM2008 0).
    #[default]
    SeaLevel,
    /// Inland sites: shift so the lowest lake or river surface is 0 m,
    /// because the phase 1 game keeps all water at 0 m. Ignored when the
    /// map has sea.
    LowestWater,
}

/// Choices the player or the CLI makes.
#[derive(Clone, Debug, PartialEq)]
pub struct ConvertOptions {
    /// Vertical exaggeration (1 = true heights).
    pub vertical_scale: f32,
    /// 0..1: how much to smooth the ground for building.
    pub smoothing: f32,
    pub datum: Datum,
    /// Seeded detail below the source resolution (0 = none, 1 = default).
    pub detail: f32,
    /// What to do with man-made shore works ([`coast`]).
    pub coast: coast::CoastMode,
    /// Let OpenStreetMap's waterways guide the traced rivers ([`osm`]),
    /// when they were fetched. The site then carries the OpenStreetMap
    /// credit. Off: the rivers come from the heights and the water seen
    /// from space alone.
    pub osm_guide: bool,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        ConvertOptions { vertical_scale: 1.0, smoothing: 0.5, datum: Datum::SeaLevel, detail: 1.0, coast: coast::CoastMode::default(), osm_guide: true }
    }
}

/// How a site's notes begin the line that records its settings.
const SETTINGS_NOTE: &str = "settings: ";

impl ConvertOptions {
    /// The settings as one line for `Site::notes`, so a saved place says
    /// how it was made and the app can show the same sliders again.
    pub fn settings_note(&self) -> String {
        let datum = match self.datum {
            Datum::SeaLevel => "sea level",
            Datum::LowestWater => "lowest water",
        };
        format!(
            "{SETTINGS_NOTE}vertical scale {:.2}; smoothing {:.2}; detail {:.2}; datum {datum}; coast {}; river guide {}",
            self.vertical_scale,
            self.smoothing,
            self.detail,
            self.coast.label(),
            if self.osm_guide { "OpenStreetMap" } else { "none" }
        )
    }

    /// The settings a site's notes record ([`Self::settings_note`]); `None`
    /// for a site made before the notes said (or not made by `convert`).
    /// A line written before a setting existed gives what the tool did
    /// then (shore works kept).
    /// Parts a later version adds are ignored by an older reader and left
    /// at their default by a newer one reading an older line.
    pub fn from_notes(notes: &[String]) -> Option<ConvertOptions> {
        let line = notes.iter().find_map(|n| n.strip_prefix(SETTINGS_NOTE))?;
        let mut o = ConvertOptions { coast: coast::CoastMode::Keep, osm_guide: false, ..Default::default() };
        o.read_settings_line(line);
        Some(o)
    }

    /// The names of the settings, as [`Self::recorded_in_notes`] lists them.
    pub const SETTING_NAMES: [&'static str; 6] = ["vertical scale", "smoothing", "detail", "datum", "coast", "river guide"];

    /// For converting a saved place again with one setting changed: the
    /// settings its notes record, **today's defaults** for those they do
    /// not, and the names of those ([`Self::SETTING_NAMES`]; all six for a
    /// site whose notes have no settings line). The caller must tell the
    /// user which settings were not recorded: with them the place cannot
    /// be made exactly as it was.
    pub fn recorded_in_notes(notes: &[String]) -> (ConvertOptions, Vec<&'static str>) {
        let mut o = ConvertOptions::default();
        let seen = notes.iter().find_map(|n| n.strip_prefix(SETTINGS_NOTE)).map(|line| o.read_settings_line(line)).unwrap_or_default();
        (o, Self::SETTING_NAMES.iter().zip(seen).filter(|(_, s)| !s).map(|(n, _)| *n).collect())
    }

    /// Read a settings line into `self`; says which of
    /// [`Self::SETTING_NAMES`] it had.
    fn read_settings_line(&mut self, line: &str) -> [bool; 6] {
        let mut seen = [false; 6];
        for part in line.split(';').map(str::trim) {
            let num = |name: &str| part.strip_prefix(name).and_then(|v| v.trim().parse::<f32>().ok());
            if let Some(v) = num("vertical scale") {
                self.vertical_scale = v;
                seen[0] = true;
            } else if let Some(v) = num("smoothing") {
                self.smoothing = v;
                seen[1] = true;
            } else if let Some(v) = num("detail") {
                self.detail = v;
                seen[2] = true;
            } else if let Some(v) = part.strip_prefix("datum ") {
                self.datum = if v == "lowest water" { Datum::LowestWater } else { Datum::SeaLevel };
                seen[3] = true;
            } else if let Some(v) = part.strip_prefix("coast ") {
                self.coast = coast::CoastMode::from_label(v).unwrap_or_default();
                seen[4] = true;
            } else if let Some(v) = part.strip_prefix("river guide ") {
                self.osm_guide = v == "OpenStreetMap";
                seen[5] = true;
            }
        }
        seen
    }
}

/// Intermediate state handed between the steps.
pub struct Work {
    /// Heights on the 30 m work grid (source datum, NaN = hole).
    pub coarse: Grid<f32>,
    /// The same before the cleanup (what the source says, trees and all).
    pub coarse_raw: Grid<f32>,
    /// Height error (GLO-30 HEM, metres) on the work grid, NaN if unknown.
    pub coarse_err: Grid<f32>,
    /// Share of trees / built-up in each work cell, 0..1.
    pub coarse_trees: Grid<f32>,
    pub coarse_built: Grid<f32>,
    /// GLO-30 water body mask on the main grid (0 none, 1 ocean, 2 lake,
    /// 3 river), when fetched.
    pub wbm: Option<Grid<u8>>,
    /// Seed for the made-up detail, from the area.
    pub seed: u64,
    /// Added to source heights to reach the chosen 0 m (set by `water`).
    pub datum_offset: f32,
    pub has_sea: bool,
    /// Köppen class of the site (Beck 1..=30), for the canopy estimate.
    pub koppen_class: u8,
}

/// Fetched data to a finished site.
pub fn convert(area: &Area, data: &FetchedArea, opts: &ConvertOptions) -> anyhow::Result<Site> {
    anyhow::ensure!(!data.dem.is_empty(), "no height data (dem) was fetched");
    let mut site = Site::blank(area.clone());
    site.notes.push(opts.settings_note());
    let mut work = resample::apply(&mut site, data)?;
    heights::apply(&mut site, &mut work, opts)?;
    water::apply(&mut site, &mut work, data, opts)?;
    cover::apply(&mut site)?;
    site.climate = climate::from_fetched(&data.climate, area.center_lat_deg)?;
    far::apply(&mut site, &work, data)?;
    if !data.credits.is_empty() {
        site.credits = data.credits.clone();
    }
    // The OpenStreetMap credit travels with a site only when its
    // waterways guided the rivers.
    let osm_used = opts.osm_guide && data.waterways_asked;
    site.credits.retain(|c| c.id != wi_site::credits::OSM_WATERWAYS_ID);
    if osm_used {
        site.credits.push(data.credits.iter().find(|c| c.id == wi_site::credits::OSM_WATERWAYS_ID).cloned().unwrap_or_else(wi_site::credits::osm_waterways));
    }
    apply_vertical_scale(&mut site, opts.vertical_scale);
    site.notes.extend(data.warnings.iter().map(|w| format!("fetch: {w}")));
    let report = checks::check(&site);
    site.notes.extend(report.notes());
    site.notes.extend(report.warnings);
    site.validate()?;
    Ok(site)
}

/// Multiply every height (ground, lakes, rivers, far land) by `k`. The
/// unblended `sea_floor` keeps GEBCO's true depths.
pub fn apply_vertical_scale(site: &mut Site, k: f32) {
    site.height_info.vertical_scale = k;
    if k == 1.0 {
        return;
    }
    for h in &mut site.height.data {
        *h *= k;
    }
    for l in &mut site.lakes {
        l.level_m *= k;
        l.max_depth_m *= k;
    }
    for r in &mut site.rivers {
        for p in &mut r.points {
            p.surface_m *= k;
            p.bed_m *= k;
        }
    }
    if let Some(f) = &mut site.far {
        for h in &mut f.height.data {
            *h *= k;
        }
    }
}

/// A made-up site for tests and for the game's loader before real data
/// works (`wi convert --synthetic`).
pub fn synthetic(area: &Area) -> Site {
    let mut s = wi_site::example_site(area.size_m);
    s.area = area.clone();
    s.name = area.label();
    s
}

/// Seed for the made-up detail: a hash of the area, so the same place
/// always gets the same ground.
pub fn area_seed(area: &Area) -> u64 {
    util::mix(area.center_lat_deg.to_bits() ^ util::mix(area.center_lon_deg.to_bits() ^ util::mix(area.size_m.to_bits())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_note_round_trips() {
        let o = ConvertOptions { vertical_scale: 1.65, smoothing: 0.2, datum: Datum::LowestWater, detail: 0.5, coast: coast::CoastMode::RemoveReclaimed, osm_guide: true };
        let notes = vec!["something else".to_string(), o.settings_note()];
        assert_eq!(ConvertOptions::from_notes(&notes), Some(o));
        assert_eq!(ConvertOptions::from_notes(&["check: dry land 80%".to_string()]), None);
        // An unknown part (from a later version) is skipped.
        let later = vec!["settings: vertical scale 2.00; something new 7; smoothing 0.10".to_string()];
        let l = ConvertOptions::from_notes(&later).unwrap();
        assert_eq!((l.vertical_scale, l.smoothing, l.detail), (2.0, 0.1, 1.0));
        // A line from before a setting existed: what the tool did then.
        assert_eq!((l.coast, l.osm_guide), (coast::CoastMode::Keep, false));
    }

    #[test]
    fn recorded_settings_are_kept_and_the_rest_named() {
        // Everything recorded: the place's own settings, nothing missing.
        let o = ConvertOptions { vertical_scale: 1.65, smoothing: 0.2, datum: Datum::LowestWater, detail: 0.5, coast: coast::CoastMode::Keep, osm_guide: false };
        assert_eq!(ConvertOptions::recorded_in_notes(&[o.settings_note()]), (o, vec![]));
        // An older line: its values kept, today's defaults for the rest, which are named.
        let older = vec!["settings: vertical scale 2.00; smoothing 0.10; detail 1.00; datum sea level".to_string()];
        let (o, missing) = ConvertOptions::recorded_in_notes(&older);
        assert_eq!((o.vertical_scale, o.smoothing), (2.0, 0.1));
        assert_eq!((o.coast, o.osm_guide), (ConvertOptions::default().coast, ConvertOptions::default().osm_guide));
        assert_eq!(missing, ["coast", "river guide"]);
        // No settings line at all: today's defaults, all six named.
        let (o, missing) = ConvertOptions::recorded_in_notes(&["check: dry land 80%".to_string()]);
        assert_eq!(o, ConvertOptions::default());
        assert_eq!(missing, ConvertOptions::SETTING_NAMES);
    }
}
