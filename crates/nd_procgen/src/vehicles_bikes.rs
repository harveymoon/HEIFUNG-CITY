//! [r31-vehicles] Motorcycles and scooters: seven kinds, each on its real
//! proportions (wheel sizes, wheelbase, seat and bar heights), with lamps
//! that light at night (headlamp, tail lamp, indicators), neon accents,
//! a rider in a helmet sitting the way that kind is ridden, and a far and
//! a near model like the cars. The near model's wheels turn and the front
//! one steers (`WheelSpot`); the renderer leans the bike into turns.
//!
//! The kind comes from the model's class, paint, wear, tuning and livery
//! (all in the variant key), so the sim needs no new field: a
//! `Motorcycle` is a sport bike, a cruiser, a naked street bike or an
//! adventure bike; a `Scooter` is a delivery scooter (any fleet livery), a
//! Vespa-style classic or an electric moped.
//!
//! Sizes (tyre outside diameter, wheelbase, seat height): sport 0.60/0.62
//! m, 1.40 m, 0.83 m (Yamaha R6, Ninja 650); cruiser 0.66/0.64 m, 1.62 m,
//! 0.68 m (Harley Softail, Indian Scout); naked 0.60/0.62 m, 1.42 m, 0.82 m
//! (MT-07, Duke 790); adventure 0.74/0.68 m (21/18 inch), 1.52 m, 0.87 m
//! (Tenere 700, GS); Vespa 12 inch 0.48 m, 1.35 m, 0.79 m (Primavera);
//! delivery scooter 14 inch 0.54 m, 1.31 m, 0.76 m (PCX 125); electric
//! moped 0.52 m, 1.30 m, 0.76 m (NIU NQi).

use super::*;

/// What a two-wheeler is drawn as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BikeKind {
    Sport,
    Cruiser,
    Naked,
    Adventure,
    Delivery,
    Vespa,
    EMoped,
}

impl BikeKind {
    pub const ALL: [BikeKind; 7] = [BikeKind::Sport, BikeKind::Cruiser, BikeKind::Naked, BikeKind::Adventure, BikeKind::Delivery, BikeKind::Vespa, BikeKind::EMoped];

    pub fn label(self) -> &'static str {
        match self {
            BikeKind::Sport => "sport bike",
            BikeKind::Cruiser => "cruiser",
            BikeKind::Naked => "naked bike",
            BikeKind::Adventure => "adventure bike",
            BikeKind::Delivery => "delivery scooter",
            BikeKind::Vespa => "classic scooter",
            BikeKind::EMoped => "electric moped",
        }
    }

    fn scooter(self) -> bool {
        matches!(self, BikeKind::Delivery | BikeKind::Vespa | BikeKind::EMoped)
    }
}

/// The kind a motorcycle or scooter model is drawn as (`None` for other
/// bodies). Only fields in the variant key decide it.
pub fn bike_kind(m: &VehicleModel) -> Option<BikeKind> {
    use BikeKind::*;
    let k = (m.paint as usize + m.wear as usize) % 4;
    match m.body {
        BodyType::Motorcycle => Some(if m.tuned {
            Sport
        } else {
            match m.class {
                VehicleClass::Expensive => [Sport, Cruiser, Sport, Naked][k],
                VehicleClass::Mid => [Naked, Sport, Adventure, Cruiser][k],
                VehicleClass::Cheap => [Naked, Adventure, Naked, Cruiser][k],
            }
        }),
        BodyType::Scooter => Some(if m.livery != Livery::None {
            Delivery
        } else {
            match m.class {
                VehicleClass::Expensive => [Vespa, EMoped, Vespa, Vespa][k],
                VehicleClass::Mid => [EMoped, Vespa, EMoped, Vespa][k],
                VehicleClass::Cheap => [EMoped, EMoped, Vespa, EMoped][k],
            }
        }),
        _ => None,
    }
}

/// A model of each kind (for galleries and tests).
pub fn bike_model(kind: BikeKind) -> VehicleModel {
    let (body, class, paint, tuned, livery) = match kind {
        BikeKind::Sport => (BodyType::Motorcycle, VehicleClass::Expensive, 5, true, Livery::None),
        BikeKind::Cruiser => (BodyType::Motorcycle, VehicleClass::Expensive, 5, false, Livery::None),
        BikeKind::Naked => (BodyType::Motorcycle, VehicleClass::Mid, 4, false, Livery::None),
        BikeKind::Adventure => (BodyType::Motorcycle, VehicleClass::Mid, 2, false, Livery::None),
        BikeKind::Delivery => (BodyType::Scooter, VehicleClass::Mid, 3, false, Livery::Pizza),
        BikeKind::Vespa => (BodyType::Scooter, VehicleClass::Expensive, 6, false, Livery::None),
        BikeKind::EMoped => (BodyType::Scooter, VehicleClass::Mid, 2, false, Livery::None),
    };
    let m = VehicleModel { body, class, paint, tuned, livery, ..Default::default() };
    debug_assert_eq!(bike_kind(&m), Some(kind));
    m
}

/// A kind's running gear and riding position (body frame).
struct Dims {
    /// Axles' x, tyre radii and widths.
    xf: f32,
    xr: f32,
    rf: f32,
    rr: f32,
    wf: f32,
    wr: f32,
    /// Seat (x, top), the grips (x, y, half span), the feet (x, y, z),
    /// and the torso's lean forward from upright (rad).
    seat: (f32, f32),
    bar: (f32, f32, f32),
    foot: (f32, f32, f32),
    lean: f32,
}

fn dims(kind: BikeKind) -> Dims {
    // Wheelbase, radii, tyre widths, then the rider; the wheelbase sits a
    // little behind the middle so the front's fork and lamp fit.
    let (wb, rf, rr, wf, wr, seat, bar, foot, lean) = match kind {
        BikeKind::Sport => (1.40, 0.30, 0.31, 0.12, 0.18, (-0.28, 0.83), (0.36, 0.86, 0.30), (-0.32, 0.40, 0.17), 0.9),
        BikeKind::Cruiser => (1.62, 0.33, 0.32, 0.13, 0.2, (-0.24, 0.68), (0.42, 1.06, 0.42), (0.56, 0.34, 0.3), -0.12),
        BikeKind::Naked => (1.42, 0.30, 0.31, 0.12, 0.18, (-0.24, 0.82), (0.36, 1.02, 0.38), (-0.22, 0.38, 0.17), 0.32),
        BikeKind::Adventure => (1.52, 0.37, 0.34, 0.09, 0.14, (-0.24, 0.87), (0.36, 1.14, 0.44), (-0.14, 0.44, 0.18), 0.16),
        BikeKind::Delivery => (1.31, 0.27, 0.27, 0.1, 0.12, (-0.26, 0.76), (0.4, 1.02, 0.34), (0.12, 0.3, 0.15), 0.06),
        BikeKind::Vespa => (1.35, 0.24, 0.24, 0.11, 0.11, (-0.26, 0.79), (0.44, 1.04, 0.33), (0.14, 0.3, 0.14), 0.02),
        BikeKind::EMoped => (1.30, 0.26, 0.26, 0.1, 0.11, (-0.24, 0.76), (0.4, 1.02, 0.33), (0.12, 0.3, 0.15), 0.04),
    };
    let shift = -0.04;
    Dims { xf: wb * 0.5 + shift, xr: -wb * 0.5 + shift, rf, rr, wf, wr, seat, bar, foot, lean }
}

// ── shapes ──────────────────────────────────────────────────────────────────

/// An ellipse round the x axis at `x`: centre height `y`, half height
/// `ry`, half width `rz`, `n` points.
fn ell(x: f32, y: f32, ry: f32, rz: f32, n: usize) -> Vec<Vec3> {
    (0..n)
        .map(|i| {
            let t = i as f32 / n as f32 * std::f32::consts::TAU;
            Vec3::new(x, y + ry * t.sin(), rz * t.cos())
        })
        .collect()
}

/// A smooth body lofted through sections `(x, y, ry, rz)` (back to front).
fn loft(m: &mut MeshData, secs: &[(f32, f32, f32, f32)], n: usize, col: [f32; 3]) {
    let rings: Vec<Vec<Vec3>> = secs.iter().map(|&(x, y, ry, rz)| ell(x, y, ry, rz, n)).collect();
    m.strip(&rings, c4(col));
}

/// A ring of radius `r` round the line along `dir` through `c`.
fn ring_round(c: Vec3, dir: Vec3, r: (f32, f32), across: Vec3, n: usize) -> Vec<Vec3> {
    let d = dir.normalize_or(Vec3::X);
    let u = (across - d * across.dot(d)).normalize_or(if d.y.abs() < 0.9 { Vec3::Y.cross(d).normalize() } else { Vec3::Z });
    let v = d.cross(u);
    (0..n)
        .map(|i| {
            let t = i as f32 / n as f32 * std::f32::consts::TAU;
            c + u * (r.0 * t.cos()) + v * (r.1 * t.sin())
        })
        .collect()
}

/// A tapered limb from `a` (radius `ra`) to `b` (`rb`), `n` sided.
fn limb(m: &mut MeshData, a: Vec3, b: Vec3, ra: f32, rb: f32, n: usize, col: [f32; 3]) {
    let d = b - a;
    if d.length() < 1e-3 {
        return;
    }
    m.strip(&[ring_round(a, d, (ra, ra), Vec3::Z, n), ring_round(b, d, (rb, rb), Vec3::Z, n)], c4(col));
}

/// A rounded solid (an ellipsoid) at `c` with radii `r`.
fn blob(m: &mut MeshData, c: Vec3, r: Vec3, n: usize, col: [f32; 3]) {
    let k = (n / 2).max(3);
    let rings: Vec<Vec<Vec3>> = (0..=k)
        .map(|j| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * j as f32 / k as f32;
            let (s, cth) = a.sin_cos();
            // Not quite to the poles: the end caps close the last rings.
            let cth = cth.max(0.12);
            (0..n)
                .map(|i| {
                    let t = i as f32 / n as f32 * std::f32::consts::TAU;
                    c + Vec3::new(r.x * cth * t.cos(), r.y * s, r.z * cth * t.sin())
                })
                .collect()
        })
        .collect();
    m.strip(&rings, c4(col));
}

/// The middle joint of a two-bone limb from `a` to `c` (lengths `l1`,
/// `l2`), bent toward `hint`; and the end, pulled in if out of reach.
fn bend(a: Vec3, c: Vec3, l1: f32, l2: f32, hint: Vec3) -> (Vec3, Vec3) {
    let d = c - a;
    let dist = d.length().max(1e-3);
    let dir = d / dist;
    let len = dist.min(l1 + l2 - 1e-3);
    let c = a + dir * len;
    let x = (l1 * l1 - l2 * l2 + len * len) / (2.0 * len);
    let h = (l1 * l1 - x * x).max(0.0).sqrt();
    let side = (hint - dir * hint.dot(dir)).normalize_or(Vec3::Y);
    (a + dir * x + side * h, c)
}

// ── wheels ──────────────────────────────────────────────────────────────────

/// A wheel round its own axle (along z): a rounded tyre, the rim and its
/// spokes (`spokes` cast spokes, or wire spokes when `wire`), the hub and a
/// brake disc. Built at the origin, for the near model to turn.
fn near_wheel_mesh(r: f32, w: f32, sides: usize, spokes: usize, wire: bool, rim_col: [f32; 3], knobbly: bool) -> MeshData {
    let mut m = MeshData::default();
    let a = w * 0.5;
    let big = r - a;
    let rings: Vec<Vec<Vec3>> = (0..=sides)
        .map(|k| {
            let th = k as f32 / sides as f32 * std::f32::consts::TAU;
            let radial = Vec3::new(th.cos(), th.sin(), 0.0);
            let bump = if knobbly && k % 2 == 0 { 1.04 } else { 1.0 };
            (0..6)
                .map(|i| {
                    let ph = i as f32 / 6.0 * std::f32::consts::TAU;
                    radial * (big + a * ph.cos() * bump) + Vec3::Z * (a * 0.95 * ph.sin())
                })
                .collect()
        })
        .collect();
    m.strip(&rings, c4(TYRE));
    // Rim barrel, and a disc at the middle carrying the spokes.
    let rim = r - w * 0.9;
    let ring = |z: f32, rr: f32| -> Vec<Vec3> { (0..sides).map(|k| { let th = k as f32 / sides as f32 * std::f32::consts::TAU; Vec3::new(rr * th.cos(), rr * th.sin(), z) }).collect() };
    m.strip(&[ring(-a * 0.8, rim), ring(a * 0.8, rim)], c4(rim_col));
    // Hub.
    m.tube(Vec3::new(0.0, 0.0, -a * 0.7), Vec3::new(0.0, 0.0, a * 0.7), r * 0.14, 8, c4(near::ALLOY));
    if wire {
        // Laced spokes, crossing from each side of the hub to the rim.
        let n = 16;
        for k in 0..n {
            let th = k as f32 / n as f32 * std::f32::consts::TAU;
            let z = if k % 2 == 0 { a * 0.5 } else { -a * 0.5 };
            let hub = Vec3::new((th + 0.3).cos() * r * 0.12, (th + 0.3).sin() * r * 0.12, z);
            let out = Vec3::new(th.cos() * rim * 0.98, th.sin() * rim * 0.98, 0.0);
            m.tube_capped(hub, out, 0.006, 3, false, false, c4(CHROME));
        }
    } else {
        for k in 0..spokes {
            let th = k as f32 / spokes as f32 * std::f32::consts::TAU + 0.3;
            let (c, s) = th.cos_sin_pair();
            for off in [-0.07f32, 0.07] {
                let (c2, s2) = (th + off).cos_sin_pair();
                m.tube_capped(Vec3::new(c * r * 0.13, s * r * 0.13, 0.0), Vec3::new(c2 * rim * 0.97, s2 * rim * 0.97, 0.0), 0.012, 4, false, false, c4(rim_col));
            }
        }
    }
    // Brake disc on the left, a wavy steel ring.
    let disc = |z: f32| -> Vec<Vec3> { (0..sides).map(|k| { let th = k as f32 / sides as f32 * std::f32::consts::TAU; Vec3::new(rim * 0.82 * th.cos(), rim * 0.82 * th.sin(), z) }).collect() };
    let z = -a * 0.65;
    m.cap(&disc(z), -Vec3::Z, c4(near::DISC));
    m
}

trait CosSin {
    fn cos_sin_pair(self) -> (f32, f32);
}

impl CosSin for f32 {
    fn cos_sin_pair(self) -> (f32, f32) {
        (self.cos(), self.sin())
    }
}

impl B<'_> {
    /// A wheel at `x` (radius `r`, tyre `w` wide): the near model's turns
    /// on its own, the far one is in the body.
    fn bike_wheel(&mut self, x: f32, r: f32, w: f32, spokes: usize, wire: bool, rim_col: [f32; 3], knobbly: bool) {
        match self.near {
            Some(d) => {
                let sides = [14, 18, 22, 28][(d.0.clamp(1, NearDetail::MAX) - 1) as usize];
                let mesh = near_wheel_mesh(r, w, sides, spokes, wire, rim_col, knobbly);
                self.own_wheel(Vec3::new(x, r, 0.0), r, mesh);
            }
            None => {
                self.note_axle(x);
                self.body.pipe(Vec2::new(x, 0.0), Vec2::Y, w, r, r, 10, c4(TYRE));
                for s in [-1.0f32, 1.0] {
                    let ring: Vec<Vec3> = MeshData::ngon(Vec2::new(x, r), r * 0.66, 8, 0.0, 0.0).into_iter().map(|p| Vec3::new(p.x, p.z, s * (w * 0.5 + 0.004))).collect();
                    self.body.cap(&ring, Vec3::Z * s, c4(rim_col));
                }
            }
        }
    }

}

/// Ring sides for a part: rounder near.
fn pick(d: Option<NearDetail>, far: usize, near: usize) -> usize {
    if d.is_some() { near } else { far }
}

// ── the rider ───────────────────────────────────────────────────────────────

/// Jacket, trousers and boots of a rider.
const JACKET: [f32; 3] = [0.07, 0.07, 0.085];
const TROUSERS: [f32; 3] = [0.05, 0.055, 0.07];
const BOOT: [f32; 3] = [0.02, 0.02, 0.022];
const SKIN_GLOVE: [f32; 3] = [0.025, 0.025, 0.028];

/// A rider astride: hips on the seat, hands on the grips, feet on the pegs
/// (or the floorboard), the torso leaning `lean` forward; a full-face
/// helmet in `helmet` with a dark visor, and an `accent` stripe on the
/// jacket (lit when `lit`: a reflective or neon trim).
fn rider(b: &mut B, d: &Dims, helmet: [f32; 3], jacket: [f32; 3], accent: [f32; 3], lit: bool) {
    let n = pick(b.near, 4, 8);
    let hip = Vec3::new(d.seat.0, d.seat.1 + 0.09, 0.0);
    let up = Vec3::new(d.lean.sin(), d.lean.cos(), 0.0);
    let shoulder = hip + up * 0.5;
    // Torso: hips, chest, shoulders.
    let rings = vec![
        ring_round(hip, up, (0.15, 0.11), Vec3::Z, n + 1),
        ring_round(hip + up * 0.28, up, (0.17, 0.12), Vec3::Z, n + 1),
        ring_round(shoulder - up * 0.04, up, (0.19, 0.1), Vec3::Z, n + 1),
        ring_round(shoulder + up * 0.03, up, (0.08, 0.06), Vec3::Z, n + 1),
    ];
    b.body.strip(&rings, c4(jacket));
    // Head up and looking ahead, whatever the torso does.
    let neck = shoulder + up * 0.06;
    let head = neck + Vec3::new(0.05 + 0.04 * d.lean.max(0.0), 0.15, 0.0);
    blob(&mut b.body, head, Vec3::new(0.155, 0.15, 0.135), pick(b.near, 5, 12), helmet);
    // Visor: dark, across the front of the helmet.
    b.body.decal(head + Vec3::new(0.15, 0.0, 0.0), Vec3::Z, Vec3::Y, 0.17, 0.07, Vec3::X, c4(GLASS));
    if b.near.is_some() {
        // A chin bar under the visor and a stripe over the crown.
        blob(&mut b.body, head + Vec3::new(0.1, -0.08, 0.0), Vec3::new(0.06, 0.05, 0.1), 8, mul(helmet, 0.85));
        b.lights.decal(head + Vec3::new(0.0, 0.151, 0.0), Vec3::X, Vec3::Z, 0.22, 0.025, Vec3::Y, c4(if lit { accent } else { mul(accent, 0.35) }));
    }
    for s in [-1.0f32, 1.0] {
        let z = Vec3::Z * s;
        // Arm: shoulder to grip, elbow out and down.
        let sh = shoulder + z * 0.18 - up * 0.03;
        let grip = Vec3::new(d.bar.0, d.bar.1, s * d.bar.2);
        let (elbow, hand) = bend(sh, grip, 0.3, 0.3, z * 0.6 - Vec3::Y * 0.5 - Vec3::X * 0.3);
        limb(&mut b.body, sh, elbow, 0.055, 0.045, n, jacket);
        limb(&mut b.body, elbow, hand, 0.045, 0.035, n, jacket);
        if b.near.is_some() {
            blob(&mut b.body, hand, Vec3::splat(0.045), 6, SKIN_GLOVE);
        }
        // Leg: hip to foot, knee forward and up.
        let hp = hip + z * 0.1;
        let foot = Vec3::new(d.foot.0, d.foot.1 + 0.04, s * d.foot.2);
        let (knee, ankle) = bend(hp, foot, 0.46, 0.46, Vec3::new(0.7, 0.6, 0.15 * s));
        limb(&mut b.body, hp, knee, 0.08, 0.06, n, TROUSERS);
        limb(&mut b.body, knee, ankle, 0.06, 0.045, n, TROUSERS);
        b.bx((ankle.x + 0.06, ankle.y - 0.02, ankle.z), (0.24, 0.09, 0.1), BOOT);
        // The jacket's stripe down each arm.
        if b.near.is_some() {
            let mid = (sh + elbow) * 0.5 + z * 0.056;
            let along = (elbow - sh).normalize_or(Vec3::X);
            b.lights.decal(mid, along, Vec3::Y.cross(along).cross(along).normalize_or(Vec3::Y) * -1.0, 0.22, 0.02, z, c4(if lit { accent } else { mul(accent, 0.3) }));
        }
    }
    // A stripe across the back.
    let back = hip + up * 0.3 - Vec3::new(up.y, -up.x, 0.0) * 0.125;
    b.lights.decal(back, Vec3::Z, up, 0.3, 0.03, -Vec3::new(up.y, -up.x, 0.0), c4(if lit { accent } else { mul(accent, 0.3) }));
}

// ── the bikes ───────────────────────────────────────────────────────────────

/// Draw a motorcycle or scooter in `col` (its paint, or its fleet's colour).
pub(super) fn bike(b: &mut B, col: [f32; 3]) {
    let m = *b.m;
    let Some(kind) = bike_kind(&m) else { return };
    let d = dims(kind);
    // A classic scooter in pastel: the paint mixed toward cream.
    let col = if kind == BikeKind::Vespa { mix(col, [0.86, 0.83, 0.72], 0.35) } else { col };
    let neon = at(&b.pal.vehicle_neon, m.paint as usize);
    let fleet = livery_colors(m.livery, m.paint, b.pal);
    // Wheels.
    let rim_col = match kind {
        BikeKind::Sport if m.class == VehicleClass::Expensive => [0.55, 0.38, 0.08],
        BikeKind::Naked => mul(neon, 0.25),
        BikeKind::Cruiser | BikeKind::Vespa => CHROME,
        BikeKind::Adventure => near::ALLOY,
        _ => near::DARK_ALLOY,
    };
    let (spokes, wire) = match kind {
        BikeKind::Cruiser | BikeKind::Adventure => (0, true),
        BikeKind::Sport | BikeKind::Naked => (5, false),
        BikeKind::Vespa => (5, false),
        _ => (6, false),
    };
    b.bike_wheel(d.xf, d.rf, d.wf, spokes, wire, rim_col, kind == BikeKind::Adventure);
    b.bike_wheel(d.xr, d.rr, d.wr, spokes, wire, rim_col, kind == BikeKind::Adventure);
    // Front fork up from the axle to the bars (raked), and the bars.
    let top = Vec3::new(d.bar.0 - 0.06, d.bar.1 - 0.06, 0.0);
    let fork_col = if matches!(kind, BikeKind::Cruiser) { CHROME } else if kind.scooter() { mul(col, 0.9) } else { [0.55, 0.42, 0.12] };
    for s in [-1.0f32, 1.0] {
        let z = s * (d.wf * 0.5 + 0.03);
        b.body.tube(Vec3::new(d.xf, d.rf, z), Vec3::new(top.x, top.y, z * 0.9), if kind.scooter() { 0.025 } else { 0.03 }, pick(b.near, 4, 8), c4(fork_col));
    }
    b.body.tube(Vec3::new(d.bar.0, d.bar.1, -d.bar.2), Vec3::new(d.bar.0, d.bar.1, d.bar.2), 0.014, pick(b.near, 3, 6), c4(TRIM));
    // Grips (near).
    for s in [-1.0f32, 1.0].into_iter().filter(|_| b.near.is_some()) {
        b.body.tube(Vec3::new(d.bar.0, d.bar.1, s * (d.bar.2 - 0.12)), Vec3::new(d.bar.0, d.bar.1, s * (d.bar.2 + 0.01)), 0.02, pick(b.near, 4, 6), c4(near::GRILLE));
    }
    match kind {
        BikeKind::Sport => sport(b, &d, col, neon),
        BikeKind::Cruiser => cruiser(b, &d, col, neon),
        BikeKind::Naked => naked(b, &d, col, neon),
        BikeKind::Adventure => adventure(b, &d, col),
        BikeKind::Delivery => delivery(b, &d, col, fleet),
        BikeKind::Vespa => vespa(b, &d, col),
        BikeKind::EMoped => emoped(b, &d, col, neon),
    }
    // Mirrors on stalks (near).
    if b.near.is_some() && kind != BikeKind::Sport {
        for s in [-1.0f32, 1.0] {
            let base = Vec3::new(d.bar.0, d.bar.1, s * (d.bar.2 - 0.14));
            let head = base + Vec3::new(-0.04, 0.2, s * 0.06);
            b.body.tube(base, head, 0.008, 4, c4(TRIM));
            blob(&mut b.body, head + Vec3::Y * 0.02, Vec3::new(0.02, 0.045, 0.06), 6, TRIM);
            b.body.decal(head + Vec3::new(-0.022, 0.02, 0.0), Vec3::Z, Vec3::Y, 0.09, 0.06, -Vec3::X, c4(near::MIRROR));
        }
    }
    // Rider: the helmet in the bike's colour, the fleet's on a delivery
    // round, plain on a cheap bike; a neon trim on the jacket.
    let helmet = match (kind, fleet) {
        (BikeKind::Delivery, Some(l)) => l.1,
        _ if m.class == VehicleClass::Cheap => [0.32, 0.32, 0.33],
        _ if kind == BikeKind::Cruiser => [0.04, 0.04, 0.045],
        _ => mix(col, [1.0, 1.0, 1.0], 0.15),
    };
    let jacket = match (kind, fleet) {
        (BikeKind::Delivery, Some(l)) => mul(l.0, 0.6),
        _ if kind == BikeKind::Cruiser => [0.09, 0.06, 0.04],
        _ => JACKET,
    };
    let accent = match (kind, fleet) {
        (BikeKind::Delivery, Some(l)) => l.2,
        _ => neon,
    };
    rider(b, &d, helmet, jacket, accent, kind != BikeKind::Cruiser);
    if m.tuned {
        b.underglow(1.5, 0.3, neon);
    }
    if m.wear >= 2 && b.detail {
        b.body.decal(Vec3::new(-0.1, 0.62, 0.17), Vec3::X, Vec3::Y, 0.3, 0.1, Vec3::Z, c4(RUST));
    }
}

/// Indicators: small amber lamps at each corner, facing out.
fn indicators(b: &mut B, front: (f32, f32, f32), back: (f32, f32, f32)) {
    for s in [-1.0f32, 1.0] {
        b.lights.boxed(Vec3::new(front.0, front.1, s * front.2), Vec3::new(0.05, 0.035, 0.05), 0.0, c4(AMBER));
        b.lights.boxed(Vec3::new(back.0, back.1, s * back.2), Vec3::new(0.05, 0.035, 0.05), 0.0, c4(AMBER));
        if b.near.is_some() {
            b.body.tube(Vec3::new(front.0, front.1, s * (front.2 - 0.08)), Vec3::new(front.0, front.1, s * (front.2 - 0.02)), 0.008, 3, c4(TRIM));
            b.body.tube(Vec3::new(back.0, back.1, s * (back.2 - 0.08)), Vec3::new(back.0, back.1, s * (back.2 - 0.02)), 0.008, 3, c4(TRIM));
        }
    }
}

/// An engine block and the swingarm to the rear axle.
fn engine(b: &mut B, d: &Dims, c: (f32, f32), size: (f32, f32, f32), finish: [f32; 3]) {
    b.bx((c.0, c.1, 0.0), size, finish);
    let pivot = Vec3::new(c.0 - size.0 * 0.5, c.1 - 0.02, 0.0);
    for s in [-1.0f32, 1.0] {
        b.body.tube(pivot + Vec3::Z * s * 0.1, Vec3::new(d.xr, d.rr, s * (d.wr * 0.5 + 0.03)), 0.028, pick(b.near, 4, 6), c4(near::DARK_ALLOY));
    }
}

/// A full-faired sport bike: a sharp nose with twin slit headlamps, the
/// screen, the tank and a high, thin tail; neon strips down the fairing.
fn sport(b: &mut B, d: &Dims, col: [f32; 3], neon: [f32; 3]) {
    let n = pick(b.near, 5, 12);
    engine(b, d, (0.0, 0.42), (0.5, 0.36, 0.3), [0.12, 0.12, 0.13]);
    // Fairing, from under the seat to the nose.
    loft(&mut b.body, &[(-0.25, 0.5, 0.1, 0.14), (0.05, 0.52, 0.22, 0.19), (0.38, 0.62, 0.26, 0.2), (0.6, 0.72, 0.17, 0.15), (0.76, 0.72, 0.07, 0.07)], n, col);
    // Tank and seat hump, then the tail.
    loft(&mut b.body, &[(-1.0, 0.92, 0.03, 0.04), (-0.82, 0.88, 0.07, 0.09), (-0.5, 0.82, 0.07, 0.12), (-0.12, 0.84, 0.13, 0.15), (0.22, 0.86, 0.11, 0.14), (0.38, 0.84, 0.06, 0.1)], n, col);
    // Seat (dark) on the hump.
    loft(&mut b.body, &[(-0.55, 0.86, 0.025, 0.08), (-0.3, 0.86, 0.035, 0.12), (-0.05, 0.88, 0.025, 0.1)], pick(b.near, 4, 8), near::GRILLE);
    // Screen.
    slope_quad(&mut b.body, (0.58, 0.88), (0.38, 1.02), 0.12, GLASS);
    // Lamps: twin slits, the tail's bar and the plate light.
    b.lamps(0.79, 0.73, 0.055, 0.09, 0.035, 1.0, HEAD);
    b.lamp(-1.01, 0.91, 0.0, 0.12, 0.03, -1.0, TAIL);
    indicators(b, (0.62, 0.74, 0.17), (-0.92, 0.82, 0.12));
    // Neon side strips along the fairing.
    for s in [-1.0f32, 1.0] {
        b.lights.decal(Vec3::new(0.25, 0.58, s * 0.205), Vec3::new(1.0, 0.25, 0.0).normalize(), Vec3::Y, 0.5, 0.025, Vec3::Z * s, c4(neon));
    }
    // Exhaust under the tail.
    b.body.tube(Vec3::new(-0.3, 0.32, 0.12), Vec3::new(-0.62, 0.48, 0.16), 0.05, pick(b.near, 4, 8), c4(near::ALLOY));
    if b.near.is_some() {
        // Belly pan, clip-on mirrors on the fairing, the plate.
        loft(&mut b.body, &[(-0.2, 0.3, 0.05, 0.1), (0.25, 0.3, 0.07, 0.13), (0.45, 0.36, 0.05, 0.1)], 8, mul(col, 0.8));
        for s in [-1.0f32, 1.0] {
            blob(&mut b.body, Vec3::new(0.52, 0.92, s * 0.24), Vec3::new(0.03, 0.03, 0.06), 6, col);
        }
        b.body.decal(Vec3::new(-0.92, 0.68, 0.0), Vec3::Z, Vec3::Y, 0.16, 0.1, -Vec3::X, c4(near::PLATE));
    }
}

/// A cruiser: long and low, a teardrop tank, a big round headlamp, wide
/// pulled-back bars, a chrome V-twin and pipes, a deep rear fender.
fn cruiser(b: &mut B, d: &Dims, col: [f32; 3], neon: [f32; 3]) {
    let n = pick(b.near, 5, 12);
    // V-twin: two chrome-finned cylinders in a V over the crankcase.
    b.bx((0.02, 0.36, 0.0), (0.42, 0.24, 0.24), [0.1, 0.1, 0.11]);
    for (dx, a) in [(-0.1f32, -0.5f32), (0.14, 0.5)] {
        let base = Vec3::new(0.02 + dx, 0.45, 0.0);
        let topc = base + Vec3::new(a.sin(), a.cos(), 0.0) * 0.28;
        b.body.tube(base, topc, 0.075, pick(b.near, 5, 10), c4(CHROME));
    }
    let pivot = Vec3::new(-0.2, 0.36, 0.0);
    for s in [-1.0f32, 1.0] {
        b.body.tube(pivot + Vec3::Z * s * 0.12, Vec3::new(d.xr, d.rr, s * (d.wr * 0.5 + 0.03)), 0.03, pick(b.near, 4, 6), c4(CHROME));
    }
    // Tank, seat, and the rear fender over the wheel.
    loft(&mut b.body, &[(-0.15, 0.78, 0.05, 0.1), (0.05, 0.82, 0.11, 0.16), (0.32, 0.84, 0.09, 0.13), (0.45, 0.82, 0.03, 0.06)], n, col);
    loft(&mut b.body, &[(-0.55, 0.7, 0.03, 0.12), (-0.35, 0.7, 0.05, 0.17), (-0.15, 0.74, 0.04, 0.11)], pick(b.near, 4, 8), [0.1, 0.06, 0.035]);
    let segs = pick(b.near, 3, 6);
    let fender: Vec<(f32, f32, f32, f32)> = (0..=segs).map(|k| { let a = 0.35 + k as f32 * 2.4 / segs as f32; let r = d.rr + 0.06; (d.xr + a.cos() * r * 0.98, d.rr + a.sin() * r, 0.02, 0.15) }).collect();
    let mut fender = fender;
    fender.reverse();
    loft(&mut b.body, &fender, pick(b.near, 4, 8), col);
    // Headlamp nacelle, the lamp and a pair of spots.
    let hl = Vec3::new(d.bar.0 + 0.12, d.bar.1 - 0.18, 0.0);
    blob(&mut b.body, hl, Vec3::new(0.1, 0.1, 0.1), pick(b.near, 5, 10), CHROME);
    b.lamp(hl.x + 0.1, hl.y, 0.0, 0.15, 0.15, 1.0, HEAD);
    // Pipes: two long chrome runs down the right side.
    for (y, dz) in [(0.3f32, 0.0f32), (0.42, 0.02)] {
        b.body.tube(Vec3::new(0.12, y + 0.08, 0.17 + dz), Vec3::new(d.xr - 0.25, y + 0.06, 0.2 + dz), 0.04, pick(b.near, 4, 8), c4(CHROME));
    }
    b.lamp(d.xr - d.rr - 0.06, 0.62, 0.0, 0.1, 0.05, -1.0, TAIL);
    indicators(b, (hl.x, hl.y - 0.02, 0.2), (d.xr - d.rr - 0.02, 0.6, 0.15));
    // Forward controls: the pegs out ahead of the engine.
    for s in [-1.0f32, 1.0].into_iter().filter(|_| b.near.is_some()) {
        b.body.tube(Vec3::new(d.foot.0, d.foot.1, s * 0.1), Vec3::new(d.foot.0, d.foot.1, s * (d.foot.2 + 0.04)), 0.015, 4, c4(CHROME));
    }
    if b.near.is_some() {
        // Pinstripe on the tank in the city's neon, unlit (paint).
        for s in [-1.0f32, 1.0] {
            b.body.decal(Vec3::new(0.15, 0.84, s * 0.162), Vec3::X, Vec3::Y, 0.35, 0.02, Vec3::Z * s, c4(mul(neon, 0.3)));
        }
        b.body.decal(Vec3::new(d.xr - d.rr - 0.05, 0.5, 0.0), Vec3::Z, Vec3::Y, 0.16, 0.1, -Vec3::X, c4(near::PLATE));
    }
}

/// A naked street bike: a trellis frame in the open, an angular tank, a
/// short stubby tail, an LED headlamp ring in neon and the engine bare.
fn naked(b: &mut B, d: &Dims, col: [f32; 3], neon: [f32; 3]) {
    let n = pick(b.near, 5, 12);
    engine(b, d, (0.02, 0.42), (0.46, 0.38, 0.28), [0.16, 0.16, 0.17]);
    // Trellis: tubes from the steering head back to the swingarm pivot.
    let head = Vec3::new(d.bar.0 - 0.08, d.bar.1 - 0.22, 0.0);
    let frame_col = [0.55, 0.08, 0.06];
    for s in [-1.0f32, 1.0] {
        let z = Vec3::Z * s * 0.13;
        b.body.tube(head + z * 0.5, Vec3::new(-0.2, 0.55, 0.0) + z, 0.018, pick(b.near, 4, 6), c4(frame_col));
        b.body.tube(head + z * 0.5 - Vec3::Y * 0.12, Vec3::new(-0.2, 0.42, 0.0) + z, 0.018, pick(b.near, 4, 6), c4(frame_col));
        if b.near.is_some() {
            b.body.tube(Vec3::new(0.12, 0.66, 0.0) + z, Vec3::new(-0.04, 0.44, 0.0) + z, 0.015, 6, c4(frame_col));
        }
    }
    // Tank with its shrouds, then seat and the short tail.
    loft(&mut b.body, &[(-0.2, 0.82, 0.06, 0.12), (0.0, 0.84, 0.12, 0.17), (0.22, 0.84, 0.1, 0.19), (0.34, 0.8, 0.04, 0.12)], n, col);
    loft(&mut b.body, &[(-0.78, 0.88, 0.03, 0.04), (-0.6, 0.86, 0.05, 0.09), (-0.2, 0.83, 0.04, 0.12)], pick(b.near, 4, 8), near::GRILLE);
    // Headlamp: a round lamp with a neon ring round it.
    let hl = Vec3::new(d.bar.0 + 0.13, d.bar.1 - 0.2, 0.0);
    blob(&mut b.body, hl, Vec3::new(0.07, 0.09, 0.09), pick(b.near, 4, 10), [0.08, 0.08, 0.09]);
    b.lamp(hl.x + 0.07, hl.y, 0.0, 0.1, 0.1, 1.0, HEAD);
    let segs = pick(b.near, 6, 12);
    let ring: Vec<Vec3> = (0..segs).map(|k| { let t = k as f32 / segs as f32 * std::f32::consts::TAU; hl + Vec3::new(0.068, 0.075 * t.sin(), 0.075 * t.cos()) }).collect();
    for k in 0..segs {
        b.lights.tube_capped(ring[k], ring[(k + 1) % segs], 0.008, 3, false, false, c4(neon));
    }
    b.lamp(-0.79, 0.88, 0.0, 0.08, 0.04, -1.0, TAIL);
    indicators(b, (hl.x - 0.02, hl.y, 0.14), (-0.74, 0.8, 0.12));
    // Underslung exhaust can.
    b.body.tube(Vec3::new(-0.1, 0.22, 0.06), Vec3::new(-0.38, 0.26, 0.12), 0.06, pick(b.near, 4, 8), c4(near::DARK_ALLOY));
    if b.near.is_some() {
        // Radiator in front of the engine, a hugger over the back wheel, the plate.
        b.bx((0.3, 0.5, 0.0), (0.05, 0.28, 0.3), near::GRILLE);
        b.body.decal(Vec3::new(-0.72, 0.62, 0.0), Vec3::Z, Vec3::Y, 0.16, 0.1, -Vec3::X, c4(near::PLATE));
        b.body.tube(Vec3::new(-0.72, 0.86, 0.0), Vec3::new(-0.72, 0.64, 0.0), 0.012, 4, c4(TRIM));
    }
}

/// An adventure bike: tall, a beak over the front wheel, a tall screen,
/// aluminium panniers and crash bars; spoked wheels and knobbly tyres.
fn adventure(b: &mut B, d: &Dims, col: [f32; 3]) {
    let n = pick(b.near, 5, 12);
    engine(b, d, (0.0, 0.48), (0.46, 0.36, 0.28), [0.2, 0.2, 0.21]);
    // Tank and side panels, the long flat seat, the rack.
    loft(&mut b.body, &[(-0.15, 0.86, 0.06, 0.13), (0.05, 0.88, 0.14, 0.2), (0.3, 0.9, 0.12, 0.19), (0.42, 0.9, 0.05, 0.12)], n, col);
    loft(&mut b.body, &[(-0.85, 0.94, 0.03, 0.12), (-0.5, 0.93, 0.04, 0.14), (-0.12, 0.92, 0.04, 0.13)], pick(b.near, 4, 8), near::GRILLE);
    // Beak: a high front mudguard pointing forward.
    loft(&mut b.body, &[(d.bar.0 - 0.02, d.bar.1 - 0.28, 0.06, 0.1), (d.bar.0 + 0.2, d.bar.1 - 0.36, 0.03, 0.08), (d.bar.0 + 0.32, d.bar.1 - 0.42, 0.01, 0.04)], pick(b.near, 4, 8), col);
    // Screen, tall.
    slope_quad(&mut b.body, (d.bar.0 + 0.08, d.bar.1 - 0.06), (d.bar.0 - 0.02, d.bar.1 + 0.26), 0.14, GLASS);
    // Panniers either side of the back wheel.
    for s in [-1.0f32, 1.0] {
        b.bx((d.xr + 0.12, 0.66, s * 0.27), (0.48, 0.36, 0.16), [0.48, 0.49, 0.5]);
        b.lights.boxed(Vec3::new(d.xr - 0.13, 0.7, s * 0.27), Vec3::new(0.02, 0.04, 0.12), 0.0, c4(TAIL));
    }
    // Crash bars round the engine (near).
    for s in [-1.0f32, 1.0].into_iter().filter(|_| b.near.is_some()) {
        b.body.tube(Vec3::new(0.28, 0.66, s * 0.14), Vec3::new(0.24, 0.32, s * 0.24), 0.012, 4, c4(TRIM));
    }
    let hl = Vec3::new(d.bar.0 + 0.12, d.bar.1 - 0.16, 0.0);
    b.lamps(hl.x, hl.y, 0.05, 0.07, 0.08, 1.0, HEAD);
    b.lamp(-0.88, 0.92, 0.0, 0.1, 0.04, -1.0, TAIL);
    indicators(b, (hl.x - 0.06, hl.y - 0.04, 0.17), (-0.82, 0.86, 0.13));
    // High exhaust on the right.
    b.body.tube(Vec3::new(-0.15, 0.4, 0.15), Vec3::new(-0.58, 0.68, 0.18), 0.05, pick(b.near, 4, 8), c4(near::ALLOY));
    if b.near.is_some() {
        b.bx((d.xr - 0.02, 0.98, 0.0), (0.36, 0.03, 0.26), TRIM);
        b.body.decal(Vec3::new(-0.86, 0.7, 0.0), Vec3::Z, Vec3::Y, 0.16, 0.1, -Vec3::X, c4(near::PLATE));
        // A pair of aux spot lamps on the crash bars.
        for s in [-1.0f32, 1.0] {
            blob(&mut b.body, Vec3::new(0.3, 0.5, s * 0.24), Vec3::splat(0.035), 6, TRIM);
            b.lamp(0.33, 0.5, s * 0.24, 0.05, 0.05, 1.0, mul(HEAD, 0.8));
        }
    }
}

/// The shared scooter body: a floorboard between the wheels, a leg-shield
/// apron up to the bars and the rear body under the seat.
fn scooter_body(b: &mut B, d: &Dims, col: [f32; 3], apron: &[(f32, f32, f32, f32)], rear: &[(f32, f32, f32, f32)]) {
    let n = pick(b.near, 5, 12);
    b.bx((d.foot.0 - 0.05, d.foot.1 - 0.03, 0.0), (0.5, 0.06, 0.32), [0.07, 0.07, 0.075]);
    loft(&mut b.body, apron, n, col);
    loft(&mut b.body, rear, n, col);
    // Engine and swingarm unit on the left of the back wheel.
    b.bx((d.xr + 0.25, d.rr + 0.02, -0.12), (0.5, 0.16, 0.12), [0.14, 0.14, 0.15]);
}

/// A delivery scooter: a modern angular body in the fleet's colour, a top
/// box with the fleet's lit sign on three sides, a phone on the bars.
fn delivery(b: &mut B, d: &Dims, col: [f32; 3], fleet: Option<([f32; 3], [f32; 3], [f32; 3])>) {
    let (accent, sign) = fleet.map_or((mul(col, 0.6), [2.0, 2.0, 2.0]), |l| (l.1, l.2));
    scooter_body(b, d, col, &[(0.2, 0.42, 0.12, 0.17), (0.42, 0.66, 0.3, 0.2), (0.52, 0.82, 0.22, 0.16), (0.55, 0.98, 0.07, 0.1)], &[(-0.86, 0.56, 0.05, 0.06), (-0.7, 0.52, 0.14, 0.16), (-0.3, 0.52, 0.18, 0.18), (-0.05, 0.48, 0.12, 0.15)]);
    loft(&mut b.body, &[(-0.6, 0.72, 0.025, 0.1), (-0.3, 0.74, 0.035, 0.15), (0.0, 0.72, 0.025, 0.13)], pick(b.near, 4, 8), near::GRILLE);
    // Top box on a rack over the back wheel.
    let bx = (-0.62, 1.03);
    b.bx((bx.0, bx.1, 0.0), (0.44, 0.42, 0.44), accent);
    for s in [-1.0f32, 1.0] {
        b.lights.decal(Vec3::new(bx.0, bx.1 + 0.02, s * 0.225), Vec3::X, Vec3::Y, 0.32, 0.22, Vec3::Z * s, c4(sign));
    }
    b.lights.decal(Vec3::new(bx.0 - 0.225, bx.1 + 0.02, 0.0), Vec3::Z, Vec3::Y, 0.32, 0.22, -Vec3::X, c4(sign));
    // LED face across the apron, the tail and the indicators.
    b.lamps(0.62, 0.76, 0.07, 0.1, 0.04, 1.0, HEAD);
    b.lamp(-0.88, 0.58, 0.0, 0.16, 0.04, -1.0, TAIL);
    indicators(b, (0.56, 0.72, 0.16), (-0.82, 0.6, 0.13));
    if b.near.is_some() {
        // A phone in its cradle on the bars, its screen lit.
        let ph = Vec3::new(d.bar.0 - 0.02, d.bar.1 + 0.08, 0.0);
        b.bx((ph.x, ph.y, ph.z), (0.02, 0.15, 0.08), TRIM);
        b.lights.decal(ph + Vec3::new(-0.012, 0.0, 0.0), Vec3::Z, Vec3::Y, 0.065, 0.13, -Vec3::X, c4([0.5, 0.8, 1.2]));
        b.body.decal(Vec3::new(-0.84, 0.42, 0.0), Vec3::Z, Vec3::Y, 0.14, 0.09, -Vec3::X, c4(near::PLATE));
    }
}

/// A Vespa-style classic: a curved steel apron with the horn cover, bulbous
/// cowls over the back wheel, a round headlamp on the bars, chrome trim.
fn vespa(b: &mut B, d: &Dims, col: [f32; 3]) {
    scooter_body(b, d, col, &[(0.22, 0.34, 0.06, 0.15), (0.4, 0.58, 0.28, 0.19), (0.5, 0.82, 0.18, 0.16), (0.48, 0.96, 0.05, 0.08)], &[(-0.88, 0.5, 0.06, 0.08), (-0.72, 0.5, 0.17, 0.22), (-0.4, 0.5, 0.2, 0.24), (-0.1, 0.46, 0.1, 0.13)]);
    // Front mudguard hugging the wheel.
    loft(&mut b.body, &[(d.xf - 0.2, d.rf + 0.12, 0.03, 0.08), (d.xf, d.rf + 0.2, 0.03, 0.1), (d.xf + 0.18, d.rf + 0.08, 0.02, 0.07)], pick(b.near, 4, 8), col);
    // Two-tone seat: tan.
    loft(&mut b.body, &[(-0.62, 0.74, 0.03, 0.1), (-0.32, 0.77, 0.04, 0.14), (-0.05, 0.75, 0.03, 0.12)], pick(b.near, 4, 8), [0.24, 0.14, 0.07]);
    // Headset with its round lamp, the horn cover's chrome flash.
    let hl = Vec3::new(d.bar.0 + 0.06, d.bar.1 - 0.02, 0.0);
    blob(&mut b.body, Vec3::new(d.bar.0, d.bar.1 - 0.01, 0.0), Vec3::new(0.1, 0.06, 0.14), pick(b.near, 4, 10), col);
    b.lamp(hl.x + 0.05, hl.y, 0.0, 0.11, 0.11, 1.0, HEAD);
    b.body.decal(Vec3::new(0.5, 0.72, 0.0), Vec3::Z, Vec3::Y, 0.05, 0.18, Vec3::X, c4(CHROME));
    b.lamp(-0.9, 0.56, 0.0, 0.1, 0.06, -1.0, TAIL);
    indicators(b, (hl.x, hl.y - 0.03, 0.15), (-0.85, 0.6, 0.15));
    if b.near.is_some() {
        for s in [-1.0f32, 1.0] {
            b.body.decal(Vec3::new(-0.42, 0.42, s * 0.245), Vec3::X, Vec3::Y, 0.55, 0.02, Vec3::Z * s, c4(CHROME));
        }
        b.body.decal(Vec3::new(-0.88, 0.4, 0.0), Vec3::Z, Vec3::Y, 0.14, 0.09, -Vec3::X, c4(near::PLATE));
        // A spare wheel's chrome carrier behind the seat.
        b.body.tube(Vec3::new(-0.66, 0.78, -0.12), Vec3::new(-0.66, 0.78, 0.12), 0.01, 4, c4(CHROME));
    }
}

/// An electric moped: boxy and clean, no exhaust, the battery under the
/// seat, a round LED headlamp with a neon halo, a light strip along the
/// side and a hub motor in the back wheel.
fn emoped(b: &mut B, d: &Dims, col: [f32; 3], neon: [f32; 3]) {
    scooter_body(b, d, col, &[(0.2, 0.36, 0.08, 0.15), (0.42, 0.62, 0.28, 0.18), (0.5, 0.86, 0.18, 0.15), (0.5, 0.98, 0.05, 0.08)], &[(-0.86, 0.54, 0.05, 0.08), (-0.7, 0.52, 0.15, 0.17), (-0.3, 0.52, 0.17, 0.17), (-0.05, 0.46, 0.1, 0.13)]);
    loft(&mut b.body, &[(-0.62, 0.72, 0.025, 0.1), (-0.3, 0.73, 0.035, 0.14), (0.0, 0.72, 0.025, 0.12)], pick(b.near, 4, 8), near::GRILLE);
    // Headlamp with its halo ring.
    let hl = Vec3::new(0.52, 0.86, 0.0);
    b.lamp(hl.x + 0.03, hl.y, 0.0, 0.12, 0.12, 1.0, HEAD);
    let segs = pick(b.near, 7, 14);
    let ring: Vec<Vec3> = (0..segs).map(|k| { let t = k as f32 / segs as f32 * std::f32::consts::TAU; hl + Vec3::new(0.035, 0.08 * t.sin(), 0.08 * t.cos()) }).collect();
    for k in 0..segs {
        b.lights.tube_capped(ring[k], ring[(k + 1) % segs], 0.01, 3, false, false, c4(neon));
    }
    // Light strip along each side and across the tail.
    for s in [-1.0f32, 1.0] {
        b.lights.decal(Vec3::new(-0.42, 0.55, s * 0.172), Vec3::X, Vec3::Y, 0.55, 0.025, Vec3::Z * s, c4(neon));
    }
    b.lamp(-0.88, 0.56, 0.0, 0.2, 0.035, -1.0, TAIL);
    indicators(b, (0.48, 0.72, 0.15), (-0.83, 0.58, 0.14));
    if b.near.is_some() {
        // Charging port cap and the plate.
        b.body.decal(Vec3::new(-0.2, 0.6, 0.175), Vec3::X, Vec3::Y, 0.06, 0.06, Vec3::Z, c4(near::GRILLE));
        b.body.decal(Vec3::new(-0.86, 0.42, 0.0), Vec3::Z, Vec3::Y, 0.14, 0.09, -Vec3::X, c4(near::PLATE));
    }
}
