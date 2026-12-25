//! [r45-crowd] Do people take up room that is taken? Counts, on a save and at
//! the times of day given, everyone who is outdoors where the renderer draws
//! them (`nd_sim::rider_pose`, `nd_sim::standing`) against what is really
//! drawn there (the street, footbridge, ground, quay and wall meshes, and
//! the building meshes beside them):
//!
//! - pairs of people closer than 0.4 m at one level;
//! - people inside a wall or a building;
//! - bikes whose handlebars reach into a car, and people on foot in one;
//! - feet more than 5 cm above or below the surface they stand on;
//! - people who stand (not walk) in the road, or in a building's doorway;
//!
//! each split by what the people were doing: waiting to cross, queuing,
//! coming out of a station, walking, riding, sitting, standing around.
//!
//! ```text
//! cargo run --profile fast -p nd_procgen --example crowd_probe --features probes -- [options] <save.ron>...
//!   --at 08:16,12:00,18:00   the times to count at (the next time each comes)
//!   --minutes 5              count on this many minutes running, and give the mean
//!   --spots 5                the worst places of each count
//!   --near x,y,r             only people within r of a place, and list them
//!                            (as often as wanted)
//!   --rain-at hh:mm          a storm from then on
//!   --off 0.5                everyone whose feet are this far off, meters, and why
//!   --bridges                only walk every footbridge from street to street
//!                            and count where the feet are more than 3 cm off
//!   --bare                   riders where they are, not moved clear of cars
//! ```

use glam::{Vec2, Vec3};
use nd_minds::{HybridMind, MockBackend};
use nd_procgen::buildings::{generate_building, style_extras, BuildingRules};
use nd_procgen::street::{generate_street, StreetInput, StreetLayer};
use nd_procgen::{MeshData, Palette};
use nd_sim::citizens::TravelMode;
use nd_sim::world::Pose;
use nd_sim::{Activity, BuildingId, CitizenId, World};
use std::collections::{BTreeMap, HashMap};

/// People nearer each other than this stand inside one another.
const PAIR: f32 = 0.4;
/// Feet further off their surface than this float or sink.
const FEET: f32 = 0.05;
/// Feet this far over the ground are up on a deck or a stair.
const WELL_UP: f32 = 1.0;
/// A body's middle nearer a wall's face than this is in the wall.
const IN_WALL: f32 = 0.15;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
enum Doing {
    Station,
    Crossing,
    Queue,
    Line,
    Sit,
    Ride,
    Walk,
    Stand,
}
const DOING: [(Doing, &str); 8] = [
    (Doing::Station, "at a station's door"),
    (Doing::Crossing, "waiting to cross"),
    (Doing::Queue, "queuing on foot"),
    (Doing::Line, "in line on a bike"),
    (Doing::Sit, "sitting"),
    (Doing::Ride, "riding"),
    (Doing::Walk, "walking"),
    (Doing::Stand, "standing around"),
];

struct Body {
    who: String,
    pos: Vec2,
    heading: f32,
    /// The height of their feet (or wheels), absolute.
    feet: f32,
    doing: Doing,
    bike: bool,
    /// On a footbridge's stairs or deck.
    up: bool,
    /// Stood still through this minute.
    still: bool,
}

/// Triangles, binned by a 4 m cell.
struct Tris {
    bins: HashMap<(i32, i32), Vec<u32>>,
    pts: Vec<[Vec3; 3]>,
}

const CELL: f32 = 4.0;
fn cell(p: Vec2) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32)
}

impl Tris {
    fn new() -> Self {
        Self { bins: HashMap::new(), pts: Vec::new() }
    }

    /// Take in `m`'s triangles that `keep`s their normal, within `near`.
    fn add(&mut self, m: &MeshData, keep: impl Fn(Vec3) -> bool, near: &dyn Fn((i32, i32)) -> bool) {
        for t in m.indices.chunks_exact(3) {
            let v = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
            let n = (v[1] - v[0]).cross(v[2] - v[0]).normalize_or_zero();
            if n == Vec3::ZERO || !keep(n) {
                continue;
            }
            let (lo, hi) = v.iter().fold((Vec2::MAX, Vec2::MIN), |(a, b), p| (a.min(Vec2::new(p.x, p.z)), b.max(Vec2::new(p.x, p.z))));
            let ((i0, j0), (i1, j1)) = (cell(lo), cell(hi));
            let id = self.pts.len() as u32;
            let mut kept = false;
            for j in j0..=j1 {
                for i in i0..=i1 {
                    if near((i, j)) {
                        self.bins.entry((i, j)).or_default().push(id);
                        kept = true;
                    }
                }
            }
            if kept {
                self.pts.push(v);
            }
        }
    }

    fn heights(&self, p: Vec2, out: &mut Vec<f32>) {
        for &t in self.bins.get(&cell(p)).into_iter().flatten() {
            let [a, b, c] = self.pts[t as usize];
            let (a2, b2, c2) = (Vec2::new(a.x, a.z), Vec2::new(b.x, b.z), Vec2::new(c.x, c.z));
            let d = (b2 - a2).perp_dot(c2 - a2);
            if d.abs() < 1e-8 {
                continue;
            }
            let u = (p - a2).perp_dot(c2 - a2) / d;
            let v = (b2 - a2).perp_dot(p - a2) / d;
            if u >= -1e-4 && v >= -1e-4 && u + v <= 1.0 + 1e-4 {
                out.push(a.y + (b.y - a.y) * u + (c.y - a.y) * v);
            }
        }
    }

    /// How near `p` is to a face that stands across the height `y`.
    fn wall(&self, p: Vec2, y: f32) -> f32 {
        let mut best = f32::MAX;
        let (ci, cj) = cell(p);
        for i in ci - 1..=ci + 1 {
            for j in cj - 1..=cj + 1 {
                for &t in self.bins.get(&(i, j)).into_iter().flatten() {
                    let v = self.pts[t as usize];
                    let mut cut: Vec<Vec2> = Vec::with_capacity(2);
                    for k in 0..3 {
                        let (a, b) = (v[k], v[(k + 1) % 3]);
                        if (a.y - y) * (b.y - y) < 0.0 {
                            let q = a.lerp(b, (y - a.y) / (b.y - a.y));
                            cut.push(Vec2::new(q.x, q.z));
                        }
                    }
                    if let [a, b] = cut[..] {
                        best = best.min(nd_sim::roads::project_on_segment(p, a, b).1.distance(p));
                    }
                }
            }
        }
        best
    }

    /// Is `p` shut in by faces standing across the height `y` (a ray either
    /// way meets an odd number of them)?
    fn inside(&self, p: Vec2, y: f32) -> bool {
        let mut votes = 0;
        for a in [0.31f32, 1.87, 3.44, 5.02, 5.9] {
            let far = p + Vec2::from_angle(a) * 60.0;
            let mut seen: Vec<u32> = Vec::new();
            let mut hits: Vec<f32> = Vec::new();
            let steps = (60.0 / CELL * 2.0) as usize;
            for s in 0..=steps {
                for &t in self.bins.get(&cell(p.lerp(far, s as f32 / steps as f32))).into_iter().flatten() {
                    if seen.contains(&t) {
                        continue;
                    }
                    seen.push(t);
                    let v = self.pts[t as usize];
                    let mut cut: Vec<Vec2> = Vec::with_capacity(2);
                    for k in 0..3 {
                        let (a, b) = (v[k], v[(k + 1) % 3]);
                        if (a.y - y) * (b.y - y) < 0.0 {
                            let q = a.lerp(b, (y - a.y) / (b.y - a.y));
                            cut.push(Vec2::new(q.x, q.z));
                        }
                    }
                    if let [a, b] = cut[..] {
                        let (d, e) = (far - p, b - a);
                        let den = d.perp_dot(e);
                        if den.abs() > 1e-9 {
                            let (u, w) = ((a - p).perp_dot(e) / den, (a - p).perp_dot(d) / den);
                            if u > 0.0 && u < 1.0 && (0.0..1.0).contains(&w) {
                                hits.push(u * 60.0);
                            }
                        }
                    }
                }
            }
            votes += (hits.len() % 2 == 1) as i32;
        }
        votes >= 4
    }
}

/// Everything drawn that people stand on or against.
struct Drawn {
    ground: nd_procgen::drawn_ground::DrawnGround,
    floors: Tris,
    walls: Tris,
    houses: Tris,
    /// Their windows (single sheets, so no part of what shuts a house in).
    panes: Tris,
    built: std::collections::HashSet<BuildingId>,
}

/// The surfaces and walls drawn within `reach` cells of the people in `at`.
fn drawn(w: &World, at: &[Vec2], reach: i32) -> Drawn {
    let pal = Palette::default();
    let mut cells: std::collections::HashSet<(i32, i32)> = at.iter().map(|p| cell(*p)).collect();
    cells = cells.iter().flat_map(|&(i, j)| (-reach..=reach).map(move |d| (i + d, j))).collect();
    cells = cells.iter().flat_map(|&(i, j)| (-reach..=reach).map(move |d| (i, j + d))).collect();
    let near = |c: (i32, i32)| cells.contains(&c);
    let (mut floors, mut walls) = (Tris::new(), Tris::new());
    let heights: &[f32] = if w.relief { &w.road_z } else { &[] };
    let joined: Vec<(nd_sim::roads::NodeId, nd_sim::roads::NodeId)> = w.walk.footbridges.iter().filter_map(|f| f.path_join.map(|(_, r, n)| (r, n))).collect();
    let closed = w.closed_crosswalks();
    let midblock = w.midblock_zebras();
    let street = generate_street(&StreetInput { roads: &w.roads, net: &w.traffic.net, land_value: &w.land_value, palette: &pal, seed: w.config.seed, heights, inner: if w.relief { &w.road_inner } else { &[] }, layer: StreetLayer::Surface, closed: &closed, joined_ramps: &joined, keep_clear: &[], midblock: &midblock, floors: None });
    use nd_procgen::surface::Surface as S;
    for (s, m) in street.iter() {
        if matches!(s.base(), S::Asphalt | S::Paving | S::Concrete | S::Dirt | S::Paint | S::Gravel | S::Pavers | S::Tactile | S::Wood) {
            floors.add(m, |n| n.y > 0.7, &near);
        }
    }
    let bridges = nd_procgen::footbridge::footbridges(w, &pal);
    for (s, m) in bridges.iter() {
        if matches!(s.base(), S::Concrete | S::Paving | S::Metal) {
            floors.add(m, |n| n.y > 0.9, &near);
        }
    }
    let probe = nd_procgen::lot_ground::TerrainProbe::new(w);
    for g in nd_procgen::terrain::ground_works(w, &pal, &probe, &|| false).unwrap_or_default() {
        for (s, m) in g.iter() {
            if !s.is_glow() && s.base() != S::Glass {
                floors.add(m, |n| n.y > 0.7, &near);
                if matches!(s.base(), S::Concrete | S::Dirt | S::Brick | S::Stone) {
                    walls.add(m, |n| n.y.abs() < 0.3, &near);
                }
            }
        }
    }
    Drawn { ground: nd_procgen::drawn_ground::DrawnGround::new(w), floors, walls, houses: Tris::new(), panes: Tris::new(), built: Default::default() }
}

impl Drawn {
    /// Take in the meshes of the buildings on whose plots people stand.
    fn build_near(&mut self, w: &World, bodies: &[Body]) {
        let pal = Palette::default();
        let rules = BuildingRules::default();
        let mut on: HashMap<(i32, i32), Vec<Vec2>> = HashMap::new();
        for b in bodies {
            on.entry(((b.pos.x / 32.0).floor() as i32, (b.pos.y / 32.0).floor() as i32)).or_default().push(b.pos);
        }
        let ids: Vec<BuildingId> = w
            .buildings
            .iter()
            .filter(|(id, b)| !self.built.contains(id) && b.construction.is_none() && b.demolition.is_none())
            .filter(|(id, _)| {
                w.footprint(*id).is_some_and(|l| {
                    let (lo, hi) = nd_sim::geom::bounds(&l.polygon);
                    let c = |v: f32| (v / 32.0).floor() as i32;
                    (c(lo.y)..=c(hi.y)).flat_map(|j| (c(lo.x)..=c(hi.x)).map(move |i| (i, j))).any(|k| on.get(&k).is_some_and(|v| v.iter().any(|p| nd_sim::geom::point_in_polygon(*p, &l.polygon))))
                })
            })
            .map(|(id, _)| id)
            .collect();
        let all = |_: (i32, i32)| true;
        for id in ids {
            self.built.insert(id);
            let (Some(b), Some(lot)) = (w.buildings.get(id), w.footprint(id)) else { continue };
            let ex = style_extras(w, id, &[]);
            let g = generate_building(&lot, b.land_use, b.floors, b.tier, b.condition, b.seed, &rules, &pal, &ex);
            let pad = w.lot_pad(b.lot);
            for (s, m) in g.iter() {
                use nd_procgen::surface::Surface as S;
                if s.base() == S::Glass {
                    let mut m = m.clone();
                    m.positions.iter_mut().for_each(|p| p[1] += pad);
                    self.panes.add(&m, |n| n.y.abs() < 0.3, &all);
                }
                if s.is_glow() || matches!(s.base(), S::Glass | S::Metal | S::Foliage | S::Leaves | S::Bark | S::Net | S::Mulch) {
                    continue;
                }
                let mut m = m.clone();
                for p in m.positions.iter_mut() {
                    p[1] += pad;
                }
                if b.land_use != nd_sim::LandUse::Park {
                    self.houses.add(&m, |n| n.y.abs() < 0.3, &all);
                }
                // What is laid on the plot: lawns, paths, courts, decks, a
                // station's platform.
                let mut low = MeshData::default();
                for t in m.indices.chunks_exact(3) {
                    if t.iter().all(|&i| (m.positions[i as usize][1] - pad).abs() < 1.0) {
                        for &i in t {
                            low.indices.push(low.positions.len() as u32);
                            low.positions.push(m.positions[i as usize]);
                        }
                    }
                }
                self.floors.add(&low, |n| n.y > 0.8, &all);
            }
        }
    }

    /// The surface drawn nearest the height `feet` at `p`.
    fn floor(&self, w: &World, p: Vec2, feet: f32, buf: &mut Vec<f32>) -> f32 {
        buf.clear();
        self.floors.heights(p, buf);
        // Bare ground, a lot's lawn or yard: where nothing else is laid.
        let lie = self.ground.lie(w, p);
        let paved = buf.iter().any(|z| (z - lie).abs() < 0.6);
        if !paved {
            buf.push(lie);
            buf.push(lie + nd_procgen::depth::LOT_Y);
        }
        *buf.iter().min_by(|a, b| (**a - feet).abs().total_cmp(&(**b - feet).abs())).unwrap_or(&lie)
    }
}

/// Everyone outdoors as drawn `f` of the way through the tick.
fn bodies(w: &World, d: &Drawn, f: f32) -> Vec<Body> {
    let down = w.down_on_street();
    let homeless = w.homeless_households();
    let cars = nd_sim::rider_pose::road_cars(w);
    let doors: Vec<Vec2> = w.buildings.iter().filter(|(_, b)| b.metro || b.rail.is_some()).filter_map(|(id, _)| w.building_entrance(id)).collect();
    let mut out = Vec::new();
    for (id, c) in w.citizens.iter() {
        if !c.is_visible() || w.citizen_in_tunnel(c) {
            continue;
        }
        let mut at = nd_sim::rider_pose::drawn_among(w, id, c, &cars, f);
        let (pos, heading) = (at.pos, at.heading);
        let pose = w.pose_among(id, &down, &homeless);
        let ride = c.mode == TravelMode::Bike && c.activity.is_traveling();
        let wheeled = ride && w.wheeling_bike(id);
        let mut pos = pos;
        if pose == Pose::Lying && down.contains(&id) {
            pos += Vec2::new(-c.heading.sin(), c.heading.cos()) * 2.6;
        }
        let side = if ride && !wheeled { w.rider_side(id) } else { 0.0 };
        pos += Vec2::from_angle(heading).perp() * side;
        let bare = BARE.load(std::sync::atomic::Ordering::Relaxed);
        if ride && !wheeled && !bare {
            pos += nd_sim::rider_pose::clear_of_cars(&cars, pos, heading, side);
        }
        at.pos = pos;
        let foot = w.footing(c, &at);
        let ground = d.ground.lie(w, pos);
        let feet = foot.way.unwrap_or(ground) + if pose == Pose::Bench { 0.02 } else { foot.top };
        let (walker, rider) = (w.peds.walkers.get(&id), w.peds.riders.get(&id));
        let doing = match &c.activity {
            Activity::Sitting { .. } => Doing::Sit,
            Activity::Waiting { .. } => Doing::Queue,
            Activity::Traveling { .. } if ride => match rider {
                Some(r) if r.waiting.is_some() => Doing::Crossing,
                Some(r) if r.queue > 0 || r.held > 0 => Doing::Line,
                _ => Doing::Ride,
            },
            Activity::Traveling { .. } if walker.is_some_and(|k| k.waiting.is_some()) => Doing::Crossing,
            Activity::Traveling { .. } | Activity::Passenger { .. } => {
                if doors.iter().any(|q| q.distance(pos) < 8.0) { Doing::Station } else { Doing::Walk }
            }
            _ => Doing::Stand,
        };
        out.push(Body { who: format!("{id:?}"), pos, heading, feet, doing, bike: ride && !wheeled, up: feet > ground + WELL_UP, still: c.pos.distance(c.prev_pos) < 0.3 });
    }
    for (id, t) in w.tourism.tourists.iter() {
        if !t.is_visible() {
            continue;
        }
        let at = t.drawn_among(&cars, f);
        let foot = w.visitor_footing(t, &at);
        let ground = d.ground.lie(w, at.pos);
        let feet = foot.top + foot.way.unwrap_or(ground);
        let doing = if matches!(t.state, nd_sim::tourism::TouristState::Walking { .. }) { Doing::Walk } else { Doing::Stand };
        out.push(Body { who: format!("{id:?}"), pos: at.pos, heading: at.heading, feet, doing, bike: false, up: feet > ground + WELL_UP, still: t.pos.distance(t.prev_pos) < 0.3 });
    }
    out
}

#[derive(Default)]
struct Tally {
    n: BTreeMap<Doing, usize>,
    at: Vec<(Vec2, Doing, String)>,
}

impl Tally {
    fn add(&mut self, p: Vec2, d: Doing, what: impl FnOnce() -> String) {
        *self.n.entry(d).or_default() += 1;
        self.at.push((p, d, what()));
    }
    fn total(&self) -> usize {
        self.n.values().sum()
    }
    fn line(&self, minutes: usize) -> String {
        let per = |n: usize| n as f32 / minutes as f32;
        let by: Vec<String> = DOING.iter().filter_map(|(d, l)| self.n.get(d).map(|n| format!("{l} {:.1}", per(*n)))).collect();
        format!("{:8.1}   {}", per(self.total()), by.join(", "))
    }
    /// The places with most of them, 12 m apart.
    fn spots(&self, minutes: usize, most: usize) {
        let mut left: Vec<&(Vec2, Doing, String)> = self.at.iter().collect();
        for _ in 0..most {
            if left.is_empty() {
                return;
            }
            let mut bins: HashMap<(i32, i32), usize> = HashMap::new();
            for (p, _, _) in left.iter().copied() {
                *bins.entry(((p.x / 12.0).floor() as i32, (p.y / 12.0).floor() as i32)).or_default() += 1;
            }
            let (&k, _) = bins.iter().max_by_key(|(k, n)| (**n, **k)).unwrap();
            let c = Vec2::new((k.0 as f32 + 0.5) * 12.0, (k.1 as f32 + 0.5) * 12.0);
            let here: Vec<&&(Vec2, Doing, String)> = left.iter().filter(|x| x.0.distance(c) < 12.0).collect();
            let mut by: BTreeMap<Doing, usize> = BTreeMap::new();
            here.iter().for_each(|x| *by.entry(x.1).or_default() += 1);
            let mean = here.iter().map(|x| x.0).sum::<Vec2>() / here.len() as f32;
            let by: Vec<String> = DOING.iter().filter_map(|(d, l)| by.get(d).map(|n| format!("{l} {:.1}", *n as f32 / minutes as f32))).collect();
            println!("      {:6.1} at ({:.0},{:.0}): {} | e.g. {}", here.len() as f32 / minutes as f32, mean.x, mean.y, by.join(", "), here[here.len() / 2].2);
            left.retain(|x| x.0.distance(c) >= 12.0);
        }
    }
}

/// Every pair closer than `PAIR` at one level.
fn pairs_of(all: &[Body], out: &mut Tally) {
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (k, b) in all.iter().enumerate() {
        grid.entry(cell(b.pos)).or_default().push(k);
    }
    for (k, a) in all.iter().enumerate() {
        let (ci, cj) = cell(a.pos);
        for i in ci - 1..=ci + 1 {
            for j in cj - 1..=cj + 1 {
                for &m in grid.get(&(i, j)).into_iter().flatten() {
                    let b = &all[m];
                    let gap = a.pos.distance(b.pos);
                    if m > k && gap < PAIR && (a.feet - b.feet).abs() < 1.5 {
                        out.add(a.pos, a.doing.min(b.doing), || format!("{} {:?} and {} {:?}, {gap:.2} m", a.who, a.doing, b.who, b.doing));
                    }
                }
            }
        }
    }
}

fn dist_seg(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> f32 {
    let p = |q: Vec2, s: Vec2, e: Vec2| nd_sim::roads::project_on_segment(q, s, e).1.distance(q);
    let (r, s) = (b - a, d - c);
    let den = r.perp_dot(s);
    if den.abs() > 1e-9 {
        let (t, u) = ((c - a).perp_dot(s) / den, (c - a).perp_dot(r) / den);
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            return 0.0;
        }
    }
    p(a, c, d).min(p(b, c, d)).min(p(c, a, b)).min(p(d, a, b))
}

/// A car on the road or at the curb: front, unit heading, length, half width,
/// height, what it does, and whether it has stood there all through the tick.
type Car = (Vec2, Vec2, f32, f32, f32, &'static str, bool);

/// Every car on the road and at the curb, by the cells it reaches into.
fn cars(w: &World) -> HashMap<(i32, i32), Vec<Car>> {
    let mut m: HashMap<(i32, i32), Vec<Car>> = HashMap::new();
    let mut add = |front: Vec2, fwd: Vec2, len: f32, half: f32, z: f32, what: &'static str, stood: bool| {
        let (a, b) = (cell(front.min(front - fwd * len) - Vec2::ONE), cell(front.max(front - fwd * len) + Vec2::ONE));
        for i in a.0..=b.0 {
            for j in a.1..=b.1 {
                m.entry((i, j)).or_default().push((front, fwd, len, half, z, what, stood));
            }
        }
    };
    for (_, c) in w.traffic.cars.iter() {
        if !c.entering && !w.car_in_tunnel(c) {
            // Mirrors aside, a drawn body is a little narrower than its lane.
            add(c.pos, Vec2::from_angle(c.heading), c.length(), nd_sim::traffic::hazard_width(c) * 0.5, w.car_height_at(c, c.pos), if c.v < 0.3 { "standing" } else { "moving" }, c.stalled >= 4.0);
        }
    }
    for (_, c) in w.vehicles.cars.iter() {
        if let Some(s) = c.spot().filter(|s| s.kind.on_street()) {
            let fwd = Vec2::from_angle(s.heading);
            add(s.pos + fwd * 2.4, fwd, 4.8, 0.9, w.surface_height_near(s.pos, w.ground_height(s.pos)), "parked", true);
        }
    }
    m
}

/// Do the handlebars of the bike `b` reach into the car?
fn bars_in(b: &Body, &(front, cf, len, half, z, ..): &Car) -> bool {
    let fwd = Vec2::from_angle(b.heading);
    let bar = b.pos + fwd * 0.35;
    let (h0, h1) = (bar - fwd.perp() * 0.3, bar + fwd.perp() * 0.3);
    let into = |p: Vec2| {
        let rel = p - front;
        let along = rel.dot(cf);
        along < 0.0 && along > -len && rel.dot(cf.perp()).abs() < half
    };
    let edge = |s: f32| dist_seg(h0, h1, front + cf.perp() * s * half, front - cf * len + cf.perp() * s * half) < 1e-3;
    (z - b.feet).abs() <= 2.0 && (into(h0) || into(h1) || edge(1.0) || edge(-1.0))
}

/// Does `b`, on foot, stand or walk in the car?
fn body_in(b: &Body, &(front, cf, len, half, z, ..): &Car) -> bool {
    let rel = b.pos - front;
    (z - b.feet).abs() <= 2.0 && (-len..0.0).contains(&rel.dot(cf)) && rel.dot(cf.perp()).abs() < half
}

/// Why the feet of `b` are off what is drawn there.
fn why_off(w: &World, b: &Body, off: f32) {
    let p = b.pos;
    let Some((_, c)) = w.citizens.iter().find(|(id, _)| format!("{id:?}") == b.who) else {
        println!("   {} {:?} at ({:.2},{:.2}), feet {:.2} ({off:+.2} m)", b.who, b.doing, p.x, p.y, b.feet);
        return;
    };
    println!("   {} {:?} at ({:.2},{:.2}), feet {:.2} ({off:+.2} m) | {} | level {:?}, ground {:.2}, paved {:?}, at grade {:?}", b.who, b.doing, p.x, p.y, b.feet, c.activity.label(), w.person_level(c, p), w.ground_height(p), w.paved_at(p, w.ground_height(p)), w.ground_footing(p));
    if let nd_sim::citizens::Activity::Traveling { path, idx, .. } = &c.activity {
        println!("      leg ends {:?}", path[idx.saturating_sub(1)..].iter().take(2).map(|q| (*q, w.walk.stands_on(*q))).collect::<Vec<_>>());
    }
    for sid in w.roads.segments_near(p, 14.0) {
        let (s, (a, e)) = (w.roads.segment(sid), w.roads.segment_points(sid));
        let (t, q) = nd_sim::geom::project_on_segment(p, a, e);
        let to_edge = q.distance(p) - s.half_width();
        if to_edge < 5.0 {
            println!("      way {sid:?} {:?} from ({:.1},{:.1}) to ({:.1},{:.1}): half {:.1}, {to_edge:.2} m off its edge at {t:.2}, height {:.2} ({:.2} to {:.2}), viaduct {} bridge {}", s.kind, a.x, a.y, e.x, e.y, s.half_width(), w.road_height(sid, t), w.road_height(sid, 0.0), w.road_height(sid, 1.0), s.viaduct, s.bridge);
        }
    }
}

/// Riders where they are, not pushed clear of the cars as they are drawn
/// (`rider_pose::clear_of_cars`).
static BARE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn main() {
    let (mut at, mut minutes, mut most, mut saves) = (vec![8 * 60 + 16, 12 * 60, 18 * 60], 5usize, 5usize, Vec::new());
    let mut near: Vec<(Vec2, f32)> = Vec::new();
    let mut rain: Option<u32> = None;
    let mut show = f32::INFINITY;
    let mut bridges = false;
    let hm = |s: &str| {
        let v: Vec<u32> = s.split(':').filter_map(|x| x.parse().ok()).collect();
        v[0] * 60 + v.get(1).copied().unwrap_or(0)
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = || args.next().expect("a value");
        match a.as_str() {
            "--at" => at = val().split(',').map(hm).collect(),
            "--minutes" => minutes = val().parse().expect("minutes"),
            "--spots" => most = val().parse().expect("spots"),
            "--rain-at" => rain = Some(hm(&val())),
            "--off" => show = val().parse().expect("meters"),
            "--bridges" => bridges = true,
            "--bare" => BARE.store(true, std::sync::atomic::Ordering::Relaxed),
            "--near" => {
                let v: Vec<f32> = val().split(',').filter_map(|x| x.parse().ok()).collect();
                near.push((Vec2::new(v[0], v[1]), v[2]));
            }
            _ => saves.push(a),
        }
    }
    for save in &saves {
        let mut w = World::read_save(save).unwrap_or_else(|e| panic!("{save}: {e}"));
        let mut minds = HybridMind::new(Box::new(MockBackend::default()));
        let name = std::path::Path::new(save).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if bridges {
            let (looked, off) = nd_procgen::footbridge::feet_off_the_bridges(&w);
            println!("== {name}: {} footbridges, {looked} places looked at, {} more than 3 cm off", w.walk.footbridges.len(), off.len());
            let mut t = Tally::default();
            for (p, d, _) in &off {
                t.add(Vec2::new(p.x, p.z), Doing::Walk, || format!("feet at {:.2}, {d:.2} m off", p.y));
            }
            t.spots(1, most);
            continue;
        }
        // The next times of day, in the order they come.
        let now = w.clock.minute_of_day() as u32;
        let mut due: Vec<u32> = at.iter().map(|m| (m + 1440 - now) % 1440).collect();
        due.sort();
        let t0 = w.clock.tick;
        for d in due {
            while w.clock.tick - t0 < d as u64 {
                w.tick(&mut minds);
                w.drain_events();
                if rain == Some(w.clock.minute_of_day() as u32) {
                    (w.weather.cloud, w.weather.wind) = (1.0, 0.7);
                    (w.weather.spell, w.weather.spell_hours) = (nd_sim::weather::Spell::Storm, 12);
                }
            }
            let (mut pairs, mut wall, mut house, mut bikes, mut feet) = (Tally::default(), Tally::default(), Tally::default(), Tally::default(), Tally::default());
            let (mut half, mut road_stand, mut door, mut in_line) = (Tally::default(), Tally::default(), Tally::default(), Tally::default());
            let (mut foot_car, mut foot_mid, mut bikes_mid) = (Tally::default(), Tally::default(), Tally::default());
            let mut outdoors: BTreeMap<Doing, usize> = BTreeMap::new();
            let mut by_car: BTreeMap<(&str, &str), usize> = BTreeMap::new();
            let (mut dense, mut packed) = ((0usize, Vec2::ZERO), (0usize, Vec2::ZERO));
            let mut d: Option<Drawn> = None;
            let start = (w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60);
            let mut buf = Vec::new();
            let mut doors: HashMap<(i32, i32), Vec<Vec2>> = HashMap::new();
            for q in w.buildings.keys().filter_map(|id| w.building_entrance(id)) {
                let (i, j) = cell(q);
                for k in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (i + a, j + b))) {
                    doors.entry(k).or_default().push(q);
                }
            }
            let mut were: std::collections::HashMap<usize, std::collections::HashSet<String>> = std::collections::HashMap::new();
            for minute in 0..minutes {
                if minute > 0 {
                    w.tick(&mut minds);
                    w.drain_events();
                }
                let places: Vec<Vec2> = w.citizens.values().filter(|c| c.inside.is_none()).map(|c| c.pos).chain(w.tourism.tourists.values().map(|t| t.pos)).collect();
                // As far as a bike goes in the minutes counted, and on the
                // plots where people are now. (The floors were laid where
                // people stood in the first minute: whoever moved on had none
                // under them, and counted as off by a sidewalk's height.)
                let x = d.get_or_insert_with(|| drawn(&w, &places, 2 + (minutes as i32 - 1) * (18.0 / CELL).ceil() as i32));
                let b = bodies(&w, x, 1.0);
                x.build_near(&w, &b);
                let dr = d.as_ref().unwrap();
                let mut all = bodies(&w, dr, 1.0);
                let kept = |b: &Body| near.is_empty() || near.iter().any(|(p, r)| b.pos.distance(*p) < *r);
                all.retain(kept);
                for b in &all {
                    *outdoors.entry(b.doing).or_default() += 1;
                    if matches!(b.doing, Doing::Line | Doing::Crossing) {
                        in_line.add(b.pos, b.doing, || format!("{} at ({:.1},{:.1})", b.who, b.pos.x, b.pos.y));
                    }
                }
                // Pairs, at the end of the minute and halfway through it.
                pairs_of(&all, &mut pairs);
                let mut mid = bodies(&w, dr, 0.5);
                mid.retain(kept);
                pairs_of(&mid, &mut half);
                // Most within 25 m and within 5 m of anybody.
                if minute == 0 {
                    let mut wide: HashMap<(i32, i32), Vec<Vec2>> = HashMap::new();
                    for b in &all {
                        wide.entry(((b.pos.x / 25.0).floor() as i32, (b.pos.y / 25.0).floor() as i32)).or_default().push(b.pos);
                    }
                    for b in &all {
                        let k = ((b.pos.x / 25.0).floor() as i32, (b.pos.y / 25.0).floor() as i32);
                        let count = |r: f32| (-1..=1).flat_map(|i| (-1..=1).map(move |j| (k.0 + i, k.1 + j))).filter_map(|c| wide.get(&c)).flatten().filter(|p| p.distance(b.pos) < r).count();
                        let (n25, n5) = (count(25.0), count(5.0));
                        if n25 > dense.0 {
                            dense = (n25, b.pos);
                        }
                        if n5 > packed.0 {
                            packed = (n5, b.pos);
                        }
                    }
                }
                let road = cars(&w);
                // In a car that stood there all minute: on foot, at the end of
                // the minute and half way through it, and bikes half way.
                for (people, bike, t) in [(&all, false, &mut foot_car), (&mid, false, &mut foot_mid), (&mid, true, &mut bikes_mid)] {
                    for b in people.iter().filter(|b| b.bike == bike) {
                        if let Some(c) = road.get(&cell(b.pos)).into_iter().flatten().find(|c| c.6 && if bike { bars_in(b, c) } else { body_in(b, c) }) {
                            t.add(b.pos, b.doing, || format!("{} at ({:.1},{:.1}) in a {} car at ({:.1},{:.1})", b.who, b.pos.x, b.pos.y, c.5, c.0.x, c.0.y));
                        }
                    }
                }
                for b in &all {
                    // In a wall, or a building's.
                    let body = b.feet + 0.6;
                    let gap = dr.walls.wall(b.pos, body);
                    if gap < IN_WALL {
                        wall.add(b.pos, b.doing, || format!("{} at ({:.1},{:.1}), {gap:.2} m from a face", b.who, b.pos.x, b.pos.y));
                    }
                    if dr.houses.wall(b.pos, body).min(dr.panes.wall(b.pos, body)) < IN_WALL || dr.houses.inside(b.pos, body) {
                        house.add(b.pos, b.doing, || format!("{} at ({:.1},{:.1})", b.who, b.pos.x, b.pos.y));
                    }
                    // Standing in the road (its bike lane too), or in a door.
                    if b.still && !b.bike && !b.up && b.doing != Doing::Sit {
                        if w.roads.asphalt_at(b.pos, 0.0, |_| false).is_some() {
                            road_stand.add(b.pos, b.doing, || format!("{} at ({:.1},{:.1})", b.who, b.pos.x, b.pos.y));
                        }
                        // (Whoever sets off from a door stands in it that minute.)
                        let waits = matches!(b.doing, Doing::Queue | Doing::Crossing | Doing::Stand);
                        if waits && doors.get(&cell(b.pos)).into_iter().flatten().any(|q| q.distance(b.pos) < 0.8) {
                            door.add(b.pos, b.doing, || format!("{} at ({:.1},{:.1})", b.who, b.pos.x, b.pos.y));
                        }
                    }
                    // Handlebars in a car.
                    if b.bike {
                        if let Some(&(front, cf, len, _, _, what, _)) = road.get(&cell(b.pos)).into_iter().flatten().find(|c| bars_in(b, c)) {
                            let fwd = Vec2::from_angle(b.heading);
                            *by_car.entry((what, if cf.dot(fwd) > 0.7 { "along" } else if cf.dot(fwd) < -0.7 { "head on" } else { "across" })).or_default() += 1;
                            let rel = b.pos - front;
                            let turned = cf.perp_dot(fwd).atan2(cf.dot(fwd)).to_degrees();
                            bikes.add(b.pos, b.doing, || format!("{} at ({:.1},{:.1}) in a {what} car {len:.1} m long at ({:.1},{:.1}): {:.1} m behind its front, {:+.2} m right of its middle, turned {turned:.0} degrees", b.who, b.pos.x, b.pos.y, front.x, front.y, -rel.dot(cf), rel.dot(cf.perp())));
                        }
                    }
                    // Feet.
                    let floor = dr.floor(&w, b.pos, b.feet, &mut buf);
                    let off = b.feet - floor;
                    if off.abs() > FEET {
                        feet.add(b.pos, b.doing, || format!("{} {off:+.2} m{}", b.who, if b.up { " up on something" } else { "" }));
                        if minute == 0 && off.abs() > show {
                            why_off(&w, b, off);
                        }
                    }
                }
                for (k, (p, r)) in near.iter().enumerate() {
                    let here: std::collections::HashSet<String> = all.iter().filter(|b| b.pos.distance(*p) < *r).map(|b| b.who.clone()).collect();
                    let line = all.iter().filter(|b| b.pos.distance(*p) < *r && matches!(b.doing, Doing::Line | Doing::Crossing)).count();
                    if let Some(last) = were.get(&k) {
                        println!("   flow {:02}:{:02} within {r} m of ({:.0},{:.0}): {} there, {line} of them waiting; {} came, {} left", w.clock.hour(), w.clock.minute_of_day() % 60, p.x, p.y, here.len(), here.difference(last).count(), last.difference(&here).count());
                    }
                    were.insert(k, here);
                }
                for (p, r) in near.iter().filter(|_| minute == 0) {
                    println!("-- {name} {:02}:{:02}, within {r} m of ({:.0},{:.0}):", w.clock.hour(), w.clock.minute_of_day() % 60, p.x, p.y);
                    for b in all.iter().filter(|b| b.pos.distance(*p) < *r) {
                        let more = w.citizens.iter().find(|(id, _)| format!("{id:?}") == b.who).map(|(id, c)| {
                            let wait = w.peds.walkers.get(&id).and_then(|k| k.waiting).map(|(cr, _, t)| (cr, w.clock.tick - t));
                            let ride = w.peds.riders.get(&id).map(|r| (r.waiting.map(|(k, t)| (k, w.clock.tick - t)), r.queue, r.held));
                            let way = if let nd_sim::citizens::Activity::Traveling { path, idx, .. } = &c.activity {
                                path[idx.saturating_sub(1)..].iter().take(6).map(|p| format!("({:.1},{:.1}){}", p.x, p.y, if w.walk.lifted_at_node(*p).is_some() { format!("*{:.1}", w.walk.level_at_node(*p)) } else { String::new() })).collect::<Vec<_>>().join(" ")
                            } else {
                                String::new()
                            };
                            format!("{} | sim at ({:.2},{:.2}) up {:.2} | waits {wait:?} ride {ride:?} | {:?} | {:?} | way {way}", c.activity.label(), c.pos.x, c.pos.y, c.up, c.transit.map(|t| t.leg), c.thought)
                        });
                        let off = b.feet - dr.floor(&w, b.pos, b.feet, &mut buf);
                        println!("   {} {:?} at ({:.2},{:.2}) facing {:.2}, feet {:.2} ({off:+.2} m) | {}", b.who, b.doing, b.pos.x, b.pos.y, b.heading, b.feet, more.unwrap_or_default());
                    }
                    // Whose ground it is.
                    for l in w.lots.values().filter(|l| nd_sim::geom::distance_to_outline(*p, &l.polygon) < 4.0) {
                        let inside = nd_sim::geom::point_in_polygon(*p, &l.polygon);
                        println!("   lot {:?} {}, its line {:.2} m away{}, door at ({:.1},{:.1}): {}", l.land_use, l.building.and_then(|b| w.buildings.get(b)).map_or("empty", |b| &b.name), nd_sim::geom::distance_to_outline(*p, &l.polygon), if inside { ", inside" } else { "" }, l.entrance().x, l.entrance().y, l.polygon.iter().map(|q| format!("{:.1},{:.1}", q.x, q.y)).collect::<Vec<_>>().join(" "));
                    }
                    // What controls the crossings here, and what they see.
                    for (k, c) in w.walk.crossings.iter().enumerate().filter(|(_, c)| c.mid.distance(*p) < *r + 12.0) {
                        let (gap, driver, held) = w.crossing_wait_why(k as u32);
                        let (a, b) = (w.walk.nodes[c.a as usize].pos, w.walk.nodes[c.b as usize].pos);
                        println!("   crossing {k} {:?} from ({:.1},{:.1}) to ({:.1},{:.1}), {} lanes, closed {} shut {} button {}, signal {:?}: gap {gap:.1} s, a driver stands {driver}, held by it {held}", c.kind, a.x, a.y, b.x, b.y, c.lanes, c.closed, c.shut, c.button, w.peds.crossings.get(k).and_then(|i| i.signal));
                    }
                }
            }
            let out: usize = outdoors.values().sum();
            let wet = w.weather.rain.cue.map_or(String::new(), |c| format!(" ({c:?} for {} min)", w.clock.tick - w.weather.rain.since));
            println!("== {name} day {} {:02}:{:02}, mean of {minutes} min{wet}: {:.0} outdoors of {} people ({}); most within 25 m {} at ({:.0},{:.0}), within 5 m {} at ({:.0},{:.0})", start.0 + 1, start.1, start.2, out as f32 / minutes as f32, w.citizens.len(), DOING.iter().filter_map(|(d, l)| outdoors.get(d).map(|n| format!("{l} {:.0}", *n as f32 / minutes as f32))).collect::<Vec<_>>().join(", "), dense.0, dense.1.x, dense.1.y, packed.0, packed.1.x, packed.1.y);
            // The bikes on the beaches, by what their owners do.
            let sand: Vec<_> = w.lots.values().filter(|l| l.shore.beach).collect();
            let mut left: BTreeMap<String, usize> = BTreeMap::new();
            for id in w.vehicles.bikes.bikes.keys() {
                let at = w.vehicles.bikes.parked_pos(*id).filter(|p| sand.iter().any(|l| nd_sim::geom::point_in_polygon(*p, &l.polygon)));
                if let Some(c) = at.and_then(|_| w.citizens.get(*id)) {
                    let roof = if w.parks.under_roofs.iter().any(|x| x.0 == *id) { ", for a roof" } else { "" };
                    *left.entry(format!("{} by {:?}{roof}", c.activity.label(), c.mode)).or_default() += 1;
                }
            }
            println!("   bikes on the beaches      {}: {}", left.values().sum::<usize>(), left.iter().map(|(l, n)| format!("{l} {n}")).collect::<Vec<_>>().join(", "));
            for (label, t) in [("pairs closer than 0.4 m", &pairs), ("pairs, mid-minute", &half), ("in a wall", &wall), ("in a building", &house), ("standing in the road", &road_stand), ("standing in a doorway", &door), ("handlebars in a car", &bikes), ("handlebars, mid-minute", &bikes_mid), ("on foot in a car", &foot_car), ("on foot, mid-minute", &foot_mid), ("feet off by > 5 cm", &feet), ("in line or waiting to cross", &in_line)] {
                println!("   {label:24} {}", t.line(minutes));
                t.spots(minutes, most);
            }
            println!("      cars the handlebars are in: {}", by_car.iter().map(|((a, b), n)| format!("{a} {b} {:.1}", *n as f32 / minutes as f32)).collect::<Vec<_>>().join(", "));
            // How far off the feet are.
            let mut bands = [0usize; 5];
            for (_, _, s) in &feet.at {
                let off: f32 = s.split_whitespace().nth(1).and_then(|x| x.parse().ok()).unwrap_or(0.0);
                bands[[0.12, 0.2, 0.5, 1.5].iter().position(|b| off.abs() < *b).unwrap_or(4)] += 1;
            }
            println!("      by size: < 12 cm {:.1}, < 20 cm {:.1}, < 50 cm {:.1}, < 1.5 m {:.1}, more {:.1}", bands[0] as f32 / minutes as f32, bands[1] as f32 / minutes as f32, bands[2] as f32 / minutes as f32, bands[3] as f32 / minutes as f32, bands[4] as f32 / minutes as f32);
        }
    }
}

#[allow(dead_code)]
type Id = CitizenId;
