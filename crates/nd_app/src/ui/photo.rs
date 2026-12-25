//! [photo] Photo mode: every egui pane, bar, label and pin vanishes so the
//! city fills the window, for screenshots (`F10`, or the remote API's
//! `photo_mode {on}`). The UI still runs each pass, so windows keep their
//! places and state; only its drawing is thrown away, between egui's end of
//! pass and the tessellation that would paint it.
//!
//! [r45-cars] The marks the game draws into the city itself go too: the "!"
//! over an angry driver, the cross over somebody hurt, halos of favorites,
//! the selection's box and route, tools' lines. They are all gizmos (nothing
//! that belongs to the city is one), so there is one rule for them here.
//! Those that are models (a tool's hologram, the gold shell around a selected
//! building) are on layers of their own the camera then does not look at
//! (`render::depth`), and what is selected is not lifted (`LiftedNow`). A map
//! layer the player has switched on stays: it is what the picture is of.

use bevy::gizmos::config::{GizmoConfigGroup, GizmoConfigStore};
use bevy::prelude::*;
use bevy_egui::{EguiFullOutput, EguiPostUpdateSet};

use super::UiFlags;

pub(super) struct PhotoPlugin;

impl Plugin for PhotoPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, toggle_key).add_systems(
            PostUpdate,
            drop_ui_shapes.after(EguiPostUpdateSet::EndPass).before(EguiPostUpdateSet::ProcessOutput),
        ).add_systems(PostUpdate, hide_marks);
    }
}

/// `F10` flips photo mode. F10 is bound to nothing else (F5..F9, F11 and
/// F12 are camera jumps); hotkeys stand down while a text field has focus.
fn toggle_key(keys: Res<ButtonInput<KeyCode>>, mut flags: ResMut<UiFlags>) {
    if keys.just_pressed(KeyCode::F10) && !flags.keyboard_captured {
        flags.photo_mode = !flags.photo_mode;
    }
}

/// The groups map layers draw their lines with.
fn layer_group(id: std::any::TypeId) -> bool {
    fn of<G: GizmoConfigGroup>() -> std::any::TypeId {
        std::any::TypeId::of::<G>()
    }
    [of::<crate::render::LoadGizmos>(), of::<crate::render::XrayGizmos>(), of::<crate::metro_ux::MetroGizmos>()].contains(&id)
}

/// Marks in the city are drawn only outside photo mode.
fn hide_marks(flags: Res<UiFlags>, store: Option<ResMut<GizmoConfigStore>>) {
    let Some(mut store) = store else { return };
    let shown = !flags.photo_mode;
    if store.iter().any(|(id, c, _)| c.enabled != (shown || layer_group(*id))) {
        for (id, c, _) in store.iter_mut() {
            c.enabled = shown || layer_group(*id);
        }
    }
}

/// Empties the pass's shapes while photo mode is on: nothing egui laid out
/// this frame is painted. Textures still update, so fonts and thumbnails
/// are ready the moment the UI comes back.
fn drop_ui_shapes(flags: Res<UiFlags>, mut outputs: Query<&mut EguiFullOutput>) {
    if !flags.photo_mode {
        return;
    }
    for mut out in &mut outputs {
        if let Some(full) = out.0.as_mut() {
            full.shapes.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::gizmos::config::{DefaultGizmoConfigGroup, GizmoConfig};

    /// [r45-cars] Photo mode takes the marks out of the city and gives them
    /// back; a map layer's lines stay.
    #[test]
    fn photo_mode_hides_the_marks_in_the_city_but_not_a_map_layer() {
        let mut app = App::new();
        let mut store = GizmoConfigStore::default();
        store.insert(GizmoConfig::default(), DefaultGizmoConfigGroup);
        store.insert(GizmoConfig::default(), crate::overlay::selection::RouteGizmos);
        store.insert(GizmoConfig::default(), crate::render::LoadGizmos);
        app.insert_resource(store).init_resource::<UiFlags>().add_systems(Update, hide_marks);
        let mut drawn = |photo: bool| {
            app.world_mut().resource_mut::<UiFlags>().photo_mode = photo;
            app.update();
            let s = app.world().resource::<GizmoConfigStore>();
            [s.config::<DefaultGizmoConfigGroup>().0.enabled, s.config::<crate::overlay::selection::RouteGizmos>().0.enabled, s.config::<crate::render::LoadGizmos>().0.enabled]
        };
        assert_eq!(drawn(false), [true, true, true]);
        assert_eq!(drawn(true), [false, false, true]);
        assert_eq!(drawn(false), [true, true, true]);
    }
}
