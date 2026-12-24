//! [r27-junctionlook] The retaining walls of held earthworks
//! (`nd_sim::landscape::earthwork_hold`): a way in a deep cutting, on a
//! high fill, sunk by the player, or in a bench on a hillside. Worked out as
//! pieces in runs ([`earthwork_wall_pieces`]) and drawn from them
//! ([`earthwork_walls`]), so probes and tests can count loose pieces and
//! steps along a wall.

use super::works::{in_other_band, on_other_way, BENCH_WALL_MIN};
use crate::buildings::parts::{mul, rgba};
use crate::surface::{Geometry, Surface};
use glam::{Vec2, Vec3};
use nd_sim::landscape::{Hold, BANK_HEIGHT};
use nd_sim::roads::SegmentId;
use nd_sim::World;

/// What a wall piece holds, and how it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WallKind {
    /// Holds the ground back above the way: a face to the way and a coping
    /// `back` metres deep over the ground behind it.
    Cut,
    /// Holds the way up over the ground: a parapet over the way, a coping
    /// and an outer face down to the ground (`outer_foot`).
    Fill,
}

/// One straight piece of a retaining wall.
#[derive(Clone, Debug)]
pub struct WallPiece {
    pub sid: SegmentId,
    /// The face's line (on the way's side), from `a` to `b`.
    pub a: Vec2,
    pub b: Vec2,
    /// Unit direction away from the way.
    pub out: Vec2,
    /// How deep the coping runs from the face, outward.
    pub back: f32,
    /// The face's foot and the wall's top at `a` and `b`.
    pub foot_a: f32,
    pub foot_b: f32,
    pub top_a: f32,
    pub top_b: f32,
    /// A fill wall's outer face: its foot at `a` and `b` (at the coping's
    /// back edge).
    pub outer_foot: Option<(f32, f32)>,
    pub kind: WallKind,
}

/// Each way's held earthwork (`None` for a way not held), by segment index.
pub fn earthwork_holds(world: &World) -> Vec<Option<Hold>> {
    let roads = &world.roads;
    (0..roads.segments.len())
        .map(|k| {
            let sid = SegmentId(k as u32);
            roads.segment(sid).alive.then(|| nd_sim::landscape::earthwork_hold(&world.landscape, roads, &world.road_z, &world.road_inner, sid)).flatten()
        })
        .collect()
}

/// The retaining walls of every held way, as runs of pieces (each run one
/// unbroken wall).
pub fn earthwork_wall_pieces(world: &World) -> Vec<Vec<WallPiece>> {
    let holds = earthwork_holds(world);
    let probe = crate::lot_ground::TerrainProbe::new(world);
    let mut runs = bench_wall_runs(world, &holds, &probe, false);
    for (sid, seg) in world.roads.alive_segments() {
        if seg.tunnel || !cut_out(world, &holds, sid) {
            continue;
        }
        for sgn in [-1.0f32, 1.0] {
            runs.extend(held_edge(world, &holds, &probe, sid, sgn).runs);
        }
    }
    runs
}

/// [r27-junctionlook] The walls as drawn before r27: every held way's in
/// 4 m pieces (`bench_wall_runs` for all of them), for probes comparing.
pub fn earthwork_wall_pieces_4m(world: &World) -> Vec<Vec<WallPiece>> {
    let holds = earthwork_holds(world);
    let probe = crate::lot_ground::TerrainProbe::new(world);
    bench_wall_runs(world, &holds, &probe, true)
}

/// [r4-hillside] The walls of the ways in a bench on a hillside, 4 m pieces
/// in runs (a lone piece dropped); with `every`, those of every held way
/// (the walls before r27).
fn bench_wall_runs(world: &World, holds: &[Option<Hold>], probe: &crate::lot_ground::TerrainProbe, every: bool) -> Vec<Vec<WallPiece>> {
    let roads = &world.roads;
    let edge = world.landscape.land_half();
    let mut runs: Vec<Vec<WallPiece>> = Vec::new();
    for (sid, seg) in roads.alive_segments() {
        if seg.tunnel {
            continue;
        }
        let Some(hold) = holds[sid.0 as usize] else { continue };
        // [r27-junctionlook] A cutting or fill: continuous walls along the
        // edge (`held_runs`).
        if hold != Hold::Bench && !every && cut_out(world, holds, sid) {
            continue;
        }
        let (a, b) = roads.segment_points(sid);
        let len = a.distance(b);
        if len < 0.5 {
            continue;
        }
        let dir = (b - a) / len;
        let side = Vec2::new(-dir.y, dir.x);
        // [pt-visual] A deep cutting or a high fill is held by a retaining
        // wall filling the band the ground is held in (`earthwork_band`),
        // its face at the shoulder or the back of the pavement. A way eased
        // into a gentle slope is graded, not walled (F11).
        let (face, back) = nd_sim::landscape::held_band(seg, hold);
        let bench = hold == Hold::Bench;
        let steps = (len / 4.0).ceil().max(1.0) as usize;
        // [r15-hillside] Each side's wall a 4 m piece at a time, kept apart
        // so a lone piece left between two ways can be dropped.
        let mut pieces: [Vec<Option<WallPiece>>; 2] = [vec![None; steps], vec![None; steps]];
        for k in 0..steps {
            let (t0, t1) = (k as f32 / steps as f32, (k + 1) as f32 / steps as f32);
            let (p0, p1) = (a.lerp(b, t0), a.lerp(b, t1));
            // [r44-bends] Past the map's edge the land is drawn up to the way
            // (`horizon::far_ground`), not to the height the wall would hold:
            // the walls stood free beside the highways out there.
            if [p0, p1].iter().any(|p| p.x.abs().max(p.y.abs()) > edge) {
                continue;
            }
            let (r0, r1) = (world.road_height(sid, t0), world.road_height(sid, t1));
            for (si, sgn) in [-1.0f32, 1.0].into_iter().enumerate() {
                let out2 = side * sgn;
                let behind = out2 * (back + 1.0);
                let natural = |p: Vec2| world.landscape.height(p).max(BANK_HEIGHT);
                let cap = nd_sim::landscape::BENCH_WALL_MAX;
                let on_lot = |p: Vec2| world.parcels.at(p).and_then(|i| world.parcels.parcels.get(i)).is_some_and(|q| q.lot.is_some());
                let side_ground = |p: Vec2, r: f32| if on_lot(p) { world.ground_height(p) } else { natural(p).clamp(r - cap, r + cap) };
                let (g0, g1) = if bench {
                    (side_ground(p0 + out2 * (back + 2.0), r0), side_ground(p1 + out2 * (back + 2.0), r1))
                } else {
                    (world.ground_height(p0 + behind), world.ground_height(p1 + behind))
                };
                let (q0, q1) = (p0 + out2 * face, p1 + out2 * face);
                let (e0, e1) = (p0 + out2 * back, p1 + out2 * back);
                if [q0, q1, (q0 + q1) * 0.5, e0, e1].iter().any(|q| on_other_way(roads, sid, *q)) {
                    continue;
                }
                if [q0, q1, (q0 + q1) * 0.5].iter().any(|q| in_other_band(world, holds, sid, *q)) {
                    continue;
                }
                let hold = match hold {
                    Hold::Bench if g0.min(g1) - r0.max(r1) >= BENCH_WALL_MIN || (g0 - r0 >= BENCH_WALL_MIN && g1 - r1 >= BENCH_WALL_MIN) => Hold::Cut,
                    Hold::Bench if r0.min(r1) - g0.max(g1) >= BENCH_WALL_MIN || (r0 - g0 >= BENCH_WALL_MIN && r1 - g1 >= BENCH_WALL_MIN) => Hold::Fill,
                    Hold::Bench => continue,
                    h => h,
                };
                let least = if bench { BENCH_WALL_MIN } else { 1.2 };
                let piece = match hold {
                    Hold::Cut if bench => {
                        let (t0, t1) = (g0.min(natural(q0)).clamp(r0, r0 + cap) + 0.35, g1.min(natural(q1)).clamp(r1, r1 + cap) + 0.35);
                        let (t0, t1) = (t0.max(probe.height(q0) + 0.15), t1.max(probe.height(q1) + 0.15));
                        WallPiece { sid, a: q0, b: q1, out: out2, back: 0.45, foot_a: r0 - 0.5, foot_b: r1 - 0.5, top_a: t0, top_b: t1, outer_foot: None, kind: WallKind::Cut }
                    }
                    Hold::Cut => {
                        if g0 - r0 < least && g1 - r1 < least {
                            continue;
                        }
                        let (t0, t1) = (g0.max(r0) + 0.6, g1.max(r1) + 0.6);
                        WallPiece { sid, a: q0, b: q1, out: out2, back: back - face, foot_a: r0 - 0.5, foot_b: r1 - 0.5, top_a: t0, top_b: t1, outer_foot: None, kind: WallKind::Cut }
                    }
                    Hold::Fill => {
                        if r0 - g0 < least && r1 - g1 < least {
                            continue;
                        }
                        let parapet = if seg.kind == nd_sim::roads::RoadKind::Path { 1.0 } else { 0.9 };
                        WallPiece { sid, a: q0, b: q1, out: out2, back: back - face, foot_a: r0 - 0.1, foot_b: r1 - 0.1, top_a: r0 + parapet, top_b: r1 + parapet, outer_foot: Some((g0.min(r0) - 0.5, g1.min(r1) - 0.5)), kind: WallKind::Fill }
                    }
                    Hold::Bench => continue,
                };
                pieces[si][k] = Some(piece);
            }
        }
        for side_pieces in pieces {
            let mut run: Vec<WallPiece> = Vec::new();
            for k in 0..steps {
                let lone = steps >= 3 && k > 0 && k + 1 < steps && side_pieces[k].is_some() && side_pieces[k - 1].is_none() && side_pieces[k + 1].is_none();
                match &side_pieces[k] {
                    Some(p) if !lone => run.push(p.clone()),
                    _ => {
                        if !run.is_empty() {
                            runs.push(std::mem::take(&mut run));
                        }
                    }
                }
            }
            if !run.is_empty() {
                runs.push(run);
            }
        }
    }
    runs
}

/// [r27-junctionlook] Whether held way `sid` is cut out of the ground mesh
/// and walled along its edges (`held_edge`): a cutting or a fill (not a
/// bench), not within 24 m of the map's edge (the far ground meets the
/// map's last row of ground vertices there, which a hole would break: such
/// a way keeps the 4 m wall pieces).
fn cut_out(world: &World, holds: &[Option<Hold>], sid: SegmentId) -> bool {
    if !matches!(holds.get(sid.0 as usize).copied().flatten(), Some(Hold::Cut) | Some(Hold::Fill)) {
        return false;
    }
    let (a, b) = world.roads.segment_points(sid);
    let edge = world.landscape.land_half() - 24.0;
    [a, b].iter().all(|p| p.x.abs() < edge && p.y.abs() < edge)
}

/// [r27-junctionlook] Where a held way's wall face stands at one of its ends
/// on side `sgn`: the face's corner, mitred with the next held cutting or
/// fill where the way just carries on through the node (two ways meet
/// there), else square, `ext` metres past the node.
fn face_corner(world: &World, holds: &[Option<Hold>], sid: SegmentId, sgn: f32, at_b: bool, ext: f32) -> (Vec2, bool) {
    let roads = &world.roads;
    let seg = roads.segment(sid);
    let (a, b) = roads.segment_points(sid);
    let dir = (b - a).normalize_or_zero();
    let out = dir.perp() * sgn;
    let (face, _) = nd_sim::landscape::held_band(seg, holds[sid.0 as usize].unwrap_or(Hold::Cut));
    let (n, p, away) = if at_b { (seg.b, b, dir) } else { (seg.a, a, -dir) };
    let others: Vec<SegmentId> = roads.node(n).segments.iter().copied().filter(|&o| o != sid && roads.segment(o).alive).collect();
    if let [o] = others[..] {
        if cut_out(world, holds, o) {
            let os = roads.segment(o);
            let (oa, ob) = roads.segment_points(o);
            let od = (ob - oa).normalize_or_zero();
            let mut oo = od.perp();
            if oo.dot(out) < 0.0 {
                oo = -oo;
            }
            let (oface, _) = nd_sim::landscape::held_band(os, holds[o.0 as usize].unwrap_or(Hold::Cut));
            let m = (out + oo).normalize_or_zero();
            let c = m.dot(out);
            if c > 0.3 && (oface - face).abs() < 0.5 {
                return (p + m * (face / c), true);
            }
        }
    }
    (p + out * face + away * ext, false)
}

/// [r27-junctionlook] How far past a node the ground's hole runs where the
/// held way does not carry on into another (a junction, the way's end).
const HOLE_EXT: f32 = 0.3;

/// [r27-junctionlook] A wall run shorter than this, not carried on by the
/// next held way's wall, is drawn as a skirt (a face flush with the ground,
/// no coping): a short block with end faces stood loose at a junction's
/// corner.
pub const SHORT_RUN: f32 = 8.0;

/// [r27-junctionlook] Gaps in a wall (stations where the coping would lie
/// on another way's paving) up to this long are walled over with a thin
/// coping, so one wall does not break into short blocks round a corner.
const BRIDGE_GAP: f32 = 6.0;

/// [r27-junctionlook] The floor drawn under the whole of a held way's hole,
/// this far under the road (under the asphalt and the verge): wherever no
/// paving, junction pad, verge or coping covers the hole, the floor does
/// (no sky seen through the ground at a junction's corner).
const FLOOR_DROP: f32 = 0.04;

/// [r27-junctionlook] One side of a held way: its wall runs, the skirts
/// closing the ground's hole where no wall stands, and the verge from the
/// paving to the face.
struct HeldEdge {
    runs: Vec<Vec<WallPiece>>,
    /// (from, to, low/high at from, low/high at to, out): double-sided.
    skirts: Vec<(Vec2, Vec2, (f32, f32), (f32, f32))>,
    /// The verge strip: (inner a, inner b, face a, face b, height a, b).
    verge: Vec<(Vec2, Vec2, Vec2, Vec2, f32, f32)>,
}

/// [r27-junctionlook] How deep a cutting's or fill's coping is (the wall's
/// thickness): the ground behind is the drawn ground.
pub const HELD_COPING: f32 = 0.5;

/// [r27-junctionlook] The edge of held way `sid` on side `sgn`. The ground
/// mesh is cut out from the way to the wall's face (`earthwork_holes`); the
/// wall is one piece every 2 m or so (and at every bend of the drawn ground
/// along it) with its top on the drawn ground just behind it, so it follows
/// the bank in one unbroken line: never under a parapet's height over the
/// way (0.6 m in a cutting, 0.9 m on a fill), with its back face down to the
/// ground where that lies lower. It stops where another way's paving or
/// wall band comes, with a skirt closing the ground's edge there.
fn held_edge(world: &World, holds: &[Option<Hold>], probe: &crate::lot_ground::TerrainProbe, sid: SegmentId, sgn: f32) -> HeldEdge {
    let roads = &world.roads;
    let seg = roads.segment(sid);
    let hold = holds[sid.0 as usize].unwrap_or(Hold::Cut);
    let (a, b) = roads.segment_points(sid);
    let len = a.distance(b);
    let mut e = HeldEdge { runs: Vec::new(), skirts: Vec::new(), verge: Vec::new() };
    if len < 0.5 {
        return e;
    }
    let dir = (b - a) / len;
    let out = dir.perp() * sgn;
    let pave = if seg.is_motorway() { seg.half_width() } else { seg.corridor_half_width() } - 0.05;
    // The hole's whole side (out to `HOLE_EXT` past a node where the way
    // does not carry on), so nothing along it is left open.
    let ((fa, mitre_a), (fb, mitre_b)) = (face_corner(world, holds, sid, sgn, false, HOLE_EXT), face_corner(world, holds, sid, sgn, true, HOLE_EXT));
    let side_len = fa.distance(fb).max(1e-3);
    // Stations: every 2 m or less, and wherever the drawn ground bends
    // along the face.
    let mut ts: Vec<f32> = probe.breaks(fa, fb);
    let n = (side_len / 2.0).ceil().max(1.0) as usize;
    ts.extend((1..n).map(|k| k as f32 / n as f32));
    ts.sort_by(|x, y| x.total_cmp(y));
    ts.dedup_by(|x, y| (*x - *y).abs() * side_len < 0.25);
    let parapet = if hold == Hold::Fill { 0.9 } else { 0.6 };
    #[derive(Clone, Copy, PartialEq)]
    enum St {
        Wall,
        Skirt,
        Covered,
    }
    struct Station {
        /// The point on the face, and the way's centre line abreast of it.
        q: Vec2,
        m: Vec2,
        r: f32,
        g: f32,
        gb: f32,
        st: St,
        /// Walled over a short gap: a thin coping.
        thin: bool,
    }
    let mut stations: Vec<Station> = ts
        .iter()
        .map(|&t| {
            let q = fa.lerp(fb, t);
            let along = (q - a).dot(dir);
            let r = world.road_height(sid, (along / len).clamp(0.0, 1.0));
            let g = probe.height(q + out * 0.02);
            let gb = probe.height(q + out * (HELD_COPING + 0.05));
            let st = if on_other_way(roads, sid, q) {
                St::Covered
            } else if on_other_way(roads, sid, q + out * HELD_COPING) || in_other_band(world, holds, sid, q) {
                St::Skirt
            } else {
                St::Wall
            };
            Station { q, m: a + dir * along, r, g, gb, st, thin: false }
        })
        .collect();
    let last = stations.len() - 1;
    // The wall's runs as station ranges (first, last).
    let wall_runs = |st: &[Station]| -> Vec<(usize, usize)> {
        let mut v = Vec::new();
        let mut i = 0;
        while i < st.len() {
            if st[i].st == St::Wall {
                let j0 = i;
                while i + 1 < st.len() && st[i + 1].st == St::Wall {
                    i += 1;
                }
                if i > j0 {
                    v.push((j0, i));
                }
            }
            i += 1;
        }
        v
    };
    // Wall over a short gap of skirt stations between two runs.
    let runs0 = wall_runs(&stations);
    for w in runs0.windows(2) {
        let ((_, j1), (i2, _)) = (w[0], w[1]);
        if stations[j1].q.distance(stations[i2].q) <= BRIDGE_GAP && stations[j1 + 1..i2].iter().all(|s| s.st == St::Skirt) {
            for s in &mut stations[j1 + 1..i2] {
                s.st = St::Wall;
                s.thin = true;
            }
        }
    }
    // A short run not carried on by the next held way's wall: a skirt.
    for (i, j) in wall_runs(&stations) {
        let length = stations[i].q.distance(stations[j].q);
        let carried = (i == 0 && mitre_a) || (j == last && mitre_b);
        if length < SHORT_RUN && !carried {
            for s in &mut stations[i..=j] {
                s.st = St::Skirt;
            }
        }
    }
    let mut run: Vec<WallPiece> = Vec::new();
    for w in stations.windows(2) {
        let (s0, s1) = (&w[0], &w[1]);
        if s0.st == St::Wall && s1.st == St::Wall {
            let (c0, c1) = (s0.m + out * pave, s1.m + out * pave);
            e.verge.push((c0, c1, s0.q, s1.q, s0.r + 0.02, s1.r + 0.02));
            let top = |s: &Station| (s.g + 0.15).max(s.r + parapet);
            let (t0, t1) = (top(s0), top(s1));
            let back = if s0.thin || s1.thin { 0.2 } else { HELD_COPING };
            run.push(WallPiece { sid, a: s0.q, b: s1.q, out, back, foot_a: s0.r - 0.5, foot_b: s1.r - 0.5, top_a: t0, top_b: t1, outer_foot: Some((s0.gb.min(t0) - 0.3, s1.gb.min(t1) - 0.3)), kind: if hold == Hold::Fill { WallKind::Fill } else { WallKind::Cut } });
            continue;
        }
        if !run.is_empty() {
            e.runs.push(std::mem::take(&mut run));
        }
        if s0.st != St::Covered && s1.st != St::Covered {
            let span = |s: &Station| (s.r.min(s.g) - 0.3, (s.r + 0.03).max(s.g + 0.05));
            if (s0.g - s0.r).abs() > 0.1 || (s1.g - s1.r).abs() > 0.1 {
                e.skirts.push((s0.q, s1.q, span(s0), span(s1)));
            }
        }
    }
    if !run.is_empty() {
        e.runs.push(run);
    }
    e
}

/// [r27-junctionlook] The ground cut out under every way in a held cutting
/// or on a held fill, from the way out to its walls' faces (mitred where
/// the next held piece carries on, else 0.3 m past the node): the way, its
/// verge and its walls are drawn there, and the coarse ground mesh never
/// shows through the road or stands in steps along it.
pub fn earthwork_holes(world: &World) -> Vec<Vec<Vec2>> {
    earthwork_holes_of(world, &earthwork_holds(world))
}

pub(crate) fn earthwork_holes_of(world: &World, holds: &[Option<Hold>]) -> Vec<Vec<Vec2>> {
    if world.landscape.is_flat() {
        return Vec::new();
    }
    let roads = &world.roads;
    roads
        .alive_segments()
        .filter(|(sid, s)| !s.tunnel && cut_out(world, holds, *sid))
        .filter_map(|(sid, _)| earthwork_hole(world, holds, sid))
        .collect()
}

/// [r27-junctionlook] Held way `sid`'s hole in the ground: its walls' face
/// corners, side -1 from `a` to `b`, then side 1 back.
fn earthwork_hole(world: &World, holds: &[Option<Hold>], sid: SegmentId) -> Option<Vec<Vec2>> {
    let (a, b) = world.roads.segment_points(sid);
    if a.distance(b) < 0.5 {
        return None;
    }
    let c = |sgn: f32, at_b: bool| face_corner(world, holds, sid, sgn, at_b, HOLE_EXT).0;
    Some(vec![c(-1.0, false), c(-1.0, true), c(1.0, true), c(1.0, false)])
}

/// Draw every held way's retaining walls ([`earthwork_wall_pieces`]).
pub fn earthwork_walls(world: &World, probe: &crate::lot_ground::TerrainProbe, g: &mut Geometry, concrete: [f32; 3]) {
    let wall = rgba(mul(concrete, 0.75));
    let coping = rgba(mul(concrete, 0.6));
    let m = g.part(Surface::Concrete);
    let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let verge_c = rgba(mul(concrete, 0.7));
    let holds = earthwork_holds(world);
    {
        for (sid, seg) in world.roads.alive_segments() {
            if seg.tunnel || !cut_out(world, &holds, sid) {
                continue;
            }
            // The floor under the whole hole, in strips across it.
            if let Some(h) = earthwork_hole(world, &holds, sid) {
                let (a, b) = world.roads.segment_points(sid);
                let (len, dir) = (a.distance(b), (b - a).normalize_or_zero());
                let n = (h[0].distance(h[1]).max(h[3].distance(h[2])) / 2.0).ceil().max(1.0) as usize;
                let at = |k: usize| {
                    let t = k as f32 / n as f32;
                    let (l, r) = (h[0].lerp(h[1], t), h[3].lerp(h[2], t));
                    let y = world.road_height(sid, (((l + r) * 0.5 - a).dot(dir) / len).clamp(0.0, 1.0)) - FLOOR_DROP;
                    (l, r, y)
                };
                for k in 0..n {
                    let ((l0, r0, y0), (l1, r1, y1)) = (at(k), at(k + 1));
                    m.quad_facing([v(l0, y0), v(l1, y1), v(r1, y1), v(r0, y0)], Vec3::Y, verge_c);
                }
            }
            for sgn in [-1.0f32, 1.0] {
                let e = held_edge(world, &holds, probe, sid, sgn);
                let out = {
                    let (a, b) = world.roads.segment_points(sid);
                    let d = (b - a).normalize_or_zero().perp() * sgn;
                    Vec3::new(d.x, 0.0, d.y)
                };
                for (c0, c1, q0, q1, h0, h1) in e.verge {
                    m.quad_facing([v(c0, h0), v(c1, h1), v(q1, h1), v(q0, h0)], Vec3::Y, verge_c);
                }
                for (q0, q1, (l0, h0), (l1, h1)) in e.skirts {
                    let quad = [v(q0, l0), v(q1, l1), v(q1, h1), v(q0, h0)];
                    m.quad_facing(quad, out, wall);
                    m.quad_facing(quad, -out, wall);
                }
                for run in &e.runs {
                    draw_run(m, run, wall, coping, true);
                }
            }
        }
    }
    for run in bench_wall_runs(world, &holds, probe, false) {
        draw_run(m, &run, wall, coping, false);
    }
}

/// [r27-junctionlook] A held way's wall run: each piece's face, coping
/// and back face, and an end face closing the wall where the run stops.
fn draw_run(m: &mut crate::mesh::MeshData, run: &[WallPiece], wall: [f32; 4], coping: [f32; 4], ends: bool) {
    let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    for p in run {
        let out = Vec3::new(p.out.x, 0.0, p.out.y);
        let (ca, cb) = (p.a + p.out * p.back, p.b + p.out * p.back);
        m.quad_facing([v(p.a, p.foot_a), v(p.b, p.foot_b), v(p.b, p.top_b), v(p.a, p.top_a)], -out, wall);
        m.quad_facing([v(p.a, p.top_a), v(p.b, p.top_b), v(cb, p.top_b), v(ca, p.top_a)], Vec3::Y, coping);
        if let Some((fa, fb)) = p.outer_foot {
            if p.top_a - fa > 0.05 || p.top_b - fb > 0.05 {
                m.quad_facing([v(ca, fa), v(cb, fb), v(cb, p.top_b), v(ca, p.top_a)], out, wall);
            }
        }
    }
    if !ends {
        return;
    }
    if let (Some(f), Some(l)) = (run.first(), run.last()) {
        for (p, top, foot, along) in [(f.a, f.top_a, f.foot_a.min(f.outer_foot.map_or(f.foot_a, |o| o.0)), (f.a - f.b).normalize_or_zero()), (l.b, l.top_b, l.foot_b.min(l.outer_foot.map_or(l.foot_b, |o| o.1)), (l.b - l.a).normalize_or_zero())] {
            let c = p + f.out * f.back;
            let n = Vec3::new(along.x, 0.0, along.y);
            m.quad_facing([v(p, foot), v(c, foot), v(c, top), v(p, top)], n, wall);
        }
    }
}

/// [r27-junctionlook] Flat concrete drawn beside the underpasses' lower
/// ways within `within` (m2): the copings of their wing walls past a
/// metre deep.
pub fn underpass_apron_area(world: &World, within: &dyn Fn(Vec2) -> bool) -> f32 {
    super::works::underpass_walls(world, &crate::lot_ground::TerrainProbe::new(world), &mut Geometry::default(), [0.5; 3], [0.4; 3], within)
}
