//! The inspector: the selected building or vehicle in a window of its own
//! (a selected citizen opens the person pane instead), and the read-out
//! shared with it.

mod about;
mod air;
/// [r14-foodtrucks]
mod food_truck;
/// [r18-water] Private boats.
mod boat;
/// [r34-builders] Site machines: cranes, excavators, a clean-up's dig.
mod machine;
/// [airport] The airport card.
mod airport;
// [r34-offroad] The military base card.
mod military;
/// [r46-estates] The housing estate a block is part of.
mod housing;
mod bot;
/// [r14-builders] Builders and the builders' merchant.
mod builders;
/// [K34] Shipping containers.
mod boxes;
mod building;
mod site;
/// [r19-staff] Staff by role; a lorry's owner and driver.
mod staff;
mod unit;
mod vehicle;

use bevy_egui::egui;

use super::fmt::{self, capitalise};
use super::pane::tag;
use super::theme::GOOD;
use super::{hint, section, UiCtx, GOLD, IVORY, WARN};
use crate::assets::GameAssets;
use crate::sim::Sim;
use crate::tools::Selection;
use bot::bot;
use building::building;
use unit::unit;
use vehicle::{car, parked};
pub use vehicle::occupants;

/// The inspector window on a selected building or car, on the right where
/// the person pane opens too: [r27-panes] the side pane (`ui/card.rs`),
/// 440 points wide by default, its edges dragging it wider or narrower.
/// The actions (Follow, Zoom to, Flag) sit under a card's header where the
/// card places them, else at its foot. Closing it deselects.
pub fn window(ctx: &egui::Context, p: &mut UiCtx, content: egui::Rect) {
    if !matches!(*p.selection, Selection::Building(_) | Selection::Car(_) | Selection::Parked(_) | Selection::Bot(_) | Selection::Train(_) | Selection::Metro(_) | Selection::Unit(_) | Selection::Ship(_) | Selection::Drone(_) | Selection::Rv(_) | Selection::Box(_) | Selection::FoodTruck(_) | Selection::Boat(_) | Selection::Machine(_)) {
        return;
    }
    let mut open = true;
    let sel = *p.selection;
    let acted = std::cell::Cell::new(false);
    let (follow, fly, mode, flags) = (&mut *p.follow, &mut *p.fly, &mut *p.mode, &mut *p.flags);
    let mut act = |ui: &mut egui::Ui, sim: &Sim| {
        acted.set(true);
        // [camera] Follow it, or fly to it.
        super::follow::camera_buttons(ui, sim, sel, follow, fly, mode);
        if ui.button("Flag (F8)").on_hover_text("Flag for Claude: bookmark this with a note; the remote API's `flags` command lists it").clicked() {
            flags.want_flag = true;
        }
    };
    let (sim, selection, assets, tools) = (&mut *p.sim, &mut *p.selection, p.assets, &mut *p.tools);
    let mut message = None;
    let mut fly_to = None;
    super::card::show(ctx, "Inspector", content, &mut open, |ui| {
        show(ui, sim, selection, assets, &mut act);
        // [parks] (D5) A park: how kept, a clean-up, leave it wild.
        if let Selection::Building(id) = *selection {
            if let Some(m) = super::parks::inspector(ui, sim, id) {
                message = Some(m);
            }
        }
        // [dams] (H1) A hydro plant with no wall drawn: draw one.
        if let Selection::Building(id) = *selection {
            if sim.world.buildings.get(id).is_some_and(|b| b.plant == Some(nd_sim::PowerPlantKind::Hydro)) && sim.world.dams.wall_of(id).is_none() {
                let label = if sim.world.dams.is_pending(id) { "Draw its dam wall" } else { "Redraw its dam wall" };
                if ui.button(label).on_hover_text("Click the bank by the plant, then the far bank: the wall shows its size, cost and power as you go. A drawn wall takes the old dam's place.").clicked() {
                    tools.tool = crate::tools::Tool::Buildings;
                    tools.dam = Some(crate::tools::DamStep { plant: id, a: None });
                }
            }
        }
        // [ferry-routes] A click on a route flies to its far end.
        if let Some(at) = super::ferry::take_fly(ui.ctx()) {
            fly_to = Some(at);
        }
        // A card that did not place the actions has them at its foot.
        if !acted.get() && *selection == sel {
            ui.separator();
            super::card::actions(ui, |ui| act(ui, sim));
        }
    });
    if let Some(m) = message {
        p.flags.message = m;
    }
    if let Some(at) = fly_to {
        p.fly_to = Some(at);
    }
    if !open {
        *p.selection = Selection::None;
    }
}

fn show(ui: &mut egui::Ui, sim: &mut Sim, selection: &mut Selection, assets: &GameAssets, act: &mut dyn FnMut(&mut egui::Ui, &Sim)) {
    match *selection {
        Selection::Building(id) => {
            if !sim.world.buildings.contains_key(id) {
                *selection = Selection::None;
                return;
            }
            building(ui, sim, selection, assets, id, act);
            // [K34] A depot's boxes, or the boxes a Stacks home is built of.
            boxes::building_boxes(ui, sim, selection, id);
        }
        Selection::Car(id) => {
            car(ui, sim, selection, id, act);
            // [K34] The box on its trailer.
            boxes::truck_boxes(ui, sim, selection, id);
        }
        // [K34]
        Selection::Box(id) => boxes::card(ui, sim, selection, id),
        Selection::Bot(id) => bot(ui, &sim.world, selection, id),
        // [fire-scene]
        Selection::Unit(id) => unit(ui, sim, selection, assets, id),
        // [ferry-routes]
        Selection::Ship(id) => super::ferry::ship_card(ui, &sim.world, selection, id),
        // [train-inspect]
        Selection::Train(_) | Selection::Metro(_) => super::train::show(ui, &sim.world, selection, assets),
        Selection::Parked(vid) => parked(ui, sim, selection, vid),
        // [feat/pt-ux]
        Selection::Drone(id) => air::drone(ui, &sim.world, selection, id),
        Selection::Rv(seed) => air::rv(ui, sim, selection, seed),
        // [r14-foodtrucks]
        Selection::FoodTruck(id) => food_truck::card(ui, &sim.world, selection, id),
        // [r18-water]
        Selection::Boat(id) => boat::card(ui, sim, selection, id),
        // [r34-builders]
        Selection::Machine(m) => machine::card(ui, &sim.world, selection, m),
        // The window opens on the kinds above only (its guard); citizens
        // get the person pane, tolls and roads their own windows.
        Selection::None | Selection::Citizen(_) | Selection::Toll(_) | Selection::Road(_) => {}
    }
}

/// A figure with a weak caption above it, for a row of headline numbers.
fn figure(ui: &mut egui::Ui, caption: &str, value: String, col: egui::Color32) {
    ui.vertical(|ui| {
        ui.label(egui::RichText::new(caption).small().weak());
        ui.label(egui::RichText::new(value).color(col).strong());
    });
    ui.add_space(6.0);
}
