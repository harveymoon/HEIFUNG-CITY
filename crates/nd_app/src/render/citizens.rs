//! Citizens on foot: figures, poses, highlight.
//!
//! [refactor/app] Split out of `render.rs`.

use super::*;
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
fn par_filter_map<T: Sync, U: Send + 'static>(items: &[T], min_run: usize, f: impl Fn(&T) -> Option<U> + Sync) -> Vec<U> {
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
    flights: &'a nd_sim::walk::StairFlights,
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
        let pos = if lying && crowd.down.contains(&id) { pos + SVec2::new(-c.heading.sin(), c.heading.cos()) * 2.6 } else { pos };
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
        let raised = if w.walk.raised.is_empty() { raised } else { crate::rider_pose::drawn_climb(w, c, pos) };
        let pos = if raised < 0.05 && !below && !self.flights.is_empty() { self.flights.nudge(pos) } else { pos };
        // [K18] A bench's seat is on the park's ground; a curb sitter sits
        // on the sidewalk (its top, where walkers stand).
        let curb = pose == nd_sim::world::Pose::SittingKerb;
        // [sc-people] The bench figure is modeled on a 0.46 m seat at scale
        // 1 and drawn at the sitter's stature: lifted (or lowered) so their
        // seat is the bench's whatever their size, a child's feet off the
        // ground as on a real bench (a scaled figure sat at 0.46 x stature:
        // a child half into the slats).
        let bench_lift = if key.sit == nd_procgen::people::SIT_BENCH { nd_procgen::people::BENCH_SEAT * (1.0 - stature) } else { 0.0 };
        let mut t = Transform::from_translation(Vec3::new(pos.x, if lying { 0.12 } else if seated && !curb { 0.02 + bench_lift } else { 0.16 } + raised, pos.y));
        // [r34-builders] Up in a cab: its floor, over the ground the lift
        // stands it on.
        if let Some((cab, _)) = crowd.cabs.get(&id) {
            t.translation.y = cab.y - super::lift::lie_height(w, pos);
        }
        if c.on_platform() {
            t.translation.y = 0.16 - nd_sim::subway::DEPTH;
        }
        t.rotation = Quat::from_rotation_y(-heading);
        if lying {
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
    // The seated figures are modeled sitting (`PersonKey::sit`); only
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
    (mut people, mut near, mut flights): (ResMut<people::PeopleRender>, ResMut<near_people::NearPeople>, Local<Option<((u64, u64), nd_sim::walk::StairFlights)>>),
    mut stats: ResMut<RenderStats>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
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
    let flights_key = (sim.generation, w.walk.version);
    if flights.as_ref().is_none_or(|(k, _)| *k != flights_key) {
        *flights = Some((flights_key, nd_sim::walk::StairFlights::of(&w.walk)));
    }
    let Some((_, flights)) = flights.as_ref() else { return };
    // [looks] One lit material for every figure; its trim glows at night.
    let look_mat = people.material(&mut materials, &mut images);
    people.set_night(night_strength(&sim, &lighting), &mut materials);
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
    // their knees up), not a standing one squashed into the ground.
    let sit_of = |id: CitizenId, ride: bool| match w.pose_among(id, &crowd.down, &crowd.homeless) {
        _ if ride || plain => 0,
        nd_sim::world::Pose::Bench => nd_procgen::people::SIT_BENCH,
        nd_sim::world::Pose::SittingKerb => nd_procgen::people::SIT_GROUND,
        _ => 0,
    };
    // [r4-crossings] A cyclist on a footbridge's stairs or deck walks the
    // bike over: drawn on foot there, not riding up the steps into the air.
    let wheeled = |c: &nd_sim::Citizen, (k, s): (nd_procgen::people::PersonKey, f32)| (nd_procgen::people::PersonKey { ride: k.ride && !w.wheeling_bike(c), bike: if k.ride && !w.wheeling_bike(c) { k.bike } else { 0 }, ..k }, s);
    // [r19-flagsR] (Harvey's flag FL11: "most people are fully dressed" on
    // the beach) Someone sitting out on a beach is in swimwear.
    let swim_outfit = |c: &nd_sim::Citizen, k: &nd_procgen::people::PersonKey| match c.activity {
        nd_sim::Activity::Sitting { park, .. } if !k.ride && w.buildings.get(park).and_then(|b| w.lots.get(b.lot)).is_some_and(|l| l.shore.beach) => nd_procgen::people::OUTFIT_SWIM,
        _ => k.outfit,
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
                // in the air.
                let outfit = swim_outfit(c, &k);
                let sit = match sit_of(id, k.ride) {
                    nd_procgen::people::SIT_BENCH if outfit == nd_procgen::people::OUTFIT_SWIM => nd_procgen::people::SIT_GROUND,
                    other => other,
                };
                (id, e, nd_procgen::people::PersonKey { sit, outfit, ..k }, s, c.pos)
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
            near.candidates.push(near_people::NearCandidate { src: e, rank: nd_procgen::hash::hash2(c.seed, 0x756D_6272) as u32, key: nd_procgen::people_near::NearKey { base: key, extras }, stature, glow });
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
        let figures = Figures { w, q: &q, crowd: &people.crowd, flights, frustum, eye, f, stamp };
        par_filter_map(&people.crowd.order, 256, |&(_, k)| figures.look(&figures.crowd.outdoors[k as usize]))
    };
    // The figure of each look on screen, asked of the cache once.
    let mut meshes_of: Vec<Option<Handle<Mesh>>> = vec![None; people.crowd.looks_out.len()];
    let mut on_screen = vec![false; meshes_of.len()];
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
        on_screen[d.look as usize] = true;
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

/// [r19-feat2] Where the workers out on a lunch break are drawn, and which
/// way they face (`nd_sim::standing::lunch_spots`), at the doors as drawn.
pub(super) fn lunch_spots(w: &World) -> nd_sim::standing::Spots {
    let _t = crate::frame_stats::span("lunch_spots");
    let doors = SHOP_DOORS.lock().ok();
    nd_sim::standing::lunch_spots(w, &|host, unit| doors.as_ref()?.get(&host)?.iter().find(|d| d.unit == unit).map(|d| (d.at, d.out)))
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

/// [r25-viewdeck] The drawn places of terminal `b`'s waiting riders, queue
/// order (for the remote API).
pub(crate) fn ferry_queue_of(w: &World, b: BuildingId) -> Vec<SVec2> {
    let spots = nd_sim::standing::ferry_queue_spots(w);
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
