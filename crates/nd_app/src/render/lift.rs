//! Setting things on the built ground: static meshes once, movers every frame.
//!
//! [refactor/app] Split out of `render.rs`.

use super::*;

// ── landscape: ground, water, waterworks, ships, and setting things on the ground ──

/// Marker for anything that moves and should stand on the ground (hills,
/// bridge decks): add it to a moving entity and `lift_movers` raises it each
/// frame after its pose is written. Citizens, cars and trains have it implied.
#[derive(Component)]
pub struct Grounded;

/// The lift `lift_movers` last applied, and the height it left the entity
/// at, so a pose not rewritten this frame is not lifted twice.
#[derive(Component)]
pub(super) struct Lifted {
    pub(super) after: f32,
    pub(super) lift: f32,
}

/// [footbridge] The height of the raised way (elevated path, viaduct,
/// bridge) a walker or rider is going along this frame, if any
/// (`World::walker_way_height`): `lift_movers` puts them on it, and with
/// none on the ground. ([r39-people] Not on whatever surface is nearest
/// their last height, as a vehicle: a figure is used again for someone
/// else, so people on benches came out on the viaduct over them.)
#[derive(Component, Default)]
pub struct WayHeight(pub Option<f32>);

/// Set freshly spawned flat-datum meshes (streets, lot fills, previews,
/// overlays, parks, vacant dressing, stops, scatter) on the built ground,
/// and signal lamps with them. Buildings are raised to their pad when they
/// are generated.
#[allow(clippy::type_complexity)]
pub(super) fn lift_spawned(
    sim: Res<Sim>,
    mut meshes: ResMut<Assets<Mesh>>,
    q: Query<&Mesh3d, Or<(Added<LotsTag>, Added<PreviewTag>, Added<ParkTag>, Added<VacantTag>, Added<OverlayTag>, Added<PathsTag>, Added<WalkNetTag>, Added<TransitTag>, Added<ScatterTag>, Added<RingPreviewTag>)>>,
    tolls: Query<&Mesh3d, Added<TollTag>>,
    mut signals: Query<&mut Transform, Added<SignalTag>>,
) {
    let _t = crate::frame_stats::span("lift_spawned");
    let w = &sim.world;
    if !w.relief {
        return;
    }
    // Toll booths and signal lamps belong to a road: they go at its height
    // (a tunnel junction's lamps stay in the tunnel). Lane arrows are drawn
    // at their road's height already (`street::lane_arrows`).
    let on_road = |p: SVec2| match w.roads.nearest_where(p, |s| !s.is_rail()) {
        Some((sid, t, q)) if q.distance(p) < 25.0 => w.road_height(sid, t),
        _ => w.surface_height(p),
    };
    for m in &tolls {
        let Some(mut mesh) = meshes.get_mut(&m.0) else { continue };
        if let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
            for p in pos.iter_mut() {
                p[1] += on_road(SVec2::new(p[0], p[2]));
            }
        }
    }
    // [r16-speed] A big mesh's vertices on several threads (each vertex is
    // lifted alone, so the result is the same): after a load every lot
    // fill, park and overlay comes through here at once (1.1 s on the
    // frame on Harvey's 17,000-person city).
    // The positions are taken out of the meshes, lifted together, and put
    // back; a mesh two entities share is lifted twice, as before.
    use bevy::mesh::VertexAttributeValues as Vav;
    let mut taken: Vec<(AssetId<Mesh>, Vec<[f32; 3]>, u32)> = Vec::new();
    let mut at: HashMap<AssetId<Mesh>, usize> = HashMap::new();
    for m in &q {
        if let Some(&k) = at.get(&m.0.id()) {
            taken[k].2 += 1;
            continue;
        }
        let Some(mut mesh) = meshes.get_mut(&m.0) else { continue };
        match mesh.remove_attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(Vav::Float32x3(pos)) => {
                at.insert(m.0.id(), taken.len());
                taken.push((m.0.id(), pos, 1));
            }
            Some(other) => mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, other),
            None => {}
        }
    }
    // Work in slices of vertices, whichever mesh they belong to.
    let mut jobs: Vec<(&mut [[f32; 3]], u32)> = Vec::new();
    for (_, pos, times) in taken.iter_mut() {
        for c in pos.chunks_mut(2048) {
            jobs.push((c, *times));
        }
    }
    super::mesh_util::par_slices(&mut jobs, 4, |(c, times)| {
        for p in c.iter_mut() {
            for _ in 0..*times {
                p[1] += lie_height(w, SVec2::new(p[0], p[2]));
            }
        }
    });
    drop(jobs);
    for (id, pos, _) in taken {
        if let Some(mut mesh) = meshes.get_mut(id) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        }
    }
    for mut tf in &mut signals {
        tf.translation.y += on_road(SVec2::new(tf.translation.x, tf.translation.z));
    }
}

/// Where lots, parks, overlays and the like are laid on the ground at
/// `p` (`lift_spawned` adds it to every vertex): under a viaduct they stay
/// down (over the water, a bridge deck is the nearest surface).
/// [r16-ground] On the ground as drawn (`nd_procgen::drawn_ground`), not
/// the sim's 4 m raster, which parted from the 8 m mesh by metres on
/// hillsides and ran a slope over the last cell of every levelled lot.
pub(super) fn lie_height(w: &World, p: SVec2) -> f32 {
    nd_procgen::drawn_ground::lie(w, p)
}

/// Raise movers onto the ground after their poses are written.
#[allow(clippy::type_complexity)]
pub(super) fn lift_movers(
    mut commands: Commands,
    sim: Res<Sim>,
    mut surfaces: Local<Option<(u64, u64, u64, u64)>>,
    mut q: Query<(Entity, &mut Transform, Option<&mut Lifted>, Option<Ref<WayHeight>>), (Or<(With<CitizenTag>, With<CarTag>, With<TrainTag>, With<Grounded>)>, Without<SelfLifted>)>,
) {
    let _t = crate::frame_stats::span("lift_movers");
    let w = &sim.world;
    if !w.relief {
        *surfaces = None;
        return;
    }
    // [refactor/app] Lifting is idempotent: a pose not rewritten since the
    // last lift, on surfaces that have not changed (the built ground, the
    // landscape), would get the same lift again. Skip those, so parked
    // cars, clamps and rubble no longer dirty their transforms every frame.
    let key = (sim.generation, w.ground.version(), w.landscape.version(), nd_procgen::drawn_ground::serial());
    let same_surfaces = *surfaces == Some(key);
    // [r16-ground] People, cars' riders and props on the ground as drawn.
    let drawn = nd_procgen::drawn_ground::current(w);
    *surfaces = Some(key);
    for (e, mut tf, lifted, way) in &mut q {
        if same_surfaces && lifted.is_some() && !tf.is_changed() && way.as_ref().is_none_or(|h| !h.is_changed()) {
            continue;
        }
        let base = match &lifted {
            // Not rewritten since the last lift: take the old lift off.
            Some(l) if tf.translation.y == l.after => tf.translation.y - l.lift,
            _ => tf.translation.y,
        };
        // Keep to the level it was on: under a viaduct or on it.
        let at = SVec2::new(tf.translation.x, tf.translation.z);
        let lift = match (way, &lifted) {
            // [footbridge] A person: on the raised way they are on, else on
            // the ground.
            (Some(h), _) if h.0.is_some() => h.0.unwrap_or_default(),
            (None, Some(l)) => drawn.as_ref().map_or_else(|| w.surface_height_near(at, l.lift), |d| d.near(w, at, l.lift)),
            _ => drawn.as_ref().map_or_else(|| w.surface_height_near(at, w.ground_height(at)), |d| d.lie(w, at)),
        };
        tf.translation.y = base + lift;
        let after = tf.translation.y;
        match lifted {
            Some(mut l) => {
                l.after = after;
                l.lift = lift;
            }
            None => {
                commands.entity(e).insert(Lifted { after, lift });
            }
        }
    }
}
