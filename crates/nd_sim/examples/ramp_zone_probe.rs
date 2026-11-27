//! [r19-ramp] Roads, parcels and lots around a point in a save, to see what
//! a highway ramp did to a street's zoning. `ramp_zone_probe <save> x y r`.
//! Not part of the game.
use glam::Vec2;
use nd_sim::World;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    // Pieces whose use the load changed (a save the ramp bug hit relays
    // its roads from the plan on load).
    let bytes = std::fs::read(&a[1]).expect("read");
    let text = if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut t = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&bytes[..]), &mut t).expect("gunzip");
        t
    } else {
        String::from_utf8(bytes).expect("utf-8")
    };
    let raw: World = ron::from_str(&text).expect("parse");
    let w = World::read_save(&a[1]).expect("load");
    let use_of = |w: &World| { let mut v: Vec<(i64, i64, i64, i64, Option<bool>)> = w.roads.alive_segments().map(|(sid, s)| { let (p, q) = w.roads.segment_points(sid); (p.x.round() as i64, p.y.round() as i64, q.x.round() as i64, q.y.round() as i64, s.car_only) }).collect(); v.sort(); v };
    let (ru, lu) = (use_of(&raw), use_of(&w));
    let changed = lu.iter().filter(|x| !ru.contains(x)).count();
    // Saved use -> loaded use, by the piece's end points, and whether it
    // fronted lots before and after (`fronts_nothing`).
    let key = |w: &World, sid: nd_sim::SegmentId| { let (p, q) = w.roads.segment_points(sid); (p.x.round() as i64, p.y.round() as i64, q.x.round() as i64, q.y.round() as i64) };
    let saved: std::collections::HashMap<_, _> = raw.roads.alive_segments().map(|(sid, s)| (key(&raw, sid), (s.car_only, s.fronts_nothing(), s.lanes_fwd, s.lanes_bwd))).collect();
    let mut moves = std::collections::BTreeMap::new();
    for (sid, s) in w.roads.alive_segments() {
        if let Some(&(co, fronts_nothing, f, b)) = saved.get(&key(&w, sid)) {
            if co != s.car_only {
                if !fronts_nothing && s.fronts_nothing() || fronts_nothing && !s.fronts_nothing() {
                    let (p, q) = w.roads.segment_points(sid);
                    println!("    {:?} [{}] {f}/{b} ({:.0},{:.0})-({:.0},{:.0}) {co:?} -> {:?} lots on it {}", sid, w.streets.of(sid).map(|s| s.name.clone()).unwrap_or_default(), p.x, p.y, q.x, q.y, s.car_only, w.lots.values().filter(|l| l.front_segment == sid).count());
                }
                *moves.entry(format!("{co:?} -> {:?} lanes {f}/{b} fronted-nothing {fronts_nothing} -> {}", s.car_only, s.fronts_nothing())).or_insert(0) += 1;
            }
        }
    }
    let built = |w: &World| w.lots.values().filter(|l| l.building.is_some()).count();
    println!("lots saved {} loaded {}; built lots {} -> {}; buildings {} -> {}", raw.lots.len(), w.lots.len(), built(&raw), built(&w), raw.buildings.len(), w.buildings.len());
    for (id, b) in raw.buildings.iter() {
        if w.buildings.get(id).is_none() {
            println!("    building {:?} '{}' {:?} at ({:.0},{:.0}) gone after load", id, b.name, b.land_use, raw.lots.get(b.lot).map_or(0.0, |l| l.center.x), raw.lots.get(b.lot).map_or(0.0, |l| l.center.y));
        }
    }
    for (m, n) in &moves { println!("  use moved: {m}: {n}"); }
    println!("pieces as saved {} as loaded {}; loaded pieces not in the save (use or shape changed): {changed}; pop {} treasury {:.0}", ru.len(), lu.len(), w.citizens.len(), w.economy.treasury);
    // Road gestures passing within 6 m of the point: their set use.
    if let Some(gx) = std::env::var("GESTURES_AT").ok() {
        let v: Vec<f32> = gx.split(',').map(|t| t.parse().unwrap()).collect();
        let q = Vec2::new(v[0], v[1]);
        for (id, g) in &w.master.gestures {
            if let nd_sim::plan::Gesture::Road { points, lanes_fwd, lanes_bwd, car_only, kind, .. } = g {
                let near = points.windows(2).any(|s| { let t = ((q - s[0]).dot(s[1] - s[0]) / (s[1] - s[0]).length_squared().max(1e-6)).clamp(0.0, 1.0); q.distance(s[0] + (s[1] - s[0]) * t) < 6.0 });
                if near {
                    println!("  gesture {id:?} {kind:?} {lanes_fwd}/{lanes_bwd} car_only {car_only:?} points {}", points.len());
                    let (built, _) = raw.master.built_roads_levels();
                    for (gid, drawn, ..) in built.iter().filter(|b| b.0 == *id) {
                        let on = |p: Vec2| drawn.windows(2).any(|w| nd_sim::geom::project_on_segment(p, w[0], w[1]).1.distance(p) < 1.5);
                        for (sid, sg) in raw.roads.alive_segments() {
                            let (a, b) = raw.roads.segment_points(sid);
                            if on(a) || on(b) { println!("    {gid:?} piece {sid:?} on_a {} on_b {} {}/{} use {:?} motorway {} street {}", on(a), on(b), sg.lanes_fwd, sg.lanes_bwd, sg.car_only, sg.is_motorway(), sg.is_street()); }
                        }
                    }
                }
            }
        }
    }
    let c = Vec2::new(a[2].parse().unwrap(), a[3].parse().unwrap());
    let r: f32 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(150.0);
    println!("day {} segments near ({:.0},{:.0}) r {r}:", w.clock.day(), c.x, c.y);
    for (sid, s) in w.roads.alive_segments() {
        let (p0, p1) = w.roads.segment_points(sid);
        let t = ((c - p0).dot(p1 - p0) / (p1 - p0).length_squared().max(1e-6)).clamp(0.0, 1.0); let d = c.distance(p0 + (p1 - p0) * t);
        if d > r { continue; }
        let st = w.streets.of(sid).map(|s| format!("{} {:?}", s.name, s.class)).unwrap_or_default();
        println!("  {:?} [{st}] {:?} fwd {} bwd {} ramp {} car_only {:?} motorway {} bridge {} viaduct {} tunnel {} spans {} a {:?}({:.0},{:.0}) lvl {:.1} deg {} b {:?}({:.0},{:.0}) lvl {:.1} deg {}",
            sid, s.kind, s.lanes_fwd, s.lanes_bwd, s.ramp, s.car_only, s.is_motorway(), s.bridge, s.viaduct, s.tunnel, w.roads.spans_lots(sid),
            s.a, p0.x, p0.y, w.roads.node(s.a).level, w.roads.node(s.a).segments.len(), s.b, p1.x, p1.y, w.roads.node(s.b).level, w.roads.node(s.b).segments.len());
    }
    let near = |p: Vec2| p.distance(c) < r;
    let pa: Vec<_> = w.parcels.parcels.iter().filter(|p| near(p.center)).collect();
    println!("parcels near: {} (street frontage {})", pa.len(), pa.iter().filter(|p| p.street_frontage).count());
    let mut by = std::collections::BTreeMap::new();
    for (_, l) in w.lots.iter() {
        if near(l.center) {
            *by.entry(format!("{:?} landlocked {} built {}", l.land_use, l.landlocked, l.building.is_some())).or_insert(0) += 1;
        }
    }
    println!("lots near: {by:?}");
    let z = w.zones.iter().filter(|(_, z)| z.polygon.iter().any(|&p| near(p))).count();
    println!("zones touching: {z}");
}
