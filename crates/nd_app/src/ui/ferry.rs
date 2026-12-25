//! [ferry-routes] The inspector's ferry cards: a terminal's (or shipping
//! port's) routes, one row each with its colour, where it goes (click to
//! fly there), the boats on it, how often it runs, the next boat out and
//! the riders today; and the card for a selected ferry or freighter.

use bevy::math::Vec2;
use bevy_egui::egui;
use nd_sim::livery::Livery;
use nd_sim::world::ferry_routes::{LineEnd, LineKind};
use nd_sim::{BuildingId, World};

use super::{hint, section, WARN};
use crate::sim::Sim;
use crate::tools::Selection;

const FLY_KEY: &str = "ferry_route_fly";

/// Where a click on a route asked the camera to go, taken once (the
/// inspector window hands it to the camera).
pub fn take_fly(ctx: &egui::Context) -> Option<Vec2> {
    ctx.data_mut(|d| d.remove_temp::<[f32; 2]>(egui::Id::new(FLY_KEY))).map(|[x, y]| Vec2::new(x, y))
}

/// [r42-hkbugs] What the player has to put right before dock `id` runs,
/// built or still going up: a ferry pier people can walk to needs no road.
fn not_running(w: &World, id: BuildingId) -> Option<String> {
    let p = w.ports.port_of(id)?;
    if w.access_serves(id) == Some(false) {
        return Some(if p.walk_connected { "goods need a road to its street stub (a path is not enough)" } else { "join its street stub to the city's roads" }.to_string());
    }
    if p.kind.is_ferry() || p.reaches_elsewhere {
        return None;
    }
    // [r30-water] Which rule keeps the ships out.
    let rule = w.landscape.way_out_problem(p.berth).map_or(String::new(), |r| format!(" ({r})"));
    Some(format!("no ship can reach it from off the map{rule}"))
}

/// The FERRIES / SHIPPING LANE section of a dock's inspector.
pub fn dock_routes(ui: &mut egui::Ui, w: &World, id: BuildingId) {
    let Some(kind) = w.ports.kind_of(id).filter(|_| crate::ferry_select::is_route_dock(w, id)) else { return };
    let ferry = kind.is_ferry();
    section(ui, if ferry { "FERRY ROUTES" } else { "SHIPPING LANE" });
    if ferry {
        let towns = w.ferry_towns(id);
        let waiting = w.ports.boarding.get(&id).copied().unwrap_or(0);
        if towns.is_empty() {
            hint(ui, "its water does not reach the edge of the map, so no boats run off it");
        } else {
            hint(ui, &format!("{waiting} waiting to board for the towns off the map"));
        }
    }
    // [ferry-islands] Residents crossing to and from an island here.
    if ferry {
        let pier = w.citizens.values().filter(|c| matches!(c.activity, nd_sim::Activity::Waiting { .. }) && matches!(c.transit.map(|t| t.leg), Some(nd_sim::transit::TransitLeg::Ferry { board, .. }) if board == id)).count();
        let loads = w.ports.ferry_freight.iter().filter(|l| l.at == id).count();
        if let Some(k) = w.island_of(id) {
            let i = &w.connectivity.islands[k];
            hint(ui, &format!("on an island: {} buildings, {} live there, {} work there; reached only by ferry", i.buildings.len(), i.residents, i.workers));
        } else {
            let served: Vec<_> = w.connectivity.islands.iter().filter(|i| i.mainland.contains(&id)).collect();
            if !served.is_empty() {
                let (live, work): (u32, u32) = served.iter().fold((0, 0), |a, i| (a.0 + i.residents, a.1 + i.workers));
                let n = served.len();
                hint(ui, &format!("serves {} island{}: {live} live there, {work} work there", if n == 1 { "an".to_string() } else { n.to_string() }, if n == 1 { "" } else { "s" }));
            }
        }
        if pier > 0 || loads > 0 {
            hint(ui, &format!("{pier} on the pier for a crossing  ·  {loads} load{} waiting for the boat across", super::fmt::s(loads as u32)));
        }
        // [r18-ferries] The marshalling lanes for the car ferry.
        let cars = w.ports.car_queue.iter().filter(|q| q.at == id && !q.aboard && !q.is_unit()).count() as u32;
        let units = w.ports.car_queue.iter().filter(|q| q.at == id && !q.aboard && q.is_unit()).count() as u32;
        if cars > 0 || units > 0 {
            let deck = w.ports.kind_of(id).map_or(0, |k| k.car_deck());
            let mut t = format!("{cars} car{} in the lanes for the car ferry (a deck takes {deck})", super::fmt::s(cars));
            if units > 0 {
                t += &format!("  ·  {units} emergency unit{} waiting: boat at once", super::fmt::s(units));
            }
            hint(ui, &t);
        }
    }
    if w.ports.port_of(id).is_some_and(|p| p.site) {
        hint(ui, if ferry { "under construction: its boats start once it opens" } else { "under construction: ships call once it opens" });
    }
    if let Some(why) = not_running(w, id) {
        ui.label(egui::RichText::new(format!("not running: {why}")).color(WARN));
    }
    let (_, net) = crate::ferry_select::net(w);
    let infos = w.line_infos(&net, id);
    if infos.is_empty() {
        hint(ui, if ferry { "no routes: build another terminal on connected water, or one on water that reaches the edge of the map" } else { "no lane: the water here does not reach the edge of the map" });
        return;
    }
    // [r42-transit] The service: boats out of those it may run, how often,
    // and who it leaves behind.
    if let Some(p) = w.ports.port_of(id).filter(|_| ferry) {
        let t = p.schedule();
        let missed = p.timeline.totals(true).2;
        let gap = t.peak(nd_sim::timetable::Kind::Ferry);
        let how = if t.follow { "as often as its riders need" } else { "on its timetable" };
        let out = w.ports.ships.values().filter(|s| s.port == id).count();
        hint(ui, &format!("{out} of {} boats out  ·  every {gap} min at the busiest, {how} (the Lines window sets it)  ·  {:.0} locals left for the next boat  ·  {missed} gave up yesterday", w.ferry_fleet(id), p.left_behind));
    }
    let now = w.clock.tick;
    for i in &infos {
        let l = &net.lines[i.line];
        let col = crate::ferry_select::line_color32(l);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
            ui.painter().rect_filled(r.shrink(2.0), 3.0, col);
            let to = match i.end {
                LineEnd::Town(_) => format!("{} (off the map)", i.end_name),
                // [r19-qa2] The button adds the "to" ("to to the open sea").
                LineEnd::Elsewhere => "the open sea".to_string(),
                LineEnd::Terminal(_) => i.end_name.clone(),
            };
            let link = ui.add(egui::Button::new(egui::RichText::new(format!("to {to}")).color(col).strong()).frame(false)).on_hover_text("Fly the camera to the far end of this route");
            if link.clicked() {
                let at = [i.end_at.x, i.end_at.y];
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(FLY_KEY), at));
            }
            hint(ui, &format!("{:.1} km", i.length / 1000.0));
        });
        let boats = i.ships.len();
        let what = match i.kind {
            LineKind::Ferry => if boats == 1 { "ferry" } else { "ferries" },
            LineKind::Freight => if boats == 1 { "freighter" } else { "freighters" },
        };
        let mut line = format!("{boats} {what} on it");
        if !i.running {
            line += "  ·  not running";
        } else {
            if let Some(h) = i.headway {
                line += &format!("  ·  every ~{h} min");
            }
            match i.next_departure {
                Some(t) if t <= now + 1 => line += "  ·  next boat due now",
                Some(t) if t / 1440 != now / 1440 => line += &format!("  ·  next boat tomorrow {}", super::fmt::hhmm(t)),
                Some(t) => line += &format!("  ·  next boat {}", super::fmt::hhmm(t)),
                None if i.kind == LineKind::Ferry => line += "  ·  no boat from here soon",
                None => {}
            }
            // [r18-ferries] Called, extra or emergency, and who waits here.
            if i.next_departure.is_some() && i.next_why != nd_sim::world::ferry_routes::Sailing::Turn {
                line += &format!(" ({})", i.next_why.label());
            }
            if i.waiting + i.cars_waiting > 0 {
                line += &format!("  ·  {} waiting", i.waiting);
                if i.cars_waiting > 0 {
                    line += &format!(", {} car{}", i.cars_waiting, super::fmt::s(i.cars_waiting));
                }
            }
        }
        if i.kind == LineKind::Ferry {
            line += &format!("  ·  {} passengers today", i.passengers_today);
        }
        ui.label(egui::RichText::new(line).small());
    }
    hint(ui, "the routes are drawn on the map; others in the city are dimmed");
}

fn boats_key(generation: u64, id: BuildingId) -> egui::Id {
    egui::Id::new(("dock_boats", generation, id))
}

/// [r46-boats] Do what the player picked last frame in the BOATS section.
pub fn answer(ui: &egui::Ui, sim: &mut Sim, id: BuildingId) {
    if let Some(pick) = ui.ctx().data_mut(|d| d.remove_temp::<Option<Livery>>(boats_key(sim.generation, id))) {
        // (Only a dock that has boats of its own shows the picker.)
        let _ = sim.world.set_dock_livery(id, pick);
    }
}

/// The terminals placed before `id` with a line to it, whose look that line's
/// boats wear: name and look.
fn dressed_elsewhere(w: &World, id: BuildingId) -> Vec<(String, Livery)> {
    let (_, net) = crate::ferry_select::net(w);
    let first = net.lines.iter().filter(|l| l.to == LineEnd::Terminal(id)).map(|l| l.from);
    let mut out: Vec<(String, Livery)> = first.filter_map(|t| Some((w.buildings.get(t)?.name.clone(), w.dock_livery(t)))).collect();
    out.sort();
    out.dedup();
    out
}

/// [r46-boats] The BOATS section of a ferry terminal's or fishing port's
/// inspector: they look like its district, or as picked here.
pub fn dock_boats(ui: &mut egui::Ui, w: &World, generation: u64, id: BuildingId) {
    let Some(p) = w.ports.port_of(id).filter(|p| p.kind.is_ferry() || p.kind.is_fishing()) else { return };
    section(ui, "BOATS");
    let like = format!("like the district ({})", w.districts.livery_at(p.center).label());
    ui.horizontal(|ui| {
        ui.label("Boats");
        let mut pick = p.livery;
        egui::ComboBox::from_id_salt(("dock_boats", id)).width(190.0).selected_text(pick.map_or(like.clone(), |l| l.label().to_string())).show_ui(ui, |ui| {
            ui.selectable_value(&mut pick, None, &like);
            for l in Livery::ALL {
                ui.selectable_value(&mut pick, Some(l), l.label());
            }
        });
        if pick != p.livery {
            ui.ctx().data_mut(|d| d.insert_temp(boats_key(generation, id), pick));
        }
    });
    hint(ui, if p.kind.is_ferry() { "how its ferries are built and painted; a boat out on the water changes at its next call at a pier" } else { "how its fishing boats are built and painted; a boat out at sea changes once it is back" });
    for (name, l) in dressed_elsewhere(w, id) {
        hint(ui, &format!("the boats to {name} wear that terminal's look ({}): it was there first", l.label()));
    }
}

/// The card for a selected ferry or freighter.
pub fn ship_card(ui: &mut egui::Ui, w: &World, selection: &mut Selection, id: nd_sim::ports::ShipId) {
    let Some(s) = w.ports.ships.get(id) else {
        *selection = Selection::None;
        return;
    };
    crate::ui::card::title(ui, &crate::ferry_select::ship_title(w, id));
    ui.label(crate::ferry_select::ship_doing(w, id));
    match s.kind {
        nd_sim::ShipKind::Freighter => {
            ui.label(format!("{} load{} aboard  ·  {:.0} m long", s.cargo.len(), super::fmt::s(s.cargo.len()), s.length()));
        }
        _ => {
            let cap = w.ports.kind_of(s.port).map_or(nd_sim::ports::FERRY_CAPACITY, |k| k.ferry_capacity());
            ui.label(format!("{} passenger{} aboard of {}  ·  {:.0} m long", s.passengers, super::fmt::s(s.passengers), cap, s.length()));
            // [ferry-islands] Residents on a crossing of their own, and freight.
            if !s.riders.is_empty() || !s.cargo.is_empty() || s.cars > 0 {
                hint(ui, &format!("{} resident{} crossing  ·  {} car{} on deck  ·  {} load{} for the far side", s.riders.len(), super::fmt::s(s.riders.len() as u32), s.cars, super::fmt::s(s.cars), s.cargo.len(), super::fmt::s(s.cargo.len() as u32)));
            }
        }
    }
    let (_, net) = crate::ferry_select::net(w);
    if let Some(l) = net.of_ship(s).map(|i| &net.lines[i]) {
        let col = crate::ferry_select::line_color32(l);
        section(ui, "ROUTE");
        ui.label(egui::RichText::new(format!("{} - {}", w.buildings.get(l.from).map_or("?", |b| b.name.as_str()), w.line_end_name(l.from, l.to))).color(col).strong());
    }
    if let Some(b) = w.buildings.get(s.port) {
        if ui.small_button(format!("Select {}", b.name)).on_hover_text("Its home terminal, with all its routes").clicked() {
            *selection = Selection::Building(s.port);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_sim::PortKind;

    /// [r42-hkbugs] A pier people can walk to, still being built, has nothing
    /// for the player to put right (its card said goods need a road); one
    /// nobody can reach has, and a shipping port needs its road.
    #[test]
    fn a_pier_reached_on_foot_is_not_told_to_get_a_road() {
        let mut w = nd_sim::testkit::TestCity::new().treasury(5_000_000.0).build();
        let r = &w.landscape.rivers[0];
        let (p, seg) = (r.points[r.points.len() / 2], r.points.len() / 2 - 1);
        let (across, half) = (r.flow(seg).perp(), r.width * 0.5 + 18.0);
        let id = [1.0, -1.0].iter().find_map(|k| w.place_port(PortKind::FerryTerminal, p + across * *k * half).ok()).expect("a ferry terminal on the bank");
        let mut set = |kind: PortKind, walk: bool, site: bool| {
            let q = w.ports.ports.values_mut().find(|q| q.building == Some(id)).unwrap();
            (q.kind, q.road_connected, q.walk_connected, q.site) = (kind, false, walk, site);
            not_running(&w, id)
        };
        for site in [true, false] {
            assert_eq!(set(PortKind::FerryTerminal, true, site), None);
            assert!(set(PortKind::FerryTerminal, false, site).is_some_and(|s| s.contains("street stub")));
            assert!(set(PortKind::ShippingPort, true, site).is_some_and(|s| s.contains("goods need a road")));
        }
    }
}
