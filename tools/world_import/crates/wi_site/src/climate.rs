//! The site's climate: its Köppen-Geiger class (Beck et al. 2023, 1991-2020)
//! and monthly normals (TerraClimate), sampled at the map centre.

use serde::{Deserialize, Serialize};

/// The 30 Köppen-Geiger classes in Beck et al.'s numbering (raster value
/// = index + 1).
pub const KOPPEN_CODES: [&str; 30] = [
    "Af", "Am", "Aw", "BWh", "BWk", "BSh", "BSk", "Csa", "Csb", "Csc", "Cwa", "Cwb", "Cwc", "Cfa", "Cfb", "Cfc", "Dsa", "Dsb", "Dsc", "Dsd", "Dwa", "Dwb", "Dwc", "Dwd", "Dfa",
    "Dfb", "Dfc", "Dfd", "ET", "EF",
];

/// Beck raster value (1..=30) to its code.
pub fn koppen_code(class: u8) -> Option<&'static str> {
    KOPPEN_CODES.get((class as usize).wrapping_sub(1)).copied()
}

/// Code to Beck raster value.
pub fn koppen_class(code: &str) -> Option<u8> {
    KOPPEN_CODES.iter().position(|c| *c == code).map(|k| k as u8 + 1)
}

/// Twelve values, January first (calendar months, whatever the hemisphere).
pub type Monthly = [f32; 12];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Climate {
    /// Beck raster value 1..=30.
    pub koppen_class: u8,
    /// Its code, e.g. "Cfb" (redundant with the class, for people reading).
    pub koppen_code: String,
    /// Years the normals average, e.g. "1991-2020".
    pub period: String,
    /// Height of the climate cell (metres above sea level); the game can
    /// lapse temperatures (~6.5 °C/km) to other heights.
    pub sample_elevation_m: f32,
    /// Mean daily temperature, °C ((tmin + tmax) / 2 for TerraClimate).
    pub t_mean_c: Monthly,
    /// Mean daily minimum, °C.
    pub t_min_c: Monthly,
    /// Mean daily maximum, °C.
    pub t_max_c: Monthly,
    /// Precipitation, mm per month.
    pub precip_mm: Monthly,
    /// Snow on the ground (water equivalent, mm) at month end.
    pub snow_swe_mm: Monthly,
    /// Mean wind speed at 10 m, m/s.
    pub wind_ms: Monthly,
    /// Downward shortwave radiation at the surface, W/m².
    pub solar_wm2: Monthly,
    /// Bright sunshine, hours per day (derived from solar radiation against
    /// clear sky by the converter).
    pub sunshine_h: Monthly,
}

impl Default for Climate {
    /// A mild temperate place (Cfb), so blank sites are valid.
    fn default() -> Self {
        Climate {
            koppen_class: 15,
            koppen_code: "Cfb".into(),
            period: "1991-2020".into(),
            sample_elevation_m: 0.0,
            t_mean_c: [4.0, 4.5, 6.5, 9.0, 12.5, 15.5, 17.5, 17.0, 14.5, 11.0, 7.0, 4.5],
            t_min_c: [1.0, 1.0, 2.5, 4.5, 7.5, 10.5, 12.5, 12.5, 10.0, 7.5, 4.0, 1.5],
            t_max_c: [7.0, 8.0, 10.5, 13.5, 17.5, 20.5, 22.5, 22.0, 19.0, 14.5, 10.0, 7.5],
            precip_mm: [70.0, 55.0, 55.0, 50.0, 55.0, 60.0, 60.0, 65.0, 60.0, 80.0, 85.0, 80.0],
            snow_swe_mm: [2.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            wind_ms: [5.0, 5.0, 4.8, 4.3, 4.0, 3.8, 3.7, 3.7, 4.0, 4.4, 4.7, 5.0],
            solar_wm2: [30.0, 55.0, 100.0, 150.0, 195.0, 210.0, 205.0, 170.0, 120.0, 70.0, 35.0, 22.0],
            sunshine_h: [1.8, 2.6, 3.8, 5.3, 6.4, 6.6, 6.7, 6.2, 4.8, 3.4, 2.1, 1.6],
        }
    }
}

impl Climate {
    /// Main group letter: 'A' tropical, 'B' arid, 'C' temperate,
    /// 'D' continental, 'E' polar.
    pub fn group(&self) -> char {
        self.koppen_code.chars().next().unwrap_or('C')
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(koppen_code(self.koppen_class) == Some(self.koppen_code.as_str()), "Köppen class {} does not match code {:?}", self.koppen_class, self.koppen_code);
        for m in [&self.t_mean_c, &self.t_min_c, &self.t_max_c, &self.precip_mm, &self.snow_swe_mm, &self.wind_ms, &self.solar_wm2, &self.sunshine_h] {
            anyhow::ensure!(m.iter().all(|v| v.is_finite()), "climate value is NaN or infinite");
        }
        anyhow::ensure!(self.precip_mm.iter().chain(&self.snow_swe_mm).chain(&self.wind_ms).all(|v| *v >= 0.0), "negative rain, snow or wind");
        Ok(())
    }
}
