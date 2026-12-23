//! [r17-cars] The near level of detail for vehicles, and the paint and part
//! tags every vehicle mesh carries for the car paint shader.
//!
//! The far model (`vehicles.rs`) extrudes a side silhouette across the
//! width: flat sides, cheap, read from a distance. Near the camera a car is
//! drawn instead as a **loft**: a ring of cross-section points at each of a
//! few dozen stations along its length, joined into a smooth skin with
//! shared normals inside each smoothing group and crisp creases between
//! them (the shoulder line, the window sill, the cowl, the bumpers). The
//! ring gives the body tumblehome (the glass leans in over the shoulder),
//! a crowned roof and bonnet, a rounded nose and tail in plan, and wheel
//! arches cut by raising the lower rows over each axle, with flares. Glass,
//! pillars, bumpers and two-tone roofs are colours of whole cells; door
//! lines, stripes, rust and liveries are thin patches laid on the skin
//! (`Loft::side_quad`, `Loft::top_rect`), so they follow its curves.
//! Wheels are turned tyres with a rim, spokes or a hubcap and a brake disc.
//!
//! How much detail the near model carries is a step of a ladder
//! ([`NearDetail`]): more stations, more sides on the wheels, spokes, then
//! the small parts (wipers, handles, fins, exhausts, calipers). The
//! renderer picks the step; the frame-cost measurements that chose it are
//! in `todo.md` (r17-cars).
//!
//! Every vehicle mesh (far and near) is tagged per vertex for the paint
//! shader (`nd_app/src/render/car_paint.rs`): `uv.x` the kind of part
//! (paint, glass, tyre, chrome, black trim, alloy, rough, gloss black),
//! `uv.y` the paint finish (solid, gloss, metallic, pearl, matte wrap,
//! worn) plus a fraction for the dirt at that height, and the second UV set
//! a position on the body for the paint's flakes and the rain's beads.

use super::*;
use nd_sim::geom::smoothstep;

/// How much of a vehicle is built. The far model (`vehicles.rs`) is a third,
/// lighter one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NearDetail {
    /// From a few car lengths off to where the far model takes over: the
    /// same body in larger cells, its gaps dark lines, its glass opaque.
    Near,
    /// [r45-cars] Beside the camera: real gaps, lamps with something in
    /// them, clear glass over a cabin.
    Close,
}

impl NearDetail {
    pub const ALL: [NearDetail; 2] = [NearDetail::Near, NearDetail::Close];
    pub fn close(self) -> bool {
        self == NearDetail::Close
    }
    /// [r45-cars] Cell size of the coachwork (m).
    pub(super) fn cell(self) -> f32 {
        if self.close() { 0.115 } else { 0.38 }
    }
    /// Most triangles a variant may have.
    pub fn budget(self) -> usize {
        if self.close() { 52_000 } else { 7_000 }
    }
    /// [r18-detail] Most triangles a variant of `body` may have: the
    /// step's budget, half as much again for trucks and buses (their cabs,
    /// chassis, boxes and up to a dozen wheels).
    pub fn budget_for(self, body: BodyType) -> usize {
        if super::body_length(body) > 5.0 && !matches!(body, BodyType::Pickup | BodyType::CyberTruck) {
            self.budget() * 3 / 2
        } else {
            self.budget()
        }
    }
    pub(super) fn wheel_sides(self) -> usize {
        if self.close() { 40 } else { 18 }
    }
}

// ── part colours (each its own exact value: the tag pass matches them) ──────

/// Gloss black: floating-roof pillars, piano-black trim.
pub(super) const GLOSS_BLACK: [f32; 3] = [0.011, 0.011, 0.013];
/// A painted alloy wheel.
pub(super) const ALLOY: [f32; 3] = [0.52, 0.53, 0.56];
/// A dark alloy (tuned, sports).
pub(super) const DARK_ALLOY: [f32; 3] = [0.075, 0.075, 0.08];
/// Plastic hubcap / steel wheel grey.
pub(super) const STEEL: [f32; 3] = [0.30, 0.30, 0.31];
/// Number plates.
pub(super) const PLATE: [f32; 3] = [0.74, 0.74, 0.68];
/// Grilles and intakes.
pub(super) const GRILLE: [f32; 3] = [0.018, 0.018, 0.02];
/// The floor and the wheel wells.
pub(super) const UNDER: [f32; 3] = [0.02, 0.02, 0.021];
/// Mirror glass.
pub(super) const MIRROR: [f32; 3] = [0.35, 0.37, 0.40];
/// Brake discs.
pub(super) const DISC: [f32; 3] = [0.22, 0.21, 0.2];
/// [r45-cars] Window seals.
pub(super) const RUBBER: [f32; 3] = [0.016, 0.016, 0.017];

// ── kinds and finishes ──────────────────────────────────────────────────────

/// Kinds of part, `uv.x` of every body vertex.
pub mod kind {
    pub const PAINT: u8 = 0;
    pub const GLASS: u8 = 1;
    pub const TYRE: u8 = 2;
    pub const CHROME: u8 = 3;
    pub const TRIM: u8 = 4;
    pub const ALLOY: u8 = 5;
    pub const ROUGH: u8 = 6;
    pub const GLOSS_BLACK: u8 = 7;
    /// [r45-cars] Cloth and carpet; leather and soft plastic; a lamp's
    /// colored cover.
    pub const FABRIC: u8 = 8;
    pub const LEATHER: u8 = 9;
    pub const LENS: u8 = 10;
    /// A number plate: its color is the place on it (0 to 1 each way) and
    /// its style; the shader writes the car's number.
    pub const PLATE: u8 = 11;
    /// A patch of rust on paint: its color is the paint's, its light how
    /// deep in the patch a place lies; the shader eats it out from there.
    pub const RUST: u8 = 12;
}

/// Paint finishes, the whole part of `uv.y` on paint.
pub mod finish {
    pub const SOLID: u8 = 0;
    pub const GLOSS: u8 = 1;
    pub const METALLIC: u8 = 2;
    pub const PEARL: u8 = 3;
    pub const MATTE: u8 = 4;
    pub const WORN: u8 = 5;
}

fn same(a: [f32; 4], b: [f32; 3]) -> bool {
    (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5 && (a[2] - b[2]).abs() < 1e-5
}

/// The kind of part a vertex colour is.
pub fn part_kind(c: [f32; 4], pal: &Palette) -> u8 {
    if same(c, GLASS) || same(c, pal.car_glass) {
        kind::GLASS
    } else if same(c, TYRE) {
        kind::TYRE
    } else if same(c, CHROME) || same(c, MIRROR) {
        kind::CHROME
    } else if same(c, TRIM) || same(c, GRILLE) || same(c, UNDER) || same(c, mul(TRIM, 1.5)) || same(c, mul(TRIM, 1.6)) {
        kind::TRIM
    } else if same(c, ALLOY) || same(c, DARK_ALLOY) || same(c, STEEL) || same(c, [0.4, 0.4, 0.42]) || same(c, DISC) {
        kind::ALLOY
    } else if same(c, RUST) || same(c, PRIMER) || same(c, PLATE) {
        kind::ROUGH
    } else if same(c, GLOSS_BLACK) {
        kind::GLOSS_BLACK
    } else {
        kind::PAINT
    }
}

/// A stable number per variant for its paint choices.
pub(super) fn look_hash(m: &VehicleModel) -> u64 {
    let mut h = nd_sim::hash::Fnv::default();
    for v in [m.body as u64, m.class as u64, m.paint as u64, livery_code(m.livery), m.tuned as u64, 7_177] {
        h.word(v);
    }
    nd_sim::hash::step31(h.0)
}

/// The paint finish of a variant: worn beaters dull, fleets gloss, the
/// rest by class (cheap mostly solid, dearer cars metallic and pearl),
/// tuned cars matte wraps, pearl and metallic.
pub fn paint_finish(m: &VehicleModel) -> u8 {
    let h = look_hash(m) % 100;
    let car = matches!(m.body, BodyType::Hatchback | BodyType::Sedan | BodyType::Coupe | BodyType::Suv | BodyType::Pickup | BodyType::CyberTruck | BodyType::Motorcycle | BodyType::Scooter);
    if m.wear >= 2 && m.class == VehicleClass::Cheap {
        return finish::WORN;
    }
    if m.livery != Livery::None {
        return finish::GLOSS;
    }
    if !car {
        return if m.class == VehicleClass::Cheap || m.wear >= 2 { finish::SOLID } else { finish::GLOSS };
    }
    if m.tuned {
        return if h < 30 { finish::MATTE } else if h < 65 { finish::PEARL } else { finish::METALLIC };
    }
    match m.class {
        VehicleClass::Cheap => {
            if h < 30 {
                finish::GLOSS
            } else {
                finish::SOLID
            }
        }
        VehicleClass::Mid => {
            if h < 40 {
                finish::GLOSS
            } else if h < 85 {
                finish::METALLIC
            } else {
                finish::PEARL
            }
        }
        VehicleClass::Expensive => {
            if h < 20 {
                finish::GLOSS
            } else if h < 62 {
                finish::METALLIC
            } else {
                finish::PEARL
            }
        }
    }
}

/// How dirty a variant is overall (0..1): its wear, more on cheap cars.
pub fn dirt_of(m: &VehicleModel) -> f32 {
    let w: f32 = [0.08, 0.38, 0.75][m.wear.min(2) as usize];
    let c = match m.class {
        VehicleClass::Cheap => 0.12,
        VehicleClass::Mid => 0.04,
        VehicleClass::Expensive => 0.0,
    };
    (w + c).min(0.9)
}

/// Tag a body mesh for the paint shader: `uv` = (kind, finish + dirt
/// here), the second set a position on the body (flakes, beads). Dirt
/// gathers low down: full at the sills, a quarter on the roof.
/// Returns the height the dirt was measured against (the body's top).
pub fn tag_parts(mesh: &mut MeshData, model: &VehicleModel, pal: &Palette) -> f32 {
    let top = mesh.positions.iter().map(|p| p[1]).fold(0.5f32, f32::max);
    tag_parts_to(mesh, model, pal, top);
    top
}

/// [`tag_parts`] with the dirt measured against `top`.
pub(super) fn tag_parts_to(mesh: &mut MeshData, model: &VehicleModel, pal: &Palette, top: f32) {
    let fin = paint_finish(model) as f32;
    let dirt = dirt_of(model);
    mesh.uvs.resize(mesh.positions.len(), [0.0, 0.0]);
    mesh.aux.clear();
    for i in 0..mesh.positions.len() {
        let p = mesh.positions[i];
        // [r45-cars] A coachwork part says what it is and how much light
        // reaches it, which stays in the alpha.
        let k = match super::skin::part_of(mesh.colors[i][3]) {
            Some((k, light)) => {
                mesh.colors[i][3] = light;
                k
            }
            None => part_kind(mesh.colors[i], pal),
        };
        let rel = (p[1] / top).clamp(0.0, 1.0);
        let low = 1.0 - smoothstep(0.12, 0.6, rel);
        let d = (dirt * (0.25 + 0.75 * low)).clamp(0.0, 0.95);
        mesh.uvs[i] = [k as f32, fin + d];
        mesh.aux.push([p[0] + 0.71 * p[2], p[1] + 0.53 * p[2]]);
    }
}

// ── wheels ──────────────────────────────────────────────────────────────────

/// [r18-detail] A road wheel of a near model, as the renderer turns it:
/// its axle's middle in the vehicle's frame, its radius, whether it steers
/// (the front axle) and which of `VehicleMesh::wheel_meshes` it wears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelSpot {
    pub centre: Vec3,
    pub radius: f32,
    pub steer: bool,
    pub mesh: usize,
    /// [r31-vehicles] It was drawn as part of the trailer (an articulated
    /// lorry's trailer, the back of an articulated bus) and turns with it.
    pub trailer: bool,
}

/// A wheel as built, before it is tagged and shared.
pub(super) struct WheelPart {
    centre: Vec3,
    radius: f32,
    mesh: MeshData,
    /// [r31-vehicles] Drawn between `trailer_begin` and `trailer_end`.
    trailer: bool,
}

impl B<'_> {
    /// [r31-vehicles] A road wheel built elsewhere (a bike's), its mesh
    /// round its own axle (along z) at the origin, standing at `centre`.
    pub(super) fn own_wheel(&mut self, centre: Vec3, radius: f32, mesh: MeshData) {
        self.note_axle(centre.x);
        let trailer = self.in_trailer.is_some();
        self.wheels.push(WheelPart { centre, radius, mesh, trailer });
    }
}

/// [r18-detail] Tag the wheels as the body (dirt against the body's `top`),
/// share the meshes of alike wheels, and mark the front axle's as steering.
pub(super) fn finish_wheels(parts: Vec<WheelPart>, model: &VehicleModel, pal: &Palette, top: f32) -> (Vec<WheelSpot>, Vec<MeshData>) {
    let front = parts.iter().map(|w| w.centre.x).fold(f32::MIN, f32::max);
    let back = parts.iter().map(|w| w.centre.x).fold(f32::MAX, f32::min);
    let mut meshes: Vec<MeshData> = Vec::new();
    let mut spots = Vec::with_capacity(parts.len());
    for mut w in parts {
        // Dirt as at the wheel's own height on the body.
        let mut lifted = w.mesh.clone();
        for p in &mut lifted.positions {
            p[1] += w.centre.y;
        }
        tag_parts_to(&mut lifted, model, pal, top);
        w.mesh.uvs = lifted.uvs;
        w.mesh.aux = lifted.aux;
        w.mesh.colors = lifted.colors;
        let k = match meshes.iter().position(|m| m.positions == w.mesh.positions && m.colors == w.mesh.colors && m.uvs == w.mesh.uvs) {
            Some(k) => k,
            None => {
                meshes.push(w.mesh);
                meshes.len() - 1
            }
        };
        spots.push(WheelSpot { centre: w.centre, radius: w.radius, steer: front > 0.0 && front - back > 0.5 && w.centre.x > front - 0.3, mesh: k, trailer: w.trailer });
    }
    (spots, meshes)
}

/// [r23-fix] A turning part (the mixer's drum) tagged as the body (dirt
/// against the body's `top`, at its own height) and centred on `centre`.
pub(super) fn finish_spinner(mut mesh: MeshData, centre: Vec3, axis: Vec3, model: &VehicleModel, pal: &Palette, top: f32) -> super::Spinner {
    tag_parts_to(&mut mesh, model, pal, top);
    for p in &mut mesh.positions {
        p[0] -= centre.x;
        p[1] -= centre.y;
        p[2] -= centre.z;
    }
    super::Spinner { centre, axis, mesh }
}
