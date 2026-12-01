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
    pub warnings: Vec<String>,
}

impl Report {
    pub fn playable(&self) -> bool {
        self.warnings.is_empty()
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
    let max_water_surface_m = site.lakes.iter().map(|l| l.level_m).chain(site.rivers.iter().flat_map(|r| r.points.iter().map(|p| p.surface_m))).fold(0.0f32, f32::max);
    let mut warnings = Vec::new();
    if dry_share < MIN_DRY_SHARE {
        warnings.push(format!("only {:.0}% of the map is dry land (need {:.0}%)", dry_share * 100.0, MIN_DRY_SHARE * 100.0));
    }
    if !dry_centre {
        warnings.push("the map centre is not dry".into());
    }
    if max_water_surface_m > 3.0 {
        warnings.push(format!("water up to {max_water_surface_m:.1} m above sea level: the game keeps all water at 0 m for now"));
    }
    Report { dry_share, dry_centre, max_water_surface_m, warnings }
}
