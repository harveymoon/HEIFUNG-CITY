//! [r34-offroad] The inspector's military base card: its step and size,
//! jobs and staff, the fee, the noise, the motor pool and the Chinooks,
//! today's event and the books, and the Upgrade button (the step up is
//! made next frame with the world mutable, `building`).

use super::*;

/// The temp-data key of an upgrade asked for this frame.
pub(super) fn upgrade_key(generation: u64, id: nd_sim::BuildingId) -> egui::Id {
    egui::Id::new(("inspector_base_upgrade", generation, id))
}

pub(super) fn military_section(ui: &mut egui::Ui, w: &nd_sim::World, id: nd_sim::BuildingId, generation: u64) {
    let Some(r) = w.base_report() else { return };
    section(ui, "MILITARY BASE");
    ui.label(egui::RichText::new(format!("{}  ·  step {} of 4  ·  {:.0} × {:.0} m", r.step_name, r.step, r.size_m[0], r.size_m[1])).color(crate::ui::theme::SERVICE_BLUE));
    let row = |ui: &mut egui::Ui, k: &str, v: String| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(k).small().weak());
            ui.label(egui::RichText::new(v).small().color(IVORY));
        });
    };
    row(ui, "Civilian jobs", format!("{} of {} filled by townspeople (the forces pay them)", r.workers, r.jobs));
    row(ui, "Fee to the city", format!("${:.0} a day  ·  ${:.0} so far", r.fee_per_day, r.fee_total));
    row(ui, "Noise", format!("land value down by up to {:.2} within {:.0} m (homes feel it most)", r.noise_weight, r.noise_reach_m));
    row(ui, "Motor pool", format!("{} vehicles, {} out  ·  {} runs today, {} in all", r.fleet, r.vehicles_out, r.runs_today, r.runs_total));
    row(ui, "Chinooks", format!("{} on the pads, {} up", r.chinooks as usize - r.chinooks_up.min(r.chinooks as usize), r.chinooks_up));
    row(ui, "Today", r.event.to_string());
    row(ui, "So far", format!("{} convoys, {} exercises, {} flyovers", r.convoys_total, r.exercises_total, r.flyovers_total));
    hint(ui, "You do not run what goes on inside; you can only step it up.");
    match (r.upgrade_cost, r.next_step) {
        (Some(cost), Some(next)) => {
            let resp = ui.add_enabled(r.upgrade_problem.is_none(), egui::Button::new(format!("Upgrade to {next} (${cost:.0})"))).on_hover_text("Its ground grows back and sideways from the gate (what grew there is bought out); more jobs, a bigger fee, more vehicles and Chinooks, and more noise.");
            if resp.clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(upgrade_key(generation, id), true));
            }
            if let Some(takes) = &r.upgrade_takes {
                hint(ui, &format!("It {takes}."));
            }
            if let Some(why) = &r.upgrade_problem {
                ui.label(egui::RichText::new(format!("Cannot grow: {why}.")).small().color(WARN));
            }
        }
        _ => hint(ui, "At its last step."),
    }
    if let Some(msg) = ui.ctx().data(|d| d.get_temp::<String>(upgrade_key(generation, id).with("msg"))) {
        ui.label(egui::RichText::new(msg).small().color(IVORY));
    }
}
