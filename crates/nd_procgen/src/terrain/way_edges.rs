//! [way-edges] The edges of tracks and footpaths over the drawn ground.
//!
//! The simulated ground is graded to a way's height. The drawn one is coarser
//! (`lot_ground::TerrainProbe`: 8 m cells, pressed down so that none of it covers a
//! way): beside a track on a bank it lies up to 2 m lower. Streets have their
//! sidewalks and verges there; tracks and footpaths hung in the air. From their
//! edge ballast slopes down to the ground as it is drawn, or a verge of earth
//! goes out beside a path; where the ground lies deeper, a wall stands under it.

use super::*;
use crate::lot_ground::TerrainProbe;
use nd_sim::roads::{project_on_segment, NodeId, SegmentId};

/// How far out the ballast goes at most, as steep as it lies by itself, and how
/// far a path's verge (its lamps stand on it). A way keeps a meter free beside it.
const SHOULDER: f32 = 0.9;
const VERGE: f32 = 0.8;
/// How high the ballast is drawn over the track's height.
const BED: f32 = 0.04;
/// A path's verge lies this much under it, and is a bank of earth where it ends
/// no higher than this over the ground.
const VERGE_DOWN: f32 = 0.05;
const BANK: f32 = 1.0;
/// The ground reaches up to an edge no farther over it than this.
const CLOSE: f32 = 0.06;
/// How far a face goes on into the ground.
const FOOTING: f32 = 0.15;

/// All of them, in squares `side` meters wide.
pub(super) fn way_edges(world: &World, palette: &Palette, probe: &TerrainProbe, side: f32) -> Vec<Geometry> {
    if !world.relief {
        return Vec::new();
    }
    let mut squares: std::collections::BTreeMap<(i32, i32), Vec<SegmentId>> = std::collections::BTreeMap::new();
    for (sid, s) in world.roads.alive_segments() {
        if !s.is_street() && way_on_ground(world, s).is_some() && !probe.benched(sid) {
            let c = world.roads.node(s.a).pos / side;
            squares.entry((c.x.floor() as i32, c.y.floor() as i32)).or_default().push(sid);
        }
    }
    let squares: Vec<Vec<SegmentId>> = squares.into_values().collect();
    let shore = crate::holes::HoleSet::new(crate::water_edge::water_holes(probe));
    crate::par::par_map(&squares, 2, |ways| {
        let mut g = Geometry::default();
        ways.iter().for_each(|&sid| edges_of(world, palette, probe, &shore, sid, &mut g));
        g
    })
}

fn edges_of(world: &World, palette: &Palette, probe: &TerrainProbe, shore: &crate::holes::HoleSet, sid: SegmentId, g: &mut Geometry) {
    let (roads, s) = (&world.roads, world.roads.segment(sid));
    let (Some(reach), (a, b)) = (way_on_ground(world, s), roads.segment_points(sid)) else { return };
    let len = a.distance(b);
    if len < 0.05 {
        return;
    }
    let (d, track) = ((b - a) / len, s.is_rail());
    let (over, widest) = if track { (BED, SHOULDER) } else { (0.0, VERGE) };
    let top = if track { rgba(mul(palette.gravel, 0.85)) } else { rgba(mul(palette.ground, 0.9)) };
    let (bank, wall) = (rgba(mul(palette.ground, 0.7)), rgba(mul(palette.concrete(0), 0.92)));
    // To its right; at a joint with another piece of it, on the line between the two.
    let right = |n: NodeId, on: &dyn Fn(SegmentId) -> Vec2| {
        let mut next = roads.node(n).segments.iter().copied().filter(|&o| o != sid && roads.segment(o).alive && roads.segment(o).kind == s.kind);
        let m = match (next.next(), next.next()) {
            (Some(o), None) => (d + on(o)).normalize_or_zero(),
            _ => d,
        };
        if m.dot(d) > 0.5 { m.perp() / m.dot(d) } else { d.perp() }
    };
    let ends = [right(s.a, &|o| -roads.away_dir(o, s.a)), right(s.b, &|o| roads.away_dir(o, s.b))];
    // What else has a surface of its own on the ground there.
    let far = Vec2::splat(reach + 25.0);
    let others: Vec<(Vec2, Vec2, f32)> = roads
        .segments_in_box(a.min(b) - far, a.max(b) + far)
        .filter(|&o| o != sid)
        .filter_map(|o| way_on_ground(world, roads.segment(o)).map(|r| (roads.segment_points(o), r - 0.05)))
        .map(|((a, b), r)| (a, b, r))
        .collect();
    let free = |p: Vec2| others.iter().all(|&(a, b, r)| project_on_segment(p, a, b).1.distance(p) > r) && !world.ground.underpasses.iter().any(|u| u.in_cut(p));
    let ground = |p: Vec2| {
        let cut = probe.lot_floor_at(p, None).map(|z| z - 0.03).or_else(|| probe.way_floor_at(p));
        cut.unwrap_or_else(|| if shore.contains(p) { world.ground_height(p) } else { probe.height(p) })
    };
    let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    for side in [-1.0f32, 1.0] {
        let at = |t: f32, out: f32| a.lerp(b, t) + ends[0].lerp(ends[1], t) * side * (reach + out);
        let open = |t: f32| free(at(t, 0.02));
        // Where the ground bends, where another way begins or ends, and where a lot
        // does, whose floor is a step lower or higher.
        let floors = |t: f32| [0.02, widest].map(|out| probe.lot_floor_at(at(t, out), None).unwrap_or(f32::MAX));
        let alike = |t: f32, o: f32| open(t) == open(o) && floors(t).iter().zip(floors(o)).all(|(a, b)| (a - b).abs() < 0.2);
        let mut ts = probe.breaks(at(0.0, 0.0), at(1.0, 0.0));
        let n = (len / 1.5).ceil() as usize;
        for (t0, t1) in (0..n).map(|k| (k as f32 / n as f32, (k + 1) as f32 / n as f32)).filter(|&(t0, t1)| !alike(t0, t1)) {
            let (mut same, mut other) = (t0, t1);
            for _ in 0..8 {
                let mid = (same + other) * 0.5;
                *if alike(mid, t0) { &mut same } else { &mut other } = mid;
            }
            ts.extend([same, other]);
        }
        ts.sort_by(f32::total_cmp);
        ts.dedup_by(|x, y| (*x - *y).abs() < 1e-5);
        // At each: the edge, how far out the shoulder goes, how high it ends
        // and how high the ground is there.
        let stations: Vec<(f32, Vec3, Vec3, f32)> = ts
            .iter()
            .map(|&t| {
                let (p, z) = (at(t, 0.0), world.road_height(sid, t) + over);
                let gap = z - ground(at(t, 0.02));
                let mut out = if gap < CLOSE { 0.0 } else if track { (gap + FOOTING).min(widest) } else { widest };
                let q = at(t, out);
                if out > 0.0 && (!free(q) || probe.lot_floor_at(q, None).is_some()) {
                    out = 0.0;
                }
                let foot = z - if track { out } else { VERGE_DOWN.min(out) };
                (gap, v(p, z), v(at(t, out), foot), ground(at(t, out + 0.02)) - FOOTING)
            })
            .collect();
        for (w, t) in stations.windows(2).zip(ts.windows(2)) {
            let [(gap0, p0, q0, g0), (gap1, p1, q1, g1)] = [w[0], w[1]];
            if gap0.max(gap1) < CLOSE || !open((t[0] + t[1]) * 0.5) {
                continue;
            }
            let out = v(d.perp() * side, 0.0);
            if q0 != p0 || q1 != p1 {
                g.part(Surface::Dirt).quad_facing([p0, p1, q1, q0], out + Vec3::Y, top);
            }
            let deep = (q0.y - g0).max(q1.y - g1);
            if deep > FOOTING {
                let (surface, color) = if !track && deep < BANK { (Surface::Dirt, bank) } else { (Surface::Concrete, wall) };
                g.part(surface).quad_facing([Vec3::new(q0.x, g0.min(q0.y), q0.z), Vec3::new(q1.x, g1.min(q1.y), q1.z), q1, q0], out, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::KeepClear;
    use nd_sim::roads::RoadKind::{Path, Rail, Street};

    /// A town on hills with tracks and footpaths over them, a street across both.
    fn hills() -> World {
        let landscape = nd_sim::landscape::LandscapeParams { relief: 1.0, ..Default::default() };
        let mut w = World::new(nd_sim::WorldConfig { landscape, ..Default::default() });
        w.economy.treasury = 1.0e9;
        let wave = |y: f32| (0..16).map(|k| Vec2::new(k as f32 * 75.0 - 560.0, y + if k % 4 < 2 { 0.0 } else { 50.0 })).collect::<Vec<_>>();
        let ways = [(wave(300.0), Street, 1), (wave(255.0), Path, 0), (vec![Vec2::new(-560.0, 120.0), Vec2::new(540.0, 190.0)], Rail, 1), (vec![Vec2::new(40.0, 60.0), Vec2::new(-30.0, 420.0)], Street, 1)];
        for (points, kind, lanes) in ways {
            w.add_gesture(nd_sim::Gesture::Road { points, lanes_fwd: lanes, lanes_bwd: lanes, curved: false, kind, elevation: Vec::new(), car_only: None });
        }
        w.implement();
        w
    }

    /// Nobody can look through under a track or a footpath: wherever its edge
    /// is over the ground as it is drawn, there is a face between the two.
    #[test]
    fn no_track_or_footpath_hangs_in_the_air() {
        let w = hills();
        let probe = TerrainProbe::new(&w);
        let (mut looks, mut from) = (Vec::new(), Vec::new());
        let mut deepest = [0.0f32; 2];
        for (sid, s) in w.roads.alive_segments().filter(|(sid, s)| !s.is_street() && !probe.benched(*sid)) {
            let Some(reach) = way_on_ground(&w, s) else { continue };
            let (a, b) = w.roads.segment_points(sid);
            let n = (a.distance(b) / 1.7).ceil() as usize;
            for (t, side) in (0..n).flat_map(|k| [-1.0f32, 1.0].map(|side| ((k as f32 + 0.5) / n as f32, side))) {
                let out = (b - a).normalize_or_zero().perp() * side;
                let (edge, z) = (a.lerp(b, t) + out * (reach - 0.02), w.road_height(sid, t));
                let gap = z - probe.height(edge);
                let clear = w.roads.segments_near(edge, 14.0).into_iter().all(|o| {
                    let (p, q) = w.roads.segment_points(o);
                    o == sid || w.roads.segment(o).kind == s.kind || project_on_segment(edge, p, q).1.distance(edge) > w.roads.segment(o).corridor_half_width() + 3.0
                });
                let eye = edge + out * 2.6;
                let y = z - gap * 0.5;
                if gap < 0.2 || !clear || y < probe.height(eye) + 0.05 || probe.lot_floor_at(eye, None).is_some() || w.landscape.is_water(eye) {
                    continue;
                }
                deepest[s.is_rail() as usize] = deepest[s.is_rail() as usize].max(gap);
                looks.push((Vec3::new(eye.x, y, eye.y), Vec3::new(-out.x, 0.0, -out.y)));
                from.push((s.kind, edge, gap));
            }
        }
        assert!(looks.len() > 60 && deepest.iter().all(|d| *d > 0.5), "enough of them stand over the ground: {} places, up to {deepest:?} m", looks.len());
        let bad: Vec<_> = looks_meet(&w, &looks).iter().zip(&from).filter(|(met, _)| !met.iter().any(|m| m.1 < 2.7 && m.3)).map(|(met, at)| (at, met.first().cloned())).collect();
        assert!(bad.is_empty(), "{} of {} looks go through under the edge: {:?}", bad.len(), looks.len(), &bad[..bad.len().min(5)]);
    }

    /// And none of it lies on a street, or over the track and the path themselves.
    #[test]
    fn the_shoulders_of_a_track_keep_off_the_streets() {
        let w = hills();
        let edges = way_edges(&w, &Palette::default(), &TerrainProbe::new(&w), f32::INFINITY);
        let bands: Vec<KeepClear> = w.roads.alive_segments().filter_map(|(sid, s)| way_on_ground(&w, s).map(|r| (w.roads.segment_points(sid), r))).map(|((a, b), r)| KeepClear { a, b, r }).collect();
        let mut seen = 0;
        for (_, m) in edges.iter().flat_map(|g| g.iter()) {
            for t in m.indices.chunks_exact(3) {
                let c = t.iter().map(|&i| Vec3::from(m.positions[i as usize])).sum::<Vec3>() / 3.0;
                let p = Vec2::new(c.x, c.z);
                assert!(bands.iter().all(|k| project_on_segment(p, k.a, k.b).1.distance(p) > k.r - 0.12), "on a way at {p}");
                seen += 1;
            }
        }
        assert!(seen > 100, "{seen}");
    }
}
