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
//! [r38-load] The card also covers the load itself (the save read on a worker
//! thread, `ui::saves::start_load`) and the city's first drawing, spread over
//! frames (`render::first_build`); it keeps moving, so the window never
//! looks hung, and takes the clicks meant for the city under it.
//!
//! The card is left out of screenshots (a pending `Screenshot` hides it),
//! and `ND_LOAD_CARD=0` turns it off.

use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::view::screenshot::Screenshot;
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::render::first_build::FirstBuild;
use crate::sim::Sim;

/// Pipelines the render world has queued and not built yet (set each frame),
/// and all it was ever asked for.
static WAITING: AtomicU32 = AtomicU32::new(0);
static ASKED: AtomicU32 = AtomicU32::new(0);

/// Frames in a row with no pipeline waiting before the card lifts.
const QUIET_FRAMES: u32 = 20;
/// The card stays up at least this long (s), so it does not flash.
const MIN_UP: f32 = 0.4;
/// And never longer than this (s) for shaders alone.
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

/// Pipelines asked for since the start. [r46-trees] More of them after the
/// card has lifted: something came into view whose shader nobody had waited
/// for, and it is flat or missing until that is built.
pub fn pipelines() -> u32 {
    ASKED.load(Ordering::Relaxed)
}

#[derive(Resource, Default)]
pub struct LoadCard {
    /// The `Sim::generation` the card was last raised for.
    generation: Option<u64>,
    /// When it went up, while it is up.
    since: Option<std::time::Instant>,
    /// A new city came in since it went up (else the load failed).
    city: bool,
    /// When the city under it was drawn (shaders may still be building).
    drawn: Option<std::time::Instant>,
    quiet: u32,
    /// What is going on now.
    step: &'static str,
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
    ASKED.store(cache.pipelines().count() as u32, Ordering::Relaxed);
}

/// Raise the card when a load or a different city starts (not the first
/// city: the title screen covers the start), lift it when the city is drawn
/// and the pipelines are built, or when the load failed.
fn track(sim: Res<Sim>, saves: Res<crate::ui::Saves>, first: Res<FirstBuild>, mut card: ResMut<LoadCard>) {
    let new_city = card.generation.replace(sim.generation).is_some_and(|g| g != sim.generation);
    if (saves.loading() || new_city) && card.since.is_none() {
        card.since = Some(std::time::Instant::now());
        card.city = false;
        UP.store(1, Ordering::Relaxed);
    }
    card.city |= new_city;
    let Some(since) = card.since else { return };
    let busy = saves.loading() || sim.full_rebuild || first.active();
    if busy {
        card.step = if saves.loading() { "reading the save" } else { first.step() };
        card.drawn = None;
        card.quiet = 0;
        return;
    }
    let drawn = *card.drawn.get_or_insert_with(std::time::Instant::now);
    card.step = if pipelines_waiting() > 0 { "building shaders" } else { "almost there" };
    card.quiet = if pipelines_waiting() == 0 { card.quiet + 1 } else { 0 };
    let up = since.elapsed().as_secs_f32();
    // A failed load: straight back to where it was started from.
    if !card.city || (card.quiet >= QUIET_FRAMES && up >= MIN_UP) || drawn.elapsed().as_secs_f32() >= MAX_UP {
        card.drawn = None;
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
    // Over the title screen too; the clicks stop here.
    let area = egui::Area::new(egui::Id::new("r23_load_card")).order(egui::Order::Tooltip).fixed_pos(screen.min).show(ctx, |ui| {
        ui.allocate_rect(screen, egui::Sense::click_and_drag());
        ui.painter().clone()
    });
    let painter = area.inner.with_clip_rect(screen);
    painter.rect_filled(screen, 0.0, egui::Color32::from_rgba_unmultiplied(6, 5, 10, 250));
    let n = pipelines_waiting();
    let c = screen.center();
    painter.text(c, egui::Align2::CENTER_CENTER, "PREPARING THE CITY", egui::FontId::proportional(28.0), egui::Color32::from_rgb(120, 230, 240));
    let sub = if n > 0 && card.drawn.is_some() { format!("{}: {n} to go", card.step) } else { card.step.to_string() };
    painter.text(c + egui::vec2(0.0, 34.0), egui::Align2::CENTER_CENTER, sub, egui::FontId::proportional(15.0), egui::Color32::from_rgb(200, 190, 210));
    // A light running along a line, so it shows the game is at work.
    let (half, y) = (170.0, c.y + 62.0);
    let t = (ctx.input(|i| i.time) * 0.6).rem_euclid(1.0) as f32;
    let line = |a: f32, b: f32, color| painter.line_segment([egui::pos2(c.x + a * half, y), egui::pos2(c.x + b * half, y)], egui::Stroke::new(3.0, color));
    line(-1.0, 1.0, egui::Color32::from_rgb(38, 34, 52));
    let at = t * 2.6 - 1.3;
    line((at - 0.3).clamp(-1.0, 1.0), (at + 0.3).clamp(-1.0, 1.0), egui::Color32::from_rgb(120, 230, 240));
    ctx.request_repaint();
}
