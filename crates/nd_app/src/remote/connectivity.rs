//! [pt-walk] `connectivity`: the stranded areas (parts of the city cut off
//! from the main pedestrian grid or road network), the trips that found no
//! route, the alerts raised for them, and (with `segments: true`) every
//! street and path with whether it is on the main networks: the hook for a
//! connectivity map layer.

use super::ctx::Ctx;
use super::view::{key_str, round, v2};
use nd_sim::world::connectivity::{AlertKind, Net};
use serde_json::{json, Value};

fn net_key(n: Net) -> &'static str {
    match n {
        Net::Walk => "walk",
        Net::Road => "road",
    }
}

pub(super) fn connectivity(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let w = &ctx.sim.world;
    let k = &w.connectivity;
    let areas: Vec<Value> = w
        .stranded_areas()
        .iter()
        .map(|a| {
            json!({
                "net": net_key(a.net), "center": v2(a.center), "lo": v2(a.lo), "hi": v2(a.hi),
                "lots": a.lots.iter().map(|l| key_str(*l)).collect::<Vec<_>>(),
                "buildings": a.buildings.iter().map(|b| json!({ "id": key_str(*b), "name": w.buildings.get(*b).map(|b| b.name.clone()) })).collect::<Vec<_>>(),
                "residents": a.residents, "workers": a.workers, "here_now": a.here_now, "text": a.describe(w),
            })
        })
        .collect();
    let alerts: Vec<Value> = k
        .alerts
        .iter()
        .map(|a| {
            let kind = match a.kind {
                AlertKind::NoRoute => "no_route".to_string(),
                AlertKind::Stranded(n) => format!("stranded_{}", net_key(n)),
                AlertKind::SiteBlocked => "site_unreachable".to_string(),
            };
            json!({ "seq": a.seq, "tick": a.tick, "kind": kind, "pos": v2(a.pos), "building": a.building.map(key_str), "count": a.count, "text": a.text })
        })
        .collect();
    let failed: Vec<Value> = k.failed.iter().rev().map(|f| json!({ "tick": f.tick, "citizen": key_str(f.citizen), "from": v2(f.from), "target": key_str(f.target), "target_name": w.buildings.get(f.target).map(|b| b.name.clone()), "why": f.why })).collect();
    let mut out = json!({
        "islands": islands_json(w),
        "walk_main": k.walk_main, "drive_main": k.drive_main,
        "walk_components": w.walk.comp.iter().collect::<std::collections::BTreeSet<_>>().len(),
        "stranded": areas, "alerts": alerts, "failed_trips": failed,
        "failed_today": k.failed_today.iter().map(|(b, n)| json!({ "building": key_str(*b), "name": w.buildings.get(*b).map(|b| b.name.clone()), "count": n })).collect::<Vec<_>>(),
    });
    if cmd.get("segments").and_then(Value::as_bool).unwrap_or(false) {
        let segs: Vec<Value> = w
            .connectivity_segments()
            .into_iter()
            .filter(|(_, l)| l.walk == Some(false) || l.road == Some(false) || cmd.get("all").and_then(Value::as_bool).unwrap_or(false))
            .map(|(id, l)| {
                let (a, b) = w.roads.segment_points(id);
                json!({ "segment": id.0, "a": [round(a.x), round(a.y)], "b": [round(b.x), round(b.y)], "walk": l.walk, "road": l.road })
            })
            .collect();
        out["segments"] = json!(segs);
    }
    Ok(out)
}

/// [ferry-islands] Every island (a walk network off the main one that
/// ferries join to it), with its crossing, people, services and freight.
pub(super) fn islands_json(w: &nd_sim::World) -> Vec<Value> {
    let name = |b: nd_sim::BuildingId| w.buildings.get(b).map(|x| x.name.clone());
    w.islands()
        .into_iter()
        .map(|i| {
            json!({
                "name": i.name, "center": v2(i.center), "car_ferry": i.car_ferry,
                "terminals": i.terminals.iter().map(|b| json!({ "id": key_str(*b), "name": name(*b) })).collect::<Vec<_>>(),
                "mainland": i.mainland.iter().map(|b| json!({ "id": key_str(*b), "name": name(*b) })).collect::<Vec<_>>(),
                "buildings": i.buildings, "residents": i.residents, "workers": i.workers,
                "sail_minutes": round(i.sail_minutes), "wait_minutes_now": i.wait_minutes.map(round),
                "police": i.police, "fire": i.fire, "health": i.health, "loads_waiting": i.loads_waiting,
                // [r18-eboats] The quickest help of each kind, and the way.
                "emergency_reach": w.boats.island_cover.iter().find(|c| c.center.distance(i.center) < 1.0).map(|c| {
                    let one = |k: usize| c.best[k].map_or(Value::Null, |(m, via)| json!({ "minutes": round(m), "via": via.key() }));
                    json!({ "fire": one(0), "police": one(1), "ambulance": one(2), "quick": c.slow().is_empty(), "text": c.text() })
                }),
            })
        })
        .collect()
}

/// [ferry-islands] `islands`: the islands and the day's ferry figures for them.
pub(super) fn islands(_cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let w = &ctx.sim.world;
    let s = &w.ports.stats;
    let waiting = w.citizens.values().filter(|c| matches!(c.activity, nd_sim::Activity::Waiting { .. }) && matches!(c.transit.map(|t| t.leg), Some(nd_sim::transit::TransitLeg::Ferry { .. }))).count();
    let aboard = w.citizens.values().filter(|c| matches!(c.activity, nd_sim::Activity::OnFerry { .. })).count();
    Ok(json!({
        "islands": islands_json(w),
        "crossings": w.ports.links.iter().map(|l| json!({ "a": key_str(l.a), "a_name": w.buildings.get(l.a).map(|b| b.name.clone()), "b": key_str(l.b), "b_name": w.buildings.get(l.b).map(|b| b.name.clone()), "metres": round(l.metres), "car_ferry": l.cars })).collect::<Vec<_>>(),
        "today": {
            "residents_carried": s.own_trips_today, "ferry_riders": s.ferry_riders_today, "loads_ferried": s.loads_ferried_today, "lorries_ferried": s.lorries_ferried_today, "missed_last_boat": s.missed_last_boat_today, "moved_to_mainland": s.islanders_moved_off_today, "island_jobs_given_up": s.island_jobs_quit_today,
            // [r18-ferries] The car ferries' real traffic, extra sailings and changes of boat.
            "cars_ferried": s.cars_ferried_today, "resident_cars_ferried": s.resident_cars_ferried_today, "units_ferried": s.units_ferried_today, "lanes_peak": s.car_queue_peak_today,
            "car_wait_mean_min": if s.resident_cars_ferried_today + s.units_ferried_today > 0 { Some(round(s.car_wait_min_today as f32 / (s.resident_cars_ferried_today + s.units_ferried_today) as f32)) } else { None },
            "extra_sailings": s.extra_sailings_today, "extra_sailing_cost": round(s.extra_sailing_cost_today), "changed_boats": s.changes_today,
        },
        "now": {
            "on_the_piers": waiting, "aboard": aboard, "loads_at_piers": w.ports.ferry_freight.len(),
            "cars_in_lanes": w.ports.car_queue.iter().filter(|q| !q.aboard && !q.is_unit()).count(), "units_in_lanes": w.ports.car_queue.iter().filter(|q| !q.aboard && q.is_unit()).count(),
            "vehicles_on_decks": w.ports.car_queue.iter().filter(|q| q.aboard).count(), "units_to_ramps": w.ports.ramp_units.len(),
        },
    }))
}

/// [walk-networks] `walk_networks`: the walk graph's separate networks, the
/// main one first, with the colours the "Walk networks" map layer draws
/// them in (`overlay {layer: "walk_networks"}` shows it).
pub(super) fn walk_networks(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let w = &ctx.sim.world;
    let nets = &w.walk_networks;
    let limit = cmd.get("buildings").and_then(Value::as_u64).unwrap_or(8) as usize;
    let hex = |c: [f32; 3]| {
        // Linear to sRGB for a hex the eye would match.
        let to = |x: f32| (if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", to(c[0]), to(c[1]), to(c[2]))
    };
    let list: Vec<Value> = nets
        .list
        .iter()
        .enumerate()
        .map(|(k, n)| {
            json!({
                "id": n.id, "main": k == 0, "island": w.connectivity.islands.iter().any(|i| i.comp == n.comp), "name": n.name, "color": hex(n.color()), "color_linear": n.color().map(round),
                "nodes": n.nodes, "edges": n.edges, "underground_edges": n.underground,
                "buildings": n.buildings.len(), "residents": n.residents, "workers": n.workers,
                "lo": v2(n.lo), "hi": v2(n.hi), "center": v2((n.lo + n.hi) * 0.5),
                "some_buildings": n.buildings.iter().take(limit).map(|b| json!({ "id": key_str(*b), "name": w.buildings.get(*b).map(|x| x.name.clone()) })).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({ "layer": "walk_networks", "count": list.len(), "walk_version": nets.version, "networks": list }))
}
