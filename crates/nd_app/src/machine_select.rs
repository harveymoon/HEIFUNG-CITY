//! [r34-builders] Site machines and site crews as things to select (Harvey,
//! 2026-12-01: "i cant click the excivator or the people", "do we have a
//! crane operator? i cant click cranes").
//!
//! - **One pick and one card** for the machines on a job ([`SiteMachine`]):
//!   a building site's tower crane, a ground clean-up's excavators, and the
//!   clean-up's fenced ground itself. [`pick_ray`] tests the crane's mast
//!   and jib and the excavators' bodies along the click's ray;
//!   [`pick_ground`] the fenced dig. The inspector card is
//!   `ui/inspector/machine.rs`.
//! - **The crews at work, drawn where they work** ([`crew_spots`]): the
//!   sim has a site's or a clean-up's crew inside the job while at work
//!   (real citizens of a contractor, or labourers a firm from out of town
//!   hired at the gate); here each gets a spot where the site as drawn
//!   has room, in the yard or up on the deck being worked, or on the dig
//!   front (by an excavator if one got in), which the people renderer draws
//!   them at with their own figure and the click picks them at. The hybrid
//!   rule: the sim decides who is there; the drawing only places them.
//! - **The operators in their cabs** ([`cab_seats`]): the crane's operator
//!   (`World::crane_operator`), up in its seat while at work on the site,
//!   and each excavator's driver (one of the clean-up's crew), placed in
//!   the cab as the crane slews and the excavator swings (the animation
//!   systems write where the cabs are each frame).

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use bevy::math::Vec3;
use nd_sim::world::CleanupJob;
use nd_sim::zoning::Lot;
use nd_sim::{BuildingId, CitizenId, LandUse, Vec2 as SVec2, World};

/// A machine on a job, or a clean-up's ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SiteMachine {
    /// The tower crane over a building site (by the site).
    Crane(BuildingId),
    /// Excavator `k` of a ground clean-up (by the job's id).
    Excavator(u32, u8),
    /// A ground clean-up's fenced dig.
    Cleanup(u32),
}

/// A tower crane as drawn this frame (`render::buildings::animate_cranes`).
#[derive(Clone, Copy, Debug)]
pub struct CraneSeen {
    pub site: BuildingId,
    /// The mast's foot (x, z) and the slewing ring's height (world y).
    pub pos: SVec2,
    pub top: f32,
    /// Jib and counter-jib lengths (m).
    pub jib: f32,
    pub counter: f32,
    /// World heading of the jib now (with its slew), radians from +x to +z.
    pub heading: f32,
}

/// The tower cranes drawn this frame.
pub static CRANES: Mutex<Vec<CraneSeen>> = Mutex::new(Vec::new());

/// Where each operator sits in a cab this frame: the cab floor (world)
/// and the way they face. Cranes and excavators write their own halves.
pub static CRANE_CABS: Mutex<Vec<(CitizenId, Vec3, f32)>> = Mutex::new(Vec::new());
pub static DIGGER_CABS: Mutex<Vec<(CitizenId, Vec3, f32)>> = Mutex::new(Vec::new());

/// Everyone in a cab now, with the cab floor's height and their heading.
pub fn cab_seats() -> HashMap<CitizenId, (Vec3, f32)> {
    let mut out = HashMap::new();
    for m in [&CRANE_CABS, &DIGGER_CABS] {
        if let Ok(v) = m.lock() {
            out.extend(v.iter().map(|(c, p, h)| (*c, (*p, *h))));
        }
    }
    out
}

/// [r45-people] Where one can stand on each site as last drawn, up on the deck
/// being worked and in the yard (`nd_procgen`'s `Geometry::footholds`, raised
/// onto the lot).
static SLABS: Mutex<Option<HashMap<BuildingId, Vec<Vec3>>>> = Mutex::new(None);

/// Counts the changes to [`SLABS`]: the crews are placed anew when it moves.
static SLABS_DRAWN: AtomicU64 = AtomicU64::new(0);

pub fn slabs_drawn() -> u64 {
    SLABS_DRAWN.load(Ordering::Relaxed)
}

/// Keep site `id`'s footholds (None: it is no site, or no longer).
pub fn keep_slab(id: BuildingId, spots: Option<Vec<Vec3>>) {
    if let Ok(mut m) = SLABS.lock() {
        let m = m.get_or_insert_default();
        let (now, before) = (spots.is_some(), m.remove(&id).is_some());
        m.extend(spots.map(|v| (id, v)));
        if now || before {
            SLABS_DRAWN.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Another city runs now: its buildings have the old one's ids.
pub fn forget_slabs() {
    if let Ok(mut m) = SLABS.lock() {
        *m = None;
    }
}

/// Excavators a clean-up brings: one per 40 m of radius, one to five.
pub fn diggers(radius: f32) -> usize {
    ((radius / 40.0).round() as usize).clamp(1, 5)
}

/// Is `q` on a street (its carriageway and pavement)?
pub fn on_street(w: &World, q: SVec2) -> bool {
    w.roads.nearest_where(q, |s| !s.tunnel).is_some_and(|(sid, _, at)| at.distance(q) < w.roads.segments[sid.0 as usize].half_width() + 3.0)
}

/// The ground a clean-up digs: what of it is open to its machines, and to
/// the crew.
pub struct DigGround<'a> {
    w: &'a World,
    j: &'a CleanupJob,
    /// The lots there that something is built on. True: a park.
    built: Vec<(&'a Lot, bool)>,
}

impl<'a> DigGround<'a> {
    pub fn of(w: &'a World, j: &'a CleanupJob) -> DigGround<'a> {
        let (from, to) = (j.center - j.radius, j.center + j.radius);
        let near = |l: &Lot| {
            let (lo, hi) = l.polygon.iter().fold((SVec2::MAX, SVec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
            lo.cmplt(to).all() && hi.cmpgt(from).all()
        };
        let lots = w.buildings.values().flat_map(|b| std::iter::once(b.lot).chain(b.plot.extra_lots.iter().copied()).map(move |l| (l, b.land_use == LandUse::Park)));
        DigGround { w, j, built: lots.filter_map(|(l, park)| Some((w.lots.get(l)?, park))).filter(|(l, _)| near(l)).collect() }
    }

    /// Can a machine or a heap of earth of radius `r` stand at `q`? On land,
    /// off the streets, clear of buildings and of a park's paths and benches.
    pub fn open(&self, q: SVec2, r: f32) -> bool {
        let free = |q: SVec2| self.on_foot(q) && !self.built.iter().any(|(l, _)| l.contains(q));
        free(q) && (0..8).all(|k| free(q + SVec2::from_angle(k as f32 / 8.0 * TAU) * r))
    }

    /// Can one of the crew? A park is open to them.
    fn on_foot(&self, q: SVec2) -> bool {
        !on_street(self.w, q) && !self.w.landscape.is_water(q) && !self.built.iter().any(|(l, park)| !park && l.contains(q))
    }

    /// Places on the dig front and the way out from it, all around from
    /// `from` (0 to 1) of the way on; then further out to the fence (the
    /// front may lie on a street).
    fn front(&self, from: f32) -> impl Iterator<Item = (SVec2, f32)> {
        let (c, r, fence) = (self.j.center, self.j.dug_radius().max(6.0) - 2.0, self.j.radius - 2.0);
        let rings = (0..).map(move |k| r + 3.0 * k as f32).take_while(move |x| *x == r || *x < fence);
        rings.flat_map(move |r| (0..16).map(move |t| (from + t as f32 / 16.0) * TAU).map(move |a| (c + SVec2::from_angle(a) * r, a)))
    }

    /// Where one of the crew stands by an excavator (and its heading), facing
    /// it: `turn` and `far` (0 to 1) of the way around and off, or on around
    /// it to where one can stand.
    fn by_rig(&self, (p, yaw): (SVec2, f32), turn: f32, far: f32) -> Option<CrewSpot> {
        let at = |k: i32| p + SVec2::from_angle(-yaw + 0.5 + turn * 1.2 + k as f32 / 8.0 * TAU) * (6.5 + far * 2.5);
        (0..8).map(at).find(|q| self.on_foot(*q)).map(|at| CrewSpot { at, facing: (p - at).to_angle(), floor: None })
    }

    /// Where one of the crew digs by hand, where no machine gets in.
    fn by_hand(&self, from: f32) -> Option<CrewSpot> {
        self.front(from).find(|(q, _)| self.on_foot(*q)).map(|(at, facing)| CrewSpot { at, facing, floor: None })
    }
}

/// Where a clean-up's excavators stand on the dig front, and their tracks'
/// heading: with open ground around them, none where there is no such ground.
/// Indexed by excavator. Kept for the tick: every frame asks.
pub fn cleanup_diggers(w: &World, j: &CleanupJob) -> Vec<Option<(SVec2, f32)>> {
    type Kept = ((u64, usize), HashMap<(u32, [u32; 4]), Vec<Option<(SVec2, f32)>>>);
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    let now = (w.clock.tick, w.buildings.len());
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let (when, places) = kept.get_or_insert_with(Default::default);
    if *when != now {
        *when = now;
        places.clear();
    }
    let place = || {
        let m = diggers(j.radius);
        let ground = DigGround::of(w, j);
        (0..m).map(|k| ground.front((k as f32 + 0.5) / m as f32 + j.progress() * 2.0 / TAU).find(|(q, _)| ground.open(*q, 4.0)).map(|(q, a)| (q, -a))).collect()
    };
    places.entry((j.id, [j.center.x.to_bits(), j.center.y.to_bits(), j.radius.to_bits(), j.done])).or_insert_with(place).clone()
}

/// Who drives a clean-up's excavators now: the crew at work on it take the
/// excavators standing on the front in turn (excavator, driver); the rest
/// of the crew are on the ground. None for a firm from out of town (its own
/// drivers).
pub fn digger_drivers(w: &World, j: &CleanupJob) -> Vec<(usize, CitizenId)> {
    let Some(anchor) = j.anchor else { return Vec::new() };
    let here: Vec<CitizenId> = w.cleanup_crew(j.id).into_iter().filter(|c| w.at_work_on(*c, anchor)).collect();
    let placed = cleanup_diggers(w, j).into_iter().enumerate().filter(|(_, r)| r.is_some()).map(|(k, _)| k);
    placed.zip(here).collect()
}

/// The crew member driving excavator `k` of a clean-up now.
pub fn digger_driver(w: &World, j: &CleanupJob, k: usize) -> Option<CitizenId> {
    digger_drivers(w, j).into_iter().find(|(x, _)| *x == k).map(|(_, c)| c)
}

/// Where one of a crew stands at work.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrewSpot {
    pub at: SVec2,
    /// Radians from +x toward +z.
    pub facing: f32,
    /// [r45-people] The height of the floor under them. None: on the ground.
    pub floor: Option<f32>,
}

/// [r34-builders] The crews at work on building sites and clean-ups, each
/// at a spot of their own (and facing their work): where the site as drawn has
/// room, one of two up on the deck being worked (the rest are at work inside),
/// or on the dig front, by an excavator if there is one.
/// Operators up in a cab are not here (`cab_seats`). Worked out once a
/// sim minute.
pub fn crew_spots(w: &World) -> HashMap<CitizenId, CrewSpot> {
    type Cache = ((u64, u64, usize, u64), HashMap<CitizenId, CrewSpot>);
    static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
    let key = (w.clock.tick, w.buildings.len() as u64 ^ (w.cleanups.len() as u64) << 32, w.citizens.len(), slabs_drawn());
    if let Ok(c) = CACHE.lock() {
        if let Some((k, v)) = c.as_ref() {
            if *k == key {
                return v.clone();
            }
        }
    }
    let _t = crate::frame_stats::span("crew_spots");
    let mut out = HashMap::new();
    let turn = w.clock.tick / 25;
    let slabs = SLABS.lock().ok();
    for (id, spots) in slabs.iter().filter_map(|m| m.as_ref()).flatten() {
        let site = w.buildings.get(*id).is_some_and(|b| b.construction.is_some() && b.demolition.is_none());
        let Some(lot) = w.building_lot(*id).filter(|_| site) else { continue };
        let op = w.crane_operator(*id);
        let here = w.site_crew(*id).into_iter().filter(|c| w.at_work_on(*c, *id) && Some(*c) != op);
        // (Each foothold is one person's; they change them with the turn.)
        for (i, cid) in here.take(spots.len()).enumerate() {
            let seed = w.citizens.get(cid).map_or(0, |x| x.seed);
            let p = spots[(i + turn as usize) % spots.len()];
            let at = SVec2::new(p.x, p.z);
            let facing = (lot.center - at).to_angle() + (nd_sim::pedestrians::hash01(seed, turn, 0x520) - 0.5) * 2.4;
            out.insert(cid, CrewSpot { at, facing, floor: Some(p.y) });
        }
    }
    drop(slabs);
    for j in &w.cleanups {
        let Some(anchor) = j.anchor else { continue };
        let crew = w.cleanup_crew(j.id);
        let rigs = cleanup_diggers(w, j);
        let stands: Vec<(SVec2, f32)> = rigs.iter().flatten().copied().collect();
        let ground = DigGround::of(w, j);
        let drivers: Vec<CitizenId> = digger_drivers(w, j).into_iter().map(|(_, c)| c).collect();
        for (i, cid) in crew.iter().copied().enumerate() {
            // The drivers are in their cabs.
            if !w.at_work_on(cid, anchor) || drivers.contains(&cid) {
                continue;
            }
            let seed = w.citizens.get(cid).map_or(0, |x| x.seed);
            let (a, b) = (nd_sim::pedestrians::hash01(seed, turn, 0xD16), nd_sim::pedestrians::hash01(seed, turn, 0xD17));
            let by_rig = stands.get(i % stands.len().max(1)).and_then(|rig| ground.by_rig(*rig, a, b));
            out.extend(by_rig.or_else(|| ground.by_hand(i as f32 / crew.len() as f32 + 0.15 * a)).map(|s| (cid, s)));
        }
    }
    if let Ok(mut c) = CACHE.lock() {
        *c = Some((key, out.clone()));
    }
    out
}

/// How far the ray `o + d t` passes from the vertical segment at `at`
/// between heights `lo` and `hi`, and the `t` there (the nearest approach
/// of the two lines, clamped to the segment).
fn ray_to_upright(o: Vec3, d: Vec3, at: SVec2, lo: f32, hi: f32) -> (f32, f32) {
    ray_to_segment(o, d, Vec3::new(at.x, lo, at.y), Vec3::new(at.x, hi, at.y))
}

/// How far the ray `o + d t` passes from the segment `a`-`b`, and its `t`.
fn ray_to_segment(o: Vec3, d: Vec3, a: Vec3, b: Vec3) -> (f32, f32) {
    let u = b - a;
    let w0 = o - a;
    let (aa, bb, cc, dd, ee) = (d.dot(d), d.dot(u), u.dot(u), d.dot(w0), u.dot(w0));
    let den = aa * cc - bb * bb;
    let s = if den.abs() < 1e-9 { 0.0 } else { ((aa * ee - bb * dd) / den).clamp(0.0, 1.0) };
    let q = a + u * s;
    let t = ((q - o).dot(d) / aa.max(1e-9)).max(0.0);
    ((o + d * t).distance(q), t)
}

/// [r34-builders] A tower crane (its mast or its jib) or an excavator the
/// click's ray (`o`, `d` a unit vector, Bevy coordinates) meets, and `t`.
pub fn pick_ray(w: &World, o: Vec3, d: Vec3) -> Option<(f32, SiteMachine)> {
    let mut best: Option<(f32, SiteMachine)> = None;
    let mut take = |t: f32, m: SiteMachine| {
        if best.is_none_or(|(bt, _)| t < bt) {
            best = Some((t, m));
        }
    };
    if let Ok(cranes) = CRANES.lock() {
        for c in cranes.iter() {
            let base = nd_procgen::drawn_ground::surface(w, c.pos);
            let (off, t) = ray_to_upright(o, d, c.pos, base, c.top + 3.0);
            if off < 1.6 {
                take(t, SiteMachine::Crane(c.site));
                continue;
            }
            let dir = Vec3::new(c.heading.cos(), 0.0, c.heading.sin());
            let root = Vec3::new(c.pos.x, c.top + 2.2, c.pos.y);
            let (off, t) = ray_to_segment(o, d, root - dir * c.counter, root + dir * c.jib);
            if off < 1.4 {
                take(t, SiteMachine::Crane(c.site));
            }
        }
    }
    for j in &w.cleanups {
        if j.center.distance(SVec2::new(o.x, o.z)) > j.radius + 2000.0 {
            continue;
        }
        for (k, rig) in cleanup_diggers(w, j).into_iter().enumerate() {
            let Some((p, _)) = rig else { continue };
            let base = nd_procgen::drawn_ground::surface(w, p);
            let (off, t) = ray_to_upright(o, d, p, base, base + 3.4);
            if off < 2.4 {
                take(t, SiteMachine::Excavator(j.id, k as u8));
            }
        }
    }
    best
}

/// [r34-builders] The clean-up whose fenced ground is under `p`.
pub fn pick_ground(w: &World, p: SVec2) -> Option<SiteMachine> {
    w.cleanups.iter().filter(|j| j.center.distance(p) <= j.radius).min_by(|a, b| a.center.distance(p).total_cmp(&b.center.distance(p))).map(|j| SiteMachine::Cleanup(j.id))
}

/// Is the machine still there?
pub fn alive(w: &World, m: SiteMachine) -> bool {
    match m {
        SiteMachine::Crane(b) => w.buildings.get(b).is_some_and(|b| b.construction.is_some()),
        SiteMachine::Excavator(j, _) | SiteMachine::Cleanup(j) => w.cleanups.iter().any(|x| x.id == j),
    }
}

/// The crane drawn over site `b` this frame.
pub fn crane_seen(b: BuildingId) -> Option<CraneSeen> {
    CRANES.lock().ok()?.iter().find(|c| c.site == b).copied()
}

/// Where the machine is (for the camera) and its heading.
pub fn pose(w: &World, m: SiteMachine) -> Option<(SVec2, f32, f32)> {
    match m {
        SiteMachine::Crane(b) => match crane_seen(b) {
            Some(c) => Some((c.pos, c.heading, c.top)),
            None => w.building_lot(b).map(|l| (l.center, 0.0, nd_procgen::drawn_ground::surface(w, l.center) + 20.0)),
        },
        SiteMachine::Excavator(j, k) => {
            let job = w.cleanups.iter().find(|x| x.id == j)?;
            let (p, yaw) = cleanup_diggers(w, job).get(k as usize).copied().flatten()?;
            Some((p, yaw, nd_procgen::drawn_ground::surface(w, p) + 3.0))
        }
        SiteMachine::Cleanup(j) => w.cleanups.iter().find(|x| x.id == j).map(|x| (x.center, 0.0, nd_procgen::drawn_ground::surface(w, x.center))),
    }
}

/// Who is doing a clean-up: the contractor in town (and its yard), or the
/// firm from out of town.
pub fn cleanup_firm(w: &World, j: &CleanupJob) -> (String, Option<BuildingId>) {
    match j.contractor {
        Some(y) => (w.buildings.get(y).map_or_else(|| "a builder since gone".to_string(), |b| b.name.clone()), Some(y)),
        None if !j.firm.is_empty() => (format!("{} (from out of town)", j.firm), None),
        None => ("not let yet".to_string(), None),
    }
}

/// "Tower crane  ·  Kessler Tower"; "Excavator 2  ·  ground clean-up".
pub fn title(w: &World, m: SiteMachine) -> String {
    match m {
        SiteMachine::Crane(b) => format!("Tower crane  ·  {}", w.buildings.get(b).map_or("a site".to_string(), |b| b.name.clone())),
        SiteMachine::Excavator(_, k) => format!("Excavator {}  ·  ground clean-up", k + 1),
        SiteMachine::Cleanup(j) => format!("Ground clean-up  ·  {:.0} m round", w.cleanups.iter().find(|x| x.id == j).map_or(0.0, |x| x.radius)),
    }
}

/// What a clean-up's crew is doing now, in a line.
pub fn cleanup_doing(w: &World, j: &CleanupJob) -> String {
    let hands = w.cleanup_hands(j.id);
    if !j.is_let() {
        return "Waiting to be let to a firm.".into();
    }
    if hands == 0 {
        return if w.clock.is_work_hours() { "Standing still: the crew is not on site.".into() } else { "Standing still: the crew works 08:00-17:00.".into() };
    }
    format!("Digging the front: {hands} at work, {:.0}% of a full crew's pace.", w.cleanup_pace(j.id) * 100.0)
}

/// What site `b`'s crane is lifting now: the stage's materials going up.
pub fn crane_lifting(w: &World, b: BuildingId) -> String {
    if !w.crane_running(b) {
        return "Nothing: it stands still while nobody is in the cab.".into();
    }
    let goods = w.site_pile_goods(b);
    let lift = nd_procgen::crane_slew(w.buildings.get(b).map_or(0, |x| x.seed), w.clock.work_minutes());
    match goods.get((lift.abs() * 10.0) as usize % goods.len().max(1)) {
        Some(r) => format!("A load of {} off the pile, up to the deck.", r.label()),
        None => "A skip of concrete up to the deck.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Heaps and machines keep off streets, lots and parks (heaps stood on the
    /// lanes of a highway and on benches); the crew of a dig in a park, where
    /// no machine gets in, is on it all the same (nobody was seen there).
    #[test]
    fn a_dig_keeps_to_open_ground_and_has_its_crew() {
        let mut w = World::new(nd_sim::WorldConfig::default());
        nd_sim::scenarios::demo_district(&mut w);
        // (The demo has no park: the biggest lot is one here.)
        let big = w.buildings.iter().max_by(|a, b| w.lots[a.1.lot].area().total_cmp(&w.lots[b.1.lot].area())).expect("a building").0;
        w.buildings[big].land_use = LandUse::Park;
        let dig = |center, radius| CleanupJob { id: 1, center, radius, start_tick: 0, hours: 10, done: 5, cost: 0.0, amount: 1.0, contractor: None, firm: String::new(), anchor: None, part: 0.0, crew: None };
        // How many excavators get in. Each has room for its tracks, and whoever
        // stands by it is off the street.
        let rigs = |j: &CleanupJob| {
            let ground = DigGround::of(&w, j);
            let stands: Vec<(SVec2, f32)> = cleanup_diggers(&w, j).into_iter().flatten().collect();
            for rig in &stands {
                assert!((0..8).all(|k| !on_street(&w, rig.0 + SVec2::from_angle(k as f32 / 8.0 * TAU) * 4.0)), "{rig:?}");
                let by: Vec<SVec2> = (0..4).filter_map(|k| ground.by_rig(*rig, k as f32 / 4.0, 0.5)).map(|s| s.at).collect();
                assert!(by.iter().all(|q| !on_street(&w, *q) && (6.0..10.0).contains(&q.distance(rig.0))), "{by:?}");
            }
            stands.len()
        };
        let (mut parks, mut machines) = (0, 0);
        for b in w.buildings.values() {
            let l = &w.lots[b.lot];
            let j = dig(l.center, 14.0);
            let ground = DigGround::of(&w, &j);
            assert!(!l.contains(l.center) || !ground.open(l.center, 0.0), "a heap on the lot of {:?}", b.land_use);
            machines += rigs(&j);
            if b.land_use == LandUse::Park && ground.on_foot(l.center) {
                parks += 1;
                let at: Vec<SVec2> = (0..4).filter_map(|k| ground.by_hand(k as f32 / 4.0)).map(|s| s.at).collect();
                assert!(at.len() == 4 && at.iter().all(|q| q.distance(j.center) < j.radius && !on_street(&w, *q)), "{at:?}");
            }
        }
        assert!(parks > 0);
        // In the middle of a street: beside it, not on it, and somebody is.
        let mid = |s: &nd_sim::roads::Segment| (w.roads.nodes[s.a.0 as usize].pos + w.roads.nodes[s.b.0 as usize].pos) * 0.5;
        let mut beside = 0;
        for s in w.roads.segments.iter().filter(|s| s.alive && !s.tunnel) {
            let j = CleanupJob { done: 0, ..dig(mid(s), 30.0) };
            let ground = DigGround::of(&w, &j);
            machines += rigs(&j);
            let near = |r: f32| (0..16).any(|t| ground.on_foot(j.center + SVec2::from_angle(t as f32 / 16.0 * TAU) * r));
            if on_street(&w, j.center) && !near(j.dug_radius().max(6.0) - 2.0) && near(16.0) {
                let s = ground.by_hand(0.0).expect("open ground beside the street");
                assert!(!on_street(&w, s.at) && s.at.distance(j.center) < j.radius, "{s:?}");
                beside += 1;
            }
        }
        assert!(beside > 0 && machines > 0, "{beside} crews beside a street, {machines} excavators");
    }

    #[test]
    fn a_ray_meets_an_upright_and_a_segment() {
        let o = Vec3::new(0.0, 10.0, -20.0);
        let d = Vec3::new(0.0, 0.0, 1.0);
        let (off, t) = ray_to_upright(o, d, SVec2::new(0.0, 0.0), 0.0, 30.0);
        assert!(off < 1e-3 && (t - 20.0).abs() < 1e-3);
        let (off, _) = ray_to_upright(o, d, SVec2::new(5.0, 0.0), 0.0, 30.0);
        assert!((off - 5.0).abs() < 1e-3);
        // Above the top: the nearest is the top.
        let (off, _) = ray_to_upright(Vec3::new(0.0, 50.0, -20.0), d, SVec2::ZERO, 0.0, 30.0);
        assert!((off - 20.0).abs() < 1e-3);
        let (off, _) = ray_to_segment(o, d, Vec3::new(-5.0, 10.0, 3.0), Vec3::new(5.0, 10.0, 3.0));
        assert!(off < 1e-3);
    }

    /// [r44-ground] In a gully the outline, the click and the camera find a
    /// machine where it is drawn, not up on the sim's ground.
    #[test]
    fn a_dig_in_a_gully_is_marked_where_it_is_drawn() {
        let mut w = World::new(nd_sim::WorldConfig { landscape: nd_sim::LandscapeParams { relief: 1.0, ..nd_sim::LandscapeParams::preset(nd_sim::LandscapePreset::RiverValley, 11) }, ..nd_sim::WorldConfig::default() });
        let _drawn = nd_procgen::drawn_ground::TestGround::of(&w);
        let drawn = nd_procgen::drawn_ground::current(&w).unwrap();
        let gap = |p: SVec2| w.ground_height(p) - drawn.height(&w, p);
        let center = (0..40_000).map(|k| SVec2::new((k % 200) as f32 * 15.0 - 1500.0, (k / 200) as f32 * 15.0 - 1500.0)).filter(|p| !w.landscape.is_water(*p)).max_by(|a, b| gap(*a).total_cmp(&gap(*b))).unwrap();
        assert!(gap(center) > 2.0, "no gully: {}", gap(center));
        w.cleanups.push(CleanupJob { id: 1, center, radius: 20.0, start_tick: 0, hours: 10, done: 0, cost: 0.0, amount: 1.0, contractor: None, firm: String::new(), anchor: None, part: 0.0, crew: None });
        let (at, _, y) = pose(&w, SiteMachine::Cleanup(1)).unwrap();
        assert!((y - drawn.height(&w, at)).abs() < 0.05, "the dig at {y}, the ground at {}", drawn.height(&w, at));
        let (at, _, y) = pose(&w, SiteMachine::Excavator(1, 0)).unwrap();
        assert!((y - 3.0 - drawn.height(&w, at)).abs() < 0.05, "the excavator at {y}, the ground at {}", drawn.height(&w, at));
        // A flat ray past it, a meter over the ground it stands on.
        let o = Vec3::new(at.x - 60.0, drawn.height(&w, at) + 1.0, at.y);
        assert_eq!(pick_ray(&w, o, Vec3::X).map(|(_, m)| m), Some(SiteMachine::Excavator(1, 0)));
    }

    #[test]
    fn a_big_clean_up_brings_more_excavators() {
        assert_eq!(diggers(20.0), 1);
        assert_eq!(diggers(120.0), 3);
        assert_eq!(diggers(300.0), 5);
    }
}

/// [r34-builders] The outline round a selected machine (a box round an
/// excavator, a ring round a crane's mast and its jib's sweep, the fence
/// of a dig).
pub fn draw(gizmos: &mut bevy::prelude::Gizmos, w: &World, m: SiteMachine) {
    use crate::overlay::shapes::{vehicle_box, GOLD};
    let ring = |gizmos: &mut bevy::prelude::Gizmos, c: SVec2, r: f32, y: f32| {
        let n = 48;
        for k in 0..n {
            let (a, b) = (k as f32 / n as f32 * TAU, (k + 1) as f32 / n as f32 * TAU);
            let (p, q) = (c + SVec2::from_angle(a) * r, c + SVec2::from_angle(b) * r);
            gizmos.line(Vec3::new(p.x, y, p.y), Vec3::new(q.x, y, q.y), GOLD);
        }
    };
    match m {
        SiteMachine::Crane(b) => {
            if let Some(c) = crane_seen(b) {
                vehicle_box(gizmos, c.pos, c.heading, 2.6, 2.6, nd_procgen::drawn_ground::surface(w, c.pos) + 0.3, GOLD);
                ring(gizmos, c.pos, c.jib, c.top + 2.2);
                let tip = c.pos + SVec2::from_angle(c.heading) * c.jib;
                gizmos.line(Vec3::new(c.pos.x, c.top + 2.2, c.pos.y), Vec3::new(tip.x, c.top + 2.2, tip.y), GOLD);
            }
        }
        SiteMachine::Excavator(..) => {
            if let Some((p, h, _)) = pose(w, m) {
                vehicle_box(gizmos, p, -h, 5.2, 3.4, nd_procgen::drawn_ground::surface(w, p) + 0.3, GOLD);
            }
        }
        SiteMachine::Cleanup(j) => {
            if let Some(job) = w.cleanups.iter().find(|x| x.id == j) {
                ring(gizmos, job.center, job.radius, nd_procgen::drawn_ground::surface(w, job.center) + 1.4);
            }
        }
    }
}

/// [r34-builders] The machine's key for the remote API: `crane:<site id>`,
/// `excavator:<job>:<n>` (from 1), `cleanup:<job>`.
pub fn key(m: SiteMachine) -> String {
    match m {
        SiteMachine::Crane(b) => format!("crane:{}", crate::remote::key_str(b)),
        SiteMachine::Excavator(j, k) => format!("excavator:{j}:{}", k + 1),
        SiteMachine::Cleanup(j) => format!("cleanup:{j}"),
    }
}

/// The machine a key names (`key`), if it is there.
pub fn from_key(w: &World, s: &str) -> Result<SiteMachine, String> {
    const HOW: &str = "machine: crane:<site id>, excavator:<job>:<n> or cleanup:<job>";
    let m = if let Some(id) = s.strip_prefix("crane:") {
        SiteMachine::Crane(crate::remote::key_from(&serde_json::Value::String(id.to_string()))?)
    } else if let Some(rest) = s.strip_prefix("excavator:") {
        let (j, k) = rest.split_once(':').ok_or(HOW)?;
        SiteMachine::Excavator(j.parse().map_err(|_| HOW)?, k.parse::<u8>().map_err(|_| HOW)?.saturating_sub(1))
    } else if let Some(j) = s.strip_prefix("cleanup:") {
        SiteMachine::Cleanup(j.parse().map_err(|_| HOW)?)
    } else {
        return Err(HOW.into());
    };
    if alive(w, m) { Ok(m) } else { Err(format!("machine: no {s}")) }
}

/// [r34-builders] The machine for the remote API's `inspect`: what the card
/// shows.
pub fn machine_json(w: &World, m: SiteMachine) -> serde_json::Value {
    use serde_json::json;
    let person = |c: Option<CitizenId>| c.and_then(|c| w.citizens.get(c).map(|x| json!({ "id": crate::remote::key_str(c), "name": x.name, "at_work": x.inside.is_some_and(|b| w.at_work_on(c, b)) })));
    let job = |j: u32| w.cleanups.iter().find(|x| x.id == j);
    let dig = |j: &CleanupJob, kind: &str, driver: serde_json::Value| {
        let (firm, _) = cleanup_firm(w, j);
        let crew: Vec<_> = w.cleanup_crew(j.id).into_iter().map(|c| person(Some(c))).collect();
        json!({
            "kind": kind, "key": key(m), "title": title(w, m),
            "job": j.id, "radius_m": j.radius, "progress": j.progress(), "days_left": j.days_left(), "cost": j.cost,
            "firm": firm, "crew": crew, "driver": driver, "doing": cleanup_doing(w, j), "pace": w.cleanup_pace(j.id),
        })
    };
    match m {
        SiteMachine::Crane(b) => {
            let seen = crane_seen(b);
            let site = w.buildings.get(b);
            json!({
                "kind": "tower_crane", "key": key(m), "title": title(w, m),
                "site": crate::remote::key_str(b), "building": site.map(|s| s.name.clone()), "floors": site.map(|s| s.floors),
                "progress": site.and_then(|s| s.construction.as_ref()).map(|c| c.progress),
                "jib_m": seen.map(|c| c.jib), "height_m": seen.map(|c| c.top - w.surface_height(c.pos)),
                "contractor": w.site_builder(b).map(|(n, _)| n),
                "operator": person(w.crane_operator(b)), "running": w.crane_running(b),
                "lifting": crane_lifting(w, b),
            })
        }
        SiteMachine::Excavator(j, k) => job(j).map_or(serde_json::Value::Null, |x| dig(x, "excavator", person(digger_driver(w, x, k as usize)).unwrap_or_default())),
        SiteMachine::Cleanup(j) => job(j).map_or(serde_json::Value::Null, |x| dig(x, "cleanup", serde_json::Value::Null)),
    }
}
