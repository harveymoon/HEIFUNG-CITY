//! The parcel read-out beside the pointer while the Inspect tool is active.

use bevy_egui::egui;
use nd_sim::zoning::{point_in_polygon, polygon_area};
use nd_sim::Tier;

use super::neon;
use super::fmt::capitalise;
use crate::camera::Cursor;
use crate::sim::Sim;

/// A read-out of the parcel under the cursor, beside the pointer. The area
/// is not interactable, so egui never counts the pointer as over it and the
/// click still reaches the Inspect tool.
pub fn card(ctx: &egui::Context, sim: &Sim, cursor: &Cursor) {
    let (Some(ground), Some(pointer)) = (cursor.ground, ctx.pointer_latest_pos()) else { return };
    let w = &sim.world;
    let Some((lot_id, lot)) = w.lots.iter().find(|(_, l)| point_in_polygon(ground, &l.polygon)) else {
        // [events] Off the lots, on a street: its condition.
        super::nights::road_card(ctx, w, ground, pointer);
        return;
    };
    let building = lot.building.and_then(|b| w.buildings.get(b));
    let value = w.land_value.at(lot.center);
    // [access] Walking time to parks and nightlife, and what it is worth to homes.
    // [pt-walk] The lot's own (its walk nodes), not its land value cell's.
    let access = w.lot_walk_access(lot_id);
    let access_text = w.lot_access_text(lot_id);
    // [free-placement] Under a city building the ground is out of the zoning.
    let zone = if w.is_city_ground(lot) {
        "city ground, out of the zoning".to_string()
    } else {
        w.zones.get(lot.zone).map_or_else(|| "no zone".to_string(), |z| format!("{} zone of {:.0} m²", z.land_use.label(), polygon_area(&z.polygon).abs()))
    };
    let small = |t: String| egui::RichText::new(t).small();

    // Keep the card on screen: flip to the other side of the pointer near the edges.
    let size = egui::vec2(300.0, if building.is_some() { 120.0 } else { 110.0 } + if access.is_some() { 18.0 } else { 0.0 });
    let view = ctx.viewport_rect();
    let mut at = pointer + egui::vec2(18.0, 18.0);
    if at.x + size.x > view.right() {
        at.x = pointer.x - 18.0 - size.x;
    }
    if at.y + size.y > view.bottom() {
        at.y = pointer.y - 18.0 - size.y;
    }
    egui::Area::new(egui::Id::new("lot_hover_card")).order(egui::Order::Tooltip).interactable(false).fixed_pos(at).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_max_width(size.x);
            match building {
                Some(b) => {
                    neon(ui, &b.name);
                    ui.label(small(format!("{}  ·  {} tier  ·  {} floors{}", lot.building.map_or(b.land_use, |id| w.shown_use(id)).label(), b.tier.label(), b.floors, if b.is_derelict() { "  ·  dilapidated" } else { "" })));
                    ui.label(small(format!("homes {}/{}  ·  jobs {}/{}", b.households.len(), b.homes, b.workers.len(), b.jobs)));
                    if let Some(bz) = &b.business {
                        ui.label(small(format!("{}{}", bz.kind.label(), if bz.closed { "  (closed)" } else { "" })));
                    }
                }
                None => neon(ui, &ground_label(w, lot_id, lot)),
            }
            ui.label(small(format!("{}  ·  {zone}", lot.land_use.label())));
            ui.label(small(format!(
                "lot {:.0} m²  ·  land value {:.2} ({} tier land){}{}",
                lot.area(),
                value,
                Tier::for_land_value(value).label(),
                if lot.landlocked && !is_park(lot) { "  ·  landlocked" } else { "" },
                if lot.park.is_some() { "  ·  park" } else { "" }
            )));
            // [r15-lots] (F1) Why nothing can be built here.
            // [r23-backlots] Backland: whose it is and what for, or who next
            // door could take it in and why they have not, or that nothing
            // touches it and what would open it.
            if lot.building.is_none() && !is_park(lot) {
                let used = w.back_lot_use(lot_id).is_some();
                if let Some(why) = w.lot_landlocked_why(lot_id).filter(|_| !used) {
                    ui.label(small(if why.starts_with("backland") { "backland: no street or path along any edge, so nothing is built on it alone".to_string() } else { why.to_string() }));
                }
                if let Some(note) = cached_back_note(ctx, w, egui::Id::new(("back_lot_note", lot_id)), || w.back_lot_note(lot_id)) {
                    ui.label(small(note).color(egui::Color32::from_rgb(170, 220, 150)));
                }
            }
            if let Some(a) = access {
                ui.label(small(format!("{}  ·  {:+.2} for homes", access_text.clone().unwrap_or_else(|| a.describe()), a.value)));
            }
            // [r11-lot-memory] What stood here: the last two.
            for t in w.lot_history(lot_id).into_iter().take(2) {
                ui.label(small(t.line()).color(egui::Color32::from_rgb(190, 170, 140)));
            }
            // [pt-walk] Cut off from the rest of the city.
            for line in w.lot_link_warnings(lot_id) {
                ui.label(small(line).color(egui::Color32::from_rgb(255, 130, 80)));
            }
            // [waterfront] On the water: its frontage; a beach's state.
            if lot.shore.is_waterfront() && !lot.shore.beach {
                ui.label(small(format!("waterfront  ·  {:.0} m on the water", lot.shore.frontage)).color(egui::Color32::from_rgb(110, 200, 240)));
            }
            if let Some((_, s)) = w.beach_on(lot_id) {
                let line = match &s.note {
                    Some(n) if !s.access => small(format!("{} — {n}", s.name)).color(egui::Color32::from_rgb(255, 150, 90)),
                    Some(n) if !s.open => small(format!("{} — {n}", s.name)).color(egui::Color32::from_rgb(255, 110, 100)),
                    Some(n) => small(format!("{}: {n}", s.name)),
                    None => small(format!("{}: {} on the sand, {} swimming{}", s.name, s.visitors, s.swimmers, if s.crowded() { "  ·  crowded" } else { "" })).color(egui::Color32::from_rgb(240, 210, 140)),
                };
                ui.label(line);
            } else if lot.shore.beach {
                ui.label(small("public beach (being laid out)".to_string()));
            }
        });
    });
}

/// A lot zoned for a park is a park, laid out or not, even where no street
/// reaches it: parks are walked into, so "unusable" only describes landlocked
/// ground nobody has given a use.
/// [r23-backlots] A back-lot note (`World::back_lot_note`,
/// `World::parcel_back_note`: each scans the lots round the plot) worked
/// out once a game quarter-hour, or when a plot is bought or the lots
/// change, not every frame while the pointer rests on it.
pub(crate) fn cached_back_note(ctx: &egui::Context, w: &nd_sim::World, id: egui::Id, f: impl FnOnce() -> Option<String>) -> Option<String> {
    let stamp = ((w.clock.day() * 1440 + w.clock.minute_of_day()) / 15, w.estate.backlots.len(), w.lots.len());
    if let Some((s, note)) = ctx.data(|d| d.get_temp::<((u64, usize, usize), Option<String>)>(id)) {
        if s == stamp {
            return note;
        }
    }
    let note = f();
    ctx.data_mut(|d| d.insert_temp(id, (stamp, note.clone())));
    note
}

fn is_park(lot: &nd_sim::Lot) -> bool {
    lot.park.is_some() || lot.land_use == nd_sim::LandUse::Park
}

/// The card's title for a lot with no building on it.
fn ground_label(w: &nd_sim::World, id: nd_sim::LotId, lot: &nd_sim::Lot) -> String {
    // [r23-backlots] A neighbour's back plot.
    if let Some(r) = w.back_lot_use(id) {
        let by = w.buildings.get(r.by).map_or("", |b| b.name.as_str());
        return format!("{by}: {}", r.use_.label());
    }
    ground_kind(lot).to_string()
}

fn ground_kind(lot: &nd_sim::Lot) -> &'static str {
    if lot.shore.beach {
        "Public beach"
    } else if is_park(lot) {
        "Park"
    } else if lot.landlocked {
        // [r15-lots] (F1) a meadow now, not dead earth
        "Backland meadow"
    } else {
        "Vacant lot"
    }
}

/// [plant-groups] The Buildings tool's card beside the pointer: what the
/// picked building would be on the lot under it before the click. Plants
/// show their MW, cost and upkeep for this lot (solar and wind are sized
/// to it) and the Sunfield or Wind Park they would join; anything else its
/// cost; and why it cannot go, if it cannot.
pub fn build_card(ctx: &egui::Context, sim: &Sim, cursor: &Cursor, tools: &crate::tools::ToolState) {
    let what = tools.build_item();
    use nd_sim::Placeable;
    if matches!(what, Placeable::Toll(_)) {
        return;
    }
    let (Some(ground), Some(pointer)) = (cursor.ground, ctx.pointer_latest_pos()) else { return };
    let w = &sim.world;
    // [dock-access] Docks and rail pieces: no lot and no road needed; the
    // verdict says what it would lay to be joined up later.
    if let Some(v) = w.piece_verdict(what, ground) {
        let small = |t: String| egui::RichText::new(t).small();
        let mut lines = vec![small(format!("costs {:.0}  ·  {:.0}/day", what.cost(), what.upkeep()))];
        match v {
            Ok(note) => {
                lines.push(small(note).color(super::theme::GOOD_BRIGHT));
                lines.push(small("click to build".to_string()).color(super::theme::GOOD_BRIGHT));
            }
            Err(e) => lines.push(small(format!("cannot build: {e}")).color(egui::Color32::from_rgb(255, 120, 110))),
        }
        show_card(ctx, pointer, &format!("{} here", capitalise(&what.label())), lines);
        return;
    }
    // [plant-scale] Any lot, or the site on unzoned ground a click there
    // would make (`World::placement_site`), as the click sees it.
    // The site the tool worked out this frame while the pointer stays on
    // its parcel (joining unzoned parcels is the dear part).
    let key = w.parcels.at(ground).map(|i| (what, i, w.parcels.version, w.lots.len()));
    let site = match (&tools.build_site, key) {
        (Some((a, b, c, d, s)), Some(k)) if (*a, *b, *c, *d) == k => s.clone(),
        _ => w.placement_site(what, ground),
    };
    let Ok(site) = site else { return };
    let area = polygon_area(&site.outline).abs();
    let small = |t: String| egui::RichText::new(t).small();
    let good = super::theme::GOOD_BRIGHT;
    let bad = egui::Color32::from_rgb(255, 120, 110);
    let mut lines: Vec<egui::RichText> = Vec::new();
    let title;
    let problem;
    if let Placeable::Plant(k) = what {
        let Some(p) = w.plant_preview_site(k, &site) else { return };
        title = format!("{} on {:.0} m²{}", capitalise(k.label()), p.area, if site.lot.is_none() { " (unzoned)" } else { "" });
        let site_f = if p.site > 0.0 && (p.site - 1.0).abs() > 0.01 { format!("  ·  site {:.0}%", p.site * 100.0) } else { String::new() };
        lines.push(small(format!("{:.1} MW nameplate{site_f}  ·  costs {:.0}  ·  {:.0}/day", p.capacity_mw, p.cost, p.upkeep_per_day)));
        lines.push(small(format!("about {:.1} MW right now (weather, hour and site)", p.now_mw)).weak());
        if let Some(a) = k.reference_area() {
            let (_, top) = k.size_range();
            let capped = if p.scale >= top - 1e-3 && k.sized_when_built() { "  ·  its largest: the rest is yard" } else { "" };
            lines.push(small(format!("{:.2}× a standard {:.0} m² {}{capped}", p.scale, a, k.label())).weak());
        }
        if let Some(j) = &p.join {
            let name = j.joins.clone().unwrap_or_default();
            lines.push(small(format!("joins {name}: {} lots, {:.0} m², {:.0} MW together (+{:.0} MW)", j.members.len() + 1, j.area, j.capacity_mw, j.capacity_mw - j.before_mw)).color(good));
            if p.small_lot_joins {
                lines.push(small(format!("too small alone ({:.0} m² needed): allowed as part of {name}", k.min_area())).color(good));
            }
        }
        problem = p.problem;
    } else {
        title = format!("{} here", capitalise(&what.label()));
        lines.push(small(format!("costs {:.0}  ·  {:.0}/day  ·  lot {area:.0} m²", what.cost(), what.upkeep())));
        problem = w.site_problem(what, &site);
    }
    match &problem {
        Some(e) => lines.push(small(format!("cannot build: {e}")).color(bad)),
        None => lines.push(small("click to build".to_string()).color(good)),
    }
    show_card(ctx, pointer, &title, lines);
}

/// The card beside the pointer: a title and its lines.
fn show_card(ctx: &egui::Context, pointer: egui::Pos2, title: &str, lines: Vec<egui::RichText>) {
    let size = egui::vec2(300.0, 20.0 + 16.0 * lines.len() as f32);
    let view = ctx.viewport_rect();
    let mut at = pointer + egui::vec2(18.0, 18.0);
    if at.x + size.x > view.right() {
        at.x = pointer.x - 18.0 - size.x;
    }
    if at.y + size.y > view.bottom() {
        at.y = pointer.y - 18.0 - size.y;
    }
    egui::Area::new(egui::Id::new("build_hover_card")).order(egui::Order::Tooltip).interactable(false).fixed_pos(at).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_max_width(size.x);
            neon(ui, title);
            for l in lines {
                ui.label(l);
            }
        });
    });
}

/// [pt-ux] The Underground view's read-out: only what that view draws. A
/// metro station's platform (its lines, who is waiting), else a tunnel
/// piece; never the lots and buildings up on the surface, which the view
/// hides.
pub fn under_card(ctx: &egui::Context, sim: &Sim, cursor: &Cursor) {
    let (Some(ground), Some(pointer)) = (cursor.ground, ctx.pointer_latest_pos()) else { return };
    let w = &sim.world;
    let small = |t: String| egui::RichText::new(t).small();
    if let Some(s) = w.metro_stations().into_iter().find(|&s| w.metro_platform(s).is_some_and(|p| p.distance(ground) < nd_procgen::metro::PLATFORM_LEN * 0.5)) {
        let name = w.buildings.get(s).map_or_else(|| "Metro station".to_string(), |b| b.name.clone());
        let lines: Vec<&str> = w.subway.lines.values().filter(|l| l.index_of(s).is_some()).map(|l| l.name.as_str()).collect();
        let waiting = crate::metro_ux::waiting_by_station(w).get(&s).map_or(0, |v| v.len());
        let mut out = vec![small(if lines.is_empty() { "metro platform  ·  no line calls here yet".to_string() } else { format!("metro platform  ·  {}", lines.join(", ")) })];
        out.push(small(format!("{waiting} waiting on the platform")));
        show_card(ctx, pointer, &name, out);
        return;
    }
    if let Some(sid) = crate::road_select::pick(w, ground, crate::tools::Depth::Underground) {
        let seg = w.roads.segment(sid);
        let name = w.streets.of(sid).map_or_else(|| "Tunnel".to_string(), |s| s.name.clone());
        show_card(ctx, pointer, &name, vec![small(format!("{}  ·  {} lanes", if seg.tunnel { "tunnel" } else { "below ground" }, seg.lanes_fwd + seg.lanes_bwd))]);
    }
}
