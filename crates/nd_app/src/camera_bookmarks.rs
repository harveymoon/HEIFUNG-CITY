//! [r23-views] Camera bookmarks: four saved views per city.
//!
//! Shift+F1..F4 keeps the orbit camera's view (target, distance, pitch,
//! heading) in that slot; F1..F4 flies back to it. F1-F4 had no binding
//! (F5-F12 are the camera jumps, quality, Flag for Claude and photo mode).
//! The remote API's `camera {bookmark_save: n}` / `camera {bookmark: n}`
//! do the same. Views are kept per city (its game id) in
//! `camera_bookmarks.ron` in the game's home folder, so they survive a
//! restart and never touch the save.

use std::collections::BTreeMap;
use std::sync::Mutex;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::camera::{CameraFly, CameraMode, OrbitCamera};
use crate::sim::Sim;
use crate::ui::UiFlags;

/// How many bookmarks a city has.
pub const SLOTS: usize = 4;
/// The file, relative to the home folder.
pub const FILE: &str = "camera_bookmarks.ron";

/// One kept view.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub target: [f32; 2],
    pub distance: f32,
    pub pitch: f32,
    pub yaw: f32,
}

type Book = BTreeMap<String, [Option<View>; SLOTS]>;

/// The bookmarks of every city, loaded on first use.
static BOOK: Mutex<Option<Book>> = Mutex::new(None);

fn city_key(sim: &Sim) -> String {
    let id = &sim.world.identity;
    if id.game_id.is_empty() { format!("unnamed:{}", id.name) } else { id.game_id.clone() }
}

fn with_book<T>(f: impl FnOnce(&mut Book) -> T) -> T {
    let mut g = BOOK.lock().unwrap_or_else(|e| e.into_inner());
    let book = g.get_or_insert_with(|| std::fs::read_to_string(FILE).ok().and_then(|t| ron::from_str(&t).ok()).unwrap_or_default());
    f(book)
}

/// Keep `cam`'s view in `slot` (0-based) for this city, and write the file.
pub fn save(sim: &Sim, slot: usize, cam: &OrbitCamera) -> Result<View, String> {
    if slot >= SLOTS {
        return Err(format!("bookmark slot {} out of 1..{SLOTS}", slot + 1));
    }
    let v = View { target: [cam.target.x, cam.target.z], distance: cam.distance, pitch: cam.pitch, yaw: cam.yaw };
    let key = city_key(sim);
    let text = with_book(|b| {
        b.entry(key).or_default()[slot] = Some(v);
        ron::ser::to_string_pretty(b, ron::ser::PrettyConfig::default()).map_err(|e| e.to_string())
    })?;
    std::fs::write(FILE, text).map_err(|e| format!("{FILE}: {e}"))?;
    Ok(v)
}

/// The view kept in `slot` (0-based) for this city.
pub fn get(sim: &Sim, slot: usize) -> Option<View> {
    let key = city_key(sim);
    with_book(|b| b.get(&key).and_then(|s| s.get(slot).copied().flatten()))
}

/// Fly to the view in `slot`; false when the slot is empty.
pub fn recall(sim: &Sim, slot: usize, fly: &mut CameraFly) -> Option<View> {
    let v = get(sim, slot)?;
    fly.to_view(Vec2::from(v.target), v.distance, v.pitch, v.yaw);
    Some(v)
}

/// F1..F4 fly to a bookmark, Shift+F1..F4 keep one (orbit camera only).
pub(crate) fn bookmark_keys(keys: Res<ButtonInput<KeyCode>>, sim: Res<Sim>, mode: Res<CameraMode>, mut flags: ResMut<UiFlags>, mut fly: ResMut<CameraFly>, mut follow: ResMut<crate::camera::CameraFollow>, q: Query<&OrbitCamera>) {
    if flags.keyboard_captured || *mode != CameraMode::Orbit {
        return;
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    if ctrl {
        return;
    }
    for (slot, k) in [KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4].into_iter().enumerate() {
        if !keys.just_pressed(k) {
            continue;
        }
        if shift {
            let Ok(cam) = q.single() else { return };
            flags.message = match save(&sim, slot, cam) {
                Ok(_) => format!("View {} kept: F{} flies back to it", slot + 1, slot + 1),
                Err(e) => format!("View not kept: {e}"),
            };
        } else if recall(&sim, slot, &mut fly).is_some() {
            follow.stop();
            flags.message = format!("View {}", slot + 1);
        } else {
            flags.message = format!("No view {} kept yet: Shift+F{} keeps the view you have now", slot + 1, slot + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_round_trip_through_ron() {
        let mut b: Book = BTreeMap::new();
        b.entry("g1".into()).or_default()[2] = Some(View { target: [240.0, 1650.0], distance: 600.0, pitch: 0.5, yaw: 3.1 });
        let t = ron::ser::to_string_pretty(&b, ron::ser::PrettyConfig::default()).unwrap();
        let back: Book = ron::from_str(&t).unwrap();
        assert_eq!(back, b);
        assert_eq!(back["g1"][0], None);
    }
}
