//! [r23-saves] (GAP-3) The Esc menu and the question before quitting.
//!
//! - **Esc menu**: Esc with nothing else to let go of (no points, drag,
//!   selection, follow, line being drawn, Walk or Drive, City Data, a text
//!   field) opens a small menu: Resume, Save, Load, Title, Settings, Quit.
//!   Esc again (or Resume) closes it. The city keeps its pause state.
//! - **Quit**: the window's X, Alt+F4 and the menu's Quit all come here
//!   (`WindowPlugin::close_when_requested` is off). With unsaved work
//!   (`Sim::unsaved_work`: play time or edits since the last save; the
//!   autosave does not count) the game asks: Save and quit, Quit without
//!   saving, Cancel. Without, it quits at once. Either way it waits for an
//!   autosave or quick save still being written.

use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowCloseRequested};
use bevy_egui::egui;

use super::windows::Info;
use super::{hint, Saves, UiCtx, UiFlags, GOLD, WARN};
use crate::camera::{CameraFly, CameraFollow, CameraMode};
use crate::sim::Sim;
use crate::tools::{Selection, ToolState};

/// Esc opens or closes the menu when nothing else takes it. Runs in
/// `PreUpdate` after the input flags, before the camera and the tools,
/// and uses the key up when it opens or closes the menu.
#[allow(clippy::too_many_arguments)]
pub(crate) fn esc_key(mut keys: ResMut<ButtonInput<KeyCode>>, mut flags: ResMut<UiFlags>, mode: Res<CameraMode>, follow: Res<CameraFollow>, fly: Res<CameraFly>, tools: Res<ToolState>, selection: Res<Selection>, saves: Res<Saves>) {
    if !keys.just_pressed(KeyCode::Escape) || flags.keyboard_captured || flags.search_esc {
        return;
    }
    if flags.quit_prompt {
        flags.quit_prompt = false;
        keys.clear_just_pressed(KeyCode::Escape);
        return;
    }
    if flags.esc_menu {
        flags.esc_menu = false;
        keys.clear_just_pressed(KeyCode::Escape);
        return;
    }
    let idle = !flags.data_view
        && !flags.photo_mode
        && !saves.title
        && *mode == CameraMode::Orbit
        && follow.target.is_none()
        && !fly.flying()
        && matches!(*selection, Selection::None)
        && tools.points.is_empty()
        && tools.drag.is_none()
        && tools.stroke.is_none()
        && tools.line_edit.is_none()
        && tools.metro_edit.is_none()
        && tools.metro_draft.is_empty()
        && tools.cable.stops.is_empty()
        && tools.dam.is_none()
        && tools.junction_editor.is_none();
    if idle {
        flags.esc_menu = true;
        keys.clear_just_pressed(KeyCode::Escape);
    }
}

/// The window's X and Alt+F4: quit, or ask first when there is unsaved
/// work. Other windows (none today) close as before. Then, once a quit is
/// decided, wait for the save writers and exit.
pub(crate) fn close_requests(mut commands: Commands, mut requests: MessageReader<WindowCloseRequested>, primary: Query<Entity, With<PrimaryWindow>>, sim: Res<Sim>, mut flags: ResMut<UiFlags>, mut saves: ResMut<Saves>, mut exit: MessageWriter<AppExit>) {
    for r in requests.read() {
        if primary.get(r.window).is_ok() {
            request_quit(&sim, &mut flags);
        } else {
            commands.entity(r.window).try_despawn();
        }
    }
    if flags.quit_now {
        // [r23-saves] A save's map picture still being rendered (Save and
        // quit) gets up to 3 s of frames first.
        let since = *saves.quit_wait.get_or_insert_with(std::time::Instant::now);
        if saves.pictures_pending() && since.elapsed().as_secs_f32() < 3.0 {
            return;
        }
        flags.quit_now = false;
        saves.quit_wait = None;
        saves.wait_for_writers();
        exit.write(AppExit::Success);
    }
}

/// Quit now, or ask first when there is unsaved work.
pub fn request_quit(sim: &Sim, flags: &mut UiFlags) {
    flags.esc_menu = false;
    if sim.unsaved_work() {
        flags.quit_prompt = true;
    } else {
        flags.quit_now = true;
    }
}

/// The Esc menu and the quit question, over everything.
pub fn window(ctx: &egui::Context, p: &mut UiCtx) {
    if p.flags.quit_prompt {
        quit_prompt(ctx, p);
        return;
    }
    if !p.flags.esc_menu {
        return;
    }
    let mut open = true;
    egui::Window::new("Menu").id(egui::Id::new("esc_menu")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).order(egui::Order::Foreground).open(&mut open).show(ctx, |ui| {
        ui.set_width(240.0);
        let big = |t: &str| egui::Button::new(egui::RichText::new(t).strong().font(crate::ui::theme::lead())).min_size(egui::vec2(240.0, 34.0));
        ui.vertical_centered(|ui| {
            if ui.add(big("Resume")).clicked() {
                p.flags.esc_menu = false;
            }
            if ui.add(big("Save")).on_hover_text(format!("Quick save: {} and a dated slot", crate::saves::LATEST)).clicked() {
                super::saves::save_now_in_background(p.sim, p.saves, p.flags);
                p.flags.esc_menu = false;
            }
            if ui.add(big("Load…")).on_hover_text("The Saves window: every save, newest first").clicked() {
                Info::Saves.set_open(ctx, true);
                p.flags.esc_menu = false;
            }
            if ui.add(big("Title screen")).on_hover_text("The cities and their saves (the city here stays as it is, paused)").clicked() {
                p.saves.title = true;
                p.flags.esc_menu = false;
            }
            if ui.add(big("Settings…")).clicked() {
                Info::Settings.set_open(ctx, true);
                p.flags.esc_menu = false;
            }
            // [r25-site] The data credits of a real-place city.
            if ui.add(big("Credits…")).on_hover_text("The open data a real-place city is made from").clicked() {
                super::credits::set_open(ctx, true);
                p.flags.esc_menu = false;
            }
            if ui.add(big("Quit")).clicked() {
                request_quit(p.sim, p.flags);
            }
        });
        if p.sim.unsaved_work() {
            hint(ui, "This city has unsaved changes.");
        }
    });
    if !open {
        p.flags.esc_menu = false;
    }
}

/// Save and quit, quit without saving, or cancel.
fn quit_prompt(ctx: &egui::Context, p: &mut UiCtx) {
    egui::Window::new("Quit HEIFUNG://CITY?").id(egui::Id::new("quit_prompt")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).order(egui::Order::Foreground).show(ctx, |ui| {
        ui.set_width(360.0);
        let w = &p.sim.world;
        let name = if w.identity.name.trim().is_empty() { nd_sim::identity::UNNAMED.to_string() } else { w.identity.name.clone() };
        ui.label(egui::RichText::new(format!("{name} has unsaved changes (day {}, {}).", w.clock.day() + 1, w.clock.format_hhmm())).color(GOLD));
        hint(ui, "Quitting without saving loses them (the last autosave keeps what it had).");
        if p.flags.message.starts_with("save failed") {
            ui.label(egui::RichText::new(&p.flags.message).color(WARN));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(egui::RichText::new("Save and quit").strong()).clicked() {
                super::saves::save_now(p.sim, p.saves, p.flags);
                if !p.sim.unsaved_work() {
                    p.flags.quit_prompt = false;
                    p.flags.quit_now = true;
                }
            }
            if ui.button("Quit without saving").clicked() {
                p.flags.quit_prompt = false;
                p.flags.quit_now = true;
            }
            if ui.button("Cancel").clicked() {
                p.flags.quit_prompt = false;
            }
        });
    });
}
