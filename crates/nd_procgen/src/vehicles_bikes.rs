//! [r31-vehicles] Motorcycles and scooters: eight kinds, each on its real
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
//! Sizes (tire outside diameter, wheelbase, seat height): sport 0.60/0.62
//! m, 1.40 m, 0.83 m (Yamaha R6, Ninja 650); cruiser 0.66/0.64 m, 1.62 m,
//! 0.68 m (Harley Softail, Indian Scout); naked 0.60/0.62 m, 1.42 m, 0.82 m
//! (MT-07, Duke 790); adventure 0.74/0.68 m (21/18 inch), 1.52 m, 0.87 m
//! (Tenere 700, GS); Vespa 12 inch 0.48 m, 1.35 m, 0.79 m (Primavera);
//! low rider 0.68/0.70 m, 1.94 m, 0.56 m (a feet-forward cruiser);
//! delivery scooter 14 inch 0.54 m, 1.31 m, 0.76 m (PCX 125); electric
//! moped 0.52 m, 1.30 m, 0.76 m (NIU NQi).

use super::skin::{grid, hose, lerp, puff, turned, Curve};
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
    /// [r45-cars] The gangs' machine (`BodyType::AkiraBike`).
    LowRider,
}

impl BikeKind {
    pub const ALL: [BikeKind; 8] = [BikeKind::Sport, BikeKind::Cruiser, BikeKind::Naked, BikeKind::Adventure, BikeKind::Delivery, BikeKind::Vespa, BikeKind::EMoped, BikeKind::LowRider];

    pub fn label(self) -> &'static str {
        match self {
            BikeKind::Sport => "sport bike",
            BikeKind::Cruiser => "cruiser",
            BikeKind::Naked => "naked bike",
            BikeKind::Adventure => "adventure bike",
            BikeKind::Delivery => "delivery scooter",
            BikeKind::Vespa => "classic scooter",
            BikeKind::EMoped => "electric moped",
            BikeKind::LowRider => "low rider",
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
        BodyType::AkiraBike => Some(LowRider),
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
        BikeKind::LowRider => (BodyType::AkiraBike, VehicleClass::Expensive, 1, false, Livery::None),
    };
    let m = VehicleModel { body, class, paint, tuned, livery, ..Default::default() };
    debug_assert_eq!(bike_kind(&m), Some(kind));
    m
}

/// [r45] Where whoever rides a two-wheeler sits, what they hold and stand on
/// (body frame, the right side's), and what they wear for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Astride {
    /// The top of the seat under them.
    pub seat: Vec3,
    /// The middle of the grip.
    pub grip: Vec3,
    /// What the ball of the foot rests on, and whether that is a board, the
    /// whole sole flat on it.
    pub peg: Vec3,
    pub board: bool,
    /// How far the trunk leans ahead, at least (radians).
    pub lean: f32,
    pub wear: RiderWear,
}

/// A rider's helmet and jacket, in the colors of the bike: the same on the
/// riders drawn into the far and the near model and on the figure that sits
/// on the closest one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiderWear {
    /// The helmet's paint, and whether it shines (a cheap one is dull).
    pub helmet: [f32; 3],
    pub shiny: bool,
    pub jacket: [f32; 3],
    /// The line around the jacket and on the helmet, and whether the
    /// jacket's gives light.
    pub line: [f32; 3],
    pub lit: bool,
    /// Dressed for a motorcycle, leather and boots; on a scooter people wear
    /// their own pants and shoes.
    pub leathers: bool,
}

/// A kind's running gear and riding position (body frame).
struct Dims {
    /// Axles' x, tire radii and widths.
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
    // Wheelbase, radii, tire widths, then the rider; the wheelbase sits a
    // little behind the middle so the front's fork and lamp fit.
    let (wb, rf, rr, wf, wr, seat, bar, foot, lean) = match kind {
        BikeKind::Sport => (1.40, 0.30, 0.31, 0.12, 0.18, (-0.28, 0.83), (0.36, 0.86, 0.30), (-0.32, 0.40, 0.17), 0.9),
        BikeKind::Cruiser => (1.62, 0.33, 0.32, 0.13, 0.2, (-0.24, 0.68), (0.42, 1.06, 0.42), (0.56, 0.34, 0.3), -0.12),
        BikeKind::Naked => (1.42, 0.30, 0.31, 0.12, 0.18, (-0.24, 0.82), (0.36, 1.02, 0.38), (-0.22, 0.38, 0.17), 0.32),
        BikeKind::Adventure => (1.52, 0.37, 0.34, 0.09, 0.14, (-0.24, 0.87), (0.36, 1.14, 0.44), (-0.14, 0.44, 0.18), 0.16),
        BikeKind::Delivery => (1.31, 0.27, 0.27, 0.1, 0.12, (-0.26, 0.76), (0.4, 1.02, 0.34), (0.12, 0.3, 0.15), 0.06),
        BikeKind::Vespa => (1.35, 0.24, 0.24, 0.11, 0.11, (-0.26, 0.79), (0.44, 1.04, 0.33), (0.14, 0.3, 0.14), 0.02),
        BikeKind::EMoped => (1.30, 0.26, 0.26, 0.1, 0.11, (-0.24, 0.76), (0.4, 1.02, 0.33), (0.12, 0.3, 0.15), 0.04),
        BikeKind::LowRider => (1.94, 0.34, 0.35, 0.17, 0.23, (-0.46, 0.56), (0.0, 0.92, 0.33), (0.36, 0.30, 0.23), -0.05),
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

/// A smooth body lofted through sections `(x, y, ry, rz)` from end to end.
fn loft(m: &mut MeshData, secs: &[(f32, f32, f32, f32)], n: usize, col: [f32; 3]) {
    loft_at(m, 0.0, secs, n, col);
}

/// The same `z` off the middle. A near model's (eight sides and more) bends
/// from section to section instead of folding at each.
fn loft_at(m: &mut MeshData, z: f32, secs: &[(f32, f32, f32, f32)], n: usize, col: [f32; 3]) {
    let one_way = secs.windows(2).all(|w| w[1].0 > w[0].0 + 1e-3) || secs.windows(2).all(|w| w[1].0 < w[0].0 - 1e-3);
    let steps = if n < 8 || !one_way { 1 } else { (n / 4).min(4) };
    let of = |k: fn(&(f32, f32, f32, f32)) -> f32| Curve::new(&secs.iter().map(|s| (s.0, k(s))).collect::<Vec<_>>());
    let (y, ry, rz) = (of(|s| s.1), of(|s| s.2), of(|s| s.3));
    let mut rings: Vec<Vec<Vec3>> = Vec::with_capacity(secs.len() * steps);
    for (i, s) in secs.iter().enumerate() {
        rings.push(ell(s.0, s.1, s.2, s.3, n));
        let Some(e) = secs.get(i + 1) else { break };
        rings.extend((1..steps).map(|k| lerp(s.0, e.0, k as f32 / steps as f32)).map(|x| ell(x, y.at(x), ry.at(x), rz.at(x), n)));
    }
    rings.iter_mut().flatten().for_each(|p| p.z += z);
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

/// A wheel around its own axle (along z): a rounded tire, the rim open
/// between its lips, the spokes (`spokes` cast ones, forked toward the rim
/// where there are few, or laced wires), the hub, and a brake disc on the
/// left, in front on both sides. Built at the origin, for the near model to
/// turn.
#[allow(clippy::too_many_arguments)]
fn near_wheel_mesh(r: f32, w: f32, close: bool, spokes: usize, wire: bool, rim_col: [f32; 3], knobbly: bool, front: bool) -> MeshData {
    use std::f32::consts::TAU;
    let mut m = MeshData::default();
    let (sides, arc) = if close { (48, 14) } else { (24, 8) };
    let (a, side) = (w * 0.5, tire_height(w));
    let rim = r - side;
    let out = |th: f32| Vec3::new(th.cos(), th.sin(), 0.0);
    let rings: Vec<Vec<Vec3>> = (0..=sides)
        .map(|k| {
            let bump = if knobbly && k % 2 == 1 { 0.009 } else { 0.0 };
            (0..arc)
                .map(|i| {
                    let ph = i as f32 / arc as f32 * TAU;
                    out(k as f32 / sides as f32 * TAU) * (r - side * 0.5 + side * 0.5 * ph.cos() - bump * ph.cos().max(0.0)) + Vec3::Z * (a * 0.98 * ph.sin())
                })
                .collect()
        })
        .collect();
    m.strip(&rings, c4(TIRE));
    // The rim: a lip on either side and the band between them, seen from
    // within, through the spokes.
    let z = a * 0.66;
    turned(&mut m, Vec3::ZERO, Vec3::Z, &[(z, rim + 0.018, false), (z + 0.005, rim + 0.004, false), (z - 0.002, rim - 0.012, true), (0.002 - z, rim - 0.012, true), (-z - 0.005, rim + 0.004, false), (-z, rim + 0.018, false)], sides, c4(rim_col));
    let hub = (r * 0.12).min(rim * 0.3);
    turned(&mut m, Vec3::ZERO, Vec3::Z, &[(-a * 0.75, 0.0, true), (-a * 0.75, hub, true), (a * 0.75, hub, true), (a * 0.75, 0.0, true)], if close { 20 } else { 10 }, c4(near::ALLOY));
    if wire {
        // Laced from both ends of the hub, crossing on the way.
        let (n, thick) = if close { (36, 0.0024) } else { (16, 0.005) };
        for k in 0..n {
            let (th, s) = (k as f32 / n as f32 * TAU, if k % 2 == 0 { 1.0 } else { -1.0 });
            let lean = if k % 4 < 2 { 0.30 } else { -0.30 };
            hose(&mut m, &[(out(th + lean) * hub * 0.95 + Vec3::Z * s * a * 0.55, thick), (out(th) * (rim - 0.010), thick)], 4, false, c4(CHROME));
        }
    } else {
        let n = if close { 8 } else { 4 };
        for k in 0..spokes {
            let th = k as f32 / spokes as f32 * TAU + 0.3;
            if spokes > 7 {
                hose(&mut m, &[(out(th) * hub * 0.9, 0.013), (out(th) * rim * 0.7, 0.010), (out(th) * (rim - 0.008), 0.012)], n, false, c4(rim_col));
                continue;
            }
            let fork = out(th) * rim * 0.42;
            hose(&mut m, &[(out(th) * hub * 0.9, 0.019), (fork, 0.015)], n, true, c4(rim_col));
            for off in [-0.21f32, 0.21] {
                hose(&mut m, &[(fork, 0.013), (out(th + off) * (rim - 0.008), 0.011)], n, false, c4(rim_col));
            }
        }
    }
    for s in if front { &[-1.0f32, 1.0][..] } else { &[-1.0] } {
        let z = s * (z + 0.012);
        let (r0, r1) = (rim * 0.50, rim * 0.78);
        turned(&mut m, Vec3::ZERO, Vec3::Z, &[(z - 0.0025, r0, true), (z - 0.0025, r1, true), (z + 0.0025, r1, true), (z + 0.0025, r0, true)], sides, c4(near::DISC));
        for k in 0..5 {
            let th = k as f32 / 5.0 * TAU;
            hose(&mut m, &[(out(th) * hub * 0.8 + Vec3::Z * z, 0.006), (out(th + 0.25) * (r0 + 0.006) + Vec3::Z * z, 0.005)], 4, false, c4(near::DARK_ALLOY));
        }
    }
    m
}

/// How far a tire `w` wide stands out from its rim.
fn tire_height(w: f32) -> f32 {
    w * 0.5 + 0.025
}

/// A fender wrapped over a tire (axle `at`, radius `r`, `w` wide) from the
/// angle `a.0` to `a.1` up from straight ahead.
fn hugger(m: &mut MeshData, at: Vec2, r: f32, w: f32, a: (f32, f32), n: usize, col: [f32; 3]) {
    let arch: Vec<(f32, f32)> = (0..=8).map(|i| lerp(-1.45, 1.45, i as f32 / 8.0)).map(|p| (p.sin() * (w * 0.5 + 0.016), r + 0.020 - 0.055 * (1.0 - p.cos()))).collect();
    let ring: Vec<(f32, f32)> = arch.iter().copied().chain(arch.iter().rev().map(|&(z, h)| (z * 0.95, h - 0.006))).collect();
    let rings: Vec<Vec<Vec3>> = (0..=n)
        .map(|k| {
            let (s, c) = lerp(a.0, a.1, k as f32 / n as f32).sin_cos();
            ring.iter().map(|&(z, h)| Vec3::new(at.x + c * h, at.y + s * h, z)).collect()
        })
        .collect();
    m.strip(&rings, c4(col));
}

/// The plate behind a bike's tail (near models): `c` its middle in the side
/// view, held by a bracket from `tail`, with a small lamp over it.
fn number_plate(b: &mut B, c: Vec2, tail: Vec2) {
    let out = Vec3::new(-0.94, 0.34, 0.0).normalize();
    let up = Vec3::new(out.y, -out.x, 0.0);
    let (c, tail) = (c.extend(0.0), tail.extend(0.0));
    let (w, h) = (0.21, 0.078);
    face::plate_at(&mut b.body, c, out, (w, h), near::look_hash(b.m));
    for z in [-0.035f32, 0.035].map(|z| Vec3::Z * z) {
        let back = c - out * 0.012;
        hose(&mut b.body, &[(tail + z * 0.7, 0.010), (back + up * (h * 0.5 + 0.02) + z, 0.009), (back - up * h * 0.2 + z, 0.008)], 6, true, c4(TRIM));
    }
    puff(&mut b.body, c + up * (h * 0.5 + 0.022) + out * 0.006, glam::Quat::IDENTITY, Vec3::new(0.018, 0.010, 0.036), 0.006, 1, c4(TRIM));
}

/// A round headlamp of radius `r` at `c`, looking ahead.
fn round_lamp(b: &mut B, c: Vec3, r: f32) {
    let Some(d) = b.near else {
        b.lamp(c.x, c.y, c.z, r * 2.0, r * 2.0, 1.0, HEAD);
        return;
    };
    turned(&mut b.body, c, Vec3::X, &[(-0.055, r * 0.55, false), (-0.030, r * 0.98, false), (0.004, r * 1.12, false), (0.016, r * 1.10, true), (0.018, r * 1.02, true), (0.006, r * 0.98, false)], if d.close() { 28 } else { 14 }, c4(CHROME));
    if d.close() {
        face::bowl(&mut b.body, &mut b.lights, c + Vec3::X * 0.004, Vec3::X, r * 0.92, HEAD);
        turned(&mut b.glass, c, Vec3::X, &[(0.012, r * 1.02, false), (0.019, r * 0.70, false), (0.022, 0.0, false)], 24, face::cover([0.02, 0.022, 0.025], 0.05));
    } else {
        face::dot(&mut b.lights, c + Vec3::X * 0.012, Vec3::X, r * 0.95, 12, HEAD);
    }
}

impl B<'_> {
    /// A wheel at `x` (radius `r`, tire `w` wide): the near model's turns
    /// on its own, the far one is in the body.
    fn bike_wheel(&mut self, x: f32, r: f32, w: f32, spokes: usize, wire: bool, rim_col: [f32; 3], knobbly: bool) {
        match self.near {
            Some(d) => {
                let mesh = near_wheel_mesh(r, w, d.close(), spokes, wire, rim_col, knobbly, x > 0.0);
                self.own_wheel(Vec3::new(x, r, 0.0), r, mesh);
            }
            None => {
                self.note_axle(Vec3::new(x, r, 0.0));
                self.body.pipe(Vec2::new(x, 0.0), Vec2::Y, w, r, r, 10, c4(TIRE));
                for s in [-1.0f32, 1.0] {
                    let ring: Vec<Vec3> = MeshData::ngon(Vec2::new(x, r), r * 0.66, 8, 0.0, 0.0).into_iter().map(|p| Vec3::new(p.x, p.z, s * (w * 0.5 + 0.004))).collect();
                    self.body.cap(&ring, Vec3::Z * s, c4(rim_col));
                }
            }
        }
    }

}

/// Ring sides for a part: rounder near, twice as round up close.
fn pick(d: Option<NearDetail>, far: usize, near: usize) -> usize {
    match d {
        None => far,
        Some(d) if d.close() => near * 2,
        Some(_) => near,
    }
}

// ── the rider ───────────────────────────────────────────────────────────────

/// Jacket, trousers and boots of a rider.
const JACKET: [f32; 3] = [0.07, 0.07, 0.085];
const TROUSERS: [f32; 3] = [0.05, 0.055, 0.07];
const BOOT: [f32; 3] = [0.02, 0.02, 0.022];
const SKIN_GLOVE: [f32; 3] = [0.025, 0.025, 0.028];

/// A full-face helmet around `c`, `n` sides to its half: a shell longer
/// than it is wide with the chin drawn forward, open below, a dark visor
/// bent around its front and a flash of `accent` on either side.
fn helmet(m: &mut MeshData, c: Vec3, n: usize, col: [f32; 3], accent: [f32; 3]) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let size = Vec3::new(0.137, 0.137, 0.118);
    // A place `out` off the shell and the way it faces, by its angles up
    // from the middle and around from straight ahead.
    let at = |up: f32, side: f32, out: f32| -> (Vec3, Vec3) {
        let d = Vec3::new(up.cos() * side.cos(), up.sin(), up.cos() * side.sin());
        let face = (d / size).normalize();
        let chin = 0.030 * side.cos().max(0.0).powi(2) * (1.0 - ((up + 0.60) / 0.46).abs()).max(0.0);
        (c + d * size + Vec3::X * chin + face * out, face)
    };
    let mut patch = |up: (f32, f32), side: (f32, f32), (i, j): (usize, usize), out: f32, col: [f32; 3]| {
        let rows: Vec<Vec<(Vec3, Vec3)>> = (0..=i).map(|a| (0..=j).map(|b| at(lerp(up.0, up.1, a as f32 / i as f32), lerp(side.0, side.1, b as f32 / j as f32), out)).collect()).collect();
        grid(m, &rows, c4(col));
    };
    patch((-0.98, FRAC_PI_2), (-PI, PI), (n + 2, n * 2), 0.0, col);
    patch((-0.17, 0.45), (-1.32, 1.32), (4, n), 0.003, GLASS);
    for s in [-1.0f32, 1.0] {
        patch((-0.34, 0.04), (s * 1.75, s * 2.7), (2, 6), 0.002, accent);
    }
}

/// A rider astride: hips on the seat, hands on the grips, feet on the pegs
/// (or the floorboard), the torso leaning `lean` forward; a full-face
/// helmet, and a line on the jacket (lit where it gives light: a reflective
/// or neon trim). Up close a figure of its own sits there ([`Astride`]).
fn rider(b: &mut B, d: &Dims, &RiderWear { helmet: shell, jacket, line: accent, lit, .. }: &RiderWear) {
    let (n, near) = (pick(b.near, 4, 8), b.near.is_some());
    let hip = Vec3::new(d.seat.0, d.seat.1 + 0.09, 0.0);
    let up = Vec3::new(d.lean.sin(), d.lean.cos(), 0.0);
    let back = Vec3::new(-up.y, up.x, 0.0);
    let shoulder = hip + up * 0.5;
    // Torso: how far up from the hips, half its width and its depth.
    let torso: &[(f32, f32, f32)] = if near { &[(-0.09, 0.120, 0.085), (0.0, 0.160, 0.115), (0.10, 0.158, 0.112), (0.19, 0.150, 0.105), (0.33, 0.176, 0.124), (0.43, 0.184, 0.114), (0.49, 0.140, 0.092), (0.525, 0.078, 0.072), (0.560, 0.068, 0.066)] } else { &[(0.0, 0.15, 0.11), (0.28, 0.17, 0.12), (0.46, 0.19, 0.10), (0.53, 0.08, 0.06)] };
    b.body.strip(&torso.iter().map(|&(t, w, h)| ring_round(hip + up * t, up, (w, h), Vec3::Z, n + 1)).collect::<Vec<_>>(), c4(jacket));
    // Head up and looking ahead, whatever the torso does.
    let head = shoulder + up * 0.06 + Vec3::new(0.045 + 0.05 * d.lean.max(0.0), 0.115, 0.0);
    let trim = c4(if lit { accent } else { mul(accent, 0.3) });
    if near {
        limb(&mut b.body, shoulder, head - Vec3::Y * 0.05, 0.062, 0.058, n, [0.022, 0.022, 0.026]);
        helmet(&mut b.body, head, n, shell, mul(accent, 0.3));
        // A line across the back, around from side to side.
        let line: Vec<(Vec3, f32)> = (0..=8).map(|k| lerp(-0.95, 0.95, k as f32 / 8.0)).map(|a| (hip + up * 0.36 + Vec3::Z * a.sin() * 0.180 + back * a.cos() * 0.125, 0.006)).collect();
        hose(&mut b.lights, &line, 5, true, trim);
    } else {
        blob(&mut b.body, head, Vec3::new(0.155, 0.15, 0.135), 5, shell);
        b.body.decal(head + Vec3::new(0.15, 0.0, 0.0), Vec3::Z, Vec3::Y, 0.17, 0.07, Vec3::X, c4(GLASS));
        b.lights.decal(hip + up * 0.3 + back * 0.125, Vec3::Z, up, 0.3, 0.03, back, trim);
    }
    for s in [-1.0f32, 1.0] {
        let z = Vec3::Z * s;
        // Arm: shoulder to grip, elbow out and down.
        let sh = shoulder + z * 0.18 - up * 0.03;
        let grip = Vec3::new(d.bar.0, d.bar.1, s * d.bar.2);
        let (elbow, hand) = bend(sh, grip, 0.3, 0.3, z * 0.6 - Vec3::Y * 0.5 - Vec3::X * 0.3);
        limb(&mut b.body, sh, elbow, 0.058, 0.048, n, jacket);
        limb(&mut b.body, elbow, hand, 0.048, 0.036, n, jacket);
        // Leg: hip to foot, knee forward and up.
        let hp = hip + z * 0.1;
        let foot = Vec3::new(d.foot.0, d.foot.1 + 0.04, s * d.foot.2);
        let (knee, ankle) = bend(hp, foot, 0.46, 0.46, Vec3::new(0.7, 0.6, 0.15 * s));
        limb(&mut b.body, hp, knee, 0.085, 0.064, n, TROUSERS);
        limb(&mut b.body, knee, ankle, 0.062, 0.050, n, TROUSERS);
        if !near {
            b.bx((ankle.x + 0.06, ankle.y - 0.02, ankle.z), (0.24, 0.09, 0.1), BOOT);
            continue;
        }
        // The joints, padded; the glove around the grip; the boot on a sole.
        for (at, r, col) in [(sh, Vec3::new(0.074, 0.070, 0.066), jacket), (elbow, Vec3::splat(0.053), mul(jacket, 0.8)), (hp, Vec3::new(0.095, 0.092, 0.088), TROUSERS), (knee, Vec3::splat(0.069), mul(TROUSERS, 0.7)), (hand, Vec3::new(0.048, 0.040, 0.050), SKIN_GLOVE), (ankle, Vec3::splat(0.054), BOOT)] {
            blob(&mut b.body, at, r, n, col);
        }
        loft_at(&mut b.body, ankle.z, &[(ankle.x - 0.075, ankle.y - 0.018, 0.026, 0.026), (ankle.x - 0.045, ankle.y - 0.012, 0.046, 0.043), (ankle.x + 0.03, ankle.y - 0.010, 0.052, 0.046), (ankle.x + 0.11, ankle.y - 0.024, 0.036, 0.049), (ankle.x + 0.18, ankle.y - 0.036, 0.022, 0.042), (ankle.x + 0.205, ankle.y - 0.040, 0.012, 0.022)], n, BOOT);
        b.bx((ankle.x + 0.065, ankle.y - 0.058, ankle.z), (0.25, 0.016, 0.084), near::GRILLE);
        // The jacket's line down the outside of each arm.
        let along = (elbow - sh).normalize_or(Vec3::X);
        let side = (z - along * z.dot(along)).normalize_or(z);
        hose(&mut b.lights, &[(sh + along * 0.05 + side * 0.057, 0.005), (elbow - along * 0.03 + side * 0.050, 0.005)], 5, true, trim);
    }
}

// ── the bikes ───────────────────────────────────────────────────────────────

/// Draw a motorcycle or scooter in `col` (its paint, or its fleet's colour).
pub(super) fn bike(b: &mut B, col: [f32; 3]) {
    let m = *b.m;
    let Some(kind) = bike_kind(&m) else { return };
    let d = dims(kind);
    // A classic scooter in pastel: the paint mixed toward cream.
    // The low riders are red, all of them.
    let col = match kind {
        BikeKind::Vespa => mix(col, [0.86, 0.83, 0.72], 0.35),
        BikeKind::LowRider => [0.42, 0.012, 0.012],
        _ => col,
    };
    let neon = at(&b.pal.vehicle_neon, m.paint as usize);
    let fleet = livery_colors(m.livery, m.paint, b.pal);
    // Wheels.
    let rim_col = match kind {
        BikeKind::Sport if m.class == VehicleClass::Expensive => [0.55, 0.38, 0.08],
        BikeKind::Naked => mul(neon, 0.25),
        BikeKind::Cruiser | BikeKind::Vespa => CHROME,
        BikeKind::Adventure | BikeKind::LowRider => near::ALLOY,
        _ => near::DARK_ALLOY,
    };
    let (spokes, wire) = match kind {
        BikeKind::Cruiser | BikeKind::Adventure => (0, true),
        BikeKind::Sport | BikeKind::Naked => (5, false),
        BikeKind::Vespa => (5, false),
        BikeKind::LowRider => (11, false),
        _ => (6, false),
    };
    b.bike_wheel(d.xf, d.rf, d.wf, spokes, wire, rim_col, kind == BikeKind::Adventure);
    b.bike_wheel(d.xr, d.rr, d.wr, spokes, wire, rim_col, kind == BikeKind::Adventure);
    // Front fork up from the axle to the bars (raked), and the bars.
    let top = Vec3::new(d.bar.0 - 0.06, d.bar.1 - 0.06, 0.0);
    let fork_col = if matches!(kind, BikeKind::Cruiser) { CHROME } else if kind.scooter() { mul(col, 0.9) } else { [0.55, 0.42, 0.12] };
    // (The low rider's front wheel hangs in an arm under the nose.)
    for s in [-1.0f32, 1.0].into_iter().filter(|_| kind != BikeKind::LowRider) {
        let z = s * (d.wf * 0.5 + 0.03);
        b.body.tube(Vec3::new(d.xf, d.rf, z), Vec3::new(top.x, top.y, z * 0.9), if kind.scooter() { 0.025 } else { 0.03 }, pick(b.near, 4, 8), c4(fork_col));
    }
    b.body.tube(Vec3::new(d.bar.0, d.bar.1, -d.bar.2), Vec3::new(d.bar.0, d.bar.1, d.bar.2), 0.014, pick(b.near, 3, 6), c4(TRIM));
    // What it stands on, over the fork's tops (near). It hung 8 cm over them.
    for s in [-1.0f32, 1.0].into_iter().filter(|_| b.near.is_some() && !kind.scooter() && kind != BikeKind::LowRider) {
        let z = s * (d.wf * 0.5 + 0.03) * 0.9;
        b.body.tube(Vec3::new(top.x, top.y, z), Vec3::new(d.bar.0, d.bar.1, z), 0.018, pick(b.near, 4, 6), c4(TRIM));
    }
    // Grips (near).
    for s in [-1.0f32, 1.0].into_iter().filter(|_| b.near.is_some()) {
        b.body.tube(Vec3::new(d.bar.0, d.bar.1, s * (d.bar.2 - 0.12)), Vec3::new(d.bar.0, d.bar.1, s * (d.bar.2 + 0.01)), 0.02, pick(b.near, 4, 6), c4(near::GRILLE));
    }
    if b.near.is_some() {
        // The brakes' calipers, behind the fork, and a fender over the
        // front wheel where the body does not reach.
        let rim = d.rf - tire_height(d.wf);
        for s in [-1.0f32, 1.0] {
            let at = Vec3::new(d.xf - rim * 0.50, d.rf + rim * 0.42, s * (d.wf * 0.33 + 0.012));
            puff(&mut b.body, at, glam::Quat::from_rotation_z(0.87), Vec3::new(0.052, 0.026, 0.020), 0.007, 1, c4(if matches!(kind, BikeKind::Sport | BikeKind::Naked) { [0.55, 0.38, 0.08] } else { near::DARK_ALLOY }));
        }
        let reach = match kind {
            BikeKind::Sport | BikeKind::Naked => Some((0.55, 2.55)),
            BikeKind::Cruiser => Some((0.45, 2.85)),
            BikeKind::Delivery | BikeKind::EMoped => Some((0.60, 2.40)),
            _ => None,
        };
        if let Some(reach) = reach {
            hugger(&mut b.body, Vec2::new(d.xf, d.rf), d.rf, d.wf, reach, pick(b.near, 0, 8), if kind == BikeKind::Naked { near::GRILLE } else { col });
        }
    }
    match kind {
        BikeKind::Sport => sport(b, &d, col, neon),
        BikeKind::Cruiser => cruiser(b, &d, col, neon),
        BikeKind::Naked => naked(b, &d, col, neon),
        BikeKind::Adventure => adventure(b, &d, col),
        BikeKind::Delivery => delivery(b, &d, col, fleet),
        BikeKind::Vespa => vespa(b, &d, col),
        BikeKind::EMoped => emoped(b, &d, col, neon),
        BikeKind::LowRider => low_rider(b, &d, col),
    }
    // Foot pegs (a scooter has its board).
    for s in [-1.0f32, 1.0].into_iter().filter(|_| b.near.is_some() && !kind.scooter()) {
        let p = foot_rest(kind, &d);
        b.body.tube(Vec3::new(p.x, p.y, s * 0.10), Vec3::new(p.x, p.y, s * (p.z + 0.045)), PEG_R, 6, c4(if kind == BikeKind::Cruiser { CHROME } else { near::ALLOY }));
    }
    // Mirrors on stalks (near).
    if b.near.is_some() && !matches!(kind, BikeKind::Sport | BikeKind::LowRider) {
        for s in [-1.0f32, 1.0] {
            let base = Vec3::new(d.bar.0, d.bar.1, s * (d.bar.2 - 0.14));
            let head = base + Vec3::new(-0.04, 0.2, s * 0.06);
            b.body.tube(base, head, 0.008, 4, c4(TRIM));
            blob(&mut b.body, head + Vec3::Y * 0.02, Vec3::new(0.02, 0.045, 0.06), 6, TRIM);
            b.body.decal(head + Vec3::new(-0.022, 0.02, 0.0), Vec3::Z, Vec3::Y, 0.09, 0.06, -Vec3::X, c4(near::MIRROR));
        }
    }
    if m.boxed == 0 {
        let wear = rider_wear(b, kind, col, neon, fleet);
        if b.near.is_some_and(|n| n.close()) {
            b.astride = Some(astride(&b.body, &d, kind, wear));
        } else {
            rider(b, &d, &wear);
        }
    } else if b.near.is_some() {
        // Parked: up on its center stand, two legs with a bar between them.
        let foot = |s: f32| Vec3::new(-0.13, 0.012, s * 0.15);
        for s in [-1.0f32, 1.0] {
            hose(&mut b.body, &[(Vec3::new(-0.05, 0.27, s * 0.075), 0.014), (foot(s), 0.011), (foot(s) + Vec3::new(-0.05, 0.004, s * 0.012), 0.010)], 6, true, c4(near::GRILLE));
        }
        b.body.tube(foot(-1.0) + Vec3::Y * 0.06, foot(1.0) + Vec3::Y * 0.06, 0.009, 6, c4(near::GRILLE));
    }
    if kind == BikeKind::LowRider {
        b.underglow(2.3, 0.35, [2.0, 0.08, 0.06]);
    } else if m.tuned {
        b.underglow(1.5, 0.3, neon);
    }
    if m.wear >= 2 && b.detail {
        b.body.decal(Vec3::new(-0.1, 0.62, 0.17), Vec3::X, Vec3::Y, 0.3, 0.1, Vec3::Z, c4(RUST));
    }
}

/// Where its rider sits on the bike as drawn.
fn astride(bike: &MeshData, d: &Dims, kind: BikeKind, wear: RiderWear) -> Astride {
    let peg = foot_rest(kind, d);
    // (A foot on a peg is on top of it.)
    let peg = if kind.scooter() { peg } else { peg + Vec3::Y * PEG_R };
    // The seat gives way a little where they sit on it.
    let under: Vec<f32> = [(-0.05, 0.0), (0.0, -0.05), (0.0, 0.0), (0.0, 0.05), (0.05, 0.0)].iter().filter_map(|&(x, z)| top_at(bike, Vec2::new(d.seat.0 + x, z))).collect();
    let seat = if under.is_empty() { d.seat.1 } else { under.iter().sum::<f32>() / under.len() as f32 - 0.012 };
    Astride { seat: Vec3::new(d.seat.0, seat, 0.0), grip: Vec3::new(d.bar.0, d.bar.1, d.bar.2 - 0.055), peg, board: kind.scooter(), lean: d.lean, wear }
}

/// How thick a foot peg is.
const PEG_R: f32 = 0.014;

/// Where the ball of the right foot goes on the closest model: on a scooter's
/// board beside its middle, on a peg clear of the motor and the sills.
fn foot_rest(kind: BikeKind, d: &Dims) -> Vec3 {
    let (x, y, z) = d.foot;
    match kind {
        _ if kind.scooter() => Vec3::new(x - 0.05, y, 0.105),
        BikeKind::LowRider => Vec3::new(x, y, 0.30),
        _ => Vec3::new(x, y, z.max(0.205)),
    }
}

/// The highest a mesh reaches at a place, seen from above.
fn top_at(m: &MeshData, p: Vec2) -> Option<f32> {
    let at = |i: u32| Vec3::from(m.positions[i as usize]);
    m.indices
        .chunks_exact(3)
        .filter_map(|t| {
            let [a, b, c] = [at(t[0]), at(t[1]), at(t[2])];
            let flat = |v: Vec3| Vec2::new(v.x, v.z);
            let (e, f, q) = (flat(b - a), flat(c - a), p - flat(a));
            let area = e.perp_dot(f);
            let (u, v) = (q.perp_dot(f) / area, e.perp_dot(q) / area);
            (area.abs() > 1e-9 && u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| a.y + (b.y - a.y) * u + (c.y - a.y) * v)
        })
        .reduce(f32::max)
}

/// The jackets people go out on a scooter in: gray, navy, olive, wine, sand.
const STREET_JACKETS: [[f32; 3]; 5] = [JACKET, [0.030, 0.045, 0.100], [0.075, 0.078, 0.040], [0.110, 0.025, 0.030], [0.320, 0.250, 0.160]];

/// What the rider wears for the bike: the helmet in its color, the fleet's on
/// a delivery bike, plain on a cheap one; a neon trim on the jacket.
fn rider_wear(b: &B, kind: BikeKind, col: [f32; 3], neon: [f32; 3], fleet: Option<([f32; 3], [f32; 3], [f32; 3])>) -> RiderWear {
    let helmet = match (kind, fleet) {
        (BikeKind::Delivery, Some(l)) => l.1,
        _ if b.m.class == VehicleClass::Cheap => [0.32, 0.32, 0.33],
        _ if kind == BikeKind::Cruiser => [0.04, 0.04, 0.045],
        _ if kind == BikeKind::LowRider => [0.70, 0.70, 0.68],
        _ => mix(col, [1.0, 1.0, 1.0], 0.15),
    };
    let jacket = match (kind, fleet) {
        (BikeKind::Delivery, Some(l)) => mul(l.0, 0.6),
        _ if kind == BikeKind::Cruiser => [0.09, 0.06, 0.04],
        _ if kind.scooter() => STREET_JACKETS[b.m.paint as usize % STREET_JACKETS.len()],
        _ => JACKET,
    };
    let line = match (kind, fleet) {
        (BikeKind::Delivery, Some(l)) => l.2,
        _ => neon,
    };
    RiderWear { helmet, shiny: b.m.class != VehicleClass::Cheap, jacket, line, lit: kind != BikeKind::Cruiser, leathers: !kind.scooter() }
}

/// Turn signals: small amber lamps at each corner, on stalks.
fn indicators(b: &mut B, front: (f32, f32, f32), back: (f32, f32, f32)) {
    for s in [-1.0f32, 1.0] {
        for at in [front, back].map(|(x, y, z)| Vec3::new(x, y, s * z)) {
            let ahead = Vec3::X * at.x.signum();
            if b.near.is_none() {
                // (Its two faces that are ever seen.)
                b.lights.decal(at + ahead * 0.025, Vec3::Z, Vec3::Y, 0.05, 0.035, ahead, c4(AMBER));
                b.lights.decal(at + Vec3::Z * s * 0.025, Vec3::X, Vec3::Y, 0.05, 0.035, Vec3::Z * s, c4(AMBER));
                continue;
            }
            hose(&mut b.body, &[(at - Vec3::Z * s * (at.z.abs() - 0.02).min(0.12), 0.007), (at - ahead * 0.012, 0.009)], 6, false, c4(TRIM));
            puff(&mut b.body, at - ahead * 0.010, glam::Quat::IDENTITY, Vec3::new(0.018, 0.018, 0.029), 0.012, 1, c4(TRIM));
            puff(&mut b.lights, at + ahead * 0.006, glam::Quat::IDENTITY, Vec3::new(0.009, 0.014, 0.025), 0.007, 1, c4(mul(AMBER, 0.6)));
        }
    }
}

/// An engine block and the swingarm to the rear axle.
fn engine(b: &mut B, d: &Dims, c: (f32, f32), size: (f32, f32, f32), finish: [f32; 3]) {
    b.bx((c.0, c.1, 0.0), size, finish);
    if let Some(near) = b.near {
        // Round covers on both sides, fins across the front.
        let n = if near.close() { 28 } else { 12 };
        for (x, y, r) in [(-0.11, -0.06, 0.088), (0.09, -0.05, 0.068)] {
            let axis = Vec3::Z * (size.2 * 0.5);
            for s in [-1.0f32, 1.0] {
                turned(&mut b.body, Vec3::new(c.0 + x, c.1 + y, 0.0) + axis * s, Vec3::Z * s, &[(-0.01, r, false), (0.010, r * 0.97, false), (0.022, r * 0.80, true), (0.018, r * 0.42, true), (0.026, r * 0.36, false), (0.026, 0.0, false)], n, c4(near::STEEL));
            }
        }
        for k in 0..6 {
            b.bx((c.0 + 0.10, c.1 + 0.03 + k as f32 * 0.024, 0.0), (size.0 * 0.56, 0.007, size.2 + 0.028), mul(finish, 1.5));
        }
    }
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
    // Tank, the saddle's hollow behind it, then the tail.
    loft(&mut b.body, &[(-1.0, 0.92, 0.03, 0.04), (-0.82, 0.88, 0.07, 0.09), (-0.58, 0.83, 0.08, 0.12), (-0.40, 0.77, 0.06, 0.12), (-0.16, 0.77, 0.07, 0.13), (-0.02, 0.84, 0.12, 0.15), (0.22, 0.86, 0.11, 0.14), (0.38, 0.84, 0.06, 0.1)], n, col);
    // Seat (dark) in the hollow.
    loft(&mut b.body, &[(-0.54, 0.865, 0.020, 0.07), (-0.42, 0.835, 0.035, 0.115), (-0.24, 0.835, 0.040, 0.125), (-0.08, 0.865, 0.035, 0.10)], pick(b.near, 4, 8), near::GRILLE);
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
            let mirror = Vec3::new(0.50, 0.93, s * 0.25);
            hose(&mut b.body, &[(Vec3::new(0.48, 0.80, s * 0.10), 0.011), (mirror - Vec3::Z * s * 0.02, 0.008)], 6, false, c4(TRIM));
            blob(&mut b.body, mirror, Vec3::new(0.026, 0.032, 0.062), pick(b.near, 4, 8), col);
        }
        number_plate(b, Vec2::new(-0.985, 0.70), Vec2::new(-0.90, 0.86));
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
    round_lamp(b, hl + Vec3::X * 0.09, 0.080);
    // Pipes: two long chrome runs down the right side.
    for (y, dz) in [(0.3f32, 0.0f32), (0.42, 0.02)] {
        b.body.tube(Vec3::new(0.12, y + 0.08, 0.17 + dz), Vec3::new(d.xr - 0.25, y + 0.06, 0.2 + dz), 0.04, pick(b.near, 4, 8), c4(CHROME));
    }
    b.lamp(d.xr - d.rr - 0.06, 0.62, 0.0, 0.1, 0.05, -1.0, TAIL);
    indicators(b, (hl.x, hl.y - 0.02, 0.2), (d.xr - d.rr - 0.02, 0.6, 0.15));
    if b.near.is_some() {
        // Pinstripe on the tank in the city's neon, unlit (paint).
        for s in [-1.0f32, 1.0] {
            b.body.decal(Vec3::new(0.15, 0.84, s * 0.162), Vec3::X, Vec3::Y, 0.35, 0.02, Vec3::Z * s, c4(mul(neon, 0.3)));
        }
        number_plate(b, Vec2::new(d.xr - d.rr - 0.060, 0.495), Vec2::new(d.xr - d.rr - 0.02, 0.555));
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
    round_lamp(b, hl + Vec3::X * 0.06, 0.055);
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
        number_plate(b, Vec2::new(-0.82, 0.67), Vec2::new(-0.73, 0.85));
    }
}

/// An adventure bike: tall, a beak over the front wheel, a tall screen,
/// aluminum panniers and crash bars; spoked wheels and knobbly tires.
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
        number_plate(b, Vec2::new(-0.905, 0.73), Vec2::new(-0.82, 0.92));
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
    if b.near.is_some() {
        // What the seat stands on, and the cowl around the bars.
        b.bx((-0.32, d.seat.1 - 0.075, 0.0), (0.46, 0.11, 0.21), TRIM);
        blob(&mut b.body, Vec3::new(d.bar.0 + 0.07, d.bar.1 - 0.05, 0.0), Vec3::new(0.115, 0.075, 0.135), n, col);
    }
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
    if b.near.is_some() {
        // The rack: a rail under each side of the box, on two posts out of
        // the body, and a bar across at either end.
        let (y, ends) = (bx.1 - 0.22, [(-0.80, -0.77), (-0.44, -0.48)]);
        for s in [-1.0f32, 1.0] {
            b.body.tube(Vec3::new(ends[0].0, y, s * 0.13), Vec3::new(ends[1].0, y, s * 0.13), 0.011, 6, c4(near::GRILLE));
            for (up, down) in ends {
                b.body.tube(Vec3::new(up, y, s * 0.13), Vec3::new(down, 0.60, s * 0.11), 0.010, 6, c4(near::GRILLE));
            }
        }
        for (up, _) in ends {
            b.body.tube(Vec3::new(up, y, -0.13), Vec3::new(up, y, 0.13), 0.010, 6, c4(near::GRILLE));
        }
    }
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
        number_plate(b, Vec2::new(-0.935, 0.48), Vec2::new(-0.84, 0.55));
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
    if b.near.is_none() {
        blob(&mut b.body, Vec3::new(d.bar.0, d.bar.1 - 0.01, 0.0), Vec3::new(0.1, 0.06, 0.14), 4, col);
    }
    round_lamp(b, hl + Vec3::X * 0.045, 0.058);
    b.body.decal(Vec3::new(0.5, 0.72, 0.0), Vec3::Z, Vec3::Y, 0.05, 0.18, Vec3::X, c4(CHROME));
    b.lamp(-0.9, 0.56, 0.0, 0.1, 0.06, -1.0, TAIL);
    indicators(b, (hl.x, hl.y - 0.03, 0.15), (-0.85, 0.6, 0.15));
    if b.near.is_some() {
        for s in [-1.0f32, 1.0] {
            b.body.decal(Vec3::new(-0.42, 0.42, s * 0.245), Vec3::X, Vec3::Y, 0.55, 0.02, Vec3::Z * s, c4(CHROME));
        }
        number_plate(b, Vec2::new(-0.93, 0.43), Vec2::new(-0.86, 0.49));
        // A chrome rail around the back of the seat.
        let rail: Vec<(Vec3, f32)> = [(-0.50, 0.70, -0.13), (-0.66, 0.79, -0.12), (-0.70, 0.80, 0.0), (-0.66, 0.79, 0.12), (-0.50, 0.70, 0.13)].iter().map(|&(x, y, z)| (Vec3::new(x, y, z), 0.009)).collect();
        hose(&mut b.body, &rail, 6, true, c4(CHROME));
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
    round_lamp(b, hl + Vec3::X * 0.02, 0.062);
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
        number_plate(b, Vec2::new(-0.91, 0.44), Vec2::new(-0.84, 0.52));
    }
}

/// [r45-cars] The gangs' machine: long and low, the rider between the
/// wheels with their feet forward. A nose and a tail reach over the wheels
/// as two shells, joined by a sill along each side; the motor sits open
/// between them, and a line of light runs along the sills.
fn low_rider(b: &mut B, d: &Dims, col: [f32; 3]) {
    let (n, few, near) = (pick(b.near, 5, 12), pick(b.near, 4, 8), b.near.is_some());
    let glow = [2.6, 0.15, 0.1];
    // (From afar every other section, and nothing the rider hides.)
    let cut = |secs: &[(f32, f32, f32, f32)]| -> Vec<(f32, f32, f32, f32)> { secs.iter().enumerate().filter(|(i, _)| near || i % 2 == 0 || *i + 1 == secs.len()).map(|(_, s)| *s).collect() };
    // The motor's case, and an arm to each side of both wheels.
    loft(&mut b.body, &cut(&[(-0.60, 0.38, 0.06, 0.10), (-0.46, 0.38, 0.17, 0.16), (0.22, 0.38, 0.19, 0.17), (0.46, 0.41, 0.09, 0.12)]), few, [0.07, 0.07, 0.078]);
    for s in [-1.0f32, 1.0] {
        for (from, x, r, w) in [(Vec3::new(-0.52, 0.42, s * 0.12), d.xr, d.rr, d.wr), (Vec3::new(0.40, 0.46, s * 0.11), d.xf, d.rf, d.wf)] {
            let end = Vec3::new(x, r, s * (w * 0.5 + 0.04));
            if near {
                hose(&mut b.body, &[(from, 0.045), (Vec3::new(x + (from.x - x) * 0.45, r + 0.10, end.z), 0.036), (end, 0.030)], few, true, c4(near::ALLOY));
            } else {
                limb(&mut b.body, from, end, 0.045, 0.030, 3, near::ALLOY);
            }
        }
    }
    // The nose, from the rider's knees out over the front wheel.
    loft(&mut b.body, &cut(&[(0.20, 0.80, 0.06, 0.10), (0.36, 0.82, 0.115, 0.17), (0.66, 0.85, 0.115, 0.20), (0.96, 0.83, 0.092, 0.18), (1.20, 0.765, 0.078, 0.14), (1.36, 0.69, 0.055, 0.09), (1.42, 0.655, 0.025, 0.045)]), n, col);
    // The tail, a hump behind the seat and out over the back wheel.
    loft(&mut b.body, &cut(&[(-1.45, 0.88, 0.022, 0.05), (-1.30, 0.875, 0.055, 0.12), (-1.02, 0.86, 0.095, 0.17), (-0.80, 0.83, 0.13, 0.19), (-0.68, 0.79, 0.12, 0.17), (-0.63, 0.76, 0.07, 0.11)]), n, col);
    // The sills between them.
    for s in [-1.0f32, 1.0] {
        loft_at(&mut b.body, s * 0.175, &cut(&[(-0.80, 0.70, 0.04, 0.02), (-0.62, 0.55, 0.075, 0.042), (-0.30, 0.44, 0.080, 0.050), (0.12, 0.44, 0.080, 0.050), (0.42, 0.56, 0.085, 0.042), (0.58, 0.74, 0.06, 0.02)]), few, col);
        b.lights.decal(Vec3::new(-0.09, 0.435, s * 0.229), Vec3::X, Vec3::Y, 0.62, 0.018, Vec3::Z * s, c4(glow));
    }
    // A bucket seat.
    if near {
        loft(&mut b.body, &[(-0.70, 0.66, 0.05, 0.10), (-0.60, 0.565, 0.04, 0.15), (-0.42, 0.53, 0.032, 0.16), (-0.12, 0.545, 0.03, 0.13), (0.04, 0.57, 0.018, 0.08)], few, near::GRILLE);
    }
    // The bars' stem, and the screen in front of them.
    if near {
        limb(&mut b.body, Vec3::new(0.30, 0.84, 0.0), Vec3::new(d.bar.0, d.bar.1, 0.0), 0.030, 0.022, few, near::DARK_ALLOY);
    }
    loft(&mut b.body, &cut(&[(0.98, 0.90, 0.012, 0.04), (0.80, 0.945, 0.055, 0.12), (0.58, 0.985, 0.085, 0.155), (0.44, 1.005, 0.085, 0.155)]), n, GLASS);
    // Two slits in the nose, one across the tail.
    b.lamps(1.375, 0.70, 0.052, 0.075, 0.026, 1.0, HEAD);
    b.lamp(-1.455, 0.88, 0.0, 0.10, 0.024, -1.0, TAIL);
    indicators(b, (1.10, 0.74, 0.20), (-1.24, 0.80, 0.17));
    // Two flat pipes, low on the right.
    for y in [0.24f32, 0.33].into_iter().take(if near { 2 } else { 1 }) {
        limb(&mut b.body, Vec3::new(-0.30, y + 0.02, 0.20), Vec3::new(-0.98, y + 0.03, 0.235), 0.038, 0.044, pick(b.near, 4, 10), near::DARK_ALLOY);
    }
    if near {
        // White marks along the tail, bent with it.
        let wide = Curve::new(&[(-1.30, 0.12), (-1.02, 0.17), (-0.80, 0.19)]);
        for s in [-1.0f32, 1.0] {
            let row = |y: f32| (0..=5).map(|k| lerp(-1.14, -0.90, k as f32 / 5.0)).map(|x| (Vec3::new(x, y, s * (wide.at(x) + 0.0015)), Vec3::Z * s)).collect();
            grid(&mut b.body, &[row(0.845), row(0.880)], c4([0.72, 0.72, 0.70]));
        }
        // The dash behind the screen, gills in the nose, the motor's fins and
        // the plate.
        b.lights.decal(Vec3::new(0.432, 1.0, 0.0), Vec3::Z, Vec3::Y, 0.17, 0.06, -Vec3::X, c4([0.35, 0.8, 1.1]));
        for s in [-1.0f32, 1.0] {
            for k in 0..3 {
                let x = 0.60 + k as f32 * 0.075;
                b.body.decal(Vec3::new(x, 0.845, s * 0.2015), Vec3::new(0.35, 1.0, 0.0).normalize(), Vec3::new(-1.0, 0.35, 0.0).normalize(), 0.075, 0.016, Vec3::Z * s, c4(near::GRILLE));
            }
        }
        for k in 0..7 {
            let x = -0.34 + k as f32 * 0.075;
            b.bx((x, 0.36, 0.0), (0.018, 0.33, 0.37), near::DARK_ALLOY);
        }
        number_plate(b, Vec2::new(-1.43, 0.73), Vec2::new(-1.35, 0.85));
    }
}
