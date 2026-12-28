use super::*;

/// Top of a dropped curb at a crossing: just proud of the asphalt.
const KERB_LOW: f32 = KERB_H - KERB_DROP;

fn rich() -> LandValue {
    let mut lv = LandValue::new(600.0, 50.0);
    for v in &mut lv.values {
        *v = 0.9;
    }
    lv
}

fn draw(roads: &RoadNetwork, net: &LaneNetwork, heights: &[f32]) -> Geometry {
    draw_with(roads, net, heights, &[])
}

/// The same with heights between the nodes.
fn draw_with(roads: &RoadNetwork, net: &LaneNetwork, heights: &[f32], inner: &[Vec<(f32, f32)>]) -> Geometry {
    let lv = rich();
    let pal = Palette::default();
    generate_street(&StreetInput { roads, net, land_value: &lv, palette: &pal, seed: 4, heights, inner, layer: StreetLayer::All, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &nd_sim::walk::legacy_midblock_crossings(roads), floors: None })
}

/// Junctions of every shape: a crossroads of a wide and a narrow street,
/// a T, a Y with an acute and two obtuse corners, and a long block with
/// mid-block zebras and a footpath crossing.
fn junctions() -> (RoadNetwork, LaneNetwork) {
    let mut roads = RoadNetwork::default();
    // Crossroads at the origin; its x street runs on through a T at
    // (300, 0).
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(480.0, 0.0)], 2, 2);
    roads.add_polyline(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(300.0, -200.0), Vec2::new(300.0, 0.0)], 1, 1);
    // A Y at (-300, 0): two arms 60 degrees apart.
    let a = 150f32.to_radians();
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(-300.0, 0.0) + Vec2::from_angle(a) * 200.0], 1, 1);
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(-300.0, 0.0) + Vec2::from_angle(-a) * 200.0], 1, 1);
    // A footpath over the crossroads' long y street.
    roads.add_polyline_kind(&[Vec2::new(-80.0, 120.0), Vec2::new(80.0, 120.0)], 1, 1, RoadKind::Path);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    (roads, net)
}

/// Upward faces of the street's ground-level surfaces, as triangles in
/// the plane with a bounding box each.
fn ground_tris(g: &Geometry) -> Vec<([Vec2; 3], Vec2, Vec2)> {
    let mut out = Vec::new();
    for s in [Asphalt, Paving, Concrete, Tactile, WornAsphalt, WornPaving, WornConcrete] {
        let m = g.get(s);
        for t in m.indices.chunks(3) {
            let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            if n.length() < 1e-9 || n.normalize().y.abs() < 0.5 || p.iter().any(|q| q.y > 0.5) {
                continue;
            }
            let q = p.map(|v| Vec2::new(v.x, v.z));
            out.push((q, q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2])));
        }
    }
    out
}

fn covered(tris: &[([Vec2; 3], Vec2, Vec2)], p: Vec2) -> bool {
    tris.iter().any(|(t, lo, hi)| {
        if p.x < lo.x - 1e-4 || p.y < lo.y - 1e-4 || p.x > hi.x + 1e-4 || p.y > hi.y + 1e-4 {
            return false;
        }
        let s = |a: Vec2, b: Vec2| (b - a).perp_dot(p - a);
        let (d0, d1, d2) = (s(t[0], t[1]), s(t[1], t[2]), s(t[2], t[0]));
        let e = 1e-4;
        (d0 >= -e && d1 >= -e && d2 >= -e) || (d0 <= e && d1 <= e && d2 <= e)
    })
}

/// A ramp carried on from a highway's start keeps its own width, and
/// the joint narrows over a taper instead of stepping: asphalt reaches
/// out past the ramp's edge just beside the joint, not further on.
#[test]
fn a_lane_drop_at_a_joint_tapers() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(0.0, 0.0), Vec2::new(200.0, 0.0), Vec2::new(400.0, 0.0)], 4, 0);
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::new(-150.0, 0.0), Vec2::new(0.0, 0.0)], 1, 0);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let g = draw(&roads, &net, &[]);
    let m = g.get(Asphalt);
    let tris: Vec<([Vec2; 3], Vec2, Vec2)> = m
        .indices
        .chunks(3)
        .map(|t| {
            let q = [t[0], t[1], t[2]].map(|i| Vec2::new(m.positions[i as usize][0], m.positions[i as usize][2]));
            (q, q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]))
        })
        .collect();
    let ramp_hw = nd_sim::roads::WaySpec::street(1, 0).widths().carriageway;
    let highway_hw = nd_sim::roads::WaySpec::street(4, 0).widths().carriageway;
    let beside = (ramp_hw + highway_hw) * 0.5;
    assert!(covered(&tris, Vec2::new(-2.0, beside)) && covered(&tris, Vec2::new(-2.0, -beside)), "the joint widens out to the highway");
    assert!(!covered(&tris, Vec2::new(-100.0, beside)), "the ramp further on keeps its width");
    // The highway itself is drawn its full width right up to the joint.
    assert!(covered(&tris, Vec2::new(2.0, highway_hw - 0.5)));
}

/// Paint in the lanes of both legs of a bend at `tip`: which way they go from it,
/// and how wide they are to either side.
fn paint_in_both(g: &Geometry, tip: Vec2, legs: [(Vec2, f32); 2]) -> Vec<Vec2> {
    let m = g.get(Paint);
    let middle = |t: &[u32]| t.iter().map(|&i| Vec2::new(m.positions[i as usize][0], m.positions[i as usize][2])).sum::<Vec2>() / 3.0;
    let lanes = |p: Vec2, (way, half): (Vec2, f32)| p.dot(way) > 0.0 && p.perp_dot(way).abs() < half - nd_sim::roads::SHOULDER * 0.5 + 0.12;
    m.indices.chunks_exact(3).map(middle).filter(|p| legs.iter().all(|l| lanes(*p - tip, *l))).collect()
}

/// [r46-tables] A ramp that turns back sharply right where it leaves a highway: its
/// asphalt goes all the way into the bend's inner corner, and its edge lines end
/// where they meet.
#[test]
fn a_ramp_that_turns_back_beside_its_highway_is_whole() {
    for (turn, len) in [(100f32, 41.5f32), (124.5, 41.5), (140.0, 46.0)] {
        for out in [true, false] {
            let d = Vec2::from_angle(-15.4f32.to_radians());
            let (tip, on) = (d * len, Vec2::from_angle((180.0 - 15.4 + 180.0 - turn).to_radians()));
            let mut roads = RoadNetwork::default();
            roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::ZERO, Vec2::new(300.0, 0.0)], 3, 0);
            let (f, b) = if out { (1, 0) } else { (0, 1) };
            roads.add_polyline(&[Vec2::ZERO, tip, tip + on * 81.0], f, b);
            let node = roads.node_near(Vec2::ZERO, 0.5).expect("the join");
            assert!(gore_lines(&roads, node, gore_ramp(&roads, node).expect("a ramp")).is_some(), "it leaves the highway before it turns");
            let mut net = LaneNetwork::default();
            net.rebuild(&roads);
            let g = draw(&roads, &net, &[]);
            let hw = nd_sim::roads::WaySpec::street(1, 0).widths().carriageway;
            let tris = flat_tris(&g, &ROAD);
            // On the middle line of the bend's inside, out to where the edges meet.
            let mid = (on - d).normalize();
            let corner = hw / on.perp_dot(mid).abs();
            let bare: Vec<Vec2> = (1..20).map(|k| tip + mid * (corner - 0.1) * k as f32 / 20.0).filter(|p| !covered(&tris, *p)).collect();
            assert!(bare.is_empty(), "a turn of {turn}: no asphalt at {}", some(&bare));
            // (A ramp has no line but those along its edges: they meet.)
            let meet = tip + mid * (corner - (nd_sim::roads::SHOULDER * 0.5) / on.perp_dot(mid).abs());
            let astray: Vec<Vec2> = paint_in_both(&g, tip, [(-d, hw), (on, hw)]).into_iter().filter(|p| p.distance(meet) > 0.6).collect();
            assert!(astray.is_empty(), "a turn of {turn}: an edge line in the lanes at {}", some(&astray));
        }
    }
}

/// [r46-tables] Where two streets of different widths meet in a hairpin the lines
/// along their inner edges end where they meet, not in each other's lanes.
#[test]
fn edge_lines_meet_at_the_inner_corner_of_a_hairpin() {
    for turn in [75f32, 100.0, 141.0] {
        let (tip, from) = (Vec2::ZERO, -Vec2::from_angle(turn.to_radians()));
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[from * 90.0, tip], 2, 2);
        roads.add_polyline(&[tip, Vec2::X * 90.0], 1, 1);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let g = draw(&roads, &net, &[]);
        let hw = [(2u8, 2u8), (1, 1)].map(|(f, b)| nd_sim::roads::WaySpec::street(f, b).widths().carriageway);
        // (The middle lines and those between lanes go on to the node, and a turn
        // arrow lies across: a line's triangle has all its corners on the line.)
        let line = |t: &[Vec2; 3], way: Vec2, half: f32| t.iter().all(|p| ((*p - tip).perp_dot(way).abs() - half + nd_sim::roads::SHOULDER * 0.5).abs() < 0.12);
        let off = |t: &[Vec2; 3], way: Vec2, half: f32| {
            let p = (t[0] + t[1] + t[2]) / 3.0 - tip;
            p.dot(way) > 0.0 && p.perp_dot(way).abs() < half - nd_sim::roads::SHOULDER * 0.5 - 0.3
        };
        let lost = |t: &[Vec2; 3]| line(t, from, hw[0]) && off(t, Vec2::X, hw[1]) || line(t, Vec2::X, hw[1]) && off(t, from, hw[0]);
        let astray: Vec<Vec2> = flat_tris(&g, &[Paint]).iter().filter(|(t, ..)| lost(t)).map(|(t, ..)| t[0]).collect();
        assert!(astray.is_empty(), "at {turn} degrees an edge line in the other's lanes at {}", some(&astray));
    }
}

/// How many places these are, and the first few.
fn some(places: &[Vec2]) -> String {
    format!("{} {:?}", places.len(), &places[..places.len().min(4)])
}

/// What a road is laid with, and what a sidewalk and its curb are.
const ROAD: [Surface; 2] = [Asphalt, WornAsphalt];
const WALK: [Surface; 5] = [Paving, Concrete, Tactile, WornPaving, WornConcrete];

/// The triangles of `g` that lie flat in `surfaces`, seen from above.
fn flat_tris(g: &Geometry, surfaces: &[Surface]) -> Vec<([Vec2; 3], Vec2, Vec2)> {
    let corners = |s: Surface| {
        let m = g.get(s);
        m.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]))).collect::<Vec<_>>()
    };
    let flat = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero().y.abs() > 0.5;
    surfaces.iter().flat_map(|&s| corners(s)).filter(flat).map(|t| t.map(|p| Vec2::new(p.x, p.z))).map(|q| (q, q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]))).collect()
}

/// [r45-crew] Where a street bends and goes on wider or narrower, the lanes of
/// both are asphalt as far as the joint and no sidewalk stands on them, and
/// between lanes and sidewalk no ground shows. The curbs ran on to where their
/// lines cross: 16 m off at an avenue's bend of 30 degrees.
#[test]
fn a_street_that_widens_at_a_bend_keeps_its_lanes_and_its_sidewalk() {
    let mut wrong = Vec::new();
    for (narrow, wide) in [(1u8, 2u8), (2, 4), (1, 4)] {
        for turn in [-55.0f32, -30.0, -12.0, -4.0, 0.0, 3.0, 8.0, 26.0, 50.0] {
            for side_street in [false, true] {
                let mut roads = RoadNetwork::default();
                let on = Vec2::from_angle(turn.to_radians());
                roads.add_polyline(&[Vec2::new(-90.0, 0.0), Vec2::ZERO], narrow, narrow);
                roads.add_polyline(&[Vec2::ZERO, on * 90.0], wide, wide);
                if side_street {
                    // (On the far side of its mouth the street still goes on.)
                    roads.add_polyline(&[Vec2::ZERO, Vec2::new(4.0, -80.0)], 1, 1);
                }
                let mut net = LaneNetwork::default();
                net.rebuild(&roads);
                let g = draw(&roads, &net, &[]);
                let (road, walk) = (flat_tris(&g, &ROAD), flat_tris(&g, &WALK));
                let hw = [narrow, wide].map(|n| nd_sim::roads::WaySpec::street(n, n).widths().carriageway);
                let (mut open, mut over, mut bare) = (Vec::new(), Vec::new(), Vec::new());
                for (d, hw) in [(-Vec2::X, hw[0]), (on, hw[1])] {
                    for k in 0..180 {
                        for j in -40..=40 {
                            let (s, v) = (k as f32 * 0.2 + 0.1, j as f32 / 40.0 * (hw + SIDEWALK - 0.3));
                            // (Only the side without the side street, there.)
                            let p = d * s + d.perp() * v;
                            // (Each street as far as the line that halves the bend.)
                            if (side_street && p.y < hw.min(4.0)) || p.dot(on + Vec2::X) * d.dot(on + Vec2::X) < 0.0 {
                                continue;
                            }
                            let [on_road, on_walk] = [&road, &walk].map(|t| covered(t, p));
                            // A lane is asphalt, its last hand's width the gutter's.
                            if v.abs() < hw - 0.6 {
                                open.extend((!on_road).then_some(p));
                                // (A round curb takes a corner off the outer lane.)
                                over.extend((on_walk && v.abs() < hw - 1.8).then_some(p));
                            }
                            bare.extend((!on_road && !on_walk).then_some(p));
                        }
                    }
                }
                if open.len() + over.len() + bare.len() > 0 {
                    let [open, over, bare] = [open, over, bare].map(|v| some(&v));
                    wrong.push(format!("{narrow} to {wide} lanes a way, {turn} degrees{}: open {open}, under the sidewalk {over}, bare {bare}", if side_street { ", a side street" } else { "" }));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// [r45-crew] Where a road for cars only goes on as a street of as many lanes,
/// its sidewalks begin: both were drawn like whichever was laid first.
#[test]
fn a_highway_that_goes_on_as_a_street_gets_sidewalks_there() {
    let mut wrong = Vec::new();
    for (street_first, bend) in [(false, 0.0f32), (true, 0.0), (false, 25.0), (true, -40.0)] {
        let mut roads = RoadNetwork::default();
        let on = Vec2::from_angle(bend.to_radians());
        let parts = [(Some(true), [-Vec2::X * 200.0, Vec2::ZERO]), (None, [Vec2::ZERO, on * 200.0])];
        for k in if street_first { [1, 0] } else { [0, 1] } {
            roads.add_polyline_use(&parts[k].1, &[], 2, 2, RoadKind::Street, parts[k].0);
        }
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let g = draw(&roads, &net, &[]);
        let (road, walk) = (flat_tris(&g, &ROAD), flat_tris(&g, &[Paving, WornPaving]));
        let hw = nd_sim::roads::WaySpec::street(2, 2).widths().carriageway;
        let (mut none, mut stray, mut open) = (Vec::new(), Vec::new(), Vec::new());
        for k in 0..340 {
            for side in [-1.0f32, 1.0] {
                // (Past the bend's own corner.)
                let s = 12.0 + k as f32 * 0.5;
                let beside = |d: Vec2, off: f32| d * s + d.perp() * side * off;
                none.extend(Some(beside(on, hw + 1.6)).filter(|p| !covered(&walk, *p)));
                stray.extend(Some(beside(-Vec2::X, hw + 1.6)).filter(|p| covered(&walk, *p)));
                open.extend([on, -Vec2::X].map(|d| beside(d, hw * 0.5)).into_iter().filter(|p| !covered(&road, *p)));
            }
        }
        if none.len() + stray.len() + open.len() > 0 {
            wrong.push(format!("bend {bend}, the street first: {street_first}: no sidewalk at {}, one beside the highway at {}, open lanes {}", some(&none), some(&stray), some(&open)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// [r45-crew] The sidewalks of a street go around the corners into a road for
/// cars only and end there. Only a ramp (`Segment::ramp`) had such corners: by
/// any other link the ground was bare from the junction to where the street's
/// own sidewalk began.
#[test]
fn a_sidewalk_rounds_onto_a_road_for_cars_only() {
    let mut wrong = Vec::new();
    for degrees in [35.0f32, 50.0, 70.0, 90.0, 115.0, 140.0] {
        for (lanes, link) in [(1u8, (1u8, 0u8)), (2, (1, 0)), (2, (0, 1)), (2, (2, 2))] {
            let mut roads = RoadNetwork::default();
            roads.add_polyline(&[Vec2::new(-150.0, 0.0), Vec2::ZERO, Vec2::new(150.0, 0.0)], lanes, lanes);
            roads.add_polyline_use(&[Vec2::ZERO, Vec2::from_angle(degrees.to_radians()) * 150.0], &[], link.0, link.1, RoadKind::Street, Some(true));
            let mut net = LaneNetwork::default();
            net.rebuild(&roads);
            let g = draw(&roads, &net, &[]);
            let (road, walk) = (flat_tris(&g, &ROAD), flat_tris(&g, &WALK));
            let hw = nd_sim::roads::WaySpec::street(lanes, lanes).widths().carriageway;
            let at = |x: f32, off: f32| Vec2::new(x, hw + off);
            let line = || (-400..400).flat_map(|k| [0.4, SIDEWALK * 0.5, SIDEWALK - 0.3].map(|off| at(k as f32 * 0.1, off)));
            let bare: Vec<Vec2> = line().filter(|p| !covered(&road, *p) && !covered(&walk, *p)).collect();
            if !bare.is_empty() {
                plan(&g, &format!("rounds_{degrees}_{lanes}_{}{}", link.0, link.1), bare[bare.len() / 2], 8.0);
                wrong.push(format!("{degrees} degrees, {lanes} lanes a way, a link of {link:?}: bare {}", some(&bare)));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A traffic circle of `radius` with an older street across it (cut away inside)
/// and the newer `streets`, which join it wherever they cross it.
fn circle_with(radius: f32, lanes: u8, streets: &[([Vec2; 2], u8)]) -> (RoadNetwork, LaneNetwork) {
    use nd_sim::plan::{Gesture, GestureId, Plan};
    let mut plan = Plan::default();
    let road = |points: [Vec2; 2], n: u8| Gesture::Road { points: points.to_vec(), lanes_fwd: n, lanes_bwd: n, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None };
    plan.gestures.insert(GestureId(1), road([Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1));
    plan.gestures.insert(GestureId(2), Gesture::Roundabout { center: Vec2::ZERO, radius, lanes, level: 0.0 });
    for (k, (points, n)) in streets.iter().enumerate() {
        plan.gestures.insert(GestureId(3 + k as u64), road(*points, *n));
    }
    let (built, rings) = plan.built_roads();
    let mut roads = RoadNetwork::default();
    roads.rings = rings;
    for (_, pts, f, b, k) in built {
        roads.add_polyline_kind(&pts, f, b, k);
    }
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    (roads, net)
}

/// [r45-crew] A street that joins a traffic circle from its middle has an open
/// mouth there with a corner on each side, like one from outside: the sidewalk
/// around the inside of a circle ran straight across its lanes, and so did its
/// cobbles. Around the outside the sidewalk goes on past
/// where the circle's own pieces meet, with no slit.
#[test]
fn a_street_from_the_middle_of_a_circle_has_an_open_mouth() {
    let mut wrong = Vec::new();
    for (radius, lanes, turn, n) in [(70.0f32, 2u8, 90.0f32, 1u8), (70.0, 2, 60.0, 2), (52.0, 1, 90.0, 1), (100.0, 3, 45.0, 1), (32.0, 2, 90.0, 1), (24.0, 1, 60.0, 1)] {
        let d = Vec2::from_angle(turn.to_radians());
        // (From the middle out and on, and from the middle to the circle alone.)
        let (roads, net) = circle_with(radius, lanes, &[([Vec2::ZERO, d * 250.0], n), ([d * -8.0, d * -radius], n)]);
        let ring = roads.rings[0];
        let g = draw(&roads, &net, &[]);
        let (road, walk) = (flat_tris(&g, &ROAD), flat_tris(&g, &WALK));
        let inner = ring.radius - ring.half_width();
        let hw = nd_sim::roads::WaySpec::street(n, n).widths().carriageway;
        let (mut on, mut bare) = (Vec::new(), Vec::new());
        for out in [d, -d] {
            let joins = roads.nodes.iter().enumerate().map(|(i, node)| (NodeId(i as u32), node)).any(|(n, node)| {
                node.pos.distance(out * ring.radius) < 1.0 && roads.ring_of_node(n).is_some() && roads.streets_at(n).any(|s| roads.away_dir(s, n).dot(out) < -0.9)
            });
            assert!(joins, "radius {radius}: a street from the middle joins the circle at {out:?}");
            for k in 0..60 {
                for x in -30..=30 {
                    let p = out * (inner - 0.2 - k as f32 * 0.25) + out.perp() * (x as f32 / 30.0) * (hw + SIDEWALK - 0.1);
                    // (Its island stands in the middle of it.)
                    let across = p.perp_dot(out).abs();
                    if across > 1.2 && across < hw - 0.3 {
                        on.extend(Some(p).filter(|p| covered(&walk, *p)));
                    }
                    bare.extend(Some(p).filter(|p| !covered(&road, *p) && !covered(&walk, *p)));
                }
            }
        }
        // Behind both curbs all the way around, but across the streets.
        let clear = |p: Vec2| {
            roads.alive_segments().any(|(sid, s)| {
                let (a, b) = roads.segment_points(sid);
                roads.ring_of_segment(sid).is_none() && nd_sim::roads::project_on_segment(p, a, b).1.distance(p) < s.half_width() + 1.0
            })
        };
        for r in [ring.radius + ring.half_width() + 1.6, inner - 1.6] {
            bare.extend((0..3600).map(|k| Vec2::from_angle(k as f32 * 0.1f32.to_radians()) * r).filter(|p| !clear(*p) && !covered(&walk, *p) && !covered(&road, *p)));
        }
        if on.len() + bare.len() > 0 {
            for (k, p) in on.first().into_iter().chain(bare.first()).enumerate() {
                plan(&g, &format!("circle_{radius}_{lanes}_{turn}_{k}"), *p, 16.0);
            }
            wrong.push(format!("radius {radius}, {lanes} lanes, a street of {n} a way at {turn} degrees: sidewalk on its lanes {}, bare {}", some(&on), some(&bare)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// [r45-crew] A short street that leaves a highway at a sharp angle and never
/// gets clear of it before its own next bend lays no sidewalk on the highway's
/// lanes: four exits in Hong Kong had one across them.
#[test]
fn a_short_exit_lays_no_sidewalk_on_the_highway() {
    let mut wrong = Vec::new();
    for degrees in [12.0f32, 16.0, 22.0, 30.0] {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-250.0, 0.0), Vec2::ZERO, Vec2::new(250.0, 0.0)], 3, 0);
        let d = Vec2::from_angle(degrees.to_radians());
        let bend = d * 41.7;
        roads.add_polyline_use(&[Vec2::ZERO, bend, bend + Vec2::from_angle((degrees + 25.0).to_radians()) * 120.0], &[], 2, 0, RoadKind::Street, Some(false));
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let g = draw(&roads, &net, &[]);
        let walk = flat_tris(&g, &WALK);
        let highway = roads.alive_segments().find(|(_, s)| s.lanes_fwd == 3).expect("the highway").1;
        assert!(highway.is_highway(), "the wide road is a highway");
        let lanes = highway.widths().lanes - 0.2;
        let on: Vec<Vec2> = (0..300).flat_map(|k| (-20..=20).map(move |y| Vec2::new(k as f32 * 0.4, y as f32 / 20.0 * lanes))).filter(|p| covered(&walk, *p)).collect();
        // Beyond the bend, clear of the highway, it has both.
        let past = |side: f32| {
            let e = Vec2::from_angle((degrees + 25.0).to_radians());
            bend + e * 90.0 + e.perp() * side * (nd_sim::roads::WaySpec::street(2, 0).widths().carriageway + 1.6)
        };
        let none: Vec<Vec2> = [past(-1.0), past(1.0)].into_iter().filter(|p| !covered(&walk, *p)).collect();
        if on.len() + none.len() > 0 {
            plan(&g, &format!("exit_{degrees}"), Vec2::new(40.0, 10.0), 45.0);
            wrong.push(format!("{degrees} degrees: sidewalk on the highway's lanes {}, none beside the street further on {}", some(&on), some(&none)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// [r45-crew] The barrier beside a road for cars only stands clear of the
/// street that leaves the same junction next to it, and is there beyond: in
/// Hong Kong one ran from a tunnel right across the mouth of the street 18
/// degrees off.
#[test]
fn a_barrier_stops_where_the_street_beside_it_begins() {
    let mut wrong = Vec::new();
    for degrees in [-30.0f32, -18.0, -12.0, 12.0, 18.0, 30.0, 90.0] {
        let mut roads = RoadNetwork::default();
        roads.add_polyline_use(&[Vec2::ZERO, Vec2::new(-200.0, 0.0)], &[], 2, 2, RoadKind::Street, Some(true));
        roads.add_polyline(&[Vec2::ZERO, Vec2::from_angle(degrees.to_radians()) * -200.0], 1, 1);
        roads.add_polyline(&[Vec2::ZERO, Vec2::new(150.0, 0.0)], 2, 2);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let g = draw(&roads, &net, &[]);
        let tops = [Concrete, WornConcrete].iter().flat_map(|s| g.get(*s).positions.iter()).filter(|p| (p[1] - 0.8).abs() < 1e-3).map(|p| Vec2::new(p[0], p[2])).collect::<Vec<_>>();
        let lanes = |p: Vec2| {
            roads.alive_segments().any(|(sid, s)| {
                let (a, b) = roads.segment_points(sid);
                nd_sim::roads::project_on_segment(p, a, b).1.distance(p) < s.widths().lanes - 0.2
            })
        };
        let on: Vec<Vec2> = tops.iter().copied().filter(|p| lanes(*p)).collect();
        let hw = nd_sim::roads::WaySpec::street(2, 2).widths().carriageway;
        let gone: Vec<Vec2> = [-1.0f32, 1.0].map(|side| Vec2::new(-150.0, side * hw)).into_iter().filter(|p| !tops.iter().any(|t| t.distance(*p) < 2.0)).collect();
        if on.len() + gone.len() > 0 {
            wrong.push(format!("{degrees} degrees: on the lanes {}, no barrier by {}", some(&on), some(&gone)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// [r45-crew] On a short link between two junctions both sidewalks go on, but
/// where a side street opens. A link shorter than twice a junction's radius had
/// none.
#[test]
fn a_short_link_between_two_junctions_keeps_its_sidewalks() {
    let mut wrong = Vec::new();
    // (Side streets on opposite sides, or both across.)
    for (link, across) in [11.7f32, 14.0, 18.0, 24.0].into_iter().flat_map(|l| [(l, false), (l, true)]) {
        let mut roads = RoadNetwork::default();
        let far = if across { 100.0 } else { 0.0 };
        roads.add_polyline(&[Vec2::new(0.0, -120.0), Vec2::ZERO, Vec2::new(0.0, link), Vec2::new(0.0, link + 120.0)], 2, 2);
        for (y, [a, b]) in [(0.0, [-100.0, far]), (link, [-far, 100.0])] {
            let mut line = [a, 0.0, b].map(|x| Vec2::new(x, y)).to_vec();
            line.dedup();
            roads.add_polyline(&line, 1, 1);
        }
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let g = draw(&roads, &net, &[]);
        let (road, walk) = (flat_tris(&g, &ROAD), flat_tris(&g, &WALK));
        let [hw, side] = [2u8, 1].map(|n| nd_sim::roads::WaySpec::street(n, n).widths().carriageway);
        let (mut bare, mut cut) = (Vec::new(), Vec::new());
        // (A side street, its corner's round and its crosswalk's landing.)
        let mouth = side + 6.5;
        for (x, y0) in [(-1.0f32, 0.0f32), (1.0, link)] {
            for k in 0..600 {
                for off in [0.4, SIDEWALK * 0.5, SIDEWALK - 0.3] {
                    let y = -30.0 + k as f32 * 0.1 + if x < 0.0 { 0.0 } else { link };
                    let p = Vec2::new(x * (hw + off), y);
                    bare.extend((!covered(&road, p) && !covered(&walk, p)).then_some(p));
                    let beside = (y - y0).abs() > mouth && (!across || (y - (link - y0)).abs() > mouth);
                    cut.extend((beside && !covered(&walk, p)).then_some(p));
                }
            }
        }
        if bare.len() + cut.len() > 0 {
            wrong.push(format!("a link of {link} m{}: bare {}, without a sidewalk {}", if across { ", crossroads" } else { "" }, some(&bare), some(&cut)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// [r45-crew] Behind the tip of a fork, however sharp, there is sidewalk, and
/// neither street's lies on the other's lanes: below 58 degrees the tip is
/// rounded tighter than a curb's ribbon is deep, the ribbon folded over itself
/// there and was not drawn, and past it each sidewalk began in its full width.
/// So too where a third street makes the block a small `triangle`.
#[test]
fn the_tip_of_a_sharp_fork_is_paved() {
    const THIRD: f32 = 64.0;
    let mut wrong = Vec::new();
    for degrees in [14.0f32, 18.0, 23.0, 28.0, 34.0, 42.0, 55.0, 70.0] {
        for (main, side, triangle) in [(1u8, 1u8, false), (2, 1, false), (2, 2, false), (1, 1, true), (2, 1, true)] {
            if triangle && !(20.0..50.0).contains(&degrees) {
                continue;
            }
            let mut roads = RoadNetwork::default();
            let on = Vec2::from_angle(degrees.to_radians());
            let [low, high] = [Vec2::new(THIRD, 0.0), on * (THIRD / on.x)];
            roads.add_polyline(&[Vec2::new(-120.0, 0.0), Vec2::ZERO, low, Vec2::new(150.0, 0.0)], main, main);
            roads.add_polyline(&[Vec2::ZERO, high, on * 150.0], side, side);
            if triangle {
                roads.add_polyline(&[low - Vec2::Y * 60.0, low, high, high + Vec2::Y * 60.0], 1, 1);
            }
            let mut net = LaneNetwork::default();
            net.rebuild(&roads);
            let g = draw(&roads, &net, &[]);
            let (road, walk) = (flat_tris(&g, &ROAD), flat_tris(&g, &WALK));
            let [ha, hb] = [main, side].map(|n| nd_sim::roads::WaySpec::street(n, n).widths().carriageway);
            let (mut over, mut bare) = (Vec::new(), Vec::new());
            for (i, j) in (4..360).flat_map(|i| (0..240).map(move |j| (i, j))) {
                let p = Vec2::new(i as f32, j as f32) * 0.25 + 0.01;
                if triangle && p.x > THIRD - 16.0 {
                    continue;
                }
                // How far across each street, and behind the curb lines of both.
                let (u, v) = (p.y, -on.perp_dot(p));
                let behind = (u - ha).min(v - hb);
                let lane = u.abs() < ha - 0.6 || v.abs() < hb - 0.6;
                if (behind < 0.05 || behind > SIDEWALK - 0.3) && !lane {
                    continue;
                }
                let on_walk = covered(&walk, p);
                over.extend((lane && on_walk).then_some(p));
                bare.extend((!on_walk && !covered(&road, p)).then_some(p));
            }
            // (One lone place may fall into the hair between two pieces.)
            let bare: Vec<Vec2> = bare.iter().filter(|p| bare.iter().any(|q| (0.1..0.4).contains(&p.distance(*q)))).copied().collect();
            if over.len() + bare.len() > 0 {
                let what = if triangle { ", a triangle" } else { "" };
                wrong.push(format!("{degrees} degrees, {main} and {side} lanes a way{what}: sidewalk on the lanes {}, bare {}", some(&over), some(&bare)));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Round every junction, everything within the arms' pavements out to
/// 25 m from the centre is road, kerb or paving: the terrain used to
/// show in each corner between one pavement's end, the pad and the
/// next pavement.
#[test]
fn junction_corners_leave_no_bare_ground() {
    let (roads, net) = junctions();
    let g = draw(&roads, &net, &[]);
    let tris = ground_tris(&g);
    let mut checked = 0;
    for (i, node) in roads.nodes.iter().enumerate() {
        let arms: Vec<(Vec2, f32)> = node
            .segments
            .iter()
            .filter(|&&s| roads.segment(s).alive && roads.segment(s).is_street())
            .map(|&s| {
                let (a, b) = roads.segment_points(s);
                let seg = roads.segment(s);
                ((if seg.a.0 as usize == i { b - a } else { a - b }).normalize(), seg.half_width())
            })
            .collect();
        if arms.len() < 3 {
            continue;
        }
        let mut bare = Vec::new();
        for gx in -60..=60 {
            for gy in -60..=60 {
                let off = Vec2::new(gx as f32, gy as f32) * 0.4;
                let p = node.pos + off;
                let inside = arms.iter().any(|&(d, hw)| {
                    let s = off.dot(d);
                    s >= 0.0 && s <= 22.0 && off.perp_dot(d).abs() <= hw + SIDEWALK - 0.05
                });
                if !inside {
                    continue;
                }
                checked += 1;
                if !covered(&tris, p) {
                    bare.push(p);
                }
            }
        }
        assert!(bare.is_empty(), "junction at {:?}: {} bare points, e.g. {:?}", node.pos, bare.len(), &bare[..bare.len().min(6)]);
    }
    assert!(checked > 3000, "{checked} points checked");
    // The corners are rounded: at the crossroads no kerb stands at the
    // sharp corner where the kerb lines meet, and the asphalt reaches it.
    let wide = nd_sim::roads::WaySpec::street(2, 2).widths().carriageway;
    let narrow = nd_sim::roads::WaySpec::street(1, 1).widths().carriageway;
    let tip = Vec2::new(narrow, wide);
    let kerb_near_tip = g.get(Concrete).positions.iter().any(|p| Vec2::new(p[0], p[2]).distance(tip) < 0.6);
    assert!(!kerb_near_tip, "the crossroads' corner is rounded off");
    assert!(g.get(Asphalt).positions.iter().any(|p| Vec2::new(p[0], p[2]).distance(tip) < 1e-3), "asphalt out to the old corner");
}

/// [r45-pads] Around the outside of a fork, where two arms stand more than half
/// a turn apart, the asphalt reaches the curb: it ran straight from arm to arm
/// inside it. Level, and with the arms climbing and falling away.
#[test]
fn the_outside_of_a_fork_is_paved_to_its_curb() {
    for degrees in [&[0.0f32, 95.0, 170.0][..], &[0.0, 50.0, 110.0], &[92.0, 59.0, 8.0, -52.0], &[10.0, 100.0, 172.0]] {
        let mut roads = RoadNetwork::default();
        for d in degrees {
            roads.add_polyline(&[Vec2::ZERO, Vec2::from_angle(d.to_radians()) * 120.0], 1, 1);
        }
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let here = (0..roads.nodes.len()).find(|&i| roads.nodes[i].pos.length() < 0.1).expect("the fork");
        let corners = junction_corners(&roads, &net, &build_runs(&roads));
        let outside: Vec<&Corner> = corners.by_node.get(&(here as u32)).into_iter().flatten().filter(|c| c.turn > 0.0).collect();
        assert_eq!(outside.len(), 1, "one side of {degrees:?} wraps around");
        let climbing: Vec<f32> = (0..roads.nodes.len()).map(|i| if i == here { 10.0 } else if i % 2 == 0 { 16.0 } else { 5.0 }).collect();
        for heights in [&[][..], &climbing] {
            let g = draw(&roads, &net, heights);
            let m = g.get(Asphalt);
            // Asphalt at `p`, at its height.
            let asphalt = |p: Vec2| {
                m.indices.chunks(3).filter_map(|t| {
                    let v = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                    let q = v.map(|v| Vec2::new(v.x, v.z));
                    let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
                    let w = [(q[1] - p).perp_dot(q[2] - p) / area, (q[2] - p).perp_dot(q[0] - p) / area, (q[0] - p).perp_dot(q[1] - p) / area];
                    (area.abs() > 1e-4 && w.iter().all(|w| *w >= -1e-3)).then(|| w[0] * v[0].y + w[1] * v[1].y + w[2] * v[2].y)
                }).fold(f32::MIN, f32::max)
            };
            for w in outside[0].kerb.windows(2) {
                for k in 0..=6 {
                    let curb = w[0].lerp(w[1], k as f32 / 6.0);
                    for t in [0.3, 0.6, 0.85, 0.97] {
                        assert!(asphalt(curb * t) > f32::MIN, "{degrees:?}, heights {heights:?}: no asphalt at {:?}, {t} of the way to the curb", curb * t);
                    }
                    // Its edge lies at the foot of the curb.
                    let foot = g.get(Concrete).positions.iter().filter(|p| Vec2::new(p[0], p[2]).distance(w[0]) < 0.02).map(|p| p[1]).fold(f32::MAX, f32::min);
                    let edge = asphalt(w[0] * 0.999);
                    assert!((foot - edge).abs() < 0.35, "{degrees:?}, heights {heights:?}: the asphalt at {edge}, the curb's foot at {foot}");
                }
            }
        }
    }
}

/// [r45-crew] A street that bends within a junction, a few meters from its
/// middle, is paved all the way around the bend: its asphalt began past it, the
/// junction's went straight on, and a wedge of lawn lay between the two.
#[test]
fn a_bend_within_a_junction_is_paved() {
    let (mut bent, mut bare) = (0, Vec::new());
    for first in [6.0f32, 6.8, 7.8] {
        for turn in [-55.0f32, -36.0, -15.0, 12.0, 36.0, 60.0] {
            for leaves in [90.0f32, 70.0, 115.0] {
                let mut roads = RoadNetwork::default();
                roads.add_polyline(&[Vec2::new(-120.0, 0.0), Vec2::ZERO, Vec2::new(120.0, 0.0)], 2, 2);
                let (d, e) = (Vec2::from_angle(leaves.to_radians()), Vec2::from_angle((leaves + turn).to_radians()));
                let way = [Vec2::ZERO, d * first, d * first + e * 100.0];
                roads.add_polyline(&way, 1, 1);
                let mut net = LaneNetwork::default();
                net.rebuild(&roads);
                let n = (0..roads.nodes.len()).find(|&i| roads.nodes[i].pos.length() < 0.1).expect("the junction");
                let arms = mouths(&roads, &net, NodeId(n as u32));
                bent += arms.iter().filter(|m| !m.bends.is_empty()).count();
                let g = draw(&roads, &net, &[]);
                let m = g.get(Asphalt);
                let tris: Vec<([Vec2; 3], Vec2, Vec2)> = m
                    .indices
                    .chunks(3)
                    .map(|t| {
                        let q = [t[0], t[1], t[2]].map(|i| Vec2::new(m.positions[i as usize][0], m.positions[i as usize][2]));
                        (q, q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]))
                    })
                    .collect();
                let hw = nd_sim::roads::WaySpec::street(1, 1).widths().carriageway - 0.12;
                let line = Polyline::new(&way);
                for k in 0..100 {
                    let at = k as f32 * 0.25;
                    let (p, along) = line.at(at);
                    let gaps: Vec<i32> = (-8..=8).filter(|s| !covered(&tris, p + along.perp() * hw * *s as f32 / 8.0)).collect();
                    if !gaps.is_empty() {
                        bare.push(format!("{first} m, then {turn} degrees, leaving at {leaves}: no asphalt {at} m along at {p}, eighths {gaps:?}"));
                    }
                }
            }
        }
    }
    assert!(bare.is_empty(), "{} places:\n{}", bare.len(), bare[..bare.len().min(40)].join("\n"));
    assert!(bent > 30, "{bent} arms bend before their mouth");
}

/// [r45-crew] Not a check: where the lanes of saved cities have nothing under
/// them, seen from above: `ND_SAVES="a.ron;b.ron" cargo test -p nd_procgen
/// bare_lanes_of_saved_cities -- --ignored --nocapture`.
#[test]
#[ignore]
fn bare_lanes_of_saved_cities() {
    const CELL: f32 = 4.0;
    let cell = |p: Vec2| ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32);
    for path in std::env::var("ND_SAVES").unwrap_or_default().split(';').filter(|s| !s.is_empty()) {
        let w = nd_sim::World::read_save(path).expect("load");
        let (roads, net, pal) = (&w.roads, &w.traffic.net, Palette::default());
        let heights: &[f32] = if w.relief { &w.road_z } else { &[] };
        let inner: &[Vec<(f32, f32)>] = if w.relief { &w.road_inner } else { &[] };
        let g = generate_street(&StreetInput { roads, net, land_value: &w.land_value, palette: &pal, seed: w.config.seed, heights, inner, layer: StreetLayer::All, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &w.midblock_zebras(), floors: None });
        let mut near: HashMap<(i32, i32), Vec<[Vec2; 3]>> = HashMap::new();
        for s in Surface::ALL.into_iter().filter(|s| !matches!(s, Foliage | Leaves | Bark | Glow | Paint)) {
            let m = g.get(s);
            for t in m.indices.chunks_exact(3) {
                let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                let n = (p[1] - p[0]).cross(p[2] - p[0]);
                if n.length() < 1e-9 || n.y.abs() < 0.5 * n.length() {
                    continue;
                }
                let q = p.map(|v| Vec2::new(v.x, v.z));
                let (lo, hi) = (cell(q[0].min(q[1]).min(q[2])), cell(q[0].max(q[1]).max(q[2])));
                for x in lo.0..=hi.0 {
                    for y in lo.1..=hi.1 {
                        near.entry((x, y)).or_default().push(q);
                    }
                }
            }
        }
        let over = |p: Vec2| near.get(&cell(p)).is_some_and(|v| v.iter().any(|t| crate::mesh::point_in_tri(p, t[0], t[1], t[2])));
        // Every meter of lane, but for a hand's width at the curbs (and a
        // highway's shoulders, which its bends are drawn short of).
        let (mut bare, mut slits, mut looked): (Vec<(Vec2, f32)>, Vec<(Vec2, f32)>, f32) = (Vec::new(), Vec::new(), 0.0);
        for sid in (0..roads.segments.len() as u32).map(SegmentId) {
            let s = roads.segment(sid);
            if !s.alive || !s.is_street() || roads.ring_of_segment(sid).is_some() {
                continue;
            }
            let (a, b) = roads.segment_points(sid);
            let (len, hw) = (a.distance(b), s.half_width() - if s.is_motorway() { 1.0 } else { 0.25 });
            let (d, n) = ((b - a) / len.max(0.01), (len / 0.5).ceil() as usize);
            for k in 0..n {
                for j in -4..=4 {
                    let p = a + d * (k as f32 + 0.5) * (len / n as f32) + d.perp() * hw * j as f32 / 4.0;
                    let area = len / n as f32 * hw / 4.0;
                    looked += area;
                    if !over(p) {
                        bare.push((p, area));
                    }
                }
            }
        }
        // And the sidewalks beside them, in steps of a hand's width.
        for sid in (0..roads.segments.len() as u32).map(SegmentId) {
            let s = roads.segment(sid);
            if !s.alive || !s.is_street() || s.is_motorway() || s.tunnel || s.ramp || s.ring || s.is_track() {
                continue;
            }
            let (a, b) = roads.segment_points(sid);
            let len = a.distance(b);
            let d = (b - a) / len.max(0.01);
            for k in 0..(len / 0.1) as usize {
                for off in [0.5, SIDEWALK * 0.5, SIDEWALK - 0.3].into_iter().flat_map(|o| [-o - s.half_width(), o + s.half_width()]) {
                    let p = a + d * (k as f32 + 0.5) * 0.1 + d.perp() * off;
                    if !over(p) {
                        slits.push((p, 0.1 * SIDEWALK / 3.0));
                    }
                }
            }
        }
        built_beside_tapers(&w, path);
        for (what, bare) in [("lanes", bare), ("sidewalks", slits)] {
        // Put together what lies within a meter and a half.
        let (mut bare, mut places): (_, Vec<(Vec2, f32, Vec2, Vec2)>) = (bare, Vec::new());
        while let Some(first) = bare.pop() {
            let mut group = vec![first];
            let mut k = 0;
            while k < group.len() {
                let at = group[k].0;
                let (close, rest): (Vec<_>, Vec<_>) = bare.drain(..).partition(|b| b.0.distance(at) < 1.5);
                bare = rest;
                group.extend(close);
                k += 1;
            }
            let area: f32 = group.iter().map(|g| g.1).sum();
            let (lo, hi) = group.iter().fold((Vec2::MAX, Vec2::MIN), |(l, h), g| (l.min(g.0), h.max(g.0)));
            places.push((group.iter().map(|g| g.0 * g.1).sum::<Vec2>() / area, area, lo, hi));
        }
        places.sort_by(|a, b| b.1.total_cmp(&a.1));
        let name = std::path::Path::new(path).file_stem().unwrap_or_default().to_string_lossy().to_string();
        println!("== {name}, {what}: {} places, {:.1} m2 bare of {:.0} m2 of lanes", places.len(), places.iter().map(|p| p.1).sum::<f32>(), looked);
        for (p, area, lo, hi) in places.iter().take(40) {
            let n = (0..roads.nodes.len() as u32).map(NodeId).filter(|n| roads.node(*n).segments.iter().any(|s| roads.segment(*s).alive && roads.segment(*s).is_street())).min_by(|a, b| roads.node(*a).pos.distance(*p).total_cmp(&roads.node(*b).pos.distance(*p))).unwrap();
            // (The nearest junction with a pad, or else the node.)
            let pad = (0..roads.nodes.len() as u32).map(NodeId).filter(|n| pad_node(roads, *n) && roads.node(*n).pos.distance(*p) < 40.0).min_by(|a, b| roads.node(*a).pos.distance(*p).total_cmp(&roads.node(*b).pos.distance(*p)));
            let arms = pad.map(|n| {
                let here = roads.node(n).pos;
                let arms: Vec<String> = mouths(roads, net, n)
                    .iter()
                    .map(|m| {
                        let s = roads.segment(m.seg);
                        format!("{:.0}deg len {:.1} hw {:.1} at {:.1} want {:.1}{}{}", m.dir.y.atan2(m.dir.x).to_degrees(), s_len(roads, m.seg), m.hw, m.at, m.want, if !m.bends.is_empty() { " bent" } else { "" }, if s.ramp { " ramp" } else if m.ring.is_some() { " ring" } else { "" })
                    })
                    .collect();
                format!("junction {} {:.1} m off: {}", n.0, here.distance(*p), arms.join("; "))
            });
            println!("  ({:.1},{:.1}) {area:.2} m2, {:.1} by {:.1} m; {}", p.x, p.y, hi.x - lo.x, hi.y - lo.y, pad_or(n, arms));
        }
        }
    }
}

/// [r45-crew] Not a check: the streets of a saved city as they are drawn, from
/// above, one picture a place, in the folder `ND_PLAN` (`plan_<n>.ppm`; up is
/// -y, green is bare): `ND_SAVES="a.ron" ND_AT="x,y,radius;..."`.
#[test]
#[ignore]
fn plans_of_a_saved_citys_streets() {
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    let w = nd_sim::World::read_save(var("ND_SAVES").split(';').next().expect("a save")).expect("load");
    let pal = Palette::default();
    let (heights, inner): (&[f32], &[Vec<(f32, f32)>]) = if w.relief { (&w.road_z, &w.road_inner) } else { (&[], &[]) };
    let g = generate_street(&StreetInput { roads: &w.roads, net: &w.traffic.net, land_value: &w.land_value, palette: &pal, seed: w.config.seed, heights, inner, layer: StreetLayer::All, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &w.midblock_zebras(), floors: None });
    for (k, spot) in var("ND_AT").split(';').filter(|s| !s.is_empty()).enumerate() {
        let v: Vec<f32> = spot.split(',').map(|n| n.trim().parse().expect("x,y,radius")).collect();
        plan(&g, &format!("plan_{k}"), Vec2::new(v[0], v[1]), v[2]);
    }
}

/// A plan of `g` seen from above, `radius` meters around `at`, written to the
/// folder `ND_PLAN` as `<name>.ppm` if that is set: up is -y, green is bare. A
/// test that finds something wrong draws it.
fn plan(g: &Geometry, name: &str, at: Vec2, radius: f32) {
    const N: usize = 720;
    let Ok(folder) = std::env::var("ND_PLAN") else { return };
    let scale = N as f32 / (2.0 * radius);
    let (mut img, mut top) = (vec![[96u8, 132, 70]; N * N], vec![f32::MIN; N * N]);
    for s in Surface::ALL.into_iter().filter(|s| !matches!(s, Foliage | Leaves | Bark)) {
        let color = match s {
            Asphalt | WornAsphalt => [52, 52, 58],
            Paving | WornPaving => [196, 186, 170],
            Concrete | WornConcrete => [150, 160, 176],
            Tactile => [240, 200, 40],
            Paint | Glow => [250, 250, 250],
            _ => [170, 90, 170],
        };
        let m = g.get(s);
        for t in m.indices.chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            let q = p.map(|v| (Vec2::new(v.x, v.z) - at) * scale + N as f32 * 0.5);
            let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
            let (lo, hi) = (q[0].min(q[1]).min(q[2]).max(Vec2::ZERO), q[0].max(q[1]).max(q[2]).min(Vec2::splat(N as f32 - 1.0)));
            if area.abs() < 1e-3 || lo.x > hi.x || lo.y > hi.y {
                continue;
            }
            // (Walls and such: thin lines, a little darker.)
            let shade = if (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero().y.abs() > 0.5 { 1.0 } else { 0.7 };
            for (x, y) in (lo.x as usize..=hi.x as usize).flat_map(|x| (lo.y as usize..=hi.y as usize).map(move |y| (x, y))) {
                let c = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let b = [(1, 2), (2, 0), (0, 1)].map(|(i, j)| (q[j] - q[i]).perp_dot(c - q[i]) / area);
                let z = b[0] * p[0].y + b[1] * p[1].y + b[2] * p[2].y;
                if b.iter().all(|v| *v >= 0.0) && z > top[y * N + x] {
                    top[y * N + x] = z;
                    img[y * N + x] = color.map(|v: i32| (v as f32 * shade) as u8);
                }
            }
        }
    }
    let mut out = format!("P6 {N} {N} 255\n").into_bytes();
    out.extend(img.iter().flatten());
    std::fs::write(std::path::Path::new(&folder).join(format!("{name}.ppm")), out).expect("write the plan");
}

/// Not a check: the lots and buildings that stand where the curb of a wider
/// street comes in along a narrower one (`nd_sim::walk::curb_taper`).
fn built_beside_tapers(w: &nd_sim::World, path: &str) {
    let roads = &w.roads;
    let (rules, pal) = (crate::buildings::BuildingRules::default(), Palette::default());
    let (mut joints, mut lots, mut found) = (0, 0, Vec::new());
    for n in (0..roads.nodes.len() as u32).map(NodeId) {
        let arms: Vec<SegmentId> = roads.node(n).segments.iter().copied().filter(|&s| roads.segment(s).alive).collect();
        let [a, b] = arms[..] else { continue };
        let (narrow, wide) = if roads.segment(a).half_width() < roads.segment(b).half_width() { (a, b) } else { (b, a) };
        let [hn, hw] = [narrow, wide].map(|s| roads.segment(s).half_width());
        let (tn, tw) = (roads.away_dir(narrow, n), roads.away_dir(wide, n));
        if hw - hn <= 0.5 || tn.dot(tw) >= -0.5 || [a, b].iter().any(|&s| !roads.segment(s).is_street() || roads.segment(s).fronts_nothing()) {
            continue;
        }
        joints += 1;
        let (here, long) = (roads.node(n).pos, nd_sim::walk::curb_taper(hw - hn));
        for side in [-1.0f32, 1.0] {
            // On the road, and on the sidewalk beside it.
            let mut on: Vec<(Vec2, bool)> = Vec::new();
            for i in 0..(long / 0.5) as usize {
                let s = i as f32 * 0.5 + 0.25;
                let curb = hn + (hw - hn) * (1.0 - s / long);
                let mut v = hn + SIDEWALK + 0.3;
                while v < curb + SIDEWALK - 0.3 {
                    on.push((here + tn * s + tn.perp() * side * v, v < curb));
                    v += 0.5;
                }
            }
            for (id, lot) in w.lots.iter().filter(|(_, l)| l.center.distance(here) < 90.0) {
                let on: Vec<(Vec2, bool)> = on.iter().copied().filter(|(p, _)| nd_sim::geom::point_in_polygon(*p, &lot.polygon)).collect();
                if on.is_empty() {
                    continue;
                }
                lots += 1;
                let Some(b) = lot.building.and_then(|b| w.buildings.get(b)) else { continue };
                let extras = crate::buildings::Extras { powered: 1.0, park: lot.park.as_ref(), ..Default::default() };
                let g = crate::buildings::generate_building(lot, b.land_use, b.floors, b.tier, b.condition, b.seed, &rules, &pal, &extras);
                let mut roofs = Vec::new();
                for (_, m) in g.iter() {
                    for t in m.indices.chunks_exact(3) {
                        let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                        if p.iter().all(|p| p.y > 2.5) {
                            roofs.push(p.map(|p| Vec2::new(p.x, p.z)));
                        }
                    }
                }
                let hit: Vec<bool> = on.iter().filter(|(p, _)| roofs.iter().any(|t| crate::mesh::point_in_tri(*p, t[0], t[1], t[2]))).map(|p| p.1).collect();
                if !hit.is_empty() {
                    found.push(format!("({:.1},{:.1}) node {} {hn} to {hw} m: {:?}, {} of {} points under it, {} on the road", lot.center.x, lot.center.y, n.0, id, hit.len(), on.len(), hit.iter().filter(|r| **r).count()));
                }
            }
        }
    }
    let name = std::path::Path::new(path).file_stem().unwrap_or_default().to_string_lossy().to_string();
    println!("== {name}, tapers: {joints} joints of two widths, {lots} lots reach into the sidewalk there, {} buildings stand on it", found.len());
    found.iter().take(12).for_each(|f| println!("  {f}"));
}

fn s_len(roads: &RoadNetwork, s: SegmentId) -> f32 {
    let (a, b) = roads.segment_points(s);
    a.distance(b)
}

fn pad_or(n: NodeId, arms: Option<String>) -> String {
    arms.unwrap_or_else(|| format!("node {}, no junction near", n.0))
}

/// The crosswalk ends in `g` that meet no kerb; panics where a kerb is
/// met but not dropped, stands full height across the crosswalk, or has
/// no tactile pad behind it.
fn crosswalk_ends_without_kerb(roads: &RoadNetwork, g: &Geometry) -> Vec<(Vec2, f32)> {
    let cuts = crossing_cuts(roads, &nd_sim::walk::legacy_midblock_crossings(roads));
    let all: Vec<(u32, Cut)> = cuts.iter().flat_map(|(s, v)| v.iter().map(move |c| (*s, *c))).collect();
    let kerb = g.get(Concrete);
    let pads = g.get(Tactile);
    let mut no_kerb = Vec::new();
    for (sid, c) in &all {
        let hw = roads.segment(SegmentId(*sid)).half_width();
        for side in [-1.0f32, 1.0] {
            // (u along the street, v out from its centre line on this side)
            let local = |p: &[f32; 3]| {
                let q = Vec2::new(p[0], p[2]) - c.mid;
                (q.dot(c.along), -q.perp_dot(c.along) * side)
            };
            if !kerb.positions.iter().map(local).any(|(u, v)| u.abs() <= c.half + 0.01 && v > hw - 0.1 && v < hw + 2.0) {
                no_kerb.push((c.mid, side));
                continue;
            }
            let low = kerb.positions.iter().filter(|p| (p[1] - KERB_LOW).abs() < 0.004).map(local).filter(|&(u, v)| u.abs() <= c.half + 0.01 && v > hw - 0.1 && v < hw + 2.0).count();
            assert!(low >= 2, "crosswalk at {:?} (side {side}): no dropped kerb", c.mid);
            let high = kerb.positions.iter().filter(|p| (p[1] - KERB_H).abs() < 0.004).map(local).find(|&(u, v)| u.abs() < c.half - 0.05 && v > hw - 0.1 && v < hw + 0.4);
            assert!(high.is_none(), "crosswalk at {:?} (side {side}): a full-height kerb across it at {high:?}", c.mid);
            // (Behind a curb on a curve its corners farther in stand a little farther apart.)
            let pad = pads.positions.iter().map(local).filter(|&(u, v)| u.abs() <= c.half + 0.35 && v > hw && v < hw + 3.0).count();
            assert!(pad >= 4, "crosswalk at {:?} (side {side}): no tactile pad", c.mid);
        }
    }
    no_kerb
}

/// Every crosswalk end meets a dropped kerb with a tactile pad behind
/// it, and nowhere across the crosswalk does the kerb stand full height.
#[test]
fn every_crosswalk_end_gets_a_kerb_drop_and_a_tactile_pad() {
    let (roads, net) = junctions();
    let g = draw(&roads, &net, &[]);
    let cuts = crossing_cuts(&roads, &nd_sim::walk::legacy_midblock_crossings(&roads));
    let all: Vec<(u32, Cut)> = cuts.iter().flat_map(|(s, v)| v.iter().map(move |c| (*s, *c))).collect();
    let kinds = (
        all.iter().filter(|(_, c)| c.half == nd_sim::walk::CROSSWALK_HALF).count(),
        all.iter().filter(|(_, c)| c.half == 1.3).count(),
    );
    assert!(kinds.0 >= 10 && kinds.1 >= 2, "junction, mid-block and path crossings: {kinds:?}");
    assert!(!nd_sim::walk::legacy_midblock_crossings(&roads).is_empty(), "the long block has a mid-block zebra");
    let no_kerb = crosswalk_ends_without_kerb(&roads, &g);
    assert!(no_kerb.is_empty(), "crosswalk ends that meet no kerb: {no_kerb:?}");
    // The pads lie low, on the landing behind the dropped kerb.
    assert!(g.get(Tactile).positions.iter().all(|p| p[1] < KERB_LOW + 0.01));
}

/// [review] A Y of three narrow streets, two of them 60 degrees apart:
/// the crosswalks either side of the sharp corner used to end on the
/// asphalt where the two arms run together, short of where their kerb
/// lines even meet, so the corner got no curb cut. They are set out to
/// the rounded kerb now (`nd_sim::walk::crosswalk_setback`).
#[test]
fn a_sharp_corner_gets_its_curb_cuts() {
    for deg in [60f32, 50.0, 70.0] {
        let mut roads = RoadNetwork::default();
        let a = (180.0 - deg * 0.5).to_radians();
        roads.add_polyline(&[Vec2::ZERO, Vec2::new(120.0, 0.0)], 1, 1);
        roads.add_polyline(&[Vec2::ZERO, Vec2::from_angle(a) * 120.0], 1, 1);
        roads.add_polyline(&[Vec2::ZERO, Vec2::from_angle(-a) * 120.0], 1, 1);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let g = draw(&roads, &net, &[]);
        assert_eq!(crossing_cuts(&roads, &nd_sim::walk::legacy_midblock_crossings(&roads)).values().map(Vec::len).sum::<usize>(), 3, "three crosswalks");
        let no_kerb = crosswalk_ends_without_kerb(&roads, &g);
        assert!(no_kerb.is_empty(), "{deg} degrees: crosswalk ends that meet no kerb: {no_kerb:?}");
    }
}

/// [r47-cross] At a junction with lights a stop line lies across the lanes that come in, over
/// all of them and nothing beside them, just before the place where they end. On a one-way
/// street half of it lay on the sidewalk; on a highway laid in short pieces, whose lanes end
/// far out where a street comes in at a narrow angle, it lay across the middle of the junction.
#[test]
fn a_stop_line_lies_across_the_lanes_that_end_there() {
    let mut cases = Vec::new();
    for (fwd, bwd) in [(1u8, 0u8), (2, 0), (1, 1), (2, 1), (2, 2), (3, 3)] {
        for deg in [90.0f32, 55.0] {
            let mut roads = RoadNetwork::default();
            roads.add_polyline(&[Vec2::new(-150.0, 0.0), Vec2::new(150.0, 0.0)], 2, 2);
            let d = Vec2::from_angle(deg.to_radians()) * 150.0;
            roads.add_polyline(&[-d, d], fwd, bwd);
            cases.push((format!("{fwd}+{bwd} lanes at {deg} degrees"), roads));
        }
    }
    for deg in [90.0f32, 60.0, 35.0] {
        let mut roads = RoadNetwork::default();
        let bent = |k: i32| Vec2::new(k as f32 * 7.0, (k as f32 * 7.0).powi(2) * 0.002);
        roads.add_polyline(&(-20..=20).map(bent).collect::<Vec<_>>(), 4, 4);
        roads.add_polyline(&[Vec2::ZERO, Vec2::from_angle(deg.to_radians()) * 150.0], 2, 2);
        for s in roads.segments.iter_mut().filter(|s| s.lanes_fwd == 4) {
            s.tunnel = true;
        }
        cases.push((format!("a tunnel of 4+4 lanes, a street in at {deg} degrees"), roads));
    }
    let (mut lanes, mut wrong) = (0, Vec::new());
    for (what, roads) in &cases {
        let mut net = LaneNetwork::default();
        net.rebuild(roads);
        let g = draw(roads, &net, &[]);
        // The stop lines, from end to end: strips 0.4 m wide.
        let m = g.get(Paint);
        let mut lines: Vec<(Vec2, Vec2, usize)> = Vec::new();
        for q in m.indices.chunks_exact(6) {
            let mut v = q.to_vec();
            v.sort();
            v.dedup();
            let p: Vec<Vec2> = v.iter().map(|&i| m.positions[i as usize]).filter(|p| (p[1] - (MARK_Y + 0.002)).abs() < 3e-4).map(|p| Vec2::new(p[0], p[2])).collect();
            let near: Vec<Vec2> = (0..p.len()).flat_map(|i| (0..i).map(move |k| (i, k))).filter(|&(i, k)| (p[i].distance(p[k]) - 0.4).abs() < 0.01).map(|(i, k)| (p[i] + p[k]) * 0.5).collect();
            if let ([_, _, _, _], [a, b]) = (&p[..], &near[..]) {
                lines.push((*a, *b, 0));
            }
        }
        for lane in net.lanes.iter().filter(|l| !l.is_connector()) {
            let Some(it) = net.node_intersection.get(lane.end_node.0 as usize).and_then(|&k| net.intersections.get(k)) else { continue };
            if !it.signalized || it.approaches < 3 {
                continue;
            }
            let from = lane.point_at((lane.length - 5.0).max(0.0)).0;
            let mut hit = 0;
            for l in lines.iter_mut().filter(|l| nd_sim::geom::segment_intersection_closed(from, lane.end(), l.0, l.1, 1e-3).is_some()) {
                (hit, l.2) = (hit + 1, l.2 + 1);
            }
            lanes += 1;
            if hit != 1 {
                wrong.push(format!("{what}: {hit} stop lines before the end of the lane at {}", lane.end()));
            }
        }
        for (a, b, over) in &lines {
            if (a.distance(*b) - *over as f32 * LANE_WIDTH).abs() > 0.05 {
                wrong.push(format!("{what}: a stop line {:.1} m long at {} lies before {over} lanes", a.distance(*b), (*a + *b) * 0.5));
            }
        }
    }
    assert!(wrong.is_empty(), "{} places:\n{}", wrong.len(), wrong.join("\n"));
    assert!(lanes > 80, "{lanes} lanes looked at");
}

/// [r47-cross] The crosswalk over a street that comes in on a curve is painted across the
/// street as it runs, its curbs drop there, and no paint lies beside the asphalt. (It went
/// straight on from the junction: in Washington one was painted 33 m out, beside the street.)
/// The street is paved around every bend before it, and whoever walks around a corner keeps to
/// the sidewalk that is drawn there.
#[test]
fn a_crosswalk_on_a_curve_is_painted_on_the_street() {
    let mut lit = 0;
    for (lanes, (deg, way, turns)) in (1..=3u8).flat_map(|l| [(90f32, 1.0f32, 3usize), (90.0, -1.0, 3), (60.0, 1.0, 4), (35.0, 1.0, 5)].map(|c| (l, c))) {
        let what = format!("{lanes} lanes, at {deg} degrees, {turns} turns to {way}");
        let roads = nd_sim::testkit::curved_arm(lanes, deg, way, turns);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let g = draw(&roads, &net, &[]);
        let no_kerb = crosswalk_ends_without_kerb(&roads, &g);
        assert!(no_kerb.is_empty(), "{what}: crosswalk ends that meet no kerb: {no_kerb:?}");
        let paint: Vec<Vec2> = g.get(Paint).positions.iter().map(|p| Vec2::new(p[0], p[2])).collect();
        let node = roads.node_near(Vec2::ZERO, 0.5).expect("the junction");
        for arm in roads.streets_at(node) {
            let (c, hw) = (nd_sim::walk::crosswalk_place(&roads, node, arm), roads.segment(arm).half_width());
            let bars = paint.iter().filter(|p| (**p - c.mid).dot(c.away).abs() < 1.21 && (**p - c.mid).perp_dot(c.away).abs() < hw).count();
            assert!(bars >= 4 * (2.0 * hw - 4.0) as usize, "{what}: no crosswalk painted at {}", c.mid);
        }
        for p in &paint {
            let off = |s: SegmentId| {
                let (a, b) = roads.segment_points(s);
                nd_sim::roads::project_on_segment(*p, a, b).1.distance(*p) - roads.segment(s).half_width()
            };
            let off = roads.alive_segments().map(|(s, _)| off(s)).fold(f32::MAX, f32::min);
            assert!(off < 0.05, "{what}: paint at {p}, {off:.1} m beside the asphalt");
        }
        let road = flat_tris(&g, &ROAD);
        for arm in roads.streets_at(node) {
            let (middle, hw) = (nd_sim::walk::arm_line(&roads, node, arm), roads.segment(arm).half_width() - 0.12);
            let line = Polyline::new(&middle);
            for (at, k) in (0..120).flat_map(|at| (-8..=8).map(move |k| (at as f32 * 0.25, k as f32 / 8.0))) {
                let (p, along) = line.at(at);
                let p = p + along.perp() * hw * k;
                // (A wide street that leaves at a slant reaches past the avenue's far curb at its
                // very start: that side is the avenue's.)
                if line.at(12.0).0.y > 1.0 && p.y < 0.0 {
                    continue;
                }
                assert!(covered(&road, p), "{what}: no asphalt at {p}, {at} m out");
            }
        }
        let off = off_the_sidewalk(&roads, &g, 60.0);
        assert!(off.is_empty(), "{what}: people walk where no sidewalk is: {}", some(&off));
        // The lights over its lanes hang over the street, and every pole stands on the
        // sidewalk beside the crosswalk it serves.
        for post in signal_posts(&roads, &net) {
            let p = Vec2::new(post.lamp.x, post.lamp.z);
            assert!(roads.on_asphalt(p), "{what}: a light at {p} hangs beside the street");
        }
        for (pole, near) in ped_signal_posts(&roads, &net).iter().map(|p| (p.pole, p.crosswalk)).chain(priority_signs(&roads, &net).iter().map(|s| (s.pole, s.line_mid))) {
            let hw = LANE_WIDTH * lanes.max(2) as f32 + SHOULDER;
            lit += 1;
            assert!(!roads.on_asphalt(pole) && pole.distance(near) < hw + 3.0, "{what}: a pole at {pole} for {near}");
        }
    }
    assert!(lit >= 24, "{lit} poles seen");
}

/// Where whoever walks within `reach` of the origin, and is not crossing a street, has no
/// sidewalk drawn in `g` under them or a step beside them.
fn off_the_sidewalk(roads: &RoadNetwork, g: &Geometry, reach: f32) -> Vec<Vec2> {
    let walk = flat_tris(g, &WALK);
    let on = |p: Vec2| covered(&walk, p) || [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y].iter().any(|v| covered(&walk, p + *v * 0.4));
    let ways = nd_sim::walk::WalkGraph::build(roads, &Default::default(), &rich(), 1, &[]);
    let mut off = Vec::new();
    for (i, n) in ways.nodes.iter().enumerate().filter(|(_, n)| n.pos.length() < reach) {
        for e in ways.adj[i].iter().filter(|e| e.cross == nd_sim::walk::NO_CROSSING) {
            let to = ways.nodes[e.to as usize].pos;
            off.extend((0..=40).map(|k| n.pos.lerp(to, k as f32 / 40.0)).filter(|p| !on(*p)));
        }
    }
    off
}

/// [r47-cross] Around every corner people keep to the sidewalk drawn there: around the outside of
/// a wide one, where one of the streets is wider than the other, where one of them bends just at
/// the junction's edge or short of its crosswalk; and along a traffic circle past a street that
/// leaves it at a slant. (They cut across the lanes, and at Washington's circles they stood out
/// on the road between the circle and each such exit.)
#[test]
fn people_keep_to_the_sidewalk_around_every_corner() {
    // Each street: lanes a way, the way it leaves by and how it goes on turning, degrees, over
    // how many bends, and how far apart those are.
    type Arm = (u8, f32, f32, usize, f32);
    let corners: [&[Arm]; 6] = [
        &[(2, -110.0, 0.0, 0, 0.0), (1, -65.0, 0.0, 0, 0.0), (3, -2.0, 0.0, 0, 0.0), (1, 34.0, 0.0, 0, 0.0)],
        &[(2, 142.0, 0.0, 0, 0.0), (3, -111.0, 0.0, 0, 0.0), (1, -73.0, 0.0, 0, 0.0)],
        &[(3, 119.0, -5.0, 4, 6.8), (3, -178.0, -7.5, 2, 8.9), (3, -102.0, -13.0, 3, 8.8)],
        &[(3, 26.0, 0.0, 0, 0.0), (1, 93.0, 13.5, 6, 9.3), (2, 138.0, 14.5, 4, 6.84)],
        &[(1, -90.0, -11.2, 5, 7.0), (1, -41.0, -14.3, 3, 9.6), (1, 7.0, 11.7, 4, 9.7)],
        &[(1, 143.0, 13.7, 3, 6.7), (3, -132.0, 13.9, 5, 6.5), (1, -46.0, 0.0, 0, 0.0), (3, -9.0, 11.5, 4, 8.3)],
    ];
    let mut wrong = Vec::new();
    let mut look = |what: String, roads: &RoadNetwork, net: &LaneNetwork, reach: f32| {
        let g = draw(roads, net, &[]);
        let off = off_the_sidewalk(roads, &g, reach);
        if !off.is_empty() {
            plan(&g, &format!("corner_{what}"), off[off.len() / 2], 24.0);
            wrong.push(format!("{what}: {}", some(&off)));
        }
    };
    for (k, arms) in corners.into_iter().enumerate() {
        let mut roads = RoadNetwork::default();
        for &(lanes, deg, turn, bends, piece) in arms {
            let mut line = vec![Vec2::ZERO];
            for t in 0..=bends {
                let d = Vec2::from_angle((deg + turn * t as f32).to_radians());
                line.push(line[t] + d * if t == bends { 130.0 } else { piece });
            }
            roads.add_polyline(&line, lanes, lanes);
        }
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        look(format!("{k}"), &roads, &net, 60.0);
    }
    for (radius, lanes, off, n) in [(48.0f32, 2u8, 30.0f32, 1u8), (60.0, 2, 45.0, 2), (36.0, 1, 26.0, 1), (90.0, 2, 78.0, 1)] {
        let (roads, net) = circle_with(radius, lanes, &[([Vec2::new(off, -250.0), Vec2::new(off, 250.0)], n)]);
        look(format!("circle_{radius}_{lanes}_{off}_{n}"), &roads, &net, radius + 60.0);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Curb cuts and corners are cheap: a pad is a couple of triangles (the
/// dots are in the texture), a curb cut a few dozen, a corner a couple
/// of hundred, so a city with thousands of crossings stays in budget.
#[test]
fn kerbs_stay_within_the_triangle_budget() {
    let cols = KerbColours { kerb: [1.0; 4], paving: [1.0; 4], tactile: [1.0; 4], grime: 0.0 };
    let face = [Vec2::new(0.0, 5.0), Vec2::new(60.0, 5.0)];
    let mut plain = Geometry::default();
    kerb_ribbon(&mut plain, &face, None, -1.0, SIDEWALK, true, true, &[], &cols);
    let cut = Cut { mid: Vec2::new(30.0, 0.0), along: Vec2::X, half: nd_sim::walk::CROSSWALK_HALF, reach: 5.0 + SIDEWALK + 0.5 };
    let mut dropped = Geometry::default();
    kerb_ribbon(&mut dropped, &face, None, -1.0, SIDEWALK, true, true, &[cut], &cols);
    let extra = dropped.triangle_count() - plain.triangle_count();
    assert!(extra <= 60, "a curb cut costs {extra} triangles");
    assert!(dropped.get(Tactile).indices.len() / 3 <= 4, "a pad is a quad or two");
    assert!(plain.triangle_count() <= 12, "a plain kerb is a few quads: {}", plain.triangle_count());

    let (roads, net) = junctions();
    let runs = build_runs(&roads);
    let corners = junction_corners(&roads, &net, &runs);
    let n: usize = corners.by_node.values().map(|v| v.len()).sum();
    assert!(n >= 4 + 3 + 3, "{n} corners");
    let g = draw(&roads, &net, &[]);
    let crossings: usize = crossing_cuts(&roads, &nd_sim::walk::legacy_midblock_crossings(&roads)).values().map(|v| v.len()).sum();
    let tactile = g.get(Tactile).indices.len() / 3;
    assert!(tactile <= crossings * 2 * 8, "{tactile} pad triangles for {crossings} crossings");
    for list in corners.by_node.values() {
        for c in list {
            let mut one = Geometry::default();
            kerb_ribbon(&mut one, &c.kerb, Some(c.ways()), -1.0, CORNER_RIBBON, false, false, &[], &cols);
            one.part(Paving).ground_polygon(&c.fill, KERB_H, [1.0; 4]);
            one.part(Asphalt).ground_polygon(&c.apron, ASPHALT_Y, [1.0; 4]);
            assert!(one.triangle_count() <= 220, "a corner costs {} triangles", one.triangle_count());
        }
    }
}

/// On a sloping street the corners stand at the road's height, not the
/// junction's: the kerb where a corner meets a run is at the run's
/// height, so there is no step or gap between them.
#[test]
fn corners_follow_the_slope_of_their_streets() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-100.0, 0.0), Vec2::new(100.0, 0.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, 100.0)], 1, 1);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    // Rising 6 m over 100 m to the east, flat elsewhere.
    let heights: Vec<f32> = roads.nodes.iter().map(|n| if n.pos.x > 50.0 { 6.0 } else { 0.0 }).collect();
    let g = draw(&roads, &net, &heights);
    for (s, m) in g.iter() {
        assert!(m.positions.iter().all(|p| p.iter().all(|v| v.is_finite())), "{s:?}");
    }
    // Kerb tops round the east corners stand at the street's height
    // there (6 m over 100 m), within a few centimetres.
    let kerb = g.get(Concrete);
    let mut seen = 0;
    for p in kerb.positions.iter().filter(|p| p[0] > 6.0 && p[0] < 14.0 && (p[2].abs() - 5.0).abs() < 0.4) {
        let road = p[0] / 100.0 * 6.0;
        assert!(p[1] >= road - 0.05 && p[1] <= road + KERB_H + 0.05, "kerb at x {} stands at {} (road {road})", p[0], p[1]);
        seen += 1;
    }
    assert!(seen > 4);
}

/// [r44-bends] A street climbing around a bend is drawn at its own height on
/// the outside of it as well, carriageway and sidewalk, right up to the
/// corner and in the wedge between its two legs. (With one vertex at each
/// mitered corner the outer lane lay up to 0.6 m low before the bend, under
/// the lawn, and that high past it.) So it is where the lanes change. On the
/// inside, where its two legs meet at one corner, it is back at its own
/// height within twice the way to its sidewalk's corner. (It was so only at
/// the leg's other end.)
#[test]
fn a_climbing_street_keeps_its_height_around_a_bend() {
    let grade = 0.1;
    for (bend, lanes) in [(61.0f32, 2), (-61.0, 2), (30.0, 2), (100.0, 2), (45.0, 1), (-45.0, 1)] {
        let mut roads = RoadNetwork::default();
        let (from, e) = (Vec2::new(-90.0, 0.0), Vec2::from_angle(bend.to_radians()));
        if lanes == 2 {
            roads.add_polyline(&[from, Vec2::ZERO, e * 90.0], 2, 2);
        } else {
            roads.add_polyline(&[from, Vec2::ZERO], 2, 2);
            roads.add_polyline(&[Vec2::ZERO, e * 90.0], lanes, lanes);
        }
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let height = |along: f32| 10.0 + grade * along;
        let heights: Vec<f32> = roads.nodes.iter().map(|n| height(if n.pos == from { -90.0 } else { n.pos.length() })).collect();
        let tops = crate::terrain::StreetTops::new(&draw(&roads, &net, &heights));
        // The outer side: right of travel (`offset_path`'s +) when it turns
        // to the left of it.
        let out = -bend.signum();
        let mut off = Vec::new();
        for (dir, sign, n) in [(Vec2::X, -1.0f32, 2), (e, 1.0, lanes)] {
            let hw = n as f32 * LANE_WIDTH + SHOULDER;
            for k in 0..=60 {
                let along = sign * k as f32 * 0.5;
                let across = (0..(hw * 2.0 - 0.6) as i32).map(|j| (j as f32 * 0.5, ASPHALT_Y));
                // (Behind the curb cuts of a crosswalk. Where the lanes
                // change, the sidewalks join in a corner of their own.)
                let sidewalk = [hw + SIDEWALK * 0.6, hw + SIDEWALK - 0.2].map(|o| (o, KERB_H - 0.01));
                for (o, up) in across.chain(sidewalk.into_iter().take(if lanes == 2 { 2 } else { 0 })) {
                    let p = dir * along + dir.perp() * out * o;
                    let want = height(along) + up;
                    let near = tops.over(p).map(|h| h - want).min_by(|a, b| a.abs().total_cmp(&b.abs()));
                    if near.is_none_or(|d| d.abs() > 0.03) {
                        off.push((along, o, near));
                    }
                }
                if along.abs() > (hw + SIDEWALK) * (bend.abs().to_radians() * 0.5).tan() * 2.0 + 0.1 {
                    for (o, up) in [(1.0, ASPHALT_Y), (hw - 0.3, ASPHALT_Y), (hw + SIDEWALK - 0.2, KERB_H - 0.01)].into_iter().take(if lanes == 2 { 3 } else { 2 }) {
                        let p = dir * along - dir.perp() * out * o;
                        let near = tops.over(p).map(|h| h - height(along) - up).min_by(|a, b| a.abs().total_cmp(&b.abs()));
                        if near.is_none_or(|d| d.abs() > 0.03) {
                            off.push((along, -o, near));
                        }
                    }
                }
            }
        }
        // The wedge between the legs, out to the mitered corner.
        let corner = (Vec2::Y + e.perp()).normalize() * out;
        for o in [1.0, 3.0, 5.0, LANE_WIDTH * lanes as f32] {
            let near = tops.over(corner * o).map(|h| h - height(0.0) - ASPHALT_Y).min_by(|a, b| a.abs().total_cmp(&b.abs()));
            if near.is_none_or(|d| d.abs() > 0.03) {
                off.push((0.0, o, near));
            }
        }
        assert!(off.is_empty(), "{bend} deg, {lanes} lanes on: {} points off the street's height (along, across, by), e.g. {:?}", off.len(), &off[..off.len().min(6)]);
    }
}

/// [r46-tables] Beside a climbing way everything lies at the height of the way there,
/// also near the points of its profile and however far out (it was up to 5 cm off there,
/// midway to the next point's height). A bend's inner corner, as near its one leg as
/// the other, lies midway between them.
#[test]
fn what_lies_beside_a_climbing_way_has_its_height() {
    let up = |s: f32| 10.0 + 0.1 * s;
    let (points, z): (Vec<Vec2>, Vec<f32>) = (0..=20).map(|k| k as f32 * 2.0).map(|s| (Vec2::new(s, 0.0), up(s))).unzip();
    for (s, o) in (0..=400).flat_map(|k| [-20.0f32, -11.7, -8.5, 0.0, 3.0, 14.0].map(|o| (k as f32 * 0.1, o))) {
        let h = profile::profile_height(&points, &z, Vec2::new(s, o));
        assert!((h - up(s)).abs() < 0.002, "{s} m along and {o} m out it is {} m off", h - up(s));
    }
    let (points, z) = ([Vec2::new(-40.0, 0.0), Vec2::ZERO, Vec2::new(0.0, 40.0)], [6.0, 10.0, 14.0]);
    for (by, near) in [(Vec2::ZERO, 0.002), (Vec2::new(0.01, 0.0), 0.02), (Vec2::new(-0.01, 0.01), 0.02)] {
        let h = profile::profile_height(&points, &z, Vec2::new(-10.0, 10.0) + by);
        assert!((h - 10.0).abs() < near, "{by} from the inner corner: {h}");
    }
}

/// A traffic circle has a sidewalk around its outside, which those of its arms
/// run into, and [r45-crew] one around its island, however small it is: lots
/// front it there and people walk on it. (Only circles of 40 m and more had one:
/// on the island of a smaller one they walked on the lawn, and at its junctions
/// the asphalt reached onto it.) The island itself is open land.
#[test]
fn a_traffic_circle_has_a_sidewalk_on_both_sides() {
    let mut wrong = Vec::new();
    for radius in [12.0f32, 16.0, 20.0, 30.0, 44.0, 90.0] {
        for lanes in 1..=3u8 {
            let d = Vec2::from_angle(65f32.to_radians());
            let (roads, net) = circle_with(radius, lanes, &[([d * radius, d * 250.0], 1)]);
            let ring = roads.rings[0];
            let g = draw(&roads, &net, &[]);
            let (road, walk) = (flat_tris(&g, &ROAD), flat_tris(&g, &WALK));
            let (inner, outer) = (ring.radius - ring.half_width(), ring.radius + ring.half_width());
            let around = |r: f32| (0..720).map(move |k| Vec2::from_angle((k as f32 * 0.5).to_radians()) * r);
            let in_a_street = |p: Vec2| {
                roads.alive_segments().any(|(sid, s)| {
                    let (a, b) = roads.segment_points(sid);
                    roads.ring_of_segment(sid).is_none() && nd_sim::roads::project_on_segment(p, a, b).1.distance(p) < s.half_width() + 1.0
                })
            };
            let bare: Vec<Vec2> = [0.2, 1.6, 3.0]
                .into_iter()
                .flat_map(|off| around(inner - off).chain(around(outer + off).filter(|p| !in_a_street(*p))))
                .filter(|p| !covered(&walk, *p) && !(p.length() > ring.radius && covered(&road, *p)))
                .collect();
            let lawn: Vec<Vec2> = around(inner - SIDEWALK - 0.1).filter(|p| covered(&walk, *p)).chain(around(inner - 0.35).filter(|p| covered(&road, *p))).collect();
            if bare.len() + lawn.len() > 0 {
                plan(&g, &format!("both_sides_{radius}_{lanes}"), Vec2::ZERO, radius + 14.0);
                wrong.push(format!("radius {radius}, {lanes} lanes: bare {}, laid on the island {}", some(&bare), some(&lawn)));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// [r45-pads] A roundabout's cobbled inner edge lies on its asphalt all the way
/// around, on a hillside and where the ring bows up or down between two joints,
/// more than a bridge's deck does over 10 m (flag 34: at one height it hung in
/// the air over the low side).
#[test]
fn a_roundabouts_inner_edge_lies_on_its_ring() {
    use nd_sim::plan::{Gesture, GestureId, Plan};
    let mut plan = Plan::default();
    plan.gestures.insert(GestureId(1), Gesture::Road { points: vec![Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
    plan.gestures.insert(GestureId(3), Gesture::Roundabout { center: Vec2::ZERO, radius: 32.0, lanes: 2, level: 0.0 });
    let (built, rings) = plan.built_roads();
    let mut roads = RoadNetwork::default();
    roads.rings = rings;
    for (_, pts, f, b, k) in built {
        roads.add_polyline_kind(&pts, f, b, k);
    }
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let ring = roads.rings[0];
    let heights: Vec<f32> = roads.nodes.iter().map(|n| 20.0 + 0.1 * n.pos.x).collect();
    let bowed: Vec<Vec<(f32, f32)>> = (0..roads.segments.len())
        .map(|s| {
            let seg = &roads.segments[s];
            let mid = (heights[seg.a.0 as usize] + heights[seg.b.0 as usize]) * 0.5;
            if roads.ring_of_segment(SegmentId(s as u32)).is_some() { vec![(0.5, mid + if s % 2 == 0 { 0.1 } else { -0.1 })] } else { Vec::new() }
        })
        .collect();
    let r = ring.radius - nd_sim::roads::WaySpec::ring(ring.lanes).widths().lanes - SHOULDER * 0.5;
    for inner in [&[][..], &bowed] {
        let g = draw_with(&roads, &net, &heights, inner);
        // The highest of a surface at `p`, seen from above.
        let top = |s: Surface, p: Vec2| {
            let m = g.get(s);
            m.indices.chunks(3).filter_map(|t| {
                let v = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                let q = v.map(|v| Vec2::new(v.x, v.z));
                let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
                let w = [(q[1] - p).perp_dot(q[2] - p) / area, (q[2] - p).perp_dot(q[0] - p) / area, (q[0] - p).perp_dot(q[1] - p) / area];
                (area.abs() > 1e-4 && w.iter().all(|w| *w >= -1e-3)).then(|| w[0] * v[0].y + w[1] * v[1].y + w[2] * v[2].y)
            }).fold(f32::MIN, f32::max)
        };
        for k in 0..180 {
            let p = ring.center + Vec2::from_angle((k as f32 * 2.0).to_radians()) * r;
            let (apron, asphalt) = (top(Paving, p), top(Asphalt, p));
            assert!((0.0..0.25).contains(&(apron - asphalt)), "at {} degrees the apron lies at {apron}, the asphalt at {asphalt} ({} points between joints)", k * 2, inner.len());
        }
        // And the ring is paved from edge to edge, beside its junctions too
        // (a wedge between the pad there and the ring's own strip lay open).
        let wide = 2.0 * nd_sim::roads::WaySpec::ring(ring.lanes).widths().lanes;
        let bare: Vec<(f32, f32)> = (0..720)
            .flat_map(|k| (0..=(wide * 2.0) as usize).map(move |j| (k as f32 * 0.5, j as f32 * 0.5)))
            .filter(|(a, off)| top(Asphalt, ring.center + Vec2::from_angle(a.to_radians()) * (r + off)) < -1e6)
            .collect();
        assert!(bare.is_empty(), "{} bare places in the ring ({} points between joints), (degrees, m from its inner edge) {:?}", bare.len(), inner.len(), &bare[..bare.len().min(8)]);
    }
}

/// Prints the street triangles of a save, for comparing before and
/// after a change: `ND_STREET_SAVE=path cargo test --release -p
/// nd_procgen street_triangles_of_a_save -- --ignored --nocapture`.
#[test]
#[ignore]
fn street_triangles_of_a_save() {
    let Ok(path) = std::env::var("ND_STREET_SAVE") else { return };
    let w = nd_sim::world::World::from_ron(&std::fs::read_to_string(path).unwrap()).unwrap();
    let heights: &[f32] = if w.relief { &w.road_z } else { &[] };
    let inner: &[Vec<(f32, f32)>] = if w.relief { &w.road_inner } else { &[] };
    let pal = Palette::default();
    let t = std::time::Instant::now();
    let g = generate_street(&StreetInput { roads: &w.roads, net: &w.traffic.net, land_value: &w.land_value, palette: &pal, seed: w.config.seed, heights, inner, layer: StreetLayer::Surface, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &w.midblock_zebras(), floors: None });
    let ms = t.elapsed().as_millis();
    let cuts: usize = crossing_cuts(&w.roads, &nd_sim::walk::legacy_midblock_crossings(&w.roads)).values().map(|v| v.len()).sum();
    let corners: usize = junction_corners(&w.roads, &w.traffic.net, &build_runs(&w.roads)).by_node.values().map(|v| v.len()).sum();
    println!("street triangles {} (tactile {}), {cuts} crossings, {corners} corners, {ms} ms", g.triangle_count(), g.get(Tactile).indices.len() / 3);
    if let Ok(n) = std::env::var("ND_STREET_NODE") {
        let nid = NodeId(n.parse().unwrap());
        let runs = build_runs(&w.roads);
        for &s in &w.roads.node(nid).segments {
            let sg = w.roads.segment(s);
            println!("seg {} alive {} kind {:?} lanes {}+{} ramp {} ring {} tunnel {} hw {}", s.0, sg.alive, sg.kind, sg.lanes_fwd, sg.lanes_bwd, sg.ramp, sg.ring, sg.tunnel, sg.half_width());
        }
        let c = junction_corners(&w.roads, &w.traffic.net, &runs);
        for (ri, r) in runs.iter().enumerate().filter(|(_, r)| r.start_node == nid || r.end_node == nid) {
            println!("run {ri} len {} start {} trims {:?} {:?} {:?} {:?}", path_length(&r.points), r.start_node == nid, c.trims.get(&(ri, true, true)), c.trims.get(&(ri, true, false)), c.trims.get(&(ri, false, true)), c.trims.get(&(ri, false, false)));
        }
        println!("corners {}", c.by_node.get(&nid.0).map_or(0, |v| v.len()));
    }
    if std::env::var("ND_STREET_PLACES").is_ok() {
        // Where to look: signalised junctions, Ts, mid-block zebras and
        // crossings on a slope.
        for i in w.traffic.net.intersections.iter().filter(|i| i.signalized).take(3) {
            println!("signalised {:?}", w.roads.node(i.node).pos);
        }
        for (k, n) in w.roads.nodes.iter().enumerate().filter(|(k, _)| w.roads.street_degree(NodeId(*k as u32)) == 3).take(3) {
            println!("T {:?} z {}", n.pos, heights.get(k).copied().unwrap_or(0.0));
        }
        for (s, t) in nd_sim::walk::legacy_midblock_crossings(&w.roads).into_iter().take(3) {
            let (a, b) = w.roads.segment_points(s);
            let sg = w.roads.segment(s);
            let dz = (heights.get(sg.a.0 as usize).copied().unwrap_or(0.0) - heights.get(sg.b.0 as usize).copied().unwrap_or(0.0)).abs() / a.distance(b);
            println!("zebra {:?} slope {dz}", a.lerp(b, t));
        }
        let mut steep: Vec<(f32, Vec2)> = crossing_cuts(&w.roads, &nd_sim::walk::legacy_midblock_crossings(&w.roads))
            .iter()
            .map(|(s, v)| {
                let sg = w.roads.segment(SegmentId(*s));
                let (a, b) = w.roads.segment_points(SegmentId(*s));
                ((heights.get(sg.a.0 as usize).copied().unwrap_or(0.0) - heights.get(sg.b.0 as usize).copied().unwrap_or(0.0)).abs() / a.distance(b).max(1.0), v[0].mid)
            })
            .collect();
        steep.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (dz, p) in steep.iter().take(3) {
            println!("sloped crossing {p:?} slope {dz}");
        }
    }
}

/// #9 (vi) Where a street carries on with fewer lanes round a bend, the
/// two carriageways are cut along the bend's bisector: no asphalt at the
/// carriageway's height lies twice anywhere round the joint (both used to
/// run on to the node with square ends, and on the inside of the bend the
/// two z-fought), and none is missing across the narrower street.
#[test]
fn a_lane_count_joint_at_a_bend_does_not_overlap() {
    for bend in [20.0f32, 45.0] {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-150.0, 0.0), Vec2::ZERO], 2, 2);
        let e = Vec2::from_angle(bend.to_radians());
        roads.add_polyline(&[Vec2::ZERO, e * 150.0], 1, 1);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let g = draw(&roads, &net, &[]);
        let m = g.get(Asphalt);
        let tris: Vec<[Vec2; 3]> = m
            .indices
            .chunks(3)
            .filter(|t| t.iter().all(|&i| (m.positions[i as usize][1] - ASPHALT_Y).abs() < 1e-4))
            .map(|t| [t[0], t[1], t[2]].map(|i| Vec2::new(m.positions[i as usize][0], m.positions[i as usize][2])))
            .collect();
        // Strictly inside: points on a shared edge do not count twice.
        let inside = |t: &[Vec2; 3], p: Vec2| {
            let s = |a: Vec2, b: Vec2| (b - a).perp_dot(p - a);
            let (d0, d1, d2) = (s(t[0], t[1]), s(t[1], t[2]), s(t[2], t[0]));
            (d0 > 1e-3 && d1 > 1e-3 && d2 > 1e-3) || (d0 < -1e-3 && d1 < -1e-3 && d2 < -1e-3)
        };
        let mut twice = Vec::new();
        for i in -60..=60 {
            for j in -60..=60 {
                let p = Vec2::new(i as f32 * 0.2, j as f32 * 0.2);
                if tris.iter().filter(|t| inside(t, p)).count() > 1 {
                    twice.push(p);
                }
            }
        }
        assert!(twice.is_empty(), "{bend} deg: asphalt laid twice at {} points, e.g. {:?}", twice.len(), &twice[..twice.len().min(5)]);
        // Across the narrower street just past the joint, and across the
        // wider one just before it, the carriageway is whole.
        let narrow_hw = LANE_WIDTH + SHOULDER;
        let n = e.perp();
        for k in -4..=4 {
            let off = k as f32 / 4.0 * (narrow_hw - 0.3);
            for p in [e * 0.3 + n * off, Vec2::new(-0.3, off)] {
                assert!(tris.iter().any(|t| inside(t, p) || (t[0] - p).length() < 1e-3), "{bend} deg: no asphalt at {p:?}");
            }
        }
    }
}

/// [fix/buildings-ui] G15: no street trees, lamps or poles stand under a
/// viaduct crossing the street: they would poke up through its deck. Away
/// from the viaduct the dear street keeps its trees.
#[test]
fn no_trees_under_a_viaduct() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
    let first_deck = roads.nodes.len();
    roads.add_polyline_levels(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, -60.0), Vec2::new(0.0, 60.0), Vec2::new(0.0, 200.0)], &[8.0; 4], 2, 2, nd_sim::roads::RoadKind::Street);
    // The street at the ground, the highway 8 m over it.
    let heights: Vec<f32> = (0..roads.nodes.len()).map(|k| if k >= first_deck { 8.0 } else { 0.0 }).collect();
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let deck = roads.segments_in_box(Vec2::new(-1.0, -1.0), Vec2::new(1.0, 1.0)).find(|&s| roads.segment(s).lanes_fwd == 2).expect("the deck over the street");
    let reach = roads.segment(deck).half_width();
    assert!(junction::under_deck(&roads, &heights, &[], Vec2::new(reach - 1.0, 9.0), 0.0, 1.0, 12.0), "beside the street, under the deck");
    assert!(!junction::under_deck(&roads, &heights, &[], Vec2::new(60.0, 9.0), 0.0, 1.0, 12.0), "out in the open");
    assert!(!junction::under_deck(&roads, &heights, &[], Vec2::new(reach - 1.0, 9.0), 8.0, 1.0, 12.0), "on the deck itself");
    let g = draw(&roads, &net, &heights);
    // [r36-trees] The street trees' leaf cards.
    let leaves = g.get(crate::surface::Surface::Leaves);
    let under: Vec<[f32; 3]> = leaves.positions.iter().copied().filter(|p| p[0].abs() < reach + 2.0 && p[1] < 8.0 && p[2].abs() < 30.0).collect();
    assert!(under.is_empty(), "foliage under the viaduct at {:?}", &under[..under.len().min(4)]);
    assert!(leaves.positions.iter().any(|p| p[0].abs() > 40.0 && p[2].abs() < 15.0), "the street keeps its trees away from the viaduct");
}

/// [r22-hills] Diagnostic (ignored): the corners found at the nodes of a
/// save. `ND_SAVE=<save> ND_NODES=1872,629 cargo test -p nd_procgen corners_of_a_save -- --ignored --nocapture`
#[test]
#[ignore]
fn corners_of_a_save() {
    let Ok(path) = std::env::var("ND_SAVE") else { return };
    let w = nd_sim::World::read_save(&path).expect("load");
    let nodes: Vec<u32> = std::env::var("ND_NODES").unwrap_or_default().split(',').filter_map(|s| s.trim().parse().ok()).collect();
    let runs = build_runs(&w.roads);
    let corners = junction_corners(&w.roads, &w.traffic.net, &runs);
    for n in nodes {
        let node = w.roads.node(NodeId(n));
        println!("node {n} at {:?} radius {:.1}", node.pos, w.traffic.net.node_radius.get(n as usize).copied().unwrap_or(-1.0));
        for &s in &node.segments {
            let sg = w.roads.segment(s);
            if !sg.alive {
                continue;
            }
            let (a, b) = w.roads.segment_points(s);
            let d = if sg.a == NodeId(n) { b - a } else { a - b };
            let run = runs.iter().position(|r| (r.start_node == NodeId(n) && r.nodes.get(1).is_some_and(|&x| x == if sg.a == NodeId(n) { sg.b } else { sg.a })) || (r.end_node == NodeId(n) && r.nodes.len() >= 2 && r.nodes[r.nodes.len() - 2] == if sg.a == NodeId(n) { sg.b } else { sg.a }));
            let len = run.map(|r| path_length(&runs[r].points)).unwrap_or(-1.0);
            println!("  s{} {}/{} hw {:.1} ang {:.0} run {:?} len {:.0} via {} ramp {}", s.0, sg.lanes_fwd, sg.lanes_bwd, sg.half_width(), d.y.atan2(d.x).to_degrees(), run, len, sg.viaduct, sg.ramp);
        }
        for c in corners.by_node.get(&n).into_iter().flatten() {
            println!("  corner s{}-s{} turn {:.0} kerb {} pts, fill {} pts, stub {}", c.arms[0].2 .0, c.arms[1].2 .0, c.turn.to_degrees(), c.kerb.len(), c.fill.len(), c.stub);
            if std::env::var("ND_POINTS").is_ok() {
                let f = |v: &[Vec2]| v.iter().map(|p| format!("({:.1},{:.1})", p.x, p.y)).collect::<Vec<_>>().join(" ");
                println!("    kerb {}
    normals {}
    fill {}
    apron {}", f(&c.kerb), f(&c.normals), f(&c.fill), f(&c.apron));
            }
        }
        for (k, v) in corners.trims.iter() {
            if runs[k.0].start_node == NodeId(n) && k.1 || runs[k.0].end_node == NodeId(n) && !k.1 {
                println!("  trim run {} start {} side+ {} at {:.1}", k.0, k.1, k.2, v);
            }
        }
    }
}

/// [r45-crowd] The far side of a junction, where no street joins, follows the
/// street through it. (Its asphalt and sidewalk ran straight on from one arm
/// to the other: at the foot of a climb up to half a meter too high.)
#[test]
fn the_far_side_of_a_junction_is_at_its_streets_height() {
    for grade in [0.1f32, -0.1] {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-120.0, 0.0), Vec2::ZERO, Vec2::new(120.0, 0.0)], 2, 2);
        roads.add_polyline(&[Vec2::ZERO, Vec2::new(0.0, -120.0)], 1, 1);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let height = |x: f32| 10.0 + grade * x.max(0.0);
        let heights: Vec<f32> = roads.nodes.iter().map(|n| height(n.pos.x)).collect();
        let tops = crate::terrain::StreetTops::new(&draw(&roads, &net, &heights));
        let hw = 2.0 * LANE_WIDTH + SHOULDER;
        let mut off = Vec::new();
        for x in (-60..=60).map(|k| k as f32 * 0.5) {
            // (The sidewalk behind the curb cuts of the crosswalks.)
            let sidewalk = [hw + SIDEWALK * 0.6, hw + SIDEWALK - 0.2].map(|y| (y, KERB_H - 0.01));
            for (y, up) in [1.0, hw - 2.0, hw - 0.4].map(|y| (y, ASPHALT_Y)).into_iter().chain(sidewalk) {
                let near = tops.over(Vec2::new(x, y)).map(|h| h - height(x) - up).min_by(|a, b| a.abs().total_cmp(&b.abs()));
                if near.is_none_or(|d| d.abs() > 0.03) {
                    off.push((x, y, near));
                }
            }
        }
        assert!(off.is_empty(), "grade {grade}: {} places off (along, across, by): {:?}", off.len(), &off[..off.len().min(8)]);
    }
}

/// [r44-bends] Where streets climb (or fall) from a junction side by side,
/// its asphalt and corners lie at their height: the streets' own all along
/// them, and nothing over the highest or under the lowest of them. (Both
/// climbs were added up in a corner: at the sharp one here its tip stood
/// 1.8 m over both streets.)
#[test]
fn a_junction_lies_no_higher_than_its_streets() {
    for grade in [0.1f32, -0.1] {
        // A sharp corner, two square ones and a wide one.
        let dirs = [0.0f32, 35.0, 125.0, 215.0].map(|a| Vec2::from_angle(a.to_radians()));
        let mut roads = RoadNetwork::default();
        for d in dirs {
            roads.add_polyline(&[Vec2::ZERO, d * 120.0], 1, 1);
        }
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let heights: Vec<f32> = roads.nodes.iter().map(|n| 20.0 + grade * n.pos.length()).collect();
        // (Planters and benches are concrete.)
        let (all, mut ground) = (draw(&roads, &net, &heights), Geometry::default());
        for s in [Asphalt, Paving] {
            ground.part(s).append(all.get(s));
        }
        let tops = crate::terrain::StreetTops::new(&ground);
        let hw = LANE_WIDTH + SHOULDER;
        // Each street's own height beside `p`, and how far off its middle.
        let beside = |p: Vec2| dirs.map(|d| (20.0 + grade * p.dot(d).max(0.0), p.distance(d * p.dot(d).max(0.0))));
        let (mut wrong, mut seen) = (Vec::new(), 0);
        for (x, y) in (-90..=90).flat_map(|x| (-90..=90).map(move |y| (x, y))) {
            let p = Vec2::new(x as f32, y as f32) * 0.5;
            let Some(top) = tops.over(p).max_by(f32::total_cmp) else { continue };
            let near = beside(p);
            let (low, high) = near.iter().fold((f32::MAX, f32::MIN), |(l, h), n| (l.min(n.0), h.max(n.0)));
            // On the lanes of the street it is nearest to, at that one's.
            let own = near.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).filter(|n| n.1 < hw - 0.4);
            let ok = own.is_none_or(|n| (top - n.0 - ASPHALT_Y).abs() < 0.04) && top < high + KERB_H + 0.04 && top > low - 0.04;
            seen += own.is_some() as u32;
            if !ok {
                wrong.push((p, top, own.map(|n| n.0), (low, high)));
            }
        }
        assert!(seen > 2000, "{seen}");
        wrong.sort_by(|a, b| (b.1 - b.3 .1).abs().total_cmp(&(a.1 - a.3 .1).abs()));
        assert!(wrong.is_empty(), "grade {grade}: {} of {seen} points off (where, top, the street's height there, lowest and highest street): {:?}", wrong.len(), &wrong[..wrong.len().min(6)]);
    }
}

/// [r44-bends] Where two streets leave a junction side by side, one climbing
/// and one falling, its asphalt steps between them. From no side does one see
/// through the step: its upright piece faced one way only and the corner had
/// none, so the sky showed in the middle of the road.
#[test]
fn no_one_sees_through_a_junctions_step() {
    let arms = [(107.0f32, 0.08f32), (184.0, -0.06), (287.0, 0.0), (357.0, 0.03)].map(|(deg, grade)| (Vec2::from_angle(deg.to_radians()), grade));
    let mut roads = RoadNetwork::default();
    for (d, _) in arms {
        roads.add_polyline(&[Vec2::ZERO, d * 120.0], 2, 2);
    }
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let heights: Vec<f32> = roads.nodes.iter().map(|n| 20.0 + arms.iter().map(|(d, grade)| grade * n.pos.dot(*d).max(0.0) * (n.pos.normalize_or_zero().dot(*d) > 0.99) as u8 as f32).sum::<f32>()).collect();
    let g = draw(&roads, &net, &heights);
    let mut tris: Vec<[Vec3; 3]> = Vec::new();
    let mut asphalt = 0;
    for (k, m) in [Asphalt, Paving, Concrete, Tactile].map(|s| g.get(s)).into_iter().enumerate() {
        let corners = |t: &[u32]| [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
        tris.extend(m.indices.chunks_exact(3).map(corners).filter(|t| t.iter().any(|p| p.length_squared() < 460.0 + p.y * p.y)));
        if k == 0 {
            asphalt = tris.len();
        }
    }
    // Where the ray from `o` along `d` meets a triangle, and whether its face.
    let hit = |o: Vec3, d: Vec3, t: &[Vec3; 3]| {
        let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
        let p = d.cross(e2);
        let det = e1.dot(p);
        let s = (o - t[0]) / det;
        let q = s.cross(e1);
        let (u, v) = (s.dot(p), d.dot(q));
        (det.abs() > 1e-6 && u > -1e-4 && v > -1e-4 && u + v < 1.0002).then(|| (e2.dot(q), det > 0.0))
    };
    // Where its asphalt lies all around: a slanting look from there does not
    // leave it before it meets it.
    let drawn = |p: Vec2| {
        tris[..asphalt].iter().any(|t| {
            let [a, b, c] = t.map(|v| Vec2::new(v.x, v.z) - p);
            let turns = [a.perp_dot(b), b.perp_dot(c), c.perp_dot(a)];
            turns.iter().all(|s| *s > 0.0) || turns.iter().all(|s| *s < 0.0)
        })
    };
    let (mut through, mut looked) = (Vec::new(), 0);
    for (x, y) in (-22..=22).flat_map(|x| (-22..=22).map(move |y| (x, y))) {
        let p = Vec2::new(x as f32, y as f32) * 0.6 + 0.07;
        if !(0..8).all(|k| drawn(p + Vec2::from_angle(k as f32 * 0.7854) * 2.5)) {
            continue;
        }
        for k in 0..12 {
            let d = Vec3::new((k as f32 * 0.5236).cos(), -0.5, (k as f32 * 0.5236).sin()).normalize();
            let o = Vec3::new(p.x, 20.0, p.y) - d * 60.0;
            let (mut face, mut back) = (f32::MAX, f32::MAX);
            for (at, front) in tris.iter().filter_map(|t| hit(o, d, t)) {
                let nearest = if front { &mut face } else { &mut back };
                *nearest = nearest.min(at);
            }
            looked += 1;
            if face == f32::MAX || back < face - 0.05 {
                through.push((p, k * 30));
            }
        }
    }
    assert!(looked > 4000, "{looked}");
    assert!(through.is_empty(), "seen through from {} of {looked} sides (where, looking to): {:?}", through.len(), &through[..through.len().min(8)]);
}

/// [r44-bends] The crosswalks and stop lines of a junction on a hill lie on
/// its streets as they climb and fall away from it: at the junction's own
/// height they hung in the air over one and were buried in the other.
#[test]
fn a_junctions_paint_lies_on_its_streets() {
    let arms = [(0.0f32, 0.09f32), (90.0, -0.07), (180.0, -0.09), (275.0, 0.05)].map(|(deg, grade)| (Vec2::from_angle(deg.to_radians()), grade));
    let mut roads = RoadNetwork::default();
    for (d, _) in arms {
        roads.add_polyline(&[Vec2::ZERO, d * 120.0], 2, 2);
    }
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let heights: Vec<f32> = roads.nodes.iter().map(|n| 20.0 + arms.iter().map(|(d, grade)| grade * n.pos.dot(*d).max(0.0) * (n.pos.normalize_or_zero().dot(*d) > 0.99) as u8 as f32).sum::<f32>()).collect();
    let g = draw(&roads, &net, &heights);
    let tops = crate::terrain::StreetTops::new(&g);
    let mut off: Vec<(Vec2, f32)> = Vec::new();
    let mut looked = 0;
    for v in g.get(Paint).positions.iter().filter(|v| Vec2::new(v[0], v[2]).length() < 24.0) {
        let p = Vec2::new(v[0], v[2]);
        let Some(top) = tops.over(p).max_by(f32::total_cmp) else { continue };
        looked += 1;
        if !(-0.01..0.08).contains(&(v[1] - top)) {
            off.push((p, v[1] - top));
        }
    }
    off.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    assert!(looked > 200, "{looked}");
    assert!(off.is_empty(), "{} of {looked} points of paint off the asphalt (where, how far above it): {:?}", off.len(), &off[..off.len().min(8)]);
}

/// [r44-bends] Where a ramp leaves a highway on a slope, the asphalt between
/// them climbs with both: at the highway's height along its lanes, at the
/// ramp's on the ramp's outer edge and all across it once it is clear, and
/// between the two elsewhere. It lay level at the junction's height.
#[test]
fn a_ramps_join_climbs_with_both_roads() {
    for (grade, ramp_grade) in [(0.05f32, 0.02f32), (0.03, 0.06), (-0.04, -0.07), (0.05, 0.05)] {
        let d = Vec2::from_angle(-13f32.to_radians());
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::ZERO, Vec2::new(300.0, 0.0)], 3, 0);
        roads.add_polyline(&[Vec2::ZERO, d * 150.0], 2, 0);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let heights: Vec<f32> = roads.nodes.iter().map(|n| 20.0 + if n.pos.y == 0.0 { grade * n.pos.x } else { ramp_grade * 150.0 }).collect();
        let tops = crate::terrain::StreetTops::new(&draw(&roads, &net, &heights));
        // To the highway's edge line, the ramp's, and the ramp's asphalt edge.
        let (to_line, ramp_line, ramp_edge) = (1.5 * LANE_WIDTH + SHOULDER * 0.5, LANE_WIDTH + SHOULDER * 0.5, LANE_WIDTH + SHOULDER);
        let (mut wrong, mut join, mut clear) = (Vec::new(), 0, 0);
        for (x, y) in (0..=180).flat_map(|x| (-70..=0).map(move |y| (x, y))) {
            let p = Vec2::new(x as f32, y as f32) * 0.5;
            let (on_highway, on_ramp) = (20.0 + grade * p.x, 20.0 + ramp_grade * p.dot(d));
            // Out from the highway's middle; from the ramp's, away from it.
            let (out, off) = (-p.y, -p.dot(d.perp()));
            // How far apart the two edge lines are here.
            let gap = out - to_line - (off + ramp_line);
            let (lo, hi) = if out < to_line - 0.1 {
                (on_highway, on_highway)
            } else if out < to_line + SHOULDER || off.abs() > ramp_edge - 0.1 {
                continue; // The highway's own shoulder, or beside the ramp.
            } else if gap > SHOULDER + 0.6 && off > 0.1 - ramp_line {
                clear += 1;
                (on_ramp, on_ramp)
            } else {
                join += 1;
                // (Its outer edge at the ramp's own height, or near it.)
                let far = if off > ramp_edge - 0.4 { on_ramp + (on_highway - on_ramp) * 0.25 } else { on_highway };
                (far.min(on_ramp), far.max(on_ramp))
            };
            let top = tops.over(p).max_by(f32::total_cmp).map(|t| t - ASPHALT_Y);
            if top.is_none_or(|t| t < lo - 0.04 || t > hi + 0.04) {
                wrong.push((p, top, lo, hi));
            }
        }
        assert!(join > 50 && clear > 200, "{join} points on the join, {clear} on the ramp alone");
        assert!(wrong.is_empty(), "grades {grade} and {ramp_grade}: {} points off (where, top, from, to): {:?}", wrong.len(), &wrong[..wrong.len().min(6)]);
    }
}

/// [r44-bends] A junction on a crest, a side street meeting one that goes on
/// over the hill: along the far side its asphalt follows that street. It ran
/// straight from mouth to mouth there and cut a notch into the crest, more
/// than a meter deep where a steep roundabout goes over one.
#[test]
fn a_junction_on_a_crest_follows_its_streets() {
    for grade in [0.05f32, 0.12] {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-120.0, 0.0), Vec2::ZERO, Vec2::new(120.0, 0.0)], 2, 2);
        roads.add_polyline(&[Vec2::ZERO, Vec2::new(0.0, 120.0)], 2, 2);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let heights: Vec<f32> = roads.nodes.iter().map(|n| 20.0 - grade * n.pos.x.abs()).collect();
        let tops = crate::terrain::StreetTops::new(&draw(&roads, &net, &heights));
        let y = 0.4 - roads.segments[0].half_width();
        let off: Vec<(f32, f32)> = (-40..=40)
            .map(|k| k as f32 * 0.5)
            .filter_map(|x| tops.over(Vec2::new(x, y)).max_by(f32::total_cmp).map(|top| (x, top - 20.0 + grade * x.abs())))
            .collect();
        assert!(off.len() > 75, "{}", off.len());
        let far: Vec<_> = off.iter().filter(|(_, d)| !(0.0..0.12).contains(d)).collect();
        assert!(far.is_empty(), "climbing {grade}: {} of {} points off the street (how far along, how far over it): {:?}", far.len(), off.len(), &far[..far.len().min(8)]);
    }
}

/// A highway of three lanes along x, climbing `grade`, and a ramp of one that
/// leaves it at the origin, 13 degrees to the side.
struct Exit {
    roads: RoadNetwork,
    net: LaneNetwork,
    heights: Vec<f32>,
    inner: Vec<Vec<(f32, f32)>>,
    gl: GoreLines,
    grade: f32,
    /// The ramp's own, past the first so many meters, which lie level with
    /// the highway (as the city lays a ramp: `World::road_inner`).
    ramp_grade: f32,
    level: f32,
}

/// With room to do so the ramp is level with the highway until it is clear of it
/// (41 m) and a little on; a short one leaves its surface sooner.
const EXITS: [(f32, f32, f32); 5] = [(-0.03, 0.06, 47.0), (-0.04, 0.09, 47.0), (0.03, -0.06, 47.0), (0.05, 0.05, 47.0), (0.0, 0.16, 30.0)];

impl Exit {
    fn highway(&self, x: f32) -> f32 {
        20.0 + self.grade * x
    }
    fn ramp(&self, s: f32) -> f32 {
        self.highway(self.gl.dr.x * s.min(self.level)) + self.ramp_grade * (s - self.level).max(0.0)
    }
    fn draw(&self) -> Geometry {
        draw_with(&self.roads, &self.net, &self.heights, &self.inner)
    }
}

fn exit((grade, ramp_grade, level): (f32, f32, f32)) -> Exit {
    let d = Vec2::from_angle(-13f32.to_radians());
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::ZERO, Vec2::new(300.0, 0.0)], 3, 0);
    roads.add_polyline(&[Vec2::ZERO, d * 150.0], 1, 0);
    let node = roads.node_near(Vec2::ZERO, 0.5).expect("the exit");
    let ramp = gore_ramp(&roads, node).expect("a ramp");
    let gl = gore_lines(&roads, node, ramp).expect("its join");
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let mut e = Exit { net, heights: Vec::new(), inner: vec![Vec::new(); roads.segments.len()], gl, grade, ramp_grade, level, roads };
    e.heights = e.roads.nodes.iter().map(|n| if n.pos.y == 0.0 { e.highway(n.pos.x) } else { e.ramp(150.0) }).collect();
    e.inner[ramp.0 as usize] = vec![(level / 150.0, e.ramp(level))];
    e
}

/// [r45-raised] All the lines on a ramp's join lie on its asphalt, also where the
/// ramp is off the highway's surface before it is clear of it: its edge line
/// went under in dashes.
#[test]
fn a_ramps_join_shows_all_its_lines() {
    let mut wrong = String::new();
    for shape in EXITS {
        let g = exit(shape).draw();
        let tops = |surfaces: &[Surface]| {
            let mut tops = crate::terrain::StreetTops::default();
            surfaces.iter().for_each(|&s| tops.add(g.get(s), 0.2));
            tops
        };
        let (paint, asphalt) = (tops(&[Paint]), tops(&[Asphalt, WornAsphalt]));
        let (mut under, mut looked) = (Vec::new(), 0);
        for (x, y) in (0..=750).flat_map(|x| (-280..=0).map(move |y| (x, y))) {
            let p = Vec2::new(x as f32 + 0.3, y as f32 + 0.7) * 0.1;
            let (Some(line), Some(street)) = (paint.over(p).max_by(f32::total_cmp), asphalt.over(p).max_by(f32::total_cmp)) else { continue };
            looked += 1;
            if line < street + 0.01 {
                under.push((p, street - line));
            }
        }
        assert!(looked > 5000, "{looked}");
        if !under.is_empty() {
            wrong += &format!("{shape:?}: {} of {looked} places under the asphalt (where, how deep): {:?}\n", under.len(), &under[..under.len().min(6)]);
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// [r45-raised] A footpath that meets a ramp cuts it in two, and its join with
/// the highway stays the same: with the first piece too short to be clear of the
/// highway there was no gore, and the ramp's edge lines ran across the lanes.
#[test]
fn a_footpath_across_a_ramp_leaves_its_join_as_it_was() {
    let whole = exit(EXITS[0]);
    let d = whole.gl.dr;
    let mut cut = RoadNetwork::default();
    cut.add_polyline(&[Vec2::new(-300.0, 0.0), Vec2::ZERO, Vec2::new(300.0, 0.0)], 3, 0);
    cut.add_polyline(&[Vec2::ZERO, d * 150.0], 1, 0);
    let at = d * 20.0;
    cut.add_polyline_kind(&[at, at + d.perp() * -60.0], 0, 0, RoadKind::Path);
    let node = cut.node_near(Vec2::ZERO, 0.5).expect("the exit");
    let ramp = gore_ramp(&cut, node).expect("a ramp");
    let (a, b) = cut.segment_points(ramp);
    assert!(a.distance(b) < 21.0 && whole.gl.parted > 21.0, "the footpath cuts it short of the gore: {:.1} m, {:.1} m", a.distance(b), whole.gl.parted);
    let gl = gore_lines(&cut, node, ramp).expect("its join, all the same");
    for (what, was, is) in [("parted", whole.gl.parted, gl.parted), ("clear", whole.gl.clear, gl.clear), ("end", whole.gl.end, gl.end)] {
        assert!((was - is).abs() < 0.01, "{what}: {was} in one piece, {is} in two");
    }
}

/// [r45-raised] No barrier of either road stands on the lanes where a ramp
/// leaves a highway, and none in the paved gore up to its top: with the ramp
/// already more than 2.5 m higher its own ran on above the highway's lanes. The
/// ramp's begins with its own strip (beside the highway where it is a meter
/// clear of that one's asphalt), and across the highway it never stops.
#[test]
fn no_barrier_stands_across_an_exit() {
    for shape in EXITS {
        let what = format!("{shape:?}");
        let e = exit(shape);
        let (g, gl) = (e.draw(), &e.gl);
        let tops = |surfaces: &[Surface]| {
            let mut tops = crate::terrain::StreetTops::default();
            surfaces.iter().for_each(|&s| tops.add(g.get(s), 0.2));
            tops
        };
        let (barrier, asphalt) = (tops(&[Concrete, WornConcrete]), tops(&[Asphalt, WornAsphalt]));
        let (mut on_lanes, mut buried, mut looked) = (Vec::new(), Vec::new(), 0);
        for (x, y) in (-100..=500).flat_map(|x| (-160..=30).map(move |y| (x, y))) {
            let p = Vec2::new(x as f32 + 0.3, y as f32 + 0.7) * 0.2;
            let Some(street) = asphalt.over(p).max_by(f32::total_cmp) else { continue };
            looked += 1;
            // Up to the edge lines, and the lane that widens out between.
            let (out, across) = (-p.y, p.dot(gl.nr));
            let lane = out.abs() < gl.hh || p.x > 0.0 && across.abs() < gl.hr;
            for top in barrier.over(p) {
                if lane && top > street + 0.15 && top < street + 5.0 {
                    on_lanes.push((p, top - street));
                } else if !lane && gl.in_gore(p) && (0.05..0.5).contains(&(top - street)) {
                    buried.push((p, top - street));
                }
            }
        }
        assert!(looked > 20_000, "{what}: {looked}");
        assert!(on_lanes.is_empty(), "{what}: {} places on the lanes (where, how high): {:?}", on_lanes.len(), &on_lanes[..on_lanes.len().min(6)]);
        assert!(buried.is_empty(), "{what}: {} places half in the gore: {:?}", buried.len(), &buried[..buried.len().min(6)]);
        // Where one belongs, its top 0.8 m over the road it stands beside.
        let stands = |p: Vec2, z: f32| barrier.over(p).any(|t| (t - z - 0.8).abs() < 0.1);
        for x in -80..=120 {
            let far = Vec2::new(x as f32, gl.hh + SHOULDER * 0.5 + 0.2);
            assert!(stands(far, e.highway(far.x)), "{what}: a gap in the highway's far barrier at {far:?}");
        }
        // On the outside one line: along the highway until the ramp's edge
        // comes out from under it, and from there along the ramp's.
        let edge = gl.hh + SHOULDER * 0.5;
        let out = (0..400).map(|i| i as f32 * 0.1).find(|&s| -gl.eo(s).y > edge).expect("the ramp leaves");
        let highway = (-160..).map(|i| i as f32 * 0.5).take_while(|&x| x < gl.eo(out).x - 0.6).map(|x| (Vec2::new(x, -edge - 0.2), e.highway(x)));
        let ramp = (0..120).map(|i| out + 0.6 + i as f32 * 0.5).map(|s| (gl.eo(s) - gl.nr * 0.2, e.ramp(s)));
        let gaps: Vec<Vec2> = highway.chain(ramp).filter(|&(p, z)| !stands(p, z)).map(|(p, _)| p).collect();
        assert!(gaps.is_empty(), "{what}: the outer barrier is open at {} places, by {:?} (the ramp leaves at {:?})", gaps.len(), &gaps[..gaps.len().min(8)], gl.eo(out));
        for s in 3..60 {
            for side in [-1.0, 1.0] {
                let along = gl.clear + s as f32;
                let p = gl.dr * along + gl.nr * side * (gl.hw_r + 0.2);
                if side < 0.0 || gl.out(along, p) > 2.5 {
                    assert!(stands(p, e.ramp(along)), "{what}: a gap in the ramp's barrier {s} m along its own strip, side {side}");
                }
            }
        }
    }
}

/// [r46-tables] On the inside of a bend a line beside the street turns where those
/// beside its two legs meet, with a height given every few meters too: a curb or a
/// sidewalk is nowhere nearer to the street's middle than it is to be. (Beside
/// each point short of that corner it ran on over the other leg and came back, and
/// in a hairpin the corner lay in the street's own lanes.) So also where the street
/// bends on the same way farther along a leg, with room enough for both corners.
/// With less room than that they go midway between the legs, and none across another;
/// and a mild bend right before a junction takes nothing off the street.
#[test]
fn what_lies_beside_a_street_never_runs_onto_its_other_leg() {
    let zigzag = |legs: &[(f32, f32)], station: f32| {
        let mut street = vec![Vec2::ZERO];
        for &(way, len) in legs {
            let (from, n) = (street[street.len() - 1], (len / station).ceil());
            street.extend((1..=n as usize).map(|k| from + Vec2::from_angle(way.to_radians()) * len * k as f32 / n));
        }
        street
    };
    let off = |street: &[Vec2], p: Vec2| street.windows(2).map(|w| nd_sim::roads::project_on_segment(p, w[0], w[1]).1.distance(p)).fold(f32::MAX, f32::min);
    let along = |line: &[Vec2]| line.windows(2).flat_map(|w| [0.0, 0.25, 0.5, 0.75, 1.0].map(|t| w[0].lerp(w[1], t))).collect::<Vec<Vec2>>();
    for station in [4.0, 100.0] {
        // A ramp of the island city, its second leg bending on the same way.
        let street = zigzag(&[(178.0, 83.0), (16.0, 93.0), (-39.0, 99.0)], station);
        for out in [1.75, 5.0, 5.0 + SIDEWALK] {
            for p in along(&offset_line(&street, -out)) {
                assert!((off(&street, p) - out).abs() < 0.03, "with room for two corners the line {out} m inside is {:.2} m off at {p:?}", off(&street, p));
            }
        }
        // The same with a second leg that ends after 30 m: the curbs would need 32.
        let street = zigzag(&[(178.0, 83.0), (16.0, 30.0)], station);
        let [lane, curb, walk] = [1.75, 5.0, 5.0 + SIDEWALK].map(|out| offset_line(&street, -out));
        for k in 0..street.len() - 1 {
            let [l, c, w] = [&lane, &curb, &walk].map(|line| off(&street, line[k]));
            assert!((l - 1.75).abs() < 0.03 && c > 4.6 && w > c - 0.01, "with too little room the lines cross beside {:?}: {l:.2}, {c:.2} and {w:.2} m out", street[k]);
        }
        let street = zigzag(&[(-78.0, 40.0), (-52.0, 1.0)], station);
        for out in [1.75, 5.0, 5.0 + SIDEWALK] {
            let line = offset_line(&street, out);
            let least = line[..line.len() - 1].iter().map(|p| off(&street, *p)).fold(f32::MAX, f32::min);
            assert!(least > out - 0.03, "a mild bend 1 m before the street's end: its line {out} m out comes to {least:.2} m");
        }
    }
    for turn in [20.0f32, 62.0, 90.0, 118.0, 140.0, 155.0, 165.0] {
        for side in [1.0f32, -1.0] {
            let on = Vec2::from_angle((turn * side).to_radians());
            let stations = [140.0f32, 44.0, 40.0, 36.0, 32.0, 28.0, 24.0, 20.0, 16.0, 12.0, 8.0, 4.0];
            let street: Vec<Vec2> = stations.iter().map(|s| -Vec2::X * *s).chain([Vec2::ZERO]).chain(stations.iter().rev().map(|s| on * *s)).collect();
            let off = |p: Vec2| street.windows(2).map(|w| nd_sim::roads::project_on_segment(p, w[0], w[1]).1.distance(p)).fold(f32::MAX, f32::min);
            for wide in [5.0f32, 8.5] {
                for out in [1.75, wide, wide + 0.25, wide + SIDEWALK] {
                    for line in [offset_bends(&street, out * side, wide * side), offset_line(&street, out * side)] {
                        for w in line.windows(2) {
                            for p in [0.0, 0.25, 0.5, 0.75, 1.0].map(|t| w[0].lerp(w[1], t)) {
                                assert!((off(p) - out).abs() < 0.03, "a turn of {turn} deg: the line {out} m inside is {:.2} m off at {p:?}", off(p));
                            }
                        }
                    }
                }
            }
        }
    }
}
