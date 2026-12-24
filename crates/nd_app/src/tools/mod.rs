//! Player tools: draw roads and zones into a project, paint parcels with the
//! zone brush or marquee, edit control points, bulldoze gestures, inspect
//! things. Undo/redo/implement live here too.
//!
//! One file per tool (`road`, `zone`, `edit`, `bulldoze`, `buildings`,
//! `transit`, `rail`; Inspect is `pick`), each with its input and its
//! preview; the input frame in `input`; the state in `state` and `kinds`.

pub(crate) mod buildings;
pub(crate) use buildings::{dam_click, dam_readout};
mod bulldoze;
mod crosswalk;
pub(crate) use bulldoze::piece_at as road_piece_at;
mod edit;
pub(crate) use edit::remote_drag as edit_drag;
pub(crate) use edit::remote_insert as edit_insert;
pub use edit::{picked_joint, point_grade_notes, set_point_level, step_point_level};
mod input;
mod kinds;
pub mod line_edit;
pub mod metro_edit;
mod pick;
mod plan_cache;
mod rail;
#[cfg(test)]
pub(crate) mod ramp_tests;
#[cfg(test)]
mod hill_tests;
pub(crate) mod road;
mod state;
mod transit;
mod zone;

use bevy::prelude::*;
use nd_sim::Vec2 as SVec2;

use crate::camera::{Cursor, OrbitCamera};
use crate::overlay::OverlaySet;
use crate::sim::{Sim, SimSet};
use crate::ui::UiFlags;

pub(crate) use input::tool_input;
pub use kinds::*;
pub(crate) use pick::{building_prism, pick, pick_click, Click};
pub use plan_cache::EffectivePlan;
pub use state::*;
pub use zone::marquee_rect;
pub(crate) use crate::selection::apply_pick;
pub use crate::selection::Selection;

pub struct ToolsPlugin;

impl Plugin for ToolsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ToolState>()
            .init_resource::<EffectivePlan>()
            .add_plugins(crate::overlay::OverlayPlugin)
            .add_systems(Update, (tool_input, crate::road_select::keep_on_rebuild, zone::follow_zone_tool).chain().in_set(SimSet::Input))
            // [fix/review-app] After the sim step, like the meshes: drawn in
            // Input, outlines and rings used the pre-tick state and last
            // frame's `frac`, so at speed the gold box trailed its car.
            .add_systems(Update, draw_gizmos.in_set(OverlaySet::Draw))
            .add_systems(Update, (path_trim_toasts, connectivity_toasts).in_set(SimSet::Sync));
    }
}

/// [r30-roads] One snap rule: a point put down this close to a road (out
/// from its kerb) or a junction lands on it, the radius the build lands a
/// dropped end with (`roads::END_SNAP_RADIUS`; the tool's 8 m and the
/// build's 9 m were two numbers for one rule). The same radius picks in
/// the Edit tool: a control point (`nearest_control_point`), a joint to
/// hover or drag (`World::joint_at`), and snaps a path to a pavement or to
/// a grounds gate or park hub (`ToolState::road_snap_level`, `grounds_snap`).
pub(crate) const POINT_PICK_RADIUS: f32 = nd_sim::roads::END_SNAP_RADIUS;

/// [park-paths] A path cut back because the park (or other grounds) it was
/// joined to went: say so.
fn path_trim_toasts(sim: Res<Sim>, mut flags: ResMut<UiFlags>, mut generation: Local<Option<u64>>, mut unbuilt: Local<usize>) {
    // [r27-crossings] Once, on loading a city from before: the automatic
    // mid-block crosswalks are gone (the load's events do not reach the
    // frame, so the world keeps the note for the city just loaded).
    let loaded = *generation != Some(sim.generation);
    if loaded {
        *generation = Some(sim.generation);
        *unbuilt = 0;
        if let Some((removed, kept)) = sim.world.crosswalks.removed_on_load {
            let kept = if kept > 0 { format!(" The {kept} you had set up (push buttons, footbridges, removed ones) stay.") } else { String::new() };
            flags.message = format!("Streets no longer get automatic mid-block crosswalks: {removed} were taken away.{kept} Place your own with the Crosswalk tool (Build, Roads, Special).");
        }
    }
    // [r40-junction] Footbridges the player built that have no pavement for
    // their stairs now (the streets changed under them): said on load and
    // whenever an edit leaves more of them. The rule is kept, so each comes
    // back when the streets give it room.
    let waiting = &sim.world.walk.unbuilt_footbridges;
    if waiting.len() > *unbuilt {
        let n = waiting.len();
        let what = if n == 1 { "A footbridge you built has".to_string() } else { format!("{n} footbridges you built have") };
        let note = format!("{what} no pavement beside the street for its stairs since the streets changed: the crosswalk is open there, and the bridge comes back when the streets leave room.");
        flags.message = if loaded && sim.world.crosswalks.removed_on_load.is_some() { format!("{} {note}", flags.message) } else { note };
        flags.message_at = waiting.first().map(|p| bevy::math::Vec2::new(p.x, p.y));
    }
    *unbuilt = waiting.len();
    for e in &sim.events {
        if let nd_sim::SimEvent::PathTrimmed { removed, grounds, .. } = e {
            flags.message = if *removed {
                format!("The {} a path was joined to is gone: the path is removed.", grounds.label())
            } else {
                format!("The {} a path was joined to is gone: the path is cut back to its last point.", grounds.label())
            };
        }
        // [r4-edge-bridges] A footbridge (or push button) over a junction's
        // leg goes with the leg; the junction's others stay.
        if let nd_sim::SimEvent::CrossingRuleRemoved { upgrade, street, .. } = e {
            use nd_sim::junctions::CrossingUpgrade;
            let what = match upgrade {
                CrossingUpgrade::Footbridge => "footbridge",
                CrossingUpgrade::Button => "push-button crossing",
                _ => "crossing setting",
            };
            let over = if street.is_empty() { "the street it crossed".to_string() } else { street.clone() };
            flags.message = format!("The {what} over {over} was taken down: that street no longer meets the junction.");
        }
        // [r26-lanepaths] Lane paths set at a junction that changed.
        if let nd_sim::SimEvent::LanePathsDropped { at, street, why } = e {
            let from = if street.is_empty() { "a street".to_string() } else { street.clone() };
            flags.message = format!("The lane paths set for {from} at a junction were dropped ({why}): its lanes are automatic again.");
            flags.message_at = Some(bevy::math::Vec2::new(at.x, at.y));
        }
        // [r5-fixes] Why a free airlift is in the air. [r40-crossing] Why
        // a level crossing's lights went out with a train waiting.
        if let nd_sim::SimEvent::Airlift { text, at } | nd_sim::SimEvent::CrossingCleared { text, at } = e {
            flags.message = text.clone();
            // [r19-notify] Where it lands: the toast's "Zoom to".
            flags.message_at = Some(bevy::math::Vec2::new(at.x, at.y));
        }
    }
}

/// [pt-walk] A new connectivity alert (repeated failed trips, a newly
/// stranded area with people in it): toast it. Alerts already there when
/// the city loads are not repeated.
fn connectivity_toasts(sim: Res<Sim>, mut flags: ResMut<UiFlags>, mut seen: Local<Option<(String, u32)>>) {
    let k = &sim.world.connectivity;
    let game = sim.world.identity.game_id.clone();
    let newest = k.next_seq;
    match seen.as_ref() {
        Some((g, s)) if *g == game => {
            if let Some(a) = k.alerts.iter().filter(|a| a.seq >= *s).last() {
                flags.message = a.text.clone();
                // [r19-notify] Where to look: the toast's "Zoom to".
                flags.message_at = Some(bevy::math::Vec2::new(a.pos.x, a.pos.y));
            }
        }
        _ => {}
    }
    *seen = Some((game, newest));
}

/// The previews' colours.
const CYAN: Color = Color::linear_rgb(1.4, 1.6, 1.8);
const RED: Color = Color::linear_rgb(3.0, 0.2, 0.4);
const WHITE: Color = Color::linear_rgb(3.0, 3.0, 3.0);

/// A point of a preview, a little over the built surface.
fn lift(sim: &Sim, p: SVec2) -> Vec3 {
    Vec3::new(p.x, 0.8 + nd_procgen::drawn_ground::surface(&sim.world, p), p.y)
}

/// What a tool's preview reads.
#[derive(Clone, Copy)]
struct Preview<'a> {
    tools: &'a ToolState,
    cursor: &'a Cursor,
    sim: &'a Sim,
    /// The effective plan, re-synced so a point dragged this frame draws
    /// where it is.
    plan: &'a nd_sim::Plan,
    /// The camera's yaw.
    yaw: f32,
    /// Seconds since start, for pulses.
    t: f32,
}

/// The tools' gizmos: the bus lines and rage marks (`overlay::routes`),
/// then the active tool's preview.
#[allow(clippy::too_many_arguments)]
fn draw_gizmos(mut gizmos: Gizmos, tools: Res<ToolState>, cursor: Res<Cursor>, sim: Res<Sim>, mut eplan: ResMut<EffectivePlan>, cams: Query<&OrbitCamera>, time: Res<Time>, cam_mode: Res<crate::camera::CameraMode>) {
    // Re-sync so a point dragged by `tool_input` this frame draws where it is.
    let plan = eplan.sync(&sim.world);
    let t = time.elapsed_secs();
    crate::overlay::routes::rage_marks(&mut gizmos, &sim, t, cams.iter().next(), cam_mode.street());
    crate::overlay::routes::bus_lines(&mut gizmos, &tools, &cursor, &sim, t);
    let p = Preview { tools: &tools, cursor: &cursor, sim: &sim, plan, yaw: cams.iter().next().map_or(0.0, |c| c.yaw), t };
    let g = &mut gizmos;
    match tools.tool {
        Tool::Zone if tools.zone_mode != ZoneMode::Polygon => zone::paint_preview(g, &p),
        Tool::Road if tools.roundabout => road::roundabout_preview(g, &p),
        Tool::Road => road::preview(g, &p),
        Tool::Zone => zone::polygon_preview(g, &p),
        Tool::Edit => edit::preview(g, &p),
        Tool::Bulldoze => bulldoze::preview(g, &p),
        Tool::Rail if tools.dock.is_some() => rail::dock_preview(g, &p),
        Tool::Buildings => buildings::draw_build_preview(g, &tools, &cursor, &sim),
        Tool::Rail => rail::preview(g, &p),
        Tool::Transit => {}
        Tool::Inspect => {}
        // [districts] drawn by `district_tool::district_gizmos`
        Tool::District => {}
    }
}
