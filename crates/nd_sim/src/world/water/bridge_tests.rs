//! [r42-bridges] The bridge the player picks, what the water refuses, what
//! road works cost, and the decks the traffic rides on.

use super::*;
use crate::bridges::BridgeKind;
use crate::landscape::{LandscapeParams, LandscapePreset};
use crate::world::test_util::river_spot;

fn valley() -> World {
    World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 3), ..WorldConfig::default() })
}

/// Two places on dry, low land either side of the river of `valley`.
fn banks(w: &World) -> (Vec2, Vec2) {
    let (p, _, n, _) = river_spot(w);
    (p + n * 160.0, p - n * 160.0)
}

/// An island world and two shores with `lo` to `hi` meters of sea between.
fn strait(lo: f32, hi: f32) -> (World, Vec2, Vec2) {
    for seed in 1..12 {
        let w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::Islands, seed), ..WorldConfig::default() });
        let land = &w.landscape;
        for k in 0..72 {
            let dir = Vec2::from_angle(k as f32 / 72.0 * std::f32::consts::TAU);
            let wet = |r: f32| land.is_water(dir * r);
            let mut from = None;
            for i in 20..160 {
                let r = i as f32 * 10.0;
                match (from, wet(r)) {
                    (None, true) => from = Some(r),
                    (Some(a), false) => {
                        let (p, q) = (dir * (a - 60.0), dir * (r + 60.0));
                        if (lo..hi).contains(&(r - a)) && !land.is_water(p) && !land.is_water(q) && w.roads.segments_in_box(p.min(q), p.max(q)).next().is_none() {
                            return (w, p, q);
                        }
                        from = None;
                    }
                    _ => {}
                }
            }
        }
    }
    panic!("no strait of {lo} to {hi} m");
}

fn draw(a: Vec2, b: Vec2, kind: RoadKind) -> DrawRequest {
    DrawRequest::new(vec![a, b], Vec::new(), kind, 1, 1, None)
}

fn build(w: &mut World, req: &DrawRequest) -> GestureId {
    let road = w.plan_road(req).unwrap_or_else(|no| panic!("planned: {}", no.why));
    let id = w.add_planned_road(road);
    w.try_implement().expect("built");
    id
}

/// A road, a railway and a path across the river are refused until a bridge
/// is picked, with what fits and what each costs; a kind that cannot carry
/// the span is refused too; the simple one is built as picked.
#[test]
fn a_way_over_water_wants_its_bridge_picked() {
    for kind in [RoadKind::Street, RoadKind::Rail, RoadKind::Path] {
        let mut w = valley();
        w.economy.treasury = 1e6;
        let (a, b) = banks(&w);
        let mut req = draw(a, b, kind);
        let no = w.plan_road(&req).expect_err("no bridge picked");
        assert!(no.wants_bridge && no.why.contains("pick its bridge first") && no.why.contains("Girder $"), "{kind:?}: {}", no.why);
        assert!(no.at.is_some_and(|p| w.landscape.is_water(p)), "the place is on the water");
        assert!(no.road.offers.iter().any(|o| o.kind == BridgeKind::Girder && o.unfit.is_none() && o.price > 0.0));
        // Put into the plan without one (an edit, a script), it is not built.
        w.add_gesture(no.road.gesture.clone());
        let why = w.try_implement().expect_err("the project is refused too");
        assert!(why.contains("pick its bridge first"), "{why}");
        w.discard_project();
        req.bridge = Some(BridgeKind::Suspension);
        let no = w.plan_road(&req).expect_err("too short for a suspension bridge");
        assert!(no.why.contains("does not fit"), "{}", no.why);
        req.bridge = Some(BridgeKind::Truss);
        let id = build(&mut w, &req);
        let b = w.bridges.spans.iter().find(|b| b.way == Some(id.0)).expect("a bridge");
        assert_eq!(b.kind, BridgeKind::Truss, "{kind:?} on the bridge picked");
        assert!(w.set_way_bridge(id, BridgeKind::Girder).is_err(), "a bridge that stands keeps its kind");
    }
}

/// Every price shown is what is charged; the works are refused, and
/// nothing changes, when the treasury is short; an edit that leaves a
/// bridge where it stands does not pay for it again.
#[test]
fn road_works_cost_what_they_say_and_are_refused_when_the_treasury_is_short() {
    let mut w = valley();
    let (a, b) = banks(&w);
    let mut req = draw(a, b, RoadKind::Street);
    req.bridge = Some(BridgeKind::Girder);
    let road = w.plan_road(&req).expect("fits");
    let shown = road.cost.total();
    assert!(road.cost.bridges > 0.0 && road.cost.surface > 0.0, "{:?}", road.cost);
    assert!(shown < 20_000.0, "a young town ($60,000) can pay for a small simple bridge: {shown:.0}");
    w.add_planned_road(road);
    w.economy.treasury = shown * 0.5;
    let roads = w.roads.version();
    let why = w.try_implement().expect_err("too expensive");
    assert!(why.contains("the treasury has"), "{why}");
    assert_eq!((w.roads.version(), w.economy.treasury), (roads, shown * 0.5), "nothing built, nothing paid");
    w.economy.treasury = 60_000.0;
    let cost = w.active_project_check().cost.total();
    assert!((cost - shown).abs() < shown * 0.05, "shown {shown:.0}, in the plan {cost:.0}");
    w.try_implement().expect("paid for");
    assert!((60_000.0 - w.economy.treasury - cost).abs() < 1.0, "charged {:.0} of {cost:.0}", 60_000.0 - w.economy.treasury);
    // Widening the approach only (the road's use set): the bridge is paid for.
    let id = *w.master.gestures.keys().last().unwrap();
    let mut g = w.gesture(id).unwrap();
    g.insert_point(1, a.lerp(b, 0.1));
    w.set_gesture(id, g, true);
    assert!(w.active_project_check().cost.total() < 1.0, "the same road again: {:?}", w.active_project_check().cost);
}

/// Scripts and the game's own works pay nothing and pick nothing.
#[test]
fn the_games_own_works_are_not_charged() {
    let mut w = valley();
    let (a, b) = banks(&w);
    w.add_road(&[a, b], 1, 1);
    assert_eq!(w.economy.treasury, 60_000.0);
    assert!(w.bridges.spans.iter().any(|b| b.kind == BridgeKind::Girder));
}

/// No way of any kind ends over the water: refused with the place; what a
/// save has already stays, and does not block other works.
#[test]
fn nothing_ends_over_the_water() {
    let (mut w, a, b) = strait(200.0, 700.0);
    let mid = a.lerp(b, 0.5);
    for kind in [RoadKind::Street, RoadKind::Rail, RoadKind::Path] {
        for level in [0.0, crate::roads::TUNNEL_DEPTH * 2.0] {
            // (A path at the tunnel level comes up at its free ends by itself.)
            if kind == RoadKind::Path && level < 0.0 {
                continue;
            }
            let mut req = draw(a, mid, kind);
            req.levels = vec![0.0, level];
            if level < 0.0 {
                req.points = vec![a, a.lerp(mid, 0.1), mid];
                req.levels = vec![level; 3];
            }
            req.bridge = Some(BridgeKind::Girder);
            let no = w.plan_road(&req).expect_err("ends over the water");
            assert!(no.why.contains("cannot end over the water"), "{kind:?} at {level}: {}", no.why);
            assert!(no.at.is_some_and(|p| p.distance(mid) < 20.0), "{:?}", no.at);
        }
    }
    // An old one stays, and other works go on; bulldozing a hole into a
    // bridge would leave new ends over the water.
    let old = w.add_road(&[a, mid], 1, 1);
    assert!(w.roads.alive_segments().any(|(_, s)| s.way == Some(old.0)));
    let side = (b - a).perp().normalize() * 30.0;
    let mut req = draw(a + side, b + side, RoadKind::Path);
    req.bridge = Some(BridgeKind::Girder);
    w.economy.treasury = 1e7;
    let id = build(&mut w, &req);
    let len = w.road_length(id).unwrap();
    w.remove_road_piece(id, len * 0.45, len * 0.55);
    let why = w.try_implement().expect_err("a hole in the bridge");
    assert!(why.contains("cannot end over the water"), "{why}");
}

/// A tunnel that comes up before it is ashore is refused with the place (it
/// was built as a bridge in open water); one that stays down is built, and
/// costs more than a girder bridge.
#[test]
fn a_tunnel_never_becomes_a_bridge() {
    let (mut w, a, b) = strait(300.0, 800.0);
    w.economy.treasury = 1e7;
    let len = a.distance(b);
    let at = |s: f32| a + (b - a) * (s / len);
    let tunnel = |points: Vec<Vec2>, levels: Vec<f32>| DrawRequest::new(points, levels, RoadKind::Street, 1, 1, None);
    let shallow = tunnel(vec![at(0.0), at(len * 0.4), b], vec![-20.0, -20.0, 0.0]);
    let no = w.plan_road(&shallow).expect_err("breaks out of the water");
    assert!(no.why.contains("break out of the water"), "{}", no.why);
    assert!(no.road.crossings.is_empty() && no.road.offers.is_empty() && no.road.cost.bridges == 0.0, "no bridge is offered for a tunnel");
    let near = no.at.expect("a place");
    assert!(w.landscape.water_distance(near).abs() < 20.0, "at the shore: {near:?}");
    let out = (b - a).normalize();
    let deep = tunnel(vec![a - out * 1.0, at(len * 0.3), at(len * 0.6), b], vec![-16.0, -20.0, -20.0, -16.0]);
    let road = w.plan_road(&deep).unwrap_or_else(|no| panic!("a deep tunnel: {}", no.why));
    assert!(road.crossings.is_empty() && road.cost.tunnels > 0.0, "{:?}", road.cost);
    let mut bridge = draw(a, b, RoadKind::Street);
    bridge.bridge = Some(BridgeKind::Girder);
    assert!(road.cost.total() > w.plan_road(&bridge).expect("a bridge").cost.total());
    w.add_planned_road(road);
    w.try_implement().expect("built");
    assert!(w.roads.alive_segments().all(|(_, s)| !(s.bridge && s.is_street() && !s.is_highway() && !s.viaduct)), "no piece of it is a bridge");
}

/// Every kind that fits a wide strait is built, its deck climbs to its
/// crest, and the ground's decks, the road heights and a car agree on it;
/// ships pass under the high ones and not under the girders.
#[test]
fn traffic_rides_every_kind_of_deck_exactly() {
    let (w0, a, b) = strait(420.0, 900.0);
    let out = (b - a).normalize();
    for kind in BridgeKind::ALL {
        let mut w = w0.clone();
        w.economy.treasury = 1e7;
        let mut req = draw(a, b, RoadKind::Street);
        req.bridge = Some(kind);
        let Ok(road) = w.plan_road(&req) else {
            assert_eq!(kind, BridgeKind::CableStayed, "only one tower is too few here");
            continue;
        };
        let id = w.add_planned_road(road);
        w.try_implement().expect("built");
        let span = w.bridges.spans.iter().find(|s| s.way == Some(id.0)).expect("a bridge").clone();
        assert_eq!(span.kind, kind);
        for k in 0..=40 {
            let s = span.len() * k as f32 / 40.0;
            let (p, _) = span.point(s);
            let deck = span.deck(s, &w.roads, &w.road_z, &w.road_inner);
            assert!((w.surface_height(p) - deck).abs() < 0.05, "{kind:?} at {s:.0}: stood on {} drawn {deck}", w.surface_height(p));
            assert!((deck - span.profile(s)).abs() < 0.1, "{kind:?} at {s:.0}: {deck} laid out {}", span.profile(s));
        }
        // No kink where the deck meets the bank, none steeper than a street.
        let mid = span.point(span.len() * 0.5).0;
        let under = [mid - out.perp() * 60.0, mid + out.perp() * 60.0];
        let ferry = crate::ports::ShipKind::Freighter.air_draft();
        if kind == BridgeKind::Girder {
            assert!(span.layout.crest == 0.0 && w.low_bridge_on(&under, ferry).is_some(), "a freighter does not pass under girders");
        } else {
            assert!(span.layout.crest > 4.0, "{kind:?} climbs {}", span.layout.crest);
            assert!(kind == BridgeKind::BoxGirder || w.low_bridge_on(&under, ferry).is_none(), "{kind:?}: a freighter passes: {:?}", w.low_bridge_on(&under, ferry));
        }
    }
}

/// The kinds picked are saved, and the bridges stand the same after a load.
/// A save without any (from before the choice) loads on girders for free.
#[test]
fn bridges_load_as_they_were() {
    let (mut w, a, b) = strait(420.0, 900.0);
    w.economy.treasury = 1e7;
    let mut req = draw(a, b, RoadKind::Street);
    req.bridge = Some(BridgeKind::Suspension);
    let id = build(&mut w, &req);
    let mut back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert_eq!(back.way_bridge(id), Some(BridgeKind::Suspension));
    assert_eq!(back.road_z, w.road_z);
    assert_eq!(back.road_inner, w.road_inner);
    assert_eq!(back.economy.treasury, w.economy.treasury);
    // As an old save has it.
    back.bridges.chosen.clear();
    let old = World::from_ron(&back.to_ron().unwrap()).unwrap();
    assert!(old.bridges.spans.iter().all(|b| b.kind == BridgeKind::Girder) && !old.bridges.spans.is_empty());
    assert_eq!(old.economy.treasury, w.economy.treasury, "nothing is charged for it");
}

/// Nothing joins a landmark bridge over the water (its cables carry that
/// deck alone); a plain one can be joined.
#[test]
fn a_landmark_bridge_is_joined_on_its_banks_only() {
    let (w0, a, b) = strait(420.0, 900.0);
    for (kind, ok) in [(BridgeKind::Suspension, false), (BridgeKind::Girder, true)] {
        let mut w = w0.clone();
        w.economy.treasury = 1e7;
        let mut req = draw(a, b, RoadKind::Street);
        req.bridge = Some(kind);
        build(&mut w, &req);
        let side = (b - a).perp().normalize() * 70.0;
        let mut join = draw(a + side, a.lerp(b, 0.5), RoadKind::Street);
        if w.landscape.is_water(join.points[0]) {
            join.points[0] = a - side;
        }
        join.bridge = Some(BridgeKind::Girder);
        let Ok(road) = w.plan_road(&join) else { panic!("planned: {}", w.plan_road(&join).unwrap_err().why) };
        w.add_planned_road(road);
        let got = w.try_implement();
        assert_eq!(got.is_ok(), ok, "{kind:?}: {got:?}");
        assert!(ok || got.unwrap_err().contains("nothing can join"));
    }
}

/// A ship steers around a tower that stands on its line, and away from the
/// low end of the deck by the bank, to where its mast has room.
#[test]
fn ships_go_around_the_towers_and_under_the_high_part() {
    use crate::ports::ShipKind;
    let (mut w, a, b) = strait(420.0, 900.0);
    w.economy.treasury = 1e7;
    let mut req = draw(a, b, RoadKind::Street);
    req.bridge = Some(BridgeKind::Suspension);
    let id = build(&mut w, &req);
    let span = w.bridges.spans.iter().find(|s| s.way == Some(id.0)).unwrap().clone();
    let fairways = w.fairways();
    let across = |s: f32| {
        let (p, along) = span.point(s);
        [p - along.perp() * 160.0, p + along.perp() * 160.0]
    };
    let walk = |way: &[Vec2]| -> Vec<Vec2> {
        let len = crate::geom::path_length(way);
        (0..=400).map(|k| crate::geom::point_along(way, len * k as f32 / 400.0).0).collect()
    };
    // Through a tower.
    let ship = ShipKind::Freighter;
    let tower = span.layout.towers[0];
    assert!(fairways.at_pier(span.point(tower).0, 0.0), "the tower stands in the fairway");
    let kept = fairways.keep(&across(tower), ship.hull());
    assert!(walk(&kept).iter().all(|p| !fairways.at_pier(*p, ship.hull().beam * 0.5)), "the freighter keeps off the tower: {kept:?}");
    assert!(w.low_bridge_on(&kept, ship.air_draft()).is_none(), "and passes under the deck: {:?}", w.low_bridge_on(&kept, ship.air_draft()));
    // Close by the bank, where the deck comes down to it.
    let ferry = ShipKind::Ferry;
    let low = (1..40).map(|k| span.len() * k as f32 / 40.0).find(|s| w.landscape.is_water(span.point(*s).0) && w.low_bridge_on(&across(*s), ferry.air_draft()).is_some());
    let low = low.expect("the deck is low by the bank");
    let kept = fairways.keep(&across(low), ferry.hull());
    assert!(w.low_bridge_on(&kept, ferry.air_draft()).is_none(), "the ferry goes where its mast has room: {kept:?}");
}
