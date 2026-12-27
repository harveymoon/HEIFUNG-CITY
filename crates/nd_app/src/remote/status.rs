//! `status`, `memory` and the clock.

use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::render::diagnostic::MeshAllocatorDiagnosticPlugin as OnCard;
use serde_json::{json, Value};

use super::ctx::Ctx;
use super::view::*;
use super::{camera, identity, land, look, planning, report, tool};
use crate::sim::{Sim, SPEEDS};

pub(super) fn clock(sim: &Sim) -> Value {
    let c = &sim.world.clock;
    json!({ "day": c.day() + 1, "time": c.format_hhmm(), "tick": c.tick, "hour": c.hour(), "minute": c.minute() })
}

/// [memory] The process's working set (and its peak) and commit charge,
/// the renderer's asset and entity counts, and the world's big collections.
pub(super) fn memory_json(ctx: &Ctx) -> Value {
    let (ws, peak_ws, commit) = crate::memory::process_memory();
    let heap = crate::memory::heap();
    let mb = |n: usize| round(n as f32 / 1_048_576.0);
    let w = &ctx.sim.world;
    let card = |path| ctx.diagnostics.get(path).and_then(|d| d.value()).unwrap_or(0.0) as usize;
    json!({
        "working_set_mb": mb(ws), "peak_working_set_mb": mb(peak_ws), "commit_mb": mb(commit),
        "heap": { "note": "with the heap-count feature only", "live_mb": mb(heap.0), "peak_mb": mb(heap.1), "biggest_block_mb": mb(heap.2) },
        "meshes_on_card": { "mb": mb(card(OnCard::slabs_size_diagnostic_path())), "blocks": card(OnCard::slabs_diagnostic_path()), "count": card(OnCard::allocations_diagnostic_path()) },
        "meshes": ctx.meshes.len(), "materials": ctx.materials.len(), "images": ctx.images.len(), "entities": ctx.entities.iter().count(),
        "render": { "building_entities": ctx.stats.building_entities, "people_meshes": ctx.stats.people_meshes },
        "world": { "citizens": w.citizens.len(), "buildings": w.buildings.len(), "cars": w.traffic.cars.len(), "lots": w.lots.len(), "day": w.clock.day() },
    })
}

/// [r10-chunk-hitch] Building chunk regeneration since the start.
fn chunks_json(c: &crate::render::ChunkStats) -> Value {
    json!({ "causes": c.causes, "rebuilt": c.rebuilt, "gen_ms": round(c.gen_ms as f32), "chunk_ms_max": round(c.chunk_ms_max), "frame_ms_max": round(c.frame_ms_max), "deferred": c.deferred, "pending": c.pending, "lag_ms": round(c.lag_ms as f32), "lag_ms_max": round(c.lag_ms_max), "jobs": c.jobs, "abandoned": c.abandoned, "full_ms": round(c.full_ms) })
}

pub(super) fn status(ctx: &Ctx) -> Value {
    let sim = &ctx.sim;
    let w = &sim.world;
    let e = &w.economy;
    let p = &e.power;
    let t = &e.transit;
    let r = &w.rail.stats;
    let sites = w.buildings.values().filter(|b| b.construction.is_some()).count();
    let fps = ctx.diagnostics.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed()).unwrap_or(0.0);
    let ledger: serde_json::Map<String, Value> = e.ledger.yesterday_sorted().into_iter().map(|(f, x)| (f.label().to_string(), json!(round(x)))).collect();
    let power_rows = report::power_json(w, false);
    // [r36-ground] The near ground detail.
    let ground_detail = json!({ "holders": ctx.stats.ground_detail[0], "built": ctx.stats.ground_detail[1], "triangles": ctx.stats.ground_detail[2], "building": ctx.stats.ground_detail[3] });
    let underground = ctx.stats.underground.as_ref().map(|s| json!({ "seen": s.kinds, "surface_seen": s.on_surface }));
    let mut v = json!({
        "clock": clock(sim), "paused": sim.paused, "speed_index": sim.speed_index, "speed": sim.speed(), "speed_label": SPEEDS[sim.speed_index].0,
        "effective_speed": round(sim.effective_speed), "ticks_last_frame": sim.ticks_last_frame,
        "population": w.citizens.len(), "buildings": w.buildings.len() - sites, "under_construction": sites,
        "lots": w.lots.len(), "lots_vacant": w.lots.values().filter(|l| l.building.is_none() && l.usable()).count(), "lots_unusable": w.lots.values().filter(|l| l.landlocked).count(),
        "homes": { "used": e.homes_total - e.homes_free, "total": e.homes_total }, "jobs": { "used": e.jobs_total - e.jobs_free, "total": e.jobs_total },
        "waiting_immigrants": e.waiting_immigrants, "unhoused": e.unhoused, "unemployed": e.unemployed,
        "treasury": round(e.treasury), "tax_today": round(e.tax_today), "ledger_yesterday": ledger,
        "power": {
            "supply_mw": round(p.supply_mw), "imported_mw": round(p.imported_mw), "exported_mw": round(p.exported_mw), "demand_mw": round(p.demand_mw), "served": round(p.served),
            "plants": p.plants, "unpowered_buildings": p.unpowered_buildings, "brownout_hours_today": p.brownout_hours_today, "upkeep_today": round(p.upkeep_today),
            "import_cost_today": round(p.import_cost_today), "export_income_today": round(p.export_income_today),
            "import_price": round(p.import_price), "export_price": round(p.export_price),
            "batteries": { "count": p.batteries, "charge_mwh": round(p.battery_charge_mwh), "capacity_mwh": round(p.battery_capacity_mwh), "charging_mw": round(p.battery_in_mw), "discharging_mw": round(p.battery_out_mw) },
            "rows": { "plants": power_rows["plants"], "batteries": power_rows["batteries"] },
        },
        "weather": land::weather_json(w),
        "land": { "avg_land_value": round(e.avg_land_value), "gini": round(e.gini), "displaced_total": e.displaced_total, "emigrated_total": e.emigrated_total, "priced_out_total": e.priced_out_total, "tier_counts": e.tier_counts, "class_counts": e.class_counts, "avg_rent": e.avg_rent.map(round) },
        "market": { "businesses": e.market.businesses, "deals_today": e.market.deals_today, "imports_today": round(e.market.imports_today), "exports_today": round(e.market.exports_today), "meals_sold_today": e.market.meals_sold_today, "hungry": e.market.hungry, "closed_total": e.market.closed_total },
        "demand": nd_sim::LandUse::ALL.iter().map(|&lu| (lu.label().to_string(), json!(round(e.demand_for(lu))))).collect::<serde_json::Map<_, _>>(),
        "traffic": { "cars": w.traffic.cars.len(), "lanes": w.traffic.net.lanes.len(), "signals": w.traffic.net.intersections.iter().filter(|i| i.signalized).count(), "parking_used": e.parking_used, "parking_capacity": e.parking_capacity, "walk_trips_today": e.walk_trips_today, "pedestrians": { "waiting_at_crossings": w.peds.waiting_now, "jaywalkers_today": w.peds.jaywalkers_today, "near_misses_today": w.peds.near_misses_today, "ped_collisions_today": w.peds.collisions_today } },
        "bots": { "active": w.bots.bots.len(), "delivered_today": w.bots.delivered_today, "vans_on_road": nd_sim::Bots::vans(w), "van_orders_today": w.bots.van_orders_today },
        "transit": { "routes": w.transit.routes.len(), "buses": t.buses, "depots": t.depots, "depot_capacity": t.depot_capacity, "waiting": t.waiting, "riding": t.riding, "riders_today": t.riders_today, "fares_today": round(t.fares_today), "upkeep_today": round(t.upkeep_today) },
        "rail": { "trains": r.trains, "stations": r.stations, "yards": r.yards, "waiting": r.waiting, "riding": r.riding, "riders_today": r.riders_today, "fares_today": round(r.fares_today), "next_passenger_in": r.next_passenger_in, "freight_in_today": round(r.freight_in_today), "freight_waiting": round(r.freight_waiting), "upkeep_today": round(r.upkeep_today) },
        "render": { "fps": round(fps as f32), "ticks_per_frame": sim.ticks_last_frame, "triangles": ctx.stats.street_triangles + ctx.stats.building_triangles, "building_meshes": ctx.stats.building_entities, "detail_triangles": { "mid": ctx.stats.detail_triangles[0], "near": ctx.stats.detail_triangles[1], "close": ctx.stats.detail_triangles[2] }, "detail_in_range": { "mid": ctx.stats.detail_in_range[0], "near": ctx.stats.detail_in_range[1], "close": ctx.stats.detail_in_range[2] }, "drawn_triangles": ctx.stats.street_triangles + ctx.stats.building_triangles - ctx.stats.detail_triangles.iter().sum::<usize>() + ctx.stats.detail_in_range.iter().sum::<usize>(), "graphics": look::graphics_json(ctx), "chunks": chunks_json(&ctx.stats.chunks), "ground_detail": ground_detail },
        "camera": camera::camera_pose(ctx), "tool": tool::tool_state(&ctx.tools), "selection": selection(w, *ctx.selection),
        "project": planning::project_state(ctx)["project"], "overlays": look::overlays_json(&ctx.overlays),
        "lighting": { "follow_clock": ctx.lighting.follow_clock, "hour": round(ctx.lighting.shown_hour(&w.clock)), "pinned_hour": round(ctx.lighting.hour), "heat_vision": ctx.lighting.heat },
        "message": ctx.flags.message, "tool_status": ctx.tools.status, "event_seq": ctx.log.seq,
        "favourites": ctx.tools.favorites.iter().map(|&f| key_str(f)).collect::<Vec<_>>(),
    });
    if let Some(seen) = underground {
        v["render"]["underground"] = seen;
    }
    // [r23-life] Births, deaths and new households: yesterday's and all time, and the age pyramid by decade.
    v["life"] = life_json(w);
    // [r16-crash] The last tick that failed and paused the game, if any.
    v["sim_fault"] = json!(ctx.sim.fault);
    // [r12-yards] Households' things on screen.
    v["render"]["yards"] = json!({ "props": ctx.stats.yard_props, "homes": ctx.stats.yard_homes });
    // [r13-detail] Mesh entities drawn last frame, and those under a detail band.
    v["render"]["visible_meshes"] = json!(ctx.stats.visible_meshes);
    v["render"]["visible_detail_meshes"] = json!(ctx.stats.visible_detail_meshes);
    // [r21-lod] Building triangles drawn last frame and the far LOD.
    v["render"]["building_triangles_drawn"] = json!(ctx.stats.building_tris_drawn);
    let f = ctx.stats.far;
    let k = ctx.stats.building_drawn;
    v["render"]["far"] = json!({ "cells": f[0], "meshes": f[1], "triangles": f[2] });
    v["render"]["building_drawn"] = json!({ "near_base": k[0], "far": k[1], "glow": k[2], "detail": k[3], "other": k[4] });
    // [r17-cars] Vehicle models drawn last frame (far and near entities,
    // their triangles, distinct meshes; [r45-cars] vehicles beside the
    // camera drawn as the closest model, and their bodies' triangles;
    // [r45-polish] looks with their near model on the graphics card).
    let vs = ctx.stats.vehicles;
    v["render"]["vehicles"] = json!({ "close": vs.close, "close_triangles": vs.close_triangles, "far": vs.far, "near": vs.near, "far_triangles": vs.far_triangles, "near_triangles": vs.near_triangles, "triangles": vs.far_triangles + vs.near_triangles, "meshes": vs.meshes, "looks": vs.looks });
    // [r7-sim-thread] The sim thread.
    {
        let c = &sim.world;
        let s = &c.stats;
        v["sim_thread"] = json!({
            "threaded": sim.threaded && c.threaded(), "in_frame_while_edited": sim.edit_streak >= 4, "running": c.running(), "ready": c.has_ready(), "pause_at": sim.pause_at,
            "tick_ms": round(s.tick_ms), "copy_ms": round(s.copy_ms), "max_tick_ms": round(s.max_tick_ms),
            "batches": s.batches, "ticks": s.ticks, "discarded": s.discarded, "rebases": s.rebases, "waited_ms": round(s.waited_ms),
            "leases": c.leases_out(), "recalls": s.recalls,
            "edit_sites": c.edit_sites(8),
        });
    }
    // [photo] Whether the UI is hidden (`photo_mode`).
    v["photo_mode"] = json!(ctx.flags.photo_mode);
    // [r23-saves] Unsaved work (asked before quitting; the timed autosave)
    // and the home folder the game reads and writes (saves, flags, ...).
    v["unsaved_work"] = json!(ctx.sim.unsaved_work());
    v["home"] = json!(std::env::current_dir().map(|d| d.to_string_lossy().replace('\\', "/")).unwrap_or_default());
    // [camera] What the camera is locked on, if anything.
    v["following"] = json!(ctx.follow.target.map(|s| selection(w, s)));
    // [chase-cam] How it follows, and what the chase camera cuts away.
    v["follow_view"] = json!(ctx.follow.target.map(|_| ctx.follow.view.label()));
    v["chasing"] = json!(ctx.follow.chasing());
    // [r15-freight] Yesterday's riders and fares (the day's counts read at
    // night are a few hours' worth).
    v["transit"]["riders_yesterday"] = json!(t.riders_yesterday);
    v["transit"]["fares_yesterday"] = json!(round(t.fares_yesterday));
    v["rail"]["riders_yesterday"] = json!(r.riders_yesterday);
    v["rail"]["fares_yesterday"] = json!(round(r.fares_yesterday));
    // [subway] Added apart: the literal above is at serde_json's macro depth.
    let ss = &w.subway.stats;
    v["subway"] = json!({ "stations": ss.stations, "lines": ss.lines, "trains": ss.trains, "waiting": ss.waiting, "riding": ss.riding, "riders_today": ss.riders_today, "riders_yesterday": ss.riders_yesterday, "fares_today": round(ss.fares_today) });
    // Added after the literal: one `json!` this size hits the macro recursion limit.
    v["windows_open"] = json!(ctx.windows.open_names());
    v["city_data"] = ctx.windows.data_status();
    v["build_window"] = json!({ "open": ctx.windows.build_open, "section": ctx.windows.build_section });
    v["title_screen"] = json!(ctx.saves.title);
    // [climate] The map's climate and what its weather is doing to the view.
    v["climate"] = json!({ "climate": w.landscape.params.climate.key(), "label": w.landscape.params.climate.label(), "precipitation": crate::render::climate::precip_now(w).map(|(k, i)| json!({ "kind": k, "intensity": round(i) })) });
    // [identity]
    v["identity"] = identity::identity_json(w);
    // [looks] The figure cache: meshes alive, people outdoors and their distinct looks.
    let st = &ctx.stats;
    v["render"]["cut_meshes"] = json!(st.cut_meshes);
    // [r34-wild] The wild drawn: meshes, flames.
    v["render"]["wild"] = json!({ "static_meshes": st.wild[0], "camp_meshes": st.wild[1], "flames": st.wild[2] });
    // [r44-ground] The ground redrawn: ahead of a batch or in the frame, and
    // what the last redraw put up.
    v["render"]["ground"] = json!({ "redraws_ahead": st.ground_runs[0], "redraws_in_frame": st.ground_runs[1], "last_tiles": st.ground_runs[2], "last_works": st.ground_runs[3] });
    // [r34-wild] Rock formations.
    v["render"]["rocks"] = json!({ "formations": st.rocks[0], "pieces": st.rocks[1], "far_pieces": st.rocks[2], "tiles": st.rocks[3], "placements": st.rock_runs[0], "scans": st.rock_runs[1], "kinds": st.rock_kinds.iter().map(|(k, n)| (k.clone(), json!(n))).collect::<serde_json::Map<String, serde_json::Value>>(), "samples": st.rock_samples.iter().map(|(k, p)| json!({ "kind": k, "at": p })).collect::<Vec<_>>() });
    // [r19-wild] Forests and wild animals.
    v["render"]["forest"] = json!({ "plants": st.forest[0], "tiles": st.forest[1], "animals": st.wildlife, "drawn": { "animal_meshes": st.animals_drawn[0], "animal_triangles": st.animals_drawn[1] }, "undergrowth": { "clumps": st.undergrowth[0], "triangles": st.undergrowth[1] } });
    // [r46-trees] Every plant of the city.
    let p = st.plants;
    v["render"]["plants"] = json!({ "groves": p.groves, "plants": p.plants, "near": p.near, "drawn": { "meshes": p.drawn, "triangles": p.triangles }, "models": st.tree_book.0, "pages": st.tree_book.1, "megabytes": round(st.tree_book.2) });
    // [r18-power] The outage icons drawn last frame.
    v["render"]["outage_icons"] = crate::ui::power_alert::icons_json();
    // [r24-cursor] The one box beside the pointer last frame: its source,
    // priority, title, lines and how many systems asked to show one.
    v["render"]["cursor_info"] = crate::ui::cursor_info::shown_json();
    v["render"]["people"] = json!({ "meshes": st.people_meshes, "mesh_cap": crate::render::PEOPLE_MESH_CAP, "visible": st.people_visible, "distinct_looks_visible": st.people_looks_visible, "built_total": st.people_built, "borrowed": st.people_borrowed, "materials": 1, "near": { "drawn": st.people_near, "closest": st.people_closest, "triangles": st.people_near_tris, "lent": st.people_near_lent, "meshes": st.people_near_meshes, "built_total": st.people_near_built } });
    // The full alerts scan on every poll. Not cached: nothing cheap says
    // the world is unchanged (`step_sim` and other per-frame systems take
    // `Sim` mutably every frame, paused or not, so Bevy's change ticks
    // move each frame; the clock does not move when the player edits a
    // paused city), and a cache per sim hour would answer stale alerts.
    // The scan itself spells out ids only for the examples it keeps.
    v["alerts_top"] = report::alerts_json(&report::alerts(w), 5);
    // [districts] [tourism]
    let ts = &w.tourism;
    v["districts"] = json!(w.districts.list.len());
    v["tourism"] = json!({ "tourists": ts.count(), "attractiveness": round(ts.attractiveness), "arrivals_today": ts.stats.arrivals_today, "turned_away_today": ts.stats.turned_away_today, "spend_today": round(ts.stats.spend_today()), "tourist_tax_yesterday": round(ts.stats.tax_yesterday), "hotels": w.hotels().len() });
    // [bike-parking] racks, bikes locked up, bike and ride
    v["bike_parking"] = bike_parking_json(w);
    v["review_hint"] = json!("for a whole-city review call report (then map, history, list)");
    v
}

/// [r23-life] `status.life` (its own function: the status `json!` is at the macro recursion limit).
fn life_json(w: &nd_sim::World) -> serde_json::Value {
    json!({ "yesterday": w.society.life.yesterday, "total": w.society.life.total, "age_pyramid": w.age_pyramid(), "days_per_year": nd_sim::life::DAYS_PER_YEAR })
}
