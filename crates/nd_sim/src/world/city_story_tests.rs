//! [r25-stories] The city story: the whole city outside the painted
//! districts takes it (looks for new building, height limit, policies booked
//! to the city's row, the street kit's district lookup), a painted district
//! overrides it, standing buildings keep their look, an older save loads
//! with none, a change carries its books, and the height-limited stories'
//! landmark is kept. [r25-empireind] The Empire District's light industry:
//! light trades build, heavy ones never, by every path; heavy works convert.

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
    assert!(!w.trade_allowed(lot, BusinessKind::Smelter) && w.trade_allowed(lot, BusinessKind::Brewery), "the Empire District builds light industry only");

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
    assert!(Story::EmpireDistrict.city_cautions().iter().any(|c| c.contains("no heavy industry")));
    assert!(Story::OldTownCharter.city_cautions().iter().any(|c| c.contains("no malls")));
}

/// [r25-empireind] A trade the Empire District bars where it stands.
fn barred_here(w: &World, b: &crate::buildings::Building) -> bool {
    b.business.as_ref().is_some_and(|z| !w.trade_allowed(b.lot, z.kind))
}

/// [r25-empireind] Operating works of the legacy town, ordinary ones.
fn plain_works(w: &World) -> Vec<BuildingId> {
    w.buildings.iter().filter(|(_, b)| b.land_use == LandUse::Industrial && b.operating() && b.is_grown() && !b.is_special() && b.construction.is_none() && b.demolition.is_none() && b.business.is_some()).map(|(id, _)| id).collect()
}

/// [r25-empireind] The policy kind by kind: every industry business has a
/// call, light ones are allowed, heavy ones barred, trades that are not
/// industry always allowed; the light fallback menu is light.
#[test]
fn the_light_policy_calls_every_kind() {
    use crate::story_defs::IndustryPolicy as P;
    use BusinessKind as K;
    for k in BusinessKind::ALL {
        assert!(P::All.allows(k));
        if k.industry().is_none() {
            assert!(P::Light.allows(k), "{k:?} is not industry");
        }
    }
    for k in [K::Fab, K::Assembly, K::GarmentWorkshop, K::DrugMaker, K::ContainerYard, K::FleetLot, K::TowYard, K::TrashCompany, K::Brewery, K::Distillery, K::Bottler, K::ProteinVat, K::VertFarm, K::Mill, K::Fishery, K::FishPlant, K::FishGutting, K::FishStickFactory, K::BatchingPlant] {
        assert!(P::Light.allows(k), "{k:?} is light");
    }
    for k in [K::GrainFarm, K::Dairy, K::CowFarm, K::ChickenFarm, K::Slaughterhouse, K::OilWell, K::Refinery, K::ChemicalWorks, K::SawMill, K::TextileMill, K::StripMine, K::Quarry, K::CementWorks, K::Smelter, K::Feedlot] {
        assert!(!P::Light.allows(k), "{k:?} is heavy");
    }
    for k in crate::industry::LIGHT_INDUSTRY {
        assert!(P::Light.allows(*k));
    }
    use crate::industry::IndustryKind as I;
    for (k, any) in [(I::Farming, true), (I::OilExtraction, false), (I::Refinery, false), (I::Manufacturing, true), (I::Logistics, true), (I::Fishing, true), (I::Tech, true), (I::Mining, true), (I::Smelting, false), (I::FactoryFarming, false)] {
        assert_eq!(P::Light.allows_kind(k), any, "{k:?}");
    }
    assert_eq!(Story::EmpireDistrict.def().factors.industry, P::Light);
    for s in Story::ALL {
        if s != Story::EmpireDistrict {
            assert_eq!(s.def().factors.industry, P::All, "{s:?} keeps all industry");
        }
    }
}

/// [r25-empireind] In an Empire city an industrial lot builds a light
/// trade, never a heavy one, by every path: the ground's pick, a forced
/// trade, a drawn industry area, a rebuild; a heavy works rebuilt becomes
/// shops, a light one stays a works; over days of growth no heavy trade
/// opens anywhere.
#[test]
fn an_empire_city_builds_light_industry_never_heavy() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    let works = plain_works(&w);
    assert!(works.len() >= 3, "the town has works: {}", works.len());
    w.set_city_story(Some(Story::EmpireDistrict));
    let lot0 = w.buildings[works[0]].lot;
    assert!(!w.trade_allowed(lot0, BusinessKind::Smelter) && w.trade_allowed(lot0, BusinessKind::Fab));
    // A heavy works rebuilt: shops. A light one rebuilt: still a works.
    w.dev_change_trade(works[0], Some(BusinessKind::Smelter)).unwrap();
    assert!(w.works_barred(works[0]));
    w.redevelop(works[0], Tier::High, 3, 1.0);
    assert_eq!(w.buildings[works[0]].land_use, LandUse::Commercial, "a heavy works is rebuilt as shops");
    w.dev_change_trade(works[1], Some(BusinessKind::Fab)).unwrap();
    assert!(!w.works_barred(works[1]));
    w.redevelop(works[1], Tier::Mid, 2, 0.5);
    assert_eq!(w.buildings[works[1]].land_use, LandUse::Industrial, "a light works is rebuilt as a works");
    // Clear another works: a forced heavy trade is refused, a forced light
    // one goes up as a works, and the ground's own pick is light.
    let gone = works[2];
    let lot = w.buildings[gone].lot;
    w.demolish(gone);
    w.finish_demolition(gone);
    assert!(w.lots[lot].building.is_none() && w.lots[lot].land_use == LandUse::Industrial);
    for heavy in [BusinessKind::Smelter, BusinessKind::Refinery, BusinessKind::SawMill, BusinessKind::GrainFarm, BusinessKind::Feedlot] {
        assert!(w.build_on_as(lot, Some(heavy)).is_none(), "{heavy:?} refused");
    }
    let b = w.build_on_as(lot, Some(BusinessKind::Brewery)).expect("a brewery goes up");
    assert_eq!(w.buildings[b].land_use, LandUse::Industrial);
    assert_eq!(w.buildings[b].look, Some(Look::Empire), "drawn in the Empire look");
    // A drawn smelting area over the whole city retools nothing to heavy,
    // and the vacant industrial lots still build light.
    let half = crate::landscape::MAP_EDGE;
    let n = w.set_industry_bias(crate::world::IndustryArea::Polygon(square(-half, -half, 2.0 * half)), Some(crate::industry::IndustryKind::Smelting)).unwrap();
    assert_eq!(n, 0, "no works retooled to a smelter");
    let vacant: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.building.is_none() && l.land_use == LandUse::Industrial).map(|(id, _)| id).take(12).collect();
    let mut built = 0;
    for lid in vacant {
        if let Some(b) = w.build_on_as(lid, None) {
            built += 1;
            assert!(!barred_here(&w, &w.buildings[b]), "a heavy trade on a vacant lot: {:?}", w.buildings[b].business.as_ref().map(|z| z.kind));
            assert_eq!(w.buildings[b].land_use, LandUse::Industrial, "industrial land builds a works");
        }
    }
    let _ = built;
    w.set_industry_bias(crate::world::IndustryArea::Polygon(square(-half, -half, 2.0 * half)), None).unwrap();
    // Days pass: no heavy trade opens anywhere it was not before.
    let before: std::collections::HashSet<BuildingId> = w.buildings.iter().filter(|(_, b)| barred_here(&w, b)).map(|(id, _)| id).collect();
    let mut m = IdleMind;
    for _ in 0..6 {
        for _ in 0..crate::clock::MINUTES_PER_DAY {
            w.tick(&mut m);
        }
    }
    let new_heavy: Vec<String> = w.buildings.iter().filter(|(id, b)| !before.contains(id) && barred_here(&w, b)).map(|(_, b)| format!("{} {:?}", b.name, b.business.as_ref().map(|z| z.kind))).collect();
    assert!(new_heavy.is_empty(), "new heavy trades in the Empire city: {new_heavy:?}");
}

/// [r25-stories] (second review's blocker) [r25-empireind] Every deal that
/// would rebuild a heavy works in the Empire District is refused at its
/// entry: no buy-out, no assembly, no growing over the neighbours, no tower
/// or headquarters site on it. Nothing moves for a refused deal. The
/// owner's own conversion turns it into shops with the books in balance. A
/// light works is not barred and does not convert.
#[test]
fn an_empire_heavy_works_refuses_every_deal_and_converts_to_shops() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    w.set_city_story(Some(Story::EmpireDistrict));
    let works: Vec<BuildingId> = plain_works(&w).into_iter().filter(|id| w.buildings[*id].business.as_ref().is_some_and(|z| !z.closed)).collect();
    assert!(works.len() >= 2, "the town has works: {}", works.len());
    let bid = works[0];
    let lot = w.buildings[bid].lot;
    w.dev_change_trade(bid, Some(BusinessKind::Smelter)).unwrap();
    assert!(w.works_barred(bid));
    // The light one next: not barred, never converted, may grow.
    let light = works[1];
    w.dev_change_trade(light, Some(BusinessKind::Assembly)).unwrap();
    assert!(!w.works_barred(light));
    assert!(!w.convert_works(light), "a light works is not converted");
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
    // A heavy works grows into no plot next door; a works next door is
    // offered nothing of the Empire city for a heavy trade.
    assert!(w.plots_next_to(&w.buildings[bid].plot.lots(lot), LandUse::Industrial, u8::MAX, w.buildings[bid].plot.owner).is_empty(), "a heavy works grows into no Empire plot");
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
    // The smelter packed up moves nowhere in the Empire city; a light
    // trade moving finds an Empire lot.
    if let Some(m) = w.estate.moving.iter().find(|m| m.business.kind == BusinessKind::Smelter) {
        assert_eq!(w.relocation_lot(m), None, "a smelter does not move within the Empire city");
        let mut light_move = m.clone();
        light_move.business = crate::market::Business::new(BusinessKind::Fab, m.jobs);
        if let Some(l) = w.relocation_lot(&light_move) {
            assert!(w.trade_allowed(l, BusinessKind::Fab));
        }
    }
    // Days pass: it opens as shops, the books still balance, the light
    // works is still a works.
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
    assert!(w.buildings.get(light).is_some_and(|b| b.land_use == LandUse::Industrial), "the light works stays");
    let heavy: Vec<String> = w.buildings.iter().filter(|(_, b)| barred_here(&w, b) && b.land_use != LandUse::Industrial).map(|(_, b)| b.name.clone()).collect();
    assert!(heavy.is_empty(), "heavy trades in the Empire District's shops: {heavy:?}");
}

/// [r25-stories] [r25-empireind] The daily turnover: shut heavy works go
/// first, a few a day; light works never; none at all in a city whose story
/// allows all industry.
#[test]
fn empire_heavy_works_turn_into_shops_over_time() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    let mut plain = w.clone();
    w.set_city_story(Some(Story::EmpireDistrict));
    let ids = plain_works(&w);
    assert!(ids.len() >= 3);
    // Half heavy, half light, every one shut: the heavy ones convert first.
    let mut light = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        w.dev_change_trade(*id, Some(if i % 2 == 0 { BusinessKind::Smelter } else { BusinessKind::Fab })).unwrap();
        if i % 2 == 1 {
            light.push(*id);
        }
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
    assert!(done > 0, "shut heavy works turn into shops");
    for id in &light {
        assert_eq!(w.buildings[*id].land_use, LandUse::Industrial, "a light works stays a works");
        assert!(w.buildings[*id].demolition.is_none());
    }
    assert_eq!(w.ledger_sum(), 0);
    plain.set_city_story(Some(Story::OldTownCharter));
    for id in &ids {
        plain.dev_change_trade(*id, Some(BusinessKind::Smelter)).unwrap();
    }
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

/// [r25-stories] (third review) [r25-empireind] A corp builds only light
/// works on vacant industrial land in an Empire city (its heavy specialty
/// gives way to a fab or an assembly hall); a shut works may still become a
/// container yard there (a yard is light industry); a pressure opens no
/// heavy trade on any lot of it, and a chain retools no works to one.
#[test]
fn corps_pressures_and_yards_in_an_empire_city_stay_light() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    w.set_city_story(Some(Story::EmpireDistrict));
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.land_use == LandUse::Industrial && l.building.is_none()).map(|(id, _)| id).collect();
    if !w.corps.corps.is_empty() {
        for &lid in lots.iter().take(8) {
            if let Some(b) = w.corp_build_on(lid, 0) {
                assert!(!barred_here(&w, &w.buildings[b]), "a corp built a heavy works: {:?}", w.buildings[b].business.as_ref().map(|z| z.kind));
            }
        }
    }
    let vacant: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.building.is_none()).map(|(id, _)| id).collect();
    use crate::pressure::PressureKind as PK;
    for heavy in [PK::Slaughterhouse, PK::Quarry, PK::CementWorks, PK::SawMill, PK::TextileMill] {
        assert_eq!(w.pressure_lot(heavy, &vacant), None, "{heavy:?} finds no lot in the Empire city");
        assert_eq!(w.retool_for_chain(heavy, heavy.business().unwrap(), "test"), None, "{heavy:?} retools no works");
    }
    // Shut every works: one may become a container yard, a light trade.
    let works: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.land_use == LandUse::Industrial).map(|(id, _)| id).collect();
    for &bid in &works {
        if let Some(z) = w.buildings[bid].business.as_mut() {
            z.closed = true;
        }
    }
    if let Some(y) = w.convert_to_storage_yard("test") {
        assert!(!barred_here(&w, &w.buildings[y]));
    }
}

/// [r25-stories] (third review) [r25-empireind] Forced openings in an
/// Empire city: a heavy trade is refused on any land; a light trade on
/// industrial land goes up as a works; the town's own trades (a scrap
/// yard) open as anywhere.
#[test]
fn forced_openings_in_an_empire_city_are_never_heavy() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    w.set_city_story(Some(Story::EmpireDistrict));
    let vacant: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.building.is_none() && matches!(l.land_use, LandUse::Commercial | LandUse::Industrial)).map(|(id, _)| id).take(6).collect();
    assert!(!vacant.is_empty());
    let mut light = 0;
    for lid in vacant {
        for heavy in [BusinessKind::Smelter, BusinessKind::Refinery, BusinessKind::StripMine, BusinessKind::ChemicalWorks] {
            assert!(w.build_on_as(lid, Some(heavy)).is_none(), "{heavy:?} refused on any land");
        }
        if w.lots[lid].land_use == LandUse::Industrial {
            if let Some(b) = w.build_on_as(lid, Some(BusinessKind::Assembly)) {
                assert_eq!(w.buildings[b].land_use, LandUse::Industrial);
                light += 1;
            }
        }
    }
    let industrial: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.building.is_none() && l.land_use == LandUse::Industrial).map(|(id, _)| id).take(20).collect();
    for lid in industrial {
        if let Some(b) = w.build_on_as(lid, Some(BusinessKind::Assembly)) {
            assert_eq!(w.buildings[b].land_use, LandUse::Industrial, "a light works goes up as a works");
            light += 1;
        }
    }
    // (The legacy town has few vacant works lots: clear a works for one.)
    let gone = plain_works(&w)[0];
    let lot = w.buildings[gone].lot;
    w.demolish(gone);
    w.finish_demolition(gone);
    assert!(w.build_on_as(lot, Some(BusinessKind::Smelter)).is_none());
    let b = w.build_on_as(lot, Some(BusinessKind::Assembly)).expect("a light works goes up");
    assert_eq!(w.buildings[b].land_use, LandUse::Industrial, "a light works goes up as a works");
    let _ = light;
}
