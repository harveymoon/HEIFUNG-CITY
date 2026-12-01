//! Koppen class and TerraClimate normals to the site's [`Climate`].

use wi_fetch::GeoClimate;
use wi_site::{koppen_code, Climate};

pub fn from_fetched(c: &GeoClimate) -> anyhow::Result<Climate> {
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
        // TODO(wi-convert): sunshine hours from srad against clear-sky
        // radiation at the site's latitude. Until then: a rough linear map.
        sunshine_h: c.srad_wm2.map(|s| (s / 30.0).clamp(0.0, 14.0)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_fields() {
        let g = GeoClimate { koppen_class: 15, tmin_c: [0.0; 12], tmax_c: [10.0; 12], ..Default::default() };
        let c = from_fetched(&g).unwrap();
        assert_eq!(c.koppen_code, "Cfb");
        assert_eq!(c.t_mean_c, [5.0; 12]);
        c.validate().unwrap();
        assert!(from_fetched(&GeoClimate::default()).is_err());
    }
}
