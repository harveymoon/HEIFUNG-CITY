//! [driving] What driving leaves on the street: tire smoke boiling off the
//! cars spinning donuts in a takeover, the black rings they burn into the
//! junction, smoke from the hood of a written-off car (which sits askew) and
//! the blinking turn signals of every crashed one, and the car a tow truck
//! pulls on its wheel lift. The crowd around a takeover needs nothing here:
//! its people are citizens, drawn as such.

use super::depth::OfCar;
use super::*;
use nd_sim::traffic::StuntKind;

#[derive(Component)]
pub(super) struct StuntTag;

pub(super) struct StuntAssets {
    /// A puff of smoke, facing the camera, and what each kind is drawn in.
    puff: Handle<Mesh>,
    hood: Handle<StandardMaterial>,
    tires: Handle<StandardMaterial>,
    skid: Handle<Mesh>,
}

#[derive(Default)]
pub(super) struct StuntState {
    /// The smoke of each spinning car and of each written-off one.
    smoke: HashMap<CarId, Entity>,
    /// Per crashed car its body and the turn signals blinking on it.
    hazards: HashMap<CarId, (Entity, Option<Entity>)>,
    /// [tow] The car on a tow truck's wheel lift: its body, the model it
    /// was made for, and where its rear axle trails (it follows the hitch
    /// like a trailer, so it swings round corners behind the truck).
    loads: HashMap<CarId, (Entity, nd_sim::VehicleModel, SVec2)>,
    /// Burned rings, oldest first (kept after the takeover: rubber stays).
    skids: Vec<(SVec2, Entity)>,
    /// How light the smoke was last shaded, in 64ths.
    shade: Option<i32>,
}

const MAX_SKIDS: usize = 24;

/// How far a written-off car is knocked askew (radians).
const ASKEW: f32 = 0.5;

/// [r45-cars] What smokes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Smoke {
    /// The hood of a written-off car: a gray plume, steam and smoke.
    Hood,
    /// The back tires of a car spinning a donut: a low, wide, pale bank.
    Tires,
}

/// [r45-cars] One of the soft puffs rising one after the other from an
/// entity at the foot of the smoke.
#[derive(Component)]
pub(super) struct Puff {
    of: Smoke,
    k: usize,
}

impl Smoke {
    /// Puffs in flight, and the seconds one takes from the foot to gone.
    fn puffs(self) -> (usize, f32) {
        match self {
            Smoke::Hood => (14, 5.0),
            Smoke::Tires => (18, 3.2),
        }
    }

    /// Where puff `k` is over the foot at scene time `t`, and how big: it
    /// slows as it rises and spreads, grows, and shrinks away at the end.
    fn at(self, k: usize, t: f32) -> (Vec3, f32) {
        let (n, life) = self.puffs();
        let age = (t / life + k as f32 / n as f32).fract();
        let (rise, spread, from, to) = match self {
            Smoke::Hood => (4.2, 0.35, 0.50, 2.4),
            Smoke::Tires => (1.5, 2.4, 0.9, 3.2),
        };
        let (s, c) = (k as f32 * 2.4).sin_cos();
        let up = 1.0 - (1.0 - age).powi(2);
        let sway = (t * 0.7 + k as f32 * 2.1).sin() * 0.25 * age;
        (Vec3::new(c * spread * up + sway, rise * up, s * spread * up), (from + (to - from) * age.powf(0.7)) * (1.0 - age).powf(0.4))
    }

    /// How far puff `k` is turned in the picture at `t`: each its own way,
    /// rolling slowly (side by side the same way up, the lumps of the one
    /// texture show as a pattern).
    fn turn(k: usize, t: f32) -> f32 {
        k as f32 * 2.4 + t * if k % 2 == 0 { 0.25 } else { -0.2 }
    }

    /// Its color where the light for smoke is `light` (`haze::smoke_light`).
    fn color(self, light: f32) -> Color {
        let ([r, g, b], a) = match self {
            Smoke::Hood => ([0.30, 0.30, 0.32], 0.62),
            Smoke::Tires => ([0.62, 0.62, 0.65], 0.42),
        };
        // (Close to the ground, so out of the sky's glow: darker by night
        // than a stack's plume.)
        let l = light * light;
        Color::linear_rgba(r * l, g * l, b * l, a * super::haze::smoke_alpha(light))
    }

    /// Spawn it for car `id`.
    fn spawn(self, commands: &mut Commands, a: &StuntAssets, id: CarId) -> Entity {
        let mat = if self == Smoke::Hood { &a.hood } else { &a.tires };
        let foot = commands.spawn((Transform::IDENTITY, Visibility::Inherited, StuntTag, OfCar(id))).id();
        for k in 0..self.puffs().0 {
            commands.spawn((Mesh3d(a.puff.clone()), MeshMaterial3d(mat.clone()), Transform::from_scale(Vec3::ZERO), Visibility::Hidden, NotShadowCaster, NotShadowReceiver, Puff { of: self, k }, ChildOf(foot)));
        }
        foot
    }
}

/// [r45-cars] Move the puffs, facing the camera. They hang still while the
/// game is paused.
pub(super) fn puff_smoke(clock: Res<super::climate::SceneClock>, cams: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>, feet: Query<&Transform, (With<StuntTag>, Without<Puff>)>, mut puffs: Query<(&Puff, &ChildOf, &mut Transform, &mut Visibility)>) {
    let Some(cam) = cams.iter().next() else { return };
    for (p, foot, mut tf, mut vis) in &mut puffs {
        let Ok(foot) = feet.get(foot.parent()) else { continue };
        let (at, size) = p.of.at(p.k, clock.t);
        let size = size * super::haze::near_fade(cam.translation().distance(foot.translation + at), size);
        if size < 0.05 {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        vis.set_if_neq(Visibility::Inherited);
        *tf = Transform { translation: at, rotation: cam.rotation() * Quat::from_rotation_z(Smoke::turn(p.k, clock.t)), scale: Vec3::splat(size) };
    }
}

fn make_assets(meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>) -> StuntAssets {
    let tex = images.add(super::haze::puff_image());
    let mut soft = |of: Smoke| {
        materials.add(StandardMaterial { base_color: of.color(1.0), base_color_texture: Some(tex.clone()), unlit: true, alpha_mode: AlphaMode::Blend, double_sided: true, cull_mode: None, ..default() })
    };
    let (hood, tires) = (soft(Smoke::Hood), soft(Smoke::Tires));
    // A burned ring: dark rubber in overlapping arcs.
    let skid = {
        let mut m = MeshData::default();
        for k in 0..36 {
            let a = k as f32 / 36.0 * std::f32::consts::TAU;
            for (r, w) in [(1.55f32, 0.32f32), (3.25, 0.36)] {
                m.boxed(Vec3::new(a.cos() * r, 0.03, a.sin() * r), Vec3::new(0.62 * r * 0.55, 0.01, w), -a + std::f32::consts::FRAC_PI_2, [0.02, 0.02, 0.02, 0.55]);
            }
        }
        meshes.add(super::shared_mesh(&m, false))
    };
    StuntAssets { puff: meshes.add(Rectangle::new(1.0, 1.0)), hood, tires, skid }
}

fn despawn_all(commands: &mut Commands, st: &mut StuntState) {
    for (_, e) in st.smoke.drain() {
        commands.entity(e).despawn();
    }
    // (The signals go with the body they hang on, if that goes first.)
    for (_, (_, lamp)) in st.hazards.drain() {
        if let Some(e) = lamp {
            commands.entity(e).try_despawn();
        }
    }
    for (_, (e, _, _)) in st.loads.drain() {
        commands.entity(e).despawn();
    }
    for (_, e) in st.skids.drain(..) {
        commands.entity(e).despawn();
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_stunts(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    sim: Res<Sim>,
    lighting: Res<Lighting>,
    mats: Res<Materials>,
    state: Res<RenderState>,
    mut assets: Local<Option<StuntAssets>>,
    mut st: Local<StuntState>,
    mut q: Query<&mut Transform, With<StuntTag>>,
    mut cars: Query<&mut Transform, (With<CarTag>, Without<StuntTag>)>,
    (mut vr, mut near): (ResMut<VehicleRender>, ResMut<super::near_cars::NearCars>),
    game: Res<GameAssets>,
) {
    let _t = crate::frame_stats::span("sync_stunts");
    let w = &sim.world;
    if sim.full_rebuild {
        despawn_all(&mut commands, &mut st);
    }
    let traffic = &w.traffic;
    let busy = traffic.cars.values().any(|c| c.in_stunt() || c.crashed()) || !w.tows().is_empty();
    if !busy && st.smoke.is_empty() && st.hazards.is_empty() && st.loads.is_empty() {
        return;
    }
    let a = assets.get_or_insert_with(|| make_assets(&mut meshes, &mut images, &mut materials));
    let f = sim.frac();
    vr.ensure_materials(&mut materials);
    // Smoke is unlit, so it is shaded here.
    let light = super::haze::smoke_light(super::daylight::sun_elev(w, &lighting));
    let shade = (light * 64.0).round() as i32;
    if st.shade != Some(shade) {
        st.shade = Some(shade);
        for (of, h) in [(Smoke::Hood, &a.hood), (Smoke::Tires, &a.tires)] {
            if let Some(mut m) = materials.get_mut(h) {
                m.base_color = of.color(light);
            }
        }
    }

    // Smoke off the back tires of the donut cars, and from the hood of a
    // written-off one: which car, its kind, how far ahead of the car's
    // middle and how high its foot is.
    let smoking: HashMap<CarId, (Smoke, f32, f32)> = traffic
        .cars
        .iter()
        .filter_map(|(id, c)| match (c.drive.stunt, c.drive.crash) {
            (Some(s), _) if s.settled && matches!(s.kind, StuntKind::Donut { .. }) => Some((id, (Smoke::Tires, -1.2, 0.30))),
            (_, Some(crash)) if crash.wrecked => Some((id, (Smoke::Hood, nd_procgen::vehicles::drawn_length(&c.model) * 0.5 - 0.8, 0.85))),
            _ => None,
        })
        .collect();
    st.smoke.retain(|id, e| {
        let keep = smoking.contains_key(id);
        if !keep {
            commands.entity(*e).despawn();
        }
        keep
    });
    for (&id, &(kind, ahead, up)) in &smoking {
        let e = *st.smoke.entry(id).or_insert_with(|| kind.spawn(&mut commands, a, id));
        let car = &traffic.cars[id];
        let (p, h) = car.body_pose_at(f);
        let h = if kind == Smoke::Hood { h + ASKEW } else { h };
        if let Ok(mut tf) = q.get_mut(e) {
            tf.translation = Vec3::new(p.x + h.cos() * ahead, w.car_height(car) + up, p.y + h.sin() * ahead);
        }
        let Some(StuntKind::Donut { centre, .. }) = car.drive.stunt.map(|s| s.kind) else { continue };
        if !st.skids.iter().any(|s| s.0.distance(centre) < 1.0) {
            let e = commands.spawn((Mesh3d(a.skid.clone()), MeshMaterial3d(mats.overlay.clone()), Transform::from_translation(Vec3::new(centre.x, w.surface_height(centre) + 0.02, centre.y)), NotShadowCaster, NotShadowReceiver, StuntTag)).id();
            st.skids.push((centre, e));
            if st.skids.len() > MAX_SKIDS {
                let (_, old) = st.skids.remove(0);
                commands.entity(old).despawn();
            }
        }
    }

    // Crashed cars blink their turn signals; written-off ones are knocked
    // askew.
    let crashed: Vec<(CarId, bool)> = traffic.cars.iter().filter_map(|(id, c)| c.drive.crash.map(|s| (id, s.wrecked))).collect();
    let bodies: HashMap<CarId, Entity> = crashed.iter().filter_map(|(id, _)| Some((*id, state.cars.get(id)?[0]))).collect();
    st.hazards.retain(|id, (body, lamp)| {
        let keep = bodies.get(id) == Some(body);
        if let (false, Some(e)) = (keep, *lamp) {
            commands.entity(e).try_despawn();
        }
        keep
    });
    for (&id, &body) in &bodies {
        let model = super::vehicles::car_model(w, id, &traffic.cars[id]);
        if st.hazards.contains_key(&id) {
            continue;
        }
        let Some(look) = near.look(&nd_procgen::vehicles::variant_key(&model), &game.palette, &meshes) else { continue };
        st.hazards.insert(id, (body, look.hazards.as_ref().map(|h| super::vehicles::spawn_hazards(&mut commands, h, mats.glow(), body, id))));
    }
    // [driving] Wrecks on their side or roof, rolling back onto their
    // wheels while the recovery crew rights them: (roll, lift).
    let now = w.clock.tick as f32 + f;
    let flips: HashMap<CarId, f32> = w
        .driving
        .wrecks
        .iter()
        .filter(|x| x.flipped > 0)
        .map(|x| {
            let base = if x.flipped == 1 { std::f32::consts::FRAC_PI_2 } else { std::f32::consts::PI };
            let left = if x.righted_at > 0 { ((x.righted_at as f32 - now) / nd_sim::RIGHTING_MIN as f32).clamp(0.0, 1.0) } else { 1.0 };
            (x.car, base * left)
        })
        .collect();
    for id in crashed.iter().filter(|c| c.1).map(|c| c.0) {
        let car = &traffic.cars[id];
        let (_, h) = car.body_pose_at(f);
        let y = w.car_height(car);
        for e in state.cars.get(&id).into_iter().flatten() {
            if let Ok(mut tf) = cars.get_mut(*e) {
                let roll = flips.get(&id).copied().unwrap_or(0.0);
                tf.rotation = Quat::from_rotation_y(-(h + ASKEW)) * Quat::from_rotation_x(0.12 + roll);
                if roll > 0.0 {
                    // Rolled about its length, raised to lie on the road.
                    let half = if car.model.body.two_wheeler() { 0.35 } else { 0.9 };
                    tf.translation.y = y + 0.05 + half * roll.sin().abs() + 0.7 * (1.0 - roll.cos());
                }
            }
        }
    }

    // [tow] Tow trucks pull the car they hooked: its own body, front wheels
    // up on the wheel lift behind the truck, nose raised, the rest of it
    // trailing round corners.
    let tows: Vec<(CarId, nd_sim::VehicleModel)> = w.tows().iter().filter(|t| traffic.cars.contains_key(t.truck)).map(|t| (t.truck, t.model)).collect();
    let tow_set: HashSet<CarId> = tows.iter().map(|t| t.0).collect();
    st.loads.retain(|id, (e, _, _)| {
        let keep = tow_set.contains(id);
        if !keep {
            commands.entity(*e).despawn();
        }
        keep
    });
    for (id, model) in tows {
        let car = &traffic.cars[id];
        let (p, h) = car.body_pose_at(f);
        let dir = SVec2::new(h.cos(), h.sin());
        let truck_len = nd_procgen::vehicles::model_length(&car.model);
        let towed_len = nd_procgen::vehicles::model_length(&model);
        let hitch = p - dir * (truck_len * 0.5 + 0.1);
        // Front wheels in the lift; the rear axle on the road behind.
        let wheelbase = (towed_len - 1.7).max(1.2);
        let lift = 0.45;
        if st.loads.get(&id).is_some_and(|(_, m, _)| *m != model) {
            if let Some((e, _, _)) = st.loads.remove(&id) {
                commands.entity(e).despawn();
            }
        }
        if !st.loads.contains_key(&id) && !vr.ready(&sim, &mut meshes, &model, &game.palette) {
            continue;
        }
        let entry = st.loads.entry(id).or_insert_with(|| {
            let v = vr.variant(&mut meshes, &model, &game.palette);
            let e = v.spawn_body(&mut commands, vr.paint(), (Transform::IDENTITY, StuntTag, OfCar(id)));
            (e, model, hitch - dir * wheelbase)
        });
        // Trail the rear axle after the hitch (reset after a jump).
        let mut rear = entry.2;
        if rear.distance(hitch) > wheelbase * 3.0 {
            rear = hitch - dir * wheelbase;
        }
        let tdir = (hitch - rear).try_normalize().unwrap_or(dir);
        rear = hitch - tdir * wheelbase;
        entry.2 = rear;
        let th = tdir.y.atan2(tdir.x);
        let pitch = (lift / wheelbase).atan();
        // The body's middle: half the wheelbase ahead of the rear axle
        // (axles sit about 0.85 m in from each end).
        let mid = rear + tdir * (wheelbase * 0.5);
        if let Ok(mut tf) = q.get_mut(entry.0) {
            tf.translation = Vec3::new(mid.x, w.car_height(car) + 0.03 + lift * 0.5, mid.y);
            tf.rotation = Quat::from_rotation_y(-th) * Quat::from_rotation_z(pitch);
        }
    }
}
