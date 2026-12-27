//! [r45-fire] Everything that burns, smokes and sprays: fires in buildings and
//! on boats, brush fires, campfires, the smoke over them, the water of the
//! hoses and the steam where it lands. Whoever has a fire to show puts it on
//! the [`Stage`] each frame, and [`play`] draws what is on it.
//!
//! All of it wears one material (`flames.wgsl`) and is made of cards that turn
//! to the eye. Flames play a film of burning gas (64 pictures of a small fluid
//! simulation, `tools/fire/flames.py`), each tongue from its own place in it
//! and at the pace of its size. Smoke is puffs that grow and thin out as they
//! rise with the wind (four of them at sixteen ages, `tools/fire/smoke.py`),
//! lit from outside in: the sun gets into the side toward it, the sky from
//! above, the fire from below. Water is three sheets along its arc, torn into
//! streaks and then drops. They go by the scene's clock, so they hang still
//! while the game is paused, and give way softly where they meet something
//! solid (where there is a depth picture: not on Low).

use super::climate::SceneClock;
use super::look::Quality;
use super::*;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::mesh::{Indices, MeshTag, PrimitiveTopology};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::render::renderer::RenderDevice;
use bevy::shader::{Shader, ShaderRef};

/// Pictures in the film, and ages of a puff.
const FILM: usize = 64;
const AGES: usize = 16;
/// How far burning gas goes up from one picture of the film to the next, at the
/// top of it (of its height).
const GOES: f32 = 0.044;

/// [r45-crew] What a heat camera (`render/heat.rs`) sees of it: a flame hotter
/// than anything else in the city, water as cold as the night.
const BURNING: f32 = 5.0;
const COLD: f32 = 0.008;

/// A fire: where, how large and how hard it burns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Flames {
    /// The middle of what burns.
    pub at: Vec3,
    /// How far it reaches along and across `yaw`, in meters.
    pub bed: Vec2,
    pub yaw: f32,
    /// How high its tallest flames go, in meters, and how high they do when it
    /// burns its hardest (the same all through a fire).
    pub tall: f32,
    pub most: f32,
    /// 0 to 1.
    pub force: f32,
    pub seed: u32,
}

/// What rises from a fire, or from where water meets it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Smoke {
    pub at: Vec3,
    /// How wide it starts, how high it goes and how wide a puff is up there.
    pub foot: f32,
    pub rise: f32,
    pub wide: f32,
    /// How well it covers, how white it is (0 soot, 1 steam) and how much the
    /// fire under it lights it: 0 to 1.
    pub thick: f32,
    pub white: f32,
    pub lit: f32,
    pub seed: u32,
}

/// Water in the air, from a nozzle to where it lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Jet {
    pub from: Vec3,
    pub to: Vec3,
    /// How far over the straight line its middle is.
    pub arc: f32,
    /// How much of the way the water has got, 0 to 1.
    pub reach: f32,
    /// How much a fire lights where it lands.
    pub lit: f32,
}

/// What burns, smokes and sprays this frame.
#[derive(Resource, Default)]
pub(super) struct Stage {
    pub flames: Vec<Flames>,
    pub smoke: Vec<Smoke>,
    pub jets: Vec<Jet>,
}

impl Stage {
    /// A roof (or a deck) on fire, `over` meters along and across `yaw`, as hard
    /// as `force` (0 to 1); `fought`: under the hoses, where there is less black
    /// smoke and more steam, the more so the weaker it gets.
    pub fn blaze(&mut self, at: Vec3, over: Vec2, yaw: f32, force: f32, fought: bool, seed: u32) {
        let k = force.clamp(0.1, 1.0);
        let over = over.clamp(Vec2::splat(3.0), Vec2::splat(36.0));
        let size = (over.x * over.y).sqrt().min(30.0);
        let most = 1.2 * (3.0 + 0.45 * size);
        let tall = most * (0.38 + 0.62 * k);
        // (The tongues stand inside its edges: one is a good deal wider than
        // the spot it stands on.)
        let bed = (over * (0.55 + 0.45 * k) - 0.35 * tall).max(over * 0.25);
        let wide = (bed.x * bed.y).sqrt() + 0.2 * tall;
        self.flames.push(Flames { at, bed, yaw, tall, most, force: 0.4 + 0.6 * k, seed });
        let black = if fought { 0.45 + 0.45 * k } else { 1.0 };
        let rise = (30.0 + 3.0 * size) * (0.5 + 0.6 * k);
        self.smoke.push(Smoke { at, foot: 0.9 * wide, rise, wide: 10.0 + 1.4 * size, thick: (0.6 + 0.4 * k) * black, white: 0.08, lit: 0.9, seed });
        if fought {
            self.smoke.push(Smoke { at, foot: 0.7 * wide, rise: 14.0 + size, wide: 5.0 + 0.7 * size, thick: 0.35 + 0.4 * (1.0 - k), white: 0.95, lit: 0.35 * k, seed: seed ^ 1 });
        }
    }
}

pub(super) type FireMaterial = ExtendedMaterial<StandardMaterial, Fire>;

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub(super) struct Fire {
    #[uniform(100)]
    air: Air,
    #[texture(101, dimension = "2d_array")]
    #[sampler(102)]
    film: Handle<Image>,
    #[texture(103, dimension = "2d_array")]
    puffs: Handle<Image>,
    #[texture(104, dimension = "2d_array")]
    puffs_lit: Handle<Image>,
}

/// The time and the air there is, and the light in it (`Air` in the shader).
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
struct Air {
    now: Vec4,
    sun: Vec4,
    sunlight: Vec4,
    skylight: Vec4,
}

impl MaterialExtension for Fire {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("c1f7a2d4-5b08-4e6c-9a37-8e2d60b4f719");

fn wgsl() -> String {
    format!("{}\nconst FILM: f32 = {FILM}.0;\nconst AGES: i32 = {AGES};\nconst GOES: f32 = {GOES:?};\nconst BURNING: f32 = {BURNING:?};\nconst COLD: f32 = {COLD:?};\n", include_str!("flames.wgsl"))
}

pub(super) fn add_shader(mut shaders: ResMut<Assets<Shader>>) {
    let _ = shaders.insert(SHADER.id(), Shader::from_wgsl(wgsl(), "nd_app/flames.wgsl"));
}

/// A file of pictures all of one size, one DDS after the other, as an array.
fn reel(mut bytes: &'static [u8], bc: bool) -> Image {
    let mut all = Vec::new();
    while !bytes.is_empty() {
        let (one, rest) = nd_textures::first(bytes).expect("the pictures of a fire read");
        all.push(one);
        bytes = rest;
    }
    super::dds::dds_layers(&all, bc)
}

/// What a card is of (`uv_b.x` in the shader).
#[derive(Clone, Copy)]
enum Card {
    Flame,
    Spark,
    Puff,
    Water,
}

/// Cards, all corners of each at one place: the shader spreads them.
#[derive(Default)]
struct Cards {
    at: Vec<[f32; 3]>,
    /// Three numbers of each card's own.
    own: Vec<[f32; 3]>,
    corner: Vec<[f32; 2]>,
    /// What it is, and which of its kind (0 to 1).
    kind: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

fn number(k: usize, salt: u64) -> f32 {
    nd_sim::hash::hash01(k as u64, salt, 45)
}

impl Cards {
    /// A strip of quads: `rows` of two corners each.
    fn strip(&mut self, of: Card, which: f32, own: [f32; 3], rows: impl Iterator<Item = ([f32; 3], f32)>, across: f32) {
        let first = self.at.len() as u32;
        for (at, v) in rows {
            for u in [-across, across] {
                self.at.push(at);
                self.own.push(own);
                self.corner.push([u, v]);
                self.kind.push([of as u8 as f32, which]);
            }
        }
        let rows = (self.at.len() as u32 - first) / 2;
        self.indices.extend((0..rows - 1).flat_map(|r| [0, 1, 3, 0, 3, 2].map(|k| first + r * 2 + k)));
    }

    fn mesh(self) -> Mesh {
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.at);
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.own);
        m.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.corner);
        m.insert_attribute(Mesh::ATTRIBUTE_UV_1, self.kind);
        m.insert_indices(Indices::U32(self.indices));
        m
    }
}

/// `n` tongues of flame spread over a bed a meter wide, and sparks from it.
fn tongues(n: usize) -> Mesh {
    let mut c = Cards::default();
    // (Evenly over it, not in rows: the golden angle's sunflower.)
    let spot = |k: usize, n: usize| {
        let (r, a) = (((k as f32 + 0.5) / n as f32).sqrt() * 0.5, k as f32 * 2.399_963);
        [r * a.cos(), 0.0, r * a.sin()]
    };
    for k in 0..n {
        let own = [1, 2, 3].map(|s| number(k, s));
        c.strip(Card::Flame, 0.0, own, [0.0, 1.0].into_iter().map(|v| (spot(k, n), v)), 1.0);
    }
    for k in 0..n + 4 {
        let own = [4, 5, 6].map(|s| number(k, s));
        c.strip(Card::Spark, 0.0, own, [-1.0, 1.0].into_iter().map(|v| (spot(k, n + 4), v)), 1.0);
    }
    c.mesh()
}

/// `n` puffs one after the other.
fn puffs(n: usize) -> Mesh {
    let mut c = Cards::default();
    for k in 0..n {
        let own = [7, 8, 9].map(|s| number(k, s));
        // (At the column's middle, which is where it is sorted by.)
        let at = [number(k, 10) - 0.5, 0.5, number(k, 11) - 0.5];
        c.strip(Card::Puff, k as f32 / n as f32, own, [-1.0, 1.0].into_iter().map(|v| (at, v)), 1.0);
    }
    c.mesh()
}

/// A jet: the spray around it first, then itself, in 24 pieces.
fn jet() -> Mesh {
    let mut c = Cards::default();
    for sheet in [1.0, 0.5, 0.0] {
        c.strip(Card::Water, sheet, [0.0; 3], (0..=24).map(|k| k as f32 / 24.0).map(|u| ([u, 0.0, 0.0], u)), 1.0);
    }
    c.mesh()
}

/// What it is all drawn with.
#[derive(Resource)]
pub(super) struct Kit {
    mat: Handle<FireMaterial>,
    /// Tongues: the fewest that a bed is covered by, and up.
    tongues: [(usize, Handle<Mesh>); 4],
    /// Puffs by graphics tier.
    puffs: [Handle<Mesh>; 3],
    jet: Handle<Mesh>,
}

pub(super) fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>, mut mats: ResMut<Assets<FireMaterial>>, device: Option<Res<RenderDevice>>) {
    let bc = super::dds::bc_supported(device.as_deref());
    let base = StandardMaterial { unlit: true, alpha_mode: AlphaMode::Blend, double_sided: true, cull_mode: None, ..default() };
    let extension = Fire {
        air: Air::default(),
        film: images.add(reel(include_bytes!("../../../../assets/fire/flames.reel"), bc)),
        puffs: images.add(reel(include_bytes!("../../../../assets/fire/puffs.reel"), bc)),
        puffs_lit: images.add(reel(include_bytes!("../../../../assets/fire/puffs_lit.reel"), bc)),
    };
    let kit = Kit {
        mat: mats.add(FireMaterial { base, extension }),
        tongues: [5, 10, 20, 36].map(|n| (n, meshes.add(tongues(n)))),
        puffs: [9, 17, 28].map(|n| meshes.add(puffs(n))),
        jet: meshes.add(jet()),
    };
    // (One of them always in view, far below the map: its shader is built while
    // a city loads, not when the first fire breaks out.)
    commands.spawn((Mesh3d(kit.jet.clone()), MeshMaterial3d(kit.mat.clone()), Transform::from_xyz(0.0, -1.0e6, 0.0), NoFrustumCulling));
    commands.insert_resource(kit);
}

fn tag(v: [f32; 4]) -> MeshTag {
    MeshTag(u32::from_le_bytes(v.map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8)))
}

fn own(seed: u32) -> f32 {
    (nd_sim::hash::fin32(seed) & 255) as f32 / 255.0
}

impl Kit {
    fn flames(&self, f: &Flames) -> (Handle<Mesh>, Transform, MeshTag) {
        // As many as cover the bed about once and a half (a tongue is half as
        // wide as it is high).
        let want = 1.5 * f.bed.x * f.bed.y / (0.35 * f.tall).powi(2).max(0.01);
        let mesh = self.tongues.iter().find(|t| t.0 as f32 >= want).unwrap_or(&self.tongues[3]).1.clone();
        (mesh, Transform { translation: f.at, rotation: Quat::from_rotation_y(f.yaw), scale: Vec3::new(f.bed.x, f.tall, f.bed.y) }, tag([f.force, own(f.seed), f.most / 20.0, 0.0]))
    }

    /// (`of`: how many there are. A whole hillside on fire hides itself.)
    fn smoke(&self, s: &Smoke, tier: Quality, of: usize) -> (Handle<Mesh>, Transform, MeshTag) {
        let few = usize::from(s.rise < 12.0) + of / 16;
        let mesh = self.puffs[(tier as usize).saturating_sub(few)].clone();
        (mesh, Transform { translation: s.at, rotation: Quat::IDENTITY, scale: Vec3::new(s.foot, s.rise, s.wide) }, tag([s.thick, own(s.seed), s.white, s.lit]))
    }

    fn jet(&self, j: &Jet) -> (Handle<Mesh>, Transform, MeshTag) {
        let d = j.to - j.from;
        let rotation = Quat::from_rotation_arc(Vec3::X, d.normalize_or(Vec3::X));
        (self.jet.clone(), Transform { translation: j.from, rotation, scale: Vec3::new(d.length(), j.arc.max(0.01), 1.0) }, tag([j.reach * 1.06, 0.0, 1.0, j.lit]))
    }
}

/// A set of cards on the stage.
#[derive(Component)]
pub(super) struct Playing;

/// The light of a fire.
#[derive(Component)]
pub(super) struct Firelight;

/// Fires that give light, at most: the nearest to the eye.
const LIGHTS: usize = 10;

/// What a fire gives, in lumens as this game counts them (a street lamp has
/// 2.6 million), and how far that is followed. (Less than a big one's size in
/// both directions has it: it all comes from one point here, and the wall
/// beside a burning roof was as bright as a lamp.)
fn light_of(f: &Flames) -> (f32, f32) {
    (0.55e6 * f.tall.powf(1.6) * (0.3 + 0.7 * f.force), (14.0 + 9.0 * f.tall).min(130.0))
}

/// Seconds of a fire to a second of the scene: smoke may go by in fast motion,
/// flames only flicker then.
const PACE: f32 = 1.5;

/// Draw what is on the stage, and clear it.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn play(
    mut commands: Commands,
    mut stage: ResMut<Stage>,
    kit: Option<Res<Kit>>,
    sim: Res<Sim>,
    lighting: Res<Lighting>,
    stats: Res<RenderStats>,
    look: Res<sky::SkyLook>,
    clouds: Res<clouds::CloudSky>,
    time: Res<Time>,
    clock: Res<SceneClock>,
    mut mats: ResMut<Assets<FireMaterial>>,
    mut shown: Query<(Entity, &mut Mesh3d, &mut Transform, &mut MeshTag, &mut Visibility), (With<Playing>, Without<Firelight>)>,
    mut lights: Query<(Entity, &mut Transform, &mut Visibility, &mut PointLight), (With<Firelight>, Without<Playing>)>,
    cams: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>,
    mut now: Local<f32>,
) {
    let _t = crate::frame_stats::span("flames");
    let Some(kit) = kit else { return };
    let on = std::mem::take(&mut *stage);
    let (tier, w) = (stats.graphics.tier, &sim.world);
    // (Smoke is as good as clear to a heat camera.)
    let smoke = on.smoke.iter().filter(|_| !lighting.heat).map(|s| kit.smoke(s, tier, on.smoke.len()));
    let cards: Vec<_> = on.flames.iter().map(|f| kit.flames(f)).chain(smoke).chain(on.jets.iter().map(|j| kit.jet(j))).collect();
    let mut left = cards.into_iter();
    for (e, mut mesh, mut tf, mut t, mut vis) in &mut shown {
        let Some((m, at, new)) = left.next() else {
            commands.entity(e).despawn();
            continue;
        };
        if mesh.0 != m {
            mesh.0 = m;
        }
        tf.set_if_neq(at);
        if t.0 != new.0 {
            *t = new;
        }
        vis.set_if_neq(Visibility::Inherited);
    }
    for (m, at, t) in left {
        commands.spawn((Mesh3d(m), MeshMaterial3d(kit.mat.clone()), at, t, NoFrustumCulling, NotShadowCaster, NotShadowReceiver, Playing));
    }
    let eye = cams.iter().next().map_or(Vec3::ZERO, |c| c.translation());
    let mut near: Vec<&Flames> = on.flames.iter().collect();
    near.sort_by(|a, b| a.at.distance_squared(eye).total_cmp(&b.at.distance_squared(eye)));
    near.truncate(LIGHTS);
    *now = (*now + time.delta_secs() * clock.rate.min(PACE)) % 3600.0;
    let mut near = near.into_iter();
    for (e, mut tf, mut vis, mut light) in &mut lights {
        let Some(f) = near.next() else {
            commands.entity(e).despawn();
            continue;
        };
        *tf = Transform::from_translation(light_at(f));
        vis.set_if_neq(Visibility::Inherited);
        (light.intensity, light.range) = light_of(f);
        light.intensity *= flicker(*now, f.seed);
    }
    for f in near {
        let (intensity, range) = light_of(f);
        commands.spawn((PointLight { color: Color::linear_rgb(1.0, 0.36, 0.07), intensity, range, radius: 0.3, shadow_maps_enabled: false, ..default() }, Transform::from_translation(light_at(f)), Firelight));
    }
    if on.flames.is_empty() && on.smoke.is_empty() && on.jets.is_empty() {
        return;
    }
    let dir = haze::wind_dir(w.clock.tick) * w.weather.wind_ms();
    let (lit, shade) = clouds::cloud_colors(&look, &clouds.shape);
    let air = Air {
        now: Vec4::new(*now, dir.x, dir.y, lighting.heat as u8 as f32),
        sun: look.sun_dir.extend(0.0),
        sunlight: Vec3::from(lit).extend(0.0),
        skylight: Vec3::from(shade).extend(0.0),
    };
    if mats.get(&kit.mat).is_some_and(|m| m.extension.air != air) {
        if let Some(mut m) = mats.get_mut(&kit.mat) {
            m.extension.air = air;
        }
    }
}

fn light_at(f: &Flames) -> Vec3 {
    f.at + Vec3::Y * (0.6 + 0.4 * f.tall)
}

/// How a fire's light comes and goes, about 1.
fn flicker(now: f32, seed: u32) -> f32 {
    let s = own(seed) * 40.0;
    1.0 + 0.12 * (now * 7.3 + s).sin() + 0.08 * (now * 13.1 + 2.0 * s).sin() + 0.05 * (now * 23.7 + 3.0 * s).sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shader parses and validates, with a depth picture and without
    /// (Bevy's own functions stubbed): a slip would leave every fire undrawn.
    #[test]
    fn the_shader_parses_and_validates() {
        let bevy = r#"
struct View { clip_from_view: mat4x4<f32>, world_from_view: mat4x4<f32>, world_position: vec3<f32>, viewport: vec4<f32> }
struct Material { flags: u32 }
struct PbrInput { material: Material, world_position: vec4<f32>, frag_coord: vec4<f32> }
struct Vertex { @builtin(instance_index) instance_index: u32, @location(0) position: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) uv_b: vec2<f32> }
struct FragmentOutput { @location(0) color: vec4<f32> }
const STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT: u32 = 256u;
const STANDARD_MATERIAL_FLAGS_ALPHA_MODE_BLEND: u32 = 2u;
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var depth_picture: texture_depth_2d;
fn get_world_from_local(i: u32) -> mat4x4<f32> { return view.world_from_view * f32(i); }
fn get_tag(i: u32) -> u32 { return i; }
fn position_world_to_clip(p: vec3<f32>) -> vec4<f32> { return view.clip_from_view * vec4<f32>(p, 1.0); }
fn depth_ndc_to_view_z(d: f32) -> f32 { return -0.1 / d; }
fn prepass_depth(at: vec4<f32>, sample: u32) -> f32 { return textureLoad(depth_picture, vec2<i32>(at.xy), 0); }
fn pbr_input_new() -> PbrInput { var p: PbrInput; return p; }
fn main_pass_post_lighting_processing(p: PbrInput, c: vec4<f32>) -> vec4<f32> { return c; }
"#;
        let all = wgsl();
        let own = &all[all.find("struct Air {").expect("after the imports")..];
        let src = format!("{bevy}{own}").replace("#{MATERIAL_BIND_GROUP}", "2").replace("mesh_functions::", "").replace("pbr_types::", "").replace("prepass_utils::", "");
        for defs in [&["DEPTH_PREPASS"][..], &[]] {
            let src = foliage::preprocess(&src, defs);
            let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{defs:?}: {}", e.emit_to_string(&src)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).unwrap_or_else(|e| panic!("{defs:?}: {e:?}"));
        }
    }

    /// [r45-crew] Through a heat camera nothing outshines a flame (its palette ends
    /// in white at 3.2), and the water is colder than the walls it falls on. (The
    /// flames were cooler than the crew before them, the jets as warm as a car.)
    #[test]
    fn a_heat_camera_sees_the_fire_hottest() {
        use super::super::heat::{temperature, COOL_LIT};
        let one = |k: usize| std::array::from_fn::<bool, 11, _>(|i| i == k);
        let hottest = (0..11).filter_map(|k| { let [a, b, c, d, e, f, g, h, i, j, l] = one(k); temperature((a, b, c, d, e, f, g, h, i, j, l)) }).map(|(body, lights)| body.max(lights)).fold(0.0, f32::max);
        assert!(hottest > 2.0 && BURNING > 3.2 && BURNING > hottest, "{BURNING} and {hottest}");
        assert!(COLD < 0.5 * COOL_LIT);
        assert!(wgsl().contains("air.now.w"), "the shader is told of it");
    }

    /// The film is as long as the shader takes it to be, and there is a picture
    /// of every puff at every age.
    #[test]
    fn the_reels_are_whole() {
        let layers = |b: &'static [u8]| reel(b, true).texture_descriptor.size.depth_or_array_layers as usize;
        assert_eq!(layers(include_bytes!("../../../../assets/fire/flames.reel")), FILM);
        assert_eq!(layers(include_bytes!("../../../../assets/fire/puffs.reel")), 4 * AGES);
        assert_eq!(layers(include_bytes!("../../../../assets/fire/puffs_lit.reel")), 4 * AGES);
    }

    /// A campfire is a few tongues, a burning block many; its light goes with
    /// its height, and what a card is told of itself comes through.
    #[test]
    fn a_fire_is_as_large_as_it_burns() {
        let mut meshes = Assets::<Mesh>::default();
        let kit = Kit { mat: Handle::default(), tongues: [5, 10, 20, 36].map(|n| (n, meshes.add(tongues(n)))), puffs: [9, 17, 28].map(|n| meshes.add(puffs(n))), jet: meshes.add(jet()) };
        let camp = Flames { at: Vec3::ZERO, bed: Vec2::splat(0.55), yaw: 0.0, tall: 1.5, most: 1.5, force: 0.8, seed: 7 };
        let mut stage = Stage::default();
        stage.blaze(Vec3::Y * 40.0, Vec2::new(40.0, 26.0), 0.3, 1.0, true, 7);
        let block = stage.flames[0];
        assert_eq!(stage.smoke.len(), 2, "black smoke, and steam under the hoses");
        // Its tongues stand on the roof with all they are wide, or nearly.
        for over in [Vec2::new(40.0, 26.0), Vec2::new(8.0, 9.0), Vec2::new(5.0, 12.0)] {
            for k in [0.1, 0.5, 1.0] {
                let mut s = Stage::default();
                s.blaze(Vec3::ZERO, over, 0.0, k, false, 3);
                let f = s.flames[0];
                let out = f.bed * 0.5 + 0.2 * f.tall - over * 0.5;
                assert!(out.max_element() < 0.9, "{out} m past the edge of {over} at {k}");
            }
        }
        let cards = |f: &Flames| meshes.get(&kit.flames(f).0).unwrap().count_vertices();
        assert!(cards(&camp) < cards(&block), "{} and {}", cards(&camp), cards(&block));
        assert!(light_of(&camp).0 < 1.5e6 && light_of(&block).0 > 2.0e7 && light_of(&block).1 <= 130.0);
        let t = kit.smoke(&stage.smoke[1], Quality::High, 2).2 .0.to_le_bytes();
        assert!(t[2] > 230 && t[0] > 60, "steam is white: {t:?}");
        // It keeps its pace while it dies down: only its size and strength go.
        let mut later = Stage::default();
        later.blaze(Vec3::Y * 40.0, Vec2::new(40.0, 26.0), 0.3, 0.3, true, 7);
        let [now, then] = [block, later.flames[0]].map(|f| (kit.flames(&f).2 .0.to_le_bytes(), f.tall));
        assert!(now.0[1..3] == then.0[1..3] && now.0[0] > then.0[0] && now.1 > 1.5 * then.1, "{now:?} {then:?}");
        assert_eq!(stage.smoke.iter().map(|s| s.wide).collect::<Vec<_>>(), later.smoke.iter().map(|s| s.wide).collect::<Vec<_>>());
        // Puffs come one after the other, evenly.
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(kind)) = meshes.get(&kit.puffs[2]).unwrap().attribute(Mesh::ATTRIBUTE_UV_1) else { panic!("kinds") };
        assert!(kind.chunks(4).enumerate().all(|(k, c)| c.iter().all(|v| v[0] == 2.0 && (v[1] - k as f32 / 28.0).abs() < 1e-6)));
    }
}
