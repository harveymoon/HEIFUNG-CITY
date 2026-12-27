//! Setting things on the built ground: static meshes once, movers every frame.
//!
//! [refactor/app] Split out of `render.rs`.

use super::*;

// ── landscape: ground, water, waterworks, ships, and setting things on the ground ──

/// Marker for anything that moves and should stand on the ground (hills,
/// bridge decks): add it to a moving entity and `lift_movers` raises it each
/// frame after its pose is written. Citizens, cars and trains have it implied.
#[derive(Component, Clone, Copy)]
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

/// [r46-fix] On a vehicle left at the curb: the street it stands on. It is set down at that
/// one's height, as whoever drives there. (By the place alone, cars left on a street that
/// runs under another stood up on the bridge.)
#[derive(Component, Clone, Copy)]
pub(super) struct AtCurb(pub Option<nd_sim::SegmentId>);

impl AtCurb {
    /// The height of the street at `p`; none where the street is gone or `p` is not on it.
    fn height(&self, w: &World, p: SVec2) -> Option<f32> {
        let sid = self.0?;
        let s = w.roads.try_segment(sid).filter(|s| s.alive)?;
        let (a, b) = w.roads.segment_points(sid);
        let (t, q) = nd_sim::geom::project_on_segment(p, a, b);
        (q.distance(p) <= s.half_width() + nd_sim::zoning::SIDEWALK).then(|| w.height_on(sid, t, p))
    }
}

/// The lift `lift_movers` last applied, and the height it left the entity
/// at, so a pose not rewritten this frame is not lifted twice.
#[derive(Component)]
pub(super) struct Lifted {
    pub(super) after: f32,
    pub(super) lift: f32,
}

/// [r46-parks] Drawn at its height in the world: `lift_spawned` leaves it.
#[derive(Component)]
pub(super) struct Settled;

/// [footbridge] The height of the raised way (elevated path, viaduct,
/// bridge) a walker or rider is going along this frame, if any
/// (`World::walker_way_height`): `lift_movers` puts them on it, and with
/// none on the ground. ([r39-people] Not on whatever surface is nearest
/// their last height, as a vehicle: a figure is used again for someone
/// else, so people on benches came out on the viaduct over them.)
#[derive(Component, Default)]
pub struct WayHeight(pub Option<f32>);

/// Set freshly spawned flat-datum meshes (the zoning layer, previews,
/// overlays, parks, vacant dressing, paths, stops, scatter, toll booths) on
/// the built ground, and signal lamps with them. Streets and lot fills are
/// made at their height, and buildings are raised to their pad when they are
/// generated.
///
/// [r45-near] A piece of a detail layer stands about its own middle
/// (`mesh_util::detail_pieces`): its vertices go up by the ground where they
/// are, not where they would be about the middle of the map, and that middle,
/// where its fade is measured from, by the ground there.
#[allow(clippy::type_complexity)]
pub(super) fn lift_spawned(
    sim: Res<Sim>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut q: Query<
        (&Mesh3d, &mut Transform, Has<TollTag>),
        (
            Or<(Added<LotsTag>, Added<PreviewTag>, Added<ParkTag>, Added<VacantTag>, Added<OverlayTag>, Added<PathsTag>, Added<WalkNetTag>, Added<TransitTag>, Added<ScatterTag>, Added<RingPreviewTag>, Added<TollTag>)>,
            Without<SignalTag>,
            Without<Settled>,
        ),
    >,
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
    let height = |toll: bool, p: SVec2| if toll { on_road(p) } else { lie_height(w, p) };
    // [r16-speed] A big mesh's vertices on several threads (each vertex is
    // lifted alone, so the result is the same): after a load every park and
    // overlay comes through here at once (1.1 s on the frame on Harvey's
    // 17,000-person city, the lot fills with them then).
    // The positions are taken out of the meshes, lifted together, and put
    // back.
    use bevy::mesh::VertexAttributeValues as Vav;
    struct Taken {
        id: AssetId<Mesh>,
        pos: Vec<[f32; 3]>,
        toll: bool,
        /// Where the mesh stands, and how far up that goes.
        at: SVec2,
        up: f32,
    }
    let mut taken: Vec<Taken> = Vec::new();
    for (m, mut tf, toll) in &mut q {
        let at = SVec2::new(tf.translation.x, tf.translation.z);
        let up = if tf.translation == Vec3::ZERO { 0.0 } else { height(toll, at) };
        let Some(mut mesh) = meshes.get_mut(&m.0) else { continue };
        match mesh.remove_attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(Vav::Float32x3(pos)) => {
                tf.translation.y += up;
                taken.push(Taken { id: m.0.id(), pos, toll, at, up });
            }
            Some(other) => mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, other),
            None => {}
        }
    }
    // Work in slices of vertices, whichever mesh they belong to.
    let mut jobs: Vec<(&mut [[f32; 3]], bool, SVec2, f32)> = Vec::new();
    for t in taken.iter_mut() {
        for c in t.pos.chunks_mut(2048) {
            jobs.push((c, t.toll, t.at, t.up));
        }
    }
    super::mesh_util::par_slices(&mut jobs, 4, |(c, toll, at, up)| {
        for p in c.iter_mut() {
            p[1] += height(*toll, *at + SVec2::new(p[0], p[2])) - *up;
        }
    });
    drop(jobs);
    for t in taken {
        if let Some(mut mesh) = meshes.get_mut(t.id) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, t.pos);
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
    mut q: Query<(Entity, &mut Transform, Option<&mut Lifted>, Option<Ref<WayHeight>>, Option<&OnWheels>, Option<&AtCurb>), (Or<(With<CitizenTag>, With<CarTag>, With<TrainTag>, With<Grounded>)>, Without<SelfLifted>)>,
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
    for (e, mut tf, lifted, way, wheels, curb) in &mut q {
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
        let lies = |at: SVec2| match (&way, &lifted) {
            // [footbridge] A person: on the raised way they are on, else on
            // the ground.
            (Some(h), _) if h.0.is_some() => h.0.unwrap_or_default(),
            (None, Some(l)) => drawn.as_ref().map_or_else(|| w.surface_height_near(at, l.lift), |d| d.near(w, at, l.lift)),
            _ => drawn.as_ref().map_or_else(|| w.surface_height_near(at, w.ground_height(at)), |d| d.lie(w, at)),
        };
        let height = |at: SVec2| curb.and_then(|c| c.height(w, at)).unwrap_or_else(|| lies(at));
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
    use super::super::mesh_util::spawn_geometry;
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use nd_procgen::vehicles::Gear;
    use nd_procgen::{Geometry, Lod, Surface};

    /// Spawn `geo` as `tag` and lift it: every vertex must come to lie as far
    /// over the ground as it was over none, `ground` high where it is.
    fn lies_on<T: Component + Clone>(app: &mut App, geo: &Geometry, tag: T, ground: impl Fn(&World, SVec2) -> f32) {
        let g = geo.clone();
        let ents = app.world_mut().run_system_once(move |mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mats: Res<Materials>| spawn_geometry(&mut commands, &mut meshes, &mats, &g, tag.clone())).unwrap();
        app.world_mut().run_system_once(lift_spawned).unwrap();
        let (sim, meshes) = (app.world().resource::<Sim>(), app.world().resource::<Assets<Mesh>>());
        assert_eq!(ents.len(), 3, "one mesh a layer");
        let layers = geo.iter().map(|(_, m)| (Lod::Base, m)).chain(Lod::DETAIL.into_iter().flat_map(|l| geo.detail_iter(l).map(move |(_, m)| (l, m))));
        for (e, (lod, data)) in ents.into_iter().zip(layers) {
            let e = app.world().entity(e);
            let (at, mesh) = (e.get::<Transform>().unwrap().translation, meshes.get(&e.get::<Mesh3d>().unwrap().0).unwrap());
            let lifted = mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|a| a.as_float3()).unwrap();
            assert_eq!(lifted.len(), data.positions.len());
            for (p, was) in lifted.iter().zip(&data.positions) {
                let (p, was) = (Vec3::from(*p) + at, Vec3::from(*was));
                let want = was + Vec3::Y * ground(&sim.world, SVec2::new(was.x, was.z));
                assert!(p.distance(want) < 0.01, "{lod:?}: a vertex at {p:?}, not {want:?}");
            }
            // Where the fade of a detail layer is measured from.
            if lod != Lod::Base {
                let over = at.y - ground(&sim.world, SVec2::new(at.x, at.z));
                assert!((0.0..3.0).contains(&over), "{lod:?}: its middle is {over:.1} m over the ground");
            }
        }
    }

    /// [r45-near] The benches of a park and the lamps of a toll booth lie on
    /// the ground where they are. (A detail layer stands about its own middle;
    /// taken for map coordinates, it was lifted by the ground at the middle
    /// of the map.)
    #[test]
    fn a_detail_layer_is_set_on_the_ground_where_it_stands() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Mesh>().init_asset::<StandardMaterial>();
        let mut sim = Sim::new();
        *sim.world = World::new(nd_sim::WorldConfig::default());
        let w = &sim.world;
        assert!(w.relief, "a map with relief");
        // The place, of a few, whose ground differs most from the middle's.
        let off = |p: SVec2| (lie_height(w, p) - lie_height(w, SVec2::ZERO)).abs();
        let at = (0..17 * 17).map(|k| SVec2::new((k % 17 - 8) as f32, (k / 17 - 8) as f32) * 100.0).max_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap();
        assert!(off(at) > 5.0, "no hill in reach");
        let surfaces = Surface::ALL.iter().map(|_| Handle::default()).collect();
        app.insert_resource(sim).insert_resource(Materials { surfaces, ..Materials::for_test(default(), default()) });

        let at = Vec3::new(at.x, 1.0, at.y);
        let mut geo = Geometry::default();
        geo.part(Surface::Concrete).boxed(at, Vec3::new(30.0, 2.0, 30.0), 0.0, [1.0; 4]);
        for (lod, s) in [(Lod::Mid, Surface::Metal), (Lod::Near, Surface::Panel)] {
            geo.lod(lod, |g| {
                for x in [-20.0, 20.0] {
                    g.part(s).boxed(at + Vec3::X * x, Vec3::ONE, 0.0, [1.0; 4]);
                }
            });
        }
        lies_on(&mut app, &geo, ParkTag, lie_height);
        lies_on(&mut app, &geo, TollTag, |w, p| w.surface_height(p));
    }

    const GEAR: Gear = Gear { front: 1.32, rear: -1.38, hub: Vec3::ZERO, joint: None };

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

    /// [r46-fix] Cars left on a street that runs under another stand on it, and those on the
    /// bridge over it up there; and they stay where they are.
    #[test]
    fn a_car_left_under_a_bridge_stands_on_its_own_street() {
        let mut sim = Sim::new();
        let mut w = World::new(nd_sim::WorldConfig::default());
        let road = |points: &[(f32, f32)], elevation: Vec<f32>| nd_sim::Gesture::Road {
            points: points.iter().map(|&(x, y)| SVec2::new(x, y)).collect(),
            lanes_fwd: 1,
            lanes_bwd: 1,
            curved: false,
            kind: nd_sim::roads::RoadKind::Street,
            elevation,
            car_only: None,
        };
        w.add_gesture(road(&[(-300.0, 0.0), (300.0, 0.0)], Vec::new()));
        w.add_gesture(road(&[(60.0, -300.0), (60.0, -150.0), (60.0, 150.0), (60.0, 300.0)], vec![0.0, -4.5, -4.5, 0.0]));
        w.implement();
        let u = w.ground.underpasses.iter().find(|u| u.at.distance(SVec2::new(60.0, 0.0)) < 1.0).expect("one runs under the other").clone();
        let of = |dir: SVec2| w.roads.nearest_where(u.at + dir * 3.0, |s| (w.roads.node(s.b).pos - w.roads.node(s.a).pos).normalize().dot(dir).abs() > 0.9).expect("a street").0;
        // Along both curbs of either, under the bridge and on it.
        let mut cars = Vec::new();
        for (street, dir) in [(of(u.under_dir), u.under_dir), (of(u.over_dir), u.over_dir)] {
            for (along, side) in [-4.0f32, 0.0, 4.0].into_iter().flat_map(|a| [(a, 4.0f32), (a, -4.0)]) {
                cars.push((street, u.at + dir * along + dir.perp() * side, dir));
            }
        }
        // (Where what is drawn nearest is the bridge.)
        let _drawn = nd_procgen::drawn_ground::TestGround::of(&w);
        assert!(cars[..6].iter().any(|(_, p, _)| lie_height(&w, *p) - u.under_z > 3.0));
        let own = |w: &World, street: nd_sim::SegmentId, p: SVec2| {
            let (a, b) = w.roads.segment_points(street);
            w.road_height(street, nd_sim::geom::project_on_segment(p, a, b).0)
        };
        assert!(cars.iter().map(|&(s, p, _)| own(&w, s, p)).enumerate().all(|(k, z)| (z - if k < 6 { u.under_z } else { u.over_z }).abs() < 1.0));
        *sim.world = w;
        let mut app = App::new();
        let bodies: Vec<Entity> = cars.iter().map(|&(s, p, dir)| app.world_mut().spawn((Transform::from_xyz(p.x, 0.05, p.y).with_rotation(Quat::from_rotation_y(-dir.y.atan2(dir.x))), Grounded, OnWheels(GEAR), AtCurb(Some(s)))).id()).collect();
        app.insert_resource(sim).add_systems(Update, lift_movers);
        for _ in 0..3 {
            app.update();
            let w = &app.world().resource::<Sim>().world;
            for (&(street, ..), e) in cars.iter().zip(&bodies) {
                for (p, y) in axles(app.world().get::<Transform>(*e).unwrap()) {
                    assert!((y - 0.05 - own(w, street, p)).abs() < 0.05, "a tire at {y} on a street at {}", own(w, street, p));
                }
            }
            for e in &bodies {
                app.world_mut().get_mut::<Transform>(*e).unwrap().set_changed();
            }
        }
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
