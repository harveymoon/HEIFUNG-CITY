//! [r46-estates] Housing estates over the remote API: `housing` (every
//! estate with its blocks and its books, the shares of the plots they hold,
//! the city's two ways out of one that stands still, dev actions to start
//! one here, to raise and finish its phases, and to ask why there is no room
//! for one)
//! and the `housing` block of `inspect` on one of their buildings.

use super::view::{field, key_from, key_str, points, round, v2};
use nd_sim::housing::{BlockPlan, HousingId};
use nd_sim::world::{HousingBar, HousingOrder, HousingTally};
use nd_sim::{BuildingId, World};
use serde_json::{json, Value};

/// One estate as data.
fn estate_json(w: &World, id: HousingId) -> Value {
    let Some(e) = w.estate.housing.get(id) else { return Value::Null };
    let (d, s) = (&e.design, &e.sales);
    let (stand, lived) = w.housing_lived_in(e);
    json!({
        "id": key_str(id),
        "name": e.name,
        "firm": e.firm,
        "taken_over_from": e.before,
        "state": if w.housing_stands_empty(e) { "empty" } else { e.state.key() },
        "phase": e.phase + 1,
        "phases": e.phases(),
        "pos": v2(e.center()),
        "gate": v2(e.gate[0]),
        "facing": e.blocks.first().map(|b| v2(b.facing)),
        "design": { "plan": format!("{:?}", d.plan).to_lowercase(), "look": d.look.map(|l| l.label()), "tier": format!("{:?}", d.tier).to_lowercase(), "floors": d.floors, "same": d.same },
        "homes": e.homes(),
        "homes_standing": stand,
        "homes_lived_in": lived,
        "sales": {
            "sold": s.sold, "a_day": round(s.pace), "price": s.price.round(), "money": s.money.round(), "ground": s.ground.round(),
            "loan": s.loan.round(), "city": s.city.round(), "families_waiting": s.buyers.len(),
            "stopped_day": (s.stops > 0).then_some(s.stopped_day + 1), "stops": s.stops,
        },
        "city_can": { "finish_for": w.housing_finish_price(id), "pull_down_for": w.housing_clear_price(id) },
        "started_day": e.started_day + 1,
        "finished_day": (e.finished_day > 0).then_some(e.finished_day + 1),
        "blocks": e.blocks.iter().enumerate().map(|(i, b)| {
            let on = b.building.and_then(|x| w.buildings.get(x));
            json!({
                "no": i + 1,
                "phase": b.phase + 1,
                "at": v2(b.at),
                "building": b.building.map(key_str),
                "progress": on.map(|x| x.construction.as_ref().map_or(1.0, |c| round(c.progress))),
                "waits": on.is_some_and(|x| x.construction.as_ref().is_some_and(|c| c.held)),
                "homes": on.map(|x| x.planned_capacity().0),
                "households": on.map(|x| x.households.len()),
            })
        }).collect::<Vec<_>>(),
        "site": points(&e.site),
    })
}

/// `inspect.building.housing`: the estate it is a block of, or null.
pub fn building_housing(w: &World, id: BuildingId) -> Value {
    match w.housing_of(w.host_of(id)) {
        Some((eid, e, p)) => json!({ "estate": key_str(eid), "name": e.name, "block": p.no, "blocks": e.blocks.len(), "firm": e.firm, "state": e.state.key(), "shops": p.shops }),
        None => Value::Null,
    }
}

fn tally(t: &HousingTally) -> Value {
    json!({ "plots": t.plots, "estate_plots": t.held_plots, "share": round(t.share()) })
}

/// `housing {action}`.
pub fn command(cmd: &Value, w: &mut World) -> Result<Value, String> {
    match cmd.get("action").and_then(|v| v.as_str()).unwrap_or("list") {
        "list" | "summary" => {
            let (city, districts) = w.housing_tally();
            Ok(json!({
                "estates": w.estate.housing.keys().map(|id| estate_json(w, id)).collect::<Vec<_>>(),
                "city": tally(&city),
                "districts": districts.iter().map(|(d, t)| json!({ "id": d, "name": w.districts.get_story(*d).map(|d| d.name.clone()), "tally": tally(t) })).collect::<Vec<_>>(),
                "log": serde_json::to_value(&w.estate.housing_log).unwrap_or(Value::Null),
                "rules": {
                    "blocks": [nd_sim::housing::MIN_BLOCKS, nd_sim::housing::MAX_BLOCKS], "city_share": round(nd_sim::housing::CITY_SHARE),
                    "same_design_m": round(nd_sim::housing::SAME_DESIGN_M), "going_up": nd_sim::housing::going_up(w.citizens.len()),
                },
            }))
        }
        // The two buttons on the card of an estate that stands still.
        a @ ("pay_to_finish" | "pull_down") => {
            let id: HousingId = key_from(field(cmd, "id").ok_or("missing id")?)?;
            let done = if a == "pull_down" { w.pull_down_housing(id)? } else { w.finish_housing_by_city(id)? };
            Ok(json!({ "done": done, "estate": estate_json(w, id) }))
        }
        // Dev: why there is, or is not, room for one here.
        "ground" => {
            let at = place(cmd)?.ok_or("near must be [x, y]")?;
            let (why, quarters) = w.housing_ground_report(at.0, at.1, plan_of(cmd)?.unwrap_or(BlockPlan::Tower), bar_of(cmd));
            Ok(json!({ "plots": why, "groups": quarters.iter().map(|(at, n, m2, ways, wrong)| json!({ "at": v2(*at), "plots": n, "m2": m2.round(), "ways": ways, "wrong": wrong })).collect::<Vec<_>>() }))
        }
        // Dev: an estate here now, whatever stands there.
        "start" => {
            let order = HousingOrder { near: place(cmd)?, plan: plan_of(cmd)?, bar: bar_of(cmd), most: field(cmd, "most").and_then(|v| v.as_u64()).map(|n| n as usize), seed: field(cmd, "seed").and_then(|v| v.as_u64()).unwrap_or(1) };
            let id = w.force_housing(&order)?;
            Ok(json!({ "started": estate_json(w, id) }))
        }
        // Dev: every block up to the end of `phase` stands finished.
        "finish" => {
            let id: HousingId = key_from(field(cmd, "id").ok_or("missing id")?)?;
            if !w.estate.housing.contains_key(id) {
                return Err("no such estate".into());
            }
            let phase = field(cmd, "phase").and_then(|v| v.as_u64()).map_or(u8::MAX, |p| (p.clamp(1, 255) - 1) as u8);
            w.finish_housing(id, phase);
            Ok(json!({ "estate": estate_json(w, id) }))
        }
        // Dev: what goes up now has come so far.
        "raise" => {
            let id: HousingId = key_from(field(cmd, "id").ok_or("missing id")?)?;
            w.raise_housing(id, field(cmd, "progress").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32);
            Ok(json!({ "estate": estate_json(w, id) }))
        }
        // Dev: families of the town move in.
        "people" => {
            let id: HousingId = key_from(field(cmd, "id").ok_or("missing id")?)?;
            let moved = w.people_housing(id, field(cmd, "share").and_then(|v| v.as_f64()).unwrap_or(0.9) as f32);
            Ok(json!({ "families": moved, "estate": estate_json(w, id) }))
        }
        // Dev: its money is gone.
        "break" => {
            let id: HousingId = key_from(field(cmd, "id").ok_or("missing id")?)?;
            w.break_housing(id);
            Ok(json!({ "estate": estate_json(w, id) }))
        }
        a => Err(format!("unknown action {a:?}: list, pay_to_finish, pull_down, start, finish, raise, people, break, ground")),
    }
}

/// `near: [x, y]` and `radius`.
fn place(cmd: &Value) -> Result<Option<(nd_sim::Vec2, f32)>, String> {
    let Some(v) = field(cmd, "near") else { return Ok(None) };
    let at = v.as_array().filter(|a| a.len() == 2).and_then(|a| Some(nd_sim::Vec2::new(a[0].as_f64()? as f32, a[1].as_f64()? as f32))).ok_or("near must be [x, y]")?;
    Ok(Some((at, field(cmd, "radius").and_then(|v| v.as_f64()).unwrap_or(300.0) as f32)))
}

fn plan_of(cmd: &Value) -> Result<Option<BlockPlan>, String> {
    let Some(s) = field(cmd, "plan").and_then(|v| v.as_str()) else { return Ok(None) };
    BlockPlan::ALL.iter().find(|p| format!("{p:?}").eq_ignore_ascii_case(s)).map(|p| Some(*p)).ok_or_else(|| format!("no plan {s:?}: tower, slab, walkup, luxe or house"))
}

fn bar_of(cmd: &Value) -> HousingBar {
    match field(cmd, "bar").and_then(|v| v.as_str()).unwrap_or("any") {
        "empty" => HousingBar::Empty,
        "old" => HousingBar::Old,
        _ => HousingBar::Any,
    }
}
