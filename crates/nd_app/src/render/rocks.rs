//! [r34-wild] Rock formations on the open land (`nd_procgen::terrain::rocks`):
//! talus, boulder piles, tors, hoodoos, buttes, domes and lone rocks.
//!
//! Instanced: every piece is an entity holding one of a handful of shared
//! unit meshes (five shapes, two levels of detail) and one of four rock
//! materials, so Bevy draws each mesh-and-material pair as one instanced
//! batch. LOD by tile ([`ROCK_TILE`]): within [`ROCK_NEAR`] of the camera a
//! tile shows its full pieces (casting shadows), beyond that the coarse
//! meshes of its pieces big enough to see ([`FAR_MIN`]), out to
//! [`ROCK_FAR`]. Nature detail Off hides them, as it hides the forests.

use super::ground::{Corridors, ZoneBins};
use super::*;
use nd_procgen::terrain::rocks::{formation_counts, place_rocks, rock_candidates, unit_mesh, RockShape, RockSpot, RockTone};

const ROCK_TILE: f32 = 240.0;
const ROCK_NEAR: f32 = 420.0;
const ROCK_FAR: f32 = 2600.0;
/// Pieces smaller than this (m tall) are left out of the far level.
const FAR_MIN: f32 = 3.0;
/// [r37-wild] (item 32) Rocks keep this far past a way's cleared corridor
/// (the trees' rule, `ground::Corridors`: the corridor and
/// `vegetation::ROAD_MARGIN`), a pile being wider than a trunk. A flat 14 m
/// from the centre line before, so a boulder could sit on a wide avenue's
/// pavement.
const ROCK_ROAD_EXTRA: f32 = 4.0;

#[derive(Resource, Default)]
pub(super) struct RockRender {
    signature: Option<(u64, usize, u64, u64, u64, u64)>,
    /// [shape][0 near, 1 far].
    meshes: Option<Vec<[Handle<Mesh>; 2]>>,
    mats: Vec<Handle<StandardMaterial>>,
    /// Each tile drawn: a hash of its pieces and its near and far parents,
    /// so an edit respawns only the tiles whose rocks changed.
    tiles: HashMap<(i32, i32), (u64, [Entity; 2])>,
    /// Every formation the land holds before anything is cleared (the
    /// slow scan of the whole map), kept for its (game, seed, land version,
    /// half): a road or lot edit only re-tests these against the clear
    /// ground.
    candidates: Option<((u64, u64, u64, u32), Vec<RockSpot>)>,
}

/// A tile's pieces at one level of detail (the parent of its pieces).
#[derive(Component)]
pub(super) struct RockTile {
    key: (i32, i32),
    far: bool,
}

/// The ground distance from the camera to a tile square (camera height
/// counting 0.8, as the forests measure).
fn tile_dist(cam: Vec3, key: (i32, i32)) -> f32 {
    let lo = SVec2::new(key.0 as f32, key.1 as f32) * ROCK_TILE;
    let q = SVec2::new(cam.x, cam.z).clamp(lo, lo + SVec2::splat(ROCK_TILE));
    (SVec2::new(cam.x, cam.z).distance(q).powi(2) + (cam.y.max(0.0) * 0.8).powi(2)).sqrt()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_rocks(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    sim: Res<Sim>,
    mut st: ResMut<RockRender>,
    mut stats: ResMut<RenderStats>,
    mut cleared_key: Local<(u64, u64)>,
) {
    let w = &sim.world;
    let stamp = w.cleared_ground_stamp();
    if cleared_key.0 != stamp || cleared_key.1 == 0 {
        *cleared_key = (stamp, w.cleared_ground_key() | 1);
    }
    let signature = (w.roads.version, w.zones.len(), w.landscape.version(), cleared_key.1, w.ground.version(), w.lots.len() as u64);
    if st.signature == Some(signature) && !sim.full_rebuild {
        return;
    }
    let _t = crate::frame_stats::span("sync_rocks");
    st.signature = Some(signature);
    if st.meshes.is_none() {
        st.meshes = Some(RockShape::ALL.iter().map(|s| [meshes.add(shared_mesh(&unit_mesh(*s, false), false)), meshes.add(shared_mesh(&unit_mesh(*s, true), false))]).collect());
        st.mats = RockTone::ALL
            .iter()
            .map(|t| {
                let c = t.rgb();
                materials.add(StandardMaterial { base_color: Color::linear_rgb(c[0], c[1], c[2]), perceptual_roughness: 0.95, reflectance: 0.2, ..default() })
            })
            .collect();
    }
    if w.landscape.is_flat() || sim.full_rebuild {
        for (_, (_, ents)) in st.tiles.drain() {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
    }
    if w.landscape.is_flat() {
        stats.rocks = [0; 4];
        return;
    }
    // Open land only: off the roads, out of the zones and the cleared
    // grounds, but inside a nature park (left as it lies) off its trails.
    let half = w.landscape.land_half();
    let ways = Corridors::new(&w.roads, ROCK_ROAD_EXTRA, half);
    let cleared = w.cleared_ground();
    let zones: Vec<(SVec2, SVec2, &[SVec2])> = w
        .zones
        .values()
        .map(|z| z.polygon.as_slice())
        .chain(cleared.iter().map(|p| p.as_slice()))
        .filter(|poly| !poly.is_empty())
        .map(|poly| (poly.iter().copied().fold(SVec2::splat(f32::MAX), SVec2::min), poly.iter().copied().fold(SVec2::splat(f32::MIN), SVec2::max), poly))
        .collect();
    let bins = ZoneBins::new(&zones, half, 0.0);
    let wild: Vec<(&[SVec2], Vec<&[SVec2]>)> = w.lots.values().filter(|l| nd_sim::parks::ParkKind::wild_lot(l) && l.building.is_some()).map(|l| (l.polygon.as_slice(), l.park.as_ref().map(|p| p.paths.iter().map(|v| v.as_slice()).collect()).unwrap_or_default())).collect();
    let clear = |p: SVec2| {
        if ways.inside(p) {
            return false;
        }
        if let Some((_, paths)) = wild.iter().find(|(poly, _)| nd_sim::zoning::point_in_polygon(p, poly)) {
            return paths.iter().all(|path| path.windows(2).all(|s| nd_sim::roads::project_on_segment(p, s[0], s[1]).1.distance(p) > 7.0));
        }
        !bins.at(p).iter().any(|&i| {
            let (lo, hi, poly) = &zones[i as usize];
            p.x >= lo.x - 4.0 && p.x <= hi.x + 4.0 && p.y >= lo.y - 4.0 && p.y <= hi.y + 4.0 && (nd_sim::zoning::point_in_polygon(p, poly) || nd_sim::geom::distance_to_outline(p, poly) < 4.0)
        })
    };
    // [r43-land] The ground as drawn: the gullies are cut into the mesh.
    let drawn = nd_procgen::drawn_ground::current(w);
    let draw_y = |p: SVec2| drawn.as_ref().map_or_else(|| w.ground_height(p), |d| d.height(w, p));
    let cand_key = (sim.generation, w.config.seed, w.landscape.version(), (half - 20.0).to_bits());
    if st.candidates.as_ref().is_none_or(|(k, _)| *k != cand_key) {
        let _c = crate::frame_stats::span("rock_candidates");
        st.candidates = Some((cand_key, rock_candidates(w.config.seed, &w.landscape, half - 20.0)));
        stats.rock_runs[1] += 1;
    }
    stats.rock_runs[0] += 1;
    let spots = place_rocks(st.candidates.as_ref().map_or(&[][..], |(_, v)| v.as_slice()), &clear, &draw_y);
    let mut tiles: HashMap<(i32, i32), Vec<&nd_procgen::terrain::rocks::RockPiece>> = HashMap::new();
    let mut pieces = 0;
    for s in &spots {
        let key = ((s.p.x / ROCK_TILE).floor() as i32, (s.p.y / ROCK_TILE).floor() as i32);
        let v = tiles.entry(key).or_default();
        for p in &s.pieces {
            v.push(p);
            pieces += 1;
        }
    }
    let hash_of = |v: &[&nd_procgen::terrain::rocks::RockPiece]| {
        let mut h = DefaultHasher::new();
        for p in v {
            (p.at.x.to_bits(), p.at.y.to_bits(), p.at.z.to_bits(), p.scale.y.to_bits(), p.shape.index(), p.tone.index()).hash(&mut h);
        }
        h.finish()
    };
    // Tiles gone or changed are despawned; unchanged ones kept.
    let hashes: HashMap<(i32, i32), u64> = tiles.iter().map(|(k, v)| (*k, hash_of(v))).collect();
    let stale: Vec<(i32, i32)> = st.tiles.iter().filter(|(k, (h, _))| hashes.get(*k) != Some(h)).map(|(k, _)| *k).collect();
    for k in stale {
        if let Some((_, ents)) = st.tiles.remove(&k) {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
    }
    let Some(unit) = st.meshes.clone() else { return };
    let mats = st.mats.clone();
    let mut keys: Vec<(i32, i32)> = tiles.keys().copied().filter(|k| !st.tiles.contains_key(k)).collect();
    keys.sort_unstable();
    let far_n = tiles.values().flat_map(|v| v.iter()).filter(|p| p.scale.y >= FAR_MIN).count();
    for key in keys {
        let list = &tiles[&key];
        let mut ents = [Entity::PLACEHOLDER; 2];
        for far in [false, true] {
            let mut parent = commands.spawn((Transform::IDENTITY, Visibility::Hidden, RockTile { key, far }));
            if far {
                parent.insert(NotShadowCaster);
            }
            parent.with_children(|c| {
                for p in list.iter().filter(|p| !far || p.scale.y >= FAR_MIN) {
                    let t = Transform { translation: Vec3::new(p.at.x, p.at.y, p.at.z), rotation: Quat::from_rotation_y(-p.yaw) * Quat::from_rotation_x(p.tilt), scale: p.scale };
                    let mut e = c.spawn((Mesh3d(unit[p.shape.index()][far as usize].clone()), MeshMaterial3d(mats[p.tone.index()].clone()), t));
                    if far {
                        e.insert(NotShadowCaster);
                    }
                }
            });
            ents[far as usize] = parent.id();
        }
        st.tiles.insert(key, (hashes[&key], ents));
    }
    let counts = formation_counts(&spots);
    // A few of each kind's places, for the API (pictures, checks).
    let mut samples: Vec<(String, [f32; 2])> = Vec::new();
    for s in &spots {
        let k = format!("{:?}", s.formation);
        if samples.iter().filter(|x| x.0 == k).count() < 4 {
            samples.push((k, [s.p.x, s.p.y]));
        }
    }
    stats.rock_samples = samples;
    stats.rocks = [spots.len(), pieces, far_n, tiles.len()];
    stats.rock_kinds = counts.iter().map(|(k, n)| (format!("{k:?}"), *n)).collect();
}

/// Which level of each tile shows (per frame: a distance per tile parent).
pub(super) fn rocks_lod(sim: Res<Sim>, camera: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>, lighting: Res<Lighting>, mut tiles: Query<(&RockTile, &mut Visibility)>) {
    let Some(mut cam) = camera.iter().next().map(|t| t.translation()) else { return };
    // The camera's height over the ground under it, not over sea level:
    // on a high site (Joshua Tree's desert at 1,200 m) every tile counted
    // as far and only the coarse rocks showed, even close up.
    cam.y -= sim.world.ground_height(SVec2::new(cam.x, cam.z));
    let off = lighting.nature == NatureDetail::Off;
    for (t, mut vis) in tiles.iter_mut() {
        let d = tile_dist(cam, t.key);
        let show = !off && if t.far { (ROCK_NEAR..ROCK_FAR).contains(&d) } else { d < ROCK_NEAR };
        vis.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_is_near_or_far_never_both() {
        for &(x, y, z) in &[(0.0, 50.0, 0.0), (900.0, 300.0, -400.0), (-2000.0, 80.0, 100.0)] {
            let cam = Vec3::new(x, y, z);
            for i in -10..10 {
                for j in -10..10 {
                    let d = tile_dist(cam, (i, j));
                    assert!(!(d < ROCK_NEAR && (ROCK_NEAR..ROCK_FAR).contains(&d)));
                }
            }
        }
    }
}
