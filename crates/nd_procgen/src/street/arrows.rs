//! Lane arrows, drawn apart from the street mesh.

use super::*;

/// Lane arrows painted on each lane arriving at a junction, a few metres
/// before the stop line: one arrow per lane with a head for every movement
/// it allows (`Lane::arrows`), so a left-only lane reads differently from a
/// straight-and-right one. Separate from the street mesh because arrows
/// follow turning demand and the player's choices without the roads
/// changing; rebuild when `LaneNetwork::arrows_version` moves.
///
/// Drawn at road-marking scale (about 5 m long, 0.4 m shafts, filled
/// heads 1.2 m across) in bright paint: the first version used 0.22 m
/// strokes on the dimmed glow material and could not be read from the
/// top-down camera or in daylight. A lane of 9 m or more gets one; long
/// lanes get a second 25 m further back, as real approaches do, so the
/// arrows are seen before the queue covers the first.
///
/// [r27-crossings] `midblock`: the player's placed crosswalks
/// (`World::midblock_zebras`): one may stand a few metres past a
/// junction's setback, and no arrow is painted over it.
pub fn lane_arrows(roads: &RoadNetwork, net: &LaneNetwork, heights: &[f32], inner: &[Vec<(f32, f32)>], midblock: &[(SegmentId, f32)], pal: &Palette) -> Geometry {
    let mut g = Geometry::default();
    let c = rgba(mul(pal.lane_marker, 1.25));
    let y = MARK_Y + 0.003;
    let cuts = crossing_cuts(roads, midblock);
    for ap in &net.approaches {
        // How far the painted stop line stands before the lane's end, and how
        // much of the lane's start the junction behind it takes.
        let ahead = bare_end(roads, net, ap.node, ap.segment);
        let seg = roads.segment(ap.segment);
        // [r34-offroad] No paint on a gravel road or dirt track.
        if seg.is_track() {
            continue;
        }
        let from = if seg.a == ap.node { seg.b } else { seg.a };
        let behind = bare_end(roads, net, from, ap.segment);
        let seg_cuts = cuts.get(&ap.segment.0).map(|v| v.as_slice()).unwrap_or(&[]);
        let (sa, sb) = roads.segment_points(ap.segment);
        // [r17-roundabouts] A two-lane arm onto a multi-lane ring is
        // painted by exit, as drivers read it: the right lane for the first
        // exits (right and ahead), the left lane for later exits and the
        // U-turn (ahead and left). The lanes may take every one of them.
        let ring_lanes = roads.ring_of_node(ap.node).filter(|_| !ap.lanes.first().is_some_and(|l| net.rings.circulating.contains(l))).map(|k| roads.rings[k].lanes).unwrap_or(0);
        let by_exit: Option<Vec<u8>> = (ring_lanes >= 2 && ap.lanes.len() >= 2 && ap.arrows.iter().all(|&a| a == nd_sim::traffic::RIGHT)).then(|| {
            let n = ap.lanes.len();
            (0..n).map(|i| if i + 1 == n { nd_sim::traffic::RIGHT | nd_sim::traffic::STRAIGHT } else if i == 0 { nd_sim::traffic::STRAIGHT | nd_sim::traffic::LEFT } else { nd_sim::traffic::STRAIGHT }).collect()
        });
        let shown = by_exit.as_ref().unwrap_or(&ap.arrows);
        for (&l, &a) in ap.lanes.iter().zip(shown) {
            let lane = &net.lanes[l as usize];
            if lane.length < 9.0 || a == 0 {
                continue;
            }
            // Clear of every crosswalk on the way: an arrow on a short
            // block used to land on the zebra of the junction behind.
            let on_zebra = |p: Vec2| seg_cuts.iter().any(|k| k.near(p) && k.u(p).abs() < k.half + 0.8);
            // The front 4 m before the stop line (8 m before the lane's end
            // at an ordinary junction), nearer on a short lane; the arrow is
            // 5.4 m from tail to tip.
            let mut back = (ahead + 4.0).max(8.0).min(lane.length - 6.0).max(0.5);
            let mut n = 0;
            while back + 5.4 <= lane.length - behind && n < 2 {
                let (tip_at, d) = lane.point_at(lane.length - back);
                let (tail, _) = lane.point_at(lane.length - back - 5.4);
                if on_zebra(tip_at) || on_zebra(tail) || on_zebra((tip_at + tail) * 0.5) {
                    back += 2.0;
                    continue;
                }
                let from_v = g.get(Paint).positions.len();
                lane_arrow(g.part(Paint), tip_at, d, a, y, c);
                if !heights.is_empty() {
                    // At the height of its own road (the renderer used to
                    // lift it onto whichever road was nearest each vertex,
                    // a deck overhead included).
                    let len = sa.distance(sb).max(1e-3);
                    for p in g.part(Paint).positions[from_v..].iter_mut() {
                        let t = (Vec2::new(p[0], p[2]) - sa).dot(sb - sa) / (len * len);
                        p[1] += nd_sim::landscape::way_height(roads, heights, inner, ap.segment, t);
                    }
                }
                back += 25.0;
                n += 1;
            }
        }
    }
    bus_lanes(&mut g, roads, net, heights, inner, &cuts, pal);
    g
}

/// Meters of a lane on `seg` at its end by junction `n` that lie inside the
/// stop line: the lanes end at the junction's radius (further out at a sharp
/// fork: `LaneNetwork::stop_back`), the road's paint beyond the crosswalk
/// (`junction::mouths`). 0 where the street only runs on.
fn bare_end(roads: &RoadNetwork, net: &LaneNetwork, n: NodeId, seg: SegmentId) -> f32 {
    if !pad_node(roads, n) {
        return 0.0;
    }
    let lane_end = net.node_radius.get(n.0 as usize).copied().unwrap_or(4.0) + net.stop_back.get(&(n, seg)).copied().unwrap_or(0.0);
    mouths(roads, net, n).iter().find(|m| m.seg == seg).map_or(0.0, |m| (m.marks - lane_end).max(0.0))
}

/// How far along a bus lane its surfacing is cut into pieces, meters: each
/// its own shade, and short enough to follow the road's rise.
const BUS_LANE_PIECE: f32 = 6.0;
/// BUS LANE is lettered every this far, meters.
const BUS_LANE_WORDS: f32 = 85.0;

/// [r42-transit] The bus lanes (`Lane::bus`): red surfacing the width of the
/// lane, patched and worn gray where the wheels run, a solid white line
/// against the lane beside it that breaks up for the last stretch before a
/// junction (where cars may cross it to turn), and BUS LANE lettered along
/// it to be read by whoever drives in. From stop line to stop line, as the
/// other lane lines (`bare_end`), and left out under crosswalks.
fn bus_lanes(g: &mut Geometry, roads: &RoadNetwork, net: &LaneNetwork, heights: &[f32], inner: &[Vec<(f32, f32)>], cuts: &HashMap<u32, Vec<Cut>>, pal: &Palette) {
    if !net.has_bus_lanes {
        return;
    }
    use crate::color::mix;
    use crate::depth::BUS_LANE_Y;
    let red = mix([0.30, 0.055, 0.04], pal.asphalt, 0.18);
    let white = mul(pal.lane_marker, 1.15);
    for (id, lane) in net.lanes.iter().enumerate().filter(|(_, l)| l.bus) {
        let nd_sim::traffic::LaneKind::Road { segment, forward, .. } = lane.kind else { continue };
        let ends = roads.segment(segment);
        let (from, to) = if forward { (ends.a, ends.b) } else { (ends.b, ends.a) };
        let (start, stop) = (bare_end(roads, net, from, segment), lane.length - bare_end(roads, net, to, segment));
        if stop - start < 2.0 {
            continue;
        }
        let first = (g.part(Asphalt).positions.len(), g.part(Paint).positions.len());
        let none = Vec::new();
        let zebras = cuts.get(&segment.0).unwrap_or(&none);
        let on_zebra = |p: Vec2| zebras.iter().any(|k| k.near(p) && k.u(p).abs() < k.half + 0.4);
        let w = nd_sim::roads::LANE_WIDTH;
        let shade = |k: usize, salt: u64| (nd_sim::hash::mix(id as u64 * 7919 + k as u64, salt) % 1000) as f32 / 1000.0;
        let n = ((stop - start) / BUS_LANE_PIECE).ceil().max(1.0) as usize;
        let to_junction = net.ends_at_junction(id as nd_sim::traffic::LaneId);
        for k in 0..n {
            let along = |k: usize| start + (stop - start) * k as f32 / n as f32;
            let (s0, s1) = (along(k), along(k + 1));
            let ((a, d), (b, _)) = (lane.point_at(s0), lane.point_at(s1));
            if on_zebra(a) || on_zebra(b) || on_zebra((a + b) * 0.5) {
                continue;
            }
            let right = Vec2::new(-d.y, d.x);
            let coat = mix(mul(red, 0.82 + 0.30 * shade(k, 1)), pal.asphalt, 0.10 + 0.22 * shade(k / 3, 2));
            // Worn through to the asphalt along the two wheel paths, and
            // between them only soiled.
            let m = g.part(Asphalt);
            let strip = |m: &mut crate::mesh::MeshData, at: f32, wide: f32, c: [f32; 3]| m.ground_polygon(&[a + right * (at - wide * 0.5), b + right * (at - wide * 0.5), b + right * (at + wide * 0.5), a + right * (at + wide * 0.5)], BUS_LANE_Y, rgba(c));
            let worn = mix(coat, mul(pal.asphalt, 0.9), 0.30 + 0.30 * shade(k, 3));
            let half = w * 0.5 - 0.12;
            strip(m, -(half + 1.15) * 0.5, half - 1.15, coat);
            strip(m, -0.875, 0.55, worn);
            strip(m, 0.0, 1.2, mul(coat, 0.9));
            strip(m, 0.875, 0.55, worn);
            strip(m, (half + 1.15) * 0.5, half - 1.15, mul(coat, 0.86));
            // The line against the lane beside: solid, then broken.
            let broken = to_junction && stop - s1 < 50.0;
            if !broken || k % 2 == 0 {
                let edge = -w * 0.5;
                g.part(Paint).ground_polygon(&[a + right * (edge - 0.13), b + right * (edge - 0.13), b + right * (edge + 0.13), a + right * (edge + 0.13)], MARK_Y + 0.002, rgba(mul(white, 0.8 + 0.2 * shade(k, 4))));
            }
        }
        // The words, foot toward the driver, clear of the arrows' ground at
        // the stop line and of any crosswalk.
        let mut s = start + 6.0;
        while s + 11.0 < stop - if to_junction { 32.0 } else { 6.0 } {
            let (p, _) = lane.point_at(s + 5.5);
            if on_zebra(p) || on_zebra(lane.point_at(s).0) || on_zebra(lane.point_at(s + 11.0).0) {
                s += 6.0;
                continue;
            }
            road_word(g.part(Paint), lane, s, "BUS", rgba(white));
            road_word(g.part(Paint), lane, s + 6.2, "LANE", rgba(white));
            s += BUS_LANE_WORDS;
        }
        if !heights.is_empty() {
            let (sa, sb) = roads.segment_points(segment);
            let len = sa.distance(sb).max(1e-3);
            for (part, from) in [(Asphalt, first.0), (Paint, first.1)] {
                for p in g.part(part).positions[from..].iter_mut() {
                    let t = (Vec2::new(p[0], p[2]) - sa).dot(sb - sa) / (len * len);
                    p[1] += nd_sim::landscape::way_height(roads, heights, inner, segment, t);
                }
            }
        }
    }
}

/// `word` painted on `lane` with its foot `s` along it, letters stretched
/// along the road (4.4 m tall, 2.4 m across the word) as road lettering is.
fn road_word(m: &mut crate::mesh::MeshData, lane: &nd_sim::traffic::Lane, s: f32, word: &str, c: [f32; 4]) {
    const TALL: f32 = 4.4;
    const WIDE: f32 = 2.4;
    let cells = word.len() as f32 * 4.0 - 1.0;
    let (cw, ch) = (WIDE / cells, TALL / 5.0);
    let (foot, d) = lane.point_at(s);
    let right = Vec2::new(-d.y, d.x);
    for (i, ch8) in word.bytes().enumerate() {
        for (x0, y0, x1, y1) in crate::buildings::parts::glyph_rects(ch8) {
            let at = |x: u8, y: u8| foot + right * ((i as f32 * 4.0 + x as f32) * cw - WIDE * 0.5) + d * ((5 - y) as f32 * ch);
            m.ground_polygon(&[at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)], MARK_Y + 0.003, c);
        }
    }
}

/// One painted lane arrow whose foremost point is near `front`, pointing
/// along `d`, with heads for the movements in `arrows` (LEFT, STRAIGHT,
/// RIGHT bits). Right-hand traffic: left is the counter-clockwise side
/// seen from above, `(-d.y, d.x)` negated in sim coordinates (y south).
pub fn lane_arrow(m: &mut crate::mesh::MeshData, front: Vec2, d: Vec2, arrows: u8, y: f32, c: [f32; 4]) {
    use nd_sim::traffic::{LEFT, RIGHT, STRAIGHT};
    let right = Vec2::new(-d.y, d.x);
    let shaft = 0.4;
    let straight = arrows & STRAIGHT != 0;
    let head = |m: &mut crate::mesh::MeshData, base: Vec2, dir: Vec2, len: f32, half: f32| {
        let side = Vec2::new(-dir.y, dir.x);
        m.ground_polygon(&[base + side * half, base + dir * len, base - side * half], y, c);
    };
    // The shaft: up to the straight head, or ending where the turns leave.
    let start = front - d * 5.4;
    let end = if straight { front - d * 1.15 } else { front - d * 2.3 };
    m.ground_strip(&[start, end], shaft, y, c);
    if straight {
        head(m, front - d * 1.2, d, 1.2, 0.6);
    }
    for (bit, sgn) in [(LEFT, -1.0f32), (RIGHT, 1.0)] {
        if arrows & bit == 0 {
            continue;
        }
        // A branch off the shaft well behind the straight head, sweeping out
        // to the side and ending in a head that points across the lane
        // (and a little ahead): a turn, apart from the straight arrow.
        let side = right * sgn;
        let j = if straight { front - d * 3.6 } else { front - d * 2.5 };
        let elbow = j + d * 0.55 + side * 0.4;
        m.ground_strip(&[j - d * 0.1, elbow], shaft, y, c);
        let dir = (side + d * 0.2).normalize_or_zero();
        head(m, elbow - dir * 0.05, dir, 1.05, 0.5);
    }
}

/// Arrows painted along a lane every 45 m (none within 12 m of its ends),
/// pointing the way traffic runs: `forward` along the path.
pub(crate) fn travel_arrows(m: &mut crate::mesh::MeshData, path: &[Vec2], forward: bool, color: [f32; 4]) {
    let line = Polyline::new(path);
    let len = path_length(path);
    let mut s = 20.0;
    while s < len - 12.0 {
        let (p, d) = line.at(s);
        let d = if forward { d } else { -d };
        let side = Vec2::new(-d.y, d.x);
        let tail = p - d * 2.0;
        let tip = p + d * 2.2;
        m.ground_strip(&[tail, p + d * 0.9], 0.22, MARK_Y + 0.003, color);
        for sgn in [-1.0f32, 1.0] {
            m.ground_strip(&[p + d * 0.6 + side * sgn * 0.75, tip], 0.22, MARK_Y + 0.003, color);
        }
        s += 45.0;
    }
}

pub(super) fn dashes_along(mesh: &mut crate::mesh::MeshData, path: &[Vec2], width: f32, y: f32, dash: f32, gap: f32, color: [f32; 4]) {
    let line = Polyline::new(path);
    let len = path_length(path);
    let mut t = gap * 0.5;
    while t + dash <= len {
        let (a, _) = line.at(t);
        let (b, _) = line.at(t + dash);
        mesh.ground_strip(&[a, b], width, y, color);
        t += dash + gap;
    }
}
