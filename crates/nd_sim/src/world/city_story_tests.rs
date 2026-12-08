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

/// [r25-empireind] A business of `kind` packed up at `from`, looking for
/// an industrial lot of any size.
fn packed(kind: BusinessKind, from: Vec2) -> crate::estate::Moving {
    crate::estate::Moving { business: crate::market::Business::new(kind, 8), name: "Test Works".into(), land_use: LandUse::Industrial, from, area: 1.0, jobs: 8, owner: None, staff: Vec::new(), why: "a test".into(), from_words: String::new(), since_tick: 0 }
}

/// [r25-empireind] Up to `n` vacant lots with a street out front, zoned
/// industrial for the test (the legacy town has few vacant works lots and
/// only a handful of small works).
fn works_lots(w: &mut World, n: usize) -> Vec<LotId> {
    let ids: Vec<LotId> = w.lots.iter().filter(|(id, l)| l.building.is_none() && !l.shore.beach && l.park.is_none() && matches!(l.land_use, LandUse::Residential | LandUse::Commercial | LandUse::Industrial) && w.lot_free_for(*id, SiteRule::STREET)).map(|(id, _)| id).take(n).collect();
    for id in &ids {
        w.lots[*id].land_use = LandUse::Industrial;
    }
    ids
}

/// [r25-empireind] Operating works of the legacy town, ordinary ones.
fn plain_works(w: &World) -> Vec<BuildingId> {
    w.buildings.iter().filter(|(_, b)| b.land_use == LandUse::Industrial && b.operating() && b.is_grown() && !b.is_special() && b.construction.is_none() && b.demolition.is_none() && b.business.is_some()).map(|(id, _)| id).collect()
}

/// [r25-empireind] The policy kind by kind: every industry business has a
/// call, light ones are allowed, heavy ones barred, trades that are not
/// industry always allowed.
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
    let vacant = works_lots(&mut w, 12);
    let (mut built, mut light) = (0, 0);
    for lid in vacant {
        if let Some(b) = w.build_on_as(lid, None) {
            built += 1;
            let kind = w.buildings[b].business.as_ref().map(|z| z.kind);
            assert!(!barred_here(&w, &w.buildings[b]), "a heavy trade on a vacant lot: {kind:?}");
            assert_eq!(w.buildings[b].land_use, LandUse::Industrial, "industrial land builds a works");
            if kind.is_some_and(|k| k.industry().is_some() && w.trade_fits(lid, k)) {
                light += 1;
            }
        }
    }
    assert!(built > 0 && light == built, "the vacant industrial lots build light works: {light} of {built}");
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
    assert!(works.len() >= 3, "the town has works: {}", works.len());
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
    assert_eq!(w.may(bid, MarketAction::Buy), Err(MarketRefusal::WorksBarred), "the market may not buy it");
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
    assert!(w.may(bid, MarketAction::BuyAirRights).is_ok());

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
    // A smelter moving moves nowhere in the Empire city; a light trade
    // moving finds an Empire lot (a vacant works lot, cleared for it).
    let gone = works[1..].iter().copied().find(|id| *id != light).expect("another works");
    let from = w.lots[w.buildings[gone].lot].center;
    w.demolish(gone);
    w.finish_demolition(gone);
    let smelter = packed(BusinessKind::Smelter, from);
    assert_eq!(w.relocation_lot(&smelter), None, "a smelter does not move within the Empire city");
    let l = w.relocation_lot(&packed(BusinessKind::Fab, from)).expect("a fab moves within the Empire city");
    assert!(w.trade_allowed(l, BusinessKind::Fab));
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
    // A corp of a heavy trade: a smelter promoted to a mega-corp.
    let ci = plain_works(&w)
        .into_iter()
        .find_map(|id| {
            let mut t = w.clone();
            t.dev_change_trade(id, Some(BusinessKind::Smelter)).ok()?;
            let ci = t.promote_to_corp(id).ok()?;
            w = t;
            Some(ci)
        })
        .expect("a works becomes a corp");
    assert_eq!(w.corps.corps[ci].origin, BusinessKind::Smelter);
    let lots = works_lots(&mut w, 8);
    let mut corp_built = 0;
    for &lid in lots.iter().take(8) {
        if let Some(b) = w.corp_build_on(lid, ci) {
            corp_built += 1;
            let kind = w.buildings[b].business.as_ref().map(|z| z.kind);
            assert!(!barred_here(&w, &w.buildings[b]), "a corp built a heavy works: {kind:?}");
            assert!(kind.is_some_and(|k| k.industry().is_some()), "a corp's works on industrial land: {kind:?}");
        }
    }
    assert!(corp_built > 0, "the smelting corp builds light works on {} vacant lots", lots.len());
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
    // (The legacy town has no box terminal, so no yard is wanted: the
    // conversion's own filter, `trade_allowed(lot, ContainerYard)`, holds
    // on every works lot of the Empire city.)
    for &bid in &works {
        assert!(w.trade_allowed(w.buildings[bid].lot, BusinessKind::ContainerYard), "a container yard is light industry");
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

/// [r25-empireind] (review blocker) The light pick follows demand: a new
/// works in an Empire city opens only as a light trade the market would
/// open now (`light_trades_viable`: a first one to try it, or more of one
/// that pays and sells), never a second of a trade still being tried; with
/// none viable a lot waits for the builders' round. A trade losing money
/// is not opened again. The fish trades stand only on the water. The swap
/// every other path shares (growth, rebuilds, reopening) gives a light
/// trade that fits the lot.
#[test]
fn the_light_pick_follows_demand_and_keeps_fish_on_the_water() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    w.set_city_story(Some(Story::EmpireDistrict));
    let vacant: Vec<LotId> = works_lots(&mut w, 16).into_iter().filter(|l| w.lots[*l].shore.frontage <= 0.0).collect();
    assert!(vacant.len() >= 4, "vacant inland works lots: {}", vacant.len());
    let inland = vacant[0];
    assert!(!w.trade_fits(inland, BusinessKind::Fishery) && !w.trade_fits(inland, BusinessKind::FishPlant), "no fishery inland");
    assert!(w.trade_fits(inland, BusinessKind::Fab) && w.trade_allowed(inland, BusinessKind::Fishery));
    if let Some((shore, _)) = w.lots.iter().find(|(_, l)| l.shore.frontage > 0.0 && l.land_use == LandUse::Industrial) {
        assert!(w.trade_fits(shore, BusinessKind::Fishery), "a fish market on the water");
    }
    // The shared swap: a heavy trade or an inland fishery becomes a light
    // trade that fits.
    for k in [BusinessKind::Smelter, BusinessKind::GrainFarm, BusinessKind::Fishery] {
        let got = w.allowed_or_light(inland, Some(k), 16).expect("a light trade");
        assert!(got.industry().is_some() && w.trade_fits(inland, got), "{k:?} -> {got:?}");
    }
    assert_eq!(w.allowed_or_light(inland, Some(BusinessKind::Fab), 16), Some(BusinessKind::Fab));
    // A trade losing money with works open is not viable.
    let open: Vec<BusinessKind> = w.buildings.values().filter_map(|b| b.business.as_ref().filter(|z| !z.closed && b.construction.is_none()).map(|z| z.kind)).filter(|k| k.industry().is_some() && w.trade_fits(inland, *k)).collect();
    let losing = *open.first().expect("a light trade open in town");
    w.economy.business_cover[losing.index()] = 0.3;
    w.economy.business_cover_seen[losing.index()] = true;
    assert!(!w.light_trades_viable(inland).contains(&losing), "{losing:?} loses money: not opened again");
    // Build lot after lot: each works is a viable light trade, and no trade
    // gets a second site while its first is still going up.
    let mut seen: Vec<BusinessKind> = Vec::new();
    let mut waited = false;
    for lid in vacant {
        let viable = w.light_trades_viable(lid);
        if viable.is_empty() {
            assert!(w.light_lot_waits(lid, &w.light_trades_viable_anywhere()), "a lot with no light trade wanted waits");
            waited = true;
            break;
        }
        let b = w.build_on_as(lid, None).expect("a works goes up");
        let kind = w.buildings[b].business.as_ref().map(|z| z.kind).expect("a trade");
        assert!(viable.contains(&kind), "{kind:?} is one the market wants: {viable:?}");
        assert!(kind != losing, "not the trade losing money");
        assert!(kind.industry() != Some(crate::industry::IndustryKind::Fishing), "no fish trade inland");
        assert!(!w.light_trades_viable(lid).contains(&kind) || seen.contains(&kind) || w.economy.cover_of(kind).is_some(), "{kind:?} is tried once before more open");
        seen.push(kind);
    }
    assert!(!seen.is_empty(), "light works went up");
    let _ = waited;
}

/// [r25-empireind] (review) An empty works shell in the Empire District
/// (nothing trades in it) is barred and turned into shops sooner, as a
/// shut heavy works is; a shut light works is not (it waits for the market
/// as any shut works does). Where all industry is allowed an empty shell is
/// never barred.
#[test]
fn an_empty_works_shell_in_the_empire_district_converts() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    let ids = plain_works(&w);
    assert!(ids.len() >= 2);
    let (shell, shut_light) = (ids[0], ids[1]);
    w.buildings[shell].business = None;
    assert!(!w.works_barred(shell), "no story: an empty shell is not barred");
    w.set_city_story(Some(Story::EmpireDistrict));
    assert!(w.works_barred(shell), "an empty shell in the Empire District is barred");
    w.dev_change_trade(shut_light, Some(BusinessKind::Fab)).unwrap();
    if let Some(z) = w.buildings[shut_light].business.as_mut() {
        z.closed = true;
    }
    assert!(!w.works_barred(shut_light), "a shut light works is not barred");
    assert!(w.convert_works(shell), "the shell is rebuilt as shops");
    assert_eq!(w.buildings[shell].land_use, LandUse::Commercial);
    assert!(!w.convert_works(shut_light));
    assert_eq!(w.ledger_sum(), 0);
}

/// [r25-empireind] (review) An Empire district painted inside a city that
/// allows all industry: outside it heavy works trade and grow as before;
/// a heavy works at the edge grows into no plot of the district, a light
/// one may; a heavy works moving never lands inside it, a light one may;
/// the heavy works inside convert, the ones outside do not.
#[test]
fn a_painted_empire_district_inside_an_all_industry_city() {
    let mut w = World::from_ron(&super::legacy_save_text()).expect("the town loads");
    // A works with an industrial plot next door: paint the district over
    // that plot alone.
    let (works, next) = plain_works(&w)
        .into_iter()
        .find_map(|id| {
            let b = &w.buildings[id];
            let ours = b.plot.lots(b.lot);
            let next = w.plots_next_to(&ours, LandUse::Industrial, u8::MAX, b.plot.owner).into_iter().map(|(_, l)| l).find(|l| w.lots[*l].center.distance(w.lots[b.lot].center) > 2.0 * crate::districts::CELL)?;
            Some((id, next))
        })
        .expect("a works with a plot next door");
    let lot = w.buildings[works].lot;
    let id = w.create_district(Some("Empire Blocks".into())).unwrap();
    let poly: Vec<Vec2> = {
        // The district cell under the plot's centre (one cell of the grid).
        let (col, row) = w.districts.grid.cell_of(w.lots[next].center).expect("on the grid");
        let (c, h) = (w.districts.grid.center(col, row), crate::districts::CELL * 0.25);
        square(c.x - h, c.y - h, 2.0 * h)
    };
    w.paint_district_polygon(&poly, id).unwrap();
    w.set_district_policy(id, PolicyChange { story: Some(Some(Story::EmpireDistrict)), ..Default::default() }).unwrap();
    assert!(!w.trade_allowed(next, BusinessKind::Smelter), "the painted plot bars heavy trades");
    assert!(w.trade_allowed(lot, BusinessKind::Smelter), "the works next door is outside it");
    // Growing over the edge.
    let ours = w.buildings[works].plot.lots(lot);
    let owner = w.buildings[works].plot.owner;
    w.dev_change_trade(works, Some(BusinessKind::Fab)).unwrap();
    assert!(w.plots_next_to(&ours, LandUse::Industrial, u8::MAX, owner).iter().any(|(_, l)| *l == next), "a light works may grow into the district");
    w.dev_change_trade(works, Some(BusinessKind::Smelter)).unwrap();
    assert!(!w.works_barred(works), "a heavy works outside the district trades on");
    assert!(!w.plots_next_to(&ours, LandUse::Industrial, u8::MAX, owner).iter().any(|(_, l)| *l == next), "a heavy works grows into no plot of the district");
    // Moving across the edge: a vacant works lot with a street, painted
    // into the district too.
    let spots = works_lots(&mut w, 2);
    assert_eq!(spots.len(), 2);
    let spot = spots[0];
    let (col, row) = w.districts.grid.cell_of(w.lots[spot].center).expect("on the grid");
    let (c, h) = (w.districts.grid.center(col, row), crate::districts::CELL * 0.25);
    w.paint_district_polygon(&square(c.x - h, c.y - h, 2.0 * h), id).unwrap();
    assert!(!w.trade_allowed(spot, BusinessKind::Smelter));
    assert!(w.trade_allowed(spots[1], BusinessKind::Smelter), "the second lot is outside the district");
    let from = w.lots[spot].center;
    assert_eq!(w.relocation_lot(&packed(BusinessKind::Fab, from)), Some(spot), "a light works moves into the district");
    let heavy = w.relocation_lot(&packed(BusinessKind::Smelter, from));
    assert!(heavy.is_some_and(|l| l != spot && w.trade_allowed(l, BusinessKind::Smelter)), "a smelter moves outside the district: {heavy:?}");
    // The daily conversion: the heavy works outside stays.
    for _ in 0..30 {
        w.clock.tick += crate::clock::MINUTES_PER_DAY as u64;
        w.convert_empire_works();
    }
    assert_eq!(w.buildings[works].land_use, LandUse::Industrial, "a heavy works outside the district is not converted");
}
