//! Railway track, level crossings and footpaths: the runs that are not streets.

use super::*;

/// Single track: ballast, sleepers, two rails, drawn by the same hand as a
/// freight yard's sidings. [r41-rail] A double-track line: two tracks
/// `TRACK_SPACING` apart on one bed, and at each switch where a branch
/// leaves it the crossover from the far track (`switch_crossover`); a
/// single track starting at such a switch runs in from the near track.
pub(super) fn railway(g: &mut Geometry, pal: &Palette, roads: &RoadNetwork, run: &Run, points: &[Vec2]) {
    // Stopped at a level crossing's edge, where `level_crossing` lays the
    // rails into the road: the ballast, sleepers and rails used to run on
    // over the asphalt and the kerbs, standing 0.3 m proud of the road.
    // [pt-visual] The same where only a footpath crosses: the track stops at
    // the path's edges and `path_rail_crossing` lays the rails over it.
    // [rail-ends] Square where all of it is clear of the street, and from
    // there on to the back of the sidewalks, which may lie across it at a slant.
    let (seg, tracks) = (roads.segment(run.first), track_offsets(roads, run.first));
    let half = seg.half_width();
    let ends = [(run.start_node, true), (run.end_node, false)].map(|(node, start)| TrackEnd::at_street(roads, node, points, start, half));
    let [t0, t1] = ends.each_ref().map(|e| e.as_ref().map_or(0.0, |e| e.square));
    let bed = if seg.tracks() == 2 { half * 2.0 } else { RAIL_HALF_WIDTH * 2.0 };
    let len = path_length(points);
    if t0 + t1 > 0.0 && len - t0 - t1 < 1.0 {
        // (Two streets so near each other that no part of it is square.)
        let from = |v: f32| ends[0].as_ref().map_or(0.0, |e| e.clear(v));
        let to = |v: f32| len - ends[1].as_ref().map_or(0.0, |e| e.clear(-v));
        crate::buildings::parts::railway_slanted(g, pal, &|s, v| beside(points, s, v), bed, &tracks, &from, &to);
        return;
    }
    for e in ends.iter().flatten() {
        crate::buildings::parts::railway_slanted(g, pal, &|s, v| beside(&e.line, s, v), bed, &tracks, &|v| e.clear(v), &|_| e.square);
    }
    let pts = if t0 == 0.0 && t1 == 0.0 { points.to_vec() } else { trim(points, t0, t1) };
    if tracks.len() == 2 {
        crate::buildings::parts::railway_double_track_bent(g, pal, &pts, bed, nd_sim::roads::TRACK_SPACING, &roads.rail_bends);
        return;
    }
    let mut pts = pts;
    let k = run.points.len();
    if k >= 2 && t0 == 0.0 {
        pts = nd_sim::rail::onto_near_track(roads, run.start_node, &pts, run.points[0].distance(run.points[1]));
    }
    if k >= 2 && t1 == 0.0 {
        pts.reverse();
        pts = nd_sim::rail::onto_near_track(roads, run.end_node, &pts, run.points[k - 1].distance(run.points[k - 2]));
        pts.reverse();
    }
    railway_track(g, pal, &pts, bed);
}

/// The place `s` meters along `line` and `v` to its right, turning with it
/// little by little.
fn beside(line: &[Vec2], s: f32, v: f32) -> Vec2 {
    let d = point_along(line, s + 1.0).0 - point_along(line, s - 1.0).0;
    point_along(line, s).0 + d.normalize_or_zero().perp() * v
}

/// [rail-ends] The end of a track in the middle of the streets that cross it.
/// (All of it was cut square, where its bed cleared the sidewalks: at a slant
/// up to 15 m of grass lay between the rails and the road.)
struct TrackEnd {
    /// The track from the crossing on.
    line: Vec<Vec2>,
    /// The pieces of the streets there, and how far from their middle the back
    /// of their sidewalks is.
    streets: Vec<(Vec2, Vec2, f32)>,
    /// How far along it at most a street is looked for.
    most: f32,
    /// From here on the whole width of the bed is clear of them.
    square: f32,
}

impl TrackEnd {
    /// The end at `node` (the start or the end) of a track along `points` whose
    /// bed is `half` wide on either side; `None` where no street meets it.
    fn at_street(roads: &RoadNetwork, node: NodeId, points: &[Vec2], start: bool, half: f32) -> Option<TrackEnd> {
        if roads.street_degree(node) == 0 || points.len() < 2 {
            return None;
        }
        let line: Vec<Vec2> = if start { points.to_vec() } else { points.iter().rev().copied().collect() };
        let mut streets = Vec::new();
        for first in roads.streets_at(node) {
            // (A curve is laid in short pieces: on over the joints.)
            let (mut n, mut s, mut gone) = (node, first, 0.0);
            loop {
                let (seg, (a, b)) = (roads.segment(s), roads.segment_points(s));
                streets.push((a, b, seg.half_width() + SIDEWALK));
                (n, gone) = (if seg.a == n { seg.b } else { seg.a }, gone + a.distance(b));
                let mut on = roads.streets_at(n).filter(|&o| o != s);
                match (on.next(), on.next()) {
                    (Some(o), None) if gone < 40.0 => s = o,
                    _ => break,
                }
            }
        }
        let widest = streets.iter().fold(0.0f32, |w, s| w.max(s.2));
        let mut end = TrackEnd { most: ((widest + half) / 0.35).min(path_length(&line)), line, streets, square: 0.0 };
        end.square = (-4..=4).map(|k| end.clear(half * k as f32 / 4.0)).fold(0.0, f32::max);
        Some(end)
    }

    /// How far along the track what lies `v` to the right of its middle comes
    /// out of the sidewalks.
    fn clear(&self, v: f32) -> f32 {
        let mut s = 0.0;
        while s < self.most {
            let p = beside(&self.line, s, v);
            let inside = self.streets.iter().map(|&(a, b, w)| w - nd_sim::roads::project_on_segment(p, a, b).1.distance(p)).fold(f32::MIN, f32::max);
            if inside < 0.02 {
                return s;
            }
            s += inside.max(0.05);
        }
        self.most
    }
}

/// How far to either side of its middle a train needs its way free of street
/// furniture, a street tree's crown counted in (a trunk stays 1.2 m clear of it).
const TRAIN_CLEAR: f32 = 1.6 + super::draw::STREET_CROWN_MAX - 1.2;

/// [rail-ends] The way of the trains that cross the streets at `node`, out to
/// the back of their sidewalks. (Street trees stood on the rails.)
pub(super) fn trains_way(roads: &RoadNetwork, node: NodeId) -> impl Iterator<Item = KeepClear> + '_ {
    let back = roads.streets_at(node).map(|s| roads.segment(s).half_width() + SIDEWALK).fold(0.0, f32::max);
    roads.node(node).segments.iter().copied().filter(move |&s| back > 0.0 && roads.segment(s).alive && roads.segment(s).is_rail()).map(move |rail| {
        let (at, d) = (roads.node(node).pos, roads.away_dir(rail, node));
        let sin = roads.streets_at(node).map(|s| d.perp_dot(roads.away_dir(s, node)).abs()).fold(1.0, f32::min).max(0.35);
        let r = track_offsets(roads, rail).into_iter().fold(0.0, f32::max) + TRAIN_CLEAR;
        KeepClear { a: at, b: at + d * (back / sin + r), r }
    })
}

/// [r41-rail] At a switch where a single-track branch leaves a double
/// line: the crossover from the far track to the near one, on the line's
/// bed (`nd_sim::rail::double_switch`, where trains cross).
pub(super) fn switch_crossover(g: &mut Geometry, pal: &Palette, roads: &RoadNetwork, node: NodeId) {
    if let Some(([far, near], _)) = nd_sim::rail::double_switch(roads, node) {
        crate::buildings::parts::railway_rails(g, pal, &[far, near]);
    }
}

/// [r41-rail] The track centers across a level crossing: one, or both of
/// a double line's.
fn track_offsets(roads: &RoadNetwork, rail: SegmentId) -> Vec<f32> {
    if roads.segment(rail).tracks() == 2 {
        let h = nd_sim::roads::TRACK_SPACING * 0.5;
        vec![-h, h]
    } else {
        vec![0.0]
    }
}

/// How far along a footpath from its end at `node` it stays back for the
/// streets crossing there: out to their curb lines, measured along it
/// (further at a slant). Zero where no street meets it.
fn crossing_reach(roads: &RoadNetwork, node: NodeId, points: &[Vec2], start: bool, half: f32) -> f32 {
    if roads.street_degree(node) == 0 || points.len() < 2 {
        return 0.0;
    }
    let n = points.len();
    let d = if start { points[1] - points[0] } else { points[n - 2] - points[n - 1] }.normalize_or_zero();
    roads
        .node(node)
        .segments
        .iter()
        .filter(|&&s| roads.segment(s).alive && roads.segment(s).is_street())
        .map(|&s| {
            let sg = roads.segment(s);
            // The street's way out of the node.
            let along = roads.away_dir(s, node);
            let sin = d.perp_dot(along).abs();
            // [pt-walk] F43: a path runs out to the street's kerb line, not
            // the back of its pavement: the pavement (drawn higher) covers
            // it where there is one, and where the junction's rounded
            // corner has none it runs on to the kerb instead of stopping
            // in the dirt metres short. A street behind the path (one that
            // ends where the path carries on) is left at its kerb across
            // the path's way.
            let hw = sg.half_width();
            if d.dot(along) <= 0.0 {
                return hw * sin + half * (1.0 - sin);
            }
            (hw + 0.3 + half * d.dot(along).abs()) / sin.max(0.35)
        })
        .fold(0.0, f32::max)
}

/// [pt-visual] Where a footpath crosses the track with no street: a dark
/// rubber crossing panel at the rails' height over the ballast and the
/// sleepers, the rails flush in it, ramps down to the path either side and
/// yellow tactile strips; the path's paving used to run flat across the
/// ballast between the sleepers. The gates and lamps are the app's
/// (`crate::crossing`). [r47-small] Each arm of the path has its own half, from
/// the middle of the track out, and its ramp and strip lie on that arm's own
/// ground (`ground(arm, p)`: its height over the crossing's): a path that turns
/// on the track had two panels across it, and beside a bank they hung in the air.
pub(super) fn path_rail_crossing(g: &mut Geometry, pal: &Palette, roads: &RoadNetwork, at: Vec2, paths: &[SegmentId], rails: &[SegmentId], ground: impl Fn(SegmentId, Vec2) -> f32) {
    let Some(&rail) = rails.first() else { return };
    let (ra, rb) = roads.segment_points(rail);
    let rd = (ra - rb).normalize_or_zero();
    let rn = Vec2::new(-rd.y, rd.x);
    for &path in paths {
        let (pa, pb) = roads.segment_points(path);
        // (Away from the track.)
        let pd = if pa.distance_squared(at) < pb.distance_squared(at) { pb - pa } else { pa - pb }.normalize_or_zero();
        let p_right = Vec2::new(-pd.y, pd.x);
        let sgn = if pd.dot(rn) < 0.0 { -1.0f32 } else { 1.0 };
        let (cu, cv) = (rd.dot(p_right), rn.dot(p_right));
        if cu.abs() <= 0.2 {
            continue;
        }
        let at_lat = |lat: f32, v: f32| at + rd * ((lat - v * cv) / cu) + rn * v;
        let hw = PATH_HALF_WIDTH + 0.1;
        // [r41-rail] Over both tracks of a double line.
        let offs = track_offsets(roads, rail);
        let half = RAIL_HALF_WIDTH.min(1.6) + offs.iter().fold(0.0f32, |a, o| a.max(o.abs()));
        // The panel stands at the rails' height over the ballast and the
        // sleepers (the track runs on under it), the path ramping up to it.
        const TOP: f32 = 0.35;
        let rubber = rgba([0.07, 0.07, 0.08]);
        let edge = half * sgn;
        let panel = [at_lat(-hw, 0.0), at_lat(hw, 0.0), at_lat(hw, edge), at_lat(-hw, edge)];
        g.part(Matte).ground_polygon(&panel, TOP, rubber);
        let v3 = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
        let on = |p: Vec2, y: f32| v3(p, y + ground(path, p));
        // The ramp, and the sides of both down to the ground.
        let foot = (half + 1.2) * sgn;
        let q = [v3(at_lat(-hw, edge), TOP), v3(at_lat(hw, edge), TOP), on(at_lat(hw, foot), ASPHALT_Y + 0.02), on(at_lat(-hw, foot), ASPHALT_Y + 0.02)];
        g.part(Matte).quad_facing(q, Vec3::Y, rubber);
        for lat in [-hw, hw] {
            let (a, b, c) = (at_lat(lat, 0.0), at_lat(lat, edge), at_lat(lat, foot));
            let out = (at_lat(lat * 2.0, 0.0) - at_lat(0.0, 0.0)).normalize_or_zero();
            let out = Vec3::new(out.x, 0.0, out.y);
            g.part(Matte).quad_facing([v3(a, 0.0), on(b, 0.0), v3(b, TOP), v3(a, TOP)], out, rubber);
            g.part(Matte).quad_facing([on(b, 0.0), on(c, 0.0), on(c, ASPHALT_Y + 0.02), v3(b, TOP)], out, rubber);
        }
        for v in offs.iter().flat_map(|o| [o - crate::buildings::parts::RAIL_OFFSET, o + crate::buildings::parts::RAIL_OFFSET]).filter(|v| v * sgn > 0.0) {
            g.part(Metal).ground_strip(&[at_lat(-hw, v), at_lat(hw, v)], 0.08, TOP + 0.02, rgba(mul(pal.steel, 0.75)));
        }
        // A tactile strip on the paving before it, yellow.
        let (near, far) = ((half + 1.5) * sgn, (half + 1.9) * sgn);
        let strip = [(-PATH_HALF_WIDTH, near), (PATH_HALF_WIDTH, near), (PATH_HALF_WIDTH, far), (-PATH_HALF_WIDTH, far)].map(|(lat, v)| on(at_lat(lat, v), ASPHALT_Y + 0.03));
        g.part(Paint).quad_facing(strip, Vec3::Y, rgba([0.85, 0.7, 0.1]));
    }
}

/// Where track crosses a street: planks between the rails over the
/// carriageway, crossbuck signs and barrier posts on both sides.
pub(super) fn level_crossing(g: &mut Geometry, pal: &Palette, roads: &RoadNetwork, node: NodeId, at: Vec2, streets: &[SegmentId], rails: &[SegmentId]) {
    let (Some(&first), Some(&rail)) = (streets.first(), rails.first()) else { return };
    let (ra, rb) = roads.segment_points(rail);
    let rd = (ra - rb).normalize_or_zero();
    // The rails laid flush into the road: a crossing panel between and
    // beside them over the carriageway, cut square to the kerb lines (the
    // planks used to float 15 cm over the asphalt and run out over the
    // pavements), and the two rails over it and across the pavements at
    // their height. The track itself stops at the back of the pavements
    // (`railway`). [r47-small] By the street's own curb lines, over the bends of one in a
    // curve: a slanted track lies on it for more than one of its pieces.
    let rn = Vec2::new(-rd.y, rd.x);
    let arm = |sgn: f32| streets.iter().copied().find(|&s| roads.away_dir(s, node).dot(rn) * sgn > 0.0);
    let line = |sgn: f32| arm(sgn).map(|s| nd_sim::level_crossing::arm_line(roads, node, s));
    let (back, on) = (line(-1.0), line(1.0));
    // (One that ends on the track, as if it ran on.)
    let straight_on = |of: &Option<Vec<Vec2>>| of.as_ref().map_or(vec![at], |l| vec![at, at + (at - l[1]).normalize_or_zero() * 40.0]);
    let (back, on) = (back.clone().unwrap_or_else(|| straight_on(&on)), on.unwrap_or_else(|| straight_on(&back)));
    let middle: Vec<Vec2> = back.into_iter().rev().chain(on.into_iter().skip(1)).collect();
    // The place on the line `lat` to the side of the street's middle that lies `v` across the track.
    let at_lat = |lat: f32, v: f32| {
        let line = nd_sim::geom::offset_polyline(&middle, lat);
        let over = |p: Vec2| (p - at).dot(rn) - v;
        let places = line.windows(2).filter(|l| (over(l[0]) < 0.0) != (over(l[1]) < 0.0)).map(|l| l[0].lerp(l[1], over(l[0]) / (over(l[0]) - over(l[1]))));
        places.min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
    };
    // [r41-rail] Across both tracks of a double line.
    let offs = track_offsets(roads, rail);
    let half = RAIL_HALF_WIDTH.min(1.6) + offs.iter().fold(0.0f32, |a, o| a.max(o.abs()));
    for sgn in [-1.0f32, 1.0] {
        let hw = roads.segment(arm(sgn).unwrap_or(first)).half_width();
        // From curb to curb, `v` across the track.
        let across = |v: f32| Some([at_lat(-hw, v)?, at_lat(hw, v)?]);
        const SLICES: usize = 3;
        for k in 0..SLICES {
            let [Some([a, b]), Some([d, c])] = [k, k + 1].map(|k| across(half * sgn * k as f32 / SLICES as f32)) else { continue };
            g.part(Wood).ground_polygon(&[a, b, c, d], MARK_Y + 0.001, rgba(mul(pal.wood, 0.45)));
        }
        for v in offs.iter().flat_map(|o| [o - crate::buildings::parts::RAIL_OFFSET, o + crate::buildings::parts::RAIL_OFFSET]).filter(|v| v * sgn > 0.0) {
            let Some([a, b]) = across(v) else { continue };
            g.part(Metal).ground_strip(&[a, b], 0.08, MARK_Y + 0.006, rgba(mul(pal.steel, 0.75)));
            for (curb, side) in [(a, -1.0f32), (b, 1.0)] {
                if let Some(back) = at_lat(side * (hw + SIDEWALK), v) {
                    g.part(Metal).ground_strip(&[curb, back], 0.08, KERB_H - 0.004, rgba(mul(pal.steel, 0.75)));
                }
            }
        }
    }
    // [rail-crossing] Stop lines across the arriving lanes, clear of the
    // track (the lanes end there: `nd_sim::level_crossing::stop_radius`).
    // The posts, lamps and barriers are the app's (`crate::crossing`).
    if let Some(c) = nd_sim::level_crossing::at(roads, node) {
        for a in c.arms.iter().filter(|a| !a.path && a.lanes_in > 0) {
            let h = a.heading();
            let right = Vec2::new(-h.y, h.x);
            let total = (a.lanes_in + a.lanes_out) as f32;
            let p = a.middle(at, a.stop + 1.0);
            let (from, to) = (-total * 0.5 * LANE_WIDTH + a.lanes_out as f32 * LANE_WIDTH, total * 0.5 * LANE_WIDTH);
            let from = if a.lanes_out > 0 { from + 0.15 } else { from };
            g.part(Paint).ground_strip(&[p + right * from, p + right * to], 0.45, MARK_Y + 0.003, rgba(mul(pal.lane_marker, 1.0)));
        }
    }
}

/// How far along a path from its end at a street its paving stays back: to the
/// curb, `reach` away, or, where it has no room to climb after that, to where it
/// leaves the street's surface. (It was drawn all the way to the middle of the
/// road then, a slab across the lanes.) `street`: that surface's height.
fn off_the_street(points: &[Vec2], start: bool, reach: f32, profile: Option<&RunProfile>, street: impl Fn(Vec2) -> f32) -> f32 {
    let Some(profile) = profile else { return reach };
    let len = path_length(points);
    let over = |s: f32| {
        let p = point_along(points, if start { s } else { len - s }).0;
        (profile.height(p) - street(p)).abs()
    };
    if over(reach) < 0.4 {
        return reach;
    }
    let steps = (reach / 0.25).ceil() as usize;
    (0..=steps).map(|i| reach * i as f32 / steps.max(1) as f32).take_while(|&s| over(s) < STAIR_RISE).last().unwrap_or(0.0)
}

/// Is the whole of a path on the paving of the street it leaves? (A stub a few
/// meters long, laid from the middle of the road: a slab with bollards across
/// the lanes.)
fn on_the_street(roads: &RoadNetwork, run: &Run) -> bool {
    [run.start_node, run.end_node].iter().any(|&n| {
        roads.streets_at(n).any(|s| {
            let (sg, (a, b)) = (roads.segment(s), roads.segment_points(s));
            let reach = sg.half_width() + if sg.fronts_nothing() { 0.0 } else { SIDEWALK };
            run.points.iter().all(|&p| nd_sim::roads::project_on_segment(p, a, b).1.distance(p) < reach)
        })
    })
}

/// How wide the edge stones are on either side of a footpath's paving.
pub(crate) const EDGE_STONE: f32 = 0.2;

/// A path for walkers and bikes: paving with edge stones, low lamps, the odd
/// bench and bin, and bollards where it meets a street so cars stay out.
pub(super) fn footpath(g: &mut Geometry, pal: &Palette, roads: &RoadNetwork, run: &Run, points: &[Vec2], rng: &mut impl Rng, profile: Option<&RunProfile>, street: impl Fn(NodeId, Vec2) -> f32) {
    // Where the path meets a street, stop at the back of that street's
    // pavement and flare out onto it, instead of running under the kerb.
    if on_the_street(roads, run) {
        return;
    }
    let mut points = points.to_vec();
    let mut aprons = Vec::new();
    for (end, node) in [(true, run.start_node), (false, run.end_node)] {
        if roads.street_degree(node) == 0 || points.len() < 2 {
            continue;
        }
        let curb = crossing_reach(roads, node, &points, end, PATH_HALF_WIDTH);
        let len = path_length(&points);
        let back = off_the_street(&points, end, curb.min(len), profile, |p| street(node, p));
        if len - back < 1.0 {
            // From the one street's curb to the other's.
            return;
        }
        points = if end { trim(&points, back, 0.0) } else { trim(&points, 0.0, back) };
        if back < curb {
            continue;
        }
        let (a, stop) = if end { (points[1], points[0]) } else { (points[points.len() - 2], points[points.len() - 1]) };
        let d = (stop - a).normalize_or_zero();
        // It flares out toward the curb ([r45-raised] and not past it: the
        // apron lay on the lanes).
        let right = Vec2::new(-d.y, d.x);
        let (from, wide) = (stop - d * 1.6, PATH_HALF_WIDTH + 1.2);
        aprons.push([from + right * PATH_HALF_WIDTH, stop + right * wide, stop - right * wide, from - right * PATH_HALF_WIDTH]);
    }
    for apron in &aprons {
        g.part(Paving).ground_polygon(apron, ASPHALT_Y + 0.02, rgba(mul(pal.paving, 1.05)));
    }
    let pts = &points;
    let w = PATH_HALF_WIDTH * 2.0;
    g.part(Paving).path_strip(pts, 0.0, w, ASPHALT_Y + 0.02, rgba(mul(pal.paving, 1.05)));
    for side in [-1.0f32, 1.0] {
        g.part(Concrete).path_box(pts, side * (PATH_HALF_WIDTH + EDGE_STONE * 0.5), EDGE_STONE, 0.0, 0.08, rgba(pal.curb));
    }
    // Centre line for bikes to keep to one side.
    g.part(Paint).path_strip(pts, 0.0, 0.08, MARK_Y, rgba(mul(pal.lane_divider, 0.6)));
    // [pt-walk] Where it climbs steeply, steps on it.
    if let Some(prof) = profile {
        stairs(g, pal, pts, |p| prof.height(p));
    }
    let len = path_length(pts);
    let line = Polyline::new(pts);
    let at = |s: f32, off: f32| {
        let (p, d) = line.at(s);
        let right = Vec2::new(-d.y, d.x);
        (p + right * off, d)
    };
    let mut s = 8.0;
    let mut side = 1.0;
    while s < len - 4.0 {
        let (p, _) = at(s, side * (PATH_HALF_WIDTH + 0.6));
        lamp_post_world(g, p, 4.0, mul(pal.lamp, 0.9));
        s += 22.0;
        side = -side;
    }
    let mut s = 14.0 + rng.random_range(0.0..10.0);
    while s < len - 6.0 {
        let side = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
        let (p, d) = at(s, side * (PATH_HALF_WIDTH + 0.9));
        if rng.random_bool(0.6) {
            bench_world(g, p, d.y.atan2(d.x) + if side > 0.0 { std::f32::consts::PI } else { 0.0 }, pal.wood, CHARCOAL);
        } else {
            bin_world(g, p, mul(pal.metal_paint(0), 0.9));
        }
        s += 26.0 + rng.random_range(0.0..20.0);
    }
    // Bollards where the path meets a street.
    for (s_end, node) in [(0.0, run.start_node), (len, run.end_node)] {
        if roads.street_degree(node) == 0 {
            continue;
        }
        let back = if s_end == 0.0 { 1.0 } else { -1.0 };
        let (p, d) = point_along(pts, (s_end + back * 2.0).clamp(0.0, len));
        let right = Vec2::new(-d.y, d.x);
        for off in [-0.9f32, 0.0, 0.9] {
            bollard_world(g, p + right * off, mul(pal.steel, 0.7));
        }
    }
}

/// [pt-walk] A path steeper than this is drawn as a flight of steps.
pub const STAIRS_FROM: f32 = 0.12;
/// [r4-hillside] A flight carries on over a stretch this gentle (a
/// landing) rather than stopping and starting at every bend in the slope.
pub const STAIRS_UNTIL: f32 = 0.08;
/// Rise of one step of a path's stairs.
pub const STAIR_RISE: f32 = 0.17;
/// [r4-hillside] Flights rising more than this get a handrail each side.
pub const HANDRAIL_FROM: f32 = 1.2;

/// [pt-walk] Steps on the steep stretches of a path drawn along `pts`
/// (the geometry is set on the run's profile afterwards, `height` being
/// that profile): each step a flat tread at the height of its upper edge
/// and a riser at its lower, set on the sloping paving, so the flight
/// reads as stairs however the slope runs.
///
/// [r4-hillside] The flights follow the real slope, not the legs of the
/// polyline: the path is walked in half-metre pieces, a flight starts where
/// the ground climbs `STAIRS_FROM` and runs on until it eases under
/// `STAIRS_UNTIL`, and a riser stands wherever the profile has climbed
/// another `STAIR_RISE`. Steps were laid leg by leg (every 6 m on a
/// hillside path) as an even count per leg: a leg just under the grade had
/// none between two that had, and every rounding showed as a lurch in the
/// treads (Harvey's "really weird stairs"). Long flights get handrails.
pub(super) fn stairs(g: &mut Geometry, pal: &Palette, pts: &[Vec2], height: impl Fn(Vec2) -> f32) {
    const PIECE: f32 = 0.5;
    let col = rgba(mul(pal.concrete(0), 1.05));
    let riser_c = rgba(mul(pal.concrete(0), 0.85));
    let side_c = rgba(mul(pal.concrete(0), 0.9));
    let rail_c = rgba(mul(pal.steel, 0.55));
    let half = PATH_HALF_WIDTH - 0.05;
    // The path as a list of (point, direction, distance along).
    let mut at: Vec<(Vec2, Vec2)> = Vec::new();
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = a.distance(b);
        if len < 1e-3 {
            continue;
        }
        let d = (b - a) / len;
        let n = (len / PIECE).ceil().max(1.0) as usize;
        for k in 0..n {
            at.push((a + d * (len * k as f32 / n as f32), d));
        }
    }
    if let Some(&last) = pts.last() {
        let d = at.last().map(|x| x.1).unwrap_or(Vec2::X);
        at.push((last, d));
    }
    if at.len() < 3 {
        return;
    }
    let hs: Vec<f32> = at.iter().map(|(p, _)| height(*p)).collect();
    let n = at.len();
    // Grade round each piece, over a couple of metres.
    let grade = |k: usize| {
        let (k0, k1) = (k.saturating_sub(2), (k + 2).min(n - 1));
        let run: f32 = (k0..k1).map(|i| at[i].0.distance(at[i + 1].0)).sum();
        if run < 1e-3 { 0.0 } else { (hs[k1] - hs[k0]).abs() / run }
    };
    let grades: Vec<f32> = (0..n - 1).map(grade).collect();
    let mut k = 0;
    while k < n - 1 {
        if grades[k] < STAIRS_FROM {
            k += 1;
            continue;
        }
        let start = k;
        while k < n - 1 && grades[k] >= STAIRS_UNTIL {
            k += 1;
        }
        flight(g, &at[start..=k], &hs[start..=k], &height, half, col, riser_c, side_c, rail_c);
    }
}

/// One flight of steps over the pieces `at` (heights `hs`): a riser
/// wherever the profile crosses another `STAIR_RISE` from the flight's
/// lowest point, each tread level at the higher of its two edges.
#[allow(clippy::too_many_arguments)]
fn flight(g: &mut Geometry, at: &[(Vec2, Vec2)], hs: &[f32], height: &impl Fn(Vec2) -> f32, half: f32, col: [f32; 4], riser_c: [f32; 4], side_c: [f32; 4], rail_c: [f32; 4]) {
    let n = at.len();
    if n < 2 {
        return;
    }
    let base = hs.iter().copied().fold(f32::INFINITY, f32::min);
    let top = hs.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if top - base < STAIR_RISE * 0.75 {
        return;
    }
    let level = |h: f32| ((h - base) / STAIR_RISE).floor() as i32;
    // The step edges: where the profile crosses a level, as a point and
    // its direction along the path.
    let mut edges: Vec<(Vec2, Vec2)> = vec![at[0]];
    for i in 0..n - 1 {
        let (l0, l1) = (level(hs[i]), level(hs[i + 1]));
        if l0 == l1 {
            continue;
        }
        let (lo, hi) = (l0.min(l1), l0.max(l1));
        for l in lo + 1..=hi {
            let h = base + l as f32 * STAIR_RISE;
            let f = ((h - hs[i]) / (hs[i + 1] - hs[i])).clamp(0.0, 1.0);
            let p = at[i].0.lerp(at[i + 1].0, f);
            // Treads shorter than a foot merge into the next step.
            if edges.last().is_some_and(|e| e.0.distance(p) < 0.28) {
                continue;
            }
            edges.push((p, at[i].1));
        }
    }
    let end = at[n - 1];
    if edges.last().is_some_and(|e| e.0.distance(end.0) < 0.28) {
        edges.pop();
    }
    edges.push(end);
    let v = |p: Vec2, abs: f32| Vec3::new(p.x, ASPHALT_Y + 0.02 + abs - height(p), p.y);
    for w in edges.windows(2) {
        let ((p0, d), (p1, _)) = (w[0], w[1]);
        let right = Vec2::new(-d.y, d.x);
        let (h0, h1) = (height(p0), height(p1));
        let (lo, hi) = if h1 > h0 { (p0, p1) } else { (p1, p0) };
        let top = h0.max(h1);
        let (l0, r0, l1, r1) = (lo + right * half, lo - right * half, hi + right * half, hi - right * half);
        g.part(Concrete).quad_facing([v(l0, top), v(l1, top), v(r1, top), v(r0, top)], Vec3::Y, col);
        let back = Vec3::new(lo.x - hi.x, 0.0, lo.y - hi.y).normalize_or_zero();
        g.part(Concrete).quad_facing([v(l0, height(lo)), v(r0, height(lo)), v(r0, top), v(l0, top)], back, riser_c);
        for (e0, e1, nrm) in [(l0, l1, Vec3::new(right.x, 0.0, right.y)), (r0, r1, Vec3::new(-right.x, 0.0, -right.y))] {
            g.part(Concrete).quad_facing([v(e0, height(e0)), v(e1, height(e1)), v(e1, top), v(e0, top)], nrm, side_c);
        }
    }
    // [r4-hillside] Handrails on a long flight: a steel rail on posts at
    // each edge, following the stair line (set on the profile with it).
    let rise = (height(at[n - 1].0) - height(at[0].0)).abs();
    if rise < HANDRAIL_FROM {
        return;
    }
    let mut s = 0.0f32;
    let mut next_post = 0.0f32;
    for i in 0..n - 1 {
        let (p, d) = at[i];
        let q = at[i + 1].0;
        let len = p.distance(q);
        let right = Vec2::new(-d.y, d.x);
        let yaw = d.y.atan2(d.x);
        for side in [1.0f32, -1.0] {
            let off = right * side * (PATH_HALF_WIDTH + 0.02);
            let (a, b) = (p + off, q + off);
            let mid = (a + b) * 0.5;
            // Relative to the profile: the rail rises with the flight.
            g.part(Metal).boxed(Vec3::new(mid.x, ASPHALT_Y + 0.95, mid.y), Vec3::new(len + 0.02, 0.05, 0.05), yaw, rail_c);
            if s >= next_post {
                g.part(Metal).boxed(Vec3::new(a.x, ASPHALT_Y + 0.5, a.y), Vec3::new(0.05, 0.95, 0.05), yaw, rail_c);
            }
        }
        if s >= next_post {
            next_post = s + 2.5;
        }
        s += len;
    }
}

/// [rail-ends] Tracks where they cross a street.
#[cfg(test)]
mod track_end_tests {
    use super::*;

    /// One or two tracks through the middle of a street of `lanes` each way at
    /// `slant` degrees, the street straight or on a curve of 45 m radius: the
    /// roads, their drawing and the way of the tracks.
    fn crossing(slant: f32, tracks: u8, lanes: u8, curved: bool, dear: bool) -> (RoadNetwork, Geometry, Vec2) {
        let around = |k: i32| Vec2::new(0.0, 45.0) + Vec2::from_angle(-std::f32::consts::FRAC_PI_2 + k as f32 * 0.15) * 45.0;
        let middle: Vec<Vec2> = if curved { (-8..=8).map(around).collect() } else { vec![Vec2::new(-150.0, 0.0), Vec2::new(150.0, 0.0)] };
        let along = Vec2::from_angle(slant.to_radians());
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&middle, lanes, lanes);
        roads.add_polyline_kind(&[along * -150.0, along * 150.0], tracks - 1, tracks - 1, RoadKind::Rail);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let mut lv = LandValue::new(400.0, 50.0);
        lv.values.iter_mut().for_each(|v| *v = if dear { 0.9 } else { 0.4 });
        let pal = Palette::default();
        let g = generate_street(&StreetInput { roads: &roads, net: &net, land_value: &lv, palette: &pal, seed: 4, heights: &[], inner: &[], layer: StreetLayer::All, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &[], floors: None });
        (roads, g, along)
    }

    /// How far `p` is from the middle of the nearest street.
    fn off_street(roads: &RoadNetwork, p: Vec2) -> f32 {
        let streets = roads.alive_segments().filter(|(_, s)| s.is_street()).map(|(id, _)| roads.segment_points(id));
        streets.map(|(a, b)| nd_sim::roads::project_on_segment(p, a, b).1.distance(p)).fold(f32::MAX, f32::min)
    }

    /// The highest that `m` lies over `p`.
    fn top(m: &crate::mesh::MeshData, p: Vec2) -> Option<f32> {
        let tops = m.indices.chunks(3).filter_map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            let side = |a: Vec3, b: Vec3| Vec2::new(b.x - a.x, b.z - a.z).perp_dot(p - Vec2::new(a.x, a.z));
            let s = [side(a, b), side(b, c), side(c, a)];
            (s.iter().all(|x| *x >= -1e-4) || s.iter().all(|x| *x <= 1e-4)).then_some(a.y.max(b.y).max(c.y))
        });
        tops.max_by(f32::total_cmp)
    }

    /// [r47-small] On a street in a curve, too, the planks lie from curb to curb on both sides
    /// of the track, and the stop lines across the arriving lanes. (Both were laid as if it
    /// ran straight on: planks over the curb, and stop lines up to 2 m beside the lanes.)
    #[test]
    fn planks_and_stop_lines_lie_on_a_curved_street() {
        for (slant, tracks, lanes) in [(90.0f32, 1u8, 1u8), (60.0, 2, 1), (115.0, 1, 2), (75.0, 2, 2)] {
            let (roads, _, _) = crossing(slant, tracks, lanes, true, false);
            let c = &nd_sim::level_crossing::find(&roads)[0];
            let (streets, rails): (Vec<SegmentId>, Vec<SegmentId>) = roads.node(c.node).segments.iter().copied().filter(|&s| roads.segment(s).alive).partition(|&s| roads.segment(s).is_street());
            let mut g = Geometry::default();
            level_crossing(&mut g, &Palette::default(), &roads, c.node, c.pos, &streets, &rails);
            let hw = c.arms[0].half_width;
            // (The lanes end a shoulder's width short of the curbs.)
            for (part, edge, what) in [(Wood, hw, "planks"), (Paint, hw - nd_sim::roads::SHOULDER, "stop lines")] {
                let off: Vec<f32> = g.part(part).positions.iter().map(|p| off_street(&roads, Vec2::new(p[0], p[2]))).collect();
                let most = off.iter().copied().fold(0.0, f32::max);
                assert!((most - edge).abs() < 0.25, "{slant} degrees, {tracks} tracks, {lanes} lanes: {what} out to {most:.2} m from the middle of the street, not {edge}");
            }
        }
    }

    /// [r47-small] A footpath that turns on the track, and falls away from it on one side:
    /// each arm has its own half of the crossing, whose ramp ends on the path and whose
    /// yellow strip lies on it. (Both arms had a whole one, and beside a bank it hung in the
    /// air over the lawn.)
    #[test]
    fn a_footpath_over_a_track_has_its_ramps_on_its_own_ground() {
        let arms = [(Vec2::new(-30.0, 40.0), -6.0f32), (Vec2::new(35.0, -30.0), 1.5)];
        let mut roads = RoadNetwork::default();
        roads.add_polyline_kind(&[Vec2::new(-150.0, 0.0), Vec2::new(150.0, 0.0)], 1, 1, RoadKind::Rail);
        roads.add_polyline_kind(&[arms[0].0, Vec2::ZERO, arms[1].0], 0, 0, RoadKind::Path);
        let n = roads.node_near(Vec2::ZERO, 0.5).expect("where they cross");
        assert_eq!(roads.node(n).segments.len(), 4, "two arms of the path, two of the track");
        let mut heights = vec![0.0f32; roads.nodes.len()];
        for (end, z) in arms {
            heights[roads.node_near(end, 0.5).expect("an end").0 as usize] = z;
        }
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let (lv, pal) = (LandValue::new(400.0, 50.0), Palette::default());
        let g = generate_street(&StreetInput { roads: &roads, net: &net, land_value: &lv, palette: &pal, seed: 4, heights: &heights, inner: &[], layer: StreetLayer::All, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &[], floors: None });
        // The path's height beside `p`.
        let path = |p: Vec2| {
            let near = arms.iter().map(|&(end, z)| (nd_sim::roads::project_on_segment(p, Vec2::ZERO, end), z)).min_by(|a, b| a.0 .1.distance(p).total_cmp(&b.0 .1.distance(p))).unwrap();
            near.0 .0 * near.1
        };
        let of = |s: Surface, c: [f32; 3]| {
            let (m, c) = (g.get(s), rgba(c));
            m.positions.iter().zip(&m.colors).filter(move |(_, k)| (0..3).all(|i| (k[i] - c[i]).abs() < 1e-3)).map(|(p, _)| (Vec2::new(p[0], p[2]), p[1])).collect::<Vec<_>>()
        };
        let strips = of(Paint, [0.85, 0.7, 0.1]);
        assert_eq!(strips.len(), 8, "one strip an arm");
        for (p, y) in strips {
            assert!((y - path(p) - ASPHALT_Y - 0.03).abs() < 0.06, "a strip at {p} is {:+.2} m over the path", y - path(p));
        }
        let rubber = of(Matte, [0.07, 0.07, 0.08]);
        let edge = 1.6 + track_offsets(&roads, roads.node(n).segments.iter().copied().find(|&s| roads.segment(s).is_rail()).unwrap()).iter().fold(0.0f32, |a, o| a.max(o.abs()));
        let feet: Vec<_> = rubber.iter().filter(|(p, _)| p.y.abs() > edge + 0.1).collect();
        assert!(feet.len() >= 8, "ramps on both sides: {feet:?}");
        for (p, y) in feet {
            assert!((-0.06..0.12).contains(&(y - path(*p))), "a ramp's foot at {p} is {:+.2} m over the path", y - path(*p));
        }
    }

    /// The rails and the ballast go on to the back of the sidewalks they cross,
    /// however slanted and also where the street bends, and none of it lies on
    /// a sidewalk. (All of a track ended square, up to 15 m before the road.)
    #[test]
    fn tracks_run_on_to_the_sidewalks_they_cross() {
        for (slant, tracks, lanes, curved) in [(90.0, 1, 1, false), (60.0, 1, 1, false), (45.0, 2, 2, false), (28.0, 2, 1, false), (135.0, 2, 2, false), (80.0, 2, 1, true), (50.0, 1, 2, true), (120.0, 2, 1, true)] {
            let (roads, g, along) = crossing(slant, tracks, lanes, curved, false);
            let case = format!("{tracks} track(s) at {slant} degrees over {lanes}+{lanes}, curved {curved}");
            let back = nd_sim::roads::WaySpec::street(lanes, lanes).widths().corridor;
            let (rail, bed) = roads.alive_segments().find(|(_, s)| s.is_rail()).map(|(id, s)| (id, s.half_width())).unwrap();
            let rails: Vec<f32> = track_offsets(&roads, rail).iter().flat_map(|o| [o - crate::buildings::parts::RAIL_OFFSET, o + crate::buildings::parts::RAIL_OFFSET]).collect();
            let (steel, gravel) = (g.get(Metal), g.get(Dirt));
            let mut seen = [0; 2];
            // (Farther on a curved street comes around to the track again.)
            for s in (-100..=100).map(|k| k as f32 * 0.4).filter(|s| s.abs() > 3.0) {
                let place = |v: f32| {
                    let p = along * s + along.perp() * v;
                    (p, off_street(&roads, p) - back)
                };
                for (p, off) in rails.iter().map(|&v| place(v)) {
                    let y = top(steel, p).filter(|y| (0.3..0.5).contains(y));
                    if off > 0.15 {
                        assert!(y.is_some(), "{case}: no rail at {p}, {off} m behind the sidewalk");
                        seen[0] += 1;
                    } else if off < -0.1 {
                        assert!(y.is_none(), "{case}: a rail stands {y:?} over the street at {p}, {off} m behind the sidewalk");
                        seen[1] += 1;
                    }
                }
                for (p, off) in [-0.95f32, -0.5, 0.0, 0.5, 0.95].map(|v| place(v * bed)) {
                    if off > 0.3 {
                        assert!(top(gravel, p).is_some(), "{case}: no ballast at {p}, {off} m behind the sidewalk");
                    } else if off < -0.1 {
                        assert!(top(gravel, p).is_none(), "{case}: ballast on the street at {p}, {off} m behind the sidewalk");
                    }
                }
            }
            assert!(seen[0] > 200 && seen[1] > 40, "{case}: both looked at {seen:?}");
            // A tie lies only where all of it has room.
            let ties = g.get(Wood).positions.iter().filter(|p| p[1] > 0.09 && p[1] < 0.25).map(|p| Vec2::new(p[0], p[2]));
            for p in ties.filter(|p| p.perp_dot(along).abs() < bed && p.length() < 40.0) {
                assert!(off_street(&roads, p) > back - 0.05, "{case}: a tie on the sidewalk at {p}");
            }
        }
    }

    /// Two streets so near each other that no part of the track between them is
    /// clear of both sidewalks at once over its whole width: its rails go from
    /// the one to the other.
    #[test]
    fn a_short_track_between_two_streets_has_its_rails() {
        let mut roads = RoadNetwork::default();
        for y in [-14.0f32, 14.0] {
            roads.add_polyline(&[Vec2::new(-150.0, y), Vec2::new(150.0, y)], 1, 1);
        }
        let along = Vec2::from_angle(45f32.to_radians());
        roads.add_polyline_kind(&[along * -150.0, along * 150.0], 1, 1, RoadKind::Rail);
        let mut net = LaneNetwork::default();
        net.rebuild(&roads);
        let (lv, pal) = (LandValue::new(400.0, 50.0), Palette::default());
        let g = generate_street(&StreetInput { roads: &roads, net: &net, land_value: &lv, palette: &pal, seed: 4, heights: &[], inner: &[], layer: StreetLayer::All, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &[], floors: None });
        let back = nd_sim::roads::WaySpec::street(1, 1).widths().corridor;
        let mut seen = 0;
        for v in [-2.0 - 0.75f32, -2.0 + 0.75, 2.0 - 0.75, 2.0 + 0.75] {
            for p in (-30..=30).map(|k| along * (k as f32 * 0.3) + along.perp() * v).filter(|p| p.y.abs() < 14.0 - back - 0.15) {
                assert!(top(g.get(Metal), p).is_some_and(|y| y > 0.3), "no rail at {p}");
                seen += 1;
            }
        }
        assert!(seen > 60, "{seen}");
    }

    /// Nothing of a street tree, a lamp or a bin stands where the trains go.
    /// (Trees grew out of the rails at the edge of a level crossing.)
    #[test]
    fn no_tree_or_lamp_stands_in_the_trains_way() {
        let mut trees = 0;
        for slant in (3..=15).map(|k| k as f32 * 10.0) {
            for (tracks, lanes) in [(1, 1), (2, 2)] {
                let (roads, g, along) = crossing(slant, tracks, lanes, false, true);
                let rail = roads.alive_segments().find(|(_, s)| s.is_rail()).unwrap().0;
                let half = track_offsets(&roads, rail).into_iter().fold(0.0, f32::max) + 1.6;
                let back = nd_sim::roads::WaySpec::street(lanes, lanes).widths().corridor;
                trees += g.get(Surface::Leaves).positions.len();
                for (what, m) in g.iter() {
                    for p in m.positions.iter().filter(|p| p[1] > 0.6 && p[1] < 4.4 && p[2].abs() < back) {
                        let off = Vec2::new(p[0], p[2]).perp_dot(along).abs();
                        assert!(off > half, "{tracks} track(s) at {slant} degrees: {what:?} at {p:?}, {off} m from the middle of the tracks");
                    }
                }
            }
        }
        assert!(trees > 0, "the streets have trees");
    }
}

#[cfg(test)]
mod pt_walk_tests {
    use super::*;

    fn node_at(roads: &RoadNetwork, p: Vec2) -> NodeId {
        NodeId(roads.nodes.iter().position(|n| n.pos.distance(p) < 0.1).unwrap() as u32)
    }

    /// [pt-walk] F43: a path carrying straight on from the end of a street
    /// starts right at the street's end (it stopped 27 m short, as if the
    /// street ran beside it); one leaving a street's side or at a slant
    /// runs to its kerb line (the pavement covers it), clear of the lanes.
    #[test]
    fn a_path_meets_a_junction_without_a_gap() {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::ZERO], 1, 1);
        roads.add_polyline_kind(&[Vec2::ZERO, Vec2::new(200.0, 0.0)], 0, 0, RoadKind::Path);
        let n = node_at(&roads, Vec2::ZERO);
        let on = crossing_reach(&roads, n, &[Vec2::ZERO, Vec2::new(200.0, 0.0)], true, PATH_HALF_WIDTH);
        assert!(on < 2.0, "straight on from the street's end: {on} m");
        let mut side = RoadNetwork::default();
        side.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
        side.add_polyline_kind(&[Vec2::ZERO, Vec2::new(0.0, 200.0)], 0, 0, RoadKind::Path);
        let n = node_at(&side, Vec2::ZERO);
        let hw = side.segment(side.node(n).segments[0]).half_width();
        let off = crossing_reach(&side, n, &[Vec2::ZERO, Vec2::new(0.0, 200.0)], true, PATH_HALF_WIDTH);
        assert!((off - hw).abs() < 0.01, "off the side: to the kerb line (under the pavement), {off}");
        let slant = crossing_reach(&side, n, &[Vec2::ZERO, Vec2::new(150.0, 100.0)], true, PATH_HALF_WIDTH);
        assert!(slant > hw / 0.55 && slant < (hw + SIDEWALK) / 0.55, "along the street at a slant it clears the carriageway, not the pavement: {slant}");
    }

    /// [r45-raised] A path laid in short pieces (a hillside path has a point
    /// every 6 m) stops at the curb of a wide street too: its first piece was
    /// shorter than the way across the lanes, and it was drawn on into the
    /// middle of the road. One without the room for that starts where it
    /// leaves the street's surface, on its steps.
    #[test]
    fn a_path_in_short_pieces_stops_at_the_curb() {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-100.0, 0.0), Vec2::new(100.0, 0.0)], 2, 2);
        let line: Vec<Vec2> = (0..=10).map(|k| Vec2::new(0.0, k as f32 * 6.0)).collect();
        roads.add_polyline_kind(&line, 0, 0, RoadKind::Path);
        let runs = build_runs(&roads);
        let run = runs.iter().find(|r| r.kind == RoadKind::Path).expect("the path");
        let hw = roads.alive_segments().find(|(_, s)| s.is_street()).unwrap().1.half_width();
        assert!(run.points.len() == line.len() && hw + 1.0 > 6.0, "its first piece ends on the lanes");
        // How near the street's middle its paving begins.
        let begins = |from: f32, climb: f32| {
            let z: Vec<f32> = run.points.iter().map(|p| 7.0 + (p.y - from).max(0.0) * climb).collect();
            let mut g = Geometry::default();
            footpath(&mut g, &Palette::default(), &roads, run, &run.points, &mut rng_for(1, 3), Some(&RunProfile::new(&run.points, &z, 20.0)), |_, _| 7.0);
            g.get(Surface::Paving).positions.iter().map(|p| p[2]).fold(f32::MAX, f32::min)
        };
        let (level, late, steep) = (begins(0.0, 0.0), begins(6.0, 0.5), begins(0.0, 0.5));
        assert!((hw - 0.1..hw + 0.6).contains(&level), "on the level from the curb at {hw} m: {level}");
        assert!((5.9..6.5).contains(&late), "with no room to wait for the curb, from where it climbs: {late}");
        assert!((0.0..0.5).contains(&steep), "up a hillside from the middle of the street: {steep}");
    }

    /// [r45-raised] A path that never leaves the paving of its street is not
    /// drawn over it, however its end lies, nor is one shorter than the way
    /// across the lanes of the two streets it joins. (An end put down on a
    /// sidewalk joins the street, so such a stub is what an edit leaves of a
    /// longer path.)
    #[test]
    fn a_path_that_ends_on_the_sidewalk_is_not_drawn_across_the_lanes() {
        let drawn = |end: f32, climb: f32, second: bool| {
            let mut roads = RoadNetwork::default();
            roads.add_polyline(&[Vec2::new(-100.0, 0.0), Vec2::new(100.0, 0.0)], 2, 2);
            if second {
                roads.add_polyline(&[Vec2::new(-100.0, end), Vec2::new(100.0, end)], 2, 2);
            }
            if second {
                roads.add_polyline_kind(&[Vec2::ZERO, Vec2::new(0.0, end)], 0, 0, RoadKind::Path);
            } else {
                // An end put down on the sidewalk snaps onto the street: lay
                // it longer and take the far piece away.
                let laid = roads.add_polyline_kind(&[Vec2::ZERO, Vec2::new(0.0, end), Vec2::new(0.0, end + 60.0)], 0, 0, RoadKind::Path);
                roads.segments[laid[1].0 as usize].alive = false;
            }
            let runs = build_runs(&roads);
            let run = runs.iter().find(|r| r.kind == RoadKind::Path).expect("the path");
            let z: Vec<f32> = run.points.iter().map(|p| 7.0 + p.y * climb).collect();
            let mut g = Geometry::default();
            footpath(&mut g, &Palette::default(), &roads, run, &run.points, &mut rng_for(1, 3), Some(&RunProfile::new(&run.points, &z, 20.0)), |_, _| 7.0);
            !g.get(Surface::Paving).positions.is_empty()
        };
        let mut wide = RoadNetwork::default();
        let hw = wide.add_polyline(&[Vec2::ZERO, Vec2::X * 50.0], 2, 2).first().map(|&s| wide.segment(s).half_width()).unwrap();
        for climb in [0.0, 0.2] {
            assert!(!drawn(hw + SIDEWALK - 0.5, climb, false), "it ends on the sidewalk (climbing {climb})");
            assert!(drawn(hw + SIDEWALK + 6.0, climb, false), "one that goes on is drawn (climbing {climb})");
        }
        assert!(!drawn(hw * 2.0 + 0.5, 0.0, true), "from curb to curb of two streets side by side");
        assert!(drawn(hw * 2.0 + 20.0, 0.0, true), "between two streets with room between them");
    }

    /// [pt-walk] F10: a steep path is drawn as steps, level treads one rise
    /// apart once set on its slope; a gentle one has none.
    #[test]
    fn a_steep_path_gets_level_steps() {
        let pal = Palette::default();
        let pts = [Vec2::ZERO, Vec2::new(10.0, 0.0)];
        let slope = |p: Vec2| p.x * 0.5;
        let mut g = Geometry::default();
        stairs(&mut g, &pal, &pts, slope);
        let m = g.get(Surface::Concrete);
        assert!(!m.positions.is_empty(), "steps drawn");
        // Set on the profile as the street generator does.
        let mut tops: Vec<i32> = m.positions.iter().map(|p| ((p[1] + slope(Vec2::new(p[0], p[2]))) / STAIR_RISE).round() as i32).collect();
        tops.sort();
        tops.dedup();
        let steps = (5.0 / STAIR_RISE).round() as i32;
        assert!(tops.len() as i32 >= steps, "a level for each step: {} of {steps}", tops.len());
        let mut flat = Geometry::default();
        stairs(&mut flat, &pal, &pts, |p| p.x * 0.05);
        assert!(flat.get(Surface::Concrete).positions.is_empty(), "a ramp, not stairs");
    }

    /// [r4-hillside] The flights follow the slope, not the legs of the
    /// path: a hillside path's 6 m legs climbing 11% and 13% by turns get
    /// one flight of even steps (laid leg by leg, every 11% leg had none),
    /// with handrails on so long a climb.
    #[test]
    fn steps_follow_the_slope_not_the_legs() {
        let pal = Palette::default();
        let pts: Vec<Vec2> = (0..=10).map(|k| Vec2::new(k as f32 * 6.0, 0.0)).collect();
        let grade = |i: usize| if i % 2 == 0 { 0.11 } else { 0.13 };
        let h = move |p: Vec2| {
            let k = (p.x / 6.0).floor().clamp(0.0, 9.0) as usize;
            let base: f32 = (0..k).map(|i| grade(i) * 6.0).sum();
            base + (p.x - k as f32 * 6.0) * grade(k)
        };
        let mut g = Geometry::default();
        stairs(&mut g, &pal, &pts, h);
        let m = g.get(Surface::Concrete);
        let mut tops: Vec<i32> = m.positions.iter().map(|p| ((p[1] - ASPHALT_Y - 0.02 + h(Vec2::new(p[0], p[2]))) / STAIR_RISE).round() as i32).collect();
        tops.sort();
        tops.dedup();
        // From the first steep leg (6 m in) to the top.
        let want = ((h(Vec2::new(60.0, 0.0)) - h(Vec2::new(6.0, 0.0))) / STAIR_RISE).floor() as usize;
        assert!(tops.len() >= want, "a step for each rise all the way up: {} of {want}", tops.len());
        assert!(!g.get(Surface::Metal).positions.is_empty(), "handrails on a long flight");
    }
}
