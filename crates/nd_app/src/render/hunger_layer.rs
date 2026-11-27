//! [r18-hunger] The Hunger map layer: who goes hungry where, and where the
//! food is.
//!
//! Over a dimmed city (`focus::Focus::Density`) every home is outlined by
//! the share of its residents hungry now (satiety under
//! `nd_sim::world::food_need::HUNGRY_NOW`): green fed through amber to red;
//! a home where someone has gone to bed hungry two nights running (they
//! leave at four) gets a second, magenta ring. Every place selling food
//! (grocers, bakeries, cafés, kitchens cooking meals) is ringed inside its
//! lot: cyan with food on the shelf, orange sold out, grey shut (out of
//! hours or closed down). Measured every few seconds from
//! `World::hunger_map`, which the legend reads too (the hungriest
//! districts and their grocers per head).

use bevy::prelude::*;
use nd_sim::world::food_need::{HungerMap, SellerState};
use nd_sim::World;

use super::Overlays;
use crate::sim::{Sim, SimSet};

pub(super) struct HungerLayerPlugin;

impl Plugin for HungerLayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, hunger_gizmos.in_set(SimSet::Sync).after(super::lift_movers));
    }
}

/// Green (nobody hungry) through amber (half) to red (everyone).
pub fn hunger_color(share: f32) -> [f32; 3] {
    let t = share.clamp(0.0, 1.0);
    let (green, amber, red) = ([0.15, 0.85, 0.3], [1.0, 0.7, 0.1], [1.0, 0.1, 0.08]);
    let (a, b, k) = if t < 0.5 { (green, amber, t * 2.0) } else { (amber, red, (t - 0.5) * 2.0) };
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}

/// The second ring round a home with someone starving.
pub const STARVING_COLOR: [f32; 3] = [0.95, 0.1, 0.85];

/// A food seller's ring by how it stands.
pub fn seller_color(s: SellerState) -> [f32; 3] {
    match s {
        SellerState::Stocked => [0.1, 0.9, 1.0],
        SellerState::Empty => [1.0, 0.45, 0.0],
        SellerState::Shut => [0.45, 0.45, 0.5],
    }
}

/// The map as last measured, for the legend (it has only the world, and
/// measuring every frame is too dear).
/// [RA8] Shared, so a read each legend frame is a pointer copy.
static LAST: std::sync::Mutex<Option<std::sync::Arc<HungerMap>>> = std::sync::Mutex::new(None);

/// The hunger map as last measured; `None` until the layer has been on.
pub fn hunger_summary() -> Option<std::sync::Arc<HungerMap>> {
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

fn hunger_gizmos(sim: Res<Sim>, overlays: Res<Overlays>, lighting: Res<super::Lighting>, time: Res<Time>, mut cache: Local<Option<(f32, Vec<(Vec<Vec3>, Color)>)>>, mut gizmos: Gizmos<super::layers::LoadGizmos>) {
    if lighting.heat || !overlays.hunger {
        *cache = None;
        return;
    }
    let now = time.elapsed_secs();
    if cache.as_ref().is_none_or(|(at, _)| now - at >= 3.0) || sim.full_rebuild {
        let w = &sim.world;
        let map = w.hunger_map();
        let glow = |c: [f32; 3], k: f32| Color::linear_rgb(c[0] * k, c[1] * k, c[2] * k);
        let mut out = Vec::new();
        for h in &map.homes {
            let Some(l) = w.lots.get(h.lot) else { continue };
            let share = h.hungry as f32 / h.residents.max(1) as f32;
            out.push((lot_ring(w, l, 1.2, 0.8), glow(hunger_color(share), 1.8)));
            if h.starving > 0 {
                out.push((lot_ring(w, l, 3.0, 1.0), glow(STARVING_COLOR, 1.8)));
            }
        }
        for s in &map.sellers {
            let Some(l) = w.lots.get(s.lot) else { continue };
            let k = if s.state == SellerState::Shut { 1.0 } else { 2.2 };
            out.push((lot_ring(w, l, 4.5, 1.2), glow(seller_color(s.state), k)));
        }
        if let Ok(mut g) = LAST.lock() {
            *g = Some(std::sync::Arc::new(map));
        }
        *cache = Some((now, out));
    }
    if let Some((_, v)) = cache.as_ref() {
        for (pts, c) in v {
            gizmos.linestrip(pts.iter().copied(), *c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunger_colours_run_green_to_red() {
        let fed = hunger_color(0.0);
        let all = hunger_color(1.0);
        assert!(fed[1] > fed[0], "nobody hungry is green");
        assert!(all[0] > all[1] * 3.0, "everyone hungry is red");
        assert_ne!(seller_color(SellerState::Stocked), seller_color(SellerState::Empty));
    }
}
