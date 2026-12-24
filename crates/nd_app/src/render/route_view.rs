//! [r23-views] (GAP-11) The Route view layer: where the traffic on the
//! selected street, junction or building comes from and goes to.
//!
//! With the layer on and a street selected (`Selection::Road`), every trip
//! under way that uses it is taken: cars, lorries, buses and emergency
//! vehicles whose route runs over one of its lanes, and people walking or
//! cycling whose path runs along it. `map_layers::ROUTE_END` widens a street
//! to the junction at either end (every route through a lane arriving
//! there). With a building selected: the trips heading to it, the people in
//! it now (from their homes), and its residents out and about (to where
//! they are going).
//!
//! Trip ends are binned into `CELL` squares: a disc on each origin cell
//! and a diamond on each destination cell, sized by the trips, with a
//! line to the subject, in the colour of the cell's main mode. The legend
//! has the numbers: trips by mode, the top origin and destination
//! districts. Measured every two seconds from the trips the sim already
//! holds (routes and paths); render side only.

use std::collections::HashMap;

use bevy::prelude::*;
use nd_sim::{Activity, BuildingId, NodeId, SegmentId, World};

use super::Overlays;
use crate::selection::Selection;
use crate::sim::{Sim, SimSet};

pub(super) struct RouteViewPlugin;

impl Plugin for RouteViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, route_gizmos.in_set(SimSet::Sync).after(super::lift_movers));
    }
}

/// Trip ends are binned into squares this wide.
pub const CELL: f32 = 120.0;
/// A walker's path counts as on the street within this of a lane.
const NEAR_STREET: f32 = 12.0;

/// How a trip is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RouteMode {
    Car,
    Freight,
    Bus,
    Emergency,
    Walk,
    Bike,
    /// In the building now (from home).
    Inside,
}

impl RouteMode {
    pub const ALL: [RouteMode; 7] = [RouteMode::Car, RouteMode::Freight, RouteMode::Bus, RouteMode::Emergency, RouteMode::Walk, RouteMode::Bike, RouteMode::Inside];

    pub fn label(self) -> &'static str {
        match self {
            RouteMode::Car => "car",
            RouteMode::Freight => "lorry / van",
            RouteMode::Bus => "bus",
            RouteMode::Emergency => "emergency",
            RouteMode::Walk => "on foot",
            RouteMode::Bike => "bike",
            RouteMode::Inside => "inside now",
        }
    }

    pub fn color(self) -> [f32; 3] {
        match self {
            RouteMode::Car => [0.1, 0.85, 1.0],
            RouteMode::Freight => [1.0, 0.55, 0.05],
            RouteMode::Bus => [0.3, 1.0, 0.3],
            RouteMode::Emergency => [1.0, 0.15, 0.15],
            RouteMode::Walk => [1.0, 0.95, 0.4],
            RouteMode::Bike => [0.75, 0.4, 1.0],
            RouteMode::Inside => [1.0, 0.35, 0.8],
        }
    }
}

/// One trip through the subject: where from, where to (`None`: it ends at
/// the subject, or for "inside now" it is there).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TripEnds {
    pub from: Option<Vec2>,
    pub to: Option<Vec2>,
    pub mode: RouteMode,
}

/// What the route view is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    Street(SegmentId),
    Junction(NodeId),
    Building(BuildingId),
}

/// The subject for a selection and `map_layers::ROUTE_END` (0 the street, 1
/// the junction at its first end, 2 at its other).
pub fn subject(w: &World, sel: Selection, end: u8) -> Option<Subject> {
    match sel {
        Selection::Building(b) if w.buildings.contains_key(b) => Some(Subject::Building(b)),
        Selection::Road(s) if w.roads.segments.get(s.0 as usize).is_some_and(|x| x.alive) => {
            let seg = w.roads.segment(s);
            Some(match end {
                1 => Subject::Junction(seg.a),
                2 => Subject::Junction(seg.b),
                _ => Subject::Street(s),
            })
        }
        _ => None,
    }
}

/// The route view as measured.
#[derive(Clone, Debug, Default)]
pub struct RouteView {
    pub subject: Option<Subject>,
    pub name: String,
    pub at: Vec2,
    pub trips: Vec<TripEnds>,
}

impl RouteView {
    pub fn by_mode(&self) -> Vec<(RouteMode, u32)> {
        RouteMode::ALL.iter().map(|m| (*m, self.trips.iter().filter(|t| t.mode == *m).count() as u32)).filter(|x| x.1 > 0).collect()
    }
}

/// The lanes of a subject, as a lookup by lane id.
fn lane_mask(w: &World, s: Subject) -> Vec<bool> {
    let net = &w.traffic.net;
    let mut mask = vec![false; net.lanes.len()];
    match s {
        Subject::Street(seg) => {
            for l in net.lanes_on(&seg).into_iter().flatten() {
                if let Some(m) = mask.get_mut(*l as usize) {
                    *m = true;
                }
            }
        }
        Subject::Junction(node) => {
            for (i, l) in net.lanes.iter().enumerate() {
                if l.end_node == node {
                    mask[i] = true;
                }
            }
        }
        Subject::Building(_) => {}
    }
    mask
}

/// Every trip under way through `s` (see the module docs).
pub fn measure(w: &World, s: Subject) -> RouteView {
    let net = &w.traffic.net;
    let lane_start = |l: u32| net.lanes.get(l as usize).and_then(|x| x.points.first().copied());
    let lane_end = |l: u32| net.lanes.get(l as usize).and_then(|x| x.points.last().copied());
    let home_of = |b: Option<BuildingId>| b.and_then(|b| w.buildings.get(b)).and_then(|b| w.lots.get(b.lot)).map(|l| l.center);
    let mut v = RouteView { subject: Some(s), ..Default::default() };
    // [r37-app] (audit 20) What it is from its role: a household's car,
    // else freight and fleets.
    let car_mode = |id: nd_sim::CarId, c: &nd_sim::traffic::Car| match crate::vehicle_kind::class_of(w, id, c) {
        nd_procgen::overlay::VehicleClass::Emergency => RouteMode::Emergency,
        nd_procgen::overlay::VehicleClass::Bus => RouteMode::Bus,
        _ if crate::vehicle_kind::is_private(w, id) => RouteMode::Car,
        _ => RouteMode::Freight,
    };
    match s {
        Subject::Street(_) | Subject::Junction(_) => {
            let mask = lane_mask(w, s);
            let on = |l: &u32| mask.get(*l as usize).copied().unwrap_or(false);
            for (id, c) in w.traffic.cars.iter() {
                if c.route.iter().any(on) {
                    v.trips.push(TripEnds { from: c.route.first().and_then(|l| lane_start(*l)), to: c.route.last().and_then(|l| lane_end(*l)), mode: car_mode(id, c) });
                }
            }
            // Walkers and cyclists whose path runs along the lanes.
            let pts: Vec<Vec2> = mask.iter().enumerate().filter(|(_, m)| **m).flat_map(|(i, _)| net.lanes[i].points.iter().copied()).collect();
            if !pts.is_empty() {
                let lo = pts.iter().fold(Vec2::splat(f32::MAX), |a, p| a.min(*p)) - Vec2::splat(NEAR_STREET);
                let hi = pts.iter().fold(Vec2::splat(f32::MIN), |a, p| a.max(*p)) + Vec2::splat(NEAR_STREET);
                let near = |p: Vec2| p.cmpge(lo).all() && p.cmple(hi).all() && near_polyline(&pts, p, NEAR_STREET);
                for (_, c) in w.citizens.iter() {
                    if let Activity::Traveling { path, idx, .. } = &c.activity {
                        if path.len() >= 2 && path.iter().skip((*idx).saturating_sub(1)).any(|p| near(*p)) {
                            let mode = if c.mode == nd_sim::citizens::TravelMode::Bike { RouteMode::Bike } else { RouteMode::Walk };
                            v.trips.push(TripEnds { from: path.first().copied(), to: path.last().copied(), mode });
                        }
                    }
                }
            }
            v.at = match s {
                Subject::Junction(n) => w.roads.node(n).pos,
                Subject::Street(seg) => {
                    let (a, b) = w.roads.segment_points(seg);
                    (a + b) * 0.5
                }
                Subject::Building(_) => Vec2::ZERO,
            };
            v.name = match s {
                Subject::Junction(_) => "the junction".to_string(),
                _ => "this street".to_string(),
            };
        }
        Subject::Building(b) => {
            let Some(bld) = w.buildings.get(b) else { return v };
            v.at = w.lots.get(bld.lot).map_or(Vec2::ZERO, |l| l.center);
            v.name = bld.name.clone();
            for (_, c) in w.citizens.iter() {
                let lives_here = c.home == Some(b);
                match &c.activity {
                    Activity::Traveling { to, path, .. } => {
                        let mode = if c.mode == nd_sim::citizens::TravelMode::Bike { RouteMode::Bike } else { RouteMode::Walk };
                        if *to == Some(b) {
                            v.trips.push(TripEnds { from: path.first().copied(), to: None, mode });
                        } else if lives_here {
                            v.trips.push(TripEnds { from: None, to: to.and_then(|t| home_of(Some(t))).or(path.last().copied()), mode });
                        }
                    }
                    Activity::Driving { car, to, .. } => {
                        let route = w.traffic.cars.get(*car);
                        let mode = route.map_or(RouteMode::Car, |r| car_mode(*car, r));
                        if *to == Some(b) {
                            v.trips.push(TripEnds { from: route.and_then(|r| r.route.first()).and_then(|l| lane_start(*l)), to: None, mode });
                        } else if lives_here {
                            v.trips.push(TripEnds { from: None, to: to.and_then(|t| home_of(Some(t))).or(route.and_then(|r| r.route.last()).and_then(|l| lane_end(*l))), mode });
                        }
                    }
                    _ if c.inside == Some(b) && !lives_here => {
                        v.trips.push(TripEnds { from: home_of(c.home), to: None, mode: RouteMode::Inside });
                    }
                    _ => {}
                }
            }
            // Deliveries on their way in or out.
            for (_, car) in w.traffic.cars.iter() {
                if let Some(g) = &car.cargo {
                    if g.to == b {
                        v.trips.push(TripEnds { from: home_of(Some(g.from)).or(car.route.first().and_then(|l| lane_start(*l))), to: None, mode: RouteMode::Freight });
                    } else if g.from == b {
                        v.trips.push(TripEnds { from: None, to: home_of(Some(g.to)), mode: RouteMode::Freight });
                    }
                }
            }
        }
    }
    v
}

fn near_polyline(pts: &[Vec2], p: Vec2, r: f32) -> bool {
    pts.iter().any(|q| q.distance_squared(p) < r * r)
}

/// Trip ends binned: (cell centre, trips, main mode), origins and
/// destinations apart, biggest first.
pub fn binned(v: &RouteView, origins: bool) -> Vec<(Vec2, u32, RouteMode)> {
    let mut cells: HashMap<(i32, i32), (Vec2, u32, HashMap<RouteMode, u32>)> = HashMap::new();
    for t in &v.trips {
        let Some(p) = (if origins { t.from } else { t.to }) else { continue };
        let k = ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32);
        let e = cells.entry(k).or_insert((Vec2::ZERO, 0, HashMap::new()));
        e.0 += p;
        e.1 += 1;
        *e.2.entry(t.mode).or_default() += 1;
    }
    let mut out: Vec<(Vec2, u32, RouteMode)> = cells.into_values().map(|(sum, n, modes)| (sum / n as f32, n, modes.into_iter().max_by_key(|(m, k)| (*k, std::cmp::Reverse(*m))).map_or(RouteMode::Car, |x| x.0))).collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.x.total_cmp(&b.0.x)).then(a.0.y.total_cmp(&b.0.y)));
    out
}

/// The top districts trips come from (`origins`) or go to.
pub fn top_districts(w: &World, v: &RouteView, origins: bool) -> Vec<(String, u32)> {
    let mut by: HashMap<String, u32> = HashMap::new();
    for t in &v.trips {
        let Some(p) = (if origins { t.from } else { t.to }) else { continue };
        let name = w.districts.at(p).map_or_else(|| "outside the districts".to_string(), |d| d.name.clone());
        *by.entry(name).or_default() += 1;
    }
    let mut out: Vec<(String, u32)> = by.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out
}

/// The view as last measured, for the legend.
static LAST: std::sync::Mutex<Option<std::sync::Arc<(RouteView, Vec<(String, u32)>, Vec<(String, u32)>)>>> = std::sync::Mutex::new(None);

/// The route view as last measured, with its top origin and destination
/// districts; `None` until the layer has been on.
pub fn route_summary() -> Option<std::sync::Arc<(RouteView, Vec<(String, u32)>, Vec<(String, u32)>)>> {
    LAST.lock().ok().and_then(|g| g.clone())
}

type Marks = Vec<(Vec3, Vec3, f32, bool, Color)>;

#[allow(clippy::too_many_arguments)]
fn route_gizmos(sim: Res<Sim>, overlays: Res<Overlays>, selection: Res<Selection>, lighting: Res<super::Lighting>, time: Res<Time>, mut cache: Local<Option<(f32, Option<Subject>, Marks)>>, mut gizmos: Gizmos<super::layers::LoadGizmos>) {
    if lighting.heat || !overlays.route_view {
        *cache = None;
        return;
    }
    let w = &sim.world;
    let s = subject(w, *selection, crate::map_layers::ROUTE_END.load(std::sync::atomic::Ordering::Relaxed));
    let now = time.elapsed_secs();
    if cache.as_ref().is_none_or(|(at, was, _)| now - at >= 2.0 || *was != s) {
        let mut marks = Vec::new();
        let view = s.map(|s| measure(w, s)).unwrap_or_default();
        if s.is_some() {
            let y = |p: Vec2| nd_procgen::drawn_ground::surface(w, p) + 3.0;
            let at = Vec3::new(view.at.x, y(view.at) + 6.0, view.at.y);
            for origins in [true, false] {
                for (p, n, mode) in binned(&view, origins).into_iter().take(300) {
                    let c = mode.color();
                    let k = if origins { 1.6 } else { 1.0 };
                    let col = Color::linear_rgb(c[0] * k * 1.8, c[1] * k * 1.8, c[2] * k * 1.8);
                    let r = 6.0 + 4.0 * (n as f32).sqrt();
                    marks.push((Vec3::new(p.x, y(p), p.y), at, r, origins, col));
                }
            }
        }
        let origins = top_districts(w, &view, true);
        let dests = top_districts(w, &view, false);
        if let Ok(mut g) = LAST.lock() {
            *g = Some(std::sync::Arc::new((view, origins, dests)));
        }
        *cache = Some((now, s, marks));
    }
    if let Some((_, _, marks)) = cache.as_ref() {
        let flat = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        for (p, at, r, origin, col) in marks {
            if *origin {
                gizmos.circle(Isometry3d::new(*p, flat), *r, *col);
            } else {
                // A diamond: destinations.
                let (dx, dz) = (Vec3::X * *r, Vec3::Z * *r);
                gizmos.linestrip([*p + dx, *p + dz, *p - dx, *p - dz, *p + dx], *col);
            }
            gizmos.line(*p, *at, col.with_alpha(0.55));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ends_bin_by_cell_with_the_main_mode() {
        let t = |x: f32, mode| TripEnds { from: Some(Vec2::new(x, 10.0)), to: None, mode };
        let v = RouteView { trips: vec![t(5.0, RouteMode::Car), t(20.0, RouteMode::Car), t(30.0, RouteMode::Walk), t(500.0, RouteMode::Bus)], ..Default::default() };
        let o = binned(&v, true);
        assert_eq!(o.len(), 2);
        assert_eq!((o[0].1, o[0].2), (3, RouteMode::Car));
        assert_eq!((o[1].1, o[1].2), (1, RouteMode::Bus));
        assert!(binned(&v, false).is_empty());
        assert_eq!(v.by_mode(), vec![(RouteMode::Car, 2), (RouteMode::Bus, 1), (RouteMode::Walk, 1)]);
    }
}
