//! [r18-water] The inspector on a private boat: like a car's, for the
//! water: its name and kind, the owner, where it is kept, the trip it is
//! on (where to and what for), its speed in knots and heading.

use super::*;
use nd_sim::boats::BoatId;

fn hhmm(tick: u64) -> String {
    let m = tick % nd_sim::clock::MINUTES_PER_DAY;
    format!("{:02}:{:02}", m / 60, m % 60)
}

pub(super) fn card(ui: &mut egui::Ui, sim: &Sim, selection: &mut Selection, id: BoatId) {
    let w = &sim.world;
    let Some(b) = w.boats.boats.get(id) else {
        *selection = Selection::None;
        return;
    };
    neon(ui, &b.name);
    let (l, _) = b.kind.size();
    ui.label(egui::RichText::new(format!("{}  ·  {:.0} m", capitalise(b.kind.label()), l)).weak());
    ui.label(capitalise(&crate::boat_select::doing(w, id)));
    let (kn, deg, point) = crate::boat_select::speed_heading(w, id, sim.frac());
    ui.horizontal(|ui| {
        figure(ui, "speed", format!("{kn:.0} kn"), IVORY);
        figure(ui, "heading", format!("{point} {deg:03.0}°"), IVORY);
        figure(ui, "trips", b.trips.to_string(), IVORY);
    });
    if let Some(t) = &b.trip {
        section(ui, "TRIP");
        ui.label(format!("{} to {}", capitalise(t.purpose.label()), t.to));
        let km = t.length() / 1000.0;
        let back = match t.leg {
            nd_sim::boats::Leg::Back => "on the way back".to_string(),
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
