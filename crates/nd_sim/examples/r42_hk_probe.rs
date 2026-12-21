//! [r42-hkbugs] Round probe (removed before the merge): long walks and who is hungry on a save.
use nd_minds::{HybridMind, MockBackend};
use nd_sim::{Activity, MindProvider, World};
use std::collections::BTreeMap;

fn len(a: glam::Vec2, p: &[glam::Vec2]) -> f32 {
    let mut at = a;
    p.iter().map(|&q| { let d = at.distance(q); at = q; d }).sum()
}

fn clusters(w: &World) {
    let mut at: BTreeMap<(i32, i32), Vec<nd_sim::CitizenId>> = BTreeMap::new();
    for (id, c) in &w.citizens { if c.inside.is_none() && matches!(c.activity, Activity::Idle) { at.entry((c.pos.x as i32, c.pos.y as i32)).or_default().push(id); } }
    println!("  idle outdoors: {}", at.values().map(|v| v.len()).sum::<usize>());
    for (p, v) in at { if v.len() >= 4 {
        let q = w.citizens[v[0]].pos;
        let n = w.walk.nearest(q, 100.0);
        for sid in w.roads.segments_near(q, 30.0) { let s = w.roads.segment(sid); println!("     seg {sid:?} {:?} tunnel {} walkable {} bridge {} levels {:.1} {:.1} at {:?} {:?} degree {} {}", s.kind, s.tunnel, s.walkable(), s.bridge, w.roads.node(s.a).level, w.roads.node(s.b).level, w.roads.node(s.a).pos, w.roads.node(s.b).pos, w.roads.node(s.a).segments.len(), w.roads.node(s.b).segments.len()); }
        println!("  CLUSTER {p:?} n {} node {:?} edges {:?} comp {:?} | {}", v.len(), n.map(|n| (w.walk.nodes[n as usize].pos, w.walk.nodes[n as usize].level)), n.map(|n| w.walk.adj[n as usize].len()), n.and_then(|n| w.walk.component(n)), w.citizens[v[0]].thought);
    } }
}

fn rings(w: &World, full: bool) {
    let standing = w.traffic.cars.values().filter(|c| c.v < 0.5 && c.stalled > 60.0).count();
    let g = w.traffic.gridlocks();
    println!("  standing>60s {standing} gridlocks {:?}", g.iter().map(|g| (g.vehicles, g.lanes.len(), g.cycle.len())).collect::<Vec<_>>());
    if !full { return; }
    for g in &g {
        for &id in &g.cycle {
            let c = &w.traffic.cars[id];
            let l = &w.traffic.net.lanes[c.route[c.idx] as usize];
            let r = w.traffic.stop_reason(id);
            let inbox = l.is_connector();
            if matches!(r, nd_sim::traffic::StopReason::Queued { .. }) && !inbox && l.length - c.s > 12.0 { continue; }
            println!("    {id:?} {:?} at {:?} lane {} box {inbox} s {:.0}/{:.0} stalled {:.0} wait {:?} reason {r:?} left {}", c.own_role(), c.pos, c.route[c.idx], c.s, l.length, c.stalled, c.wait, c.route.len() - c.idx);
        }
        for &li in &g.lanes {
            let l = &w.traffic.net.lanes[li as usize];
            let id = *l.cars.last().unwrap();
            let c = &w.traffic.cars[id];
            println!("    ring lane {li} len {:.0} cars {} green {} | head {id:?} {:?} stalled {:.0} cooldown {:.0} replans {} avoided {} wait {:?} reason {:?} goal {:?}", l.length, l.cars.len(), l.green, c.own_role(), c.stalled, c.cooldown, c.replans, c.avoided.len(), c.wait, w.traffic.stop_reason(id), c.route.last());
            for &n in &l.next {
                let nl = &w.traffic.net.lanes[n as usize];
                for &e in &nl.next {
                    let el = &w.traffic.net.lanes[e as usize];
                    println!("        -> conn {n} turn {} uturn {} green {} cars {} permitted {} exit {e} len {:.0} cars {} first {:?}{}", nl.turn, nl.uturn, nl.green, nl.cars.len(), nl.permitted, el.length, el.cars.len(), el.cars.first().map(|c| (w.traffic.cars[*c].s as i32, w.traffic.cars[*c].stalled as i32)), if c.route.contains(&n) { "  <- route" } else { "" });
                }
            }
            if let (Some(a), Some(b)) = (l.left, l.right) { println!("        beside {a} {b}"); }
        }
    }
}

fn snapshot(w: &World) {
    println!("treasury {:.0} flows {:?}", w.economy.treasury, w.economy.taxes);
    for (id, b) in &w.buildings {
        if let Some(s) = b.service {
            let u: Vec<String> = w.services.units.values().filter(|u| u.station == id).map(|u| format!("{:?}#{} {:?}", u.kind, u.number, u.state)).collect();
            if !u.is_empty() { println!("  station {id:?} {} {:?} {:?} jobs {} workers {} crewed {} units {u:?}", b.name, s.kind, s.tier, b.jobs, b.workers.len(), w.crewed_units(id)); }
        }
    }
    let mut p: BTreeMap<(String, String), Vec<f64>> = BTreeMap::new();
    for (id, b) in &w.buildings { p.entry((format!("{:?}", b.land_use), format!("{:?}", b.tier))).or_default().push(w.sale_price(id)); }
    for (k, mut v) in p { v.sort_by(f64::total_cmp); println!("  price {k:?} n {} min {:.0} med {:.0} max {:.0}", v.len(), v[0], v[v.len() / 2], v[v.len() - 1]); }
    let (mut tr, mut one) = (0, 0);
    for (sid, s) in w.roads.alive_segments() { if s.is_rail() { let (a, b) = w.roads.segment_points(sid); if w.on_trunk(a) && w.on_trunk(b) { if s.lanes_fwd > 0 { tr += 1 } else { one += 1 } } } }
    println!("  trunk pieces double {tr} single {one}");
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let hours: u64 = a[1].parse().unwrap();
    let mut w = World::read_save(&a[0]).unwrap();
    let mut minds: Box<dyn MindProvider> = Box::new(HybridMind::new(Box::new(MockBackend::default())));
    let hungry = |w: &World| (w.citizens.values().filter(|c| c.hungry_days >= 2).count(), w.citizens.values().filter(|c| c.home.is_none()).count());
    println!("start day {} pop {} hungry2 {:?}", w.clock.day(), w.citizens.len(), hungry(&w));
    snapshot(&w);
    clusters(&w);
    let jam = a.get(2).is_some_and(|x| x == "jam");
    if jam { rings(&w, true); }
    let mut hh: BTreeMap<nd_sim::HouseholdId, (Vec<(nd_sim::CitizenId, u8)>, Option<nd_sim::BuildingId>)> = BTreeMap::new();
    let mut logged = 0;
    let mut b: BTreeMap<(u32, String), u32> = BTreeMap::new();
    let mut seen: BTreeMap<nd_sim::CitizenId, bool> = BTreeMap::new();
    let mut shown = 0;
    let mut hours_of: BTreeMap<(u64, String), u32> = BTreeMap::new();
    let t = std::time::Instant::now();
    for k in 0..hours * 60 {
        w.tick(&mut *minds);
        w.drain_events();
        for (hid, h) in &w.households {
            let now: Vec<(nd_sim::CitizenId, u8)> = h.members.iter().filter_map(|m| w.citizens.get(*m).map(|c| (*m, c.age))).collect();
            if let Some((was, home)) = hh.get(&hid) {
                let orphan = |v: &Vec<(nd_sim::CitizenId, u8)>| !v.is_empty() && v.iter().all(|m| m.1 < 18);
                if orphan(&now) && !orphan(was) && logged < 40 {
                    logged += 1;
                    println!("  k{k} ORPHANS {hid:?} was {was:?} now {now:?} home {:?} | {:?}", h.home, w.citizens[now[0].0].memories.iter().rev().take(2).map(|m| m.text.clone()).collect::<Vec<_>>());
                }
                if home.is_some() && h.home.is_none() && logged < 40 {
                    logged += 1;
                    println!("  k{k} LOST HOME {hid:?} {now:?} money {:.0} income {:.0} | {:?}", h.money, w.household_income(hid), now.first().map(|m| w.citizens[m.0].memories.iter().rev().take(1).map(|m| m.text.clone()).collect::<Vec<_>>()));
                }
            }
            hh.insert(hid, (now, h.home));
        }
        for (id, c) in &w.citizens {
            let walking = c.mode == nd_sim::citizens::TravelMode::Walk && c.activity.is_traveling();
            let was = seen.insert(id, walking).unwrap_or(false);
            if walking && (!was || k == 0) {
                if let Activity::Traveling { path, idx, purpose, .. } = &c.activity {
                    let l = len(c.pos, &path[(*idx).min(path.len())..]);
                    let crow = path.last().map_or(0.0, |q| q.distance(c.pos));
                    *b.entry(((l / 1250.0) as u32, format!("{}{purpose:?}", if k == 0 { "(under way at load) " } else { "" }))).or_default() += 1;
                    if l > 2500.0 && k > 0 { *hours_of.entry((w.clock.hour(), format!("{purpose:?}"))).or_default() += 1; }
                    if l > 3000.0 && k > 0 && shown < 60 && nd_sim::hash::mix(c.seed, 5) % 12 == 0 {
                        shown += 1;
                        println!("  k{k} {id:?} age {} {purpose:?} {l:.0} m (crow {crow:.0}) h{} last {:?} from {:?} transit {:?} bike {} car {:?} | {}", c.age, w.clock.hour(), c.commute.last_mode, c.pos, c.transit.map(|t| format!("{:?}", t.leg)), c.owns_bike, c.to_car.is_some(), c.thought);
                    }
                }
            }
        }
        if jam && (k + 1) % 30 == 0 { println!("  m{}", k + 1); rings(&w, (k + 1) % 60 == 0); }
        if (k + 1) % 1440 == 0 {
            let mut why: BTreeMap<String, u32> = BTreeMap::new();
            for (id, c) in w.citizens.iter().filter(|(_, c)| c.hungry_days >= 2) {
                *why.entry(format!("{:?} last trip {}h groceries {} home {}", c.stage(), c.commute.last_minutes / 60, if c.groceries >= 1.0 { "yes" } else { "none" }, c.home.is_some())).or_default() += 1;
                if why.values().sum::<u32>() <= 12 { println!("  HUNGRY {id:?} age {} sat {:.2} {} | last {:?} {} min | {:?}", c.age, c.satiety, w.activity_line(id), c.commute.last_mode, c.commute.last_minutes, c.memories.iter().rev().take(4).map(|m| (m.tick % 1440 / 60, m.text.clone())).collect::<Vec<_>>()); }
            }
            println!("  hungry: {why:?}");
        }
        if (k + 1) % 360 == 0 { clusters(&w); }
        if (k + 1) % 360 == 0 {
            println!("h{} pop {} hungry2,nohome {:?} {:.0}s", (k + 1) / 60, w.citizens.len(), hungry(&w), t.elapsed().as_secs_f32());
        }
    }
    println!("long walks set off by hour: {hours_of:?}");
    println!("stayed no way {} walked no other way {}", w.vehicles.stats.stayed_no_way_today, w.vehicles.stats.walked_no_other_way_today);
    for ((k, p), n) in b {
        println!("{:>5.1} km+ {p}: {n}", k as f32 * 1.25);
    }
}
