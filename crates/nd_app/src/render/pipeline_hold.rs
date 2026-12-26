//! [r40-view] BH-18: a camera's new look waits for its pipelines.
//!
//! Bevy compiles render pipelines on worker threads and simply leaves out of
//! the picture whatever has no compiled pipeline yet. A camera's pipeline
//! key holds its effects (anti-aliasing, the depth, normal and motion
//! prepasses, SSAO, contact shadows, the tone curve, ...), so when the
//! graphics tier changes (by hand, or by the auto throttle after the long
//! frames of a camera jump) every material needs a new pipeline at once.
//! Until each was compiled its meshes were missing: walls, roads and the
//! ground gone, their shadows (other views, unchanged) still drawn; once the
//! picture was all white.
//!
//! So on the frame a camera's key changes the render thread waits for the
//! pipelines that change queued: one longer frame in place of seconds of a
//! half-drawn city. Shadow and light views are left to compile in the
//! background as before (a street lamp's light coming on a frame late is
//! not a missing city).
//!
//! [r45-polish] So is a camera that fills an image and not the window. The
//! first autosave of a new game takes its picture through a camera with a
//! look of its own, and the city stopped for 5.7 s for it on a busy machine.
//! Whoever takes such a picture waits until no pipeline is on its way
//! (`load_card::pipelines_waiting`), and the game goes on.

use bevy::camera::NormalizedRenderTarget;
use bevy::prelude::*;
use bevy::render::camera::{DirtySpecializations, ExtractedCamera};
use bevy::render::render_resource::{CachedRenderPipelineId, PipelineCache};
use bevy::render::view::ExtractedView;
use bevy::render::{Render, RenderApp, RenderSystems};

pub(super) struct PipelineHoldPlugin;

impl Plugin for PipelineHoldPlugin {
    fn build(&self, app: &mut App) {
        if let Some(r) = app.get_sub_app_mut(RenderApp) {
            r.add_systems(Render, hold_for_camera_pipelines.after(RenderSystems::PrepareBindGroups).before(RenderSystems::Render));
        }
    }
}

/// Frames the hold lasts after a camera's key changed: entities that come
/// into view on the next frame are specialised then.
const HOLD_FRAMES: u8 = 2;

/// Whether what a camera draws is on the screen as it draws it.
fn on_screen(target: Option<&NormalizedRenderTarget>) -> bool {
    matches!(target, Some(NormalizedRenderTarget::Window(_)))
}

/// Whether the pipeline key of a camera on the screen changed this frame.
fn camera_key_changed(dirty: &DirtySpecializations, cameras: &Query<(&ExtractedView, &ExtractedCamera)>) -> bool {
    !dirty.views.is_empty() && cameras.iter().any(|(v, c)| on_screen(c.target.as_ref()) && dirty.views.contains(&v.retained_view_entity))
}

fn hold_for_camera_pipelines(dirty: Res<DirtySpecializations>, cameras: Query<(&ExtractedView, &ExtractedCamera)>, mut cache: ResMut<PipelineCache>, mut left: Local<u8>) {
    if camera_key_changed(&dirty, &cameras) {
        *left = HOLD_FRAMES;
    }
    if *left == 0 {
        return;
    }
    *left -= 1;
    wait_for_pipelines(&mut cache);
}

/// Start every queued pipeline and wait until none is still compiling.
pub(super) fn wait_for_pipelines(cache: &mut PipelineCache) {
    let _t = crate::frame_stats::span("hold_for_camera_pipelines");
    // A pipeline whose shader import is not loaded yet goes back to the
    // queue: a few rounds at most, never a wait for an asset.
    for _ in 0..4 {
        cache.process_queue();
        let waiting: Vec<usize> = cache.waiting_pipelines().collect();
        if waiting.is_empty() {
            return;
        }
        for id in waiting {
            cache.block_on_render_pipeline(CachedRenderPipelineId::new(id));
        }
    }
    cache.process_queue();
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::window::WindowRef;

    /// The city waits for what is on the screen, not for a save's picture.
    #[test]
    fn a_picture_does_not_stop_the_game() {
        let window = WindowRef::Primary.normalize(Some(Entity::PLACEHOLDER)).expect("a window");
        assert!(on_screen(Some(&NormalizedRenderTarget::Window(window))));
        assert!(!on_screen(Some(&NormalizedRenderTarget::Image(Handle::<Image>::default().into()))) && !on_screen(None));
    }
}
