//! The Bulldoze tool: a gesture, a city building or a toll booth taken
//! away, or contaminated ground cleaned up; its preview.

use bevy::prelude::*;
use nd_sim::{Gesture, Vec2 as SVec2};

use super::input::Frame;
use super::{Preview, ToolState};
use crate::selection::Selection;
use crate::sim::Sim;
use super::edit::nearest_gesture;

/// [dirty-industry] Clean-up: the hover label shows area, cost and
/// days (`render::plot_hover`); a click sends the crew.
pub(super) fn cleanup_input(f: &Frame, sim: &mut Sim, tools: &mut ToolState, _selection: &mut Selection) {
    let Frame { click, ground, .. } = *f;
    tools.hover_gesture = None;
    tools.hover_city_building = None;
    tools.hover_piece = None;
    tools.bulldoze_note = None;
    if click {
        if let Some(p) = ground {
            tools.status = match sim.world.start_cleanup(p, tools.cleanup_radius) {
                Ok(q) => format!("Clean-up crew sent: {:.0} m round, {} stained cells, paid {:.0}; digging for {} days.", q.radius, q.cells, q.cost, q.days),
                Err(e) => format!("Cannot clean up: {e}."),
            };
        }
    }
}

/// [pt-ux] The piece of road `id` a click at `p` takes: (road, metres
/// along it from, to).
fn piece_of(sim: &Sim, id: nd_sim::GestureId, p: SVec2, depth: super::Depth) -> Option<(nd_sim::GestureId, f32, f32)> {
    let piece = crate::road_select::pick(&sim.world, p, depth);
    sim.world.road_piece_span(id, piece, p).map(|(a, b)| (id, a, b))
}

/// [r25-roadfix] (A2) What a click on road piece `(id, a, b)` takes, in
/// words for the box beside the pointer: (whole road, title, lines).
fn piece_note(sim: &Sim, tools: &ToolState, (id, a, b): (nd_sim::GestureId, f32, f32)) -> (bool, String, Vec<String>) {
    let w = &sim.world;
    let at = tools.cursor_pin.or(tools.bulldoze_at).unwrap_or_default();
    let name = w.road_name(id, at).unwrap_or_else(|| "this road".into());
    let len = (b - a).abs();
    if tools.bulldoze_whole || w.road_piece_whole(id, (a, b)) {
        let why = if tools.bulldoze_whole {
            "Whole road is on (the Bulldoze pane)".to_string()
        } else {
            "no junction along it to stop at".to_string()
        };
        let click = if tools.bulldoze_whole || tools.bulldoze_confirm == Some(id) { "click to mark the whole road for removal" } else { "click twice to mark the whole road for removal" };
        (true, "Whole road".into(), vec![format!("{name}: all {len:.0} m"), why, click.into()])
    } else {
        (false, "Road piece".into(), vec![format!("{len:.0} m of {name}, junction to junction"), "the rest of the road stays".into(), "click to mark it for removal".into()])
    }
}

/// [pt-ux] What a Bulldoze click at `p` takes off a road, for the remote
/// API: the road under it and the piece.
pub(crate) fn piece_at(sim: &Sim, p: SVec2, depth: super::Depth) -> Option<(nd_sim::GestureId, f32, f32)> {
    let id = nearest_gesture(sim.world.effective_plan(), p)?.0;
    piece_of(sim, id, p, depth)
}

/// The city building under the pointer, else the gesture; a toll booth
/// first of all.
pub(super) fn input(f: &Frame, sim: &mut Sim, tools: &mut ToolState, _selection: &mut Selection) {
    let Frame { click, ground, plan, .. } = *f;
    // [pt-ux] What the pointer is over (or the remote API's pin, for the preview).
    let hover = tools.cursor_pin.or(ground);
    tools.bulldoze_at = hover;
    tools.hover_gesture = hover.and_then(|p| nearest_gesture(plan, p)).map(|(id, _)| id);
    // [free-placement] A city building under the pointer is what a
    // click takes, before the zone or road around it.
    tools.hover_city_building = hover.and_then(|p| {
        let w = &sim.world;
        let l = w.lots.values().find(|l| l.contains(p))?;
        // [r19-port] Stations and yards too (F17).
        l.building.filter(|&b| w.is_city_building(b))
    });
    if tools.hover_city_building.is_some() {
        tools.hover_gesture = None;
    }
    // [pt-ux] On a road, only the piece between its junctions under the
    // pointer goes, not the whole road.
    tools.hover_piece = match (tools.hover_gesture, hover) {
        // [r25-roadfix] (A2) "Whole road" on: all of it.
        (Some(id), Some(_)) if tools.bulldoze_whole && sim.world.gesture(id).is_some_and(|g| g.is_road()) => sim.world.road_length(id).map(|l| (id, 0.0, l)),
        (Some(id), Some(p)) => piece_of(sim, id, p, tools.depth),
        _ => None,
    };
    // [r25-roadfix] A whole road waiting for its second click: only while
    // the pointer stays on it.
    if tools.bulldoze_confirm.is_some() && tools.bulldoze_confirm != tools.hover_piece.map(|h| h.0) {
        tools.bulldoze_confirm = None;
    }
    tools.bulldoze_note = tools.hover_piece.filter(|h| Some(h.0) == tools.hover_gesture && tools.hover_city_building.is_none()).map(|h| piece_note(sim, tools, h));
    // [tolls] A click on a toll booth takes the booth away, not the road.
    if click {
        if let Some(booth) = ground.and_then(|p| sim.world.tolls.nearest(p, 8.0)).map(|b| (b.id, b.name.clone())) {
            let _ = sim.world.remove_toll(booth.0);
            tools.status = format!("{} removed.", booth.1);
            return;
        }
        if let Some(bid) = tools.hover_city_building.take() {
            tools.status = match sim.world.bulldoze_building(bid) {
                Ok(msg) => format!("{msg}; its ground goes back to the zoning plan."),
                Err(e) => format!("Cannot bulldoze: {e}."),
            };
            return;
        }
    }
    if click {
        if let Some((id, a, b)) = tools.hover_piece.filter(|h| Some(h.0) == tools.hover_gesture) {
            // [r25-roadfix] (A2) Never a whole road from one click: with
            // Whole road off, the first click on a road that would go whole
            // asks, the second (on the same road) marks it.
            let whole = sim.world.road_piece_whole(id, (a, b));
            if whole && !tools.bulldoze_whole && tools.bulldoze_confirm != Some(id) {
                tools.bulldoze_confirm = Some(id);
                let name = sim.world.road_name(id, ground.unwrap_or_default()).unwrap_or_else(|| "this road".into());
                tools.status = format!("This takes the whole of {name} ({:.0} m): it has no junction along it to stop at. Click it again to mark it for removal.", (b - a).abs());
                tools.bulldoze_note = Some(piece_note(sim, tools, (id, a, b)));
                return;
            }
            tools.bulldoze_confirm = None;
            let left = sim.world.remove_road_piece(id, a, b);
            tools.status = match left {
                0 => format!("Whole road ({:.0} m) marked for removal. Ctrl+Enter implements.", (b - a).abs()),
                _ => format!("Road piece ({:.0} m) marked for removal; the rest stays. Ctrl+Enter implements.", (b - a).abs()),
            };
        } else if let Some(id) = tools.hover_gesture {
            sim.world.remove_gesture(id);
            tools.status = "Marked for removal. Ctrl+Enter implements.".into();
        }
    }
}

/// What a click would take, in red.
pub(super) fn preview(gizmos: &mut Gizmos, p: &Preview) {
    let Preview { tools, sim, plan, .. } = *p;
    let lift = |q: SVec2| super::lift(sim, q);
    let red = super::RED;
    // [free-placement] The city building a click would bulldoze.
    if let Some(l) = tools.hover_city_building.and_then(|b| sim.world.buildings.get(b)).and_then(|b| sim.world.lots.get(b.lot)) {
        let mut pts: Vec<Vec3> = l.polygon.iter().map(|&p| lift(p)).collect();
        if pts.len() >= 3 {
            if let Some(&first) = pts.first() { pts.push(first); }
            gizmos.linestrip(pts, red);
        }
    }
    // [pt-ux] A road's piece a click takes: red and thick; the rest of
    // the road faint.
    if let Some((id, a, b)) = tools.hover_piece.filter(|h| Some(h.0) == tools.hover_gesture) {
        if let Some(g) = plan.gestures.get(&id) {
            let line = g.road_polyline();
            // The rest of the road, which stays: a thin dim line.
            gizmos.linestrip(line.iter().map(|&p| lift(p) + Vec3::Y * 0.3), Color::linear_rgb(0.22, 0.08, 0.08));
            // The piece a click takes: a red band across the road, ends marked.
            let piece = nd_sim::plan::polyline_between(&line, a, b);
            let half = if let Gesture::Road { lanes_fwd, lanes_bwd, kind, .. } = g { nd_sim::roads::WaySpec::new(*kind, *lanes_fwd, *lanes_bwd, None).widths().carriageway } else { 4.0 };
            let side = |i: usize| {
                let (p, q) = if i + 1 < piece.len() { (piece[i], piece[i + 1]) } else { (piece[i.saturating_sub(1)], piece[i]) };
                let d = (q - p).normalize_or_zero();
                SVec2::new(-d.y, d.x)
            };
            // [r30-roads] The pieces built for it there, as the click takes
            // them (the drawn line for a road only planned).
            let built = sim.world.road_piece_lines(id, (a, b));
            if built.is_empty() {
                for k in -3..=3 {
                    let off = half * 0.85 * k as f32 / 3.0;
                    gizmos.linestrip(piece.iter().enumerate().map(|(i, &p)| lift(p + side(i) * off) + Vec3::Y * 0.5), red);
                }
            }
            for (p, q) in built {
                let n = (q - p).normalize_or_zero().perp();
                for k in -3..=3 {
                    let off = n * (half * 0.85 * k as f32 / 3.0);
                    gizmos.line(lift(p + off) + Vec3::Y * 0.5, lift(q + off) + Vec3::Y * 0.5, red);
                }
            }
            for i in [0, piece.len().saturating_sub(1)] {
                let end = piece[i];
                let n = side(i) * (half + 1.5);
                for up in [0.5, 1.5, 2.5] {
                    gizmos.line(lift(end - n) + Vec3::Y * up, lift(end + n) + Vec3::Y * up, red);
                }
            }
            return;
        }
    }
    if let Some(id) = tools.hover_gesture {
        if let Some(g) = plan.gestures.get(&id) {
            let mut pts: Vec<Vec3> = g.points().iter().map(|&p| lift(p)).collect();
            if !g.is_road() && pts.len() >= 3 {
                if let Some(&first) = pts.first() { pts.push(first); }
            }
            gizmos.linestrip(pts, red);
        }
    }
}
