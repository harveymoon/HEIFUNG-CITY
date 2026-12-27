use super::*;
use crate::landscape::{LandscapeParams, LandscapePreset, WaterKind};
use crate::mind::IdleMind;
use crate::world::test_util::river_spot;

fn valley(seed: u64) -> World {
    World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::RiverValley, seed), ..WorldConfig::default() })
}

#[test]
fn worlds_from_the_same_landscape_are_the_same() {
    let (a, b) = (valley(9), valley(9));
    assert_eq!(a.landscape.rivers.len(), b.landscape.rivers.len());
    assert_eq!(a.landscape.rivers[0].points, b.landscape.rivers[0].points);
    assert_eq!(a.road_z, b.road_z);
    for k in 0..20 {
        let p = Vec2::new(k as f32 * 90.0 - 900.0, (k * 7 % 11) as f32 * 150.0 - 800.0);
        assert_eq!(a.ground_height(p), b.ground_height(p));
    }
    assert_ne!(valley(10).landscape.rivers[0].points, a.landscape.rivers[0].points);
}

#[test]
fn no_lots_on_water_and_bridges_where_roads_cross_it() {
    let mut w = valley(3);
    let (p, flow, n, width) = river_spot(&w);
    // A road across the river, and a zone straddling it.
    let a = p + n * 160.0;
    let b = p - n * 160.0;
    w.add_road(&[a, b], 1, 1);
    let bridges: Vec<SegmentId> = w.roads.alive_segments().filter(|(_, s)| s.bridge && s.lanes() == 2 && !s.is_rail()).map(|(id, _)| id).collect();
    assert_eq!(bridges.len(), 1, "one bridge span over the river");
    let (b0, b1) = w.roads.segment_points(bridges[0]);
    assert!(b0.distance(b1) >= width && b0.distance(b1) < width + 30.0, "the span is the river plus abutments: {}", b0.distance(b1));
    assert!(w.road_height(bridges[0], 0.5) >= WATER_LEVEL + BRIDGE_CLEARANCE - 0.01, "the deck clears the water");
    assert!(w.surface_height(p) > 5.0, "a car on the bridge is on the deck");
    // Gentle grades: no street segment steeper than its limit.
    for (id, s) in w.roads.alive_segments().filter(|(_, s)| s.is_street()) {
        let (pa, pb) = w.roads.segment_points(id);
        let dz = (w.road_z[s.a.0 as usize] - w.road_z[s.b.0 as usize]).abs();
        // [r4-hillside] Each within its own grade (a local street on the
        // land climbs to `LOCAL_STREET_GRADE`, a deck's approach 7%).
        assert!(dz <= pa.distance(pb) * super::segment_grade(&w.roads, s) + 0.05, "grade on {id:?}");
    }
    let zone = vec![p + n * 150.0 - flow * 120.0, p + n * 150.0 + flow * 120.0, p - n * 150.0 + flow * 120.0, p - n * 150.0 - flow * 120.0];
    w.add_zone(zone, LandUse::Residential);
    assert!(w.lots.values().filter(|l| l.usable()).count() >= 6, "lots on both banks");
    for l in w.lots.values() {
        assert!(!w.landscape.is_water(l.center), "lot centre in the river at {:?}", l.center);
        let wet = l.polygon.iter().filter(|q| w.landscape.water_at(**q).is_some_and(|h| h.kind == WaterKind::River) && w.landscape.rivers[0].nearest(**q).2 < width * 0.5 - 2.0).count();
        assert_eq!(wet, 0, "lot outline reaches into the river");
    }
    // Lots sit on level pads at their street's height.
    let lot = w.lots.iter().find(|(_, l)| l.usable()).map(|(id, _)| id).unwrap();
    let pad = w.lot_pad(lot);
    assert!((w.ground_height(w.lots[lot].center) - pad).abs() < 0.3, "the ground under a lot is its pad");
}

#[test]
fn the_highway_is_there_from_the_start_with_through_traffic_and_ramps_join_it() {
    let mut w = valley(4);
    let hw: Vec<&crate::roads::Segment> = w.roads.alive_segments().map(|(_, s)| s).filter(|s| s.is_highway()).collect();
    assert!(!hw.is_empty(), "highway carriageways exist");
    assert!(hw.iter().any(|s| s.bridge), "the highway bridges the river");
    let (entries, exits) = w.highway_ends();
    assert_eq!((entries.len(), exits.len()), (2, 2), "two carriageways, each in from and out to elsewhere");
    let mut minds = IdleMind;
    let mut seen = 0;
    for _ in 0..60 {
        w.tick(&mut minds);
        seen = seen.max(w.through_cars());
    }
    assert!(seen >= 4, "through traffic flows: {seen}");
    assert!(w.traffic.cars.values().any(|c| World::is_through_car(c) && c.v > 15.0), "at highway speed");
    // A street crossing the highway passes over it: no junction.
    w.add_road(&[Vec2::new(60.0, 300.0), Vec2::new(60.0, 540.0)], 1, 1);
    let crossing = w.roads.nodes.iter().any(|n| n.pos.distance(Vec2::new(60.0, HIGHWAY_Y + HIGHWAY_HALF_GAP)) < 2.0 && n.segments.len() >= 3);
    assert!(!crossing, "streets fly over the highway");
    // An on-ramp: a one-way lane from the street dropped onto the eastbound carriageway.
    w.add_road(&[Vec2::new(60.0, 470.0), Vec2::new(150.0, HIGHWAY_Y + HIGHWAY_HALF_GAP + 4.0)], 1, 0);
    let merge = w.roads.node_near(Vec2::new(150.0, HIGHWAY_Y + HIGHWAY_HALF_GAP), 6.0).expect("the ramp end joined the carriageway");
    assert_eq!(w.roads.node(merge).segments.iter().filter(|&&s| w.roads.segment(s).alive).count(), 3);
    let inter = w.traffic.net.intersections.iter().find(|i| i.node == merge).expect("a merge");
    assert!(!inter.signalized, "ramps merge without lights");
    let from = w.roads.node_near(Vec2::new(60.0, 300.0), 2.0).unwrap();
    let (_, exits) = w.highway_ends();
    assert!(exits.iter().any(|&(e, _)| w.roads.path(from, e).is_some()), "the city reaches elsewhere by the ramp");
}

#[test]
fn hydro_only_beside_a_river_with_a_current() {
    let mut w = valley(6);
    w.economy.treasury = 500_000.0;
    let (p, flow, n, width) = river_spot(&w);
    w.landscape.rivers[0].current = 1.5;
    let road_at = p + n * (width * 0.5 + 45.0);
    w.add_road(&[road_at - flow * 200.0, road_at + flow * 200.0], 1, 1);
    let zone = vec![p + n * (width * 0.5 + 2.0) - flow * 150.0, p + n * (width * 0.5 + 2.0) + flow * 150.0, p + n * (width * 0.5 + 90.0) + flow * 150.0, p + n * (width * 0.5 + 90.0) - flow * 150.0];
    w.add_zone(zone, LandUse::Industrial);
    // A lot far from any water.
    w.add_road(&[Vec2::new(-100.0, -100.0), Vec2::new(100.0, -100.0)], 1, 1);
    w.add_zone(vec![Vec2::new(-90.0, -90.0), Vec2::new(90.0, -90.0), Vec2::new(90.0, -20.0), Vec2::new(-90.0, -20.0)], LandUse::Industrial);
    let dry = w.lots.iter().filter(|(_, l)| l.usable() && l.center.length() < 150.0 && l.area() >= 300.0).map(|(id, _)| id).next().expect("a dry lot");
    assert!(w.power_site(dry, PowerPlantKind::Hydro).is_err());
    assert!(w.build_power(dry, PowerPlantKind::Hydro).is_err(), "no hydro away from water");
    assert!(w.build_power(dry, PowerPlantKind::Tidal).is_err(), "no tide in a valley");
    let near_river = |w: &World| {
        w.lots
            .iter()
            .filter(|(_, l)| l.usable() && l.area() >= 300.0 && l.land_use == LandUse::Industrial && l.center.distance(p) < 200.0)
            .min_by(|a, b| w.landscape.rivers[0].nearest(a.1.center).2.total_cmp(&w.landscape.rivers[0].nearest(b.1.center).2))
            .map(|(id, _)| id)
    };
    let by_river = near_river(&w).expect("a riverside lot after the rebuild");
    assert!(w.power_site(by_river, PowerPlantKind::Hydro).is_ok(), "{:?}", w.power_site(by_river, PowerPlantKind::Hydro));
    let plant = w.build_power(by_river, PowerPlantKind::Hydro).expect("hydro by the river");
    assert_eq!(w.buildings[plant].plant, Some(PowerPlantKind::Hydro));
    w.allocate_power();
    assert!(w.economy.power.supply_mw > 50.0, "the river turns the turbines: {}", w.economy.power.supply_mw);
    // Slow water will not do.
    w.landscape.rivers[0].current = 0.3;
    let other = w.lots.iter().filter(|(id, l)| *id != by_river && l.usable() && l.building.is_none() && l.area() >= 300.0 && w.landscape.river_beside(&l.polygon, 30.0).is_some()).map(|(id, _)| id).next();
    if let Some(other) = other {
        assert!(w.build_power(other, PowerPlantKind::Hydro).unwrap_err().contains("too slow"));
    }
    // Geothermal only over a hot spot.
    assert!(w.power_site(dry, PowerPlantKind::Geothermal).is_err() || w.landscape.hot_spot_at(w.lots[dry].center).is_some());
}

#[test]
fn docks_go_on_the_shore_build_a_pier_and_ships_call() {
    let mut w = valley(8);
    w.economy.treasury = 500_000.0;
    let (p, flow, n, width) = river_spot(&w);
    // Away from the water: refused.
    assert!(w.place_port(PortKind::ShippingPort, Vec2::new(0.0, 0.0)).is_err());
    // A city street and some homes nearby so the dock connects.
    let road_at = p + n * (width * 0.5 + 110.0);
    w.add_road(&[road_at - flow * 300.0, road_at + flow * 300.0], 1, 1);
    w.add_zone(vec![road_at + n * 10.0 - flow * 100.0, road_at + n * 10.0 + flow * 100.0, road_at + n * 80.0 + flow * 100.0, road_at + n * 80.0 - flow * 100.0], LandUse::Residential);
    let click = p + n * (width * 0.5 + 20.0);
    let id = w.place_port(PortKind::ShippingPort, click).expect("a port on the river bank");
    let dock = w.ports.port_of(id).unwrap().clone();
    assert!(w.landscape.is_water(dock.pier[1]), "the pier reaches the water");
    assert!(!w.landscape.is_water(dock.center), "the yard is on land");
    // The stub joins the city street.
    let [s0, _] = dock.road_line();
    w.add_road(&[s0, road_at - flow * 300.0], 1, 1);
    assert!(w.ports.port_of(id).unwrap().reaches_elsewhere, "the river runs off the map");
    assert!(w.ports.port_of(id).unwrap().road_connected, "the dock's street reaches the city");
    // A ferry terminal on the same bank a little way along.
    let ferry = w.place_port(PortKind::FerryTerminal, click + flow * 170.0);
    // Wherever it lands, a second dock never overlaps the first.
    if let Ok(f) = ferry {
        let fp = w.ports.port_of(f).unwrap().footprint();
        assert!(!polygons_overlap(&fp, &dock.footprint()));
    }
    // A lake is no place for a shipping port.
    if let Some(lake) = w.landscape.lakes.first() {
        let edge = lake.outline[0] + (lake.outline[0] - lake.center).normalize() * 20.0;
        if let Err(e) = w.plan_port(PortKind::ShippingPort, edge) {
            assert!(e.contains("lake") || e.contains("edge") || e.contains("ragged") || e.contains("steep"), "{e}");
        }
    }
    // A freighter calls.
    let mut minds = IdleMind;
    let mut sailed = false;
    for _ in 0..600 {
        w.tick(&mut minds);
        if w.ports.ships.values().any(|s| s.kind == ShipKind::Freighter) {
            sailed = true;
            break;
        }
    }
    assert!(sailed, "a freighter sails for the port");
    let ship = w.ports.ships.values().find(|s| s.kind == ShipKind::Freighter).unwrap();
    let (start, _) = ship.pose_at(0.0);
    assert!(start.x.abs() > crate::landscape::LAND_HALF - 100.0 || start.y.abs() > crate::landscape::LAND_HALF - 100.0, "it comes in from off the map: {start:?}");
    assert!(ship.pose_at(ship.berth_s).0.distance(dock.berth) < 1.0, "it ties up at the berth");
}

/// [berthing] G6: a freighter turns and lies broadside along the quay at
/// the berth, and the crane lands its imports and loads the exports while
/// it stands there, box by box, as many as it carries.
#[test]
fn freighters_berth_broadside_and_the_crane_works_their_cargo() {
    let mut w = valley(8);
    w.economy.treasury = 500_000.0;
    let (p, flow, n, width) = river_spot(&w);
    let road_at = p + n * (width * 0.5 + 110.0);
    w.add_road(&[road_at - flow * 300.0, road_at + flow * 300.0], 1, 1);
    w.add_zone(vec![road_at + n * 10.0 - flow * 100.0, road_at + n * 10.0 + flow * 100.0, road_at + n * 80.0 + flow * 100.0, road_at + n * 80.0 - flow * 100.0], LandUse::Residential);
    let click = p + n * (width * 0.5 + 20.0);
    let id = w.place_port(PortKind::ShippingPort, click).expect("a port on the river bank");
    let [s0, _] = w.ports.port_of(id).unwrap().road_line();
    w.add_road(&[s0, road_at - flow * 300.0], 1, 1);
    // Exports waiting on the quay; the next ship takes three boxes, the
    // port's own empties [r8], when the crane lifts them aboard.
    w.ports.outbound = 3.0 * crate::containers::full_load(true) + 5.0;
    let port_b = w.ports.port_of(id).unwrap().building.unwrap();
    let empties: Vec<crate::containers::BoxId> = (0..3).map(|_| w.make_box(crate::rail::BoxKind::Dry, true, crate::containers::Where::Stored(port_b), None, crate::containers::Event::Counted, port_b)).collect();
    for &e in &empties {
        w.containers.boxes[e].built = w.clock.day() as i32 - 300;
        w.containers.boxes[e].knocks = 0;
    }
    let dock = w.ports.port_of(id).unwrap().clone();
    let mut minds = IdleMind;
    let mut sid = None;
    for _ in 0..600 {
        w.tick(&mut minds);
        sid = w.ports.ships.iter().find(|(_, s)| s.kind == ShipKind::Freighter).map(|(k, _)| k);
        if sid.is_some() {
            break;
        }
    }
    let sid = sid.expect("a freighter sails");
    // [r8] (Harvey flag 5) Nothing leaves the quay while it is at sea.
    assert!(empties.iter().all(|e| w.containers.boxes[*e].at == crate::containers::Where::Stored(port_b)), "the empties wait on the quay");
    let mut docked = false;
    let mut seen_on_crane = false;
    for _ in 0..4000 {
        w.tick(&mut minds);
        let Some(s) = w.ports.ships.get(sid) else { break };
        if s.docked && !docked {
            docked = true;
            assert_eq!(s.boxes_out, 3, "it loads the exports by the box");
            assert!(w.ports.outbound < crate::containers::full_load(true), "taken off the quay");
            assert!(empties.iter().all(|e| w.containers.boxes[*e].at != crate::containers::Where::Ship(sid)), "none aboard yet as it ties up");
        }
        if empties.iter().any(|e| w.containers.boxes.get(*e).is_some_and(|r| r.at == crate::containers::Where::Lifting(port_b))) {
            seen_on_crane = true;
        }
        if docked && s.dwell == 0 {
            break;
        }
    }
    assert!(docked && seen_on_crane, "the crane lifted them, one by one");
    assert!(empties.iter().all(|e| w.containers.boxes.get(*e).is_some_and(|r| r.at == crate::containers::Where::Ship(sid))), "aboard once the crane is done");
    let ship = w.ports.ships[sid].clone();
    // Broadside at the berth, along the shore; nosing in further out.
    let (at, dir) = ship.pose_at(ship.berth_s);
    assert!(at.distance(dock.berth) < 1.0);
    assert!(dir.dot(dock.along).abs() > 0.99, "lies along the quay: {dir:?} vs {:?}", dock.along);
    let x = ship.berth_s - crate::ports::BERTH_TURN - 5.0;
    assert_eq!(ship.pose_at(x), crate::geom::point_along(&ship.path, x), "on its course further out");
    let half = ship.pose_at(ship.berth_s - crate::ports::BERTH_TURN * 0.5);
    assert!(half.0.distance(at) > 1.0, "still coming in, turning");
    // At the berth: the crane's moves, first landing then loading.
    let mut ship = ship;
    ship.boxes_in = 2;
    ship.s = ship.berth_s;
    ship.docked = true;
    let mut seen = Vec::new();
    let mut carried = false;
    for left in (1..=crate::ports::freighter_dwell(5)).rev() {
        ship.dwell = left;
        for f in [0.0, 0.25, 0.5, 0.75] {
            if let Some(c) = crate::ports::crane_work(&dock, &ship, f) {
                assert_eq!(c.of, 5);
                carried |= c.carrying;
                if seen.last() != Some(&(c.n, c.landing)) {
                    seen.push((c.n, c.landing));
                }
            }
        }
    }
    assert_eq!(seen, vec![(0, true), (1, true), (2, false), (3, false), (4, false)], "two landed, then three loaded");
    assert!(carried);
    // Nothing to move, the crane stands.
    ship.boxes_in = 0;
    ship.boxes_out = 0;
    ship.dwell = 30;
    assert!(crate::ports::crane_work(&dock, &ship, 0.0).is_none());
}

#[test]
fn landscapes_and_docks_survive_a_save_and_old_saves_load_flat() {
    let mut w = valley(12);
    w.economy.treasury = 500_000.0;
    let (p, _, n, width) = river_spot(&w);
    let _ = w.place_port(PortKind::FerryTerminal, p + n * (width * 0.5 + 18.0));
    let text = w.to_ron().unwrap();
    let back = World::from_ron(&text).unwrap();
    assert_eq!(back.landscape.params, w.landscape.params);
    assert_eq!(back.landscape.rivers[0].points, w.landscape.rivers[0].points);
    assert_eq!(back.landscape.lakes.len(), w.landscape.lakes.len());
    assert_eq!(back.ports.ports.len(), w.ports.ports.len());
    assert_eq!(back.road_z.len(), back.roads.nodes.len(), "road heights rebuilt on load");
    assert_eq!(back.config.landscape, back.landscape.params);
    let q = p + n * 300.0;
    assert!((back.ground_height(q) - w.ground_height(q)).abs() < 1e-3);
    // A save from before landscapes: no landscape field at all.
    let mut old = World::new(WorldConfig { landscape: LandscapeParams::flat(), ..WorldConfig::default() });
    old.add_road(&[Vec2::new(-100.0, 0.0), Vec2::new(100.0, 0.0)], 1, 1);
    let text = old.to_ron().unwrap();
    let start = text.find("\n    landscape: (").expect("landscape field") + 1;
    let mut depth = 0;
    let mut end = start;
    for (i, ch) in text[start..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    end = start + i + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    let stripped = format!("{}{}", &text[..start], text[end..].trim_start_matches(','));
    let loaded = World::from_ron(&stripped).expect("an old save loads");
    assert!(loaded.landscape.is_flat());
    assert_eq!(loaded.ground_height(Vec2::new(20.0, 30.0)), 0.0);
    assert_eq!(loaded.surface_height(Vec2::new(20.0, 0.0)), 0.0);
}

/// [ferries] (D6) A large terminal runs car ferries with cars on deck, and
/// a terminal gives its estimate before it is built.
#[test]
fn a_large_ferry_terminal_runs_car_ferries_and_terminals_are_estimated() {
    let mut w = valley(8);
    w.economy.treasury = 500_000.0;
    let (p, flow, n, width) = river_spot(&w);
    let road_at = p + n * (width * 0.5 + 110.0);
    w.add_road(&[road_at - flow * 300.0, road_at + flow * 300.0], 1, 1);
    w.add_zone(vec![road_at + n * 10.0 - flow * 100.0, road_at + n * 10.0 + flow * 100.0, road_at + n * 80.0 + flow * 100.0, road_at + n * 80.0 - flow * 100.0], LandUse::Residential);
    let click = p + n * (width * 0.5 + 24.0);
    let est = w.ferry_estimate(PortKind::FerryTerminalLarge, click).or_else(|| w.ferry_estimate(PortKind::FerryTerminal, click)).expect("an estimate where a terminal fits");
    assert!(est.sailings > 0 && est.riders > 0, "{est:?}");
    assert!(est.text().contains("riders"));
    assert!(w.ferry_estimate(PortKind::FerryTerminal, road_at + n * 60.0).is_none(), "away from the water: none");
    let Ok(id) = w.place_port(PortKind::FerryTerminalLarge, click) else { return };
    assert!(w.ports.port_of(id).unwrap().kind.car_deck() > 0);
    let [s0, _] = w.ports.port_of(id).unwrap().road_line();
    w.add_road(&[s0, road_at - flow * 300.0], 1, 1);
    let mut minds = IdleMind;
    let mut ferry = None;
    for _ in 0..1500 {
        w.tick(&mut minds);
        if let Some(s) = w.ports.ships.values().find(|s| s.port == id) {
            ferry = Some((s.kind, s.cars, s.passengers));
            break;
        }
    }
    let (kind, cars, _) = ferry.expect("a car ferry sails");
    assert_eq!(kind, ShipKind::CarFerry);
    assert!(cars <= PortKind::FerryTerminalLarge.car_deck());
}

/// [r4-flags-sim] Harvey's day-4 flag: "boats are overlapping, there
/// should be a queue". A ferry coming in to a berth another ship lies at
/// holds off until it has gone, then comes in.
#[test]
fn a_ferry_holds_off_a_busy_berth_until_it_is_clear() {
    let mut w = valley(8);
    let (p, flow, _, _) = river_spot(&w);
    let speed = w.config.metres_per_tick(ports::FERRY_SPEED);
    let ship = |path: Vec<Vec2>, berth_s: f32, s: f32, docked: bool, dwell: u32| Ship { kind: ShipKind::Ferry, berth_s, path, s, prev_s: s, speed, dwell, port: BuildingId::default(), to: None, cargo: Vec::new(), passengers: 0, docked, color: 0, remote: None, home: false, quay: None, boxes_in: 0, boxes_out: 0, cars: 0, riders: Vec::new(), home_quay: None, clear: Default::default() };
    // One lying at the berth for 30 minutes; one coming in along the river.
    w.ports.ships.insert(ship(vec![p, p + flow * 400.0], 0.0, 0.0, true, 30));
    let coming = w.ports.ships.insert(ship(vec![p - flow * 600.0, p, p - flow * 600.0], 600.0, 300.0, false, 0));
    let mut closest = f32::MAX;
    let mut arrived = None;
    for t in 0..120 {
        w.step_ships();
        let Some(c) = w.ports.ships.get(coming) else { break };
        let at = c.pose().0;
        if let Some(o) = w.ports.ships.iter().find(|(id, _)| *id != coming).map(|(_, s)| s.pose().0) {
            closest = closest.min(at.distance(o));
        }
        if c.docked && arrived.is_none() {
            arrived = Some(t);
        }
    }
    assert!(closest > 28.0, "never sails into the ship at the berth (came within {closest:.0} m)");
    assert!(arrived.is_some_and(|t| t >= 30), "comes in once the berth is clear: {arrived:?}");
}

/// [ferry-islands] Two car ferries coming in to the same pier side by side
/// (both home at once on a short crossing in Harvey's Neo York) never wait
/// on each other for good: the one nearer goes in first.
#[test]
fn two_ferries_coming_in_to_one_pier_take_turns() {
    let mut w = valley(8);
    let (p, flow, n, _) = river_spot(&w);
    let speed = w.config.metres_per_tick(ports::FERRY_SPEED);
    let ship = |path: Vec<Vec2>, berth_s: f32, s: f32| Ship { kind: ShipKind::CarFerry, berth_s, path, s, prev_s: s, speed, dwell: 0, port: BuildingId::default(), to: None, cargo: Vec::new(), passengers: 0, docked: false, color: 0, remote: None, home: false, quay: None, boxes_in: 0, boxes_out: 0, cars: 0, riders: Vec::new(), home_quay: None, clear: Default::default() };
    let a = w.ports.ships.insert(ship(vec![p - flow * 300.0, p, p - flow * 300.0], 300.0, 250.0));
    let b = w.ports.ships.insert(ship(vec![p - flow * 300.0 + n * 4.0, p, p - flow * 300.0], 300.0, 252.0));
    let mut docked = (false, false);
    for _ in 0..400 {
        w.step_ships();
        docked.0 |= w.ports.ships.get(a).is_none_or(|s| s.docked);
        docked.1 |= w.ports.ships.get(b).is_none_or(|s| s.docked);
    }
    assert!(docked.0 && docked.1, "both came in: {docked:?}");
}

/// [r25-realmin] Two car ferries home to one terminal, each making for its
/// own side of the pier and each nearer the other's berth than its own
/// (the island city on day 65: they stood 35 m out for good, every ferry
/// for that pier queued behind them, the 12 big ships out stopped every
/// sailing in town, and the islands went hungry): the lower id goes in.
#[test]
fn two_ferries_each_nearer_the_others_berth_do_not_wait_for_good() {
    let mut w = valley(8);
    let (p, flow, n, _) = river_spot(&w);
    let speed = w.config.metres_per_tick(ports::FERRY_SPEED);
    let ship = |path: Vec<Vec2>, s: f32| Ship { kind: ShipKind::CarFerry, berth_s: 0.0, path, s, prev_s: s, speed, dwell: 0, port: BuildingId::default(), to: None, cargo: Vec::new(), passengers: 0, docked: true, color: 0, remote: None, home: false, quay: None, boxes_in: 0, boxes_out: 0, cars: 0, riders: Vec::new(), home_quay: None, clear: Default::default() };
    let side = n * 8.0;
    // A comes in on B's side and crosses to its own berth at `p`; B the
    // other way round.
    let a = w.ports.ships.insert(ship(vec![p + side - flow * 300.0, p + side - flow * 30.0, p], 270.0));
    let b = w.ports.ships.insert(ship(vec![p - flow * 300.0, p - flow * 30.0, p + side], 270.0));
    let mut home = (false, false);
    for _ in 0..200 {
        w.step_ships();
        home.0 |= w.ports.ships.get(a).is_none();
        home.1 |= w.ports.ships.get(b).is_none();
    }
    assert!(home.0 && home.1, "both tied up at home: {home:?}");
}

/// [r47-small] A ferry comes around a bend and another lies right in its way, out on the
/// open water and close to a shore: it gives way by as much as it takes and no more, on
/// water from bow to stern, and is back on its line soon after. One that was touched early
/// in a tick used to be sent up to eight times as far: in the island city 290 m, onto the
/// beach among the bathers.
#[test]
fn a_ferry_gives_way_by_no_more_than_it_takes() {
    let mut w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::Islands, 3), ..WorldConfig::default() });
    // A straight run on water from `left` to 60 m on its right; the same with a shore on its left.
    let (open, shore) = {
        let land = &w.landscape;
        let wet = |at: Vec2, d: Vec2, left: f32| (0..=32).all(|k| [left, 0.0, 30.0, 60.0].iter().all(|s| land.is_water(at + d * (k as f32 * 20.0 - 90.0) + d.perp() * *s)));
        let bank = |at: Vec2, d: Vec2| (0..4).all(|k| !land.is_water(at + d * (k as f32 * 15.0 - 20.0) - d.perp() * 24.0));
        let places = || (0..3600).flat_map(|i| (0..24).map(move |k| (Vec2::new((i % 60) as f32 * 50.0 - 1500.0, (i / 60) as f32 * 50.0 - 1500.0), Vec2::from_angle(k as f32 * std::f32::consts::TAU / 24.0))));
        (places().find(|&(at, d)| wet(at, d, -60.0)).expect("open water"), places().find(|&(at, d)| wet(at, d, -9.0) && bank(at, d)).expect("a shore"))
    };
    let speed = w.config.metres_per_tick(ports::FERRY_SPEED);
    let ship = |kind: ShipKind, path: Vec<Vec2>, s: f32, docked: bool| Ship { kind, berth_s: if docked { 0.0 } else { 1e6 }, path, s, prev_s: s, speed: if docked { 0.0 } else { speed }, dwell: if docked { 10_000 } else { 0 }, port: BuildingId::default(), to: None, cargo: Vec::new(), passengers: 0, docked, color: 0, remote: None, home: false, quay: None, boxes_in: 0, boxes_out: 0, cars: 0, riders: Vec::new(), home_quay: None, clear: Default::default() };
    // On water from bow to stern at every moment of the tick.
    let dry = |w: &World, id: ports::ShipId| {
        let s = &w.ports.ships[id];
        (1..=8).map(|f| s.drawn(f as f32 / 8.0)).find(|&(q, dir)| [-0.45, 0.0, 0.45].iter().any(|e| !w.landscape.is_water(q + dir * (s.length() * e)))).map(|(q, _)| (q, s.clear[1]))
    };
    let mut moved = 0;
    // (Beside the shore the short way around the one 5 m farther out is closed.)
    for ((at, d), beside) in [(open, 0.0), (open, 3.0), (shore, 0.0), (shore, 5.0)] {
        let n = d.perp();
        for start in 0..8 {
            let there = at + n * beside;
            let still = w.ports.ships.insert(ship(ShipKind::CarFerry, vec![there, there + d * 50.0], 0.0, true));
            // It turns right behind the other's stern: straight on it would pass clear of it.
            let turn = at - d * 34.0;
            let on = w.ports.ships.insert(ship(ShipKind::Ferry, vec![turn + n * 40.0, turn, turn + d * 700.0], start as f32 * speed / 8.0, false));
            let mut most = 0.0f32;
            for t in 0..18 {
                w.step_ships();
                w.keep_hulls_clear();
                if let Some((a, b)) = w.hull_overlaps(8).first() {
                    panic!("at {at}, {beside} m beside, start {start}, tick {t}: a {} at {} and a {} at {} overlap", a.what, a.at, b.what, b.at);
                }
                assert_eq!(dry(&w, on), None, "at {at}, {beside} m beside, start {start}, tick {t}: over land");
                most = most.max(w.ports.ships[on].clear[1].length());
            }
            let s = &w.ports.ships[on];
            assert!(s.s > 400.0, "it goes on its way: {:.0} m", s.s);
            assert_eq!(s.clear[1], Vec2::ZERO, "at {at}, {beside} m beside, start {start}: back on its line, {most:.1} m off it at most");
            // (Half of both beams and the room between two hulls are 12 m. Where it meets the
            // other early in a tick it rather slides over by 20 m than hop there at once.)
            assert!(most < 20.5, "at {at}, {beside} m beside, start {start}: {most:.1} m off its line");
            moved += usize::from(most > 5.0);
            for id in [still, on] {
                w.ports.ships.remove(id);
            }
        }
    }
    assert!(moved >= 24, "it met the other one: {moved} times");
    // One that is still far off its line when it leads in along the shore comes nearer.
    let ((at, d), n) = (shore, shore.1.perp());
    w.ports.ships.insert(ship(ShipKind::CarFerry, vec![open.0, open.0 + open.1 * 50.0], 0.0, true));
    let on = w.ports.ships.insert(ship(ShipKind::Ferry, vec![at + n * 60.0 - d * 60.0, at + n * 12.0 - d * 60.0, at + n * 12.0 + d * 500.0], 0.0, false));
    w.ports.ships[on].clear = [-n * 40.0; 2];
    for t in 0..14 {
        w.step_ships();
        w.keep_hulls_clear();
        assert_eq!(dry(&w, on), None, "tick {t}: carried ashore");
    }
}

/// [r4-flags-sim] Ships keep to the right of their route, so two going
/// opposite ways on the same water pass apart instead of through each other.
#[test]
fn ships_going_opposite_ways_pass_apart() {
    let w = valley(8);
    let r = &w.landscape.rivers[0];
    let k = (0..r.points.len()).min_by(|&a, &b| r.points[a].length().total_cmp(&r.points[b].length())).unwrap();
    let (mut lo, mut hi) = (k, k);
    while lo > 0 && r.points[lo].distance(r.points[k]) < 300.0 {
        lo -= 1;
    }
    while hi + 1 < r.points.len() && r.points[hi].distance(r.points[k]) < 300.0 {
        hi += 1;
    }
    let route: Vec<Vec2> = r.points[lo..=hi].to_vec();
    assert!(crate::geom::path_length(&route) > 400.0);
    let back: Vec<Vec2> = route.iter().rev().copied().collect();
    let out = w.keep_to_starboard(&route, 22.0, ShipKind::Ferry.hull());
    let ret = w.keep_to_starboard(&back, 22.0, ShipKind::Ferry.hull());
    let mid = |path: &[Vec2]| crate::geom::point_along(path, crate::geom::path_length(path) * 0.5).0;
    let gap = mid(&out).distance(mid(&ret));
    assert_eq!((out[0], *out.last().unwrap()), (route[0], *route.last().unwrap()), "still leaves from and comes in to the berths");
    assert!(gap >= 20.0 || r.width < 50.0, "they pass {gap:.0} m apart on a {:.0} m river", r.width);
    let wet_line = route.iter().filter(|&&q| w.landscape.is_water(q)).count();
    assert!(out.iter().chain(&ret).filter(|&&q| w.landscape.is_water(q)).count() >= 2 * wet_line - 2, "kept on the water");
}

/// [r8] (Harvey flag 3) "A blue one come off the ship then a blue one on
/// the crane then a blue one in the holding area": the freighter brings its
/// imports as real boxes aboard; the quay crane lifts each one (the box on
/// the crane is that box) onto the quay stack, and the lorry that came for
/// it has that same box lifted onto its chassis by the carrier.
#[test]
fn the_crane_lands_the_ships_own_boxes_and_a_lorry_takes_the_same_one() {
    use crate::containers::Where;
    let mut w = valley(8);
    w.economy.treasury = 500_000.0;
    let (p, flow, n, width) = river_spot(&w);
    let road_at = p + n * (width * 0.5 + 110.0);
    w.add_road(&[road_at - flow * 300.0, road_at + flow * 300.0], 1, 1);
    w.add_zone(vec![road_at + n * 10.0 - flow * 100.0, road_at + n * 10.0 + flow * 100.0, road_at + n * 80.0 + flow * 100.0, road_at + n * 80.0 - flow * 100.0], LandUse::Commercial);
    let click = p + n * (width * 0.5 + 20.0);
    let id = w.place_port(PortKind::ShippingPort, click).expect("a port on the river bank");
    let [s0, _] = w.ports.port_of(id).unwrap().road_line();
    w.add_road(&[s0, road_at - flow * 300.0], 1, 1);
    let mut minds = IdleMind;
    for _ in 0..3 {
        w.tick(&mut minds);
    }
    let shop = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Commercial && l.car_access() && l.building.is_none()).map(|(id, _)| id).next().expect("a shop lot");
    w.build_on(shop);
    let buyer = w.lots[shop].building.unwrap();
    w.finish_construction(buyer);
    let jobs = w.buildings[buyer].jobs;
    w.buildings[buyer].put_business(Some(Business::new(BusinessKind::Office, jobs)));
    let port_b = w.ports.port_of(id).unwrap().building.unwrap();
    w.ports.inbound.push((port_b, Cargo { from: port_b, to: buyer, resource: Resource::Parts, amount: 30.0, price: 0.0 }));
    w.note_inbound(buyer, Resource::Parts, 30.0);
    let mut sid = None;
    for _ in 0..800 {
        w.tick(&mut minds);
        sid = w.ports.ships.iter().find(|(_, s)| s.kind == ShipKind::Freighter).map(|(k, _)| k);
        if sid.is_some() {
            break;
        }
    }
    let sid = sid.expect("a freighter sails");
    let inbound = w.containers.ships[&sid].inbound.clone();
    assert!(!inbound.is_empty(), "its imports are real boxes aboard");
    assert!(inbound.iter().all(|b| w.containers.boxes[*b].at == Where::Ship(sid)));
    assert_eq!(w.ship_deck(sid).len(), inbound.len(), "drawn on its deck");
    // [r19-parkfix] (PF7) The deck is stacked bottom first from the
    // manifest, so the crane's first lift must be its last entry (the top).
    assert_eq!(w.ship_manifest(sid).last().copied(), w.quay_crane_box(sid, 0), "the crane lifts the top tier first");
    let first = inbound[0];
    let mut seen: Vec<Where> = vec![Where::Ship(sid)];
    for _ in 0..6000 {
        w.tick(&mut minds);
        let at = w.containers.boxes.get(first).map(|r| r.at);
        let Some(at) = at else { break };
        if seen.last() != Some(&at) {
            seen.push(at);
        }
        if matches!(at, Where::Truck(_)) {
            break;
        }
    }
    let kinds: Vec<&str> = seen
        .iter()
        .map(|w| match w {
            Where::Ship(_) => "ship",
            Where::Lifting(_) => "crane",
            Where::Stored(_) => "stack",
            Where::Truck(_) => "lorry",
            _ => "other",
        })
        .collect();
    assert_eq!(&kinds[..], &["ship", "crane", "stack", "crane", "lorry"], "one box all the way: {seen:?}");
    assert!(w.containers.boxes[first].log.first().is_some_and(|s| s.1 == crate::containers::Event::ArrivedSea));
    assert!(w.containers.ships.get(&sid).is_none_or(|b| b.done >= 1));
}

/// [r15-freight] (photo 2026-11-20 F6) The quay crane's boom reaches out
/// over the berth and the freighter's far side, but no further than a quay
/// crane does: never across the river (the Port of Saltmarsh's boom was
/// drawn over the far bank), whatever the berth.
#[test]
fn quay_crane_boom_reaches_the_berth_not_the_far_bank() {
    use crate::ports::{CRANE_MAX_OUTREACH, CRANE_PAST_BERTH};
    let w = valley(3);
    let (p, _, n, width) = river_spot(&w);
    let dock = (0..40).find_map(|k| w.plan_port(PortKind::ShippingPort, p + n * (width * 0.5 + 10.0) + n.perp() * (k as f32 * 15.0)).ok()).expect("a shipping port fits on the bank");
    let (hinge, out) = dock.crane_hinge();
    assert!(out <= CRANE_MAX_OUTREACH + 0.01, "outreach {out}");
    let berth = (dock.berth - hinge).dot(dock.seaward);
    assert!(out >= (berth + CRANE_PAST_BERTH).min(CRANE_MAX_OUTREACH) - 0.01, "reaches over the berth: {out} vs berth {berth}");
    // A port planned with its berth far out (a wide river) still keeps its boom short.
    let mut far = dock.clone();
    far.berth = dock.berth + dock.seaward * 300.0;
    assert!((far.crane_hinge().1 - CRANE_MAX_OUTREACH).abs() < 0.01);
    // The boom's tip is the crane's, the trolley runs under it.
    let (base, tip) = far.crane_boom();
    assert!(base.distance(tip) <= crate::ports::CRANE_HINGE + CRANE_MAX_OUTREACH + 0.01);
}

/// [r19-port] (Harvey F13: "326 out of 48 containers in the dock ... a
/// freight port can never take more then it can handle") A freighter whose
/// imports the full quay has no room for lies at anchor out at sea, the
/// quay never holds more than its room, and it comes in once there is room.
#[test]
fn a_freighter_waits_at_anchor_while_the_quay_is_full() {
    use crate::containers::{Event, Owner, Where};
    let mut w = valley(8);
    w.economy.treasury = 500_000.0;
    let (p, flow, n, width) = river_spot(&w);
    let road_at = p + n * (width * 0.5 + 110.0);
    w.add_road(&[road_at - flow * 300.0, road_at + flow * 300.0], 1, 1);
    w.add_zone(vec![road_at + n * 10.0 - flow * 100.0, road_at + n * 10.0 + flow * 100.0, road_at + n * 80.0 + flow * 100.0, road_at + n * 80.0 - flow * 100.0], LandUse::Commercial);
    let click = p + n * (width * 0.5 + 20.0);
    let id = w.place_port(PortKind::ShippingPort, click).expect("a port on the river bank");
    let [s0, _] = w.ports.port_of(id).unwrap().road_line();
    w.add_road(&[s0, road_at - flow * 300.0], 1, 1);
    let mut minds = IdleMind;
    for _ in 0..3 {
        w.tick(&mut minds);
    }
    let shop = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Commercial && l.car_access() && l.building.is_none()).map(|(id, _)| id).next().expect("a shop lot");
    w.build_on(shop);
    let buyer = w.lots[shop].building.unwrap();
    w.finish_construction(buyer);
    let jobs = w.buildings[buyer].jobs;
    w.buildings[buyer].put_business(Some(Business::new(BusinessKind::Office, jobs)));
    let port_b = w.ports.port_of(id).unwrap().building.unwrap();
    let room = w.box_room(port_b, crate::world::containers::DepotKind::Port);
    // The quay full of boxes nobody may move off it.
    let stock = w.depot_stock(port_b);
    let fill: Vec<crate::containers::BoxId> = (stock..room)
        .map(|_| {
            let b = w.make_box(crate::rail::BoxKind::Dry, true, Where::Stored(port_b), None, Event::Counted, port_b);
            w.containers.boxes[b].owner = Owner::Yard(port_b);
            b
        })
        .collect();
    assert_eq!(w.depot_stock(port_b), room);
    w.ports.inbound.push((port_b, Cargo { from: port_b, to: buyer, resource: Resource::Parts, amount: 80.0, price: 0.0 }));
    w.note_inbound(buyer, Resource::Parts, 80.0);
    let mut sid = None;
    let mut anchored = false;
    for _ in 0..3000 {
        w.tick(&mut minds);
        assert!(w.depot_stock(port_b) <= room, "the quay holds {} of {room}", w.depot_stock(port_b));
        sid = sid.or_else(|| w.ports.ships.iter().find(|(_, s)| s.kind == ShipKind::Freighter && s.port == port_b).map(|(k, _)| k));
        if let Some(s) = sid {
            assert!(!w.ports.ships[s].docked, "it does not come in to a full quay");
            if w.ports.anchored.contains_key(&s) {
                anchored = true;
                break;
            }
        }
    }
    let sid = sid.expect("a freighter sails");
    assert!(anchored, "it lies at anchor");
    let ship = &w.ports.ships[sid];
    assert!(ship.berth_s - ship.s >= crate::ports::ANCHOR_SHORT - 10.0, "out at sea, short of the berth");
    // Room again: it comes in and lands its boxes, the quay still within its room.
    for b in fill {
        w.box_gone(b, Event::SentOut);
    }
    let mut docked = false;
    for _ in 0..3000 {
        w.tick(&mut minds);
        assert!(w.depot_stock(port_b) <= room);
        if w.ports.ships.get(sid).is_some_and(|s| s.docked) {
            docked = true;
            break;
        }
    }
    assert!(docked, "it berths once the quay has room");
    assert!(!w.ports.anchored.contains_key(&sid));
}

/// [r19-fix4] (NR1, night review 2026-11-27) The crane's hold for room
/// runs per call, not per box: on a quay that never clears, a deck of 14
/// imports waits out one 6 h hold and then lands the rest, instead of
/// waiting 6 h before every box (3.5 days alongside, blocking the berth).
#[test]
fn the_crane_hold_runs_per_call_not_per_box() {
    use crate::ports::{crane_hold_step, CRANE_HOLD_MAX_MINUTES};
    let mut held = None;
    let mut tick = 0u64;
    let mut landed = 0;
    while landed < 14 && tick < 10 * 24 * 60 {
        let (hold, keep) = crane_hold_step(held, false, tick);
        held = keep;
        if !hold {
            landed += 1;
        }
        tick += 1;
    }
    assert_eq!(landed, 14);
    assert!(tick <= CRANE_HOLD_MAX_MINUTES + 14, "all 14 boxes landed after {tick} minutes");
    // A box landed on room restarts the clock for the next hold.
    let (hold, keep) = crane_hold_step(held, true, tick);
    assert!(!hold && keep.is_none());
    let (hold, keep) = crane_hold_step(None, false, tick + 5);
    assert!(hold && keep == Some(tick + 5));
}

/// [r19-flags] Flag 29 (Driftmoor Ferry Port): a ferry lies alongside the
/// pier, either side of it, not only off its head: the two sides' places
/// are across the pier from each other, clear of it, and a ferry setting
/// out starts at its side's place.
#[test]
fn ferries_lie_alongside_either_side_of_the_pier() {
    let mut w = valley(8);
    let (p, _, n, width) = river_spot(&w);
    let id = w.place_port(PortKind::FerryTerminal, p + n * (width * 0.5 + 18.0)).expect("terminal");
    let port = w.ports.port_of(id).unwrap().clone();
    let len = Ship::length_of(ShipKind::Ferry);
    let (a, b) = (port.ferry_quay(len, 1.0), port.ferry_quay(len, -1.0));
    let [root, tip] = port.pier;
    let off_pier = |q: Vec2| (q - root).dot(port.along);
    assert!(off_pier(a.at) > 0.0 && off_pier(b.at) < 0.0, "one each side: {a:?} {b:?}");
    let (_, pier_w) = PortKind::FerryTerminal.pier();
    for q in [a, b] {
        assert!(off_pier(q.at).abs() >= pier_w * 0.5 + len * 0.14, "clear of the pier: {q:?}");
        assert!((q.at - root).dot(port.seaward) > 0.0, "off the bank, along the pier");
    }
    assert!(a.at.distance(tip) < len, "by the pier head");
    // A ferry setting out lies at its place, then eases onto its path.
    let path = vec![port.berth, port.berth + port.seaward * 400.0];
    let ship = Ship { kind: ShipKind::Ferry, berth_s: 400.0, path, s: 0.0, prev_s: 0.0, speed: 1.0, dwell: 0, port: id, to: None, cargo: Vec::new(), passengers: 0, docked: false, color: 0, remote: None, home: false, quay: None, boxes_in: 0, boxes_out: 0, cars: 0, riders: Vec::new(), home_quay: Some(b), clear: Default::default() };
    assert!(ship.pose_at(0.0).0.distance(b.at) < 0.01);
    assert!(ship.pose_at(200.0).0.distance(port.berth + port.seaward * 200.0) < 0.01, "on its path out in the river");
}

/// [r46-fix] From wherever a ferry comes, it goes around the head of its pier and
/// down the side it lies at, and out again the same way: at no moment is it in
/// the pier or the pontoon before it. It slid across through both.
#[test]
fn a_ferry_goes_around_the_head_of_its_pier() {
    use super::hulls::{Hull, HullId};
    for (kind, boat) in [(PortKind::FerryTerminal, ShipKind::Ferry), (PortKind::FerryTerminalLarge, ShipKind::CarFerry)] {
        let mut w = valley(8);
        let (p, _, n, width) = river_spot(&w);
        let id = w.place_port(kind, p + n * (width * 0.5 + 18.0)).expect("terminal");
        // As on open water: the pier at its full length.
        let mut port = w.ports.port_of(id).unwrap().clone();
        let (long, wide) = kind.pier();
        port.pier[1] = port.pier[0] + port.seaward * long;
        port.berth = port.pier[1] + port.seaward * 5.0;
        let body = |at: Vec2, dir: Vec2, len: f32, beam: f32| Hull { id: HullId::Ship(Default::default()), at, dir, len, beam, moving: false, what: "" };
        let [out, across] = crate::ports::FERRY_PONTOON;
        let stands = [body((port.pier[0] + port.pier[1]) * 0.5, port.seaward, long, wide), body(port.pier[1] + port.seaward * out * 0.5, port.seaward, out, across)];
        let len = Ship::length_of(boat);
        for side in [1.0f32, -1.0] {
            let quay = port.ferry_quay(len, side);
            for deg in (-100i32..=100).step_by(10) {
                let from = port.berth + Vec2::from_angle((deg as f32).to_radians()).rotate(port.seaward) * 400.0;
                let ship = Ship { kind: boat, berth_s: 400.0, path: vec![from, port.berth], s: 0.0, prev_s: 0.0, speed: 1.0, dwell: 0, port: id, to: Some(id), cargo: Vec::new(), passengers: 0, docked: false, color: 0, remote: None, home: false, quay: Some(quay), boxes_in: 0, boxes_out: 0, cars: 0, riders: Vec::new(), home_quay: None, clear: Default::default() };
                let mut last = ship.pose_at(150.0).0;
                for m in 150..=400 {
                    let (at, dir) = ship.pose_at(m as f32);
                    let hull = body(at, dir, len, Ship::beam_of(boat));
                    assert!(!stands.iter().any(|s| hull.overlaps(s, 0.0)), "a {} from {deg} degrees to side {side} is in its pier {} m before it lies", boat.label(), 400 - m);
                    assert!(at.distance(last) < 4.0, "no jump: {} m from {deg} degrees", at.distance(last));
                    last = at;
                }
                assert!(last.distance(quay.at) < 0.01);
            }
        }
    }
}

/// [r46-fix] Its lane out ends before the far bank.
#[test]
fn a_ferrys_lane_ends_in_the_water() {
    let mut w = valley(8);
    let (p, _, n, width) = river_spot(&w);
    let id = w.place_port(PortKind::FerryTerminal, p + n * (width * 0.5 + 18.0)).expect("terminal");
    let port = w.ports.port_of(id).unwrap().clone();
    let len = Ship::length_of(ShipKind::Ferry);
    let mut quay = port.ferry_quay(len, 1.0);
    // Far longer than any river is wide.
    quay.lane = 3000.0;
    let cut = w.lane_in_water(quay, len);
    let bow = |lane: f32| quay.at + quay.dir * (lane + len * 0.5);
    assert!(cut.lane < width && w.landscape.is_water(bow(cut.lane)), "{} m of lane over a river {width} m wide", cut.lane);
    assert!(!w.landscape.is_water(bow(cut.lane + 8.0)), "as long as the water lets it be");
}

/// [r19-port2] (Harvey F10/F11) A lorry given a loading bay at the port
/// drives the truck road round to it first: for `QUAY_DRIVE_MINUTES` it is
/// "driving the truck road" and the carrier leaves it alone; then the box
/// goes onto its chassis. An idle lorry of the port's own parks in one of
/// its depot bays instead of leaving town.
#[test]
fn a_lorry_drives_the_ports_truck_road_before_the_carrier_loads_it() {
    let mut w = valley(8);
    w.economy.treasury = 500_000.0;
    let (p, flow, n, width) = river_spot(&w);
    let road_at = p + n * (width * 0.5 + 110.0);
    w.add_road(&[road_at - flow * 300.0, road_at + flow * 300.0], 1, 1);
    let click = p + n * (width * 0.5 + 20.0);
    let id = w.place_port(PortKind::ShippingPort, click).expect("a port on the river bank");
    let [s0, _] = w.ports.port_of(id).unwrap().road_line();
    w.add_road(&[s0, road_at - flow * 300.0], 1, 1);
    let mut minds = IdleMind;
    for _ in 0..3 {
        w.tick(&mut minds);
    }
    assert_eq!(w.box_depot(id), Some(crate::world::DepotKind::Port));
    let goods = crate::containers::Goods { resource: crate::market::Resource::Parts, buyer: BuildingId::default(), amount: 20.0 };
    let bx = w.make_box(crate::rail::BoxKind::Dry, true, crate::containers::Where::Stored(id), Some(goods), crate::containers::Event::Counted, id);
    w.containers.boxes[bx].since = 0;
    let car = w.spawn_box_lorry(id, id, id).expect("a lorry at the gate");
    w.containers.lorries.get_mut(&car).unwrap().cargo = Some(Cargo { from: id, to: id, resource: crate::market::Resource::Parts, amount: 20.0, price: 0.0 });
    let mut arriving = 0;
    let mut lifted_while_arriving = false;
    let mut loaded = false;
    for _ in 0..120 {
        w.tick(&mut minds);
        if w.lorry_arriving(car) {
            arriving += 1;
            assert!(w.lorry_bay(car).is_some(), "it has its bay already");
            assert!(w.lorry_status(car).unwrap().contains("truck road"), "{:?}", w.lorry_status(car));
            lifted_while_arriving |= w.containers.boxes[bx].at != crate::containers::Where::Stored(id);
        }
        if w.containers.boxes.get(bx).is_some_and(|r| matches!(r.at, crate::containers::Where::Truck(c) if c == car)) {
            loaded = true;
            break;
        }
    }
    assert!(arriving >= crate::containers::QUAY_DRIVE_MINUTES as usize - 1, "it drove the road for {arriving} minutes");
    assert!(!lifted_while_arriving, "the carrier waited for it");
    assert!(loaded, "then the box went onto its chassis: {:?}", w.lorry_status(car));
    // An idle lorry of the port's own parks in a depot bay.
    let idle = w.spawn_box_lorry(id, id, id).expect("another lorry");
    for _ in 0..5 {
        w.tick(&mut minds);
    }
    assert!(w.lorry_park(idle).is_some(), "{:?}", w.lorry_status(idle));
    assert_eq!(w.parked_fleet(id), w.containers.depots[&id].parks.iter().flatten().count());
}

/// [sc-cross] A vessel's way under a road bridge is checked against its
/// air draft: a sailing yacht's mast does not fit under the 5.6 m a 7 m
/// deck leaves, a runabout does, and a way that does not pass under the
/// bridge is never stopped by it.
#[test]
fn low_bridges_stop_tall_vessels_only() {
    use crate::boats::BoatKind;
    let mut w = valley(3);
    let (p, flow, n, _) = river_spot(&w);
    w.add_road(&[p + n * 160.0, p - n * 160.0], 1, 1);
    let under = [p - flow * 60.0, p + flow * 60.0];
    assert!(under.iter().all(|q| w.landscape.is_water(*q)), "the test way is on the river");
    let (_, room) = w.low_bridge_on(&under, BoatKind::Sailboat.hull()).expect("the yacht's mast hits the deck");
    assert!((room - (BRIDGE_CLEARANCE - crate::bridges::BRIDGE_DECK_DEPTH)).abs() < 0.3, "room under the deck {room}");
    assert!(w.low_bridge_on(&under, BoatKind::Runabout.hull()).is_none(), "a runabout passes under");
    assert!(w.low_bridge_on(&under, crate::ports::ShipKind::Freighter.hull()).is_some(), "so does a freighter's mast not");
    let beside = [p + flow * 30.0, p + flow * 90.0];
    assert!(w.low_bridge_on(&beside, HullNeeds { air: 20.0, ..crate::ports::ShipKind::Freighter.hull() }).is_none(), "a way that stays off the bridge is never stopped by it");
}

/// [r42-transit] The locals on a pier come by the minute: three boats half an
/// hour apart carry as many as one after ninety minutes, those left behind
/// wait for the next.
#[test]
fn a_ferry_carries_who_comes_to_the_pier() {
    let (w, a, b) = two_terminals();
    let mut port = w.ports.port_of(a).unwrap().clone();
    let noon = 12 * 60;
    let half = w.pier_locals(&port, a, Some(b), noon, 30);
    let long = w.pier_locals(&port, a, Some(b), noon, 90);
    assert!(half > 0.0 && (3.0 * half - long).abs() < 1e-3, "{half} each half hour, {long} in ninety minutes");
    assert_eq!(w.pier_locals(&port, a, Some(b), noon, 600), long, "nobody waits on past their patience");
    assert!(w.pier_locals(&port, a, Some(b), 8 * 60, 30) > half, "more in the rush");
    port.left_behind = 40.0;
    assert_eq!(w.pier_locals(&port, a, Some(b), noon, 30), half + 40.0);
}

/// Two open ferry terminals, either side of a river: (world, one, the other).
fn two_terminals() -> (World, BuildingId, BuildingId) {
    let mut w = valley(3);
    w.economy.treasury = 500_000.0;
    let (p, flow, n, width) = river_spot(&w);
    let mut built = Vec::new();
    for (side, along) in [(1.0, 0.0), (-1.0, 120.0), (1.0, 260.0), (-1.0, -200.0)] {
        if let Ok(b) = w.place_port(PortKind::FerryTerminal, p + n * side * (width * 0.5 + 20.0) + flow * along) {
            built.push(b);
        }
        if built.len() == 2 {
            break;
        }
    }
    let [a, b] = built[..] else { panic!("two terminals on the river") };
    for p in w.ports.ports.values_mut() {
        (p.walk_connected, p.road_connected, p.site) = (true, true, false);
    }
    w.refresh_ferry_links();
    (w, a, b)
}

/// [r42-transit] Everyone living by a pier counts at one terminal, the
/// nearest, not at both ends of every crossing; and however many they are, no
/// more come than fill a boat every `FERRY_HEADWAY`.
#[test]
fn people_by_a_pier_count_once_and_fill_no_more_than_the_standard_boats() {
    let (mut w, a, b) = two_terminals();
    let noon = 12 * 60;
    let port = |w: &World, x: BuildingId| w.ports.port_of(x).unwrap().clone();
    let come = |w: &World, at: BuildingId, to: BuildingId| w.pier_locals(&port(w, at), at, Some(to), noon, 90);
    let (quiet_a, quiet_b) = (come(&w, a, b), come(&w, b, a));
    let settle = |w: &mut World, n: usize| {
        for i in 0..n {
            w.citizens.insert(Citizen::newcomer(format!("Neighbor {i}"), 100 + i as u64, 40, Some(a), None, Vec2::ZERO, 0));
        }
    };
    settle(&mut w, 240);
    assert!((come(&w, a, b) - quiet_a - 240.0 / 12.0 * 0.8).abs() < 0.01, "a twelfth of them, off the rush: {} and {quiet_a}", come(&w, a, b));
    assert_eq!(come(&w, b, a), quiet_b, "and not again across the river");
    settle(&mut w, 20_000);
    let full = come(&w, a, b);
    assert!(full <= crate::ports::FERRY_CAPACITY as f32, "{full} for one boat");
}

/// [r42-transit] The boats a terminal runs: two in its upkeep, more to keep
/// its headway on its longest run, a town off the map included; each one more
/// that sailed is paid for at midnight, and none that did not.
#[test]
fn a_ferry_terminal_runs_the_boats_its_headway_takes_and_pays_for_those_that_sailed() {
    use crate::timetable::{Kind, LineRef, Timetable};
    let (mut w, a, _) = two_terminals();
    let id = w.ports.ports.iter().find(|(_, p)| p.building == Some(a)).unwrap().0;
    let across = w.ports.links.iter().map(|l| l.metres).fold(0.0, f32::max) / w.config.metres_per_tick(crate::ports::FERRY_SPEED);
    assert!(!w.ports.ports[id].remote.is_empty());
    let run = w.ports.ports[id].longest_run;
    assert!(run > 2.0 * across + 100.0, "the run to the town off the map counts: {run:.0} minutes, {across:.0} across the river");
    w.set_line_timetable(LineRef::Ferry(a), Some(Timetable::flat(Kind::Ferry, 60))).unwrap();
    let want = ((run / 60.0).ceil() as usize).clamp(crate::ports::FERRIES_PER_TERMINAL, crate::ports::FERRY_FLEET_MAX);
    assert!(want > crate::ports::FERRIES_PER_TERMINAL && w.ferry_fleet(a) == want, "{} boats, {want} for a run of {run:.0} minutes", w.ferry_fleet(a));
    let paid = |w: &mut World| {
        let before = w.economy.treasury;
        w.daily_timetables();
        before - w.economy.treasury
    };
    assert_eq!(paid(&mut w), 0.0, "none of them sailed");
    w.ports.ports[id].boats_today = 4;
    assert_eq!(paid(&mut w), 2.0 * crate::world::timetables::FERRY_BOAT_PER_DAY);
    assert_eq!(paid(&mut w), 0.0, "counted afresh each day");
}

/// [r42-transit] Ferries keep the standard timetable, however many ride,
/// until the player asks for one that follows them: a pier takes one boat at
/// a time, and more boats from everywhere filled the busiest one's.
#[test]
fn a_ferry_terminal_keeps_its_timetable_until_the_player_changes_it() {
    use crate::timetable::{Kind, LineRef, Part, Preset, Timetable};
    let (mut w, a, _) = two_terminals();
    let id = w.ports.ports.iter().find(|(_, p)| p.building == Some(a)).unwrap().0;
    let line = LineRef::Ferry(a);
    let busy_day = |w: &mut World| {
        let t = &mut w.ports.ports[id].timeline;
        for h in 6..22 {
            for _ in 0..4 {
                t.sample(h, 0, 0);
            }
            t.board(h, 600, 0);
        }
        w.daily_timetables();
    };
    busy_day(&mut w);
    busy_day(&mut w);
    assert_eq!(w.line_schedule(line), Some((Timetable::flat(Kind::Ferry, crate::ports::FERRY_HEADWAY as u32), false)));
    w.set_line_preset(line, Preset::Riders).unwrap();
    busy_day(&mut w);
    let (t, own) = w.line_schedule(line).unwrap();
    assert!(own && t.follow && t.value(Part::Day) < crate::ports::FERRY_HEADWAY as u32, "{t:?}");
}

/// [r42-transit] Two terminals whose waters do not meet: each goes on sailing
/// out of town (after one run each their boats never sailed again).
#[test]
fn a_ferry_sails_on_when_the_other_terminal_is_on_another_water() {
    let mut w = valley(3);
    w.economy.treasury = 500_000.0;
    let (p, _, n, width) = river_spot(&w);
    let a = w.place_port(PortKind::FerryTerminal, p + n * (width * 0.5 + 20.0)).expect("a terminal on the river");
    let mine = w.ports.ports.iter().find(|(_, x)| x.building == Some(a)).unwrap().0;
    // Another one, no water between them (its berth stands on dry land).
    let mut other = w.ports.ports[mine].clone();
    other.berth = p + n * 900.0;
    other.remote.clear();
    other.building = w.buildings.keys().find(|b| *b != a).or(Some(a));
    w.ports.ports.insert(other);
    w.ports.ports[mine].site = false;
    assert!(!w.ports.ports[mine].remote.is_empty(), "it has a town to sail to");
    // Its next turn is for the other terminal in town.
    w.ports.ports[mine].sailings = 1;
    w.clock = SimClock::starting_at(1, 10, 0);
    w.ports.ports[mine].last_sailing = 0;
    let mut minds = IdleMind;
    for _ in 0..40 {
        w.tick(&mut minds);
    }
    assert!(w.ports.ports[mine].sailings > 1 && w.ports.ships.values().any(|s| s.port == a && s.remote.is_some()), "out of town instead: {} sailings", w.ports.ports[mine].sailings);
}

/// [r46-boats] The boats of a terminal look like its district, a line between
/// two like its first terminal's at both ends, a run off the map like its
/// own; the card's pick goes before the district's and is saved with the
/// dock.
#[test]
fn a_lines_boats_look_like_its_first_terminals_district_or_what_its_card_says() {
    use crate::livery::Livery;
    let (mut w, a, b) = two_terminals();
    let (ca, cb) = (w.ports.port_of(a).unwrap().center, w.ports.port_of(b).unwrap().center);
    let net = w.water_net();
    let line = net.lines.iter().find(|l| l.serves(a) && l.serves(b)).expect("a line across");
    let (first, other) = (line.from, if line.from == a { b } else { a });
    assert_eq!((w.ports.first_of(a, b), w.ports.first_of(b, a)), (first, first), "the line's first terminal, whichever end asks");
    let boat = |from: BuildingId, to: Option<BuildingId>| {
        Ship { kind: ShipKind::Ferry, path: vec![Vec2::ZERO, Vec2::X], berth_s: 1.0, s: 0.0, prev_s: 0.0, speed: 1.0, dwell: 0, port: from, to, cargo: Vec::new(), passengers: 0, docked: false, color: 0, remote: None, home: false, quay: None, boxes_in: 0, boxes_out: 0, cars: 0, riders: Vec::new(), home_quay: None, clear: Default::default() }
    };
    let (out, back, away) = (boat(first, Some(other)), boat(other, Some(first)), boat(other, None));
    assert_eq!(w.ship_livery(&out), Livery::Plain, "no district");
    // Kowloon on one bank, Empire on the other.
    let (cf, co) = if first == a { (ca, cb) } else { (cb, ca) };
    for (at, spec) in [(cf, crate::districts::ResidentialSpec::Kowloon), (co, crate::districts::ResidentialSpec::Empire)] {
        let id = w.create_district(None).unwrap();
        w.paint_district_circle(at, 30.0, id).unwrap();
        w.districts.get_mut(id).unwrap().residential = Some(spec);
    }
    let looks = |w: &World| [&out, &back, &away].map(|s| w.ship_livery(s));
    assert_eq!(looks(&w), [Livery::Kowloon, Livery::Kowloon, Livery::Empire]);
    assert_eq!((w.dock_livery(first), w.dock_livery(other)), (Livery::Kowloon, Livery::Empire));
    // The card: the other terminal's pick is for its own runs only.
    let saved = |w: &World| ron::to_string(&w.ports).unwrap();
    assert!(!saved(&w).contains("livery"), "nothing is saved until something is picked");
    assert_eq!(w.set_dock_livery(other, Some(Livery::Glass)), Ok(Livery::Glass));
    assert_eq!(looks(&w), [Livery::Kowloon, Livery::Kowloon, Livery::Glass]);
    assert_eq!(w.set_dock_livery(first, Some(Livery::Steam)), Ok(Livery::Steam));
    assert_eq!(looks(&w), [Livery::Steam, Livery::Steam, Livery::Glass]);
    let again: crate::ports::Ports = ron::from_str(&saved(&w)).unwrap();
    assert_eq!(again.port_of(first).unwrap().livery, Some(Livery::Steam));
    assert_eq!(w.set_dock_livery(first, None), Ok(Livery::Kowloon), "like the district again");
}

/// [r46-boats] A ferry is at a pier only while it lies still beside it: not
/// on its way back, though it has "docked" by then.
#[test]
fn a_ferry_is_at_a_pier_only_while_it_lies_there() {
    let (mut w, a, b) = two_terminals();
    w.clock = SimClock::starting_at(1, 10, 0);
    let mut minds = IdleMind;
    let (mut called, mut sailing_back) = (std::collections::BTreeSet::new(), 0);
    for _ in 0..360 {
        w.tick(&mut minds);
        for s in w.ports.ships.values() {
            let Some(at) = s.at_pier() else {
                sailing_back += (s.docked && s.to.is_some()) as u32;
                continue;
            };
            called.insert((at, s.docked));
            let [root, tip] = w.ports.port_of(at).unwrap().pier;
            let off = crate::geom::project_on_segment(s.drawn(1.0).0, root, tip).1.distance(s.drawn(1.0).0);
            assert!(s.s == s.prev_s && off < 25.0, "said to be at a pier {off:.0} m away");
        }
    }
    assert!([a, b].iter().all(|x| called.iter().any(|(y, _)| x == y)) && called.iter().any(|(_, docked)| *docked), "{called:?}");
    assert!(sailing_back > 0, "none seen on its way back");
}

/// [r46-tables] On a narrow river, too, a ferry lies at its place at either pier, and
/// goes over from the one to the other without a jump.
#[test]
fn a_ferry_lies_at_both_its_piers_on_a_narrow_river() {
    use crate::ports::Quay;
    for wide in [30.0f32, 55.0, 150.0, 400.0] {
        let quay = |x: f32, y: f32, out: f32| Quay { at: Vec2::new(x, y), dir: Vec2::new(0.0, out), lane: 20.0 };
        let (here, there) = (quay(8.0, 0.0, 1.0), quay(-8.0, wide, -1.0));
        let path = vec![Vec2::ZERO, Vec2::new(0.0, wide), Vec2::ZERO];
        let ship = Ship { kind: ShipKind::Ferry, berth_s: wide, path, s: 0.0, prev_s: 0.0, speed: 1.0, dwell: 0, port: Default::default(), to: None, cargo: Vec::new(), passengers: 0, docked: false, color: 0, remote: None, home: false, quay: Some(there), boxes_in: 0, boxes_out: 0, cars: 0, riders: Vec::new(), home_quay: Some(here), clear: Default::default() };
        for (s, q) in [(0.0, here), (wide, there), (2.0 * wide, here)] {
            let (at, dir) = ship.pose_at(s);
            assert!(at.distance(q.at) < 0.01 && dir.dot(q.dir) > 0.999, "{wide} m wide, at {s}: {at:?} {dir:?}, its place is {q:?}");
        }
        let mut last = ship.pose_at(0.0).0;
        for k in 0..=(8.0 * wide) as usize {
            let at = ship.pose_at(k as f32 * 0.25).0;
            assert!(at.distance(last) < 1.5, "{wide} m wide, {} m on its way: from {last:?} to {at:?}", k as f32 * 0.25);
            last = at;
        }
    }
}
