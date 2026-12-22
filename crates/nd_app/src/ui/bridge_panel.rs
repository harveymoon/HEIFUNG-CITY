//! [r42-bridges] The bridge a road being drawn crosses the water on: a
//! panel at the right of the map while the road crosses water, with every
//! kind, its price and which ships pass under it. The player picks one
//! before the road is laid; the game never does.

use bevy_egui::egui;
use nd_sim::bridges::{BridgeKind, BridgeOffer};

use super::{fmt, GOLD, IVORY, WARN};
use crate::tools::{RoadOffer, Tool, ToolState};

/// The panel, under the top bar (`top`: its bottom edge).
pub fn show(ctx: &egui::Context, tools: &mut ToolState, top: f32) {
    if tools.tool != Tool::Road || tools.roundabout || tools.interchange {
        return;
    }
    // (Also without a bridge to pick, where the water refuses the road.)
    let refused = |o: &RoadOffer| !o.wants_bridge && o.refusal.as_ref().is_some_and(|r| r.1.is_some());
    let Some(offer) = tools.offer.clone().filter(|o| !o.bridges.is_empty() || refused(o)) else { return };
    egui::Area::new(egui::Id::new("bridge_panel")).anchor(egui::Align2::RIGHT_TOP, egui::vec2(-10.0, top + 8.0)).show(ctx, |ui| {
        super::plan_bar::frame().show(ui, |ui| {
            ui.set_max_width(330.0);
            ui.label(egui::RichText::new(title(&offer)).strong().color(IVORY));
            if offer.wants_bridge {
                ui.label(egui::RichText::new("Pick the bridge, then lay the road (Enter or right-click)").small().strong().color(GOLD));
            }
            if !offer.bridges.is_empty() {
                if let Some(k) = kinds(ui, &offer.bridges, tools.bridge) {
                    tools.bridge = Some(k);
                }
            }
            ui.label(egui::RichText::new(cost_line(&offer, tools.bridge)).small().color(IVORY));
            if let Some((why, _)) = offer.refusal.filter(|_| !offer.wants_bridge) {
                ui.label(egui::RichText::new(format!("! Cannot be built: {why}.")).small().color(WARN));
            }
            if offer.wants_bridge {
                ui.label(egui::RichText::new("Or go under: set the points 8 m down (Level, tunnel).").small().weak());
            }
        });
    });
}

fn title(offer: &RoadOffer) -> String {
    let water: f32 = offer.crossings.iter().sum();
    match offer.crossings.len() {
        0 => "The water is in the way".into(),
        1 => format!("Bridge over {water:.0} m of water"),
        n => format!("{n} bridges over {water:.0} m of water"),
    }
}

/// The whole road's price, with the cheapest bridge while none is picked.
fn cost_line(offer: &RoadOffer, picked: Option<BridgeKind>) -> String {
    let from = picked.is_none() && !offer.bridges.is_empty();
    format!("{} {}", if from { "The road costs from" } else { "The road costs" }, offer.cost.line())
}

/// Every kind in a row of its own, the simple ones first: the one clicked.
/// One that does not fit is grayed, with why on hover.
pub fn kinds(ui: &mut egui::Ui, offers: &[BridgeOffer], picked: Option<BridgeKind>) -> Option<BridgeKind> {
    let mut out = None;
    for (simple, head) in [(true, "SIMPLE"), (false, "SPECIAL")] {
        ui.label(egui::RichText::new(head).small().weak());
        for o in offers.iter().filter(|o| o.kind.simple() == simple) {
            match &o.unfit {
                None => {
                    let text = format!("{}   {}", o.kind.label(), fmt::money(o.price.into()));
                    let tip = format!("{}\nClear span {:.0} m, {:.0} m of room over the water: {}.", o.kind.hint(), o.span, o.room, o.ships());
                    if ui.selectable_label(picked == Some(o.kind), text).on_hover_text(tip).clicked() {
                        out = Some(o.kind);
                    }
                }
                Some(why) => {
                    ui.add_enabled(false, egui::Button::selectable(false, o.kind.label())).on_disabled_hover_text(format!("{}\nNot here: {why}.", o.kind.hint()));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel's words: how much water, and "from" while none is picked.
    #[test]
    fn the_panel_says_what_is_still_to_be_picked() {
        let girder = BridgeOffer { kind: BridgeKind::Girder, price: 9000.0, span: 28.0, room: 5.6, unfit: None };
        let offer = RoadOffer { crossings: vec![380.4], bridges: vec![girder], ..Default::default() };
        assert_eq!(title(&offer), "Bridge over 380 m of water");
        assert_eq!(title(&RoadOffer { crossings: vec![100.0, 50.0], ..Default::default() }), "2 bridges over 150 m of water");
        assert!(cost_line(&offer, None).starts_with("The road costs from"));
        assert!(!cost_line(&offer, Some(BridgeKind::Truss)).contains("from"));
        // A tunnel that breaks out: nothing to pick, only what is wrong.
        let tunnel = RoadOffer { refusal: Some(("the tunnel is up at the ground".into(), None)), ..Default::default() };
        assert_eq!(title(&tunnel), "The water is in the way");
        assert!(!cost_line(&tunnel, None).contains("from"));
    }
}
