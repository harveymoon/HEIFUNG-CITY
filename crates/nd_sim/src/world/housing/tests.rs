//! [r46-estates] Housing estates on the `World`.

use super::*;
use crate::districts::{Look, ResidentialSpec};
use crate::estate::{Pressure, PRESSURE_CELL};
use crate::geom::{poly_inside, polygon_area};
use crate::housing::layout::corners;
use crate::world::test_util::{move_in, rect};
use crate::zoning::polygon_centroid;

/// Flat ground cut into blocks of 120 by 80 m by streets, all of it zoned
/// for homes, one district of `spec` over the blocks `cols` (by column).
fn blocks(nx: usize, ny: usize, spec: ResidentialSpec, cols: std::ops::Range<usize>) -> World {
    blocks_on(super::super::density_tests::town(), Vec2::ZERO, nx, ny, spec, cols)
}

/// [`blocks`] on the ground of `w`, around `at`.
fn blocks_on(mut w: World, at: Vec2, nx: usize, ny: usize, spec: ResidentialSpec, cols: std::ops::Range<usize>) -> World {
    let (bw, bh) = (134.0, 94.0);
    let (x0, y0) = (at.x - nx as f32 * bw * 0.5, at.y - ny as f32 * bh * 0.5);
    for i in 0..=nx {
        let x = x0 + i as f32 * bw;
        w.add_road(&[Vec2::new(x, y0), Vec2::new(x, y0 + ny as f32 * bh)], 1, 1);
    }
    for j in 0..=ny {
        let y = y0 + j as f32 * bh;
        w.add_road(&[Vec2::new(x0, y), Vec2::new(x0 + nx as f32 * bw, y)], 1, 1);
    }
    for i in 0..nx {
        for j in 0..ny {
            w.add_zone(rect(x0 + i as f32 * bw + 7.0, y0 + j as f32 * bh + 7.0, bw - 14.0, bh - 14.0), LandUse::Residential);
        }
    }
    let d = w.create_district(Some("Jade Bay".into())).unwrap();
    w.paint_district_polygon(&rect(x0 + cols.start as f32 * bw, y0, cols.len() as f32 * bw, ny as f32 * bh), d).unwrap();
    w.set_district_policy(d, PolicyChange { residential: Some(Some(spec)), ..Default::default() }).unwrap();
    w.skyline.always = true;
    w.land_value.fill(0.45);
    w.estate.pressure = Pressure::new(w.grid_half(PRESSURE_CELL));
    w.estate.pressure.always = true;
    w
}

fn order(seed: u64) -> HousingOrder {
    HousingOrder { seed, ..Default::default() }
}

/// Every block of an estate stands on a lot of its own that fronts a street
/// and takes a van, the building clear of its lot's edges, no lot over
/// another, and all of them the same building to the sim.
fn check_laid_out(w: &World, id: HousingId) {
    let e = &w.estate.housing[id];
    let n = e.blocks.len();
    assert!((MIN_BLOCKS..=MAX_BLOCKS).contains(&n), "{n} blocks");
    let mut homes = Vec::new();
    for (i, k) in e.blocks.iter().enumerate() {
        let bid = k.building.expect("staked out");
        let b = &w.buildings[bid];
        let lot = &w.lots[b.lot];
        assert_eq!(lot.building, Some(bid));
        assert!(lot.usable() && lot.car_access(), "block {}: a street at its door, a van gets in", i + 1);
        assert!(lot.front_dir.dot(e.outlook(k)) > 0.7, "{:?} {}: its door is on the street its building looks at, not on the one beside it", e.design.plan, i + 1);
        assert!(poly_inside(&lot.polygon, &corners(k.at, k.facing, e.design.half)), "block {} stands on its own plot", i + 1);
        assert_eq!((b.floors, b.tier, b.look, b.land_use), (e.design.floors, e.design.tier, e.design.look, LandUse::Residential));
        assert_eq!(b.plot.housing.map(|p| (p.estate, p.no)), Some((id, (i + 1) as u8)));
        assert_eq!(w.looks_seed(bid) == e.design.seed, e.design.same);
        homes.push(b.planned_capacity().0);
        // (A hand's breadth in from the edge the two share.)
        let inner: Vec<Vec2> = lot.polygon.iter().map(|p| *p + (lot.center - *p).normalize() * 0.1).collect();
        for j in 0..i {
            let other = &w.lots[w.buildings[e.blocks[j].building.unwrap()].lot];
            assert!(!crate::zoning::polygons_overlap(&inner, &other.polygon), "{:?}: plots {} and {} overlap", e.design.plan, i + 1, j + 1);
        }
    }
    if !e.design.plan.is_house() {
        assert!(homes.iter().all(|h| *h == homes[0] && *h == e.design.homes()), "{homes:?}");
        // Plots alike: within a tenth of one another in their row.
        let ground: f32 = e.blocks.iter().map(|b| w.lots[w.buildings[b.building.unwrap()].lot].area()).sum();
        assert!((ground - polygon_area(&e.site).abs()).abs() < ground * 0.03, "the plots are the estate's ground: {ground} of {}", polygon_area(&e.site));
    }
}

/// A developer takes empty plots side by side and lays them out anew: every
/// design finds a place in a district of its architecture.
#[test]
fn every_design_is_laid_out_on_plots_side_by_side() {
    for (spec, plan) in [
        (ResidentialSpec::Kowloon, BlockPlan::Tower),
        (ResidentialSpec::Kowloon, BlockPlan::Slab),
        (ResidentialSpec::Lantern, BlockPlan::Walkup),
        (ResidentialSpec::SkylineLuxe, BlockPlan::Luxe),
        (ResidentialSpec::Suburban, BlockPlan::House),
    ] {
        let mut w = blocks(3, 3, spec, 0..3);
        let lots = w.lots.len();
        let id = w.force_housing(&HousingOrder { plan: Some(plan), ..order(3) }).unwrap_or_else(|e| panic!("{plan:?}: {e}"));
        check_laid_out(&w, id);
        let e = &w.estate.housing[id];
        assert_eq!((e.design.plan, e.state, e.phase), (plan, HousingState::Building, 0));
        assert!(!e.name.is_empty() && !e.firm.is_empty() && e.developer.is_some());
        assert_eq!(plan.is_house(), w.lots.len() == lots, "houses keep the plots there are");
        // Saved and loaded: the same estate, and blocks that know theirs.
        let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
        assert_eq!(back.estate.housing[id], w.estate.housing[id]);
        check_laid_out(&back, id);
        assert_same_save(&back, &w);
    }
}

/// Two worlds that save the very same; else the first lines that differ.
/// (Not compared: the finishes of buildings, which the drawing keeps, and
/// the counts that caches go by, which start afresh with a load.)
fn assert_same_save(a: &World, b: &World) {
    let kept = |l: &&str| ![crate::paintwork::FIELD, "plan_version:", "version:"].iter().any(|f| l.trim_start().starts_with(f));
    let lines = |w: &World| w.to_ron().unwrap().lines().filter(kept).map(str::to_string).collect::<Vec<_>>();
    let (a, b) = (lines(a), lines(b));
    let near = |v: &[String], i: usize| v[i.saturating_sub(12)..(i + 3).min(v.len())].join("\n");
    if let Some(i) = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i)) {
        panic!("line {i} of {} and {}:\n{}\n---\n{}", a.len(), b.len(), near(&a, i.min(a.len())), near(&b, i.min(b.len())));
    }
}

/// Somebody would not sell: the plots go around the corner of what stands
/// there, and stay plots to their residents and vans when the streets around
/// them are laid out again.
#[test]
fn plots_go_around_a_neighbor_who_would_not_sell() {
    /// A corner that points into the plot.
    fn notched(p: &[Vec2]) -> bool {
        let n = p.len();
        (0..n).any(|i| {
            let (a, b) = ((p[i] - p[(i + n - 1) % n]).normalize_or_zero(), (p[(i + 1) % n] - p[i]).normalize_or_zero());
            a.perp_dot(b) < -0.6
        })
    }
    let (mut tried, mut around) = (0, 0);
    for k in 0..6 {
        let mut w = blocks(1, 1, ResidentialSpec::Kowloon, 0..1);
        let mut row: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.center.y > 0.0 && l.center.x.abs() < 40.0).map(|(id, _)| id).collect();
        row.sort_by(|a, b| w.lots[*a].center.x.total_cmp(&w.lots[*b].center.x));
        let stays = crate::world::test_util::built(&mut w, row[k % row.len()]).expect("a house");
        let Ok(id) = w.force_housing(&HousingOrder { plan: Some(BlockPlan::Tower), bar: HousingBar::Empty, ..order(3) }) else { continue };
        check_laid_out(&w, id);
        tried += 1;
        let lots: Vec<LotId> = w.estate.housing[id].blocks.iter().map(|b| w.buildings[b.building.unwrap()].lot).collect();
        around += lots.iter().filter(|l| notched(&w.lots[**l].polygon)).count();
        // A new street beside the block: every plot in reach is judged again.
        w.add_road(&[Vec2::new(-67.0, 47.0), Vec2::new(-67.0, 120.0), Vec2::new(67.0, 120.0), Vec2::new(67.0, 47.0)], 1, 1);
        check_laid_out(&w, id);
        assert!(w.buildings.contains_key(stays));
    }
    assert!(tried >= 3 && around > 0, "{tried} laid out, {around} plots around a corner");
}

/// Two blocks of streets on a hillside that climbs `slope`, clear of the water
/// and of the map's own highways (their heights pull a street's down).
fn hillside(slope: f32) -> World {
    use crate::landscape::{LandscapeParams, LandscapePreset};
    let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: LandscapeParams::preset(LandscapePreset::Plains, 7), ..WorldConfig::test_town() });
    let clear = |p: &Vec2| w.landscape.water_distance(*p) > 150.0 && w.roads.nodes.iter().all(|n| n.pos.distance(*p) > 300.0);
    let at = (0..400).map(|k| Vec2::new((k % 20) as f32, (k / 20) as f32) * 60.0 - Vec2::splat(570.0)).find(clear).expect("a dry spot with no road near");
    w.landscape.reshape_for_test(move |p, h| {
        let d = p - at;
        if d.abs().max_element() > 250.0 { h } else { 60.0 + slope * d.y }
    });
    blocks_on(w, at, 1, 2, ResidentialSpec::Kowloon, 0..1)
}

/// On a hillside the plots of an estate share one ground: level under every
/// building, at the street's height along the streets, and one height where
/// two of them meet, so there is no wall between them. A plot whose block is
/// gone is level with its own street again. Where the hill is too steep for
/// one garden, nobody lays one out.
#[test]
fn the_plots_of_an_estate_share_one_ground() {
    use crate::geom::distance_to_outline;
    let mut w = hillside(0.04);
    let id = w.force_housing(&HousingOrder { plan: Some(BlockPlan::Tower), ..order(3) }).unwrap();
    check_laid_out(&w, id);
    let e = w.estate.housing[id].clone();
    let lots: Vec<LotId> = e.blocks.iter().map(|b| w.buildings[b.building.unwrap()].lot).collect();
    let floor = |w: &World, l: LotId| w.ground.floor(l).unwrap();
    let (mut lo, mut hi, mut met, mut by_street) = (f32::MAX, f32::MIN, 0, 0);
    for (i, k) in e.blocks.iter().enumerate() {
        let f = floor(&w, lots[i]);
        assert!(f.grade.is_some(), "block {}: on its own ground", i + 1);
        (lo, hi) = (lo.min(f.pad), hi.max(f.pad));
        assert!((f.at(k.at) - f.pad).abs() < 0.01, "block {}: {} under it, its floor at {}", i + 1, f.at(k.at), f.pad);
        // (No deeper at a corner than its foundation goes: `FOOTING` where
        // it is drawn.)
        for q in corners(k.at, k.facing, e.design.half) {
            assert!((f.at(q) - f.pad).abs() < 0.5, "block {}: {} at {q}, its floor at {}", i + 1, f.at(q), f.pad);
        }
        let poly = w.lots[lots[i]].polygon.clone();
        for (s, a) in poly.iter().enumerate() {
            for p in (0..=8).map(|t| a.lerp(poly[(s + 1) % poly.len()], t as f32 / 8.0)) {
                for (j, other) in lots.iter().enumerate().filter(|(j, _)| *j != i) {
                    if distance_to_outline(p, &w.lots[*other].polygon) < 0.01 {
                        let z = floor(&w, *other).at(p);
                        assert!((z - f.at(p)).abs() < 1e-3, "plots {} and {} meet at {} and {z}", i + 1, j + 1, f.at(p));
                        met += 1;
                    }
                }
            }
        }
        for e in crate::landscape::street_edges_with(&w.roads, &w.road_z, &w.road_inner, &poly, false) {
            for t in [0.2, 0.5, 0.8] {
                let (p, z) = (e[0].0.lerp(e[1].0, t), e[0].1 + (e[1].1 - e[0].1) * t);
                // (Between two points of the grid it leaves it by a hand or two.)
                assert!((f.at(p) - z).abs() < 0.3, "block {}: {} at the street, which is at {z}", i + 1, f.at(p));
                by_street += 1;
            }
        }
    }
    assert!(hi - lo > 2.0, "a hillside: {lo} to {hi}");
    assert!(met > 20 && by_street > 6, "{met} points where plots meet, {by_street} along streets");
    assert_eq!(w.incremental_vs_full(), Vec::<String>::new());
    // One block burns down: its plot is a plot like any other.
    let gone = e.blocks[1].building.unwrap();
    w.demolish_with(gone, None, None);
    w.finish_demolition(gone);
    w.daily_housing();
    assert!(floor(&w, lots[1]).grade.is_none() && floor(&w, lots[0]).grade.is_some());
    assert_eq!(w.incremental_vs_full(), Vec::<String>::new());
    let mut w = hillside(0.4);
    let refused = w.force_housing(&HousingOrder { plan: Some(BlockPlan::Tower), ..order(3) });
    assert!(refused.is_err(), "four rows of terraces are no garden");
}

/// Nobody builds one in New York, in the old town or outside a district.
#[test]
fn no_estate_where_the_architecture_has_none() {
    for look in [Look::Empire, Look::Historic, Look::Capsule, Look::Eco] {
        assert_eq!(custom(Some(look)), None);
    }
    assert_eq!(custom(None), None);
    let w = blocks(3, 3, ResidentialSpec::Eco, 0..3);
    assert!(w.housing_site(&HousingOrder { bar: HousingBar::Any, ..order(1) }, None).is_none());
    // Only the painted part of a town that has them.
    let w = blocks(4, 3, ResidentialSpec::Kowloon, 0..2);
    for seed in 0..6 {
        let s = w.housing_site(&order(seed), None).expect("room in the district");
        assert!(s.plots.iter().all(|p| p.at.x < 1.0), "outside the district: {:?}", s.center());
    }
}

/// It goes up a few blocks at a time: the next phase when the one before
/// has topped out, the rest waiting behind their fences, the homes of a
/// waiting block nobody's yet.
#[test]
fn an_estate_goes_up_in_phases() {
    let mut w = blocks(3, 3, ResidentialSpec::Kowloon, 0..3);
    let id = w.force_housing(&HousingOrder { plan: Some(BlockPlan::Tower), ..order(5) }).unwrap();
    let phases = w.estate.housing[id].phases();
    assert!(phases >= 2, "{} blocks in {phases} phases", w.estate.housing[id].blocks.len());
    // (Money is no object here; the tests further down are about it.)
    w.estate.housing[id].sales.money = 1e9;
    for phase in 0..phases {
        let (mut going, mut waiting) = (0, 0);
        for k in &w.estate.housing[id].blocks {
            let b = &w.buildings[k.building.unwrap()];
            let held = b.construction.as_ref().is_some_and(|c| c.held);
            assert_eq!(held, k.phase > phase, "block of phase {} in phase {phase}", k.phase);
            if held { waiting += 1 } else if b.construction.is_some() { going += 1 }
        }
        assert!((1..=4).contains(&going), "{going} blocks at once");
        assert_eq!(waiting > 0, phase + 1 < phases);
        assert_eq!(w.estate.housing[id].phase, phase);
        // Half built: nothing new starts.
        let up: Vec<BuildingId> = w.estate.housing[id].blocks.iter().filter(|b| b.phase == phase).filter_map(|b| b.building).collect();
        for b in &up {
            w.buildings[*b].construction.as_mut().unwrap().progress = 0.5;
        }
        w.step_housing(id);
        assert_eq!(w.estate.housing[id].phase, phase, "the frames are not up yet");
        for b in &up {
            w.finish_construction(*b);
        }
        w.step_housing(id);
    }
    assert_eq!(w.estate.housing[id].state, HousingState::Finished);
    assert_eq!(w.estate.housing_log.finished, 1);
    assert!(w.estate.housing[id].blocks.iter().all(|b| w.buildings[b.building.unwrap()].homes == w.estate.housing[id].design.homes()));
}

/// Nothing rebuilds, buys, merges or raises one block by itself.
#[test]
fn a_block_is_not_for_the_market() {
    let mut w = blocks(3, 3, ResidentialSpec::Kowloon, 0..3);
    let id = w.force_housing(&HousingOrder { plan: Some(BlockPlan::Tower), ..order(5) }).unwrap();
    w.finish_housing(id, u8::MAX);
    let ids: Vec<BuildingId> = w.estate.housing[id].blocks.iter().filter_map(|b| b.building).collect();
    for b in &ids {
        for a in [MarketAction::Buy, MarketAction::BuyAirRights, MarketAction::Retier] {
            assert!(w.may(*b, a).is_err(), "{a:?} a block");
        }
    }
    let before: Vec<(u8, Tier, u64, u8)> = ids.iter().map(|b| (w.buildings[*b].floors, w.buildings[*b].tier, w.looks_seed(*b), w.buildings[*b].split)).collect();
    // The most expensive, busiest land there is, for a month.
    let n = w.estate.pressure.value.len();
    w.estate.pressure.sample(&vec![400.0; n], &vec![0.0; n]);
    w.land_value.fill(0.95);
    for day in 40..70 {
        w.clock = SimClock::starting_at(day, 1, 0);
        w.daily_estate();
    }
    let after: Vec<(u8, Tier, u64, u8)> = ids.iter().map(|b| (w.buildings[*b].floors, w.buildings[*b].tier, w.looks_seed(*b), w.buildings[*b].split)).collect();
    assert_eq!(before, after);
    assert!(ids.iter().all(|b| w.buildings[*b].demolition.is_none() && w.buildings[*b].construction.is_none()));
}

/// The town and each district keep the share estates may hold however long
/// developers have their way and however many homes are wanted, and no two
/// of one design stand close.
#[test]
fn estates_never_take_over_the_town() {
    let mut w = blocks(9, 7, ResidentialSpec::Kowloon, 0..5);
    let lots = w.lots.len();
    let mut most = 0.0f32;
    for day in 1..400u64 {
        w.clock = SimClock::starting_at(day, 1, 0);
        // As many homes wanted as ever, and nobody else builds.
        wanted(&mut w, 800);
        let open: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.building.is_none()).map(|(id, _)| id).collect();
        w.housing_first_pick(&open);
        w.daily_housing();
        crate::world::test_util::finish_all(&mut w);
        let (city, by) = w.housing_tally();
        most = most.max(city.share());
        assert!(city.share() <= CITY_SHARE + 0.005, "day {day}: {:.3} of the city", city.share());
        for (d, t) in &by {
            assert!(t.share() <= 0.25 + 0.01, "day {day}: {:.3} of district {d}", t.share());
        }
        let going = w.estate.housing.values().filter(|e| e.state != HousingState::Finished).count();
        assert!(going <= going_up(w.citizens.len()), "{going} at once");
    }
    let es: Vec<&HousingEstate> = w.estate.housing.values().collect();
    assert!(es.len() >= 2, "{} estates in 400 days on {lots} lots, {most:.3} of the city at most", es.len());
    for (i, a) in es.iter().enumerate() {
        for b in &es[..i] {
            assert!(a.design.plan != b.design.plan || crate::housing::layout::apart(&a.site, &b.site) >= SAME_DESIGN_M, "{} and {} stand too close", a.name, b.name);
            assert_ne!(a.name, b.name);
        }
    }
}

/// A small town has one estate on its hands at a time, and one that stands
/// still or stands empty is on its hands: however many homes are wanted, no
/// developer signs for another. Once people live in it one does.
#[test]
fn no_second_estate_beside_a_ruin() {
    let sixty_nights = |w: &mut World, from: u64| {
        for day in from..from + 60 {
            w.clock = SimClock::starting_at(day, 1, 0);
            wanted(w, 900);
            let open: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.building.is_none()).map(|(id, _)| id).collect();
            w.housing_first_pick(&open);
            w.buy_street_for_housing();
        }
        w.estate.housing.len()
    };
    for state in [HousingState::Stopped, HousingState::Finished] {
        let mut w = blocks(9, 7, ResidentialSpec::Kowloon, 0..5);
        let id = w.force_housing(&HousingOrder { plan: Some(BlockPlan::Tower), ..order(5) }).unwrap();
        if state == HousingState::Stopped { w.break_housing(id) } else { w.finish_housing(id, u8::MAX) }
        assert_eq!(w.estate.housing[id].state, state);
        assert_eq!(sixty_nights(&mut w, 40), 1, "a second estate beside one that is {state:?} and dark");
        w.finish_housing(id, u8::MAX);
        for b in w.estate.housing[id].blocks.clone() {
            super::super::density_tests::fill(&mut w, b.building.unwrap(), 1.0, 2);
        }
        assert!(sixty_nights(&mut w, 100) > 1, "homes are wanted and the first estate is full");
    }
}

/// New ground in a district that builds estates, of towers or of houses: a
/// developer signs for a part of it before ordinary builders have filled its
/// blocks, while the town wants homes; where homes stand open nobody does.
#[test]
fn a_developer_has_the_first_pick_of_open_ground() {
    use ResidentialSpec::*;
    for (spec, homes, some) in [(Kowloon, 900, true), (Lantern, 900, true), (SkylineLuxe, 900, true), (Suburban, 900, true), (Garden, 900, true), (Kowloon, 0, false), (Suburban, 0, false)] {
        let mut w = blocks(4, 3, spec, 0..4);
        w.config.max_builds_per_interval = 4;
        for k in 0..12 {
            w.clock.tick += 60;
            wanted(&mut w, homes);
            w.economy.demand[LandUse::Residential.index()] = 1.0;
            w.develop();
            if !w.estate.housing.is_empty() {
                assert!(k < 8);
                break;
            }
        }
        assert_eq!(!w.estate.housing.is_empty(), some, "{spec:?}, {homes} homes wanted");
        assert!(w.buildings.values().filter(|b| b.plot.housing.is_none()).count() < w.lots.len() / 2);
    }
}

/// A street where people live is cleared by the rules every buyer keeps:
/// notice first, and only while there are homes for them to go to.
#[test]
fn a_lived_in_street_gets_notice_first() {
    let mut w = blocks(3, 3, ResidentialSpec::Kowloon, 0..3);
    // An old house on every plot.
    let all: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable()).map(|(id, _)| id).collect();
    let old: Vec<BuildingId> = all.into_iter().filter_map(|l| crate::world::test_util::built(&mut w, l)).collect();
    let old_houses = |w: &mut World, floors: u8| {
        for b in &old {
            let b = &mut w.buildings[*b];
            (b.floors, b.tier, b.built_tick, b.plot) = (floors, Tier::Low, 0, Default::default());
            b.recompute_capacity();
        }
    };
    w.clock = SimClock::starting_at(60, 1, 0);
    let street = HousingOrder { bar: HousingBar::Old, plan: Some(BlockPlan::Tower), ..order(2) };
    // The homes of an estate would not pay for a street of tall houses.
    old_houses(&mut w, 14);
    assert!(w.housing_site(&street, None).is_none());
    old_houses(&mut w, 2);
    assert!(w.housing_site(&order(2), None).is_none(), "no empty plots");
    let site = w.housing_site(&street, None).expect("a street of old low houses");
    let old: Vec<BuildingId> = site.lots.iter().filter_map(|l| w.lots[*l].building).collect();
    assert!(old.len() >= MIN_BLOCKS);
    for b in &old {
        super::super::density_tests::fill(&mut w, *b, 1.0, 2);
    }
    let id = w.start_housing(site, 2);
    assert_eq!(w.estate.housing[id].state, HousingState::Clearing);
    for b in &old {
        let b = &w.buildings[*b];
        assert!(b.demolition.is_none() && b.notice_until.is_some(), "notice first: {}", b.name);
    }
    // Nobody else builds on the ground meanwhile.
    assert!(old.iter().all(|b| w.sold_for_housing(w.lots[w.buildings[*b].lot].center)));
    // Never cleared: the deal is off and the families stay.
    for day in 61..100 {
        w.clock = SimClock::starting_at(day, 1, 0);
        for b in &old {
            if let Some(b) = w.buildings.get_mut(*b) {
                b.notice_until = b.notice_until.map(|_| u64::MAX);
            }
        }
        w.daily_housing();
    }
    assert!(!w.estate.housing.contains_key(id));
    assert!(old.iter().all(|b| w.buildings.get(*b).is_some_and(|b| b.notice_until.is_none() && b.demolition.is_none())));
}

/// An estate that burns or is pulled down block by block is forgotten when
/// the last of its rubble is gone, not before: what comes down is still
/// drawn as what it was.
#[test]
fn an_estate_is_forgotten_with_its_last_block() {
    let mut w = blocks(3, 3, ResidentialSpec::Kowloon, 0..3);
    let id = w.force_housing(&HousingOrder { plan: Some(BlockPlan::Slab), ..order(7) }).unwrap();
    w.finish_housing(id, u8::MAX);
    let ids: Vec<BuildingId> = w.estate.housing[id].blocks.iter().filter_map(|b| b.building).collect();
    for b in &ids {
        assert!(w.begin_demolition(*b, None, None));
    }
    w.daily_housing();
    assert!(ids.iter().all(|b| w.housing_of(*b).is_some()), "coming down as what it was");
    for b in &ids {
        w.finish_demolition(*b);
    }
    w.daily_housing();
    assert!(w.estate.housing.is_empty());
}

/// A street or a footpath laid through the shared garden, between the rows
/// of an estate, takes a strip of the garden and no block; one laid over a
/// row takes the blocks it runs over, the rest stay. The player is asked
/// about just those.
#[test]
fn a_street_through_the_garden_takes_no_block() {
    let way = |a: Vec2, b: Vec2, kind: RoadKind| Gesture::Road { points: vec![a, b], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind, elevation: Vec::new(), car_only: None };
    // Across the whole block, in line with the garden's walk: along it, and
    // along the middle of the row the first block stands in.
    for (kind, over_a_row) in [(RoadKind::Street, false), (RoadKind::Path, false), (RoadKind::Street, true)] {
        let (mut w, id) = begun(5);
        w.finish_housing(id, u8::MAX);
        let e = w.estate.housing[id].clone();
        let dir = (e.walk[1] - e.walk[0]).normalize();
        let half = if dir.x.abs() > 0.5 { 67.0 } else { 47.0 };
        let middle = polygon_centroid(&e.site);
        let mid = |p: Vec2| p + dir * (middle - p).dot(dir);
        let through = if over_a_row { mid(e.blocks[0].at) } else { mid(e.walk[0]) };
        let (a, b) = (through - dir * half, through + dir * half);
        // Whose walls it runs over: how far each building reaches to its side.
        let reach = crate::roads::WaySpec::new(kind, 1, 1, None).widths().corridor;
        let mut over: Vec<BuildingId> = e
            .blocks
            .iter()
            .filter(|k| {
                let off = corners(k.at, k.facing, e.design.half).map(|c| (c - a).perp_dot(dir));
                off.iter().any(|d| *d > -reach) && off.iter().any(|d| *d < reach)
            })
            .filter_map(|k| k.building)
            .collect();
        over.sort();
        assert!(over.is_empty() != over_a_row && over.len() < e.blocks.len(), "{} of {} blocks under the way", over.len(), e.blocks.len());
        w.start_project();
        w.add_gesture(way(a, b, kind));
        let mut lost = w.active_project_check().lost;
        lost.sort();
        assert_eq!(lost, over, "{kind:?}: what the player is asked about");
        w.implement();
        assert!(w.implement_refused.is_none(), "{:?}", w.implement_refused);
        assert!(w.roads.alive_segments().any(|(sid, s)| s.kind == kind && { let (p, q) = w.roads.segment_points(sid); crate::geom::distance_to_polyline(through, &[p, q]) < 1.0 }), "the way is there");
        for (i, k) in e.blocks.iter().enumerate() {
            let bid = k.building.unwrap();
            if over.contains(&bid) {
                assert!(w.buildings.get(bid).is_none_or(|b| b.demolition.is_some()));
                continue;
            }
            let b = &w.buildings[bid];
            let lot = &w.lots[b.lot];
            assert!(b.demolition.is_none() && b.operating() && lot.building == Some(bid), "{kind:?}: block {}", i + 1);
            assert!(poly_inside(&lot.polygon, &corners(k.at, k.facing, e.design.half)), "{kind:?}: block {} stands on its plot", i + 1);
            assert!(!crate::zoning::corridor_over(&lot.polygon, &w.roads), "{kind:?}: the way has its strip of plot {}", i + 1);
            assert!(lot.usable() && lot.car_access() && lot.front_dir.dot(e.outlook(k)) > 0.7, "{kind:?}: block {} has its street as before", i + 1);
        }
    }
}

/// The gate goes up with the first phase, whatever still goes up beside it.
/// From then on nobody parks across it: the cars that stood there find a
/// place elsewhere, and no place there is free for another.
#[test]
fn nobody_parks_across_the_gate() {
    use crate::vehicle::{CarPlace, OwnedCar, ParkKind, ParkSpot};
    let (mut w, id) = begun(5);
    let e = &w.estate.housing[id];
    let (at, out) = (e.gate[0], e.blocks[0].facing);
    let across = |p: Vec2| (p - at).dot(out.perp()).abs() < layout::GATE + 2.0 && (p - at).dot(out) > 0.0 && (p - at).dot(out) < 6.0;
    let curb = at + out * 4.0;
    // The curb is full while the first towers go up.
    let mut cars = Vec::new();
    while let Some(k) = w.free_kerb_near(curb, 30.0) {
        let car = w.vehicles.cars.insert(OwnedCar { owner: CitizenId::default(), model: Default::default(), place: CarPlace::Driving(Default::default()), color: 0, since: 0, spare: false, usual: false, dealer: None });
        w.park_at(car, ParkSpot { kind: ParkKind::Kerb, segment: Some(k.segment), side: k.side, slot: k.slot, pos: k.pos, heading: k.heading, ..Default::default() });
        cars.push(car);
    }
    let stand = |w: &World| cars.iter().map(|c| w.vehicles.cars[*c].spot().expect("parked").pos).collect::<Vec<_>>();
    assert!(w.housing_gates().next().is_none() && stand(&w).into_iter().any(across), "a car stands where the gate will be");
    w.finish_housing(id, 0);
    for _ in 0..4 {
        day(&mut w, 900);
    }
    let e = &w.estate.housing[id];
    let keeper = &w.buildings[e.blocks[e.gatekeeper().unwrap()].building.unwrap()];
    assert!(e.phase > 0 && keeper.demolition.is_none(), "the next phase goes up");
    assert_eq!(w.housing_gates().map(|g| (g.at, g.out)).collect::<Vec<_>>(), [(at, out)]);
    let now = stand(&w);
    assert!(!now.iter().any(|p| across(*p)), "{now:?} by the gate at {at}");
    assert!(now.iter().enumerate().all(|(i, p)| now[..i].iter().all(|q| q.distance(*p) > 4.0)), "each has a place of its own");
    // With the curb empty again there is room to either side, none there.
    w.vehicles.cars.clear();
    w.vehicles.reindex_kerbs();
    let k = w.free_kerb_near(curb, 30.0).expect("places beside it");
    assert!(!across(k.pos) && k.pos.distance(curb) < 14.0, "{} for a gate at {at}", k.pos);
    assert!(w.free_squeeze_near(curb, 100.0).is_none_or(|k| !across(k.pos)));
    // [r47-small] Nor do the bikes of the bus stops beside it stand there.
    for off in [6.0, 11.0, -6.0, -11.0] {
        let line = w.add_bus_route();
        let _ = w.add_bus_stop(line, curb + out.perp() * off);
    }
    w.refresh_bike_racks();
    let racks: Vec<_> = w.vehicles.bikes.racks.values().filter(|r| r.kind == crate::bike_parking::RackKind::BusStop && r.pos.distance(curb) < 40.0).collect();
    assert!(!racks.is_empty() && racks.iter().all(|r| (0..r.capacity).all(|i| !across(r.slot(i)))), "bikes at {racks:?} for a gate at {at}");
}

// ── money ──────────────────────────────────────────────────────────────────

/// A town with an estate of towers begun, its homes wanted or not.
fn begun(seed: u64) -> (World, HousingId) {
    let mut w = blocks(3, 3, ResidentialSpec::Kowloon, 0..3);
    w.economy.treasury = 5e6;
    let id = w.force_housing(&HousingOrder { plan: Some(BlockPlan::Tower), ..order(seed) }).unwrap();
    assert!(w.estate.housing[id].phases() >= 2);
    (w, id)
}

/// So many homes wanted (none: plenty stand open).
fn wanted(w: &mut World, homes: u32) {
    w.economy.homes_total = 6_000;
    w.economy.homes_free = if homes == 0 { 5_000 } else { 0 };
    w.economy.homes_building = 0;
    w.economy.unhoused = homes;
}

/// A day of `w` with so many homes wanted: the crews get a load on every site
/// that pays for it, homes sell, the estates take their next steps.
fn day(w: &mut World, homes: u32) {
    day_in(w, |w| wanted(w, homes));
}

/// The same, in the town that `town` makes it.
fn day_in(w: &mut World, town: impl Fn(&mut World)) {
    let next = w.clock.day() + 1;
    w.clock = SimClock::starting_at(next, 1, 0);
    let sites: Vec<BuildingId> = w.estate.housing.values().flat_map(|e| e.blocks.iter().filter_map(|b| b.building)).filter(|b| w.buildings[*b].construction.as_ref().is_some_and(|c| !c.held)).collect();
    for bid in sites {
        if !w.housing_pays(bid) {
            continue;
        }
        let c = w.buildings[bid].construction.as_mut().unwrap();
        c.deliveries += 1;
        c.progress = c.deliveries as f32 / Construction::DELIVERIES as f32;
        if c.progress >= 1.0 {
            w.finish_construction(bid);
        }
    }
    town(w);
    w.daily_housing();
}

/// Homes are sold before they are built, and that money pays for the next
/// phase: in a town that wants homes an estate is finished, the bank has its
/// money back, a part of it with every home, and the developer a gain.
#[test]
fn homes_sold_off_the_plan_pay_for_the_next_phase() {
    let (mut w, id) = begun(5);
    let e = &w.estate.housing[id];
    let first = e.blocks.iter().filter(|b| b.phase == 0).count() as f64 * w.housing_block_cost(&e.design);
    // What it starts with pays for the first load of phase one and no more.
    let load = first / Construction::DELIVERIES as f64;
    let spent = if e.blocks.iter().filter(|b| b.phase == 0).all(|b| b.paid == 1) { load } else { 0.0 };
    assert_eq!(e.state, HousingState::Building);
    assert!((e.sales.money + spent - load).abs() < 2.0, "{} for a phase at {first}", e.sales.money);
    let (dev, lent, all) = (e.developer.unwrap(), e.sales.loan, e.homes());
    day(&mut w, 900);
    let e = &w.estate.housing[id];
    let part = e.sales.sold as f64 / all as f64;
    assert!(part > 0.0 && (e.sales.loan - lent * (1.0 - part)).abs() < 2.0, "{} of {lent} left with {} of {all} homes sold", e.sales.loan, e.sales.sold);
    let before = w.estate.owners[dev].money;
    let mut early = 0;
    for _ in 0..90 {
        day(&mut w, 900);
        let e = &w.estate.housing[id];
        early = early.max(e.sales.sold.saturating_sub(w.housing_lived_in(e).0));
        if e.state == HousingState::Finished {
            break;
        }
    }
    let e = &w.estate.housing[id];
    assert_eq!(e.state, HousingState::Finished, "sold {} of {}, {:?}", e.sales.sold, e.homes(), e.sales);
    assert!(early >= e.design.homes() as u32, "homes sold before they stood: {early}");
    assert_eq!(e.sales.stops, 0);
    for _ in 0..60 {
        day(&mut w, 900);
    }
    let e = &w.estate.housing[id];
    assert_eq!(e.sales.sold, e.homes());
    assert!(e.sales.loan < 1.0 && e.sales.money < 1.0, "{:?}", e.sales);
    assert!(w.estate.owners[dev].money > before, "the developer gained");
}

/// Three houses of the town with four families each, who have money.
fn families(w: &mut World) {
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.building.is_none() && l.usable()).map(|(l, _)| l).take(3).collect();
    for l in lots {
        let Some(b) = crate::world::test_util::built(w, l) else { continue };
        for _ in 0..4 {
            let h = move_in(w, b);
            w.households[h].money = 50_000.0;
        }
    }
}

/// Families of the town who bought off the plan wait for their keys. While
/// the site stands still it wears on them and they say so; when it goes on
/// and their block is finished, they move in.
#[test]
fn families_who_paid_wait_for_their_homes() {
    let (mut w, id) = begun(5);
    families(&mut w);
    day(&mut w, 900);
    let waiting = w.estate.housing[id].sales.buyers.clone();
    assert!(!waiting.is_empty(), "families of the town bought off the plan");
    assert!(waiting.iter().all(|h| w.households[*h].home.is_some_and(|b| w.housing_of(b).is_none())), "nothing stands yet");
    w.break_housing(id);
    let mood = |w: &World| waiting.iter().map(|h| w.citizens[w.households[*h].members[0]].mood).sum::<f32>() / waiting.len() as f32;
    let before = mood(&w);
    for _ in 0..6 {
        day(&mut w, 0);
    }
    assert_eq!(w.estate.housing[id].state, HousingState::Stopped);
    assert!(mood(&w) < before - 0.1, "six days of it wear on them: {before} to {}", mood(&w));
    let name = w.estate.housing[id].name.clone();
    assert!(waiting.iter().all(|h| w.citizens[w.households[*h].members[0]].memories.iter().any(|m| m.text.contains(&name))), "they talk about it");
    let mut days = 0;
    while w.estate.housing[id].state != HousingState::Finished && days < 120 {
        day(&mut w, 900);
        days += 1;
    }
    assert_eq!(w.estate.housing[id].state, HousingState::Finished);
    assert!(waiting.iter().all(|h| w.households[*h].home.is_some_and(|b| w.housing_of(b).is_some())), "they have their keys");
    assert!(w.estate.housing[id].sales.buyers.is_empty());
}

/// The management keeps all the blocks of an estate out of the rents of all of
/// them: whatever state they are in, they come to one and the same, the block
/// few live in yet with the rest, and none is a wreck. The rents pay for it
/// (`collect_rent`), nobody else. With nobody left in any of them they wear.
#[test]
fn an_estates_blocks_are_kept_alike() {
    use crate::bank::Account;
    let (mut w, id) = begun(5);
    w.finish_housing(id, u8::MAX);
    let blocks: Vec<BuildingId> = w.estate.housing[id].blocks.iter().filter_map(|b| b.building).collect();
    let family = w.households.insert(crate::citizens::Household { money: 100.0, ..Default::default() });
    for (k, b) in blocks.iter().enumerate() {
        let b = &mut w.buildings[*b];
        b.households = vec![family; if k == 0 { 1 } else { b.homes as usize }];
        b.condition = [0.05, 0.95, 0.4][k % 3];
        b.rent_adj = [0.0, -0.4, 0.2][k % 3];
    }
    let books = |w: &World| (w.economy.treasury, w.economy.bank.balance(Account::Housing(id)), w.economy.bank.balance(Account::Landlords));
    let had = books(&w);
    let sixty_days = |w: &mut World| {
        for _ in 0..60 {
            blocks.iter().for_each(|b| w.wear_and_repair(*b, false));
        }
        let c = blocks.iter().map(|b| w.buildings[*b].condition);
        (c.clone().fold(1.0f32, f32::min), c.fold(0.0f32, f32::max))
    };
    let (worst, best) = sixty_days(&mut w);
    assert!(worst > 0.3 && best - worst < 1e-3, "from {worst} to {best}");
    assert_eq!(books(&w), had, "no money but the rents'");
    // Every home let, at the lowest rent there is: shabby, and no wreck.
    for b in &blocks {
        let b = &mut w.buildings[*b];
        b.households = vec![family; b.homes as usize];
        (b.land_value, b.rent_adj) = (0.0, crate::world::liveability::RENT_ADJ_MIN);
    }
    let (worst, best) = sixty_days(&mut w);
    assert!(worst > 0.3 && best < 0.6, "from {worst} to {best}");
    for b in &blocks {
        w.buildings[*b].households.clear();
    }
    let (_, best) = sixty_days(&mut w);
    assert!(best < 0.1, "nobody pays for {best}");
}

/// What the news said so far about finished estates.
fn finished_news(w: &World) -> Vec<String> {
    w.skyline.news.iter().map(|n| n.headline.clone()).filter(|h| h.contains(" finishes ")).collect()
}

/// A road, a fire or the bulldozer takes every block of an estate before one
/// stands: no news of an estate finished, none in the count, and whoever
/// waits for a home there gets their money back, though not from the city.
#[test]
fn an_estate_without_its_blocks_is_not_finished() {
    // With nothing risen the sites are gone at once, else they leave rubble.
    for risen in [0.0, 0.5] {
        let (mut w, id) = begun(5);
        families(&mut w);
        day(&mut w, 900);
        let e = &w.estate.housing[id];
        let (waiting, back) = (e.sales.buyers.clone(), e.sales.price as f64 * crate::world::land_assembly::LAND_DEPOSIT);
        assert!(!waiting.is_empty() && back > 0.0);
        let sites: Vec<BuildingId> = e.blocks.iter().filter_map(|b| b.building).collect();
        for b in &sites {
            w.buildings[*b].construction.as_mut().unwrap().progress = risen;
        }
        let purses = |w: &World| waiting.iter().map(|h| w.households[*h].money as f64).sum::<f64>();
        let (had, treasury) = (purses(&w), w.economy.treasury);
        for b in sites {
            w.demolish_with(b, None, None);
        }
        wanted(&mut w, 900);
        w.daily_housing();
        assert!(finished_news(&w).is_empty(), "{:?}", finished_news(&w));
        assert_eq!(w.estate.housing_log.finished, 0, "nothing was finished");
        let got = purses(&w) - had;
        assert!((got - back * waiting.len() as f64).abs() < 1.0 * waiting.len() as f64, "{} families got {got}, {back} each is theirs", waiting.len());
        assert_eq!(w.economy.treasury, treasury, "the city pays for none of it");
        assert_eq!(w.estate.housing.contains_key(id), risen > 0.0, "kept while its rubble lies there, then forgotten");
        assert!(w.estate.housing.get(id).is_none_or(|e| e.state == HousingState::Finished && e.sales.buyers.is_empty()));
    }
}

/// Where a road takes the last phase of an estate, the news of its finish
/// counts the blocks that stand, and those who bought the homes that will
/// never be get their money back.
#[test]
fn the_news_counts_the_blocks_that_stand() {
    let (mut w, id) = begun(5);
    families(&mut w);
    day(&mut w, 900);
    let e = &mut w.estate.housing[id];
    let waiting = e.sales.buyers.clone();
    assert!(!waiting.is_empty());
    // Everything is sold, the last homes to the families who wait.
    e.sales.sold = e.homes();
    let (last, all, homes) = (e.phases() - 1, e.blocks.len(), e.design.homes() as usize);
    let lost: Vec<BuildingId> = e.blocks.iter().filter(|b| b.phase == last).filter_map(|b| b.building).collect();
    w.finish_housing(id, last - 1);
    assert_eq!(w.estate.housing_log.finished, 0, "a phase is still to come");
    let purses = |w: &World| waiting.iter().map(|h| w.households[*h].money as f64).collect::<Vec<_>>();
    let had = purses(&w);
    let left = all - lost.len();
    for b in lost {
        w.demolish_with(b, None, None);
    }
    wanted(&mut w, 900);
    w.daily_housing();
    assert_eq!(w.estate.housing_log.finished, 1);
    let news = finished_news(&w);
    assert!(news.len() == 1 && news[0].ends_with(&format!(": {left} blocks, {} homes", left * homes)), "{news:?}: {left} of {all} blocks of {homes} homes stand");
    assert!(purses(&w).iter().zip(had).all(|(now, had)| *now > had + 1.0), "their money is back");
    let e = &w.estate.housing[id];
    assert!(e.sales.buyers.is_empty() && e.sales.sold == e.homes_left());
}

/// Nothing decides on failure but the homes the town wants: where it wants
/// none any more the money runs out in the middle of a phase and the site
/// stands still, and once the town grows again the cranes turn.
#[test]
fn when_sales_dry_up_the_site_stops_and_goes_on_when_the_town_grows() {
    let (mut w, id) = begun(5);
    let mut days = 0;
    while w.estate.housing[id].state != HousingState::Stopped && days < 60 {
        day(&mut w, 0);
        days += 1;
    }
    let e = &w.estate.housing[id];
    assert_eq!(e.state, HousingState::Stopped, "after {days} days without a buyer: {:?}", e.sales);
    assert!(w.skyline.news.iter().any(|n| n.headline.starts_with("Work stops at")));
    let left: Vec<&Building> = e.blocks.iter().map(|b| &w.buildings[b.building.unwrap()]).filter(|b| b.construction.is_some()).collect();
    assert!(!left.is_empty() && left.iter().all(|b| b.construction.as_ref().unwrap().held && b.workers.is_empty()), "nobody works there");
    assert!(w.housing_finish_price(id).is_some() && w.housing_clear_price(id).is_some());
    // It counts toward the limits and toward the sites a town may have.
    assert!(w.housing_tally().0.held_plots > 0.0);
    let mut days = 0;
    while w.estate.housing[id].state != HousingState::Finished && days < 120 {
        day(&mut w, 900);
        days += 1;
    }
    let e = &w.estate.housing[id];
    assert_eq!((e.state, e.sales.stops), (HousingState::Finished, 1), "after {days} days");
    assert_eq!(w.estate.housing_log.resumed, 1);
}

/// No dice, and no rule for small towns: the same estate, signed for with as
/// many newcomers a day, is finished where few homes stand free, and comes
/// to a stop where thousands do.
#[test]
fn a_developer_fails_where_thousands_of_homes_stand_free() {
    let town = |free: u32| {
        move |w: &mut World| {
            wanted(w, 0);
            w.economy.homes_free = free;
            (w.economy.households, w.economy.population, w.economy.growth_per_day) = (3_000, 6_600, 0.04);
        }
    };
    let stops = |free: u32| {
        let (mut w, id) = begun(5);
        town(free)(&mut w);
        let e = &w.estate.housing[id];
        let first = e.blocks.iter().filter(|b| b.phase == 0).count() as u32 * e.design.homes() as u32;
        assert!(w.first_phase_wanted(first), "with {free} homes free nobody signs for {first}");
        for _ in 0..40 {
            day_in(&mut w, town(free));
        }
        w.estate.housing[id].sales.stops
    };
    assert_eq!(stops(400), 0);
    assert!(stops(4_000) > 0);
}

/// A site that stopped, with the developers of the town's towers rich or not.
fn stopped(seed: u64) -> (World, HousingId) {
    let (mut w, id) = begun(seed);
    while w.estate.housing[id].state != HousingState::Stopped {
        assert!(w.clock.day() < 200);
        day(&mut w, 0);
    }
    (w, id)
}

/// People with nowhere to go pitch their tents behind the fence of a site
/// that stands still, clear of the walls, and move on when the cranes turn.
#[test]
fn a_ruin_shelters_people_without_a_home() {
    let (mut w, id) = stopped(5);
    let lot = w.lots.iter().find(|(_, l)| l.building.is_none() && l.usable()).map(|(l, _)| l).unwrap();
    let home = crate::world::test_util::built(&mut w, lot).unwrap();
    let h = move_in(&mut w, home);
    for m in w.households[h].members.clone() {
        w.citizens[m].owns_car = false;
    }
    // Only the ruin lies on ground cheap enough to camp on.
    let n = w.land_value.n;
    for k in 0..n * n {
        let near = w.housing_at(w.land_value.cell_center(k % n, k / n)) == Some(id);
        w.land_value.values[k] = if near { 0.1 } else { 0.9 };
    }
    w.land_value.version += 1;
    assert!(w.force_homeless(h));
    let inside = |w: &World| w.society.homeless.camps.iter().any(|c| c.households.contains(&h) && !c.sidewalk && c.lot.and_then(|l| w.lots[l].building).is_some_and(|b| w.housing_of(b).is_some_and(|x| x.0 == id)));
    assert!(inside(&w), "{:?}", w.society.homeless.camps);
    for (c, walls) in w.society.homeless.camps.iter().filter_map(|c| Some((c, *w.deserted_sites().get(&w.lots[c.lot?].building?)?))) {
        assert!(!crate::geom::point_in_polygon(c.pos, &walls) && crate::geom::distance_to_outline(c.pos, &walls) > 2.0, "{} in the walls", c.pos);
    }
    w.move_camps_on(false);
    assert!(inside(&w), "nobody works there");
    w.resume_housing(id, "the cranes turn".into());
    w.move_camps_on(false);
    assert!(!inside(&w), "not between the builders");
}

/// Another developer takes it over for a part of what was sunk into it, once
/// the town wants homes; nobody does before.
#[test]
fn another_developer_buys_a_ruin_for_less() {
    let (mut w, id) = stopped(5);
    let old = w.estate.housing[id].firm.clone();
    w.skyline.developers = vec![crate::towers::TowerDeveloper { name: "Harborline".into(), owner: None, capital: 0.0, pull: 1.0, founder: None }];
    w.estate.housing[id].sales.money = 0.0;
    for _ in 0..TRIES {
        w.sell_stopped_housing(id);
    }
    assert_eq!(w.estate.housing[id].firm, old, "nobody with the money");
    w.skyline.developers[0].capital = 1e8;
    w.clock = SimClock::starting_at(w.clock.day() + 20, 1, 0);
    wanted(&mut w, 0);
    assert!(!w.sell_stopped_housing(id), "nobody wants the homes");
    wanted(&mut w, 900);
    assert!(w.sell_stopped_housing(id));
    let e = &w.estate.housing[id];
    assert_eq!((e.firm.as_str(), e.before.as_deref(), e.state), ("Harborline", Some(old.as_str()), HousingState::Building));
    assert!(w.skyline.developers[0].capital < 1e8);
    assert!(e.blocks.iter().filter_map(|b| w.buildings.get(b.building?)).filter(|b| b.construction.is_some()).all(|b| b.plot.owner == e.developer));
    assert_eq!(w.estate.housing_log.taken_over, 1);
}
const TRIES: usize = 3;

/// The player pays to finish it, at a tenth down like every buy-out, or
/// pulls down what nobody lives in; neither without the money.
#[test]
fn the_city_finishes_a_ruin_or_pulls_it_down() {
    let (mut w, id) = stopped(5);
    let price = w.housing_finish_price(id).unwrap();
    assert!(price > 0.0);
    w.economy.treasury = 0.0;
    assert!(w.finish_housing_by_city(id).is_err() && w.pull_down_housing(id).is_err());
    assert_eq!(w.estate.housing[id].state, HousingState::Stopped);
    w.economy.treasury = 5e6;
    let mut other = World::from_ron(&w.to_ron().unwrap()).unwrap();
    w.finish_housing_by_city(id).unwrap();
    assert!((w.economy.treasury as f64 - (5e6 - price)).abs() < 2.0);
    assert!((w.economy.ledger.today[Flow::Housing as usize] as f64 + price).abs() < 2.0, "on the city's books");
    let mut days = 0;
    while w.estate.housing[id].state != HousingState::Finished && days < 60 {
        day(&mut w, 0);
        days += 1;
    }
    let e = &w.estate.housing[id];
    assert_eq!((e.state, e.sales.stops), (HousingState::Finished, 1), "{:?}", e.sales);
    // Nobody wants its homes: it stands empty, and can come down as well.
    for _ in 0..15 {
        day(&mut w, 0);
    }
    assert!(w.housing_stands_empty(&w.estate.housing[id]));
    assert!(w.estate.housing_log.empty == 1 && w.skyline.news.iter().any(|n| n.headline.contains("stands empty")), "the town talks about it, once");
    // Homes sell at last: the city gets its money back first.
    let has = w.economy.treasury;
    for _ in 0..90 {
        day(&mut w, 900);
    }
    assert!(w.estate.housing[id].sales.city < 1.0 && w.economy.treasury > has, "{:?}", w.estate.housing[id].sales);
    // The other way out.
    let price = other.housing_clear_price(id).unwrap();
    let blocks: Vec<BuildingId> = other.estate.housing[id].blocks.iter().filter_map(|b| b.building).collect();
    other.pull_down_housing(id).unwrap();
    assert!((other.economy.treasury as f64 - (5e6 - price)).abs() < 2.0);
    let down: Vec<BuildingId> = other.buildings.iter().filter(|(_, b)| b.demolition.is_some()).map(|(id, _)| id).collect();
    // (Where nothing had risen yet there is nothing to pull down.)
    assert!(!down.is_empty() && blocks.iter().all(|b| down.contains(b) || !other.buildings.contains_key(*b)), "{down:?} of {blocks:?}");
    for b in down {
        other.finish_demolition(b);
    }
    other.daily_housing();
    assert!(other.estate.housing.is_empty(), "its plots are the market's again");
}
