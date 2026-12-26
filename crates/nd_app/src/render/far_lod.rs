//! [r21-lod] Distance detail for building chunks: a simplified far version
//! of the settled buildings, merged over [`CELL_CHUNKS`]² chunks, swapped
//! in by distance with Bevy's dithered crossfade.
//!
//! - **Far mesh.** Each settled layer's base mesh without the triangles
//!   that are below a pixel from afar: anything smaller than
//!   [`MIN_AREA`] (trim, rails, rooftop gear, edges of small boxes) and the
//!   window frames behind a pane (a Matte decal just behind a Glass, Glow
//!   or boarded pane, which shows only as a 12 cm rim). Walls, roofs, panes,
//!   beds and lawns (small triangles; thinned they go bare) and every glow
//!   (lit windows, signs) stay, so the city keeps its look by day and by
//!   night. The detail layers (Mid, Near, Close) have their own ranges and
//!   are never part of it; the trees are not in these meshes (`plants`).
//! - **Merged.** The far meshes of a cell's chunks are one mesh per surface
//!   (a 512 m cell instead of sixteen chunks),
//!   merged on the async pool when a chunk in it changes.
//! - **Switched.** A settled chunk's base meshes are placed at their cell's
//!   centre; near and far meshes of a cell carry abrupt `VisibilityRange`s
//!   meeting at the same distance from that same point, so exactly one of
//!   them is drawn. The switch is [`SWITCH_OUT`] going out and
//!   [`SWITCH_IN`] coming back ([`switch_cells`] moves both ranges when a
//!   cell flips), so a camera resting at the edge never flickers. What
//!   changes is below a pixel there (the nearest building of a 512 m cell
//!   is ~540 m off). A dithered crossfade was tried first: its shader
//!   variants (discard in the prepass and opaque pass, for every building
//!   material) cost ~30 s of 100+ ms frames compiling after the first load
//!   and gave the GPU nothing back. A live layer (sites, car parks, which
//!   change too often to merge) has its own far meshes, switched with its
//!   cell. The glow keeps one mesh at every distance.
//! - **Shadows.** The detail layers stop casting shadows past
//!   [`detail_shadow_reach`] (by the graphics tier), a plant's small leaf
//!   cards past [`leaf_shadow_reach`]; far cells cast from the simplified
//!   mesh.
//!
//! `ND_FAR_LOD=0` turns it off (every chunk drawn as before).

use super::*;
use bevy::tasks::{block_on, Task};
use std::sync::Arc;

/// Chunks per far cell side.
pub(super) const CELL_CHUNKS: i32 = 4;
/// The switch, metres from the camera to the cell's centre: to far going
/// out past `SWITCH_OUT`, back to near coming in past `SWITCH_IN`. A
/// 512 m cell's nearest building is then at least ~500 m off.
pub(super) const SWITCH_OUT: f32 = 900.0;
pub(super) const SWITCH_IN: f32 = 860.0;
/// Triangles smaller than this (m²) are left out of the far mesh.
pub(super) const MIN_AREA: f32 = 0.2;
/// Far cells merged at once on the pool.
const MAX_JOBS: usize = 3;

/// `ND_FAR_LOD=0` draws every chunk at full detail at every distance.
pub(super) fn far_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ND_FAR_LOD").map_or(true, |v| v != "0"))
}

pub(super) type CellKey = (i32, i32);

pub(super) fn cell_of(c: ChunkKey) -> CellKey {
    (c.0.div_euclid(CELL_CHUNKS), c.1.div_euclid(CELL_CHUNKS))
}

/// The point both the near and far meshes of a cell are measured from.
pub(super) fn cell_centre(k: CellKey) -> Vec3 {
    let s = CHUNK * CELL_CHUNKS as f32;
    Vec3::new((k.0 as f32 + 0.5) * s, 0.0, (k.1 as f32 + 0.5) * s)
}

/// The range of a cell's near (`far` false) or far meshes while the
/// switch is at `at` metres: abrupt (no dither), meeting there.
pub(super) fn range(far: bool, at: f32) -> VisibilityRange {
    if far {
        VisibilityRange { start_margin: at..at, end_margin: 1.0e7..1.0e7, use_aabb: false }
    } else {
        VisibilityRange { start_margin: 0.0..0.0, end_margin: at..at, use_aabb: false }
    }
}

/// Where a cell switches now: a cell showing far comes back at
/// `SWITCH_IN`, one showing near goes far at `SWITCH_OUT`.
fn switch_at(showing_far: bool) -> f32 {
    if showing_far { SWITCH_IN } else { SWITCH_OUT }
}

/// A mesh of a far cell: its near (a settled chunk's base) or far side.
#[derive(Component, Clone, Copy)]
pub(super) struct LodCell {
    pub cell: CellKey,
    pub far: bool,
}

/// [`apply_weathering`](super::weathering) spawns the drawn twin of a
/// weathered mesh: it gets these marks too.
pub(super) fn copy_marks(t: &mut EntityCommands, (tris, cell, shadow): (Option<&DrawnTris>, Option<&LodCell>, Option<&DetailShadow>)) {
    if let Some(x) = tris {
        t.insert(*x);
    }
    if let Some(x) = cell {
        t.insert(*x);
    }
    if let Some(x) = shadow {
        t.insert(x.clone());
    }
}

/// A building mesh's triangles, for the drawn-triangle count.
#[derive(Component, Clone, Copy)]
pub(super) struct DrawnTris(pub u32);

/// A detail layer mesh and the centre its shadow distance is measured from.
#[derive(Component, Clone)]
pub(super) struct DetailShadow(pub Vec3);

/// [r43-light] How far from the camera a building's detail layers (balconies,
/// sills, rooftop units) cast shadows: on High as far as they are drawn (the
/// mid band's 700 m: at the city camera, 450 m, every balcony and roof unit
/// throws one); 280 m on the tiers whose shadow map is too coarse for them.
pub(super) fn detail_shadow_reach(tier: super::look::Quality) -> f32 {
    match tier {
        super::look::Quality::High => nd_procgen::DetailBand::Mid.range() + 60.0,
        _ => 280.0,
    }
}

/// [r36-trees] (fix 2) A [`DetailShadow`] of a plant's small leaf cards,
/// which has a reach of its own ([`leaf_shadow_reach`]).
#[derive(Component, Clone, Copy)]
pub(super) struct LeafDetail;

/// [r36-trees] (fix 2) How far from the camera a plant's small leaf cards
/// cast shadows, by tier: High 150 m, Medium 90 m, Low none. (Its large ones
/// and the crown's middle do wherever it stands, so it always has a leafy
/// shadow; far away its picture casts the whole of it.) Every card is
/// alpha-tested in every shadow cascade, the most expensive part of the
/// leaves' shadows.
pub(super) fn leaf_shadow_reach(tier: super::look::Quality) -> f32 {
    match tier {
        super::look::Quality::High => 150.0,
        super::look::Quality::Medium => 90.0,
        super::look::Quality::Low => 0.0,
    }
}

/// [r43-light] What moves or stands about and casts a sun shadow near the
/// camera: a vehicle's body, a person. Spawned `NotShadowCaster`;
/// [`mover_shadows`] lifts that within [`mover_shadow_reach`].
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum MoverShadow {
    Vehicle,
    Person,
}

/// How far from the camera vehicles and people cast shadows, by tier. High:
/// every car the city camera (450 m) sees has its shadow under it, people
/// while a figure is more than a few pixels tall. On Low only the vehicles
/// beside you: a car stands on its shadow, and its roof keeps the sun out of
/// the cabin.
pub(super) fn mover_shadow_reach(tier: super::look::Quality, m: MoverShadow) -> f32 {
    use super::look::Quality;
    match (tier, m) {
        (Quality::High, MoverShadow::Vehicle) => 700.0,
        (Quality::High, MoverShadow::Person) => 160.0,
        (Quality::Medium, MoverShadow::Vehicle) => 250.0,
        (Quality::Medium, MoverShadow::Person) => 70.0,
        (Quality::Low, MoverShadow::Vehicle) => 45.0,
        (Quality::Low, MoverShadow::Person) => 0.0,
    }
}

/// A chunk's far mesh: per surface, world positions.
pub(super) type FarParts = Arc<FarChunk>;

#[derive(Default)]
pub(super) struct FarChunk {
    parts: Vec<(Surface, MeshData)>,
    /// [r45-polish] Its lit signs ([`signs_of`]).
    pub signs: Vec<Sign>,
}

/// Lit signs that hang together: where, how many square meters of them, and
/// their color, its strongest part 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Sign {
    pub at: Vec3,
    pub area: f32,
    pub color: Vec3,
}

impl std::ops::Deref for FarChunk {
    type Target = Vec<(Surface, MeshData)>;
    fn deref(&self) -> &Self::Target {
        &self.parts
    }
}

impl From<Vec<(Surface, MeshData)>> for FarChunk {
    fn from(parts: Vec<(Surface, MeshData)>) -> Self {
        FarChunk { parts, signs: Vec::new() }
    }
}

impl FarChunk {
    pub(super) fn of(geo: &Geometry) -> Self {
        FarChunk { parts: simplify(geo).0, signs: signs_of(geo) }
    }
}

/// [r45-polish] The lit signs of a layer, run together over a few meters.
/// Full colors only: a lamp or a lit window is white or amber, and there is
/// one in every street.
fn signs_of(geo: &Geometry) -> Vec<Sign> {
    let mut cells: std::collections::BTreeMap<(i32, i32, i32), Sign> = Default::default();
    for (_, m) in geo.iter().filter(|p| p.0.is_glow()) {
        for t in m.indices.chunks_exact(3) {
            let i = t[0] as usize;
            // (`lights::tag_windows`: 0 and up is a window, -3 a room lit
            // only after dark.)
            let code = m.uvs.get(i).map_or(-1.0, |u| u[0]);
            let c = m.colors[i];
            let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
            if code >= 0.0 || code == -3.0 || hi < 0.4 || hi - lo < 0.6 * hi {
                continue;
            }
            let [a, b, d] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            let area = (b - a).cross(d - a).length() * 0.5;
            let mid = (a + b + d) / 3.0;
            let e = cells.entry(cell3(mid / 3.0)).or_default();
            *e = Sign { at: e.at + mid * area, area: e.area + area, color: e.color + Vec3::new(c[0], c[1], c[2]) * (area / hi) };
        }
    }
    cells.into_values().filter(|e| e.area > 1e-3).map(|e| Sign { at: e.at / e.area, area: e.area, color: e.color / e.color.max_element().max(1e-6) }).collect()
}

/// The panes (Glass, Glow, boarded Wood) of a geometry, by 2 m cell of
/// their triangles' centroids, for finding the frames behind them.
struct Panes {
    cells: HashMap<(i32, i32, i32), Vec<(Vec3, Vec3)>>,
}

const PANE_CELL: f32 = 2.0;

fn cell3(p: Vec3) -> (i32, i32, i32) {
    ((p.x / PANE_CELL).floor() as i32, (p.y / PANE_CELL).floor() as i32, (p.z / PANE_CELL).floor() as i32)
}

impl Panes {
    fn of(geo: &Geometry) -> Self {
        let mut cells: HashMap<(i32, i32, i32), Vec<(Vec3, Vec3)>> = HashMap::new();
        for (s, m) in geo.iter() {
            if !matches!(s.base(), Surface::Glass | Surface::Glow | Surface::Wood) {
                continue;
            }
            for t in m.indices.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                let n = (b - a).cross(c - a);
                let len = n.length();
                if len < 1e-6 {
                    continue;
                }
                let n = n / len;
                if n.y.abs() > 0.3 {
                    continue;
                }
                let mid = (a + b + c) / 3.0;
                cells.entry(cell3(mid)).or_default().push((mid, n));
            }
        }
        Panes { cells }
    }

    /// Whether triangle `abc` (unit normal `n`) is a window frame: a wall
    /// decal with a pane just in front of it, inside it.
    fn behind_pane(&self, a: Vec3, b: Vec3, c: Vec3, n: Vec3) -> bool {
        if n.y.abs() > 0.3 || self.cells.is_empty() {
            return false;
        }
        let lo = cell3(a.min(b).min(c) - Vec3::splat(0.1));
        let hi = cell3(a.max(b).max(c) + Vec3::splat(0.1));
        if (hi.0 - lo.0) * (hi.1 - lo.1) * (hi.2 - lo.2) > 64 {
            return false;
        }
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                for z in lo.2..=hi.2 {
                    let Some(v) = self.cells.get(&(x, y, z)) else { continue };
                    for &(p, pn) in v {
                        let d = (p - a).dot(n);
                        if pn.dot(n) > 0.98 && (0.003..0.08).contains(&d) && inside(p - n * d, a, b, c) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

/// Whether `p` (in the triangle's plane) is inside triangle `abc`.
fn inside(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> bool {
    let n = (b - a).cross(c - a);
    let s1 = (b - a).cross(p - a).dot(n);
    let s2 = (c - b).cross(p - b).dot(n);
    let s3 = (a - c).cross(p - c).dot(n);
    s1 >= 0.0 && s2 >= 0.0 && s3 >= 0.0
}

/// Why a triangle stayed out of the far mesh (for the probe).
#[derive(Default, Debug, Clone, Copy)]
pub(super) struct FarCount {
    pub kept: usize,
    pub small: usize,
    pub frames: usize,
}

/// The far version of a layer's base mesh (glow left out: it stays in the
/// layer's own glow mesh at every distance).
pub(super) fn simplify(geo: &Geometry) -> (Vec<(Surface, MeshData)>, FarCount) {
    let panes = Panes::of(geo);
    let mut out = Vec::new();
    let mut count = FarCount::default();
    for (s, m) in geo.iter() {
        if s.is_glow() {
            continue;
        }
        let frames_here = s.base() == Surface::Matte;
        // Beds and lawns are made of small leaves: thinned, they would go
        // bare and paler from afar. Kept whole.
        let min_area = if matches!(s.base(), Surface::Foliage | Surface::Lawn) { 0.0 } else { MIN_AREA };
        let mut far = MeshData::default();
        let mut remap = vec![u32::MAX; m.positions.len()];
        let has_aux = !m.aux.is_empty();
        let aux = if has_aux { m.aux_full() } else { Vec::new() };
        let tangents = m.tangents.len() == m.positions.len();
        for t in m.indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            let cr = (b - a).cross(c - a);
            let len = cr.length();
            if len * 0.5 < min_area {
                count.small += 1;
                continue;
            }
            if frames_here && panes.behind_pane(a, b, c, cr / len) {
                count.frames += 1;
                continue;
            }
            count.kept += 1;
            for &i in t {
                let i = i as usize;
                if remap[i] == u32::MAX {
                    remap[i] = far.positions.len() as u32;
                    far.positions.push(m.positions[i]);
                    far.normals.push(m.normals[i]);
                    far.colors.push(m.colors.get(i).copied().unwrap_or([1.0; 4]));
                    far.uvs.push(m.uvs.get(i).copied().unwrap_or([0.0; 2]));
                    if tangents {
                        far.tangents.push(m.tangents[i]);
                    }
                    if has_aux {
                        far.aux.push(aux[i]);
                    }
                }
                far.indices.push(remap[i]);
            }
        }
        if !far.indices.is_empty() {
            out.push((s, far));
        }
    }
    (out, count)
}

/// Move a mesh of surface `s` by `-at` (a chunk's base mesh placed at its
/// cell's center, a detail layer about its own middle). [r36-trees] (fix 3)
/// Leaves and bark drawn into a mesh (a garden's bushes; the city's trees
/// are instances) carry their plant's world x, z in the second UV set, which
/// the foliage shader puts through the mesh's transform (`plant_of`): it
/// moves with the positions, or the plant stands a cell away from its own
/// leaves (its wind, autumn and distance taken from the wrong place).
pub(super) fn offset(s: Surface, m: &mut MeshData, at: Vec3) {
    for p in m.positions.iter_mut() {
        p[0] -= at.x;
        p[1] -= at.y;
        p[2] -= at.z;
    }
    if matches!(s, Surface::Leaves | Surface::Bark) && !m.aux.is_empty() {
        m.aux = m.aux_full();
        for a in m.aux.iter_mut() {
            a[0] -= at.x;
            a[1] -= at.z;
        }
    }
}

/// One far cell's merged meshes (local to its centre) and their triangles.
type Merged = Vec<(Surface, Mesh, usize)>;

/// Merge a cell's chunks' far meshes, surface by surface.
fn merge(parts: &[FarParts], at: Vec3) -> Merged {
    let mut by: Vec<MeshData> = (0..Surface::ALL.len()).map(|_| MeshData::default()).collect();
    let mut tangents_ok = vec![true; Surface::ALL.len()];
    for p in parts {
        for (s, m) in p.iter() {
            let k = s.index();
            tangents_ok[k] &= m.tangents.len() == m.positions.len();
            by[k].append(m);
        }
    }
    let mut out = Vec::new();
    for (k, mut m) in by.into_iter().enumerate() {
        if m.indices.is_empty() {
            continue;
        }
        if !tangents_ok[k] {
            m.tangents.clear();
        }
        offset(Surface::ALL[k], &mut m, at);
        let tris = m.indices.len() / 3;
        out.push((Surface::ALL[k], to_mesh(&m, true), tris));
    }
    out
}

#[derive(Default)]
struct Cell {
    entities: Vec<Entity>,
    triangles: usize,
    dirty: bool,
}

/// Far cells and the far mesh of every settled chunk.
#[derive(Default)]
pub(super) struct FarCells {
    chunks: HashMap<ChunkKey, FarParts>,
    cells: HashMap<CellKey, Cell>,
    jobs: HashMap<CellKey, Task<Merged>>,
    /// The cells showing their far side now (the rest show near).
    showing_far: HashSet<CellKey>,
    /// Live layers drawn with a far side of their own.
    live: HashSet<ChunkKey>,
    /// [r45-cars] Counts the changes to `chunks`.
    version: u64,
}

impl FarCells {
    /// The range a new near or far mesh of cell `k` takes now.
    pub(super) fn range_for(&self, k: CellKey, far: bool) -> VisibilityRange {
        range(far, switch_at(self.showing_far.contains(&k)))
    }

    /// [r45-cars] The settled houses of the chunks that touch the box from
    /// `lo` to `hi`, and a number that changes when any chunk's do.
    pub(super) fn parts_between(&self, lo: SVec2, hi: SVec2) -> Vec<FarParts> {
        let (a, b) = (chunk_of(lo), chunk_of(hi));
        (a.0..=b.0).flat_map(|x| (a.1..=b.1).map(move |z| (x, z))).filter_map(|k| self.chunks.get(&k).cloned()).collect()
    }

    pub(super) fn version(&self) -> u64 {
        self.version
    }

    /// A settled chunk drawn again: its far mesh (None or empty: nothing).
    pub(super) fn set(&mut self, chunk: ChunkKey, far: Option<FarParts>) {
        self.version += 1;
        match far.filter(|f| !f.is_empty()) {
            Some(f) => {
                self.chunks.insert(chunk, f);
            }
            None => {
                if self.chunks.remove(&chunk).is_none() {
                    return;
                }
            }
        }
        self.cells.entry(cell_of(chunk)).or_default().dirty = true;
    }

    /// A live layer drawn again: whether it has a near and far side.
    pub(super) fn set_live(&mut self, chunk: ChunkKey, on: bool) {
        if on {
            self.live.insert(chunk);
        } else {
            self.live.remove(&chunk);
        }
    }

    /// Everything goes (a load, a new look).
    pub(super) fn clear(&mut self, commands: &mut Commands) {
        self.jobs.clear();
        // [r38-load] (Hundreds of megabytes of a big city's meshes: freed on a
        // thread of their own, not in the frame.)
        let old = std::mem::take(&mut self.chunks);
        if !old.is_empty() {
            let _ = std::thread::Builder::new().name("nd-free-far".into()).spawn(move || drop(old));
        }
        self.showing_far.clear();
        self.live.clear();
        for (_, c) in self.cells.drain() {
            for e in c.entities {
                commands.entity(e).despawn();
            }
        }
    }

    fn parts_of(&self, k: CellKey) -> Vec<FarParts> {
        let mut keys: Vec<ChunkKey> = self.chunks.keys().copied().filter(|c| cell_of(*c) == k).collect();
        keys.sort_unstable();
        keys.into_iter().map(|c| self.chunks[&c].clone()).collect()
    }

    fn put(&mut self, commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, k: CellKey, merged: Merged) {
        let showing_far = self.showing_far.contains(&k);
        let cell = self.cells.entry(k).or_default();
        for e in cell.entities.drain(..) {
            commands.entity(e).despawn();
        }
        let at = cell_centre(k);
        cell.triangles = 0;
        for (s, mesh, tris) in merged {
            let weathered = mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_some();
            let r = range(true, switch_at(showing_far));
            let mut e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mats.surface(s)), Transform::from_translation(at), BuildingTag, LodCell { cell: k, far: true }, r, DrawnTris(tris as u32)));
            shadows_of(&mut e, s);
            if super::weathering::wants_twin(s, weathered) {
                e.insert(super::weathering::Weathered(s));
            }
            cell.triangles += tris;
            cell.entities.push(e.id());
        }
    }

    /// [r38-load] Cells are being merged or wait to be.
    pub(super) fn busy(&self) -> bool {
        !self.jobs.is_empty() || self.cells.values().any(|c| c.dirty)
    }

    /// Merge every dirty cell now, on every core (after a load).
    pub(super) fn build_all_now(&mut self, commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials) {
        let keys: Vec<CellKey> = self.cells.iter().filter(|(_, c)| c.dirty).map(|(k, _)| *k).collect();
        let work: Vec<(CellKey, Vec<FarParts>)> = keys.iter().map(|k| (*k, self.parts_of(*k))).collect();
        let done: Vec<(CellKey, Merged)> = bevy::tasks::ComputeTaskPool::get().scope(|s| {
            for (k, parts) in &work {
                s.spawn(async move { (*k, merge(parts, cell_centre(*k))) });
            }
        });
        for (k, m) in done {
            self.cells.get_mut(&k).expect("listed").dirty = false;
            self.put(commands, meshes, mats, k, m);
        }
    }

    /// Take in finished merges and start the dirty cells' (a few at once).
    pub(super) fn step(&mut self, commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials) {
        let done: Vec<CellKey> = self.jobs.iter().filter(|(_, t)| t.is_finished()).map(|(k, _)| *k).collect();
        for k in done {
            let task = self.jobs.remove(&k).expect("listed");
            let m = block_on(task);
            self.put(commands, meshes, mats, k, m);
        }
        let mut dirty: Vec<CellKey> = self.cells.iter().filter(|(k, c)| c.dirty && !self.jobs.contains_key(k)).map(|(k, _)| *k).collect();
        dirty.sort_unstable();
        // [r38-load] A new city's: all at once, on its pool.
        let room = if super::first_build::active() { usize::MAX } else { MAX_JOBS.saturating_sub(self.jobs.len()) };
        for k in dirty.into_iter().take(room) {
            let parts = self.parts_of(k);
            self.cells.get_mut(&k).expect("listed").dirty = false;
            let at = cell_centre(k);
            self.jobs.insert(k, super::first_build::pool().spawn(async move { merge(&parts, at) }));
        }
        // Cells left with no chunk and no meshes.
        self.cells.retain(|k, c| !c.entities.is_empty() || c.dirty || self.jobs.contains_key(k));
    }

    /// Cells, their mesh entities and triangles.
    pub(super) fn stats(&self) -> [usize; 3] {
        [self.cells.len(), self.cells.values().map(|c| c.entities.len()).sum(), self.cells.values().map(|c| c.triangles).sum()]
    }
}

/// Merge the far cells whose chunks changed (on the pool, a few at once).
pub(super) fn sync_far_cells(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mats: Res<Materials>, mut state: ResMut<RenderState>, mut stats: ResMut<RenderStats>) {
    let _t = crate::frame_stats::span("sync_far_cells");
    // [r38-load] A new city's far cells are merged once, when its chunks are in.
    if super::first_build::active() && !(state.pending_chunks.is_empty() && state.chunk_jobs.is_empty()) {
        return;
    }
    state.far.step(&mut commands, &mut meshes, &mats);
    stats.far = state.far.stats();
}

/// Flip the cells the camera crossed a switch distance of: both sides'
/// ranges move to the other distance (the side shown stays shown).
pub(super) fn switch_cells(cams: Query<&GlobalTransform, With<Camera3d>>, mut state: ResMut<RenderState>, mut q: Query<(&LodCell, &mut VisibilityRange)>) {
    let Some(eye) = cams.iter().next().map(|t| t.translation()) else { return };
    let far = &mut state.far;
    let mut flipped: HashSet<CellKey> = HashSet::new();
    let live: HashSet<CellKey> = far.live.iter().map(|c| cell_of(*c)).collect();
    for &k in far.cells.keys().chain(live.iter()) {
        let d = eye.distance(cell_centre(k));
        let showing = far.showing_far.contains(&k);
        if showing != (d > switch_at(showing)) {
            flipped.insert(k);
        }
    }
    if flipped.is_empty() {
        return;
    }
    for k in &flipped {
        if !far.showing_far.remove(k) {
            far.showing_far.insert(*k);
        }
    }
    for (c, mut r) in &mut q {
        if flipped.contains(&c.cell) {
            *r = range(c.far, switch_at(far.showing_far.contains(&c.cell)));
        }
    }
}

/// The detail layers cast shadows only within [`detail_shadow_reach`]
/// (leaves: [`leaf_shadow_reach`]) of the camera: past it their shadows are
/// under a texel of the shadow map but cost its passes their triangles.
pub(super) fn detail_shadows(mut commands: Commands, cams: Query<&GlobalTransform, With<Camera3d>>, stats: Res<super::RenderStats>, q: Query<(Entity, &DetailShadow, Has<NotShadowCaster>, Has<LeafDetail>)>) {
    let Some(eye) = cams.iter().next().map(|t| t.translation()) else { return };
    let tier = stats.graphics.tier;
    let reach = [detail_shadow_reach(tier), leaf_shadow_reach(tier)].map(|r| (r * r, (r - 30.0).max(0.0).powi(2)));
    for (e, d, none, leaves) in &q {
        let (off2, on2) = reach[leaves as usize];
        let d2 = eye.distance_squared(d.0);
        if !none && d2 > off2 {
            commands.entity(e).try_insert(NotShadowCaster);
        } else if none && d2 < on2 {
            commands.entity(e).try_remove::<NotShadowCaster>();
        }
    }
}

/// How often [`mover_shadows`] looks them over, seconds (a car covers a few
/// meters in that time, against a reach of hundreds).
const LOOK_OVER: f32 = 0.13;

/// [r43-light] Vehicles and people cast shadows within
/// [`mover_shadow_reach`]: looked over every [`LOOK_OVER`]. [r46-tables] (Every
/// eighth frame, whoever stood before the camera had no shadow for two seconds
/// on a machine that drew four frames a second.)
#[allow(clippy::type_complexity)]
pub(super) fn mover_shadows(mut commands: Commands, (time, mut since): (Res<Time>, Local<f32>), cams: Query<&GlobalTransform, With<Camera3d>>, stats: Res<super::RenderStats>, q: Query<(Entity, &GlobalTransform, &MoverShadow, &InheritedVisibility, Has<NotShadowCaster>)>) {
    *since += time.delta_secs();
    if *since < LOOK_OVER {
        return;
    }
    *since = 0.0;
    let _t = crate::frame_stats::span("mover_shadows");
    let Some(eye) = cams.iter().next().map(|t| t.translation()) else { return };
    let reach = [MoverShadow::Vehicle, MoverShadow::Person].map(|m| mover_shadow_reach(stats.graphics.tier, m));
    for (e, t, m, vis, none) in &q {
        let r = reach[*m as usize];
        let d2 = eye.distance_squared(t.translation());
        if !none && d2 > r * r {
            commands.entity(e).try_insert(NotShadowCaster);
        } else if none && vis.get() && d2 < (r * 0.93).powi(2) {
            commands.entity(e).try_remove::<NotShadowCaster>();
        }
    }
}

#[cfg(test)]
#[path = "far_lod_tests.rs"]
mod tests;
