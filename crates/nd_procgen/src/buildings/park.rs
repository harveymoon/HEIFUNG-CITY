//! Parks, built from the sim's plan for the lot: its paths, benches and
//! features are placed by `nd_sim::park`, which looks at the whole
//! connected park; this file gives them a look that follows the land.
//!
//! Cheap land: bare dirt, weeds, a court with a bent hoop, a broken bench,
//! a drum fire. Middle: lawn, paved paths, a playground, a pond, a kiosk.
//! Dear land: a manicured park with a lake, a fountain, a bandstand, rides,
//! formal avenues and railings.

use crate::trees::Species;
use super::parts::*;
use super::{Ctx, Face, Frame};
use crate::mesh::{offset_path, MeshData};
use crate::palette::Palette;
use crate::people::{Duty, StandIn, Stance};
use crate::surface::{Geometry, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::park::{distance_to_boundary as edge_distance, ParkCarPark, ParkFeature, ParkFeatureSlot, ParkLayout};
use nd_sim::Tier;
use rand::Rng;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub fn scrub_lot(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    park(g, c, rng);
}

pub fn garden(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    park(g, c, rng);
}

pub fn plaza(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    park(g, c, rng);
}

/// [parks] (D5) What the sim says of a park beyond its plan: the litter
/// on its ground and the dealers working it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParkLook {
    pub trash: f32,
    pub dealers: u8,
}

/// Everything a park needs to know while it is being drawn.
struct Park<'a> {
    layout: &'a ParkLayout,
    tier: Tier,
    /// Lot outline in world coordinates.
    lot: Vec<Vec2>,
    /// The lot's edges on the outside of the park (not shared with another
    /// lot of it), world coordinates. Trees and lamps keep clear of these
    /// only: a margin along a shared edge too left a bare strip down every
    /// seam, so a park of several lots read as a row of small ones.
    open_edges: Vec<(Vec2, Vec2)>,
    path_width: f32,
    /// [r5-layered] Raised decks over the lot (world quads).
    overhead: &'a [[Vec2; 4]],
    /// [r8-parks] The park's car park, if it reaches this lot.
    yard: Option<&'a ParkCarPark>,
}

impl Park<'_> {
    /// Whether a world point lies on this lot, `margin` in from its edges on
    /// the outside of the park (the seams with the park's other lots need
    /// no margin: the park carries on over them).
    /// Parks are planned in world coordinates, unlike every other style, so
    /// the name says which space it takes (`Ctx::inside_local` is the other).
    fn inside_world(&self, w: Vec2, margin: f32) -> bool {
        if !nd_sim::zoning::point_in_polygon(w, &self.lot) {
            return false;
        }
        // The ends of the seams too: past a seam's end the neighbour lot's
        // own side runs off, and a canopy leaning round it would leave the
        // park. Over a seam itself half the margin: trees may lean across.
        self.open_edges.iter().all(|(a, b)| w.distance(project(w, *a, *b)) >= margin) && self.layout.seams.iter().all(|(a, b)| w.distance(*a) >= margin && w.distance(*b) >= margin && w.distance(project(w, *a, *b)) >= margin * 0.5)
    }

    /// Distance from a world point to the lot edge: how big a paved apron or
    /// a ring of tables can be before it spills onto the neighbours.
    /// [r8-parks] To the park's outside edge (a feature may stand over
    /// a seam into the next lot of the park).
    fn room(&self, w: Vec2) -> f32 {
        if self.open_edges.is_empty() {
            return if nd_sim::zoning::point_in_polygon(w, &self.lot) { edge_distance(w, &self.lot) } else { 0.0 };
        }
        self.open_edges.iter().map(|(a, b)| w.distance(project(w, *a, *b))).fold(f32::MAX, f32::min)
    }

    /// Distance from a point to the nearest path centreline.
    fn path_distance(&self, w: Vec2) -> f32 {
        let mut best = f32::MAX;
        for path in &self.layout.paths {
            for s in path.windows(2) {
                best = best.min(w.distance(project(w, s[0], s[1])));
            }
        }
        best
    }

    /// Clear of the features (the park's next lots' reaching over this
    /// one too) and of the car park.
    fn clear_of_features(&self, w: Vec2, margin: f32) -> bool {
        self.layout.features.iter().all(|f| f.pos.distance(w) >= f.radius + margin)
            && self.layout.nearby.iter().all(|(p, r)| p.distance(w) >= r + margin)
            && self.yard.is_none_or(|y| y.distance(w) >= margin)
    }

    /// [r5-layered] Under (or within `margin` of) a raised deck over the
    /// park: no tree grows and nothing tall stands there.
    fn covered(&self, w: Vec2, margin: f32) -> bool {
        self.overhead.iter().any(|q| nd_sim::zoning::point_in_polygon(w, q) || nd_sim::geom::distance_to_outline(w, q) < margin)
    }

    fn clear_of_benches(&self, w: Vec2, margin: f32) -> bool {
        self.layout.benches.iter().all(|(b, _)| b.distance(w) >= margin)
    }

    /// The paving round a feature, as far as the park's edge allows: how far
    /// from its middle, and how light. None round most of them.
    fn paving_round(&self, s: &ParkFeatureSlot) -> Option<(f32, f32)> {
        let (more, light) = match s.kind {
            ParkFeature::Fountain => (1.6, 1.2),
            ParkFeature::Carousel => (1.2, 1.1),
            ParkFeature::Statue => (1.0, 1.15),
            ParkFeature::Kiosk | ParkFeature::CommunityCentre | ParkFeature::Cafe => (1.0, 1.05),
            _ => return None,
        };
        let r = (s.radius + more).min(self.room(s.pos) - 0.2);
        (r > s.radius * 0.6).then_some((r, light))
    }

    /// Where the paths meet (`nd_sim::park` runs them all to one point), if it
    /// is well inside the park.
    fn hub(&self) -> Option<Vec2> {
        let paths = &self.layout.paths;
        let hub = *paths.first()?.last()?;
        let here = |p: &Vec2| p.distance(hub) < 0.05;
        let shared = paths[1..].iter().any(|p| p.first().is_some_and(here) || p.last().is_some_and(here));
        (shared && self.inside_world(hub, self.path_width * 0.5) && self.yard.is_none_or(|y| y.distance(hub) >= self.path_width)).then_some(hub)
    }
}

fn project(p: Vec2, a: Vec2, b: Vec2) -> Vec2 {
    let ab = b - a;
    let l2 = ab.length_squared();
    if l2 < 1e-6 {
        return a;
    }
    a + ab * ((p - a).dot(ab) / l2).clamp(0.0, 1.0)
}

/// [attractions] A park drawn from `Ctx::park` under a landmark's own
/// buildings (the grand park, the botanical garden).
pub(crate) fn draw(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    park(g, c, rng);
}

fn park(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let Some(layout) = c.park.as_ref() else { return };
    // The park's own tier, planned once for all its lots (from their
    // area-weighted land value), not the style the lot's building drew:
    // otherwise one lot of a park came out as bare dirt beside its
    // neighbour's lawn, and the park fell apart into plots.
    let tier = layout.tier;
    let f = &c.frame;
    let pal = c.palette;
    let lot: Vec<Vec2> = c.lot_poly.iter().map(|p| f.to_world(p.x, p.y)).collect();
    let open_edges = open_stretches(&lot, &layout.seams);
    let park = Park {
        layout,
        tier,
        lot,
        open_edges,
        path_width: nd_sim::park::path_width(tier),
        overhead: &c.overhead,
        yard: layout.car_park.as_ref(),
    };
    let inner = offset_poly(&c.lot_poly, 0.3);
    // The lawn runs right up to (a hair over) the edges shared with the
    // park's other lots, so their ground meets without a seam; it keeps the
    // usual inset from the street and the neighbours.
    let lawn = if layout.shared_edges.is_empty() { inner.clone() } else { inset_edges(&c.lot_poly, |i| if layout.shared_edges.contains(&i) { -0.05 } else { 0.3 }) };
    // [r19-nature] A nature park: on the hillside as it lies.
    if layout.nature.is_some() {
        nature(g, c, rng, &park, &lawn);
        return;
    }
    // [parks] (D5) A nature preserve: meadow, a trail, woodland.
    if layout.preserve {
        wild(g, c, rng, &park, &lawn);
        for s in [Foliage, Lawn, Dirt, Paving, Stone] {
            g.part(s).subdivide_flat(6.0, 0.2);
        }
        return;
    }
    park_ground(g, c, rng, &park, &inner, &lawn);
    park_paths(g, c, &park);
    // [r13-detail] Benches, litter and the drum fire are near detail.
    g.lod(crate::surface::Lod::Near, |g| park_benches(g, c, rng, &park));
    for slot in &layout.features {
        // [r5-layered] Nothing tall under a deck over the park.
        if slot.kind.tall() && park.covered(slot.pos, slot.radius) {
            continue;
        }
        feature(g, rng, &park, slot, pal);
    }
    if let Some(y) = layout.car_park.as_ref().filter(|y| y.own) {
        car_park(g, &park, y, pal);
    }

    // ── trees ────────────────────────────────────────────────────────────
    trees(g, rng, &park, pal);
    park_edges(g, c, rng, &park, &inner);
    // [r41-civic] The grain of a park in use (hashed: no draws from the
    // park's stream, so its layout is what it was).
    grain(g, c, &park);
    // [parks] (D5) A park let go: its litter and its dealers.
    if let Some(look) = c.park_look {
        let_go(g, c, rng, &park, look);
    }
    // [r19-photo] The ground in pieces small enough to follow a hillside
    // when it is lifted onto the ground (`MeshData::subdivide_flat`).
    // [r19-flagsR] (PF2/PF3) The car park's asphalt too: one flat polygon
    // lifted at its four corners stood half a metre proud of the slope (or
    // under it) mid-lot, and the people and cars on it, set on the ground
    // as drawn, sank into it or hovered.
    for s in [Foliage, Lawn, Dirt, Paving, Stone, Asphalt, Pavers, Gravel] {
        g.part(s).subdivide_flat(6.0, 0.2);
    }
    // [r41-civic] So do the grain's marks on the ground (worn strips,
    // puddles, joints and paint in the near layer).
    g.lod(crate::surface::Lod::Near, |g| {
        for s in [Dirt, Matte] {
            g.part(s).subdivide_flat(6.0, 0.2);
        }
    });
}

/// [parks] (D5) Litter over a neglected park's ground (paper, cans,
/// bags, by how much there is) and the dealers by its paths, their hoods up.
fn let_go(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, park: &Park, look: ParkLook) {
    let area = nd_sim::zoning::polygon_area(&park.lot).abs();
    let n = ((look.trash - 0.1).max(0.0) * area / 25.0).min(160.0) as usize;
    let colours = [[0.86, 0.85, 0.8], [0.75, 0.2, 0.18], [0.3, 0.55, 0.8], [0.2, 0.2, 0.22], [0.85, 0.75, 0.3]];
    for _ in 0..n {
        let Some(p) = c.random_inside(rng, 0.8) else { continue };
        let w = c.frame.to_world(p.x, p.y);
        let col = colours[rng.random_range(0..colours.len())];
        if rng.random_bool(0.2) {
            // A bag of rubbish.
            g.part(Tarp).boxed(Vec3::new(w.x, 0.22, w.y), Vec3::new(0.5, 0.44, 0.45), rng.random_range(0.0..TAU), rgba([0.12, 0.12, 0.13]));
        } else {
            g.part(Tarp).boxed(Vec3::new(w.x, 0.05, w.y), Vec3::new(0.28, 0.06, 0.2), rng.random_range(0.0..TAU), rgba(col));
        }
    }
    // The dealers, each by a path a little off it.
    let mut placed = 0;
    'paths: for path in &park.layout.paths {
        for seg in path.windows(2) {
            if placed >= look.dealers as usize {
                break 'paths;
            }
            let d = (seg[1] - seg[0]).normalize_or_zero();
            let w = seg[0].lerp(seg[1], 0.5) + d.perp() * (park.path_width * 0.5 + 1.0);
            if !park.inside_world(w, 0.5) {
                continue;
            }
            // [r45-people] Facing the path. (A draw apiece, as ever: the
            // rest of the park stays as it is.)
            let seed = crate::hash::hash2(c.seed, u64::from(rng.random_range(0..3u32)) << 8 | placed as u64);
            let age = 17 + (seed % 14) as u8;
            g.people.push(StandIn::new(seed, age, Tier::Low, Vec3::new(w.x, 0.0, w.y), (-d.perp()).to_angle()).as_(Duty::Hooded, Stance::Up));
            placed += 1;
        }
    }
}

/// [parks] (D5) A nature preserve: long meadow grass with wildflowers,
/// its paths a beaten trail, woodland thick round them, a wooden sign by
/// the way in.
fn wild(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, park: &Park, lawn: &[Vec2]) {
    let (f, pal) = (&c.frame, c.palette);
    ground_plain(g, f, Foliage, lawn, 0.03, mul(pal.foliage, 0.8));
    // Tussocks and flowers.
    let area = nd_sim::zoning::polygon_area(&park.lot).abs();
    let flowers = [[0.9, 0.85, 0.3], [0.8, 0.35, 0.6], [0.95, 0.95, 0.92], [0.55, 0.45, 0.9]];
    for _ in 0..((area / 14.0) as usize).min(260) {
        let Some(p) = c.random_inside(rng, 0.6) else { continue };
        let w = f.to_world(p.x, p.y);
        if park.path_distance(w) < 1.4 {
            continue;
        }
        if rng.random_bool(0.3) {
            g.part(Foliage).boxed(Vec3::new(w.x, 0.12, w.y), Vec3::new(0.2, 0.24, 0.2), 0.0, rgba(flowers[rng.random_range(0..flowers.len())]));
        } else {
            g.part(Foliage).cylinder_capped(w, 0.5, 0.15, 0.0, rng.random_range(0.4..0.8), 5, false, true, rgba(mul(pal.foliage_dry, rng.random_range(0.8..1.1))));
        }
    }
    for path in &park.layout.paths {
        if path.len() >= 2 {
            g.part(Dirt).path_strip(path, 0.0, 1.3, 0.05, rgba(mul(pal.dirt, 0.8)));
        }
    }
    for (w, facing) in &park.layout.benches {
        bench_world(g, *w, facing + FRAC_PI_2, mul(pal.wood, 0.75), CHARCOAL);
    }
    // Woodland: trees close together, clear of the trail.
    let mut placed: Vec<Vec2> = Vec::new();
    for _ in 0..((area / 30.0) as usize + 4).min(160) {
        let Some(p) = c.random_inside(rng, 1.8) else { continue };
        let w = f.to_world(p.x, p.y);
        if park.path_distance(w) < 2.6 || placed.iter().any(|q| q.distance(w) < 4.2) || !park.inside_world(w, 1.5) {
            continue;
        }
        placed.push(w);
        let leaf = mul(pal.foliage, rng.random_range(0.7..1.0));
        // [sc-nature] [tree-size] A wood's trees at grown sizes (whole height, crown
        // radius; closed stand, see `terrain::forest::size_of` for the
        // sources). Were 6-10 m broadleaf, 7-12 m conifers.
        // [r34-trees] (fix pass 2) Crowns a real wood's: a broadleaf's radius
        // 0.24-0.32 x its height, a conifer's 0.15-0.21 x (were 2.5-4.5 m
        // and 2.2-3.4 m on 12-22 m trunks: lollipops).
        let conifer = rng.random_bool(0.35);
        let h = rng.random_range(12.0..22.0f32);
        if conifer {
            crate::trees::tree(g, w, 0.0, Species::Conifer, h, h * rng.random_range(0.15..0.21), pal.bark, leaf);
        } else {
            crate::trees::tree(g, w, 0.0, Species::Broadleaf, h, h * rng.random_range(0.24..0.32), pal.bark, leaf);
        }
    }
    // A wooden sign by the way in.
    if let (true, Some(gate), Some(path)) = (park.layout.anchor, park.layout.entrances.first(), park.layout.paths.first()) {
        let dir = (path.get(1).copied().unwrap_or(*gate) - *gate).normalize_or_zero();
        let w = *gate + dir * 1.2 + dir.perp() * 1.8;
        if park.inside_world(w, 0.3) {
            for s in [-0.6f32, 0.6] {
                let q = w + dir.perp() * s;
                g.part(Wood).boxed(Vec3::new(q.x, 0.7, q.y), Vec3::new(0.12, 1.4, 0.12), 0.0, rgba(mul(pal.wood, 0.7)));
            }
            g.part(Wood).boxed(Vec3::new(w.x, 1.3, w.y), Vec3::new(1.5, 0.6, 0.08), dir.perp().to_angle(), rgba(mul(pal.wood, 0.9)));
        }
    }
}

/// [r19-nature] A nature park, lying on the hillside as it is (heights from
/// `Ctx::ground`, over the pad the building is raised to): long meadow
/// grass, its trails beaten earth with timber water bars where they climb,
/// dense native woodland and shrubs clear of the trails, boulders on the
/// steep ground, benches looking down the slope, a timber viewpoint deck
/// with a rail and a viewfinder at the top, and a trailhead board with a
/// bin by the street gate. Shrubs, tufts, water bars and boulders are near
/// detail.
fn nature(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, park: &Park, lawn: &[Vec2]) {
    let (f, pal) = (&c.frame, c.palette);
    let gh = |p: Vec2| c.ground.map_or(0.0, |s| (s.0)(p));
    let spots = park.layout.nature.clone().unwrap_or_default();
    let area = nd_sim::zoning::polygon_area(&park.lot).abs();
    // ── the ground: meadow and trails, draped on the hillside ────────────
    // [r36-tex] Lawns laid flat are `Lawn`.
    let start: Vec<usize> = [Foliage, Lawn, Dirt].iter().map(|s| g.part(*s).positions.len()).collect();
    ground_plain(g, f, Foliage, lawn, 0.0, lawn_colour(pal, 0.45, 0.66));
    let trail = rgba(mul(pal.dirt, 0.85));
    for path in &park.layout.paths {
        if path.len() >= 2 {
            g.part(Dirt).path_strip(path, 0.0, 1.4, 0.02, trail);
        }
    }
    // A gravel apron inside the street gate.
    if let (Some((board, _)), Some(gate)) = (spots.trailhead, park.layout.entrances.first()) {
        let at = gate.lerp(board, 0.5);
        let blob: Vec<Vec2> = ngon(at.x, at.y, 2.6, 8, 0.0);
        if blob.iter().all(|q| nd_sim::zoning::point_in_polygon(*q, &park.lot)) {
            g.part(Dirt).ground_polygon(&blob, 0.03, rgba(mul(pal.gravel, 0.9)));
        }
    }
    for (k, s) in [Foliage, Lawn, Dirt].into_iter().enumerate() {
        let m = g.part(s);
        m.subdivide_flat(2.5, 0.2);
        for p in m.positions[start[k]..].iter_mut() {
            p[1] += gh(Vec2::new(p[0], p[2])) + 0.07;
        }
    }
    // ── trail furniture ─────────────────────────────────────────────────
    let wood = mul(pal.wood, 0.72);
    g.lod(crate::surface::Lod::Near, |g| {
        for path in &park.layout.paths {
            for seg in path.windows(2) {
                let (a, b) = (seg[0], seg[1]);
                let len = a.distance(b);
                if len < 2.0 {
                    continue;
                }
                let grade = (gh(b) - gh(a)).abs() / len;
                if grade < 0.06 {
                    continue;
                }
                // Timber water bars across a climbing trail, every 3 m;
                // where it is steeper than a walk takes, steps.
                let every = if grade > nd_sim::nature_park::WALKABLE_GRADE { 1.0 } else { 3.0 };
                let d = (b - a) / len;
                let mut s = 1.5;
                while s < len - 1.0 {
                    let q = a + d * s;
                    if park.inside_world(q, 0.6) {
                        g.part(Wood).boxed(Vec3::new(q.x, gh(q) + 0.09, q.y), Vec3::new(1.5, 0.12, 0.16), d.perp().to_angle(), rgba(wood));
                    }
                    s += every;
                }
            }
        }
    });
    g.lod(crate::surface::Lod::Near, |g| {
        for (w, facing) in &park.layout.benches {
            let y = gh(*w);
            lifted(g, y + 0.05, |g| bench_world(g, *w, facing + FRAC_PI_2, mul(pal.wood, 0.8), CHARCOAL));
        }
    });
    // ── the viewpoint: a timber deck on posts, a rail on the view side ───
    if let Some((vp, look)) = spots.viewpoint {
        let fwd = Vec2::from_angle(look);
        let side = fwd.perp();
        let corners = [vp + fwd * 1.6 + side * 2.0, vp + fwd * 1.6 - side * 2.0, vp - fwd * 1.0 - side * 2.0, vp - fwd * 1.0 + side * 2.0];
        let top = corners.iter().map(|q| gh(*q)).fold(gh(vp), f32::max) + 0.35;
        let mid = vp + fwd * 0.3;
        g.part(Wood).boxed(Vec3::new(mid.x, top - 0.08, mid.y), Vec3::new(4.0, 0.16, 2.6), side.to_angle(), rgba(mul(pal.wood, 0.85)));
        for q in corners {
            let foot = gh(q) - 0.2;
            g.part(Wood).boxed(Vec3::new(q.x, (foot + top) * 0.5, q.y), Vec3::new(0.16, (top - foot).max(0.2), 0.16), 0.0, rgba(wood));
        }
        // The rail along the front and down the sides.
        for k in 0..=4 {
            let q = corners[0].lerp(corners[1], k as f32 / 4.0);
            g.part(Wood).boxed(Vec3::new(q.x, top + 0.5, q.y), Vec3::new(0.1, 1.0, 0.1), 0.0, rgba(wood));
        }
        let rail_mid = corners[0].lerp(corners[1], 0.5);
        g.part(Wood).boxed(Vec3::new(rail_mid.x, top + 1.02, rail_mid.y), Vec3::new(4.0, 0.08, 0.14), side.to_angle(), rgba(wood));
        for (a, b) in [(corners[0], corners[3]), (corners[1], corners[2])] {
            let m = a.lerp(b, 0.5);
            g.part(Wood).boxed(Vec3::new(m.x, top + 1.02, m.y), Vec3::new(0.14, 0.08, 2.6), side.to_angle(), rgba(wood));
        }
        // A coin viewfinder on its post at the front.
        let vf = rail_mid - fwd * 0.6 + side * 1.2;
        g.part(Matte).cylinder(vf, 0.07, 0.06, top, top + 1.1, 6, rgba(mul(pal.steel, 0.6)));
        g.part(Matte).boxed(Vec3::new(vf.x, top + 1.25, vf.y), Vec3::new(0.22, 0.24, 0.5), look + FRAC_PI_2, rgba([0.2, 0.32, 0.26]));
    }
    // ── the trailhead: a map board under a little roof, and a bin ────────
    if let Some((board, facing)) = spots.trailhead {
        let y = gh(board);
        let d = Vec2::from_angle(facing);
        for s in [-0.75f32, 0.75] {
            let q = board + d.perp() * s;
            g.part(Wood).boxed(Vec3::new(q.x, y + 1.05, q.y), Vec3::new(0.14, 2.1, 0.14), 0.0, rgba(wood));
        }
        g.part(Wood).boxed(Vec3::new(board.x, y + 1.35, board.y), Vec3::new(1.5, 0.95, 0.07), d.perp().to_angle(), rgba(mul(pal.wood, 0.9)));
        let face = board + d * 0.05;
        g.part(Matte).boxed(Vec3::new(face.x, y + 1.38, face.y), Vec3::new(1.3, 0.78, 0.02), d.perp().to_angle(), rgba([0.36, 0.5, 0.34]));
        g.part(Wood).boxed(Vec3::new(board.x, y + 2.15, board.y), Vec3::new(1.9, 0.08, 0.6), d.perp().to_angle(), rgba(mul(pal.wood, 0.6)));
        let bin = board + d.perp() * 1.5;
        lifted(g, gh(bin), |g| bin_world(g, bin, mul(pal.wood, 0.55)));
    }
    // ── woodland: dense native trees clear of the trails ────────────────
    let clear_vp = |w: Vec2| {
        spots.viewpoint.is_none_or(|(vp, look)| {
            let rel = w - vp;
            // The view: nothing in a wedge in front of the deck for 14 m.
            let ahead = rel.dot(Vec2::from_angle(look));
            rel.length() > 4.5 && !(ahead > 0.0 && ahead < 14.0 && rel.perp_dot(Vec2::from_angle(look)).abs() < 2.5 + ahead * 0.5)
        })
    };
    let clear_board = |w: Vec2| spots.trailhead.is_none_or(|(b, _)| b.distance(w) > 3.5);
    let mut placed: Vec<Vec2> = Vec::new();
    let leafy = matches!(pal.flora, crate::climate::Flora::Leafy | crate::climate::Flora::Dry);
    for _ in 0..((area / 24.0) as usize + 4).min(240) {
        let Some(p) = c.random_inside(rng, 1.6) else { continue };
        let w = f.to_world(p.x, p.y);
        if park.path_distance(w) < 2.6 || placed.iter().any(|q| q.distance(w) < 3.8) || !park.inside_world(w, 1.4) || !clear_vp(w) || !clear_board(w) || park.covered(w, 2.0) || !park.clear_of_benches(w, 2.0) {
            continue;
        }
        placed.push(w);
        let y = gh(w);
        let leaf = mul(pal.foliage, rng.random_range(0.62..0.95));
        let r = rng.random::<f32>();
        // [r25-flags] (PT30-1, Harvey: "it seems the trees got skewed on
        // the mountain top") On steep ground the trees are the short,
        // stocky ones of a real crag (`steep_tree_scale`): 20 m poles
        // with 2 m crowns up a 1-in-1 summit read as stretched.
        let k = steep_tree_scale(|q| gh(q), w);
        // [r31-faraway] (r25-flags review: trees on the crag came out as
        // wide as tall) The crown shrinks too, less than the height.
        let c = steep_crown_scale(k);
        // [sc-nature] [tree-size] Grown woodland sizes (whole height, crown radius; a
        // closed stand: `terrain::forest::size_of` has the sources).
        match pal.flora {
            crate::climate::Flora::Palms if r < 0.4 => {
                let h = rng.random_range(10.0..20.0) * k;
                crate::trees::tree(g, w, y, Species::Palm, h, crate::trees::palm_crown(h), mul(pal.bark, 1.3), leaf)
            }
            // [r34-trees] (fix pass 2) [tree-size] Real crowns, as the wood above.
            crate::climate::Flora::Conifers | crate::climate::Flora::Moss => {
                let h = rng.random_range(12.0..22.0f32);
                crate::trees::tree(g, w, y, Species::Conifer, h * k, h * rng.random_range(0.15..0.21) * c, pal.bark, leaf)
            }
            _ if r < if leafy { 0.3 } else { 0.15 } => {
                let h = rng.random_range(12.0..22.0f32);
                crate::trees::tree(g, w, y, Species::Conifer, h * k, h * rng.random_range(0.15..0.21) * c, pal.bark, leaf)
            }
            _ => {
                let h = rng.random_range(12.0..22.0f32);
                crate::trees::tree(g, w, y, Species::Broadleaf, h * k, h * rng.random_range(0.24..0.32) * c, pal.bark, leaf)
            }
        }
    }
    // ── near detail: shrubs, tufts and flowers, boulders on the steep ────
    g.lod(crate::surface::Lod::Near, |g| {
        let flowers = [[0.9, 0.85, 0.3], [0.8, 0.35, 0.6], [0.95, 0.95, 0.92], [0.55, 0.45, 0.9]];
        for _ in 0..((area / 16.0) as usize).min(260) {
            let Some(p) = c.random_inside(rng, 0.8) else { continue };
            let w = f.to_world(p.x, p.y);
            if park.path_distance(w) < 1.3 || !clear_board(w) || spots.viewpoint.is_some_and(|(vp, _)| vp.distance(w) < 3.0) {
                continue;
            }
            let y = gh(w);
            let k = rng.random::<f32>();
            if k < 0.35 {
                let r = rng.random_range(0.5..1.1);
                let col = mul(pal.foliage, rng.random_range(0.55..0.85));
                scrub_world(g, rng, w, y, r, col);
            } else if k < 0.5 {
                let col = flowers[rng.random_range(0..flowers.len())];
                g.part(Foliage).boxed(Vec3::new(w.x, y + 0.14, w.y), Vec3::new(0.22, 0.26, 0.22), 0.0, rgba(col));
            } else {
                let top = y + rng.random_range(0.35..0.75);
                let col = mul(pal.foliage_dry, rng.random_range(0.75..1.05));
                g.part(Foliage).cylinder_capped(w, 0.45, 0.12, y, top, 5, false, true, rgba(col));
            }
        }
        if spots.relief > 4.0 {
            for _ in 0..((area / 260.0) as usize).min(24) {
                let Some(p) = c.random_inside(rng, 1.5) else { continue };
                let w = f.to_world(p.x, p.y);
                let fall = (gh(w + Vec2::X * 2.0) - gh(w - Vec2::X * 2.0)).abs().max((gh(w + Vec2::Y * 2.0) - gh(w - Vec2::Y * 2.0)).abs()) / 4.0;
                if fall < 0.25 || park.path_distance(w) < 1.8 || placed.iter().any(|q| q.distance(w) < 1.5) {
                    continue;
                }
                let r = rng.random_range(0.5..1.3);
                let col = mul(pal.stone, rng.random_range(0.75..1.0));
                rock_world(g, rng, w, gh(w), r, col);
            }
        }
    });
}

/// [r25-flags] (PT30-1) How tall a woodland tree grows at `w` for the
/// ground's fall there (`gh`, metres; over 4 m both ways): full height up
/// to a 1-in-4 slope, then shorter as it steepens, down to 0.4 of it at
/// 1-in-1 and steeper (thin soil and wind on a crag).
pub(crate) fn steep_tree_scale(gh: impl Fn(Vec2) -> f32, w: Vec2) -> f32 {
    let fall = Vec2::new(gh(w + Vec2::X * 2.0) - gh(w - Vec2::X * 2.0), gh(w + Vec2::Y * 2.0) - gh(w - Vec2::Y * 2.0)).length() / 4.0;
    (1.0 - (fall - 0.25).max(0.0) * 0.8).clamp(0.4, 1.0)
}

/// [r31-faraway] A crag tree's crown radius against a full-grown one's,
/// for its height scale `k` ([`steep_tree_scale`]): the square root, so a
/// tree cut to 0.4 of its height keeps a crown narrower than it is tall.
pub(crate) fn steep_crown_scale(k: f32) -> f32 {
    k.clamp(0.0, 1.0).sqrt()
}

/// [r19-nature] Draw `body` (things standing on the ground at height 0)
/// raised by `dy`: a bench or a bin on the hillside.
fn lifted(g: &mut Geometry, dy: f32, body: impl FnOnce(&mut Geometry)) {
    for layer in g.detail.iter_mut() {
        if layer.is_empty() {
            layer.resize_with(crate::surface::Surface::ALL.len(), MeshData::default);
        }
    }
    let before: Vec<usize> = g.meshes_mut().map(|(_, m)| m.positions.len()).collect();
    let (trees, bikes) = (g.trees.len(), g.bikes.len());
    body(g);
    for at in g.trees[trees..].iter_mut().map(|t| &mut t.at).chain(g.bikes[bikes..].iter_mut().map(|b| &mut b.at)) {
        at.y += dy;
    }
    for ((_, m), b) in g.meshes_mut().zip(before) {
        for p in m.positions[b..].iter_mut() {
            p[1] += dy;
        }
    }
}

/// The lawn (or dirt and scrapes, or a lawn and a forecourt) by tier.
fn park_ground(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, park: &Park, inner: &[Vec2], lawn: &[Vec2]) {
    let (f, pal, layout, tier) = (&c.frame, c.palette, park.layout, park.tier);
    match tier {
        Tier::Low => {
            ground(g, f, Dirt, lawn, 0.03, mul(pal.dirt, 0.92));
            // Patches of dry grass and bare scrapes.
            for _ in 0..rng.random_range(6..14) {
                if let Some(p) = c.random_inside(rng, 2.0) {
                    let r = rng.random_range(1.5f32..4.0).min(distance_to_boundary(p, &c.lot_poly) - 0.3);
                    let blob = super::parts::ragged_blob(p.x, p.y, r, rng.random_range(0.0..TAU));
                    ground(g, f, Foliage, &blob, 0.04, mul(pal.foliage_dry, rng.random_range(0.8..1.1)));
                }
            }
            weeds(g, c, rng, inner, 24);
        }
        // [r19-photo] A lawn a little toward the soil and darker: the pure
        // foliage colour on the leaf texture read as bright plastic green
        // beside the city's grass ("parks felt weird").
        Tier::Mid => ground_plain(g, f, Foliage, lawn, 0.03, lawn_colour(pal, 0.3, 0.72)),
        Tier::High => {
            ground_plain(g, f, Foliage, lawn, 0.03, lawn_colour(pal, 0.2, 0.8));
            // A paved forecourt just inside the gate (of the park's main lot).
            let front = c.front_face(inner);
            if front.len > 6.0 && layout.anchor {
                front.bx(g, f, Paving, 0.0, 0.04, -1.2, Vec3::new((front.len * 0.6).min(14.0), 0.04, 2.4), mul(pal.paving, 1.15));
            }
        }
    }
}

/// [r19-photo] A park lawn: the climate's foliage taken `soil` of the way
/// toward its dirt, a quarter of the way to grey, times `k`. Tropical and
/// leafy palettes gave a saturated toy green (sRGB about 110, 180, 100 in
/// sun on Harvey's new city).
fn lawn_colour(pal: &Palette, soil: f32, k: f32) -> [f32; 3] {
    let c = crate::color::mix(pal.foliage, pal.dirt, soil);
    let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    mul(crate::color::mix(c, [lum, lum, lum], 0.25), k)
}

/// The paths, and the lamps and bins along them (one lamp by the gate of
/// a run-down park).
/// [r41-civic] What a park's walks are laid in: one choice for the whole
/// park (hashed from its cluster, which every lot of it shares, so a walk
/// keeps its surface from lot to lot). A run-down park's are trodden earth;
/// a kept one's asphalt or concrete pavers with a concrete curb; a fine
/// one's stone flags with granite edging or raked gravel held by a steel
/// edge. Every walk was one flat paving color.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Walk {
    Earth,
    Asphalt,
    Pavers,
    Flags,
    Gravel,
}

impl Walk {
    fn of(park: &Park) -> Walk {
        let k = nd_sim::hash::mix01(park.layout.cluster_area.to_bits() as u64 ^ (park.layout.cluster_lots as u64) << 40, 0x3A1C);
        match park.tier {
            Tier::Low => Walk::Earth,
            Tier::Mid => if k < 0.4 { Walk::Asphalt } else { Walk::Pavers },
            Tier::High => if k < 0.35 { Walk::Gravel } else { Walk::Flags },
        }
    }

    /// The surface, its color and the walk's height.
    fn laid(self, pal: &Palette) -> (crate::surface::Surface, [f32; 3], f32) {
        match self {
            Walk::Earth => (Dirt, mul(pal.dirt, 0.72), 0.05),
            Walk::Asphalt => (Asphalt, mul(pal.asphalt, 1.2), 0.06),
            Walk::Pavers => (Pavers, mul(pal.paving, 0.98), 0.06),
            Walk::Flags => (Paving, mul(pal.paving, 1.18), 0.06),
            Walk::Gravel => (Gravel, mix(pal.gravel, [0.62, 0.58, 0.5], 0.4), 0.055),
        }
    }
}

/// Where the line from `p` to `q` runs within `half` of the one from `a` to `b`,
/// between its ends (0 to 1 along it).
fn over_strip(p: Vec2, q: Vec2, a: Vec2, b: Vec2, half: f32) -> Option<(f32, f32)> {
    let (len, d) = (a.distance(b), (b - a).normalize_or_zero());
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for (axis, from, to) in [(d, 0.0, len), (d.perp(), -half, half)] {
        let (s, e) = ((p - a).dot(axis), (q - a).dot(axis));
        if (e - s).abs() < 1e-5 {
            if s < from || s > to {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((from - s) / (e - s), (to - s) / (e - s));
        (lo, hi) = (lo.max(t0.min(t1)), hi.min(t0.max(t1)));
    }
    (lo < hi).then_some((lo, hi))
}

/// The same for a round of paving.
fn over_round(p: Vec2, q: Vec2, at: Vec2, r: f32) -> Option<(f32, f32)> {
    let (d, l2) = (q - p, p.distance_squared(q).max(1e-9));
    let t = (at - p).dot(d) / l2;
    let half = ((r * r - (p + d * t).distance_squared(at)) / l2).max(0.0).sqrt();
    let (lo, hi) = ((t - half).max(0.0), (t + half).min(1.0));
    (lo < hi).then_some((lo, hi))
}

/// The stretches of a line that are not covered: `covers` gives where its
/// `k`th piece, from `p` to `q`, is (0 to 1 along it).
fn uncovered(line: &[Vec2], covers: impl Fn(usize, Vec2, Vec2) -> Vec<(f32, f32)>) -> Vec<Vec<Vec2>> {
    let mut out: Vec<Vec<Vec2>> = Vec::new();
    let mut run: Vec<Vec2> = Vec::new();
    let mut end = |run: &mut Vec<Vec2>| {
        let run = std::mem::take(run);
        if run.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() > 0.1 {
            out.push(run);
        }
    };
    for (k, w) in line.windows(2).enumerate() {
        let mut cut = covers(k, w[0], w[1]);
        cut.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Free from here on, up to the next cover or the piece's end.
        let mut at = 0.0f32;
        for (lo, hi) in cut.into_iter().map(|(lo, hi)| (lo, Some(hi))).chain([(1.0, None)]) {
            if lo > at {
                if run.is_empty() {
                    run.push(w[0].lerp(w[1], at));
                }
                run.push(w[0].lerp(w[1], lo));
            }
            let Some(hi) = hi else { break };
            end(&mut run);
            at = at.max(hi);
        }
    }
    end(&mut run);
    out
}

/// The lines of the edging along the paths, `off` from their middles: everywhere
/// but where the paving goes on, in another path, round the place they meet or
/// round a feature. (They ran on across one another wherever paths met, and lay
/// there like beams thrown on a heap.)
fn edgings(park: &Park, walks: &[Vec<Vec2>], off: f32) -> Vec<Vec<Vec2>> {
    let half = park.path_width * 0.5;
    let rounds: Vec<(Vec2, f32)> = park.layout.features.iter().filter_map(|f| park.paving_round(f).map(|p| (f.pos, p.0))).collect();
    let strips: Vec<(usize, usize, Vec2, Vec2)> = walks.iter().enumerate().flat_map(|(i, w)| w.windows(2).enumerate().map(move |(k, s)| (i, k, s[0], s[1]))).collect();
    // (Not by the piece of a path the edging runs along, nor the next to it.)
    let covers = |i: usize, k: usize, p: Vec2, q: Vec2| -> Vec<(f32, f32)> {
        let others = strips.iter().filter(|s| s.0 != i || s.1.abs_diff(k) > 1);
        let bends = |s: &(usize, usize, Vec2, Vec2)| [over_strip(p, q, s.2, s.3, half), over_round(p, q, s.2, half), over_round(p, q, s.3, half)];
        others.flat_map(bends).flatten().chain(rounds.iter().filter_map(|(at, r)| over_round(p, q, *at, *r))).collect()
    };
    let along = walks.iter().enumerate().flat_map(|(i, path)| [-off, off].map(|side| (i, offset_path(path, side))));
    let mut out: Vec<Vec<Vec2>> = along.flat_map(|(i, line)| uncovered(&line, |k, p, q| covers(i, k, p, q))).collect();
    // Round the outer corner of the place they meet.
    if let Some(hub) = park.hub() {
        let mut ring = circle(hub, off, 24, 0.0);
        ring.push(ring[0]);
        out.extend(uncovered(&ring, |_, p, q| strips.iter().filter_map(|s| over_strip(p, q, s.2, s.3, off)).chain(rounds.iter().filter_map(|(at, r)| over_round(p, q, *at, *r))).collect()));
    }
    out
}

fn park_paths(g: &mut Geometry, c: &Ctx, park: &Park) {
    let (pal, layout, tier) = (c.palette, park.layout, park.tier);
    let walk = Walk::of(park);
    let (surface, color, y) = walk.laid(pal);
    // [r8-parks] A walk that meets the car park stops at its kerb: people
    // cross the yard itself on foot.
    let walks: Vec<Vec<Vec2>> = match park.yard {
        Some(yd) => layout.paths.iter().flat_map(|p| clip_off(p, |q| yd.distance(q) < 0.2)).collect(),
        None => layout.paths.clone(),
    };
    for path in &walks {
        g.part(surface).path_strip(path, 0.0, park.path_width, y, rgba(color));
    }
    if let Some(hub) = park.hub() {
        g.part(surface).ground_polygon(&circle(hub, park.path_width * 0.5, 24, 0.0), y, rgba(color));
    }
    // What holds the walks, how wide and high, and its color: a steel edge a
    // finger proud of the lawn round gravel; [r41-civic] granite, a curb proud of
    // the flags; [r19-photo] low concrete (the paving lay on the lawn as a flat
    // ribbon with nothing at its edge). Trodden earth has none.
    let edge = match (walk, tier) {
        (Walk::Gravel, _) => Some((Metal, 0.02, -0.03, 0.025, mul(pal.steel, 0.45))),
        (_, Tier::High) => Some((Stone, 0.2, -0.02, 0.07, mul(pal.stone, 1.3))),
        (_, Tier::Mid) => Some((Concrete, 0.12, -0.02, 0.05, mul(pal.curb, 1.05))),
        _ => None,
    };
    if let Some((of, wide, from, to, color)) = edge {
        for line in edgings(park, &walks, (park.path_width + wide) * 0.5) {
            g.part(of).path_box(&line, 0.0, wide, y + from, y + to, rgba(color));
        }
    }
    // Lamps and bins along the paths.
    if tier != Tier::Low {
        let lamp_gap = if tier == Tier::High { 13.0 } else { 16.0 };
        let mut s_lamp = lamp_gap * 0.4;
        let mut s_bin = 11.0;
        let mut side = 1.0f32;
        for path in &layout.paths {
            for seg in path.windows(2) {
                let (a, b) = (seg[0], seg[1]);
                let len = a.distance(b);
                if len < 1e-3 {
                    continue;
                }
                let d = (b - a) / len;
                let right = Vec2::new(-d.y, d.x);
                while s_lamp < len {
                    let w = a + d * s_lamp + right * side * (park.path_width * 0.5 + 0.7);
                    if park.inside_world(w, 0.6) && park.clear_of_features(w, 0.5) && park.clear_of_benches(w, 1.2) {
                        lamp_post_world(g, w, if tier == Tier::High { 4.0 } else { 3.4 }, pal.lamp);
                    }
                    side = -side;
                    s_lamp += lamp_gap;
                }
                s_lamp -= len;
                while s_bin < len {
                    let w = a + d * s_bin - right * side * (park.path_width * 0.5 + 0.5);
                    if park.inside_world(w, 0.5) && park.clear_of_features(w, 0.5) && park.clear_of_benches(w, 1.0) {
                        bin_world(g, w, mul(pal.steel, 0.5));
                    }
                    s_bin += 27.0;
                }
                s_bin -= len;
            }
        }
    } else if let (Some(gate), Some(path)) = (layout.entrances.first(), layout.paths.first()) {
        let dir = (path.get(1).copied().unwrap_or(*gate) - *gate).normalize_or_zero();
        let w = *gate + dir * 1.5 + dir.perp() * 1.6;
        if park.inside_world(w, 0.3) {
            lamp_post_world(g, w, 4.5, mul(pal.street_lamp, 0.4));
        }
    }
}

/// The benches (broken ones and litter in a run-down park, and a drum fire).
fn park_benches(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, park: &Park) {
    let (f, pal, layout, tier) = (&c.frame, c.palette, park.layout, park.tier);
    for (i, (w, facing)) in layout.benches.iter().enumerate() {
        let yaw = facing + FRAC_PI_2;
        if tier == Tier::Low && (i + c.seed as usize) % 3 == 0 {
            crate::props::bench(g, *w, yaw, pal.plywood, CHARCOAL, true);
        } else {
            let wood = if tier == Tier::High { mul(pal.wood, 1.1) } else { pal.wood };
            bench_world(g, *w, yaw, wood, CHARCOAL);
        }
        if tier == Tier::Low && rng.random_bool(0.5) {
            // Litter.
            for _ in 0..rng.random_range(1..4) {
                let p = *w + Vec2::new(rng.random_range(-1.5..1.5), rng.random_range(-1.5..1.5));
                g.part(Tarp).boxed(Vec3::new(p.x, 0.06, p.y), Vec3::new(0.3, 0.12, 0.2), rng.random_range(0.0..TAU), rgba(pick(rng, &pal.tarp_colors)));
            }
        }
    }
    if tier == Tier::Low {
        if let Some((w, facing)) = layout.benches.first() {
            let p = *w + Vec2::from_angle(*facing) * 2.0;
            if park.inside_world(p, 0.8) {
                drum_fire(g, f, pal, f.to_local(p));
            }
        }
    }
}

/// What lines the edges (chain-link and tagged walls, hedges, railings)
/// with gaps at the entrances, and the gate.
fn park_edges(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, park: &Park, inner: &[Vec2]) {
    let (f, pal, layout, tier) = (&c.frame, c.palette, park.layout, park.tier);
    let faces = c.faces(inner);
    let front = c.front_face(inner);
    // Every entrance (the street gate and the gaps to neighbouring park
    // lots) gets an opening in whatever lines the edge.
    let gaps: Vec<Vec2> = layout.entrances.iter().map(|e| f.to_local(*e)).collect();
    // [r8-parks] Only the park's outside is lined: the stretches facing
    // another lot of it (touching, or across a footpath through it) stay
    // open, and so does the street side of its car park.
    let inner_local: Vec<(Vec2, Vec2)> = layout.inner_edges.iter().map(|(a, b)| (f.to_local(*a), f.to_local(*b))).chain(park.yard.map(|y| (f.to_local(y.outline[0]), f.to_local(y.outline[1])))).collect();
    let open_runs = |face: &Face, runs: Vec<(f32, f32)>| -> Vec<(f32, f32)> {
        let mut cover: Vec<(f32, f32)> = Vec::new();
        for (a, b) in &inner_local {
            let (ra, rb) = (*a - face.mid(), *b - face.mid());
            if ra.dot(face.out).abs() > 1.2 || rb.dot(face.out).abs() > 1.2 {
                continue;
            }
            let (ta, tb) = (ra.dot(face.tangent), rb.dot(face.tangent));
            cover.push((ta.min(tb) - 0.4, ta.max(tb) + 0.4));
        }
        let mut out = runs;
        for (lo, hi) in cover {
            let mut next = Vec::new();
            for (a, b) in out {
                if lo > a {
                    next.push((a, lo.min(b)));
                }
                if hi < b {
                    next.push((hi.max(a), b));
                }
            }
            out = next;
        }
        out.into_iter().filter(|(a, b)| b - a > 1.0).collect()
    };
    match tier {
        Tier::Low => {
            // Bits of chain-link, a tagged wall.
            for (i, face) in faces.iter().enumerate() {
                if face.is_front || face.len < 5.0 {
                    continue;
                }
                for (t0, t1) in open_runs(face, vec![(-face.len * 0.5, face.len * 0.5)]) {
                    let len = t1 - t0;
                    if len < 4.0 {
                        continue;
                    }
                    let mid = (t0 + t1) * 0.5;
                    if i % 2 == 0 {
                        fence(g, c, face.at(t0, 0.0), face.at(t0 + len * 0.8, 0.0), 1.8, false);
                    } else {
                        // [r41-civic] Old brick or concrete block under a
                        // coping (a bare slab of one gray before).
                        let brick = hp(c, f.to_world(mid, 0.0), 0x5B0) < 0.5;
                        let (ws, wc) = if brick { (Brick, mul(pick(rng, &pal.brick), 0.85)) } else { (Concrete, mul(pick(rng, &pal.concrete), 0.8)) };
                        face.bx(g, f, ws, mid, 0.9, -0.2, Vec3::new(len * 0.8, 1.8, 0.3), wc);
                        g.lod(crate::surface::Lod::Mid, |g| face.bx(g, f, Concrete, mid, 1.845, -0.2, Vec3::new(len * 0.8 + 0.06, 0.09, 0.4), mix(wc, [0.6, 0.6, 0.58], 0.5)));
                        // Tagged on both sides: the inside faces the lot, the outside the neighbour.
                        let inner = Face::from_edge(face.at(mid + len * 0.4, -0.35), face.at(mid - len * 0.4, -0.35));
                        graffiti(g, c, rng, &inner, 0.1, 1.7, 2.5);
                        let outer = Face::from_edge(face.at(mid - len * 0.4, -0.05), face.at(mid + len * 0.4, -0.05));
                        graffiti(g, c, rng, &outer, 0.1, 1.7, 1.5);
                    }
                }
            }
        }
        Tier::Mid => {
            for face in faces.iter() {
                if face.len < 3.0 {
                    continue;
                }
                for (t0, t1) in open_runs(face, edge_runs(face, &gaps, 2.0)) {
                    hedge(g, c, face.at(t0, 0.0), face.at(t1, 0.0), if face.is_front { 1.1 } else { 1.3 }, 0.8, pal.foliage);
                }
            }
            // Gate pillars at the main entrance only.
            for s in [-1.0f32, 1.0] {
                if !layout.anchor {
                    break;
                }
                let p = front.at(s * 1.9, -0.2);
                if park.clear_of_features(f.to_world(p.x, p.y), 0.3) {
                    f.bx(g, Stone, p.x, 0.7, p.y, Vec3::new(0.5, 1.4, 0.5), mul(pal.stone, 1.2));
                    // [r41-civic] The pier's cap.
                    g.lod(crate::surface::Lod::Mid, |g| f.bx(g, Stone, p.x, 1.45, p.y, Vec3::new(0.66, 0.1, 0.66), mul(pal.stone, 1.35)));
                }
            }
        }
        Tier::High => {
            for face in faces.iter() {
                if face.len < 3.0 {
                    continue;
                }
                for (t0, t1) in open_runs(face, edge_runs(face, &gaps, 2.2)) {
                    railing(g, c, face, t0, t1);
                }
            }
            if layout.anchor {
                for s in [-1.0f32, 1.0] {
                    let p = front.at(s * 2.4, -0.3);
                    if !park.clear_of_features(f.to_world(p.x, p.y), 0.3) {
                        continue;
                    }
                    f.bx(g, Stone, p.x, 1.0, p.y, Vec3::new(0.7, 2.0, 0.7), mul(pal.stone, 1.5));
                    // [r41-civic] A cap and a plinth course on the pier,
                    // the lantern on the cap.
                    g.lod(crate::surface::Lod::Mid, |g| {
                        f.bx(g, Stone, p.x, 1.96, p.y, Vec3::new(0.86, 0.12, 0.86), mul(pal.stone, 1.6));
                        f.bx(g, Stone, p.x, 0.2, p.y, Vec3::new(0.8, 0.4, 0.8), mul(pal.stone, 1.35));
                    });
                    f.bx(g, Glow, p.x, 2.15, p.y, Vec3::new(0.3, 0.3, 0.3), mul(pal.lamp, 0.8));
                }
                // A sign with the park's name by the gate.
                sign_board(g, c, rng, &front, -front.len * 0.3, 1.6, (front.len * 0.25).min(4.0), 0.6);
            }
        }
    }
}

/// [r8-parks] The runs of a polyline outside where `cut` holds, a metre
/// at a time.
fn clip_off(path: &[Vec2], cut: impl Fn(Vec2) -> bool) -> Vec<Vec<Vec2>> {
    let mut out: Vec<Vec<Vec2>> = Vec::new();
    let mut run: Vec<Vec2> = Vec::new();
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let n = (a.distance(b).ceil() as usize).max(1);
        for k in 0..=n {
            let p = a.lerp(b, k as f32 / n as f32);
            if cut(p) {
                if run.len() >= 2 {
                    out.push(std::mem::take(&mut run));
                }
                run.clear();
            } else if run.last().is_none_or(|q| q.distance(p) > 1e-3) {
                // Only the corners and the ends of a run need keeping.
                if k == 0 || k == n || run.is_empty() || cut(a.lerp(b, (k + 1) as f32 / n as f32)) {
                    run.push(p);
                }
            }
        }
    }
    if run.len() >= 2 {
        out.push(run);
    }
    out
}

/// The parts of the outline `poly` not covered by any of `seams` (stretches
/// the park's other lots also border), as world segments.
fn open_stretches(poly: &[Vec2], seams: &[(Vec2, Vec2)]) -> Vec<(Vec2, Vec2)> {
    let n = poly.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let len = a.distance(b);
        if len < 1e-3 {
            continue;
        }
        let dir = (b - a) / len;
        // Covered intervals along this edge, from the seams lying on it.
        let mut cover: Vec<(f32, f32)> = seams
            .iter()
            .filter(|(p, q)| (*p - a).perp_dot(dir).abs() < 0.3 && (*q - a).perp_dot(dir).abs() < 0.3)
            .map(|(p, q)| {
                let (t0, t1) = ((*p - a).dot(dir), (*q - a).dot(dir));
                (t0.min(t1).max(0.0), t0.max(t1).min(len))
            })
            .filter(|(lo, hi)| hi > lo)
            .collect();
        cover.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut t = 0.0f32;
        for (lo, hi) in cover {
            if lo > t + 0.01 {
                out.push((a + dir * t, a + dir * lo));
            }
            t = t.max(hi);
        }
        if t < len - 0.01 {
            out.push((a + dir * t, b));
        }
    }
    out
}

/// `poly` with each edge `i` moved in by `inset(i)` (negative: out), the
/// corners at the meeting of the moved edges (mitres capped at 1.5 m).
fn inset_edges(poly: &[Vec2], inset: impl Fn(usize) -> f32) -> Vec<Vec2> {
    let n = poly.len();
    if n < 3 {
        return poly.to_vec();
    }
    // Inward normal: the polygon's winding decides which side is in.
    let ccw = nd_sim::zoning::polygon_area(poly) > 0.0;
    let normal = |i: usize| {
        let d = (poly[(i + 1) % n] - poly[i]).normalize_or_zero();
        if ccw { d.perp() } else { -d.perp() }
    };
    let moved: Vec<Vec2> = (0..n)
        .map(|i| {
            let prev = (i + n - 1) % n;
            let (d1, d2) = ((poly[i] - poly[prev]).normalize_or_zero(), (poly[(i + 1) % n] - poly[i]).normalize_or_zero());
            let a = poly[prev] + normal(prev) * inset(prev);
            let b = poly[i] + normal(i) * inset(i);
            let denom = d1.perp_dot(d2);
            let q = if denom.abs() < 1e-4 { poly[i] + (normal(prev) * inset(prev) + normal(i) * inset(i)) * 0.5 } else { a + d1 * ((b - a).perp_dot(d2) / denom) };
            let off = q - poly[i];
            if off.length() > 1.5 { poly[i] + off.normalize_or_zero() * 1.5 } else { q }
        })
        .collect();
    let least = (0..n).map(&inset).fold(0.0, f32::min) * 1.5 - 0.01;
    if nd_sim::geom::self_intersects(&moved) { moved_in(poly, inset, least).unwrap_or(moved) } else { moved }
}

/// The stretches of a face (as offsets from its middle) that are not an
/// opening: every gap point near the face cuts out `half` metres each way.
fn edge_runs(face: &Face, gaps: &[Vec2], half: f32) -> Vec<(f32, f32)> {
    let mut runs = vec![(-face.len * 0.5, face.len * 0.5)];
    for gp in gaps {
        let rel = *gp - face.mid();
        let t = rel.dot(face.tangent);
        let off = rel.dot(face.out).abs();
        if off > 3.0 || t.abs() > face.len * 0.5 + 1.0 {
            continue;
        }
        let mut next = Vec::new();
        for (a, b) in runs {
            if t - half > a {
                next.push((a, (t - half).min(b)));
            }
            if t + half < b {
                next.push(((t + half).max(a), b));
            }
        }
        runs = next;
    }
    runs.into_iter().filter(|(a, b)| b - a > 1.0).collect()
}

/// Iron railing along a face between two offsets along it.
fn railing(g: &mut Geometry, c: &Ctx, face: &Face, t0: f32, t1: f32) {
    let f = &c.frame;
    let (t0, t1) = (t0.min(t1), t0.max(t1));
    if t1 - t0 < 1.0 {
        return;
    }
    let dark = [0.08, 0.08, 0.09];
    let n = ((t1 - t0) / 2.4).ceil().max(1.0) as i32;
    for k in 0..=n {
        let t = t0 + (t1 - t0) * k as f32 / n as f32;
        let p = face.at(t, -0.2);
        f.bx(g, Matte, p.x, 0.6, p.y, Vec3::new(0.1, 1.2, 0.1), dark);
    }
    let mid = (t0 + t1) * 0.5;
    face.bx(g, f, Matte, mid, 1.15, -0.2, Vec3::new(t1 - t0, 0.05, 0.05), dark);
    face.bx(g, f, Matte, mid, 0.35, -0.2, Vec3::new(t1 - t0, 0.05, 0.05), dark);
}

// ── trees ────────────────────────────────────────────────────────────────────

fn trees(g: &mut Geometry, rng: &mut impl Rng, park: &Park, pal: &Palette) {
    let area = nd_sim::zoning::polygon_area(&park.lot).abs();
    let (spacing, cap): (f32, usize) = match park.tier {
        Tier::Low => (10.0, 3 + (area / 800.0) as usize),
        Tier::Mid => (7.0, (area / 44.0) as usize + 2),
        Tier::High => (6.8, (area / 59.0) as usize + 2),
    };
    let mut placed: Vec<(Vec2, f32)> = Vec::new();
    // Formal avenues: trees flanking the paths on dear land.
    if park.tier == Tier::High {
        for path in &park.layout.paths {
            for seg in path.windows(2) {
                let (a, b) = (seg[0], seg[1]);
                let len = a.distance(b);
                if len < 10.0 {
                    continue;
                }
                let d = (b - a) / len;
                let right = Vec2::new(-d.y, d.x);
                let mut s = 5.0;
                while s < len - 4.0 {
                    for side in [-1.0f32, 1.0] {
                        let w = a + d * s + right * side * (park.path_width * 0.5 + 2.4);
                        if park.inside_world(w, 2.6) && !park.covered(w, 2.6) && park.clear_of_features(w, 1.5) && park.clear_of_benches(w, 1.6) && placed.iter().all(|(p, _)| p.distance(w) > 5.0) && park.path_distance(w) > park.path_width * 0.5 + 1.6 {
                            // [sc-nature] [tree-size] An avenue tree 10 m tall, crown 6 m across
                            // (young avenue limes/planes, Urban Tree Database);
                            // was a 7 m tree with a 2.3 m crown.
                            crate::trees::park_tree(g, pal, w, 10.0, 3.0, mul(pal.foliage, 0.95));
                            placed.push((w, 3.0));
                        }
                    }
                    s += 7.5;
                }
            }
        }
    }
    // Then fill the lawns from a jittered, shuffled grid.
    let (lo, hi) = bounds(&park.lot);
    let step = 3.0;
    let mut candidates: Vec<Vec2> = Vec::new();
    let mut v = lo.y + 1.0;
    while v < hi.y {
        let mut u = lo.x + 1.0;
        while u < hi.x {
            candidates.push(Vec2::new(u + rng.random_range(-1.2..1.2), v + rng.random_range(-1.2..1.2)));
            u += step;
        }
        v += step;
    }
    for i in (1..candidates.len()).rev() {
        let j = rng.random_range(0..=i);
        candidates.swap(i, j);
    }
    let mut count = 0;
    for w in candidates {
        if count >= cap {
            break;
        }
        // [sc-nature] Whole height and crown radius of grown park trees:
        // lawn trees 8-16 m with crowns 0.6-0.9 x their height across
        // (open-grown, USDA Urban Tree Database, McPherson et al. 2016),
        // conifers 10-18 m with crowns 0.3-0.4 x across, palms 8-18 m; the
        // cheap park's scrubby trees and dead snags 4-8 m. Were 2.5-8 m
        // with crowns 1.5-4 m across (half a real tree).
        let (kind, h, canopy) = match park.tier {
            Tier::Low => {
                if rng.random_bool(0.6) {
                    (0, rng.random_range(4.0..8.0), 1.2)
                } else {
                    (1, rng.random_range(5.0..8.0), rng.random_range(2.0..3.0))
                }
            }
            Tier::Mid => (1, rng.random_range(8.0..14.0), rng.random_range(3.0..5.0)),
            Tier::High => match rng.random_range(0..4) {
                0 => (2, rng.random_range(10.0..18.0), rng.random_range(2.0..3.2)),
                1 => (3, rng.random_range(8.0..18.0), 2.6),
                _ => (1, rng.random_range(10.0..16.0), rng.random_range(3.5..6.0)),
            },
        };
        // Room each kind needs to the lot edge: a palm's fronds
        // (`trees::palm_fronds`); a crown its radius.
        let reach = match kind {
            0 => 1.6,
            2 => canopy + 0.4,
            3 => crate::trees::palm_fronds(h) + 0.3,
            // The crown's bumps reach 1.07 x its radius: the crown kept
            // over the park's own ground (a neighbour may cut back what
            // hangs over the boundary, the common-law right of abatement;
            // it was let 0.5 m over to fit the lot tests' 1 m tolerance).
            _ => canopy * 1.07,
        };
        if !park.inside_world(w, reach) || park.covered(w, reach) || park.path_distance(w) < park.path_width * 0.5 + canopy * 0.6 + 0.6 || !park.clear_of_features(w, canopy * 0.5 + 1.0) || !park.clear_of_benches(w, 1.4) {
            continue;
        }
        if placed.iter().any(|(p, pc)| p.distance(w) < spacing.min(canopy + pc + 1.0).max(spacing * 0.6)) {
            continue;
        }
        let (tk, leaf) = match kind {
            0 => (Species::Dead, pal.foliage),
            2 => (Species::Conifer, mul(pal.foliage, 0.7)),
            3 => (Species::Palm, mul(pal.foliage, 1.1)),
            _ => (Species::Broadleaf, mul(pal.foliage, rng.random_range(0.8..1.15))),
        };
        if tk == Species::Broadleaf {
            // [tree-size] The park tree sized above (Urban Tree Database).
            crate::trees::park_tree(g, pal, w, h, canopy, leaf);
        } else {
            // [r39-hunt] (BH-9) A palm's crown fills the room kept for it.
            let canopy = if tk == Species::Palm { reach } else { canopy };
            crate::trees::tree(g, w, 0.0, tk, h, canopy, if tk == Species::Dead { mul(pal.bark, 0.8) } else { pal.bark }, leaf);
        }
        placed.push((w, canopy));
        count += 1;
    }
}

// ── features ─────────────────────────────────────────────────────────────────

/// Features are planned by the sim to fit their radius on the lot; what each
/// one adds around that radius (paving, tables, a booth, steps) is checked
/// against the lot here so nothing lands on the neighbours.
fn feature(g: &mut Geometry, rng: &mut impl Rng, park: &Park, s: &ParkFeatureSlot, pal: &Palette) {
    let (w, r, yaw) = (s.pos, s.radius, s.heading);
    if let Some((round, light)) = park.paving_round(s) {
        g.part(Paving).ground_polygon(&circle(w, round, 20, 0.0), 0.045, rgba(mul(pal.paving, light)));
    }
    match s.kind {
        ParkFeature::Court => court(g, rng, park, w, r, yaw, park.tier, pal),
        ParkFeature::Skatepark => skatepark(g, w, r, yaw, pal),
        ParkFeature::Playground => playground(g, rng, w, r, yaw, park.tier, pal),
        ParkFeature::Pond => water(g, rng, w, r, park.tier, pal, false),
        ParkFeature::Lake => water(g, rng, w, r, park.tier, pal, true),
        ParkFeature::Fountain => fountain(g, w, r, pal),
        ParkFeature::Bandstand => bandstand(g, park, w, r, yaw, pal),
        ParkFeature::Carousel => carousel(g, rng, w, r, pal),
        ParkFeature::FerrisWheel => ferris_wheel(g, park, w, r, yaw, pal),
        ParkFeature::Kiosk => kiosk(g, rng, park, w, r, yaw, pal),
        ParkFeature::FlowerBed => flower_bed(g, rng, w, r, pal),
        ParkFeature::Statue => statue(g, w, yaw, pal),
        ParkFeature::DogRun => dog_run(g, w, r, yaw, pal),
        ParkFeature::Lawn => g.part(Lawn).ground_polygon(&circle(w, r, 16, 0.0), 0.045, rgba(super::parts::lot_lawn(mul(pal.foliage, 1.15), w))),
        ParkFeature::CommunityCentre => community_centre(g, rng, park, w, r, yaw, pal),
        ParkFeature::Cafe => cafe(g, rng, park, w, r, yaw, pal),
        ParkFeature::Toilets => toilets(g, park, w, r, yaw, pal),
        ParkFeature::SportsPitch => sports_pitch(g, rng, park, w, r, yaw, pal),
        ParkFeature::Allotments => allotments(g, rng, w, r, yaw, pal),
    }
}

fn circle(w: Vec2, r: f32, n: usize, rot: f32) -> Vec<Vec2> {
    (0..n).map(|i| w + Vec2::from_angle(rot + i as f32 / n as f32 * TAU) * r).collect()
}

/// A rectangle's corners in world space, `hw` along the heading and `hd` across.
fn rect_world(w: Vec2, hw: f32, hd: f32, yaw: f32) -> [Vec2; 4] {
    let d = Vec2::from_angle(yaw);
    let n = d.perp();
    [w - d * hw - n * hd, w + d * hw - n * hd, w + d * hw + n * hd, w - d * hw + n * hd]
}

fn rail(g: &mut Geometry, a: Vec2, b: Vec2, y: f32, thick: f32, color: [f32; 3]) {
    g.part(Matte).beam(Vec3::new(a.x, y, a.y), Vec3::new(b.x, y, b.y), thick, rgba(color));
}

#[allow(clippy::too_many_arguments)]
fn court(g: &mut Geometry, rng: &mut impl Rng, park: &Park, w: Vec2, r: f32, yaw: f32, tier: Tier, pal: &Palette) {
    let (hw, hd) = (r * 0.92, r * 0.55);
    let worn = if tier == Tier::Low { 0.8 } else { 1.0 };
    g.part(Asphalt).boxed(Vec3::new(w.x, 0.03, w.y), Vec3::new(hw * 2.0, 0.06, hd * 2.0), yaw, rgba(mul(pal.asphalt, 1.35 * worn)));
    let line = mul(pal.lane_marker, 0.8 * worn);
    let d = Vec2::from_angle(yaw);
    let n = d.perp();
    let d3 = Vec3::new(d.x, 0.0, d.y);
    let n3 = Vec3::new(n.x, 0.0, n.y);
    // Painted lines: one quad each.
    let paint = |g: &mut Geometry, c: Vec2, along: Vec3, across: Vec3, len: f32| {
        g.part(Matte).decal(Vec3::new(c.x, 0.072, c.y), along, across, len, 0.08, Vec3::Y, rgba(line));
    };
    for s in [-1.0f32, 1.0] {
        paint(g, w + n * hd * s * 0.97, d3, n3, hw * 1.94);
        paint(g, w + d * hw * s * 0.97, n3, d3, hd * 1.94);
    }
    paint(g, w, n3, d3, hd * 1.94);
    g.part(Matte).cylinder(w, 1.8, 1.8, 0.065, 0.075, 16, rgba(line));
    for s in [-1.0f32, 1.0] {
        let base = w + d * (hw * s - 0.9 * s);
        let post = base + d * s * 0.9;
        if !park.inside_world(post, 0.3) {
            continue;
        }
        g.part(Matte).cylinder(post, 0.07, 0.07, 0.0, 3.3, 8, rgba(mul(pal.steel, 0.6)));
        let bent = tier == Tier::Low && s > 0.0;
        if bent {
            // Hoop gone, backboard hanging.
            g.part(Panel).boxed(Vec3::new(base.x, 2.8, base.y), Vec3::new(0.05, 1.0, 1.4), yaw + 0.4, rgba(mul(pal.plywood, 0.7)));
            continue;
        }
        g.part(Panel).boxed(Vec3::new(base.x, 3.2, base.y), Vec3::new(0.05, 1.05, 1.8), yaw, rgba([0.85, 0.85, 0.88]));
        let ring = base - d * s * 0.5;
        g.part(Matte).cylinder(ring, 0.45, 0.45, 3.02, 3.06, 12, rgba([0.95, 0.4, 0.1]));
    }
    if tier == Tier::Low {
        for _ in 0..rng.random_range(3..7) {
            let p = w + d * rng.random_range(-hw * 0.9..hw * 0.9) + n * rng.random_range(-hd * 0.9..hd * 0.9);
            let a = rng.random_range(0.0..TAU);
            g.part(Matte).decal(Vec3::new(p.x, 0.068, p.y), Vec3::new(a.cos(), 0.0, a.sin()), Vec3::new(-a.sin(), 0.0, a.cos()), rng.random_range(1.0..3.0), 0.08, Vec3::Y, rgba([0.05, 0.05, 0.05]));
        }
    }
}

fn skatepark(g: &mut Geometry, w: Vec2, r: f32, yaw: f32, pal: &Palette) {
    let (hw, hd) = (r * 0.9, r * 0.6);
    let concrete = mul(pal.concrete(0), 1.1);
    g.part(Concrete).boxed(Vec3::new(w.x, 0.05, w.y), Vec3::new(hw * 2.0, 0.1, hd * 2.0), yaw, rgba(concrete));
    let d = Vec2::from_angle(yaw);
    let n = d.perp();
    // Quarter pipes at both ends, a box and a rail in the middle.
    for s in [-1.0f32, 1.0] {
        let back = w + d * (hw - 0.2) * s;
        let front = w + d * (hw - 3.0) * s;
        let b0 = Vec3::new(front.x - n.x * hd * 0.8, 0.1, front.y - n.y * hd * 0.8);
        let b1 = Vec3::new(front.x + n.x * hd * 0.8, 0.1, front.y + n.y * hd * 0.8);
        let t0 = Vec3::new(back.x - n.x * hd * 0.8, 0.1, back.y - n.y * hd * 0.8);
        let t1 = Vec3::new(back.x + n.x * hd * 0.8, 0.1, back.y + n.y * hd * 0.8);
        g.part(Concrete).frustum(&[b0, b1, b1 + Vec3::Y * 0.05, b0 + Vec3::Y * 0.05], &[t0, t1, t1 + Vec3::Y * 1.8, t0 + Vec3::Y * 1.8], rgba(mul(concrete, 0.95)));
        g.part(Matte).beam(t0 + Vec3::Y * 1.8, t1 + Vec3::Y * 1.8, 0.08, rgba(mul(pal.steel, 0.8)));
    }
    g.part(Concrete).boxed(Vec3::new(w.x, 0.4, w.y), Vec3::new(3.0, 0.6, 1.2), yaw, rgba(mul(concrete, 0.9)));
    let ra = w + n * hd * 0.5 - d * 2.5;
    let rb = w + n * hd * 0.5 + d * 2.5;
    rail(g, ra, rb, 0.55, 0.06, mul(pal.steel, 0.8));
    for p in [ra, rb] {
        g.part(Matte).boxed(Vec3::new(p.x, 0.27, p.y), Vec3::new(0.06, 0.55, 0.06), 0.0, rgba(mul(pal.steel, 0.8)));
    }
}

pub(crate) fn playground(g: &mut Geometry, rng: &mut impl Rng, w: Vec2, r: f32, yaw: f32, tier: Tier, pal: &Palette) {
    let d = Vec2::from_angle(yaw);
    let n = d.perp();
    let bright = pick(rng, &pal.awning_colors);
    let bright2 = pick(rng, &pal.awning_colors);
    // Soft surface and a low fence with a gap on the path side.
    g.part(Matte).cylinder(w, r, r, 0.0, 0.06, 20, rgba(if tier == Tier::High { [0.55, 0.25, 0.2] } else { [0.72, 0.6, 0.42] }));
    for k in 0..18 {
        let a = k as f32 / 18.0 * TAU;
        let rel = (a - yaw).rem_euclid(TAU);
        if rel < 0.5 || rel > TAU - 0.5 {
            continue;
        }
        let p = w + Vec2::from_angle(a) * (r - 0.3);
        g.part(Wood).boxed(Vec3::new(p.x, 0.4, p.y), Vec3::new(0.1, 0.8, 0.1), a, rgba(pal.wood));
        let rel2 = (a + TAU / 18.0 - yaw).rem_euclid(TAU);
        if rel2 > 0.5 && rel2 < TAU - 0.5 {
            let q = w + Vec2::from_angle(a + TAU / 18.0) * (r - 0.3);
            rail(g, p, q, 0.7, 0.06, pal.wood);
        }
    }
    // Swings: an A-frame with two seats.
    let sc = w - d * (r * 0.45);
    let (sa, sb) = (sc - n * 1.8, sc + n * 1.8);
    for p in [sa, sb] {
        for side in [-0.7f32, 0.7] {
            let foot = p + d * side;
            g.part(Matte).beam(Vec3::new(foot.x, 0.0, foot.y), Vec3::new(p.x, 2.6, p.y), 0.09, rgba(bright));
        }
    }
    g.part(Matte).beam(Vec3::new(sa.x, 2.6, sa.y), Vec3::new(sb.x, 2.6, sb.y), 0.09, rgba(bright));
    for k in [-0.9f32, 0.9] {
        let p = sc + n * k;
        for side in [-0.25f32, 0.25] {
            let q = p + n * side;
            g.part(Matte).beam(Vec3::new(q.x, 2.55, q.y), Vec3::new(q.x, 0.55, q.y), 0.02, rgba([0.3, 0.3, 0.3]));
        }
        g.part(Matte).boxed(Vec3::new(p.x, 0.5, p.y), Vec3::new(0.3, 0.05, 0.5), yaw, rgba(DARK));
    }
    // Slide: a ladder up to a platform and a sloped chute down.
    let top = w + d * (r * 0.4) + n * (r * 0.25);
    let foot = top + d * 3.0;
    for side in [-0.4f32, 0.4] {
        let p = top + n * side;
        g.part(Matte).boxed(Vec3::new(p.x, 1.0, p.y), Vec3::new(0.08, 2.0, 0.08), yaw, rgba(bright2));
    }
    g.part(Panel).boxed(Vec3::new(top.x, 2.0, top.y), Vec3::new(1.0, 0.08, 1.0), yaw, rgba(bright2));
    g.part(Metal).slab(Vec3::new(top.x, 2.0, top.y), Vec3::new(foot.x, 0.3, foot.y), 0.8, 0.08, rgba([0.75, 0.76, 0.78]));
    for k in 0..4 {
        let p = top - d * 0.5;
        g.part(Matte).boxed(Vec3::new(p.x, 0.4 + k as f32 * 0.45, p.y), Vec3::new(0.05, 0.05, 0.7), yaw, rgba(bright2));
    }
    // Climbing frame, seesaw, spring riders, a sandpit.
    let cf = w + d * (r * 0.4) - n * (r * 0.3);
    for (dx, dz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let p = cf + d * dx + n * dz;
        g.part(Matte).boxed(Vec3::new(p.x, 1.1, p.y), Vec3::new(0.07, 2.2, 0.07), yaw, rgba(bright));
    }
    for y in [1.0f32, 2.2] {
        for s in [-1.0f32, 1.0] {
            rail(g, cf + d * s - n, cf + d * s + n, y, 0.06, bright);
            rail(g, cf - d + n * s, cf + d + n * s, y, 0.06, bright);
        }
    }
    let ss = w - n * (r * 0.55);
    g.part(Matte).boxed(Vec3::new(ss.x, 0.3, ss.y), Vec3::new(0.3, 0.6, 0.3), yaw, rgba(DARK));
    g.part(Wood).slab(Vec3::new(ss.x - d.x * 1.5, 0.2, ss.y - d.y * 1.5), Vec3::new(ss.x + d.x * 1.5, 0.95, ss.y + d.y * 1.5), 0.3, 0.06, rgba(bright2));
    for k in [-1.0f32, 1.0] {
        let p = w + n * (r * 0.55) + d * k * 1.2;
        g.part(Matte).cylinder(p, 0.12, 0.12, 0.0, 0.45, 6, rgba(mul(pal.steel, 0.7)));
        g.part(Matte).boxed(Vec3::new(p.x, 0.65, p.y), Vec3::new(0.8, 0.35, 0.35), yaw + k, rgba(pick(rng, &pal.awning_colors)));
    }
    if r > 5.0 {
        let sp = w + d * (r * 0.1) + n * (r * 0.55);
        g.part(Dirt).boxed(Vec3::new(sp.x, 0.08, sp.y), Vec3::new(2.4, 0.16, 2.4), yaw, rgba([0.8, 0.72, 0.52]));
    }
}

fn water(g: &mut Geometry, rng: &mut impl Rng, w: Vec2, r: f32, tier: Tier, pal: &Palette, lake: bool) {
    let n = if lake { 18 } else { 12 };
    let radii: Vec<f32> = (0..n).map(|_| r * rng.random_range(0.78..1.0)).collect();
    let rot = rng.random_range(0.0..TAU);
    let shape = |k: f32| -> Vec<Vec2> { (0..n).map(|i| w + Vec2::from_angle(rot + i as f32 / n as f32 * TAU) * (radii[i] * k)).collect() };
    let rim = shape(1.0);
    let water_poly = shape(0.93);
    if tier == Tier::Low {
        g.part(Dirt).ground_polygon(&rim, 0.06, rgba(mul(pal.dirt, 0.6)));
    } else {
        g.part(Stone).ground_polygon(&rim, 0.08, rgba(mul(pal.stone, 1.25)));
    }
    // [r19-photo] Lit water (a plain lit surface, darker than the glow),
    // not an unlit flat glow that read as cyan paint by day.
    g.part(Matte).ground_polygon(&water_poly, 0.1, rgba(mul(crate::color::mix(pal.water, [0.1, 0.22, 0.16], 0.45), if tier == Tier::High { 0.34 } else { 0.28 })));
    // Reeds and lily pads. [r19-photo] Reeds in leaning clumps of thin
    // stems of mixed height (three upright 1.2 m sticks read as posts
    // standing in the water).
    for i in 0..n {
        if rng.random_bool(0.45) {
            let p = w + Vec2::from_angle(rot + i as f32 / n as f32 * TAU) * (radii[i] * 0.88);
            for _ in 0..6 {
                let q = p + Vec2::new(rng.random_range(-0.45..0.45), rng.random_range(-0.45..0.45));
                // [sc-nature] Reed and bulrush stems 1-2.5 m (Typha
                // latifolia 1.5-3 m, Phragmites 1.5-4 m, sedges lower;
                // RHS / Kew). Were 0.6-1.4 m.
                let h = rng.random_range(1.0..2.5);
                let lean = Vec2::from_angle(rng.random_range(0.0..TAU)) * h * rng.random_range(0.05..0.25);
                let col = mul(if rng.random_bool(0.5) { pal.foliage_dry } else { pal.foliage }, rng.random_range(0.85..1.15));
                g.part(Foliage).beam(Vec3::new(q.x, 0.05, q.y), Vec3::new(q.x + lean.x, h, q.y + lean.y), 0.035, rgba(col));
            }
        }
    }
    for _ in 0..(if lake { 8 } else { 4 }) {
        let p = w + Vec2::from_angle(rng.random_range(0.0..TAU)) * (r * rng.random_range(0.2..0.7));
        g.part(Foliage).cylinder(p, 0.35, 0.35, 0.1, 0.13, 7, rgba(mul(pal.foliage, 0.9)));
    }
    if lake {
        // Jetty with a boat tied up, and an island with a tree.
        let a = rot + 0.3;
        let edge = w + Vec2::from_angle(a) * (r * 0.95);
        let end = w + Vec2::from_angle(a) * (r * 0.45);
        g.part(Wood).slab(Vec3::new(edge.x, 0.5, edge.y), Vec3::new(end.x, 0.5, end.y), 1.4, 0.12, rgba(pal.wood));
        for t in [0.2f32, 0.6, 1.0] {
            let p = edge.lerp(end, t);
            for s in [-0.6f32, 0.6] {
                let q = p + Vec2::from_angle(a).perp() * s;
                g.part(Wood).cylinder(q, 0.08, 0.08, 0.0, 0.7, 6, rgba(mul(pal.wood, 0.8)));
            }
        }
        let boat = end + Vec2::from_angle(a).perp() * 1.5;
        g.part(Wood).boxed(Vec3::new(boat.x, 0.25, boat.y), Vec3::new(1.1, 0.35, 3.0), a, rgba(mul(pick(rng, &pal.awning_colors), 0.9)));
        let island = w + Vec2::from_angle(a + PI) * (r * 0.45);
        g.part(Dirt).cylinder(island, 2.2, 2.2, 0.1, 0.28, 10, rgba(pal.dirt));
        // [sc-nature] [tree-size] A grown tree on the pond's island
        // (alder or willow by water, 8-12 m; RHS), 9 m with a crown up to
        // 6 m across, inside the pond. Was 6.8 m, crown 2.3 m.
        crate::trees::park_tree(g, pal, island, 9.0, 3.0f32.min(r * 0.55 - 0.3).max(1.2), pal.foliage);
    }
}

fn fountain(g: &mut Geometry, w: Vec2, r: f32, pal: &Palette) {
    let stone = mul(pal.stone, 1.4);
    // [r19-photo] A basin with a rim and water standing in it below the
    // rim (lit like the ground, not glowing), not a solid stone drum with a glowing
    // lid: by day the "water" glowed flat cyan.
    g.part(Stone).cylinder_capped(w, r, r, 0.0, 0.7, 20, false, false, rgba(stone));
    let ring = |rr: f32, y: f32| circle(w, rr, 20, 0.0).into_iter().map(|p| Vec3::new(p.x, y, p.y)).collect::<Vec<_>>();
    let (outer, inner, low) = (ring(r, 0.7), ring(r - 0.3, 0.7), ring(r - 0.3, 0.5));
    for k in 0..20 {
        let j = (k + 1) % 20;
        g.part(Stone).quad_facing([outer[k], outer[j], inner[j], inner[k]], Vec3::Y, rgba(mul(stone, 1.08)));
        let inward = Vec3::new(w.x, 0.6, w.y) - (inner[k] + inner[j]) * 0.5;
        g.part(Stone).quad_facing([low[k], low[j], inner[j], inner[k]], Vec3::new(inward.x, 0.0, inward.z), rgba(mul(stone, 0.8)));
    }
    g.part(Matte).ground_polygon(&circle(w, r - 0.3, 20, 0.0), 0.52, rgba(mul(crate::color::mix(pal.water, [0.1, 0.22, 0.16], 0.35), 0.32)));
    g.part(Stone).cylinder(w, r * 0.38, r * 0.32, 0.7, 1.7, 12, rgba(stone));
    g.part(Glow).cylinder(w, r * 0.3, r * 0.3, 1.7, 1.74, 12, rgba(mul(pal.water, 0.9)));
    g.part(Stone).cylinder(w, r * 0.16, r * 0.12, 1.7, 2.5, 10, rgba(stone));
    let jet = mul(pal.water, 1.5);
    g.part(Glow).boxed(Vec3::new(w.x, 3.2, w.y), Vec3::new(0.14, 1.6, 0.14), 0.0, rgba(jet));
    for k in 0..6 {
        let p = w + Vec2::from_angle(k as f32 / 6.0 * TAU) * (r * 0.6);
        g.part(Glow).boxed(Vec3::new(p.x, 1.3, p.y), Vec3::new(0.08, 1.2, 0.08), 0.0, rgba(jet));
    }
}

fn bandstand(g: &mut Geometry, park: &Park, w: Vec2, r: f32, yaw: f32, pal: &Palette) {
    let stone = mul(pal.stone, 1.3);
    g.part(Stone).cylinder(w, r, r, 0.0, 0.8, 8, rgba(stone));
    // Steps on the path side.
    let step = w + Vec2::from_angle(yaw) * (r + 0.4);
    if park.inside_world(step, 0.7) {
        g.part(Stone).boxed(Vec3::new(step.x, 0.2, step.y), Vec3::new(2.4, 0.4, 1.2), yaw, rgba(stone));
    }
    let mut cols: Vec<Vec3> = Vec::new();
    for k in 0..8 {
        let p = w + Vec2::from_angle(k as f32 / 8.0 * TAU + yaw + PI / 8.0) * (r * 0.85);
        g.part(Panel).cylinder(p, 0.14, 0.12, 0.8, 4.0, 8, rgba([0.9, 0.9, 0.86]));
        cols.push(Vec3::new(p.x, 4.0, p.y));
    }
    let wf = Frame::world();
    for k in 0..8 {
        let (a, b) = (cols[k], cols[(k + 1) % 8]);
        if k != 3 {
            g.part(Matte).beam(Vec3::new(a.x, 1.7, a.z), Vec3::new(b.x, 1.7, b.z), 0.05, rgba([0.2, 0.2, 0.22]));
        }
        string_lights(g, &wf, a - Vec3::Y * 0.3, b - Vec3::Y * 0.3, 6, mul(pal.window_warm, 1.2));
    }
    g.part(Metal).frustum(&MeshData::ngon(w, r * 1.08, 8, yaw + PI / 8.0, 4.0), &MeshData::ngon(w, 0.3, 8, yaw + PI / 8.0, 6.2), rgba(mul(pal.metal_paint(0), 0.9)));
    g.part(Glow).boxed(Vec3::new(w.x, 6.5, w.y), Vec3::new(0.3, 0.6, 0.3), 0.0, rgba(mul(pal.lamp, 0.9)));
}

fn carousel(g: &mut Geometry, rng: &mut impl Rng, w: Vec2, r: f32, pal: &Palette) {
    let a = pick(rng, &pal.awning_colors);
    let b = pick(rng, &pal.awning_colors);
    g.part(Wood).cylinder(w, r, r, 0.0, 0.5, 16, rgba(mul(pal.wood, 1.1)));
    g.part(Metal).cylinder(w, 0.45, 0.45, 0.5, 4.6, 10, rgba(pal.metal_paint(0)));
    // Striped canopy from alternating wedges.
    for k in 0..12 {
        let a0 = k as f32 / 12.0 * TAU;
        let a1 = (k + 1) as f32 / 12.0 * TAU;
        let bottom = [Vec3::new(w.x, 4.6, w.y), Vec3::new(w.x + a0.cos() * r * 1.1, 4.6, w.y + a0.sin() * r * 1.1), Vec3::new(w.x + a1.cos() * r * 1.1, 4.6, w.y + a1.sin() * r * 1.1)];
        let top = [Vec3::new(w.x, 6.6, w.y), Vec3::new(w.x + a0.cos() * 0.3, 6.6, w.y + a0.sin() * 0.3), Vec3::new(w.x + a1.cos() * 0.3, 6.6, w.y + a1.sin() * 0.3)];
        g.part(Tarp).frustum(&bottom, &top, rgba(if k % 2 == 0 { a } else { b }));
        let p = w + Vec2::from_angle(a0) * (r * 1.08);
        g.part(Glow).boxed(Vec3::new(p.x, 4.5, p.y), Vec3::new(0.2, 0.2, 0.2), 0.0, rgba(mul(pal.window_warm, 1.3)));
    }
    for k in 0..8 {
        let ang = k as f32 / 8.0 * TAU;
        let p = w + Vec2::from_angle(ang) * (r * 0.68);
        g.part(Metal).cylinder(p, 0.04, 0.04, 0.5, 4.6, 6, rgba([0.9, 0.85, 0.5]));
        let y = 1.4 + 0.4 * ((k % 2) as f32);
        g.part(Matte).boxed(Vec3::new(p.x, y, p.y), Vec3::new(1.3, 0.55, 0.4), ang + FRAC_PI_2, rgba(pick(rng, &pal.awning_colors)));
        let head = p + Vec2::from_angle(ang + FRAC_PI_2) * 0.75;
        g.part(Matte).boxed(Vec3::new(head.x, y + 0.45, head.y), Vec3::new(0.45, 0.4, 0.3), ang + FRAC_PI_2, rgba([0.9, 0.9, 0.88]));
    }
}

fn ferris_wheel(g: &mut Geometry, park: &Park, w: Vec2, r: f32, yaw: f32, pal: &Palette) {
    let rw = r * 0.85;
    let hub_y = rw + 2.5;
    let d = Vec2::from_angle(yaw);
    let n = d.perp();
    let steel = pal.metal_paint(1);
    g.part(Concrete).boxed(Vec3::new(w.x, 0.1, w.y), Vec3::new(rw * 1.2, 0.2, 6.0), yaw, rgba(mul(pal.concrete(0), 1.1)));
    let hub = Vec3::new(w.x, hub_y, w.y);
    let n3 = Vec3::new(n.x, 0.0, n.y);
    for side in [-1.0f32, 1.0] {
        for along in [-0.35f32, 0.35] {
            let foot = w + n * side * 2.4 + d * rw * along;
            g.part(Metal).beam(Vec3::new(foot.x, 0.0, foot.y), hub + n3 * side, 0.3, rgba(steel));
        }
    }
    g.part(Metal).tube(hub - n3 * 1.2, hub + n3 * 1.2, 0.3, 8, rgba(steel));
    let spokes = 16;
    let rim: Vec<Vec3> = (0..spokes)
        .map(|k| {
            let a = k as f32 / spokes as f32 * TAU;
            hub + Vec3::new(d.x * a.cos() * rw, a.sin() * rw, d.y * a.cos() * rw)
        })
        .collect();
    for k in 0..spokes {
        let (a, b) = (rim[k], rim[(k + 1) % spokes]);
        for side in [-0.6f32, 0.6] {
            let o = n3 * side;
            g.part(Metal).tube(a + o, b + o, 0.09, 6, rgba(steel));
            g.part(Metal).tube(hub + o, a + o, 0.06, 5, rgba(mul(steel, 0.9)));
        }
        // Gondola hanging from the rim.
        let gp = a - Vec3::Y * 0.9;
        g.part(Matte).boxed(gp, Vec3::new(1.3, 1.1, 1.0), yaw, rgba(pal.awning(k)));
        g.part(Glow).boxed(a, Vec3::new(0.22, 0.22, 0.22), 0.0, rgba(mul(pal.window_warm, 1.4)));
    }
    // Ticket booth, where the lot has room for it.
    let booth = w + n * 4.5 + d * rw * 0.5;
    if park.inside_world(booth, 1.4) {
        g.part(Panel).boxed(Vec3::new(booth.x, 1.2, booth.y), Vec3::new(2.0, 2.4, 1.6), yaw, rgba(mul(pal.panel(0), 0.9)));
        g.part(Glow).decal(Vec3::new(booth.x, 1.4, booth.y) - n3 * 0.81, Vec3::new(d.x, 0.0, d.y), Vec3::Y, 1.2, 0.6, -n3, rgba(mul(pal.window_warm, 0.8)));
    }
}

fn kiosk(g: &mut Geometry, rng: &mut impl Rng, park: &Park, w: Vec2, r: f32, yaw: f32, pal: &Palette) {
    let d = Vec2::from_angle(yaw);
    let n = d.perp();
    let k = w - d * (r * 0.35);
    g.part(Glass).boxed(Vec3::new(k.x, 1.4, k.y), Vec3::new(3.0, 2.8, 2.4), yaw, rgba(pick(rng, &pal.glass)));
    g.part(Glow).boxed(Vec3::new(k.x, 1.5, k.y), Vec3::new(2.4, 1.3, 1.9), yaw, rgba(mul(pal.window_warm, 0.6)));
    g.part(Panel).boxed(Vec3::new(k.x, 2.95, k.y), Vec3::new(3.4, 0.3, 2.8), yaw, rgba(mul(pal.steel, 0.9)));
    g.part(Matte).boxed(Vec3::new(k.x, 2.55, k.y) + Vec3::new(d.x, 0.0, d.y) * 1.52, Vec3::new(0.05, 0.5, 2.0), yaw, rgba(pick(rng, &pal.led_colors)));
    // Café tables with stools and a parasol each.
    for (i, (du, dv)) in [(0.5f32, -1.1f32), (0.5, 1.1), (0.95, 0.0)].iter().enumerate() {
        let t = w + d * (r * du) + n * (r * dv);
        if !park.inside_world(t, 1.3) {
            continue; // the parasol would hang over the fence
        }
        g.part(Metal).cylinder(t, 0.05, 0.05, 0.0, 0.75, 6, rgba(mul(pal.steel, 0.7)));
        g.part(Metal).cylinder(t, 0.5, 0.5, 0.75, 0.8, 10, rgba(mul(pal.steel, 0.8)));
        for s in 0..3 {
            let p = t + Vec2::from_angle(s as f32 / 3.0 * TAU + i as f32) * 0.8;
            g.part(Metal).cylinder(p, 0.18, 0.18, 0.42, 0.47, 8, rgba(mul(pal.steel, 0.75)));
            g.part(Metal).cylinder(p, 0.03, 0.03, 0.0, 0.42, 5, rgba(mul(pal.steel, 0.6)));
        }
        g.part(Metal).cylinder(t, 0.03, 0.03, 0.8, 2.4, 5, rgba(mul(pal.steel, 0.6)));
        g.part(Tarp).frustum(&MeshData::ngon(t, 1.2, 8, 0.0, 2.1), &MeshData::ngon(t, 0.05, 8, 0.0, 2.5), rgba(pick(rng, &pal.awning_colors)));
    }
}

fn flower_bed(g: &mut Geometry, rng: &mut impl Rng, w: Vec2, r: f32, pal: &Palette) {
    // [r19-polish] (PH6) A round bed (it showed as a twelve-sided drum) of
    // low planting with leafy clumps and small flower heads, not a flat
    // green disc strewn with 22 cm coloured cubes ("playground toys"). The
    // same draws as the cubes took (a clump where each cube stood), so the
    // rest of the park (its trees, benches) lands where it did.
    let n = 24;
    g.part(Stone).cylinder(w, r, r, 0.0, 0.35, n, rgba(mul(pal.stone, 1.3)));
    g.part(Dirt).cylinder(w, r - 0.2, r - 0.2, 0.35, 0.42, n, rgba(mul(pal.dirt, 0.8)));
    g.part(Foliage).cylinder(w, r - 0.35, r - 0.35, 0.42, 0.48, n, rgba(mul(pal.foliage, 0.8)));
    let colors: Vec<[f32; 3]> = pal.awning_colors.iter().chain(pal.led_colors.iter()).copied().collect();
    for _ in 0..(r * 6.0) as i32 {
        let p = w + Vec2::from_angle(rng.random_range(0.0..TAU)) * rng.random_range(0.0..r - 0.5);
        let a: f32 = rng.random_range(0.0..TAU);
        let col = mul(pick(rng, &colors), 1.1);
        // Size and shape from the angle the cube was turned by.
        let k = (a / TAU).fract();
        let (cr, ch) = (0.22 + 0.18 * k, 0.16 + 0.14 * (1.0 - k));
        let leaf = mul(pal.foliage, 0.78 + 0.25 * k);
        let ax = super::kit::Axis::vertical(&Frame::world(), p, 0.0);
        super::kit::revolve(g.part(Foliage), &ax, &super::kit::dome_profile(cr, 0.44, ch, 2), 6, None, rgba(leaf));
        let q = p + Vec2::from_angle(a) * cr * 0.35;
        let fr = 0.06 + 0.03 * k;
        g.part(Matte).cylinder(q, fr, fr * 1.25, 0.44 + ch * 0.85, 0.44 + ch * 0.85 + 0.05, 5, rgba(col));
    }
}

fn statue(g: &mut Geometry, w: Vec2, yaw: f32, pal: &Palette) {
    let stone = mul(pal.stone, 1.5);
    g.part(Stone).boxed(Vec3::new(w.x, 0.7, w.y), Vec3::new(1.6, 1.4, 1.6), yaw, rgba(stone));
    g.part(Stone).boxed(Vec3::new(w.x, 1.5, w.y), Vec3::new(1.2, 0.2, 1.2), yaw, rgba(mul(stone, 1.05)));
    let bronze = pal.bronze;
    g.part(Metal).frustum(&MeshData::ngon(w, 0.45, 8, yaw, 1.6), &MeshData::ngon(w, 0.3, 8, yaw, 3.3), rgba(bronze));
    g.part(Metal).cylinder(w, 0.22, 0.2, 3.3, 3.75, 8, rgba(bronze));
    let arm = w + Vec2::from_angle(yaw) * 0.5;
    g.part(Metal).beam(Vec3::new(w.x, 3.0, w.y), Vec3::new(arm.x, 3.4, arm.y), 0.16, rgba(bronze));
    let up = w - Vec2::from_angle(yaw) * 1.0;
    crate::props::uplight(g, up, mul(pal.lamp, 0.8));
}

fn dog_run(g: &mut Geometry, w: Vec2, r: f32, yaw: f32, pal: &Palette) {
    let corners = rect_world(w, r * 0.9, r * 0.6, yaw);
    g.part(Dirt).ground_polygon(&corners, 0.04, rgba(mul(pal.dirt, 1.05)));
    let dark = [0.12, 0.12, 0.13];
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let len = a.distance(b);
        let n = (len / 2.5).ceil().max(1.0) as i32;
        for k in 0..=n {
            let p = a.lerp(b, k as f32 / n as f32);
            g.part(Matte).boxed(Vec3::new(p.x, 0.6, p.y), Vec3::new(0.07, 1.2, 0.07), yaw, rgba(dark));
        }
        // A gate gap in the path-side fence.
        if i == 1 {
            rail(g, a, a.lerp(b, 0.4), 1.1, 0.04, dark);
            rail(g, a.lerp(b, 0.6), b, 1.1, 0.04, dark);
        } else {
            rail(g, a, b, 1.1, 0.04, dark);
        }
        rail(g, a, b, 0.5, 0.04, dark);
    }
    let d = Vec2::from_angle(yaw);
    let n = d.perp();
    for k in [-0.4f32, 0.4] {
        let p = w + d * (r * k);
        rail(g, p - n * 0.8, p + n * 0.8, 0.45, 0.05, mul(pal.wood, 1.1));
    }
    let tunnel = w + n * (r * 0.3);
    g.part(Matte).tube(Vec3::new(tunnel.x - d.x * 1.5, 0.45, tunnel.y - d.y * 1.5), Vec3::new(tunnel.x + d.x * 1.5, 0.45, tunnel.y + d.y * 1.5), 0.45, 10, rgba(mul(pal.awning(0), 0.9)));
    let bowl = w - n * (r * 0.4);
    g.part(Metal).cylinder(bowl, 0.25, 0.25, 0.0, 0.12, 8, rgba(mul(pal.steel, 0.9)));
}

// ── [r8-parks] a big park's own buildings and grounds ────────────────────────

/// The community centre: a low hall facing the path, its front lit, a
/// canopy over the door, plant on the roof. On cheap land it is bare
/// concrete with its shutters tagged; dearer, brick or panels and glass.
fn community_centre(g: &mut Geometry, rng: &mut impl Rng, park: &Park, w: Vec2, r: f32, yaw: f32, pal: &Palette) {
    let d = Vec2::from_angle(yaw);
    let n = d.perp();
    let (d3, n3) = (Vec3::new(d.x, 0.0, d.y), Vec3::new(n.x, 0.0, n.y));
    let (depth, width, h) = (r * 0.85, r * 1.25, 4.4);
    let wall = match park.tier {
        Tier::Low => mul(pick(rng, &pal.concrete), 0.85),
        Tier::Mid => pick(rng, &pal.brick),
        Tier::High => mul(pick(rng, &pal.panel), 1.05),
    };
    let surface = match park.tier {
        Tier::Low => Concrete,
        Tier::Mid => Brick,
        Tier::High => Panel,
    };
    g.part(surface).boxed(Vec3::new(w.x, h * 0.5, w.y), Vec3::new(depth, h, width), yaw, rgba(wall));
    // Parapet and roof.
    g.part(Concrete).boxed(Vec3::new(w.x, h + 0.25, w.y), Vec3::new(depth + 0.3, 0.5, width + 0.3), yaw, rgba(mul(wall, 0.75)));
    for k in [-0.25f32, 0.2] {
        let p = w + n * (width * k) - d * (depth * 0.15);
        g.part(Metal).boxed(Vec3::new(p.x, h + 0.9, p.y), Vec3::new(1.4, 0.9, 1.1), yaw, rgba(mul(pal.steel, 0.7)));
    }
    let front = w + d * (depth * 0.5 + 0.03);
    // A band of windows, lit warm; on cheap land half of it shuttered.
    let band = if park.tier == Tier::Low { mul(pal.window_warm, 0.35) } else { mul(pal.window_warm, 0.75) };
    for s in [-1.0f32, 1.0] {
        let c = front + n * (width * 0.27 * s);
        g.part(Glow).decal(Vec3::new(c.x, 2.4, c.y), n3, Vec3::Y, width * 0.36, 1.2, d3, rgba(band));
        if park.tier == Tier::Low {
            g.part(Metal).decal(Vec3::new(c.x, 2.15, c.y) + d3 * 0.02, n3, Vec3::Y, width * 0.36, 0.7, d3, rgba(mul(pal.steel, 0.55)));
            let tag = pick(rng, &pal.led_colors);
            g.part(Matte).decal(Vec3::new(c.x, 1.0, c.y) + d3 * 0.02, n3, Vec3::Y, width * 0.25, 0.8, d3, rgba(mul(tag, 0.8)));
        }
    }
    // The door, a canopy over it and the centre's sign.
    g.part(Glow).decal(Vec3::new(front.x, 1.15, front.y), n3, Vec3::Y, 1.8, 2.3, d3, rgba(mul(pal.window_warm, 0.9)));
    let canopy = front + d * 1.0;
    g.part(Metal).boxed(Vec3::new(canopy.x, 2.75, canopy.y), Vec3::new(2.0, 0.15, 3.2), yaw, rgba(mul(pal.steel, 0.8)));
    for s in [-1.0f32, 1.0] {
        let p = canopy + d * 0.8 + n * (1.4 * s);
        g.part(Metal).cylinder(p, 0.06, 0.06, 0.0, 2.7, 6, rgba(mul(pal.steel, 0.6)));
    }
    let sign = front + d * 0.08;
    g.part(Glow).decal(Vec3::new(sign.x, 3.55, sign.y), n3, Vec3::Y, width * 0.5, 0.55, d3, rgba(mul(pick(rng, &pal.led_colors), 1.1)));
    // A noticeboard and a bike rack out front.
    let board = front + d * 2.6 + n * (width * 0.35);
    if park.room(board) > 0.8 {
        g.part(Wood).boxed(Vec3::new(board.x, 1.2, board.y), Vec3::new(0.12, 1.0, 1.6), yaw, rgba(mul(pal.wood, 0.8)));
        g.part(Matte).cylinder(board, 0.05, 0.05, 0.0, 0.8, 5, rgba(CHARCOAL));
    }
    for k in 0..4 {
        let p = front + d * 2.2 - n * (width * 0.2 + k as f32 * 0.7);
        g.part(Metal).beam(Vec3::new(p.x - d.x * 0.4, 0.45, p.y - d.y * 0.4), Vec3::new(p.x + d.x * 0.4, 0.45, p.y + d.y * 0.4), 0.05, rgba(mul(pal.steel, 0.8)));
    }
}

/// A café: a glass pavilion under a flat roof with a striped awning to
/// the path, tables and parasols out front.
fn cafe(g: &mut Geometry, rng: &mut impl Rng, park: &Park, w: Vec2, r: f32, yaw: f32, pal: &Palette) {
    let d = Vec2::from_angle(yaw);
    let n = d.perp();
    let (d3, n3) = (Vec3::new(d.x, 0.0, d.y), Vec3::new(n.x, 0.0, n.y));
    let k = w - d * (r * 0.3);
    let (depth, width) = (r * 0.7, r * 1.0);
    g.part(Glass).boxed(Vec3::new(k.x, 1.5, k.y), Vec3::new(depth, 3.0, width), yaw, rgba(pick(rng, &pal.glass)));
    g.part(Glow).boxed(Vec3::new(k.x, 1.5, k.y), Vec3::new(depth - 0.3, 2.4, width - 0.3), yaw, rgba(mul(pal.window_warm, 0.7)));
    g.part(Panel).boxed(Vec3::new(k.x, 3.15, k.y), Vec3::new(depth + 0.8, 0.3, width + 0.6), yaw, rgba(mul(pick(rng, &pal.panel), 0.8)));
    // The awning over the front.
    let aw = k + d * (depth * 0.5 + 0.7);
    let stripe = pick(rng, &pal.awning_colors);
    g.part(Tarp).boxed(Vec3::new(aw.x, 2.6, aw.y), Vec3::new(1.4, 0.08, width), yaw, rgba(stripe));
    g.part(Tarp).decal(Vec3::new(aw.x, 2.45, aw.y) + d3 * 0.7, n3, Vec3::Y, width, 0.3, d3, rgba(mul(stripe, 0.8)));
    // Its name lit along the roof edge.
    let front = k + d * (depth * 0.5 + 0.42);
    g.part(Glow).decal(Vec3::new(front.x, 3.15, front.y), n3, Vec3::Y, width * 0.6, 0.22, d3, rgba(mul(pick(rng, &pal.led_colors), 1.2)));
    // Tables out on the path side.
    for (du, dv) in [(0.45f32, -0.45f32), (0.45, 0.45), (0.85, 0.0), (0.85, -0.7), (0.85, 0.7)] {
        let t = w + d * (r * du) + n * (r * dv);
        if park.room(t) < 1.4 || !park.clear_of_benches(t, 1.2) {
            continue;
        }
        g.part(Metal).cylinder(t, 0.05, 0.05, 0.0, 0.75, 6, rgba(mul(pal.steel, 0.7)));
        g.part(Metal).cylinder(t, 0.45, 0.45, 0.75, 0.8, 10, rgba(mul(pal.steel, 0.85)));
        for s in 0..2 {
            let p = t + n * (if s == 0 { 0.7 } else { -0.7 });
            g.part(Wood).boxed(Vec3::new(p.x, 0.45, p.y), Vec3::new(0.4, 0.06, 0.4), yaw, rgba(pal.wood));
        }
        g.part(Metal).cylinder(t, 0.03, 0.03, 0.8, 2.3, 5, rgba(mul(pal.steel, 0.6)));
        g.part(Tarp).frustum(&MeshData::ngon(t, 1.1, 8, 0.0, 2.0), &MeshData::ngon(t, 0.05, 8, 0.0, 2.4), rgba(stripe));
    }
}

/// A public toilet block: a squat tiled box with two doors and a light
/// over them (tagged and grimy on cheap land).
fn toilets(g: &mut Geometry, park: &Park, w: Vec2, r: f32, yaw: f32, pal: &Palette) {
    let d = Vec2::from_angle(yaw);
    let n = d.perp();
    let (d3, n3) = (Vec3::new(d.x, 0.0, d.y), Vec3::new(n.x, 0.0, n.y));
    let (depth, width) = ((r * 0.9).min(2.4), (r * 1.3).min(3.4));
    let wall = if park.tier == Tier::Low { mul(pal.concrete(1), 0.7) } else { mul(pal.stone, 1.25) };
    g.part(Concrete).boxed(Vec3::new(w.x, 1.35, w.y), Vec3::new(depth, 2.7, width), yaw, rgba(wall));
    g.part(Concrete).boxed(Vec3::new(w.x, 2.8, w.y), Vec3::new(depth + 0.5, 0.2, width + 0.5), yaw, rgba(mul(wall, 0.8)));
    let front = w + d * (depth * 0.5 + 0.02);
    for (s, sign) in [(-1.0f32, [0.25, 0.45, 1.0]), (1.0, [1.0, 0.3, 0.35])] {
        let c = front + n * (width * 0.25 * s);
        g.part(Metal).decal(Vec3::new(c.x, 1.0, c.y), n3, Vec3::Y, 0.8, 2.0, d3, rgba(mul(pal.steel, 0.45)));
        g.part(Glow).decal(Vec3::new(c.x, 2.25, c.y) + d3 * 0.01, n3, Vec3::Y, 0.3, 0.3, d3, rgba(sign));
    }
    g.part(Glow).boxed(Vec3::new(front.x + d.x * 0.15, 2.5, front.y + d.y * 0.15), Vec3::new(0.2, 0.1, 0.6), yaw, rgba(mul(pal.lamp, 0.9)));
    if park.tier == Tier::Low {
        g.part(Matte).decal(Vec3::new(w.x, 1.0, w.y) - d3 * (depth * 0.5 + 0.02), n3, Vec3::Y, width * 0.7, 1.0, -d3, rgba([0.9, 0.2, 0.6]));
    }
}

/// A sports pitch: turf (dirt on cheap land) with its lines, goals at
/// both ends behind ball-stop fences, floodlights on dearer land.
fn sports_pitch(g: &mut Geometry, rng: &mut impl Rng, park: &Park, w: Vec2, r: f32, yaw: f32, pal: &Palette) {
    // The long way across the path, so the pitch lies along it.
    let yaw = yaw + FRAC_PI_2;
    let (hw, hd) = (r * 0.84, r * 0.52);
    let d = Vec2::from_angle(yaw);
    let n = d.perp();
    let (d3, n3) = (Vec3::new(d.x, 0.0, d.y), Vec3::new(n.x, 0.0, n.y));
    let low = park.tier == Tier::Low;
    let turf = if low { mul(pal.dirt, 1.0) } else { mul(pal.foliage, 1.25) };
    g.part(if low { Dirt } else { Lawn }).ground_polygon(&rect_world(w, hw + 1.0, hd + 1.0, yaw), 0.047, rgba(mul(turf, 0.92)));
    // Mown stripes.
    if !low {
        let stripes = 8;
        for k in 0..stripes {
            if k % 2 == 0 {
                continue;
            }
            let c = w + d * (-hw + (k as f32 + 0.5) * (2.0 * hw / stripes as f32));
            g.part(Lawn).decal(Vec3::new(c.x, 0.052, c.y), n3, d3, hd * 2.0, 2.0 * hw / stripes as f32, Vec3::Y, rgba(mul(turf, 1.08)));
        }
    }
    let line = if low { mul(pal.chalk, 0.6) } else { pal.chalk };
    let paint = |g: &mut Geometry, c: Vec2, along: Vec3, across: Vec3, len: f32| {
        g.part(Matte).decal(Vec3::new(c.x, 0.058, c.y), along, across, len, 0.1, Vec3::Y, rgba(line));
    };
    for s in [-1.0f32, 1.0] {
        paint(g, w + n * hd * s, d3, n3, hw * 2.0);
        paint(g, w + d * hw * s, n3, d3, hd * 2.0);
        // The box in front of each goal.
        let bx = w + d * (hw - 2.5) * s;
        paint(g, bx, n3, d3, hd * 0.9);
    }
    paint(g, w, n3, d3, hd * 2.0);
    g.part(Matte).cylinder(w, hd * 0.3, hd * 0.3, 0.055, 0.06, 18, rgba(mul(line, 0.5)));
    // Goals and the fences behind them.
    let post = [0.92, 0.92, 0.92];
    let dark = [0.1, 0.1, 0.11];
    for s in [-1.0f32, 1.0] {
        let gl = w + d * hw * s;
        let half = (hd * 0.35).min(2.5);
        for k in [-1.0f32, 1.0] {
            let p = gl + n * half * k;
            g.part(Metal).cylinder(p, 0.06, 0.06, 0.0, 2.0, 6, rgba(post));
        }
        g.part(Metal).beam(Vec3::new(gl.x - n.x * half, 2.0, gl.y - n.y * half), Vec3::new(gl.x + n.x * half, 2.0, gl.y + n.y * half), 0.08, rgba(post));
        // A ragged net on cheap land, a taut one dearer.
        let back = gl + d * s * 1.0;
        g.part(Tarp).frustum(
            &[Vec3::new(gl.x - n.x * half, 2.0, gl.y - n.y * half), Vec3::new(gl.x + n.x * half, 2.0, gl.y + n.y * half)],
            &[Vec3::new(back.x + n.x * half, 0.0, back.y + n.y * half), Vec3::new(back.x - n.x * half, 0.0, back.y - n.y * half)],
            rgba(if low { [0.35, 0.33, 0.3] } else { [0.85, 0.85, 0.85] }),
        );
        let fb = w + d * (hw + 0.9) * s;
        let (a, b) = (fb - n * (hd + 0.6), fb + n * (hd + 0.6));
        let posts = ((2.0 * hd + 1.2) / 2.5).ceil() as i32;
        for k in 0..=posts {
            let p = a.lerp(b, k as f32 / posts as f32);
            g.part(Matte).cylinder(p, 0.05, 0.05, 0.0, 4.0, 5, rgba(dark));
        }
        for y in [1.0f32, 2.5, 3.95] {
            rail(g, a, b, y, 0.04, dark);
        }
    }
    if !low {
        for (sx, sy) in [(-1.0f32, -1.0f32), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            let p = w + d * (hw * 0.6 * sx) + n * ((hd + 1.4) * sy);
            if park.room(p) < 0.6 || park.covered(p, 1.0) {
                continue;
            }
            g.part(Metal).cylinder(p, 0.12, 0.09, 0.0, 9.0, 6, rgba(mul(pal.steel, 0.6)));
            let head = p - n * (0.5 * sy);
            g.part(Metal).boxed(Vec3::new(head.x, 9.1, head.y), Vec3::new(1.4, 0.5, 0.3), yaw, rgba(mul(pal.steel, 0.5)));
            g.part(Glow).decal(Vec3::new(head.x, 9.0, head.y) - n3 * (0.16 * sy), d3, Vec3::Y, 1.2, 0.35, -n3 * sy, rgba(mul(pal.lamp, 1.1)));
        }
    } else {
        // Jumpers for goalposts: a couple of bags dumped by the line.
        for _ in 0..2 {
            let p = w + n * (hd + 0.6) + d * rng.random_range(-hw * 0.6..hw * 0.6);
            g.part(Tarp).boxed(Vec3::new(p.x, 0.15, p.y), Vec3::new(0.5, 0.3, 0.35), rng.random_range(0.0..TAU), rgba(pick(rng, &pal.tarp_colors)));
        }
    }
}

/// Allotments: a fenced patch of plots in rows of crops, a shed, a water
/// butt and a compost bin.
fn allotments(g: &mut Geometry, rng: &mut impl Rng, w: Vec2, r: f32, yaw: f32, pal: &Palette) {
    let (hw, hd) = (r * 0.8, r * 0.55);
    let d = Vec2::from_angle(yaw);
    let n = d.perp();
    let corners = rect_world(w, hw, hd, yaw);
    g.part(Dirt).ground_polygon(&corners, 0.045, rgba(mul(pal.dirt, 0.85)));
    // Plots: three across, two deep, a path between.
    let crops = [mul(pal.foliage, 1.2), mul(pal.foliage, 0.8), [0.55, 0.62, 0.2], [0.75, 0.3, 0.25], mul(pal.foliage_dry, 1.1)];
    for i in 0..3 {
        for j in 0..2 {
            let cu = -hw + (i as f32 + 0.5) * (2.0 * hw / 3.0);
            let cv = if j == 0 { -hd * 0.5 } else { hd * 0.5 };
            let c = w + d * cu + n * cv;
            let (pw, pd) = (hw / 3.0 - 0.6, hd * 0.5 - 0.6);
            if pw < 0.5 || pd < 0.5 {
                continue;
            }
            g.part(Dirt).ground_polygon(&rect_world(c, pw, pd, yaw), 0.06, rgba(mul(pal.dirt, 0.6)));
            let crop = crops[rng.random_range(0..crops.len())];
            let rows = ((pd * 2.0) / 0.8).floor().max(1.0) as i32;
            for k in 0..rows {
                let rv = -pd + (k as f32 + 0.5) * (2.0 * pd / rows as f32);
                let p = c + n * rv;
                g.part(Foliage).boxed(Vec3::new(p.x, 0.2, p.y), Vec3::new(pw * 1.8, rng.random_range(0.15..0.45), 0.35), yaw, rgba(mul(crop, rng.random_range(0.85..1.1))));
            }
            // Canes for the beans in some.
            if rng.random_bool(0.35) {
                for k in 0..4 {
                    let p = c + d * (-pw * 0.8 + k as f32 * pw * 0.5);
                    g.part(Wood).cylinder(p, 0.03, 0.02, 0.0, 1.8, 4, rgba(mul(pal.wood, 0.9)));
                }
            }
        }
    }
    // A shed in the corner, a water butt and the compost.
    let shed = w + d * (hw - 1.3) - n * (hd - 1.1);
    g.part(Wood).boxed(Vec3::new(shed.x, 1.1, shed.y), Vec3::new(2.0, 2.2, 1.6), yaw, rgba(mul(pal.wood, 0.7)));
    g.part(Metal).boxed(Vec3::new(shed.x, 2.3, shed.y), Vec3::new(2.4, 0.12, 2.0), yaw + 0.04, rgba(mul(pal.rust, 0.8)));
    let butt = shed + n * 1.4;
    g.part(Matte).cylinder(butt, 0.4, 0.4, 0.0, 1.0, 10, rgba([0.15, 0.3, 0.5]));
    let compost = w - d * (hw - 1.0) + n * (hd - 1.0);
    g.part(Wood).boxed(Vec3::new(compost.x, 0.45, compost.y), Vec3::new(1.2, 0.9, 1.2), yaw, rgba(mul(pal.plywood, 0.75)));
    // A low post-and-wire fence, a gap to the path.
    let dark = [0.2, 0.18, 0.15];
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let len = a.distance(b);
        let k = (len / 2.5).ceil().max(1.0) as i32;
        for s in 0..=k {
            let p = a.lerp(b, s as f32 / k as f32);
            g.part(Wood).cylinder(p, 0.05, 0.05, 0.0, 1.1, 4, rgba(mul(pal.wood, 0.6)));
        }
        if i == 0 {
            rail(g, a, a.lerp(b, 0.42), 1.0, 0.03, dark);
            rail(g, a.lerp(b, 0.58), b, 1.0, 0.03, dark);
        } else {
            rail(g, a, b, 1.0, 0.03, dark);
        }
    }
}

/// The car park: asphalt, its bays painted with a wheel stop each, a kerb
/// round the back and sides, lamps, and a lit P by the way in. The cars
/// parked in it are the city's own (drawn by the renderer at their bays).
fn car_park(g: &mut Geometry, park: &Park, y: &ParkCarPark, pal: &Palette) {
    let o = y.outline;
    let worn = if park.tier == Tier::Low { 0.85 } else { 1.0 };
    g.part(Asphalt).ground_polygon(&o, 0.055, rgba(mul(pal.asphalt, 1.25 * worn)));
    let line = mul(pal.lane_marker, 0.7 * worn);
    let (bw, bd) = (nd_sim::parking_layout::BAY_W, nd_sim::parking_layout::BAY_D);
    for (p, h) in &y.spaces {
        let f = Vec2::from_angle(*h);
        let s = f.perp();
        let (f3, s3) = (Vec3::new(f.x, 0.0, f.y), Vec3::new(s.x, 0.0, s.y));
        for k in [-0.5f32, 0.5] {
            let c = *p + s * (bw * k);
            g.part(Matte).decal(Vec3::new(c.x, 0.068, c.y), f3, s3, bd * 0.92, 0.1, Vec3::Y, rgba(line));
        }
        let stop = *p + f * (bd * 0.5 - 0.5);
        g.part(Concrete).boxed(Vec3::new(stop.x, 0.1, stop.y), Vec3::new(0.2, 0.14, 1.6), *h, rgba(mul(pal.concrete(0), 1.1)));
    }
    // A kerb round the back and sides (the street side is open).
    for i in 1..4 {
        let (a, b) = (o[i], o[(i + 1) % 4]);
        let len = a.distance(b);
        let dir = (b - a).normalize_or_zero();
        // [r19-flagsR] In pieces of 6 m at most, each lifted onto the
        // ground at its own ends, so the kerb follows a sloping lot.
        let n = (len / 6.0).ceil().max(1.0) as usize;
        for k in 0..n {
            let m = a + (b - a) * ((k as f32 + 0.5) / n as f32);
            g.part(Concrete).boxed(Vec3::new(m.x, 0.12, m.y), Vec3::new(len / n as f32, 0.24, 0.3), dir.to_angle(), rgba(mul(pal.curb, 1.0)));
        }
    }
    // Lamps at the back corners and the middle of the back.
    let inward = (o[3] - o[0]).normalize_or_zero();
    let along = (o[1] - o[0]).normalize_or_zero();
    for p in [o[3] + along * 0.8 - inward * 0.6, o[2] - along * 0.8 - inward * 0.6, (o[2] + o[3]) * 0.5 - inward * 0.6] {
        lamp_post_world(g, p, 6.0, pal.street_lamp);
    }
    // The P sign by the way in.
    let sp = y.entry + inward * 1.6 + along * 3.6;
    g.part(Metal).cylinder(sp, 0.07, 0.07, 0.0, 3.4, 6, rgba(pal.steel));
    g.part(Glow).boxed(Vec3::new(sp.x, 3.6, sp.y), Vec3::new(0.12, 1.0, 1.0), along.to_angle(), rgba(pal.parking_sign));
    // An arrow painted at the way in.
    let ar = y.entry + inward * 3.0;
    let (i3, a3) = (Vec3::new(inward.x, 0.0, inward.y), Vec3::new(along.x, 0.0, along.y));
    g.part(Matte).decal(Vec3::new(ar.x, 0.068, ar.y), i3, a3, 1.8, 0.25, Vec3::Y, rgba(line));
}

// ── [r41-civic] the grain of a park in use ──────────────────────────────────

/// A hashed 0..1 for this park lot, a world point and `salt`.
fn hp(c: &Ctx, w: Vec2, salt: u64) -> f32 {
    let k = ((w.x * 8.0).round() as i64 as u64) ^ ((w.y * 8.0).round() as i64 as u64).rotate_left(29);
    nd_sim::hash::mix01(c.seed ^ salt, k)
}

/// The world heading of a world direction (as `boxed` turns things).
fn heading(d: Vec2) -> f32 {
    d.y.atan2(d.x)
}

/// What a park in use shows close up, on top of its plan (all hashed from
/// the lot's seed and the spot, so the same park draws the same):
/// the joints of paved walks, the trodden middle and puddles of dirt ones;
/// grass worn bare in front of benches; litter by the bins; a map board
/// and a rules plate at the street gates, a drinking fountain by the main
/// walk, picnic tables on the open lawn, a border of shrubs at the gate;
/// and each feature's own: fences, worn goalmouths and corner flags,
/// benches for the parents, a life ring by the water, a menu board at the
/// kiosk, the dog bin at the dog run. Street grain is near detail; the
/// court fences and dugouts read from a few blocks (mid).
fn grain(g: &mut Geometry, c: &Ctx, park: &Park) {
    let pal = c.palette;
    let (layout, tier) = (park.layout, park.tier);
    let mut clear = super::civic_kit::Clearance::of(g);
    let walk = Walk::of(park);
    let paved = tier != Tier::Low;
    // Walks: slab joints across flagged ones, patches and sealed cracks on
    // asphalt, a relaid patch of pavers, a raked middle on gravel, a
    // trodden middle and puddles on earth ones.
    g.lod(crate::surface::Lod::Near, |g| {
        for path in &layout.paths {
            let y = 0.066;
            for seg in path.windows(2) {
                let (a, b) = (seg[0], seg[1]);
                let len = a.distance(b);
                if len < 0.5 {
                    continue;
                }
                let d = (b - a) / len;
                let n = d.perp();
                let (d3, n3) = (Vec3::new(d.x, 0.0, d.y), Vec3::new(n.x, 0.0, n.y));
                if walk == Walk::Asphalt || walk == Walk::Pavers || walk == Walk::Gravel {
                    let m = a.lerp(b, 0.5);
                    let k = hp(c, m, 0x5A0);
                    let col = match walk {
                        Walk::Asphalt => mul(pal.asphalt, 0.75),
                        Walk::Pavers => mul(pal.paving, 0.85),
                        _ => mul(pal.gravel, 0.8),
                    };
                    if walk == Walk::Gravel {
                        // Feet wear a darker, packed line down the middle.
                        g.part(Matte).decal(Vec3::new(m.x, y + 0.002, m.y), d3, n3, len * 0.9, park.path_width * 0.35, Vec3::Y, rgba(col));
                    } else if k < 0.6 && len > 3.0 {
                        // A patch of newer asphalt, relaid pavers.
                        let q = a + d * (len * (0.2 + 0.6 * hp(c, m, 0x5A1)));
                        g.part(Matte).decal(Vec3::new(q.x, y + 0.002, q.y), d3, n3, 1.0 + 1.5 * hp(c, m, 0x5A2), park.path_width * (0.5 + 0.4 * hp(c, m, 0x5A3)), Vec3::Y, rgba(col));
                    }
                    if walk == Walk::Asphalt && k > 0.3 {
                        // A sealed crack across.
                        let q = a + d * (len * hp(c, m, 0x5A4));
                        g.part(Matte).decal(Vec3::new(q.x, y + 0.004, q.y), n3, d3, park.path_width * 0.8, 0.03, Vec3::Y, rgba([0.05, 0.05, 0.05]));
                    }
                } else if paved {
                    let step = if tier == Tier::High { 0.9 } else { 1.2 };
                    let mut t = step * 0.5;
                    while t < len {
                        let p = a + d * t;
                        if park.inside_world(p, 0.2) && park.yard.is_none_or(|yd| yd.distance(p) > 0.6) {
                            g.part(Matte).decal(Vec3::new(p.x, y + 0.002, p.y), n3, d3, park.path_width * 0.96, 0.02, Vec3::Y, rgba(mul(pal.paving, 0.55)));
                        }
                        t += step;
                    }
                    // A long joint down the middle of a wide walk.
                    if park.path_width > 2.2 {
                        let m = a.lerp(b, 0.5);
                        g.part(Matte).decal(Vec3::new(m.x, y + 0.002, m.y), d3, n3, len, 0.02, Vec3::Y, rgba(mul(pal.paving, 0.6)));
                    }
                } else {
                    let m = a.lerp(b, 0.5);
                    g.part(Dirt).decal(Vec3::new(m.x, 0.054, m.y), d3, n3, len, park.path_width * 0.45, Vec3::Y, rgba(mul(pal.dirt, 0.58)));
                    if hp(c, m, 0x501) < 0.45 {
                        let q = m + n * (hp(c, m, 0x502) - 0.5) * park.path_width * 0.5;
                        let water = mul(crate::color::mix(pal.water, [0.12, 0.11, 0.1], 0.6), 0.35);
                        g.part(Matte).decal(Vec3::new(q.x, 0.057, q.y), d3, n3, 0.8 + 1.2 * hp(c, m, 0x503), 0.5 + 0.5 * hp(c, m, 0x504), Vec3::Y, rgba(water));
                    }
                }
            }
        }
        // Grass worn bare where feet rest in front of the benches.
        if tier != Tier::High {
            for (w, facing) in &layout.benches {
                let f = Vec2::from_angle(*facing);
                let p = *w + f * 0.7;
                if park.path_distance(p) < park.path_width * 0.5 + 0.4 {
                    continue;
                }
                g.part(Dirt).decal(Vec3::new(p.x, 0.036, p.y), Vec3::new(-f.y, 0.0, f.x), Vec3::new(f.x, 0.0, f.y), 1.9, 0.8, Vec3::Y, rgba(mul(pal.dirt, 0.85)));
            }
        }
    });
    // Litter by the benches: a little in a kept park, more where it is
    // let go.
    let mess = match tier {
        Tier::Low => 5,
        Tier::Mid => 2,
        Tier::High => 0,
    };
    if mess > 0 {
        for (i, (w, facing)) in layout.benches.iter().enumerate() {
            if hp(c, *w, 0x510) < 0.6 {
                let p = *w + Vec2::from_angle(*facing) * 0.9;
                crate::props::litter(g, p, 1.3, mess + (i % 2), c.seed ^ 0x511 ^ i as u64);
            }
        }
    }
    // At each street gate: a map board and a rules plate (kept parks), a
    // border of shrubs either side of the way in (pricier parks).
    for (i, e) in layout.entrances.iter().enumerate() {
        let on_street = park.open_edges.iter().any(|(a, b)| e.distance(project(*e, *a, *b)) < 2.5);
        if !on_street || tier == Tier::Low {
            continue;
        }
        let Some(dir) = layout.paths.iter().filter_map(|p| {
            let (s, t) = (p.first()?, p.last()?);
            if s.distance(*e) < 3.0 { p.get(1).map(|q| (*q - *s).normalize_or_zero()) } else if t.distance(*e) < 3.0 { p.get(p.len().wrapping_sub(2)).map(|q| (*q - *t).normalize_or_zero()) } else { None }
        }).next() else { continue };
        let side = dir.perp();
        let bp = *e + dir * 3.2 + side * (park.path_width * 0.5 + 1.4);
        if park.inside_world(bp, 1.0) && clear.free(bp, 0.9) {
            crate::props::info_board(g, bp, heading(dir.perp()), [0.1, 0.16, 0.12], true, c.seed ^ i as u64);
            clear.take(bp, 0.9);
        }
        let sp = *e + dir * 2.2 - side * (park.path_width * 0.5 + 0.6);
        if park.inside_world(sp, 0.5) && clear.free(sp, 0.4) {
            crate::props::sign_post(g, sp, heading(side), 2.0, 0.5, 0.65, [0.88, 0.88, 0.84], [0.1, 0.16, 0.12]);
            clear.take(sp, 0.4);
        }
        if tier == Tier::High {
            g.lod(crate::surface::Lod::Mid, |g| {
                for sd in [-1.0f32, 1.0] {
                    for k in 0..4 {
                        let p = *e + dir * (4.5 + k as f32 * 1.1) + side * sd * (park.path_width * 0.5 + 0.7);
                        if park.inside_world(p, 0.6) && clear.free(p, 0.5) && park.clear_of_features(p, 0.5) {
                            let h = 0.5 + 0.3 * hp(c, p, 0x520);
                            g.part(Foliage).boxed(Vec3::new(p.x, h * 0.5, p.y), Vec3::new(1.0, h, 0.9), heading(dir), rgba(mul(pal.foliage, 0.62 + 0.15 * hp(c, p, 0x521))));
                        }
                    }
                }
            });
        }
    }
    // A drinking fountain on the main walk, picnic tables on the open lawn.
    if tier != Tier::Low {
        if let Some(path) = layout.paths.iter().max_by(|a, b| path_len(a).total_cmp(&path_len(b))) {
            if let Some(seg) = path.windows(2).nth(path.len().saturating_sub(1) / 2) {
                let d = (seg[1] - seg[0]).normalize_or_zero();
                let p = seg[0].lerp(seg[1], 0.5) + d.perp() * (park.path_width * 0.5 + 0.6);
                if park.inside_world(p, 0.6) && clear.free(p, 0.5) && park.clear_of_benches(p, 1.0) {
                    crate::props::drinking_fountain(g, p, heading(-d.perp()), mul(pal.steel, 0.55));
                    clear.take(p, 0.5);
                }
            }
        }
    }
    if tier == Tier::Mid {
        let area = nd_sim::zoning::polygon_area(&park.lot).abs();
        let want = (area / 900.0) as usize;
        let mut put = 0;
        'paths: for path in &layout.paths {
            for seg in path.windows(2) {
                if put >= want {
                    break 'paths;
                }
                let d = (seg[1] - seg[0]).normalize_or_zero();
                for side in [1.0f32, -1.0] {
                    let p = seg[0].lerp(seg[1], 0.35 + 0.3 * hp(c, seg[0], 0x530)) + d.perp() * side * (park.path_width * 0.5 + 4.0);
                    if put < want && hp(c, p, 0x531) < 0.6 && park.inside_world(p, 2.0) && park.clear_of_features(p, 2.0) && park.clear_of_benches(p, 2.0) && park.path_distance(p) > park.path_width * 0.5 + 1.6 && !park.covered(p, 1.0) && clear.free(p, 1.4) {
                        crate::props::picnic_table(g, p, heading(d), mul(pal.wood, 0.85), CHARCOAL);
                        clear.take(p, 1.4);
                        // A bin beside it.
                        let b = p + d * 1.8;
                        if park.inside_world(b, 0.5) && clear.free(b, 0.35) {
                            bin_world(g, b, mul(pal.steel, 0.5));
                            clear.take(b, 0.35);
                        }
                        put += 1;
                    }
                }
            }
        }
    }
    for slot in &layout.features {
        if slot.kind.tall() && park.covered(slot.pos, slot.radius) {
            continue;
        }
        feature_grain(g, c, park, slot, &mut clear);
    }
}

/// Put a thing down at `p` (radius `rr`) only on the lot and where
/// nothing stands; count it taken.
fn spot(park: &Park, clear: &mut super::civic_kit::Clearance, p: Vec2, rr: f32) -> bool {
    if park.inside_world(p, rr + 0.2) && clear.free(p, rr) {
        clear.take(p, rr);
        true
    } else {
        false
    }
}

/// [r45-polish] The same for a plate on a post: not at a bench either (one
/// hung over the back of those who sat there).
fn plate_spot(park: &Park, clear: &mut super::civic_kit::Clearance, p: Vec2) -> bool {
    park.clear_of_benches(p, 1.9) && spot(park, clear, p, 0.3)
}

fn path_len(p: &[Vec2]) -> f32 {
    p.windows(2).map(|s| s[0].distance(s[1])).sum()
}

/// A feature's own grain (see [`grain`]).
fn feature_grain(g: &mut Geometry, c: &Ctx, park: &Park, s: &ParkFeatureSlot, clear: &mut super::civic_kit::Clearance) {
    let pal = c.palette;
    let (w, r, yaw) = (s.pos, s.radius, s.heading);
    let d = Vec2::from_angle(yaw);
    let n = d.perp();
    let low = park.tier == Tier::Low;
    let wood = if low { pal.plywood } else { pal.wood };
    match s.kind {
        ParkFeature::Court => {
            let (hw, hd) = (r * 0.92, r * 0.55);
            // Ball-stop fences behind the hoops: posts and rails (mid), the
            // chain-link a see-through grid of wires (near; a solid panel
            // read as a rusty billboard wall), the key painted in front of
            // each and a bench at the side (near).
            for sg in [-1.0f32, 1.0] {
                let c0 = w + d * (hw + 0.5) * sg;
                let (a, b) = (c0 - n * (hd * 0.8), c0 + n * (hd * 0.8));
                if park.inside_world(a, 0.3) && park.inside_world(b, 0.3) && clear.free(c0, 0.3) {
                    g.lod(crate::surface::Lod::Mid, |g| {
                        let posts = ((hd * 1.6) / 2.5).ceil().max(1.0) as i32;
                        for k in 0..=posts {
                            let p = a.lerp(b, k as f32 / posts as f32);
                            g.part(Metal).cylinder(p, 0.045, 0.045, 0.0, 3.2, 5, rgba(mul(pal.steel, 0.45)));
                        }
                        rail(g, a, b, 3.2, 0.05, mul(pal.steel, 0.45));
                        rail(g, a, b, 1.6, 0.035, mul(pal.steel, 0.45));
                    });
                    crate::props::chain_link_mesh(g, a, b, 0.0, 3.1, mul(pal.fence_mesh, 0.8));
                }
                g.lod(crate::surface::Lod::Near, |g| {
                    let line = mul(pal.lane_marker, if low { 0.65 } else { 0.8 });
                    let k0 = w + d * (hw - 2.9) * sg;
                    let (d3, n3) = (Vec3::new(d.x, 0.0, d.y), Vec3::new(n.x, 0.0, n.y));
                    g.part(Matte).decal(Vec3::new(k0.x, 0.072, k0.y), n3, d3, 3.6, 0.08, Vec3::Y, rgba(line));
                    for k in [-1.0f32, 1.0] {
                        let e = w + d * (hw - 1.45) * sg + n * 1.8 * k;
                        g.part(Matte).decal(Vec3::new(e.x, 0.072, e.y), d3, n3, 2.9, 0.08, Vec3::Y, rgba(line));
                    }
                    // Paint on the key, worn through where feet land.
                    g.part(Matte).decal(Vec3::new(k0.x, 0.071, k0.y) + d3 * (1.45 * sg), d3, n3, 2.8, 3.5, Vec3::Y, rgba(mul(pal.asphalt, if low { 1.2 } else { 1.05 })));
                });
            }
            let bp = w + n * (hd + 1.4);
            if spot(park, clear, bp, 1.0) {
                crate::props::bench(g, bp, yaw, wood, CHARCOAL, low);
            }
        }
        ParkFeature::Playground => {
            // A bench for the parents outside the fence, a bin, the worn
            // dips under the swings.
            let bp = w - n * (r + 1.1);
            if spot(park, clear, bp, 1.0) {
                crate::props::bench(g, bp, yaw + PI, wood, CHARCOAL, false);
                let b = bp + d * 1.5;
                if spot(park, clear, b, 0.35) {
                    bin_world(g, b, mul(pal.steel, 0.5));
                }
            }
            g.lod(crate::surface::Lod::Near, |g| {
                let sc = w - d * (r * 0.45);
                for k in [-0.9f32, 0.9] {
                    let p = sc + n * k;
                    g.part(Dirt).decal(Vec3::new(p.x, 0.064, p.y), Vec3::new(d.x, 0.0, d.y), Vec3::new(n.x, 0.0, n.y), 1.6, 0.6, Vec3::Y, rgba(mul(pal.dirt, 0.6)));
                }
                let foot = w + d * (r * 0.4) + n * (r * 0.25) + d * 3.0;
                g.part(Dirt).decal(Vec3::new(foot.x, 0.064, foot.y), Vec3::new(d.x, 0.0, d.y), Vec3::new(n.x, 0.0, n.y), 1.2, 0.9, Vec3::Y, rgba(mul(pal.dirt, 0.6)));
            });
            let sp = w + Vec2::from_angle(yaw) * (r + 0.6) + n * 1.6;
            if plate_spot(park, clear, sp) {
                crate::props::sign_post(g, sp, heading(n), 1.8, 0.6, 0.45, [0.95, 0.85, 0.2], mul(pal.steel, 0.6));
            }
        }
        ParkFeature::Skatepark => {
            // Wax and scuffs on the box and the ledges, a tag or two, the
            // board marks across the deck.
            g.lod(crate::surface::Lod::Near, |g| {
                for k in 0..6u64 {
                    let p = w + d * ((hp(c, w, 0x540 ^ k) - 0.5) * r * 1.4) + n * ((hp(c, w, 0x541 ^ k) - 0.5) * r * 0.9);
                    let a = hp(c, w, 0x542 ^ k) * TAU;
                    g.part(Matte).decal(Vec3::new(p.x, 0.104, p.y), Vec3::new(a.cos(), 0.0, a.sin()), Vec3::new(-a.sin(), 0.0, a.cos()), 1.2 + hp(c, w, 0x543 ^ k) * 2.0, 0.05, Vec3::Y, rgba([0.1, 0.1, 0.1]));
                }
                let tag = pal.led_colors.first().copied().unwrap_or([0.8, 0.2, 0.6]);
                g.part(Matte).decal(Vec3::new(w.x, 0.4, w.y) + Vec3::new(n.x, 0.0, n.y) * 0.62, Vec3::new(d.x, 0.0, d.y), Vec3::Y, 2.2, 0.45, Vec3::new(n.x, 0.0, n.y), rgba(mul(tag, 0.8)));
            });
            let bp = w + n * (r * 0.6 + 1.6);
            if spot(park, clear, bp, 1.0) {
                crate::props::bench(g, bp, yaw, wood, CHARCOAL, low);
                crate::props::litter(g, bp, 1.4, 4, c.seed ^ 0x544);
            }
        }
        ParkFeature::Pond | ParkFeature::Lake => {
            // A life ring and a NO SWIMMING plate on the bank.
            let a = hp(c, w, 0x550) * TAU;
            let p = w + Vec2::from_angle(a) * (r + 0.9);
            if !low && spot(park, clear, p, 0.4) {
                crate::props::life_ring(g, p, a + PI);
            }
            let q = w + Vec2::from_angle(a + 1.3) * (r + 0.8);
            if plate_spot(park, clear, q) {
                crate::props::sign_post(g, q, a + 1.3 + FRAC_PI_2, 1.6, 0.5, 0.35, [0.88, 0.88, 0.85], mul(pal.steel, 0.6));
            }
            // Ducks on the water (near).
            g.lod(crate::surface::Lod::Near, |g| {
                for k in 0..(3 + (hp(c, w, 0x551) * 4.0) as u64) {
                    let p = w + Vec2::from_angle(hp(c, w, 0x552 ^ k) * TAU) * r * (0.2 + 0.5 * hp(c, w, 0x553 ^ k));
                    let yw = hp(c, w, 0x554 ^ k) * TAU;
                    let head = p + Vec2::from_angle(yw) * 0.18;
                    g.part(Matte).boxed(Vec3::new(p.x, 0.16, p.y), Vec3::new(0.32, 0.12, 0.16), yw, rgba([0.35, 0.3, 0.24]));
                    g.part(Matte).boxed(Vec3::new(head.x, 0.27, head.y), Vec3::new(0.09, 0.1, 0.08), yw, rgba(if k % 2 == 0 { [0.08, 0.3, 0.15] } else { [0.35, 0.3, 0.24] }));
                }
            });
        }
        ParkFeature::Fountain => {
            // The splash darkening the apron round the basin, coins glint
            // in the water (near).
            g.lod(crate::surface::Lod::Near, |g| {
                // 1.4 cm apart (half a millimeter z-fought).
                g.part(Matte).ground_polygon(&circle(w, r + 0.7, 20, 0.0), 0.049, rgba(mul(pal.paving, 0.72)));
                g.part(Matte).ground_polygon(&circle(w, r + 0.05, 20, 0.0), 0.063, rgba(mul(pal.paving, 0.6)));
            });
        }
        ParkFeature::Bandstand => {
            // Handrails up the steps, the deck's boards (near).
            let step = w + d * (r + 0.4);
            g.lod(crate::surface::Lod::Near, |g| {
                for sd in [-1.2f32, 1.2] {
                    let a = step + n * sd + d * 0.6;
                    let b = step + n * sd - d * 0.7;
                    g.part(Metal).beam(Vec3::new(a.x, 0.9, a.y), Vec3::new(b.x, 1.6, b.y), 0.04, rgba([0.15, 0.15, 0.16]));
                    g.part(Metal).beam(Vec3::new(a.x, 0.0, a.y), Vec3::new(a.x, 0.9, a.y), 0.04, rgba([0.15, 0.15, 0.16]));
                }
                let k = (r * 2.0 / 0.25) as i32;
                for i in 0..k {
                    let o = -r + (i as f32 + 0.5) * r * 2.0 / k as f32;
                    let half = (r * r - o * o).max(0.0).sqrt() * 0.9;
                    if half < 0.3 {
                        continue;
                    }
                    let p = w + n * o;
                    g.part(Matte).decal(Vec3::new(p.x, 0.805, p.y), Vec3::new(d.x, 0.0, d.y), Vec3::new(n.x, 0.0, n.y), half * 2.0, 0.015, Vec3::Y, rgba(mul(pal.stone, 0.7)));
                }
            });
        }
        ParkFeature::Kiosk | ParkFeature::Cafe => {
            // A chalk menu board out front, a bin, bags out the back.
            let k = w + d * (r * 0.15) - n * (r * 0.75);
            if spot(park, clear, k, 0.5) {
                g.lod(crate::surface::Lod::Near, |g| {
                    let (d3, n3) = (Vec3::new(d.x, 0.0, d.y), Vec3::new(n.x, 0.0, n.y));
                    for sd in [-1.0f32, 1.0] {
                        let base = Vec3::new(k.x, 0.0, k.y) + d3 * (0.28 * sd);
                        g.part(Wood).slab(base, Vec3::new(k.x, 1.05, k.y) + d3 * (0.04 * sd), 0.62, 0.04, rgba(mul(pal.wood, 0.7)));
                        g.part(Matte).decal(Vec3::new(k.x, 0.6, k.y) + d3 * (0.2 * sd + 0.022 * sd), n3, Vec3::new(-0.24 * sd * d.x, 1.0, -0.24 * sd * d.y), 0.5, 0.7, d3 * sd, rgba([0.08, 0.09, 0.08]));
                    }
                });
            }
            let b = w + d * (r * 0.3) + n * (r * 0.9);
            if spot(park, clear, b, 0.35) {
                bin_world(g, b, mul(pal.steel, 0.5));
            }
            let bags = w - d * (r * 0.95) + n * (r * 0.4);
            if spot(park, clear, bags, 0.5) {
                crate::props::bin_bags(g, bags, 2 + (hp(c, w, 0x560) * 3.0) as usize, c.seed ^ 0x561);
            }
        }
        ParkFeature::Toilets => {
            // A TOILETS plate on a post at the path, vent cowls on the
            // roof, a downpipe at the back corner (near), bags by the door.
            let depth = (r * 0.9).min(2.4);
            let width = (r * 1.3).min(3.4);
            let sp = w + d * (depth * 0.5 + 1.8) + n * (width * 0.5 + 0.4);
            if plate_spot(park, clear, sp) {
                crate::props::sign_post(g, sp, heading(n), 2.2, 0.8, 0.3, [0.1, 0.25, 0.5], mul(pal.steel, 0.6));
            }
            g.lod(crate::surface::Lod::Near, |g| {
                for k in [-0.25f32, 0.25] {
                    let p = w + n * (width * k) - d * (depth * 0.2);
                    g.part(Metal).cylinder(p, 0.08, 0.08, 2.9, 3.4, 6, rgba(mul(pal.steel, 0.6)));
                    g.part(Metal).cylinder(p, 0.14, 0.14, 3.4, 3.5, 6, rgba(mul(pal.steel, 0.5)));
                }
                let dp = w - d * (depth * 0.5 + 0.08) + n * (width * 0.45);
                g.part(Matte).cylinder(dp, 0.05, 0.05, 0.0, 2.75, 6, rgba(mul(pal.steel, 0.4)));
            });
        }
        ParkFeature::Statue => {
            // The plaque, patina and bird lime, flowers left at its foot.
            g.lod(crate::surface::Lod::Near, |g| {
                let fwd = Vec2::from_angle(yaw);
                let p = w + fwd * 0.81;
                let (f3, s3) = (Vec3::new(fwd.x, 0.0, fwd.y), Vec3::new(-fwd.y, 0.0, fwd.x));
                g.part(Metal).decal(Vec3::new(p.x, 0.9, p.y), s3, Vec3::Y, 0.7, 0.42, f3, rgba(pal.bronze));
                // The letters 1.5 cm off the plate (3 mm z-fought).
                for k in 0..3 {
                    g.part(Matte).decal(Vec3::new(p.x, 1.0 - k as f32 * 0.1, p.y) + f3 * 0.015, s3, Vec3::Y, 0.5, 0.03, f3, rgba(mul(pal.bronze, 0.45)));
                }
                // Patina down the plinth's sides and back, not the plaque's
                // front: a wide, dull run fading out (bright narrow teal
                // runs read as lit slots).
                for (k, side) in [fwd.perp(), -fwd, -fwd.perp()].iter().enumerate() {
                    let q = w + *side * 0.805;
                    let (o3, a3) = (Vec3::new(side.x, 0.0, side.y), Vec3::new(-side.y, 0.0, side.x));
                    let t = (hp(c, w, 0x570 ^ k as u64) - 0.5) * 0.5;
                    let m = g.part(Stone);
                    let n0 = m.positions.len();
                    m.decal(Vec3::new(q.x, 1.15, q.y) + a3 * t + o3 * 0.02, a3, Vec3::Y, 0.3, 0.5, o3, rgba(mix(pal.stone, [0.17, 0.21, 0.19], 0.55)));
                    for i in n0..m.positions.len() {
                        if m.positions[i][1] < 1.1 {
                            m.colors[i] = rgba(pal.stone);
                        }
                    }
                }
            });
            let fl = w + Vec2::from_angle(yaw) * 1.05;
            if !low && park.inside_world(fl, 0.3) {
                crate::props::wreath(g, fl, yaw, mul(pal.foliage, 0.7));
            }
        }
        ParkFeature::DogRun => {
            // The dog bin and its plate by the gate, ground worn bare along
            // the fence, a bench inside.
            let gate = w + n * (r * 0.6 + 0.6);
            let b = gate + d * 1.2;
            if spot(park, clear, b, 0.35) {
                g.lod(crate::surface::Lod::Near, |g| {
                    g.part(Metal).cylinder(b, 0.04, 0.04, 0.0, 0.7, 5, rgba(mul(pal.steel, 0.5)));
                    g.part(Metal).boxed(Vec3::new(b.x, 0.85, b.y), Vec3::new(0.35, 0.4, 0.3), yaw, rgba([0.65, 0.08, 0.08]));
                    g.part(Matte).boxed(Vec3::new(b.x, 1.25, b.y), Vec3::new(0.3, 0.3, 0.02), yaw, rgba([0.9, 0.9, 0.88]));
                });
            }
            g.lod(crate::surface::Lod::Near, |g| {
                let corners = rect_world(w, r * 0.9, r * 0.6, yaw);
                for i in 0..4 {
                    let (a, b) = (corners[i], corners[(i + 1) % 4]);
                    let m = a.lerp(b, 0.5);
                    let dd = (b - a).normalize_or_zero();
                    let inn = (w - m).normalize_or_zero();
                    let p = m + inn * 0.6;
                    g.part(Dirt).decal(Vec3::new(p.x, 0.046, p.y), Vec3::new(dd.x, 0.0, dd.y), Vec3::new(inn.x, 0.0, inn.y), a.distance(b) * 0.85, 0.9, Vec3::Y, rgba(mul(pal.dirt, 0.75)));
                }
            });
        }
        ParkFeature::SportsPitch => {
            // Worn goalmouths, corner flags, a bench each side.
            let yaw = yaw + FRAC_PI_2;
            let (hw, hd) = (r * 0.84, r * 0.52);
            let d = Vec2::from_angle(yaw);
            let n = d.perp();
            g.lod(crate::surface::Lod::Near, |g| {
                for sg in [-1.0f32, 1.0] {
                    let p = w + d * (hw - 1.4) * sg;
                    g.part(Dirt).decal(Vec3::new(p.x, 0.056, p.y), Vec3::new(d.x, 0.0, d.y), Vec3::new(n.x, 0.0, n.y), 2.6, (hd * 0.7).min(5.0), Vec3::Y, rgba(mul(pal.dirt, if low { 0.7 } else { 0.95 })));
                    for k in [-1.0f32, 1.0] {
                        let cf = w + d * hw * sg + n * hd * k;
                        g.part(Metal).cylinder(cf, 0.02, 0.02, 0.0, 1.5, 4, rgba([0.9, 0.9, 0.85]));
                        g.part(Matte).boxed(Vec3::new(cf.x, 1.35, cf.y) + Vec3::new(d.x, 0.0, d.y) * 0.18, Vec3::new(0.35, 0.25, 0.01), yaw, rgba([0.9, 0.5, 0.05]));
                    }
                }
                // The centre circle trodden thin.
                g.part(Dirt).decal(Vec3::new(w.x, 0.055, w.y), Vec3::new(d.x, 0.0, d.y), Vec3::new(n.x, 0.0, n.y), 2.4, 1.4, Vec3::Y, rgba(mul(pal.dirt, 0.95)));
            });
            if !low {
                for k in [-1.0f32, 1.0] {
                    let p = w + n * (hd + 2.2) * k;
                    if park.inside_world(p, 1.2) && clear.free(p, 1.2) {
                        clear.take(p, 1.2);
                        // A dugout: a bench under a lean-to roof (mid).
                        g.lod(crate::surface::Lod::Mid, |g| {
                            let back = p + n * 0.5 * k;
                            g.part(Panel).boxed(Vec3::new(back.x, 1.1, back.y), Vec3::new(3.4, 2.2, 0.06), yaw, rgba(mul(pal.panel(0), 0.8)));
                            g.part(Panel).boxed(Vec3::new(p.x, 2.25, p.y), Vec3::new(3.6, 0.06, 1.2), yaw, rgba(mul(pal.steel, 0.7)));
                            for e in [-1.7f32, 1.7] {
                                let q = p + d * e;
                                g.part(Panel).boxed(Vec3::new(q.x, 1.1, q.y), Vec3::new(0.06, 2.2, 1.0), yaw, rgba(mul(pal.panel(0), 0.75)));
                            }
                        });
                        crate::props::bench(g, p, yaw + if k > 0.0 { PI } else { 0.0 }, wood, CHARCOAL, false);
                    }
                }
            }
        }
        ParkFeature::Allotments => {
            // A wheelbarrow and a stack of pots by the shed (near).
            let (hw, hd) = (r * 0.8, r * 0.55);
            let p = w + d * (hw - 3.2) - n * (hd - 1.0);
            g.lod(crate::surface::Lod::Near, |g| {
                g.part(Metal).frustum(&MeshData::ngon(p, 0.3, 4, yaw + PI / 4.0, 0.3), &MeshData::ngon(p, 0.45, 4, yaw + PI / 4.0, 0.6), rgba([0.2, 0.4, 0.25]));
                let wh = p + d * 0.6;
                g.part(Matte).cylinder(wh, 0.18, 0.18, 0.0, 0.36, 8, rgba(DARK));
                for k in 0..3 {
                    let q = p - n * 0.9 + d * (k as f32 * 0.3);
                    g.part(Matte).cylinder(q, 0.12, 0.15, 0.0, 0.22 + 0.12 * k as f32, 7, rgba([0.65, 0.33, 0.2]));
                }
            });
        }
        ParkFeature::CommunityCentre => {
            // Wheelie bins and bags at its side, a downpipe either end.
            let (depth, width) = (r * 0.85, r * 1.25);
            let b = w - d * (depth * 0.2) + n * (width * 0.5 + 0.8);
            if spot(park, clear, b, 0.9) {
                g.lod(crate::surface::Lod::Near, |g| {
                    for k in 0..2 {
                        let q = b + d * (k as f32 * 0.8 - 0.4);
                        g.part(Matte).boxed(Vec3::new(q.x, 0.55, q.y), Vec3::new(0.6, 1.1, 0.7), yaw, rgba(if k == 0 { [0.15, 0.3, 0.18] } else { [0.12, 0.12, 0.13] }));
                    }
                });
                crate::props::bin_bags(g, b - d * 1.2, 2, c.seed ^ 0x580);
            }
            g.lod(crate::surface::Lod::Mid, |g| {
                for e in [-1.0f32, 1.0] {
                    let p = w + d * (depth * 0.5 + 0.08) + n * (width * 0.5 - 0.25) * e;
                    g.part(Matte).cylinder(p, 0.05, 0.05, 0.0, 4.4, 6, rgba(mul(pal.steel, 0.4)));
                }
            });
        }
        ParkFeature::Carousel | ParkFeature::FerrisWheel => {
            // A queue line at the way on.
            let a = w + d * (r + 1.0) + n * 1.2;
            let b = a + d * 4.0;
            if park.inside_world(b, 0.3) && clear.free(a.lerp(b, 0.5), 0.4) && clear.free(b, 0.3) {
                crate::props::stanchions(g, a, b, [0.55, 0.06, 0.08]);
                crate::props::stanchions(g, a + n * 1.0, b + n * 1.0, [0.55, 0.06, 0.08]);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A park with ways in from three sides, a path of its own across the others
    /// and a fountain by one of them.
    fn layout(tier: Tier) -> ParkLayout {
        let entrances = vec![Vec2::new(-40.0, 5.0), Vec2::new(40.0, -12.0), Vec2::new(8.0, 30.0)];
        let hub = Vec2::new(2.0, 3.0);
        let mut l = ParkLayout::bare(tier, entrances.clone(), 4800.0);
        l.paths = entrances.iter().map(|e| vec![*e, hub]).collect();
        l.paths.push(vec![Vec2::new(-30.0, -20.0), Vec2::new(-12.0, 8.0), Vec2::new(-20.0, 25.0)]);
        l.features.push(ParkFeatureSlot { kind: ParkFeature::Fountain, pos: Vec2::new(24.0, -7.0), radius: 3.0, heading: 0.0 });
        l
    }

    fn park(layout: &ParkLayout) -> Park<'_> {
        let lot = vec![Vec2::new(-40.0, -30.0), Vec2::new(40.0, -30.0), Vec2::new(40.0, 30.0), Vec2::new(-40.0, 30.0)];
        let open_edges = open_stretches(&lot, &[]);
        Park { layout, tier: layout.tier, lot, open_edges, path_width: nd_sim::park::path_width(layout.tier), overhead: &[], yard: None }
    }

    /// Where paths meet or cross, and at the paving round a fountain, their edging
    /// stops; everywhere else both sides of every path keep theirs.
    #[test]
    fn no_edging_lies_across_a_path() {
        for tier in [Tier::Mid, Tier::High] {
            let l = layout(tier);
            let p = park(&l);
            let half = p.path_width * 0.5;
            let lines = edgings(&p, &l.paths, half + 0.06);
            let (round, _) = p.paving_round(&l.features[0]).expect("a fountain stands on paving");
            for q in lines.iter().flat_map(|l| l.windows(2)).flat_map(|w| (0..=40).map(|i| w[0].lerp(w[1], i as f32 / 40.0))) {
                assert!(p.path_distance(q) > half - 0.01, "{tier:?}: edging on a path at {q}");
                assert!(q.distance(l.features[0].pos) > round - 0.01, "{tier:?}: edging on the paving round the fountain at {q}");
            }
            let long = |l: &[Vec2]| l.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
            let (all, kept) = (2.0 * l.paths.iter().map(|p| long(p)).sum::<f32>(), lines.iter().map(|l| long(l)).sum::<f32>());
            assert!(kept > all * 0.8 && kept < all * 0.97, "{tier:?}: {kept:.1} m of edging along {all:.1} m of sides");
        }
    }

    /// Two paths that meet at a corner have it rounded, and the edging goes round
    /// it without a gap.
    #[test]
    fn a_corner_is_rounded_and_edged() {
        let mut l = layout(Tier::High);
        let hub = Vec2::new(0.0, 0.0);
        l.paths = vec![vec![Vec2::new(-40.0, 0.0), hub], vec![Vec2::new(0.0, 30.0), hub]];
        l.features.clear();
        let p = park(&l);
        assert_eq!(p.hub(), Some(hub));
        let half = p.path_width * 0.5;
        let lines = edgings(&p, &l.paths, half + 0.1);
        // Two outer sides, two inner ones and the round between the outer ones.
        assert_eq!(lines.len(), 5, "{lines:?}");
        let gap = |q: Vec2| lines.iter().flat_map(|l| l.windows(2)).map(|w| q.distance(project(q, w[0], w[1]))).fold(f32::MAX, f32::min);
        for i in 0..=20 {
            let a = -FRAC_PI_2 + i as f32 / 20.0 * FRAC_PI_2;
            assert!(gap(hub + Vec2::from_angle(a) * (half + 0.1)) < 0.03, "no edging at {:.0} degrees", a.to_degrees());
        }
        // One that ends at a gate of its own is no place to meet at.
        l.paths.pop();
        assert_eq!(park(&l).hub(), None);
    }
}
