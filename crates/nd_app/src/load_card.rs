//! [r23-fix] The card over a newly loaded city while its shaders compile.
//!
//! The few seconds of stutter after a load (r22-fix) are the GPU pipelines
//! being built: some 100 shader variants when the game starts and some 40
//! more when the first city shows (PBR and prepass for each mesh layout).
//! While they build, the render thread stalls (6 fps, 150-180 ms frames on
//! this machine for up to 15 s after a load made soon after start). They
//! are only built for what is on screen, so the city has to be drawn for
//! them to start: it is drawn under a dark card ("Preparing the city") and
//! the card lifts once no pipeline has been waiting for a while, so the
//! first seconds the player sees are smooth. Render only.
//!
//! The card is left out of screenshots (a pending `Screenshot` hides it),
//! and `ND_LOAD_CARD=0` turns it off.

use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::view::screenshot::Screenshot;
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::sim::Sim;

/// Pipelines the render world has queued and not built yet (set each frame).
static WAITING: AtomicU32 = AtomicU32::new(0);

/// Frames in a row with no pipeline waiting before the card lifts.
const QUIET_FRAMES: u32 = 20;
/// The card stays up at least this long (s), so it does not flash.
const MIN_UP: f32 = 0.4;
/// And never longer than this (s).
const MAX_UP: f32 = 40.0;

/// The card's state for `frame_stats`: up now (1/0), and how long it was
/// up the last time (ms).
static UP: AtomicU32 = AtomicU32::new(0);
static LAST_UP_MS: AtomicU32 = AtomicU32::new(0);

/// [`UP`] and [`LAST_UP_MS`]: (up now, seconds it was up last).
pub fn card_state() -> (bool, f32) {
    (UP.load(Ordering::Relaxed) == 1, LAST_UP_MS.load(Ordering::Relaxed) as f32 / 1000.0)
}

/// Pipelines waiting to be built now.
pub fn pipelines_waiting() -> u32 {
    WAITING.load(Ordering::Relaxed)
}

#[derive(Resource, Default)]
pub struct LoadCard {
    /// The `Sim::generation` the card was last raised for.
    generation: Option<u64>,
    /// When it went up, while it is up.
    since: Option<std::time::Instant>,
    quiet: u32,
    /// How long it was up the last time (s), for `frame_stats`.
    pub last_up: f32,
}

impl LoadCard {
    pub fn up(&self) -> bool {
        self.since.is_some()
    }
}

pub struct LoadCardPlugin;

impl Plugin for LoadCardPlugin {
    fn build(&self, app: &mut App) {
        if std::env::var("ND_LOAD_CARD").is_ok_and(|v| v == "0") {
            return;
        }
        app.init_resource::<LoadCard>().add_systems(Update, track).add_systems(EguiPrimaryContextPass, draw);
        if let Some(r) = app.get_sub_app_mut(RenderApp) {
            r.add_systems(Render, count_waiting.in_set(RenderSystems::Cleanup));
        }
    }
}

fn count_waiting(cache: Res<PipelineCache>) {
    WAITING.store(cache.waiting_pipelines().count() as u32, Ordering::Relaxed);
}

/// Raise the card when a different city starts (not the first city: the
/// title screen covers the start), lift it when the pipelines are built.
fn track(sim: Res<Sim>, mut card: ResMut<LoadCard>) {
    let generation = sim.generation;
    match card.generation {
        None => {
            card.generation = Some(generation);
            return;
        }
        Some(g) if g != generation => {
            card.generation = Some(generation);
            card.since = Some(std::time::Instant::now());
            card.quiet = 0;
            UP.store(1, Ordering::Relaxed);
        }
        _ => {}
    }
    let Some(since) = card.since else { return };
    card.quiet = if pipelines_waiting() == 0 { card.quiet + 1 } else { 0 };
    let up = since.elapsed().as_secs_f32();
    if (card.quiet >= QUIET_FRAMES && up >= MIN_UP) || up >= MAX_UP {
        card.since = None;
        card.last_up = up;
        UP.store(0, Ordering::Relaxed);
        LAST_UP_MS.store((up * 1000.0) as u32, Ordering::Relaxed);
    }
}

fn draw(mut contexts: EguiContexts, card: Option<Res<LoadCard>>, shots: Query<(), With<Screenshot>>) {
    let Some(card) = card else { return };
    if !card.up() || !shots.is_empty() {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let screen = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("r23_load_card")));
    painter.rect_filled(screen, 0.0, egui::Color32::from_rgba_unmultiplied(6, 5, 10, 250));
    let n = pipelines_waiting();
    let c = screen.center();
    painter.text(c, egui::Align2::CENTER_CENTER, "PREPARING THE CITY", egui::FontId::proportional(28.0), egui::Color32::from_rgb(120, 230, 240));
    let sub = if n > 0 { format!("building shaders: {n} to go") } else { "almost there".to_string() };
    painter.text(c + egui::vec2(0.0, 34.0), egui::Align2::CENTER_CENTER, sub, egui::FontId::proportional(15.0), egui::Color32::from_rgb(200, 190, 210));
    ctx.request_repaint();
}
