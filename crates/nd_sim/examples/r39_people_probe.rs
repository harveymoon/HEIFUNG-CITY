//! [r39-people] Census of people outdoors against what the renderer draws:
//! runs each save for `--hours` game hours (default 24) and counts, per
//! tick, the people drawn at another height than the sim has them at, the
//! ones with nothing under their feet, the ones who jump from one level to
//! another, and the riders and walkers over water with nothing under them. Prints
//! the day's city numbers and the fingerprint too.
//!
//! ```text
//! cargo run --profile fast -p nd_sim --features probes --example r39_people_probe -- [--hours N] <save.ron>...
//! ```

use glam::Vec2;
use nd_minds::{HybridMind, MockBackend};
use nd_sim::citizens::{Citizen, CitizenId, TravelMode};
use nd_sim::landscape::WATER_LEVEL;
use nd_sim::{Activity, MindProvider, World};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

const CELL: f32 = 16.0;

fn cell(p: Vec2) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32)
}

/// Cells with a way off the ground in or beside them.
fn raised_cells(w: &World) -> HashSet<(i32, i32)> {
    let mut out = HashSet::new();
    for (sid, s) in w.roads.alive_segments() {
        if !(s.bridge || s.viaduct || s.tunnel || w.roads.node(s.a).level.abs() > 0.3 || w.roads.node(s.b).level.abs() > 0.3) {
            continue;
        }
        let (a, b) = w.roads.segment_points(sid);
        let n = (a.distance(b) / 8.0).ceil().max(1.0) as i32;
        for i in 0..=n {
            let c = cell(a.lerp(b, i as f32 / n as f32));
            for dx in -2..=2 {
                for dy in -2..=2 {
                    out.insert((c.0 + dx, c.1 + dy));
                }
            }
        }
    }
    out
}

fn leg(c: &Citizen) -> Option<(Vec2, Vec2)> {
    match &c.activity {
        Activity::Traveling { path, idx, .. } if *idx < path.len() => Some((if *idx > 0 { path[*idx - 1] } else { c.pos }, path[*idx])),
        _ => None,
    }
}

fn what(c: &Citizen) -> String {
    let a = match &c.activity {
        Activity::Traveling { .. } => "travel",
        Activity::Idle => "idle",
        Activity::Waiting { .. } => "wait",
        Activity::Sitting { .. } => "sit",
        _ => "other",
    };
    format!("{}/{a}", if c.mode == TravelMode::Bike { "bike" } else { "foot" })
}

/// The ways and surfaces about a place.
fn about(w: &World, p: Vec2) {
    println!("== {p}: ground {:.2} landscape {:.2} decks {:?} water {:.1} lot {:?}", w.ground_height(p), w.landscape.height(p), w.ground.decks_at(p), w.landscape.water_distance(p), w.lots.iter().find(|(_, l)| nd_sim::geom::point_in_polygon(p, &l.polygon)).map(|(i, l)| (i, l.building)));
    for sid in w.roads.segments_near(p, 14.0) {
        let s = w.roads.segment(sid);
        let (a, b) = w.roads.segment_points(sid);
        let (t, q) = nd_sim::geom::project_on_segment(p, a, b);
        let (na, nb) = (w.roads.node(s.a), w.roads.node(s.b));
        println!("   {sid:?} {:?} {a}->{b} levels {:.1} {:.1} tunnel {} bridge {} viaduct {} half {:.1} d {:.1} z {:.2} (ends {:.2} {:.2}, ground there {:.2})", s.kind, na.level, nb.level, s.tunnel, s.bridge, s.viaduct, s.half_width(), q.distance(p), w.road_height(sid, t), w.road_height(sid, 0.0), w.road_height(sid, 1.0), w.ground_height(q));
    }
}

#[derive(Default)]
struct Tally {
    n: u64,
    who: HashSet<CitizenId>,
    at: BTreeMap<(i32, i32), u64>,
    sample: Vec<String>,
}

impl Tally {
    fn add(&mut self, w: &World, id: CitizenId, c: &Citizen, note: String) {
        self.n += 1;
        let fresh = self.who.insert(id);
        *self.at.entry(((c.pos.x / 40.0).round() as i32 * 40, (c.pos.y / 40.0).round() as i32 * 40)).or_default() += 1;
        if fresh && self.sample.len() < 8 {
            let (f, t) = leg(c).unwrap_or((c.pos, c.pos));
            self.sample.push(format!("{} day {} {} ({:.1},{:.1}) leg ({:.1},{:.1})->({:.1},{:.1}) {note}", c.name, w.clock.day(), w.clock.format_hhmm(), c.pos.x, c.pos.y, f.x, f.y, t.x, t.y));
        }
    }
}

/// Hulls of a kind under way (PT31-14, PT31-28).
#[derive(Default)]
struct Sea {
    ticks: u64,
    swim: u64,
    near: u64,
    pier: u64,
    shallow: u64,
    land: u64,
    empty: u64,
    at: Vec<String>,
}

fn hulls(w: &World, out: &mut BTreeMap<String, Sea>) {
    let way = w.fairways();
    let mut all: Vec<(String, Vec2, nd_sim::world::HullNeeds, Vec<Vec2>, bool)> = Vec::new();
    for s in w.ports.ships.values() {
        // (Its berths: where it starts, calls and ends.)
        let mut ends = vec![s.path[0], *s.path.last().unwrap()];
        ends.push(nd_sim::geom::point_along(&s.path, s.berth_s).0);
        all.push((format!("ship {:?}", s.kind), s.pose().0, s.kind.hull(), ends, false));
    }
    for b in w.boats.boats.values() {
        let Some(t) = &b.trip else { continue };
        let ends = vec![t.path[0], *t.path.last().unwrap()];
        all.push((format!("boat {:?}{}", b.kind, if b.mooring.is_private() { "" } else { " (city)" }), b.pose(1.0).0, b.kind.hull(), ends, b.mooring.is_private() && b.aboard.is_empty()));
    }
    for f in w.fishing.fleets.values() {
        for t in f.boats.iter().filter(|t| t.path.len() > 1) {
            let ends = vec![t.path[0], *t.path.last().unwrap()];
            all.push(("trawler".into(), t.pose_at(t.s).0, nd_sim::ports::ShipKind::FishingBoat.hull(), ends, false));
        }
    }
    for (kind, p, hull, ends, empty) in all {
        let s = out.entry(kind).or_default();
        s.ticks += 1;
        s.empty += empty as u64;
        let swim = way.swimmers(p, hull.beam * 0.5);
        s.swim += swim as u64;
        s.near += way.swimmers(p, 40.0) as u64;
        if ends.iter().all(|e| e.distance(p) > 60.0) {
            let (pier, shallow) = (way.at_pier(p, hull.beam * 0.5), way.too_shallow(p, hull.depth));
            s.pier += pier as u64;
            s.shallow += shallow as u64;
            s.land += (!w.landscape.is_water(p) && p.abs().max_element() < w.landscape.land_half()) as u64;
            if (swim || pier || shallow) && s.at.len() < 6 {
                s.at.push(format!("({:.0},{:.0}){}{}{}", p.x, p.y, if swim { " swim" } else { "" }, if pier { " pier" } else { "" }, if shallow { " shallow" } else { "" }));
            }
        }
    }
}

fn main() {
    let mut hours: u64 = 24;
    let mut cities: Vec<String> = Vec::new();
    let mut places: Vec<Vec2> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--hours" => hours = args.next().and_then(|v| v.parse().ok()).expect("--hours N"),
            "--at" => {
                let v: Vec<f32> = args.next().expect("--at x,y").split(',').map(|s| s.parse().unwrap()).collect();
                places.push(Vec2::new(v[0], v[1]));
            }
            _ => cities.push(a),
        }
    }
    if !places.is_empty() {
        for city in &cities {
            let w = World::read_save(city).unwrap();
            for &p in &places {
                about(&w, p);
            }
        }
        return;
    }
    for city in &cities {
        let mut minds: Box<dyn MindProvider> = Box::new(HybridMind::new(Box::new(MockBackend::default())));
        let mut w = World::read_save(city).unwrap_or_else(|e| panic!("{city}: {e}"));
        let (pop0, treas0) = (w.citizens.len(), w.economy.treasury);
        let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
        let mut times = Vec::new();
        let mut last: HashMap<CitizenId, (Vec2, f32, bool)> = HashMap::new();
        let mut key = None;
        let mut raised = HashSet::new();
        let mut seen = 0u64;
        // Workers with no home (or no household) at any time: ticks on
        // shift, and whether they ever were at work.
        let mut before: HashMap<CitizenId, (String, bool)> = HashMap::new();
        let mut sea: BTreeMap<String, Sea> = BTreeMap::new();
        let mut roofless: HashMap<CitizenId, (u32, bool, bool)> = HashMap::new();
        for _ in 0..hours * 60 {
            let t = Instant::now();
            w.tick(&mut *minds);
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            w.drain_events();
            for (id, c) in w.citizens.iter().filter(|(_, c)| c.work.is_some() && (c.home.is_none() || c.household.is_none())) {
                let e = roofless.entry(id).or_default();
                e.0 += w.on_shift(c, (w.clock.minute_of_day() / 60) as u8) as u32;
                e.1 |= matches!(c.activity, Activity::Working);
                e.2 |= c.household.is_none();
            }
            hulls(&w, &mut sea);
            for (id, c) in w.citizens.iter() {
                let doing: String = format!("{:?}", c.activity).chars().take(90).collect();
                let afoot = matches!(c.activity, Activity::Traveling { .. });
                if let Some((d, was)) = before.insert(id, (doing.clone(), afoot)) {
                    if afoot && !was && c.pos.abs().max_element() > 2500.0 {
                        tallies.entry("SET OUT ON FOOT FAR OUT".into()).or_default().add(&w, id, c, format!("before: {d}; now {doing}"));
                    }
                }
            }
            if !w.relief {
                continue;
            }
            if key != Some(w.walk.version) {
                key = Some(w.walk.version);
                raised = raised_cells(&w);
            }
            for (id, c) in w.citizens.iter() {
                if !c.is_visible() || c.inside.is_some() {
                    continue;
                }
                seen += 1;
                let k = what(c);
                let p = c.pos;
                let ground = w.ground_height(p);
                let wet = w.landscape.is_water(p);
                let decks = if raised.contains(&cell(p)) { w.ground.decks_at(p) } else { Vec::new() };
                // Nothing under them: no bank filled for a street, no deck, no
                // dock's or pleasure pier (a lot out over the water).
                if wet && ground < WATER_LEVEL && decks.is_empty() && w.pier_deck_at(p).is_none() && !w.citizen_in_tunnel(c) && !w.lots.values().any(|l| nd_sim::geom::point_in_polygon(p, &l.polygon)) {
                    let d = w.landscape.water_distance(p);
                    let trip = match &c.activity {
                        Activity::Traveling { to, purpose, path, idx } => format!("{purpose:?} to {:?} leg {idx} of {} (path from {:?} to {:?})", to.and_then(|b| w.buildings.get(b)).map(|b| b.name.clone()), path.len(), path.first(), path.last()),
                        a => format!("{a:?}").chars().take(80).collect(),
                    };
                    tallies.entry(format!("OVER WATER {k}")).or_default().add(&w, id, c, format!("water distance {d:.1}; {trip}"));
                }
                if !raised.contains(&cell(p)) {
                    last.insert(id, (p, ground, true));
                    continue;
                }
                let drawn = nd_sim::rider_pose::drawn_height(&w, c, p);
                let way = w.walker_way_height(c, p);
                let level = w.walker_level(c, p);
                let note = || format!("drawn {drawn:.1} ground {ground:.1} decks {decks:?} way {way:?} level {level:.1}");
                if let Activity::Traveling { path, idx, .. } = &c.activity {
                    if let Some(z) = w.path_height(c.mode, path, *idx, p) {
                        if (drawn - z.max(if wet && way.is_none() { WATER_LEVEL } else { f32::MIN })).abs() > 1.0 {
                            tallies.entry(format!("SIM AND DRAWING DIFFER {k}")).or_default().add(&w, id, c, format!("sim {z:.1} {}", note()));
                        }
                    }
                }
                // Something under their feet: the ground, a deck, a way.
                let near = |z: f32| (drawn - level - z).abs() < 1.0;
                let ways = || {
                    w.roads.segments_near(p, 14.0).into_iter().any(|sid| {
                        let (a, b) = w.roads.segment_points(sid);
                        near(w.road_height(sid, nd_sim::geom::project_on_segment(p, a, b).0))
                    })
                };
                if level == 0.0 && !near(ground) && !(wet && near(WATER_LEVEL)) && !decks.iter().any(|&d| near(d)) && w.pier_deck_at(p).is_none() && !ways() {
                    tallies.entry(format!("NOTHING UNDER THEIR FEET {k}")).or_default().add(&w, id, c, note());
                }
                if let Some(&(q, z, flat)) = last.get(&id) {
                    let d = q.distance(p);
                    if d < 25.0 && (drawn - z).abs() > if c.mode == TravelMode::Bike { 8.0 } else { 4.0 } && !(flat && near(ground)) {
                        tallies.entry(format!("JUMPED A LEVEL {k}")).or_default().add(&w, id, c, format!("from {z:.1} at ({:.1},{:.1}): {}", q.x, q.y, note()));
                    }
                }
                last.insert(id, (p, drawn, false));
                if !c.activity.is_traveling() && decks.iter().any(|d| (d - ground).abs() > 1.0) {
                    let on = if (drawn - ground).abs() > 1.0 { "on the deck" } else { "on the ground" };
                    tallies.entry(format!("STANDING where there is a deck, {on} {k}")).or_default().add(&w, id, c, note());
                }
            }
        }
        times.sort_by(f64::total_cmp);
        let mean = times.iter().sum::<f64>() / times.len().max(1) as f64;
        let (h, _) = w.fingerprint().expect("fingerprint");
        let cut: usize = w.buildings.values().filter(|b| w.home_cut_off(b)).map(|b| b.residents.len()).sum();
        println!("== {city}: residents of homes no walkway reaches {cut}, people stuck now {}", w.connectivity.stuck.len());
        let workers: Vec<_> = w.citizens.values().filter(|c| c.work.is_some()).collect();
        println!("== {city}: workers {} of whom with a measured trip to work {}", workers.len(), workers.iter().filter(|c| c.work_trip_minutes() > 0).count());
        let due: Vec<_> = roofless.values().filter(|e| e.0 >= 60).collect();
        println!("== {city}: workers with no home or household {} (no household {}); on shift an hour or more {}, of whom at work some time {}", roofless.len(), roofless.values().filter(|e| e.2).count(), due.len(), due.iter().filter(|e| e.1).count());
        for (k, s) in &sea {
            println!("== {city}: {k}: under way {} ticks, in a swimming area {}, within 40 m of one {}, at a pier {}, too shallow {}, on land {}, nobody aboard {}; e.g. {:?}", s.ticks, s.swim, s.near, s.pier, s.shallow, s.land, s.empty, s.at);
        }
        println!("== {city}: private boats {}, trips made (all time) {}, owners sent to the marina today {}", w.boats.boats.values().filter(|b| b.mooring.is_private()).count(), w.boats.boats.values().map(|b| b.trips).sum::<u32>(), w.boats.boarding_today);
        println!("== {city}: fingerprint {h:016x} | pop {pop0} -> {} | treasury {treas0:.0} -> {:.0} | tick mean {mean:.2} p95 {:.1} max {:.1} | person-ticks outdoors {seen}", w.citizens.len(), w.economy.treasury, times[(times.len() - 1) * 95 / 100], times[times.len() - 1]);
        for (k, t) in &tallies {
            let mut top: Vec<_> = t.at.iter().collect();
            top.sort_by(|a, b| b.1.cmp(a.1));
            println!("  {k}: {} person-ticks, {} people; worst {:?}", t.n, t.who.len(), top.iter().take(6).collect::<Vec<_>>());
            for s in &t.sample {
                println!("      {s}");
            }
        }
    }
}
