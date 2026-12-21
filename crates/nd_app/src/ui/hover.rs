//! The parcel read-out beside the pointer while the Inspect tool is active
//! ([r24-cursor] submitted to the one cursor box, `cursor_info`).

use bevy_egui::egui;
use nd_sim::zoning::{point_in_polygon, polygon_area};
use nd_sim::Tier;

use super::cursor_info::{submit, CursorInfo, Line, Priority, Tone};
use crate::sim::Sim;

/// A read-out of the parcel under the cursor, beside the pointer.
/// [r24-cursor] Submitted to the one cursor box (`cursor_info`), the
/// weakest of its kinds: a tool's verdict or an icon's tip wins over it.
/// `ground` is the pointer on the map, or the remote API's pin.
pub fn card(ctx: &egui::Context, sim: &Sim, ground: Option<nd_sim::Vec2>) {
    let Some(ground) = ground else { return };
    let w = &sim.world;
    let Some((lot_id, lot)) = w.lots.iter().find(|(_, l)| point_in_polygon(ground, &l.polygon)) else {
        // [events] Off the lots, on a street: its condition.
        super::nights::road_card(ctx, w, ground);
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
    let mut lines: Vec<Line> = Vec::new();
    let title = match building {
        Some(b) => {
            // [r30-junctions] (PT31-32) The storeys that stand, as the card.
            let shown = lot.building.filter(|_| b.construction.is_none() && b.demolition.is_none()).and_then(|id| sim.styles.style(id)).and_then(|s| nd_procgen::drawn_storeys(s, b.floors)).unwrap_or(b.floors);
            lines.push(Line::plain(format!("{}  ·  {} tier  ·  {} floors{}", lot.building.map_or(b.land_use, |id| w.shown_use(id)).label(), b.tier.label(), shown, if b.is_derelict() { "  ·  dilapidated" } else { "" })));
            lines.push(Line::plain(format!("homes {}/{}  ·  jobs {}/{}", b.households.len(), b.homes, b.workers.len(), b.jobs)));
            if let Some(bz) = &b.business() {
                lines.push(Line::plain(format!("{}{}", bz.kind.label(), if bz.closed { "  (closed)" } else { "" })));
            }
            b.name.clone()
        }
        None => ground_label(w, lot_id, lot),
    };
    lines.push(Line::plain(format!("{}  ·  {zone}", lot.land_use.label())));
    lines.push(Line::plain(format!(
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
            lines.push(Line::plain(if why.starts_with("backland") { "backland: no street or path along any edge, so nothing is built on it alone".to_string() } else { why.to_string() }));
        }
        if let Some(note) = cached_back_note(ctx, w, egui::Id::new(("back_lot_note", lot_id)), || w.back_lot_note(lot_id)) {
            lines.push(Line::new(note, Tone::Rgb(170, 220, 150)));
        }
        // [r42-density] Land for a tower that stands empty: why.
        if let Some(note) = cached_back_note(ctx, w, egui::Id::new(("tower_note", lot_id)), || w.tower_note(lot_id)) {
            lines.push(Line::new(note, Tone::Rgb(150, 200, 240)));
        }
    }
    if let Some(a) = access {
        lines.push(Line::plain(format!("{}  ·  {:+.2} for homes", access_text.clone().unwrap_or_else(|| a.describe()), a.value)));
    }
    // [r11-lot-memory] What stood here: the last two.
    for t in w.lot_history(lot_id).into_iter().take(2) {
        lines.push(Line::new(t.line(), Tone::Rgb(190, 170, 140)));
    }
    // [pt-walk] Cut off from the rest of the city.
    for line in w.lot_link_warnings(lot_id) {
        lines.push(Line::new(line, Tone::Rgb(255, 130, 80)));
    }
    // [waterfront] On the water: its frontage; a beach's state.
    if lot.shore.is_waterfront() && !lot.shore.beach {
        lines.push(Line::new(format!("waterfront  ·  {:.0} m on the water", lot.shore.frontage), Tone::Rgb(110, 200, 240)));
    }
    if let Some((_, s)) = w.beach_on(lot_id) {
        lines.push(match &s.note {
            Some(n) if !s.access => Line::new(format!("{} — {n}", s.name), Tone::Rgb(255, 150, 90)),
            Some(n) if !s.open => Line::new(format!("{} — {n}", s.name), Tone::Rgb(255, 110, 100)),
            Some(n) => Line::plain(format!("{}: {n}", s.name)),
            None => Line::new(format!("{}: {} on the sand, {} swimming{}", s.name, s.visitors, s.swimmers, if s.crowded() { "  ·  crowded" } else { "" }), Tone::Rgb(240, 210, 140)),
        });
    } else if lot.shore.beach {
        lines.push(Line::plain("public beach (being laid out)"));
    }
    submit(ctx, CursorInfo::new("inspect_lot", Priority::Inspect, title, lines));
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

/// [pt-ux] The Underground view's read-out: only what that view draws. A
/// metro station's platform (its lines, who is waiting), else a tunnel
/// piece; never the lots and buildings up on the surface, which the view
/// hides.
pub fn under_card(ctx: &egui::Context, sim: &Sim, ground: Option<nd_sim::Vec2>) {
    let Some(ground) = ground else { return };
    let w = &sim.world;
    let small = Line::plain;
    if let Some(s) = w.metro_stations().into_iter().find(|&s| w.metro_platform(s).is_some_and(|p| p.distance(ground) < nd_procgen::metro::PLATFORM_LEN * 0.5)) {
        let name = w.buildings.get(s).map_or_else(|| "Metro station".to_string(), |b| b.name.clone());
        let lines: Vec<&str> = w.subway.lines.values().filter(|l| l.index_of(s).is_some()).map(|l| l.name.as_str()).collect();
        let waiting = crate::metro_ux::waiting_by_station(w).get(&s).map_or(0, |v| v.len());
        let mut out = vec![small(if lines.is_empty() { "metro platform  ·  no line calls here yet".to_string() } else { format!("metro platform  ·  {}", lines.join(", ")) })];
        out.push(small(format!("{waiting} waiting on the platform")));
        submit(ctx, CursorInfo::new("inspect_underground", Priority::Inspect, name, out));
        return;
    }
    if let Some(sid) = crate::road_select::pick(w, ground, crate::tools::Depth::Underground) {
        let seg = w.roads.segment(sid);
        let name = w.streets.of(sid).map_or_else(|| "Tunnel".to_string(), |s| s.name.clone());
        submit(ctx, CursorInfo::new("inspect_underground", Priority::Inspect, name, vec![small(format!("{}  ·  {} lanes", if seg.tunnel { "tunnel" } else { "below ground" }, seg.lanes_fwd + seg.lanes_bwd))]));
    }
}
