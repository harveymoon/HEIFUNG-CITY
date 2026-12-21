//! [r42-look] The forest floor drawn (`nd_procgen::terrain::undergrowth`):
//! the dark litter under dense woods, one flat mesh a forest tile, and near
//! the camera the undergrowth, instances of a few shared clump meshes.
//!
//! `ground::spawn_forest` gives every forest tile a [`Floor`] beside its
//! trees; [`sync_undergrowth`] lays it (litter, and where the clumps stand)
//! once the camera is within [`LITTER_REACH`], on the ground as drawn
//! (`drawn_ground`, so after the landscape; again when that changes). The
//! clump instances exist while the camera is within [`reach`] of their
//! [`CELL`], and dissolve toward its edge in the foliage material as the
//! trees' detail cards do (`foliage::Lod::Near`). No shadows cast (they
//! stand in the crowns' shade).

use super::*;
use bevy::mesh::MeshTag;
use nd_procgen::terrain::forest::TreeSpot;
use nd_procgen::terrain::undergrowth::{clump_model, clumps, litter, Woods, MODELS};

/// The clumps come and go by squares this wide.
const CELL: f32 = 60.0;
/// The litter is drawn with the camera within this of its tile: past it the
/// crowns hide the ground.
pub(super) const LITTER_REACH: f32 = 1500.0;

/// The floor of one forest tile: its trees, the woods they stand in (with
/// the trees just over the tile's edge), and what was laid from them.
#[derive(Component)]
pub(super) struct Floor {
    lo: SVec2,
    size: f32,
    spots: Vec<TreeSpot>,
    woods: Woods,
    /// The drawn ground it was laid on (`drawn_ground::serial`).
    laid: Option<u64>,
    litter: Option<Entity>,
    patches: Vec<Patch>,
}

impl Floor {
    /// `near`: the trees of the tiles round it.
    pub(super) fn new<'a>(lo: SVec2, size: f32, spots: &'a [TreeSpot], near: impl Iterator<Item = &'a TreeSpot>) -> Self {
        let m = nd_procgen::terrain::undergrowth::REACH;
        let over = |p: SVec2| p.x > lo.x - m && p.y > lo.y - m && p.x < lo.x + size + m && p.y < lo.y + size + m;
        Floor { lo, size, spots: spots.to_vec(), woods: Woods::new(spots.iter().chain(near.filter(|s| over(s.p)))), laid: None, litter: None, patches: Vec::new() }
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

/// Meters from `p` to the edge of the nearest street or path.
fn off_ways(w: &World, p: SVec2) -> f32 {
    w.roads.nearest_on_network(p).map_or(f32::MAX, |(id, _, r)| r.distance(p) - w.roads.segment(id).half_width())
}

/// The litter of one tile, off the ways and wherever `open` says no.
fn litter_mesh(w: &World, f: &Floor, flora: nd_procgen::climate::Flora, open: &dyn Fn(SVec2) -> bool) -> MeshData {
    let mut m = litter(&f.woods, flora, f.lo, f.size, &|p| nd_procgen::drawn_ground::height(w, p));
    for (p, c) in m.positions.iter().zip(m.colors.iter_mut()) {
        let q = SVec2::new(p[0], p[2]);
        c[3] *= if open(q) { smoothstep(1.0, 5.0, off_ways(w, q)) } else { 0.0 };
    }
    m
}

/// A tile's undergrowth, binned.
fn patches_of(w: &World, f: &Floor, flora: nd_procgen::climate::Flora, open: &dyn Fn(SVec2) -> bool) -> Vec<Patch> {
    let mut cells: std::collections::BTreeMap<(i32, i32), Vec<(u8, Transform, u32)>> = Default::default();
    let ground = |p: SVec2| nd_procgen::drawn_ground::height(w, p);
    for c in clumps(&f.spots, &f.woods, flora).into_iter().filter(|c| open(c.p) && off_ways(w, c.p) > 2.0) {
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

/// How far from the camera undergrowth is drawn (as `foliage`'s crossfade
/// measures it), by the graphics tier and the Nature detail setting.
fn reach(tier: look::Quality, nature: NatureDetail) -> f32 {
    match nature {
        NatureDetail::Off => 0.0,
        NatureDetail::Low => 0.6 * (super::foliage::fade_at(tier) + super::foliage::FADE_HALF),
        NatureDetail::Full => super::foliage::fade_at(tier) + super::foliage::FADE_HALF,
    }
}

/// Main-thread time a frame may spend laying floors before the rest wait
/// (at least one is laid).
const BUDGET: std::time::Duration = std::time::Duration::from_millis(3);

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
    mut tiles: Query<(Entity, &mut Floor)>,
    drawn: Query<(&ClumpTag, &ViewVisibility)>,
    mut stats: ResMut<RenderStats>,
) {
    let _t = crate::frame_stats::span("sync_undergrowth");
    let (Some(fm), Some(cam)) = (fm, camera.iter().next().map(|t| t.translation())) else { return };
    let old = kit.key;
    kit.sync(&mut meshes, &assets.palette);
    let fresh = old != kit.key;
    let up = (cam.y - sim.world.ground_height(SVec2::new(cam.x, cam.z))).max(0.0) * 0.8;
    let far = reach(stats.graphics.tier, lighting.nature);
    let w = &sim.world;
    let serial = nd_procgen::drawn_ground::serial();
    // The tiles to lay, nearest first (all in one read: a write marks a tile
    // changed).
    let mut todo: Vec<(f32, Entity)> = tiles
        .iter()
        .filter(|(_, f)| fresh || f.laid != Some(serial))
        .map(|(e, f)| (SVec2::new(cam.x, cam.z).distance(f.lo + SVec2::splat(f.size * 0.5)) - f.size * 0.7, e))
        .filter(|(d, _)| *d < LITTER_REACH && lighting.nature != NatureDetail::Off)
        .collect();
    if !todo.is_empty() {
        todo.sort_by(|a, b| a.0.total_cmp(&b.0));
        let t0 = std::time::Instant::now();
        let lots: Vec<(SVec2, SVec2, &[SVec2])> = w.wild_free_lots().map(|(_, l)| { let (lo, hi) = poly_box(&l.polygon); (lo, hi, l.polygon.as_slice()) }).collect();
        for (_, e) in todo {
            let Ok((_, mut f)) = tiles.get_mut(e) else { continue };
            for old in f.litter.take().into_iter().chain(std::mem::take(&mut f.patches).into_iter().filter_map(|p| p.shown)) {
                commands.entity(old).despawn();
            }
            f.laid = Some(serial);
            let (lo, hi) = (f.lo, f.lo + SVec2::splat(f.size));
            let near: Vec<&(SVec2, SVec2, &[SVec2])> = lots.iter().filter(|(a, b, _)| a.x < hi.x && a.y < hi.y && b.x > lo.x && b.y > lo.y).collect();
            let open = |p: SVec2| !near.iter().any(|(a, b, poly)| p.x >= a.x && p.y >= a.y && p.x <= b.x && p.y <= b.y && nd_sim::zoning::point_in_polygon(p, poly));
            let m = litter_mesh(w, &f, assets.palette.flora, &open);
            if !m.is_empty() {
                let mat = kit.litter(&mut materials, &mats);
                f.litter = Some(commands.spawn((Mesh3d(meshes.add(to_mesh(&m, true))), MeshMaterial3d(mat), Transform::IDENTITY, NotShadowCaster, ChildOf(e))).id());
            }
            f.patches = patches_of(w, &f, assets.palette.flora, &open);
            if t0.elapsed() > BUDGET {
                break;
            }
        }
    }
    let corner = CELL * std::f32::consts::FRAC_1_SQRT_2;
    for (tile, mut f) in &mut tiles {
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
                let e = commands.spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(tile))).id();
                let batch: Vec<_> = p
                    .clumps
                    .iter()
                    .map(|(k, tf, tint)| {
                        let (mesh, tris) = &kit.models[*k as usize];
                        (Mesh3d(mesh.clone()), MeshMaterial3d(fm.leaves[super::foliage::Lod::Near as usize].clone()), *tf, MeshTag(*tint), ClumpTag(*tris), NotShadowCaster, ChildOf(e))
                    })
                    .collect();
                commands.spawn_batch(batch);
                p.shown = Some(e);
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
