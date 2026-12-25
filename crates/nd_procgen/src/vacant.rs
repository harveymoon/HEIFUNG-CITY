//! Vacant lots: what a parcel looks like while nobody has built on it. The
//! land's value sets the mood. Cheap land lies dormant under dead grass,
//! weeds, rubbish and tyres behind a broken fence, with a tagged wall where a
//! neighbour's plot once stood. Middling land is dirt and gravel going wild:
//! grass, shrubs, rocks, the odd young tree, an estate agent's board. Dear
//! land is kept as a tidy parklet (mown lawn, a low hedge along the front, a
//! couple of young trees and a bench) while the owner waits for the right
//! offer.
//!
//! Everything is placed in world coordinates straight from the lot polygon,
//! and every piece checks the polygon before it is placed, so odd parcels
//! (triangles, slivers, concave corners) get the same treatment as a
//! rectangle without spilling onto the street.

use crate::buildings::kit::{fence_run, hedge_run};
use crate::buildings::parts::{bench_world, bin_world, lamp_post_world, distance_to_boundary, graffiti_world, mix, mul, ragged_blob, offset_poly, pick, random_in_poly, rgba, rock_world, scrub_world, CHARCOAL, DARK};
use crate::palette::Palette;
use crate::surface::{Geometry, Lod, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::rng_for;
use nd_sim::zoning::{point_in_polygon, polygon_area};
use nd_sim::Lot;
use rand::Rng;
use std::f32::consts::TAU;

/// Land value below which a vacant lot is left to rot.
pub const LOW: f32 = 0.38;
/// Land value from which a vacant lot is kept as a parklet.
/// [pt-growth] The high tier's threshold on the compressed land value.
pub const HIGH: f32 = nd_sim::Tier::HIGH_FROM;

/// Geometry for a lot with no building and no park plan.
pub fn generate_vacant(g: &mut Geometry, lot: &Lot, land_value: f32, seed: u64, palette: &Palette) {
    let mut rng = rng_for(seed, 29);
    let mut poly = lot.polygon.clone();
    if poly.len() < 3 {
        poly = lot.corners.to_vec();
    }
    if polygon_area(&poly) < 0.0 {
        poly.reverse();
    }
    let inner = offset_poly(&poly, 0.25);
    if inner.len() < 3 || polygon_area(&inner).abs() < 4.0 {
        return;
    }
    let site = Site { inner, lot: poly, front: lot.front_edge, inward: -lot.front_dir.normalize_or_zero() };
    if land_value < LOW {
        dormant(g, &site, &mut rng, palette);
    } else if land_value < HIGH {
        wild(g, &site, &mut rng, palette);
    } else {
        parklet(g, &site, &mut rng, palette);
    }
}

/// [r15-lots] (F1) Backland no street or path reaches (a landlocked lot
/// with nothing on it): a rough meadow of long grass, scrub and a few
/// trees, kept green until a company in front joins it to its site. It
/// was a flat slab of dark earth: 51 ha of "dead ground" in Harvey's
/// day-81 city, near black at night.
pub fn generate_backland(g: &mut Geometry, lot: &Lot, seed: u64, palette: &Palette) {
    let mut rng = rng_for(seed, 31);
    let mut poly = lot.polygon.clone();
    if poly.len() < 3 {
        return;
    }
    if polygon_area(&poly) < 0.0 {
        poly.reverse();
    }
    let inner = offset_poly(&poly, 0.25);
    if inner.len() < 3 || polygon_area(&inner).abs() < 4.0 {
        return;
    }
    let site = Site { inner, lot: poly, front: lot.front_edge, inward: -lot.front_dir.normalize_or_zero() };
    let pal = palette;
    let area = site.area();
    let meadow = mix(pal.foliage_dry, pal.foliage, 0.45);
    g.part(Dirt).ground_polygon(&site.inner, 0.03, rgba(meadow));
    for _ in 0..((area / 60.0) as i32).clamp(3, 14) {
        if let Some(p) = site.sample(&mut rng, 1.0) {
            let (r, k) = (rng.random_range(1.5..4.0), rng.random_range(0.85..1.15));
            patch(g, &site, Foliage, p, r, 0.045, &mut rng, mul(mix(pal.foliage_dry, pal.foliage, 0.7), k));
        }
    }
    let mut spots = site.grid(&mut rng, 7.0, 1.5);
    spots.retain(|_| rng.random_bool(0.5));
    let max_trees = ((area / 250.0) as i32).clamp(1, 8);
    let mut trees = 0;
    for p in spots {
        let size: f32 = rng.random();
        let tint: f32 = rng.random();
        match rng.random_range(0..10) {
            0..=5 => scrub_world(g, &mut rng, p, 0.02, 0.6 + size * 0.8, mix(pal.foliage_dry, pal.foliage, 0.3 + tint * 0.5)),
            6 => rock_world(g, &mut rng, p, 0.0, 0.3 + size * 0.5, mul(pal.stone, 0.9 + tint * 0.3)),
            _ if trees < max_trees && site.inside(p, 2.5) => {
                trees += 1;
                // [sc-nature] [tree-size] Self-sown pioneers on a lot left
                // a few years (birch, sycamore, tree of heaven: 1 m+ a year
                // when young; Del Tredici 2010, Wild Urban Plants of the
                // Northeast): 4-8 m, crown 2.4-4 m across, inside the
                // 2.5 m the spot keeps from the lot edge. (Were 2.6-4.2 m
                // bushes with crowns up to 6.9 m across after the round
                // tree's arguments changed; 4-6.3 m trees before.)
                crate::trees::climate_tree(g, pal, p, rng.random_range(4.0..8.0), rng.random_range(1.2..2.0), mul(pal.foliage, rng.random_range(0.85..1.1)));
            }
            _ => {}
        }
    }
}

/// [r42-density] Leftover ground inside a dense block (backland no street
/// reaches, a plot waiting for its tower): paved from wall to wall, as every
/// such court in Hong Kong is. A small one is the block's service yard:
/// bins, condensers, crates, potted trees along the walls. A big one is a
/// pocket park: a painted ball court or a ring of benches, trees in
/// planters, lamps. `edges` is its outline; laid in 4 m squares a hand over
/// the ground, so it follows ground that is not level and no grass comes up
/// through it.
pub fn generate_court(g: &mut Geometry, edges: &[Vec2], seed: u64, palette: &Palette) {
    let mut rng = rng_for(seed, 41);
    let mut poly = edges.to_vec();
    if poly.len() < 3 {
        return;
    }
    if polygon_area(&poly) < 0.0 {
        poly.reverse();
    }
    let inner = offset_poly(&poly, 0.05);
    if inner.len() < 3 || polygon_area(&inner).abs() < 4.0 {
        return;
    }
    let mid = nd_sim::zoning::inner_center(&poly);
    // Square with its longest side.
    let n = poly.len();
    let along = (0..n).map(|i| poly[(i + 1) % n] - poly[i]).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).unwrap_or(Vec2::X).normalize_or(Vec2::X);
    let yaw = along.y.atan2(along.x);
    let across = along.perp();
    let site = Site { inner, lot: poly, front: [mid, mid], inward: across };
    let pal = palette;
    let area = site.area();
    pave(g, &site.inner, mul(pal.paving, 0.82), seed);
    // The ball court: the biggest that fits with a walk around it.
    let court = [(26.0f32, 14.0f32), (20.0, 11.0), (15.0, 8.5)].into_iter().find(|(l, w)| {
        let c = |a: f32, b: f32| mid + along * (l * 0.5 + 2.2) * a + across * (w * 0.5 + 2.2) * b;
        area > 700.0 && [c(1.0, 1.0), c(1.0, -1.0), c(-1.0, 1.0), c(-1.0, -1.0), c(1.0, 0.0), c(-1.0, 0.0), c(0.0, 1.0), c(0.0, -1.0)].iter().all(|p| site.inside(*p, 0.2))
    });
    let keep_off = |p: Vec2, r: f32| {
        let d = p - mid;
        court.is_none_or(|(l, w)| d.dot(along).abs() > l * 0.5 + r || d.dot(across).abs() > w * 0.5 + r)
    };
    if let Some((l, w)) = court {
        ball_court(g, mid, along, l, w, pal, seed);
    } else if area > 260.0 {
        // Benches in a ring around a tree.
        let r = 3.0;
        if site.inside(mid, r + 1.5) {
            planter(g, mid, yaw, 2.2, pal);
            // [tree-size] The court's one old tree in a big planter: 6-8 m
            // with a crown 3.6-5.2 m across, as the banyans and Bauhinias of
            // Hong Kong's sitting-out areas in a few cubic meters of soil.
            crate::trees::climate_tree(g, pal, mid, rng.random_range(6.0..8.0), rng.random_range(1.8..2.6), pal.foliage);
            for k in 0..4 {
                let a = yaw + k as f32 * std::f32::consts::FRAC_PI_2;
                bench_world(g, mid + Vec2::from_angle(a) * r, a + std::f32::consts::FRAC_PI_2, pal.wood, pal.steel);
            }
        }
    }
    // Trees in planters, lamps between them.
    let max = ((area / 130.0) as usize).clamp(1, 14);
    let mut trees = 0;
    for p in site.grid(&mut rng, 8.0, 2.2) {
        if trees >= max || !keep_off(p, 2.4) || p.distance(mid) < 4.5 {
            continue;
        }
        trees += 1;
        if trees % 4 == 0 {
            lamp_post_world(g, p, 4.2, mul(pal.window_warm, 1.2));
            continue;
        }
        planter(g, p, yaw, 1.6, pal);
        // [tree-size] Planter trees 4.5-6.5 m, crowns 2.6-3.8 m across
        // (semi-mature stock kept small by its box), inside the 2.2 m the
        // grid keeps from the walls.
        crate::trees::climate_tree(g, pal, p, rng.random_range(4.5..6.5), rng.random_range(1.3..1.9), mul(pal.foliage, rng.random_range(0.85..1.1)));
    }
    // The walls' foot: condensers on their frames, bins, crates, pots.
    for i in 0..n {
        let (a, b) = (site.lot[i], site.lot[(i + 1) % n]);
        let len = a.distance(b);
        if len < 4.0 {
            continue;
        }
        let d = (b - a) / len;
        let inward = Vec2::new(-d.y, d.x);
        let wall_yaw = d.y.atan2(d.x);
        let mut t = rng.random_range(1.2..3.5);
        while t < len - 1.2 {
            let p = a + d * t + inward * 0.75;
            t += rng.random_range(2.6..6.5);
            if !site.inside(p, 0.5) || !keep_off(p, 1.0) {
                continue;
            }
            let (steel, ply) = (pal.steel, pal.plywood);
            match rng.random_range(0..6) {
                0 | 1 => g.lod(Lod::Mid, |g| bx(g, Metal, p, 0.62, Vec3::new(0.95, 0.75, 0.42), wall_yaw, mul(steel, 0.95))),
                2 => bin_world(g, p, mul(steel, 0.5)),
                3 => bx(g, Wood, p, 0.35, Vec3::new(1.2, 0.7, 0.8), wall_yaw, mul(ply, 0.85)),
                4 => scrub_world(g, &mut rng, p, 0.35, 0.5, mul(pal.foliage, 0.95)),
                _ => {}
            }
        }
    }
}

/// How high over the ground a court's paving lies, m, and its ball court on
/// that (the drawn ground bulges up to a decimeter between the corners it
/// is lifted at).
const COURT_Y: f32 = 0.14;
const BALL_Y: f32 = 0.19;

/// `poly` paved in squares of about 4 m in slightly different tones.
fn pave(g: &mut Geometry, poly: &[Vec2], col: [f32; 3], seed: u64) {
    use nd_sim::zoning::clip_halfplane;
    const CELL: f32 = 4.0;
    let (lo, hi) = poly.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let (nx, ny) = (((hi.x - lo.x) / CELL).ceil().max(1.0) as i32, ((hi.y - lo.y) / CELL).ceil().max(1.0) as i32);
    for y in 0..ny {
        for x in 0..nx {
            let a = lo + Vec2::new(x as f32, y as f32) * CELL;
            let mut q = clip_halfplane(poly, a, Vec2::X);
            q = clip_halfplane(&q, a + Vec2::splat(CELL), Vec2::NEG_X);
            q = clip_halfplane(&q, a, Vec2::Y);
            q = clip_halfplane(&q, a + Vec2::splat(CELL), Vec2::NEG_Y);
            if q.len() < 3 {
                continue;
            }
            let k = 0.94 + 0.1 * nd_sim::hash::unit(nd_sim::hash::mix2(seed, ((x as u64) << 16) ^ y as u64));
            g.part(Pavers).ground_polygon(&q, COURT_Y, rgba(mul(col, k)));
        }
    }
}

/// A square concrete planter, soil in it.
fn planter(g: &mut Geometry, p: Vec2, yaw: f32, side: f32, pal: &Palette) {
    bx(g, Concrete, p, 0.25, Vec3::new(side, 0.5, side), yaw, mul(pal.stone, 0.95));
    bx(g, Soil, p, 0.51, Vec3::new(side - 0.3, 0.04, side - 0.3), yaw, pal.dirt);
}

/// A painted ball court `l` by `w`: the playing ground, its lines, a hoop
/// at each end, a mesh fence along the long sides.
pub(crate) fn ball_court(g: &mut Geometry, mid: Vec2, along: Vec2, l: f32, w: f32, pal: &Palette, seed: u64) {
    let across = along.perp();
    let yaw = along.y.atan2(along.x);
    let at = |a: f32, b: f32| mid + along * a + across * b;
    let [green, red] = [[0.15, 0.25, 0.19], [0.30, 0.16, 0.12]];
    let (base, key) = if nd_sim::hash::mix(seed, 5) % 2 == 0 { (green, red) } else { (red, green) };
    // In squares, so it lies on uneven ground.
    let (n, m) = ((l / 4.0).ceil() as i32, (w / 4.0).ceil() as i32);
    for i in 0..n {
        for j in 0..m {
            let u = |k: i32| -l * 0.5 + l * k as f32 / n as f32;
            let v = |k: i32| -w * 0.5 + w * k as f32 / m as f32;
            g.part(Asphalt).ground_polygon(&[at(u(i), v(j)), at(u(i + 1), v(j)), at(u(i + 1), v(j + 1)), at(u(i), v(j + 1))], BALL_Y, rgba(base));
        }
    }
    let (key_y, line) = (BALL_Y + 0.015, BALL_Y + 0.03);
    let white = [0.82, 0.82, 0.78];
    for s in [-1.0f32, 1.0] {
        let e = s * l * 0.5;
        g.part(Asphalt).ground_polygon(&[at(e, -1.9), at(e - s * 4.6, -1.9), at(e - s * 4.6, 1.9), at(e, 1.9)], key_y, rgba(key));
        g.part(Paint).ground_strip(&[at(e - s * 0.1, -w * 0.5), at(e - s * 0.1, w * 0.5)], 0.07, line, rgba(white));
        g.part(Paint).ground_strip(&[at(e - s * 4.6, -1.9), at(e - s * 4.6, 1.9)], 0.07, line, rgba(white));
        g.part(Paint).ground_strip(&[at(-l * 0.5, s * (w * 0.5 - 0.1)), at(0.0, s * (w * 0.5 - 0.1)), at(l * 0.5, s * (w * 0.5 - 0.1))], 0.07, line, rgba(white));
        // The hoop: post, board, ring.
        bx(g, Metal, at(e + s * 0.6, 0.0), 1.7, Vec3::new(0.16, 3.4, 0.16), yaw, mul(pal.steel, 0.6));
        bx(g, Panel, at(e - s * 0.1, 0.0), 3.35, Vec3::new(0.06, 1.05, 1.8), yaw, white);
        g.lod(Lod::Near, |g| bx(g, Metal, at(e - s * 0.4, 0.0), 3.05, Vec3::new(0.5, 0.04, 0.5), yaw, [0.75, 0.25, 0.08]));
        g.lod(Lod::Mid, |g| {
            let k = (l / 3.0) as i32;
            for i in 0..=k {
                bx(g, Metal, at(-l * 0.5 + l * i as f32 / k as f32, s * (w * 0.5 + 0.9)), 1.5, Vec3::new(0.06, 3.0, 0.06), yaw, mul(pal.steel, 0.55));
            }
            for y in [0.4f32, 1.7, 3.0] {
                bx(g, Metal, at(0.0, s * (w * 0.5 + 0.9)), y, Vec3::new(l, 0.05, 0.05), yaw, mul(pal.steel, 0.55));
            }
        });
    }
    g.part(Paint).ground_strip(&[at(0.0, -w * 0.5), at(0.0, w * 0.5)], 0.07, line, rgba(white));
}

/// The parcel in world coordinates.
struct Site {
    /// Exact outline, counter-clockwise.
    lot: Vec<Vec2>,
    /// Outline pulled in a little, for the ground.
    inner: Vec<Vec2>,
    /// The edge along the road.
    front: [Vec2; 2],
    /// Away from the road.
    inward: Vec2,
}

impl Site {
    fn area(&self) -> f32 {
        polygon_area(&self.lot).abs()
    }

    fn inside(&self, p: Vec2, margin: f32) -> bool {
        point_in_polygon(p, &self.lot) && distance_to_boundary(p, &self.lot) >= margin
    }

    fn bounds(&self) -> (Vec2, Vec2) {
        self.lot.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
    }

    /// A random point at least `margin` from the edge, if one can be found.
    fn sample(&self, rng: &mut impl Rng, margin: f32) -> Option<Vec2> {
        random_in_poly(rng, &self.lot, margin)
    }

    /// Jittered grid of points inside the lot, `margin` from the edge.
    fn grid(&self, rng: &mut impl Rng, step: f32, margin: f32) -> Vec<Vec2> {
        let (lo, hi) = self.bounds();
        let mut out = Vec::new();
        let mut y = lo.y + step * 0.5;
        while y < hi.y {
            let mut x = lo.x + step * 0.5;
            while x < hi.x {
                let p = Vec2::new(x + rng.random_range(-0.4..0.4) * step, y + rng.random_range(-0.4..0.4) * step);
                if self.inside(p, margin) {
                    out.push(p);
                }
                x += step;
            }
            y += step;
        }
        out
    }

    /// Edges that are not the frontage, with their inward normals.
    fn side_edges(&self) -> Vec<(Vec2, Vec2, Vec2)> {
        let n = self.lot.len();
        let fm = (self.front[0] + self.front[1]) * 0.5;
        let c = nd_sim::zoning::polygon_centroid(&self.lot);
        (0..n)
            .filter_map(|i| {
                let a = self.lot[i];
                let b = self.lot[(i + 1) % n];
                if ((a + b) * 0.5).distance(fm) < 0.5 {
                    return None;
                }
                let d = (b - a).normalize_or_zero();
                // Counter-clockwise outline: the interior is on the left.
                let mut inward = Vec2::new(-d.y, d.x);
                if (c - (a + b) * 0.5).dot(inward) < 0.0 {
                    inward = -inward;
                }
                Some((a, b, inward))
            })
            .collect()
    }

    /// The frontage with its inward normal and a safe inset for a fence or
    /// hedge: along the edge but pulled in so it stays on the lot.
    fn front_line(&self, inset: f32) -> (Vec2, Vec2) {
        let a = self.front[0] + self.inward * inset;
        let b = self.front[1] + self.inward * inset;
        // Shorten the ends a little so corner lots do not poke out.
        let d = (b - a).normalize_or_zero();
        (a + d * 0.6, b - d * 0.6)
    }
}

fn bx(g: &mut Geometry, s: crate::surface::Surface, p: Vec2, y: f32, size: Vec3, yaw: f32, col: [f32; 3]) {
    g.part(s).boxed(Vec3::new(p.x, y, p.y), size, yaw, rgba(col));
}

/// A flat blob on the ground, kept off the lot edge.
fn patch(g: &mut Geometry, site: &Site, s: crate::surface::Surface, p: Vec2, r: f32, y: f32, rng: &mut impl Rng, col: [f32; 3]) {
    let r = r.min(distance_to_boundary(p, &site.lot) - 0.1);
    if r < 0.4 {
        return;
    }
    // [r22-photo] Ragged, not a heptagon (same draw).
    g.part(s).ground_polygon(&ragged_blob(p.x, p.y, r, rng.random_range(0.0..TAU)), y, rgba(col));
}

/// Estate agent's board on a post, facing the road just inside the frontage.
fn sale_board(g: &mut Geometry, site: &Site, rng: &mut impl Rng, pal: &Palette, bright: bool) {
    let (a, b) = site.front_line(1.2);
    let len = a.distance(b);
    if len < 3.0 {
        return;
    }
    let p = a.lerp(b, rng.random_range(0.15..0.3));
    if !site.inside(p, 0.8) {
        return;
    }
    let d = (b - a) / len;
    let yaw = d.y.atan2(d.x);
    let post = if bright { mul(pal.steel, 0.8) } else { pal.bark };
    bx(g, if bright { Matte } else { Wood }, p, 1.2, Vec3::new(0.1, 2.4, 0.1), yaw, post);
    let board = if bright { pick(rng, &pal.panel) } else { mul(pal.plywood, 0.9) };
    bx(g, Panel, p, 2.0, Vec3::new(1.3, 0.9, 0.05), yaw, board);
    // A line of lettering towards the road.
    let face = p - site.inward * 0.04;
    bx(g, Matte, face, 2.1, Vec3::new(0.9, 0.16, 0.02), yaw, if bright { pick(rng, &pal.awning_colors) } else { DARK });
    bx(g, Matte, face, 1.85, Vec3::new(0.6, 0.1, 0.02), yaw, DARK);
}

// ── low value: dormant and trashy ────────────────────────────────────────────

fn dormant(g: &mut Geometry, site: &Site, rng: &mut impl Rng, pal: &Palette) {
    let area = site.area();
    g.part(Dirt).ground_polygon(&site.inner, 0.03, rgba(mul(pal.dirt, 0.78)));
    // Dead grass in patches, bare scrapes between.
    for _ in 0..((area / 50.0) as i32).clamp(3, 10) {
        if let Some(p) = site.sample(rng, 1.0) {
            let (r, k) = (rng.random_range(1.2..3.4), rng.random_range(0.7..1.05));
            patch(g, site, Foliage, p, r, 0.04, rng, mul(pal.foliage_dry, k));
        }
    }
    // Weeds.
    for _ in 0..((area / 30.0) as i32).clamp(4, 10) {
        if let Some(p) = site.sample(rng, 0.5) {
            let s = rng.random_range(0.35..1.0);
            bx(g, Foliage, p, s * 0.3, Vec3::new(s, s * 0.6, s * 0.8), rng.random_range(0.0..TAU), mul(pal.foliage_dry, rng.random_range(0.7..1.1)));
        }
    }
    // [r13-detail] The junk is near detail (`crate::detail`).
    g.lod(Lod::Near, |g| {
        // Rubbish: bags, boxes, sheets and bits of board.
        for _ in 0..((area / 40.0) as i32).clamp(3, 8) {
            if let Some(p) = site.sample(rng, 0.5) {
                let yaw = rng.random_range(0.0..TAU);
                match rng.random_range(0..5) {
                    0 | 1 => bx(g, Tarp, p, 0.18, Vec3::new(rng.random_range(0.4..0.8), 0.36, rng.random_range(0.35..0.6)), yaw, if rng.random_bool(0.5) { [0.07, 0.07, 0.08] } else { pick(rng, &pal.tarp_colors) }),
                    2 => bx(g, Wood, p, 0.04, Vec3::new(rng.random_range(0.6..1.4), 0.08, rng.random_range(0.5..1.0)), yaw, mul(pal.plywood, 0.75)),
                    3 => bx(g, Metal, p, 0.2, Vec3::new(rng.random_range(0.4..0.9), 0.4, rng.random_range(0.4..0.7)), yaw, mul(pal.steel, 0.55)),
                    _ => bx(g, Tarp, p, 0.03, Vec3::new(rng.random_range(1.0..2.2), 0.06, rng.random_range(0.8..1.6)), yaw, mul(pick(rng, &pal.tarp_colors), 0.7)),
                }
            }
        }
        // Tyres, lying flat in short stacks.
        for _ in 0..rng.random_range(1..3) {
            if let Some(p) = site.sample(rng, 0.8) {
                for k in 0..rng.random_range(1..4) {
                    let q = p + Vec2::new(rng.random_range(-0.08..0.08), rng.random_range(-0.08..0.08));
                    g.part(Matte).cylinder(q, 0.38, 0.38, k as f32 * 0.24, k as f32 * 0.24 + 0.22, 6, rgba(DARK));
                }
            }
        }
        // Scrap: rusted sheet and a drum or two.
        for _ in 0..rng.random_range(1..3) {
            if let Some(p) = site.sample(rng, 1.2) {
                for _ in 0..rng.random_range(2..5) {
                    let q = p + Vec2::new(rng.random_range(-0.9..0.9), rng.random_range(-0.9..0.9));
                    let size = Vec3::new(rng.random_range(0.5..1.6), rng.random_range(0.1..0.5), rng.random_range(0.3..1.2));
                    bx(g, Rust, q, size.y * 0.5, size, rng.random_range(0.0..TAU), mul(pal.rust, rng.random_range(0.7..1.1)));
                }
                if rng.random_bool(0.6) {
                    let q = p + Vec2::new(rng.random_range(-1.0..1.0), rng.random_range(-1.0..1.0));
                    if rng.random_bool(0.5) {
                        g.part(Rust).cylinder(q, 0.3, 0.3, 0.0, 0.9, 8, rgba(pal.rust));
                    } else {
                        let d = Vec2::from_angle(rng.random_range(0.0..TAU));
                        g.part(Rust).pipe(q, d, 0.9, 0.3, 0.3, 8, rgba(mul(pal.rust, 0.9)));
                    }
                }
            }
        }
    });
    // A broken fence along the front, stretches of it gone.
    let (a, b) = site.front_line(0.45);
    if a.distance(b) > 3.0 {
        let broken = rng.random_range(0.4..0.9);
        fence_run(g, rng, a, b, site.inward, 1.7, broken, mul(pal.steel, 0.45), pal.fence_mesh);
    }
    // A tagged wall on one side, left over from whatever stood here.
    let sides: Vec<_> = site.side_edges().into_iter().filter(|(a, b, _)| a.distance(*b) > 6.0).collect();
    if !sides.is_empty() && rng.random_bool(0.6) {
        let (a, b, inward) = sides[rng.random_range(0..sides.len())];
        let len = a.distance(b);
        let d = (b - a) / len;
        let span = (len * rng.random_range(0.4..0.75)).min(18.0);
        let start = rng.random_range(0.4..(len - span - 0.4).max(0.41));
        let wa = a + d * start + inward * 0.35;
        let wb = wa + d * span;
        let mid = (wa + wb) * 0.5;
        if site.inside(wa, 0.1) && site.inside(wb, 0.1) {
            let h = rng.random_range(1.6..2.4);
            bx(g, Concrete, mid, h * 0.5, Vec3::new(span, h, 0.3), d.y.atan2(d.x), mul(pick(rng, &pal.concrete), 0.8));
            // The wall spans 0.2..0.5 m in from the edge. Spray the side that
            // faces into the lot (walked against the lot's direction so the
            // painted side is on the right) and, less, the side the neighbour sees.
            graffiti_world(g, rng, wb + inward * 0.5, wa + inward * 0.5, 0.05, h - 0.1, 2.5, 0.8, pal);
            graffiti_world(g, rng, wa + inward * 0.2, wb + inward * 0.2, 0.05, h - 0.1, 1.0, 0.8, pal);
        }
    }
    // A drum fire for whoever sleeps here.
    if rng.random_bool(0.3) {
        if let Some(p) = site.sample(rng, 1.5) {
            g.part(Rust).cylinder(p, 0.3, 0.3, 0.0, 0.9, 8, rgba(pal.rust));
            bx(g, Glow, p, 1.0, Vec3::new(0.3, 0.25, 0.3), 0.0, [2.0, 0.9, 0.3]);
        }
    }
}

// ── middle value: dirt and gravel going wild ─────────────────────────────────

fn wild(g: &mut Geometry, site: &Site, rng: &mut impl Rng, pal: &Palette) {
    let area = site.area();
    g.part(Dirt).ground_polygon(&site.inner, 0.03, rgba(mix(pal.dirt, pal.gravel, 0.45)));
    for _ in 0..((area / 70.0) as i32).clamp(2, 6) {
        if let Some(p) = site.sample(rng, 1.0) {
            let (r, k) = (rng.random_range(1.5..3.5), rng.random_range(1.0..1.15));
            patch(g, site, Dirt, p, r, 0.04, rng, mul(pal.gravel, k));
        }
    }
    // Wild grass, greener than the dead stuff next door.
    let grass = mix(pal.foliage_dry, pal.foliage, 0.5);
    for _ in 0..((area / 40.0) as i32).clamp(3, 10) {
        if let Some(p) = site.sample(rng, 1.0) {
            let (r, k) = (rng.random_range(1.2..3.0), rng.random_range(0.8..1.1));
            patch(g, site, Foliage, p, r, 0.045, rng, mul(grass, k));
        }
    }
    for _ in 0..((area / 30.0) as i32).clamp(3, 12) {
        if let Some(p) = site.sample(rng, 0.5) {
            let s = rng.random_range(0.4..1.0);
            bx(g, Foliage, p, s * 0.3, Vec3::new(s, s * 0.7, s * 0.8), rng.random_range(0.0..TAU), mul(grass, rng.random_range(0.8..1.15)));
        }
    }
    // Shrubs, rocks and the odd young tree on a loose grid.
    let mut spots = site.grid(rng, 5.0, 1.4);
    spots.retain(|_| rng.random_bool(0.55));
    let mut trees = 0;
    for p in spots {
        let kind = rng.random_range(0..10);
        let size: f32 = rng.random();
        let tint: f32 = rng.random();
        match kind {
            0..=4 => scrub_world(g, rng, p, 0.02, 0.6 + size * 0.7, mix(pal.foliage_dry, pal.foliage, 0.2 + tint * 0.5)),
            5..=7 => rock_world(g, rng, p, 0.0, 0.3 + size * 0.6, mul(pal.stone, 0.9 + tint * 0.3)),
            _ if trees < 2 && site.inside(p, 2.0) => {
                trees += 1;
                // [sc-nature] [tree-size] The odd young self-sown tree (Del
                // Tredici 2010): 3-6 m, crown 2-3.2 m across, inside the
                // 2 m the spot keeps from the edge.
                crate::trees::climate_tree(g, pal, p, rng.random_range(3.0..6.0), rng.random_range(1.0..1.6), mul(pal.foliage, rng.random_range(0.85..1.1)));
            }
            _ => {}
        }
    }
    // A post-and-wire boundary marker at the front corners, and a board.
    let (a, b) = site.front_line(0.5);
    if a.distance(b) > 3.0 {
        for p in [a, b] {
            if site.inside(p, 0.1) {
                bx(g, Wood, p, 0.6, Vec3::new(0.1, 1.2, 0.1), 0.0, mul(pal.bark, 1.1));
            }
        }
    }
    if rng.random_bool(0.5) {
        sale_board(g, site, rng, pal, false);
    }
}

// ── high value: a tidy parklet ───────────────────────────────────────────────

fn parklet(g: &mut Geometry, site: &Site, rng: &mut impl Rng, pal: &Palette) {
    // [r20-scene] (PD11) Toned like the lots' lawns.
    g.part(Foliage).ground_polygon(&site.inner, 0.03, rgba(crate::buildings::parts::lot_lawn(mul(pal.foliage, 1.05), site.front[0])));
    // Low hedge along the front with a gap in the middle for the path.
    let (a, b) = site.front_line(0.5);
    let len = a.distance(b);
    let d = (b - a).normalize_or_zero();
    let gap = if len > 7.0 { 1.0 } else { 0.0 };
    let m = (a + b) * 0.5;
    if len > 3.0 {
        let hedge = mul(pal.foliage, 0.85);
        if gap > 0.0 {
            hedge_run(g, a, m - d * gap, site.inward, 0.9, 0.7, hedge);
            hedge_run(g, m + d * gap, b, site.inward, 0.9, 0.7, hedge);
        } else {
            hedge_run(g, a, b, site.inward, 0.9, 0.7, hedge);
        }
    }
    // A paved path from the gap to a bench facing the road.
    let mut keep_clear: Vec<(Vec2, f32)> = Vec::new();
    if gap > 0.0 {
        let start = m + site.inward * 0.3;
        let mut reach = 4.0;
        while reach > 2.0 && !site.inside(start + site.inward * (reach + 1.2), 0.8) {
            reach -= 0.5;
        }
        if reach > 2.0 {
            let end = start + site.inward * reach;
            g.part(Paving).ground_strip(&[start, end + site.inward * 0.6], 1.4, 0.05, rgba(mul(pal.paving, 1.15)));
            let seat = end + site.inward * 1.0;
            // The bench's back is on its left side; turn it so that is inward.
            let yaw = (-site.inward.x).atan2(site.inward.y);
            g.lod(Lod::Near, |g| bench_world(g, seat, yaw, pal.wood, CHARCOAL));
            keep_clear.push((seat, 2.0));
            let bin = seat + Vec2::new(-site.inward.y, site.inward.x) * 1.6;
            if site.inside(bin, 0.6) {
                g.lod(Lod::Near, |g| bin_world(g, bin, mul(pal.metal_paint(0), 0.9)));
            }
            // A low lamp by the path.
            let lamp = start + site.inward * (reach * 0.5) + Vec2::new(site.inward.y, -site.inward.x) * 1.2;
            if site.inside(lamp, 0.5) {
                bx(g, Matte, lamp, 0.6, Vec3::new(0.12, 1.2, 0.12), 0.0, CHARCOAL);
                bx(g, Glow, lamp, 1.22, Vec3::new(0.25, 0.1, 0.25), 0.0, mul(pal.lamp, 0.6));
            }
            for k in 0..=4 {
                keep_clear.push((start.lerp(end, k as f32 / 4.0), 1.4));
            }
        }
    }
    // Two or three young trees, off the path and the bench.
    let mut spots = site.grid(rng, 4.5, 2.2);
    spots.retain(|p| keep_clear.iter().all(|(c, r)| p.distance(*c) > *r));
    let want = rng.random_range(2..4);
    let mut placed = 0;
    // Spread them out: take spots far from the ones already taken.
    let mut taken: Vec<Vec2> = Vec::new();
    while placed < want && !spots.is_empty() {
        let idx = if taken.is_empty() {
            rng.random_range(0..spots.len())
        } else {
            (0..spots.len()).max_by(|&i, &j| {
                let di = taken.iter().map(|t| t.distance(spots[i])).fold(f32::MAX, f32::min);
                let dj = taken.iter().map(|t| t.distance(spots[j])).fold(f32::MAX, f32::min);
                di.total_cmp(&dj)
            }).unwrap_or(0)
        };
        let p = spots.swap_remove(idx);
        taken.push(p);
        placed += 1;
        // [sc-nature] [tree-size] Young planted trees a few years on:
        // planted as heavy to extra-heavy standards 3.5-4.5 m (Hillier
        // Nurseries trade sizes after BS 3936-1), now 5-6 m with crowns
        // 2.4-3 m across, inside the 2.2 m the spots keep from the edge
        // and 4.5 m apart; crown base 2.4 m+ over the path (TDAG).
        crate::trees::climate_tree(g, pal, p, rng.random_range(5.0..6.0), rng.random_range(1.2..1.5), mul(pal.foliage, rng.random_range(0.9..1.15)));
        // A tidy ring of bark around the trunk.
        patch(g, site, Dirt, p, 0.7, 0.04, rng, mul(pal.dirt, 0.8));
    }
    // A clipped shrub or two where there is room.
    for _ in 0..rng.random_range(1..3) {
        if let Some(p) = site.sample(rng, 1.5) {
            if keep_clear.iter().all(|(c, r)| p.distance(*c) > *r) && taken.iter().all(|t| t.distance(p) > 2.0) {
                let (r, k) = (rng.random_range(0.5..0.9), rng.random_range(0.8..1.0));
                scrub_world(g, rng, p, 0.02, r, mul(pal.foliage, k));
            }
        }
    }
    sale_board(g, site, rng, pal, true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{scatter_nature, TerrainConfig};
    use nd_sim::roads::RoadNetwork;
    use nd_sim::zoning::{generate_lots, Zone, ZoneId};
    use nd_sim::LandUse;
    use slotmap::SlotMap;

    /// Lots cut by straight, diagonal and curved roads, like the style sweep.
    fn many_lots() -> Vec<Lot> {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-400.0, -40.0), Vec2::new(400.0, -40.0)], 1, 1);
        roads.add_polyline(&[Vec2::new(-120.0, -300.0), Vec2::new(60.0, 300.0)], 1, 1);
        roads.add_polyline(&[Vec2::new(-400.0, 200.0), Vec2::new(400.0, 200.0)], 1, 1);
        let curve: Vec<Vec2> = (0..=20)
            .map(|i| {
                let t = i as f32 / 20.0;
                Vec2::new(-300.0 + 600.0 * t, 80.0 + 60.0 * (t * TAU).sin())
            })
            .collect();
        roads.add_polyline(&curve, 1, 1);
        let zone = Zone { polygon: vec![Vec2::new(-300.0, -20.0), Vec2::new(300.0, -20.0), Vec2::new(300.0, 180.0), Vec2::new(-300.0, 180.0)], land_use: LandUse::Residential };
        let mut lots = SlotMap::with_key();
        generate_lots(ZoneId::default(), &zone, &roads, &mut lots, &[]);
        lots.values().filter(|l| l.usable()).cloned().collect()
    }

    /// Every band dresses every odd parcel without leaving it, and stays cheap.
    #[test]
    fn vacant_lots_stay_on_their_parcel() {
        let pal = Palette::default();
        let lots = many_lots();
        assert!(lots.len() > 10);
        for (band, lv) in [("low", 0.2f32), ("mid", 0.5), ("high", 0.8)] {
            let mut worst = 0.0f32;
            let mut tris = (0usize, 0usize);
            for (i, lot) in lots.iter().enumerate() {
                // [r46-trees] As the city draws it: its plants instances,
                // looked at by their rough bodies.
                let mut g = Geometry::with_live_trees(true);
                generate_vacant(&mut g, lot, lv, i as u64 * 31 + 7, &pal);
                let plants = g.plants();
                let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
                for p in &lot.polygon {
                    lo = lo.min(*p);
                    hi = hi.max(*p);
                }
                let n = g.triangle_count();
                tris.0 += n;
                tris.1 = tris.1.max(n);
                assert!(n > 0, "{band}: lot {i} got nothing");
                assert!(g.get(crate::surface::Surface::Leaves).is_empty(), "{band}: lot {i} has leaves in its mesh");
                for (s, m) in g.iter().chain([(crate::surface::Surface::Leaves, &plants)]) {
                    assert!(s == crate::surface::Surface::Leaves || m.positions.len() == m.uvs.len());
                    for p in &m.positions {
                        assert!(p.iter().all(|v| v.is_finite()), "{band} {s:?} NaN");
                        assert!(p[1] > -0.6, "{band} {s:?} below ground at {p:?}");
                        let q = Vec2::new(p[0], p[2]);
                        let over = (lo - q).max(q - hi).max_element();
                        if over > worst {
                            worst = over;
                        }
                        assert!(over <= 1.0, "{band} {s:?} lot {i} overshoots {over:.2} m at {q}");
                    }
                }
            }
            eprintln!("{band}: {} lots, avg {} tris, max {} tris, worst overshoot {worst:.2} m", lots.len(), tris.0 / lots.len(), tris.1);
            assert!(tris.1 < 2500, "{band}: {} triangles on one lot", tris.1);
        }
    }

    /// The scatter respects the caller's clearance and stays within budget.
    #[test]
    fn scatter_keeps_clear_and_is_bounded() {
        let pal = Palette::default();
        let cfg = TerrainConfig::default();
        let g = scatter_nature(&cfg, &pal, 3, &|p: Vec2| p.x > 0.0);
        let tris = g.triangle_count();
        assert!(tris > 1000, "{tris} triangles is too bare");
        assert!(tris < 400_000, "{tris} triangles is too much scatter");
        for (s, m) in g.iter() {
            for p in &m.positions {
                assert!(p.iter().all(|v| v.is_finite()), "{s:?} NaN");
                assert!(p[0] > -3.0, "{s:?} placed on cleared ground at x {}", p[0]);
            }
        }
    }
}

// ── [r23-backlots] a neighbour's back plot ───────────────────────────────────

/// What a neighbour made of a landlocked plot it bought
/// (`nd_sim::estate::BackUse`), drawn on the plot: a low wing against the
/// side towards the owner, a fenced yard of stock, a terrace of tables
/// under parasols, or a lawn with trees, a path and benches. `toward` is
/// the owner's plot centre; `works` draws a works hall rather than a shop
/// or office wing.
pub fn generate_back_use(g: &mut Geometry, lot: &Lot, use_: nd_sim::estate::BackUse, toward: Vec2, works: bool, seed: u64, palette: &Palette) {
    use nd_sim::estate::BackUse as U;
    // [r26-backlots] The uses that follow their building (`back_grow`):
    // drawn here without it (a granny flat or a second block needs its
    // owner's look: the app draws those, `render/lots.rs`).
    match use_ {
        U::Playground | U::Pool => return crate::back_grow::back_yard(g, lot, toward, use_ == U::Pool, nd_sim::Tier::Mid, seed, palette),
        U::CarPark => return crate::back_grow::back_car_park(g, lot, 0.55, seed, palette),
        U::Adu | U::Annex => return generate_back_use(g, lot, U::Garden, toward, works, seed, palette),
        _ => {}
    }
    let mut rng = rng_for(seed, 37);
    let mut poly = lot.polygon.clone();
    if poly.len() < 3 {
        return;
    }
    if polygon_area(&poly) < 0.0 {
        poly.reverse();
    }
    let inner = offset_poly(&poly, 0.25);
    if inner.len() < 3 || polygon_area(&inner).abs() < 4.0 {
        return;
    }
    let centre = nd_sim::zoning::inner_center(&poly);
    let to_owner = (toward - centre).normalize_or(Vec2::Y);
    let site = Site { inner, lot: poly, front: [centre + to_owner.perp(), centre - to_owner.perp()], inward: -to_owner };
    let pal = palette;
    let area = site.area();
    // The plot's edges, each with its inward normal (counter-clockwise:
    // the interior is on the left).
    let n = site.lot.len();
    let edges: Vec<(Vec2, Vec2, Vec2)> = (0..n)
        .map(|i| {
            let (a, b) = (site.lot[i], site.lot[(i + 1) % n]);
            let d = (b - a).normalize_or_zero();
            (a, b, Vec2::new(-d.y, d.x))
        })
        .collect();
    match use_ {
        U::Extension => {
            g.part(WornConcrete).ground_polygon(&site.inner, 0.04, rgba(mul(pal.paving, 0.85)));
            // No room for a wing on a scrap: its stock stands out in a yard.
            // The same fit test the sim used to give it a wing and its jobs.
            let Some((c, half, yaw)) = nd_sim::estate::back_wing_rect(&site.lot, toward) else { return generate_back_use(g, lot, U::Yard, toward, works, seed, palette) };
            let h = if works { rng.random_range(6.5..8.5) } else { rng.random_range(4.0..7.5) };
            let wall = if works { pick(&mut rng, &pal.metal_paint) } else { pick(&mut rng, &pal.panel) };
            bx(g, if works { Metal } else { Panel }, c, h * 0.5, Vec3::new(half.x * 2.0, h, half.y * 2.0), yaw, wall);
            let roof = mul(pick(&mut rng, &pal.concrete), 0.8);
            bx(g, Concrete, c, h + 0.2, Vec3::new(half.x * 2.0 + 0.3, 0.4, half.y * 2.0 + 0.3), yaw, roof);
            // Its face away from the owner: a band of windows, or roller doors.
            let along = Vec2::new(yaw.cos(), yaw.sin());
            let back = c - to_owner * (half.y + 0.06);
            let (steel, glass) = (pal.steel, pal.glass_dark);
            g.lod(Lod::Near, |g| {
                if works {
                    for k in [-0.3f32, 0.3] {
                        bx(g, Metal, back + along * (half.x * 2.0 * k), 2.3, Vec3::new((half.x * 0.5).min(4.5), 4.4, 0.1), yaw, mul(steel, 0.7));
                    }
                } else {
                    bx(g, Glass, back, h * 0.55, Vec3::new(half.x * 1.7, h * 0.35, 0.1), yaw, glass);
                }
            });
            // Rooftop plant.
            for _ in 0..((half.x * half.y / 60.0) as i32).clamp(1, 4) {
                let p = c + along * rng.random_range(-half.x * 0.6..half.x * 0.6) + to_owner * rng.random_range(-half.y * 0.5..half.y * 0.5);
                bx(g, Metal, p, h + 0.9, Vec3::new(1.6, 1.0, 1.2), yaw, mul(pal.steel, 0.9));
            }
        }
        U::Yard => {
            g.part(WornConcrete).ground_polygon(&site.inner, 0.04, rgba(mul(pal.paving, 0.75)));
            for (a, b, inward) in &edges {
                let d = (*b - *a).normalize_or_zero();
                if a.distance(*b) > 2.0 {
                    fence_run(g, &mut rng, *a + d * 0.4 + *inward * 0.3, *b - d * 0.4 + *inward * 0.3, *inward, 2.0, 0.0, mul(pal.steel, 0.8), mul(pal.steel, 0.6));
                }
            }
            let mut spots = site.grid(&mut rng, 4.5, 2.0);
            spots.truncate(((area / 40.0) as usize).clamp(3, 18));
            let mut container = area > 350.0;
            for p in spots {
                let yaw = to_owner.y.atan2(to_owner.x) + if rng.random_bool(0.5) { 0.0 } else { std::f32::consts::FRAC_PI_2 };
                if container && site.inside(p, 3.5) {
                    container = false;
                    let col = pick(&mut rng, &pal.container_colors);
                    bx(g, Container, p, 1.3, Vec3::new(6.1, 2.6, 2.44), yaw, col);
                    continue;
                }
                match rng.random_range(0..3) {
                    // Stacked pallets.
                    0 => {
                        let k = rng.random_range(2..6) as f32;
                        bx(g, Wood, p, 0.075 * k, Vec3::new(1.2, 0.15 * k, 1.0), yaw, mul(pal.plywood, 0.85));
                    }
                    // Crates under a tarp.
                    1 => {
                        let col = pick(&mut rng, &pal.tarp_colors);
                        bx(g, Tarp, p, 0.6, Vec3::new(2.2, 1.2, 1.4), yaw, col);
                    }
                    // A rack of stock.
                    _ => {
                        bx(g, Metal, p, 1.4, Vec3::new(2.4, 2.8, 0.9), yaw, mul(pal.steel, 0.75));
                        bx(g, Wood, p, 1.0, Vec3::new(2.2, 0.5, 0.8), yaw, mul(pal.plywood, 0.9));
                    }
                }
            }
        }
        U::Terrace => {
            g.part(Paving).ground_polygon(&site.inner, 0.05, rgba(mul(pal.paving, 1.05)));
            for (a, b, inward) in &edges {
                let d = (*b - *a).normalize_or_zero();
                if a.distance(*b) > 2.0 {
                    hedge_run(g, *a + d * 0.5 + *inward * 0.5, *b - d * 0.5 + *inward * 0.5, *inward, 0.9, 0.6, mul(pal.foliage, 0.9));
                }
            }
            let mut spots = site.grid(&mut rng, 4.0, 2.2);
            spots.truncate(((area / 16.0) as usize).clamp(2, 30));
            let canopy = pick(&mut rng, &pal.awning_colors);
            let (wood, steel) = (pal.wood, pal.steel);
            g.lod(Lod::Mid, |g| {
                for p in spots {
                    // A table on its leg, two stools, a parasol over it.
                    g.part(Wood).cylinder_capped(p, 0.45, 0.45, 0.72, 0.76, 8, false, true, rgba(wood));
                    g.part(Metal).cylinder(p, 0.04, 0.04, 0.0, 2.3, 4, rgba(mul(steel, 0.8)));
                    let ring = |r: f32, y: f32| {
                        (0..8)
                            .map(|i| {
                                let a = i as f32 / 8.0 * TAU;
                                Vec3::new(p.x + r * a.cos(), y, p.y + r * a.sin())
                            })
                            .collect::<Vec<_>>()
                    };
                    g.part(Tarp).frustum_capped(&ring(1.4, 2.0), &ring(0.08, 2.45), true, false, rgba(canopy));
                    for k in 0..2 {
                        let s = p + Vec2::from_angle(k as f32 * std::f32::consts::PI) * 0.75;
                        bx(g, Wood, s, 0.23, Vec3::new(0.45, 0.46, 0.45), 0.0, mul(wood, 0.85));
                    }
                }
            });
        }
        U::Garden | U::Playground | U::Pool | U::CarPark | U::Adu | U::Annex => {
            g.part(Foliage).ground_polygon(&site.inner, 0.04, rgba(mix(pal.foliage, pal.foliage_dry, 0.15)));
            for (a, b, inward) in &edges {
                let d = (*b - *a).normalize_or_zero();
                if a.distance(*b) > 2.0 {
                    hedge_run(g, *a + d * 0.5 + *inward * 0.5, *b - d * 0.5 + *inward * 0.5, *inward, 1.4, 0.8, mul(pal.foliage, 0.8));
                }
            }
            // A path from the owner's side to the middle.
            let reach = site.lot.iter().map(|p| (*p - centre).dot(to_owner)).fold(0.0f32, f32::max);
            let start = centre + to_owner * reach * 0.9;
            g.part(Dirt).ground_strip(&[start, centre], 1.4, 0.06, rgba(mul(pal.paving, 0.95)));
            let max_trees = ((area / 140.0) as i32).clamp(1, 8);
            let mut trees = 0;
            for p in site.grid(&mut rng, 7.0, 2.5) {
                if trees >= max_trees || p.distance(centre) < 2.5 {
                    continue;
                }
                trees += 1;
                // [r23-backlots] [tree-size] Garden trees planted when the
                // plot was taken in: heavy to extra-heavy standards
                // 3.5-4.5 m (Hillier Nurseries trade sizes after BS 3936-1),
                // a few years on 5-7 m with crowns 3-4.6 m across, inside
                // the 2.5 m the grid keeps from the plot's edge.
                let (h, r, k) = (rng.random_range(5.0..7.0), rng.random_range(1.5..2.3), rng.random_range(0.85..1.1));
                crate::trees::climate_tree(g, pal, p, h, r, mul(pal.foliage, k));
            }
            let side = to_owner.perp();
            for s in [-1.6f32, 1.6] {
                let p = centre + side * s;
                if site.inside(p, 1.0) {
                    bench_world(g, p, to_owner.y.atan2(to_owner.x), pal.wood, pal.steel);
                }
            }
        }
    }
}

#[cfg(test)]
mod back_use_tests {
    use super::*;

    /// [r42-density] A court in a dense block is paved from wall to wall:
    /// no lawn, nothing outside its outline, a ball court on a big one.
    #[test]
    fn a_court_is_paved_wall_to_wall_and_stays_inside() {
        let pal = Palette::default();
        for (w, d) in [(9.0f32, 7.0f32), (24.0, 14.0), (52.0, 40.0)] {
            let poly = [Vec2::new(0.0, 0.0), Vec2::new(w, 0.0), Vec2::new(w, d), Vec2::new(0.0, d)];
            let mut g = Geometry::default();
            generate_court(&mut g, &poly, 9, &pal);
            let mut paved = 0.0;
            for (s, m) in g.iter() {
                assert!(!matches!(s, Lawn | Dirt | Gravel), "{s:?} in a {w} x {d} court");
                if s == Pavers {
                    paved += m.indices.chunks(3).map(|t| { let p = |i: u32| { let q = m.positions[i as usize]; Vec2::new(q[0], q[2]) }; (p(t[1]) - p(t[0])).perp_dot(p(t[2]) - p(t[0])).abs() * 0.5 }).sum::<f32>();
                }
                for p in &m.positions {
                    // (A tree's crown may lean over the wall.)
                    let slack = if matches!(s, Leaves | Bark | Foliage) { 3.0 } else { 0.6 };
                    assert!(p[0] > -slack && p[0] < w + slack && p[2] > -slack && p[2] < d + slack, "{s:?} at {p:?} outside {w} x {d}");
                }
            }
            assert!(paved > w * d * 0.93, "{paved:.0} of {:.0} m2 paved", w * d);
            assert_eq!(g.iter().any(|(s, _)| s == Paint), w > 40.0, "a ball court on the big one");
        }
    }

    fn any_lot() -> Lot {
        use nd_sim::roads::RoadNetwork;
        use nd_sim::zoning::{generate_lots, Zone, ZoneId};
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-300.0, -40.0), Vec2::new(300.0, -40.0)], 1, 1);
        let zone = Zone { polygon: vec![Vec2::new(-100.0, -34.0), Vec2::new(100.0, -34.0), Vec2::new(100.0, 10.0), Vec2::new(-100.0, 10.0)], land_use: nd_sim::LandUse::Commercial };
        let mut lots = slotmap::SlotMap::with_key();
        generate_lots(ZoneId::default(), &zone, &roads, &mut lots, &[]);
        lots.values().next().cloned().expect("a lot")
    }

    /// [r23-backlots] Every use draws something on a plain plot and on a
    /// notched (L-shaped) one, and stays on the plot.
    #[test]
    fn every_back_use_draws_inside_its_plot() {
        let pal = Palette::default();
        let square = vec![Vec2::new(0.0, 0.0), Vec2::new(30.0, 0.0), Vec2::new(30.0, 30.0), Vec2::new(0.0, 30.0)];
        let ell = vec![Vec2::new(0.0, 0.0), Vec2::new(30.0, 0.0), Vec2::new(30.0, 12.0), Vec2::new(12.0, 12.0), Vec2::new(12.0, 30.0), Vec2::new(0.0, 30.0)];
        for poly in [square, ell] {
            let mut lot = any_lot();
            lot.polygon = poly.clone();
            for u in nd_sim::estate::BackUse::ALL {
                let mut g = Geometry::default();
                generate_back_use(&mut g, &lot, u, Vec2::new(15.0, -20.0), false, 7, &pal);
                assert!(g.triangle_count() > 0, "{u:?} draws");
                for (_, m) in g.iter() {
                    for p in &m.positions {
                        let q = Vec2::new(p[0], p[2]);
                        assert!(point_in_polygon(q, &poly) || distance_to_boundary(q, &poly) < 3.0, "{u:?} stays on its plot: {q}");
                    }
                }
            }
        }
    }
}
