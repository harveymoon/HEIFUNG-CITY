//! Mesh conversion and spawning helpers shared by the renderers.
//!
//! [refactor/app] Split out of `render.rs`.

use super::*;

/// [r45-crew] What a mesh of surface `s` has to do with shadows: light neither
/// throws nor takes them, paint takes them like the ground it lies on.
pub(super) fn shadows_of(e: &mut EntityCommands, s: Surface) {
    if s.is_mark() {
        e.insert(NotShadowCaster);
    }
    if s.is_glow() {
        e.insert(NotShadowReceiver);
    }
}

/// Convert mesh data; lit meshes get tangents so normal maps work.
///
/// The CPU copy is dropped once the mesh is uploaded: nothing reads vertices
/// back, and the generated city is hundreds of megabytes of them. Vertex
/// colours stay `Float32x4` because that is the only format Bevy accepts for
/// `ATTRIBUTE_COLOR`, and the generators use values above 1 for emissive
/// surfaces anyway.
pub fn to_mesh(data: &MeshData, tangents: bool) -> Mesh {
    mesh_with_usage(data, tangents, RenderAssetUsages::RENDER_WORLD)
}

/// A mesh many entities share over the whole run (citizens, cars, signal
/// lamps). These keep their CPU copy: Bevy computes an entity's bounds from
/// the main-world mesh when the entity is spawned, and movers are spawned
/// long after the mesh was first uploaded.
/// [r16-speed] `to_mesh` for many meshes at once, on up to 8 threads (the
/// same meshes, in order): the ground's 841 tiles after a load each had
/// their tangents generated one after another on the frame.
pub(super) fn to_meshes(data: &[&MeshData], tangents: bool) -> Vec<Mesh> {
    par_map(data, 8, |m| to_mesh(m, tangents))
}

pub(super) use nd_procgen::par::par_map;

/// [r16-speed] Run `f` over `items` in up to 8 slices on as many threads
/// (in place; for work on the frame that is the same item by item, such
/// as lifting a big mesh's vertices onto the ground).
pub(super) fn par_slices<T: Send>(items: &mut [T], min: usize, f: impl Fn(&mut T) + Sync) {
    let threads = std::thread::available_parallelism().map_or(1, |t| t.get()).clamp(1, 8);
    if items.len() < min.max(2) || threads == 1 {
        items.iter_mut().for_each(&f);
        return;
    }
    let per = items.len().div_ceil(threads);
    let f = &f;
    std::thread::scope(|s| {
        for c in items.chunks_mut(per) {
            s.spawn(move || c.iter_mut().for_each(f));
        }
    });
}

pub(super) fn shared_mesh(data: &MeshData, tangents: bool) -> Mesh {
    mesh_with_usage(data, tangents, RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD)
}

/// [r45-cars] A part of a vehicle, which is drawn without tangents: corners
/// that are alike are one (half of a truck's).
pub(super) fn vehicle_mesh(data: &MeshData, usage: RenderAssetUsages) -> Mesh {
    let mut data = data.clone();
    data.weld();
    mesh_with_usage(&data, false, usage)
}

pub(super) fn mesh_with_usage(data: &MeshData, tangents: bool, usage: RenderAssetUsages) -> Mesh {
    // (The engine cuts all of a mesh to the shortest of its lists.)
    debug_assert!([data.normals.len(), data.colors.len(), data.uvs.len()].iter().all(|n| *n == data.positions.len()), "a mesh with corners that lack something");
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, usage)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, data.positions.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, data.colors.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs.clone())
        .with_inserted_indices(Indices::U32(data.indices.clone()));
    // [r12-grime] The weathering channel, as the second UV set.
    if !data.aux.is_empty() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, data.aux_full());
    }
    if tangents {
        if data.tangents.len() == data.positions.len() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, data.tangents.clone());
        } else if !data.indices.is_empty() {
            let _ = mesh.generate_tangents();
        }
    }
    non_empty(mesh)
}

/// A mesh with something to upload: an empty one becomes one zero-area
/// triangle at the origin with the same attributes (so the same pipeline).
///
/// Bevy's mesh allocator (0.19) skips allocating a mesh with no vertices
/// but still copies its (empty) data, logging "Use-after-free: attempted to
/// copy element data for an unallocated key" for its vertices and again for
/// its indices every time such a mesh is extracted. Harmless (nothing is
/// freed), but it hid the real cause of BH-18 for a round. Every mesh the
/// renderer builds from data that may come out empty goes through here.
pub(super) fn non_empty(mut mesh: Mesh) -> Mesh {
    use bevy::mesh::VertexAttributeValues as V;
    if mesh.count_vertices() > 0 && mesh.indices().is_none_or(|i| !i.is_empty()) {
        return mesh;
    }
    let attrs: Vec<_> = mesh.attributes().map(|(a, v)| (a.clone(), v.clone())).collect();
    for (a, v) in attrs {
        let three = match v {
            V::Float32(_) => V::Float32(vec![0.0; 3]),
            V::Float32x2(_) => V::Float32x2(vec![[0.0; 2]; 3]),
            V::Float32x3(_) => V::Float32x3(vec![[0.0; 3]; 3]),
            V::Float32x4(_) => V::Float32x4(vec![[0.0; 4]; 3]),
            V::Uint32(_) => V::Uint32(vec![0; 3]),
            V::Uint16x4(_) => V::Uint16x4(vec![[0; 4]; 3]),
            V::Unorm8x4(_) => V::Unorm8x4(vec![[0; 4]; 3]),
            other => {
                // A format the renderer does not use: drop the attribute
                // rather than leave a mesh with mismatched lengths.
                debug_assert!(false, "non_empty: unexpected attribute format {:?}", other.len());
                mesh.remove_attribute(a.id);
                continue;
            }
        };
        mesh.insert_attribute(a, three);
    }
    mesh.insert_indices(Indices::U32(vec![0, 1, 2]));
    mesh
}

pub(super) fn rgba(c: [f32; 3]) -> [f32; 4] {
    [c[0], c[1], c[2], 1.0]
}

pub(super) fn scale(c: [f32; 3], k: f32) -> [f32; 4] {
    [c[0] * k, c[1] * k, c[2] * k, 1.0]
}

/// [r31-faraway] A mesh's triangles sorted into squares `cell` meters wide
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
                if let Some(t) = m.tangents.get(i as usize) {
                    out.tangents.push(*t);
                }
                if !m.aux.is_empty() {
                    out.aux.push(m.aux.get(i as usize).copied().unwrap_or_default());
                }
                j
            });
            out.indices.push(j);
        }
    }
    cells.into_iter().map(|((x, z), (m, _))| (SVec2::new((x as f32 + 0.5) * cell, (z as f32 + 0.5) * cell), m)).collect()
}

/// The box round some meshes (None: they have no vertex).
fn bounds<'a>(meshes: impl Iterator<Item = &'a MeshData>) -> Option<(Vec3, Vec3)> {
    meshes.flat_map(|m| &m.positions).map(|p| Vec3::from(*p)).fold(None, |b: Option<(Vec3, Vec3)>, p| Some(b.map_or((p, p), |(lo, hi)| (lo.min(p), hi.max(p)))))
}

/// [r45-near] A detail layer spread wider than this (meters) is cut into
/// squares this wide.
const DETAIL_PIECE: f32 = 128.0;

/// [r45-near] A detail layer of `geo` in pieces to draw: where each stands
/// (its own middle), and its surfaces' meshes about that point.
///
/// Bevy measures a mesh's fade from the mesh's origin. With the world's as
/// theirs, the window frames, sills, rails, tanks and cables of the whole
/// city faded by the camera's distance from the middle of the map: 320 m out
/// from there no near detail was drawn on anything, 700 m out no detail at
/// all, wherever the camera stood. And what lies far apart in one geometry
/// (the jetties of a whole city, a mile of street) fades part by part.
pub(super) fn detail_pieces(geo: &Geometry, lod: nd_procgen::Lod) -> Vec<(Vec3, Vec<(Surface, MeshData)>)> {
    let layer = || geo.detail_iter(lod);
    let Some((lo, hi)) = bounds(layer().map(|(_, m)| m)) else { return Vec::new() };
    let pieces: Vec<Vec<(Surface, MeshData)>> = if (hi.x - lo.x).max(hi.z - lo.z) <= DETAIL_PIECE {
        vec![layer().map(|(s, m)| (s, m.clone())).collect()]
    } else {
        let mut squares: std::collections::BTreeMap<(i32, i32), Vec<(Surface, MeshData)>> = Default::default();
        for (s, m) in layer() {
            for (mid, part) in split_by_cell(m, DETAIL_PIECE) {
                squares.entry((mid.x.floor() as i32, mid.y.floor() as i32)).or_default().push((s, part));
            }
        }
        squares.into_values().collect()
    };
    pieces
        .into_iter()
        .filter_map(|mut parts| {
            let (lo, hi) = bounds(parts.iter().map(|(_, m)| m))?;
            let at = (lo + hi) * 0.5;
            parts.iter_mut().for_each(|(s, m)| super::far_lod::offset(*s, m, at));
            Some((at, parts))
        })
        .collect()
}

/// Spawn a geometry in world coordinates (`cell_jobs::geometry_meshes`), its
/// meshes made here and now.
pub(super) fn spawn_geometry<T: Component + Clone>(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, geo: &Geometry, tag: T) -> Vec<Entity> {
    super::cell_jobs::spawn_meshes(commands, meshes, mats, super::cell_jobs::geometry_meshes(geo), tag)
}

/// [r19-photo] [`spawn_geometry`], and the base meshes of the open ground
/// (dirt, lawn) wear their weathering material: [r36-tex] for the ground's
/// blend of texture sets (`weathering::ground_blend`). The macro variation
/// this was for (lawn, paving, stone too) is in every surface's own
/// material now (`materials::surface_code`).
pub(super) fn spawn_meshes_varied<T: Component + Clone>(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, ready: Vec<super::cell_jobs::ReadyMesh>, tag: T) -> Vec<Entity> {
    let kinds: Vec<_> = ready.iter().map(|m| (m.surface, m.lod)).collect();
    let ents = super::cell_jobs::spawn_meshes(commands, meshes, mats, ready, tag);
    for ((s, lod), &e) in kinds.into_iter().zip(&ents) {
        if lod == nd_procgen::Lod::Base && super::weathering::ground_kind(s) > 0.0 {
            commands.entity(e).insert(super::weathering::Weathered(s));
        }
    }
    ents
}

/// [r13-detail] The `VisibilityRange` of a shared detail band
/// ([`nd_procgen::DetailBand`]): drawn, and casting shadows, only within
/// its range of the camera, fading out over its last part. Measured to the
/// mesh's origin, by Bevy's culling and by its shader alike: a prop's foot,
/// the middle of a piece of a merged layer ([`detail_pieces`]).
pub(super) fn band_range(band: nd_procgen::DetailBand) -> VisibilityRange {
    VisibilityRange { start_margin: 0.0..0.0, end_margin: band.fade(), use_aabb: false }
}

/// [r10-chunk-hitch] The distance range a geometry detail layer is drawn
/// within: its band's ([`band_range`]).
pub(super) fn detail_range(lod: nd_procgen::Lod) -> VisibilityRange {
    band_range(nd_procgen::DetailBand::of(lod).unwrap_or(nd_procgen::DetailBand::Mid))
}

/// Spawn a glow-surface mesh: unlit, no shadows either way.
pub(super) fn spawn_glow<T: Component>(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, data: &MeshData, tag: T) {
    commands.spawn((Mesh3d(meshes.add(to_mesh(data, false))), MeshMaterial3d(mats.glow()), Transform::IDENTITY, NotShadowCaster, NotShadowReceiver, tag));
}

/// Spawn a translucent overlay mesh (heat map, haze): no shadows either way.
pub(super) fn spawn_overlay<T: Component>(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, data: &MeshData, tag: T) {
    commands.spawn((Mesh3d(meshes.add(to_mesh(data, false))), MeshMaterial3d(mats.overlay.clone()), Transform::IDENTITY, NotShadowCaster, NotShadowReceiver, tag));
}

/// [island-lots] `pts` with points added along every leg longer than
/// `step`, so a line lifted onto the ground vertex by vertex follows it.
pub(super) fn densify(pts: &[SVec2], step: f32) -> Vec<SVec2> {
    let mut out = Vec::with_capacity(pts.len());
    for (k, &p) in pts.iter().enumerate() {
        if k > 0 {
            let a = pts[k - 1];
            let n = (a.distance(p) / step).floor() as usize;
            for i in 1..=n.min(256) {
                out.push(a.lerp(p, i as f32 / (n + 1) as f32));
            }
        }
        out.push(p);
    }
    out
}

/// Hash helper for change detection on generated geometry inputs.
pub(super) fn hash_f32s<H: Hasher>(h: &mut H, pts: impl IntoIterator<Item = SVec2>) {
    for p in pts {
        p.x.to_bits().hash(h);
        p.y.to_bits().hash(h);
    }
}

/// Terrain extents follow the buildable square: the hills start a little
/// past the edge of the city and the mesh reaches twice as far out.
pub(super) fn terrain_config(w: &World) -> TerrainConfig {
    let half = w.config.half_extent;
    // On a landscape the scatter is generated flat and set on the ground
    // by `lift_spawned`, so it must not carry the old hills itself.
    let hill_height = if w.landscape.is_flat() { TerrainConfig::default().hill_height } else { 0.0 };
    // The flat map's roads lie at zero: the hills are levelled along those
    // running out of the city (the highway, the trunk, roads off the map).
    let corridors = if w.landscape.is_flat() { far::far_ways(w) } else { Vec::new() };
    TerrainConfig { half_size: half * 2.0, basin_radius: half + 100.0, hill_height, corridors, ..TerrainConfig::default() }
}

pub(super) fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let mut d = b - a;
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    a + d * t
}

pub(super) fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub(super) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::super::cell_jobs::geometry_meshes;
    use super::*;
    use nd_procgen::Lod;

    /// Two boxes of near detail either side of a wall, all about `at`.
    fn wall_with_sills(at: Vec3) -> Geometry {
        let mut g = Geometry::default();
        g.part(Surface::Concrete).boxed(at, Vec3::splat(20.0), 0.0, [1.0; 4]);
        g.lod(Lod::Near, |g| {
            g.part(Surface::Metal).boxed(at + Vec3::X * 11.0, Vec3::ONE, 0.0, [1.0; 4]);
            g.part(Surface::Panel).boxed(at - Vec3::X * 11.0, Vec3::ONE, 0.0, [1.0; 4]);
        });
        g
    }

    /// The vertices of a mesh that stands at `at`, in the world.
    fn placed(mesh: &Mesh, at: Vec3) -> Vec<Vec3> {
        let p = mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|a| a.as_float3()).expect("positions");
        p.iter().map(|p| Vec3::from(*p) + at).collect()
    }

    /// [r45-near] A detail layer's meshes stand about the layer's own middle,
    /// where Bevy measures their fade from (all its surfaces together). About
    /// the world's middle, the sills and rails of a building 1.1 km out were
    /// faded away for a camera right in front of it.
    #[test]
    fn a_detail_layer_fades_from_its_own_middle() {
        let at = Vec3::new(900.0, 12.0, -700.0);
        let ready = geometry_meshes(&wall_with_sills(at));
        let (base, detail): (Vec<_>, Vec<_>) = ready.iter().partition(|m| m.lod == Lod::Base);
        assert_eq!((base.len(), detail.len()), (1, 2));
        assert_eq!(base[0].at, Vec3::ZERO, "what never fades stays in world coordinates");
        for m in &detail {
            assert!(m.at.distance(at) < 0.01, "{:?} stands at {:?}", m.surface, m.at);
            let side = if m.surface == Surface::Metal { 11.0 } else { -11.0 };
            assert!(placed(&m.mesh, m.at).iter().all(|p| p.distance(at + Vec3::X * side) < 1.0), "and is drawn where it was");
        }
        for lod in Lod::DETAIL {
            assert!(!detail_range(lod).use_aabb, "Bevy's culling measures from where its shader does");
        }
    }

    /// [r45-near] What lies far apart in one geometry (the jetties of a whole
    /// city) is cut into squares, each fading by its own distance; nothing is
    /// lost or moved, and a leaf still knows its plant.
    #[test]
    fn a_detail_layer_spread_wide_fades_part_by_part() {
        let ends = [Vec3::new(-1200.0, 3.0, 40.0), Vec3::new(-1150.0, 3.0, 44.0), Vec3::new(1300.0, 9.0, -800.0)];
        let mut g = Geometry::default();
        for at in ends {
            g.append(&wall_with_sills(at));
            g.lod(Lod::Near, |g| {
                let m = g.part(Surface::Leaves);
                let from = m.positions.len();
                m.boxed(at + Vec3::Y * 4.0, Vec3::ONE, 0.0, [1.0; 4]);
                m.set_aux(from, [at.x, at.z]);
            });
        }
        let pieces = detail_pieces(&g, Lod::Near);
        let vertices = |g: &Geometry| g.detail_iter(Lod::Near).map(|(_, m)| m.indices.len()).sum::<usize>();
        assert_eq!(pieces.iter().flat_map(|(_, p)| p).map(|(_, m)| m.indices.len()).sum::<usize>(), vertices(&g), "every triangle, once");
        assert!(pieces.len() >= 2);
        for (at, parts) in &pieces {
            for (s, m) in parts {
                assert!(m.positions.iter().all(|p| Vec3::from(*p).length() < DETAIL_PIECE), "{s:?} of the piece at {at:?} reaches too far");
                assert_eq!((m.normals.len(), m.colors.len(), m.uvs.len(), m.tangents.len()), (m.positions.len(), m.positions.len(), m.positions.len(), m.positions.len()));
                for (p, plant) in m.positions.iter().zip(&m.aux).filter(|_| *s == Surface::Leaves) {
                    let (p, plant) = (Vec3::from(*p) + *at, Vec3::new(plant[0] + at.x, 0.0, plant[1] + at.z));
                    assert!(ends.iter().any(|e| (e.x - plant.x).hypot(e.z - plant.z) < 0.01 && (p - *e).length() < 6.0), "a leaf at {p:?} takes itself for one of the plant at {plant:?}");
                }
            }
        }
    }

    /// [r40-view] An empty mesh (Bevy logs a "Use-after-free" for each) is
    /// one zero-area triangle with the same attributes, whatever builder
    /// made it; a real mesh is left as it is.
    #[test]
    fn empty_meshes_upload_a_degenerate_triangle() {
        let ids = |m: &Mesh| m.attributes().map(|(a, _)| a.id).collect::<Vec<_>>();
        let full = to_mesh(&MeshData { positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], normals: vec![[0.0, 1.0, 0.0]; 3], colors: vec![[1.0; 4]; 3], uvs: vec![[0.0; 2]; 3], indices: vec![0, 1, 2], ..default() }, true);
        let empty = to_mesh(&MeshData::default(), true);
        assert_eq!(ids(&empty), ids(&full), "the same vertex layout, so the same pipeline");
        for m in [&full, &empty] {
            assert_eq!(m.count_vertices(), 3);
            assert_eq!(m.indices().map(|i| i.len()), Some(3));
        }
        let mut bare = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        bare.insert_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new());
        bare.insert_attribute(Mesh::ATTRIBUTE_UV_1, Vec::<[f32; 2]>::new());
        bare.insert_indices(Indices::U32(vec![]));
        let bare = non_empty(bare);
        assert_eq!((bare.count_vertices(), bare.get_vertex_buffer_size() > 0, bare.get_index_buffer_bytes().map(|b| b.len())), (3, true, Some(12)));
    }
}
