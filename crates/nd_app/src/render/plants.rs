//! [r46-trees] The plants of the live city, near and far: the open land's,
//! the gardens', the streets', the parks'.
//!
//! Whoever draws something with plants on it (a forest tile, a building
//! chunk's layer, a square of streets, a park, the vacant lots of a chunk)
//! gives them here as instances of a few models (`nd_procgen::tree_models`),
//! and gets one entity back, their [`Grove`]. [`grow`] sets a new grove on
//! the land and makes one mesh of its far plants, a card each
//! (`far_trees`); it is there at every distance, and so are its shadows.
//! Near the camera [`come_and_go`] puts the plants up whole, as instances of
//! the models' own meshes (`tree_book`), square by square ([`Stand`]). Which
//! of the two a plant shows is one test, the same in both shaders
//! (`far_trees::reach`).
//!
//! So a chunk drawn again (a parking lot filling up, a site a tenth further on)
//! costs its plants nothing: a list of instances is made, and where it is the
//! list of before, the grove stays as it is ([`replant`]).

use super::far_lod::{DetailShadow, LeafDetail};
use super::far_trees::{cards, over_at, stretch_of, tag_of, tagged, FarTreeMat};
use super::foliage::{tint_tag, FoliageMaterial, FoliageMats, Lod};
use super::mesh_util::par_slices;
use super::tree_book::TreeBook;
use super::*;
use bevy::camera::visibility::{NoAutoAabb, NoFrustumCulling};
use bevy::ecs::bundle::NoBundleEffect;
use bevy::mesh::MeshTag;
use nd_procgen::leaf_outline::CORNERS;
use nd_procgen::tree_models::{Instance, ModelKey};
use std::ops::Range;

/// Plants come and go by squares this wide, meters.
const SQUARE: f32 = 64.0;
/// A square whose plants are out keeps them for this much farther (no coming
/// and going at the edge).
const SLACK: f32 = 20.0;

/// Whose plants they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Of {
    /// The open land's: the ones Nature detail (Settings, Graphics) takes away.
    Land,
    /// The buildings': see-through when they are (`swap`).
    Buildings,
    Streets,
    /// The parks' and vacant lots', drawn over level ground and laid on the
    /// land here, as their meshes are (`lift`).
    Lots,
    /// [r46-parks] Those of a park on the ground all its lots share, set on
    /// that with the rest of its drawing.
    Parks,
}

/// The plants of one thing drawn.
#[derive(Component)]
pub(super) struct Grove {
    of: Of,
    /// By size and square ([`Stand`]).
    plants: Vec<Instance>,
    /// Their models, each once.
    models: Vec<ModelKey>,
    stands: Vec<Stand>,
    /// The book's palette they were grown from ([`TreeBook::opened`]; 0: not
    /// yet).
    grown: u32,
}

/// The plants of a grove that are put up and taken down together.
struct Stand {
    plants: Range<usize>,
    /// The box their feet are in.
    lo: Vec3,
    hi: Vec3,
    /// How far from the camera the last of them is wholly over to its
    /// pictures (at 1080 lines).
    reach: f32,
    /// What they hang on while they are out.
    out: Option<Entity>,
    /// The model of one or more of them was not made yet when they were put up.
    short: bool,
}

/// A part of a near plant, and its triangles.
#[derive(Component)]
pub(super) struct Part(u32);

impl Stand {
    /// `plants`, which are a grove's from number `first` on.
    fn new(plants: &[Instance], first: usize) -> Self {
        let (lo, hi) = plants.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p.at), hi.max(p.at)));
        let reach = plants.iter().map(|p| over_at(tag_of(p))).fold(0.0, f32::max);
        Stand { plants: first..first + plants.len(), lo, hi, reach, out: None, short: false }
    }

    /// Whether they are to be out for a camera at `eye`.
    fn wanted(&self, eye: Vec3, stretch: f32) -> bool {
        eye.distance(eye.clamp(self.lo, self.hi)) < self.reach * stretch + if self.out.is_some() { SLACK } else { 0.0 }
    }

    fn take_down(&mut self, commands: &mut Commands) {
        if let Some(e) = self.out.take() {
            commands.entity(e).despawn();
        }
    }
}

impl Grove {
    /// Set the plants down where they stand (`lie`: the land's height, for
    /// those over level ground), and sort them into stands.
    fn settle(&mut self, lie: Option<&dyn Fn(SVec2) -> f32>) {
        if let Some(lie) = lie {
            self.plants.iter_mut().for_each(|p| p.at.y += lie(SVec2::new(p.at.x, p.at.z)));
        }
        // (The small ones, which go over early, apart from the large.)
        let square = |p: &Instance| (over_at(tag_of(p)) > 150.0, (p.at.x / SQUARE).floor() as i32, (p.at.z / SQUARE).floor() as i32);
        self.plants.sort_by_cached_key(square);
        let mut first = 0;
        for s in self.plants.chunk_by(|a, b| square(a) == square(b)) {
            self.stands.push(Stand::new(s, first));
            first += s.len();
        }
        let mut seen = HashSet::new();
        self.models = self.plants.iter().map(|p| p.key).filter(|k| seen.insert(*k)).collect();
    }
}

/// A grove for an entity of its own.
pub(super) fn grove(plants: Vec<Instance>, of: Of) -> impl Bundle {
    (Grove { of, plants, models: Vec::new(), stands: Vec::new(), grown: 0 }, Transform::IDENTITY, Visibility::Hidden)
}

/// Plant what a drawing gave (None: nothing).
pub(super) fn plant(commands: &mut Commands, plants: Vec<Instance>, of: Of) -> Option<Entity> {
    if plants.is_empty() {
        return None;
    }
    let mut e = commands.spawn(grove(plants, of));
    if of == Of::Buildings {
        e.insert(BuildingTag);
    }
    Some(e.id())
}

/// The grove of a drawing that is made again and again.
pub(super) struct Planted {
    pub grove: Entity,
    /// Its plants, as a number.
    hash: u64,
}

/// Plant what a drawing gave in place of what it gave before (`was`), which
/// stays if it is the same.
pub(super) fn replant(commands: &mut Commands, was: Option<Planted>, plants: Vec<Instance>, of: Of) -> Option<Planted> {
    let hash = plants.iter().fold(plants.len() as u64, |h, p| p.hashed(h));
    if let Some(was) = was {
        if was.hash == hash {
            return Some(was);
        }
        commands.entity(was.grove).despawn();
    }
    plant(commands, plants, of).map(|grove| Planted { grove, hash })
}

/// Grow the groves planted this frame: set on the land and sorted, their
/// models given places in the book, their far plants' cards made.
pub(super) fn grow(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, sim: Res<Sim>, assets: Res<GameAssets>, mut book: ResMut<TreeBook>, mat: Res<FarTreeMat>, mut groves: Query<(Entity, &mut Grove)>) {
    let _t = crate::frame_stats::span("grow_plants");
    if assets.palette_changed || book.opened == 0 {
        book.open(&assets.palette);
    }
    // One of another palette's models is grown again once whoever drew it had
    // a chance to plant it anew, and kept it (its plants are the same).
    let settled = !assets.palette_changed && !super::first_build::active();
    let mut new: Vec<_> = groves.iter_mut().filter(|(_, g)| g.grown == 0 || settled && g.grown != book.opened).map(|(e, g)| (e, g, None)).collect();
    if new.is_empty() {
        return;
    }
    let w = &sim.world;
    let lie = |p: SVec2| super::lift::lie_height(w, p);
    par_slices(&mut new, 8, |(_, g, _)| {
        if g.grown == 0 {
            let laid = g.of == Of::Lots && w.relief;
            g.settle(laid.then_some(&lie as &dyn Fn(SVec2) -> f32));
        }
    });
    for (_, g, _) in &new {
        g.models.iter().for_each(|k| book.place(*k));
    }
    let b = &*book;
    par_slices(&mut new, 8, |(_, g, made)| *made = (!g.plants.is_empty()).then(|| cards(b, &g.plants)));
    for (e, mut g, made) in new {
        g.grown = b.opened;
        g.stands.iter_mut().for_each(|s| s.take_down(&mut commands));
        if let Some((mesh, room)) = made {
            commands.entity(e).insert((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat.0.clone()), room, NoAutoAabb));
        }
    }
}

/// Put up the plants the camera came near, take down those it left, hide what
/// is not to be seen; count what is drawn.
#[allow(clippy::too_many_arguments)]
pub(super) fn come_and_go(
    mut commands: Commands,
    camera: Query<(&Transform, &Projection, &Camera), With<crate::camera::OrbitCamera>>,
    lighting: Res<Lighting>,
    fm: Option<Res<FoliageMats>>,
    book: Res<TreeBook>,
    mut groves: Query<(Entity, &mut Grove, &mut Visibility, &ViewVisibility)>,
    parts: Query<(&Part, &ViewVisibility)>,
    mut stats: ResMut<RenderStats>,
) {
    let _t = crate::frame_stats::span("plants");
    let (Some((at, projection, camera)), Some(fm)) = (camera.iter().next(), fm) else { return };
    let (eye, stretch) = (at.translation, stretch_of(projection, camera, lighting.nature));
    let made = |plants: &[Instance]| plants.iter().all(|p| book.near(p.key).is_some());
    let mut count = PlantCount::default();
    for (e, mut g, mut vis, seen) in &mut groves {
        let shown = g.grown == book.opened && !(g.of == Of::Land && lighting.nature == NatureDetail::Off);
        vis.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        count.groves += 1;
        count.plants += g.plants.len();
        if seen.get() {
            count.drawn += 1;
            count.triangles += g.plants.len() * (CORNERS - 2);
        }
        let Grove { of, plants, stands, .. } = &mut *g;
        for s in stands {
            let want = shown && s.wanted(eye, stretch);
            if !want || s.short && made(&plants[s.plants.clone()]) {
                s.take_down(&mut commands);
            }
            if want && s.out.is_none() {
                let stand = commands.spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(e))).id();
                let these = &plants[s.plants.clone()];
                if *of == Of::Buildings {
                    put_up(&mut commands, stand, these, &book, &fm, *of, BuildingTag);
                } else {
                    put_up(&mut commands, stand, these, &book, &fm, *of, ());
                }
                (s.out, s.short) = (Some(stand), !made(these));
            }
            count.near += if s.out.is_some() { s.plants.len() } else { 0 };
        }
    }
    for (p, seen) in &parts {
        if seen.get() {
            count.drawn += 1;
            count.triangles += p.0 as usize;
        }
    }
    stats.plants = count;
}

/// What `status.render.plants` tells: groves, the plants in them, those out
/// near the camera, and the meshes and triangles drawn last frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlantCount {
    pub groves: usize,
    pub plants: usize,
    pub near: usize,
    pub drawn: usize,
    pub triangles: usize,
}

/// Put `plants` up under `stand`, each as its model's leaves, bark and body
/// (`tag`: for every part), drawn once on the graphics card for all its
/// instances.
fn put_up<B: Bundle<Effect: NoBundleEffect> + Clone>(commands: &mut Commands, stand: Entity, plants: &[Instance], book: &TreeBook, fm: &FoliageMats, of: Of, tag: B) {
    let (mut large, mut small) = (Vec::with_capacity(plants.len() * 2), Vec::new());
    for p in plants {
        let Some(m) = book.near(p.key) else { continue };
        let tf = Transform { translation: p.at, rotation: Quat::from_rotation_y(p.turn), scale: p.scale };
        // (Only leaves are tinted.)
        let (leaf, plain) = (tag_of(p), tagged(tint_tag([1.0; 3]), p.height()));
        // (Their place in the world is written with them, as the
        // undergrowth's: `undergrowth::stand_up`.)
        let part = |(mesh, tris): &(Handle<Mesh>, u32), mat: &Handle<FoliageMaterial>, t: u32| (Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), tf, GlobalTransform::from(tf), MeshTag(t), Part(*tris), ChildOf(stand), tag.clone());
        large.extend(m.leaves.as_ref().map(|h| part(h, &fm.leaves[Lod::Whole as usize], leaf)));
        large.extend(m.bark.as_ref().map(|h| part(h, &fm.bark[Lod::Whole as usize], plain)));
        large.extend(m.body.as_ref().map(|h| part(h, &fm.body, plain)));
        small.extend(m.small.as_ref().map(|h| (part(h, &fm.leaves[Lod::Whole as usize], leaf), NotShadowCaster, DetailShadow(p.at), LeafDetail)));
    }
    commands.spawn_batch(large);
    // [r36-trees] The small cards cast shadows near the camera only
    // (`far_lod::detail_shadows`), and in a wood none: the large ones and the
    // crowns' middles cast its (leafy) shadow, most of it on other crowns, and
    // every card is drawn again into each shadow cascade.
    if of == Of::Land {
        commands.spawn_batch(small.into_iter().map(|(part, none, ..)| (part, none)));
    } else {
        commands.spawn_batch(small);
    }
}

/// One of a kind of thing that plants are drawn with ([`keep_samples`]).
#[derive(Component)]
pub(super) struct Sample(usize);

/// Keep one of every kind of thing plants are drawn with (leaves, bark, a
/// cactus's body, a far plant's card) in every view at all times, a thousand
/// kilometers down, where nothing of it is seen. A shader is built when
/// something that wears it first comes into view, which the loading card waits
/// for (`load_card`); the near plants came out when the camera first went down
/// among them, long after a load, and stood there as flat blue shapes until
/// theirs was built.
pub(super) fn keep_samples(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, book: Res<TreeBook>, fm: Option<Res<FoliageMats>>, far: Option<Res<FarTreeMat>>, have: Query<&Sample>) {
    let (Some(fm), Some(far)) = (fm, far) else { return };
    let missing = |k: usize| have.iter().all(|s| s.0 != k);
    let down = |k: usize| (Sample(k), Transform::from_xyz(0.0, -1.0e6, 0.0), NoFrustumCulling);
    let near = [&fm.leaves[Lod::Whole as usize], &fm.bark[Lod::Whole as usize], &fm.body];
    for (k, mat) in near.into_iter().enumerate().filter(|(k, _)| missing(*k)) {
        if let Some((mesh, _)) = book.made().find_map(|m| [&m.leaves, &m.bark, &m.body][k].as_ref()) {
            commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), down(k)));
        }
    }
    if missing(near.len()) {
        let one = Instance::grown(nd_procgen::trees::Species::Bush, Vec3::ZERO, 1.0, 1.0, false, [1.0; 3]);
        commands.spawn((Mesh3d(meshes.add(cards(&book, &[one]).0)), MeshMaterial3d(far.0.clone()), down(near.len())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_procgen::trees::Species;

    /// Plants of every size over a few squares, on both sides of zero.
    fn some() -> Vec<Instance> {
        let kinds = [(Species::Oak, 19.0, 5.0), (Species::Hedge, 1.1, 0.4), (Species::Conifer, 9.0, 1.8), (Species::Bush, 0.8, 0.6)];
        let place = |k: usize| Vec3::new((k as f32 * 37.0).rem_euclid(230.0) - 70.0, (k % 5) as f32, (k as f32 * 61.0).rem_euclid(190.0) - 95.0);
        (0..120).map(|k| (place(k), kinds[k % 4])).map(|(at, (sp, h, r))| Instance::grown(sp, at, h, r, false, [0.3, 0.5, 0.2])).collect()
    }

    fn settled(lie: Option<&dyn Fn(SVec2) -> f32>) -> Grove {
        let mut g = Grove { of: Of::Lots, plants: some(), models: Vec::new(), stands: Vec::new(), grown: 0 };
        g.settle(lie);
        g
    }

    /// Every plant is in one square, and inside its box; those over level
    /// ground are laid on the land.
    #[test]
    fn every_plant_is_in_one_square() {
        let g = settled(Some(&|p: SVec2| 40.0 + 0.1 * p.x));
        assert_eq!(g.plants.len(), 120);
        let mut next = 0;
        for s in &g.stands {
            assert_eq!(s.plants.start, next);
            next = s.plants.end;
            assert!(s.hi.x - s.lo.x < SQUARE && s.hi.z - s.lo.z < SQUARE);
            for p in &g.plants[s.plants.clone()] {
                assert!(p.at.clamp(s.lo, s.hi) == p.at);
                let ground = p.at.y - 40.0 - 0.1 * p.at.x;
                assert!((-0.01..4.01).contains(&ground), "{ground}");
            }
        }
        assert_eq!(next, 120, "all of them");
        let all: HashSet<ModelKey> = g.plants.iter().map(|p| p.key).collect();
        assert_eq!((g.models.len(), g.models.iter().copied().collect::<HashSet<_>>()), (all.len(), all));
    }

    /// A plant is out wherever it is not wholly over to its pictures
    /// (`foliage`'s `gone_over`): none is missing from both.
    #[test]
    fn a_plant_is_out_short_of_its_hand_over() {
        let g = settled(None);
        let mut out = 0;
        for k in 0..400 {
            let a = k as f32 * 2.4;
            let eye = Vec3::new(a.cos() * k as f32 * 1.5, (k % 7) as f32 * 50.0, a.sin() * k as f32 * 1.5);
            for (s, stretch) in g.stands.iter().flat_map(|s| [(s, 1.0), (s, 1.4)]) {
                let short = |p: &Instance| p.at.distance(eye) < nd_procgen::tree_pictures::reach(p.height()) * stretch;
                assert!(!g.plants[s.plants.clone()].iter().any(short) || s.wanted(eye, stretch), "{eye}");
                out += s.wanted(eye, stretch) as usize;
            }
        }
        assert!((400..g.stands.len() * 700).contains(&out), "not always, not never: {out}");
    }

    /// From the first model on there is one of each kind of part in every view,
    /// and one card, and never a second.
    #[test]
    fn one_of_every_part_is_always_in_view() {
        let mut w = bevy::ecs::world::World::new();
        w.init_resource::<Assets<Mesh>>();
        w.insert_resource(FoliageMats::for_test());
        w.insert_resource(FarTreeMat(Handle::default()));
        w.insert_resource(TreeBook::default());
        let mut each_frame = Schedule::default();
        each_frame.add_systems(keep_samples);
        let mut kinds = |w: &mut bevy::ecs::world::World| {
            each_frame.run(w);
            each_frame.run(w);
            let mut k: Vec<usize> = w.query_filtered::<&Sample, With<NoFrustumCulling>>().iter(w).map(|s| s.0).collect();
            k.sort_unstable();
            k
        };
        assert_eq!(kinds(&mut w), [3], "the card");
        w.resource_mut::<TreeBook>().make_up(some()[0].key);
        assert_eq!(kinds(&mut w), [0, 1, 3], "and what the first model has: leaves and bark");
    }

    /// A drawing made again with the same plants keeps its grove, near plants
    /// and all; with others it gets another, and nothing of the old stays.
    #[test]
    fn a_drawing_made_again_keeps_its_plants() {
        let mut w = bevy::ecs::world::World::new();
        let first = replant(&mut w.commands(), None, some(), Of::Buildings).expect("plants");
        w.flush();
        let grove = first.grove;
        assert!(w.get::<BuildingTag>(grove).is_some(), "see-through with the buildings");
        let stand = w.spawn((Transform::IDENTITY, ChildOf(grove))).id();
        let mut book = TreeBook::default();
        some().iter().for_each(|p| book.make_up(p.key));
        let fm = FoliageMats::for_test();
        put_up(&mut w.commands(), stand, &some(), &book, &fm, Of::Buildings, BuildingTag);
        w.flush();
        assert_eq!(w.query::<&Part>().iter(&w).count(), 240, "leaves and bark");
        let again = replant(&mut w.commands(), Some(first), some(), Of::Buildings).expect("plants");
        w.flush();
        assert_eq!(again.grove, grove, "the same plants stay as they are");
        assert_eq!(w.query::<&Part>().iter(&w).count(), 240);
        let mut fewer = some();
        fewer.pop();
        let other = replant(&mut w.commands(), Some(again), fewer, Of::Buildings).expect("plants");
        w.flush();
        assert!(other.grove != grove && w.get_entity(grove).is_err());
        assert_eq!(w.query::<&Part>().iter(&w).count(), 0, "gone with their grove");
        assert!(replant(&mut w.commands(), Some(other), Vec::new(), Of::Buildings).is_none());
        w.flush();
        assert_eq!(w.query::<&Grove>().iter(&w).count(), 0, "a drawing without plants has no grove");
    }
}
