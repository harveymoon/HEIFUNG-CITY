//! Cars, trucks and buses on the road, delivery bots, and their shared meshes and finishes.
//!
//! [refactor/app] Split out of `render.rs`.

use super::close_cars::{Aboard, CloseUp, Driven, Part};
use super::switch_lamps::{LampKind, LampOf, SwitchLamp};
use super::vehicle_pose::{Follow, LOCK, Rig, Way};
use super::*;

// ── vehicles: generated per variant (`nd_procgen::vehicles`) ─────────────────

/// Marker for delivery robots on the pavement.
#[derive(Component)]
pub struct BotTag;

/// One variant's meshes, built once and shared by every vehicle that looks
/// the same.
#[derive(Clone)]
pub(super) struct VariantMeshes {
    /// [r45-cars] The variant (`close_cars` builds its closest model).
    pub(super) key: nd_sim::VehicleModel,
    pub(super) body: Handle<Mesh>,
    pub(super) lights: Handle<Mesh>,
    pub(super) fx: Option<Handle<Mesh>>,
    /// [r17-cars] Triangles of the far body and lights. (The near model of the
    /// same look is `near_cars`'.)
    pub(super) tris: (u32, u32),
    /// [r31-vehicles] (PT31-4) Its running gear (the steering model's
    /// axles and joint).
    pub(super) gear: nd_procgen::vehicles::Gear,
    /// [r31-vehicles] (PT31-4) An articulated vehicle cut at its joint, for
    /// the road: the front and the trailer drawn as two bodies.
    pub(super) art: Option<Articulated>,
    /// [r45-cars] Its lamps the sim switches (`VehicleMesh::switched`).
    switched: Vec<Piece>,
}

/// A mesh and its triangles.
pub(super) type Piece = (Handle<Mesh>, u32);

/// [r31-vehicles] (PT31-4) The two halves of an articulated vehicle: for
/// each, body and lamps with their triangles. The trailer's meshes stay in the
/// body frame; it turns about the joint's pivot as a child of the front.
#[derive(Clone)]
pub(super) struct Articulated {
    pub(super) front: Half,
    pub(super) trailer: Half,
}

#[derive(Clone)]
pub(super) struct Half {
    body: Piece,
    lights: Piece,
}

/// [r31-vehicles] A trailer drawn as its own body (a child of the front's
/// body or lamps entity), turned about the joint by `sync_cars`.
#[derive(Component)]
pub(crate) struct TrailerTag {
    pivot: f32,
}

/// [r31-vehicles] The trailer's place in its parent's frame: turned by
/// `hitch` (rad, + toward the body's left) about the pivot at `x`.
pub(super) fn hitch_transform(pivot: f32, hitch: f32) -> Transform {
    let r = Quat::from_rotation_y(-hitch);
    let k = Vec3::new(pivot, 0.0, 0.0);
    Transform::from_translation(k - r * k).with_rotation(r)
}

/// [r23-fix] A turning part of a near model (`nd_procgen::vehicles::Spinner`):
/// its mesh, center, axis and triangles.
#[derive(Clone)]
pub(super) struct Drum {
    pub(super) mesh: Handle<Mesh>,
    pub(super) centre: Vec3,
    pub(super) axis: Vec3,
    pub(super) tris: u32,
}

/// [r23-fix] How fast a mixer's drum turns on the road (rad/s, about 11
/// turns a minute: a real drum mixes at up to 12-18 and agitates at 2-6;
/// slower reads as standing still from the street camera).
const DRUM_TURN: f32 = 1.2;

// ── [r17-cars] level of detail ──────────────────────────────────────────────

/// Distance (m) from the camera where the near model hands over to the far
/// one: the two cross-fade (dithered) over the last fifth, so neither pops.
/// `ND_CAR_NEAR_M` overrides it (dev).
pub(super) fn near_range() -> std::ops::Range<f32> {
    let m = std::env::var("ND_CAR_NEAR_M").ok().and_then(|v| v.parse::<f32>().ok()).map_or(90.0, |m| m.clamp(5.0, 1000.0));
    (m * 0.8)..m
}

/// The far model's range: drawn from where the near one fades out
/// [r31-island] to [`MOVERS_FAR`] (a car there is under a pixel; with the
/// orbit camera pulled back to 8 km every car in a big city was drawn).
pub(super) fn far_visibility() -> VisibilityRange {
    VisibilityRange { start_margin: near_range(), end_margin: MOVERS_FAR, use_aabb: false }
}

/// [r45-polish] The far model's range while no near one hangs on it: from the
/// eye on. (One that fades, like the other: that is part of the look the
/// graphics card draws it with, which does not follow a range.)
pub(super) fn alone_visibility() -> VisibilityRange {
    VisibilityRange { start_margin: -2.0..-1.0, ..far_visibility() }
}

/// [r31-island] (Zoom out further) How far from the eye cars, buses and
/// trucks are drawn, metres: past it they are under a pixel. Beyond the old
/// zoom cap (2,500 m) with room for a city seen at a slant.
pub(super) const MOVERS_FAR: std::ops::Range<f32> = 4200.0..4500.0;

/// The near model's range: up to the hand-over.
pub(super) fn near_visibility() -> VisibilityRange {
    VisibilityRange { start_margin: 0.0..0.0, end_margin: near_range(), use_aabb: false }
}

/// A far vehicle model (its triangles), for the draw counts.
#[derive(Component)]
pub(crate) struct CarFar(pub u32);

/// [r17-cars] The near model of a vehicle: a child of its far model's
/// entity (it moves, hides and goes with it), shown near the camera.
#[derive(Component)]
pub(crate) struct CarDetail(pub u32);

impl VariantMeshes {
    /// Spawn a part of this look with `bundle`: its far mesh, on which
    /// `near_cars` hangs the near one when the eye is near.
    fn spawn_part<M: Component>(&self, commands: &mut Commands, far: &Piece, part: Part, mat: M, bundle: impl Bundle) -> Entity {
        let e = commands.spawn((Mesh3d(far.0.clone()), mat, CarFar(far.1), self.close_up(part), alone_visibility(), bundle)).id();
        if !matches!(part, Part::Lights | Part::Half(2..) | Part::Lamp(_)) {
            commands.entity(e).insert(super::far_lod::MoverShadow::Vehicle);
        }
        e
    }

    /// [r31-vehicles] (PT31-4) Spawn a vehicle on the road: its body and
    /// lamps, and for an articulated one the trailer's body and lamps as
    /// their children (`[body, lights]`, the trailer's pair).
    pub(super) fn spawn_road(&self, commands: &mut Commands, paint: Handle<super::car_paint::CarPaintMaterial>, glow: Handle<StandardMaterial>, body_b: impl Bundle, lights_b: impl Bundle) -> ([Entity; 2], Option<[Entity; 2]>) {
        let Some(a) = self.art.as_ref() else {
            let body = self.spawn_body_rolling(commands, paint, body_b);
            let lights = self.spawn_lights(commands, glow, lights_b);
            commands.entity(body).insert(Rolls::default());
            return ([body, lights], None);
        };
        let pivot = self.gear.joint.map_or(0.0, |j| j.pivot);
        let body = self.spawn_part(commands, &a.front.body, Part::Half(0), MeshMaterial3d(paint.clone()), body_b);
        let lights = self.spawn_part(commands, &a.front.lights, Part::Half(2), MeshMaterial3d(glow.clone()), lights_b);
        let tb = self.spawn_part(commands, &a.trailer.body, Part::Half(1), MeshMaterial3d(paint), (Transform::IDENTITY, NotShadowCaster, TrailerTag { pivot }, ChildOf(body)));
        let tl = self.spawn_part(commands, &a.trailer.lights, Part::Half(3), MeshMaterial3d(glow), (Transform::IDENTITY, NotShadowCaster, NotShadowReceiver, TrailerTag { pivot }, ChildOf(lights)));
        commands.entity(body).insert(Rolls { trailer: Some(tb), steer: None });
        ([body, lights], Some([tb, tl]))
    }

    /// [r45-cars] Hang the lamps the sim switches on a body, off
    /// (`switch_lamps`).
    pub(super) fn spawn_lamps(&self, commands: &mut Commands, glow: Handle<StandardMaterial>, body: Entity, of: LampOf) {
        let pair = self.switched.len() == 2;
        for (i, far) in self.switched.iter().enumerate() {
            let lamp = SwitchLamp { of, kind: if pair { LampKind::Half(i as u8) } else { LampKind::Sign } };
            self.spawn_part(commands, far, Part::Lamp(i as u8), MeshMaterial3d(glow.clone()), (lamp, Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, NotShadowReceiver, ChildOf(body)));
        }
    }

    /// [r18-detail] Spawn this variant's body for a vehicle on the road: the
    /// near model comes without its road wheels, which [`roll_wheels`] adds
    /// and turns while it is near.
    pub(super) fn spawn_body_rolling(&self, commands: &mut Commands, paint: Handle<super::car_paint::CarPaintMaterial>, bundle: impl Bundle) -> Entity {
        self.spawn_part(commands, &(self.body.clone(), self.tris.0), Part::Rolling, MeshMaterial3d(paint), bundle)
    }

    /// [r18-detail] Dress entity `e` (a parked car with its place) as this
    /// variant's body, standing.
    pub(super) fn dress_body(&self, commands: &mut Commands, e: Entity, paint: Handle<super::car_paint::CarPaintMaterial>) {
        commands.entity(e).insert((Mesh3d(self.body.clone()), MeshMaterial3d(paint), CarFar(self.tris.0), self.close_up(Part::Standing), alone_visibility(), NotShadowCaster, super::far_lod::MoverShadow::Vehicle));
    }

    /// Spawn this variant's body in `paint` with `bundle`.
    pub(super) fn spawn_body(&self, commands: &mut Commands, paint: Handle<super::car_paint::CarPaintMaterial>, bundle: impl Bundle) -> Entity {
        self.spawn_part(commands, &(self.body.clone(), self.tris.0), Part::Standing, MeshMaterial3d(paint), (super::lift::OnWheels(self.gear), bundle))
    }

    /// Spawn this variant's lamps in the glow with `bundle`.
    pub(super) fn spawn_lights(&self, commands: &mut Commands, glow: Handle<StandardMaterial>, bundle: impl Bundle) -> Entity {
        self.spawn_part(commands, &(self.lights.clone(), self.tris.1), Part::Lights, MeshMaterial3d(glow), (super::lift::OnWheels(self.gear), bundle))
    }

    /// [r45-cars] What its `part` is drawn as beside the camera.
    fn close_up(&self, part: Part) -> CloseUp {
        CloseUp { key: self.key, part }
    }
}

/// [r45-cars] Hang the turn signals `lamps` (`near_cars::NearLook::hazards`),
/// blinking, on the `body` of car `id`, which has crashed.
pub(super) fn spawn_hazards(commands: &mut Commands, lamps: &Piece, glow: Handle<StandardMaterial>, body: Entity, id: CarId) -> Entity {
    let lamp = SwitchLamp { of: LampOf::Car(id), kind: LampKind::Hazard };
    commands.spawn((Mesh3d(lamps.0.clone()), MeshMaterial3d(glow), CarFar(lamps.1), lamp, Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, NotShadowReceiver, ChildOf(body))).id()
}

/// [r17-cars] Vehicles drawn last frame, for `status.render.vehicles`.
#[derive(Clone, Copy, Debug, Default)]
pub struct VehicleDrawStats {
    /// Body and lamp entities drawn, far and near models.
    pub far: usize,
    pub near: usize,
    /// Their triangles.
    pub far_triangles: usize,
    pub near_triangles: usize,
    /// Distinct meshes among them (what Bevy batches by: the vehicles'
    /// share of the draw calls).
    pub meshes: usize,
    /// [r45-cars] Vehicles drawn as the closest model (`close_cars`), and
    /// their bodies' triangles.
    pub close: usize,
    pub close_triangles: usize,
    /// [r45-polish] Looks whose near model is on the graphics card
    /// (`near_cars`).
    pub looks: usize,
}

/// Count the vehicle models the camera drew last frame (every 10 frames).
pub(super) fn vehicle_draw_stats(far: Query<(&CarFar, &ViewVisibility, &Mesh3d)>, near: Query<(&CarDetail, &ViewVisibility, &Mesh3d)>, closest: Res<super::close_cars::CloseCars>, mut stats: ResMut<RenderStats>, mut frame: Local<u32>) {
    *frame += 1;
    if *frame % 10 != 0 {
        return;
    }
    let mut s = VehicleDrawStats { close: closest.out, close_triangles: closest.triangles, looks: stats.vehicles.looks, ..Default::default() };
    let mut ids = std::collections::HashSet::new();
    for (t, v, m) in &far {
        if v.get() {
            s.far += 1;
            s.far_triangles += t.0 as usize;
            ids.insert(m.0.id());
        }
    }
    for (t, v, m) in &near {
        if v.get() {
            s.near += 1;
            s.near_triangles += t.0 as usize;
            ids.insert(m.0.id());
        }
    }
    s.meshes = ids.len();
    stats.vehicles = s;
}

/// Vehicle drawing state: the variant cache, the materials, and the
/// entities beyond the body and lamps of each car (underglow, trails) and
/// of each robot.
#[derive(Resource, Default)]
pub(super) struct VehicleRender {
    pub(super) variants: HashMap<nd_sim::VehicleModel, VariantMeshes>,
    /// [r45-cars] Variants being built beside the frame ([`VehicleRender::ready`]).
    jobs: HashMap<nd_sim::VehicleModel, bevy::tasks::Task<NewVariant>>,
    /// [r17-cars] The one paint every vehicle body wears (`car_paint`).
    pub(super) paint: Option<Handle<super::car_paint::CarPaintMaterial>>,
    /// [r45-cars] Its clear copy, for the closest models' windows.
    pub(super) glass: Option<Handle<super::car_paint::CarPaintMaterial>>,
    /// [r46-boats] The same for a room one looks into from farther off than
    /// into a car: a boat's saloon.
    pub(super) cabin_glass: Option<Handle<super::car_paint::CarPaintMaterial>>,
    /// Paint finish by class: cheap (rough), mid, expensive (glossy).
    pub(super) finish: Vec<Handle<StandardMaterial>>,
    /// Additive, unlit: underglow and light trails; scaled by night.
    pub(super) fx: Option<Handle<StandardMaterial>>,
    pub(super) night_key: Option<i32>,
    pub(super) car_fx: HashMap<CarId, Entity>,
    pub(super) trails: HashMap<CarId, (Entity, Handle<Mesh>, std::collections::VecDeque<Vec3>)>,
    /// Trail entities and meshes not in use, hidden, for the next Akira
    /// bike: trail meshes are never removed from `Assets<Mesh>`.
    pub(super) spare_trails: Vec<(Entity, Handle<Mesh>)>,
    pub(super) bots: HashMap<nd_sim::BotId, Vec<Entity>>,
    /// [K34] The look each car was drawn with: a lorry whose trailer box
    /// comes or goes is drawn again.
    pub(super) models: HashMap<CarId, nd_sim::VehicleModel>,
    /// [r8] The real boxes drawn on each container lorry's chassis (as
    /// children of its body), and which.
    pub(super) truck_boxes: HashMap<CarId, (Vec<nd_sim::containers::BoxId>, Vec<Entity>)>,
    /// [r18-detail] The fleet names on lorries and vans, a mesh per company
    /// and body (`fleet_name_mesh`; `None` where the body has no place).
    pub(super) names: HashMap<nd_sim::VehicleModel, Option<Handle<Mesh>>>,
    /// [r19-port2] (F10/F11) Lorries last drawn in a loading bay at the
    /// port (where its bay is, and the depot), and for one pulling out the hold
    /// it started with: drawn driving out along the truck road.
    pub(super) quay_bays: HashMap<CarId, (Vec3, nd_sim::BuildingId, Option<f32>)>,
    /// [r25-flagsb] (PT30-16, Harvey: "then it just disappears when it gets
    /// there") Lorries off the road's books that are still turning in at a
    /// gate (`nd_sim::traffic::DriveIn`): drawn driving onto the lot, then
    /// gone.
    pub(super) driving_in: Vec<DrivingIn>,
    /// [r31-vehicles] (PT31-4) Each road vehicle's steering-model pose
    /// (`vehicle_pose`), and the trailer body and lamps of the articulated
    /// ones.
    pub(super) poses: HashMap<CarId, Follow>,
    pub(super) trailers: HashMap<CarId, [Entity; 2]>,
    /// Each road vehicle's gear, and whether it is a bike (it leans).
    pub(super) gears: HashMap<CarId, (nd_procgen::vehicles::Gear, bool)>,
}

/// [r25-flagsb] One vehicle on its way in at a gate: its drawn parts and its
/// trailer's, how it lies, and the way its nose takes from the curb onto the lot.
pub(super) struct DrivingIn {
    ents: Vec<Entity>,
    trailer: Vec<Entity>,
    body: Follow,
    rig: Rig,
    way: TurnIn,
    /// How far along it is (0 to 1), and how long all of it takes (s).
    gone: f32,
    secs: f32,
}

/// [r25-flagsb] The way in at a gate from `from`, facing `heading`, to `to`. [r47-small]
/// Around the vehicle's turning circle and then straight on, and the body follows it as on
/// the road (it slid over to the lot in a straight line, still turning on the way).
#[derive(Clone, Copy)]
pub(super) struct TurnIn {
    from: Vec2,
    heading: f32,
    /// Its nose's turning circle, meters (below 0 to the left), how far around it goes
    /// (radians), and how far straight on after that.
    radius: f32,
    around: f32,
    on: f32,
}

impl TurnIn {
    pub(super) fn new(from: Vec2, heading: f32, to: Vec2, rig: &Rig) -> Self {
        // (How far its nose is ahead of the axle that rolls straight on.)
        let (base, nose) = ((rig.gear.front - rig.gear.rear).max(1.0), (rig.nose - rig.gear.rear).max(1.0));
        let to = Vec2::from_angle(-heading).rotate(to - from);
        let side = 1f32.copysign(to.y);
        let (x, y) = (to.x, to.y.abs().max(0.01));
        // One too near for that circle is reached by a smaller one.
        let radius = (base / super::vehicle_pose::LOCK.tan()).hypot(nose).min(0.98 * (x * x + y * y) / (2.0 * y));
        let on = (x * x + (y - radius).powi(2) - radius * radius).max(0.0).sqrt();
        let around = ((y - radius).atan2(x) + radius.atan2(on)).rem_euclid(std::f32::consts::TAU);
        TurnIn { from, heading, radius: radius * side, around, on }
    }

    /// How far it is, meters.
    pub(super) fn length(&self) -> f32 {
        self.radius.abs() * self.around + self.on
    }

    /// Its nose `x` (0 to 1) of the time in, and the way it goes there.
    pub(super) fn at(&self, x: f32) -> (Vec2, f32) {
        let x = x.clamp(0.0, 1.0);
        let s = x * x * (3.0 - 2.0 * x) * self.length();
        let turned = (s / self.radius.abs()).min(self.around);
        let (sin, cos) = turned.sin_cos();
        let way = Vec2::from_angle(turned * self.radius.signum());
        let p = Vec2::new(self.radius.abs() * sin, self.radius * (1.0 - cos)) + way * (s - self.radius.abs() * turned);
        (self.from + Vec2::from_angle(self.heading).rotate(p), self.heading + turned * self.radius.signum())
    }
}

impl VehicleRender {
    /// [fix/review-app] The paint for a car class, without indexing past
    /// the list (a new `VehicleClass` would have panicked here).
    /// [r17-cars] The shared car paint.
    pub(super) fn paint(&self) -> Handle<super::car_paint::CarPaintMaterial> {
        self.paint.clone().unwrap_or_default()
    }

    /// The paint and its clear copies, which share the hour, the rain and the
    /// street they mirror.
    pub(super) fn paints(&self) -> impl Iterator<Item = &Handle<super::car_paint::CarPaintMaterial>> {
        [&self.paint, &self.glass, &self.cabin_glass].into_iter().flatten()
    }

    pub(super) fn finish_of(&self, class: nd_sim::vehicle::VehicleClass) -> Handle<StandardMaterial> {
        self.finish.get(class as usize).or(self.finish.first()).cloned().unwrap_or_default()
    }

    pub(super) fn ensure_materials(&mut self, materials: &mut Assets<StandardMaterial>) {
        if self.fx.is_some() {
            return;
        }
        // [look] Expensive paint carries a clear coat over the base coat:
        // the sky and the city's glow slide over the bodywork. Metalness is
        // kept low: under the sky's reflections a metal body shows the sky
        // rather than its paint.
        for (rough, metal, refl, coat, coat_rough) in [(0.85, 0.05, 0.3, 0.0, 0.5), (0.45, 0.2, 0.5, 0.0, 0.5), (0.3, 0.3, 0.6, 0.8, 0.1)] {
            self.finish.push(materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: rough,
                metallic: metal,
                reflectance: refl,
                clearcoat: coat,
                clearcoat_perceptual_roughness: coat_rough,
                ..default()
            }));
        }
        self.fx = Some(materials.add(StandardMaterial { base_color: Color::BLACK, unlit: true, alpha_mode: AlphaMode::Add, ..default() }));
    }

    /// [r45-cars] Whether `model`'s variant can be drawn this frame. One not
    /// met before is built beside the frame where renderer work may run
    /// there: its vehicle is drawn the frame after it is done. (A job nobody
    /// waits for any more is taken by the next of its kind.)
    pub(super) fn ready(&mut self, sim: &Sim, meshes: &mut Assets<Mesh>, model: &nd_sim::VehicleModel, pal: &nd_procgen::Palette) -> bool {
        let key = nd_procgen::vehicles::variant_key(model);
        if self.variants.contains_key(&key) {
            return true;
        }
        match self.jobs.get(&key) {
            Some(j) if !j.is_finished() => false,
            Some(_) => {
                let built = self.jobs.remove(&key).map(bevy::tasks::block_on);
                self.add_variants(meshes, built.into_iter().collect());
                true
            }
            None if super::cell_jobs::off_thread(sim) => {
                let (pal, handles) = (pal.clone(), meshes.get_handle_provider());
                self.jobs.insert(key, super::first_build::near_job(move || new_variant(&key, &pal, &handles)));
                false
            }
            None => true,
        }
    }

    /// The meshes of a model's variant in the palette's paints, built once
    /// per variant (here and now, unless it is [`VehicleRender::ready`]).
    pub(super) fn variant(&mut self, meshes: &mut Assets<Mesh>, model: &nd_sim::VehicleModel, pal: &nd_procgen::Palette) -> VariantMeshes {
        let key = nd_procgen::vehicles::variant_key(model);
        self.variants.entry(key).or_insert_with(|| build_variant(&mut |m| meshes.add(m), &key, pal)).clone()
    }

    /// Where the axles of a model are, once its variant is built.
    pub(super) fn gear_of(&self, model: &nd_sim::VehicleModel) -> nd_procgen::vehicles::Gear {
        self.variants.get(&nd_procgen::vehicles::variant_key(model)).map(|v| v.gear).unwrap_or_default()
    }

    /// [r38-load] Take in variants built off the frame ([`new_variants`]).
    pub(super) fn add_variants(&mut self, meshes: &mut Assets<Mesh>, built: Vec<NewVariant>) {
        for v in built {
            for (id, m) in v.meshes {
                let _ = meshes.insert(id, m);
            }
            self.variants.insert(v.key, v.drawn);
        }
    }
}

/// [r38-load] A variant built off the frame: its meshes under the handles
/// they are drawn by.
pub(super) struct NewVariant {
    key: nd_sim::VehicleModel,
    drawn: VariantMeshes,
    meshes: Vec<(AssetId<Mesh>, Mesh)>,
}

/// [r38-load] Build a variant off the frame.
fn new_variant(key: &nd_sim::VehicleModel, pal: &nd_procgen::Palette, handles: &bevy::asset::AssetHandleProvider) -> NewVariant {
    let mut meshes = Vec::new();
    let mut add = |m: Mesh| {
        let h: Handle<Mesh> = handles.reserve_handle().typed();
        meshes.push((h.id(), m));
        h
    };
    let drawn = build_variant(&mut add, key, pal);
    NewVariant { key: *key, drawn, meshes }
}

/// [r38-load] The variants of every vehicle in the city not `known` yet (and
/// of the emergency services'), on a few threads (a first load built some
/// 100 of them in one frame, 0.9 s).
pub(super) fn new_variants(w: &World, pal: &nd_procgen::Palette, known: &HashSet<nd_sim::VehicleModel>, handles: &bevy::asset::AssetHandleProvider) -> Vec<NewVariant> {
    let road = w.traffic.cars.iter().map(|(id, c)| car_model(w, id, c));
    let parked = |c: &nd_sim::OwnedCar| c.spot().is_some_and(|s| s.kind.on_street());
    let owned = w.vehicles.cars.iter().map(|(_, c)| if parked(c) { nd_procgen::vehicles::standing(&c.model) } else { c.model });
    let units = nd_sim::UnitKind::ALL.into_iter().map(unit_model);
    let mut seen = HashSet::new();
    let keys: Vec<nd_sim::VehicleModel> = road.chain(owned).chain(units).map(|m| nd_procgen::vehicles::variant_key(&m)).filter(|k| !known.contains(k) && seen.insert(*k)).collect();
    super::mesh_util::par_map(&keys, 2, |key| new_variant(key, pal, handles))
}

/// A variant's meshes, each kept by `add`.
fn build_variant(add: &mut dyn FnMut(Mesh) -> Handle<Mesh>, key: &nd_sim::VehicleModel, pal: &nd_procgen::Palette) -> VariantMeshes {
    let v = nd_procgen::vehicles::vehicle_mesh_with(key, pal);
    let tris = |m: &MeshData| (m.indices.len() / 3) as u32;
    let part = |m: &MeshData| super::mesh_util::vehicle_mesh(m, RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD);
    let mut put = |m: &MeshData| -> Piece { (add(part(m)), tris(m)) };
    // [r31-vehicles] (PT31-4) An articulated one cut at its joint.
    let art = v.articulated().map(|[fb, tb, fl, tl]| Articulated { front: Half { body: put(&fb), lights: put(&fl) }, trailer: Half { body: put(&tb), lights: put(&tl) } });
    let switched = v.switched.iter().map(&mut put).collect();
    VariantMeshes { key: *key, switched, body: put(&v.body).0, lights: put(&v.lights).0, fx: (!v.fx.is_empty()).then(|| put(&v.fx).0), tris: (tris(&v.body), tris(&v.lights)), gear: v.gear, art }
}

/// [r45-cars] The police car driving ahead of a billionaire's convoy.
pub(super) fn leads_a_convoy(w: &World, id: CarId) -> bool {
    w.estate.convoys.iter().any(|c| c.police == Some(id))
}

/// [r45-cars] What a unit's vehicle is drawn as, driving or standing.
pub(super) fn unit_model(k: nd_sim::UnitKind) -> nd_sim::VehicleModel {
    use nd_procgen::vehicles::Service;
    match k {
        nd_sim::UnitKind::FireEngine => Service::Fire,
        nd_sim::UnitKind::PoliceCar => Service::Police,
        nd_sim::UnitKind::Ambulance => Service::Ambulance,
    }
    .model()
}

/// What a car is drawn as: a unit's as its service's vehicle, and so the
/// police car ahead of a convoy. Cars from saves before vehicle models (and
/// test spawns) carry the default; trucks and buses among them are given
/// their kind's body, and the old colour becomes the paint.
pub(super) fn car_model(w: &World, id: CarId, car: &nd_sim::Car) -> nd_sim::VehicleModel {
    use nd_sim::{BodyType, Livery, VehicleModel};
    if let Some(k) = car.unit.or_else(|| leads_a_convoy(w, id).then_some(nd_sim::UnitKind::PoliceCar)) {
        return unit_model(k);
    }
    let mut m = car.model;
    if m == VehicleModel::default() {
        m.paint = car.color % nd_sim::vehicle::PAINTS;
        if car.cargo.is_some() {
            m.body = BodyType::PanelTruck;
        }
    }
    // [r14-materials] A flatbed driving back empty shows a bare deck.
    if m.body == BodyType::Flatbed && car.cargo.is_none_or(|c| c.amount <= 0.0) {
        m.boxed = 0;
    }
    if car.bus.is_some() && !m.body.is_bus() {
        m = VehicleModel { body: BodyType::BubbleBus, livery: Livery::Transit, paint: car.color % nd_sim::vehicle::PAINTS, ..Default::default() };
    }
    // Nobody is in the saddle of a wreck.
    if car.drive.crash.is_some_and(|k| k.wrecked) { nd_procgen::vehicles::standing(&m) } else { m }
}

/// Points kept in an Akira bike's light trail.
pub(super) const TRAIL_POINTS: usize = 28;

/// A light-trail ribbon through `pts` (oldest first): two red streaks at
/// tail-lamp height fading out behind the bike. Always the same size
/// (`TRAIL_POINTS - 1` segments of two double-sided quads), so rewriting it
/// every frame never changes its allocation; segments not yet laid down
/// are zero-area and black.
pub(super) fn trail_mesh(pts: &std::collections::VecDeque<Vec3>) -> MeshData {
    let mut m = MeshData::default();
    let n = pts.len();
    let last = pts.back().copied().unwrap_or(Vec3::ZERO);
    for i in 1..TRAIL_POINTS {
        let (a, b) = if i < n { (pts[i - 1], pts[i]) } else { (last, last) };
        let d = b - a;
        let live = i < n && d.length_squared() >= 1e-4;
        let side = if live { Vec3::new(-d.z, 0.0, d.x).normalize_or_zero() * 0.12 } else { Vec3::ZERO };
        let fade = |k: usize| if live { (k as f32 / n as f32).powf(1.5) } else { 0.0 };
        let ca = [2.6 * fade(i - 1), 0.12 * fade(i - 1), 0.08 * fade(i - 1), 1.0];
        let cb = [2.6 * fade(i), 0.12 * fade(i), 0.08 * fade(i), 1.0];
        let (y0, y1) = if live { (0.62f32, 0.78f32) } else { (0.0, 0.0) };
        for sgn in [1.0f32, -1.0] {
            let o = side * sgn;
            let base = m.positions.len() as u32;
            for (p, c) in [(a + o + Vec3::Y * y0, ca), (b + o + Vec3::Y * y0, cb), (b + o + Vec3::Y * y1, cb), (a + o + Vec3::Y * y1, ca)] {
                m.positions.push(p.to_array());
                m.normals.push([0.0, 1.0, 0.0]);
                m.colors.push(c);
                m.uvs.push([0.0, 0.0]);
            }
            // Both faces: a ribbon is seen from either side.
            m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3, base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }
    m
}

/// Write a trail into its mesh in place: same attribute lengths each time.
pub(super) fn write_trail(mesh: &mut Mesh, data: &MeshData) {
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, data.positions.clone());
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, data.colors.clone());
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_cars(
    mut commands: Commands,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    lifted: super::LiftedNow,
    lighting: Res<Lighting>,
    mut state: ResMut<RenderState>,
    mut vr: ResMut<VehicleRender>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut bm: ResMut<super::boxes::BoxMeshes>,
    mut q: Query<(&mut Transform, Option<&mut InTunnel>), With<CarTag>>,
    mut trailer_q: Query<(&mut Transform, &TrailerTag), Without<CarTag>>,
    time: Res<Time>,
) {
    let _t = crate::frame_stats::span("sync_cars");
    // [r33-fixes] (r31 review (t)) The frame's time, for easing a bike's lean.
    let dt = time.delta_secs().clamp(0.0, 0.1);
    let elapsed = time.elapsed_secs();
    let lifted = lifted.get();
    vr.ensure_materials(&mut materials);
    let fx_mat = vr.fx.clone().expect("vehicle materials");
    // Underglow and trails only show after dark.
    let night = night_strength(&sim, &lighting);
    let night_key = (night * 32.0).round() as i32;
    if vr.night_key != Some(night_key) {
        vr.night_key = Some(night_key);
        if let Some(mut m) = materials.get_mut(&fx_mat) {
            let k = night_key as f32 / 32.0;
            m.base_color = Color::linear_rgb(k, k, k);
        }
    }
    let traffic = &sim.world.traffic;
    let f = sim.frac();
    // [r45-crew] Not one that waits behind its gate, but for a truck on its way
    // there through the port.
    let quay: Vec<CarId> = vr.quay_bays.keys().copied().collect();
    let seen = |id: CarId| traffic.cars.get(id).is_some_and(|c| !c.out_of_sight() || c.hold > 0.0 && quay.contains(&id));
    for (id, car) in traffic.cars.iter().filter(|(id, _)| seen(*id)) {
        let model = car_model(&sim.world, id, car);
        // [r45-cars] New, or it looks different: as it was until its
        // variant is built.
        let drawn = vr.models.get(&id) == Some(&model) && state.cars.contains_key(&id);
        if !drawn && !vr.ready(&sim, &mut meshes, &model, &assets.palette) {
            continue;
        }
        // [K34] It looks different (a trailer's box, a load gone, a convoy
        // the police car has left): drawn again.
        if vr.models.get(&id).is_some_and(|m| *m != model) {
            if let Some(ents) = state.cars.remove(&id) {
                for e in ents {
                    commands.entity(e).despawn();
                }
            }
            // (Its boxes were children of the body.)
            vr.truck_boxes.remove(&id);
            vr.trailers.remove(&id);
        }
        if !state.cars.contains_key(&id) {
            // Left over from entities a full rebuild drained.
            if let Some(e) = vr.car_fx.remove(&id) {
                commands.entity(e).despawn();
            }
            if let Some((e, h, _)) = vr.trails.remove(&id) {
                commands.entity(e).insert(Visibility::Hidden);
                vr.spare_trails.push((e, h));
            }
            let v = vr.variant(&mut meshes, &model, &assets.palette);
            let paint = vr.paint();
            // [carlife] Spawned where the car is. Entities spawned through
            // `Commands` are not in this frame's query below, so a car
            // spawned at the identity transform was drawn for one frame at
            // the world origin: the centre of the main junction, flashing
            // each time a car joined the road.
            let pose = match sim.bay_pose(id) {
                Some((p, h, y)) => Transform::from_translation(Vec3::new(p.x, y + 0.05, p.y)).with_rotation(Quat::from_rotation_y(-h)),
                None => car_pose(car, f, &sim.world),
            };
            let tunnel = sim.world.car_in_tunnel(car);
            let ([body, lights], trailer) = v.spawn_road(&mut commands, paint, mats.glow(), (pose, NotShadowCaster, CarTag, SelfLifted, InTunnel(tunnel)), (pose, NotShadowCaster, NotShadowReceiver, CarTag, SelfLifted, InTunnel(tunnel)));
            commands.entity(body).insert((Driven(id), Aboard::Car(id)));
            v.spawn_lamps(&mut commands, mats.glow(), body, LampOf::Car(id));
            // [layers] The Traffic layer lights the units up like the cars,
            // the Crime layer the police (`focus`).
            if let Some(s) = nd_procgen::vehicles::Service::of(model.livery) {
                for e in [body, lights] {
                    commands.entity(e).insert(super::focus::UnitTag);
                    if s == nd_procgen::vehicles::Service::Police {
                        commands.entity(e).insert(super::focus::PoliceTag);
                    }
                }
            }
            state.cars.insert(id, [body, lights]);
            // [r31-vehicles] (PT31-4) Its trailer, and its gear for the
            // steering model (a new body starts its pose afresh).
            match trailer {
                Some(t) => vr.trailers.insert(id, t),
                None => vr.trailers.remove(&id),
            };
            let bike = matches!(model.body, nd_sim::BodyType::Motorcycle | nd_sim::BodyType::Scooter | nd_sim::BodyType::AkiraBike);
            vr.gears.insert(id, (v.gear, bike));
            vr.poses.remove(&id);
            // [r18-detail] The company's name on its side.
            if !model.name.is_empty() {
                let key = nd_sim::VehicleModel { name: model.name, ..nd_procgen::vehicles::variant_key(&model) };
                let pal = &assets.palette;
                let h = vr.names.entry(key).or_insert_with(|| nd_procgen::vehicles::fleet_name_mesh(&key, pal).map(|m| meshes.add(shared_mesh(&m, false)))).clone();
                if let Some(h) = h {
                    // [r31-vehicles] A name on the trailer turns with it.
                    let on = match (trailer, v.gear.joint, nd_procgen::vehicles::name_strip(&model)) {
                        (Some(t), Some(j), Some(strip)) if strip.0 < j.pivot => t[0],
                        _ => body,
                    };
                    commands.spawn((Mesh3d(h), MeshMaterial3d(vr.paint()), Transform::IDENTITY, NotShadowCaster, ChildOf(on)));
                }
            }
            vr.models.insert(id, model);
            vr.truck_boxes.remove(&id);
            if let Some(fx) = v.fx {
                let e = commands.spawn((Mesh3d(fx), MeshMaterial3d(fx_mat.clone()), pose, NotShadowCaster, NotShadowReceiver, CarTag, SelfLifted, InTunnel(tunnel))).id();
                vr.car_fx.insert(id, e);
            }
            if model.body == nd_sim::BodyType::AkiraBike {
                let (e, h) = match vr.spare_trails.pop() {
                    Some((e, h)) => {
                        if let Some(mut m) = meshes.get_mut(&h) {
                            write_trail(&mut m, &trail_mesh(&std::collections::VecDeque::new()));
                        }
                        commands.entity(e).insert((Visibility::Inherited, super::depth::OfCar(id)));
                        (e, h)
                    }
                    None => {
                        let h = meshes.add(shared_mesh(&trail_mesh(&std::collections::VecDeque::new()), false));
                        let e = commands.spawn((Mesh3d(h.clone()), MeshMaterial3d(fx_mat.clone()), Transform::IDENTITY, Visibility::Inherited, NotShadowCaster, NotShadowReceiver, bevy::camera::visibility::NoFrustumCulling, super::depth::OfCar(id))).id();
                        (e, h)
                    }
                };
                vr.trails.insert(id, (e, h, std::collections::VecDeque::new()));
            }
        }
    }
    vr.models.retain(|id, _| traffic.cars.contains_key(*id));
    vr.trailers.retain(|id, _| state.cars.contains_key(id));
    vr.gears.retain(|id, _| state.cars.contains_key(id));
    vr.poses.retain(|id, _| state.cars.contains_key(id));
    // [r8] The real boxes on the container lorries' chassis, each its own
    // object (its line, number, wear and length from its record), riding
    // on the body; redrawn when what a lorry carries changes.
    {
        let w = &sim.world;
        let day = w.clock.day() as i64;
        vr.truck_boxes.retain(|id, _| traffic.cars.contains_key(*id) && state.cars.contains_key(id));
        for (id, car) in traffic.cars.iter() {
            let Some(&[body, _]) = state.cars.get(&id) else { continue };
            // [r31-vehicles] On the trailer when it is drawn apart.
            let body = vr.trailers.get(&id).map_or(body, |t| t[0]);
            let chassis = nd_sim::vehicle::chassis_of(car.model.boxed).is_some() && car.model.body == nd_sim::BodyType::Semi;
            let want: &[nd_sim::containers::BoxId] = if chassis { w.containers.trucks.get(&id).map_or(&[], |t| t.boxes.as_slice()) } else { &[] };
            let drawn = vr.truck_boxes.get(&id).map_or(&[][..], |d| d.0.as_slice());
            if drawn == want {
                continue;
            }
            if let Some((_, ents)) = vr.truck_boxes.remove(&id) {
                for e in ents {
                    commands.entity(e).despawn();
                }
            }
            if want.is_empty() {
                continue;
            }
            let faces: Vec<nd_sim::containers::BoxFace> = want.iter().filter_map(|b| w.containers.boxes.get(*b).map(|r| r.face(*b, day))).collect();
            let xs = nd_procgen::vehicles::boxes_on_chassis(car.model.boxed, &faces.iter().map(|f| f.forty).collect::<Vec<_>>());
            let deck = nd_procgen::vehicles::chassis_deck(car.model.boxed).map_or(1.34, |d| d.1);
            let mut ents = Vec::new();
            for (face, x) in faces.iter().zip(xs) {
                // Doors to the back of the rig.
                let face = nd_sim::containers::BoxFace { seed: face.seed | 1, ..*face };
                let parts = bm.get(&mut meshes, &assets.palette, &face);
                let tf = Transform::from_translation(Vec3::new(x, deck, 0.0));
                ents.push(super::boxes::spawn_real_box(&mut commands, &mats, &parts, tf, super::boxes::BoxTag { id: face.id, face, offset: Vec3::ZERO }, ChildOf(body), super::boxes::TruckBoxTag));
            }
            vr.truck_boxes.insert(id, (want.to_vec(), ents));
        }
    }
    let gone: Vec<CarId> = state.cars.keys().copied().filter(|id| !seen(*id)).collect();
    for id in gone {
        if let Some(ents) = state.cars.remove(&id) {
            // [r25-flagsb] (PT30-16) One turning in at a gate is drawn
            // driving onto the lot (3.5 m/s) before it goes.
            if let Some(d) = traffic.drive_ins.iter().find(|d| d.car == id) {
                // [r31-fix] From where the steering model last drew it (no
                // jump), its trailer still at its hitch angle.
                let (gear, bike) = vr.gears.get(&id).copied().unwrap_or_default();
                let rig = Rig { gear, nose: d.length * 0.5, v: 0.0, bike };
                let body = vr.poses.remove(&id).unwrap_or_else(|| Follow::straight(d.from, d.heading, &rig));
                let trailer = vr.trailers.remove(&id).map_or(Vec::new(), |t| t.to_vec());
                let way = TurnIn::new(body.nose, body.facing, d.to, &rig);
                let secs = (way.length() / 3.5).clamp(1.5, 12.0);
                vr.driving_in.push(DrivingIn { ents: ents.to_vec(), trailer, way, body: body.starts_anew(), rig, gone: 0.0, secs });
                continue;
            }
            for e in ents {
                commands.entity(e).despawn();
            }
        }
    }
    let mut still_in = Vec::new();
    // (On the city's clock: they stand while it does.)
    let passed = if sim.paused { 0.0 } else { dt * sim.speed() * sim.world.config.traffic_seconds_per_tick };
    for mut d in std::mem::take(&mut vr.driving_in) {
        d.gone += passed / d.secs;
        if d.gone >= 1.0 {
            for e in d.ents {
                commands.entity(e).despawn();
            }
            continue;
        }
        let (way, legs) = (d.way, d.secs * 2.0);
        d.body = Follow::along(Some(&d.body), &Way { step: 0, behind: 0.0, legs, now: d.gone * legs, at: |x| way.at(x / legs) }, &d.rig, dt);
        for e in &d.ents {
            if let Ok((mut tf, _)) = q.get_mut(*e) {
                tf.translation.x = d.body.centre.x;
                tf.translation.z = d.body.centre.y;
                tf.rotation = Quat::from_rotation_y(-d.body.heading);
            }
        }
        for e in &d.trailer {
            if let Ok((mut tf, t)) = trailer_q.get_mut(*e) {
                *tf = hitch_transform(t.pivot, d.body.hitch);
            }
        }
        still_in.push(d);
    }
    vr.driving_in = still_in;
    // Underglow and trails of cars no longer drawn: gone from the road, or
    // their entities drained by a full rebuild (a loaded world reuses car
    // ids, so a stale entry would leave a glow pad standing in the street).
    let gone_fx: Vec<CarId> = vr.car_fx.keys().chain(vr.trails.keys()).copied().filter(|id| !traffic.cars.contains_key(*id) || !state.cars.contains_key(id)).collect();
    for id in gone_fx {
        if let Some(e) = vr.car_fx.remove(&id) {
            commands.entity(e).despawn();
        }
        if let Some((e, h, _)) = vr.trails.remove(&id) {
            // Kept for the next bike: removing a mesh asset while an entity
            // still draws it is how the renderer ends up copying into freed
            // slab space.
            commands.entity(e).insert(Visibility::Hidden);
            vr.spare_trails.push((e, h));
        }
    }
    // [r19-port2] Lorries at the port's bays this frame (see `quay_bays`).
    let mut quay_seen: Vec<(CarId, Option<(Vec3, nd_sim::BuildingId)>)> = Vec::new();
    let mut quay_hold: Vec<(CarId, f32)> = Vec::new();
    for (id, ents) in state.cars.iter() {
        let Some(car) = traffic.cars.get(*id) else { continue };
        let (mut pos, mut heading) = car.body_pose_at(f);
        // Lifted when selected, whether through its driver or, for a bus or
        // truck with nobody to inspect, as the vehicle itself, or as its unit.
        let selected = lifted.citizen == Some(car.citizen) || lifted.car == Some(*id) || lifted.unit.is_some_and(|u| sim.world.services.unit_of_car(*id) == Some(u));
        let fx = vr.car_fx.get(id).copied();
        // Lifted here from the road the car is on, not by `lift_movers`:
        // under the highway's decks position alone would put it up top.
        // At the height of the road where it is drawn, not where it ends
        // the tick.
        // [r31-vehicles] Worked out once, where the car is finally drawn
        // (a bay or the quay below sets its own).
        let mut lift = None;
        // [r47-small] Through the port's yard: how high that lies.
        let mut yard = None;
        // [r8] A lorry in a depot's bay stands in the painted bay.
        if car.bay {
            if let Some((p, h, y)) = sim.bay_pose(*id) {
                pos = p;
                heading = h;
                lift = Some(y);
                // [r19-port2] (F10/F11) At the port, on its way round the
                // truck road first; remembered for the drive out.
                if let Some((d, _)) = sim.world.lorry_bay(*id).filter(|(d, _)| sim.depot_roads.contains_key(d)) {
                    quay_seen.push((*id, Some((Vec3::new(p.x, y, p.y), d))));
                }
                if let Some((p, h, y)) = sim.quay_entry_pose(*id, f) {
                    (pos, heading) = (p, h);
                    (lift, yard) = (None, Some(y));
                }
            }
        } else if let Some(&(from, d, hold0)) = vr.quay_bays.get(id) {
            // [r19-port2] Pulled out of its bay at the port: out along the
            // truck road while it stands at the gate on the road's books.
            let hold0 = hold0.unwrap_or(car.hold);
            match sim.quay_exit_pose(d, from, (!car.out_of_sight()).then_some((pos, heading)), car.hold, hold0) {
                Some((p, h, y)) => {
                    (pos, heading) = (p, h);
                    yard = Some(y);
                    quay_seen.push((*id, Some((from, d))));
                    quay_hold.push((*id, hold0));
                }
                None => quay_seen.push((*id, None)),
            }
        }
        // [r31-vehicles] (PT31-4) On the road (not in a bay, at the quay
        // or in a show): posed by the steering model, its body following its
        // nose along the way it has driven.
        let mut lean = 0.0;
        let road = !car.bay && !vr.quay_bays.contains_key(id) && car.drive.stunt.is_none();
        match (road, vr.gears.get(id).copied()) {
            (true, Some((gear, bike))) => {
                let (behind, legs) = car.way();
                let way = Way { step: traffic.steps, behind, legs, now: f * legs, at: |x| car.pose_on(x) };
                let fl = Follow::along(vr.poses.get(id), &way, &Rig { gear, nose: car.length() * 0.5, v: car.v, bike }, dt);
                pos = fl.centre;
                heading = fl.heading;
                lean = fl.lean;
                if let Some(ts) = vr.trailers.get(id) {
                    for e in ts {
                        if let Ok((mut tf, t)) = trailer_q.get_mut(*e) {
                            *tf = hitch_transform(t.pivot, fl.hitch);
                        }
                    }
                }
                match vr.poses.get_mut(id) {
                    Some(p) => *p = fl,
                    None => {
                        vr.poses.insert(*id, fl);
                    }
                }
            }
            _ => {
                vr.poses.remove(id);
                if let Some(ts) = vr.trailers.get(id) {
                    for e in ts {
                        if let Ok((mut tf, _)) = trailer_q.get_mut(*e) {
                            *tf = Transform::IDENTITY;
                        }
                    }
                }
            }
        }
        // [r45-cars] On both axles, up hill and down.
        let height = |p: SVec2| match yard {
            Some(y) => sim.world.ground_height(p).max(y),
            None => sim.world.car_height_at(car, p),
        };
        let (lift, slope) = match (lift, vr.gears.get(id)) {
            (Some(y), _) => (y, 0.0),
            (None, Some((gear, _))) => super::lift::stance(pos, heading, gear, height),
            (None, None) => (height(pos), 0.0),
        };
        let tunnel = sim.world.car_in_tunnel(car);
        // [r34-offroad] Bumping along a gravel road or dirt track.
        let (bob, pitch, rock) = track_bob(traffic, car, *id, elapsed);
        for e in ents.iter().copied().chain(fx) {
            if let Ok((mut tf, depth)) = q.get_mut(e) {
                tf.translation = Vec3::new(pos.x, lift + 0.05 + bob + if selected { SELECTED_LIFT } else { 0.0 }, pos.y);
                // [r31-fix] A tuned bike's underglow is a pad on the road:
                // it stays flat while the bike leans over it.
                let lean = if Some(e) == fx { 0.0 } else { lean + rock };
                tf.rotation = Quat::from_rotation_y(-heading) * Quat::from_rotation_z(slope) * Quat::from_rotation_x(lean) * Quat::from_rotation_z(pitch);
                if let Some(mut d) = depth.filter(|d| d.0 != tunnel) {
                    d.0 = tunnel;
                }
            }
        }
    }
    // [r19-port2] Remember this frame's lorries at the port's bays (a car
    // not seen this frame is dropped).
    {
        let mut next: HashMap<CarId, (Vec3, nd_sim::BuildingId, Option<f32>)> = HashMap::new();
        for (id, seen) in quay_seen {
            if let Some((from, d)) = seen {
                let hold0 = quay_hold.iter().find(|(c, _)| *c == id).map(|x| x.1);
                next.insert(id, (from, d, hold0));
            }
        }
        vr.quay_bays = next;
    }
    // Akira light trails: the tail lamp's recent path, in world space.
    if !vr.trails.is_empty() {
        let w = &sim.world;
        let ids: Vec<CarId> = vr.trails.keys().copied().collect();
        for id in ids {
            let Some(car) = traffic.cars.get(id) else { continue };
            let (pos, heading) = vr.poses.get(&id).map_or_else(|| car.body_pose_at(f), |p| (p.centre, p.heading));
            let tail = pos - SVec2::new(heading.cos(), heading.sin()) * 1.4;
            // [r16-ground] At the car's own road (under a viaduct, not its deck).
            let p = Vec3::new(tail.x, 0.05 + w.car_height_at(car, tail), tail.y);
            let Some((_, h, pts)) = vr.trails.get_mut(&id) else { continue };
            if pts.back().is_some_and(|b| b.distance(p) < 0.35) {
                continue;
            }
            if pts.back().is_some_and(|b| b.distance(p) > 25.0) {
                pts.clear();
            }
            pts.push_back(p);
            while pts.len() > TRAIL_POINTS {
                pts.pop_front();
            }
            let mesh = trail_mesh(pts);
            if let Some(mut m) = meshes.get_mut(&*h) {
                write_trail(&mut m, &mesh);
            }
        }
    }
}

/// A watchdog for the moving cars: every few seconds, every car on the road
/// must have a body entity, visible, holding a loaded, non-empty mesh,
/// within a few meters of the car and facing the way it drives.
/// Anything else is logged with an example, since a car without a body is
/// otherwise only noticed by eye.
#[allow(clippy::type_complexity)]
pub(super) fn check_car_bodies(
    sim: Res<Sim>,
    state: Res<RenderState>,
    vr: Res<VehicleRender>,
    meshes: Res<Assets<Mesh>>,
    time: Res<Time>,
    mut next: Local<f32>,
    q: Query<(&Visibility, &Mesh3d, &Transform), With<CarTag>>,
) {
    let now = time.elapsed_secs();
    if now < *next {
        return;
    }
    *next = now + 5.0;
    let w = &sim.world;
    let (mut missing, mut hidden, mut no_mesh, mut far, mut askew) = (0, 0, 0, 0, 0);
    let mut example = None;
    for (id, car) in w.traffic.cars.iter() {
        let Some(ents) = state.cars.get(&id) else { continue };
        let bad = match q.get(ents[0]) {
            Err(_) => {
                missing += 1;
                true
            }
            Ok((vis, mesh, tf)) => {
                let h = *vis == Visibility::Hidden;
                let m = meshes.get(&mesh.0).is_none_or(|m| m.count_vertices() < 4);
                // [r19-fix1] A lorry in a depot's bay is drawn in the bay
                // (`sync_cars`), not at the kerb where the sim holds it:
                // that was "1 away from their car" every 5 s.
                let p = sim.bay_pose(id).map_or_else(|| car.body_pose_at(sim.frac()).0, |b| b.0);
                // [r47-small] (And at the port anywhere on its truck road.)
                let f = !vr.quay_bays.contains_key(&id) && SVec2::new(tf.translation.x, tf.translation.z).distance(p) > 20.0;
                // [r47-small] (Harvey: "looked like they were moving sideways".)
                let ahead = tf.rotation * Vec3::X;
                let a = vr.poses.get(&id).is_some_and(|d| SVec2::from_angle(d.facing).dot(SVec2::new(ahead.x, ahead.z)) < 0.0);
                hidden += h as usize;
                no_mesh += m as usize;
                far += f as usize;
                askew += a as usize;
                h || m || f || a
            }
        };
        if bad && example.is_none() {
            example = Some(id);
        }
    }
    if let Some(id) = example {
        warn!("car bodies: {missing} missing, {hidden} hidden, {no_mesh} without a mesh, {far} away from their car, {askew} sideways or tail first, of {} on the road (e.g. {id:?})", w.traffic.cars.len());
    }
}

/// [r34-offroad] How a vehicle on a gravel road or dirt track bumps: a lift
/// (m), a pitch and a rock (radians), from the lane's roughness, its speed
/// and the clock (each vehicle out of step with the next). Nothing on a
/// paved lane or standing still.
pub(super) fn track_bob(traffic: &nd_sim::traffic::Traffic, car: &nd_sim::Car, id: CarId, t: f32) -> (f32, f32, f32) {
    let Some(lane) = car.route.get(car.idx).and_then(|&l| traffic.net.lanes.get(l as usize)) else { return (0.0, 0.0, 0.0) };
    if !lane.track || car.v < 0.5 {
        return (0.0, 0.0, 0.0);
    }
    let k = lane.rough.clamp(0.0, 1.0) * (car.v / 8.0).clamp(0.2, 1.0);
    let ph = (slotmap::Key::data(&id).as_ffi() % 997) as f32 * 0.37;
    // Two frequencies a wheel's bounce and the body's slower heave.
    let w = t * (5.5 + car.v * 0.4) + ph;
    let bob = k * (0.035 * (w).sin().abs() + 0.02 * (w * 0.43 + 1.3).sin());
    let pitch = k * 0.018 * (w * 0.71 + 0.4).sin();
    let rock = k * 0.022 * (w * 0.53 + 2.1).sin();
    (bob, pitch, rock)
}

/// [carlife] Where a car on the road is drawn this frame: the same pose
/// and height the per-frame update gives it (`sync_cars`).
pub(super) fn car_pose(car: &nd_sim::Car, f: f32, w: &nd_sim::World) -> Transform {
    let (pos, heading) = car.body_pose_at(f);
    let lift = w.car_height_at(car, pos);
    Transform::from_translation(Vec3::new(pos.x, lift + 0.05, pos.y)).with_rotation(Quat::from_rotation_y(-heading))
}

/// Pavement delivery robots: a small generated mesh per shop livery,
/// interpolated between ticks like walkers.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_bots(
    mut commands: Commands,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut vr: ResMut<VehicleRender>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut q: Query<&mut Transform, With<BotTag>>,
) {
    let _t = crate::frame_stats::span("sync_bots");
    vr.ensure_materials(&mut materials);
    if sim.full_rebuild {
        // Bot ids are reused by a loaded world; the livery would be stale.
        for (_, ents) in vr.bots.drain() {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
    }
    let w = &sim.world;
    for (id, bot) in w.bots.bots.iter() {
        if vr.bots.contains_key(&id) {
            continue;
        }
        // [camera] Its hull in the company's color, so each shop's fleet
        // reads as its own (all grocers' robots used to share the grocery
        // livery).
        let model = nd_procgen::vehicles::robot_model(nd_sim::bots::fleet_colour(bot.shop));
        let v = vr.variant(&mut meshes, &model, &assets.palette);
        // [carlife] Spawned where it is, not at the origin (see `sync_cars`).
        let pose = Transform::from_translation(Vec3::new(bot.pos.x, 0.16, bot.pos.y)).with_rotation(Quat::from_rotation_y(-bot.heading));
        // [r45-polish] (It turns by its wheels' speeds: none of them steers.)
        let rolls = Rolls { trailer: None, steer: Some(0.0) };
        let mut ents = vec![
            v.spawn_body_rolling(&mut commands, vr.paint(), (pose, NotShadowCaster, BotTag, Grounded, super::lift::OnWheels(v.gear), rolls)),
            v.spawn_lights(&mut commands, mats.glow(), (pose, NotShadowCaster, NotShadowReceiver, BotTag, Grounded)),
        ];
        if let (Some(fx), Some(mat)) = (v.fx, vr.fx.clone()) {
            ents.push(commands.spawn((Mesh3d(fx), MeshMaterial3d(mat), pose, NotShadowCaster, NotShadowReceiver, BotTag, Grounded)).id());
        }
        vr.bots.insert(id, ents);
    }
    let gone: Vec<nd_sim::BotId> = vr.bots.keys().copied().filter(|id| !w.bots.bots.contains_key(*id)).collect();
    for id in gone {
        for e in vr.bots.remove(&id).unwrap_or_default() {
            commands.entity(e).despawn();
        }
    }
    let f = sim.frac();
    for (id, ents) in vr.bots.iter() {
        let Some(bot) = w.bots.bots.get(*id) else { continue };
        let (pos, heading) = bot.drawn_at(f);
        for e in ents {
            if let Ok(mut tf) = q.get_mut(*e) {
                tf.translation = Vec3::new(pos.x, 0.16, pos.y);
                tf.rotation = Quat::from_rotation_y(-heading);
            }
        }
    }
}

// ── [r18-detail] turning wheels ────────────────────────────────────────────

/// [r45-cars] On the body of a vehicle that drives (`spawn_road`): its near
/// model has no road wheels; [`roll_wheels`] adds them and turns them.
#[derive(Component, Default)]
pub(super) struct Rolls {
    /// [r31-vehicles] The trailer's body: the wheels drawn as part of the
    /// trailer ([`nd_procgen::vehicles::WheelSpot::trailer`]) turn with it.
    pub(super) trailer: Option<Entity>,
    /// The front wheels' angle, where somebody else has worked it out;
    /// otherwise it comes from how the body turns.
    pub(super) steer: Option<f32>,
}

/// A vehicle whose near model's wheels turn: the wheel entities while it is
/// near the camera (children of its body), how far around they are and the
/// steering angle.
struct Rolling {
    wheels: std::sync::Arc<Vec<(Handle<Mesh>, nd_procgen::vehicles::WheelSpot, u32)>>,
    spawned: Vec<Entity>,
    last: Option<(Vec3, f32)>,
    spin: f32,
    steer: f32,
    /// [r23-fix] The turning drum, its entity while near and how far round.
    drum: Option<Drum>,
    drum_e: Option<Entity>,
    turn: f32,
}

/// [r18-detail] The turning wheels, by the body they are on.
#[derive(Resource, Default)]
pub(crate) struct WheelRender {
    rolling: HashMap<Entity, Rolling>,
    /// Wheel entities out now.
    pub(crate) out: usize,
}

impl WheelRender {
    /// [r45-cars] The wheel entities out now on a body, and the near model's
    /// wheels they were spawned from, in the same order (a turning drum
    /// after them).
    #[allow(clippy::type_complexity)]
    pub(super) fn wheels_of(&self, body: Entity) -> Option<(&[Entity], Vec<Handle<Mesh>>)> {
        self.rolling.get(&body).map(|r| (r.spawned.as_slice(), r.wheels.iter().map(|w| w.0.clone()).chain(r.drum.iter().map(|d| d.mesh.clone())).collect()))
    }
}

/// Steering angle from the turn rate: a wheelbase `l` turning `dyaw`
/// radians over `ds` metres has its front wheels at `atan(l dyaw / ds)`,
/// held to a real lock.
pub(super) fn steer_angle(l: f32, dyaw: f32, ds: f32) -> f32 {
    if ds.abs() < 1e-3 {
        return 0.0;
    }
    (l * dyaw / ds).atan().clamp(-LOCK, LOCK)
}

/// The yaw (about +Y) of a rotation, as `Quat::from_rotation_y` takes it.
pub(super) fn yaw_of(q: Quat) -> f32 {
    let f = q * Vec3::X;
    (-f.z).atan2(f.x)
}

/// [r18-detail] Turn the near wheels of the vehicles that drive: they
/// spin with the distance driven (backwards when reversing) and the front
/// ones steer. Wheel entities exist only for vehicles within the near
/// model's range (and a margin) of the camera; the near body is drawn
/// without its wheels ([`Rolls`]).
#[allow(clippy::too_many_arguments)]
pub(super) fn roll_wheels(
    mut commands: Commands,
    vr: Res<VehicleRender>,
    looks: Res<super::near_cars::NearCars>,
    mut wr: ResMut<WheelRender>,
    time: Res<Time>,
    camera: Query<&GlobalTransform, With<Camera3d>>,
    bodies: Query<(Entity, &Transform, &CloseUp, &Rolls, Option<&Driven>), Without<WheelTag>>,
    mut wheels: Query<&mut Transform, With<WheelTag>>,
) {
    let _t = crate::frame_stats::span("roll_wheels");
    let paint = vr.paint();
    let eye = camera.iter().next().map(|g| g.translation());
    let range = near_range();
    let (show, drop) = (range.end + 15.0, range.end + 40.0);
    let st = &mut *wr;
    st.rolling.retain(|e, _| bodies.contains(*e));
    let dt = time.delta_secs().clamp(0.0, 0.1);
    let mut out = 0;
    for (body, tf, up, rolls, driven) in &bodies {
        let dist = eye.map_or(f32::MAX, |e| e.distance(tf.translation));
        if dist > drop {
            for e in st.rolling.remove(&body).into_iter().flat_map(|r| r.spawned) {
                commands.entity(e).despawn();
            }
            continue;
        }
        let r = match st.rolling.entry(body) {
            std::collections::hash_map::Entry::Occupied(r) => r.into_mut(),
            std::collections::hash_map::Entry::Vacant(r) => {
                let Some(n) = looks.have(&up.key).filter(|n| !n.wheels.is_empty()) else { continue };
                r.insert(Rolling { wheels: n.wheels.clone(), spawned: Vec::new(), last: None, spin: 0.0, steer: 0.0, drum: n.drum.clone(), drum_e: None, turn: 0.0 })
            }
        };
        // [r31-vehicles] (PT31-4) The front wheels point along the path: the
        // steering model's angle (`vehicle_pose`), where it posed the vehicle.
        let posed = driven.and_then(|d| vr.poses.get(&d.0)).map(|p| -p.steer).or(rolls.steer);
        if let Some(a) = posed {
            r.steer = a.clamp(-LOCK, LOCK);
        }
        // How far it went along its nose, and how much it turned.
        let yaw = yaw_of(tf.rotation);
        if let Some((p, y)) = r.last {
            let d = tf.translation - p;
            let fwd = tf.rotation * Vec3::X;
            let ds = Vec2::new(d.x, d.z).dot(Vec2::new(fwd.x, fwd.z));
            // A jump (a load, a move to a bay) is not a drive.
            if d.length() < 8.0 {
                let mut dyaw = yaw - y;
                if dyaw > std::f32::consts::PI {
                    dyaw -= std::f32::consts::TAU;
                } else if dyaw < -std::f32::consts::PI {
                    dyaw += std::f32::consts::TAU;
                }
                let (lo, hi) = r.wheels.iter().fold((f32::MAX, f32::MIN), |(lo, hi), w| (lo.min(w.1.centre.x), hi.max(w.1.centre.x)));
                let rad = r.wheels.first().map_or(0.35, |w| w.1.radius).max(0.1);
                r.spin = (r.spin - ds / rad).rem_euclid(std::f32::consts::TAU);
                // [r23-fix] The drum turns while the lorry moves.
                if ds.abs() > 1e-3 {
                    r.turn = (r.turn + DRUM_TURN * dt).rem_euclid(std::f32::consts::TAU);
                }
                // Eased, so a jerky tick does not flick the wheels.
                if ds.abs() > 1e-3 && posed.is_none() {
                    let want = steer_angle((hi - lo).max(1.0), dyaw, ds);
                    r.steer += (want - r.steer) * (dt * 6.0).min(1.0);
                }
            }
        }
        r.last = Some((tf.translation, yaw));
        if r.spawned.is_empty() {
            if dist > show {
                continue;
            }
            for (mesh, spot, tris) in r.wheels.iter() {
                // [r31-fix] By where the wheel was drawn, not by which side
                // of the kingpin it sits: a tractor's drive axle is just
                // behind its kingpin and stays on the tractor.
                let on = rolls.trailer.filter(|_| spot.trailer).unwrap_or(body);
                r.spawned.push(super::fresh_children::spawn_on(&mut commands, on, (Mesh3d(mesh.clone()), MeshMaterial3d(paint.clone()), Transform::from_translation(spot.centre), NotShadowCaster, near_visibility(), CarDetail(*tris), WheelTag)));
            }
            // [r23-fix] The drum, a child like the wheels (it goes with them).
            if let Some(d) = &r.drum {
                let e = super::fresh_children::spawn_on(&mut commands, body, (Mesh3d(d.mesh.clone()), MeshMaterial3d(paint.clone()), Transform::from_translation(d.centre), NotShadowCaster, near_visibility(), CarDetail(d.tris), WheelTag));
                r.spawned.push(e);
                r.drum_e = Some(e);
            }
        }
        out += r.spawned.len();
        let spin = Quat::from_rotation_z(r.spin);
        let steer = Quat::from_rotation_y(r.steer) * spin;
        for (e, (_, spot, _)) in r.spawned.iter().zip(r.wheels.iter()) {
            if let Ok(mut t) = wheels.get_mut(*e) {
                t.rotation = if spot.steer { steer } else { spin };
            }
        }
        if let (Some(e), Some(d)) = (r.drum_e, &r.drum) {
            if let Ok(mut t) = wheels.get_mut(e) {
                t.rotation = Quat::from_axis_angle(d.axis, r.turn);
            }
        }
    }
    st.out = out;
}

/// [r18-detail] A turning road wheel (a child of its vehicle's body).
#[derive(Component)]
pub(crate) struct WheelTag;

#[cfg(test)]
mod wheel_tests {
    use super::*;

    #[test]
    fn yaw_round_trips_and_the_wheels_steer_into_the_turn() {
        for a in [-2.5f32, -0.4, 0.0, 0.7, 3.0] {
            assert!((yaw_of(Quat::from_rotation_y(a)) - a).abs() < 1e-4, "{a}");
        }
        // Turning left (yaw up) going forward steers left; reversing, the other way.
        assert!(steer_angle(2.6, 0.05, 1.0) > 0.0);
        assert!(steer_angle(2.6, 0.05, -1.0) < 0.0);
        assert_eq!(steer_angle(2.6, 0.05, 0.0), 0.0);
        assert!(steer_angle(2.6, 3.0, 0.1) <= LOCK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r47-small] One that turns in at a gate drives there: the axle that does not steer
    /// rolls the way the vehicle points, all the way from the curb to the lot.
    #[test]
    fn one_turning_in_at_a_gate_goes_where_it_points() {
        use nd_sim::BodyType::*;
        for body in [Sedan, DeliveryVan, PanelTruck, GarbageTruck, Semi] {
            let model = nd_sim::VehicleModel { body, ..default() };
            let gear = nd_procgen::vehicles::vehicle_mesh_with(&nd_procgen::vehicles::variant_key(&model), &nd_procgen::Palette::default()).gear;
            let rig = Rig { gear, nose: gear.front + 1.0, v: 0.0, bike: false };
            // As the simulation sends them in, and to the other side.
            for to in [Vec2::new(9.0, 14.0), Vec2::new(8.0, 20.0), Vec2::new(11.0, 22.0), Vec2::new(8.0, -20.0)] {
                let way = TurnIn::new(Vec2::ZERO, 0.0, to, &rig);
                let secs = way.length() / 3.5;
                let (mut body, mut slid) = (Follow::straight(Vec2::ZERO, 0.0, &rig).starts_anew(), 0.0);
                let axle = |f: &Follow| f.centre + Vec2::from_angle(f.heading) * gear.rear;
                for k in 1..=(secs * 60.0).ceil() as usize {
                    let was = body;
                    let now = (k as f32 / (secs * 60.0)).min(1.0);
                    body = Follow::along(Some(&was), &Way { step: 0, behind: 0.0, legs: secs * 2.0, now: now * secs * 2.0, at: |x| way.at(x / (secs * 2.0)) }, &rig, 1.0 / 60.0);
                    slid += (axle(&body) - axle(&was)).perp_dot(Vec2::from_angle((body.heading + was.heading) * 0.5)).abs();
                }
                assert!(body.nose.distance(to) < 0.1, "{:?} to {to}: it ends at {}", model.body, body.nose);
                assert!(slid < 0.5, "{:?} to {to}: its rear slides {slid:.1} m sideways on {:.0} m", model.body, way.length());
            }
        }
    }

    /// [r45-cars] While the sim runs on its thread a variant the city has
    /// not driven before is built beside the frame, once, and is whole when
    /// it is ready; without the thread it is built in the frame.
    #[test]
    fn a_new_variant_is_built_beside_the_frame() {
        let (mut vr, mut meshes, pal) = (VehicleRender::default(), Assets::<Mesh>::default(), nd_procgen::Palette::default());
        let model = |body| nd_sim::VehicleModel { body, ..default() };
        let mut sim = Sim::new();
        assert!(vr.ready(&sim, &mut meshes, &model(nd_sim::BodyType::Sedan), &pal) && vr.jobs.is_empty());
        sim.paused = false;
        for _ in 0..1000 {
            sim.advance(1.0);
            if sim.world.threaded() {
                break;
            }
        }
        let suv = model(nd_sim::BodyType::Suv);
        assert!(!vr.ready(&sim, &mut meshes, &suv, &pal), "built in the frame");
        assert!(vr.variants.is_empty() && vr.jobs.len() == 1);
        while !vr.ready(&sim, &mut meshes, &suv, &pal) {
            assert_eq!(vr.jobs.len(), 1);
            std::thread::yield_now();
        }
        assert!(vr.jobs.is_empty() && vr.variants.len() == 1);
        let v = vr.variant(&mut meshes, &suv, &pal);
        for h in [&v.body, &v.lights] {
            assert!(meshes.get(h).is_some_and(|m| m.count_vertices() > 0));
        }
    }
}
