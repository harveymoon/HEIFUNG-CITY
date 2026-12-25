//! [r45-cars] What some cars wear over their coachwork: a pickup's bed, an
//! SUV's roof rails and skid plate, the exhaust, the lamp in the back
//! glass, a tuned car's wing, stripes and neon, rust on the worn; and flat
//! drawings (numbers, names) pressed onto the skin.

use super::coach::{Doors, Kit};
use super::form::Form;
use super::near::*;
use super::skin::*;
use super::*;
use std::f32::consts::{PI, TAU};

/// Everything a car wears that is not coachwork.
pub(super) fn dress(b: &mut B, k: &mut Kit, doors: Doors, col: [f32; 3]) {
    let m = *b.m;
    match m.body {
        BodyType::Pickup => bed(k, col),
        BodyType::Suv => rails(k, m.class),
        _ => {}
    }
    brake_lamp(k, &m);
    exhaust(k, &m);
    if m.tuned {
        tuned(b, k, doors, col);
    }
}

/// Lays a flat drawing of the side view (its points the car's own `x` and
/// `y`, its `z` how far one layer lies over another) onto the right side
/// (`s` 1) or the left (-1), `lift` off the skin that `at` finds.
pub(super) fn press(to: &mut MeshData, mut flat: MeshData, s: f32, lift: f32, at: impl Fn(Vec2) -> (Vec3, Vec3)) {
    let low = flat.positions.iter().map(|p| p[2] * s).fold(f32::MAX, f32::min);
    for (p, n) in flat.positions.iter_mut().zip(flat.normals.iter_mut()) {
        let (q, out) = at(Vec2::new(p[0], p[1]));
        let v = q + out * (lift + p[2] * s - low);
        *p = [v.x, v.y, v.z * s];
        *n = [out.x, out.y, out.z * s];
    }
    to.append(&flat);
}

/// A tube of light along the sills between the wheels.
pub(super) fn sill_light(lights: &mut MeshData, f: &Form, close: bool, c: [f32; 3]) {
    let (x0, x1) = (f.d.ax_r + f.arch + 0.03, f.d.ax_f - f.arch - 0.03);
    let n = if close { 10 } else { 3 };
    let pts: Vec<(Vec3, f32)> = (0..=n)
        .map(|i| lerp(x0, x1, i as f32 / n as f32))
        .map(|x| {
            let y = f.sill.at(x) + 0.030;
            (Vec3::new(x, y, f.half(x, y) + 0.004), 0.008)
        })
        .collect();
    let mut one = MeshData::default();
    hose(&mut one, &pts, if close { 6 } else { 4 }, true, c4(c));
    both(lights, &one);
}

/// A pickup's bed: the rail around it, liner, ribbed floor, the boxes over
/// the wheels, and the cab's back wall.
fn bed(k: &mut Kit, col: [f32; 3]) {
    let f = k.f;
    let CarDims { rx, hw, cab_r, ax_r, r, .. } = f.d;
    let (x0, x1, zi, floor) = (rx + 0.115, cab_r - 0.075, hw - 0.115, 0.62f32);
    let liner = part([0.026, 0.026, 0.027], kind::TRIM, 0.6);
    let cap = part(TRIM, kind::TRIM, 1.0);
    let g = k.g;
    let n = if k.close { 44 } else { 16 };
    let a0 = g.along(cab_r - 0.01);
    // From the cab along the side and around the tailgate to the middle: the
    // metal's edge, the cap's crown, the box's edge, the box's wall.
    let rim: Vec<[Vec3; 3]> = (0..=n)
        .map(|i| k.brow(lerp(a0, g.end(), i as f32 / n as f32)))
        .map(|p| {
            let q = Vec3::new(p.x.max(x0), p.y + 0.002, p.z.min(zi));
            [p, p.lerp(q, 0.5) + Vec3::Y * 0.007, q]
        })
        .collect();
    for w in rim.windows(2) {
        let up = |a: &[Vec3; 3]| {
            let out = (a[0] - a[2]).normalize_or(Vec3::Z);
            [(a[0], (Vec3::Y + out * 0.6).normalize()), (a[1], Vec3::Y), (a[2], (Vec3::Y - out * 0.6).normalize())]
        };
        let (a, b) = (up(&w[0]), up(&w[1]));
        for j in 0..2 {
            strip4(&mut k.body, [a[j], b[j], b[j + 1], a[j + 1]], cap);
        }
        let (a, b) = (w[0][2], w[1][2]);
        let (a, b) = (Vec3::new(a.x.min(x1), a.y, a.z), Vec3::new(b.x.min(x1), b.y, b.z));
        if a.distance(b) > 1e-4 {
            let inn = if (a.x - b.x).abs() < 1e-4 { Vec3::X } else { -Vec3::Z };
            let foot = |v: Vec3| Vec3::new(v.x, floor, v.z);
            strip4(&mut k.body, [(a, inn), (b, inn), (foot(b), inn), (foot(a), inn)], liner);
        }
    }
    // The floor's ribs run along it.
    let ribs = if k.close { 9 } else { 1 };
    let row = |z: f32, y: f32, n: Vec3| vec![(Vec3::new(x0, y, z), n), (Vec3::new(x1, y, z), n)];
    if k.close {
        let w = zi / ribs as f32;
        for i in 0..ribs {
            let z = i as f32 * w;
            let (lo, hi) = (floor, floor + 0.013);
            let side = Vec3::new(0.0, 0.5, 0.85);
            for v in [[row(z, hi, Vec3::Y), row(z + w * 0.5, hi, Vec3::Y)], [row(z + w * 0.5, hi, side), row(z + w * 0.58, lo, side)], [row(z + w * 0.58, lo, Vec3::Y), row(z + w * 0.92, lo, Vec3::Y)], [row(z + w * 0.92, lo, Vec3::new(0.0, 0.5, -0.85)), row(z + w, hi, Vec3::new(0.0, 0.5, -0.85))]] {
                grid(&mut k.body, &v, liner);
            }
        }
    } else {
        let v = [row(0.0, floor, Vec3::Y), row(zi, floor, Vec3::Y)];
        grid(&mut k.body, &v, liner);
    }
    wheel_box(&mut k.body, Vec2::new(ax_r, r + 0.012), f.arch, floor, (hw - super::coach::WELL - 0.006, zi), k.close, liner);
    // The box's front wall with its rail, and the cab's back behind it.
    let y1 = k.brow(a0).y;
    let paint = part(col, kind::PAINT, 0.8);
    strip4(&mut k.body, [(Vec3::new(x1, floor, 0.0), -Vec3::X), (Vec3::new(x1, floor, zi), -Vec3::X), (Vec3::new(x1, y1, zi), -Vec3::X), (Vec3::new(x1, y1, 0.0), -Vec3::X)], liner);
    puff(&mut k.whole, Vec3::new(x1 + 0.018, y1 - 0.012, 0.0), glam::Quat::IDENTITY, Vec3::new(0.024, 0.024, zi + 0.02), 0.010, 1, cap);
    let (yb, zb) = (f.back_y() + 0.05, f.glass_half(cab_r + 0.03, f.belt.at(cab_r)) + 0.01);
    // (Bowed as its glass is.)
    let back: Vec<Vec<(Vec3, Vec3)>> = lines(0.0, zb, if k.close { 0.12 } else { 0.4 }).into_iter().map(|z| [(0.5, f.back_y()), (yb, yb)].map(|(y, of)| (Vec3::new(f.back_x(of, z) - 0.003, y, z), -Vec3::X)).to_vec()).collect();
    grid(&mut k.body, &back, paint);
    // Between the two it is dark: out to the side's metal, and shut below.
    let zo = f.half(cab_r, 0.8).min(f.half(cab_r, y1 - 0.02)) - 0.012;
    let x = cab_r + 0.038;
    let q = |x: f32, y: f32, z: f32, n: Vec3| (Vec3::new(x, y, z), n);
    let step = f.back_x(f.back_y(), zb) - 0.003;
    grid(&mut k.body, &[0.5, y1 - 0.004].map(|y| vec![q(step, y, zb - 0.002, -Vec3::Z), q(x, y, zb, -Vec3::Z), q(x, y, zb, -Vec3::X), q(x, y, zo.max(zb), -Vec3::X)]), liner);
    strip4(&mut k.body, [q(x1, 0.55, 0.0, Vec3::Y), q(x, 0.55, 0.0, Vec3::Y), q(x, 0.55, zo, Vec3::Y), q(x1, 0.55, zo, Vec3::Y)], liner);
}

/// An SUV's roof rails, and the plate under its nose.
fn rails(k: &mut Kit, class: VehicleClass) {
    let f = k.f;
    let c = if class == VehicleClass::Expensive { part(CHROME, kind::CHROME, 1.0) } else { part(TRIM, kind::TRIM, 1.0) };
    let (x0, x1) = (f.d.roof_r + 0.16, f.d.roof_f - 0.14);
    let on = |x: f32, up: f32| {
        let z = f.gutter(x).z - 0.060;
        Vec3::new(x, f.roof_y(x, z) + up, z)
    };
    let n = if k.close { 14 } else { 5 };
    let bar: Vec<(Vec3, f32)> = (0..=n)
        .map(|i| i as f32 / n as f32)
        .map(|u| (on(lerp(x0, x1, u), 0.004 + 0.042 * step(0.0, 0.09, u) * step(1.0, 0.91, u)), 0.014))
        .collect();
    hose(&mut k.body, &bar, if k.close { 8 } else { 4 }, true, c);
    let mid = on((x0 + x1) * 0.5, 0.0);
    puff(&mut k.body, mid + Vec3::Y * 0.020, glam::Quat::IDENTITY, Vec3::new(0.05, 0.024, 0.010), 0.008, 1, c);
    let y0 = f.sill.at(f.d.fx);
    let plate = [open(0.0, y0 + 0.006), pt(0.36, y0 + 0.008), pt(0.31, y0 + 0.052), pt(0.0, y0 + 0.056)];
    k.wrap.panel(&mut k.body, &dense(&plate, k.seg), part([0.36, 0.365, 0.375], kind::ALLOY, 0.8), 0.007, k.close.then_some(Hem::lip(0.003, 0.008, None)), false);
}

/// The third brake lamp: on the shelf behind the back glass, or over it at
/// the roof's edge. Dark: nobody brakes all day.
fn brake_lamp(k: &mut Kit, m: &VehicleModel) {
    if !k.close {
        return;
    }
    let red = part([0.26, 0.010, 0.010], kind::GLOSS_BLACK, 0.9);
    let (at, half) = if matches!(m.body, BodyType::Sedan | BodyType::Coupe) {
        let x = k.f.back_foot(0.0) + 0.13;
        (Vec3::new(x, k.f.deck(x, 0.0) + 0.012, 0.0), Vec3::new(0.020, 0.014, 0.12))
    } else {
        (k.house.back_top() + Vec3::new(-0.012, 0.006, 0.0), Vec3::new(0.016, 0.010, 0.13))
    };
    puff(&mut k.whole, at, glam::Quat::IDENTITY, half, 0.008, 1, red);
}

/// A steel pipe under the back bumper (expensive cars have theirs in it,
/// `Tail::draw`; one in five runs on batteries).
fn exhaust(k: &mut Kit, m: &VehicleModel) {
    if !k.close || m.class == VehicleClass::Expensive || k.look % 5 == 0 {
        return;
    }
    let f = k.f;
    let at = Vec3::new(f.d.rx + 0.36, f.sill.at(f.d.rx) - 0.012, -0.44);
    turned(&mut k.whole, at, -Vec3::X, &[(0.0, 0.021, false), (0.24, 0.022, false), (0.285, 0.025, true), (0.286, 0.021, true), (0.16, 0.020, false)], 12, part([0.24, 0.235, 0.225], kind::ALLOY, 0.8));
    let ring: Vec<Vec3> = (0..10).map(|i| i as f32 / 10.0 * TAU).map(|t| at + Vec3::new(-0.18, t.sin() * 0.0205, t.cos() * 0.0205)).collect();
    fan(&mut k.whole, &ring, -Vec3::X, part(UNDER, kind::ROUGH, 0.1));
}

fn luma(c: [f32; 3]) -> f32 {
    c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722
}

/// A tuned car: a wrap in one of three designs, a wing, neon along the
/// sills, under the floor and around the rims.
fn tuned(b: &mut B, k: &mut Kit, doors: Doors, col: [f32; 3]) {
    let m = *b.m;
    let f = k.f;
    let CarDims { rx, fx, hw, ax_f, ax_r, r, ww, .. } = f.d;
    let neon = at(&b.pal.vehicle_neon, m.paint as usize);
    let wrap = if luma(col) > 0.25 { part(GLOSS_BLACK, kind::GLOSS_BLACK, 1.0) } else { part(mul(mix(neon.map(|v| v.min(1.0)), [1.0; 3], 0.2), 0.75), kind::PAINT, 1.0) };
    let g = k.g;
    let trunk = matches!(m.body, BodyType::Sedan | BodyType::Coupe);
    let off = 0.0012;
    match k.look / 7 % 3 {
        0 => {
            // Twin stripes over hood, roof and trunk.
            let (z0, z1) = (0.07, 0.21);
            let mut on = |sheet: usize, back: [f32; 2], front: [f32; 2]| {
                let ring = dense(&[open(back[0], z0), open(back[1], z1), open(front[1], z1), open(front[0], z0)], k.seg);
                let s = if sheet == 0 { &k.top } else { &k.roof };
                s.panel(&mut k.body, &ring, wrap, off, None, false);
            };
            let hood = [z0, z1].map(|z| f.screen_x(f.cowl, z) + 0.092);
            let nose = [z0, z1].map(|z| k.brow.iter().take_while(|v| v.0 < z).last().map_or(fx, |v| v.1.x) - 0.014);
            on(0, hood, nose);
            let (hf, hr) = (k.house.front_top(), k.house.back_top());
            on(1, [hr.x + 0.02; 2], [hf.x - 0.03; 2]);
            if trunk {
                let tail = [z0, z1].map(|z| k.brow.iter().rev().take_while(|v| v.0 > g.rear(z)).last().map_or(rx, |v| v.1.x) + 0.014);
                on(0, tail, [z0, z1].map(|z| f.back_foot(z) - 0.022));
            }
        }
        1 => {
            // Slashes across the front door.
            let (x0, x1) = (doors.bp + 0.06, doors.fd - 0.05);
            let (y0, y1) = (f.sill.at(0.0) + 0.14, f.belt.at(x0) - 0.055);
            for i in 0..3 {
                let x = x0 + 0.16 * i as f32;
                let (lean, w) = (0.40, 0.095);
                if x + lean + w < x1 {
                    let ring = [open(g.along(x), y0), open(g.along(x + w), y0), open(g.along(x + w + lean), y1), open(g.along(x + lean), y1)];
                    k.wrap.panel(&mut k.body, &dense(&ring, k.seg), wrap, off, None, false);
                }
            }
        }
        _ => {
            // A number in a white disc on the front door.
            let c = Vec2::new((doors.bp + doors.fd) * 0.5, lerp(f.sill.at(0.0) + 0.10, f.belt.at(0.0), 0.50));
            let ring: Vec<Pt> = (0..28).map(|i| i as f32 / 28.0 * TAU).map(|t| open(g.along(c.x + 0.165 * t.cos()), c.y + 0.165 * t.sin())).collect();
            k.wrap.panel(&mut k.body, &ring, part([0.62, 0.62, 0.60], kind::PAINT, 1.0), off, None, false);
            if k.close {
                let ink = [0.015, 0.015, 0.018];
                let paint = crate::logo::Paint { brand: ink, deep: ink, accent: ink, light: ink, dark: ink };
                let text = format!("{:02}", 3 + k.look % 95);
                for s in [1.0f32, -1.0] {
                    let mut flat = MeshData::default();
                    crate::logo::sign_line(&mut flat, Vec3::new(c.x, c.y, 0.0), Vec3::X * s, Vec3::Z * s, 0.24, 0.17, None, &text, &paint, crate::logo::Ink::Dark);
                    for v in &mut flat.colors {
                        *v = part(ink, kind::PAINT, 1.0);
                    }
                    press(&mut b.body, flat, s, off * 2.0, |q| k.wrap.at(Vec2::new(g.along(q.x), q.y)));
                }
            }
        }
    }
    // ── the wing: on stands over the trunk, a lip at the roof's edge ──
    let gloss = part(GLOSS_BLACK, kind::GLOSS_BLACK, 1.0);
    let id = glam::Quat::IDENTITY;
    let fine = if k.close { 2 } else { 1 };
    if trunk {
        let x = rx + 0.24;
        let (y, span) = (f.deck(x, 0.0), hw - 0.12);
        let h = 0.15;
        puff(&mut k.whole, Vec3::new(x - 0.03, y + h, 0.0), glam::Quat::from_rotation_z(-0.12), Vec3::new(0.130, 0.014, span), 0.013, fine, gloss);
        puff(&mut k.body, Vec3::new(x - 0.03, y + h + 0.004, span), id, Vec3::new(0.150, 0.045, 0.007), 0.006, 1, gloss);
        puff(&mut k.body, Vec3::new(x, y + h * 0.5 - 0.01, 0.40), glam::Quat::from_rotation_z(0.20), Vec3::new(0.050, h * 0.5 + 0.01, 0.009), 0.007, 1, gloss);
    } else {
        let e = k.house.back_top();
        let z = f.gutter(f.d.roof_r).z - 0.05;
        puff(&mut k.whole, e + Vec3::new(-0.055, 0.006, 0.0), glam::Quat::from_rotation_z(-0.05), Vec3::new(0.150, 0.016, z), 0.013, fine, gloss);
    }
    // ── neon ──
    sill_light(&mut b.lights, f, k.close, neon);
    b.underglow((fx - rx) * 0.85, hw * 1.05, neon);
    let rr = r * 0.685;
    for ax in [ax_f, ax_r] {
        let z = f.half(ax, r + f.arch + 0.022) - 0.012 - ww.min(0.29) * 0.05;
        let mut one = MeshData::default();
        turned(&mut one, Vec3::new(ax, r, z), Vec3::Z, &[(0.004, rr + 0.004, false), (0.007, rr, false), (0.004, rr - 0.004, false)], if k.close { 40 } else { 18 }, c4(mul(neon, 0.7)));
        both(&mut b.lights, &one);
    }
}

/// Rust, where it starts on a car: on the lips of the arches and along the
/// doors' lower edges. Each patch says in its light how deep in it a place
/// is; the paint shader eats it out unevenly from there, and leaves a rim
/// of the body's paint. So a patch keeps to one panel of painted metal:
/// between the gaps, off the plastic sills and bumpers (`cuts`: the line
/// along the top of each bumper, from the arch to the lamp), and off doors
/// that are not in the body's paint (`own`, left and right). One that finds
/// no room there (a hatchback's lamp comes close to its arch) is left out.
pub(super) fn rust(b: &mut B, k: &Kit, doors: Doors, cuts: [[Vec2; 2]; 2], own: [bool; 2], col: [f32; 3]) {
    let m = *b.m;
    let n = match (m.wear.min(2), m.class) {
        (0, _) => 0,
        (1, VehicleClass::Cheap) => 4,
        (1, VehicleClass::Mid) => 1,
        (1, _) => 0,
        (_, VehicleClass::Cheap) => 11,
        (_, VehicleClass::Mid) => 6,
        _ => 2,
    };
    for _ in 0..n {
        let s = if b.rng.random_bool(0.5) { 1.0f32 } else { -1.0 };
        let size = b.rng.random_range(0.05..0.13f32);
        let rear = b.rng.random_bool(0.65);
        let on_arch = b.rng.random_bool(0.65);
        let u = b.rng.random_range(0.0..1.0f32);
        let on = |q: Vec2| k.wrap.at(Vec2::new(k.g.along(q.x), q.y));
        // (The near model draws its gaps as lines, wider than they are.)
        let off = if k.close { 0.006 } else { 0.014 };
        if on_arch {
            let lip = Lip { off, ..Lip::of(k.f, doors, cuts, rear) };
            let c = Vec2::new(lip.at(u), 0.0);
            let room = wall(&b.body, lip.metal(c), Vec2::splat(0.35), col, s);
            rust_patch(&mut b.body, c, Vec2::new(1.6, 0.62) * size, k.close, col, s, |q| on_metal(&room, on(lip.metal(q))));
        } else if own[(s > 0.0) as usize] {
            let foot = Foot { off, ..Foot::of(k.f, doors, u) };
            let c = Vec2::new(foot.x, k.f.rocker(foot.x) + 0.012);
            let room = wall(&b.body, c, Vec2::splat(0.35), col, s);
            rust_patch(&mut b.body, c, Vec2::new(1.4, 0.75) * size, k.close, col, s, |q| on_metal(&room, on(foot.metal(q))));
        }
    }
}

/// The metal around a wheel's arch, front or rear.
struct Lip<'a> {
    f: &'a Form,
    doors: Doors,
    rear: bool,
    /// The axle, and where the arch runs on metal: its angles at the ends.
    ax: f32,
    ends: (f32, f32),
    /// How low the metal goes at the bumper's end: the bumper's top.
    cut: [Vec2; 2],
    /// How near rust comes to a gap.
    off: f32,
}

impl Lip<'_> {
    fn of(f: &Form, doors: Doors, cuts: [[Vec2; 2]; 2], rear: bool) -> Lip<'_> {
        let ax = if rear { f.d.ax_r } else { f.d.ax_f };
        let cut = cuts[rear as usize];
        let up = |y: f32| ((y - f.d.r - 0.012) / f.arch).clamp(-0.9, 0.9).asin() + 0.05;
        let ends = if rear { (up(f.rocker(ax + f.arch)), PI - up(cut[0].y)) } else { (up(cut[0].y), PI - up(f.rocker(ax - f.arch))) };
        Lip { f, doors, rear, ax, ends, cut, off: 0.0 }
    }

    /// Meters along the arch at `u` (0 to 1) of the way.
    fn at(&self, u: f32) -> f32 {
        lerp(self.ends.0, self.ends.1, lerp(0.08, 0.92, u)) * self.f.arch
    }

    /// Meters along the arch and out from its lip, as a place in the side
    /// view that is on the metal.
    fn metal(&self, q: Vec2) -> Vec2 {
        let (f, ax) = (self.f, self.ax);
        let (s, c) = (q.x / f.arch).clamp(self.ends.0, self.ends.1).sin_cos();
        // (Under the fuel flap there is little of it.)
        let room = if self.rear && (c * f.arch + 0.03).abs() < 0.11 { 0.028 } else { 0.066 };
        let r = f.arch + q.y.clamp(self.off, room);
        let p = Vec2::new(ax + c * r, f.d.r + 0.012 + s * r);
        let [a, b] = self.cut;
        let low = if (p.x > ax) == self.rear { f.rocker(p.x) } else { lerp(a.y, b.y, ((p.x - a.x) / (b.x - a.x)).clamp(0.0, 1.0)) };
        let y = p.y.max(low + self.off);
        // From the lamp's corner to the door.
        let door = if self.rear { self.doors.back(f, y) - self.off } else { self.doors.front(f, y) + self.off };
        let lamp = b.x + if self.rear { self.off } else { -self.off } * 2.0;
        Vec2::new(p.x.clamp(door.min(lamp), door.max(lamp)), y)
    }
}

/// The metal over the sill, on the door (or quarter panel) at `x`.
struct Foot<'a> {
    f: &'a Form,
    doors: Doors,
    x: f32,
    off: f32,
}

impl Foot<'_> {
    /// At `u` (0 to 1) of the way from the rear arch to the front one.
    fn of(f: &Form, doors: Doors, u: f32) -> Foot<'_> {
        Foot { f, doors, x: lerp(f.d.ax_r + f.arch + 0.12, f.d.ax_f - f.arch - 0.12, u), off: 0.0 }
    }

    fn metal(&self, q: Vec2) -> Vec2 {
        let (f, d) = (self.f, self.doors);
        let y = q.y.max(f.rocker(q.x) + self.off);
        let mid = d.mid(f, y);
        let (x0, x1) = if self.x > d.bp {
            (mid, d.front(f, y))
        } else if d.two {
            // (The quarter panel, up to the arch.)
            let dy = y - f.d.r - 0.012;
            (f.d.ax_r + (f.arch * f.arch - dy * dy).max(0.0).sqrt(), mid)
        } else {
            (d.back(f, y), mid)
        };
        Vec2::new(q.x.clamp(x0 + self.off, x1 - self.off), y)
    }
}

/// Walls of a truck, van or bed that rust: `n` patches over `x` by `y` of
/// the side view, wherever there is metal in color `col`.
pub(super) struct Worn {
    pub x: (f32, f32),
    pub y: (f32, f32),
    pub n: usize,
    pub col: [f32; 3],
    pub seed: u64,
}

/// Rust on the walls that asked for it ([`Worn`]), once the body stands:
/// each patch where all of it lies on flat metal in its color, with nothing
/// over it: not in front of a window, a wheel or the open air. Smaller and
/// smaller ones are tried until one fits.
pub(super) fn weather(b: &mut B) {
    let Some(d) = b.near else { return };
    for w in std::mem::take(&mut b.worn) {
        let all = (Vec2::new(w.x.0 + w.x.1, w.y.0 + w.y.1) * 0.5, Vec2::new(w.x.1 - w.x.0, w.y.1 - w.y.0) * 0.5 + Vec2::splat(0.3));
        let walls = [1.0f32, -1.0].map(|s| wall(&b.body, all.0, all.1, w.col, s));
        for k in 0..w.n {
            // (The near and the closest model try the same places.)
            let mut rng = rand_chacha::ChaCha8Rng::seed_from_u64(w.seed ^ (k as u64) << 32);
            let left = rng.random_bool(0.5);
            for shrink in 0..14 {
                let half = Vec2::new(rng.random_range(0.2..0.6f32), rng.random_range(0.1..0.3f32)) * 0.42 * 0.86f32.powi(shrink);
                let c = Vec2::new(rng.random_range(w.x.0..w.x.1), rng.random_range(w.y.0..w.y.1));
                let near: Vec<Face> = walls[left as usize].iter().filter(|f| f.meets(c, half)).copied().collect();
                let z = metal(&near, c).map_or(0.0, |v| v.0.z);
                let on = |q: Vec2| metal(&near, q).filter(|v| (v.0.z - z).abs() < 0.006);
                if rust_patch(&mut b.body, c, half, d.close(), w.col, if left { -1.0 } else { 1.0 }, on) {
                    break;
                }
            }
        }
    }
}

/// A face that looks out to the side, as if on the right one.
#[derive(Clone, Copy)]
struct Face {
    p: [Vec3; 3],
    n: [Vec3; 3],
    lo: Vec2,
    hi: Vec2,
    /// Whether it is metal in the color asked for.
    metal: bool,
}

impl Face {
    /// Whether it comes into the box `half` big around `c` of the side view.
    fn meets(&self, c: Vec2, half: Vec2) -> bool {
        self.hi.cmpgt(c - half).all() && self.lo.cmplt(c + half).all()
    }
}

/// The faces a patch within `half` of `c` in the side view could meet on
/// side `s`; metal is what is in color `col`.
fn wall(m: &MeshData, c: Vec2, half: Vec2, col: [f32; 3], s: f32) -> Vec<Face> {
    let out = Vec3::new(1.0, 1.0, s);
    m.indices
        .chunks_exact(3)
        .filter_map(|t| {
            let p = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]) * out);
            let n = [0, 1, 2].map(|k| Vec3::from(m.normals[t[k] as usize]) * out);
            let (lo, hi) = (p[0].min(p[1]).min(p[2]).truncate(), p[0].max(p[1]).max(p[2]).truncate());
            let own = m.colors[t[0] as usize];
            let f = Face { p, n, lo, hi, metal: (0..3).all(|k| (own[k] - col[k]).abs() < 1e-4) };
            (p[0].z > 0.0 && n[0].z > 0.2 && f.meets(c, half)).then_some(f)
        })
        .collect()
}

/// `v`, a place on a car's skin, if it is metal and nothing lies over it.
/// (The near model's panels are flatter than the skin they are cut from.)
fn on_metal(faces: &[Face], v: (Vec3, Vec3)) -> Option<(Vec3, Vec3)> {
    metal(faces, v.0.truncate()).filter(|m| (-0.004..0.013).contains(&(v.0.z - m.0.z))).map(|_| v)
}

/// The outermost of `faces` at `q` of the side view, if it is metal: the
/// place on it and the way it looks.
fn metal(faces: &[Face], q: Vec2) -> Option<(Vec3, Vec3)> {
    let mut best: Option<(f32, bool, Vec3)> = None;
    for f in faces {
        let [a, b, c] = f.p.map(|p| p.truncate() - q);
        let k = [b.perp_dot(c), c.perp_dot(a), a.perp_dot(b)];
        let sum = k[0] + k[1] + k[2];
        if sum.abs() < 1e-10 || k.iter().any(|x| x * sum < 0.0) {
            continue;
        }
        let k = k.map(|x| x / sum);
        let z = f.p[0].z * k[0] + f.p[1].z * k[1] + f.p[2].z * k[2];
        if best.is_none_or(|b| z > b.0) {
            best = Some((z, f.metal, f.n[0] * k[0] + f.n[1] * k[1] + f.n[2] * k[2]));
        }
    }
    best.filter(|b| b.1).map(|(z, _, n)| (q.extend(z), n.normalize()))
}

/// A patch of rust around `c`, `half` big each way, on the right side (`s`
/// 1) or the left (-1); `at` lays a place of it on the metal. `col` is the
/// paint it eats into. `false`, and nothing drawn, where there is no metal
/// under some of it.
pub(super) fn rust_patch(to: &mut MeshData, c: Vec2, half: Vec2, close: bool, col: [f32; 3], s: f32, at: impl Fn(Vec2) -> Option<(Vec3, Vec3)>) -> bool {
    let sides = if close { 14 } else { 7 };
    let ring = |r: f32| -> Option<Vec<(Vec3, Vec3)>> { (0..sides).map(|i| i as f32 / sides as f32 * TAU).map(|t| at(c + Vec2::new(t.cos(), t.sin()) * half * r)).collect() };
    let mut one = MeshData::default();
    let (Some(mid), Some(outer), Some(inner)) = (at(c), ring(1.0), ring(0.55)) else { return false };
    let mut put = |vs: &[((Vec3, Vec3), f32)]| {
        let base = one.positions.len() as u32;
        for &((p, n), t) in vs {
            push(&mut one, p + n * 0.0011, n, part(col, kind::RUST, t));
        }
        for i in 1..vs.len() as u32 - 1 {
            one.indices.extend_from_slice(&[base, base + i, base + i + 1]);
        }
    };
    for i in 0..sides {
        let j = (i + 1) % sides;
        put(&[(mid, 1.0), (inner[i], 0.62), (inner[j], 0.62)]);
        put(&[(inner[i], 0.62), (outer[i], 0.0), (outer[j], 0.0), (inner[j], 0.62)]);
    }
    if s > 0.0 {
        to.append(&one);
    } else {
        mirrored(to, &one);
    }
    true
}
