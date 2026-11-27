//! [r19-qa] Probe: container lorries standing in a depot bay for hours.
//! Lists every lorry in a bay with its job, its boxes and where they are
//! bound, and whether a road leads from where it stands to that place and
//! out of town.
//!
//! cargo run --profile fast -p nd_sim --example r19_lorry_probe -- save.ron

use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::read_save(args.get(1).expect("save")).expect("load");
    let tick = w.clock.tick;
    // Lorries on the road by the firm they belong to (cargo.from), the busiest first.
    let mut by: std::collections::BTreeMap<nd_sim::BuildingId, usize> = Default::default();
    for (_, c) in w.traffic.cars.iter() {
        if let Some(g) = c.cargo.filter(|_| !c.bay) {
            *by.entry(g.from).or_default() += 1;
        }
    }
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    for (b, n) in v.iter().take(8) {
        let kind = w.buildings.get(*b).and_then(|x| x.business.as_ref()).map(|z| format!("{:?}", z.kind)).unwrap_or_else(|| "none/edge".into());
        println!("fleet {n:>4} from {} ({kind})", w.buildings.get(*b).map(|x| x.name.clone()).unwrap_or_else(|| format!("{b:?}")));
    }
    if std::env::var("FLEET_ONLY").is_ok() {
        return;
    }
    for (d, y) in &w.containers.depots {
        for c in y.bays.iter().flatten() {
            let Some(car) = w.traffic.cars.get(*c) else { continue };
            let j = w.containers.lorries.get(c);
            let t = w.containers.trucks.get(c);
            let lane = car.route[car.idx];
            let l = &w.traffic.net.lanes[lane as usize];
            // A road from here to anywhere: try the lanes of a few far streets.
            let mut reach = 0;
            let mut tried = 0;
            for (i, other) in w.traffic.net.lanes.iter().enumerate().step_by(97) {
                if other.is_connector() {
                    continue;
                }
                tried += 1;
                if w.traffic.route_from_here(*c, i as u32, other.length * 0.5).is_some() {
                    reach += 1;
                }
                if tried >= 20 {
                    break;
                }
            }
            let name = |b: nd_sim::BuildingId| w.buildings.get(b).map(|x| x.name.clone()).unwrap_or_else(|| format!("gone {b:?}"));
            if let Some(r) = j.and_then(|j| j.round.as_ref()) {
                for st in &r.stops {
                    let lot = w.building_lot(st.firm);
                    println!("    stop {} lot {:?} front seg {:?} car seg {:?}", name(st.firm), lot.map(|l| l.center), lot.map(|l| l.front_segment.0), lot.and_then(|l| l.car_segment.map(|s| s.0)));
                    if let Some(l) = lot {
                        let seg = l.car_segment.unwrap_or(l.front_segment);
                        let alive = w.roads.try_segment(seg).is_some();
                        let lanes = w.traffic.net.segment_lanes.get(&seg).cloned().unwrap_or_default();
                        let ok: Vec<bool> = lanes.iter().map(|&ln| w.traffic.route_from_here(*c, ln, 1.0).is_some()).collect();
                        println!("      seg alive {alive} lanes {lanes:?} routes {ok:?}");
                    }
                }
            }
            println!(
                "depot {} car {:?} at ({:.0},{:.0}) lane {lane} s {:.1}/{:.1} next {:?} | job: since {} min, cargo {:?}, take {} take_to {:?}, round {:?} | boxes {} to {:?} | route reaches {reach}/{tried} | {}",
                name(*d),
                c,
                car.pos.x,
                car.pos.y,
                car.s,
                l.length,
                l.next,
                j.map_or(0, |j| tick.saturating_sub(j.since)),
                j.and_then(|j| j.cargo.map(|g| (name(g.from), name(g.to), g.amount))),
                j.map_or(0, |j| j.take.len()),
                j.and_then(|j| j.take_to).map(name),
                j.and_then(|j| j.round.as_ref().map(|r| (name(r.forwarder), r.stops.len()))),
                t.map_or(0, |t| t.boxes.len()),
                t.and_then(|t| t.to).map(name),
                w.lorry_status(*c).unwrap_or_default()
            );
        }
    }
}
