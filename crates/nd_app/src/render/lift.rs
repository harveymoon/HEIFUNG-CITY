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

/// [r45-cars] On a vehicle that stands (`Grounded`): where its axles are. It
/// is set down on both, nose up or down as the ground lies ([`stance`]).
#[derive(Component, Clone, Copy)]
pub(super) struct OnWheels(pub nd_procgen::vehicles::Gear);

/// [r45-cars] How a vehicle stands where its middle is at `at` and it faces
/// `heading`: the height of its middle and how far its nose is up (rad), so
/// that each axle is at the `height` of what is under it. (Standing level, its
/// tires were some 7 cm in the road at one end on a 5 % grade.)
pub(super) fn stance(at: SVec2, heading: f32, gear: &nd_procgen::vehicles::Gear, height: impl Fn(SVec2) -> f32) -> (f32, f32) {
    let ahead = SVec2::new(heading.cos(), heading.sin());
    let (front, rear) = (height(at + ahead * gear.front), height(at + ahead * gear.rear));
    let rise = (front - rear) / gear.wheelbase();
    // No street is as steep: one axle is past an edge (a terrace's wall, the
    // end of a deck). Level, on what its middle is on.
    if rise.abs() > 0.3 {
        return (height(at), 0.0);
    }
    ((front + rear) * 0.5 - rise * (gear.front + gear.rear) * 0.5, rise.atan())
}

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
    mut q: Query<(Entity, &mut Transform, Option<&mut Lifted>, Option<Ref<WayHeight>>, Option<&OnWheels>), (Or<(With<CitizenTag>, With<CarTag>, With<TrainTag>, With<Grounded>)>, Without<SelfLifted>)>,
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
    for (e, mut tf, lifted, way, wheels) in &mut q {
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
        let height = |at: SVec2| match (&way, &lifted) {
            // [footbridge] A person: on the raised way they are on, else on
            // the ground.
            (Some(h), _) if h.0.is_some() => h.0.unwrap_or_default(),
            (None, Some(l)) => drawn.as_ref().map_or_else(|| w.surface_height_near(at, l.lift), |d| d.near(w, at, l.lift)),
            _ => drawn.as_ref().map_or_else(|| w.surface_height_near(at, w.ground_height(at)), |d| d.lie(w, at)),
        };
        let lift = match wheels {
            Some(g) => {
                let ahead = tf.rotation * Vec3::X;
                let heading = ahead.z.atan2(ahead.x);
                let (lift, up) = stance(at, heading, &g.0, height);
                tf.rotation = Quat::from_rotation_y(-heading) * Quat::from_rotation_z(up);
                lift
            }
            None => height(at),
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

#[cfg(test)]
mod tests {
    use super::*;
    use nd_procgen::vehicles::Gear;

    const GEAR: Gear = Gear { front: 1.32, rear: -1.38, joint: None };

    /// Where a vehicle's tires touch, front and rear, and where it stands.
    fn axles(tf: &Transform) -> [(SVec2, f32); 2] {
        [GEAR.front, GEAR.rear].map(|x| tf.transform_point(Vec3::X * x)).map(|p| (SVec2::new(p.x, p.z), p.y))
    }

    /// On a slope both axles are on it, whichever way the vehicle faces; at
    /// an edge it stands level on the side its middle is on.
    #[test]
    fn a_vehicle_stands_on_both_axles() {
        let hill = |p: SVec2| 3.0 + p.x * 0.06 - p.y * 0.05;
        for k in 0..12 {
            let (at, heading) = (SVec2::new(40.0, -17.0), k as f32 * 0.55);
            let (y, up) = stance(at, heading, &GEAR, hill);
            let tf = Transform::from_xyz(at.x, y, at.y).with_rotation(Quat::from_rotation_y(-heading) * Quat::from_rotation_z(up));
            for (p, y) in axles(&tf) {
                assert!((y - hill(p)).abs() < 0.002, "heading {heading}: the tire at {y}, the road at {}", hill(p));
            }
        }
        let terrace = |p: SVec2| if p.x > 1.0 { 2.5 } else { 0.0 };
        assert_eq!(stance(SVec2::ZERO, 0.0, &GEAR, terrace), (0.0, 0.0));
    }

    /// [r45-cars] A car left on a hillside stands on it, body and lamps alike,
    /// and stays as it is when it is set down again; a person stands upright.
    #[test]
    fn a_parked_car_lies_with_the_hill() {
        let mut sim = Sim::new();
        *sim.world = World::new(nd_sim::WorldConfig { landscape: nd_sim::LandscapeParams { relief: 1.0, ..nd_sim::LandscapeParams::preset(nd_sim::LandscapePreset::RiverValley, 11) }, ..default() });
        let w = &sim.world;
        let height = |p: SVec2| lie_height(w, p);
        // Places on a slope of 8 to 15 %, each with a car across or up it.
        let slope = |p: SVec2| SVec2::new(height(p + SVec2::X * 3.0) - height(p - SVec2::X * 3.0), height(p + SVec2::Y * 3.0) - height(p - SVec2::Y * 3.0)).length() / 6.0;
        let places: Vec<SVec2> = (0..10_000).map(|k| SVec2::new((k % 100) as f32 * 30.0 - 1500.0, (k / 100) as f32 * 30.0 - 1500.0)).filter(|p| !w.landscape.is_water(*p) && (0.08..0.15).contains(&slope(*p))).step_by(9).take(40).collect();
        assert!(places.len() == 40, "{} places", places.len());
        let mut app = App::new();
        let pose = |k: usize| Transform::from_xyz(places[k].x, 0.05, places[k].y).with_rotation(Quat::from_rotation_y(-(k as f32)));
        let cars: Vec<[Entity; 2]> = (0..40).map(|k| [(); 2].map(|_| app.world_mut().spawn((pose(k), Grounded, OnWheels(GEAR))).id())).collect();
        let person = app.world_mut().spawn((pose(0), CitizenTag)).id();
        app.insert_resource(sim).add_systems(Update, lift_movers);
        let mut before = Vec::new();
        for round in 0..3 {
            app.update();
            let w = &app.world().resource::<Sim>().world;
            let (mut worst, mut tilt) = (0.0f32, 0.0f32);
            let now: Vec<Transform> = cars.iter().flatten().map(|e| *app.world().get::<Transform>(*e).unwrap()).collect();
            for tf in &now {
                for (p, y) in axles(tf) {
                    worst = worst.max((y - 0.05 - lie_height(w, p)).abs());
                }
                tilt = tilt.max((tf.rotation * Vec3::X).y.abs());
            }
            assert!(worst < 0.02, "a tire {worst} m off the ground");
            assert!(tilt > 0.05, "nothing on a slope");
            assert!(now.chunks(2).all(|c| c[0] == c[1]), "the lamps are off their car");
            if round > 0 {
                assert!(now.iter().zip(&before).all(|(a, b): (&Transform, &Transform)| a.translation.distance(b.translation) < 1e-3 && a.rotation.angle_between(b.rotation) < 1e-3), "it moved");
            }
            before = now;
            assert_eq!(app.world().get::<Transform>(person).unwrap().rotation, pose(0).rotation);
            // Something marks them as written: they are set down again.
            for e in cars.iter().flatten() {
                app.world_mut().get_mut::<Transform>(*e).unwrap().set_changed();
            }
        }
    }
}
