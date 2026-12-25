//! [r45-people] People drawn one by one outside the crowd of citizens:
//! visitors, those a building or an event has about it whom the sim does not
//! know by name (`nd_procgen::people::StandIn`: a game's fans and teams,
//! swimmers, bathers, wreckers), and those the sim has inside something while
//! they are out at work (a crew at a fire, a cook at an open truck).
//!
//! Whoever knows where one is owns them: an entity with a [`Someone`], placed
//! by its `Transform` (the feet, the turn, the size) like anything that moves.
//! [`sync_stand_ins`] draws them all: the far figure within
//! [`Someone::reach`], and among the near figures' candidates close to the
//! camera (`near_people`), as a citizen is. So nobody drawn is ever another
//! kind of figure.
//!
//! They have a cache of looks to themselves: a rush hour with more looks than
//! the citizens' holds (`people::MESH_CAP`) must not leave a fire without its
//! crew.

use super::*;
use bevy::mesh::MeshTag;
use far_walk::{Gait, Wardrobe};
use nd_procgen::people::{seat_lift, FigureCache, PersonKey, StandIn};
use nd_procgen::people_near::{face_of, near_extras, NearKey};
use nd_procgen::person::gait::Walker;

/// Looks kept at most, and built in a frame.
const LOOKS: usize = 512;
const BUILT_PER_FRAME: usize = 24;
/// Drawn this far from the eye: a figure is under a pixel or two past it.
pub(super) const REACH: f32 = 650.0;
/// Who is near and who is out of reach is looked at again when the eye moved
/// this far, somebody changed, or this many seconds passed (they walk).
const LOOK_AGAIN_M: f32 = 6.0;
const LOOK_AGAIN_S: f32 = 0.5;

/// Someone, as whoever knows them has them now.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) struct Someone {
    pub key: PersonKey,
    pub stature: f32,
    /// Theirs alone: the face, how they stand and look about.
    pub seed: u64,
    /// On their way: how a figure first seen is found, in mid-step.
    pub walking: bool,
    /// Not to be seen now (aboard, indoors).
    pub hidden: bool,
    /// [r46-boats] What they stand on takes them along (a deck): they go
    /// with it and take no step.
    pub carried: bool,
    pub reach: f32,
}

impl Someone {
    pub fn new(key: PersonKey, stature: f32, seed: u64) -> Self {
        Someone { key, stature, seed, walking: false, hidden: false, carried: false, reach: REACH }
    }

    /// Their feet at `at`, facing `yaw` (radians from +X toward +Z), on a
    /// seat of its real height if they sit on one.
    pub fn stand(&self, at: Vec3, yaw: f32) -> Transform {
        Transform { translation: at + Vec3::Y * seat_lift(&self.key, self.stature), rotation: Quat::from_rotation_y(-yaw), scale: Vec3::splat(self.stature) }
    }
}

impl From<&StandIn> for Someone {
    fn from(s: &StandIn) -> Self {
        Someone::new(s.key, s.stature, s.seed)
    }
}

/// What an entity needs to be drawn as them.
pub(super) fn bundle(who: Someone, at: Transform) -> impl Bundle {
    (who, at, Visibility::Hidden, NotShadowCaster, super::far_lod::MoverShadow::Person)
}

/// A stand-in where its building has it.
pub(super) fn standing(s: &StandIn) -> impl Bundle {
    let who = Someone::from(s);
    bundle(who, who.stand(s.at, s.yaw))
}

/// Make `pool` just these people as they stand now, `extra` on each entity
/// spawned for it.
pub(super) fn keep<B: Bundle, F: bevy::ecs::query::QueryFilter>(commands: &mut Commands, pool: &mut Vec<Entity>, q: &mut Query<(&mut Someone, &mut Transform), F>, people: &[(Someone, Transform)], extra: impl Fn() -> B) {
    while pool.len() > people.len() {
        if let Some(e) = pool.pop() {
            commands.entity(e).despawn();
        }
    }
    for (i, (who, at)) in people.iter().enumerate() {
        match pool.get(i) {
            Some(&e) => {
                if let Ok((mut s, mut t)) = q.get_mut(e) {
                    s.set_if_neq(*who);
                    t.set_if_neq(*at);
                }
            }
            None => pool.push(commands.spawn((bundle(*who, *at), extra())).id()),
        }
    }
}

#[derive(Resource)]
pub(super) struct StandIns {
    figures: FigureCache<Handle<Mesh>>,
    /// Those the near figures may be for, nearest first when last looked at.
    close: Vec<Entity>,
    from: Vec3,
    age: f32,
    /// Umbrellas were up.
    rain: bool,
    /// Somebody is still without the figure of their look.
    behind: bool,
}

impl Default for StandIns {
    fn default() -> Self {
        StandIns { figures: FigureCache::new(LOOKS), close: Vec::new(), from: Vec3::MAX, age: 0.0, rain: false, behind: false }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn sync_stand_ins(
    mut commands: Commands,
    (sim, lighting, time): (Res<Sim>, Res<Lighting>, Res<Time>),
    mut st: ResMut<StandIns>,
    (mut people, mut near): (ResMut<people::PeopleRender>, ResMut<near_people::NearPeople>),
    (mut meshes, mats, mut wardrobe): (ResMut<Assets<Mesh>>, Res<Materials>, Wardrobe),
    camera: Query<&GlobalTransform, With<Camera3d>>,
    changed: Query<(), Changed<Someone>>,
    mut gone: RemovedComponents<Someone>,
    mut q: Query<(Entity, &Someone, &Transform, &mut Visibility, Option<(&mut Mesh3d, &mut Gait)>)>,
) {
    let _t = crate::frame_stats::span("sync_stand_ins");
    let st = &mut *st;
    let eye = camera.iter().next().map_or(Vec3::ZERO, |t| t.translation());
    st.age += time.delta_secs();
    let left = gone.read().count() > 0;
    let rain = climate::umbrella_weather(&sim.world, &lighting);
    if left || st.behind || st.rain != rain || st.age > LOOK_AGAIN_S || st.from.distance(eye) > LOOK_AGAIN_M || !changed.is_empty() {
        (st.from, st.age, st.rain) = (eye, 0.0, rain);
        st.figures.begin_frame();
        let mut out: Vec<(f32, Entity, PersonKey)> = Vec::new();
        for (e, s, t, mut vis, _) in &mut q {
            let away = t.translation.distance(eye);
            if s.hidden || away > s.reach || people::plain() {
                vis.set_if_neq(Visibility::Hidden);
            } else {
                out.push((away, e, s.key));
            }
        }
        out.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let reach = near_people::candidate_reach() + LOOK_AGAIN_M;
        st.close = out.iter().take_while(|x| x.0 < reach).map(|x| x.1).collect();
        // The figures there are not yet, those of the nearest first, side by
        // side; the rest wait for the frames after.
        let mut seen = HashSet::new();
        let looks: Vec<PersonKey> = out.iter().map(|x| x.2).filter(|k| seen.insert(*k)).collect();
        let mut missing = st.figures.claim(&looks);
        st.behind = missing.len() > BUILT_PER_FRAME;
        missing.truncate(BUILT_PER_FRAME);
        let mut built: HashMap<PersonKey, Mesh> = citizens::par_filter_map(&missing, 4, |k| Some((*k, people::figure(k)))).into_iter().collect();
        let worn = people.worn(&mats, &mut wardrobe);
        for (_, e, key) in out {
            let Ok((_, s, _, mut vis, mesh)) = q.get_mut(e) else { continue };
            if st.behind && !built.contains_key(&key) && !st.figures.contains(&key) {
                if mesh.is_none() {
                    vis.set_if_neq(Visibility::Hidden);
                }
                continue;
            }
            // (More looks than there is room for: one of the same cut lent.)
            let Some(figure) = st.figures.get_or_build(key, |k| meshes.add(built.remove(k).unwrap_or_else(|| people::figure(k)))) else {
                vis.set_if_neq(Visibility::Hidden);
                continue;
            };
            vis.set_if_neq(Visibility::Inherited);
            let goes = (Walker::of(&key).map(|w| w.under(rain && near_extras(&key, s.seed, key.drawn_years(), true).umbrella)), s.walking);
            match mesh {
                Some((mut m, mut gait)) => {
                    if m.0 != figure {
                        m.0 = figure;
                    }
                    (gait.walker, gait.walking) = goes;
                }
                None => {
                    let gait = Gait::new(s.seed as u32).going(goes.0, goes.1);
                    commands.entity(e).try_insert((Mesh3d(figure), MeshMaterial3d(worn.own.clone()), gait, MeshTag(0)));
                }
            }
        }
    }
    if !near_people::NearPeople::wanted(people::plain()) {
        return;
    }
    let reach = near_people::candidate_reach();
    for e in &st.close {
        let Ok((_, s, t, vis, _)) = q.get(*e) else { continue };
        if s.hidden || *vis == Visibility::Hidden || t.translation.distance(eye) > reach {
            continue;
        }
        let years = s.key.drawn_years();
        near.candidates.push(near_people::NearCandidate { src: *e, rank: nd_procgen::hash::hash2(s.seed, 0x756D_6272) as u32, key: NearKey { base: s.key, extras: near_extras(&s.key, s.seed, years, rain), face: face_of(s.seed) }, stature: s.stature, glow: 0, walking: s.walking, carried: s.carried });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use far_walk::FarPeopleMaterial;
    use nd_procgen::people::{Duty, Stance, BENCH_SEAT};
    use nd_sim::Tier;

    fn app() -> App {
        let mut app = App::new();
        app.insert_resource(Sim::new());
        app.init_resource::<Lighting>().init_resource::<Time>().init_resource::<StandIns>().init_resource::<people::PeopleRender>().init_resource::<near_people::NearPeople>();
        app.init_resource::<Assets<Mesh>>().init_resource::<Assets<StandardMaterial>>().init_resource::<Assets<FarPeopleMaterial>>().init_resource::<Assets<bevy::render::storage::ShaderBuffer>>();
        app.insert_resource(Materials::for_test(default(), default()));
        app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 1.7, 0.0)));
        app.add_systems(Update, sync_stand_ins);
        app
    }

    fn fan(seed: u64, x: f32) -> StandIn {
        StandIn::new(seed, 30, Tier::Mid, Vec3::new(x, 0.0, 0.0), 0.0).as_(Duty::HomeFan, Stance::Up)
    }

    /// Everyone within reach is drawn as a figure of the people's, and those
    /// close by may have a near one; nobody past it.
    #[test]
    fn everyone_in_reach_has_a_figure() {
        let mut app = app();
        let e: Vec<Entity> = [5.0f32, 40.0, 300.0, 900.0].iter().enumerate().map(|(i, x)| app.world_mut().spawn(standing(&fan(i as u64 + 1, *x))).id()).collect();
        app.update();
        let w = app.world();
        for (i, e) in e.iter().enumerate() {
            let drawn = w.get::<Visibility>(*e) == Some(&Visibility::Inherited) && w.get::<Mesh3d>(*e).is_some();
            assert_eq!(drawn, i < 3, "{i}");
        }
        assert_eq!(w.resource::<near_people::NearPeople>().candidates.iter().map(|c| c.src).collect::<Vec<_>>(), e[..2]);
        assert!(w.get::<MeshMaterial3d<FarPeopleMaterial>>(e[0]).is_some());
        // [r45-walk] On their feet, and not on their way.
        assert!(w.get::<Gait>(e[0]).is_some_and(|g| g.walker.is_some() && !g.walking));
    }

    /// More looks than are built in a frame: the nearest first, and everyone a
    /// few frames later.
    #[test]
    fn a_stadium_full_fills_up_from_the_nearest() {
        let mut app = app();
        let e: Vec<Entity> = (0..60).map(|i| app.world_mut().spawn(standing(&fan(i * 7 + 3, 10.0 + i as f32))).id()).collect();
        let drawn = |app: &App| e.iter().filter(|e| app.world().get::<Visibility>(**e) == Some(&Visibility::Inherited)).count();
        app.update();
        let first = drawn(&app);
        assert!((BUILT_PER_FRAME..e.len()).contains(&first), "{first}");
        assert!(app.world().get::<Mesh3d>(e[0]).is_some());
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(drawn(&app), e.len());
    }

    /// Someone small sits as high as the bench is, whatever their size.
    #[test]
    fn a_child_sits_on_the_bench_not_in_it() {
        let child = StandIn::new(4, 7, Tier::Mid, Vec3::ZERO, 0.0).as_(Duty::Own, Stance::Bench);
        let t = Someone::from(&child).stand(Vec3::ZERO, 0.0);
        assert!((t.translation.y + BENCH_SEAT * child.stature - BENCH_SEAT).abs() < 1e-5);
    }

    /// A pool is just the people asked for, moved and not made anew.
    #[test]
    fn a_pool_follows_its_people() {
        #[derive(Resource, Default)]
        struct Want(Vec<(Someone, Transform)>);
        #[derive(Resource, Default)]
        struct Pool(Vec<Entity>);
        let mut app = App::new();
        app.init_resource::<Want>().init_resource::<Pool>();
        app.add_systems(Update, |mut commands: Commands, want: Res<Want>, mut pool: ResMut<Pool>, mut q: Query<(&mut Someone, &mut Transform)>| keep(&mut commands, &mut pool.0, &mut q, &want.0, || ()));
        let of = |seed: u64, x: f32| {
            let s = Someone::from(&fan(seed, x));
            (s, s.stand(Vec3::new(x, 0.0, 0.0), 0.0))
        };
        app.world_mut().resource_mut::<Want>().0 = vec![of(1, 0.0), of(2, 1.0)];
        app.update();
        let first = app.world().resource::<Pool>().0.clone();
        app.world_mut().resource_mut::<Want>().0 = vec![of(1, 4.0)];
        app.update();
        assert_eq!(app.world().resource::<Pool>().0, first[..1]);
        assert!(app.world().get::<Someone>(first[1]).is_none());
        assert_eq!(app.world().get::<Transform>(first[0]).map(|t| t.translation.x), Some(4.0));
    }
}
