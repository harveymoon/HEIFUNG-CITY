//! [r34-offroad] Gravel roads and dirt tracks: `tracks` (every one, its
//! surface, length, limit and the cost to pave it), `add_track` (lay one
//! now), `pave` (pave one into a street); and the military base.

use nd_sim::roads::WaySurface;
use nd_sim::GestureId;
use serde_json::{json, Value};

use super::ctx::Ctx;
use super::view::*;

/// `tracks`: every gravel road and dirt track of the city.
pub(super) fn tracks(_cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let w = &ctx.sim.world;
    let list: Vec<Value> = w.track_reports().into_iter().map(|r| serde_json::to_value(r).unwrap_or(Value::Null)).collect();
    Ok(json!({
        "tracks": list,
        "muddy": w.tracks_muddy(),
        "rules": {
            "gravel_limit_kmh": limit_kmh(WaySurface::Gravel), "dirt_limit_kmh": limit_kmh(WaySurface::Dirt),
            "who": format!("off-road vehicles only ({}); other vehicles only to or from a place on one, weighed x4", who_drives_tracks()),
            "zoning": format!("parcels fronting only tracks: {}; never in an upmarket district ({})", track_uses(), upmarket_districts()),
            "land": format!("land value -{:.2} within {:.0} m; lots capped at {:.2} (Low tier)", nd_sim::world::tracks::TRACK_VALUE_HIT, nd_sim::world::tracks::TRACK_VALUE_REACH, nd_sim::world::tracks::TRACK_LOT_CAP),
            "pave_cost_per_m_lane": nd_sim::roads::PAVE_COST_PER_M_LANE,
        }
    }))
}

/// `add_track {points: [[x,y],...], surface: gravel|dirt}`: a track laid now.
pub(super) fn add_track(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let surface = WaySurface::parse(opt_str(cmd, "surface")?.unwrap_or("gravel")).filter(|s| s.is_track()).ok_or("surface: gravel or dirt")?;
    let (pts, _) = req_points_levels(cmd, "points")?;
    if pts.len() < 2 {
        return Err("points: at least two".into());
    }
    let w = &mut ctx.sim.world;
    let id = w.add_track(&pts, surface);
    let pieces = w.roads.alive_segments().filter(|(_, s)| s.way == Some(id.0)).count();
    Ok(json!({ "way": id.0, "surface": surface.key(), "pieces": pieces, "pave_cost": round(w.pave_cost(id)) }))
}

/// `pave {at: [x,y]} | {way}`: pave the gravel road or dirt track there.
pub(super) fn pave(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let w = &mut ctx.sim.world;
    let way = match (opt_u64(cmd, "way")?, opt_vec2(cmd, "at")?) {
        (Some(g), _) => GestureId(g),
        (None, Some(p)) => w.track_way_at(p).map(|t| t.0).ok_or("no street within 12 m of that point")?,
        (None, None) => return Err("way or at is required".into()),
    };
    if opt_bool(cmd, "check")?.unwrap_or(false) {
        return Ok(json!({ "way": way.0, "surface": w.way_surface(way).key(), "pave_cost": round(w.pave_cost(way)) }));
    }
    // A street back to gravel or dirt (free).
    if let Some(s) = opt_str(cmd, "surface")? {
        let sf = WaySurface::parse(s).ok_or("surface: paved, gravel or dirt")?;
        let msg = w.unpave_way(way, sf)?;
        return Ok(json!({ "way": way.0, "message": msg, "surface": w.way_surface(way).key() }));
    }
    let msg = w.pave_way(way)?;
    Ok(json!({ "way": way.0, "message": msg, "treasury": round(w.economy.treasury) }))
}

/// `military {place?: [x,y], check?, upgrade?, event?: convoy|exercise|flyover|routine, convoy?, recall?}`:
/// the military base's card, its parts and fleet; or put it down, step it
/// up, or start an event.
pub(super) fn military(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let w = &mut ctx.sim.world;
    let mut message = None;
    if let Some(p) = opt_vec2(cmd, "place")? {
        if opt_bool(cmd, "check")?.unwrap_or(false) {
            return Ok(match w.plan_military_base(p) {
                Ok(b) => json!({ "ok": true, "name": b.name, "footprint": points(&b.footprint()), "gate": v2(b.gate()), "cost": nd_sim::military::PLACE_COST, "takes": w.takes_line(&w.buy_outs_under(&b.footprint())) }),
                Err(why) => json!({ "ok": false, "reason": why }),
            });
        }
        let id = w.place_military_base(p)?;
        *ctx.selection = crate::tools::Selection::Building(id);
        message = Some(format!("{} placed", w.military.base.as_ref().map_or("The base", |b| b.name.as_str())));
    }
    let w = &mut ctx.sim.world;
    if opt_bool(cmd, "upgrade")?.unwrap_or(false) {
        message = Some(w.upgrade_military_base()?);
    }
    if let Some(e) = opt_str(cmd, "event")? {
        let kind = nd_sim::military::EventKind::parse(e).ok_or("event: routine, convoy, exercise or flyover")?;
        w.set_base_event(kind)?;
        message = Some(format!("today: {}", kind.label().to_lowercase()));
    }
    if opt_bool(cmd, "convoy")?.unwrap_or(false) {
        let n = w.send_base_convoy()?;
        message = Some(format!("a convoy of {n} lorries set off for the map edge"));
    }
    if opt_bool(cmd, "recall")?.unwrap_or(false) {
        let n = w.recall_base_convoy();
        message = Some(format!("{n} lorries on their way back in"));
    }
    if opt_bool(cmd, "flyover")?.unwrap_or(false) {
        message = Some(if w.base_flyover() { "a Chinook took off on a flyover".into() } else { "no Chinook free".into() });
    }
    let w = &ctx.sim.world;
    let Some(base) = w.military.base.as_ref() else {
        return Ok(json!({ "base": Value::Null, "message": message, "rule": "place {kind: military_base, x, y} or military {place: [x,y]}: behind the street nearest the point, its gate on it" }));
    };
    let report = w.base_report().map(|r| serde_json::to_value(r).unwrap_or(Value::Null)).unwrap_or(Value::Null);
    let parts: Vec<Value> = w.base_parts().into_iter().map(|(k, at, size, _, floors)| json!({ "kind": k.key(), "at": v2(at), "size": [round(size.x), round(size.y)], "floors": floors })).collect();
    let tick = w.clock.tick;
    let flights: Vec<Value> = base
        .flights
        .iter()
        .filter(|f| tick < f.end_tick())
        .map(|f| {
            let pad = base.pads().get(f.pad as usize).copied().unwrap_or(base.center());
            let (pos, h, _, _) = f.pose(pad, tick, 0.0);
            json!({ "pad": f.pad, "pos": v2(pos), "height_m": round(h), "ends_tick": f.end_tick() })
        })
        .collect();
    Ok(json!({
        "message": message,
        "building": base.building.map(key_str),
        "base": report,
        "footprint": points(&base.footprint()),
        "gate": v2(base.gate()),
        "center": v2(base.center()),
        "pads": base.pads().iter().map(|p| v2(*p)).collect::<Vec<_>>(),
        "chinooks_parked": w.parked_chinooks().len(),
        "vehicles_out": base.out.iter().map(|c| key_str(*c)).collect::<Vec<_>>(),
        "vehicles_parked": w.parked_base_vehicles().len(),
        "flights": flights,
        "parts": parts,
    }))
}

// ── [r37-app] (audit 80) the track rules, worded from the sim's own ──────

/// A track's limit in km/h (`WaySurface::speed_limit`).
pub fn limit_kmh(s: WaySurface) -> f32 {
    s.speed_limit().map_or(0.0, |v| (v * 3.6).round())
}

/// The bodies `vehicle::offroad_capable` lets on a track, and the fleets.
pub fn who_drives_tracks() -> String {
    let mut v: Vec<String> = nd_sim::BodyType::ALL.iter().filter(|b| nd_sim::vehicle::offroad_capable(nd_sim::vehicle::VehicleRole::Private, **b)).map(|b| b.label().replace('_', " ")).collect();
    v.push("emergency and military vehicles".into());
    v.join(", ")
}

/// The land uses that may front only tracks (`LandUse::fronts_tracks`).
pub fn track_uses() -> String {
    [nd_sim::LandUse::Residential, nd_sim::LandUse::Commercial, nd_sim::LandUse::Industrial, nd_sim::LandUse::Civic, nd_sim::LandUse::Park].iter().filter(|l| l.fronts_tracks()).map(|l| l.label()).collect::<Vec<_>>().join(", ")
}

/// The districts no track lot zones in (`Story::upmarket`).
pub fn upmarket_districts() -> String {
    nd_sim::stories::Story::ALL.iter().filter(|s| s.upmarket()).map(|s| s.label()).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r37-app] (audit 80) The wording follows the sim: the limits, the
    /// tow truck (the hand-typed UI text left it out), the upmarket list.
    #[test]
    fn track_rules_come_from_the_sim() {
        assert_eq!(limit_kmh(WaySurface::Gravel), 40.0);
        assert_eq!(limit_kmh(WaySurface::Dirt), 25.0);
        assert!(who_drives_tracks().contains("tow"), "{}", who_drives_tracks());
        for s in nd_sim::stories::Story::ALL.iter().filter(|s| s.upmarket()) {
            assert!(upmarket_districts().contains(s.label()));
        }
    }
}
