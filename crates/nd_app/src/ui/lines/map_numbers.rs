//! [r19-busnums] Big stop numbers over the map while a line is edited or
//! open in the Lines window (Harvey: "when editing a bus line, we need to
//! show big numbers over them indicating what stop each one is").
//!
//! Each stop of the line gets a round badge at the top of its marker post:
//! a disc in the line's colour, ringed white and dark, with the number in
//! route order (1, 2, 3 ...) in white with a dark outline, so it reads over
//! any ground and apart from the map's alert markers. A two-way line's way-back
//! stops (`BusStop::back`, which come after the way out) count again as
//! "B1", "B2" ... A metro line's stations are numbered in order. The badge
//! grows and shrinks with the zoom (a 14 m disc, clamped to 34-64 points across)
//! and is gone once the line is closed or editing ends. The Lines window's
//! diagram labels its stops with the same numbers ([`stop_labels`]).
//!
//! Render only: draws with egui over the 3D view, reads the world, never
//! writes it.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use nd_sim::Vec2 as SVec2;

use crate::sim::Sim;
use crate::tools::{Tool, ToolState, TransitMode};

/// The stop numbers of a line, in route order, from whether each stop is on
/// the way back: the way out counts 1, 2, 3 ...; the way back counts again
/// as "B1", "B2" ...
pub fn stop_labels(back: impl IntoIterator<Item = bool>) -> Vec<String> {
    let (mut out, mut ret) = (0, 0);
    back.into_iter()
        .map(|b| {
            if b {
                ret += 1;
                format!("B{ret}")
            } else {
                out += 1;
                format!("{out}")
            }
        })
        .collect()
}

/// The number of stop `i` of a bus line (the same as the map's badge);
/// `"?"` past the end.
pub fn bus_stop_label(r: &nd_sim::transit::BusRoute, i: usize) -> String {
    stop_labels(r.stops.iter().map(|s| s.back)).into_iter().nth(i).unwrap_or_else(|| "?".into())
}

/// The world size of a badge (metres across) and its clamp on screen
/// (points across), so it scales with the zoom but stays readable.
const BADGE_WORLD: f32 = 14.0;
const BADGE_MIN: f32 = 34.0;
const BADGE_MAX: f32 = 64.0;
/// How high over the road the badge sits: the top of the selected line's
/// marker post (`overlay::routes::bus_lines`, 1.2 + 9 m).
const BADGE_LIFT: f32 = 10.2;

/// Which line's stops to number: the bus line being edited; else the metro
/// line being edited; else, with the Lines window open, the bus or metro
/// line open in it (not a bus line in the Buses tool's metro mode, which
/// hides the bus lines).
enum Numbered {
    Bus(nd_sim::RouteId),
    Metro(nd_sim::MetroLineId),
}

fn numbered(w: &nd_sim::World, tools: &ToolState, lines_open: bool) -> Option<Numbered> {
    if let Some(e) = tools.line_edit.filter(|e| w.transit.routes.contains_key(e.route)) {
        return Some(Numbered::Bus(e.route));
    }
    if let Some(e) = tools.metro_edit.as_ref().filter(|e| w.subway.lines.contains_key(e.line)) {
        return Some(Numbered::Metro(e.line));
    }
    if !lines_open {
        return None;
    }
    let metro_mode = tools.tool == Tool::Transit && tools.transit_mode == TransitMode::Metro;
    if let Some(r) = tools.route_sel.filter(|r| !metro_mode && w.transit.routes.contains_key(*r)) {
        return Some(Numbered::Bus(r));
    }
    tools.metro_sel.filter(|l| w.subway.lines.contains_key(*l)).map(Numbered::Metro)
}

/// The badges over the map (see the module docs).
pub fn stop_numbers(mut contexts: EguiContexts, sim: Res<Sim>, tools: Res<ToolState>, cams: Query<(&Camera, &GlobalTransform), With<crate::camera::OrbitCamera>>) -> Result {
    let w = &sim.world;
    if w.transit.routes.is_empty() && w.subway.lines.is_empty() {
        return Ok(());
    }
    let Some((camera, gt)) = cams.iter().next() else { return Ok(()) };
    let ctx = contexts.ctx_mut()?;
    if crate::ui::city_data::is_open(ctx) {
        return Ok(());
    }
    let Some(which) = numbered(w, &tools, super::super::Info::Lines.is_open(ctx)) else { return Ok(()) };
    // (position on the ground, label) in route order, and the colour.
    let (stops, col): (Vec<(SVec2, String)>, egui::Color32) = match which {
        Numbered::Bus(id) => {
            let r = &w.transit.routes[id];
            (r.stops.iter().map(|s| s.pos).zip(stop_labels(r.stops.iter().map(|s| s.back))).collect(), super::line_color(r.color))
        }
        Numbered::Metro(id) => {
            let l = &w.subway.lines[id];
            let labels = stop_labels(l.stations.iter().map(|_| false));
            (l.stations.iter().zip(labels).filter_map(|(s, t)| w.metro_platform(*s).map(|p| (p, t))).collect(), super::metro_color(l.color))
        }
    };
    if stops.is_empty() {
        return Ok(());
    }
    let screen = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("line_stop_numbers")));
    let halo = egui::Color32::from_black_alpha(235);
    let mut placed: Vec<egui::Pos2> = Vec::with_capacity(stops.len());
    for (p, label) in &stops {
        let top = Vec3::new(p.x, nd_procgen::drawn_ground::surface(w, *p) + BADGE_LIFT, p.y);
        let (Ok(a), Ok(b)) = (camera.world_to_viewport(gt, top), camera.world_to_viewport(gt, top + Vec3::Y * BADGE_WORLD)) else { continue };
        let mut pos = crate::ui::theme::to_points(ctx, a);
        let across = (crate::ui::theme::to_points(ctx, b) - pos).length().clamp(BADGE_MIN, BADGE_MAX);
        let rad = across * 0.5;
        // A way-back stop sits across the street from its twin: nudge a
        // badge that would cover one already drawn down below it.
        for _ in 0..3 {
            if placed.iter().any(|q| q.distance(pos) < rad * 1.6) {
                pos.y += rad * 1.8;
            }
        }
        if !screen.expand(rad).contains(pos) {
            continue;
        }
        placed.push(pos);
        // A disc filled with the line's colour, ringed white then dark, so
        // it stands out from the map's own red and amber alert markers.
        painter.circle_filled(pos, rad + 2.0, egui::Color32::from_black_alpha(200));
        painter.circle_filled(pos, rad, col);
        painter.circle_stroke(pos, rad - 1.0, egui::Stroke::new((rad * 0.1).max(2.0), egui::Color32::WHITE));
        let size = if label.len() >= 3 { rad * 0.82 } else if label.len() == 2 { rad * 0.98 } else { rad * 1.25 };
        let font = crate::ui::theme::display(size);
        let o = (size * 0.07).max(1.5);
        for off in [egui::vec2(o, o), egui::vec2(-o, o), egui::vec2(o, -o), egui::vec2(-o, -o), egui::vec2(o, 0.0), egui::vec2(-o, 0.0), egui::vec2(0.0, o), egui::vec2(0.0, -o)] {
            painter.text(pos + off, egui::Align2::CENTER_CENTER, label, font.clone(), halo);
        }
        painter.text(pos, egui::Align2::CENTER_CENTER, label, font, egui::Color32::WHITE);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loop_counts_its_stops_in_route_order() {
        assert_eq!(stop_labels([false, false, false, false]), ["1", "2", "3", "4"]);
        assert!(stop_labels(std::iter::empty()).is_empty());
    }

    #[test]
    fn a_two_way_lines_way_back_counts_again_with_a_b() {
        // Four stops out, then the far kerbs of stops 3 and 2 on the way back.
        assert_eq!(stop_labels([false, false, false, false, true, true]), ["1", "2", "3", "4", "B1", "B2"]);
    }

    #[test]
    fn the_diagram_and_the_map_share_the_numbers() {
        let mk = |back: bool| nd_sim::transit::BusStop { segment: nd_sim::roads::SegmentId(0), pos: SVec2::ZERO, stats: Default::default(), back };
        let mut r = nd_sim::transit::BusRoute::new("Red Line".into(), 1);
        r.stops = vec![mk(false), mk(false), mk(false), mk(true)];
        assert_eq!(bus_stop_label(&r, 0), "1");
        assert_eq!(bus_stop_label(&r, 2), "3");
        assert_eq!(bus_stop_label(&r, 3), "B1");
        assert_eq!(bus_stop_label(&r, 9), "?");
    }
}
