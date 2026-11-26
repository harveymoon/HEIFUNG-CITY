//! [r18-water] The residents' private boats for the remote API: `boats`
//! (the summary and every boat) and `inspect {boat}`.

use nd_sim::boats::{BoatId, Leg, Mooring};
use nd_sim::World;
use serde_json::{json, Value};

use super::view::{key_str, opt_bool, opt_u64};

fn hhmm(tick: u64) -> Value {
    super::view::tick_time(tick)
}

/// One boat: what, whose, where kept, what it is doing, its trip, speed in
/// knots and heading.
pub fn boat_json(w: &World, id: BoatId, f: f32) -> Option<Value> {
    let b = w.boats.boats.get(id)?;
    let (p, _) = b.pose(f);
    let (kn, deg, point) = crate::boat_select::speed_heading(w, id, f);
    let trip = b.trip.as_ref().map(|t| {
        json!({
            "purpose": t.purpose.key(), "purpose_label": t.purpose.label(), "to": t.to, "place": t.place.map(key_str),
            "leg": match t.leg { Leg::Out => "out", Leg::Stay => "there", Leg::Back => "back" },
            "started": hhmm(t.started), "turns_home_by": hhmm(t.turn_by), "length_m": t.length().round(), "along_m": t.s.round(), "stay_min_left": t.stay,
            "end": t.path.last().map(|e| [e.x.round(), e.y.round()]),
        })
    });
    Some(json!({
        "id": key_str(id), "name": b.name, "kind": b.kind.key(), "kind_label": b.kind.label(), "length_m": b.kind.size().0,
        "title": crate::boat_select::title(w, id), "doing": crate::boat_select::doing(w, id),
        "owner": { "household": key_str(b.owner), "name": crate::boat_select::owner_name(w, id), "members": w.households.get(b.owner).map_or(0, |h| h.members.len()) },
        "kept": { "at": key_str(b.dock), "name": w.buildings.get(b.dock).map(|x| x.name.clone()), "mooring": match b.mooring { Mooring::Marina => "marina", Mooring::Home => "home_dock" }, "berth": b.slot + 1, "text": crate::boat_select::home_berth(w, id) },
        "at": [p.x.round(), p.y.round()], "speed_knots": (kn * 10.0).round() / 10.0, "heading_deg": deg.round(), "heading": point,
        "out": b.trip.is_some(), "trip": trip, "trips_total": b.trips,
    }))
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
    for k in nd_sim::boats::BoatKind::ALL {
        by_kind.insert(k.key().to_string(), json!(w.boats.boats.values().filter(|b| b.kind == k).count()));
    }
    let homes = w.boats.boats.values().filter(|b| b.mooring == Mooring::Home).count();
    let rows: Vec<Value> = if list { w.boats.boats.keys().filter(|id| !only_out || w.boats.boats[*id].trip.is_some()).take(limit).filter_map(|id| boat_json(w, id, f)).collect() } else { Vec::new() };
    Ok(json!({
        "boats": w.boats.boats.len(), "at_marinas": w.boats.boats.len() - homes, "at_home_docks": homes, "by_kind": by_kind,
        "out_now": w.boats.out(), "most_out_today": w.boats.most_out_today, "trips_today": w.boats.trips_today, "trips_yesterday": w.boats.trips_yesterday,
        "chance_per_round_now": (w.boat_outing_chance() * 10000.0).round() / 10000.0, "places": w.boats.spots.iter().map(|s| json!({ "purpose": s.purpose.key(), "name": s.name, "at": [s.at.x.round(), s.at.y.round()] })).collect::<Vec<_>>(),
        "list": rows,
    }))
}
