//! [r45-cars] The vehicles beside the camera: real gaps, clear windows with
//! a cabin behind them, lamps with something in them, and the people the
//! sim has aboard: in the seats of a car, astride a motorcycle.
//!
//! Every body and lamp entity a vehicle is drawn with (`vehicles.rs`)
//! carries what it would be drawn as up close ([`CloseUp`]). Those within
//! reach of the eye are lent a closest model (`NearDetail::Close`): its
//! body, panes, lamps and standing wheels as children, cross-faded with the
//! near model, whose own range then starts where the closest one's ends.
//! They are taken back when the vehicle is out of reach again. How far a
//! vehicle is, is how far its nearest end is ([`beyond`]).
//!
//! In the sun's shadow maps a light body stands in for each
//! (`nd_procgen::vehicles::shade_of`): they show nothing finer, and every
//! cascade draws its casters once more.
//!
//! The closest models are heavy (some 45,000 triangles a car), so they are
//! built beside the frame as cars come near, kept for a while, and never
//! more than [`MOST`] are out at once: in a jam the reach shrinks smoothly
//! to that many. A vehicle nobody can see (behind the camera, in a tunnel
//! under the street) gets none and takes nobody's place; those behind the
//! camera have theirs built, for when it turns. Until one is built the near
//! model stands in.
//!
//! In the stand-in views (heat, focus, ghost: `swap.rs`) nobody looks at a
//! car's cabin: nothing is lent there.

use super::car_paint::CarPaintMaterial;
use super::look::Quality;
use super::people::kept_look;
use super::swap::{SwapState, View};
use super::vehicles::{near_range, near_visibility, CarDetail, Rolls, VehicleRender, WheelRender, WheelTag};
use super::*;
use crate::camera::OrbitCamera;
use bevy::camera::primitives::{Frustum, Sphere};
use bevy::camera::visibility::RenderLayers;
use bevy::mesh::MeshTag;
use bevy::tasks::{block_on, Task};
use nd_procgen::people::{Duty, PersonKey, Stance};
use nd_procgen::people_near::{face_of, near_extras, NearKey};
use nd_procgen::vehicles::{shade_of, vehicle_mesh_near, Astride, Board, NearDetail, Seat};
use nd_sim::{CitizenId, VehicleModel};

/// How far from the eye the closest models are drawn (m), by quality.
pub(super) fn reach(q: Quality) -> f32 {
    match q {
        Quality::High => 34.0,
        Quality::Medium => 20.0,
        Quality::Low => 14.0,
    }
}

/// How much farther from the eye the middle of a vehicle `long` meters long
/// may be than a car's, for the nearest of it to be as near: every distance to
/// a vehicle in here is that to its middle, less this. (By its middle alone a
/// bus's windows were still open at its near end, 9 m closer, where the near
/// model with its dark ones came in: dots ran over them, and they went dark.)
fn beyond(long: f32) -> f32 {
    ((long - CAR) * 0.5).max(0.0)
}
/// The length of a long car (m).
const CAR: f32 = 5.4;

/// Most vehicles drawn as the closest model at once.
const MOST: usize = 28;
/// The cross-fade with the near model: the last part of the reach.
const FADE: f32 = 0.84;
/// Models are built for cars this many times the reach in use away.
const AHEAD: f32 = 1.7;
/// A vehicle this near the eye has its closest model whichever way the camera
/// looks, and one this far beside the picture (m): it may turn.
const ALWAYS: f32 = 7.0;
const BESIDE: f32 = 4.0;
/// How long the board of a bus shows each part of a long name (s).
const PAGE: f32 = 3.0;
/// Models being built at once, and kept built.
const JOBS: usize = 8;
const KEPT: usize = 48;
/// Sitters' meshes on their way at once, and kept (a rider, out in the open
/// and so of the finest parts, counts for a few).
const SITTERS_MAKING: usize = 12;
const SITTERS_KEPT: usize = 256;
const RIDER_COUNTS: usize = 4;
/// People whose looks are remembered while they ride past.
const LOOKS_KEPT: usize = 1024;

/// What an entity of a vehicle is drawn as up close.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct CloseUp {
    /// Its variant (`nd_procgen::vehicles::variant_key`).
    pub key: VehicleModel,
    pub part: Part,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Part {
    /// A body whose wheels stand (parked), and one whose wheels are turned
    /// by `roll_wheels`.
    Standing,
    Rolling,
    Lights,
    /// An articulated one's front body, trailer body, front lamps and
    /// trailer lamps (`VehicleMesh::articulated`).
    Half(u8),
    /// [r45-polish] A lamp the sim switches (`VehicleMesh::switched`): the
    /// near model's serves beside the camera too.
    Lamp(u8),
}

/// The road vehicle a body belongs to.
#[derive(Component, Clone, Copy)]
pub(super) struct Driven(pub CarId);

/// Who sits in a vehicle, on its body. Without it, it is empty: parked, on a
/// lot, in a yard.
#[derive(Component, Clone, Copy, Debug)]
pub(super) enum Aboard {
    /// The people the sim has in a road vehicle.
    Car(CarId),
    /// The crew of a unit standing on its beat; on scene they are out.
    Unit(nd_sim::UnitId),
    /// So many plain people, the same ones for the same seed: a cab waiting
    /// for a fare, the player's car, one set down for a picture.
    Plain { people: u8, seed: u64 },
}

impl Aboard {
    /// From the driver's seat on; `None` is a plain person. A wreck has nobody in
    /// it any more: they stand, or lie, beside it.
    fn people(self, w: &World) -> Vec<Option<CitizenId>> {
        match self {
            Aboard::Car(id) => w.traffic.cars.get(id).filter(|c| c.drive.crash.is_none_or(|k| !k.wrecked)).map_or(Vec::new(), |car| in_car(w, id, car)),
            Aboard::Unit(u) => w.services.units.get(u).filter(|u| u.state != nd_sim::services::UnitState::OnScene).map_or(Vec::new(), |_| crew(w, u)),
            Aboard::Plain { people, .. } => vec![None; people as usize],
        }
    }

    /// [r45-people] What they are dressed for: a unit's crew.
    fn duty(self, w: &World) -> Duty {
        let unit = match self {
            Aboard::Car(id) => w.services.unit_of_car(id),
            Aboard::Unit(u) => Some(u),
            Aboard::Plain { .. } => None,
        };
        match unit.and_then(|u| w.services.units.get(u)).map(|u| u.kind) {
            Some(nd_sim::services::UnitKind::FireEngine) => Duty::Fire,
            Some(nd_sim::services::UnitKind::PoliceCar) => Duty::Police,
            Some(nd_sim::services::UnitKind::Ambulance) => Duty::Medic,
            _ => Duty::Own,
        }
    }

    /// What the plain ones among them are picked by.
    fn seed(self) -> u64 {
        match self {
            Aboard::Car(id) => key_of(id),
            Aboard::Unit(u) => key_of(u),
            Aboard::Plain { seed, .. } => seed,
        }
    }
}

/// A unit's crew: the station's people by name, two plain ones for a station
/// with nobody on its payroll.
fn crew(w: &World, u: nd_sim::UnitId) -> Vec<Option<CitizenId>> {
    let named: Vec<Option<CitizenId>> = w.unit_crew(u).into_iter().map(Some).collect();
    if named.is_empty() { vec![None; 2] } else { named }
}

/// A part of a closest model.
#[derive(Component)]
pub(super) struct CloseTag;

type Piece = (Handle<Mesh>, u32);

/// Where somebody is in or on a closest model.
#[derive(Clone, Copy, Debug)]
enum Place {
    In(Seat),
    On(Astride),
}

impl Place {
    /// All of a model's: the driver's first.
    fn of(v: &nd_procgen::vehicles::VehicleMesh) -> Vec<Place> {
        v.seats.iter().copied().map(Place::In).chain(v.astride.map(Place::On)).collect()
    }

    fn figure(&self, key: &NearKey, stature: f32) -> MeshData {
        match self {
            Place::In(seat) => nd_procgen::person::seated(key, stature, seat),
            Place::On(bike) => nd_procgen::person::astride(key, stature, bike),
        }
    }

    fn aft(&self) -> bool {
        matches!(self, Place::In(s) if s.aft)
    }
}

/// Whether a model is a motorcycle or a scooter somebody rides: there is no
/// riding it without them.
fn ridden(places: &[Place]) -> bool {
    matches!(places, [Place::On(_), ..])
}

/// A variant's closest model as meshes.
struct CloseSet {
    body: Piece,
    lights: Piece,
    glass: Option<Piece>,
    /// Front body, trailer body, front lamps, trailer lamps, and the panes
    /// of the front and the trailer.
    halves: Option<[Piece; 6]>,
    /// What throws its shadow; an articulated one's front and trailer.
    shade: Vec<Handle<Mesh>>,
    /// Each wheel's mesh and place, as the near model lists them.
    wheels: Vec<(Handle<Mesh>, Transform, u32)>,
    places: Vec<Place>,
    board: Option<Board>,
    used: u64,
}

struct Built {
    meshes: Vec<Mesh>,
    shade: Vec<Mesh>,
    tris: Vec<u32>,
    halves: bool,
    glass: bool,
    wheels: Vec<(usize, Transform)>,
    places: Vec<Place>,
    board: Option<Board>,
}

fn build(key: &VehicleModel, pal: &nd_procgen::Palette) -> Built {
    let v = vehicle_mesh_near(key, pal, NearDetail::Close);
    // (Whoever rides it throws their own shadow, and it that of its empty twin.)
    let near = vehicle_mesh_near(&VehicleModel { boxed: if v.astride.is_some() { 1 } else { key.boxed }, ..*key }, pal, NearDetail::Near);
    let mesh = |m: &MeshData| super::mesh_util::vehicle_mesh(m, RenderAssetUsages::RENDER_WORLD);
    let shade = std::iter::once(near.body_with_wheels()).chain(near.articulated().into_iter().flat_map(|h| h.into_iter().take(2))).map(|m| mesh(&shade_of(&m))).collect();
    let mut b = Built { meshes: Vec::new(), shade, tris: Vec::new(), halves: false, glass: !v.glass.is_empty(), wheels: Vec::new(), places: Place::of(&v), board: v.board };
    let mut add = |m: &MeshData| {
        b.meshes.push(mesh(m));
        b.tris.push((m.indices.len() / 3) as u32);
        b.meshes.len() - 1
    };
    add(&v.body);
    add(&v.lights);
    add(&v.glass);
    let halves = v.articulated();
    if let Some(h) = &halves {
        for m in h {
            add(m);
        }
        let (front, back) = nd_procgen::vehicles::split_mesh(&v.glass, &v.trailer_glass);
        add(&front);
        add(&back);
    }
    let at: Vec<usize> = v.wheel_meshes.iter().map(&mut add).collect();
    let mut wheels: Vec<(usize, Transform)> = v.wheels.iter().map(|w| (at[w.mesh], Transform::from_translation(w.centre))).collect();
    if let Some(s) = &v.spinner {
        wheels.push((add(&s.mesh), Transform::from_translation(s.centre)));
    }
    b.wheels = wheels;
    b.halves = halves.is_some();
    b
}

/// A vehicle lent its closest model.
struct Lent {
    part: Part,
    key: VehicleModel,
    ents: Vec<Entity>,
    /// Its near model's entity, whose range was cut short.
    near: Option<Entity>,
    sitters: Vec<(SitterKey, Entity)>,
    /// A bus's line on its board, and what it says.
    line: Option<(String, Entity)>,
    looked: f32,
}

impl Lent {
    fn beyond(&self) -> f32 {
        beyond(nd_procgen::vehicles::model_length(&self.key))
    }

    /// All that was spawned for it.
    fn all(&self) -> impl Iterator<Item = Entity> + '_ {
        self.ents.iter().copied().chain(self.sitters.iter().map(|s| s.1)).chain(self.line.iter().map(|l| l.1))
    }
}

/// Who sits where: the look, the height in centimeters, the vehicle and the
/// seat in it.
type SitterKey = (NearKey, u8, VehicleModel, u8);

#[derive(Resource, Default)]
pub(super) struct CloseCars {
    sets: HashMap<VehicleModel, CloseSet>,
    jobs: HashMap<VehicleModel, Task<Built>>,
    lent: HashMap<Entity, Lent>,
    sitters: HashMap<SitterKey, (Handle<Mesh>, u64)>,
    making: HashMap<SitterKey, Task<Mesh>>,
    /// What the bodies that throw their shadows are drawn in: from both
    /// sides, or the sun that comes in at a window would leave through the
    /// inside of the door across.
    caster: Option<Handle<StandardMaterial>>,
    /// The reach in use (m): [`reach`], or less where many cars stand.
    now: f32,
    frame: u64,
    looks: HashMap<CitizenId, super::people::KeptLook>,
    /// For `status`: closest models out, their triangles.
    pub(super) out: usize,
    pub(super) triangles: usize,
}

/// The closest model's range at a reach of `r` for a vehicle `x` [`beyond`]
/// a car.
fn close_visibility(r: f32, x: f32) -> VisibilityRange {
    VisibilityRange { start_margin: 0.0..0.0, end_margin: r * FADE + x..r + x, use_aabb: false }
}

/// The near model's range while the closest one is out in front of it.
fn behind_visibility(r: f32, x: f32) -> VisibilityRange {
    VisibilityRange { start_margin: r * FADE + x..r + x, end_margin: near_range(), use_aabb: false }
}

/// Where the panes grow opaque, before the near model, whose glass is dark,
/// takes over (`car_paint`'s `closing`).
fn panes_close(r: f32) -> std::ops::Range<f32> {
    r * 0.58..r * FADE
}

/// A slot map's key as a number.
fn key_of<K: slotmap::Key>(k: K) -> u64 {
    k.data().as_ffi()
}

/// The number on a vehicle's plates (`car_paint` writes it). A parked one
/// carries it as a component, and it is the one it drives off with.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Number(u32);

/// The letters on a plate, as `car_paint`'s `plate` takes them from a number
/// (no I, O or Q), and those three together that no office gives out: a rude
/// word, or one a driver would not want to be read by.
const LETTERS: &[u8; 23] = b"ABCDEFGHJKLMNPRSTUVWXYZ";
const NOT_ISSUED: [&[u8; 3]; 36] = [
    b"ANL", b"ANS", b"ARS", b"ASS", b"AZZ", b"BCH", b"CKS", b"CNT", b"CUK", b"CUM", b"DCK", b"DYK", b"FAG", b"FAP", b"FCK", b"FKU", b"FUC", b"FUK", b"FUX", b"GAY", b"JAP", b"JEW", b"KKK", b"KUM", b"KYS", b"NAZ", b"NGR", b"PNS", b"RAP", b"SEX", b"SHT", b"SLT", b"SUK", b"TWT", b"VAG", b"WTF",
];
/// How many numbers there are: three letters and four digits.
const NUMBERS: u32 = 23 * 23 * 23 * 10_000;

impl Number {
    fn new(k: u64) -> Number {
        let mut n = Number((nd_sim::hash::mix2(k, 0x9_1A7E) % NUMBERS as u64) as u32);
        while NOT_ISSUED.contains(&&n.letters()) {
            n.0 = (n.0 + 1) % NUMBERS;
        }
        n
    }

    fn letters(self) -> [u8; 3] {
        [1, 23, 23 * 23].map(|k| LETTERS[(self.0 / k % 23) as usize])
    }

    pub(super) fn of_vehicle(v: nd_sim::VehicleId) -> Number {
        Number::new(key_of(v))
    }

    pub(super) fn of_cab(c: nd_sim::taxi::CabId) -> Number {
        Number::new(nd_sim::hash::mix2(key_of(c), 0xCAB))
    }

    /// Of a vehicle as it is drawn: its own if it stands somewhere, else its
    /// driver's.
    pub(super) fn of_drawn(w: &World, e: Entity, own: Option<&Number>, driven: Option<&Driven>) -> Number {
        own.copied().or(driven.map(|d| Number::on_the_road(w, d.0))).unwrap_or(Number::new(e.to_bits()))
    }

    /// As the plates of a mesh are told it.
    pub(super) fn tag(self) -> MeshTag {
        MeshTag(self.0)
    }

    /// Of a vehicle on the road: somebody's car, a cab, or any other for as
    /// long as its trip lasts.
    fn on_the_road(w: &World, id: CarId) -> Number {
        match w.traffic.cars.get(id).map(|c| (c.owned, c.errand)) {
            Some((Some(v), _)) => Number::of_vehicle(v),
            Some((_, nd_sim::Errand::Taxi(cab))) => Number::of_cab(cab),
            _ => Number::new(key_of(id)),
        }
    }
}

/// The people the sim has in a road vehicle, by seat: whoever drives it
/// first, then those who ride along. Nobody named at the wheel: a plain
/// driver (`None`).
fn in_car(w: &World, id: CarId, car: &nd_sim::Car) -> Vec<Option<CitizenId>> {
    if let Some(u) = w.services.unit_of_car(id) {
        return crew(w, u);
    }
    let driver = Some(car.citizen).filter(|c| w.citizens.contains_key(*c)).or_else(|| w.cab_driver(id)).or_else(|| w.truck_driver(id));
    let mut out = vec![driver];
    let mut ride = |c: CitizenId| {
        if Some(c) != driver && !out.contains(&Some(c)) && w.citizens.contains_key(c) {
            out.push(Some(c));
        }
    };
    if let nd_sim::Errand::Taxi(c) = car.errand {
        if let Some(nd_sim::taxi::CabJob::Fare { rider, .. }) = w.taxis.cabs.get(c).map(|c| c.job) {
            ride(rider);
        }
    }
    if let Some(b) = &car.bus {
        b.passengers.iter().copied().for_each(&mut ride);
    }
    car.occupants.iter().copied().for_each(&mut ride);
    if let Some(d) = driver {
        w.passengers_of(d).into_iter().for_each(&mut ride);
    }
    out
}

/// What the board of a bus says: the line it drives, by its name in the
/// Lines window. On its way to the depot it takes nobody.
fn line_of(w: &World, id: CarId) -> Option<String> {
    let bus = w.traffic.cars.get(id)?.bus.as_ref()?;
    if bus.next_stop == usize::MAX {
        return Some("Not in service".into());
    }
    w.transit.routes.get(bus.route).map(|r| r.name.clone())
}

/// Whether a vehicle `long` meters long at `at` is in the picture or beside
/// it, or beside the eye.
fn in_sight(view: &Frustum, eye: Vec3, at: Vec3, long: f32) -> bool {
    let around = Sphere { center: (at + Vec3::Y * 1.2).into(), radius: long * 0.5 + BESIDE };
    at.distance(eye) < ALWAYS + long * 0.5 || view.intersects_sphere(&around, false)
}

/// The vehicles within `reach` of the eye, nearest first, and whether each is
/// in sight. None on a layer the eye does not look at (`depth`: what is in a
/// tunnel is not on the street's).
fn near_eye(eye: Vec3, view: &Frustum, looks_at: Option<&RenderLayers>, reach: f32, cars: impl Iterator<Item = (Entity, Vec3, f32, Option<RenderLayers>)>) -> Vec<(f32, bool, Entity)> {
    let looks_at = looks_at.cloned().unwrap_or_default();
    let mut near: Vec<(f32, bool, Entity)> = cars
        .filter(|(_, at, long, its)| at.distance_squared(eye) < (reach + beyond(*long)).powi(2) && looks_at.intersects(&its.clone().unwrap_or_default()))
        .map(|(e, at, long, _)| (at.distance(eye) - beyond(long), in_sight(view, eye, at, long), e))
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near
}

/// A driver nobody has named: grown up, dressed for work.
fn plain_driver(seed: u64) -> (NearKey, f32) {
    let (age, class) = (24 + (nd_sim::hash::mix2(seed, 3) % 38) as u8, nd_sim::Tier::Low);
    let look = nd_sim::looks::Appearance::of_seed(seed, age, class);
    let base = nd_procgen::people::person_key(&look, age, class, false);
    (NearKey { base, extras: near_extras(&base, seed, age, false), face: face_of(seed) }, look.stature(age))
}

/// Who sits where in a vehicle: the people it has aboard, each in what they
/// are dressed for. On a motorcycle there is always somebody, a plain one if
/// the sim names nobody.
fn sitters(w: &World, looks: &mut HashMap<CitizenId, super::people::KeptLook>, e: Entity, aboard: Option<Aboard>, key: VehicleModel, places: &[Place]) -> Vec<SitterKey> {
    let ridden = ridden(places);
    let Some(aboard) = aboard.or(ridden.then_some(Aboard::Plain { people: 1, seed: e.to_bits() })) else { return Vec::new() };
    let (seed, duty) = (aboard.seed(), aboard.duty(w));
    let mut people = aboard.people(w);
    if people.is_empty() && ridden {
        people.push(None);
    }
    let one = |(i, who): (usize, Option<CitizenId>)| {
        let (look, stature) = match who.and_then(|c| w.citizens.get(c).map(|x| (c, x))) {
            Some((cid, c)) => {
                let (look, new) = kept_look(c, looks.get(&cid));
                if let Some(k) = new {
                    looks.insert(cid, k);
                }
                let (base, stature) = super::people::figure_with(c, look);
                (NearKey { base, extras: near_extras(&base, c.seed, c.age, false), face: face_of(c.seed) }, stature)
            }
            None => plain_driver(nd_sim::hash::mix2(seed, 0xD21 + i as u64)),
        };
        let look = NearKey { base: PersonKey { ride: false, bike: 0, stance: Stance::Up, duty, ..look.base }, ..look };
        (look, (stature * 100.0).round() as u8, key, i as u8)
    };
    people.into_iter().take(places.len()).enumerate().map(one).collect()
}

/// A sitter's mesh, or `None` while it is being built beside the frames (each
/// is a whole person, clothes and all).
fn figure_of(have: &mut HashMap<SitterKey, (Handle<Mesh>, u64)>, making: &mut HashMap<SitterKey, Task<Mesh>>, k: &SitterKey, places: &[Place], frame: u64) -> Option<Handle<Mesh>> {
    if let Some(m) = have.get_mut(k) {
        m.1 = frame;
        return Some(m.0.clone());
    }
    if making.len() < SITTERS_MAKING && !making.contains_key(k) {
        let (k, place) = (*k, places[k.3 as usize]);
        making.insert(k, super::first_build::near_job(move || shared_mesh(&place.figure(&k.0, k.1 as f32 * 0.01), true)));
    }
    None
}

/// The panes' paint is in the picture from the start, on a triangle without
/// area. Bevy builds a look's pipeline when something is first drawn in it and
/// leaves that out of the picture until then: the first cars the eye came to
/// stood without glass (more than 12 s, on a busy machine, the first time after
/// the shader changed). Now the load card waits for it with everything else.
pub(super) fn ready_the_glass(mut commands: Commands, vr: Res<VehicleRender>, mut meshes: ResMut<Assets<Mesh>>) {
    let mut m = MeshData { positions: vec![[0.0; 3]], normals: vec![[0.0, 1.0, 0.0]], colors: vec![[0.0; 4]], uvs: vec![[0.0; 2]], indices: vec![0; 3], ..default() };
    m.set_aux(0, [0.0; 2]);
    // (Of any reach, but one that fades: the fade is part of the look.)
    let range = VisibilityRange { end_margin: 1e8..2e8, ..close_visibility(0.0, 0.0) };
    commands.spawn((Mesh3d(meshes.add(super::mesh_util::vehicle_mesh(&m, RenderAssetUsages::RENDER_WORLD))), MeshMaterial3d(vr.glass.clone().unwrap_or_default()), Transform::IDENTITY, NotShadowCaster, bevy::camera::visibility::NoFrustumCulling, range));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn sync_close_cars(
    mut commands: Commands,
    sim: Res<Sim>,
    time: Res<Time<Real>>,
    (assets, mats): (Res<GameAssets>, Res<Materials>),
    (stats, swap): (Res<RenderStats>, Res<SwapState>),
    (vr, wr, people): (Res<VehicleRender>, Res<WheelRender>, Res<super::near_people::NearPeople>),
    mut cc: ResMut<CloseCars>,
    mut meshes: ResMut<Assets<Mesh>>,
    (mut paints, mut std): (ResMut<Assets<CarPaintMaterial>>, ResMut<Assets<StandardMaterial>>),
    cams: Query<(&GlobalTransform, &Frustum, Option<&RenderLayers>), With<OrbitCamera>>,
    cars: Query<(Entity, &GlobalTransform, &CloseUp, (&InheritedVisibility, Option<&RenderLayers>), Option<&Driven>, Option<&Children>, Option<&Aboard>, Option<&Rolls>, Option<&Number>)>,
    near: Query<(), (With<CarDetail>, Without<CloseTag>, Without<WheelTag>)>,
    mut ranges: Query<&mut VisibilityRange>,
    mut wheel_meshes: Query<&mut Mesh3d, With<WheelTag>>,
) {
    let _t = crate::frame_stats::span("sync_close_cars");
    let cc = &mut *cc;
    cc.frame += 1;
    let dt = time.delta_secs().min(0.1);
    let most = if swap.view() == View::Normal { reach(stats.graphics.tier) } else { 0.0 };
    // ── the models built since ──
    let done: Vec<VehicleModel> = cc.jobs.iter().filter(|(_, j)| j.is_finished()).map(|(k, _)| *k).collect();
    for key in done {
        let (b, frame) = (block_on(cc.jobs.remove(&key).expect("a finished job")), cc.frame);
        let tris = b.tris;
        let hs: Vec<Handle<Mesh>> = b.meshes.into_iter().map(|m| meshes.add(m)).collect();
        let p = |i: usize| (hs[i].clone(), tris[i]);
        let set = CloseSet { body: p(0), lights: p(1), glass: b.glass.then(|| p(2)), halves: b.halves.then(|| [p(3), p(4), p(5), p(6), p(7), p(8)]), shade: b.shade.into_iter().map(|m| meshes.add(m)).collect(), wheels: b.wheels.iter().map(|(i, t)| (hs[*i].clone(), *t, tris[*i])).collect(), places: b.places, board: b.board, used: frame };
        cc.sets.insert(key, set);
    }
    // ── who is near ──
    let close = match cams.single() {
        Ok((eye, view, looks_at)) if most > 0.0 => {
            let shown = cars.iter().filter(|c| c.3 .0.get() && !matches!(c.2.part, Part::Lamp(_))).map(|(e, at, up, (_, its), ..)| (e, at.translation(), nd_procgen::vehicles::model_length(&up.key), its.cloned()));
            near_eye(eye.translation(), view, looks_at, most * AHEAD, shown)
        }
        _ => Vec::new(),
    };
    // Many cars: only so far that the most allowed are within it.
    let bodies = close.iter().filter(|(d, seen, e)| *seen && *d < most && cars.get(*e).is_ok_and(|c| matches!(c.2.part, Part::Standing | Part::Rolling | Part::Half(0)))).map(|x| x.0);
    let want = bodies.clone().nth(MOST).map_or(most, |d| d.max(6.0));
    let step = 14.0 * dt;
    let now = if most <= 0.0 { 0.0 } else { cc.now + (want - cc.now).clamp(-step, step * 0.5) };
    // (The ranges move in half meters: each change is written to every car.)
    let (was, r) = ((cc.now * 2.0).floor() * 0.5, (now * 2.0).floor() * 0.5);
    cc.now = now;
    if was != r {
        for l in cc.lent.values() {
            for e in l.all() {
                if let Ok(mut v) = ranges.get_mut(e) {
                    *v = close_visibility(r, l.beyond());
                }
            }
            if let Some(mut v) = l.near.and_then(|e| ranges.get_mut(e).ok()) {
                *v = behind_visibility(r, l.beyond());
            }
        }
        if let Some(mut m) = vr.glass.as_ref().and_then(|h| paints.get_mut(h)) {
            m.extension.params.mode.z = panes_close(r).start;
            m.extension.params.mode.w = panes_close(r).end;
        }
    }
    // ── taken back: gone, redrawn, out of reach or of sight ──
    let keep: HashSet<Entity> = close.iter().filter(|(d, seen, _)| *seen && *d < r + 3.0).map(|x| x.2).collect();
    let gone: Vec<Entity> = cc.lent.iter().filter(|(e, l)| !keep.contains(*e) || cars.get(**e).map_or(true, |c| c.2.key != l.key)).map(|(e, _)| *e).collect();
    for e in gone {
        let l = cc.lent.remove(&e).expect("lent");
        for c in l.all() {
            commands.entity(c).try_despawn();
        }
        if let Some(mut v) = l.near.and_then(|n| ranges.get_mut(n).ok()) {
            *v = near_visibility();
        }
        if let Some((ents, near_wheels)) = wr.wheels_of(e) {
            for (w, m) in ents.iter().zip(near_wheels) {
                if let Ok(mut on) = wheel_meshes.get_mut(*w) {
                    on.0 = m;
                }
            }
        }
    }
    // ── lent, nearest first; and the models of those coming closer, and of
    // those behind the camera after those in front of it, built ──
    let (w, frame) = (&sim.world, cc.frame);
    let made: Vec<SitterKey> = cc.making.iter().filter(|(_, t)| t.is_finished()).map(|(k, _)| *k).collect();
    for k in made {
        let mesh = block_on(cc.making.remove(&k).expect("a finished sitter"));
        cc.sitters.insert(k, (meshes.add(mesh), frame));
    }
    let paint = vr.paint();
    let (glass, glow) = (vr.glass.clone().unwrap_or_default(), mats.glow());
    let caster = cc.caster.get_or_insert_with(|| std.add(StandardMaterial { cull_mode: None, double_sided: true, ..default() })).clone();
    let (seen, unseen): (Vec<(f32, bool, Entity)>, Vec<_>) = close.iter().filter(|c| c.0 < r * AHEAD).partition(|c| c.1);
    for (d, seen, e) in seen.into_iter().chain(unseen) {
        let Ok((_, _, up, _, driven, children, aboard, _, number)) = cars.get(e) else { continue };
        let Some(set) = cc.sets.get_mut(&up.key) else {
            if cc.jobs.len() < JOBS && !cc.jobs.contains_key(&up.key) {
                let (key, pal) = (up.key, assets.palette.clone());
                cc.jobs.insert(key, super::first_build::near_job(move || build(&key, &pal)));
            }
            continue;
        };
        set.used = cc.frame;
        if cc.lent.contains_key(&e) {
            continue;
        }
        // (Whoever is on a motorcycle can be seen from everywhere: it stays
        // the near model with its painted rider until theirs is built.)
        if ridden(&set.places) && matches!(up.part, Part::Standing | Part::Rolling) {
            let who = sitters(w, &mut cc.looks, e, aboard.copied(), up.key, &set.places);
            if !who.iter().all(|k| figure_of(&mut cc.sitters, &mut cc.making, k, &set.places, frame).is_some()) {
                continue;
            }
        }
        if !seen || d > r {
            continue;
        }
        // (Its near model hangs on it first: that is what it fades into.)
        let near = children.and_then(|c| c.iter().find(|c| near.contains(*c)));
        if near.is_none() {
            continue;
        }
        let mut ents = Vec::new();
        let tag = Number::of_drawn(w, e, number, driven).tag();
        let x = beyond(nd_procgen::vehicles::model_length(&up.key));
        let range = close_visibility(r, x);
        let mut solid = |commands: &mut Commands, p: &Piece, at: Transform| {
            ents.push(commands.spawn((Mesh3d(p.0.clone()), MeshMaterial3d(paint.clone()), at, tag.clone(), NotShadowCaster, range.clone(), CarDetail(p.1), CloseTag, ChildOf(e))).id());
        };
        let whole = match up.part {
            Part::Standing | Part::Rolling => Some(0),
            Part::Half(k @ (0 | 1)) => Some(1 + k as usize),
            _ => None,
        };
        let shade = whole.and_then(|k| set.shade.get(k)).map(|m| commands.spawn((Mesh3d(m.clone()), MeshMaterial3d(caster.clone()), Transform::IDENTITY, super::depth::sun_only(), range.clone(), CloseTag, ChildOf(e))).id());
        let pane = match up.part {
            Part::Standing | Part::Rolling => {
                solid(&mut commands, &set.body, Transform::IDENTITY);
                if up.part == Part::Standing {
                    for (m, at, t) in &set.wheels {
                        solid(&mut commands, &(m.clone(), *t), *at);
                    }
                }
                set.glass.as_ref()
            }
            Part::Half(k @ (0 | 1)) => set.halves.as_ref().map(|h| {
                solid(&mut commands, &h[k as usize], Transform::IDENTITY);
                &h[4 + k as usize]
            }),
            Part::Lights | Part::Half(_) | Part::Lamp(_) => {
                let p = match up.part {
                    Part::Half(k) => set.halves.as_ref().map(|h| &h[k as usize]),
                    _ => Some(&set.lights),
                };
                if let Some(p) = p {
                    ents.push(commands.spawn((Mesh3d(p.0.clone()), MeshMaterial3d(glow.clone()), Transform::IDENTITY, NotShadowCaster, NotShadowReceiver, range.clone(), CarDetail(p.1), CloseTag, ChildOf(e))).id());
                }
                None
            }
        };
        ents.extend(shade);
        if let Some(p) = pane.filter(|p| p.1 > 0) {
            let tag = MeshTag((x * 100.0).round() as u32);
            ents.push(commands.spawn((Mesh3d(p.0.clone()), MeshMaterial3d(glass.clone()), Transform::IDENTITY, tag, NotShadowCaster, range.clone(), CarDetail(p.1), CloseTag, ChildOf(e))).id());
        }
        if let Some(mut v) = near.and_then(|n| ranges.get_mut(n).ok()) {
            *v = behind_visibility(r, x);
        }
        cc.lent.insert(e, Lent { part: up.part, key: up.key, ents, near, sitters: Vec::new(), line: None, looked: 1e9 });
    }
    // ── the turning wheels, a bus's line, and who is aboard ──
    for (e, l) in cc.lent.iter_mut() {
        if !matches!(l.part, Part::Standing | Part::Rolling | Part::Half(0)) {
            continue;
        }
        let Ok((driven, aboard, trailer)) = cars.get(*e).map(|c| (c.4, c.6, c.7.and_then(|r| r.trailer))) else { continue };
        let Some(set) = cc.sets.get(&l.key) else { continue };
        let x = l.beyond();
        if let Some((ents, _)) = wr.wheels_of(*e) {
            for (on, (m, ..)) in ents.iter().zip(set.wheels.iter()) {
                if let Ok(mut have) = wheel_meshes.get_mut(*on) {
                    if have.0 != *m {
                        have.0 = m.clone();
                    }
                }
            }
        }
        l.looked += dt;
        let ridden = ridden(&set.places);
        let Some(skin) = (if ridden { people.outdoors() } else { people.indoors.as_ref() }) else { continue };
        if l.looked < 0.5 || set.places.is_empty() {
            continue;
        }
        l.looked = 0.0;
        if let (Some(board), Some(d)) = (&set.board, driven) {
            let line = line_of(w, d.0).map(|name| {
                let mut pages = board.pages(&name);
                pages.swap_remove((time.elapsed_secs() / PAGE) as usize % pages.len())
            });
            if line.as_ref() != l.line.as_ref().map(|l| &l.0) {
                if let Some((_, old)) = l.line.take() {
                    commands.entity(old).try_despawn();
                }
                l.line = line.map(|text| {
                    let m = meshes.add(shared_mesh(&board.says(&text), false));
                    let s = commands.spawn((Mesh3d(m), MeshMaterial3d(glow.clone()), Transform::IDENTITY, NotShadowCaster, NotShadowReceiver, close_visibility(r, x), CloseTag, ChildOf(*e))).id();
                    (text, s)
                });
            }
        }
        let want = sitters(w, &mut cc.looks, *e, aboard.copied(), l.key, &set.places);
        if want.len() == l.sitters.len() && want.iter().zip(&l.sitters).all(|(a, b)| *a == b.0) {
            continue;
        }
        let found: Vec<(SitterKey, Option<Handle<Mesh>>)> = want.into_iter().map(|k| (k, figure_of(&mut cc.sitters, &mut cc.making, &k, &set.places, frame))).collect();
        if found.iter().any(|f| f.1.is_none()) {
            l.looked = 1e9;
            // (Nobody gets off a motorcycle before the next one is there.)
            if ridden && !l.sitters.is_empty() {
                continue;
            }
        }
        let mut now = Vec::new();
        for (k, mesh) in found {
            if let Some(i) = l.sitters.iter().position(|s| s.0 == k) {
                now.push(l.sitters.swap_remove(i));
                continue;
            }
            let Some(mesh) = mesh else { continue };
            // (In the back half of a bendy bus they turn with it.)
            let on = trailer.filter(|_| set.places[k.3 as usize].aft()).unwrap_or(*e);
            let mut s = commands.spawn((Mesh3d(mesh), MeshMaterial3d(skin.clone()), Transform::IDENTITY, close_visibility(r, x), CloseTag, ChildOf(on)));
            if !ridden {
                s.insert(NotShadowCaster);
            }
            now.push((k, s.id()));
        }
        for (_, old) in std::mem::replace(&mut l.sitters, now) {
            commands.entity(old).try_despawn();
        }
    }
    // ── what has not been used the longest goes ──
    while cc.sets.len() > KEPT {
        let old = cc.sets.iter().filter(|(_, s)| s.used < frame).min_by_key(|(_, s)| s.used).map(|(k, _)| *k);
        let Some(k) = old else { break };
        cc.sets.remove(&k);
    }
    if cc.sitters.keys().map(|k| if k.2.body.two_wheeler() { RIDER_COUNTS } else { 1 }).sum::<usize>() > SITTERS_KEPT {
        let out: HashSet<SitterKey> = cc.lent.values().flat_map(|l| l.sitters.iter().map(|s| s.0)).collect();
        cc.sitters.retain(|k, m| out.contains(k) || m.1 + 600 > frame);
    }
    if cc.looks.len() > LOOKS_KEPT {
        let aboard: HashSet<CitizenId> = cc.lent.keys().filter_map(|e| cars.get(*e).ok()?.6).flat_map(|a| a.people(w)).flatten().collect();
        cc.looks.retain(|c, _| aboard.contains(c));
    }
    cc.out = cc.lent.values().filter(|l| !matches!(l.part, Part::Lights | Part::Half(2 | 3))).count();
    cc.triangles = cc.lent.values().filter_map(|l| cc.sets.get(&l.key)).map(|s| s.body.1 as usize).sum();
}

#[cfg(test)]
mod tests {
    use super::super::switch_lamps::tests::{cab, street, unit};
    use super::*;
    use nd_sim::services::UnitState;
    use nd_sim::taxi::CabJob;

    fn people(w: &mut World, n: u64) -> Vec<CitizenId> {
        (0..n).map(|k| w.citizens.insert(nd_sim::Citizen::newcomer(format!("Rider {k}"), 40 + k, 30, None, None, SVec2::ZERO, 0))).collect()
    }

    /// The person the sim has at the wheel comes first, whoever rides along
    /// after them, nobody twice; a car nobody is named for has a plain
    /// driver.
    #[test]
    fn the_driver_sits_first_and_nobody_twice() {
        let (mut w, cars) = street(2);
        let who = people(&mut w, 3);
        let car = &mut w.traffic.cars[cars[0]];
        car.citizen = who[1];
        car.occupants = vec![who[0], who[1], who[2], who[0]];
        assert_eq!(Aboard::Car(cars[0]).people(&w), [Some(who[1]), Some(who[0]), Some(who[2])]);
        assert_eq!(Aboard::Car(cars[1]).people(&w), [None]);
        assert_eq!(Aboard::Plain { people: 2, seed: 9 }.people(&w), [None, None]);
        // After a bump they sit there still, after a crash nobody does.
        for (wrecked, sit) in [(false, 3), (true, 0)] {
            w.traffic.cars[cars[0]].drive.crash = Some(nd_sim::traffic::CrashState { id: 1, hold: 0.0, wrecked });
            assert_eq!(Aboard::Car(cars[0]).people(&w).len(), sit);
        }
    }

    /// A cab carries its rider while the meter runs, not on the way to them.
    #[test]
    fn a_rider_sits_in_the_cab_while_the_meter_runs() {
        let (mut w, cars) = street(1);
        let rider = people(&mut w, 1)[0];
        let id = cab(&mut w, cars[0], CabJob::Pickup { rider });
        assert_eq!(Aboard::Car(cars[0]).people(&w), [None]);
        w.taxis.cabs[id].job = CabJob::Fare { rider, from: SVec2::ZERO };
        assert_eq!(Aboard::Car(cars[0]).people(&w), [None, Some(rider)]);
    }

    /// Somebody's car and a cab drive with the number they are parked with,
    /// and no two have the same.
    #[test]
    fn a_car_drives_off_with_the_number_it_was_parked_with() {
        let (mut w, cars) = street(3);
        let mine = slotmap::SlotMap::<nd_sim::VehicleId, ()>::with_key().insert(());
        w.traffic.cars[cars[0]].owned = Some(mine);
        let id = cab(&mut w, cars[1], CabJob::Idle);
        let on = |k: usize| Number::on_the_road(&w, cars[k]);
        assert_eq!((on(0), on(1)), (Number::of_vehicle(mine), Number::of_cab(id)));
        assert!(on(0) != on(1) && on(1) != on(2) && on(0) != on(2));
    }

    /// No plate spells a rude word: such a number is passed over for the next
    /// one. And the letters are those the paint's shader draws.
    #[test]
    fn no_plate_spells_a_rude_word() {
        let number = |word: &[u8; 3]| Number(word.iter().rev().fold(0, |n, c| n * 23 + LETTERS.iter().position(|l| l == c).expect("a letter on plates") as u32));
        for word in NOT_ISSUED {
            assert_eq!(number(word).letters(), *word);
        }
        // (One in 338 would spell one.)
        let rude = (0..40_000).map(|k| (nd_sim::hash::mix2(k, 0x9_1A7E) % NUMBERS as u64) as u32).filter(|n| NOT_ISSUED.contains(&&Number(*n).letters())).count();
        assert!(rude > 50, "{rude}");
        assert!((0..40_000).all(|k| !NOT_ISSUED.contains(&&Number::new(k).letters())));
        // The shader's font: digits, then letters, five dots to a row from
        // the lowest bits on. Three that nothing else looks like.
        let font = super::super::car_paint::CAR_FN_SRC.split("const GLYPHS").nth(1).unwrap().split(";").next().unwrap();
        let glyphs: Vec<(u32, u32)> = font.split("vec2(").skip(1).map(|g| {
            let mut n = g.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).map(|n| n.parse().unwrap());
            (n.next().unwrap(), n.next().unwrap())
        }).collect();
        assert_eq!(glyphs.len(), 10 + LETTERS.len());
        let rows = |c: u8| {
            let g = glyphs[10 + LETTERS.iter().position(|l| *l == c).unwrap()];
            [0, 1, 2, 3, 4, 5].map(|y| g.0 >> (5 * y) & 31).into_iter().chain([g.1]).map(|r| (0..5).rev().map(|x| if r >> x & 1 == 1 { '#' } else { '.' }).collect::<String>()).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(rows(b'E'), "##### #.... #.... ####. #.... #.... #####");
        assert_eq!(rows(b'T'), "##### ..#.. ..#.. ..#.. ..#.. ..#.. ..#..");
        assert_eq!(rows(b'X'), "#...# #...# .#.#. ..#.. .#.#. #...# #...#");
    }

    /// A bus shows the line it drives, by its name; on its way home nobody's.
    /// Nothing else has one.
    #[test]
    fn a_bus_shows_the_line_it_drives() {
        let (mut w, cars) = street(2);
        let route = w.add_bus_route();
        w.transit.routes[route].name = "Harbor Loop".into();
        let bus = nd_sim::traffic::Bus { route, next_stop: 0, passengers: vec![], to_depot: false, retiring: false, depot: Default::default() };
        w.traffic.cars[cars[0]].bus = Some(bus);
        assert_eq!(line_of(&w, cars[0]).as_deref(), Some("Harbor Loop"));
        w.traffic.cars[cars[0]].bus.as_mut().unwrap().next_stop = usize::MAX;
        assert_eq!(line_of(&w, cars[0]).as_deref(), Some("Not in service"));
        assert_eq!(line_of(&w, cars[1]), None);
    }

    /// The closest models go to vehicles somebody could see: none behind the
    /// camera, but those right beside the eye, and none in a tunnel under the
    /// street. (All within reach had one, and in a jam those nobody saw took
    /// the places of those in the picture.)
    #[test]
    fn a_car_nobody_can_see_gets_no_closest_model() {
        let eye = Vec3::new(1000.0, 1.7, -500.0);
        // Looking along +x.
        let camera = GlobalTransform::from(Transform::from_translation(eye).looking_to(Vec3::X, Vec3::Y));
        let lens = PerspectiveProjection { fov: 0.8, aspect_ratio: 1.8, ..default() };
        let view = bevy::camera::CameraProjection::compute_frustum(&lens, &camera);
        let below = super::super::depth::below().0;
        let near = |looks_at: Option<&RenderLayers>, at: Vec3, its: Option<RenderLayers>| near_eye(eye, &view, looks_at, 40.0, std::iter::once((Entity::PLACEHOLDER, eye.with_y(0.0) + at, 4.5, its))).first().map(|n| n.1);
        assert_eq!(near(None, Vec3::new(20.0, 0.0, 0.0), None), Some(true), "ahead");
        assert_eq!(near(None, Vec3::new(20.0, 0.0, 17.0), None), Some(true), "just beside the picture");
        assert_eq!(near(None, Vec3::new(-20.0, 0.0, 0.0), None), Some(false), "behind");
        assert_eq!(near(None, Vec3::new(2.0, 0.0, 25.0), None), Some(false), "far off to the side");
        assert_eq!(near(None, Vec3::new(-5.0, 0.0, 2.0), None), Some(true), "right behind the eye");
        assert_eq!(near(None, Vec3::new(45.0, 0.0, 0.0), None), None, "out of reach");
        assert_eq!(near(None, Vec3::new(20.0, -7.0, 0.0), Some(below.clone())), None, "in the tunnel under the street");
        assert_eq!(near(Some(&below), Vec3::new(20.0, 0.0, 0.0), Some(below.clone())), Some(true), "in the Underground view");
        assert_eq!(near(Some(&below), Vec3::new(20.0, 0.0, 0.0), None), None, "on the street over it");
    }

    /// A bus is as near as its nearest end: it has its closest model where a
    /// car beside that end would, no vehicle gives way to its near model while
    /// one of its windows is open, and a car's reach is what it was.
    #[test]
    fn a_long_vehicle_is_as_near_as_its_nearest_end() {
        use super::super::street_mirror::tests::{empty_land, worked_out};
        let (eye, r) = (Vec3::new(0.0, 1.7, 0.0), 20.0 / FADE);
        let all = nd_procgen::vehicles::catalogue();
        let mut long: Vec<f32> = all.iter().map(|m| nd_procgen::vehicles::model_length(m)).collect();
        long.sort_by(f32::total_cmp);
        long.dedup();
        assert!(long.len() > 10 && long[long.len() - 1] > 16.0);
        for l in &long {
            let x = beyond(*l);
            assert!(l * 0.5 - x <= CAR * 0.5 + 1e-4 && (*l > CAR || x == 0.0), "{l} m long: {x}");
            assert_eq!(close_visibility(r, x).end_margin, behind_visibility(r, x).start_margin);
        }
        // (The shader of the test closes panes from 10 to 20 m: as they do at
        // a reach whose fade begins at 20.)
        assert!((panes_close(r).end - 20.0).abs() < 1e-3);
        let at = |l: f32, k: f32| close_visibility(r, beyond(l)).end_margin.start * k;
        let given: Vec<Vec4> = long.iter().flat_map(|l| [Vec4::new(at(*l, 1.0), 0.0, 0.0, beyond(*l)), Vec4::new(9.9 + beyond(*l), 0.0, 0.0, beyond(*l))]).collect();
        let shut = worked_out(&empty_land(), true, "found[i] = vec4(closing(vec3(0.0), given[i].xyz, u32(round(given[i].w * 100.0))));", &given, given.len(), 1);
        for (l, s) in long.iter().zip(shut.chunks_exact(8)) {
            assert!(s[0] > 0.999 && s[4] == 0.0, "{l} m long: {s:?}");
        }
        // Ahead of the camera: an 18 m bus whose near end is where a car's is.
        let camera = GlobalTransform::from(Transform::from_translation(eye).looking_to(Vec3::X, Vec3::Y));
        let lens = PerspectiveProjection { fov: 0.8, aspect_ratio: 1.8, ..default() };
        let view = bevy::camera::CameraProjection::compute_frustum(&lens, &camera);
        let cars = [(1, 31.0, 4.6), (2, 36.0, 18.0), (3, 36.0, 4.6)].map(|(k, x, l)| (Entity::from_raw_u32(k).unwrap(), Vec3::new(x, 0.0, 0.0), l, None));
        let near: Vec<u32> = near_eye(eye, &view, None, 34.0, cars.into_iter()).iter().map(|n| n.2.index_u32()).collect();
        assert_eq!(near, [2, 1], "the bus first, and no car past the reach");
    }

    /// A unit has a crew aboard on the road and on its beat; on scene they
    /// are out at work.
    #[test]
    fn a_crew_is_aboard_until_it_is_at_work() {
        let (mut w, cars) = street(1);
        let driving = unit(&mut w, nd_sim::UnitKind::FireEngine, UnitState::Responding, Some(cars[0]));
        assert!(!Aboard::Car(cars[0]).people(&w).is_empty());
        let standing = unit(&mut w, nd_sim::UnitKind::PoliceCar, UnitState::Patrol, None);
        assert!(!Aboard::Unit(standing).people(&w).is_empty());
        for u in [driving, standing] {
            w.services.units[u].state = UnitState::OnScene;
            assert!(Aboard::Unit(u).people(&w).is_empty());
        }
    }

    /// The panes' pipeline is asked for from the start, by something alike in
    /// all that makes one: the same paint, corners with the same attributes,
    /// a range that fades. (It used to be asked for by the first closest car,
    /// which stood without glass until it was built.)
    #[test]
    fn the_glass_is_ready_before_the_first_car() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Mesh>().init_asset::<CarPaintMaterial>().init_asset::<Image>();
        app.insert_resource(GameAssets::for_tests()).init_resource::<VehicleRender>();
        app.add_systems(Startup, (super::super::car_paint::setup_car_paint, ready_the_glass).chain());
        app.update();
        let glass = app.world().resource::<VehicleRender>().glass.clone().expect("the panes' paint");
        let mut q = app.world_mut().query_filtered::<(&Mesh3d, &MeshMaterial3d<CarPaintMaterial>, &VisibilityRange), With<bevy::camera::visibility::NoFrustumCulling>>();
        let (mesh, paint, range) = q.single(app.world()).expect("one stand-in pane");
        let attributes = |m: &Mesh| m.attributes().map(|(a, _)| a.id).collect::<Vec<_>>();
        let car = build(&VehicleModel::default(), &app.world().resource::<GameAssets>().palette);
        assert_eq!(attributes(app.world().resource::<Assets<Mesh>>().get(&mesh.0).expect("its mesh")), attributes(&car.meshes[2]));
        assert_eq!(paint.0, glass);
        assert!(!range.is_abrupt() && !close_visibility(20.0, 0.0).is_abrupt() && range.end_margin.start > 1e6);
    }
}
