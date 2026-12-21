//! The toolbar's sub-pane: one block of parameters per tool, shown for the
//! active tool only. The buttons that pick the tool live in `toolbar`.

use bevy_egui::egui;
use nd_sim::roads::RoadKind;
use nd_sim::{BuildCategory, Gesture, LandUse, Placeable, ServiceKind, Tier};

use super::help;
use super::{hint, icons, section, WARN};
use crate::sim::Sim;
use crate::tools::{EffectivePlan, Tool, ToolState, TransitMode, ZoneMode, BRUSH_MAX, BRUSH_MIN};

pub fn sub_pane(ui: &mut egui::Ui, sim: &mut Sim, tools: &mut ToolState, plan: &mut EffectivePlan) {
    match tools.tool {
        Tool::Road if tools.crosswalk => crosswalk(ui, sim, tools),
        Tool::Road => road(ui, tools),
        Tool::Zone => zone(ui, sim, tools),
        Tool::Edit => edit(ui, sim, tools, plan),
        Tool::Bulldoze => bulldoze(ui, sim, tools),
        // [r19-ui] One line; the full how-to stays on hover (and on the tool button).
        Tool::Inspect => {
            ui.label(egui::RichText::new(help::INSPECT_SHORT).small().weak()).on_hover_text(help::tool_hint(Tool::Inspect));
        }
        Tool::Transit => transit(ui, sim, tools),
        Tool::Rail => rail(ui, sim, tools),
        Tool::Buildings => buildings(ui, sim, tools),
        Tool::District => super::districts::sub_pane(ui, sim, tools),
    }
}

/// [dirty-industry] The Bulldoze tool: remove things, or clean up
/// contaminated ground over a circle (the hover label quotes the cost).
fn bulldoze(ui: &mut egui::Ui, sim: &mut Sim, tools: &mut ToolState) {
    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(!tools.cleanup, "Remove").on_hover_text("Roads, zones and the city's own buildings").clicked() {
            tools.cleanup = false;
        }
        if ui.selectable_label(tools.cleanup, "Clean up ground").on_hover_text("Send a crew to dig out contaminated ground, paid up front").clicked() {
            tools.cleanup = true;
        }
    });
    if !tools.cleanup {
        // [r25-roadfix] (A2) By piece unless asked: Whole road takes all of
        // the road clicked in one click.
        ui.checkbox(&mut tools.bulldoze_whole, "Whole road").on_hover_text("Off: a click takes the piece of road between the junctions either side of it (red), and a road with no junction along it asks for a second click. On: a click takes the whole road.");
        short_hint(ui, Tool::Bulldoze);
        return;
    }
    ui.add(egui::Slider::new(&mut tools.cleanup_radius, nd_sim::world::CLEANUP_MIN_RADIUS..=nd_sim::world::CLEANUP_MAX_RADIUS).step_by(5.0).suffix(" m").text("radius"));
    let w = &sim.world;
    if !w.cleanups.is_empty() {
        let jobs: Vec<String> = w.cleanups.iter().map(|j| format!("{:.0} m at ({:.0}, {:.0}) {:.0}%", j.radius, j.center.x, j.center.y, j.progress() * 100.0)).collect();
        hint(ui, &format!("Crews at work: {}", jobs.join(" · ")));
    }
    hint(ui, &format!("Click contaminated ground: a crew digs it out from the middle over 2 to 6 days, {:.0} per cell of full contamination, paid when sent. The pointer shows the area, the cost and the days (red when the ground is clean or the treasury short). The Contamination layer (K) shows where.", nd_sim::world::CLEANUP_COST));
}

/// [r27-crossings] The Crosswalk tool's options: what a click places, and
/// the undo of the last step.
fn crosswalk(ui: &mut egui::Ui, sim: &mut Sim, tools: &mut ToolState) {
    use nd_sim::junctions::CrossingUpgrade;
    ui.label(egui::RichText::new("Crosswalk").strong());
    ui.horizontal_wrapped(|ui| {
        for (u, name, tip) in [
            (CrossingUpgrade::None, "Zebra", "Painted stripes: drivers stop for someone in their lane"),
            (CrossingUpgrade::Button, "Push button", "A light the walkers call: traffic gets a red only when someone presses"),
            (CrossingUpgrade::Footbridge, "Footbridge", "Stairs and a deck over the street: nobody waits in the road"),
        ] {
            let cost = nd_sim::world::crosswalk_tool::ZEBRA_COST + u.cost();
            if ui.selectable_label(tools.crosswalk_kind == u, format!("{name} ${cost:.0}")).on_hover_text(tip).clicked() {
                tools.crosswalk_kind = u;
            }
        }
    });
    ui.label(egui::RichText::new(format!("{} placed in the city.", sim.world.crosswalks.placed.len())).small());
    if ui.add_enabled(sim.world.crosswalks.tool_undo.is_some(), egui::Button::new("Undo last crosswalk step")).clicked() {
        tools.status = match sim.world.undo_crosswalk() {
            Ok(m) => format!("Crosswalk {m}."),
            Err(e) => format!("Nothing undone: {e}."),
        };
    }
    hint(ui, "Click a street between junctions to place one. Drag a placed one to move it; click it to take it away. A junction's crosswalks are set in the Intersection editor.");
}

fn road(ui: &mut egui::Ui, tools: &mut ToolState) {
    // The preset (Path, Street, Avenue, Tunnel, Roundabout, ...) is picked in
    // the Build window's Roads or Rail section; these are its parameters.
    ui.label(egui::RichText::new(format!("Drawing: {}", road_label(tools))).strong());
    if tools.roundabout {
        ui.horizontal_wrapped(|ui| {
            let mut d = tools.ring_radius * 2.0;
            if ui.add(egui::Slider::new(&mut d, nd_sim::roads::RING_MIN_RADIUS * 2.0..=nd_sim::roads::RING_MAX_RADIUS * 2.0).step_by(2.0).suffix(" m").text("across [Ctrl+wheel]")).changed() {
                tools.set_ring_radius(d * 0.5);
            }
            ui.separator();
            for n in 1..=nd_sim::roads::RING_MAX_LANES {
                if ui.selectable_label(tools.ring_lanes == n, format!("{n} lane{}", super::fmt::s(n))).clicked() {
                    tools.ring_lanes = n;
                }
            }
        });
        hint(ui, help::ROAD_ROUNDABOUT);
        return;
    }
    // [interchange] The cross street's lanes and what would stop it.
    if tools.interchange {
        ui.horizontal_wrapped(|ui| {
            ui.label("cross street");
            for (f, b, name) in [(1u8, 1u8, "Lane"), (2, 2, "Street"), (3, 3, "Avenue")] {
                if ui.selectable_label(tools.lanes_fwd == f && tools.lanes_bwd == b, name).clicked() {
                    tools.lanes_fwd = f;
                    tools.lanes_bwd = b;
                }
            }
        });
        // [w1-roads] Which way the street passes the highway.
        ui.horizontal_wrapped(|ui| {
            use nd_sim::world::interchange::InterchangeLayout;
            ui.label("layout");
            for (l, name, tip) in [(InterchangeLayout::StreetUnder, "Street under", "The street stays at grade; the highway is lifted over it on a short deck"), (InterchangeLayout::StreetOver, "Street over", "The street crosses on a bridge over the highway; the ramps climb to it (the street must run about 170 m out each side)")] {
                if ui.selectable_label(tools.interchange_layout == l, name).on_hover_text(tip).clicked() {
                    tools.interchange_layout = l;
                }
            }
        });
        if let Some((why, at)) = &tools.interchange_refusal {
            ui.label(egui::RichText::new(format!("! Cannot be built: {why} (red pin at {:.0}, {:.0}).", at.x, at.y)).color(WARN).small());
        }
        hint(ui, help::ROAD_INTERCHANGE);
        return;
    }
    // [w1-roads] 1. A preset (also picked in the Build window) only sets
    // the dials below; it lights while the dials are just what it sets.
    // 2. Use, lanes and level are set on their own: the lanes never
    // change the Use (a 3-lane one-way Mixed street keeps its pavements).
    if tools.kind != RoadKind::Rail {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("1  Preset").small().strong());
            let ty = tools.road_type();
            for t in crate::tools::ROAD_TYPES {
                let Some((pk, pf, pb, _)) = crate::tools::preset_values(t) else { continue };
                if icons::selectable(ui, ty == t, t, |p, r, c| icons::road(p, r, pk, pf, pb, c)).on_hover_text(preset_hint(t)).clicked() {
                    tools.pick_type(t);
                }
            }
            if ty == "Custom" {
                ui.label(egui::RichText::new("custom").small().italics());
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("2  Use").small().strong());
            let now = tools.road_use();
            for u in nd_sim::roads::RoadUse::ALL {
                if ui.selectable_label(now == u, u.label()).on_hover_text(use_hint(u)).clicked() && now != u {
                    tools.set_use(u);
                }
            }
        });
    }
    // [r34-offroad] The surface: a gravel road or dirt track is cheap to keep, slow
    // and rough, for off-road vehicles only, and fronts only farms, homes,
    // works and campgrounds.
    if tools.kind == RoadKind::Street && !tools.car_only {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("    Surface").small().strong());
            for sf in nd_sim::roads::WaySurface::ALL {
                if ui.selectable_label(tools.surface == sf, sf.label()).on_hover_text(surface_hint(sf)).clicked() && tools.surface != sf {
                    tools.set_surface(sf);
                }
            }
        });
    }
    if tools.kind == RoadKind::Street {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("    Lanes").small().strong());
            lanes_dials(ui, &mut tools.lanes_fwd, &mut tools.lanes_bwd);
        });
    }
    // The level the next point goes down at; deep enough, a tunnel.
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("    Level").small().strong());
        if ui.small_button("lower").on_hover_text("Lower: [ or Page Down").clicked() {
            tools.step_elevation(false);
        }
        let text = egui::RichText::new(crate::tools::elevation_label(tools.elevation)).strong();
        ui.label(text).on_hover_text("] raises and [ lowers the next point 2 m (or Page Up / Page Down); Shift+] / Shift+[ move the whole road drawn so far. A raised road stands on concrete pillars that dodge the roads and buildings under it: red where there is no room for one (implementing is refused), buildings a pillar would buy out outlined in orange. A road crossing another passes over or under it without a junction 6.5 m or more above or below it (5 m of headroom and the deck), so the steps go from +4 m straight to +6.5 m; a raised road stands on a viaduct, one 5 m or more down runs in a tunnel.");
        if ui.small_button("raise").on_hover_text("Raise: ] or Page Up").clicked() {
            tools.step_elevation(true);
        }
        if tools.elevation != 0.0 && ui.small_button("ground").clicked() {
            tools.elevation = 0.0;
            tools.tunnel = false;
        }
        if tools.elevation > nd_sim::roads::TUNNEL_LEVEL && tools.kind != RoadKind::Rail && ui.small_button("tunnel").on_hover_text(preset_hint("Tunnel")).clicked() {
            tools.elevation = nd_sim::roads::TUNNEL_DEPTH;
            tools.depth = crate::tools::Depth::Underground;
        }
    });
    if let Some(note) = level_note(tools.elevation) {
        let (text, strong) = note;
        let t = egui::RichText::new(text).small();
        ui.label(if strong { t.strong().color(egui::Color32::from_rgb(120, 210, 255)) } else { t.weak() });
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("3  Draw").small().strong());
        for m in crate::tools::DrawMethod::ALL {
            if m == crate::tools::DrawMethod::Circle && tools.kind == RoadKind::Rail {
                continue;
            }
            let label = match m {
                crate::tools::DrawMethod::Curved => "Curved [C]".to_string(),
                _ => m.label().to_string(),
            };
            let tip = match m {
                crate::tools::DrawMethod::Straight => "Click points; straight legs between them. Enter or right-click lays the road.",
                crate::tools::DrawMethod::Curved => "Click points; a smooth curve through them. Enter or right-click lays the road.",
                crate::tools::DrawMethod::Circle => "Click the centre, then the edge: a closed circular road of this type (for a give-way ring with entries, use the Roundabout).",
                crate::tools::DrawMethod::Topology => "Click points as for Straight; a leg too steep for this road is laid up the hill by itself, winding with hairpins as the hologram shows (no button needed). Enter or right-click lays it.",
            };
            if ui.selectable_label(tools.draw_method() == m, label).on_hover_text(tip).clicked() {
                tools.set_draw(m);
            }
        }
        // [r19-flags] Flag 32: straight streets round their sharp bends.
        if tools.draw_method() == crate::tools::DrawMethod::Straight && tools.kind == RoadKind::Street {
            ui.checkbox(&mut tools.hard_corners, "Hard corners").on_hover_text("Off: a sharp bend between two straight legs is rounded to the road's turning radius (points on another road stay put). On: the corners as clicked.");
        }
    });
    // [tools] The raised road's columns.
    if tools.pillars.count > 0 || tools.pillars.refusal.is_some() {
        let n = &tools.pillars;
        let mut line = format!("{} pillars", n.count);
        if n.lots > 0 {
            line.push_str(&format!(", {} empty lot{} taken", n.lots, super::fmt::s(n.lots)));
        }
        ui.label(egui::RichText::new(line).small()).on_hover_text("Pillars stand about 24 m apart, shifted along the road to clear the roads and buildings under it (at most 42 m between supports).");
        if !n.buyouts.is_empty() {
            ui.label(egui::RichText::new(format!("Pillars buy out: {}", n.buyouts.join(", "))).color(egui::Color32::from_rgb(255, 170, 40)).small());
        }
        if let Some(why) = &n.refusal {
            ui.label(egui::RichText::new(format!("! Cannot be built: {why}.")).color(WARN).small());
        }
    }
    road_offer(ui, tools);
    // [r19-hillx] Every grade check that says "too steep" folds into one
    // line: the way up (a button) or why none fits.
    let steep = crate::tools::road::steep_line(tools);
    for w in tools.grade_warnings.iter().filter(|m| !crate::tools::road::is_steep_warning(m)) {
        ui.label(egui::RichText::new(format!("! {w}")).color(WARN).small());
    }
    // [r4-hillside] [r19-hills] The way up a slope too steep for the road
    // (found by a search over the land: hairpins where needed), a tunnel
    // through the hill, or why neither fits.
    if let Some((line, offer)) = steep {
        if offer {
            if ui.button(egui::RichText::new(line).color(super::GOLD).strong()).on_hover_text("Lay the road along the way shown faintly on the map: every leg within this kind's grade on the land (local street 25%, avenue 11%, highway 7%, path 60%), winding across the slope with hairpins where it must, round the city's buildings where it can, never over water.").clicked() {
                tools.switchback_asked = true;
            }
        } else {
            ui.label(egui::RichText::new(format!("! {line}")).color(WARN).small());
        }
        if let Some(Ok(r)) = &tools.hill {
            let legs = if r.hairpins > 0 { format!("{} legs, {} hairpin{}", r.points.len() - 1, r.hairpins, super::fmt::s(r.hairpins)) } else { format!("{} legs", r.points.len() - 1) };
            ui.label(egui::RichText::new(format!("Way up the hill: {legs}; {}", r.summary())).small());
        }
    }
    if tools.hill_tunnel.is_some() && ui.button("Tunnel through the hill").on_hover_text("Lay it as a tunnel instead: a straight bore between the two ends (they are within a tunnel's grade of each other), with a portal ramp down to it at each end.").clicked() {
        tools.hill_tunnel_asked = true;
    }
    if tools.kind != RoadKind::Rail {
        hint(ui, help::ROAD_HILLS);
    }
    // [r41-rail] Double track by default; single track for a quiet branch.
    if tools.kind == RoadKind::Rail {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Tracks").small().strong());
            if ui.selectable_label(!tools.single_track, "Double track").on_hover_text("Two tracks 4 m apart, one each way: trains both ways pass without waiting (main lines)").clicked() {
                tools.single_track = false;
            }
            if ui.selectable_label(tools.single_track, "Single track").on_hover_text("One track for both ways: a quiet branch line, trains to and from it taking turns. Laid on the main line, a single stretch is worked both ways, one direction at a time: trains the other way wait on the double track before it").clicked() {
                tools.single_track = true;
            }
        });
    }
    match tools.kind {
        RoadKind::Path => hint(ui, help::ROAD_PATH),
        RoadKind::Rail => hint(ui, help::ROAD_RAIL),
        RoadKind::Street => {}
    }
    short_hint(ui, Tool::Road);
}

/// [r42-bridges] What the road drawn costs, and the bridge it crosses the
/// water on: every kind with its price, the ones that do not fit grayed
/// with why.
fn road_offer(ui: &mut egui::Ui, tools: &mut ToolState) {
    let Some(offer) = tools.offer.clone() else { return };
    if !offer.bridges.is_empty() {
        let water: f32 = offer.crossings.iter().sum();
        let title = match offer.crossings.len() {
            1 => format!("Bridge over {water:.0} m of water"),
            n => format!("Bridges over {water:.0} m of water ({n} crossings)"),
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(title).small().strong());
            if offer.wants_bridge {
                ui.label(egui::RichText::new("pick one to lay the road").small().strong().color(super::GOLD));
            }
        });
        if let Some(k) = bridge_choice(ui, &offer.bridges, tools.bridge) {
            tools.bridge = Some(k);
        }
    }
    ui.label(egui::RichText::new(format!("Cost {}", offer.cost.line())).small().strong()).on_hover_text("Paid out of the treasury when the project is implemented: by the meter of lane, more for cuttings, decks, tunnels (twice as much under water) and bridges (by width, span and the water's depth).");
    if let Some((why, at)) = offer.refusal.filter(|_| !offer.wants_bridge) {
        let place = at.map(|p| format!(" (red pin at {:.0}, {:.0})", p.x, p.y)).unwrap_or_default();
        ui.label(egui::RichText::new(format!("! Cannot be built: {why}{place}.")).color(WARN).small());
    }
}

/// [r42-bridges] A row of bridge kinds with their prices: the one clicked.
fn bridge_choice(ui: &mut egui::Ui, offers: &[nd_sim::bridges::BridgeOffer], picked: Option<nd_sim::bridges::BridgeKind>) -> Option<nd_sim::bridges::BridgeKind> {
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        for o in offers {
            match &o.unfit {
                None => {
                    let text = format!("{} {}", o.kind.label(), super::fmt::money(o.price.into()));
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
    });
    out
}

/// [w1-roads] The lanes forward and back, each 0 to 4 (one at least):
/// set on their own, they never change what the road is for. True when
/// changed.
fn lanes_dials(ui: &mut egui::Ui, f: &mut u8, b: &mut u8) -> bool {
    let mut changed = false;
    for (label, mine, other) in [("forward", 0usize, 1usize), ("back", 1, 0)] {
        ui.label(egui::RichText::new(label).small());
        for n in 0..=4u8 {
            let mut v = [*f, *b];
            if ui.selectable_label(v[mine] == n, format!("{n}")).clicked() && v[mine] != n && (n > 0 || v[other] > 0) {
                v[mine] = n;
                (*f, *b) = (v[0], v[1]);
                changed = true;
            }
        }
        if mine == 0 {
            ui.separator();
        }
    }
    let note = match (*f, *b) {
        (x, y) if x == y => format!("{x} each way"),
        (x, 0) | (0, x) => format!("one-way, {x} lane{}", if x == 1 { "" } else { "s" }),
        (x, y) => format!("uneven: {x} + {y}"),
    };
    ui.label(egui::RichText::new(note).small().weak());
    changed
}

/// [r42-bridges] The bridges the picked road may stand on, worked out once
/// per plan. None for a road that crosses no water or is built already.
fn planned_bridges(ctx: &egui::Context, w: &nd_sim::World, id: nd_sim::GestureId) -> Option<Vec<nd_sim::bridges::BridgeOffer>> {
    if w.landscape.is_flat() || w.bridges.spans.iter().any(|b| b.way == Some(id.0)) {
        return None;
    }
    let key = egui::Id::new("planned_bridges");
    let of = (id, w.plan_version);
    let cached = ctx.data(|d| d.get_temp::<((nd_sim::GestureId, u64), Vec<nd_sim::bridges::BridgeOffer>)>(key)).filter(|c| c.0 == of).map(|c| c.1);
    let offers = cached.unwrap_or_else(|| {
        let offers = nd_sim::bridges::offers_over(&w.way_crossings(id));
        ctx.data_mut(|d| d.insert_temp(key, (of, offers.clone())));
        offers
    });
    (!offers.is_empty()).then_some(offers)
}

/// [w1-roads] What each Use means.
pub fn use_hint(u: nd_sim::roads::RoadUse) -> &'static str {
    match u {
        nd_sim::roads::RoadUse::Pedestrian => "Walkers and bikes only: a footpath",
        nd_sim::roads::RoadUse::Mixed => "Cars and walkers: pavements, street speed, lots along it (any number of lanes, one-way or two-way)",
        nd_sim::roads::RoadUse::CarOnly => "Cars only: no walkers and no pavements, highway speed, nothing built along it; meets other roads by its ends or ramps",
    }
}

/// [r19-fix4] (NR4) Why the hovered parcel takes no beach, worked out once
/// per parcel, plan and game quarter hour (the plan's beaches walk every gesture), not every
/// frame while the pointer rests on it.
fn hover_beach_refusal(ctx: &egui::Context, w: &nd_sim::World, i: usize) -> Option<&'static str> {
    let id = egui::Id::new("zone_hover_beach");
    // The game quarter hour too: what stands on the ground may change.
    let key = (i, w.plan_version, w.parcels.parcels.len(), w.clock.tick / 15);
    if let Some((k, why)) = ctx.data(|d| d.get_temp::<((usize, u64, usize, u64), Option<&'static str>)>(id)) {
        if k == key {
            return why;
        }
    }
    let why = w.beach_refusal(i);
    ctx.data_mut(|d| d.insert_temp(id, (key, why)));
    why
}

fn zone(ui: &mut egui::Ui, sim: &Sim, tools: &mut ToolState) {
    // The land use is picked in the Build window (Zoning, Parks).
    ui.horizontal_wrapped(|ui| {
        let colour = super::theme::rgb_f(crate::map_layers::zone_hue(tools.land_use()));
        let what = if !matches!(tools.zone, crate::tools::ZoneTarget::Use(_)) {
            tools.zone.label().to_string()
        } else if tools.land_use() == LandUse::Commercial {
            // [r4-leisure] with its sub-zone
            format!("Commercial · {}", nd_sim::commercial::COMMERCIAL_CHOICES.iter().find(|c| c.0 == tools.commercial).map_or("auto", |c| c.1))
        } else {
            tools.land_use().label().to_string()
        };
        let text = if tools.unzone { egui::RichText::new("Unzoning").strong() } else { egui::RichText::new(format!("Zoning: {what}")).strong().color(colour) };
        ui.label(text);
        if tools.zone_mode != ZoneMode::Polygon && ui.selectable_label(tools.unzone, "Unzone").on_hover_text("Left button erases parcels back to unzoned (Shift+drag always does)").clicked() {
            tools.unzone = !tools.unzone;
        }
    });
    // Industrial land: the sub-zone painting sets.
    if tools.land_use() == LandUse::Industrial && !tools.unzone {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("sub-zone").small());
            for (key, label) in nd_sim::world::INDUSTRY_CHOICES {
                if ui.selectable_label(tools.industry == key, label).clicked() {
                    tools.industry = key;
                }
            }
        });
    }
    // [r4-leisure] Commercial land: its sub-zone, leisure the old
    // Entertainment zone.
    if tools.land_use() == LandUse::Commercial && !tools.unzone {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("sub-zone").small());
            for (key, label) in nd_sim::commercial::COMMERCIAL_CHOICES {
                if ui.selectable_label(tools.commercial == key, label).on_hover_text(nd_sim::commercial::choice_note(key)).clicked() {
                    tools.commercial = key;
                }
            }
        });
        hint(ui, nd_sim::commercial::choice_note(tools.commercial));
    }
    ui.horizontal_wrapped(|ui| {
        for m in ZoneMode::ALL {
            if ui.selectable_label(tools.zone_mode == m, m.label()).clicked() {
                tools.zone_mode = m;
                tools.points.clear();
                tools.stroke = None;
            }
        }
    });
    // [r19-ui] The brush size on its own line: beside the modes it pushed the
    // column wider than the Build window and cut off the hint below.
    if tools.zone_mode == ZoneMode::Brush {
        ui.add(egui::Slider::new(&mut tools.brush_radius, BRUSH_MIN..=BRUSH_MAX).text("brush size (m)"));
    }
    hint(ui, match tools.zone_mode {
        ZoneMode::Polygon => help::tool_hint(Tool::Zone),
        ZoneMode::Brush => help::ZONE_BRUSH,
        ZoneMode::Marquee => help::ZONE_MARQUEE,
    });
    // The parcel under the pointer: what it is, and whether it takes the
    // selected use.
    if let Some(p) = tools.hover_parcel.and_then(|i| sim.world.parcels.parcels.get(i)) {
        let built = p.land_use.map_or("unzoned", |l| l.label());
        let planned = tools.hover_parcel.and_then(|i| sim.world.planned_zoning().get(i).copied()).flatten();
        let plan_note = if planned != p.land_use { format!(" → {} planned", planned.map_or("unzoned", |l| l.label())) } else { String::new() };
        let front = if p.rough { p.rough_why.unwrap_or("rough ground") } else if p.street_frontage { "street frontage" } else if p.path_frontage { "footpath frontage" } else { "landlocked backland" };
        // [waterfront] On the water: its frontage, and a beach's verdict.
        let water = if p.water_frontage >= nd_sim::zoning::LotShore::MIN_FRONTAGE { format!(" · waterfront {:.0} m", p.water_frontage) } else { String::new() };
        // [hillside] Steep ground, terraced: not for works or civic grounds.
        let water = if p.hillside { format!("{water} · steep hillside (terraced homes, shops, clubs)") } else { water };
        // [r4-hillside] How steep, and what that allows.
        let water = match tools.hover_parcel.and_then(|i| sim.world.parcel_ground_note(i)) {
            Some(note) => format!("{water} · {note}"),
            None => water,
        };
        let verdict = if tools.unzone {
            String::new()
        } else if tools.painting_beach() {
            match tools.hover_parcel.and_then(|i| hover_beach_refusal(ui.ctx(), &sim.world, i)) {
                None => " · takes a public beach".to_string(),
                Some(why) => format!(" · no beach: {why}"),
            }
        } else {
            match tools.hover_parcel.and_then(|i| sim.world.parcel_refusal(i, Some(tools.land_use()))).or_else(|| p.refusal(tools.land_use())) {
                None => format!(" · takes {}", tools.land_use().label()),
                Some(why) => format!(" · no {}: {why}", tools.land_use().label()),
            }
        };
        hint(ui, &format!("Parcel {:.0} m² · {front} · {built}{plan_note}{water}{verdict}", p.area));
        // [r23-backlots] Backland: whose building it lies behind (and the
        // use that lets them take it in), or that nothing reaches it; a
        // zoned one, who could use it and why it is empty.
        let (ctx, w) = (ui.ctx().clone(), &sim.world);
        let back = tools
            .hover_parcel
            .and_then(|i| super::hover::cached_back_note(&ctx, w, egui::Id::new(("parcel_back_note", i)), || w.parcel_back_note(i)))
            .or_else(|| p.lot.filter(|_| p.landlocked()).and_then(|l| super::hover::cached_back_note(&ctx, w, egui::Id::new(("back_lot_note", l)), || w.back_lot_note(l))));
        if let Some(note) = back {
            hint(ui, &note);
        }
        if let Some((_, s)) = p.lot.and_then(|l| sim.world.beach_on(l)) {
            hint(ui, &format!("{}: {}", s.name, s.note.clone().unwrap_or_else(|| format!("{} on the sand", s.visitors))));
        }
        // [r4-leisure] Commercial land: the sub-zone set, or the city's pick.
        if p.land_use.is_some_and(|l| l.is_commercial()) {
            let lot = p.lot.filter(|l| sim.world.lots.contains_key(*l));
            let set = lot.and_then(|l| sim.world.commercial_sub_set(l));
            let text = match (set, lot) {
                (Some(s), _) => format!("sub-zone: {}", s.label().to_lowercase()),
                (None, Some(l)) => match sim.world.commercial_auto_pick(l, None) {
                    Some(s) => format!("sub-zone: auto, the city would build {} here now", s.label().to_lowercase()),
                    None => "sub-zone: auto, the market wants no new shops, offices or venues now".to_string(),
                },
                (None, None) => "sub-zone: auto".to_string(),
            };
            hint(ui, &text);
        }
        if tools.land_use() == LandUse::Industrial {
            let i = tools.hover_parcel.unwrap_or_default();
            let ground = sim.world.suggested_industry(i).map_or_else(String::new, |k| format!("the ground suggests {k}"));
            let set = sim.world.industry_choice_at(p.center).map_or_else(String::new, |k| format!(" · sub-zone set: {k}"));
            if !ground.is_empty() || !set.is_empty() {
                hint(ui, &format!("{ground}{set}"));
            }
        }
    }
}

fn edit(ui: &mut egui::Ui, sim: &mut Sim, tools: &mut ToolState, plan: &mut EffectivePlan) {
    hint(ui, help::tool_hint(Tool::Edit));
    point_height(ui, sim, tools);
    let Some(id) = tools.selected_gesture else { return };
    match plan.sync(&sim.world).gestures.get(&id).cloned() {
        Some(Gesture::Road { mut points, lanes_fwd, lanes_bwd, curved, kind, mut elevation, car_only }) => {
            section(ui, "ROAD UPGRADE");
            let (mut f, mut b, mut c, mut k) = (lanes_fwd, lanes_bwd, curved, kind);
            let mut changed = false;
            // [w1-roads] As the Road tool: presets set the dials, the Use
            // is its own (a road made car-only by accident gets its
            // pavements back here), and the lanes never change the Use.
            // A road from before the Use was stored keeps the use its
            // lanes gave it until it is changed here.
            let mut co = nd_sim::roads::WaySpec::new(k, f, b, car_only).road_use() == nd_sim::roads::RoadUse::CarOnly && k == RoadKind::Street;
            let ty = crate::tools::road_type_of(k, f, b, co);
            if k != RoadKind::Rail {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("1  Preset").small().strong());
                    for t in crate::tools::ROAD_TYPES {
                        let Some((pk, pf, pb, _)) = crate::tools::preset_values(t) else { continue };
                        if icons::selectable(ui, ty == t, t, |p, r, c| icons::road(p, r, pk, pf, pb, c)).on_hover_text(preset_hint(t)).clicked() && ty != t {
                            if let Some((nk, nf, nb, nc)) = crate::tools::preset_values(t) {
                                (k, co) = (nk, nc);
                                if nk == RoadKind::Street {
                                    (f, b) = (nf, nb);
                                }
                                changed = true;
                            }
                        }
                    }
                    if ty == "Custom" {
                        ui.label(egui::RichText::new("custom").small().italics());
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("2  Use").small().strong());
                    let now = crate::tools::road_use_of(k, co);
                    for u in nd_sim::roads::RoadUse::ALL {
                        if ui.selectable_label(now == u, u.label()).on_hover_text(use_hint(u)).clicked() && now != u {
                            let (nk, nf, nb, nc) = crate::tools::with_use(u, k, f, b);
                            (k, f, b, co) = (nk, nf, nb, nc);
                            changed = true;
                        }
                    }
                });
            }
            // [r34-offroad] A gravel road or dirt track: pave it into a street.
            let sf = sim.world.way_surface(id);
            if k == RoadKind::Street && sf.is_track() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(format!("    {}", sf.label())).small().strong());
                    let cost = sim.world.pave_cost(id);
                    let label = if cost > 0.0 { format!("Pave into a street (${cost:.0})") } else { "Pave into a street".into() };
                    if ui.button(label).on_hover_text("Kerbs, pavements and asphalt: every vehicle may use it, its lots may take any use. Paid now (a planned track is simply drawn paved).").clicked() {
                        tools.status = if cost > 0.0 {
                            match sim.world.pave_way(id) {
                                Ok(m) => format!("{m}."),
                                Err(e) => format!("Not paved: {e}."),
                            }
                        } else {
                            sim.world.set_way_surface(id, nd_sim::roads::WaySurface::Paved);
                            "The planned track will be laid as a paved street.".into()
                        };
                    }
                });
            }
            if k == RoadKind::Street {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("    Lanes").small().strong());
                    changed |= lanes_dials(ui, &mut f, &mut b);
                    if f != b && ui.small_button("Flip direction").on_hover_text("Traffic runs the other way").clicked() {
                        std::mem::swap(&mut f, &mut b);
                        changed = true;
                    }
                });
            }
            // The whole road up or down a step (ends on other roads too).
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("    Level").small().strong());
                let lv = |e: &Vec<f32>, i: usize| e.get(i).copied().unwrap_or(0.0);
                if ui.small_button("lower").on_hover_text("Every point 2 m lower").clicked() {
                    elevation = (0..points.len()).map(|i| crate::tools::shift_level(lv(&elevation, i), -crate::tools::ELEVATION_STEP)).collect();
                    changed = true;
                }
                let lo = (0..points.len()).map(|i| lv(&elevation, i)).fold(f32::INFINITY, f32::min);
                let hi = (0..points.len()).map(|i| lv(&elevation, i)).fold(f32::NEG_INFINITY, f32::max);
                let text = if (hi - lo).abs() < 0.01 { crate::tools::elevation_label(lo) } else { format!("{} to {}", crate::tools::elevation_label(lo), crate::tools::elevation_label(hi)) };
                ui.label(egui::RichText::new(text).strong());
                if ui.small_button("raise").on_hover_text("Every point 2 m higher").clicked() {
                    elevation = (0..points.len()).map(|i| crate::tools::shift_level(lv(&elevation, i), crate::tools::ELEVATION_STEP)).collect();
                    changed = true;
                }
                if elevation.iter().any(|l| *l != 0.0) && ui.small_button("ground").on_hover_text("Every point back at grade").clicked() {
                    elevation.clear();
                    changed = true;
                }
                if k != RoadKind::Rail && hi > nd_sim::roads::TUNNEL_LEVEL && ui.small_button("tunnel").on_hover_text(preset_hint("Tunnel")).clicked() {
                    if k == RoadKind::Path {
                        // [r18-bikes] (flag 2) A path tunnel keeps its ends
                        // at grade with a ramp down to the bore at each: set
                        // all 8 m down, its far end stood in the earth with no
                        // way out and nobody used it.
                        let (p, l) = nd_sim::world::path_over::tunnel_with_portals(&points);
                        points = p;
                        elevation = l;
                    } else {
                        elevation = vec![nd_sim::roads::TUNNEL_DEPTH; points.len()];
                    }
                    changed = true;
                }
            });
            if let Some((text, _)) = level_note(elevation.iter().copied().fold(0.0f32, |a, l| if l.abs() > a.abs() { l } else { a })) {
                ui.label(egui::RichText::new(text).small().weak());
            }
            // [r42-bridges] A planned road over water: its bridge.
            if let Some(offers) = planned_bridges(ui.ctx(), &sim.world, id) {
                ui.label(egui::RichText::new("    Bridge").small().strong());
                if let Some(kind) = bridge_choice(ui, &offers, sim.world.way_bridge(id)) {
                    tools.status = match sim.world.set_way_bridge(id, kind) {
                        Ok(()) => format!("It crosses the water on {}.", kind.noun()),
                        Err(why) => format!("Not changed: {why}."),
                    };
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("3  Runs").small().strong());
                if ui.selectable_label(!c, "Straight").on_hover_text("Straight legs between its points").clicked() && c {
                    c = false;
                    changed = true;
                }
                if ui.selectable_label(c, "Curved").on_hover_text("A smooth curve through its points").clicked() && !c {
                    c = true;
                    changed = true;
                }
                if ui.button("Deselect").clicked() {
                    tools.selected_gesture = None;
                }
            });
            if changed {
                if f + b == 0 && k == RoadKind::Street {
                    f = 1;
                }
                if elevation.iter().all(|l| *l == 0.0) {
                    elevation.clear();
                }
                // [w1-roads] Once changed here the use is stored on the road.
                let car_only = if k == RoadKind::Street { Some(co) } else { None };
                sim.world.set_gesture(id, Gesture::Road { points, lanes_fwd: f, lanes_bwd: b, curved: c, kind: k, elevation, car_only }, true);
                tools.status = "Road changed. Ctrl+Enter implements; buildings along it stay.".into();
            }
        }
        Some(Gesture::Roundabout { center, radius, lanes, level }) => {
            section(ui, "ROUNDABOUT");
            let (mut d, mut n, mut lv) = (radius * 2.0, lanes, level);
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                changed |= ui.add(egui::Slider::new(&mut d, nd_sim::roads::RING_MIN_RADIUS * 2.0..=nd_sim::roads::RING_MAX_RADIUS * 2.0).step_by(2.0).suffix(" m").text("across")).changed();
                for k in 1..=nd_sim::roads::RING_MAX_LANES {
                    // [r17-roundabouts] More or fewer lanes keep the
                    // ring's outer edge: the lane comes out of (or goes
                    // back to) the island, so nothing round it is taken.
                    if ui.selectable_label(n == k, format!("{k} lane{}", super::fmt::s(k))).on_hover_text("Ring lanes; the outer edge stays, the island gives or takes the room").clicked() && n != k {
                        d = nd_sim::roads::Ring::widened(nd_sim::roads::Ring::new(center, d * 0.5, n).at_level(lv), k).radius * 2.0;
                        n = k;
                        changed = true;
                    }
                }
                // [w1-roads] The ring up or down a step, as [ and ] do.
                if ui.small_button("lower").on_hover_text("2 m lower ([)").clicked() {
                    lv = crate::tools::step_level(lv, -crate::tools::ELEVATION_STEP);
                    changed = true;
                }
                ui.label(egui::RichText::new(crate::tools::elevation_label(lv)).strong());
                if ui.small_button("raise").on_hover_text("2 m higher (])").clicked() {
                    lv = crate::tools::step_level(lv, crate::tools::ELEVATION_STEP);
                    changed = true;
                }
                if ui.button("Deselect").clicked() {
                    tools.selected_gesture = None;
                }
            });
            if changed {
                sim.world.set_gesture(id, Gesture::Roundabout { center, radius: d * 0.5, lanes: n, level: lv }, true);
                tools.status = "Roundabout changed. Ctrl+Enter implements.".into();
            }
        }
        Some(_) => hint(ui, help::EDIT_ZONE_SELECTED),
        None => tools.selected_gesture = None,
    }
}

/// [r19-hills] The Edit tool's picked point: its height above the ground,
/// set on its own (a junction's with every road meeting there), and the
/// legs either side too steep for their road.
fn point_height(ui: &mut egui::Ui, sim: &mut Sim, tools: &mut ToolState) {
    let Some(at) = tools.edit_point else { return };
    let Some(joint) = crate::tools::picked_joint(&sim.world, at) else {
        tools.edit_point = None;
        return;
    };
    let level = joint.level(sim.world.effective_plan());
    let roads = joint.gestures().len();
    section(ui, if roads >= 2 { "JUNCTION HEIGHT" } else { "POINT HEIGHT" });
    let mut want: Option<f32> = None;
    let mut step: Option<f32> = None;
    ui.horizontal_wrapped(|ui| {
        if ui.small_button("-2 m").on_hover_text("Page Down").clicked() {
            step = Some(-crate::tools::ELEVATION_STEP);
        }
        if ui.small_button("-0.5").on_hover_text("Shift+Page Down").clicked() {
            step = Some(-0.5);
        }
        let mut v = level;
        if ui.add(egui::DragValue::new(&mut v).speed(0.1).range(crate::tools::ELEVATION_MIN..=crate::tools::ELEVATION_MAX).suffix(" m")).on_hover_text("Metres above the ground (negative: below it)").changed() {
            want = Some((v * 2.0).round() * 0.5);
        }
        if ui.small_button("+0.5").on_hover_text("Shift+Page Up").clicked() {
            step = Some(0.5);
        }
        if ui.small_button("+2 m").on_hover_text("Page Up").clicked() {
            step = Some(crate::tools::ELEVATION_STEP);
        }
        if level != 0.0 && ui.small_button("ground").clicked() {
            want = Some(0.0);
        }
    });
    ui.label(egui::RichText::new(format!("{} at ({:.0}, {:.0}){}", crate::tools::elevation_label(level), joint.at.x, joint.at.y, if roads >= 2 { format!(": {roads} roads meet here and move together") } else { String::new() })).small());
    let msg = match (want, step) {
        (Some(l), _) => crate::tools::set_point_level(&mut sim.world, tools, l),
        (None, Some(d)) => crate::tools::step_point_level(&mut sim.world, tools, d),
        _ => None,
    };
    if let Some(m) = msg {
        tools.status = m;
    }
    for w in crate::tools::point_grade_notes(&sim.world, joint.at) {
        ui.label(egui::RichText::new(format!("! {w}")).color(WARN).small());
    }
    hint(ui, help::EDIT_POINT_HEIGHT);
}

fn transit(ui: &mut egui::Ui, sim: &mut Sim, tools: &mut ToolState) {
    // Bus lines, metro lines and depots are picked in the Build window's
    // Transit section.
    ui.checkbox(&mut tools.show_routes, "Always show bus lines");
    let t = &sim.world.economy.transit;
    if t.depots == 0 {
        ui.label(egui::RichText::new(format!("No depot: buses cannot run. Place one (Build window, Transit, Bus depot) on a vacant lot by a street ({:.0} to build, {:.0}/day, {} buses).", nd_sim::transit::DEPOT_COST, nd_sim::transit::DEPOT_UPKEEP_PER_DAY, nd_sim::transit::DEPOT_CAPACITY)).small().color(egui::Color32::from_rgb(255, 160, 90)));
    } else {
        hint(ui, &format!("{} depot{} for {} buses · {} out · {} waiting · {} riding · {} riders today · fares {:.0} · upkeep {:.0}/day", t.depots, super::fmt::s(t.depots), t.depot_capacity, t.buses, t.waiting, t.riding, t.riders_today, t.fares_today, t.upkeep_today));
    }
    match tools.transit_mode {
        TransitMode::Route => {
            // [lines] The line being edited, and the way out. [r19-ui2]
            // (UI-08) With the Lines window open it has both (its top bar
            // and its how-to): not repeated here.
            let lines_open = super::Info::Lines.is_open(ui.ctx());
            if let Some(e) = tools.line_edit.filter(|e| sim.world.transit.routes.contains_key(e.route)) {
                if !lines_open {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(format!("Editing {}", sim.world.transit.routes[e.route].name)).color(super::GOLD).strong());
                        if ui.button(egui::RichText::new("Finish editing line").color(super::GOLD)).clicked() {
                            crate::tools::line_edit::finish(&mut sim.world, tools);
                        }
                    });
                }
            }
            if !(lines_open && tools.line_edit.is_some()) {
                short_hint(ui, Tool::Transit);
            }
            let ids: Vec<nd_sim::RouteId> = sim.world.transit.routes.keys().collect();
            let mut remove: Option<nd_sim::RouteId> = None;
            let mut set_buses: Option<(nd_sim::RouteId, u8)> = None;
            // The list scrolls past three lines so the bar keeps its height.
            egui::ScrollArea::vertical().max_height(66.0).show(ui, |ui| {
                for id in ids {
                    let r = &sim.world.transit.routes[id];
                    route_row(ui, tools, id, r, &mut set_buses, &mut remove);
                }
            });
            if let Some((id, n)) = set_buses {
                sim.world.set_route_buses(id, n);
            }
            if let Some(id) = remove {
                sim.world.remove_bus_route(id);
                if tools.route_sel == Some(id) {
                    tools.route_sel = None;
                }
            }
        }
        TransitMode::Depot => hint(ui, help::TRANSIT_DEPOT),
        TransitMode::Metro => metro(ui, sim, tools),
        // [cable] The Cable car line panel does the rest.
        TransitMode::Cable => {
            let s = &sim.world.cable.stats;
            hint(ui, &format!("Click stops in order: an existing cable station, a roof (14 m+), a lot (bought out) or open ground with a way in. Pylons go up as needed to clear what is below. Enter builds; right click or Backspace takes back a stop; the Cable car line panel picks gondola or aerial tramway. {} line{} · {} station{} · {} cabins · {} riders today ({} yesterday) · fares {:.0}.", s.lines, super::fmt::s(s.lines), s.stations, super::fmt::s(s.stations), s.cabins, s.riders_today, s.riders_yesterday, s.fares_today));
        }
    }
}

/// [subway] The Metro mode: what it does and costs, the lines with their
/// timetable and riders, and the line being laid.
fn metro(ui: &mut egui::Ui, sim: &mut Sim, tools: &mut ToolState) {
    use nd_sim::subway as m;
    let s = &sim.world.subway.stats;
    // [metro-ux] Lines join stations placed beforehand; the Metro line panel walks through it.
    hint(ui, &format!("Click stations in order (the Metro layer marks them); each click draws the tunnel to it. Click the first station again for a loop; Enter or Finish lays the line, right-click or Backspace takes back a stop, Esc cancels. Tunnel {:.0}/m and {:.0}/km/day; trains every {} min each way, 05:00 to midnight; fare {:.1}. New stations: Transit, Metro, Metro station ({:.0} each, {:.0}/day).", m::TUNNEL_COST_PER_M, m::TUNNEL_UPKEEP_PER_KM, m::DEFAULT_HEADWAY, m::FARE, m::STATION_COST, m::STATION_UPKEEP_PER_DAY));
    hint(ui, &format!("{} station{} · {} line{} · {} train{} · {} waiting · {} riding · {} riders today ({} yesterday) · fares {:.0}", s.stations, super::fmt::s(s.stations), s.lines, super::fmt::s(s.lines), s.trains, super::fmt::s(s.trains), s.waiting, s.riding, s.riders_today, s.riders_yesterday, s.fares_today));
    if !tools.metro_draft.is_empty() {
        let names: Vec<String> = tools.metro_draft.stations.iter().filter_map(|b| sim.world.buildings.get(*b).map(|b| b.name.clone())).collect();
        hint(ui, &format!("laying: {}{}", names.join(" > "), if tools.metro_draft.looped { " > back to the first (loop)" } else { "" }));
    }
    let ids: Vec<nd_sim::MetroLineId> = sim.world.subway.lines.keys().collect();
    let mut remove = None;
    let mut headway = None;
    egui::ScrollArea::vertical().max_height(66.0).show(ui, |ui| {
        for id in ids {
            let l = &sim.world.subway.lines[id];
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(format!("{}{} · {} stations · {:.1} km · every {} min · {} riders today", l.name, if l.looped { " (loop)" } else { "" }, l.stations.len(), l.length() / 1000.0, l.headway, l.riders_today)).small());
                if ui.small_button("−").on_hover_text("trains more often").clicked() {
                    headway = Some((id, l.headway.saturating_sub(2)));
                }
                if ui.small_button("+").on_hover_text("trains less often").clicked() {
                    headway = Some((id, l.headway + 2));
                }
                if ui.small_button("delete").clicked() {
                    remove = Some(id);
                }
            });
        }
    });
    if let Some((id, h)) = headway {
        let _ = sim.world.set_metro_headway(id, h);
    }
    if let Some(id) = remove {
        sim.world.remove_metro_line(id);
    }
}

/// One bus line: select it, add or remove a bus, delete it.
fn route_row(ui: &mut egui::Ui, tools: &mut ToolState, id: nd_sim::RouteId, r: &nd_sim::transit::BusRoute, set_buses: &mut Option<(nd_sim::RouteId, u8)>, remove: &mut Option<nd_sim::RouteId>) {
    ui.horizontal_wrapped(|ui| {
        let sel = tools.route_sel == Some(id);
        if ui.selectable_label(sel, format!("{} · {} stops · {} bus{} · {} riders today{}", r.name, r.stops.len(), r.buses, if r.buses == 1 { "" } else { "es" }, r.riders_today, if r.broken.is_empty() { "" } else { " · NO ROAD between some stops" })).clicked() {
            tools.route_sel = if sel { None } else { Some(id) };
        }
        if ui.small_button("−").clicked() && r.buses > 0 {
            *set_buses = Some((id, r.buses - 1));
        }
        if ui.small_button("+").clicked() {
            *set_buses = Some((id, r.buses + 1));
        }
        if ui.small_button("delete").clicked() {
            *remove = Some(id);
        }
        // [lines] Stop by stop: ridership, times between stops, buses.
        if ui.small_button("stops…").on_hover_text("Open the line in the Lines window").clicked() {
            tools.route_sel = Some(id);
            super::Info::Lines.set_open(ui.ctx(), true);
        }
    });
}

fn rail(ui: &mut egui::Ui, sim: &mut Sim, tools: &mut ToolState) {
    // The piece is picked in the Build window's Rail section.
    tools.dock = None;
    ui.label(egui::RichText::new(format!("Placing: {}", tools.rail_kind.label())).strong());
    let r = &sim.world.rail.stats;
    // [r25-buildtext] What each piece is and its figures are in the
    // Build window's info column (`build_text`).
    hint(ui, help::tool_hint(Tool::Rail));
    hint(ui, &format!("{} station{} · {} yard{} · {} train{} out · next passenger train in {} min · {} waiting · {} riding · {} riders today · fares {:.0} · {:.0} units of freight in today, {:.0} waiting at yards · upkeep {:.0}/day", r.stations, super::fmt::s(r.stations), r.yards, super::fmt::s(r.yards), r.trains, super::fmt::s(r.trains), r.next_passenger_in, r.waiting, r.riding, r.riders_today, r.fares_today, r.freight_in_today, r.freight_waiting, r.upkeep_today));
}

/// The Buildings tool: a row of sub-categories, the items in the open one,
/// a tier picker for services and attractions, and what it costs and does.
fn buildings(ui: &mut egui::Ui, sim: &mut Sim, tools: &mut ToolState) {
    // [dams] (H1) The second step of a hydro plant: its wall.
    if let Some(step) = tools.dam {
        let name = sim.world.buildings.get(step.plant).map_or_else(String::new, |b| b.name.clone());
        ui.label(egui::RichText::new(format!("Dam wall for {name}")).strong());
        let how = if step.a.is_none() { "Click the bank by the plant (or the far bank), then the other bank." } else { "Now click the far bank. Right click: pick the first bank again." };
        hint(ui, &format!("{how} Dams carry a footpath along the crest, never a road, and a wall may not cross a road. {:.0} a metre, {:.0} m at most.", nd_sim::dams::DAM_COST_PER_M, nd_sim::dams::DAM_MAX_LENGTH));
        if let Some((ok, note)) = &tools.dam_note {
            let col = if *ok { egui::Color32::from_rgb(120, 230, 140) } else { egui::Color32::from_rgb(240, 110, 120) };
            ui.label(egui::RichText::new(format!("Here: {note}")).color(col));
        }
        if ui.small_button("Later (Esc)").on_hover_text("Leave the plant without a wall: it makes no power until it has one").clicked() {
            tools.dam = None;
            tools.dam_note = None;
        }
        return;
    }
    // The item is picked in the Build window; the tier is a parameter.
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(format!("Placing: {}", tools.build.menu_label())).strong());
        if tools.build.has_tiers() {
            ui.separator();
            for t in Tier::ALL {
                if ui.selectable_label(tools.build_tier == t, tools.build.with_tier(t).label()).clicked() {
                    tools.build_tier = t;
                }
            }
        }
    });
    // [r25-buildtext] What it is and does is in the Build window's info
    // column above (`build_text`), with its figures; here only the tier
    // and what a click under the pointer would do.
    // [ferries] (D6) What a ferry terminal under the pointer would carry
    // (worked out again when the pointer moves 8 m or the docks change).
    if let (Placeable::Dock(k), Some(p)) = (tools.build_item(), tools.hover_ground) {
        if k.is_ferry() {
            let key = egui::Id::new(("ferry_estimate", k.label(), (p.x / 8.0).round() as i32, (p.y / 8.0).round() as i32, sim.world.ports.ports.len(), sim.world.citizens.len() / 50));
            let text = match ui.ctx().data(|d| d.get_temp::<Option<String>>(key)) {
                Some(t) => t,
                None => {
                    let t = sim.world.ferry_estimate(k, p).map(|e| e.text());
                    ui.ctx().data_mut(|d| d.insert_temp(key, t.clone()));
                    t
                }
            };
            match text {
                Some(t) => ui.label(egui::RichText::new(format!("Here: {t}")).small().color(egui::Color32::from_rgb(150, 210, 255))),
                None => ui.label(egui::RichText::new("Here: a ferry terminal cannot go here (it needs the water's edge)").small().color(egui::Color32::from_rgb(240, 110, 120))),
            };
        }
    }
    // [free-placement] What a click under the pointer would do: [r24-cursor]
    // the same verdict as the cursor box (a ferry terminal has its own line above).
    let ferry = matches!(tools.build_item(), Placeable::Dock(k) if k.is_ferry());
    if let Some(here) = tools.build_here.as_ref().filter(|_| !ferry) {
        let col = if here.ok { egui::Color32::from_rgb(120, 230, 140) } else { egui::Color32::from_rgb(240, 110, 120) };
        ui.label(egui::RichText::new(format!("Here: {}", here.note())).small().color(col));
    }
    // [attractions] An observatory: how high the ground under the pointer is.
    if let (Placeable::Service(ServiceKind::Observatory, _), Some(p)) = (tools.build_item(), tools.hover_ground) {
        if let Some(rise) = sim.world.rise_above_town(p) {
            let need = nd_sim::attractions::OBSERVATORY_RISE;
            hint(ui, &format!("Under the pointer: {rise:+.0} m from the middle of town ({}).", if rise >= need { "high enough".to_string() } else { format!("needs {need:+.0} m") }));
        }
    }
    // [grid-weather] Wind and solar: what the ground under the pointer gives.
    if let (Placeable::Plant(k @ (nd_sim::PowerPlantKind::Wind | nd_sim::PowerPlantKind::Solar)), Some(p)) = (tools.build_item(), tools.hover_ground) {
        hint(ui, &site_note(&sim.world, k, p));
    }
    if tools.build_cat == BuildCategory::Services {
        let s = &sim.world.services.stats;
        hint(ui, &format!("Coverage of homes: police {:.0}% · fire {:.0}% · health {:.0}% · schools {:.0}% · {} incidents today · avg response {:.0} min · {}/{} units out · {} fires burning", s.coverage[0] * 100.0, s.coverage[1] * 100.0, s.coverage[2] * 100.0, s.coverage[3] * 100.0, s.incidents_today.iter().sum::<u32>(), s.avg_response(), s.units_busy, s.units, s.fires_burning));
    }
    short_hint(ui, Tool::Buildings);
}

/// [grid-weather] The wind or sun a plant of `k` would get at `p`: the site
/// factor, and what it would make on an ordinary day and right now.
pub fn site_note(w: &nd_sim::World, k: nd_sim::PowerPlantKind, p: nd_sim::Vec2) -> String {
    let land = &w.landscape;
    let s = w.site_resource_at(p);
    let now = w.kind_availability_at(k, p) * 100.0;
    match k {
        nd_sim::PowerPlantKind::Wind => {
            let mean = nd_sim::weather::mean_wind_ms_at(land, p);
            let typical = nd_sim::weather::wind_yield_at(land, p) * 100.0;
            let word = if s.wind >= 1.15 { "an exposed, windy site" } else if s.wind <= 0.85 { "a sheltered site" } else { "an ordinary site" };
            format!("Under the pointer: {word}, wind ×{:.2} (mean {mean:.1} m/s): a wind farm here makes about {typical:.0}% of nameplate on an ordinary day, {now:.0}% now. The Wind resource layer (K) maps it.", s.wind)
        }
        _ => {
            let sun = nd_sim::weather::sun_at(land, p) * 100.0;
            format!("Under the pointer: sun {sun:.0}% of the desert's ({} climate, site ×{:.2}); a solar field here makes {now:.0}% of nameplate now. The Solar resource layer (K) maps it.", land.params.climate.label(), s.sun)
        }
    }
}

/// Tooltip for a road preset button.
/// The view's layer: Underground, Ground, Sky [U cycles].
pub fn depth_switch(ui: &mut egui::Ui, tools: &mut ToolState) {
    ui.horizontal(|ui| {
        // [r19-ui3] (top bar QA) "Depth", not "View": the View window's
        // toggle sits in the same bar. Sky (a placeholder: no air routes
        // yet) shows only while it is on, as the remote may set it.
        ui.label(egui::RichText::new("Depth [U]").small()).on_hover_text("Which level the map shows and the tools build on: Underground (metro, tunnels) or Ground. U switches.");
        for d in crate::tools::Depth::ALL {
            if d == crate::tools::Depth::Sky && tools.depth != d {
                continue;
            }
            let tip = match d {
                crate::tools::Depth::Underground => "Underground: the metro, tunnels and what runs in them [U]",
                crate::tools::Depth::Ground => "Ground: the streets and the city [U]",
                crate::tools::Depth::Sky => "Sky: nothing here yet (air routes are not built)",
            };
            if ui.selectable_label(tools.depth == d, d.label()).on_hover_text(tip).clicked() {
                tools.depth = d;
            }
        }
        if tools.depth == crate::tools::Depth::Sky {
            ui.label(egui::RichText::new("air routes: coming soon").small().italics());
        }
    });
}

/// What the Road tool draws now, for the options header.
pub fn road_label(tools: &ToolState) -> String {
    if tools.roundabout {
        return "Roundabout".into();
    }
    if tools.crosswalk {
        return "Crosswalk".into();
    }
    if tools.interchange {
        return format!("Interchange (diamond), cross street {} + {} lanes", tools.lanes_fwd, tools.lanes_bwd);
    }
    // [fix/roads-tools] The type, its lanes, and the level when off the ground.
    // [w1-roads] And its Use.
    let lanes = match (tools.kind, tools.lanes_fwd, tools.lanes_bwd) {
        (RoadKind::Street, f, b) if f == b => {
            let name = ["", " (lane)", " (street)", " (avenue)", " (boulevard)"].get(f as usize).copied().unwrap_or("");
            format!(", {f} lane{} each way{name}", if f == 1 { "" } else { "s" })
        }
        (RoadKind::Street, f, 0) | (RoadKind::Street, 0, f) => format!(", one-way, {f} lane{}", if f == 1 { "" } else { "s" }),
        (RoadKind::Street, f, b) => format!(", {f} + {b} lanes"),
        _ => String::new(),
    };
    let level = if tools.elevation != 0.0 { format!(", {}", crate::tools::elevation_label(tools.elevation)) } else { String::new() };
    let ty = if tools.kind == RoadKind::Rail { "Rail track" } else { tools.road_type() };
    let usage = if tools.kind == RoadKind::Street { format!(" · {}", tools.road_use().label().to_lowercase()) } else { String::new() };
    format!("{ty}{usage}{lanes}{level}")
}

pub fn level_note(level: f32) -> Option<(String, bool)> {
    if level <= nd_sim::roads::TUNNEL_LEVEL {
        Some((format!("TUNNEL: {:.0} m down, bored under streets, water and buildings; joins other tunnels, climbs to a portal where it meets a street.", -level), true))
    } else if level < 0.0 {
        Some((format!("A cutting, open to the sky: {:.0} m more down and it is a tunnel.", level - nd_sim::roads::TUNNEL_LEVEL), false))
    } else if level >= nd_sim::roads::VIADUCT_LEVEL {
        Some(("A viaduct on pillars: passes over the roads under it.".into(), false))
    } else {
        None
    }
}

/// [r34-offroad] What each surface means, for its button; [r37-app]
/// (audit 80) its figures and lists from the sim's own rules.
fn surface_hint(s: nd_sim::roads::WaySurface) -> String {
    use crate::remote::offroad::{limit_kmh, track_uses, upmarket_districts, who_drives_tracks};
    use nd_sim::roads::WaySurface;
    match s {
        WaySurface::Paved => "A paved street: kerbs, pavements, the street's limit, every vehicle.".into(),
        WaySurface::Gravel => format!("A gravel road: cheap to keep (never resurfaced), no kerbs or pavements, {:.0} km/h and bumpy. Only off-road vehicles ({}) use it; other traffic goes round, except to a place on it. Only {} zone along it (never in an upmarket district: {}); land along it is cheap. Pave it later from the Edit tool.", limit_kmh(WaySurface::Gravel), who_drives_tracks(), track_uses(), upmarket_districts()),
        WaySurface::Dirt => format!("A dirt track: never resurfaced either, {:.0} km/h, rougher, and mud in the rain. Off-road vehicles only, as gravel.", limit_kmh(WaySurface::Dirt)),
    }
}

pub fn preset_hint(label: &str) -> &'static str {
    match label {
        "Tunnel" => "A road 8 m under the ground: passes under streets, water and buildings without taking them; joins other tunnels; start or end it on a street to make a portal ramp. Switches to the underground view",
        "Path" => "Preset: a footpath, walkers and bikes only",
        "Rail" => "Railway track: trains only, never fronts lots",
        "Lane" => "One lane each way",
        "Street" => "Preset: two lanes each way, cars and walkers (pavements, lots along it)",
        "Avenue" => "Three lanes each way",
        "One-way" => "A one-way street",
        "On-ramp" => "Preset: one lane, one way, cars only (a slip road on or off a highway)",
        "Custom" => "The dials match no preset",
        "Ramp" => "One lane, one direction: slip roads onto a highway",
        "Highway" => "Preset: one carriageway of four lanes, one way, cars only: 25 m/s, no frontage, grade-separated; draw one each way and join them with ramps",
        "Roundabout" => "A one-way ring with give-way entries: click to stamp it over roads and junctions",
        "Interchange" => "A diamond interchange: click across the highway; a street under it, four ramps, a signalled junction each side",
        _ => "",
    }
}

/// Colour for a figure that should worry the player.
pub fn warn_if(cond: bool, text: String) -> egui::RichText {
    let t = egui::RichText::new(text);
    if cond { t.color(WARN) } else { t }
}

/// [r19-ui2] (UI-19) A tool's one-line hint, the full how-to on hover (as
/// the Inspect tool's).
fn short_hint(ui: &mut egui::Ui, tool: Tool) {
    ui.label(egui::RichText::new(help::tool_short(tool)).small().weak()).on_hover_text(help::tool_hint(tool));
}
