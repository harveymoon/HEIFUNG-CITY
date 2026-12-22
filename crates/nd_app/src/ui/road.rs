//! [road-inspect] The card on a selected street piece: what it is (street
//! name, kind, lanes each way, limit, length, level, one-way), its traffic
//! (on it now by kind, speed against the limit, congestion and the queue,
//! vehicles an hour and the last three days hour by hour), its decay (wear
//! and condition, what the rough surface does to drivers, wear a day and
//! days to the next condition, repair cost, its place in the crews' queue,
//! the last repair, Repair now) and what stands on it (toll booths,
//! crosswalks, bus stops, kerb parking).
//!
//! The figures are per piece: a street between two junctions is often
//! several pieces (every bend is one), and its traffic and wear differ
//! from piece to piece (a bus stop, a side lot's driveway, a bridge deck
//! wearing faster), so the card stays on the piece clicked and says where
//! it sits in its run, which is traced faintly on the map.
//!
//! In Inspect mode it is the inspector window; in Edit mode, with a road
//! picked for upgrading, a compact copy sits above the toolbar beside the
//! ROAD UPGRADE panel.

use bevy_egui::egui::{self, Color32, Stroke};

use super::theme::PLOT_BG;
use super::{hint, section, UiCtx, GOLD, IVORY, WARN};
use super::fmt::{capitalise, days_text, plural};
use crate::road_select::Card;
use crate::sim::Sim;
use crate::tools::{Selection, Tool};

const GOOD: Color32 = super::theme::GOOD_BRIGHT;
const FAIR: Color32 = Color32::from_rgb(230, 210, 110);
const BAD: Color32 = Color32::from_rgb(255, 150, 70);

/// The road card's window: the inspector's (same id, place and size) in
/// Inspect mode; a compact one over the toolbar in Edit mode. Closing it
/// deselects.
pub fn window(ctx: &egui::Context, p: &mut UiCtx, content: egui::Rect) {
    let Selection::Road(sid) = *p.selection else { return };
    let mut open = true;
    let mut msg = None;
    if p.tools.tool == Tool::Edit {
        // The road picked for upgrading was let go: so is its card.
        if p.tools.selected_gesture.is_none() {
            *p.selection = Selection::None;
            return;
        }
        egui::Window::new(egui::RichText::new("Road").color(GOLD).strong())
            .id(egui::Id::new("road_card_edit"))
            .open(&mut open)
            // Bottom right, just above the toolbar and its ROAD UPGRADE panel.
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .default_pos(egui::pos2(content.right() - 12.0, content.bottom() - 12.0))
            .default_width(340.0)
            .constrain_to(content)
            .max_height(content.height() - 24.0)
            .vscroll(true)
            .show(ctx, |ui| {
                msg = show(ui, p.sim, p.selection, sid, true);
            });
    } else {
        // [r27-panes] The side pane (`ui/card.rs`), as every card.
        super::card::show(ctx, "Road", content, &mut open, |ui| {
            msg = show(ui, p.sim, p.selection, sid, false);
            ui.separator();
            super::card::actions(ui, |ui| {
                super::follow::camera_buttons(ui, p.sim, *p.selection, p.follow, p.fly, p.mode);
                if ui.button("Flag (F8)").on_hover_text("Flag for Claude: bookmark this with a note; the remote API's `flags` command lists it").clicked() {
                    p.flags.want_flag = true;
                }
            });
        });
    }
    if let Some(m) = msg {
        p.tools.status = m;
    }
    if !open {
        *p.selection = Selection::None;
    }
}

/// The card. `compact` (Edit mode) leaves out the chart and the list of
/// what stands on it. Returns a message for the status line when Repair
/// now was pressed.
pub fn show(ui: &mut egui::Ui, sim: &mut Sim, selection: &mut Selection, sid: nd_sim::SegmentId, compact: bool) -> Option<String> {
    let Some(card) = Card::of(&sim.world, sid) else {
        *selection = Selection::None;
        return None;
    };
    let w = &sim.world;
    crate::ui::card::title(ui, &card.name);
    crate::ui::card::what(ui, &identity_line(&card));
    // [pt-walk] A piece of network cut off from the rest.
    for line in w.segment_link_warnings(sid) {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(&line).color(WARN).strong());
            if line.contains("pedestrian") {
                crate::map_layers::walk_networks_button(ui);
            }
        });
    }
    // [r34-offroad] A gravel road or dirt track: who drives it, paving it.
    if let Some(seg) = w.roads.try_segment(sid).filter(|s| s.is_track()) {
        let (surface, way) = (seg.surface, seg.way);
        section(ui, &surface.label().to_uppercase());
        hint(ui, &format!(
            "{} km/h and rough. Off-road vehicles only (4x4s, pickups, SUVs, farm and quarry lorries, tow trucks, emergency and military); other traffic goes round, except to a place on it. Only homes, works and campgrounds zone along it.{}",
            surface.speed_limit().map_or(0.0, |v| v * 3.6).round(),
            if surface == nd_sim::roads::WaySurface::Dirt && w.tracks_muddy() { " Mud now: slower still." } else { "" }
        ));
        if let Some(g) = way.map(nd_sim::GestureId) {
            let cost = w.pave_cost(g);
            if ui.button(format!("Pave into a street (${cost:.0})")).on_hover_text("Kerbs, pavements and asphalt along the whole way: every vehicle may use it and its lots may take any use.").clicked() {
                let msg = match sim.world.pave_way(g) {
                    Ok(m) => format!("{m}."),
                    Err(e) => format!("Not paved: {e}."),
                };
                return Some(msg);
            }
        }
    }
    // [r42-transit] The bus lane: the curb lane each way for the buses.
    if let Some(b) = sim.world.bus_lane_info(sid) {
        section(ui, "BUS LANE");
        let lines = if b.lines.is_empty() { "No bus line drives this street.".to_string() } else { format!("Buses: {}.", b.lines.join(", ")) };
        let text = if b.on { format!("The curb lane is the buses' ({:.0} m, both ways). Other traffic keeps out except to turn right or stop at the curb. {lines}", b.meters) } else { format!("The curb lane can be kept for buses along the whole street ({:.0} m, both ways): they pass the queues, and other traffic has a lane less. {lines}", b.meters) };
        hint(ui, &text);
        let label = if b.on { "Give the lane back to all traffic".to_string() } else { format!("Mark a bus lane (${:.0})", b.cost) };
        if ui.button(label).clicked() {
            return Some(match sim.world.set_bus_lane(b.way, !b.on) {
                Ok(m) => format!("{}.", capitalise(&m)),
                Err(e) => format!("No bus lane: {e}."),
            });
        }
    }
    let w = &sim.world;
    if card.run.len() > 1 {
        hint(ui, &format!("Piece {} of {} between junctions ({:.0} m in all; the rest traced faintly). Figures are for this piece.", card.run_index + 1, card.run.len(), card.run_length));
    }

    // Traffic now.
    section(ui, "TRAFFIC NOW");
    let n = &card.now;
    let mut kinds = Vec::new();
    for (k, one, many) in [(n.cars, "car", "cars"), (n.lorries, "lorry", "lorries"), (n.buses, "bus", "buses"), (n.sirens, "emergency or city vehicle", "emergency or city vehicles")] {
        if k > 0 {
            kinds.push(plural(k, one, many));
        }
    }
    let people = format!("{} and {}", plural(n.walkers, "walker", "walkers"), plural(n.bikes, "cyclist", "cyclists"));
    if !card.vehicles {
        // [K11] A footpath: its traffic is people.
        ui.label(format!("{people} on it"));
        hint(ui, "Walkers and cyclists only: no cars drive here.");
    } else {
        let vehicles = if kinds.is_empty() { "No vehicles on it".to_string() } else { format!("{} on it: {}", plural(n.vehicles(), "vehicle", "vehicles"), kinds.join(", ")) };
        ui.label(vehicles);
        if n.bikes + n.walkers > 0 {
            hint(ui, &format!("{people} along it and its pavements"));
        }
    }
    if n.vehicles() > 0 && card.limit > 0.0 {
        let cong = n.congestion();
        let col = match cong {
            "jammed" => WARN,
            "slow" => BAD,
            "busy" => FAIR,
            _ => GOOD,
        };
        ui.horizontal_wrapped(|ui| {
            // [r15-polish] Against the posted limit (the m/s "of 47" read oddly beside a 50 sign).
            ui.label(format!("Moving at {:.0} km/h, limit {:.0} ·", n.mean_speed * 3.6, nd_sim::road_traffic::posted_kmh(card.limit)));
            ui.label(egui::RichText::new(cong).color(col).strong()).on_hover_text("By the mean speed against what the road allows (the limit, less what a rough surface takes off): free-flowing over 75%, busy over 45%, slow under, jammed when most are standing in a queue as well.");
        });
        if n.queued > 0 {
            ui.label(egui::RichText::new(format!("{} queued, back {:.0} m from the end of the lane", plural(n.queued, "vehicle", "vehicles"), n.queue_m)).color(if n.queue_m > card.length * 0.6 { WARN } else { IVORY }));
        }
        hint(ui, &format!("{:.0} vehicles per lane-km", n.density()));
    }

    // Flow.
    let (this_hour, last_hour, today, yesterday) = card.flows();
    // [K11] No vehicle flow on a footpath: the grid counts only vehicles,
    // and its zeros read as "nobody uses it" with people on it.
    if card.vehicles {
        section(ui, "VEHICLE FLOW");
        egui::Grid::new(("road_flow", sid.0)).num_columns(4).spacing(egui::vec2(14.0, 2.0)).show(ui, |ui| {
            for h in ["this hour", "last hour", "today", "yesterday"] {
                ui.label(egui::RichText::new(h).small().weak());
            }
            ui.end_row();
            for v in [this_hour, last_hour, today, yesterday] {
                ui.label(egui::RichText::new(v.to_string()).strong());
            }
            ui.end_row();
        })
        .response
        .on_hover_text("Vehicles that drove onto this piece (both ways), counted as they come on.");
        if !compact {
            if let Some((h, c)) = card.peak() {
                hint(ui, &format!("Busiest hour of the last three days: {c} on day {}, {:02}:00", h / 24 + 1, h % 24));
            }
            hour_chart(ui, &card.hours, card.hour_now);
        }
    }

    // Decay.
    let mut repair = false;
    section(ui, "CONDITION");
    match &card.decay {
        None => hint(ui, "Not the city's to mend: paths, track, bored tunnels, highway carriageways and roads past the map edge are looked after by others (and do not wear here)."),
        Some(d) => {
            let col = match d.label {
                "good" => GOOD,
                "fair" => FAIR,
                "worn" => BAD,
                _ => WARN,
            };
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(capitalise(d.label)).color(col).strong());
                ui.label(format!("· {:.0}% worn", d.wear * 100.0));
            });
            wear_bar(ui, d.wear);
            if d.speed_factor < 0.999 {
                ui.label(egui::RichText::new(format!("Rough: drivers keep to {:.0}% of the limit; {:.1}x the crashes", d.speed_factor * 100.0, d.crash_factor)).color(BAD));
            } else {
                hint(ui, &format!("Smooth enough to drive at the limit (roughness starts at {:.0}% worn)", nd_sim::road_wear::ROUGH_FROM * 100.0));
            }
            let rate = format!("{:.2}% a day ({})", d.rate * 100.0, if d.rate_measured { "measured over the last whole day" } else { "reckoned from its age and yesterday's traffic" });
            let next = match d.next {
                Some((label, days)) => format!(" · {label} in about {}", days_text(days)),
                None if d.wear >= nd_sim::road_wear::CRUMBLING => " · crumbling: as bad as it gets".to_string(),
                None => String::new(),
            };
            hint(ui, &format!("Wears {rate}{next}"));
            ui.label(format!("Resurfacing it costs {:.0}", d.repair_cost));
            match d.queue_place {
                Some(k) => {
                    let funded = if d.funding <= 0.0 { " (the maintenance budget is cut: nobody comes)" } else { "" };
                    ui.label(format!("#{k} of {} in the crews' queue{funded}", d.queue_len)).on_hover_text(format!("Priority {:.2}: wear x (0.35 + 1.3 x land value {:.2}). Dear streets are seen first.", d.priority, d.land_value));
                }
                None => hint(ui, &format!("Not in the crews' queue: they come at {:.0}% worn ({} waiting)", nd_sim::road_wear::REPAIR_AT * 100.0, d.queue_len)),
            }
            let repaired = match d.repaired_day {
                Some(day) => format!("Last {} day {}{}", if d.repaired_whole { "resurfaced" } else { "patched" }, day + 1, if d.repaired_by_order { " (your order)" } else { " by the crews" }),
                None => "No repair seen since the record began".into(),
            };
            hint(ui, &repaired);
            let can = sim.world.economy.treasury >= d.repair_cost && d.wear >= 0.005;
            let tip = if d.wear < 0.005 { "Like new already".to_string() } else if can { format!("Send a crew now: {:.0} from the treasury, booked as road maintenance", d.repair_cost) } else { "The treasury cannot cover it".to_string() };
            repair = ui.add_enabled(can, egui::Button::new(format!("Repair now ({:.0})", d.repair_cost))).on_hover_text(tip.clone()).on_disabled_hover_text(tip).clicked();
        }
    }

    // [r5-layered] The ground under a raised road: its bays and what they
    // have become.
    if !compact {
        under_deck(ui, w, sid);
    }

    // [rail-crossing] A level crossing at either end.
    if !compact {
        let seg = w.roads.segment(sid);
        for node in [seg.a, seg.b] {
            if let Some(c) = w.level_crossings.at_node(node) {
                level_crossing(ui, w, c);
            }
        }
    }

    // What stands on it.
    if !compact {
        let mut on = Vec::new();
        for (_, name, price) in &card.tolls {
            on.push(format!("Toll: {name} ({price:.1} a car)"));
        }
        let (arms, zebras, buttons, bridges) = card.crossings;
        if arms + zebras > 0 {
            let mut c = Vec::new();
            if arms > 0 {
                c.push(plural(arms, "junction crosswalk", "junction crosswalks"));
            }
            if zebras > 0 {
                c.push(plural(zebras, "zebra", "zebras"));
            }
            if buttons > 0 {
                c.push(format!("{buttons} with push-button lights"));
            }
            if bridges > 0 {
                c.push(plural(bridges, "footbridge", "footbridges"));
            }
            on.push(format!("Crossings: {}", c.join(", ")));
        }
        if !card.bus_stops.is_empty() {
            on.push(format!("Bus stop of {}", card.bus_stops.join(", ")));
        }
        if card.kerb_parking {
            on.push(format!("Kerb parking: {} parked", card.kerb_parked));
        } else if w.roads.segment(sid).is_street() && card.kerb_parked == 0 {
            on.push("No kerb parking".into());
        }
        if !on.is_empty() {
            section(ui, "ON THIS PIECE");
            for line in on {
                ui.label(egui::RichText::new(line).small());
            }
        }
    }
    if repair {
        return Some(match sim.world.repair_road_now(sid) {
            Ok(cost) => format!("{} resurfaced for {cost:.0}.", card.name),
            Err(e) => format!("No repair: {e}."),
        });
    }
    None
}

/// [r5-layered] "Under the deck": the bays under this raised road (the
/// whole named street, or this piece), by use, and how busy they were.
fn under_deck(ui: &mut egui::Ui, w: &nd_sim::World, sid: nd_sim::SegmentId) {
    use nd_sim::undercroft::UnderUse;
    let name = w.streets.of(sid).map(|s| s.name.as_str()).unwrap_or("");
    let bays: Vec<&nd_sim::undercroft::Bay> = if name.is_empty() { w.bays_under(sid) } else { w.undercroft.bays.iter().filter(|b| b.under == name).collect() };
    if bays.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.label(egui::RichText::new("Under the deck").strong());
    let mut parts = Vec::new();
    for u in UnderUse::ALL {
        let n = bays.iter().filter(|b| b.use_ == u).count();
        if n > 0 {
            parts.push(format!("{n} {}", u.label()));
        }
    }
    ui.label(egui::RichText::new(format!("{} of sheltered ground: {}", plural(bays.len() as u32, "bay", "bays"), parts.join(", "))).small())
        .on_hover_text("The ground between the columns, under the deck, where nothing else stands. The blocks round it decide what it becomes: market stalls and hawkers where people live and work, lock-up workshops by a street on cheap land, a ball court for the young, a camp where people have nowhere to live. Households from nearby run the stalls.");
    let visits: u32 = bays.iter().map(|b| b.visits_yesterday).sum();
    let takings: f32 = bays.iter().map(|b| b.takings_yesterday).sum();
    let today: u32 = bays.iter().map(|b| b.visits_today).sum();
    if visits + today > 0 {
        ui.label(egui::RichText::new(format!("{visits} visits yesterday ({today} so far today), {takings:.0} taken by the stallholders")).small());
    }
    let low = bays.iter().map(|b| b.clearance).fold(f32::MAX, f32::min);
    hint(ui, &format!("Headroom under it: {low:.1} m and up"));
}

/// [rail-crossing] A level crossing's section: its guard, where it is in
/// its cycle, the trains coming and its counts.
fn level_crossing(ui: &mut egui::Ui, w: &nd_sim::World, c: &nd_sim::level_crossing::LevelCrossing) {
    use nd_sim::level_crossing::{CrossingGuard, CrossingPhase};
    section(ui, "LEVEL CROSSING");
    let guard = match c.guard {
        CrossingGuard::Barriers => "Half-barriers, flashing lights and a bell",
        CrossingGuard::Lights => "Flashing lights and a bell (no barriers on a street of two lanes or fewer)",
        CrossingGuard::Footpath => "Flashing lights and gates across the path",
    };
    hint(ui, guard);
    let arms = c.guard.has_arms();
    let (state, col) = match c.phase {
        CrossingPhase::Open => ("Open: lights out, traffic passes", GOOD),
        CrossingPhase::Warning => ("Lights flashing: a train is coming", FAIR),
        CrossingPhase::Lowering => (if arms { "Barriers coming down" } else { "Lights flashing: a train is coming" }, WARN),
        CrossingPhase::Closed => (if c.occupied { "Closed: a train is passing" } else { "Closed: the train is close" }, WARN),
        CrossingPhase::Raising => (if arms { "Barriers going up" } else { "Lights about to go out" }, FAIR),
    };
    ui.label(egui::RichText::new(state).color(col).strong());
    if c.shut() && (c.vehicles_waiting > 0 || c.people_waiting > 0) {
        hint(ui, &format!("{} and {} waiting, shut {:.0} s so far", plural(c.vehicles_waiting, "vehicle", "vehicles"), plural(c.people_waiting, "walker or cyclist", "walkers and cyclists"), c.closure_seconds));
    }
    if let Some(&(_, secs)) = w.trains_coming(c).first() {
        hint(ui, &format!("Next train in about {secs:.0} s"));
    }
    let now = w.clock.tick;
    ui.label(egui::RichText::new(format!("{} in the last hour, {:.1} an hour over the day, {} in all", plural(c.trains_last_hour(now) as u32, "train", "trains"), c.trains_per_hour(now), c.trains_total)).small());
    if c.closures > 0 {
        ui.label(egui::RichText::new(format!("Shut {:.0} s a time on average; vehicles wait {:.0} s on average ({} held)", c.average_closure(), c.average_wait(), c.vehicles_held)).small());
    }
    if c.trains_held > 0 {
        hint(ui, &format!("Trains slowed for it: {} (something was still on it, or the barriers were late)", c.trains_held));
    }
}

/// "Avenue · 2 + 2 lanes · 50 km/h · 120 m · at grade".
fn identity_line(c: &Card) -> String {
    let mut parts = vec![capitalise(c.kind)];
    match c.kind {
        "rail" => parts.push("single track".into()),
        "path" => parts.push("walkers and bikes".into()),
        _ if c.one_way => parts.push(format!("one-way, {}", plural((c.lanes_fwd + c.lanes_bwd) as u32, "lane", "lanes"))),
        _ => parts.push(format!("{} + {} lanes", c.lanes_fwd, c.lanes_bwd)),
    }
    if c.limit > 0.0 {
        parts.push(format!("{:.0} km/h", nd_sim::road_traffic::posted_kmh(c.limit)));
    }
    parts.push(format!("{:.0} m", c.length));
    parts.push(c.level.to_string());
    parts.join(" · ")
}

fn wear_bar(ui: &mut egui::Ui, wear: f32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(300.0), 8.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 2.0, PLOT_BG);
    let col = if wear >= nd_sim::road_wear::CRUMBLING { WARN } else if wear >= nd_sim::road_wear::WORN { BAD } else if wear >= nd_sim::road_wear::REPAIR_AT { FAIR } else { GOOD };
    p.rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(r.width() * wear.clamp(0.0, 1.0), r.height())), 2.0, col);
    for (at, _) in nd_sim::road_traffic::STEPS {
        let x = r.left() + r.width() * at;
        p.line_segment([egui::pos2(x, r.top()), egui::pos2(x, r.bottom())], Stroke::new(1.0, Color32::from_gray(120)));
    }
}

/// Bars of vehicles onto the piece each hour over the last three days (the
/// hour under way dimmed), midnights marked, the hour under the pointer
/// read out.
fn hour_chart(ui: &mut egui::Ui, hours: &[u16], hour_now: u32) {
    let (resp, painter) = ui.allocate_painter(egui::vec2(ui.available_width(), 90.0), egui::Sense::hover());
    let rect = resp.rect;
    painter.rect_filled(rect, 2.0, PLOT_BG);
    let small = crate::ui::theme::small();
    let tick = Color32::from_gray(170);
    let n = hours.len();
    if n == 0 || hours.iter().all(|&c| c == 0) {
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, "the chart fills in hour by hour", small, tick);
        return;
    }
    let max = hours.iter().copied().max().unwrap_or(1).max(1) as f32;
    let plot = egui::Rect::from_min_max(rect.min + egui::vec2(4.0, 13.0), rect.max - egui::vec2(4.0, 15.0));
    let bw = plot.width() / n as f32;
    // Absolute hour of the first bar (negative before the game began).
    let first = hour_now as i64 + 1 - n as i64;
    for (i, &c) in hours.iter().enumerate() {
        let h = first + i as i64;
        let x0 = plot.left() + i as f32 * bw;
        let fade = if i + 1 == n { 0.45 } else { 1.0 };
        if c > 0 {
            let r = egui::Rect::from_min_max(egui::pos2(x0 + 0.5, plot.bottom() - plot.height() * c as f32 / max), egui::pos2(x0 + bw - 0.5, plot.bottom()));
            painter.rect_filled(r, 0.0, GOLD.gamma_multiply(fade));
        }
        if h >= 0 && h % 24 == 0 {
            painter.line_segment([egui::pos2(x0, plot.top()), egui::pos2(x0, rect.bottom())], Stroke::new(1.0, Color32::from_gray(90)));
            painter.text(egui::pos2(x0 + 2.0, rect.bottom() - 1.0), egui::Align2::LEFT_BOTTOM, format!("day {}", h / 24 + 1), small.clone(), tick);
        }
    }
    painter.text(rect.left_top() + egui::vec2(4.0, 1.0), egui::Align2::LEFT_TOP, format!("{max:.0} an hour"), small.clone(), tick);
    painter.text(rect.right_top() + egui::vec2(-4.0, 1.0), egui::Align2::RIGHT_TOP, "last 72 h", small, tick);
    if let Some(pos) = resp.hover_pos() {
        let i = (((pos.x - plot.left()) / bw).floor().max(0.0) as usize).min(n - 1);
        let x0 = plot.left() + i as f32 * bw;
        painter.rect_stroke(egui::Rect::from_min_max(egui::pos2(x0, plot.top()), egui::pos2(x0 + bw, plot.bottom())), 0.0, Stroke::new(1.0, Color32::from_gray(150)), egui::StrokeKind::Inside);
        let h = (first + i as i64).max(0);
        let so_far = if i + 1 == n { ", so far" } else { "" };
        resp.on_hover_text(format!("Day {}, {:02}:00{so_far}\n{} vehicles onto it", h / 24 + 1, h % 24, hours[i]));
    }
}
