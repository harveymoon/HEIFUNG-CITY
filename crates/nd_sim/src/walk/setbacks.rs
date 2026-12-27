//! Where crossings sit at a junction (how far back from the corner) and
//! where a long street gets a midblock crossing; also read by traffic and
//! the street meshes.

use super::*;

/// Widest half width of the streets at a node.
pub(super) fn widest(roads: &RoadNetwork, n: NodeId) -> f32 {
    roads.streets_at(n).map(|s| roads.segment(s).half_width()).fold(0.0, f32::max)
}

/// [interchange] How much further out than the junction's radius
/// (`node_radius`, `r`) the lanes of arm `seg` at `node` end, so cars stop
/// as far back from the painted stop line as at any junction: at a sharp
/// fork the crosswalk and stop line stand out past the rounded kerb
/// (`acute_setback`), and cars used to drive on to the junction's radius,
/// metres past the line. Zero for an ordinary arm, a roundabout, a ramp's
/// gore, the highway and its slip roads.
pub fn stop_back(roads: &RoadNetwork, node: NodeId, seg: SegmentId, r: f32) -> f32 {
    let s = roads.segment(seg);
    // [r47-small] At a level crossing every arm has a stop line of its own, and the radius is
    // the farthest of them.
    if let Some(stop) = crate::level_crossing::stop_on(roads, node, seg) {
        let junction = if roads.street_degree(node) >= 3 { widest(roads, node) + 1.0 } else { 0.0 };
        return stop.max(junction) - r;
    }
    if roads.street_degree(node) < 3 || s.fronts_nothing() || roads.ring_of_node(node).is_some() {
        return 0.0;
    }
    if roads.node(node).segments.iter().any(|&o| roads.segment(o).alive && roads.segment(o).is_motorway()) {
        return 0.0;
    }
    // The stop line (`nd_procgen::street_junction::mouths`) stands half a
    // metre past the crosswalk; an ordinary junction's lanes end 4 m in
    // from it.
    (crosswalk_setback(roads, node, seg) + CROSSWALK_HALF + 0.5 - r - 4.0).max(0.0)
}

/// A junction of three or more streets: its arms get crosswalks.
pub fn is_junction(roads: &RoadNetwork, n: NodeId) -> bool {
    roads.street_degree(n) >= 3
}

/// [r47-cross] The place of a junction's crosswalk over one of its arms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrosswalkPlace {
    /// The piece of street it lies on: the arm's own at the junction or, where the street comes
    /// in on a curve (laid in pieces of a few meters), one farther out.
    pub on: SegmentId,
    /// That piece's end toward the junction, and how far from there the crosswalk is, m.
    pub near: NodeId,
    pub back: f32,
    /// Its middle, and which way the street leads there, away from the junction.
    pub mid: Vec2,
    pub away: Vec2,
}

/// [r47-cross] Where the crosswalk over arm `seg` of junction `node` lies: `crosswalk_setback`
/// out along the street as it runs (`arm_line`). For everybody: who walks there, the paint and the curbs,
/// the walk lights, the drivers, whoever parks or stands beside it. (Each took it straight on
/// from the junction along the first piece. In Washington's curved streets 72 of 393 crosswalks
/// were painted more than 4 m from where people crossed, the farthest 29 m off and beside the
/// street, and people waited for the light out on the asphalt.)
pub fn crosswalk_place(roads: &RoadNetwork, node: NodeId, seg: SegmentId) -> CrosswalkPlace {
    let out = crosswalk_setback(roads, node, seg);
    let p = street_out(roads, node, seg).take_while(|p| p.start == 0.0 || p.start < out).last().expect("an arm has a first piece");
    let (back, away) = ((out - p.start).clamp(0.0, p.len), roads.away_dir(p.seg, p.near));
    CrosswalkPlace { on: p.seg, near: p.near, back, mid: roads.node(p.near).pos + away * back, away }
}

/// [r47-cross] The middle line of arm `seg` of junction `node`, from there out to well past its
/// crosswalk.
pub fn arm_line(roads: &RoadNetwork, node: NodeId, seg: SegmentId) -> Vec<Vec2> {
    let out = street_out(roads, node, seg).take_while(|p| p.start < MOUTH_MOST);
    std::iter::once(roads.node(node).pos).chain(out.map(|p| roads.node(p.far).pos)).collect()
}

/// How far out a junction's own ground is looked for, m (the farthest crosswalk stands 40 out).
const MOUTH_MOST: f32 = 60.0;

/// [r47-cross] The pieces that arm `seg` of junction `node` leads out over as one and the same
/// street: as wide, as high up, and not around a corner.
fn street_out(roads: &RoadNetwork, node: NodeId, seg: SegmentId) -> impl Iterator<Item = crate::roads::PieceOut> + '_ {
    let same = move |s: SegmentId| {
        let x = roads.segment(s);
        (x.half_width(), x.is_street() && !x.ring && !x.fronts_nothing(), x.bridge, x.viaduct, x.tunnel, x.ramp)
    };
    let me = same(seg);
    let mut last = None;
    roads.pieces_from(node, seg).take_while(move |p| {
        let away = roads.away_dir(p.seg, p.near);
        let goes_on = last.is_none_or(|d: Vec2| me.1 && same(p.seg) == me && d.dot(away) > 0.5);
        last = Some(away);
        goes_on
    })
}

/// [r47-cross] How far in from its end `end` street `seg` belongs to a junction, m: to the
/// middle of the crosswalk there, whether the junction is at that end itself or a few pieces
/// of a curve farther on (all of the piece, where the crosswalk lies beyond it; less than
/// nothing, where it lies just before). `None` with no junction there.
pub fn mouth_reach(roads: &RoadNetwork, seg: SegmentId, end: NodeId) -> Option<f32> {
    let me = roads.segment(seg);
    if !me.is_street() {
        return None;
    }
    let len = roads.node(me.a).pos.distance(roads.node(me.b).pos);
    if is_junction(roads, end) {
        return Some(crosswalk_setback(roads, end, seg).min(len));
    }
    let other = if me.a == end { me.b } else { me.a };
    let to = street_out(roads, other, seg).take_while(|p| p.start < len + MOUTH_MOST).find(|p| is_junction(roads, p.far))?;
    // (Is it the same street seen from there?)
    let between = to.start + to.len - len;
    let from = street_out(roads, to.far, to.seg).take_while(|p| p.start < between + 0.01).last()?;
    (from.near == end).then(|| (crosswalk_setback(roads, to.far, to.seg) - between).min(len))
}

/// How far out from junction `node` along the street `seg` the middle of the crosswalk
/// over it lies.
pub fn crosswalk_setback(roads: &RoadNetwork, node: NodeId, seg: SegmentId) -> f32 {
    let set = wanted_setback(roads, node, seg);
    // Between two junctions close together both move in.
    let Some(end) = street_out(roads, node, seg).take_while(|p| p.start < 2.0 * MOUTH_MOST).last() else { return set };
    let other = if is_junction(roads, end.far) { wanted_setback(roads, end.far, end.seg) } else { 0.0 };
    let room = (end.start + end.len) * 0.8;
    if set + other > room { set * room / (set + other) } else { set }
}

/// Where that crosswalk would lie with room for it.
fn wanted_setback(roads: &RoadNetwork, node: NodeId, seg: SegmentId) -> f32 {
    let w = widest(roads, node);
    let usual = if roads.ring_of_node(node).is_some() && roads.ring_of_segment(seg).is_none() { w + RING_CROSSWALK_BACK } else { w + CROSSWALK_BACK };
    let set = usual.max(acute_setback(roads, node, seg));
    // [r40-crossing] Never out on a level crossing's track.
    match clear_of_track(roads, node, seg) {
        Some(most) => set.min(most).max(w),
        None => set,
    }
}

/// [r46-tables] How far out from junction `node` its street `seg` lies level
/// with it: past the rounded corners, and past the crosswalk where it has one.
/// Where just two streets meet, as far as they lie on one another inside a sharp
/// bend (`bend_reach`). And across a track (`track_reach`).
pub fn level_reach(roads: &RoadNetwork, node: NodeId, seg: SegmentId) -> f32 {
    let track = track_reach(roads, node, seg);
    if !is_junction(roads, node) {
        return bend_reach(roads, node, seg).max(track);
    }
    let corner = widest(roads, node) + CORNER_TANGENT_MAX;
    // (Around a sharp corner the lesser street lies on the greater one.)
    let crosswalk = if roads.ring_of_node(node).is_some() { 0.0 } else { crosswalk_setback(roads, node, seg) + CROSSWALK_HALF };
    corner.max(crosswalk).max(track).min(LEVEL_REACH_MAX)
}

/// The farthest a junction's level ground goes, m.
const LEVEL_REACH_MAX: f32 = 20.0;

/// A street that turns by less than this many degrees climbs on around the bend.
const SHARP_BEND: f32 = 60.0;

/// [r46-tables] How far back from a sharp bend at `node`, where the street `seg`
/// just goes on as another, its lanes lie on that one's: to where the inner edges
/// of the two cross. One surface has to be both there. Each went on at its own
/// height instead, so on a hill whoever took the inside of the bend stood up to
/// 2.4 m higher or lower from one step to the next, and up to a meter in the
/// asphalt or over it before.
fn bend_reach(roads: &RoadNetwork, node: NodeId, seg: SegmentId) -> f32 {
    let mut streets = roads.streets_at(node);
    let (Some(a), Some(b), None) = (streets.next(), streets.next(), streets.next()) else { return 0.0 };
    // (A highway, a ramp and a roundabout are laid by rules of their own, and a
    // bore runs straight.)
    let town = |s: SegmentId| !roads.segment(s).fronts_nothing() && !roads.segment(s).ring && !roads.segment(s).tunnel;
    if ![a, b].contains(&seg) || !town(a) || !town(b) {
        return 0.0;
    }
    let other = if a == seg { b } else { a };
    let (out, on) = (roads.away_dir(seg, node), roads.away_dir(other, node));
    let (cos, sin) = (out.dot(on), out.perp_dot(on).abs());
    if cos <= -SHARP_BEND.to_radians().cos() {
        return 0.0;
    }
    // (Between two turns right back on itself it has to climb somewhere.)
    let (a, b) = roads.segment_points(seg);
    let most = (a.distance(b) / 3.0).max(LEVEL_REACH_MAX);
    ((roads.segment(other).half_width() + roads.segment(seg).half_width() * cos) / sin.max(0.05)).clamp(0.0, most)
}

/// [r47-small] How far from the level crossing at `node` its street `seg` lies level with
/// the track: past the ballast, which may lie across it at a slant, and past the stop
/// line. (On a hill it climbed on across the rails: they lay up to 0.8 m deep in the
/// asphalt on one side and half a meter over it on the other.)
fn track_reach(roads: &RoadNetwork, node: NodeId, seg: SegmentId) -> f32 {
    use crate::level_crossing::{rail_dir_at, rail_half_at, stop_on};
    let s = roads.segment(seg);
    let (Some(rail), Some(stop)) = (rail_dir_at(roads, node), stop_on(roads, node, seg)) else { return 0.0 };
    if !s.is_street() || s.fronts_nothing() || s.ring {
        return 0.0;
    }
    let out = roads.away_dir(seg, node);
    let ballast = (rail_half_at(roads, node) + s.corridor_half_width() * out.dot(rail).abs()) / out.perp_dot(rail).abs().max(0.35);
    ballast.max(stop + 1.5).min(LEVEL_REACH_MAX)
}

/// [r40-crossing] (BH40-1) How far from junction `node` the crosswalk
/// across `seg` may lie, where the street comes to a level crossing: its
/// nearest corner half a metre clear of the band walkers keep off while
/// the crossing is shut (`level_crossing::walk_band`). A junction just past
/// a crossing on the island city (the street meeting the track at an angle,
/// the crosswalk set out past the acute corner) laid it with one end on the
/// track: a walker stopped there by the closed crossing stood in a lorry's
/// lane, and the lorry, the crossing and a train waited on each other for
/// days. `None` where the far end is no level crossing.
fn clear_of_track(roads: &RoadNetwork, node: NodeId, seg: SegmentId) -> Option<f32> {
    let end = street_out(roads, node, seg).take_while(|p| p.start < MOUTH_MOST).last()?;
    let (s, far, len) = (roads.segment(seg), end.far, end.start + end.len);
    let rail = crate::level_crossing::rail_dir_at(roads, far)?;
    let d = roads.away_dir(end.seg, end.near);
    let n = Vec2::new(-rail.y, rail.x);
    // Its ends are on the pavements (`walk::build`), its width along the street.
    let across = s.half_width() + SIDEWALK * 0.55;
    let side = Vec2::new(-d.y, d.x);
    let dn = d.dot(n).abs().max(0.2);
    Some(len - (crate::level_crossing::walk_band(roads, far) + 0.5 + across * side.dot(n).abs()) / dn - CROSSWALK_HALF)
}

/// [r45-crew] Over how many meters along the narrower of two streets that go on
/// into one another its curb comes in from the wider one's, `dw` farther out
/// (`nd_procgen::street`).
pub fn curb_taper(dw: f32) -> f32 {
    (dw * 2.0).clamp(4.0, 14.0)
}

/// [r45-crew] How far back from `node`, where `seg` goes on into one other
/// street, its sidewalks end: where that street is wider, as far as the curb
/// takes to come in (`curb_taper`), so whoever walks there goes along the curb.
/// They walked as far as the joint and out from there, on the road.
pub(super) fn taper_setback(roads: &RoadNetwork, node: NodeId, seg: SegmentId) -> f32 {
    let me = roads.segment(seg);
    let mut others = roads.node(node).segments.iter().copied().filter(|&s| s != seg && roads.segment(s).alive);
    let (Some(other), None) = (others.next(), others.next()) else { return 0.0 };
    let on = roads.segment(other);
    let dw = on.half_width() - me.half_width();
    if dw <= 0.5 || !on.is_street() || on.fronts_nothing() || me.fronts_nothing() || roads.away_dir(seg, node).dot(roads.away_dir(other, node)) >= -0.5 {
        return 0.0;
    }
    curb_taper(dw)
}

/// [review] Where `seg` makes a sharp corner (under about 80 degrees) with
/// a neighbouring street at `node`, the two kerb lines meet far out from
/// the node and the rounded kerb (`nd_procgen::street`, radius 3 to 6 m)
/// begins further out still. A zebra at the usual set-back ended on the
/// asphalt between the two arms, with no kerb to drop and the pavement's
/// end in the other street. Out to where it meets the corner's kerb.
pub(super) fn acute_setback(roads: &RoadNetwork, node: NodeId, seg: SegmentId) -> f32 {
    let me = roads.segment(seg);
    let (d1, h1) = (roads.away_dir(seg, node), me.half_width());
    let long = |s: SegmentId| {
        let (a, b) = roads.segment_points(s);
        a.distance(b)
    };
    let sharp = |theta: f32| (0.05..80f32.to_radians()).contains(&theta);
    let usual = widest(roads, node) + CROSSWALK_BACK;
    let mut need: f32 = 0.0;
    for &s in &roads.node(node).segments {
        let o = roads.segment(s);
        if s == seg || !o.alive || !o.is_street() {
            continue;
        }
        let d2 = roads.away_dir(s, node);
        let cos = d1.dot(d2).clamp(-1.0, 1.0);
        let theta = cos.acos();
        let h2 = o.half_width();
        // The rounded kerb's run along the arm past that point (a sharp
        // fork's nose is rounded tightly, `CORNER_TANGENT_MAX`): the zebra
        // lies past it, on the straight kerb, where the kerb drops square
        // across it ([road-polish]: it used to sit half on the curve, whose
        // kerb then stood full height across one corner of the zebra).
        let past = |meet: f32, theta: f32| {
            let r = (0.6 * h1.min(h2)).clamp(3.0, 6.0);
            meet + (r * ((std::f32::consts::PI - theta) * 0.5).tan()).min(CORNER_TANGENT_MAX) + CROSSWALK_HALF + 0.3
        };
        // Along `seg`, where its curb line meets the neighbor's (and along the neighbor).
        let (straight, theirs) = if sharp(theta) { (past((h2 + h1 * cos) / theta.sin(), theta), (h1 + h2 * cos) / theta.sin() + CORNER_TANGENT_MAX) } else { (0.0, usual) };
        // [r47-cross] Where one of the two bends before that, as they really run: a street that
        // leaves square and then bends to one side has a sharp corner there too.
        let bends = long(seg) < straight.max(usual) || long(s) < theirs;
        let parted = if bends { streets_part(roads, node, (seg, h1), (s, h2)) } else { None };
        need = need.max(match parted {
            Some((at, theta)) if sharp(theta) => past(at, theta),
            Some((at, _)) => at + CROSSWALK_BACK,
            None => straight,
        });
    }
    need
}

/// [r47-cross] How far out from junction `node` the curb line of arm `me` on the side of arm
/// `other` comes clear of that street, each with its half width, and at what angle the two run
/// there: a street that leaves at a sharp angle and curves away is soon clear of the other one,
/// one that goes along beside it is not. `None` where they do not part, or do not bend.
fn streets_part(roads: &RoadNetwork, node: NodeId, me: (SegmentId, f32), other: (SegmentId, f32)) -> Option<(f32, f32)> {
    let line = |s: SegmentId| -> Vec<Vec2> {
        let out = street_out(roads, node, s).take_while(|p| p.start < 2.0 * MOUTH_MOST);
        std::iter::once(roads.node(node).pos).chain(out.map(|p| roads.node(p.far).pos)).collect()
    };
    let (mine, theirs) = (line(me.0), line(other.0));
    if mine.len() == 2 && theirs.len() == 2 {
        return None;
    }
    let side = roads.away_dir(me.0, node).perp_dot(roads.away_dir(other.0, node)).signum();
    // How far the point `at` of my curb line lies from their middle line, on my side of
    // it (or out beyond the junction, where that street does not go), and the way that line
    // runs there.
    let clear = |at: Vec2| {
        let near = |w: &[Vec2]| geom::project_on_segment(at, w[0], w[1]);
        let w = theirs.windows(2).min_by(|x, y| near(x).1.distance(at).total_cmp(&near(y).1.distance(at)))?;
        let ((t, q), d) = (near(w), (w[1] - w[0]).normalize_or_zero());
        let beyond = t <= 0.0 && w[0] == theirs[0];
        Some((if beyond { q.distance(at) } else { q.distance(at).copysign(d.perp_dot(at - w[0]) * -side) }, d))
    };
    let mut gone = 0.0;
    for w in mine.windows(2) {
        let (long, d) = (w[0].distance(w[1]), (w[1] - w[0]).normalize_or_zero());
        let mut on = 0.0;
        while on < long {
            let (off, their) = clear(w[0] + d * on + d.perp() * side * me.1)?;
            if off >= other.1 {
                return Some((gone + on, d.dot(their).clamp(-1.0, 1.0).acos().max(0.05)));
            }
            // (No nearer than what is missing, however they run.)
            on += (other.1 - off).max(0.05);
        }
        gone += long;
        if gone > MOUTH_MOST {
            break;
        }
    }
    None
}

/// [r27-crossings] The mid-block crosswalks the player placed
/// (`Crosswalks::placed`), on the streets as laid now: (street, where along
/// it, 0..1). A placed one with no walkable street under it (the street was
/// taken away or moved off) is left out until a street is there again.
pub fn placed_crossings(roads: &RoadNetwork, placed: &[crate::junctions::PlacedCrossing]) -> Vec<(SegmentId, f32)> {
    let mut out: Vec<(SegmentId, f32)> = Vec::new();
    for p in placed {
        let Some((sid, _, _)) = roads.nearest_street(p.at) else { continue };
        let seg = roads.segment(sid);
        if !seg.walkable() || seg.viaduct || seg.bridge || seg.tunnel {
            continue;
        }
        let (a, b) = roads.segment_points(sid);
        let len = a.distance(b).max(1e-3);
        let (t, q) = crate::geom::project_on_segment(p.at, a, b);
        if q.distance(p.at) > seg.half_width() + 1.0 || ((b - a) / len).dot(p.dir).abs() < 0.7 {
            continue;
        }
        let t = t.clamp(0.05, 0.95);
        // [r47-cross] (Nor between a junction and its own crosswalk.)
        let within = |n: NodeId, on: f32| mouth_reach(roads, sid, n).is_some_and(|m| on < m);
        if within(seg.a, t * len) || within(seg.b, (1.0 - t) * len) {
            continue;
        }
        if !out.iter().any(|&(s, u)| s == sid && (u - t).abs() * len < 3.0) {
            out.push((sid, t));
        }
    }
    out
}

/// [r27-crossings] Where the automatic mid-block zebras of an older save
/// were (about every `MIDBLOCK_EVERY` m on a run over `MIDBLOCK_MIN` m):
/// only to take them away on load (`World::remove_auto_midblock`), keeping
/// those the player had set up. New streets get none.
///
/// Mid-block zebras on long runs of street, as `(segment, t from a to b)`.
/// A run is a chain of street segments through plain bends (nodes where
/// two streets and nothing else meet); highways get none, and nor do
/// tunnels: nobody crosses a carriageway in the bore, they walk to a portal
/// or a junction (a zebra there was also drawn on the surface above).
/// [r4-flags-look] (flag day 3 at (974,417)) Nor out on a raised deck or a
/// bridge: a zebra painted over the highway on an overpass's span led
/// nowhere (nothing fronts a deck); the run's zebra that would fall there
/// is left out.
pub fn legacy_midblock_crossings(roads: &RoadNetwork) -> Vec<(SegmentId, f32)> {
    let plain = |n: NodeId| roads.node(n).segments.iter().filter(|&&s| roads.segment(s).alive).count() == 2 && roads.street_degree(n) == 2;
    let ok = |s: SegmentId| {
        let sg = roads.segment(s);
        sg.alive && sg.is_street() && !sg.fronts_nothing()
    };
    let mut seen = vec![false; roads.segments.len()];
    let mut out = Vec::new();
    for (sid, _) in roads.alive_segments() {
        if seen[sid.0 as usize] || !ok(sid) {
            continue;
        }
        // Back to the start of the run.
        let (mut first, mut from) = (sid, roads.segment(sid).a);
        for _ in 0..roads.segments.len() {
            if !plain(from) {
                break;
            }
            let Some(o) = roads.node(from).segments.iter().copied().find(|&s| s != first && roads.segment(s).alive) else { break };
            if o == sid || !ok(o) {
                break;
            }
            let os = roads.segment(o);
            from = if os.a == from { os.b } else { os.a };
            first = o;
        }
        // Forward along it.
        let mut chain: Vec<(SegmentId, bool, f32)> = Vec::new();
        let mut cur = first;
        loop {
            if seen[cur.0 as usize] {
                break;
            }
            seen[cur.0 as usize] = true;
            let s = roads.segment(cur);
            let (pa, pb) = roads.segment_points(cur);
            let fwd = s.a == from;
            chain.push((cur, fwd, pa.distance(pb)));
            let to = if fwd { s.b } else { s.a };
            if !plain(to) {
                break;
            }
            let Some(next) = roads.node(to).segments.iter().copied().find(|&x| x != cur && roads.segment(x).alive) else { break };
            if !ok(next) {
                break;
            }
            cur = next;
            from = to;
        }
        let total: f32 = chain.iter().map(|c| c.2).sum();
        if total < MIDBLOCK_MIN {
            continue;
        }
        let k = ((total / MIDBLOCK_EVERY).round() as usize).saturating_sub(1).max(1);
        for j in 1..=k {
            let target = total * j as f32 / (k + 1) as f32;
            let mut acc = 0.0;
            for &(s, fwd, len) in &chain {
                if acc + len >= target {
                    let sg = roads.segment(s);
                    if !(sg.viaduct || sg.bridge) {
                        let u = ((target - acc) / len.max(1e-3)).clamp(0.05, 0.95);
                        out.push((s, if fwd { u } else { 1.0 - u }));
                    }
                    break;
                }
                acc += len;
            }
        }
    }
    out
}
