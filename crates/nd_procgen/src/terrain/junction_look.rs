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
    /// Samples (0.5 m grid) over the held ways' holes in the ground
    /// (`earthwork_holes`), and those no drawn surface covers from above
    /// (road, pavement, junction pad, verge, floor, coping, lot floor): the
    /// sky seen through the ground.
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
    use crate::street::{generate_street, StreetInput, StreetLayer};
    let pal = crate::palette::Palette::default();
    let heights: &[f32] = if w.relief { &w.road_z } else { &[] };
    let inner: &[Vec<(f32, f32)>] = if w.relief { &w.road_inner } else { &[] };
    generate_street(&StreetInput { roads: &w.roads, net: &w.traffic.net, land_value: &w.land_value, palette: &pal, seed: w.config.seed, heights, inner, layer: StreetLayer::Surface, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &w.midblock_zebras() })
}

/// The level pieces of the streets as drawn (carriageways, sidewalks, curb
/// tops, junction pads), on a grid.
pub(crate) struct StreetTops(std::collections::HashMap<(i32, i32), Vec<[Vec3; 3]>>);

impl StreetTops {
    const CELL: f32 = 8.0;

    pub(crate) fn new(g: &crate::surface::Geometry) -> Self {
        use crate::surface::Surface::*;
        let mut cells: std::collections::HashMap<(i32, i32), Vec<[Vec3; 3]>> = Default::default();
        let key = |v: f32| (v / Self::CELL).floor() as i32;
        for s in [Asphalt, WornAsphalt, Paving, WornPaving, Concrete, WornConcrete, Tactile] {
            let m = g.get(s);
            for t in m.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
                let n = (b - a).cross(c - a);
                if n.length_squared() < 1e-8 || n.normalize().y < 0.7 {
                    continue;
                }
                let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
                for x in key(lo.x)..=key(hi.x) {
                    for z in key(lo.z)..=key(hi.z) {
                        cells.entry((x, z)).or_default().push([a, b, c]);
                    }
                }
            }
        }
        Self(cells)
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

/// The drawn surfaces that cover a hole in the ground from above: the
/// streets (lanes, pavements, junction pads), the waterworks (verges,
/// floors and copings of the held ways, underpasses, decks) and the lots'
/// floors.
fn covering_surfaces(w: &World) -> Vec<[Vec3; 3]> {
    let pal = crate::palette::Palette::default();
    let streets = drawn_streets(w);
    let works = super::waterworks(w, &pal);
    let (floors, _) = crate::lot_ground::lot_ground(w, &pal);
    let mut tris = Vec::new();
    let mut take = |m: &crate::mesh::MeshData| {
        for t in m.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
            let n = (b - a).cross(c - a);
            if n.length_squared() > 1e-10 && n.normalize().y.abs() > 0.2 {
                tris.push([a, b, c]);
            }
        }
    };
    for g in [&streets, &works] {
        for (_, m) in g.iter() {
            take(m);
        }
    }
    take(&floors);
    tris
}

/// The samples (0.5 m grid) over the held ways' holes within `areas`, and
/// those no drawn surface covers (`covering_surfaces`).
pub fn uncovered_hole_samples(w: &World, areas: &[(Vec2, f32)]) -> (usize, Vec<Vec2>) {
    let within = |p: Vec2| areas.iter().any(|(c, r)| p.distance(*c) <= *r);
    let holes: Vec<Vec<Vec2>> = super::earthwork_holes(w).into_iter().filter(|h| h.iter().any(|p| within(*p))).collect();
    if holes.is_empty() {
        return (0, Vec::new());
    }
    let tris = covering_surfaces(w);
    const B: f32 = 4.0;
    let key = |x: f32, y: f32| ((x / B).floor() as i32, (y / B).floor() as i32);
    let mut bins: std::collections::HashMap<(i32, i32), Vec<u32>> = Default::default();
    for (k, t) in tris.iter().enumerate() {
        let (lo, hi) = (t.iter().fold(Vec2::splat(f32::MAX), |m, p| m.min(Vec2::new(p.x, p.z))), t.iter().fold(Vec2::splat(f32::MIN), |m, p| m.max(Vec2::new(p.x, p.z))));
        let ((i0, j0), (i1, j1)) = (key(lo.x, lo.y), key(hi.x, hi.y));
        if (i1 - i0) * (j1 - j0) > 400 {
            continue;
        }
        for j in j0..=j1 {
            for i in i0..=i1 {
                bins.entry((i, j)).or_default().push(k as u32);
            }
        }
    }
    let inside = |t: &[Vec3; 3], p: Vec2| {
        let [a, b, c] = t.map(|v| Vec2::new(v.x, v.z));
        let (d1, d2, d3) = ((b - a).perp_dot(p - a), (c - b).perp_dot(p - b), (a - c).perp_dot(p - c));
        let eps = 1e-4;
        (d1 >= -eps && d2 >= -eps && d3 >= -eps) || (d1 <= eps && d2 <= eps && d3 <= eps)
    };
    let (mut n, mut open) = (0usize, Vec::new());
    for h in &holes {
        let (lo, hi) = (h.iter().fold(Vec2::splat(f32::MAX), |m, p| m.min(*p)), h.iter().fold(Vec2::splat(f32::MIN), |m, p| m.max(*p)));
        let mut y = (lo.y * 2.0).floor() * 0.5 + 0.25;
        while y < hi.y {
            let mut x = (lo.x * 2.0).floor() * 0.5 + 0.25;
            while x < hi.x {
                let p = Vec2::new(x, y);
                if within(p) && nd_sim::geom::point_in_polygon(p, h) {
                    n += 1;
                    let covered = bins.get(&key(x, y)).is_some_and(|v| v.iter().any(|&k| inside(&tris[k as usize], p)));
                    if !covered {
                        open.push(p);
                    }
                }
                x += 0.5;
            }
            y += 0.5;
        }
    }
    (n, open)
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
    let mut decks = crate::surface::Geometry::default();
    super::viaducts(w, &mut decks, [0.5; 3], [0.5; 3]);
    let (tops, decks) = (StreetTops::new(&drawn_streets(w)), StreetTops::new(&decks));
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
fn each_road_sample(w: &World, areas: &[(Vec2, f32)], mut visit: impl FnMut(SegmentId, f32, Vec2, f32)) {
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
        let n = len.ceil() as usize;
        let m = (hw * 2.0).ceil().max(1.0) as usize;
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
