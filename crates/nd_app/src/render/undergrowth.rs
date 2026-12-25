//! [r42-look] The forest floor drawn (`nd_procgen::terrain::undergrowth`):
//! the dark litter under dense woods, one flat mesh a forest tile, and near
//! the camera the undergrowth, instances of a few shared clump meshes.
//!
//! `ground::spawn_forest` hangs a [`Floor`] on every forest tile;
//! [`sync_undergrowth`] lays it (litter, and where the clumps stand)
//! once the camera is within [`LITTER_REACH`], on the ground as drawn
//! (`drawn_ground`). [r44-ground] It is laid again when the ground, the ways or
//! the lots under it change ([`Kept::mark`]). While a city grows something
//! changes somewhere with every batch, so the task pool finds that out too, and
//! lays the few floors that did ([`look_over`]), the old one in place until the
//! new one is made. It runs after the forest: a
//! floor laid on a tile the forest takes away in the same frame would outlive
//! it ([`under`] sees to it that none does). The
//! clump instances exist while the camera is within [`reach`] of their
//! [`CELL`], and dissolve toward its edge in the foliage material as the
//! trees' detail cards do (`foliage::Lod::Near`). No shadows cast (they
//! stand in the crowns' shade).

use super::ground::Corridors;
use super::*;
use bevy::mesh::MeshTag;
use nd_procgen::terrain::forest::TreeSpot;
use nd_procgen::terrain::undergrowth::{clump_model, clumps, litter, scrub, Woods, MODELS};
use std::sync::Arc;

/// The clumps come and go by squares this wide.
const CELL: f32 = 60.0;
/// The litter is drawn with the camera within this of its tile: past it the
/// crowns hide the ground.
const LITTER_REACH: f32 = 1500.0;
/// The litter comes in over this many meters from a way's cleared ground.
const EDGE: f32 = 4.0;
/// How far a clump of open-country brush reaches from its middle, meters.
const SPREAD: f32 = 2.6;

/// The floor of one forest tile: its trees, the woods they stand in (with
/// the trees just over the tile's edge), and what was laid from them.
#[derive(Component)]
pub(super) struct Floor {
    plot: Arc<Plot>,
    /// What it was laid on ([`Kept::mark`]).
    laid: Option<u64>,
    litter: Option<Entity>,
    patches: Vec<Patch>,
}

/// Where a floor lies and what grows over it.
struct Plot {
    lo: SVec2,
    size: f32,
    spots: Vec<TreeSpot>,
    woods: Woods,
}

impl Floor {
    /// `near`: the trees of the tiles around it.
    pub(super) fn new<'a>(lo: SVec2, size: f32, spots: &'a [TreeSpot], near: impl Iterator<Item = &'a TreeSpot>) -> Self {
        let m = nd_procgen::terrain::undergrowth::REACH;
        let over = |p: SVec2| p.x > lo.x - m && p.y > lo.y - m && p.x < lo.x + size + m && p.y < lo.y + size + m;
        Floor { plot: Arc::new(Plot { lo, size, spots: spots.to_vec(), woods: Woods::new(spots.iter().chain(near.filter(|s| over(s.p)))) }), laid: None, litter: None, patches: Vec::new() }
    }
}

struct Patch {
    mid: SVec2,
    clumps: Vec<(u8, Transform, u32)>,
    /// The entity its instances hang on while they exist.
    shown: Option<Entity>,
}

/// A clump instance and its triangles (`status.render.forest.undergrowth`).
#[derive(Component)]
pub(super) struct ClumpTag(u32);

/// The shared clump meshes of the palette, and the litter's material.
#[derive(Resource, Default)]
pub(super) struct FloorKit {
    key: Option<u64>,
    models: Vec<(Handle<Mesh>, u32)>,
    litter: Option<Handle<StandardMaterial>>,
    /// Counts the models' changes: every floor is laid again.
    made: u64,
    /// [r44-ground] Each tile's mark on the ground as it is, for the ground
    /// and the obstacles of the first (worked out as the camera comes near).
    marks: (GroundKey, HashMap<Entity, u64>),
    job: Option<(super::cell_jobs::CellJob<Vec<Looked>>, GroundKey)>,
}

/// Changes with whatever any tile's mark may depend on.
type GroundKey = (u64, u64, u64);

/// A tile looked at: its mark on the ground as it is and, if it was laid on
/// another, its floor anew (the litter and the clumps).
struct Looked {
    tile: Entity,
    mark: u64,
    floor: Option<(Option<Mesh>, Vec<Patch>)>,
}

/// What a floor keeps off, by the forest's own rules (`ground::sync_scatter`):
/// the ways' corridors, the railway's and its station bends' among them
/// ([`Corridors`]), what is paved outside the lots, and the lots.
struct Kept {
    ways: Corridors,
    built: Vec<(SVec2, SVec2, Vec<SVec2>)>,
}

impl Kept {
    /// Changes when any of it may have.
    fn key(w: &World) -> (u64, u64) {
        (w.cleared_ground_stamp() ^ (w.roads.rail_bends.len() as u64).rotate_left(40), w.wild_lots_key())
    }

    fn new(w: &World) -> Self {
        let lots = w.wild_free_lots().map(|(_, l)| l.polygon.clone());
        let built = lots.chain(w.cleared_ground()).filter(|p| !p.is_empty()).map(|p| { let (lo, hi) = poly_box(&p); (lo, hi, p) }).collect();
        Kept { ways: Corridors::new(&w.roads, EDGE, terrain_config(w).half_size), built }
    }

    fn near(&self, lo: SVec2, hi: SVec2) -> Vec<&(SVec2, SVec2, Vec<SVec2>)> {
        self.built.iter().filter(|(a, b, _)| a.x < hi.x && a.y < hi.y && b.x > lo.x && b.y > lo.y).collect()
    }

    /// A number for all a floor at `lo` depends on but its trees: the ground
    /// as drawn, the ways and what is built. `made`: the models' count.
    fn mark(&self, w: &World, plot: &Plot, made: u64) -> u64 {
        // (A way's cleared corridor reaches this far over the tile's edge.)
        let m = SVec2::splat(40.0);
        let (lo, hi) = (plot.lo, plot.lo + SVec2::splat(plot.size));
        let mut h = DefaultHasher::new();
        (made, nd_procgen::drawn_ground::current(w).map(|d| d.mark(w, lo - m, hi + m))).hash(&mut h);
        for (_, _, poly) in self.near(lo, hi) {
            poly.iter().for_each(|p| (p.x.to_bits(), p.y.to_bits()).hash(&mut h));
        }
        for (a, b, r) in self.ways.near(lo, hi) {
            [a.x, a.y, b.x, b.y, *r].map(f32::to_bits).hash(&mut h);
        }
        h.finish()
    }

    /// Lay `plot`'s floor.
    fn lay(&self, w: &World, plot: &Plot, flora: nd_procgen::climate::Flora, thick: &dyn Fn(SVec2) -> f32) -> (Option<Mesh>, Vec<Patch>) {
        let near = self.near(plot.lo, plot.lo + SVec2::splat(plot.size));
        let open = |p: SVec2| !near.iter().any(|(a, b, poly)| p.x >= a.x && p.y >= a.y && p.x <= b.x && p.y <= b.y && nd_sim::zoning::point_in_polygon(p, poly));
        let m = litter_mesh(w, plot, flora, &self.ways, &open);
        ((!m.is_empty()).then(|| to_mesh(&m, true)), patches_of(w, plot, flora, &self.ways, thick, &open))
    }
}

/// Go over `tiles` (each with the mark it was laid on), nearest first, and lay
/// the floors that lie on another ground now, up to [`PER_JOB`] of them.
/// None: told to stop.
fn look_over(w: &World, palette: &nd_procgen::Palette, tiles: &[(Entity, Arc<Plot>, Option<u64>)], made: u64, halt: &dyn Fn() -> bool) -> Option<Vec<Looked>> {
    let kept = Kept::new(w);
    let low = nd_procgen::terrain::wild_ground::low_plants(&w.landscape, palette);
    let flat = w.landscape.is_flat();
    let thick = |p: SVec2| if flat { 0.0 } else { low(p) };
    let (mut out, mut laid_now) = (Vec::with_capacity(tiles.len()), 0);
    for (tile, plot, laid) in tiles {
        if halt() {
            return None;
        }
        let mark = kept.mark(w, plot, made);
        let floor = (*laid != Some(mark)).then(|| kept.lay(w, plot, palette.flora, &thick));
        laid_now += usize::from(floor.is_some());
        out.push(Looked { tile: *tile, mark, floor });
        if laid_now == PER_JOB {
            break;
        }
    }
    Some(out)
}

impl FloorKit {
    /// Made again when the palette's greens or its flora change.
    fn sync(&mut self, meshes: &mut Assets<Mesh>, palette: &nd_procgen::Palette) {
        let mut h = DefaultHasher::new();
        format!("{:?}{:?}{:?}{:?}", palette.foliage, palette.foliage_dry, palette.bark, palette.flora).hash(&mut h);
        let key = h.finish();
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        self.made += 1;
        self.models = (0..MODELS)
            .map(|k| {
                let m = clump_model(palette, palette.flora, k);
                (meshes.add(to_mesh(&m, true)), (m.indices.len() / 3) as u32)
            })
            .collect();
    }

    /// Bark mulch's texture over the vertex colors, blended into the ground.
    fn litter(&mut self, materials: &mut Assets<StandardMaterial>, mats: &Materials) -> Handle<StandardMaterial> {
        self.litter
            .get_or_insert_with(|| {
                let base = materials.get(&mats.surface(Surface::Mulch)).cloned().unwrap_or_default();
                materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 1.0, reflectance: 0.05, alpha_mode: AlphaMode::Blend, depth_bias: 40.0, ..base })
            })
            .clone()
    }
}

/// The litter of one tile, off the ways and wherever `open` says no.
fn litter_mesh(w: &World, f: &Plot, flora: nd_procgen::climate::Flora, ways: &Corridors, open: &dyn Fn(SVec2) -> bool) -> MeshData {
    let mut m = litter(&f.woods, flora, f.lo, f.size, &|p| nd_procgen::drawn_ground::height(w, p));
    for (p, c) in m.positions.iter().zip(m.colors.iter_mut()) {
        let q = SVec2::new(p[0], p[2]);
        // (Bare already: nothing to ask.)
        if c[3] > 0.0 {
            c[3] *= if open(q) { smoothstep(0.0, EDGE, ways.room(q)) } else { 0.0 };
        }
    }
    m
}

/// A tile's undergrowth, binned.
fn patches_of(w: &World, f: &Plot, flora: nd_procgen::climate::Flora, ways: &Corridors, thick: &dyn Fn(SVec2) -> f32, open: &dyn Fn(SVec2) -> bool) -> Vec<Patch> {
    let mut cells: std::collections::BTreeMap<(i32, i32), Vec<(u8, Transform, u32)>> = Default::default();
    let ground = |p: SVec2| nd_procgen::drawn_ground::height(w, p);
    // [r43-land] The woods' own plants, and the brush and grass of the open
    // country around them, whole clumps of it clear of the ways; on the map
    // as the trees are (its last tiles reach past the edge, where the ways
    // are not looked up: brush stood on the highway there).
    let half = terrain_config(w).half_size - 20.0;
    let low = scrub(flora, f.lo, f.size, thick).into_iter().filter(|c| c.p.abs().max_element() < half && f.woods.dense(c.p) < 0.3 && ways.room(c.p) > SPREAD);
    for c in clumps(&f.spots, &f.woods, flora).into_iter().chain(low).filter(|c| open(c.p) && ways.room(c.p) > 0.0) {
        // Lying on its slope.
        let e = 1.2;
        let n = Vec3::new(ground(c.p - SVec2::X * e) - ground(c.p + SVec2::X * e), 2.0 * e, ground(c.p - SVec2::Y * e) - ground(c.p + SVec2::Y * e)).normalize_or(Vec3::Y);
        let tf = Transform { translation: Vec3::new(c.p.x, ground(c.p), c.p.y), rotation: Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(c.turn), scale: Vec3::splat(c.scale) };
        let k = c.shade;
        let cell = ((c.p.x / CELL).floor() as i32, (c.p.y / CELL).floor() as i32);
        cells.entry(cell).or_default().push((c.model, tf, super::foliage::tint_tag([k, k, k * 0.96])));
    }
    cells.into_iter().map(|(c, clumps)| Patch { mid: (SVec2::new(c.0 as f32, c.1 as f32) + SVec2::splat(0.5)) * CELL, clumps, shown: None }).collect()
}

/// Stand a patch's clumps up under `tile`: the entity they hang on.
///
/// Their place in the world is written with them (the tile and the patch
/// stand at the origin). Left to the engine's transform propagation it was
/// not worked out when the camera came back to a wood it had left: the
/// clumps were there, all of them at the map's middle, and the wood's floor
/// was bare.
fn stand_up<M: Material>(commands: &mut Commands, tile: Entity, clumps: &[(u8, Transform, u32)], models: &[(Handle<Mesh>, u32)], leaves: &Handle<M>) -> Entity {
    let e = commands.spawn((Transform::IDENTITY, Visibility::Inherited)).id();
    let batch: Vec<_> = clumps
        .iter()
        .map(|(k, tf, tint)| {
            let (mesh, tris) = &models[*k as usize];
            (Mesh3d(mesh.clone()), MeshMaterial3d(leaves.clone()), *tf, GlobalTransform::from(*tf), MeshTag(*tint), ClumpTag(*tris), NotShadowCaster, ChildOf(e))
        })
        .collect();
    commands.spawn_batch(batch);
    under(commands, tile, e);
    e
}

/// Hang `e`, all it holds with it, on `tile`; gone at once where the tile is.
/// (Bevy only drops the link of a child whose parent does not exist: bushes
/// of a tile taken away stood on in the new road, and in the next city.)
fn under(commands: &mut Commands, tile: Entity, e: Entity) {
    commands.queue(move |w: &mut bevy::ecs::world::World| {
        if w.get_entity(tile).is_ok() {
            w.entity_mut(e).insert(ChildOf(tile));
        } else {
            w.despawn(e);
        }
    });
}

/// How far from the camera undergrowth is drawn (as `foliage`'s crossfade
/// measures it), by the graphics tier and the Nature detail setting.
fn reach(tier: look::Quality, nature: NatureDetail) -> f32 {
    match nature {
        NatureDetail::Off => 0.0,
        NatureDetail::Low => 0.6 * (super::foliage::fade_at(tier) + super::foliage::FADE_HALF),
        NatureDetail::Full => super::foliage::fade_at(tier) + super::foliage::FADE_HALF,
    }
}

/// Floors laid by one job (5 ms each).
const PER_JOB: usize = 12;

/// Lay the floors the camera came near; stand up the clumps the camera came near, take down those it left.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_undergrowth(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    lighting: Res<Lighting>,
    fm: Option<Res<super::foliage::FoliageMats>>,
    camera: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>,
    mut kit: ResMut<FloorKit>,
    mut tiles: Query<(Entity, &mut Floor, &mut Visibility)>,
    drawn: Query<(&ClumpTag, &ViewVisibility)>,
    mut stats: ResMut<RenderStats>,
) {
    let _t = crate::frame_stats::span("sync_undergrowth");
    let (Some(fm), Some(cam)) = (fm, camera.iter().next().map(|t| t.translation())) else { return };
    kit.sync(&mut meshes, &assets.palette);
    let up = (cam.y - sim.world.ground_height(SVec2::new(cam.x, cam.z))).max(0.0) * 0.8;
    let far = reach(stats.graphics.tier, lighting.nature);
    let key = Kept::key(&sim.world);
    let now = (nd_procgen::drawn_ground::serial() ^ kit.made.rotate_left(32) ^ sim.generation.rotate_left(48), key.0, key.1);
    if kit.marks.0 != now {
        kit.marks = (now, HashMap::new());
    }
    // Floors laid on the pool: down they go, in place of the old.
    if let Some((mut job, of)) = kit.job.take_if(|j| j.0.finished()) {
        for l in job.take().into_iter().flatten() {
            if of == now {
                kit.marks.1.insert(l.tile, l.mark);
            }
            let (Some((litter, patches)), Ok((_, mut f, _))) = (l.floor, tiles.get_mut(l.tile)) else { continue };
            for old in f.litter.take().into_iter().chain(std::mem::take(&mut f.patches).into_iter().filter_map(|p| p.shown)) {
                commands.entity(old).despawn();
            }
            f.laid = Some(l.mark);
            f.patches = patches;
            f.litter = litter.map(|m| {
                let mat = kit.litter(&mut materials, &mats);
                let sheet = commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat), Transform::IDENTITY, NotShadowCaster)).id();
                under(&mut commands, l.tile, sheet);
                sheet
            });
        }
    }
    if kit.job.is_none() && lighting.nature != NatureDetail::Off {
        // The tiles near the camera not known to lie as they should, nearest
        // first. (Read only: a write marks a tile changed.)
        let away = |f: &Floor| SVec2::new(cam.x, cam.z).distance(f.plot.lo + SVec2::splat(f.plot.size * 0.5)) - f.plot.size * 0.7;
        let mut near: Vec<(f32, Entity, &Floor)> = tiles.iter().map(|(e, f, _)| (away(f), e, f)).filter(|x| x.0 < LITTER_REACH).collect();
        near.retain(|(_, e, f)| f.laid.is_none() || kit.marks.1.get(e) != f.laid.as_ref());
        if !near.is_empty() {
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let look: Vec<_> = near.into_iter().map(|(_, e, f)| (e, f.plot.clone(), f.laid)).collect();
            let (palette, made) = (assets.palette.clone(), kit.made);
            kit.job = Some((super::cell_jobs::CellJob::start(sim.world.lend(), move |w, halt| look_over(w, &palette, &look, made, halt)), now));
        }
    }
    let corner = CELL * std::f32::consts::FRAC_1_SQRT_2;
    for (tile, mut f, mut vis) in &mut tiles {
        let (lo, at) = (f.plot.lo, SVec2::new(cam.x, cam.z));
        let seen = at.distance(at.clamp(lo, lo + SVec2::splat(f.plot.size))).hypot(up) < LITTER_REACH;
        vis.set_if_neq(if seen { Visibility::Inherited } else { Visibility::Hidden });
        // (Read first: a write marks every tile changed.)
        let wanted = |p: &Patch| {
            let d = (SVec2::new(cam.x, cam.z).distance(p.mid) - corner).max(0.0).hypot(up);
            d < if p.shown.is_some() { far + 12.0 } else { far }
        };
        if f.patches.iter().all(|p| wanted(p) == p.shown.is_some()) {
            continue;
        }
        for p in &mut f.patches {
            let want = wanted(p);
            if let Some(e) = p.shown.filter(|_| !want) {
                commands.entity(e).despawn();
                p.shown = None;
            }
            if want && p.shown.is_none() {
                p.shown = Some(stand_up(&mut commands, tile, &p.clumps, &kit.models, &fm.leaves[super::foliage::Lod::Near as usize]));
            }
        }
    }
    let (mut n, mut tris) = (0, 0);
    for (c, seen) in &drawn {
        if seen.get() {
            n += 1;
            tris += c.0 as usize;
        }
    }
    stats.undergrowth = [n, tris];
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_procgen::climate::Flora;
    use nd_procgen::terrain::forest::{Cover, Species};

    /// The clumps stand where they were put from their first frame, whether
    /// or not the engine works their places out: a wood left and come back to
    /// has its undergrowth.
    #[test]
    fn clumps_know_their_place() {
        let mut w = bevy::ecs::world::World::new();
        let tile = w.spawn((Transform::IDENTITY, Visibility::Hidden)).id();
        let at = Transform::from_xyz(1650.0, 12.0, -680.0).with_scale(Vec3::splat(1.2));
        let models = [(Handle::<Mesh>::default(), 90)];
        let e = stand_up(&mut w.commands(), tile, &[(0, at, 7), (0, at, 8)], &models, &Handle::<StandardMaterial>::default());
        w.flush();
        let places: Vec<(GlobalTransform, Entity)> = w.query_filtered::<(&GlobalTransform, &ChildOf), With<ClumpTag>>().iter(&w).map(|(g, c)| (*g, c.parent())).collect();
        assert_eq!(places, vec![(GlobalTransform::from(at), e); 2]);
        w.entity_mut(tile).despawn();
        assert_eq!(w.query::<&ClumpTag>().iter(&w).count(), 0, "gone with its tile");
        // A tile taken away in the same frame leaves nothing standing either.
        stand_up(&mut w.commands(), tile, &[(0, at, 7), (0, at, 8)], &models, &Handle::<StandardMaterial>::default());
        w.flush();
        assert_eq!(w.query::<&ClumpTag>().iter(&w).count(), 0, "undergrowth outlived its tile");
    }

    /// [r43-land] No brush past the map's edge, where nobody knows of the
    /// ways running out.
    #[test]
    fn brush_ends_with_the_map() {
        let w = World::new(nd_sim::WorldConfig::default());
        let half = terrain_config(&w).half_size;
        let lo = SVec2::new(((half - 60.0) / 240.0).floor() * 240.0, 0.0);
        let f = Floor::new(lo, 240.0, &[], std::iter::empty());
        assert!(lo.x + 240.0 > half, "a tile over the edge");
        let grown: Vec<f32> = patches_of(&w, &f.plot, Flora::Leafy, &Kept::new(&w).ways, &|_| 0.8, &|_| true).iter().flat_map(|p| &p.clumps).map(|c| c.1.translation.x).collect();
        assert!(grown.len() > 50 && grown.iter().all(|x| *x < half - 10.0), "{} clumps", grown.len());
    }

    /// [r44-tidy] The open country's brush, whole clumps of it, keeps off the
    /// roads and the railway: it stands 3 m or more from a way's cleared
    /// strip (2 m of margin, then half a clump), and right up to there.
    #[test]
    fn open_country_brush_keeps_off_the_ways() {
        let mut w = World::new(nd_sim::WorldConfig::default());
        w.add_rail_tracks(&[SVec2::new(-300.0, 60.0), SVec2::new(300.0, 60.0)], 2);
        w.add_road(&[SVec2::new(-300.0, 180.0), SVec2::new(300.0, 180.0)], 1, 1);
        let f = Floor::new(SVec2::ZERO, 240.0, &[], std::iter::empty());
        let grown = patches_of(&w, &f.plot, Flora::Leafy, &Kept::new(&w).ways, &|_| 0.8, &|_| true);
        let mut nearest = [f32::MAX; 2];
        for c in grown.iter().flat_map(|p| &p.clumps) {
            let p = SVec2::new(c.1.translation.x, c.1.translation.z);
            for (id, s) in w.roads.alive_segments() {
                let (a, b) = w.roads.segment_points(id);
                let d = nd_sim::roads::project_on_segment(p, a, b).1.distance(p) - s.corridor_half_width();
                nearest[s.is_rail() as usize] = nearest[s.is_rail() as usize].min(d);
            }
        }
        for (way, d) in ["road", "railway"].iter().zip(nearest) {
            assert!(d > 3.0, "brush {d:.2} m from the {way}'s strip");
            assert!(d < 6.0, "none near the {way} ({d:.2} m): no proof");
        }
    }

    /// The floor keeps off the ways as its trees do, the railway among them:
    /// no clump within a way's cleared corridor, no litter on it. (It asked
    /// for the nearest street or path, which never is the railway: ferns
    /// grew on the ballast.)
    #[test]
    fn nothing_grows_on_the_tracks() {
        let mut w = World::new(nd_sim::WorldConfig::default());
        w.add_rail_tracks(&[SVec2::new(-300.0, 60.0), SVec2::new(300.0, 60.0)], 2);
        w.add_road(&[SVec2::new(-300.0, 180.0), SVec2::new(300.0, 180.0)], 1, 1);
        assert!(w.roads.alive_segments().any(|(_, s)| s.is_rail()) && w.roads.alive_segments().any(|(_, s)| !s.is_rail()));
        let clear = Kept::new(&w);
        // A dense wood, planted up to the trees' own line on both.
        let spots: Vec<TreeSpot> = (0..40 * 40)
            .map(|k| SVec2::new((k % 40) as f32 * 6.0, (k / 40) as f32 * 6.0 + 1.0))
            .filter(|p| clear.ways.room(*p) > 0.0)
            .map(|p| TreeSpot { p, y: 0.0, species: Species::Oak, h: 18.0, canopy: 5.0, tint: 0.5, cover: Cover::Forest, burnt: false })
            .collect();
        let f = Floor::new(SVec2::ZERO, 240.0, &spots, std::iter::empty());
        let from_way = |p: SVec2| {
            w.roads.alive_segments().map(|(id, s)| { let (a, b) = w.roads.segment_points(id); nd_sim::roads::project_on_segment(p, a, b).1.distance(p) - s.corridor_half_width() }).fold(f32::MAX, f32::min)
        };
        let grown: Vec<SVec2> = patches_of(&w, &f.plot, Flora::Leafy, &clear.ways, &|_| 0.5, &|_| true).iter().flat_map(|p| &p.clumps).map(|c| SVec2::new(c.1.translation.x, c.1.translation.z)).collect();
        assert!(grown.len() > 1500, "{} clumps", grown.len());
        assert!(grown.iter().all(|p| from_way(*p) > nd_sim::vegetation::ROAD_MARGIN - 0.01), "{:?}", grown.iter().find(|p| from_way(**p) < nd_sim::vegetation::ROAD_MARGIN));
        assert!(grown.iter().any(|p| from_way(*p) < 6.0), "right up to it");
        let m = litter_mesh(&w, &f.plot, Flora::Leafy, &clear.ways, &|_| true);
        let (mut on, mut off) = (0.0f32, 0.0f32);
        for (p, c) in m.positions.iter().zip(&m.colors) {
            let d = from_way(SVec2::new(p[0], p[2]));
            if d < nd_sim::vegetation::ROAD_MARGIN { on = on.max(c[3]) } else if d > 8.0 { off = off.max(c[3]) }
        }
        assert!(on == 0.0 && off > 0.6, "{on} on the ways, {off} in the wood");
    }

    /// [r44-ground] A street laid elsewhere, or ground regraded there, leaves
    /// a floor be; one through it does not. A look at them all says so for
    /// each, and lays that one alone.
    #[test]
    fn a_floor_is_laid_again_only_for_what_is_near_it() {
        let mut w = World::new(nd_sim::WorldConfig::default());
        let drawn = nd_procgen::drawn_ground::TestGround::of(&w);
        let palette = nd_procgen::Palette::default();
        let tile = |x: f32| (Entity::PLACEHOLDER, Floor::new(SVec2::new(x, 0.0), 240.0, &[], std::iter::empty()).plot, None);
        let mut tiles = [tile(-480.0), tile(240.0)];
        // Which are laid anew on the ground as it is.
        let mut look = |w: &World| {
            let seen = look_over(w, &palette, &tiles, 1, &|| false).unwrap();
            assert_eq!(seen.len(), tiles.len());
            tiles.iter_mut().zip(&seen).for_each(|(t, s)| t.2 = Some(s.mark));
            seen.iter().map(|s| s.floor.is_some()).collect::<Vec<_>>()
        };
        assert_eq!(look(&w), [true, true], "none was laid yet");
        assert_eq!(look(&w), [false, false], "nothing changed");
        w.add_road(&[SVec2::new(280.0, 100.0), SVec2::new(420.0, 110.0)], 1, 1);
        drawn.again(&w);
        assert_eq!(look(&w), [false, true], "a street through the second, 600 m from the first");
        // A camera jump's many tiles, a job's worth at a time.
        let many: Vec<_> = (0..PER_JOB + 3).map(|_| tile(-480.0)).collect();
        assert_eq!(look_over(&w, &palette, &many, 1, &|| false).unwrap().len(), PER_JOB);
    }
}
