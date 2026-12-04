//! [r27-junctionlook] The complex junctions of a city (grade separations,
//! ramps, interchanges, rings meeting other ways) and the drawn defects
//! round them, for probes and tests: the ground drawn over a road's
//! surface, earthwork walls standing as loose blocks or stepping up and
//! down, and flat concrete aprons beside an underpass.

use glam::Vec2;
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
    /// Of them, those with the drawn ground more than 5 cm above.
    pub terrain_over_road: usize,
    /// Earthwork wall pieces drawn (`earthwork_wall_pieces`).
    pub wall_pieces: usize,
    /// Wall runs shorter than 8 m, standing alone.
    pub loose_wall_pieces: usize,
    /// Joints along a wall where its top jumps more than 0.5 m.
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
        let _ = k;
        let z = |s: SegmentId| {
            let seg = roads.segment(s);
            let t = if roads.segment(s).a.0 as usize == k { 0.05 } else { 0.95 };
            let _ = seg;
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
    let (n, over) = terrain_over_road_samples(w, areas);
    d.road_samples = n;
    d.terrain_over_road = over.len();
    let pieces = super::earthwork_wall_pieces(w);
    let probe = crate::lot_ground::TerrainProbe::new(w);
    for run in &pieces {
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
        let inside = run.iter().filter(|p| within((p.a + p.b) * 0.5)).count();
        d.wall_pieces += inside;
        let length: f32 = run.iter().map(|p| p.a.distance(p.b)).sum();
        if inside > 0 && length < 8.0 {
            d.loose_wall_pieces += 1;
        }
        for k in 1..run.len() {
            if within(run[k].a) && (run[k].top_a - run[k - 1].top_b).abs() > 0.5 && run[k].a.distance(run[k - 1].b) < 0.5 {
                d.wall_steps += 1;
            }
        }
    }
    // Where one run ends and another (the next way's, on the same side)
    // starts within a metre and a half: a step if their tops differ.
    let ends: Vec<(Vec2, f32, Vec2)> = pieces.iter().filter_map(|r| r.last().map(|p| (p.b, p.top_b, p.out))).collect();
    for r in &pieces {
        let Some(f) = r.first() else { continue };
        if !within(f.a) {
            continue;
        }
        if ends.iter().any(|(b, top, out)| b.distance(f.a) < 1.5 && out.dot(f.out) > 0.7 && (top - f.top_a).abs() > 0.5) {
            d.wall_steps += 1;
        }
    }
    d.apron_m2 = super::underpass_apron_area(w, &within);
    d
}

/// The road surface samples within `areas` (a 1 m grid over each way's
/// lanes and pavements, not in a tunnel, not where the ground mesh is cut
/// out) and those with the drawn ground more than 5 cm above the surface:
/// (way, point, how far above).
pub fn terrain_over_road_samples(w: &World, areas: &[(Vec2, f32)]) -> (usize, Vec<(SegmentId, Vec2, f32)>) {
    let within = |p: Vec2| areas.iter().any(|(c, r)| p.distance(*c) <= *r);
    let probe = crate::lot_ground::TerrainProbe::new(w);
    let holes = crate::holes::HoleSet::new(crate::holes::ground_holes(w));
    let roads = &w.roads;
    let (mut n_all, mut over) = (0usize, Vec::new());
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
        let dir = (b - a) / len;
        let side = dir.perp();
        let hw = if seg.is_street() && !seg.is_motorway() { seg.corridor_half_width() } else { seg.half_width() } - 0.1;
        let n = len.ceil() as usize;
        let m = (hw * 2.0).ceil().max(1.0) as usize;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let c = a.lerp(b, t);
            if !within(c) {
                continue;
            }
            let r = w.road_height(sid, t);
            for j in 0..=m {
                let p = c + side * (-hw + 2.0 * hw * j as f32 / m as f32);
                if holes.contains(p) {
                    continue;
                }
                n_all += 1;
                let h = probe.height(p);
                if h > r + 0.05 {
                    over.push((sid, p, h - r));
                }
            }
        }
    }
    (n_all, over)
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
    }
}
