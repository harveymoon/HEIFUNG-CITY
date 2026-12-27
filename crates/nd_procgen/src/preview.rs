//! Planned roads as they will be built: the same street generator the city
//! is drawn with (carriageway, lane lines, kerbs, pavements), at the heights
//! the road was planned at, with viaduct decks and pillars where it is
//! raised, tunnel bores where it is deep, and a pad at every junction it
//! will make. The renderer draws the result as a translucent hologram: the
//! Road tool's road while it is drawn, and every pending project's roads.

use crate::mesh::MeshData;
use crate::palette::Palette;
use crate::street::{generate_street, street_decks, StreetInput, StreetLayer};
use crate::surface::Geometry;
use glam::Vec2;
use nd_sim::landscape::height_between;
use nd_sim::roads::{RoadKind, RoadNetwork, TUNNEL_LEVEL, VIADUCT_LEVEL};
use nd_sim::traffic::LaneNetwork;
use nd_sim::World;

/// A planned road, generated.
#[derive(Default)]
pub struct RoadPreview {
    /// The road in world coordinates (heights included), one mesh, vertex
    /// colours tinted for a hologram.
    pub mesh: MeshData,
    /// Where it will meet other ways at grade (new junctions).
    pub junctions: Vec<Vec2>,
    /// Where it will pass over or under another way.
    pub flyovers: Vec<Vec2>,
    /// Height of the road at each point of the polyline it was made from.
    pub heights: Vec<f32>,
    /// [r44-ground] Its pieces at grade as shown: points along each, every
    /// [`HILL_STEP`] meters or so, with the height there (the road's, or
    /// over the hill it will be cut into).
    pub at_grade: Vec<Vec<(Vec2, f32)>>,
    /// From its center line to its outer edge, sidewalk and all (m).
    pub half: f32,
}

/// [r44-ground] A road shown on top of the hill it will be cut into has a
/// height every so many meters, this far over the ground.
const HILL_STEP: f32 = 4.0;
const OVER_HILL: f32 = 0.3;

/// Generate the hologram of a road along `points` (the built polyline: a
/// curve already sampled) with a level per point. `steep` lists the legs
/// (index of the first point) to tint as conflicts; `tint` and `warn` are
/// the hologram and conflict colours, `alpha` its opacity.
#[allow(clippy::too_many_arguments)]
pub fn road_preview(world: &World, points: &[Vec2], levels: &[f32], lanes_fwd: u8, lanes_bwd: u8, kind: RoadKind, palette: &Palette, steep: &[usize], tint: [f32; 3], warn: [f32; 3], alpha: f32) -> RoadPreview {
    road_preview_with(world, points, levels, lanes_fwd, lanes_bwd, kind, None, palette, steep, tint, warn, alpha, None)
}

/// [tools] `road_preview` with the columns where the pillar plan puts them
/// (`World::road_pillar_plan`) instead of evenly spaced, and its gaps (no
/// room for a column) tinted as conflicts.
#[allow(clippy::too_many_arguments)]
pub fn road_preview_with(world: &World, points: &[Vec2], levels: &[f32], lanes_fwd: u8, lanes_bwd: u8, kind: RoadKind, car_only: Option<bool>, palette: &Palette, steep: &[usize], tint: [f32; 3], warn: [f32; 3], alpha: f32, pillars: Option<&nd_sim::pillars::PillarPlan>) -> RoadPreview {
    if points.len() < 2 {
        return RoadPreview::default();
    }
    let (f, b) = lanes_or_two(kind, lanes_fwd, lanes_bwd);
    // Lay it into a copy of the network to see where it joins and crosses.
    let mut net = world.roads.clone();
    let made = net.add_polyline_use(points, levels, f, b, kind, car_only);
    road_preview_laid(world, &net, &[], &made, points, levels, lanes_fwd, lanes_bwd, kind, car_only, palette, steep, tint, warn, alpha, pillars)
}

/// A street drawn with no lanes is laid with one each way.
fn lanes_or_two(kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> (u8, u8) {
    match kind {
        RoadKind::Street if lanes_fwd == 0 && lanes_bwd == 0 => (1, 1),
        RoadKind::Street => (lanes_fwd, lanes_bwd),
        _ => (0, 0),
    }
}

/// [r30-roads] `road_preview_with` of a road laid already: `net` is the
/// city's network with it in (`World::lay_preview`, which the rules judged
/// too), `made` its pieces along `points`, `spans` its bridges over water
/// (it is drawn on their decks). No copy of the city's roads.
#[allow(clippy::too_many_arguments)]
pub fn road_preview_laid(world: &World, net: &RoadNetwork, spans: &[nd_sim::bridges::BridgeSpan], made: &[nd_sim::SegmentId], points: &[Vec2], levels: &[f32], lanes_fwd: u8, lanes_bwd: u8, kind: RoadKind, car_only: Option<bool>, palette: &Palette, steep: &[usize], tint: [f32; 3], warn: [f32; 3], alpha: f32, pillars: Option<&nd_sim::pillars::PillarPlan>) -> RoadPreview {
    let mut out = RoadPreview::default();
    if points.len() < 2 {
        return out;
    }
    let (lanes_fwd, lanes_bwd) = lanes_or_two(kind, lanes_fwd, lanes_bwd);
    // [r30-roads] `points` is the line as laid (`World::lay_preview`: ramp
    // ends eased, ends landed), so it is drawn as it comes.
    let level = |i: usize| levels.get(i).copied().unwrap_or(0.0);
    let made = made.to_vec();
    let class = nd_sim::roads::WaySpec::new(kind, lanes_fwd, lanes_bwd, car_only).laying().class();
    let separated = net.grade_crossings_near(&made);
    for &sid in &made {
        let s = net.segment(sid);
        for n in [s.a, s.b] {
            let alive = net.node(n).segments.iter().filter(|&&o| net.segment(o).alive).count();
            let pos = net.node(n).pos;
            if alive >= 3 && !out.junctions.iter().any(|j| j.distance(pos) < 1.0) {
                out.junctions.push(pos);
            }
        }
    }
    for c in &separated {
        if (made.contains(&c.upper.0) || made.contains(&c.lower.0)) && !out.flyovers.iter().any(|f| f.distance(c.at) < 1.0) {
            out.flyovers.push(c.at);
        }
    }
    // The road alone, as a network of its own pieces. ([r47-small] As they are: laid one by
    // one again, a piece of a tight curve snapped to its own start, and was missing.)
    let mut mini = net.alone(&made);
    // A slip road is one for what it joins: alone, a ramp onto a highway is
    // just a one-way street, and was drawn with kerbs and pavements, far
    // wider than it will be built.
    let ramps: Vec<(Vec2, Vec2)> = made.iter().filter(|&&sid| net.segment(sid).ramp).map(|&sid| net.segment_points(sid)).collect();
    for i in 0..mini.segments.len() {
        let (a, b) = mini.segment_points(nd_sim::SegmentId(i as u32));
        if ramps.iter().any(|&(p, q)| (p.distance(a) < 0.01 && q.distance(b) < 0.01) || (p.distance(b) < 0.01 && q.distance(a) < 0.01)) {
            mini.segments[i].ramp = true;
        }
    }
    // Heights: the ground plus the level; where it lands on a way at grade,
    // that way's height.
    let ground = |p: Vec2| world.ground_height(p).max(if world.landscape.is_flat() { f32::MIN } else { nd_sim::landscape::WATER_LEVEL });
    let mut z: Vec<f32> = Vec::with_capacity(mini.nodes.len());
    // Which of them stand on a way or a bridge that is there.
    let mut met: Vec<bool> = Vec::with_capacity(mini.nodes.len());
    let on_bridge = |p: Vec2| spans.iter().enumerate().find_map(|(i, b)| b.line.iter().position(|q| q.distance(p) < 0.5).map(|k| (i, b.at[k])));
    for n in &mini.nodes {
        if let Some((i, s)) = on_bridge(n.pos) {
            z.push(spans[i].profile(s));
            met.push(true);
            continue;
        }
        let on_road = world.roads.nearest_where(n.pos, |s| !s.is_rail()).filter(|(_, _, q)| q.distance(n.pos) < 1.0);
        let way = on_road.filter(|&(sid, t, _)| !nd_sim::roads::separated(world.roads.segment(sid).class(), world.roads.segment_level(sid, t), class, n.level));
        z.push(way.map_or(ground(n.pos) + n.level, |(sid, t, _)| world.road_height(sid, t)));
        met.push(way.is_some());
    }
    let ids: Vec<nd_sim::SegmentId> = mini.alive_segments().map(|(id, _)| id).collect();
    // [r42-bridges] Its bridges' crests between their nodes.
    let mut inner: Vec<Vec<(f32, f32)>> = vec![Vec::new(); mini.segments.len()];
    for &id in &ids {
        let (a, b) = mini.segment_points(id);
        let (Some((i, s0)), Some((j, s1))) = (on_bridge(a), on_bridge(b)) else { continue };
        if i == j && spans[i].layout.crest > 0.0 {
            let m = ((s1 - s0).abs() / 12.0).ceil().max(1.0) as usize;
            inner[id.0 as usize] = (1..m).map(|k| k as f32 / m as f32).map(|t| (t, spans[i].profile(s0 + (s1 - s0) * t))).collect();
        }
    }
    // [r45-raised] Where it leaves a highway or a street it lies on that one
    // first, as it will once it is built.
    let mut all: Vec<f32> = (0..net.nodes.len()).map(|k| world.road_z.get(k).copied().unwrap_or(0.0)).collect();
    let same: Vec<(usize, usize)> = net.nodes.iter().enumerate().filter_map(|(k, n)| Some((k, mini.nodes.iter().position(|m| m.pos.distance(n.pos) < 0.01)?))).collect();
    same.iter().for_each(|&(k, i)| all[k] = z[i]);
    let ends = world.settle_preview(net, &made, &mut all);
    same.iter().for_each(|&(k, i)| z[i] = all[k]);
    let mut settled: Vec<Vec<(f32, f32)>> = vec![Vec::new(); mini.segments.len()];
    for (sid, samples) in ends {
        let (a, b) = net.segment_points(sid);
        if let Some((id, _)) = mini.alive_segments().find(|&(id, _)| mini.segment_points(id).0.distance(a) < 0.01 && mini.segment_points(id).1.distance(b) < 0.01) {
            settled[id.0 as usize] = samples;
        }
    }
    for id in ids {
        let (a, b) = (mini.segment(id).a, mini.segment(id).b);
        let (la, lb) = (mini.node(a).level, mini.node(b).level);
        let s = &mut mini.segments[id.0 as usize];
        s.tunnel = la.max(lb) <= TUNNEL_LEVEL;
        s.viaduct = la.max(lb) >= VIADUCT_LEVEL;
        s.bridge = s.viaduct;
    }
    out.heights = points.iter().enumerate().map(|(i, &p)| mini.node_near(p, 0.5).map_or(ground(p) + level(i), |n| z[n.0 as usize])).collect();
    // [r44-ground] The hills it will be cut into still stand: there it is
    // shown on top of them, across its whole width, not hidden inside. Only
    // a bored tunnel leaves the hill as it is, and stays in it.
    let drawn = crate::drawn_ground::current(world);
    let hill = |p: Vec2| drawn.as_ref().map_or_else(|| world.ground_height(p), |d| d.height(world, p));
    out.half = nd_sim::roads::WaySpec::new(kind, lanes_fwd, lanes_bwd, car_only).widths().deck;
    let road = |id: nd_sim::SegmentId, z: &[f32], t: f32| {
        let s = mini.segment(id);
        height_between(z[s.a.0 as usize], &settled[id.0 as usize], z[s.b.0 as usize], t)
    };
    // Each piece, and how far the hill stands over it every half step.
    let legs: Vec<(nd_sim::SegmentId, [usize; 2], Vec<f32>)> = mini
        .alive_segments()
        .filter(|(id, s)| inner[id.0 as usize].is_empty() && !s.tunnel)
        .map(|(id, s)| {
            let ((a, b), ends) = (mini.segment_points(id), [s.a.0 as usize, s.b.0 as usize]);
            let across = (b - a).normalize_or_zero().perp() * out.half;
            let n = 2 * (a.distance(b) / HILL_STEP).ceil().max(1.0) as usize;
            let over = (0..=n).map(|k| k as f32 / n as f32).map(|t| {
                let (p, road) = (a.lerp(b, t), road(id, &z, t));
                [-1.0, -0.5, 0.0, 0.5, 1.0].iter().map(|k| hill(p + across * *k) - road).fold(0.0, f32::max)
            });
            (id, ends, over.collect())
        })
        .collect();
    // Clear of the ground a half step before and after as well.
    let lifted = |road: f32, over: &[f32]| {
        let over = over.iter().copied().fold(0.0, f32::max);
        road + over + over.min(OVER_HILL)
    };
    let mut top = z.clone();
    for (_, [na, nb], over) in &legs {
        for (n, over) in [(*na, &over[..2]), (*nb, &over[over.len() - 2..])] {
            if !met[n] {
                top[n] = top[n].max(lifted(z[n], over));
            }
        }
    }
    for (id, [na, nb], over) in legs {
        let ((a, b), n) = (mini.segment_points(id), over.len() / 2);
        // (Where, the road's height there, the height shown.)
        let line: Vec<(Vec2, f32, f32)> = (0..=n)
            .map(|k| {
                let t = k as f32 / n as f32;
                let (p, road) = (a.lerp(b, t), road(id, &z, t));
                (p, road, if k == 0 { top[na] } else if k == n { top[nb] } else { lifted(road, &over[2 * k - 1..2 * k + 2]) })
            })
            .collect();
        // Points between the ends only where the hill makes it bend, or the
        // way it leaves.
        let over = |k: usize| line[k].2 > line[k].1 + 0.02;
        let bends = !settled[id.0 as usize].is_empty();
        inner[id.0 as usize] = (1..n).filter(|&k| bends || over(k - 1) || over(k) || over(k + 1)).map(|k| (k as f32 / n as f32, line[k].2)).collect();
        if [na, nb].iter().all(|&n| mini.nodes[n].level.abs() <= 0.05) {
            out.at_grade.push(line.iter().map(|l| (l.0, l.2)).collect());
        }
    }
    let z = top;
    let mut lanes = LaneNetwork::default();
    lanes.rebuild(&mini);
    let streets = StreetInput { roads: &mini, net: &lanes, land_value: &world.land_value, palette, seed: 1, heights: &z, inner: &inner, layer: StreetLayer::All, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &[], floors: None };
    let mut geo = generate_street(&streets);
    // Decks and columns under the raised parts.
    geo.append(&street_decks(&streets));
    let [concrete, steel] = crate::terrain::deck_colors(palette);
    for (sid, s) in mini.alive_segments().filter(|(_, s)| s.viaduct) {
        let ((a, b), hw) = (mini.segment_points(sid), s.widths().deck);
        let ([za, zb], between) = ([s.a, s.b].map(|n| z[n.0 as usize]), &inner[sid.0 as usize]);
        if s.kind == RoadKind::Path {
            let (line, heights): (Vec<Vec2>, Vec<f32>) = [(0.0, za)].iter().chain(between).chain(&[(1.0, zb)]).map(|&(t, z)| (a.lerp(b, t), z)).unzip();
            crate::terrain::deck_run(&mut geo, &line, &heights, false, hw, &crate::terrain::VIADUCT_DECK, &crate::terrain::unbroken, concrete, steel);
        }
        if pillars.is_none() {
            crate::terrain::span_columns(a, b, &|t| height_between(za, between, zb, t), hw, &ground).for_each(|c| c.draw(&mut geo, c.arms(), false, concrete));
        }
    }
    // [tools] The planned columns, at the deck's height over each.
    if let Some(plan) = pillars {
        for p in &plan.pillars {
            let deck = mini
                .alive_segments()
                .filter(|(_, s)| s.viaduct)
                .map(|(sid, s)| {
                    let (a, b) = mini.segment_points(sid);
                    let (t, q) = nd_sim::roads::project_on_segment(p.at, a, b);
                    (height_between(z[s.a.0 as usize], &inner[sid.0 as usize], z[s.b.0 as usize], t), q.distance(p.at))
                })
                .min_by(|x, y| x.1.total_cmp(&y.1));
            let top = deck.map_or(ground(p.at) + p.level, |d| d.0) - 1.2;
            let c = crate::terrain::Column { at: p.at, dir: p.dir, top, foot: ground(p.at), hw: p.half_width };
            c.draw(&mut geo, c.arms(), true, concrete);
        }
    }
    let gaps: Vec<(Vec2, Vec2)> = pillars.map(|p| p.gaps.iter().map(|g| (g.a, g.b)).collect()).unwrap_or_default();
    // Columns that buy out a building stand out in orange.
    let spots: Vec<Vec2> = pillars
        .map(|plan| plan.pillars.iter().filter(|p| plan.buyouts.iter().any(|(lot, _)| world.lots.get(*lot).is_some_and(|l| l.contains(p.at) || nd_sim::geom::distance_to_outline(p.at, &l.polygon) < nd_sim::pillars::PILLAR_RADIUS))).map(|p| p.at).collect())
        .unwrap_or_default();
    // Pads where it will make junctions.
    let mut pads = MeshData::default();
    for &j in &out.junctions {
        let h = mini.node_near(j, 1.0).map_or(ground(j), |n| z[n.0 as usize]);
        let r = 6.0 + lanes_fwd.max(lanes_bwd) as f32 * 1.5;
        let poly: Vec<Vec2> = (0..20).map(|k| j + Vec2::from_angle(k as f32 / 20.0 * std::f32::consts::TAU) * r).collect();
        pads.ground_polygon(&poly, h + 0.3, [1.0, 1.0, 1.0, 1.0]);
    }
    out.mesh = tint_hologram(&geo, &pads, points, steep, &gaps, &spots, tint, warn, alpha);
    out
}

/// [r42-bridges] The hologram of a planned way's bridges over water, each
/// as the kind picked (plain girders while none is): `spans` in the
/// network `net` they were laid in (`World::find_spans`).
pub fn bridge_preview(world: &World, net: &RoadNetwork, spans: &[nd_sim::bridges::BridgeSpan], palette: &Palette, tint: [f32; 3], alpha: f32) -> MeshData {
    let mut geo = Geometry::default();
    for b in spans {
        for g in crate::bridges::bridge(world, b, net, &|s| b.profile(s), palette) {
            // (The posts and plates of the close bands are too fine for it.)
            for (s, m) in g.iter() {
                geo.part(s).append(m);
            }
        }
    }
    tint_hologram(&geo, &MeshData::default(), &[], &[], &[], &[], tint, tint, alpha)
}

/// One translucent mesh from the generated road: markings and lights
/// bright, surfaces dim, everything near a steep leg or a stretch with no
/// room for a column (`gaps`) in the warning colour.
#[allow(clippy::too_many_arguments)]
fn tint_hologram(geo: &Geometry, pads: &MeshData, points: &[Vec2], steep: &[usize], gaps: &[(Vec2, Vec2)], spots: &[Vec2], tint: [f32; 3], warn: [f32; 3], alpha: f32) -> MeshData {
    const BUYOUT: [f32; 3] = [1.7, 0.75, 0.1];
    let mut out = MeshData::default();
    let near_steep = |p: Vec2| {
        steep.iter().any(|&i| {
            let (Some(&a), Some(&b)) = (points.get(i), points.get(i + 1)) else { return false };
            nd_sim::roads::project_on_segment(p, a, b).1.distance(p) < 14.0
        }) || gaps.iter().any(|&(a, b)| nd_sim::roads::project_on_segment(p, a, b).1.distance(p) < 12.0)
    };
    let mut add = |m: &MeshData, bright: f32, a: f32| {
        let base = out.positions.len();
        out.append(m);
        for k in base..out.positions.len() {
            let p = out.positions[k];
            let q = Vec2::new(p[0], p[2]);
            let c = if near_steep(q) {
                warn
            } else if p[1] > 0.2 && spots.iter().any(|s| s.distance(q) < 3.2) {
                BUYOUT
            } else {
                tint
            };
            let lum = { let s = m.colors.get(k - base).copied().unwrap_or([1.0; 4]); (s[0] + s[1] + s[2]) / 3.0 };
            let f = bright * (0.55 + lum * 0.6);
            out.colors[k] = [c[0] * f, c[1] * f, c[2] * f, a];
        }
    };
    for (s, m) in geo.iter() {
        let glow = s.is_mark();
        add(m, if glow { 1.6 } else { 0.7 }, if glow { (alpha * 1.6).min(0.95) } else { alpha });
    }
    add(pads, 1.4, (alpha * 0.9).min(0.9));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use nd_sim::{Gesture, WorldConfig};

    fn world() -> World {
        let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams::flat(), ..WorldConfig::default() });
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w
    }

    #[test]
    fn the_preview_is_finite_and_stands_where_the_road_will() {
        let pal = Palette::default();
        let pts = [Vec2::new(60.0, -300.0), Vec2::new(60.0, -150.0), Vec2::new(60.0, 150.0), Vec2::new(60.0, 300.0)];
        let levels = [0.0, 8.0, 8.0, 0.0];
        let mut w = world();
        let pv = road_preview(&w, &pts, &levels, 1, 1, RoadKind::Street, &pal, &[], [0.3, 0.6, 1.0], [1.0, 0.2, 0.2], 0.5);
        assert!(pv.mesh.positions.len() > 100);
        assert_eq!(pv.mesh.positions.len(), pv.mesh.colors.len());
        assert!(pv.mesh.positions.iter().all(|p| p.iter().all(|v| v.is_finite())));
        assert!(pv.mesh.indices.iter().all(|&i| (i as usize) < pv.mesh.positions.len()));
        assert!(pv.junctions.is_empty(), "it passes over");
        assert_eq!(pv.flyovers.len(), 1);
        // Something stands up at deck height over the crossing.
        assert!(pv.mesh.positions.iter().any(|p| (p[0] - 60.0).abs() < 4.0 && p[2].abs() < 4.0 && p[1] > 7.5));
        // Built, the road stands where the preview drew it.
        w.add_gesture(Gesture::Road { points: pts.to_vec(), lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: levels.to_vec(), car_only: None });
        w.implement();
        for (i, p) in pts.iter().enumerate() {
            let n = w.roads.node_near(*p, 0.5).unwrap();
            assert!((w.road_z[n.0 as usize] - pv.heights[i]).abs() < 0.5, "point {i}: built {} previewed {}", w.road_z[n.0 as usize], pv.heights[i]);
        }
        // At grade it makes a junction, and the pad shows it.
        let pv = road_preview(&w, &[Vec2::new(-60.0, -100.0), Vec2::new(-60.0, 100.0)], &[], 1, 1, RoadKind::Street, &pal, &[0], [0.3, 0.6, 1.0], [1.0, 0.2, 0.2], 0.5);
        assert_eq!(pv.junctions.len(), 1);
        assert!(pv.mesh.colors.iter().any(|c| c[0] > c[2]), "the steep leg is tinted");
    }

    /// [r45-raised] An exit from a highway on a deck and a footpath up to
    /// another are shown as they will be built: on the lanes they leave until
    /// they are clear of them. (Both hung straight from the middle of the road
    /// to their next point, up to 5 m off.)
    #[test]
    fn a_ways_ends_are_shown_as_they_are_built() {
        let mut w = world();
        let build = |w: &mut World, points: &[Vec2], lanes: u8, kind: RoadKind, levels: &[f32]| {
            w.project = None;
            w.add_gesture(Gesture::Road { points: points.to_vec(), lanes_fwd: lanes, lanes_bwd: 0, curved: false, kind, elevation: levels.to_vec(), car_only: None });
            w.implement();
        };
        build(&mut w, &[Vec2::new(-600.0, -200.0), Vec2::new(600.0, -200.0)], 3, RoadKind::Street, &[8.0; 2]);
        let exit = vec![Vec2::new(0.0, -200.0), Vec2::new(40.0, -211.0), Vec2::new(160.0, -260.0)];
        let stairs = vec![Vec2::new(-100.0, 0.0), Vec2::new(-100.0, 30.0), Vec2::new(-100.0, 80.0)];
        for (points, lanes, kind, levels) in [(exit, 1, RoadKind::Street, [8.0, 6.0, 0.0]), (stairs, 0, RoadKind::Path, [0.0, 6.0, 6.0])] {
            let pv = road_preview(&w, &points, &levels, lanes, 0, kind, &Palette::default(), &[], [0.3, 0.6, 1.0], [1.0, 0.2, 0.2], 0.5);
            let mut tops = crate::terrain::StreetTops::default();
            tops.add(&pv.mesh, 0.2);
            build(&mut w, &points, lanes, kind, &levels);
            let (mut looked, mut off) = (0, Vec::new());
            for (sid, _) in w.roads.alive_segments().filter(|(sid, s)| s.kind == kind && (s.kind == RoadKind::Path || s.ramp) && w.roads.segment_points(*sid).0.x > -200.0) {
                let (a, b) = w.roads.segment_points(sid);
                for k in 0..a.distance(b) as usize {
                    let t = k as f32 / a.distance(b);
                    let (p, z) = (a.lerp(b, t), w.road_height(sid, t));
                    looked += 1;
                    if !tops.over(p).any(|top| (top - z).abs() < 0.25) {
                        off.push((p, z, tops.over(p).collect::<Vec<_>>()));
                    }
                }
            }
            assert!(looked > 70, "{looked}");
            assert!(off.is_empty(), "{kind:?}: {} of {looked} meters shown at another height (where, how high it is built, what is shown): {:?}", off.len(), &off[..off.len().min(5)]);
        }
    }

    /// [r47-small] All of a curve is shown, also where it crosses a street or a track:
    /// pieces shorter than the snap radius were missing from it.
    #[test]
    fn a_curve_is_shown_without_a_gap() {
        let w = world();
        for (across, kind) in [(0.0, RoadKind::Street), (0.0, RoadKind::Path), (nd_sim::rail::TRUNK_Y, RoadKind::Street)] {
            for back in [0.0f32, 1.4, 2.2, 3.1] {
                let mut pts = vec![Vec2::new(-60.0, across + 38.0), Vec2::new(-60.0, across + back)];
                (0..8).for_each(|k| pts.push(pts[pts.len() - 1] + Vec2::from_angle((-90.0 + 12.0 * k as f32).to_radians()) * 4.2));
                let lanes = (kind == RoadKind::Street) as u8;
                let pv = road_preview(&w, &pts, &[], lanes, lanes, kind, &Palette::default(), &[], [0.3, 0.6, 1.0], [1.0, 0.2, 0.2], 0.5);
                let mut tops = crate::terrain::StreetTops::default();
                tops.add(&pv.mesh, 0.2);
                let len = nd_sim::geom::path_length(&pts);
                let gaps: Vec<Vec2> = (2..len as usize - 1).map(|s| nd_sim::geom::point_along(&pts, s as f32).0).filter(|&p| tops.over(p).next().is_none()).collect();
                assert!(gaps.is_empty(), "{kind:?} across y {across}, {back} m on: nothing shown at {gaps:?}");
            }
        }
    }

    /// [r44-ground] A road is shown over the hills it will be cut into, not
    /// inside them, and says where the road itself will lie; a tunnel stays
    /// in the hill. Raised, it stands on columns, not on the ground.
    #[test]
    fn a_road_through_a_hill_is_shown_on_top_of_it() {
        let w = World::new(WorldConfig { landscape: nd_sim::LandscapeParams { relief: 1.0, ..nd_sim::LandscapeParams::preset(nd_sim::LandscapePreset::RiverValley, 11) }, ..WorldConfig::default() });
        let drawn = crate::drawn_ground::TestGround::of(&w);
        let pts = [Vec2::new(1180.0, 1130.0), Vec2::new(1260.0, 1200.0), Vec2::new(1330.0, 1290.0)];
        let show = |level: f32| road_preview(&w, &pts, &[level; 3], 1, 1, RoadKind::Street, &Palette::default(), &[], [0.3, 0.6, 1.0], [1.0, 0.2, 0.2], 0.5);
        let pv = show(0.0);
        let ground = |p: [f32; 3]| crate::drawn_ground::height(&w, Vec2::new(p[0], p[2]));
        // Corners and middles of its triangles, and the share in the hill.
        let spots = |pv: &RoadPreview| -> Vec<Vec3> {
            let at = |i: u32| Vec3::from(pv.mesh.positions[i as usize]);
            pv.mesh.indices.chunks_exact(3).flat_map(|t| [at(t[0]), (at(t[0]) + at(t[1]) + at(t[2])) / 3.0]).collect()
        };
        let hidden = |pv: &RoadPreview, deep: f32| spots(pv).iter().filter(|p| p.y < ground(p.to_array()) - deep).count();
        // (Where the hill comes up to a raised road, it covers the deck under
        // the asphalt, not the asphalt.)
        assert_eq!([hidden(&pv, 0.0), hidden(&show(-3.0), 0.0), hidden(&show(6.0), 0.2)], [0; 3], "places in the hill, at grade, in a cut, raised");
        assert!(spots(&pv).len() > 5000);
        let tunnel = show(-9.0);
        let lowest = |y: &mut dyn Iterator<Item = f32>| y.fold(f32::MAX, f32::min);
        assert!(lowest(&mut spots(&tunnel).iter().map(|p| p.y)) < lowest(&mut tunnel.heights.iter().copied()) + 1.0, "a tunnel on the hill");
        let off = |p: &Vec3| pts.windows(2).map(|l| nd_sim::roads::project_on_segment(Vec2::new(p.x, p.z), l[0], l[1]).1.distance(Vec2::new(p.x, p.z))).fold(f32::MAX, f32::min);
        let widest = spots(&pv).iter().map(off).fold(0.0, f32::max);
        assert!((pv.half..pv.half + 1.0).contains(&widest), "{widest} m wide, its edges at {}", pv.half);
        let deepest = pts.windows(2).zip(pv.heights.windows(2)).flat_map(|(p, z)| (0..=20).map(move |k| (p[0].lerp(p[1], k as f32 / 20.0), z[0] + (z[1] - z[0]) * k as f32 / 20.0))).map(|(p, z)| ground([p.x, 0.0, p.y]) - z).fold(0.0, f32::max);
        assert!(deepest > 2.0, "no hill in the way: {deepest}");
        for (p, h) in pts.iter().zip(&pv.heights) {
            assert!((h - w.ground_height(*p)).abs() < 0.01, "the road's own height");
        }
        assert_eq!(pv.at_grade.len(), 2);
        assert!(show(6.0).at_grade.is_empty());
        drop(drawn);
    }

    /// Timings for the review (§4.1): a hologram on a generated city, and
    /// the part spent laying it into the network.
    /// `cargo test --profile fast -p nd_procgen preview_timing -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn preview_timing() {
        use std::time::Instant;
        let pal = Palette::default();
        let (w, _, _) = crate::citygen::generate_world(crate::citygen::CityPreset::CoastalRiver, 1);
        let c = w.lots.values().map(|l| l.center).fold(Vec2::ZERO, |a, p| a + p) / w.lots.len().max(1) as f32;
        let pts = [c + Vec2::new(-200.0, -30.0), c + Vec2::new(0.0, 20.0), c + Vec2::new(200.0, 30.0)];
        let levels = [0.0, 0.0, 0.0];
        let runs = 60;
        let t0 = Instant::now();
        for _ in 0..runs {
            std::hint::black_box(road_preview(&w, &pts, &levels, 1, 1, RoadKind::Street, &pal, &[], [0.3, 0.6, 1.0], [1.0, 0.2, 0.2], 0.5));
        }
        let t1 = Instant::now();
        for _ in 0..runs {
            let mut net = w.roads.clone();
            let made = net.add_polyline_levels(&pts, &levels, 1, 1, RoadKind::Street);
            std::hint::black_box((made, net.grade_crossings()));
        }
        let t2 = Instant::now();
        for _ in 0..runs {
            std::hint::black_box(w.roads.clone());
        }
        let t3 = Instant::now();
        for _ in 0..runs {
            let mut net = w.roads.clone();
            let made = net.add_polyline_levels(&pts, &levels, 1, 1, RoadKind::Street);
            std::hint::black_box(net.grade_crossings_near(&made));
        }
        let t4 = Instant::now();
        let ms = |a: Instant, b: Instant| (b - a).as_secs_f64() * 1e3 / runs as f64;
        eprintln!("preview {:.2} ms per move; clone+lay+grade_crossings {:.2} ms, clone+lay+grade_crossings_near {:.2} ms, clone alone {:.2} ms ({} segments)", ms(t0, t1), ms(t1, t2), ms(t3, t4), ms(t2, t3), w.roads.segments.len());
    }

    /// The local scan finds the road's crossings exactly as the whole
    /// network's does.
    #[test]
    fn crossings_near_the_road_match_the_whole_scan() {
        let (w, _, _) = crate::citygen::generate_world(crate::citygen::CityPreset::OldTown, 2);
        let c = w.lots.values().map(|l| l.center).fold(Vec2::ZERO, |a, p| a + p) / w.lots.len().max(1) as f32;
        for (k, levels) in [[0.0f32, 0.0, 0.0], [0.0, 9.0, 0.0], [0.0, -9.0, 0.0]].iter().enumerate() {
            for d in 0..6 {
                let a = Vec2::from_angle(d as f32 * 0.55 + k as f32);
                let pts = [c - a * 260.0, c + a.perp() * 15.0, c + a * 260.0];
                let mut net = w.roads.clone();
                let made = net.add_polyline_levels(&pts, levels, 1, 1, RoadKind::Street);
                let pick = |v: Vec<nd_sim::roads::Crossing>| -> Vec<(u32, u32, u32, u32, u32, u32)> {
                    v.into_iter().filter(|c| made.contains(&c.upper.0) || made.contains(&c.lower.0)).map(|c| (c.at.x.to_bits(), c.at.y.to_bits(), c.upper.0 .0, c.upper.1.to_bits(), c.lower.0 .0, c.lower.1.to_bits())).collect()
                };
                assert_eq!(pick(net.grade_crossings_near(&made)), pick(net.grade_crossings()), "levels {levels:?} direction {d}");
            }
        }
    }
}
