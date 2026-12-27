//! [dirty-industry] What dirty industry looks like from the air, beyond its
//! buildings: smoke, fumes and dust over the dirty plants, and poisoned
//! ground stained in the terrain.
//!
//! - Smoke: soft camera-facing puffs like the coal smoke (`haze.rs`, whose
//!   texture and wind this shares), from the vents each style declares
//!   (`nd_procgen::dirty_vents`): thick soot off a smelter's stacks and a
//!   refinery's cracker, a thin yellow-green plume off a chemical works,
//!   tan dust over a strip mine and a smelter's ore heap, a low brown haze
//!   over a factory farm's pens. Thicker the harder the plant works; none
//!   from a shut one.
//! - Stain: the saved contamination (`World::contamination`), sickly
//!   yellow-green where it is light and dead brown where it is bad.
//!   [r45-crew] The ground's own shader paints it (`weathering::stained`) from
//!   a small map ([`stain_image`]). It was a sheet 0.28 m over the ground, which
//!   turned the streets olive, cut through wheels and shoes and let roads and
//!   lots through in triangles.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use nd_procgen::dirty::{dirty_vents, VentKind};
use nd_sim::ground::Contamination;
use nd_sim::BuildingId;
use std::collections::HashMap;

use super::haze::{near_fade, puff_image, wind_dir};
use super::weathering::WeatherMaterial;
use super::{smoothstep, Lighting, Materials};
use crate::sim::Sim;

/// Alpha steps the puff materials come in.
const ALPHA_STEPS: usize = 10;
/// The most dirty plants that smoke at once.
const MAX_SOURCES: usize = 48;
/// Seconds between two looks at the stain.
const STAIN_SECS: f32 = 4.0;

/// Look of each kind of vent: colour, most alpha, puffs per vent.
fn vent_look(k: VentKind) -> ([f32; 3], f32, usize) {
    match k {
        VentKind::Soot => ([0.17, 0.155, 0.14], 0.7, 14),
        VentKind::Fumes => ([0.66, 0.72, 0.26], 0.5, 10),
        VentKind::Dust => ([0.58, 0.49, 0.36], 0.32, 8),
        VentKind::Stench => ([0.36, 0.28, 0.15], 0.22, 6),
    }
}

const KINDS: [VentKind; 4] = [VentKind::Soot, VentKind::Fumes, VentKind::Dust, VentKind::Stench];

fn kind_index(k: VentKind) -> usize {
    KINDS.iter().position(|x| *x == k).unwrap_or(0)
}

#[derive(Component)]
pub(super) struct DirtyPuff {
    source: BuildingId,
    vent: usize,
    k: usize,
}

struct Source {
    vents: Vec<(Vec3, VentKind)>,
    intensity: f32,
    entities: Vec<Entity>,
    key: u64,
}

#[derive(Default)]
pub(super) struct GrimeState {
    sources: HashMap<BuildingId, Source>,
    quad: Option<Handle<Mesh>>,
    /// `ALPHA_STEPS` materials per vent kind, in `KINDS` order.
    materials: Vec<Handle<StandardMaterial>>,
    light_key: Option<i32>,
}

/// [r45-crew] The contamination as the ground's shader reads it, a texel a cell.
fn stain_texels(c: &Contamination) -> Vec<u8> {
    let mut texels = vec![0; c.n * c.n];
    for (&i, &v) in &c.cells {
        if let Some(t) = texels.get_mut(i as usize) {
            *t = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    texels
}

fn stain_image(c: &Contamination, texels: Vec<u8>) -> Image {
    let size = Extent3d { width: c.n as u32, height: c.n as u32, depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, texels, TextureFormat::R8Unorm, bevy::asset::RenderAssetUsages::RENDER_WORLD)
}

/// [r45-crew] What the materials of the ground show of the contamination: its
/// `version`, when it was last looked at, and the map as laid.
#[derive(Default)]
pub(super) struct StainShown {
    version: Option<u64>,
    looked: f32,
    side: usize,
    texels: Vec<u8>,
}

/// [r45-crew] Lay the stain on the ground's materials when it has changed as
/// far as one can see.
pub(super) fn sync_stain(
    sim: Res<Sim>,
    time: Res<Time>,
    mats: Res<Materials>,
    mut images: ResMut<Assets<Image>>,
    mut weather_mats: ResMut<Assets<WeatherMaterial>>,
    mut shown: Local<StainShown>,
) {
    let _t = crate::frame_stats::span("sync_stain");
    let (c, now) = (&sim.world.contamination, time.elapsed_secs());
    if shown.version == Some(c.version) && !sim.full_rebuild || shown.version.is_some() && !sim.full_rebuild && now - shown.looked < STAIN_SECS {
        return;
    }
    (shown.version, shown.looked) = (Some(c.version), now);
    let texels = stain_texels(c);
    if shown.side == c.n && shown.texels == texels {
        return;
    }
    let none = texels.iter().all(|&t| t == 0);
    let map = if none { Handle::default() } else { images.add(stain_image(c, texels.clone())) };
    for h in mats.weather.iter().flatten().chain(&mats.land) {
        if weather_mats.get(h).is_none_or(|m| m.extension.params.stain.z <= 0.0) {
            continue;
        }
        if let Some(mut m) = weather_mats.get_mut(h) {
            let e = &mut m.extension;
            (e.params.stain.x, e.params.stain.y) = if none { (0.0, 0.0) } else { (c.half, c.cell) };
            e.stain_map = map.clone();
        }
    }
    (shown.side, shown.texels) = (c.n, texels);
}

use nd_sim::hash::quick01 as hash01;

fn seed_of(id: BuildingId) -> u64 {
    use slotmap::Key;
    id.data().as_ffi()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_grime(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    sim: Res<Sim>,
    lighting: Res<Lighting>,
    time: Res<Time>,
    mut state: Local<GrimeState>,
    cams: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>,
    mut puffs: Query<(&DirtyPuff, &mut Transform, &mut MeshMaterial3d<StandardMaterial>, &mut Visibility, Option<&super::swap::SwapOriginal>)>,
) {
    let _t = crate::frame_stats::span("sync_grime");
    let w = &sim.world;
    let now = time.elapsed_secs();
    if state.quad.is_none() {
        state.quad = Some(meshes.add(Rectangle::new(1.0, 1.0)));
        let tex = images.add(puff_image());
        for k in KINDS {
            let (rgb, top, _) = vent_look(k);
            for s in 0..ALPHA_STEPS {
                let a = top * (s + 1) as f32 / ALPHA_STEPS as f32;
                state.materials.push(materials.add(StandardMaterial {
                    base_color: Color::linear_rgba(rgb[0], rgb[1], rgb[2], a),
                    base_color_texture: Some(tex.clone()),
                    unlit: true,
                    alpha_mode: AlphaMode::Blend,
                    double_sided: true,
                    cull_mode: None,
                    ..default()
                }));
            }
        }
    }

    // ── the smoke ──
    // Unlit, so shaded here like the coal smoke: by day, and a dim umber
    // at night.
    let elev = super::daylight::sun_elev(w, &lighting);
    // [r17-fixes] (photo 2026-11-24 F7) Lit through dusk like the coal
    // smoke (`haze::smoke_light`): soot shaded dark against the evening sky
    // read as black tears on the horizon.
    let light = super::haze::smoke_light(elev);
    let light_key = (light * 64.0).round() as i32;
    if state.light_key != Some(light_key) {
        state.light_key = Some(light_key);
        for (i, h) in state.materials.iter().enumerate() {
            let (rgb, top, _) = vent_look(KINDS[i / ALPHA_STEPS]);
            let a = top * ((i % ALPHA_STEPS) + 1) as f32 / ALPHA_STEPS as f32;
            if let Some(mut m) = materials.get_mut(h) {
                m.base_color = Color::linear_rgba(rgb[0] * light, rgb[1] * light * 0.97, rgb[2] * light * 0.92, a * super::haze::smoke_alpha(light));
            }
        }
    }
    let mut seen = Vec::new();
    for (id, b) in w.buildings.iter() {
        if seen.len() >= MAX_SOURCES {
            break;
        }
        let Some(z) = &b.business() else { continue };
        if b.construction.is_some() || b.is_derelict() || z.closed || z.kind.dirtiness() < nd_sim::industry::DIRTY {
            continue;
        }
        let Some(lot) = w.lots.get(b.lot) else { continue };
        let staffed = if b.jobs > 0 { (b.workers.len() as f32 / b.jobs as f32).clamp(0.0, 1.0) } else { 0.0 };
        let intensity = 0.35 + 0.65 * staffed;
        let pad = w.lot_pad(b.lot);
        let key = ((lot.center.x.to_bits() as u64) << 32 | lot.center.y.to_bits() as u64) ^ pad.to_bits() as u64 ^ (z.kind as u64).wrapping_mul(0x9E37);
        if let Some(s) = state.sources.get_mut(&id) {
            s.intensity = intensity;
            if s.key == key {
                seen.push(id);
                continue;
            }
        }
        let vents: Vec<(Vec3, VentKind)> = dirty_vents(lot, z.kind).into_iter().map(|v| (v.pos + Vec3::Y * pad, v.kind)).collect();
        if vents.is_empty() {
            continue;
        }
        seen.push(id);
        if let Some(old) = state.sources.remove(&id) {
            for e in old.entities {
                commands.entity(e).despawn();
            }
        }
        let quad = state.quad.clone().unwrap_or_default();
        let mat = state.materials[0].clone();
        let mut entities = Vec::new();
        for (vi, (_, kind)) in vents.iter().enumerate() {
            for k in 0..vent_look(*kind).2 {
                entities.push(commands.spawn((Mesh3d(quad.clone()), MeshMaterial3d(mat.clone()), Transform::from_scale(Vec3::ZERO), Visibility::Hidden, NotShadowCaster, NotShadowReceiver, DirtyPuff { source: id, vent: vi, k })).id());
            }
        }
        state.sources.insert(id, Source { vents, intensity, entities, key });
    }
    let gone: Vec<BuildingId> = state.sources.keys().copied().filter(|id| !seen.contains(id)).collect();
    for id in gone {
        if let Some(old) = state.sources.remove(&id) {
            for e in old.entities {
                commands.entity(e).despawn();
            }
        }
    }
    if state.sources.is_empty() {
        return;
    }
    let Some(cam) = cams.iter().next() else { return };
    let face = cam.compute_transform().rotation;
    let eye = cam.translation();
    let dir = wind_dir(w.clock.tick);
    let wind = w.weather.wind.clamp(0.05, 1.0);
    let along = Vec3::new(dir.x, 0.0, dir.y);
    let side = Vec3::new(-dir.y, 0.0, dir.x);
    for (puff, mut tf, mut mat, mut vis, orig) in &mut puffs {
        let Some(src) = state.sources.get(&puff.source) else { continue };
        let Some(&(top, kind)) = src.vents.get(puff.vent) else { continue };
        let (_, _, count) = vent_look(kind);
        let seed = seed_of(puff.source) ^ (puff.vent as u64) << 20;
        let r1 = hash01(seed, puff.k as u64 * 2 + 1);
        let r2 = hash01(seed, puff.k as u64 * 2 + 2);
        let (pos, size, alpha, flat) = match kind {
            VentKind::Soot | VentKind::Fumes => {
                let life = if kind == VentKind::Soot { 30.0 } else { 24.0 };
                let age = (now / life + puff.k as f32 / count as f32 + puff.vent as f32 * 0.29).fract();
                let rise = (if kind == VentKind::Soot { 42.0 } else { 30.0 }) * (1.0 - (1.0 - age).powi(2)) * (1.15 - 0.6 * wind);
                let reach = 50.0 + 160.0 * wind;
                let wobble = (now * 0.23 + puff.k as f32 * 1.7).sin() * 7.0 * age;
                let pos = top + Vec3::Y * rise + along * (age * reach) + side * wobble;
                let size = if kind == VentKind::Soot { 5.0 + 38.0 * age.powf(0.8) } else { 3.0 + 22.0 * age.powf(0.8) };
                let alpha = smoothstep(0.0, 0.06, age) * (1.0 - age).powf(1.3);
                (pos, size, alpha, false)
            }
            VentKind::Dust => {
                // Drifting low clouds round the pit, rolling downwind.
                let age = (now / 40.0 + puff.k as f32 / count as f32 + r1 * 0.3).fract();
                let lateral = (r2 - 0.5) * 50.0;
                let pos = top + Vec3::Y * (2.0 + 10.0 * age) + along * (age * (30.0 + 80.0 * wind)) + side * lateral;
                let size = 12.0 + 22.0 * age;
                let alpha = smoothstep(0.0, 0.15, age) * (1.0 - age);
                (pos, size, alpha, true)
            }
            VentKind::Stench => {
                let d = 8.0 + (puff.k as f32 + r1) / count as f32 * 50.0;
                let drift = (now * 0.05 + puff.k as f32).sin() * 6.0;
                let pos = top + along * (d + drift) + side * ((r2 - 0.5) * 40.0) + Vec3::Y * (2.0 + 4.0 * r1);
                let size = 22.0 + 16.0 * r2;
                let alpha = 0.6 + 0.4 * (now * 0.07 + puff.k as f32 * 2.3).sin().abs();
                (pos, size, alpha, true)
            }
        };
        let a = alpha * src.intensity * near_fade(eye.distance(pos), size);
        if a < 0.5 / ALPHA_STEPS as f32 {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        vis.set_if_neq(Visibility::Inherited);
        let step = ((a * ALPHA_STEPS as f32).round() as usize).clamp(1, ALPHA_STEPS) - 1;
        let want = &state.materials[kind_index(kind) * ALPHA_STEPS + step];
        // [refactor/app] Against the original under heat or focus (no swap ping-pong).
        if orig.map_or(&mat.0, |o| &o.0) != want {
            mat.0 = want.clone();
        }
        tf.translation = pos;
        tf.rotation = face;
        tf.scale = if flat { Vec3::new(size, size * 0.45, 1.0) } else { Vec3::splat(size) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r45-crew] The stain's map holds the city's raster, a texel a cell where
    /// the shader looks for it, and nothing where the ground is clean.
    #[test]
    fn the_stain_s_map_is_the_city_s_contamination() {
        let mut c = Contamination::new(320.0, 32.0);
        c.add(nd_sim::Vec2::new(100.0, -60.0), 90.0, 0.8);
        let texels = stain_texels(&c);
        assert_eq!(texels.len(), c.n * c.n);
        let mut stained = 0;
        for y in 0..c.n {
            for x in 0..c.n {
                let (t, v) = (texels[y * c.n + x] as f32 / 255.0, c.at(c.cell_center(x, y)));
                assert!((t - v).abs() < 0.003, "cell {x} {y}: {t}, not {v}");
                stained += (t > 0.0) as usize;
            }
        }
        assert!(stained > 10 && stained < c.n * c.n / 2, "{stained}");
        assert!(stain_texels(&Contamination::default()).iter().all(|&t| t == 0));
    }

    /// [r45-crew] The ground's materials get the map, the walls' do not, and a
    /// change too small to see lays nothing anew.
    #[test]
    fn the_stain_is_laid_on_the_ground_s_materials() {
        use super::super::weathering::{make_materials, GroundSets};
        use nd_procgen::Surface;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_plugins(AssetPlugin::default());
        app.init_asset::<StandardMaterial>().init_asset::<WeatherMaterial>().init_asset::<Image>();
        let plain = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
        let mut mats = Materials::for_test(plain.clone(), Handle::default());
        let surfaces = vec![plain; Surface::ALL.len()];
        app.world_mut().resource_scope(|world, std: Mut<Assets<StandardMaterial>>| {
            mats.weather = make_materials(&surfaces, &std, &mut world.resource_mut::<Assets<WeatherMaterial>>(), &GroundSets::default());
        });
        let (dirt, brick) = (mats.weather[Surface::Dirt.index()].clone().expect("dirt"), mats.weather[Surface::Brick.index()].clone().expect("brick"));
        app.insert_resource(mats);
        let mut sim = Sim::new();
        sim.world.contamination.add(nd_sim::Vec2::ZERO, 100.0, 0.6);
        let half = sim.world.contamination.half;
        app.insert_resource(sim);
        app.add_systems(Update, sync_stain);
        app.update();
        let of = |app: &App, h: &Handle<WeatherMaterial>| {
            let e = &app.world().resource::<Assets<WeatherMaterial>>().get(h).expect("a material").extension;
            (e.params.stain, e.stain_map.clone())
        };
        let laid = of(&app, &dirt);
        assert_eq!((laid.0.x, laid.0.z), (half, 1.0));
        assert_ne!(laid.1, Handle::default());
        assert_eq!((of(&app, &brick).0.x, of(&app, &brick).1), (0.0, Handle::default()));
        // A trace more: another version, the same picture.
        app.world_mut().resource_mut::<Sim>().world.contamination.version += 1;
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(of(&app, &dirt), laid);
    }
}
