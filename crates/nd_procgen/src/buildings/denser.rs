//! [r25-dense] (Harvey's answers 4 and 5) A block of homes made denser in
//! place, drawn on every residential style, found from the finished mesh
//! as `footing::dress` finds walls:
//!
//! - **split flats** (`Ctx::split` 1 or 2): steel cages over windows (the
//!   poor's balconies), each with a lit room behind and a washing pole
//!   above it, and air conditioners: on a share of the window slots of
//!   every wall from the first floor up, more the further it is split;
//! - **rooftop storeys** (`Ctx::rooftop`): a layer of tin and board rooms a
//!   storey over the main roof, each with a lit window (the mass is drawn
//!   that many floors lower, `generate_styled_extras`).
//!
//! The walk-up tenement draws its own (`residential::tenement`). Hashed per
//! slot, no draws: the rest of the building stays as it was.

use super::footing::{self, Wall};
use super::parts::*;
use super::{Ctx, Style};
use crate::surface::{Geometry, Lod, Surface::*};
use glam::Vec3;

/// Window slots along a wall, one every this many metres.
const SLOT: f32 = 2.6;

pub fn dress(g: &mut Geometry, c: &Ctx, style: Style) {
    if c.land_use != nd_sim::LandUse::Residential || (c.split == 0 && c.rooftop == 0) || style == Style::Tenement {
        return;
    }
    let walls = footing::walls_of(g);
    if walls.is_empty() {
        return;
    }
    if c.split > 0 {
        g.lod(Lod::Mid, |g| {
            for (k, w) in walls.iter().enumerate() {
                split_wall(g, c, w, k);
            }
        });
    }
    if c.rooftop > 0 {
        // The main roof: the top of the tallest wall standing on the
        // ground (not a parapet or a roof box).
        let roof = walls.iter().filter(|w| w.y.abs() < 0.3).map(|w| w.top).fold(0.0f32, f32::max);
        if roof > 2.0 {
            super::residential::rooftop_shacks(g, c, &c.poly, roof, c.rooftop);
        }
    }
}

/// Cages, washing and air conditioners on one wall of a split block.
fn split_wall(g: &mut Geometry, c: &Ctx, w: &Wall, k: usize) {
    let len = w.a.distance(w.b);
    if len < 4.0 || w.top - w.y < 5.0 {
        return;
    }
    let fh = c.fh().max(2.6);
    let t = (w.b - w.a) / len;
    let yaw = t.y.atan2(t.x);
    let slots = ((len - 1.2) / SLOT).floor().max(1.0) as i32;
    let step = (len - 1.2) / slots as f32;
    // From the first floor to the one under the roof.
    let first = ((w.y + fh) / fh).ceil().max(1.0) as i32;
    let last = ((w.top - 1.9) / fh).floor() as i32;
    let cage_share = 0.22 * c.split.min(2) as f32;
    let ac_share = 0.12 + 0.14 * c.split.min(2) as f32;
    let cage = mul(c.palette.steel, 0.55);
    let lamp = mul(c.palette.lamp, 0.75);
    let at = |s: f32, d: f32, y: f32| -> Vec3 {
        let p = w.a + t * s + w.out * d;
        Vec3::new(p.x, y, p.y)
    };
    for f in first..=last {
        let y = f as f32 * fh + 0.15;
        for i in 0..slots {
            let s = 0.6 + (i as f32 + 0.5) * step;
            let r = nd_sim::hash::hash01(c.seed ^ 0x5B11_D3E5, (f * 128 + i) as u64, (k as u64) << 8 | (w.a.x.to_bits() as u64 & 0xFF));
            if r < cage_share {
                // The cage: floor, roof, the two ends and the grille, 0.55 m
                // proud; a lit room behind it.
                g.part(Metal).boxed(at(s, 0.28, y), Vec3::new(1.5, 0.06, 0.56), yaw, rgba(cage));
                g.part(Metal).boxed(at(s, 0.28, y + 1.6), Vec3::new(1.5, 0.06, 0.56), yaw, rgba(cage));
                for e in [-0.73f32, 0.73] {
                    g.part(Metal).boxed(at(s + e, 0.28, y + 0.8), Vec3::new(0.04, 1.6, 0.56), yaw, rgba(cage));
                }
                g.part(Metal).boxed(at(s, 0.55, y + 0.8), Vec3::new(1.5, 1.6, 0.02), yaw, rgba(mul(cage, 0.8)));
                g.part(Glow).boxed(at(s, 0.12, y + 0.95), Vec3::new(1.1, 1.1, 0.02), yaw, rgba(lamp));
                // The washing pole out over the street above it.
                let a = at(s - 0.4, 0.6, y + 1.75);
                let b = at(s + 0.4, 1.4, y + 1.8);
                g.part(Matte).wire(a, b, 0.0, 0.025, rgba(DARK));
                g.washing.push(crate::surface::WashLine { a, b, sag: 0.05, window: true });
            } else if r < cage_share + ac_share {
                // An air conditioner under the window (a unit a room).
                g.part(Metal).boxed(at(s + 0.45, 0.24, y + 0.35), Vec3::new(0.75, 0.5, 0.45), yaw, rgba([0.78, 0.78, 0.74]));
            }
        }
    }
}
