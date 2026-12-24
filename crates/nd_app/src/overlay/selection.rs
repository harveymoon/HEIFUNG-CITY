//! [overlay] The selected thing, drawn: one exhaustive match over
//! [`Selection`], so a new kind of selection has to say how it shows. A
//! building's lot raised off the ground, a box round a person or vehicle,
//! with what goes with each: a person's route, destination and places, a
//! car's route and the jam it waits in, a train's run and stops (from
//! `train_select`), a ship (from `ferry_select`), a toll booth, a street
//! piece, a delivery robot's route and shop.

use bevy::gizmos::config::GizmoConfigGroup;
use bevy::prelude::*;
use nd_sim::world::ferry_routes::WaterNet;
use nd_sim::{Activity, BuildingId, CarId, CitizenId, Vec2 as SVec2, World};

use super::shapes::{flat_at, lot_outline, person_box, route_ends, vehicle_box, GOLD};
use crate::selection::Selection;
use crate::sim::Sim;

/// What drawing the selection needs to know besides the sim.
pub struct SelectionCx<'a> {
    pub sim: &'a Sim,
    pub sel: Selection,
    /// Seconds since start, for pulses.
    pub t: f32,
    /// The renderer's car colours (a train's glow).
    pub palette: &'a [[f32; 3]],
    /// The Underground view.
    pub under: bool,
    /// The camera rides inside the followed vehicle (or with a driving or
    /// riding person): a box drawn round it would be drawn round the eye.
    pub pov_vehicle: bool,
    /// The walk camera follows anything at all.
    pub pov_walk: bool,
    /// The water network this frame, if worked out already.
    pub water: Option<&'a WaterNet>,
}

/// [pt-walk] Route lines drawn over everything (a route's dashes show
/// through the buildings it passes behind and the tunnels it runs in).
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct RouteTopGizmos;

/// [pt-walk] Thin lines: where a selected vehicle came from.
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct RouteThinGizmos;

/// [r22-fix] A selected person's route ahead: one solid line, a little
/// wider than the default pen (it was drawn twice, 0.4 m apart, to read
/// as a band, and from the side the two read as two lines).
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct RouteGizmos;

/// The extra pens a selection draws with besides the default gizmos.
pub struct Pens<'a, 'w, 's> {
    pub top: &'a mut Gizmos<'w, 's, RouteTopGizmos>,
    pub thin: &'a mut Gizmos<'w, 's, RouteThinGizmos>,
    pub route: &'a mut Gizmos<'w, 's, RouteGizmos>,
    /// Where each car has been (`overlay::trails`).
    pub trails: &'a super::trails::CarTrails,
    /// [r22-fix] Where the selected person's figure has been drawn.
    pub walked: &'a mut super::trails::WalkedTrail,
}

/// Dash length and gap of an on-top route line, metres.
const DASH: f32 = 3.0;
const GAP: f32 = 2.5;

/// [pt-walk] The pieces of a dashed line along `pts`: `DASH` drawn, `GAP`
/// left out, from the start.
pub fn dashes(pts: &[Vec3]) -> Vec<(Vec3, Vec3)> {
    let mut out = Vec::new();
    let (mut on, mut left) = (true, DASH);
    for w in pts.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        let mut len = a.distance(b);
        while len > 1e-4 {
            let step = left.min(len);
            let c = a + (b - a) * (step / len);
            if on {
                out.push((a, c));
            }
            left -= step;
            len -= step;
            a = c;
            if left <= 1e-4 {
                on = !on;
                left = if on { DASH } else { GAP };
            }
        }
    }
    out
}

/// A dashed line over everything.
fn dashed_on_top(top: &mut Gizmos<RouteTopGizmos>, pts: &[Vec3], col: Color) {
    for (a, b) in dashes(pts) {
        top.line(a, b, col);
    }
}

/// Draw the selection: every variant, no `_` arm.
pub fn draw_selection(gizmos: &mut Gizmos, pens: &mut Pens, cx: &SelectionCx) {
    let sim = cx.sim;
    let w = &sim.world;
    let f = sim.frac();
    // [camera] Not from inside the followed vehicle: its outline box would
    // be drawn round the eye.
    let outside = !cx.pov_vehicle;
    match cx.sel {
        Selection::None => {}
        Selection::Citizen(id) => {
            if outside {
                citizen(gizmos, pens, sim, id);
            }
            // A selected person's places, from any camera.
            places(gizmos, sim, id, cx.t);
        }
        Selection::Building(b) if outside => building(gizmos, sim, b, cx.t),
        Selection::Building(_) => {}
        Selection::Car(id) if outside => car(gizmos, pens, w, f, id, sim.bay_pose(id)),
        Selection::Car(_) => {}
        Selection::Parked(vid) if outside => {
            let Some(spot) = w.vehicles.cars.get(vid).and_then(|c| c.spot()) else { return };
            vehicle_box(gizmos, spot.pos, spot.heading, 5.2, 2.6, nd_procgen::drawn_ground::surface(w, spot.pos) + 0.35, GOLD);
        }
        Selection::Parked(_) => {}
        Selection::Toll(id) if outside => crate::toll_select::draw(gizmos, w, id),
        Selection::Toll(_) => {}
        // [camera] Hidden whenever the walk camera follows anything.
        Selection::Bot(id) if !cx.pov_walk => bot(gizmos, w, f, id),
        Selection::Bot(_) => {}
        // [train-inspect] A train: its cars, the run ahead in its colour, its stops.
        Selection::Train(_) | Selection::Metro(_) if outside => crate::train_select::draw(gizmos, sim, cx.sel, cx.palette, cx.under, cx.t),
        Selection::Train(_) | Selection::Metro(_) => {}
        Selection::Road(sid) if outside => crate::road_select::draw(gizmos, w, sid),
        Selection::Road(_) => {}
        Selection::Unit(uid) if outside => unit(gizmos, pens, w, f, uid),
        Selection::Unit(_) => {}
        // [ferry-routes] Drawn from any camera (its route is `ferry_select`'s).
        Selection::Ship(id) => match cx.water {
            Some(net) => crate::ferry_select::draw_ship(gizmos, w, net, id, f),
            None => crate::ferry_select::draw_ship(gizmos, w, &crate::ferry_select::net(w).1, id, f),
        },
        // [feat/pt-ux] Not from inside the cabin, nor underground.
        Selection::Drone(id) if outside && !cx.under => crate::air_select::draw(gizmos, w, id, f, cx.t),
        Selection::Drone(_) => {}
        Selection::Rv(seed) if outside && !cx.under => crate::rv_select::draw(gizmos, w, seed),
        Selection::Rv(_) => {}
        Selection::FoodTruck(id) if outside && !cx.under => crate::truck_select::draw(gizmos, w, id, f),
        Selection::FoodTruck(_) => {}
        // [r18-water] A private boat, from any camera above the water.
        Selection::Boat(id) if outside => crate::boat_select::draw(gizmos, w, id, f),
        Selection::Boat(_) => {}
        // [K34] A shipping container: an outline round it.
        Selection::Box(id) if outside => crate::box_select::draw(gizmos, sim, id),
        Selection::Box(_) => {}
        // [r34-builders] A crane, an excavator, a clean-up's dig.
        Selection::Machine(m) if outside && !cx.under => crate::machine_select::draw(gizmos, w, m),
        Selection::Machine(_) => {}
    }
}

const ROUTE: Color = Color::linear_rgb(0.5, 2.6, 3.2);
const TRAIL: Color = Color::linear_rgb(0.18, 0.55, 0.75);
const DEST: Color = Color::linear_rgb(2.8, 1.0, 3.0);
/// [pt-walk] A route's dashes over everything, and a vehicle's way so far.
const ROUTE_TOP: Color = Color::linear_rgba(0.5, 2.6, 3.2, 0.55);
const PAST: Color = Color::linear_rgba(0.35, 1.1, 1.5, 0.8);
/// [pt-walk] A stop on a person's trail: the "o" of the route's ends.
const STOP: Color = Color::linear_rgb(0.6, 3.0, 1.2);

/// [pt-walk] How strongly a point `t` along the trail (0 its oldest, 1
/// where they are) is drawn: nothing at the tail, full over the newer half.
pub fn trail_fade(t: f32) -> f32 {
    (t * 2.0).clamp(0.0, 1.0).powf(1.3)
}

fn trail_colour(t: f32) -> Color {
    let a = trail_fade(t);
    let c = TRAIL.to_linear();
    Color::linear_rgba(c.red * a, c.green * a, c.blue * a, a)
}

/// An "o" standing a little above a stop, faded with its stretch of trail.
fn stop_mark(gizmos: &mut Gizmos, w: &World, p: SVec2, fade: f32) {
    if fade <= 0.02 {
        return;
    }
    let c = STOP.to_linear();
    let col = Color::linear_rgba(c.red * fade, c.green * fade, c.blue * fade, fade);
    let at = |y: f32| Vec3::new(p.x, y + nd_procgen::drawn_ground::surface(w, p), p.y);
    for y in [1.2, 1.5] {
        super::shapes::ring(gizmos, at(y), 3.0, col);
    }
    gizmos.line(at(0.1), at(1.2), col);
}

/// Heights are above the ground there, so lines never sink into hills.
fn at(w: &World, p: SVec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y + nd_procgen::drawn_ground::surface(w, p), p.y)
}

/// [r19-polish] (W3) A walker's way point `q`, reached along the leg from
/// `from`, at the height they walk it: up on the raised way or the
/// footbridge that leg runs along, else on the ground (under a deck, not on
/// it). Drawn at the topmost surface, a route along the pavement under an
/// elevated path jumped up onto the deck and down again at every node.
fn walk_at(w: &World, from: Option<SVec2>, q: SVec2, y: f32) -> Vec3 {
    let ground = nd_procgen::drawn_ground::lie(w, q);
    let z = match from {
        Some(a) if a.distance(q) > 1e-3 => w.way_height_on_leg(a, q, q).unwrap_or(ground) + w.walk.level_on_leg(a, q, q).max(0.0),
        _ => ground,
    };
    Vec3::new(q.x, y + z, q.y)
}

/// [r22-fix] How high over the feet a person's route ahead and the way
/// behind are drawn.
const ROUTE_LIFT: f32 = 0.9;
const TRAIL_LIFT: f32 = 0.5;

/// [r22-fix] The way behind a person, ending at the figure: the sim's
/// trail (`walk_at` heights) up to where the figure's own drawn path
/// (`walked`, laid since the selection, at the heights it was drawn)
/// begins, then that, then the figure at `here` (`feet_y`). The sim's last
/// point is left out when it is `pos`, where they end this tick (ahead of
/// the figure, drawn part way there).
pub fn trail_points(w: &World, trail: &[SVec2], pos: SVec2, here: SVec2, feet_y: f32, walked: &[Vec3]) -> Vec<Vec3> {
    let trail = match trail.split_last() {
        Some((&last, rest)) if last == pos && here.distance(pos) > 0.05 => rest,
        _ => trail,
    };
    let old_end = match walked.first() {
        Some(w0) => {
            let p0 = SVec2::new(w0.x, w0.z);
            // The sim's points up to the one nearest where the drawn path
            // starts (none when it starts more than a block from any).
            match trail.iter().enumerate().min_by(|a, b| a.1.distance(p0).total_cmp(&b.1.distance(p0))) {
                Some((k, q)) if q.distance(p0) < 30.0 => k,
                _ => 0,
            }
        }
        None => trail.len(),
    };
    let mut out: Vec<Vec3> = trail[..old_end].iter().enumerate().map(|(i, &q)| walk_at(w, i.checked_sub(1).map(|j| trail[j]), q, 0.0)).collect();
    out.extend(walked.iter().copied());
    let end = Vec3::new(here.x, feet_y, here.y);
    if out.last().is_none_or(|p| p.distance(end) > 0.05) {
        out.push(end);
    }
    out
}

/// The same blend as the renderer, so the ring sits under the figure.
fn blend(f: f32, a: SVec2, b: SVec2) -> SVec2 {
    if a.distance(b) < 30.0 { a.lerp(b, f) } else { b }
}

/// [fire-scene] A unit: its car's outline and route while it drives;
/// standing, its body, and the building it is working at.
fn unit(gizmos: &mut Gizmos, pens: &mut Pens, w: &World, f: f32, uid: nd_sim::UnitId) {
    let Some(u) = w.services.units.get(uid) else { return };
    if let Some(c) = u.car.filter(|c| w.traffic.cars.contains_key(*c)) {
        car(gizmos, pens, w, f, c, None);
    } else if let Some((p, h)) = crate::fire_scene::unit_pose(w, uid, f) {
        let (len, wid, tall) = match u.kind {
            nd_sim::UnitKind::FireEngine => (8.4, 2.9, 3.2),
            nd_sim::UnitKind::Ambulance => (6.3, 2.6, 2.7),
            nd_sim::UnitKind::PoliceCar => (5.0, 2.3, 1.9),
        };
        vehicle_box(gizmos, p, h, len, wid, tall + nd_procgen::drawn_ground::surface(w, p), GOLD);
    }
    if let Some(i) = crate::fire_scene::unit_incident(w, uid).filter(|i| w.buildings.contains_key(i.building)) {
        lot_outline(gizmos, w, i.building, 1.3, Color::linear_rgb(3.0, 0.9, 0.2));
    }
}

fn building(gizmos: &mut Gizmos, sim: &Sim, b: BuildingId, t: f32) {
    let w = &sim.world;
    lot_outline(gizmos, w, b, 1.6, GOLD);
    // [feat/pt-ux] The whole building, not only its plot: its shape in
    // gold, a band of light running up it and the edges pulsing, so a
    // tower picked by its walls reads as picked from anywhere.
    building_pulse(gizmos, sim, b, t);
    // [plant-groups] A Sunfield or Wind Park is selected whole.
    if let Some(g) = w.plant_group_of(b) {
        for m in g.members.into_iter().filter(|&m| m != b) {
            lot_outline(gizmos, w, m, 1.6, GOLD);
        }
    }
    // [land] Everything its owner owns (a rich person's other homes
    // and businesses), outlined and tied to the owner's headquarters by
    // an arc ([r5-fixes] `ownership_arcs`).
    if let Some((hub, rest)) = w.ownership_arcs(b) {
        ownership_arcs(gizmos, sim, hub, &rest, t);
    }
}

/// [r5-fixes] The owner's colour: the blue-green of the holdings.
const OWNER: Color = Color::linear_rgb(0.4, 2.6, 2.2);

/// [r5-fixes] Where an arc lands on a building: over the middle of its
/// roof (the ground for a park or a plot with nothing drawn).
fn roof_point(sim: &Sim, b: BuildingId) -> Option<Vec3> {
    let w = &sim.world;
    let c = w.footprint(b)?.center;
    let top = crate::tools::building_prism(w, &sim.building_tops, b).map_or(nd_procgen::drawn_ground::surface(w, c) + 2.0, |(_, _, top)| top);
    Some(Vec3::new(c.x, top + 1.5, c.y))
}

/// [r5-fixes] Points along the raised arc from `a` to `b`: a curve rising
/// with the distance (higher for a far holding) above the taller end.
pub fn arc_points(a: Vec3, b: Vec3, n: usize) -> Vec<Vec3> {
    let d = SVec2::new(a.x - b.x, a.z - b.z).length();
    let peak = a.y.max(b.y) + (0.28 * d).clamp(12.0, 260.0);
    // A quadratic curve through its peak half way: the control point
    // sits twice the peak's rise above the ends' mean.
    let mid = (a + b) * 0.5;
    let ctrl = Vec3::new(mid.x, 2.0 * peak - mid.y, mid.z);
    (0..=n)
        .map(|i| {
            let s = i as f32 / n as f32;
            a * (1.0 - s) * (1.0 - s) + ctrl * 2.0 * s * (1.0 - s) + b * s * s
        })
        .collect()
}

/// [r5-fixes] Ownership arcs (Harvey 2026-10-31: "clicking on one should
/// make arcs not straight lines and they should epicenter at the
/// headquarters/main building of the ownership"): every holding outlined
/// and tied by a raised arc to the hub, the arcs fading from bright at
/// the hub, a pulse running out along each, and rings breathing round
/// the hub's roof.
fn ownership_arcs(gizmos: &mut Gizmos, sim: &Sim, hub: BuildingId, rest: &[BuildingId], t: f32) {
    let w = &sim.world;
    let Some(from) = roof_point(sim, hub) else { return };
    let o = OWNER.to_linear();
    let shade = |k: f32, a: f32| Color::linear_rgba(o.red * k, o.green * k, o.blue * k, a);
    lot_outline(gizmos, w, hub, 1.6, OWNER);
    let breathe = 0.5 + 0.5 * (t * 2.4).sin();
    for (i, r) in [5.0, 8.0 + 2.0 * breathe].into_iter().enumerate() {
        super::shapes::ring(gizmos, from + Vec3::Y * (0.4 + i as f32 * 0.6), r, shade(1.4 - 0.5 * i as f32, 1.0));
    }
    const N: usize = 40;
    for (k, &p) in rest.iter().enumerate() {
        lot_outline(gizmos, w, p, 1.3, OWNER);
        let Some(to) = roof_point(sim, p) else { continue };
        let pts = arc_points(from, to, N);
        gizmos.linestrip_gradient(pts.iter().enumerate().map(|(i, &q)| {
            let s = i as f32 / N as f32;
            (q, shade(1.5 - 0.8 * s, 0.95 - 0.35 * s))
        }));
        // The pulse: a bright stretch running from the hub out to the
        // holding, each arc a little behind the last.
        let phase = (t * 0.55 + k as f32 * 0.137).fract();
        let head = (phase * N as f32) as usize;
        let tail = head.saturating_sub(4);
        if head > tail {
            gizmos.linestrip(pts[tail..=head.min(N)].iter().copied(), shade(3.2, 1.0));
        }
        super::shapes::ring(gizmos, to + Vec3::Y * 0.3, 3.0, shade(1.2, 0.9));
    }
}

/// [feat/pt-ux] The selected building's prism (`tools::building_prism`):
/// footprint at the foot and the roof, the corners, and a ring of light
/// sweeping up it, all breathing with `t`.
fn building_pulse(gizmos: &mut Gizmos, sim: &Sim, b: BuildingId, t: f32) {
    let Some((poly, base, top)) = crate::tools::building_prism(&sim.world, &sim.building_tops, b) else { return };
    let breathe = 0.55 + 0.45 * (t * 3.2).sin();
    let edge = Color::linear_rgb(3.2 * breathe + 0.6, 2.4 * breathe + 0.4, 0.7 * breathe + 0.1);
    let at = |p: SVec2, y: f32| Vec3::new(p.x, y, p.y);
    // Pushed out a hair so the lines are not lost in the walls.
    let c = poly.iter().copied().fold(SVec2::ZERO, |a, p| a + p) / poly.len() as f32;
    let poly: Vec<SVec2> = poly.iter().map(|&p| p + (p - c).normalize_or_zero() * 0.35).collect();
    let (base, top) = (base + 0.1, top + 0.3);
    for y in [base, top] {
        super::shapes::outline(gizmos, &poly, |p| at(p, y), edge);
    }
    for &p in &poly {
        gizmos.line(at(p, base), at(p, top), edge);
    }
    // Floors' worth of faint rings, and one bright one climbing.
    let h = top - base;
    let rings = ((h / 12.0) as usize).clamp(1, 14);
    for i in 1..rings {
        let y = base + h * i as f32 / rings as f32;
        super::shapes::outline(gizmos, &poly, |p| at(p, y), GOLD.with_alpha(0.25 * breathe));
    }
    let sweep = base + h * (t * 0.45).fract();
    super::shapes::outline(gizmos, &poly, |p| at(p, sweep), Color::linear_rgb(4.0, 3.2, 1.2));
}

/// `bay`: [r19-fix1] where a lorry standing in a depot's bay is drawn
/// (`Sim::bay_pose`); the sim holds it at the kerb, so the box went round an
/// empty kerb.
fn car(gizmos: &mut Gizmos, pens: &mut Pens, w: &World, f: f32, id: CarId, bay: Option<(SVec2, f32, f32)>) {
    let Some(car) = w.traffic.cars.get(id) else { return };
    let (p, heading, y) = match bay {
        Some((p, h, y)) => (p, h, y),
        None => {
            let (p, h) = car.body_pose_at(f);
            (p, h, w.car_height(car))
        }
    };
    let width = crate::vehicle_kind::half_extent(car).1 * 2.0;
    vehicle_box(gizmos, p, heading, car.length() + 0.6, width + 0.5, y + 0.35, GOLD);
    car_route(gizmos, pens, w, car, ROUTE);
    // [pt-walk] Where it came from: the road behind it, thin and dim.
    car_past(pens, w, id, car, f);
    // [clarity] An "o" where it set off, an "x" where it is going.
    let origin = w.car_journey(id).and_then(|j| j.from.pos);
    route_ends(gizmos, w, origin, car_route_end(w, car));
    // [services] A wreck with its recovery truck on the way: the
    // truck's road to it, in amber, and a ring round the truck.
    if let Some(t) = w.driving.wrecks.iter().find(|x| x.car == id).and_then(|x| x.truck).and_then(|t| w.traffic.cars.get(t)) {
        let amber = Color::linear_rgb(3.0, 1.4, 0.1);
        car_route(gizmos, pens, w, t, amber);
        let (tp, th) = t.body_pose_at(f);
        vehicle_box(gizmos, tp, th, t.length() + 0.6, 2.6, w.car_height(t) + 0.35, amber);
    }
    // Where it is going: the cargo's buyer, or the driver's errand.
    let to = car.cargo.as_ref().map(|c| c.to).or_else(|| match w.citizens.get(car.citizen).map(|c| &c.activity) {
        Some(Activity::Driving { to, .. }) => *to,
        _ => None,
    });
    if let Some(b) = to {
        lot_outline(gizmos, w, b, 1.2, DEST);
    }
    // Who it waits for, back to the head of the jam: a red line from
    // car to car and a box round the head (red for a car standing
    // for no reason the sim knows, orange otherwise).
    let chain = w.traffic.jam_chain(id);
    if chain.cars.len() >= 2 {
        let jam = Color::linear_rgb(3.0, 0.35, 0.25);
        let pts: Vec<Vec3> = chain.cars.iter().filter_map(|&c| w.traffic.cars.get(c)).map(|c| {
            let p = c.body_pose_at(f).0;
            Vec3::new(p.x, w.car_height(c) + 1.6, p.y)
        }).collect();
        gizmos.linestrip(pts, jam);
        for &c in &chain.cars[1..chain.cars.len() - 1] {
            if let Some(x) = w.traffic.cars.get(c) {
                let (p, h) = x.body_pose_at(f);
                vehicle_box(gizmos, p, h, x.length() + 0.3, 2.3, w.car_height(x) + 0.3, Color::linear_rgb(1.4, 0.25, 0.2));
            }
        }
        if let Some(head) = chain.head().and_then(|h| w.traffic.cars.get(h).map(|x| (h, x))) {
            let (p, h) = head.1.body_pose_at(f);
            let bad = !w.traffic.stop_reason(head.0).is_good();
            let col = if bad { Color::linear_rgb(4.0, 0.2, 0.2) } else { Color::linear_rgb(3.4, 1.4, 0.2) };
            vehicle_box(gizmos, p, h, head.1.length() + 1.0, 3.0, w.car_height(head.1) + 0.6, col);
        }
    }
}

/// A person: where they are (or the vehicle they are in), the road ahead
/// (the rest of their route, the lane path of their car or bus, the line
/// to their station), the destination's lot, and the route so far, dimmer.
fn citizen(gizmos: &mut Gizmos, pens: &mut Pens, sim: &Sim, id: CitizenId) {
    let w = &sim.world;
    let f = sim.frac();
    let at = |p: SVec2, y: f32| at(w, p, y);
    let Some(c) = w.citizens.get(id) else { return };
    // [r18-bikes] Where the figure is drawn (a rider along the path it
    // rode), and the box at the height the figure stands (flag 3: up on a
    // footbridge, not on the ground under it).
    // [r19-feat2] A lunch-goer in the knot at their shop's door.
    let (here, heading) = crate::render::lunch_pose(w, id).unwrap_or_else(|| crate::rider_pose::drawn_pose(c, f));
    // [r18-motion] In its place abreast.
    let here = if c.mode == nd_sim::citizens::TravelMode::Bike && c.activity.is_traveling() && !w.wheeling_bike(c) { here + crate::rider_pose::lane_offset(w, id, heading) } else { here };
    let feet = Vec3::new(here.x, crate::rider_pose::drawn_height(w, c, here), here.y);
    // [r22-fix] Where the figure is drawn now, for the way behind.
    let outdoors = c.inside.is_none() && !matches!(c.activity, Activity::AtHome | Activity::Working | Activity::Visiting(_) | Activity::Arriving | Activity::Abroad { .. });
    if outdoors {
        pens.walked.lay(id, feet);
    }
    // [pt-walk] The way so far, fading out towards its tail, with an "o"
    // at every stop along it (the trip under way began at the last one).
    // [r22-fix] Thin, dim and below the route ahead, so it reads as the
    // way behind; it ends at the figure (the sim's last point is where
    // they end the tick, up to a tick's walk ahead of the figure, so the
    // trail stuck out in front of them), and where the figure has been
    // drawn since the selection it follows those heights (the sim's points
    // are not walk nodes: on a footbridge they were drawn on the ground).
    if !c.trail.is_empty() {
        let n = c.trail.len();
        let pts = trail_points(w, &c.trail, c.pos, here, feet.y, pens.walked.pts_of(id));
        let m = pts.len();
        let pts: Vec<(Vec3, Color)> = pts.into_iter().enumerate().map(|(i, p)| (p + Vec3::Y * TRAIL_LIFT, trail_colour(i as f32 / m.max(1) as f32))).collect();
        if pts.len() >= 2 {
            pens.thin.linestrip_gradient(pts);
        }
        for (i, p) in c.trail_stops.on_trail(n) {
            stop_mark(gizmos, w, p, trail_fade(i as f32 / n as f32));
        }
    }
    let mut destination = c.transit.map(|t| t.target);
    // [r22-fix] Whether a route ahead is drawn (then no straight line to the goal).
    let mut route_drawn = false;
    match &c.activity {
        Activity::Traveling { to, .. } => {
            destination = to.or(destination);
            // [r22-fix] One line, from the figure along the rest of the
            // path at the heights the figure will be drawn at (flags 22-23).
            let pts: Vec<Vec3> = nd_sim::rider_pose::route_ahead(w, c, here).into_iter().map(|(q, z)| Vec3::new(q.x, z + ROUTE_LIFT, q.y)).collect();
            if pts.len() >= 2 {
                // [pt-walk] Dashed over whatever it passes behind.
                dashed_on_top(pens.top, &pts, ROUTE_TOP);
                pens.route.linestrip(pts, ROUTE);
                route_drawn = true;
            }
            person_box(gizmos, feet, GOLD);
        }
        Activity::Driving { car: cid, to, .. } => {
            destination = to.or(destination);
            if let Some(car) = w.traffic.cars.get(*cid) {
                // At the wheel: the car's outline and its route, as a
                // selected car shows ([r19-fix1] in its depot bay if drawn there).
                let (p, heading, y) = match sim.bay_pose(*cid) {
                    Some(b) => b,
                    None => {
                        let (p, h) = car.body_pose_at(f);
                        (p, h, w.car_height(car))
                    }
                };
                let width = crate::vehicle_kind::half_extent(car).1 * 2.0;
                vehicle_box(gizmos, p, heading, car.length() + 0.6, width + 0.5, y + 0.35, GOLD);
                car_route(gizmos, pens, w, car, ROUTE);
            }
        }
        Activity::Flying { drone } => {
            if let Some(d) = w.air.drones.get(*drone) {
                let p = blend(f, d.prev_pos, d.pos);
                let alt = d.prev_alt + (d.alt - d.prev_alt) * f;
                gizmos.circle(flat_at(at(p, alt)), 6.0, GOLD);
                gizmos.line(at(p, alt), at(d.goal, d.goal_alt + 1.0), ROUTE);
            }
        }
        // [passengers] In someone's car: the car and its route.
        Activity::Passenger { driver, to, seated, .. } => {
            destination = to.or(destination);
            let car = w.citizens.get(*driver).and_then(|d| match d.activity {
                Activity::Driving { car, .. } => w.traffic.cars.get(car),
                _ => None,
            });
            match car.filter(|_| *seated) {
                Some(car) => {
                    let (p, heading) = car.body_pose_at(f);
                    vehicle_box(gizmos, p, heading, car.length() + 0.6, 2.6, w.car_height(car) + 0.35, GOLD);
                    car_route(gizmos, pens, w, car, ROUTE);
                }
                None => person_box(gizmos, feet, GOLD),
            }
        }
        // [ferries] Away off the map: nothing to draw.
        Activity::Abroad { .. } => {}
        // [cable] In a cabin: a ring round it.
        Activity::OnCable { line, cabin } => {
            if let Some(l) = w.cable.lines.get(*line) {
                let p = l.cabin_pose(*cabin, w.config.traffic_seconds_per_tick);
                gizmos.circle(flat_at(Vec3::new(p.pos.x, p.z + 1.2, p.pos.y)), 3.0, GOLD);
            }
        }
        // [ferry-islands] On deck: a ring round the boat they are on.
        Activity::OnFerry { .. } => {
            if let Some(s) = w.ports.ships.values().find(|s| s.riders.contains(&id)) {
                let p = s.drawn(f).0;
                gizmos.circle(flat_at(at(p, 0.5)), s.length() * 0.6, GOLD);
            }
        }
        Activity::Riding { bus } => {
            if let Some(bus) = w.traffic.cars.get(*bus) {
                let p = bus.body_pose_at(f).0;
                gizmos.circle(flat_at(at(p, 0.5)), 7.5, GOLD);
                car_route(gizmos, pens, w, bus, ROUTE);
            }
        }
        // [subway] Underground: a ring where the train is, its line ahead.
        Activity::OnMetro { train } => {
            if let Some(t) = w.subway.trains.get(*train) {
                let s = t.run.prev_s + (t.run.s - t.run.prev_s) * f;
                let head = nd_sim::rail::point_along(&t.run.poly, s).0;
                gizmos.circle(flat_at(at(head, 0.5)), 8.0, GOLD);
                let alight = match c.transit.map(|t| t.leg) {
                    Some(nd_sim::transit::TransitLeg::Subway { alight, .. }) => Some(alight),
                    _ => None,
                };
                let s_end = alight.and_then(|b| t.run.stops.iter().find(|(stop, _)| *stop == b)).map_or_else(|| nd_sim::rail::path_length(&t.run.poly), |&(_, s1)| s1);
                let pts: Vec<Vec3> = sub_polyline(&t.run.poly, s, s_end).iter().map(|&q| at(q, 1.0)).collect();
                if pts.len() >= 2 {
                    gizmos.linestrip(pts, ROUTE);
                }
            }
        }
        Activity::OnTrain { train } => {
            if let Some(t) = w.rail.trains.get(*train) {
                let s = t.prev_s + (t.s - t.prev_s) * f;
                let head = nd_sim::rail::point_along(&t.poly, s).0;
                gizmos.circle(flat_at(at(head, 0.5)), 8.0, GOLD);
                // The line ahead as far as the rider's station.
                let alight = match c.transit.map(|t| t.leg) {
                    Some(nd_sim::transit::TransitLeg::Rail { alight, .. }) => Some(alight),
                    _ => None,
                };
                let s_end = alight.and_then(|b| t.stops.iter().find(|(stop, _)| *stop == b)).map_or_else(|| nd_sim::rail::path_length(&t.poly), |&(_, s1)| s1);
                let pts: Vec<Vec3> = sub_polyline(&t.poly, s, s_end).iter().map(|&q| at(q, 1.0)).collect();
                if pts.len() >= 2 {
                    gizmos.linestrip(pts, ROUTE);
                }
            }
        }
        Activity::Waiting { at: q } => {
            person_box(gizmos, at(*q, 0.0), GOLD);
        }
        Activity::Idle | Activity::Sitting { .. } => {
            person_box(gizmos, feet, GOLD);
        }
        Activity::AtHome | Activity::Working | Activity::Visiting(_) | Activity::Arriving => {
            // Indoors: show the building they are in.
            if let Some(b) = c.inside {
                lot_outline(gizmos, w, b, 1.6, GOLD);
            }
        }
    }
    // [clarity] An "x" at the trip's end. [pt-walk] Its "o" is the last
    // stop on the trail (drawn with the trail): only with no trail yet is
    // one drawn where they set off.
    let origin = if c.trail.is_empty() { w.citizen_origin(id).and_then(|p| p.pos) } else { None };
    let end = match &c.activity {
        Activity::Traveling { path, .. } => path.last().copied(),
        Activity::Driving { car, .. } => w.traffic.cars.get(*car).and_then(|car| car_route_end(w, car)),
        _ => None,
    }
    .or_else(|| destination.and_then(|b| w.building_entrance(b)));
    if c.activity.is_traveling() || matches!(c.activity, Activity::Driving { .. } | Activity::Passenger { .. } | Activity::Riding { .. } | Activity::Waiting { .. }) {
        route_ends(gizmos, w, origin, end);
    }
    let route_drawn = route_drawn || matches!(c.activity, Activity::Driving { .. } | Activity::Riding { .. } | Activity::OnMetro { .. } | Activity::OnTrain { .. } | Activity::Passenger { seated: true, .. });
    if let Some(b) = destination {
        lot_outline(gizmos, w, b, 1.2, DEST);
        // A thin line from where they are to where they are going,
        // so the goal reads even when the route turns away from it.
        // [r22-fix] Only with no route drawn: beside one it was a second
        // line out of the figure (flag 23).
        if let Some(goal) = w.buildings.get(b).and_then(|b| w.lots.get(b.lot)).map(|l| l.center).filter(|_| !route_drawn) {
            let faint = Color::linear_rgb(1.2, 0.4, 1.3);
            gizmos.line(at(here, 3.0), at(goal, 3.0), faint);
        }
    }
}

/// [camera] A selected person's places: a post from each lot (home, work,
/// a business they own) up to its pin, in the holding's colour (the pins'
/// heads are drawn by `ui::pins`).
fn places(gizmos: &mut Gizmos, sim: &Sim, id: CitizenId, t: f32) {
    let w = &sim.world;
    // [r5-fixes] An owner of more than their home: the arcs from their
    // main building to the rest.
    if let Some((hub, rest)) = w.ownership_arcs_of(id) {
        ownership_arcs(gizmos, sim, hub, &rest, t);
    }
    for (b, h) in w.holdings_of(id) {
        let Some(top) = crate::marks::pin_top(w, b) else { continue };
        let [r, g, bl] = crate::marks::holding_rgb(h);
        let col = Color::srgb_u8(r, g, bl).to_linear() * 3.0;
        let col = Color::LinearRgba(col);
        let foot = Vec3::new(top.x, nd_procgen::drawn_ground::surface(w, SVec2::new(top.x, top.z)), top.z);
        gizmos.line(foot, top - Vec3::Y * 4.0, col);
        gizmos.circle(flat_at(foot + Vec3::Y * 0.5), 4.0, col);
        lot_outline(gizmos, w, b, 1.0, col);
    }
}

/// [camera] A delivery robot: its outline, the pavement ahead in its
/// fleet's colour, the door it is heading for and the shop it belongs to.
fn bot(gizmos: &mut Gizmos, w: &World, f: f32, id: nd_sim::BotId) {
    // On the level walkers and robots are drawn on (under a viaduct, not on it).
    let at = |p: SVec2, y: f32| Vec3::new(p.x, y + nd_procgen::drawn_ground::lie(w, p), p.y);
    let Some(b) = w.bots.bots.get(id) else { return };
    let [r, g, bl] = nd_sim::bots::fleet_colour(b.shop);
    let fleet = Color::linear_rgb(r * 3.0, g * 3.0, bl * 3.0);
    let p = blend(f, b.prev_pos, b.pos);
    let heading = b.prev_heading + (b.heading - b.prev_heading) * f;
    vehicle_box(gizmos, p, heading, 1.4, 1.0, at(p, 0.1).y, GOLD);
    let mut pts: Vec<Vec3> = vec![at(p, 0.6)];
    pts.extend(b.path.iter().skip(b.idx).map(|&q| at(q, 0.6)));
    if pts.len() >= 2 {
        gizmos.linestrip(pts.iter().map(|v| *v + Vec3::Y * 0.3), fleet);
        gizmos.linestrip(pts, fleet);
    }
    lot_outline(gizmos, w, b.destination(), 1.2, DEST);
    if b.destination() != b.shop {
        lot_outline(gizmos, w, b.shop, 1.0, fleet);
    }
}

/// Where a car's lane route ends.
fn car_route_end(w: &World, car: &nd_sim::Car) -> Option<SVec2> {
    let net = &w.traffic.net;
    if car.idx >= car.route.len() || car.route.iter().any(|&l| l as usize >= net.lanes.len()) {
        return None;
    }
    net.polyline(&car.route[car.idx..], car.s, car.s_end).last().copied()
}

/// [pt-walk] A car's lane route between two places on it (lane `k0` at
/// `s0` to lane `k1` at `s1`, indices into `car.route`) as pieces, each
/// marked whether it runs in a tunnel (a junction between tunnels counts).
/// [r30-junctions] (PT31-31) Each point at its own lane's level
/// (`World::lane_height_at`), `lift` over it: never the ground or the deck
/// nearest, which put a route through a tunnel under a street up on the
/// street, or flipping between the two.
fn route_pieces(w: &World, car: &nd_sim::Car, k0: usize, s0: f32, k1: usize, s1: f32, lift: f32) -> Vec<(Vec<Vec3>, bool)> {
    let net = &w.traffic.net;
    let tunnel = |l: u32| match net.lanes.get(l as usize).map(|x| &x.kind) {
        Some(nd_sim::traffic::LaneKind::Road { segment, .. }) => Some(w.roads.try_segment(*segment).is_some_and(|s| s.tunnel)),
        _ => None,
    };
    let mut out: Vec<(Vec<Vec3>, bool)> = Vec::new();
    let mut last = false;
    for k in k0..=k1.min(car.route.len().saturating_sub(1)) {
        let l = car.route[k];
        let Some(lane) = net.lanes.get(l as usize) else { break };
        let a = if k == k0 { s0 } else { 0.0 };
        let b = if k == k1 { s1 } else { lane.length };
        let hid = tunnel(l).unwrap_or_else(|| last && car.route.get(k + 1).and_then(|&n| tunnel(n)).unwrap_or(last));
        last = hid;
        let pts = lane.points_between(a.min(b), b.max(a)).into_iter().map(|q| Vec3::new(q.x, lift + w.lane_height_at(l, q), q.y));
        match out.last_mut() {
            Some((p, h)) if *h == hid => p.extend(pts),
            _ => {
                // Start where the last piece ended, so there is no gap.
                let mut p: Vec<Vec3> = out.last().and_then(|(q, _)| q.last().copied()).into_iter().collect();
                p.extend(pts);
                out.push((p, hid));
            }
        }
    }
    out
}

/// The rest of a car's lane route, from where it is to where it stops:
/// solid where it runs in the open, and dashed over everything along all
/// of it (through the buildings it passes behind, and in a tunnel, where
/// only the dashes are drawn).
fn car_route(gizmos: &mut Gizmos, pens: &mut Pens, w: &World, car: &nd_sim::Car, col: Color) {
    let net = &w.traffic.net;
    // Routes outlive lane rebuilds for a tick; never index past the lanes.
    if car.idx >= car.route.len() || car.route.iter().any(|&l| l as usize >= net.lanes.len()) {
        return;
    }
    let top = col.with_alpha(0.55);
    for (pts, tunnel) in route_pieces(w, car, car.idx, car.s, car.route.len() - 1, car.s_end, 1.0) {
        if pts.len() < 2 {
            continue;
        }
        if !tunnel {
            gizmos.linestrip(pts.iter().copied(), col);
        }
        dashed_on_top(pens.top, &pts, if tunnel { col } else { top });
    }
}

/// [insight] The way behind a car: the sim's saved record of its trip
/// (`World::trip_replay`, which survives a load) up to where the app's
/// finer breadcrumb trail begins, then the breadcrumbs. Either alone when
/// the other has nothing; the breadcrumbs alone when they reach back to
/// the start of the trip.
pub fn past_points(history: &[(SVec2, bool)], crumbs: &[(SVec2, bool)]) -> Vec<(SVec2, bool)> {
    let (Some(&(h0, _)), Some(&(c0, _))) = (history.first(), crumbs.first()) else {
        return if crumbs.is_empty() { history.to_vec() } else { crumbs.to_vec() };
    };
    if h0.distance(c0) < 30.0 {
        return crumbs.to_vec();
    }
    // The history up to its point nearest where the breadcrumbs start.
    let k = history.iter().enumerate().min_by(|a, b| a.1 .0.distance(c0).total_cmp(&b.1 .0.distance(c0))).map_or(0, |(k, _)| k);
    history[..=k].iter().chain(crumbs.iter()).copied().collect()
}

/// [pt-walk] Where a car came from: the trail it left since it took to
/// the road, a thin dim line (dashed where it ran in a tunnel), up to the
/// car. [insight] From the sim's saved trip record where the breadcrumbs
/// do not reach (after a load).
fn car_past(pens: &mut Pens, w: &World, id: CarId, car: &nd_sim::Car, f: f32) {
    let crumbs: &[(SVec2, bool)] = pens.trails.trails.get(&id).map_or(&[], |t| &t[..]);
    let history: Vec<(SVec2, bool)> = w.insight.live.get(id).map_or_else(Vec::new, |t| {
        let mut pts: Vec<(SVec2, bool)> = w.trip_replay(t).into_iter().map(|p| (p.at, p.segment.and_then(|s| w.roads.try_segment(nd_sim::SegmentId(s))).is_some_and(|s| s.tunnel))).collect();
        // The replay ends at the car itself, drawn below.
        pts.pop();
        pts
    });
    let trail = past_points(&history, crumbs);
    if trail.is_empty() {
        return;
    }
    // [r30-junctions] (PT31-31) A tunnel's stretch at the tunnel's road
    // height (`World::trail_height_at`), not up on the street over it.
    let lift = |q: SVec2, t: bool| Vec3::new(q.x, 0.8 + w.trail_height_at(q, t), q.y);
    let here = car.body_pose_at(f).0;
    let mut pts: Vec<(Vec3, bool)> = trail.iter().map(|&(q, t)| (lift(q, t), t)).collect();
    pts.push((Vec3::new(here.x, 0.8 + w.car_height_at(car, here), here.y), w.car_in_tunnel(car)));
    for pair in pts.windows(2) {
        let ((a, ta), (b, tb)) = (pair[0], pair[1]);
        if ta || tb {
            for (p, q) in dashes(&[a, b]) {
                pens.thin.line(p, q, PAST);
            }
        } else {
            pens.thin.line(a, b, PAST);
        }
    }
}

/// The stretch of a polyline between two arc lengths.
fn sub_polyline(pts: &[SVec2], s0: f32, s1: f32) -> Vec<SVec2> {
    let (s0, s1) = if s0 <= s1 { (s0, s1) } else { (s1, s0) };
    let mut out = vec![nd_sim::rail::point_along(pts, s0).0];
    let mut acc = 0.0;
    for w in pts.windows(2) {
        acc += w[0].distance(w[1]);
        if acc > s0 && acc < s1 {
            out.push(w[1]);
        }
    }
    out.push(nd_sim::rail::point_along(pts, s1).0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashes_alternate_along_the_line() {
        let d = dashes(&[Vec3::ZERO, Vec3::new(11.0, 0.0, 0.0)]);
        // 0-3 on, 3-5.5 off, 5.5-8.5 on, 8.5-11 off.
        assert_eq!(d.len(), 2);
        assert!((d[0].1.x - 3.0).abs() < 1e-4 && (d[1].0.x - 5.5).abs() < 1e-4 && (d[1].1.x - 8.5).abs() < 1e-4);
        // Across a corner the dash carries on round it.
        let d = dashes(&[Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 2.0)]);
        assert_eq!(d.len(), 2, "one dash in two pieces: {d:?}");
        assert!((d[1].1.z - 1.0).abs() < 1e-4);
    }

    #[test]
    fn the_past_line_takes_the_saved_history_where_the_breadcrumbs_stop() {
        let p = |x: f32| (SVec2::new(x, 0.0), false);
        let history: Vec<_> = (0..10).map(|i| p(i as f32 * 50.0)).collect();
        let crumbs: Vec<_> = (0..20).map(|i| p(300.0 + i as f32 * 4.0)).collect();
        let out = past_points(&history, &crumbs);
        assert_eq!(out.first(), Some(&p(0.0)), "from the start of the trip");
        assert_eq!(out.len(), 7 + crumbs.len(), "history up to 300 m, then the breadcrumbs");
        // Breadcrumbs from the start: they alone.
        let from_start: Vec<_> = (0..20).map(|i| p(i as f32 * 4.0)).collect();
        assert_eq!(past_points(&history, &from_start), from_start);
        assert_eq!(past_points(&history, &[]), history, "after a load: the history alone");
        assert_eq!(past_points(&[], &crumbs), crumbs);
    }

    #[test]
    fn the_trail_fades_to_nothing_at_its_tail() {
        assert_eq!(trail_fade(0.0), 0.0);
        assert!(trail_fade(0.25) > 0.0 && trail_fade(0.25) < trail_fade(0.45));
        assert_eq!(trail_fade(0.6), 1.0);
        assert_eq!(trail_fade(1.0), 1.0);
    }
}

#[cfg(test)]
mod arc_tests {
    use super::*;

    /// [r5-fixes] An ownership arc leaves the hub's roof and lands on the
    /// holding's, rising between them: higher for a farther holding.
    #[test]
    fn ownership_arcs_rise_between_their_ends() {
        let (a, b) = (Vec3::new(0.0, 80.0, 0.0), Vec3::new(400.0, 20.0, 0.0));
        let pts = arc_points(a, b, 40);
        assert_eq!(pts.len(), 41);
        assert!(pts[0].distance(a) < 1e-3 && pts[40].distance(b) < 1e-3);
        let top = pts.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        assert!((top - (80.0 + 0.28 * 400.0)).abs() < 2.0, "peak {top}");
        assert!(pts[1..40].iter().all(|p| p.y > 20.0), "never below the lower end");
        let near = arc_points(a, Vec3::new(40.0, 20.0, 0.0), 40).iter().map(|p| p.y).fold(f32::MIN, f32::max);
        assert!(near < top, "a near holding gets a lower arc");
    }
}
