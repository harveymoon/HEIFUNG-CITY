//! Citizens on foot: figures, poses, highlight.
//!
//! [refactor/app] Split out of `render.rs`.

use super::*;
use nd_procgen::people::{Duty, Stance};
use people::Outdoors;

/// [r19-polish] (PH5) The straight flights of the footbridges' stairs,
/// binned by `FLIGHT_BIN` metre cell: a walker at grade whose way runs
/// along the pavement under a flight's low end (the walk graph's pavement
/// line passes where the stairs stand) is drawn beside the flight, not
/// through its steps with only the head showing.
#[derive(Default)]
pub(super) struct StairFlights {
    key: Option<(u64, u64)>,
    bins: HashMap<(i32, i32), Vec<Flight>>,
}

#[derive(Clone, Copy)]
struct Flight {
    /// Where the flight leaves the deck's edge, on its centre line.
    a: SVec2,
    along: SVec2,
    run: f32,
    half: f32,
    /// The deck's height over the foot.
    rise: f32,
}

const FLIGHT_BIN: f32 = 32.0;

impl StairFlights {
    fn refresh(&mut self, w: &nd_sim::World, generation: u64) {
        let key = (generation, w.walk.version);
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        self.bins.clear();
        for fb in &w.walk.footbridges {
            for i in 0..2 {
                let st = &fb.stairs[i];
                if st.kind != nd_sim::walk::StairKind::Straight {
                    continue;
                }
                let (top, foot) = (fb.top[i], fb.foot[i]);
                let run = top.distance(foot);
                if run < 1.0 || fb.level <= 0.5 {
                    continue;
                }
                let along = (foot - top) / run;
                let head = nd_sim::walk::STRAIGHT_HEAD.min(run * 0.5);
                let fl = Flight { a: top + along * head, along, run: run - head, half: fb.width * 0.5, rise: fb.level };
                let reach = SVec2::splat(fb.width);
                let (lo, hi) = (fl.a.min(foot) - reach, fl.a.max(foot) + reach);
                let b = |v: f32| (v / FLIGHT_BIN).floor() as i32;
                for y in b(lo.y)..=b(hi.y) {
                    for x in b(lo.x)..=b(hi.x) {
                        self.bins.entry((x, y)).or_default().push(fl);
                    }
                }
            }
        }
    }

    /// `p` moved out to the side of any flight whose steps it stands in
    /// (where they are too low to walk under).
    fn nudge(&self, p: SVec2) -> SVec2 {
        let Some(fls) = self.bins.get(&((p.x / FLIGHT_BIN).floor() as i32, (p.y / FLIGHT_BIN).floor() as i32)) else { return p };
        let mut p = p;
        for fl in fls {
            let rel = p - fl.a;
            let s = rel.dot(fl.along);
            if s < 0.0 || s > fl.run {
                continue;
            }
            let side = fl.along.perp();
            let x = rel.dot(side);
            let clear = fl.half + 0.3;
            if x.abs() >= clear {
                continue;
            }
            // The flight's top over the pavement here: under 2.4 m a
            // walker's head is in the steps; under 0.2 m they are at the
            // foot, where they step onto it.
            let h = fl.rise * (1.0 - s / fl.run);
            if !(0.2..2.4).contains(&h) {
                continue;
            }
            let sign = if x >= 0.0 { 1.0 } else { -1.0 };
            p += side * (sign * (clear + 0.05) - x);
        }
        p
    }
}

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
    raised: f32,
    written: Option<Transform>,
    /// The leg last asked about (its ends and the world's stamp) and
    /// whether it is plain (`World::leg_is_plain`).
    leg: Option<(([u32; 4], u64), bool)>,
    /// [r18-motion] A standing rider's spread as drawn now and the game
    /// time (seconds) it was drawn at (`rider_pose::ease_spread`).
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

/// [r6-perf] How far round a leg `leg_is_plain` looks: anyone within
/// this less the height queries' own 12 m of the leg is covered.
const LEG_REACH: f32 = 40.0;

type HeightKey = ([u32; 8], u8, u64);

/// Everything the heights of a figure at `pos` are read from: where it is
/// (drawn and in the sim), the leg of its path, how it travels, and the
/// versions of the ways, the ground and the city.
fn height_key(c: &nd_sim::Citizen, pos: SVec2, stamp: u64) -> HeightKey {
    let (mut from, mut to, mut flags) = (SVec2::ZERO, SVec2::ZERO, 0u8);
    if let nd_sim::Activity::Traveling { path, idx, .. } = &c.activity {
        flags |= 1;
        if *idx > 0 {
            flags |= 2;
            from = path.get(*idx - 1).copied().unwrap_or_default();
        }
        if let Some(&t) = path.get(*idx) {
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
}

type FigureQuery<'w, 's> = Query<'w, 's, (&'static mut Transform, &'static mut Visibility, &'static mut MeshMaterial3d<StandardMaterial>, &'static mut Mesh3d, Option<&'static swap::SwapOriginal>, Option<&'static mut WayHeight>, Has<PlatformTag>, Option<&'static mut FigureCache>), With<CitizenTag>>;

/// [r44-tick] What the figures are drawn from this frame, read only.
struct Figures<'a, 'w, 's> {
    w: &'a World,
    q: &'a FigureQuery<'w, 's>,
    crowd: &'a people::Crowd,
    flights: &'a StairFlights,
    frustum: Option<&'a bevy::camera::primitives::Frustum>,
    eye: Vec3,
    /// How far into the tick the frame is.
    f: f32,
    /// Everything a height is read from but the citizen (`height_key`).
    stamp: u64,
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
        // [r18-bikes] A rider along the path it rode this tick, facing
        // along it (not the chord, which cut corners and slid sideways).
        let (pos, heading) = crowd.spots.get(&id).copied().unwrap_or_else(|| crate::rider_pose::drawn_pose(c, f));
        // [clarity] Benches and curbs sit; the hurt (and the homeless
        // sleeping rough) lie flat on the ground.
        let pose = w.pose_among(id, &crowd.down, &crowd.homeless);
        let seated = matches!(pose, nd_sim::world::Pose::Bench | nd_sim::world::Pose::SittingKerb);
        let lying = pose == nd_sim::world::Pose::Lying;
        // Thrown clear of the wreck: beside it, not under it.
        let pos = if lying && crowd.down.contains(&id) { pos + crate::fire_scene::thrown_clear(c) } else { pos };
        // [r18-motion] Eased in and out (it stepped sideways as the rider
        // crept up a queue or set off), and in its place abreast.
        let pos = if key.ride {
            let target = crate::rider_pose::spread_target(id, c.prev_pos, c.pos, heading) + crate::rider_pose::lane_offset(w, id, heading);
            let now = (w.clock.tick as f64 + f as f64) * w.config.traffic_seconds_per_tick as f64;
            let (cur, at) = cache.spread;
            let spread = if at <= 0.0 || now < at || now - at > 60.0 { target } else { crate::rider_pose::ease_spread(cur, target, (now - at) as f32) };
            cache.spread = (spread, now);
            // [r29-cycling] Clear of the cars beside it.
            let at = pos + spread;
            at + crate::rider_pose::clear_of_cars(&crowd.cars, at, heading)
        } else {
            pos
        };
        // [r6-perf] The heights, worked out again only when what they are
        // read from changed (`FigureCache`).
        let hkey = height_key(c, pos, stamp);
        let cached = (cache.key == Some(hkey)).then_some((cache.below, cache.way, cache.raised));
        let bkey = height_key(c, c.pos, stamp);
        let below_known = (cache.below_key == Some(bkey)).then_some(cache.below);
        let mut below_found = false;
        // A walker on a plain leg (at grade, nothing raised or sunk near)
        // stands on the ground: no search of the roads around them.
        let plain_leg = match &c.activity {
            nd_sim::Activity::Traveling { path, idx, .. } if *idx > 0 && *idx < path.len() && cached.is_none() => {
                let (a, b) = (path[*idx - 1], path[*idx]);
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
        let (below, way_h, raised) = cached.or(plain_leg.then(|| (c.on_platform(), None, 0.0))).unwrap_or_else(|| {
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
            (below, w.walker_way_height(c, pos), w.walker_level(c, pos))
        });
        if cached.is_none() {
            (cache.key, cache.below, cache.way, cache.raised) = (Some(hkey), below, way_h, raised);
            cache.below_key = below_found.then_some(bkey);
        }
        // [r19-polish] (PH5) Drawn between last tick's place and this
        // one's, a walker who came off a flight of stairs this tick is
        // still on the flight on screen, but its height was read from the
        // leg it is on now (the sidewalk): it showed sunk to the head in
        // the steps. Where the drawn place is off the leg it is on now, its
        // level is that of the leg behind it that the place lies on (a few
        // legs back at most; the same at the top, coming off the deck).
        let raised = match &c.activity {
            nd_sim::Activity::Traveling { path, idx, .. } if *idx >= 2 && *idx < path.len() && !w.walk.raised.is_empty() => {
                let off = |a: SVec2, b: SVec2| pos.distance(nd_sim::roads::project_on_segment(pos, a, b).1);
                let d_now = off(path[*idx - 1], path[*idx]);
                if d_now > 0.05 {
                    let back = (idx.saturating_sub(6).max(1)..*idx).map(|j| (j, off(path[j - 1], path[j]))).min_by(|x, y| x.1.total_cmp(&y.1));
                    match back {
                        Some((j, d)) if d < d_now => w.walk.level_on_leg(path[j - 1], path[j], pos).max(0.0),
                        _ => raised,
                    }
                } else {
                    raised
                }
            }
            _ => raised,
        };
        let pos = if raised < 0.05 && !below && !self.flights.bins.is_empty() { self.flights.nudge(pos) } else { pos };
        // [K18] A bench's seat is on the park's ground; a curb sitter sits
        // on the sidewalk (its top, where walkers stand).
        let curb = pose == nd_sim::world::Pose::SittingKerb;
        // [sc-people] The bench figure is modeled on a 0.46 m seat at scale
        // 1 and drawn at the sitter's stature: lifted (or lowered) so their
        // seat is the bench's whatever their size, a child's feet off the
        // ground as on a real bench (a scaled figure sat at 0.46 x stature:
        // a child half into the slats).
        let bench_lift = nd_procgen::people::seat_lift(&key, stature);
        let mut t = Transform::from_translation(Vec3::new(pos.x, if lying { 0.12 } else if seated && !curb { 0.02 + bench_lift } else { 0.16 } + raised, pos.y));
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
        let settled = *vis == Visibility::Visible && platform == below && way.is_none_or(|x| x.0 == way_h) && kept == Some(&cache);
        Some(Seen::Drawn(Box::new(Drawn { e, look, seated, stature, pose: t, settled, written, mesh: mesh.0.id(), way: way_h, below, cache })))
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
    if let Some(mut k) = cache {
        *k = FigureCache { written: Some(t), ..d.cache };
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
    selection: Res<Selection>,
    lighting: Res<Lighting>,
    mut state: ResMut<RenderState>,
    (mut people, mut near, mut flights): (ResMut<people::PeopleRender>, ResMut<near_people::NearPeople>, Local<StairFlights>),
    mut stats: ResMut<RenderStats>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera: Query<&GlobalTransform, With<Camera3d>>,
    view: Query<Option<&bevy::camera::primitives::Frustum>, With<crate::camera::OrbitCamera>>,
    tools: Res<crate::tools::ToolState>,
    mut q: FigureQuery,
) {
    let _t = crate::frame_stats::span("sync_citizens");
    let lifted = lifts(*selection);
    // [pt-transit] Metro riders wait on the platform below the street:
    // drawn there in the Underground view only.
    let under = tools.depth == crate::tools::Depth::Underground;
    // [r19-feat2] A worker out on a lunch break stands at the bakery's or
    // cafe's door (`Visiting` with no building: only lunch leaves them
    // outside), drawn there.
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
    flights.refresh(w, sim.generation);
    // [looks] One lit material for every figure.
    let look_mat = people.material(&mut materials);
    people.cache.begin_frame();
    let sp = crate::frame_stats::span("cit_scan");
    if rescan {
        for (id, _) in w.citizens.iter() {
            if !state.citizens.contains_key(&id) {
                let e = commands
                    .spawn((Mesh3d(mats.citizen_mesh.clone()), MeshMaterial3d(look_mat.clone()), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, super::far_lod::MoverShadow::Person, CitizenTag, WayHeight::default(), FigureCache::default()))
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
    let shown = |id: CitizenId, c: &nd_sim::Citizen| c.is_visible() || (under && c.on_platform()) || (matches!(c.activity, nd_sim::citizens::Activity::Visiting(_)) && c.inside.is_none()) || crowd.away.contains(&id);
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
    let wheeled = |c: &nd_sim::Citizen, (k, s): (nd_procgen::people::PersonKey, f32)| (nd_procgen::people::PersonKey { ride: k.ride && !w.wheeling_bike(c), bike: if k.ride && !w.wheeling_bike(c) { k.bike } else { 0 }, ..k }, s);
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
                let (k, s) = wheeled(c, people::figure_with(c, look));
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
    if near_people::NearPeople::wanted(plain) {
        let rain = climate::umbrella_weather(w, &lighting);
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
            let extras = nd_procgen::people_near::near_extras(&key, c.seed, c.age, rain);
            near.candidates.push(near_people::NearCandidate { src: e, rank: nd_procgen::hash::hash2(c.seed, 0x756D_6272) as u32, key: nd_procgen::people_near::NearKey { base: key, extras, face: nd_procgen::people_near::face_of(c.seed) }, stature, glow, walking: c.prev_pos.distance_squared(c.pos) > 1e-4 });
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
        let figures = Figures { w, q: &q, crowd: &people.crowd, flights: &flights, frustum, eye, f, stamp };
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
    let looks_key = (scan_key.1, scan_key.2, scan_key.3, lifted.citizen, look_mat.id());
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
                &mats.citizen_selected
            } else if flags & 2 != 0 {
                &mats.citizen_spotlight
            } else if plain {
                &mats.citizen
            } else {
                &look_mat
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

    /// [r25-viewdeck] (review) A long wait at a big terminal (a 380-place
    /// car ferry on a 12 m deck, a 30 m small pier) never stands two
    /// riders on one spot: the files stop at the deck's far edge and the
    /// rest queue back onto the forecourt.
    #[test]
    fn a_long_ferry_queue_never_stacks_people() {
        for (len, width) in [(30.0f32, 6.0f32), (44.0, 12.0)] {
            let head = len - 2.0;
            let per_file = ((head - 1.0) / QUEUE_STEP) as usize;
            let places: Vec<(f32, f32)> = (0..1200).map(|i| queue_place(i, head, per_file, width)).collect();
            for (i, a) in places.iter().enumerate() {
                assert!(a.1.abs() <= width * 0.5 - 0.9, "{i}: {:.2} across a {width} m deck", a.1);
                assert!(a.0 <= head + 0.01, "{i}: past the head");
                for b in &places[..i] {
                    assert!((a.0 - b.0).abs() > 0.3 || (a.1 - b.1).abs() > 0.3, "{i} on another's spot: {a:?} {b:?}");
                }
            }
            let on_deck = places.iter().filter(|p| p.0 >= 0.0).count();
            assert_eq!(on_deck, per_file * 2 * queue_files(width));
        }
        assert_eq!(queue_files(6.0), 3);
    }

    /// [r42-transit] Riders at a bus stop stand on the sidewalk (1.4 to 4.6 m
    /// out from the stop point), clear of the road and of each other.
    #[test]
    fn a_crowd_at_a_bus_stop_stands_on_the_sidewalk() {
        let places: Vec<(f32, f32)> = (0..90).map(stop_place).collect();
        for (i, a) in places.iter().enumerate() {
            assert!(a.1 > 1.6 && a.1 < 1.4 + nd_sim::zoning::SIDEWALK - 0.4 && a.0 > 0.0 && a.0 < 20.0, "{i}: {a:?}");
            assert!(places[..i].iter().all(|b| (a.0 - b.0).abs() > 0.5 || (a.1 - b.1).abs() > 0.5), "{i} on another's spot: {a:?}");
        }
    }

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

/// [r19-feat2] The shop doors of each building as drawn (`append_building`
/// keeps them as it meshes the building): by host building, the unit and
/// the foot of its sign on the facade with the way out.
static SHOP_DOORS: std::sync::LazyLock<std::sync::Mutex<HashMap<BuildingId, Vec<nd_procgen::surface::ShopDoor>>>> = std::sync::LazyLock::new(Default::default);

/// [r44-tick] Counts the changes to [`SHOP_DOORS`]: who is out to lunch is
/// placed anew when it moves.
static DOORS_DRAWN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(super) fn doors_drawn() -> u64 {
    DOORS_DRAWN.load(std::sync::atomic::Ordering::Relaxed)
}

/// [r19-feat2] Keep building `id`'s drawn shop doors (none: forget it).
pub(super) fn keep_shop_doors(id: BuildingId, doors: &[nd_procgen::surface::ShopDoor]) {
    let Ok(mut m) = SHOP_DOORS.lock() else { return };
    DOORS_DRAWN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if doors.is_empty() {
        m.remove(&id);
    } else {
        m.insert(id, doors.to_vec());
    }
}

/// [r19-feat2] Places round a shop door for those out to lunch there:
/// across the door and out from it (m), so a few stand in a small knot,
/// none on another's spot.
const LUNCH_SLOTS: [(f32, f32); 8] = [(0.0, 0.9), (0.9, 0.8), (-0.9, 0.8), (0.45, 1.7), (-0.45, 1.7), (1.5, 1.5), (-1.5, 1.5), (0.0, 2.5)];

/// [r19-feat2] Where the workers out on a lunch break are drawn, and which
/// way they face: in a knot at the door of the shop they are at, facing
/// it. A shop let in a bigger building (a tenant) stands under its own
/// sign on the facade, not at the building's main door: the sim puts
/// them at the lot's entrance, which a tenant shares with its host (a
/// bakery in the ground floor of an office block drew its customers at
/// the office door). A shop of its own: a few steps in from the lot's
/// entrance, as before. Drawing only; the sim is untouched.
pub(super) fn lunch_spots(w: &World) -> HashMap<CitizenId, (SVec2, f32)> {
    let _t = crate::frame_stats::span("lunch_spots");
    let mut out = HashMap::new();
    let lo = &w.economy.market.lunch_out;
    if lo.is_empty() {
        return out;
    }
    let mut by_shop: std::collections::BTreeMap<BuildingId, Vec<CitizenId>> = std::collections::BTreeMap::new();
    for &(id, shop) in lo {
        if w.citizens.get(id).is_some_and(|c| c.inside.is_none() && matches!(c.activity, nd_sim::Activity::Visiting(b) if b == shop)) {
            by_shop.entry(shop).or_default().push(id);
        }
    }
    let doors = SHOP_DOORS.lock().ok();
    for (shop, mut ids) in by_shop {
        let host = w.host_of(shop);
        let me = if host == shop { nd_sim::buildings::Occupant::Main } else { nd_sim::buildings::Occupant::Tenant(shop) };
        let unit = w.buildings.get(host).and_then(|b| b.units.iter().position(|u| u.shopfront && u.occupant == me));
        let drawn = unit.and_then(|u| doors.as_ref()?.get(&host)?.iter().find(|d| d.unit == u).map(|d| (d.at, d.out)));
        let Some((at, way_out)) = drawn.or_else(|| w.building_lot(shop).map(|l| {
            let o = l.front_dir.normalize_or_zero();
            (l.entrance() - o * 3.2, o)
        })) else {
            continue;
        };
        let side = SVec2::new(-way_out.y, way_out.x);
        ids.sort();
        let mut taken = [false; LUNCH_SLOTS.len()];
        for (n, id) in ids.into_iter().enumerate() {
            let Some(c) = w.citizens.get(id) else { continue };
            let h = nd_sim::hash::mix(c.seed, 0x4C55_4E43);
            let start = (h % LUNCH_SLOTS.len() as u64) as usize;
            let k = (0..LUNCH_SLOTS.len()).map(|i| (start + i) % LUNCH_SLOTS.len()).find(|k| !taken[*k]);
            let (s, d) = match k {
                Some(k) => {
                    taken[k] = true;
                    LUNCH_SLOTS[k]
                }
                // More than the slots: a second ring further out.
                None => (((n % 5) as f32 - 2.0) * 0.8, 3.2),
            };
            // A hand's width either way, so the knot is not a grid.
            let jit = |b: u64| (((h >> b) & 0xFF) as f32 / 255.0 - 0.5) * 0.25;
            let p = at + way_out * (d + jit(8)) + side * (s + jit(16));
            let face = (at - p).normalize_or_zero();
            out.insert(id, (p, face.y.atan2(face.x)));
        }
    }
    out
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

/// [r25-viewdeck] (PT30-4, Harvey: "people waiting on the docks") Where
/// the riders waiting on a ferry pier are drawn: in a queue for the
/// gangway, in the order they came (the sim's `since`), two abreast along
/// the boat's side of the deck from the pier head back towards the land
/// (a second double file beside it when it reaches the root), facing the
/// boat's end; in the rain the first of them stand under the shelter
/// (`ports::FERRY_SHELTER`) and the queue starts behind it. How many wait
/// and when they board are the sim's (they leave the deck when the boat
/// is in); only the places on the deck are drawn here.
pub(super) fn ferry_queue_spots(w: &World) -> HashMap<CitizenId, (SVec2, f32)> {
    // [r25-viewdeck fix] Keyed by the city too: a loaded city at the same
    // tick with the same head count got the old one's places.
    static CACHE: std::sync::LazyLock<std::sync::Mutex<((u64, u64, usize), HashMap<CitizenId, (SVec2, f32)>)>> = std::sync::LazyLock::new(|| std::sync::Mutex::new(((u64::MAX, u64::MAX, 0), HashMap::new())));
    let key = (super::observatory::CITY.load(std::sync::atomic::Ordering::Relaxed), w.clock.tick, w.citizens.len());
    if let Ok(c) = CACHE.lock() {
        if c.0 == key {
            return c.1.clone();
        }
    }
    let _t = crate::frame_stats::span("ferry_queue_spots");
    let mut out = HashMap::new();
    let mut by_pier: std::collections::BTreeMap<BuildingId, Vec<(u64, CitizenId)>> = std::collections::BTreeMap::new();
    if w.ports.ports.values().any(|p| p.kind.is_ferry()) {
        for (id, c) in w.citizens.iter() {
            let (nd_sim::Activity::Waiting { at }, Some(t)) = (&c.activity, c.transit.as_ref()) else { continue };
            let nd_sim::transit::TransitLeg::Ferry { board, .. } = t.leg else { continue };
            // On the pier (an older save's riders in the water beside it are
            // moved onto the deck by the sim on load: `riders_onto_the_deck`).
            if w.ports.port_of(board).is_some_and(|p| p.on_pier(*at)) {
                by_pier.entry(board).or_default().push((t.since, id));
            }
        }
    }
    let rain = w.weather.precip_intensity().is_some();
    for (b, mut riders) in by_pier {
        let Some(port) = w.ports.port_of(b) else { continue };
        riders.sort();
        let [root, tip] = port.pier;
        let len = root.distance(tip);
        let along = (tip - root).normalize_or_zero();
        let across = SVec2::new(-along.y, along.x);
        let width = port.kind.pier().1;
        let boat = if (port.berth - root).dot(across) >= 0.0 { 1.0 } else { -1.0 };
        let heading = along.y.atan2(along.x);
        let mut k = 0usize;
        // Under the shelter first, in the rain: rows across its width.
        if rain {
            let [s0, s1] = nd_sim::ports::FERRY_SHELTER;
            let (rows, cols) = (((len * (s1 - s0)) / QUEUE_STEP) as usize, ((width - 1.6) / 0.6).max(1.0) as usize);
            for r in 0..rows {
                for col in 0..cols {
                    let Some(&(_, id)) = riders.get(k) else { break };
                    let p = root + along * (len * s1 - 0.4 - r as f32 * QUEUE_STEP) + across * ((col as f32 + 0.5) / cols as f32 - 0.5) * (width - 1.6);
                    out.insert(id, (p, heading));
                    k += 1;
                }
            }
        }
        // The queue: two abreast from the head back to the root.
        let head = len - 2.0 - if rain { len * (1.0 - nd_sim::ports::FERRY_SHELTER[0]) - 2.0 } else { 0.0 };
        let per_file = ((head - 1.0) / QUEUE_STEP).max(4.0) as usize;
        for (n, &(since, id)) in riders.iter().enumerate().skip(k) {
            let (at, lane) = queue_place(n - k, head, per_file, width);
            let jit = ((nd_sim::hash::mix(since, n as u64) & 0xFF) as f32 / 255.0 - 0.5) * 0.12;
            let p = root + along * (at + jit) + across * boat * lane;
            out.insert(id, (p, heading));
        }
    }
    if let Ok(mut c) = CACHE.lock() {
        *c = (key, out.clone());
    }
    out
}

/// [r42-transit] Where the riders waiting for a bus are drawn: on the sidewalk
/// at the stop, in the order they came, under the shelter and then in a line
/// back along the curb behind it, facing where the bus comes from. (They all
/// stood on the stop itself, which is the point at the curb a bus pulls up
/// to: thirty people in the road, on top of each other.) Who waits and who
/// boards is the sim's.
pub(super) fn bus_stop_spots(w: &World) -> HashMap<CitizenId, (SVec2, f32)> {
    type Spots = ((u64, u64, usize), HashMap<CitizenId, (SVec2, f32)>);
    static CACHE: std::sync::LazyLock<std::sync::Mutex<Spots>> = std::sync::LazyLock::new(|| std::sync::Mutex::new(((u64::MAX, u64::MAX, 0), HashMap::new())));
    let key = (super::observatory::CITY.load(std::sync::atomic::Ordering::Relaxed), w.clock.tick, w.citizens.len());
    if let Ok(c) = CACHE.lock() {
        if c.0 == key {
            return c.1.clone();
        }
    }
    let _t = crate::frame_stats::span("bus_stop_spots");
    // By where the stop is: lines that share one share its line of people.
    let mut by_stop: std::collections::BTreeMap<(u32, u32), (nd_sim::transit::BusStop, Vec<(u64, CitizenId)>)> = std::collections::BTreeMap::new();
    if !w.transit.routes.is_empty() {
        for (id, c) in w.citizens.iter() {
            let (nd_sim::Activity::Waiting { .. }, Some(t)) = (&c.activity, c.transit.as_ref()) else { continue };
            let nd_sim::transit::TransitLeg::Bus { route, board, .. } = t.leg else { continue };
            let Some(stop) = w.transit.routes.get(route).and_then(|r| r.stops.get(board)) else { continue };
            if c.pos.distance(stop.pos) < 6.0 {
                by_stop.entry((stop.pos.x.to_bits(), stop.pos.y.to_bits())).or_insert_with(|| (*stop, Vec::new())).1.push((t.since, id));
            }
        }
    }
    let mut out = HashMap::new();
    for (stop, mut riders) in by_stop.into_values() {
        if w.roads.try_segment(stop.segment).is_none_or(|s| !s.alive) {
            continue;
        }
        let (a, b) = w.roads.segment_points(stop.segment);
        let (_, mid) = nd_sim::roads::project_on_segment(stop.pos, a, b);
        let away = (stop.pos - mid).normalize_or_zero();
        // The way the bus comes from: traffic keeps right.
        let back = SVec2::new(-away.y, away.x);
        riders.sort();
        for (k, &(since, id)) in riders.iter().enumerate() {
            let (along, off) = stop_place(k);
            let jit = |salt: u64| (nd_sim::hash::mix(since ^ k as u64, salt) & 0xFF) as f32 / 255.0 - 0.5;
            let p = stop.pos + back * (along + 0.22 * jit(1)) + away * (off + 0.16 * jit(2));
            let look = back.rotate(SVec2::from_angle(1.1 * jit(3)));
            out.insert(id, (p, look.y.atan2(look.x)));
        }
    }
    if let Ok(mut c) = CACHE.lock() {
        *c = (key, out.clone());
    }
    out
}

/// [r42-transit] The `k`th place at a bus stop: meters back from its pole
/// along the curb, and out from the stop point at the curb (the sidewalk is
/// 1.4 to 4.6 m out). Twelve in two files in front of the shelter's bench,
/// the rest four abreast behind it.
pub(super) fn stop_place(k: usize) -> (f32, f32) {
    const STEP: f32 = 0.66;
    if k < 12 {
        return (0.1 + (k / 2) as f32 * STEP, 1.75 + (k % 2) as f32 * 0.62);
    }
    let k = k - 12;
    (5.0 + (k / 4) as f32 * STEP, 1.8 + (k % 4) as f32 * 0.66)
}

/// [r25-viewdeck] The `i`th place in a ferry pier's queue (after any under
/// the shelter): how far along the pier from its root (m; below zero is
/// back on the land behind it) and how far across from its middle towards
/// the boat's side. Two abreast from `head` back to the root, `per_file`
/// rows a file, then a second double file beside it, as many files as fit
/// across a `width` m deck ([`queue_files`]); past those the queue runs on
/// back off the pier's root onto the forecourt in rows across the same
/// files, so a long wait at a big terminal never stands two on one spot.
pub(super) fn queue_place(i: usize, head: f32, per_file: usize, width: f32) -> (f32, f32) {
    let files = queue_files(width);
    let lane = |file: usize, side: usize| width * 0.5 - 1.33 - file as f32 * 1.4 - if side == 0 { 0.0 } else { 0.62 };
    let on_deck = per_file * 2 * files;
    if i < on_deck {
        let (file, rest) = (i / (per_file * 2), i % (per_file * 2));
        return (head - (rest / 2) as f32 * QUEUE_STEP, lane(file, rest % 2));
    }
    let j = i - on_deck;
    let across = files * 2;
    let (row, slot) = (j / across, j % across);
    (-1.0 - row as f32 * QUEUE_STEP, lane(slot / 2, slot % 2))
}

/// [r25-viewdeck] How many double files of a queue fit across a pier's
/// deck `width` m wide, a metre clear of each edge.
pub(super) fn queue_files(width: f32) -> usize {
    (((width - 2.95) / 1.4).floor() as i64 + 1).max(1) as usize
}

/// [r25-viewdeck] The drawn places of terminal `b`'s waiting riders, queue
/// order (for the remote API).
pub(crate) fn ferry_queue_of(w: &World, b: BuildingId) -> Vec<SVec2> {
    let spots = ferry_queue_spots(w);
    let mut v: Vec<(u64, SVec2)> = w
        .citizens
        .iter()
        .filter_map(|(id, c)| {
            let t = c.transit.as_ref()?;
            matches!(t.leg, nd_sim::transit::TransitLeg::Ferry { board, .. } if board == b).then_some(())?;
            spots.get(&id).map(|s| (t.since, s.0))
        })
        .collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

/// [r25-viewdeck] Metres between two people in a queue, front to back.
pub(super) const QUEUE_STEP: f32 = 0.75;

/// [r25-viewdeck] Game minutes a visitor spends at a viewer before another
/// may take a turn.
pub(super) const VIEWER_TURN: u64 = 12;

/// [r19-feat2] Where lunch-goer `id` is drawn and faces, if out to lunch
/// at a shop (`lunch_spots`).
pub(crate) fn lunch_pose(w: &World, id: CitizenId) -> Option<(SVec2, f32)> {
    if !w.economy.market.lunch_out.iter().any(|(c, _)| *c == id) {
        return None;
    }
    lunch_spots(w).get(&id).copied()
}

/// [r19-feat2] The drawn door of `shop` if its building drew one (a
/// shopfront), for the remote API.
pub(crate) fn drawn_shop_door(w: &World, shop: BuildingId) -> Option<(SVec2, SVec2)> {
    let host = w.host_of(shop);
    let me = if host == shop { nd_sim::buildings::Occupant::Main } else { nd_sim::buildings::Occupant::Tenant(shop) };
    let unit = w.buildings.get(host)?.units.iter().position(|u| u.shopfront && u.occupant == me)?;
    let m = SHOP_DOORS.lock().ok()?;
    m.get(&host)?.iter().find(|d| d.unit == unit).map(|d| (d.at, d.out))
}
