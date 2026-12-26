//! Where a ramp joins a highway: the gore's lines and its hatching.

use super::*;

/// How far apart the two edge lines are where the ramp's asphalt is clear of
/// the carriageway's (each reaches half a shoulder past its line).
const CLEAR_GAP: f32 = SHOULDER + 0.05;

/// [r45-raised] Within the gore each way's shoulder stays level with that way,
/// at least as far as the gore's outline reaches to either side of the edge
/// line. The rest, at least so much where there is room, climbs from the one to
/// the other. It is laid in so many strips: it twists where the two ways climb
/// differently, and in one the hatching sank into it.
const OUTLINE: f32 = 0.15;
const GORE_SLOPE: f32 = 1.25;
const SLOPE_STRIPS: usize = 5;

/// The lines of a ramp's join with a highway carriageway at a node, as
/// straight lines from the node: the carriageway's edge line on the ramp's
/// side and the ramp's edge lines and outer asphalt edge.
pub(super) struct GoreLines {
    pub(super) at: Vec2,
    pub(super) dh: Vec2,
    pub(super) dr: Vec2,
    /// Unit normals of each way toward the other.
    pub(super) nh: Vec2,
    pub(super) nr: Vec2,
    /// The carriageway's edge line, the ramp's edge lines and its asphalt
    /// half width.
    pub(super) hh: f32,
    pub(super) hr: f32,
    pub(super) hw_r: f32,
    /// Along the ramp: where its inner edge line has left the carriageway's
    /// (the gore's point), and where its asphalt is clear of the
    /// carriageway's (its own strip begins).
    pub(super) parted: f32,
    pub(super) clear: f32,
    /// How far apart the two edge lines are there.
    full: f32,
    /// Where the gore between them ends.
    pub(super) end: f32,
    /// The carriageway's piece on the ramp's side of the node.
    pub(super) carriageway: SegmentId,
}

impl GoreLines {
    pub(super) fn eh(&self, s: f32) -> Vec2 {
        self.at + self.dh * s + self.nh * self.hh
    }
    /// The ramp's inner edge line.
    pub(super) fn er(&self, s: f32) -> Vec2 {
        self.at + self.dr * s + self.nr * self.hr
    }
    /// The ramp's outer asphalt edge, and its outer edge line.
    pub(super) fn eo(&self, s: f32) -> Vec2 {
        self.at + self.dr * s - self.nr * self.hw_r
    }
    pub(super) fn eo_line(&self, s: f32) -> Vec2 {
        self.at + self.dr * s - self.nr * self.hr
    }
    /// How far along the ramp its lane widens out of the carriageway.
    fn widened(&self) -> f32 {
        if self.clear.is_finite() { self.clear } else { self.parted + 40.0 }
    }

    /// Every half meter from `a` to `b` along the ramp, and `b`.
    fn steps(&self, a: f32, b: f32) -> impl Iterator<Item = f32> + use<> {
        let mut next = Some(a);
        std::iter::from_fn(move || {
            let s = next.filter(|s| *s <= b + 1e-3)?;
            next = Some(if s < b && s + 0.5 > b { b } else { s + 0.5 });
            Some(s)
        })
    }

    /// How far a point lies out from the carriageway's edge line.
    pub(super) fn out(&self, s: f32, p: Vec2) -> f32 {
        (p - self.eh(s)).dot(self.nh)
    }

    /// How much of the ramp's height the join has at `p`, the rest being the
    /// carriageway's: none along the carriageway's edge line, all of it on
    /// the ramp's outer edge, and by where the ramp's own strip begins
    /// (`clear`) on the whole ramp. It rises evenly along each of the rows the
    /// asphalt is drawn in (`gore_areas`): where it bent between their ends the
    /// ramp's edge line sank into the asphalt.
    pub(super) fn ramp_share(&self, p: Vec2) -> f32 {
        let q = p - self.at;
        let (out, across) = ((q.dot(self.nh) - self.hh).max(0.0), q.dot(self.nr));
        let inner = |gap: f32| (gap / self.full).clamp(0.0, 1.0);
        let (lane, reach) = self.row(out, across, -self.hw_r);
        if reach < self.out(self.parted, self.eo(self.parted)) {
            return lane;
        }
        if across > self.hr {
            let (gore, gap) = self.row(out, across, self.hr);
            let own = Self::shoulder(gap);
            return inner(gap) * ((gore * gap - own) / (gap - 2.0 * own).max(1e-3)).clamp(0.0, 1.0);
        }
        let edge = inner(self.out(0.0, self.er(q.dot(self.dr))));
        edge + (1.0 - edge) * ((self.hr - across) / (self.hr + self.hw_r)).min(1.0)
    }

    /// How far in from either end of a row across the gore, `gap` wide, it is
    /// level with the way there. (Each way's own asphalt reaches half a shoulder
    /// past its edge line, and hid the hatching where the gore fell off right at
    /// the line.)
    fn shoulder(gap: f32) -> f32 {
        ((gap - GORE_SLOPE) * 0.5).max(OUTLINE.min(gap / 3.0)).min(SHOULDER * 0.5)
    }

    /// The row through a point, from the carriageway's edge line to the line
    /// `off` from the ramp's middle (toward the carriageway), as far along the
    /// one as along the other: how far along it the point lies (0 to 1), and how
    /// far out from the carriageway's edge line the row ends. The point lies
    /// `out` from that line and `across` from the ramp's middle.
    fn row(&self, out: f32, across: f32, off: f32) -> (f32, f32) {
        // With `t` along the row and `w` left to its end:
        // out = t reach, w = (1 - t) (reach + turned).
        let (w, turned) = ((across - off).max(0.0), (self.hh - off) * (1.0 - self.dh.dot(self.dr)));
        let reach = (out + w - turned + ((out - w + turned).powi(2) + 4.0 * out * w).sqrt()) * 0.5;
        (if reach > 1e-3 { (out / reach).min(1.0) } else { 0.0 }, reach)
    }

    /// Is `p` on the lane that widens out of the carriageway into the ramp, or
    /// (for an edge of the `ramp`'s own) over the carriageway beside it, before
    /// the ramp's own strip begins?
    pub(super) fn widening(&self, p: Vec2, ramp: bool) -> bool {
        let q = p - self.at;
        (0.0..self.widened()).contains(&q.dot(self.dr)) && q.dot(self.nr) > -self.hw_r && (ramp || q.dot(self.nh) > self.hh)
    }

    /// Is `p` on the paved gore past its point, between the two edge lines?
    pub(super) fn in_gore(&self, p: Vec2) -> bool {
        let q = p - self.at;
        (self.parted..self.end).contains(&q.dot(self.dr)) && q.dot(self.nr) > self.hr && q.dot(self.nh) > self.hh
    }
}

/// How far the ramp runs straight on from `node`: its first piece, and those
/// drawn as one road with it (`continuation`) as far as they carry straight on.
/// [r45-raised] A footpath that meets a ramp cuts it in two. Where that was
/// before the ramp had left the carriageway, the join had no gore at all: the
/// ramp was drawn from the middle of the highway, its edge lines across the
/// lanes. And how much of that the inside of the bend it ends in takes, for each
/// meter out from the ramp's middle (none where the ramp ends).
fn straight(roads: &RoadNetwork, node: NodeId, ramp: SegmentId) -> (f32, f32) {
    let (at, dir) = (roads.node(node).pos, roads.away_dir(ramp, node));
    let (mut here, mut piece, mut len) = (node, ramp, 0.0);
    loop {
        let (far, fwd, bwd) = oriented(roads, piece, here);
        let to = roads.node(far).pos - at;
        if to.perp_dot(dir).abs() > 0.1 || to.dot(dir) <= len {
            let on = (roads.node(far).pos - roads.node(here).pos).normalize_or_zero();
            return (len, dir.perp_dot(on).abs() / (1.0 + dir.dot(on)).max(1e-3));
        }
        len = to.dot(dir);
        match continuation(roads, far, piece, fwd, bwd) {
            Some(next) => (here, piece) = (far, next),
            None => return (len, 0.0),
        }
    }
}

pub(super) fn gore_lines(roads: &RoadNetwork, node: NodeId, ramp: SegmentId) -> Option<GoreLines> {
    let at = roads.node(node).pos;
    let away = |s: SegmentId| {
        let seg = roads.segment(s);
        let far = if seg.a == node { seg.b } else { seg.a };
        (roads.node(far).pos - at).normalize_or_zero()
    };
    let dr = away(ramp);
    let alive: Vec<SegmentId> = roads.node(node).segments.iter().copied().filter(|&s| roads.segment(s).alive && roads.segment(s).is_street()).collect();
    // The carriageway on the ramp's side of the node: the one it runs along.
    let hw_seg = alive.iter().copied().filter(|&s| s != ramp).max_by(|&x, &y| away(x).dot(dr).total_cmp(&away(y).dot(dr)))?;
    let dh = away(hw_seg);
    let hw_r = roads.segment(ramp).half_width();
    let (hh, hr) = (roads.segment(hw_seg).half_width() - SHOULDER * 0.5, hw_r - SHOULDER * 0.5);
    let nh = { let n = Vec2::new(-dh.y, dh.x); if n.dot(dr) >= 0.0 { n } else { -n } };
    let nr = { let n = Vec2::new(-dr.y, dr.x); if n.dot(dh) >= 0.0 { n } else { -n } };
    let (len, inside) = straight(roads, node, ramp);
    let mut g = GoreLines { at, dh, dr, nh, nr, hh, hr, hw_r, parted: f32::INFINITY, clear: f32::INFINITY, full: CLEAR_GAP, end: 0.0, carriageway: hw_seg };
    let mut s = 0.0f32;
    while s <= len.min(150.0) {
        let gap = g.out(s, g.er(s));
        if gap > 0.15 && g.parted.is_infinite() {
            g.parted = s;
        }
        if gap > CLEAR_GAP {
            g.clear = s;
            break;
        }
        s += 0.5;
    }
    // [r46-tables] The ramp's own strip begins before the inside of its bend does,
    // where the two have parted by then: with 3 m of it left behind a hairpin its
    // inner edge ran through the ramp's lanes, a hole beside it.
    if g.clear.is_finite() {
        g.clear = g.clear.min((len - hw_r * inside - 0.5).max(g.parted + 1.0));
        g.full = g.out(g.clear, g.er(g.clear)).min(CLEAR_GAP);
    }
    // [interchange] No further than the ramp runs straight: past its bend the
    // gore's lines ran on over the grass (a short ramp's lead piece is 20 m, the
    // hatching 40 m), a big chevron triangle beside a ramp already turning away.
    g.end = (g.parted + 40.0).min(len);
    // [r45-raised] Beside a raised road no further than where the two part, and
    // the parapets begin: past that it lay between two decks over nothing, or
    // climbed like a wall from a highway on the ground to its ramp.
    if [ramp, hw_seg].iter().any(|&s| super::deck::raised(roads, s)) {
        let apart = super::deck::PARTED + roads.segment(ramp).widths().deck - hr + roads.segment(hw_seg).widths().deck - hh;
        g.end = g.steps(g.parted, g.end).find(|&s| g.out(s, g.er(s)) >= apart).unwrap_or(g.end);
    }
    g.parted.is_finite().then_some(g)
}

/// The asphalt of a ramp's join, as strips, each by its two edges point by
/// point. The widening lane, from where the ramp's outer edge leaves the
/// carriageway to where the ramp is clear. (Past the gore's point its inner side
/// is the ramp's own, where the gore ends: the two may lie at different
/// heights.) And the gore beyond its point, between the two edge lines: the
/// carriageway's shoulder, the slope between, and the ramp's shoulder.
pub(super) fn gore_areas(gl: &GoreLines) -> [[Vec<Vec2>; 2]; 3 + SLOPE_STRIPS] {
    let mut out: [[Vec<Vec2>; 2]; 3 + SLOPE_STRIPS] = Default::default();
    for s in gl.steps(0.0, gl.widened()).filter(|&s| gl.out(s, gl.eo(s)) > 0.0) {
        out[0][0].push(if s < gl.parted { gl.eh(s) } else { gl.er(s) });
        out[0][1].push(gl.eo(s));
    }
    let mut s = gl.parted;
    while s <= gl.end {
        let (a, b) = (gl.eh(s), gl.er(s));
        let gap = gl.out(s, b);
        let own = GoreLines::shoulder(gap) / gap;
        let slope = |k: usize| own + (1.0 - 2.0 * own) * k as f32 / SLOPE_STRIPS as f32;
        let across: Vec<f32> = std::iter::once(0.0).chain((0..=SLOPE_STRIPS).map(slope)).chain([1.0]).collect();
        for (strip, w) in out[1..].iter_mut().zip(across.windows(2)) {
            strip[0].push(a.lerp(b, w[0]));
            strip[1].push(a.lerp(b, w[1]));
        }
        s += 0.5;
    }
    out
}

/// Where a ramp joins a highway (or leaves it): the ramp's lane widening
/// out from the carriageway's edge (asphalt from the carriageway's edge line
/// to the ramp's outer edge, with the ramp's outer edge line) until the two
/// are clear of each other, and chevron hatching in the gore beyond its
/// point. The ramp's own strip and markings begin where it is clear
/// (`GoreLines::clear`): drawn from the node on the carriageway's centre
/// line, its edge lines used to cross the carriageway's lanes in an X.
/// (Drawn flat; `z` is the height it will have.)
pub(super) fn ramp_gore(g: &mut Geometry, gl: &GoreLines, z: &dyn Fn(Vec2) -> f32, asphalt: [f32; 4], paint: [f32; 4]) {
    // Strips of quads: the outline bends where the ramp leaves the carriageway,
    // and one polygon of it is not convex.
    let [taper, gore @ ..] = gore_areas(gl);
    for ([l, r], y) in std::iter::once((&taper, 0.004)).chain(gore.iter().map(|strip| (strip, 0.007))) {
        for (l, r) in l.windows(2).zip(r.windows(2)) {
            g.part(Asphalt).ground_polygon(&[l[0], l[1], r[1], r[0]], ASPHALT_Y + y, asphalt);
        }
    }
    let (side_h, side_r) = (&gore[0][0], &gore[SLOPE_STRIPS + 1][1]);
    let outline: Vec<Vec2> = gl.steps(0.0, gl.widened()).filter(|&s| gl.out(s, gl.eo_line(s)) > 0.0).map(|s| gl.eo_line(s)).collect();
    if outline.len() >= 2 {
        g.part(Paint).ground_strip(&outline, 0.18, MARK_Y, paint);
    }
    // The gore beyond its point: paved between the two edge lines, outlined
    // in solid wide lines and hatched with chevrons.
    let mut s = gl.parted;
    for (&eh, &er) in side_h.iter().zip(side_r) {
        let gap = gl.out(s, er);
        // Chevrons across the gore every 4 m, at road-marking scale:
        // 0.3 m strokes every 3 m read as a grey smear from the top-down
        // camera. Each stroke is 0.6 m wide, and the V's point is drawn 2 m
        // along so the arms sweep at a clear angle.
        let k = s - gl.parted;
        // [r45-raised] None where the gore is a bank between two ways that climb
        // apart: hardly any slope while its level shoulders are narrower than
        // the ways' own asphalt, which hid the strokes' ends there.
        let (own, far) = (GoreLines::shoulder(gap), s + 2.0);
        let climb = (z(gl.er(far)) - z(gl.eh(far))).abs() / (gap - 2.0 * own);
        let level = climb < if own < SHOULDER * 0.5 { 0.04 } else { 0.2 };
        if k >= 1.0 && (k as i32) % 4 == 1 && (k - k.floor()) < 0.25 && gap > 1.2 && level {
            let mid = (eh + er) * 0.5 + (gl.dh + gl.dr).normalize_or_zero() * 2.0;
            // (In small pieces: the gore twists there.)
            let own = ((own + 0.3) / gap).min(0.4);
            for (a, b) in [(eh.lerp(er, own), mid), (mid, er.lerp(eh, own))] {
                let n = (a.distance(b) / 0.25).ceil().max(1.0) as usize;
                let aside = (b - a).normalize_or_zero().perp() * 0.15;
                for half in [-aside, aside] {
                    let arm: Vec<Vec2> = (0..=n).map(|i| a.lerp(b, i as f32 / n as f32) + half).collect();
                    g.part(Paint).ground_strip(&arm, 0.3, MARK_Y + 0.004, paint);
                }
            }
        }
        s += 0.5;
    }
    // (Either line in two halves, the gore's no wider than the level shoulder: at
    // the edge line the surface may bend.)
    let within = |k: usize| GoreLines::shoulder(gl.out(gl.parted + k as f32 * 0.5, side_r[k])).min(OUTLINE);
    for (line, n) in [(side_h, gl.nh), (side_r, gl.nr)] {
        for (k, w) in line.windows(2).enumerate() {
            let m = g.part(Paint);
            m.ground_polygon(&[w[0] - n * OUTLINE, w[1] - n * OUTLINE, w[1], w[0]], MARK_Y + 0.002, paint);
            m.ground_polygon(&[w[0], w[1], w[1] + n * within(k + 1), w[0] + n * within(k)], MARK_Y + 0.002, paint);
        }
    }
}
