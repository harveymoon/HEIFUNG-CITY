//! [r18-water] The inspector on a private boat: like a car's, for the
//! water: its name and kind, the owner, where it is kept, the trip it is
//! on (where to and what for), its speed in knots and heading.

use super::*;
use nd_sim::boats::BoatId;

use crate::ui::fmt::hhmm;

pub(super) fn card(ui: &mut egui::Ui, sim: &Sim, selection: &mut Selection, id: BoatId) {
    let w = &sim.world;
    let Some(b) = w.boats.boats.get(id) else {
        *selection = Selection::None;
        return;
    };
    crate::ui::card::title(ui, &b.name);
    let (l, _) = b.kind.size();
    ui.label(egui::RichText::new(format!("{}  ·  {:.0} m", capitalise(b.kind.label()), l)).weak());
    ui.label(capitalise(&crate::boat_select::doing(w, id)));
    let (kn, deg, point) = crate::boat_select::speed_heading(w, id, sim.frac());
    ui.horizontal(|ui| {
        figure(ui, "speed", format!("{kn:.0} kn"), IVORY);
        figure(ui, "heading", format!("{point} {deg:03.0}°"), IVORY);
        figure(ui, "trips", b.trips.to_string(), IVORY);
    });
    // [r18-eboats] An emergency boat: its unit, the call, the ETA and where
    // it lands.
    if b.mooring == nd_sim::boats::Mooring::Station {
        duty_card(ui, sim, selection, id);
        return;
    }
    if let Some(t) = &b.trip {
        section(ui, "TRIP");
        ui.label(format!("{} to {}", capitalise(t.purpose.label()), t.to));
        let km = t.length() / 1000.0;
        let back = match t.leg {
            nd_sim::boats::Leg::Back => "on the way back".to_string(),
            // [r23-islands] Works barges keep no turn-home deadline.
            _ if t.turn_by == u64::MAX => "goes back when done".to_string(),
            _ => format!("turns for home by {}", hhmm(t.turn_by)),
        };
        hint(ui, &format!("set out {}  ·  {km:.1} km out  ·  {back}", hhmm(t.started)));
        if let Some(p) = t.place.filter(|p| w.buildings.contains_key(*p)) {
            let name = w.buildings[p].name.clone();
            if ui.small_button(format!("Select {name}")).clicked() {
                *selection = Selection::Building(p);
            }
        }
    }
    // [r31-people] (PT31-28) Who is aboard (a boat never sails empty), or
    // its owner on the way to take it out.
    if !b.aboard.is_empty() {
        section(ui, "NOW ABOARD");
        let people: Vec<nd_sim::CitizenId> = b.aboard.iter().copied().filter(|c| w.citizens.contains_key(*c)).collect();
        crate::ui::portrait::grid(ui, w, &people, 6, selection);
    } else if let Some((c, _)) = b.boarding.filter(|(c, _)| w.citizens.contains_key(*c)) {
        section(ui, "GOING OUT");
        hint(ui, &format!("{} is on the way to the marina to take it out", w.citizens[c].name));
    }
    section(ui, "KEPT AT");
    ui.label(crate::boat_select::home_berth(w, id));
    if ui.small_button("Select the dock").on_hover_text("Where it is kept: the marina, or its owner's home").clicked() {
        *selection = Selection::Building(b.dock);
        return;
    }
    if let Some(hh) = w.households.get(b.owner) {
        section(ui, &format!("OWNED BY  ·  ${:.0} in the purse", hh.money));
        let people: Vec<nd_sim::CitizenId> = hh.members.iter().copied().filter(|c| w.citizens.contains_key(*c)).collect();
        crate::ui::portrait::grid(ui, w, &people, 6, selection);
    }
}

/// [r18-eboats] The pane of a police boat, fireboat or water ambulance:
/// the unit and its station, the call it is on, the ETA, the landing and
/// what the road (or the car ferry) would have taken.
fn duty_card(ui: &mut egui::Ui, sim: &Sim, selection: &mut Selection, id: BoatId) {
    let w = &sim.world;
    let Some(b) = w.boats.boats.get(id) else { return };
    section(ui, "UNIT");
    let station = w.buildings.get(b.dock).map_or_else(|| "its station".to_string(), |x| x.name.clone());
    ui.label(format!("{}, {station}", b.name));
    hint(ui, &format!("kept at {}  ·  {} calls", crate::boat_select::home_berth(w, id), b.trips));
    match &b.duty {
        None => {
            hint(ui, if w.crewed_units(b.dock) > 0 { "Ready: the dispatcher sends it when it beats the road (or the car ferry) to a call by 3 min or more." } else { "No crew on duty at the station: it stays tied up." });
        }
        Some(d) => {
            section(ui, if d.support { "HELPING AT" } else { "CALL" });
            ui.label(crate::boat_select::duty_call(w, id).unwrap_or_else(|| "a call".into()));
            if let Some(eta) = crate::boat_select::duty_eta(w, id) {
                ui.label(egui::RichText::new(eta).color(IVORY));
            }
            section(ui, "LANDING");
            let l = &d.landing;
            let how = match l.kind {
                nd_sim::boats::LandingKind::OffBuilding => "standing off it, monitors on the fire".to_string(),
                nd_sim::boats::LandingKind::Alongside => "alongside, monitors on the fire".to_string(),
                _ if l.ashore > nd_sim::boats::SMALL_UNIT_FROM => format!("then {:.0} m ashore on the small unit", l.ashore),
                _ => format!("then {:.0} m ashore on foot", l.ashore),
            };
            ui.label(&l.name);
            hint(ui, &how);
            if !d.support {
                let road = match d.road_minutes {
                    Some(m) => format!("The dispatcher reckoned {m:.0} min {}; the boat {} min.", d.road_way, d.eta.saturating_sub(d.sent)),
                    None => format!("By road: {}; the boat {} min.", d.road_way, d.eta.saturating_sub(d.sent)),
                };
                hint(ui, &road);
            }
            if let Some(bid) = w.services.incident(d.incident).map(|i| i.building).filter(|b| w.buildings.contains_key(*b)) {
                if ui.small_button("Select the call's building").clicked() {
                    *selection = Selection::Building(bid);
                    return;
                }
            }
        }
    }
    if ui.small_button("Select the station").clicked() {
        *selection = Selection::Building(b.dock);
    }
}
