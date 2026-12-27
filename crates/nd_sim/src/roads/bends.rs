//! [r46-bends] The curve a road takes around its corners. The player draws from point to
//! point, and a road cannot turn on a point. (Harvey 2026-12-26: "all of these hairpin
//! turns were unintentional. it did it in the road building tool, it should prevent
//! streets from making these super sharp turns". It did: a corner on another road, a
//! corner with a short leg and one of more than 149 degrees were laid as clicked, and
//! the curve of the others was a fraction of its radius in the middle.)
//!
//! `around_corners` lays every corner on an arc of the road's own turning radius, down to
//! `TIGHTEST` of it where there is no room for more: inside the corner up to a right
//! angle, and past that as a loop with its far side at the corner, so a road drawn back
//! the way it came swings wide and comes back beside itself. Two corners too close to
//! each other for two arcs become one. What cannot turn in the room there is says so
//! (`TooSharp`) and is not laid. `corners_again` is the way back: the corner a finished
//! arc was laid around, for the Edit tool to take hold of.

use super::{RoadKind, WaySpec, END_SNAP_RADIUS, WELD_RADIUS};
use crate::Vec2;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// A road drawn straight may turn by this much (radians, about 20 degrees) on a point.
pub const KINK: f32 = 0.35;
/// And by this much off the way another comes to it at its end: that may turn as far too.
const AHEAD: f32 = 0.5 * KINK;
/// The tightest a road turns, of its turning radius.
pub const TIGHTEST: f32 = 0.75;
/// The most a road turns on a point where it meets another road: 120 degrees.
const AT_JUNCTION: f32 = 2.0 / 3.0 * PI;
/// Two roads that end at one point about square to each other (60 to 105 degrees) meet at
/// a street corner; any other way, the one goes on from the other in a curve.
pub const STREET_CORNER: std::ops::RangeInclusive<f32> = 1.05..=1.83;
/// How far a road is straight before a junction where there is room for that, m.
const STRAIGHT: f32 = 8.0;
/// The pieces of an arc turn by this much each (radians), or are this long (m).
const PIECE: (f32, f32) = (0.26, 4.2);
/// Two stretches of one road side by side are this far apart at least, edge to edge, m.
const BESIDE: f32 = 1.0;
/// One of them over the other clears it by this much, m.
const OVER: f32 = 5.0;

/// The radius a road turns on, by what it is: a path 5 m, a two-lane street 16 m, an
/// avenue 24 m, up to 40 m for the widest; a road for cars only at least 24 m, since it
/// is driven fast. Track has curves of its own (`rail::track`).
pub fn turning_radius(spec: WaySpec) -> f32 {
    match spec.kind {
        RoadKind::Path => 5.0,
        RoadKind::Rail => 0.0,
        RoadKind::Street => {
            let r = (8.0 + 4.0 * spec.lanes() as f32).clamp(14.0, 40.0);
            if spec.laying().motorway { r.max(24.0) } else { r }
        }
    }
}

/// A road as it is drawn.
#[derive(Clone, Copy, Debug, Default)]
pub struct Drawn<'a> {
    pub points: &'a [Vec2],
    /// One level per point, or none: at grade.
    pub levels: &'a [f32],
    /// The points on another road, where a junction forms: they stay where they are.
    pub joined: &'a [bool],
    /// Where it goes on from another road's end: which way that road comes to its first
    /// point, and goes on from its last.
    pub heading: [Option<Vec2>; 2],
}

/// Where a road cannot turn as drawn, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct TooSharp {
    pub at: Vec2,
    pub why: String,
}

/// A road with its corners on arcs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curved {
    pub points: Vec<Vec2>,
    /// As many as points, or none.
    pub levels: Vec<f32>,
    /// It cannot be laid: the points are as drawn.
    pub too_sharp: Option<TooSharp>,
}

#[derive(Clone, Copy, Debug)]
struct Corner {
    at: Vec2,
    level: f32,
    joined: bool,
}

/// Why the corners cannot be laid as they are.
enum Clash {
    /// The leg after this corner is too short for the arcs at its ends.
    Leg(usize),
    /// This corner, on another road, is too sharp.
    Junction(usize),
}

/// How far `v` turns from `u`, radians, one way positive and the other negative.
pub fn turn(u: Vec2, v: Vec2) -> f32 {
    u.perp_dot(v).atan2(u.dot(v))
}

/// Does a road turn more tightly than it may where it bends by `bend` between two pieces so
/// long? (Their mean over the bend is the radius it turns on.)
fn tight(pieces: (f32, f32), bend: f32, radius: f32) -> bool {
    bend.abs() > 0.05 && 0.5 * (pieces.0 + pieces.1) < 0.9 * TIGHTEST * radius * bend.abs()
}

/// Is there no room for a slight turn on a point? The pieces of road to both sides of it, and
/// whether an arc begins at the end of each: that turns there as well.
fn squeezed(pieces: [(f32, bool); 2], bend: f32, radius: f32) -> bool {
    tight((pieces[0].0, pieces[1].0), bend, radius) || bend.abs() > AHEAD && pieces.iter().any(|(len, arc)| *arc && *len < 1.0)
}

/// How much of each leg the arc around a corner takes, of its radius.
fn tangent(turn: f32) -> f32 {
    (turn.abs().min(FRAC_PI_2) * 0.5).tan()
}

/// An arc that goes on from `from` straight ahead and ends heading straight for a target.
struct Arc {
    middle: Vec2,
    radius: f32,
    from: Vec2,
    to: Vec2,
    /// How far it goes around, radians, with the sign of its turn.
    sweep: f32,
}

impl Arc {
    /// None where the target is inside of it.
    fn toward(from: Vec2, heading: Vec2, radius: f32, side: f32, target: Vec2) -> Option<Arc> {
        let middle = from + heading.perp() * (side * radius);
        let off = target - middle;
        let d = off.length();
        if d < radius * 1.001 {
            return None;
        }
        let to = middle + Vec2::from_angle(-side * (radius / d).acos()).rotate(off / d) * radius;
        let sweep = side * (side * turn(from - middle, to - middle)).rem_euclid(TAU);
        Some(Arc { middle, radius, from, to, sweep })
    }

    /// Its points, both ends included, each on it.
    fn points(&self) -> Vec<Vec2> {
        let step = (PIECE.1 / self.radius).clamp(PIECE.0, KINK * 0.95);
        // (An even number, so that one point is its middle, where its corner's level is.)
        let n = 2 * (0.5 * self.sweep.abs() / step).ceil().max(1.0) as usize;
        let out = self.from - self.middle;
        let mut points: Vec<Vec2> = (0..=n).map(|k| self.middle + Vec2::from_angle(self.sweep * k as f32 / n as f32).rotate(out)).collect();
        (points[0], points[n]) = (self.from, self.to);
        points
    }
}

/// A line being laid, with the levels at some of its places.
#[derive(Default)]
struct Line {
    points: Vec<Vec2>,
    length: f32,
    marks: Vec<(f32, f32)>,
}

impl Line {
    fn push(&mut self, p: Vec2) {
        let on = self.points.last().map_or(0.0, |l| l.distance(p));
        if self.points.is_empty() || on > 0.05 {
            self.length += on;
            self.points.push(p);
        }
    }

    fn corner(&mut self, c: &Corner) {
        self.push(c.at);
        self.marks.push((self.length, c.level));
    }

    /// An arc's level is its corner's in the middle of it.
    fn arc(&mut self, points: Vec<Vec2>, level: Option<f32>) {
        points[..1].iter().for_each(|p| self.push(*p));
        let from = self.length;
        points[1..].iter().for_each(|p| self.push(*p));
        self.marks.extend(level.map(|l| (0.5 * (from + self.length), l)));
    }

    fn levels(&self) -> Vec<f32> {
        let mut along = 0.0;
        (0..self.points.len())
            .map(|k| {
                along += if k > 0 { self.points[k].distance(self.points[k - 1]) } else { 0.0 };
                let next = self.marks.iter().position(|m| m.0 >= along).unwrap_or(self.marks.len() - 1);
                let ((s0, a), (s1, b)) = (self.marks[next.saturating_sub(1)], self.marks[next]);
                if s1 - s0 > 1e-3 { a + (b - a) * ((along - s0) / (s1 - s0)).clamp(0.0, 1.0) } else { b }
            })
            .collect()
    }
}

/// The room the corners of a road have for their arcs.
struct Room {
    radius: f32,
    legs: Vec<f32>,
    /// How far the road turns at each corner: 0 at its ends, and where it is on another road.
    turns: Vec<f32>,
    /// How much of the legs at each corner its arc takes, of its radius: nothing where the
    /// road turns on a point, on another road or by a slight turn with room enough.
    needs: Vec<f32>,
}

impl Room {
    fn new(c: &[Corner], heading: [Option<Vec2>; 2], radius: f32) -> Result<Room, Clash> {
        let last = c.len() - 1;
        let dir = |k: usize| (c[k + 1].at - c[k].at).normalize_or_zero();
        let mut turns = vec![0.0; last + 1];
        for k in 1..last {
            let t = turn(dir(k - 1), dir(k));
            if !c[k].joined {
                turns[k] = t;
            } else if t.abs() > AT_JUNCTION {
                return Err(Clash::Junction(k));
            }
        }
        let mut needs: Vec<f32> = turns.iter().map(|t| if t.abs() > KINK { tangent(*t) } else { 0.0 }).collect();
        // (The arc from the end of another road begins there, not before it.)
        let end = |t: f32| if t.abs() > AHEAD { t.abs().min(FRAC_PI_2).sin() } else { 0.0 };
        needs[0] = heading[0].map_or(0.0, |h| end(turn(h, dir(0))));
        needs[last] = heading[1].map_or(0.0, |h| end(turn(dir(last - 1), h)));
        let legs = (0..last).map(|k| c[k].at.distance(c[k + 1].at)).collect();
        let mut room = Room { radius, legs, turns, needs };
        // A slight turn squeezed in between two curves is laid on an arc too, and may squeeze
        // the next.
        loop {
            let mut more = false;
            for k in 1..last {
                let pieces = [(k - 1, k - 1), (k, k + 1)].map(|(leg, far)| (room.left(leg, far), room.needs[far] > 0.0));
                if room.needs[k] == 0.0 && squeezed(pieces, room.turns[k], radius) {
                    room.needs[k] = tangent(room.turns[k]);
                    more = true;
                }
            }
            if !more {
                return Ok(room);
            }
        }
    }

    /// How much of a leg the arc at its `far` end leaves, at its tightest.
    fn left(&self, leg: usize, far: usize) -> f32 {
        self.legs[leg] - TIGHTEST * self.radius * self.needs[far]
    }

    /// How much of a leg the slight turn on a point at its end `k` keeps clear of an arc.
    fn kept(&self, leg: usize, k: usize) -> f32 {
        if self.needs[k] > 0.0 || self.turns[k] == 0.0 {
            return 0.0;
        }
        let (far, other, beyond) = if k == leg { (k + 1, leg.wrapping_sub(1), k.wrapping_sub(1)) } else { (leg, leg + 1, k + 1) };
        // (Both legs together, half of it on each where they are that long.)
        let both = 1.85 * TIGHTEST * self.radius * self.turns[k].abs();
        self.left(leg, far).min((both - self.left(other, beyond)).max(0.5 * both)).max(0.0)
    }
}

/// Lay the corners with arcs of about `radius`.
fn lay(c: &[Corner], heading: [Option<Vec2>; 2], radius: f32) -> Result<Line, Clash> {
    let last = c.len() - 1;
    let room = Room::new(c, heading, radius)?;
    let need = |k: usize| room.needs[k] + room.needs[k + 1];
    // The leg that is shortest of all for its arcs.
    let short = |k: usize| TIGHTEST * radius * need(k) - 1.03 * room.legs[k];
    let of = |k: usize| need(k) / room.legs[k].max(0.01);
    if let Some(k) = (0..last).filter(|&k| short(k) > 0.05).max_by(|&a, &b| of(a).total_cmp(&of(b))) {
        return Err(Clash::Leg(k));
    }
    // Each arc as wide as its legs have room for, and straight before a junction.
    let fixed = |k: usize| k == 0 || k == last || c[k].joined;
    let widest = |k: usize| {
        let len = room.legs[k];
        let straight = if fixed(k) || fixed(k + 1) { STRAIGHT.min(0.3 * len) } else { 0.0 };
        (len - straight - room.kept(k, k) - room.kept(k, k + 1)) / (radius * need(k)).max(1e-3)
    };
    let radii: Vec<f32> = (0..=last)
        .map(|k| {
            let room = [k.checked_sub(1), Some(k).filter(|&k| k < last)].into_iter().flatten().map(widest).fold(1.0, f32::min);
            radius * room.max(TIGHTEST)
        })
        .collect();
    walk(c, heading, &room, &radii).or_else(|_| walk(c, heading, &room, &vec![radius * TIGHTEST; last + 1])).map_err(Clash::Leg)
}

/// Go along the corners and lay each on its arc, or on its point. The number of the leg
/// that has no room for one.
fn walk(c: &[Corner], heading: [Option<Vec2>; 2], room: &Room, radii: &[f32]) -> Result<Line, usize> {
    let last = c.len() - 1;
    let arc = |k: usize, t: f32| k < last && !c[k].joined && t.abs() > if room.needs[k] > 0.0 { 0.05 } else { KINK };
    // Where the road goes on from another, an arc from there: at the far end seen from it,
    // toward where the road comes from, which is known once it is laid up to there.
    let mut from = c[last - 1].at;
    for _ in 0..10 {
        let away = |k: usize, h: Vec2, to: Vec2| {
            let t = turn(h, to - c[k].at);
            (t.abs() > AHEAD).then(|| Arc::toward(c[k].at, h, radii[k], t.signum(), to).ok_or(if k == 0 { 0 } else { last - 1 })).transpose()
        };
        let tail = heading[1].map_or(Ok(None), |h| away(last, -h, from))?;
        let target = |k: usize| if k < last { c[k].at } else { tail.as_ref().map_or(c[last].at, |a| a.to) };
        // How far the road goes straight on from a corner, and whether to the next one's arc.
        let on = |k: usize| {
            let (here, next) = (c[k].at, target(k + 1));
            let t = if k + 1 < last { turn(next - here, target(k + 2) - next) } else { 0.0 };
            if arc(k + 1, t) { (here.distance(next) - radii[k + 1] * tangent(t), true) } else { (here.distance(next), false) }
        };
        let mut line = Line::default();
        line.corner(&c[0]);
        let mut at = c[0].at;
        if let Some(head) = heading[0].map_or(Ok(None), |h| away(0, h, target(1)))? {
            line.arc(head.points(), None);
            at = head.to;
        }
        for k in 1..last {
            let (u, v) = ((c[k].at - at).normalize_or_zero(), (target(k + 1) - c[k].at).normalize_or_zero());
            let t = turn(u, v);
            // (A slight turn is one on a point, unless it is squeezed in between two curves.)
            if c[k].joined || !arc(k, t) && !squeezed([(at.distance(c[k].at), at != c[k - 1].at), on(k)], t, room.radius) {
                line.corner(&c[k]);
                at = c[k].at;
                continue;
            }
            let (room, takes) = (at.distance(c[k].at), radii[k] * tangent(t));
            if (c[k].at - at).dot(c[k].at - c[k - 1].at) <= 0.0 || takes > 1.03 * room + 0.05 {
                return Err(k - 1);
            }
            let arc = Arc::toward(c[k].at - u * takes.min(room), u, radii[k], t.signum(), target(k + 1)).ok_or(k)?;
            line.arc(arc.points(), Some(c[k].level));
            at = arc.to;
        }
        if (target(last) - at).dot(target(last) - c[last - 1].at) < 0.0 {
            return Err(last - 1);
        }
        if let Some(tail) = &tail {
            line.arc(tail.points().into_iter().rev().collect(), None);
        }
        line.corner(&c[last]);
        if heading[1].is_none() || at.distance(from) < 0.05 {
            return Ok(line);
        }
        from = at;
    }
    Err(last - 1)
}

/// Two corners with too short a leg between them made one. False where both have to stay.
fn merge(c: &mut Vec<Corner>, k: usize) -> bool {
    let last = c.len() - 1;
    let free = |i: usize| i > 0 && i < last && !c[i].joined;
    if !free(k) || !free(k + 1) {
        let one = [k, k + 1].into_iter().find(|&i| free(i));
        one.map(|i| c.remove(i));
        return one.is_some();
    }
    let (p, a, b, q) = (c[k - 1].at, c[k].at, c[k + 1].at, c[k + 2].at);
    let (u, m, v) = ((a - p).normalize_or_zero(), (b - a).normalize_or_zero(), (q - b).normalize_or_zero());
    let (s, t) = (turn(u, m), turn(m, v));
    let at = if s * t > 0.0 {
        // On around: at the corner of the two legs beside it; or, turning back, as far
        // out as the road got.
        if (s + t).abs() < 2.6 { a + u * ((b - a).perp_dot(v) / u.perp_dot(v)).max(0.0) } else { a + u * (b - a).dot(u).max(0.0) }
    } else if s.abs().min(t.abs()) < KINK && s.abs().max(t.abs()) > KINK {
        // A slight turn the other way just beside a corner.
        if s.abs() < t.abs() { b } else { a }
    } else {
        a.midpoint(b)
    };
    c[k] = Corner { at, level: 0.5 * (c[k].level + c[k + 1].level), joined: false };
    c.remove(k + 1);
    true
}

/// Points right on the one before them, but for the ends and those on other roads. (The
/// short piece between two curves of a finished road stays: it goes on straight there.)
fn tidy(c: &mut Vec<Corner>) {
    let mut k = 0;
    while k + 1 < c.len() {
        let last = c.len() - 1;
        let free = |i: usize| i > 0 && i < last && !c[i].joined;
        let bend = |i: usize| if i > 0 && i < last { turn(c[i].at - c[i - 1].at, c[i + 1].at - c[i].at).abs() } else { 0.0 };
        let apart = c[k].at.distance(c[k + 1].at);
        let twice = apart < 0.05 || apart < 1.0 && bend(k).max(bend(k + 1)) > KINK;
        match twice.then(|| [k + 1, k].into_iter().find(|&i| free(i))).flatten() {
            Some(i) => { c.remove(i); }
            None => k += 1,
        }
    }
}

/// Does a line turn by no more than a road may on a point, but for its corners on others?
fn smooth(line: &[Vec2], on_roads: &[Vec2]) -> bool {
    line.windows(3).all(|p| turn(p[1] - p[0], p[2] - p[1]).abs() < KINK + 0.01 || on_roads.contains(&p[1]))
}

/// Where a loop is to begin for it to come back there straight ahead: around a corner of
/// more than a right angle it swings off the leg it began on. `next`: its first corner. None
/// where it does come back straight.
fn begins(line: &[Vec2], next: Vec2) -> Option<Vec2> {
    let (from, at, to) = (line[line.len() - 2], line[0], line[1]);
    (turn(at - from, to - at).abs() > 0.02).then(|| from.midpoint(next + (from - next).normalize_or_zero() * to.distance(next)))
}

/// Where a road runs beside or over itself with no room for both, m apart being `width`.
fn into_itself(points: &[Vec2], levels: &[f32], width: f32) -> Option<Vec2> {
    let length: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    // (Ends as near as this become one place in the city.)
    let closed = points.first().zip(points.last()).is_some_and(|(a, b)| a.distance(*b) < WELD_RADIUS);
    let cell = |p: Vec2| ((p.x / width).floor() as i32, (p.y / width).floor() as i32);
    // Its places every quarter of its width: where, which way, how high, how far along.
    let mut seen: HashMap<(i32, i32), Vec<(Vec2, Vec2, f32, f32)>> = HashMap::new();
    let mut from = 0.0;
    for (k, w) in points.windows(2).enumerate() {
        let (len, way) = (w[0].distance(w[1]), (w[1] - w[0]).normalize_or_zero());
        let level = |i: usize| levels.get(i).copied().unwrap_or(0.0);
        let steps = (len / (0.25 * width)).ceil().max(1.0) as usize;
        for i in 0..steps {
            let t = (i as f32 + 0.5) / steps as f32;
            let (p, z, on) = (w[0].lerp(w[1], t), level(k) + (level(k + 1) - level(k)) * t, from + len * t);
            let (x, y) = cell(p);
            for near in (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y))).filter_map(|c| seen.get(&c)).flatten() {
                let (q, other, height, along) = *near;
                let between = if closed { (on - along).min(length - on + along) } else { on - along };
                // Beside itself, or across: that at one level (a junction), or well over it.
                let clash = if way.dot(other).abs() > 0.866 { p.distance(q) < width && (z - height).abs() < OVER } else { p.distance(q) < 0.35 * width && (1.0..OVER).contains(&(z - height).abs()) };
                if clash && between > 1.6 * width {
                    return Some(p.midpoint(q));
                }
            }
            seen.entry(cell(p)).or_default().push((p, way, z, on));
        }
        from += len;
    }
    None
}

/// The road laid around its corners. A track is laid as it is drawn, and so is a path.
pub fn around_corners(road: &Drawn, spec: WaySpec) -> Curved {
    let level = |i: usize| road.levels.get(i).copied().unwrap_or(0.0);
    let joined = |i: usize| road.joined.get(i).copied().unwrap_or(false);
    let radius = turning_radius(spec);
    let n = road.points.len();
    let as_drawn = |too_sharp| Curved { points: road.points.to_vec(), levels: road.levels.to_vec(), too_sharp };
    if spec.kind != RoadKind::Street || n < 2 {
        return as_drawn(None);
    }
    let no_room = |at: Vec2, room: &str| as_drawn(Some(TooSharp { at, why: format!("it turns too sharply: a road this wide needs a curve of {:.0} m radius, and {room}", radius * TIGHTEST) }));
    let here = "there is no room for one here: make this stretch longer, or put its next point farther to the side";
    let mut c: Vec<Corner> = (0..n).map(|i| Corner { at: road.points[i], level: level(i), joined: joined(i) }).collect();
    // A loop in the open has no ends: it begins in the middle of its longest leg, and turns
    // where it closed as at any corner.
    let open = !joined(0) && !joined(n - 1) && road.heading == [None; 2];
    let closed = open && closes(road.points, road.levels);
    if closed && smooth(&[road.points, &road.points[1..2]].concat(), &[]) && drivable(road.points, road.levels, spec) {
        return as_drawn(None);
    }
    if closed {
        let k = (0..n - 1).max_by(|&a, &b| c[a].at.distance(c[a + 1].at).total_cmp(&c[b].at.distance(c[b + 1].at))).unwrap_or(0);
        let middle = Corner { at: c[k].at.midpoint(c[k + 1].at), level: 0.5 * (c[k].level + c[k + 1].level), joined: false };
        c.pop();
        c.rotate_left((k + 1) % (n - 1));
        c.insert(0, middle);
        c.push(middle);
    }
    tidy(&mut c);
    let mut turns = 0;
    let line = loop {
        match lay(&c, road.heading, radius) {
            Ok(line) if !closed => break line,
            // (With one corner left it is no loop any more.)
            Ok(_) if c.len() < 4 => return no_room(c[0].at, here),
            Ok(line) => match begins(&line.points, c[1].at) {
                None => break line,
                Some(at) if turns < 12 => {
                    turns += 1;
                    let last = c.len() - 1;
                    (c[0].at, c[last].at) = (at, at);
                }
                Some(at) => return no_room(at, here),
            },
            Err(Clash::Leg(k)) if merge(&mut c, k) => tidy(&mut c),
            Err(Clash::Leg(k)) => return no_room(c[k].at.midpoint(c[k + 1].at), here),
            Err(Clash::Junction(k)) => return no_room(c[k].at, "it cannot turn back on a junction: put its next point farther to the side"),
        }
    };
    // (Whatever the above made of it, nothing is laid that turns more sharply.)
    let on_roads: Vec<Vec2> = c.iter().filter(|c| c.joined).map(|c| c.at).collect();
    if !smooth(&line.points, &on_roads) {
        return no_room(c[1].at, here);
    }
    // (A corner too near to an end or to another road is cut off; not one far off the line.)
    if let Some(&at) = road.points.iter().find(|p| crate::geom::distance_to_polyline(**p, &line.points) > radius) {
        return no_room(at, here);
    }
    let raised = road.levels.iter().any(|l| *l != 0.0);
    let levels = if raised { line.levels() } else { vec![0.0; road.levels.len().min(1) * line.points.len()] };
    if let Some(apart) = ends_too_near(road.points, road.levels, spec).filter(|_| open) {
        let why = format!("it runs into itself where it comes back to its start: leave {apart:.0} m or more between its ends, or draw a loop of three corners or more");
        return as_drawn(Some(TooSharp { at: road.points[n - 1], why }));
    }
    if let Some(at) = into_itself(&line.points, &levels, beside(spec)) {
        let why = format!("it runs into itself where it turns back: leave {:.0} m or more between the two", (2.0 * radius * TIGHTEST).max(beside(spec)));
        return as_drawn(Some(TooSharp { at, why }));
    }
    Curved { points: line.points, levels, too_sharp: None }
}

/// How far its end is above or below its start, m.
fn climbs(levels: &[f32], n: usize) -> f32 {
    let level = |i: usize| levels.get(i).copied().unwrap_or(0.0);
    (level(0) - level(n - 1)).abs()
}

/// Does a road come back to its own start, as a loop?
fn closes(points: &[Vec2], levels: &[f32]) -> bool {
    let n = points.len();
    n > 3 && points[0].distance(points[n - 1]) < 0.05 && climbs(levels, n) < OVER
}

/// How far apart, m, the two ends of a road that is no loop have to be, where they are
/// nearer: the city makes one place of two ends so near.
pub fn ends_too_near(points: &[Vec2], levels: &[f32], spec: WaySpec) -> Option<f32> {
    let (n, apart) = (points.len(), beside(spec).max(END_SNAP_RADIUS));
    let drawn: f32 = points.windows(2).map(|p| p[0].distance(p[1])).sum();
    let near = points[0].distance(points[n - 1]) < apart.min(0.5 * drawn) && climbs(levels, n) < OVER;
    (near && !closes(points, levels)).then_some(apart)
}

/// How far apart two stretches of one road beside each other are, middle to middle, m.
fn beside(spec: WaySpec) -> f32 {
    2.0 * spec.widths().carriageway + BESIDE
}

/// Can a road take this line, a curve through its points in short pieces? No tighter
/// anywhere than it may turn, and clear of itself.
pub fn drivable(line: &[Vec2], levels: &[f32], spec: WaySpec) -> bool {
    let too_tight = line.windows(3).any(|w| {
        let (u, v) = (w[1] - w[0], w[2] - w[1]);
        tight((u.length(), v.length()), turn(u, v), turning_radius(spec))
    });
    spec.kind != RoadKind::Street || !too_tight && into_itself(line, levels, beside(spec)).is_none()
}

/// The arcs on a road's line, from the first point to the last of each, as
/// `around_corners` lays them. One with another road on it (`joined`) is two.
pub fn arcs(points: &[Vec2], joined: &[bool]) -> Vec<(usize, usize)> {
    let last = points.len().saturating_sub(1);
    let piece = |k: usize| points[k + 1] - points[k];
    let bend = |k: usize| turn(piece(k - 1), piece(k));
    // Its pieces are all of one length and turn alike.
    let on_one = |k: usize| {
        let (a, b, t) = (piece(k - 1).length(), piece(k).length(), bend(k));
        !joined.get(k).copied().unwrap_or(false) && (a - b).abs() < 0.02 * a && t.abs() > 0.05 && t.abs() <= KINK && a / t.abs() < 45.0
    };
    let mut out = Vec::new();
    let mut k = 0;
    while k + 2 <= last {
        let mut end = k + 1;
        while end < last && on_one(end) && (bend(end) - bend(k + 1)).abs() < 0.03 {
            end += 1;
        }
        // (Two pieces are one only where the road comes to them and goes on straight ahead.)
        let ahead = |i: usize| i == 0 || i == last || (bend(i) - 0.5 * bend(k + 1)).abs() < 0.03;
        if end > k + 2 || end == k + 2 && ahead(k) && ahead(end) {
            out.push((k, end));
            k = end;
        } else {
            k += 1;
        }
    }
    out
}

/// The road with the curves at its points `at`, and around the corners next to them, taken
/// back to the corners `around_corners` laid them around, and which of its points each
/// point is now.
pub fn corners_again(points: &[Vec2], levels: &[f32], joined: &[bool], at: &[usize]) -> (Vec<Vec2>, Vec<f32>, Vec<usize>) {
    let n = points.len();
    let mut out: (Vec<Vec2>, Vec<f32>, Vec<usize>) = (Vec::new(), Vec::new(), vec![0; n]);
    // The road's corners in turn, from one of its points to another: each point, or a whole
    // curve (and where that begins: two curves may share the point between them).
    let mut curves = arcs(points, joined).into_iter().peekable();
    let mut corners: Vec<(usize, usize, Option<usize>)> = Vec::new();
    while let Some(i) = Some(corners.last().map_or(0, |c| c.1 + 1)).filter(|i| *i < n) {
        let curve = curves.next_if(|c| c.0 <= i);
        corners.push((i, curve.map_or(i, |c| c.1), curve.map(|c| c.0)));
    }
    let held: Vec<usize> = (0..corners.len()).filter(|&k| at.iter().any(|i| (corners[k].0..=corners[k].1).contains(i))).collect();
    let mut taken = false;
    for (k, &(from, to, curve)) in corners.iter().enumerate() {
        let shared = curve.filter(|a| taken && *a < from);
        // (One that goes on from another road has no corner: it is left out, unless it is
        // what is taken hold of.)
        let back = curve.filter(|&a| held.iter().any(|h| h.abs_diff(k) <= 1) && !((a == 0 || to == n - 1) && at.iter().any(|i| (a + 1..to).contains(i))));
        taken = back.is_some();
        let Some(a) = back else {
            for i in shared.unwrap_or(from)..=to {
                out.2[i] = out.0.len();
                out.0.push(points[i]);
                out.1.extend(levels.get(i));
            }
            continue;
        };
        let (piece, step) = (points[a + 1] - points[a], turn(points[a + 1] - points[a], points[a + 2] - points[a + 1]));
        let radius = 0.5 * piece.length() / (0.5 * step).abs().sin();
        let ahead = Vec2::from_angle(-0.5 * step).rotate(piece).normalize_or_zero();
        let (corner, level) = match (a == 0, to == n - 1) {
            (true, _) => (points[0], 0),
            (_, true) => (points[to], to),
            _ => (points[a] + ahead * radius * tangent(step * (to - a) as f32), (a + to) / 2),
        };
        out.2[from..=to].fill(out.0.len());
        out.0.push(corner);
        out.1.extend(levels.get(level));
    }
    out
}
