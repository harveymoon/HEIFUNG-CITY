//! Citizens on foot: figures, poses, highlight.
//!
//! [refactor/app] Split out of `render.rs`.

use super::*;
use bevy::mesh::MeshTag;
use far_walk::{FarPeople, FarPeopleMaterial, Gait, Wardrobe};
use nd_procgen::people::{Duty, Stance};
use nd_procgen::people_near::near_extras;
use nd_procgen::person::gait::Walker;
use people::Outdoors;

/// [r6-perf] What [`sync_citizens`] worked out for a figure: the heights
/// and the tunnel test (world queries over the roads near it, the bulk of
/// the system's time), kept while their inputs ([`height_key`]) stay the
/// same, and the pose it last wrote, so a figure that has not moved (a
/// paused game, someone standing or sitting) is not written again and
/// `lift_movers` leaves it be. The same pose either way.
#[derive(Component, Clone, Default, PartialEq)]
pub(super) struct FigureCache {
    key: Option<HeightKey>,
    below: bool,
    /// [r32-play] What `below` was worked out from: it reads only where the
    /// citizen is in the sim (`height_key` at `Citizen::pos`), so it holds
    /// through a tick's frames while the figure is drawn moving along.
    below_key: Option<HeightKey>,
    way: Option<f32>,
    /// How far what they stand on is over that (`nd_sim`'s `Footing::top`).
    top: f32,
    written: Option<Transform>,
    /// The leg last asked about (its ends and the world's stamp) and
    /// whether it is plain (`World::leg_is_plain`).
    leg: Option<(([u32; 4], u64), bool)>,
    /// [r18-motion] How far to the side a rider in the second place abreast
    /// is drawn now and the game time (seconds) it was drawn at
    /// (`rider_pose::ease_spread`).
    spread: (SVec2, f64),
}

/// [r32-play] `items.iter().filter_map(f)` on a few threads for a long
/// list (in order: the same list as one thread makes). [r33-play] On Bevy's
/// compute pool (its threads already running), not OS threads spawned for
/// every frame that takes in a batch; one thread when there is no pool.
/// DC2 at 16x, same build: the rescan (`cit_outdoors`) on a batch frame
/// 10.5 ms on one thread, 8.8 on four OS threads, 7.2 on the pool.
/// [r44-tick] In runs of at least `min_run`, a few for each thread: the ones
/// near the camera cost more than the ones behind it.
pub(super) fn par_filter_map<T: Sync, U: Send + 'static>(items: &[T], min_run: usize, f: impl Fn(&T) -> Option<U> + Sync) -> Vec<U> {
    let pool = bevy::tasks::ComputeTaskPool::try_get();
    let threads = pool.map_or(1, |p| p.thread_num().clamp(1, 6));
    let (Some(pool), true) = (pool, threads > 1 && items.len() >= min_run * 2) else {
        return items.iter().filter_map(&f).collect();
    };
    let run = items.len().div_ceil(threads * 3).max(min_run);
    let f = &f;
    // The scope gives the parts back in the order they were spawned.
    pool.scope(|s| {
        for part in items.chunks(run) {
            s.spawn(async move { part.iter().filter_map(f).collect::<Vec<U>>() });
        }
    })
    .into_iter()
    .flatten()
    .collect()
}

/// [r6-perf] The radius round a figure's spot that must be out of view
/// for it to be skipped: its own size, a frame's walk or ride, and any
/// rise or drop of the way since it was last drawn.
const FIGURE_VIEW_RADIUS: f32 = 25.0;

/// How far over the ground the middle of someone lying on it is, meters.
const LYING: f32 = 0.08;
/// [r45-people] A figure modeled lying down is so from its back up.
const LYING_DOWN: f32 = 0.02;

/// [r6-perf] How far round a leg `leg_is_plain` looks: anyone within
/// this less the height queries' own 12 m of the leg is covered.
const LEG_REACH: f32 = 40.0;

/// [r45-crowd] Nearer than this a figure's feet are set on what is laid on
/// the ground there (asphalt, a sidewalk, a lawn: 13 cm between them);
/// further off all stand at a sidewalk's height, meters.
const FEET_NEAR: f32 = 140.0;

type HeightKey = ([u32; 8], u8, u64);

/// Everything the heights of a figure at `pos` are read from: where it is
/// (drawn and in the sim), the leg of its path it is on there, how it
/// travels, and the versions of the ways, the ground and the city.
fn height_key(c: &nd_sim::Citizen, pos: SVec2, leg: usize, stamp: u64) -> HeightKey {
    let (mut from, mut to, mut flags) = (SVec2::ZERO, SVec2::ZERO, 0u8);
    if let nd_sim::Activity::Traveling { path, .. } = &c.activity {
        flags |= 1;
        if leg > 0 {
            flags |= 2;
            from = path.get(leg - 1).copied().unwrap_or_default();
        }
        if let Some(&t) = path.get(leg) {
            flags |= 4;
            to = t;
        }
    } else {
        // How high they stopped (`Citizen::up`).
        from.x = c.up;
        if matches!(c.activity, nd_sim::Activity::Sitting { .. }) {
            flags |= 64;
        }
    }
    if c.inside.is_some() {
        flags |= 8;
    }
    if c.on_platform() {
        flags |= 16;
    }
    if c.mode == nd_sim::citizens::TravelMode::Bike {
        flags |= 32;
    }
    let b = |v: f32| v.to_bits();
    ([b(pos.x), b(pos.y), b(c.pos.x), b(c.pos.y), b(from.x), b(from.y), b(to.x), b(to.y)], flags, stamp)
}

/// [r44-tick] What a frame's look at one figure came to ([`Figures::look`]):
/// worked out side by side from what is there, written afterward by
/// `sync_citizens`, and only where it changes something.
enum Seen {
    /// Out of view, or too far off: to be hidden (it is not yet).
    Hide(Entity),
    Drawn(Box<Drawn>),
}

/// A figure in view.
struct Drawn {
    e: Entity,
    /// Its look (`Crowd::looks_out`), and whether it sits.
    look: u32,
    seated: bool,
    stature: f32,
    /// Its pose, before the plain stand-in's squash.
    pose: Transform,
    /// Shown, on its way and with its platform tag already, and nothing new
    /// to remember: only the pose and the mesh may differ.
    settled: bool,
    /// The pose last written and the mesh it has.
    written: Option<Transform>,
    mesh: AssetId<Mesh>,
    way: Option<f32>,
    below: bool,
    cache: FigureCache,
    /// [r45-walk] For its [`Gait`]: whose steps, and whether on their way.
    goes: (Option<Walker>, bool),
}

type FigureQuery<'w, 's> = Query<'w, 's, (&'static mut Transform, &'static mut Visibility, &'static mut MeshMaterial3d<FarPeopleMaterial>, &'static mut Mesh3d, Option<&'static swap::SwapOriginalExt<FarPeople>>, Option<&'static mut WayHeight>, Has<PlatformTag>, Option<(&'static mut FigureCache, &'static mut Gait)>), With<CitizenTag>>;

/// [r44-tick] What the figures are drawn from this frame, read only.
struct Figures<'a, 'w, 's> {
    w: &'a World,
    q: &'a FigureQuery<'w, 's>,
    crowd: &'a people::Crowd,
    frustum: Option<&'a bevy::camera::primitives::Frustum>,
    eye: Vec3,
    /// How far into the tick the frame is.
    f: f32,
    /// Everything a height is read from but the citizen (`height_key`).
    stamp: u64,
    /// Umbrellas are up (`climate::umbrella_weather`).
    rain: bool,
}

impl Figures<'_, '_, '_> {
    /// How the figure of `o` is to be drawn now; None: it is hidden and
    /// stays so.
    fn look(&self, o: &Outdoors) -> Option<Seen> {
        let Figures { w, crowd, eye, f, stamp, .. } = *self;
        let Outdoors { id, e, look, stature, .. } = *o;
        let key = crowd.looks_out[look as usize];
        let c = w.citizens.get(id)?;
        let (tf, vis, _, mesh, _, way, platform, kept) = self.q.get(e).ok()?;
        let (kept, gait) = kept.unzip();
        let written = kept.and_then(|k| k.written);
        let hide = (*vis != Visibility::Hidden).then_some(Seen::Hide(e));
        let mut cache = kept.cloned().unwrap_or_default();
        // [r6-perf] Out of the camera's view (figures cast no shadow): kept
        // hidden, and nothing worked out for it, until it comes into view.
        // The test is around where it stands now at the height it was last
        // drawn, 25 m either way: from the street most of a big city's
        // crowd is behind the camera or the buildings' side of the screen.
        if let (Some(f), Some(_)) = (self.frustum, written) {
            // Anywhere between where it was and where it is this tick.
            // [r34-builders] Or where it is drawn (a crew at work on a job,
            // someone out at a door): the sim has them inside elsewhere.
            let mid = crowd.spots.get(&id).map_or((c.prev_pos + c.pos) * 0.5, |s| s.0);
            let at = bevy::math::Vec3A::new(mid.x, tf.translation.y, mid.y);
            let radius = FIGURE_VIEW_RADIUS + c.prev_pos.distance(c.pos) * 0.5;
            if !f.intersects_sphere(&bevy::camera::primitives::Sphere { center: at, radius }, true) {
                return hide;
            }
        }
        // [r31-island] (Zoom out further) Past the cars' reach a figure is
        // under a pixel: not drawn (the camera now pulls back to 8 km).
        if crowd.spots.get(&id).map_or(c.pos, |s| s.0).distance_squared(SVec2::new(eye.x, eye.z)) + eye.y * eye.y > super::vehicles::MOVERS_FAR.end * super::vehicles::MOVERS_FAR.end {
            return hide;
        }
        let from_eye = |p: SVec2| (p.distance_squared(SVec2::new(eye.x, eye.z)) + eye.y * eye.y).sqrt();
        // [r18-bikes] A rider along the path it rode this tick, facing
        // along it (not the chord, which cut corners and slid sideways).
        // [r45-crowd] Who wheels the bike walks beside that line; and from
        // close by, all on foot go around the cars in their way.
        let step = crate::rider_pose::on_foot(w, id, c);
        let mut at = match (crowd.spots.get(&id), &step) {
            (Some(&(pos, heading)), _) => crate::rider_pose::DrawnAt { pos, heading, leg: 0 },
            (None, Some(step)) if from_eye(c.pos) < FEET_NEAR => step.among(&crowd.cars, f),
            (None, Some(step)) => step.at(f),
            (None, None) => crate::rider_pose::drawn_at(c, f),
        };
        let (pos, heading, leg) = (at.pos, at.heading, at.leg);
        // [clarity] Benches and curbs sit; the hurt (and the homeless
        // sleeping rough) lie flat on the ground.
        let pose = w.pose_among(id, &crowd.down, &crowd.homeless);
        let seated = matches!(pose, nd_sim::world::Pose::Bench | nd_sim::world::Pose::SittingKerb);
        let lying = pose == nd_sim::world::Pose::Lying;
        // Thrown clear of the wreck: beside it, not under it.
        let pos = if lying && crowd.down.contains(&id) { pos + crate::fire_scene::thrown_clear(w, c.pos, c.heading) } else { pos };
        // [r18-motion] In its place abreast, eased over as it changes places
        // (from beside the bike, too).
        let pos = if c.mode == nd_sim::citizens::TravelMode::Bike && c.activity.is_traveling() {
            let target = crate::rider_pose::lane_offset(w, id, heading);
            let now = (w.clock.tick as f64 + f as f64) * w.config.traffic_seconds_per_tick as f64;
            let (cur, at) = cache.spread;
            let spread = if step.is_some() || at <= 0.0 || now < at || now - at > 60.0 { target } else { crate::rider_pose::ease_spread(cur, target, (now - at) as f32) };
            cache.spread = (spread, now);
            // [r29-cycling] Clear of the cars beside it.
            let at = pos + spread;
            if step.is_some() { pos } else { at + crate::rider_pose::clear_of_cars(&crowd.cars, at, heading, spread.dot(SVec2::from_angle(heading).perp())) }
        } else {
            pos
        };
        // [r6-perf] The heights, worked out again only when what they are
        // read from changed (`FigureCache`).
        at.pos = pos;
        let close = from_eye(pos) < FEET_NEAR;
        let mut hkey = height_key(c, pos, leg, stamp);
        hkey.1 |= (close as u8) << 7;
        let cached = (cache.key == Some(hkey)).then_some((cache.below, cache.way, cache.top));
        let bkey = height_key(c, c.pos, if let nd_sim::Activity::Traveling { idx, .. } = &c.activity { *idx } else { 0 }, stamp);
        let below_known = (cache.below_key == Some(bkey)).then_some(cache.below);
        let mut below_found = false;
        // A walker on a plain leg (at grade, nothing raised or sunk near)
        // stands on the ground: no search of the roads around them.
        let plain_leg = match &c.activity {
            nd_sim::Activity::Traveling { path, .. } if leg > 0 && leg < path.len() && cached.is_none() => {
                let (a, b) = (path[leg - 1], path[leg]);
                let lk = ([a.x.to_bits(), a.y.to_bits(), b.x.to_bits(), b.y.to_bits()], stamp);
                let known = cache.leg.filter(|(k, _)| *k == lk).map(|(_, p)| p);
                let is_plain = known.unwrap_or_else(|| w.leg_is_plain(a, b, LEG_REACH));
                cache.leg = Some((lk, is_plain));
                let m = SVec2::splat(LEG_REACH - 12.0);
                let (lo, hi) = (a.min(b) - m, a.max(b) + m);
                let within = |p: SVec2| p.x >= lo.x && p.y >= lo.y && p.x <= hi.x && p.y <= hi.y;
                is_plain && within(pos) && within(c.pos)
            }
            _ => false,
        };
        let on_the_ground = || {
            let near = close.then(|| w.ground_footing(pos));
            (c.on_platform(), near.and_then(|foot| foot.way), near.map_or(nd_sim::walk::SIDEWALK_TOP, |foot| foot.top))
        };
        let (below, way_h, top) = cached.or_else(|| plain_leg.then(on_the_ground)).unwrap_or_else(|| {
            // [walk-networks] Down in a pedestrian tunnel too: shown in the
            // underground view with the platforms' people.
            // [r39-people] (PT31-16) Nobody else: whoever stood well under
            // the 4 m ground raster (the sidewalk of a tunnel's approach, a
            // street beside one) was taken for underground and not drawn,
            // and the traffic waited for someone nobody could see.
            let below = below_known.unwrap_or_else(|| c.on_platform() || w.citizen_in_tunnel(c));
            below_found = true;
            // [tools] Up the stairs and over a footbridge (a raised
            // walkway); [footbridge] on an elevated path, a viaduct or a
            // bridge: on its deck.
            let foot = w.footing(c, &at);
            (below, foot.way, foot.top)
        });
        if cached.is_none() {
            (cache.key, cache.below, cache.way, cache.top) = (Some(hkey), below, way_h, top);
            cache.below_key = below_found.then_some(bkey);
        }
        // [K18] A bench's seat is on the park's ground; a curb sitter sits
        // on the sidewalk (its top, where walkers stand).
        let curb = pose == nd_sim::world::Pose::SittingKerb;
        // [sc-people] The bench figure is modeled on a 0.46 m seat at scale
        // 1 and drawn at the sitter's stature: lifted (or lowered) so their
        // seat is the bench's whatever their size, a child's feet off the
        // ground as on a real bench (a scaled figure sat at 0.46 x stature:
        // a child half into the slats).
        let bench_lift = nd_procgen::people::seat_lift(&key, stature);
        // (A flat city is not lifted: `lift_movers`.)
        let floor = if w.relief { 0.0 } else { way_h.unwrap_or(0.0) };
        let mut t = Transform::from_translation(Vec3::new(pos.x, floor + if seated && !curb { 0.02 + bench_lift } else if lying { top + if people::plain() { LYING } else { LYING_DOWN } } else { top }, pos.y));
        // [r34-builders] Up in a cab (or [r45-people] on the slab, or down on a
        // metro's platform): its floor, over the ground the lift stands it on.
        let floor = crowd.cabs.get(&id).map(|(cab, _)| cab.y + bench_lift).or_else(|| crowd.floors.get(&id).copied());
        if let Some(floor) = floor {
            t.translation.y = floor - super::lift::lie_height(w, pos);
        }
        t.rotation = Quat::from_rotation_y(-heading);
        // (Someone lying is modeled so; the plain stand-in is laid down.)
        if lying && people::plain() {
            t.rotation *= Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        }
        // (The plain stand-in is squashed to sit: `write_figure`.)
        t.scale = Vec3::splat(stature);
        // [r45-walk] Whose steps they take, and whether they are at it.
        // (With an umbrella up where their near figure has one: not under the ground.)
        let goes = (Walker::of(&key).filter(|_| !people::plain()).map(|w| w.under(self.rain && !below && near_extras(&key, c.seed, c.age, true).umbrella)), c.prev_pos.distance_squared(c.pos) > 1e-4 && !crowd.spots.contains_key(&id));
        let settled = *vis == Visibility::Visible && platform == below && way.is_none_or(|x| x.0 == way_h) && kept == Some(&cache) && gait.is_some_and(|g| (g.walker, g.walking) == goes);
        Some(Seen::Drawn(Box::new(Drawn { e, look, seated, stature, pose: t, settled, written, mesh: mesh.0.id(), way: way_h, below, cache, goes })))
    }
}

/// [r44-tick] Put a figure on screen as `d` has it, with the mesh of its look
/// (none: the plain stand-in). A figure drawn so already is not touched.
fn write_figure(commands: &mut Commands, q: &mut FigureQuery, d: Drawn, figure: Option<&Handle<Mesh>>, mats: &Materials, ride: bool, plain: bool) {
    let mut t = d.pose;
    // The seated figures are modeled sitting (`PersonKey::stance`); only
    // the plain stand-in is squashed.
    if plain {
        t.scale = if d.seated { Vec3::new(1.0, 0.62, 1.15) } else { Vec3::ONE };
    } else if figure.is_none() && d.seated {
        t.scale = Vec3::new(1.0, 0.62, 1.15) * d.stature;
    }
    let wanted = figure.unwrap_or(if ride { &mats.bike_mesh } else { &mats.citizen_mesh });
    if d.settled && d.written == Some(t) && d.mesh == wanted.id() {
        return;
    }
    let Ok((mut tf, mut vis, _, mut mesh, _, way, platform, cache)) = q.get_mut(d.e) else { return };
    if platform != d.below {
        if platform {
            commands.entity(d.e).try_remove::<PlatformTag>();
        } else {
            commands.entity(d.e).try_insert(PlatformTag);
        }
    }
    vis.set_if_neq(Visibility::Visible);
    if let Some(mut way) = way {
        if way.0 != d.way {
            way.0 = d.way;
        }
    }
    // [r6-perf] The same pose as last written: left as it stands (with
    // the lift `lift_movers` gave it), so neither this nor the lift
    // dirties it again.
    if d.written != Some(t) {
        *tf = t;
    }
    if let Some((mut k, mut gait)) = cache {
        *k = FigureCache { written: Some(t), ..d.cache };
        (gait.walker, gait.walking) = d.goes;
    }
    if mesh.0 != *wanted {
        mesh.0 = wanted.clone();
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_citizens(
    mut commands: Commands,
    sim: Res<Sim>,
    mats: Res<Materials>,
    lifted: super::LiftedNow,
    lighting: Res<Lighting>,
    mut state: ResMut<RenderState>,
    (mut people, mut near): (ResMut<people::PeopleRender>, ResMut<near_people::NearPeople>),
    mut stats: ResMut<RenderStats>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut wardrobe: Wardrobe,
    camera: Query<&GlobalTransform, With<Camera3d>>,
    view: Query<Option<&bevy::camera::primitives::Frustum>, With<crate::camera::OrbitCamera>>,
    tools: Res<crate::tools::ToolState>,
    mut q: FigureQuery,
) {
    let _t = crate::frame_stats::span("sync_citizens");
    let lifted = lifted.get();
    // [pt-transit] Metro riders wait on the platform below the street:
    // drawn there in the Underground view only.
    let under = tools.depth == crate::tools::Depth::Underground;
    let w = &sim.world;
    let plain = people::plain();
    // [r11-adopt-frames] Who is in the city, who is out and how they look
    // change only with the city (a batch taken in, an edit): worked out
    // then, not every frame (~15 ms a frame at 38,000 people).
    let scan_key = (w.changes(), sim.generation, under, plain);
    let rescan = people.crowd.key != Some(scan_key);
    // [r44-tick] And so where those are drawn that the sim has elsewhere, who
    // is down and the cars on the road (the cabs move as they swing).
    let moved = people.crowd.place(w, scan_key);
    let f = sim.frac();
    // [looks] One lit material for every figure.
    let worn = people.worn(&mats, &mut wardrobe);
    people.cache.begin_frame();
    let sp = crate::frame_stats::span("cit_scan");
    if rescan {
        for (id, c) in w.citizens.iter() {
            if !state.citizens.contains_key(&id) {
                let e = commands
                    .spawn((Mesh3d(mats.citizen_mesh.clone()), MeshMaterial3d(worn.own.clone()), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, super::far_lod::MoverShadow::Person, CitizenTag, WayHeight::default(), (FigureCache::default(), Gait::new(c.seed as u32), MeshTag(0))))
                    .id();
                state.citizens.insert(id, e);
            }
        }
        let gone: Vec<CitizenId> = state.citizens.keys().copied().filter(|id| !w.citizens.contains_key(*id)).collect();
        for id in gone {
            if let Some(e) = state.citizens.remove(&id) {
                commands.entity(e).despawn();
            }
        }
    }
    drop(sp);
    let sp = crate::frame_stats::span("cit_outdoors");
    // Everyone outdoors and their look, first, so no look on screen this
    // frame is evicted to make room for another.
    // Nearest the camera first: they claim figures before the distant.
    let eye = camera.iter().next().map_or(Vec3::ZERO, |t| t.translation());
    let frustum = view.iter().next().flatten();
    let crowd = &people.crowd;
    let shown = |id: CitizenId, c: &nd_sim::Citizen| c.is_visible() || (under && c.on_platform()) || crowd.away.contains(&id);
    // [K18] A seated figure of their own (on a bench, or on the kerb with
    // their knees up), not a standing one squashed into the ground; [r45-people]
    // on their back, or at a machine's levers.
    let stance_of = |id: CitizenId, ride: bool| match w.pose_among(id, &crowd.down, &crowd.homeless) {
        _ if ride || plain => Stance::Up,
        _ if crowd.cabs.contains_key(&id) => Stance::Levers,
        nd_sim::world::Pose::Bench => Stance::Bench,
        nd_sim::world::Pose::SittingKerb => Stance::Ground,
        nd_sim::world::Pose::Lying => Stance::Lie,
        _ => Stance::Up,
    };
    // [r4-crossings] A cyclist on a footbridge's stairs or deck walks the
    // bike over: drawn on foot there, not riding up the steps into the air.
    let wheeled = |id: CitizenId, (k, s): (nd_procgen::people::PersonKey, f32)| match k.ride && w.wheeling_bike(id) {
        true => (nd_procgen::people::PersonKey { ride: false, bike: 0, ..k }, s),
        false => (k, s),
    };
    // [r19-flagsR] (Harvey's flag FL11: "most people are fully dressed" on
    // the beach) Someone sitting out on a beach is in swimwear; [r45-people] a
    // crew at work and a cook are dressed for it.
    let duty_of = |id: CitizenId, c: &nd_sim::Citizen, ride: bool| match c.activity {
        _ if crowd.duties.contains_key(&id) => crowd.duties[&id],
        nd_sim::Activity::Sitting { park, .. } if !ride && w.buildings.get(park).and_then(|b| w.lots.get(b.lot)).is_some_and(|l| l.shore.beach) => Duty::Swim,
        _ => Duty::Own,
    };
    if rescan {
        // Everyone's looks pass flags (shown, in the spotlight) and, for
        // those shown, their figure.
        let kept = &people.crowd.looks;
        // [r32-play] On threads after all: in a 27,000-person city this
        // pass was 12 ms of every frame that took in a batch (each a stutter
        // at 16x). Cut into runs worked on side by side and joined in order:
        // the same list.
        let pairs: Vec<(CitizenId, Entity)> = state.citizens.iter().map(|(&id, &e)| (id, e)).collect();
        let one = |&(id, e): &(CitizenId, Entity)| {
            let c = w.citizens.get(id)?;
            let flags = shown(id, c) as u8 | (c.spotlight as u8) << 1;
            let mut fresh = None;
            let out = shown(id, c).then(|| {
                let (look, new) = people::kept_look(c, kept.get(&id));
                fresh = new;
                let (k, s) = wheeled(id, people::figure_with(c, look));
                // On the sand they sit on their towels, not on a bench seat
                // in the air; [r45-people] or lie on a lounger.
                let duty = duty_of(id, c, k.ride);
                let stance = match stance_of(id, k.ride) {
                    Stance::Bench if duty == Duty::Swim => if crowd.floors.contains_key(&id) { Stance::Lie } else { Stance::Ground },
                    other => other,
                };
                (id, e, nd_procgen::people::PersonKey { stance, duty, ..k }, s, c.pos)
            });
            Some(((id, e, flags), out, fresh))
        };
        let all: Vec<_> = par_filter_map(&pairs, 2048, one);
        let crowd = &mut people.crowd;
        crowd.outdoors.clear();
        crowd.flags.clear();
        crowd.look_at.clear();
        crowd.looks_out.clear();
        for (f, out, fresh) in all {
            if let Some(l) = fresh {
                crowd.looks.insert(f.0, l);
            }
            crowd.flags.push(f);
            if let Some((id, e, look, stature, at)) = out {
                let next = crowd.looks_out.len() as u32;
                let k = *crowd.look_at.entry(look).or_insert(next);
                if k == next {
                    crowd.looks_out.push(look);
                }
                crowd.outdoors.push(Outdoors { id, e, look: k, stature, at });
            }
        }
        if crowd.looks.len() > crowd.flags.len() * 2 {
            let live: HashSet<CitizenId> = crowd.flags.iter().map(|f| f.0).collect();
            crowd.looks.retain(|id, _| live.contains(id));
        }
        crowd.key = Some(scan_key);
    }
    let eye2 = SVec2::new(eye.x, eye.z);
    if rescan || moved || people.crowd.sorted_from != Some(eye2) {
        people.crowd.sort_from(eye2);
    }
    people.touch_protected();
    // [r17-people] Those close enough for a near figure (the nearest
    // first), with their extras: what they carry, umbrellas and hoods
    // up in heavy rain or snow.
    let rain = climate::umbrella_weather(w, &lighting);
    if near_people::NearPeople::wanted(plain) {
        let reach2 = near_people::candidate_reach() * near_people::candidate_reach();
        for &(d2, k) in &people.crowd.order {
            if d2 > reach2 {
                break;
            }
            let Outdoors { id, e, look, stature, .. } = people.crowd.outdoors[k as usize];
            let key = people.crowd.looks_out[look as usize];
            let Some(c) = w.citizens.get(id) else { continue };
            // [r18-motion] The selected and spotlit keep the near figure,
            // glowing (`near_people::GLOW_SELECTED`).
            let glow = if lifted.citizen == Some(id) {
                near_people::GLOW_SELECTED
            } else if c.spotlight {
                near_people::GLOW_SPOTLIGHT
            } else {
                0
            };
            let extras = near_extras(&key, c.seed, c.age, rain && !c.on_platform() && !w.citizen_in_tunnel(c));
            near.candidates.push(near_people::NearCandidate { src: e, rank: nd_procgen::hash::hash2(c.seed, 0x756D_6272) as u32, key: nd_procgen::people_near::NearKey { base: key, extras, face: nd_procgen::people_near::face_of(c.seed) }, stature, glow, walking: c.prev_pos.distance_squared(c.pos) > 1e-4, carried: false });
        }
    }
    drop(sp);
    let sp = crate::frame_stats::span("cit_figures");
    let stamp = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (sim.generation, w.walk.version, w.ground.version(), w.landscape.version(), w.roads.segments.len(), w.roads.nodes.len(), w.relief).hash(&mut h);
        h.finish()
    };
    // [r44-tick] Each figure looked at on the compute pool (only read), then
    // those that change written here, in the order they were looked at.
    let seen: Vec<Seen> = {
        let figures = Figures { w, q: &q, crowd: &people.crowd, frustum, eye, f, stamp, rain };
        par_filter_map(&people.crowd.order, 256, |&(_, k)| figures.look(&figures.crowd.outdoors[k as usize]))
    };
    // The figure of each look on screen, asked of the cache once.
    let mut meshes_of: Vec<Option<Handle<Mesh>>> = vec![None; people.crowd.looks_out.len()];
    let mut on_screen = vec![false; meshes_of.len()];
    // [r45-people] Those it lacks are built together first.
    let mut looks = Vec::new();
    for s in &seen {
        if let Seen::Drawn(d) = s {
            if !std::mem::replace(&mut on_screen[d.look as usize], true) {
                looks.push(people.crowd.looks_out[d.look as usize]);
            }
        }
    }
    if !plain {
        people.prepare(&looks);
    }
    for s in seen {
        let d = match s {
            Seen::Hide(e) => {
                if let Ok((_, mut vis, ..)) = q.get_mut(e) {
                    vis.set_if_neq(Visibility::Hidden);
                }
                continue;
            }
            Seen::Drawn(d) => d,
        };
        let key = people.crowd.looks_out[d.look as usize];
        let known = meshes_of[d.look as usize].clone();
        let figure = known.or_else(|| {
            if plain {
                return None;
            }
            let borrowed = people.cache.borrowed;
            let figure = people.mesh_for(key, &mut meshes);
            if people.cache.borrowed == borrowed {
                meshes_of[d.look as usize].clone_from(&figure);
            }
            figure
        });
        write_figure(&mut commands, &mut q, *d, figure.as_ref(), &mats, key.ride, plain);
    }
    drop(sp);
    let _sp = crate::frame_stats::span("cit_mats");
    // [r11-adopt-frames] Hidden indoors and the material: they change only
    // with the city, the selection or the look (and once more for figures
    // spawned since, which the query could not reach yet).
    let looks_key = (scan_key.1, scan_key.2, scan_key.3, lifted.citizen, worn.own.id());
    let crowd = &mut people.crowd;
    if crowd.looks_key != Some(looks_key) {
        crowd.looks_key = Some(looks_key);
        crowd.applied.clear();
        crowd.looks_seen = None;
    }
    if crowd.looks_seen != Some(scan_key.0) || crowd.looks_missed {
        crowd.looks_seen = Some(scan_key.0);
        crowd.looks_missed = false;
        for &(id, e, flags) in &crowd.flags {
            // Set as it is already: nothing to do.
            if crowd.applied.get(&id) == Some(&flags) {
                continue;
            }
            let Ok((_, mut vis, mut mat, mut mesh, heat_original, _, _, _)) = q.get_mut(e) else {
                crowd.looks_missed = true;
                continue;
            };
            crowd.applied.insert(id, flags);
            if flags & 1 == 0 {
                vis.set_if_neq(Visibility::Hidden);
                // Indoors: let go of the figure so the cache can drop it.
                if mesh.0 != mats.citizen_mesh {
                    mesh.0 = mats.citizen_mesh.clone();
                }
            }
            let wanted = if lifted.citizen == Some(id) {
                &worn.selected
            } else if flags & 2 != 0 {
                &worn.spotlight
            } else if plain {
                &worn.plain
            } else {
                &worn.own
            };
            // Under heat vision the entity shows a stand-in; what it stands in
            // for is what counts.
            if heat_original.map_or(&mat.0, |h| &h.0) != wanted {
                mat.0 = wanted.clone();
            }
        }
        if crowd.applied.len() > crowd.flags.len() * 2 {
            let live: HashSet<CitizenId> = crowd.flags.iter().map(|f| f.0).collect();
            crowd.applied.retain(|id, _| live.contains(id));
        }
    }
    stats.people_meshes = people.cache.len();
    stats.people_visible = people.crowd.outdoors.len();
    stats.people_looks_visible = on_screen.iter().filter(|x| **x).count();
    stats.people_built = people.cache.built;
    stats.people_borrowed = people.cache.borrowed;
}

#[cfg(test)]
mod crowd_tests {
    use super::*;

    /// [r11-adopt-frames] A look kept from an earlier scan is the look drawn
    /// afresh, until the citizen ages.
    #[test]
    fn a_kept_look_is_the_look_drawn_afresh() {
        let mut w = World::new(nd_sim::WorldConfig::default());
        nd_sim::scenarios::demo_district(&mut w);
        let mut minds = nd_sim::mind::IdleMind;
        // Until people have moved in.
        for _ in 0..30_000 {
            if w.citizens.len() >= 20 {
                break;
            }
            w.tick(&mut minds);
        }
        let ids: Vec<CitizenId> = w.citizens.keys().collect();
        assert!(!ids.is_empty(), "people live here");
        for id in ids {
            let c = w.citizens.get_mut(id).unwrap();
            c.look = None;
            let (look, kept) = people::kept_look(c, None);
            let kept = kept.expect("drawn afresh");
            assert_eq!(people::figure_with(c, look), people::figure_of(c));
            let (again, none) = people::kept_look(c, Some(&kept));
            assert!(none.is_none() && again == look, "kept");
            c.age = c.age.saturating_add(30);
            let (older, fresh) = people::kept_look(c, Some(&kept));
            assert!(fresh.is_some(), "drawn again for the new age");
            assert_eq!(people::figure_with(c, older), people::figure_of(c));
        }
    }
}

/// [r25-viewdeck] (PT30-8, Harvey: "people can be seen using the little
/// telescopes or city viewer things they have sometimes") Who stands at an
/// observatory's coin-op viewers, and where, facing out over the view:
/// real visitors (citizens on a day or night out there, inside it in the
/// sim), about half of those there at once, as many as there are viewers;
/// who takes a turn changes every [`VIEWER_TURN`] game minutes, by a hash
/// of the visitor. None while it rains (they stay indoors). Drawing only;
/// the sim is untouched. Worked out once a tick.
pub(super) fn viewer_spots(w: &World) -> HashMap<CitizenId, (SVec2, f32)> {
    // [r25-viewdeck fix] Keyed by the city too: a loaded city at the same
    // tick with the same head count got the old one's places.
    static CACHE: std::sync::LazyLock<std::sync::Mutex<((u64, u64, usize), HashMap<CitizenId, (SVec2, f32)>)>> = std::sync::LazyLock::new(|| std::sync::Mutex::new(((u64::MAX, u64::MAX, 0), HashMap::new())));
    let key = (super::observatory::CITY.load(std::sync::atomic::Ordering::Relaxed), w.clock.tick, w.citizens.len());
    if let Ok(c) = CACHE.lock() {
        if c.0 == key {
            return c.1.clone();
        }
    }
    let _t = crate::frame_stats::span("viewer_spots");
    let decks: HashMap<BuildingId, Vec<nd_procgen::surface::ViewerSpot>> = match super::observatory::REGISTRY.lock() {
        Ok(r) => r.by_building.iter().filter(|(_, e)| !e.2.is_empty()).map(|(id, e)| (*id, e.2.clone())).collect(),
        Err(_) => HashMap::new(),
    };
    let mut out = HashMap::new();
    if !decks.is_empty() && w.weather.precip_intensity().is_none() {
        let mut there: std::collections::BTreeMap<BuildingId, Vec<(u64, CitizenId)>> = std::collections::BTreeMap::new();
        let turn = w.clock.tick / VIEWER_TURN;
        for (id, c) in w.citizens.iter() {
            if let (nd_sim::Activity::Visiting(b), Some(inside)) = (&c.activity, c.inside) {
                if *b == inside && decks.contains_key(&inside) {
                    there.entry(inside).or_default().push((nd_sim::hash::mix(c.seed, turn ^ 0x5649_4557), id));
                }
            }
        }
        for (b, mut v) in there {
            let spots = &decks[&b];
            v.sort();
            let n = spots.len().min(v.len().div_ceil(2));
            for (spot, (_, id)) in spots.iter().zip(v.into_iter().take(n)) {
                out.insert(id, (spot.at, spot.out.y.atan2(spot.out.x)));
            }
        }
    }
    if let Ok(mut c) = CACHE.lock() {
        *c = (key, out.clone());
    }
    out
}

/// [r25-viewdeck] Game minutes a visitor spends at a viewer before another
/// may take a turn.
pub(super) const VIEWER_TURN: u64 = 12;
