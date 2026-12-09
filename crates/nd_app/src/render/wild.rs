//! [r34-wild] The wild drawn live (`nd_sim::wild`): the campgrounds' pitch
//! pads and fire rings, tents and camper vans at the taken pitches, the
//! campfires at night (a small flame and a warm light, out by morning, none
//! on a ban day); the National Parks' visitor centre, car park, lookouts and
//! cabins; brush fires (flames over the burning cells, a smoke column),
//! the burnt ground and the burnt snags left standing on it.

use super::*;
use nd_sim::wild::{Wild, BURN_CELL};

#[derive(Component, Clone)]
pub(super) struct WildStatic;
#[derive(Component, Clone)]
pub(super) struct WildCamps;
#[derive(Component)]
pub(super) struct WildFlame;
#[derive(Component)]
pub(super) struct WildLight;
#[derive(Component)]
pub(super) struct WildSmoke;

#[derive(Resource, Default)]
pub(super) struct WildRender {
    static_key: Option<u64>,
    camps_key: Option<u64>,
    flame: Option<(Handle<Mesh>, Handle<StandardMaterial>, Handle<Mesh>, Handle<StandardMaterial>)>,
    flames: Vec<Entity>,
    smokes: Vec<Entity>,
    lights: Vec<Entity>,
}

/// Campfire lights at most (the nearest to the camera).
const MAX_LIGHTS: usize = 10;
/// Campfires and fire cells drawn within this of the camera.
const FIRE_REACH: f32 = 1600.0;

fn rgb4(c: [f32; 3]) -> [f32; 4] {
    [c[0], c[1], c[2], 1.0]
}

/// A flat patch following the ground: `n` by `n` quads over a square of
/// side `size` centred at `c`, `lift` above the ground.
fn ground_patch(m: &mut MeshData, w: &World, c: SVec2, size: f32, n: usize, lift: f32, col: [f32; 4]) {
    ground_patch_at(m, w, None, c, size, n, lift, col)
}

/// [`ground_patch`] on a level pad at `pad` (a campground's lot), or on
/// the ground with None.
#[allow(clippy::too_many_arguments)]
fn ground_patch_at(m: &mut MeshData, w: &World, pad: Option<f32>, c: SVec2, size: f32, n: usize, lift: f32, col: [f32; 4]) {
    let base = m.positions.len() as u32;
    for j in 0..=n {
        for i in 0..=n {
            let p = c + SVec2::new((i as f32 / n as f32 - 0.5) * size, (j as f32 / n as f32 - 0.5) * size);
            m.positions.push([p.x, pad.unwrap_or_else(|| w.ground_height(p)) + lift, p.y]);
            m.normals.push([0.0, 1.0, 0.0]);
            m.colors.push(col);
            m.uvs.push([p.x, -p.y]);
            m.tangents.push([1.0, 0.0, 0.0, 1.0]);
        }
    }
    let row = (n + 1) as u32;
    for j in 0..n as u32 {
        for i in 0..n as u32 {
            let a = base + j * row + i;
            m.indices.extend_from_slice(&[a, a + row, a + 1, a + 1, a + row, a + row + 1]);
        }
    }
}

fn static_key(w: &World) -> u64 {
    let mut h = DefaultHasher::new();
    for (b, c) in &w.wild.campgrounds {
        (b, c.pitches.len()).hash(&mut h);
    }
    for (b, p) in &w.wild.parks {
        (b, p.lookouts.len(), p.cabins.len(), p.lots.len()).hash(&mut h);
        p.visitor_centre.map(|v| (v.0.x.to_bits(), v.0.y.to_bits())).hash(&mut h);
    }
    w.wild.burnt.len().hash(&mut h);
    (w.clock.day() / 15).hash(&mut h);
    w.ground.version().hash(&mut h);
    h.finish()
}

/// The height a campground's things stand at: its lot's pad (the
/// campground's own building is raised to it), else the ground.
fn camp_pad(w: &World, b: nd_sim::BuildingId) -> Option<f32> {
    w.buildings.get(b).map(|x| w.lot_pad(x.lot))
}

/// The pads, rings, park buildings, burnt ground and snags.
fn static_geometry(w: &World, pal: &nd_procgen::palette::Palette) -> Geometry {
    let mut g = Geometry::default();
    let gravel = rgb4([0.30, 0.28, 0.25]);
    let stone = rgb4([0.22, 0.21, 0.2]);
    let timber = rgb4([0.33, 0.23, 0.15]);
    let roof = rgb4([0.16, 0.17, 0.16]);
    let yv = |p: SVec2| w.ground_height(p);
    for (&b, c) in &w.wild.campgrounds {
        let pad = camp_pad(w, b);
        let yv = |p: SVec2| pad.unwrap_or_else(|| w.ground_height(p));
        for p in &c.pitches {
            let size = if p.camper { 8.0 } else { 6.5 };
            ground_patch_at(g.part(Surface::Dirt), w, pad, p.at, size, 2, 0.06, gravel);
            // The fire ring beside it, and a picnic table.
            let f = p.at + SVec2::from_angle(p.facing) * 3.5;
            let y = yv(f);
            for k in 0..8 {
                let a = k as f32 / 8.0 * std::f32::consts::TAU;
                let q = f + SVec2::from_angle(a) * 0.6;
                g.part(Surface::Stone).boxed(Vec3::new(q.x, y + 0.1, q.y), Vec3::new(0.28, 0.22, 0.2), a, stone);
            }
            let t = p.at + SVec2::from_angle(p.facing + 1.7) * 3.0;
            let ty = yv(t);
            g.part(Surface::Wood).boxed(Vec3::new(t.x, ty + 0.75, t.y), Vec3::new(1.8, 0.06, 0.8), p.facing, timber);
            g.part(Surface::Wood).boxed(Vec3::new(t.x, ty + 0.38, t.y), Vec3::new(1.6, 0.7, 0.1), p.facing, timber);
        }
    }
    for p in w.wild.parks.values() {
        if let Some((at, yaw)) = p.visitor_centre {
            // A long low timber-and-stone hall under a deep roof.
            let y = yv(at);
            g.part(Surface::Stone).boxed(Vec3::new(at.x, y + 0.6, at.y), Vec3::new(22.0, 1.2, 11.0), yaw, rgb4([0.36, 0.34, 0.31]));
            g.part(Surface::Wood).boxed(Vec3::new(at.x, y + 2.9, at.y), Vec3::new(21.0, 3.4, 10.0), yaw, timber);
            g.part(Surface::Metal).boxed(Vec3::new(at.x, y + 4.9, at.y), Vec3::new(25.0, 0.4, 14.0), yaw, roof);
            let front = at + SVec2::from_angle(yaw) * 5.05;
            g.part(Surface::Glow).boxed(Vec3::new(front.x, y + 2.6, front.y), Vec3::new(0.05, 1.4, 8.0), yaw, [1.0, 0.75, 0.42, 1.0]);
        }
        if let Some((at, yaw)) = p.car_park {
            ground_patch(g.part(Surface::Asphalt), w, at, 26.0, 4, 0.07, rgb4(mul3(pal.asphalt, 1.1)));
            let y = yv(at) + 0.1;
            for k in 0..6 {
                let q = at + SVec2::from_angle(yaw + std::f32::consts::FRAC_PI_2) * (k as f32 * 3.0 - 7.5);
                g.part(Surface::Matte).boxed(Vec3::new(q.x, y, q.y), Vec3::new(5.0, 0.02, 0.12), yaw, [0.8, 0.8, 0.75, 1.0]);
            }
        }
        for &(at, yaw) in &p.lookouts {
            // A timber deck on posts with a rail, and a viewer on a stand.
            let y = yv(at);
            for (dx, dz) in [(-2.5, -2.5), (2.5, -2.5), (2.5, 2.5), (-2.5, 2.5)] {
                let q = at + SVec2::new(dx, dz);
                g.part(Surface::Wood).boxed(Vec3::new(q.x, yv(q) + 0.6, q.y), Vec3::new(0.25, 1.4, 0.25), 0.0, timber);
            }
            g.part(Surface::Wood).boxed(Vec3::new(at.x, y + 1.2, at.y), Vec3::new(6.0, 0.18, 6.0), yaw, timber);
            for k in 0..4 {
                let a = yaw + k as f32 * std::f32::consts::FRAC_PI_2;
                let q = at + SVec2::from_angle(a) * 2.9;
                g.part(Surface::Wood).boxed(Vec3::new(q.x, y + 2.2, q.y), Vec3::new(0.1, 0.1, 5.9), a, timber);
            }
            let v = at + SVec2::from_angle(yaw) * 2.2;
            g.part(Surface::Matte).boxed(Vec3::new(v.x, y + 1.85, v.y), Vec3::new(0.12, 1.1, 0.12), 0.0, [0.2, 0.22, 0.24, 1.0]);
            g.part(Surface::Matte).boxed(Vec3::new(v.x, y + 2.45, v.y), Vec3::new(0.6, 0.22, 0.25), yaw, [0.25, 0.4, 0.3, 1.0]);
        }
        for &(at, yaw) in &p.cabins {
            // A log cabin with a pitched roof and a lit window.
            let y = yv(at);
            g.part(Surface::Wood).boxed(Vec3::new(at.x, y + 1.4, at.y), Vec3::new(6.5, 2.8, 5.0), yaw, mul4(timber, 1.1));
            let along = SVec2::from_angle(yaw);
            let side = along.perp();
            let ridge_y = y + 4.4;
            let eave_y = y + 2.7;
            let corner = |s: f32, t: f32, yy: f32| Vec3::new(at.x + along.x * s + side.x * t, yy, at.y + along.y * s + side.y * t);
            let rm = g.part(Surface::Metal);
            rm.quad([corner(-3.6, -3.0, eave_y), corner(3.6, -3.0, eave_y), corner(3.6, 0.0, ridge_y), corner(-3.6, 0.0, ridge_y)], roof);
            rm.quad([corner(3.6, 3.0, eave_y), corner(-3.6, 3.0, eave_y), corner(-3.6, 0.0, ridge_y), corner(3.6, 0.0, ridge_y)], roof);
            let win = at + side * 2.55;
            g.part(Surface::Glow).boxed(Vec3::new(win.x, y + 1.6, win.y), Vec3::new(1.0, 0.7, 0.05), yaw, [1.0, 0.68, 0.32, 1.0]);
        }
    }
    // Burnt ground: charred patches, and the snags of the burnt trees.
    let day = w.clock.day();
    for (&c, _) in &w.wild.burnt {
        let p = Wild::cell_centre(c);
        let k = w.wild.burn_at(p, day);
        if k <= 0.02 {
            continue;
        }
        let char_col = [0.05 + 0.12 * (1.0 - k), 0.045 + 0.14 * (1.0 - k), 0.04 + 0.06 * (1.0 - k), 1.0];
        let near_road = |q: SVec2| w.roads.nearest_street(q).is_some_and(|(_, _, r)| r.distance(q) < 7.0);
        let m = g.part(Surface::Dirt);
        let from = m.positions.len();
        ground_patch(m, w, p, BURN_CELL * 1.05, 3, 0.05 + 0.01 * ((c.0 + c.1) & 3) as f32, char_col);
        // The street through a burnt cell did not burn: its corners there
        // are sunk under the road (the 20 m patch drew over it).
        for v in &mut m.positions[from..] {
            if near_road(SVec2::new(v[0], v[2])) {
                v[1] -= 0.8;
            }
        }
        let hash = nd_sim::hash::mix2(c.0 as u64, c.1 as u64);
        let snags = if w.landscape.site_cover(p).is_some_and(|cv| cv.tree > 0.3 || cv.class == nd_sim::landscape::LandClass::Trees) { 3 } else { (hash % 2) as usize };
        for s in 0..snags {
            let h = nd_sim::hash::mix2(hash, s as u64);
            let q = p + SVec2::new((h % 1000) as f32 / 1000.0 - 0.5, ((h >> 12) % 1000) as f32 / 1000.0 - 0.5) * BURN_CELL * 0.8;
            if near_road(q) {
                continue;
            }
            let tall = 5.0 + ((h >> 24) % 900) as f32 / 100.0;
            nd_procgen::buildings::parts::tree_kind(&mut g, q, yv(q) - 0.1, nd_procgen::buildings::parts::TreeKind::Dead, tall * (0.5 + 0.5 * k), 0.0, [0.06, 0.05, 0.045], [0.08, 0.07, 0.06]);
        }
    }
    g
}

fn mul3(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

fn mul4(c: [f32; 4], k: f32) -> [f32; 4] {
    [c[0] * k, c[1] * k, c[2] * k, c[3]]
}

/// The tents and vans at the taken pitches.
fn camp_geometry(w: &World) -> Geometry {
    let mut g = Geometry::default();
    const TENTS: [[f32; 3]; 5] = [[0.55, 0.25, 0.08], [0.18, 0.32, 0.22], [0.12, 0.2, 0.38], [0.45, 0.42, 0.12], [0.3, 0.12, 0.1]];
    for (&b, _) in &w.wild.campgrounds {
        let pad = camp_pad(w, b);
        for (k, p) in w.taken_pitches(b).iter().enumerate() {
            let y = pad.unwrap_or_else(|| w.ground_height(p.at));
            let along = SVec2::from_angle(p.facing);
            let side = along.perp();
            if p.camper {
                // A camper van: a pale box with a dark windscreen.
                g.part(Surface::Panel).boxed(Vec3::new(p.at.x, y + 1.35, p.at.y), Vec3::new(5.4, 2.4, 2.1), p.facing, [0.62, 0.6, 0.55, 1.0]);
                let front = p.at + along * 2.72;
                g.part(Surface::Glass).boxed(Vec3::new(front.x, y + 1.7, front.y), Vec3::new(0.05, 0.8, 1.8), p.facing, [0.08, 0.1, 0.12, 1.0]);
                for (s, t) in [(-1.7, -1.0), (1.7, -1.0), (-1.7, 1.0), (1.7, 1.0)] {
                    let q = p.at + along * s + side * t;
                    g.part(Surface::Matte).boxed(Vec3::new(q.x, y + 0.35, q.y), Vec3::new(0.7, 0.7, 0.25), p.facing, [0.04, 0.04, 0.04, 1.0]);
                }
            } else {
                // A ridge tent: two sloping sheets and the ends.
                let c = TENTS[(nd_sim::hash::mix2(p.at.x.to_bits() as u64 ^ (p.at.y.to_bits() as u64) << 20, k as u64) % TENTS.len() as u64) as usize];
                let col = rgb4(c);
                let corner = |s: f32, t: f32, yy: f32| Vec3::new(p.at.x + along.x * s + side.x * t, yy, p.at.y + along.y * s + side.y * t);
                let (hl, hw, ht) = (1.3, 1.1, 1.3);
                let m = g.part(Surface::Tarp);
                // Each sheet both ways round (one-sided quads left a sheet
                // missing seen from the other side).
                let a = [corner(-hl, -hw, y), corner(hl, -hw, y), corner(hl, 0.0, y + ht), corner(-hl, 0.0, y + ht)];
                let b = [corner(hl, hw, y), corner(-hl, hw, y), corner(-hl, 0.0, y + ht), corner(hl, 0.0, y + ht)];
                let inner = mul4(col, 0.6);
                m.quad(a, col);
                m.quad(b, col);
                m.quad([a[1], a[0], a[3], a[2]], inner);
                m.quad([b[1], b[0], b[3], b[2]], inner);
                m.tri_facing(corner(hl, -hw, y), corner(hl, hw, y), corner(hl, 0.0, y + ht), Vec3::new(along.x, 0.0, along.y), mul4(col, 0.8));
                m.tri_facing(corner(-hl, -hw, y), corner(-hl, hw, y), corner(-hl, 0.0, y + ht), Vec3::new(-along.x, 0.0, -along.y), mul4(col, 0.8));
            }
        }
    }
    g
}

fn camps_key(w: &World) -> u64 {
    let mut h = DefaultHasher::new();
    for &b in w.wild.campgrounds.keys() {
        (b, w.pitches_taken_counted(b)).hash(&mut h);
    }
    w.ground.version().hash(&mut h);
    h.finish()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_wild(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    time: Res<Time>,
    mut st: ResMut<WildRender>,
    mut stats: ResMut<RenderStats>,
    statics: Query<Entity, With<WildStatic>>,
    camps: Query<Entity, With<WildCamps>>,
    camera: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>,
    mut flames: Query<(&mut Transform, &mut Visibility), (With<WildFlame>, Without<WildLight>, Without<WildSmoke>)>,
    mut smokes: Query<(&mut Transform, &mut Visibility), (With<WildSmoke>, Without<WildLight>, Without<WildFlame>)>,
    mut lights: Query<(&mut Transform, &mut Visibility, &mut PointLight), (With<WildLight>, Without<WildFlame>, Without<WildSmoke>)>,
) {
    let w = &sim.world;
    let w_empty = w.wild.campgrounds.is_empty() && w.wild.parks.is_empty() && w.wild.burnt.is_empty() && w.wild.fires.is_empty();
    if w_empty && st.static_key.is_none() && st.flames.is_empty() {
        return;
    }
    let _t = crate::frame_stats::span("sync_wild");
    let key = static_key(w);
    if st.static_key != Some(key) || sim.full_rebuild {
        st.static_key = Some(key);
        for e in statics.iter() {
            commands.entity(e).despawn();
        }
        let g = static_geometry(w, &assets.palette);
        stats.wild[0] = spawn_geometry(&mut commands, &mut meshes, &mats, &g, WildStatic).len();
    }
    let ck = camps_key(w);
    if st.camps_key != Some(ck) || sim.full_rebuild {
        st.camps_key = Some(ck);
        for e in camps.iter() {
            commands.entity(e).despawn();
        }
        stats.wild[1] = spawn_geometry(&mut commands, &mut meshes, &mats, &camp_geometry(w), WildCamps).len();
    }
    // The flames: campfires at night and the cells of a brush fire.
    let cam = camera.iter().next().map(|t| t.translation()).unwrap_or(Vec3::ZERO);
    let cam2 = SVec2::new(cam.x, cam.z);
    let mut fires: Vec<(SVec2, f32, bool, f32)> = Vec::new();
    for &b in w.wild.campgrounds.keys() {
        let pad = camp_pad(w, b);
        for p in w.campfires(b) {
            if p.distance(cam2) < FIRE_REACH {
                fires.push((p, 0.9, false, pad.unwrap_or_else(|| w.ground_height(p))));
            }
        }
    }
    // A burning cell (20 m) is a ragged line of small flames, not one
    // block: four tongues scattered over it, the smoke from the first.
    for (p, age) in w.wildfire_cells() {
        if p.distance(cam2) < FIRE_REACH * 1.5 {
            for k in 0..4u64 {
                let h = nd_sim::hash::mix2(p.x.to_bits() as u64 ^ (p.y.to_bits() as u64) << 21, k);
                let off = SVec2::new((h & 0xFF) as f32 / 255.0 - 0.5, ((h >> 8) & 0xFF) as f32 / 255.0 - 0.5) * 14.0;
                let q = p + off;
                let size = (1.8 + 2.4 * (1.0 - age)) * (0.7 + ((h >> 16) & 0xFF) as f32 / 255.0 * 0.6);
                fires.push((q, size, k == 0, w.ground_height(q)));
            }
        }
    }
    let (flame_mesh, flame_mat, smoke_mesh, smoke_mat) = st
        .flame
        .get_or_insert_with(|| {
            let mut m = MeshData::default();
            for (k, (x, z, h)) in [(0.0f32, 0.0f32, 1.0f32), (0.3, 0.2, 0.7), (-0.28, 0.22, 0.8), (0.2, -0.3, 0.6), (-0.22, -0.28, 0.75)].iter().enumerate() {
                let col = if k % 2 == 0 { [1.8, 0.48, 0.04, 1.0] } else { [1.9, 0.95, 0.1, 1.0] };
                m.boxed(Vec3::new(*x, h * 0.5, *z), Vec3::new(0.2, *h, 0.2), k as f32 * 0.7, col);
            }
            let mut s = MeshData::default();
            for k in 0..7 {
                let t = k as f32;
                let r = 0.3 + t * 0.14;
                s.boxed(Vec3::new(0.15 * t, 0.4 + t * 0.6, 0.06 * t), Vec3::new(r * 2.0, r * 1.4, r * 2.0), t * 0.6, [0.07, 0.07, 0.08, 1.0]);
            }
            (
                meshes.add(shared_mesh(&m, false)),
                materials.add(StandardMaterial { base_color: Color::WHITE, unlit: true, ..default() }),
                meshes.add(shared_mesh(&s, false)),
                materials.add(StandardMaterial { base_color: Color::linear_rgba(0.08, 0.08, 0.09, 0.35), alpha_mode: AlphaMode::Blend, perceptual_roughness: 1.0, ..default() }),
            )
        })
        .clone();
    // One flame per fire, a smoke column per brush-fire cell.
    while st.flames.len() < fires.len() {
        let e = commands.spawn((Mesh3d(flame_mesh.clone()), MeshMaterial3d(flame_mat.clone()), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, NotShadowReceiver, WildFlame)).id();
        st.flames.push(e);
    }
    let n_smoke = fires.iter().filter(|f| f.2).count();
    while st.smokes.len() < n_smoke {
        let e = commands.spawn((Mesh3d(smoke_mesh.clone()), MeshMaterial3d(smoke_mat.clone()), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, NotShadowReceiver, WildSmoke)).id();
        st.smokes.push(e);
    }
    let t = time.elapsed_secs();
    let mut ks = 0;
    for (i, &(p, size, wild, y)) in fires.iter().enumerate() {
        let seed = (p.x * 0.37 + p.y * 0.11).fract() * 10.0;
        let flicker = 0.8 + 0.25 * (t * 9.0 + seed).sin() + 0.12 * (t * 23.0 + seed * 2.0).sin();
        if let Ok((mut tf, mut vis)) = flames.get_mut(st.flames[i]) {
            tf.translation = Vec3::new(p.x, y, p.y);
            tf.scale = Vec3::new(size, size * flicker * if wild { 0.9 } else { 1.0 }, size);
            tf.rotation = Quat::from_rotation_y(t * 0.3 + seed + i as f32);
            *vis = Visibility::Inherited;
        }
        if wild {
            if let Ok((mut tf, mut vis)) = smokes.get_mut(st.smokes[ks]) {
                tf.translation = Vec3::new(p.x, y + size * 0.5, p.y);
                tf.scale = Vec3::splat(size * 1.6);
                *vis = Visibility::Inherited;
            }
            ks += 1;
        }
    }
    for &e in &st.flames[fires.len()..] {
        if let Ok((_, mut vis)) = flames.get_mut(e) {
            *vis = Visibility::Hidden;
        }
    }
    for &e in &st.smokes[ks..] {
        if let Ok((_, mut vis)) = smokes.get_mut(e) {
            *vis = Visibility::Hidden;
        }
    }
    stats.wild[2] = fires.len();
    // Warm lights at the campfires nearest the camera.
    let mut near: Vec<&(SVec2, f32, bool, f32)> = fires.iter().collect();
    near.sort_by(|a, b| a.0.distance(cam2).total_cmp(&b.0.distance(cam2)));
    near.truncate(MAX_LIGHTS);
    while st.lights.len() < near.len() {
        let e = commands.spawn((PointLight { color: Color::srgb(1.0, 0.55, 0.22), intensity: 0.0, range: 18.0, radius: 0.3, shadow_maps_enabled: false, ..default() }, Transform::IDENTITY, Visibility::Hidden, WildLight)).id();
        st.lights.push(e);
    }
    for (i, &e) in st.lights.iter().enumerate() {
        let Ok((mut tf, mut vis, mut light)) = lights.get_mut(e) else { continue };
        match near.get(i) {
            Some(&&(p, size, wild, y)) => {
                let flicker = 0.85 + 0.15 * (t * 11.0 + i as f32).sin();
                tf.translation = Vec3::new(p.x, y + 1.0 + size * 0.3, p.y);
                light.intensity = if wild { 400_000.0 } else { 60_000.0 } * flicker;
                light.range = if wild { 60.0 } else { 18.0 };
                *vis = Visibility::Inherited;
            }
            None => *vis = Visibility::Hidden,
        }
    }
}
