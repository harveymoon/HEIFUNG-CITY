//! Dev and testing levers: money, contamination, murals, a walk, the sky,
//! and laying the roads again.

use serde_json::{json, Value};

use super::ctx::Ctx;
use super::view::*;

/// Dev: money for trying things out.
pub(super) fn grant(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let amount = opt_f32(cmd, "amount")?.unwrap_or(100_000.0);
    // [ledger] From outside, booked as a grant.
    ctx.sim.world.grant_treasury(amount);
    Ok(json!({ "treasury": round(ctx.sim.world.economy.treasury) }))
}

/// [r5-hillside] Testing: build on every empty zoned lot round a point
/// now, each finished at once.
pub(super) fn build_now(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let p = req_point(cmd)?;
    let r = opt_f32(cmd, "radius")?.unwrap_or(60.0).clamp(0.0, 500.0);
    let w = &mut ctx.sim.world;
    let mut lots: Vec<nd_sim::LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && l.center.distance(p) <= r).map(|(id, _)| id).collect();
    lots.sort();
    let mut built = 0;
    for lot in lots {
        w.build_on(lot);
        if let Some(b) = w.lots.get(lot).and_then(|l| l.building) {
            if w.buildings.get(b).is_some_and(|x| x.construction.is_some()) {
                w.finish_construction(b);
            }
            built += 1;
        }
    }
    Ok(json!({ "built": built }))
}

/// [r19-civic] Open one of the city's own buildings under construction now,
/// for its rush price.
pub(super) fn rush_site(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let bid: nd_sim::BuildingId = key_from(field(cmd, "building").ok_or("missing building")?)?;
    let paid = ctx.sim.world.rush_civic_site(bid)?;
    Ok(json!({ "paid": round(paid), "treasury": round(ctx.sim.world.economy.treasury) }))
}

/// [r19-civic] Testing: every city building under construction opens now.
pub(super) fn open_city_sites(_cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let n = ctx.sim.world.civic_sites().len();
    ctx.sim.world.open_civic_sites();
    Ok(json!({ "opened": n }))
}

/// [dirty-industry] Testing: pour contamination onto the ground.
pub(super) fn contaminate(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let p = req_point(cmd)?;
    let r = opt_f32(cmd, "radius")?.unwrap_or(60.0).clamp(0.0, 400.0);
    let a = opt_f32(cmd, "amount")?.unwrap_or(0.6).clamp(0.0, 1.0);
    ctx.sim.world.contamination.add(p, r, a);
    Ok(json!({ "ok": true, "at": [p.x, p.y], "contamination": round(ctx.sim.world.contamination.at(p)) }))
}

/// [social] Testing: a street-art crew's mural on a building now.
pub(super) fn paint_mural(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let bid: nd_sim::BuildingId = key_from(field(cmd, "building").ok_or("missing building")?)?;
    let w: &mut nd_sim::World = &mut ctx.sim.world;
    let b = w.buildings.get(bid).ok_or("no such building")?;
    let lot = b.lot;
    let l = w.lots.get(lot).ok_or("no lot")?;
    let along = (l.front_edge[1] - l.front_edge[0]).normalize_or_zero();
    let mid = (l.front_edge[0] + l.front_edge[1]) * 0.5;
    let inward = (l.center - mid).normalize_or_zero();
    let group = match opt_u64(cmd, "group")? {
        Some(g) => g as u32,
        None => w.social.groups.iter().find(|g| g.kind == nd_sim::social::GroupKind::StreetArt).map_or(0, |g| g.id),
    };
    let quality = opt_f32(cmd, "quality")?.unwrap_or(0.6).clamp(-1.0, 1.0);
    let seed = opt_u64(cmd, "seed")?.unwrap_or((l.center.x * 31.0 + l.center.y * 17.0).abs() as u64 ^ 0x5EED);
    w.social.murals.retain(|m| m.lot != lot);
    w.social.murals.push(nd_sim::social::Mural { group, lot, building: Some(bid), seed, day: w.clock.day(), quality, pos: mid + inward * 0.9, along, facing: -inward, width: 6.0, height: 3.4 });
    Ok(json!({ "ok": true, "group": group, "at": [mid.x, mid.y], "facing": [-inward.x, -inward.y] }))
}

/// Dev: send a citizen out on foot (to try crossings and footbridges).
pub(super) fn walk_to(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let id = key_from(field(cmd, "citizen").ok_or("missing field \"citizen\": id")?)?;
    let to = opt_vec2(cmd, "to")?.ok_or("missing field \"to\": [x, y]")?;
    let from = opt_vec2(cmd, "from")?;
    let n = ctx.sim.world.dev_walk(id, from, to)?;
    Ok(json!({ "citizen": key_str(id), "route_points": n }))
}

/// [climate] Dev: set the sky, to see rain, snow or sun on demand.
pub(super) fn set_weather(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let w = &mut ctx.sim.world;
    if let Some(c) = opt_f32(cmd, "cloud")? {
        w.weather.cloud = c.clamp(0.0, 1.0);
    }
    if let Some(v) = opt_f32(cmd, "wind")? {
        w.weather.wind = v.clamp(0.05, 1.0);
    }
    if let Some(t) = opt_f32(cmd, "temp_c")? {
        w.weather.temp_c = t.clamp(-50.0, 55.0);
    }
    // [r14-photofix] The spell, by name; a sky cleared by hand ends a storm
    // (it pulled the clouds back in within hours, and the reply said
    // "storm" under a clear sky: photo report 2026-11-22, finding 5).
    use nd_sim::weather::Spell;
    match cmd.get("spell").and_then(Value::as_str) {
        Some(name) => {
            let spell = match name.to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
                "normal" | "none" => Spell::Normal,
                "storm" => Spell::Storm,
                "heat_wave" | "heatwave" => Spell::HeatWave,
                "cold_snap" | "coldsnap" => Spell::ColdSnap,
                other => return Err(format!("unknown spell \"{other}\": normal, storm, heat_wave or cold_snap")),
            };
            w.weather.spell = spell;
            w.weather.spell_hours = if spell == Spell::Normal { 0 } else { w.weather.spell_hours.max(12) };
        }
        None if w.weather.spell == Spell::Storm && w.weather.cloud <= 0.45 => {
            w.weather.spell = Spell::Normal;
            w.weather.spell_hours = 0;
        }
        None => {}
    }
    // [r22-sky] The drawn fog layer, forced for a look (render only).
    if let Some(name) = cmd.get("fog").and_then(Value::as_str) {
        ctx.lighting.fog_override = crate::render::clouds::fog_preset(&name.to_ascii_lowercase()).ok_or_else(|| format!("unknown fog \"{name}\": auto, none, mist or fog"))?;
    }
    let w = &ctx.sim.world;
    Ok(json!({ "fog": crate::render::clouds::fog_shown(w, &ctx.lighting).map(|f| json!({ "visibility_m": f.visibility_m.round(), "depth_m": round(f.depth_m) })), "cloud": round(w.weather.cloud), "wind": round(w.weather.wind), "temp_c": round(w.weather.temp_c), "spell": format!("{:?}", w.weather.spell).to_lowercase(), "label": w.weather.label(), "climate": w.landscape.params.climate.key(), "weather_climate": w.weather.climate.key(), "precipitation": crate::render::climate::precip_now(w).map(|(k, i)| json!({ "kind": k, "intensity": round(i) })) }))
}

/// [interchange] Dev: lay the roads again from the plan (as an implement
/// does) with the current rules, nothing in the plan changed.
pub(super) fn rebuild_roads(_: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let w = &mut ctx.sim.world;
    let before = w.roads.alive_segments().count();
    w.rebuild_from_plan();
    Ok(json!({ "segments_before": before, "segments": w.roads.alive_segments().count(), "roads_version": w.roads.version }))
}
