//! [r27-crossings] The Road tool's Crosswalk mode: click a street to place
//! a crosswalk (a zebra, a push-button crossing or a footbridge, as picked
//! in the options), press on a placed one and drag to move it, click one to
//! take it away. Each step is one undo (the options' button, or the remote
//! `crosswalk` command). The sim side is `nd_sim::world::crosswalk_tool`.

use bevy::prelude::*;
use nd_sim::world::crosswalk_tool::PICK_M;

use super::input::Frame;
use super::ToolState;
use crate::sim::Sim;

/// A press released within this many metres of where it went down is a
/// click (take it away), further a drag (move it).
const DRAG_M: f32 = 3.0;

pub(super) fn input(f: &Frame, sim: &mut Sim, tools: &mut ToolState) {
    let Some(p) = f.ground else { return };
    if f.click && !f.flags.pointer_over_ui {
        if sim.world.crosswalks.placed_near(p, PICK_M).is_some() {
            tools.crosswalk_drag = Some(p);
            tools.status = "Drag to move this crosswalk, or let go here to take it away.".into();
        } else {
            let kind = tools.crosswalk_kind;
            tools.status = match sim.world.place_crosswalk(p, kind) {
                Ok(at) => format!("{} placed at ({:.0}, {:.0}).", what(kind), at.x, at.y),
                Err(e) => format!("No crosswalk here: {e}."),
            };
        }
    }
    if f.buttons.just_released(MouseButton::Left) {
        if let Some(from) = tools.crosswalk_drag.take() {
            tools.status = if from.distance(p) < DRAG_M {
                match sim.world.remove_crosswalk(from) {
                    Ok(()) => "Crosswalk taken away.".into(),
                    Err(e) => format!("Not taken away: {e}."),
                }
            } else {
                match sim.world.move_crosswalk(from, p) {
                    Ok(at) => format!("Crosswalk moved to ({:.0}, {:.0}).", at.x, at.y),
                    Err(e) => format!("Not moved: {e}."),
                }
            };
        }
    }
}

fn what(kind: nd_sim::junctions::CrossingUpgrade) -> &'static str {
    match kind {
        nd_sim::junctions::CrossingUpgrade::Button => "Push-button crossing",
        nd_sim::junctions::CrossingUpgrade::Footbridge => "Footbridge",
        _ => "Zebra",
    }
}
