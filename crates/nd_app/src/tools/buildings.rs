//! The Buildings tool: what a click here would put down (worked out once
//! a frame for the panel, the outline and `render::plot_hover`), placing
//! it, and the preview of docks, toll booths, rail pieces and coverage.

use bevy::prelude::*;
use nd_sim::Vec2 as SVec2;

use super::input::Frame;
use super::{BuildHere, ToolState};
use crate::overlay::shapes::flat_at;
use crate::selection::Selection;
use crate::sim::Sim;
use crate::camera::Cursor;

/// The site under the pointer (or the remote pin) and a click.
pub(super) fn input(f: &Frame, sim: &mut Sim, tools: &mut ToolState, selection: &mut Selection) {
    // [dams] (H1) A hydro plant's second step: its wall.
    if let Some(step) = tools.dam {
        tools.build_here = None;
        dam_input(f, sim, tools, selection, step);
        return;
    }
    tools.dam_note = None;
    let Frame { click, ground, .. } = *f;
    // [free-placement] What a click here would do, for the cursor box, the
    // outline and the panel: any lot, or unzoned ground with road access.
    let what = tools.build_item();
    // [plot-hover] The remote API's pin stands in for the pointer.
    tools.build_here = tools.cursor_pin.or(ground).and_then(|p| cached_verdict(&sim.world, tools, what, p));
    // [airport] Shift-click: clear the streets across the site for it.
    if f.shift_click {
        if let (Some(p), nd_sim::Placeable::Airport(size)) = (ground, tools.build_item()) {
            let before = sim.world.economy.treasury;
            tools.status = match sim.world.place_airport_with(size, p, None, true) {
                Ok(id) => {
                    *selection = Selection::Building(id);
                    // [r19-feat1] A building site first.
                    let what = if sim.world.is_civic_site(id) { "placed as a building site" } else { "built" };
                    format!("{} {what} for {:.0}, the streets across its site cleared. Draw a road to its forecourt road if it is not joined up.", size.label(), before - sim.world.economy.treasury)
                }
                Err(e) => format!("Cannot build: {e}."),
            };
            return;
        }
    }
    if click {
        if let Some(p) = ground {
            let what = tools.build_item();
            // [tolls] A toll booth goes across the road, not on a lot.
            if let nd_sim::Placeable::Toll(size) = what {
                let before = sim.world.economy.treasury;
                tools.status = match sim.world.place_toll(p, size) {
                    Ok(id) => toll_note(&sim.world, id, before - sim.world.economy.treasury),
                    Err(e) => format!("Cannot build: {e}."),
                };
                return;
            }
            let before = sim.world.economy.treasury;
            tools.status = match sim.world.place_building(what, p) {
                Ok(id) => {
                    *selection = Selection::Building(id);
                    let paid = before - sim.world.economy.treasury;
                    // [dams] (H1) A hydro plant: now its wall.
                    if sim.world.buildings.get(id).is_some_and(|b| b.plant == Some(nd_sim::PowerPlantKind::Hydro)) {
                        let name = sim.world.buildings[id].name.clone();
                        sim.world.await_dam_wall(id);
                        tools.dam = Some(super::DamStep { plant: id, a: None });
                        site_note(&sim.world, id, format!("{name} built for {paid:.0}. Now its dam: click the bank by the plant, then the far bank (Esc: later)."))
                    } else {
                        placed_note(&sim.world, what, id, paid)
                    }
                }
                Err(e) => format!("Cannot build: {e}."),
            };
        }
    }
}

/// [dams] (H1) The dam wall step: the first click sets the bank by the
/// plant, the second the far bank and builds it; a right click takes the
/// first bank back. The wall under the pointer is read out live (length,
/// water spanned, cost, the power the plant would make).
fn dam_input(f: &Frame, sim: &mut Sim, tools: &mut ToolState, selection: &mut Selection, step: super::DamStep) {
    let w = &sim.world;
    let Some(name) = w.buildings.get(step.plant).map(|b| b.name.clone()) else {
        tools.dam = None;
        tools.dam_note = None;
        return;
    };
    if f.right_click && step.a.is_some() {
        tools.dam = Some(super::DamStep { a: None, ..step });
        return;
    }
    let at = tools.cursor_pin.or(f.ground);
    match (step.a, at) {
        (None, Some(p)) => {
            tools.dam_note = Some(match w.dam_end_problem(p) {
                Some(why) => (false, why),
                None => (true, format!("first bank here; then click the far bank (one end within {:.0} m of {name})", nd_sim::dams::DAM_NEAR_PLANT)),
            });
            if f.click && w.dam_end_problem(p).is_none() {
                tools.dam = Some(super::DamStep { a: Some(p), ..step });
            }
        }
        (Some(a), Some(p)) => {
            let plan = w.plan_dam_wall(step.plant, a, p);
            tools.dam_note = Some(match &plan {
                Ok(d) => (true, dam_readout(d)),
                Err(why) => (false, why.clone()),
            });
            if f.click {
                tools.status = dam_click(sim, tools, selection, step.plant, a, p);
            }
        }
        (_, None) => {}
    }
}

/// Build the wall from `a` to `b` for the step's plant: what to say.
pub(crate) fn dam_click(sim: &mut Sim, tools: &mut ToolState, selection: &mut Selection, plant: nd_sim::BuildingId, a: SVec2, b: SVec2) -> String {
    let name = sim.world.buildings.get(plant).map_or_else(String::new, |b| b.name.clone());
    match sim.world.build_dam_wall(plant, a, b) {
        Ok(d) => {
            tools.dam = None;
            tools.dam_note = None;
            *selection = Selection::Building(plant);
            format!("Dam wall of {name} built: {:.0} m for {:.0}, a footpath along its crest. About {:.1} MW expected.", d.length, d.cost, d.expected_mw)
        }
        Err(e) => format!("Cannot build the wall: {e}."),
    }
}

/// The live read-out of a wall: its size, cost and power.
pub(crate) fn dam_readout(d: &nd_sim::dams::DamPlan) -> String {
    format!("wall {:.0} m ({:.0} m of it over the water) · costs {:.0} · about {:.1} MW expected", d.length, d.span, d.cost, d.expected_mw)
}

/// [dams] The wall being drawn: the arch from the first bank to the
/// pointer, green when it can go, red when not, and the plant's reach.
fn draw_dam_preview(gizmos: &mut Gizmos, tools: &ToolState, step: super::DamStep, c: SVec2, sim: &Sim) {
    let w = &sim.world;
    let lift = |p: SVec2| Vec3::new(p.x, 1.2 + nd_procgen::drawn_ground::surface(w, p).max(nd_sim::landscape::BANK_HEIGHT), p.y);
    let ok = tools.dam_note.as_ref().is_some_and(|n| n.0);
    let col = if ok { Color::linear_rgb(0.3, 2.5, 0.6) } else { Color::linear_rgb(3.0, 0.2, 0.4) };
    let cyan = Color::linear_rgb(0.3, 2.0, 3.0);
    // Where one end must be: round the plant's lot.
    if let Some(lot) = w.buildings.get(step.plant).and_then(|b| w.lots.get(b.lot)) {
        let r = lot.polygon.iter().map(|p| p.distance(lot.center)).fold(0.0, f32::max) + nd_sim::dams::DAM_NEAR_PLANT;
        gizmos.circle(flat_at(lift(lot.center)), r, cyan.with_alpha(0.35));
    }
    match step.a {
        None => {
            gizmos.circle(flat_at(lift(c)), 4.0, col);
        }
        Some(a) => {
            let upstream = w.plan_dam_wall(step.plant, a, c).map(|d| d.upstream).unwrap_or(SVec2::ZERO);
            let bow = (a.distance(c) * 0.5 * 0.32).clamp(3.0, 22.0);
            let y = nd_sim::landscape::WATER_LEVEL + nd_sim::landscape::BRIDGE_CLEARANCE + 0.5;
            let pts: Vec<Vec3> = nd_sim::dams::crest_between(a, c, upstream, bow, 16).into_iter().map(|p| Vec3::new(p.x, y, p.y)).collect();
            gizmos.linestrip(pts, col);
            gizmos.circle(flat_at(lift(a)), 4.0, col);
            gizmos.circle(flat_at(lift(c)), 4.0, col);
        }
    }
}

/// The Buildings tool's preview: the lot under the cursor green or red,
/// the coverage radius round it for services (road distance; the ring is
/// the straight-line bound), and for rail pieces the footprint as placed.
pub(super) fn draw_build_preview(gizmos: &mut Gizmos, tools: &ToolState, cursor: &Cursor, sim: &Sim) {
    let Some(c) = tools.cursor_pin.filter(|_| tools.dam.is_some()).or(cursor.ground) else { return };
    if let Some(step) = tools.dam {
        draw_dam_preview(gizmos, tools, step, c, sim);
        return;
    }
    let w = &sim.world;
    let what = tools.build_item();
    let lift = |p: SVec2| Vec3::new(p.x, 0.8, p.y);
    let green = Color::linear_rgb(0.3, 2.5, 0.6);
    let red = Color::linear_rgb(3.0, 0.2, 0.4);
    if let nd_sim::Placeable::Dock(kind) = what {
        match w.plan_port(kind, c) {
            Ok(port) => {
                let mut pts: Vec<Vec3> = port.footprint().iter().map(|&p| lift(p)).collect();
                if let Some(&first) = pts.first() { pts.push(first); }
                gizmos.linestrip(pts, green);
                let [a, b] = port.pier;
                gizmos.line(lift(a), lift(b), Color::linear_rgb(3.0, 3.0, 3.0));
                // [dock-access] The access road it would lay, and its free end.
                let probe = port.front_mid() - port.seaward * nd_sim::rail::ROAD_GAP;
                if !w.roads.nearest_street(probe).is_some_and(|(_, _, q)| q.distance(probe) <= nd_sim::rail::ROAD_EDGE_FUSE) {
                    let [sa, sb] = w.dock_stub(&port);
                    let cyan = Color::linear_rgb(0.3, 2.0, 3.0);
                    gizmos.line(lift(sa), lift(sb), cyan);
                    gizmos.circle(flat_at(lift(sb)), 6.0, cyan);
                }
            }
            Err(_) => {
                gizmos.circle(flat_at(lift(c)), 12.0, red);
            }
        }
        return;
    }
    // [tolls] The booth line across the road where it would stand.
    if let nd_sim::Placeable::Toll(size) = what {
        match nd_sim::tolls::site(&w.roads, c, size) {
            Ok((sid, at, dir)) => {
                let hw = w.roads.segment(sid).half_width() + if size == nd_sim::tolls::TollSize::Plaza { 8.0 } else { 0.5 };
                let right = SVec2::new(-dir.y, dir.x);
                let y = |p: SVec2| Vec3::new(p.x, 1.0 + nd_procgen::drawn_ground::surface(w, p), p.y);
                let near = w.tolls.booths.iter().any(|b| b.pos.distance(at) < nd_sim::tolls::SPACING_M);
                // [toll-fit] Priced by the road it would stand on.
                let col = if near || w.economy.treasury < size.cost_for(w.roads.segment(sid).lanes()) { red } else { green };
                gizmos.line(y(at - right * hw), y(at + right * hw), col);
                for u in [-4.0f32, 4.0] {
                    gizmos.line(y(at + dir * u - right * hw), y(at + dir * u + right * hw), col.with_alpha(0.5));
                }
                let flare = size.flare().max(10.0);
                gizmos.line(y(at - dir * flare), y(at + dir * flare), col.with_alpha(0.4));
            }
            Err(_) => {
                gizmos.circle(flat_at(lift(c)), 6.0, red);
            }
        }
        return;
    }
    // [airport] Its runways and the approach surfaces off their ends.
    if let nd_sim::Placeable::Airport(size) = what {
        match airport_plan(w, size, c).plan {
            Ok(a) => {
                let y = |p: SVec2| Vec3::new(p.x, nd_procgen::drawn_ground::surface(w, p) + 1.5, p.y);
                for r in size.runways() {
                    let [p, q] = a.runway_ends(r);
                    gizmos.line(y(p), y(q), Color::linear_rgb(3.0, 3.0, 3.0));
                }
                let cyan = Color::linear_rgb(0.3, 2.0, 3.0);
                for quad in nd_sim::airport::approach_quads(size, a.center, a.along, 1500.0) {
                    let mut pts: Vec<Vec3> = quad.iter().map(|&p| y(p)).collect();
                    pts.push(pts[0]);
                    gizmos.linestrip(pts, cyan.with_alpha(0.5));
                }
                let [sa, sb] = a.forecourt();
                gizmos.line(y(sa), y(sb), cyan);
            }
            Err(_) => {
                gizmos.circle(flat_at(lift(c)), 30.0, red);
            }
        }
        return;
    }
    if let nd_sim::Placeable::Rail(kind) = what {
        let (f, _, _) = nd_sim::Facility::plan(kind, c, &w.roads);
        let fp = f.footprint();
        let blocked = w.piece_verdict(what, c).is_some_and(|v| v.is_err());
        let mut pts: Vec<Vec3> = fp.iter().map(|&p| lift(p)).collect();
        if let Some(&first) = pts.first() { pts.push(first); }
        gizmos.linestrip(pts, if blocked { red } else { green });
        return;
    }
    // [free-placement] The lot under the pointer, or the unzoned parcels a
    // lot would be made of (worked out once a frame in `tool_input`).
    // [plot-hover] Its outline and light wall are drawn by
    // `render::plot_hover`; here only the coverage rings.
    let Some(BuildHere { outline, .. }) = &tools.build_here else { return };
    if outline.len() < 3 {
        return;
    }
    let r = what.radius();
    if r > 0.0 {
        let centre = nd_sim::zoning::inner_center(outline);
        let col = Color::linear_rgb(0.4, 1.4, 2.4);
        gizmos.circle(flat_at(lift(centre)), r, col);
        gizmos.circle(flat_at(lift(centre)), (r - nd_sim::services::COVERAGE_FADE).max(1.0), col.with_alpha(0.5));
    }
}

/// [r24-cursor] The one verdict for `what` at `p`, as a click there would
/// see it: a dock or rail piece's own check, an airport fitted to the
/// ground, else the lot or unzoned site (`World::placement_site`) checked
/// by `site_problem`. None for a toll booth (its line across the road is
/// its preview). Uncached apart from the airport's fit: the remote API's
/// `tool {hover}` reply and the tests.
pub(crate) fn verdict_at(w: &nd_sim::World, what: nd_sim::Placeable, p: SVec2) -> Option<BuildHere> {
    use nd_sim::Placeable;
    match what {
        // [r34-offroad] The base: put behind the street clicked (its card
        // says where; `military {place, check}` in the remote API).
        Placeable::Toll(_) | Placeable::MilitaryBase => None,
        Placeable::Dock(_) | Placeable::Rail(_) => piece_here(w, what, p),
        Placeable::Airport(size) => Some(airport_here(w, size, airport_plan(w, size, p))),
        _ => Some(match w.placement_site(what, p) {
            Ok(site) => site_here(w, what, &site),
            Err(why) => BuildHere::refused(what, why),
        }),
    }
}

/// `verdict_at` for the tool, once a frame: the site is kept while the
/// pointer stays on its parcel (joining unzoned parcels is the dear part)
/// and its verdict while nothing it depends on changes.
fn cached_verdict(w: &nd_sim::World, tools: &mut ToolState, what: nd_sim::Placeable, p: SVec2) -> Option<BuildHere> {
    use nd_sim::Placeable;
    if matches!(what, Placeable::Toll(_) | Placeable::Dock(_) | Placeable::Rail(_) | Placeable::Airport(_) | Placeable::MilitaryBase) {
        return verdict_at(w, what, p);
    }
    let key = w.parcels.at(p).map(|i| (what, i, w.parcels.version, w.lots.len()));
    let cached = match (&tools.build_site, key) {
        (Some((a, b, c, d, site)), Some(k)) if (*a, *b, *c, *d) == k => Some(site.clone()),
        _ => None,
    };
    let site = cached.unwrap_or_else(|| w.placement_site(what, p));
    if let Some((a, b, c, d)) = key {
        tools.build_site = Some((a, b, c, d, site.clone()));
    }
    Some(match site {
        Ok(site) => {
            // Worked out again only when the site, the buildings or the
            // treasury move.
            let vkey = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (format!("{what:?}"), key.map(|k| (k.1, k.2, k.3)), site.lot, site.parcels.clone(), w.buildings.len(), w.economy.treasury.round() as i64, w.clock.tick / 60).hash(&mut h);
                h.finish()
            };
            let here = match &tools.build_verdict {
                Some((k, v)) if *k == vkey => v.clone(),
                _ => site_here(w, what, &site),
            };
            tools.build_verdict = Some((vkey, here.clone()));
            here
        }
        Err(why) => BuildHere::refused(what, why),
    })
}

/// [plant-scale] What a click on `site` would do: why not (`site_problem`,
/// as the click), or what it would be: a plant's MW, cost and upkeep for
/// this site and the Sunfield or Wind Park it would join
/// (`World::plant_preview_site`: the figures the click charges); anything
/// else its cost, upkeep and the site's area. The ground note follows.
pub(crate) fn site_here(w: &nd_sim::World, what: nd_sim::Placeable, site: &nd_sim::PlacementSite) -> BuildHere {
    use crate::ui::cursor_info::Line;
    use crate::ui::fmt::capitalise;
    if let Some(why) = w.site_problem(what, site) {
        return BuildHere { outline: site.outline.clone(), ..BuildHere::refused(what, why) };
    }
    let area = nd_sim::zoning::polygon_area(&site.outline).abs();
    let unzoned = if site.lot.is_none() { " (unzoned)" } else { "" };
    let mut lines = Vec::new();
    let title = match (what, what_plant(w, what, site)) {
        (nd_sim::Placeable::Plant(k), Some(p)) => {
            let site_f = if p.site > 0.0 && (p.site - 1.0).abs() > 0.01 { format!("  ·  site {:.0}%", p.site * 100.0) } else { String::new() };
            lines.push(Line::plain(format!("{} MW nameplate{site_f}  ·  costs {}  ·  {}/day", mw(p.capacity_mw), thousands(p.cost), thousands(p.upkeep_per_day))));
            lines.push(Line::weak(format!("about {} MW right now (weather, hour and site)", mw(p.now_mw))));
            if let Some(a) = k.reference_area() {
                let (_, top) = k.size_range();
                let capped = if p.scale >= top - 1e-3 && k.sized_when_built() { "  ·  its largest: the rest is yard" } else { "" };
                lines.push(Line::weak(format!("{:.2}× a standard {:.0} m² {}{capped}", p.scale, a, k.label())));
            }
            if let Some(j) = &p.join {
                let name = j.joins.clone().unwrap_or_default();
                lines.push(Line::good(format!("joins {name}: {} lots, {:.0} m², {} MW together (+{} MW)", j.members.len() + 1, j.area, mw(j.capacity_mw), mw(j.capacity_mw - j.before_mw))));
                if p.small_lot_joins {
                    lines.push(Line::good(format!("too small alone ({:.0} m² needed): allowed as part of {name}", k.min_area())));
                }
            }
            format!("{} on {:.0} m²{unzoned}", capitalise(k.label()), p.area)
        }
        _ => {
            lines.push(Line::plain(format!("costs {}  ·  {}/day  ·  site {area:.0} m²{unzoned}", thousands(what.cost_on(area)), thousands(what.upkeep()))));
            format!("{} here", capitalise(&what.label()))
        }
    };
    let note = site.note();
    if !note.is_empty() {
        lines.push(Line::weak(note));
    }
    // [r42-hkbugs] What it buys out, for how much, and who must move.
    if let Some(takes) = w.site_takes(site) {
        lines.push(Line::plain(takes));
    }
    BuildHere { ok: true, title, lines, outline: site.outline.clone() }
}

fn what_plant(w: &nd_sim::World, what: nd_sim::Placeable, site: &nd_sim::PlacementSite) -> Option<nd_sim::PlantPreview> {
    match what {
        nd_sim::Placeable::Plant(k) => w.plant_preview_site(k, site),
        _ => None,
    }
}

/// [airport] The airport fitted to the ground at the pointer: its cost
/// with the earthworks, its upkeep and its real footprint; or why not.
fn airport_here(w: &nd_sim::World, size: nd_sim::airport::AirportSize, fit: AirportFit) -> BuildHere {
    use crate::ui::cursor_info::Line;
    use crate::ui::fmt::capitalise;
    let what = nd_sim::Placeable::Airport(size);
    // [r42-hkbugs] What it buys out, for how much, and who must move.
    let takes = |a: &nd_sim::airport::Airport, clear: bool| w.takes_line(&w.airport_buy_outs(a, clear)).map(Line::plain);
    match fit.plan {
        Ok(a) => {
            let heading = a.along.y.atan2(a.along.x).to_degrees().rem_euclid(180.0);
            let fp = a.footprint();
            let area = nd_sim::zoning::polygon_area(&fp).abs();
            BuildHere {
                ok: true,
                title: format!("{} here", capitalise(&what.label())),
                lines: vec![
                    Line::plain(format!("costs {} ({} of it earthworks)  ·  {}/day  ·  site {} m²", thousands(size.cost() + a.earthwork_cost), thousands(a.earthwork_cost), thousands(size.upkeep_per_day()), thousands(area))),
                    Line::weak(format!("runways at {heading:.0}°, the ground levelled to {:.0} m", a.level)),
                ]
                .into_iter()
                .chain(takes(&a, false))
                .collect(),
                outline: fp,
            }
        }
        // [r42-hkbugs] (B11) Refused as it is: what it costs with the way
        // cleared, before the shift-click that charges it, or why not then.
        Err(why) => {
            let mut no = BuildHere::refused(what, why.clone());
            match fit.cleared {
                Some(Ok(a)) => {
                    no.lines.push(Line::plain(format!("shift-click clears the way for it: costs {} ({} of it earthworks and clearing)", thousands(size.cost() + a.earthwork_cost), thousands(a.earthwork_cost))));
                    no.lines.extend(takes(&a, true));
                }
                Some(Err(still)) if still != why => no.lines.push(Line::plain(format!("with the way cleared for it: {still}"))),
                _ => {}
            }
            no
        }
    }
}

/// [dock-access] Docks and rail pieces: no lot and no road needed; the
/// verdict says what it would lay to be joined up later.
fn piece_here(w: &nd_sim::World, what: nd_sim::Placeable, p: SVec2) -> Option<BuildHere> {
    use crate::ui::cursor_info::Line;
    use crate::ui::fmt::capitalise;
    Some(match w.piece_verdict(what, p)? {
        Ok(note) => BuildHere {
            ok: true,
            title: format!("{} here", capitalise(&what.label())),
            lines: vec![Line::plain(format!("costs {}  ·  {}/day", thousands(what.cost()), thousands(what.upkeep()))), Line::weak(note)],
            outline: Vec::new(),
        },
        Err(why) => BuildHere::refused(what, why),
    })
}

/// Megawatts to a tenth below ten, whole above.
fn mw(x: f32) -> String {
    if x.abs() < 10.0 { format!("{x:.1}") } else { format!("{x:.0}") }
}

/// A whole number with thousands separators: 21,600.
fn thousands(x: f32) -> String {
    crate::ui::fmt::thousands(x as f64)
}

/// [airport] How an airport fits at the pointer: as a click places it and,
/// where that is refused, as a shift-click does (the way cleared for it).
#[derive(Clone)]
struct AirportFit {
    plan: Result<nd_sim::airport::Airport, String>,
    cleared: Option<Result<nd_sim::airport::Airport, String>>,
}

/// [airport] `World::plan_airport` for the pointer, worked out again only
/// when it moves 10 m or the city under it changes (it tries every heading).
fn airport_plan(w: &nd_sim::World, size: nd_sim::airport::AirportSize, p: SVec2) -> AirportFit {
    use std::hash::{Hash, Hasher};
    static CACHE: std::sync::Mutex<Option<(u64, AirportFit)>> = std::sync::Mutex::new(None);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (size, (p.x / 10.0).round() as i32, (p.y / 10.0).round() as i32, w.buildings.len(), w.roads.version, w.lots.len(), w.airports.airports.len(), (w.economy.treasury / 1000.0) as i64).hash(&mut h);
    let key = h.finish();
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, r)) = cache.as_ref() {
        if *k == key {
            return r.clone();
        }
    }
    let plan = w.plan_airport(size, p, None);
    let cleared = plan.is_err().then(|| w.plan_airport_with(size, p, None, true));
    let r = AirportFit { plan, cleared };
    *cache = Some((key, r.clone()));
    r
}

/// [r37-app] (audit 11) What placing `what` as building `id` for `paid`
/// says, the one wording the Build tool and the remote `place` share: a
/// plant's MW and its park, a dock or station off the roads, an airport's
/// forecourt, then the building-site note.
pub(crate) fn placed_note(w: &nd_sim::World, what: nd_sim::Placeable, id: nd_sim::BuildingId, paid: f32) -> String {
    let note = match w.buildings.get(id).filter(|b| b.plant.is_some()) {
        // [clarity] Solar and wind are sized to their lot; [plant-groups]
        // the price is what was paid.
        Some(b) => {
            let mut s = format!("{} built: {:.1} MW for {:.0}; {:.0}/day to run.", what.label(), w.plant_capacity_mw(b), paid, w.plant_upkeep(b));
            if let Some(g) = w.plant_group_of(id) {
                let mw: f32 = g.members.iter().filter_map(|m| w.buildings.get(*m)).map(|m| w.plant_capacity_mw(m)).sum();
                s += &format!(" Part of {}: {} lots, {:.0} MW.", g.name, g.members.len(), mw);
            }
            s
        }
        // [dock-access] A dock or station off the roads says so.
        // (D7) Joined by a footpath only: what works and what needs a road.
        None if w.road_access(id) == Some(false) => match w.access_problem(id).or_else(|| w.access_note(id)) {
            Some(why) if w.footpath_only(id) == Some(true) => format!("{} built for {:.0}. It is {why}.", what.label(), paid),
            _ => format!("{} built for {:.0}. Not connected to the road network yet: draw a road to the marked end of its street stub.", what.label(), paid),
        },
        // [airport] Its forecourt road needs joining to the city.
        None if w.airports.by_building(id).is_some_and(|(_, a)| !a.road_connected) => format!("{} built for {:.0}. Not connected to the road network yet: draw a road to its forecourt road.", what.label(), paid),
        None => format!("{} built for {:.0}; {:.0}/day to run.", what.label(), paid, what.upkeep()),
    };
    // [r19-qa2] A site, not built yet ([r19-civic]).
    site_note(w, id, note)
}

/// [r37-app] (audit 11) What placing toll booth `id` for `paid` says, for
/// the tool and the remote API: priced by the lanes of its road
/// ([toll-fit]), so the figures are the booth's own, never a flat list price.
pub(crate) fn toll_note(w: &nd_sim::World, id: u32, paid: f32) -> String {
    match w.tolls.get(id) {
        Some(b) => format!(
            "{} across {} lanes built for {:.0}; {:.0}/day to run. Toll {:.1} a car, lorries double (set it in City Data, Economy, Taxes).",
            b.size.label(),
            b.paid_lanes,
            paid,
            b.upkeep_per_day(),
            b.price
        ),
        None => format!("toll booth built for {paid:.0}"),
    }
}

/// [r19-qa2] A placed city building starts as a building site
/// ([r19-civic]): its status says so, not "built".
pub(crate) fn site_note(world: &nd_sim::World, id: nd_sim::BuildingId, note: String) -> String {
    match world.buildings.get(id).and_then(|b| b.construction.as_ref()) {
        Some(c) => {
            let held = if world.builders_can_reach(id) { "" } else { " But builders can't reach it: its street is cut off from the city's roads (connectivity layer), so the site waits." };
            // [r19-fix7] GR7: an out-of-town firm works at 0.75 pace; with
            // no contract let yet, quote that pace when no builder is in town.
            let outside = match &c.contract {
                Some(_) => c.firm_pace(false) < 1.0,
                None => c.civic.is_some() && !world.buildings.keys().any(|b| world.is_contractor(b)),
            };
            let days = c.days / if outside { nd_sim::buildings::Construction::OUT_OF_TOWN_PACE } else { 1.0 };
            let slow = if outside { ", slower as no builder is in town" } else { "" };
            format!("{} Opens in about {:.1} days of work{slow} (Rush in the inspector).{held}", note.replacen(" built", " ordered, now a building site", 1), days)
        }
        None => note,
    }
}

#[cfg(test)]
mod tests {
    use nd_sim::{Vec2, World, WorldConfig};

    /// [r42-hkbugs] (B11) An airport refused for the street across its site
    /// says what clearing the way costs, and a shift-click charges that.
    #[test]
    fn a_refused_airport_says_what_the_shift_click_costs() {
        let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: nd_sim::LandscapeParams::flat(), ..WorldConfig::default() });
        w.economy.treasury = 5_000_000.0;
        w.add_road(&[Vec2::new(-700.0, 0.0), Vec2::new(700.0, 0.0)], 1, 1);
        let size = nd_sim::airport::AirportSize::Airfield;
        let here = super::verdict_at(&w, nd_sim::Placeable::Airport(size), Vec2::ZERO).expect("a verdict");
        assert!(!here.ok);
        let note = here.note();
        let before = w.economy.treasury;
        w.economy.treasury = 1_000.0;
        let poor = super::verdict_at(&w, nd_sim::Placeable::Airport(size), Vec2::ZERO).expect("a verdict").note();
        assert!(poor.contains("with the way cleared for it: the treasury has 1000"), "{poor}");
        w.economy.treasury = before;
        w.place_airport_with(size, Vec2::ZERO, None, true).expect("placed, the street cleared");
        let paid = super::thousands(before - w.economy.treasury);
        assert!(note.contains(&format!("shift-click clears the way for it: costs {paid} ")), "paid {paid}: {note}");
    }

    /// [r37-app] (audit 11) The tool and the remote API word a toll by what
    /// was paid on its road: a four-lane booth says 6,500 and 105 a day,
    /// not the old flat 4,000 and 60.
    #[test]
    fn a_toll_note_quotes_its_own_road() {
        let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: nd_sim::LandscapeParams::flat(), ..WorldConfig::default() });
        w.economy.treasury = 100_000.0;
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 2, 2);
        let before = w.economy.treasury;
        let id = w.place_toll(Vec2::ZERO, nd_sim::tolls::TollSize::Booth).unwrap();
        let note = super::toll_note(&w, id, before - w.economy.treasury);
        assert!(note.contains("across 4 lanes built for 6500; 105/day"), "{note}");
    }
}
