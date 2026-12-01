//! Is a site playable? (plan section 4: "very flat or all-ocean picks",
//! "steep real cities"). Phase 1 game: all water at 0 m.

use wi_site::{Site, WaterKind};

/// Dry, buildable land the start area needs (share of the map).
pub const MIN_DRY_SHARE: f32 = 0.30;
/// Radius of the centre that must be dry, metres (the game's CLEAR_RADIUS).
pub const DRY_CENTRE_RADIUS_M: f64 = 240.0;
/// A stream no wider than this may cross the centre: it is a ditch to
/// build a culvert over, not water that makes the start unplayable, m.
pub const SMALL_STREAM_WIDTH_M: f32 = 12.0;

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub dry_share: f32,
    pub dry_centre: bool,
    /// A stream no wider than [`SMALL_STREAM_WIDTH_M`] crosses the centre
    /// (allowed; said in the notes).
    pub centre_stream: bool,
    /// Highest lake or river surface, metres (phase 1 wants ~0).
    pub max_water_surface_m: f32,
    /// Lakes and river reaches whose surface is above [`RAISED_WATER_M`]
    /// (the phase 1 game would draw them at 0 m).
    pub raised_lakes: usize,
    pub raised_reaches: usize,
    /// Their water area, m², and as a share of the map.
    pub raised_water_m2: f64,
    pub raised_water_share: f32,
    /// When the centre is wet: the nearest point whose whole
    /// [`DRY_CENTRE_RADIUS_M`] disc is dry land, as (x, y) metres and
    /// (lat, lon) degrees; re-centre the area there.
    pub nearest_dry_centre: Option<((f64, f64), (f64, f64))>,
    pub warnings: Vec<String>,
}

/// Water surfaces above this count as "not at 0 m", metres.
pub const RAISED_WATER_M: f32 = 0.5;

impl Report {
    pub fn playable(&self) -> bool {
        self.warnings.is_empty()
    }

    /// One-line facts for `Site::notes`.
    pub fn notes(&self) -> Vec<String> {
        let mut n = vec![format!("check: dry land {:.0}%, dry centre {}, highest water surface {:.1} m", self.dry_share * 100.0, self.dry_centre, self.max_water_surface_m)];
        if self.centre_stream {
            n.push(format!(
                "check: a stream no wider than {SMALL_STREAM_WIDTH_M:.0} m crosses the {DRY_CENTRE_RADIUS_M:.0} m start circle; that does not count against a dry centre"
            ));
        }
        if self.raised_lakes + self.raised_reaches > 0 {
            n.push(format!(
                "check: water above {RAISED_WATER_M} m: {} lakes and {} river reaches, {:.2} km² ({:.2}% of the map); the phase 1 game puts all water at 0 m",
                self.raised_lakes,
                self.raised_reaches,
                self.raised_water_m2 / 1e6,
                self.raised_water_share * 100.0
            ));
        }
        n
    }
}

pub fn check(site: &Site) -> Report {
    let spec = site.height.spec;
    let dry = site.water.data.iter().filter(|&&w| w == WaterKind::Land as u8).count();
    let dry_share = dry as f32 / spec.len().max(1) as f32;
    // Water that counts for the centre: everything but the river cells of
    // small streams (cells within 20 m of a river line that is no wider
    // than SMALL_STREAM_WIDTH_M there, and not within a wider river).
    let small = small_stream_cells(site);
    let counts = |k: usize| site.water.data[k] != WaterKind::Land as u8 && !(site.water.data[k] == WaterKind::River as u8 && small[k]);
    let mut dry_centre = true;
    let mut centre_stream = false;
    for j in 0..spec.ny {
        for i in 0..spec.nx {
            let (x, y) = spec.pos(i, j);
            if x * x + y * y <= DRY_CENTRE_RADIUS_M * DRY_CENTRE_RADIUS_M && site.water.get(i, j) != WaterKind::Land as u8 {
                if counts(spec.index(i, j)) {
                    dry_centre = false;
                } else {
                    centre_stream = true;
                }
            }
        }
    }
    // Dry beds hold no water: they do not count.
    let max_water_surface_m =
        site.lakes.iter().map(|l| l.level_m).chain(site.rivers.iter().filter(|r| !r.seasonal).flat_map(|r| r.points.iter().map(|p| p.surface_m))).fold(0.0f32, f32::max);
    let mut raised_lakes = 0;
    let mut raised_water_m2 = 0.0f64;
    for l in &site.lakes {
        if l.level_m > RAISED_WATER_M {
            raised_lakes += 1;
            raised_water_m2 += l.area_m2 as f64;
        }
    }
    let mut raised_reaches = 0;
    for r in site.rivers.iter().filter(|r| !r.seasonal) {
        let mut any = false;
        for w in r.points.windows(2) {
            if w[0].surface_m.max(w[1].surface_m) > RAISED_WATER_M {
                any = true;
                let len = ((w[1].x - w[0].x).powi(2) + (w[1].y - w[0].y).powi(2)).sqrt();
                raised_water_m2 += (len * (w[0].width_m + w[1].width_m) / 2.0) as f64;
            }
        }
        raised_reaches += any as usize;
    }
    let map_m2 = site.area.size_m * site.area.size_m;
    let raised_water_share = (raised_water_m2 / map_m2) as f32;
    let mut warnings = Vec::new();
    if dry_share < MIN_DRY_SHARE {
        warnings.push(format!("only {:.0}% of the map is dry land (need {:.0}%)", dry_share * 100.0, MIN_DRY_SHARE * 100.0));
    }
    let mut nearest_dry_centre = None;
    if !dry_centre {
        let wet: Vec<bool> = (0..spec.len()).map(counts).collect();
        let d = crate::util::distance_to(spec, &wet);
        let mut best = f64::INFINITY;
        let edge = site.area.size_m / 2.0 - DRY_CENTRE_RADIUS_M;
        for j in 0..spec.ny {
            for i in 0..spec.nx {
                let (x, y) = spec.pos(i, j);
                let r2 = x * x + y * y;
                if r2 < best && x.abs() <= edge && y.abs() <= edge && d[spec.index(i, j)] as f64 > DRY_CENTRE_RADIUS_M + 3.0 * spec.spacing_m {
                    best = r2;
                    nearest_dry_centre = Some(((x, y), site.area.projection().to_geo(x, y)));
                }
            }
        }
        warnings.push(match nearest_dry_centre {
            Some(((x, y), (lat, lon))) => format!("the map centre is not dry (nearest dry centre {:.0} m away at {lat:.5}, {lon:.5})", (x * x + y * y).sqrt()),
            None => "the map centre is not dry (no dry centre anywhere on the map)".into(),
        });
    }
    if max_water_surface_m > 3.0 {
        warnings.push(format!("water up to {max_water_surface_m:.1} m above sea level: the game keeps all water at 0 m for now"));
    }
    let centre_stream = centre_stream && dry_centre;
    Report { dry_share, dry_centre, centre_stream, max_water_surface_m, raised_lakes, raised_reaches, raised_water_m2, raised_water_share, nearest_dry_centre, warnings }
}

/// Cells that belong to a small stream: within 20 m of a river line where
/// it is no wider than [`SMALL_STREAM_WIDTH_M`], and not within the banks
/// of a line that is wider.
fn small_stream_cells(site: &Site) -> Vec<bool> {
    let spec = site.height.spec;
    let mut small = vec![false; spec.len()];
    let mut mark = |x: f32, y: f32, radius: f32, v: bool| {
        let r = (radius as f64 / spec.spacing_m).ceil() as i64;
        let ci = ((x as f64 - spec.origin_x) / spec.spacing_m).round() as i64;
        let cj = ((y as f64 - spec.origin_y) / spec.spacing_m).round() as i64;
        for j in (cj - r).max(0)..=(cj + r).min(spec.ny as i64 - 1) {
            for i in (ci - r).max(0)..=(ci + r).min(spec.nx as i64 - 1) {
                let (px, py) = spec.pos(i as u32, j as u32);
                if (px - x as f64).powi(2) + (py - y as f64).powi(2) <= (radius as f64).powi(2) {
                    small[spec.index(i as u32, j as u32)] = v;
                }
            }
        }
    };
    for pass in [true, false] {
        for r in site.rivers.iter().filter(|r| !r.seasonal) {
            for p in &r.points {
                let narrow = p.width_m <= SMALL_STREAM_WIDTH_M;
                if pass && narrow {
                    mark(p.x, p.y, 20.0, true);
                } else if !pass && !narrow {
                    mark(p.x, p.y, p.width_m / 2.0 + 10.0, false);
                }
            }
        }
    }
    small
}

#[cfg(test)]
mod tests {
    use super::*;
    use wi_site::{Area, River, RiverPoint};

    fn with_river(width: f32) -> Site {
        let mut s = Site::blank(Area::new(10.0, 20.0, 3600.0));
        let spec = s.height.spec;
        // A river north to south through the centre.
        let pts: Vec<RiverPoint> = (0..=180).map(|q| RiverPoint { x: 0.0, y: 1800.0 - q as f32 * 20.0, width_m: width, surface_m: 0.0, bed_m: -1.0 }).collect();
        for j in 0..spec.ny {
            for i in 0..spec.nx {
                let (x, _) = spec.pos(i, j);
                if x.abs() <= (width as f64 / 2.0).max(5.0) {
                    s.water.set(i, j, WaterKind::River as u8);
                }
            }
        }
        s.rivers.push(River { source_id: 1, stream: width < 20.0, order: 1, mean_flow_m3s: 1.0, upstream_area_km2: 5.0, points: pts, seasonal: false, next_down: 0 });
        s
    }

    #[test]
    fn a_small_stream_through_the_centre_is_allowed_a_river_is_not() {
        let r = check(&with_river(8.0));
        assert!(r.dry_centre && r.centre_stream, "{:?}", r.warnings);
        assert!(r.notes().iter().any(|n| n.contains("stream no wider than 12 m")));
        let r = check(&with_river(40.0));
        assert!(!r.dry_centre && !r.centre_stream);
        assert!(r.warnings.iter().any(|w| w.contains("centre is not dry")));
        // A pond in the centre still fails.
        let mut s = with_river(8.0);
        let spec = s.height.spec;
        s.water.set(spec.nx / 2 + 10, spec.ny / 2, WaterKind::Lake as u8);
        assert!(!check(&s).dry_centre);
    }
}
