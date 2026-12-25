//! [r45-people] A stage for people: the game's own figures in the game's own
//! material (`render/people_rig.rs`), lit like a street at some hour, filmed
//! into one sheet without starting the game.
//!
//! `cargo run -p nd_app --features probes --example people_stage -- <out.png> <what> [hour] [near|closest] [from=N] [n=N] [w=N] [h=N] [turn=x]`
//! `what`: crowd, faces, styles, ages, outfits, sits, duties, stances, walk,
//! or one of the names in `scene`.
//! The surface shader is read from the source folder at the start, so it can
//! be worked on without building anything.

use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::app::ScheduleRunnerPlugin;
use bevy::asset::RenderAssetUsages;
use bevy::camera::{Hdr, RenderTarget};
use bevy::core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass, NormalPrepass};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::image::Image;
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, EnvironmentMapLight, GlobalAmbientLight, NotShadowCaster};
use bevy::mesh::{Indices, MeshTag, PrimitiveTopology};
use bevy::pbr::ScreenSpaceAmbientOcclusion;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, PipelineCache, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension};
use bevy::render::renderer::RenderDevice;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use bevy::render::{Render, RenderApp};
use nd_procgen::people::{person_key, Duty, PersonKey, Stance, Tilt};
use nd_procgen::people_near::{face_of, near_extras, Carry, NearExtras, NearKey, OLD_AGE};
use nd_procgen::person::{self, Act, Doing, Level, Look};
use nd_procgen::MeshData;
use nd_sim::buildings::Tier;
use nd_sim::looks::Appearance;
use std::sync::atomic::{AtomicU32, Ordering};

#[path = "../src/render/people_rig.rs"]
#[allow(dead_code)]
mod people_rig;
use people_rig::{BoneFrame, RigMaterial, FIGURE_BYTES};

#[path = "../src/render/dds.rs"]
#[allow(dead_code)]
mod dds;

#[path = "../src/render/street_lit_src.rs"]
#[allow(dead_code)]
mod street_lit;

static WAITING: AtomicU32 = AtomicU32::new(1);

struct Person {
    key: NearKey,
    act: Act,
    stature: f32,
    at: Vec3,
    turn: f32,
}

/// One picture of the sheet.
struct Cell {
    people: Vec<Person>,
    eye: Vec3,
    look: Vec3,
    fov: f32,
}

#[derive(Resource)]
struct Stage {
    out: String,
    cells: Vec<Cell>,
    columns: usize,
    size: UVec2,
    hour: f32,
    level: Level,
    now: usize,
    frame: u32,
    /// Its picture is on the way.
    taking: bool,
    done: Vec<Option<image::RgbaImage>>,
    up: Vec<Entity>,
    target: Handle<Image>,
    shader: String,
}

fn plain() -> NearExtras {
    NearExtras::NONE
}

fn someone(seed: u64, age: u8, class: Tier) -> (NearKey, f32) {
    let look = Appearance::of_seed(seed, age, class);
    let base = person_key(&look, age, class, false);
    (NearKey { base, extras: NearExtras { old: age >= OLD_AGE, ..plain() }, face: face_of(seed) }, look.stature(age))
}

const AGES: [u8; 12] = [24, 41, 33, 68, 9, 52, 29, 77, 15, 38, 46, 21];

fn stand(key: NearKey, stature: f32, seed: u32, turn: f32) -> Person {
    Person { act: Act { time: seed as f32 * 1.7, ..person::act_of(&key, seed) }, key, stature, at: Vec3::ZERO, turn }
}

/// The whole figure from `d` meters, eyes level.
fn whole(p: Person, d: f32) -> Cell {
    let mid = 0.90 * p.stature;
    Cell { people: vec![p], eye: Vec3::new(d, 1.55, 0.0), look: Vec3::new(0.0, mid, 0.0), fov: 2.0 * (1.02f32 / d).atan() }
}

/// The face from `d` meters: `tall` meters of it.
fn face(p: Person, d: f32, tall: f32) -> Cell {
    let rig = Look::rig_of(&p.key.base, p.key.extras.hood_up);
    let bones = person::pose::bones(&rig, &p.act);
    let head = nd_people::bone::HEAD;
    let c = bones[head].at(rig.joint[head] + Vec3::new(0.03, 0.055, 0.0));
    let c = Quat::from_rotation_y(-p.turn) * c * p.stature;
    Cell { people: vec![p], eye: c + Vec3::new(d, 0.02, 0.0), look: c, fov: 2.0 * (tall * 0.5 / d).atan() }
}

fn scene(what: &str, opt: &dyn Fn(&str, f32) -> f32) -> (Vec<Cell>, usize, UVec2) {
    let n = |d: f32| opt("n", d) as u64;
    let from = opt("from", 0.0) as u64;
    let turn = |i: u64| opt("turn", if i % 2 == 0 { 0.35 } else { -0.5 });
    match what {
        "crowd" => {
            let cells = (from..from + n(24.0)).map(|i| {
                let age = AGES[(i % 12) as usize];
                let (mut k, st) = someone(900 + i * 37, age, Tier::ALL[(i % 3) as usize]);
                k.extras = near_extras(&k.base, 900 + i * 37, age, opt("rain", 0.0) > 0.0);
                whole(stand(k, st, i as u32 * 7, turn(i)), 3.0)
            });
            (cells.collect(), 12, UVec2::new(260, 620))
        }
        "faces" => {
            let cells = (from..from + n(24.0)).map(|i| {
                let (k, st) = someone(900 + i * 37, AGES[(i % 12) as usize], Tier::ALL[(i % 3) as usize]);
                face(stand(k, st, i as u32 * 7, turn(i)), opt("d", 1.0), 0.34)
            });
            (cells.collect(), 8, UVec2::new(320, 380))
        }
        "ages" => {
            let ages = [6u8, 9, 12, 16, 22, 30, 40, 52, 64, 75, 85];
            let find = |woman: bool, age: u8| (11..).map(|s| someone(s, age, Tier::Mid)).find(|(k, _)| k.base.woman == woman).unwrap();
            let cells = [true, false].into_iter().flat_map(|w| ages.map(move |a| (w, a))).map(|(w, a)| {
                let (k, st) = find(w, a);
                whole(stand(k, st, u32::from(a), 0.35), 3.0)
            });
            (cells.collect(), ages.len(), UVec2::new(260, 620))
        }
        // Every hair style on two women and two men, from ahead and behind.
        "styles" => {
            let mut cells = Vec::new();
            for style in 0..7u8 {
                for (woman, j) in [(true, 0u64), (true, 1), (false, 0), (false, 1)] {
                    let (mut k, st) = (0..).map(|s| someone(from * 1000 + 31 + s * 17 + j * 5003, AGES[(j + s) as usize % 3], Tier::Mid)).find(|(k, _)| k.base.woman == woman && k.base.style == style).unwrap();
                    k.extras = plain();
                    for turn in [opt("turn", 0.55), opt("turn", 0.55) + 2.1] {
                        cells.push(face(stand(k, st, 3, turn), 1.0, 0.40));
                    }
                }
            }
            (cells, 14, UVec2::new(260, 320))
        }
        // Every outfit on a woman and a man, a few seeds each.
        "outfits" => {
            let per = opt("per", 4.0) as u64;
            let mut cells = Vec::new();
            for woman in [true, false] {
                for outfit in 0..6u8 {
                    for j in 0..per {
                        let (mut k, st) = (0..).map(|s| someone(from * 1000 + 77 + s * 13 + j * 1009, AGES[((j * 5 + 1) % 3) as usize], Tier::Mid)).find(|(k, _)| k.base.woman == woman && k.base.outfit == outfit).unwrap();
                        k.extras = plain();
                        cells.push(whole(stand(k, st, (j * 31) as u32, if j % 2 == 0 { 0.4 } else { -0.6 }), 3.0));
                    }
                }
            }
            (cells, 6 * per as usize, UVec2::new(230, 600))
        }
        // Every outfit on a bench, on the ground and on a bike, from ahead
        // and from the side.
        "sits" => {
            let mut cells = Vec::new();
            for (stance, ride) in [(Stance::Bench, false), (Stance::Ground, false), (Stance::Up, true)] {
                for outfit in 0..6u8 {
                    let woman = opt("woman", f32::from(outfit % 2)) == 1.0;
                    let age = if opt("child", 0.0) > 0.0 { 6 } else { AGES[outfit as usize % 3] };
                    let (mut k, st) = (0..).map(|s| someone(from * 1000 + 77 + s * 13, age, Tier::Mid)).find(|(k, _)| k.base.woman == woman && k.base.outfit == outfit).unwrap();
                    k.extras = plain();
                    (k.base.stance, k.base.ride) = (stance, ride);
                    for turn in [0.5, 1.6] {
                        let p = stand(k, st, 5, turn);
                        let (mid, half) = if ride { (0.98, 1.12f32) } else if stance == Stance::Ground { (0.42, 0.92) } else { (0.72, 0.92) };
                        cells.push(Cell { people: vec![p], eye: Vec3::new(3.0, 1.25, 0.0), look: Vec3::new(0.0, mid * st, 0.0), fov: 2.0 * (half / 3.0).atan() });
                    }
                }
            }
            (cells, 12, UVec2::new(330, 400))
        }
        // Everyone at work, on the beach, in a team's shirt: from ahead and
        // from behind.
        "duties" => {
            let mut cells = Vec::new();
            for turn in [opt("turn", 0.45), 2.75] {
                for (i, duty) in Duty::ALL.into_iter().enumerate().skip(1) {
                    let (mut k, st) = someone(from * 1000 + 311 + i as u64 * 71, AGES[i % 3], Tier::Mid);
                    (k.extras, k.base.duty) = (plain(), duty);
                    cells.push(whole(stand(k, st, i as u32 * 7, turn), 3.0));
                }
            }
            (cells, Duty::ALL.len() - 1, UVec2::new(260, 620))
        }
        // Every way someone holds themselves, dressed for it, from ahead and
        // from the side.
        "stances" => {
            let mut cells = Vec::new();
            for turn in [opt("turn", 0.55), 1.45, -2.4] {
                for (i, (stance, duty)) in [(Stance::Bench, Duty::HomeFan), (Stance::Cheer, Duty::AwayFan), (Stance::Lie, Duty::Swim), (Stance::Swim, Duty::Swim), (Stance::Ground, Duty::Swim), (Stance::Hose(Tilt::ALL[0]), Duty::Fire), (Stance::Hose(Tilt::LEVEL), Duty::Fire), (Stance::Hose(Tilt::ALL[7]), Duty::Fire), (Stance::Panel, Duty::Fire), (Stance::Levers, Duty::Site), (Stance::Kneel, Duty::Medic), (Stance::Astride, Duty::Afloat)].into_iter().enumerate() {
                    let (mut k, st) = someone(from * 1000 + 57 + i as u64 * 83, AGES[(i + 1) % 3], Tier::Mid);
                    (k.extras, k.base.duty, k.base.stance) = (plain(), duty, stance);
                    let (mid, half) = match stance {
                        Stance::Lie => (0.15, 1.0f32),
                        Stance::Swim => (-0.35, 1.15),
                        Stance::Ground | Stance::Kneel => (0.45, 0.85),
                        Stance::Bench | Stance::Levers => (0.72, 0.92),
                        Stance::Astride => (0.20, 0.95),
                        Stance::Cheer => (1.08, 1.2),
                        _ => (0.95, 1.1),
                    };
                    // (A swimmer hangs from the water, a rider from the saddle:
                    // here from the air.)
                    let up = match stance {
                        Stance::Swim => 1.35,
                        Stance::Astride => 0.6,
                        _ => 0.0,
                    };
                    let mid = mid * st + up;
                    let eye = Vec3::new(3.0, if stance == Stance::Lie { 2.0 } else { mid + 0.45 }, 0.0);
                    cells.push(Cell { people: vec![Person { at: Vec3::Y * up, ..stand(k, st, 5 + i as u32, turn) }], eye, look: Vec3::Y * mid, fov: 2.0 * (half / 3.0).atan() });
                }
            }
            (cells, 12, UVec2::new(380, 400))
        }
        // One key, all around and close up: style, outfit, woman, years,
        // skin, hair, fav, fav2, build, wear, duty, carry and face from the options.
        _ => {
            let o = |n: &str, d: f32| opt(n, d) as u8;
            let years = o("years", 31.0);
            let base = PersonKey { style: o("style", 0.0), outfit: o("outfit", 0.0), build: o("build", 1.0), child: years < 13, skin: o("skin", 3.0), hair: o("hair", 1.0), fav: [o("fav", 11.0), o("fav2", 18.0)], wear: o("wear", 1.0), woman: o("woman", 0.0) == 1, years, duty: Duty::ALL[o("duty", 0.0) as usize], ..PersonKey::default() };
            let k = NearKey { base, extras: NearExtras { hood_up: opt("hood", 0.0) > 0.0, umbrella: opt("umbrella", 0.0) > 0.0, carry: [Carry::None, Carry::ShoulderBag, Carry::Backpack, Carry::Tote, Carry::Briefcase, Carry::Phone][o("carry", 0.0) as usize], ..plain() }, face: opt("face", 5.0) as u32 };
            let doing = match what {
                "bench" => Doing::Bench,
                "ground" => Doing::Ground,
                "talk" => Doing::Talk,
                "phone" => Doing::Phone,
                "kneel" => Doing::Kneel,
                _ => Doing::Up,
            };
            let st = 1.0;
            let mut cells = Vec::new();
            if what == "walk" {
                for i in 0..8 {
                    let act = Act { pace: 1.0, phase: i as f32 / 8.0, ..person::act_of(&k, 3) };
                    cells.push(whole(Person { key: k, act, stature: st, at: Vec3::ZERO, turn: opt("turn", 1.2) }, 3.0));
                }
                return (cells, 8, UVec2::new(360, 620));
            }
            let act = Act { doing, time: 3.0, ..person::act_of(&k, 3) };
            // Bit by bit from 1.2 m: chest, hips and shoes, front and back.
            if opt("detail", 0.0) > 0.0 {
                let all = [(0.25f32, 1.28f32, 0.62), (1.45, 1.20, 0.62), (3.3, 1.28, 0.62), (0.35, 0.80, 0.62), (3.4, 0.80, 0.62), (0.9, 0.12, 0.42)];
                let collar = [(0.0f32, 1.48f32, 0.26), (0.6, 1.48, 0.26), (1.57, 1.48, 0.26), (2.5, 1.48, 0.26), (3.14, 1.48, 0.26), (-0.6, 1.48, 0.26)];
                for (t, y, tall) in if opt("detail", 0.0) > 1.0 { collar } else { all } {
                    let c = Vec3::Y * y;
                    cells.push(Cell { people: vec![Person { key: k, act, stature: st, at: Vec3::ZERO, turn: t }], eye: c + Vec3::new(1.35, 0.12, 0.0), look: c, fov: 2.0 * (tall * 0.5f32 / 1.2).atan() });
                }
                return (cells, 6, UVec2::new(420, 560));
            }
            for t in [0.3f32, 1.57, 3.14] {
                cells.push(whole(Person { key: k, act, stature: st, at: Vec3::ZERO, turn: t }, 3.0));
            }
            for t in [0.0f32, 0.7, 1.57] {
                cells.push(face(Person { key: k, act, stature: st, at: Vec3::ZERO, turn: t }, 1.0, 0.36));
            }
            (cells, 6, UVec2::new(opt("w", 420.0) as u32, opt("h", 700.0) as u32))
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str, d: f32| args.iter().find_map(|a| a.strip_prefix(name)?.strip_prefix('=')?.parse().ok()).unwrap_or(d);
    let what = args.get(1).map_or("crowd", |s| s.as_str()).to_string();
    let hour = args.get(2).and_then(|h| h.parse().ok()).unwrap_or(10.0);
    let level = if args.iter().any(|a| a == "near") { Level::Near } else { Level::Closest };
    let (cells, columns, size) = scene(&what, &opt);
    let columns = opt("cols", columns as f32) as usize;
    let size = UVec2::new(opt("w", size.x as f32) as u32, opt("h", size.y as f32) as u32);
    let shader = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/render/people_surface.wgsl")).expect("the surface shader");
    let done = vec![None; cells.len()];
    let stage = Stage { out: args[0].clone(), cells, columns, size, hour, level, now: 0, frame: 0, taking: false, done, up: Vec::new(), target: default(), shader };
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() })
            .set(bevy::log::LogPlugin { filter: "warn,wgpu_hal=off".into(), ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::audio::AudioPlugin>(),
    )
    .add_plugins(ScheduleRunnerPlugin::run_loop(std::time::Duration::ZERO))
    .add_plugins(people_rig::PeopleRigPlugin)
    .insert_resource(DirectionalLightShadowMap { size: 4096 })
    .insert_resource(stage)
    .add_systems(Startup, setup)
    // (After the plugin has put its own there.)
    .add_systems(PostStartup, |stage: Res<Stage>, mut shaders: ResMut<Assets<bevy::shader::Shader>>| people_rig::set_surface(&mut shaders, &stage.shader))
    .add_systems(Update, film);
    if let Some(r) = app.get_sub_app_mut(RenderApp) {
        r.add_systems(Render, |c: Res<PipelineCache>| WAITING.store(c.waiting_pipelines().count() as u32, Ordering::Relaxed));
    }
    app.run();
}

/// Roughly the game's sky and sun (`daylight.rs`, `look.rs`) at an hour.
struct Light {
    sun: Vec3,
    sun_color: [f32; 3],
    lux: f32,
    zenith: [f32; 3],
    horizon: [f32; 3],
    ground: [f32; 3],
    ambient: ([f32; 3], f32),
    lamp: f32,
    ev: f32,
    day: f32,
}

fn light(hour: f32) -> Light {
    // 1xx: the hour xx in the shade of a building; 2xx: an overcast.
    let shade = (100.0..200.0).contains(&hour);
    let gray = hour >= 200.0;
    let h = hour % 100.0;
    let up = ((h - 6.0) / 12.0 * std::f32::consts::PI).sin();
    let east = ((h - 6.0) / 12.0 * std::f32::consts::PI).cos();
    if !(5.9..=18.3).contains(&h) {
        return Light { sun: Vec3::new(0.4, 0.75, -0.5).normalize(), sun_color: [0.55, 0.66, 1.0], lux: 700.0, zenith: [0.004, 0.005, 0.02], horizon: [0.05, 0.03, 0.055], ground: [0.02, 0.013, 0.02], ambient: ([0.6, 0.48, 0.88], 115.0), lamp: 1.0, ev: 1.4, day: 0.0 };
    }
    let low = 1.0 - (up / 0.45).clamp(0.0, 1.0);
    let k = up.clamp(0.0, 1.0).powf(0.35);
    let mut l = Light {
        sun: Vec3::new(0.55, up.max(0.05) * 1.1, 0.55 * east + 0.25).normalize(),
        sun_color: [1.0, 0.94 - 0.30 * low, 0.84 - 0.55 * low],
        lux: 15_000.0 * k,
        zenith: [0.13 * k + 0.01, 0.27 * k + 0.02, 0.62 * k + 0.04],
        horizon: [0.62 * k + 0.05, 0.74 * k + 0.05, 0.92 * k + 0.05],
        ground: [0.21 * k, 0.20 * k, 0.18 * k],
        ambient: ([1.0, 0.93, 0.84], 165.0),
        lamp: 0.0,
        ev: 0.0 + 0.9 * low,
        day: 1.0,
    };
    if shade {
        l.lux = 0.0;
        l.ev += 0.3;
    }
    if gray {
        l.lux *= 0.08;
        l.zenith = [0.55 * k, 0.60 * k, 0.68 * k];
        l.horizon = [0.50 * k, 0.55 * k, 0.60 * k];
    }
    l
}

fn sky(l: &Light, d: Vec3) -> [f32; 3] {
    let t = d.y.clamp(-1.0, 1.0);
    let up = |a: [f32; 3], b: [f32; 3], k: f32| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k);
    if t >= 0.0 { up(l.horizon, l.zenith, t.powf(0.45)) } else { up(l.horizon.map(|c| c * 0.4), l.ground, (-t * 6.0).min(1.0)) }
}

fn cube_dir(face: u32, x: u32, y: u32, size: u32) -> Vec3 {
    let (u, v) = ((x as f32 + 0.5) / size as f32 * 2.0 - 1.0, (y as f32 + 0.5) / size as f32 * 2.0 - 1.0);
    match face {
        0 => Vec3::new(1.0, -v, -u),
        1 => Vec3::new(-1.0, -v, u),
        2 => Vec3::new(u, 1.0, v),
        3 => Vec3::new(u, -1.0, -v),
        4 => Vec3::new(u, -v, 1.0),
        _ => Vec3::new(-u, -v, -1.0),
    }
    .normalize()
}

fn cube(size: u32, levels: u32, of: impl Fn(Vec3, u32) -> [f32; 3]) -> Image {
    let half = |v: f32| half_bits(v);
    let mut data = Vec::new();
    for face in 0..6 {
        for m in 0..levels {
            let s = (size >> m).max(1);
            for y in 0..s {
                for x in 0..s {
                    let c = of(cube_dir(face, x, y, s), m);
                    for v in [c[0], c[1], c[2], 1.0] {
                        data.extend_from_slice(&half(v).to_le_bytes());
                    }
                }
            }
        }
    }
    let mut img = Image::new(Extent3d { width: size, height: size, depth_or_array_layers: 6 }, TextureDimension::D2, Vec::new(), TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    img.data = Some(data);
    img.texture_descriptor.mip_level_count = levels;
    img.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    img
}

fn half_bits(v: f32) -> u16 {
    let v = v.clamp(0.0, 60000.0);
    if v < 6.2e-5 {
        return 0;
    }
    let b = v.to_bits();
    ((((b >> 23) as i32 - 127 + 15) as u32) << 10 | (b >> 13) & 0x3FF) as u16
}

/// The mean of the sky over what a normal faces.
fn soft(l: &Light, n: Vec3, tight: f32) -> [f32; 3] {
    let (mut s, mut w) = ([0.0; 3], 0.0);
    for i in 0..400 {
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / 400.0;
        let r = (1.0 - y * y).sqrt();
        let a = i as f32 * 2.399_963;
        let d = Vec3::new(a.cos() * r, y, a.sin() * r);
        let k = n.dot(d).max(0.0).powf(tight);
        if k > 0.0 {
            let c = sky(l, d);
            for j in 0..3 {
                s[j] += c[j] * k;
            }
            w += k;
        }
    }
    s.map(|v| v / w)
}

#[derive(Component)]
struct Eye;

#[derive(Resource)]
struct Mat(Handle<RigMaterial>);

#[allow(clippy::too_many_arguments)]
fn setup(mut commands: Commands, mut stage: ResMut<Stage>, mut images: ResMut<Assets<Image>>, mut meshes: ResMut<Assets<Mesh>>, mut std: ResMut<Assets<StandardMaterial>>, mut rig: ResMut<Assets<RigMaterial>>, device: Res<RenderDevice>, mut bones: ResMut<BoneFrame>) {
    let l = light(stage.hour);
    stage.target = images.add(Image::new_target_texture(stage.size.x, stage.size.y, TextureFormat::Rgba8UnormSrgb, None));
    let c = |c: [f32; 3]| Color::linear_rgb(c[0], c[1], c[2]);
    commands.insert_resource(GlobalAmbientLight { color: c(l.ambient.0), brightness: l.ambient.1, ..default() });
    commands.spawn((
        DirectionalLight { color: c(l.sun_color), illuminance: l.lux, shadow_maps_enabled: true, contact_shadows_enabled: true, ..default() },
        CascadeShadowConfigBuilder { num_cascades: 2, minimum_distance: 0.1, maximum_distance: 40.0, first_cascade_far_bound: 8.0, ..default() }.build(),
        Transform::from_translation(l.sun * 100.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    if l.lamp > 0.0 {
        for (p, col) in [(Vec3::new(1.8, 5.5, 1.6), [1.0, 0.78, 0.52]), (Vec3::new(-3.0, 3.0, -4.0), [0.9, 0.25, 0.7])] {
            commands.spawn((PointLight { color: c(col), intensity: 90_000.0, range: 25.0, shadow_maps_enabled: false, ..default() }, Transform::from_translation(p)));
        }
    }
    let ground = std.add(StandardMaterial { base_color: Color::linear_rgb(0.24, 0.235, 0.225), perceptual_roughness: 0.95, reflectance: 0.3, ..default() });
    commands.spawn((Mesh3d(meshes.add(Plane3d::default().mesh().size(60.0, 60.0))), MeshMaterial3d(ground.clone()), NotShadowCaster));
    // A wall some way behind, as a street has.
    commands.spawn((Mesh3d(meshes.add(Cuboid::new(0.5, 9.0, 60.0))), MeshMaterial3d(std.add(StandardMaterial { base_color: Color::linear_rgb(0.30, 0.28, 0.26), perceptual_roughness: 0.95, ..default() })), Transform::from_xyz(-9.0, 4.5, 0.0), NotShadowCaster));
    let spec = cube(32, 6, |d, m| if m == 0 { sky(&l, d) } else { soft(&l, d, 200.0 / 4f32.powi(m as i32)) }.map(|v| v * 0.18));
    let diff = cube(8, 1, |d, _| soft(&l, d, 1.0));
    let env = EnvironmentMapLight { diffuse_map: images.add(diff), specular_map: images.add(spec), intensity: if l.day > 0.0 { 1000.0 } else { 550.0 }, ..default() };
    let g = |s: f32, gamma: f32, gain: f32| ColorGradingSection { saturation: s, contrast: 1.0, gamma, gain, lift: 0.0 };
    let grade = if l.day > 0.0 {
        ColorGrading { global: ColorGradingGlobal { exposure: -0.2 + l.ev, post_saturation: 1.06, midtones_range: -0.15..0.7, ..default() }, shadows: g(0.95, 1.25, 1.0), midtones: g(1.06, 1.25, 1.0), highlights: g(1.06, 1.5, 0.86) }
    } else {
        ColorGrading { global: ColorGradingGlobal { exposure: l.ev, temperature: -0.025, midtones_range: 0.2..0.7, ..default() }, shadows: g(1.07, 1.0, 1.0), midtones: ColorGradingSection { contrast: 1.07, ..g(1.06, 1.0, 1.0) }, highlights: g(1.02, 1.0, 1.0) }
    };
    commands.spawn((
        Camera3d::default(),
        Camera { clear_color: ClearColorConfig::Custom(c(sky(&l, Vec3::new(-1.0, 0.1, 0.0).normalize()))), ..default() },
        Hdr,
        Tonemapping::AcesFitted,
        grade,
        RenderTarget::Image(stage.target.clone().into()),
        Projection::Perspective(PerspectiveProjection { near: 0.05, far: 200.0, ..default() }),
        Transform::default(),
        env,
        (Msaa::Off, DepthPrepass, NormalPrepass, MotionVectorPrepass, TemporalAntiAliasing::default(), ScreenSpaceAmbientOcclusion::default(), bevy::light::ShadowFilteringMethod::Temporal),
        Eye,
    ));
    let buffer = bones.buffer(&device, false);
    let night = 1.0 - l.day;
    let mut everyone = people_rig::Pictures::new(&mut images, true).material(Vec4::new(night, 0.0, 0.0, 0.0), buffer, stage.level);
    // (The street's light as on its walls: `weathering::STREET_RGB`.)
    everyone.extension.params.lit.lamp = Vec4::new(0.56, 0.36, 0.205, 1.0) * l.lamp;
    commands.insert_resource(Mat(rig.add(everyone)));
}

fn mesh_of(data: &MeshData) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, data.positions.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, data.colors.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, data.aux_full())
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, data.tangents.clone())
        .with_inserted_indices(Indices::U32(data.indices.clone()))
}

#[allow(clippy::too_many_arguments)]
fn film(mut commands: Commands, mut stage: ResMut<Stage>, mut bones: ResMut<BoneFrame>, mut meshes: ResMut<Assets<Mesh>>, mat: Res<Mat>, mut eye: Query<(&mut Transform, &mut Projection, &mut TemporalAntiAliasing), With<Eye>>, mut exit: MessageWriter<AppExit>, time: Res<Time<Real>>) {
    let s = &mut *stage;
    if s.taking {
        return;
    }
    if s.now >= s.cells.len() {
        if s.done.iter().all(|d| d.is_some()) {
            let rows = s.done.len().div_ceil(s.columns) as u32;
            let mut sheet = image::RgbImage::new(s.size.x * s.columns as u32, s.size.y * rows);
            for (i, d) in s.done.iter().enumerate() {
                let (x, y) = ((i % s.columns) as u32 * s.size.x, (i / s.columns) as u32 * s.size.y);
                for (px, py, p) in d.as_ref().unwrap().enumerate_pixels() {
                    sheet.put_pixel(x + px, y + py, image::Rgb([p[0], p[1], p[2]]));
                }
            }
            sheet.save(&s.out).expect("saved");
            exit.write(AppExit::Success);
        }
        return;
    }
    let cell = &s.cells[s.now];
    let (mut t, mut proj, mut taa) = eye.single_mut().unwrap();
    bones.begin();
    bones.used = cell.people.len();
    for (i, p) in cell.people.iter().enumerate() {
        let b = person::pose::bones(&Look::rig_of(&p.key.base, p.key.extras.hood_up), &p.act);
        bones.at[i * FIGURE_BYTES..(i + 1) * FIGURE_BYTES].copy_from_slice(&people_rig::bone_bytes(&b));
        if s.frame == 0 {
            bones.fresh.push(i as u32);
        }
    }
    if s.frame == 0 {
        for e in s.up.drain(..) {
            commands.entity(e).despawn();
        }
        for (i, p) in cell.people.iter().enumerate() {
            let m = person::mesh(&p.key, s.level);
            if s.now == 0 {
                eprintln!("{} triangles", m.indices.len() / 3);
            }
            let e = commands.spawn((Mesh3d(meshes.add(mesh_of(&m))), MeshMaterial3d(mat.0.clone()), Transform::from_translation(p.at).with_rotation(Quat::from_rotation_y(-p.turn)).with_scale(Vec3::splat(p.stature)), bevy::camera::visibility::NoFrustumCulling, MeshTag(i as u32))).id();
            s.up.push(e);
        }
        *t = Transform::from_translation(cell.eye).looking_at(cell.look, Vec3::Y);
        if let Projection::Perspective(p) = &mut *proj {
            p.fov = cell.fov;
        }
        taa.reset = true;
    }
    s.frame += 1;
    let ready = WAITING.load(Ordering::Relaxed) == 0;
    let least = if s.now == 0 { 40 } else { 14 };
    if s.frame >= least && ready && (s.now > 0 || time.elapsed_secs() > 2.0) {
        let i = s.now;
        commands.spawn(Screenshot::image(s.target.clone())).observe(move |shot: On<ScreenshotCaptured>, mut stage: ResMut<Stage>| {
            let img = shot.image.clone().try_into_dynamic().expect("a picture").to_rgba8();
            stage.done[i] = Some(img);
            (stage.now, stage.frame, stage.taking) = (i + 1, 0, false);
        });
        s.taking = true;
    }
}
