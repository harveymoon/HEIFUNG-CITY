//! [ferry-routes] Ferry routes and ships for the remote API: a dock's
//! routes in `inspect {building}`, and `inspect {ship}`.

use nd_sim::ports::ShipId;
use nd_sim::world::ferry_routes::{LineEnd, LineKind, Sailing};
use nd_sim::{BuildingId, World};
use serde_json::{json, Value};

use super::view::{field, key_from, key_str, opt_str, tick_time as clock};
use nd_sim::livery::Livery;

fn hex(c: bevy_egui::egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// A dock's routes for `inspect {building}` (null for anything else).
pub fn routes_json(w: &World, b: BuildingId) -> Value {
    if !crate::ferry_select::is_route_dock(w, b) {
        return Value::Null;
    }
    let (_, net) = crate::ferry_select::net(w);
    let rows: Vec<Value> = w
        .line_infos(&net, b)
        .into_iter()
        .map(|i| {
            let l = &net.lines[i.line];
            let end = match i.end {
                LineEnd::Terminal(t) => json!({ "kind": "terminal", "building": key_str(t) }),
                LineEnd::Town(k) => json!({ "kind": "town_off_map", "index": k, "edge": w.ferry_towns(l.from).get(k as usize).map(|t| w.landscape.edge_label(t.edge)) }),
                LineEnd::Elsewhere => json!({ "kind": "open_sea" }),
            };
            json!({
                "kind": match i.kind { LineKind::Ferry => "ferry", LineKind::Freight => "freight" },
                "to": i.end_name, "end": end, "end_at": [i.end_at.x.round(), i.end_at.y.round()],
                "running": i.running, "colour": hex(crate::ferry_select::line_color32(l)),
                "ships": i.ships.iter().map(|s| json!({ "id": key_str(*s), "doing": crate::ferry_select::ship_doing(w, *s), "passengers": w.ports.ships.get(*s).map_or(0, |x| x.passengers) })).collect::<Vec<_>>(),
                "headway_min": i.headway, "next_departure": i.next_departure.map(clock),
                // [r18-ferries] Why the next boat goes then, and who waits for it here.
                "next_why": match i.next_why { Sailing::Turn => "turn", Sailing::Called => "called", Sailing::Extra => "extra", Sailing::Emergency => "emergency" },
                "waiting": i.waiting, "cars_waiting": i.cars_waiting,
                "passengers_today": i.passengers_today, "length_m": i.length.round(),
            })
        })
        .collect();
    Value::Array(rows)
}

/// [r46-boats] How a dock's boats are built: the look they wear, what its
/// district gives them, and what was picked (null: like the district). Null
/// for a dock without boats of its own.
pub fn boats_json(w: &World, b: BuildingId) -> Value {
    let Some(p) = w.ports.port_of(b).filter(|p| p.kind.is_ferry() || p.kind.is_fishing()) else { return Value::Null };
    json!({ "look": w.dock_livery(b).key(), "district": w.districts.livery_at(p.center).key(), "picked": p.livery.map(Livery::key) })
}

/// [r46-boats] `dock_boats {building, look?}`: the look of a dock's boats,
/// and its pick.
pub(super) fn dock_boats(cmd: &Value, ctx: &mut super::ctx::Ctx) -> Result<Value, String> {
    let id: BuildingId = key_from(field(cmd, "building").ok_or("dock_boats needs building: the terminal's or fishing port's id")?)?;
    let w = &mut ctx.sim.world;
    if let Some(look) = opt_str(cmd, "look")? {
        let pick = match look {
            "district" => None,
            l => Some(Livery::parse(l).ok_or_else(|| format!("no look '{l}': district, {}", Livery::ALL.map(Livery::key).join(", ")))?),
        };
        w.set_dock_livery(id, pick)?;
    }
    match boats_json(w, id) {
        Value::Null => Err("not a ferry terminal or fishing port".to_string()),
        v => Ok(json!({ "building": key_str(id), "boats": v, "looks": Livery::ALL.map(Livery::key) })),
    }
}

/// `inspect {ship}`: what it is, what it is doing, its route.
pub fn ship_json(w: &World, id: ShipId) -> Option<Value> {
    let s = w.ports.ships.get(id)?;
    let (_, net) = crate::ferry_select::net(w);
    let line = net.of_ship(s).map(|i| {
        let l = &net.lines[i];
        json!({ "from": w.buildings.get(l.from).map(|b| b.name.clone()), "to": w.line_end_name(l.from, l.to), "colour": hex(crate::ferry_select::line_color32(l)) })
    });
    let p = s.drawn(1.0).0;
    Some(json!({
        "id": key_str(id), "kind": format!("{:?}", s.kind).to_lowercase(), "title": crate::ferry_select::ship_title(w, id), "doing": crate::ferry_select::ship_doing(w, id),
        "at": [p.x.round(), p.y.round()], "passengers": s.passengers, "cargo": s.cargo.len(), "home": key_str(s.port),
        "route": line, "look": s.kind.is_ferry().then(|| w.ship_livery(s).key()),
    }))
}

/// [ferries] (D6) `ferry_estimate {at: [x, y], kind?: ferry_terminal|ferry_terminal_large}`:
/// what a terminal there would carry before it is built.
pub(super) fn estimate(cmd: &Value, ctx: &mut super::ctx::Ctx) -> Result<Value, String> {
    let at = super::view::opt_vec2(cmd, "at")?.ok_or("ferry_estimate needs at: [x, y]")?;
    let kind = match super::view::opt_str(cmd, "kind")?.unwrap_or("ferry_terminal") {
        "ferry_terminal_large" | "large_ferry" | "car_ferry" | "ferry_port" => nd_sim::PortKind::FerryTerminalLarge,
        _ => nd_sim::PortKind::FerryTerminal,
    };
    let w = &ctx.sim.world;
    Ok(match w.ferry_estimate(kind, at) {
        Some(e) => json!({ "ok": true, "kind": kind.label(), "residents_near": e.near, "towns_off_map": e.towns, "terminals_linked": e.terminals, "sailings_a_day": e.sailings, "riders_a_day": e.riders, "cars_a_day": e.cars, "fares_a_day": super::view::round(e.fares), "upkeep_a_day": super::view::round(e.upkeep), "text": e.text() }),
        None => json!({ "ok": false, "reason": w.plan_port(kind, at).err().unwrap_or_else(|| "not a ferry terminal".to_string()) }),
    })
}
