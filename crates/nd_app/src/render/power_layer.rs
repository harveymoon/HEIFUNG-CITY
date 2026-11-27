//! [r18-power] The Power map layer (`power`): who has power, who is cut
//! first, and where it comes from.
//!
//! Over a dimmed city (`focus::Focus::Density`) every building that draws
//! power is outlined by its supply now (`nd_sim::world::power_map::Supply`):
//! green full, amber cut back, red dark. A building that is lit now but went
//! dark in the worst hour of the last day (by the sim's cut-first order,
//! `World::power_order`) gets a second, magenta ring; the food chain, kept
//! on first, a cyan one. Every plant and battery stands a meter at its lot:
//! a dim post for its nameplate (a battery: its store), the bright part what
//! it gives now (a battery: what it holds), with a label (name, MW now of
//! MW). The legend has the numbers: demand, supply, the worst hour of the
//! last day and who it cut. Measured every two seconds from
//! `World::power_map`, which the legend, the outage icons and the alert
//! read too.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use nd_sim::world::power_map::{PowerMap, Supply};
use nd_sim::{GridAsset, World};

use super::Overlays;
use crate::sim::{Sim, SimSet};

pub(super) struct PowerLayerPlugin;

impl Plugin for PowerLayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, power_gizmos.in_set(SimSet::Sync).after(super::lift_movers))
            .add_systems(bevy_egui::EguiPrimaryContextPass, plant_labels.after(crate::ui::side_panel));
    }
}

/// A building's ring by its supply (linear, over 1 to bloom over the
/// dimmed city).
pub fn supply_color(s: Supply) -> [f32; 3] {
    match s {
        Supply::Full => [0.15, 0.85, 0.3],
        Supply::Cut => [1.0, 0.62, 0.08],
        Supply::Dark => [1.0, 0.1, 0.08],
    }
}

/// The second ring round a building lit now that went dark in the worst hour.
pub const CUT_AT_WORST_COLOR: [f32; 3] = [0.95, 0.1, 0.85];
/// The inner ring of the food chain, kept on first.
pub const FOOD_COLOR: [f32; 3] = [0.1, 0.9, 1.0];
/// A plant's meter.
pub const PLANT_COLOR: [f32; 3] = [1.0, 0.85, 0.2];
/// A battery's meter.
pub const BATTERY_COLOR: [f32; 3] = [0.3, 1.0, 0.55];

/// The map as last measured, for the legend and the alert (measuring every
/// frame is too dear).
/// [RA8] Shared, so a read each legend frame is a pointer copy.
static LAST: std::sync::Mutex<Option<std::sync::Arc<PowerMap>>> = std::sync::Mutex::new(None);

/// The power map as last measured by the layer; `None` until it has been on.
pub fn power_summary() -> Option<std::sync::Arc<PowerMap>> {
    LAST.lock().ok().and_then(|g| g.clone())
}

fn lot_ring(w: &World, l: &nd_sim::Lot, inset: f32, lift: f32) -> Vec<Vec3> {
    l.polygon
        .iter()
        .chain(l.polygon.first())
        .map(|p| {
            let q = *p + (l.center - *p).normalize_or_zero() * inset;
            Vec3::new(q.x, w.surface_height(q) + lift, q.y)
        })
        .collect()
}

/// A lot as the layer draws it: what its buildings ask for and get.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LotState {
    pub need_mw: f32,
    pub got_mw: f32,
    /// Buildings on it, and how many of them are dark.
    pub buildings: u32,
    pub dark: u32,
    pub food: bool,
    pub cut_at_worst: bool,
}

impl LotState {
    /// The lot's supply: its draw-weighted share; a lot with no draw now
    /// (shut for the night) by its buildings' own shares.
    pub fn supply(&self) -> Supply {
        if self.need_mw > 1e-4 {
            Supply::of(self.got_mw / self.need_mw)
        } else if self.dark == self.buildings && self.buildings > 0 {
            Supply::Dark
        } else if self.dark > 0 {
            Supply::Cut
        } else {
            Supply::Full
        }
    }
}

/// Fold the map's buildings by lot, in lot order.
pub fn lot_states(map: &PowerMap) -> Vec<(nd_sim::LotId, LotState)> {
    let mut by: std::collections::BTreeMap<nd_sim::LotId, LotState> = Default::default();
    for s in &map.spots {
        let e = by.entry(s.lot).or_default();
        e.need_mw += s.need_mw;
        e.got_mw += s.need_mw * s.share;
        e.buildings += 1;
        if s.supply() == Supply::Dark {
            e.dark += 1;
        }
        e.food |= s.food;
        e.cut_at_worst |= s.cut_at_worst;
    }
    by.into_iter().collect()
}

/// One plant's or battery's meter: where it stands, its post's height and
/// the lit share, and its label.
#[derive(Clone)]
struct Meter {
    at: Vec3,
    full: f32,
    share: f32,
    color: [f32; 3],
    label: String,
    /// The label far out: just the figures.
    short: String,
    lots: Vec<nd_sim::LotId>,
}

/// A meter's post: a metre for every 2 MW (a battery: every 2 MWh), 12 to
/// 160 m.
fn post_height(mw: f32) -> f32 {
    (mw * 0.5).clamp(12.0, 160.0)
}

fn meters(w: &World) -> Vec<Meter> {
    let mut out = Vec::new();
    for r in w.plant_rows() {
        let lots: Vec<&nd_sim::Lot> = r.lots.iter().filter_map(|l| w.lots.get(*l)).collect();
        if lots.is_empty() {
            continue;
        }
        let c = lots.iter().map(|l| l.center).fold(nd_sim::Vec2::ZERO, |a, b| a + b) / lots.len() as f32;
        let at = Vec3::new(c.x, w.surface_height(c) + 1.0, c.y);
        let state = if r.pending { " (being built)" } else if r.derelict { " (derelict)" } else { "" };
        match r.asset {
            GridAsset::Battery(_) => {
                let share = if r.capacity_mwh > 0.0 { r.charge_mwh / r.capacity_mwh } else { 0.0 };
                let flow = if r.now_mw > 0.05 { format!("giving {:.0} MW", r.now_mw) } else if r.now_mw < -0.05 { format!("charging {:.0} MW", -r.now_mw) } else { "idle".to_string() };
                out.push(Meter { at, full: post_height(r.capacity_mwh), share, color: BATTERY_COLOR, label: format!("{} · {:.0}/{:.0} MWh, {flow}{state}", r.name, r.charge_mwh, r.capacity_mwh), short: format!("{:.0}/{:.0} MWh", r.charge_mwh, r.capacity_mwh), lots: r.lots.clone() });
            }
            _ => {
                let share = if r.capacity_mw > 0.0 { (r.now_mw / r.capacity_mw).clamp(0.0, 1.0) } else { 0.0 };
                out.push(Meter { at, full: post_height(r.capacity_mw), share, color: PLANT_COLOR, label: format!("{} · {:.0} of {:.0} MW{state}", r.name, r.now_mw.max(0.0), r.capacity_mw), short: format!("{:.0}/{:.0} MW", r.now_mw.max(0.0), r.capacity_mw), lots: r.lots.clone() });
            }
        }
    }
    out
}

/// What the layer draws, worked out every two seconds.
#[derive(Default)]
struct Drawn {
    at: f32,
    rings: Vec<(Vec<Vec3>, Color)>,
    meters: Vec<Meter>,
}

fn power_gizmos(sim: Res<Sim>, overlays: Res<Overlays>, lighting: Res<super::Lighting>, time: Res<Time>, mut cache: Local<Option<Drawn>>, mut gizmos: Gizmos<super::layers::LoadGizmos>) {
    if lighting.heat || !overlays.power {
        *cache = None;
        return;
    }
    let now = time.elapsed_secs();
    if cache.as_ref().is_none_or(|d| now - d.at >= 2.0) || sim.full_rebuild {
        let w = &sim.world;
        let map = w.power_map();
        let glow = |c: [f32; 3], k: f32| Color::linear_rgb(c[0] * k, c[1] * k, c[2] * k);
        let mut rings = Vec::with_capacity(map.spots.len() + 64);
        // One ring set per lot (a lot can hold several buildings: shops
        // under flats, back lots): the lot's draw-weighted share, a second
        // ring when something on it went dark in the worst hour though lit
        // now, a third when the food chain works there.
        for (lot, l) in lot_states(&map) {
            let Some(poly) = w.lots.get(lot) else { continue };
            let sup = l.supply();
            let k = if sup == Supply::Full { 1.1 } else { 2.2 };
            rings.push((lot_ring(w, poly, 1.2, 0.8), glow(supply_color(sup), k)));
            if sup == Supply::Full && l.cut_at_worst {
                rings.push((lot_ring(w, poly, 3.0, 1.0), glow(CUT_AT_WORST_COLOR, 1.8)));
            }
            if l.food {
                rings.push((lot_ring(w, poly, 4.5, 1.2), glow(FOOD_COLOR, 1.2)));
            }
        }
        let meters = meters(w);
        // Each plant's and battery's lots outlined in its meter's colour.
        for m in &meters {
            for l in m.lots.iter().filter_map(|l| w.lots.get(*l)) {
                rings.push((lot_ring(w, l, 1.2, 0.8), glow(m.color, 1.8)));
            }
        }
        if let Ok(mut g) = LAST.lock() {
            *g = Some(std::sync::Arc::new(map));
        }
        *cache = Some(Drawn { at: now, rings, meters });
    }
    let Some(d) = cache.as_ref() else { return };
    for (pts, c) in &d.rings {
        gizmos.linestrip(pts.iter().copied(), *c);
    }
    for m in &d.meters {
        let dim = Color::linear_rgb(m.color[0] * 0.35, m.color[1] * 0.35, m.color[2] * 0.35);
        let lit = Color::linear_rgb(m.color[0] * 2.6, m.color[1] * 2.6, m.color[2] * 2.6);
        let top = m.at + Vec3::Y * m.full;
        let mid = m.at + Vec3::Y * (m.full * m.share);
        // Two posts side by side read as one thick meter from afar.
        for dx in [-1.2f32, 1.2] {
            let off = Vec3::new(dx, 0.0, 0.0);
            gizmos.line(m.at + off, top + off, dim);
            if m.share > 0.01 {
                gizmos.line(m.at + off, mid + off, lit);
            }
        }
        // A cap at the nameplate and a tick at the level.
        gizmos.line(top - Vec3::X * 4.0, top + Vec3::X * 4.0, dim);
        gizmos.circle(Isometry3d::new(m.at, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)), 10.0, lit);
    }
}

/// Each plant's and battery's label over its meter.
fn plant_labels(mut contexts: EguiContexts, sim: Res<Sim>, overlays: Res<Overlays>, flags: Res<crate::ui::UiFlags>, cams: Query<(&Camera, &GlobalTransform), With<crate::camera::OrbitCamera>>, mut cache: Local<(f64, Vec<Meter>)>) -> Result {
    if !overlays.power {
        return Ok(());
    }
    let Some((camera, gt)) = cams.iter().next() else { return Ok(()) };
    let ctx = contexts.ctx_mut()?;
    if crate::ui::city_data::is_open(ctx) {
        return Ok(());
    }
    let now = ctx.input(|i| i.time);
    if now - cache.0 > 2.0 || cache.1.is_empty() && now - cache.0 > 0.5 {
        *cache = (now, meters(&sim.world));
    }
    let screen = flags.map_rect(ctx.viewport_rect());
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("power_labels"))).with_clip_rect(screen);
    let cam = gt.translation();
    // Nearest first; one that would cover another is left out, and far
    // out a meter says only its MW.
    let mut order: Vec<(f32, &Meter)> = cache.1.iter().map(|m| (m.at.distance(cam), m)).filter(|(d, _)| *d < 4000.0).collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut placed: Vec<egui::Rect> = Vec::new();
    for (d, m) in order {
        let top = m.at + Vec3::Y * (m.full + 6.0);
        let Ok(v) = camera.world_to_viewport(gt, top) else { continue };
        let at = crate::ui::theme::to_points(ctx, v);
        if !screen.contains(at) {
            continue;
        }
        let c = m.color;
        let col = egui::Color32::from(egui::Rgba::from_rgb(c[0], c[1], c[2]));
        let text = if d > 1200.0 { m.short.clone() } else { m.label.clone() };
        let galley = painter.layout_no_wrap(text, crate::ui::theme::small(), egui::Color32::WHITE);
        let rect = egui::Rect::from_center_size(at - egui::vec2(0.0, 10.0), galley.size() + egui::vec2(10.0, 4.0));
        if placed.iter().any(|p| p.expand(2.0).intersects(rect)) {
            continue;
        }
        placed.push(rect);
        painter.rect_filled(rect, 3.0, egui::Color32::from_black_alpha(190));
        painter.rect_stroke(rect, 3.0, egui::Stroke::new(1.5, col), egui::StrokeKind::Outside);
        painter.galley(rect.min + egui::vec2(5.0, 2.0), galley, egui::Color32::WHITE);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supply_colours_differ_and_posts_are_bounded() {
        assert_ne!(supply_color(Supply::Full), supply_color(Supply::Dark));
        assert_ne!(supply_color(Supply::Cut), supply_color(Supply::Dark));
        assert_eq!(post_height(0.0), 12.0);
        assert_eq!(post_height(10_000.0), 160.0);
        assert!(post_height(120.0) > post_height(25.0));
    }

    /// Shops under flats share a lot: one ring by the lot's weighted share.
    #[test]
    fn a_lot_is_coloured_by_its_draw_weighted_share() {
        use nd_sim::world::power_map::PowerSpot;
        let mut lots: slotmap::SlotMap<nd_sim::LotId, ()> = Default::default();
        let mut bs: slotmap::SlotMap<nd_sim::BuildingId, ()> = Default::default();
        let (a, b) = (lots.insert(()), lots.insert(()));
        let mut spot = |lot, share: f32, need, food| PowerSpot { id: bs.insert(()), lot, share, need_mw: need, food, tier: nd_sim::Tier::Low, cut_at_worst: share < 1.0 };
        let map = PowerMap { spots: vec![spot(a, 0.0, 3.0, false), spot(a, 1.0, 1.0, true), spot(b, 1.0, 2.0, false)], ..Default::default() };
        let st = lot_states(&map);
        assert_eq!(st.len(), 2);
        let la = st.iter().find(|(l, _)| *l == a).unwrap().1;
        assert_eq!(la.buildings, 2);
        assert!(la.food && la.cut_at_worst);
        assert_eq!(la.supply(), Supply::Cut, "a quarter of its draw lit");
        assert_eq!(st.iter().find(|(l, _)| *l == b).unwrap().1.supply(), Supply::Full);
    }
}
