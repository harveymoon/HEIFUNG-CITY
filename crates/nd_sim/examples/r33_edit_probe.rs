//! [r33-edit] Round 33's probe (deleted when the round merges): who the
//! closed-ways reroute sends on when every walker is judged, and why.
//!
//! `r33_edit_probe <save>`: rebuilds the city from its plan (no road
//! changes) twice, judging every walker, and lists those sent on.
use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let loaded = World::read_save(&args[1]).expect("load");
    let mut w = loaded.exact_copy();
    World::probe_full_reroute(true);
    let mut prev: std::collections::HashSet<nd_sim::CitizenId> = Default::default();
    for round in 0..2 {
        let before = w.peds.closed_way_moves.len();
        w.rebuild_from_plan();
        let moves: Vec<_> = w.peds.closed_way_moves[before..].to_vec();
        let gone = moves.iter().filter(|m| m.edge_gone).count();
        let way = moves.iter().filter(|m| m.way.is_some()).count();
        let stopped = moves.iter().filter(|m| m.stopped).count();
        let bikes = moves.iter().filter(|m| m.bike).count();
        println!("round {round}: {} sent on ({gone} edge gone, {way} on a closed way, {stopped} stopped, {bikes} riders)", moves.len());
        for m in moves.iter().take(if round == 0 { 25 } else { 8 }) {
            let node = |p: nd_sim::Vec2| w.walk.nearest(p, 0.05).is_some();
            println!(
                "  {:?} bike {} leg ({:.2},{:.2})->({:.2},{:.2}) nodes {} {} len {:.1} way {:?} gone {} stopped {} moved {:.1}",
                m.id,
                m.bike,
                m.leg.0.x,
                m.leg.0.y,
                m.leg.1.x,
                m.leg.1.y,
                node(m.leg.0),
                node(m.leg.1),
                m.leg.0.distance(m.leg.1),
                m.way,
                m.edge_gone,
                m.stopped,
                m.from.distance(m.to)
            );
        }
        if round == 0 {
            // What runs by each leg's middle.
            for m in moves.iter().take(12) {
                let mid = m.leg.0.lerp(m.leg.1, 0.5);
                let dir = (m.leg.1 - m.leg.0).normalize_or_zero();
                let c = &w.citizens[m.id];
                let (idx, plen) = match &c.activity {
                    nd_sim::Activity::Traveling { path, idx, .. } => (*idx, path.len()),
                    _ => (0, 0),
                };
                println!("  {:?} at ({:.1},{:.1}) idx {idx}/{plen} mode {:?}; by the leg's middle ({:.1},{:.1}):", m.id, c.pos.x, c.pos.y, c.mode, mid.x, mid.y);
                for sid in w.roads.segments_near(mid, 16.0) {
                    let sg = w.roads.segment(sid);
                    let (a, b) = w.roads.segment_points(sid);
                    let d = nd_sim::roads::project_on_segment(mid, a, b).1.distance(mid);
                    println!("    {:?} {:?} street {} walkable {} car_only {:?} tunnel {} ramp {} hw {:.1} off {:.1} dot {:.2}", sid, sg.kind, sg.is_street(), sg.walkable(), sg.car_only, sg.tunnel, sg.ramp, sg.half_width(), d, dir.dot((b - a).normalize_or_zero()));
                }
            }
        }
        let ids: std::collections::HashSet<_> = moves.iter().map(|m| m.id).collect();
        if round > 0 {
            println!("  of them sent on the round before too: {}", ids.intersection(&prev).count());
        }
        prev = ids;
    }
}
