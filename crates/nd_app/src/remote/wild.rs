//! [r34-wild] The wild by remote (`nd_sim::wild`).
//!
//! - `wild {}`: the fire risk and the campfire ban, brush fires (burning
//!   and burnt cells), every National Park (scenery, pull, rangers,
//!   lookouts, cabins, visitors, fees) and every campground (pitches
//!   taken and free, guests tonight, takings).
//! - `wild_fire {at: [x, y]}` (dev): start a brush fire there, as if a
//!   campfire of the nearest campground got away.

use nd_sim::World;
use serde_json::{json, Value};

use super::ctx::Ctx;
use super::view::{key_str, round, v2};

pub fn park_json(w: &World, anchor: nd_sim::BuildingId) -> Value {
    let Some(r) = w.national_park_report(anchor) else { return Value::Null };
    let p = &w.wild.parks[&r.anchor];
    let mut v = serde_json::to_value(&r).unwrap_or(Value::Null);
    v["anchor"] = json!(key_str(r.anchor));
    v["lookouts_at"] = json!(p.lookouts.iter().map(|l| v2(l.0)).collect::<Vec<_>>());
    v["cabins_at"] = json!(p.cabins.iter().map(|l| v2(l.0)).collect::<Vec<_>>());
    v["car_park"] = json!(p.car_park.map(|c| v2(c.0)));
    v
}

pub fn campground_json(w: &World, b: nd_sim::BuildingId) -> Value {
    let Some(r) = w.campground_report(b) else { return Value::Null };
    let mut v = serde_json::to_value(&r).unwrap_or(Value::Null);
    v["building"] = json!(key_str(b));
    v["name"] = json!(w.buildings.get(b).map(|x| x.name.clone()));
    v["pos"] = json!(w.buildings.get(b).and_then(|x| w.lots.get(x.lot)).map(|l| v2(l.center)));
    v
}

pub(super) fn wild(_cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let w = &ctx.sim.world;
    let fires: Vec<Value> = w
        .wild
        .fires
        .iter()
        .map(|f| json!({ "id": f.id, "origin": v2(f.origin), "burning_cells": f.burning.len(), "burnt_cells": f.burnt, "incident": f.incident, "out": f.out, "started_tick": f.started, "from": f.ground.map(key_str) }))
        .collect();
    let burnt = w.vegetation.cells().filter(|(_, l)| l.kind == nd_sim::vegetation::TreeLoss::Burnt).count();
    Ok(json!({
        "fire_risk": round(w.wild.risk),
        "campfire_ban": w.wild.ban,
        "ban_days": w.wild.stats.ban_days,
        "fires": fires,
        "fires_total": w.wild.fires_total,
        "burnt_cells": burnt,
        "burnt_m2": burnt as f32 * nd_sim::vegetation::LOSS_CELL * nd_sim::vegetation::LOSS_CELL,
        "national_parks": w.wild.parks.keys().map(|a| park_json(w, *a)).collect::<Vec<_>>(),
        "campgrounds": w.wild.campgrounds.keys().map(|b| campground_json(w, *b)).collect::<Vec<_>>(),
        "camp_nights_total": w.wild.stats.camp_nights_total,
        "local_camping_trips_total": w.wild.stats.local_trips_total,
    }))
}

pub(super) fn wild_fire(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let at = super::view::opt_vec2(cmd, "at")?.ok_or("wild_fire needs at: [x, y]")?;
    let w = &mut ctx.sim.world;
    let from = w.wild.campgrounds.keys().copied().min_by(|a, b| {
        let d = |x: &nd_sim::BuildingId| w.buildings.get(*x).and_then(|b| w.lots.get(b.lot)).map_or(f32::MAX, |l| l.center.distance(at));
        d(a).total_cmp(&d(b))
    });
    let from = from.ok_or("a brush fire starts from a campground's campfire: there is no campground")?;
    // A dry, windy night for it, if asked (dev).
    if let Some(r) = cmd.get("risk").and_then(|v| v.as_f64()) {
        w.wild.risk = (r as f32).clamp(0.0, 1.0);
        w.weather.wind = w.weather.wind.max(0.8);
    }
    let id = w.start_wildfire(at, from).ok_or("nothing to burn there")?;
    Ok(json!({ "incident": id, "at": v2(at), "from": key_str(from) }))
}
