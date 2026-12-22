//! [r42-bridges] The bridge the player picks, what the water refuses, what
//! road works cost, and the decks the traffic rides on.

use super::*;
use crate::bridges::{BridgeKind, Crossing};
use crate::roads::WaySpec;
use crate::landscape::{LandscapeParams, LandscapePreset};
use crate::world::test_util::{river_spot, strait};

fn valley() -> World {
    World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 3), ..WorldConfig::default() })
}

/// Two places on dry, low land either side of the river of `valley`.
fn banks(w: &World) -> (Vec2, Vec2) {
    let (p, _, n, _) = river_spot(w);
    (p + n * 160.0, p - n * 160.0)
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

/// The city pays for what is on its land: a way that runs on past it, and
/// its bridge there, are elsewhere's to pay for.
#[test]
fn the_city_pays_for_its_own_land_only() {
    let (w, a, b) = strait(200.0, 700.0);
    let spec = WaySpec::new(RoadKind::Street, 1, 1, None);
    // The same line, whole and cut where the city's land ends.
    let edge = w.landscape.land_half();
    let out = Vec2::new(edge + 900.0, a.y);
    let inside = Vec2::new(edge - 1.0, a.y);
    let cost = |to: Vec2| w.road_works_cost(&(vec![a, to], vec![0.0; 2], spec), &[], &[]).total();
    assert!(cost(inside) > 0.0 && (cost(out) - cost(inside)).abs() < cost(inside) * 0.02, "to the edge {:.0}, 900 m past it {:.0}", cost(inside), cost(out));
    // A bridge half of which lies past the edge, at half its price.
    let mut req = draw(a, b, RoadKind::Street);
    req.bridge = Some(BridgeKind::Girder);
    let whole = w.plan_road(&req).expect("fits").crossings[0];
    let layout = whole.layout(BridgeKind::Girder).unwrap();
    let half = Crossing { owned: 0.5, ..whole };
    assert!(whole.owned == 1.0 && (half.price(BridgeKind::Girder, &layout) * 2.0 - whole.price(BridgeKind::Girder, &layout)).abs() < 1.0);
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

/// The road `g` begun farther back on land, at `from` and then `a`.
fn shallow_gesture(g: &Gesture, a: Vec2, from: Vec2) -> Gesture {
    let mut g = g.clone();
    let Gesture::Road { points, elevation, .. } = &mut g else { panic!("no road") };
    points[0] = a;
    points.insert(0, from);
    elevation.insert(0, elevation[0]);
    g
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
    // One an old save has stays, and the road can still be edited on land;
    // it is not taken any nearer the water.
    let mut old = w.clone();
    let id = old.add_gesture(shallow_gesture(&no.road.gesture, a, at(-30.0)));
    old.implement();
    let g = old.gesture(id).unwrap();
    let edit = |old: &World, f: &dyn Fn(&mut Vec<Vec2>)| {
        let (mut old, mut g) = (old.clone(), g.clone());
        let Gesture::Road { points, .. } = &mut g else { unreachable!() };
        f(points);
        old.set_gesture(id, g, true);
        old.active_project_check().water_refusal
    };
    assert!(edit(&old, &|p| p[0] += (b - a).perp().normalize() * 3.0).is_none(), "an old tunnel moved on land: {:?}", edit(&old, &|p| p[0] += (b - a).perp().normalize() * 3.0));
    assert!(edit(&old, &|p| p[2] += (b - a).perp().normalize() * 40.0).is_some_and(|w| w.0.contains("break out of the water")), "moved over the water");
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
        let freighter = crate::ports::ShipKind::Freighter.hull();
        if kind == BridgeKind::Girder {
            assert!(span.layout.crest == 0.0 && w.low_bridge_on(&under, freighter).is_some(), "a freighter does not pass under girders");
        } else {
            assert!(span.layout.crest > 4.0, "{kind:?} climbs {}", span.layout.crest);
            assert!(kind == BridgeKind::BoxGirder || w.low_bridge_on(&under, freighter).is_none(), "{kind:?}: a freighter passes: {:?}", w.low_bridge_on(&under, freighter));
        }
    }
}

/// `w` loaded from a save from before the choice: its bridges are not in it.
fn as_an_old_save(mut w: World) -> World {
    (w.bridges.chosen, w.bridges.standing) = Default::default();
    World::from_ron(&w.to_ron().unwrap()).unwrap()
}

/// The kinds of the bridges ways number `ids` stand on.
fn kinds(w: &World, ids: &[GestureId]) -> Vec<BridgeKind> {
    w.bridges.spans.iter().filter(|b| ids.iter().any(|id| b.way == Some(id.0))).map(|b| b.kind).collect()
}

/// A road of an old save, its bridge never picked, takes every edit that
/// leaves the bridge where it stands, for nothing on the bridge and without
/// a word about it: a piece taken out on land before the bridge (what is
/// left past the gap goes by a new number: it was refused, with nothing to
/// pick from), after it, more lanes, another use, a point put in and moved
/// on land, taken out and drawn again. So does one whose bridge was picked,
/// which keeps its kind.
#[test]
fn a_road_with_a_bridge_is_edited_without_picking_it_again() {
    let mut picked = strait(420.0, 900.0);
    picked.0.economy.treasury = 1e7;
    let id = build(&mut picked.0, &{ let mut req = draw(picked.1, picked.2, RoadKind::Street); req.bridge = Some(BridgeKind::Suspension); req });
    let mut old = valley();
    let (a, b) = banks(&old);
    let old_id = old.add_road(&[a, b], 1, 1);
    let mut old = as_an_old_save(old);
    old.economy.treasury = 1e7;
    assert!(old.way_bridge(old_id).is_none());
    for (w0, id, a, b, kind) in [(old, old_id, a, b, BridgeKind::Girder), (picked.0, id, picked.1, picked.2, BridgeKind::Suspension)] {
        let len = a.distance(b);
        let at = |s: f32| a.lerp(b, s / len);
        let g = w0.gesture(id).unwrap();
        let edited = |f: &dyn Fn(&mut Vec<Vec2>, &mut u8, &mut Option<bool>)| {
            let mut g = g.clone();
            let Gesture::Road { points, lanes_fwd, car_only, .. } = &mut g else { unreachable!() };
            f(points, lanes_fwd, car_only);
            g
        };
        let side = (b - a).perp().normalize() * 6.0;
        type Edit<'a> = Box<dyn Fn(&mut World) + 'a>;
        let edits: Vec<(&str, f32, Edit)> = vec![
            ("a piece out before the bridge", 0.0, Box::new(|w: &mut World| assert_eq!(w.remove_road_piece(id, 12.0, 32.0), 2))),
            ("a piece out after the bridge", 0.0, Box::new(|w: &mut World| assert_eq!(w.remove_road_piece(id, len - 32.0, len - 12.0), 2))),
            ("a point more on land, moved", 100.0, Box::new(|w: &mut World| w.set_gesture(id, edited(&|p, _, _| { p.insert(1, at(16.0) + side); p.insert(2, at(34.0)); }), true))),
            ("another use", 0.0, Box::new(|w: &mut World| w.set_gesture(id, edited(&|_, _, car_only| *car_only = Some(false)), true))),
            ("taken out and drawn again", 0.0, Box::new(|w: &mut World| { w.remove_gesture(id); w.add_gesture(g.clone()); })),
            ("a lane more", f32::INFINITY, Box::new(|w: &mut World| w.set_gesture(id, edited(&|_, f, _| *f += 1), true))),
        ];
        for (what, most, edit) in &edits {
            let mut w = w0.clone();
            edit(&mut w);
            let check = w.active_project_check();
            assert!(check.refusal.is_none(), "{kind:?}, {what}: {:?}", check.refusal);
            assert!(check.crossings.is_empty() && check.notes.is_empty(), "{kind:?}, {what}: {:?} {:?}", check.crossings, check.notes);
            assert!(check.cost.total() <= *most && (most.is_infinite() || check.cost.bridges == 0.0), "{kind:?}, {what} costs {:?}", check.cost);
            // Undone, nothing is left of it.
            let mut undone = w.clone();
            undone.undo();
            assert!(undone.active_project_check().refusal.is_none() && kinds(&undone, &[id]) == [kind]);
            w.try_implement().unwrap_or_else(|why| panic!("{kind:?}, {what}: {why}"));
            assert!((w0.economy.treasury - w.economy.treasury - check.cost.total()).abs() < 2.0, "{kind:?}, {what}");
            // The same bridge stands, whichever way it carries now.
            let all: Vec<GestureId> = w.master.gestures.keys().copied().collect();
            assert_eq!(kinds(&w, &all), kinds(&w0, &all), "{kind:?}, {what}");
            let stood = w0.bridges.spans.iter().find(|b| b.way == Some(id.0)).unwrap();
            assert_eq!(w.bridge_standing(stood).map(|b| b.kind), Some(kind), "{kind:?}, {what}");
            // And in a save.
            let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
            assert_eq!(kinds(&back, &all), kinds(&w, &all), "{kind:?}, {what}");
        }
    }
}

/// A road with a bridge that is dragged on over more water is asked for the
/// new bridge, and for that one only: what stands keeps its kind, and only
/// the new one is paid for. A pick goes with the project it was made for.
#[test]
fn new_water_on_an_old_road_wants_a_bridge_of_its_own() {
    let mut w = valley();
    let river = w.landscape.rivers[0].clone();
    let (mid, down, ..) = river_spot(&w);
    // Two places either side of the river, `k` meters down it.
    let banks = |k: f32| {
        let (i, q, _) = river.nearest(mid + down * k);
        let across = river.flow(i).perp() * 160.0;
        [q + across, q - across]
    };
    let [a, b] = banks(0.0);
    let id = w.add_road(&[a, b], 1, 1);
    let mut w = as_an_old_save(w);
    w.economy.treasury = 1e7;
    // On along the bank and back over the river.
    let drag = |w: &mut World, more: &[Vec2]| {
        let mut g = w.gesture(id).unwrap();
        let Gesture::Road { points, .. } = &mut g else { unreachable!() };
        points.extend(more);
        w.set_gesture(id, g, true);
    };
    let [c, d] = banks(220.0);
    drag(&mut w, &[d, c]);
    let check = w.active_project_check();
    let new = check.crossings_of(id).to_vec();
    assert_eq!(new.len(), 1, "one bridge to pick: {new:?}");
    assert!(new[0].middle.distance(a.lerp(b, 0.5)) > 100.0, "not the one that stands");
    assert!(check.water_refusal.as_ref().is_some_and(|(why, at)| why.contains("pick its bridge first") && *at == new[0].middle), "{:?}", check.water_refusal);
    let price = |k: BridgeKind| crate::bridges::offers_over(&new).into_iter().find(|o| o.kind == k).unwrap().price;
    // Thrown away, the pick goes too.
    let mut gone = w.clone();
    gone.set_way_bridge(id, BridgeKind::Truss).unwrap();
    gone.discard_project();
    assert!(gone.way_bridge(id).is_none() && kinds(&gone, &[id]) == [BridgeKind::Girder]);
    // Picked: built and paid for as offered, beside the girders.
    w.set_way_bridge(id, BridgeKind::Truss).unwrap();
    let check = w.active_project_check();
    assert!(check.refusal.is_none(), "{:?}", check.refusal);
    assert!((check.cost.bridges - price(BridgeKind::Truss)).abs() < 1.0, "{} of {}", check.cost.bridges, price(BridgeKind::Truss));
    w.try_implement().expect("built");
    let mut w = World::from_ron(&w.to_ron().unwrap()).unwrap();
    let mut both = kinds(&w, &[id]);
    both.sort();
    assert_eq!(both, [BridgeKind::Girder, BridgeKind::Truss]);
    // The next water is asked for again.
    assert!(w.way_bridge(id).is_none());
    drag(&mut w, &banks(440.0));
    assert_eq!(w.active_project_check().crossings_of(id).len(), 1);
    assert!(w.active_project_check().water_refusal.is_some());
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
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert!(back.bridges.spans.iter().any(|b| b.way == Some(id.0) && b.kind == BridgeKind::Suspension));
    assert_eq!(back.road_z, w.road_z);
    assert_eq!(back.road_inner, w.road_inner);
    assert_eq!(back.economy.treasury, w.economy.treasury);
    let old = as_an_old_save(back);
    assert!(old.bridges.spans.iter().all(|b| b.kind == BridgeKind::Girder) && !old.bridges.spans.is_empty());
    assert_eq!(old.economy.treasury, w.economy.treasury, "nothing is charged for it");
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
    assert!(w.low_bridge_on(&kept, ship.hull()).is_none(), "and passes under the deck: {:?}", w.low_bridge_on(&kept, ship.hull()));
    // Close by the bank, where the deck comes down to it.
    let ferry = ShipKind::Ferry;
    let low = (1..40).map(|k| span.len() * k as f32 / 40.0).find(|s| w.landscape.is_water(span.point(*s).0) && w.low_bridge_on(&across(*s), ferry.hull()).is_some());
    let low = low.expect("the deck is low by the bank");
    let kept = fairways.keep(&across(low), ferry.hull());
    assert!(w.low_bridge_on(&kept, ferry.hull()).is_none(), "the ferry goes where its mast has room: {kept:?}");
}

/// How steep the road is at its worst within `reach` of `at` along each of
/// its pieces there, and how far apart the heights are of the pieces that
/// meet at one node.
fn slope_through(w: &World, at: Vec2, reach: f32) -> (f32, f32) {
    let (mut steep, mut step) = (0.0f32, 0.0f32);
    for (id, s) in w.roads.alive_segments() {
        let (a, b) = w.roads.segment_points(id);
        if crate::geom::project_on_segment(at, a, b).1.distance(at) > reach {
            continue;
        }
        let len = a.distance(b);
        let n = (len / 2.0).ceil().max(1.0) as usize;
        let z = |k: usize| w.road_height(id, k as f32 / n as f32);
        for k in 0..n {
            if a.lerp(b, (k as f32 + 0.5) / n as f32).distance(at) < reach {
                steep = steep.max((z(k + 1) - z(k)).abs() * n as f32 / len);
            }
        }
        for (node, t) in [(s.a, 0.0), (s.b, 1.0)] {
            step = step.max((w.road_height(id, t) - w.road_z[node.0 as usize]).abs());
        }
    }
    (steep, step)
}

/// Where a road joins a bridge out over the water their decks meet: a box
/// girder into a box girder, a curved girder road into one, and one laid
/// at grade across a girder bridge, which stays where it stood. (The box
/// girder used to climb to 17 m and leave the other road at 7 m: a wall.)
#[test]
fn decks_that_meet_over_the_water_meet_at_one_height() {
    let (w0, a, b) = strait(420.0, 900.0);
    let mid = a.lerp(b, 0.5);
    let side = (b - a).perp().normalize();
    let shore = if w0.landscape.is_water(a + side * 70.0) { a - side * 70.0 } else { a + side * 70.0 };
    let bend = a.lerp(b, 0.3) + (shore - a) * 1.4;
    // (The tool lays a road into the city as built, so a road onto a bridge
    // that is only planned goes into the plan as an edit does.)
    let put = |w: &mut World, points: Vec<Vec2>, curved: bool, kind: BridgeKind| {
        let mut req = draw(a, b, RoadKind::Street);
        (req.points, req.curved, req.bridge) = (points, curved, Some(kind));
        let road = w.plan_road(&req).unwrap_or_else(|no| no.road);
        w.add_planned_road(road)
    };
    for (what, points, curved, kind) in [("a box girder", vec![shore, mid], false, BridgeKind::BoxGirder), ("a curved girder road", vec![shore, bend, mid], true, BridgeKind::Girder)] {
        let mut w = w0.clone();
        w.economy.treasury = 1e7;
        let main = put(&mut w, vec![a, b], false, BridgeKind::BoxGirder);
        put(&mut w, points, curved, kind);
        let notes = w.active_project_check().notes;
        assert!(notes.iter().any(|n| n.contains("box girder bridge") && n.contains("laid level")), "the plan says so: {notes:?}");
        w.try_implement().expect("both in one plan");
        let span = w.bridges.spans.iter().find(|b| b.way == Some(main.0)).unwrap();
        assert!(span.kind == BridgeKind::BoxGirder && span.crossing.joined.is_some_and(|p| p.distance(mid) < 1.0), "{what} joins it");
        // Level all around the junction: where two decks part at a sharp
        // angle one that climbed would stand through the other's asphalt.
        let (steep, step) = slope_through(&w, mid, 60.0);
        assert!(steep < 0.005 && step < 0.05, "{what} joins at {:.1}% with a step of {step:.1} m", steep * 100.0);
        // The side road taken out again, nothing holds the deck down: said.
        let id = *w.master.gestures.keys().last().unwrap();
        w.remove_gesture(id);
        w.try_implement().expect("taken out");
        assert!(w.plan_warnings.iter().any(|n| n.contains("box girder bridge") && n.contains("rises from 7 to 1")), "{:?}", w.plan_warnings);
    }
    // Laid at grade across a girder bridge that stands: neither moves.
    let mut w = w0.clone();
    w.economy.treasury = 1e7;
    build(&mut w, &{ let mut req = draw(a, b, RoadKind::Street); req.bridge = Some(BridgeKind::Girder); req });
    let mut alone = w.clone();
    let stood = w.surface_height(a.lerp(b, 0.45));
    let turned = Vec2::from_angle(0.12);
    let mut across = draw(mid + turned.rotate(a - mid), mid + turned.rotate(b - mid), RoadKind::Street);
    across.bridge = Some(BridgeKind::BoxGirder);
    build(&mut w, &across);
    let now = w.surface_height(a.lerp(b, 0.45));
    assert!((now - stood).abs() < 0.3, "the old bridge moved from {stood:.1} to {now:.1} m");
    let (steep, step) = slope_through(&w, mid, 60.0);
    assert!(steep < 0.005 && step < 0.05, "across it at {:.1}% with a step of {step:.1} m", steep * 100.0);
    // A landmark that ends on that bridge is level too.
    let id = put(&mut alone, vec![shore, mid], false, BridgeKind::Truss);
    alone.try_implement().expect("a truss onto the girders");
    let truss = alone.bridges.spans.iter().find(|b| b.way == Some(id.0)).unwrap();
    assert!(truss.kind == BridgeKind::Truss && truss.crossing.on_deck && truss.layout.crest == 0.0, "{:?}", truss.crossing);
}

/// A bridge that stands keeps the height it was built to: a road that would
/// bring its deck down, by joining it over the water or by passing too low
/// over it, is refused by the tool and by the project, with the place (a
/// landmark's frame carries its own deck alone); one that passes well over
/// a deck with nothing on it is built and changes nothing. A plain girder
/// bridge, level at 7 m, can be joined.
#[test]
fn a_standing_bridge_keeps_its_height() {
    let (w0, a, b) = strait(420.0, 900.0);
    let mid = a.lerp(b, 0.5);
    let side = (b - a).perp().normalize();
    let shore = if w0.landscape.is_water(a + side * 70.0) { a - side * 70.0 } else { a + side * 70.0 };
    let refused = |w: &World, req: &DrawRequest, why: &str| {
        let no = w.plan_road(req).expect_err(why);
        assert!(no.why.contains(why) && no.at.is_some_and(|p| p.distance(mid) < 1.0), "{:?}: {}", no.at, no.why);
        let mut w = w.clone();
        let (roads, z) = (w.roads.version(), w.road_z.clone());
        w.add_planned_road(no.road);
        let built = w.try_implement().expect_err("the project too");
        assert!(built.contains(why), "{built}");
        assert!(w.roads.version() == roads && w.road_z == z, "nothing built");
    };
    for kind in [BridgeKind::Girder, BridgeKind::BoxGirder, BridgeKind::DeckArch, BridgeKind::Suspension] {
        let mut w = w0.clone();
        w.economy.treasury = 1e7;
        let mut req = draw(a, b, RoadKind::Street);
        req.bridge = Some(kind);
        let id = build(&mut w, &req);
        if kind == BridgeKind::Girder {
            let mut join = draw(shore, mid, RoadKind::Street);
            join.bridge = Some(BridgeKind::Girder);
            build(&mut w, &join);
            continue;
        }
        let span = |w: &World| w.bridges.spans.iter().find(|s| s.way == Some(id.0)).unwrap().clone();
        let stood = span(&w);
        assert!(stood.layout.crest > 4.0, "{kind:?} climbs {}", stood.layout.crest);
        let mut join = draw(shore, mid, RoadKind::Street);
        join.bridge = Some(BridgeKind::Girder);
        refused(&w, &join, "nothing can join");
        // Over it on a deck: too low, then high.
        let turned = Vec2::from_angle(0.5);
        let (p, q) = (mid + turned.rotate(a - mid) * 0.2, mid + turned.rotate(b - mid) * 0.2);
        let over = |level: f32| {
            let mut req = draw(p, q, RoadKind::Path);
            req.levels = vec![level; 2];
            w.plan_road(&req)
        };
        // (Its ends hang over the water: only what it does to the bridge
        // below is looked at.)
        let spoils = |level: f32| {
            let road = over(level).unwrap_or_else(|no| no.road);
            let laid = w.lay_preview(None, &road.built, &road.built_levels, WaySpec::new(RoadKind::Path, 0, 0, None));
            w.spoils_standing(&laid, GestureId(u64::MAX)).map(|s| s.0)
        };
        assert!(spoils(8.0).is_some_and(|why| why.contains("nothing can pass so low over")), "{kind:?}: 8 m up");
        assert_eq!(spoils(26.0).is_none(), kind != BridgeKind::Suspension, "{kind:?}: 26 m up: {:?}", spoils(26.0));
        if kind != BridgeKind::Suspension {
            // Built by script: the climb is kept under a deck that clears it.
            let deck = over(26.0).unwrap_or_else(|no| no.road);
            w.add_gesture(deck.gesture);
            w.implement_unchecked();
            let now = span(&w);
            assert!(now.crossing.headroom.is_some() && (now.layout.crest - stood.layout.crest).abs() < 0.01, "{kind:?}: {:?}", now.layout);
        }
    }
}

/// Ferries out and back keep to their own side of the water, and still go
/// under the bridge only where it clears their masts, wherever along it
/// their route runs: also a mast that only the middle clears, hundreds of
/// meters along the bridge. (Moved over 22 m point by point, a leg between
/// two points cut under the low end of the deck.)
#[test]
fn ships_on_their_own_side_still_clear_the_deck() {
    use crate::ports::ShipKind;
    let mut seen = 0;
    // (Under a deck arch the ribs come down either side of the hull.)
    for kind in [BridgeKind::Suspension, BridgeKind::DeckArch] {
        let (mut w, a, b) = strait(420.0, 900.0);
        w.economy.treasury = 1e7;
        let mut req = draw(a, b, RoadKind::Street);
        req.bridge = Some(kind);
        let id = build(&mut w, &req);
        let span = w.bridges.spans.iter().find(|s| s.way == Some(id.0)).unwrap().clone();
        let along = (b - a).normalize();
        let mut hulls = vec![ShipKind::Ferry.hull()];
        if kind == BridgeKind::Suspension {
            let freighter = ShipKind::Freighter.hull();
            hulls.extend([freighter, HullNeeds { air: span.room(freighter.lane()) - 0.3, ..freighter }]);
        }
        assert!(hulls.iter().all(|h| span.room(h.lane()) >= h.air), "the tool says they pass");
        for hull in hulls {
            for k in 2..39 {
                for turn in [-0.6f32, 0.0, 0.6] {
                    let p = span.point(span.len() * k as f32 / 40.0).0;
                    let out = Vec2::from_angle(turn).rotate(along.perp());
                    let straight = [p - out * 230.0, p + out * 190.0];
                    if !(0..=40).all(|i| w.landscape.is_water(straight[0].lerp(straight[1], i as f32 / 40.0))) {
                        continue;
                    }
                    seen += 1;
                    let route = w.fairways().keep(&straight, hull);
                    let back: Vec<Vec2> = route.iter().rev().copied().collect();
                    for way in [&route, &back] {
                        let way = w.keep_to_starboard(way, 22.0, hull);
                        assert!(w.low_bridge_on(&way, hull).is_none(), "{kind:?}, {hull:?} at {k}/40, {turn}: {:?} on {way:?}", w.low_bridge_on(&way, hull));
                    }
                }
            }
        }
    }
    assert!(seen > 200, "{seen} routes looked at");
}

/// Under a long bridge the tallest ship clears the deck only hundreds of
/// meters out from the bank: one whose route runs by the low end goes that
/// far around, and back.
#[test]
fn a_tall_ship_goes_all_the_way_to_the_high_part() {
    use crate::ports::ShipKind;
    // A shore with a kilometer of open sea in front of it: the way starts
    // on land and, laid by script, ends out there.
    let len = 1100.0;
    let shore = |w: &World| {
        let grid = (-28..28).flat_map(|x| (-28..28).map(move |y| Vec2::new(x as f32, y as f32) * 50.0)).filter(|p| !w.landscape.is_water(*p));
        grid.flat_map(|p| (0..16).map(move |k| (p, Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_8)))).find(|(p, d)| {
            let wet = |s: f32, v: f32| w.landscape.is_water(*p + *d * s + d.perp() * v);
            (*p + *d * len).abs().max_element() < 1500.0
                && (-2..=2).all(|j| !wet(0.0, j as f32 * 50.0))
                && (1..=11).all(|i| (-3..=3).all(|j| wet(i as f32 * 100.0, j as f32 * 95.0)))
                && w.roads.segments_near(*p + *d * len * 0.5, len * 0.6).is_empty()
        })
    };
    let (mut w, (from, d)) = (1..9)
        .flat_map(|seed| [LandscapePreset::Coast, LandscapePreset::Islands].map(|preset| World::new(WorldConfig { landscape: LandscapeParams::preset(preset, seed), ..WorldConfig::default() })))
        .find_map(|w| shore(&w).map(|at| (w, at)))
        .expect("a shore by the open sea");
    let road = Gesture::Road { points: vec![from, from + d * len], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None };
    let id = w.add_gesture(road);
    w.set_way_bridge(id, BridgeKind::Suspension).unwrap();
    w.implement_unchecked();
    let span = w.bridges.spans.iter().find(|s| s.way == Some(id.0)).expect("a bridge").clone();
    assert_eq!(span.kind, BridgeKind::Suspension);
    let hull = ShipKind::CarFerry.hull();
    let p = from + d * 110.0;
    let straight = [p - d.perp() * 250.0, p + d.perp() * 250.0];
    assert!(w.low_bridge_on(&straight, hull).is_some(), "too low by the end");
    let way = w.keep_to_starboard(&w.fairways().keep(&straight, hull), 22.0, hull);
    assert!(w.low_bridge_on(&way, hull).is_none(), "{way:?}");
    let out = way.iter().map(|p| (*p - from).dot(d)).fold(0.0, f32::max);
    assert!((300.0..800.0).contains(&out), "it goes {out:.0} m out");
}
