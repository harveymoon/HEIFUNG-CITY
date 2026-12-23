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

/// One step of the near model's detail ladder, 1 (lightest) to
/// [`NearDetail::MAX`]; 0 means no near model (the far one everywhere).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NearDetail(pub u8);

impl NearDetail {
    pub const MAX: u8 = 5;
    /// [r45-cars] The closest model: real gaps, lamps with something in
    /// them, clear glass over a cabin.
    pub const CLOSE: NearDetail = NearDetail(5);
    pub fn close(self) -> bool {
        self.0 >= Self::CLOSE.0
    }
    /// [r45-cars] Cell size of the coachwork (m).
    pub(super) fn cell(self) -> f32 {
        [0.62, 0.50, 0.38, 0.28, 0.115][self.s()]
    }
    fn s(self) -> usize {
        (self.0.clamp(1, Self::MAX) - 1) as usize
    }
    /// Most triangles a near variant of this step may have.
    pub fn budget(self) -> usize {
        [2400, 3000, 3900, 4800, 24000][self.s()]
    }
    /// [r18-detail] Most triangles a near variant of `body` may have: the
    /// step's budget, twice it for lorries and buses (their cabs, chassis,
    /// boxes and up to a dozen wheels).
    pub fn budget_for(self, body: BodyType) -> usize {
        if super::body_length(body) > 5.0 && !matches!(body, BodyType::Pickup | BodyType::CyberTruck) {
            self.budget() * 2
        } else {
            self.budget()
        }
    }
    pub(super) fn wheel_sides(self) -> usize {
        [10, 14, 18, 24, 40][self.s()]
    }
    fn spokes(self) -> bool {
        self.0 >= 2
    }
    /// Handles, wipers, fins, exhausts, the bonnet's lines.
    fn extras(self) -> bool {
        self.0 >= 3
    }
    /// Brake calipers, tread grooves, the fine trim.
    fn fine(self) -> bool {
        self.0 >= 4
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

// ── raw vertices ────────────────────────────────────────────────────────────

fn vtx(m: &mut MeshData, p: Vec3, n: Vec3, c: [f32; 3]) -> u32 {
    let i = m.positions.len() as u32;
    m.positions.push(p.to_array());
    m.normals.push(n.to_array());
    m.colors.push(c4(c));
    m.uvs.push([0.0, 0.0]);
    m.tangents.push([1.0, 0.0, 0.0, 1.0]);
    i
}

/// A quad with its own normals, wound `a b c d` counter-clockwise seen
/// from outside unless `flip`.
fn quad_n(m: &mut MeshData, p: [Vec3; 4], n: [Vec3; 4], c: [f32; 3], flip: bool) {
    let i: Vec<u32> = (0..4).map(|k| vtx(m, p[k], n[k], c)).collect();
    if flip {
        m.indices.extend_from_slice(&[i[0], i[2], i[1], i[0], i[3], i[2]]);
    } else {
        m.indices.extend_from_slice(&[i[0], i[1], i[2], i[0], i[2], i[3]]);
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
    /// [r18-detail] A near road wheel ([`wheel`]) built round its own axle
    /// and kept apart from the body so it can turn; the brake caliper (which
    /// does not turn) goes on the body.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn near_wheel(&mut self, d: NearDetail, x: f32, r: f32, z_out: f32, w: f32, rim: Rim, caliper: Option<[f32; 3]>) {
        let s = z_out.signum();
        let mut m = MeshData::default();
        wheel(&mut m, d, 0.0, r, s * w * 0.5, w, rim, None);
        for p in &mut m.positions {
            p[1] -= r;
        }
        if let (Some(cc), true) = (caliper, d.fine()) {
            let rr = r * 0.66;
            self.body.boxed(Vec3::new(x - rr * 0.45, r + rr * 0.45, z_out - s * 0.11), Vec3::new(0.12, 0.12, 0.05), 0.0, c4(cc));
        }
        self.note_axle(x);
        let trailer = self.in_trailer.is_some();
        self.wheels.push(WheelPart { centre: Vec3::new(x, r, z_out - s * w * 0.5), radius: r, mesh: m, trailer });
    }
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

/// How a wheel's face looks.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Rim {
    /// A plain plastic hubcap or a steel wheel.
    Cap,
    /// Alloy spokes in a colour.
    Spokes([f32; 3], usize),
    /// Many fine spokes (expensive).
    Mesh([f32; 3]),
}

/// A near wheel round the axle at `(x, r)`, its tyre's outer face at
/// `z_out` (signed: +z the right side), `w` wide.
#[allow(clippy::too_many_arguments)]
pub(super) fn wheel(m: &mut MeshData, d: NearDetail, x: f32, r: f32, z_out: f32, w: f32, rim: Rim, caliper: Option<[f32; 3]>) {
    let s = z_out.signum();
    let n = d.wheel_sides();
    let rr = r * 0.66;
    // Profile from the inner tread edge round to the hub: (radius, depth
    // in from the outer face), and each band's colour. The inner face
    // nobody sees is left open.
    let mut prof: Vec<(f32, f32, [f32; 3])> = vec![
        (r - 0.025, w - 0.01, TYRE),
        (r, w - 0.05, TYRE),
        (r, 0.05, TYRE),
        (r - 0.03, 0.005, TYRE),
        ((r + rr) * 0.5 + 0.01, -0.005, TYRE),
        (rr + 0.012, 0.012, TYRE),
    ];
    let face = match rim {
        Rim::Cap => STEEL,
        Rim::Spokes(c, _) | Rim::Mesh(c) => c,
    };
    match rim {
        Rim::Cap => {
            prof.push((rr, 0.018, face));
            prof.push((rr * 0.82, 0.03, face));
            prof.push((rr * 0.3, 0.015, face));
            prof.push((0.0, 0.01, face));
        }
        Rim::Spokes(..) | Rim::Mesh(_) => {
            prof.push((rr, 0.015, face));
            prof.push((rr * 0.94, 0.04, face));
            // The barrel's inside, dark, down to the disc.
            prof.push((rr * 0.9, 0.12, UNDER));
            prof.push((rr * 0.75, 0.125, DISC));
            prof.push((rr * 0.3, 0.125, DISC));
        }
    }
    let ang = |k: usize| (k % n) as f32 / n as f32 * std::f32::consts::TAU;
    let at = |rad: f32, depth: f32, a: f32| Vec3::new(x + rad * a.cos(), r + rad * a.sin(), z_out - s * depth);
    for p in prof.windows(2) {
        let (r0, d0, c) = (p[0].0, p[0].1, p[1].2);
        let (r1, d1) = (p[1].0, p[1].1);
        // Normal in the (radial, axial-out) plane, perpendicular to the band.
        let t = Vec2::new(r1 - r0, -(d1 - d0));
        let pn = Vec2::new(t.y, -t.x).normalize_or_zero();
        // Outward: away from the axle, or out of the face.
        let pn = if pn.x * (r0 + r1) * 0.5 + pn.y * 0.3 < 0.0 { -pn } else { pn };
        if (r0 - r1).abs() < 1e-5 && (d0 - d1).abs() < 1e-5 {
            continue;
        }
        for k in 0..n {
            let (a0, a1) = (ang(k), ang(k + 1));
            let nr = |a: f32| Vec3::new(pn.x * a.cos(), pn.x * a.sin(), pn.y * s).normalize_or_zero();
            let q = [at(r0, d0, a0), at(r0, d0, a1), at(r1, d1, a1), at(r1, d1, a0)];
            let nn = [nr(a0), nr(a1), nr(a1), nr(a0)];
            // Wound to face along the normal.
            let fwd = (q[1] - q[0]).cross(q[3] - q[0]).dot(nn[0]) >= 0.0;
            quad_n(m, q, nn, c, !fwd);
        }
    }
    let spoked = match rim {
        Rim::Spokes(c, k) => Some((c, k)),
        Rim::Mesh(c) => Some((c, if d.fine() { 10 } else { 7 })),
        Rim::Cap => None,
    };
    if let Some((c, count)) = spoked {
        if d.spokes() {
            let out = Vec3::Z * s;
            for i in 0..count {
                let a = i as f32 / count as f32 * std::f32::consts::TAU + 0.3;
                let (dir, side) = (Vec3::new(a.cos(), a.sin(), 0.0), Vec3::new(-a.sin(), a.cos(), 0.0));
                let hub = Vec3::new(x, r, z_out - s * 0.045);
                let (w0, w1) = if count > 6 { (0.022, 0.014) } else { (0.04, 0.026) };
                let (p0, p1) = (hub + dir * rr * 0.25, hub + dir * rr * 0.93 - out * 0.0);
                let q = [p0 - side * w0, p1 - side * w1, p1 + side * w1, p0 + side * w0];
                m.quad_facing(q, out, c4(c));
                if d.extras() {
                    // The spoke's two sides, back to the disc.
                    for (e0, e1) in [(q[0], q[1]), (q[3], q[2])] {
                        let back = -out * 0.06;
                        let mid = (e0 + e1) * 0.5 - hub;
                        m.quad_facing([e0, e1, e1 + back, e0 + back], (mid - dir * mid.dot(dir)).normalize_or_zero(), c4(mul(c, 0.7)));
                    }
                }
            }
            // The centre cap.
            let hub = Vec3::new(x, r, z_out - s * 0.04);
            let ring: Vec<Vec3> = (0..6).map(|k| hub + Vec3::new((k as f32 / 6.0 * std::f32::consts::TAU).cos() * rr * 0.27, (k as f32 / 6.0 * std::f32::consts::TAU).sin() * rr * 0.27, 0.0)).collect();
            m.cap(&ring, out, c4(mul(c, 0.8)));
        } else {
            // No spokes at this step: the face as a dish.
            let hub = Vec3::new(x, r, z_out - s * 0.05);
            let ring: Vec<Vec3> = (0..n).map(|k| hub + Vec3::new(ang(k).cos() * rr * 0.92, ang(k).sin() * rr * 0.92, 0.0)).collect();
            m.cap(&ring, Vec3::Z * s, c4(mul(c, 0.85)));
        }
    }
    if let (Some(cc), true) = (caliper, d.fine()) {
        // A brake caliper behind the spokes, at the top rear of the disc.
        m.boxed(Vec3::new(x - rr * 0.45, r + rr * 0.45, z_out - s * 0.11), Vec3::new(0.12, 0.12, 0.05), 0.0, c4(cc));
    }
}

// ── cabs ────────────────────────────────────────────────────────────────────

/// Mirrors on a van, lorry or bus cab: arms out from the cab's sides at
/// `x`, glass facing back.
pub(super) fn cab_mirrors(b: &mut B, x: f32, y: f32, hw: f32, tall: f32) {
    for s in [1.0f32, -1.0] {
        let z = s * (hw + 0.16);
        b.body.boxed(Vec3::new(x, y, z), Vec3::new(0.08, tall, 0.2), 0.0, c4(TRIM));
        b.body.decal(Vec3::new(x - 0.042, y, z), Vec3::Z, Vec3::Y, 0.17, tall - 0.04, -Vec3::X, c4(MIRROR));
        b.body.beam(Vec3::new(x, y + tall * 0.3, s * (hw - 0.02)), Vec3::new(x, y + tall * 0.3, z), 0.03, c4(TRIM));
    }
}

/// A grille and plate on a flat cab face at `x`.
pub(super) fn cab_face(b: &mut B, x: f32, y: f32, hw: f32, h: f32) {
    b.body.decal(Vec3::new(x + 0.006, y, 0.0), Vec3::Z, Vec3::Y, hw * 1.1, h, Vec3::X, c4(GRILLE));
    if b.near.is_some_and(|d| d.extras()) {
        for i in 0..4 {
            let yy = y - h * 0.36 + i as f32 * h * 0.24;
            b.body.decal(Vec3::new(x + 0.01, yy, 0.0), Vec3::Z, Vec3::Y, hw * 1.05, 0.02, Vec3::X, c4(CHROME));
        }
    }
    b.body.decal(Vec3::new(x + 0.008, y - h * 0.5 - 0.16, 0.0), Vec3::Z, Vec3::Y, 0.5, 0.11, Vec3::X, c4(PLATE));
}
