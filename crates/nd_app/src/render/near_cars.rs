//! [r45-polish] The near models of the vehicles, for as long as somebody is
//! near one.
//!
//! A big city has some hundreds of looks of vehicles on its streets and
//! lots. The near model of each is about a megabyte on the graphics card, and
//! every vehicle in the city had its own hung on it from the start: 610 MB
//! that were never let go. Now a vehicle's parts are spawned as their far
//! meshes alone, each with what it is up close (`close_cars::CloseUp`), and
//! the near mesh is hung on it as a child when the eye comes within some
//! seconds of seeing it ([`HANG`]). Looks are built beside the frame, a few
//! are taken in at a time, and one nobody has been near for [`LET_GO`]
//! seconds goes.
//!
//! The two meshes cross-fade by their distance ranges. A far mesh alone is
//! drawn at any distance, by a range too: a range is changed, never taken
//! away (`near_people::alone_range` says why).

use super::close_cars::{CloseUp, Driven, Number, Part};
use super::vehicles::{alone_visibility, far_visibility, near_range, near_visibility, CarDetail, Drum, Piece, VehicleRender};
use super::*;
use crate::camera::OrbitCamera;
use bevy::tasks::{block_on, Task};
use nd_procgen::vehicles::{vehicle_mesh_near, NearDetail, WheelSpot};
use nd_sim::VehicleModel;
use std::sync::Arc;

/// Near meshes are hung on what is within this many times the near range
/// ([`near_range`]) of the eye, and taken off past the second.
const HANG: f32 = 1.3;
const KEEP: f32 = 1.5;
/// A look nobody has been near for this long is let go (s).
const LET_GO: f32 = 150.0;
/// Looks being built at once, and taken in in a frame, the nearest first
/// (each is about a megabyte for the graphics card): in a long frame more of
/// them, so many a second.
const JOBS: usize = 48;
const TAKEN: usize = 3;
const TAKEN_PER_SECOND: f32 = 120.0;
/// Who is near is looked up again after this many frames, when the eye has
/// moved so far (m), or when a look came in.
const EVERY: u32 = 4;
const MOVED: f32 = 4.0;
/// Behind the eye counts as three times as far.
const BEHIND: f32 = 9.0;

/// What a look of vehicle is drawn as near the camera.
pub(super) struct NearLook {
    /// The body with its wheels in place, and without its road wheels, for
    /// one whose wheels turn (`vehicles::roll_wheels`).
    pub standing: Piece,
    pub rolling: Piece,
    pub lights: Piece,
    /// An articulated one's front body, trailer body, front lamps and trailer
    /// lamps.
    halves: Option<[Piece; 4]>,
    /// The lamps the sim switches, shining (`VehicleMesh::switched`), and the
    /// turn signals (`VehicleMesh::hazards`).
    lamps: Vec<Piece>,
    pub hazards: Option<Piece>,
    /// [r18-detail] The road wheels: their meshes (shared where alike), each
    /// one's place and triangles.
    pub wheels: Arc<Vec<(Handle<Mesh>, WheelSpot, u32)>>,
    /// [r23-fix] A part that turns on its own axis (the mixer's drum). Left
    /// out of `rolling` like the wheels.
    pub drum: Option<Drum>,
}

impl NearLook {
    fn piece(&self, part: Part) -> Option<&Piece> {
        let p = match part {
            Part::Standing => Some(&self.standing),
            Part::Rolling => Some(&self.rolling),
            Part::Lights => Some(&self.lights),
            Part::Half(k) => self.halves.as_ref().and_then(|h| h.get(k as usize)),
            Part::Lamp(k) => self.lamps.get(k as usize),
        };
        p.filter(|p| p.1 > 0)
    }

    /// Build it, each mesh kept by `add`.
    fn build(key: &VehicleModel, pal: &nd_procgen::Palette, add: &mut dyn FnMut(Mesh) -> Handle<Mesh>) -> NearLook {
        let n = vehicle_mesh_near(key, pal, NearDetail::Near);
        let mut put = |m: &MeshData| -> Piece { (add(super::mesh_util::vehicle_mesh(m, RenderAssetUsages::RENDER_WORLD)), (m.indices.len() / 3) as u32) };
        let meshes: Vec<Piece> = n.wheel_meshes.iter().map(&mut put).collect();
        NearLook {
            standing: put(&n.body_with_wheels()),
            rolling: put(&n.body),
            lights: put(&n.lights),
            halves: n.articulated().map(|h| h.map(|m| put(&m))),
            lamps: n.switched.iter().map(&mut put).collect(),
            hazards: (!n.hazards.is_empty()).then(|| put(&n.hazards)),
            wheels: Arc::new(n.wheels.iter().map(|w| (meshes[w.mesh].0.clone(), *w, meshes[w.mesh].1)).collect()),
            drum: n.spinner.as_ref().map(|s| {
                let (mesh, tris) = put(&s.mesh);
                Drum { mesh, centre: s.centre, axis: s.axis.normalize_or(Vec3::X), tris }
            }),
        }
    }
}

/// A look built beside the frame, its meshes under the handles it is drawn by.
type Built = (NearLook, Vec<(AssetId<Mesh>, Mesh)>);

/// A near mesh hung on a part of a vehicle.
struct Hung {
    near: Entity,
    key: VehicleModel,
    part: Part,
}

#[derive(Resource, Default)]
pub(super) struct NearCars {
    /// The looks there are, and when each was last wanted.
    looks: HashMap<VehicleModel, (NearLook, f32)>,
    /// Those being built, in the order they were asked for.
    jobs: Vec<(VehicleModel, Task<Built>)>,
    hung: HashMap<Entity, Hung>,
    /// Real seconds.
    clock: f32,
    frame: u32,
    eye: Vec3,
}

impl NearCars {
    /// How many looks there are now.
    pub(super) fn count(&self) -> usize {
        self.looks.len()
    }

    /// A look that is there already.
    pub(super) fn have(&self, key: &VehicleModel) -> Option<&NearLook> {
        self.looks.get(key).map(|l| &l.0)
    }

    /// A look, wanted now; `None` until it is built (it is on its way then).
    pub(super) fn look(&mut self, key: &VehicleModel, pal: &nd_procgen::Palette, meshes: &Assets<Mesh>) -> Option<&NearLook> {
        if !self.looks.contains_key(key) {
            if self.jobs.len() < JOBS && !self.jobs.iter().any(|j| j.0 == *key) {
                let (k, pal, handles) = (*key, pal.clone(), meshes.get_handle_provider());
                let job = super::first_build::near_job(move || {
                    let mut made = Vec::new();
                    let look = NearLook::build(&k, &pal, &mut |m| {
                        let h: Handle<Mesh> = handles.reserve_handle().typed();
                        made.push((h.id(), m));
                        h
                    });
                    (look, made)
                });
                self.jobs.push((k, job));
            }
            return None;
        }
        let l = self.looks.get_mut(key)?;
        l.1 = self.clock;
        Some(&l.0)
    }

    /// Take in looks that are built, in a frame of `dt` seconds; whether any
    /// was.
    fn take(&mut self, meshes: &mut Assets<Mesh>, dt: f32) -> bool {
        let most = ((dt * TAKEN_PER_SECOND) as usize).clamp(TAKEN, JOBS);
        let done: Vec<usize> = (0..self.jobs.len()).filter(|i| self.jobs[*i].1.is_finished()).take(most).collect();
        for i in done.iter().rev() {
            let (key, job) = self.jobs.remove(*i);
            let (look, made) = block_on(job);
            for (id, m) in made {
                let _ = meshes.insert(id, m);
            }
            self.looks.insert(key, (look, self.clock));
        }
        !done.is_empty()
    }
}

/// Hang near meshes on the vehicles around the eye, take off those of the
/// others, and let go of looks long out of use.
#[allow(clippy::type_complexity)]
pub(super) fn sync_near_cars(
    mut commands: Commands,
    (sim, time): (Res<Sim>, Res<Time<Real>>),
    (assets, mats, vr): (Res<GameAssets>, Res<Materials>, Res<VehicleRender>),
    mut nc: ResMut<NearCars>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut stats: ResMut<RenderStats>,
    cams: Query<&GlobalTransform, With<OrbitCamera>>,
    mut cars: Query<(Entity, &GlobalTransform, &CloseUp, &mut VisibilityRange, Option<&Number>, Option<&Driven>, Has<NotShadowCaster>)>,
) {
    let _t = crate::frame_stats::span("sync_near_cars");
    let nc = &mut *nc;
    nc.clock += time.delta_secs();
    nc.frame = nc.frame.wrapping_add(1);
    let came = nc.take(&mut meshes, time.delta_secs());
    let Ok((eye, ahead)) = cams.single().map(|t| (t.translation(), t.forward())) else { return };
    if nc.frame % EVERY != 0 && eye.distance(nc.eye) < MOVED && !came && !super::first_build::active() {
        return;
    }
    nc.eye = eye;
    let (hang, keep) = (near_range().end * HANG, near_range().end * KEEP);
    let mut near: Vec<(f32, Entity, CloseUp)> = cars
        .iter()
        .filter_map(|(e, at, up, ..)| {
            let to = at.translation() - eye;
            let d = to.length_squared();
            let behind = to.dot(*ahead) < 0.0;
            (d < hang * hang || d < keep * keep && nc.hung.contains_key(&e)).then_some((if behind { d * BEHIND } else { d }, e, *up))
        })
        .collect();
    // ── taken off: gone, out of reach, or drawn as something else ──
    let who: HashMap<Entity, CloseUp> = near.iter().map(|n| (n.1, n.2)).collect();
    nc.hung.retain(|e, h| {
        let stays = who.get(e).is_some_and(|up| (up.key, up.part) == (h.key, h.part));
        if !stays {
            commands.entity(h.near).try_despawn();
            if let Ok((_, _, _, mut r, ..)) = cars.get_mut(*e) {
                *r = alone_visibility();
            }
        }
        stays
    });
    // ── hung on, nearest first ──
    near.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    for (_, e, up) in near {
        let Some(look) = nc.look(&up.key, &assets.palette, &meshes) else { continue };
        let Some((mesh, tris)) = look.piece(up.part).cloned() else { continue };
        if nc.hung.contains_key(&e) {
            continue;
        }
        let Ok((_, _, _, mut range, number, driven, no_shadow)) = cars.get_mut(e) else { continue };
        *range = far_visibility();
        let number = Number::of_drawn(&sim.world, e, number, driven);
        let what = (Mesh3d(mesh), number.tag(), Transform::IDENTITY, near_visibility(), CarDetail(tris));
        let near = match up.part {
            Part::Lights | Part::Half(2..) | Part::Lamp(_) => super::fresh_children::spawn_on(&mut commands, e, (what, MeshMaterial3d(mats.glow()), NotShadowCaster, NotShadowReceiver)),
            _ => super::fresh_children::spawn_on(&mut commands, e, (what, MeshMaterial3d(vr.paint()), super::far_lod::MoverShadow::Vehicle)),
        };
        if no_shadow {
            commands.entity(near).try_insert(NotShadowCaster);
        }
        nc.hung.insert(e, Hung { near, key: up.key, part: up.part });
    }
    let clock = nc.clock;
    nc.looks.retain(|_, l| clock - l.1 < LET_GO);
    stats.vehicles.looks = nc.count();
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_sim::BodyType;

    /// A vehicle near the eye has its near model, one far off has none and is
    /// drawn from anywhere as its far one; the look is let go when nobody has
    /// been near one for a while, its meshes with it, and is there again when
    /// somebody comes back. (Every look a city had was kept for good.)
    #[test]
    fn near_models_come_with_the_eye_and_go_again() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Mesh>().init_asset::<Image>().init_asset::<StandardMaterial>().init_asset::<super::super::car_paint::CarPaintMaterial>().init_asset::<super::super::lights::WindowMaterial>();
        app.insert_resource(Materials { surfaces: vec![default(); nd_procgen::Surface::ALL.len()], ..Materials::for_test(default(), default()) });
        app.insert_resource(Sim::new()).insert_resource(GameAssets::for_tests()).init_resource::<VehicleRender>().init_resource::<NearCars>().init_resource::<RenderStats>();
        app.add_systems(Update, sync_near_cars);
        let eye = app.world_mut().spawn((OrbitCamera { target: Vec3::ZERO, yaw: 0.0, pitch: 0.5, distance: 10.0, lift: 0.0 }, GlobalTransform::from_translation(Vec3::new(0.0, 2.0, 0.0)))).id();
        let model = VehicleModel { body: BodyType::Suv, ..Default::default() };
        use bevy::ecs::system::RunSystemOnce;
        let car = app.world_mut().run_system_once(move |mut commands: Commands, mut vr: ResMut<VehicleRender>, assets: Res<GameAssets>, mut meshes: ResMut<Assets<Mesh>>| {
            let v = vr.variant(&mut meshes, &model, &assets.palette);
            let body = v.spawn_body(&mut commands, vr.paint(), Transform::from_xyz(30.0, 0.0, 0.0));
            commands.entity(body).insert((GlobalTransform::from_xyz(30.0, 0.0, 0.0), Number::of_vehicle(default())));
            body
        }).unwrap();
        let own = app.world().resource::<Assets<Mesh>>().len();
        let range = |app: &App| app.world().get::<VisibilityRange>(car).expect("a range, always").clone();
        let near = |app: &App| app.world().get::<Children>(car).map_or(0, |c| c.len());
        let turn = |app: &mut App, until: &dyn Fn(&App) -> bool| {
            for _ in 0..2000 {
                app.update();
                if until(app) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            panic!("it never came to it");
        };
        assert!([1.0, 50.0, 1000.0].iter().all(|d| range(&app).is_visible_at_all(*d)), "alone it is drawn from anywhere");
        turn(&mut app, &|a| near(a) == 1);
        assert!(range(&app) == far_visibility() && app.world().resource::<NearCars>().count() == 1);
        // (It stood in the sun without a shadow for the first frames.)
        assert!(app.world().get::<Children>(car).is_some_and(|c| !app.world().entity(c[0]).contains::<NotShadowCaster>()), "it casts the shadow the far one cast");
        // (Every car had one number, AAA 0000, from 34 m on, at Low from 14.)
        let plate = app.world().get::<Children>(car).and_then(|c| app.world().get::<bevy::mesh::MeshTag>(c[0]));
        assert_eq!(plate.map(|t| t.0), Some(Number::of_vehicle(default()).tag().0), "its own plates");
        // Off to the other end of the city.
        *app.world_mut().get_mut::<GlobalTransform>(eye).unwrap() = GlobalTransform::from_xyz(900.0, 2.0, 0.0);
        turn(&mut app, &|a| near(a) == 0);
        assert!(range(&app) == alone_visibility() && app.world().resource::<NearCars>().count() == 1, "the look waits a while");
        app.world_mut().resource_mut::<NearCars>().clock += LET_GO;
        turn(&mut app, &|a| a.world().resource::<NearCars>().count() == 0);
        turn(&mut app, &|a| a.world().resource::<Assets<Mesh>>().len() == own);
        // And back.
        *app.world_mut().get_mut::<GlobalTransform>(eye).unwrap() = GlobalTransform::from_xyz(0.0, 2.0, 0.0);
        turn(&mut app, &|a| near(a) == 1);
    }
}
