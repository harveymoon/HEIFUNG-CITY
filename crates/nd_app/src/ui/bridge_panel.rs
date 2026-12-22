//! [r42-bridges] The bridge a road crosses the water on: a panel at the
//! right of the map while a road being drawn (the Road tool) or a planned
//! one picked (the Edit tool) crosses water, with every kind, its price and
//! which ships pass under it. The player picks one before the road is laid;
//! the game never does.

use bevy_egui::egui;
use nd_sim::bridges::{BridgeKind, BridgeOffer};
use nd_sim::{GestureId, World};

use super::{fmt, GOLD, IVORY, WARN};
use crate::sim::Sim;
use crate::tools::{RoadOffer, Tool, ToolState};

/// The panel, under the top bar (`top`: its bottom edge).
pub fn show(ctx: &egui::Context, sim: &mut Sim, tools: &mut ToolState, top: f32) {
    match tools.tool {
        Tool::Road if !tools.roundabout && !tools.interchange => drawing(ctx, tools, top),
        Tool::Edit => {
            let Some(id) = tools.selected_gesture else { return };
            let Some(offer) = planned(ctx, &sim.world, id) else { return };
            let picked = sim.world.way_bridge(id);
            let mut click = None;
            frame(ctx, top, |ui| {
                ui.label(egui::RichText::new(title(&offer)).strong().color(IVORY));
                if picked.is_none() {
                    ui.label(egui::RichText::new("Pick the bridge of the road you selected").small().strong().color(GOLD));
                }
                click = kinds(ui, &offer.bridges, picked);
            });
            if let Some(kind) = click {
                tools.status = match sim.world.set_way_bridge(id, kind) {
                    Ok(()) => format!("It crosses the water on {}.", kind.noun()),
                    Err(why) => format!("Not changed: {why}."),
                };
            }
        }
        _ => {}
    }
}

/// The panel's width at the most, with its margins.
const WIDTH: f32 = 370.0;

fn frame(ctx: &egui::Context, top: f32, add: impl FnOnce(&mut egui::Ui)) {
    // Under the plan bar where a narrow window has that reach over here.
    let bar = egui::Id::new("plan_bar");
    let bar = ctx.memory(|m| m.areas().visible_last_frame(&egui::LayerId::new(egui::Order::Middle, bar)).then(|| m.area_rect(bar)).flatten());
    let top = bar.filter(|r| r.right() > ctx.viewport_rect().right() - WIDTH).map_or(top, |r| r.bottom());
    egui::Area::new(egui::Id::new("bridge_panel")).anchor(egui::Align2::RIGHT_TOP, egui::vec2(-10.0, top + 8.0)).show(ctx, |ui| {
        super::plan_bar::frame().show(ui, |ui| {
            ui.set_max_width(WIDTH - 40.0);
            add(ui);
        });
    });
}

/// For the road being drawn.
fn drawing(ctx: &egui::Context, tools: &mut ToolState, top: f32) {
    // (Also without a bridge to pick, where the water refuses the road.)
    let refused = |o: &RoadOffer| !o.wants_bridge && o.refusal.as_ref().is_some_and(|r| r.1.is_some());
    let Some(offer) = tools.offer.clone().filter(|o| !o.bridges.is_empty() || refused(o)) else { return };
    frame(ctx, top, |ui| {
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
}

/// The crossings of a planned road and the bridges it may stand on, worked
/// out once per plan. None for a road that crosses no water or is built
/// already.
pub fn planned(ctx: &egui::Context, w: &World, id: GestureId) -> Option<RoadOffer> {
    if w.landscape.is_flat() || w.bridges.spans.iter().any(|b| b.way == Some(id.0)) {
        return None;
    }
    let key = egui::Id::new("planned_bridges");
    let of = (id, w.plan_version);
    let cached = ctx.data(|d| d.get_temp::<((GestureId, u64), RoadOffer)>(key)).filter(|c| c.0 == of).map(|c| c.1);
    let offer = cached.unwrap_or_else(|| {
        let crossings = w.way_crossings(id);
        let offer = RoadOffer { crossings: crossings.iter().map(|c| c.len).collect(), bridges: nd_sim::bridges::offers_over(&crossings), ..Default::default() };
        ctx.data_mut(|d| d.insert_temp(key, (of, offer.clone())));
        offer
    });
    (!offer.bridges.is_empty()).then_some(offer)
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
