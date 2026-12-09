//! [r34-builders] The inspector on a site machine (`machine_select`): a
//! building site's tower crane (its type and height, the site and the
//! building going up, the contractor, the operator with a click through to
//! the person pane, what it is lifting now), a clean-up's excavator (the
//! job, how far on, the days left, the cost, the firm, its driver and
//! crew), and a clean-up's fenced dig (the same, for the whole job).

use super::*;
use crate::machine_select::{self as ms, SiteMachine};

pub(super) fn card(ui: &mut egui::Ui, w: &nd_sim::World, selection: &mut Selection, m: SiteMachine) {
    if !ms::alive(w, m) {
        *selection = Selection::None;
        return;
    }
    crate::ui::card::title(ui, &ms::title(w, m));
    match m {
        SiteMachine::Crane(b) => crane(ui, w, selection, b),
        SiteMachine::Excavator(j, k) => {
            let Some(job) = w.cleanups.iter().find(|x| x.id == j) else { return };
            ui.label(egui::RichText::new("Tracked excavator, 20 t class: 2.5 m wide on 600 mm shoes, a 5.7 m boom and 2.9 m stick, a 1 m³ toothed bucket.").weak());
            let driver = ms::digger_driver(w, job, k as usize);
            section(ui, "DRIVER");
            match driver.and_then(|d| w.citizens.get(d).map(|c| (d, c))) {
                Some((d, c)) => {
                    let up = job.anchor.is_some_and(|a| w.at_work_on(d, a));
                    ui.label(if up { format!("{} is in the cab, digging.", c.name) } else { format!("{} drives it; not on site now, so it stands still.", c.name) });
                    crate::ui::portrait::grid(ui, w, &[d], 1, selection);
                }
                None if job.contractor.is_none() => {
                    ui.label("A driver from the firm's own crew, from out of town.");
                }
                None => {
                    ui.label("Nobody on the crew to drive it: it stands by.");
                }
            }
            job_part(ui, w, selection, job, m);
        }
        SiteMachine::Cleanup(j) => {
            let Some(job) = w.cleanups.iter().find(|x| x.id == j) else { return };
            ui.label(egui::RichText::new(format!("Fenced and taped {:.0} m round: the stained ground dug out from the middle and hauled off, {} excavator{} on the front.", job.radius, ms::diggers(job.radius), if ms::diggers(job.radius) == 1 { "" } else { "s" })).weak());
            job_part(ui, w, selection, job, m);
        }
    }
}

/// A clean-up's progress, firm, cost and crew.
fn job_part(ui: &mut egui::Ui, w: &nd_sim::World, selection: &mut Selection, job: &nd_sim::world::CleanupJob, m: SiteMachine) {
    section(ui, "THE JOB");
    ui.label(ms::cleanup_doing(w, job));
    ui.horizontal(|ui| {
        figure(ui, "done", format!("{:.0}%", job.progress() * 100.0), IVORY);
        figure(ui, "days left", format!("{:.1}", job.days_left()), IVORY);
        figure(ui, "cost", format!("${:.0}", job.cost), IVORY);
        figure(ui, "dug out", format!("{:.0} m", job.dug_radius()), IVORY);
    });
    ui.label(egui::RichText::new(format!("Removing {:.1} cells' worth of contamination; working days at a full crew's pace (08:00-17:00).", job.amount)).weak());
    let (firm, yard) = ms::cleanup_firm(w, job);
    section(ui, "FIRM");
    ui.label(&firm);
    if let Some(y) = yard {
        if ui.small_button("Select the contractor").clicked() {
            *selection = Selection::Building(y);
            return;
        }
    }
    let crew = w.cleanup_crew(job.id);
    if !crew.is_empty() {
        section(ui, "CREW");
        crate::ui::portrait::grid(ui, w, &crew, 6, selection);
    }
    if !matches!(m, SiteMachine::Cleanup(_)) && ui.small_button("Select the whole dig").clicked() {
        *selection = Selection::Machine(SiteMachine::Cleanup(job.id));
    }
    hint(ui, "A clean-up is let as a building site is: to a contractor in town with a crew free, else to a firm from out of town (slower). Its crew dig in the working day; the dug ground is filled and seeded as each ring is done.");
}

fn crane(ui: &mut egui::Ui, w: &nd_sim::World, selection: &mut Selection, b: nd_sim::BuildingId) {
    let seen = ms::crane_seen(b);
    let Some(site) = w.buildings.get(b) else { return };
    match seen {
        Some(c) => {
            ui.label(egui::RichText::new(format!("Hammerhead tower crane: a {:.0} m jib and {:.0} m counter-jib, {:.0} m to the slewing ring.", c.jib, c.counter, c.top - w.surface_height(c.pos))).weak());
        }
        None => {
            ui.label(egui::RichText::new("Hammerhead tower crane.").weak());
        }
    }
    let running = w.crane_running(b);
    ui.label(if running { "Working." } else { "Standing still." });
    section(ui, "LIFTING NOW");
    ui.label(ms::crane_lifting(w, b));
    section(ui, "OPERATOR");
    match w.crane_operator(b).and_then(|o| w.citizens.get(o).map(|c| (o, c))) {
        Some((o, c)) => {
            let up = w.at_work_on(o, b);
            ui.label(if up { format!("{} is up in the cab (climbed up at the start of the shift).", c.name) } else { format!("{} drives it: not on site now, so the crane stands still.", c.name) });
            crate::ui::portrait::grid(ui, w, &[o], 1, selection);
        }
        None if site.construction.as_ref().and_then(|c| c.contract.as_ref()).is_some_and(|k| k.local().is_none()) => {
            ui.label("The firm's own driver, from out of town.");
        }
        None => {
            ui.label("No crew on the site: nobody to drive it.");
        }
    }
    section(ui, "THE SITE");
    let pct = site.construction.as_ref().map_or(0.0, |c| c.progress * 100.0);
    ui.label(format!("{}: {} floor{} going up, {:.0}% done.", site.name, site.floors, if site.floors == 1 { "" } else { "s" }, pct));
    if let Some((_, why)) = w.site_holdup(b) {
        ui.label(egui::RichText::new(why).weak());
    }
    if ui.small_button("Select the site").clicked() {
        *selection = Selection::Building(b);
        return;
    }
    if let Some((name, yard)) = w.site_builder(b) {
        section(ui, "CONTRACTOR");
        ui.label(if yard.is_some() { name } else { format!("{name} (from out of town)") });
        if let Some(y) = yard {
            if ui.small_button("Select the contractor").clicked() {
                *selection = Selection::Building(y);
            }
        }
    }
    hint(ui, "One of the site's crew drives the crane: up the mast at the start of the shift, down at the end. With nobody in the cab it stands still.");
}
