//! [tools] `intersection`: read and set what the Intersection editor edits
//! (signals, phase greens, the protected left arrow, banned lefts, lane
//! permissions, crosswalk upgrades), and open or close the editor.

use nd_sim::junctions::{CrossingUpgrade, LeftArrow, SignalMode};
use nd_sim::traffic::{arrows_label, parse_arrows};
use nd_sim::{IntersectionView, World};
use serde_json::{json, Value};

use super::ctx::Ctx;
use super::view::*;
use crate::tools::ToolState;

/// The editor's view as JSON.
pub fn view_json(w: &World, v: &IntersectionView) -> Value {
    let approaches: Vec<Value> = v
        .approaches
        .iter()
        .enumerate()
        .map(|(i, a)| {
            json!({
                "index": i, "segment": a.segment.0, "street": a.name, "dir": v2(a.dir), "from": v2(v.at + a.dir * (v.radius + 25.0)),
                "lanes": a.arrows.iter().map(|&x| arrows_label(x)).collect::<Vec<_>>(), "offered": arrows_label(a.exits),
                "set_by_player": a.fixed, "left_forbidden": a.no_left, "priority": a.priority.label(), "control": format!("{:?}", a.control).to_lowercase(), "left_possible": a.left_possible, "queued": a.queued,
                // [pt-ux] Each arriving lane's stop line and its moves (the editor's arrows).
                "lane_ends": a.lanes.iter().map(|l| json!({ "end": v2(l.end), "dir": v2(l.dir), "moves": l.moves.iter().map(|m| json!({
                    "move": if m.uturn { "U".to_string() } else { arrows_label(m.bit) }, "allowed": m.permitted,
                    // [r26-lanepaths] The path it belongs to: the exit street (approach index), on or off.
                    "exit": v.approaches.iter().position(|x| x.segment == m.exit), "exit_street": v.approaches.iter().find(|x| x.segment == m.exit).map(|x| x.name.clone()), "uturn": m.uturn, "path_on": m.on,
                })).collect::<Vec<_>>() })).collect::<Vec<_>>(),
                "set_by_paths": a.paths,
            })
        })
        .collect();
    let phases: Vec<Value> = v.phases.iter().enumerate().map(|(k, p)| json!({ "index": k, "approaches": p.approaches, "green_s": round(p.green), "running": p.running })).collect();
    let crossings: Vec<Value> = v
        .crossings
        .iter()
        .map(|c| {
            json!({
                "index": c.index, "mid": v2(c.mid), "ends": [v2(c.ends[0]), v2(c.ends[1])], "upgrade": c.upgrade.label(), "signalised": c.signalised,
                "kind": format!("{:?}", c.kind).to_lowercase(), "button_light": c.light.map(|l| l.label()),
                "footbridge": c.footbridge.map(|(top, foot, width)| json!({ "walkway": [v2(top[0]), v2(top[1])], "stair_feet": [v2(foot[0]), v2(foot[1])], "width": round(width) })),
                "crosswalk_kept": c.kept, "crosswalk_removed": c.closed, "ramp": c.ramp, "shut": c.shut,
                // [r4-edge-bridges] The junction its upgrade belongs to (it follows the junction when moved).
                "belongs_to": c.belongs_to.as_ref().map(|(at, street)| json!({ "junction": v2(*at), "streets": w.junction_streets(*at), "crosses": street })),
            })
        })
        .collect();
    let r = &v.rule;
    json!({
        "at": v2(v.at), "junction": v.node.is_some(), "node": v.node.map(|n| n.0), "radius": round(v.radius), "roundabout": v.roundabout,
        "signalized": v.signalized,
        "rule": {
            "signal": r.signal.label(), "left_arrow": r.left_arrow.label(), "arrow_seconds": round(r.arrow_seconds),
            "greens": r.greens.iter().map(|(d, s)| json!({ "dir": v2(*d), "seconds": round(*s) })).collect::<Vec<_>>(),
            "no_left": r.no_left.iter().map(|d| v2(*d)).collect::<Vec<_>>(),
            "priority": r.priority.iter().map(|(d, p)| json!({ "dir": v2(*d), "set": p.label() })).collect::<Vec<_>>(),
            "all_way_stop": r.all_way_stop,
        },
        "approaches": approaches, "phases": phases, "crossings": crossings,
        "footbridges": w.walk.footbridges.len(), "button_presses_total": w.peds.button_presses_total,
    })
}

fn approach_index(v: &IntersectionView, sel: &Value) -> Result<usize, String> {
    if let Some(i) = sel.as_u64() {
        return (i as usize).lt(&v.approaches.len()).then_some(i as usize).ok_or_else(|| format!("no approach {i}"));
    }
    let p = vec2_of(sel).map_err(|_| "an approach is its index or a point [x, y] on its street".to_string())?;
    v.approaches
        .iter()
        .enumerate()
        .min_by(|a, b| (v.at + a.1.dir * 30.0).distance(p).total_cmp(&(v.at + b.1.dir * 30.0).distance(p)))
        .map(|(i, _)| i)
        .ok_or_else(|| "no street arrives there".into())
}

/// The crosswalk a command names: `crossing` as a walk-graph index or a
/// point near it, or the only one there.
fn pick_crossing(cmd: &Value, view: &IntersectionView, what: &str) -> Result<u32, String> {
    let k = match field(cmd, "crossing") {
        Some(Value::Number(n)) => n.as_u64().ok_or("crossing: an index")? as u32,
        Some(p) => {
            let p = vec2_of(p)?;
            view.crossings.iter().min_by(|a, b| a.mid.distance(p).total_cmp(&b.mid.distance(p))).map(|c| c.index).ok_or("no crosswalk here")?
        }
        None if view.crossings.len() == 1 => view.crossings[0].index,
        None => return Err(format!("{what} needs \"crossing\": its index or [x,y] (this junction has several)")),
    };
    if !view.crossings.iter().any(|c| c.index == k) {
        return Err(format!("crosswalk {k} is not at this junction"));
    }
    Ok(k)
}

/// `{"cmd":"intersection","at":[x,y], ...}`: with only `at` (or nothing:
/// the editor's junction) it reads; any of the setting fields edits, in
/// this order: `signal`, `greens`, `left_arrow`/`arrow_seconds`,
/// `left_turns`/`no_left`, `lanes`, `crossing`. `open`/`close` show or hide
/// the editor modal.
pub fn command(cmd: &Value, w: &mut World, tools: &mut ToolState) -> Result<Value, String> {
    let at = match opt_vec2(cmd, "at")? {
        Some(p) => p,
        None => tools.junction_editor.as_ref().map(|e| e.at).ok_or("missing field \"at\": [x, y] near a junction or crosswalk (or open the editor first)")?,
    };
    let Some(view) = w.intersection_view(at) else {
        // [rail-crossing] A level crossing is no junction, but it is a
        // crossing: read it.
        return super::crossings::near_json(w, at, 40.0).map(|c| json!({ "intersection": null, "level_crossing": c })).ok_or_else(|| "no junction or crosswalk there".into());
    };
    let mut done: Vec<String> = Vec::new();
    // The junction's rule.
    let mut rule = view.rule.clone();
    let mut rule_changed = false;
    if let Some(s) = opt_str(cmd, "signal")? {
        rule.signal = SignalMode::parse(s).ok_or("signal: auto|signals|none")?;
        rule_changed = true;
    }
    if let Some(g) = field(cmd, "greens") {
        match g {
            Value::String(s) if s == "default" || s == "reset" => rule.greens.clear(),
            Value::Array(a) => {
                // Seconds per phase, in the order `phases` lists them (null
                // leaves a phase as it is).
                for (k, x) in a.iter().enumerate() {
                    let Some(secs) = x.as_f64() else { continue };
                    let ph = view.phases.get(k).ok_or_else(|| format!("no phase {k}: the junction has {}", view.phases.len()))?;
                    for &ap in &ph.approaches {
                        if let Some(a) = view.approaches.get(ap) {
                            rule.set_green(a.dir, Some(secs as f32));
                        }
                    }
                }
            }
            _ => return Err("greens: [seconds per phase, ...] or \"default\"".into()),
        }
        rule_changed = true;
    }
    if let Some(s) = opt_str(cmd, "left_arrow")? {
        rule.left_arrow = LeftArrow::parse(s).ok_or("left_arrow: auto|always|never")?;
        rule_changed = true;
    }
    if let Some(s) = opt_f32(cmd, "arrow_seconds")? {
        rule.arrow_seconds = s.max(0.0);
        rule_changed = true;
    }
    if let Some(b) = opt_bool(cmd, "left_turns")? {
        for a in view.approaches.iter().filter(|a| a.left_possible) {
            rule.set_left_forbidden(a.dir, !b);
        }
        rule_changed = true;
    }
    if let Some(list) = field(cmd, "no_left") {
        // [approach, ...]: those approaches forbid the left, the rest allow it.
        let arr = list.as_array().ok_or("no_left: [approach index or [x,y], ...]")?;
        let picked: Vec<usize> = arr.iter().map(|x| approach_index(&view, x)).collect::<Result<_, _>>()?;
        for (i, a) in view.approaches.iter().enumerate() {
            rule.set_left_forbidden(a.dir, picked.contains(&i));
        }
        rule_changed = true;
    }
    // [r23-roads] (GAP-6) Who goes first without signals. Like the
    // editor, not at a roundabout (the ring gives way) or with signals.
    let signals = match rule.signal {
        SignalMode::Signals => true,
        SignalMode::Unsignalised => false,
        SignalMode::Auto => view.signalized,
    };
    let sets_priority = opt_bool(cmd, "all_way_stop")? == Some(true) || field(cmd, "priority").is_some_and(|p| !matches!(p, Value::String(s) if s == "reset" || s == "default"));
    if sets_priority && (view.roundabout || signals) {
        let what = if view.roundabout { "a roundabout (traffic on the ring has priority)" } else { "a junction with signals (set \"signal\":\"none\" first)" };
        return Err(format!("priority and all_way_stop are for junctions without signals; this is {what}"));
    }
    if let Some(b) = opt_bool(cmd, "all_way_stop")? {
        rule.all_way_stop = b;
        rule_changed = true;
    }
    if let Some(list) = field(cmd, "priority") {
        match list {
            Value::String(s) if s == "reset" || s == "default" => rule.priority.clear(),
            Value::Array(a) => {
                for pair in a {
                    let bad = || "priority: [[approach index or [x,y], \"auto|priority|give_way|stop\"], ...] or \"reset\"".to_string();
                    let p = pair.as_array().filter(|p| p.len() == 2).ok_or_else(bad)?;
                    let ai = approach_index(&view, &p[0])?;
                    let set = p[1].as_str().and_then(nd_sim::junctions::ApproachPriority::parse).ok_or_else(bad)?;
                    rule.set_priority(view.approaches[ai].dir, set);
                }
            }
            _ => return Err("priority: [[approach index or [x,y], \"auto|priority|give_way|stop\"], ...] or \"reset\"".into()),
        }
        rule_changed = true;
    }
    if rule_changed {
        if view.node.is_none() {
            return Err("a lone crosswalk has no junction settings".into());
        }
        w.set_junction_rule(rule)?;
        done.push("junction settings".into());
    }
    // Lane permissions: {"approach": i or [x,y], "lanes": ["L", "S+R"] or "reset"}.
    if let Some(l) = field(cmd, "lanes") {
        let view = w.intersection_view(at).ok_or("the junction is gone")?;
        let k = view.intersection.ok_or("a lone crosswalk has no lanes to set")?;
        let ai = approach_index(&view, field(cmd, "approach").ok_or("lanes needs \"approach\": its index or [x,y]")?)?;
        let arrows = match l {
            Value::String(s) if s == "reset" || s == "default" => None,
            Value::Array(a) => Some(a.iter().map(|x| x.as_str().and_then(parse_arrows).ok_or_else(|| format!("lane arrows like \"L\", \"S+R\", got {x}"))).collect::<Result<Vec<u8>, String>>()?),
            _ => return Err("lanes: [\"L\", \"S+R\", ...] leftmost first, or \"reset\"".into()),
        };
        w.set_lane_permissions(k, view.approaches[ai].segment, arrows)?;
        done.push(format!("lanes of {}", view.approaches[ai].name));
    }
    // [r26-lanepaths] One lane's paths: {"approach", "lane", "path": exit, "on": bool (default: flip)}
    // or {"approach", "lane", "moves": "L+S"} (only that lane changes).
    if field(cmd, "path").is_some() || field(cmd, "moves").is_some() {
        let view = w.intersection_view(at).ok_or("the junction is gone")?;
        let k = view.intersection.ok_or("a lone crosswalk has no lanes")?;
        let ai = approach_index(&view, field(cmd, "approach").ok_or("path/moves needs \"approach\": its index or [x,y]")?)?;
        let lane = opt_u64(cmd, "lane")?.ok_or("path/moves needs \"lane\": 0 the leftmost")? as usize;
        let a = &view.approaches[ai];
        let res = if let Some(spec) = field(cmd, "path") {
            let exit = path_exit(&view, ai, lane, spec)?;
            w.set_lane_path(k, a.segment, lane, exit, opt_bool(cmd, "on")?)
        } else {
            let text = opt_str(cmd, "moves")?.ok_or("moves: \"L\", \"S+R\", ...")?;
            let bits = parse_arrows(text).ok_or_else(|| format!("moves like \"L\", \"S+R\", got {text}"))?;
            w.set_lane_moves(k, a.segment, lane, bits)
        };
        // The open editor says what happened, as a click there would.
        if let Some(e) = tools.junction_editor.as_mut() {
            e.message = Some(match &res {
                Ok(m) => (m.clone(), true),
                Err(x) => (format!("Not done: {x}."), false),
            });
        }
        done.push(res?);
    }
    // [r26-lanepaths] Every crosswalk of the junction at once: "footbridge" (Footbridge all lanes), "none" or "button".
    if let Some(u) = opt_str(cmd, "all_crossings")? {
        if u == "undo" {
            done.push(w.undo_all_crossings()?);
        } else {
            let upgrade = match CrossingUpgrade::parse(u) {
                Some(x @ (CrossingUpgrade::Footbridge | CrossingUpgrade::None | CrossingUpgrade::Button)) => x,
                _ => return Err("all_crossings: footbridge|none|button|undo".into()),
            };
            done.push(w.set_all_crossings(at, upgrade)?);
        }
    }
    // A crosswalk upgrade: {"crossing": index or [x,y], "upgrade": "none|button|footbridge"}.
    if let Some(u) = opt_str(cmd, "upgrade")? {
        let upgrade = CrossingUpgrade::parse(u).ok_or("upgrade: none|button|footbridge|removed")?;
        let view = w.intersection_view(at).ok_or("the junction is gone")?;
        let k = pick_crossing(cmd, &view, "upgrade")?;
        w.set_crossing_upgrade(k, upgrade)?;
        done.push(format!("crosswalk {k}: {}", upgrade.label()));
    }
    // [footbridge] Keep the crosswalk under a footbridge at grade (true), or
    // let the bridge replace it (false, the default).
    if let Some(keep) = opt_bool(cmd, "keep_crosswalk")? {
        let view = w.intersection_view(at).ok_or("the junction is gone")?;
        let k = pick_crossing(cmd, &view, "keep_crosswalk")?;
        w.set_crosswalk_kept(k, keep)?;
        done.push(format!("crosswalk {k}: {}", if keep { "kept under its footbridge" } else { "replaced by its footbridge" }));
    }
    if opt_bool(cmd, "open")? == Some(true) {
        tools.junction_editor = crate::ui::junction::EditorState::open(w, at);
        if let (Some(e), Some(i)) = (tools.junction_editor.as_mut(), opt_u64(cmd, "select_approach")?) {
            e.approach = Some(i as usize);
        }
        if let (Some(e), Some(c)) = (tools.junction_editor.as_mut(), opt_u64(cmd, "select_crossing")?) {
            e.crossing = Some(c as u32);
        }
    }
    // [pt-ux] The editor's lane arrows: `lane_menu` / `hover_lane`
    // [approach, lane] open that lane's menu or show its moves as hovered
    // (null closes / clears).
    for (key, menu) in [("lane_menu", true), ("hover_lane", false)] {
        let Some(x) = field(cmd, key) else { continue };
        let e = tools.junction_editor.as_mut().ok_or_else(|| format!("{key} needs the editor open (open: true)"))?;
        let pick = match x {
            Value::Null => None,
            Value::Array(a) if a.len() == 2 => Some((a[0].as_u64().ok_or("approach index")? as usize, a[1].as_u64().ok_or("lane index")? as usize)),
            _ => return Err(format!("{key}: [approach, lane] or null")),
        };
        if menu {
            e.lane_menu = pick;
        } else {
            e.hover_lane = pick;
        }
    }
    // [r26-lanepaths] `path_pin`: one path of the picked lane (`lane_menu`)
    // drawn as under the pointer (exit as for `path`), null clears.
    if let Some(x) = field(cmd, "path_pin") {
        let e = tools.junction_editor.as_mut().ok_or("path_pin needs the editor open (open: true)")?;
        e.path_pin = match x {
            Value::Null => None,
            spec => {
                let (ai, lane) = e.lane_menu.ok_or("path_pin needs a lane picked (lane_menu: [approach, lane])")?;
                let view = w.intersection_view(e.at).ok_or("the junction is gone")?;
                Some(path_exit(&view, ai, lane, spec)?)
            }
        };
    }
    if let (Some(e), Some(x)) = (tools.junction_editor.as_mut(), opt_f32(cmd, "extent")?) {
        e.extent = x.clamp(crate::ui::junction::EXTENT_MIN, crate::ui::junction::EXTENT_MAX);
    }
    if opt_bool(cmd, "close")? == Some(true) || opt_bool(cmd, "open")? == Some(false) {
        tools.junction_editor = None;
    }
    let view = w.intersection_view(at).ok_or("the junction is gone")?;
    let level = view.node.and_then(|n| w.level_crossings().iter().position(|c| c.node == n)).map(|k| super::crossings::crossing_json(w, k, &w.level_crossings()[k]));
    Ok(json!({ "intersection": view_json(w, &view), "level_crossing": level, "done": done, "editor_open": tools.junction_editor.is_some() }))
}

/// [r26-lanepaths] The exit street a path of lane `lane` of approach `ai`
/// goes into: an approach index or a point on the street, "uturn", or
/// "left" / "straight" / "right" (when the lane has one such path).
fn path_exit(v: &IntersectionView, ai: usize, lane: usize, spec: &Value) -> Result<nd_sim::roads::SegmentId, String> {
    let l = v.approaches[ai].lanes.get(lane).ok_or_else(|| format!("no lane {lane}: lanes are 0..{}", v.approaches[ai].lanes.len()))?;
    let mut exits: Vec<(nd_sim::roads::SegmentId, u8, bool)> = Vec::new();
    for m in &l.moves {
        if !exits.iter().any(|e| e.0 == m.exit) {
            exits.push((m.exit, m.bit, m.uturn));
        }
    }
    let pick = match spec {
        Value::String(s) => {
            let s = s.to_ascii_lowercase();
            let found: Vec<_> = match s.as_str() {
                "u" | "uturn" | "u-turn" | "u_turn" => exits.iter().filter(|e| e.2).collect(),
                _ => {
                    let bit = parse_arrows(&s).ok_or("path: an approach index, [x,y], \"uturn\", \"left\", \"straight\" or \"right\"")?;
                    exits.iter().filter(|e| !e.2 && e.1 == bit).collect()
                }
            };
            match found[..] {
                [one] => one.0,
                [] => return Err(format!("lane {lane} has no {s} path")),
                _ => return Err(format!("lane {lane} has several {s} paths: name the exit by its approach index")),
            }
        }
        Value::Number(_) => v.approaches.get(approach_index(v, spec)?).map(|a| a.segment).ok_or("no such approach")?,
        _ => v.approaches[approach_index(v, spec)?].segment,
    };
    exits.iter().any(|e| e.0 == pick).then_some(pick).ok_or_else(|| format!("lane {lane} has no path into that street"))
}

/// A stretch with no room for a column.
pub fn gap_json(g: &nd_sim::pillars::Gap) -> Value {
    json!({ "from": v2(g.a), "to": v2(g.b), "end_in_the_air": g.end, "over_road": g.over_road, "level": round(g.level), "reason": g.reason() })
}

/// For the Road tool's state: the columns of the raised road drawn.
pub fn pillars_json(n: &crate::tools::PillarNote) -> Value {
    json!({
        "count": n.count, "buyouts": n.buyouts, "empty_lots": n.lots, "refusal": n.refusal,
        "gaps": n.gaps.iter().map(gap_json).collect::<Vec<_>>(),
        "at": n.at.iter().map(|p| v2(*p)).collect::<Vec<_>>(),
    })
}

/// Set or reset the lane arrows of one street arriving at a junction.
pub(super) fn lane_use(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let at = opt_vec2(cmd, "junction")?.ok_or("missing field \"junction\": [x, y]")?;
    let w = &mut ctx.sim.world;
    let k = junction_near(w, at).ok_or("no junctions")?;
    let node = w.traffic.net.intersections[k].node;
    let from = opt_vec2(cmd, "approach")?.ok_or("missing field \"approach\": [x, y] on the arriving street")?;
    let segment = w
        .traffic
        .net
        .approaches
        .iter()
        .filter(|a| a.node == node)
        .min_by(|a, b| {
            let d = |s| {
                let (p, q) = w.roads.segment_points(s);
                nd_sim::roads::project_on_segment(from, p, q).1.distance(from)
            };
            d(a.segment).total_cmp(&d(b.segment))
        })
        .map(|a| a.segment)
        .ok_or("no street arrives at that junction")?;
    let arrows = match field(cmd, "lanes") {
        Some(Value::String(s)) if s == "reset" || s == "default" => None,
        Some(Value::Array(a)) => Some(
            a.iter()
                .map(|x| x.as_str().and_then(nd_sim::traffic::parse_arrows).ok_or_else(|| format!("lane arrows like \"L\", \"S+R\", \"L+S\", got {x}")))
                .collect::<Result<Vec<u8>, String>>()?,
        ),
        _ => return Err("field \"lanes\": [\"L\", \"S+R\", ...] leftmost first, or \"reset\"".into()),
    };
    w.traffic.set_lane_use(segment, node, arrows)?;
    Ok(json!({ "junction": junction_detail(w, k) }))
}
