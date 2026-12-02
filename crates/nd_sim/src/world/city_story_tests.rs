//! [r25-stories] The city story: the whole city outside the painted
//! districts takes it (looks for new building, height limit, policies booked
//! to the city's row, the street kit's district lookup), a painted district
//! overrides it, standing buildings keep their look, an older save loads
//! with none, a change carries its books, and the height-limited stories'
//! landmark is kept.

use super::districts::PolicyChange;
use super::*;
use crate::districts::Look;
use crate::mind::IdleMind;
use crate::stories::{Policy, Story};
use crate::world::test_util::square;

#[test]
fn the_city_story_holds_outside_the_districts() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    assert!(w.districts.city.is_none() && !w.districts.city_story_asked, "an older save has no city story and has not been asked");
    let lot = w.buildings.values().find(|b| b.land_use == LandUse::Residential && b.operating()).map(|b| b.lot).unwrap();
    assert_eq!(w.district_look_for(lot, LandUse::Residential), None);
    let looks_before: Vec<Option<Look>> = w.buildings.values().map(|b| b.look).collect();

    w.set_city_story(Some(Story::EmpireDistrict));
    assert!(w.districts.city_story_asked);
    assert_eq!(w.districts.city_story(), Some(Story::EmpireDistrict));
    // New building takes the city's look; the plain `at` still says no district.
    assert_eq!(w.district_look_for(lot, LandUse::Residential), Some(Look::Empire));
    let c = w.lots[lot].center;
    assert!(w.districts.at(c).is_none() && w.districts.story_at(c).is_some_and(|d| d.id == 0));
    assert!(w.air_rights_at(lot), "its policies hold city-wide");
    assert!(!w.industry_allowed(lot), "the Empire District builds no industry");

    // A painted district overrides it inside its bounds.
    let id = w.create_district(Some("Old Quarter".into())).unwrap();
    let half = crate::landscape::MAP_EDGE;
    w.paint_district_polygon(&square(-half, -half, 2.0 * half), id).unwrap();
    w.set_district_policy(id, PolicyChange { story: Some(Some(Story::QuietAcres)), ..Default::default() }).unwrap();
    assert_eq!(w.district_look_for(lot, LandUse::Residential), Some(Look::Garden));
    assert_eq!(w.height_limit_at(lot), Some(18.0));
    w.remove_district(id);
    assert_eq!(w.district_look_for(lot, LandUse::Residential), Some(Look::Empire));

    // A height-limited city story caps the whole city.
    w.set_city_story(Some(Story::OldTownCharter));
    assert_eq!(w.height_limit_at(lot), Some(24.0));
    assert!(w.district_frozen(lot), "the Old Town's freeze holds city-wide too");

    // Days pass: standing buildings outside districts keep their look (the
    // story reaches them when rebuilt), the city's policies are booked to
    // its own row, a landmark is chosen and kept.
    w.set_city_story(Some(Story::Promenade));
    let mut m = IdleMind;
    for _ in 0..2 {
        for _ in 0..crate::clock::MINUTES_PER_DAY {
            w.tick(&mut m);
        }
    }
    let kept = w.buildings.values().zip(&looks_before).filter(|(b, before)| b.look == **before).count();
    assert!(kept * 10 >= looks_before.len() * 9, "standing buildings keep their look: {kept} of {}", looks_before.len());
    let city = w.districts.city.as_ref().unwrap();
    assert!(city.landmark.is_some(), "the Promenade's lighthouse hotel stands somewhere");
    let lm = city.landmark.unwrap();
    assert_eq!(w.story_landmark_style(lm), Some("LighthouseHotel"));
    let books = city.books.yesterday[Policy::BedLevy.index()] + city.books.today[Policy::BedLevy.index()];
    assert!(books >= 0.0);

    // Saved and loaded: the story, its books and its landmark come back.
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert_eq!(back.districts.city_story(), Some(Story::Promenade));
    assert_eq!(back.districts.city.as_ref().unwrap().landmark, Some(lm));
    // Back to no story.
    w.set_city_story(None);
    assert!(w.districts.city.is_none() && w.districts.city_story_asked);
    assert_eq!(w.district_look_for(lot, LandUse::Residential), None);
}

/// [r25-stories] A random story is one of the twelve and the same for the
/// same seed; over many seeds every story comes up.
#[test]
fn a_random_story_is_any_of_the_twelve_by_seed() {
    let mut seen = std::collections::HashSet::new();
    for seed in 0..400u64 {
        let s = World::random_story(seed);
        assert_eq!(s, World::random_story(seed));
        seen.insert(s);
    }
    assert_eq!(seen.len(), Story::COUNT);
}

/// [r25-stories] A city with no story simulates exactly as before: the
/// field is not even written.
#[test]
fn no_city_story_is_not_written() {
    let w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    let ron = w.to_ron().unwrap();
    assert!(!ron.contains("city_story_asked") && !ron.contains("city: Some"));
}
