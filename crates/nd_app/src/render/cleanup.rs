//! [dirty-industry] Clean-up crews at work (`World::cleanups`, sent with
//! the Bulldoze tool's Clean up ground): the site is fenced with posts and
//! red-and-white tape at its full radius, the ground already dug out is
//! fresh brown earth out to the radius reached, spoil heaps stand along the
//! dig front, and excavators work the front (on open ground, never in a
//! street or on a building).
//!
//! [r34-builders] (Harvey 2026-12-01: "i cant click the excivator or the
//! people, the escavator needs more detail and the construction workers
//! need to be clickable") The crew are real people now (the job's
//! contractor's crew, `World::cleanup_crew`), drawn by the people renderer
//! with their own figures where `machine_select::crew_spots` puts them,
//! and each excavator's driver stands in its cab. The excavator is a 20 t
//! tracked machine at its real size, in moving parts (the tracks; the
//! house, which swings; the boom; the stick; the bucket), working a dig
//! cycle while its driver is in the cab. The dug earth is filled and seeded
//! back to the ground ring by ring as the dig moves on, so a finished job
//! leaves no brown patch. Clicks: `machine_select`.
//!
//! The ground, fence and heaps are one merged geometry, rebuilt when a crew
//! comes or goes or its dig moves on a step (every 2%); the excavators are
//! their own entities so they can work every frame.

use super::*;
use crate::machine_select::{cleanup_diggers, on_street, DigGround};
use std::f32::consts::TAU;

#[derive(Component, Clone)]
pub(super) struct CleanupTag;

/// One moving part of an excavator: which job and machine, which part,
/// and where it is in its dig cycle.
#[derive(Component, Clone, Copy)]
pub(super) struct Digger {
    job: u32,
    k: u8,
    part: Part,
    phase: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// The house (cab, engine, counterweight): swings on the tracks.
    House,
    /// The boom: pitches at its foot on the house.
    Boom,
    /// The stick: pitches at the boom's nose.
    Stick,
    /// The bucket: curls at the stick's end.
    Bucket,
}

#[derive(Resource, Default)]
pub(super) struct CleanupRender {
    key: Option<u64>,
    ents: Vec<Entity>,
}

const EARTH: [f32; 4] = [0.2, 0.13, 0.07, 1.0];
/// Earth filled back and raked: as it greens over it is not drawn.
const TOPSOIL: [f32; 4] = [0.17, 0.15, 0.08, 1.0];
const SPOIL: [f32; 4] = [0.27, 0.19, 0.11, 1.0];
/// Construction-machine yellow, a little weathered.
const YELLOW: [f32; 4] = [0.86, 0.58, 0.06, 1.0];
const YELLOW_DARK: [f32; 4] = [0.62, 0.42, 0.05, 1.0];
const TRACK: [f32; 4] = [0.07, 0.07, 0.07, 1.0];
const STEEL: [f32; 4] = [0.32, 0.32, 0.31, 1.0];
const CHROME: [f32; 4] = [0.75, 0.75, 0.72, 1.0];
const RUBBER: [f32; 4] = [0.04, 0.04, 0.04, 1.0];
const GLASS: [f32; 4] = [0.12, 0.17, 0.2, 1.0];

/// The dig's progress past which a ring is filled back (topsoil), and past
/// which it has greened over (not drawn).
const FILL_AFTER: f32 = 0.12;
const GREEN_AFTER: f32 = 0.3;

/// Where the parts hinge, in the house's frame (x forward along the boom,
/// y up from the ground, z to the left): the boom's foot, the stick's pin
/// at the boom's nose, the bucket's pin at the stick's end.
const BOOM_FOOT: Vec3 = Vec3::new(0.95, 1.75, 0.2);
const BOOM_NOSE: Vec3 = Vec3::new(5.4, 0.85, 0.0);
const STICK_END: Vec3 = Vec3::new(0.25, -2.85, 0.0);
/// Height of the slewing ring: the house turns on it.
const RING_Y: f32 = 1.02;
/// Where the driver stands, on the cab's floor (house frame).
const DRIVER_AT: Vec3 = Vec3::new(0.55, RING_Y + 0.4, 0.75);
/// Seconds of a real dig cycle (a 20 t excavator: about 20).
const CYCLE_S: f32 = 20.0;

/// The tracks: two crawler frames 4.45 m long on 600 mm shoes, 2.0 m apart
/// centre to centre (2.6 m over the tracks), each with its idler at the
/// front, its drive sprocket and final drive at the back, seven track
/// rollers under and two carrier rollers over, the shoes' grousers; the car
/// body between them and the slewing ring on top.
fn undercarriage() -> Geometry {
    let mut g = Geometry::default();
    for side in [-1.0f32, 1.0] {
        let z = side * 1.0;
        // The track's loop: the top and bottom runs, the ends round the
        // idler and the sprocket.
        g.part(Surface::Metal).boxed(Vec3::new(0.0, 0.86, z), Vec3::new(3.7, 0.07, 0.6), 0.0, TRACK);
        g.part(Surface::Metal).boxed(Vec3::new(0.0, 0.04, z), Vec3::new(3.7, 0.07, 0.6), 0.0, TRACK);
        for (x, r) in [(1.82f32, 0.42f32), (-1.82, 0.44)] {
            g.part(Surface::Metal).tube_capped(Vec3::new(x, r, z - 0.3), Vec3::new(x, r, z + 0.3), r, 12, true, true, TRACK);
        }
        // Grousers across the top run.
        let mut x = -1.75;
        while x < 1.8 {
            g.part(Surface::Metal).boxed(Vec3::new(x, 0.91, z), Vec3::new(0.05, 0.04, 0.6), 0.0, RUBBER);
            x += 0.19;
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
    g.part(Surface::Metal).cylinder_capped(SVec2::ZERO, 0.95, 0.95, 0.82, RING_Y, 16, false, true, STEEL);
    g
}

/// The house: the deck on the slewing ring, the cab at the front left (its
/// pillars round tinted glass, a door, a roof, the seat), the engine hood
/// with its louvres and exhaust stack, the hydraulic tank on the right, the
/// counterweight across the back with its grille and tail lamps,
/// handrails, a mirror, and an amber beacon on the cab. In the house's
/// frame (its origin on the slewing ring's axis at the ground).
fn house() -> Geometry {
    let mut g = Geometry::default();
    let y0 = RING_Y;
    // Deck and frame.
    g.part(Surface::Matte).boxed(Vec3::new(-0.45, y0 + 0.2, 0.0), Vec3::new(3.4, 0.4, 2.5), 0.0, YELLOW_DARK);
    // Cab: 1.0 m wide, 1.6 m long, its floor on the deck, 1.65 m tall.
    let cab = Vec3::new(0.45, y0 + 0.4 + 0.82, 0.75);
    for (x, z) in [(1.24f32, 1.24f32), (1.24, 0.26), (-0.34, 1.24), (-0.34, 0.26)] {
        g.part(Surface::Matte).boxed(Vec3::new(x, cab.y, z), Vec3::new(0.06, 1.64, 0.06), 0.0, RUBBER);
    }
    g.part(Surface::Matte).boxed(cab + Vec3::new(0.0, 0.85, 0.0), Vec3::new(1.66, 0.08, 1.06), 0.0, YELLOW);
    // Its glass: tinted panes on the frame (the driver shows against them
    // from close by, standing inside).
    g.part(Surface::Glass).decal(cab + Vec3::new(0.81, 0.18, 0.0), Vec3::Z, Vec3::Y, 0.95, 1.1, Vec3::X, GLASS);
    g.part(Surface::Glass).decal(cab + Vec3::new(-0.81, 0.18, 0.0), Vec3::Z, Vec3::Y, 0.95, 1.1, -Vec3::X, GLASS);
    g.part(Surface::Glass).decal(cab + Vec3::new(0.25, 0.18, -0.51), Vec3::X, Vec3::Y, 1.0, 1.1, -Vec3::Z, GLASS);
    // The door on the left (a dark frame and its glass), its handle; the
    // cab's lower panel.
    g.part(Surface::Glass).decal(cab + Vec3::new(-0.1, 0.18, 0.51), Vec3::X, Vec3::Y, 1.3, 1.1, Vec3::Z, GLASS);
    g.part(Surface::Metal).boxed(cab + Vec3::new(-0.62, -0.1, 0.53), Vec3::new(0.14, 0.03, 0.03), 0.0, CHROME);
    g.part(Surface::Matte).boxed(cab + Vec3::new(0.0, -0.62, 0.0), Vec3::new(1.6, 0.36, 1.0), 0.0, YELLOW);
    // The seat at the back of the cab.
    g.part(Surface::Matte).boxed(cab + Vec3::new(-0.45, -0.3, 0.0), Vec3::new(0.45, 0.5, 0.5), 0.0, RUBBER);
    // Beacon on the cab roof.
    g.part(Surface::Matte).cylinder_capped(SVec2::new(-0.2, 0.95), 0.08, 0.08, cab.y + 0.89, cab.y + 0.95, 8, false, true, RUBBER);
    g.part(Surface::Glow).cylinder_capped(SVec2::new(-0.2, 0.95), 0.07, 0.05, cab.y + 0.95, cab.y + 1.1, 8, false, true, [3.0, 1.4, 0.1, 1.0]);
    // Mirror on a stalk at the front left.
    g.part(Surface::Metal).tube(Vec3::new(1.25, cab.y + 0.4, 1.28), Vec3::new(1.4, cab.y + 0.7, 1.45), 0.02, 5, STEEL);
    g.part(Surface::Glass).boxed(Vec3::new(1.42, cab.y + 0.76, 1.47), Vec3::new(0.04, 0.22, 0.14), 0.0, GLASS);
    // The engine hood behind the cab, the tank on the right.
    g.part(Surface::Matte).boxed(Vec3::new(-1.15, y0 + 0.9, 0.0), Vec3::new(1.6, 1.0, 2.45), 0.0, YELLOW);
    g.part(Surface::Matte).boxed(Vec3::new(0.55, y0 + 0.95, -0.72), Vec3::new(1.4, 1.1, 1.0), 0.0, YELLOW);
    for k in 0..5 {
        g.part(Surface::Matte).boxed(Vec3::new(-1.6 + k as f32 * 0.2, y0 + 1.0, -1.235), Vec3::new(0.12, 0.5, 0.02), 0.0, [0.08, 0.08, 0.08, 1.0]);
    }
    // Exhaust stack with its rain cap.
    g.part(Surface::Metal).cylinder_capped(SVec2::new(-0.85, -0.55), 0.065, 0.065, y0 + 1.4, y0 + 2.05, 8, false, true, [0.15, 0.14, 0.13, 1.0]);
    g.part(Surface::Metal).boxed(Vec3::new(-0.85, y0 + 2.07, -0.55), Vec3::new(0.16, 0.02, 0.16), 0.3, [0.15, 0.14, 0.13, 1.0]);
    // Handrails along the right of the deck.
    for x in [-1.8f32, -0.6, 0.6] {
        g.part(Surface::Metal).tube(Vec3::new(x, y0 + 1.45, -1.2), Vec3::new(x, y0 + 2.15, -1.2), 0.02, 5, YELLOW);
    }
    g.part(Surface::Metal).tube(Vec3::new(-1.8, y0 + 2.15, -1.2), Vec3::new(0.6, y0 + 2.15, -1.2), 0.02, 5, YELLOW);
    // The counterweight across the back (a 2.75 m tail swing), rounded at
    // its corners, a dark grille, tail lamps.
    g.part(Surface::Matte).boxed(Vec3::new(-2.38, y0 + 0.88, 0.0), Vec3::new(0.7, 1.0, 2.35), 0.0, YELLOW_DARK);
    for z in [-1.17f32, 1.17] {
        g.part(Surface::Matte).cylinder(SVec2::new(-2.38, z), 0.35, 0.35, y0 + 0.38, y0 + 1.38, 10, YELLOW_DARK);
    }
    g.part(Surface::Matte).decal(Vec3::new(-2.74, y0 + 1.05, 0.0), Vec3::Z, Vec3::Y, 1.4, 0.45, -Vec3::X, [0.06, 0.06, 0.06, 1.0]);
    for z in [-0.9f32, 0.9] {
        g.part(Surface::Glow).decal(Vec3::new(-2.745, y0 + 0.62, z), Vec3::Z, Vec3::Y, 0.18, 0.08, -Vec3::X, [2.0, 0.15, 0.1, 1.0]);
    }
    // The boom's foot brackets.
    for z in [-0.1f32, 0.5] {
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
fn boom() -> Geometry {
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
fn stick() -> Geometry {
    let mut g = Geometry::default();
    bar(&mut g, Vec3::new(-0.3, 0.75, 0.0), STICK_END, 0.45, 0.38, YELLOW);
    ram(&mut g, Vec3::new(-0.55, 0.35, 0.0), STICK_END + Vec3::new(-0.3, 0.75, 0.0), 0.07);
    g.part(Surface::Metal).tube_capped(STICK_END - Vec3::Z * 0.3, STICK_END + Vec3::Z * 0.3, 0.07, 8, true, true, STEEL);
    g
}

/// The bucket: a 1 m³ digging bucket 1.2 m wide, its shell curled from the
/// pin round to the lip, side plates, five teeth at the lip. In the
/// bucket's frame: its pin at the origin.
fn bucket() -> Geometry {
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
fn dig_pose(t: f32) -> (f32, f32, f32, f32) {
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

pub(super) fn sync_cleanup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, sim: Res<Sim>, mats: Res<Materials>, time: Res<Time>, mut state: ResMut<CleanupRender>, mut digs: Query<(&mut Digger, &mut Transform, &GlobalTransform)>) {
    let _t = crate::frame_stats::span("sync_cleanup");
    let w = &sim.world;
    // [r34-builders] Work the arms while each machine's driver is in the
    // cab (a firm from out of town's own driver in the working day).
    let dt = if sim.paused { 0.0 } else { time.delta_secs().min(0.1) };
    let mut drivers: std::collections::HashMap<(u32, u8), Option<nd_sim::CitizenId>> = std::collections::HashMap::new();
    for j in &w.cleanups {
        for (k, d) in crate::machine_select::digger_drivers(w, j) {
            drivers.insert((j.id, k as u8), Some(d));
        }
        if j.contractor.is_none() && w.clock.is_work_hours() {
            for k in 0..crate::machine_select::diggers(j.radius) {
                drivers.entry((j.id, k as u8)).or_insert(None);
            }
        }
    }
    let mut cabs: Vec<(nd_sim::CitizenId, Vec3, f32)> = Vec::new();
    for (mut d, mut tf, gt) in &mut digs {
        let driver = drivers.get(&(d.job, d.k)).copied();
        if driver.is_some() {
            d.phase = (d.phase + dt / CYCLE_S).rem_euclid(1.0);
        }
        let (swing, boom, stick, curl) = dig_pose(d.phase);
        match d.part {
            Part::House => {
                tf.rotation = Quat::from_rotation_y(swing);
                if let Some(Some(c)) = driver {
                    let at = gt.transform_point(DRIVER_AT);
                    let fwd = gt.affine().matrix3 * bevy::math::Vec3A::X;
                    cabs.push((c, at, fwd.z.atan2(fwd.x)));
                }
            }
            Part::Boom => tf.rotation = Quat::from_rotation_z(boom),
            Part::Stick => tf.rotation = Quat::from_rotation_z(stick),
            Part::Bucket => tf.rotation = Quat::from_rotation_z(curl),
        }
    }
    if let Ok(mut v) = crate::machine_select::DIGGER_CABS.lock() {
        *v = cabs;
    }
    let mut h = DefaultHasher::new();
    for j in &w.cleanups {
        (j.id, (j.progress() * 50.0) as u32, j.anchor).hash(&mut h);
        hash_f32s(&mut h, [j.center, SVec2::splat(j.radius)]);
    }
    w.relief.hash(&mut h);
    let key = h.finish();
    if state.key == Some(key) && !sim.full_rebuild {
        return;
    }
    state.key = Some(key);
    for e in state.ents.drain(..) {
        commands.entity(e).despawn();
    }
    if w.cleanups.is_empty() {
        return;
    }
    let y = |p: SVec2| nd_procgen::drawn_ground::surface(w, p);
    let mut g = Geometry::default();
    let parts = [(Part::House, house()), (Part::Boom, boom()), (Part::Stick, stick()), (Part::Bucket, bucket())];
    let tracks = undercarriage();
    for j in &w.cleanups {
        let c = j.center;
        let seed = j.id as u64 ^ 0xC1EA;
        // Fresh earth out to the dig front, on the land (not the streets
        // and pavements): square cells following the ground. [r34-builders]
        // Rings dug a while back are filled with topsoil, then green over.
        let dug = j.dug_radius().max(6.0);
        let cell = (dug / 25.0).max(4.0);
        let n = (dug / cell).ceil() as i32;
        for gy in -n..n {
            for gx in -n..n {
                let lo = c + SVec2::new(gx as f32, gy as f32) * cell;
                let mid = lo + SVec2::splat(cell * 0.5);
                let r = mid.distance(c);
                if r > dug || on_street(w, mid) {
                    continue;
                }
                // When this ring was dug (the dig grows evenly in area),
                // and how long ago.
                let ago = j.progress() - (r / j.radius.max(1.0)).powi(2);
                if ago > GREEN_AFTER {
                    continue;
                }
                let col = if ago > FILL_AFTER { TOPSOIL } else { EARTH };
                let p = |q: SVec2| Vec3::new(q.x, y(q) + 0.12, q.y);
                let (a, b, cc, d) = (lo, lo + SVec2::new(cell, 0.0), lo + SVec2::splat(cell), lo + SVec2::new(0.0, cell));
                g.part(Surface::Dirt).quad_facing([p(a), p(b), p(cc), p(d)], Vec3::Y, col);
            }
        }
        // Posts and tape round the whole site.
        let posts = ((TAU * j.radius / 9.0) as usize).clamp(12, 120);
        let at = |k: usize| c + SVec2::from_angle(k as f32 / posts as f32 * TAU) * j.radius;
        for k in 0..posts {
            let (p, q) = (at(k), at(k + 1));
            g.part(Surface::Matte).cylinder(p, 0.05, 0.05, y(p), y(p) + 1.1, 5, [0.9, 0.9, 0.85, 1.0]);
            let d = (q - p).normalize_or_zero();
            let nrm = Vec3::new(d.y, 0.0, -d.x);
            for (hgt, col) in [(1.0, [0.95, 0.1, 0.08, 1.0]), (0.6, [0.95, 0.95, 0.95, 1.0])] {
                let (a, b) = (Vec3::new(p.x, y(p) + hgt, p.y), Vec3::new(q.x, y(q) + hgt, q.y));
                g.part(Surface::Matte).quad_facing([a, b, b + Vec3::Y * 0.08, a + Vec3::Y * 0.08], nrm, col);
                g.part(Surface::Matte).quad_facing([b, a, a + Vec3::Y * 0.08, b + Vec3::Y * 0.08], -nrm, col);
            }
        }
        // Spoil heaps along the front, more as the dig goes on, where the
        // ground is open.
        let ground = DigGround::of(w, j);
        let heaps = 3 + (j.progress() * 8.0) as usize;
        for k in 0..heaps {
            let a = (k as f32 + nd_sim::pedestrians::hash01(seed, k as u64, 1)) / heaps as f32 * TAU;
            let p = c + SVec2::from_angle(a) * (dug + 4.0).min(j.radius - 3.0).max(3.0);
            if !ground.open(p) {
                continue;
            }
            let r = 2.2 + 1.5 * nd_sim::pedestrians::hash01(seed, k as u64, 2);
            g.part(Surface::Dirt).cylinder(p, r, r * 0.25, y(p), y(p) + r * 0.7, 9, SPOIL);
        }
        // The excavators on the front (`machine_select::cleanup_diggers`:
        // the same places the click looks at).
        for (k, rig) in cleanup_diggers(w, j).into_iter().enumerate() {
            let Some((p, yaw)) = rig else { continue };
            let phase = nd_sim::pedestrians::hash01(seed, k as u64, 3);
            let base = commands.spawn((Transform::from_xyz(p.x, y(p) + 0.02, p.y).with_rotation(Quat::from_rotation_y(yaw)), Visibility::Inherited, CleanupTag)).id();
            state.ents.push(base);
            spawn_parts(&mut commands, &mut meshes, &mats, &tracks, base);
            // The house swings on the ring; the boom on its foot, the stick
            // at the boom's nose, the bucket at the stick's end.
            let mut parent = base;
            for (part, geo) in &parts {
                let at = match part {
                    Part::House => Vec3::ZERO,
                    Part::Boom => BOOM_FOOT,
                    Part::Stick => BOOM_NOSE,
                    Part::Bucket => STICK_END,
                };
                let node = commands.spawn((Transform::from_translation(at), Visibility::Inherited, Digger { job: j.id, k: k as u8, part: *part, phase }, ChildOf(parent))).id();
                spawn_parts(&mut commands, &mut meshes, &mats, geo, node);
                parent = node;
            }
        }
    }
    if g.triangle_count() > 0 {
        state.ents.extend(spawn_geometry(&mut commands, &mut meshes, &mats, &g, CleanupTag));
    }
}

/// One mesh per surface of `g`, children of `parent`.
fn spawn_parts(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, g: &Geometry, parent: Entity) {
    for (s, data) in g.iter() {
        if data.positions.is_empty() {
            continue;
        }
        let mut e = commands.spawn((Mesh3d(meshes.add(to_mesh(data, !s.is_glow()))), MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, ChildOf(parent)));
        if s.is_glow() {
            e.insert((NotShadowCaster, NotShadowReceiver));
        }
    }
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
}
