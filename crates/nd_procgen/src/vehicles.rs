//! Procedural vehicles: one parametric generator for everything on wheels,
//! from a beat-up hatchback to a bubble pod bus, an Akira bike or a pavement
//! delivery robot.
//!
//! A vehicle is described by [`nd_sim::VehicleModel`] (body, class, wear,
//! tuning, livery, paint) and drawn in its own frame: +X forward, +Y up, Z
//! across, origin on the ground under its centre. Bodies are side
//! silhouettes extruded across the width (flat sides keep panels, windows
//! and signs simple decals), with a narrower glass greenhouse on top, so a
//! handful of numbers per body type gives distinct shapes: a hatch's
//! upright tail, a saloon's boot, a coupe's fastback, a cyber-truck's single
//! wedge. Class bends the numbers: cheap cars sit taller and boxier with
//! black bumpers, rust, odd panels and a dead lamp; expensive ones lower and
//! raked with chrome and full-width light bars. Tuned cars get a spoiler,
//! wide wheels, neon side strips and underglow.
//!
//! Output is three meshes: the lit `body` (vertex-coloured), `lights`
//! (headlamps, tail lamps, lit signs: drawn with the shared glow material,
//! which is dimmed by day) and `fx` (underglow and light trails: additive,
//! night only). Every variant stays under [`TRI_BUDGET`] triangles; the
//! renderer caches one mesh set per variant, not per car.

use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::surface::{Geometry, Surface};
use glam::{Vec2, Vec3};
use nd_sim::vehicle::{BodyType, Livery, VehicleClass, VehicleModel, PAINTS};
use rand::{Rng, SeedableRng};

#[path = "vehicle_near.rs"]
mod near;
pub use near::{dirt_of, finish, kind, paint_finish, part_kind, NearDetail, WheelSpot};

// [r45-cars] Coachwork: the tool the near bodies are made with, the shape of
// a car, the car drawn on it, and what is behind its glass.
#[path = "vehicle_near_skin.rs"]
mod skin;
#[path = "vehicle_near_form.rs"]
mod form;
#[path = "vehicle_near_car.rs"]
mod coach;
#[path = "vehicle_near_face.rs"]
mod face;
#[path = "vehicle_near_rims.rs"]
mod rims;
#[path = "vehicle_near_cabin.rs"]
mod cabin;
#[path = "vehicle_near_kit.rs"]
mod kit;
#[path = "vehicle_near_cab.rs"]
mod cab;
#[path = "vehicle_near_bus.rs"]
mod bus;
// What stands on them: signs and lamps, working gear, the emergency
// services' marks.
#[path = "vehicle_near_marks.rs"]
mod marks;
#[path = "vehicle_near_works.rs"]
mod works;
#[path = "vehicle_near_service.rs"]
mod service;
// [r45-cars] Food trucks and carts.
#[path = "vehicle_near_kitchen.rs"]
mod kitchen;
// [r45-cars] The mixer's drum, loads, the flask.
#[path = "vehicle_near_loads.rs"]
mod loads;
// [r45-polish] The delivery robot, the air taxi, the helicopters.
#[path = "vehicle_near_air.rs"]
mod air;
// [r45-cars] The angular pickup.
#[path = "vehicle_near_wedge.rs"]
mod wedge;
pub use bus::Board;
pub use cabin::{Seat, SteeringWheel};
pub use service::{Service, ENGINE_DECK, TURNTABLE_X};

/// Most triangles any far variant may have (body, lights and fx together).
/// [r17-cars] The near model's budget is its step's ([`NearDetail::budget`]).
pub const TRI_BUDGET: usize = 600;

/// The meshes of one vehicle variant, in its own frame.
#[derive(Clone, Debug, Default)]
pub struct VehicleMesh {
    pub body: MeshData,
    pub lights: MeshData,
    pub fx: MeshData,
    /// [r45-cars] The closest model's clear parts (windows, lamp covers):
    /// see-through, drawn apart; the alpha of a vertex is how much of what
    /// lies behind it holds back. Empty on the other models, whose windows
    /// are dark faces of the body.
    pub glass: MeshData,
    /// [r45-cars] Where people sit in the closest model: the driver first.
    pub seats: Vec<Seat>,
    /// [r45] Where whoever rides the closest model of a two-wheeler sits
    /// (`person::astride`). The other models have a rider in their mesh, and
    /// a parked one has none.
    pub astride: Option<Astride>,
    /// [r45-cars] The board a bus's line is written on ([`Board::says`]).
    pub board: Option<Board>,
    /// [r45-cars] Lamps the renderer switches, shining, each just over its
    /// dark one in `body`: one is a sign that is on or off (a free cab's),
    /// two are the left and the right half of warning lamps that flash by
    /// turns (the emergency services', a tow truck's).
    pub switched: Vec<MeshData>,
    /// [r45-cars] The near model's turn signals, shining: the renderer
    /// blinks all of them on a vehicle that has crashed. Empty on the other
    /// models.
    pub hazards: MeshData,
    /// [r18-detail] A near model's road wheels, left out of `body` so the
    /// renderer can turn them (spin with the speed, the front ones steer):
    /// where each sits and which of `wheel_meshes` it wears. Empty on far
    /// models (their wheels are in the body).
    pub wheels: Vec<WheelSpot>,
    /// [r18-detail] The distinct wheel meshes, each centred on its axle
    /// (the axle along z), tagged for the car paint like the body.
    pub wheel_meshes: Vec<MeshData>,
    /// [r23-fix] A near model's part that turns on its own axis (the
    /// cement mixer's drum and its fins), left out of `body` so the
    /// renderer can turn it. `None` on far models and other bodies.
    pub spinner: Option<Spinner>,
    /// [r31-vehicles] (PT31-4) Where its axles are, for the renderer's
    /// steering model.
    pub gear: Gear,
    /// [r31-vehicles] (PT31-4) The vertex ranges of `body` and `lights`
    /// that belong to the trailer (an articulated lorry's trailer, the back
    /// half of an articulated bus): the renderer draws them as a second
    /// body turning about [`Joint::pivot`]. Empty on rigid vehicles.
    pub trailer_body: Vec<std::ops::Range<u32>>,
    pub trailer_lights: Vec<std::ops::Range<u32>>,
    /// [r45-cars] The same of `glass`.
    pub trailer_glass: Vec<std::ops::Range<u32>>,
}

/// [r31-vehicles] (PT31-4) A vehicle's running gear as the renderer steers
/// it (a bicycle model): the x (body frame, + forward) of the steered
/// front axle and of the fixed rear axle (the middle of a tandem or
/// tri-axle bogie), and for an articulated vehicle its joint. Turning, the
/// rear axle follows the front one (it can only roll along the body), so
/// the back of the car swings in through a corner and the front wheels
/// point along the path.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gear {
    pub front: f32,
    pub rear: f32,
    /// [r45-polish] The middle of the foremost wheel, the left one of a pair
    /// (a bike's is in the middle).
    pub hub: Vec3,
    pub joint: Option<Joint>,
}

/// [r31-vehicles] (PT31-4) The coupling of an articulated vehicle: the x of
/// the pivot (a lorry's kingpin over the tractor's fifth wheel, a bus's
/// turntable under the bellows) and of the trailer's own axle (the middle
/// of its bogie), both in the body frame with the trailer straight.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Joint {
    pub pivot: f32,
    pub axle: f32,
}

impl Gear {
    /// Front to rear axle (m), never under 0.5.
    pub fn wheelbase(&self) -> f32 {
        (self.front - self.rear).max(0.5)
    }

    /// The gear of axles with their left wheels at `hubs` (front group: those
    /// within 1.6 m of the foremost axle, and in its half of the wheelbase), or
    /// a third of the length each side when there are fewer than two groups
    /// (robots, aircraft).
    fn from_axles(hubs: &[Vec3], len: f32) -> Gear {
        let xs: Vec<f32> = hubs.iter().map(|h| h.x).collect();
        let hub = hubs.iter().copied().reduce(|a, b| if b.x > a.x { b } else { a }).unwrap_or(Vec3::X * len * 0.3);
        let fallback = Gear { front: len * 0.3, rear: -len * 0.3, hub, joint: None };
        let Some(top) = xs.iter().copied().reduce(f32::max) else { return fallback };
        let bottom = xs.iter().copied().fold(top, f32::min);
        // A twin-steer lorry's two front axles are one group; a bike's two
        // wheels (1.3 m apart) are not.
        let reach = (0.5 * (top - bottom)).min(1.6);
        let (f, r): (Vec<f32>, Vec<f32>) = xs.iter().partition(|&&x| x >= top - reach);
        if r.is_empty() {
            return fallback;
        }
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        Gear { front: mean(&f), rear: mean(&r), hub, joint: None }
    }
}

/// The triangles of `m` that `keep` picks, with the vertices they use.
fn only(m: &MeshData, keep: impl Fn(&[u32]) -> bool) -> MeshData {
    let mut o = MeshData::default();
    let mut map = vec![u32::MAX; m.positions.len()];
    for tri in m.indices.chunks_exact(3).filter(|t| keep(t)) {
        for &i in tri {
            let i = i as usize;
            if map[i] == u32::MAX {
                map[i] = o.positions.len() as u32;
                o.positions.push(m.positions[i]);
                o.normals.push(m.normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]));
                o.colors.push(m.colors.get(i).copied().unwrap_or([1.0; 4]));
                if !m.uvs.is_empty() {
                    o.uvs.push(m.uvs.get(i).copied().unwrap_or([0.0; 2]));
                }
                if !m.tangents.is_empty() {
                    o.tangents.push(m.tangents.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]));
                }
                if !m.aux.is_empty() {
                    o.aux.push(m.aux.get(i).copied().unwrap_or([0.0; 2]));
                }
            }
            o.indices.push(map[i]);
        }
    }
    o
}

/// [r31-vehicles] Split a mesh in two by vertex: the triangles whose
/// vertices lie in `ranges` (the second) and the rest.
pub fn split_mesh(m: &MeshData, ranges: &[std::ops::Range<u32>]) -> (MeshData, MeshData) {
    let back = |t: &[u32]| ranges.iter().any(|r| r.contains(&t[0]));
    (only(m, |t| !back(t)), only(m, back))
}

/// [r45-cars] What throws the shadow of a vehicle drawn as its closest
/// model, made of the near one: the same walls, roof and wheels with the
/// windows and lamps open, so that the sun shines into the cabin. A shadow
/// map shows nothing finer, and the closest model has ten times the
/// triangles, which each of the sun's cascades would draw once more. It lies
/// a centimeter inside the paint, which it must not darken; it is to be drawn
/// from both sides.
pub fn shade_of(near: &MeshData) -> MeshData {
    let kind = |t: &[u32]| near.uvs.get(t[0] as usize).map_or(kind::PAINT, |uv| uv[0].round() as u8);
    let corners = |t: &[u32]| [0, 1, 2].map(|k| Vec3::from(near.positions[t[k] as usize]));
    // Each pane, and the way it faces. (Some bodies run on behind them.)
    let panes: Vec<([Vec3; 3], Vec3)> = near.indices.chunks_exact(3).filter(|t| kind(t) == kind::GLASS).map(|t| corners(t)).map(|c| (c, (c[1] - c[0]).cross(c[2] - c[0]).normalize_or_zero())).collect();
    let behind_glass = |p: Vec3| {
        panes.iter().any(|(c, n)| {
            let deep = (c[0] - p).dot(*n);
            (-0.01..0.08).contains(&deep) && (0..3).all(|k| (c[(k + 1) % 3] - c[k]).cross(p - c[k]).dot(*n) >= 0.0)
        })
    };
    let mut out = only(near, |t| {
        let c = corners(t);
        !matches!(kind(t), kind::GLASS | kind::CHROME | kind::GLOSS_BLACK | kind::LENS) && !behind_glass((c[0] + c[1] + c[2]) / 3.0)
    });
    for (p, n) in out.positions.iter_mut().zip(&out.normals) {
        *p = (Vec3::from(*p) - Vec3::from(*n) * 0.01).to_array();
    }
    out
}

/// [r23-fix] A part that turns about `axis` through `centre` (body frame);
/// its mesh is built round `centre`, tagged for the paint like the body.
#[derive(Clone, Debug, Default)]
pub struct Spinner {
    pub centre: Vec3,
    pub axis: Vec3,
    pub mesh: MeshData,
}

impl VehicleMesh {
    /// [r31-vehicles] (PT31-4) An articulated vehicle's body (without its
    /// road wheels) and lights cut at the joint: `[front body, trailer
    /// body, front lights, trailer lights]`, each in the body frame.
    /// `None` for a rigid vehicle.
    pub fn articulated(&self) -> Option<[MeshData; 4]> {
        self.gear.joint?;
        if self.trailer_body.is_empty() {
            return None;
        }
        let (fb, tb) = split_mesh(&self.body, &self.trailer_body);
        let (fl, tl) = split_mesh(&self.lights, &self.trailer_lights);
        Some([fb, tb, fl, tl])
    }

    pub fn triangles(&self) -> usize {
        (self.body.indices.len() + self.lights.indices.len() + self.fx.indices.len()) / 3 + self.wheels.iter().map(|w| self.wheel_meshes[w.mesh].indices.len() / 3).sum::<usize>() + self.spinner.as_ref().map_or(0, |s| s.mesh.indices.len() / 3)
    }

    /// [r18-detail] The body with its wheels standing in place: for a
    /// vehicle that never moves (parked, in a yard, a preview).
    pub fn body_with_wheels(&self) -> MeshData {
        let mut out = self.body.clone();
        for w in &self.wheels {
            let base = out.positions.len();
            out.append(&self.wheel_meshes[w.mesh]);
            for p in &mut out.positions[base..] {
                p[0] += w.centre.x;
                p[1] += w.centre.y;
                p[2] += w.centre.z;
            }
        }
        // [r23-fix] And the drum in place.
        if let Some(sp) = &self.spinner {
            let base = out.positions.len();
            out.append(&sp.mesh);
            for p in &mut out.positions[base..] {
                p[0] += sp.centre.x;
                p[1] += sp.centre.y;
                p[2] += sp.centre.z;
            }
        }
        out
    }
}

/// Paint colours (linear), indexed by `VehicleModel::paint`.
pub const PAINT: [[f32; 3]; PAINTS as usize] = [
    [0.025, 0.025, 0.03],
    [0.11, 0.12, 0.14],
    // [r45-cars] Silver and white as dark as the real paints (they were 0.6
    // and 0.78 and burned out in the sun, with nothing left to mirror).
    [0.46, 0.475, 0.505],
    [0.64, 0.64, 0.625],
    [0.04, 0.08, 0.24],
    [0.30, 0.03, 0.045],
    // [r43-color] A gray green and a bronze (were teal and orange: a quarter
    // of all cars; the signs are the street's color, not the traffic).
    [0.14, 0.18, 0.17],
    [0.30, 0.23, 0.16],
];

/// Neon accents (HDR) per paint: underglow, transit stripes, side strips.
pub const NEON: [[f32; 3]; PAINTS as usize] = [
    [0.1, 1.8, 2.4],
    [2.4, 0.2, 1.8],
    [0.6, 2.4, 0.3],
    [1.2, 0.3, 2.6],
    [2.6, 0.4, 1.0],
    [0.2, 2.2, 1.8],
    [2.6, 1.0, 0.1],
    [0.3, 0.8, 2.8],
];

const GLASS: [f32; 3] = [0.05, 0.07, 0.10];
const TIRE: [f32; 3] = [0.035, 0.035, 0.04];
const TRIM: [f32; 3] = [0.06, 0.06, 0.07];
const CHROME: [f32; 3] = [0.85, 0.86, 0.9];
const RUST: [f32; 3] = [0.30, 0.12, 0.05];
const PRIMER: [f32; 3] = [0.36, 0.34, 0.31];
const HEAD: [f32; 3] = [2.8, 2.8, 2.5];
const TAIL: [f32; 3] = [2.4, 0.12, 0.12];
const AMBER: [f32; 3] = [2.4, 1.1, 0.1];
/// [taxis] Cab yellow: saturated enough to read as a cab from the top-down camera.
const TAXI_YELLOW: [f32; 3] = [1.0, 0.55, 0.0];

/// A number per livery for the variant's seed.
fn livery_code(l: Livery) -> u64 {
    match l {
        Livery::Corp(c, s) => 100 + c as u64 * 256 + s as u64,
        Livery::Fleet(b, c) => 70_000 + b as u64 * 256 + c as u64,
        Livery::None => 0,
        Livery::Pizza => 1,
        Livery::Parcels => 2,
        Livery::Grocery => 3,
        Livery::Construction => 4,
        Livery::Utility => 5,
        Livery::Transit => 6,
        Livery::Taxi => 7,
        Livery::FoodTruck(k) => 90_000 + k as u64,
        Livery::Drinks => 8,
        Livery::Medical => 9,
        Livery::Fashion => 10,
        Livery::Escort => 11,
        Livery::Military => 12,
        Livery::Police => 13,
        Livery::Ambulance => 14,
        Livery::Fire => 15,
    }
}

/// [megacorp] The corp's mark (shape and monogram packed in `mark`, see
/// `World::corp_livery`) lit on both sides of the body, read the right way
/// round from each side, on a dark panel. [r17-logos] The same vector mark
/// as on its buildings and pages (`crate::logo::Mark::corp`).
fn corp_logo(b: &mut B, x: f32, y: f32, hw: f32, size: f32, colour: u8, mark: u8) {
    use nd_sim::corp::LogoShape;
    let shape = [LogoShape::Circle, LogoShape::Ring, LogoShape::Hexagon, LogoShape::Diamond, LogoShape::Triangle, LogoShape::Square, LogoShape::Chevron, LogoShape::Shield][(mark & 7) as usize];
    let monogram = (b'A' + (mark >> 3).min(25)) as char;
    let m = crate::logo::Mark::corp(colour, shape, monogram);
    let t = crate::logo::tessellate(&m);
    let paint = crate::logo::Paint::lit(&m, 2.6);
    let pad = size / 11.0;
    for s in [-1.0f32, 1.0] {
        b.body.decal(Vec3::new(x, y, s * (hw + 0.018)), Vec3::X, Vec3::Y, size + pad, size + pad, Vec3::Z * s, c4([0.02, 0.02, 0.025]));
        // Viewer's right is +x on the +z side, -x on the -z side.
        let place = crate::logo::Place { centre: Vec3::new(x, y, s * (hw + 0.03)), right: Vec3::X * (s * size * 0.5), up: Vec3::Y * (size * 0.5), normal: Vec3::Z * s, lift: 0.002 };
        crate::logo::emit(&mut b.lights, &t, &place, &paint, 1.0);
    }
}

/// Livery colours: body, accent, lit sign.
pub fn livery_colors(l: Livery, paint: u8, pal: &Palette) -> Option<([f32; 3], [f32; 3], [f32; 3])> {
    let neon = at(&pal.vehicle_neon, paint as usize);
    Some(match l {
        Livery::None => return None,
        Livery::Pizza => ([0.55, 0.04, 0.03], [0.9, 0.62, 0.05], [2.6, 1.3, 0.2]),
        Livery::Parcels => ([0.26, 0.15, 0.07], [0.9, 0.48, 0.05], [2.4, 1.0, 0.1]),
        Livery::Grocery => ([0.07, 0.32, 0.11], [0.85, 0.85, 0.8], [0.4, 2.4, 0.6]),
        Livery::Construction => ([0.85, 0.6, 0.04], [0.04, 0.04, 0.04], AMBER),
        Livery::Utility => ([0.82, 0.82, 0.8], [0.85, 0.3, 0.03], [2.4, 0.8, 0.1]),
        Livery::Transit => ([0.82, 0.84, 0.86], [neon[0] * 0.3, neon[1] * 0.3, neon[2] * 0.3], neon),
        // [taxis] Neon yellow, a black checker band, a hot lit roof sign.
        Livery::Taxi => (TAXI_YELLOW, [0.02, 0.02, 0.025], [3.2, 2.6, 0.5]),
        // [r14-foodtrucks] Each type's paint job.
        Livery::FoodTruck(k) => food_truck_colors(k),
        // [r17-goods] The new trades' fleets.
        Livery::Drinks => ([0.5, 0.05, 0.05], [0.95, 0.7, 0.18], [2.8, 1.9, 0.4]),
        Livery::Medical => ([0.86, 0.88, 0.88], [0.05, 0.55, 0.25], [0.3, 2.6, 0.9]),
        Livery::Fashion => ([0.05, 0.04, 0.05], [0.95, 0.15, 0.55], [2.8, 0.4, 1.8]),
        Livery::Escort => ([0.05, 0.08, 0.22], [0.85, 0.85, 0.88], [0.4, 0.9, 3.0]),
        // [r34-offroad] Drab olive, black bumpers and trim, a dim amber
        // convoy light: no insignia.
        Livery::Military => ([0.16, 0.17, 0.10], [0.05, 0.05, 0.045], [1.6, 0.9, 0.15]),
        // [r45-cars] The emergency services: body, second color, lamp.
        Livery::Police => ([0.014, 0.014, 0.016], service::WHITE, service::LAMP_BLUE),
        Livery::Ambulance => (service::WHITE, [0.52, 0.022, 0.020], service::LAMP_RED),
        Livery::Fire => ([0.46, 0.018, 0.013], [0.62, 0.42, 0.10], service::LAMP_RED),
        // [megacorp] A dark body tinted with the brand, the brand as accent
        // and lit sign.
        Livery::Corp(c, _) => {
            let k = crate::logo::brand_rgb(c);
            (mix(k, [0.05, 0.05, 0.06], 0.6), k, mul(k, 2.4))
        }
        // [companies] A local company's colour on the whole body, the trade
        // underneath: a cab's dark checker band and bright sign, a site
        // lorry's black stripe and amber, a van's pale stripe.
        Livery::Fleet(base, c) => {
            let k = nd_sim::companies::fleet_rgb(c);
            let lit = [k[0] * 2.4 + 0.25, k[1] * 2.4 + 0.25, k[2] * 2.4 + 0.25];
            match Livery::Fleet(base, c).base() {
                Livery::Taxi => (k, [0.02, 0.02, 0.025], lit),
                Livery::Construction => (k, [0.04, 0.04, 0.04], AMBER),
                _ => (k, mix(k, [0.85, 0.85, 0.82], 0.75), lit),
            }
        }
    })
}

/// Bumper-to-bumper length of a body, and of a model with its trailer:
/// the sim's own (`nd_sim::vehicle`), which queues them by it.
pub use nd_sim::vehicle::{body_length, model_length};

/// [r45-cars] The length a model is drawn at: the sim's, but an emergency
/// vehicle its own (in the sim its unit drives a car like any other).
pub fn drawn_length(m: &VehicleModel) -> f32 {
    match m.livery {
        Livery::Fire => service::ENGINE,
        Livery::Ambulance => service::AMBULANCE,
        _ if m.body == BodyType::Semi => nd_sim::vehicle::semi_length(m.boxed),
        _ => body_length(m.body),
    }
}

/// The variant a model is drawn as. Everything that changes the mesh is in
/// the key; the renderer caches by it.
pub fn variant_key(m: &VehicleModel) -> VehicleModel {
    let mut k = *m;
    // [r18-detail] The fleet's name is drawn apart (`fleet_name_mesh`).
    k.name = Default::default();
    k.wear = k.wear.min(2);
    k.paint %= if k.body == BodyType::DeliveryBot { FLEETS } else { PAINTS };
    // [K34] [r8] Only a semi has a trailer or a chassis; older saves'
    // box looks read as the bare twenty-foot chassis.
    if k.body == BodyType::Flatbed {
        // [r14-materials] A flatbed's load is drawn on its deck.
        if nd_sim::vehicle::Load::from_code(k.boxed).is_none() {
            k.boxed = 0;
        }
    } else if k.body == BodyType::FoodTruck || k.body.two_wheeler() {
        // [r45-cars] 1: open for business, its hatch up; or on its stand
        // with nobody in the saddle ([`standing`]).
        k.boxed = k.boxed.min(1);
    } else if k.body != BodyType::Semi {
        k.boxed = 0;
    } else if let Some(forty) = nd_sim::vehicle::chassis_of(k.boxed) {
        k.boxed = if forty { nd_sim::vehicle::CHASSIS_40 } else { nd_sim::vehicle::CHASSIS_20 };
    } else {
        k.boxed = 0;
    }
    if k.body == BodyType::DeliveryBot || k.body == BodyType::AkiraBike || k.body.flies() {
        k.tuned = false;
    }
    k
}

/// [r45-cars] A model as it stands parked. The people in a car are figures
/// of their own; a two-wheeler's rider is part of its mesh, and gets off.
pub fn standing(m: &VehicleModel) -> VehicleModel {
    VehicleModel { boxed: if m.body.two_wheeler() { 1 } else { m.boxed }, ..*m }
}

/// Every body in every class, plus wear, tuning and liveries: the set the
/// tests check and the renderer can warm its cache with.
pub fn catalogue() -> Vec<VehicleModel> {
    let mut out = Vec::new();
    for body in BodyType::ALL {
        for class in [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive] {
            for (wear, tuned) in [(0u8, false), (2, false), (0, true)] {
                out.push(VehicleModel { class, body, wear, tuned, livery: Livery::None, paint: (body as u8 + wear) % PAINTS, boxed: 0, ..Default::default() });
            }
        }
        for livery in Livery::ALL {
            out.push(VehicleModel { class: VehicleClass::Mid, body, wear: 1, tuned: false, livery, paint: 3, boxed: 0, ..Default::default() });
        }
    }
    // [r14-materials] A flatbed with each load on its deck.
    for load in nd_sim::vehicle::Load::ALL {
        out.push(VehicleModel { class: VehicleClass::Mid, body: BodyType::Flatbed, wear: 1, tuned: false, livery: Livery::Construction, paint: 3, boxed: load.code(), ..Default::default() });
    }
    // [r45-cars] The emergency services' own, food trucks and carts open
    // for business.
    out.extend(Service::ALL.map(Service::model));
    out.extend((0..7).map(|k| VehicleModel { class: VehicleClass::Mid, body: BodyType::FoodTruck, livery: Livery::FoodTruck(k), paint: k, boxed: 1, ..Default::default() }));
    out
}

/// Build a variant in the default palette's paints (see
/// [`vehicle_mesh_with`]).
pub fn vehicle_mesh(model: &VehicleModel) -> VehicleMesh {
    vehicle_mesh_with(model, crate::palette::default_palette())
}

/// Build a variant, its paint and neon from the palette.
pub fn vehicle_mesh_with(model: &VehicleModel, pal: &Palette) -> VehicleMesh {
    let m = variant_key(model);
    build(&m, paint_of(&m, pal), true, pal, None)
}

/// [r17-cars] The near model of a variant, in one of its two levels.
pub fn vehicle_mesh_near(model: &VehicleModel, pal: &Palette, d: NearDetail) -> VehicleMesh {
    let m = variant_key(model);
    build(&m, paint_of(&m, pal), true, pal, Some(d))
}

/// The paint a variant's body comes in, before livery and wear.
fn paint_of(m: &VehicleModel, pal: &Palette) -> [f32; 3] {
    if m.body == BodyType::DeliveryBot { fleet_paint(m.paint) } else { at(&pal.vehicle_paint, m.paint as usize) }
}

/// [r45-polish] Colors that robots' fleets come in, one to a step of the hue.
const FLEETS: u8 = 24;

/// The robot of a fleet whose color is `srgb` (`nd_sim::bots::fleet_colour`).
pub fn robot_model(srgb: [f32; 3]) -> VehicleModel {
    let [r, g, b] = srgb;
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = (hi - lo).max(1e-6);
    let hue = if hi == r { ((g - b) / d).rem_euclid(6.0) } else if hi == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    VehicleModel { body: BodyType::DeliveryBot, livery: Livery::None, paint: (hue / 6.0 * FLEETS as f32).round() as u8 % FLEETS, ..Default::default() }
}

/// A fleet's color as the paint of a machine that stands in the rain.
fn fleet_paint(step: u8) -> [f32; 3] {
    let h = step as f32 / FLEETS as f32 * 6.0;
    let k = |n: f32| ((h + n).rem_euclid(6.0) - 3.0).abs() - 1.0;
    [k(0.0), k(4.0), k(2.0)].map(|v| 0.045 + 0.40 * v.clamp(0.0, 1.0).powf(2.2))
}

// ── builder ─────────────────────────────────────────────────────────────────

use crate::color::{at, mix, mul, rgba as c4};

// [r17-goods] The new goods' lorries (drinks, cement tanker, flask carrier, logs).
#[path = "vehicles_goods.rs"]
mod goods;

// [r31-vehicles] Motorcycles and scooters, seven kinds.
#[path = "vehicles_bikes.rs"]
mod bikes;
pub use bikes::{bike_kind, bike_model, Astride, BikeKind, RiderWear};

// [r18-detail] The near lorries', vans' and buses' parts.
#[path = "vehicle_near_heavy.rs"]
mod heavy;

struct B<'a> {
    m: &'a VehicleModel,
    pal: &'a Palette,
    body: MeshData,
    lights: MeshData,
    fx: MeshData,
    rng: rand_chacha::ChaCha8Rng,
    detail: bool,
    /// [r17-cars] The near model's detail step (`None`: the far model).
    near: Option<NearDetail>,
    /// [r45-cars] A near car's shape: side panels and stripes are laid on
    /// it rather than as flat decals at `|z| = hw`.
    form: Option<form::Form>,
    /// [r45-cars] The closest model's clear parts (windows, lamp covers),
    /// and where people sit in it.
    glass: MeshData,
    seats: Vec<Seat>,
    astride: Option<Astride>,
    board: Option<Board>,
    /// [r45-cars] [`VehicleMesh::switched`].
    switched: Vec<MeshData>,
    /// [r45-cars] Where a near model's walls rust.
    worn: Vec<kit::Worn>,
    /// [r45-cars] The roof over the driver, for signs and beacons: the `x`
    /// of its middle, its height there, half its flat width.
    roof: Option<(f32, f32, f32)>,
    /// [r18-detail] A near model's road wheels, kept apart to turn.
    wheels: Vec<near::WheelPart>,
    /// [r23-fix] A near model's turning part: centre, axis and its mesh
    /// (in the body's frame until `build` centres it).
    spinner: Option<(Vec3, Vec3, MeshData)>,
    /// [r31-vehicles] (PT31-4) The axles drawn so far (the middle of the left
    /// wheel of each), the tractor's and the trailer's apart, whether a
    /// trailer is being drawn, its vertex ranges, and the joint's pivot.
    axles: Vec<Vec3>,
    trailer_axles: Vec<Vec3>,
    in_trailer: Option<(u32, u32, u32, u32)>,
    trailer_body: Vec<std::ops::Range<u32>>,
    trailer_lights: Vec<std::ops::Range<u32>>,
    trailer_glass: Vec<std::ops::Range<u32>>,
    pivot: Option<f32>,
}

impl B<'_> {
    /// [r31-vehicles] The axle of a wheel around `hub` (once, however many
    /// wheels it has: the left one first).
    fn note_axle(&mut self, hub: Vec3) {
        let v = if self.in_trailer.is_some() { &mut self.trailer_axles } else { &mut self.axles };
        if !v.iter().any(|a| (a.x - hub.x).abs() < 0.05) {
            v.push(hub);
        }
    }

    /// [r31-vehicles] What is drawn from here to [`Self::trailer_end`] is
    /// the trailer, turning about `pivot`.
    fn trailer_begin(&mut self, pivot: f32) {
        self.pivot = Some(pivot);
        self.in_trailer = Some((self.body.positions.len() as u32, self.lights.positions.len() as u32, self.glass.positions.len() as u32, self.seats.len() as u32));
    }

    fn trailer_end(&mut self) {
        if let Some((b0, l0, g0, s0)) = self.in_trailer.take() {
            self.trailer_body.push(b0..self.body.positions.len() as u32);
            self.trailer_lights.push(l0..self.lights.positions.len() as u32);
            self.trailer_glass.push(g0..self.glass.positions.len() as u32);
            self.seats[s0 as usize..].iter_mut().for_each(|s| s.aft = true);
        }
    }

    /// A side silhouette `(x, y)` extruded from `-hw` to `hw` across.
    fn ext(&mut self, pts: &[(f32, f32)], hw: f32, col: [f32; 3]) {
        ext_into(&mut self.body, pts, hw, col);
    }

    /// [r45-polish] What `draw` adds to the body is of `kind`: canvas shines
    /// no more than cloth does and a shutter as metal, whatever their color.
    fn made_of(&mut self, kind: u8, draw: impl FnOnce(&mut Self)) {
        let from = self.body.colors.len();
        draw(self);
        self.body.colors[from..].iter_mut().for_each(|c| *c = skin::part([c[0], c[1], c[2]], kind, 1.0));
    }

    /// [r45-polish] A panel across its back at `x` between two heights, its
    /// middle at `z`: a door, a window, the mouth of a hopper.
    fn back(&mut self, x: f32, (y0, y1): (f32, f32), z: f32, w: f32, c: [f32; 4]) {
        self.body.decal(Vec3::new(x - 0.012, (y0 + y1) * 0.5, z), Vec3::Z, Vec3::Y, w, y1 - y0, -Vec3::X, c);
    }

    fn bx(&mut self, c: (f32, f32, f32), s: (f32, f32, f32), col: [f32; 3]) {
        if self.near.is_some_and(|d| d.close()) {
            // [r45-cars] Up close no edge is a knife's.
            let half = Vec3::new(s.0, s.1, s.2) * 0.5;
            let r = (half.min_element() * 0.45).min(0.016);
            skin::puff(&mut self.body, Vec3::new(c.0, c.1, c.2), glam::Quat::IDENTITY, half, r, 1, c4(col));
            return;
        }
        self.body.boxed(Vec3::new(c.0, c.1, c.2), Vec3::new(s.0, s.1, s.2), 0.0, c4(col));
    }

    /// The same panel on both flanks at `|z| = hw`.
    fn sides(&mut self, x: f32, y: f32, hw: f32, w: f32, h: f32, col: [f32; 3]) {
        if let Some(f) = &self.form {
            coach::side_rect(&mut self.body, f, (x - w * 0.5, x + w * 0.5), (y - h * 0.5, y + h * 0.5), 0.003, c4(col));
            return;
        }
        for s in [-1.0f32, 1.0] {
            self.body.decal(Vec3::new(x, y, s * (hw + 0.012)), Vec3::X, Vec3::Y, w, h, Vec3::Z * s, c4(col));
        }
    }

    fn lit_sides(&mut self, x: f32, y: f32, hw: f32, w: f32, h: f32, col: [f32; 3]) {
        if let Some(f) = &self.form {
            coach::side_rect(&mut self.lights, f, (x - w * 0.5, x + w * 0.5), (y - h * 0.5, y + h * 0.5), 0.006, c4(col));
            return;
        }
        for s in [-1.0f32, 1.0] {
            self.lights.decal(Vec3::new(x, y, s * (hw + 0.02)), Vec3::X, Vec3::Y, w, h, Vec3::Z * s, c4(col));
        }
    }

    /// A lamp facing forward (`dir` +1) or back (-1) at `x`.
    fn lamp(&mut self, x: f32, y: f32, z: f32, w: f32, h: f32, dir: f32, col: [f32; 3]) {
        if self.near.is_some() && [HEAD, TAIL, AMBER].contains(&col) {
            heavy::lamp(self, x, y, z, w, h, dir, col);
            return;
        }
        self.lights.decal(Vec3::new(x + dir * 0.02, y, z), Vec3::Z, Vec3::Y, w, h, Vec3::X * dir, c4(col));
    }

    /// A pair of lamps, mirrored across.
    fn lamps(&mut self, x: f32, y: f32, z: f32, w: f32, h: f32, dir: f32, col: [f32; 3]) {
        self.lamp(x, y, z, w, h, dir, col);
        self.lamp(x, y, -z, w, h, dir, col);
    }

    /// A pair of wheels on an axle at `x`, tire outer faces at `|z| = hw`.
    fn axle(&mut self, x: f32, hw: f32, r: f32, w: f32) {
        self.note_axle(Vec3::new(x, r, hw - w * 0.5));
        if !self.detail {
            // Parked at low detail: one dark block per axle.
            self.body.boxed(Vec3::new(x, r * 0.9, 0.0), Vec3::new(r * 1.8, r * 1.8, hw * 2.0), 0.0, c4(TIRE));
            return;
        }
        if let Some(d) = self.near {
            // [r45-cars] A car's rims on a van, a truck's steel wheels on
            // the rest: domed out on the steered axle, hollow on the others.
            if matches!(self.m.body, BodyType::DeliveryVan | BodyType::FoodTruck | BodyType::CyberTruck) {
                rims::axle(self, d, x, r, hw, w);
            } else {
                let deep = self.in_trailer.is_some() || self.axles.iter().any(|a| a.x > x + 0.05);
                rims::truck_axle(self, d, x, r, hw, w, deep);
            }
            return;
        }
        // [r45-polish] Round, and whole before a side that comes down over
        // them (an ambulance far off stood on gray squares).
        let out = hw.max(self.side_at(x, r) + 0.012);
        let hub = if self.m.class == VehicleClass::Cheap && self.m.wear >= 2 { mul(TRIM, 1.5) } else if self.m.class == VehicleClass::Expensive || self.m.tuned { CHROME } else { [0.4, 0.4, 0.42] };
        for s in [-1.0f32, 1.0] {
            let mid = |z: f32| Vec3::new(x, r, s * z);
            self.body.tube_capped(mid(out - w), mid(out), r, if self.axles.len() > 1 { 8 } else { 10 }, false, true, c4(TIRE));
            let rim: Vec<Vec3> = (0..8).map(|i| Vec2::from_angle(i as f32 * std::f32::consts::FRAC_PI_4) * r * 0.62).map(|o| mid(out + 0.006) + o.extend(0.0)).collect();
            self.body.cap(&rim, Vec3::Z * s, c4(hub));
        }
    }

    /// How far out what is drawn of the body stands over a wheel at `x` (0:
    /// nothing comes down before it).
    fn side_at(&self, x: f32, r: f32) -> f32 {
        let over = [(0.0, 1.6), (0.6, 1.2), (-0.6, 1.2)].map(|(dx, y)| Vec2::new(x + dx * r, y * r));
        let mut out = 0.0f32;
        for t in self.body.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(self.body.positions[t[k] as usize]));
            let (u, v) = ((b - a).truncate(), (c - a).truncate());
            let area = u.perp_dot(v);
            if area.abs() < 1e-5 {
                continue;
            }
            for q in over {
                let p = q - a.truncate();
                let (s, t) = (p.perp_dot(v) / area, u.perp_dot(p) / area);
                if s >= 0.0 && t >= 0.0 && s + t <= 1.0 {
                    out = out.max(a.z + (b.z - a.z) * s + (c.z - a.z) * t);
                }
            }
        }
        out
    }

    /// Underglow (fx): light on the road under a body `len` long and `hw`
    /// half as wide, brightest along its edge, gone an arm's length out.
    /// [r45-polish] What lies on the road is a good deal less than the tubes
    /// shine themselves: as bright as they are, one car lit a dark street like
    /// a searchlight.
    fn underglow(&mut self, len: f32, hw: f32, col: [f32; 3]) {
        use std::f32::consts::FRAC_PI_2;
        let (round, k) = ((hw * 0.5).min(0.45), (hw / 0.9).clamp(0.35, 1.0));
        // A rounded rectangle `out` around that edge, two or three points to
        // a corner (a bike's is small).
        let (m, steps): (usize, &[(f32, f32)]) = if hw < 0.5 { (2, &[(-0.40, 0.35), (0.0, 1.0), (0.65, 0.0)]) } else { (3, &[(-0.40, 0.35), (0.0, 1.0), (0.22, 0.30), (0.65, 0.0)]) };
        let ring = |out: f32| -> Vec<Vec3> {
            (0..4 * m)
                .map(|i| {
                    let t = ((i / m) as f32 + (i % m) as f32 / (m - 1) as f32) * FRAC_PI_2;
                    let (x, z) = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)][i / m];
                    let r = (round + out * k).max(0.02);
                    Vec3::new(x * (len * 0.5 - round) + r * t.cos(), 0.07, z * (hw - round) + r * t.sin())
                })
                .collect()
        };
        let rings: Vec<(Vec<Vec3>, [f32; 4])> = steps.iter().map(|&(out, k)| (ring(out), c4(mul(col, k * 0.4)))).collect();
        self.fx.cap(&rings[0].0, Vec3::Y, rings[0].1);
        for w in rings.windows(2) {
            let ((a, ca), (b, cb)) = ((&w[0].0, w[0].1), (&w[1].0, w[1].1));
            for i in 0..a.len() {
                let j = (i + 1) % a.len();
                self.fx.quad([a[i], a[j], b[j], b[i]], ca);
                let n = self.fx.colors.len();
                self.fx.colors[n - 4..].copy_from_slice(&[ca, ca, cb, cb]);
            }
        }
    }

    /// Rust on a flank in color `col`, somewhere between `x0` and `x1`, `y0`
    /// and `y1`.
    #[allow(clippy::too_many_arguments)]
    fn wear_marks(&mut self, x0: f32, x1: f32, y0: f32, y1: f32, hw: f32, col: [f32; 3]) {
        if self.m.wear == 0 || !self.detail {
            return;
        }
        let n = if self.m.wear >= 2 { 4 } else { 1 };
        if self.near.is_some() {
            // (Laid on the metal once the body stands.)
            let seed = self.rng.random();
            self.worn.push(kit::Worn { x: (x0, x1), y: (y0, y1), n, col, seed });
            return;
        }
        for _ in 0..n {
            let x = self.rng.random_range(x0..x1);
            let y = self.rng.random_range(y0..y1);
            let side = if self.rng.random_bool(0.5) { 1.0 } else { -1.0 };
            let w = self.rng.random_range(0.2..0.6);
            let h = self.rng.random_range(0.1..0.3);
            // (Not over a wheel.)
            if self.axles.iter().any(|a| (a.x - x).abs() < a.y + w * 0.5 && y - h * 0.5 < a.y * 2.0) {
                continue;
            }
            self.body.decal(Vec3::new(x, y, side * (hw + 0.014)), Vec3::X, Vec3::Y, w, h, Vec3::Z * side, c4(RUST));
        }
    }
}

/// Extrude a side profile across the width.
fn ext_into(mesh: &mut MeshData, pts: &[(f32, f32)], hw: f32, col: [f32; 3]) {
    let a: Vec<Vec3> = pts.iter().map(|&(x, y)| Vec3::new(x, y, -hw)).collect();
    let b: Vec<Vec3> = pts.iter().map(|&(x, y)| Vec3::new(x, y, hw)).collect();
    mesh.frustum(&a, &b, c4(col));
}

/// A quad on a sloped face from `(x0, y0)` to `(x1, y1)` (a windscreen),
/// `hw` across, lifted along the face normal.
fn slope_quad(mesh: &mut MeshData, p0: (f32, f32), p1: (f32, f32), hw: f32, col: [f32; 3]) {
    let d = Vec2::new(p1.0 - p0.0, p1.1 - p0.1);
    let n = Vec2::new(d.y, -d.x).normalize_or_zero();
    // Face the outside: away from the body's centre line, which sits behind
    // and below a windscreen.
    let out = if n.x + n.y < 0.0 { -n } else { n };
    let o = out * 0.015;
    let a = Vec3::new(p0.0 + o.x, p0.1 + o.y, -hw);
    let b = Vec3::new(p1.0 + o.x, p1.1 + o.y, -hw);
    let c = Vec3::new(p1.0 + o.x, p1.1 + o.y, hw);
    let e = Vec3::new(p0.0 + o.x, p0.1 + o.y, hw);
    mesh.quad_facing([a, b, c, e], Vec3::new(out.x, out.y, 0.0), c4(col));
}

fn build(m: &VehicleModel, paint: [f32; 3], detail: bool, pal: &Palette, near: Option<NearDetail>) -> VehicleMesh {
    let seed = {
        let mut h = nd_sim::hash::Fnv::default();
        for v in [m.body as u64, m.class as u64, m.wear as u64, m.tuned as u64, livery_code(m.livery), m.paint as u64] {
            h.word(v);
        }
        h.0
    };
    let mut b = B { m, pal, body: MeshData::default(), lights: MeshData::default(), fx: MeshData::default(), rng: rand_chacha::ChaCha8Rng::seed_from_u64(seed), detail, near, form: None, glass: MeshData::default(), seats: Vec::new(), astride: None, board: None, switched: Vec::new(), worn: Vec::new(), roof: None, wheels: Vec::new(), spinner: None, axles: Vec::new(), trailer_axles: Vec::new(), in_trailer: None, trailer_body: Vec::new(), trailer_lights: Vec::new(), trailer_glass: Vec::new(), pivot: None };
    // Body colour: livery first, else paint, dulled by wear.
    let livery = livery_colors(m.livery, m.paint, pal);
    let mut col = livery.map(|l| l.0).unwrap_or(paint);
    if m.wear >= 2 {
        col = mix(col, [0.3, 0.29, 0.27], 0.35);
    } else if m.wear == 1 {
        col = mix(col, [0.3, 0.29, 0.27], 0.12);
    }
    match m.body {
        _ if m.livery == Livery::Fire => service::fire_engine(&mut b),
        _ if m.livery == Livery::Ambulance => service::ambulance(&mut b),
        BodyType::Hatchback | BodyType::Sedan | BodyType::Coupe | BodyType::Suv | BodyType::Pickup => match near {
            Some(d) => coach::car(&mut b, col, d),
            None => car(&mut b, col),
        },
        BodyType::CyberTruck => cyber_truck(&mut b, col),
        BodyType::DeliveryVan => delivery_van(&mut b, col),
        BodyType::BoxVan | BodyType::PanelTruck => box_truck(&mut b, col),
        BodyType::Semi => semi(&mut b, col),
        BodyType::GarbageTruck => garbage_truck(&mut b, col),
        BodyType::BubbleBus => {
            // [sc-vehicles] A real low-floor bus's running gear: the front
            // axle 2.8 m behind the nose, the rear one 3.4 m ahead of the
            // tail (Citaro: 2.81 m, wheelbase 5.85 m, 3.49 m). The axles
            // were 1.8 m in from each end, an 8 m wheelbase.
            let len = body_length(BodyType::BubbleBus);
            let h = len * 0.5;
            bus::section(&mut b, &bus::Section { x0: -h, x1: h, front: true, back: true, axles: &[h - 2.8, -h + 3.4], doors: &[h - 1.35, -0.6] }, col)
        }
        BodyType::ArticulatedBus => articulated_bus(&mut b, col),
        BodyType::Motorcycle | BodyType::Scooter | BodyType::AkiraBike => bikes::bike(&mut b, col),
        BodyType::DeliveryBot => air::robot(&mut b, col),
        BodyType::AirTaxi => match near {
            Some(d) => air::air_taxi(&mut b, d, col),
            None => air_taxi(&mut b, col),
        },
        BodyType::Helicopter => match near {
            Some(d) => air::helicopter(&mut b, d, col),
            None => helicopter(&mut b, col),
        },
        BodyType::TowTruck => tow_truck(&mut b, col, false),
        BodyType::HeavyTow => tow_truck(&mut b, col, true),
        BodyType::Flatbed => flatbed(&mut b, col),
        BodyType::Mixer => mixer(&mut b, col),
        BodyType::Tipper => tipper(&mut b, col),
        BodyType::Curtainsider => curtainsider(&mut b, col),
        BodyType::FoodTruck => food_truck(&mut b, col),
        BodyType::DrinksTruck => goods::drinks_truck(&mut b, col),
        BodyType::CementTanker => goods::cement_tanker(&mut b, col),
        BodyType::FlaskCarrier => goods::flask_carrier(&mut b, col),
    }
    if let Some((_, accent, sign)) = livery {
        if m.body != BodyType::FoodTruck {
            livery_marks(&mut b, accent, sign);
        }
    }
    kit::weather(&mut b);
    // [r17-cars] Every part tagged for the paint shader.
    let mut body = b.body;
    // [r23-fix] Dirt measured against the top with the drum on.
    let top = match &b.spinner {
        Some((_, _, d)) => {
            let top = body.positions.iter().chain(d.positions.iter()).map(|p| p[1]).fold(0.5f32, f32::max);
            near::tag_parts_to(&mut body, m, pal, top);
            top
        }
        None => near::tag_parts(&mut body, m, pal),
    };
    let mut glass = b.glass;
    near::tag_parts_to(&mut glass, m, pal, top);
    // [r18-detail] The near wheels, each centred on its axle, tagged as the
    // body (dirt by the body's height) and shared where alike.
    let (wheels, wheel_meshes) = near::finish_wheels(b.wheels, m, pal, top);
    let spinner = b.spinner.map(|(centre, axis, mesh)| near::finish_spinner(mesh, centre, axis, m, pal, top));
    // [r31-vehicles] (PT31-4) The running gear the renderer steers by.
    let mut gear = Gear::from_axles(&b.axles, drawn_length(m));
    if let (Some(pivot), false) = (b.pivot, b.trailer_axles.is_empty()) {
        gear.joint = Some(Joint { pivot, axle: b.trailer_axles.iter().map(|a| a.x).sum::<f32>() / b.trailer_axles.len() as f32 });
    }
    let hazards = if near == Some(NearDetail::Near) { hazards(&b.lights, &b.trailer_lights, m.body.two_wheeler()) } else { MeshData::default() };
    VehicleMesh { body, lights: b.lights, fx: b.fx, glass, seats: b.seats, astride: b.astride, board: b.board, switched: b.switched, hazards, wheels, wheel_meshes, spinner, gear, trailer_body: b.trailer_body, trailer_lights: b.trailer_lights, trailer_glass: b.trailer_glass }
}

/// [r45-cars] The turn signals, shining: one at the outer corner of each
/// head and tail lamp among `lights` (`trailer`: which of them turn with a
/// trailer), on a bike its own amber lamps.
fn hazards(lights: &MeshData, trailer: &[std::ops::Range<u32>], bike: bool) -> MeshData {
    let mut m = MeshData::default();
    let amber = |c: &[f32; 4]| c[2] < c[1] * 0.3 && c[1] > c[0] * 0.3;
    for (end, side) in [(1.0f32, 1.0f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let lamp = |c: &[f32; 4]| c[0] > 1.0 && if bike { amber(c) } else { amber(c) || if end > 0.0 { c[2] > c[0] * 0.5 } else { c[1].max(c[2]) < c[0] * 0.2 } };
        let out = |p: &Vec3| p.x * end + p.z * side;
        let lit = lights.positions.iter().zip(&lights.colors).enumerate().filter(|(i, (_, c))| lamp(c) && !trailer.iter().any(|r| r.contains(&(*i as u32)))).map(|(_, (p, _))| Vec3::from(*p));
        let corner = lit.filter(|p| (0.35..1.45).contains(&p.y) && p.x * end > 0.0 && p.z * side >= 0.0).max_by(|a, b| out(a).total_cmp(&out(b)));
        if let Some(p) = corner {
            skin::puff(&mut m, p + Vec3::new(end * 0.012, 0.0, side * 0.004), glam::Quat::IDENTITY, Vec3::new(0.024, 0.034, 0.052), 0.018, 1, c4(mul(AMBER, 5.0)));
        }
    }
    m
}

// ── cars ────────────────────────────────────────────────────────────────────

/// [r17-cars] A car's main dimensions, shared by the far and near models
/// so the two line up (roof, belt, wheels).
#[derive(Clone, Copy, Debug)]
struct CarDims {
    len: f32,
    fx: f32,
    rx: f32,
    hw: f32,
    /// Class: 0 cheap, 0.5 mid, 1 expensive.
    k: f32,
    tall: bool,
    sill: f32,
    belt: f32,
    hood: f32,
    roof: f32,
    nose: f32,
    cab_f: f32,
    roof_f: f32,
    cab_r: f32,
    roof_r: f32,
    rear_top: f32,
    /// Wheel radius, tire width, the tires' outer faces, the axles.
    r: f32,
    ww: f32,
    whw: f32,
    ax_f: f32,
    ax_r: f32,
}

impl CarDims {
    fn of(m: &VehicleModel) -> CarDims {
        let k = match m.class {
            VehicleClass::Cheap => 0.0,
            VehicleClass::Mid => 0.5,
            VehicleClass::Expensive => 1.0,
        };
        let len = body_length(m.body);
        let (fx, rx) = (len * 0.5, -len * 0.5);
        let mut hw = match m.body {
            BodyType::Hatchback => 0.84,
            BodyType::Suv | BodyType::Pickup => 0.97,
            BodyType::Coupe => 0.93,
            _ => 0.91,
        };
        // Cheap: taller and boxier; expensive: lower and raked.
        let tall = matches!(m.body, BodyType::Suv | BodyType::Pickup);
        let sill = if tall { 0.42 } else { 0.28 - 0.04 * k };
        // [r45-cars] The waist and the hood as high as on real cars (a
        // compact sedan 1.44 m tall has its sills at 0.95 m, a low one at
        // 0.88 m): they were so low on the expensive ones (0.80 and 0.66 m) that
        // the front wheels, 0.70 m tall, stood through the fenders.
        let belt = if tall { 1.12 } else { 0.94 - 0.04 * k } + if m.body == BodyType::Coupe { -0.025 } else { 0.0 };
        let hood = belt - 0.07 - 0.03 * k;
        let roof = match m.body {
            BodyType::Suv | BodyType::Pickup => 1.80,
            BodyType::Coupe => 1.32,
            _ => 1.5 - 0.08 * k,
        };
        let nose = 0.05 + 0.35 * k; // how far the hood line sweeps back
        // [r45-cars] Where the glass meets the body and the roof, as on real
        // cars: the windshield's top ahead of the driver's face, the back
        // glass behind a rear passenger's head.
        let (cab_f, roof_f) = match m.body {
            BodyType::Pickup => (1.05, 0.30),
            BodyType::Hatchback => (fx - 1.16, fx - 1.82 - 0.05 * k),
            BodyType::Coupe => (fx - 1.55 - 0.05 * k, fx - 2.42 - 0.08 * k),
            BodyType::Suv => (fx - 1.45 - 0.05 * k, fx - 2.14 - 0.10 * k),
            _ => (fx - 1.38 - 0.06 * k, fx - 2.10 - 0.12 * k),
        };
        let (cab_r, roof_r) = match m.body {
            BodyType::Hatchback => (rx + 0.10, rx + 0.34 + 0.08 * k),
            BodyType::Sedan => (rx + 0.52 - 0.06 * k, rx + 1.24),
            BodyType::Coupe => (rx + 0.45, rx + 1.55),
            BodyType::Suv => (rx + 0.08, rx + 0.30 + 0.08 * k),
            _ => (-0.75, -0.65), // pickup cab
        };
        let rear_top = if matches!(m.body, BodyType::Sedan | BodyType::Coupe) { belt - 0.02 } else { belt };
        if m.wear >= 2 {
            hw -= 0.02;
        }
        let r = if tall { 0.4 } else { 0.32 + 0.03 * k };
        let (ww, whw) = if m.tuned { (0.34, hw + 0.08) } else { (0.24, hw + 0.01) };
        let ax = len * 0.5 - 0.85 - if tall { 0.1 } else { 0.0 };
        // [sc-vehicles] A hatchback's wheels sit out at the corners: a
        // 2.5 m wheelbase on 3.9 m (Ford Fiesta 2.49 m on 4.04 m, Toyota
        // Yaris 2.55 m on 3.94 m, VW Polo 2.55 m on 4.07 m). It was 2.15 m,
        // a city car's.
        let (ax_f, ax_r) = if m.body == BodyType::Hatchback { (fx - 0.8, rx + 0.62) } else { (ax, -ax + 0.05) };
        CarDims { len, fx, rx, hw, k, tall, sill, belt, hood, roof, nose, cab_f, roof_f, cab_r, roof_r, rear_top, r, ww, whw, ax_f, ax_r }
    }
}

fn car(b: &mut B, col: [f32; 3]) {
    let m = *b.m;
    let CarDims { len, fx, rx, hw, k, sill, belt, hood, roof, nose, cab_f, roof_f, cab_r, roof_r, rear_top, .. } = CarDims::of(&m);
    // Lower body.
    let lower = [(rx, sill), (fx, sill), (fx + 0.03 - 0.1 * k, sill + (hood - sill) * 0.5), (fx - nose, hood), (cab_f, belt), (rx + 0.1, rear_top), (rx - 0.02, sill + (belt - sill) * 0.55)];
    b.ext(&lower, hw, col);
    // Greenhouse and roof.
    let ghw = hw - 0.1 - 0.04 * k;
    b.ext(&[(cab_r, belt), (cab_f, belt), (roof_f, roof), (roof_r, roof)], ghw, GLASS);
    if b.detail {
        b.ext(&[(roof_r - 0.03, roof - 0.02), (roof_f + 0.03, roof - 0.02), (roof_f - 0.02, roof + 0.05), (roof_r + 0.02, roof + 0.05)], ghw + 0.015, if m.livery == Livery::Police { service::WHITE } else { col });
    }
    b.roof = Some((lerp_f(roof_r, roof_f, 0.55), roof + 0.05, ghw - 0.10));
    // B-pillar.
    if b.detail {
        let px = (cab_f + cab_r) * 0.5 - 0.1;
        b.sides(px, (belt + roof) * 0.5, ghw, 0.09, roof - belt, col);
    }
    // Pickup bed: rails and a tailgate.
    if m.body == BodyType::Pickup {
        b.bx(((rx + cab_r) * 0.5, belt + 0.18, hw - 0.04), (cab_r - rx - 0.1, 0.36, 0.08), col);
        b.bx(((rx + cab_r) * 0.5, belt + 0.18, -(hw - 0.04)), (cab_r - rx - 0.1, 0.36, 0.08), col);
        b.bx((rx + 0.04, belt + 0.18, 0.0), (0.08, 0.36, hw * 2.0 - 0.1), col);
        b.bx(((rx + cab_r) * 0.5, belt + 0.02, 0.0), (cab_r - rx - 0.2, 0.04, hw * 2.0 - 0.2), TRIM);
    }
    // Wheels.
    let CarDims { r, ww, whw, ax_f, ax_r, .. } = CarDims::of(&m);
    b.axle(ax_f, whw, r, ww);
    b.axle(ax_r, whw, r, ww);
    // Bumpers: black plastic on cheap cars, body colour otherwise.
    let bumper = if m.class == VehicleClass::Cheap { TRIM } else { mul(col, 0.9) };
    let by = sill + 0.12;
    // [sc-vehicles] Only 4 cm proud of the body (they stood 0.1 m out at
    // each end, so the far model was 0.2 m longer than the near one).
    if b.detail {
        b.bx((fx, by, 0.0), (0.08, 0.2, hw * 2.0 - 0.04), bumper);
        b.bx((rx, by, 0.0), (0.08, 0.2, hw * 2.0 - 0.04), bumper);
    }
    // Lamps.
    let ly = sill + (hood - sill) * 0.55;
    let front = fx + 0.03 - 0.1 * k;
    match m.class {
        VehicleClass::Expensive => {
            b.lamp(front - 0.02, ly + 0.05, 0.0, hw * 1.7, 0.06, 1.0, HEAD);
            b.lamp(rx - 0.02, ly + 0.08, 0.0, hw * 1.85, 0.08, -1.0, TAIL);
            b.sides(0.0, belt - 0.05, hw, len * 0.75, 0.035, CHROME);
        }
        VehicleClass::Mid => {
            b.lamps(front, ly, hw - 0.22, 0.34, 0.14, 1.0, HEAD);
            b.lamps(rx - 0.02, ly + 0.05, hw - 0.18, 0.3, 0.14, -1.0, TAIL);
        }
        VehicleClass::Cheap => {
            // Round-ish old lamps; a beat-up one has a dead headlamp.
            b.lamp(front, ly, hw - 0.25, 0.26, 0.2, 1.0, HEAD);
            let dead = m.wear >= 2;
            b.lamp(front, ly, -(hw - 0.25), 0.26, 0.2, 1.0, if dead { [0.05, 0.05, 0.05] } else { HEAD });
            b.lamps(rx - 0.02, ly, hw - 0.2, 0.22, 0.22, -1.0, TAIL);
        }
    }
    // Beat-up: a primer door, rust round the arches, dents.
    if m.class == VehicleClass::Cheap && m.wear >= 1 && b.detail {
        let door = if b.rng.random_bool(0.5) { PRIMER } else { { let n = b.pal.vehicle_paint.len().max(1); mul(at(&b.pal.vehicle_paint, b.rng.random_range(0..n)), 0.85) } };
        let side = if b.rng.random_bool(0.5) { 1.0 } else { -1.0 };
        let dx = (cab_f + cab_r) * 0.5 + 0.35;
        b.body.decal(Vec3::new(dx, (sill + belt) * 0.5 + 0.04, side * (hw + 0.012)), Vec3::X, Vec3::Y, 0.9, belt - sill - 0.12, Vec3::Z * side, c4(door));
    }
    b.wear_marks(rx + 0.2, fx - 0.2, sill + 0.05, belt - 0.1, hw, col);
    // Tuned: spoiler, neon strips, underglow.
    if m.tuned {
        let sy = rear_top + 0.32;
        b.bx((rx + 0.25, sy, 0.0), (0.32, 0.05, hw * 2.0 - 0.1), TRIM);
        for z in [hw - 0.2, -(hw - 0.2)] {
            b.bx((rx + 0.3, (rear_top + sy) * 0.5, z), (0.08, sy - rear_top, 0.05), TRIM);
        }
        let neon = at(&b.pal.vehicle_neon, m.paint as usize);
        b.lit_sides(0.0, sill + 0.04, hw, len * 0.7, 0.04, neon);
        b.underglow(len * 0.85, hw * 1.05, neon);
    }
    if m.livery == Livery::Police {
        service::police_far(b);
    }
}

/// An angular electric pickup of flat planes with rows of light blocks
/// across its nose and tail ([`wedge`]).
fn cyber_truck(b: &mut B, col: [f32; 3]) {
    let m = *b.m;
    let steel = if m.livery == Livery::None && m.paint <= 3 { [0.55, 0.57, 0.6] } else { col };
    let (len, hw) = (body_length(m.body), 1.0);
    wedge::draw(b, steel);
    if m.tuned {
        let neon = at(&b.pal.vehicle_neon, m.paint as usize);
        if b.near.is_none() {
            b.underglow(len * 0.85, hw * 1.05, neon);
        }
        b.lit_sides(0.0, 0.62, hw + 0.01, len * 0.4, 0.03, neon);
    }
    b.wear_marks(-len * 0.5 + 0.3, len * 0.5 - 0.3, 0.7, 1.1, hw, steel);
}

// ── vans and lorries ────────────────────────────────────────────────────────

/// [r45-cars] A truck's cab, or a van from end to end, in the lines that
/// every distance shares: the far model is pressed from them
/// ([`truck_cab`]), the near ones are built over them (`cab::draw`).
#[derive(Clone, Debug)]
struct CabShape {
    kind: cab::Cab,
    /// The front on the middle line, the back, half the width.
    fx: f32,
    cr: f32,
    hw: f32,
    sill: f32,
    roof: f32,
    /// How far the front falls back behind `fx`, by height.
    nose: Vec<(f32, f32)>,
    /// Lower and upper edge of the windshield.
    screen: (f32, f32),
    /// The wheels under it: where, and their radius.
    wheels: Vec<(f32, f32)>,
    /// Its doors: back edge, front edge, the lower edge of their windows.
    door: (f32, f32, f32),
    /// The floor inside, and the top of the bumper.
    floor: f32,
    bumper: f32,
    /// A window in the back: half its width, its lower and upper edge.
    rear: Option<(f32, f32, f32)>,
    /// A van's load bay with sliding doors.
    bay: bool,
    /// A crew cab's second pair of doors: back and front edge.
    crew: Option<(f32, f32)>,
    /// An opening in the curb side: along the van, and its height.
    hatch: Option<((f32, f32), (f32, f32))>,
}

impl CabShape {
    /// A light truck's cab (3.5 to 7.5 t) over its front wheel.
    fn light(fx: f32, cr: f32, hw: f32, sill: f32, roof: f32, wheel: (f32, f32)) -> CabShape {
        let y = |v: f32| sill + (v - 0.55) * (roof - sill) / 1.9;
        CabShape {
            kind: cab::Cab::Light,
            fx,
            cr,
            hw,
            sill,
            roof,
            nose: vec![(y(0.55), 0.02), (y(0.9), -0.02), (y(1.25), 0.01), (y(1.45), 0.09), (y(2.4), 0.46)],
            screen: (y(1.48), y(2.30)),
            wheels: vec![wheel],
            door: ((fx - 1.36).max(cr + 0.10), fx - 0.14, y(1.36)),
            floor: y(0.94),
            bumper: y(0.82),
            rear: None,
            bay: false,
            crew: None,
            hatch: None,
        }
    }

    /// A heavy truck's day cab.
    fn heavy(fx: f32, cr: f32, hw: f32, sill: f32, roof: f32, wheel: (f32, f32)) -> CabShape {
        let y = |v: f32| sill + (v - 0.55) * (roof - sill) / 2.5;
        CabShape {
            kind: cab::Cab::Heavy,
            fx,
            cr,
            hw,
            sill,
            roof,
            nose: vec![(y(0.55), 0.02), (y(0.9), -0.03), (y(1.5), -0.01), (y(1.75), 0.05), (y(2.9), 0.30)],
            screen: (y(1.80), y(2.80)),
            wheels: vec![wheel],
            door: ((fx - 1.48).max(cr + 0.14), fx - 0.14, y(1.80)),
            floor: y(1.30),
            bumper: y(0.96),
            rear: None,
            bay: false,
            crew: None,
            hatch: None,
        }
    }

    /// Radius of the upright edges in front.
    fn round(&self) -> f32 {
        match self.kind {
            cab::Cab::Van => 0.17,
            cab::Cab::Light => 0.14,
            cab::Cab::Heavy => 0.12,
        }
    }

    /// The headlamps: inner and outer `z`, lower and upper `y`. A heavy
    /// truck wears them in its bumper.
    fn lamps(&self) -> ((f32, f32), (f32, f32)) {
        let z = self.hw - self.round() - 0.02;
        let up = |k: f32| lerp_f(self.bumper, self.screen.0, k);
        match self.kind {
            cab::Cab::Van => ((z - 0.34, z), (up(0.20), up(0.52))),
            cab::Cab::Light => ((z - 0.37, z), (up(0.10), up(0.42))),
            cab::Cab::Heavy => {
                let y0 = self.sill - 0.17;
                ((z - 0.38, z), (lerp_f(y0, self.bumper, 0.50), lerp_f(y0, self.bumper, 0.85)))
            }
        }
    }
}

fn lerp_f(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Draws a cab (a van from end to end) in color `col`.
fn truck_cab(b: &mut B, s: &CabShape, col: [f32; 3]) {
    let nose = skin::Curve::new(&s.nose);
    let x = |y: f32| s.fx - nose.at(y);
    let top = x(s.roof);
    b.roof = Some(((s.cr.max(top - 1.8) + top) * 0.5, s.roof - 0.012, s.hw - s.round()));
    if let Some(d) = b.near {
        cab::draw(b, d, s, col);
        return;
    }
    let mut p = vec![(s.cr, s.sill)];
    p.extend(s.nose.iter().filter(|n| n.0 < s.roof - 0.02).map(|&(y, back)| (s.fx - back, y)));
    p.push((x(s.roof) - 0.05, s.roof - 0.03));
    p.push((s.cr, s.roof));
    b.ext(&p, s.hw, col);
    let (y0, y1) = s.screen;
    let look = near::look_hash(b.m);
    let dark_posts = cab::dark_posts(s.kind, look, b.m.class);
    slope_quad(&mut b.body, (x(y0) + 0.012, y0), (x(y1) + 0.012, y1), s.hw - if dark_posts { 0.01 } else { 0.09 }, GLASS);
    // The door's window, short of the windshield's pillar.
    let (d0, d1, belt) = s.door;
    let top = s.roof - 0.20;
    let (w0, w1) = (d0 + 0.08, (d1 - 0.05).min(x((belt + top) * 0.5) - 0.22));
    b.sides((w0 + w1) * 0.5, (belt + top) * 0.5, s.hw, w1 - w0, top - belt, GLASS);
    if dark_posts {
        // Over the corners, and down them to the bumper.
        for side in [-1.0f32, 1.0] {
            let at = |x: f32, y: f32| Vec3::new(x, y, side * (s.hw + 0.012));
            b.body.quad_facing([at(w1, belt), at(x(belt), belt), at(x(top), top), at(w1, top)], Vec3::Z * side, c4(GLASS));
            let front = |y: f32, z: f32| Vec3::new(x(y) + 0.02, y, side * z);
            b.body.quad_facing([front(s.bumper, s.hw - 0.11), front(s.bumper, s.hw), front(y0, s.hw), front(y0, s.hw - 0.11)], Vec3::X, c4(near::GRILLE));
        }
    }
    if let Some((x0, x1)) = s.crew {
        b.sides((x0 + x1) * 0.5, (belt + top) * 0.5, s.hw, x1 - x0 - 0.15, top - belt, GLASS);
    }
    let ((z0, z1), (l0, l1)) = s.lamps();
    let yl = (l0 + l1) * 0.5;
    let (low, front) = if s.kind == cab::Cab::Van { (s.sill, 0.02) } else { (s.sill - 0.13, 0.045) };
    b.lamps(x(yl) + if s.kind == cab::Cab::Heavy { 0.05 } else { 0.01 }, yl, (z0 + z1) * 0.5, z1 - z0, l1 - l0, 1.0, HEAD);
    b.bx((s.fx + front - 0.05, (low + s.bumper) * 0.5, 0.0), (0.10, s.bumper - low, s.hw * 2.0 + 0.02), TRIM);
    // [r45-polish] The dark of its grille; the mirrors on their arms.
    let (half, (k0, k1)) = cab::dark_front(s.kind, look, z1);
    let (g0, g1) = (lerp_f(s.bumper, s.screen.0, k0), lerp_f(s.bumper, s.screen.0, k1));
    slope_quad(&mut b.body, (x(g0) + 0.012, g0), (x(g1) + 0.012, g1), half, near::GRILLE);
    if s.kind != cab::Cab::Van {
        let y = lerp_f(s.screen.0, s.screen.1, 0.45);
        let (at, high) = (x(y) - 0.02, if s.kind == cab::Cab::Heavy { 0.76 } else { 0.38 });
        for side in [-1.0f32, 1.0] {
            let c = Vec3::new(at, y, side * (s.hw + 0.18));
            for dir in [-Vec3::X, Vec3::X] {
                b.body.decal(c + dir * 0.05, Vec3::Z, Vec3::Y, 0.23, high, dir, c4(TRIM));
            }
            b.body.decal(c + Vec3::Z * side * 0.115, Vec3::X, Vec3::Y, 0.10, high, Vec3::Z * side, c4(TRIM));
        }
    }
    if let Some((z, y0, y1)) = s.rear {
        b.back(s.cr, (y0, y1), 0.0, z * 2.0, c4(GLASS));
    }
}

fn delivery_van(b: &mut B, col: [f32; 3]) {
    let len = body_length(BodyType::DeliveryVan);
    let (fx, rx) = (len * 0.5, -len * 0.5);
    let hw = 1.0;
    let r = 0.36;
    let axles = [fx - 0.92, rx + 1.05];
    let shape = CabShape {
        kind: cab::Cab::Van,
        fx,
        cr: rx,
        hw,
        sill: 0.36,
        roof: 2.5,
        nose: vec![(0.36, 0.05), (0.55, 0.0), (0.85, 0.01), (1.02, 0.12), (1.20, 0.42), (1.28, 0.50), (2.30, 1.10), (2.48, 1.28)],
        screen: (1.30, 2.32),
        wheels: axles.iter().map(|&x| (x, r)).collect(),
        door: (fx - 2.14, fx - 0.98, 1.38),
        floor: 0.62,
        bumper: 0.66,
        rear: None,
        bay: true,
        crew: None,
        hatch: None,
    };
    truck_cab(b, &shape, col);
    for x in axles {
        b.axle(x, hw - 0.01, r, 0.24);
    }
    if b.near.is_none() {
        b.lamps(rx, 1.1, hw - 0.12, 0.10, 0.44, -1.0, TAIL);
        // Rear doors split line, a window in each.
        b.back(rx, (0.55, 2.35), 0.0, 0.03, c4(mul(col, 0.4)));
        for s in [-1.0f32, 1.0] {
            b.back(rx, (1.42, 2.22), s * 0.43, 0.70, c4(GLASS));
        }
    }
    b.wear_marks(rx + 0.3, fx - 0.5, 0.5, 2.0, hw, col);
}

/// Box van (cab and a box) and panel truck (longer, ribbed, roller door).
fn box_truck(b: &mut B, col: [f32; 3]) {
    let m = *b.m;
    let panel = m.body == BodyType::PanelTruck;
    let len = body_length(m.body);
    let (fx, rx) = (len * 0.5, -len * 0.5);
    let hw = if panel { 1.2 } else { 1.05 };
    let cab_len = 1.8;
    let cab_col = if m.livery == Livery::None { mix(col, [0.8, 0.8, 0.82], 0.5) } else { col };
    // Cab. [sc-vehicles] The panel truck (an 18-26 t rigid on 22.5-inch
    // wheels) has a heavy lorry's day cab; the box van a light truck's
    // (Isuzu N-series, about 2.3 m).
    let cr = fx - cab_len;
    let r = if panel { 0.48 } else { 0.39 };
    let shape = if panel { CabShape::heavy(fx, cr, hw - 0.05, 0.60, HEAVY_CAB_ROOF, (fx - 0.9, r)) } else { CabShape::light(fx, cr, hw - 0.05, 0.50, 2.45, (fx - 0.9, r)) };
    truck_cab(b, &shape, cab_col);
    // Box.
    let top = if panel { 3.5 } else { 3.0 };
    // [r45-cars] Its floor clear of the tires (it was 0.75 m up, the wheels
    // of the panel truck stand 0.96 m tall).
    let floor = if panel { 1.02 } else { 0.86 };
    let box_col = if m.livery == Livery::None { [0.78, 0.78, 0.76] } else { col };
    heavy::box_body(b, (rx, cr - 0.08), (floor, top), hw, box_col, heavy::Walls::Sheet, if panel || near::look_hash(&m) % 2 == 0 { heavy::Doors::Roller } else { heavy::Doors::Swing });
    if b.near.is_none() {
        // Chassis rail.
        b.bx(((rx + fx) * 0.5, 0.6, 0.0), (len - 0.4, 0.25, hw * 1.4), TRIM);
    }
    if panel && b.detail && b.near.is_none() {
        for i in 1..6 {
            let x = rx + (cr - rx) * i as f32 / 6.0;
            b.sides(x, (floor + top) * 0.5, hw, 0.05, top - floor - 0.3, mul(box_col, 0.8));
        }
    }
    // [sc-vehicles] The panel truck on 295/80 R22.5 (0.48 m radius
    // loaded); the box van, a 3.5-7.5 t light truck, on 215/85 R16 or
    // 225/75 R17.5 (0.39 m). It wore the heavy lorry's wheels too.
    b.axle(fx - 0.9, hw + 0.02, r, 0.3);
    b.axle(rx + 1.1, hw + 0.02, r, 0.3);
    if panel {
        b.axle(rx + 2.2, hw + 0.02, r, 0.3);
    }
    b.lamps(rx, 0.60, hw - 0.30, 0.42, 0.13, -1.0, TAIL);
    if b.near.is_none() {
        b.lamps(rx, top - 0.1, hw - 0.1, 0.08, 0.08, -1.0, AMBER);
    }
    b.wear_marks(rx + 0.3, cr - 0.3, floor + 0.2, top - 0.3, hw, box_col);
    if b.near.is_some() {
        let rears: &[f32] = if panel { &[rx + 1.1, rx + 2.2] } else { &[rx + 1.1] };
        heavy::chassis(b, heavy::Ahead::Axle(fx - 0.9), rears, r, hw, Some((rx, 0.55)));
    }
}


// ── [r14-materials] site lorries ───────────────────────────────────────────

/// A heavy truck's cab at the front (`fx`), `hw` half wide; returns the x
/// of its back.
fn site_cab(b: &mut B, fx: f32, hw: f32, col: [f32; 3]) -> f32 {
    let cr = fx - 1.9;
    truck_cab(b, &CabShape::heavy(fx, cr, hw - 0.05, 0.60, HEAVY_CAB_ROOF, (fx - 0.95, 0.5)), col);
    cr
}

/// [sc-vehicles] Roof of a heavy lorry's day cab over the ground: a
/// Mercedes Arocs M-cab or a DAF CF day cab on a 22.5-inch-wheeled
/// chassis stands 3.0-3.1 m (the cab floor about 1.3 m up). It was 2.45 m,
/// a 3.5 t light truck's cab on a 26 t chassis.
const HEAVY_CAB_ROOF: f32 = 3.05;

/// The start of a site lorry: its cab (the body colour, or pale grey on
/// a plain lorry) and running gear, the deck at `deck`. Returns the rear
/// and the back of the cab.
fn site_lorry(b: &mut B, col: [f32; 3], hw: f32, deck: f32) -> (f32, f32) {
    let m = *b.m;
    let len = body_length(m.body);
    let (fx, rx) = (len * 0.5, -len * 0.5);
    let cab_col = if m.livery == Livery::None { mix(col, [0.8, 0.8, 0.82], 0.5) } else { col };
    let cr = site_cab(b, fx, hw, cab_col);
    site_running_gear(b, fx, rx, hw, deck);
    (rx, cr)
}

/// Wheels, chassis rail and tail lamps shared by the site lorries.
fn site_running_gear(b: &mut B, fx: f32, rx: f32, hw: f32, deck: f32) {
    if b.near.is_none() {
        b.bx(((rx + fx) * 0.5, 0.6, 0.0), (fx - rx - 0.4, 0.25, hw * 1.4), TRIM);
    }
    let r = 0.5;
    b.axle(fx - 0.95, hw + 0.02, r, 0.3);
    b.axle(rx + 1.2, hw + 0.02, r, 0.32);
    b.axle(rx + 2.35, hw + 0.02, r, 0.32);
    b.lamps(rx, 0.62, hw - 0.30, 0.42, 0.13, -1.0, TAIL);
    let _ = deck;
    if b.near.is_some() {
        heavy::chassis(b, heavy::Ahead::Axle(fx - 0.95), &[rx + 1.2, rx + 2.35], r, hw, Some((rx, 0.55)));
    }
}

/// A flat-deck lorry with a loader crane folded behind the cab and its
/// load on the deck (`VehicleModel::boxed`, a `Load` code): timber in
/// strapped packs, steel beams, bundled rebar, brick pallets, glass on an
/// A-frame, pipe, a scrap heap or crates.
fn flatbed(b: &mut B, col: [f32; 3]) {
    let m = *b.m;
    let len = body_length(m.body);
    let (fx, rx) = (len * 0.5, -len * 0.5);
    let hw = 1.22;
    let cab_col = if m.livery == Livery::None { mix(col, [0.8, 0.8, 0.82], 0.5) } else { col };
    let cr = site_cab(b, fx, hw, cab_col);
    // The crane: a post and a folded boom just behind the cab.
    let crane = [0.68, 0.496, 0.096];
    if b.near.is_some() {
        loads::crane(b, cr - 0.35, hw, crane);
    } else {
        b.bx((cr - 0.35, 1.6, 0.0), (0.34, 2.1, 0.36), crane);
        b.bx((cr - 0.35, 2.36, 0.0), (0.38, 0.40, hw * 1.7), crane);
    }
    // The deck: a steel floor with low side rails.
    let deck = 1.15;
    let (d0, d1) = (rx, cr - 0.7);
    b.bx(((d0 + d1) * 0.5, deck - 0.1, 0.0), (d1 - d0, 0.2, hw * 2.0), mul(col, 0.55));
    b.bx((d1 + 0.05, deck + 0.6, 0.0), (0.1, 1.2, hw * 2.0), mul(col, 0.7));
    site_running_gear(b, fx, rx, hw, deck);
    heavy::deck(b, d0, d1, deck, hw, col);
    let load = nd_sim::vehicle::Load::from_code(m.boxed);
    if b.near.is_some() {
        if let Some(l) = load {
            loads::load(b, l, d0, d1, deck, hw);
        }
        b.wear_marks(rx + 0.3, cr - 0.3, 1.02, 1.12, hw, mul(col, 0.5));
        return;
    }
    let (mid, l) = ((d0 + d1) * 0.5, d1 - d0 - 0.4);
    let strap = [0.9, 0.55, 0.1];
    use nd_sim::vehicle::Load as L;
    match load {
        Some(L::Timber) => {
            // Three packs of sawn boards, pale wood, strapped.
            let wood = [0.72, 0.56, 0.36];
            for i in 0..3 {
                let x = d0 + 0.3 + (i as f32 + 0.5) * l / 3.0;
                b.bx((x, deck + 0.45, 0.0), (l / 3.0 - 0.15, 0.9, hw * 1.7), wood);
                b.bx((x, deck + 0.45, 0.0), (0.06, 0.94, hw * 1.74), strap);
            }
        }
        Some(L::Steel) => {
            // I-beams side by side: dark steel with the flanges showing.
            let steel = [0.32, 0.3, 0.3];
            for k in 0..4 {
                let z = -hw * 0.75 + k as f32 * hw * 0.5;
                b.bx((mid, deck + 0.05, z), (l, 0.08, 0.42), steel);
                b.bx((mid, deck + 0.3, z), (l, 0.42, 0.06), steel);
                b.bx((mid, deck + 0.55, z), (l, 0.08, 0.42), steel);
            }
            b.bx((mid - l * 0.3, deck + 0.35, 0.0), (0.06, 0.66, hw * 1.9), strap);
            b.bx((mid + l * 0.3, deck + 0.35, 0.0), (0.06, 0.66, hw * 1.9), strap);
        }
        Some(L::Rebar) => {
            // Bundles of rust-brown bar.
            let rust = [0.45, 0.24, 0.14];
            for k in 0..3 {
                let z = -hw * 0.6 + k as f32 * hw * 0.6;
                b.bx((mid, deck + 0.22, z), (l, 0.4, 0.55), rust);
            }
            b.bx((mid, deck + 0.22, 0.0), (0.06, 0.44, hw * 1.9), strap);
        }
        Some(L::BrickPallets) => {
            // Cubes of brick on pallets, two rows.
            let brick = [0.58, 0.26, 0.18];
            let n = ((l / 1.2).floor() as i32).max(2);
            for i in 0..n {
                let x = d0 + 0.3 + (i as f32 + 0.5) * l / n as f32;
                for z in [-hw * 0.5, hw * 0.5] {
                    b.bx((x, deck + 0.08, z), (1.0, 0.14, 1.0), [0.55, 0.45, 0.3]);
                    b.bx((x, deck + 0.55, z), (0.95, 0.8, 0.95), brick);
                }
            }
        }
        Some(L::Glass) => {
            // An A-frame rack with glass panes leaning on both sides.
            let frame = [0.2, 0.22, 0.25];
            b.bx((mid, deck + 0.9, 0.0), (l, 1.8, 0.12), frame);
            for s in [-1.0f32, 1.0] {
                for k in 0..3 {
                    b.bx((mid, deck + 0.9, s * (0.15 + k as f32 * 0.08)), (l * 0.95, 1.7, 0.04), [0.45, 0.62, 0.68]);
                }
            }
        }
        Some(L::Pipe) => {
            let pvc = [0.82, 0.82, 0.8];
            for row in 0..2 {
                for k in 0..5 {
                    let z = -hw * 0.8 + k as f32 * hw * 0.4;
                    b.body.tube_capped(Vec3::new(d0 + 0.3, deck + 0.18 + row as f32 * 0.32, z), Vec3::new(d1 - 0.1, deck + 0.18 + row as f32 * 0.32, z), 0.15, 6, true, true, c4(pvc));
                }
            }
        }
        Some(L::Scrap) => {
            // A low heap of rusty plate and sheet.
            let rust = [0.4, 0.24, 0.16];
            b.bx((mid, deck + 0.25, 0.0), (l, 0.5, hw * 1.7), rust);
            b.bx((mid - 0.6, deck + 0.6, 0.2), (l * 0.5, 0.3, hw), mul(rust, 0.8));
        }
        Some(L::Logs) => goods::logs_on_deck(b, d0, d1, deck, hw),
        Some(L::Crates) => {
            let wood = [0.6, 0.48, 0.32];
            b.bx((mid, deck + 0.5, 0.0), (l * 0.8, 1.0, hw * 1.6), wood);
            b.bx((mid, deck + 0.5, 0.0), (0.06, 1.04, hw * 1.64), strap);
        }
        None => {}
    }
    b.wear_marks(rx + 0.3, cr - 0.3, 1.02, 1.12, hw, mul(col, 0.5));
}

/// A concrete mixer: the cab, the water tank behind it, and the drum: a
/// long barrel tapered to a hub at the front and to its mouth at the back,
/// its axis tilted up toward the back, spiral fins round it, the loading
/// hopper over the mouth and the chute under it. [r22-signs] (Harvey's
/// flag of 11-28, "our cement trucks should have it too") It was a fat
/// ten-sided tube sloping down to the back with a cone on its end: it read
/// as a seed, not a mixer drum.
fn mixer(b: &mut B, col: [f32; 3]) {
    let m = *b.m;
    let len = body_length(m.body);
    let (fx, rx) = (len * 0.5, -len * 0.5);
    let hw = 1.2;
    let cab_col = if m.livery == Livery::None { mix(col, [0.8, 0.8, 0.82], 0.5) } else { col };
    let cr = site_cab(b, fx, hw, cab_col);
    site_running_gear(b, fx, rx, hw, 1.2);
    let drum = if m.livery == Livery::None { [0.86, 0.86, 0.82] } else { col };
    let fin = if m.livery == Livery::None { [0.78, 0.42, 0.10] } else { mix(col, [0.1, 0.1, 0.1], 0.45) };
    let steel = [0.32, 0.32, 0.34];
    // The drum: front hub low behind the tank, mouth high at the back.
    let (a, z) = (Vec3::new(cr - 0.7, 2.0, 0.0), Vec3::new(rx + 0.5, 2.62, 0.0));
    let profile: [(f32, f32); 7] = [(0.0, 0.32), (0.07, 0.72), (0.2, 1.0), (0.4, 1.1), (0.62, 1.0), (0.85, 0.72), (1.0, 0.5)];
    let axis = (z - a).normalize();
    let tank = mix(cab_col, [0.7, 0.72, 0.75], 0.5);
    let rim = profile[6].1;
    if let Some(d) = b.near {
        // [r23-fix] The drum, its mouth and its fins are a part of their
        // own, turned by the renderer while the truck is on the road.
        b.spinner = Some((a, axis, loads::drum(d, a, z, &profile, drum, fin)));
        loads::mixer_frame(b, rx, cr, a, z, 0.80, rim, tank, cab_col);
        return;
    }
    // Frame under the drum, the water tank across it behind the cab.
    b.bx(((rx + cr) * 0.5, 0.95, 0.0), (cr - rx - 0.3, 0.3, hw * 1.5), TRIM);
    let wt = cr - 0.32;
    b.body.tube_capped(Vec3::new(wt, 1.50, -0.9), Vec3::new(wt, 1.50, 0.9), 0.3, 8, true, true, c4(tank));
    let sides = 10;
    let p1 = axis.cross(Vec3::Y).normalize();
    let p2 = axis.cross(p1).normalize();
    let ring = |t: f32, r: f32| -> Vec<Vec3> {
        let c = a.lerp(z, t);
        (0..sides).map(|i| c + (p1 * (i as f32 / sides as f32 * std::f32::consts::TAU).cos() + p2 * (i as f32 / sides as f32 * std::f32::consts::TAU).sin()) * r).collect()
    };
    for w in profile.windows(2) {
        let (ta, ra) = w[0];
        let (tb, rb) = w[1];
        b.body.frustum_capped(&ring(ta, ra), &ring(tb, rb), ta == 0.0, false, c4(drum));
    }
    // The mouth: dark inside the rim.
    b.body.cap(&ring(1.0 - 0.12 / a.distance(z), rim * 0.92), axis, c4([0.15, 0.148, 0.14]));
    // The radius of the drum's skin at `t` along it.
    let radius = |t: f32| -> f32 {
        let k = profile.windows(2).position(|w| t <= w[1].0).unwrap_or(5);
        let ((ta, ra), (tb, rb)) = (profile[k], profile[k + 1]);
        ra + (rb - ra) * ((t - ta) / (tb - ta)).clamp(0.0, 1.0)
    };
    if b.detail {
        // Spiral fins around it, two starts of a turn and a half: painted
        // ribbons a hand wide standing proud of the skin, what says it turns.
        let segs = 9;
        for start in 0..2 {
            let at = |s: usize| -> Vec3 {
                let t = 0.08 + 0.68 * s as f32 / segs as f32;
                let th = start as f32 * std::f32::consts::PI + t * 1.5 * std::f32::consts::TAU;
                a.lerp(z, t) + (p1 * th.cos() + p2 * th.sin()) * (radius(t) + 0.03)
            };
            for s in 0..segs {
                let (p, q) = (at(s), at(s + 1));
                let mid = (p + q) * 0.5;
                let out = (mid - a.lerp(z, (mid - a).dot(axis) / (z - a).length())).normalize_or_zero();
                let wide = (q - p).cross(out).normalize_or_zero() * 0.07;
                b.body.quad_facing([p - wide, q - wide, q + wide, p + wide], out, c4(fin));
            }
        }
        // The rollers' frame at the back, up beside the mouth to the hopper,
        // and the pedestal at the front.
        for s in [-1.0f32, 1.0] {
            b.body.beam(Vec3::new(rx + 0.90, 1.0, s * 0.80), Vec3::new(z.x - 0.05, z.y + rim + 0.15, s * 0.55), 0.13, c4([0.075, 0.077, 0.082]));
        }
        b.bx((a.x + 0.10, 1.45, 0.0), (0.35, 0.7, 0.6), steel);
        // The hopper over the mouth and the chute under it.
        let top = z + Vec3::Y * (rim + 0.12);
        let painted = c4(mul(cab_col, 0.9));
        b.body.lathe(Vec2::new(top.x - 0.1, 0.0), &[(0.2, top.y - 0.15), (0.5, top.y + 0.4)], 8, painted);
        b.body.beam(Vec3::new(z.x - 0.02, z.y - rim * 0.85, 0.0), Vec3::new(rx + 0.22, 1.42, 0.10), 0.36, c4([0.30, 0.295, 0.28]));
    }
    b.wear_marks(rx + 0.3, cr - 0.3, 1.0, 2.4, hw, col);
}

/// A tipper: the cab and an open steel body, a heap of sand showing.
fn tipper(b: &mut B, col: [f32; 3]) {
    let m = *b.m;
    let hw = 1.2;
    let (rx, cr) = site_lorry(b, col, hw, 1.2);
    let body = if m.livery == Livery::None { mul(col, 0.8) } else { col };
    let (x0, x1, y0, y1) = (rx + 0.05, cr - 0.25, 1.08, 2.3);
    let sand = [0.52, 0.43, 0.29];
    b.wear_marks(x0 + 0.2, x1 - 0.2, y0 + 0.2, y1 - 0.2, hw, body);
    if b.near.is_some() {
        works::tipper_bed(b, (x0, x1), (y0, y1), hw, body, sand);
        return;
    }
    // Floor, sides, front wall (a cab guard) and tailgate.
    b.bx(((x0 + x1) * 0.5, y0, 0.0), (x1 - x0, 0.15, hw * 2.0), body);
    for s in [-1.0f32, 1.0] {
        b.bx(((x0 + x1) * 0.5, (y0 + y1) * 0.5, s * (hw - 0.04)), (x1 - x0, y1 - y0, 0.08), body);
    }
    b.bx((x1, (y0 + y1) * 0.5 + 0.15, 0.0), (0.1, y1 - y0 + 0.3, hw * 2.0), body);
    b.bx((x0, (y0 + y1) * 0.5, 0.0), (0.1, y1 - y0, hw * 2.0), mul(body, 0.85));
    // The load: a heap of sand from below the rim along the walls to a ridge
    // over it.
    let (mid, half) = ((x0 + x1) * 0.5, (x1 - x0) * 0.5 - 0.05);
    let ring = |x: f32, y: f32, z: f32| [Vec3::new(mid - x, y, -z), Vec3::new(mid + x, y, -z), Vec3::new(mid + x, y, z), Vec3::new(mid - x, y, z)];
    b.body.frustum_capped(&ring(half, y1 - 0.34, hw - 0.08), &ring(half * 0.62, y1 + 0.28, 0.22), false, true, skin::part(sand, kind::ROUGH, 1.0));
}

/// A curtain-sider: a box body whose sides are tarpaulin curtains, with
/// the strap buckles down the sides; pallets of roofing and insulation.
fn curtainsider(b: &mut B, col: [f32; 3]) {
    let m = *b.m;
    let hw = 1.22;
    let (rx, cr) = site_lorry(b, col, hw, 1.1);
    let top = 3.5;
    // [r34-offroad] A military lorry's tilt is olive canvas, its roof rail
    // painted to match (the bright steel roof read as a white box).
    let military = m.livery == Livery::Military;
    let tarp = if m.livery == Livery::None {
        [0.25, 0.32, 0.42]
    } else if military {
        mix(col, [0.2, 0.2, 0.12], 0.4)
    } else {
        mix(col, [0.2, 0.2, 0.22], 0.3)
    };
    heavy::box_body(b, (rx, cr - 0.1), (1.03, top), hw, tarp, heavy::Walls::Curtain, heavy::Doors::Swing);
    if b.near.is_none() {
        if b.detail {
            for i in 1..9 {
                let x = rx + (cr - 0.1 - rx) * i as f32 / 9.0;
                b.sides(x, 1.9, hw, 0.04, 1.9, mul(tarp, 0.6));
            }
        }
        b.lamps(rx - 0.02, top - 0.1, hw - 0.1, 0.08, 0.08, -1.0, AMBER);
        b.wear_marks(rx + 0.3, cr - 0.3, 1.0, top - 0.3, hw, tarp);
    }
}

/// [r8] Where each box aboard a container chassis rides: the x of its
/// middle along the rig, for boxes `forty` (in loading order). A forty on
/// the deck's middle; twenties end to end on a forty-foot chassis, or one
/// alone on the twenty.
///
/// [r19-flagsR] (Harvey's flag FL18: two boxes z-fighting on one trailer)
/// Each slot holds one box: a twenty-foot chassis one box, a forty-foot one
/// a forty or two twenties. Boxes past what the deck holds get no place
/// (the list is shorter than `forty`), so they are not drawn rather than
/// drawn inside one another.
pub fn boxes_on_chassis(boxed: u8, forty: &[bool]) -> Vec<f32> {
    let Some((mid, _)) = chassis_deck(boxed) else { return Vec::new() };
    let long = nd_sim::vehicle::chassis_of(boxed) == Some(true);
    let cap = if long { 2 } else { 1 };
    let half = crate::CONTAINER_20 * 0.5 + 0.03;
    let mut out = Vec::new();
    let mut used = 0;
    for &f in forty {
        let need = if f && long { 2 } else { 1 };
        if used + need > cap {
            break;
        }
        out.push(if !long || f {
            mid
        } else if used == 0 {
            mid + half
        } else {
            mid - half
        });
        used += need;
    }
    out
}

/// [r8] Height of a straddle carrier's frame: it lifts a box clear over
/// one stacked three high.
pub const CARRIER_H: f32 = 12.6;
/// Half its length and width between the legs.
pub const CARRIER_HL: f32 = 4.6;
pub const CARRIER_HW: f32 = 2.05;

/// [r8] A straddle carrier, as the port and the yards run them: four tall
/// legs on wheels either side of the box it carries, a top frame with the
/// hoist, the driver's cab perched at one top corner, worn safety-yellow
/// paint and a beacon. Its own origin on the ground between the legs,
/// length along +x. The spreader the box hangs from is drawn apart
/// ([`spreader_mesh`]), moving with the box.
pub fn straddle_carrier_mesh() -> MeshData {
    let mut m = MeshData::default();
    let paint = [0.62, 0.46, 0.08];
    let dark = [0.08, 0.08, 0.085];
    let (hl, hw, h) = (CARRIER_HL, CARRIER_HW, CARRIER_H);
    for x in [-hl, hl] {
        for z in [-hw, hw] {
            m.boxed(Vec3::new(x, h * 0.5 + 0.4, z), Vec3::new(0.55, h - 0.8, 0.55), 0.0, c4(paint));
            m.boxed(Vec3::new(x, 0.5, z), Vec3::new(1.1, 1.0, 0.5), 0.0, c4(TIRE));
        }
        // Cross beam over each pair of legs.
        m.boxed(Vec3::new(x, h - 0.2, 0.0), Vec3::new(0.7, 0.7, hw * 2.0 + 0.5), 0.0, c4(paint));
    }
    // Side girders along the top and low wheel beams.
    for z in [-hw, hw] {
        m.boxed(Vec3::new(0.0, h + 0.2, z), Vec3::new(hl * 2.0 + 0.6, 0.8, 0.5), 0.0, c4(mul(paint, 0.92)));
        m.boxed(Vec3::new(0.0, 1.3, z), Vec3::new(hl * 2.0 + 0.6, 0.5, 0.45), 0.0, c4(mul(paint, 0.85)));
        // Rust and grime down the legs.
        m.boxed(Vec3::new(hl + 0.29, h * 0.35, z), Vec3::new(0.02, h * 0.5, 0.4), 0.0, c4([0.3, 0.16, 0.07]));
    }
    // Hoist gear on top, the cab at the front corner with its glass.
    // [sc-cross] The cab within the machine's width, between the box
    // (1.22 m off the middle) and the leg's outer face: a 1-over-3
    // carrier is 4.87 m wide overall with its cab (Konecranes Noell data
    // sheet; CMPort 4.87 m) and 3.5 m clear inside (Kalmar data sheet).
    // The cab hung 1.6 m outside the legs and made it 6.0 m wide.
    let (cz0, cz1) = (1.3, hw + 0.3);
    let cz = (cz0 + cz1) * 0.5;
    m.boxed(Vec3::new(0.0, h + 0.9, 0.0), Vec3::new(3.0, 0.8, 1.6), 0.0, c4(mul(paint, 0.7)));
    m.boxed(Vec3::new(hl - 0.4, h - 1.2, cz), Vec3::new(1.8, 2.0, cz1 - cz0), 0.0, c4(mul(paint, 0.95)));
    m.decal(Vec3::new(hl + 0.52, h - 1.0, cz), Vec3::Z, Vec3::Y, cz1 - cz0 - 0.2, 1.0, Vec3::X, c4(GLASS));
    m.decal(Vec3::new(hl - 0.4, h - 1.0, cz1 + 0.02), Vec3::X, Vec3::Y, 1.5, 1.0, Vec3::Z, c4(GLASS));
    // Hazard chevrons low on the legs.
    for x in [-hl, hl] {
        for z in [-hw, hw] {
            m.boxed(Vec3::new(x, 2.2, z), Vec3::new(0.57, 0.5, 0.57), 0.0, c4(dark));
        }
    }
    m
}

/// [r8] The amber beacon on a carrier's roof (drawn lit).
pub fn carrier_beacon_mesh() -> MeshData {
    let mut m = MeshData::default();
    m.boxed(Vec3::new(0.0, CARRIER_H + 1.45, 0.0), Vec3::new(0.35, 0.3, 0.35), 0.0, c4(AMBER));
    m
}

/// [r8] A spreader: the frame that locks onto a box's four top corner
/// castings, its origin at the top of the box, length along +x for a
/// forty-foot box (scale x by half for a twenty).
pub fn spreader_mesh() -> MeshData {
    let mut m = MeshData::default();
    let paint = [0.55, 0.42, 0.1];
    m.boxed(Vec3::new(0.0, 0.18, 0.0), Vec3::new(crate::CONTAINER_40 - 0.2, 0.22, 0.35), 0.0, c4(paint));
    for x in [-1.0f32, 1.0] {
        m.boxed(Vec3::new(x * (crate::CONTAINER_40 * 0.5 - 0.2), 0.18, 0.0), Vec3::new(0.3, 0.22, crate::CONTAINER_W), 0.0, c4(paint));
    }
    m.boxed(Vec3::new(0.0, 0.42, 0.0), Vec3::new(1.4, 0.3, 1.0), 0.0, c4(mul(paint, 0.7)));
    m
}

/// [r8] Where a box rides on a container chassis: the deck's centre along
/// the rig (x, from the rig's middle) and the height of a box's floor on
/// the bolsters. None for a semi with its own trailer.
pub fn chassis_deck(boxed: u8) -> Option<(f32, f32)> {
    let forty = nd_sim::vehicle::chassis_of(boxed)?;
    let len = nd_sim::vehicle::semi_length(boxed);
    let lc = if forty { CHASSIS_40_LEN } else { CHASSIS_20_LEN };
    Some((-len * 0.5 + lc * 0.5, CHASSIS_DECK))
}

/// [r8] A container chassis: its length (a forty-foot box overhangs it by
/// a hair, a twenty-foot one sits on it with the rails showing at the
/// ends), and the deck height: the top of the bolsters the box's corner
/// castings lock onto.
pub const CHASSIS_20_LEN: f32 = 6.5;
pub const CHASSIS_40_LEN: f32 = 12.4;
pub const CHASSIS_DECK: f32 = 1.34;
/// Length of the tractor unit, bumper to the back of its frame.
const TRACTOR_LEN: f32 = 6.0;

/// [r8] A semi: a cab-over tractor, and behind it either a bare skeletal
/// container chassis (twenty or forty foot; the real box it carries is
/// drawn on it as its own object, so an empty lorry looks empty), or for
/// goods not in containers its own curtain-sided trailer.
fn semi(b: &mut B, col: [f32; 3]) {
    let m = *b.m;
    let len = nd_sim::vehicle::semi_length(m.boxed);
    let (fx, rx) = (len * 0.5, -len * 0.5);
    let hw = 1.22;
    // Cab-over tractor, flat face, its frame and fifth wheel behind.
    let cr = fx - 2.2;
    let tr = fx - TRACTOR_LEN;
    let cab_col = if m.livery == Livery::None { col } else { livery_colors(m.livery, m.paint, b.pal).map_or(col, |l| l.0) };
    let r = 0.5;
    let shape = CabShape {
        nose: vec![(0.70, 0.02), (1.05, -0.04), (1.85, -0.03), (2.02, 0.01), (3.1, 0.16)],
        screen: (2.06, 2.98),
        door: (fx - 1.42, fx - 0.13, 2.04),
        floor: 1.46,
        bumper: 1.06,
        ..CabShape::heavy(fx, cr, hw - 0.05, 0.70, 3.2, (fx - 0.75, r))
    };
    truck_cab(b, &shape, cab_col);
    // Tractor frame rails, fuel tank, the fifth wheel plate and the
    // exhaust stack behind the cab.
    b.bx(((cr + tr) * 0.5, 0.85, 0.0), (cr - tr, 0.22, 0.95), TRIM);
    b.bx((cr - 0.15, 2.6, -hw + 0.3), (0.16, 1.9, 0.16), mul(TRIM, 1.6));
    b.axle(fx - 0.75, hw, r, 0.3);
    b.axle(tr + 1.1, hw, r, 0.3);
    // The wind deflector on its roof, up to the trailer's height.
    let (y0, y1) = (3.16, 3.80);
    if b.near.is_none() {
        b.lamps(fx - 0.10, 3.2, hw - 0.3, 0.1, 0.06, 1.0, AMBER);
        b.ext(&[(cr + 0.08, y0), (fx - 0.50, y0), (cr + 0.60, y1), (cr + 0.08, y1)], hw - 0.10, cab_col);
    } else {
        heavy::chassis(b, heavy::Ahead::Axle(fx - 0.75), &[tr + 1.1], r, hw, None);
        works::fairing(b, (cr + 0.08, fx - 0.42), (y0, y1), hw - 0.10, cab_col);
    }
    // [r31-vehicles] (PT31-4) The trailer turns on its kingpin over the
    // fifth wheel, just ahead of the tractor's drive axle, and at least
    // 0.4 m behind the trailer's front.
    let front = match nd_sim::vehicle::chassis_of(m.boxed) {
        Some(forty) => rx + if forty { CHASSIS_40_LEN } else { CHASSIS_20_LEN },
        None => cr - 0.7,
    };
    b.trailer_begin((tr + 1.4).min(front - 0.4));
    match nd_sim::vehicle::chassis_of(m.boxed) {
        Some(forty) => skeletal_chassis(b, rx, if forty { CHASSIS_40_LEN } else { CHASSIS_20_LEN }, forty),
        // [sc-vehicles] A standard 13.6 m trailer, its front 0.7 m behind
        // the cab (the kingpin over the fifth wheel).
        None => curtain_trailer(b, rx, cr - 0.7, tr + 1.1, col),
    }
    b.trailer_end();
    b.wear_marks(cr + 0.2, fx - 0.3, 1.2, 1.8, hw - 0.05, cab_col);
}

/// [r8] A skeletal container chassis from `rx` forward `lc` metres: two
/// main rails, a gooseneck at the front over the tractor, cross bolsters
/// with twistlocks at the corner castings' spots (both box lengths on a
/// forty), landing legs, a tandem (or tri-axle) bogie at the back, the
/// rear bumper with its lamps and the number-plate light.
fn skeletal_chassis(b: &mut B, rx: f32, lc: f32, forty: bool) {
    let fx = rx + lc;
    let steel = [0.07, 0.072, 0.075];
    let rail_y = CHASSIS_DECK - 0.22;
    // Main rails, a hand's width in from the box's edges, and the
    // gooseneck: the rails rise over the tractor's fifth wheel.
    for z in [-0.48f32, 0.48] {
        b.bx(((rx + fx - 1.6) * 0.5, rail_y - 0.1, z), (lc - 1.6, 0.34, 0.14), steel);
        b.bx((fx - 0.8, rail_y + 0.02, z), (1.6, 0.2, 0.14), steel);
    }
    b.bx((fx - 1.0, rail_y - 0.14, 0.0), (0.5, 0.08, 0.9), mul(steel, 1.4));
    // Bolsters across the full width at the box's corner castings, with
    // a twistlock at each end: front and back, and on a forty the middle
    // pair a twenty would sit on.
    let mut at: Vec<f32> = vec![rx + 0.12, fx - 0.12];
    if forty {
        let mid = (rx + fx) * 0.5;
        at.extend([mid - 0.08, mid + 0.08]);
    }
    for &x in &at {
        b.bx((x, CHASSIS_DECK - 0.1, 0.0), (0.2, 0.2, crate::CONTAINER_W), mul(steel, 1.2));
        for z in [-1.0f32, 1.0] {
            b.bx((x, CHASSIS_DECK + 0.02, z * (crate::CONTAINER_W * 0.5 - 0.1)), (0.14, 0.06, 0.14), [0.55, 0.38, 0.06]);
        }
    }
    // Cross members between the rails.
    let n = (lc / 1.6) as i32;
    for k in 1..n {
        let x = rx + lc * k as f32 / n as f32;
        b.bx((x, rail_y - 0.12, 0.0), (0.1, 0.16, 0.96), steel);
    }
    // Landing legs ahead of the bogie, near the front.
    let leg = fx - 2.4;
    for z in [-0.75f32, 0.75] {
        b.bx((leg, (rail_y - 0.25) * 0.5 + 0.1, z), (0.14, rail_y - 0.25, 0.14), mul(steel, 1.3));
        b.bx((leg, 0.12, z), (0.34, 0.08, 0.3), mul(steel, 1.3));
    }
    b.bx((leg, rail_y - 0.4, 0.0), (0.08, 0.08, 1.5), mul(steel, 1.3));
    // The bogie: two axles, three under a forty.
    let r = 0.5;
    let hw = 1.22;
    let axles: &[f32] = if forty { &[1.0, 2.3, 3.6] } else { &[1.0, 2.3] };
    for &a in axles {
        b.axle(rx + a, hw, r, 0.3);
    }
    let bog = rx + axles[axles.len() - 1] * 0.5 + 0.5;
    b.bx((bog, 0.95, 0.0), (axles[axles.len() - 1] + 0.6, 0.16, 1.1), steel);
    // Mud flaps, the rear bumper (underride bar) and its lamps.
    for z in [-1.0f32, 1.0] {
        b.bx((rx + 0.35, 0.6, z * (hw - 0.15)), (0.04, 0.55, 0.5), [0.04, 0.04, 0.04]);
    }
    b.bx((rx + 0.08, 0.55, 0.0), (0.12, 0.14, crate::CONTAINER_W - 0.2), [0.5, 0.48, 0.44]);
    b.lamps(rx + 0.02, 0.85, hw - 0.25, 0.26, 0.12, -1.0, TAIL);
    b.lamps(rx + 0.02, 0.85, hw - 0.55, 0.12, 0.12, -1.0, AMBER);
    // Side marker lamps along the rails.
    for k in 0..3 {
        let x = rx + 1.0 + (lc - 2.0) * k as f32 / 2.0;
        b.lit_sides(x, rail_y - 0.12, 0.56, 0.08, 0.06, AMBER);
    }
}

/// [r8] A curtain-sided trailer for goods not in containers: a box body
/// with tarpaulin sides strapped down, in the lorry's paint.
/// (`drive`: the last axle of the tractor before it.)
fn curtain_trailer(b: &mut B, rx: f32, front: f32, drive: f32, col: [f32; 3]) {
    let hw = 1.22;
    let curtain = mix(col, [0.5, 0.5, 0.48], 0.45);
    // [sc-vehicles] Deck 1.15 m up, roof at the usual 4.0 m (EU 96/53/EC
    // allows 4.0 m; a standard curtain-sider has 2.7-2.85 m inside). It
    // was a container's height, 3.74 m.
    let (cb, ct) = (1.15, 4.0);
    heavy::box_body(b, (rx, front), (cb, ct), crate::CONTAINER_W * 0.5, curtain, heavy::Walls::Curtain, heavy::Doors::Swing);
    if b.detail && b.near.is_none() {
        for i in 1..6 {
            let x = rx + (front - rx) * i as f32 / 6.0;
            b.sides(x, (cb + ct) * 0.5, crate::CONTAINER_W * 0.5, 0.05, ct - cb - 0.35, mul(curtain, 0.72));
        }
    }
    b.bx(((rx + front) * 0.5, 0.98, 0.0), (front - rx - 0.1, 0.24, 0.96), TRIM);
    // [sc-vehicles] A tri-axle bogie on 1.31 m spacing, its last axle 3 m
    // ahead of the tail (a 13.6 m Schmitz or Krone curtain-sider's).
    let r = 0.5;
    let axles = [rx + 3.0, rx + 4.31, rx + 5.62];
    for a in axles {
        b.axle(a, hw, r, 0.3);
    }
    b.lamps(rx, 0.80, hw - 0.30, 0.42, 0.13, -1.0, TAIL);
    if b.near.is_some() {
        heavy::chassis(b, heavy::Ahead::Tractor(drive), &axles, r, hw, Some((rx, 0.75)));
    }
    if b.near.is_none() {
        b.wear_marks(rx + 0.4, front - 0.4, 1.4, 3.4, hw, curtain);
    }
}

/// [tow] A wrecker: a conventional cab, a low flat deck with tool lockers,
/// a boom raked up over the back with its cable and hook, and the wheel
/// lift (an L-arm a car's front wheels sit in) low behind; an amber light
/// bar on the cab roof. The heavy one is longer, on three axles, with a
/// longer rotator boom and outriggers folded at the back.
fn tow_truck(b: &mut B, col: [f32; 3], heavy: bool) {
    let m = *b.m;
    let len = body_length(m.body);
    let (fx, rx) = (len * 0.5, -len * 0.5);
    let hw = if heavy { 1.25 } else { 1.05 };
    let cab_len = if heavy { 2.3 } else { 1.9 };
    let cr = fx - cab_len;
    let (sill, roof) = if heavy { (0.75, 3.0) } else { (0.6, 2.35) };
    let r = if heavy { 0.52 } else { 0.42 };
    // The cab over its front wheel, a window in the back to watch the hook.
    let mut shape = if heavy { CabShape::heavy(fx, cr, hw - 0.05, sill, roof, (fx - 0.85, r)) } else { CabShape::light(fx, cr, hw - 0.05, sill, roof, (fx - 0.85, r)) };
    shape.rear = Some(if heavy { (0.62, 1.95, 2.55) } else { (0.55, 1.50, 2.02) });
    truck_cab(b, &shape, col);
    // Amber light bar across the roof, on while it is off to a wreck.
    marks::light_bar(b, cr + 0.6, roof - 0.01, hw * 1.55, AMBER, AMBER, false);
    b.axle(fx - 0.85, hw, r, 0.3);
    b.axle(rx + 1.2, hw, r, 0.34);
    if heavy {
        b.axle(rx + 2.4, hw, r, 0.34);
    }
    // Chassis and the deck behind the cab.
    let deck = sill + 0.35;
    let lockers = if heavy { 2.6 } else { 1.4 };
    let (bx1, by1) = (rx + if heavy { 0.6 } else { 0.35 }, if heavy { 3.3 } else { 2.55 });
    b.wear_marks(cr - lockers, cr - 0.3, deck + 0.15, deck + 0.55, hw - 0.01, col);
    if b.near.is_some() {
        let rears: &[f32] = if heavy { &[rx + 1.2, rx + 2.4] } else { &[rx + 1.2] };
        heavy::chassis(b, heavy::Ahead::Axle(fx - 0.85), rears, r, hw, None);
        works::tow_deck(b, rx, cr, hw, deck, col, lockers, (bx1, by1), heavy);
        b.lamps(rx, deck - 0.26, hw - 0.20, 0.30, 0.13, -1.0, TAIL);
        return;
    }
    b.bx(((rx + cr) * 0.5, sill + 0.1, 0.0), (cr - rx, 0.3, hw * 1.2), TRIM);
    b.made_of(kind::ALLOY, |b| b.bx(((rx + cr) * 0.5, deck, 0.0), (cr - rx - 0.1, 0.10, hw * 2.0 - 0.1), works::TOW_DECK));
    // Tool lockers down both sides.
    for s in [-1.0f32, 1.0] {
        b.bx((cr - 0.15 - lockers * 0.5, deck + 0.35, s * (hw - 0.22)), (lockers, 0.6, 0.42), col);
    }
    // The boom: raked up from behind the cab to over the back, cable and
    // hook hanging off its end.
    let boom = if heavy { 0.14 } else { 0.10 };
    let (bx0, by0) = (cr - 0.3, deck + 0.1);
    // (Its foot is dark, what slides out of it yellow.)
    let at = |k: f32| (lerp_f(bx0, bx1 + 0.1, k), lerp_f(by0, by1 - 0.1, k), lerp_f(0.17, 0.10, k));
    for (k0, k1, wide, c) in [(0.0, 0.45, boom, [0.055, 0.056, 0.060]), (0.45, 1.0, boom * 0.75, works::YELLOW)] {
        let (p, q) = (at(k0), at(k1));
        b.ext(&[(p.0, p.1 + p.2), (q.0, q.1 + q.2), (q.0, q.1 - q.2), (p.0, p.1 - p.2)], wide, c);
    }
    b.bx((bx1 - 0.05, (by1 + deck) * 0.5, 0.0), (0.04, by1 - deck - 0.2, 0.04), CHROME);
    b.bx((bx1 - 0.05, deck + 0.12, 0.0), (0.16, 0.2, 0.1), [0.85, 0.5, 0.05]);
    // The wheel lift: an arm low out the back with its cross bar.
    b.bx((rx + 0.25, 0.4, 0.0), (0.7, 0.12, 0.2), TRIM);
    b.bx((rx - 0.05, 0.4, 0.0), (0.16, 0.14, hw * 1.5), [0.85, 0.5, 0.05]);
    if heavy {
        // Outriggers folded at the rear corners.
        for s in [-1.0f32, 1.0] {
            b.bx((rx + 0.5, sill + 0.15, s * (hw - 0.1)), (0.5, 0.5, 0.2), [0.85, 0.5, 0.05]);
        }
    }
    works::tow_warning(b, rx, deck, hw);
    b.lamps(rx, deck - 0.26, hw - 0.20, 0.30, 0.13, -1.0, TAIL);
}

fn garbage_truck(b: &mut B, col: [f32; 3]) {
    let len = body_length(BodyType::GarbageTruck);
    let (fx, rx) = (len * 0.5, -len * 0.5);
    let hw = 1.2;
    let cr = fx - 1.9;
    // A low cab the crew steps in and out of all day.
    let r = 0.5;
    let shape = CabShape {
        nose: vec![(0.55, 0.02), (0.95, -0.03), (1.45, -0.02), (1.58, 0.01), (2.7, 0.16)],
        screen: (1.62, 2.56),
        door: (fx - 1.42, fx - 0.13, 1.66),
        floor: 1.10,
        bumper: 0.92,
        ..CabShape::heavy(fx, cr, hw - 0.05, 0.55, 2.8, (fx - 0.8, r))
    };
    truck_cab(b, &shape, [0.62, 0.62, 0.61]);
    // Compactor body with a rounded top and a hopper.
    let body_col = mix(col, [0.15, 0.32, 0.12], if b.m.livery.base() == Livery::Utility || matches!(b.m.livery, Livery::Fleet(..)) { 0.0 } else { 0.6 });
    let floor = 1.05;
    b.axle(fx - 0.8, hw, r, 0.3);
    b.axle(rx + 1.75, hw, r, 0.3);
    b.axle(rx + 2.85, hw, r, 0.3);
    marks::light_bar(b, cr + 0.75, 2.79, 1.5, AMBER, AMBER, true);
    b.wear_marks(rx + 1.1, cr - 0.3, floor + 0.35, 2.8, hw, body_col);
    if b.near.is_some() {
        heavy::chassis(b, heavy::Ahead::Axle(fx - 0.8), &[rx + 1.75, rx + 2.85], r, hw, None);
        works::packer(b, rx, (cr - 0.1, floor), hw, body_col);
        b.lamps(rx, 2.62, hw - 0.32, 0.30, 0.12, -1.0, TAIL);
        b.lamps(rx, 0.56, hw - 0.30, 0.34, 0.12, -1.0, TAIL);
        return;
    }
    b.ext(&[(rx + 0.9, floor), (cr - 0.1, floor), (cr - 0.1, 3.0), (cr - 0.5, 3.35), (rx + 1.3, 3.35), (rx + 0.9, 3.0)], hw, body_col);
    b.ext(&[(rx, 0.7), (rx + 0.9, 0.7), (rx + 0.9, 3.2), (rx + 0.3, 2.9), (rx, 2.0)], hw - 0.05, mul(body_col, 0.78));
    b.bx(((rx + fx) * 0.5, 0.72, 0.0), (len - 0.4, 0.45, hw * 1.2), TRIM);
    // The mouth of the hopper, the lift under it.
    b.back(rx, works::MOUTH, 0.0, (hw - 0.24) * 2.0, works::trough());
    b.bx((rx - 0.08, 1.04, 0.0), (0.08, 0.12, (hw - 0.26) * 2.0), works::YELLOW);
    works::packer_warning(b, rx, hw);
    b.lamps(rx + 0.18, 2.62, hw - 0.32, 0.30, 0.12, -1.0, TAIL);
    b.lamps(rx, 0.80, hw - 0.18, 0.18, 0.12, -1.0, TAIL);
}

// ── buses ───────────────────────────────────────────────────────────────────

/// [sc-vehicles] An 18 m articulated bus on three axles, laid out as the
/// Mercedes Citaro G (18.13 m): the front axle 2.8 m behind the nose, the
/// middle one 5.93 m behind it, the joint and bellows just behind that,
/// and the trailer's axle 5.99 m further back, 3.4 m from the tail. It
/// was 13.6 m on four axles.
fn articulated_bus(b: &mut B, col: [f32; 3]) {
    let len = body_length(BodyType::ArticulatedBus);
    let fx = len * 0.5;
    let ax_f = fx - 2.8;
    let ax_m = ax_f - 5.93;
    let ax_r = ax_m - 5.99;
    // The bellows over the joint, 0.8 m long, 1.3 m behind the middle axle.
    let (j0, j1) = (ax_m - 1.7, ax_m - 0.9);
    bus::section(b, &bus::Section { x0: j1, x1: fx, front: true, back: false, axles: &[ax_f, ax_m], doors: &[fx - 1.35, (ax_f + ax_m) * 0.5] }, col);
    // [r31-fix] The bellows in two halves split at the turntable, each
    // on its own section and reaching 0.15 m past the split (the front
    // half a hair narrower), so a bend folds them without a gap.
    let pm = (j0 + j1) * 0.5;
    bus::bellows(b, (pm - 0.15, j1), 1.16);
    // [r31-vehicles] (PT31-4) The back section turns on the turntable in
    // the middle of the bellows.
    b.trailer_begin(pm);
    bus::section(b, &bus::Section { x0: -fx, x1: j0, front: false, back: true, axles: &[ax_r], doors: &[j0 - 1.55, -fx + 1.75] }, col);
    bus::bellows(b, (j0, pm + 0.15), 1.18);
    b.trailer_end();
}

// ── two wheels and robots ───────────────────────────────────────────────────

// ── aircraft ────────────────────────────────────────────────────────────────

const NAV_RED: [f32; 3] = [2.8, 0.1, 0.08];
const NAV_GREEN: [f32; 3] = [0.1, 2.6, 0.5];
const STROBE: [f32; 3] = [3.0, 3.0, 3.0];

/// Four-fan eVTOL taxi: a teardrop cabin with a wraparound canopy, two
/// skids, arms out to four ducted fans with lit rims, nav lights (red one
/// side, green the other, a white strobe aft) and a glow underneath at
/// night. Drawn on its skids; the renderer lifts it.
fn air_taxi(b: &mut B, col: [f32; 3]) {
    let hw = 0.8;
    let accent = at(&b.pal.vehicle_neon, b.m.paint as usize);
    b.ext(&[(-1.7, 0.55), (1.3, 0.55), (1.9, 0.95), (1.75, 1.35), (0.6, 1.85), (-1.1, 1.8), (-1.75, 1.2)], hw, col);
    // Canopy: glass across the front and down both sides.
    slope_quad(&mut b.body, (1.75, 1.35), (0.6, 1.85), hw * 0.85, GLASS);
    b.sides(0.2, 1.4, hw, 1.9, 0.5, GLASS);
    b.lit_sides(-0.2, 0.85, hw, 2.6, 0.06, accent);
    // Skids on struts.
    for z in [-0.7f32, 0.7] {
        b.bx((0.0, 0.04, z), (2.8, 0.08, 0.1), TRIM);
        for x in [-0.8f32, 0.8] {
            b.bx((x, 0.3, z * 0.9), (0.08, 0.5, 0.08), TRIM);
        }
    }
    // Arms to the fans, fans in ducts.
    for (x, z) in [(2.25f32, 2.1f32), (2.25, -2.1), (-2.25, 2.1), (-2.25, -2.1)] {
        let mid = (x * 0.5, 1.55, z * 0.5);
        let len = (x * x + z * z).sqrt();
        b.body.boxed(Vec3::new(mid.0, mid.1, mid.2), Vec3::new(len, 0.12, 0.18), z.atan2(x), c4(mul(col, 0.7)));
        b.body.cylinder(Vec2::new(x, z), 0.95, 0.95, 1.45, 1.75, 10, c4(mul(col, 0.8)));
        b.body.cylinder(Vec2::new(x, z), 0.85, 0.85, 1.56, 1.6, 10, c4([0.05, 0.05, 0.06]));
        b.lights.boxed(Vec3::new(x + 0.95 * x.signum() * 0.7, 1.75, z + 0.95 * z.signum() * 0.7), Vec3::splat(0.1), 0.0, c4(accent));
    }
    // Nav lights and a landing lamp.
    b.lights.boxed(Vec3::new(0.0, 1.2, -hw - 0.03), Vec3::new(0.25, 0.1, 0.06), 0.0, c4(NAV_RED));
    b.lights.boxed(Vec3::new(0.0, 1.2, hw + 0.03), Vec3::new(0.25, 0.1, 0.06), 0.0, c4(NAV_GREEN));
    b.lights.boxed(Vec3::new(-1.78, 1.3, 0.0), Vec3::new(0.06, 0.12, 0.12), 0.0, c4(STROBE));
    b.lamp(1.92, 0.95, 0.0, 0.5, 0.12, 1.0, HEAD);
    b.fx.quad_facing([Vec3::new(-1.6, 0.5, -1.0), Vec3::new(1.4, 0.5, -1.0), Vec3::new(1.4, 0.5, 1.0), Vec3::new(-1.6, 0.5, 1.0)], -Vec3::Y, c4(mul(accent, 0.6)));
}

/// A light helicopter: cabin, tail boom, fin and tail rotor, skids, nav
/// lights. The main rotor is [`rotor_mesh`], spun by the renderer.
fn helicopter(b: &mut B, col: [f32; 3]) {
    let hw = 0.95;
    b.ext(&[(-1.2, 0.55), (1.9, 0.55), (2.7, 1.1), (2.5, 1.9), (1.2, 2.5), (-1.4, 2.35), (-2.0, 1.5)], hw, col);
    slope_quad(&mut b.body, (2.5, 1.9), (1.2, 2.5), hw * 0.85, GLASS);
    b.sides(1.2, 1.6, hw, 1.6, 0.7, GLASS);
    b.sides(-0.6, 1.6, hw, 0.9, 0.7, GLASS);
    // A stripe: red for an air ambulance (white paint), white for the police.
    let stripe = if b.m.paint == 3 { [0.8, 0.05, 0.04] } else { [0.85, 0.85, 0.85] };
    b.sides(0.2, 1.05, hw, 3.4, 0.22, stripe);
    // Tail boom, fin, tail rotor. [sc-vehicles] An Airbus H135 (the usual
    // air ambulance and police helicopter) is 10.2 m from nose to tail
    // with its 10.2 m rotor; the boom stopped 1.8 m short (8.45 m).
    b.bx((-4.45, 1.95, 0.0), (5.1, 0.38, 0.32), col);
    b.bx((-TAIL_X, 2.55, 0.0), (0.7, 1.3, 0.1), col);
    b.body.pipe(Vec2::new(-TAIL_X, 0.2), Vec2::Y, 0.06, 0.6, 2.6, 8, c4([0.08, 0.08, 0.09]));
    // Mast and hub (the blades turn apart).
    b.body.cylinder(Vec2::ZERO, 0.22, 0.18, 2.4, 3.0, 8, c4(TRIM));
    // Skids.
    for z in [-0.85f32, 0.85] {
        b.bx((0.3, 0.04, z), (3.4, 0.08, 0.1), TRIM);
        for x in [-0.6f32, 1.2] {
            b.bx((x, 0.32, z * 0.85), (0.08, 0.55, 0.08), TRIM);
        }
    }
    // Searchlight under the nose (police), nav lights, strobe on the fin.
    b.bx((2.1, 0.45, 0.0), (0.4, 0.3, 0.4), [0.1, 0.1, 0.11]);
    b.lamp(2.32, 0.45, 0.0, 0.3, 0.3, 1.0, HEAD);
    b.lights.boxed(Vec3::new(0.2, 1.3, -hw - 0.03), Vec3::new(0.25, 0.1, 0.06), 0.0, c4(NAV_RED));
    b.lights.boxed(Vec3::new(0.2, 1.3, hw + 0.03), Vec3::new(0.25, 0.1, 0.06), 0.0, c4(NAV_GREEN));
    b.lights.boxed(Vec3::new(-TAIL_X, 3.25, 0.0), Vec3::splat(0.14), 0.0, c4(STROBE));
    b.lights.boxed(Vec3::new(-0.4, 2.45, 0.0), Vec3::new(0.3, 0.1, 0.2), 0.0, c4(NAV_RED));
}

/// [sc-vehicles] How far behind the mast a helicopter's tail rotor and fin
/// stand (the renderer hangs its strobe there).
pub const TAIL_X: f32 = 6.95;

/// A helicopter's main rotor in its own frame (hub at the origin, blades
/// in the horizontal plane), for the renderer to spin about Y: four
/// blades and a hub.
pub fn rotor_mesh() -> MeshData {
    air::rotor()
}

// ── food trucks ─────────────────────────────────────────────────────────────

/// [r14-foodtrucks] A food truck type's colours: body, accent, lit sign
/// (`nd_sim::food_trucks::TruckKind as u8`).
pub fn food_truck_colors(k: u8) -> ([f32; 3], [f32; 3], [f32; 3]) {
    match k {
        // Ice cream: pastel pink and cream, baby blue, a pink neon cone.
        0 => ([0.86, 0.72, 0.76], [0.25, 0.55, 0.85], [2.6, 0.9, 1.7]),
        // Tacos: red and yellow.
        1 => ([0.62, 0.06, 0.04], [0.92, 0.66, 0.05], [2.6, 1.6, 0.2]),
        // Noodles: black with a red band, cyan neon.
        2 => ([0.04, 0.04, 0.05], [0.72, 0.05, 0.05], [0.3, 2.2, 2.6]),
        // Kebab: orange with a dark green band.
        3 => ([0.78, 0.40, 0.05], [0.05, 0.26, 0.10], [2.6, 1.0, 0.2]),
        // Coffee: brown and cream, a warm lamp.
        4 => ([0.24, 0.13, 0.06], [0.86, 0.78, 0.62], [2.4, 1.6, 0.8]),
        // Hot dogs: mustard yellow and ketchup red.
        5 => ([0.86, 0.70, 0.06], [0.72, 0.05, 0.04], [2.6, 0.5, 0.2]),
        // Fruit: leaf green and orange.
        _ => ([0.15, 0.50, 0.12], [0.92, 0.46, 0.05], [0.6, 2.6, 0.4]),
    }
}

/// The type of a food truck's livery (taco for any other livery).
fn food_kind(l: Livery) -> u8 {
    match l {
        Livery::FoodTruck(k) => k % 7,
        _ => 1,
    }
}

/// A three-wheeler cart: coffee, hot dogs, fruit.
pub fn food_cart(k: u8) -> bool {
    matches!(k % 7, 4..=6)
}

/// [r14-foodtrucks] A food truck: a step van with a tall box, the serving
/// hatch on the curb side (+Z) under a lit sign board, the type's roof sign
/// (a giant cone on the ice-cream van); or a three-wheeler cart with a glass
/// case and a canopy. [r45-cars] With its hatch up while it trades
/// (`VehicleModel::boxed` 1).
fn food_truck(b: &mut B, col: [f32; 3]) {
    let k = food_kind(b.m.livery);
    let (_, accent, sign) = food_truck_colors(k);
    let open = b.m.boxed > 0;
    let len = body_length(BodyType::FoodTruck);
    if food_cart(k) {
        // A little cab over one front wheel, the counter behind it.
        let (fx, hw, r) = (1.72, 0.70, 0.26);
        let shape = CabShape {
            kind: cab::Cab::Light,
            fx,
            cr: 0.58,
            hw,
            sill: 0.36,
            roof: 1.92,
            nose: vec![(0.36, 0.04), (0.60, 0.0), (0.98, 0.02), (1.10, 0.08), (1.92, 0.36)],
            screen: (1.12, 1.80),
            wheels: Vec::new(),
            door: (0.70, 1.50, 1.12),
            floor: 0.48,
            bumper: 0.56,
            rear: None,
            bay: false,
            crew: None,
            hatch: None,
        };
        truck_cab(b, &shape, col);
        kitchen::cart(b, k, (-1.62, 0.52), 0.78, col, accent, sign, open);
        b.axle(-1.05, 0.80, r, 0.18);
        match b.near {
            Some(d) => rims::single(b, d, fx - 0.42, r, 0.15),
            None => {
                b.note_axle(Vec3::new(fx - 0.42, r, 0.0));
                b.body.pipe(Vec2::new(fx - 0.42, 0.0), Vec2::Y, 0.15, r, r, 8, c4(TIRE));
            }
        }
        b.lamps(-1.62, 0.66, 0.62, 0.15, 0.09, -1.0, TAIL);
        b.wear_marks(-1.5, 0.6, 0.55, 0.9, 0.78, col);
        return;
    }
    let (fx, rx) = (len * 0.5, -len * 0.5);
    let (hw, top, r) = (1.08, 2.75, 0.4);
    let axles = [fx - 0.95, rx + 1.1];
    let shape = CabShape {
        kind: cab::Cab::Van,
        fx,
        cr: rx,
        hw,
        sill: 0.42,
        roof: top,
        nose: vec![(0.42, 0.05), (0.62, 0.0), (0.98, 0.01), (1.13, 0.10), (1.27, 0.38), (1.35, 0.47), (2.34, 1.04), (2.72, 1.20)],
        screen: (1.37, 2.34),
        wheels: axles.iter().map(|&x| (x, r)).collect(),
        door: (fx - 2.12, fx - 0.98, 1.44),
        floor: 0.66,
        bumper: 0.72,
        rear: None,
        bay: false,
        crew: None,
        hatch: open.then_some(kitchen::HATCH),
    };
    truck_cab(b, &shape, col);
    for x in axles {
        b.axle(x, hw - 0.01, r, 0.26);
    }
    if b.near.is_none() {
        b.lamps(rx, 1.1, hw - 0.12, 0.10, 0.44, -1.0, TAIL);
    }
    // A band of the accent over the wheels.
    b.sides(-1.0, 1.0, hw, len - 2.3, 0.13, accent);
    kitchen::truck(b, k, hw, top, col, accent, sign, open);
    b.wear_marks(rx + 0.3, fx - 0.6, 0.6, 2.4, hw, col);
}

/// [r14-foodtrucks] What a food truck puts out on the sidewalk when it
/// trades, in its own frame (+X forward, +Z the curb): an A-board menu, and
/// stools (and a high table); a cart's umbrella and its side flap. `body` is
/// lit like the vehicle; `lights` (the lit menu, a cart's bulbs) take the
/// glow material, so they show after dark. (Its hatch, awning and shelf are
/// the truck's own: `VehicleModel::boxed` 1.)
pub fn food_stall(k: u8) -> (MeshData, MeshData) {
    let k = k % 7;
    let (col, accent, sign) = food_truck_colors(k);
    let mut body = MeshData::default();
    let mut lights = MeshData::default();
    let steel = [0.62, 0.63, 0.66];
    let seat = [0.75, 0.12, 0.1];
    // A stool: a foot, a post, a round seat.
    let stool = |m: &mut MeshData, x: f32, z: f32, h: f32| {
        m.cylinder(Vec2::new(x, z), 0.17, 0.15, 0.0, 0.025, 14, c4(TRIM));
        m.cylinder(Vec2::new(x, z), 0.025, 0.025, 0.025, h - 0.05, 8, c4(steel));
        m.cylinder(Vec2::new(x, z), 0.165, 0.175, h - 0.06, h, 16, c4(seat));
    };
    if food_cart(k) {
        let hw = 0.78;
        // An umbrella beside the cart, and a stool or two.
        let (ux, uz) = (0.2, hw + 1.25);
        body.cylinder(Vec2::new(ux, uz), 0.022, 0.022, 0.0, 2.42, 8, c4(TRIM));
        body.cylinder(Vec2::new(ux, uz), 0.26, 0.24, 0.0, 0.07, 14, c4(TRIM));
        body.cylinder(Vec2::new(ux, uz), 1.15, 0.05, 2.0, 2.45, 16, c4(accent));
        body.cylinder(Vec2::new(ux, uz), 1.17, 1.15, 1.90, 2.0, 16, c4(col));
        for (x, z) in [(-0.4, hw + 1.6), (0.9, hw + 1.8)] {
            stool(&mut body, x, z, 0.6);
        }
        // The vendor's side flap down as a shelf, a lit string of bulbs.
        body.boxed(Vec3::new(-0.45, 1.03, hw + 0.2), Vec3::new(1.9, 0.03, 0.38), 0.0, c4(steel));
        for i in 0..5 {
            lights.boxed(Vec3::new(-1.5 + i as f32 * 0.5, 1.92, hw + 0.06), Vec3::new(0.05, 0.06, 0.05), 0.0, c4([2.8, 2.0, 0.9]));
        }
    } else {
        let hw = 1.08;
        // A high table and two stools down the sidewalk behind it.
        body.cylinder(Vec2::new(-3.1, hw + 1.3), 0.22, 0.20, 0.0, 0.03, 16, c4(TRIM));
        body.cylinder(Vec2::new(-3.1, hw + 1.3), 0.03, 0.03, 0.03, 1.05, 8, c4(TRIM));
        body.cylinder(Vec2::new(-3.1, hw + 1.3), 0.32, 0.32, 1.05, 1.08, 20, c4(steel));
        for (x, z) in [(-3.6, hw + 1.75), (-2.6, hw + 1.85)] {
            stool(&mut body, x, z, 0.7);
        }
    }
    // An A-board menu on the sidewalk ahead, its face lit.
    let (mx, mz) = if food_cart(k) { (1.8, 1.4) } else { (3.6, 1.9) };
    body.boxed(Vec3::new(mx, 0.5, mz), Vec3::new(0.08, 1.0, 0.6), 0.0, c4([0.08, 0.07, 0.07]));
    for s in [-1.0f32, 1.0] {
        lights.decal(Vec3::new(mx + s * 0.05, 0.6, mz), Vec3::Z, Vec3::Y, 0.5, 0.6, Vec3::X * s, c4(mul(sign, 0.7)));
    }
    (body, lights)
}

// ── fleet liveries ──────────────────────────────────────────────────────────

/// A business fleet's marks, placed for the body: a stripe and a lit panel
/// with the trade's word on a van or a box, a decal and a roof sign on a
/// car, beacons on site and city vehicles.
fn livery_marks(b: &mut B, accent: [f32; 3], sign: [f32; 3]) {
    let m = *b.m;
    // [r34-offroad] No marks on a military vehicle: no insignia. (The
    // emergency services' own are `service`'s.)
    if matches!(m.livery, Livery::Transit | Livery::Military) || Service::of(m.livery).is_some() || m.body.is_bus() || m.body == BodyType::DeliveryBot {
        return;
    }
    let len = drawn_length(&m);
    let word = marks::trade(m.livery);
    match m.body {
        BodyType::DeliveryVan | BodyType::BoxVan | BodyType::PanelTruck | BodyType::GarbageTruck | BodyType::Curtainsider => {
            let (hw, x, y, w, h) = match m.body {
                BodyType::DeliveryVan => (1.0, -0.6, 1.6, 2.6, 0.9),
                BodyType::BoxVan => (1.05, -1.2, 1.9, 3.4, 1.4),
                BodyType::PanelTruck => (1.2, -1.0, 2.2, 4.4, 1.6),
                BodyType::Curtainsider => (1.22, -1.0, 2.2, 4.4, 1.6),
                _ => (1.22, -0.55, 2.1, 3.0, 1.3),
            };
            // A stripe along the bottom and a lit logo panel.
            b.sides(x, y - h * 0.5 - 0.2, hw, w + 0.6, 0.18, accent);
            if m.livery.base() == Livery::Construction && m.body != BodyType::GarbageTruck {
                marks::chevrons(b, -len * 0.5 - 0.075, 0.44, 1.5, 0.12, [0.62, 0.38, 0.02], [0.02, 0.02, 0.022]);
            }
            if let Livery::Corp(colour, mark) = m.livery {
                // [megacorp] The corp's logo, big on the box.
                corp_logo(b, x, y, hw, (h * 0.85).min(w * 0.6), colour, mark);
            } else {
                marks::side_sign(b, x, y, hw, w * 0.5, h * 0.6, accent, sign, word);
            }
        }
        BodyType::Hatchback | BodyType::Sedan | BodyType::Suv | BodyType::Coupe if m.livery.base() == Livery::Taxi => taxi_marks(b, accent, sign),
        // [r17-goods] A nuclear convoy's escort.
        BodyType::Suv | BodyType::Pickup if m.livery == Livery::Escort => goods::escort_marks(b, 0.97),
        BodyType::Hatchback | BodyType::Sedan | BodyType::Suv | BodyType::Pickup | BodyType::Coupe | BodyType::CyberTruck => {
            // A decal on the doors and a lit sign on the roof.
            let (hw, y) = match m.body {
                BodyType::Suv | BodyType::Pickup => (0.97, 0.80),
                BodyType::CyberTruck => (1.0, 0.86),
                _ => (0.89, 0.62),
            };
            b.sides(0.0, y, hw, 1.2, 0.22, accent);
            if let Some((x, y, _)) = b.roof {
                marks::roof_sign(b, Vec3::new(x, y, 0.0), Vec3::new(0.16, 0.21, 0.66), word, sign, true);
            }
        }
        // [r31-vehicles] A delivery scooter's sign is on its top box
        // (`bikes::delivery`).
        BodyType::Scooter | BodyType::Motorcycle => return,
        BodyType::Semi => {
            marks::side_sign(b, len * 0.5 - 2.2 + 0.44, 3.46, 1.12, 0.62, 0.30, accent, sign, word);
            // [megacorp] The logo on the trailer (a bare chassis has none).
            if let Livery::Corp(colour, mark) = m.livery {
                if nd_sim::vehicle::chassis_of(m.boxed).is_none() {
                    // [r31-vehicles] On the trailer, turning with it.
                    if let Some(p) = b.pivot {
                        b.trailer_begin(p);
                    }
                    corp_logo(b, -1.4, 2.3, 1.25, 1.9, colour, mark);
                    b.trailer_end();
                }
            }
        }
        _ => {}
    }
    // Beacons on the cab's roof (some bodies have a light bar there).
    let bar = matches!(m.body, BodyType::TowTruck | BodyType::HeavyTow | BodyType::GarbageTruck | BodyType::FlaskCarrier);
    if let (Livery::Construction | Livery::Utility, Some((x, y, hw)), false) = (m.livery.base(), b.roof, bar) {
        let car = matches!(m.body, BodyType::Hatchback | BodyType::Sedan | BodyType::Suv | BodyType::Pickup | BodyType::Coupe | BodyType::CyberTruck);
        for s in [-1.0f32, 1.0] {
            // Beside the sign on a car, over the corners of a cab.
            marks::beacon(b, Vec3::new(if car { x - 0.02 } else { x }, y, s * if car { 0.47f32.min(hw) } else { hw * 0.72 }));
        }
    }
}

/// [r18-detail] Where a lorry or van carries its company's name: the
/// middle of the strip (x, y), the side's half width and the strip's
/// length and height. Above the logo panel on a box, on the cab doors of
/// the site lorries and wreckers; `None` for bodies with no place for it.
pub fn name_strip(m: &VehicleModel) -> Option<(f32, f32, f32, f32, f32)> {
    if Service::of(m.livery).is_some() {
        return None;
    }
    let fx = drawn_length(m) * 0.5;
    Some(match m.body {
        BodyType::DeliveryVan => (-0.6, 2.12, 1.0, 2.6, 0.34),
        BodyType::BoxVan => (-1.2, 2.72, 1.05, 3.4, 0.42),
        BodyType::PanelTruck => (-1.0, 3.12, 1.2, 4.4, 0.46),
        BodyType::Curtainsider => (-1.0, 3.12, 1.22, 4.4, 0.46),
        BodyType::GarbageTruck => (-0.8, 2.86, 1.2, 3.0, 0.4),
        BodyType::Semi if nd_sim::vehicle::chassis_of(m.boxed).is_none() => (-1.4, 3.45, crate::CONTAINER_W * 0.5, 5.0, 0.48),
        BodyType::Flatbed | BodyType::Mixer | BodyType::Tipper | BodyType::DrinksTruck | BodyType::CementTanker | BodyType::FlaskCarrier => (fx - 0.84, 1.46, if m.body == BodyType::FlaskCarrier { 1.2 } else { 1.17 }, 0.95, 0.26),
        BodyType::TowTruck => (fx - 0.84, 1.10, 1.0, 0.85, 0.26),
        BodyType::HeavyTow => (fx - 0.86, 1.50, 1.2, 0.95, 0.28),
        _ => return None,
    })
}

/// [r18-detail] A fleet vehicle's company name (`VehicleModel::name`) on
/// both sides in its strip ([`name_strip`]): beside its mark for a local
/// company (a corp's mark is already on the box, big), set in the
/// company's type, dark on a pale body and white on a dark one. Painted
/// (tagged for the car paint), so it reads by day; one mesh per company
/// and body, drawn with the body.
pub fn fleet_name_mesh(model: &VehicleModel, pal: &Palette) -> Option<MeshData> {
    let name = model.name.as_str();
    if name.is_empty() {
        return None;
    }
    let (x, y, hw, w, h) = name_strip(model)?;
    let mark = crate::logo::Mark::local(name);
    let body = livery_colors(model.livery, model.paint, pal).map_or([0.5; 3], |l| l.0);
    let light = body[0] * 0.2126 + body[1] * 0.7152 + body[2] * 0.0722 > 0.3;
    let paint = crate::logo::Paint::lit(&mark, 0.85);
    let ink = if light { crate::logo::Ink::Dark } else { crate::logo::Ink::Light };
    let with_mark = !matches!(model.livery, Livery::Corp(..));
    let mut m = MeshData::default();
    for s in [-1.0f32, 1.0] {
        // Read the right way round from each side.
        let centre = Vec3::new(x, y, s * (hw + 0.035));
        crate::logo::sign_line(&mut m, centre, Vec3::X * s, Vec3::Z * s, w, h, with_mark.then_some(&mark), name, &paint, ink);
    }
    if m.indices.is_empty() {
        return None;
    }
    near::tag_parts(&mut m, model, pal);
    Some(m)
}

/// [taxis] A cab: a checker band along the doors, the lit TAXI sign across
/// the roof (dark while the cab is hired: `boxed` 1 in the variant), a neon
/// strip along the sills and an underglow in the cab's accent.
fn taxi_marks(b: &mut B, dark: [f32; 3], sign: [f32; 3]) {
    let m = *b.m;
    let CarDims { len, sill, belt, hw, ax_f, ax_r, r, .. } = CarDims::of(&m);
    // Two rows of squares between the wheels.
    let sq = 0.105;
    let y = lerp_f(sill, belt, 0.62) - sq * 0.5;
    let (x0, x1) = (ax_r + r + 0.14, ax_f - r - 0.14);
    let n = ((x1 - x0) / sq) as i32;
    let x0 = (x0 + x1 - n as f32 * sq) * 0.5;
    for i in 0..n {
        let row = i % 2;
        b.sides(x0 + (i as f32 + 0.5) * sq, y + row as f32 * sq, hw + 0.004, sq, sq, dark);
    }
    if let Some((x, y, _)) = b.roof {
        marks::roof_sign(b, Vec3::new(x, y, 0.0), Vec3::new(0.23, 0.20, 0.76), "TAXI", sign, false);
    }
    let neon = at(&b.pal.vehicle_neon, m.paint as usize);
    match (&b.form, b.near) {
        (Some(f), Some(d)) => kit::sill_light(&mut b.lights, f, d.close(), neon),
        _ => b.lit_sides(0.0, sill + 0.04, hw, len * 0.5, 0.05, neon),
    }
    b.underglow(len * 0.85, hw * 1.05, neon);
}

// ── parked vehicles in building dressing ────────────────────────────────────

/// The vehicle kinds building generators park on their lots.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parked {
    Car,
    Van,
    Truck,
    Wreck,
    Bus,
    /// [economy] Always a garbage truck (trash company yards).
    GarbageTruck,
    /// [economy] Always a box-bodied lorry (reefers at fish docks).
    Lorry,
}

/// Draw a parked vehicle into building geometry: at world-plane point `at`
/// (x, z), height `y`, facing `yaw` (world). Low detail (no hubs, decals or
/// lamps) since parking decks hold dozens. The body goes on the metal
/// surface (a wreck's on rust); glass on glass.
#[allow(clippy::too_many_arguments)]
pub fn draw_parked(g: &mut Geometry, pal: &Palette, rng: &mut impl Rng, at: Vec2, y: f32, yaw: f32, kind: Parked, color: [f32; 3]) {
    let (body, class, wear, livery) = match kind {
        Parked::Car => {
            let b = [BodyType::Sedan, BodyType::Hatchback, BodyType::Suv, BodyType::Coupe, BodyType::Pickup, BodyType::CyberTruck][rng.random_range(0..6usize).min(if rng.random_bool(0.85) { 4 } else { 5 })];
            let class = [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Mid, VehicleClass::Expensive][rng.random_range(0..4usize)];
            (b, class, rng.random_range(0..2u8), Livery::None)
        }
        Parked::Van => (if rng.random_bool(0.6) { BodyType::DeliveryVan } else { BodyType::BoxVan }, VehicleClass::Mid, 1, Livery::None),
        Parked::Truck => (if rng.random_bool(0.5) { BodyType::PanelTruck } else { BodyType::GarbageTruck }, VehicleClass::Mid, 1, Livery::None),
        Parked::GarbageTruck => (BodyType::GarbageTruck, VehicleClass::Mid, 1, Livery::None),
        Parked::Lorry => (BodyType::PanelTruck, VehicleClass::Mid, 1, Livery::None),
        Parked::Bus => (BodyType::BubbleBus, VehicleClass::Expensive, 0, Livery::Transit),
        Parked::Wreck => (if rng.random_bool(0.5) { BodyType::Sedan } else { BodyType::Hatchback }, VehicleClass::Cheap, 2, Livery::None),
    };
    let model = VehicleModel { class, body, wear, tuned: false, livery, paint: rng.random_range(0..PAINTS), boxed: 0, ..Default::default() };
    // [r18-detail] In the city the vehicle stands as one of its own (far and
    // near model, `nd_app` render/lot_cars.rs).
    if g.live_parked {
        g.parked.push(crate::surface::ParkedCar { at: Vec3::new(at.x, y, at.y), yaw, model });
        return;
    }
    let paint = if kind == Parked::Wreck { mix(color, pal.rust, 0.5) } else { color };
    let v = build(&model, paint, false, pal, None);
    let surface = if kind == Parked::Wreck { Surface::Rust } else { Surface::Metal };
    let (s, c) = yaw.sin_cos();
    let xf = |p: [f32; 3]| -> [f32; 3] { [at.x + p[0] * c - p[2] * s, y + p[1], at.y + p[0] * s + p[2] * c] };
    let rot = |n: [f32; 3]| -> [f32; 3] { [n[0] * c - n[2] * s, n[1], n[0] * s + n[2] * c] };
    // Split glass-coloured triangles onto the glass surface so they read as
    // windows; the rest is paint.
    let src = &v.body;
    for tri in src.indices.chunks(3) {
        let col = src.colors[tri[0] as usize];
        let is_glass = (col[0] - GLASS[0]).abs() < 1e-3 && (col[2] - GLASS[2]).abs() < 1e-3;
        let dst = g.part(if is_glass { Surface::Glass } else { surface });
        let base = dst.positions.len() as u32;
        for &i in tri {
            let i = i as usize;
            dst.positions.push(xf(src.positions[i]));
            dst.normals.push(rot(src.normals[i]));
            dst.colors.push(if is_glass { c4(pal.car_glass) } else { src.colors[i] });
            dst.uvs.push(src.uvs[i]);
            let t = src.tangents.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]);
            let tr = rot([t[0], t[1], t[2]]);
            dst.tangents.push([tr[0], tr[1], tr[2], t[3]]);
        }
        dst.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether somebody drives it from inside or from a saddle.
    fn crewed(body: BodyType) -> bool {
        body != BodyType::DeliveryBot && !body.flies()
    }

    /// [r31-vehicles] (PT31-4) Cars steer by their front axle and follow
    /// with the rear; an articulated lorry's and bus's trailers come apart
    /// at the joint with every triangle on one side, the trailer's axle
    /// behind the pivot and the tractor's drive axle near it.
    #[test]
    fn running_gear_and_trailers_split_at_the_joint() {
        for m in catalogue() {
            let v = vehicle_mesh(&m);
            let g = v.gear;
            assert!(g.front > g.rear && g.wheelbase() > 0.4, "{m:?}: {g:?}");
            let len = body_length(m.body);
            if !m.body.flies() && m.body != BodyType::DeliveryBot && m.body != BodyType::Semi {
                assert!(g.front < len * 0.5 && g.rear > -len * 0.5, "{m:?}: axles {g:?} outside {len}");
            }
        }
        let bus = vehicle_mesh(&VehicleModel { body: BodyType::BubbleBus, ..Default::default() });
        // A 12 m bus's long overhangs: 2.8 m ahead, 3.4 m behind.
        assert!((bus.gear.front - (bus_len() * 0.5 - 2.8)).abs() < 0.01 && (bus.gear.rear + bus_len() * 0.5 - 3.4).abs() < 0.01, "{:?}", bus.gear);
        for (body, boxed) in [(BodyType::Semi, 0), (BodyType::Semi, nd_sim::vehicle::CHASSIS_20), (BodyType::Semi, nd_sim::vehicle::CHASSIS_40), (BodyType::ArticulatedBus, 0)] {
            let model = VehicleModel { body, boxed, livery: Livery::Corp(2, 3), ..Default::default() };
            for v in [vehicle_mesh(&model), vehicle_mesh_near(&model, crate::palette::default_palette(), NearDetail::Near)] {
                let j = v.gear.joint.unwrap_or_else(|| panic!("{model:?} has no joint"));
                assert!(j.axle < j.pivot - 3.0, "{model:?}: {j:?}");
                assert!(j.pivot < v.gear.front && (j.pivot - v.gear.rear).abs() < 1.5, "{model:?}: pivot {j:?} gear {:?}", v.gear);
                let [fb, tb, fl, tl] = v.articulated().expect("cut");
                assert_eq!(fb.indices.len() + tb.indices.len(), v.body.indices.len());
                assert_eq!(fl.indices.len() + tl.indices.len(), v.lights.indices.len());
                assert!(!tb.indices.is_empty() && !fb.indices.is_empty() && !tl.indices.is_empty());
                // The front is the cab end, the trailer the back.
                let mean_x = |m: &MeshData| m.positions.iter().map(|p| p[0]).sum::<f32>() / m.positions.len() as f32;
                assert!(mean_x(&fb) > mean_x(&tb), "{model:?}");
                for m in [&fb, &tb, &fl, &tl] {
                    assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
                    assert_eq!(m.positions.len(), m.colors.len());
                }
            }
        }
        assert!(vehicle_mesh(&VehicleModel { body: BodyType::Sedan, ..Default::default() }).articulated().is_none());
    }

    /// [r45-polish] Every model's gear says where its foremost wheel is, the
    /// far model's as the near one's: a wheel boot is hung there when the car
    /// is still far off. (It waited for the near model, and went on beside the
    /// wheel of a car that had none yet.)
    #[test]
    fn the_gear_knows_the_foremost_wheel() {
        let pal = crate::palette::default_palette();
        let mut n = 0;
        for m in catalogue() {
            let near = vehicle_mesh_near(&m, pal, NearDetail::Near);
            if near.wheels.is_empty() {
                continue;
            }
            let wheel = near.wheels.iter().filter(|w| w.centre.z >= 0.0).max_by(|a, b| a.centre.x.total_cmp(&b.centre.x)).unwrap();
            for hub in [vehicle_mesh(&m).gear.hub, near.gear.hub] {
                assert!((hub - wheel.centre).abs().max_element() < 0.08, "{m:?}: {hub} for a wheel at {}", wheel.centre);
            }
            assert_eq!(wheel.centre.z == 0.0, m.body.two_wheeler() || near.wheels.len() == 3, "{m:?}");
            n += 1;
        }
        assert!(n > 60, "{n}");
    }

    /// [r31-fix] A near lorry's wheels ride on the body they were drawn
    /// with: the tractor's steer and drive axles on the front (the drive
    /// axle sits just behind the kingpin, so which side of the pivot a
    /// wheel is on does not say), the trailer's bogie on the trailer.
    #[test]
    fn near_tractor_axles_stay_on_the_tractor() {
        let pal = crate::palette::default_palette();
        let mut models: Vec<VehicleModel> = catalogue().into_iter().filter(|m| matches!(m.body, BodyType::Semi | BodyType::ArticulatedBus)).collect();
        for boxed in [0, nd_sim::vehicle::CHASSIS_20, nd_sim::vehicle::CHASSIS_40] {
            for livery in [Livery::None, Livery::Corp(2, 3)] {
                models.push(VehicleModel { body: BodyType::Semi, boxed, livery, ..Default::default() });
            }
        }
        models.push(VehicleModel { body: BodyType::ArticulatedBus, ..Default::default() });
        for m in &models {
            for step in NearDetail::ALL {
                let v = vehicle_mesh_near(m, pal, step);
                if v.wheels.is_empty() {
                    continue;
                }
                let g = v.gear;
                let j = g.joint.unwrap_or_else(|| panic!("{m:?} has no joint"));
                let on_axle = |x: f32, a: f32| (x - a).abs() < 0.05;
                let tractor: Vec<_> = v.wheels.iter().filter(|w| on_axle(w.centre.x, g.front) || on_axle(w.centre.x, g.rear)).collect();
                assert!(tractor.len() >= 4, "{step:?} {m:?}: tractor wheels {tractor:?} gear {g:?}");
                assert!(tractor.iter().all(|w| !w.trailer), "{step:?} {m:?}: a tractor wheel is on the trailer: {tractor:?} gear {g:?}");
                let trailer: Vec<_> = v.wheels.iter().filter(|w| w.trailer).collect();
                assert!(!trailer.is_empty(), "{step:?} {m:?}: no trailer wheels");
                assert!(trailer.iter().all(|w| w.centre.x < j.pivot - 2.0), "{step:?} {m:?}: {trailer:?} {j:?}");
                assert_eq!(tractor.len() + trailer.len(), v.wheels.len(), "{step:?} {m:?}: a wheel on neither axle group");
            }
        }
    }

    /// [r31-vehicles] Every motorcycle and scooter kind is drawn, apart
    /// from the others: lamps front, back and at the corners, a rider, two
    /// near wheels with the front one steering, and its own shape.
    #[test]
    fn every_bike_kind_is_drawn_and_its_own() {
        let pal = Palette::default();
        let mut shapes = Vec::new();
        for kind in BikeKind::ALL {
            let m = bike_model(kind);
            assert_eq!(bike_kind(&m), Some(kind));
            let far = vehicle_mesh(&m);
            let near = vehicle_mesh_near(&m, &pal, NearDetail::Near);
            assert_eq!(near.wheels.len(), 2, "{kind:?}");
            assert!(near.wheels.iter().filter(|w| w.steer).count() == 1, "{kind:?}: the front wheel steers");
            for v in [&far, &near] {
                let xs: Vec<f32> = v.lights.positions.iter().map(|p| p[0]).collect();
                let (lo, hi) = xs.iter().fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
                assert!(hi > 0.3 && lo < -0.5, "{kind:?}: lamps from {lo} to {hi}");
                // A rider's helmet above 1.4 m.
                let top = v.body.positions.iter().map(|p| p[1]).fold(0.0f32, f32::max);
                assert!((1.4..1.9).contains(&top), "{kind:?}: top at {top}");
            }
            let wb = far.gear.wheelbase();
            assert!((1.25..if kind == BikeKind::LowRider { 2.0 } else { 1.7 }).contains(&wb), "{kind:?}: wheelbase {wb}");
            shapes.push((kind, (far.body.positions.len(), (wb * 100.0) as i32)));
        }
        for i in 0..shapes.len() {
            for j in i + 1..shapes.len() {
                assert_ne!(shapes[i].1, shapes[j].1, "{:?} and {:?} look alike", shapes[i].0, shapes[j].0);
            }
        }
        // Every kind turns up among the models the city draws.
        let seen: std::collections::HashSet<BikeKind> = (0..PAINTS).flat_map(|paint| [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive].into_iter().flat_map(move |class| [BodyType::Motorcycle, BodyType::Scooter, BodyType::AkiraBike].into_iter().map(move |body| VehicleModel { body, class, paint, ..Default::default() }))).chain([VehicleModel { body: BodyType::Scooter, livery: Livery::Pizza, ..Default::default() }]).filter_map(|m| bike_kind(&m)).collect();
        assert_eq!(seen.len(), BikeKind::ALL.len());
    }

    /// [r45-cars] A crashed vehicle blinks from its own four corners: every
    /// kind that drives has a turn signal at each, on the body, both sides
    /// alike (a tractor's trailer keeps its own dark).
    #[test]
    fn a_crashed_vehicle_blinks_from_its_corners() {
        let pal = Palette::default();
        for body in BodyType::ALL {
            for paint in 0..4u8 {
                let m = VehicleModel { body, paint, class: [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive][paint as usize % 3], tuned: paint == 3, ..VehicleModel::default() };
                if !crewed(body) {
                    continue;
                }
                let v = vehicle_mesh_near(&m, &pal, NearDetail::Near);
                let lamps: Vec<Vec3> = v.hazards.positions.chunks(24).map(|c| c.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / c.len() as f32).collect();
                assert!(lamps.len() == 4 || lamps.len() == 2 && !v.trailer_lights.is_empty(), "{m:?}: {lamps:?}");
                let half = drawn_length(&m) * 0.5;
                for (i, p) in lamps.iter().enumerate() {
                    let end = if i < 2 { 1.0 } else { -1.0 };
                    let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                    assert!(p.z * side > 0.0 && (0.3..1.5).contains(&p.y), "{m:?}: {lamps:?}");
                    if v.trailer_lights.is_empty() {
                        assert!(p.x * end > half * if body.two_wheeler() { 0.4 } else { 0.55 }, "{m:?}: {p:?}, {half} m to the end");
                    }
                    let near = v.body.positions.iter().map(|q| Vec3::from(*q).distance(*p)).fold(f32::MAX, f32::min);
                    assert!(near < 0.30, "{m:?}: a lamp in the air at {p:?}, {near} m off");
                }
                for q in lamps.chunks(2) {
                    assert!((q[0].x - q[1].x).abs() < 0.12 && (q[0].y - q[1].y).abs() < 0.12, "{m:?}: {lamps:?}");
                }
            }
        }
    }

    /// [r45-cars] Nobody sits on a parked two-wheeler: it has lost its
    /// rider, helmet and all, and nothing else, at every distance. (Up close
    /// the rider is a figure of their own, and both models are the bike.)
    #[test]
    fn nobody_sits_on_a_parked_bike() {
        let pal = Palette::default();
        for kind in BikeKind::ALL {
            let m = bike_model(kind);
            for d in [None, Some(NearDetail::Near), Some(NearDetail::Close)] {
                let [ridden, parked] = [m, standing(&m)].map(|m| d.map_or_else(|| vehicle_mesh(&m), |d| vehicle_mesh_near(&m, &pal, d)));
                let top = |v: &VehicleMesh| v.body.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
                if d == Some(NearDetail::Close) {
                    assert!(ridden.astride.is_some() && parked.astride.is_none(), "{kind:?}");
                    assert_eq!(top(&parked), top(&ridden), "{kind:?}: part of a rider on it");
                } else {
                    assert!(ridden.astride.is_none(), "{kind:?} {d:?} has a painted rider");
                    assert!(top(&parked) + 0.1 < top(&ridden), "{kind:?} {d:?}: {} m high, {} ridden", top(&parked), top(&ridden));
                }
                assert_eq!(parked.wheels.len(), ridden.wheels.len());
                let floor = parked.body.positions.iter().map(|p| p[1]).fold(1.0, f32::min);
                assert!(floor > -0.02, "{kind:?} {d:?}: {floor} m under the ground");
            }
        }
        let car = VehicleModel { body: BodyType::Semi, boxed: nd_sim::vehicle::CHASSIS_40, ..Default::default() };
        assert_eq!(standing(&car), car, "a truck keeps its load");
    }

    /// [r45] Whoever gets on a motorcycle or a scooter, tall or short, has
    /// their hands around its grips and their feet on its pegs or its board,
    /// sits on the seat, not in it or over it, and has their head in the
    /// helmet: no skin or hair of it comes out but at the neck.
    #[test]
    fn a_rider_sits_on_every_bike() {
        use crate::person::{astride, Look, Stuff};
        use nd_people::bone;
        let pal = Palette::default();
        let mut wrong: std::collections::BTreeMap<String, (usize, String)> = Default::default();
        for kind in BikeKind::ALL {
            let v = vehicle_mesh_near(&bike_model(kind), &pal, NearDetail::Close);
            let on = v.astride.expect("a place for its rider");
            assert!(v.seats.is_empty() && on.wear.lit == (kind != BikeKind::Cruiser));
            for (who, stature) in sitters().into_iter().filter(|(w, _)| !w.base.child) {
                let mut say = |what: &str, text: String| {
                    let e = wrong.entry(format!("{kind:?}: {what}")).or_insert((0, text));
                    e.0 += 1;
                };
                let m = astride(&who, stature, &on);
                let rig = |i: usize| crate::person::body::unpack_aux(m.aux[i]);
                // What moves mostly with a bone and is of some stuff.
                let of = |bones: &[usize], stuff: Option<Stuff>| -> Vec<Vec3> {
                    (0..m.positions.len()).filter(|&i| {
                        let (b, w, s) = rig(i);
                        stuff.is_none_or(|x| s == x as u32) && b.iter().zip(w).filter(|(b, _)| bones.contains(b)).map(|(_, w)| w).sum::<f32>() > 0.6
                    }).map(|i| Vec3::from(m.positions[i])).collect()
                };
                for s in 0..2 {
                    let side = Vec3::new(1.0, 1.0, s as f32 * 2.0 - 1.0);
                    let o = bone::SIDE[s];
                    // The fingers are around the grip, on both sides of it.
                    let fingers = of(&[o + bone::FINGERS, o + bone::TIPS, o + bone::THUMB, o + bone::HAND], Some(Stuff::Leather));
                    let near = fingers.iter().filter(|p| (**p - on.grip * side).truncate().length() < 0.055 && (p.z - on.grip.z * side.z).abs() < 0.06).collect::<Vec<_>>();
                    let (ahead, behind) = (near.iter().any(|p| p.x > on.grip.x + 0.008), near.iter().any(|p| p.x < on.grip.x - 0.008));
                    if !(ahead && behind) {
                        let d = fingers.iter().map(|p| p.distance(on.grip * side)).fold(f32::MAX, f32::min);
                        say("a hand off its grip", format!("{d:.3} m, stature {stature}, build {}", who.base.build));
                    }
                    // The sole under the ball of the foot is where it stands
                    // (a little of it lower where the toes point up).
                    let shoe = of(&[o + bone::FOOT, o + bone::TOES], None);
                    let sole = shoe.iter().filter(|p| (p.x - on.peg.x).abs() < 0.035 && (p.z - on.peg.z * side.z).abs() < 0.05).map(|p| p.y).fold(f32::MAX, f32::min);
                    if !(-0.03..0.035).contains(&(sole - on.peg.y)) {
                        say("a foot off its peg", format!("{:.3} m over it, stature {stature}, build {}", sole - on.peg.y, who.base.build));
                    }
                }
                // What they sit on is the lowest of their hips.
                let hips = of(&[bone::PELVIS, bone::SIDE[0] + bone::THIGH, bone::SIDE[1] + bone::THIGH], None);
                let low = hips.iter().filter(|p| (p.x - on.seat.x - 0.02).abs() < 0.10 && p.z.abs() < 0.06).map(|p| p.y).fold(f32::MAX, f32::min);
                if !(-0.06..0.03).contains(&(low - on.seat.y)) {
                    say("not on the seat", format!("{:.3} m over it, stature {stature}, build {}", low - on.seat.y, who.base.build));
                }
                let floor = m.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
                if floor < 0.05 {
                    say("drags on the road", format!("{floor:.3} m"));
                }
                // The head, in the space it was drawn in: every bit of it is
                // behind the shell as seen from outside.
                let look = Look::rider(&who, &on.wear);
                let out = crate::person::props::out_of_the_helmet(&look);
                if out > 0.001 {
                    say("the head comes out of the helmet", format!("by {out:.3} m, style {}, build {}, woman {}", who.base.style, who.base.build, who.base.woman));
                }
                let tris = m.indices.len() / 3;
                assert!((6_000..30_000).contains(&tris), "{tris} triangles");
                assert!(m.positions.iter().flatten().chain(m.normals.iter().flatten()).all(|v| v.is_finite()));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// [r45-cars] No rider's helmet floats over the collar, and a bike's
    /// wheel is open between its spokes (its rim used to be a drum with a
    /// lid on either side).
    #[test]
    fn a_biker_has_a_neck_and_the_wheels_have_spokes() {
        let pal = Palette::default();
        for kind in BikeKind::ALL {
            let m = bike_model(kind);
            for step in [NearDetail::Near, NearDetail::Close] {
                let v = vehicle_mesh_near(&m, &pal, step);
                // (Up close whoever rides it is not part of it.)
                let top = v.body.positions.iter().map(|p| Vec3::from(*p)).filter(|_| step == NearDetail::Near).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or(Vec3::splat(-9.0));
                // What there is of the body around a line down from the crown.
                let mut spans: Vec<(f32, f32)> = v.body.indices.chunks(3).map(|t| [0, 1, 2].map(|k| Vec3::from(v.body.positions[t[k] as usize]))).filter(|t| t.iter().all(|p| Vec2::new(p.x - top.x, p.z).length() < 0.24)).map(|t| t.iter().fold((f32::MAX, f32::MIN), |r, p| (r.0.min(p.y), r.1.max(p.y)))).collect();
                spans.sort_by(|a, b| b.1.total_cmp(&a.1));
                let mut low = top.y;
                for (lo, hi) in spans {
                    assert!(hi > low - 1e-3 || low < top.y - 0.42, "{kind:?} {step:?}: nothing between {low} and {hi} m, crown at {}", top.y);
                    low = low.min(lo);
                }
                assert_eq!(v.body.uvs.iter().filter(|uv| uv[0].round() as u8 == kind::PLATE).count(), 4, "{kind:?} {step:?}: its number");
                for w in &v.wheels {
                    let mesh = &v.wheel_meshes[w.mesh];
                    let rim = w.radius - mesh.positions.iter().map(|p| p[2]).fold(0.0f32, f32::max) - 0.025;
                    let open = (0..72).filter(|i| {
                        let a = (*i as f32 + 0.5) / 72.0 * std::f32::consts::TAU;
                        let q = Vec2::new(a.cos(), a.sin()) * rim * 0.86;
                        !mesh.indices.chunks(3).any(|t| {
                            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(mesh.positions[t[k] as usize]).truncate() - q);
                            let s = [a.perp_dot(b), b.perp_dot(c), c.perp_dot(a)];
                            s.iter().all(|x| *x > 0.0) || s.iter().all(|x| *x < 0.0)
                        })
                    }).count();
                    assert!(open > 28, "{kind:?} {step:?}: {open} of 72 looks through the wheel beside its disc are free");
                }
            }
        }
    }

    fn bus_len() -> f32 {
        body_length(BodyType::BubbleBus)
    }

    #[test]
    fn every_variant_is_finite_and_under_budget() {
        let mut worst = (0, String::new());
        for m in catalogue() {
            let v = vehicle_mesh(&m);
            let t = v.triangles();
            assert!(t > 0, "{m:?} is empty");
            assert!(t <= TRI_BUDGET, "{m:?} ({:?}) has {t} triangles", bike_kind(&m));
            if t > worst.0 {
                worst = (t, format!("{m:?}"));
            }
            for mesh in [&v.body, &v.lights, &v.fx] {
                assert!(mesh.positions.iter().flatten().all(|x| x.is_finite()), "{m:?} has a non-finite vertex");
                assert!(mesh.normals.iter().flatten().all(|x| x.is_finite()), "{m:?} has a non-finite normal");
                assert!(mesh.indices.iter().all(|&i| (i as usize) < mesh.positions.len()));
                assert_eq!(mesh.positions.len(), mesh.colors.len());
            }
            // Stands on the ground and within its length.
            let len = drawn_length(&m);
            let (lo, hi) = v.body.positions.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p[1]), hi.max(p[1])));
            assert!(lo >= -0.01 && lo < 0.2, "{m:?} floats or sinks: lowest point {lo}");
            assert!(hi < 4.2, "{m:?} is {hi} m tall");
            let reach = v.body.positions.iter().map(|p| p[0].abs()).fold(0.0, f32::max);
            if m.body == BodyType::Helicopter {
                // [sc-vehicles] Drawn about its rotor mast, which stands
                // 2.7 m behind the nose and 7.5 m ahead of the tail (as
                // on an H135): within its length, not centred.
                let (x0, x1) = v.body.positions.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0])));
                assert!(x1 - x0 <= len, "{m:?} spans {} m, length {len}", x1 - x0);
            } else {
                assert!(reach <= len * 0.5 + 0.2, "{m:?} reaches {reach} m, length {len}");
            }
        }
        eprintln!("heaviest variant: {} triangles, {}", worst.0, worst.1);
    }

    /// [r17-cars] Every near variant at every step is finite, under its
    /// step's budget, on the ground, within the far model's length and
    /// about its height (the sim's drawn lengths hold; no pop in size).
    #[test]
    fn near_variants_are_finite_under_budget_and_match_the_far_size() {
        let pal = Palette::default();
        let mut wrong: std::collections::BTreeSet<String> = Default::default();
        for d in NearDetail::ALL {
            let mut worst = (0, String::new());
            for m in catalogue() {
                let v = vehicle_mesh_near(&m, &pal, d);
                let t = v.triangles();
                let mut say = |what: String| wrong.insert(format!("{d:?} {:?} {:?} {:?} {}: {what}", m.body, m.livery, m.class, m.boxed));
                if t > d.budget_for(&m) {
                    say(format!("{t} triangles, budget {}", d.budget_for(&m)));
                }
                if t > worst.0 {
                    worst = (t, format!("{m:?}"));
                }
                for mesh in [&v.body, &v.lights, &v.fx] {
                    assert!(mesh.positions.iter().flatten().all(|x| x.is_finite()), "{m:?} has a non-finite vertex");
                    assert!(mesh.normals.iter().flatten().all(|x| x.is_finite()), "{m:?} has a non-finite normal");
                    assert!(mesh.indices.iter().all(|&i| (i as usize) < mesh.positions.len()));
                    assert_eq!(mesh.positions.len(), mesh.colors.len());
                }
                assert_eq!(v.body.uvs.len(), v.body.positions.len());
                assert_eq!(v.body.aux.len(), v.body.positions.len());
                // [r18-detail] The road wheels apart, at least two axles'
                // worth on anything on four wheels, finite and tagged.
                if !matches!(m.body, BodyType::Motorcycle | BodyType::Scooter | BodyType::AkiraBike) && !m.body.flies() {
                    assert!(v.wheels.len() >= 2, "{m:?} has {} turning wheels", v.wheels.len());
                    // (A food cart has one axle, nothing to steer.)
                    if v.wheels.len() >= 4 {
                        assert!(v.wheels.iter().any(|w| w.steer) && v.wheels.iter().any(|w| !w.steer), "{m:?}: front wheels steer, the rest do not");
                    }
                }
                for w in &v.wheel_meshes {
                    assert!(w.positions.iter().flatten().all(|x| x.is_finite()));
                    assert_eq!(w.uvs.len(), w.positions.len());
                    assert_eq!(w.aux.len(), w.positions.len());
                }
                let whole = v.body_with_wheels();
                let far = vehicle_mesh(&m);
                let len = drawn_length(&m);
                let lo = whole.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
                if !(-0.01..0.2).contains(&lo) {
                    say(format!("floats or sinks: lowest point {lo}"));
                }
                // How tall: what more than a whip antenna reaches, signs too.
                let tall = |parts: [&MeshData; 2]| {
                    let mut y: Vec<f32> = parts.iter().flat_map(|m| m.positions.iter().map(|p| p[1])).collect();
                    y.sort_by(f32::total_cmp);
                    y[y.len() - 1 - (y.len() / 200).min(60)]
                };
                let (hi, far_hi) = (tall([&whole, &v.lights]), tall([&far.body, &far.lights]));
                // (Up close whoever rides a bike is not part of it.)
                if v.astride.is_none() && (hi - far_hi).abs() > 0.25 {
                    say(format!("{hi:.2} m tall, far {far_hi:.2}"));
                }
                let reach = |m: &MeshData| m.positions.iter().map(|p| p[0].abs()).fold(0.0, f32::max);
                let (reach, half) = (reach(&whole), reach(&far.body).max(len * 0.5));
                if reach > half + 0.2 {
                    say(format!("reaches {reach} m, the far one {half}"));
                }
            }
            eprintln!("{d:?}: heaviest variant {} triangles, {}", worst.0, worst.1);
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// [r45-polish] From afar too a wheel is a round one, seen whole: tire
    /// over the hub, before whatever side comes down there. (An ambulance on
    /// a highway stood on gray squares under its skirt.)
    #[test]
    fn far_wheels_are_round_and_whole() {
        let pal = Palette::default();
        let mut bad: std::collections::BTreeSet<String> = Default::default();
        for m in catalogue().into_iter().filter(|m| crewed(m.body) && !m.body.two_wheeler()) {
            let v = vehicle_mesh_with(&m, &pal);
            // The color of what is outermost at a place seen from the side.
            let seen = |q: Vec2| {
                let b = &v.body;
                let mut out = (0.0f32, [0.0f32; 3]);
                for t in b.indices.chunks_exact(3) {
                    let [p0, p1, p2] = [0, 1, 2].map(|k| Vec3::from(b.positions[t[k] as usize]));
                    let (u, w) = ((p1 - p0).truncate(), (p2 - p0).truncate());
                    let (area, p) = (u.perp_dot(w), q - p0.truncate());
                    let (s, r) = (p.perp_dot(w) / area, u.perp_dot(p) / area);
                    if area.abs() > 1e-6 && s >= 0.0 && r >= 0.0 && s + r <= 1.0 {
                        let z = p0.z + (p1.z - p0.z) * s + (p2.z - p0.z) * r;
                        if z > out.0 {
                            let c = b.colors[t[0] as usize];
                            out = (z, [c[0], c[1], c[2]]);
                        }
                    }
                }
                out.1
            };
            // (A cart's single front wheel is under its cab.)
            if v.gear.hub.z < 0.3 {
                continue;
            }
            let hub = v.gear.hub.truncate();
            for a in [0.4f32, 1.4, 2.4, 4.4, 5.4] {
                let (tire, rim) = (seen(hub + Vec2::from_angle(a) * hub.y * 0.82), seen(hub + Vec2::from_angle(a) * hub.y * 0.45));
                if tire != TIRE || rim == TIRE {
                    bad.insert(format!("{:?} {:?}: {tire:?} around {rim:?}", m.body, m.livery));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    /// [r45-polish] What rolls along the sidewalk and what flies is no block
    /// up close: round shells, a robot on six wheels of its own that turn.
    #[test]
    fn robots_and_aircraft_are_round_up_close() {
        let pal = Palette::default();
        let faces = |m: &MeshData| m.normals.iter().map(|n| n.map(|x| (x * 8.0).round() as i32)).collect::<std::collections::HashSet<_>>().len();
        for body in [BodyType::DeliveryBot, BodyType::AirTaxi, BodyType::Helicopter] {
            let m = VehicleModel { body, paint: 3, ..Default::default() };
            let far = vehicle_mesh_with(&m, &pal);
            for d in NearDetail::ALL {
                let v = vehicle_mesh_near(&m, &pal, d);
                let (near, blocks) = (faces(&v.body_with_wheels()), faces(&far.body));
                assert!(near > 300 && near > blocks * 4, "{body:?} {d:?}: its skin faces {near} ways, the far one's {blocks}");
                let wheels = v.wheels.iter().filter(|w| (w.centre.y - 0.10).abs() < 1e-3).count();
                assert_eq!(wheels, if body == BodyType::DeliveryBot { 6 } else { 0 }, "{body:?}'s wheels");
            }
        }
        // Each shop's fleet keeps the color of its hull, and few looks do for all.
        let looks: std::collections::HashSet<VehicleModel> = (0..200).map(|k| robot_model([0.2 + 0.6 * (k as f32 * 0.37).fract(), 0.3, 0.2 + 0.6 * (k as f32 * 0.71).fract()])).collect();
        assert!((4..=FLEETS as usize).contains(&looks.len()), "{} looks", looks.len());
    }

    /// [r17-cars] Near cars are smooth: most of a saloon's skin shares
    /// normals across cells (not the far model's flat panels), glass is
    /// tagged as glass, and the paint carries its finish.
    #[test]
    fn near_cars_are_rounded_and_tagged() {
        let pal = Palette::default();
        let m = VehicleModel { body: BodyType::Sedan, class: VehicleClass::Mid, ..Default::default() };
        let v = vehicle_mesh_near(&m, &pal, NearDetail::Near);
        // Distinct normal directions: a rounded body has many.
        let mut dirs: Vec<[i32; 3]> = v.body.normals.iter().map(|n| [(n[0] * 20.0) as i32, (n[1] * 20.0) as i32, (n[2] * 20.0) as i32]).collect();
        dirs.sort();
        dirs.dedup();
        let far = vehicle_mesh(&m);
        let mut fd: Vec<[i32; 3]> = far.body.normals.iter().map(|n| [(n[0] * 20.0) as i32, (n[1] * 20.0) as i32, (n[2] * 20.0) as i32]).collect();
        fd.sort();
        fd.dedup();
        assert!(dirs.len() > fd.len() * 3, "near {} normal directions, far {}", dirs.len(), fd.len());
        let whole = v.body_with_wheels();
        let kinds: Vec<u8> = whole.uvs.iter().map(|uv| uv[0].round() as u8).collect();
        for k in [kind::PAINT, kind::GLASS, kind::TIRE, kind::TRIM] {
            assert!(kinds.contains(&k), "kind {k} missing");
        }
        let fin = paint_finish(&m) as f32;
        assert!(whole.uvs.iter().zip(&kinds).filter(|(_, &k)| k == kind::PAINT).all(|(uv, _)| uv[1] >= fin && uv[1] < fin + 1.0));
        // Far models are tagged too.
        assert!(far.body.uvs.iter().any(|uv| uv[0].round() as u8 == kind::GLASS));
    }

    /// [r18-detail] A fleet lorry carries its company's name on both sides,
    /// in the paint; no name, no mesh; a body with no strip, none.
    #[test]
    fn fleet_names_are_written_on_both_sides() {
        let pal = Palette::default();
        let named = |body, livery, name: &str| VehicleModel { body, class: VehicleClass::Mid, livery, name: nd_sim::vehicle::FleetName::new(name), ..Default::default() };
        let m = fleet_name_mesh(&named(BodyType::BoxVan, Livery::Fleet(3, 4), "Kowloon Bakery"), &pal).expect("a name");
        assert!(m.indices.len() / 3 > 100);
        let zs: Vec<f32> = m.positions.iter().map(|p| p[2]).collect();
        assert!(zs.iter().any(|&z| z > 1.0) && zs.iter().any(|&z| z < -1.0), "both sides");
        assert_eq!(m.uvs.len(), m.positions.len());
        assert!(fleet_name_mesh(&named(BodyType::BoxVan, Livery::Fleet(3, 4), ""), &pal).is_none());
        assert!(fleet_name_mesh(&named(BodyType::Sedan, Livery::Fleet(7, 4), "Ace Cabs"), &pal).is_none());
        for body in [BodyType::DeliveryVan, BodyType::PanelTruck, BodyType::Curtainsider, BodyType::GarbageTruck, BodyType::Semi, BodyType::Flatbed, BodyType::TowTruck, BodyType::HeavyTow, BodyType::CementTanker] {
            assert!(fleet_name_mesh(&named(body, Livery::Corp(6, 2), "Vellane Consulting"), &pal).is_some(), "{body:?}");
        }
        // The name stays out of the variant: one body mesh for the fleet.
        assert_eq!(variant_key(&named(BodyType::BoxVan, Livery::Fleet(3, 4), "A")), variant_key(&named(BodyType::BoxVan, Livery::Fleet(3, 4), "B")));
        // Long names are cut at a word.
        assert_eq!(nd_sim::vehicle::FleetName::new("Golden Dragon Noodle Company Holdings Limited").as_str(), "Golden Dragon Noodle Company");
    }

    #[test]
    fn triangle_counts_per_body() {
        for body in BodyType::ALL {
            let n = |class, tuned, livery| vehicle_mesh(&VehicleModel { body, class, tuned, livery, wear: 2, paint: 1, boxed: 0, ..Default::default() }).triangles();
            eprintln!("{:16} cheap {:4} mid {:4} exp {:4} tuned {:4} livery {:4}", body.label(), n(VehicleClass::Cheap, false, Livery::None), n(VehicleClass::Mid, false, Livery::None), n(VehicleClass::Expensive, false, Livery::None), n(VehicleClass::Expensive, true, Livery::None), n(VehicleClass::Mid, false, Livery::Pizza));
            let nn = |d, class, tuned| vehicle_mesh_near(&VehicleModel { body, class, tuned, livery: Livery::None, wear: 2, paint: 1, boxed: 0, ..Default::default() }, &Palette::default(), d).triangles();
            eprintln!("{:16} near and close, mid {:?} exp tuned {:?}", "", NearDetail::ALL.map(|d| nn(d, VehicleClass::Mid, false)), NearDetail::ALL.map(|d| nn(d, VehicleClass::Expensive, true)));
        }
    }

    #[test]
    fn a_parked_scooter_or_motorbike_is_drawn_as_a_bike() {
        // [r11-parking] Harvey's "scooter that looks like a car": the body a
        // parked record is drawn with (`variant_key`, as the parked-car
        // renderer asks for it) is the bike's own, narrow and short, in
        // every class, wear and tuning; the car he saw was another car
        // squeezed in on top of it (two squeezed cars at one corner).
        for body in [BodyType::Scooter, BodyType::Motorcycle, BodyType::AkiraBike] {
            for m in catalogue().into_iter().filter(|m| m.body == body) {
                let v = vehicle_mesh_with(&variant_key(&m), &Palette::default());
                let width = v.body.positions.iter().map(|p| p[2].abs()).fold(0.0, f32::max) * 2.0;
                let length = v.body.positions.iter().map(|p| p[0].abs()).fold(0.0, f32::max) * 2.0;
                assert!(width < 1.2 && length < 3.2, "{m:?} is drawn {length:.1} x {width:.1} m: a car's size");
            }
        }
    }

    #[test]
    fn generation_is_deterministic() {
        for m in catalogue().into_iter().step_by(7) {
            let a = vehicle_mesh(&m);
            let b = vehicle_mesh(&m);
            assert_eq!(a.body.positions, b.body.positions);
            assert_eq!(a.body.colors, b.body.colors);
            assert_eq!(a.lights.positions, b.lights.positions);
        }
    }

    #[test]
    fn silhouettes_differ() {
        let shape = |body: BodyType| {
            let v = vehicle_mesh(&VehicleModel { body, ..Default::default() });
            let hi = v.body.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
            let reach = v.body.positions.iter().map(|p| p[0]).fold(0.0, f32::max);
            ((hi * 10.0).round() as i32, (reach * 10.0).round() as i32, v.body.positions.len())
        };
        let shapes: Vec<_> = BodyType::ALL.iter().map(|&b| shape(b)).collect();
        for i in 0..shapes.len() {
            for j in i + 1..shapes.len() {
                assert_ne!(shapes[i], shapes[j], "{:?} and {:?} look the same", BodyType::ALL[i], BodyType::ALL[j]);
            }
        }
    }

    #[test]
    fn tuned_cars_glow_underneath_and_beaters_have_rust() {
        let tuned = vehicle_mesh(&VehicleModel { body: BodyType::Coupe, class: VehicleClass::Expensive, tuned: true, ..Default::default() });
        assert!(!tuned.fx.is_empty());
        let plain = vehicle_mesh(&VehicleModel { body: BodyType::Coupe, class: VehicleClass::Expensive, ..Default::default() });
        assert!(plain.fx.is_empty());
        let beater = vehicle_mesh(&VehicleModel { body: BodyType::Sedan, class: VehicleClass::Cheap, wear: 2, ..Default::default() });
        assert!(beater.body.colors.iter().any(|c| (c[0] - RUST[0]).abs() < 1e-4 && (c[1] - RUST[1]).abs() < 1e-4));
        let akira = vehicle_mesh(&VehicleModel { body: BodyType::AkiraBike, ..Default::default() });
        assert!(!akira.fx.is_empty());
    }

    #[test]
    fn liveries_paint_the_fleet() {
        let pizza = vehicle_mesh(&VehicleModel { body: BodyType::DeliveryVan, livery: Livery::Pizza, ..Default::default() });
        let plain = vehicle_mesh(&VehicleModel { body: BodyType::DeliveryVan, ..Default::default() });
        assert!(pizza.lights.indices.len() > plain.lights.indices.len(), "a lit sign panel");
        let red = livery_colors(Livery::Pizza, 0, &Palette::default()).unwrap().0;
        assert!(pizza.body.colors.iter().any(|c| (c[0] - red[0]).abs() < 0.05 && (c[1] - red[1]).abs() < 0.05));
    }

    /// [r8] A container rig is a tractor and a bare skeletal chassis as
    /// long as the box it is for: nothing drawn over the deck (the real
    /// box rides on it as its own object), and the box's slot on it the
    /// length of its record.
    #[test]
    fn container_rigs_are_bare_chassis_of_the_boxs_length() {
        use nd_sim::vehicle::{semi_length, CHASSIS_20, CHASSIS_40};
        for (code, forty) in [(CHASSIS_20, false), (CHASSIS_40, true)] {
            let m = vehicle_mesh(&VehicleModel { class: VehicleClass::Mid, body: BodyType::Semi, wear: 1, tuned: false, livery: Livery::None, paint: 2, boxed: code, ..Default::default() });
            let (lo, hi) = m.body.positions.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0])));
            assert!((hi - lo - semi_length(code)).abs() < 0.4, "{code}: drawn {} long, {} in the sim", hi - lo, semi_length(code));
            let lc = if forty { CHASSIS_40_LEN } else { CHASSIS_20_LEN };
            let box_len = if forty { crate::CONTAINER_40 } else { crate::CONTAINER_20 };
            assert!(lc >= box_len - 0.05, "{code}: the chassis carries the box's length");
            // Bare: over the chassis nothing stands above the deck but the
            // twistlocks.
            let rx = -semi_length(code) * 0.5;
            let over = m.body.positions.iter().filter(|p| p[0] > rx + 0.3 && p[0] < rx + lc - 2.0 && p[1] > CHASSIS_DECK + 0.3).count();
            assert_eq!(over, 0, "{code}: an empty chassis looks empty");
            let (mid, deck) = chassis_deck(code).unwrap();
            assert!((deck - CHASSIS_DECK).abs() < 1e-4);
            assert!(mid - box_len * 0.5 >= rx - 0.2 && mid + box_len * 0.5 <= rx + lc + 0.2, "{code}: the box sits on the chassis");
        }
        // Two twenties end to end on a forty-foot chassis, clear of each other.
        let xs = boxes_on_chassis(CHASSIS_40, &[false, false]);
        assert_eq!(xs.len(), 2);
        assert!((xs[0] - xs[1]).abs() >= crate::CONTAINER_20);
        assert_eq!(boxes_on_chassis(CHASSIS_40, &[true]), vec![chassis_deck(CHASSIS_40).unwrap().0]);
        // [r19-flagsR] FL18: never two boxes in one slot.
        assert_eq!(boxes_on_chassis(CHASSIS_20, &[false, false]).len(), 1, "a twenty-foot chassis holds one box");
        assert_eq!(boxes_on_chassis(CHASSIS_40, &[true, true]).len(), 1, "a forty-foot chassis holds one forty");
        assert_eq!(boxes_on_chassis(CHASSIS_40, &[true, false]).len(), 1);
        assert_eq!(boxes_on_chassis(CHASSIS_40, &[false, false, false]).len(), 2);
        for code in [CHASSIS_20, CHASSIS_40] {
            for load in [&[false, false][..], &[true, true], &[false, true, false], &[true, false]] {
                let xs = boxes_on_chassis(code, load);
                for i in 0..xs.len() {
                    for j in 0..i {
                        assert!((xs[i] - xs[j]).abs() >= crate::CONTAINER_20, "{code} {load:?}: two boxes drawn in one slot");
                    }
                }
            }
        }
        // A plain semi keeps a trailer of its own.
        assert!(chassis_deck(0).is_none());
    }

    /// [r23-fix] A mixer's near model keeps its drum apart to turn, round
    /// its own hub on the drum's tilted axis; standing, it is in place, and
    /// nothing else has one.
    #[test]
    fn the_mixer_drum_is_a_turning_part() {
        let pal = Palette::default();
        let m = VehicleModel { body: BodyType::Mixer, ..Default::default() };
        let v = vehicle_mesh_near(&m, &pal, NearDetail::Near);
        let d = v.spinner.as_ref().expect("the mixer's drum turns");
        assert!(d.mesh.indices.len() / 3 > 100, "drum and fins: {} triangles", d.mesh.indices.len() / 3);
        assert_eq!(d.mesh.uvs.len(), d.mesh.positions.len());
        assert!(d.axis.x < -0.9 && d.axis.y > 0.0, "along the lorry, rising to the back: {:?}", d.axis);
        // Built round the hub: every point within the drum's reach of it.
        assert!(d.mesh.positions.iter().all(|p| Vec3::from(*p).length() < 7.0));
        let whole = v.body_with_wheels();
        assert_eq!(whole.indices.len(), v.body.indices.len() + v.wheels.iter().map(|w| v.wheel_meshes[w.mesh].indices.len()).sum::<usize>() + d.mesh.indices.len());
        assert!(vehicle_mesh(&m).spinner.is_none(), "far: the drum is in the body");
        let car = VehicleModel { body: BodyType::Sedan, ..Default::default() };
        assert!(vehicle_mesh_near(&car, &pal, NearDetail::Near).spinner.is_none());
    }

    /// Every build, height and hair a sitter can have.
    fn sitters() -> Vec<(crate::people_near::NearKey, f32)> {
        use crate::people::{PersonKey, SKIN_STEPS};
        use crate::people_near::{NearExtras, NearKey};
        let mut out = Vec::new();
        for (build, stature, child) in [(0u8, 0.88, false), (1, 1.0, false), (2, 1.12, false), (2, 0.9, false), (0, 1.12, false), (1, 0.62, true)] {
            for style in 0..7u8 {
                let base = PersonKey { style, outfit: style % 7, build, child, skin: 3 % SKIN_STEPS, hair: 2, fav: [1, 4], wear: 1, woman: style % 2 == 0, ..PersonKey::default() };
                out.push((NearKey { base, extras: NearExtras::NONE, face: style as u32 }, stature));
            }
        }
        out
    }

    /// [r45-cars] Whoever sits in a car, of any build, height and hair,
    /// stays under its roof and inside its doors and glass; a driver's
    /// hands are on the wheel.
    #[test]
    fn everyone_fits_in_the_seat_they_take() {
        use crate::person::seated;
        let pal = Palette::default();
        for body in [BodyType::Hatchback, BodyType::Sedan, BodyType::Coupe, BodyType::Suv, BodyType::Pickup] {
            for class in [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive] {
                let m = VehicleModel { body, class, ..Default::default() };
                let f = form::Form::of(&m);
                let seats = vehicle_mesh_near(&m, &pal, NearDetail::Close).seats;
                assert!(seats.len() >= 2 && seats[0].wheel.is_some(), "{m:?}");
                for (i, seat) in seats.iter().enumerate() {
                    for (who, stature) in sitters() {
                        if who.base.child && i < 2 {
                            continue;
                        }
                        let mesh = seated(&who, stature, seat);
                        for p in &mesh.positions {
                            let p = Vec3::from(*p);
                            assert!(p.y <= seat.ceiling + 1e-3, "{body:?} {class:?} seat {i}: {p:?} through the roof");
                            // (The two solids are the outside: glass and
                            // door skin with their linings are inside
                            // them, and the cabin runs through both.)
                            let out = f.green(p).min(f.low(p));
                            assert!(out < -0.02, "{body:?} {class:?} seat {i} {who:?} {stature}: {p:?} is {out} from the outside");
                        }
                    }
                }
            }
        }
    }

    /// [r45-cars] In every vehicle with a cabin, buses and trucks too, of
    /// every class, in every livery, tuned and not: nothing of a sitter is on
    /// the far side of the paint or the glass as seen from their chest, or
    /// over the ceiling; the driver's hands are on the wheel.
    #[test]
    fn no_sitter_pokes_through_paint_or_glass() {
        let mut models: Vec<VehicleModel> = Service::ALL.map(Service::model).to_vec();
        for body in BodyType::ALL.into_iter().filter(|&b| crewed(b) && !b.two_wheeler()) {
            for class in [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive] {
                models.extend([false, true].map(|tuned| VehicleModel { body, class, tuned, ..Default::default() }));
            }
            models.extend(Livery::ALL.into_iter().chain([Livery::Military]).map(|livery| VehicleModel { body, class: VehicleClass::Mid, livery, ..Default::default() }));
        }
        models.extend((0..nd_sim::food_trucks::TruckKind::COUNT as u8).map(|k| VehicleModel { body: BodyType::FoodTruck, livery: Livery::FoodTruck(k), boxed: 1, ..Default::default() }));
        // (Many liveries change nothing around the seats: each cabin once. And
        // a third of the people for one in a livery, another third each time.)
        let (next, seen) = (std::sync::atomic::AtomicUsize::new(0), std::sync::Mutex::new(std::collections::HashSet::new()));
        let wrong = std::sync::Mutex::new(std::collections::BTreeMap::<String, (usize, String)>::new());
        std::thread::scope(|s| {
            for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get().min(6)) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(m) = models.get(i) else { break };
                        let v = vehicle_mesh_near(m, &Palette::default(), NearDetail::Close);
                        assert!(v.seats.first().is_some_and(|s| s.wheel.is_some()), "{m:?}: nobody can drive it");
                        let skin = paint_and_glass(&v);
                        let mut h = nd_sim::hash::Fnv::default();
                        skin.iter().flatten().flat_map(|p| p.to_array()).for_each(|x| h.word(x.to_bits() as u64));
                        if seen.lock().unwrap().insert((format!("{:?}", v.seats), h.0)) {
                            let part = if m.livery == Livery::None { 1 } else { 3 };
                            for (what, text) in poking_through(&v, &skin, sitters().into_iter().skip(i % part).step_by(part)) {
                                wrong.lock().unwrap().entry(format!("{:?} {:?} {:?} {what}", m.body, m.class, m.livery)).or_insert((0, text)).0 += 1;
                            }
                        }
                    }
                });
            }
        });
        let (cabins, wrong) = (seen.into_inner().unwrap().len(), wrong.into_inner().unwrap());
        assert!(wrong.is_empty() && cabins > 60, "{cabins} cabins: {wrong:#?}");
    }

    /// The paint and the glass of a vehicle, as triangles.
    fn paint_and_glass(v: &VehicleMesh) -> Vec<[Vec3; 3]> {
        let of = |m: &MeshData, t: &[u32]| [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
        let mut skin: Vec<[Vec3; 3]> = v.glass.indices.chunks(3).map(|t| of(&v.glass, t)).collect();
        skin.extend(v.body.indices.chunks(3).filter(|t| v.body.uvs[t[0] as usize][0].round() as u8 == kind::PAINT).map(|t| of(&v.body, t)));
        skin
    }

    /// What is wrong with each of `people` in a vehicle's seats.
    fn poking_through(v: &VehicleMesh, skin: &[[Vec3; 3]], people: impl Iterator<Item = (crate::people_near::NearKey, f32)> + Clone) -> Vec<(String, String)> {
        use crate::person::seated;
        let mut wrong = Vec::new();
        let mut say = |what: &str, seat: usize, text: String| wrong.push((format!("seat {seat}: {what}"), text));
        let n = v.seats.len();
        // (A bus: the driver, then every seventh seat and the last.)
        for (i, seat) in v.seats.iter().enumerate().filter(|(i, _)| n <= 6 || i % 7 == 0 || i + 1 == n) {
            let chest = seat.hip + Vec3::new(0.02, 0.30, 0.0);
            let near: Vec<&[Vec3; 3]> = skin.iter().filter(|t| t.iter().any(|p| p.distance(chest) < 1.6)).collect();
            for (who, stature) in people.clone() {
                if who.base.child && i < 2 {
                    continue;
                }
                let mesh = seated(&who, stature, seat);
                let top = mesh.positions.iter().map(|p| p[1]).fold(0.0f32, f32::max);
                if top > seat.ceiling + 1e-3 {
                    say("over the ceiling", i, format!("{top} over {} ({stature} style {})", seat.ceiling, who.base.style));
                }
                // The farthest point of them each way.
                let ends: std::collections::BTreeSet<usize> = (0..90)
                    .map(|k| {
                        let (y, a) = (1.0 - (k as f32 + 0.5) / 45.0, k as f32 * 2.399_963);
                        let r = (1.0 - y * y).max(0.0).sqrt();
                        let dir = Vec3::new(r * a.cos(), y, r * a.sin());
                        let far = |p: &[f32; 3]| (Vec3::from(*p) - chest).dot(dir);
                        (0..mesh.positions.len()).max_by(|&a, &b| far(&mesh.positions[a]).total_cmp(&far(&mesh.positions[b]))).unwrap()
                    })
                    .collect();
                for e in ends {
                    let p = Vec3::from(mesh.positions[e]);
                    let hit = near.iter().find(|t| crosses(chest, p, t));
                    if let Some(t) = hit {
                        say("through the skin", i, format!("{p:.2?} through {:.2?} ({stature} build {} style {})", t[0], who.base.build, who.base.style));
                    }
                }
                if let Some(w) = &seat.wheel {
                    for s in [-1.0f32, 1.0] {
                        let rim = w.rim(s * 1.35);
                        let near = mesh.positions.iter().map(|p| Vec3::from(*p).distance(rim)).fold(f32::MAX, f32::min);
                        if near > 0.05 {
                            say("hand off the wheel", i, format!("{near} m ({stature})"));
                        }
                    }
                }
            }
        }
        wrong
    }

    /// [r45-cars] A bus has a board for its line behind the windshield, dark
    /// as built, and the line's name fits on it.
    #[test]
    fn a_bus_has_a_board_for_its_line() {
        let pal = Palette::default();
        for body in BodyType::ALL.into_iter().filter(|&b| crewed(b)) {
            let m = VehicleModel { body, ..Default::default() };
            let v = vehicle_mesh_near(&m, &pal, NearDetail::Close);
            let bus = matches!(body, BodyType::BubbleBus | BodyType::ArticulatedBus);
            assert_eq!(v.board.is_some(), bus, "{body:?}");
            let Some(b) = v.board else { continue };
            let on = |p: &[f32; 3]| (p[0] - b.at.x).abs() < 0.05 && (p[1] - b.at.y).abs() < b.high * 0.5 && p[2].abs() < b.wide * 0.5;
            assert!(!v.lights.positions.iter().any(on), "{body:?}: something is written on it already");
            for (name, pages) in [
                ("Line 4", &["LINE 4"][..]),
                ("Not in service", &["NOT IN SERVICE"]),
                ("Static Gardens \u{2013} Jade Terraces", &["STATIC GARDENS", "JADE TERRACES"]),
                ("Westside to Static Gardens bus line", &["WESTSIDE TO", "STATIC GARDENS"]),
                ("", &[""]),
            ] {
                assert_eq!(b.pages(name), pages, "{body:?}");
                for text in pages.iter().filter(|p| !p.is_empty()) {
                    let says = b.says(text);
                    let (lo, hi) = says.positions.iter().fold((f32::MAX, f32::MIN), |r, p| (r.0.min(p[1]), r.1.max(p[1])));
                    assert!(says.positions.iter().all(on) && hi - lo > 0.1, "{body:?}: {text} is {} m high", hi - lo);
                    assert!(says.normals.iter().all(|n| n[0] > 0.9), "{body:?}: it is read from the front");
                }
            }
            // Behind the windshield, before the driver.
            let glass = v.glass.positions.iter().filter(|p| (p[1] - b.at.y).abs() < 0.2 && p[2].abs() < 0.6).map(|p| p[0]).fold(f32::MIN, f32::max);
            assert!(b.at.x < glass && b.at.x > v.seats[0].hip.x, "{body:?}: the board is at {}, the glass at {glass}", b.at.x);
        }
    }

    /// [r45-cars] A windshield is one pane: its black edge does not run down
    /// its middle too, where the two halves it is built from meet.
    #[test]
    fn a_windshield_has_no_bar_down_its_middle() {
        let pal = Palette::default();
        let mut seen = 0;
        for body in BodyType::ALL.into_iter().filter(|&b| crewed(b)) {
            let v = vehicle_mesh_near(&VehicleModel { body, ..Default::default() }, &pal, NearDetail::Close);
            let Some(driver) = v.seats.first() else { continue };
            let tris = |m: &MeshData| -> Vec<[Vec3; 3]> { m.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]))).collect() };
            // Ahead from between the front seats, through the middle of it.
            let glass = tris(&v.glass);
            let at = |x: f32, y: f32| Vec3::new(x, y, 0.015);
            let pane = |y: f32| (0..300).map(|i| driver.hip.x + 0.3 + i as f32 * 0.02).find(|&x| glass.iter().any(|t| crosses(at(x, y), at(x + 0.02, y), t))).map(|x| (x, y));
            let clear: Vec<(f32, f32)> = (0..70).filter_map(|i| pane(driver.hip.y + i as f32 * 0.03)).collect();
            assert!(clear.len() > 8, "{body:?}: no windshield");
            let (x, y) = clear[clear.len() / 2];
            assert!(!tris(&v.body).iter().any(|t| crosses(at(x - 0.05, y), at(x + 0.07, y), t)), "{body:?}: a bar in the middle of the windshield at ({x}, {y})");
            seen += 1;
        }
        assert!(seen >= 20, "only {seen} windshields looked at");
    }

    /// Whether the way from `a` to `b` goes through a triangle.
    fn crosses(a: Vec3, b: Vec3, t: &[Vec3; 3]) -> bool {
        let (d, e1, e2) = (b - a, t[1] - t[0], t[2] - t[0]);
        let h = d.cross(e2);
        let det = e1.dot(h);
        if det.abs() < 1e-12 {
            return false;
        }
        let s = a - t[0];
        let u = s.dot(h) / det;
        let q = s.cross(e1);
        let v = d.dot(q) / det;
        let w = e2.dot(q) / det;
        u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&w)
    }

    /// How far a ray from `at` along `dir` gets before it meets a mesh.
    fn first_hit(m: &MeshData, at: Vec3, dir: Vec3) -> Option<f32> {
        (1..=600).map(|i| i as f32 * 0.01).find(|&t| m.indices.chunks(3).any(|k| crosses(at + dir * (t - 0.01), at + dir * t, &[0, 1, 2].map(|j| Vec3::from(m.positions[k[j] as usize])))))
    }

    /// [r45-cars] The emergency services' vehicles are bodies of the same
    /// make as the rest, one length at every level, and their warning lamps
    /// shine over the dark lenses drawn on them.
    #[test]
    fn emergency_vehicles_flash_over_their_own_lamps() {
        let pal = Palette::default();
        for s in Service::ALL {
            let m = s.model();
            assert_eq!(Service::of(m.livery), Some(s));
            let (far, close) = (vehicle_mesh(&m), vehicle_mesh_near(&m, &pal, NearDetail::Close));
            for v in [&far, &close] {
                let (lo, hi) = v.body.positions.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0])));
                let half = drawn_length(&m) * 0.5;
                assert!((hi - half).abs() < 0.25 && (lo + half).abs() < 0.25, "{s:?}: drawn from {lo} to {hi} m, {} m long", half * 2.0);
            }
        }
        // A tow truck's flash like them.
        let tow = |body| VehicleModel { body, class: VehicleClass::Mid, livery: Livery::Utility, wear: 1, paint: 3, ..VehicleModel::default() };
        for m in Service::ALL.map(Service::model).into_iter().chain([tow(BodyType::TowTruck), tow(BodyType::HeavyTow)]) {
            for v in [vehicle_mesh(&m), vehicle_mesh_near(&m, &pal, NearDetail::Near), vehicle_mesh_near(&m, &pal, NearDetail::Close)] {
                assert_eq!(v.switched.len(), 2, "{:?} {:?}", m.body, m.livery);
                for (half, side) in v.switched.iter().zip([-1.0f32, 1.0]) {
                    assert!(!half.is_empty(), "{:?}", m.body);
                    for t in half.indices.chunks(3) {
                        let c = t.iter().map(|&i| Vec3::from(half.positions[i as usize])).sum::<Vec3>() / 3.0;
                        assert!(c.z * side > 0.0, "{:?}: a lamp of the other half at {c:?}", m.body);
                        let lens = v.body.positions.iter().map(|p| Vec3::from(*p).distance(c)).fold(f32::MAX, f32::min);
                        assert!(lens < 0.45, "{:?}: a lamp in the air at {c:?}, {lens} m from the body", m.body);
                    }
                }
                // Dark until the renderer switches them on.
                let bar = v.switched.iter().flat_map(|h| h.positions.iter()).map(|p| p[1]).fold(0.0, f32::max);
                assert!(v.lights.positions.iter().all(|p| p[1] < bar - 0.09), "{:?}: a lamp on the roof is always on", m.body);
            }
        }
        // The police car is black and white.
        let v = vehicle_mesh_near(&Service::Police.model(), &pal, NearDetail::Close);
        let paint = |f: &dyn Fn(&[f32; 4]) -> bool| v.body.uvs.iter().zip(&v.body.colors).filter(|(uv, c)| uv[0].round() as u8 == kind::PAINT && f(c)).count();
        assert!(paint(&|c| c[0] > 0.6 && c[1] > 0.6) > 500 && paint(&|c| c[0] < 0.06 && c[1] < 0.06) > 500);
    }

    /// [r45-cars] Every license plate can be read: nothing of the vehicle (a
    /// lip, a bumper, a hitch) stands before any part of it up to a hand's
    /// width off.
    #[test]
    fn nothing_covers_a_number_plate() {
        let pal = Palette::default();
        let mut plates = 0;
        for body in BodyType::ALL {
            for paint in 0..4u8 {
                let m = VehicleModel { body, paint, class: [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive][paint as usize % 3], ..VehicleModel::default() };
                let v = vehicle_mesh_near(&m, &pal, NearDetail::Close);
                let b = &v.body;
                let at = |i: u32| Vec3::from(b.positions[i as usize]);
                let is_plate = |i: u32| b.uvs[i as usize][0].round() as u8 == kind::PLATE;
                let (faces, rest): (Vec<_>, Vec<_>) = b.indices.chunks(3).partition(|t| is_plate(t[0]));
                for f in faces {
                    plates += 1;
                    let [a, d, e] = [at(f[0]), at(f[1]), at(f[2])];
                    let out = Vec3::from(b.normals[f[0] as usize]);
                    let near = (a + d + e) / 3.0;
                    // (Nor does the one at the back cover the maker's badge.)
                    let hidden = rest.iter().filter(|t| out.x < 0.0 && b.uvs[t[0] as usize][0].round() as u8 == kind::CHROME).find(|t| {
                        let c = (at(t[0]) + at(t[1]) + at(t[2])) / 3.0;
                        let (h, foot) = ((c - a).dot(out), c - out * (c - a).dot(out));
                        h > -0.05 && ray_hits(foot + out * 0.5, -out, &[a, d, e]).is_some()
                    });
                    assert!(hidden.is_none(), "{body:?} in paint {paint}: chrome behind its plate at {:?}", hidden.map(|t| at(t[0])));
                    let before: Vec<[Vec3; 3]> = rest.iter().map(|t| [at(t[0]), at(t[1]), at(t[2])]).filter(|t| t.iter().any(|p| p.distance(near) < 0.6 && (*p - a).dot(out) > 0.002)).collect();
                    for k in 0..15 {
                        let (u, w) = ((k % 5) as f32 * 0.24 + 0.02, (k / 5) as f32 * 0.24 + 0.02);
                        let (u, w) = if u + w > 1.0 { (1.0 - u, 1.0 - w) } else { (u, w) };
                        let p = a + (d - a) * u + (e - a) * w;
                        let covered = before.iter().any(|t| ray_hits(p + out * 0.001, out, t).is_some_and(|h| h < 0.10));
                        assert!(!covered, "{body:?} in paint {paint}: something stands before its plate at {p:?}");
                    }
                }
            }
        }
        assert!(plates > 150, "{plates}");
    }

    /// [r45-cars] No panel's outline crosses itself (its metal would come
    /// out torn), and the cells of every panel add up to its outline.
    #[test]
    fn no_panels_outline_crosses_itself() {
        let pal = Palette::default();
        let mut torn: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
        for body in BodyType::ALL {
            for k in 0..8u8 {
                let m = VehicleModel { body, paint: k, class: [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive][k as usize % 3], tuned: k == 5, ..VehicleModel::default() };
                for d in NearDetail::ALL {
                    skin::crossed::FOUND.take();
                    vehicle_mesh_near(&m, &pal, d);
                    for f in skin::crossed::FOUND.take() {
                        let at = f.split(' ').next().unwrap_or("").to_string();
                        torn.entry(format!("{at} {body:?} {d:?}")).or_insert(format!("paint {k}: {f}"));
                    }
                }
            }
        }
        assert!(torn.is_empty(), "{torn:#?}");
    }

    /// The triangles of a mesh set down at `at`.
    fn triangles(m: &MeshData, at: Vec3) -> Vec<[Vec3; 3]> {
        m.indices.chunks(3).map(|t| [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]) + at)).collect()
    }

    /// The nearest triangle that shows its face along `d` from `o`: how far
    /// off it is, and which.
    fn first_seen(o: Vec3, d: Vec3, all: &[[Vec3; 3]]) -> Option<(f32, usize)> {
        all.iter().enumerate().filter(|(_, t)| (t[1] - t[0]).cross(t[2] - t[0]).dot(d) < 0.0).filter_map(|(k, t)| Some((ray_hits(o, d, t)?, k))).min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// What whoever looks along `dir` (an axis) sees of a model: the color of
    /// what is foremost in cells of 5 cm, and whether it is a lamp. (Glass and
    /// bare metal look darker than their color says, against paint.)
    fn seen_along(v: &VehicleMesh, dir: Vec3) -> std::collections::HashMap<(i32, i32), (f32, Vec3, bool)> {
        const CELL: f32 = 0.05;
        let (u, w) = if dir.x != 0.0 { (Vec3::Z, Vec3::Y) } else if dir.z != 0.0 { (Vec3::X, Vec3::Y) } else { (Vec3::X, Vec3::Z) };
        let mut seen: std::collections::HashMap<(i32, i32), (f32, Vec3, bool)> = Default::default();
        for (m, lamp) in [(&v.body, false), (&v.lights, true)] {
            for t in m.indices.chunks_exact(3) {
                let p = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
                let q = p.map(|p| Vec2::new(p.dot(u), p.dot(w)) / CELL);
                let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
                // (Only what faces the eye is drawn.)
                if area.abs() < 1e-6 || (p[1] - p[0]).cross(p[2] - p[0]).dot(dir) > 0.0 {
                    continue;
                }
                let c = m.colors[t[0] as usize];
                let c = Vec3::new(c[0], c[1], c[2]).min(Vec3::ONE);
                let c = match (lamp, m.uvs.get(t[0] as usize).map_or(0, |uv| (uv[0] + 0.5) as u8)) {
                    (true, _) => c,
                    (_, kind::GLASS) => Vec3::splat(0.03),
                    (_, kind::ALLOY | kind::CHROME) => c * 0.5,
                    _ => c,
                };
                let (lo, hi) = (q[0].min(q[1]).min(q[2]).floor().as_ivec2(), q[0].max(q[1]).max(q[2]).ceil().as_ivec2());
                for i in lo.x..=hi.x {
                    for j in lo.y..=hi.y {
                        let at = Vec2::new(i as f32 + 0.5, j as f32 + 0.5);
                        let k = [(q[1], q[2]), (q[2], q[0]), (q[0], q[1])].map(|(a, b)| (b - a).perp_dot(at - a) / area);
                        if k.iter().any(|k| *k < 0.0) {
                            continue;
                        }
                        let deep = (p[0] * k[0] + p[1] * k[1] + p[2] * k[2]).dot(dir);
                        let was = seen.entry((i, j)).or_insert((f32::MAX, c, lamp));
                        if deep < was.0 {
                            *was = (deep, c, lamp);
                        }
                    }
                }
            }
        }
        seen
    }

    /// [r45-polish] Where the near model takes over nothing jumps: from every
    /// side a truck, a bus or an emergency vehicle far off has its doors,
    /// shutters, windows, decks and loads in the colors they have near, in
    /// three of four fields of 40 cm. (An ambulance on a highway was a white
    /// box with a red stripe, a fire engine's shutters were white, a bus had
    /// glass all around and neither headlamps nor tail lamps.)
    #[test]
    fn a_vehicle_far_off_looks_like_the_near_one() {
        let pal = Palette::default();
        let trucks = [BodyType::DeliveryVan, BodyType::BoxVan, BodyType::PanelTruck, BodyType::Semi, BodyType::GarbageTruck, BodyType::BubbleBus, BodyType::ArticulatedBus, BodyType::TowTruck, BodyType::HeavyTow, BodyType::Flatbed, BodyType::Mixer, BodyType::Tipper, BodyType::Curtainsider];
        let plain = trucks.map(|body| VehicleModel { body, paint: 6, ..Default::default() });
        let units = [(BodyType::BoxVan, Livery::Ambulance), (BodyType::PanelTruck, Livery::Fire), (BodyType::Flatbed, Livery::Construction), (BodyType::Tipper, Livery::Construction), (BodyType::GarbageTruck, Livery::Utility), (BodyType::BoxVan, Livery::Grocery), (BodyType::Curtainsider, Livery::Military), (BodyType::BubbleBus, Livery::Transit)].map(|(body, livery)| VehicleModel { body, livery, ..Default::default() });
        let mut wrong = Vec::new();
        for m in plain.into_iter().chain(units) {
            let (far, mut near) = (vehicle_mesh(&m), vehicle_mesh_near(&m, &pal, NearDetail::Near));
            near.body = near.body_with_wheels();
            for (side, dir) in [("back", Vec3::X), ("front", -Vec3::X), ("right", -Vec3::Z), ("left", Vec3::Z), ("top", -Vec3::Y)] {
                let (a, b) = (seen_along(&far, dir), seen_along(&near, dir));
                // Fields of 40 cm, over the wheels, lamps apart.
                let mut fields: std::collections::BTreeMap<(i32, i32), (f32, Vec3, Vec3)> = Default::default();
                for (at, (_, c, _)) in a.iter().filter(|(_, s)| !s.2) {
                    if let Some((_, d, _)) = b.get(at).filter(|s| !s.2 && (dir.y != 0.0 || at.1 >= 20)) {
                        let f = fields.entry((at.0.div_euclid(8), at.1.div_euclid(8))).or_default();
                        *f = (f.0 + 1.0, f.1 + *c, f.2 + *d);
                    }
                }
                let off: Vec<((i32, i32), f32, Vec3, Vec3)> = fields.iter().filter(|(_, f)| f.0 >= 32.0).map(|(at, (n, c, d))| (*at, (*c / *n - *d / *n).abs().max_element(), *c / *n, *d / *n)).collect();
                let bad: Vec<_> = off.iter().filter(|o| o.1 > 0.16).collect();
                let share = bad.len() as f32 / off.len().max(1) as f32;
                println!("{:?} {:?} {side}: {} of {} fields differ", m.body, m.livery, bad.len(), off.len());
                if share > 0.25 {
                    let worst = bad.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                    wrong.push(format!("{:?} {:?} from the {side}: {} of {} fields differ, the most at {:?}: {} far off, {} near", m.body, m.livery, bad.len(), off.len(), worst.0, worst.2, worst.3));
                }
                // Its lamps are before the body, and nothing else shines.
                let lit = |s: &std::collections::HashMap<(i32, i32), (f32, Vec3, bool)>, f: fn(Vec3) -> bool| s.values().filter(|(_, c, lamp)| *lamp && f(*c)).count() as f32 * 0.0025;
                let area = match side {
                    "front" => lit(&a, |c| c.min_element() > 0.8),
                    "back" => lit(&a, |c| c.x > 0.8 && c.y < 0.3),
                    _ => continue,
                };
                if area < 0.03 {
                    wrong.push(format!("{:?} {:?}: {area} m\u{b2} of lamps seen from the {side}", m.body, m.livery));
                }
            }
            let dull = far.lights.colors.iter().filter(|c| c[0].max(c[1]).max(c[2]) < 0.4).count();
            if dull > 0 {
                wrong.push(format!("{:?} {:?}: {dull} corners of paint among its lamps", m.body, m.livery));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// [r45-cars] Nothing of a vehicle that can be seen from the sidewalk
    /// stands in its wheels, neither straight ahead nor turned as far as they
    /// are drawn: no fender, no frame, no locker of a trailer. (What lies
    /// hidden behind the wheel wells, a cabin's floor and linings, may.)
    #[test]
    fn nothing_stands_in_a_wheel() {
        // `nd_app::render::vehicle_pose::LOCK`.
        const LOCK: f32 = 0.5;
        let pal = Palette::default();
        let mut hits: std::collections::BTreeMap<String, (usize, Vec3, Vec3)> = std::collections::BTreeMap::new();
        let mut wheels = 0;
        let looks: Vec<Vec3> = [-1.2f32, -0.8, -0.4, 0.0, 0.4, 0.8, 1.2].into_iter().flat_map(|yaw| [0.03f32, 0.25, 0.5].map(|up| Vec3::new(yaw.sin() * up.cos(), up.sin(), yaw.cos() * up.cos()))).collect();
        let plain = BodyType::ALL.into_iter().filter(|b| !b.flies()).map(|body| VehicleModel { body, ..VehicleModel::default() });
        let units = [(BodyType::BoxVan, Livery::Ambulance), (BodyType::PanelTruck, Livery::Fire), (BodyType::Sedan, Livery::Police)].map(|(body, livery)| VehicleModel { body, livery, ..VehicleModel::default() });
        let rigs = [nd_sim::vehicle::CHASSIS_20, nd_sim::vehicle::CHASSIS_40].map(|boxed| VehicleModel { body: BodyType::Semi, boxed, ..VehicleModel::default() });
        for m in plain.chain(units).chain(rigs) {
            for d in [NearDetail::Near, NearDetail::Close] {
                let v = vehicle_mesh_near(&m, &pal, d);
                let all = triangles(&v.body, Vec3::ZERO);
                for w in v.wheels.iter().filter(|w| w.centre.z.abs() > 0.3) {
                    wheels += 1;
                    let (c, r, side) = (w.centre, w.radius, w.centre.z.signum());
                    let z = v.wheel_meshes[w.mesh].positions.iter().map(|p| p[2] * side).fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(z), b.max(z)));
                    let near: Vec<&[Vec3; 3]> = all.iter().filter(|t| t.iter().any(|p| (p.x - c.x).abs() < r + 1.6 && p.z * side > 0.0)).collect();
                    for turn in if w.steer { vec![-LOCK, 0.0, LOCK] } else { vec![0.0] } {
                        let to = glam::Quat::from_rotation_y(turn);
                        let mut seen: Vec<[Vec3; 3]> = near.iter().map(|t| **t).collect();
                        seen.extend(triangles(&v.wheel_meshes[w.mesh], Vec3::ZERO).into_iter().map(|t| t.map(|p| to * p + c)));
                        for t in near.iter().filter(|t| t.iter().any(|p| p.distance(c) < r + 0.6)) {
                            let out = (t[1] - t[0]).cross(t[2] - t[0]);
                            let n = (t[0].distance(t[1]).max(t[1].distance(t[2])).max(t[2].distance(t[0])) / 0.025).ceil().max(1.0) as usize;
                            let hit = (0..=n).flat_map(|i| (0..=n - i).map(move |j| (i as f32 / n as f32, j as f32 / n as f32))).map(|(u, k)| t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * k).find(|p| {
                                let p = to.inverse() * (*p - c);
                                let (rho, far) = (Vec2::new(p.x, p.y).length(), p.z * side);
                                // In the rubber, or out through the face of the rim.
                                let within = (rho < r - 0.012 && rho > r * 0.72 && far > z.0 + 0.02 && far < z.1 - 0.02) || (rho <= r * 0.72 && far > z.1 - 0.01 && far < z.1 + 0.2);
                                within
                            });
                            let Some(q) = hit else { continue };
                            let shows = looks.iter().map(|l| Vec3::new(l.x, l.y, l.z * side)).filter(|l| l.dot(out) > 0.0).any(|l| first_seen(q + l * 3.0, -l, &seen).is_none_or(|h| h.0 > 2.985));
                            if shows {
                                let e = hits.entry(format!("{:?} {:?} {} {d:?} wheel at {:.1} {:.1} turned {turn}", m.body, m.livery, m.boxed, c.x, c.z)).or_insert((0, q, q));
                                *e = (e.0 + 1, e.1.min(q), e.2.max(q));
                            }
                        }
                    }
                }
            }
        }
        assert!(wheels > 200, "{wheels}");
        assert!(hits.is_empty(), "stands in a wheel: {hits:#.2?}");
    }

    /// [r45-cars] Nothing hangs before a wheel: whoever looks at it square
    /// from the side sees the tire and the rim, in every class and with every
    /// front and tail a car comes with. (A strip of an expensive coupe's
    /// fender hung over its front wheel, and no other test looked at one.)
    #[test]
    fn nothing_hangs_before_a_wheel() {
        use BodyType::*;
        let pal = Palette::default();
        let mut hung: std::collections::BTreeMap<String, (usize, Vec3, Vec3)> = std::collections::BTreeMap::new();
        let mut looks = 0;
        for body in BodyType::ALL.into_iter().filter(|b| !b.flies()) {
            let paints = if matches!(body, Hatchback | Sedan | Coupe | Suv | Pickup) { 8 } else { 2 };
            for (class, paint) in [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive].into_iter().flat_map(|c| (0..paints).map(move |p| (c, p))) {
                for d in [NearDetail::Near, NearDetail::Close] {
                    let v = vehicle_mesh_near(&VehicleModel { body, class, paint, ..VehicleModel::default() }, &pal, d);
                    let all = triangles(&v.body, Vec3::ZERO);
                    for w in v.wheels.iter().filter(|w| w.centre.z.abs() > 0.3) {
                        let (c, r, side) = (w.centre, w.radius, w.centre.z.signum());
                        let face = v.wheel_meshes[w.mesh].positions.iter().map(|p| (c.z + p[2]) * side).fold(f32::MIN, f32::max);
                        let near: Vec<[Vec3; 3]> = all.iter().filter(|t| t.iter().any(|p| p.z * side > face - 0.02) && t.iter().any(|p| (p.x - c.x).abs() < r + 0.4)).copied().collect();
                        for (turn, out) in (0..16).flat_map(|k| [0.35f32, 0.6, 0.85].map(|q| (k as f32 * std::f32::consts::TAU / 16.0, q * r))) {
                            looks += 1;
                            let at = Vec3::new(c.x + turn.cos() * out, c.y + turn.sin() * out, face * side);
                            let Some((h, _)) = first_seen(at + Vec3::Z * side * 2.0, -Vec3::Z * side, &near).filter(|h| h.0 < 2.0) else { continue };
                            let q = at + Vec3::Z * side * (2.0 - h);
                            let e = hung.entry(format!("{body:?} {class:?} {d:?} wheel at {:.1} {:.1}, from paint {paint}", c.x, c.z)).or_insert((0, q, q));
                            *e = (e.0 + 1, e.1.min(q), e.2.max(q));
                        }
                    }
                }
            }
        }
        assert!(looks > 20_000, "{looks}");
        assert!(hung.is_empty(), "hangs before a wheel: {hung:#.2?}");
    }

    /// [r45-cars] Nobody sees the street through a vehicle beside its
    /// wheels, nor its seats: a look into an arch from the sidewalk, past the
    /// wheel, ends in the wheel well, and one at the tread ends on the tire.
    /// (The rear wheels of a box truck stand under an open frame.)
    #[test]
    fn nobody_sees_through_a_wheel_arch() {
        use BodyType::*;
        let pal = Palette::default();
        let mut open: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
        let mut looks = 0;
        let turned = |yaw: f32, down: f32| Vec3::new(yaw.sin() * down.cos(), -down.sin(), -yaw.cos() * down.cos());
        for (body, livery) in [Hatchback, Sedan, Coupe, Suv, Pickup, CyberTruck, BoxVan, DeliveryVan, FoodTruck, BubbleBus, ArticulatedBus, PanelTruck, GarbageTruck, Semi].map(|b| (b, Livery::None)).into_iter().chain([(BoxVan, Livery::Ambulance), (PanelTruck, Livery::Fire)]) {
            let framed = livery == Livery::None && matches!(body, BoxVan | PanelTruck | GarbageTruck | Semi);
            for d in [NearDetail::Near, NearDetail::Close] {
                let v = vehicle_mesh_near(&VehicleModel { body, livery, ..VehicleModel::default() }, &pal, d);
                let cabin = |i: u32| matches!(v.body.uvs[i as usize][0].round() as u8, kind::LEATHER | kind::FABRIC);
                let mut all: Vec<([Vec3; 3], bool)> = triangles(&v.body, Vec3::ZERO).into_iter().zip(v.body.indices.chunks(3).map(|t| cabin(t[0]))).collect();
                for w in &v.wheels {
                    all.extend(triangles(&v.wheel_meshes[w.mesh], w.centre).into_iter().map(|t| (t, false)));
                }
                for w in v.wheels.iter().filter(|w| w.centre.z > 0.0 && (w.steer || !framed)) {
                    let (c, r) = (w.centre, w.radius);
                    let tire = triangles(&v.wheel_meshes[w.mesh], c);
                    let near: Vec<&([Vec3; 3], bool)> = all.iter().filter(|t| t.0.iter().any(|p| (p.x - c.x).abs() < r + 1.0 && p.z > -0.1)).collect();
                    let shown: Vec<[Vec3; 3]> = near.iter().map(|t| t.0).collect();
                    let face = tire.iter().flatten().map(|p| p.z).fold(0.0f32, f32::max);
                    for i in 0..=10 {
                        let a = (30.0 + 12.0 * i as f32).to_radians();
                        // Up to the metal at the edge of the opening.
                        let spoke: Vec<Vec3> = (0..12).map(|k| c + Vec3::new(a.cos(), a.sin(), 0.0) * (r + 0.015 + 0.03 * k as f32) + Vec3::Z * (face - c.z)).collect();
                        let Some(edge) = spoke.iter().position(|p| first_seen(*p + Vec3::Z, -Vec3::Z, &shown).is_some_and(|h| h.0 < 1.06)) else { continue };
                        for p in &spoke[..edge] {
                            for (yaw, down) in [(-0.9f32, 0.15f32), (-0.5, 0.1), (0.0, 0.05), (0.5, 0.1), (0.9, 0.15), (-0.7, 0.4), (0.0, 0.35), (0.7, 0.4)] {
                                let dir = turned(yaw, down);
                                // (Not down onto the road under it.)
                                if p.y - 0.5 * down.tan() / yaw.cos() < 0.42 {
                                    continue;
                                }
                                looks += 1;
                                let what = match first_seen(*p - dir * 3.0, dir, &shown) {
                                    None => "the street",
                                    Some((_, k)) if near[k].1 => "the cabin",
                                    _ => continue,
                                };
                                open.entry(format!("{body:?} {livery:?} {d:?} arch at {:.1}", c.x)).or_default().push(format!("{what} at {:.2} {:.2} yaw {yaw} down {down}", p.x - c.x, p.y));
                            }
                        }
                    }
                    // Across the tread, from ahead and from the sidewalk.
                    let wide = tire.iter().flatten().filter(|p| Vec2::new(p.x - c.x, p.y - c.y).length() > r * 0.93).map(|p| (p.z - c.z).abs()).fold(0.0f32, f32::max);
                    for i in 0..24 {
                        // (Off the inner edge: a coarse tire's sides are flat.)
                        let z = (i as f32 / 11.5 - 1.0) * wide * 0.76;
                        if d == NearDetail::Near && z < -0.5 * wide {
                            continue;
                        }
                        for up in [-0.7f32, -0.3, 0.0, 0.3] {
                            for yaw in [0.0f32, 0.2, 0.5, 0.9, 1.2] {
                                let dir = Vec3::new(-yaw.cos(), 0.0, -yaw.sin());
                                let p = c + Vec3::new(up.cos() * r, up.sin() * r, z);
                                looks += 1;
                                if first_seen(p - dir * 2.0, dir, &tire).is_none() {
                                    open.entry(format!("{body:?} {livery:?} {d:?} tread at {:.1}", c.x)).or_default().push(format!("{z:.3} of {wide:.3} up {up} yaw {yaw}"));
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(looks > 20_000, "{looks}");
        assert!(open.is_empty(), "seen through: {open:#?}");
    }

    /// How far along `d` from `o` a ray meets a triangle.
    fn ray_hits(o: Vec3, d: Vec3, t: &[Vec3; 3]) -> Option<f32> {
        let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
        let p = d.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-12 {
            return None;
        }
        let s = o - t[0];
        let u = s.dot(p) / det;
        let q = s.cross(e1);
        let v = d.dot(q) / det;
        let h = e2.dot(q) / det;
        (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && h > 0.0).then_some(h)
    }

    /// What a passer-by sees through the windows of a vehicle: every triangle
    /// drawn into a small depth buffer from `eye` toward `to`. Gives the
    /// points where nothing hides the inner side of the metal (`skin`, not
    /// drawn from there) or the road between the wheels, the points where a
    /// part of the cabin (not `skin`) stands before the metal with no window
    /// in front of it, both 1.5 cm wide and more (a picture's point is
    /// 5 mm), and how many points look through a window.
    fn holes_seen(eye: Vec3, to: Vec3, body: &[([Vec3; 3], bool)], panes: &[[Vec3; 3]], under: Vec2) -> ([Vec<Vec3>; 2], usize) {
        const W: usize = 480;
        const H: usize = 270;
        let ahead = (to - eye).normalize();
        let right = ahead.cross(Vec3::Y).normalize();
        let up = right.cross(ahead);
        let scale = eye.distance(to) / 0.005;
        // Nearness (1 / depth) of a triangle at each point it covers.
        let fill = |t: &[Vec3; 3], put: &mut dyn FnMut(usize, f32)| {
            let q = t.map(|p| {
                let d = p - eye;
                let z = d.dot(ahead);
                (Vec2::new(d.dot(right) / z * scale + W as f32 * 0.5, d.dot(up) / z * scale + H as f32 * 0.5), 1.0 / z)
            });
            let area = (q[1].0 - q[0].0).perp_dot(q[2].0 - q[0].0);
            let (lo, hi) = (q[0].0.min(q[1].0).min(q[2].0), q[0].0.max(q[1].0).max(q[2].0));
            if area.abs() < 1e-6 || hi.x < 0.0 || hi.y < 0.0 {
                return;
            }
            for y in (lo.y.max(0.0) as usize)..=(hi.y.min(H as f32 - 1.0).max(0.0) as usize) {
                for x in (lo.x.max(0.0) as usize)..=(hi.x.min(W as f32 - 1.0).max(0.0) as usize) {
                    let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let w = [0, 1, 2].map(|k| (q[(k + 1) % 3].0 - p).perp_dot(q[(k + 2) % 3].0 - p) / area);
                    if w.iter().all(|w| *w >= 0.0) {
                        put(y * W + x, w[0] * q[0].1 + w[1] * q[1].1 + w[2] * q[2].1);
                    }
                }
            }
        };
        // One that runs on behind the eye is cut off in front of it.
        let draw = |t: &[Vec3; 3], put: &mut dyn FnMut(usize, f32)| {
            let deep = t.map(|p| (p - eye).dot(ahead) - 0.05);
            if deep.iter().all(|d| *d >= 0.0) {
                fill(t, put);
            } else if deep.iter().any(|d| *d > 0.0) {
                let mut ring: Vec<Vec3> = Vec::with_capacity(4);
                for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                    if deep[i] >= 0.0 {
                        ring.push(t[i]);
                    }
                    if (deep[i] >= 0.0) != (deep[j] >= 0.0) {
                        ring.push(t[i].lerp(t[j], deep[i] / (deep[i] - deep[j])));
                    }
                }
                (2..ring.len()).for_each(|k| fill(&[ring[0], ring[k - 1], ring[k]], put));
            }
        };
        let faces = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).dot(eye - t[0]) > 0.0;
        let (mut pane, mut front, mut back) = (vec![0.0f32; W * H], vec![0.0f32; W * H], vec![0.0f32; W * H]);
        let mut cabin = vec![false; W * H];
        for t in panes.iter().filter(|t| faces(t)) {
            draw(t, &mut |i, z| pane[i] = pane[i].max(z));
        }
        for (t, skin) in body {
            if faces(t) {
                draw(t, &mut |i, z| if z > front[i] { (front[i], cabin[i]) = (z, !skin) });
            } else if *skin {
                draw(t, &mut |i, z| if z < pane[i] * 0.99 { back[i] = back[i].max(z) });
            }
        }
        let dir = |i: usize| ahead + right * (((i % W) as f32 + 0.5 - W as f32 * 0.5) / scale) + up * (((i / W) as f32 + 0.5 - H as f32 * 0.5) / scale);
        let mut through = 0;
        let open: Vec<Option<Vec3>> = (0..W * H)
            .map(|i| {
                if pane[i] <= front[i] {
                    return None;
                }
                through += 1;
                let d = dir(i);
                if front[i] > 0.0 {
                    return None;
                }
                if back[i] > 0.0 {
                    return Some(eye + d / back[i]);
                }
                let road = eye + d * (eye.y / -d.y);
                (d.y < 0.0 && road.x.abs() < under.x && road.z.abs() < under.y).then_some(road)
            })
            .collect();
        let out: Vec<Option<Vec3>> = (0..W * H).map(|i| (cabin[i] && pane[i] == 0.0).then(|| eye + dir(i) / front[i])).collect();
        let wide = |seen: &[Option<Vec3>]| -> Vec<Vec3> {
            let all = |i: usize| i % W > 0 && i % W < W - 1 && i / W > 0 && i / W < H - 1 && [i - W - 1, i - W, i - W + 1, i - 1, i + 1, i + W - 1, i + W, i + W + 1].iter().all(|&k| seen[k].is_some());
            (0..W * H).filter_map(|i| seen[i].filter(|_| all(i))).collect()
        };
        ([wide(&open), wide(&out)], through)
    }

    /// [r45-cars] Welded ([`MeshData::weld`]), a truck has half the corners,
    /// and every triangle is what it was, corner for corner.
    #[test]
    fn a_welded_truck_has_half_the_corners_and_the_same_triangles() {
        let m = VehicleModel { body: BodyType::PanelTruck, ..Default::default() };
        for d in NearDetail::ALL {
            let old = vehicle_mesh_near(&m, &Palette::default(), d).body_with_wheels();
            let mut new = old.clone();
            new.weld();
            assert!(new.positions.len() * 10 < old.positions.len() * 6, "{d:?}: {} of {} corners", new.positions.len(), old.positions.len());
            assert_eq!(new.indices.len(), old.indices.len());
            let corner = |m: &MeshData, i: u32| {
                let i = i as usize;
                (m.positions[i], m.normals[i], m.colors[i], m.uvs[i], m.aux.get(i).copied().unwrap_or_default())
            };
            assert!(old.indices.iter().zip(&new.indices).all(|(&a, &b)| corner(&old, a) == corner(&new, b)), "{d:?}");
        }
    }

    /// [r45-cars] In the sun's shadow maps a light body stands in for the
    /// closest model ([`shade_of`]). With a fraction of the triangles it
    /// holds the sun off where the model itself would: it lays no shadow on
    /// sunlit paint, the sun shines into the cabin through every window it
    /// shines through, and what the car shades is in the shade.
    #[test]
    fn a_light_body_throws_the_shadow_of_the_closest_model() {
        let pal = Palette::default();
        // (What the shadow maps forgive: the light's depth bias and a texel.)
        const SLACK: f32 = 0.03;
        // Places looked at, and those the stand-in gets wrong.
        let (mut paint, mut cabin, mut shaded) = ([0, 0], [0, 0], [0, 0]);
        for body in BodyType::ALL.into_iter().filter(|&b| crewed(b)) {
            // (A bike without its rider, who throws their own shadow.)
            let m = VehicleModel { body, boxed: u8::from(body.two_wheeler()), ..Default::default() };
            let [near, close] = NearDetail::ALL.map(|d| vehicle_mesh_near(&m, &pal, d).body_with_wheels());
            let shade = shade_of(&near);
            assert!(shade.indices.len() * 2 < close.indices.len(), "{body:?}: {} of {} triangles", shade.indices.len() / 3, close.indices.len() / 3);
            let (own, light) = (triangles(&close, Vec3::ZERO), triangles(&shade, Vec3::ZERO));
            let dark = |o: Vec3, d: Vec3, ts: &[[Vec3; 3]]| ts.iter().any(|t| ray_hits(o, d, t).is_some_and(|x| x > SLACK));
            for sun in [Vec3::new(0.7, 0.5, 0.5), Vec3::new(-0.6, 0.6, -0.5)].map(Vec3::normalize) {
                for i in (0..close.positions.len()).step_by(close.positions.len() / 300) {
                    let n = Vec3::from(close.normals[i]);
                    if n.dot(sun) < 0.1 {
                        continue;
                    }
                    let o = Vec3::from(close.positions[i]) + n * 0.002;
                    let now = dark(o, sun, &light);
                    let (list, right) = match (dark(o, sun, &own), close.uvs[i][0].round() as u8) {
                        (true, _) => (&mut shaded, now),
                        (false, kind::PAINT) => (&mut paint, !now),
                        (false, kind::FABRIC | kind::LEATHER) => (&mut cabin, !now),
                        _ => continue,
                    };
                    list[0] += 1;
                    list[1] += !right as usize;
                }
            }
        }
        let found = format!("sunlit paint {paint:?}, sunlit cabin {cabin:?}, in the shade {shaded:?}");
        assert!(paint[0] > 1000 && cabin[0] > 30 && shaded[0] > 1000, "{found}");
        // (Of what the car shades, a seat's shadow on the next one is not
        // thrown: nobody sees it from the street.)
        assert!(paint[1] * 200 <= paint[0] && cabin[1] * 10 <= cabin[0] && shaded[1] * 5 <= shaded[0], "{found}");
    }

    /// [r45-cars] A cabin is closed: whoever looks in through a window, from
    /// the sidewalk or from above, sees a seat, a wall or the floor, or looks
    /// out again through another window, but never through the inner side of
    /// the metal (which is not drawn) at the street, nor at the road below.
    /// And nothing of it sticks out of the metal.
    #[test]
    fn a_cabin_is_closed_and_stays_inside() {
        let pal = Palette::default();
        let mut open: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        let mut looks = 0;
        let bikes = |b| matches!(b, BodyType::Motorcycle | BodyType::AkiraBike | BodyType::Scooter);
        let mut models: Vec<VehicleModel> = BodyType::ALL.into_iter().filter(|&b| crewed(b) && !bikes(b)).flat_map(|body| [VehicleClass::Cheap, VehicleClass::Expensive].map(|class| VehicleModel { body, class, ..Default::default() })).collect();
        models.extend(Service::ALL.map(Service::model));
        for m in models {
            let v = vehicle_mesh_near(&m, &pal, NearDetail::Close);
            let panes = triangles(&v.glass, Vec3::ZERO);
            let windows = panes.iter().zip(v.glass.indices.chunks(3)).filter(|(_, t)| v.glass.uvs[t[0] as usize][0].round() as u8 == kind::GLASS).flat_map(|(p, _)| p);
            let (lo, hi) = windows.fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            // (Linings and the parts of a cabin have an outer side nobody
            // is meant to see; what shuts the light out is the body's.)
            // (What lies in a pickup's bed is no part of it.)
            let shell = |i: u32| !matches!(v.body.uvs[i as usize][0].round() as u8, kind::FABRIC | kind::LEATHER) || v.body.positions[i as usize][0] < lo.x - 0.3;
            let body: Vec<([Vec3; 3], bool)> = triangles(&v.body, Vec3::ZERO).into_iter().zip(v.body.indices.chunks(3).map(|t| shell(t[0]))).collect();
            let under = Vec2::new(drawn_length(&m) * 0.5, hi.z - 0.1);
            let long = (hi.x - lo.x).min(6.0);
            for (x, up, side, off, aim) in [(0.1f32, 1.65f32, 1.0f32, 1.3f32, 0.35f32), (0.5, 1.65, -1.0, 1.5, 0.5), (0.95, 1.65, 1.0, 1.3, 0.6), (1.5, 1.65, -1.0, 1.2, 0.8), (1.4, 1.75, 1.0, 0.4, 0.7), (-0.5, 1.7, 1.0, 0.8, 0.3), (0.6, 3.6, -1.0, 1.4, 0.5), (1.4, 3.2, 1.0, 1.0, 0.7), (-0.4, 3.4, -1.0, 0.8, 0.3)] {
                let eye = Vec3::new(hi.x - long * (1.0 - x), up.max(hi.y * 0.72), side * (hi.z + off));
                let to = Vec3::new(hi.x - long * (1.0 - aim), (lo.y + hi.y) * 0.5, side * hi.z * 0.4);
                let (found, through) = holes_seen(eye, to, &body, &panes, under);
                looks += through;
                for (what, holes) in ["a hole in", "the cabin outside"].into_iter().zip(found) {
                    // (Two such points at a corner nobody will ever find.)
                    if holes.len() <= 2 {
                        continue;
                    }
                    let n = holes.len() as f32;
                    let mid = holes.iter().sum::<Vec3>() / n;
                    let at = holes.iter().copied().min_by(|a, b| a.distance(mid).total_cmp(&b.distance(mid))).unwrap();
                    let (a, b) = holes.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
                    open.entry(format!("{:?} {:?} {:?}", m.body, m.class, m.livery)).or_default().push(format!("{what} {:.2} % of the windows from {eye:.2} to {to:.2}: about {at:.2}, {a:.2} to {b:.2}", n * 100.0 / through as f32));
                }
            }
        }
        assert!(looks > 1_000_000, "{looks}");
        assert!(open.is_empty(), "{open:#?}");
    }

    /// [r45-cars] Rust eats into painted metal, and leaves a rim of the
    /// paint: under all of a patch lies a panel in that very paint (a patch
    /// half on a black sill was a painted disc there; on a door of another
    /// color, or over the gap beside it, just as odd).
    #[test]
    fn rust_lies_on_paint_of_its_own_color() {
        use super::near::kind;
        let pal = Palette::default();
        let mut off: std::collections::BTreeMap<String, (usize, usize)> = Default::default();
        let mut patches = 0;
        for body in BodyType::ALL {
            for paint in 0..4u8 {
                for class in [VehicleClass::Cheap, VehicleClass::Mid] {
                    let m = VehicleModel { class, body, wear: 2, paint, ..Default::default() };
                    let v = vehicle_mesh_near(&m, &pal, if paint % 2 == 0 { NearDetail::Close } else { NearDetail::Near });
                    let b = &v.body;
                    let is = |i: u32, k: u8| b.uvs[i as usize][0].round() as u8 == k;
                    let at = |i: u32| Vec3::from(b.positions[i as usize]);
                    let rust: Vec<u32> = (0..b.positions.len() as u32).filter(|&i| is(i, kind::RUST)).collect();
                    let skin: Vec<&[u32]> = b.indices.chunks(3).filter(|t| !is(t[0], kind::RUST)).collect();
                    for &i in &rust {
                        patches += 1;
                        let n = Vec3::from(b.normals[i as usize]);
                        let o = at(i) + n * 0.02;
                        let near: Option<(f32, u32)> = skin.iter().filter(|t| t.iter().any(|&i| at(i).x > o.x - 0.05) && t.iter().any(|&i| at(i).x < o.x + 0.05)).filter_map(|t| ray_hits(o, -n, &[at(t[0]), at(t[1]), at(t[2])]).map(|h| (h, t[0]))).min_by(|a, b| a.0.total_cmp(&b.0));
                        let (own, e) = (b.colors[i as usize], off.entry(format!("{body:?} {class:?} {paint}")).or_default());
                        e.1 += 1;
                        // (Or something drawn over the rust: a gap's line.)
                        let good = near.is_some_and(|(h, j)| h < 0.0205 || h < 0.035 && is(j, kind::PAINT) && (0..3).all(|k| (b.colors[j as usize][k] - own[k]).abs() < 1e-3));
                        e.0 += !good as usize;
                    }
                }
            }
        }
        assert!(patches > 2_000, "{patches}");
        off.retain(|_, e| e.0 > 0);
        assert!(off.is_empty(), "of each vehicle's rust, off its paint: {off:#?}");
    }

    /// A curtain-side box is cloth on both sides at every level. (In the
    /// paint's kind its canvas mirrored the sky like foil.)
    #[test]
    fn a_curtain_side_is_cloth() {
        let pal = Palette::default();
        for (body, least) in [(BodyType::Curtainsider, 8.0), (BodyType::Semi, 25.0)] {
            let m = VehicleModel { body, ..Default::default() };
            for d in [None, Some(NearDetail::Near), Some(NearDetail::Close)] {
                let v = d.map_or_else(|| vehicle_mesh(&m), |d| vehicle_mesh_near(&m, &pal, d));
                for side in [1.0f32, -1.0] {
                    let area: f32 = v
                        .body
                        .indices
                        .chunks(3)
                        .filter(|t| t.iter().all(|&i| (v.body.uvs[i as usize][0] + 0.5) as u8 == kind::FABRIC && v.body.normals[i as usize][2] * side > 0.8))
                        .map(|t| {
                            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(v.body.positions[i as usize]));
                            (b - a).cross(c - a).length() * 0.5
                        })
                        .sum();
                    assert!(area > least, "{body:?} {d:?}: {area} m\u{b2} of canvas on side {side}");
                }
            }
        }
    }

    /// [r45-cars] A cab's roof sign reads TAXI on both faces, lit or not, and
    /// is dark until the renderer switches it on.
    #[test]
    fn a_cabs_sign_reads_taxi_and_can_be_switched_on() {
        let pal = Palette::default();
        let cab = nd_sim::taxi::cab_model(3);
        let roof = vehicle_mesh(&VehicleModel { livery: Livery::None, ..cab }).body.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
        for d in [None, Some(NearDetail::Near), Some(NearDetail::Close)] {
            let v = d.map_or_else(|| vehicle_mesh(&cab), |d| vehicle_mesh_near(&cab, &pal, d));
            assert_eq!(v.switched.len(), 1, "{d:?}");
            assert!(v.lights.positions.iter().all(|p| p[1] < roof), "{d:?}: its sign is always on");
            // The shining one covers the dark one.
            let reach = |m: &MeshData, k: usize| m.positions.iter().filter(|p| p[1] > roof + 0.03).fold(0.0f32, |a, p| a.max(p[k].abs()));
            for k in [1, 2] {
                assert!(reach(&v.switched[0], k) > reach(&v.body, k), "{d:?}: {k}");
            }
            if d.is_none() {
                continue;
            }
            // Four letters on either face: runs of dark strokes with gaps.
            for (m, face) in [(&v.switched[0], 1.0f32), (&v.switched[0], -1.0), (&v.body, 1.0), (&v.body, -1.0)] {
                let ink = |i: usize| m.positions[i][1] > roof - 0.02 && m.normals[i][0] * face > 0.98 && (0.010..0.018).contains(&m.colors[i][0]);
                let tris = m.indices.chunks(3).map(|t| [0, 1, 2].map(|k| t[k] as usize)).filter(|t| t.iter().all(|&i| ink(i)));
                let mut runs: Vec<(f32, f32)> = tris.map(|t| t.iter().fold((f32::MAX, f32::MIN), |(a, b), &i| (a.min(m.positions[i][2]), b.max(m.positions[i][2])))).collect();
                runs.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut letters: Vec<(f32, f32)> = Vec::new();
                for r in runs {
                    match letters.last_mut() {
                        Some(l) if r.0 <= l.1 + 0.002 => l.1 = l.1.max(r.1),
                        _ => letters.push(r),
                    }
                }
                assert_eq!(letters.len(), 4, "{d:?} face {face}: {letters:?}");
                // The I is the narrow one: last as it is read.
                let narrow = (0..4).min_by(|&a, &b| (letters[a].1 - letters[a].0).total_cmp(&(letters[b].1 - letters[b].0))).unwrap();
                assert_eq!(narrow, if face > 0.0 { 0 } else { 3 }, "{d:?} face {face}: {letters:?}");
            }
        }
    }

    /// [r45-cars] An open food truck has a hole where its hatch is, a shut
    /// one its wall.
    #[test]
    fn a_food_trucks_hatch_opens_into_its_kitchen() {
        let pal = Palette::default();
        for (boxed, open) in [(0u8, false), (1, true)] {
            let m = VehicleModel { class: VehicleClass::Mid, body: BodyType::FoodTruck, livery: Livery::FoodTruck(1), boxed, ..Default::default() };
            let v = vehicle_mesh_near(&m, &pal, NearDetail::Close);
            let ((x0, x1), (y0, y1)) = kitchen::HATCH;
            for (kx, ky) in [(0.2, 0.7), (0.5, 0.6), (0.8, 0.7)] {
                let hit = first_hit(&v.body, Vec3::new(x0 + (x1 - x0) * kx, y0 + (y1 - y0) * ky, 1.6), -Vec3::Z).unwrap();
                assert_eq!(hit > 1.0, open, "open {open}: the wall {hit} m in at {kx} {ky}");
            }
        }
    }
}
