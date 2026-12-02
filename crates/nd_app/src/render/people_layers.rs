//! [r23-views] (GAP-10) The people layers: Mood, Commute, Jobless and
//! Sickness. Over a dimmed city (`focus::Focus::Density`) every home is
//! ringed by how its residents are doing, green (well) through amber to
//! red, so the citywide charts in City Data become places on the map.
//!
//! - Mood: the residents' average mood (`Citizen::mood`); an inner ring in
//!   the colour of the home's top concern of the last day anyone complained.
//! - Commute: the workers' last trip to work (`Commute::work_minutes`, or
//!   the trip that brought someone at work now), 5 real minutes green to 20
//!   red ([r25-realmin] real minutes, not clock minutes).
//! - Jobless: the share of the adults with no job, 40% and over red.
//! - Sickness: residents in hospital now or taken ill (a medical call) in
//!   the last three days; homes with nobody sick are not ringed.
//! - Stress [r24-stress]: the grown-ups' mean stress (`Citizen::stress`,
//!   0 green to `STRESS_RED` red); an inner ring in the colour of the
//!   home's most common top cause among its stressed.
//!
//! Measured every few seconds by one pass over the citizens (render side
//! only: nothing here is saved or read by the sim). The legend reads the
//! last measurement: citywide numbers and the worst districts.

use std::collections::HashMap;

use bevy::prelude::*;
use nd_sim::concerns::Concern;
use nd_sim::stress::Cause;
use nd_sim::{BuildingId, LotId, World};

use super::{layers::lot_ring, Overlays};
use crate::sim::{Sim, SimSet};

pub(super) struct PeopleLayersPlugin;

impl Plugin for PeopleLayersPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, people_gizmos.in_set(SimSet::Sync).after(super::lift_movers));
    }
}

/// Which of the people layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeopleView {
    Mood,
    Commute,
    Jobless,
    Sickness,
    Stress,
}

impl PeopleView {
    pub fn of(o: &Overlays) -> Option<PeopleView> {
        if o.mood {
            Some(PeopleView::Mood)
        } else if o.commute {
            Some(PeopleView::Commute)
        } else if o.jobless {
            Some(PeopleView::Jobless)
        } else if o.sickness {
            Some(PeopleView::Sickness)
        } else if o.stress {
            Some(PeopleView::Stress)
        } else {
            None
        }
    }
}

/// A commute this long is red. [r25-realmin] Real minutes
/// (`WorldConfig::real_minutes`), as people feel the trip: by the clock the
/// old 5 to 60 minutes was under a real minute to 4, and every home was red.
pub const LONG_COMMUTE: f32 = 20.0;
/// A commute this short is green (real minutes).
pub const SHORT_COMMUTE: f32 = 5.0;
/// A home where this share of the adults has no job is red.
pub const JOBLESS_RED: f32 = 0.4;
/// Sickness counts medical calls this recent.
pub const SICK_DAYS: u64 = 3;
/// [r24-stress] A home whose grown-ups' mean stress is this is red.
pub const STRESS_RED: f32 = 0.6;

/// One home's residents.
#[derive(Clone, Debug, Default)]
pub struct HomeRow {
    pub lot: LotId,
    pub residents: u32,
    pub mood_sum: f32,
    /// Workers whose last trip to work is known, and its minutes summed.
    pub commuters: u32,
    pub commute_sum: f32,
    pub adults: u32,
    pub jobless: u32,
    pub sick: u32,
    /// Complaints of the last day per concern (`Concern::index`).
    pub concerns: [u16; Concern::COUNT],
    /// [r24-stress] Grown-ups, their stress summed, how many are stressed,
    /// and the stressed by their top cause (`Cause::index`).
    pub grown: u32,
    pub stress_sum: f32,
    pub stressed: u32,
    pub causes: [u16; Cause::COUNT],
}

impl HomeRow {
    pub fn mood(&self) -> f32 {
        self.mood_sum / self.residents.max(1) as f32
    }
    pub fn commute(&self) -> Option<f32> {
        (self.commuters > 0).then(|| self.commute_sum / self.commuters as f32)
    }
    pub fn jobless_share(&self) -> Option<f32> {
        (self.adults > 0).then(|| self.jobless as f32 / self.adults as f32)
    }
    pub fn top_concern(&self) -> Option<Concern> {
        let (i, n) = self.concerns.iter().enumerate().max_by_key(|(i, n)| (**n, std::cmp::Reverse(*i)))?;
        (*n > 0).then(|| Concern::ALL.iter().copied().find(|c| c.index() == i)).flatten()
    }
    pub fn stress(&self) -> Option<f32> {
        (self.grown > 0).then(|| self.stress_sum / self.grown as f32)
    }
    pub fn top_cause(&self) -> Option<Cause> {
        let (i, n) = self.causes.iter().enumerate().max_by_key(|(i, n)| (**n, std::cmp::Reverse(*i)))?;
        (*n > 0).then(|| Cause::ALL[i])
    }
    fn add(&mut self, o: &HomeRow) {
        self.residents += o.residents;
        self.mood_sum += o.mood_sum;
        self.commuters += o.commuters;
        self.commute_sum += o.commute_sum;
        self.adults += o.adults;
        self.jobless += o.jobless;
        self.sick += o.sick;
        for (a, b) in self.concerns.iter_mut().zip(o.concerns.iter()) {
            *a += *b;
        }
        self.grown += o.grown;
        self.stress_sum += o.stress_sum;
        self.stressed += o.stressed;
        for (a, b) in self.causes.iter_mut().zip(o.causes.iter()) {
            *a += *b;
        }
    }
}

/// The people map: every home, the city and each district.
#[derive(Clone, Debug, Default)]
pub struct PeopleMap {
    pub homes: Vec<HomeRow>,
    pub city: HomeRow,
    /// Name and totals per district ("outside the districts" for the rest).
    pub districts: Vec<(String, HomeRow)>,
    /// Residents with mood under `nd_sim::concerns::UNHAPPY`.
    pub unhappy: u32,
    /// Workers whose last trip to work took `LONG_COMMUTE` or more.
    pub long_commutes: u32,
}

/// Measure the people map: one pass over the citizens, one over the
/// medical calls and hospital admissions.
pub fn measure(w: &World) -> PeopleMap {
    let mut sick: std::collections::HashSet<nd_sim::CitizenId> = w.services.admissions.iter().map(|a| a.citizen).collect();
    let since = w.clock.tick.saturating_sub(SICK_DAYS * nd_sim::clock::MINUTES_PER_DAY);
    for i in &w.services.incidents {
        if i.kind == nd_sim::services::IncidentKind::Medical && i.started >= since {
            if let Some(c) = i.citizen {
                sick.insert(c);
            }
        }
    }
    let (day, complainers) = w.concerns.complainers();
    let today = w.clock.tick / nd_sim::clock::MINUTES_PER_DAY;
    let mut concern_of: HashMap<nd_sim::CitizenId, Vec<Concern>> = HashMap::new();
    if day + 1 >= today {
        for (c, k) in complainers {
            concern_of.entry(c).or_default().push(k);
        }
    }
    let mut by_home: HashMap<BuildingId, HomeRow> = HashMap::new();
    let mut m = PeopleMap::default();
    for (id, c) in w.citizens.iter() {
        let Some(home) = c.home else { continue };
        let Some(b) = w.buildings.get(home) else { continue };
        let r = by_home.entry(home).or_insert_with(|| HomeRow { lot: b.lot, ..Default::default() });
        r.residents += 1;
        r.mood_sum += c.mood;
        if c.mood < nd_sim::concerns::UNHAPPY {
            m.unhappy += 1;
        }
        // The trip to work as measured from home (`work_minutes`); on a
        // save from before it was kept, a worker at work now gives the trip
        // that brought them.
        // [r25-commute] Between this home and this job (`work_trip_minutes`).
        let to_work = if c.work_trip_minutes() > 0 {
            c.work_trip_minutes()
        } else if matches!(c.activity, nd_sim::Activity::Working) {
            c.commute.last_minutes
        } else {
            0
        };
        if c.work.is_some() && to_work > 0 {
            // [r25-realmin] In real minutes.
            let to_work = w.config.real_minutes(to_work as f32);
            r.commuters += 1;
            r.commute_sum += to_work;
            if to_work >= LONG_COMMUTE {
                m.long_commutes += 1;
            }
        }
        if c.can_work() {
            r.adults += 1;
            if c.work.is_none() {
                r.jobless += 1;
            }
        }
        if sick.contains(&id) {
            r.sick += 1;
        }
        if c.stage() != nd_sim::LifeStage::Child {
            r.grown += 1;
            r.stress_sum += c.stress.level;
            if c.stress.level >= nd_sim::stress::STRESSED {
                r.stressed += 1;
                if let Some(k) = c.stress.causes().next() {
                    r.causes[k.index()] += 1;
                }
            }
        }
        for k in concern_of.get(&id).into_iter().flatten() {
            r.concerns[k.index()] += 1;
        }
    }
    let mut homes: Vec<HomeRow> = by_home.into_values().collect();
    homes.sort_by_key(|h| h.lot);
    let mut districts: HashMap<String, HomeRow> = HashMap::new();
    for h in &homes {
        m.city.add(h);
        let name = w.district_of_lot(h.lot).map_or_else(|| "outside the districts".to_string(), |d| d.name.clone());
        districts.entry(name).or_default().add(h);
    }
    m.districts = districts.into_iter().collect();
    m.districts.sort_by(|a, b| a.0.cmp(&b.0));
    m.homes = homes;
    m
}

/// Green (well) through amber to red (badly), for `bad` in `0..1`.
pub fn people_color(bad: f32) -> [f32; 3] {
    super::hunger_color(bad)
}

/// How badly a home is doing on a layer, `0..1`; `None`: not ringed.
pub fn badness(h: &HomeRow, v: PeopleView) -> Option<f32> {
    match v {
        PeopleView::Mood => (h.residents > 0).then(|| 1.0 - h.mood()),
        PeopleView::Commute => h.commute().map(|m| ((m - SHORT_COMMUTE) / (LONG_COMMUTE - SHORT_COMMUTE)).clamp(0.0, 1.0)),
        PeopleView::Jobless => h.jobless_share().map(|s| (s / JOBLESS_RED).min(1.0)),
        PeopleView::Sickness => (h.sick > 0).then(|| (0.4 + 0.6 * h.sick as f32 / h.residents.max(1) as f32).min(1.0)),
        PeopleView::Stress => h.stress().filter(|s| *s > 0.0).map(|s| (s / STRESS_RED).min(1.0)),
    }
}

/// A concern's colour for the Mood layer's inner ring.
pub fn concern_color(c: Concern) -> [f32; 3] {
    match c {
        Concern::Housing => [0.95, 0.2, 0.85],
        Concern::Food => [1.0, 0.55, 0.0],
        Concern::Jobs => [1.0, 0.9, 0.1],
        Concern::Safety => [0.9, 0.1, 0.1],
        Concern::Trash => [0.55, 0.4, 0.2],
        Concern::Noise => [0.6, 0.6, 0.65],
        Concern::Commute => [0.1, 0.8, 1.0],
        Concern::Parking => [0.3, 0.4, 1.0],
        Concern::Power => [1.0, 1.0, 0.6],
        Concern::Services => [0.2, 1.0, 0.6],
        Concern::Nightlife => [0.7, 0.3, 1.0],
        Concern::Displacement => [1.0, 0.5, 0.6],
        Concern::DangerousStreets => [1.0, 0.3, 0.2],
        Concern::Healthcare => [0.9, 0.95, 1.0],
        Concern::Other => [0.5, 0.5, 0.5],
    }
}

/// [r24-stress] A stress cause's colour for the Stress layer's inner ring,
/// by kind: noise grey, air brown, the commute cyan, the job yellow, money
/// magenta, home and street red.
pub fn cause_color(c: Cause) -> [f32; 3] {
    match c {
        Cause::RoadNoise | Cause::RailNoise | Cause::AircraftNoise | Cause::Nightlife | Cause::Building => [0.7, 0.7, 0.78],
        Cause::Pollution => [0.6, 0.42, 0.2],
        Cause::Commute | Cause::Jams => [0.1, 0.8, 1.0],
        Cause::NightShifts | Cause::HardWork | Cause::LongHours => [1.0, 0.9, 0.1],
        Cause::Rent | Cause::Debt | Cause::NoJob => [0.95, 0.2, 0.85],
        Cause::Crowding | Cause::Crime => [0.95, 0.15, 0.1],
    }
}

/// The map as last measured, for the legend.
static LAST: std::sync::Mutex<Option<std::sync::Arc<PeopleMap>>> = std::sync::Mutex::new(None);

/// The people map as last measured; `None` until a people layer has been on.
pub fn people_summary() -> Option<std::sync::Arc<PeopleMap>> {
    LAST.lock().ok().and_then(|g| g.clone())
}

type Rings = Vec<(Vec<Vec3>, Color)>;

fn people_gizmos(sim: Res<Sim>, overlays: Res<Overlays>, lighting: Res<super::Lighting>, time: Res<Time>, mut cache: Local<Option<(f32, PeopleView, Rings)>>, mut gizmos: Gizmos<super::layers::LoadGizmos>) {
    let Some(view) = PeopleView::of(&overlays).filter(|_| !lighting.heat) else {
        *cache = None;
        return;
    };
    let now = time.elapsed_secs();
    if cache.as_ref().is_none_or(|(at, v, _)| now - at >= 3.0 || *v != view) || sim.full_rebuild {
        let w = &sim.world;
        let map = measure(w);
        let glow = |c: [f32; 3], k: f32| Color::linear_rgb(c[0] * k, c[1] * k, c[2] * k);
        let mut out = Vec::new();
        for h in &map.homes {
            let Some(l) = w.lots.get(h.lot) else { continue };
            if let Some(bad) = badness(h, view) {
                out.push((lot_ring(w, l, 1.2, 0.8), glow(people_color(bad), 1.8)));
            }
            if view == PeopleView::Mood {
                if let Some(c) = h.top_concern() {
                    out.push((lot_ring(w, l, 3.2, 1.0), glow(concern_color(c), 1.6)));
                }
            }
            if view == PeopleView::Stress {
                if let Some(c) = h.top_cause() {
                    out.push((lot_ring(w, l, 3.2, 1.0), glow(cause_color(c), 1.6)));
                }
            }
        }
        if let Ok(mut g) = LAST.lock() {
            *g = Some(std::sync::Arc::new(map));
        }
        *cache = Some((now, view, out));
    }
    if let Some((_, _, v)) = cache.as_ref() {
        for (pts, c) in v {
            gizmos.linestrip(pts.iter().copied(), *c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badness_runs_the_right_way() {
        let mut h = HomeRow { residents: 2, mood_sum: 1.8, commuters: 1, commute_sum: 70.0, adults: 2, jobless: 1, ..Default::default() };
        assert!(badness(&h, PeopleView::Mood).unwrap() < 0.2);
        assert_eq!(badness(&h, PeopleView::Commute), Some(1.0));
        assert_eq!(badness(&h, PeopleView::Jobless), Some(1.0));
        assert_eq!(badness(&h, PeopleView::Sickness), None);
        h.sick = 1;
        assert!(badness(&h, PeopleView::Sickness).unwrap() > 0.5);
        h.concerns[Concern::Commute.index()] = 2;
        h.concerns[Concern::Food.index()] = 1;
        assert_eq!(h.top_concern(), Some(Concern::Commute));
        assert_eq!(badness(&h, PeopleView::Stress), None);
        h.grown = 2;
        h.stress_sum = 1.2;
        assert_eq!(badness(&h, PeopleView::Stress), Some(1.0));
        h.causes[Cause::NightShifts.index()] = 1;
        assert_eq!(h.top_cause(), Some(Cause::NightShifts));
    }

    #[test]
    fn measure_an_empty_city() {
        let w = World::new(nd_sim::WorldConfig { emergencies: false, society: false, landscape: nd_sim::LandscapeParams::flat(), ..Default::default() });
        let m = measure(&w);
        assert!(m.homes.is_empty());
        assert_eq!(m.city.residents, 0);
        assert_eq!(m.city.jobless_share(), None);
    }
}
