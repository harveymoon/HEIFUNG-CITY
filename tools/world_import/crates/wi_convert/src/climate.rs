//! Koppen class and TerraClimate normals to the site's [`Climate`].
//!
//! Sunshine hours come from TerraClimate's solar radiation by the
//! Angstrom-Prescott relation `Rs = (0.25 + 0.5 n/N) Ra` (FAO-56), with
//! the extraterrestrial radiation `Ra` and day length `N` of the middle day
//! of each month at the site's latitude.

use wi_fetch::GeoClimate;
use wi_site::{koppen_code, Climate};

pub fn from_fetched(c: &GeoClimate, lat_deg: f64) -> anyhow::Result<Climate> {
    let code = koppen_code(c.koppen_class).ok_or_else(|| anyhow::anyhow!("Koppen class {} is not 1..=30", c.koppen_class))?;
    let t_mean = std::array::from_fn(|m| (c.tmin_c[m] + c.tmax_c[m]) / 2.0);
    Ok(Climate {
        koppen_class: c.koppen_class,
        koppen_code: code.into(),
        period: "1991-2020".into(),
        sample_elevation_m: c.elevation_m,
        t_mean_c: t_mean,
        t_min_c: c.tmin_c,
        t_max_c: c.tmax_c,
        precip_mm: c.ppt_mm,
        snow_swe_mm: c.swe_mm,
        wind_ms: c.ws_ms,
        solar_wm2: c.srad_wm2,
        sunshine_h: std::array::from_fn(|m| sunshine_hours(c.srad_wm2[m], lat_deg, m)),
    })
}

/// Middle day of each month (day of year).
const MID_DAY: [f64; 12] = [15.0, 46.0, 74.0, 105.0, 135.0, 162.0, 198.0, 228.0, 258.0, 288.0, 318.0, 344.0];

/// Extraterrestrial radiation (MJ/m²/day) and day length (hours) for
/// month `m` (0-based) at a latitude (FAO-56 eq. 21-25, 34).
pub fn ra_and_daylength(lat_deg: f64, m: usize) -> (f64, f64) {
    let j = MID_DAY[m];
    let phi = lat_deg.to_radians();
    let a = 2.0 * std::f64::consts::PI * j / 365.0;
    let dr = 1.0 + 0.033 * a.cos();
    let delta = 0.409 * (a - 1.39).sin();
    let ws = (-phi.tan() * delta.tan()).clamp(-1.0, 1.0).acos();
    let ra = 24.0 * 60.0 / std::f64::consts::PI * 0.0820 * dr * (ws * phi.sin() * delta.sin() + phi.cos() * delta.cos() * ws.sin());
    (ra.max(0.0), 24.0 / std::f64::consts::PI * ws)
}

/// Bright sunshine hours per day from mean surface solar radiation (W/m²).
pub fn sunshine_hours(srad_wm2: f32, lat_deg: f64, m: usize) -> f32 {
    let (ra, n_max) = ra_and_daylength(lat_deg, m);
    if ra < 0.5 || n_max <= 0.0 {
        return 0.0;
    }
    let rs = srad_wm2.max(0.0) as f64 * 0.0864;
    (n_max * (rs / ra - 0.25) / 0.5).clamp(0.0, n_max) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_fields() {
        let g = GeoClimate { koppen_class: 15, tmin_c: [0.0; 12], tmax_c: [10.0; 12], ..Default::default() };
        let c = from_fetched(&g, 51.5).unwrap();
        assert_eq!(c.koppen_code, "Cfb");
        assert_eq!(c.t_mean_c, [5.0; 12]);
        c.validate().unwrap();
        assert!(from_fetched(&GeoClimate::default(), 0.0).is_err());
    }

    #[test]
    fn sunshine_is_sane() {
        // London-ish: ~1500 h/yr; July ~6-7 h/day, December ~1.5 h/day.
        let srad = [28.0, 50.0, 95.0, 150.0, 195.0, 210.0, 205.0, 170.0, 120.0, 70.0, 35.0, 22.0];
        let h: Vec<f32> = (0..12).map(|m| sunshine_hours(srad[m], 51.5, m)).collect();
        assert!(h[6] > 5.0 && h[6] < 9.0, "{h:?}");
        assert!(h[11] < 3.0, "{h:?}");
        // Day length at the equator ~12 h, polar night at 80N in December.
        assert!((ra_and_daylength(0.0, 2).1 - 12.0).abs() < 0.2);
        assert_eq!(sunshine_hours(0.0, 80.0, 11), 0.0);
        // Clear desert: close to the day length.
        let (_, n) = ra_and_daylength(25.0, 5);
        assert!(sunshine_hours(330.0, 25.0, 5) > 0.8 * n as f32);
    }
}
