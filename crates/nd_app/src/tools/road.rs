//! The Road tool: drawing roads, paths, track and tunnels point by point
//! at a level, stamping roundabouts, and the diamond interchange; its
//! preview (the control points at their levels; the road itself is a
//! hologram, `render::holo`).

use bevy::prelude::*;
use nd_sim::roads::RoadKind;
use nd_sim::{Gesture, Vec2 as SVec2};

use super::input::Frame;
use super::{elevation_label, Preview, Tool, ToolState};
use crate::overlay::shapes::flat_at;
use crate::selection::Selection;
use crate::sim::Sim;

/// Roundabout mode: the ring follows the pointer (or the remote pin);
/// Ctrl+wheel sizes it, a click stamps it.
pub(super) fn roundabout_input(f: &Frame, sim: &mut Sim, tools: &mut ToolState, _selection: &mut Selection) {
    let Frame { ctrl, click, ground, right_down, middle, scroll, flags, .. } = *f;
    // The pointer takes over from a centre the remote API pinned.
    if click || right_down || middle {
        tools.ring_pin = None;
    }
    // [w1-roads] A raised or sunken ring does not snap onto the junctions
    // at grade.
    let at_grade = tools.elevation.abs() < nd_sim::roads::GRADE_SEPARATION;
    tools.ring_hover = tools.ring_pin.or(if flags.pointer_over_ui { None } else { ground }).map(|p| if at_grade { sim.world.roundabout_snap(p) } else { p });
    // Ctrl+wheel sizes it (the camera leaves the wheel alone then).
    if ctrl && !flags.pointer_over_ui {
        let lines = match scroll.unit {
            bevy::input::mouse::MouseScrollUnit::Line => scroll.delta.y,
            bevy::input::mouse::MouseScrollUnit::Pixel => scroll.delta.y / 60.0,
        };
        if lines != 0.0 {
            tools.set_ring_radius(tools.ring_radius + lines * (tools.ring_radius * 0.08).max(2.0));
            tools.status = format!("Roundabout {:.0} m across.", tools.ring_radius * 2.0);
        }
    }
    if click {
        if let Some(c) = tools.ring_hover {
            let (r, lanes) = (tools.ring_radius, tools.ring_lanes);
            let level = tools.elevation;
            tools.status = match sim.world.add_roundabout_at(c, r, lanes, level) {
                Ok(_) if level != 0.0 => format!("Roundabout {:.0} m across at {} stamped into the project: roads drawn to it at its level join it, others pass under or over. Ctrl+Z undoes, Ctrl+Enter implements.", r * 2.0, elevation_label(level)),
                Ok(_) => format!("Roundabout {:.0} m across stamped into the project: roads crossing it are cut and joined, buildings in red come down. Ctrl+Z undoes, Ctrl+Enter implements.", r * 2.0),
                Err(e) => upgrade_ring(sim, c, lanes).unwrap_or_else(|| format!("No roundabout: {e}.")),
            };
        }
    }
}

/// [r17-roundabouts] A roundabout click refused over an existing ring,
/// on that ring's island: with another lane count the ring is upgraded
/// to it (its outer edge stays, the lanes come out of the island). The
/// status to show, or None when the click was not on an island.
fn upgrade_ring(sim: &mut Sim, c: SVec2, lanes: u8) -> Option<String> {
    let x = sim.world.effective_plan().roundabouts().map(|(_, x)| x).filter(|x| x.center.distance(c) < x.island_radius().max(4.0)).min_by(|a, b| a.radius.total_cmp(&b.radius))?;
    Some(if x.lanes == lanes {
        format!("That roundabout already has {lanes} lane{}: pick another lane count and click its island to change it.", if lanes == 1 { "" } else { "s" })
    } else {
        match sim.world.widen_roundabout(x.center, Some(x.radius), lanes) {
            Ok(_) => format!("Roundabout {:.0} m across set to {lanes} lanes in the project (the outer edge stays; the island gives the room). Ctrl+Z undoes, Ctrl+Enter implements.", x.outer_radius() * 2.0),
            Err(e) => format!("Not changed: {e}."),
        }
    })
}

/// Points, then Enter or a right-click lays the road (or two clicks the
/// interchange).
pub(super) fn input(f: &Frame, sim: &mut Sim, tools: &mut ToolState, _selection: &mut Selection) {
    let Frame { click, ground, finish, middle, .. } = *f;
    if ground.is_some() && (click || middle) {
        tools.cursor_pin = None;
    }
    // [fix/roads-tools] Circle: a click for the centre, a click on the edge.
    if tools.circle && !tools.interchange && tools.kind != RoadKind::Rail {
        circle_input(click, finish, ground, sim, tools);
        return;
    }
    if click {
        if let Some(p) = ground {
            let snap = ToolState::grounds_snap(sim, p, tools.kind);
            let hub = snap.is_some_and(|q| sim.world.park_hub_near(q, 0.01).is_some());
            let grounds = snap.and_then(|q| sim.world.grounds_junction_near(q, 0.01).map(|j| j.kind.label()));
            // [r4-ramp] On a road the point takes the road's height there
            // while it is the end, whatever the Level dial says.
            let dial = tools.elevation;
            let (_, snapped, level) = tools.click_road_point(sim, p, dial);
            if hub {
                tools.status = "Snapped to the park's hub: the path is laid to the park's edge gate on this side and the park's walkway carries on to the hub (the park is not cut in two).".into();
            } else if let Some(what) = grounds {
                tools.status = format!("Snapped to the {what}'s gate: the path joins its walkways there once implemented.");
            } else if snapped && !tools.interchange && (level - dial).abs() >= nd_sim::roads::GRADE_SEPARATION {
                tools.status = format!(
                    "Snapped to the road at {}: the end takes its height (the Level dial, {}, sets the points on open ground) and a junction forms there.",
                    elevation_label(level),
                    elevation_label(dial)
                );
            } else if snapped && !tools.interchange {
                tools.status = format!("Snapped to the road at {}: a junction forms there.", elevation_label(level));
            }
        }
    }
    // [interchange] The Interchange preset: the second click lays the
    // diamond (or says why not, with the spot pinned on the map).
    if tools.interchange {
        if tools.points.len() == 1 && click {
            tools.status = "Interchange: now click the other side of the highway, where the cross street ends.".into();
        }
        if tools.points.len() >= 2 {
            let (a, b) = (tools.points[0], tools.points[tools.points.len() - 1]);
            let lanes = (tools.lanes_fwd.max(1), tools.lanes_bwd.max(1));
            let layout = tools.interchange_layout;
            let over = layout == nd_sim::world::interchange::InterchangeLayout::StreetOver;
            tools.status = match sim.world.add_interchange(a, b, lanes, layout) {
                Ok((plan, ids)) => format!(
                    "Diamond interchange added to the project: {}{} ramps, a signalled junction where they meet the street on each side. Ctrl+Z undoes, Ctrl+Enter implements.",
                    if plan.kept_street { "the street under the highway kept, " } else if over { "the cross street on a bridge over the highway, " } else { "the cross street under the highway, " },
                    ids.len() - usize::from(!plan.kept_street)
                ),
                Err(r) => format!("No interchange: {} (pinned in red at {:.0}, {:.0}).", r.why, r.at.x, r.at.y),
            };
            tools.points.clear();
            tools.point_levels.clear();
        } else if finish {
            tools.points.clear();
            tools.point_levels.clear();
        }
    }
    if finish && !tools.interchange {
        finish_road(sim, tools);
    }
}

/// Enter (or a right-click, or X) in the Road tool: lay the road drawn
/// into the project, or say why not. [r19-hills] A refused road keeps its
/// points (the player's plan is never just cleared).
pub(crate) fn finish_road(sim: &mut Sim, tools: &mut ToolState) {
    topology_route(&sim.world, tools);
    {
        let mut keep = false;
        if tools.points.len() >= 2 {
            let kind = tools.kind;
            let (lf, lb) = if kind != RoadKind::Street { (0, 0) } else { (tools.lanes_fwd, tools.lanes_bwd) };
            let mut levels = tools.levels();
            // [r18-bikes] (flags 1, 2) A path drawn at grade across the
            // highway goes over it on a footbridge deck with ramps (it
            // used to be laid at grade and the highway lifted over it, the
            // path down in a walled cut); one drawn at the tunnel level
            // keeps its ends at grade with a ramp down to the bore at each
            // (it used to end in the earth).
            let mut path_note = String::new();
            let mut points = tools.points.clone();
            if kind == RoadKind::Path && !tools.circle {
                // [RA3] Not for a curved path: the deck would be placed for
                // the straight control line, not the curve that is built.
                if levels.iter().all(|l| *l == 0.0) && !tools.curved {
                    match sim.world.path_over_highways(&points, &levels) {
                        Ok(Some(over)) => {
                            if sim.world.road_refusal(&over.points, &over.levels, nd_sim::roads::WaySpec::new(kind, 0, 0, None)).is_none() {
                                path_note = format!(" It crosses the highway, so it goes over on a footbridge deck {:.1} m up with a ramp each side (draw it at the Tunnel level to go under instead).", over.deck);
                                points = over.points;
                                levels = over.levels;
                            }
                        }
                        Ok(None) => {}
                        Err(why) => path_note = format!(" Laid at grade under the highway: {why}."),
                    }
                } else if levels.iter().all(|l| *l <= nd_sim::roads::TUNNEL_LEVEL) && !tools.curved {
                    // [RA2] An end snapped onto another road (a tunnel it
                    // continues) keeps its level; only free ends ramp up.
                    let n = points.len();
                    let snapped = |i: usize| tools.point_clicks.get(i).is_some_and(|c| c.snapped) && tools.point_clicks.len() == n;
                    let (p, l) = nd_sim::world::path_over::tunnel_with_portals_keeping(&points, &levels, [!snapped(0), !snapped(n - 1)]);
                    points = p;
                    levels = l;
                    path_note = " Its ends come up to the ground on ramps (portals), so it joins the paths and pavements there.".into();
                }
            }
            // [r19-flags] Flag 32: sharp bends of a straight street rounded.
            let (points, levels) = tools.round_corners(&points, &levels);
            let elevation = if levels.iter().any(|l| *l != 0.0) { levels.clone() } else { Vec::new() };
            let curved = tools.curved && points.len() >= 3;
            // A crossing with the railway that is neither at grade
            // nor clear of it is refused, not built as a crossing
            // the track would have to dip or climb to.
            let built = if curved { nd_sim::plan::sample_curve(&points) } else { points.clone() };
            let built_levels = if curved { nd_sim::plan::sample_curve_levels(&points, &levels) } else { levels };
            if let Some(why) = sim.world.road_refusal(&built, &built_levels, nd_sim::roads::WaySpec::new(kind, lf, lb, tools.car_only_flag())) {
                // [r19-hills] The road drawn is kept (it used to be cleared,
                // so the player lost the plan): what would work is said.
                keep = true;
                tools.ensure_hill_offer(&sim.world);
                // [r19-hillx] One message: a steep refusal with a way up
                // offered says only that (its own advice to raise the road
                // contradicted the offer); the way up laid as found and
                // still refused says so (X again would lay the same).
                let laid_route = tools.is_laid_route(&points);
                tools.status = if laid_route {
                    format!("Not added: {why}. The way up was laid as found but this stretch is still refused: move a point, or use the Tunnel level there.")
                } else if is_steep_warning(&why) && matches!(tools.hill, Some(Ok(_))) {
                    format!("Not added: this road is too steep for the hill. {} Your points are kept: move them (Backspace drops the last), or Esc clears.", hill_advice(tools))
                } else {
                    format!("Not added: {why}. {} Your points are kept: move them (Backspace drops the last), or Esc clears.", hill_advice(tools))
                };
            } else {
                let n = points.len();
                let was_laid = tools.is_laid_route(&points);
                let g = Gesture::Road { points, lanes_fwd: lf, lanes_bwd: lb, curved, kind, elevation, car_only: tools.car_only_flag() };
                sim.world.add_gesture(g);
                // [r19-hills] The warnings of the road laid (a way up the hill
                // put in by the pane's button replaces the road the preview warned about).
                let laid = sim.world.road_grade_warnings(&built, &built_levels, nd_sim::roads::WaySpec::new(kind, lf, lb, tools.car_only_flag()));
                let mut laid: Vec<String> = if tools.curved { laid.into_iter().filter(|m| !m.starts_with("turns ")).collect() } else { laid };
                // [r19-hillx] The way up laid by the button is not told to zig-zag again.
                if was_laid {
                    laid.retain(|m| !m.contains("(the Road pane's way up)"));
                }
                fold_steep(&mut laid);
                laid.extend(sim.world.road_trap_warnings(&built, &built_levels, kind, lf, lb));
                let warn = if laid.is_empty() { String::new() } else { format!(" Warning: {}.", laid.join("; ")) };
                tools.status = format!("{} {} added to project ({n} points). Ctrl+Enter implements.{path_note}{warn}", if tools.curved { "Curved" } else { "Straight" }, match kind { RoadKind::Path => "path", RoadKind::Rail => "track", RoadKind::Street if tools.tunnel => "tunnel", RoadKind::Street => "road" });
            }
        }
        if !keep {
            tools.points.clear();
            tools.point_levels.clear();
        }
    }
}

/// [r4-hillside] [r19-hills] [r19-hillx] X (`x`) or the Road pane's way-up
/// button: put the way up offered in place of the road drawn (searching
/// for it now if the pointer has not rested), or say why there is none.
/// True when the road drawn is now the way up, to be laid (`finish_road`).
pub(crate) fn zigzag_asked(w: &nd_sim::World, t: &mut ToolState) -> bool {
    let asked = std::mem::take(&mut t.switchback_asked);
    let want_zigzag = t.tool == Tool::Road && asked;
    if want_zigzag {
        t.ensure_hill_offer(w);
    }
    let laid_route = t.hill.as_ref().and_then(|h| h.as_ref().ok()).map(|r| (r.summary(), r.levels.clone()));
    let zigzag = want_zigzag && t.take_switchback();
    if zigzag {
        // A raised point of the road drawn keeps its level in the route.
        if let Some((_, levels)) = &laid_route {
            if levels.len() == t.points.len() {
                t.point_levels = levels.clone();
                for (c, l) in t.point_clicks.iter_mut().zip(levels) {
                    c.level = *l;
                }
            }
        }
    } else if want_zigzag {
        t.status = match &t.hill {
            Some(Err(why)) => format!("No way up: {why}."),
            _ => "No way up is needed: the road drawn keeps within its grade (or draw the two ends first).".into(),
        };
    }
    zigzag
}

/// [r19-hillx] The Topology aware draw method: the road drawn, its steep
/// legs replaced by the way up the hill (`World::hill_route_along`), as the
/// pane's zig-zag button would; nothing when no leg is too steep or no way fits (then the usual
/// refusal or warning says why). True when the road is now the way up.
pub(crate) fn topology_route(w: &nd_sim::World, t: &mut ToolState) -> bool {
    if !t.topology || t.curved || t.circle || t.interchange || t.kind == RoadKind::Rail || t.points.len() < 2 || t.is_laid_route(&t.points.clone()) {
        return false;
    }
    let (lf, lb) = if t.kind != RoadKind::Street { (0, 0) } else { (t.lanes_fwd, t.lanes_bwd) };
    let Some(Ok(r)) = w.hill_route_along(&t.points, &t.levels(), nd_sim::roads::WaySpec::new(t.kind, lf, lb, None)) else { return false };
    let levels = r.levels.clone();
    t.switchback = Some(r.points.clone());
    t.hill = Some(Ok(r));
    if !t.take_switchback() {
        return false;
    }
    if levels.len() == t.points.len() {
        t.point_levels = levels.clone();
        for (c, l) in t.point_clicks.iter_mut().zip(&levels) {
            c.level = *l;
        }
    }
    true
}

/// [r19-hillx] The one line the Road pane and the status give for a road
/// too steep for its hill when a way up is offered (or can be looked for).
pub(crate) const TOO_STEEP_X: &str = "Too steep: click here to lay a zig-zag up the hill";

/// [r19-hillx] The grade checks that each say "this leg is too steep for
/// the land" in their own words (the network's grade, the land's climb,
/// the cutting or fill it would need, the refusal for too deep a cut): one
/// steep leg used to give three or four of these, with advice that
/// contradicted each other and the way up offered.
pub(crate) fn is_steep_warning(m: &str) -> bool {
    m.starts_with("too steep between points")
        || m.contains(" the land climbs ")
        || m.contains("cuts into the land")
        || m.contains("stands above the land")
        || m.contains("the land rises above it by")
        || m.contains("the land falls below it by")
}

/// [r19-hillx] Keep only the first steep message of `warnings`.
pub(crate) fn fold_steep(warnings: &mut Vec<String>) {
    let mut seen = false;
    warnings.retain(|m| {
        if !is_steep_warning(m) {
            return true;
        }
        !std::mem::replace(&mut seen, true)
    });
}

/// [r19-hillx] The single steep line for the Road pane, and whether it is
/// the clickable way up: every steep warning folds into it.
pub(crate) fn steep_line(tools: &ToolState) -> Option<(String, bool)> {
    let steep = tools.grade_warnings.iter().find(|m| is_steep_warning(m));
    match &tools.hill {
        Some(Ok(_)) if tools.topology => Some(("Too steep: Topology aware lays it up the hill as the hologram shows, Enter or right-click".into(), false)),
        Some(Ok(_)) => Some((TOO_STEEP_X.into(), true)),
        Some(Err(why)) => Some((format!("Too steep, and no zig-zag fits: {why}"), false)),
        None => {
            let m = steep?;
            Some(if tools.hill_request.is_some() { (TOO_STEEP_X.into(), true) } else { (format!("Too steep ({m}): draw it straight for a zig-zag up the hill"), false) })
        }
    }
}

/// [r19-hills] What would get the road drawn up its hill, for the status
/// when it is refused: the way up offered (the pane's button), the tunnel offered, or why
/// no way fits and what to try.
pub(crate) fn hill_advice(tools: &ToolState) -> String {
    match (&tools.hill, &tools.hill_tunnel) {
        (Some(Ok(r)), Some(_)) => format!("{TOO_STEEP_X} ({}); or the pane's Tunnel button bores through.", r.summary()),
        (Some(Ok(r)), None) => format!("{TOO_STEEP_X} ({}).", r.summary()),
        (_, Some(_)) => "A tunnel through the hill is offered: the pane's Tunnel button lays it.".into(),
        (Some(Err(why)), None) => format!("No way up: {why}."),
        (None, None) => "Follow the slope (a longer way across it), or raise or lower the road there.".into(),
    }
}

/// [fix/roads-tools] The circle: the first click sets the centre, the
/// second (on the edge) lays a closed curved road of the type and lanes
/// picked, at the level set; Enter or a right-click lets the centre go.
fn circle_input(click: bool, finish: bool, ground: Option<SVec2>, sim: &mut Sim, tools: &mut ToolState) {
    if finish {
        tools.points.clear();
        tools.point_levels.clear();
        return;
    }
    let Some(p) = ground.filter(|_| click) else { return };
    if tools.points.is_empty() {
        tools.push_point(p, tools.elevation);
        tools.status = "Circle: now click where its edge should run (Enter or right-click cancels).".into();
        return;
    }
    let center = tools.points[0];
    let pts = super::circle_road(center, p);
    let kind = tools.kind;
    let (lf, lb) = if kind != RoadKind::Street { (0, 0) } else { (tools.lanes_fwd, tools.lanes_bwd) };
    let levels = vec![tools.elevation; pts.len()];
    let elevation = if tools.elevation != 0.0 { levels.clone() } else { Vec::new() };
    let built = nd_sim::plan::sample_curve(&pts);
    let built_levels = nd_sim::plan::sample_curve_levels(&pts, &levels);
    let r = center.distance(pts[0]);
    tools.status = if let Some(why) = sim.world.road_refusal(&built, &built_levels, nd_sim::roads::WaySpec::new(kind, lf, lb, tools.car_only_flag())) {
        format!("Not added: {why}.")
    } else {
        sim.world.add_gesture(Gesture::Road { points: pts, lanes_fwd: lf, lanes_bwd: lb, curved: true, kind, elevation, car_only: tools.car_only_flag() });
        format!("Circular {} {:.0} m across added to project. Ctrl+Enter implements.", if kind == RoadKind::Path { "path" } else { "road" }, r * 2.0)
    };
    tools.points.clear();
    tools.point_levels.clear();
}

/// The roundabout itself is drawn by the renderer (`sync_ring_preview`);
/// here only a ring of the outer edge, lifted onto the ground.
pub(super) fn roundabout_preview(gizmos: &mut Gizmos, p: &Preview) {
    let Preview { tools, sim, .. } = *p;
    let lift = |q: SVec2| super::lift(sim, q);
    let (cyan, white) = (super::CYAN, super::WHITE);
    if let Some(r) = tools.ring_preview() {
        gizmos.circle(flat_at(lift(r.center)), r.radius + r.half_width(), cyan);
        gizmos.circle(flat_at(lift(r.center)), 1.2, white);
    }
}

/// The road itself is a hologram (render/holo.rs); here only the control
/// points, each at its level with a stalk to the ground.
pub(super) fn preview(gizmos: &mut Gizmos, p: &Preview) {
    let Preview { tools, cursor, sim, .. } = *p;
    let lift = |q: SVec2| super::lift(sim, q);
    let (cyan, white) = (super::CYAN, super::WHITE);
    // The road itself is a hologram (render/holo.rs); here only the
    // control points, each at its level with a stalk to the ground.
    let at = |p: SVec2, level: f32| Vec3::new(p.x, sim.world.ground_height(p).max(if sim.world.landscape.is_flat() { 0.0 } else { nd_sim::landscape::WATER_LEVEL }) + level + 0.8, p.y);
    // [r4-ramp] The points as the preview lays them: the pointer's is the
    // end, the last one clicked a point between.
    let cursor_at = tools.cursor_pin.or(cursor.ground);
    let (drawn, levels) = tools.road_with_cursor(&sim, cursor_at);
    let mut ctrl: Vec<SVec2> = tools.points.clone();
    // [park-paths] Drawing a path: every gate of a park or other
    // grounds near the pointer shows as a small ring (green where a
    // path is joined already); the one the pointer snaps to glows.
    let green = Color::linear_rgb(0.3, 3.0, 0.6);
    let gate_snap = tools.cursor_pin.or(cursor.ground).and_then(|c| ToolState::grounds_snap(&sim, c, tools.kind));
    if tools.kind == RoadKind::Path {
        let near = tools.cursor_pin.or(cursor.ground);
        for j in sim.world.grounds_junctions() {
            if near.is_some_and(|c| c.distance(j.pos) > 600.0) {
                continue;
            }
            let col = if j.attached { green } else { Color::linear_rgb(2.4, 1.6, 0.4) };
            gizmos.circle(flat_at(lift(j.pos)), 1.4, col);
            gizmos.circle(flat_at(lift(j.pos)), 0.6, col);
        }
        // [parks] (D5) Park hub gates: violet rings deep in the parks.
        let violet = Color::linear_rgb(1.6, 0.6, 3.0);
        for (_, h) in sim.world.park_hubs() {
            if near.is_some_and(|c| c.distance(h) > 600.0) {
                continue;
            }
            gizmos.circle(flat_at(lift(h)), 1.8, violet);
            gizmos.circle(flat_at(lift(h)), 0.8, violet);
        }
        if let Some(g) = gate_snap {
            let pulse = 1.0 + 0.25 * (p.t * 5.0).sin();
            gizmos.circle(flat_at(lift(g)), 2.6 * pulse, green);
        }
    }
    if let Some(c) = tools.cursor_pin.or(cursor.ground) {
        let (c, snapped, level) = ToolState::road_snap_level(&sim, c, tools.kind, tools.elevation, true);
        let top = at(c, level);
        let ring = if gate_snap.is_some() { green } else if snapped { white } else { cyan };
        gizmos.circle(flat_at(top), if snapped { 4.5 } else { 3.0 }, ring);
        if level != 0.0 {
            gizmos.line(at(c, 0.0), top, cyan);
        }
        ctrl.push(c);
    }
    for (i, &p) in drawn.iter().enumerate().take(tools.points.len()) {
        let l = levels.get(i).copied().unwrap_or(0.0);
        gizmos.circle(flat_at(at(p, l)), 2.0, cyan);
        if l != 0.0 {
            gizmos.line(at(p, 0.0), at(p, l), cyan);
        }
    }
    if tools.curved && ctrl.len() >= 3 {
        let mut l = levels;
        l.resize(ctrl.len(), tools.elevation);
        gizmos.linestrip(ctrl.iter().zip(&l).map(|(&p, &l)| at(p, l)).collect::<Vec<_>>(), Color::linear_rgb(0.3, 0.4, 0.5));
    }
}
