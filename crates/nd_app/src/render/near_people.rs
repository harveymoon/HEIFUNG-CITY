//! [r17-people] Near figures: within a few dozen meters of the camera a
//! citizen (or anyone else drawn) is drawn as the detailed figure of
//! `nd_procgen::person` instead of the far one, and moves.
//!
//! How it fits the far figures:
//! - The far figure stays as it is (its entity, its pose, its material,
//!   the selection and spotlight, heat vision and the focus views). The near
//!   figure is a separate entity from a small pool, lent to whoever is close
//!   ([`NearPeople`]): it copies the far entity's place, turn and visibility
//!   every frame, after the lift onto decks and bridges.
//! - The swap is a cross-fade: the near entity's `VisibilityRange` ends
//!   where the far one's (given only while a near one is lent) begins, and
//!   Bevy dithers the two across that band. The band is [`NEAR_BAND`]
//!   (orbit) or [`STREET_BAND`] (walk, drive, follow: everyone close is
//!   near), and a figure is lent a few meters before the band and kept a
//!   few meters past it, so it never flickers between the two.
//! - [r45-people] Within [`CLOSE_BAND`] the nearest have a second near
//!   entity, the closest level (a face to look into, separate fingers), and
//!   the same cross-fade between the two. Both levels are one body in one
//!   pose: they share the figure's bones.
//! - Looks: built from the far figure's own `PersonKey` plus its extras
//!   (carry, umbrella in the rain, an older stoop) and their own face, cached
//!   per look and level and shared by everyone who looks alike. They are put
//!   together on the task pool; until one is there its figure stays a level
//!   further.
//! - [r45-people] What each figure does (its `person::Act`: the stride by how
//!   far it moved, so the feet keep to the ground up to a brisk cadence at
//!   high game speeds; standing, talking, at a phone, on a bench, on a bike)
//!   is kept here; every frame `person::pose` gives its bones and
//!   `people_rig` takes them to the vertex shader.
//! - [r45-people] One figure of each level is always at the eye, with no size
//!   ([`warm_up`]): what the graphics card needs to draw people is ready with
//!   the city. (Until it was, the first to come near were cut out of the
//!   picture for a second or two.)
//! - Off for the plain figures (`ND_PLAIN_PEOPLE=1`), the stand-in views
//!   (heat, focus, ghost) and `ND_NEAR_PEOPLE=0` (for comparing frames).

use super::people_rig::{self, BoneFrame, Pictures, RigMaterial, FIGURES, FIGURE_BYTES};
use super::*;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{NoAutoAabb, NoFrustumCulling, VisibilityRange};
use bevy::mesh::MeshTag;
use bevy::render::renderer::RenderDevice;
use bevy::tasks::{block_on, poll_once, AsyncComputeTaskPool, Task};
use nd_procgen::people::PersonKey;
use nd_procgen::people_near::{NearExtras, NearKey};
use nd_procgen::person::{self, gait, Act, Doing, Level, Look, Rig};

/// Orbit view: near figures fade out from 30 to 42 m.
pub(super) const NEAR_BAND: (f32, f32) = (30.0, 42.0);
/// Walk, drive and follow views: from 44 to 58 m.
pub(super) const STREET_BAND: (f32, f32) = (44.0, 58.0);
/// The closest level fades out from 10 to 12 m.
const CLOSE_BAND: (f32, f32) = (10.0, 12.0);
/// Lent this far before the band's end, kept this far past it.
const LEND_BEFORE: f32 = 3.0;
const KEEP_PAST: f32 = 10.0;
/// With all lent, one goes to someone this much nearer.
const MAKE_ROOM: f32 = 6.0;
/// The same for the closest level.
const CLOSE_LEND_BEFORE: f32 = 2.0;
const CLOSE_KEEP_PAST: f32 = 4.0;
/// Near figures at most at once, and at the closest level.
pub(super) const NEAR_CAP: usize = 360;
const CLOSE_CAP: usize = 48;
/// Near and closest looks cached at most.
const NEAR_MESH_CAP: usize = 640;
const CLOSE_MESH_CAP: usize = 96;
/// Looks being put together at once, and new ones taken in a frame (each is
/// 0.1 to 0.4 MB for the graphics card), more of them in a long frame: this
/// many a second.
const MAKING_CAP: usize = 48;
const TAKEN_PER_FRAME: usize = 8;
const TAKEN_PER_SECOND: f32 = 480.0;
/// Those standing closer than this and facing each other talk.
const TALK_GAP: f32 = 1.7;
/// Seconds from one thing done to another.
const CHANGE_S: f32 = 0.45;

/// [r18-motion] `ND_NEAR_SCALE=x` stretches the bands by `x` (for
/// measuring what a longer near distance costs; 1 by default).
pub(super) fn band_scale() -> f32 {
    static S: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *S.get_or_init(|| std::env::var("ND_NEAR_SCALE").ok().and_then(|v| v.parse::<f32>().ok()).filter(|v| (0.5..=4.0).contains(v)).unwrap_or(1.0))
}

/// How far the candidates reach, with the bands as scaled: the street band's
/// end and the keep.
pub(super) fn candidate_reach() -> f32 {
    STREET_BAND.1 * band_scale() + KEEP_PAST + 2.0
}

/// A near entity.
#[derive(Component)]
pub(super) struct NearProxy;

/// Someone close enough for a near figure this frame, as the far
/// renderers (`citizens`, `stand_ins`) found them.
#[derive(Clone, Copy)]
pub(super) struct NearCandidate {
    /// The far figure's entity.
    pub src: Entity,
    pub key: NearKey,
    pub stature: f32,
    /// A fixed rank from the citizen's seed: who keeps their umbrella in a
    /// tight crowd ([`spread_umbrellas`]), and how they stand and look about.
    pub rank: u32,
    /// [r18-motion] Glowing as the far figure does: 0 none, [`GLOW_SELECTED`]
    /// or [`GLOW_SPOTLIGHT`].
    pub glow: u8,
    /// On their way, by where the last tick had them: how someone first seen
    /// while the city stands still is found, in mid-step.
    pub walking: bool,
    /// [r46-boats] Taken along by what they stand on, a boat's deck: moved,
    /// and not by their own feet.
    pub carried: bool,
}

/// [r18-motion] The selected citizen keeps the near figure, glowing (Harvey,
/// 2026-11-26: "when I click on a person they revert back to their blocky
/// version"; the selected and spotlit were left to their far figure for
/// its glow material).
pub(super) const GLOW_SELECTED: u8 = 1;
pub(super) const GLOW_SPOTLIGHT: u8 = 2;

/// A near figure lent to a far one.
struct Lent {
    /// Its entity, and the closest level's while that is lent too.
    near: Entity,
    close: Option<Entity>,
    /// Whose bones are its own in the buffer.
    slot: u32,
    key: NearKey,
    /// The look the closest entity has on.
    close_key: Option<NearKey>,
    rig: Box<Rig>,
    act: Act,
    /// What it did before, and how far it is into what it does now.
    before: Option<(Act, f32)>,
    stature: f32,
    last: Option<Vec3>,
    glow: u8,
    /// On the layer below ground, as its source is (`depth`).
    below: bool,
    /// Meters from the eye.
    away: f32,
}

/// A look put together: its mesh, when it was last on screen, its triangles.
struct Made {
    mesh: Handle<Mesh>,
    used: u64,
    tris: usize,
}

/// The looks there are and those under way.
#[derive(Default)]
struct Looks {
    made: std::collections::BTreeMap<(Level, NearKey), Made>,
    making: HashMap<(Level, NearKey), Task<(Mesh, usize)>>,
    frame: u64,
    built: usize,
}

impl Looks {
    /// A look's mesh and triangles; none yet: it is put on the way.
    fn get(&mut self, key: &NearKey, level: Level) -> Option<(Handle<Mesh>, usize)> {
        let k = (level, *key);
        if let Some(m) = self.made.get_mut(&k) {
            m.used = self.frame;
            return Some((m.mesh.clone(), m.tris));
        }
        if !self.making.contains_key(&k) && self.making.len() < MAKING_CAP {
            let task = AsyncComputeTaskPool::get().spawn(async move {
                let data = person::mesh(&k.1, k.0);
                // Nothing reads it back: its bounds are given (`BOUNDS`).
                (to_mesh(&data, true), data.indices.len() / 3)
            });
            self.making.insert(k, task);
        }
        None
    }

    /// Take in those that are finished.
    fn take(&mut self, meshes: &mut Assets<Mesh>, dt: f32) {
        let most = ((dt * TAKEN_PER_SECOND) as usize).clamp(TAKEN_PER_FRAME, MAKING_CAP);
        let done: Vec<(Level, NearKey)> = self.making.iter().filter(|(_, t)| t.is_finished()).map(|(k, _)| *k).take(most).collect();
        for k in done {
            let Some((mesh, tris)) = self.making.remove(&k).and_then(|mut t| block_on(poll_once(&mut t))) else { continue };
            let _b = crate::frame_stats::span("near_build");
            let cap = if k.0 == Level::Closest { CLOSE_MESH_CAP } else { NEAR_MESH_CAP };
            if self.made.keys().filter(|m| m.0 == k.0).count() >= cap {
                // The look longest off screen goes (in key order among equals).
                let oldest = self.made.iter().filter(|(m, e)| m.0 == k.0 && e.used < self.frame).min_by_key(|(_, e)| e.used).map(|(m, _)| *m);
                if let Some(o) = oldest {
                    self.made.remove(&o);
                }
            }
            self.built += 1;
            self.made.insert(k, Made { mesh: meshes.add(mesh), used: self.frame, tris });
        }
    }
}

#[derive(Resource)]
pub(super) struct NearPeople {
    /// Filled by `sync_citizens` and `sync_stand_ins` each frame.
    pub candidates: Vec<NearCandidate>,
    /// Everyone's material; [r18-motion] glowing: selected, spotlit. Each
    /// for the near level and for the closest, whose hair is cut strand by
    /// strand.
    mats: Option<[[Handle<RigMaterial>; 2]; 3]>,
    /// [r45-cars] What the people in the vehicles' cabins are drawn in; none
    /// before the first near figure's.
    pub indoors: Option<Handle<RigMaterial>>,
    pictures: Option<Pictures>,
    night: i32,
    looks: Looks,
    free: Vec<Entity>,
    slots: Vec<u32>,
    lent: HashMap<Entity, Lent>,
    warm: Option<[Entity; 2]>,
    band: Option<(f32, f32)>,
    /// Seconds the city has not stood still.
    clock: f64,
}

impl Default for NearPeople {
    fn default() -> Self {
        NearPeople { candidates: Vec::new(), mats: None, indoors: None, pictures: None, night: -1, looks: Looks::default(), free: Vec::new(), slots: (people_rig::STILL + 1..FIGURES as u32).rev().collect(), lent: HashMap::default(), warm: None, band: None, clock: 0.0 }
    }
}

impl NearPeople {
    /// What a figure posed for good and out in the open is drawn in (its slot
    /// is [`people_rig::STILL`]): a motorcycle's rider (`close_cars.rs`).
    pub(super) fn outdoors(&self) -> Option<&Handle<RigMaterial>> {
        self.mats.as_ref().map(|m| &m[0][0])
    }

    /// All that anybody near is drawn in.
    pub(super) fn all_materials(&self) -> impl Iterator<Item = &Handle<RigMaterial>> {
        self.mats.iter().flatten().flatten().chain(&self.indoors)
    }
}

/// `ND_NEAR_PEOPLE=0`: no near figures (for comparing frames).
pub(super) fn near_off() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| std::env::var("ND_NEAR_PEOPLE").is_ok_and(|v| v == "0"))
}

impl NearPeople {
    /// Whether the far renderers should list candidates this frame.
    pub(super) fn wanted(plain: bool) -> bool {
        !plain && !near_off()
    }
}

/// Someone at the eye at each level, all their corners in one spot: nothing to
/// see, but drawn, so that the pipelines for people are made with the city's.
fn warm_up(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &[Handle<RigMaterial>; 2]) -> [Entity; 2] {
    let key = NearKey { base: PersonKey::default(), extras: NearExtras::NONE, face: 0 };
    [Level::Near, Level::Closest].map(|l| {
        let mut data = person::mesh(&key, l);
        data.indices = vec![0; 3];
        let at_eye = (NotShadowCaster, bounds(), NoAutoAabb, NoFrustumCulling, proxy_range(NEAR_BAND, false));
        commands.spawn((Mesh3d(meshes.add(to_mesh(&data, true))), MeshMaterial3d(mats[usize::from(l == Level::Closest)].clone()), Transform::IDENTITY, Visibility::Inherited, at_eye, MeshTag(0), NearProxy)).id()
    })
}

/// From the eye out to `end`, or from where the closest level leaves off.
fn proxy_range(end: (f32, f32), after_close: bool) -> VisibilityRange {
    let start = if after_close { close_band() } else { (-2.0, -1.0) };
    VisibilityRange { start_margin: start.0..start.1, end_margin: end.0..end.1, use_aabb: false }
}

fn close_band() -> (f32, f32) {
    (CLOSE_BAND.0 * band_scale(), CLOSE_BAND.1 * band_scale())
}

fn far_range(band: (f32, f32)) -> VisibilityRange {
    VisibilityRange { start_margin: band.0..band.1, end_margin: 1.0e6..1.0e6 + 1.0, use_aabb: false }
}

/// A far figure alone again: drawn from anywhere, by a range that fades like
/// the one it had. (Never take a range away from something on screen: Bevy
/// goes on drawing it with the fade in its look, now by the first range there
/// is, until its mesh or its material changes. In a paused city nothing does,
/// and whoever had been near was gone but for their shadow.)
fn alone_range() -> VisibilityRange {
    far_range((-2.0, -1.0))
}

/// Everything a figure may reach in any pose: on a bike, under an umbrella, on
/// their back, arms in the air, in the water to the shoulders (its mesh is
/// posed on the graphics card).
fn bounds() -> Aabb {
    Aabb::from_min_max(Vec3::new(-1.15, -1.6, -0.95), Vec3::new(1.25, 2.45, 0.95))
}

/// Umbrellas closer than this to another one: only one of them stays up.
pub(super) const UMBRELLA_GAP: f32 = 0.8;

/// [r17-people] People queued on almost the same spot (a bus stop in the
/// snow) each put their umbrella up and the canopies piled into a layered
/// stack. Going through the umbrella holders in a fixed order (their seed
/// rank), one keeps it up only if no one kept before stands within
/// [`UMBRELLA_GAP`] (a figure that put theirs down needs half as much
/// again before it goes back up, so passers-by do not flicker); the others
/// stand under it with it down (a hoodie's hood up instead).
fn spread_umbrellas(by_src: &mut HashMap<Entity, NearCandidate>, candidates: &[NearCandidate], lent: &HashMap<Entity, Lent>, sources: &Query<(&Transform, &Visibility), Without<NearProxy>>) {
    let mut holders: Vec<(u32, u64, Entity, SVec2)> = candidates
        .iter()
        .filter(|c| c.key.extras.umbrella)
        .filter_map(|c| sources.get(c.src).ok().map(|(t, _)| (c.rank, c.src.to_bits(), c.src, SVec2::new(t.translation.x, t.translation.z))))
        .collect();
    holders.sort_by_key(|h| (h.0, h.1));
    holders.dedup_by_key(|h| h.2);
    let mut grid: HashMap<(i32, i32), Vec<SVec2>> = HashMap::new();
    let cell = |p: SVec2| ((p.x / UMBRELLA_GAP).floor() as i32, (p.y / UMBRELLA_GAP).floor() as i32);
    for (_, _, src, p) in holders {
        let was_down = lent.get(&src).is_some_and(|l| !l.key.extras.umbrella);
        let gap = if was_down { UMBRELLA_GAP * 1.5 } else { UMBRELLA_GAP };
        let (cx, cy) = cell(p);
        let crowded = (-2..=2).any(|dx| (-2..=2).any(|dy| grid.get(&(cx + dx, cy + dy)).is_some_and(|v| v.iter().any(|q| q.distance(p) < gap))));
        if crowded {
            if let Some(c) = by_src.get_mut(&src) {
                let hoodie = nd_sim::looks::Outfit::ALL.get(c.key.base.outfit as usize) == Some(&nd_sim::looks::Outfit::Hoodie);
                c.key.extras.umbrella = false;
                c.key.extras.hood_up = hoodie;
            }
        } else {
            grid.entry((cx, cy)).or_default().push(p);
        }
    }
}

/// With all near figures lent (`lent`: the farthest last), whose goes to
/// someone `away` meters off: the farthest one's, if they are some meters
/// farther.
fn gives_way(lent: &[(f32, Entity)], away: f32) -> Option<Entity> {
    lent.last().filter(|(d, _)| *d > away + MAKE_ROOM).map(|(_, e)| *e)
}

/// Those standing face to face: they talk.
fn talkers(lent: &HashMap<Entity, Lent>, sources: &Query<(&Transform, &Visibility), Without<NearProxy>>) -> std::collections::HashSet<Entity> {
    let mut idle: Vec<(Entity, Vec3, Vec3)> = lent
        .iter()
        .filter(|(_, l)| l.act.pace < 0.05 && matches!(l.act.doing, Doing::Up | Doing::Talk))
        .filter_map(|(e, _)| sources.get(*e).ok().filter(|(_, v)| **v != Visibility::Hidden).map(|(t, _)| (*e, t.translation, t.rotation * Vec3::X)))
        .collect();
    idle.sort_unstable_by_key(|i| i.0);
    let cell = |p: Vec3| ((p.x / TALK_GAP).floor() as i32, (p.z / TALK_GAP).floor() as i32);
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::default();
    for (i, p) in idle.iter().enumerate() {
        grid.entry(cell(p.1)).or_default().push(i);
    }
    let mut out = std::collections::HashSet::new();
    for (i, a) in idle.iter().enumerate() {
        let (cx, cz) = cell(a.1);
        let near = (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z))).filter_map(|(x, z)| grid.get(&(cx + x, cz + z))).flatten();
        for &j in near {
            let b = &idle[j];
            let d = b.1 - a.1;
            if i != j && d.length() < TALK_GAP && d.dot(a.2) > 0.4 * d.length() && d.dot(b.2) < -0.4 * d.length() {
                out.insert(a.0);
            }
        }
    }
    out
}

/// Lend, update and take back the near figures (after the far figures
/// are posed and lifted).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn sync_near_people(
    mut commands: Commands,
    (time, sim): (Res<Time>, Res<Sim>),
    mut near_state: ResMut<NearPeople>,
    mode: Res<crate::camera::CameraMode>,
    follow: Res<crate::camera::CameraFollow>,
    (overlays, lighting, tools): (Res<Overlays>, Res<Lighting>, Res<crate::tools::ToolState>),
    mut stats: ResMut<RenderStats>,
    mut meshes: ResMut<Assets<Mesh>>,
    (std_mats, mats, mut rig_mats): (Res<Assets<StandardMaterial>>, Res<Materials>, ResMut<Assets<RigMaterial>>),
    (device, mut bones, mut images): (Option<Res<RenderDevice>>, ResMut<BoneFrame>, ResMut<Assets<Image>>),
    camera: Query<&GlobalTransform, With<Camera3d>>,
    (sources, below): (Query<(&Transform, &Visibility), Without<NearProxy>>, Query<(), With<PlatformTag>>),
    mut proxies: Query<(&mut Transform, &mut Visibility, &mut Mesh3d, &mut MeshTag, &mut MeshMaterial3d<RigMaterial>), With<NearProxy>>,
    mut gaits: Query<&mut far_walk::Gait>,
) {
    let _t = crate::frame_stats::span("sync_near_people");
    let st = &mut *near_state;
    st.looks.frame += 1;
    bones.begin();
    let mut candidates = std::mem::take(&mut st.candidates);
    let normal = swap::View::wanted(&overlays, &lighting, swap::Ghost::wanted(&tools)) == swap::View::Normal;
    let Some(device) = device.filter(|_| normal && NearPeople::wanted(people::plain())) else {
        let all: Vec<Entity> = st.lent.keys().copied().collect();
        for src in all {
            take_back(&mut commands, st, src, &mut proxies);
        }
        (stats.people_near, stats.people_near_tris, stats.people_closest) = (0, 0, 0);
        return;
    };
    st.looks.take(&mut meshes, time.delta_secs());
    let mats = materials(st, &device, &mut bones, &mut images, &std_mats, &mats, &mut rig_mats, night_strength(&sim, &lighting));
    let street = mode.street() || follow.target.is_some();
    let band = if street { STREET_BAND } else { NEAR_BAND };
    let band = (band.0 * band_scale(), band.1 * band_scale());
    let band_moved = st.band != Some(band);
    st.band = Some(band);
    let eye = camera.iter().next().map_or(Vec3::ZERO, |t| t.translation());
    let warm = *st.warm.get_or_insert_with(|| warm_up(&mut commands, &mut meshes, &mats[0]));
    for (e, m) in warm.into_iter().zip(&mats[0]) {
        let Ok((mut t, _, _, _, mut mat)) = proxies.get_mut(e) else { continue };
        t.translation = eye;
        if mat.0 != *m {
            mat.0 = m.clone();
        }
    }
    let dt = time.delta_secs().clamp(1e-4, 0.25);
    if !sim.paused {
        st.clock += f64::from(dt);
    }
    // Keep or take back those lent: gone from the candidates, or past the
    // keep.
    let mut by_src: HashMap<Entity, NearCandidate> = HashMap::default();
    for c in &candidates {
        by_src.entry(c.src).or_insert(*c);
    }
    spread_umbrellas(&mut by_src, &candidates, &st.lent, &sources);
    let lent_now: Vec<Entity> = st.lent.keys().copied().collect();
    for src in lent_now {
        let away = sources.get(src).map_or(f32::MAX, |(t, _)| t.translation.distance(eye));
        if !by_src.contains_key(&src) || away > band.1 + KEEP_PAST {
            take_back(&mut commands, st, src, &mut proxies);
        } else if let Some(l) = st.lent.get_mut(&src) {
            l.away = away;
        }
    }
    let spawn = |commands: &mut Commands, mesh: Handle<Mesh>| {
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(mats[0][0].clone()), Transform::IDENTITY, Visibility::Hidden, (NotShadowCaster, far_lod::MoverShadow::Person), (bounds(), NoAutoAabb), MeshTag(0), NearProxy)).id()
    };
    // Lend to the nearest not yet lent, up to the cap; then in place of those
    // who are farther off by some meters (a full stadium has more). Whoever is
    // right before the camera has the closest look on its way before the next
    // ones' first.
    if candidates.iter().any(|c| !st.lent.contains_key(&c.src)) {
        candidates.sort_by_cached_key(|c| sources.get(c.src).map_or(u32::MAX, |(t, _)| (t.translation.distance(eye) * 100.0) as u32));
    }
    let mut farthest: Option<Vec<(f32, Entity)>> = None;
    for (i, c) in candidates.iter().enumerate() {
        let Some(c) = by_src.get(&c.src) else { continue };
        if let Some(l) = st.lent.get(&c.src) {
            if i < CLOSE_CAP && l.away < close_band().1 {
                st.looks.get(&c.key, Level::Closest);
            }
            continue;
        }
        let Ok((t, _)) = sources.get(c.src) else { continue };
        let away = t.translation.distance(eye);
        if away > band.1 + LEND_BEFORE {
            continue;
        }
        if st.lent.len() >= NEAR_CAP {
            let far = farthest.get_or_insert_with(|| {
                let mut v: Vec<(f32, Entity)> = st.lent.iter().map(|(e, l)| (l.away, *e)).collect();
                v.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                v
            });
            let Some(e) = gives_way(far, away) else { break };
            // (A look not made yet is on its way now; the next one's may be
            // there.)
            if st.looks.get(&c.key, Level::Near).is_none() {
                continue;
            }
            far.pop();
            take_back(&mut commands, st, e, &mut proxies);
        }
        let Some((mesh, _)) = st.looks.get(&c.key, Level::Near) else { continue };
        let Some(slot) = st.slots.pop() else { break };
        let near = st.free.pop().unwrap_or_else(|| spawn(&mut commands, mesh));
        commands.entity(near).insert(proxy_range(band, false));
        commands.entity(c.src).try_insert(far_range(band));
        let seed = c.rank ^ 0x5CA1_AB1E;
        // [r45-walk] In step with the far figure.
        let phase = gaits.get(c.src).map_or((seed % 997) as f32 / 997.0, |g| g.phase);
        let act = Act { phase, pace: f32::from(u8::from(c.walking)), ..person::act_of(&c.key, seed) };
        st.lent.insert(c.src, Lent { near, close: None, slot, key: c.key, close_key: None, rig: Box::new(Look::rig_of(&c.key.base, c.key.extras.hood_up)), act, before: None, stature: c.stature, last: None, glow: u8::MAX, below: false, away });
        // (A figure used before may still be marked for a tunnel.)
        commands.entity(near).try_remove::<depth::Shown>();
    }
    // The nearest of them at the closest level.
    let mut close: Vec<(f32, Entity)> = st.lent.iter().filter(|(_, l)| l.away < close_band().1 + if l.close.is_some() { CLOSE_KEEP_PAST } else { CLOSE_LEND_BEFORE }).map(|(e, l)| (l.away, *e)).collect();
    close.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    close.truncate(CLOSE_CAP);
    let close: HashMap<Entity, ()> = close.into_iter().map(|c| (c.1, ())).collect();
    let talk = talkers(&st.lent, &sources);
    // Everyone near on their far figure, and what they do.
    let NearPeople { looks, free, lent, clock, .. } = st;
    let (mut shown, mut closest, mut tris) = (0usize, 0usize, 0usize);
    let mut posing: Vec<(u32, Act, Option<(Act, f32)>, Entity)> = Vec::with_capacity(lent.len());
    for (&src, l) in lent.iter_mut() {
        let Some(c) = by_src.get(&src) else { continue };
        let Ok((t, vis)) = sources.get(src) else { continue };
        // Down on a platform or in a tunnel: seen where the far figure is.
        let is_below = below.contains(src);
        if l.below != is_below {
            l.below = is_below;
            for e in [Some(l.near), l.close].into_iter().flatten() {
                mark_below(&mut commands, e, is_below);
            }
        }
        // A new look (riding now, the rain): its mesh when there is one.
        let Some((mesh, n)) = looks.get(&c.key, Level::Near).map(|m| (Some(m.0), m.1)).or_else(|| looks.get(&l.key, Level::Near).map(|m| (None, m.1))) else { continue };
        if mesh.is_some() && l.key != c.key {
            if (l.key.base, l.key.extras.hood_up) != (c.key.base, c.key.extras.hood_up) {
                l.rig = Box::new(Look::rig_of(&c.key.base, c.key.extras.hood_up));
            }
            l.key = c.key;
        }
        let mesh = mesh.or_else(|| looks.get(&l.key, Level::Near).map(|m| m.0));
        // The closest level: lent, dressed anew or taken back.
        let was = l.close.is_some();
        let want = if close.contains_key(&src) { looks.get(&l.key, Level::Closest) } else { None };
        match (&want, l.close) {
            (Some((m, _)), None) => {
                let e = free.pop().unwrap_or_else(|| spawn(&mut commands, m.clone()));
                commands.entity(e).insert(proxy_range(close_band(), false)).try_remove::<depth::Shown>();
                if l.below {
                    mark_below(&mut commands, e, true);
                }
                l.close = Some(e);
                l.glow = u8::MAX;
            }
            // (Its new look is under way: gone until then, not a stranger's.)
            (None, Some(e)) => {
                if let Ok((_, mut v, ..)) = proxies.get_mut(e) {
                    v.set_if_neq(Visibility::Hidden);
                }
                free.push(e);
                l.close = None;
            }
            _ => {}
        }
        l.close_key = want.as_ref().map(|_| l.key);
        if band_moved || was != l.close.is_some() {
            commands.entity(l.near).insert(proxy_range(band, l.close.is_some()));
            commands.entity(src).try_insert(far_range(band));
        }
        l.stature = c.stature;
        let at = Transform { translation: t.translation, rotation: t.rotation, scale: Vec3::splat(l.stature) };
        for (closest, (e, m)) in [(Some(l.near), mesh), (l.close, want.as_ref().map(|w| w.0.clone()))].into_iter().enumerate() {
            let (Some(e), Some(m)) = (e, m) else { continue };
            // (One spawned this frame has its place from the next.)
            let Ok((mut pt, mut pv, mut pm, mut tag, mut mat)) = proxies.get_mut(e) else { continue };
            pv.set_if_neq(*vis);
            if pm.0 != m {
                pm.0 = m;
            }
            if tag.0 != l.slot {
                tag.0 = l.slot;
            }
            let glow = &mats[usize::from(c.glow).min(2)][closest];
            if mat.0 != *glow {
                mat.0 = glow.clone();
            }
            if *pt != at {
                *pt = at;
            }
        }
        l.glow = c.glow;
        if *vis == Visibility::Hidden {
            l.last = None;
            continue;
        }
        shown += 1;
        tris += if l.away < close_band().0 { want.as_ref().map_or(n, |w| w.1) } else { n };
        closest += usize::from(l.close.is_some());
        if l.last.is_none() {
            bones.fresh.push(l.slot);
        }
        let moved = l.last.map_or(0.0, |p| SVec2::new(at.translation.x - p.x, at.translation.z - p.z).length());
        l.last = Some(at.translation);
        go_on(l, if c.carried || moved > 6.0 { 0.0 } else { moved }, if sim.paused { None } else { Some(dt) }, *clock, talk.contains(&src));
        // [r45-walk] The far figure keeps step, for when it is alone again.
        if let Ok(mut g) = gaits.get_mut(src) {
            g.phase = l.act.phase;
        }
        bones.used = bones.used.max(l.slot as usize + 1);
        posing.push((l.slot, l.act, l.before, src));
    }
    // Their bones, side by side.
    let sp = crate::frame_stats::span("near_bones");
    let lent = &*lent;
    let posed = citizens::par_filter_map(&posing, 24, |(slot, act, before, src)| {
        let rig = &lent.get(src)?.rig;
        let b = match before {
            Some((was, k)) => person::pose::between(rig, was, act, *k),
            None => person::pose::bones(rig, act),
        };
        Some((*slot, people_rig::bone_bytes(&b)))
    });
    for (slot, b) in posed {
        let at = slot as usize * FIGURE_BYTES;
        bones.at[at..at + FIGURE_BYTES].copy_from_slice(&b);
    }
    drop(sp);
    (stats.people_near, stats.people_near_tris, stats.people_closest) = (shown, tris, closest);
    (stats.people_near_lent, stats.people_near_meshes, stats.people_near_built) = (st.lent.len(), st.looks.made.len(), st.looks.built);
}

fn mark_below(commands: &mut Commands, e: Entity, below: bool) {
    if below {
        commands.entity(e).try_insert(depth::below());
    } else {
        commands.entity(e).try_remove::<depth::Shown>();
    }
}

#[allow(clippy::type_complexity)]
fn take_back(commands: &mut Commands, st: &mut NearPeople, src: Entity, proxies: &mut Query<(&mut Transform, &mut Visibility, &mut Mesh3d, &mut MeshTag, &mut MeshMaterial3d<RigMaterial>), With<NearProxy>>) {
    let Some(l) = st.lent.remove(&src) else { return };
    for e in [Some(l.near), l.close].into_iter().flatten() {
        if let Ok((_, mut vis, ..)) = proxies.get_mut(e) {
            vis.set_if_neq(Visibility::Hidden);
        }
        st.free.push(e);
    }
    st.slots.push(l.slot);
    if let Ok(mut e) = commands.get_entity(src) {
        e.try_insert(alone_range());
    }
}

/// The materials: everyone's, and [r18-motion] glowing over their look in the
/// color the far figures have when selected or in the spotlight; each for the
/// near and the closest level.
#[allow(clippy::too_many_arguments)]
fn materials(st: &mut NearPeople, device: &Res<RenderDevice>, bones: &mut BoneFrame, images: &mut Assets<Image>, std_mats: &Assets<StandardMaterial>, mats: &Materials, rig_mats: &mut Assets<RigMaterial>, night: f32) -> [[Handle<RigMaterial>; 2]; 3] {
    let lost = st.mats.is_some() && device.is_changed();
    let buffer = bones.buffer(device, lost);
    if st.mats.is_none() || lost {
        let pictures = st.pictures.get_or_insert_with(|| Pictures::new(images, dds::bc_supported(Some(device))));
        let mut make = |glow: Option<&Handle<StandardMaterial>>| {
            let c = glow.and_then(|h| std_mats.get(h)).map_or(LinearRgba::BLACK, |m| m.base_color.to_linear());
            let k = 1.0 / c.red.max(c.green).max(c.blue).max(0.01);
            let params = Vec4::new(0.0, c.red * k, c.green * k, c.blue * k);
            [Level::Near, Level::Closest].map(|l| rig_mats.add(pictures.material(params, buffer.clone(), l)))
        };
        st.mats = Some([make(None), make(Some(&mats.citizen_selected)), make(Some(&mats.citizen_spotlight))]);
        st.indoors = Some(rig_mats.add(pictures.indoors(buffer.clone())));
        st.night = -1;
    }
    let all = st.mats.clone().unwrap();
    // What gives light of its own shows more of it at night.
    let step = (night * 32.0).round() as i32;
    if st.night != step {
        st.night = step;
        for h in all.iter().flatten() {
            if let Some(mut m) = rig_mats.get_mut(h) {
                m.extension.params.look.x = step as f32 / 32.0;
            }
        }
    }
    all
}

/// Carry on with what someone does: `moved` meters in `dt` seconds. (None:
/// the city stands still, and everyone in mid-step.)
fn go_on(l: &mut Lent, moved: f32, dt: Option<f32>, clock: f64, talking: bool) {
    let was = l.act;
    let still = person::act_of(&l.key, l.act.seed);
    let a = &mut l.act;
    *a = Act { phase: a.phase, pace: a.pace, time: clock as f32, ..still };
    if talking && a.doing == Doing::Up {
        a.doing = Doing::Talk;
    }
    let Some(dt) = dt else {
        if !a.doing.on_foot() {
            a.pace = 0.0;
        }
        l.before = None;
        return;
    };
    match a.doing {
        Doing::Ride => a.phase = (a.phase + (moved / gait::TURN_GOES).min(gait::TURNS_MOST * dt)).fract(),
        d if d.on_foot() => {
            let speed = moved / dt / l.stature.max(0.3);
            let want = ((speed - 0.08) / 1.1).clamp(0.0, 1.0);
            a.pace += (want - a.pace) * (dt * 6.0).min(1.0);
            // The feet hold the ground: a stride is as long as the pose makes
            // it, up to a hurried two a second.
            let stride = person::pose::stride(&l.rig, a.old, a.pace) * l.stature;
            a.phase = (a.phase + (moved / stride.max(0.2)).min(gait::STRIDES_MOST * dt)).fract();
        }
        _ => a.pace = 0.0,
    }
    // Over to something else in a moment, not at once; onto a bench or a
    // bike with the place, which changes at once too.
    if (was.doing != a.doing || was.umbrella != a.umbrella) && was.doing.on_foot() && a.doing.on_foot() {
        l.before = Some((was, 0.0));
    }
    l.before = l.before.map(|(b, k)| (Act { phase: a.phase, pace: a.pace, time: a.time, ..b }, k + dt / CHANGE_S)).filter(|b| b.1 < 1.0 && a.doing.on_foot());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn someone(base: PersonKey) -> Lent {
        let key = NearKey { base, extras: NearExtras::NONE, face: 1 };
        Lent { near: Entity::PLACEHOLDER, close: None, slot: 0, key, close_key: None, rig: Box::new(Look::rig_of(&base, false)), act: person::act_of(&key, 9), before: None, stature: 0.94, last: None, glow: 0, below: false, away: 5.0 }
    }

    /// Whoever's near figure is taken back is drawn at any distance by their
    /// far one: its range is changed, not taken away, and still one that
    /// fades (its look on the graphics card has the fade in it).
    #[test]
    fn a_far_figure_alone_again_is_seen_from_anywhere() {
        type Proxies<'a> = (&'a mut Transform, &'a mut Visibility, &'a mut Mesh3d, &'a mut MeshTag, &'a mut MeshMaterial3d<RigMaterial>);
        let mut w = bevy::ecs::world::World::new();
        let src = w.spawn(far_range(NEAR_BAND)).id();
        let near = w.spawn((Transform::IDENTITY, Visibility::Inherited, Mesh3d::default(), MeshTag(0), MeshMaterial3d::<RigMaterial>::default(), NearProxy)).id();
        let mut st = NearPeople::default();
        st.lent.insert(src, Lent { near, ..someone(PersonKey::default()) });
        let mut s = bevy::ecs::system::SystemState::<(Commands, Query<Proxies, With<NearProxy>>)>::new(&mut w);
        let (mut commands, mut proxies) = s.get_mut(&mut w).unwrap();
        take_back(&mut commands, &mut st, src, &mut proxies);
        s.apply(&mut w);
        assert_eq!(w.get::<Visibility>(near), Some(&Visibility::Hidden));
        let r = w.get::<VisibilityRange>(src).expect("a range changed, not taken away");
        assert!(!r.is_abrupt() && [0.0, 5.0, 36.0, 60.0, 5000.0].iter().all(|d| r.is_visible_at_all(*d)));
    }

    #[test]
    fn the_bands_cross_fade_and_nest() {
        for band in [NEAR_BAND, STREET_BAND] {
            assert!(CLOSE_BAND.1 + CLOSE_KEEP_PAST < band.0 && band.0 < band.1);
            let (p, f) = (proxy_range(band, false), far_range(band));
            assert_eq!(p.end_margin, f.start_margin, "the near one fades out where the far one fades in");
            assert_eq!(proxy_range(CLOSE_BAND, false).end_margin, proxy_range(band, true).start_margin, "and the closest where the near one does");
        }
        assert!(candidate_reach() > STREET_BAND.1 + KEEP_PAST);
    }

    /// With every near figure lent, those of the farthest go to whoever is
    /// nearer by some meters, one after the other.
    #[test]
    fn the_farthest_gives_way() {
        let someone = |i: u32| Entity::from_raw_u32(i).unwrap();
        let mut lent: Vec<(f32, Entity)> = (0..5).map(|i| (20.0 + 8.0 * i as f32, someone(i))).collect();
        let mut gave = Vec::new();
        for away in [6.0, 12.0, 25.0, 31.0] {
            if let Some(e) = gives_way(&lent, away) {
                gave.push(e);
                lent.pop();
            }
        }
        assert_eq!(gave, [4, 3, 2].map(someone), "the last is not farther by enough");
        assert_eq!(gives_way(&[], 1.0), None);
    }

    /// The feet go as far as the ground: over a stretch walked at any pace the
    /// phase turns once for every stride the pose takes.
    #[test]
    fn strides_keep_pace_with_the_ground() {
        for speed in [0.8f32, 1.2, 1.5] {
            let mut l = someone(PersonKey { years: 31, ..PersonKey::default() });
            let dt = 1.0 / 60.0;
            for _ in 0..120 {
                go_on(&mut l, speed * dt, Some(dt), 0.0, false);
            }
            let stride = person::pose::stride(&l.rig, false, l.act.pace) * l.stature;
            let (mut turned, mut last) = (0.0, l.act.phase);
            for _ in 0..600 {
                go_on(&mut l, speed * dt, Some(dt), 0.0, false);
                turned += (l.act.phase - last).rem_euclid(1.0);
                last = l.act.phase;
            }
            assert!((turned * stride - speed * 10.0).abs() < 0.2, "at {speed} m/s: {turned} strides of {stride} m");
            assert!((0.6..2.0).contains(&(turned / 10.0)), "at {speed} m/s: {} strides a second", turned / 10.0);
        }
    }

    /// While the city stands still nobody goes on, or stops in mid-step.
    #[test]
    fn a_still_city_holds_everyone_as_they_are() {
        let mut l = someone(PersonKey { years: 31, ..PersonKey::default() });
        (l.act.pace, l.act.phase) = (1.0, 0.3);
        for _ in 0..30 {
            go_on(&mut l, 0.0, None, 5.0, false);
        }
        assert_eq!((l.act.pace, l.act.phase, l.act.doing), (1.0, 0.3, Doing::Up));
        go_on(&mut l, 0.0, Some(0.1), 5.1, false);
        assert!(l.act.pace < 1.0, "and then they stop if they do not move");
    }

    #[test]
    fn a_change_of_mind_takes_a_moment() {
        let mut l = someone(PersonKey::default());
        go_on(&mut l, 0.0, Some(0.016), 0.0, false);
        assert!(l.before.is_none());
        go_on(&mut l, 0.0, Some(0.016), 0.0, true);
        assert_eq!(l.act.doing, Doing::Talk);
        assert!(l.before.is_some_and(|b| b.0.doing == Doing::Up));
        for _ in 0..40 {
            go_on(&mut l, 0.0, Some(0.016), 0.0, true);
        }
        assert!(l.before.is_none());
    }
}
