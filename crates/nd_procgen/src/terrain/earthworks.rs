//! [r27-junctionlook] The retaining walls of held earthworks
//! (`nd_sim::landscape::earthwork_hold`): a way in a deep cutting, on a
//! high fill, sunk by the player, or in a bench on a hillside. Worked out as
//! pieces in runs ([`earthwork_wall_pieces`]) and drawn from them
//! ([`earthwork_walls`]), so probes and tests can count loose pieces and
//! steps along a wall.

use super::works::{in_other_band, on_other_way, on_other_way_under, BENCH_WALL_MIN};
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
        let Some(h) = earthwork_hole(world, &holds, sid) else { continue };
        let floor = Floor::new(world, &holds, sid, &h);
        for sgn in [-1.0f32, 1.0] {
            runs.extend(held_edge(world, &holds, &probe, &floor, sgn).runs);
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
                let parts = side_pieces[k].as_ref().filter(|_| !lone).map_or_else(Vec::new, |p| open_at_steps(world, p));
                if parts.is_empty() && !run.is_empty() {
                    runs.push(std::mem::take(&mut run));
                }
                for p in parts {
                    if run.last().is_some_and(|l| l.b.distance(p.a) > 0.01) {
                        runs.push(std::mem::take(&mut run));
                    }
                    run.push(p);
                }
            }
            if !run.is_empty() {
                runs.push(run);
            }
        }
    }
    runs
}

/// [r46-fix] What is left of a piece of guard wall where steps go down from
/// the sidewalk to a beach (`WalkGraph::steps`): it is open there, as wide as
/// they are. (It ran on across their top, and everybody who came to the beach
/// or left it went through the concrete. Harvey, 2026-12-25: "a biker halfway
/// thru a wall".)
fn open_at_steps(world: &World, p: &WallPiece) -> Vec<WallPiece> {
    let len = p.a.distance(p.b);
    let along = (p.b - p.a) / len.max(1e-3);
    let mut parts: Vec<(f32, f32)> = vec![(0.0, len)];
    for (_, f) in world.walk.steps.all() {
        let (rel, down) = (f.a - p.a, (f.b - f.a).normalize_or_zero());
        // (From the line they start at to where the wall ends they go through it.)
        if down.dot(p.out) < 0.7 || !(-1.0..p.back).contains(&rel.dot(p.out)) {
            continue;
        }
        let lean = down.dot(along) / down.dot(p.out);
        let at = rel.dot(along) + lean * (0.5 * p.back - rel.dot(p.out));
        let half = nd_sim::walk::BEACH_STEPS_HALF * lean.hypot(1.0) + 0.5 * p.back * lean.abs();
        parts = parts.iter().flat_map(|&(a, b)| [(a, b.min(at - half)), (a.max(at + half), b)]).filter(|(a, b)| b - a > 0.05).collect();
    }
    let at = |(x, y): (f32, f32), k: f32| x + (y - x) * k;
    let cut = |(s, t): (f32, f32)| {
        let (j, k) = (s / len.max(1e-3), t / len.max(1e-3));
        let (foot, top) = ((p.foot_a, p.foot_b), (p.top_a, p.top_b));
        WallPiece {
            a: p.a.lerp(p.b, j),
            b: p.a.lerp(p.b, k),
            foot_a: at(foot, j),
            foot_b: at(foot, k),
            top_a: at(top, j),
            top_b: at(top, k),
            outer_foot: p.outer_foot.map(|o| (at(o, j), at(o, k))),
            ..p.clone()
        }
    };
    parts.into_iter().map(cut).collect()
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
/// there), else square, `ext` metres past the node. With the way it is mitered
/// with.
fn face_corner(world: &World, holds: &[Option<Hold>], sid: SegmentId, sgn: f32, at_b: bool, ext: f32) -> (Vec2, Option<SegmentId>) {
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
            // The same side of the other way, followed through the node (past a
            // right angle that is no longer the one that points the same way).
            let leaves = if os.a == n { ob - oa } else { oa - ob }.normalize_or_zero();
            let oo = leaves.perp() * out.dot(away.perp()).signum();
            let (oface, _) = nd_sim::landscape::held_band(os, holds[o.0 as usize].unwrap_or(Hold::Cut));
            let m = (out + oo).normalize_or_zero();
            let c = m.dot(out);
            if c > 0.3 && (oface - face).abs() < 0.5 {
                return (p + m * (face / c), Some(o));
            }
        }
    }
    (p + out * face + away * ext, None)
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

/// [r44-bends] Another way at one end of a held way, for the height of the
/// floor there.
pub(super) struct Meet {
    way: SegmentId,
    /// Their node, the direction the other way leaves it in, and how much
    /// that climbs per meter.
    at: Vec2,
    away: Vec2,
    climb: f32,
    /// How far from the node the two are drawn into each other.
    reach: f32,
    /// The held way bends into this one, toward this side of it. (None: they
    /// meet in a junction.)
    bend: Option<f32>,
    /// Where they meet in a junction that has a pad, its corner between the
    /// two: on which side of the held way, how far along it from the node, and
    /// the height of the lower of the two there.
    pad: Option<(f32, f32, f32)>,
}

/// The ways that held way `sid` meets at its end.
pub(super) fn meets(world: &World, holds: &[Option<Hold>], sid: SegmentId, at_b: bool) -> Vec<Meet> {
    let roads = &world.roads;
    let seg = roads.segment(sid);
    let half = |s: &nd_sim::roads::Segment| if s.is_street() { s.corridor_half_width() } else { s.half_width() };
    let (a, b) = roads.segment_points(sid);
    let (n, dir) = (if at_b { seg.b } else { seg.a }, (b - a).normalize_or_zero());
    let away = if at_b { -dir } else { dir };
    let others: Vec<SegmentId> = roads.node(n).segments.iter().copied().filter(|&o| o != sid && roads.segment(o).alive && !roads.segment(o).tunnel).collect();
    let (face, _) = nd_sim::landscape::held_band(seg, holds[sid.0 as usize].unwrap_or(Hold::Cut));
    let bends = others.len() == 1;
    others
        .into_iter()
        .map(|way| {
            let o = roads.segment(way);
            let (oa, ob) = roads.segment_points(way);
            let od = if o.a == n { ob - oa } else { oa - ob }.normalize_or_zero();
            let (cos, sin) = (away.dot(od), away.perp_dot(od).abs());
            // Twice as far as the inner corner of the two (as
            // `street::profile` lays a bend); to the junction's mouth.
            let reach = if bends { 2.0 * face * sin / (1.0 - cos).max(0.1) + 0.5 } else { ((half(o) + half(seg) * cos) / sin.max(0.35)).clamp(half(o), 25.0) + 6.0 };
            let along = |id: SegmentId, from_b: bool, len: f32, s: f32| {
                let t = (s / len.max(0.1)).clamp(0.0, 1.0);
                world.road_height(id, if from_b { 1.0 - t } else { t })
            };
            let (long, side) = (oa.distance(ob), dir.perp().dot(od).signum());
            let pad = (!bends && o.is_street() && crate::street::pad_node(roads, n)).then(|| {
                let s = reach - 6.0;
                let c = away * s + dir.perp() * side * half(seg);
                (side, s, along(sid, at_b, a.distance(b), s).min(along(way, o.b == n, long, c.dot(od))))
            });
            let climb = (along(way, o.b == n, long, long) - along(way, o.b == n, long, 0.0)) / long.max(0.1);
            Meet { way, at: roads.node(n).pos, away: od, climb, reach, bend: bends.then_some(side), pad }
        })
        .collect()
}

/// The height of what lies beside way `sid` at `p`, `s` meters along it on
/// side `sgn`: the way's own, but never over the street as drawn, which
/// leaves it where it meets others. At a bend's inner corner that lies
/// between the two, and a junction's pad falls with the ways that fall from
/// it (as steeply as their first piece: a ring's are short), toward its
/// corners with the held way itself too.
pub(super) fn height_beside(world: &World, sid: SegmentId, ends: &[Vec<Meet>; 2], sgn: f32, p: Vec2, s: f32) -> f32 {
    let (a, b) = world.roads.segment_points(sid);
    let len = a.distance(b).max(0.01);
    let own = world.road_height(sid, (s / len).clamp(0.0, 1.0));
    ends.iter().zip([s, len - s]).flat_map(|(meets, from)| meets.iter().filter(move |o| from < o.reach).map(move |o| (o, from))).fold(own, |y, (o, from)| {
        match o.bend {
            Some(side) if side == sgn => {
                let (oa, ob) = world.roads.segment_points(o.way);
                y.min(world.road_height(o.way, nd_sim::roads::project_on_segment(p, oa, ob).0))
            }
            Some(_) => y,
            None => {
                let y = y.min(own + o.climb.min(0.0) * (p - o.at).dot(o.away).max(0.0));
                o.pad.filter(|(side, corner, _)| *side == sgn && from < *corner).map_or(y, |(.., low)| y.min(low))
            }
        }
    })
}

/// [r44-bends] The floor under the hole of a held way: how high it lies, for
/// what is drawn there (`held_floor`) and for the walls and skirts at the edge
/// of the land, which reach down to it.
pub(super) struct Floor<'w> {
    world: &'w World,
    sid: SegmentId,
    a: Vec2,
    dir: Vec2,
    ends: [Vec<Meet>; 2],
    /// Lower ways within the hole (a ramp falling away from its highway, a
    /// street in the next cutting): the floor goes under them, in cells of
    /// `CELL` meters. It covered their lanes. (The piece the way goes on into
    /// is seen to by `height_beside`.)
    lower: Vec<SegmentId>,
    /// And the roads of tunnels: where one lies less than `ROOF` meters beneath
    /// it, no roof fits between the two (a street coming down to meet one).
    open: Vec<SegmentId>,
}

impl<'w> Floor<'w> {
    const CELL: f32 = 2.0;
    const ROOF: f32 = 5.0;

    /// Under hole `h` of way `sid`.
    pub(super) fn new(world: &'w World, holds: &[Option<Hold>], sid: SegmentId, h: &[Vec2]) -> Self {
        let roads = &world.roads;
        let (a, b) = roads.segment_points(sid);
        let ends = [false, true].map(|at_b| meets(world, holds, sid, at_b));
        let around = h.iter().map(|p| nd_sim::roads::project_on_segment(*p, a, b).1.distance(*p)).fold(0.0, f32::max);
        let mut lower = super::works::lower_ways(world, &[], sid, around);
        lower.retain(|o| !super::works::leads_on(roads, sid, *o));
        let around = Vec2::splat(around + 20.0);
        let open = roads.segments_in_box(a.min(b) - around, a.max(b) + around).filter(|&o| o != sid && roads.segment(o).alive && roads.segment(o).tunnel).collect();
        Self { world, sid, a, dir: (b - a).normalize_or_zero(), ends, lower, open }
    }

    /// Its height at `p` as far as the way itself and those it meets go, and
    /// under a lower way there.
    fn at(&self, p: Vec2) -> (f32, Option<f32>) {
        let off = p - self.a;
        let y = height_beside(self.world, self.sid, &self.ends, off.dot(self.dir.perp()).signum(), p, off.dot(self.dir));
        // (Any way lower than it: a verge may lie 10 cm over one.)
        let drop = |ways: &[SegmentId]| super::works::verge_drop_in(self.world, ways, p, y + 0.1, Self::CELL);
        let roads = self.open.iter().filter_map(|o| drop(&[*o])).filter(|h| y - h < Self::ROOF);
        (y, drop(&self.lower).into_iter().chain(roads).reduce(f32::min))
    }

    fn height(&self, p: Vec2) -> f32 {
        let (y, drop) = self.at(p);
        drop.map_or(y, |d| d.min(y))
    }

    /// The lowest it lies within a cell of `p` along `d`.
    fn low(&self, p: Vec2, d: Vec2) -> f32 {
        [-Self::CELL, 0.0, Self::CELL].map(|s| self.height(p + d * s)).into_iter().fold(f32::MAX, f32::min)
    }
}

/// The floor under the whole hole `h` of a way (its corners on side -1
/// from `a` to `b`, then on side 1 back), `FLOOR_DROP` under the way there.
/// [r44-bends] Each point of its two edges lies by its own place
/// along the way. A strip across it had one height, that of its middle: with
/// the ends of the hole mitered one way at one bend and the other way at the
/// next, one edge of a climbing street's floor came out meters further up the
/// climb and stood over the lanes the whole way between the bends
/// ([`height_beside`]).
pub(super) fn held_floor(floor: &Floor, h: &[Vec2], m: &mut crate::mesh::MeshData, color: [f32; 4]) {
    let (world, sid, ends) = (floor.world, floor.sid, &floor.ends);
    let (a, b) = world.roads.segment_points(sid);
    let (len, dir) = (a.distance(b), floor.dir);
    if !floor.lower.is_empty() || !floor.open.is_empty() {
        let cells = |d: f32| (d / Floor::CELL).ceil().max(1.0) as usize;
        let (n, c) = (cells(h[0].distance(h[1]).max(h[3].distance(h[2]))), cells(h[0].distance(h[3]).max(h[1].distance(h[2]))));
        let at = |i: usize, j: usize| {
            let (u, t) = (i as f32 / n as f32, j as f32 / c as f32);
            let p = h[0].lerp(h[1], u).lerp(h[3].lerp(h[2], u), t);
            let (y, drop) = floor.at(p);
            (Vec3::new(p.x, y, p.y), drop)
        };
        let grid: Vec<Vec<(Vec3, Option<f32>)>> = (0..=n).map(|i| (0..=c).map(|j| at(i, j)).collect()).collect();
        if grid.iter().flatten().any(|(_, drop)| drop.is_some()) {
            let v = |i: usize, j: usize| {
                let (p, drop) = grid[i][j];
                Vec3::new(p.x, drop.map_or(p.y, |d| d.min(p.y)) - FLOOR_DROP, p.z)
            };
            for (i, j) in (0..n).flat_map(|i| (0..c).map(move |j| (i, j))) {
                m.quad_facing([v(i, j), v(i + 1, j), v(i + 1, j + 1), v(i, j + 1)], Vec3::Y, color);
            }
            return;
        }
    }
    // Each edge from end to end: a point every 2 m, and abreast of the nodes.
    let edge = |sgn: f32, p0: Vec2, p1: Vec2| -> Vec<(f32, Vec3)> {
        let (s0, s1) = ((p0 - a).dot(dir), (p1 - a).dot(dir));
        let inside = |s: &f32| *s > s0 + 0.05 && *s < s1 - 0.05;
        let mut at: Vec<f32> = (0..=(len / 2.0) as usize).map(|k| k as f32 * 2.0).chain([len]).filter(inside).collect();
        at.insert(0, s0);
        at.push(s1);
        at.into_iter()
            .map(|s| {
                let p = if s1 - s0 > 1e-3 { p0.lerp(p1, (s - s0) / (s1 - s0)) } else if s == s0 { p0 } else { p1 };
                (s, Vec3::new(p.x, height_beside(world, sid, ends, sgn, p, s) - FLOOR_DROP, p.y))
            })
            .collect()
    };
    let (l, r) = (edge(-1.0, h[0], h[1]), edge(1.0, h[3], h[2]));
    // Triangles across, on to whichever edge's next point comes first.
    let (mut i, mut j) = (0, 0);
    while i + 1 < l.len() || j + 1 < r.len() {
        let (p, q) = (l[i].1, r[j].1);
        let next = if j + 1 >= r.len() || (i + 1 < l.len() && l[i + 1].0 <= r[j + 1].0) {
            i += 1;
            l[i].1
        } else {
            j += 1;
            r[j].1
        };
        m.tri_facing(p, q, next, Vec3::Y, color);
    }
}

/// (From, to, low/high at from, low/high at to): double-sided.
type Skirt = (Vec2, Vec2, (f32, f32), (f32, f32));

/// A point on the edge of a held way's hole: where, the drawn ground just
/// beyond, and what a skirt there spans: from under the lower of floor and
/// ground to over the higher.
#[derive(Clone, Copy)]
struct Rim {
    p: Vec2,
    g: f32,
    span: (f32, f32),
    /// Do the two part there?
    parts: bool,
}

impl Rim {
    /// The way (or its floor, where another way's paving lies) `r` high, its
    /// floor `f`, `low` at the lowest within a cell.
    fn new(p: Vec2, g: f32, r: f32, f: f32, low: f32) -> Self {
        Self { p, g, span: (low.min(g) - 0.3, (r + 0.03).max(g + 0.05)), parts: (g - r).abs() > 0.1 || (g - f).abs() > 0.1 }
    }

    fn lerp(&self, o: &Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self { p: self.p.lerp(o.p, t), g: mix(self.g, o.g), span: (mix(self.span.0, o.span.0), mix(self.span.1, o.span.1)), parts: self.parts || o.parts }
    }
}

/// [r44-bends] The part of the edge of a hole from `p` to `q` (as shares of it)
/// where the land beyond, by `out`, is not cut for another way too.
pub(super) fn uncut(cuts: &crate::holes::HoleSet, p: Vec2, q: Vec2, out: Vec2) -> Option<(f32, f32)> {
    let cut = |t: f32| cuts.contains(p.lerp(q, t) + out);
    // To within a centimeter of where the other cut begins.
    let clear = |mut whole: f32, mut gone: f32| {
        for _ in 0..6 {
            let mid = (whole + gone) * 0.5;
            *if cut(mid) { &mut gone } else { &mut whole } = mid;
        }
        whole
    };
    match (cut(0.0), cut(1.0)) {
        (false, false) => Some((0.0, 1.0)),
        (false, true) => Some((0.0, clear(0.0, 1.0))),
        (true, false) => Some((clear(1.0, 0.0), 1.0)),
        (true, true) => None,
    }
}

/// [r44-bends] The skirt from `p` to `q` on the edge of held way `sid`'s hole
/// (`out`: away from it) where no wall stands. None where the land beyond is
/// cut for another way too, or lies at the floor's height; under another way's
/// paving it ends below that.
fn land_edge(world: &World, probe: &crate::lot_ground::TerrainProbe, sid: SegmentId, p: Rim, q: Rim, out: Vec2) -> Option<Skirt> {
    let beyond = |o: Rim| o.p + out * 0.05;
    if !(p.parts || q.parts) {
        return None;
    }
    let (t0, t1) = uncut(probe.cut_ways(), p.p, q.p, out * 0.05)?;
    let (p, q) = (p.lerp(&q, t0), p.lerp(&q, t1));
    let span = |o: Rim| {
        let over = super::works::other_way_surface(world, sid, &[], beyond(o)).filter(|h| *h > o.g);
        (o.span.0, over.map_or(o.span.1, |h| o.span.1.min(h - 0.02)))
    };
    let (a, b) = (span(p), span(q));
    (a.1 - a.0 > 0.1 && b.1 - b.0 > 0.1).then_some((p.p, q.p, a, b))
}

/// [r27-junctionlook] One side of a held way: its wall runs, the skirts
/// closing the ground's hole where no wall stands, and the verge from the
/// paving to the face.
struct HeldEdge {
    runs: Vec<Vec<WallPiece>>,
    skirts: Vec<Skirt>,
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
fn held_edge(world: &World, holds: &[Option<Hold>], probe: &crate::lot_ground::TerrainProbe, floor: &Floor, sgn: f32) -> HeldEdge {
    let sid = floor.sid;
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
    // (Always to the side's very end: where the ground bends close to it, the
    // wall stopped up to 25 cm short of the corner.)
    *ts.last_mut().expect("a side has its two ends") = 1.0;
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
            let back = q + out * (HELD_COPING + 0.05);
            let gb = probe.lot_floor_at(back, None).unwrap_or(f32::MAX).min(probe.height(back));
            // (A way on a deck or a hillside far above is not in its way.)
            let top = (g + 0.15).max(r + parapet);
            // Nor is the way it bends into: its paving reaches the face at the
            // corner, and the walls stopped 2 m short of it on both sides.
            let covered = |p: Vec2| on_other_way_under(world, sid, p, top, &[mitre_a, mitre_b]);
            let st = if covered(q) {
                St::Covered
            } else if covered(q + out * HELD_COPING) || in_other_band(world, holds, sid, q) {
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
        let carried = (i == 0 && mitre_a.is_some()) || (j == last && mitre_b.is_some());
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
            let foot = |s: &Station| (s.r - 0.5).min(floor.low(s.q, dir) - 0.3);
            run.push(WallPiece { sid, a: s0.q, b: s1.q, out, back, foot_a: foot(s0), foot_b: foot(s1), top_a: t0, top_b: t1, outer_foot: Some((s0.gb.min(t0) - 0.3, s1.gb.min(t1) - 0.3)), kind: if hold == Hold::Fill { WallKind::Fill } else { WallKind::Cut } });
            continue;
        }
        if !run.is_empty() {
            e.runs.push(std::mem::take(&mut run));
        }
        let bare = s0.st != St::Covered && s1.st != St::Covered;
        let [p, q] = [s0, s1].map(|s| {
            let f = floor.height(s.q);
            Rim::new(s.q, s.g, if bare { s.r } else { f }, f, floor.low(s.q, dir))
        });
        if bare {
            if p.parts || q.parts {
                e.skirts.push((p.p, q.p, p.span, q.span));
            }
        } else {
            // Another way's line runs here, but the land may not be cut for
            // it (beside a ramp's last meters before its highway): the sky
            // showed under the land's edge.
            e.skirts.extend((0..4).filter_map(|k| land_edge(world, probe, sid, p.lerp(&q, k as f32 / 4.0), p.lerp(&q, (k + 1) as f32 / 4.0), out)));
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
            let skirt = |m: &mut crate::mesh::MeshData, (q0, q1, (l0, h0), (l1, h1)): Skirt, out: Vec3| {
                let quad = [v(q0, l0), v(q1, l1), v(q1, h1), v(q0, h0)];
                m.quad_facing(quad, out, wall);
                m.quad_facing(quad, -out, wall);
            };
            let Some(h) = earthwork_hole(world, &holds, sid) else { continue };
            let floor = Floor::new(world, &holds, sid, &h);
            held_floor(&floor, &h, m, verge_c);
            // Across its ends, a meter at a time.
            for (l, r, out) in [(h[0], h[3], -floor.dir), (h[1], h[2], floor.dir)] {
                let n = l.distance(r).ceil().max(1.0) as usize;
                let rim = |k: usize| {
                    let p = l.lerp(r, k as f32 / n as f32);
                    let f = floor.height(p);
                    Rim::new(p, probe.height(p + out * 0.02), f, f, floor.low(p, (r - l).normalize_or_zero()))
                };
                for s in (0..n).filter_map(|k| land_edge(world, probe, sid, rim(k), rim(k + 1), out)) {
                    skirt(m, s, Vec3::new(out.x, 0.0, out.y));
                }
            }
            for sgn in [-1.0f32, 1.0] {
                let e = held_edge(world, &holds, probe, &floor, sgn);
                let out = {
                    let (a, b) = world.roads.segment_points(sid);
                    let d = (b - a).normalize_or_zero().perp() * sgn;
                    Vec3::new(d.x, 0.0, d.y)
                };
                for (c0, c1, q0, q1, h0, h1) in e.verge {
                    m.quad_facing([v(c0, h0), v(c1, h1), v(q1, h1), v(q0, h0)], Vec3::Y, verge_c);
                }
                for s in e.skirts {
                    skirt(m, s, out);
                }
                for run in &e.runs {
                    draw_run(m, run, wall, coping);
                }
            }
        }
    }
    for run in bench_wall_runs(world, &holds, probe, false) {
        draw_run(m, &run, wall, coping);
    }
}

/// [r27-junctionlook] A held way's wall run: each piece's face, coping
/// and back face, and an end face closing the wall where the run stops.
fn draw_run(m: &mut crate::mesh::MeshData, run: &[WallPiece], wall: [f32; 4], coping: [f32; 4]) {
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
