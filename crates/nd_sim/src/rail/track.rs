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

/// [r41-rail] (second pass) How far past where it is back on its own
/// track a train coming out of a yard's loading track holds the line.
pub const YARD_EXIT_REACH: f32 = 20.0;

/// [r41-rail] How far a train's track lies off a double line's center:
/// half the space between the tracks.
pub const TRACK_OFFSET: f32 = crate::roads::TRACK_SPACING * 0.5;

/// [r41-rail] A train's route on the tracks it runs on: its line's center
/// moved onto the train's own track wherever the line is double (the left
/// of its way through town, one track each way), onto the near track at a
/// branch's switch, with the crossovers between. `map`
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
    /// [r41-rail] (second pass) Each yard's loading track it runs through:
    /// the arcs of `poly` between its turnouts (where it stands), and the
    /// track's points (no other train may be on them when it goes in).
    pub yards: Vec<(f32, f32, Vec<Vec2>)>,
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

/// [r41-rail] (second pass) Where a station's near track is bent out
/// to make room for an island platform between the two tracks
/// (`RailLink::island`): `line` is the line's center from where the bend
/// starts to ease out to where it is eased back in (it follows the line
/// around a curve), `lo`..`hi` the arcs along it of the platform's length,
/// over which the track lies `shift` further out than its usual place on
/// the side `side` (the unit way from the center to the bent track); it
/// eases out over `line`'s first `lo` meters and back in after `hi`.
/// Trains on that track follow it (`running_line`) and the street mesh
/// draws it (`RoadNetwork::rail_bends`, set by the world from the stations:
/// one list for both).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackBend {
    pub line: Vec<Vec2>,
    pub lo: f32,
    pub hi: f32,
    pub side: Vec2,
    pub shift: f32,
}

impl TrackBend {
    /// The bend's whole extent, for a quick box test.
    pub fn bounds(&self) -> (Vec2, Vec2) {
        self.line.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
    }
}

/// [r41-rail] (second pass) How far the track `side` of a double line's
/// center (a unit vector across the line) lies further out than its usual
/// place at center point `p`: the bends there (`TrackBend`), 0 elsewhere.
/// [r41-rail] (fix pass) Measured along the bend's own line, by arc: a
/// line curving within the ease kept to the straight between the
/// platform's ends had the shift drop to nothing in one step where it
/// curved away from that straight (a 2 m dog-leg at Clinic Station).
pub fn bend_shift(bends: &[TrackBend], p: Vec2, side: Vec2) -> f32 {
    let mut out = 0.0f32;
    for b in bends {
        if b.side.dot(side) < 0.5 || b.line.len() < 2 {
            continue;
        }
        let (lo, hi) = b.bounds();
        if p.cmplt(lo - Vec2::splat(2.0)).any() || p.cmpgt(hi + Vec2::splat(2.0)).any() {
            continue;
        }
        let Some((t, across)) = super::project_on_poly(&b.line, p) else { continue };
        if across > 1.0 {
            continue;
        }
        let len = crate::geom::path_length(&b.line);
        let w = if t < b.lo {
            crate::geom::smoothstep(0.0, b.lo, t)
        } else if t > b.hi {
            1.0 - crate::geom::smoothstep(b.hi, len, t)
        } else {
            1.0
        };
        out = out.max(b.shift * w);
    }
    out
}

/// [r41-rail] (fix pass) The center of the rail line through `start`,
/// followed `length` meters on the way `dir` (around its curves) in steps
/// of `step`: where the line ends or another track takes over (none within
/// a meter and a half of the way on), it stops there.
pub fn line_walk(roads: &RoadNetwork, start: Vec2, dir: Vec2, length: f32, step: f32) -> Vec<Vec2> {
    let Some((sid, _, q)) = roads.nearest_rail(start).filter(|(_, _, q)| q.distance(start) < 1.5) else { return vec![start] };
    let mut out = vec![q];
    let mut at = q;
    let (a, b) = roads.segment_points(sid);
    let mut d = (b - a).normalize_or_zero();
    if d.dot(dir) < 0.0 {
        d = -d;
    }
    let mut gone = 0.0f32;
    while gone < length - 1e-3 {
        let h = step.min(length - gone);
        let ahead = at + d * h;
        let Some((sid, _, q)) = roads.nearest_rail(ahead).filter(|(_, _, q)| q.distance(ahead) < 1.5) else { break };
        let (a, b) = roads.segment_points(sid);
        let nd = (b - a).normalize_or_zero();
        d = if nd.dot(d) < 0.0 { -nd } else { nd };
        gone += at.distance(q).max(1e-3);
        at = q;
        out.push(q);
    }
    out
}

/// [r41-rail] (second pass) A freight yard's own loading track beside the
/// line, for a train calling there (`RailLink::yard_siding`): its
/// points from one end on the near track to the other. The train leaves
/// the line onto it (crossing over first from the far track), stands under
/// the crane on it, and comes back out: it holds the line only for the
/// turnouts, and the loading track while it goes in (`RunningLine::yards`).
#[derive(Clone, Debug, PartialEq)]
pub struct YardTrack {
    pub points: Vec<Vec2>,
    /// The center route's arc of the call (where the train stops).
    pub at: f32,
}

/// [r41-rail] A train's running line (see [`RunningLine`]). `centre` (the center line) is
/// its route along the lines' centers (nodes, platform ends, shunts). It
/// keeps to the left-hand track of a double line for the way it runs, and
/// to the same track when it reverses (left of the way it set off): every
/// train each way has its own track, the same on every drawing of the line
/// however it was drawn, so no train changes tracks where two drawings
/// meet. (Before the second pass the side came from the drawing's own
/// direction, and a train jumped tracks where two drawings met head to
/// head.) Near tracks bent around an island platform (`roads.rail_bends`)
/// are followed, and at a yard in `yards` the train runs through its
/// loading track.
pub fn running_line(roads: &RoadNetwork, centre: &[Vec2], yards: &[YardTrack]) -> RunningLine {
    let n = centre.len();
    if n < 2 {
        return RunningLine { poly: centre.to_vec(), map: (0..n).map(|_| (0.0, 0.0)).collect(), fouls: Vec::new(), yards: Vec::new() };
    }
    let double: Vec<bool> = centre.windows(2).map(|w| leg_is_double(roads, w[0], w[1])).collect();
    // The way each leg is run, and which side of it the train keeps: the
    // left, swapped at every reversal (it stands on the same track).
    let dir: Vec<Vec2> = centre.windows(2).map(|w| (w[1] - w[0]).normalize_or_zero()).collect();
    let mut sign = vec![1.0f32; n - 1];
    {
        let (mut s, mut last) = (1.0f32, None::<Vec2>);
        for i in 0..n - 1 {
            if dir[i] != Vec2::ZERO {
                if last.is_some_and(|d| d.dot(dir[i]) < -0.5) {
                    s = -s;
                }
                last = Some(dir[i]);
            }
            sign[i] = s;
        }
    }
    // The left of leg i's way (a unit normal).
    let normal = |i: usize| Vec2::new(-dir[i].y, dir[i].x);
    let own = |i: usize| if double[i] { normal(i) * sign[i] * TRACK_OFFSET } else { Vec2::ZERO };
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
    // Arcs of the center route at its points.
    let mut arc = vec![0.0f32; n];
    for i in 1..n {
        arc[i] = arc[i - 1] + centre[i - 1].distance(centre[i]);
    }
    // [r41-rail] (second pass) Yards the train runs through: where the
    // route passes the ends of each loading track (on the near track), in
    // order along a double stretch with no reversal between. The train
    // keeps to the near track from `TRACK_BLEND` before the first end to
    // as far past the second (crossing over from the far track).
    let folds = super::fold_points(centre);
    // (c0, c1, the track's points as run, the near side, its turnouts.)
    let mut detours: Vec<(f32, f32, Vec<Vec2>, Vec2, (f32, f32))> = Vec::new();
    for y in yards {
        if y.points.len() < 2 {
            continue;
        }
        let (e0, e1) = (y.points[0], *y.points.last().expect("two points"));
        let find = |e: Vec2| super::project_on_poly_within(centre, e, y.at - 400.0, y.at + 400.0).filter(|&(_, d)| d < TRACK_OFFSET + 1.0);
        let (Some((c0, _)), Some((c1, _))) = (find(e0), find(e1)) else { continue };
        let (c0, c1, pts) = if c0 <= c1 { (c0, c1, y.points.clone()) } else { (c1, c0, y.points.iter().rev().copied().collect()) };
        let leg_at = |s: f32| (0..n - 1).find(|&i| arc[i + 1] >= s).unwrap_or(n - 2);
        // [r41-rail] (fix pass) On single track too (a branch's yard), but
        // not where the line changes between single and double there.
        let kind = double[leg_at(c0)];
        let ok = c1 - c0 > 5.0 && !folds.iter().any(|&f| f > c0 - TRACK_BLEND && f < c1 + TRACK_BLEND) && (leg_at(c0 - TRACK_BLEND)..=leg_at(c1 + TRACK_BLEND)).all(|i| double[i] == kind || arc[i + 1] - arc[i] < 0.01);
        if !ok {
            continue;
        }
        // The side of the line the loading track is on.
        let i0 = leg_at(c0);
        let p0 = crate::geom::point_along(centre, c0).0;
        let near = normal(i0) * normal(i0).dot(pts[0] - p0).signum();
        // [r41-rail] (fix pass) Its turnouts, each its own length (a
        // loading track run on past the yard lot is longer at that end).
        let turnouts = turnout_lengths(&pts);
        detours.push((c0, c1, pts, near, turnouts));
    }
    let near_weight = |s: f32| -> Option<(f32, Vec2)> {
        detours.iter().find(|(c0, c1, _, _, _)| s > c0 - TRACK_BLEND && s < c1 + TRACK_BLEND).map(|(c0, c1, _, near, _)| {
            let w = if s < *c0 { crate::geom::smoothstep(c0 - TRACK_BLEND, *c0, s) } else if s > *c1 { 1.0 - crate::geom::smoothstep(*c1, c1 + TRACK_BLEND, s) } else { 1.0 };
            (w, *near)
        })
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
    // The offset at arc `s` on leg i (local t in meters): its track, eased
    // at the ends of the leg, bent out around an island platform, and on
    // the near track by a yard it runs through.
    let offset = |i: usize, t: f32| -> Vec2 {
        let len = arc[i + 1] - arc[i];
        let b = TRACK_BLEND.min(len * 0.5).max(1e-3);
        let m = own(i);
        let (a, e) = ends[i];
        let mut o = if t < b {
            a.lerp(m, t / b)
        } else if t > len - b {
            m.lerp(e, (t - (len - b)) / b)
        } else {
            m
        };
        if let Some((w, near)) = near_weight(arc[i] + t).filter(|_| double[i]) {
            o = o.lerp(near * TRACK_OFFSET, w);
        }
        if double[i] && !roads.rail_bends.is_empty() && o.length() > 0.5 {
            let p = centre[i].lerp(centre[i + 1], t / len.max(1e-6));
            let side = o.normalize();
            o += side * bend_shift(&roads.rail_bends, p, side);
        }
        o
    };
    let bent = |i: usize| -> bool {
        let (p, q) = (centre[i], centre[i + 1]);
        roads.rail_bends.iter().any(|b| {
            let (lo, hi) = b.bounds();
            let (lo, hi) = (lo - Vec2::splat(2.0), hi + Vec2::splat(2.0));
            p.max(q).cmpge(lo).all() && p.min(q).cmple(hi).all()
        })
    };
    // Sample each leg at every place its offset bends (every few meters
    // through a bend or by a yard).
    let mut out: Vec<(f32, Vec2, bool)> = Vec::new();
    for i in 0..n - 1 {
        let len = arc[i + 1] - arc[i];
        if len < 1e-3 {
            continue;
        }
        let b = TRACK_BLEND.min(len * 0.5);
        let mut ts = vec![0.0, b, len - b, len];
        let dense = double[i] && (bent(i) || detours.iter().any(|(c0, c1, _, _, _)| arc[i + 1] > c0 - TRACK_BLEND && arc[i] < c1 + TRACK_BLEND));
        if dense {
            let k = (len / 4.0).ceil() as usize;
            ts.extend((1..k).map(|j| len * j as f32 / k as f32));
        }
        ts.sort_by(f32::total_cmp);
        ts.dedup_by(|a, b| (*a - *b).abs() < 0.05);
        for t in ts {
            let o = offset(i, t);
            let p = centre[i].lerp(centre[i + 1], t / len) + o;
            let off_own = double[i] && o.normalize_or_zero().dot(own(i).normalize_or_zero()) < 0.5;
            out.push((arc[i] + t, p, off_own));
        }
    }
    let mut poly: Vec<Vec2> = Vec::with_capacity(out.len());
    let mut map: Vec<(f32, f32)> = Vec::with_capacity(out.len());
    let mut flags: Vec<bool> = Vec::with_capacity(out.len());
    let mut acc = 0.0f32;
    // [r41-rail] (second pass) Through a yard's loading track instead of
    // along the near track between its ends: the center arcs there map
    // onto the loading track in proportion.
    let mut yards_out: Vec<(f32, f32, Vec<Vec2>, f32, f32, (f32, f32))> = Vec::new();
    let mut k = 0;
    let push = |poly: &mut Vec<Vec2>, map: &mut Vec<(f32, f32)>, flags: &mut Vec<bool>, acc: &mut f32, s: f32, p: Vec2, f: bool| {
        if let Some(&q) = poly.last() {
            let d = q.distance(p);
            if d < 0.02 {
                // The same point again (a leg's end and the next leg's start).
                if let Some(last) = flags.last_mut() {
                    *last |= f;
                }
                return;
            }
            *acc += d;
        }
        poly.push(p);
        map.push((s, *acc));
        flags.push(f);
    };
    let mut done = vec![false; detours.len()];
    while k < out.len() {
        let (s, p, f) = out[k];
        if let Some(j) = detours.iter().enumerate().position(|(j, (c0, c1, _, _, _))| !done[j] && s >= *c0 - 0.01 && s <= *c1 + 0.01) {
            let (c0, c1, pts, _, turnouts) = &detours[j];
            done[j] = true;
            push(&mut poly, &mut map, &mut flags, &mut acc, *c0, pts[0], false);
            let start = acc;
            let total = crate::geom::path_length(pts).max(1e-3);
            let mut a2 = start;
            for w in pts.windows(2) {
                a2 += w[0].distance(w[1]);
                push(&mut poly, &mut map, &mut flags, &mut acc, c0 + (c1 - c0) * ((a2 - start) / total), w[1], false);
            }
            let a2 = acc;
            yards_out.push((start, a2, pts.clone(), *c0, *c1, *turnouts));
            while k < out.len() && out[k].0 <= *c1 + 0.01 {
                k += 1;
            }
            continue;
        }
        push(&mut poly, &mut map, &mut flags, &mut acc, s, p, f);
        k += 1;
    }
    // [r41-rail] (second pass) A yard's loading track is the calling
    // train's own while it stands there: what it holds is going in (the
    // crossover and the turnout, and the loading track clear) and coming
    // out, each on its own, not the line for the whole of its call. Its
    // way out is held only a little past where it is back on its own track
    // (a train waiting to go in from the other end stands clear of that).
    let tmp = RunningLine { poly: Vec::new(), map: map.clone(), fouls: Vec::new(), yards: Vec::new() };
    let mut yard_claims: Vec<(f32, f32)> = Vec::new();
    let mut yards: Vec<(f32, f32, Vec<Vec2>)> = Vec::new();
    for (start, end, pts, c0, c1, (t0, t1)) in yards_out {
        let (zone_lo, zone_hi) = (tmp.remap(c0 - TRACK_BLEND), tmp.remap(c1 + TRACK_BLEND));
        for (f, m) in flags.iter_mut().zip(&map) {
            if m.1 >= zone_lo - 0.5 && m.1 <= zone_hi + 0.5 {
                *f = false;
            }
        }
        let (inner_lo, inner_hi) = (start + t0, (end - t1).max(start + t0));
        yard_claims.push((zone_lo - FOUL_REACH, inner_lo));
        yard_claims.push((inner_hi, zone_hi + YARD_EXIT_REACH));
        yards.push((inner_lo, inner_hi, pts));
    }
    // The stretches off its own track, a point either side.
    let mut fouls: Vec<(f32, f32)> = yard_claims;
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
    let rl = RunningLine { poly, map, fouls: Vec::new(), yards: Vec::new() };
    for v in joins {
        let s = rl.remap(arc[v]);
        fouls.push((s - FOUL_REACH, s + TRACK_BLEND + 10.0));
    }
    RunningLine { fouls, yards, ..rl }
}

/// [r41-rail] (second pass) How far along a yard's loading track from each
/// end it is still within a train's width of the line (its turnout).
pub fn turnout_length(pts: &[Vec2]) -> f32 {
    if pts.len() < 2 {
        return 0.0;
    }
    let (a, b) = (pts[0], *pts.last().expect("two points"));
    let d = (b - a).normalize_or_zero();
    let mut s = 0.0f32;
    for w in pts.windows(2) {
        let p = w[1];
        let across = ((p - a) - d * (p - a).dot(d)).length();
        s += w[0].distance(w[1]);
        if across > 3.5 {
            return s;
        }
    }
    s * 0.5
}

/// [r41-rail] (fix pass) The turnouts at both ends of a yard's loading
/// track (`turnout_length` from its start, and from its end): a track that
/// runs on past its lot at one end eases out more gently there.
pub fn turnout_lengths(pts: &[Vec2]) -> (f32, f32) {
    let back: Vec<Vec2> = pts.iter().rev().copied().collect();
    (turnout_length(pts), turnout_length(&back))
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
