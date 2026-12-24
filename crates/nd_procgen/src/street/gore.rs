//! Where a ramp joins a highway: the gore's lines and its hatching.

use super::*;

/// How far apart the two edge lines are where the ramp's asphalt is clear of
/// the carriageway's (each reaches half a shoulder past its line).
const CLEAR_GAP: f32 = SHOULDER + 0.05;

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
        let inner = |gap: f32| (gap / CLEAR_GAP).clamp(0.0, 1.0);
        let (lane, reach) = self.row(out, across, -self.hw_r);
        if reach < self.out(self.parted, self.eo(self.parted)) {
            return lane;
        }
        if across > self.hr {
            let (gore, gap) = self.row(out, across, self.hr);
            return inner(gap) * gore;
        }
        let edge = inner(self.out(0.0, self.er(q.dot(self.dr))));
        edge + (1.0 - edge) * ((self.hr - across) / (self.hr + self.hw_r)).min(1.0)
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
    let len = { let (a, b) = roads.segment_points(ramp); a.distance(b) };
    let mut g = GoreLines { at, dh, dr, nh, nr, hh, hr, hw_r, parted: f32::INFINITY, clear: f32::INFINITY, end: 0.0, carriageway: hw_seg };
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
    // [interchange] No further than the ramp's first piece runs straight: past
    // its bend the gore's lines ran on over the grass (a short ramp's lead piece
    // is 20 m, the hatching 40 m), a big chevron triangle beside a ramp already
    // turning away.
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

/// The asphalt of a ramp's join, as two strips, each by its two edges point by
/// point. The widening lane, from where the ramp's outer edge leaves the
/// carriageway to where the ramp is clear. (Past the gore's point its inner side
/// is the ramp's own, where the gore ends: the two may lie at different
/// heights.) And the gore beyond its point, between the two edge lines.
pub(super) fn gore_areas(gl: &GoreLines) -> [[Vec<Vec2>; 2]; 2] {
    let (mut lane, mut gore) = ([Vec::new(), Vec::new()], [Vec::new(), Vec::new()]);
    for s in gl.steps(0.0, gl.widened()).filter(|&s| gl.out(s, gl.eo(s)) > 0.0) {
        lane[0].push(if s < gl.parted { gl.eh(s) } else { gl.er(s) });
        lane[1].push(gl.eo(s));
    }
    let mut s = gl.parted;
    while s <= gl.end {
        gore[0].push(gl.eh(s));
        gore[1].push(gl.er(s));
        s += 0.5;
    }
    [lane, gore]
}

/// Where a ramp joins a highway (or leaves it): the ramp's lane widening
/// out from the carriageway's edge (asphalt from the carriageway's edge line
/// to the ramp's outer edge, with the ramp's outer edge line) until the two
/// are clear of each other, and chevron hatching in the gore beyond its
/// point. The ramp's own strip and markings begin where it is clear
/// (`GoreLines::clear`): drawn from the node on the carriageway's centre
/// line, its edge lines used to cross the carriageway's lanes in an X.
pub(super) fn ramp_gore(g: &mut Geometry, gl: &GoreLines, asphalt: [f32; 4], paint: [f32; 4]) {
    let [[taper_h, taper_o], [side_h, side_r]] = gore_areas(gl);
    let outline: Vec<Vec2> = gl.steps(0.0, gl.widened()).filter(|&s| gl.out(s, gl.eo_line(s)) > 0.0).map(|s| gl.eo_line(s)).collect();
    if taper_h.len() >= 2 {
        // Strips of quads: the outline bends where the ramp leaves the
        // carriageway, and one polygon of it is not convex.
        for k in 0..taper_h.len() - 1 {
            g.part(Asphalt).ground_polygon(&[taper_h[k], taper_h[k + 1], taper_o[k + 1], taper_o[k]], ASPHALT_Y + 0.004, asphalt);
        }
    }
    if outline.len() >= 2 {
        g.part(Paint).ground_strip(&outline, 0.18, MARK_Y, paint);
    }
    // The gore beyond its point: paved between the two edge lines, outlined
    // in solid wide lines and hatched with chevrons.
    let mut s = gl.parted;
    for (&eh, &er) in side_h.iter().zip(&side_r) {
        let gap = gl.out(s, er);
        // Chevrons across the gore every 4 m, at road-marking scale:
        // 0.3 m strokes every 3 m read as a grey smear from the top-down
        // camera. Each stroke is 0.6 m wide, and the V's point is drawn 2 m
        // along so the arms sweep at a clear angle.
        let k = s - gl.parted;
        if k >= 1.0 && (k as i32) % 4 == 1 && (k - k.floor()) < 0.25 && gap > 1.2 {
            let mid = (eh + er) * 0.5 + (gl.dh + gl.dr).normalize_or_zero() * 2.0;
            // [r45-raised] (Half a meter at a time: the gore twists where the two
            // ways climb differently.)
            for (a, b) in [(eh + (er - eh) * 0.1, mid), (mid, er - (er - eh) * 0.1)] {
                let n = (a.distance(b) / 0.5).ceil().max(1.0) as usize;
                let arm: Vec<Vec2> = (0..=n).map(|i| a.lerp(b, i as f32 / n as f32)).collect();
                g.part(Paint).ground_strip(&arm, 0.6, MARK_Y + 0.004, paint);
            }
        }
        s += 0.5;
    }
    if side_h.len() >= 2 {
        for k in 0..side_h.len() - 1 {
            g.part(Asphalt).ground_polygon(&[side_h[k], side_h[k + 1], side_r[k + 1], side_r[k]], ASPHALT_Y + 0.007, asphalt);
        }
        g.part(Paint).ground_strip(&side_h, 0.3, MARK_Y + 0.002, paint);
        g.part(Paint).ground_strip(&side_r, 0.3, MARK_Y + 0.002, paint);
    }
}
