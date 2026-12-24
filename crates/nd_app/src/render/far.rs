//! [horizon] The world beyond the map, out to the horizon: the far ground
//! with its mountains and the water in rings of coarser detail
//! (`nd_procgen::horizon`), the highway, the railway and
//! the roads off the map running on to the neighboring towns, the towns'
//! skylines (lit at night) and the shipping lanes' buoys.
//!
//! Nothing out there is simulated. It is all built from the saved map, the
//! ways leading off it and the seed, and rebuilt only when those change.
//! The far ground's first row of vertices is the landscape tiles' last.
//!
//! [r43-land] The mountains are the far ground itself, lit like the map's
//! (`weathering::LandGround`): their feet are in the haze's color and their
//! heights stand out of it (`land_clear` in the shader).
//!
//! The towns' skylines are unlit and out of the fog: their
//! material is the fog's own colour, and their vertex colours a shade of
//! it, so they read as shapes in the haze and fade to nothing where the
//! fog would hide everything (walk view, rain). Lights are additive and
//! shown only at night. [`update_far_look`] sets the few materials from
//! the fog and the daylight when they change (a handful of colour writes).
//!
//! [r31-faraway] (P25-3) An additive light takes no fog in the shader, so
//! the lights at the ground out there (the towns' streets, the lamps along
//! the ways, the buoys) are shaded by the fog at their place instead, as
//! the shader's fog curve ([`FogCurve`]) gives it from the eye: each town
//! and each [`LAMP_CELL`] of lamps has a light material of its own. Lamps
//! past where the fog hides the ground go out with it rather than hang in
//! a field over a plain fog band.
//!
//! [r42-look] (B18) A hazed skyline over solid fog reads as a town on the
//! horizon only while it stands on the horizon: from high up it lies well
//! under it, in the middle of the plain fog, and its blocks, lit windows and
//! glow floated there with no ground under them (a phantom city in the sky).
//! [`on_horizon`] is that rule: past it a town goes with its ground.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use nd_procgen::horizon::{self, towns, ways, FarLand, Seam};
use nd_procgen::{MeshData, Surface};
use nd_sim::{Vec2 as SVec2, World};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use super::landscape::LandscapeRender;
use super::sky::SkyLook;
use super::{despawn_all, terrain_config, to_mesh, Materials};
use crate::assets::GameAssets;
use crate::camera::OrbitCamera;
use crate::sim::Sim;

#[derive(Component)]
pub(super) struct FarTag;

/// Far lights (towns, far ways, buoys): shown only at night.
#[derive(Component)]
pub(super) struct FarLights;

/// [r31-faraway] A town's hazed skyline or its solid base: each shown
/// only while it has something to show (see [`update_far_look`]).
#[derive(Component)]
pub(super) struct TownLayer;

/// [r31-faraway] Lamps along the ways are cut into squares this wide, each
/// shaded by the fog at its middle.
pub(super) const LAMP_CELL: f32 = 1200.0;

/// [r31-faraway] One far town's materials and layers, shaded by the fog at
/// its ground (`at`).
pub(super) struct TownMats {
    at: Vec3,
    /// The hazed skyline (fog-coloured, alpha up from the ground) and its
    /// solid base, and the entities drawing them.
    haze: Handle<StandardMaterial>,
    solid: Handle<StandardMaterial>,
    haze_e: Option<Entity>,
    base_e: Option<Entity>,
    /// The lit windows, the street lights and the glow over them (additive).
    windows: Handle<StandardMaterial>,
    streets: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
}

#[derive(Resource, Default)]
pub(super) struct FarRender {
    /// What is drawn was built for this ([`far_key`]).
    key: Option<u64>,
    /// [r43-land] What should be drawn, and the job building it: the far land
    /// takes a second or more, and a road near the map's edge froze the game
    /// for it. The old one stands until the new is ready.
    want: Option<u64>,
    job: Option<super::cell_jobs::CellJob<FarBuilt>>,
    /// The counters `key` was hashed under: the landscape, the roads, the
    /// built ground, the ports.
    gate: super::Gate<(u64, u64, u64, u64, u32, usize)>,
    way_mat: Option<Handle<StandardMaterial>>,
    /// [r31-faraway] Each town's own materials, shaded by the fog at its
    /// distance from the eye (`town_look`).
    town_mats: Vec<TownMats>,
    /// [r31-faraway] The lamps along the ways by [`LAMP_CELL`]: where each
    /// cell's middle is and its light material.
    lamp_cells: Vec<(Vec3, Handle<StandardMaterial>)>,
    /// What the materials were last set to: (fog rgb, clarity, night).
    look: Option<([f32; 3], f32, f32)>,
    /// The fog at each town, then at each lamp cell, when last set (0..1,
    /// in 1/50ths).
    town_fog: Vec<u8>,
    /// [r42-look] How nearly each town stood on the horizon then (1/50ths).
    town_level: Vec<u8>,
    /// Triangles drawn out there.
    pub(super) triangles: usize,
    /// Where the neighbouring towns stand.
    pub(super) towns: Vec<SVec2>,
}

/// Ways that reach out of the city into the hills (flat map) or past the
/// built-ground raster (landscape): the far ground is graded to them.
pub(super) fn far_ways(w: &World) -> Vec<(SVec2, SVec2, f32)> {
    let reach = if w.landscape.is_flat() { w.config.half_extent + 50.0 } else { w.ground_half() - 50.0 };
    let out = |p: SVec2| if w.landscape.is_flat() { p.length() > reach } else { p.x.abs().max(p.y.abs()) > reach };
    w.roads
        .alive_segments()
        .filter_map(|(id, s)| {
            let (a, b) = w.roads.segment_points(id);
            (out(a) || out(b)).then(|| (a, b, s.half_width()))
        })
        .collect()
}

fn far_key(w: &World, seam: u64) -> u64 {
    let mut h = DefaultHasher::new();
    format!("{:?}", w.landscape.params).hash(&mut h);
    w.landscape.is_flat().hash(&mut h);
    w.landscape.rivers.len().hash(&mut h);
    // [r4-tiles] Land bought moves the seam out.
    w.landscape.land_half().to_bits().hash(&mut h);
    seam.hash(&mut h);
    for (a, b, hw) in far_ways(w) {
        for v in [a.x, a.y, b.x, b.y, hw] {
            (v.round() as i32).hash(&mut h);
        }
    }
    for (p, d) in ways::lane_starts(w) {
        for v in [p.x, p.y, d.x * 100.0, d.y * 100.0] {
            (v.round() as i32).hash(&mut h);
        }
    }
    if !w.landscape.is_flat() {
        // The level the ways run at out there follows the ground at the edge.
        for (_, s) in w.roads.alive_segments() {
            for n in [s.a, s.b] {
                let p = w.roads.node(n).pos;
                if p.x.abs().max(p.y.abs()) > w.landscape.land_half() - 300.0 {
                    (w.road_z.get(n.0 as usize).copied().unwrap_or(0.0).round() as i32).hash(&mut h);
                }
            }
        }
    }
    h.finish()
}

/// A hash of the seam's heights, so the far ground follows an edit that
/// regraded the landscape's edge.
fn seam_hash(seam: &Seam) -> u64 {
    let half = seam.half();
    let n = (half * 2.0 / seam.cell()).round() as i32;
    let mut h = DefaultHasher::new();
    for i in 0..=n {
        let t = -half + i as f32 * seam.cell();
        for p in [SVec2::new(t, half), SVec2::new(t, -half), SVec2::new(half, t), SVec2::new(-half, t)] {
            if let Some(s) = seam.get(p) {
                s.h.to_bits().hash(&mut h);
            }
        }
    }
    h.finish()
}

/// A mesh centred on its own middle, and where that middle is: the
/// translucent layers sort by their entity's place, so a far mesh must not
/// claim to stand at the map's centre (it would be drawn over the towns).
fn centred(m: &MeshData) -> (MeshData, Vec3) {
    if m.positions.is_empty() {
        return (m.clone(), Vec3::ZERO);
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for p in &m.positions {
        lo = lo.min(Vec3::from(*p));
        hi = hi.max(Vec3::from(*p));
    }
    let c = (lo + hi) * 0.5;
    let mut out = m.clone();
    for p in out.positions.iter_mut() {
        *p = (Vec3::from(*p) - c).to_array();
    }
    (out, c)
}

/// [r38-load] The far land built and turned into meshes, ready to spawn: each
/// mesh with the middle it is placed at.
pub(super) struct FarBuilt {
    key: u64,
    ground: Vec<Mesh>,
    water: Vec<(Mesh, Vec3)>,
    towns: Vec<TownBuilt>,
    ribbons: Option<(Mesh, Vec3)>,
    /// The lamps by square: the square's middle at the lamps' height, then
    /// the mesh.
    lamps: Vec<(Vec3, (Mesh, Vec3))>,
    triangles: usize,
}

/// One town's meshes (None: nothing to draw).
struct TownBuilt {
    pos: SVec2,
    ground: f32,
    base: Option<Mesh>,
    towers: Option<Mesh>,
    lights: Option<Mesh>,
    streets: Option<Mesh>,
    glow: Option<Mesh>,
}

/// The playable ground's edge: that of `tiles`, `w`'s landscape's (None: not
/// drawn yet), or of the flat map's hills.
pub(super) fn seam_of(w: &World, pal: &nd_procgen::Palette, tiles: Option<&nd_procgen::terrain::LandscapeTiles>) -> Option<Seam> {
    if w.landscape.is_flat() {
        let cfg = terrain_config(w);
        let m = nd_procgen::build_terrain(&cfg, pal);
        return Some(Seam::from_meshes([&m], cfg.half_size, cfg.cell));
    }
    let tiles = tiles?;
    Some(Seam::from_meshes((0..tiles.len()).map(|t| tiles.mesh(t)), w.landscape.land_half(), 8.0))
}

/// Build the far land of `w` past `seam` ([`seam_of`]). None once `halt` says
/// stop.
pub(super) fn build_far(w: &World, pal: &nd_procgen::Palette, seam: Seam, halt: &(dyn Fn() -> bool + Sync)) -> Option<FarBuilt> {
    let flat = w.landscape.is_flat();
    let cfg = terrain_config(w);
    let key = far_key(w, seam_hash(&seam));
    let t0 = std::time::Instant::now();
    let far = FarLand::new(&w.landscape);
    let flat_h = nd_procgen::flat_height(&cfg);
    let near = |p: SVec2| if flat { flat_h(p) } else { w.ground_height(p) };
    let ground = horizon::far_ground(&far, &near, &ways::way_pieces(w), &seam, pal, halt)?;
    let height = |p: SVec2| horizon::land_height(&far, near(p), p);
    let mut triangles = ground.triangles();
    let placed = |m: &MeshData| {
        let (local, at) = centred(m);
        (to_mesh(&local, false), at)
    };
    let some = |m: &MeshData| (!m.is_empty()).then(|| to_mesh(m, false));

    let mut water = Vec::new();
    if !flat {
        for m in horizon::far_water(&far, pal).iter().filter(|m| !m.is_empty()) {
            triangles += m.indices.len() / 3;
            water.push(placed(m));
        }
    }
    if halt() {
        return None;
    }
    // The towns where the ways lead, and the ways on to them.
    let ends = ways::way_ends(w);
    let exits: Vec<SVec2> = ends.iter().map(|e| e.dir).collect();
    let town_list = towns::place(&far, &exits, &height);
    let mut built = Vec::with_capacity(town_list.len());
    for t in &town_list {
        let sk = towns::skyline(t, &|o| height(t.pos + o) - t.ground);
        triangles += sk.triangles();
        built.push(TownBuilt { pos: t.pos, ground: t.ground, base: some(&sk.base), towers: some(&sk.towers), lights: some(&sk.lights), streets: some(&sk.streets), glow: some(&sk.glow) });
    }
    let (ribbons, lamps) = ways::ways(&ends, &town_list, &height);
    triangles += ribbons.indices.len() / 3;
    // Lamps along the ways from the map's edge out to their ends too, and
    // the buoys of the shipping lanes.
    let mut lit = lamps;
    lit.append(&near_lamps(w, &near));
    if !flat {
        lit.append(&ways::lane_lights(&ways::lanes(&far, &ways::lane_starts(w))));
    }
    triangles += lit.indices.len() / 3;
    // [r31-faraway] (P25-3) By squares, each shaded by the fog at it.
    let lamps = split_by_cell(&lit, LAMP_CELL)
        .into_iter()
        .map(|(mid, m)| {
            let y = m.positions.iter().map(|p| p[1]).sum::<f32>() / m.positions.len().max(1) as f32;
            (Vec3::new(mid.x, y, mid.y), placed(&m))
        })
        .collect();
    info!("horizon: far landscape built in {:.0} ms, {} triangles, {} towns", t0.elapsed().as_secs_f32() * 1000.0, triangles, town_list.len());
    Some(FarBuilt {
        key,
        // The far ground: opaque, fogged, casting no shadow (a 10 km mesh in
        // every shadow cascade was the old far ground's biggest cost).
        ground: ground.ground.iter().filter(|m| !m.is_empty()).map(|m| to_mesh(m, true)).collect(),
        water,
        towns: built,
        ribbons: (!ribbons.is_empty()).then(|| placed(&ribbons)),
        lamps,
        triangles,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_far(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut land_render: ResMut<LandscapeRender>,
    mut state: ResMut<FarRender>,
    existing: Query<Entity, With<FarTag>>,
    mut water_mats: ResMut<Assets<super::water_look::WaterMaterial>>,
    mut water_look: ResMut<super::water_look::WaterLook>,
) {
    let _t = crate::frame_stats::span("sync_far");
    let w = &sim.world;
    let forced = assets.palette_changed || sim.full_rebuild || existing.is_empty();
    let same = state.gate.same((sim.generation, w.landscape.version(), w.roads.version(), w.ground.version(), w.config.half_extent.to_bits(), w.ports.ports.len()));
    // [r38-load] A new city's comes built with its ground (`first_build`).
    let mut built = land_render.far_ready.take();
    if built.is_some() || forced {
        state.job = None;
        state.want = built.as_ref().map(|b| b.key);
    }
    let mut seam = None;
    if built.is_none() {
        if !same || state.want.is_none() {
            seam = seam_of(w, &assets.palette, land_render.tiles.as_deref());
            state.want = seam.as_ref().map(|s| far_key(w, seam_hash(s)));
            if seam.is_none() {
                // Not drawn yet: next frame.
                state.key = None;
                return;
            }
        }
        // (One built for an edit ago is drawn too; the next starts after it.
        // None: recalled by an edit, started again below.)
        if state.job.as_ref().is_some_and(|j| j.finished()) {
            built = state.job.take().and_then(|mut j| j.take());
        }
    }
    let built = match built {
        Some(b) => b,
        None if state.want == state.key && !forced => {
            state.job = None;
            return;
        }
        // (While the city is edited every frame, none is started: an edit
        // calls the city back from a job.)
        None if state.job.is_some() || (!forced && sim.edit_streak >= crate::sim::EDIT_STREAK) => return,
        None => {
            let Some(seam) = seam.or_else(|| seam_of(w, &assets.palette, land_render.tiles.as_deref())) else { return };
            if !forced && super::cell_jobs::off_thread(&sim) {
                let palette = assets.palette.clone();
                state.job = Some(super::cell_jobs::CellJob::start(sim.world.lend(), move |w, halt| build_far(w, &palette, seam, halt)));
                return;
            }
            build_far(w, &assets.palette, seam, &|| false).expect("never halted")
        }
    };
    state.key = Some(built.key);
    despawn_all(&mut commands, &existing);
    let dirt = mats.surface(Surface::Dirt);
    for m in built.ground {
        commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(dirt.clone()), Transform::IDENTITY, NotShadowCaster, FarTag, super::weathering::Weathered(Surface::Dirt), super::weathering::LandGround));
    }
    state.look = None;
    // [r15-water] The same water as the sheet (`water_look`).
    if !built.water.is_empty() {
        let water_mat = water_look.material(&mut water_mats);
        for (m, at) in built.water {
            commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(water_mat.clone()), Transform::from_translation(at), NotShadowCaster, FarTag));
        }
    }
    // [r31-faraway] (P25-3) Materials of its own per town (a few): each
    // is shaded by the fog at its own distance.
    for t in std::mem::take(&mut state.town_mats) {
        for h in [&t.haze, &t.solid, &t.windows, &t.streets, &t.glow] {
            materials.remove(h);
        }
    }
    for (_, h) in std::mem::take(&mut state.lamp_cells) {
        materials.remove(&h);
    }
    state.town_fog.clear();
    state.towns = built.towns.iter().map(|t| t.pos).collect();
    let blend = || StandardMaterial { base_color: Color::NONE, unlit: true, fog_enabled: false, alpha_mode: AlphaMode::Blend, ..default() };
    let add = || StandardMaterial { base_color: Color::BLACK, unlit: true, fog_enabled: false, alpha_mode: AlphaMode::Add, ..default() };
    for t in built.towns {
        let at = Transform::from_xyz(t.pos.x, t.ground, t.pos.y);
        let mut own = TownMats { at: at.translation, haze: materials.add(blend()), solid: materials.add(blend()), haze_e: None, base_e: None, windows: materials.add(add()), streets: materials.add(add()), glow: materials.add(add()) };
        // The hazed skyline and its solid base are drawn in the same
        // colour (`town_look`), so where both show their blend is the same
        // whichever is drawn first; each is hidden while it shows nothing.
        let mut layer = |m: Option<Mesh>, mat: &Handle<StandardMaterial>| m.map(|m| commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), at, NotShadowCaster, NotShadowReceiver, TownLayer, Visibility::Hidden, FarTag)).id());
        own.base_e = layer(t.base, &own.solid);
        own.haze_e = layer(t.towers, &own.haze);
        for (m, mat) in [(t.lights, &own.windows), (t.streets, &own.streets), (t.glow, &own.glow)] {
            if let Some(m) = m {
                commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), at, NotShadowCaster, NotShadowReceiver, FarLights, Visibility::Hidden, FarTag));
            }
        }
        state.town_mats.push(own);
    }
    if let Some((m, at)) = built.ribbons {
        let way_mat = state
            .way_mat
            .get_or_insert_with(|| materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.92, ..default() }))
            .clone();
        commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(way_mat), Transform::from_translation(at), NotShadowCaster, FarTag));
    }
    for (mid, (m, at)) in built.lamps {
        let mat = materials.add(add());
        state.lamp_cells.push((mid, mat.clone()));
        commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat), Transform::from_translation(at), NotShadowCaster, NotShadowReceiver, FarTag, FarLights, Visibility::Hidden));
    }
    state.triangles = built.triangles;
}

/// Lamps along the map's ways from its edge out to where they end, a pair
/// every 240 m: by night the highway and the roads off the map are strings
/// of light running out to the towns.
fn near_lamps(w: &World, ground: &dyn Fn(SVec2) -> f32) -> MeshData {
    let mut m = MeshData::default();
    for (id, s) in w.roads.alive_segments() {
        if matches!(s.kind, nd_sim::roads::RoadKind::Rail | nd_sim::roads::RoadKind::Path) {
            continue;
        }
        let (a, b) = w.roads.segment_points(id);
        let len = a.distance(b);
        if len < 1.0 {
            continue;
        }
        let dir = (b - a) / len;
        let side = SVec2::new(-dir.y, dir.x) * (s.half_width() + 2.0);
        let mut t = 0.0;
        // [r24-edge] Out to where the ways end, which follows the land owned.
        let reach = w.landscape.way_reach();
        let edge = w.landscape.land_half();
        while t <= len {
            let p = a + dir * t;
            let r = p.x.abs().max(p.y.abs());
            // Past where the fog takes the map's own lamps.
            if r > edge + 1200.0 && r < reach {
                let k = (1.0 - (r - edge) / 9000.0).clamp(0.3, 1.0) * 0.6;
                for q in [p + side, p - side] {
                    let y = ground(q).max(nd_sim::landscape::WATER_LEVEL + 1.0);
                    towns::light_dot(&mut m, Vec3::new(q.x, y + 9.0, q.y), 3.0, [k, 0.5 * k, 0.15 * k]);
                }
            }
            t += 240.0;
        }
    }
    m
}

/// [r31-faraway] A mesh's triangles sorted into squares `cell` metres wide
/// (by each triangle's first corner), each with the middle of its square.
/// The squares come out in a fixed order.
pub(super) fn split_by_cell(m: &MeshData, cell: f32) -> Vec<(SVec2, MeshData)> {
    let mut cells: std::collections::BTreeMap<(i32, i32), (MeshData, std::collections::HashMap<u32, u32>)> = Default::default();
    for tri in m.indices.chunks_exact(3) {
        let p = m.positions[tri[0] as usize];
        let key = ((p[0] / cell).floor() as i32, (p[2] / cell).floor() as i32);
        let (out, map) = cells.entry(key).or_default();
        for &i in tri {
            let j = *map.entry(i).or_insert_with(|| {
                let j = out.positions.len() as u32;
                out.positions.push(m.positions[i as usize]);
                if let Some(n) = m.normals.get(i as usize) {
                    out.normals.push(*n);
                }
                if let Some(c) = m.colors.get(i as usize) {
                    out.colors.push(*c);
                }
                if let Some(uv) = m.uvs.get(i as usize) {
                    out.uvs.push(*uv);
                }
                j
            });
            out.indices.push(j);
        }
    }
    cells.into_iter().map(|((x, z), (m, _))| (SVec2::new((x as f32 + 0.5) * cell, (z as f32 + 0.5) * cell), m)).collect()
}

/// How clearly the far silhouettes show: not at all when the fog closes
/// in (walk view, heavy weather), fully in the clear orbit view.
pub(super) fn clarity(fog_end: f32) -> f32 {
    nd_sim::geom::smoothstep(1000.0, 2500.0, fog_end)
}

/// [r31-faraway] The camera's fog as the shader draws it
/// (`nd_city_fog` in `pbr_functions_city.wgsl`): a haze coming in smoothly
/// from `start` to solid at `end` meters, then the low fog layer, density `mist` per
/// metre at the water falling off over `scale` metres up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FogCurve {
    pub start: f32,
    pub end: f32,
    pub mist: f32,
    pub scale: f32,
}

impl FogCurve {
    /// The curve a camera fog carries (`clouds::encode_fog`, or plain
    /// linear fog); `None` for one the city does not use.
    /// [r33-fixes] (r31 review (s)) Read through `clouds::decode_fog`, the
    /// one place the encoding is unpacked.
    pub fn of(f: &FogFalloff) -> Option<FogCurve> {
        super::clouds::decode_fog(f).map(|d| FogCurve { start: d.start, end: d.end, mist: d.mist, scale: d.mist_scale })
    }

    /// How much of what stands at `p` the fog hides from an eye at `eye`
    /// (0 clear, 1 solid): the shader's mix weights, combined.
    pub fn at(&self, eye: Vec3, p: Vec3) -> f32 {
        let distance = eye.distance(p);
        let lin = nd_sim::geom::smoothstep(self.start, self.end.max(self.start + 1.0), distance);
        let mut mist = 0.0;
        if self.mist > 0.0 {
            let h = self.scale.max(0.5);
            let (y0, y1) = (eye.y.max(0.0), p.y.max(0.0));
            let (e0, e1) = ((-y0 / h).exp(), (-y1 / h).exp());
            let dy = y1 - y0;
            let od = if dy.abs() > 0.05 { self.mist * distance * h * (e0 - e1) / dy } else { self.mist * distance * e0 };
            mist = 1.0 - (-od).exp();
        }
        1.0 - (1.0 - lin) * (1.0 - mist)
    }
}

/// [r31-faraway] (P25-3) How bright a far light at the ground shows,
/// `fog` being how much the fog hides it there: as the fog takes the
/// ground it stands on, so it takes the light.
pub(super) fn light_seen(fog: f32) -> f32 {
    (1.0 - fog).clamp(0.0, 1.0)
}

/// [r42-look] (B18) How nearly what stands on the ground at `p` stands on the
/// horizon as `eye` sees it: 1 within half a degree under it (an eye low
/// over the land), 0 from one degree (an eye high up, which looks down on
/// the fog the ground at `p` is lost in).
pub(super) fn on_horizon(eye: Vec3, p: Vec3) -> f32 {
    let down = (eye.y - p.y).max(0.0) / Vec2::new(p.x - eye.x, p.z - eye.z).length().max(1.0);
    nd_sim::geom::smoothstep(0.018, 0.008, down)
}

/// [r31-faraway] A town's lit windows stand up out of the haze: while it
/// stands on the horizon (`level`, [`on_horizon`]) a little of them shows
/// through solid fog (the glow around them), all where its ground shows.
pub(super) fn windows_seen(fog: f32, level: f32) -> f32 {
    light_seen(fog).max(0.45 * level)
}

/// [r31-faraway] (P25-3) A far town's two materials, as (rgba of the
/// hazed skyline, alpha of its solid base): `fog` is how much the fog
/// hides its ground (see [`FogCurve::at`]). In solid fog it is a haze shape in
/// the fog's colour (its blocks fade into the haze from the ground up),
/// `clear` showing while it stands on the horizon (`level`,
/// [`on_horizon`]; [r42-look] none of it past that), and the base is hidden; where its ground shows (a
/// camera high up, the town nearer) the base shows it built on that
/// ground, concrete grey by the daylight, mixed into the fog as the ground
/// there is.
pub(super) fn town_look(fog_rgb: [f32; 3], clear: f32, fog: f32, level: f32, daylight: f32) -> ([f32; 4], f32) {
    let lit = 0.10 + 0.32 * daylight;
    let built = [lit, lit * 0.98, lit * 1.04];
    let rgb: [f32; 3] = std::array::from_fn(|i| built[i] + (fog_rgb[i] - built[i]) * fog);
    let seen = 1.0 - fog;
    ([rgb[0], rgb[1], rgb[2], (clear * 0.92 * level).max(seen).min(1.0)], seen)
}

/// How much night it is for the far lights.
pub(super) fn night(daylight: f32) -> f32 {
    1.0 - nd_sim::geom::smoothstep(0.15, 0.55, daylight)
}

/// The silhouettes take the fog's colour, the lights the night: a few
/// material writes when they change.
#[allow(clippy::too_many_arguments)]
pub(super) fn update_far_look(
    mut state: ResMut<FarRender>,
    look: Res<SkyLook>,
    lighting: Res<super::Lighting>,
    mats: Res<Materials>,
    mut weather_mats: ResMut<Assets<super::weathering::WeatherMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    fogs: Query<(&DistanceFog, &GlobalTransform), With<OrbitCamera>>,
    mut lights: Query<&mut Visibility, With<FarLights>>,
    mut layers: Query<&mut Visibility, (With<TownLayer>, Without<FarLights>)>,
) {
    let Some((fog, eye)) = fogs.iter().next() else { return };
    // [r31-faraway] The shader's own fog curve; a camera with no fog the
    // city knows sees clear.
    let curve = FogCurve::of(&fog.falloff);
    let eye = eye.translation();
    let c = fog.color.to_linear();
    let rgb = [c.red, c.green, c.blue];
    let heat = lighting.heat;
    let clear = if heat { 0.0 } else { curve.map_or(1.0, |f| clarity(f.end)) };
    let dark = if heat { 0.0 } else { night(look.daylight) };
    // [r31-faraway] The fog at each town's ground, then at each lamp
    // square, in fiftieths.
    let fog_of = |p: Vec3| (curve.map_or(0.0, |f| f.at(eye, p)) * 50.0).round() as u8;
    let level_of = |p: Vec3| (on_horizon(eye, p) * 50.0).round() as u8;
    let levels: Vec<u8> = state.town_mats.iter().map(|t| level_of(t.at)).collect();
    let fogs_now: Vec<u8> = state.town_mats.iter().map(|t| fog_of(t.at)).chain(state.lamp_cells.iter().map(|(p, _)| fog_of(*p))).collect();
    if let Some((r0, c0, n0)) = state.look {
        let close = (0..3).all(|i| (r0[i] - rgb[i]).abs() < 0.002) && (c0 - clear).abs() < 0.01 && (n0 - dark).abs() < 0.01;
        if close && fogs_now == state.town_fog && levels == state.town_level {
            return;
        }
    }
    state.look = Some((rgb, clear, dark));
    let shine = dark * (0.3 + 0.7 * clear);
    let set_add = |materials: &mut Assets<StandardMaterial>, h: &Handle<StandardMaterial>, k: f32| {
        if let Some(mut m) = materials.get_mut(h) {
            m.base_color = Color::linear_rgb(k, k, k);
        }
    };
    let towns = state.town_mats.len();
    for ((t, f), level) in state.town_mats.iter().zip(&fogs_now).zip(&levels) {
        let (f, level) = (*f as f32 / 50.0, *level as f32 / 50.0);
        let (c, solid) = town_look(rgb, clear, f, level, if heat { 0.0 } else { look.daylight });
        if let Some(mut m) = materials.get_mut(&t.haze) {
            m.base_color = Color::linear_rgba(c[0], c[1], c[2], c[3]);
        }
        if let Some(mut m) = materials.get_mut(&t.solid) {
            m.base_color = Color::linear_rgba(c[0], c[1], c[2], solid);
        }
        // [r31-faraway] (review) The base only where it shows; the hazed
        // copy not where the base is solid.
        let (show_base, show_haze) = layer_shown(c[3], solid);
        for (e, show) in [(t.base_e, show_base), (t.haze_e, show_haze)] {
            if let Some(mut v) = e.and_then(|e| layers.get_mut(e).ok()) {
                let want = if show { Visibility::Inherited } else { Visibility::Hidden };
                if *v != want {
                    *v = want;
                }
            }
        }
        set_add(&mut materials, &t.windows, shine * 3.0 * windows_seen(f, level));
        set_add(&mut materials, &t.streets, shine * 3.0 * light_seen(f));
        set_add(&mut materials, &t.glow, shine * 0.5 * light_seen(f).max(level));
    }
    for ((_, h), f) in state.lamp_cells.iter().zip(&fogs_now[towns..]) {
        set_add(&mut materials, h, shine * 3.0 * light_seen(*f as f32 / 50.0));
    }
    state.town_fog = fogs_now;
    state.town_level = levels;
    // [r43-land] The mountains' high ground stands out of the haze as far as
    // the air is clear.
    if let Some(mut m) = mats.land.as_ref().and_then(|h| weather_mats.get_mut(h)) {
        m.extension.land.haze.x = clear;
    }
    let show = shine > 0.01;
    for mut v in &mut lights {
        let want = if show { Visibility::Inherited } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
    }
}

/// [r31-faraway] (review) Which of a town's two layers to draw, from the
/// hazed skyline's alpha and the solid base's: the base only where it
/// shows at all, the hazed copy only while the base is not solid (and it
/// has any alpha).
pub(super) fn layer_shown(haze_alpha: f32, solid: f32) -> (bool, bool) {
    (solid > 0.01, solid < 0.99 && haze_alpha > 0.001)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_silhouettes_fade_with_the_fog_and_lights_come_on_at_night() {
        assert_eq!(clarity(900.0), 0.0);
        assert_eq!(clarity(2600.0), 1.0);
        assert!(clarity(1800.0) > 0.2 && clarity(1800.0) < 0.8);
        assert_eq!(night(1.0), 0.0);
        assert_eq!(night(0.0), 1.0);
    }

    /// [r31-faraway] (P25-3) A town in solid fog is a haze shape in the
    /// fog's colour; one whose ground shows is drawn as built and solid;
    /// in walk view (no clarity) a fogged town is gone.
    #[test]
    fn a_far_town_is_shaded_by_the_fog_at_its_distance() {
        let fog = [0.6, 0.62, 0.66];
        let lin = FogCurve { start: 1000.0, end: 5000.0, mist: 0.0, scale: 1.0 };
        let at = |d: f32| lin.at(Vec3::ZERO, Vec3::new(d, 0.0, 0.0));
        assert_eq!(at(500.0), 0.0);
        assert_eq!(at(6000.0), 1.0);
        assert!((at(3000.0) - 0.5).abs() < 1e-6);
        let (hazed, base) = town_look(fog, 1.0, 1.0, 1.0, 1.0);
        assert_eq!(&hazed[..3], &fog[..]);
        assert!((hazed[3] - 0.92).abs() < 1e-6);
        assert_eq!(base, 0.0, "no solid base in solid fog");
        let (built, base) = town_look(fog, 1.0, 0.0, 1.0, 1.0);
        assert_eq!((built[3], base), (1.0, 1.0), "solid where its ground shows");
        assert!(built[0] < fog[0] - 0.1, "concrete, not haze: {built:?}");
        assert_eq!(town_look(fog, 0.0, 1.0, 1.0, 1.0).0[3], 0.0, "walk view: hidden in the fog");
        let (night, _) = town_look(fog, 1.0, 0.0, 1.0, 0.0);
        assert!(night[0] < built[0], "darker by night");
    }

    /// [r31-faraway] (fix pass) The fog at a far place is the shader's:
    /// the city's encoding read back, the low fog layer counted, thicker
    /// low down; a fog the city does not use reads as none.
    #[test]
    fn the_fog_at_a_far_place_follows_the_shaders_curve() {
        let sky = super::super::clouds::CloudSky::default();
        let (falloff, _, _) = super::super::clouds::encode_fog(800.0, 5200.0, &sky);
        let f = FogCurve::of(&falloff).expect("the city's fog");
        assert_eq!((f.start, f.end), (800.0, 5200.0));
        let eye = Vec3::new(0.0, 600.0, 0.0);
        assert_eq!(f.at(eye, Vec3::new(9000.0, 20.0, 0.0)), 1.0, "past the end: solid");
        let mid = f.at(eye, Vec3::new(3000.0, 20.0, 0.0));
        assert!(mid > 0.4 && mid < 1.0, "{mid}");
        let misty = FogCurve { mist: 0.0008, scale: 60.0, ..f };
        assert!(misty.at(eye, Vec3::new(3000.0, 5.0, 0.0)) > mid, "the low fog layer adds");
        assert!(misty.at(eye, Vec3::new(3000.0, 5.0, 0.0)) > misty.at(eye, Vec3::new(3000.0, 400.0, 0.0)), "thicker at the ground");
        assert!(FogCurve::of(&FogFalloff::Exponential { density: 0.01 }).is_none());
    }

    /// [r31-faraway] (P25-3, night) Street lights and the lamps along the
    /// ways go with the fog that hides their ground; windows keep a little
    /// of their light up out of it.
    #[test]
    fn far_lights_go_with_the_fog_at_their_place() {
        assert_eq!(light_seen(1.0), 0.0, "in solid fog the street lights are out");
        assert_eq!(light_seen(0.0), 1.0);
        assert!(windows_seen(1.0, 1.0) > 0.3 && windows_seen(1.0, 1.0) < 0.6);
        assert_eq!(windows_seen(0.0, 0.0), 1.0);
        // Two layers: the base only where it shows, the hazed copy only
        // where the base is not solid.
        assert_eq!(layer_shown(0.92, 0.0), (false, true));
        assert_eq!(layer_shown(1.0, 1.0), (true, false));
        assert_eq!(layer_shown(0.92, 0.4), (true, true));
        assert_eq!(layer_shown(0.0, 0.0), (false, false), "walk view: neither");
    }

    /// [r42-look] (B18) No phantom city: from a camera high over the map a
    /// town whose ground is lost in the fog shows nothing, neither blocks nor
    /// windows; low over the land it still stands on the horizon, and one
    /// whose ground shows is drawn from anywhere.
    #[test]
    fn a_town_in_the_fog_goes_with_its_ground_seen_from_high_up() {
        let town = Vec3::new(9000.0, 20.0, 0.0);
        // The tour's cameras (hk_d40): 2,000 m out at 0.3 rad, 800 m at 0.4.
        for y in [2000.0 * 0.3f32.sin(), 800.0 * 0.4f32.sin(), 1000.0 * 0.35f32.sin(), 1500.0] {
            let level = on_horizon(Vec3::new(0.0, y, 0.0), town);
            assert!(level < 0.05, "eye {y} m up: {level}");
            assert!(town_look([0.5; 3], 1.0, 1.0, level, 1.0).0[3] < 0.05 && windows_seen(1.0, level) < 0.03);
        }
        let low = on_horizon(Vec3::new(0.0, 60.0, 0.0), town);
        assert!(low > 0.95 && town_look([0.5; 3], 1.0, 1.0, low, 1.0).0[3] > 0.85);
        assert_eq!(town_look([0.5; 3], 1.0, 0.0, 0.0, 1.0).0[3], 1.0, "its ground shows: drawn");
    }

    /// [r31-faraway] Lamps cut into squares keep every triangle, each with
    /// its own corners, in a fixed order.
    #[test]
    fn lamps_split_by_square_keep_every_triangle() {
        let mut m = MeshData::default();
        for x in [100.0, 1500.0, 2900.0, -700.0] {
            towns::light_dot(&mut m, Vec3::new(x, 10.0, 50.0), 3.0, [1.0, 0.5, 0.2]);
        }
        let cells = split_by_cell(&m, LAMP_CELL);
        assert_eq!(cells.len(), 4);
        assert_eq!(cells.iter().map(|(_, c)| c.indices.len()).sum::<usize>(), m.indices.len());
        assert_eq!(cells.iter().map(|(_, c)| c.positions.len()).sum::<usize>(), m.positions.len());
        for (mid, c) in &cells {
            assert!(c.positions.iter().all(|p| (p[0] - mid.x).abs() <= LAMP_CELL * 0.5 + 3.0));
            assert!(c.indices.iter().all(|&i| (i as usize) < c.positions.len()));
            assert_eq!(c.colors.len(), c.positions.len());
        }
        assert_eq!(split_by_cell(&m, LAMP_CELL).iter().map(|(p, _)| *p).collect::<Vec<_>>(), cells.iter().map(|(p, _)| *p).collect::<Vec<_>>());
    }

    #[test]
    fn centred_meshes_keep_their_world_positions() {
        let m = MeshData { positions: vec![[100.0, 0.0, 200.0], [300.0, 10.0, 400.0]], ..MeshData::default() };
        let (local, at) = centred(&m);
        assert_eq!(at, Vec3::new(200.0, 5.0, 300.0));
        for (a, b) in local.positions.iter().zip(&m.positions) {
            assert_eq!((Vec3::from(*a) + at).to_array(), *b);
        }
    }
}
