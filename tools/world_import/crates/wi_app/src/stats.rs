//! Numbers the preview shows next to the pictures: the land mix, the height
//! range and a short climate summary.

use wi_site::{land_cover, Site, WaterKind};

/// Shares of the map, 0..1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LandMix {
    /// Land, sea, lake, river, tidal: share of all cells.
    pub water_kinds: [f32; 5],
    /// WorldCover class -> share of the *land* cells, largest first, only
    /// classes present.
    pub cover: Vec<(u8, f32)>,
    /// Mean tree cover over land, percent.
    pub tree_mean_pct: f32,
    /// Land heights, metres.
    pub land_min_m: f32,
    pub land_max_m: f32,
    pub land_mean_m: f32,
    /// Share of land steeper than 1 in 7 (~8°, hard to build on).
    pub steep_share: f32,
    /// Share of land within 2 m of sea level (flood-prone).
    pub low_share: f32,
}

pub const WATER_KIND_NAMES: [&str; 5] = ["land", "sea", "lake", "river", "tidal"];

pub fn land_mix(site: &Site) -> LandMix {
    let spec = site.height.spec;
    let n = spec.len().max(1);
    let mut kinds = [0usize; 5];
    let mut cover = [0usize; 256];
    let (mut land, mut tree_sum, mut steep, mut low) = (0usize, 0u64, 0usize, 0usize);
    let (mut hmin, mut hmax, mut hsum) = (f32::INFINITY, f32::NEG_INFINITY, 0f64);
    let sp = spec.spacing_m as f32;
    for j in 0..spec.ny {
        for i in 0..spec.nx {
            let k = spec.index(i, j);
            let w = site.water.data[k];
            kinds[(w as usize).min(4)] += 1;
            if w != WaterKind::Land as u8 {
                continue;
            }
            land += 1;
            cover[site.land_cover.data[k] as usize] += 1;
            tree_sum += site.tree_cover.data[k] as u64;
            let h = site.height.data[k];
            hmin = hmin.min(h);
            hmax = hmax.max(h);
            hsum += h as f64;
            if h < 2.0 {
                low += 1;
            }
            let i1 = (i + 1).min(spec.nx - 1);
            let j1 = (j + 1).min(spec.ny - 1);
            let gx = (site.height.get(i1, j) - h) / sp;
            let gy = (site.height.get(i, j1) - h) / sp;
            if (gx * gx + gy * gy).sqrt() > 1.0 / 7.0 {
                steep += 1;
            }
        }
    }
    let lf = land.max(1) as f32;
    let mut cov: Vec<(u8, f32)> = land_cover::ALL.iter().filter(|&&c| cover[c as usize] > 0).map(|&c| (c, cover[c as usize] as f32 / lf)).collect();
    cov.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    LandMix {
        water_kinds: kinds.map(|c| c as f32 / n as f32),
        cover: cov,
        tree_mean_pct: tree_sum as f32 / lf,
        land_min_m: if land > 0 { hmin } else { 0.0 },
        land_max_m: if land > 0 { hmax } else { 0.0 },
        land_mean_m: (hsum / land.max(1) as f64) as f32,
        steep_share: steep as f32 / lf,
        low_share: low as f32 / lf,
    }
}

pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// A few lines about the climate.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClimateSummary {
    pub koppen: String,
    pub group_name: &'static str,
    pub annual_mean_c: f32,
    pub warmest: (usize, f32),
    pub coldest: (usize, f32),
    pub annual_precip_mm: f32,
    pub wettest: (usize, f32),
    pub driest: (usize, f32),
    /// Months with snow on the ground (SWE > 5 mm).
    pub snow_months: usize,
    pub mean_wind_ms: f32,
    /// Sunshine hours over a year.
    pub sunshine_h_year: f32,
}

pub fn climate_summary(site: &Site) -> ClimateSummary {
    let c = &site.climate;
    let argmax = |v: &[f32; 12]| (0..12).fold(0, |b, i| if v[i] > v[b] { i } else { b });
    let argmin = |v: &[f32; 12]| (0..12).fold(0, |b, i| if v[i] < v[b] { i } else { b });
    let days = [31.0, 28.25, 31.0, 30.0, 31.0, 30.0, 31.0, 31.0, 30.0, 31.0, 30.0, 31.0f32];
    let (w, co) = (argmax(&c.t_mean_c), argmin(&c.t_mean_c));
    let (wet, dry) = (argmax(&c.precip_mm), argmin(&c.precip_mm));
    ClimateSummary {
        koppen: c.koppen_code.clone(),
        group_name: match c.group() {
            'A' => "tropical",
            'B' => "arid",
            'C' => "temperate",
            'D' => "continental",
            'E' => "polar",
            _ => "unknown",
        },
        annual_mean_c: c.t_mean_c.iter().sum::<f32>() / 12.0,
        warmest: (w, c.t_mean_c[w]),
        coldest: (co, c.t_mean_c[co]),
        annual_precip_mm: c.precip_mm.iter().sum(),
        wettest: (wet, c.precip_mm[wet]),
        driest: (dry, c.precip_mm[dry]),
        snow_months: c.snow_swe_mm.iter().filter(|&&s| s > 5.0).count(),
        mean_wind_ms: c.wind_ms.iter().sum::<f32>() / 12.0,
        sunshine_h_year: (0..12).map(|m| c.sunshine_h[m] * days[m]).sum(),
    }
}

/// The summary as plain lines (the CLI prints these; the app shows the same).
pub fn summary_lines(site: &Site) -> Vec<String> {
    let m = land_mix(site);
    let c = climate_summary(site);
    let mut out = vec![
        format!("{}  {:.1} km  ({})", site.name, site.area.size_m / 1000.0, site.height_info.source),
        format!(
            "climate {} ({}): mean {:.1} °C, warmest {} {:.1} °C, coldest {} {:.1} °C",
            c.koppen, c.group_name, c.annual_mean_c, MONTHS[c.warmest.0], c.warmest.1, MONTHS[c.coldest.0], c.coldest.1
        ),
        format!(
            "rain {:.0} mm/yr (wettest {} {:.0}, driest {} {:.0}), snow months {}, wind {:.1} m/s, sun {:.0} h/yr",
            c.annual_precip_mm, MONTHS[c.wettest.0], c.wettest.1, MONTHS[c.driest.0], c.driest.1, c.snow_months, c.mean_wind_ms, c.sunshine_h_year
        ),
        format!(
            "map: land {:.0}%, sea {:.0}%, lake {:.0}%, river {:.0}%, tidal {:.0}%",
            m.water_kinds[0] * 100.0,
            m.water_kinds[1] * 100.0,
            m.water_kinds[2] * 100.0,
            m.water_kinds[3] * 100.0,
            m.water_kinds[4] * 100.0
        ),
        format!(
            "land heights {:.0}..{:.0} m (mean {:.0}), steep {:.0}%, below 2 m {:.0}%, tree cover {:.0}%",
            m.land_min_m,
            m.land_max_m,
            m.land_mean_m,
            m.steep_share * 100.0,
            m.low_share * 100.0,
            m.tree_mean_pct
        ),
        format!("land cover: {}", m.cover.iter().map(|(c, s)| format!("{} {:.0}%", land_cover::name(*c), s * 100.0)).collect::<Vec<_>>().join(", ")),
        format!("{} lakes, {} rivers", site.lakes.len(), site.rivers.len()),
    ];
    let r = wi_convert::checks::check(site);
    for w in r.warnings {
        out.push(format!("warning: {w}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_site_mix() {
        let site = wi_site::example_site(3600.0);
        let m = land_mix(&site);
        let total: f32 = m.water_kinds.iter().sum();
        assert!((total - 1.0).abs() < 1e-4);
        assert!(m.water_kinds[1] > 0.1, "the example has a sea to the south");
        assert!(m.cover.iter().any(|(c, _)| *c == land_cover::TREES));
        let c = climate_summary(&site);
        assert_eq!(c.koppen, site.climate.koppen_code);
        assert!(summary_lines(&site).len() >= 7);
    }
}
