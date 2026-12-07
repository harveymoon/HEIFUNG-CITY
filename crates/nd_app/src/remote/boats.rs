//! [r18-water] The residents' private boats for the remote API: `boats`
//! (the summary and every boat) and `inspect {boat}`.

use nd_sim::boats::{BoatId, Leg, Mooring};
use nd_sim::World;
use serde_json::{json, Value};

use super::view::{key_str, opt_bool, opt_u64, tick_time as hhmm};

/// One boat: what, whose, where kept, what it is doing, its trip, speed in
/// knots and heading.
pub fn boat_json(w: &World, id: BoatId, f: f32) -> Option<Value> {
    let b = w.boats.boats.get(id)?;
    let (p, _) = b.drawn(f);
    let (kn, deg, point) = crate::boat_select::speed_heading(w, id, f);
    let trip = b.trip.as_ref().map(|t| {
        json!({
            "purpose": t.purpose.key(), "purpose_label": t.purpose.label(), "to": t.to, "place": t.place.map(key_str),
            "leg": match t.leg { Leg::Out => "out", Leg::Stay => "there", Leg::Back => "back" },
            "started": hhmm(t.started), "turns_home_by": (t.turn_by != u64::MAX).then(|| hhmm(t.turn_by)), "length_m": t.length().round(), "along_m": t.s.round(), "stay_min_left": t.stay,
            "end": t.path.last().map(|e| [e.x.round(), e.y.round()]),
        })
    });
    Some(json!({
        "id": key_str(id), "name": b.name, "kind": b.kind.key(), "kind_label": b.kind.label(), "length_m": b.kind.size().0,
        "title": crate::boat_select::title(w, id), "doing": crate::boat_select::doing(w, id),
        "owner": { "household": key_str(b.owner), "name": crate::boat_select::owner_name(w, id), "members": w.households.get(b.owner).map_or(0, |h| h.members.len()) },
        "kept": { "at": key_str(b.dock), "name": w.buildings.get(b.dock).map(|x| x.name.clone()), "mooring": match b.mooring { Mooring::Marina => "marina", Mooring::Home => "home_dock", Mooring::Station => "station", Mooring::Works => "works_barge" }, "berth": b.slot.saturating_add(1), "text": crate::boat_select::home_berth(w, id) },
        "at": [p.x.round(), p.y.round()], "speed_knots": (kn * 10.0).round() / 10.0, "heading_deg": deg.round(), "heading": point,
        "out": b.trip.is_some(), "trip": trip, "trips_total": b.trips,
        // [r31-people] (PT31-28) Who is aboard, and an owner on the way to take it out.
        "aboard": b.aboard.iter().filter_map(|c| w.citizens.get(*c).map(|x| json!({ "citizen": key_str(*c), "name": x.name }))).collect::<Vec<_>>(),
        "boarding": b.boarding.and_then(|(c, _)| w.citizens.get(c).map(|x| json!({ "citizen": key_str(c), "name": x.name }))),
        "emergency": b.kind.is_emergency(), "duty": duty_json(w, id),
    }))
}

/// [r18-eboats] An emergency boat's call: the unit, the call, the ETA, the
/// landing and what the road would have taken.
pub fn duty_json(w: &World, id: BoatId) -> Value {
    let Some(b) = w.boats.boats.get(id) else { return Value::Null };
    if b.mooring != Mooring::Station {
        return Value::Null;
    }
    let unit = format!("{} 1, {}", b.kind.call_sign(), w.buildings.get(b.dock).map_or(String::new(), |x| x.name.clone()));
    let Some(d) = &b.duty else {
        return json!({ "unit": unit, "station": key_str(b.dock), "ready": b.trip.is_none() && w.crewed_units(b.dock) > 0, "call": Value::Null });
    };
    let l = &d.landing;
    json!({
        "unit": unit, "station": key_str(b.dock), "ready": false,
        "call": { "incident": d.incident, "what": crate::boat_select::duty_call(w, id), "support": d.support },
        "phase": d.phase.key(), "sent": hhmm(d.sent), "eta": hhmm(d.eta), "eta_text": crate::boat_select::duty_eta(w, id),
        "landing": { "kind": l.kind.key(), "name": l.name, "at": [l.at.x.round(), l.at.y.round()], "shore": [l.shore.x.round(), l.shore.y.round()], "ashore_m": l.ashore.round(), "building": l.building.map(key_str) },
        "road_minutes": d.road_minutes.map(|m| m.round()), "road_way": d.road_way, "patient": d.patient.map(key_str),
    })
}

/// `boats {list?, out?, limit?}`: the town's private boats: how many, of
/// what kind, out now, today's trips, the chance one sets out this round;
/// with `list` (default true) every boat (`out: true` only those out).
pub(super) fn command(cmd: &Value, ctx: &mut super::ctx::Ctx) -> Result<Value, String> {
    let w = &ctx.sim.world;
    let f = ctx.sim.frac();
    let list = opt_bool(cmd, "list")?.unwrap_or(true);
    let only_out = opt_bool(cmd, "out")?.unwrap_or(false);
    let limit = opt_u64(cmd, "limit")?.unwrap_or(500) as usize;
    let mut by_kind = serde_json::Map::new();
    for k in nd_sim::boats::BoatKind::ALL.into_iter().chain(nd_sim::boats::BoatKind::EMERGENCY).chain([nd_sim::boats::BoatKind::WorksBarge]) {
        by_kind.insert(k.key().to_string(), json!(w.boats.boats.values().filter(|b| b.kind == k).count()));
    }
    let homes = w.boats.boats.values().filter(|b| b.mooring == Mooring::Home).count();
    let stations = w.boats.boats.values().filter(|b| b.mooring == Mooring::Station).count();
    let barges = w.boats.boats.values().filter(|b| b.mooring == Mooring::Works).count();
    let st = &w.services.stats;
    let rows: Vec<Value> = if list { w.boats.boats.keys().filter(|id| !only_out || w.boats.boats[*id].trip.is_some()).take(limit).filter_map(|id| boat_json(w, id, f)).collect() } else { Vec::new() };
    Ok(json!({
        "boats": w.boats.boats.len(), "at_marinas": w.boats.boats.len() - homes - stations - barges, "at_home_docks": homes, "at_stations": stations, "by_kind": by_kind,
        "emergency": {
            "boats": stations, "on_calls_now": w.boats.boats.values().filter(|b| b.duty.is_some()).count(), "calls_today": st.boat_calls_today, "fire_support_today": st.fireboat_support_today,
            "boat_fires_today": st.boat_fires_today, "boats_burned_total": st.boats_burned_total,
            "answered_today_by": nd_sim::services::Via::ALL.iter().map(|v| (v.key().to_string(), json!(st.by_via_today[*v as usize]))).collect::<serde_json::Map<_, _>>(),
            "answered_yesterday_by": nd_sim::services::Via::ALL.iter().map(|v| (v.key().to_string(), json!(st.by_via_yesterday[*v as usize]))).collect::<serde_json::Map<_, _>>(),
        },
        // [r22-islands] works barges to sites no road reaches
        "works_barges": { "out_now": barges, "runs_today": w.boats.barges.runs_today, "runs_yesterday": w.boats.barges.runs_yesterday, "runs_total": w.boats.barges.runs_total, "loads_today": w.boats.barges.loads_today, "loads_total": w.boats.barges.loads_total, "hire_today": w.boats.barges.hire_today.round(), "hire_total": w.boats.barges.hire_total.round() },
        "out_now": w.boats.out(), "most_out_today": w.boats.most_out_today, "trips_today": w.boats.trips_today, "trips_yesterday": w.boats.trips_yesterday,
        "chance_per_round_now": (w.boat_outing_chance() * 10000.0).round() / 10000.0, "places": w.boats.spots.iter().map(|s| json!({ "purpose": s.purpose.key(), "name": s.name, "at": [s.at.x.round(), s.at.y.round()] })).collect::<Vec<_>>(),
        "list": rows,
    }))
}
