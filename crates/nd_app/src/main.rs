//! HEIFUNG://CITY: Bevy front end. The simulation lives in `nd_sim`; this
//! crate renders it, drives it, and gives the player tools.

// The remote's longest replies (a building's card) are one `json!` each, and
// it takes a step of recursion a field.
#![recursion_limit = "256"]

mod air_select;
mod rider_pose;
mod assets;
/// [sound] The synthesised sound: the mixer, UI cues, the ambience beds.
mod audio;
/// [overlay] What is drawn over the city: the selection, previews, highlights.
mod overlay;
/// [build-highlight] A Build window section's buildings and service areas on the map.
mod build_highlight;
mod camera;
mod camera_bookmarks;
/// [laptop-nav] Navigation input for touchpads, keys, the on-screen pad and remote desktops.
mod nav;
/// [chase-cam] The chase camera's maths: pose, smoothing, ground, cut-away.
mod chase;
/// [r5-drive] Drive mode: the player at the wheel of a car.
mod drive;
/// [fix/review-app] The one reset of app state when a different city starts.
mod city_reset;
/// [committee] The mayor's AI committee in the running game.
mod committee;
/// [sweep-sim] Crash logs beside the saves: panics and failed allocations.
mod crash;
/// [r15-polish] Gamepads through gilrs with its panics contained.
mod gamepad;
/// [r15-polish] Drop the window cameras' views before the swapchain is remade.
mod swapchain;
/// [directory] Every business and person as sortable rows (City Data's Directory).
mod directory;
mod district_tool;
mod fire_scene;
mod flags;
// [r6-perf] Frame times for the remote `frame_stats`.
mod frame_stats;
/// [home] Saves, flags and settings beside the exe, not wherever it was started.
mod home;
mod load_card;
mod map_layers;
/// [camera] Favourites' gold, a person's place posts, a robot's route.
mod marks;
/// [memory] The process's memory counters (the remote `memory` command).
mod memory;
/// [metro-ux] The Metro map layer and drawing lines station to station.
mod metro_ux;
/// [cable] The cable car line tool, its panel and station card.
mod cable_ux;
/// [toll-inspect] Picking and outlining toll booths.
mod toll_select;
/// [road-inspect] Picking and outlining street pieces, and the road card's figures.
mod road_select;
mod rv_select;
/// [r14-foodtrucks] Food trucks to select.
mod truck_select;
/// [r18-water] Private boats as things to select.
mod boat_select;
/// [r34-builders] Site machines and site crews to select.
mod machine_select;
/// [K34] A shipping container selected.
mod box_select;
mod remote;
mod saves;
mod render;
/// [overlay] What the player has selected, checked after every step.
mod selection;
mod sim;
/// [r7-sim-thread] The sim on its own thread.
mod sim_thread;
/// [dock-access] "Connect here" marks on unjoined dock and station street stubs.
mod stub_marks;
mod pressure_where;
mod tools;
mod train_select;
mod truck_way;
/// [ferry-routes] Ferry routes on the water when a terminal or ship is selected.
mod ferry_select;
mod ui;
/// [viewer] The building viewer: city buildings and the style catalogue on a turntable, with notes.
mod viewer;
// [r37-app] (audit 20) What a vehicle is, for the app.
mod vehicle_kind;

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use bevy::window::WindowResolution;

/// The starting window size: `ND_WINDOW=WxH`, else 1600 x 900.
fn window_size() -> WindowResolution {
    let parsed = std::env::var("ND_WINDOW").ok().and_then(|v| {
        let (w, h) = v.trim().split_once(['x', 'X'])?;
        Some((w.trim().parse::<u32>().ok()?, h.trim().parse::<u32>().ok()?))
    });
    let (w, h) = parsed.filter(|&(w, h)| w >= 320 && h >= 240).unwrap_or((1600, 900));
    WindowResolution::new(w, h)
}

fn main() {
    // [home] First: every relative path from here on is inside the home folder.
    match home::enter() {
        Ok((home, copied)) => {
            eprintln!("home folder: {}", home.display());
            // [r23-saves] The one-time copy of the old exe-folder home.
            if let Some(c) = copied {
                eprintln!("home folder: {c}");
            }
        }
        Err(e) => eprintln!("home folder not entered ({e}); using the working directory"),
    }
    crash::install();
    // [r16-tidy] The sim takes a depot's room from its yard layout (styles
    // live in nd_procgen).
    nd_procgen::install_sim_hooks();
    let mut app = App::new();
    // [r25-art] `ND_DESPAWN_TRACE=1`: every entity that goes is logged with
    // what it was (see `despawn_trace`), for finding double despawns.
    if std::env::var("ND_DESPAWN_TRACE").is_ok_and(|v| v == "1") {
        app.add_systems(Last, despawn_trace);
    }
    app.insert_resource(ClearColor(Color::linear_rgb(0.02, 0.018, 0.028)))
        // [sound] Bevy's own audio is not used (`nd_audio` synthesises
        // everything); left in, it would hold a second, idle output stream.
        // [r15-polish] Bevy's gilrs plugin is replaced by `gamepad`'s, which
        // contains gilrs' panics (they crashed the game with no pad attached).
        .add_plugins(DefaultPlugins.build().disable::<bevy::audio::AudioPlugin>().disable::<bevy::gilrs::GilrsPlugin>().set(WindowPlugin {
            primary_window: Some(Window {
                title: "HEIFUNG://CITY".into(),
                // `ND_WINDOW=1268x900` for another starting size (UI layout checks).
                resolution: window_size(),
                // `ND_NO_VSYNC=1` for measuring frame rates.
                present_mode: if std::env::var("ND_NO_VSYNC").is_ok_and(|v| v == "1") { bevy::window::PresentMode::AutoNoVsync } else { bevy::window::PresentMode::AutoVsync },
                ..default()
            }),
            // [r23-saves] The X and Alt+F4 ask first when there is unsaved
            // work (`ui::game_menu::close_requests`).
            close_when_requested: false,
            ..default()
        }))
        .add_plugins((gamepad::SafeGamepadPlugin, swapchain::SwapchainGuardPlugin))
        .add_plugins((bevy::diagnostic::FrameTimeDiagnosticsPlugin::default(), bevy::render::diagnostic::MeshAllocatorDiagnosticPlugin))
        .add_plugins(frame_stats::FrameStatsPlugin)
        // [r20-photo] `ND_GPU_TIMING=1`: Bevy's render diagnostics (GPU timestamp
        // queries per render pass, DX12/Vulkan); `frame_stats` reports them as `gpu`.
        .add_plugins(frame_stats::GpuTimingPlugin)
        .add_systems(Update, window_icon)
        .add_plugins(bevy_egui::EguiPlugin::default())
        .add_plugins((CorePlugins, WorldViewPlugins, PlayerPlugins, remote::RemotePlugin))
        .run();
}

/// [r25-art] `ND_DESPAWN_TRACE=1`: log every entity that has gone since the
/// last frame with the components it had (`[despawn-trace] 13050v1 was
/// Mesh3d, CraneHead, ...`). Bevy's "Entity despawned" warning for a second
/// despawn names only the entity's id, not the system or what the entity
/// was; with this in the same log the ids join up and the component names
/// say whose it was. Walks every entity every frame: for a diagnosis run
/// only.
fn despawn_trace(world: &mut World, mut seen: Local<bevy::platform::collections::HashMap<Entity, bevy::ecs::archetype::ArchetypeId>>, mut names: Local<bevy::platform::collections::HashMap<bevy::ecs::archetype::ArchetypeId, String>>) {
    let mut q = world.query::<EntityRef>();
    let now: Vec<(Entity, bevy::ecs::archetype::ArchetypeId)> = q.iter(world).map(|e| (e.id(), e.archetype().id())).collect();
    let alive: bevy::platform::collections::HashSet<Entity> = now.iter().map(|(e, _)| *e).collect();
    seen.retain(|e, a| {
        if alive.contains(e) {
            return true;
        }
        let what = names.entry(*a).or_insert_with(|| {
            world.archetypes().get(*a).map_or_else(String::new, |ar| ar.components().iter().filter_map(|c| world.components().get_info(*c)).map(|i| i.name().shortname().to_string()).collect::<Vec<_>>().join(", "))
        });
        eprintln!("[despawn-trace] {e} was {what}");
        false
    });
    for (e, a) in now {
        seen.insert(e, a);
    }
}

/// [refactor/app] The game's plugins by domain (review 3.5): a new module
/// registers in its group, not in `main`.
///
/// The simulation and what keeps it: assets, the sim, flags, crash logs and
/// the reset when a different city starts.
struct CorePlugins;

impl PluginGroup for CorePlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add(assets::GameAssetsPlugin).add(sim::SimPlugin).add(flags::FlagsPlugin).add(crash::CrashPlugin).add(city_reset::CityResetPlugin)
    }
}

/// What is drawn: the camera, the renderer, map layers, marks and the
/// overlays over the city.
struct WorldViewPlugins;

impl PluginGroup for WorldViewPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(camera::CameraPlugin)
            .add(load_card::LoadCardPlugin)
            .add(drive::DrivePlugin)
            .add(render::RenderPlugin)
            .add(map_layers::MapLayersPlugin)
            .add(marks::MarksPlugin)
            .add(metro_ux::MetroUxPlugin)
            .add(cable_ux::CableUxPlugin)
            .add(build_highlight::BuildHighlightPlugin)
            .add(stub_marks::StubMarksPlugin)
            .add(pressure_where::PressureWherePlugin)
            .add(ferry_select::FerrySelectPlugin)
    }
}

/// What the player works with: tools, the UI, the committee.
struct PlayerPlugins;

impl PluginGroup for PlayerPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add(tools::ToolsPlugin).add(ui::UiPlugin).add(district_tool::DistrictToolPlugin).add(committee::CommitteePlugin).add(viewer::ViewerPlugin).add(audio::SoundPlugin)
    }
}

/// The HEIFUNG://CITY icon on the window and its taskbar button, set once the
/// winit window exists (winit windows live on the main thread, hence the
/// marker).
fn window_icon(mut done: Local<bool>, primary: Query<Entity, With<bevy::window::PrimaryWindow>>, _main: bevy::ecs::system::NonSendMarker) {
    if *done {
        return;
    }
    let Ok(entity) = primary.single() else { return };
    bevy::winit::WINIT_WINDOWS.with_borrow(|windows| {
        let Some(window) = windows.get_window(entity) else { return };
        const RGBA: &[u8] = include_bytes!("../../../assets/brand/icon_256.rgba");
        if let Ok(icon) = winit::window::Icon::from_rgba(RGBA.to_vec(), 256, 256) {
            window.set_window_icon(Some(icon));
        }
        *done = true;
    });
}
