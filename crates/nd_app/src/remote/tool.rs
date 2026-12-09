//! `tool`: the active tool and its settings, as if picked in the UI.

use nd_sim::roads::RoadKind;
use nd_sim::{GestureId, RailFacility};
use serde_json::{json, Value};

use super::ctx::Ctx;
use super::view::*;
use super::junction;
use crate::tools::{Tool, ToolState, TransitMode, ZoneMode, BRUSH_MAX, BRUSH_MIN, ROAD_PRESETS};

pub(super) fn tool_state(t: &ToolState) -> Value {
    json!({
        "name": tool_name(t.tool), "district": { "selected": t.district.selected, "mode": format!("{:?}", t.district.mode).to_lowercase(), "radius": t.district.radius, "erase": t.district.erase, "points": t.district.points.len() }, "road_kind": road_kind_name(t.kind), "lanes_fwd": t.lanes_fwd, "lanes_bwd": t.lanes_bwd, "curved": t.curved, "road_type": t.road_type(), "use": t.road_use().key(), "draw_method": t.draw_method().label(), "road_label": crate::ui::tools::road_label(t),
        "land_use": t.land_use.label(), "zone_mode": t.zone_mode.label(), "brush_radius": t.brush_radius, "unzone": t.unzone, "industry": t.industry, "sub_zone": t.commercial, "building": placeable_key(t.build_item()), "building_category": t.build_cat.key(), "rail_kind": rail_name(t.rail_kind),
        "transit_mode": transit_mode_name(t.transit_mode), "route": opt_key(t.route_sel), "show_routes": t.show_routes,
        "pending_points": t.points.len(), "selected_gesture": t.selected_gesture.map(|g| g.0), "status": t.status,
        "elevation": t.elevation, "elevation_label": crate::tools::elevation_label(t.elevation), "point_levels": t.levels(), "tunnel": t.tunnel, "depth": t.depth.label(), "grade_warnings": t.grade_warnings,
        "interchange": t.interchange, "interchange_refusal": t.interchange_refusal.as_ref().map(|(why, at)| json!({ "why": why, "at": [at.x, at.y] })),
        "pillars": junction::pillars_json(&t.pillars), "intersection_editor": t.junction_editor.as_ref().map(|e| v2(e.at)),
        "hill_route": t.hill.as_ref().map(super::planning::hill_json), "hill_tunnel": t.hill_tunnel.as_ref().map(|(p, l)| json!({ "points": points(p), "levels": l })),
        "edit_point": t.edit_point.map(v2),
    })
}

pub(super) fn tool(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let t = &mut ctx.tools;
    if let Some(name) = opt_str(cmd, "name")? {
        let tool = tool_of(name)?;
        if tool != t.tool {
            t.tool = tool;
            t.points.clear();
            t.drag = None;
        }
    }
    if let Some(at) = opt_vec2(cmd, "ring_at")? {
        t.ring_pin = Some(at);
        t.ring_hover = Some(at);
    }
    if let Some(d) = opt_f32(cmd, "diameter")? {
        t.set_ring_radius(d * 0.5);
    }
    if let Some(n) = opt_u64(cmd, "ring_lanes")? {
        t.ring_lanes = (n.min(u8::MAX as u64) as u8).clamp(1, nd_sim::roads::RING_MAX_LANES);
    }
    if let Some(preset) = opt_str(cmd, "preset").ok().flatten().filter(|p| p.eq_ignore_ascii_case("roundabout")) {
        let _ = preset;
        t.tool = Tool::Road;
        t.roundabout = true;
        t.interchange = false;
    } else if let Some(preset) = opt_str(cmd, "preset")? {
        if !t.pick_preset(preset) {
            return Err(format!("unknown preset {preset:?}; one of {}, Tunnel, Roundabout, Interchange", ROAD_PRESETS.iter().map(|p| p.0).collect::<Vec<_>>().join(", ")));
        }
        if preset.eq_ignore_ascii_case("interchange") {
            t.tool = Tool::Road;
        }
    }
    // [fix/roads-tools] `road_type` (Path, Street, One-way, Highway) and
    // `draw_method` (straight, curved, circle), as the Road options pick them.
    if let Some(ty) = opt_str(cmd, "road_type")? {
        if !t.pick_type(ty) {
            return Err(format!("unknown road_type {ty:?}; one of {}", crate::tools::ROAD_TYPES.join(", ")));
        }
        t.tool = Tool::Road;
    }
    // [w1-roads] `use`: pedestrian | mixed | car_only, the Road tool's Use
    // dial (the lanes stay).
    if let Some(u) = opt_str(cmd, "use")? {
        t.set_use(nd_sim::roads::RoadUse::parse(u).ok_or_else(|| format!("unknown use {u:?}; pedestrian, mixed or car_only"))?);
        t.tool = Tool::Road;
    }
    if let Some(m) = opt_str(cmd, "draw_method")? {
        t.set_draw(crate::tools::DrawMethod::parse(m).ok_or_else(|| format!("unknown draw_method {m:?}; straight, curved, circle or topology"))?);
    }
    // [r19-flags] Flag 32: `hard_corners`: keep a straight road's corners
    // as drawn (default false: sharp bends are rounded).
    if let Some(h) = field(cmd, "hard_corners").and_then(|v| v.as_bool()) {
        t.hard_corners = h;
    }
    if let Some(e) = opt_f32(cmd, "elevation")? {
        t.elevation = e.clamp(crate::tools::ELEVATION_MIN, crate::tools::ELEVATION_MAX);
    }
    if let Some(d) = opt_str(cmd, "depth")? {
        t.depth = crate::tools::Depth::parse(d).ok_or_else(|| format!("unknown depth {d:?}; underground, ground or sky"))?;
    }
    // `draw`: the points of a road being drawn, as if clicked (for the
    // preview); `cursor`: where the pointer stands for the preview.
    if field(cmd, "draw").is_some() {
        let (pts, levels) = req_points_levels(cmd, "draw")?;
        t.tool = Tool::Road;
        t.roundabout = false;
        t.points.clear();
        t.point_levels.clear();
        // [r4-ramp] As if clicked: a point snaps onto a road as a click
        // there does (an end at the road's height, whatever its level; a
        // point between only onto a road at about its level), one given no
        // level of its own put at the Level dial's.
        for (p, l) in pts.into_iter().zip(levels) {
            let l = l.unwrap_or(t.elevation);
            t.click_road_point(&ctx.sim, p, l);
        }
    }
    if let Some(c) = opt_vec2(cmd, "cursor")? {
        t.cursor_pin = Some(c);
    }
    // [plot-hover] `hover`: the same pin, for the Buildings and Zone tools'
    // plot highlight (the reply's `hover` says what a click there would do).
    if let Some(c) = opt_vec2(cmd, "hover")? {
        t.cursor_pin = Some(c);
    }
    if let Some(kind) = opt_str(cmd, "kind")? {
        // `kind` means whatever the active tool chooses between.
        match t.tool {
            Tool::Road | Tool::Edit => t.kind = road_kind_of(kind)?,
            Tool::Buildings => {
                let tier = opt_str(cmd, "tier")?.and_then(nd_sim::services::parse_tier);
                let cat = nd_sim::BuildCategory::ALL.iter().copied().find(|c| c.key() == kind.to_ascii_lowercase());
                match cat {
                    Some(c) => {
                        t.build_cat = c;
                        if let Some(first) = c.items().first() {
                            t.build = *first;
                        }
                    }
                    None => t.pick_build(nd_sim::Placeable::parse(kind, tier).ok_or_else(|| format!("unknown building {kind:?}; a category (power, services, transit, rail, attractions) or a kind as for place"))?),
                }
                if let Some(tier) = tier {
                    t.build_tier = tier;
                }
            }
            Tool::Rail => {
                t.rail_kind = match kind.to_ascii_lowercase().as_str() {
                    "station" => RailFacility::Station,
                    "freight_yard" | "yard" => RailFacility::FreightYard,
                    "central_station" | "central" => RailFacility::Central,
                    _ => return Err(format!("unknown rail kind {kind:?}; station, central_station or freight_yard")),
                }
            }
            Tool::Transit => {
                t.transit_mode = match kind.to_ascii_lowercase().as_str() {
                    "route" | "lines" => TransitMode::Route,
                    "depot" => TransitMode::Depot,
                    "metro" | "subway" => TransitMode::Metro,
                    "cable" | "cable_car" | "gondola" | "tramway" => TransitMode::Cable,
                    _ => return Err(format!("unknown transit mode {kind:?}; route, depot, metro or cable")),
                };
                t.route_sel = None;
            }
            Tool::Zone => match ZoneMode::parse(kind) {
                Some(m) => t.zone_mode = m,
                // [waterfront] "beach": parks painted as public beaches
                None if kind.eq_ignore_ascii_case("beach") => {
                    t.land_use = nd_sim::LandUse::Park;
                    t.beach = true;
                    t.nature = false;
                    t.national = false;
                }
                // [r19-nature] "nature": parks painted as nature parks
                None if is_nature(kind) => {
                    t.land_use = nd_sim::LandUse::Park;
                    t.beach = false;
                    t.nature = true;
                    t.national = is_national(kind);
                }
                None => {
                    t.set_zone_use(land_use_of(kind)?);
                    t.beach = false;
                    t.nature = false;
                    t.national = false;
                }
            },
            Tool::District => {
                t.district.mode = match kind.to_ascii_lowercase().as_str() {
                    "brush" => crate::district_tool::DistrictMode::Brush,
                    "polygon" => crate::district_tool::DistrictMode::Polygon,
                    _ => return Err("district kind is brush or polygon".into()),
                };
            }
            Tool::Bulldoze => {
                t.cleanup = match kind.to_ascii_lowercase().as_str() {
                    "cleanup" | "clean_up" | "clean" => true,
                    "remove" | "bulldoze" => false,
                    _ => return Err("bulldoze kind is remove or cleanup".into()),
                }
            }
            Tool::Inspect => return Err("this tool has no kind".into()),
        }
    }
    if let Some(lu) = opt_str(cmd, "land_use")? {
        if lu.eq_ignore_ascii_case("none") || lu.eq_ignore_ascii_case("unzoned") {
            t.unzone = true;
        } else {
            // [waterfront] "beach": parks painted as public beaches
            let beach = lu.eq_ignore_ascii_case("beach") || lu.eq_ignore_ascii_case("public_beach");
            let nature = is_nature(lu);
            // [r4-leisure] "leisure"/"entertainment": commercial, leisure sub-zone
            t.set_zone_use(if beach || nature { nd_sim::LandUse::Park } else { land_use_of(lu)? });
            t.beach = beach;
            t.nature = nature;
            t.national = is_national(lu);
            t.unzone = false;
        }
    }
    if let Some(m) = opt_str(cmd, "mode")? {
        t.zone_mode = ZoneMode::parse(m).ok_or_else(|| format!("unknown zone mode {m:?}; polygon, brush or marquee"))?;
        t.stroke = None;
    }
    if let Some(r) = opt_f32(cmd, "radius")? {
        if t.tool == Tool::Bulldoze {
            t.cleanup_radius = r.clamp(nd_sim::world::CLEANUP_MIN_RADIUS, nd_sim::world::CLEANUP_MAX_RADIUS);
        } else {
            t.brush_radius = r.clamp(BRUSH_MIN, BRUSH_MAX);
        }
    }
    if let Some(u) = opt_bool(cmd, "unzone")? {
        t.unzone = u;
    }
    if let Some(k) = opt_str(cmd, "industry")? {
        t.industry = nd_sim::world::INDUSTRY_CHOICES.iter().map(|(key, _)| *key).find(|key| key.eq_ignore_ascii_case(k.trim())).ok_or_else(|| format!("unknown industry {k:?}"))?;
    }
    // [r4-leisure] commercial land's sub-zone
    if let Some(k) = opt_str(cmd, "sub_zone")?.or(opt_str(cmd, "commercial")?) {
        t.set_commercial(k)?;
    }
    if let Some(n) = opt_u64(cmd, "lanes_fwd")? {
        t.lanes_fwd = n.min(4) as u8;
    }
    if let Some(n) = opt_u64(cmd, "lanes_bwd")? {
        t.lanes_bwd = n.min(4) as u8;
    }
    if t.kind == RoadKind::Street && t.lanes_fwd + t.lanes_bwd == 0 {
        t.lanes_fwd = 1;
    }
    if let Some(c) = opt_bool(cmd, "curved")? {
        t.curved = c;
        if c {
            t.circle = false;
        }
    }
    if let Some(s) = opt_bool(cmd, "show_routes")? {
        t.show_routes = s;
    }
    if let Some(v) = field(cmd, "route") {
        let id = key_from(v)?;
        if !ctx.sim.world.transit.routes.contains_key(id) {
            return Err("no such route".into());
        }
        t.route_sel = Some(id);
    }
    if let Some(g) = opt_u64(cmd, "selected_gesture")? {
        t.selected_gesture = Some(GestureId(g));
    }
    // [fix/roads-tools] `edit_drag: {from, to}`: the Edit tool's press at
    // `from` and drag to `to` (a junction moves every road attached; the
    // picked road's own point moves on its own).
    let mut dragged = Value::Null;
    if let Some(d) = field(cmd, "edit_drag") {
        let from = opt_vec2(d, "from")?.ok_or("edit_drag needs from: [x, y]")?;
        let to = opt_vec2(d, "to")?.ok_or("edit_drag needs to: [x, y]")?;
        t.tool = Tool::Edit;
        let (what, roads) = crate::tools::edit_drag(&mut ctx.sim.world, t, from, to);
        dragged = json!({ "grabbed": what, "roads": roads });
    }
    // [r25-roadfix] `edit_insert: {at, to?}`: a point put into the road
    // under `at` (on its line, so it keeps its shape) and moved to `to`, as
    // a drag on a picked road's line (or Shift+click) does in the game.
    let mut inserted = Value::Null;
    if let Some(d) = field(cmd, "edit_insert") {
        let at = opt_vec2(d, "at")?.ok_or("edit_insert needs at: [x, y]")?;
        let to = opt_vec2(d, "to")?;
        t.tool = Tool::Edit;
        let (id, idx, now) = crate::tools::edit_insert(&mut ctx.sim.world, t, at, to)?;
        let n = ctx.sim.world.gesture(id).map_or(0, |g| g.points().len());
        inserted = json!({ "gesture_id": id.0, "index": idx, "at": v2(now), "points": n });
    }
    // [r19-hills] `point_level: {at, level?, step?}`: the Edit tool's
    // picked point (a junction with every road meeting there) set to
    // `level` m above the ground, or `step` m higher (negative lower).
    let mut leveled = Value::Null;
    if let Some(d) = field(cmd, "point_level") {
        let at = opt_vec2(d, "at")?.ok_or("point_level needs at: [x, y]")?;
        t.tool = Tool::Edit;
        let joint = crate::tools::picked_joint(&ctx.sim.world, at).ok_or_else(|| format!("no road point within 1.5 m of ({:.1}, {:.1})", at.x, at.y))?;
        t.edit_point = Some(joint.at);
        let msg = match (opt_f32(d, "level")?, opt_f32(d, "step")?) {
            (Some(l), _) => crate::tools::set_point_level(&mut ctx.sim.world, t, l),
            (None, Some(s)) => crate::tools::step_point_level(&mut ctx.sim.world, t, s),
            (None, None) => None,
        };
        if let Some(m) = &msg {
            t.status = m.clone();
        }
        let after = crate::tools::picked_joint(&ctx.sim.world, joint.at);
        let plan = ctx.sim.world.effective_plan();
        leveled = json!({
            "at": v2(joint.at), "level": after.as_ref().map(|j| j.level(plan)), "roads": after.as_ref().map(|j| j.gestures().iter().map(|g| g.0).collect::<Vec<_>>()),
            "status": msg, "grade_warnings": crate::tools::point_grade_notes(&ctx.sim.world, joint.at),
        });
    }
    // [r19-buildsearch] `build_search`: the Build window's search, typed
    // into its box (the window opens); `pick: true` takes the best match as
    // Enter does (a one-per-city attraction already built is skipped).
    let mut found = Value::Null;
    if let Some(q) = opt_str(cmd, "build_search")? {
        let hits = crate::ui::build_search::search(q);
        let free = |item: crate::ui::build::Item| item.placeable().and_then(|p| ctx.sim.world.landmark_taken(p)).is_none();
        let picked = if opt_bool(cmd, "pick")?.unwrap_or(false) { hits.iter().find(|h| free(h.item)).map(|h| h.item) } else { None };
        if let Some(item) = picked {
            crate::ui::build::activate(item, t);
        }
        ctx.windows.build_search = Some(q.to_string());
        found = json!({
            "query": q,
            "hits": hits.iter().map(|h| json!({
                "label": h.item.label(), "category": h.cat.key(), "group": h.group, "score": h.score,
                "building": h.item.placeable().map(placeable_key), "one_per_city_taken": !free(h.item),
            })).collect::<Vec<_>>(),
            "picked": picked.map(|i| i.label()),
        });
    }
    let mut v = json!({ "tool": tool_state(t) });
    if !found.is_null() {
        v["build_search"] = found;
    }
    if !dragged.is_null() {
        v["edit_drag"] = dragged;
    }
    if !inserted.is_null() {
        v["edit_insert"] = inserted;
    }
    if !leveled.is_null() {
        v["point_level"] = leveled;
    }
    if let Some(p) = t.cursor_pin {
        v["hover"] = match crate::render::hover_site(&ctx.sim.world, t, p) {
            Some(s) => json!({ "at": v2(p), "ok": s.verdict.is_ok(), "note": s.verdict.as_ref().ok(), "reason": s.verdict.as_ref().err(), "outline": points(&s.outline) }),
            None => Value::Null,
        };
        // [r24-cursor] The Buildings tool's verdict as its cursor box shows it.
        if t.tool == Tool::Buildings {
            if let Some(b) = crate::tools::buildings::verdict_at(&ctx.sim.world, t.build_item(), p) {
                v["build_here"] = b.info().json();
            }
        }
    }
    Ok(v)
}

/// [r19-nature] A nature park, by name ("nature", "nature_park", "nature park").
pub(super) fn is_nature(s: &str) -> bool {
    matches!(s.trim().to_ascii_lowercase().as_str(), "nature" | "nature_park" | "nature park" | "naturepark") || is_national(s)
}

/// [r34-wild] A National Park, by name ("national", "national_park", "national park").
pub(super) fn is_national(s: &str) -> bool {
    matches!(s.trim().to_ascii_lowercase().as_str(), "national" | "national_park" | "national park" | "nationalpark")
}
