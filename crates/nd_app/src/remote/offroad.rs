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
            "gravel_limit_kmh": 40, "dirt_limit_kmh": 25,
            "who": "off-road vehicles only (4x4s, pickups, SUVs, tippers, flatbeds, mixers, tow trucks, emergency and military vehicles); other vehicles only to or from a place on one, weighed x4",
            "zoning": "parcels fronting only tracks: homes, industry and parks; never in an upmarket district (Founders' Campus, Afterglow Mile, Empire District, Neo-Tokyo Heights, Promenade)",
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
    let msg = w.pave_way(way)?;
    Ok(json!({ "way": way.0, "message": msg, "treasury": round(w.economy.treasury) }))
}
