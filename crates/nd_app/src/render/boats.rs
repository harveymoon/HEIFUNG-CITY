//! [r18-water] The residents' private boats (`nd_sim::boats`): each drawn
//! where the sim has it, at its berth (a marina's, or its owner's own dock
//! off a waterfront home) or out on a trip, rolling a little on the water,
//! a planing boat's bow up at speed, a sailing boat heeled; its navigation
//! lights on in the dark. [r46-boats] Out on the water its owner is at the
//! wheel, or astride a jet ski, and whoever the sim has with them (`stand_ins`)
//! on the seats and at the rail (`boats::private_boat_places`).
//! The home docks are drawn here too, rebuilt when the set of them changes.
//!
//! [`wakes`] lists every boat under way (ferries, freighters, trawlers and
//! the private boats) for the water shader's wakes (`water_look`).

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use nd_procgen::people::{Duty, StandIn, Stance};
use nd_procgen::terrain::boats::{self, Post};
use nd_procgen::Surface;
use nd_sim::boats::{BoatId, BoatKind, Leg};
use nd_sim::landscape::WATER_LEVEL;
use nd_sim::{Vec2 as SVec2, World};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use super::stand_ins::{self, Someone};
use super::{despawn_all, night_strength, shared_mesh, spawn_geometry, Lighting, Materials};
use crate::assets::GameAssets;
use crate::sim::Sim;

#[derive(Component, Clone)]
pub(super) struct PrivateBoatTag;

#[derive(Component, Clone)]
pub(super) struct HomeJettyTag;

struct Ents {
    body: Entity,
    glow: Entity,
    /// Its light bar or its cargo.
    extra: Entity,
    look: (BoatKind, u8),
}

#[derive(Default)]
pub(super) struct BoatsRender {
    meshes: HashMap<(BoatKind, u8), (Handle<Mesh>, Handle<Mesh>, Handle<Mesh>)>,
    boats: HashMap<BoatId, Ents>,
    riders: Vec<Entity>,
}

fn look(kind: BoatKind, seed: u64) -> (BoatKind, u8) {
    (kind, (nd_sim::hash::mix2(seed, 0x100C) % boats::private_boat_variants(kind) as u64) as u8)
}

fn yaw_rot(dir: SVec2) -> Quat {
    Quat::from_rotation_y(-dir.y.atan2(dir.x))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_private_boats(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    lighting: Res<Lighting>,
    time: Res<Time>,
    mut st: Local<BoatsRender>,
    mut q: Query<(&mut Transform, &mut Visibility), With<PrivateBoatTag>>,
    mut riders: Query<(&mut Someone, &mut Transform), Without<PrivateBoatTag>>,
) {
    let _t = crate::frame_stats::span("sync_private_boats");
    let w = &sim.world;
    if w.boats.boats.is_empty() && st.boats.is_empty() {
        return;
    }
    if assets.palette_changed || sim.full_rebuild {
        for (_, e) in st.boats.drain() {
            for x in [e.body, e.glow, e.extra] {
                commands.entity(x).despawn();
            }
        }
        st.meshes.clear();
    }
    // Boats come and go with their owners and berths.
    let gone: Vec<BoatId> = st.boats.iter().filter(|(id, e)| w.boats.boats.get(**id).is_none_or(|b| look(b.kind, b.seed) != e.look)).map(|(id, _)| *id).collect();
    for id in gone {
        if let Some(e) = st.boats.remove(&id) {
            for x in [e.body, e.glow, e.extra] {
                commands.entity(x).despawn();
            }
        }
    }
    let hidden = (Transform::IDENTITY, Visibility::Hidden, PrivateBoatTag);
    for (id, b) in w.boats.boats.iter() {
        if st.boats.contains_key(&id) {
            continue;
        }
        let lk = look(b.kind, b.seed);
        let (body, glow, extra) = st
            .meshes
            .entry(lk)
            .or_insert_with(|| {
                let (m, g, r) = boats::private_boat_mesh(lk.0, lk.1, &assets.palette);
                (meshes.add(shared_mesh(&m, true)), meshes.add(shared_mesh(&g, false)), meshes.add(shared_mesh(&r, true)))
            })
            .clone();
        let ents = Ents {
            body: commands.spawn((Mesh3d(body), MeshMaterial3d(mats.surface(Surface::Panel)), hidden.clone())).id(),
            glow: commands.spawn((Mesh3d(glow), MeshMaterial3d(mats.glow()), NotShadowCaster, NotShadowReceiver, hidden.clone())).id(),
            extra: commands.spawn((Mesh3d(extra), MeshMaterial3d(mats.surface(Surface::Panel)), NotShadowCaster, hidden.clone())).id(),
            look: lk,
        };
        st.boats.insert(id, ents);
    }
    let f = sim.frac();
    let dark = night_strength(&sim, &lighting) > 0.25;
    let t = time.elapsed_secs();
    let mps = w.config.traffic_seconds_per_tick.max(1e-3);
    let mut riding: Vec<(Someone, Transform)> = Vec::new();
    for (id, e) in st.boats.iter() {
        let Some(b) = w.boats.boats.get(*id) else { continue };
        let (p, dir) = b.drawn(f);
        let ph = (b.seed % 97) as f32 * 0.37;
        let speed = b.speed_per_tick() / mps;
        let out = b.trip.is_some();
        // A slow roll and pitch on the water (less at the berth); a
        // planing boat lifts its bow with speed, a sailing boat heels.
        let roll = if out { 0.04 } else { 0.015 };
        let mut tilt = Quat::from_rotation_x(roll * (t * 0.8 + ph).sin()) * Quat::from_rotation_z(roll * 0.6 * (t * 0.6 + ph).cos());
        let moving = b.trip.as_ref().is_some_and(|t| t.leg != Leg::Stay) && speed > 0.3;
        if moving {
            let bow = match b.kind {
                BoatKind::Runabout | BoatKind::JetSki | BoatKind::FishingBoat => (speed / 12.0).min(1.0) * 0.08,
                BoatKind::Yacht => (speed / 9.0).min(1.0) * 0.03,
                BoatKind::Sailboat => 0.0,
                // [r18-eboats] The launches plane; the fireboat ploughs.
                BoatKind::PoliceBoat | BoatKind::WaterAmbulance => (speed / 15.0).min(1.0) * 0.07,
                BoatKind::Fireboat => (speed / 10.0).min(1.0) * 0.025,
                // [r22-islands] A laden barge sits flat.
                BoatKind::WorksBarge => 0.0,
            };
            tilt *= Quat::from_rotation_z(bow);
            if b.kind == BoatKind::Sailboat {
                tilt *= Quat::from_rotation_x(0.16 + 0.03 * (t * 0.5 + ph).sin());
            }
        }
        let tf = Transform::from_translation(Vec3::new(p.x, WATER_LEVEL, p.y)).with_rotation(yaw_rot(dir) * tilt);
        let show = |q: &mut Query<(&mut Transform, &mut Visibility), With<PrivateBoatTag>>, ent: Entity, on: bool| {
            if let Ok((mut x, mut v)) = q.get_mut(ent) {
                *x = tf;
                *v = if on { Visibility::Inherited } else { Visibility::Hidden };
            }
        };
        show(&mut q, e.body, true);
        show(&mut q, e.glow, dark && (out || b.kind == BoatKind::Yacht));
        if b.kind.is_emergency() {
            // [r18-eboats] The light bar on a call, flashing.
            let flash = ((t * 4.0 + ph) as i64) % 2 == 0;
            show(&mut q, e.extra, b.duty.is_some() && flash);
        } else if b.kind == BoatKind::WorksBarge {
            // [r22-islands] A works barge's deck cargo while laden.
            show(&mut q, e.extra, b.barge.as_ref().is_some_and(|r| !r.loads.is_empty()));
            // [r23-islands] Unloading at the landing: the stacks on deck go
            // down as they are carried ashore.
            if let Some(k) = b.barge.as_ref().and_then(|r| barge_unload_left(w, r, f)) {
                if let Ok((mut x, _)) = q.get_mut(e.extra) {
                    let deck = boats::WORKS_BARGE_DECK_Y;
                    x.scale = Vec3::new(1.0, k, 1.0);
                    x.translation.y += deck * (1.0 - k);
                }
            }
        } else if out {
            for (c, place) in b.aboard.iter().filter_map(|c| w.citizens.get(*c)).zip(boats::private_boat_places(e.look.0, e.look.1)) {
                let (duty, stance) = match place.post {
                    _ if b.kind == BoatKind::JetSki => (Duty::Afloat, Stance::Astride),
                    Post::Helm => (Duty::Own, Stance::Panel),
                    Post::Seat => (Duty::Own, Stance::Bench),
                    _ => (Duty::Own, Stance::Up),
                };
                let who = Someone { carried: true, reach: super::fleet::PEOPLE_REACH, ..Someone::from(&StandIn::of(c, Vec3::ZERO, 0.0).as_(duty, stance)) };
                riding.push((who, tf * who.stand(place.at, place.yaw)));
            }
        }
    }
    stand_ins::keep(&mut commands, &mut st.riders, &mut riders, &riding, || ());
}

/// [r23-islands] The share of a works barge's deck cargo still aboard
/// while it unloads at the landing (None: not unloading).
fn barge_unload_left(w: &World, r: &nd_sim::world::barges::BargeRun, f: f32) -> Option<f32> {
    use nd_sim::world::barges::{BargePhase, UNLOAD_MINUTES, UNLOAD_PER_METRE};
    if r.phase != BargePhase::Unloading {
        return None;
    }
    let total = (UNLOAD_MINUTES + (r.landing.ashore * UNLOAD_PER_METRE).ceil() as u64).max(1) as f32;
    let left = (r.until as f32 - (w.clock.tick as f32 + f)).max(0.0);
    Some((left / total).clamp(0.15, 1.0))
}

/// The home docks, redrawn when the set of them changes.
pub(super) fn sync_home_jetties(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    existing: Query<Entity, With<HomeJettyTag>>,
    mut last: Local<Option<u64>>,
) {
    let _t = crate::frame_stats::span("sync_home_jetties");
    let w = &sim.world;
    let mut h = DefaultHasher::new();
    for b in w.boats.boats.values() {
        if let Some([a, z]) = b.jetty {
            (b.dock, a.x.to_bits(), a.y.to_bits(), z.x.to_bits(), z.y.to_bits()).hash(&mut h);
        }
    }
    let key = h.finish();
    if *last == Some(key) && !assets.palette_changed && !sim.full_rebuild {
        return;
    }
    *last = Some(key);
    despawn_all(&mut commands, &existing);
    let g = nd_procgen::terrain::home_jetties(w, &assets.palette);
    spawn_geometry(&mut commands, &mut meshes, &mats, &g, HomeJettyTag);
}

/// A boat under way, for the water's wakes: where, which way, how fast
/// (m/s), how long and broad.
#[derive(Clone, Copy, Debug)]
pub(super) struct Wake {
    pub at: SVec2,
    pub dir: SVec2,
    pub speed: f32,
    pub len: f32,
    pub beam: f32,
}

/// Every boat under way on the water: ferries and freighters, trawlers
/// and the private boats, the nearest `max` to `eye` first.
pub(super) fn wakes(w: &World, f: f32, eye: SVec2, max: usize) -> Vec<Wake> {
    let mut out: Vec<Wake> = Vec::new();
    let tps = w.config.traffic_seconds_per_tick.max(1e-3);
    for s in w.ports.ships.values() {
        let ds = (s.s - s.prev_s).abs();
        if ds < 1e-3 {
            continue;
        }
        let (p, d) = s.drawn(f);
        let beam = match s.kind {
            nd_sim::ShipKind::Freighter => 12.0,
            nd_sim::ShipKind::CarFerry => 14.0,
            nd_sim::ShipKind::Ferry => 8.0,
            _ => 4.0,
        };
        out.push(Wake { at: p, dir: d, speed: ds / tps, len: s.length(), beam });
    }
    for fl in w.fishing.fleets.values() {
        for (k, boat) in fl.boats.iter().enumerate() {
            let speed = match boat.phase {
                nd_sim::fishing::TrawlerPhase::Outbound | nd_sim::fishing::TrawlerPhase::Inbound => nd_sim::fishing::STEAM_MPS,
                nd_sim::fishing::TrawlerPhase::Fishing => nd_sim::fishing::TRAWL_MPS,
                _ => continue,
            };
            let (p, d) = fl.boat_drawn(k, f);
            out.push(Wake { at: p, dir: d, speed, len: nd_sim::fishing::TRAWLER_SIZE.0, beam: nd_sim::fishing::TRAWLER_SIZE.1 });
        }
    }
    for b in w.boats.boats.values() {
        let speed = b.speed_per_tick() / tps;
        if speed > 0.3 {
            let (p, d) = b.drawn(f);
            let (len, beam) = b.kind.size();
            out.push(Wake { at: p, dir: d, speed, len, beam });
        }
    }
    out.sort_by(|a, b| a.at.distance_squared(eye).total_cmp(&b.at.distance_squared(eye)));
    out.truncate(max);
    out
}
