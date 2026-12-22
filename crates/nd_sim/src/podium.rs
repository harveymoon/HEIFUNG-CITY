//! [r42-density] The podium tower: Hong Kong's ordinary dense building. A
//! podium of shops fills the whole plot to the sidewalk, 3 to 6 floors;
//! one or two slender towers of apartments or offices, 30 to 60 floors in all,
//! stand on it. It is what expensive, busy land in a high-rise district builds
//! (`World::tall_floors_at`), from the first building, not a tier at a
//! time. The facts are here; the sites and the deals are
//! `world/estate/podium.rs`; `nd_procgen` `buildings/podium.rs` draws it.

use crate::districts::Look;

/// Floors of a podium tower, podium included.
pub const MIN_FLOORS: u8 = 30;
pub const MAX_FLOORS: u8 = 60;
/// Share of the site its podium and its tower (or towers) cover.
pub const PODIUM_COVER: f32 = 0.9;
pub const TOWER_COVER: f32 = 0.36;
/// The site it needs, m2 (a slender 30-floor block and its podium), and
/// the plots it is assembled from at most.
pub const MIN_SITE_M2: f32 = 520.0;
/// A developer goes on buying the plots next door until the site is this
/// big.
pub const WANT_SITE_M2: f32 = 1100.0;
pub const MAX_LOTS: usize = 6;
/// Buildings up to this tall on a plot it wants are bought and pulled down.
pub const MAX_OLD_FLOORS: u8 = 14;
/// How far land must score ([`score`]) for towers, and the score that
/// builds [`MAX_FLOORS`].
pub const SCORE_FROM: f32 = 0.75;
pub const SCORE_FULL: f32 = 1.25;
/// Land density (`Pressure::density_at`) at which a street counts as busy
/// through and through, and what that adds to the score.
pub const BUSY_DENSITY: f32 = 150.0;
pub const BUSY_WEIGHT: f32 = 0.25;

/// Floors of the podium under a tower of `floors`.
pub fn podium_floors(floors: u8) -> u8 {
    (floors / 9).clamp(3, 6).min(floors.saturating_sub(1).max(1))
}

/// What a district's architecture adds to the land's score: the high-rise
/// looks build tall on land others would not; `None` for the looks that
/// are low by design (suburbs, lanes, terraces, eco villages, shacks).
pub fn look_lift(look: Option<Look>) -> Option<f32> {
    match look {
        // The plain city: only its most expensive, busiest streets.
        None => Some(-0.05),
        Some(Look::Kowloon) => Some(0.25),
        Some(Look::SkylineLuxe) => Some(0.2),
        Some(Look::Empire) => Some(0.1),
        Some(Look::NeonStrip) => Some(0.1),
        Some(Look::TechCampus) => Some(0.05),
        Some(Look::Suburban | Look::Eco | Look::NightMarket | Look::Tourist | Look::Historic | Look::Capsule | Look::BrickSteel | Look::Lantern | Look::Garden | Look::HarbourPastel | Look::SolarpunkGreen | Look::GlassCampus | Look::Patchwork) => None,
    }
}

/// The score of land worth `value` under `look`, as busy as `density`.
pub fn score(value: f32, look: Option<Look>, density: f32) -> Option<f32> {
    Some(value + look_lift(look)? + (density / BUSY_DENSITY).clamp(0.0, 1.0) * BUSY_WEIGHT)
}

/// Floors such land builds, or `None` where it builds no towers.
pub fn floors_for_score(s: f32) -> Option<u8> {
    let t = (s - SCORE_FROM) / (SCORE_FULL - SCORE_FROM);
    (t >= 0.0).then(|| (MIN_FLOORS as f32 + (MAX_FLOORS - MIN_FLOORS) as f32 * t.min(1.0)).round() as u8)
}

/// Floor area of a podium tower of `floors` on `ground` m2: the podium's
/// floors and the tower's.
pub fn floor_area(ground: f32, floors: u8) -> f32 {
    let p = podium_floors(floors) as f32;
    ground * (PODIUM_COVER * p + TOWER_COVER * (floors as f32 - p).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_follows_value_look_and_street_life() {
        let f = |v, l, d| score(v, l, d).and_then(floors_for_score);
        // Tsim Sha Tsui on day 10: middling land, a full street, Kowloon.
        assert!(f(0.4, Some(Look::Kowloon), 120.0).is_some());
        // Central: expensive, not busy yet.
        assert!(f(0.68, Some(Look::SkylineLuxe), 20.0).is_some());
        // The same land in a suburb, a lane, an eco village: never.
        for l in [Look::Suburban, Look::Garden, Look::Lantern, Look::SolarpunkGreen, Look::Historic, Look::Patchwork] {
            assert_eq!(f(0.95, Some(l), 400.0), None, "{l:?}");
        }
        // Cheap land in the Walled Quarter, a quiet expensive street in a plain
        // town: no.
        assert_eq!(f(0.1, Some(Look::Kowloon), 400.0), None);
        assert_eq!(f(0.72, None, 30.0), None);
        // More expensive land goes higher, to the top and no further.
        let (a, b) = (f(0.5, Some(Look::SkylineLuxe), 100.0).unwrap(), f(0.8, Some(Look::SkylineLuxe), 100.0).unwrap());
        assert!(a < b && b <= MAX_FLOORS && a >= MIN_FLOORS, "{a} {b}");
        assert_eq!(f(1.0, Some(Look::Kowloon), 400.0), Some(MAX_FLOORS));
    }

    #[test]
    fn a_podium_is_three_to_six_floors_and_fills_the_plot() {
        for f in MIN_FLOORS..=MAX_FLOORS {
            assert!((3..=6).contains(&podium_floors(f)));
        }
        // Plot ratio about 12-20 (Hong Kong's zoning allows 8-15 plus the
        // bonus floors).
        let far = floor_area(900.0, 40) / 900.0;
        assert!((12.0..20.0).contains(&far), "{far}");
    }
}
