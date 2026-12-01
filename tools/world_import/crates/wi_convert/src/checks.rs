//! Is a site playable? (plan section 4: "very flat or all-ocean picks",
//! "steep real cities"). Phase 1 game: all water at 0 m.

use wi_site::{Site, WaterKind};

/// Dry, buildable land the start area needs (share of the map).
pub const MIN_DRY_SHARE: f32 = 0.30;
/// Radius of the centre that must be dry, metres (the game's CLEAR_RADIUS).
pub const DRY_CENTRE_RADIUS_M: f64 = 240.0;

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub dry_share: f32,
    pub dry_centre: bool,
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
    let mut dry_centre = true;
    for j in 0..spec.ny {
        for i in 0..spec.nx {
            let (x, y) = spec.pos(i, j);
            if x * x + y * y <= DRY_CENTRE_RADIUS_M * DRY_CENTRE_RADIUS_M && site.water.get(i, j) != WaterKind::Land as u8 {
                dry_centre = false;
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
        let wet: Vec<bool> = site.water.data.iter().map(|&w| w != WaterKind::Land as u8).collect();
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
    Report { dry_share, dry_centre, max_water_surface_m, raised_lakes, raised_reaches, raised_water_m2, raised_water_share, nearest_dry_centre, warnings }
}
