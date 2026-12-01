//! [r18-power] Power outages in the main view, with no layer on.
//!
//! - **Outage icons**: a lightning bolt over every building losing power
//!   (amber: cut back) or in blackout (red, struck through), at its roof,
//!   like the map pins. They cluster on the screen (one icon and a count
//!   for every building under it), the cells growing as the camera pulls
//!   out, and fade with distance, so a city-wide blackout reads as a few
//!   dozen marks, not thousands. Hovering one says what it stands for. A
//!   View window setting turns them off.
//! - **Short-of-power alert**: when the city goes short (less than 98% of
//!   demand served), a toast (logged in the Alerts window) and a card at
//!   the top right: how many MW short now and the worst hour of the last
//!   day, how many buildings are dark and whether the food chain is hit, a
//!   "Show me" that opens the Power map layer, "Build" that takes the
//!   Buildings tool, and a hint of what to build that fits this map
//!   (`World::power_fits`). Dismissed, it comes back when the city goes
//!   short again after a recovery, or the next day.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use nd_sim::world::power_map::{PowerMap, Supply, FULL_SHARE};
use nd_sim::{BuildingId, World};

use super::{UiFlags, IVORY, WARN};
use crate::render::Overlays;
use crate::sim::Sim;

pub struct PowerAlertPlugin;

impl Plugin for PowerAlertPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Outages>().add_systems(EguiPrimaryContextPass, (outage_icons.after(super::side_panel), short_alert.after(super::side_panel)));
    }
}

/// Icons are not drawn past this distance from the camera (metres).
const ICON_RANGE: f32 = 6000.0;
/// Full strength up to this distance, fading to [`FAR_ALPHA`] at [`FADE_TO`].
const FADE_FROM: f32 = 700.0;
const FADE_TO: f32 = 3500.0;
const FAR_ALPHA: f32 = 0.5;

/// The buildings without full power, read again every second.
#[derive(Resource, Default)]
pub struct Outages {
    at: f64,
    generation: u64,
    /// (building, roof point, supply)
    list: Vec<(BuildingId, Vec3, Supply)>,
}

/// How many icons the last frame drew, and over how many buildings (for the
/// frame-cost measurement through the remote API).
static DRAWN: [std::sync::atomic::AtomicU32; 2] = [std::sync::atomic::AtomicU32::new(0), std::sync::atomic::AtomicU32::new(0)];

fn set_drawn(icons: u32, buildings: u32) {
    DRAWN[0].store(icons, std::sync::atomic::Ordering::Relaxed);
    DRAWN[1].store(buildings, std::sync::atomic::Ordering::Relaxed);
}

/// `status.render.outage_icons`: icons drawn last frame and the buildings
/// under them, and whether they are on.
pub fn icons_json() -> serde_json::Value {
    use std::sync::atomic::Ordering;
    serde_json::json!({ "on": super::theme::power_icons_on(), "icons": DRAWN[0].load(Ordering::Relaxed), "buildings": DRAWN[1].load(Ordering::Relaxed) })
}

/// Every building drawing power with less than its full share: its roof
/// (a little over it) and how it stands.
pub fn outage_list(w: &World) -> Vec<(BuildingId, Vec3, Supply)> {
    w.buildings
        .iter()
        .filter(|(_, b)| b.powered < FULL_SHARE && nd_sim::power::demand_mw(b) > 0.0)
        .filter_map(|(id, b)| {
            let c = w.lots.get(b.lot)?.center;
            let roof = b.floors as f32 * 3.6 + 4.0;
            Some((id, Vec3::new(c.x, w.surface_height(c) + roof + 8.0, c.y), Supply::of(b.powered)))
        })
        .collect()
}

/// A screen cell of icons: where it goes, how many, the worst of them, the
/// nearest one's distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cluster {
    pub pos: egui::Pos2,
    pub count: u32,
    pub dark: u32,
    pub dist: f32,
}

/// Fold screen points into cells of `cell` points: one cluster a cell, at
/// the mean of its members, nearest-first order kept stable by cell.
pub fn cluster(points: &[(egui::Pos2, Supply, f32)], cell: f32) -> Vec<Cluster> {
    let mut cells: std::collections::HashMap<(i32, i32), (egui::Vec2, u32, u32, f32)> = Default::default();
    for &(p, s, d) in points {
        let key = ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32);
        let e = cells.entry(key).or_insert((egui::Vec2::ZERO, 0, 0, f32::INFINITY));
        e.0 += p.to_vec2();
        e.1 += 1;
        if s == Supply::Dark {
            e.2 += 1;
        }
        e.3 = e.3.min(d);
    }
    let mut out: Vec<((i32, i32), Cluster)> = cells.into_iter().map(|(k, (sum, n, dark, dist))| (k, Cluster { pos: (sum / n as f32).to_pos2(), count: n, dark, dist })).collect();
    out.sort_by_key(|(k, _)| *k);
    out.into_iter().map(|(_, c)| c).collect()
}

/// How strong an icon `d` metres away is drawn.
pub fn fade(d: f32) -> f32 {
    if d <= FADE_FROM {
        1.0
    } else {
        let t = ((d - FADE_FROM) / (FADE_TO - FADE_FROM)).clamp(0.0, 1.0);
        1.0 - t * (1.0 - FAR_ALPHA)
    }
}

/// The cell size in points for a camera `orbit` metres out: close up every
/// building has its own icon; over the whole city they gather.
pub fn cell_for(orbit: f32) -> f32 {
    (30.0 + orbit * 0.045).clamp(30.0, 140.0)
}

/// Paint one outage icon: a dark disc, a bolt, struck through when dark,
/// and a count beside it for a cluster.
fn paint_icon(p: &egui::Painter, c: &Cluster, size: f32, alpha: f32) {
    let hot = c.dark > 0;
    let col = if hot { egui::Color32::from_rgb(255, 60, 45) } else { egui::Color32::from_rgb(255, 170, 40) };
    let col = col.gamma_multiply(alpha);
    let r = size * 0.5;
    let at = c.pos;
    p.circle(at, r, egui::Color32::from_rgba_unmultiplied(10, 8, 16, (225.0 * alpha) as u8), egui::Stroke::new(1.5, col));
    // The bolt.
    let k = r / 10.0;
    let pts = [(-1.5, -7.5), (4.5, -7.5), (1.0, -1.5), (5.0, -1.5), (-3.0, 8.0), (-0.5, 1.0), (-4.5, 1.0)];
    let bolt: Vec<egui::Pos2> = pts.iter().map(|(x, y)| at + egui::vec2(x * k, y * k)).collect();
    p.add(egui::Shape::line(bolt.iter().copied().chain(std::iter::once(bolt[0])).collect(), egui::Stroke::new(1.3, col)));
    if hot {
        p.line_segment([at + egui::vec2(-r * 0.72, -r * 0.72), at + egui::vec2(r * 0.72, r * 0.72)], egui::Stroke::new(1.6, col));
    }
    if c.count > 1 {
        let text = if c.count >= 1000 { format!("{:.1}k", c.count as f32 / 1000.0) } else { c.count.to_string() };
        let g = p.layout_no_wrap(text, egui::FontId::proportional((size * 0.55).max(10.0)), IVORY.gamma_multiply(alpha));
        let rect = egui::Rect::from_min_size(at + egui::vec2(r * 0.55, -r * 1.15), g.size() + egui::vec2(6.0, 2.0));
        p.rect_filled(rect, 4.0, col.gamma_multiply(0.85));
        p.galley(rect.min + egui::vec2(3.0, 1.0), g, IVORY);
    }
}

/// The outage icons over the map.
#[allow(clippy::too_many_arguments)]
pub(crate) fn outage_icons(mut contexts: EguiContexts, sim: Res<Sim>, flags: Res<UiFlags>, overlays: Res<Overlays>, mut outages: ResMut<Outages>, cams: Query<(&Camera, &GlobalTransform, &crate::camera::OrbitCamera)>) -> Result {
    let Some((camera, gt, orbit)) = cams.iter().next() else { return Ok(()) };
    let ctx = contexts.ctx_mut()?;
    // The Power layer rings every building itself: no icons over it.
    if crate::ui::city_data::is_open(ctx) || !super::theme::power_icons_on() || overlays.power {
        set_drawn(0, 0);
        return Ok(());
    }
    let now = ctx.input(|i| i.time);
    if now - outages.at >= 1.0 || outages.generation != sim.generation {
        outages.list = outage_list(&sim.world);
        outages.at = now;
        outages.generation = sim.generation;
    }
    if outages.list.is_empty() {
        set_drawn(0, 0);
        return Ok(());
    }
    let screen = flags.map_rect(ctx.content_rect()).shrink(4.0);
    let eye = gt.translation();
    let mut pts: Vec<(egui::Pos2, Supply, f32)> = Vec::with_capacity(outages.list.len().min(4096));
    for &(_, at, s) in &outages.list {
        let d = at.distance(eye);
        if d > ICON_RANGE {
            continue;
        }
        let Ok(v) = camera.world_to_viewport(gt, at) else { continue };
        let pos = super::theme::to_points(ctx, v);
        if screen.contains(pos) {
            pts.push((pos, s, d));
        }
    }
    let clusters = cluster(&pts, cell_for(orbit.distance));
    set_drawn(clusters.len() as u32, pts.len() as u32);
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("power_outage_icons"))).with_clip_rect(screen);
    // [r24-cursor] The pointer, or the remote API's pin; over a window
    // the icons under it are not hovered.
    let hover = super::cursor_info::pointer(ctx).filter(|_| super::cursor_info::pin(ctx).is_some() || !flags.pointer_over_ui);
    let mut tip: Option<String> = None;
    for c in &clusters {
        let alpha = fade(c.dist);
        let size = (22.0 - (c.dist / 400.0)).clamp(14.0, 22.0) + if c.count > 1 { 2.0 } else { 0.0 };
        paint_icon(&painter, c, size, alpha);
        if hover.is_some_and(|h| h.distance(c.pos) <= size * 0.6) {
            let cut = c.count - c.dark;
            let what = match (c.dark, cut) {
                (0, 1) => "a building with its power cut back".to_string(),
                (1, 0) => "a building in blackout".to_string(),
                (d, 0) => format!("{d} buildings in blackout"),
                (0, k) => format!("{k} buildings with their power cut back"),
                (d, k) => format!("{d} buildings in blackout, {k} cut back"),
            };
            tip = Some(format!("{what}: the city is short of power. The Power map layer shows who is cut first."));
        }
    }
    // [r24-cursor] A map-icon tip in the one cursor box: a tool's verdict wins over it.
    if let Some(text) = tip {
        use super::cursor_info::{submit, CursorInfo, Line, Priority};
        submit(ctx, CursorInfo::new("power_outage", Priority::MapIcon, "Power outage", vec![Line::plain(text)]));
    }
    Ok(())
}

/// The alert card's state.
#[derive(Default)]
struct AlertState {
    /// Short at the last check.
    short: bool,
    /// Dismissed: (game day) it stays away until the city recovers or the
    /// day turns.
    dismissed: Option<u32>,
    /// The map and the plant fits as last read (every two seconds while
    /// short).
    read_at: f64,
    /// [RA8] Shared: the card reads it every frame.
    map: Option<std::sync::Arc<PowerMap>>,
    fits: Vec<nd_sim::world::power_map::PlantFit>,
    generation: u64,
}

/// "19:00".
fn hh(h: u8) -> String {
    format!("{h:02}:00")
}

/// The line on what to build: the kinds that fit this map and help in the
/// evening (or whenever the worst hour is), with how many it would take.
pub fn build_hint(short_mw: f32, worst_hour: Option<u8>, fits: &[nd_sim::world::power_map::PlantFit]) -> String {
    let evening = worst_hour.is_none_or(|h| !(8..=16).contains(&h));
    let options: Vec<String> = fits
        .iter()
        .filter(|f| f.fits && (f.helps_evening || !evening))
        .map(|f| {
            let n = (short_mw / f.kind.capacity_mw()).ceil().max(1.0) as u32;
            let what = match f.kind {
                nd_sim::PowerPlantKind::Wind => " (when windy)",
                nd_sim::PowerPlantKind::Hydro => " (by a fast river)",
                nd_sim::PowerPlantKind::Geothermal => " (on hot ground)",
                nd_sim::PowerPlantKind::Tidal => " (on the shore)",
                _ => "",
            };
            format!("{n} {}{what}", f.kind.short())
        })
        .collect();
    let mut s = if options.is_empty() { "Build power plants (Buildings, Power).".to_string() } else { format!("To cover {:.0} MW: {} plants (each, or a mix).", short_mw, options.join(", ")) };
    let no: Vec<&str> = fits.iter().filter(|f| !f.fits).map(|f| f.kind.short()).collect();
    if !no.is_empty() {
        s.push_str(&format!(" Not on this map: {}.", no.join(", ")));
    }
    if evening && fits.iter().any(|f| f.kind == nd_sim::PowerPlantKind::Solar) {
        s.push_str(" Solar makes nothing after dark.");
    }
    let large = nd_sim::BatteryKind::Large;
    s.push_str(&format!(" Batteries fill on cheap night power: a {} gives {:.0} MW for {:.0} h at the peak.", large.label().to_lowercase(), large.max_mw(), large.capacity_mwh() / large.max_mw()));
    s
}

/// The toast when the city goes short.
pub fn short_toast(m: &PowerMap) -> String {
    let dark = m.dark + m.cut;
    let mut s = format!("Power short: {:.0} MW of {:.0} MW demand unmet now, {dark} building{} without full power.", m.short_mw, m.demand_mw, if dark == 1 { "" } else { "s" });
    if let Some(w) = m.worst.as_ref().filter(|w| w.short_mw > m.short_mw + 1.0) {
        s.push_str(&format!(" Worst in the last day: {:.0} MW at {}.", w.short_mw, hh(w.hour)));
    }
    s.push_str(" Power map layer: who is cut first.");
    s
}

#[allow(clippy::too_many_arguments)]
fn short_alert(mut contexts: EguiContexts, sim: Res<Sim>, mut flags: ResMut<UiFlags>, mut overlays: ResMut<Overlays>, mut tools: ResMut<crate::tools::ToolState>, mut st: Local<AlertState>) -> Result {
    let ctx = contexts.ctx_mut()?;
    let w = &sim.world;
    let p = &w.economy.power;
    let short = p.demand_mw > 0.0 && p.served < FULL_SHARE;
    let now = ctx.input(|i| i.time);
    let day = w.clock.day() as u32;
    if st.generation != sim.generation {
        // A new or loaded city starts over: one already short says so.
        *st = AlertState { generation: sim.generation, ..Default::default() };
    }
    if short && (st.map.is_none() || now - st.read_at >= 2.0) {
        st.map = Some(std::sync::Arc::new(w.power_map()));
        if st.fits.is_empty() || now - st.read_at >= 30.0 {
            st.fits = w.power_fits();
        }
        st.read_at = now;
    }
    if short && !st.short {
        // It just went short: say so once, and bring the card back.
        if let Some(m) = st.map.as_ref() {
            flags.message = short_toast(m);
        }
        st.dismissed = None;
    }
    if !short {
        st.dismissed = None;
    }
    st.short = short;
    if st.dismissed.is_some_and(|d| d != day) {
        st.dismissed = None;
    }
    if !short || st.dismissed.is_some() || crate::ui::city_data::is_open(ctx) || flags.photo_mode {
        return Ok(());
    }
    let Some(m) = st.map.clone() else { return Ok(()) };
    let content = flags.map_rect(ctx.content_rect());
    let layer_on = overlays.power;
    let mut dismiss = false;
    // [r19-ui2] (UI-09) The card's home is the bottom right of the map,
    // stacked above the map legend (or a toast) there: the top right is
    // where the inspector, person pane, Demand window and drive HUD open,
    // and the drive HUD was drawn right over it.
    let width = if layer_on { 250.0 } else { 350.0 };
    // A tall inspector or person pane down the right side: beside it.
    let content = beside_right_panes(ctx, content, width + 22.0);
    let bottom = stack_bottom(ctx, content, width + 22.0);
    egui::Area::new(egui::Id::new("power_short_alert"))
        .order(egui::Order::Middle)
        .fixed_pos(egui::pos2(content.right() - 12.0, bottom))
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(egui::Color32::from_rgb(8, 10, 20)).stroke(egui::Stroke::new(1.5, WARN)).show(ui, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("⚡ POWER SHORT").strong().color(WARN));
                    ui.label(egui::RichText::new(format!("{:.0} MW", m.short_mw)).strong().color(IVORY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✕").on_hover_text("Hide until the city goes short again or the day turns").clicked() {
                            dismiss = true;
                        }
                    });
                });
                // With the layer on its legend has the numbers: the card
                // keeps to its title and buttons, out of the legend's way.
                if !layer_on {
                    ui.label(egui::RichText::new(format!("Demand {:.0} MW at {}; plants {:.0}, batteries {:.0}, imported {:.0} of the {:.0} MW line.", m.demand_mw, hh(m.hour), m.plants_mw, m.battery_out_mw, m.imported_mw, m.import_line_mw)).small());
                    let off = m.dark + m.cut;
                    let food = if m.food_off > 0 { format!(", {} of them feeding people", m.food_off) } else { String::new() };
                    ui.label(egui::RichText::new(format!("{off} building{} without full power{food}.", if off == 1 { "" } else { "s" })).small().color(IVORY));
                    if let Some(wh) = m.worst.as_ref() {
                        ui.label(egui::RichText::new(format!("Worst in the last day: {:.0} MW short at {} ({} dark; {} of the last 24 hours short).", wh.short_mw, hh(wh.hour), wh.cut, m.short_hours)).small());
                    }
                    if let Some((h, mw)) = m.peak_ahead {
                        let when = if h < m.hour { "tomorrow " } else { "" };
                        ui.label(egui::RichText::new(format!("Next peak: about {mw:.0} MW {when}at {}.", hh(h))).small().weak());
                    }
                    let need = m.worst.as_ref().map_or(m.short_mw, |w| w.short_mw.max(m.short_mw));
                    ui.label(egui::RichText::new(build_hint(need, m.worst.as_ref().map(|w| w.hour), &st.fits)).small().weak());
                }
                ui.horizontal(|ui| {
                    let label = if layer_on { "Hide map" } else { "Show me" };
                    if ui.button(label).on_hover_text("The Power map layer: every building by its supply, who is cut first, the plants and what they give").clicked() {
                        crate::map_layers::set_active(&mut overlays, if layer_on { None } else { crate::map_layers::LayerId::parse("power") });
                    }
                    if ui.button("Build power").on_hover_text("The Buildings tool: plants and batteries are under Power").clicked() {
                        tools.tool = crate::tools::Tool::Buildings;
                    }
                });
            });
        });
    if dismiss {
        st.dismissed = Some(day);
    }
    Ok(())
}

/// [r19-ui2] (UI-09) The bottom edge for a card of `width` at the bottom
/// right of the map: above whatever else sat there last frame (the map
/// legend, the Edit tool's road card, a toast) where it would overlap.
fn stack_bottom(ctx: &egui::Context, content: egui::Rect, width: f32) -> f32 {
    let others = [
        egui::LayerId::new(egui::Order::Middle, egui::Id::new("map_legend")),
        egui::LayerId::new(egui::Order::Middle, egui::Id::new("road_card_edit")),
        egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("toast")),
    ];
    let rects: Vec<egui::Rect> = ctx.memory(|m| others.iter().filter(|l| m.areas().visible_last_frame(l)).filter_map(|l| m.area_rect(l.id)).collect());
    stack_above(content, width, &rects)
}

/// [r19-ui2] (UI-09) The map rect with its right edge moved left of the
/// inspector or person pane when one reaches down into the bottom right
/// corner (the inspector now grows to the map's height).
fn beside_right_panes(ctx: &egui::Context, content: egui::Rect, width: f32) -> egui::Rect {
    let panes = [egui::Id::new("inspector_window"), egui::Id::new("person_pane")];
    let mut right = content.right();
    ctx.memory(|m| {
        for id in panes {
            if !m.areas().visible_last_frame(&egui::LayerId::new(egui::Order::Middle, id)) {
                continue;
            }
            if let Some(r) = m.area_rect(id) {
                if r.right() > right - 12.0 - width && r.bottom() > content.bottom() - 200.0 && r.left() - 8.0 - width > content.left() {
                    right = right.min(r.left() - 8.0 + 12.0);
                }
            }
        }
    });
    egui::Rect::from_min_max(content.min, egui::pos2(right, content.max.y))
}

/// The bottom edge for a `width`-wide card at the map's bottom right, moved
/// up past each of `rects` that it would overlap (bottom-most first).
fn stack_above(content: egui::Rect, width: f32, rects: &[egui::Rect]) -> f32 {
    let (left, right) = (content.right() - 12.0 - width, content.right() - 12.0);
    let mut rects: Vec<egui::Rect> = rects.iter().copied().filter(|r| r.right() > left && r.left() < right).collect();
    rects.sort_by(|a, b| b.bottom().total_cmp(&a.bottom()));
    let mut bottom = content.bottom() - 12.0;
    for r in rects {
        if r.top() < bottom && r.bottom() > bottom - 40.0 {
            bottom = bottom.min(r.top() - 8.0);
        }
    }
    bottom.max(content.top() + 120.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_power_card_stacks_above_the_legend_at_the_bottom_right() {
        let content = egui::Rect::from_min_max(egui::pos2(0.0, 60.0), egui::pos2(1200.0, 1000.0));
        // Nothing there: the corner.
        assert_eq!(stack_above(content, 372.0, &[]), 988.0);
        // The legend (bottom right, 234 wide, 300 tall): above it.
        let legend = egui::Rect::from_min_max(egui::pos2(954.0, 688.0), egui::pos2(1188.0, 988.0));
        assert_eq!(stack_above(content, 372.0, &[legend]), 680.0);
        // A toast in the middle of the bottom that does not reach the card's column: ignored.
        let toast = egui::Rect::from_min_max(egui::pos2(400.0, 950.0), egui::pos2(700.0, 980.0));
        assert_eq!(stack_above(content, 372.0, &[toast]), 988.0);
        // A window high up the right side is not in the way.
        let high = egui::Rect::from_min_max(egui::pos2(900.0, 80.0), egui::pos2(1188.0, 400.0));
        assert_eq!(stack_above(content, 372.0, &[high, legend]), 680.0);
    }


    #[test]
    fn icons_cluster_by_cell_and_fade_with_distance() {
        let pts = vec![(egui::pos2(5.0, 5.0), Supply::Dark, 100.0), (egui::pos2(20.0, 10.0), Supply::Cut, 300.0), (egui::pos2(200.0, 10.0), Supply::Cut, 900.0)];
        let c = cluster(&pts, 40.0);
        assert_eq!(c.len(), 2);
        let first = c.iter().find(|c| c.count == 2).unwrap();
        assert_eq!(first.dark, 1);
        assert_eq!(first.dist, 100.0);
        assert!((first.pos.x - 12.5).abs() < 1e-3);
        // Further out, the same points fall into one cell.
        assert!(cell_for(5000.0) > cell_for(100.0));
        assert_eq!(cluster(&pts, 400.0).len(), 1);
        assert_eq!(fade(100.0), 1.0);
        assert!(fade(2000.0) < 1.0 && fade(2000.0) > FAR_ALPHA);
        assert_eq!(fade(10_000.0), FAR_ALPHA);
    }

    #[test]
    fn build_hint_leaves_out_solar_in_the_evening_and_says_what_does_not_fit() {
        let fits = vec![
            nd_sim::world::power_map::PlantFit { kind: nd_sim::PowerPlantKind::Coal, fits: true, helps_evening: true, note: "x".into() },
            nd_sim::world::power_map::PlantFit { kind: nd_sim::PowerPlantKind::Solar, fits: true, helps_evening: false, note: "y".into() },
            nd_sim::world::power_map::PlantFit { kind: nd_sim::PowerPlantKind::Tidal, fits: false, helps_evening: true, note: "this map has no sea".into() },
        ];
        let s = build_hint(350.0, Some(19), &fits);
        assert!(s.contains("To cover 350 MW: 3 coal plants"), "{s}");
        assert!(!s.contains("15 solar"), "{s}");
        assert!(s.contains("Not on this map: tidal"), "{s}");
        assert!(s.contains("Solar makes nothing after dark"));
        let noon = build_hint(30.0, Some(12), &fits);
        assert!(noon.contains("1 coal, 2 solar plants"), "{noon}");
    }
}
