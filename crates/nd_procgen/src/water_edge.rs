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
//! down into the water where the bank is high, a short earth bank where it
//! is low, and the bed below.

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
/// Less sand than this along the shore between two cut runs, meters, is none:
/// it narrows from either side (`terrain::coast`'s `CUT_TAPER`).
pub(crate) const SAND_ROOM: f32 = 36.0;
/// [r19-beach] A beach's sand at the water (the beaches' own sand colour).
const SHORE_SAND: [f32; 3] = [0.74, 0.66, 0.48];
/// The bed along a cut shore, and a wall's foot.
pub const EDGE_BED: f32 = WATER_LEVEL - 1.5;

/// One piece of shore: `a` to `b` on the waterline, `na`, `nb` pointing
/// into the water, `width` how far the strip reaches.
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
        self.a.lerp(self.b, s) + self.na.lerp(self.nb, s).normalize_or_zero() * t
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
    out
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
    /// A stone wall, not a bank of earth or a beach's sand.
    walled: bool,
    /// [r19-beach] (BF4) On a public beach: its shore shelves into the water
    /// as wet sand, never behind a quay wall.
    beach: bool,
    /// The highest the drawn ground stands along its shore line.
    high: f32,
    /// How far out the bank's foot is.
    foot: f32,
    /// Beside its two ends: the foot of the piece that goes on there, or
    /// none where the shore is not cut.
    beside: [Option<f32>; 2],
}

/// [r43-surf] The cut shore on the ground as drawn, raised to the coast's
/// bank and sand (`terrain::coast`): on the simulation's ground alone, which
/// dips early, the banks hung a meter under the grass behind them.
struct CutShore<'a> {
    probe: &'a TerrainProbe<'a>,
    coast: &'a Coast,
    edges: Vec<Edge>,
}

impl<'a> CutShore<'a> {
    fn new(world: &World, probe: &'a TerrainProbe<'a>, cut: &[ShorePiece]) -> Self {
        let coast = probe.coast();
        let beaches: Vec<&Vec<Vec2>> = world.lots.values().filter(|l| l.shore.beach && l.polygon.len() >= 3).map(|l| &l.polygon).collect();
        let mut edges: Vec<Edge> = cut
            .iter()
            .map(|&pc| {
                let mid = pc.a.lerp(pc.b, 0.5);
                let beach = beaches.iter().any(|poly| nd_sim::geom::point_in_polygon(mid, poly) || nd_sim::geom::distance_to_outline(mid, poly) < 4.0);
                let high = probe.breaks(pc.a, pc.b).into_iter().map(|t| probe.height_with_coast(coast, pc.a.lerp(pc.b, t))).fold(f32::MIN, f32::max);
                let walled = high > WALL_FROM && !beach;
                // At the line for a wall, a meter out for an earth bank, a
                // few for a beach's sand.
                let foot = if walled { 0.0 } else if beach { 5.0f32.min(pc.width * 0.5) } else { 1.0 };
                Edge { pc, walled, beach, high, foot, beside: [None; 2] }
            })
            .collect();
        // Which end meets which (a ring's last piece meets its first).
        let bin = |p: Vec2| (p.x.floor() as i32, p.y.floor() as i32);
        let mut ends: HashMap<(i32, i32), Vec<(Vec2, usize, f32)>> = HashMap::new();
        for e in &edges {
            ends.entry(bin(e.pc.a)).or_default().push((e.pc.a, 0, e.foot));
            ends.entry(bin(e.pc.b)).or_default().push((e.pc.b, 1, e.foot));
        }
        for e in &mut edges {
            for (k, p) in [e.pc.a, e.pc.b].into_iter().enumerate() {
                let (x, y) = bin(p);
                e.beside[k] = (-1..=1).flat_map(|j| (-1..=1).map(move |i| (x + i, y + j))).filter_map(|c| ends.get(&c)).flatten().find(|(q, end, _)| *end == 1 - k && q.distance(p) < 0.02).map(|x| x.2);
            }
        }
        Self { probe, coast, edges }
    }

    fn ground(&self, p: Vec2) -> f32 {
        self.probe.height_with_coast(self.coast, p)
    }

    /// The bed's height at a strip's far edge, at `p`: that of the ground
    /// drawn beyond it, or deep where that ground stands over the water.
    /// It was always deep, and the step up to the floor beyond (3 to 4 m)
    /// showed through the clear water as a dark border along every quay.
    fn strip_end(&self, p: Vec2) -> f32 {
        let ground = self.ground(p);
        if ground < WATER_LEVEL - 0.3 { ground } else { bed_at(STRIP) }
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
            let end = self.strip_end(Self::point(&e.pc, s, e.pc.width));
            EDGE_BED + (end - EDGE_BED) * ((t - e.foot) / (e.pc.width - e.foot).max(0.01)).min(1.0)
        };
        let k = Self::opening(e, s);
        if k > 0.0 { own + (self.ground(Self::point(&e.pc, s, t)) - own) * k } else { own }
    }

    /// Where a piece's surface bends, along it (0..1) and out over the strip
    /// (meters): at its foot, and where the ground it meets does.
    fn bends(&self, e: &Edge) -> (Vec<f32>, Vec<f32>) {
        let pc = &e.pc;
        let far = |p: Vec2, n: Vec2| p + n * pc.width;
        let mut ss = self.probe.breaks(pc.a, pc.b);
        ss.extend(self.probe.breaks(far(pc.a, pc.na), far(pc.b, pc.nb)));
        let mut ts = vec![0.0, e.foot, pc.width];
        for (p, n, _) in [(pc.a, pc.na, e.beside[0]), (pc.b, pc.nb, e.beside[1])].into_iter().filter(|x| x.2.is_none()) {
            ts.extend(self.probe.breaks(p, far(p, n)).into_iter().map(|t| t * pc.width));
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

    /// The drawn ground's height at `p`.
    pub fn height(&self, p: Vec2) -> f32 {
        let key = ((p.x / 16.0).floor() as i32, (p.y / 16.0).floor() as i32);
        for &k in self.bins.get(&key).into_iter().flatten() {
            let e = &self.cut.edges[k as usize];
            let [t0, t1] = e.pc.triangles();
            if nd_sim::geom::point_in_polygon(p, &t0) || nd_sim::geom::point_in_polygon(p, &t1) {
                let (s, on) = nd_sim::geom::project_on_segment(p, e.pc.a, e.pc.b);
                return self.cut.height(e, s, p.distance(on).min(e.pc.width));
            }
        }
        self.cut.ground(p)
    }
}

/// The natural bed `t` meters out from the shore (as the landscape carves
/// it), at least [`EDGE_BED`] deep.
fn bed_at(t: f32) -> f32 {
    (WATER_LEVEL - 1.2 - t.min(10.0) * 0.35).min(EDGE_BED)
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
    culverts(&world.landscape, probe, stone, wet, &mut under);
    let earth = mul(mix(palette.ground, [0.3, 0.26, 0.2], 0.5), 0.8);
    let mud = mul(mix(palette.ground, [0.25, 0.22, 0.16], 0.6), 0.6);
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
            let own = if t[0] < e.foot { earth } else { mud };
            for s in ss.windows(2) {
                let at = |s: f32, t: f32| v(CutShore::point(pc, s, t), shore.height(e, s, t));
                let k = CutShore::opening(e, (s[0] + s[1]) * 0.5);
                ground.quad_facing([at(s[0], t[0]), at(s[1], t[0]), at(s[1], t[1]), at(s[0], t[1])], Vec3::Y, rgba(mix(own, sand, k)));
            }
        }
        // The side of a bank that reaches further out than its neighbor.
        for (k, p, n) in [(0, pc.a, pc.na), (1, pc.b, pc.nb)] {
            if let Some(foot) = e.beside[k].filter(|f| *f < e.foot) {
                let out = (pc.a - pc.b).normalize_or_zero() * if k == 0 { 1.0 } else { -1.0 };
                let top = shore.ground(p);
                ground.tri_facing(v(p, top), v(p + n * foot, EDGE_BED), v(p + n * e.foot, EDGE_BED), Vec3::new(out.x, 0.0, out.y), rgba(earth));
            }
        }
        if e.walled {
            // A quay wall: stone from under the water to a coping over the
            // bank, dark and wet below the waterline.
            // [r17-fixes] (photo 2026-11-24 F5) A level coping along the
            // piece, at its highest bank: following the 8 m ground cells'
            // heights the wall's top ran up and down in a saw-tooth under
            // the lots above.
            let level = e.high.max(0.6) + 0.2;
            let wall = g.part(Surface::Stone);
            let back = -into * 0.5;
            wall.quad_facing([v(pc.a, EDGE_BED), v(pc.b, EDGE_BED), v(pc.b, 0.35), v(pc.a, 0.35)], into3, rgba(wet));
            wall.quad_facing([v(pc.a, 0.35), v(pc.b, 0.35), v(pc.b, level), v(pc.a, level)], into3, rgba(stone));
            // The coping, half a meter back over the bank.
            wall.quad_facing([v(pc.a, level), v(pc.b, level), v(pc.b + back, level), v(pc.a + back, level)], Vec3::Y, rgba(mul(stone, 1.1)));
            // Its end, where no wall goes on.
            for (k, p) in [(0, pc.a), (1, pc.b)] {
                if e.beside[k] != Some(0.0) {
                    let out = (pc.a - pc.b).normalize_or_zero() * if k == 0 { 1.0 } else { -1.0 };
                    wall.quad_facing([v(p, EDGE_BED), v(p + back, EDGE_BED), v(p + back, level), v(p, level)], Vec3::new(out.x, 0.0, out.y), rgba(stone));
                }
            }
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
/// out of a blank wall.
fn culverts(land: &Landscape, probe: &TerrainProbe, stone: [f32; 3], wet: [f32; 3], g: &mut Geometry) {
    if land.is_flat() {
        return;
    }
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
            if dir == Vec2::ZERO || end.x.abs() > half || end.y.abs() > half || land.is_water(end + dir * (hw + 2.0)) {
                continue;
            }
            // The headwall across the cap, half way into it.
            let end = end + dir * (hw * 0.5);
            let side = dir.perp();
            let (a, b) = (end - side * hw, end + side * hw);
            let into = Vec3::new(-dir.x, 0.0, -dir.y);
            let top = probe.height(end + dir * 1.5).max(0.6) + 0.25;
            let wall = g.part(Surface::Concrete);
            wall.quad_facing([v(b, EDGE_BED), v(a, EDGE_BED), v(a, 0.35), v(b, 0.35)], into, rgba(wet));
            wall.quad_facing([v(b, 0.35), v(a, 0.35), v(a, top), v(b, top)], into, rgba(stone));
            let back = dir * 0.6;
            wall.quad_facing([v(b, top), v(a, top), v(a + back, top), v(b + back, top)], Vec3::Y, rgba(mul(stone, 1.1)));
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

    #[test]
    fn a_shore_piece_is_two_triangles_into_the_water() {
        let pc = ShorePiece { a: Vec2::ZERO, b: Vec2::new(6.0, 0.0), na: Vec2::Y, nb: Vec2::Y, width: STRIP };
        let [t0, t1] = pc.triangles();
        assert_eq!(t0.len(), 3);
        assert!(t0.iter().chain(&t1).all(|p| p.y >= 0.0 && p.y <= STRIP));
        assert!((pc.at(0.5, 3.0) - Vec2::new(3.0, 3.0)).length() < 1e-4);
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
                was = was.max(floor - probe.height(p).min(bed_at(pc.width)));
                let end = shore.strip_end(p);
                assert!((end - floor).abs() < 0.12, "at {p}: the bed ends at {end}, the floor is at {floor}");
            }
        }
        assert!(n > 100 && was > 2.0, "{n} places, the old step {was}");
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
                        assert!(met(p, h), "{preset:?}: the cut is open at {p}, the ground at {h}");
                        let q = p + off;
                        // (On a street or a lot that is what is drawn.)
                        if !holes.contains(q) && !built(q) {
                            assert!((mesh.height(&w, q) - 0.08 - h).abs() < 0.1, "{preset:?}: the ground is drawn at {} by {p}, not {h}", mesh.height(&w, q) - 0.08);
                            *n += 1;
                            raised += (h > probe.height(p) + 0.1) as usize;
                        }
                    }
                };
                if !e.walled {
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

    #[test]
    fn the_bed_deepens_out_from_the_shore() {
        assert!(bed_at(0.0) <= EDGE_BED);
        assert!(bed_at(10.0) < bed_at(2.0));
    }
}
