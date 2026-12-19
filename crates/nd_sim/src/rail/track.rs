//! Track geometry: smoothing a drawn line into curves trains can take.

use super::*;

/// Make a drawn line of track fit for trains: ends that join existing
/// track leave or arrive along it through a turnout, corners sharper than
/// the spline can soften are eased to the minimum radius, and the result
/// is a smooth curve sampled every few metres.
pub fn smooth_track(points: &[Vec2], roads: &RoadNetwork) -> Vec<Vec2> {
    if points.len() < 2 {
        return points.to_vec();
    }
    let mut pts: Vec<Vec2> = points.to_vec();
    for end in [false, true] {
        let n = pts.len();
        let (i_end, i_next) = if end { (n - 1, n - 2) } else { (0, 1) };
        let p = pts[i_end];
        let Some((sid, _, q)) = roads.nearest_rail(p) else { continue };
        if q.distance(p) > END_SNAP_RADIUS {
            continue;
        }
        let (a, b) = roads.segment_points(sid);
        let mut t = (b - a).normalize_or_zero();
        // Travel away from the switch towards the rest of the line.
        let away = (pts[i_next] - q).normalize_or_zero();
        if t.dot(away) < 0.0 {
            t = -t;
        }
        let side = Vec2::new(-t.y, t.x);
        let side = if side.dot(away) >= 0.0 { side } else { -side };
        let lead = q + t * SWITCH_LEAD + side * 4.0;
        pts[i_end] = q;
        if end {
            pts.insert(i_end, lead);
        } else {
            pts.insert(1, lead);
        }
    }
    // Ease sharp corners: a corner becomes two points along its legs.
    let mut eased: Vec<Vec2> = vec![pts[0]];
    for i in 1..pts.len() - 1 {
        let (a, b, c) = (pts[i - 1], pts[i], pts[i + 1]);
        let d1 = (b - a).normalize_or_zero();
        let d2 = (c - b).normalize_or_zero();
        let turn = d1.dot(d2).clamp(-1.0, 1.0).acos();
        if turn < EASE_TURN {
            eased.push(b);
            continue;
        }
        // [r25-site2] A line that doubles straight back (a turn of half a
        // circle): the tangent of a quarter circle is past what an f32
        // holds (it came out as minus 22 million, and the eased corner
        // billions of metres away: the arctic site hang). Such a corner
        // is eased as far as its legs allow.
        let tan = (turn * 0.5).tan();
        let tan = if tan.is_finite() && tan >= 0.0 { tan } else { f32::MAX };
        let tangent = (MIN_RADIUS * tan).min(a.distance(b) * 0.5).min(b.distance(c) * 0.5);
        eased.push(b - d1 * tangent);
        eased.push(b + d2 * tangent);
    }
    eased.push(*pts.last().expect("a track has points"));
    eased.dedup_by(|a, b| a.distance(*b) < 0.5);
    // Long legs get waypoints so the spline runs straight between the
    // bends instead of bulging towards the next control point.
    let mut dense: Vec<Vec2> = vec![eased[0]];
    for w in eased.windows(2) {
        let len = w[0].distance(w[1]);
        let n = (len / 30.0).floor() as usize;
        for k in 1..n {
            dense.push(w[0].lerp(w[1], k as f32 / n as f32));
        }
        dense.push(w[1]);
    }
    crate::plan::sample_curve(&dense)
}

/// The sharpest turn between consecutive legs of a polyline, in radians.
pub fn sharpest_turn(pts: &[Vec2]) -> f32 {
    let mut worst = 0.0f32;
    for w in pts.windows(3) {
        let d1 = (w[1] - w[0]).normalize_or_zero();
        let d2 = (w[2] - w[1]).normalize_or_zero();
        worst = worst.max(d1.dot(d2).clamp(-1.0, 1.0).acos());
    }
    worst
}

/// [r41-rail] Over this length a train's track changes: where it crosses
/// from one track of a double line to the other (a crossover), or leaves
/// or joins the line at a branch's switch (the branch runs in from the
/// near track over it). About a 1 in 10 crossover for the 4 m between
/// the tracks.
pub const TRACK_BLEND: f32 = 40.0;

/// [r41-rail] How far either side of a crossover or switch a train using
/// it holds the line: a branch runs within a train's width of the near
/// track for its turnout (`SWITCH_LEAD`) and more.
pub const FOUL_REACH: f32 = SWITCH_LEAD + 30.0;

/// [r41-rail] How far a train's track lies off a double line's center:
/// half the space between the tracks.
pub const TRACK_OFFSET: f32 = crate::roads::TRACK_SPACING * 0.5;

/// [r41-rail] (review) Where a train must run on the track on a station's
/// side of a double line whatever way it goes: along a station with no
/// room for a platform on the far track (`RailLink::crossovers`), crossing
/// over to it and back. `from`..`to` are arcs of the route along the
/// lines' center, `toward` a point on the station's side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NearTrack {
    pub from: f32,
    pub to: f32,
    pub toward: Vec2,
}

/// [r41-rail] A train's route on the tracks it runs on: its line's center
/// moved onto the train's own track wherever the line is double (the right
/// of its way through town, one track each way), onto the near track at a
/// branch's switch and along a station with one platform, with the
/// crossovers between. `map`
/// turns an arc of the center route into one of `poly`.
#[derive(Clone, Debug, Default)]
pub struct RunningLine {
    pub poly: Vec<Vec2>,
    /// (arc of the center route, arc of `poly`) at every point of `poly`.
    pub map: Vec<(f32, f32)>,
    /// Arc ranges of `poly` where the train is off its own running track
    /// on a double line (crossing over, or along the far track), and where
    /// it joins a double line from a branch: what it must hold before it
    /// goes (`RunningLine::claims`).
    pub fouls: Vec<(f32, f32)>,
}

impl RunningLine {
    /// The arc of `poly` for arc `s` of the center route.
    pub fn remap(&self, s: f32) -> f32 {
        let m = &self.map;
        if m.is_empty() {
            return s;
        }
        if s <= m[0].0 {
            return m[0].1 + (s - m[0].0);
        }
        for w in m.windows(2) {
            if s <= w[1].0 {
                let span = w[1].0 - w[0].0;
                let t = if span > 1e-6 { (s - w[0].0) / span } else { 1.0 };
                return w[0].1 + (w[1].1 - w[0].1) * t;
            }
        }
        let last = m[m.len() - 1];
        last.1 + (s - last.0)
    }
}

/// [r41-rail] Is the piece of rail under the leg `p`..`q` of a route
/// double track? (The rail piece its middle lies on.)
pub fn leg_is_double(roads: &RoadNetwork, p: Vec2, q: Vec2) -> bool {
    if p.distance(q) < 0.01 {
        return false;
    }
    roads.nearest_rail((p + q) * 0.5).is_some_and(|(sid, _, at)| at.distance((p + q) * 0.5) < 0.75 && roads.segment(sid).tracks() == 2)
}

/// [r41-rail] A train's running line (see [`RunningLine`]). `centre` is
/// its route along the lines' centers (nodes, platform ends, shunts),
/// `east` whether it runs through town the way `through` points (west to
/// east), so its own track is the right of `through` (the left running
/// the other way), the same before and after it reverses; `near` the
/// stretches it must take the track on a station's side.
pub fn running_line(roads: &RoadNetwork, centre: &[Vec2], east: bool, through: &dyn Fn(Vec2) -> Vec2, near: &[NearTrack]) -> RunningLine {
    let n = centre.len();
    if n < 2 {
        return RunningLine { poly: centre.to_vec(), map: (0..n).map(|_| (0.0, 0.0)).collect(), fouls: Vec::new() };
    }
    let double: Vec<bool> = centre.windows(2).map(|w| leg_is_double(roads, w[0], w[1])).collect();
    let sign = if east { 1.0 } else { -1.0 };
    // The right of the line's way through town on leg i (a unit normal).
    let normal = |i: usize| {
        let d = (centre[i + 1] - centre[i]).normalize_or_zero();
        let d = if d.dot(through((centre[i] + centre[i + 1]) * 0.5)) >= 0.0 { d } else { -d };
        Vec2::new(-d.y, d.x)
    };
    let own = |i: usize| if double[i] { normal(i) * sign * TRACK_OFFSET } else { Vec2::ZERO };
    // A point of a double leg next to a single one (a branch's switch):
    // the near track, on the branch's side.
    let switch_side = |v: usize, dbl: usize, single_far: Vec2| {
        let nrm = normal(dbl);
        let side = nrm.dot(single_far - centre[v]);
        if side.abs() < 1e-3 {
            own(dbl)
        } else {
            nrm * side.signum() * TRACK_OFFSET
        }
    };
    // The offset at each end of each leg: (start, end).
    let mut ends: Vec<(Vec2, Vec2)> = Vec::with_capacity(n - 1);
    let mut joins: Vec<usize> = Vec::new();
    for i in 0..n - 1 {
        let at = |v: usize, this: usize| -> Vec2 {
            let other = if v == this { v.checked_sub(1) } else { (v + 1 < n).then_some(v) };
            match other {
                Some(o) if double[o] && double[this] => {
                    let m = own(o) + own(this);
                    if m.length() > 1e-3 { m.normalize() * TRACK_OFFSET } else { own(this) }
                }
                Some(o) if double[o] != double[this] => {
                    let (dbl, single) = if double[o] { (o, this) } else { (this, o) };
                    let far = if single + 1 == v { centre[single] } else { centre[single + 1] };
                    switch_side(v, dbl, far)
                }
                _ => own(this),
            }
        };
        ends.push((at(i, i), at(i + 1, i)));
    }
    // Where a route comes onto a double line from a branch.
    for v in 1..n - 1 {
        if !double[v - 1] && double[v] {
            joins.push(v);
        }
    }
    // Arcs of the center route at its points.
    let mut arc = vec![0.0f32; n];
    for i in 1..n {
        arc[i] = arc[i - 1] + centre[i - 1].distance(centre[i]);
    }
    // The offset at arc `s` on leg i (local t in meters).
    let base = |i: usize, t: f32| -> Vec2 {
        let len = arc[i + 1] - arc[i];
        let b = TRACK_BLEND.min(len * 0.5).max(1e-3);
        let m = own(i);
        let (a, e) = ends[i];
        if t < b {
            a.lerp(m, t / b)
        } else if t > len - b {
            m.lerp(e, (t - (len - b)) / b)
        } else {
            m
        }
    };
    let offset = |i: usize, t: f32| -> Vec2 {
        let mut o = base(i, t);
        if double[i] {
            let s = arc[i] + t;
            for k in near {
                let w = if s >= k.from && s <= k.to { 1.0 } else { 1.0 - ((k.from - s).max(s - k.to) / TRACK_BLEND).clamp(0.0, 1.0) };
                if w > 0.0 {
                    let p = centre[i].lerp(centre[i + 1], t / (arc[i + 1] - arc[i]).max(1e-3));
                    let nrm = normal(i);
                    let side = if nrm.dot(k.toward - p) >= 0.0 { 1.0 } else { -1.0 };
                    o = o.lerp(nrm * side * TRACK_OFFSET, w);
                }
            }
        }
        o
    };
    // Sample each leg at every place its offset bends.
    let mut out: Vec<(f32, Vec2, bool)> = Vec::new();
    for i in 0..n - 1 {
        let len = arc[i + 1] - arc[i];
        if len < 1e-3 {
            continue;
        }
        let b = TRACK_BLEND.min(len * 0.5);
        let mut ts = vec![0.0, b, len - b, len];
        for k in near {
            for s in [k.from - TRACK_BLEND, k.from, k.to, k.to + TRACK_BLEND] {
                let t = s - arc[i];
                if t > 0.0 && t < len {
                    ts.push(t);
                }
            }
        }
        ts.sort_by(f32::total_cmp);
        ts.dedup_by(|a, b| (*a - *b).abs() < 0.05);
        for t in ts {
            let p = centre[i].lerp(centre[i + 1], t / len) + offset(i, t);
            let off_own = double[i] && offset(i, t).distance(own(i)) > 0.5;
            out.push((arc[i] + t, p, off_own));
        }
    }
    let mut poly: Vec<Vec2> = Vec::with_capacity(out.len());
    let mut map: Vec<(f32, f32)> = Vec::with_capacity(out.len());
    let mut flags: Vec<bool> = Vec::with_capacity(out.len());
    let mut acc = 0.0f32;
    for (s, p, f) in out {
        if let Some(&q) = poly.last() {
            let d = q.distance(p);
            if d < 0.02 {
                // The same point again (a leg's end and the next leg's start).
                if let Some(last) = flags.last_mut() {
                    *last |= f;
                }
                continue;
            }
            acc += d;
        }
        poly.push(p);
        map.push((s, acc));
        flags.push(f);
    }
    // The stretches off its own track, a point either side.
    let mut fouls: Vec<(f32, f32)> = Vec::new();
    let mut i = 0;
    while i < flags.len() {
        if !flags[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < flags.len() && flags[i] {
            i += 1;
        }
        let lo = map[start.saturating_sub(1)].1;
        let hi = map[i.min(flags.len() - 1)].1;
        fouls.push((lo - FOUL_REACH, hi + FOUL_REACH));
    }
    let rl = RunningLine { poly, map, fouls: Vec::new() };
    for v in joins {
        let s = rl.remap(arc[v]);
        fouls.push((s - FOUL_REACH, s + TRACK_BLEND + 10.0));
    }
    RunningLine { fouls, ..rl }
}

/// [r41-rail] Arc ranges merged where they overlap or nearly meet (within
/// `gap`), in order.
pub fn merge_ranges(mut r: Vec<(f32, f32)>, gap: f32) -> Vec<(f32, f32)> {
    r.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f32, f32)> = Vec::new();
    for (a, b) in r {
        match out.last_mut() {
            Some(last) if a <= last.1 + gap => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// [r41-rail] The switch of a branch off a double line at `node`, as the
/// track is drawn: the crossover from the far track to the near one on
/// the switch's heel side (where trains come in from to run straight into
/// the branch), from its point on the far track to the switch on the near
/// one; and the near track's point, where the branch starts. `None` where
/// `node` is no such switch (no single and double rail there together).
pub fn double_switch(roads: &RoadNetwork, node: NodeId) -> Option<([Vec2; 2], Vec2)> {
    let at = roads.node(node).pos;
    let rails: Vec<SegmentId> = roads.node(node).segments.iter().copied().filter(|&s| roads.segment(s).alive && roads.segment(s).is_rail()).collect();
    let dbl = rails.iter().copied().find(|&s| roads.segment(s).tracks() == 2)?;
    let single = rails.iter().copied().find(|&s| roads.segment(s).tracks() == 1)?;
    let line = roads.away_dir(dbl, node);
    let nrm = Vec2::new(-line.y, line.x);
    let branch = roads.away_dir(single, node);
    let side = nrm.dot(branch);
    if side.abs() < 1e-3 {
        return None;
    }
    let near = at + nrm * side.signum() * TRACK_OFFSET;
    // The heel: against the way the branch leaves along the line.
    let heel = if branch.dot(line) >= 0.0 { -line } else { line };
    let far = at - nrm * side.signum() * TRACK_OFFSET + heel * TRACK_BLEND;
    Some(([far, near], near))
}

/// [r41-rail] A single track's drawn points from `node` on: where `node`
/// is a switch off a double line (`double_switch`), the track runs in from
/// the near track, easing onto its own line over `TRACK_BLEND` (or half
/// its first leg, `leg` long), as trains run it (`running_line`).
pub fn onto_near_track(roads: &RoadNetwork, node: NodeId, pts: &[Vec2], leg: f32) -> Vec<Vec2> {
    let Some((_, near)) = double_switch(roads, node) else { return pts.to_vec() };
    if pts.len() < 2 {
        return pts.to_vec();
    }
    let shift = near - roads.node(node).pos;
    let b = TRACK_BLEND.min(leg * 0.5).max(1e-3);
    let mut out = Vec::with_capacity(pts.len() + 1);
    let mut acc = 0.0f32;
    out.push(pts[0] + shift);
    for w in pts.windows(2) {
        let len = w[0].distance(w[1]);
        if acc < b && acc + len > b {
            let p = w[0].lerp(w[1], (b - acc) / len.max(1e-6));
            out.push(p);
        }
        acc += len;
        let k = (1.0 - acc / b).max(0.0);
        out.push(w[1] + shift * k);
    }
    out
}

/// [r41-rail] The way along the drawn line nearest `p` (within 40 m): the
/// direction of its leg there, in the order the line was drawn.
pub fn way_along(lines: &[Vec<Vec2>], p: Vec2) -> Option<Vec2> {
    let mut best: Option<(f32, Vec2)> = None;
    for l in lines {
        for w in l.windows(2) {
            let (_, q) = crate::roads::project_on_segment(p, w[0], w[1]);
            let d = q.distance(p);
            if d < 40.0 && best.is_none_or(|(b, _)| d < b) {
                best = Some((d, (w[1] - w[0]).normalize_or_zero()));
            }
        }
    }
    best.map(|(_, v)| v)
}
