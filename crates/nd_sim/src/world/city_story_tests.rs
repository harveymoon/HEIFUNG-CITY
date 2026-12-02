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
use crate::buildings::Tier;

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

    // A height-limited city story caps the whole city; the Old Town's look
    // spreads, its Historic freeze does not (it holds only where painted).
    w.set_city_story(Some(Story::OldTownCharter));
    assert_eq!(w.height_limit_at(lot), Some(24.0));
    assert_eq!(w.district_look_for(lot, LandUse::Residential), Some(Look::Historic));
    assert!(!w.district_frozen(lot), "the Old Town's freeze stays in painted districts");
    let old = w.create_district(Some("Old Quarter".into())).unwrap();
    w.paint_district_polygon(&square(-half, -half, 2.0 * half), old).unwrap();
    w.set_district_policy(old, PolicyChange { story: Some(Some(Story::OldTownCharter)), ..Default::default() }).unwrap();
    assert!(w.district_frozen(lot), "a painted Old Town keeps what stands");
    w.remove_district(old);

    // Eco Village's farming dial holds in a painted district, not city-wide.
    w.set_city_story(Some(Story::EcoVillage));
    let c = w.lots[lot].center;
    assert_eq!(w.industry_bias_at(c), None, "the city story turns no works to farming");
    let eco = w.create_district(Some("Allotments".into())).unwrap();
    w.paint_district_polygon(&square(-half, -half, 2.0 * half), eco).unwrap();
    w.set_district_policy(eco, PolicyChange { story: Some(Some(Story::EcoVillage)), ..Default::default() }).unwrap();
    assert_eq!(w.industry_bias_at(c), Some(Some(crate::industry::IndustryKind::Farming)));
    w.remove_district(eco);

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

/// [r25-stories] A random story is the same for the same seed and only
/// ever one that suits a whole city (no height limit, builds industry and
/// malls: nothing the New Game screen would have to warn about); over many
/// seeds every one of those comes up. The others carry their cautions.
#[test]
fn a_random_story_suits_a_whole_city() {
    let pool = Story::random_pool();
    assert_eq!(pool, vec![Story::Capsule, Story::WalledQuarter, Story::AfterglowMile, Story::FoundersCampus, Story::LanternLanes, Story::NeoTokyoHeights]);
    let mut seen = std::collections::HashSet::new();
    for seed in 0..400u64 {
        let s = World::random_story(seed);
        assert_eq!(s, World::random_story(seed));
        assert!(s.city_cautions().is_empty(), "{s:?}");
        seen.insert(s);
    }
    assert_eq!(seen.len(), pool.len());
    for s in [Story::OldTownCharter, Story::QuietAcres, Story::Shantytown, Story::EcoVillage, Story::Promenade, Story::EmpireDistrict] {
        assert!(!s.city_cautions().is_empty(), "{s:?} is warned about");
    }
    assert!(Story::EmpireDistrict.city_cautions().iter().any(|c| c.contains("no factories")));
    assert!(Story::OldTownCharter.city_cautions().iter().any(|c| c.contains("no malls")));
}

/// [r25-stories] No new works goes up in an Empire District, by any path:
/// a vacant industrial lot builds a shop (a forced industrial trade is
/// refused), a standing works is never rebuilt (tier upgrades, firms
/// growing, towers all go through `redevelop_with`), and over days of the
/// town growing under it no industrial trade opens in a new building.
#[test]
fn an_empire_city_builds_no_new_industry_by_any_path() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    let works: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.land_use == LandUse::Industrial && b.demolition.is_none() && b.business.is_some()).map(|(id, _)| id).collect();
    assert!(works.len() >= 2, "the town has works: {}", works.len());
    w.set_city_story(Some(Story::EmpireDistrict));
    // A works is not rebuilt.
    let keep = works[0];
    let floors = w.buildings[keep].floors;
    w.redevelop(keep, Tier::High, floors + 4, 1.0);
    assert!(w.buildings[keep].demolition.is_none() && w.buildings[keep].floors == floors, "a works in the Empire District is not rebuilt");
    // Clear another: its lot builds a shop, never a works.
    let gone = works[1];
    let lot = w.buildings[gone].lot;
    let kind = w.buildings[gone].business.as_ref().unwrap().kind;
    w.demolish(gone);
    w.finish_demolition(gone);
    assert!(w.lots[lot].building.is_none(), "the works' lot is vacant");
    assert_eq!(w.lots[lot].land_use, LandUse::Industrial);
    assert!(kind.industry().is_some());
    assert!(w.build_on_as(lot, Some(kind)).is_none(), "a forced industrial trade is refused");
    w.build_on(lot);
    let shop = w.lots[lot].building.expect("a maker's shop goes up");
    assert!(matches!(w.buildings[shop].land_use, LandUse::Commercial | LandUse::Entertainment), "{:?}", w.buildings[shop].land_use);
    assert_eq!(w.buildings[shop].look.map(|l| l == Look::Empire), Some(true));
    // Days pass: nothing industrial opens in a building that was not there.
    let before: std::collections::HashSet<BuildingId> = w.buildings.keys().collect();
    let mut m = IdleMind;
    for _ in 0..6 {
        for _ in 0..crate::clock::MINUTES_PER_DAY {
            w.tick(&mut m);
        }
    }
    let new_works: Vec<String> = w
        .buildings
        .iter()
        .filter(|(id, b)| !before.contains(id) && (b.land_use == LandUse::Industrial && b.business.as_ref().is_none_or(|z| z.kind.industry().is_some())))
        .map(|(_, b)| b.name.clone())
        .collect();
    assert!(new_works.is_empty(), "new works in the Empire District: {new_works:?}");
    let rebuilt: Vec<String> = w.buildings.iter().filter(|(id, b)| before.contains(id) && b.land_use == LandUse::Industrial && b.construction.is_some() && b.demolition.is_some()).map(|(_, b)| b.name.clone()).collect();
    assert!(rebuilt.is_empty(), "works being rebuilt: {rebuilt:?}");
}

/// [r25-stories] A city with no story simulates exactly as before: the
/// field is not even written.
#[test]
fn no_city_story_is_not_written() {
    let w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    let ron = w.to_ron().unwrap();
    assert!(!ron.contains("city_story_asked") && !ron.contains("city: Some"));
}
