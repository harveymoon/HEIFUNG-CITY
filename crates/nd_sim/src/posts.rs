//! [r42-density] Posts from floor area: how many jobs a workplace holds.
//! The one place for the rule (`Building::recompute_capacity` and the units
//! of a let building read it; `World::open_posts` moves it).
//!
//! A place opens sparsely (a new office with a desk every 60 m2, about what
//! every office in town ran at before) and fills its floors as it does well
//! and the town has the hands for it, up to a real place of its kind: the
//! catalogue's `floor_per_post` (an office 14 m2 gross a worker, a shop
//! 25-30, a kitchen 15, a factory 35-60). How far a firm has got is saved
//! with it as the floor area it runs a post on (`Building::post_m2`,
//! `Unit::post_m2`; 0: as it opened), so the size of the building, not the
//! number of its floors, sets its staff, and a city saved before the rule
//! loads with the posts it had (migration 30) and fills up from there.

use crate::buildings::Tier;
use crate::market::BusinessKind;
use crate::zoning::LandUse;

/// Share of a plot an ordinary building covers, for its floor area.
pub const BUILT_COVER: f32 = 0.55;
/// Ground taken for a plot nobody has measured (a building not standing in
/// a world yet): the middle plot of a city.
pub const PLOT_M2: f32 = 400.0;
/// Floor area a post takes as a place opens, m2, by land use: offices and
/// shops, nights out, civic halls.
const OPENING_OFFICE: f32 = 60.0;
const OPENING_VENUE: f32 = 100.0;
const OPENING_CIVIC: f32 = 45.0;
/// ... in a league tower, whose hundreds of floors fill over years: one
/// tower opening does not swamp a town's balance (it held 1,500 posts at
/// most).
pub const OPENING_TOWER: f32 = 160.0;
/// ... in a shop unit on the street and in a mall's.
pub const OPENING_SHOP_UNIT: f32 = 50.0;
pub const OPENING_MALL: f32 = 37.0;
/// A factory opens with this many posts a floor on each plot (a line, a
/// store, a yard), whatever the plot.
pub const WORKS_POSTS_A_FLOOR: u16 = 8;
/// Fewest posts of a building that is one business.
pub const MIN_POSTS: u16 = 3;

/// Gross floor area a post takes in a real place of `kind`, m2; `None` for
/// the trades that work their ground (farms, pits, yards, parking lots).
pub fn real_m2(kind: BusinessKind) -> Option<f32> {
    let m = kind.row().floor_per_post;
    (m > 0.0).then_some(m)
}

/// Posts on `area` m2 at one post every `m2`.
pub fn posts_at(area: f32, m2: f32) -> u16 {
    (area / m2.max(1.0)).round().clamp(0.0, 20_000.0) as u16
}

/// Posts a building of `lu` with `area` m2 of floor on `floors` floors
/// over `plots` plots opens with.
pub fn opening_posts(lu: LandUse, area: f32, floors: u8, plots: u16) -> u16 {
    match lu {
        LandUse::Residential | LandUse::Park => 0,
        LandUse::Industrial => floors as u16 * WORKS_POSTS_A_FLOOR * plots,
        LandUse::Commercial => posts_at(area, OPENING_OFFICE).max(MIN_POSTS),
        LandUse::Entertainment => posts_at(area, OPENING_VENUE).max(MIN_POSTS),
        LandUse::Civic => posts_at(area, OPENING_CIVIC).max(MIN_POSTS),
    }
}

/// Posts a unit of `area` m2 opens with (`tower`: in a league tower).
pub fn unit_opening_posts(shopfront: bool, area: f32, tower: bool) -> u16 {
    posts_at(area, if shopfront { OPENING_SHOP_UNIT } else if tower { OPENING_TOWER } else { OPENING_OFFICE })
}

/// Gross floor area an apartment in a podium tower takes, m2, its share of the
/// elevators and landings included (Hong Kong's small, middling and large
/// apartments; ordinary blocks keep their homes a floor).
pub fn apartment_m2(tier: Tier) -> f32 {
    match tier {
        Tier::Low => 45.0,
        Tier::Mid => 65.0,
        Tier::High => 100.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_places_hold_real_numbers_of_people() {
        // An office worker takes 10-15 m2, a shop's 25-35, a cook 15.
        assert_eq!(real_m2(BusinessKind::Office), Some(14.0));
        for k in BusinessKind::ALL {
            let Some(m) = real_m2(k) else { continue };
            assert!((10.0..=100.0).contains(&m), "{k:?}: {m} m2 a post");
            assert!(k.recipe().outputs.is_empty() || m >= 12.0, "{k:?}");
        }
        // Farms, pits and yards go by their ground.
        for k in [BusinessKind::GrainFarm, BusinessKind::StripMine, BusinessKind::Parking, BusinessKind::ContainerYard] {
            assert_eq!(real_m2(k), None, "{k:?}");
        }
    }

    #[test]
    fn bigger_floors_open_with_more_posts() {
        let small = opening_posts(LandUse::Commercial, 600.0, 3, 1);
        let big = opening_posts(LandUse::Commercial, 6000.0, 3, 1);
        assert_eq!((small, big), (10, 100));
        assert_eq!(opening_posts(LandUse::Commercial, 50.0, 1, 1), MIN_POSTS);
        assert_eq!(opening_posts(LandUse::Residential, 5000.0, 9, 1), 0);
    }
}
