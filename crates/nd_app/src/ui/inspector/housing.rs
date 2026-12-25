//! [r46-estates] The housing estate a building is a block of: who builds it
//! and how far they are, how its homes sell, how it is doing, its other
//! blocks, and the city's two ways out of one that stands still or empty
//! (`nd_sim::housing`, `world/housing/money.rs`).

use super::*;
use crate::ui::card::{self, Fact};
use crate::ui::fmt::money;
use nd_sim::housing::HousingState;

/// What the player asked for, answered on the next frame.
#[derive(Clone, Copy, Default)]
enum Ask {
    #[default]
    Finish,
    PullDown,
}

fn key(generation: u64, id: nd_sim::BuildingId) -> egui::Id {
    egui::Id::new(("inspector_housing", generation, id))
}

/// Do what a button of the section asked for last frame.
pub(super) fn answer(ui: &egui::Ui, sim: &mut Sim, id: nd_sim::BuildingId) {
    let at = key(sim.generation, id);
    let Some(ask) = ui.ctx().data_mut(|d| d.remove_temp::<Ask>(at)) else { return };
    let Some((estate, ..)) = sim.world.housing_of(id) else { return };
    let done = match ask {
        Ask::Finish => sim.world.finish_housing_by_city(estate),
        Ask::PullDown => sim.world.pull_down_housing(estate),
    };
    let said = done.unwrap_or_else(|e| format!("not done: {e}"));
    ui.ctx().data_mut(|d| d.insert_temp(at.with("said"), said));
}

/// The section; returns the block clicked in its row of blocks.
pub(super) fn section(ui: &mut egui::Ui, w: &nd_sim::World, generation: u64, id: nd_sim::BuildingId) -> Option<nd_sim::BuildingId> {
    let (estate, e, plot) = w.housing_of(id)?;
    let empty = w.housing_stands_empty(e);
    let trouble = empty || e.state == HousingState::Stopped;
    let mut pick = None;
    card::section(ui, "building", "housing", "Housing estate", &format!("{}  ·  {}", e.name, e.block_label(plot.no)), true, |ui| {
        let doing = capitalise(&w.housing_doing(e));
        if trouble {
            card::alert(ui, &doing, WARN);
        } else {
            card::line(ui, &doing);
        }
        let (stand, lived) = w.housing_lived_in(e);
        let sales = &e.sales;
        let firm = e.before.as_ref().map_or(e.firm.clone(), |b| format!("{}, who took it over from {b}", e.firm));
        let mut rows = vec![Fact::new("Estate", format!("{}  ·  {}", e.name, e.block_label(plot.no))), Fact::new("Developer", firm)];
        rows.push(Fact::new("Phase", match e.state {
            HousingState::Clearing => "the ground is being cleared".to_string(),
            HousingState::Finished => format!("{} built", e.design.plan.count(e.blocks_left())),
            _ => format!("{} of {}", e.phase + 1, e.phases()),
        }));
        let homes = e.homes_left();
        let lately = if sales.pace >= 0.05 && sales.sold < homes { format!("  ·  {:.0} a day lately", sales.pace.max(1.0)) } else { String::new() };
        rows.push(Fact::new("Homes sold", format!("{} of {homes}{lately}  ·  {} each", sales.sold.min(homes), money(sales.price as f64))).hover("Homes are sold before they are built, and that money pays for the next phase. How fast they sell follows from the homes the town wants, the price, and how the first phases went."));
        if stand > 0 {
            rows.push(Fact::new("Lived in", format!("{lived} of the {stand} homes that stand")));
        }
        if !sales.buyers.is_empty() {
            let n = sales.buyers.len();
            rows.push(Fact::new("Waiting", format!("{n} famil{} of the town {} paid and wait{} for the keys", if n == 1 { "y" } else { "ies" }, if n == 1 { "has" } else { "have" }, if n == 1 { "s" } else { "" })));
        }
        if e.state != HousingState::Finished {
            rows.push(Fact::new("Its books", format!("{} in the account  ·  {} owed to the bank", money(sales.money), money(sales.loan))));
        }
        if sales.city >= 1.0 {
            rows.push(Fact::new("The city", format!("put in {}, paid back first as its homes sell", money(sales.city))));
        }
        card::facts(ui, "housing", rows);
        // The other blocks, each a click away.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.label(egui::RichText::new(if e.design.plan.is_house() { "Houses" } else { "Blocks" }).small().color(card::CAPTION));
            for (i, b) in e.blocks.iter().enumerate() {
                let Some(bid) = b.building else { continue };
                let site = w.buildings.get(bid).and_then(|b| b.construction.as_ref());
                let (col, what) = match site {
                    None => (GOOD, "stands"),
                    Some(c) if c.held && e.state == HousingState::Stopped => (WARN, "stands still"),
                    Some(c) if c.held => (card::CAPTION, "waits for its phase"),
                    Some(_) => (GOLD, "goes up"),
                };
                if ui.add_enabled(bid != id, egui::Button::new(egui::RichText::new(format!("{}", i + 1)).small().color(col))).on_hover_text(what).clicked() {
                    pick = Some(bid);
                }
            }
        });
        // The city's two ways out.
        let (finish, clear) = (w.housing_finish_price(estate), w.housing_clear_price(estate));
        let at = key(generation, id);
        if finish.is_some() || clear.is_some() {
            card::actions(ui, |ui| {
                let has = w.economy.treasury as f64;
                if let Some(p) = finish {
                    if ui.add_enabled(has >= p, egui::Button::new(format!("Pay to finish it: {}", money(p)))).on_hover_text("The city puts down a tenth of what is still to build and a bank carries the rest. The cranes turn again, the families who paid get their homes, and what the other homes sell for comes back to the city first.").clicked() {
                        ui.ctx().data_mut(|d| d.insert_temp(at, Ask::Finish));
                    }
                }
                if let Some(p) = clear {
                    let armed = ui.ctx().data(|d| d.get_temp::<bool>(at.with("sure"))).unwrap_or(false);
                    let what = if armed { format!("Yes, pull it down for {}", money(p)) } else { format!("Pull it down: {}", money(p)) };
                    if ui.add_enabled(has >= p, egui::Button::new(egui::RichText::new(what).color(WARN))).on_hover_text("Every block nobody lives in comes down, the families who wait get their money back, and the plots go back to the market.").clicked() {
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(at.with("sure"), !armed);
                            if armed {
                                d.insert_temp(at, Ask::PullDown);
                            }
                        });
                    }
                    if armed && ui.button("Keep it").clicked() {
                        ui.ctx().data_mut(|d| d.insert_temp(at.with("sure"), false));
                    }
                }
            });
        }
        if let Some(said) = ui.ctx().data(|d| d.get_temp::<String>(at.with("said"))) {
            card::note(ui, &capitalise(&said));
        }
    });
    pick
}
