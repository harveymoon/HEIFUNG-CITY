//! [r42-bridges] Bridges over water, drawn as the sim lays them out
//! (`nd_sim::bridges::BridgeSpan`): decks with their beams, parapets and
//! joints, piers on footings in the water, abutments on the banks, and what
//! makes each kind: a box girder's haunches, trusses, arches with their
//! hangers, towers with stays, main cables and hangers, all lit at night.
//!
//! A bridge is cut into cells along its length, each a [`Geometry`] of its
//! own: a detail band is measured to a mesh's middle, so a kilometer of
//! railing in one mesh would never be near the camera. The mass is in the
//! base mesh, posts, plates and braces in the shared bands
//! (`docs/rendering_detail.md`).

use crate::depth::ASPHALT_Y;
use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::surface::{Geometry, Lod, Surface};
use glam::{Vec2, Vec3};
use nd_sim::bridges::{BridgeKind, BridgeSpan};
use nd_sim::landscape::WATER_LEVEL;
use nd_sim::roads::{NodeId, RoadKind, RoadNetwork, SegmentId};
use nd_sim::World;

/// Length of bridge in one cell, meters.
const CELL: f32 = 110.0;
/// How far the deck's top lies under the road's height, meters.
const DECK_DROP: f32 = 0.05;
/// Thickness of the deck slab itself, meters (its beams hang under it).
const SLAB: f32 = 0.35;
/// How far outside the deck's edge the trusses, arches, stays and towers
/// stand, meters.
const FRAME_OUT: f32 = 0.55;

/// Half the length and half the width of a suspension bridge's anchor
/// blocks where they stand on the ground, meters.
const ANCHOR: (f32, f32) = (7.5, 2.4);

/// How far outside the deck's edge the outriggers of a suspension bridge
/// with towers `leg` wide reach, meters.
fn outrigger_edge(leg: f32) -> f32 {
    FRAME_OUT + leg * 0.5 + 0.35
}

/// Another deck's parapets give way to it this far from where it joins.
const JOIN_REACH: f32 = 60.0;

/// The same for a street that meets a bridge's end on the bank.
const BANK_REACH: f32 = 24.0;

/// [r45-raised] How far back from its end a deck may dip under a street that
/// falls away there, how much at most, and how far apart its stations are
/// there (`Drawer::dip`), m.
const DIP_REACH: f32 = 16.0;
const DIP_MOST: f32 = 1.2;
const DIP_STEP: f32 = 2.0;

fn rgba(c: [f32; 3]) -> [f32; 4] {
    [c[0], c[1], c[2], 1.0]
}

fn mul(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|v| v * k)
}

/// The colors of one bridge, from the city's palette and its own number.
#[derive(Clone, Copy)]
struct Look {
    concrete: [f32; 3],
    steel: [f32; 3],
    /// Paint of its trusses, arches and towers.
    paint: [f32; 3],
    cable: [f32; 3],
    /// Bulbs along cables and arches, and the strips up its towers.
    bulbs: [f32; 3],
    neon: [f32; 3],
    beacon: [f32; 3],
}

impl Look {
    fn of(palette: &Palette, b: &BridgeSpan) -> Look {
        let h = nd_sim::hash::mix(b.way.unwrap_or(0), 0x6272_6964_6765) as usize;
        // Bridge paint: gray-green, off-white, oxide red, slate blue.
        const PAINTS: [[f32; 3]; 4] = [[0.36, 0.45, 0.41], [0.66, 0.66, 0.62], [0.47, 0.19, 0.13], [0.29, 0.36, 0.45]];
        Look {
            concrete: mul(palette.concrete(0), 0.85),
            steel: mul(palette.steel, 0.8),
            paint: PAINTS[h % PAINTS.len()],
            cable: mul(palette.steel, 0.72),
            bulbs: mul(palette.lamp, 5.0),
            neon: mul(palette.sign_colors[(h / 7) % palette.sign_colors.len()], 2.4),
            beacon: palette.aviation_light,
        }
    }
}

/// One bridge being drawn: its layout and the height of its road, over the
/// ground (and the bed of the water) of `world`.
struct Drawer<'a> {
    b: &'a BridgeSpan,
    world: &'a World,
    roads: &'a RoadNetwork,
    road: &'a dyn Fn(f32) -> f32,
    look: Look,
    cells: Vec<Geometry>,
    /// How far along another way joins it (and how far from there that counts),
    /// and the decks and streets that go on from there (centerline, half
    /// width): no parapet stands on them.
    joins: Vec<(f32, f32)>,
    decks: Vec<(Vec2, Vec2, f32)>,
    /// [r45-raised] The streets that fall away from one of its ends, and how
    /// far along that end is: its deck's corner there keeps under their lanes.
    falling: Vec<(f32, SegmentId)>,
}

/// Every bridge over water of the city, in cells along their lengths.
pub fn bridges(world: &World, palette: &Palette) -> Vec<Geometry> {
    let drawn = crate::par::par_map(&world.bridges.spans, 2, |b| {
        let road = |s: f32| b.deck(s, &world.roads, &world.road_z, &world.road_inner);
        bridge(world, b, &world.roads, &road, palette)
    });
    let mut out: Vec<Geometry> = drawn.into_iter().flatten().collect();
    let mut gores = Geometry::default();
    gore_decks(world, &mut gores, mul(palette.concrete(0), 0.85));
    out.push(gores);
    out.retain(|g| g.iter().next().is_some() || g.has_detail());
    out
}

/// One bridge of `world`: `road` its height along it, `roads` the network
/// its pieces are in. The plan's hologram draws a bridge not built yet with
/// it too.
pub fn bridge(world: &World, b: &BridgeSpan, roads: &RoadNetwork, road: &dyn Fn(f32) -> f32, palette: &Palette) -> Vec<Geometry> {
    let n = (b.len() / CELL).ceil().max(1.0) as usize;
    let (joins, decks) = joined_decks(b, roads);
    let falling = falling_streets(world, b, roads, road);
    let mut d = Drawer { b, world, roads, road, look: Look::of(palette, b), cells: (0..n).map(|_| Geometry::default()).collect(), joins, decks, falling };
    d.deck();
    d.edges();
    d.piers();
    d.joints();
    match b.kind {
        BridgeKind::Girder | BridgeKind::BoxGirder => {}
        BridgeKind::Truss => d.trusses(),
        BridgeKind::DeckArch => d.deck_arches(),
        BridgeKind::TiedArch => d.tied_arch(),
        BridgeKind::CableStayed | BridgeKind::CableStayedTwin => d.stays(),
        BridgeKind::Suspension => d.suspension(),
    }
    d.lights();
    d.banks();
    d.cells
}

/// Where other ways' bridges join this one, and their decks within
/// `JOIN_REACH` of there: a ramp's runs beside the highway it leaves for a
/// long way, so more than its first piece counts. [r45-raised] And the streets
/// that meet it at its two ends, on the bank.
fn joined_decks(b: &BridgeSpan, roads: &RoadNetwork) -> (Vec<(f32, f32)>, Vec<(Vec2, Vec2, f32)>) {
    let other = |o: nd_sim::SegmentId| {
        let s = roads.segment(o);
        s.alive && s.bridge && !b.pieces.iter().any(|p| p.0 == o)
    };
    let (mut joins, mut found): (Vec<(f32, f32)>, Vec<nd_sim::SegmentId>) = (Vec::new(), Vec::new());
    for (k, node) in b.nodes.iter().enumerate() {
        let at = roads.node(*node).pos;
        let mut next: Vec<nd_sim::SegmentId> = roads.node(*node).segments.iter().copied().filter(|&o| other(o)).collect();
        if !next.is_empty() {
            joins.push((b.at[k], JOIN_REACH));
        }
        if k == 0 || k + 1 == b.nodes.len() {
            let ashore: Vec<_> = roads.node(*node).segments.iter().copied().filter(|&o| roads.segment(o).alive && !roads.segment(o).bridge && !roads.segment(o).tunnel).collect();
            if ashore.len() > 1 {
                joins.push((b.at[k], BANK_REACH));
                found.extend(ashore);
            }
        }
        while let Some(o) = next.pop() {
            if found.contains(&o) {
                continue;
            }
            found.push(o);
            let s = roads.segment(o);
            for n in [s.a, s.b].map(|n| roads.node(n)).into_iter().filter(|n| n.pos.distance(at) < JOIN_REACH) {
                next.extend(n.segments.iter().copied().filter(|&o| other(o)));
            }
        }
    }
    let decks = found
        .into_iter()
        .map(|o| {
            let (p, q) = roads.segment_points(o);
            (p, q, nd_sim::bridges::deck_half(roads.segment(o)))
        })
        .collect();
    (joins, decks)
}

/// The streets that leave an end of bridge `b` downhill (`Drawer::falling`). A
/// plan's have no heights of their own yet: none.
fn falling_streets(world: &World, b: &BridgeSpan, roads: &RoadNetwork, road: &dyn Fn(f32) -> f32) -> Vec<(f32, SegmentId)> {
    if !world.relief || !std::ptr::eq(roads, &*world.roads) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (node, s) in [(b.nodes[0], 0.0), (b.nodes[b.nodes.len() - 1], b.len())] {
        let z = road(s);
        for &o in &roads.node(node).segments {
            let seg = roads.segment(o);
            if !seg.alive || seg.tunnel || !seg.is_street() || b.pieces.iter().any(|p| p.0 == o) {
                continue;
            }
            let (a, c) = roads.segment_points(o);
            let len = a.distance(c).max(1e-3);
            let lowest = (0..=4).map(|k| (BANK_REACH * k as f32 / 4.0 / len).min(1.0)).map(|t| world.road_height(o, if seg.a == node { t } else { 1.0 - t })).fold(f32::MAX, f32::min);
            if lowest < z - 0.15 {
                out.push((s, o));
            }
        }
    }
    out
}

impl Drawer<'_> {
    /// The ground at `p`, the bed under water.
    fn bed(&self, p: Vec2) -> f32 {
        self.world.landscape.height(p)
    }

    /// Does a lot, land cut for one, or another way take ground under
    /// `outline`?
    fn taken(&self, outline: &[Vec2]) -> bool {
        use nd_sim::zoning::polygons_overlap;
        let w = self.world;
        let (lo, hi) = nd_sim::geom::bounds(outline);
        w.parcels.in_box(lo, hi).into_iter().any(|i| polygons_overlap(outline, &w.parcels.parcels[i].polygon))
            || w.lots.values().any(|l| l.center.distance(lo) < 250.0 && nd_sim::geom::boxes_overlap(nd_sim::geom::bounds(&l.polygon), (lo, hi), 0.0) && polygons_overlap(outline, &l.polygon))
            || self.roads.segments_in_box(lo - Vec2::splat(30.0), hi + Vec2::splat(30.0)).any(|o| {
                let s = self.roads.segment(o);
                let (a, b) = self.roads.segment_points(o);
                let edges = (0..outline.len()).map(|k| nd_sim::geom::segment_distance_between(outline[k], outline[(k + 1) % outline.len()], a, b));
                s.way != self.b.way && edges.fold(f32::INFINITY, f32::min) < nd_sim::bridges::deck_half(s)
            })
    }

    /// The ground an anchor block at `q` takes, by the bank at `s`.
    fn block(&self, q: Vec2, s: f32) -> Vec<Vec2> {
        MeshData::rect(q, ANCHOR.0, ANCHOR.1, self.yaw(s), 0.0).into_iter().map(|c| Vec2::new(c.x, c.z)).collect()
    }

    fn len(&self) -> f32 {
        self.b.len()
    }

    fn hw(&self) -> f32 {
        self.b.crossing.hw
    }

    fn cell(&mut self, s: f32) -> &mut Geometry {
        let n = self.cells.len();
        let k = ((s / self.b.len().max(1.0) * n as f32) as usize).min(n - 1);
        &mut self.cells[k]
    }

    /// The point `s` along, `side` to the right of the centerline, `up`
    /// over the road. At a bend it is on the miter of the two pieces, so
    /// what runs along an edge meets at the corner.
    fn at(&self, s: f32, side: f32, up: f32) -> Vec3 {
        let q = self.plan(s, side);
        Vec3::new(q.x, (self.road)(s) + up - self.dip(s, side), q.y)
    }

    /// [r45-raised] How far its deck is bent down at `s` and `side`: under the
    /// lanes of a street that falls away beside its end there. (Square and
    /// level to the end, its corner stood up to 70 cm over them.)
    fn dip(&self, s: f32, side: f32) -> f32 {
        let mut dip = 0.0f32;
        for &(end, o) in self.falling.iter().filter(|(end, _)| (end - s).abs() < DIP_REACH) {
            // (From a step before that street's edge on: a line between two
            // stations stays under it too.)
            for near in [s - DIP_STEP, s, s + DIP_STEP] {
                let near = near.clamp(0.0, self.len());
                let q = self.plan(near, side);
                let (a, b) = self.roads.segment_points(o);
                let (t, on) = nd_sim::roads::project_on_segment(q, a, b);
                let seg = self.roads.segment(o);
                if (near - end).abs() < DIP_REACH && on.distance(q) < seg.half_width() + if seg.fronts_nothing() { 0.6 } else { nd_sim::zoning::SIDEWALK } {
                    dip = dip.max((self.road)(near) - self.world.road_height(o, t));
                }
            }
        }
        dip.min(DIP_MOST)
    }

    /// The place of [`Self::at`] in the plan.
    fn plan(&self, s: f32, side: f32) -> Vec2 {
        let (p, d) = self.b.point(s);
        let mut across = d.perp();
        let bend = self.b.at.partition_point(|a| *a < s - 0.01);
        if bend > 0 && bend + 1 < self.b.at.len() && (self.b.at[bend] - s).abs() < 0.01 {
            let line = &self.b.line;
            let (u, v) = ((line[bend] - line[bend - 1]).normalize_or_zero(), (line[bend + 1] - line[bend]).normalize_or_zero());
            let m = (u + v).normalize_or_zero();
            across = m.perp() / m.dot(u).max(0.5);
        }
        p + across * side
    }

    fn dir(&self, s: f32) -> Vec2 {
        self.b.point(s).1
    }

    fn yaw(&self, s: f32) -> f32 {
        let d = self.dir(s);
        d.y.atan2(d.x)
    }

    /// Stations from `s0` to `s1`, closer than `step` apart, and at every
    /// bend between them.
    fn stations(&self, s0: f32, s1: f32, step: f32) -> Vec<f32> {
        let n = ((s1 - s0) / step).ceil().max(1.0) as usize;
        self.with_bends((0..=n).map(|k| s0 + (s1 - s0) * k as f32 / n as f32).collect(), s0, s1)
    }

    /// [`Self::stations`] for what runs along the deck: with one every
    /// `DIP_STEP` where an end of it dips under a street (`dip`).
    fn along(&self, s0: f32, s1: f32, step: f32) -> Vec<f32> {
        let mut out = self.stations(s0, s1, step);
        for &(end, _) in &self.falling {
            let n = (DIP_REACH / DIP_STEP).ceil() as usize;
            out.extend((0..=n).map(|k| if end == 0.0 { k as f32 * DIP_STEP } else { end - k as f32 * DIP_STEP }).filter(|s| *s > s0 && *s < s1));
        }
        if !self.falling.is_empty() {
            out.sort_by(f32::total_cmp);
            out.dedup_by(|a, b| (*a - *b).abs() < 0.01);
            out = self.with_bends(out, s0, s1);
        }
        out
    }

    /// `out` with a station right on every bend between `s0` and `s1` (the
    /// even ones beside it make way for it).
    fn with_bends(&self, mut out: Vec<f32>, s0: f32, s1: f32) -> Vec<f32> {
        if self.b.crossing.bend > 0.5 {
            let bends: Vec<f32> = self.b.at.iter().copied().filter(|s| *s > s0 + 0.5 && *s < s1 - 0.5).collect();
            out.retain(|s| *s <= s0 || *s >= s1 || bends.iter().all(|b| (b - s).abs() > 0.8));
            out.extend(bends);
            out.sort_by(f32::total_cmp);
        }
        out
    }

    /// Stations for the parapets: closer together near where another way
    /// joins, to stop at its deck's edge.
    fn edge_stations(&self) -> Vec<f32> {
        let mut out = self.stations(0.0, self.len(), self.step());
        if !self.joins.is_empty() {
            let len = self.len();
            let n = (len / 2.0).ceil().max(1.0) as usize;
            let fine = (0..=n).map(|k| len * k as f32 / n as f32).filter(|s| self.joins.iter().any(|(at, reach)| (at - s).abs() < *reach));
            out.extend(fine);
            out.sort_by(f32::total_cmp);
            out.dedup_by(|a, b| (*a - *b).abs() < 0.01);
            out = self.with_bends(out, 0.0, len);
        }
        out
    }

    /// How far apart a line along the deck needs its stations.
    fn step(&self) -> f32 {
        if self.b.layout.crest > 0.0 { (self.len() / 40.0).clamp(5.0, 14.0) } else { 28.0 }
    }

    /// Another way's deck goes on where the edge at `side` is: no parapet.
    fn open_at(&self, s: f32, side: f32) -> bool {
        let p = self.at(s, side, 0.0);
        let p = Vec2::new(p.x, p.z);
        self.decks.iter().any(|(a, b, half)| nd_sim::roads::project_on_segment(p, *a, *b).1.distance(p) < half - 0.35)
    }

    /// [r45-raised] Station `s`, or if it is an end of the bridge that other
    /// streets meet, the first one past their paving: what stands over the deck
    /// begins there. (A truss's end post and the steel comb across the road
    /// stood in their junction.)
    fn clear_of_streets(&self, s: f32) -> f32 {
        let len = self.len();
        let dir = if s < 0.01 { 1.0 } else if s > len - 0.01 { -1.0 } else { return s };
        let out = self.hw() + FRAME_OUT;
        (0..=(BANK_REACH * 2.0) as usize).map(|k| s + dir * k as f32 * 0.5).filter(|at| (0.0..=len).contains(at)).find(|&at| [-out, 0.0, out].iter().all(|&side| !self.open_at(at, side))).unwrap_or(s)
    }

    /// A bar along the deck at a side and height over the road.
    #[allow(clippy::too_many_arguments)]
    fn bar_along(&mut self, s0: f32, s1: f32, side: f32, up: f32, w: f32, h: f32, surface: Surface, color: [f32; 3]) {
        let st = self.along(s0, s1, self.step());
        for w2 in st.windows(2) {
            // Corner to corner, so the pieces of a bent deck leave no wedge.
            let ring = |d: &Self, s: f32| [d.at(s, side - w * 0.5, up), d.at(s, side + w * 0.5, up), d.at(s, side + w * 0.5, up - h), d.at(s, side - w * 0.5, up - h)];
            let (a, b) = (ring(self, w2[0]), ring(self, w2[1]));
            self.cell(w2[0]).part(surface).frustum_capped(&a, &b, w2[0] <= s0, w2[1] >= s1, rgba(color));
        }
    }

    // ── the deck ────────────────────────────────────────────────────────────

    fn deck(&mut self) {
        let (hw, len) = (self.hw(), self.len());
        let concrete = self.look.concrete;
        self.bar_along(0.0, len, 0.0, -DECK_DROP, hw * 2.0, SLAB, Surface::Concrete, concrete);
        let under = -DECK_DROP - SLAB;
        match self.b.kind {
            BridgeKind::BoxGirder => self.box_girder(),
            BridgeKind::Girder | BridgeKind::TiedArch => {
                // Beams side by side, pier to pier.
                let n = ((hw * 2.0 - 1.2) / 2.8).round().clamp(2.0, 9.0) as usize;
                let edge = hw - 0.75;
                for k in 0..n {
                    let side = -edge + edge * 2.0 * k as f32 / (n - 1) as f32;
                    self.bar_along(0.0, len, side, under, 0.55, 1.0, Surface::Concrete, mul(concrete, 0.86));
                }
                // Diaphragms between the beams.
                for s in self.stations(0.0, len, 14.0) {
                    let (p, yaw) = (self.at(s, 0.0, under - 0.45), self.yaw(s));
                    self.cell(s).lod(Lod::Near, |g| g.part(Surface::Concrete).boxed(p, Vec3::new(0.3, 0.8, edge * 2.0), yaw, rgba(mul(concrete, 0.78))));
                }
            }
            BridgeKind::Truss | BridgeKind::DeckArch => {
                // Stringers under the slab; the cross beams go with the frame.
                for side in [-0.5f32, 0.0, 0.5] {
                    let paint = if self.b.kind == BridgeKind::Truss { mul(self.look.paint, 0.8) } else { mul(concrete, 0.84) };
                    let surface = if self.b.kind == BridgeKind::Truss { Surface::Matte } else { Surface::Concrete };
                    self.bar_along(0.0, len, side * hw * 1.2, under, 0.35, 0.6, surface, paint);
                }
            }
            BridgeKind::CableStayed | BridgeKind::CableStayedTwin | BridgeKind::Suspension => {
                // A shallow steel box with raked edges.
                let paint = mul(self.look.paint, 0.9);
                let st = self.along(0.0, len, self.step());
                for w in st.windows(2) {
                    let ring = |d: &Self, s: f32| [d.at(s, -hw, under), d.at(s, hw, under), d.at(s, hw * 0.62, under - 1.0), d.at(s, -hw * 0.62, under - 1.0)];
                    let (a, b) = (ring(self, w[0]), ring(self, w[1]));
                    self.cell(w[0]).part(Surface::Matte).frustum_capped(&a, &b, w[0] <= 0.0, w[1] >= len, rgba(paint));
                }
                // Weld lines and brackets seen from a boat.
                for s in self.stations(0.0, len, 6.0) {
                    let (p, yaw) = (self.at(s, 0.0, under - 1.02), self.yaw(s));
                    self.cell(s).lod(Lod::Near, |g| g.part(Surface::Matte).boxed(p, Vec3::new(0.12, 0.08, hw * 1.2), yaw, rgba(mul(paint, 0.7))));
                }
            }
        }
    }

    /// A box under the slab, as deep as the sim says (`depth_at`): slim at
    /// mid-span, deep over the piers.
    fn box_girder(&mut self) {
        let (hw, len) = (self.hw(), self.len());
        let under = -DECK_DROP - SLAB;
        let color = rgba(mul(self.look.concrete, 0.9));
        let st = self.along(0.0, len, 5.0);
        let ring = |d: &Self, s: f32| {
            let low = -d.b.depth_at(s);
            let (top, bot) = (hw * 0.62, hw * 0.46);
            [d.at(s, -top, under), d.at(s, top, under), d.at(s, bot, low), d.at(s, -bot, low)]
        };
        // The slab's wings, tapering out to its edge.
        let wing = |d: &Self, s: f32, k: f32| [d.at(s, hw * 0.60 * k, under), d.at(s, hw * k, under), d.at(s, hw * k, under - 0.05), d.at(s, hw * 0.60 * k, under - 0.45)];
        for w in st.windows(2) {
            let (a, b) = (ring(self, w[0]), ring(self, w[1]));
            let wings = [-1.0f32, 1.0].map(|k| (wing(self, w[0], k), wing(self, w[1], k)));
            let part = self.cell(w[0]).part(Surface::Concrete);
            part.frustum_capped(&a, &b, w[0] <= 0.0, w[1] >= len, color);
            for (a, b) in wings {
                part.frustum_capped(&a, &b, false, false, color);
            }
        }
    }

    /// Curbs, parapets and railings along both edges; bare walkways by a
    /// railway's track.
    fn edges(&mut self) {
        let (hw, len) = (self.hw(), self.len());
        let look = self.look;
        let way = self.b.crossing.way;
        for sgn in [-1.0f32, 1.0] {
            let side = sgn * (hw - 0.2);
            let st = self.edge_stations();
            for w in st.windows(2) {
                if self.open_at((w[0] + w[1]) * 0.5, side) {
                    continue;
                }
                // The fascia beam along the slab's edge.
                let (a, b) = (self.at(w[0], sgn * (hw + 0.08), 0.08), self.at(w[1], sgn * (hw + 0.08), 0.08));
                self.cell(w[0]).part(Surface::Concrete).slab(a, b, 0.3, 0.62, rgba(mul(look.concrete, 1.05)));
                // A concrete parapet under the rail for traffic, open
                // railings for walkers and along a track.
                let (wall, rail) = match way {
                    RoadKind::Street => (0.62, 1.12),
                    RoadKind::Path => (0.12, 1.2),
                    RoadKind::Rail => (0.2, 1.1),
                };
                let (a, b) = (self.at(w[0], side, wall), self.at(w[1], side, wall));
                self.cell(w[0]).part(Surface::Concrete).slab(a, b, 0.26, wall + DECK_DROP, rgba(mul(look.concrete, 0.94)));
                let (a, b) = (self.at(w[0], side, rail), self.at(w[1], side, rail));
                self.cell(w[0]).part(Surface::Matte).beam(a, b, 0.09, rgba(look.steel));
                let mids: &[f32] = if way == RoadKind::Street { &[0.87] } else { &[0.4, 0.66, 0.92] };
                for &m in mids {
                    let (a, b) = (self.at(w[0], side, m), self.at(w[1], side, m));
                    self.cell(w[0]).lod(Lod::Mid, |g| g.part(Surface::Matte).beam(a, b, 0.045, rgba(look.steel)));
                }
            }
            // Posts.
            let n = (len / 2.4).ceil() as usize;
            for k in 0..=n {
                let s = len * k as f32 / n as f32;
                if self.open_at(s, side) {
                    continue;
                }
                let (a, b) = (self.at(s, side, 0.1), self.at(s, side, if way == RoadKind::Path { 1.2 } else { 1.12 }));
                self.cell(s).lod(Lod::Near, |g| g.part(Surface::Matte).beam(a, b, 0.07, rgba(mul(look.steel, 0.85))));
            }
        }
    }

    /// The steel combs across the road where the deck is cut: at both banks,
    /// over every fourth pier and at the towers.
    fn joints(&mut self) {
        let len = self.len();
        let (hw, steel) = (self.hw() - 0.35, self.look.steel);
        let l = &self.b.layout;
        let mut at = vec![self.clear_of_streets(0.0) + 0.6, self.clear_of_streets(len) - 0.6];
        at.extend(l.piers.iter().copied().step_by(4));
        if matches!(self.b.kind, BridgeKind::Truss | BridgeKind::DeckArch) {
            at.extend(l.mains.iter().skip(1).map(|m| m.0));
        }
        if self.b.crossing.way == RoadKind::Rail {
            return;
        }
        for s in at {
            for (off, w, c) in [(-0.13, 0.1, 0.75), (0.0, 0.14, 0.16), (0.13, 0.1, 0.75)] {
                let p = self.at((s + off).clamp(0.0, len), 0.0, ASPHALT_Y);
                let yaw = self.yaw(s);
                self.cell(s).lod(Lod::Near, |g| g.part(Surface::Matte).boxed(p, Vec3::new(w, 0.03, hw * 2.0), yaw, rgba(mul(steel, c))));
            }
        }
    }

    // ── in the water ────────────────────────────────────────────────────────

    /// A footing at the waterline: a pile cap with pointed ends, its piles
    /// going down to the bed. `along` and `across`: its half sizes.
    fn footing(&mut self, s: f32, along: f32, across: f32) {
        let (p, d) = self.b.point(s);
        let side = Vec2::new(-d.y, d.x);
        let bed = self.bed(p).min(WATER_LEVEL - 1.0);
        let c = self.look.concrete;
        let ring = |grow: f32, y: f32| -> Vec<Vec3> {
            let (a, w) = (along + grow, across + grow);
            [(-a, -w), (0.0, -w - a), (a, -w), (a, w), (0.0, w + a), (-a, w)].iter().map(|(u, v)| {
                let q = p + d * *u + side * *v;
                Vec3::new(q.x, y, q.y)
            }).collect()
        };
        let (top, low) = (WATER_LEVEL + 1.1, WATER_LEVEL - 1.4);
        let tide = WATER_LEVEL + 0.25;
        let g = self.cell(s);
        g.part(Surface::Concrete).frustum_capped(&ring(0.0, tide), &ring(-0.12, top), false, true, rgba(mul(c, 0.9)));
        // Weed and wet up to the tide mark.
        g.part(Surface::Concrete).frustum_capped(&ring(0.02, low), &ring(0.02, tide), true, true, rgba([c[0] * 0.36, c[1] * 0.42, c[2] * 0.34]));
        let n = ((across * 2.0) / 3.2).ceil().max(2.0) as usize;
        for k in 0..n {
            let v = -across + across * 2.0 * (k as f32 + 0.5) / n as f32;
            for u in [-0.55f32, 0.55] {
                let q = p + d * (along * u) + side * v;
                g.part(Surface::Concrete).cylinder_capped(q, 0.5, 0.5, bed - 1.0, low, 8, false, false, rgba(mul(c, 0.5)));
            }
        }
        // Timber fenders where boats rub.
        let yaw = d.y.atan2(d.x);
        g.lod(Lod::Near, |g| {
            for sgn in [-1.0f32, 1.0] {
                for k in 0..4 {
                    let v = -across + across * 2.0 * (k as f32 + 0.5) / 4.0;
                    let q = p + d * (sgn * (along + 0.12)) + side * v;
                    g.part(Surface::Wood).boxed(Vec3::new(q.x, WATER_LEVEL + 0.35, q.y), Vec3::new(0.24, 1.5, 0.3), yaw, rgba([0.23, 0.18, 0.13]));
                }
            }
        });
    }

    fn piers(&mut self) {
        let hw = self.hw();
        for s in self.b.layout.piers.clone() {
            let yaw = self.yaw(s);
            let (p, d) = self.b.point(s);
            let side = Vec2::new(-d.y, d.x);
            let c = self.look.concrete;
            let deep = if self.b.kind == BridgeKind::DeckArch { DECK_DROP + SLAB } else { self.b.depth_at(s) };
            let under = (self.road)(s) - deep - 0.05;
            let base = WATER_LEVEL + 1.0;
            let tall = under - base;
            match self.b.kind {
                BridgeKind::BoxGirder => {
                    // Twin blades under the haunch.
                    let w = hw * 0.46;
                    self.footing(s, 2.6, w + 0.9);
                    for u in [-1.3f32, 1.3] {
                        let q = p + d * u;
                        self.cell(s).part(Surface::Concrete).boxed(Vec3::new(q.x, base + tall * 0.5, q.y), Vec3::new(0.9, tall + 0.3, w * 2.0), yaw, rgba(mul(c, 0.92)));
                    }
                }
                BridgeKind::DeckArch => {
                    // The arches spring from it, a wall stands on up to the deck.
                    let w = hw * 0.8;
                    self.footing(s, 2.2, w + 0.8);
                    self.cell(s).part(Surface::Concrete).boxed(Vec3::new(p.x, base + tall * 0.5, p.y), Vec3::new(1.5, tall + 0.5, w * 2.0), yaw, rgba(mul(c, 0.92)));
                }
                BridgeKind::Truss => {
                    let w = hw + FRAME_OUT;
                    self.footing(s, 2.4, w + 0.4);
                    let ring = |a: f32, v: f32, y: f32| MeshData::rect(p, a, v, yaw, y);
                    self.cell(s).part(Surface::Stone).frustum(&ring(1.7, w + 0.5, base), &ring(1.1, w + 0.2, under + 0.15), rgba(mul(c, 0.95)));
                }
                _ => {
                    // Columns under a crosshead.
                    let head = 1.0f32.min(tall * 0.4);
                    let n = if hw > 9.0 { 3 } else if hw > 3.2 { 2 } else { 1 };
                    self.footing(s, 1.7, (hw * 0.62).max(1.3));
                    let r = if n == 1 { 0.65 } else { 0.72 };
                    for k in 0..n {
                        let v = if n == 1 { 0.0 } else { -hw * 0.58 + hw * 1.16 * k as f32 / (n - 1) as f32 };
                        let q = p + side * v;
                        self.cell(s).part(Surface::Concrete).cylinder_capped(q, r, r, base, under - head + 0.05, 12, false, false, rgba(mul(c, 0.9)));
                    }
                    let ring = |v: f32, y: f32| MeshData::rect(p, 0.85, v, yaw, y);
                    let (lo, mid, hi) = (ring(hw * 0.7, under - head), ring(hw * 0.92, under - head * 0.45), ring(hw * 0.92, under));
                    let part = self.cell(s).part(Surface::Concrete);
                    part.frustum_capped(&lo, &mid, true, false, rgba(mul(c, 0.94)));
                    part.frustum_capped(&mid, &hi, false, true, rgba(mul(c, 0.94)));
                }
            }
            // Bearings between the pier and the deck.
            self.cell(s).lod(Lod::Near, |g| {
                for v in [-0.6f32, 0.0, 0.6] {
                    let q = p + side * (hw * v * 0.75);
                    g.part(Surface::Matte).boxed(Vec3::new(q.x, under + 0.03, q.y), Vec3::new(0.7, 0.16, 0.7), yaw, rgba([0.13, 0.13, 0.14]));
                }
            });
        }
    }

    // ── what makes each kind ────────────────────────────────────────────────

    /// Warren trusses with verticals either side of the deck, braced over
    /// it, portal frames at the ends of each span.
    fn trusses(&mut self) {
        let (hw, h) = (self.hw() + FRAME_OUT, self.b.layout.height);
        let paint = self.look.paint;
        let light = self.b.crossing.way == RoadKind::Path;
        let (chord, web, post) = if light { (0.24, 0.16, 0.12) } else { (0.56, 0.36, 0.28) };
        for (s0, s1) in self.b.layout.mains.clone() {
            let (s0, s1) = (self.clear_of_streets(s0), self.clear_of_streets(s1));
            let n = (((s1 - s0) / (h * 1.05)).round() as usize).max(4) / 2 * 2;
            let s_at = |k: usize| s0 + (s1 - s0) * k as f32 / n as f32;
            let low = -0.55;
            for sgn in [-1.0f32, 1.0] {
                let side = sgn * hw;
                for k in 0..n {
                    let (a, b) = (s_at(k), s_at(k + 1));
                    let (a0, b0) = (self.at(a, side, low), self.at(b, side, low));
                    let (a1, b1) = (self.at(a, side, h), self.at(b, side, h));
                    let g = self.cell(a);
                    let part = g.part(Surface::Matte);
                    part.beam(a0, b0, chord, rgba(paint));
                    // The end posts lean in: the top chord starts a panel in.
                    if k > 0 && k + 1 < n {
                        part.beam(a1, b1, chord, rgba(paint));
                    }
                    let up = k % 2 == 0;
                    part.beam(if up { a0 } else { a1 }, if up { b1 } else { b0 }, if k == 0 || k + 1 == n { chord } else { web }, rgba(mul(paint, 0.95)));
                    if k > 0 {
                        part.beam(a0, a1, post, rgba(mul(paint, 0.92)));
                    }
                    // Gusset plates at the joints.
                    let yaw = self.yaw(a);
                    self.cell(a).lod(Lod::Mid, |g| {
                        let size = Vec3::new(chord * 2.6, chord * 2.2, chord * 0.4);
                        for q in [a0, a1].into_iter().take(if k > 0 { 2 } else { 1 }) {
                            g.part(Surface::Matte).boxed(q, size, yaw, rgba(mul(paint, 0.82)));
                        }
                    });
                }
            }
            // Floor beams under the deck, struts and bracing over it.
            for k in 0..=n {
                let s = s_at(k);
                let (a, b) = (self.at(s, -hw, low - 0.35), self.at(s, hw, low - 0.35));
                self.cell(s).part(Surface::Matte).beam(a, b, if light { 0.2 } else { 0.5 }, rgba(mul(paint, 0.78)));
                if k == 0 || k == n {
                    continue;
                }
                let (a, b) = (self.at(s, -hw, h), self.at(s, hw, h));
                self.cell(s).part(Surface::Matte).beam(a, b, post, rgba(mul(paint, 0.92)));
                if k + 1 < n {
                    let t = s_at(k + 1);
                    let x = [(self.at(s, -hw, h), self.at(t, hw, h)), (self.at(s, hw, h), self.at(t, -hw, h))];
                    self.cell(s).lod(Lod::Mid, |g| {
                        for (a, b) in x {
                            g.part(Surface::Matte).beam(a, b, post * 0.7, rgba(mul(paint, 0.88)));
                        }
                    });
                }
            }
            // The portals: a deep frame over the way in.
            for k in [1, n - 1] {
                let s = s_at(k);
                let drop = if light { 0.35 } else { 1.1 };
                let (a, b) = (self.at(s, -hw, h - drop), self.at(s, hw, h - drop));
                let g = self.cell(s);
                g.part(Surface::Matte).beam(a, b, post, rgba(paint));
                let m = 6;
                for j in 0..m {
                    let (u, v) = (j as f32 / m as f32, (j + 1) as f32 / m as f32);
                    let up = Vec3::Y * drop;
                    let (p, q) = (a.lerp(b, u), a.lerp(b, v));
                    let (p, q) = if j % 2 == 0 { (p, q + up) } else { (p + up, q) };
                    g.lod(Lod::Mid, |g| g.part(Surface::Matte).beam(p, q, post * 0.55, rgba(paint)));
                }
            }
        }
    }

    /// Concrete ribs springing from pier to pier under the deck, columns
    /// standing on them.
    fn deck_arches(&mut self) {
        let hw = self.hw();
        let c = self.look.concrete;
        let ribs: Vec<f32> = if hw > 7.0 { vec![-0.72, 0.0, 0.72] } else { vec![-0.66, 0.66] };
        for (s0, s1) in self.b.layout.mains.clone() {
            let span = s1 - s0;
            // Heights of the ribs, as the sim holds ships to them.
            let rib = |d: &Self, s: f32| d.b.rib(s.clamp(s0 + 0.01, s1 - 0.01)).unwrap_or((0.0, 0.0));
            let w = (hw * 0.16).clamp(0.5, 1.3);
            let st = self.stations(s0, s1, (span / 18.0).max(1.5));
            for &r in &ribs {
                let side = r * hw;
                let ring = |d: &Self, s: f32| {
                    let q = |v: f32, y: f32| {
                        let p = d.at(s, side + v, 0.0);
                        Vec3::new(p.x, y, p.z)
                    };
                    let (top, low) = rib(d, s);
                    [q(-w, top), q(w, top), q(w, low), q(-w, low)]
                };
                for p in st.windows(2) {
                    let (a, b) = (ring(self, p[0]), ring(self, p[1]));
                    self.cell(p[0]).part(Surface::Concrete).frustum_capped(&a, &b, false, false, rgba(mul(c, 0.96)));
                }
                // Columns from the rib up to the deck, where there is room.
                let n = (span / 5.0).round().max(4.0) as usize;
                for k in 1..n {
                    let s = s0 + span * k as f32 / n as f32;
                    let (foot, top) = (rib(self, s).0 - 0.1, (self.road)(s) - DECK_DROP - SLAB);
                    if top - foot < 0.7 {
                        continue;
                    }
                    let (p, yaw) = (self.at(s, side, 0.0), self.yaw(s));
                    self.cell(s).part(Surface::Concrete).boxed(Vec3::new(p.x, (foot + top) * 0.5, p.z), Vec3::new(0.5, top - foot, w * 1.5), yaw, rgba(mul(c, 0.9)));
                }
            }
            // Struts between the ribs.
            for k in 1..8 {
                let s = s0 + span * k as f32 / 8.0;
                let (a, b) = (self.at(s, ribs[0] * hw, 0.0), self.at(s, -ribs[0] * hw, 0.0));
                let (top, low) = rib(self, s);
                let yy = (top + low) * 0.5;
                self.cell(s).lod(Lod::Mid, |g| g.part(Surface::Concrete).beam(Vec3::new(a.x, yy, a.z), Vec3::new(b.x, yy, b.z), 0.45, rgba(mul(c, 0.82))));
            }
        }
    }

    /// Two steel arches over the deck, tied by its edges, hangers between.
    fn tied_arch(&mut self) {
        let Some(&(s0, s1)) = self.b.layout.mains.first() else { return };
        let (s0, s1) = (self.clear_of_streets(s0), self.clear_of_streets(s1));
        let (hw, h) = (self.hw() + FRAME_OUT, self.b.layout.height);
        let span = s1 - s0;
        let look = self.look;
        let paint = look.paint;
        let r = (span / 130.0).clamp(0.32, 1.0);
        let rise = |s: f32| {
            let u = (s - s0) / span;
            h * 4.0 * u * (1.0 - u) - 0.4
        };
        // The arches lean in together a little.
        let lean = |s: f32| hw - (rise(s).max(0.0) * 0.10).min(hw * 0.35);
        let st = self.stations(s0, s1, span / 32.0);
        for sgn in [-1.0f32, 1.0] {
            for w in st.windows(2) {
                let ring = |d: &Self, s: f32| {
                    let (v, y) = (sgn * lean(s), rise(s));
                    [d.at(s, v - r * 0.7, y + r), d.at(s, v + r * 0.7, y + r), d.at(s, v + r * 0.7, y - r), d.at(s, v - r * 0.7, y - r)]
                };
                let (a, b) = (ring(self, w[0]), ring(self, w[1]));
                self.cell(w[0]).part(Surface::Matte).frustum_capped(&a, &b, w[0] <= s0, w[1] >= s1, rgba(paint));
            }
            // The tie along the deck's edge.
            self.bar_along(s0, s1, sgn * hw, 0.05, 0.5, 1.4, Surface::Matte, mul(paint, 0.92));
            // Hangers, crossed as a net.
            let n = (span / 7.0).round().max(4.0) as usize;
            let lead = span / n as f32 * 0.75;
            for k in 1..n {
                let s = s0 + span * k as f32 / n as f32;
                for t in [s - lead, s + lead] {
                    let t = t.clamp(s0 + 1.0, s1 - 1.0);
                    if rise(t) < 1.5 {
                        continue;
                    }
                    let (a, b) = (self.at(s, sgn * hw, 0.0), self.at(t, sgn * lean(t), rise(t) - r));
                    self.cell(s).part(Surface::Matte).tube_capped(a, b, 0.06, 5, false, false, rgba(look.cable));
                }
                let (p, yaw) = (self.at(s, sgn * hw, 0.15), self.yaw(s));
                self.cell(s).lod(Lod::Near, |g| g.part(Surface::Matte).boxed(p, Vec3::new(0.35, 0.5, 0.3), yaw, rgba(mul(paint, 0.7))));
            }
            // Its feet on the pier or the bank.
            for s in [s0, s1] {
                let (p, yaw) = (self.at(s, sgn * hw, -0.9), self.yaw(s));
                self.cell(s).part(Surface::Concrete).boxed(p, Vec3::new(2.6, 1.6, 1.5), yaw, rgba(mul(look.concrete, 0.92)));
            }
        }
        // Braces between the arches where trucks clear them.
        let n = (span / 14.0).round().max(3.0) as usize;
        let tops: Vec<f32> = (1..n).map(|k| s0 + span * k as f32 / n as f32).filter(|s| rise(*s) > 6.5).collect();
        for (k, &s) in tops.iter().enumerate() {
            let (a, b) = (self.at(s, -lean(s), rise(s)), self.at(s, lean(s), rise(s)));
            self.cell(s).part(Surface::Matte).tube_capped(a, b, r * 0.45, 8, false, false, rgba(mul(paint, 0.95)));
            if let Some(&t) = tops.get(k + 1) {
                let x = [(a, self.at(t, lean(t), rise(t))), (b, self.at(t, -lean(t), rise(t)))];
                self.cell(s).lod(Lod::Mid, |g| {
                    for (a, b) in x {
                        g.part(Surface::Matte).tube_capped(a, b, r * 0.28, 6, false, false, rgba(mul(paint, 0.9)));
                    }
                });
            }
        }
    }

    /// A tower's two legs from its footing past the deck, `lean` from
    /// their stance at the deck to the top, with cross beams at `beams`
    /// (shares of the height over the deck), and one under the deck.
    fn tower(&mut self, s: f32, top_side: f32, w: f32, beams: &[f32], concrete: bool) {
        let (hw, h) = (self.hw() + FRAME_OUT + w * 0.5, self.b.layout.height);
        let yaw = self.yaw(s);
        let (surface, color) = if concrete { (Surface::Concrete, mul(self.look.concrete, 1.08)) } else { (Surface::Matte, self.look.paint) };
        let road = (self.road)(s);
        let base = WATER_LEVEL + 1.0;
        let foot_side = hw + (road - base) * 0.05;
        self.footing(s, self.b.layout.tower_footing(), foot_side + w);
        let (p, d) = self.b.point(s);
        let across = Vec2::new(-d.y, d.x);
        let leg = |v: f32, y: f32, k: f32| MeshData::rect(p + across * v, w * 0.62 * k, w * 0.5 * k, yaw, y);
        let side_at = |u: f32| hw + (top_side - hw) * u;
        for sgn in [-1.0f32, 1.0] {
            let rings = [leg(sgn * foot_side, base, 1.25), leg(sgn * hw, road, 1.0), leg(sgn * side_at(0.55), road + h * 0.55, 0.88), leg(sgn * top_side, road + h, 0.72)];
            let part = self.cell(s).part(surface);
            for k in 0..3 {
                part.frustum_capped(&rings[k], &rings[k + 1], k == 0, k == 2, rgba(color));
            }
            // A ladder up the leg and its door.
            let (a, b) = (self.at(s, sgn * (hw + w * 0.55), 0.0), self.at(s, sgn * (side_at(0.5) + w * 0.5), h * 0.5));
            let (door, steel) = (self.at(s, sgn * (hw - w * 0.52), 1.15), self.look.steel);
            self.cell(s).lod(Lod::Near, |g| {
                let off = Vec3::new(d.x, 0.0, d.y) * 0.22;
                g.part(Surface::Matte).beam(a - off, b - off, 0.06, rgba(steel));
                g.part(Surface::Matte).beam(a + off, b + off, 0.06, rgba(steel));
                let n = (a.distance(b) / 0.4) as usize;
                for k in 0..n {
                    let q = a.lerp(b, k as f32 / n as f32);
                    g.part(Surface::Matte).beam(q - off, q + off, 0.03, rgba(steel));
                }
                g.part(Surface::Matte).boxed(door, Vec3::new(0.95, 2.1, 0.08), yaw, rgba([0.16, 0.19, 0.2]));
            });
        }
        // Under the deck, and over it.
        let under = road - self.b.depth_at(s) - 0.7;
        self.cell(s).part(surface).boxed(Vec3::new(p.x, under, p.y), Vec3::new(w * 0.9, 1.3, hw * 2.0), yaw, rgba(mul(color, 0.92)));
        for &u in beams {
            let v = side_at(u);
            let deep = w * 0.75;
            self.cell(s).part(surface).boxed(Vec3::new(p.x, road + h * u, p.y), Vec3::new(w * 0.66, deep, v * 2.0), yaw, rgba(mul(color, 0.96)));
        }
        // Red lamps for aircraft on the tops, neon up the outer faces.
        let look = self.look;
        for sgn in [-1.0f32, 1.0] {
            let tip = self.at(s, sgn * top_side, h + 0.35);
            let g = self.cell(s);
            g.part(Surface::Glow).boxed(tip, Vec3::splat(0.8), yaw, rgba(mul(look.beacon, 2.0)));
            let n = 5;
            for k in 0..n {
                let (u0, u1) = (0.06 + 0.9 * k as f32 / n as f32, 0.06 + 0.9 * (k as f32 + 0.86) / n as f32);
                for face in [-1.0f32, 1.0] {
                    let q = |u: f32| {
                        let shrink = if u < 0.55 { 1.0 - 0.12 * u / 0.55 } else { 0.88 - 0.16 * (u - 0.55) / 0.45 };
                        let at = p + across * (sgn * side_at(u)) + d * (face * (w * 0.62 * shrink + 0.05));
                        Vec3::new(at.x, road + h * u, at.y)
                    };
                    let (a, b) = (q(u0), q(u1));
                    self.cells_glow(s).beam(a, b, (w * 0.16).clamp(0.16, 0.5), rgba(look.neon));
                }
            }
        }
    }

    fn cells_glow(&mut self, s: f32) -> &mut MeshData {
        self.cell(s).part(Surface::Glow)
    }

    /// A tower or two with their stays fanning down to the deck's edges.
    fn stays(&mut self) {
        let (hw, h, len) = (self.hw() + FRAME_OUT, self.b.layout.height, self.len());
        let w = self.b.layout.leg;
        let top = (hw * 0.28).max(w * 0.55);
        let towers = self.b.layout.towers.clone();
        let concrete = self.look.concrete;
        let banks = [self.clear_of_streets(0.0) + 2.0, self.clear_of_streets(len) - 2.0];
        for &t in &towers {
            self.tower(t, top, w, &[0.52], true);
            // The head the stays are held in.
            let (p, yaw) = (self.b.point(t).0, self.yaw(t));
            let road = (self.road)(t);
            self.cell(t).part(Surface::Concrete).boxed(Vec3::new(p.x, road + h * 0.82, p.y), Vec3::new(w * 0.9, h * 0.34, top * 1.4), yaw, rgba(mul(concrete, 1.05)));
            let to_mid = if towers.len() == 2 { (len * 0.5 - t).abs() } else { t.min(len - t) };
            for dir in [-1.0f32, 1.0] {
                // Toward mid-span, or back to the bank.
                let inward = towers.len() == 2 && (dir > 0.0) == (t < len * 0.5);
                let reach = if inward { to_mid - 3.0 } else if dir < 0.0 { t - banks[0] } else { banks[1] - t };
                let n = (reach / 11.0).round().clamp(4.0, 40.0) as usize;
                for k in 1..=n {
                    let f = k as f32 / n as f32;
                    let s = t + dir * (w + (reach - w) * f);
                    let up = h * (0.60 + 0.37 * f);
                    for sgn in [-1.0f32, 1.0] {
                        let u = up / h;
                        let v = sgn * (hw + w * 0.5 + (top - hw - w * 0.5) * u);
                        let (a, b) = (self.at(s, sgn * hw, -0.1), self.at(t + dir * w * 0.45, v, (up / 1.0) + (self.road)(t) - (self.road)(t + dir * w * 0.45)));
                        let (look, yaw) = (self.look, self.yaw(s));
                        // Half of each stay in the cell at either end.
                        let m = a.lerp(b, 0.5);
                        self.cell(s).part(Surface::Matte).tube_capped(a, m, 0.09, 5, false, false, rgba(mul(look.cable, 1.25)));
                        self.cell(t).part(Surface::Matte).tube_capped(m, b, 0.09, 5, false, false, rgba(mul(look.cable, 1.25)));
                        // Its anchor on the deck's edge and the damper on it.
                        let along = (b - a).normalize_or_zero();
                        self.cell(s).lod(Lod::Near, |g| {
                            g.part(Surface::Matte).boxed(a, Vec3::new(0.7, 0.5, 0.45), yaw, rgba(mul(look.paint, 0.75)));
                            g.part(Surface::Matte).tube(a, a + along * 2.2, 0.16, 8, rgba(look.steel));
                        });
                        // A bulb on each stay over the heads of the walkers,
                        // and a string of them up the longest.
                        self.cell(s).part(Surface::Glow).boxed(a + along * 6.0, Vec3::splat(0.2), 0.0, rgba(look.bulbs));
                        if k == n {
                            let m = (a.distance(b) / 11.0) as usize;
                            for j in 1..m {
                                let q = a.lerp(b, j as f32 / m as f32);
                                self.cell(if j * 2 < m { s } else { t }).part(Surface::Glow).boxed(q + Vec3::Y * 0.25, Vec3::splat(0.34), 0.0, rgba(look.bulbs));
                            }
                        }
                    }
                }
            }
        }
    }

    /// Portal towers, main cables over them down to the anchorages, and
    /// hangers from the cables to the deck.
    fn suspension(&mut self) {
        let (hw, h, len) = (self.hw() + FRAME_OUT, self.b.layout.height, self.len());
        let w = self.b.layout.leg;
        let side = hw + w * 0.5;
        let towers = self.b.layout.towers.clone();
        let [t0, t1] = towers[..] else { return };
        for t in [t0, t1] {
            let beams: &[f32] = if h > 40.0 { &[0.36, 0.68, 0.96] } else { &[0.55, 0.95] };
            self.tower(t, side * 0.97, w, beams, false);
        }
        // The cable's height over the road: from an anchorage up to the
        // tower's saddle, down to just over the deck at mid-span.
        let low = 2.4;
        // The anchorages: a great block on either side of the road's end,
        // on the bank or, where a lot or another street has that ground,
        // as far out toward the water as it takes to stand clear.
        let blocks = [0.0, len].map(|s| {
            let inward = if s == 0.0 { 1.0 } else { -1.0 };
            let at = |back: f32| {
                let (p, d) = self.b.point(s);
                // Under the cable, and clear of the sidewalk.
                let out = (side + 1.0).max(self.hw() + ANCHOR.1 + 0.1);
                [-1.0f32, 1.0].map(|sgn| p + d.perp() * (sgn * out) + d * (inward * back))
            };
            let clear = |back: &f32| at(*back).iter().all(|q| !self.taken(&self.block(*q, s)));
            let back = (0..).map(|k| k as f32 * 4.0 - 5.0).take_while(|b| *b < t0 * 0.5).find(clear).unwrap_or(-5.0);
            (s, inward, back, at(back))
        });
        let (a0, a1) = (blocks[0].2 + 5.0, len - blocks[1].2 - 5.0);
        let cable = |s: f32| -> f32 {
            if s < t0 {
                let u = (s - a0) / (t0 - a0);
                0.6 + (h - 0.6) * u - 0.05 * (t0 - a0) * u * (1.0 - u)
            } else if s > t1 {
                let u = (a1 - s) / (a1 - t1);
                0.6 + (h - 0.6) * u - 0.05 * (a1 - t1) * u * (1.0 - u)
            } else {
                let u = (s - t0) / (t1 - t0) * 2.0 - 1.0;
                low + (h - low) * u * u
            }
        };
        let r = (len / 1800.0).clamp(0.16, 0.5);
        let look = self.look;
        for sgn in [-1.0f32, 1.0] {
            let v = sgn * side;
            for (s0, s1) in [(a0, t0), (t0, t1), (t1, a1)] {
                let st = self.stations(s0, s1, ((s1 - s0) / 28.0).clamp(4.0, 16.0));
                for w2 in st.windows(2) {
                    let (a, b) = (self.at(w2[0], v, cable(w2[0])), self.at(w2[1], v, cable(w2[1])));
                    self.cell(w2[0]).part(Surface::Matte).tube_capped(a, b, r, 8, false, false, rgba(look.cable));
                    // The hand ropes over the cable's catwalk.
                    self.cell(w2[0]).lod(Lod::Near, |g| g.part(Surface::Matte).beam(a + Vec3::Y * (r + 1.0), b + Vec3::Y * (r + 1.0), 0.03, rgba(look.steel)));
                }
            }
            let n = (len / 9.0).round() as usize;
            for k in 1..n {
                let s = len * k as f32 / n as f32;
                if (s - t0).abs() < w + 2.0 || (s - t1).abs() < w + 2.0 || s < a0 + 1.0 || s > a1 - 1.0 {
                    continue;
                }
                let up = cable(s);
                let (a, b) = (self.at(s, v, -0.3), self.at(s, v, up));
                let yaw = self.yaw(s);
                if up > 1.2 {
                    let off = Vec3::new(self.dir(s).x, 0.0, self.dir(s).y) * 0.16;
                    let part = self.cell(s).part(Surface::Matte);
                    part.tube_capped(a - off, b - off, 0.045, 4, false, false, rgba(look.cable));
                    part.tube_capped(a + off, b + off, 0.045, 4, false, false, rgba(look.cable));
                    self.cell(s).lod(Lod::Near, |g| {
                        g.part(Surface::Matte).boxed(b, Vec3::new(0.8, r * 2.6, r * 2.6), yaw, rgba(mul(look.paint, 0.8)));
                        g.part(Surface::Matte).boxed(a + Vec3::Y * 0.15, Vec3::new(0.7, 0.55, 0.5), yaw, rgba(mul(look.paint, 0.8)));
                    });
                }
                // The necklace of bulbs along the cable.
                self.cells_glow(s).boxed(b + Vec3::Y * (r + 0.32), Vec3::splat((len / 1500.0).clamp(0.3, 0.75)), yaw, rgba(look.bulbs));
            }
            // Outriggers the hangers hold the deck by.
            let out = self.hw() + outrigger_edge(w);
            self.bar_along(0.0, len, sgn * (hw - 0.35 + out) * 0.5, -0.25, out - hw + 0.35, 0.35, Surface::Matte, mul(look.paint, 0.85));
        }
        for (s, inward, back, at) in blocks {
            let (d, yaw, top) = (self.dir(s), self.yaw(s), (self.road)(s + inward * back.max(0.0)) + 1.3);
            for q in at {
                let foot = self.block(q, s).iter().map(|c| self.bed(*c)).fold(f32::INFINITY, f32::min) - 1.0;
                let part = self.cell(s).part(Surface::Concrete);
                part.frustum(&MeshData::rect(q, ANCHOR.0, ANCHOR.1, yaw, foot), &MeshData::rect(q + d * (inward * 1.2), 5.2, 1.7, yaw, top), rgba(mul(look.concrete, 0.96)));
            }
        }
    }

    // ── lights ──────────────────────────────────────────────────────────────

    /// Bulbs along an arch or a truss's top, a lit line under the deck's
    /// edges of the landmark kinds, and the lights ships steer by: green
    /// over the middle of the widest opening, red on its piers.
    fn lights(&mut self) {
        let (len, hw, look) = (self.len(), self.hw(), self.look);
        let l = self.b.layout.clone();
        if !self.b.kind.simple() {
            for sgn in [-1.0f32, 1.0] {
                let st = self.along(0.0, len, self.step());
                for w in st.windows(2) {
                    // (Outside the arch's tie or the outriggers where those
                    // cover the edge.)
                    let tied = self.b.kind == BridgeKind::TiedArch && l.mains.iter().any(|m| w[1] > m.0 && w[0] < m.1);
                    let out = if tied { FRAME_OUT + 0.32 } else if self.b.kind == BridgeKind::Suspension { outrigger_edge(l.leg) + 0.08 } else { 0.26 };
                    let (a, b) = (self.at(w[0], sgn * (hw + out), -0.34), self.at(w[1], sgn * (hw + out), -0.34));
                    self.cells_glow(w[0]).beam(a, b, 0.14, rgba(look.neon));
                }
            }
        }
        if let (BridgeKind::TiedArch, Some(&(s0, s1))) = (self.b.kind, l.mains.first()) {
            let n = ((s1 - s0) / 5.0).round().max(4.0) as usize;
            for k in 1..n {
                let u = k as f32 / n as f32;
                let up = l.height * 4.0 * u * (1.0 - u) - 0.4;
                let v = hw + FRAME_OUT - (up.max(0.0) * 0.10).min((hw + FRAME_OUT) * 0.35);
                let r = ((s1 - s0) / 130.0).clamp(0.32, 1.0);
                for sgn in [-1.0f32, 1.0] {
                    let p = self.at(s0 + (s1 - s0) * u, sgn * (v + r * 0.8), up);
                    self.cells_glow(s0 + (s1 - s0) * u).boxed(p, Vec3::splat(0.42), 0.0, rgba(look.bulbs));
                }
            }
        }
        if self.b.kind == BridgeKind::Truss {
            for &(s0, s1) in &l.mains {
                let n = ((s1 - s0) / 9.0).round().max(3.0) as usize;
                for k in 1..n {
                    let s = s0 + (s1 - s0) * k as f32 / n as f32;
                    for sgn in [-1.0f32, 1.0] {
                        let p = self.at(s, sgn * (hw + FRAME_OUT + 0.35), l.height - 0.1);
                        self.cells_glow(s).boxed(p, Vec3::splat(0.3), 0.0, rgba(mul(look.bulbs, 0.8)));
                    }
                }
            }
        }
        let mut stops: Vec<f32> = l.piers.iter().chain(&l.towers).copied().chain([0.0, len]).collect();
        stops.sort_by(f32::total_cmp);
        let Some(w) = stops.windows(2).max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0]))).map(|w| [w[0], w[1]]) else { return };
        if len < 40.0 {
            return;
        }
        for sgn in [-1.0f32, 1.0] {
            let mid = (w[0] + w[1]) * 0.5;
            let p = self.at(mid, sgn * (hw + 0.3), -0.75);
            self.cells_glow(mid).boxed(p, Vec3::splat(0.32), 0.0, rgba([0.2, 1.8, 0.5]));
            for s in w {
                if s > 0.0 && s < len {
                    let q = self.at(s, sgn * (hw + 0.6), 0.0);
                    self.cells_glow(s).boxed(Vec3::new(q.x, WATER_LEVEL + 2.4, q.z), Vec3::splat(0.3), 0.0, rgba(mul(look.beacon, 0.8)));
                }
            }
        }
    }

    /// An abutment at each end on the bank, unless another bridge goes on
    /// from there.
    fn banks(&mut self) {
        let (hw, roads) = (self.hw(), self.roads);
        for (s, n) in [(0.0, self.b.nodes[0]), (self.len(), self.b.nodes[self.b.nodes.len() - 1])] {
            // (Raised over land too: its deck goes on, with no bank to stand on.)
            if roads.node(n).segments.iter().any(|&o| roads.segment(o).alive && roads.segment(o).bridge && !self.b.pieces.iter().any(|p| p.0 == o)) {
                continue;
            }
            let (p, d) = self.b.point(s);
            let out = if s == 0.0 { d } else { -d };
            let (z, ground, concrete) = ((self.road)(s), self.bed(p).max(WATER_LEVEL - 1.0), self.look.concrete);
            let own = self.b.pieces[if s == 0.0 { 0 } else { self.b.pieces.len() - 1 }].0;
            let world = self.world;
            let street = |q: Vec2| crate::terrain::other_way_surface(world, own, &[], q);
            crate::terrain::abutment(self.cell(s), p, out, z, hw, ground, &street, concrete);
        }
    }
}

/// [interchange] A ramp leaving (or joining) a highway on a bridge: deck
/// under the gore between the two, which used to be a thin asphalt sheet
/// over the water.
fn gore_decks(world: &World, g: &mut Geometry, concrete: [f32; 3]) {
    let roads = &world.roads;
    let z_of = |n: NodeId| world.road_z.get(n.0 as usize).copied().unwrap_or(0.0);
    for (sid, seg) in roads.alive_segments().filter(|(_, s)| s.bridge && !s.viaduct && s.ramp) {
        let (a, b) = roads.segment_points(sid);
        let dir = (b - a).normalize_or_zero();
        let len = a.distance(b);
        for (n, far, p, out) in [(seg.a, seg.b, a, dir), (seg.b, seg.a, b, -dir)] {
            let Some(h) = roads.node(n).segments.iter().copied().find(|&o| o != sid && roads.segment(o).alive && roads.segment(o).is_highway() && roads.segment(o).bridge) else { continue };
            let (h0, h1) = roads.segment_points(h);
            let hd = if h0.distance(p) < h1.distance(p) { (h1 - h0).normalize_or_zero() } else { (h0 - h1).normalize_or_zero() };
            let run = len.min(40.0);
            let z0 = z_of(n);
            let z1 = z0 + (z_of(far) - z0) * (run / len.max(1e-3));
            let mut s = 0.0f32;
            while s < run {
                let r = p + out * (s + 2.0);
                let q = p + hd * (r - p).dot(hd);
                let gap = r.distance(q);
                if gap > 0.5 {
                    let mid = (r + q) * 0.5;
                    let z = z0 + (z1 - z0) * (s + 2.0) / run.max(1e-3) - DECK_DROP;
                    g.part(Surface::Concrete).boxed(Vec3::new(mid.x, z - 0.7, mid.y), Vec3::new(4.2, 1.4, gap), hd.y.atan2(hd.x), rgba(concrete));
                }
                s += 4.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_sim::landscape::{LandscapeParams, LandscapePreset};
    use nd_sim::{Gesture, WorldConfig};

    /// The parapets' vertices of `geo` (their tops, between the deck and
    /// the rail).
    fn over(world: &World, from: u64) -> Vec<Vec2> {
        let pal = Palette::default();
        let b = world.bridges.spans.iter().find(|b| b.way == Some(from)).expect("a bridge");
        let road = |s: f32| b.deck(s, &world.roads, &world.road_z, &world.road_inner);
        let cells = bridge(world, b, &world.roads, &road, &pal);
        let deck = road(b.len() * 0.5);
        cells.iter().flat_map(|g| g.parts[Surface::Matte.index()].positions.iter()).filter(|p| p[1] > deck + 0.9 && p[1] < deck + 1.4).map(|p| Vec2::new(p[0], p[2])).collect()
    }

    /// A road joined to another out over the water, with a sharp bend of
    /// its own: neither's railing crosses the other's deck, and along the
    /// bend the railing keeps to the deck's edge (it cut the corner).
    #[test]
    fn railings_keep_off_a_joining_deck_and_follow_a_bend() {
        let mut w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::Coast, 3), ..WorldConfig::default() });
        // Open sea with nothing on it.
        let sea = (-14..14)
            .flat_map(|x| (-14..14).map(move |y| Vec2::new(x as f32 * 100.0, y as f32 * 100.0)))
            .find(|c| (0..36).all(|k| w.landscape.is_water(*c + Vec2::from_angle(k as f32 * 0.1745) * 260.0)) && w.landscape.is_water(*c) && w.roads.segments_near(*c, 320.0).is_empty())
            .expect("open sea");
        let main = w.add_road(&[sea + Vec2::new(-200.0, 0.0), sea + Vec2::new(200.0, 0.0)], 1, 1);
        let side = w.add_road(&[sea, sea + Vec2::new(0.0, 100.0), sea + Vec2::new(90.0, 140.0)], 1, 1);
        assert!(matches!(w.gesture(side), Some(Gesture::Road { .. })));
        let hw = w.bridges.spans.iter().find(|b| b.way == Some(main.0)).unwrap().crossing.hw;
        // The street's own railings are at y = +-(hw - 0.2): none across the
        // joining road's mouth.
        let mouth = over(&w, main.0).into_iter().filter(|p| p.y > sea.y && (p.x - sea.x).abs() < hw - 1.5).count();
        assert_eq!(mouth, 0, "a railing across the junction");
        let rails = over(&w, side.0);
        assert!(!rails.is_empty() && rails.iter().all(|p| p.y > sea.y + hw - 1.5), "the side road's railing stands on the main road's deck");
        let line = [sea, sea + Vec2::new(0.0, 100.0), sea + Vec2::new(90.0, 140.0)];
        for p in rails {
            let d = nd_sim::geom::distance_to_polyline(p, &line);
            assert!(d > hw - 0.8, "the railing cuts onto the deck at the bend: {d:.1} m from the middle of {hw:.1}");
        }
    }

    /// [r45-raised] Where another street meets a bridge's end on the bank, no
    /// railing and no wall of the bridge stands in its lanes (they ran on to
    /// the middle of the junction).
    #[test]
    fn a_street_that_meets_a_bridges_end_is_open_to_it() {
        let (mut w, a, b) = nd_sim::testkit::strait(420.0, 900.0);
        let road = |points: Vec<Vec2>| Gesture::Road { points, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None };
        let id = w.add_gesture(road(vec![a, b]));
        w.implement();
        let span = |w: &World| w.bridges.spans.iter().find(|s| s.way == Some(id.0)).expect("a bridge").clone();
        let (bank, d) = span(&w).point(0.0);
        let side = Vec2::from_angle(2.1).rotate(d);
        // What of it stands in the lanes of a street that leaves its end that way.
        let in_the_way = |w: &World| {
            let b = span(w);
            let deck = b.deck(0.0, &w.roads, &w.road_z, &w.road_inner);
            let on = |p: &[f32; 3]| {
                let q = Vec2::new(p[0], p[2]) - bank;
                q.length() < 30.0 && q.dot(side) > 0.0 && q.perp_dot(side).abs() < 4.7 && (0.2..3.0).contains(&(p[1] - deck))
            };
            drawn(w, &b).iter().flat_map(|g| g.iter()).flat_map(|(_, m)| m.positions.iter()).filter(|p| on(p)).count()
        };
        assert!(in_the_way(&w) > 0, "its railing begins there: else this proves nothing");
        w.add_gesture(road(vec![bank, bank + side * 160.0]));
        w.implement();
        let node = span(&w).nodes[0];
        assert!(w.roads.node(node).pos.distance(bank) < 1.0 && w.roads.street_degree(node) == 3, "a junction at the bridge's end");
        assert_eq!(in_the_way(&w), 0, "corners of the bridge in the lanes of the street beside it");
    }

    /// [r45-raised] And where that street goes downhill from there, nothing of
    /// the bridge's deck lies over its lanes (the deck's square corner stood up
    /// to 70 cm out of them). At its far end and in the middle it stays level.
    #[test]
    fn a_street_that_falls_away_from_a_bridges_end_runs_over_its_deck() {
        let mut tried = 0;
        for kind in BridgeKind::ALL {
            let (mut w, a, b) = nd_sim::testkit::strait(420.0, 900.0);
            let road = |points: Vec<Vec2>| Gesture::Road { points, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None };
            let id = w.add_gesture(road(vec![a, b]));
            w.set_way_bridge(id, kind).expect("picked");
            w.implement();
            let span = |w: &World| w.bridges.spans.iter().find(|s| s.way == Some(id.0)).expect("a bridge").clone();
            let (bank, d) = span(&w).point(0.0);
            let side = Vec2::from_angle(2.1).rotate(d);
            w.add_gesture(road(vec![bank, bank + side * 160.0]));
            w.implement();
            let sp = span(&w);
            if sp.kind != kind {
                // (No bridge of this kind reaches across.)
                continue;
            }
            tried += 1;
            let node = sp.nodes[0];
            let leaves = |o: SegmentId| {
                let s = w.roads.segment(o);
                (w.roads.node(if s.a == node { s.b } else { s.a }).pos - bank).normalize_or_zero()
            };
            let street = w.roads.node(node).segments.iter().copied().find(|&o| w.roads.segment(o).alive && leaves(o).dot(side) > 0.99).expect("the street beside it");
            let (p, q) = w.roads.segment_points(street);
            let len = p.distance(q);
            // (A junction lies level a little way out, where there is room for that.
            // Here there is none: the street falls by a tenth right from the deck.)
            let (from_b, z) = (w.roads.segment(street).b == node, w.road_z[node.0 as usize]);
            let mut falls: Vec<(f32, f32)> = (1..10).map(|k| k as f32 * 4.0).map(|s| (if from_b { 1.0 - s / len } else { s / len }, z - s * 0.1)).collect();
            falls.sort_by(|a, b| a.0.total_cmp(&b.0));
            w.road_inner[street.0 as usize] = falls;
            let height = |at: Vec2| w.road_height(street, nd_sim::roads::project_on_segment(at, p, q).0);
            let deck = sp.deck(0.0, &w.roads, &w.road_z, &w.road_inner);
            assert!(height(bank + side * 8.0) < deck - 0.3, "it falls away from the deck at {deck:.2}: {:.2} after 8 m of {len:.0}", height(bank + side * 8.0));
            let tris: Vec<[Vec3; 3]> = drawn(&w, &sp)
                .iter()
                .flat_map(|g| g.iter())
                .flat_map(|(_, m)| m.indices.chunks_exact(3).map(|t| [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]))).collect::<Vec<_>>())
                .filter(|t| [bank, sp.point(sp.len() * 0.5).0].iter().any(|at| t.iter().any(|v| Vec2::new(v.x, v.z).distance(*at) < 60.0)))
                .collect();
            // The highest of it over a place (what stands upright aside).
            let over = |at: Vec2| {
                let on = |t: &[Vec3; 3]| {
                    let [u, v, w] = t.map(|c| Vec2::new(c.x, c.z) - at);
                    let k = [v.perp_dot(w), w.perp_dot(u), u.perp_dot(v)];
                    let sum: f32 = k.iter().sum();
                    (sum.abs() > 1e-4 && k.iter().all(|x| x / sum >= 0.0)).then(|| (k[0] * t[0].y + k[1] * t[1].y + k[2] * t[2].y) / sum)
                };
                tris.iter().filter_map(on).filter(|y| *y < sp.top() + 0.5).fold(f32::MIN, f32::max)
            };
            let mut worst = (0.0f32, bank, 0);
            for i in 0..=40 {
                for j in -9..=9 {
                    let at = bank + side * i as f32 * 0.5 + side.perp() * j as f32 * 0.5;
                    let out = over(at) - (height(at) + ASPHALT_Y);
                    if out > 0.0 {
                        worst = (worst.0.max(out), if out > worst.0 { at } else { worst.1 }, worst.2 + 1);
                    }
                }
            }
            assert_eq!(worst.2, 0, "{kind:?}: the bridge stands up to {:.2} m out of the street's lanes, at {:?} (its end at {bank:?})", worst.0, worst.1);
            // (And only that corner of it bends down.)
            let across = Vec2::new(-d.y, d.x) * sp.crossing.hw * 0.8;
            for s in [DIP_REACH + 4.0, sp.len() * 0.5] {
                let (at, _) = sp.point(s);
                for p in [at - across, at + across] {
                    let gap = sp.deck(s, &w.roads, &w.road_z, &w.road_inner) - over(p);
                    assert!((0.0..0.12).contains(&gap), "{kind:?}: its slab lies {gap:.2} m under its road, {s:.0} m along");
                }
            }
        }
        assert!(tried >= 5, "{tried} kinds of bridge reach across: else this proves little");
    }

    /// A suspension bridge over a strait, its approach streets on both banks.
    fn suspension() -> (World, BridgeSpan) {
        let (mut w, a, b) = nd_sim::testkit::strait(420.0, 900.0);
        let id = w.add_gesture(Gesture::Road { points: vec![a, b], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        w.set_way_bridge(id, BridgeKind::Suspension).expect("picked");
        w.implement();
        let span = w.bridges.spans.iter().find(|s| s.way == Some(id.0)).expect("a bridge").clone();
        assert_eq!(span.kind, BridgeKind::Suspension);
        (w, span)
    }

    fn drawn(w: &World, b: &BridgeSpan) -> Vec<Geometry> {
        bridge(w, b, &w.roads, &|s: f32| b.deck(s, &w.roads, &w.road_z, &w.road_inner), &Palette::default())
    }

    /// The great blocks the main cables end in stand clear of the land cut
    /// for lots beside the approach, at both ends (one stood in a building
    /// site on Harvey's Hong Kong, its cable through the hoarding).
    #[test]
    fn anchor_blocks_stand_on_nobodys_ground() {
        let (w, b) = suspension();
        let inside = |p: Vec2, poly: &[Vec2]| nd_sim::geom::point_in_polygon(p, poly) && nd_sim::geom::distance_to_outline(p, poly) > 0.8;
        let parcels: Vec<&Vec<Vec2>> = w.parcels.parcels.iter().map(|p| &p.polygon).collect();
        // There is such land right where they would stand by themselves.
        let (p, d) = b.point(0.0);
        let beside = [-1.0f32, 1.0].map(|k| p - d * 5.0 + d.perp() * (k * (b.crossing.hw + 3.5)));
        assert!(beside.iter().any(|q| parcels.iter().any(|o| inside(*q, o))), "no lot beside the abutment: this proves nothing");
        let blocks: Vec<Vec2> = drawn(&w, &b).iter().flat_map(|g| g.parts[Surface::Concrete.index()].positions.iter()).map(|p| Vec2::new(p[0], p[2])).collect();
        let on_lots = blocks.iter().filter(|q| parcels.iter().any(|o| inside(**q, o))).count();
        assert_eq!(on_lots, 0, "{on_lots} corners of concrete stand on lots");
    }

    /// The lit line along the deck's edge shows on a suspension bridge: it
    /// lies outside everything else at its height (it was inside the bar the
    /// hangers hold the deck by).
    #[test]
    fn the_lit_edge_of_a_suspension_bridge_is_not_covered() {
        let (w, b) = suspension();
        let mid = b.len() * 0.5;
        let (at, d) = b.point(mid);
        let deck = b.profile(mid);
        let widest = |surface: Surface| -> f32 {
            let cells = drawn(&w, &b);
            let near = cells.iter().flat_map(|g| g.parts[surface.index()].positions.iter()).filter(|p| p[1] > deck - 0.75 && p[1] < deck - 0.15);
            near.map(|p| Vec2::new(p[0], p[2]) - at).filter(|v| v.dot(d).abs() < 40.0).map(|v| v.dot(d.perp())).fold(0.0, f32::max)
        };
        let (glow, steel) = (widest(Surface::Glow), widest(Surface::Matte));
        assert!(steel > b.crossing.hw && glow > steel + 0.05, "the light reaches {glow:.2} m out, the steel {steel:.2} m");
    }
}
