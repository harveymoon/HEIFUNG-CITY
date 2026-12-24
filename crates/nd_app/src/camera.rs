//! Two cameras in one: an orbit camera for planning and a first-person walk
//! mode for standing on the pavement. Tab switches between them. Also owns
//! the cursor-to-ground projection used by the tools.

use bevy::camera::Hdr;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::chase::{clear_ground, Chase, Cut, Nudge, Subject, SubjectKind};
use crate::nav::{left_drag_role, north_of, orbit_keys, walk_keys, KeyCaptures, LeftDrag, NavInput, NavMove, NavPad, NavRemote, NavSettings, TAP_SECS};
use crate::overlay::shapes::lerp_angle;
use crate::sim::{Sim, SimSet};
use crate::tools::Selection;
use crate::ui::UiFlags;
use nd_sim::Tier;
use rand::seq::IndexedRandom;

#[derive(Component)]
pub struct OrbitCamera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    /// [r25-camwalk] (P25-1) How far the eye is raised now to see the
    /// target over a hill between them (`sight_floor`), eased so it does not
    /// jump; the angles and distance stay as the player set them.
    pub lift: f32,
}

/// Which camera the player is using. The UI and the tools read this.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum CameraMode {
    #[default]
    Orbit,
    Walk,
    /// [r5-drive] At the wheel of a car (`drive.rs`).
    Drive,
}

impl CameraMode {
    /// [r5-drive] A view from the street (walking or driving): no tools,
    /// no map pins, the pointer not on the map.
    pub fn street(self) -> bool {
        matches!(self, CameraMode::Walk | CameraMode::Drive)
    }
}

/// First-person state: eye position and look angles.
#[derive(Resource)]
pub struct WalkState {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    last_mode: CameraMode,
    /// [r25-camwalk] (P25-2) Leaving the street view for the orbit: keep
    /// the orbit's pose as it was just set (a remote `camera {look_at,
    /// distance}`, a new or loaded city) instead of putting the orbit over
    /// where the walk or the drive ended.
    pub(crate) keep_orbit: bool,
    /// [r25-camwalk] (P25-2) The city (`Sim::generation`) the walk is in:
    /// a new game or a load ends it.
    generation: u64,
}

impl Default for WalkState {
    fn default() -> Self {
        Self { pos: Vec3::new(0.0, EYE_HEIGHT, 0.0), yaw: 0.0, pitch: 0.0, last_mode: CameraMode::Orbit, keep_orbit: false, generation: 0 }
    }
}

/// [r19-ui2] The toast shown on getting into a car (taken down on getting out, UI-53).
const DRIVE_TOAST: &str = "Driving: W/S go and brake, A/D steer, Esc or Tab gets out (all the keys at the top right).";
const EYE_HEIGHT: f32 = 1.7;
/// Walk mode moves in real time: a person's stroll and, with Shift, a jog.
const WALK_SPEED: f32 = 1.5;
const RUN_SPEED: f32 = 5.0;
const LOOK_SPEED: f32 = 0.0022;
const ORBIT_FOV: f32 = 0.785;
const WALK_FOV: f32 = 1.2;
/// [r5-drive] A little wider than the orbit's, for the sense of speed.
const DRIVE_FOV: f32 = 0.95;
/// The fog is solid this far from the camera; the ways to elsewhere run on
/// past it from anywhere the camera may go, so their ends (where traffic
/// appears and is taken off) are never seen.
const SIGHT: f32 = nd_sim::landscape::SIGHT;
const BOUND: f32 = nd_sim::landscape::CAMERA_BOUND;

/// Where the mouse cursor hits the ground plane, in sim coordinates.
#[derive(Resource, Default)]
pub struct Cursor {
    pub ground: Option<Vec2>,
    /// [feat/pt-ux] The pointer's ray from the eye (origin, unit
    /// direction), for picking a tower by its walls and an aircraft in the
    /// air.
    pub ray: Option<(Vec3, Vec3)>,
    /// [feat/pt-ux] How far the eye is from `ground`, for what a click may
    /// pick from that far out (`tools::pick`).
    pub view_dist: f32,
}

impl OrbitCamera {
    /// Where the eye is (as `place_orbit` puts it, inside the bound).
    pub fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + Vec3::new(sy * cp, sp, cy * cp) * self.distance
    }
}

/// [feat/pt-ux] Where the ray from `o` along `dir` meets the ground (on a
/// landscape, walked onto the terrain), in sim coordinates; None when it
/// points at the sky.
pub fn ray_ground(w: &nd_sim::World, o: Vec3, dir: Vec3) -> Option<Vec2> {
    // [pt-ux] Under the ground (the Underground view's orbit can swing
    // below it) the pointer meets the ground from below, looking up.
    if dir.y.abs() < 1e-4 || (dir.y > 0.0) != (o.y < 0.0) {
        return None;
    }
    let t = -o.y / dir.y;
    let mut hit = o + dir * t;
    // On a landscape, walk the ray onto the ground.
    // (The ground as drawn: the pointer is over what is seen.)
    if !w.landscape.is_flat() {
        let drawn = nd_procgen::drawn_ground::current(w);
        let surface = |p: Vec2| drawn.as_ref().map_or_else(|| w.surface_height(p), |d| d.surface(w, p));
        // [r25-flags] (PT30-1, Harvey: "still can't select this 'nature
        // park'" on a mountain top) From above, march from the eye to the
        // first ground the ray meets. It used to start where the ray meets
        // height 0 and re-intersect at the height found there: a ray that
        // met a hill on its way came out behind the hill (the sea or the
        // street beyond its top), so a click on a peak picked what lay
        // past it, or nothing.
        if o.y >= 0.0 {
            if let Some(p) = ray_march(surface, o, dir) {
                return Some(p);
            }
        }
        for _ in 0..6 {
            let h = surface(Vec2::new(hit.x, hit.z));
            let t = (h - o.y) / dir.y;
            let next = o + dir * t;
            let settled = next.distance(hit) < 0.2;
            hit = next;
            if settled {
                break;
            }
        }
    }
    Some(Vec2::new(hit.x, hit.z))
}

/// [r25-flags] The first point along the ray from `o` (unit `dir`,
/// pointing down) that is on or under the surface `height`: stepped from
/// the eye by what the clearance allows on ground no steeper than
/// `MARCH_SLOPE` (never less than a metre, more far out), then bisected to
/// a few centimetres. None when the eye is under the surface or the ray
/// meets nothing within `MARCH_FAR` (the caller falls back on the plane).
pub fn ray_march(height: impl Fn(Vec2) -> f32, o: Vec3, dir: Vec3) -> Option<Vec2> {
    const MARCH_SLOPE: f32 = 1.5;
    const MARCH_MAX: f32 = 80.0;
    // [r31-island] Past the farthest orbit eye (`ORBIT_MAX`) to the ground.
    const MARCH_FAR: f32 = 12_000.0;
    let at = |t: f32| o + dir * t;
    let over = |t: f32| {
        let p = at(t);
        p.y - height(Vec2::new(p.x, p.z))
    };
    let flat = (1.0 - dir.y * dir.y).max(0.0).sqrt();
    let mut t = 0.0f32;
    let mut gap = over(t);
    if gap <= 0.0 {
        return None;
    }
    while t < MARCH_FAR {
        let step = (gap / (-dir.y + MARCH_SLOPE * flat).max(0.05)).clamp((t * 0.004).max(1.0), MARCH_MAX);
        let next = t + step;
        let g = over(next);
        if g <= 0.0 {
            let (mut lo, mut hi) = (t, next);
            for _ in 0..12 {
                let mid = (lo + hi) * 0.5;
                if over(mid) > 0.0 {
                    lo = mid
                } else {
                    hi = mid
                }
            }
            let p = at(hi);
            return Some(Vec2::new(p.x, p.z));
        }
        t = next;
        gap = g;
    }
    None
}

/// [chase-cam] How the camera follows something that moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FollowView {
    /// Low behind it, looking the way it goes, swinging round with it
    /// (`chase`); what stands in the way is cut away (`render::cutaway`).
    #[default]
    Chase,
    /// The orbit camera riding on it, high above (the old follow).
    High,
}

impl FollowView {
    pub fn label(self) -> &'static str {
        match self {
            FollowView::Chase => "chase",
            FollowView::High => "high",
        }
    }
}

/// [chase-cam] What the chase camera cuts away this frame (off unless a
/// chase is on); `render::cutaway` reads it.
#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
pub struct CameraCut(pub Cut);

/// [camera] The thing the camera is locked onto: a person, a vehicle, a
/// delivery robot or a building. While set, the orbit target rides on it
/// (pan keys and drags do nothing; rotate and zoom still work) and Walk
/// view looks out through their eyes. Esc, the banner's button or the
/// thing leaving the city ends it. [chase-cam] Something with a heading is
/// followed with the chase camera unless `view` is High (F toggles).
#[derive(Resource, Default)]
pub struct CameraFollow {
    pub target: Option<Selection>,
    /// The `Sim::generation` the target belongs to: a loaded city reuses ids.
    pub generation: u64,
    /// Point of view: the head's turn and tilt from straight ahead
    /// (right-drag), springing back when let go.
    pub pov_look: Vec2,
    /// The smoothed heading the point of view turns with.
    pov_yaw: Option<f32>,
    /// Who drives the followed car: when it parks and leaves the road the
    /// camera stays with them on foot.
    driver: Option<nd_sim::CitizenId>,
    /// [chase-cam] Chase or high; kept from one follow to the next.
    pub view: FollowView,
    /// [chase-cam] The player's turn, tilt and zoom on the chase camera.
    pub nudge: Nudge,
    chase: Chase,
    /// The chase has taken over the camera (it swings in from where the
    /// camera was on the frame it does).
    chase_on: bool,
    /// The chased thing is in a tunnel or the metro this frame, and the
    /// Underground view was switched on for it (`auto_depth`).
    pub(crate) chase_under: bool,
    auto_under: bool,
    /// [chase-cam] Dev: the chase without the cut-away, to compare
    /// (remote `follow {cutaway: false}`).
    pub cutaway_off: bool,
}

impl CameraFollow {
    pub fn start(&mut self, sel: Selection, generation: u64) {
        self.target = Some(sel);
        self.generation = generation;
        self.pov_look = Vec2::ZERO;
        self.pov_yaw = None;
        self.driver = None;
        self.nudge = Nudge::default();
        self.chase_on = false;
    }

    pub fn stop(&mut self) {
        self.target = None;
        self.pov_yaw = None;
        self.driver = None;
        self.chase_on = false;
    }

    /// [chase-cam] Is the chase camera driving the view now (following
    /// something that moves, Chase view, not their point of view)?
    pub fn chasing(&self) -> bool {
        self.chase_on
    }

    /// [chase-cam] Switch between the chase and the high view.
    pub fn set_view(&mut self, view: FollowView) {
        if self.view != view {
            self.view = view;
            self.chase_on = false;
            self.nudge = Nudge::default();
        }
    }

    /// Looking through the eyes of someone in a vehicle (or the vehicle
    /// itself): the selection's outline box would be drawn round the eye.
    pub fn pov_in_vehicle(&self, sim: &Sim, mode: CameraMode) -> bool {
        if mode != CameraMode::Walk {
            return false;
        }
        match self.target {
            Some(Selection::Car(_) | Selection::Parked(_) | Selection::Bot(_) | Selection::Train(_) | Selection::Metro(_) | Selection::Unit(_) | Selection::Ship(_) | Selection::Drone(_) | Selection::Rv(_) | Selection::FoodTruck(_) | Selection::Boat(_)) => true,
            Some(Selection::Citizen(id)) => sim.world.citizens.get(id).is_some_and(|c| matches!(c.activity, nd_sim::Activity::Driving { .. } | nd_sim::Activity::Riding { .. } | nd_sim::Activity::Passenger { seated: true, .. })),
            _ => false,
        }
    }

    pub fn is(&self, sel: Selection) -> bool {
        self.target == Some(sel)
    }
}

/// [camera] Where a smooth camera move is headed: a fixed point or a thing
/// that may move while the camera travels.
#[derive(Clone, Copy, PartialEq)]
pub enum FlyGoal {
    Point(Vec2),
    Thing(Selection),
}

/// [camera] A smooth move of the orbit camera ("zoom to", the "go" buttons):
/// target, distance and pitch ease from where they were to the goal, with a
/// hop out over long trips so the city is seen passing under.
#[derive(Resource, Default)]
pub struct CameraFly {
    pub flight: Option<Flight>,
}

#[derive(Clone, Copy)]
pub struct Flight {
    pub goal: FlyGoal,
    /// Distance and pitch at the end; `None` keeps the pitch at 0.7 and
    /// caps the distance at 70 m.
    pub distance: Option<f32>,
    pub pitch: Option<f32>,
    /// [r23-views] The heading at the end (a camera bookmark); `None`
    /// keeps the heading.
    pub yaw: Option<f32>,
    start: Option<(Vec3, f32, f32)>,
    start_yaw: Option<f32>,
    last_goal: Option<Vec2>,
    t: f32,
    duration: f32,
}

impl CameraFly {
    /// Fly to `goal`, ending `distance` away at `pitch` (radians).
    pub fn to(&mut self, goal: FlyGoal, distance: Option<f32>, pitch: Option<f32>) {
        self.flight = Some(Flight { goal, distance, pitch, yaw: None, start: None, start_yaw: None, last_goal: None, t: 0.0, duration: 1.0 });
    }

    /// [r23-views] Fly to a whole view: target, distance, pitch and heading.
    pub fn to_view(&mut self, target: Vec2, distance: f32, pitch: f32, yaw: f32) {
        self.to(FlyGoal::Point(target), Some(distance), Some(pitch));
        if let Some(f) = self.flight.as_mut() {
            f.yaw = Some(yaw);
        }
    }

    pub fn flying(&self) -> bool {
        self.flight.is_some()
    }
}

/// [camera] How close "zoom to" ends on each kind of thing.
pub fn zoom_distance(sim: &Sim, sel: Selection) -> f32 {
    match sel {
        Selection::Citizen(_) => 32.0,
        Selection::Bot(_) => 22.0,
        Selection::Car(id) => {
            if sim.world.traffic.cars.get(id).is_some_and(crate::vehicle_kind::big) {
                55.0
            } else {
                40.0
            }
        }
        Selection::Parked(_) => 35.0,
        // [fire-scene] An engine at work with its ladder up wants room.
        Selection::Unit(id) => match sim.world.services.units.get(id).map(|u| u.kind) {
            Some(nd_sim::UnitKind::FireEngine) => 60.0,
            _ => 40.0,
        },
        // [train-inspect] Far enough back to see the whole train.
        Selection::Train(_) => 110.0,
        Selection::Metro(_) => 70.0,
        // [ferry-routes] The whole boat and some water round it.
        Selection::Ship(id) => sim.world.ports.ships.get(id).map_or(120.0, |s| (s.length() * 3.0).clamp(90.0, 240.0)),
        // [feat/pt-ux] An aircraft from a little way off; a camper close.
        Selection::Drone(_) => 70.0,
        Selection::Rv(_) => 30.0,
        Selection::FoodTruck(_) => 26.0,
        // [r18-water] The boat and the water round it.
        Selection::Boat(id) => sim.world.boats.boats.get(id).map_or(40.0, |b| (b.kind.size().0 * 4.0).clamp(28.0, 110.0)),
        // [K34] A box close up: its number readable.
        Selection::Box(_) => 22.0,
        // [r34-builders] A crane whole; an excavator close; a dig whole.
        Selection::Machine(crate::machine_select::SiteMachine::Crane(_)) => 90.0,
        Selection::Machine(crate::machine_select::SiteMachine::Excavator(..)) => 24.0,
        Selection::Machine(crate::machine_select::SiteMachine::Cleanup(j)) => sim.world.cleanups.iter().find(|x| x.id == j).map_or(80.0, |x| (x.radius * 2.2).clamp(50.0, 400.0)),
        Selection::Building(id) => {
            let w = &sim.world;
            let r = w.buildings.get(id).and_then(|b| w.lots.get(b.lot)).map_or(30.0, |l| l.polygon.iter().map(|p| p.distance(l.center)).fold(0.0, f32::max));
            let tall = w.buildings.get(id).map_or(0.0, |b| b.floors as f32 * 3.5);
            (r * 2.6 + tall * 1.2).clamp(60.0, 400.0)
        }
        // [toll-inspect] The booth and the road either side of it.
        Selection::Toll(id) => match sim.world.tolls.get(id).map(|b| b.size) {
            Some(nd_sim::tolls::TollSize::Plaza) => 110.0,
            _ => 70.0,
        },
        // [road-inspect] The whole piece in view.
        Selection::Road(sid) => match sim.world.roads.try_segment(sid) {
            Some(_) => {
                let (a, b) = sim.world.roads.segment_points(sid);
                (a.distance(b) * 1.1).clamp(45.0, 260.0)
            }
            None => 70.0,
        },
        Selection::None => 70.0,
    }
}

/// [camera] Where a selected thing is drawn this frame, its heading (for a
/// point of view; none for a building) and the height of its eyes.
#[derive(Clone, Copy, Debug)]
pub struct ThingPose {
    pub pos: Vec2,
    /// Radians in the sim's x-y plane from +x, as cars and robots carry it.
    pub heading: Option<f32>,
    /// Eye height in world y: ground (or road deck) plus head height.
    pub eye: f32,
}

pub fn thing_pose(sim: &Sim, sel: Selection) -> Option<ThingPose> {
    let s = subject(sim, sel)?;
    let pos = match s.heading {
        Some(h) if s.pov_ahead != 0.0 => s.pos + Vec2::new(h.cos(), h.sin()) * s.pov_ahead,
        _ => s.pos,
    };
    Some(ThingPose { pos, heading: s.heading, eye: s.floor + s.head })
}

/// [chase-cam] The followed thing as the chase camera sees it: where it is
/// drawn, which way it faces, the floor under it (road, deck, rails,
/// water, tunnel) and what kind of thing it is. `None` for what has no
/// heading (a building, a toll booth, a road) or is indoors: those keep the
/// high view.
pub fn chase_subject(sim: &Sim, sel: Selection) -> Option<Subject> {
    let s = subject(sim, sel)?;
    match (s.heading, s.kind) {
        (Some(heading), Some(kind)) if !s.indoors => Some(Subject { pos: s.pos, heading, floor: s.floor, kind, underground: s.underground }),
        _ => None,
    }
}

/// [r37-app] (audit 25) Where a selected thing is this frame: the one
/// answer the point of view (`thing_pose`) and the chase camera
/// (`chase_subject`) both read, so they cannot drift (POV used a depot
/// bay's pose and chase did not; chase put metro-platform citizens
/// underground and POV did not).
struct Placed {
    pos: Vec2,
    heading: Option<f32>,
    /// The floor under it (road, pavement, deck, rails, water, tunnel).
    floor: f32,
    /// Eyes above the floor, for a point of view.
    head: f32,
    /// How the chase camera frames it; `None`: not chased (a box).
    kind: Option<SubjectKind>,
    underground: bool,
    /// Indoors: a point of view, but nothing to chase.
    indoors: bool,
    /// A point of view this far ahead of `pos` (a train's cab, a ship's bow).
    pov_ahead: f32,
}

fn subject(sim: &Sim, sel: Selection) -> Option<Placed> {
    let w = &sim.world;
    let f = sim.frac();
    // Where a walker or a robot stands: the level they are on (under a
    // viaduct, not on its deck), as `render::lift_movers` draws them.
    let ground = |p: Vec2| w.surface_height_near(p, w.ground_height(p));
    let at = |pos: Vec2, heading: Option<f32>, floor: f32, head: f32, kind: Option<SubjectKind>| Placed { pos, heading, floor, head, kind, underground: false, indoors: false, pov_ahead: 0.0 };
    // A vehicle on the road; `kind`/`head` default from its body.
    let on_road = |id: nd_sim::CarId, kind: Option<SubjectKind>, head: Option<f32>| {
        w.traffic.cars.get(id).map(|car| {
            let big = crate::vehicle_kind::big(car);
            let kind = kind.unwrap_or(if big { SubjectKind::Big } else { SubjectKind::Car });
            let head = head.unwrap_or(if big { 2.6 } else { 1.25 });
            // [r8] A lorry in a depot's bay is where the bay is drawn.
            if let Some((p, h, y)) = sim.bay_pose(id) {
                return at(p, Some(h), y, head, Some(kind));
            }
            let (p, h) = car.body_pose_at(f);
            Placed { underground: w.car_in_tunnel(car), ..at(p, Some(h), w.car_height_at(car, p), head, Some(kind)) }
        })
    };
    match sel {
        Selection::None => None,
        Selection::Toll(id) => w.tolls.get(id).map(|b| at(b.pos, None, w.surface_height(b.pos), EYE_HEIGHT, None)),
        Selection::Road(sid) => w.roads.try_segment(sid).filter(|s| s.alive).map(|_| {
            let (a, b) = w.roads.segment_points(sid);
            at((a + b) * 0.5, None, w.road_height(sid, 0.5), EYE_HEIGHT, None)
        }),
        Selection::Building(id) => w.buildings.get(id).and_then(|b| w.lots.get(b.lot)).map(|l| at(l.center, None, ground(l.center), EYE_HEIGHT, None)),
        Selection::Car(id) => on_road(id, None, None),
        Selection::Parked(id) => w.vehicles.cars.get(id).and_then(|c| c.spot()).map(|s| at(s.pos, Some(s.heading), ground(s.pos), 1.2, Some(SubjectKind::Car))),
        // [fire-scene] On the road its car's pose; standing, where it stopped.
        Selection::Unit(id) => {
            let u = w.services.units.get(id)?;
            let police = u.kind == nd_sim::UnitKind::PoliceCar;
            let (kind, head) = if police { (SubjectKind::Car, 1.25) } else { (SubjectKind::Big, 2.4) };
            match u.car {
                Some(car) if w.traffic.cars.contains_key(car) => on_road(car, Some(kind), Some(head)),
                _ => crate::fire_scene::unit_pose(w, id, f).map(|(p, h)| at(p, Some(h), ground(p), head, Some(kind))),
            }
        }
        // [train-inspect] The locomotive's cab (the metro's front car, in its tunnel).
        Selection::Train(_) | Selection::Metro(_) => {
            let (p, h, _) = crate::train_select::car_poses(w, sel, f).first().copied()?;
            let metro = matches!(sel, Selection::Metro(_));
            let floor = if metro { (if w.relief { w.ground_height(p) } else { 0.0 }) - nd_sim::subway::DEPTH } else { w.surface_height(p) };
            let kind = if metro { SubjectKind::Metro } else { SubjectKind::Train };
            Some(Placed { underground: metro, pov_ahead: 6.0, ..at(p, Some(h), floor, 3.4, Some(kind)) })
        }
        // [ferry-routes] On deck, up front.
        Selection::Ship(id) => w.ports.ships.get(id).map(|s| {
            let (p, h) = crate::ferry_select::ship_pose(s, f);
            Placed { pov_ahead: s.length() * 0.3, ..at(p, Some(h), nd_sim::landscape::WATER_LEVEL, 7.0, Some(SubjectKind::Ship(s.length()))) }
        }),
        // [feat/pt-ux] In the cabin; a camper from its driver's seat.
        Selection::Drone(id) => crate::air_select::pose(w, id, f).map(|(p, h)| at(Vec2::new(p.x, p.z), Some(h), p.y, 1.2, Some(SubjectKind::Air))),
        Selection::Rv(seed) => w.society.homeless.rv(seed).map(|r| at(r.pos, Some(r.heading), ground(r.pos), 1.8, Some(SubjectKind::Rv))),
        Selection::FoodTruck(id) => crate::truck_select::pose(w, id, f).map(|(p, h)| at(p, Some(h), ground(p), 2.0, Some(SubjectKind::Rv))),
        // [r18-water] At the helm.
        Selection::Boat(id) => crate::boat_select::pose(w, id, f).map(|(p, h)| {
            let len = w.boats.boats.get(id).map_or(8.0, |b| b.kind.size().0.max(6.0));
            at(p, Some(h), nd_sim::landscape::WATER_LEVEL, 2.2, Some(SubjectKind::Ship(len)))
        }),
        // [r34-builders] In the cab (a crane's, up the mast).
        Selection::Machine(m) => crate::machine_select::pose(w, m).map(|(p, h, eye)| {
            let floor = ground(p);
            at(p, Some(h), floor, eye - floor, Some(SubjectKind::Rv))
        }),
        // [K34] Stood on the box's roof; not chased.
        Selection::Box(id) => crate::box_select::pose(sim, id).map(|(p, h, _)| at(Vec2::new(p.x, p.z), Some(h), p.y + nd_procgen::CONTAINER_H, EYE_HEIGHT, None)),
        Selection::Bot(id) => w.bots.bots.get(id).map(|b| {
            let p = if b.prev_pos.distance(b.pos) < 30.0 { b.prev_pos.lerp(b.pos, f) } else { b.pos };
            at(p, Some(lerp_angle(b.prev_heading, b.heading, f)), ground(p), 0.75, Some(SubjectKind::Bot))
        }),
        Selection::Citizen(id) => {
            let c = w.citizens.get(id)?;
            // [fire-scene] Out with their fire engine, ambulance or police car.
            if let Some((p, h, eye)) = crate::fire_scene::crew_pose(w, &sim.building_tops, id, f) {
                return Some(at(p, Some(h), eye - 1.65, 1.65, Some(SubjectKind::Walker)));
            }
            let riding = match &c.activity {
                nd_sim::Activity::Driving { car, .. } => on_road(*car, None, Some(1.2)),
                nd_sim::Activity::Riding { bus } => on_road(*bus, Some(SubjectKind::Big), Some(2.6)),
                nd_sim::Activity::Passenger { driver, seated: true, .. } => match w.citizens.get(*driver).map(|d| &d.activity) {
                    Some(nd_sim::Activity::Driving { car, .. }) => on_road(*car, None, Some(1.2)),
                    _ => None,
                },
                _ => None,
            };
            riding.or_else(|| {
                let drawn = crate::rider_pose::drawn_at(c, f);
                let p = drawn.pos;
                // [footbridge] On a raised way's deck (as drawn), and up a
                // footbridge's stairs; on a metro platform, down there.
                let floor = if c.on_platform() {
                    -nd_sim::subway::DEPTH
                } else {
                    let foot = w.footing(c, &drawn);
                    foot.way.unwrap_or_else(|| ground(p)) + foot.top
                };
                let bike = c.mode == nd_sim::citizens::TravelMode::Bike && c.activity.is_traveling();
                Some(Placed {
                    underground: c.on_platform() || w.citizen_in_tunnel(c),
                    // Indoors: nothing to chase; the high view over the building.
                    indoors: c.inside.is_some(),
                    ..at(p, Some(drawn.heading), floor, EYE_HEIGHT - 0.05, Some(if bike { SubjectKind::Cyclist } else { SubjectKind::Walker }))
                })
            })
        }
    }
}

/// [chase-cam] The ground the chase camera stays above: the built ground,
/// or the water's surface (not decks: under a viaduct the camera stays
/// under it, and what is in the way is cut away instead).
///
/// [r25-camwalk] (P25-1) The ground as drawn (`nd_procgen::drawn_ground`),
/// not the sim's 4 m raster: on a hillside the landscape mesh runs straight
/// between its 8 m vertices and stood up to metres over the raster, so an
/// eye kept over the raster could still be inside the slope as drawn.
pub(crate) fn chase_ground(w: &nd_sim::World, p: Vec2) -> f32 {
    drawn_surface(w, nd_procgen::drawn_ground::current(w).as_deref(), p)
}

/// [r25-camwalk] The ground as the renderer draws it at `p` (`drawn`, the
/// installed `DrawnGround` for `w`; the sim's ground without one), or the
/// water's surface over it.
pub(crate) fn drawn_surface(w: &nd_sim::World, drawn: Option<&nd_procgen::drawn_ground::DrawnGround>, p: Vec2) -> f32 {
    if !w.relief {
        return 0.0;
    }
    let g = drawn.map_or_else(|| w.ground_height(p), |d| d.height(w, p));
    if !w.landscape.is_flat() && w.landscape.is_water(p) { g.max(nd_sim::landscape::WATER_LEVEL) } else { g }
}

/// [r25-camwalk] (P25-1) How far the orbit eye keeps over the ground as
/// drawn (and the water).
pub const ORBIT_CLEARANCE: f32 = 3.0;
/// [r25-camwalk] How far round the eye a rise lifts it, and how much less a
/// metre farther off: the eye climbs over a slope it comes to before it
/// gets there, at most this steeply, so it rises and settles smoothly
/// rather than jumping where the ground under it steps (a lot's wall, a
/// cliff).
/// A sheer step up to `FLOOR_FALL * FLOOR_REACH` (36 m: lots' retaining
/// walls, sea walls) is climbed smoothly; the drawn hills themselves never
/// step (the mesh runs straight between its vertices).
const FLOOR_REACH: f32 = 48.0;
const FLOOR_FALL: f32 = 0.75;
/// Ring spacing and samples a ring for [`eye_floor`].
const FLOOR_RING: f32 = 4.0;
const FLOOR_SPOKES: usize = 12;

/// [r25-camwalk] (P25-1) The lowest the orbit eye may be at `at` (x, z)
/// over the ground `height`: [`ORBIT_CLEARANCE`] over the ground there, and
/// over each rise within [`FLOOR_REACH`] less [`FLOOR_FALL`] a metre away.
/// Never under the ground plus the clearance at `at` itself; moves with the
/// eye no faster than the ground's own slope or `FLOOR_FALL` (so with no
/// jumps bigger than a ring's step at a sheer wall).
pub fn eye_floor(height: impl Fn(Vec2) -> f32, at: Vec2) -> f32 {
    let mut floor = height(at) + ORBIT_CLEARANCE;
    let rings = (FLOOR_REACH / FLOOR_RING) as usize;
    for r in 1..=rings {
        let d = r as f32 * FLOOR_RING;
        // Each ring turned a little from the last, so the spokes do not
        // leave straight gaps.
        let turn = r as f32 * 0.37;
        for k in 0..FLOOR_SPOKES {
            let a = turn + k as f32 / FLOOR_SPOKES as f32 * std::f32::consts::TAU;
            let q = at + Vec2::from_angle(a) * d;
            floor = floor.max(height(q) + ORBIT_CLEARANCE - FLOOR_FALL * d);
        }
    }
    floor
}

/// [r25-camwalk] (P25-1) Over the hill between: the sight line from the
/// target to the eye clears the ground by this much.
const SIGHT_CLEARANCE: f32 = 1.0;
/// The part of the sight line looked at, from this fraction of the way out
/// to the eye (what is right beside the target does not lift the eye: a
/// low look along a street would rise over every kerb, and a small step
/// near the target would move the eye by many times its height).
const SIGHT_FROM: f32 = 0.35;

/// [r25-camwalk] (P25-1) How high the eye at `eye` must be to see `target`
/// over the ground `height`: the sight line, raised at the eye's end
/// (straight up, so the points it passes over stay where they are), clears
/// the ground by [`SIGHT_CLEARANCE`] from [`SIGHT_FROM`] of the way out.
/// The photographer's view at the Stacks island (a11): the eye 200 m out
/// at pitch 0.5 was inside the hill; lifted only out of the ground it
/// looked at the hill's grass, not the island.
pub fn sight_floor(height: impl Fn(Vec2) -> f32, target: Vec3, eye: Vec3) -> f32 {
    const N: usize = 24;
    let (t, e) = (Vec2::new(target.x, target.z), Vec2::new(eye.x, eye.z));
    let mut need = f32::MIN;
    for k in 0..=N {
        let f = SIGHT_FROM + (1.0 - SIGHT_FROM) * k as f32 / N as f32;
        let g = height(t.lerp(e, f)) + SIGHT_CLEARANCE;
        need = need.max(target.y + (g - target.y) / f);
    }
    need
}

/// [r25-camwalk] (P25-1) The floors for the orbit eye at `eye` looking at
/// `target`: the ground's under it (`eye_floor`, kept at once) and the one
/// to see the target over a hill (`sight_floor`, eased in by
/// `place_orbit`). None in the Underground view (it may look up from under
/// the ground) or on a map without relief.
pub(crate) fn orbit_floors(w: &nd_sim::World, depth: crate::tools::Depth, target: Vec3, eye: Vec3) -> (f32, f32) {
    if depth == crate::tools::Depth::Underground || !w.relief {
        return (f32::MIN, f32::MIN);
    }
    let drawn = nd_procgen::drawn_ground::current(w);
    let h = |q: Vec2| drawn_surface(w, drawn.as_deref(), q);
    (eye_floor(h, Vec2::new(eye.x, eye.z)), sight_floor(h, target, eye))
}

/// [r25-camwalk] Where `place_orbit` puts the eye for `cam` (the remote
/// API reports it): its `lift`, and never under the ground.
pub(crate) fn lifted_eye(w: &nd_sim::World, depth: crate::tools::Depth, cam: &OrbitCamera) -> Vec3 {
    let eye = cam.eye();
    let (hard, _) = orbit_floors(w, depth, cam.target, eye);
    Vec3::new(eye.x, (eye.y + cam.lift).max(hard), eye.z)
}

/// [r14-photofix] A walk eye at `p` (sim x, z) moved out of any car parked
/// at the kerb (or on a dealer's forecourt or a park's car park) it stands
/// in, to the nearer side with a little room. The photographer's walk view
/// on Pylon Boulevard opened inside a parked car's roof (photo report
/// 2026-11-22, finding 12).
pub(crate) fn clear_of_parked_cars(w: &nd_sim::World, p: Vec2) -> Vec2 {
    const MARGIN: f32 = 0.45;
    let mut p = p;
    for _ in 0..3 {
        let mut moved = false;
        for car in w.vehicles.cars.values() {
            let Some(spot) = car.spot().filter(|s| s.kind.on_street() || (s.kind == nd_sim::ParkKind::Dealer && car.dealer.is_some()) || w.in_park_car_park(s)) else { continue };
            if spot.pos.distance_squared(p) > 16.0 {
                continue;
            }
            let fwd = Vec2::new(spot.heading.cos(), spot.heading.sin());
            let left = fwd.perp();
            let d = p - spot.pos;
            let (along, across) = (d.dot(fwd), d.dot(left));
            let half_len = nd_procgen::vehicles::body_length(car.model.body) * 0.5 + MARGIN;
            let half_w = if car.model.body.two_wheeler() { 0.4 } else { 1.0 } + MARGIN;
            if along.abs() >= half_len || across.abs() >= half_w {
                continue;
            }
            // Out the nearer side (or end).
            p = if half_w - across.abs() <= half_len - along.abs() {
                spot.pos + fwd * along + left * half_w.copysign(if across == 0.0 { 1.0 } else { across })
            } else {
                spot.pos + fwd * half_len.copysign(if along == 0.0 { 1.0 } else { along }) + left * across
            };
            moved = true;
        }
        if !moved {
            break;
        }
    }
    p
}

/// [r17-fixes] (photo 2026-11-24 F8) Where a walk eye put down at `p` (sim
/// x, z) stands: on the nearest footway (a pavement, a park path, a
/// crossing; at grade) within [`WALK_SNAP`] metres, as a walker would. A
/// spot in a park or a lot (inside a tree crown) or on a lake moves to the
/// path or the shore's pavement beside it. Nowhere near a footway, the
/// spot stands, unless it is on water: then the nearest dry ground.
pub(crate) fn walk_footing(w: &nd_sim::World, p: Vec2) -> Vec2 {
    // [r25-viewdeck] On a pier's deck (a ferry terminal's, a quay): stand
    // there, as the riders waiting for the boat do; it is not a footway, so
    // the eye was moved to the street at its gate.
    if w.pier_deck_at(p).is_some() {
        return p;
    }
    let g = &w.walk;
    // A public way: a node with an edge that is not inside a lot (an
    // alley, a yard, a gate) nor raised.
    let public = |i: u32| g.adj.get(i as usize).is_some_and(|es| es.iter().any(|e| !e.interior && !e.raised));
    let near = g.nearest_matching_within(p, WALK_SNAP, public).and_then(|i| {
        let a = g.nodes.get(i as usize)?;
        let mut best = (a.pos.distance_squared(p), a.pos);
        for e in g.adj.get(i as usize).into_iter().flatten() {
            let Some(b) = g.nodes.get(e.to as usize) else { continue };
            if e.raised || e.interior || b.level != 0.0 || b.deck {
                continue;
            }
            let ab = b.pos - a.pos;
            let t = if ab.length_squared() > 1e-6 { ((p - a.pos).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
            let q = a.pos + ab * t;
            let d = q.distance_squared(p);
            if d < best.0 {
                best = (d, q);
            }
        }
        Some(best.1)
    });
    if let Some(q) = near.filter(|q| !w.landscape.is_water(*q) || w.landscape.is_flat()) {
        return q;
    }
    if w.landscape.is_flat() || !wet_underfoot(w, p) {
        return p;
    }
    // On water with no footway near: out along rings to the first dry spot.
    for r in 1..=40 {
        let r = r as f32 * 5.0;
        for k in 0..24 {
            let q = p + Vec2::from_angle(k as f32 / 24.0 * std::f32::consts::TAU) * r;
            if !w.landscape.is_water(q) {
                return q;
            }
        }
    }
    p
}

/// [r25-camwalk] (P25-2) Where walk mode sets the eye down for a view
/// centred on `target`, and which way it faces: on open pavement (or a
/// path, or walkable ground) near it, clear of buildings, walls, columns,
/// decks overhead and parked cars ([`walk_spot_clear`]). The photographer's
/// walk views opened against a blank wall at (-176,640) and pressed
/// against a concrete column by the south pier at (4,940): the eye was put
/// at the back of the nearest pavement (where the buildings and retaining
/// walls start) whatever stood there.
///
/// The search: the middle of the nearest street's pavement on the target's
/// side, a few metres along, then along it both ways, then the other side;
/// on a path, the path; then rings outwards from the nearest footway
/// (`walk_footing`). All in a fixed order, so the same view always starts
/// at the same spot. On a pier's deck (r25-viewdeck) or a bridge's over
/// the water, the deck.
pub(crate) fn walk_start(w: &nd_sim::World, target: Vec2) -> (Vec2, f32) {
    let drawn = nd_procgen::drawn_ground::current(w);
    let ground = |q: Vec2| drawn_surface(w, drawn.as_deref(), q);
    walk_start_on(w, &ground, target)
}

/// [`walk_start`] over the ground `ground` (tests pass the sim's).
pub(crate) fn walk_start_on(w: &nd_sim::World, ground: &dyn Fn(Vec2) -> f32, target: Vec2) -> (Vec2, f32) {
    // [r42-bridges] On a bridge over the water: there, looking along it (it
    // was set down on the shore wherever one was within 200 m).
    let on_deck = |b: &&nd_sim::bridges::BridgeSpan| nd_sim::geom::distance_to_polyline(target, &b.line) < b.crossing.hw;
    if let Some(b) = w.bridges.spans.iter().filter(|_| w.landscape.is_water(target)).find(on_deck) {
        let along = b.point(nd_sim::plan::arc_of(&b.line, target)).1;
        return (target, along.x.atan2(along.y));
    }
    let mut stairs = raised_walkways(w, target, 160.0);
    stairs.extend(raised_ways(w, target, 160.0));
    let columns = span_columns(w, target, 160.0);
    let column_at = |q: Vec2, r: f32| columns.iter().any(|c| c.distance_squared(q) < r * r);
    let clear = |q: Vec2| walk_spot_clear(w, ground, q) && !stairs_at(&stairs, q, WALK_ROOM + 1.0) && !column_at(q, WALK_COLUMN);
    // Clear, and with a view along `dir` or back the other way: the
    // facing (yaw) it gets.
    let spot = |q: Vec2, dir: Vec2| -> Option<f32> {
        if !clear(q) {
            return None;
        }
        [dir, -dir].into_iter().find(|&v| walk_view_open(w, ground, q, v) && (1..=WALK_VIEW as i32).all(|k| !stairs_at(&stairs, q + v * k as f32, 1.5) && !column_at(q + v * k as f32, WALK_COLUMN - 1.0))).map(|v| v.x.atan2(v.y))
    };
    let roads = &w.roads;
    let mut facing = 0.0;
    let mut along_dir = Vec2::Y;
    // A pier's deck: stand on it (the riders' queue, the observatory's).
    if w.pier_deck_at(target).is_none() {
        // The nearest way on the ground with a side to walk on (not a
        // raised walkway or a viaduct over the target, nor a motorway).
        let on_ground = |s: &nd_sim::roads::Segment| !s.is_rail() && !s.viaduct && !s.bridge && !s.tunnel && !s.is_motorway();
        if let Some((sid, _, q)) = roads.nearest_where(target, on_ground).filter(|(_, _, q)| q.distance(target) < WALK_SNAP * 2.0) {
            let seg = roads.segment(sid);
            let (a, b) = roads.segment_points(sid);
            let d = (b - a).normalize_or_zero();
            let right = Vec2::new(-d.y, d.x);
            facing = d.x.atan2(d.y);
            along_dir = d;
            let side = if (target - q).dot(right) >= 0.0 { 1.0 } else { -1.0 };
            // The middle of the pavement (a street), or the path itself.
            let across = if seg.is_street() {
                Some(seg.half_width() + nd_sim::zoning::SIDEWALK * 0.5)
            } else if seg.kind == nd_sim::roads::RoadKind::Path {
                Some(0.0)
            } else {
                None
            };
            if let Some(across) = across {
                for s in [side, -side] {
                    // A few metres along from the projection first, so lamps
                    // and shelters at it are not in the face.
                    for along in [4.0f32, -4.0, 8.0, -8.0, 12.0, -12.0, 16.0, -16.0, 22.0, -22.0, 28.0, -28.0, 36.0, -36.0] {
                        let p = q + right * s * across + d * along;
                        if let Some(yaw) = spot(p, d) {
                            return (p, yaw);
                        }
                    }
                }
            }
        }
    }
    let base = walk_footing(w, target);
    if let Some(yaw) = spot(base, along_dir) {
        return (base, yaw);
    }
    for r in 1..=20 {
        let r = r as f32 * 2.0;
        let n = 8 + r as usize;
        for k in 0..n {
            let p = base + Vec2::from_angle(k as f32 / n as f32 * std::f32::consts::TAU) * r;
            if let Some(yaw) = spot(p, along_dir) {
                return (p, yaw);
            }
        }
    }
    // Nowhere clear near: as before.
    (clear_of_parked_cars(w, base), facing)
}

/// [r25-camwalk] The walk eye's height set down at `p`: on the ground (or
/// a pier's deck), not on a deck over it; walking on, it keeps to the
/// surface nearest its feet.
pub(crate) fn walk_eye_at(w: &nd_sim::World, p: Vec2) -> f32 {
    // [r42-bridges] Out over the water it stands on the bridge there.
    let feet = if w.landscape.is_water(p) { w.surface_height(p) } else { w.surface_height_near(p, w.ground_height(p)) };
    EYE_HEIGHT + feet.max(w.pier_deck_at(p).unwrap_or(f32::MIN)).max(sand_underfoot(w, p))
}

/// [r43-surf] The beach drawn over and outside the simulation's shoreline: on
/// ground as low as its banks a walker stands on the ground as drawn (the
/// simulation has open water there, or the dip down to it, and the eye was
/// under the sand).
fn sand_underfoot(w: &nd_sim::World, p: Vec2) -> f32 {
    use nd_sim::landscape::{BANK_HEIGHT, WATER_LEVEL};
    if !w.landscape.is_flat() && w.ground_height(p) < WATER_LEVEL + BANK_HEIGHT { chase_ground(w, p) } else { f32::MIN }
}

/// [r43-surf] Too wet to set a walker down: water, but for the dry sand drawn
/// in it.
fn wet_underfoot(w: &nd_sim::World, p: Vec2) -> bool {
    w.landscape.is_water(p) && sand_underfoot(w, p) < nd_sim::landscape::WATER_LEVEL + 0.3
}

/// [r25-camwalk] Room a walk eye wants from a building's lot.
const WALK_ROOM: f32 = 1.2;
/// Columns under the raised ways are this wide at most (with the footing).
const WALK_COLUMN: f32 = 3.5;
/// A step in the ground this close (a lot's retaining wall, a bench's
/// face, a kerb is far less) and this high is a wall in the face.
const WALK_WALL_NEAR: f32 = 1.5;
const WALK_WALL_STEP: f32 = 0.6;

/// [r25-camwalk] (P25-2) Is `p` an open spot to set a walk eye down: dry
/// (or a pier's deck), not inside or against a building's lot, no wall or
/// cliff within [`WALK_WALL_NEAR`] (the ground `ground` steps by more than
/// [`WALK_WALL_STEP`]), no column of a raised way near and no deck
/// overhead (the eye would be set on it), no parked car in the way.
pub(crate) fn walk_spot_clear(w: &nd_sim::World, ground: &dyn Fn(Vec2) -> f32, p: Vec2) -> bool {
    let (lo, hi) = w.view_extent();
    if p.x < lo.x || p.y < lo.y || p.x > hi.x || p.y > hi.y {
        return false;
    }
    let on_pier = w.pier_deck_at(p).is_some();
    if !on_pier && w.relief && !w.landscape.is_flat() && wet_underfoot(w, p) {
        return false;
    }
    // Columns, and decks overhead (the columns of the decks drawn without
    // planned ones stand under their edges).
    if w.pillars.iter().any(|c| c.at.distance_squared(p) < WALK_COLUMN * WALK_COLUMN) {
        return false;
    }
    if !on_pier {
        let r = WALK_ROOM + 0.8;
        if [Vec2::ZERO, Vec2::X * r, Vec2::NEG_X * r, Vec2::Y * r, Vec2::NEG_Y * r].iter().any(|o| w.ground.deck_at(p + *o).is_some()) {
            return false;
        }
    }
    // Buildings: the lot's outline is where its walls (or its yard's) are.
    for b in w.buildings.values() {
        if b.land_use == nd_sim::LandUse::Park {
            continue;
        }
        let Some(l) = w.lots.get(b.lot) else { continue };
        if l.polygon.len() < 3 || l.center.distance_squared(p) > 160.0 * 160.0 {
            continue;
        }
        if nd_sim::geom::point_in_polygon(p, &l.polygon) {
            return false;
        }
        let n = l.polygon.len();
        if (0..n).any(|i| nd_sim::roads::project_on_segment(p, l.polygon[i], l.polygon[(i + 1) % n]).1.distance_squared(p) < WALK_ROOM * WALK_ROOM) {
            return false;
        }
    }
    // Walls and cliffs: the ground steps near the spot. (Not on a pier:
    // the water is beside its deck.)
    if w.relief && !on_pier {
        let h = ground(p);
        for k in 0..8 {
            let q = p + Vec2::from_angle(k as f32 / 8.0 * std::f32::consts::TAU) * WALK_WALL_NEAR;
            if (ground(q) - h).abs() > WALK_WALL_STEP {
                return false;
            }
        }
    }
    // Not inside a car parked at the kerb, on a forecourt, in a park's
    // car park (`clear_of_parked_cars` would move it out).
    clear_of_parked_cars(w, p).distance_squared(p) < 1e-6
}

/// [r25-camwalk] (P25-2) The raised walkways (footbridges, their stairs,
/// skywalks) within `reach` of `near`: each leg's ends with their levels
/// over the ground.
pub(crate) fn raised_walkways(w: &nd_sim::World, near: Vec2, reach: f32) -> Vec<(Vec2, Vec2, f32, f32, f32)> {
    let g = &w.walk;
    w.walk
        .raised
        .iter()
        .filter_map(|&(a, b)| {
            let (a, b) = (g.nodes.get(a as usize)?, g.nodes.get(b as usize)?);
            (a.pos.distance_squared(near) < reach * reach || b.pos.distance_squared(near) < reach * reach).then_some((a.pos, b.pos, a.level, b.level, 1.0))
        })
        .collect()
}

/// [r25-camwalk] (P25-2) The raised ways (viaducts: streets, paths, their
/// ramps) within `reach` of `near`, as [`raised_walkways`]: each piece's
/// ends with the deck's height over the ground there, and its half width.
/// A raised path's ramp coming down beside the pavement filled the walk
/// view at (-176,640) on the island city.
pub(crate) fn raised_ways(w: &nd_sim::World, near: Vec2, reach: f32) -> Vec<(Vec2, Vec2, f32, f32, f32)> {
    let roads = &w.roads;
    let r = Vec2::splat(reach);
    roads
        .segments_in_box(near - r, near + r)
        .filter(|&sid| roads.segment(sid).viaduct)
        .map(|sid| {
            let seg = roads.segment(sid);
            let (a, b) = roads.segment_points(sid);
            let hw = seg.half_width() + if seg.is_street() && !seg.is_motorway() { nd_sim::zoning::SIDEWALK } else { 0.5 };
            (a, b, w.road_height(sid, 0.0) - w.ground_height(a), w.road_height(sid, 1.0) - w.ground_height(b), hw)
        })
        .collect()
}

/// [r25-camwalk] (P25-2) Where the columns stand under the raised ways
/// within `reach` of `near` whose columns are not in `World::pillars`: as
/// `nd_procgen::terrain::viaduct_span` stands them, at each end of a piece
/// and every 24 m or so between, where the deck is a metre or more over
/// the ground. (For the ways with planned columns too: a spot is only
/// moved a little further.) The photographer's walk at (-176,640) on this
/// save opened facing one of a raised path's columns on the pavement.
pub(crate) fn span_columns(w: &nd_sim::World, near: Vec2, reach: f32) -> Vec<Vec2> {
    let roads = &w.roads;
    let mut out = Vec::new();
    let r = Vec2::splat(reach);
    for sid in roads.segments_in_box(near - r, near + r) {
        let seg = roads.segment(sid);
        if !seg.viaduct {
            continue;
        }
        let (a, b) = roads.segment_points(sid);
        let len = a.distance(b);
        if len < 0.3 {
            continue;
        }
        let spans = (len / 24.0).ceil().max(1.0) as i32;
        for k in 0..=spans {
            let t = k as f32 / spans as f32;
            let p = a.lerp(b, t);
            if w.road_height(sid, t) - 1.2 - w.ground_height(p) >= 1.0 {
                out.push(p);
            }
        }
    }
    out
}

/// [r25-camwalk] (P25-2) Is a raised walkway's deck or stair within `r` of
/// `q` low enough to be in the face (its underside under about 4.5 m)? The
/// photographer's "concrete column" by the south pier (4,940) was the
/// underside of a footbridge's stair coming down onto the pavement.
pub(crate) fn stairs_at(stairs: &[(Vec2, Vec2, f32, f32, f32)], q: Vec2, r: f32) -> bool {
    stairs.iter().any(|&(a, b, la, lb, hw)| {
        let (t, p) = nd_sim::roads::project_on_segment(q, a, b);
        let level = la + (lb - la) * t;
        p.distance_squared(q) < (r + hw) * (r + hw) && level > 0.2 && level < EYE_HEIGHT + 2.8
    })
}

/// [r25-camwalk] How far ahead a walk eye's first view must be open.
const WALK_VIEW: f32 = 6.0;

/// [r25-camwalk] (P25-2) Is the view from `p` along `dir` open for the
/// first [`WALK_VIEW`] metres: no building's lot, column, wall or cliff
/// step, and no low deck at head height (a footbridge's ramp coming down
/// onto the pavement: the photographer's "concrete column" at (4,940) was
/// the underside of one, filling the view a step ahead).
pub(crate) fn walk_view_open(w: &nd_sim::World, ground: &dyn Fn(Vec2) -> f32, p: Vec2, dir: Vec2) -> bool {
    let h = ground(p);
    let mut k = 1.0f32;
    while k <= WALK_VIEW {
        let q = p + dir * k;
        if w.pillars.iter().any(|c| c.at.distance_squared(q) < (WALK_COLUMN - 1.0).powi(2)) {
            return false;
        }
        if w.relief && w.pier_deck_at(p).is_none() {
            let g = ground(q);
            if (g - h).abs() > WALK_WALL_STEP + k * 0.3 {
                return false;
            }
            // A deck low over the ground here: its underside in the face.
            if w.ground.decks_at(q).into_iter().any(|z| z - g > 0.4 && z - g < EYE_HEIGHT + 2.5) {
                return false;
            }
        }
        if w.buildings.values().any(|b| b.land_use != nd_sim::LandUse::Park && w.lots.get(b.lot).is_some_and(|l| l.center.distance_squared(q) < 160.0 * 160.0 && nd_sim::geom::point_in_polygon(q, &l.polygon))) {
            return false;
        }
        k += 1.0;
    }
    true
}

/// [r17-fixes] How far a walk eye looks for a footway to stand on (metres).
pub const WALK_SNAP: f32 = 40.0;

/// The walk camera's yaw (forward = (sin, cos) in x, z) for a sim heading.
fn yaw_of_heading(h: f32) -> f32 {
    h.cos().atan2(h.sin())
}

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Cursor>()
            .init_resource::<CameraMode>()
            .init_resource::<WalkState>()
            .init_resource::<CameraFollow>()
            .init_resource::<CameraFly>()
            .init_resource::<CameraCut>()
            .add_plugins(crate::nav::NavPlugin)
            .add_systems(Update, crate::camera_bookmarks::bookmark_keys.before(control_camera))
            .add_systems(Startup, spawn_camera)
            .add_systems(Update, (control_camera, project_cursor).chain().before(SimSet::Input))
            // After the sim has stepped and the renderer has placed things,
            // so the camera sits on the thing where it is drawn this frame.
            .add_systems(Update, (follow_and_fly, crate::drive::drive_camera, auto_depth).chain().after(SimSet::Sync));
    }
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        Hdr,
        Tonemapping::TonyMcMapface,
        Bloom { intensity: 0.08, low_frequency_boost: 0.4, ..default() },
        DistanceFog {
            color: Color::linear_rgb(0.03, 0.02, 0.07),
            falloff: FogFalloff::Linear { start: 500.0, end: SIGHT },
            ..default()
        },
        Projection::Perspective(PerspectiveProjection { fov: ORBIT_FOV, near: 0.1, ..default() }),
        OrbitCamera { target: Vec3::ZERO, yaw: 0.7, pitch: 0.85, distance: 520.0, lift: 0.0 },
        Transform::from_xyz(0.0, 400.0, 400.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

/// The default orbit tilt (as the camera starts; the pad's level button).
pub const DEFAULT_PITCH: f32 = 0.85;

#[allow(clippy::too_many_arguments)]
pub(crate) fn control_camera(
    time: Res<Time>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut flags: ResMut<UiFlags>,
    mut sim: ResMut<Sim>,
    mut mode: ResMut<CameraMode>,
    mut walk: ResMut<WalkState>,
    mut q: Query<(&mut OrbitCamera, &mut Transform, &mut Projection, &mut DistanceFog)>,
    mut drive: ResMut<crate::drive::Drive>,
    mut cursors: Query<&mut CursorOptions, With<PrimaryWindow>>,
    tools: Res<crate::tools::ToolState>,
    (mut follow, mut fly): (ResMut<CameraFollow>, ResMut<CameraFly>),
    (mut nav, settings, mut pad, mut remote): (ResMut<NavInput>, Res<NavSettings>, ResMut<NavPad>, ResMut<NavRemote>),
) {
    let Ok((mut cam, mut tf, mut proj, mut fog)) = q.single_mut() else { return };
    let dt = time.delta_secs();
    // [laptop-nav] The on-screen pad's buttons and the remote API's timed
    // holds, as rates; a tap is a short step at once.
    let mut padmove = pad.hold;
    if !pad.tap.is_zero() && dt > 0.0 {
        padmove.add(pad.tap.scaled(TAP_SECS / dt));
    }
    for (m, left) in remote.holds.iter_mut() {
        padmove.add(*m);
        *left -= dt;
    }
    remote.holds.retain(|(_, left)| *left > 0.0);
    pad.hold = NavMove::default();
    pad.tap = NavMove::default();
    // [laptop-nav] Drags follow the cursor (remote desktops too), the raw
    // motion only where the cursor cannot (`nav`).
    let drag = nav.drag_delta();
    let turn_k = settings.turn_speed;
    let tilt_k = if settings.invert_tilt { -turn_k } else { turn_k };
    let alt = keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight);
    let shift_held = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let role = left_drag_role(nav.left_on_map && buttons.pressed(MouseButton::Left), alt, shift_held && !tools.captures_shift_drag(), tools.tool == crate::tools::Tool::Inspect, settings.left_drag_pan, nav.left_dragging);
    // Walk mode without mouselook: the pointer stays free and a drag turns
    // the head (asked for, or the raw motion is unusable here).
    let drag_look = settings.drag_look || !nav.raw_reliable;
    // [camera] A loaded or new city: the followed id means someone else now.
    if follow.target.is_some() && follow.generation != sim.generation {
        follow.stop();
        fly.flight = None;
    }
    // [camera] Escape first ends a follow (and its point of view) or a
    // flight, and is used up by it: the selection stays for a second Escape.
    if keys.just_pressed(KeyCode::Escape) && !flags.data_view && (follow.target.is_some() || fly.flying()) {
        follow.stop();
        fly.flight = None;
        if *mode == CameraMode::Walk {
            *mode = CameraMode::Orbit;
        }
        keys.clear_just_pressed(KeyCode::Escape);
    }
    // Following something with a heading: Walk view is their point of view.
    let pov_capable = follow.target.and_then(|t| thing_pose(&sim, t)).is_some_and(|p| p.heading.is_some());
    let locked = follow.target.is_some() || fly.flying();
    // egui uses Tab for focus traversal and takes typed keys while a text
    // field has focus, so the one-shot keys stand down then. Escape always
    // works: it is how you get off the pavement.
    let typing = flags.keyboard_captured;
    let key = |k: KeyCode| !typing && keys.just_pressed(k);
    // Held movement keys stand down too: typing "Westside" into a name
    // field must not pan and turn the camera.
    let held = |k: KeyCode| !typing && keys.pressed(k);

    // Tab toggles walk mode; Escape leaves it. [r5-drive] Shift+Tab gets
    // into a car (and out); Tab or Escape out of it goes back to Orbit.
    if key(KeyCode::Tab) && shift_held {
        *mode = if *mode == CameraMode::Drive { CameraMode::Orbit } else { CameraMode::Drive };
    } else if key(KeyCode::Tab) {
        *mode = if *mode == CameraMode::Orbit { CameraMode::Walk } else { CameraMode::Orbit };
    } else if keys.just_pressed(KeyCode::Escape) && !flags.data_view && mode.street() {
        *mode = CameraMode::Orbit;
    }
    let pov = *mode == CameraMode::Walk && pov_capable;
    // [chase-cam] F: the chase view or the high one, while following.
    if key(KeyCode::KeyF) && follow.target.is_some() && *mode == CameraMode::Orbit {
        let next = if follow.view == FollowView::Chase { FollowView::High } else { FollowView::Chase };
        follow.set_view(next);
        if let Some(sel) = follow.target.filter(|_| next == FollowView::High) {
            fly.to(FlyGoal::Thing(sel), Some(zoom_distance(&sim, sel) * 1.3), Some(0.62));
        }
    }
    // [r25-camwalk] (P25-2) A new or loaded city ends a walk (it went on
    // in the new city from the old one's pavement); the orbit stays where
    // the new city put it. (A drive ends in `drive::drive_input`.)
    if walk.generation != sim.generation {
        walk.generation = sim.generation;
        if *mode == CameraMode::Walk && walk.last_mode == CameraMode::Walk {
            *mode = CameraMode::Orbit;
            walk.keep_orbit = true;
        }
    }
    if *mode != walk.last_mode {
        let prev = walk.last_mode;
        walk.last_mode = *mode;
        let keep_orbit = std::mem::take(&mut walk.keep_orbit);
        // [r5-drive] Out of the car: the orbit over where it stopped.
        let left_car = if prev == CameraMode::Drive { drive.end(&mut sim) } else { None };
        // [r19-ui2] (UI-53) Out of the car: the driving keys toast goes too.
        if prev == CameraMode::Drive {
            flags.drop_toast(DRIVE_TOAST);
        }
        match *mode {
            CameraMode::Walk => {
                // Step onto the pavement nearest the orbit target, facing along the street.
                // [r25-camwalk] (P25-2) On open pavement clear of walls,
                // columns and parked cars (`walk_start`).
                let target = Vec2::new(cam.target.x, cam.target.z);
                let (p, yaw) = walk_start(&sim.world, target);
                walk.pos = Vec3::new(p.x, walk_eye_at(&sim.world, p), p.y);
                walk.generation = sim.generation;
                walk.yaw = yaw;
                walk.pitch = -0.05;
                *proj = Projection::Perspective(PerspectiveProjection { fov: WALK_FOV, near: 0.08, ..default() });
                fog.falloff = FogFalloff::Linear { start: 120.0, end: 900.0 };
                // A followed thing without a heading (a building) has no
                // point of view: walking starts beside it and ends the follow.
                if !pov && follow.target.is_some() {
                    follow.stop();
                }
                follow.pov_look = Vec2::ZERO;
                // Through someone's eyes the pointer stays free for the
                // banner's buttons; walking yourself, the mouse is the head.
                // [laptop-nav] Unless the head turns by dragging.
                let free = pov || drag_look;
                for mut c in &mut cursors {
                    c.grab_mode = if free { CursorGrabMode::None } else { CursorGrabMode::Locked };
                    c.visible = free;
                }
            }
            CameraMode::Drive => {
                // [r5-drive] Into a car on the street nearest the view.
                let near = match prev {
                    CameraMode::Walk => Vec2::new(walk.pos.x, walk.pos.z),
                    _ => Vec2::new(cam.target.x, cam.target.z),
                };
                follow.stop();
                fly.flight = None;
                // (Already in one: the remote API's `drive` put it there.)
                let car = if drive.active() { drive.car } else { drive.begin(&mut sim, near) };
                match car {
                    Some(_) => {
                        *proj = Projection::Perspective(PerspectiveProjection { fov: DRIVE_FOV, near: 0.1, ..default() });
                        flags.message = DRIVE_TOAST.into();
                    }
                    None => {
                        flags.message = "No street to drive on here yet: build a road first.".into();
                        *mode = CameraMode::Orbit;
                        walk.last_mode = CameraMode::Orbit;
                        *proj = Projection::Perspective(PerspectiveProjection { fov: ORBIT_FOV, near: 0.1, ..default() });
                    }
                }
                for mut c in &mut cursors {
                    c.grab_mode = CursorGrabMode::None;
                    c.visible = true;
                }
            }
            CameraMode::Orbit if keep_orbit => {
                *proj = Projection::Perspective(PerspectiveProjection { fov: ORBIT_FOV, near: 0.1, ..default() });
                fog.falloff = FogFalloff::Linear { start: 500.0, end: SIGHT };
                for mut c in &mut cursors {
                    c.grab_mode = CursorGrabMode::None;
                    c.visible = true;
                }
            }
            CameraMode::Orbit if left_car.is_some() => {
                let car = left_car.expect("checked");
                cam.target = Vec3::new(car.pos.x, car.floor, car.pos.y);
                cam.distance = 70.0;
                // Behind the car, looking the way it faced.
                cam.yaw = (-car.heading.cos()).atan2(-car.heading.sin());
                cam.pitch = 0.6;
                *proj = Projection::Perspective(PerspectiveProjection { fov: ORBIT_FOV, near: 0.1, ..default() });
                fog.falloff = FogFalloff::Linear { start: 500.0, end: SIGHT };
                for mut c in &mut cursors {
                    c.grab_mode = CursorGrabMode::None;
                    c.visible = true;
                }
            }
            CameraMode::Orbit => {
                cam.target = Vec3::new(walk.pos.x, 0.0, walk.pos.z);
                cam.distance = cam.distance.min(140.0);
                cam.yaw = walk.yaw + std::f32::consts::PI;
                *proj = Projection::Perspective(PerspectiveProjection { fov: ORBIT_FOV, near: 0.1, ..default() });
                fog.falloff = FogFalloff::Linear { start: 500.0, end: SIGHT };
                for mut c in &mut cursors {
                    c.grab_mode = CursorGrabMode::None;
                    c.visible = true;
                }
            }
        }
    }

    // [r5-drive] At the wheel: `drive::drive_input` reads the keys and
    // `drive::drive_camera` places the eye.
    if *mode == CameraMode::Drive {
        return;
    }
    // [camera] Their point of view: `follow_and_fly` places the eye; here
    // only the head turns, with a right-drag, and springs back when let go.
    if *mode == CameraMode::Walk && pov {
        // [laptop-nav] Or Alt+left-drag, Q/E and R/F, the pad.
        let (_, kturn, klook) = walk_keys(held);
        let dragging = buttons.pressed(MouseButton::Right) || role == LeftDrag::Orbit;
        let keyed = kturn != 0.0 || klook != 0.0 || padmove.yaw != 0.0 || padmove.tilt != 0.0;
        if dragging || keyed {
            let d = if dragging { drag } else { Vec2::ZERO };
            follow.pov_look.x += -d.x * LOOK_SPEED * turn_k + (kturn + padmove.yaw) * 1.2 * dt;
            follow.pov_look.y = (follow.pov_look.y - d.y * LOOK_SPEED * tilt_k + (klook + padmove.tilt) * dt).clamp(-1.2, 1.2);
        } else {
            let k = (dt * 2.5).min(1.0);
            follow.pov_look *= 1.0 - k;
        }
        for mut c in &mut cursors {
            if c.grab_mode != CursorGrabMode::None {
                c.grab_mode = CursorGrabMode::None;
                c.visible = true;
            }
        }
        return;
    }
    if *mode == CameraMode::Walk {
        // [laptop-nav] Mouselook from the raw motion; where that is not
        // usable (a remote desktop) or not wanted, the pointer is set free
        // and a left- or right-drag turns the head. Keys and the pad too.
        let want = if drag_look { CursorGrabMode::None } else { CursorGrabMode::Locked };
        for mut c in &mut cursors {
            if c.grab_mode != want {
                c.grab_mode = want;
                c.visible = drag_look;
                if drag_look && !settings.drag_look {
                    flags.message = "No usable mouse motion here (a remote desktop?): drag to look round, or Q/E and R/F.".into();
                }
            }
        }
        let look = if drag_look {
            let held_button = buttons.pressed(MouseButton::Left) || buttons.pressed(MouseButton::Right);
            if held_button && !flags.pointer_over_ui { drag } else { Vec2::ZERO }
        } else {
            nav.note_walk_look();
            nav.raw
        };
        let (kmove, kturn, klook) = walk_keys(held);
        walk.yaw += -look.x * LOOK_SPEED * turn_k + (kturn + padmove.yaw) * 1.6 * dt;
        walk.pitch = (walk.pitch - look.y * LOOK_SPEED * tilt_k + (klook + padmove.tilt) * dt).clamp(-1.35, 1.35);
        let (sy, cy) = walk.yaw.sin_cos();
        let forward = Vec3::new(sy, 0.0, cy);
        // right = forward x up in this Y-up, right-handed world.
        let right = Vec3::new(-cy, 0.0, sy);
        let step = kmove + padmove.pan + Vec2::new(0.0, padmove.zoom);
        let mv = right * step.x + forward * step.y;
        let run = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        let speed = if run { RUN_SPEED } else { WALK_SPEED };
        if mv != Vec3::ZERO {
            walk.pos += mv.normalize() * speed * dt;
        }
        // [r23-views] Anywhere the world has something: every island and
        // every tile that could be bought (it was the land owned, and on the
        // island map the farthest islands' shores were out of reach).
        let (lo, hi) = sim.world.view_extent();
        walk.pos.x = walk.pos.x.clamp(lo.x, hi.x);
        walk.pos.z = walk.pos.z.clamp(lo.y, hi.y);
        // Eyes above whatever is underfoot: hills, bridge decks.
        // [r25-viewdeck] On a pier, its deck (over the water under it).
        // [r25-camwalk] The surface nearest the feet: walking under a
        // viaduct or a footbridge the eye stays on the street (it jumped up
        // onto the deck, `surface_height` being the deck wherever there is
        // one); onto a bridge from its abutment it carries on along the deck.
        let at = Vec2::new(walk.pos.x, walk.pos.z);
        let feet = walk.pos.y - EYE_HEIGHT;
        walk.pos.y = EYE_HEIGHT + sim.world.surface_height_near(at, feet).max(sim.world.pier_deck_at(at).unwrap_or(f32::MIN)).max(sand_underfoot(&sim.world, at));
        let (sp, cp) = walk.pitch.sin_cos();
        let look = Vec3::new(sy * cp, sp, cy * cp);
        tf.translation = walk.pos;
        tf.look_to(look, Vec3::Y);
        return;
    }

    // [chase-cam] The chase camera: a right-drag (or Q/E) turns it round
    // the subject for a moment, the wheel (or [ ]) zooms it in and out;
    // `follow_and_fly` places it.
    let chase = follow.target.is_some() && follow.view == FollowView::Chase && !fly.flying() && follow.target.and_then(|t| chase_subject(&sim, t)).is_some();
    if chase {
        let mut turn = Vec2::ZERO;
        let dragging = (buttons.pressed(MouseButton::Right) && !tools.captures_right_drag()) || role == LeftDrag::Orbit;
        if dragging {
            turn += Vec2::new(drag.x * turn_k, drag.y * tilt_k) * 0.005;
        }
        // [laptop-nav] Q/E, Home/End (or Shift+W/S), the pad and a rotate gesture.
        let mut km = orbit_keys(held, shift_held, KeyCaptures { brackets: tools.captures_brackets(), pages: tools.captures_pages() });
        km.add(padmove);
        turn.x -= km.yaw * 1.2 * dt + nav.rotate;
        turn.y += km.tilt * dt;
        follow.nudge.turn(turn);
        let turning = dragging || km.yaw != 0.0 || km.tilt != 0.0 || nav.rotate != 0.0;
        follow.nudge.settle(dt, turning);
        let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
        if !flags.pointer_over_ui && !tools.captures_wheel(ctrl) && nav.zoom != 0.0 {
            follow.nudge.zoom_by(nav.zoom);
        }
        if km.zoom != 0.0 {
            follow.nudge.zoom_by(km.zoom * 1.5 * dt / 0.12);
        }
        return;
    }

    // F6: focus the busiest junction, close enough to watch the driving.
    // [camera] None of the jumps while the camera is locked on something.
    if key(KeyCode::F6) && !locked {
        let roads = &sim.world.roads;
        let cars: Vec<Vec2> = sim.world.traffic.cars.values().map(|c| c.pos).collect();
        let mut best: Option<(usize, Vec2)> = None;
        for node in roads.nodes.iter() {
            let alive = node.segments.iter().filter(|&&s| roads.segment(s).alive).count();
            if alive < 3 {
                continue;
            }
            let n = cars.iter().filter(|p| p.distance(node.pos) < 60.0).count();
            if best.map_or(true, |(bn, _)| n > bn) {
                best = Some((n, node.pos));
            }
        }
        if let Some((_, p)) = best {
            cam.target = Vec3::new(p.x, 0.0, p.y);
            cam.distance = 75.0;
            cam.pitch = 0.75;
        }
    }
    // F7 / Shift+F8 / F9: jump to a random low, middle or high tier
    // building. [fix/review-app] Plain F8 is "Flag for Claude" (flags.rs):
    // jumping there too made every F8 flag record the wrong view.
    let shifted = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    for (k, tier, needs_shift) in [(KeyCode::F7, Tier::Low, false), (KeyCode::F8, Tier::Mid, true), (KeyCode::F9, Tier::High, false)] {
        if key(k) && (!needs_shift || shifted) && !locked {
            let candidates: Vec<_> = sim.world.buildings.values().filter(|b| b.tier == tier && b.land_use != nd_sim::LandUse::Park).filter_map(|b| sim.world.lots.get(b.lot)).map(|l| l.center).collect();
            if let Some(c) = candidates.choose(&mut rand::rng()) {
                cam.target = Vec3::new(c.x, 0.0, c.y);
                cam.distance = 110.0;
                cam.pitch = 0.55;
            }
        }
    }

    // F12: jump to a random park.
    if key(KeyCode::F12) && !locked {
        let candidates: Vec<_> = sim.world.lots.values().filter(|l| l.park.is_some()).map(|l| l.center).collect();
        if let Some(c) = candidates.choose(&mut rand::rng()) {
            cam.target = Vec3::new(c.x, 0.0, c.y);
            cam.distance = 90.0;
            cam.pitch = 0.6;
        }
    }
    // F5: jump to a station or freight yard.
    if key(KeyCode::F5) && !locked {
        let candidates: Vec<_> = sim.world.buildings.values().filter(|b| b.rail.is_some()).filter_map(|b| sim.world.lots.get(b.lot)).map(|l| l.center).collect();
        if let Some(c) = candidates.choose(&mut rand::rng()) {
            cam.target = Vec3::new(c.x, 0.0, c.y);
            cam.distance = 140.0;
            cam.pitch = 0.55;
        }
    }
    // F11: jump to a random power plant.
    if key(KeyCode::F11) && !locked {
        let candidates: Vec<_> = sim.world.buildings.values().filter(|b| b.plant.is_some()).filter_map(|b| sim.world.lots.get(b.lot)).map(|l| l.center).collect();
        if let Some(c) = candidates.choose(&mut rand::rng()) {
            cam.target = Vec3::new(c.x, 0.0, c.y);
            cam.distance = 150.0;
            cam.pitch = 0.5;
        }
    }

    // Rotate with the right mouse button (or Alt+left), pan with the
    // middle button, Shift+left or (Inspect tool) a plain left-drag.
    // The District brush erases with a right-drag: no orbit then. [r19-ui2]
    // The zone brush and marquee un-zone with Shift+drag (no Shift pan).
    if (buttons.pressed(MouseButton::Right) && !tools.captures_right_drag()) || role == LeftDrag::Orbit {
        cam.yaw -= drag.x * 0.005 * turn_k;
        cam.pitch = (cam.pitch + drag.y * 0.005 * tilt_k).clamp(min_pitch(tools.depth), MAX_PITCH);
    } else if !locked && (buttons.pressed(MouseButton::Middle) || role == LeftDrag::Pan) {
        drag_pan(&mut cam, drag);
    }

    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    // [laptop-nav] The wheel, a pinch and Ctrl+scroll zoom; a touchpad's
    // two-finger scroll pans (`nav::scroll_effect`); a rotate gesture turns.
    // Ctrl+wheel sizes the Road tool's roundabout instead of zooming.
    if !flags.pointer_over_ui && !tools.captures_wheel(ctrl) && !fly.flying() {
        if nav.zoom != 0.0 {
            cam.distance = wheel_zoom(cam.distance, nav.zoom, orbit_max(&sim.world));
        }
        if nav.pan != Vec2::ZERO && !locked {
            drag_pan(&mut cam, nav.pan);
        }
        cam.yaw += nav.rotate;
    }

    // Keyboard and pad: pan, zoom, turn and tilt. [tools] The Road tool
    // keeps [ ] and Page Up/Down for its levels: . and , zoom then.
    let mut km = orbit_keys(held, shift_held, KeyCaptures { brackets: tools.captures_brackets(), pages: tools.captures_pages() });
    km.add(padmove);
    if km.pan != Vec2::ZERO && !locked {
        let (s, c) = cam.yaw.sin_cos();
        let right = Vec3::new(c, 0.0, -s);
        let forward = Vec3::new(-s, 0.0, -c);
        let speed = cam.distance * 0.9 * dt;
        cam.target += (right * km.pan.x + forward * km.pan.y) * speed;
    }
    if km.zoom != 0.0 && !fly.flying() {
        cam.distance = (cam.distance * (-1.5 * dt * km.zoom).exp()).clamp(ORBIT_MIN, orbit_max(&sim.world));
    }
    cam.yaw += km.yaw * 1.2 * dt;
    if km.tilt != 0.0 {
        cam.pitch = (cam.pitch + km.tilt * 0.9 * dt).clamp(min_pitch(tools.depth), MAX_PITCH);
    }
    // [laptop-nav] The pad's compass: turn to face north (and level the tilt).
    if pad.north {
        let goal = north_of(cam.yaw);
        let k = (dt * 8.0).min(1.0);
        cam.yaw += (goal - cam.yaw) * k;
        if pad.level {
            cam.pitch += (DEFAULT_PITCH - cam.pitch) * k;
        }
        if (goal - cam.yaw).abs() < 0.002 && (!pad.level || (DEFAULT_PITCH - cam.pitch).abs() < 0.002) {
            cam.yaw = goal;
            pad.north = false;
            pad.level = false;
        }
    }

    // [pt-ux] Back above the ground once the view leaves Underground.
    cam.pitch = settle_pitch(cam.pitch, tools.depth, dt);
    // The orbit centre rides on the ground, eased so hills do not jolt it.
    let ground = sim.world.surface_height(Vec2::new(cam.target.x, cam.target.z));
    cam.target.y += (ground - cam.target.y) * (dt * 6.0).min(1.0);
    let depth = tools.depth;
    place_orbit(&mut cam, &mut tf, camera_bounds(&sim.world), |t, e| orbit_floors(&sim.world, depth, t, e), dt);
}

/// [laptop-nav] Pan the orbit as a drag of `d` pixels: the map moves with
/// the pointer.
pub(crate) fn drag_pan(cam: &mut OrbitCamera, d: Vec2) {
    let (s, c) = cam.yaw.sin_cos();
    let right = Vec3::new(c, 0.0, -s);
    let forward = Vec3::new(s, 0.0, c);
    let k = cam.distance * 0.0016;
    cam.target -= right * d.x * k;
    cam.target -= forward * d.y * k;
}

/// [laptop-nav] The orbit distance after `lines` of wheel zoom (+ in):
/// 12% a notch as before, smooth for a touchpad's fractions; up to `max`
/// ([`orbit_max`]).
pub(crate) fn wheel_zoom(distance: f32, lines: f32, max: f32) -> f32 {
    (distance * (1.0 - lines * 0.12).max(0.2)).clamp(ORBIT_MIN, max)
}

/// The nearest the orbit camera comes to what it looks at, metres.
pub(crate) const ORBIT_MIN: f32 = 12.0;
/// [r31-island] (Zoom out further) The farthest, metres: enough to see a
/// 10.8 km real site whole from above (it was held to 2,500 m: "its capped
/// and I wish to move the camera higher up").
pub(crate) const ORBIT_MAX: f32 = 8000.0;
/// [r31-island] The old cap: no map's cap is less.
pub(crate) const ORBIT_OLD_MAX: f32 = 2500.0;

/// [r31-island] (Zoom out further) The farthest the orbit pulls back on
/// this map: about the map's size (1.6 times its half-width, so the whole
/// map and its edge fit the view from above), never under the old 2,500 m
/// nor over [`ORBIT_MAX`].
pub(crate) fn orbit_max(w: &nd_sim::World) -> f32 {
    let (lo, hi) = w.view_extent();
    orbit_max_for(lo.abs().max(hi.abs()).max_element())
}

pub(crate) fn orbit_max_for(half: f32) -> f32 {
    (half * 1.6).clamp(ORBIT_OLD_MAX, ORBIT_MAX)
}

/// The steepest the orbit looks down.
const MAX_PITCH: f32 = 1.5;
/// The lowest the orbit eye goes above ground: just over the horizon.
const GROUND_MIN_PITCH: f32 = 0.08;

/// [pt-ux] How low the orbit may swing: in the Underground view the eye
/// may go below the ground plane and look up at the tunnels from under
/// them; elsewhere it stays just above the horizon.
pub(crate) fn min_pitch(depth: crate::tools::Depth) -> f32 {
    if depth == crate::tools::Depth::Underground { -1.2 } else { GROUND_MIN_PITCH }
}

/// [pt-ux] A pitch below what the view allows (the Underground view was
/// left with the eye under the ground) swings back up within a few frames.
pub(crate) fn settle_pitch(pitch: f32, depth: crate::tools::Depth, dt: f32) -> f32 {
    let lo = min_pitch(depth);
    if pitch >= lo {
        return pitch;
    }
    let next = pitch + (lo - pitch).max(0.05) * (dt * 10.0).min(1.0);
    next.min(lo)
}

/// [r23-views] Where the orbit camera's target may go: everything the
/// world has (`World::view_extent`: every island, every tile that could be
/// bought, every lot) and [`VIEW_MARGIN`] past it, as `(x lo, x hi, z lo,
/// z hi)`. It was the land owned plus 200 m, which kept the farthest
/// islands at the edge of the view.
///
/// [r24-edge] The fifth number is the square the eye stays inside: the
/// land owned's edge ring (`Landscape::edge_ring`), so on a map grown past
/// the first ring the ways' far ends stay past sight from wherever the
/// eye can be. On a map within the first ring it is the old fixed square.
pub(crate) fn camera_bounds(w: &nd_sim::World) -> [f32; 5] {
    let (lo, hi) = w.view_extent();
    let m = VIEW_MARGIN;
    [lo.x - m, hi.x + m, lo.y - m, hi.y + m, w.landscape.edge_ring().eye]
}

/// How far past the last thing in the world the target may go.
pub(crate) const VIEW_MARGIN: f32 = BOUND - nd_sim::landscape::LAND_HALF + 100.0;
/// The eye's square on a map within the first ring (the drawn ground was
/// taken to end at `FAR_GROUND`).
#[cfg(test)]
pub(crate) const EYE_BOUND: f32 = nd_sim::landscape::FAR_GROUND - 100.0;

/// The target stays within the bound. The eye is set from the target,
/// angles and distance; it may go past the bound (looking back at a far
/// island from the sea, or zoomed out at the edge) and only an eye that
/// would leave the drawn ground slides the view back in.
///
/// [r25-camwalk] (P25-1) `floors(target, eye)` keeps the eye over the
/// ground (`orbit_floors`): raised straight up, still looking at the
/// target, at once out of the ground and eased (over `dt`) to see the
/// target over a hill. The angles and distance stay as set, so the eye
/// comes back down as the view leaves the hill.
pub(crate) fn place_orbit(cam: &mut OrbitCamera, tf: &mut Transform, b: [f32; 5], floors: impl Fn(Vec3, Vec3) -> (f32, f32), dt: f32) {
    cam.target.x = cam.target.x.clamp(b[0], b[1]);
    cam.target.z = cam.target.z.clamp(b[2], b[3]);
    let (sy, cy) = cam.yaw.sin_cos();
    let (sp, cp) = cam.pitch.sin_cos();
    let offset = Vec3::new(sy * cp, sp, cy * cp) * cam.distance;
    // An eye that would leave the ground slides the whole view back in,
    // keeping its angle (clamping the eye alone stacked it over the
    // target and the camera looked straight down).
    let eye = cam.target + offset;
    let e = b[4];
    let over = Vec3::new(eye.x - eye.x.clamp(-e, e), 0.0, eye.z - eye.z.clamp(-e, e));
    cam.target -= over;
    let eye = cam.target + offset;
    let (hard, sight) = floors(cam.target, eye);
    let want = (sight - eye.y).max(0.0);
    cam.lift += (want - cam.lift) * (dt * 5.0).clamp(0.0, 1.0);
    let eye = Vec3::new(eye.x, (eye.y + cam.lift).max(hard), eye.z);
    tf.translation = eye;
    tf.look_at(cam.target, Vec3::Y);
}

/// [camera] After the sim has stepped: carry a flight one frame further,
/// else keep the orbit target on the followed thing, or in its point of
/// view put the eye where its eyes are. A followed thing that is gone ends
/// the follow.
#[allow(clippy::too_many_arguments)]
fn follow_and_fly(
    time: Res<Time>,
    sim: Res<Sim>,
    mode: Res<CameraMode>,
    mut walk: ResMut<WalkState>,
    mut follow: ResMut<CameraFollow>,
    mut fly: ResMut<CameraFly>,
    mut flags: ResMut<UiFlags>,
    mut q: Query<(&mut OrbitCamera, &mut Transform)>,
    mut selection: ResMut<Selection>,
    mut cut: ResMut<CameraCut>,
    tools: Res<crate::tools::ToolState>,
) {
    let Ok((mut cam, mut tf)) = q.single_mut() else { return };
    let dt = time.delta_secs().min(0.1);
    let w = &sim.world;
    // [chase-cam] Nothing is cut away unless the chase below says so.
    cut.0.on = false;
    follow.chase_under = false;
    if mode.street() {
        fly.flight = None;
    }
    // [r5-drive] At the wheel: `drive::drive_camera` places the eye.
    if *mode == CameraMode::Drive {
        follow.chase_on = false;
        return;
    }
    if fly.flight.is_some() || follow.target.is_none() || *mode == CameraMode::Walk {
        follow.chase_on = false;
    }
    if let Some(flight) = fly.flight.as_mut() {
        let goal = match flight.goal {
            FlyGoal::Point(p) => Some(p),
            FlyGoal::Thing(sel) => thing_pose(&sim, sel).map(|t| t.pos),
        }
        .or(flight.last_goal);
        let Some(goal) = goal else {
            fly.flight = None;
            return;
        };
        flight.last_goal = Some(goal);
        let (from, from_d, from_p) = *flight.start.get_or_insert((cam.target, cam.distance, cam.pitch));
        let trip = Vec2::new(from.x, from.z).distance(goal);
        if flight.t == 0.0 {
            flight.duration = (0.7 + trip / 1400.0).clamp(0.7, 2.2);
        }
        flight.t = (flight.t + dt / flight.duration).min(1.0);
        let t = flight.t;
        let e = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let to_d = flight.distance.unwrap_or(from_d.min(70.0)).clamp(ORBIT_MIN, orbit_max(w));
        let to_p = flight.pitch.unwrap_or(0.7).clamp(0.08, 1.5);
        // Out and back in over a long trip, so the move reads as travel.
        let hop = (trip * 0.45).min(700.0) * (std::f32::consts::PI * e).sin();
        let g = Vec3::new(goal.x, w.surface_height(goal), goal.y);
        cam.target = from.lerp(g, e);
        cam.distance = (from_d.ln() + (to_d.ln() - from_d.ln()) * e).exp() + hop;
        cam.pitch = from_p + (to_p - from_p) * e;
        if let Some(to_y) = flight.yaw {
            // The short way round.
            let from_y = *flight.start_yaw.get_or_insert(cam.yaw);
            let turn = (to_y - from_y + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            cam.yaw = from_y + turn * e;
        }
        place_orbit(&mut cam, &mut tf, camera_bounds(&sim.world), |t, e| orbit_floors(w, tools.depth, t, e), dt);
        if flight.t >= 1.0 {
            fly.flight = None;
        }
        return;
    }
    let Some(sel) = follow.target else { return };
    if let Selection::Car(id) = sel {
        if let Some(car) = w.traffic.cars.get(id) {
            follow.driver = w.citizens.contains_key(car.citizen).then_some(car.citizen);
        }
    }
    let Some(pose) = thing_pose(&sim, sel) else {
        // A car that parked: stay with its driver, now on foot.
        if let Some(d) = follow.driver.take().filter(|d| w.citizens.contains_key(*d)) {
            follow.target = Some(Selection::Citizen(d));
            // The inspector was on the car: it moves to the driver too.
            if *selection == sel {
                *selection = Selection::Citizen(d);
            }
            flags.message = format!("{} parked; following them on foot.", w.citizens[d].name);
            return;
        }
        // [r8] (Harvey flag 4) A lorry says where it went.
        let note = match sel {
            Selection::Car(id) => w.lorry_note(id).map(|n| format!("Stopped following: the lorry {n}.")),
            _ => None,
        };
        follow.stop();
        flags.message = note.unwrap_or_else(|| "Stopped following: they are gone.".into());
        return;
    };
    if *mode == CameraMode::Walk {
        let Some(h) = pose.heading else { return };
        // Turn with them, smoothed: a car's heading twitches at junctions.
        let want = yaw_of_heading(h);
        let yaw = match follow.pov_yaw {
            Some(y) => lerp_angle(y, want, (dt * 4.0).min(1.0)),
            None => want,
        };
        follow.pov_yaw = Some(yaw);
        walk.pos = Vec3::new(pose.pos.x, pose.eye, pose.pos.y);
        walk.yaw = yaw + follow.pov_look.x;
        walk.pitch = (-0.06 + follow.pov_look.y).clamp(-1.35, 1.35);
        let (sy, cy) = walk.yaw.sin_cos();
        let (sp, cp) = walk.pitch.sin_cos();
        let look = Vec3::new(sy * cp, sp, cy * cp);
        // A little forward of the head, so their own body is not in view.
        let ahead = Vec3::new(yaw.sin(), 0.0, yaw.cos()) * 0.3;
        tf.translation = walk.pos + ahead;
        tf.look_to(look, Vec3::Y);
        return;
    }
    // [chase-cam] Low behind it, looking where it goes.
    if let Some(sub) = chase_subject(&sim, sel).filter(|_| follow.view == FollowView::Chase) {
        if !follow.chase_on {
            follow.chase_on = true;
            let from = (tf.translation, tf.translation + tf.forward().as_vec3() * 30.0);
            follow.chase.restart(Some(from));
        }
        let nudge = follow.nudge;
        let p = sub.kind.profile();
        let pose = follow.chase.step(&sub, &nudge, dt);
        let eye = if sub.underground {
            // In a tunnel: no ground over it to keep above; keep off the
            // tunnel floor.
            Vec3::new(pose.eye.x, pose.eye.y.max(sub.floor + 1.0), pose.eye.z)
        } else {
            clear_ground(pose.eye, pose.focus, |q| chase_ground(w, q), 0.6)
        };
        tf.translation = eye;
        tf.look_at(pose.look_at, Vec3::Y);
        // The orbit camera keeps the same eye, so the view does not jump
        // when the follow ends and the remote API reports where it is.
        let base = Vec3::new(sub.pos.x, sub.floor, sub.pos.y);
        let off = eye - base;
        let d = off.length().max(0.5);
        cam.target = base;
        cam.distance = d;
        cam.yaw = off.x.atan2(off.z);
        cam.pitch = (off.y / d).clamp(-1.0, 1.0).asin();
        let ground_eye = if sub.underground { sub.floor } else { w.surface_height_near(Vec2::new(eye.x, eye.z), sub.floor) };
        cut.0 = Cut::for_pose(&crate::chase::Pose { eye, ..pose }, &p, ground_eye, sub.floor);
        cut.0.on = !follow.cutaway_off;
        follow.chase_under = sub.underground;
        return;
    }
    follow.chase_on = false;
    cam.target = Vec3::new(pose.pos.x, w.surface_height(pose.pos), pose.pos.y);
    place_orbit(&mut cam, &mut tf, camera_bounds(&sim.world), |t, e| orbit_floors(w, tools.depth, t, e), dt);
}

/// [chase-cam] Chasing something into a tunnel or the metro switches the
/// Underground view on (the surface hidden, the tunnels drawn), and back
/// off when it comes up or the follow ends; a view the player picked is
/// left alone.
fn auto_depth(mut follow: ResMut<CameraFollow>, mut tools: ResMut<crate::tools::ToolState>) {
    use crate::tools::Depth;
    if follow.chase_under {
        if !follow.auto_under && tools.depth == Depth::Ground {
            tools.depth = Depth::Underground;
            follow.auto_under = true;
        }
    } else if follow.auto_under {
        follow.auto_under = false;
        if tools.depth == Depth::Underground {
            tools.depth = Depth::Ground;
        }
    }
}

fn project_cursor(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<OrbitCamera>>,
    mode: Res<CameraMode>,
    flags: Res<UiFlags>,
    sim: Res<Sim>,
    mut cursor: ResMut<Cursor>,
) {
    cursor.ground = None;
    cursor.ray = None;
    if mode.street() || flags.pointer_over_ui {
        return;
    }
    let Ok(window) = windows.single() else { return };
    let Ok((camera, gt)) = cameras.single() else { return };
    let Some(pos) = window.cursor_position() else { return };
    let Ok(ray) = camera.viewport_to_world(gt, pos) else { return };
    let dir = ray.direction.as_vec3();
    cursor.ray = Some((ray.origin, dir));
    let Some(g) = ray_ground(&sim.world, ray.origin, dir) else { return };
    cursor.view_dist = ray.origin.distance(Vec3::new(g.x, sim.world.surface_height(g), g.y));
    cursor.ground = Some(g);
}

#[cfg(test)]
mod pitch_tests {
    use super::*;
    use crate::tools::Depth;

    /// [r25-flags] (PT30-1) A click on a hill's top lands on the hill, not
    /// on the ground behind it: a 60 m cone at the origin, seen from the
    /// south at a shallow angle, aimed at its summit.
    #[test]
    fn a_ray_at_a_hilltop_stops_on_the_hill() {
        let hill = |p: Vec2| (60.0 - p.length()).max(0.0);
        let eye = Vec3::new(0.0, 120.0, 400.0);
        let dir = (Vec3::new(0.0, 58.0, 3.0) - eye).normalize();
        let p = ray_march(hill, eye, dir).expect("the ray meets the hill");
        assert!(p.length() < 6.0, "on the summit, got {p}");
        // What the old walk did: start where the ray meets height 0 and
        // re-intersect at the height there. That is far behind the hill.
        let plane = eye + dir * (-eye.y / dir.y);
        assert!(Vec2::new(plane.x, plane.z).length() > 300.0, "the plane's answer is behind the hill");
        assert!(hill(Vec2::new(plane.x, plane.z)) == 0.0);
        // Flat ground: the plane's own point. A ray past the hill's side
        // goes on to the ground beyond.
        let p = ray_march(|_| 0.0, eye, dir).unwrap();
        assert!((p - Vec2::new(plane.x, plane.z)).length() < 0.1);
        let dir = (Vec3::new(200.0, 0.0, -100.0) - eye).normalize();
        let p = ray_march(hill, eye, dir).unwrap();
        assert!((p - Vec2::new(200.0, -100.0)).length() < 0.5, "{p}");
        // Under the surface: no answer (the caller keeps the old one).
        assert!(ray_march(hill, Vec3::new(0.0, 10.0, 0.0), Vec3::NEG_Y).is_none());
    }

    #[test]
    fn only_underground_goes_below_the_horizon() {
        assert!(min_pitch(Depth::Underground) < 0.0);
        assert_eq!(min_pitch(Depth::Ground), GROUND_MIN_PITCH);
        assert_eq!(min_pitch(Depth::Sky), GROUND_MIN_PITCH);
    }

    #[test]
    fn leaving_underground_swings_back_up() {
        // Allowed underground: untouched.
        assert_eq!(settle_pitch(-0.9, Depth::Underground, 0.016), -0.9);
        // Above ground it rises, never past the limit, and gets there.
        let mut p = -0.9;
        let mut last = p;
        for _ in 0..120 {
            p = settle_pitch(p, Depth::Ground, 1.0 / 60.0);
            assert!(p >= last && p <= GROUND_MIN_PITCH);
            last = p;
        }
        assert_eq!(p, GROUND_MIN_PITCH);
        // A pitch already allowed stays.
        assert_eq!(settle_pitch(0.7, Depth::Ground, 0.016), 0.7);
    }

    /// [r23-views] Looking back at an island near the map's edge from the
    /// sea side, zoomed out: the target stays on the island (it used to be
    /// dragged 300+ m back toward the city).
    #[test]
    fn eye_past_the_edge_keeps_the_target() {
        let b = [-3300.0, 3300.0, -3300.0, 3300.0, EYE_BOUND];
        let mut cam = OrbitCamera { target: Vec3::new(240.0, 0.0, 1650.0), yaw: 0.0, pitch: 0.6, distance: 1200.0, lift: 0.0 };
        let mut tf = Transform::default();
        place_orbit(&mut cam, &mut tf, b, |_, _| (f32::MIN, f32::MIN), 0.016);
        assert_eq!(cam.target, Vec3::new(240.0, 0.0, 1650.0));
        assert!(tf.translation.z > 2500.0);
        // Only an eye off the drawn ground slides the view in.
        let mut cam = OrbitCamera { target: Vec3::new(0.0, 0.0, 3300.0), yaw: 0.0, pitch: 0.1, distance: 2500.0, lift: 0.0 };
        place_orbit(&mut cam, &mut tf, b, |_, _| (f32::MIN, f32::MIN), 0.016);
        assert!(tf.translation.z <= EYE_BOUND + 0.01);
    }
}

/// [r25-camwalk] (P25-1, P25-2) The orbit eye over the ground, and where
/// walk mode sets the eye down.
#[cfg(test)]
mod r25_camwalk_tests {
    use super::*;

    /// [r43-surf] Out on the beach a walker's eye is over the sand as drawn,
    /// though the simulation has open water there.
    #[test]
    fn a_walker_stands_on_the_beach() {
        use nd_sim::landscape::{LandscapeParams, LandscapePreset};
        let land = LandscapeParams { climate: nd_sim::Climate::Tropical, ..LandscapeParams::preset(LandscapePreset::Islands, 3) };
        let w = nd_sim::World::new(nd_sim::WorldConfig { landscape: land, ..Default::default() });
        let coast = nd_procgen::terrain::coast::Coast::of(&w);
        let half = w.landscape.land_half() - 40.0;
        let p = (0..40_000)
            .map(|k| Vec2::new(-half + (k % 200) as f32 / 200.0 * 2.0 * half, -half + (k / 200) as f32 / 200.0 * 2.0 * half))
            .find(|p| coast.at(*p).is_some_and(|s| s.d < -3.0 && s.up() > 9.0))
            .expect("a wide beach");
        nd_procgen::drawn_ground::install(nd_procgen::drawn_ground::DrawnGround::new(&w));
        let sand = coast.floor(p).unwrap();
        let eye = walk_eye_at(&w, p);
        assert!(sand > 0.5 && (eye - EYE_HEIGHT - sand).abs() < 0.35, "eye {eye} over sand at {sand}");
        // Set down there it stays there, and on the bank behind the sand,
        // where the simulation's ground dips to the water, it is over the
        // bank as drawn.
        assert!(walk_start(&w, p).0.distance(p) < 6.0);
        for k in 0..60 {
            let q = p + (coast.at(p + Vec2::X).unwrap().d - coast.at(p - Vec2::X).unwrap().d) * Vec2::X * k as f32 * 0.5;
            assert!(walk_eye_at(&w, q) - EYE_HEIGHT > chase_ground(&w, q) - 0.35, "at {q}");
        }
    }

    /// A sheer 30 m wall along x = 0 (the hill side for x > 0).
    fn cliff(p: Vec2) -> f32 {
        if p.x >= 0.0 { 30.0 } else { 0.0 }
    }

    #[test]
    fn the_eye_floor_keeps_clear_and_rises_smoothly() {
        // Flat ground: just the clearance.
        assert_eq!(eye_floor(|_| 0.0, Vec2::new(10.0, 4.0)), ORBIT_CLEARANCE);
        // Walking an eye up to the cliff and over it: never under the
        // ground plus the clearance, and no jump bigger than a ring's step.
        let mut last: Option<f32> = None;
        let mut x = -60.0f32;
        let mut worst = 0.0f32;
        while x <= 10.0 {
            let at = Vec2::new(x, 3.0);
            let f = eye_floor(cliff, at);
            assert!(f >= cliff(at) + ORBIT_CLEARANCE - 1e-4, "under the ground at x {x}: {f}");
            if let Some(l) = last {
                worst = worst.max(f - l);
            }
            last = Some(f);
            x += 0.05;
        }
        assert!(worst <= FLOOR_FALL * FLOOR_RING + 0.01, "jumped {worst} m");
        // It starts rising well before the wall.
        assert!(eye_floor(cliff, Vec2::new(-10.0, 0.0)) > 20.0);
        // And is back to the clearance once out of reach.
        assert_eq!(eye_floor(cliff, Vec2::new(-FLOOR_REACH - 1.0, 0.0)), ORBIT_CLEARANCE);
    }

    /// The photographer's view (P25-1): target at the foot of a hill, the
    /// eye 200 m out at pitch 0.5 lands inside it. Lifted, it is over the
    /// hill; the angles and distance stay as set.
    #[test]
    fn an_orbit_eye_in_a_hill_is_lifted_out() {
        let hill = |p: Vec2| (160.0 - (p - Vec2::new(0.0, 200.0)).length() * 0.8).max(0.0);
        let b = [-3300.0, 3300.0, -3300.0, 3300.0, EYE_BOUND];
        let mut cam = OrbitCamera { target: Vec3::new(0.0, 0.0, 0.0), yaw: 0.0, pitch: 0.5, distance: 200.0, lift: 0.0 };
        let mut tf = Transform::default();
        place_orbit(&mut cam, &mut tf, b, |_, _| (f32::MIN, f32::MIN), 0.016);
        let e = tf.translation;
        assert!(e.y < hill(Vec2::new(e.x, e.z)), "the test's eye starts inside the hill");
        let floors = |t: Vec3, e: Vec3| (eye_floor(hill, Vec2::new(e.x, e.z)), sight_floor(hill, t, e));
        place_orbit(&mut cam, &mut tf, b, floors, 0.016);
        let e2 = tf.translation;
        assert!(e2.y >= hill(Vec2::new(e2.x, e2.z)) + ORBIT_CLEARANCE - 1e-3, "out of the ground at once");
        // Then, over a few frames, up to see the target over the hill.
        let mut last = e2.y;
        for _ in 0..90 {
            place_orbit(&mut cam, &mut tf, b, floors, 0.016);
            assert!(tf.translation.y >= last - 1e-3 && tf.translation.y - last < 12.0, "eased: {last} -> {}", tf.translation.y);
            last = tf.translation.y;
        }
        let e3 = tf.translation;
        for k in 7..20 {
            let q = cam.target.lerp(e3, k as f32 / 20.0);
            assert!(q.y > hill(Vec2::new(q.x, q.z)), "the target in sight at {q}");
        }
        let e2 = e3;
        assert_eq!((e2.x, e2.z), (e.x, e.z));
        assert_eq!((cam.pitch, cam.distance), (0.5, 200.0));
        // Still looking at the target.
        let fwd = tf.forward().as_vec3();
        assert!(fwd.dot((cam.target - e2).normalize()) > 0.999);
    }

    fn built_demo() -> nd_sim::World {
        let mut w = nd_sim::World::new(nd_sim::WorldConfig::default());
        nd_sim::scenarios::demo_district(&mut w);
        let empty: Vec<nd_sim::LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && l.park.is_none()).map(|(id, _)| id).collect();
        for l in empty {
            w.build_on(l);
        }
        w
    }

    fn sim_ground(w: &nd_sim::World) -> impl Fn(Vec2) -> f32 + '_ {
        move |p| drawn_surface(w, None, p)
    }

    /// (P25-2) A walk asked for in the middle of a building's lot starts on
    /// the pavement in front of it, clear of the lot (its walls), on the
    /// same spot every time; a column put there moves it on.
    #[test]
    fn a_walk_starts_on_open_pavement_clear_of_walls_and_columns() {
        let mut w = built_demo();
        let mut tried = 0;
        let g = sim_ground(&w);
        for b in w.buildings.values().take(40) {
            let Some(l) = w.lots.get(b.lot) else { continue };
            let (p, _) = walk_start_on(&w, &g, l.center);
            assert!(walk_spot_clear(&w, &g, p), "{p} from {}", l.center);
            assert!(!nd_sim::geom::point_in_polygon(p, &l.polygon));
            assert_eq!(walk_start_on(&w, &g, l.center).0, p, "the same spot again");
            // On a footway: the pavement of the nearest street, or a path.
            let (sid, _, q) = w.roads.nearest_on_network(p).expect("a street near");
            let seg = w.roads.segment(sid);
            assert!(q.distance(p) <= seg.half_width() + nd_sim::zoning::SIDEWALK + 0.01, "{p}: {} m from the way", q.distance(p));
            tried += 1;
        }
        assert!(tried > 20);
        drop(g);
        // A column where the walk would start: it starts elsewhere, clear of it.
        let target = w.lots.get(w.buildings.values().next().unwrap().lot).unwrap().center;
        let (p, _) = walk_start_on(&w, &sim_ground(&w), target);
        w.pillars.push(nd_sim::pillars::Pillar { at: p + Vec2::new(0.5, 0.0), dir: Vec2::X, half_width: 6.0, level: 8.0, way: 0 });
        let (p2, _) = walk_start_on(&w, &sim_ground(&w), target);
        assert!(p2.distance(p + Vec2::new(0.5, 0.0)) >= WALK_COLUMN, "{p2} by the column at {p}");
        assert!(p2.distance(target) < 60.0, "still near: {p2}");
    }

    /// Probe: where walk mode starts at the photographer's spots on a save
    /// (`ND_PROBE_SAVE`), with what stands round it. Run with
    /// `cargo test -p nd_app walk_start_probe -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn walk_start_probe() {
        let Ok(path) = std::env::var("ND_PROBE_SAVE") else { return };
        let w = nd_sim::World::read_save(&path).expect("it loads");
        let g = |q: Vec2| drawn_surface(&w, None, q);
        for t in [Vec2::new(-176.0, 640.0), Vec2::new(4.0, 940.0)] {
            let (p, yaw) = walk_start_on(&w, &g, t);
            let cols: Vec<Vec2> = span_columns(&w, p, 30.0).into_iter().filter(|c| c.distance(p) < 15.0).collect();
            let pil: Vec<Vec2> = w.pillars.iter().map(|c| c.at).filter(|c| c.distance(p) < 15.0).collect();
            let st: Vec<_> = raised_walkways(&w, p, 20.0);
            let near: Vec<_> = w.roads.segments_in_box(p - Vec2::splat(25.0), p + Vec2::splat(25.0)).map(|s| { let g = w.roads.segment(s); (s.0, g.kind, g.viaduct, g.bridge, w.roads.segment_points(s)) }).collect();
            println!("target {t}: spot {p} yaw {yaw:.2} ground {:.2} surface {:.2} decks {:?}
  span columns {cols:?}
  pillars {pil:?}
  raised walks {}
  ways {near:?}", g(p), w.surface_height(p), w.ground.decks_at(p), st.len());
        }
    }

    /// (P25-2) A footbridge's stair coming down onto the pavement is in the
    /// face where its underside is at head height, not where it meets the
    /// ground nor where the deck is well overhead.
    #[test]
    fn a_footbridge_stair_is_in_the_way_where_it_is_low() {
        let stair = [(Vec2::new(0.0, 0.0), Vec2::new(20.0, 0.0), 0.0, 6.0, 0.0)];
        assert!(!stairs_at(&stair, Vec2::new(0.5, 0.5), 1.5), "where it meets the ground");
        assert!(stairs_at(&stair, Vec2::new(8.0, 1.0), 1.5), "the underside at 2.4 m");
        assert!(!stairs_at(&stair, Vec2::new(19.0, 1.0), 1.5), "overhead at 5.7 m");
        assert!(!stairs_at(&stair, Vec2::new(8.0, 3.0), 1.5), "beside it");
    }

    /// (P25-2) A wall: the ground steps by more than a kerb right beside
    /// the spot (a lot's retaining wall at the back of a pavement).
    #[test]
    fn a_step_in_the_ground_is_a_wall() {
        let w = built_demo();
        let (p, _) = walk_start_on(&w, &sim_ground(&w), Vec2::ZERO);
        assert!(walk_spot_clear(&w, &sim_ground(&w), p));
        let wall_x = p.x + 1.0;
        let stepped = move |q: Vec2| if q.x > wall_x { 4.0 } else { 0.0 };
        assert!(!walk_spot_clear(&w, &stepped, p));
        let kerb = move |q: Vec2| if q.x > wall_x { 0.15 } else { 0.0 };
        assert!(walk_spot_clear(&w, &kerb, p));
    }
}

#[cfg(test)]
mod subject_tests {
    use super::*;

    /// [r37-app] (audit 25) The point of view and the chase camera read one
    /// subject: for every car and walker in a running demo district both
    /// put it in the same place, facing the same way, the POV's eyes over
    /// the chase camera's floor.
    #[test]
    fn pov_and_chase_agree_on_every_subject() {
        let mut sim = Sim::new();
        sim.seed_demo_district();
        for _ in 0..480 {
            sim.world.tick(&mut sim.minds);
        }
        let mut sels: Vec<Selection> = sim.world.traffic.cars.keys().map(Selection::Car).collect();
        sels.extend(sim.world.citizens.keys().map(Selection::Citizen));
        let mut chased = 0;
        for sel in sels {
            let (Some(pov), Some(chase)) = (thing_pose(&sim, sel), chase_subject(&sim, sel)) else { continue };
            chased += 1;
            assert!(pov.pos.distance(chase.pos) < 1e-3, "{:?}", pov);
            assert_eq!(pov.heading, Some(chase.heading));
            assert!(pov.eye > chase.floor + 0.5 && pov.eye < chase.floor + 3.0, "eye {} floor {}", pov.eye, chase.floor);
        }
        assert!(chased > 10, "only {chased} subjects");
    }
}
