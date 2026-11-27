//! [r19-staff] Job titles in the inspector: a workplace's staff by role
//! (posts filled and open) with the driver shortage holding its loads, and
//! a lorry's owner and driver.

use super::*;

/// STAFF: every role of the place's mix, filled of posts, and why its
/// loads wait when no driver is on shift. Folded when the list is long.
pub(super) fn staff_section(ui: &mut egui::Ui, w: &nd_sim::World, id: nd_sim::BuildingId, selection: &mut Selection) {
    let Some(b) = w.buildings.get(id) else { return };
    if b.jobs == 0 && b.workers.is_empty() {
        return;
    }
    let lines = w.staff_lines(id);
    if lines.is_empty() {
        return;
    }
    let open: u16 = lines.iter().map(|l| l.posts.saturating_sub(l.filled)).sum();
    section(ui, &format!("STAFF BY ROLE  ·  {} open", open));
    if let Some(why) = w.driver_shortage(id) {
        ui.label(egui::RichText::new(why).color(WARN));
    }
    let body = |ui: &mut egui::Ui| {
        for l in &lines {
            let col = if l.filled < l.posts { GOLD } else { IVORY };
            let text = if l.posts == 0 { format!("{}  ·  {} (beyond the posts)", l.role.label(), l.filled) } else { format!("{}  ·  {}/{}", l.role.label(), l.filled, l.posts) };
            ui.label(egui::RichText::new(text).small().color(col));
        }
    };
    if lines.len() > 6 {
        egui::CollapsingHeader::new(egui::RichText::new(format!("{} roles", lines.len())).small()).id_salt(("staff_roles", id)).show(ui, body);
    } else {
        body(ui);
    }
    // Its lorries out now, and who drives them.
    let out: Vec<(nd_sim::CarId, Option<nd_sim::CitizenId>)> = w.traffic.cars.iter().filter(|(_, c)| c.cargo.is_some_and(|g| g.from == id) && !c.bay).map(|(car, _)| (car, w.truck_driver(car))).collect();
    if !out.is_empty() {
        let crewed = out.iter().filter(|(_, d)| d.is_some()).count();
        hint(ui, &format!("{} lorr{} on the road  ·  {} with its own driver", out.len(), if out.len() == 1 { "y" } else { "ies" }, crewed));
        let drivers: Vec<nd_sim::CitizenId> = out.iter().filter_map(|(_, d)| *d).collect();
        if !drivers.is_empty() {
            crate::ui::portrait::grid(ui, w, &drivers, 18, selection);
        }
    }
}

/// OWNER and DRIVER of a lorry: the firm (a button that selects it), what
/// it is and its fleet; the driver's face and name (selects them), or the
/// agency driver standing in. True when the selection changed.
pub(super) fn truck_card(ui: &mut egui::Ui, w: &nd_sim::World, id: nd_sim::CarId, selection: &mut Selection) -> bool {
    let Some(o) = w.truck_owner(id) else { return false };
    let mut picked: Option<Selection> = None;
    section(ui, "OWNER");
    ui.horizontal_wrapped(|ui| {
        if ui.add(egui::Button::new(egui::RichText::new(&o.name).color(IVORY)).small()).on_hover_text("Select the firm").clicked() {
            picked = Some(Selection::Building(o.firm));
        }
        let company = o.company.as_ref().map(|c| format!("  ·  {c}")).unwrap_or_default();
        ui.label(egui::RichText::new(format!("{}{company}", o.kind)).small());
    });
    hint(ui, &format!("fleet: {} on the road, {} parked at lots  ·  drivers {}/{}", o.on_road, o.parked, o.drivers, o.driver_posts));
    section(ui, "DRIVER");
    match w.truck_driver(id).and_then(|c| w.citizens.get(c).map(|x| (c, x))) {
        Some((cid, c)) => {
            ui.horizontal(|ui| {
                let mut pick = crate::ui::portrait::button(ui, c, 40.0).clicked();
                ui.vertical(|ui| {
                    pick |= ui.add(egui::Label::new(egui::RichText::new(&c.name).color(IVORY).strong()).sense(egui::Sense::click())).on_hover_text("Select the driver").clicked();
                    ui.label(egui::RichText::new(w.job_title(cid).unwrap_or_default()).small());
                });
                if pick {
                    picked = Some(Selection::Citizen(cid));
                }
            });
        }
        None if w.truck_has_agency_driver(id) => {
            ui.label(egui::RichText::new(format!("an agency driver from out of town: {} had no driver of its own on shift", o.name)).small().color(GOLD));
        }
        None => {
            ui.label(egui::RichText::new("a haulier's driver").small().weak());
        }
    }
    match picked {
        Some(s) => {
            *selection = s;
            true
        }
        None => false,
    }
}
