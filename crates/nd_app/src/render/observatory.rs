//! [r25-viewdeck] (PT30-8, Harvey: "make this look cooler and 'open up' so
//! it can point to different spots at night and close during the day")
//! Observatory domes that work. The observatory's generator draws each
//! dome's shell and leaves its slit, shutter and telescope out
//! (`nd_procgen::DomeRig`, `Ctx::animated_rotors`); here every dome gets
//! them as entities of their own:
//! - the shutter opens up and over the crown at dusk and closes at dawn,
//!   and stays shut under heavy cloud or rain (`weather.cloud`, the same
//!   threshold the rain starts at) or while the building is shut down
//!   (unpowered, abandoned);
//! - while it is open the dome turns now and then to a new part of the
//!   sky and the telescope tilts to a new altitude, slowly, at real
//!   speeds (a dome turns about 3 degrees a second, a telescope slews
//!   about 1.5), and pokes out of the slit;
//! - a faint red work light shows in the open slit after dark.
//!
//! Where it points next is a hash of the dome and the quarter hour (no
//! state in the sim); the motion is on the wall clock, as the wind
//! turbines' is, and stops while the game is paused. A dome first seen
//! (a load, a screenshot) starts where it is aiming.
//!
//! The registry of drawn domes and viewers is filled by
//! `buildings::append_building` as it meshes each building.

use bevy::prelude::*;
use nd_procgen::{dome_rig_parts, Surface};
use nd_sim::BuildingId;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

use super::{shared_mesh, Lighting, Materials};
use crate::sim::Sim;

/// How fast a dome turns, radians a second (3 degrees).
pub(crate) const DOME_TURN: f32 = 3.0 * std::f32::consts::PI / 180.0;
/// How fast a telescope tilts, radians a second (1.5 degrees).
pub(crate) const SCOPE_TILT: f32 = 1.5 * std::f32::consts::PI / 180.0;
/// The shutter's travel a second, as a share of full open (about 25 s
/// from shut to open, as a motorised up-and-over shutter takes).
pub(crate) const SHUTTER_RATE: f32 = 0.04;
/// How far the shutter turns over the crown when open, radians: its far
/// end comes down to the springing on the far side, no further.
const SHUTTER_OPEN: f32 = std::f32::consts::PI - nd_procgen::SLIT_ARC;
/// The sun this far below the horizon (its height on the unit sphere):
/// dusk, the shutter opens; above it at dawn, it closes.
const DUSK: f32 = -0.035;
/// Cloud over this shuts the domes (the rain begins at 0.6:
/// `nd_sim::weather::RAIN_CLOUD`).
pub(crate) const CLOUD_SHUT: f32 = 0.55;
/// Game minutes a target holds before the dome picks a new spot.
const AIM_MINUTES: u64 = 15;
/// The telescope's length out of the pivot over the dome's radius: inside
/// the shell when parked, out of the slit when observing. Parked, the
/// pivot (0.3 r) plus this plus the tube's radius (0.125 r) stays under
/// the crown at any tilt (0.78 poked through a shut dome by day).
const SCOPE_IN: f32 = 0.5;
/// The telescope tube's outer radius over the dome's (`dome_rig_parts`).
#[cfg(test)]
const SCOPE_RADIUS: f32 = 0.125;
const SCOPE_OUT: f32 = 1.14;
/// The pivot's height over the springing, as a share of the radius.
const PIVOT: f32 = 0.3;

/// The domes and viewers drawn per building (world, raised onto the pad),
/// with a count bumped each time a building's are replaced.
#[derive(Default)]
pub(crate) struct Registry {
    pub(crate) by_building: HashMap<BuildingId, (u64, Vec<nd_procgen::surface::DomeRig>, Vec<nd_procgen::surface::ViewerSpot>)>,
    next: u64,
}

pub(crate) static REGISTRY: std::sync::LazyLock<std::sync::Mutex<Registry>> = std::sync::LazyLock::new(Default::default);

/// [r25-viewdeck fix] Counts the cities drawn: bumped by [`forget_city`]
/// so the per-tick caches of who stands at a viewer or in a ferry queue
/// (`citizens::viewer_spots`, `ferry_queue_spots`) start over with a new
/// city whose tick and head count may match the old one's.
pub(crate) static CITY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// [r25-viewdeck fix] A different city now runs (a load, a new game): the
/// domes and viewers drawn for the old one go before the new one is
/// meshed, so its building ids (reused by the new world) show no phantom
/// domes or stale viewers.
pub(crate) fn forget_city() {
    CITY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut r) = REGISTRY.lock() {
        r.by_building.clear();
    }
}

/// Keep building `id`'s drawn domes and viewers (none: forget it).
pub(super) fn keep(id: BuildingId, domes: &[nd_procgen::surface::DomeRig], viewers: &[nd_procgen::surface::ViewerSpot]) {
    let Ok(mut r) = REGISTRY.lock() else { return };
    if domes.is_empty() && viewers.is_empty() {
        r.by_building.remove(&id);
        return;
    }
    if r.by_building.get(&id).is_some_and(|(_, d, v)| d == domes && v == viewers) {
        return;
    }
    r.next += 1;
    let n = r.next;
    r.by_building.insert(id, (n, domes.to_vec(), viewers.to_vec()));
}


#[derive(Component)]
pub(super) struct DomePart {
    building: BuildingId,
    dome: usize,
    part: Part,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Slit,
    Shutter,
    Scope,
}

/// One dome's pose: azimuth (radians about the vertical), the telescope's
/// altitude, the shutter's opening (0 shut .. 1 open).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose {
    pub az: f32,
    pub alt: f32,
    pub open: f32,
}

/// Where dome `k` of building `seed` aims in aim window `slot`: an
/// azimuth anywhere, an altitude 25 to 70 degrees up.
pub(crate) fn aim(seed: u64, k: usize, slot: u64) -> (f32, f32) {
    let h = nd_sim::hash::mix(seed ^ (k as u64).wrapping_mul(0x9E37_79B9), slot);
    let az = (h & 0xFFFF) as f32 / 65535.0 * TAU;
    let alt = (25.0 + ((h >> 16) & 0xFFFF) as f32 / 65535.0 * 45.0).to_radians();
    (az, alt)
}

/// Is the shutter wanted open: after dusk, before dawn, under a clear
/// enough sky, with the building working?
pub(crate) fn wants_open(day_fraction: f32, cloud: f32, working: bool) -> bool {
    let dark = nd_sim::power::sun_direction(day_fraction).is_none_or(|d| d[1] < DUSK);
    dark && cloud < CLOUD_SHUT && working
}

/// Step `pose` towards the target over `dt` wall seconds: the shutter
/// first, the dome and telescope only while it is open (they park when it
/// shuts: the telescope upright, the dome where it was).
pub(crate) fn step(pose: Pose, open: bool, target: (f32, f32), dt: f32) -> Pose {
    let want_open = if open { 1.0 } else { 0.0 };
    let mut p = pose;
    p.open += (want_open - p.open).clamp(-SHUTTER_RATE * dt, SHUTTER_RATE * dt);
    let (az, alt) = if open { target } else { (p.az, FRAC_PI_2 * 0.98) };
    let d = (az - p.az + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI;
    p.az = (p.az + d.clamp(-DOME_TURN * dt, DOME_TURN * dt)).rem_euclid(TAU);
    p.alt += (alt - p.alt).clamp(-SCOPE_TILT * dt, SCOPE_TILT * dt);
    p
}

#[derive(Default)]
pub(super) struct ObsState {
    /// Entities per building, with the registry entry they were made from.
    spawned: HashMap<BuildingId, (u64, Vec<Entity>)>,
    poses: HashMap<(BuildingId, usize), Pose>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_observatories(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    mats: Res<Materials>,
    lighting: Res<Lighting>,
    time: Res<Time>,
    mut state: Local<ObsState>,
    mut q: Query<(&DomePart, &mut Transform)>,
) {
    let _t = crate::frame_stats::span("sync_observatories");
    let w = &sim.world;
    if sim.full_rebuild {
        for (_, (_, ents)) in state.spawned.drain() {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
        state.poses.clear();
    }
    let reg: Vec<(BuildingId, u64, Vec<nd_procgen::surface::DomeRig>)> = match REGISTRY.lock() {
        Ok(mut r) => {
            // Forget buildings gone or no longer an observatory.
            r.by_building.retain(|id, _| w.buildings.contains_key(*id));
            r.by_building.iter().filter(|(_, e)| !e.1.is_empty()).map(|(id, e)| (*id, e.0, e.1.clone())).collect()
        }
        Err(_) => return,
    };
    let live: Vec<BuildingId> = reg.iter().map(|r| r.0).collect();
    let gone: Vec<BuildingId> = state.spawned.keys().copied().filter(|b| !live.contains(b)).collect();
    for b in gone {
        if let Some((_, ents)) = state.spawned.remove(&b) {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
        state.poses.retain(|k, _| k.0 != b);
    }
    if reg.is_empty() {
        return;
    }
    let t = if lighting.follow_clock { w.clock.day_fraction() } else { (lighting.hour / 24.0).rem_euclid(1.0) };
    let cloud = w.weather.cloud;
    let slot = w.clock.tick / AIM_MINUTES;
    let dt = if sim.paused { 0.0 } else { time.delta_secs().min(0.1) };
    for (id, n, domes) in &reg {
        let Some(b) = w.buildings.get(*id) else { continue };
        let working = b.operating() && b.powered > 0.3;
        let open = wants_open(t, cloud, working);
        for (k, _) in domes.iter().enumerate() {
            let target = aim(b.seed, k, slot);
            let pose = state.poses.entry((*id, k)).or_insert(Pose { az: target.0, alt: if open { target.1 } else { FRAC_PI_2 * 0.98 }, open: if open { 1.0 } else { 0.0 } });
            // Paused (or the hour pinned while paused): shown as it would
            // stand by now, not frozen mid-way.
            *pose = if sim.paused { step(*pose, open, target, 3600.0) } else { step(*pose, open, target, dt) };
        }
        if state.spawned.get(id).is_some_and(|(m, _)| m == n) {
            continue;
        }
        if let Some((_, ents)) = state.spawned.remove(id) {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
        let mut ents = Vec::new();
        for (k, d) in domes.iter().enumerate() {
            let (slit, shutter, scope) = dome_rig_parts(d.radius, d.main);
            for (part, geo) in [(Part::Slit, &slit), (Part::Shutter, &shutter), (Part::Scope, &scope)] {
                for (s, m) in geo.iter() {
                    let mut e = commands.spawn((Mesh3d(meshes.add(shared_mesh(m, !s.is_glow()))), MeshMaterial3d(mats.surface(s)), Transform::from_translation(Vec3::from(d.at)), DomePart { building: *id, dome: k, part }, super::BuildingTag));
                    if s == Surface::Glow {
                        e.insert((bevy::light::NotShadowCaster, bevy::light::NotShadowReceiver));
                    }
                    ents.push(e.id());
                }
            }
        }
        state.spawned.insert(*id, (*n, ents));
    }
    let lookup: HashMap<(BuildingId, usize), (Vec3, f32)> = reg.iter().flat_map(|(id, _, domes)| domes.iter().enumerate().map(move |(k, d)| ((*id, k), (Vec3::from(d.at), d.radius)))).collect();
    for (p, mut tf) in &mut q {
        let (Some(pose), Some(&(at, r))) = (state.poses.get(&(p.building, p.dome)), lookup.get(&(p.building, p.dome))) else { continue };
        *tf = part_transform(p.part, at, r, *pose);
    }
}

/// Where a part stands for `pose`: the slit faces the azimuth; the shutter
/// turns over the crown as it opens; the telescope pivots above the
/// springing, tilted to its altitude, out of the slit only when open.
fn part_transform(part: Part, at: Vec3, r: f32, pose: Pose) -> Transform {
    // +x of the parts faces the azimuth (x, z) = (cos az, sin az).
    let yaw = Quat::from_rotation_y(-pose.az);
    match part {
        Part::Slit => Transform::from_translation(at).with_rotation(yaw),
        Part::Shutter => Transform::from_translation(at).with_rotation(yaw * Quat::from_rotation_z(SHUTTER_OPEN * pose.open)),
        Part::Scope => {
            let len = r * (SCOPE_IN + (SCOPE_OUT - SCOPE_IN) * ((pose.open - 0.8) / 0.2).clamp(0.0, 1.0));
            Transform::from_translation(at + Vec3::Y * r * PIVOT).with_rotation(yaw * Quat::from_rotation_z(pose.alt)).with_scale(Vec3::new(len, 1.0, 1.0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shut by day, open at night under a clear sky, shut under cloud or
    /// with the building down.
    #[test]
    fn the_shutter_opens_at_night_in_clear_weather() {
        assert!(!wants_open(0.5, 0.2, true), "noon");
        assert!(wants_open(0.0, 0.2, true), "midnight, clear");
        assert!(!wants_open(0.0, 0.8, true), "midnight, raining");
        assert!(!wants_open(0.0, 0.2, false), "midnight, the building down");
    }

    /// The dome turns at a real dome's few degrees a second, never jumps;
    /// it reaches a new spot within a minute or two; the shutter takes
    /// about 25 seconds; shut, the telescope parks upright.
    #[test]
    fn domes_turn_slowly_to_a_new_spot() {
        let start = Pose { az: 0.0, alt: 0.6, open: 1.0 };
        let target = (std::f32::consts::PI * 0.5, 1.0);
        let one = step(start, true, target, 1.0);
        assert!((one.az - DOME_TURN).abs() < 1e-5, "three degrees in a second: {}", one.az);
        let mut p = start;
        for _ in 0..60 {
            p = step(p, true, target, 1.0);
        }
        assert!((p.az - target.0).abs() < 1e-4 && (p.alt - target.1).abs() < 1e-4, "there within a minute: {p:?}");
        // The short way round.
        let q = step(Pose { az: 0.1, alt: 0.6, open: 1.0 }, true, (TAU - 0.1, 0.6), 1.0);
        assert!(q.az < 0.1, "back past north, the short way: {}", q.az);
        let mut s = Pose { az: 0.0, alt: 1.0, open: 1.0 };
        let mut secs = 0;
        while s.open > 0.0 {
            s = step(s, false, target, 1.0);
            secs += 1;
        }
        assert!((20..=30).contains(&secs), "shut in {secs} s");
        for _ in 0..60 {
            s = step(s, false, target, 1.0);
        }
        assert!(s.alt > 1.4, "parked upright: {}", s.alt);
    }

    #[test]
    fn each_dome_aims_somewhere_of_its_own() {
        let a: Vec<(f32, f32)> = (0..8).map(|slot| aim(42, 0, slot)).collect();
        assert!(a.windows(2).all(|w| w[0] != w[1]));
        assert_ne!(aim(42, 0, 3), aim(42, 1, 3));
        for (az, alt) in a {
            assert!((0.0..TAU).contains(&az));
            assert!((25f32.to_radians()..=70.5f32.to_radians()).contains(&alt));
        }
        // Out of the slit when observing; inside when parked.
        let open = part_transform(Part::Scope, Vec3::ZERO, 6.0, Pose { az: 0.0, alt: 0.5, open: 1.0 });
        let shut = part_transform(Part::Scope, Vec3::ZERO, 6.0, Pose { az: 0.0, alt: 1.5, open: 0.0 });
        assert!(open.scale.x > 6.0 && shut.scale.x < 6.0 * 0.8);
    }

    /// A new city starts with no domes or viewers of the old one's.
    #[test]
    fn a_new_city_forgets_the_old_ones_domes() {
        let id = BuildingId::default();
        keep(id, &[nd_procgen::surface::DomeRig { at: Default::default(), radius: 5.0, main: true }], &[]);
        assert!(REGISTRY.lock().unwrap().by_building.contains_key(&id));
        let before = CITY.load(std::sync::atomic::Ordering::Relaxed);
        forget_city();
        assert!(!REGISTRY.lock().unwrap().by_building.contains_key(&id));
        assert!(CITY.load(std::sync::atomic::Ordering::Relaxed) > before);
    }

    /// A shut dome hides its telescope: the parked tip (and the tube round
    /// it) stays inside the shell at every tilt it passes through while
    /// the shutter closes, from 0 to 90 degrees.
    #[test]
    fn a_parked_scope_stays_inside_the_shell() {
        for r in [2.5f32, 4.5, 9.0] {
            for k in 0..=18 {
                let alt = k as f32 / 18.0 * FRAC_PI_2;
                for open in [0.0f32, 0.5, 0.8] {
                    let tf = part_transform(Part::Scope, Vec3::ZERO, r, Pose { az: 1.0, alt, open });
                    let tip = tf.transform_point(Vec3::X);
                    assert!(tip.length() + r * SCOPE_RADIUS < r, "r {r} alt {alt} open {open}: tip {tip:?} at {:.2} r", tip.length() / r);
                }
            }
        }
    }
}
