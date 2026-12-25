//! [r34-builders] A 20 t tracked excavator at its real size, in the parts it
//! moves by: the tracks; the house, which swings on them; the boom; the
//! stick; the bucket. The ground clean-ups work it through a dig cycle
//! ([`dig_pose`]). [r45-polish] The wreckers of a demolition have the same
//! machine, standing ([`stand`]): with its bucket on the ground, or with a
//! long arm and jaws at a wall.

use crate::surface::{Geometry, Surface};
use glam::{Affine3A, Quat, Vec2, Vec3};

/// Construction-machine yellow, a little weathered.
const YELLOW: [f32; 4] = [0.86, 0.58, 0.06, 1.0];
const YELLOW_DARK: [f32; 4] = [0.62, 0.42, 0.05, 1.0];
const TRACK: [f32; 4] = [0.07, 0.07, 0.07, 1.0];
const STEEL: [f32; 4] = [0.32, 0.32, 0.31, 1.0];
const CHROME: [f32; 4] = [0.75, 0.75, 0.72, 1.0];
const RUBBER: [f32; 4] = [0.04, 0.04, 0.04, 1.0];
const GLASS: [f32; 4] = [0.12, 0.17, 0.2, 1.0];

/// Where the parts hinge, in the house's frame (x forward along the boom,
/// y up from the ground, z to the right): the boom's foot, the stick's pin
/// at the boom's nose, the bucket's pin at the stick's end.
pub const BOOM_FOOT: Vec3 = Vec3::new(0.95, 1.75, 0.07);
pub const BOOM_NOSE: Vec3 = Vec3::new(5.4, 0.85, 0.0);
pub const STICK_END: Vec3 = Vec3::new(0.25, -2.85, 0.0);
/// Height of the slewing ring: the house turns on it.
const RING_Y: f32 = 1.02;
/// Where the driver stands, on the cab's floor (house frame).
pub const DRIVER_AT: Vec3 = Vec3::new(0.55, RING_Y + 0.4, -0.75);

/// A track's loop: around the idler at the front and the sprocket at the
/// back. How far apart they are (half), their height, the loop's radius
/// there, and the shoes around it.
const LOOP: (f32, f32, f32) = (1.80, 0.445, 0.42);
const SHOES: usize = 52;

/// The place in the loop `s` meters along it, and the way out of it.
fn loop_at(s: f32) -> (Vec2, Vec2) {
    let (half, y, r) = LOOP;
    let (run, arc) = (half * 2.0, r * std::f32::consts::PI);
    let s = s.rem_euclid(2.0 * (run + arc));
    if s < run {
        return (Vec2::new(-half + s, y + r), Vec2::Y);
    }
    if s < run + arc {
        let o = Vec2::from_angle(std::f32::consts::FRAC_PI_2 - (s - run) / r);
        return (Vec2::new(half, y) + o * r, o);
    }
    if s < run * 2.0 + arc {
        return (Vec2::new(half - (s - run - arc), y - r), -Vec2::Y);
    }
    let o = Vec2::from_angle(-std::f32::consts::FRAC_PI_2 - (s - run * 2.0 - arc) / r);
    (Vec2::new(-half, y) + o * r, o)
}

/// The tracks: two crawler frames 4.45 m long on 600 mm shoes, 2.0 m apart
/// center to center (2.6 m over the tracks), each with its idler at the
/// front, its drive sprocket and final drive at the back, seven track
/// rollers under and two carrier rollers over; the car body between them and
/// the slewing ring on top.
pub fn undercarriage() -> Geometry {
    let mut g = Geometry::default();
    let pitch = 2.0 * (LOOP.0 * 2.0 + LOOP.2 * std::f32::consts::PI) / SHOES as f32;
    for side in [-1.0f32, 1.0] {
        let z = side * 1.0;
        // The loop of steel shoes, a grouser across each.
        for k in 0..SHOES {
            let (p, o) = loop_at((k as f32 + 0.5) * pitch);
            let (p, o) = (p.extend(z), o.extend(0.0));
            let along = o.cross(Vec3::Z);
            let ring = |lift: f32, half: f32| [along * half + Vec3::Z * 0.3, along * -half + Vec3::Z * 0.3, along * -half - Vec3::Z * 0.3, along * half - Vec3::Z * 0.3].map(|q| p + q + o * lift);
            g.part(Surface::Metal).frustum_capped(&ring(-0.024, pitch * 0.47), &ring(0.004, pitch * 0.47), false, true, TRACK);
            g.part(Surface::Metal).frustum_capped(&ring(0.004, 0.022), &ring(0.024, 0.012), false, true, STEEL);
        }
        // The track frame inside the loop, its rollers, the idler's and
        // the sprocket's hubs, the final drive's motor on the inside.
        g.part(Surface::Matte).boxed(Vec3::new(0.0, 0.45, z), Vec3::new(3.3, 0.5, 0.36), 0.0, YELLOW_DARK);
        for k in 0..7 {
            let x = -1.45 + k as f32 * 0.483;
            g.part(Surface::Metal).tube_capped(Vec3::new(x, 0.2, z - 0.24), Vec3::new(x, 0.2, z + 0.24), 0.12, 8, true, true, STEEL);
        }
        for x in [-0.6f32, 0.7] {
            g.part(Surface::Metal).tube_capped(Vec3::new(x, 0.76, z - 0.12), Vec3::new(x, 0.76, z + 0.12), 0.08, 8, true, true, STEEL);
        }
        g.part(Surface::Metal).tube_capped(Vec3::new(1.82, 0.42, z - 0.33), Vec3::new(1.82, 0.42, z + 0.33), 0.3, 10, true, true, STEEL);
        g.part(Surface::Metal).tube_capped(Vec3::new(-1.82, 0.44, z - 0.36), Vec3::new(-1.82, 0.44, z + 0.36), 0.34, 9, true, true, STEEL);
        g.part(Surface::Metal).tube_capped(Vec3::new(-1.82, 0.44, z - side * 0.36), Vec3::new(-1.82, 0.44, z - side * 0.62), 0.24, 8, true, true, STEEL);
    }
    // The car body across, and the slewing ring.
    g.part(Surface::Matte).boxed(Vec3::new(0.0, 0.62, 0.0), Vec3::new(1.5, 0.42, 1.5), 0.0, YELLOW_DARK);
    g.part(Surface::Metal).cylinder_capped(Vec2::ZERO, 0.95, 0.95, 0.82, RING_Y, 16, false, true, STEEL);
    g
}

/// The house: the deck on the slewing ring, the cab at the front left (its
/// pillars around tinted glass, a door, a roof, the seat), the engine hood
/// with its louvres and exhaust stack, the hydraulic tank on the right, the
/// counterweight across the back with its grille and tail lamps,
/// handrails, a mirror, and an amber beacon on the cab. In the house's
/// frame (its origin on the slewing ring's axis at the ground).
pub fn house() -> Geometry {
    let mut g = Geometry::default();
    let y0 = RING_Y;
    // Deck and frame.
    g.part(Surface::Matte).boxed(Vec3::new(-0.45, y0 + 0.2, 0.0), Vec3::new(3.4, 0.4, 2.5), 0.0, YELLOW_DARK);
    // Cab: 1.0 m wide, 1.6 m long, its floor on the deck, 1.65 m tall.
    let cab = Vec3::new(0.45, y0 + 0.4 + 0.82, -0.75);
    for (x, z) in [(1.24f32, -1.24f32), (1.24, -0.26), (-0.34, -1.24), (-0.34, -0.26)] {
        g.part(Surface::Matte).boxed(Vec3::new(x, cab.y, z), Vec3::new(0.06, 1.64, 0.06), 0.0, RUBBER);
    }
    g.part(Surface::Matte).boxed(cab + Vec3::new(0.0, 0.85, 0.0), Vec3::new(1.66, 0.08, 1.06), 0.0, YELLOW);
    // Its glass: tinted panes on the frame (the driver shows against them
    // from close by, standing inside).
    g.part(Surface::Glass).decal(cab + Vec3::new(0.81, 0.18, 0.0), Vec3::Z, Vec3::Y, 0.95, 1.1, Vec3::X, GLASS);
    g.part(Surface::Glass).decal(cab + Vec3::new(-0.81, 0.18, 0.0), Vec3::Z, Vec3::Y, 0.95, 1.1, -Vec3::X, GLASS);
    g.part(Surface::Glass).decal(cab + Vec3::new(0.25, 0.18, 0.51), Vec3::X, Vec3::Y, 1.0, 1.1, Vec3::Z, GLASS);
    // The door on the left (a dark frame and its glass), its handle; the
    // cab's lower panel.
    g.part(Surface::Glass).decal(cab + Vec3::new(-0.1, 0.18, -0.51), Vec3::X, Vec3::Y, 1.3, 1.1, -Vec3::Z, GLASS);
    g.part(Surface::Metal).boxed(cab + Vec3::new(-0.62, -0.1, -0.53), Vec3::new(0.14, 0.03, 0.03), 0.0, CHROME);
    g.part(Surface::Matte).boxed(cab + Vec3::new(0.0, -0.62, 0.0), Vec3::new(1.6, 0.36, 1.0), 0.0, YELLOW);
    // The seat at the back of the cab.
    g.part(Surface::Matte).boxed(cab + Vec3::new(-0.45, -0.3, 0.0), Vec3::new(0.45, 0.5, 0.5), 0.0, RUBBER);
    // Beacon on the cab roof.
    g.part(Surface::Matte).cylinder_capped(Vec2::new(-0.2, -0.95), 0.08, 0.08, cab.y + 0.89, cab.y + 0.95, 8, false, true, RUBBER);
    g.part(Surface::Glow).cylinder_capped(Vec2::new(-0.2, -0.95), 0.07, 0.05, cab.y + 0.95, cab.y + 1.1, 8, false, true, [3.0, 1.4, 0.1, 1.0]);
    // Mirror on a stalk at the front left.
    g.part(Surface::Metal).tube(Vec3::new(1.25, cab.y + 0.4, -1.28), Vec3::new(1.4, cab.y + 0.7, -1.45), 0.02, 5, STEEL);
    g.part(Surface::Glass).boxed(Vec3::new(1.42, cab.y + 0.76, -1.47), Vec3::new(0.04, 0.22, 0.14), 0.0, GLASS);
    // The engine hood behind the cab, the tank on the right.
    g.part(Surface::Matte).boxed(Vec3::new(-1.15, y0 + 0.9, 0.0), Vec3::new(1.6, 1.0, 2.45), 0.0, YELLOW);
    g.part(Surface::Matte).boxed(Vec3::new(0.55, y0 + 0.95, 0.81), Vec3::new(1.4, 1.1, 0.82), 0.0, YELLOW);
    for k in 0..5 {
        g.part(Surface::Matte).boxed(Vec3::new(-1.6 + k as f32 * 0.2, y0 + 1.0, 1.235), Vec3::new(0.12, 0.5, 0.02), 0.0, [0.08, 0.08, 0.08, 1.0]);
    }
    // Exhaust stack with its rain cap.
    g.part(Surface::Metal).cylinder_capped(Vec2::new(-0.85, 0.55), 0.065, 0.065, y0 + 1.4, y0 + 2.05, 8, false, true, [0.15, 0.14, 0.13, 1.0]);
    g.part(Surface::Metal).boxed(Vec3::new(-0.85, y0 + 2.07, 0.55), Vec3::new(0.16, 0.02, 0.16), 0.3, [0.15, 0.14, 0.13, 1.0]);
    // Handrails along the right of the deck.
    for x in [-1.8f32, -0.6, 0.6] {
        g.part(Surface::Metal).tube(Vec3::new(x, y0 + 1.40, 1.18), Vec3::new(x, y0 + 2.15, 1.18), 0.02, 5, YELLOW);
    }
    g.part(Surface::Metal).tube(Vec3::new(-1.8, y0 + 2.15, 1.18), Vec3::new(0.6, y0 + 2.15, 1.18), 0.02, 5, YELLOW);
    // The counterweight across the back (a 2.75 m tail swing), rounded at
    // its corners, a dark grille, tail lamps.
    g.part(Surface::Matte).boxed(Vec3::new(-2.38, y0 + 0.88, 0.0), Vec3::new(0.7, 1.0, 2.35), 0.0, YELLOW_DARK);
    for z in [-1.17f32, 1.17] {
        g.part(Surface::Matte).cylinder(Vec2::new(-2.38, z), 0.35, 0.35, y0 + 0.38, y0 + 1.38, 10, YELLOW_DARK);
    }
    g.part(Surface::Matte).decal(Vec3::new(-2.74, y0 + 1.05, 0.0), Vec3::Z, Vec3::Y, 1.4, 0.45, -Vec3::X, [0.06, 0.06, 0.06, 1.0]);
    for z in [-0.9f32, 0.9] {
        g.part(Surface::Glow).decal(Vec3::new(-2.745, y0 + 0.62, z), Vec3::Z, Vec3::Y, 0.18, 0.08, -Vec3::X, [2.0, 0.15, 0.1, 1.0]);
    }
    // The boom's foot brackets.
    for z in [BOOM_FOOT.z - 0.33, BOOM_FOOT.z + 0.33] {
        g.part(Surface::Matte).boxed(Vec3::new(0.95, y0 + 0.6, z), Vec3::new(0.6, 0.8, 0.1), 0.0, YELLOW_DARK);
    }
    g
}

/// A box-section arm from `a` to `b` in the x-y plane: `depth` deep (in
/// that plane), `width` across (z), capped at both ends.
fn bar(g: &mut Geometry, a: Vec3, b: Vec3, depth: f32, width: f32, col: [f32; 4]) {
    let d = (b - a).normalize_or_zero();
    let up = Vec3::new(-d.y, d.x, 0.0) * (depth * 0.5);
    let side = Vec3::Z * (width * 0.5);
    let ring = |p: Vec3| [p + up + side, p - up + side, p - up - side, p + up - side];
    g.part(Surface::Matte).frustum_capped(&ring(a), &ring(b), true, true, col);
}

/// A hydraulic ram from `a` to `b`: the barrel most of the way, the chrome
/// rod out of it.
fn ram(g: &mut Geometry, a: Vec3, b: Vec3, r: f32) {
    let m = a + (b - a) * 0.62;
    g.part(Surface::Metal).tube_capped(a, m, r, 8, true, true, YELLOW_DARK);
    g.part(Surface::Metal).tube_capped(m - (b - a).normalize_or_zero() * 0.1, b, r * 0.55, 8, false, true, CHROME);
}

/// The boom: a box section bent like a banana (up from its foot, over and
/// down to its nose), its two lifting rams under it, the stick ram on its
/// back, hoses along it, its pins. In the boom's frame: its foot at the
/// origin, its nose at [`BOOM_NOSE`].
pub fn boom() -> Geometry {
    let mut g = Geometry::default();
    let bend = Vec3::new(2.9, 1.35, 0.0);
    bar(&mut g, Vec3::new(-0.2, -0.1, 0.0), bend, 0.75, 0.55, YELLOW);
    bar(&mut g, bend - (bend - BOOM_NOSE).normalize() * 0.3, BOOM_NOSE + (BOOM_NOSE - bend).normalize() * 0.25, 0.6, 0.5, YELLOW);
    for z in [-0.42f32, 0.42] {
        ram(&mut g, Vec3::new(0.25, -0.85, z), Vec3::new(2.1, 0.75, z), 0.1);
    }
    ram(&mut g, bend + Vec3::new(-0.3, 0.42, 0.0), BOOM_NOSE + Vec3::new(-0.35, 0.65, 0.0), 0.09);
    for z in [-0.33f32, -0.25] {
        g.part(Surface::Metal).tube(Vec3::new(0.3, 0.35, z), bend + Vec3::new(0.0, 0.25, z), 0.025, 5, RUBBER);
        g.part(Surface::Metal).tube(bend + Vec3::new(0.0, 0.25, z), BOOM_NOSE + Vec3::new(-0.4, 0.2, z), 0.025, 5, RUBBER);
    }
    for p in [Vec3::ZERO, BOOM_NOSE] {
        g.part(Surface::Metal).tube_capped(p - Vec3::Z * 0.36, p + Vec3::Z * 0.36, 0.09, 8, true, true, STEEL);
    }
    g
}

/// The stick: a box section hanging from the boom's nose, its lever above
/// the pin, the bucket ram down its back. In the stick's frame: the pin at
/// the origin.
pub fn stick() -> Geometry {
    let mut g = Geometry::default();
    bar(&mut g, Vec3::new(-0.3, 0.75, 0.0), STICK_END, 0.45, 0.38, YELLOW);
    ram(&mut g, Vec3::new(-0.55, 0.35, 0.0), STICK_END + Vec3::new(-0.3, 0.75, 0.0), 0.07);
    g.part(Surface::Metal).tube_capped(STICK_END - Vec3::Z * 0.3, STICK_END + Vec3::Z * 0.3, 0.07, 8, true, true, STEEL);
    g
}

/// The bucket: a 1 m³ digging bucket 1.2 m wide, its shell curled from the
/// pin around to the lip, side plates, five teeth at the lip. In the
/// bucket's frame: its pin at the origin.
pub fn bucket() -> Geometry {
    let mut g = Geometry::default();
    let w = 1.2;
    let shell = [Vec3::new(-0.1, 0.0, 0.0), Vec3::new(-0.45, -0.45, 0.0), Vec3::new(-0.3, -0.95, 0.0), Vec3::new(0.25, -1.15, 0.0), Vec3::new(0.75, -0.95, 0.0)];
    let half = Vec3::Z * (w * 0.5);
    for p in shell.windows(2) {
        let (a, b) = (p[0], p[1]);
        let d = (b - a).normalize_or_zero();
        let out = Vec3::new(-d.y, d.x, 0.0);
        g.part(Surface::Metal).quad_facing([a - half, b - half, b + half, a + half], -out, [0.27, 0.24, 0.2, 1.0]);
        g.part(Surface::Metal).quad_facing([a + half, b + half, b - half, a - half], out, [0.22, 0.2, 0.17, 1.0]);
    }
    for z in [-w * 0.5, w * 0.5] {
        let s = Vec3::Z * z;
        let n = Vec3::Z * z.signum();
        g.part(Surface::Metal).quad_facing([shell[0] + s, shell[1] + s, shell[2] + s, shell[3] + s], n, [0.3, 0.27, 0.22, 1.0]);
        g.part(Surface::Metal).quad_facing([shell[0] + s, shell[3] + s, shell[4] + s, shell[4] + s], n, [0.3, 0.27, 0.22, 1.0]);
    }
    for k in 0..5 {
        let z = -w * 0.4 + k as f32 * w * 0.2;
        g.part(Surface::Metal).beam(Vec3::new(0.7, -0.97, z), Vec3::new(0.98, -0.88, z), 0.09, [0.45, 0.43, 0.4, 1.0]);
    }
    g
}

/// The arm's pose `0..1` through a dig cycle: (swing of the house, boom
/// pitch, stick pitch, bucket curl), radians. Out over the front and down,
/// curled full and pulled in, lifted, swung to the heap, tipped out, and
/// swung back.
pub fn dig_pose(t: f32) -> (f32, f32, f32, f32) {
    let s = |a: f32, b: f32, x: f32| {
        let k = ((x - a) / (b - a)).clamp(0.0, 1.0);
        k * k * (3.0 - 2.0 * k)
    };
    let t = t.rem_euclid(1.0);
    let down = s(0.0, 0.2, t) - s(0.42, 0.55, t);
    let curl = s(0.25, 0.45, t) - s(0.7, 0.8, t);
    let swing = s(0.55, 0.7, t) - s(0.82, 1.0, t);
    let pull = s(0.25, 0.45, t) - s(0.82, 1.0, t);
    let boom = 0.25 - 0.55 * down + 0.15 * swing;
    let stick = -0.25 + 0.7 * pull - 0.35 * down * (1.0 - s(0.25, 0.45, t));
    let bucket = -0.6 + 1.6 * curl;
    (1.3 * swing, boom, stick, bucket)
}

/// The arm at rest, the bucket on the ground before the machine (as
/// [`dig_pose`]).
const RESTING: (f32, f32, f32, f32) = (0.0, 0.22, -0.72, 0.50);

/// The room a standing machine takes ahead of it, its arm down.
pub const AHEAD: f32 = 6.6;

/// What the arm of a standing machine is at.
#[derive(Clone, Copy, Debug)]
pub enum Arm {
    /// Its bucket on the ground, or lifted off it so far (`0..1`).
    Loading(f32),
    /// Its jaws at a wall: where, in the machine's frame.
    Biting(Vec3),
}

/// One standing at `at` and facing `yaw` (as `MeshData::append_transformed`).
pub fn stand(g: &mut Geometry, at: Vec3, yaw: f32, arm: Arm) {
    let mut put = |part: &Geometry, by: Affine3A| {
        for (s, m) in part.iter() {
            g.part(s).append_turned(m, (by.translation).into(), |v| by.transform_vector3(Vec3::from(v)).to_array());
        }
    };
    let turn = |z: f32| Affine3A::from_rotation_z(z);
    let base = Affine3A::from_rotation_translation(Quat::from_rotation_y(-yaw), at);
    put(&undercarriage(), base);
    put(&house(), base);
    match arm {
        Arm::Loading(up) => {
            let (_, b, s, c) = RESTING;
            let b = base * Affine3A::from_translation(BOOM_FOOT) * turn(b + 0.22 * up);
            let s = b * Affine3A::from_translation(BOOM_NOSE) * turn(s);
            put(&boom(), b);
            put(&stick(), s);
            put(&bucket(), s * Affine3A::from_translation(STICK_END) * turn(c));
        }
        Arm::Biting(tip) => put(&long_arm(tip), base),
    }
}

/// A demolition arm from the boom's foot to jaws that bite at `tip`, and the
/// bars before and over the cab that go with it.
fn long_arm(tip: Vec3) -> Geometry {
    let mut g = Geometry::default();
    let foot = BOOM_FOOT;
    let tip = tip.with_z(foot.z);
    // The jaws point at the wall, a little up where it is high.
    let bite = Vec3::new(1.0, (0.05 * (tip.y - 2.0)).clamp(-0.2, 0.5), 0.0).normalize();
    let wrist = tip - bite * 1.35;
    // The boom goes up steeply, leaning back from the wall the longer it is;
    // the stick comes down from it, or goes on up.
    let l1 = ((wrist.y - foot.y) * 0.62 + 3.0).max(4.0);
    let elbow = foot + Vec3::new(0.38 - 0.045 * l1, l1, 0.0);
    let (d1, d2) = ((elbow - foot).normalize(), (wrist - elbow).normalize_or(Vec3::X));
    // (Out of a boom's back, away from the wall.)
    let (n1, n2) = (Vec3::new(-d1.y, d1.x, 0.0), Vec3::new(-d2.y, d2.x, 0.0));
    let waist = foot.lerp(elbow, 0.55);
    bar(&mut g, foot - d1 * 0.25, waist, 0.78, 0.55, YELLOW);
    bar(&mut g, waist - d1 * 0.1, elbow + d1 * 0.22, 0.60, 0.46, YELLOW);
    bar(&mut g, elbow - d2 * 0.55, wrist, 0.46, 0.38, YELLOW);
    for z in [-0.42f32, 0.42] {
        ram(&mut g, Vec3::new(foot.x + 0.30, foot.y - 0.85, foot.z + z), foot + d1 * (l1 * 0.34).min(3.2) - n1 * 0.10 + Vec3::Z * z, 0.10);
    }
    ram(&mut g, elbow - d1 * (l1 * 0.45).min(3.4) + n1 * 0.46, elbow - d2 * 0.45 + n2 * 0.12, 0.09);
    ram(&mut g, elbow + d2 * 0.5 + n2 * 0.36, wrist - d2 * 0.1 + n2 * 0.30, 0.07);
    for z in [-0.20f32, -0.12] {
        let side = Vec3::Z * z;
        for (a, b) in [(foot + d1 * 0.4 + n1 * 0.42, waist + n1 * 0.40), (waist + n1 * 0.40, elbow + n1 * 0.36), (elbow + n1 * 0.36, elbow + d2 * 0.4 + n2 * 0.27), (elbow + d2 * 0.4 + n2 * 0.27, wrist + n2 * 0.26)] {
            g.part(Surface::Metal).tube(a + side, b + side, 0.025, 5, RUBBER);
        }
    }
    for p in [foot, elbow, wrist] {
        g.part(Surface::Metal).tube_capped(p - Vec3::Z * 0.34, p + Vec3::Z * 0.34, 0.09, 8, true, true, STEEL);
    }
    // The jaws: a turning head, the frame, two toothed jaws open at the wall.
    let up = Vec3::new(-bite.y, bite.x, 0.0);
    let dark = [0.16, 0.15, 0.14, 1.0];
    g.part(Surface::Metal).tube_capped(wrist, wrist + bite * 0.30, 0.24, 10, true, true, dark);
    let ring = |x: f32, y: (f32, f32), z: f32| [(y.1, z), (y.0, z), (y.0, -z), (y.1, -z)].map(|(y, z)| wrist + bite * x + up * y + Vec3::Z * z);
    g.part(Surface::Matte).frustum_capped(&ring(0.28, (-0.24, 0.24), 0.24), &ring(0.62, (-0.34, 0.34), 0.20), true, true, YELLOW_DARK);
    for s in [-1.0f32, 1.0] {
        let y = |a: f32, b: f32| if s > 0.0 { (a, b) } else { (-b, -a) };
        g.part(Surface::Metal).frustum_capped(&ring(0.55, y(0.08, 0.40), 0.16), &ring(0.95, y(0.26, 0.58), 0.15), true, false, dark);
        g.part(Surface::Metal).frustum_capped(&ring(0.95, y(0.26, 0.58), 0.15), &ring(1.35, y(0.16, 0.28), 0.12), false, true, dark);
        for x in [1.0f32, 1.15, 1.3] {
            let at = wrist + bite * x + up * s * (0.24 - (x - 0.95) * 0.25);
            g.part(Surface::Metal).beam(at + up * s * 0.04, at - up * s * 0.09, 0.07, STEEL);
        }
    }
    // Bars over the cab's roof and down its front.
    let (y0, top) = (RING_Y + 0.72, RING_Y + 2.16);
    for k in 0..6 {
        let z = -1.24 + k as f32 * 0.196;
        g.part(Surface::Metal).tube(Vec3::new(1.36, y0, z), Vec3::new(1.36, top, z), 0.018, 4, RUBBER);
        g.part(Surface::Metal).tube(Vec3::new(1.36, top, z), Vec3::new(-0.30, top + 0.06, z), 0.018, 4, RUBBER);
    }
    for y in [y0, top] {
        g.part(Surface::Metal).tube(Vec3::new(1.36, y, -1.27), Vec3::new(1.36, y, -0.23), 0.028, 4, RUBBER);
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dig_cycle_goes_down_curls_swings_and_comes_back() {
        let (s0, b0, k0, c0) = dig_pose(0.0);
        let (_, b1, _, _) = dig_pose(0.2);
        assert!(b1 < b0, "the boom comes down to dig");
        let (_, _, _, c2) = dig_pose(0.5);
        assert!(c2 > c0, "the bucket curls full");
        let (s3, ..) = dig_pose(0.75);
        assert!(s3 > 1.0, "it swings to the heap");
        let (s4, b4, k4, c4) = dig_pose(0.9999);
        assert!((s4 - s0).abs() < 0.02 && (b4 - b0).abs() < 0.02 && (k4 - k0).abs() < 0.02 && (c4 - c0).abs() < 0.02, "and back where it began");
    }

    #[test]
    fn the_excavator_is_at_its_real_size() {
        let size = |g: &Geometry| {
            let mut lo = Vec3::splat(f32::MAX);
            let mut hi = Vec3::splat(f32::MIN);
            for (_, m) in g.iter() {
                for p in &m.positions {
                    lo = lo.min(Vec3::from(*p));
                    hi = hi.max(Vec3::from(*p));
                }
            }
            (lo, hi)
        };
        let (lo, hi) = size(&undercarriage());
        let t = hi - lo;
        assert!((t.x - 4.5).abs() < 0.3 && (t.z - 2.6).abs() < 0.3, "tracks 4.45 m by 2.6 m: {t}");
        let (lo, hi) = size(&house());
        assert!(hi.y > 3.0 && hi.y < 3.5, "the cab's roof and beacon about 3.1-3.3 m up: {}", hi.y);
        assert!((hi.x - lo.x - 4.1).abs() < 0.5, "the house about 4 m long, the counterweight's tail swing 2.75 m: {}", hi.x - lo.x);
        assert!(BOOM_NOSE.length() > 5.0, "a 5.7 m boom");
    }

    /// Every place of a machine standing at a yard's origin.
    fn points(yaw: f32, arm: Arm) -> Vec<Vec3> {
        let mut g = Geometry::default();
        stand(&mut g, Vec3::ZERO, yaw, arm);
        g.iter().flat_map(|(_, m)| m.positions.iter().map(|p| Vec3::from(*p)).collect::<Vec<_>>()).collect()
    }

    /// [r45-polish] Its jaws end at the wall it works on, however high, and
    /// nothing of it goes through the wall or into the ground.
    #[test]
    fn the_jaws_reach_the_wall_and_stop_there() {
        for d in [2.8f32, 3.7, 4.7] {
            for y in [1.6f32, 3.0, 6.0, 12.0, 26.0] {
                let p = points(0.0, Arm::Biting(Vec3::new(d, y, 0.0)));
                let near = p.iter().map(|p| p.distance(Vec3::new(d, y, BOOM_FOOT.z))).fold(f32::MAX, f32::min);
                let (out, low) = (p.iter().map(|p| p.x).fold(0.0, f32::max), p.iter().map(|p| p.y).fold(f32::MAX, f32::min));
                assert!(near < 0.35, "{d} m off, {y} m up: the jaws end {near:.2} m from it");
                assert!(out < d.max(2.5) + 0.3, "{d} m off, {y} m up: it reaches {out:.2} m out");
                assert!(low > -0.05, "{d} m off, {y} m up: it is {low:.2} m in the ground");
            }
        }
    }

    /// [r45-polish] A machine loading out stands on its tracks with its bucket
    /// on the ground or over it, within the room the wreckers keep for it.
    #[test]
    fn the_bucket_rests_on_the_ground() {
        for up in [0.0f32, 0.5, 1.0] {
            let p = points(0.0, Arm::Loading(up));
            let bucket = p.iter().filter(|p| p.x > 3.2 && p.z.abs() < 0.8).map(|p| p.y).fold(f32::MAX, f32::min);
            assert!((-0.05..if up > 0.0 { 2.0 } else { 0.12 }).contains(&bucket), "lifted {up}: the bucket is at {bucket:.2}");
            let (lo, hi) = p.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            assert!(lo.y > -0.05 && hi.x < AHEAD && lo.x > -2.8 && lo.z > -1.6 && hi.z < 1.6, "lifted {up}: out of its room, {lo} to {hi}");
        }
        // Turned, it is the same machine: its cab on its left.
        let ahead = points(0.0, Arm::Loading(0.0));
        let turned = points(std::f32::consts::FRAC_PI_2, Arm::Loading(0.0));
        for (a, b) in ahead.iter().zip(&turned) {
            assert!(b.distance(Vec3::new(-a.z, a.y, a.x)) < 1e-3, "{a} came to {b}");
        }
    }
}
