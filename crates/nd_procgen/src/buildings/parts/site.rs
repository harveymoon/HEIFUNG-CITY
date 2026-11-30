//! Site furniture: trees, lamp posts, benches, bins and bollards, placed
//! through the lot's [`Frame`]. [r13-detail] Trees, benches and bins are
//! drawn by the shared prop library (`crate::props`).

#[allow(unused_imports)]
use super::*;

// ── site ─────────────────────────────────────────────────────────────────────

/// [sc-nature] The share of a lot tree's `canopy` that is its crown's
/// radius. The styles size and place their trees with `canopy` about the
/// crown's width (the round tree drew a crown 0.94 x canopy across), and
/// keep them that far inside their lots; [`crate::props::tree`] takes the
/// crown's radius, so the lot wrappers hand it on at this share and a lot
/// tree keeps the footprint its style planned.
pub const LOT_CROWN: f32 = 0.47;

/// [sc-nature] Grown garden and lot trees: at least 7 m tall, the low end
/// of grown street trees (7-12 m, USDA Urban Tree Database, McPherson et
/// al. 2016) so a garden tree and the street tree outside are the same
/// age (RHS: garden trees reach 8-12 m in 10-20 years); at most 15 m.
pub const LOT_TREE_MIN_H: f32 = 7.0;
pub const LOT_TREE_MAX_H: f32 = 15.0;
/// The narrowest crown a grown tree has against its height: fastigiate
/// cultivars, e.g. Carpinus betulus 'Frans Fontaine' 8-12 m tall, 2.5-4 m
/// across (RHS), about 0.25-0.33.
pub const NARROWEST_CROWN: f32 = 0.25;

/// [sc-nature] [tree-size] The whole height and crown radius of a lot tree
/// a style asks for as `h` (the old crown middle) and `canopy` (about its
/// crown's width). The crown keeps the footprint the style planned
/// (`LOT_CROWN`), so it fits its spot. The height is what the style drew
/// before (`h + 0.62 canopy + 0.15`, the old crown top), raised to a grown
/// tree's [`LOT_TREE_MIN_H`], but never taller than its crown allows
/// ([`NARROWEST_CROWN`]): a tree in a 2 m spot is a small one. They were
/// 3.5-6.5 m tall from the old values, next to 9-12 m street trees.
pub fn lot_tree_size(h: f32, canopy: f32) -> (f32, f32) {
    let rr = canopy * LOT_CROWN;
    let planned = h + 0.62 * canopy + 0.15;
    let tallest = (2.0 * rr * 1.07 / NARROWEST_CROWN).min(LOT_TREE_MAX_H);
    (planned.max(LOT_TREE_MIN_H).min(tallest), rr)
}

/// [sc-nature] [tree-size] A tree in a planter on a roof or terrace: an
/// extra-heavy nursery standard (4.0-4.5 m, Hillier Nurseries trade sizes
/// after BS 3936-1) a few years on, 4.5 m with a crown 2.4 m across, its
/// crown's lowest point 2.4 m+ over the terrace people walk on (TDAG,
/// National Highways footway clearance).
pub const PLANTER_TREE_H: f32 = 4.5;
pub const PLANTER_TREE_R: f32 = 1.2;

/// A tree on the lot for the palette's climate (round where it is dry or
/// mild, palms, conifers or birches elsewhere), sized by [`lot_tree_size`].
pub fn tree_in(g: &mut Geometry, f: &Frame, pal: &crate::palette::Palette, p: Vec2, h: f32, canopy: f32, leaf: [f32; 3]) {
    let (h, rr) = lot_tree_size(h, canopy);
    crate::climate::climate_tree(g, pal, f.to_world(p.x, p.y), h, rr, leaf);
}

pub fn tree(g: &mut Geometry, f: &Frame, p: Vec2, h: f32, canopy: f32, bark: [f32; 3], leaf: [f32; 3]) {
    tree_world(g, f.to_world(p.x, p.y), h, canopy, bark, leaf);
}

/// [r13-detail] The tree family lives in the shared prop library.
pub use crate::props::TreeKind;

/// A round tree on the ground at a world point, sized by [`lot_tree_size`].
pub fn tree_world(g: &mut Geometry, w: Vec2, h: f32, canopy: f32, bark: [f32; 3], leaf: [f32; 3]) {
    let (h, rr) = lot_tree_size(h, canopy);
    tree_kind(g, w, 0.0, TreeKind::Round, h, rr, bark, leaf);
}

/// Any tree, standing on ground at height `y` at a world point
/// ([`crate::props::tree`]).
#[allow(clippy::too_many_arguments)]
pub fn tree_kind(g: &mut Geometry, w: Vec2, y: f32, kind: TreeKind, h: f32, canopy: f32, bark: [f32; 3], leaf: [f32; 3]) {
    crate::props::tree(g, w, y, kind, h, canopy, bark, leaf);
}

pub fn lamp_post(g: &mut Geometry, f: &Frame, p: Vec2, h: f32, glow: [f32; 3]) {
    lamp_post_world(g, f.to_world(p.x, p.y), h, glow);
}

/// Lamp post on the lot, skipped when the point is off it or so close to
/// the edge that the lantern hangs over the street.
pub fn lamp_post_in(g: &mut Geometry, c: &Ctx, p: Vec2, h: f32, glow: [f32; 3]) {
    if c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 0.35 {
        lamp_post(g, &c.frame, p, h, glow);
    }
}

/// [r20-photo] A post-top street light: a tapered pole on a cast base
/// collar (near), a round hooded lantern on a short neck, its lit bowl
/// underneath. The lantern was a square box on a square box.
pub fn lamp_post_world(g: &mut Geometry, w: Vec2, h: f32, glow: [f32; 3]) {
    let col = rgba(CHARCOAL);
    g.part(Matte).cylinder(w, 0.12, 0.07, 0.0, h - 0.05, 8, col);
    // The hood: a shallow cone from its rim up to the neck.
    g.part(Matte).cylinder_capped(w, 0.33, 0.08, h, h + 0.22, 10, true, false, col);
    g.part(Glow).cylinder_capped(w, 0.28, 0.3, h - 0.07, h, 10, true, false, rgba(glow));
    g.lod(Lod::Near, |g| {
        g.part(Matte).cylinder_capped(w, 0.2, 0.17, 0.0, 0.55, 8, false, true, col);
        g.part(Matte).cylinder(w, 0.1, 0.1, h - 0.6, h - 0.45, 8, col);
    });
    g.lamps.push(Vec3::new(w.x, h - 0.2, w.y));
}

pub fn bench_world(g: &mut Geometry, w: Vec2, yaw: f32, wood: [f32; 3], metal: [f32; 3]) {
    crate::props::bench(g, w, yaw, wood, metal, false);
}

pub fn bin_world(g: &mut Geometry, w: Vec2, color: [f32; 3]) {
    crate::props::bin(g, w, color);
}

pub fn bollard_world(g: &mut Geometry, w: Vec2, color: [f32; 3]) {
    g.part(Matte).cylinder(w, 0.14, 0.12, 0.0, 0.9, 8, rgba(color));
}

/// Bollards `d` out from a face, pulled back to the lot edge when the
/// forecourt is shallower than asked for.
pub fn bollards(g: &mut Geometry, c: &Ctx, face: &Face, n: i32, d: f32) {
    let f = &c.frame;
    let d = d.min(c.reach_out(face) - 0.4);
    if d < -c.fd {
        return;
    }
    for i in 0..n {
        let t = -face.len * 0.4 + i as f32 * (face.len * 0.8 / (n - 1).max(1) as f32);
        face.bx(g, f, Matte, t, 0.45, d, Vec3::new(0.25, 0.9, 0.25), mul(c.palette.steel, 0.7));
    }
}
