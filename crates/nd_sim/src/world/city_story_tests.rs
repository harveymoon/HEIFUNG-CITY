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
use crate::world::estate::DealStep;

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
    // A works is not rebuilt as a works: an ordinary rebuild makes it shops.
    let keep = works[0];
    w.redevelop(keep, Tier::High, 3, 1.0);
    assert_eq!(w.buildings[keep].land_use, LandUse::Commercial, "a works in the Empire District is rebuilt as shops");
    assert!(w.buildings[keep].business.as_ref().is_none_or(|z| z.kind.industry().is_none()), "no works trade in it");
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
        .filter(|(id, b)| !before.contains(id) && (b.land_use == LandUse::Industrial || b.business.as_ref().is_some_and(|z| z.kind.industry().is_some())))
        .map(|(_, b)| b.name.clone())
        .collect();
    assert!(new_works.is_empty(), "new works in the Empire District: {new_works:?}");
    let rebuilt: Vec<String> = w.buildings.iter().filter(|(id, b)| before.contains(id) && b.land_use == LandUse::Industrial && b.construction.is_some() && b.demolition.as_ref().is_some_and(|d| !d.clear_lot)).map(|(_, b)| format!("{} {:?}", b.name, b.demolition.as_ref().map(|d| d.reason))).collect();
    // (A burnt-out works being cleared, `clear_lot`, is fine: its lot then
    // builds through `build_on`, which puts up shops, checked above.)
    assert!(rebuilt.is_empty(), "works being rebuilt: {rebuilt:?}");
    let industrial_trades: Vec<String> = w.buildings.iter().filter(|(_, b)| b.land_use != LandUse::Industrial && b.business.as_ref().is_some_and(|z| z.kind.industry().is_some())).map(|(_, b)| b.name.clone()).collect();
    assert!(industrial_trades.is_empty(), "works trades in converted buildings: {industrial_trades:?}");
}

/// [r25-stories] (second review's blocker) Every deal that would rebuild a
/// works in the Empire District is refused at its entry: no buy-out, no
/// assembly, no growing over the neighbours, no tower or headquarters site
/// on it. Nothing moves for a refused deal (no money, no business, no
/// demolition). The owner's own conversion turns it into shops with the
/// books in balance.
#[test]
fn an_empire_works_refuses_every_deal_and_converts_to_shops() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    w.set_city_story(Some(Story::EmpireDistrict));
    let works: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.land_use == LandUse::Industrial && b.operating() && b.is_grown() && !b.is_special() && b.construction.is_none() && b.demolition.is_none() && b.business.as_ref().is_some_and(|z| !z.closed)).map(|(id, _)| id).collect();
    assert!(works.len() >= 2, "the town has works: {}", works.len());
    let bid = works[0];
    let lot = w.buildings[bid].lot;
    assert!(w.works_barred(bid) && !w.industry_allowed(lot));
    // Make every deal worth doing: a rich works wanting to grow.
    if let Some(z) = w.buildings[bid].business.as_mut() {
        z.wants_expand = true;
    }
    let snapshot = |w: &World| {
        let b = &w.buildings[bid];
        let acct = w.business_account(bid).map(|a| w.economy.bank.balance_units(a));
        let demolishing = w.buildings.values().filter(|b| b.demolition.is_some()).count();
        let s = &w.estate.stats;
        (b.land_use, b.business.as_ref().map(|z| z.kind), b.plot.owner, b.floors, acct, w.economy.bank.balance_units(Account::Outside), demolishing, s.buyouts_total, s.merges_total, s.assemblies_total, w.estate.moving.len(), w.ledger_sum())
    };
    let before = snapshot(&w);
    assert!(!w.buyable(bid), "the market may not buy it");
    let mut rng = w.erng(0x7E57);
    assert!(matches!(w.buy_out_step(bid, &mut rng, None), DealStep::Off), "no buy-out");
    assert!(matches!(w.buy_out_step(bid, &mut rng, Some(Tier::High)), DealStep::Off), "no buy-out at the land market's tier");
    assert!(matches!(w.assemble_step(bid, None, &mut rng).0, DealStep::Off), "no assembly");
    assert!(!w.expand_into_neighbours(bid), "no growing over the neighbours");
    assert!(!w.grow_site_in_place(bid), "no spreading over the open ground");
    assert!(!w.tower_plot_ok(lot, LandUse::Industrial) && !w.tower_plot_ok(lot, w.lots[lot].land_use), "no tower site on it");
    assert!(!w.hq_plot_ok(lot), "no headquarters site on it");
    let copy = w.buildings[bid].clone();
    assert!(!w.mall_site_ok(bid) && !w.mall_rebuild_candidate(bid, &copy), "no mall");
    assert_eq!(snapshot(&w), before, "a refused deal moves nothing");
    // A supertall next door may still buy the air over it (nothing is rebuilt).
    assert!(w.air_rights_sellable(bid));

    // The owner's conversion: the works comes down for shops.
    let moving = w.estate.moving.len();
    assert!(w.convert_works(bid));
    let b = &w.buildings[bid];
    assert_eq!(b.land_use, LandUse::Commercial);
    assert!(b.demolition.is_some() && b.construction.is_some(), "it is being rebuilt");
    assert!(b.business.as_ref().is_none_or(|z| z.kind.industry().is_none()), "a shop opens in it, not a works: {:?}", b.business.as_ref().map(|z| z.kind));
    assert_eq!(b.plot.owner, before.2, "the owner keeps it: nothing was sold");
    assert!(w.estate.moving.len() >= moving, "its business packs up to move");
    assert_eq!(w.estate.stats.works_converted_total, 1);
    assert_eq!(w.ledger_sum(), 0, "the books balance");
    assert!(!w.convert_works(bid), "once");
    // Days pass: it opens as shops, the moved works never lands in the
    // Empire District, and the books still balance.
    let mut m = IdleMind;
    for _ in 0..4 {
        for _ in 0..crate::clock::MINUTES_PER_DAY {
            w.tick(&mut m);
        }
    }
    assert_eq!(w.ledger_sum(), 0, "the books balance after the move");
    let b = &w.buildings[bid];
    assert_eq!(b.land_use, LandUse::Commercial);
    assert!(b.business.as_ref().is_none_or(|z| z.kind.industry().is_none()));
    let new_works: Vec<String> = w.buildings.iter().filter(|(_, b)| b.business.as_ref().is_some_and(|z| z.kind.industry().is_some()) && !w.industry_allowed(b.lot) && b.land_use != LandUse::Industrial).map(|(_, b)| b.name.clone()).collect();
    assert!(new_works.is_empty(), "works trades in the Empire District's shops: {new_works:?}");
}

/// [r25-stories] The daily turnover: shut works go first, a few a day, and
/// none at all in a city whose story allows industry.
#[test]
fn empire_works_turn_into_shops_over_time() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    let mut plain = w.clone();
    w.set_city_story(Some(Story::EmpireDistrict));
    let works = |w: &World| w.buildings.values().filter(|b| b.land_use == LandUse::Industrial && !b.is_special()).count();
    let start = works(&w);
    // Shut every works: they convert first.
    let ids: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.land_use == LandUse::Industrial && !b.is_special()).map(|(id, _)| id).collect();
    for id in &ids {
        if let Some(z) = w.buildings[*id].business.as_mut() {
            z.closed = true;
        }
    }
    let mut done = 0;
    for _ in 0..10 {
        w.clock.tick += crate::clock::MINUTES_PER_DAY as u64;
        w.convert_empire_works();
        let now = w.estate.stats.works_converted_total as usize;
        assert!(now - done <= crate::world::districts::WORKS_CONVERT_PER_DAY, "at most a few a day");
        done = now;
    }
    assert!(done > 0, "shut works turn into shops");
    assert!(works(&w) <= start - done);
    assert_eq!(w.ledger_sum(), 0);
    plain.set_city_story(Some(Story::OldTownCharter));
    plain.convert_empire_works();
    assert_eq!(plain.estate.stats.works_converted_total, 0, "no conversion where industry is allowed");
}

/// [r25-stories] A city with no story simulates exactly as before: the
/// field is not even written.
#[test]
fn no_city_story_is_not_written() {
    let w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    let ron = w.to_ron().unwrap();
    assert!(!ron.contains("city_story_asked") && !ron.contains("city: Some"));
}

/// [r25-stories] (second review) An Old Town city story pays no heritage
/// grant across the city (its freeze holds only in painted districts); a
/// painted Old Town pays its owners.
#[test]
fn an_old_town_city_story_pays_heritage_only_where_painted() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    w.set_city_story(Some(Story::OldTownCharter));
    assert!(w.districts.city.as_ref().unwrap().policies.heritage_grant > 0.0, "the Old Town's row has a grant");
    let lot = w.buildings.values().find(|b| b.operating() && b.is_grown() && b.land_use == LandUse::Residential).map(|b| b.lot).unwrap();
    let bid = w.lots[lot].building.unwrap();
    assert!(!w.heritage_paid_on(lot) && w.heritage_wear_cut(bid) == 0.0);
    let mut m = IdleMind;
    for _ in 0..(crate::clock::MINUTES_PER_DAY + 60) {
        w.tick(&mut m);
    }
    let city = w.districts.city.as_ref().unwrap();
    let paid = city.books.yesterday[Policy::HeritageGrant.index()] + city.books.today[Policy::HeritageGrant.index()];
    assert_eq!(paid, 0.0, "no grant city-wide");
    // Painted, it pays.
    let half = crate::landscape::MAP_EDGE;
    let old = w.create_district(Some("Old Quarter".into())).unwrap();
    w.paint_district_polygon(&square(-half, -half, 2.0 * half), old).unwrap();
    w.set_district_policy(old, PolicyChange { story: Some(Some(Story::OldTownCharter)), ..Default::default() }).unwrap();
    assert!(w.district_frozen(lot) && w.heritage_paid_on(lot) && w.heritage_wear_cut(bid) > 0.0);
    for _ in 0..crate::clock::MINUTES_PER_DAY {
        w.tick(&mut m);
    }
    let d = w.districts.get(old).unwrap();
    let paid = d.books.yesterday[Policy::HeritageGrant.index()] + d.books.today[Policy::HeritageGrant.index()];
    assert!(paid < 0.0, "a painted Old Town pays its owners: {paid}");
    assert_eq!(w.ledger_sum(), 0);
}

/// [r25-stories] (second review) The city story's landmark stands near the
/// middle of the town and is never a trade drawn in its own look.
#[test]
fn the_city_landmark_is_central_and_wears_the_story() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    w.set_city_story(Some(Story::OldTownCharter));
    w.daily_landmarks();
    let lm = w.districts.city.as_ref().unwrap().landmark.expect("a landmark");
    let b = &w.buildings[lm];
    assert!(b.business.as_ref().is_none_or(|z| !z.kind.wears_own_look()), "{:?}", b.business.as_ref().map(|z| z.kind));
    assert!(b.plot.form.is_none_or(|f| f == crate::estate::Form::Merged));
    let centre = w.city_centre();
    let d = w.lots[b.lot].center.distance(centre);
    let mut all: Vec<f32> = w.buildings.values().filter(|x| World::landmark_fit(x)).map(|x| w.lots[x.lot].center.distance(centre)).collect();
    all.sort_by(f32::total_cmp);
    assert!(d <= all[all.len() / 2], "nearer the middle than half the candidates: {d} of {:?}", &all[..all.len().min(5)]);
}

/// [r25-stories] (third review) No corp builds a works on vacant industrial
/// land, and no shut works turns into a container yard, where the story
/// allows no industry.
#[test]
fn no_corp_works_and_no_storage_yard_in_an_empire_city() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    w.set_city_story(Some(Story::EmpireDistrict));
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.land_use == LandUse::Industrial).map(|(id, _)| id).collect();
    for &lid in &lots {
        assert!(!w.industry_allowed(lid));
    }
    if !w.corps.corps.is_empty() {
        for &lid in lots.iter().take(8) {
            assert!(w.corp_build_on(lid, 0).is_none(), "a corp builds no works in the Empire city");
        }
        for (_, buy) in w.corp_candidates(0) {
            if let super::corp::Buy::Land(lid) = buy {
                assert_ne!(w.lots[lid].land_use, LandUse::Industrial, "no industrial land offered to a corp");
            }
        }
    }
    // Shut every works: none may become a container yard.
    let works: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.land_use == LandUse::Industrial).map(|(id, _)| id).collect();
    for &bid in &works {
        if let Some(z) = w.buildings[bid].business.as_mut() {
            z.closed = true;
        }
    }
    let yards_before = w.buildings.values().filter(|b| b.business.as_ref().is_some_and(|z| z.kind == BusinessKind::ContainerYard)).count();
    let _ = w.convert_to_storage_yard("test");
    let yards_after = w.buildings.values().filter(|b| b.business.as_ref().is_some_and(|z| z.kind == BusinessKind::ContainerYard)).count();
    assert_eq!(yards_before, yards_after, "no works turned into a container yard");
}

/// [r25-stories] (third review) Forced openings where the story allows no
/// industry: an industry trade is refused on any land, any other trade on
/// industrial land goes up on commercial terms.
#[test]
fn forced_openings_in_an_empire_city_are_never_works() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    w.set_city_story(Some(Story::EmpireDistrict));
    let vacant: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.building.is_none() && matches!(l.land_use, LandUse::Commercial | LandUse::Industrial)).map(|(id, _)| id).collect();
    let mut tried = 0;
    for lid in vacant {
        if tried >= 6 {
            break;
        }
        tried += 1;
        assert!(w.build_on_as(lid, Some(BusinessKind::Assembly)).is_none(), "no works trade on any land");
        if let Some(b) = w.build_on_as(lid, Some(BusinessKind::ScrapYard)) {
            assert_ne!(w.buildings[b].land_use, LandUse::Industrial, "no industrial-land building");
        }
    }
}
