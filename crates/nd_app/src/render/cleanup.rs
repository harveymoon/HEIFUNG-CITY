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
//! and each excavator's driver stands in its cab. The excavator
//! (`nd_procgen::excavator`) works a dig cycle while its driver is in the
//! cab. The dug earth is filled and seeded
//! back to the ground ring by ring as the dig moves on, so a finished job
//! leaves no brown patch. Clicks: `machine_select`.
//!
//! The ground, fence and heaps are one merged geometry, rebuilt when a crew
//! comes or goes or its dig moves on a step (every 2%); the excavators are
//! their own entities so they can work every frame.

use super::*;
use crate::machine_select::{cleanup_diggers, on_street, DigGround};
use nd_procgen::excavator::{self as rig, BOOM_FOOT, BOOM_NOSE, STICK_END};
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

/// The dig's progress past which a ring is filled back (topsoil), and past
/// which it has greened over (not drawn).
const FILL_AFTER: f32 = 0.12;
const GREEN_AFTER: f32 = 0.3;

/// Seconds of a real dig cycle (a 20 t excavator: about 20).
const CYCLE_S: f32 = 20.0;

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
        let (swing, boom, stick, curl) = rig::dig_pose(d.phase);
        match d.part {
            Part::House => {
                tf.rotation = Quat::from_rotation_y(swing);
                if let Some(Some(c)) = driver {
                    let at = gt.transform_point(rig::DRIVER_AT);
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
    let parts = [(Part::House, rig::house()), (Part::Boom, rig::boom()), (Part::Stick, rig::stick()), (Part::Bucket, rig::bucket())];
    let tracks = rig::undercarriage();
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
        fence(w, j, y, &mut g);
        // Spoil heaps along the front, more as the dig goes on, where the
        // ground is open.
        let ground = DigGround::of(w, j);
        let heaps = 3 + (j.progress() * 8.0) as usize;
        for k in 0..heaps {
            let a = (k as f32 + nd_sim::pedestrians::hash01(seed, k as u64, 1)) / heaps as f32 * TAU;
            let p = c + SVec2::from_angle(a) * (dug + 4.0).min(j.radius - 3.0).max(3.0);
            let r = 2.2 + 1.5 * nd_sim::pedestrians::hash01(seed, k as u64, 2);
            if ground.open(p, r) {
                g.part(Surface::Dirt).cylinder(p, r, r * 0.25, y(p), y(p) + r * 0.7, 9, SPOIL);
            }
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

/// Posts and tape around the whole site, [r45-polish] open where a street or
/// a highway runs through it (the tape hung across the lanes, and the traffic
/// drove through it).
fn fence(w: &nd_sim::World, j: &nd_sim::world::CleanupJob, y: impl Fn(SVec2) -> f32, g: &mut Geometry) {
    let posts = ((TAU * j.radius / 9.0) as usize).clamp(12, 120);
    let at = |k: usize| j.center + SVec2::from_angle(k as f32 / posts as f32 * TAU) * j.radius;
    for k in 0..posts {
        let (p, q) = (at(k), at(k + 1));
        if on_street(w, p) {
            continue;
        }
        g.part(Surface::Matte).cylinder(p, 0.05, 0.05, y(p), y(p) + 1.1, 5, [0.9, 0.9, 0.85, 1.0]);
        if (1..=6).any(|i| on_street(w, p.lerp(q, i as f32 / 6.0))) {
            continue;
        }
        let d = (q - p).normalize_or_zero();
        let nrm = Vec3::new(d.y, 0.0, -d.x);
        for (hgt, col) in [(1.0, [0.95, 0.1, 0.08, 1.0]), (0.6, [0.95, 0.95, 0.95, 1.0])] {
            let (a, b) = (Vec3::new(p.x, y(p) + hgt, p.y), Vec3::new(q.x, y(q) + hgt, q.y));
            g.part(Surface::Matte).quad_facing([a, b, b + Vec3::Y * 0.08, a + Vec3::Y * 0.08], nrm, col);
            g.part(Surface::Matte).quad_facing([b, a, a + Vec3::Y * 0.08, b + Vec3::Y * 0.08], -nrm, col);
        }
    }
}

/// One mesh per surface of `g`, children of `parent`.
fn spawn_parts(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, g: &Geometry, parent: Entity) {
    for (s, data) in g.iter() {
        if data.positions.is_empty() {
            continue;
        }
        let mut e = commands.spawn((Mesh3d(meshes.add(to_mesh(data, !s.is_glow()))), MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, ChildOf(parent)));
        shadows_of(&mut e, s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r45-polish] The tape around a clean-up beside a road ends at the road,
    /// on both sides of it.
    #[test]
    fn the_tape_stops_at_a_street() {
        let mut w = nd_sim::World::new(nd_sim::WorldConfig::default());
        w.roads.add_polyline(&[SVec2::new(-200.0, 0.0), SVec2::new(200.0, 0.0)], 1, 1);
        for off in [0.0, 12.0, 25.0] {
            let j = nd_sim::world::CleanupJob { id: 1, center: SVec2::new(0.0, off), radius: 30.0, start_tick: 0, hours: 10, done: 5, cost: 0.0, amount: 1.0, contractor: None, firm: String::new(), anchor: None, part: 0.0, crew: None };
            let mut g = Geometry::default();
            fence(&w, &j, |_| 0.0, &mut g);
            let (mut sides, mut n) = ([0; 2], 0);
            for (_, m) in g.iter() {
                for t in m.indices.chunks(3) {
                    let at = |i: u32| SVec2::new(m.positions[i as usize][0], m.positions[i as usize][2]);
                    let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
                    for q in [a, b, c, (a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5] {
                        assert!(!on_street(&w, q), "tape or a post on the street at {q}");
                    }
                    sides[(a.y > 0.0) as usize] += 1;
                    n += 1;
                }
            }
            assert!(n > 150 && sides[0] > 20 && sides[1] > 20, "{off}: {n} triangles, {sides:?}");
        }
    }
}
