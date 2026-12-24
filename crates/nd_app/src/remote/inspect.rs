//! `find`, `inspect`, `select` and `selected`: what is where, and
//! everything about one thing.

use nd_sim::{GestureId, Vec2 as SVec2};
use serde_json::{json, Value};

use super::ctx::Ctx;
use super::view::*;
use super::{corp, ferry, follow, nights, places, property, road, skyline, social, tolls, trains, units};
use crate::assets::GameAssets;
use crate::tools::Selection;

pub(super) fn find(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let what = req_str(cmd, "what")?;
    let near = opt_vec2(cmd, "near")?;
    let radius = opt_f32(cmd, "radius")?.unwrap_or(if near.is_some() { 100.0 } else { f32::INFINITY });
    let limit = opt_u64(cmd, "limit")?.unwrap_or(50) as usize;
    let filter = field(cmd, "filter");
    let w = &ctx.sim.world;
    // (distance, row) so results can be sorted nearest-first when asked;
    // a row is built only if it is returned (`limit` keeps the first).
    let mut rows: Vec<(f32, Box<dyn FnOnce() -> Value + '_>)> = Vec::new();
    let within = |p: SVec2| -> Option<f32> {
        let d = near.map_or(0.0, |n| n.distance(p));
        (d <= radius).then_some(d)
    };
    let contains = |hay: &str, needle: &Option<String>| needle.as_ref().is_none_or(|n| hay.to_ascii_lowercase().contains(n));
    match what {
        "citizens" | "citizen" | "people" => {
            let f_activity = str_filter(filter, "activity");
            let f_name = str_filter(filter, "name");
            let f_class = str_filter(filter, "class").or(str_filter(filter, "tier"));
            let f_visible = bool_filter(filter, "visible");
            let f_spot = bool_filter(filter, "spotlight");
            for (id, c) in w.citizens.iter() {
                if !contains(c.activity.label(), &f_activity) || !contains(&c.name, &f_name) || !contains(c.class().label(), &f_class) {
                    continue;
                }
                if f_visible.is_some_and(|v| v != c.is_visible()) || f_spot.is_some_and(|v| v != c.spotlight) {
                    continue;
                }
                if let Some(d) = within(c.pos) {
                    rows.push((d, Box::new(move || citizen_row(w, id, c))));
                }
            }
        }
        "buildings" | "building" => {
            let f_lu = str_filter(filter, "land_use");
            let f_tier = str_filter(filter, "tier");
            let f_biz = str_filter(filter, "business_kind").or(str_filter(filter, "business"));
            let f_name = str_filter(filter, "name");
            let f_site = bool_filter(filter, "under_construction");
            let f_plant = bool_filter(filter, "plant");
            let f_rail = bool_filter(filter, "rail");
            let f_depot = bool_filter(filter, "depot");
            let f_derelict = bool_filter(filter, "dilapidated").or(bool_filter(filter, "derelict"));
            for (id, b) in w.buildings.iter() {
                if !contains(b.land_use.label(), &f_lu) || !contains(b.tier.label(), &f_tier) || !contains(&b.name, &f_name) {
                    continue;
                }
                if f_biz.is_some() && !b.business().is_some_and(|z| contains(z.kind.label(), &f_biz)) {
                    continue;
                }
                if f_site.is_some_and(|v| v != b.construction.is_some()) || f_plant.is_some_and(|v| v != b.plant.is_some()) || f_rail.is_some_and(|v| v != b.rail.is_some()) || f_depot.is_some_and(|v| v != b.depot) || f_derelict.is_some_and(|v| v != b.is_derelict()) {
                    continue;
                }
                let Some(lot) = w.lots.get(b.lot) else { continue };
                if let Some(d) = within(lot.center) {
                    rows.push((d, Box::new(move || building_row(w, id, b))));
                }
            }
        }
        "lots" | "lot" => {
            let f_lu = str_filter(filter, "land_use");
            let f_vacant = bool_filter(filter, "vacant");
            let f_park = bool_filter(filter, "park");
            let min_area = filter.and_then(|f| f.get("min_area")).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            for (id, l) in w.lots.iter() {
                if !contains(l.land_use.label(), &f_lu) || l.area() < min_area {
                    continue;
                }
                if f_vacant.is_some_and(|v| v != (l.building.is_none() && l.usable())) || f_park.is_some_and(|v| v != l.park.is_some()) {
                    continue;
                }
                if let Some(d) = within(l.center) {
                    rows.push((d, Box::new(move || lot_row(w, id, l))));
                }
            }
        }
        "cars" | "car" | "vehicles" => {
            let f_kind = str_filter(filter, "kind");
            for (id, c) in w.traffic.cars.iter() {
                if !contains(car_kind(w, id), &f_kind) {
                    continue;
                }
                if let Some(d) = within(c.pos) {
                    rows.push((d, Box::new(move || car_row(w, id, c))));
                }
            }
        }
        "trains" | "train" => {
            let f_kind = str_filter(filter, "kind");
            for (id, t) in w.rail.trains.iter() {
                let row = train_row(w, id, t);
                if !contains(row["kind"].as_str().unwrap_or(""), &f_kind) {
                    continue;
                }
                let head = nd_sim::rail::point_along(&t.poly, t.s).0;
                if let Some(d) = within(head) {
                    rows.push((d, Box::new(move || row)));
                }
            }
        }
        // [train-inspect] Metro trains in their tunnels.
        "metro_trains" | "metro_train" | "metros" => {
            for (id, t) in w.subway.trains.iter() {
                if let Some(d) = within(t.head()) {
                    rows.push((d, Box::new(move || trains::metro_row(w, id))));
                }
            }
        }
        // [camera] Pavement delivery robots; `filter.shop` matches the shop's name.
        "bots" | "bot" | "delivery_bots" => {
            let f_shop = str_filter(filter, "shop");
            for (id, b) in w.bots.bots.iter() {
                let shop = w.buildings.get(b.shop).map_or("", |s| s.name.as_str());
                if !contains(shop, &f_shop) {
                    continue;
                }
                if let Some(d) = within(b.pos) {
                    rows.push((d, Box::new(move || follow::bot_row(w, id))));
                }
            }
        }
        "drones" | "drone" | "aircraft" => {
            let f_kind = str_filter(filter, "kind");
            for (id, d) in w.air.drones.iter() {
                if !contains(d.craft.label(), &f_kind) {
                    continue;
                }
                if let (Some(dist), Some(row)) = (within(d.pos), drone_detail(w, id)) {
                    rows.push((dist, Box::new(move || row)));
                }
            }
        }
        "routes" | "route" | "lines" => {
            for (id, r) in w.transit.routes.iter() {
                let d = near.map_or(0.0, |n| r.stops.iter().map(|s| s.pos.distance(n)).fold(f32::INFINITY, f32::min));
                if d <= radius {
                    rows.push((d, Box::new(move || route_row(id, r))));
                }
            }
        }
        "parcels" | "parcel" => {
            let f_lu = str_filter(filter, "land_use");
            let f_zoned = bool_filter(filter, "zoned");
            let f_landlocked = bool_filter(filter, "landlocked");
            let planned = w.planned_zoning();
            for (i, p) in w.parcels.parcels.iter().enumerate() {
                let built = p.land_use.map_or("unzoned", |l| l.label());
                if !contains(built, &f_lu) || f_zoned.is_some_and(|z| z != p.land_use.is_some()) || f_landlocked.is_some_and(|l| l != p.landlocked()) {
                    continue;
                }
                if let Some(d) = within(p.center) {
                    let plan = planned.get(i).copied().flatten().map_or("unzoned", |l| l.label());
                    rows.push((d, Box::new(move || {
                        let accepts: Vec<&str> = nd_sim::LandUse::ALL.iter().filter(|l| p.accepts(**l)).map(|l| l.label()).collect();
                        json!({
                            "index": i, "center": v2(p.center), "area": round(p.area), "land_use": built, "planned": plan,
                            "landlocked": p.landlocked(), "street": p.street_frontage, "rough": p.rough, "rough_why": p.rough_why, "hillside": p.hillside, "ground_note": w.parcel_ground_note(i), "accepts": accepts, "water_frontage_m": round(p.water_frontage),
                            "lot": p.lot.map(key_str), "key": [p.key.center.0, p.key.center.1],
                        })
                    })));
                }
            }
        }
        "gestures" => {
            for (id, g) in &w.effective_plan().gestures {
                let d = near.map_or(0.0, |n| g.points().iter().map(|p| p.distance(n)).fold(f32::INFINITY, f32::min));
                if d <= radius {
                    rows.push((d, Box::new(move || gesture(*id, g))));
                }
            }
        }
        other => return Err(format!("unknown what {other:?}; one of citizens, buildings, lots, parcels, cars, trains, metro_trains, routes, gestures")),
    }
    let total = rows.len();
    if near.is_some() {
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    let rows: Vec<Value> = rows
        .into_iter()
        .take(limit)
        .map(|(d, row)| {
            let mut r = row();
            if near.is_some() {
                r["distance"] = json!(round(d));
            }
            r
        })
        .collect();
    Ok(json!({ "what": what, "total": total, "returned": rows.len(), "rows": rows }))
}

/// [r7-citizen-story] A citizen's trips of today and yesterday, oldest
/// first: when they set off, from and to (ids and names), why, the modes,
/// the minutes (null while under way) and what happened on the way.
pub(super) fn travel_json(w: &nd_sim::World, id: nd_sim::CitizenId) -> Value {
    let rows: Vec<Value> = w
        .travel_history(id, 2)
        .iter()
        .map(|t| {
            let mut v = tick_time(t.depart);
            v["from"] = json!(t.from.map(key_str));
            v["from_name"] = json!(t.from_label);
            v["to"] = json!(t.to.map(key_str));
            v["to_name"] = json!(t.to_label);
            v["why"] = json!(t.why);
            v["modes"] = json!(t.modes);
            v["minutes"] = json!(t.minutes);
            v["events"] = json!(t.events);
            v["cut_short"] = json!(t.cut_short);
            v["line"] = json!(t.line());
            v
        })
        .collect();
    json!(rows)
}

pub(super) fn inspect(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let w = &ctx.sim.world;
    let history = opt_bool(cmd, "history")?.unwrap_or(false);
    // Things that are not selections: a lot, a bus route, a gesture, a junction.
    if let Some(v) = field(cmd, "lot") {
        let id = key_from(v)?;
        let l = w.lots.get(id).ok_or("no such lot")?;
        return Ok(json!({ "lot": lot_detail(w, id, l) }));
    }
    if let Some(v) = field(cmd, "route") {
        let id = key_from(v)?;
        let r = w.transit.routes.get(id).ok_or("no such route")?;
        return Ok(json!({ "route": route_row(id, r) }));
    }
    if let Some(v) = field(cmd, "gesture") {
        let id = GestureId(v.as_u64().ok_or("gesture id is a number")?);
        let g = w.gesture(id).ok_or("no such gesture")?;
        return Ok(json!({ "gesture": gesture(id, &g) }));
    }
    if let Some(v) = field(cmd, "junction") {
        let k = junction_near(w, vec2_of(v)?).ok_or("no junctions")?;
        return Ok(json!({ "junction": junction_detail(w, k) }));
    }
    // [insight] A car gone from the road still has its last trip.
    if let Some(v) = field(cmd, "car").filter(|_| history) {
        let id: nd_sim::CarId = key_from(v)?;
        if !w.traffic.cars.contains_key(id) && w.insight.trip_of(id).is_some() {
            return Ok(json!({ "car": null, "on_road": false, "history": super::insight::car_history(w, id) }));
        }
    }
    // [r37-app] (audit 23) Any kind by its id, from the one table; no id:
    // whatever is selected.
    let sel = match super::select_kind::from_cmd(&ctx.sim, ctx.tools.depth, cmd) {
        Some((_, sel)) => sel?,
        None => *ctx.selection,
    };
    if sel == Selection::None {
        return Err(format!("inspect needs one of {}, lot, route, gesture, junction (an id), or a selection", super::select_kind::names()));
    }
    detail_reply(&ctx.sim, sel, &ctx.assets, &ctx.tools.favorites, history)
}

/// [r37-app] (audit 24) The key `inspect` wraps a kind's detail under (the
/// field it is named by: `vehicle` for a parked car, `metro`, `segment`).
fn reply_key(sel: Selection) -> &'static str {
    match sel {
        Selection::Parked(_) => "vehicle",
        Selection::Metro(_) => "metro",
        Selection::Road(_) => "segment",
        s => super::select_kind::key_of(s).unwrap_or("none"),
    }
}

/// [r37-app] (audit 24) Everything about one selected thing, the one
/// builder `inspect`, `selected` and the Flag-for-Claude snapshots share:
/// `{<reply_key>: detail, ...}` with a few kinds' sections beside it (a
/// car's emergency unit, a road piece's card).
pub fn detail_reply(sim: &crate::sim::Sim, sel: Selection, assets: &GameAssets, favourites: &[nd_sim::CitizenId], history: bool) -> Result<Value, String> {
    let w = &sim.world;
    let key = reply_key(sel);
    let one = |v: Option<Value>, what: &str| -> Result<Value, String> {
        let v = v.ok_or_else(|| format!("no such {what}"))?;
        Ok(json!({ key: v }))
    };
    match sel {
        Selection::None => Ok(Value::Null),
        // [toll-inspect] A toll booth by its id.
        Selection::Toll(id) => one(tolls::toll_detail(w, id), "toll booth"),
        Selection::Citizen(id) => {
            let c = w.citizens.get(id).ok_or("no such citizen")?;
            let mut v = citizen_detail(w, id, c, favourites.contains(&id));
            v["places"] = places::citizen_places(w, id);
            v["social"] = social::citizen_social(w, id);
            v["holdings"] = follow::holdings_json(w, id);
            // [r31-people] (PT31-28) Their household's boats, and the one they are out on.
            v["boats"] = json!(w.boats_of(id).into_iter().map(|(b, t)| json!({ "boat": key_str(b), "text": t })).collect::<Vec<_>>());
            v["aboard"] = json!(w.boat_aboard(id).map(key_str));
            // [r7-citizen-story] Today's and yesterday's trips, and the car.
            v["travel"] = travel_json(w, id);
            v["car_whereabouts"] = json!(w.car_whereabouts(id));
            if let nd_sim::Activity::Driving { car, .. } = c.activity {
                if let Some(x) = w.traffic.cars.get(car) {
                    v["driving_car"] = car_detail(w, car, x);
                }
            }
            // [insight] Trips, legs, failed routes, life events, the last drive.
            if history {
                v["history"] = super::insight::citizen_history(w, id);
            }
            Ok(json!({ key: v }))
        }
        Selection::Building(id) => {
            let b = w.buildings.get(id).ok_or("no such building")?;
            let mut v = building_detail(w, id, b, building_style(sim, id, assets));
            // [r30-junctions] (PT31-32) the storeys its style draws (the card's
            // floors), beside the sim's `floors`
            v["storeys_drawn"] = json!(sim.styles.style(id).and_then(|s| nd_procgen::drawn_storeys(s, b.floors)).unwrap_or(b.floors));
            // [K34] a depot's boxes, or the boxes a Stacks home is built of
            v["containers"] = super::containers::building_boxes(w, id);
            v["place"] = places::building_place(w, id);
            // [land] owner, sale price, plots, form, pressure
            v["land"] = property::building_land(w, id);
            // [megacorp] the owning corp or university and its logo
            v["brand"] = corp::building_brand(w, id);
            // [megablocks] an arcology's stage, what is inside, its trips
            v["megablock"] = super::megablock::building_megablock(w, id);
            // [r46-estates] the housing estate it is a block of
            v["housing"] = super::housing::building_housing(w, id);
            // [supertall] height, rank in the skyline, and a league tower's record
            v["tower"] = skyline::building_tower(w, id);
            // [airport] the airport's card
            if b.airport.is_some() {
                v["airport"] = super::airports::building_airport(w, id);
            }
            // [ferry-routes] a terminal's routes, a shipping port's lane
            if crate::ferry_select::is_route_dock(w, id) {
                v["routes"] = ferry::routes_json(w, id);
            }
            // [insight] Built, sold, opened, closed, households, incidents.
            if history {
                v["history"] = super::insight::building_history(w, id);
            }
            Ok(json!({ key: v }))
        }
        Selection::Car(id) => {
            let c = w.traffic.cars.get(id).ok_or("no such car")?;
            let mut v = json!({ key: car_detail(w, id, c) });
            if history {
                v["history"] = super::insight::car_history(w, id);
            }
            // [fire-scene] An emergency unit's car: the unit card as well.
            if let Some(uid) = w.services.unit_of_car(id) {
                v["unit"] = units::unit_detail(sim, uid, &assets.rules).unwrap_or(Value::Null);
            }
            Ok(v)
        }
        Selection::Unit(id) => one(units::unit_detail(sim, id, &assets.rules), "unit"),
        Selection::Parked(id) => one(vehicle_detail(w, id), "vehicle"),
        Selection::Bot(id) => one(follow::bot_detail(w, id), "delivery bot"),
        Selection::Drone(id) => one(drone_detail(w, id), "drone"),
        Selection::Train(id) => one(trains::train_detail(w, id, &assets.palette.car_colors), "train"),
        Selection::Metro(id) => one(trains::metro_detail(w, id), "metro train"),
        Selection::Ship(id) => one(ferry::ship_json(w, id), "ship"),
        // [r18-water] A resident's private boat.
        Selection::Boat(id) => one(super::boats::boat_json(w, id, sim.frac()), "boat"),
        // [K34] A shipping container's life story.
        Selection::Box(id) => Ok(json!({ key: super::containers::box_json(w, id) })),
        Selection::Rv(seed) => Ok(json!({ key: rv_json(w, seed) })),
        Selection::FoodTruck(id) => Ok(json!({ key: super::food_trucks::truck_json(w, id) })),
        Selection::Machine(m) => Ok(json!({ key: crate::machine_select::machine_json(w, m) })),
        // A road piece: [road-inspect] its card (`road`) beside the piece.
        Selection::Road(sid) => {
            let s = w.roads.try_segment(sid).ok_or("no such segment")?;
            let (a, b) = w.roads.segment_points(sid);
            let z = |n: nd_sim::NodeId| w.road_z.get(n.0 as usize).copied().unwrap_or(0.0);
            let crossings: Vec<Value> = w
                .roads
                .grade_crossings()
                .into_iter()
                .filter(|c| c.upper.0 == sid || c.lower.0 == sid)
                .map(|c| {
                    let other = if c.upper.0 == sid { c.lower.0 } else { c.upper.0 };
                    json!({ "at": [round(c.at.x), round(c.at.y)], "passes": if c.upper.0 == sid { "over" } else { "under" }, "other_segment": other.0, "clearance": round((w.road_height(c.upper.0, c.upper.1) - w.road_height(c.lower.0, c.lower.1)).abs()) })
                })
                .collect();
            // [r37-app] (audit 47) One set of heights and one word for the
            // level (`road_select::level`), in both blocks: [r15-hillside]
            // readers look for `levels` and `heights` in the `road` reply too.
            let heights = json!({
                "level": crate::road_select::level(w, s),
                "levels": [w.roads.node(s.a).level, w.roads.node(s.b).level],
                "heights": [round(z(s.a)), round(z(s.b))],
                "inner_heights": w.road_inner.get(sid.0 as usize).map(|v| v.iter().map(|(t, h)| [round(*t), round(*h)]).collect::<Vec<_>>()).unwrap_or_default(),
                "grade_crossings": crossings,
            });
            let mut road = road::road_detail(w, sid);
            let mut seg = json!({
                "id": sid.0, "from": [round(a.x), round(a.y)], "to": [round(b.x), round(b.y)], "kind": road_kind_name(s.kind),
                "lanes_fwd": s.lanes_fwd, "lanes_bwd": s.lanes_bwd, "highway": s.is_highway(),
                "bridge": s.bridge, "viaduct": s.viaduct, "tunnel": s.tunnel,
                "nodes": [s.a.0, s.b.0], "junction_degrees": [w.roads.neighbors(s.a).count(), w.roads.neighbors(s.b).count()],
                "condition": nights::segment_condition(w, sid),
            });
            for block in [Some(&mut seg), road.as_mut()].into_iter().flatten() {
                if let (Some(m), Some(h)) = (block.as_object_mut(), heights.as_object()) {
                    m.extend(h.clone());
                }
            }
            Ok(json!({ key: seg, "road": road }))
        }
    }
}

/// Kind, id and label of a selection (`null` for none).
pub fn selection_json_brief(w: &nd_sim::World, sel: Selection) -> Value {
    selection(w, sel)
}

/// The building style label, as the inspector shows it: the style the
/// renderer draws (`nd_procgen::building_style`, one decision for both).
pub(super) fn building_style(sim: &crate::sim::Sim, id: nd_sim::BuildingId, assets: &GameAssets) -> &'static str {
    nd_procgen::building_style(&sim.world, id, &assets.rules, Some(&sim.styles)).map_or("unknown", |s| s.label())
}

/// Everything about what the player has selected, as `inspect` gives it,
/// in one reply: a car with why it stands, the jam in front of it, its trip
/// and lanes; a citizen (and the car they are driving); a building; a
/// parked car; plus the bus line picked in City Data's Services, Transit, if any.
pub fn selected_detail(sim: &crate::sim::Sim, sel: Selection, route_sel: Option<nd_sim::RouteId>, assets: &GameAssets, favourites: &[nd_sim::CitizenId]) -> Value {
    let w = &sim.world;
    // [r37-app] (audit 24) The same detail `inspect` gives, its sections
    // beside it (a car's unit, a road's card) folded in.
    let detail = match detail_reply(sim, sel, assets, favourites, false) {
        Ok(Value::Object(mut m)) => {
            let mut d = m.remove(reply_key(sel)).unwrap_or(Value::Null);
            if let Some(o) = d.as_object_mut() {
                for (k, v) in m {
                    o.entry(k).or_insert(v);
                }
            }
            d
        }
        _ => Value::Null,
    };
    let bus_line = route_sel.and_then(|r| w.transit.routes.get(r).map(|route| {
        let mut v = route_row(r, route);
        v["buses"] = json!(w.traffic.cars.iter().filter(|(_, c)| c.bus.as_ref().is_some_and(|b| b.route == r)).map(|(id, c)| car_row(w, id, c)).collect::<Vec<_>>());
        v
    }));
    let brief = selection(w, sel);
    json!({
        "kind": brief.get("kind").cloned().unwrap_or(Value::Null), "id": brief.get("id").cloned().unwrap_or(Value::Null),
        "selection": brief, "detail": detail, "bus_line": bus_line, "clock": tick_time(w.clock.tick),
    })
}

/// [feat/pt-ux] `aim: [x, y, h]` (h metres above the ground), or `at`
/// with `click: true`: the point a click from the camera is aimed at.
fn aim_point(cmd: &Value, w: &nd_sim::World) -> Result<Option<bevy::math::Vec3>, String> {
    if let Some(a) = cmd.get("aim").and_then(|v| v.as_array()) {
        let n = |i: usize| a.get(i).and_then(|v| v.as_f64()).map(|v| v as f32);
        let (Some(x), Some(y)) = (n(0), n(1)) else { return Err("aim: [x, y, height]".into()) };
        let p = nd_sim::Vec2::new(x, y);
        return Ok(Some(bevy::math::Vec3::new(x, nd_procgen::drawn_ground::surface(w, p) + n(2).unwrap_or(0.0), y)));
    }
    if cmd.get("click").and_then(|v| v.as_bool()) == Some(true) {
        if let Some(p) = opt_vec2(cmd, "at")? {
            return Ok(Some(bevy::math::Vec3::new(p.x, nd_procgen::drawn_ground::surface(w, p), p.y)));
        }
    }
    Ok(None)
}

pub(super) fn select(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let w = &ctx.sim.world;
    // [r37-app] (audit 23) Any kind by its id, from the one table.
    let sel = if let Some((_, sel)) = super::select_kind::from_cmd(&ctx.sim, ctx.tools.depth, cmd) {
        sel?    } else if let Some(aim) = aim_point(cmd, w)? {
        // [feat/pt-ux] A click from the camera as it stands at the point
        // `aim` [x, y, height above the ground] (or the ground at `at` with
        // `click: true`): by the ray, as the Inspect tool picks, a tower by
        // its walls and from far out not the people.
        let eye = ctx.cams.iter().next().map(|c| c.eye()).ok_or("no camera")?;
        let dir = (aim - eye).normalize_or_zero();
        // Above the horizon the ray meets no ground: only what is in the air
        // (or a tower) can be hit.
        let ground = crate::camera::ray_ground(w, eye, dir);
        let view_dist = ground.map_or(f32::INFINITY, |g| eye.distance(bevy::math::Vec3::new(g.x, nd_procgen::drawn_ground::surface(w, g), g.y)));
        crate::tools::pick_click(&ctx.sim, &crate::tools::Click { ground, depth: ctx.tools.depth, ray: Some((eye, dir)), view_dist })
    } else if let Some(p) = opt_vec2(cmd, "at")? {
        // Pick at the spot as a click there from close by does.
        crate::tools::pick(&*ctx.sim, p, ctx.tools.depth)
    } else {
        Selection::None
    };
    // [fix/review-app] As a click does: a unit's car selects the unit, a
    // bus its line.
    // A unit in its station selects the station.
    let sel = crate::selection::validated(sel, &ctx.sim);
    crate::tools::apply_pick(&ctx.sim, &mut ctx.tools, &mut ctx.selection, sel);
    let sel = *ctx.selection;
    Ok(json!({ "selection": selection(&ctx.sim.world, sel) }))
}
