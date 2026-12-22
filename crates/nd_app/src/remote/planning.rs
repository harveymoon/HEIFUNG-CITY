//! Planning: projects, roads, roundabouts, interchanges, zones, painting
//! parcels and bulldozing gestures.

use nd_sim::bridges::BridgeKind;
use nd_sim::roads::RoadKind;
use nd_sim::{Gesture, GestureId};
use serde_json::{json, Value};

use super::ctx::Ctx;
use super::view::*;
use super::{grounds, junction};
use crate::tools::{marquee_rect, ToolState, BRUSH_MAX, BRUSH_MIN};

pub(super) fn project_state(ctx: &Ctx) -> Value {
    let w = &ctx.sim.world;
    let projects: Vec<Value> = w
        .projects()
        .into_iter()
        .map(|i| {
            json!({
                "id": i.id, "name": i.name, "active": i.active, "steps": i.steps, "redo": i.redo,
                "conflicts": i.conflicts.iter().map(|(g, o)| json!({ "gesture": g.0, "project": o })).collect::<Vec<_>>(),
                "shared_parcels": i.shared_parcels,
            })
        })
        .collect();
    json!({
        "project": w.project.as_ref().map(|p| json!({ "id": p.id, "name": p.name, "steps": p.steps.len(), "redo": p.redo.len() })),
        "projects": projects,
        "warnings": w.plan_warnings,
        // The last implement refused (its roads would take a city
        // structure), and the structures the pending roads run over now.
        "implement_refused": w.implement_refused,
        "blockers": w.project_blockers().iter().map(|b| json!({ "id": key_str(*b), "name": w.buildings.get(*b).map(|x| x.name.clone()) })).collect::<Vec<_>>(),
        "gestures": w.effective_plan().gestures.len(),
        "plan_version": w.plan_version,
    })
}

/// `project {action, id?, name?}`: several named projects, one active.
/// `id` (or `name`) picks the project; without either the active one.
pub(super) fn project(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let action = req_str(cmd, "action")?.to_ascii_lowercase();
    let name = opt_str(cmd, "name")?;
    let w = &mut ctx.sim.world;
    // The project a command is about: by id, by name, or the active one.
    let target = match opt_u64(cmd, "id")? {
        Some(id) => Some(w.projects().into_iter().find(|i| i.id == id).map(|i| i.id).ok_or_else(|| format!("no project {id}"))?),
        None => match name.filter(|_| action != "new" && action != "rename") {
            Some(n) => Some(w.projects().into_iter().find(|i| i.name.eq_ignore_ascii_case(n.trim())).map(|i| i.id).ok_or_else(|| format!("no project named {n:?}"))?),
            None => w.project.as_ref().map(|p| p.id),
        },
    };
    let need = |t: Option<u64>| t.ok_or_else(|| "no active project; give an id".to_string());
    let did: Value = match action.as_str() {
        "list" => json!(true),
        "start" => {
            w.start_project();
            json!(w.project.as_ref().map(|p| p.id))
        }
        "new" => {
            let id = w.new_project(name);
            ctx.tools.points.clear();
            json!(id)
        }
        "switch" => {
            let id = need(target)?;
            ctx.tools.points.clear();
            ctx.tools.stroke = None;
            json!(w.switch_project(id))
        }
        "park" => json!(w.park_project()),
        "rename" => {
            let id = need(target)?;
            let n = name.ok_or("rename needs a name")?;
            json!(w.rename_project(id, n))
        }
        "delete" => {
            let id = need(target)?;
            ctx.tools.points.clear();
            json!(w.delete_project(id))
        }
        "discard" => {
            let had = target.is_some();
            if let Some(id) = target {
                w.delete_project(id);
            }
            ctx.tools.points.clear();
            json!(had)
        }
        "implement" => {
            let id = need(target)?;
            let name = w.projects().into_iter().find(|i| i.id == id).map_or_else(|| format!("Project {id}"), |i| i.name);
            // [r25-keep] (PT30-13) `ask: true`: as the game's Implement
            // button, which asks first when buildings would come down (the
            // plan bar then shows Demolish and build); asking again for
            // the same plan is the yes.
            if opt_bool(cmd, "ask")?.unwrap_or(false) {
                if let Some(line) = crate::tools::demolition_guard(w, &mut ctx.tools, id, true) {
                    ctx.tools.status = line.clone();
                    let mut v = project_state(ctx);
                    v["did"] = json!(false);
                    v["confirm_needed"] = json!(line);
                    return Ok(v);
                }
            }
            let roads = if w.project.as_ref().is_some_and(|p| p.id == id) { w.preview().planned_roads.len() } else { 0 };
            // [r28-plancheck] The active project goes in as its check built it.
            let warnings = crate::render::plan_check::implement_project(w, &mut ctx.tools.plan, id).ok_or_else(|| format!("no project {id}"))?;
            ctx.tools.points.clear();
            match w.implement_refused.clone() {
                // Its roads would take a city structure, or a raised road has
                // no room for its columns: still pending, nothing built, and
                // the reply's `refused` and `blockers` say why.
                Some(why) => {
                    ctx.tools.status = crate::tools::refused_text(&name, roads, &why);
                    json!(false)
                }
                None => {
                    ctx.tools.status = if warnings.is_empty() { "Project implemented".into() } else { format!("Project implemented. {}", warnings.join(" ")) };
                    json!(true)
                }
            }
        }
        "undo" => json!(target.is_some_and(|id| w.undo_project(id))),
        "redo" => json!(target.is_some_and(|id| w.redo_project(id))),
        _ => return Err(format!("unknown project action {action:?}; one of list, new, switch, rename, delete, park, start, implement, undo, redo, discard")),
    };
    let mut v = project_state(ctx);
    v["did"] = did;
    Ok(v)
}

/// `paint {land_use, at+radius | rect | polygon, implement?}`: the zone
/// brush and marquee by remote. `land_use` "none" (or "unzoned") erases.
/// Only parcels that accept the use take it; the rest are listed with why.
pub(super) fn paint(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let lu_s = req_str(cmd, "land_use")?;
    // [r37-app] (audit 26) What it paints, as the Zone tool names it.
    let target = match lu_s.trim().to_ascii_lowercase().as_str() {
        "none" | "unzoned" | "erase" => None,
        other => Some(super::tool::zone_target_of(other)?),
    };
    let land_use = target.map(|t| t.land_use());
    let w = &mut ctx.sim.world;
    let ids: Vec<usize> = if let Some(at) = opt_vec2(cmd, "at")? {
        let r = opt_f32(cmd, "radius")?.unwrap_or(ctx.tools.brush_radius).clamp(BRUSH_MIN, BRUSH_MAX * 4.0);
        w.parcels.in_circle(at, r)
    } else if let Some(rect) = field(cmd, "rect") {
        let pts = rect.as_array().filter(|a| a.len() == 2).ok_or("rect must be [[x0, y0], [x1, y1]]")?;
        let (a, b) = (vec2_of(&pts[0])?, vec2_of(&pts[1])?);
        w.parcels.in_polygon(&marquee_rect(a, b, 0.0))
    } else if field(cmd, "polygon").is_some() {
        w.parcels.in_polygon(&req_points(cmd, "polygon")?)
    } else {
        return Err("give at (+ radius), rect or polygon".into());
    };
    let beach = target == Some(crate::tools::ZoneTarget::Beach);
    let refused: Vec<Value> = match land_use {
        Some(lu) => ids.iter().filter_map(|&i| (if beach { w.beach_refusal(i) } else { w.parcel_refusal(i, Some(lu)) }).map(|why| json!({ "parcel": i, "center": v2(w.parcels.parcels[i].center), "why": why, "ground": w.parcel_ground_note(i) }))).collect(),
        None => Vec::new(),
    };
    // [island-lots] Nothing under the brush: why (water, too far from a
    // road, past the buildable land), as the hover says at the cursor.
    // [r30-ringlots] With what lies behind it (`no_parcel_debug`).
    let none_why = if ids.is_empty() { opt_vec2(cmd, "at")?.and_then(|at| w.no_parcel_debug(at)) } else { None };
    let park = target.and_then(|t| t.park_sub_zone());
    let industry = match opt_str(cmd, "industry")? {
        _ if park.is_some() => park,
        // [r4-leisure] commercial land's sub-zone: auto, neighbourhood,
        // retail, offices or leisure
        _ if land_use.is_some_and(|l| l.is_commercial()) => match opt_str(cmd, "sub_zone")? {
            Some(k) if nd_sim::commercial::CommercialSub::is_choice(k) => Some(nd_sim::commercial::CommercialSub::from_key(k).map_or("auto", |s| s.key())),
            Some(k) => return Err(format!("unknown sub_zone {k:?}; one of {}", nd_sim::commercial::COMMERCIAL_CHOICES.map(|c| c.0).join(", "))),
            None => None,
        },
        Some(k) => Some(nd_sim::world::INDUSTRY_CHOICES.iter().map(|(key, _)| *key).find(|key| key.eq_ignore_ascii_case(k.trim())).ok_or_else(|| format!("unknown industry {k:?}; one of {}", nd_sim::world::INDUSTRY_CHOICES.map(|c| c.0).join(", ")))?),
        None => None,
    };
    let (gesture, painted) = w.paint_parcels_with(&ids, land_use, industry, None);
    let implemented = opt_bool(cmd, "implement")?.unwrap_or(false);
    if implemented {
        let _ = w.try_implement();
    }
    let what = land_use.map_or("unzoned".to_string(), |l| format!("zoned {}", l.label()));
    ctx.tools.status = format!("{painted} parcels {what} by remote{}", if implemented { " and implemented" } else { " (pending)" });
    let mut v = project_state(ctx);
    v["gesture_id"] = json!(gesture.map(|g| g.0));
    v["touched"] = json!(ids.len());
    v["painted"] = json!(painted);
    v["refused"] = json!(refused);
    if let Some(why) = none_why {
        v["no_parcel"] = json!(why);
    }
    v["implemented"] = json!(implemented && ctx.sim.world.implement_refused.is_none());
    Ok(v)
}

pub(super) fn plan(ctx: &mut Ctx) -> Value {
    // [tools] What implementing the active project would refuse on, checked
    // as implementing checks it (the trial included): [r28-plancheck] the
    // plan view's check, waited for (or run) when this plan's is not in.
    let none = (nd_sim::ProjectCheck::default(), nd_sim::PlanImpact::default());
    let (check, impact) = ctx.tools.plan.now(&ctx.sim.world).map_or(none, |(c, i)| (c.clone(), i.clone()));
    let stats = ctx.tools.plan.stats;
    let w = &ctx.sim.world;
    let gestures: Vec<Value> = w.effective_plan().gestures.iter().map(|(id, g)| gesture(*id, g)).collect();
    // Which of them are pending rather than built: anything the project touches.
    let pending: Vec<u64> = w.project.as_ref().map(|p| p.steps.iter().flat_map(|s| s.keys().map(|k| k.0)).collect()).unwrap_or_default();
    let mut v = project_state(ctx);
    v["gestures"] = json!(gestures);
    v["pending_gesture_ids"] = json!(pending);
    v["master_gestures"] = json!(w.master.gestures.len());
    // Exactly what Implement would answer now (None: it implements).
    v["will_refuse"] = json!(check.refusal);
    // Every structure it would refuse on, with the road that takes it.
    v["blockers"] = json!(check
        .blocks
        .iter()
        .map(|k| json!({
            "id": key_str(k.building), "name": k.name, "at": [k.at.x, k.at.y],
            "road_gesture": k.road.map(|g| g.0), "road": k.road_label,
            "stretch": [[k.a.x, k.a.y], [k.b.x, k.b.y]],
            "runs_over": k.runs_over, "reason": k.reason(),
        }))
        .collect::<Vec<_>>());
    // [r42-bridges] What it costs, and the bridges its ways stand on.
    v["cost"] = cost_json(&check.cost);
    v["cost"]["treasury"] = json!(round(w.economy.treasury));
    v["notes"] = json!(check.notes);
    v["water_refusal"] = json!(check.water_refusal.as_ref().map(|(why, at)| json!({ "why": why, "at": v2(*at) })));
    v["bridges"] = json!(check.crossings.iter().map(|(id, c)| way_bridges_json(w, *id, c)).collect::<Vec<_>>());
    v["pillar_gaps"] = json!(check.pillar_gaps.iter().map(junction::gap_json).collect::<Vec<_>>());
    // [r25-keep] (PT30-13) What implementing would pull down, as the plan
    // bar lists it before the player confirms, and what a rezoning leaves
    // standing (non-conforming).
    v["check_stats"] = json!({
        "background": stats.background, "in_frame": stats.in_frame, "swapped": stats.swapped, "rebuilt": stats.rebuilt,
        "waited_ms": stats.waited_ms.round(), "last_ms": stats.last_ms.round(),
    });
    let rows = |rows: &[nd_sim::ImpactRow]| {
        let (homes, jobs, people, value) = nd_sim::PlanImpact::totals(rows);
        json!({
            "count": rows.len(), "homes": homes, "jobs": jobs, "people_displaced": people, "households": rows.iter().map(|r| r.households).sum::<u32>(), "buy_out": value.round(),
            "buildings": rows.iter().map(|r| json!({
                "id": key_str(r.building), "name": r.name, "at": [r.at.x, r.at.y], "land_use": r.land_use.label(),
                "homes": r.homes, "jobs": r.jobs, "people_displaced": r.residents, "households": r.households, "workers": r.workers, "buy_out": r.value.round(), "why": r.why,
            })).collect::<Vec<_>>(),
        })
    };
    v["demolitions"] = rows(&impact.lost);
    v["demolitions"]["summary"] = json!(impact.lost_line());
    v["demolitions"]["far_warning"] = json!(impact.far_line());
    v["rezoned_staying"] = rows(&impact.staying);
    v["rezoned_staying"]["summary"] = json!(impact.staying_line());
    v
}

pub(super) fn add_road(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let (mut pts, given) = req_points_levels(cmd, "points")?;
    // `elevation`: one level for every point without its own, or a list.
    let all = opt_f32(cmd, "elevation").ok().flatten();
    let list: Option<Vec<f32>> = field(cmd, "elevation").and_then(Value::as_array).map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect());
    let tunnel = opt_bool(cmd, "tunnel")?.unwrap_or(false);
    let base = all.unwrap_or(if tunnel { nd_sim::roads::TUNNEL_DEPTH } else { 0.0 });
    let mut levels: Vec<f32> = given.iter().enumerate().map(|(i, l)| l.or_else(|| list.as_ref().and_then(|v| v.get(i).copied())).unwrap_or(base)).collect();
    if pts.len() < 2 {
        return Err("a road needs at least two points".into());
    }
    let kind = opt_str(cmd, "kind")?.map(road_kind_of).transpose()?.unwrap_or(RoadKind::Street);
    // [park-paths] A path may start or end on a grounds gate by its index
    // in `grounds_junctions`.
    for (key, first) in [("from_junction", true), ("to_junction", false)] {
        if let Some(i) = opt_u64(cmd, key)? {
            if kind != RoadKind::Path {
                return Err(format!("{key}: only a path joins a park's walkways"));
            }
            let j = ctx.sim.world.grounds_junctions().get(i as usize).ok_or_else(|| format!("{key}: no junction {i} (see grounds_junctions)"))?;
            let at = if first { 0 } else { pts.len() - 1 };
            pts[at] = j.pos;
            levels[at] = 0.0;
        }
    }
    // Range-checked as u64 before narrowing: `as u8` wrapped 257 to 1, and
    // a u8 sum of 200 + 100 overflowed (a panic in a dev build).
    // [r41-rail] A railway's lanes are its tracks: double by default.
    let tracks = opt_u64(cmd, "tracks")?.unwrap_or(2);
    let (lf, lb) = match kind {
        RoadKind::Street => (opt_u64(cmd, "lanes_fwd")?.unwrap_or(1), opt_u64(cmd, "lanes_bwd")?.unwrap_or(1)),
        RoadKind::Rail if tracks >= 2 => (1, 1),
        _ => (0, 0),
    };
    if lf > 4 || lb > 4 {
        return Err("lanes are 0..4 per direction".into());
    }
    let (lf, lb) = (lf as u8, lb as u8);
    if kind == RoadKind::Street && lf + lb == 0 {
        return Err("a street needs at least one lane".into());
    }
    // Snap the ends to the network like the Road tool does, so the road
    // joins existing roads instead of stopping a metre short of them.
    // Points snap onto a road at about their level; an end takes the level
    // of the road it snaps onto (a ramp or portal), [r4-ramp] whatever level
    // it was given, as the network lays it (`RoadNetwork::as_built`).
    let mut snapped = vec![false; pts.len()];
    if opt_bool(cmd, "snap")?.unwrap_or(true) {
        let last = pts.len() - 1;
        for (i, p) in pts.iter_mut().enumerate() {
            let end = i == 0 || i == last;
            let (q, on_road, l) = ToolState::road_snap_level(&ctx.sim, *p, kind, levels[i], end);
            *p = q;
            if on_road {
                levels[i] = l;
                snapped[i] = true;
            }
        }
    }
    // [w1-roads] `use` (mixed | car_only) is stored on the road; without
    // it the road's use is read from its lanes as before.
    let car_only = match opt_str(cmd, "use")?.map(|u| nd_sim::roads::RoadUse::parse(u).ok_or_else(|| format!("unknown use {u:?}; pedestrian, mixed or car_only"))).transpose()? {
        Some(nd_sim::roads::RoadUse::CarOnly) if kind == RoadKind::Street => Some(true),
        Some(nd_sim::roads::RoadUse::Mixed) if kind == RoadKind::Street => Some(false),
        Some(u) if kind == RoadKind::Street || u != nd_sim::roads::RoadUse::Pedestrian => return Err(format!("use {} needs kind {}", u.key(), if u == nd_sim::roads::RoadUse::Pedestrian { "path" } else { "street" })),
        _ => None,
    };
    let spec = nd_sim::roads::WaySpec::new(kind, lf, lb, car_only);
    // [r30-roads] As the Road tool (`World::plan_road`): a path at grade
    // across the highway goes over it (`over_highway: false` keeps it at
    // grade), one at the tunnel level keeps its free ends at grade
    // (portals); off-grade railway crossings and the like are refused.
    let mut req = nd_sim::DrawRequest::new(pts.clone(), levels.clone(), kind, lf, lb, car_only);
    req.snapped = snapped;
    req.curved = opt_bool(cmd, "curved")?.unwrap_or(false);
    req.over_highway = opt_bool(cmd, "over_highway")?.unwrap_or(true);
    // [r30-roads] Sharp bends rounded as the Road tool rounds them (a
    // point snapped onto a road kept), unless `hard_corners`.
    req.hard_corners = opt_bool(cmd, "hard_corners")?.unwrap_or(false);
    // [r42-bridges] The bridge it crosses water on, picked by the caller.
    req.bridge = bridge_of(cmd)?;
    let planned = ctx.sim.world.plan_road(&req);
    if opt_bool(cmd, "check")?.unwrap_or(false) {
        let (road, refused) = match planned {
            Ok(road) => (road, None),
            Err(no) => (no.road, Some(json!({ "why": no.why, "at": no.at.map(v2) }))),
        };
        return Ok(json!({ "checked": true, "refused": refused, "cost": cost_json(&road.cost), "treasury": round(ctx.sim.world.economy.treasury), "crossings": crossings_json(&road.crossings), "bridges": offers_json(&road.offers), "bridge": road.bridge.map(|k| k.key()), "grade_warnings": road.warnings }));
    }
    let road = match planned {
        Ok(road) => road,
        Err(no) if no.wants_bridge => {
            let kinds: Vec<&str> = no.road.offers.iter().filter(|o| o.unfit.is_none()).map(|o| o.kind.key()).collect();
            return Err(format!("{}; send bridge: one of {} (check: true lists what each costs)", no.why, kinds.join(", ")));
        }
        Err(no) => {
            // [r19-hills] Said with the way up the hill, if one fits (send
            // `hill_route` for its points).
            let advice = if req.curved && pts.len() >= 3 {
                None
            } else {
                match ctx.sim.world.hill_route_along(&pts, &levels, spec) {
                    Some(Ok(r)) => Some(format!("a way up the hill fits: {} (hill_route gives its points)", r.summary())),
                    Some(Err(no)) => Some(no),
                    None => None,
                }
            };
            return Err(match advice { Some(a) => format!("{}; {a}", no.why), None => no.why });
        }
    };
    let path_note = road.path.as_ref().map(|p| match p {
        nd_sim::PathLevel::OverHighway { deck } => format!("over the highway on a deck {deck:.1} m up"),
        nd_sim::PathLevel::UnderHighway(why) => format!("at grade under the highway: {why}"),
        nd_sim::PathLevel::Portals => "a tunnel with its ends at grade (portals)".into(),
    });
    let warnings = road.warnings.clone();
    let (cost, crossings, bridge) = (cost_json(&road.cost), crossings_json(&road.crossings), road.bridge.filter(|_| !road.crossings.is_empty()).map(|k| k.key()));
    let id = ctx.sim.world.add_planned_road(road);
    let implemented = opt_bool(cmd, "implement")?.unwrap_or(false);
    if implemented {
        let _ = ctx.sim.world.try_implement();
    }
    ctx.tools.status = match &ctx.sim.world.implement_refused {
        Some(why) if implemented => why.clone(),
        _ => format!("{} added by remote{}", match kind { RoadKind::Path => "path", RoadKind::Rail => "track", RoadKind::Street => "road" }, if implemented { " and implemented" } else { " (pending)" }),
    };
    let mut v = project_state(ctx);
    v["gesture_id"] = json!(id.0);
    v["implemented"] = json!(implemented && ctx.sim.world.implement_refused.is_none());
    if kind == RoadKind::Path {
        // [park-paths] Ends on a grounds gate (joined once implemented).
        let ends = match ctx.sim.world.gesture(id) {
            Some(Gesture::Road { points, .. }) if points.len() >= 2 => vec![points[0], points[points.len() - 1]],
            _ => Vec::new(),
        };
        let w = &ctx.sim.world;
        v["joined"] = json!(ends
            .iter()
            .filter_map(|p| w.grounds_junctions().iter().position(|j| j.pos.distance(*p) < 1.0))
            .map(|i| grounds::junction_json(w, i))
            .collect::<Vec<_>>());
    }
    v["grade_warnings"] = json!(warnings);
    v["path_level"] = json!(path_note);
    v["cost"] = cost;
    v["crossings"] = crossings;
    v["bridge"] = json!(bridge);
    // [r5-fixes] What implementing said (a pocket with no way out made).
    if implemented {
        v["plan_warnings"] = json!(ctx.sim.world.plan_warnings);
    }
    // [r4-hillside] [r19-hills] A way up the hill for the legs at grade
    // too steep for the kind (`World::hill_route_along`): send `switchback`
    // as the points (with `hill_route.levels`) to lay it; `hill_route` has
    // its numbers, or `why` none fits.
    if let Some(Gesture::Road { points, elevation, curved: false, .. }) = ctx.sim.world.gesture(id) {
        if let Some(r) = ctx.sim.world.hill_route_along(&points, &elevation, spec) {
            if let Ok(r) = &r {
                v["switchback"] = json!(r.points.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>());
            }
            v["hill_route"] = hill_json(&r);
        }
    }
    Ok(v)
}

/// [r42-bridges] The `bridge` field: a kind's key.
fn bridge_of(cmd: &Value) -> Result<Option<BridgeKind>, String> {
    opt_str(cmd, "bridge")?.map(|s| BridgeKind::parse(s).ok_or_else(|| format!("unknown bridge {s:?}; one of {}", BridgeKind::ALL.map(|k| k.key()).join(", ")))).transpose()
}

/// [r42-bridges] What road works cost, in parts.
pub(super) fn cost_json(c: &nd_sim::bridges::WorksCost) -> Value {
    json!({ "total": c.total().round(), "roads": c.surface.round(), "viaducts": c.viaducts.round(), "tunnels": c.tunnels.round(), "bridges": c.bridges.round() })
}

fn crossings_json(c: &[nd_sim::bridges::Crossing]) -> Value {
    json!(c.iter().map(|c| json!({ "at": v2(c.middle), "length": round(c.len), "depth": round(c.depth) })).collect::<Vec<_>>())
}

/// [r42-bridges] Every kind of bridge for a way: what it costs, or why not.
pub(super) fn offers_json(offers: &[nd_sim::bridges::BridgeOffer]) -> Value {
    json!(offers
        .iter()
        .map(|o| match &o.unfit {
            None => json!({ "kind": o.kind.key(), "label": o.kind.label(), "fits": true, "price": o.price.round(), "clear_span": round(o.span), "clearance": round(o.room), "ships": o.ships() }),
            Some(why) => json!({ "kind": o.kind.key(), "label": o.kind.label(), "fits": false, "why": why }),
        })
        .collect::<Vec<_>>())
}

/// [r42-bridges] A planned or built way's bridges. `crossings`: the water it
/// crosses where none stands yet.
fn way_bridges_json(w: &nd_sim::World, id: GestureId, crossings: &[nd_sim::bridges::Crossing]) -> Value {
    let built: Vec<Value> = w.bridges.spans.iter().filter(|b| b.way == Some(id.0)).map(|b| json!({ "kind": b.kind.key(), "at": v2(b.crossing.middle), "length": round(b.len()), "clearance": round(b.room(nd_sim::ports::ShipKind::CarFerry.hull().lane())) })).collect();
    json!({ "gesture": id.0, "picked": w.way_bridge(id).map(|k| k.key()), "crossings": crossings_json(crossings), "bridges": offers_json(&nd_sim::bridges::offers_over(crossings)), "built": built })
}

/// [r42-bridges] `bridge {gesture, kind?}`: the bridges a road, railway or
/// path of the plan may cross its water on, with their prices; `kind` picks
/// one (before it is built). What is still to be picked is what the plan's
/// check asks for.
pub(super) fn bridge(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let id = GestureId(opt_u64(cmd, "gesture")?.ok_or("gesture: the way's gesture id")?);
    if !matches!(ctx.sim.world.gesture(id), Some(Gesture::Road { .. })) {
        return Err(format!("gesture {} is not a road, railway or path", id.0));
    }
    let crossings = ctx.tools.plan.now(&ctx.sim.world).map_or(Vec::new(), |(c, _)| c.crossings_of(id).to_vec());
    if let Some(s) = opt_str(cmd, "kind")? {
        let kind = BridgeKind::parse(s).ok_or_else(|| format!("unknown bridge {s:?}; one of {}", BridgeKind::ALL.map(|k| k.key()).join(", ")))?;
        if crossings.is_empty() {
            return Err(format!("gesture {} crosses no water that has no bridge yet; one that stands keeps its kind: for another, bulldoze that stretch, implement, then draw it again", id.0));
        }
        if let Some(why) = nd_sim::bridges::offers_over(&crossings).into_iter().find(|o| o.kind == kind).and_then(|o| o.unfit) {
            return Err(format!("{} does not fit: {why}", kind.noun()));
        }
        ctx.sim.world.set_way_bridge(id, kind)?;
    }
    Ok(way_bridges_json(&ctx.sim.world, id, &crossings))
}

/// [r19-hills] A way up the hill as JSON: points, levels, length, rise,
/// steepest and grade (fractions), hairpins, earthwork, buildings, summary;
/// or `{why}` when none fits.
pub(super) fn hill_json(r: &Result<nd_sim::HillRoute, String>) -> Value {
    match r {
        Ok(r) => json!({
            "points": r.points.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(), "levels": r.levels,
            "length": r.length, "rise": r.rise, "steepest": r.steepest, "grade": r.grade, "hairpins": r.hairpins,
            "earthwork": r.earthwork, "buildings": r.buildings, "summary": r.summary(),
        }),
        Err(why) => json!({ "why": why }),
    }
}

/// [r19-hills] `hill_route {from, to, kind?, lanes_fwd?, lanes_bwd?}` (or
/// `points` for a road of more legs, with levels as for add_road): the way
/// up the hill the Road tool would offer, and a tunnel through it. Read
/// only: nothing is drawn or planned.
pub(super) fn hill_route(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let (pts, levels): (Vec<nd_sim::Vec2>, Vec<f32>) = if field(cmd, "points").is_some() {
        let (p, l) = req_points_levels(cmd, "points")?;
        let l = l.into_iter().map(|x| x.unwrap_or(0.0)).collect();
        (p, l)
    } else {
        let a = opt_vec2(cmd, "from")?.ok_or("from: [x, y] (or points)")?;
        let b = opt_vec2(cmd, "to")?.ok_or("to: [x, y]")?;
        (vec![a, b], vec![0.0, 0.0])
    };
    if pts.len() < 2 {
        return Err("a road needs at least two points".into());
    }
    let kind = opt_str(cmd, "kind")?.map(road_kind_of).transpose()?.unwrap_or(RoadKind::Street);
    let (lf, lb) = if kind == RoadKind::Street { (opt_u64(cmd, "lanes_fwd")?.unwrap_or(1).min(4) as u8, opt_u64(cmd, "lanes_bwd")?.unwrap_or(1).min(4) as u8) } else { (0, 0) };
    let w = &ctx.sim.world;
    let t0 = std::time::Instant::now();
    let route = w.hill_route_along(&pts, &levels, nd_sim::roads::WaySpec::new(kind, lf, lb, None));
    let ms = t0.elapsed().as_secs_f32() * 1000.0;
    let tunnel = if pts.len() == 2 { w.hill_tunnel(pts[0], pts[1], nd_sim::roads::WaySpec::new(kind, lf, lb, None)) } else { None };
    Ok(json!({
        "needed": route.is_some(),
        "route": route.as_ref().map(hill_json),
        "tunnel": tunnel.map(|(p, l)| json!({ "points": p.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>(), "levels": l })),
        "grade_warnings": w.road_grade_warnings(&pts, &levels, nd_sim::roads::WaySpec::new(kind, lf, lb, None)),
        "refused": w.road_refusal(&pts, &levels, nd_sim::roads::WaySpec::new(kind, lf, lb, None)),
        "search_ms": ms,
    }))
}

/// [w1-roads] `road_use {gesture, use?, lanes_fwd?, lanes_bwd?, implement?}`:
/// the Edit tool's upgrade panel for a road: its Use (pedestrian, mixed,
/// car_only; the lanes stay) and lanes (the Use stays). A road from before
/// the Use was stored keeps what its lanes made it unless `use` is given.
pub(super) fn road_use(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    use nd_sim::roads::RoadUse;
    let id = nd_sim::GestureId(opt_u64(cmd, "gesture")?.ok_or("gesture: the road's gesture id")?);
    let Some(Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, car_only }) = ctx.sim.world.gesture(id) else { return Err(format!("gesture {} is not a road", id.0)) };
    if kind == RoadKind::Rail {
        return Err("a railway has no use to set".into());
    }
    let was = nd_sim::roads::WaySpec::new(kind, lanes_fwd, lanes_bwd, car_only).road_use();
    let mut co = was == RoadUse::CarOnly;
    let (mut k, mut f, mut b) = (kind, lanes_fwd, lanes_bwd);
    if let Some(u) = opt_str(cmd, "use")? {
        let u = RoadUse::parse(u).ok_or_else(|| format!("unknown use {u:?}; pedestrian, mixed or car_only"))?;
        (k, f, b, co) = crate::tools::with_use(u, k, f, b);
    }
    if k == RoadKind::Street {
        if let Some(n) = opt_u64(cmd, "lanes_fwd")? {
            f = n.min(4) as u8;
        }
        if let Some(n) = opt_u64(cmd, "lanes_bwd")? {
            b = n.min(4) as u8;
        }
        if f + b == 0 {
            return Err("a street needs at least one lane".into());
        }
    }
    let car_only = if k == RoadKind::Street { Some(co) } else { None };
    ctx.sim.world.set_gesture(id, Gesture::Road { points, lanes_fwd: f, lanes_bwd: b, curved, kind: k, elevation, car_only }, true);
    if opt_bool(cmd, "implement")?.unwrap_or(false) {
        let _ = ctx.sim.world.try_implement();
    }
    Ok(json!({ "gesture": id.0, "use": nd_sim::roads::WaySpec::new(k, f, b, car_only).road_use().key(), "was": was.key(), "lanes_fwd": f, "lanes_bwd": b, "implement_refused": ctx.sim.world.implement_refused }))
}

/// `add_roundabout {center, radius | diameter, lanes, implement?}`: stamp a
/// roundabout into the project as the Road tool does (the centre snaps onto
/// a junction or street). Reply: what it cuts and joins and the buildings
/// it would take, besides the project state.
pub(super) fn add_roundabout(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let center = opt_vec2(cmd, "center")?.map_or_else(|| req_point(cmd), Ok)?;
    let radius = match (opt_f32(cmd, "radius")?, opt_f32(cmd, "diameter")?) {
        (Some(r), _) => r,
        (None, Some(d)) => d * 0.5,
        (None, None) => ctx.tools.ring_radius,
    };
    let lanes = opt_u64(cmd, "lanes")?.map_or(ctx.tools.ring_lanes, |n| u8::try_from(n).unwrap_or(u8::MAX));
    if !(1..=nd_sim::roads::RING_MAX_LANES).contains(&lanes) {
        return Err("a roundabout has 1, 2 or 3 ring lanes".into());
    }
    // [w1-roads] `level` (or `elevation`): a raised ring (metres above the
    // ground) or a sunken one (negative; -5 and below, a tunnel).
    let level = opt_f32(cmd, "level")?.or(opt_f32(cmd, "elevation")?).unwrap_or(0.0).clamp(crate::tools::ELEVATION_MIN, crate::tools::ELEVATION_MAX);
    let id = ctx.sim.world.add_roundabout_at(center, radius, lanes, level)?;
    let ring = ctx.sim.world.gesture(id).and_then(|g| g.ring()).ok_or("roundabout not in the plan")?;
    let fx = nd_sim::plan::ring_effect(ctx.sim.world.effective_plan(), ring);
    let takes: Vec<Value> = ctx.sim.world.roundabout_takes(ring).into_iter().filter_map(|l| ctx.sim.world.lots.get(l).and_then(|x| x.building)).map(|b| json!(key_str(b))).collect();
    let implemented = opt_bool(cmd, "implement")?.unwrap_or(false);
    if implemented {
        let _ = ctx.sim.world.try_implement();
    }
    ctx.tools.status = format!("Roundabout {:.0} m across added by remote{}", ring.radius * 2.0, if implemented { " and implemented" } else { " (pending)" });
    let mut v = project_state(ctx);
    v["gesture_id"] = json!(id.0);
    v["implemented"] = json!(implemented && ctx.sim.world.implement_refused.is_none());
    v["roundabout"] = json!({
        "center": [ring.center.x, ring.center.y], "radius": ring.radius, "diameter": ring.radius * 2.0, "lanes": ring.lanes,
        "joins": fx.joins.iter().map(|p| json!([p.x, p.y])).collect::<Vec<_>>(),
        "cuts_roads": fx.cut_roads.iter().map(|g| g.0).collect::<Vec<_>>(),
        "takes_buildings": takes,
    });
    Ok(v)
}

/// [r17-roundabouts] `widen_roundabout {at | center, lanes?, implement?}`:
/// give the roundabout nearest `at` (centre within 30 m) more ring lanes
/// (default one more; `radius` picks among rings nested round one centre,
/// else the smallest), keeping its outer edge (the new lane comes out of
/// the island, so nothing around it is taken). Pending in the project
/// unless `implement`.
pub(super) fn widen_roundabout(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let at = match (opt_vec2(cmd, "at")?, opt_vec2(cmd, "center")?) {
        (Some(p), _) | (None, Some(p)) => p,
        _ => req_point(cmd)?,
    };
    let radius = opt_f32(cmd, "radius")?;
    let w = &ctx.sim.world;
    let key = |r: &nd_sim::roads::Ring| ((r.center.distance(at) * 10.0) as i64, ((r.radius - radius.unwrap_or(0.0)).abs() * 10.0) as i64);
    let before = w.effective_plan().roundabouts().filter(|(_, r)| r.center.distance(at) < 30.0).min_by_key(|(_, r)| key(r)).map(|(_, r)| r).ok_or_else(|| format!("no roundabout within 30 m of ({:.0}, {:.0})", at.x, at.y))?;
    let lanes = match opt_u64(cmd, "lanes")? {
        Some(n) => u8::try_from(n).unwrap_or(u8::MAX),
        None => before.lanes + 1,
    };
    if !(1..=nd_sim::roads::RING_MAX_LANES).contains(&lanes) {
        return Err("a roundabout has 1, 2 or 3 ring lanes".into());
    }
    let id = ctx.sim.world.widen_roundabout(before.center, Some(before.radius), lanes)?;
    let ring = ctx.sim.world.gesture(id).and_then(|g| g.ring()).ok_or("roundabout not in the plan")?;
    // What the change itself takes (not what the old ring already stood on).
    let takes: Vec<Value> = ctx.sim.world.ring_change_takes(before, ring).into_iter().filter_map(|l| ctx.sim.world.lots.get(l).and_then(|x| x.building)).map(|b| json!(key_str(b))).collect();
    let implemented = opt_bool(cmd, "implement")?.unwrap_or(false);
    if implemented {
        let _ = ctx.sim.world.try_implement();
    }
    ctx.tools.status = format!("Roundabout at ({:.0}, {:.0}) set to {} lanes by remote{}", ring.center.x, ring.center.y, ring.lanes, if implemented { " and implemented" } else { " (pending)" });
    let mut v = project_state(ctx);
    v["gesture_id"] = json!(id.0);
    v["implemented"] = json!(implemented && ctx.sim.world.implement_refused.is_none());
    v["roundabout"] = json!({
        "center": [ring.center.x, ring.center.y], "radius": ring.radius, "lanes": ring.lanes,
        "was": { "radius": before.radius, "lanes": before.lanes },
        "takes_buildings": takes,
    });
    Ok(v)
}

/// [interchange] `add_interchange {from, to, lanes_fwd?, lanes_bwd?, check?,
/// implement?}`: a diamond interchange for a cross street drawn from `from`
/// to `to` across the highway, as the Road tool's Interchange preset lays
/// it. `check` only plans it (nothing is added). Refused with `refused`
/// {why, at}: the spot to look at.
pub(super) fn add_interchange(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let from = opt_vec2(cmd, "from")?.ok_or("from [x,y] is required")?;
    let to = opt_vec2(cmd, "to")?.ok_or("to [x,y] is required")?;
    let f = opt_u64(cmd, "lanes_fwd")?.map_or(2, |n| n.min(4) as u8);
    let b = opt_u64(cmd, "lanes_bwd")?.map_or(2, |n| n.min(4) as u8);
    let check = opt_bool(cmd, "check")?.unwrap_or(false);
    // [w1-roads] `layout`: street_under (the diamond, default) or street_over.
    let layout = match opt_str(cmd, "layout")? {
        Some(l) => nd_sim::world::interchange::InterchangeLayout::parse(l).ok_or_else(|| format!("unknown layout {l:?}; street_under or street_over"))?,
        None => ctx.tools.interchange_layout,
    };
    let w = &mut ctx.sim.world;
    let planned = if check { w.plan_interchange(from, to, (f, b), layout).map(|p| (p, Vec::new())) } else { w.add_interchange(from, to, (f, b), layout) };
    let (plan, ids) = match planned {
        Ok(x) => x,
        Err(r) => {
            let mut v = project_state(ctx);
            v["refused"] = json!({ "why": r.why, "at": [r.at.x, r.at.y] });
            v["implemented"] = json!(false);
            return Ok(v);
        }
    };
    let implemented = !check && opt_bool(cmd, "implement")?.unwrap_or(false);
    if implemented {
        let _ = ctx.sim.world.try_implement();
    }
    if !check {
        ctx.tools.status = format!("Diamond interchange added by remote{}", if implemented { " and implemented" } else { " (pending)" });
    }
    let mut v = project_state(ctx);
    v["gesture_ids"] = json!(ids.iter().map(|g| g.0).collect::<Vec<_>>());
    v["implemented"] = json!(implemented && ctx.sim.world.implement_refused.is_none());
    let pts = |g: &Gesture| match g {
        Gesture::Road { points, lanes_fwd, lanes_bwd, .. } => json!({ "points": points.iter().map(|p| [round(p.x), round(p.y)]).collect::<Vec<_>>(), "lanes_fwd": lanes_fwd, "lanes_bwd": lanes_bwd }),
        _ => json!(null),
    };
    v["interchange"] = json!({
        "kept_street": plan.kept_street,
        "terminals": plan.terminals.iter().map(|p| [round(p.x), round(p.y)]).collect::<Vec<_>>(),
        "crossings": plan.crossings.iter().map(|p| [round(p.x), round(p.y)]).collect::<Vec<_>>(),
        "roads": plan.gestures.iter().map(pts).collect::<Vec<_>>(),
    });
    Ok(v)
}

pub(super) fn add_zone(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let polygon = req_points(cmd, "polygon")?;
    if polygon.len() < 3 {
        return Err("a zone needs at least three corners".into());
    }
    let land_use = land_use_of(req_str(cmd, "land_use")?)?;
    // [r4-leisure] commercial land with a sub-zone: the zone and the
    // sub-zone painted over its parcels, one step
    let sub = match opt_str(cmd, "sub_zone")? {
        Some(k) if land_use.is_commercial() && nd_sim::commercial::CommercialSub::is_choice(k) => Some(nd_sim::commercial::CommercialSub::from_key(k).map_or("auto", |s| s.key())),
        Some(k) => return Err(format!("sub_zone {k:?} is not one of {} for commercial land", nd_sim::commercial::COMMERCIAL_CHOICES.map(|c| c.0).join(", "))),
        None => None,
    };
    let id = match sub {
        Some(k) => ctx.sim.world.add_zone_gesture(polygon, land_use, Some(k)),
        None => ctx.sim.world.add_gesture(Gesture::Zone { polygon, land_use }),
    };
    let implemented = opt_bool(cmd, "implement")?.unwrap_or(false);
    if implemented {
        let _ = ctx.sim.world.try_implement();
    }
    ctx.tools.status = format!("{} zone added by remote{}", land_use.label(), if implemented { " and implemented" } else { " (pending)" });
    let mut v = project_state(ctx);
    v["gesture_id"] = json!(id.0);
    v["implemented"] = json!(implemented && ctx.sim.world.implement_refused.is_none());
    Ok(v)
}

/// [park-paths] `grounds_junctions {lot?, kind?, near?, radius?}`: the gates
/// a path may join.
pub(super) fn grounds_junctions(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let lot: Option<nd_sim::LotId> = field(cmd, "lot").map(key_from).transpose()?;
    let near = opt_vec2(cmd, "near")?;
    let radius = opt_f32(cmd, "radius")?.unwrap_or(150.0);
    Ok(grounds::list(&ctx.sim.world, lot, opt_str(cmd, "kind")?, near, radius))
}

/// `bulldoze {gesture_id, implement?}` marks a gesture for removal;
/// `bulldoze {at, whole?, implement?}` the road piece a click there takes
/// ([r25-roadfix] the whole road only with `whole: true`);
/// [free-placement] `bulldoze {building}` takes a city building at once,
/// its ground back to the zoning plan.
pub(super) fn bulldoze(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    if let Some(v) = field(cmd, "building") {
        let bid: nd_sim::BuildingId = key_from(v)?;
        let msg = ctx.sim.world.bulldoze_building(bid)?;
        ctx.tools.status = format!("{msg}; its ground goes back to the zoning plan.");
        return Ok(json!({ "message": ctx.tools.status, "treasury": round(ctx.sim.world.economy.treasury) }));
    }
    // [pt-ux] `at`: as a Bulldoze click there, only the road's piece
    // between its junctions.
    // [r25-roadfix] (A2) Never the whole road unasked: a click that would
    // take all of it (no junction along it) is refused unless `whole: true`,
    // which also takes the whole road from any point on it.
    if let Some(at) = opt_vec2(cmd, "at")? {
        let (id, mut a, mut b) = crate::tools::road_piece_at(&ctx.sim, at, ctx.tools.depth).ok_or("no road there")?;
        let whole_asked = opt_bool(cmd, "whole")?.unwrap_or(false);
        if whole_asked {
            (a, b) = (0.0, ctx.sim.world.road_length(id).unwrap_or(b));
        } else if ctx.sim.world.road_piece_whole(id, (a, b)) {
            let name = ctx.sim.world.road_name(id, at).unwrap_or_else(|| format!("road {}", id.0));
            return Err(format!("this takes the whole of {name} ({:.0} m, no junction along it to stop at): send whole: true to mark the whole road", (b - a).abs()));
        }
        let left = ctx.sim.world.remove_road_piece(id, a, b);
        let now = opt_bool(cmd, "implement")?.unwrap_or(false);
        if now {
            let _ = ctx.sim.world.try_implement();
        }
        ctx.tools.status = if now { format!("Road piece ({:.0} m) removed.", (b - a).abs()) } else { format!("Road piece ({:.0} m) marked for removal. Ctrl+Enter implements.", (b - a).abs()) };
        let mut v = project_state(ctx);
        v["piece"] = json!({ "gesture_id": id.0, "from_m": round(a), "to_m": round(b), "roads_left": left, "whole": left == 0 });
        return Ok(v);
    }
    let id = GestureId(opt_u64(cmd, "gesture_id")?.ok_or("missing gesture_id, at (or building)")?);
    if ctx.sim.world.gesture(id).is_none() {
        return Err(format!("no gesture {}", id.0));
    }
    ctx.sim.world.remove_gesture(id);
    if opt_bool(cmd, "implement")?.unwrap_or(false) {
        let _ = ctx.sim.world.try_implement();
    }
    ctx.tools.status = "Marked for removal. Ctrl+Enter implements.".into();
    Ok(project_state(ctx))
}
