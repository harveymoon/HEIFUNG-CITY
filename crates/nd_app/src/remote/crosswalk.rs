//! [r27-crossings] `crosswalk`: the Road tool's Crosswalk mode by remote.
//! `action`: `place` (at, kind: zebra|button|footbridge), `move` (at, to),
//! `remove` (at), `undo` (the last step), `list` (the default): the
//! crosswalks the player placed (mid-block; a junction's are the
//! `intersection` command's).

use nd_sim::junctions::CrossingUpgrade;
use nd_sim::World;
use serde_json::{json, Value};

use super::view::*;

pub fn command(cmd: &Value, w: &mut World) -> Result<Value, String> {
    let action = opt_str(cmd, "action")?.unwrap_or("list").to_ascii_lowercase();
    let done = match action.as_str() {
        "list" => None,
        "place" | "add" => {
            let at = opt_vec2(cmd, "at")?.ok_or("place: at [x,y] on a street")?;
            let kind = match opt_str(cmd, "kind")? {
                None => CrossingUpgrade::None,
                Some(k) => match CrossingUpgrade::parse(k) {
                    Some(u @ (CrossingUpgrade::None | CrossingUpgrade::Button | CrossingUpgrade::Footbridge)) => u,
                    _ => return Err("kind: zebra|button|footbridge".into()),
                },
            };
            let p = w.place_crosswalk(at, kind)?;
            Some(json!({ "placed": v2(p), "kind": kind_label(kind) }))
        }
        "move" => {
            let at = opt_vec2(cmd, "at")?.ok_or("move: at [x,y] (a placed crosswalk) and to [x,y]")?;
            let to = opt_vec2(cmd, "to")?.ok_or("move: to [x,y]")?;
            let p = w.move_crosswalk(at, to)?;
            Some(json!({ "moved_to": v2(p) }))
        }
        "remove" | "delete" => {
            let at = opt_vec2(cmd, "at")?.ok_or("remove: at [x,y] (a placed crosswalk)")?;
            w.remove_crosswalk(at)?;
            Some(json!({ "removed": v2(at) }))
        }
        "undo" => Some(json!({ "undone": w.undo_crosswalk()? })),
        other => return Err(format!("unknown action {other:?}: list|place|move|remove|undo")),
    };
    let placed: Vec<Value> = w.placed_crosswalks().into_iter().map(|(at, dir, u)| json!({ "at": v2(at), "dir": v2(dir), "kind": kind_label(u) })).collect();
    Ok(json!({ "ok": true, "done": done, "placed": placed, "treasury": round(w.economy.treasury), "undo": w.crosswalks.tool_undo.as_ref().map(|u| u.label.clone()) }))
}

/// A placed crosswalk's kind as the command takes it.
fn kind_label(u: CrossingUpgrade) -> &'static str {
    match u {
        CrossingUpgrade::None => "zebra",
        u => u.label(),
    }
}
