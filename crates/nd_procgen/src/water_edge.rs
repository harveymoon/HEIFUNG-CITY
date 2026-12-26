//! [r15-water] The water's edge drawn where the sim puts it.
//!
//! The sim's water is exact (`Landscape::is_water`: a river's centreline and
//! width, a lake's or the sea's outline), but the renderer draws the ground
//! as a height field of 8 m cells (`terrain::LandscapeTiles`) and the water
//! as one flat sheet at `WATER_LEVEL` under it. Where the bank stands high
//! (a town raised to its bridges' decks, a quay street on fill) a cell
//! running from the bank down to the bed rose over the sheet meters into the
//! water: a 14 m stream through Harvey's city was drawn as a strip of brown
//! bed colour, or not at all, though the sim still called it a river.
//!
//! The sim now keeps its free ground under the water
//! (`nd_sim::landscape::keep_water_open`); here every stretch of shore where
//! the drawn ground still stands over the water is cut out of the ground
//! mesh, a strip [`STRIP`] meters into the water (the whole of a narrow
//! river), and drawn as it would be built: a stone quay wall from the bank
//! down into the water where the bank is high and a street or a lot comes near
//! it, else a short earth bank, and the bed below.

use crate::buildings::parts::{mix, mul, rgba};
use crate::lot_ground::TerrainProbe;
use crate::palette::Palette;
use crate::surface::{Geometry, Surface};
use crate::terrain::coast::{Coast, CoastSpot};
use glam::{Vec2, Vec3};
use nd_sim::landscape::{Landscape, WATER_LEVEL};
use nd_sim::World;
use std::collections::HashMap;

/// How far into the water the cut reaches from the shore. Longer than an
/// 8 m cell's diagonal, so no cell left beyond it touches the land.
pub const STRIP: f32 = 12.0;
/// Longest piece of shore cut or drawn as one.
pub const PIECE: f32 = 6.0;
/// A bank standing this far over the water gets a quay wall, not an earth bank.
pub const WALL_FROM: f32 = 1.4;
/// [r45-shore] But only where a street or a lot comes this near the water: in
/// open country single walls stood on the bank of a stream every few meters.
const QUAY_FOR: f32 = 15.0;
/// A gap in a quay shorter than this (m) is walled too, and so short a stretch
/// of wall between banks is left out.
const QUAY_RUN: f32 = 20.0;
/// On a stream narrower than [`STRIP`] a strip ends this far (m) before the far
/// shore.
const SHORT_OF_IT: f32 = 0.1;
/// The copings of a quay step up and down by this (m).
const COPING_STEP: f32 = 0.5;
/// Less sand than this along the shore between two cut runs, meters, is none:
/// it narrows from either side (`terrain::coast`'s `CUT_TAPER`).
pub(crate) const SAND_ROOM: f32 = 36.0;
/// [r19-beach] A beach's sand at the water (the beaches' own sand colour).
const SHORE_SAND: [f32; 3] = [0.74, 0.66, 0.48];
/// The bed along a cut shore, and a wall's foot.
pub const EDGE_BED: f32 = WATER_LEVEL - 1.5;

/// One piece of shore: `a` to `b` on the waterline, `na`, `nb` pointing into
/// the water, `width` how far the strip reaches along them. They are one meter
/// long, and shorter where the far shore is nearer than that (`narrow`).
#[derive(Clone, Copy, Debug)]
pub struct ShorePiece {
    pub a: Vec2,
    pub b: Vec2,
    pub na: Vec2,
    pub nb: Vec2,
    pub width: f32,
}

impl ShorePiece {
    pub(crate) fn len(&self) -> f32 {
        self.a.distance(self.b)
    }

    pub fn at(&self, s: f32, t: f32) -> Vec2 {
        self.a.lerp(self.b, s) + self.na.lerp(self.nb, s).normalize_or_zero() * (t * self.share(s))
    }

    /// How much of its width the strip has at `s`.
    fn share(&self, s: f32) -> f32 {
        let [a, b] = [self.na, self.nb].map(|n| n.length());
        a + (b - a) * s
    }

    /// The strip as two triangles (each convex, as `holes` needs).
    pub fn triangles(&self) -> [Vec<Vec2>; 2] {
        let (c, d) = (self.b + self.nb * self.width, self.a + self.na * self.width);
        [vec![self.a, self.b, c], vec![self.a, c, d]]
    }
}

/// Every line of shore on the map with its pieces, in order.
pub fn shore_lines(land: &Landscape) -> Vec<Vec<ShorePiece>> {
    let mut out = Vec::new();
    if land.is_flat() {
        return out;
    }
    // Clear of the map's edge, where the ground tiles meet the far ground
    // vertex for vertex (a cut there would add vertices on the seam).
    let half = land.land_half() - STRIP - 12.0;
    let inside = |p: Vec2| p.x.abs() < half && p.y.abs() < half;
    // Points along a line with a normal each (averaged at the corners),
    // split into pieces no longer than `PIECE`.
    let pieces = |pts: &[Vec2], ns: &[Vec2], width: &dyn Fn(usize) -> f32| -> Vec<ShorePiece> {
        let mut v = Vec::new();
        for k in 0..pts.len().saturating_sub(1) {
            let (a, b) = (pts[k], pts[k + 1]);
            let m = (a.distance(b) / PIECE).ceil().max(1.0) as usize;
            for i in 0..m {
                let (s0, s1) = (i as f32 / m as f32, (i + 1) as f32 / m as f32);
                let (pa, pb) = (a.lerp(b, s0), a.lerp(b, s1));
                if !inside(pa) || !inside(pb) {
                    continue;
                }
                let na = ns[k].lerp(ns[k + 1], s0).normalize_or_zero();
                let nb = ns[k].lerp(ns[k + 1], s1).normalize_or_zero();
                v.push(ShorePiece { a: pa, b: pb, na, nb, width: width(k) });
            }
        }
        v
    };
    let normals = |pts: &[Vec2], closed: bool| -> Vec<Vec2> {
        let n = pts.len();
        (0..n)
            .map(|i| {
                let prev = if i > 0 { pts[i - 1] } else if closed { pts[n - 2] } else { pts[i] };
                let next = if i + 1 < n { pts[i + 1] } else if closed { pts[1] } else { pts[i] };
                let t = (next - prev).normalize_or_zero();
                Vec2::new(-t.y, t.x)
            })
            .collect()
    };
    // [r30-water] On a real site the shore is the smooth waterline the lots
    // are cut against (the rivers' centre lines and widths only roughly
    // follow its banks): water on each line's left.
    let site = land.site_shore_lines();
    for r in land.rivers.iter().filter(|_| site.is_none()) {
        if r.points.len() < 2 {
            continue;
        }
        let hw = r.width * 0.5;
        let ns = normals(&r.points, false);
        let w = STRIP.min(hw);
        for side in [1.0f32, -1.0] {
            let bank: Vec<Vec2> = r.points.iter().zip(&ns).map(|(p, n)| *p + *n * hw * side).collect();
            let inward: Vec<Vec2> = ns.iter().map(|n| -*n * side).collect();
            out.push(pieces(&bank, &inward, &|_| w));
        }
    }
    let mut rings: Vec<Vec<Vec2>> = Vec::new();
    if let Some(lines) = site {
        rings = lines;
    }
    for l in land.lakes.iter().filter(|_| land.site_ground().is_none()) {
        let mut ring = l.outline.clone();
        if let Some(&f) = ring.first() {
            ring.push(f);
        }
        rings.push(ring);
    }
    if let Some(sea) = land.sea_now().filter(|_| land.site_ground().is_none()) {
        rings.extend(sea.shores());
    }
    for line in rings {
        if line.len() < 2 {
            continue;
        }
        let closed = line.len() > 2 && line[0].distance(line[line.len() - 1]) < 0.01;
        let mut ns = normals(&line, closed);
        // Which side is the water: most of the line's midpoints say.
        let wet = line.windows(2).zip(ns.iter()).filter(|(w, n)| land.is_water((w[0] + w[1]) * 0.5 + **n * 2.0)).count();
        if wet * 2 < line.len() - 1 {
            for n in ns.iter_mut() {
                *n = -*n;
            }
        }
        out.push(pieces(&line, &ns, &|_| STRIP));
    }
    narrow(land, &mut out);
    out
}

/// [r45-shore] No strip reaches the land across the water. On a stream less
/// than [`STRIP`] wide it did: the far bank was cut out of the ground behind
/// its own quay wall, and the water showed in a strip meters wide along both
/// sides of every stream of a real place.
fn narrow(land: &Landscape, lines: &mut [Vec<ShorePiece>]) {
    let all: Vec<[Vec2; 2]> = lines.iter().flatten().map(|pc| [pc.a, pc.b]).collect();
    let grid = nd_sim::geom::Grid::new(16.0, all.iter().map(|[a, b]| (a.min(*b), a.max(*b))));
    // How far the water goes on from `p` along `n`, up to `far`.
    let free = |p: Vec2, n: Vec2, far: f32| {
        let q = p + n * far;
        let crossed = grid.in_box(p.min(q), p.max(q)).into_iter().filter_map(|k| {
            let [a, b] = all[k as usize];
            let (d, e) = (q - p, b - a);
            let den = d.perp_dot(e);
            if den.abs() < 1e-6 {
                return None;
            }
            let (t, u) = ((a - p).perp_dot(e) / den, (a - p).perp_dot(d) / den);
            // (A bank drawn on through the water where two streams meet is no shore.)
            ((-0.01..=1.01).contains(&u) && t * far > 0.05 && t <= 1.0 && !land.is_water(p + d * t + n * 0.6)).then_some(t * far)
        });
        crossed.fold(far, f32::min)
    };
    for line in lines {
        let room: Vec<f32> = line
            .iter()
            .map(|pc| [0.0f32, 0.25, 0.5, 0.75, 1.0].iter().map(|&s| free(pc.a.lerp(pc.b, s), pc.na.lerp(pc.nb, s).normalize_or_zero(), pc.width + SHORT_OF_IT)).fold(f32::MAX, f32::min))
            .collect();
        // (Two pieces that meet are as wide there: no step between them.)
        let closed = line.len() > 2 && line[0].a.distance(line[line.len() - 1].b) < 0.01;
        let n = line.len();
        let joins = |pcs: &[ShorePiece], i: usize, j: usize| pcs[i].b.distance(pcs[j].a) < 0.01;
        let ends: Vec<[f32; 2]> = (0..n)
            .map(|i| {
                let before = if i > 0 { Some(i - 1) } else { closed.then_some(n - 1) }.filter(|&j| joins(line, j, i));
                let after = if i + 1 < n { Some(i + 1) } else { closed.then_some(0) }.filter(|&j| joins(line, i, j));
                [before, after].map(|j| ((j.map_or(f32::MAX, |j| room[j]).min(room[i]) - SHORT_OF_IT).max(SHORT_OF_IT) / line[i].width).min(1.0))
            })
            .collect();
        for (pc, [a, b]) in line.iter_mut().zip(ends) {
            (pc.na, pc.nb) = (pc.na * a, pc.nb * b);
        }
    }
}

/// The pieces of shore whose drawn ground stands over the water anywhere
/// in their strip, with a piece either side so a cut run ends in water.
pub fn cut_pieces(world: &World, probe: &TerrainProbe) -> Vec<ShorePiece> {
    if !world.relief || world.landscape.is_flat() {
        return Vec::new();
    }
    let coast = probe.uncut_coast();
    Coast::map_of(world).shore.iter().flat_map(|line| cut_of(world, probe, &|p| coast.at(p), line)).collect()
}

/// [r44-ground] Those of them within `r` of `p`, with only the ground there
/// looked at. `coast`: as it is before the shore is cut.
pub(crate) fn cut_near(world: &World, p: Vec2, r: f32, coast: &dyn Fn(Vec2) -> Option<CoastSpot>) -> Vec<ShorePiece> {
    if !world.relief || world.landscape.is_flat() {
        return Vec::new();
    }
    // The shore either side that has a say in what is cut (`cut_of`).
    const SAY: f32 = SAND_ROOM + 2.0 * PIECE;
    let within = |pc: &ShorePiece| nd_sim::roads::project_on_segment(p, pc.a, pc.b).1.distance(p) <= r;
    let probe = TerrainProbe::near(world, p, r + SAY + PIECE + STRIP);
    let mut out = Vec::new();
    for line in &Coast::map_of(world).shore {
        let mut k = 0;
        while let Some(from) = (k..line.len()).find(|&i| within(&line[i])) {
            k = (from..line.len()).find(|&i| !within(&line[i])).unwrap_or(line.len());
            let say = |pcs: &mut dyn Iterator<Item = &ShorePiece>| pcs.scan(0.0, |d, pc| (*d < SAY).then(|| *d += pc.len())).count();
            let (lo, hi) = (from - say(&mut line[..from].iter().rev()), k + say(&mut line[k..].iter()));
            out.extend(cut_of(world, &probe, coast, &line[lo..hi]).into_iter().filter(within));
        }
    }
    out
}

/// What becomes of a piece of shore: cut for a wall or a bank; left to its
/// sand (an open coast's beach, or calm water's where the ground is low);
/// or neither (ground that ends in the water by itself).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shore {
    Cut,
    Sand,
    Open,
}

/// Between two cut runs with no room for sand ([`SAND_ROOM`]) the shore is
/// cut as well. Quay walls stopped for a piece or two where the ground dips
/// behind them, and stood open to the bare earth.
fn close_short_sand(shore: &mut [Shore], len: impl Fn(usize) -> f32) {
    let mut last: Option<usize> = None;
    for k in 0..shore.len() {
        if shore[k] == Shore::Cut {
            if let Some(from) = last.map(|j| j + 1).filter(|&j| shore[j..k].iter().all(|s| *s == Shore::Sand) && (j..k).map(&len).sum::<f32>() < SAND_ROOM) {
                shore[from..k].fill(Shore::Cut);
            }
            last = Some(k);
        }
    }
}

/// The pieces of a stretch of shore that are cut.
fn cut_of(world: &World, probe: &TerrainProbe, coast: &dyn Fn(Vec2) -> Option<CoastSpot>, line: &[ShorePiece]) -> Vec<ShorePiece> {
    let covered: Vec<bool> = line
        .iter()
        .map(|pc| {
            [0.1f32, 0.5, 0.9].iter().any(|&s| {
                [0.3f32, 1.5, 0.35 * pc.width, 0.7 * pc.width, pc.width - 0.2].iter().any(|&t| {
                    let p = pc.at(s, t);
                    probe.height(p) > WATER_LEVEL - 0.05 && world.landscape.is_water(p)
                })
            })
        })
        .collect();
    let mut shore: Vec<Shore> = (0..line.len())
        .map(|k| {
            // [r43-surf] An open coast has its beach there, not a cut bank
            // or a quay wall. [r44-ground] Nor has a sandy stretch of calm
            // water: single pieces cut out of its sand were square notches.
            let pc = &line[k];
            let low = || [0.0, 0.5, 1.0].iter().all(|&t| probe.height(pc.a.lerp(pc.b, t)) <= WALL_FROM);
            match coast(pc.at(0.5, 0.0)) {
                _ if !covered[k.saturating_sub(1)..(k + 2).min(line.len())].contains(&true) => Shore::Open,
                Some(s) if s.beach() || s.sandy() && low() => Shore::Sand,
                _ => Shore::Cut,
            }
        })
        .collect();
    close_short_sand(&mut shore, |k| line[k].len());
    line.iter().zip(shore).filter(|(_, s)| *s == Shore::Cut).map(|(pc, _)| *pc).collect()
}

/// The holes the cut shore leaves in the ground mesh.
pub fn water_holes(probe: &TerrainProbe) -> Vec<Vec<Vec2>> {
    probe.cut_shore().iter().flat_map(|p| p.triangles()).collect()
}

/// A cut piece as it is drawn: a quay wall or a bank from the ground's edge
/// down into the water, and the bed from its foot to the floor beyond.
struct Edge {
    pc: ShorePiece,
    /// The coping of its quay wall, from its one end to the other (none on a bank
    /// of earth or a beach's sand).
    wall: Vec<Coping>,
    /// [r19-beach] (BF4) On a public beach: its shore shelves into the water
    /// as wet sand, never behind a quay wall.
    beach: bool,
    /// How far out the bank's foot is.
    foot: f32,
    /// Beside its two ends: the piece that goes on there, or none where the
    /// shore is not cut.
    beside: [Option<usize>; 2],
}

/// A stretch of a wall's top: from one share of the wall's length to another,
/// and how high it stands at each.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Coping {
    s: [f32; 2],
    y: [f32; 2],
}

/// How far a wall's top stays under a way that runs over it: inside its deck,
/// or the ground it is laid on.
const UNDER_A_WAY: f32 = 0.3;

/// [r45-shore] What is built along the water.
struct Built<'a> {
    world: &'a World,
    lots: Vec<&'a nd_sim::zoning::Lot>,
    grid: nd_sim::geom::Grid,
}

impl<'a> Built<'a> {
    fn new(world: &'a World) -> Self {
        let lots: Vec<_> = world.lots.values().filter(|l| l.polygon.len() >= 3).collect();
        let grid = nd_sim::geom::Grid::new(64.0, lots.iter().map(|l| nd_sim::geom::bounds(&l.polygon)));
        Self { world, lots, grid }
    }

    fn lot(&self, p: Vec2, reach: f32, which: impl Fn(&nd_sim::zoning::Lot) -> bool) -> bool {
        let r = Vec2::splat(reach);
        self.grid.in_box(p - r, p + r).into_iter().map(|i| self.lots[i as usize]).any(|l| which(l) && (l.contains(p) || nd_sim::geom::distance_to_outline(p, &l.polygon) < reach))
    }

    fn beach(&self, p: Vec2) -> bool {
        self.lot(p, 4.0, |l| l.shore.beach)
    }

    /// Does a street or a lot (not a nature park, nor a track through the
    /// country) come so near that it stands on a quay?
    fn near(&self, p: Vec2) -> bool {
        let (roads, r) = (&self.world.roads, Vec2::splat(QUAY_FOR + 20.0));
        let street = |s| {
            let (seg, (a, b)) = (roads.segment(s), roads.segment_points(s));
            seg.is_street() && !seg.surface.is_track() && !seg.tunnel && nd_sim::geom::project_on_segment(p, a, b).1.distance(p) < seg.corridor_half_width() + QUAY_FOR
        };
        self.lot(p, QUAY_FOR, |l| !l.shore.nature) || roads.segments_in_box(p - r, p + r).any(street)
    }

    /// The top of a wall from `a` to `b`: at `level`, and under every way that
    /// runs over it. [r46-tables] (It took its height from the highest ground
    /// beside it alone. Where that is filled up to a bridge, the quay stood half a
    /// meter over the asphalt, across all lanes of the highway.)
    fn coping(&self, a: Vec2, b: Vec2, level: f32) -> Vec<Coping> {
        let (roads, r) = (&self.world.roads, Vec2::splat(24.0));
        let ways: Vec<_> = roads
            .segments_in_box(a.min(b) - r, a.max(b) + r)
            .filter(|&s| roads.segment(s).alive && !roads.segment(s).tunnel)
            .map(|s| (s, roads.segment_points(s), roads.segment(s).corridor_half_width().max(roads.segment(s).widths().deck)))
            .collect();
        // How high it may stand at a share of its length, where a way is over it.
        let under = |s: f32| -> Option<f32> {
            let p = a.lerp(b, s);
            let tops = ways.iter().filter_map(|&(sid, (from, to), half)| {
                let (t, q) = nd_sim::geom::project_on_segment(p, from, to);
                (q.distance(p) < half).then(|| self.world.road_height(sid, t) - UNDER_A_WAY)
            });
            tops.reduce(f32::min).filter(|y| *y < level)
        };
        let n = (a.distance(b) / 0.25).ceil().max(1.0) as usize;
        let share = |k: usize| k as f32 / n as f32;
        let tops: Vec<Option<f32>> = if ways.is_empty() { vec![None; n + 1] } else { (0..=n).map(|k| under(share(k))).collect() };
        let mut out: Vec<Coping> = Vec::new();
        let mut k = 0;
        while k < n {
            // As far as it stays free, or under a way on one slope (to 10 cm).
            let covered = |k: usize| tops[k].or(tops[k + 1]);
            let Some(from) = covered(k) else {
                let end = (k + 1..n).find(|&j| covered(j).is_some()).unwrap_or(n);
                out.push(Coping { s: [share(k), share(end)], y: [level; 2] });
                k = end;
                continue;
            };
            // How far the straight line from here to the end of piece `j` stands
            // over what is allowed.
            let to = |j: usize| tops[j + 1].or(tops[j]);
            let over = |j: usize| {
                let line = |i: usize| from + (to(j).unwrap_or(from) - from) * (i - k) as f32 / (j + 1 - k) as f32;
                (k..=j + 1).filter_map(|i| tops[i].map(|y| line(i) - y)).fold(0.0, f32::max)
            };
            let mut j = k;
            while j + 1 < n && covered(j + 1).is_some() && over(j + 1) < 0.1 {
                j += 1;
            }
            let by = over(j);
            out.push(Coping { s: [share(k), share(j + 1)], y: [from - by, to(j).unwrap_or(from) - by] });
            k = j + 1;
        }
        out
    }
}

/// A wall of stone from `foot` under the water up to its `coping`, dark and wet
/// below the waterline, `back` deep; its back goes down to `low`. With its face to
/// `out`, from `a` to `b`. `beside`: how high the walls that go on from its two
/// ends are there (or the bed, where none does).
struct Quay<'a> {
    line: [Vec2; 2],
    coping: &'a [Coping],
    out: Vec2,
    foot: f32,
    low: f32,
    beside: [f32; 2],
    colors: [[f32; 3]; 2],
}

impl Quay<'_> {
    fn draw(&self, m: &mut crate::mesh::MeshData) {
        /// The waterline's height on it: wet below.
        const WET: f32 = 0.35;
        let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
        let [a, b] = self.line;
        let (out, back) = (v(self.out, 0.0), -self.out * 0.5);
        let [stone, wet] = self.colors;
        for c in self.coping {
            let ([p, q], [yp, yq]) = (c.s.map(|s| a.lerp(b, s)), c.y);
            let [wp, wq] = c.y.map(|y| y.min(WET));
            m.quad_facing([v(p, self.foot), v(q, self.foot), v(q, wq), v(p, wp)], out, rgba(wet));
            if yp.max(yq) > WET {
                m.quad_facing([v(p, wp), v(q, wq), v(q, yq), v(p, yp)], out, rgba(stone));
            }
            // The coping, half a meter back over the bank, and its back, from the
            // ground up.
            m.quad_facing([v(p, yp), v(q, yq), v(q + back, yq), v(p + back, yp)], Vec3::Y, rgba(mul(stone, 1.1)));
            let low = self.low.min(yp.min(yq));
            m.quad_facing([v(p + back, low), v(q + back, low), v(q + back, yq), v(p + back, yp)], -out, rgba(stone));
        }
        // Each step in its top, and its ends where no wall goes on or a lower one
        // does (a higher one closes its own).
        let along = v((b - a).normalize_or_zero(), 0.0);
        let (first, last) = (self.coping[0].y[0], self.coping[self.coping.len() - 1].y[1]);
        let steps = self.coping.windows(2).map(|w| (a.lerp(b, w[1].s[0]), w[0].y[1], w[1].y[0]));
        for (p, before, after) in steps.chain([(a, self.beside[0].min(first), first), (b, last, self.beside[1].min(last))]) {
            if (before - after).abs() > 0.01 {
                let (low, high) = (before.min(after), before.max(after));
                m.quad_facing([v(p, low), v(p + back, low), v(p + back, high), v(p, high)], along * (before - after).signum(), rgba(stone));
            }
        }
    }
}

/// [r45-shore] Which pieces of a cut shore are quay walls, of those that `want`
/// to be one: in unbroken stretches of [`QUAY_RUN`] and more. `on`: a piece goes
/// on from the one before; `may`: it can be a wall at all. (Where the bank ran
/// along at about [`WALL_FROM`] every other piece was one.)
fn quays(len: &[f32], on: &[bool], want: &[bool], may: &[bool]) -> Vec<bool> {
    let mut wall = want.to_vec();
    // The gaps are closed first, then the lone walls go.
    for fill in [true, false] {
        let mut k = 0;
        while k < wall.len() {
            let end = (k + 1..wall.len()).find(|&j| !on[j] || wall[j] != wall[k]).unwrap_or(wall.len());
            let (before, after) = (k > 0 && on[k], end < wall.len() && on[end]);
            let between = if fill { before && after && may[k..end].iter().all(|m| *m) } else { before || after };
            if wall[k] != fill && between && len[k..end].iter().sum::<f32>() < QUAY_RUN {
                wall[k..end].fill(fill);
            }
            k = end;
        }
    }
    wall
}

/// [r43-surf] The cut shore on the ground as drawn, raised to the coast's
/// bank and sand (`terrain::coast`): on the simulation's ground alone, which
/// dips early, the banks hung a meter under the grass behind them.
struct CutShore<'a> {
    probe: &'a TerrainProbe<'a>,
    coast: &'a Coast,
    edges: Vec<Edge>,
    /// The strips it leaves out of the ground.
    strips: crate::holes::HoleSet,
}

impl<'a> CutShore<'a> {
    fn new(world: &World, probe: &'a TerrainProbe<'a>, cut: &[ShorePiece]) -> Self {
        let (coast, built) = (probe.coast(), Built::new(world));
        let mid = |pc: &ShorePiece| pc.a.lerp(pc.b, 0.5);
        // The highest the drawn ground stands along each piece.
        let high: Vec<f32> = cut.iter().map(|pc| probe.breaks(pc.a, pc.b).into_iter().map(|t| probe.height_with_coast(coast, pc.a.lerp(pc.b, t))).fold(f32::MIN, f32::max)).collect();
        let beach: Vec<bool> = cut.iter().map(|pc| built.beach(mid(pc))).collect();
        let walls = quays(
            &cut.iter().map(ShorePiece::len).collect::<Vec<_>>(),
            &(0..cut.len()).map(|k| k > 0 && cut[k - 1].b.distance(cut[k].a) < 0.02).collect::<Vec<_>>(),
            &(0..cut.len()).map(|k| high[k] > WALL_FROM && !beach[k] && built.near(mid(&cut[k]))).collect::<Vec<_>>(),
            &beach.iter().map(|b| !b).collect::<Vec<_>>(),
        );
        let mut edges: Vec<Edge> = (0..cut.len())
            .map(|k| {
                let (pc, beach) = (cut[k], beach[k]);
                // [r17-fixes] (photo 2026-11-24 F5) A level coping along the
                // piece, over its highest bank: following the 8 m ground cells'
                // heights the wall's top ran up and down in a saw-tooth under
                // the lots above.
                let level = ((high[k].max(0.6) + 0.2) / COPING_STEP).ceil() * COPING_STEP;
                let wall = if walls[k] { built.coping(pc.a, pc.b, level) } else { Vec::new() };
                // At the line for a wall, a meter out for an earth bank, a
                // few for a beach's sand.
                let foot = if walls[k] { 0.0 } else if beach { 5.0f32.min(pc.width * 0.5) } else { 1.0 };
                Edge { pc, wall, beach, foot, beside: [None; 2] }
            })
            .collect();
        // Which end meets which (a ring's last piece meets its first).
        let bin = |p: Vec2| (p.x.floor() as i32, p.y.floor() as i32);
        let mut ends: HashMap<(i32, i32), Vec<(Vec2, usize, usize)>> = HashMap::new();
        for (k, e) in edges.iter().enumerate() {
            ends.entry(bin(e.pc.a)).or_default().push((e.pc.a, 0, k));
            ends.entry(bin(e.pc.b)).or_default().push((e.pc.b, 1, k));
        }
        for e in &mut edges {
            for (k, p) in [e.pc.a, e.pc.b].into_iter().enumerate() {
                let (x, y) = bin(p);
                e.beside[k] = (-1..=1).flat_map(|j| (-1..=1).map(move |i| (x + i, y + j))).filter_map(|c| ends.get(&c)).flatten().find(|(q, end, _)| *end == 1 - k && q.distance(p) < 0.02).map(|x| x.2);
            }
        }
        let strips = crate::holes::HoleSet::new(cut.iter().flat_map(|pc| pc.triangles()).collect());
        Self { probe, coast, edges, strips }
    }

    fn ground(&self, p: Vec2) -> f32 {
        self.probe.height_with_coast(self.coast, p)
    }

    /// The bed's height at a strip's far edge, at `s` along the piece: that of
    /// the ground drawn beyond it, but under water. (It was always deep, and the
    /// step up to the floor beyond, 3 to 4 m, showed through the clear water as a
    /// dark border along every quay.) [r45-shore] Where the far bank of a stream
    /// is cut too, no ground is left to meet: there each bed ends a little under
    /// the foot of the other's bank, and the two make one even bed about as deep
    /// as the ground up and down the stream. (They came up as high as the ground
    /// cut away, or were 5 m deep where that stood over the water: plates at all
    /// depths lay on the bed of every stream.)
    fn strip_end(&self, pc: &ShorePiece, s: f32) -> f32 {
        let end = Self::point(pc, s, pc.width);
        // (Looked for in the water left between the strip and the far shore: on
        // the land behind there is no strip.)
        if self.strips.contains(end + pc.na.lerp(pc.nb, s).normalize_or_zero() * (SHORT_OF_IT * 0.5)) {
            return self.ground(end).clamp(EDGE_BED - 1.5, EDGE_BED - 0.3);
        }
        self.ground(end).min(WATER_LEVEL - 0.3)
    }

    /// The point `s` (0..1) along a piece and `t` meters out over its strip.
    fn point(pc: &ShorePiece, s: f32, t: f32) -> Vec2 {
        (pc.a + pc.na * t).lerp(pc.b + pc.nb * t, s)
    }

    /// How far a piece has given way to the uncut ground beside it at `s`: 1
    /// at an end where the cut stops, 0 along the rest of a run.
    fn opening(e: &Edge, s: f32) -> f32 {
        match e.beside {
            [None, None] => (2.0 * s - 1.0).abs(),
            [None, _] => 1.0 - s,
            [_, None] => s,
            _ => 0.0,
        }
    }

    /// The height drawn there: the bank and the bed, brought up to the
    /// ground at an end where the cut stops, so no side of it is left open.
    fn height(&self, e: &Edge, s: f32, t: f32) -> f32 {
        let own = if t < e.foot {
            let top = self.ground(e.pc.a.lerp(e.pc.b, s));
            top + (EDGE_BED - top) * t / e.foot
        } else {
            let end = self.strip_end(&e.pc, s);
            EDGE_BED + (end - EDGE_BED) * ((t - e.foot) / (e.pc.width - e.foot).max(0.01)).min(1.0)
        };
        let k = Self::opening(e, s);
        let end = if e.beside[0].is_none() && (e.beside[1].is_some() || s < 0.5) { 0 } else { 1 };
        if k > 0.0 && !self.goes_on(e, end, t) { own + (self.ground(Self::point(&e.pc, s, t)) - own) * k } else { own }
    }

    /// Does another strip lie beyond the open end 0 or 1 of a piece, `t` meters
    /// out? No ground is left there to come up to. (A bed did in the middle of a
    /// stream where only the far bank's cut went on.)
    fn goes_on(&self, e: &Edge, end: usize, t: f32) -> bool {
        let along = (e.pc.b - e.pc.a).normalize_or_zero() * [-0.05, 0.05][end];
        self.strips.contains(Self::point(&e.pc, end as f32, t.clamp(0.05, e.pc.width - 0.05)) + along)
    }

    /// Where a piece's surface bends, along it (0..1) and out over the strip
    /// (meters): at its foot, and where the ground it meets does.
    fn bends(&self, e: &Edge) -> (Vec<f32>, Vec<f32>) {
        let pc = &e.pc;
        let far = |p: Vec2, n: Vec2| p + n * pc.width;
        let mut ss = self.probe.breaks(pc.a, pc.b);
        ss.extend(self.probe.breaks(far(pc.a, pc.na), far(pc.b, pc.nb)));
        let mut ts = vec![0.0, e.foot, pc.width];
        for (end, p, n) in [(0, pc.a, pc.na), (1, pc.b, pc.nb)].into_iter().filter(|x| e.beside[x.0].is_none()) {
            ts.extend(self.probe.breaks(p, far(p, n)).into_iter().map(|t| t * pc.width));
            // And on both sides of where the ground beyond that end stops.
            let steps = pc.width.ceil() as usize;
            for k in 0..steps {
                let (mut u, mut v) = (pc.width * k as f32 / steps as f32, pc.width * (k + 1) as f32 / steps as f32);
                let was = self.goes_on(e, end, u);
                if was != self.goes_on(e, end, v) {
                    while v - u > 0.02 {
                        let mid = (u + v) * 0.5;
                        *if self.goes_on(e, end, mid) == was { &mut u } else { &mut v } = mid;
                    }
                    ts.extend([u, v]);
                }
            }
        }
        for v in [&mut ss, &mut ts] {
            v.sort_by(f32::total_cmp);
            v.dedup_by(|x, y| (*x - *y).abs() < 1e-4);
        }
        (ss, ts)
    }
}

/// The ground as drawn with the shore cut: the terrain mesh, and inside a
/// cut strip the bank or wall and the bed drawn there (for probes and
/// tests: is the sim's water drawn as water?).
pub struct DrawnGround<'a> {
    cut: CutShore<'a>,
    bins: HashMap<(i32, i32), Vec<u32>>,
}

impl<'a> DrawnGround<'a> {
    pub fn new(world: &World, probe: &'a TerrainProbe<'a>) -> Self {
        let cut = CutShore::new(world, probe, probe.cut_shore());
        let mut bins: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (k, e) in cut.edges.iter().enumerate() {
            let [t0, t1] = e.pc.triangles();
            let (lo, hi) = nd_sim::geom::bounds(&[t0, t1].concat());
            for j in (lo.y / 16.0).floor() as i32..=(hi.y / 16.0).floor() as i32 {
                for i in (lo.x / 16.0).floor() as i32..=(hi.x / 16.0).floor() as i32 {
                    bins.entry((i, j)).or_default().push(k as u32);
                }
            }
        }
        Self { cut, bins }
    }

    /// How many pieces of shore are cut.
    pub fn cut_len(&self) -> usize {
        self.cut.edges.len()
    }

    /// The drawn ground's height at `p`. (Where the strips of two banks lie over
    /// each other, that of the higher one.)
    pub fn height(&self, p: Vec2) -> f32 {
        let key = ((p.x / 16.0).floor() as i32, (p.y / 16.0).floor() as i32);
        let strips = self.bins.get(&key).into_iter().flatten().filter_map(|&k| {
            let e = &self.cut.edges[k as usize];
            if !e.pc.triangles().iter().any(|t| nd_sim::geom::point_in_polygon(p, t)) {
                return None;
            }
            let (s, on) = nd_sim::geom::project_on_segment(p, e.pc.a, e.pc.b);
            Some(self.cut.height(e, s, (p.distance(on) / e.pc.share(s).max(1e-3)).min(e.pc.width)))
        });
        strips.max_by(f32::total_cmp).unwrap_or_else(|| self.cut.ground(p))
    }
}

/// The cut shore drawn: quay walls, earth banks and the bed (absolute
/// heights), into `g`.
pub fn water_edges(world: &World, palette: &Palette, g: &mut Geometry) {
    for part in water_edges_cells(world, palette, &TerrainProbe::new(world), f32::INFINITY) {
        g.append(&part);
    }
}

/// [r44-ground] [`water_edges`] in squares `side` meters wide, drawn on
/// several threads (the culverts by themselves).
pub fn water_edges_cells(world: &World, palette: &Palette, probe: &TerrainProbe, side: f32) -> Vec<Geometry> {
    let stone = mix(palette.stone, palette.concrete(0), 0.35);
    let wet = mul(mix(stone, [0.16, 0.2, 0.17], 0.55), 0.55);
    let mut under = Geometry::default();
    culverts(world, probe, stone, wet, &mut under);
    let earth = mul(mix(palette.ground, [0.3, 0.26, 0.2], 0.5), 0.8);
    let mud = crate::terrain::bed_color(&world.landscape, palette);
    let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let sand = mul(crate::terrain::coast_colors(&world.landscape, palette).0, 0.6);
    let shore = CutShore::new(world, probe, probe.cut_shore());
    let mut squares: std::collections::BTreeMap<(i32, i32), Vec<&Edge>> = std::collections::BTreeMap::new();
    for e in &shore.edges {
        squares.entry(((e.pc.a.x / side).floor() as i32, (e.pc.a.y / side).floor() as i32)).or_default().push(e);
    }
    let squares: Vec<Vec<&Edge>> = squares.into_values().collect();
    let cells = crate::par::par_map(&squares, 2, |edges| {
    let g = &mut Geometry::default();
    for e in edges {
        let pc = &e.pc;
        let into = pc.na.lerp(pc.nb, 0.5).normalize_or_zero();
        let into3 = Vec3::new(into.x, 0.0, into.y);
        let (earth, mud) = if e.beach { (mul(SHORE_SAND, 0.78), mul(SHORE_SAND, 0.5)) } else { (earth, mud) };
        let (ss, ts) = shore.bends(e);
        // The bank and the bed, bending with the ground they meet all around.
        let ground = g.part(Surface::Dirt);
        for t in ts.windows(2) {
            for s in ss.windows(2) {
                let at = |s: f32, t: f32| v(CutShore::point(pc, s, t), shore.height(e, s, t));
                // A bank turns to sand where the cut stops. [r45-crew] The bed
                // is the same mud as the ground's beside it: it turned to sand
                // too, and lay in the clear water of a stream like light plates.
                let color = if t[0] < e.foot { mix(earth, sand, CutShore::opening(e, (s[0] + s[1]) * 0.5)) } else { mud };
                ground.quad_facing([at(s[0], t[0]), at(s[1], t[0]), at(s[1], t[1]), at(s[0], t[1])], Vec3::Y, rgba(color));
            }
        }
        // [r45-shore] The side of ground that goes on beyond the strip higher
        // than the bed (a shoal, a far bank that is not cut).
        for s in ss.windows(2) {
            let far = [s[0], s[1]].map(|s| CutShore::point(pc, s, pc.width));
            let bed = [s[0], s[1]].map(|s| shore.height(e, s, pc.width));
            let top = far.map(|p| shore.ground(p));
            let open = !shore.strips.contains(far[0].lerp(far[1], 0.5) + into * (SHORT_OF_IT * 0.5));
            if open && (0..2).any(|k| top[k] > bed[k] + 0.01) {
                ground.quad_facing([v(far[0], bed[0]), v(far[1], bed[1]), v(far[1], top[1].max(bed[1])), v(far[0], top[0].max(bed[0]))], -into3, rgba(earth));
            }
        }
        // The side of a bank that reaches further out than its neighbor.
        for (k, p, n) in [(0, pc.a, pc.na), (1, pc.b, pc.nb)] {
            if let Some(foot) = e.beside[k].map(|j| shore.edges[j].foot).filter(|f| *f < e.foot) {
                let out = (pc.a - pc.b).normalize_or_zero() * if k == 0 { 1.0 } else { -1.0 };
                let top = shore.ground(p);
                ground.tri_facing(v(p, top), v(p + n * foot, EDGE_BED), v(p + n * e.foot, EDGE_BED), Vec3::new(out.x, 0.0, out.y), rgba(earth));
            }
        }
        if !e.wall.is_empty() {
            let next = |k: usize| e.beside[k].map(|j| &shore.edges[j].wall);
            Quay {
                line: [pc.a, pc.b],
                coping: &e.wall,
                out: into,
                foot: EDGE_BED,
                low: [pc.a, pc.b].map(|p| shore.ground(p - into * 0.5)).into_iter().fold(f32::MAX, f32::min) - 0.3,
                beside: [next(0).and_then(|w| w.last()).map_or(EDGE_BED, |c| c.y[1]), next(1).and_then(|w| w.first()).map_or(EDGE_BED, |c| c.y[0])],
                colors: [stone, wet],
            }
            .draw(g.part(Surface::Stone));
        }
    }
    std::mem::take(g)
    });
    std::iter::once(under).chain(cells).collect()
}

/// [r17-fixes] (photo 2026-11-24 F6) Where a stream starts in town (its
/// line ends with no water beyond: it comes from under the city) a culvert
/// mouth: a concrete headwall across the end with a dark culvert opening
/// at the waterline and a coping, so the stream runs out of a drain, not
/// out of a blank wall. ([r45-shore] In open country it just begins.)
fn culverts(world: &World, probe: &TerrainProbe, stone: [f32; 3], wet: [f32; 3], g: &mut Geometry) {
    let land = &world.landscape;
    if land.is_flat() {
        return;
    }
    let built = Built::new(world);
    let half = land.land_half() - STRIP - 12.0;
    let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let dark = [0.012, 0.013, 0.014];
    for r in &land.rivers {
        let n = r.points.len();
        if n < 2 {
            continue;
        }
        for (end, prev) in [(r.points[0], r.points[1]), (r.points[n - 1], r.points[n - 2])] {
            let dir = (end - prev).normalize_or_zero();
            let hw = r.width * 0.5;
            // (The sim's river is round at its ends, `hw` past the last
            // point: look beyond that cap for more water.)
            if dir == Vec2::ZERO || end.x.abs() > half || end.y.abs() > half || land.is_water(end + dir * (hw + 2.0)) || !built.near(end + dir * hw) {
                continue;
            }
            // The headwall across the cap, half way into it.
            let end = end + dir * (hw * 0.5);
            let side = dir.perp();
            let (a, b) = (end - side * hw, end + side * hw);
            let into = Vec3::new(-dir.x, 0.0, -dir.y);
            // (Under a street that runs over it, as a quay.)
            let coping = built.coping(b, a, probe.height(end + dir * 1.5).max(0.6) + 0.25);
            let top = coping.iter().flat_map(|c| c.y).fold(f32::MAX, f32::min);
            Quay { line: [b, a], coping: &coping, out: -dir, foot: EDGE_BED, low: EDGE_BED, beside: [EDGE_BED; 2], colors: [stone, wet] }.draw(g.part(Surface::Concrete));
            // The opening, a box culvert's dark mouth just proud of the wall.
            let ow = (hw * 1.2).min(5.0);
            let oh = (top - 0.5).clamp(0.6, 2.2);
            let (oa, ob) = (end - side * ow * 0.5 - dir * 0.04, end + side * ow * 0.5 - dir * 0.04);
            g.part(Surface::Matte).quad_facing([v(ob, -0.3), v(oa, -0.3), v(oa, oh), v(ob, oh)], into, rgba(dark));
            // Its lintel.
            let (la, lb) = (oa - side * 0.3 - dir * 0.08, ob + side * 0.3 - dir * 0.08);
            g.part(Surface::Concrete).quad_facing([v(lb, oh), v(la, oh), v(la, oh + 0.35), v(lb, oh + 0.35)], into, rgba(mul(stone, 0.85)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall goes on through a low stretch too short for a beach; a longer
    /// one, one past ground that ends in the water, and one at a run's end
    /// keep their sand.
    #[test]
    fn a_wall_goes_on_through_a_short_low_stretch() {
        use Shore::*;
        let of = |len: f32| {
            let mut s = [vec![Sand, Cut, Sand, Sand, Cut, Open, Sand, Cut], vec![Sand; 6], vec![Cut, Sand]].concat();
            close_short_sand(&mut s, |_| len);
            s
        };
        let start = [Sand, Cut, Cut, Cut, Cut, Open, Sand, Cut];
        assert_eq!(of(SAND_ROOM / 6.0 - 0.1), [&start[..], &[Cut; 6], &[Cut, Sand]].concat());
        assert_eq!(of(SAND_ROOM / 6.0 + 0.1), [&start[..], &[Sand; 6], &[Cut, Sand]].concat());
    }

    /// [r45-shore] A quay is one wall: short gaps in it are closed (not across
    /// a beach, nor past the end of a cut), and a wall alone between banks goes.
    #[test]
    fn a_quay_stands_in_unbroken_stretches() {
        let walls = |want: &str, cut_after: &[usize]| -> String {
            let n = want.len();
            let of = |c: &[char]| want.chars().map(|x| c.contains(&x)).collect::<Vec<_>>();
            let on: Vec<bool> = (0..n).map(|k| k > 0 && !cut_after.contains(&(k - 1))).collect();
            quays(&vec![6.0; n], &on, &of(&['W']), &of(&['W', '-'])).into_iter().map(|w| if w { 'W' } else { '-' }).collect()
        };
        assert_eq!(walls("WWWW--WWWW---WW", &[]), "WWWWWWWWWWWWWWW", "gaps of 12 and 18 m");
        assert_eq!(walls("WWWW----WWWW", &[]), "WWWW----WWWW", "a gap of 24 m");
        assert_eq!(walls("WWWWbbWWWW", &[]), "WWWW--WWWW", "a beach between two quays");
        assert_eq!(walls("----WW----W-----", &[]), "----------------", "single walls on a country bank");
        assert_eq!(walls("--WW", &[1]), "--WW", "a short cut of its own is a wall");
        assert_eq!(walls("WWWW--WWWW", &[4]), "WWWW--WWWW", "two cuts with open shore between");
        assert_eq!(walls("W-W-W-W-", &[]), "WWWWWWW-", "a bank about as high as a wall begins at");
    }

    /// [r45-shore] On a city's shores a wall stands only where something is
    /// built near it (or where it joins two such), and the country's banks are
    /// earth however high.
    #[test]
    fn quays_stand_where_the_city_is() {
        let (mut quay, mut high_banks) = (0, 0);
        for (preset, seed) in [(crate::citygen::CityPreset::CoastalRiver, 2), (crate::citygen::CityPreset::OldTown, 2)] {
            let (w, _, _) = crate::citygen::generate_world(preset, seed);
            let probe = TerrainProbe::new(&w);
            let (shore, built) = (CutShore::new(&w, &probe, probe.cut_shore()), Built::new(&w));
            for e in &shore.edges {
                let mid = e.pc.a.lerp(e.pc.b, 0.5);
                quay += !e.wall.is_empty() as usize;
                if !e.wall.is_empty() {
                    let reach = (0..64).any(|k| built.near(mid + Vec2::from_angle(k as f32 * 0.4) * (k as f32 / 64.0 * QUAY_RUN)));
                    assert!(reach, "a quay at {mid} in open country");
                } else if shore.ground(mid) > WALL_FROM + 0.3 && !e.beach {
                    high_banks += 1;
                }
            }
        }
        println!("{quay} pieces of quay, {high_banks} high banks of earth");
        assert!(quay > 50, "{quay}");
    }

    /// [r46-tables] A quay stays under the streets that run over it, however high
    /// the ground beside it is filled up to them, and stands at its own height
    /// right beside them.
    #[test]
    fn a_quay_stays_under_the_streets_that_cross_it() {
        let (w, _, _) = crate::citygen::generate_world(crate::citygen::CityPreset::CoastalRiver, 2);
        let probe = TerrainProbe::new(&w);
        let shore = CutShore::new(&w, &probe, probe.cut_shore());
        let crossed = shore.edges.iter().filter(|e| e.wall.len() > 1).count();
        let mut g = Geometry::default();
        water_edges(&w, &Palette::default(), &mut g);
        let stone = g.get(Surface::Stone);
        let (mut level, mut standing) = (0, Vec::new());
        for t in stone.indices.chunks_exact(3) {
            let t = [0, 1, 2].map(|k| Vec3::from(stone.positions[t[k] as usize]));
            if (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero().y < 0.7 {
                continue;
            }
            level += 1;
            for k in 0..45 {
                // (Points all over the piece of coping.)
                let (i, j) = (k % 9, k / 9);
                let (u, v) = ((i as f32 + 0.5) / 9.0, (j as f32 + 0.5) / 5.0);
                let (u, v) = if u + v > 1.0 { (1.0 - u, 1.0 - v) } else { (u, v) };
                let q = t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * v;
                let p = Vec2::new(q.x, q.z);
                for sid in w.roads.segments_in_box(p - Vec2::splat(20.0), p + Vec2::splat(20.0)) {
                    let (s, (a, b)) = (w.roads.segment(sid), w.roads.segment_points(sid));
                    let (t, on) = nd_sim::geom::project_on_segment(p, a, b);
                    let over = q.y - w.road_height(sid, t);
                    if s.is_street() && !s.tunnel && on.distance(p) < s.half_width() && (-0.2..3.0).contains(&over) {
                        standing.push((sid, p, over));
                    }
                }
            }
        }
        println!("{level} level pieces of coping, {crossed} walls with a street over them");
        assert!(level > 100 && crossed >= 6, "{level} {crossed}");
        assert!(standing.is_empty(), "{} places of a wall in the lanes, as at {:?}", standing.len(), standing.first());
    }

    /// [r46-tables] The top of a wall under two ways, one of them on a slope: under
    /// each of them along its whole width, at its own height right beside them.
    #[test]
    fn a_walls_top_dips_under_what_runs_over_it() {
        let mut w = World::new(nd_sim::WorldConfig { landscape: nd_sim::landscape::LandscapeParams::preset(nd_sim::landscape::LandscapePreset::Plains, 8), ..Default::default() });
        w.add_road(&[Vec2::new(0.0, -60.0), Vec2::new(0.0, 60.0)], 2, 2);
        w.add_path(&[Vec2::new(40.0, -60.0), Vec2::new(40.0, 60.0)]);
        // (The street's south end lies 6 m higher: 10 cm to each meter.)
        for n in 0..w.roads.nodes.len() {
            let p = w.roads.nodes[n].pos;
            w.road_z[n] = if p.x < 20.0 { 6.0 - 0.1 * (p.y + 60.0) } else { 3.0 };
        }
        w.road_inner.iter_mut().for_each(Vec::clear);
        let built = Built::new(&w);
        // (Not the first one there is: that is the town's way in from the map's edge.)
        let street = w.roads.nearest_street(Vec2::new(0.0, 5.0)).expect("the street").0;
        let half = w.roads.segment(street).corridor_half_width();
        // Along the wall at y = 0, and askew over the street.
        for (a, b) in [(Vec2::new(-30.0, 0.0), Vec2::new(60.0, 0.0)), (Vec2::new(-30.0, 25.0), Vec2::new(30.0, -25.0))] {
            let top = built.coping(a, b, 5.0);
            assert!(top[0].s[0] == 0.0 && top[top.len() - 1].s[1] == 1.0 && top.windows(2).all(|w| w[0].s[1] == w[1].s[0]), "one unbroken top: {top:?}");
            let at = |s: f32| {
                let c = top.iter().find(|c| s <= c.s[1]).unwrap();
                c.y[0] + (c.y[1] - c.y[0]) * (s - c.s[0]) / (c.s[1] - c.s[0])
            };
            let mut dips = 0;
            for k in 0..=1000 {
                let s = k as f32 / 1000.0;
                let p = a.lerp(b, s);
                let (t, on) = { let (u, v) = w.roads.segment_points(street); nd_sim::geom::project_on_segment(p, u, v) };
                let (off, road) = (on.distance(p), w.road_height(street, t));
                if off < half {
                    assert!(at(s) < road - 0.25, "at {p} the wall is {} high, the street {road}", at(s));
                    assert!(at(s) > road - 0.6 || road > 5.0, "at {p} the wall is {} high, far under the street at {road}", at(s));
                    dips += 1;
                } else if off > half + 0.6 && (p.x - 40.0).abs() > 4.0 {
                    assert_eq!(at(s), 5.0, "at {p}");
                }
            }
            assert!(dips > 50, "{dips}");
        }
        assert_eq!(built.coping(Vec2::new(-60.0, 0.0), Vec2::new(-40.0, 0.0), 5.0), vec![Coping { s: [0.0, 1.0], y: [5.0; 2] }]);
    }

    #[test]
    fn a_shore_piece_is_two_triangles_into_the_water() {
        let pc = ShorePiece { a: Vec2::ZERO, b: Vec2::new(6.0, 0.0), na: Vec2::Y, nb: Vec2::Y, width: STRIP };
        let [t0, t1] = pc.triangles();
        assert_eq!(t0.len(), 3);
        assert!(t0.iter().chain(&t1).all(|p| p.y >= 0.0 && p.y <= STRIP));
        assert!((pc.at(0.5, 3.0) - Vec2::new(3.0, 3.0)).length() < 1e-4);
    }

    /// [r45-shore] On a stream narrower than a strip the cut keeps to the
    /// water: the land behind the far bank stays, and the stream is all water.
    #[test]
    fn the_cut_of_a_narrow_stream_leaves_the_far_bank() {
        use nd_sim::landscape::{Lake, Landscape, LandscapeParams, LandscapePreset};
        let params = LandscapeParams::preset(LandscapePreset::Plains, 8);
        let mut w = World::new(nd_sim::WorldConfig { landscape: params.clone(), ..Default::default() });
        // A winding one, 5 to 15 m wide.
        let line: Vec<(Vec2, f32)> = (-40..=40).map(|k| k as f32 * 10.0).map(|x| (Vec2::new(x, 40.0 * (x * 0.012).sin()), 5.0 + 2.5 * (x * 0.02).cos())).collect();
        let bank = |side: f32| line.windows(2).map(|p| p[0].0 + (p[1].0 - p[0].0).normalize().perp() * p[0].1 * side).collect::<Vec<Vec2>>();
        let outline: Vec<Vec2> = bank(-1.0).into_iter().chain(bank(1.0).into_iter().rev()).collect();
        let mut land = Landscape::default();
        (land.params, land.lakes) = (params, vec![Lake { outline: outline.clone(), center: Vec2::ZERO }]);
        *w.landscape = land;
        let (land, probe) = (&w.landscape, TerrainProbe::new(&w));
        let cut = cut_pieces(&w, &probe);
        let on_land = |pcs: &[ShorePiece]| {
            let inside = (0..=8).flat_map(|i| (0..=8 - i).map(move |j| (i as f32 / 8.0, j as f32 / 8.0)));
            let all: Vec<Vec2> = pcs.iter().flat_map(ShorePiece::triangles).flat_map(|t| inside.clone().map(move |(u, v)| t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * v)).collect();
            all.iter().filter(|p| !land.is_water(**p) && nd_sim::geom::distance_to_outline(**p, &outline) > 0.3).count()
        };
        // (As it was: every strip as wide.)
        let wide: Vec<ShorePiece> = cut.iter().map(|pc| ShorePiece { na: pc.na.normalize(), nb: pc.nb.normalize(), ..*pc }).collect();
        println!("{} pieces cut, {} places on the land, {} with strips all as wide", cut.len(), on_land(&cut), on_land(&wide));
        assert!(cut.len() > 60 && on_land(&wide) > 200);
        assert_eq!(on_land(&cut), 0);
        let drawn = DrawnGround::new(&w, &probe);
        // (All of it but the foot of its banks.)
        let water: Vec<Vec2> = line.windows(2).flat_map(|p| [-0.8f32, -0.4, 0.0, 0.4, 0.8].map(|s| p[0].0.lerp(p[1].0, 0.5) + (p[1].0 - p[0].0).normalize().perp() * p[0].1.min(p[1].1) * s)).filter(|p| land.is_water(*p) && nd_sim::geom::distance_to_outline(*p, &outline) > 1.05).collect();
        let covered: Vec<&Vec2> = water.iter().filter(|p| drawn.height(**p) > WATER_LEVEL - 0.5).collect();
        println!("{} of {} places in the stream are less than half a meter deep", covered.len(), water.len());
        assert!(water.len() > 250 && covered.len() * 100 <= water.len(), "{} of {} places in the stream are drawn as ground: {covered:?}", covered.len(), water.len());
    }

    /// Every point the sim calls water is drawn as water: the ground as
    /// drawn (the terrain mesh, the cut shore's banks and bed) stands under
    /// the sheet there, but for the odd lot floor laid over the water.
    #[test]
    fn water_is_drawn_wherever_the_sim_says_water() {
        let (w, _, _) = crate::citygen::generate_world(crate::citygen::CityPreset::OldTown, 2);
        let land = &w.landscape;
        let probe = TerrainProbe::new(&w);
        let drawn = DrawnGround::new(&w, &probe);
        let lots: Vec<&Vec<Vec2>> = w.lots.values().map(|l| &l.polygon).collect();
        let (mut wet, mut covered, mut before) = (0, 0, 0);
        let half = land.land_half() - 10.0;
        let mut y = -half;
        while y < half {
            let mut x = -half;
            while x < half {
                let p = Vec2::new(x, y);
                x += 3.0;
                if !land.is_water(p) || lots.iter().any(|l| nd_sim::geom::point_in_polygon(p, l)) {
                    continue;
                }
                wet += 1;
                covered += (drawn.height(p) > WATER_LEVEL) as usize;
                before += (probe.height(p) > WATER_LEVEL) as usize;
            }
            y += 3.0;
        }
        println!("{wet} water points, {covered} drawn under ground ({before} with the shore uncut), {} pieces cut", drawn.cut_len());
        assert!(wet > 1000, "the old town has its river ({wet})");
        // A few points at the ends of cut runs and beside bridge abutments.
        assert!(covered * 200 <= wet, "{covered} of {wet} water points drawn under ground");
        assert!(covered * 10 <= before, "the cut shore draws the water ({covered} covered, {before} uncut)");
    }

    /// [r43-surf] A quay's bed runs on into the sea floor drawn beyond it:
    /// no step at the strip's edge anywhere on a city's shore.
    #[test]
    fn a_quays_bed_meets_the_floor_beyond_it() {
        let (w, _, _) = crate::citygen::generate_world(crate::citygen::CityPreset::CoastalRiver, 2);
        let probe = TerrainProbe::new(&w);
        let shore = CutShore::new(&w, &probe, &[]);
        let drawn = crate::drawn_ground::DrawnGround::new(&w);
        // (In a hole, a neighbor's strip say, there is no floor to meet.)
        let holes = crate::holes::HoleSet::new(crate::holes::ground_holes(&w));
        let (mut n, mut was) = (0, 0.0f32);
        for pc in cut_pieces(&w, &probe) {
            for s in [0.2, 0.5, 0.8] {
                // (Just past the edge, on the ground left standing.)
                let p = pc.at(s, pc.width + 0.05);
                let floor = drawn.height(&w, p) - 0.08;
                if !w.landscape.is_water(p) || floor > WATER_LEVEL - 0.4 || holes.contains(p) {
                    continue;
                }
                n += 1;
                // (As it was: always this deep.)
                was = was.max(floor - probe.height(p).min(WATER_LEVEL - 4.7));
                let end = shore.strip_end(&pc, s);
                assert!((end - floor).abs() < 0.12, "at {p}: the bed ends at {end}, the floor is at {floor}");
            }
        }
        assert!(n > 100 && was > 2.0, "{n} places, the old step {was}");
    }

    /// [r45-crew] The bed of a cut shore has the color of the ground's beside it,
    /// to the very ends of the cut (they were sand, and lay on the bed of a
    /// stream like light plates).
    #[test]
    fn the_bed_of_a_cut_shore_is_the_ground_s_mud() {
        for (preset, seed) in [(crate::citygen::CityPreset::CoastalRiver, 2), (crate::citygen::CityPreset::OldTown, 2)] {
            let (w, _, _) = crate::citygen::generate_world(preset, seed);
            let (palette, mut g) = (Palette::default(), Geometry::default());
            water_edges(&w, &palette, &mut g);
            let m = g.part(Surface::Dirt);
            // What looks up, by its corners.
            let bin = |x: f32, y: f32| ((x * 50.0).round() as i32, (y * 50.0).round() as i32);
            let mut at: HashMap<(i32, i32), Vec<(f32, [f32; 4])>> = HashMap::new();
            for (k, p) in m.positions.iter().enumerate().filter(|(k, _)| m.normals[*k][1] > 0.5) {
                at.entry(bin(p[0], p[2])).or_default().push((p[1], m.colors[k]));
            }
            let probe = TerrainProbe::new(&w);
            let shore = CutShore::new(&w, &probe, probe.cut_shore());
            let (mud, sand) = (rgba(crate::terrain::bed_color(&w.landscape, &palette)), rgba(mul(SHORE_SAND, 0.5)));
            // Where the bed ends and the ground's own begins: all along the far
            // side of every strip.
            let (mut rims, mut bare, mut other) = (0, 0, Vec::new());
            for e in shore.edges.iter().filter(|e| e.foot < e.pc.width - 0.05) {
                for s in shore.bends(e).0 {
                    let (p, h) = (CutShore::point(&e.pc, s, e.pc.width), shore.height(e, s, e.pc.width));
                    let (x, y) = bin(p.x, p.y);
                    let here: Vec<[f32; 4]> = (-1..=1).flat_map(|j| (-1..=1).map(move |i| (x + i, y + j))).filter_map(|c| at.get(&c)).flatten().filter(|(z, _)| (z - h).abs() < 0.03).map(|(_, c)| *c).collect();
                    rims += 1;
                    if here.is_empty() {
                        bare += 1;
                    } else if !here.contains(if e.beach { &sand } else { &mud }) {
                        other.push((p, h, here[0]));
                    }
                }
            }
            println!("{preset:?}: {rims} places along the beds' far sides, {bare} without a face");
            assert!(rims > 200 && bare * 20 < rims, "{preset:?}: {bare} of {rims} without a face");
            assert!(other.is_empty(), "{preset:?}: {} of {rims} in another color than the ground's bed, {:?}", other.len(), other.first());
        }
    }

    /// [r43-surf] No slit in the ground along a cut shore: the banks' tops
    /// and the sides where a run of them ends meet the ground as drawn. (The
    /// banks stood on the simulation's own ground, up to 1.6 m under the grass
    /// raised to the coast's bank, and the harbor showed blue through it.)
    #[test]
    fn a_cut_shore_meets_the_drawn_ground_all_around() {
        for (preset, seed) in [(crate::citygen::CityPreset::CoastalRiver, 2), (crate::citygen::CityPreset::OldTown, 2)] {
            let (w, _, _) = crate::citygen::generate_world(preset, seed);
            let probe = TerrainProbe::new(&w);
            let shore = CutShore::new(&w, &probe, probe.cut_shore());
            let mut g = Geometry::default();
            water_edges(&w, &Palette::default(), &mut g);
            // The banks' and the beds' own corners, by the centimeter.
            let bin = |x: f32, y: f32| ((x * 50.0).round() as i32, (y * 50.0).round() as i32);
            let mut at: HashMap<(i32, i32), Vec<f32>> = HashMap::new();
            for p in &g.part(Surface::Dirt).positions {
                at.entry(bin(p[0], p[2])).or_default().push(p[1]);
            }
            let met = |p: Vec2, h: f32| {
                let (x, y) = bin(p.x, p.y);
                (-1..=1).any(|j| (-1..=1).any(|i| at.get(&(x + i, y + j)).is_some_and(|v| v.iter().any(|z| (z - h).abs() < 0.03))))
            };
            // The ground mesh itself, what the holes leave of it.
            let mesh = crate::drawn_ground::DrawnGround::new(&w);
            let holes = crate::holes::HoleSet::new(crate::holes::ground_holes(&w));
            let lots: Vec<&Vec<Vec2>> = w.lots.values().map(|l| &l.polygon).collect();
            let built = |p: Vec2| crate::drawn_ground::street_surface(&w, p).is_some() || lots.iter().any(|l| nd_sim::geom::point_in_polygon(p, l) || nd_sim::geom::distance_to_outline(p, l) < 1.0);
            let (mut banks, mut sides, mut raised) = (0, 0, 0);
            for e in &shore.edges {
                let mut line = |a: Vec2, b: Vec2, off: Vec2, n: &mut usize| {
                    for t in probe.breaks(a, b) {
                        let p = a.lerp(b, t);
                        let h = shore.ground(p);
                        // (Where the next strip lies right beyond, no ground is left.)
                        assert!(shore.strips.contains(p + off * 2.5) || met(p, h), "{preset:?}: the cut is open at {p}, the ground at {h}");
                        let q = p + off;
                        // (On a street or a lot that is what is drawn.)
                        if !holes.contains(q) && !built(q) {
                            assert!((mesh.height(&w, q) - 0.08 - h).abs() < 0.1, "{preset:?}: the ground is drawn at {} by {p}, not {h}", mesh.height(&w, q) - 0.08);
                            *n += 1;
                            raised += (h > probe.height(p) + 0.1) as usize;
                        }
                    }
                };
                if e.wall.is_empty() {
                    line(e.pc.a, e.pc.b, -e.pc.na.lerp(e.pc.nb, 0.5) * 0.02, &mut banks);
                }
                let along = (e.pc.b - e.pc.a).normalize_or_zero() * 0.02;
                if e.beside[0].is_none() {
                    line(e.pc.a, e.pc.a + e.pc.na * e.pc.width, -along, &mut sides);
                }
                if e.beside[1].is_none() {
                    line(e.pc.b, e.pc.b + e.pc.nb * e.pc.width, along, &mut sides);
                }
            }
            println!("{preset:?}: {banks} places along banks, {sides} along sides, {raised} on raised ground");
            assert!(banks > 100 && sides > 5 && (raised > 20 || preset != crate::citygen::CityPreset::CoastalRiver), "{banks} {sides} {raised}");
        }
    }
}
