//! [r30-roads] What the one road profile changed on a city: pieces whose
//! class (highway or not), deck width or earthwork rule differs between the
//! old lanes-only guess and the profile (`Segment::profile`).
//!
//! `cargo run --profile fast -p nd_sim --features probes --example r30_profile_probe -- <save.ron>...`
//!
//! `-- --decks [--hours N] <save.ron>...`: what measuring an older city's
//! decks by today's profile (the r30 step 2b deck: no way kept as laid
//! before `RULES_R30`) does to it against keeping the decks it was built to
//! (`legacy_ways`):
//! the buildings standing under a deck that widened, what a relay on load
//! would pull down (`relay_dry_run`), and both cities after N game hours
//! (default 24): population, treasury and the buildings one has and the
//! other lost.

use nd_sim::roads::{RoadKind, WaySpec};
use nd_sim::World;

/// The deck half width as the sim had it: from the lanes alone.
fn old_deck(kind: RoadKind, fwd: u8, bwd: u8) -> f32 {
    WaySpec::new(kind, fwd, bwd, None).legacy_deck()
}

fn decks(city: &str, hours: u64) {
    use nd_minds::{HybridMind, MockBackend};
    let kept = World::read_save(city).unwrap_or_else(|e| panic!("{city}: {e}"));
    let old = |w: &World| w.legacy_ways.as_ref().map_or(0, |l| l.ways_before(nd_sim::world::RULES_R30).len());
    let legacy = old(&kept);
    let mut today = kept.exact_copy();
    // Only the clearance of the ways from before the scale pass is kept.
    today.legacy_ways = kept.legacy_ways.as_ref().map(|l| nd_sim::LaidBy(l.0.iter().filter(|(_, v)| v.rules < nd_sim::world::RULES_FULL_HEADROOM).map(|(k, v)| (*k, v.clone())).collect()));
    let today = today;
    // Standing buildings whose lot a deck now reaches or caps lower.
    let mut under = Vec::new();
    for (bid, b) in kept.buildings.iter() {
        let Some(l) = kept.lots.get(b.lot) else { continue };
        let (k, t) = (kept.deck_cap_of(&l.polygon), today.deck_cap_of(&l.polygon));
        let taken = |c: Option<u8>| c.is_some_and(|c| b.floors > c);
        if k != t || kept.under_a_deck(b.lot) != today.under_a_deck(b.lot) {
            under.push((bid, b.name.clone(), l.center, b.floors, k, t, taken(t) && !taken(k)));
        }
    }
    println!("{city}: ways keeping their old deck {legacy}; buildings a widened deck reaches {} (too tall for it now {})", under.len(), under.iter().filter(|u| u.6).count());
    for (bid, name, c, floors, k, t, tall) in under.iter().take(12) {
        println!("  {bid:?} {name:?} at ({:.0},{:.0}) floors {floors}: deck cap {k:?} -> {t:?}{}", c.x, c.y, if *tall { " (too tall)" } else { "" });
    }
    let dry = today.relay_dry_run();
    println!("  a rebuild by today's decks (relay dry run): {}", dry.line());
    for (_, name, c) in dry.demolished.iter().take(12) {
        println!("    demolished {name:?} at ({:.0},{:.0})", c.x, c.y);
    }
    if hours == 0 {
        return;
    }
    // Loaded by today's decks from the start (as r30 step 2b loaded it):
    // the save written as laid by today's rules, so the load keeps no way
    // as laid before.
    let text = {
        let bytes = std::fs::read(city).expect("read");
        nd_sim::world::save_text(&bytes).expect("text")
    };
    let at = text.find('(').expect("a world") + 1;
    let _ = at;
    let text = text.replacen("laid_by: 1,", "laid_by: 2,", 1);
    let today = std::thread::Builder::new().stack_size(1 << 30).spawn(move || World::from_ron(&text).expect("loads")).expect("thread").join().expect("loaded");
    println!("  loaded by today's decks: {:?}; ways keeping their old deck {}", today.load_report.as_ref().and_then(|r| r.relay.as_ref()).map(|r| r.line()), old(&today));
    let kept_now: std::collections::HashSet<_> = kept.buildings.keys().collect();
    let gone_on_load: Vec<_> = kept.buildings.iter().filter(|(id, _)| !today.buildings.contains_key(*id)).collect();
    println!("  standing in the kept city, gone in today's on load: {}", gone_on_load.len());
    for (id, b) in gone_on_load.iter().take(12) {
        let c = kept.lots.get(b.lot).map_or(nd_sim::Vec2::ZERO, |l| l.center);
        println!("    {id:?} {:?} {:?} floors {} at ({:.0},{:.0})", b.name, b.land_use, b.floors, c.x, c.y);
    }
    let _ = kept_now;
    let run = |mut w: World| {
        let mut minds = HybridMind::new(Box::new(MockBackend::default()));
        for _ in 0..hours * 60 {
            w.tick(&mut minds);
            w.drain_events();
        }
        w
    };
    let (k, t) = (run(kept), run(today));
    println!("  after {hours} h: kept decks pop {} treasury {:.0} homes+jobs buildings {}; today's decks pop {} treasury {:.0} buildings {}", k.citizens.len(), k.economy.treasury, k.buildings.len(), t.citizens.len(), t.economy.treasury, t.buildings.len());
    let lost: Vec<_> = k.buildings.iter().filter(|(id, _)| !t.buildings.contains_key(*id)).collect();
    let gained: Vec<_> = t.buildings.iter().filter(|(id, _)| !k.buildings.contains_key(*id)).collect();
    println!("  buildings the kept city has and today's lost: {}; the other way: {}", lost.len(), gained.len());
    for (id, b) in lost.iter().take(12) {
        let c = k.lots.get(b.lot).map_or(nd_sim::Vec2::ZERO, |l| l.center);
        println!("    lost {id:?} {:?} {:?} floors {} at ({:.0},{:.0})", b.name, b.land_use, b.floors, c.x, c.y);
    }
}

/// Every live piece of `roads` as a key (its ends' places and levels to
/// the centimetre, the lower end first, lanes, kind and flags), counted.
fn piece_keys(roads: &nd_sim::roads::RoadNetwork) -> std::collections::BTreeMap<String, usize> {
    let mut out = std::collections::BTreeMap::new();
    for (sid, s) in roads.alive_segments() {
        let (a, b) = (roads.node(s.a), roads.node(s.b));
        let end = |n: &nd_sim::roads::Node| ((n.pos.x * 100.0).round() as i64, (n.pos.y * 100.0).round() as i64, (n.level * 100.0).round() as i64);
        let (ea, eb) = (end(a), end(b));
        let (lo, hi, f, bw) = if ea <= eb { (ea, eb, s.lanes_fwd, s.lanes_bwd) } else { (eb, ea, s.lanes_bwd, s.lanes_fwd) };
        let _ = sid;
        *out.entry(format!("{lo:?}-{hi:?} {f}+{bw} {:?} ring {} ramp {} use {:?} bridge {} viaduct {} tunnel {}", s.kind, s.ring, s.ramp, s.car_only, s.bridge, s.viaduct, s.tunnel)).or_insert(0) += 1;
    }
    out
}

/// `--layout <save>`: the road network as saved against the one the load
/// made (migrations and the relay on load): pieces only one has, by place.
fn layout(city: &str) {
    let path = city.to_string();
    let saved = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || {
            let bytes = std::fs::read(&path).expect("read");
            let text = nd_sim::world::save_text(&bytes).expect("text");
            let w: World = ron::from_str(&text).expect("parse");
            (*w.roads).clone()
        })
        .expect("thread")
        .join()
        .expect("parsed");
    let loaded = World::read_save(city).unwrap_or_else(|e| panic!("{city}: {e}"));
    println!("{city}: load report {:?}", loaded.load_report.as_ref().map(|r| (r.from_version, r.migrations.clone(), r.relay.as_ref().map(|x| x.line()))));
    let (a, b) = (piece_keys(&saved), piece_keys(&loaded.roads));
    let only = |x: &std::collections::BTreeMap<String, usize>, y: &std::collections::BTreeMap<String, usize>| -> Vec<String> {
        x.iter().filter(|(k, n)| y.get(*k).copied().unwrap_or(0) < **n).map(|(k, n)| format!("{k} x{}", n - y.get(k).copied().unwrap_or(0))).collect()
    };
    let (gone, new) = (only(&a, &b), only(&b, &a));
    let nodes = |r: &nd_sim::roads::RoadNetwork| r.nodes.iter().filter(|n| !n.segments.is_empty()).count();
    println!(
        "  saved: nodes {} (in use {}) segments {} live {}; loaded: nodes {} (in use {}) segments {} live {}; numbering same: {}",
        saved.nodes.len(),
        nodes(&saved),
        saved.segments.len(),
        a.values().sum::<usize>(),
        loaded.roads.nodes.len(),
        nodes(&loaded.roads),
        loaded.roads.segments.len(),
        b.values().sum::<usize>(),
        saved.nodes.iter().zip(&loaded.roads.nodes).all(|(x, y)| x.pos == y.pos) && saved.nodes.len() == loaded.roads.nodes.len()
    );
    println!("  pieces only as saved: {}; only as loaded: {}", gone.len(), new.len());
    // What `same_layout` (the relay's test) compares, field by field.
    let r = &loaded.roads;
    let node_segs = saved.nodes.iter().zip(&r.nodes).filter(|(x, y)| x.segments != y.segments).count();
    let node_lv = saved.nodes.iter().zip(&r.nodes).filter(|(x, y)| x.level != y.level).count();
    let seg_ends = saved.segments.iter().zip(&r.segments).filter(|(x, y)| x.a != y.a || x.b != y.b).count();
    let seg_alive = saved.segments.iter().zip(&r.segments).filter(|(x, y)| x.alive != y.alive).count();
    let seg_use = saved.segments.iter().zip(&r.segments).filter(|(x, y)| x.car_only != y.car_only).count();
    let seg_ramp = saved.segments.iter().zip(&r.segments).filter(|(x, y)| x.ramp != y.ramp || x.ring != y.ring).count();
    println!("  same_layout fields: rings equal {} ({} / {}), nodes whose piece list differs {node_segs}, levels {node_lv}; pieces whose ends differ {seg_ends}, alive {seg_alive}, use {seg_use}, ramp/ring {seg_ramp}", saved.rings == r.rings, saved.rings.len(), r.rings.len());
    for (i, (x, y)) in saved.nodes.iter().zip(&r.nodes).enumerate().filter(|(_, (x, y))| x.level != y.level).take(5) {
        let ways: Vec<_> = y.segments.iter().map(|&s| (r.segment(s).way, r.segment(s).ring)).collect();
        println!("    node {i} at ({:.2},{:.2}): level saved {} loaded {} (ways {ways:?})", x.pos.x, x.pos.y, x.level, y.level);
    }
    for (x, y) in saved.rings.iter().zip(&r.rings).filter(|(x, y)| x != y).take(5) {
        println!("    ring saved {x:?} loaded {y:?}");
    }
    for g in gone.iter().take(15) {
        println!("    saved  {g}");
    }
    for g in new.iter().take(15) {
        println!("    loaded {g}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--layout") {
        for c in &args[1..] {
            layout(c);
        }
        return;
    }
    if args.first().is_some_and(|a| a == "--decks") {
        let mut hours = 24;
        let mut cities = Vec::new();
        let mut it = args.into_iter().skip(1);
        while let Some(a) = it.next() {
            if a == "--hours" {
                hours = it.next().and_then(|v| v.parse().ok()).expect("--hours N");
            } else {
                cities.push(a);
            }
        }
        for c in &cities {
            decks(c, hours);
        }
        return;
    }
    for city in args {
        let w = if city == "demo" {
            let mut w = World::new(nd_sim::WorldConfig::default());
            nd_sim::scenarios::demo_district(&mut w);
            w
        } else {
            World::read_save(&city).unwrap_or_else(|e| panic!("{city}: {e}"))
        };
        // Raised pieces whose deck as built is not the deck their way was
        // laid with (a one-way street with no use the network did not make
        // a slip road): the columns stood for the laid deck before r30.
        for (sid, s) in w.roads.alive_segments().filter(|(_, s)| s.viaduct && s.car_only.is_none() && s.spec().one_way() && !s.ramp && !s.is_highway()).take(6) {
            let (a, b) = w.roads.segment_points(sid);
            println!("  raised one-way, no use, not a slip road: {} {}+{} way {:?} deck {:.2} (old {:.2}) at ({:.0},{:.0})-({:.0},{:.0})", sid.0, s.lanes_fwd, s.lanes_bwd, s.way, w.deck_half(s), s.spec().legacy_deck(), a.x, a.y, b.x, b.y);
        }
        let (mut pieces, mut lanes_highway, mut deck_changed, mut viaduct_deck, mut band) = (0, 0, 0, 0, 0);
        let mut shown = 0;
        for (sid, s) in w.roads.alive_segments() {
            pieces += 1;
            let blind = WaySpec { car_only: None, ..s.spec() }.laying().highway;
            if blind != s.is_highway() {
                lanes_highway += 1;
                if shown < 6 {
                    let (a, b) = w.roads.segment_points(sid);
                    println!("  {} {}+{} use {:?}: lanes say highway, set {:?} at ({:.0},{:.0})-({:.0},{:.0})", sid.0, s.lanes_fwd, s.lanes_bwd, s.road_use(), s.car_only, a.x, a.y, b.x, b.y);
                    shown += 1;
                }
                if !s.bridge && !s.viaduct && !s.tunnel && !s.ramp && !s.is_motorway() {
                    band += 1;
                }
            }
            let (old, new) = (old_deck(s.kind, s.lanes_fwd, s.lanes_bwd), s.widths().deck);
            if (old - new).abs() > 0.01 {
                deck_changed += 1;
                if s.viaduct {
                    viaduct_deck += 1;
                    if viaduct_deck <= 4 {
                        let (a, b) = w.roads.segment_points(sid);
                        println!("  viaduct {} {}+{} {:?}: deck {:.2} -> {:.2} m at ({:.0},{:.0})-({:.0},{:.0})", sid.0, s.lanes_fwd, s.lanes_bwd, s.road_use(), old, new, a.x, a.y, b.x, b.y);
                    }
                }
            }
        }
        println!("{city}: pieces {pieces}; highway by lanes but not by use {lanes_highway} (on the land, earthwork band now held: {band}); deck width changed {deck_changed} (viaducts {viaduct_deck}); columns {}", w.pillars.len());
    }
}
