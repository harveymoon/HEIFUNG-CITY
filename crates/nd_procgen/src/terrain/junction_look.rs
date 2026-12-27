//! [r27-junctionlook] The complex junctions of a city (grade separations,
//! ramps, interchanges, rings meeting other ways) and the drawn defects
//! round them, for probes and tests: the ground drawn over a road's
//! surface, earthwork walls standing as loose blocks or stepping up and
//! down, and flat concrete aprons beside an underpass.

use glam::{Vec2, Vec3};
use nd_sim::roads::SegmentId;
use nd_sim::World;

/// A complex junction: where, how far it reaches, and what makes it one.
#[derive(Clone, Debug)]
pub struct JunctionSpot {
    pub at: Vec2,
    pub radius: f32,
    pub why: String,
}

/// Counts of what is drawn wrong round a set of junctions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JunctionDefects {
    /// Road surface samples (a 1 m grid over lanes and pavements).
    pub road_samples: usize,
    /// Of them, those where the ground mesh is cut out (a hole: no ground
    /// is drawn there, so none can stand over the road).
    pub road_samples_in_holes: usize,
    /// Of the rest, those with the drawn ground more than 5 cm above.
    pub terrain_over_road: usize,
    /// Samples (0.5 m grid) over the holes in the ground mesh (under ways
    /// and lots, along the shore), and those with nothing drawn over them
    /// (`uncovered_hole_samples`): the sky seen through the ground.
    pub hole_samples: usize,
    pub hole_uncovered: usize,
    /// Earthwork wall pieces drawn (`earthwork_wall_pieces`).
    pub wall_pieces: usize,
    /// Walls shorter than 8 m standing alone (runs chained where one ends
    /// where the next begins).
    pub loose_wall_pieces: usize,
    /// Where a wall's top jumps more than 0.5 m: at a joint, or across a gap
    /// of up to 6 m to the next wall on the same side.
    pub wall_steps: usize,
    /// Metres of wall whose coping's back edge stands more than 0.3 m over
    /// the drawn ground with nothing closing the gap under it (a slab
    /// floating over the grass), or lies more than 0.3 m under it (the
    /// grass over the wall's top).
    pub floating_wall_m: f32,
    pub buried_wall_m: f32,
    /// Flat concrete (m2) drawn beside an underpass's lower way, past its
    /// wall faces.
    pub apron_m2: f32,
}

fn seg_why(w: &World, sid: SegmentId) -> Option<&'static str> {
    let s = w.roads.segment(sid);
    if s.ramp {
        Some("ramp")
    } else if s.is_motorway() {
        Some("highway")
    } else if s.ring {
        Some("ring")
    } else if s.bridge || s.viaduct {
        Some("deck")
    } else {
        None
    }
}

/// The complex junctions: every underpass (a way over another), every node
/// where a ramp, highway, ring or deck meets a way of another kind, and
/// every node whose ways' heights differ by 1.5 m or more, gathered into
/// clusters 80 m across.
pub fn complex_junctions(w: &World) -> Vec<JunctionSpot> {
    let roads = &w.roads;
    let mut pts: Vec<(Vec2, String)> = Vec::new();
    for u in &w.ground.underpasses {
        pts.push((u.at, "grade separation".into()));
    }
    for (k, n) in roads.nodes.iter().enumerate() {
        let segs: Vec<SegmentId> = n.segments.iter().copied().filter(|&s| roads.segment(s).alive).collect();
        if segs.len() < 2 {
            continue;
        }
        let kinds: Vec<Option<&str>> = segs.iter().map(|&s| seg_why(w, s)).collect();
        let special: Vec<&str> = kinds.iter().flatten().copied().collect();
        let mixed = !special.is_empty() && (kinds.iter().any(|k| k.is_none()) || special.iter().any(|k| *k != special[0]));
        // A ramp leaving or joining its highway is a merge, not a junction
        // of its own; a ramp meeting a street is.
        let ramp_to_street = kinds.iter().any(|k| *k == Some("ramp")) && kinds.iter().any(|k| k.is_none());
        let ring_join = kinds.iter().any(|k| *k == Some("ring")) && kinds.iter().any(|k| *k != Some("ring"));
        let z = |s: SegmentId| {
            let t = if roads.segment(s).a.0 as usize == k { 0.05 } else { 0.95 };
            w.road_height(s, t)
        };
        let hs: Vec<f32> = segs.iter().map(|&s| z(s)).collect();
        let spread = hs.iter().fold(f32::MIN, |a, b| a.max(*b)) - hs.iter().fold(f32::MAX, |a, b| a.min(*b));
        let why = if ramp_to_street {
            "ramp meets street"
        } else if ring_join {
            "ring junction"
        } else if spread >= 1.5 && segs.len() >= 3 {
            "split-level node"
        } else if mixed && segs.len() >= 3 {
            "mixed junction"
        } else {
            continue;
        };
        pts.push((n.pos, why.into()));
    }
    // Cluster.
    let mut spots: Vec<(Vec<Vec2>, Vec<String>)> = Vec::new();
    for (p, why) in pts {
        match spots.iter_mut().find(|(ps, _)| ps.iter().any(|q| q.distance(p) < 80.0)) {
            Some((ps, ws)) => {
                ps.push(p);
                if !ws.contains(&why) {
                    ws.push(why);
                }
            }
            None => spots.push((vec![p], vec![why])),
        }
    }
    // Merge clusters that grew into each other.
    let mut merged = true;
    while merged {
        merged = false;
        'outer: for i in 0..spots.len() {
            for j in i + 1..spots.len() {
                if spots[i].0.iter().any(|a| spots[j].0.iter().any(|b| a.distance(*b) < 80.0)) {
                    let (ps, ws) = spots.remove(j);
                    spots[i].0.extend(ps);
                    for x in ws {
                        if !spots[i].1.contains(&x) {
                            spots[i].1.push(x);
                        }
                    }
                    merged = true;
                    break 'outer;
                }
            }
        }
    }
    let mut out: Vec<JunctionSpot> = spots
        .into_iter()
        .map(|(ps, ws)| {
            let c = ps.iter().copied().sum::<Vec2>() / ps.len() as f32;
            let r = ps.iter().map(|p| p.distance(c)).fold(0.0f32, f32::max) + 50.0;
            JunctionSpot { at: c, radius: r, why: format!("{} ({} nodes)", ws.join(", "), ps.len()) }
        })
        .collect();
    out.sort_by(|a, b| (a.at.x, a.at.y).partial_cmp(&(b.at.x, b.at.y)).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// The drawn defects within `areas` (centre, radius).
pub fn junction_look_defects(w: &World, areas: &[(Vec2, f32)]) -> JunctionDefects {
    let within = |p: Vec2| areas.iter().any(|(c, r)| p.distance(*c) <= *r);
    let mut d = JunctionDefects::default();
    if w.landscape.is_flat() && !w.relief {
        return d;
    }
    let s = terrain_over_road_samples(w, areas);
    d.road_samples = s.samples;
    d.road_samples_in_holes = s.in_holes;
    d.terrain_over_road = s.over.len();
    let (n, open) = uncovered_hole_samples(w, areas);
    d.hole_samples = n;
    d.hole_uncovered = open.len();
    wall_defects(w, &super::earthwork_wall_pieces(w), areas, &mut d);
    d.apron_m2 = super::underpass_apron_area(w, &within);
    d
}

/// The wall counts of `d` (pieces, loose walls, steps, floating and buried
/// copings) for the wall runs `pieces` within `areas`.
pub fn wall_defects(w: &World, pieces: &[Vec<super::WallPiece>], areas: &[(Vec2, f32)], d: &mut JunctionDefects) {
    let within = |p: Vec2| areas.iter().any(|(c, r)| p.distance(*c) <= *r);
    let probe = crate::lot_ground::TerrainProbe::new(w);
    for run in pieces {
        for p in run.iter().filter(|p| within((p.a + p.b) * 0.5)) {
            let half = p.a.distance(p.b) * 0.5;
            for (q, top, foot) in [(p.a, p.top_a, p.outer_foot.map(|f| f.0)), (p.b, p.top_b, p.outer_foot.map(|f| f.1))] {
                let g = probe.height(q + p.out * (p.back + 0.05));
                let closed = foot.is_some_and(|f| f <= g + 0.05);
                if top > g + 0.3 && !closed {
                    d.floating_wall_m += half;
                } else if top < g - 0.3 {
                    d.buried_wall_m += half;
                }
            }
        }
        d.wall_pieces += run.iter().filter(|p| within((p.a + p.b) * 0.5)).count();
        for k in 1..run.len() {
            if within(run[k].a) && (run[k].top_a - run[k - 1].top_b).abs() > 0.5 && run[k].a.distance(run[k - 1].b) < 0.5 {
                d.wall_steps += 1;
            }
        }
    }
    // Chain the runs: one wall where a run's end meets another's end (the
    // next way's wall carrying on at a mitred node).
    let runs: Vec<&Vec<super::WallPiece>> = pieces.iter().filter(|r| !r.is_empty()).collect();
    let mut parent: Vec<usize> = (0..runs.len()).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let ends = |r: &[super::WallPiece]| [r[0].a, r[r.len() - 1].b];
    let mut bins: std::collections::HashMap<(i32, i32), Vec<usize>> = Default::default();
    let key = |p: Vec2| ((p.x / 8.0).floor() as i32, (p.y / 8.0).floor() as i32);
    for (i, r) in runs.iter().enumerate() {
        for e in ends(r) {
            bins.entry(key(e)).or_default().push(i);
        }
    }
    let near = |p: Vec2| -> Vec<usize> {
        let (i, j) = key(p);
        let mut v = Vec::new();
        for dj in -1..=1 {
            for di in -1..=1 {
                if let Some(b) = bins.get(&(i + di, j + dj)) {
                    v.extend(b.iter().copied());
                }
            }
        }
        v.sort_unstable();
        v.dedup();
        v
    };
    for (i, r) in runs.iter().enumerate() {
        for e in ends(r) {
            for j in near(e) {
                if j != i && ends(runs[j]).iter().any(|f| f.distance(e) < 0.6) {
                    let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                    parent[a] = b;
                }
            }
        }
    }
    let mut length: std::collections::HashMap<usize, (f32, bool)> = Default::default();
    for (i, r) in runs.iter().enumerate() {
        let k = root(&mut parent, i);
        let e = length.entry(k).or_insert((0.0, false));
        e.0 += r.iter().map(|p| p.a.distance(p.b)).sum::<f32>();
        e.1 |= r.iter().any(|p| within((p.a + p.b) * 0.5));
    }
    d.loose_wall_pieces += length.values().filter(|(l, inside)| *inside && *l < 8.0).count();
    // Steps between walls: a run's end and the nearest other run's end on
    // the same side within 6 m, their tops more than 0.5 m apart, with no
    // way passing between them (two walls either side of a street crossing
    // the cutting each end there, as built).
    for (i, r) in runs.iter().enumerate() {
        let (l, f) = (&r[r.len() - 1], &r[0]);
        for (e, top, out) in [(l.b, l.top_b, l.out), (f.a, f.top_a, f.out)] {
            if !within(e) {
                continue;
            }
            let mut best: Option<(f32, f32)> = None;
            for j in near(e) {
                if j == i || root(&mut parent, j) == root(&mut parent, i) && ends(runs[j]).iter().any(|x| x.distance(e) < 0.6) {
                    continue;
                }
                let o = runs[j];
                let (ol, of) = (&o[o.len() - 1], &o[0]);
                for (x, xt, xo) in [(ol.b, ol.top_b, ol.out), (of.a, of.top_a, of.out)] {
                    let dist = x.distance(e);
                    let mid = (x + e) * 0.5;
                    let crossed = super::works::on_other_way(&w.roads, r[0].sid, mid) || super::works::on_other_way(&w.roads, o[0].sid, mid);
                    if dist <= 6.0 && xo.dot(out) > 0.7 && !crossed && best.is_none_or(|(bd, _)| dist < bd) {
                        best = Some((dist, xt));
                    }
                }
            }
            if best.is_some_and(|(_, xt)| (xt - top).abs() > 0.5) {
                d.wall_steps += 1;
            }
        }
    }
}

/// Road surface samples within some areas: how many, how many lie in a
/// hole of the ground mesh, and those (outside the holes) with the drawn
/// ground more than 5 cm over the surface: (way, point, how far above).
pub struct RoadSamples {
    pub samples: usize,
    pub in_holes: usize,
    pub over: Vec<(SegmentId, Vec2, f32)>,
}

/// The streets as drawn: every way above the ground.
pub(super) fn drawn_streets(w: &World) -> crate::surface::Geometry {
    of_streets(w, crate::street::generate_street)
}

/// [r45-raised] What the raised ways stand on: decks, parapets, columns.
pub fn raised_ways(w: &World) -> crate::surface::Geometry {
    let mut g = of_streets(w, crate::street::street_decks);
    g.append(&raised_paths(w));
    g
}

/// The raised footpaths' decks, and every raised way's columns.
fn raised_paths(w: &World) -> crate::surface::Geometry {
    let mut g = crate::surface::Geometry::default();
    super::viaducts(w, &mut g, [0.5; 3], [0.5; 3]);
    g
}

/// What `draw` makes of the ways above the ground.
fn of_streets(w: &World, draw: impl Fn(&crate::street::StreetInput) -> crate::surface::Geometry) -> crate::surface::Geometry {
    use crate::street::{StreetInput, StreetLayer};
    let pal = crate::palette::Palette::default();
    let heights: &[f32] = if w.relief { &w.road_z } else { &[] };
    let inner: &[Vec<(f32, f32)>] = if w.relief { &w.road_inner } else { &[] };
    let floors = super::Floors::around_streets(w);
    draw(&StreetInput { roads: &w.roads, net: &w.traffic.net, land_value: &w.land_value, palette: &pal, seed: w.config.seed, heights, inner, layer: StreetLayer::Surface, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &w.midblock_zebras(), floors: floors.as_ref() })
}

/// The level pieces of the streets as drawn (carriageways, sidewalks, curb
/// tops, junction pads), on a grid.
#[derive(Default)]
pub(crate) struct StreetTops(std::collections::HashMap<(i32, i32), Vec<[Vec3; 3]>>);

impl StreetTops {
    const CELL: f32 = 8.0;

    pub(crate) fn new(g: &crate::surface::Geometry) -> Self {
        use crate::surface::Surface::*;
        let mut tops = Self::default();
        for s in [Asphalt, WornAsphalt, Paving, WornPaving, Concrete, WornConcrete, Tactile] {
            tops.add(g.get(s), 0.7);
        }
        tops
    }

    /// Take in the triangles of `m` that face up (their normal's height at
    /// least `up`).
    pub(crate) fn add(&mut self, m: &crate::mesh::MeshData, up: f32) {
        let key = |v: f32| (v / Self::CELL).floor() as i32;
        for t in m.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
            let n = (b - a).cross(c - a);
            if n.length_squared() < 1e-8 || n.normalize().y < up {
                continue;
            }
            let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
            for x in key(lo.x)..=key(hi.x) {
                for z in key(lo.z)..=key(hi.z) {
                    self.0.entry((x, z)).or_default().push([a, b, c]);
                }
            }
        }
    }

    /// How high each piece over `p` lies there.
    pub(crate) fn over(&self, p: Vec2) -> impl Iterator<Item = f32> + '_ {
        let key = |v: f32| (v / Self::CELL).floor() as i32;
        self.0.get(&(key(p.x), key(p.y))).into_iter().flatten().filter_map(move |[a, b, c]| {
            let [pa, pb, pc] = [a, b, c].map(|v| Vec2::new(v.x, v.z) - p);
            let (u, v, k) = (pb.perp_dot(pc), pc.perp_dot(pa), pa.perp_dot(pb));
            let sum = u + v + k;
            (sum.abs() > 1e-6 && [u, v, k].iter().all(|x| x / sum > -1e-4)).then(|| (u * a.y + v * b.y + k * c.y) / sum)
        })
    }

    /// The highest piece over `p` within 1.5 m of `near`.
    fn at(&self, p: Vec2, near: f32) -> Option<f32> {
        self.over(p).filter(|y| (y - near).abs() < 1.5).max_by(f32::total_cmp)
    }
}

/// What the ground mesh is cut out for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CutFor {
    Way,
    Lot,
    Shore,
}

/// Every hole in the ground mesh (a strip mine's pit aside).
fn cut_holes(w: &World, probe: &crate::lot_ground::TerrainProbe) -> Vec<(CutFor, Vec<Vec2>)> {
    std::iter::empty()
        .chain(probe.cut_ways().holes.iter().map(|h| (CutFor::Way, h.clone())))
        .chain(crate::lot_ground::lot_holes(w, probe).into_iter().map(|h| (CutFor::Lot, h)))
        .chain(crate::water_edge::water_holes(probe).into_iter().map(|h| (CutFor::Shore, h)))
        .collect()
}

/// The samples (0.5 m grid) over the holes in the ground mesh within `areas`
/// (`holes::ground_holes`, a strip mine's pit aside), and those where no
/// surface that can be seen from above is drawn: streets (lanes, sidewalks,
/// junction pads), waterworks (verges, floors and copings of the held ways,
/// underpasses, decks, the cut shore) or a lot's floor. [r44-bends] A deck
/// high over the ground hides nothing from a camera that looks in beside it,
/// and only the ways in cuttings and on fills were looked at: the sky showed
/// through the land beside streets, ramps and walls, and none of it counted.
/// With each whether nothing at all is drawn there, at any height: a hole
/// from straight above too.
pub fn uncovered_hole_samples(w: &World, areas: &[(Vec2, f32)]) -> (usize, Vec<(CutFor, Vec2, bool)>) {
    /// Higher over the ground than this a surface leaves a hole open.
    const OVERHEAD: f32 = 3.0;
    // (Past the map's edge the ground is `horizon::far_ground`'s, not cut.)
    let edge = w.landscape.land_half();
    let within = |p: Vec2| p.abs().max_element() < edge && areas.iter().any(|(c, r)| p.distance(*c) <= *r);
    let probe = crate::lot_ground::TerrainProbe::new(w);
    let holes: Vec<(CutFor, Vec<Vec2>)> = cut_holes(w, &probe).into_iter().filter(|(_, h)| h.iter().any(|p| within(*p))).collect();
    if holes.is_empty() {
        return (0, Vec::new());
    }
    let mut tops = StreetTops::default();
    let pal = crate::palette::Palette::default();
    for g in [drawn_streets(w), super::waterworks(w, &pal)] {
        for (_, m) in g.iter() {
            tops.add(m, 0.2);
        }
    }
    // (A lot's floor closes its hole however high over the slope it lies: its
    // sides are drawn with it.)
    let mut floors = StreetTops::default();
    floors.add(&crate::lot_ground::lot_ground(w, &pal).0, 0.2);
    let looked = crate::par::par_map(&holes, 64, |(cut, h)| {
        let (lo, hi) = nd_sim::geom::bounds(h);
        let (lo, hi) = ((lo * 2.0).floor(), (hi * 2.0).ceil());
        let mut out = Vec::new();
        for (x, y) in (lo.y as i32..hi.y as i32).flat_map(|y| (lo.x as i32..hi.x as i32).map(move |x| (x, y))) {
            let p = Vec2::new(x as f32, y as f32) * 0.5 + 0.25;
            if within(p) && nd_sim::geom::point_in_polygon(p, h) {
                let roof = w.ground_height(p).max(probe.height(p)) + OVERHEAD;
                let (closed, bare) = (tops.over(p).any(|top| top < roof), tops.over(p).next().is_none());
                out.push(((x, y), *cut, !closed && floors.over(p).next().is_none(), bare));
            }
        }
        out
    });
    // (Holes overlap: a point counts once.)
    let points: std::collections::BTreeMap<(i32, i32), (CutFor, bool, bool)> = looked.into_iter().flatten().map(|(k, cut, open, bare)| (k, (cut, open, bare))).collect();
    let open = points.iter().filter(|(_, (_, open, _))| *open).map(|(&(x, y), &(cut, _, bare))| (cut, Vec2::new(x as f32, y as f32) * 0.5 + 0.25, bare)).collect();
    (points.len(), open)
}

/// An opening at the edge of a hole in the ground mesh: what the hole is for,
/// where, how far under the edge of the land one looks in (or how far over it,
/// under the street or the lot), and whether it is under the land.
#[derive(Clone, Copy, Debug)]
pub struct SkyAt {
    pub cut: CutFor,
    pub at: Vec2,
    pub deep: f32,
    pub under_land: bool,
}

/// [r44-bends] Where the sky shows through the land beside a street, a wall or
/// a lot: each meter along the edges of the holes in the ground mesh within
/// `areas` looked at from above on a slant, both ways: out under the edge of
/// the land and in over it, under what is drawn in the hole. How many meters
/// can be seen, and those with a look that meets nothing drawn (faces only: a
/// wall's back is not drawn). [`uncovered_hole_samples`] looks straight down,
/// and a floor hides a missing wall from there.
pub fn sky_through_land(w: &World, areas: &[(Vec2, f32)]) -> (usize, Vec<SkyAt>) {
    /// How far under or over the land's edge the looks pass, how much they go
    /// down per meter, and how far they are followed before and after it.
    const OFF: [f32; 5] = [0.15, 0.6, 1.5, 3.0, 6.0];
    const DOWN: [f32; 3] = [2.7, 1.0, 0.36];
    const REACH: (i32, i32) = (30, 40);
    let edge = w.landscape.land_half();
    let within = |p: Vec2| p.abs().max_element() < edge - 1.0 && areas.iter().any(|(c, r)| p.distance(*c) <= *r);
    let probe = crate::lot_ground::TerrainProbe::new(w);
    let holes: Vec<(CutFor, Vec<Vec2>)> = cut_holes(w, &probe).into_iter().filter(|(_, h)| h.iter().any(|p| within(*p))).collect();
    let cut = crate::holes::HoleSet::new(crate::holes::ground_holes_with(w, &probe));
    let key = |x: f32, z: f32| ((x / 8.0).floor() as i32, (z / 8.0).floor() as i32);
    let mut cells: std::collections::HashMap<(i32, i32), Vec<[Vec3; 3]>> = Default::default();
    for g in works_meshes(w).into_iter().map(|(_, g)| g).chain([drawn_streets(w)]) {
        for (_, m) in g.iter() {
            for t in m.indices.chunks_exact(3) {
                let v = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
                let (lo, hi) = (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]));
                let (a, b) = (key(lo.x, lo.z), key(hi.x, hi.z));
                for c in (a.0..=b.0).flat_map(|x| (a.1..=b.1).map(move |z| (x, z))) {
                    cells.entry(c).or_default().push(v);
                }
            }
        }
    }
    let land = |q: Vec2| (!cut.contains(q)).then(|| if w.landscape.height(q) < 0.0 { probe.height(q).max(0.0) } else { probe.height(q) });
    // Everything in the upright plane through `p` along `out`, from 30 m
    // before to 40 m after it: pieces as lines (how far along and how high
    // their ends lie; their normal), and the ground each meter (None: cut).
    let slice = |p: Vec2, out: Vec2| {
        let (from, to) = (-REACH.1 as f32, REACH.1 as f32);
        let mut turns: Vec<f32> = vec![from, to];
        for (at, by) in [(p.x, out.x), (p.y, out.y)] {
            if by.abs() > 1e-4 {
                let (a, b) = ((at + by * from) / 8.0, (at + by * to) / 8.0);
                turns.extend((a.min(b).ceil() as i32..=a.max(b).floor() as i32).map(|k| (k as f32 * 8.0 - at) / by));
            }
        }
        turns.sort_by(f32::total_cmp);
        let mut lines: Vec<([Vec2; 2], Vec2)> = Vec::new();
        for m in turns.windows(2).map(|t| p + out * (t[0] + t[1]) * 0.5) {
            for v in cells.get(&key(m.x, m.y)).into_iter().flatten() {
                let flat = v.map(|c| Vec2::new(c.x, c.z) - p);
                let off = flat.map(|c| out.perp_dot(c));
                if off.iter().all(|o| *o > 0.0) || off.iter().all(|o| *o <= 0.0) {
                    continue;
                }
                let mut ends = [(0, 1), (1, 2), (2, 0)].into_iter().filter(|&(i, j)| (off[i] > 0.0) != (off[j] > 0.0)).map(|(i, j)| {
                    let t = off[i] / (off[i] - off[j]);
                    Vec2::new(flat[i].lerp(flat[j], t).dot(out), v[i].y + (v[j].y - v[i].y) * t)
                });
                if let (Some(a), Some(b)) = (ends.next(), ends.next()) {
                    let n = (v[1] - v[0]).cross(v[2] - v[0]);
                    lines.push(([a, b], Vec2::new(n.x * out.x + n.z * out.y, n.y)));
                }
            }
        }
        let ground: Vec<Option<f32>> = (-REACH.1..=REACH.1).map(|k| land(p + out * (k as f32 + 0.05 * (k as f32).signum()))).collect();
        (lines, ground)
    };
    let looked = crate::par::par_map(&holes, 16, |(what, h)| {
        let mut out = Vec::new();
        let ccw = nd_sim::geom::polygon_area(h) > 0.0;
        for (a, b) in h.iter().zip(h.iter().cycle().skip(1)) {
            let len = a.distance(*b);
            let n = len.ceil() as usize;
            for k in 0..n {
                let p = a.lerp(*b, (k as f32 + 0.5) / n as f32);
                let off = if ccw { -(*b - *a).perp() } else { (*b - *a).perp() } / len.max(1e-6);
                let beside = p + off * 0.15;
                if !within(p) || cut.contains(beside) || w.landscape.height(beside) < 0.3 {
                    continue;
                }
                let (lines, ground) = slice(p, off);
                let (h, along) = (probe.height(p), off);
                let (mut seen, mut open) = (false, Vec::new());
                // Does a look that passes `y0` high meet nothing? None: something
                // before the edge hides that from it.
                let look = |way: f32, down: f32, y0: f32| -> Option<bool> {
                    // (Along the look: `way * line.x`, going down.)
                    let faces = |from: f32, to: f32| {
                        lines.iter().any(|([a, b], n)| {
                            let (f, g) = (a.y + down * way * a.x - y0, b.y + down * way * b.x - y0);
                            let at = way * (a.x + (b.x - a.x) * f / (f - g));
                            // (A look right between two pieces meets both.)
                            let at = if (f > 0.0) != (g > 0.0) {
                                at
                            } else if f.abs().min(g.abs()) < 1e-3 {
                                way * if f.abs() < g.abs() { a.x } else { b.x }
                            } else {
                                return false;
                            };
                            at >= from && at <= to && way * n.x < down * n.y
                        })
                    };
                    let over = |k: i32| ground[(way as i32 * k + REACH.1) as usize].map(|g| y0 - down * k as f32 - g);
                    if (1..=REACH.0).any(|k| over(-k).is_some_and(|o| o < 0.0)) || faces(-REACH.0 as f32, -0.02) {
                        return None;
                    }
                    // Does it come down on the first of the land past a hole?
                    let on_edge = |k: i32| {
                        let (mut out, mut on) = (k as f32, (k + 1) as f32);
                        for _ in 0..7 {
                            let mid = (out + on) * 0.5;
                            *if land(p + along * way * mid).is_some() { &mut on } else { &mut out } = mid;
                        }
                        land(p + along * way * on).is_some_and(|g| y0 - down * on > g - 0.02)
                    };
                    // Meets the ground from above further on.
                    let lands = (1..REACH.1).any(|k| match (over(k), over(k + 1)) {
                        (Some(a), Some(b)) => a > 0.0 && b <= 0.0,
                        (None, Some(b)) => b <= 0.0 && on_edge(k),
                        _ => false,
                    }) || way < 0.0 && over(1).is_some_and(|o| o <= 0.0);
                    // (Still over what lies there at its end: it flies on.)
                    let last = y0 - down * REACH.1 as f32;
                    let above = || match ground[(way as i32 * REACH.1 + REACH.1) as usize] {
                        Some(g) => last > g,
                        None => lines.iter().any(|([a, b], _)| (way * a.x).max(way * b.x) > REACH.1 as f32 - 2.0 && a.y.min(b.y) < last),
                    };
                    Some(!lands && !faces(-0.02, REACH.1 as f32) && !above())
                };
                for (way, off, down) in [1.0f32, -1.0].into_iter().flat_map(|way| OFF.into_iter().flat_map(move |off| DOWN.map(|down| (way, off, down)))) {
                    let y0 = h - way * off;
                    let through = look(way, down, y0);
                    seen |= through.is_some();
                    // (Not through a crack of less than 3 cm.)
                    if through == Some(true) && look(way, down, y0 - 0.03) == Some(true) {
                        open.push((off, way > 0.0));
                    }
                }
                if seen {
                    let worst = open.into_iter().max_by(|a, b| a.0.total_cmp(&b.0));
                    out.push((p, worst.map(|(deep, under_land)| SkyAt { cut: *what, at: p, deep, under_land })));
                }
            }
        }
        out
    });
    let all: Vec<_> = looked.into_iter().flatten().collect();
    (all.len(), all.into_iter().filter_map(|(_, o)| o).collect())
}

/// The road surface samples within `areas` (a 1 m grid over each way's
/// lanes and pavements, not in a tunnel): how many, how many where the
/// ground mesh is cut out, and those elsewhere with the drawn ground more
/// than 5 cm above the surface.
pub fn terrain_over_road_samples(w: &World, areas: &[(Vec2, f32)]) -> RoadSamples {
    samples_under_ground(w, areas, 0.05, |sid, t, _| Some(w.road_height(sid, t)))
}

/// [r44-photo 2] The same against the streets as drawn: the samples where the
/// drawn ground lies over the pieces of the street (grass seen on the road).
/// The count above takes a way's surface for what is driven on, which its
/// drawn pieces can leave (`street_off_height`).
pub fn terrain_over_street_samples(w: &World, areas: &[(Vec2, f32)]) -> RoadSamples {
    let tops = StreetTops::new(&drawn_streets(w));
    samples_under_ground(w, areas, 0.0, |sid, t, p| w.roads.segment(sid).is_street().then(|| tops.at(p, w.road_height(sid, t))).flatten())
}

/// [r44-photo 2] How far the streets as drawn leave the height their traffic
/// runs at: the samples on the carriageways within `areas` whose drawn
/// surface is more than `slack` off it (way, point, how far above it).
pub fn street_off_height(w: &World, areas: &[(Vec2, f32)], slack: f32) -> Vec<(SegmentId, Vec2, f32)> {
    let tops = StreetTops::new(&drawn_streets(w));
    let mut off = Vec::new();
    each_road_sample(w, areas, |sid, t, p, side| {
        let seg = w.roads.segment(sid);
        if !seg.is_street() || side > seg.half_width() - 0.3 {
            return;
        }
        let r = w.road_height(sid, t);
        if let Some(d) = tops.at(p, r).map(|h| h - r).filter(|d| d.abs() > slack) {
            off.push((sid, p, d));
        }
    });
    off
}

/// [r44-bends] The samples on the carriageways within `areas` with the deck of
/// a raised street standing over the lane, by less than 2 m (a way that
/// crosses overhead clears it by more): way, point, how far above it.
pub fn deck_over_street_samples(w: &World, areas: &[(Vec2, f32)]) -> Vec<(SegmentId, Vec2, f32)> {
    let [tops, decks] = [drawn_streets(w), raised_ways(w)].map(|g| StreetTops::new(&g));
    let mut over = Vec::new();
    each_road_sample(w, areas, |sid, t, p, side| {
        let seg = w.roads.segment(sid);
        if !seg.is_street() || side > seg.half_width() - 0.3 {
            return;
        }
        let Some(road) = tops.at(p, w.road_height(sid, t)) else { return };
        if let Some(d) = decks.over(p).map(|h| h - road).filter(|d| *d > 0.0 && *d < 2.0).max_by(f32::total_cmp) {
            over.push((sid, p, d));
        }
    });
    over
}

/// [r46-tables] The samples of the lanes of the streets within `areas` whose
/// asphalt, as one sees it from above (but not a way that passes over them), lies
/// more than `slack` off the height people drive at (`World::height_on`), and by
/// how much: over it cars drive in the asphalt, under it they hover.
pub fn lanes_off_samples(w: &World, areas: &[(Vec2, f32)], slack: f32) -> Vec<(SegmentId, Vec2, f32)> {
    let street = StreetTops::new(&drawn_streets(w));
    let mut off = Vec::new();
    each_road_sample(w, areas, |sid, t, p, side| {
        let seg = w.roads.segment(sid);
        if !seg.is_street() || side > seg.half_width() - 0.3 {
            return;
        }
        let h = w.height_on(sid, t, p);
        if let Some(by) = street.over(p).map(|y| y - h).filter(|d| *d < 2.0).max_by(f32::total_cmp).filter(|d| d.abs() > slack) {
            off.push((sid, p, by));
        }
    });
    off
}

/// A street sample with a piece of the works over it: whose mesh, which way,
/// where, how far above the street as drawn, and whether on the lanes (else
/// on a sidewalk).
pub struct WorksOver {
    pub mesh: &'static str,
    pub way: SegmentId,
    pub at: Vec2,
    pub by: f32,
    pub lane: bool,
}

/// Everything built in or against the ground, by mesh.
fn works_meshes(w: &World) -> Vec<(&'static str, crate::surface::Geometry)> {
    let pal = crate::palette::Palette::default();
    let probe = crate::lot_ground::TerrainProbe::new(w);
    let gray = [0.5; 3];
    let both = |(a, b): (crate::mesh::MeshData, crate::mesh::MeshData)| {
        let mut g = crate::surface::Geometry::default();
        g.part(crate::surface::Surface::Concrete).append(&a);
        g.part(crate::surface::Surface::Dirt).append(&b);
        g
    };
    type Make<'a> = &'a (dyn Fn(&mut crate::surface::Geometry) + Sync);
    let makes: [(&'static str, Make); 10] = [
        ("raised street", &|g| *g = of_streets(w, crate::street::street_decks)),
        ("raised footpath", &|g| *g = raised_paths(w)),
        ("cutting or tunnel", &|g| super::tunnel_works(w, &probe, g, gray, gray)),
        ("underpass", &|g| super::works::underpasses(w, &probe, g, gray, gray, gray)),
        ("bench verge", &|g| super::bench_verges(w, &probe, g, gray)),
        ("way edge", &|g| super::way_edges::way_edges(w, &pal, &probe, f32::INFINITY).iter().for_each(|e| g.append(e))),
        ("retaining wall", &|g| g.append(&both(super::retaining_walls(w, &pal)))),
        ("lot floor", &|g| g.append(&both(crate::lot_ground::lot_ground(w, &pal)))),
        ("shore", &|g| crate::water_edge::water_edges_cells(w, &pal, &probe, f32::INFINITY).iter().for_each(|e| g.append(e))),
        ("bridge", &|g| crate::bridges::bridges(w, &pal).iter().for_each(|b| g.append(b))),
    ];
    crate::par::par_map(&makes, 2, |(name, make)| {
        let mut g = crate::surface::Geometry::default();
        make(&mut g);
        (*name, g)
    })
}

/// The level pieces of everything built in or against the ground, by mesh.
fn works_tops(w: &World) -> Vec<(&'static str, StreetTops)> {
    crate::par::par_map(&works_meshes(w), 2, |(name, g)| {
        let mut tops = StreetTops::default();
        for (_, m) in g.iter() {
            tops.add(m, 0.2);
        }
        (*name, tops)
    })
}

/// What a look meets: the mesh, how far from the eye, where, and whether its
/// face (else its back, which is not drawn).
pub type Met = (String, f32, Vec3, bool);

/// What each look (from an eye, along a direction) meets, nearest first: the
/// pieces of everything built and of the ground, holes in it named (a
/// debugging aid: what is missing at a pixel of a picture).
pub fn looks_meet(w: &World, looks: &[(Vec3, Vec3)]) -> Vec<Vec<Met>> {
    let mut meshes = works_meshes(w);
    meshes.push(("street", drawn_streets(w)));
    let probe = crate::lot_ground::TerrainProbe::new(w);
    let cuts = cut_holes(w, &probe);
    crate::par::par_map(looks, 1, |&(eye, dir)| {
        let dir = dir.normalize();
        let mut met: Vec<Met> = Vec::new();
        for (name, g) in &meshes {
            for (surface, m) in g.iter() {
                for t in m.indices.chunks_exact(3) {
                    let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
                    let (e1, e2) = (b - a, c - a);
                    let p = dir.cross(e2);
                    let det = e1.dot(p);
                    if det.abs() < 1e-9 {
                        continue;
                    }
                    let s = (eye - a) / det;
                    let q = s.cross(e1);
                    let (u, v, at) = (s.dot(p), dir.dot(q), e2.dot(q));
                    if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && at > 0.0 {
                        met.push((format!("{name} ({surface:?})"), at, eye + dir * at, det > 0.0));
                    }
                }
            }
        }
        let over = |t: f32| {
            let p = eye + dir * t;
            p.y - probe.height(Vec2::new(p.x, p.z))
        };
        let mut last = over(0.0);
        for k in 1..4000 {
            let t = k as f32 * 0.25;
            let now = over(t);
            if (last > 0.0) != (now > 0.0) {
                let p = eye + dir * t;
                let cut: Vec<String> = cuts.iter().filter(|(_, h)| nd_sim::geom::point_in_polygon(Vec2::new(p.x, p.z), h)).map(|(cut, _)| format!("{cut:?}")).collect();
                let name = if cut.is_empty() { "ground".to_string() } else { format!("HOLE in the ground, for {}", cut.join(", ")) };
                met.push((name, t, p, last > 0.0));
            }
            last = now;
        }
        met.sort_by(|a, b| a.1.total_cmp(&b.1));
        met
    })
}

/// Every level surface drawn at `p`, by mesh, and the ground there: as drawn
/// before anything is cut out of it, as the simulation has it, and what it is
/// cut out for (a debugging aid).
pub fn surfaces_at(w: &World, points: &[Vec2]) -> Vec<Vec<(String, f32)>> {
    let mut meshes = works_tops(w);
    meshes.push(("street", StreetTops::new(&drawn_streets(w))));
    let probe = crate::lot_ground::TerrainProbe::new(w);
    let cuts = cut_holes(w, &probe);
    points
        .iter()
        .map(|&p| {
            let mut at: Vec<(String, f32)> = meshes.iter().flat_map(|(name, tops)| tops.over(p).map(move |h| (name.to_string(), h))).collect();
            at.push(("ground mesh, uncut".into(), probe.height(p)));
            at.push(("ground, simulation".into(), w.ground_height(p)));
            for (cut, h) in &cuts {
                if nd_sim::geom::point_in_polygon(p, h) {
                    at.push((format!("(cut for a {cut:?})"), f32::NAN));
                }
            }
            if let Some((id, l)) = w.lots.iter().find(|(_, l)| l.contains(p)) {
                at.push((format!("(lot {id:?} building {:?} park {} nature {}: {:?})", l.building, l.park.is_some(), l.shore.nature, l.polygon), f32::NAN));
            }
            at
        })
        .collect()
}

/// [r44-bends] The samples of the streets within `areas` with a level piece of
/// anything built in or against the ground standing over the street as drawn,
/// by less than 2 m: verges, floors, copings, decks and lots' floors that
/// cover what is driven or walked on. (Not the deck of another street that
/// passes over it: that one's lanes are what is too low there.)
pub fn works_over_street_samples(w: &World, areas: &[(Vec2, f32)]) -> Vec<WorksOver> {
    works_over(w, areas, 1.0)
}

/// [`works_over_street_samples`] with a sample every `step` meters. ([r46-bends] A meter
/// apart they miss what is as narrow as a parapet.)
pub fn works_over(w: &World, areas: &[(Vec2, f32)], step: f32) -> Vec<WorksOver> {
    let meshes = works_tops(w);
    let street = StreetTops::new(&drawn_streets(w));
    let mut over = Vec::new();
    each_road_sample_by(w, areas, step, |sid, t, p, side| {
        let seg = w.roads.segment(sid);
        if !seg.is_street() {
            return;
        }
        let Some(road) = street.at(p, w.road_height(sid, t)) else { return };
        let carries = |h: f32| street.over(p).any(|s| (0.1..0.5).contains(&(s - h)));
        for (mesh, tops) in &meshes {
            if let Some(by) = tops.over(p).filter(|&h| *mesh != "raised street" || !carries(h)).map(|h| h - road).filter(|d| *d > 0.0 && *d < 2.0).max_by(f32::total_cmp) {
                over.push(WorksOver { mesh, way: sid, at: p, by, lane: side < seg.half_width() - 0.3 });
            }
        }
    });
    over
}

/// The road samples within `areas` whose `surface` (way, how far along it,
/// where; None: neither covered nor clear) has the drawn ground more than
/// `slack` above it. (On the map: past its edge the land is
/// `horizon::far_ground`'s.)
fn samples_under_ground(w: &World, areas: &[(Vec2, f32)], slack: f32, surface: impl Fn(SegmentId, f32, Vec2) -> Option<f32>) -> RoadSamples {
    let probe = crate::lot_ground::TerrainProbe::new(w);
    let holes = crate::holes::HoleSet::new(crate::holes::ground_holes(w));
    let mut s = RoadSamples { samples: 0, in_holes: 0, over: Vec::new() };
    let edge = w.landscape.land_half();
    each_road_sample(w, areas, |sid, t, p, _| {
        if p.x.abs().max(p.y.abs()) > edge {
            return;
        }
        s.samples += 1;
        if holes.contains(p) {
            s.in_holes += 1;
            return;
        }
        let Some(r) = surface(sid, t, p) else { return };
        let h = probe.height(p);
        if h > r + slack {
            s.over.push((sid, p, h - r));
        }
    });
    s
}

/// Every road sample within `areas` (`terrain_over_road_samples`), to
/// `visit`: the way, how far along it (0..1), where, and how far from its
/// middle.
fn each_road_sample(w: &World, areas: &[(Vec2, f32)], visit: impl FnMut(SegmentId, f32, Vec2, f32)) {
    each_road_sample_by(w, areas, 1.0, visit);
}

fn each_road_sample_by(w: &World, areas: &[(Vec2, f32)], step: f32, mut visit: impl FnMut(SegmentId, f32, Vec2, f32)) {
    let within = |p: Vec2| areas.iter().any(|(c, r)| p.distance(*c) <= *r);
    let roads = &w.roads;
    for (sid, seg) in roads.alive_segments() {
        if seg.tunnel {
            continue;
        }
        let (a, b) = roads.segment_points(sid);
        let len = a.distance(b);
        if len < 0.5 {
            continue;
        }
        if !within(a) && !within(b) && !within(a.lerp(b, 0.5)) {
            continue;
        }
        let side = (b - a).perp() / len;
        let hw = if seg.is_street() && !seg.is_motorway() { seg.corridor_half_width() } else { seg.half_width() } - 0.1;
        let n = (len / step).ceil() as usize;
        let m = (hw * 2.0 / step).ceil().max(1.0) as usize;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let c = a.lerp(b, t);
            if !within(c) {
                continue;
            }
            for j in 0..=m {
                let off = -hw + 2.0 * hw * j as f32 / m as f32;
                visit(sid, t, c + side * off, off.abs());
            }
        }
    }
}

/// [r27-junctionlook] Footway edges with the ground dug out beside them:
/// samples every 2 m along both outer edges of every street the ground is
/// held under (`street_hold_reach`, not in a held earthwork), 0.3 m past
/// the pavement, and those where the drawn ground lies more than 0.3 m
/// under the road though the land there does not (the hold lowered it: a
/// dip or gap beside the pavement).
pub fn footway_edge_dips(w: &World, areas: &[(Vec2, f32)]) -> (usize, usize) {
    let edge = w.landscape.land_half();
    let within = |p: Vec2| p.x.abs().max(p.y.abs()) < edge && areas.iter().any(|(c, r)| p.distance(*c) <= *r);
    if w.landscape.is_flat() {
        return (0, 0);
    }
    let probe = crate::lot_ground::TerrainProbe::new(w);
    let holes = crate::holes::HoleSet::new(crate::holes::ground_holes(w));
    let roads = &w.roads;
    let cell = crate::lot_ground::LAND_CELL;
    let (mut n, mut dips) = (0usize, 0usize);
    for (sid, seg) in roads.alive_segments() {
        let hold = nd_sim::landscape::earthwork_hold(&w.landscape, roads, &w.road_z, &w.road_inner, sid);
        if hold.is_some() || super::street_hold_reach(w, seg, hold, cell).is_none() {
            continue;
        }
        let (a, b) = roads.segment_points(sid);
        let len = a.distance(b);
        if len < 1.0 {
            continue;
        }
        let side = ((b - a) / len).perp();
        let k = (len / 2.0).ceil() as usize;
        for i in 0..=k {
            let t = i as f32 / k as f32;
            let c = a.lerp(b, t);
            for sgn in [-1.0f32, 1.0] {
                let p = c + side * sgn * (seg.corridor_half_width() + 0.3);
                if !within(p) || holes.contains(p) || roads.segments_in_box(p - Vec2::splat(0.5), p + Vec2::splat(0.5)).any(|o| o != sid && {
                    let (oa, ob) = roads.segment_points(o);
                    nd_sim::roads::project_on_segment(p, oa, ob).1.distance(p) <= roads.segment(o).corridor_half_width() + 0.5
                }) {
                    continue;
                }
                n += 1;
                let r = w.road_height(sid, t);
                if probe.height(p) < r - 0.3 && w.ground_height(p) >= r - 0.3 {
                    dips += 1;
                }
            }
        }
    }
    (n, dips)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_sim::roads::RoadKind;
    use nd_sim::{Gesture, WorldConfig};

    /// A hilly world with an avenue the player sank 6 m into the ground
    /// (the avenue under Harvey's interchange on DC2 was sunk so).
    fn sunken_avenue() -> World {
        let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams { relief: 0.8, ..nd_sim::landscape::LandscapeParams::default() }, ..WorldConfig::default() });
        w.economy.treasury = 1.0e9;
        let pts: Vec<Vec2> = (0..=6).map(|k| Vec2::new(-150.0 + 50.0 * k as f32, -120.0)).collect();
        w.add_gesture(Gesture::Road { points: pts, lanes_fwd: 2, lanes_bwd: 2, curved: false, kind: RoadKind::Street, elevation: vec![0.0, -3.0, -6.0, -6.0, -6.0, -3.0, 0.0], car_only: None });
        w.implement();
        w
    }

    /// [r27-junctionlook] Round a sunken avenue: no ground drawn over any
    /// road surface, no wall slab floating over the grass, no loose wall
    /// pieces (the "weird blocks"), and walls do get drawn.
    #[test]
    fn sunken_avenue_is_clean() {
        let w = sunken_avenue();
        let holds = crate::terrain::earthwork_holds(&w);
        assert!(holds.iter().flatten().any(|h| *h == nd_sim::landscape::Hold::Cut), "the avenue is held in a cutting");
        let d = junction_look_defects(&w, &[(Vec2::new(0.0, -120.0), 140.0)]);
        assert!(d.wall_pieces > 20, "{d:?}");
        assert_eq!(d.terrain_over_road, 0, "{d:?}");
        assert!(d.floating_wall_m < 1.0, "{d:?}");
        assert_eq!(d.loose_wall_pieces, 0, "{d:?}");
        assert_eq!(d.wall_steps, 0, "{d:?}");
        assert!(d.hole_samples > 1000, "{d:?}");
        assert_eq!(d.hole_uncovered, 0, "{d:?}");
    }

    /// [r44-bends] A street sunk into the ground that climbs around two bends,
    /// one to each side: no floor, verge or coping of its cutting stands over
    /// its lanes or sidewalks. (Its floor stood over a lane all the way from
    /// one bend to the next, as on the island at (170, 1640).)
    #[test]
    fn nothing_covers_a_sunken_street_around_its_bends() {
        let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams { relief: 0.8, ..nd_sim::landscape::LandscapeParams::default() }, ..WorldConfig::default() });
        w.economy.treasury = 1.0e9;
        let pts = vec![Vec2::new(-160.0, -160.0), Vec2::new(-80.0, -160.0), Vec2::new(-40.0, -115.0), Vec2::new(40.0, -115.0), Vec2::new(120.0, -115.0)];
        w.add_gesture(Gesture::Road { points: pts, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: vec![-14.0, -10.0, -6.0, -2.0, 0.0], car_only: None });
        w.implement();
        let at = [(Vec2::new(-60.0, -135.0), 90.0)];
        let climbs = w.roads.alive_segments().filter(|(sid, _)| (w.road_height(*sid, 1.0) - w.road_height(*sid, 0.0)).abs() > 2.0).count();
        assert!(climbs >= 2, "the street climbs around its bends: {climbs}");
        assert!(junction_look_defects(&w, &at).hole_samples > 1000);
        let over = works_over_street_samples(&w, &at);
        let worst = over.iter().max_by(|a, b| a.by.total_cmp(&b.by));
        assert!(over.is_empty(), "{} samples covered, worst {:?}", over.len(), worst.map(|o| (o.mesh, o.by, o.at)));
        assert_eq!(junction_look_defects(&w, &at).hole_uncovered, 0);
    }

    /// The samples of `w`'s streets within `areas` that one of `meshes`
    /// covers by more than a verge's 3 cm, and the worst of them.
    fn covered(w: &World, areas: &[(Vec2, f32)], meshes: &[&str]) -> (usize, String) {
        let mut over: Vec<WorksOver> = works_over_street_samples(w, areas).into_iter().filter(|o| o.by > 0.031 && meshes.contains(&o.mesh)).collect();
        over.sort_by(|a, b| b.by.total_cmp(&a.by));
        (over.len(), format!("{:?}", over.iter().take(6).map(|o| (o.mesh, o.by, o.at, o.lane)).collect::<Vec<_>>()))
    }

    /// A street for [`laid`]: its points, each with its height over the lowest
    /// land about, and its lanes each way.
    type Way<'a> = (&'a [(f32, f32, f32)], u8, u8);

    /// `ways` on hilly land about (0, -120), at just these heights (what a
    /// player asks for is checked and eased first); with `sunk`, as streets
    /// the player sank, which are held in cuttings.
    fn laid(ways: &[Way], sunk: bool) -> World {
        let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams { relief: 0.8, ..nd_sim::landscape::LandscapeParams::default() }, ..WorldConfig::default() });
        w.economy.treasury = 1.0e9;
        for (points, fwd, bwd) in ways {
            w.add_road(&points.iter().map(|p| Vec2::new(p.0, p.1)).collect::<Vec<_>>(), *fwd, *bwd);
        }
        let about = (-15..=15).flat_map(|x| (-15..=15).map(move |y| Vec2::new(x as f32 * 10.0, y as f32 * 10.0 - 120.0)));
        let low = about.map(|p| w.landscape.height(p)).fold(f32::MAX, f32::min);
        for n in 0..w.roads.nodes.len() {
            let p = w.roads.nodes[n].pos;
            // (Of the line it lies on, or beside, as the first points of a ramp do.)
            let beside = ways.iter().flat_map(|(points, ..)| points.windows(2)).map(|s| {
                let (t, q) = nd_sim::roads::project_on_segment(p, Vec2::new(s[0].0, s[0].1), Vec2::new(s[1].0, s[1].1));
                (q.distance(p), s[0].2 + (s[1].2 - s[0].2) * t)
            });
            if let Some((_, h)) = beside.filter(|b| b.0 < 15.0).min_by(|a, b| a.0.total_cmp(&b.0)) {
                w.road_z[n] = low + h;
                w.roads.nodes[n].level = if sunk { -1.0 } else { 0.0 };
            }
        }
        w.road_inner.iter_mut().for_each(Vec::clear);
        w
    }

    /// [r46-tables] Where two streets part at a narrow angle, level as far as their
    /// crosswalks and falling from there, the paving between them falls with them:
    /// cars neither hover over it nor sink into it.
    #[test]
    fn the_paving_between_two_parting_streets_follows_them() {
        let mut w = laid(&[(&[(-110.0, -120.0, 9.0), (-40.0, -120.0, 9.0), (80.0, -120.0, 2.0)], 2, 2), (&[(-40.0, -120.0, 9.0), (76.0, -88.0, 2.0)], 1, 1)], false);
        let fork = w.roads.alive_segments().flat_map(|(_, s)| [s.a, s.b]).find(|&n| w.roads.node(n).segments.len() == 3).expect("the fork");
        let falls: Vec<SegmentId> = w.roads.node(fork).segments.iter().copied().filter(|&s| (w.road_height(s, 0.0) - w.road_height(s, 1.0)).abs() > 4.0).collect();
        assert_eq!(falls.len(), 2, "two of them fall away");
        let at = [(Vec2::new(-40.0, -120.0), 60.0)];
        let straight = lanes_off_samples(&w, &at, 0.15).len();
        for sid in falls {
            let (a, b) = w.roads.segment_points(sid);
            let (len, z) = (a.distance(b), w.road_z[fork.0 as usize]);
            let from_a = w.roads.segment(sid).a == fork;
            w.road_inner[sid.0 as usize] = vec![(if from_a { 22.0 / len } else { 1.0 - 22.0 / len }, z)];
        }
        let off = lanes_off_samples(&w, &at, 0.15);
        let worst = off.iter().max_by(|a, b| a.2.abs().total_cmp(&b.2.abs()));
        assert!(straight == 0 && off.is_empty(), "{straight} places off with straight slopes, {} with level ground first, worst {worst:?}", off.len());
    }

    /// How many ways of `w` within 130 m of (0, -120) are held `hold`.
    fn held(w: &World, hold: nd_sim::landscape::Hold) -> usize {
        let holds = crate::terrain::earthwork_holds(w);
        w.roads.alive_segments().filter(|(s, _)| holds[s.0 as usize] == Some(hold) && w.roads.segment_points(*s).0.distance(Vec2::new(0.0, -120.0)) < 130.0).count()
    }

    const ABOUT: [(Vec2, f32); 1] = [(Vec2::new(0.0, -120.0), 85.0)];

    /// [r44-bends] A sunken street climbing around a sharp bend: its cutting's
    /// floor stays under it at the inner corner, where the lower leg's lanes
    /// are; and its walls run on to the bend's corners. (They stopped 2 m short
    /// of them, the next piece of the street itself in their way, and the sky
    /// showed beside every curved street in a cutting.)
    #[test]
    fn a_sunken_streets_bend_is_floored_and_walled() {
        for turn in [35.0f32, 80.0, -100.0] {
            let d = Vec2::from_angle(turn.to_radians()) * 90.0;
            let w = laid(&[(&[(-90.0, -120.0, -14.0), (0.0, -120.0, -8.0), (d.x, d.y - 120.0, -2.0)], 2, 2)], true);
            assert!(held(&w, nd_sim::landscape::Hold::Cut) >= 2);
            let (n, worst) = covered(&w, &ABOUT, &["cutting or tunnel"]);
            assert_eq!(n, 0, "turning {turn}: {worst}");
            let (looked, sky) = sky_through_land(&w, &ABOUT);
            assert!(looked > 150 && sky.is_empty(), "turning {turn}: the sky shows at {} of {looked} m, {:?}", sky.len(), &sky[..sky.len().min(4)]);
            // The walls of the two legs meet on the outside. (On the inside,
            // within each other's bands, both end in skirts.)
            let ends: Vec<(SegmentId, Vec2)> = crate::terrain::earthwork_wall_pieces(&w).into_iter().flatten().flat_map(|p| [(p.sid, p.a), (p.sid, p.b)]).filter(|(_, p)| p.distance(Vec2::new(0.0, -120.0)) < 40.0).collect();
            let met = ends.iter().filter(|(s, p)| ends.iter().any(|(o, q)| o != s && q.distance(*p) < 0.05)).count();
            assert_eq!(met, 2, "turning {turn}");
        }
    }

    /// [r45-pads] A street curving down through a cutting in short pieces: the
    /// floor beside it runs on over every joint, on both sides of it. (It dipped
    /// there under the piece after the next, and the dip's side stood open.)
    #[test]
    fn the_floor_beside_a_curving_street_has_no_steps() {
        for (radius, fall) in [(32.0f32, 0.1f32), (45.0, 0.08), (32.0, 0.0)] {
            // A half turn around (0, -120) and a straight piece at each end.
            let at = |deg: f32, r: f32| Vec2::new(0.0, -120.0) + Vec2::from_angle(deg.to_radians()) * r;
            let step = (10.0 / radius).to_degrees();
            let n = (180.0 / step) as usize;
            let joints: Vec<f32> = (0..=n).map(|k| k as f32 * step).collect();
            let ends = [at(0.0, radius) - Vec2::Y * 40.0, at(joints[n], radius) + Vec2::from_angle((joints[n] + 90.0).to_radians()) * 40.0];
            let line: Vec<Vec2> = [ends[0]].into_iter().chain(joints.iter().map(|d| at(*d, radius))).chain([ends[1]]).collect();
            let mut s = 0.0;
            let points: Vec<(f32, f32, f32)> = line.iter().enumerate().map(|(k, p)| {
                s += if k > 0 { p.distance(line[k - 1]) } else { 0.0 };
                (p.x, p.y, -6.0 - fall * s)
            }).collect();
            let w = laid(&[(&points, 2, 0)], true);
            assert!(held(&w, nd_sim::landscape::Hold::Cut) >= n, "{} pieces in the cutting", held(&w, nd_sim::landscape::Hold::Cut));
            let floors = works_tops(&w).into_iter().find(|(name, _)| *name == "cutting or tunnel").unwrap().1;
            let half = w.roads.alive_segments().next().unwrap().1.corridor_half_width();
            let (mut looked, mut steps) = (0, Vec::new());
            for d in &joints[1..n] {
                for off in [half + 0.3, half + 0.8] {
                    for r in [radius - off, radius + off] {
                        let by = (0.15 / r).to_degrees();
                        let [Some(a), Some(b)] = [d - by, d + by].map(|d| floors.over(at(d, r)).reduce(f32::max)) else { continue };
                        looked += 1;
                        if (a - b).abs() > 0.1 {
                            steps.push((*d, r, a - b));
                        }
                    }
                }
            }
            assert!(looked > n * 2, "{looked} places at {n} joints");
            assert!(steps.is_empty(), "radius {radius}, falling {fall}: {} steps in {looked} places, {:?}", steps.len(), &steps[..steps.len().min(5)]);
        }
    }

    /// [r44-bends] A sunken junction that one street leaves falling: the pad
    /// between them falls with it toward their corners, and no floor of the
    /// cuttings stands over it.
    #[test]
    fn a_cuttings_floor_stays_under_a_junction_that_falls() {
        for turn in [40.0f32, 65.0, 90.0, 130.0] {
            let d = Vec2::from_angle(turn.to_radians()) * 90.0;
            let w = laid(&[(&[(-90.0, -120.0, -6.0), (0.0, -120.0, -6.0), (90.0, -120.0, -5.0)], 2, 2), (&[(0.0, -120.0, -6.0), (d.x, d.y - 120.0, -13.0)], 2, 2)], true);
            assert!(held(&w, nd_sim::landscape::Hold::Cut) >= 3);
            let (n, worst) = covered(&w, &ABOUT, &["cutting or tunnel"]);
            assert_eq!(n, 0, "turning {turn}: {worst}");
            assert_eq!(junction_look_defects(&w, &ABOUT).hole_uncovered, 0, "turning {turn}");
        }
    }

    /// [r44-bends] A slip road that leaves a sunken avenue at a shallow angle
    /// and falls away beside it: the floor of the avenue's wide cutting goes
    /// under it. (It lay across the lanes of the ramps beside a highway.)
    #[test]
    fn a_cuttings_floor_goes_under_a_street_falling_away_beside_it() {
        // (Looked at from where the two are drawn apart.)
        for (turn, from) in [(8.0f32, -5.0), (12.0, -26.0), (17.0, -37.0)] {
            let d = Vec2::from_angle(turn.to_radians()) * 140.0;
            let beside = [(Vec2::new(from + 35.0, -112.0), 35.0)];
            let w = laid(&[(&[(-120.0, -120.0, -6.0), (-70.0, -120.0, -6.0), (120.0, -120.0, -6.0)], 3, 3), (&[(-70.0, -120.0, -6.0), (d.x - 70.0, d.y - 120.0, -15.0)], 1, 0)], true);
            assert!(held(&w, nd_sim::landscape::Hold::Cut) >= 3);
            let (n, worst) = covered(&w, &beside, &["cutting or tunnel"]);
            assert_eq!(n, 0, "turning {turn}: {worst}");
            assert_eq!(junction_look_defects(&w, &beside).hole_uncovered, 0, "turning {turn}");
        }
    }

    /// [r44-bends] A street that comes down to meet a road underground: the
    /// floor of its cutting goes under that road's lanes, where no roof fits
    /// between the two. (The cars drove into a pale wedge.)
    #[test]
    fn a_cuttings_floor_goes_under_the_road_of_a_tunnel_it_meets() {
        for turn in [40.0f32, 70.0, 90.0] {
            let d = Vec2::from_angle(turn.to_radians()) * 100.0;
            let bore: &[(f32, f32, f32)] = &[(-100.0, -120.0, -10.0), (0.0, -120.0, -12.0), (100.0, -120.0, -14.0)];
            let mut w = laid(&[(bore, 3, 3), (&[(0.0, -120.0, -12.0), (d.x, d.y - 120.0, -4.0)], 1, 1)], true);
            let along: Vec<usize> = w.roads.alive_segments().filter(|(s, _)| <[Vec2; 2]>::from(w.roads.segment_points(*s)).iter().all(|p| (p.y + 120.0).abs() < 0.5)).map(|(s, _)| s.0 as usize).collect();
            assert!(along.len() >= 2);
            for s in along {
                w.roads.segments[s].tunnel = true;
            }
            let floors = works_tops(&w).into_iter().find(|(name, _)| *name == "cutting or tunnel").unwrap().1;
            // Over the lanes of the road underground, below where a roof fits
            // (not the strip along the street's own paving).
            let over: Vec<(Vec2, f32)> = (-60..=60)
                .flat_map(|x| (-9..=9).map(move |y| Vec2::new(x as f32, y as f32 - 120.0)))
                .filter(|p| d.perp_dot(*p - Vec2::new(0.0, -120.0)).abs() / 100.0 < 8.0)
                .filter_map(|p| {
                    let (a, b) = if p.x < 0.0 { (bore[0], bore[1]) } else { (bore[1], bore[2]) };
                    let road = w.road_z[w.roads.nodes.iter().position(|n| n.pos.distance(Vec2::new(0.0, -120.0)) < 1.0).unwrap()] - bore[1].2 + a.2 + (b.2 - a.2) * (p.x - a.0) / (b.0 - a.0);
                    floors.over(p).map(|h| h - road).filter(|d| *d > 0.031 && *d < 4.0).max_by(f32::total_cmp).map(|d| (p, d))
                })
                .collect();
            assert!(over.is_empty(), "turning {turn}: {} m2 of the lanes covered, {:?}", over.len(), &over[..over.len().min(4)]);
            // And the street's walls reach down to it. (Their feet hung over
            // the deeper floor, and one looked in under them.)
            let walls = crate::terrain::earthwork_wall_pieces(&w).into_iter().flatten().flat_map(|p| [(p.a, p.foot_a, p.out), (p.b, p.foot_b, p.out)]);
            let hung: Vec<(Vec2, f32)> = walls.filter_map(|(at, foot, out)| floors.over(at - out * 0.1).reduce(f32::min).map(|floor| (at, foot - floor))).filter(|(_, by)| *by > 0.0).collect();
            assert!(hung.is_empty(), "turning {turn}: {} walls hang over their floor, {:?}", hung.len(), &hung[..hung.len().min(4)]);
        }
    }

    /// [r44-bends] A sunken street under another one on the hillside far
    /// above: the wall of the cutting goes on under that. (It was left out
    /// there as if the two crossed, and one looked under the land.)
    #[test]
    fn a_cuttings_wall_goes_on_under_a_street_far_above() {
        let mut w = laid(&[(&[(-100.0, -120.0, -12.0), (100.0, -120.0, -12.0)], 1, 1), (&[(-60.0, -108.0, 14.0), (60.0, -106.0, 14.0)], 1, 1)], true);
        for n in w.roads.nodes.iter_mut().filter(|n| n.pos.y > -110.0) {
            n.level = 0.0;
        }
        assert!(held(&w, nd_sim::landscape::Hold::Cut) >= 1);
        let (looked, sky) = sky_through_land(&w, &[(Vec2::new(0.0, -120.0), 130.0)]);
        let cutting: Vec<&SkyAt> = sky.iter().filter(|o| (o.at.y + 120.0).abs() < 8.7 && o.at.x.abs() < 60.0).collect();
        assert!(looked > 60 && cutting.is_empty(), "the sky shows at {} of {looked} m, {:?}", cutting.len(), &cutting[..cutting.len().min(4)]);
    }

    /// [r44-bends] A path climbing away from a street on a hillside: the strip
    /// beside its paving does not lie over the street's lanes, though both
    /// stand on benches.
    #[test]
    fn a_hillside_paths_strip_stays_off_the_street_it_leaves() {
        for turn in [35.0f32, 60.0, 90.0] {
            let d = Vec2::from_angle(turn.to_radians()) * 60.0;
            let w = laid(&[(&[(-90.0, -120.0, -5.0), (0.0, -120.0, -5.0), (90.0, -120.0, -5.0)], 1, 1), (&[(0.0, -120.0, -5.0), (d.x, d.y - 120.0, 6.0)], 1, 0)], false);
            assert!(held(&w, nd_sim::landscape::Hold::Bench) >= 3, "all on benches");
            let (n, worst) = covered(&w, &ABOUT, &["bench verge"]);
            assert_eq!(n, 0, "turning {turn}: {worst}");
        }
    }

    /// [r44-bends] A tunnel's mouth beside a street lower than the hill: the
    /// lid behind the arch stays under that street's lanes. (It lay across the
    /// highway above, as high as the hill had been.)
    #[test]
    fn a_tunnels_lid_stays_under_the_street_over_it() {
        let mut w = laid(&[(&[(-100.0, -120.0, -9.0), (0.0, -120.0, -11.0), (100.0, -120.0, -13.0)], 1, 1), (&[(3.0, -107.0, -4.3), (70.0, -107.0, -4.3)], 2, 2)], true);
        // (6.7 m over the tunnel's road: 20 cm under the top of its arch.)
        assert!(w.roads.alive_segments().any(|(s, _)| (w.roads.segment_points(s).0.y + 107.0).abs() < 0.5), "the street over it");
        let ids: Vec<usize> = w.roads.alive_segments().filter(|(s, _)| <[Vec2; 2]>::from(w.roads.segment_points(*s)).iter().all(|p| (p.y + 120.0).abs() < 0.5 && p.x > -0.5)).map(|(s, _)| s.0 as usize).collect();
        assert!(!ids.is_empty());
        for s in ids {
            w.roads.segments[s].tunnel = true;
        }
        let (n, worst) = covered(&w, &ABOUT, &["cutting or tunnel"]);
        assert_eq!(n, 0, "{worst}");
    }

    /// [r44-bends] Streets under a highway whose carriageways lie at different
    /// heights: no deck, abutment or bank of the cut they share stands over
    /// the lanes of either. (The bank behind the abutments was as high as the
    /// first one's deck and lay across the other's lanes.)
    #[test]
    fn nothing_covers_the_lanes_over_a_cut_two_carriageways_share() {
        let mut w = World::new(WorldConfig::default());
        let hy = nd_sim::landscape::HIGHWAY_Y;
        let at: Vec<(Vec2, f32)> = [-1100.0f32, -800.0, -500.0, -200.0, 150.0, 450.0, 750.0, 1050.0].iter().map(|x| (Vec2::new(*x, hy), 80.0)).collect();
        for (p, _) in &at {
            w.add_road(&[Vec2::new(p.x, hy - 200.0), Vec2::new(p.x + 60.0, hy + 200.0)], 1, 1);
        }
        let apart: Vec<f32> = at
            .iter()
            .filter_map(|(p, _)| {
                let z: Vec<f32> = w.ground.underpasses.iter().filter(|u| u.at.distance(*p) < 60.0).map(|u| u.over_z).collect();
                (z.len() == 2).then(|| (z[0] - z[1]).abs())
            })
            .collect();
        assert!(apart.iter().any(|d| *d > 0.3), "the carriageways lie apart in height: {apart:?}");
        let (n, worst) = covered(&w, &at, &["underpass"]);
        assert_eq!(n, 0, "{worst}, carriageways apart by {apart:?}");
    }

    /// [r46-bends] A street that bends, or meets another, over the cut of the one below: its
    /// parapets go around with it, along the outer edges of its sidewalks, and break where the
    /// other comes in; nothing else of the bridge shows on either. (They ran on straight into
    /// the lanes, and in the middle of the sidewalks people walked through them.)
    #[test]
    fn the_parapets_over_a_cut_go_around_the_bend_with_the_street() {
        let corner = Vec2::new(60.0, 3.0);
        let dir = |degrees: f32| Vec2::from_angle(degrees.to_radians());
        for (from, turn, joined) in [80.0f32, 55.0].into_iter().flat_map(|from| [30.0f32, -30.0, 55.0, -55.0].map(|t| (from, t))).flat_map(|(from, t)| [(from, t, false), (from, t, true)]) {
            let third = -dir(from + turn * 0.5).perp() * turn.signum();
            if joined && third.y < 0.0 {
                continue; // (It would cross the cut too, on a deck of its own.)
            }
            let mut w = World::new(WorldConfig::default());
            w.economy.treasury = 1.0e9;
            let mut road = |points: Vec<Vec2>, elevation: Vec<f32>| {
                w.add_gesture(Gesture::Road { points, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation, car_only: None });
            };
            let way = [corner - dir(from) * 160.0, corner, corner + dir(from + turn) * 160.0];
            road(way.to_vec(), Vec::new());
            if joined {
                road(vec![corner, corner + third * 160.0], Vec::new());
            }
            road([-240.0, -90.0, 210.0, 360.0].map(|x| Vec2::new(x, 0.0)).to_vec(), vec![0.0, -4.5, -4.5, 0.0]);
            w.implement();
            let what = format!("from {from}, turning {turn}, joined {joined}");
            assert!(w.ground.underpasses.iter().any(|u| u.at.distance(corner) < 5.0), "{what}: no cut under the bend");
            let over: Vec<WorksOver> = works_over(&w, &[(corner, 40.0)], 0.25).into_iter().filter(|o| o.mesh == "underpass" && o.by > 0.031).collect();
            // (A sidewalk ends 8.2 m from the street's middle; the parapet is 0.35 m thick, and
            // ends to half a meter where the other street's begins.)
            let of_way = |o: &WorksOver| [w.roads.segment(o.way).a, w.roads.segment(o.way).b].iter().all(|n| nd_sim::geom::distance_to_polyline(w.roads.node(*n).pos, &way) < 0.5);
            let parapet = |o: &&WorksOver| nd_sim::geom::distance_to_polyline(o.at, &way) > 7.8 && (of_way(o) || nd_sim::geom::distance_to_polyline(o.at, &[corner, corner + third * 160.0]) > 7.8);
            let worst = over.iter().filter(|o| !parapet(o)).map(|o| (o.by, o.at, o.lane)).max_by(|a, b| a.0.total_cmp(&b.0));
            assert!(worst.is_none(), "{what}: {worst:?}");
            let left = |p: Vec2| (p - corner).perp_dot(dir(if (p - corner).dot(dir(from)) < 0.0 { from } else { from + turn })) > 0.0;
            for side in [true, false] {
                let n = over.iter().filter(|o| o.by > 0.2 && left(o.at) == side).count();
                assert!(n > 60, "{what}: {n} samples of a parapet, left {side}");
            }
        }
    }

    /// [r44-bends] A street climbing in hairpins across the hillsides: the
    /// strips beside its paving stay off its other leg at a bend. (They ran on
    /// to the node, over the other leg's sidewalk and lanes, above it by as
    /// much as the street climbs around the bend.)
    #[test]
    fn a_hillside_streets_strips_stay_off_its_other_leg() {
        let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams { relief: 1.0, ..nd_sim::landscape::LandscapeParams::default() }, ..WorldConfig::default() });
        w.economy.treasury = 1.0e9;
        for (a, b) in [(Vec2::new(-650.0, 300.0), Vec2::new(650.0, 420.0)), (Vec2::new(-650.0, -380.0), Vec2::new(650.0, -260.0)), (Vec2::new(-420.0, -650.0), Vec2::new(-300.0, 650.0)), (Vec2::new(380.0, -650.0), Vec2::new(500.0, 650.0))] {
            let off = (b - a).perp().normalize() * 80.0;
            let points: Vec<Vec2> = (0..=12).map(|k| a.lerp(b, k as f32 / 12.0) + if k % 2 == 1 { off } else { Vec2::ZERO }).collect();
            w.add_gesture(Gesture::Road { points, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        }
        w.implement();
        let holds = crate::terrain::earthwork_holds(&w);
        let bends = w.roads.nodes.iter().filter(|n| n.segments.len() == 2 && n.segments.iter().any(|s| holds[s.0 as usize] == Some(nd_sim::landscape::Hold::Bench) && (w.road_height(*s, 0.0) - w.road_height(*s, 1.0)).abs() > 2.0)).count();
        assert!(bends > 3, "bends of a climbing street on a hillside: {bends}");
        let (n, worst) = covered(&w, &[(Vec2::ZERO, 950.0)], &["bench verge"]);
        assert_eq!(n, 0, "{worst}");
    }

    /// [r46-tables] Around a bend of a climbing street, gentle or sharp, the asphalt
    /// lies where one drives, on the inside too. (There everybody was as high as the
    /// nearer leg up to the middle of the bend, where the asphalt of both is midway.)
    /// And so where the street has its height every few meters: the asphalt was at
    /// that again right behind the corner, up to half a meter over the cars.
    #[test]
    fn around_a_bend_on_a_slope_one_drives_on_the_asphalt() {
        for (turn, lanes) in [20.0f32, 45.0, 75.0, 110.0, 140.0].into_iter().flat_map(|t| [(t, 1u8), (t, 2)]) {
            for heights_between in [false, true] {
                let on = Vec2::from_angle(turn.to_radians()) * 110.0;
                let mut w = laid(&[(&[(-110.0, -120.0, -5.0), (0.0, -120.0, 0.0), (on.x, on.y - 120.0, 5.0)], lanes, lanes)], false);
                let at = Vec2::new(0.0, -120.0);
                let node = w.roads.node_near(at, 1.0).expect("the bend");
                let legs: Vec<_> = w.roads.streets_at(node).collect();
                assert_eq!(legs.len(), 2);
                if heights_between {
                    for &s in &legs {
                        let (a, b) = w.roads.segment_points(s);
                        w.road_inner[s.0 as usize] = (1..).map(|k| k as f32 * 4.0 / a.distance(b)).take_while(|t| *t < 0.99).map(|t| (t, w.road_height(s, 0.0) + (w.road_height(s, 1.0) - w.road_height(s, 0.0)) * t)).collect();
                    }
                }
                let off = lanes_off_samples(&w, &[(at, 60.0)], 0.12);
                assert!(off.is_empty(), "{turn} degrees, {lanes} lanes each way, heights between: {heights_between}: {} places, {:?}", off.len(), off.iter().max_by(|a, b| a.2.abs().total_cmp(&b.2.abs())));
            }
        }
    }

    /// [r44-bends] A hillside street that turns back on itself: the wedge
    /// between its legs, cut out for both, is floored. (One saw the sky
    /// between the stairs of a path climbing a hill in hairpins.)
    #[test]
    fn a_hillside_hairpin_has_a_floor_between_its_legs() {
        for (y, lanes) in [(28.0f32, 1), (45.0, 1), (70.0, 2)] {
            let w = laid(&[(&[(-70.0, -120.0, -5.0), (0.0, -120.0, -1.0), (-65.0, y - 120.0, 4.0)], lanes, lanes)], false);
            assert!(held(&w, nd_sim::landscape::Hold::Bench) >= 2, "both legs on benches");
            assert_eq!(junction_look_defects(&w, &ABOUT).hole_uncovered, 0, "{y}");
            let (looked, sky) = sky_through_land(&w, &ABOUT);
            assert!(looked > 100 && sky.is_empty(), "{y}: the sky shows at {} of {looked} m, {:?}", sky.len(), &sky[..sky.len().min(4)]);
        }
    }

    /// [r46-fix] (Harvey, 2026-12-25: "a biker halfway thru a wall") Where steps
    /// go down to a beach from a street on a slope its guard wall is open, as
    /// wide as they are, and closed at both sides of the opening.
    #[test]
    fn a_guard_wall_is_open_where_steps_go_down_to_a_beach() {
        use nd_sim::walk::{Flight, GroundSteps, BEACH_STEPS_HALF};
        for turn in [0.0f32, 12.0, -12.0] {
            let mut w = laid(&[(&[(-90.0, -120.0, 7.0), (0.0, -120.0, 7.0), (90.0, -120.0, 7.0)], 2, 2)], false);
            assert!(held(&w, nd_sim::landscape::Hold::Bench) >= 1);
            let whole = crate::terrain::earthwork_wall_pieces(&w);
            // (The street's own: a new city has highways on fills as well.)
            let near = |r: &&Vec<crate::terrain::WallPiece>| r.iter().all(|p| p.a.distance(Vec2::new(0.0, -120.0)) < 110.0);
            let run = whole.iter().filter(near).filter(|r| r[0].outer_foot.is_some()).max_by_key(|r| r.len()).expect("a wall over a drop");
            assert!(run.len() >= 5, "a long one");
            // From the edge of the sidewalk, not at the end of a piece; straight
            // down, or a little aslant.
            let p = run[run.len() / 2].clone();
            let (along, line) = ((p.b - p.a).normalize(), p.a.lerp(p.b, 0.2) - p.out * 0.3);
            let down = Vec2::from_angle(turn.to_radians()).rotate(p.out);
            w.walk.steps = GroundSteps::of([(nd_sim::zoning::LotId::default(), Flight { a: line, za: p.top_a - 0.74, b: line + down * 5.0, zb: p.top_a - 4.0 })].into_iter());
            let open = crate::terrain::earthwork_wall_pieces(&w);
            let length = |runs: &[Vec<crate::terrain::WallPiece>]| runs.iter().flatten().map(|p| p.a.distance(p.b)).sum::<f32>();
            let gone = length(&whole) - length(&open);
            assert!(gone > 2.0 * BEACH_STEPS_HALF - 0.01 && gone < 2.0 * BEACH_STEPS_HALF + 0.4, "{turn}: {gone:.2} m of wall left out");
            assert_eq!(open.len(), whole.len() + 1, "{turn}: it goes on past the steps");
            // Whoever comes down them touches no wall.
            for q in open.iter().flatten().flat_map(|p| (0..=40).flat_map(move |k| [0.0, 0.5, 1.0].map(|d| p.a.lerp(p.b, k as f32 / 40.0) + p.out * p.back * d))) {
                let rel = q - line;
                assert!(!(-0.5..3.0).contains(&rel.dot(down)) || rel.perp_dot(down).abs() > BEACH_STEPS_HALF - 0.02, "{turn}: wall {:.2} m beside the middle of the steps", rel.perp_dot(down).abs());
            }
            // Its ends there are closed, from the top to the ground outside.
            let mut g = crate::surface::Geometry::default();
            crate::terrain::earthwork_walls(&w, &crate::lot_ground::TerrainProbe::new(&w), &mut g, [0.5; 3]);
            let ends: Vec<&crate::terrain::WallPiece> = open.iter().flatten().filter(|q| [q.a, q.b].iter().any(|e| (*e - p.a).dot(along).abs() < 6.0 && whole.iter().flatten().all(|o| o.a.distance(*e) > 0.01 && o.b.distance(*e) > 0.01))).collect();
            assert_eq!(ends.len(), 2, "{turn}");
            for q in ends {
                let (e, top, foot, n) = if q.a.distance(line) < q.b.distance(line) { (q.a, q.top_a, q.outer_foot.unwrap().0, -along) } else { (q.b, q.top_b, q.outer_foot.unwrap().1, along) };
                let across = e + q.out * q.back;
                let closed: f32 = g
                    .iter()
                    .flat_map(|(_, m)| m.indices.chunks_exact(3).map(|t| [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]))))
                    .filter(|t| t.iter().all(|v| nd_sim::geom::project_on_segment(Vec2::new(v.x, v.z), e, across).1.distance(Vec2::new(v.x, v.z)) < 0.02))
                    .map(|t| (t[1] - t[0]).cross(t[2] - t[0]) * 0.5)
                    .filter(|a| Vec2::new(a.x, a.z).dot(n) > 0.99 * a.length())
                    .map(|a| a.length())
                    .sum();
                assert!(closed >= q.back * (top - foot) * 0.99, "{turn}: the wall stands open at {e}: {closed} of {} m2", q.back * (top - foot));
            }
        }
    }

    /// [r44-bends] A narrow street that turns right back over a wide one as it
    /// climbs: its bench's floor and strips stay under the wide one's lanes on
    /// both of its sides.
    #[test]
    fn a_street_turning_back_over_another_keeps_its_floor_under_it() {
        for turn in [165.0f32, 172.0] {
            let d = Vec2::from_angle(turn.to_radians()) * 90.0;
            let w = laid(&[(&[(-110.0, -120.0, -3.0), (0.0, -120.0, 0.0)], 3, 3), (&[(0.0, -120.0, 0.0), (d.x, d.y - 120.0, 7.0)], 1, 0)], false);
            assert!(held(&w, nd_sim::landscape::Hold::Bench) >= 2, "{turn}");
            // (Not at the turn itself, a sharper one than any car takes.)
            let (n, worst) = covered(&w, &[(Vec2::new(-55.0, -115.0), 50.0)], &["bench verge"]);
            assert_eq!(n, 0, "turning {turn}: {worst}");
        }
    }

    /// [r44-bends] A ramp that comes down the bank into a sunken avenue: the
    /// land's edge is closed all along, where the ramp's line stops the
    /// avenue's wall too, and across the avenue's end.
    #[test]
    fn the_land_is_closed_where_a_ramp_joins_a_sunken_avenue() {
        for turn in [10.0f32, 16.0, 25.0] {
            let d = Vec2::from_angle(turn.to_radians()) * 140.0;
            let w = laid(&[(&[(-120.0, -120.0, -6.0), (-70.0, -120.0, -6.0), (120.0, -120.0, -6.0)], 3, 0), (&[(-70.0, -120.0, -6.0), (d.x - 70.0, d.y - 120.0, 0.0)], 1, 0)], true);
            assert!(held(&w, nd_sim::landscape::Hold::Cut) >= 2);
            let (looked, sky) = sky_through_land(&w, &[(Vec2::new(-50.0, -115.0), 90.0)]);
            assert!(looked > 150 && sky.is_empty(), "turning {turn}: the sky shows at {} of {looked} m, {:?}", sky.len(), &sky[..sky.len().min(4)]);
        }
    }

    /// [r27-junctionlook] The sunken avenue crossed by a street dipping
    /// into the cutting to meet it (a real junction in a cutting, as at
    /// Harvey's interchange): every hole in the ground covered, no loose
    /// wall blocks or steps round the junction's corners, the ground never
    /// over the road.
    #[test]
    fn sunken_avenue_junction_is_clean() {
        let mut w = sunken_avenue();
        let pts: Vec<Vec2> = (0..=4).map(|k| Vec2::new(0.0, -220.0 + 50.0 * k as f32)).collect();
        w.add_gesture(Gesture::Road { points: pts, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: vec![0.0, -3.0, -6.0, -3.0, 0.0], car_only: None });
        w.implement();
        let at = Vec2::new(0.0, -120.0);
        let node = w.roads.nodes.iter().find(|n| n.pos.distance(at) < 1.0).expect("a node where the street meets the avenue");
        assert_eq!(node.segments.iter().filter(|&&s| w.roads.segment(s).alive).count(), 4, "a crossing");
        let holds = crate::terrain::earthwork_holds(&w);
        assert!(node.segments.iter().filter(|&&s| holds[s.0 as usize] == Some(nd_sim::landscape::Hold::Cut)).count() >= 2, "held arms at the junction");
        let d = junction_look_defects(&w, &[(at, 45.0)]);
        assert!(d.wall_pieces > 10, "{d:?}");
        assert!(d.hole_samples > 1000, "{d:?}");
        assert_eq!(d.hole_uncovered, 0, "{d:?}");
        assert_eq!(d.loose_wall_pieces, 0, "{d:?}");
        assert_eq!(d.wall_steps, 0, "{d:?}");
        assert_eq!(d.terrain_over_road, 0, "{d:?}");
        assert!(d.floating_wall_m < 1.0, "{d:?}");
    }

    /// [r27-junctionlook] A curved two-way street sunk into a cutting as
    /// it comes down to meet the sunken avenue (a slip road, as the ramps
    /// at Harvey's interchange): the walls between the two ways broke into
    /// short blocks (4 loose before the short runs were walled over or drawn
    /// flush; checked by setting `SHORT_RUN` and `BRIDGE_GAP` to 0).
    #[test]
    fn sunken_slip_road_has_no_loose_blocks() {
        let mut w = sunken_avenue();
        let at = Vec2::new(0.0, -120.0);
        let pts = vec![Vec2::new(-150.0, -100.0), Vec2::new(-80.0, -108.0), Vec2::new(-30.0, -112.0), at];
        w.add_gesture(Gesture::Road { points: pts, lanes_fwd: 1, lanes_bwd: 1, curved: true, kind: RoadKind::Street, elevation: vec![0.0, -3.0, -5.0, -6.0], car_only: None });
        w.implement();
        let d = junction_look_defects(&w, &[(at, 60.0)]);
        assert!(d.wall_pieces > 10, "{d:?}");
        assert_eq!(d.loose_wall_pieces, 0, "{d:?}");
        assert_eq!(d.hole_uncovered, 0, "{d:?}");
        assert_eq!(d.terrain_over_road, 0, "{d:?}");
        assert_eq!(d.wall_steps, 0, "{d:?}");
    }
}
