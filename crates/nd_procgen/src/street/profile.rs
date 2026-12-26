//! Runs set on their height profiles.

use super::*;

/// A run's height profile: its points with the node heights, and between
/// them the inner samples of any long street (`World::road_inner`) as
/// extra points, so the run is lifted onto the way the cars drive on.
pub(super) fn run_profile(roads: &RoadNetwork, run: &Run, node_z: &impl Fn(NodeId) -> f32, inner: &[Vec<(f32, f32)>]) -> (Vec<Vec2>, Vec<f32>) {
    let mut pts = vec![run.points[0]];
    let mut z = vec![node_z(run.nodes[0])];
    for k in 0..run.points.len() - 1 {
        let (na, nb) = (run.nodes[k], run.nodes[k + 1]);
        let seg = roads.node(na).segments.iter().copied().find(|&s| {
            let sg = roads.segment(s);
            sg.alive && ((sg.a == na && sg.b == nb) || (sg.a == nb && sg.b == na))
        });
        if let Some(samples) = seg.and_then(|s| inner.get(s.0 as usize).filter(|v| !v.is_empty()).map(|v| (roads.segment(s).a == na, v))) {
            let (forward, v) = samples;
            let (a, b) = (run.points[k], run.points[k + 1]);
            let mut add = |t: f32, h: f32| {
                pts.push(a.lerp(b, t));
                z.push(h);
            };
            if forward {
                for &(t, h) in v.iter() {
                    add(t, h);
                }
            } else {
                for &(t, h) in v.iter().rev() {
                    add(1.0 - t, h);
                }
            }
        }
        pts.push(run.points[k + 1]);
        z.push(node_z(nb));
    }
    (pts, z)
}

/// Height along a run at the point of it nearest `p`, from the heights of
/// its nodes. This scans every leg of the run, which is fine for one point
/// but not for every vertex of a long run: the street generator uses
/// [`RunProfile`], which gives the same answer from a grid of legs.
pub fn profile_height(points: &[Vec2], z: &[f32], p: Vec2) -> f32 {
    nearest_leg(points, z, p).height
}

fn nearest_leg(points: &[Vec2], z: &[f32], p: Vec2) -> Nearest {
    let mut best = Nearest::default();
    if points.len() < 2 || z.len() != points.len() {
        best.height = z.first().copied().unwrap_or(0.0);
        return best;
    }
    for i in 0..points.len() - 1 {
        best.leg(points, z, i, p);
    }
    best
}

/// The nearest leg to a point so far: how far off it is, and the height on it.
struct Nearest {
    distance: f32,
    height: f32,
    /// Which leg it is.
    leg: usize,
}

impl Default for Nearest {
    fn default() -> Self {
        Self { distance: f32::INFINITY, height: 0.0, leg: 0 }
    }
}

impl Nearest {
    /// Look at leg `i`. [r44-bends] A point as near one leg as the other (a
    /// bend's inner corner, which both legs' strips share) stands midway
    /// between them. By whichever leg came first, or by whichever the
    /// rounding favored, the other one's edge began a whole step off.
    /// [r45-raised] Even a centimeter off the middle of a hairpin, where the
    /// far edge of a sidewalk lies 30 m back from the bend.
    fn leg(&mut self, points: &[Vec2], z: &[f32], i: usize, p: Vec2) {
        let (t, q) = nd_sim::roads::project_on_segment(p, points[i], points[i + 1]);
        let (d, h) = (q.distance(p), z[i] + (z[i + 1] - z[i]) * t);
        if (d - self.distance).abs() < 0.05 {
            *self = Self { distance: d.min(self.distance), height: (self.height + h) * 0.5, leg: self.leg };
        } else if d < self.distance {
            *self = Self { distance: d, height: h, leg: i };
        }
    }
}

/// [r44-bends] `offset_path`, for a line that is then set on a height
/// profile. Each vertex takes the height of the way nearest it, so at a bend
/// each leg's edge needs one square to the way besides the mitered corner.
/// With the corner alone the edge ran at the wrong grade from the leg's last
/// sample (up to 35 m back) to it, and a climbing street's lanes, curb and
/// sidewalk lay up to half a meter off the way there, under the lawn or over
/// it. On the outside the leg's own end is that place, and the wedge between
/// the two legs lies level. On the inside, where the corner is midway between
/// the legs' heights (`Nearest`), it is a little past the corner (`back_on`).
///
/// `wide` is how far the carriageway reaches from the way's middle, with the
/// sign of the side the line is on: lines on one side match point by point.
///
/// [r46-tables] The corner on the inside is where the lines beside the two legs
/// meet (`offset_line`).
pub(crate) fn offset_bends(points: &[Vec2], offset: f32, wide: f32) -> Vec<Vec2> {
    offset_corners(points, offset, wide).0
}

/// [`offset_bends`], and where in it the corner beside each of `points` is.
pub(crate) fn offset_corners(points: &[Vec2], offset: f32, wide: f32) -> (Vec<Vec2>, Vec<usize>) {
    let (mut out, mut corners) = (Vec::with_capacity(points.len() + 8), Vec::with_capacity(points.len()));
    for (i, corner) in offset_line(points, offset, wide).into_iter().enumerate() {
        // The squares before and after the corner.
        let (before, after) = match bend(points, i) {
            None => (None, None),
            Some((d0, d1)) => {
                let square = |d: Vec2, along: f32| points[i] + d * along + d.perp() * offset;
                if d0.perp_dot(d1) * wide < 0.0 {
                    (Some(square(d0, 0.0)), Some(square(d1, 0.0)))
                } else {
                    (back_on(points, i, i - 1, wide).map(|s| square(d0, -s)), back_on(points, i, i + 1, wide).map(|s| square(d1, s)))
                }
            }
        };
        out.extend(before);
        corners.push(out.len());
        out.push(corner);
        out.extend(after);
    }
    (out, corners)
}

/// [r46-tables] `offset_path`, but on the inside of a bend the line turns where
/// the lines beside the two legs meet, and every point of the way nearer to the
/// bend than that has that corner beside it. The line went on past the corner to
/// a point's own place beside it, over the other leg, and came back: a sidewalk
/// lay across the lanes and a bridge's two parapets crossed. And around a turn of
/// more than 120 degrees, where `offset_path` goes no further than twice as far
/// out, the corner lay within the street's own lanes.
pub(super) fn offset_line(points: &[Vec2], offset: f32, wide: f32) -> Vec<Vec2> {
    let mut line = offset_path(points, offset);
    // Each bend, with the tangent of half its turn.
    let bends: Vec<(usize, Vec2, f32)> = (0..points.len()).filter_map(|i| bend(points, i).map(|(d0, d1)| (i, d1, d0.perp_dot(d1) / (1.0 + d0.dot(d1)).max(1e-3)))).collect();
    if bends.is_empty() {
        return line;
    }
    let mut along = vec![0.0f32];
    for w in points.windows(2) {
        along.push(along[along.len() - 1] + w[0].distance(w[1]));
    }
    for (k, &(i, on, half)) in bends.iter().enumerate().filter(|(_, b)| b.2 * offset > 0.0) {
        // Its sidewalk's corner has to have room on both legs: up to the next
        // bend, and only half way to one that turns the same way.
        let room = |next: Option<&(usize, Vec2, f32)>, end: usize| next.map_or((along[i] - along[end]).abs(), |b| (along[i] - along[b.0]).abs() * if b.2 * half > 0.0 { 0.5 } else { 1.0 });
        let real = |b: &&(usize, Vec2, f32)| b.2.abs() > 0.1;
        if (wide.abs() + SIDEWALK) * half.abs() > room(bends[..k].iter().rev().find(real), 0).min(room(bends[k + 1..].iter().find(real), points.len() - 1)) - 0.5 {
            continue;
        }
        let back = (offset * half).abs();
        let corner = if half.abs() > 3f32.sqrt() { points[i] + on * back + on.perp() * offset } else { line[i] };
        let near = |j: &usize| (along[*j] - along[i]).abs() < back;
        (0..i).rev().take_while(near).chain((i..points.len()).take_while(near)).for_each(|j| line[j] = corner);
    }
    line
}

/// How far from bend `i` toward the point `j` next to it the inside of a
/// street is back at the way's own height: a little past the inner corner of its
/// sidewalk (`own_height_from`). `None` where the leg ends before that.
fn back_on(points: &[Vec2], i: usize, j: usize, wide: f32) -> Option<f32> {
    let (d0, d1) = bend(points, i)?;
    // (By the tangent of half the bend.)
    let corner = (wide.abs() + SIDEWALK) * d0.perp_dot(d1).abs() / (1.0 + d0.dot(d1)).max(1e-3);
    let leg = points[i].distance(points[j]);
    // (Short of the leg's middle where it bends again at its other end.)
    let own = nd_sim::landscape::own_height_from(corner);
    let on = if bend(points, j).is_some() { own.min(leg * 0.45) } else { own };
    (on > corner + (corner * 0.1).min(0.5) && on < leg - 0.5).then_some(on)
}

/// The directions into and out of point `i`, if the way bends there by more
/// than about three degrees.
pub(super) fn bend(points: &[Vec2], i: usize) -> Option<(Vec2, Vec2)> {
    if i == 0 || i + 1 >= points.len() {
        return None;
    }
    let (d0, d1) = ((points[i] - points[i - 1]).normalize_or_zero(), (points[i + 1] - points[i]).normalize_or_zero());
    (d0.perp_dot(d1).abs() > 0.05).then_some((d0, d1))
}

/// A run's height profile with its legs binned on a grid, so lifting every
/// vertex drawn for the run costs a few leg tests each instead of one per
/// leg of the run. Setting runs on their profile used to scan the whole run
/// per vertex: the 10 km highway has ~90 legs and tens of thousands of
/// vertices (barrier pieces every 2 m), and with relief on every road edit
/// stalled the frame for about a second.
///
/// Each leg is listed in every cell within `reach` of it, so for a vertex
/// within `reach` of the run its nearest leg is among its cell's candidates
/// and the answer is exactly [`profile_height`]'s (candidates are kept in
/// leg order, and both share a point between two legs out the same way:
/// `Nearest`). Anything farther out (nothing a street draws) falls back to
/// the full scan.
pub struct RunProfile<'a> {
    pub(super) points: &'a [Vec2],
    pub(super) z: &'a [f32],
    pub(super) cell: f32,
    pub(super) reach: f32,
    pub(super) cells: std::collections::HashMap<(i32, i32), Vec<u32>>,
    bends: Bends,
}

/// [r46-tables] The bends of a run whose two legs are not at one height beside each
/// other: on the inside of one the street goes over evenly from the one to the other
/// (`InBend`), and whoever is on it with it.
#[derive(Default)]
struct Bends {
    /// How far along the run each point of its profile is, m. Empty: no such bend.
    along: Vec<f32>,
    /// Which piece between two of the run's nodes each leg of the profile belongs to.
    piece: Vec<usize>,
    /// The bend at each of the run's nodes.
    at: Vec<Option<Bend>>,
}

struct Bend {
    pos: Vec2,
    /// Back along the piece before it and on along the piece after it, and how long
    /// they are.
    legs: [Vec2; 2],
    len: [f32; 2],
    /// Where it is along the run, m.
    along: f32,
    /// How far the street reaches to each side with its sidewalk, m.
    wide: f32,
}

impl Bends {
    /// The height at `along` the run.
    fn own(&self, z: &[f32], along: f32) -> f32 {
        let i = self.along.partition_point(|a| *a <= along).clamp(1, self.along.len() - 1);
        let (a, b) = (self.along[i - 1], self.along[i]);
        z[i - 1] + (z[i] - z[i - 1]) * ((along - a) / (b - a).max(1e-3)).clamp(0.0, 1.0)
    }

    fn own_beside(&self, z: &[f32], b: &Bend, leg: usize, s: f32) -> f32 {
        self.own(z, b.along + if leg == 0 { -s.min(b.len[0]) } else { s.min(b.len[1]) })
    }

    /// The height at `p` beside leg `leg` of the profile, if that is inside a bend.
    fn height(&self, z: &[f32], leg: usize, p: Vec2) -> Option<f32> {
        let k = *self.piece.get(leg)?;
        let within = [k, k + 1].into_iter().filter_map(|n| {
            let b = self.at.get(n)?.as_ref()?;
            Some((nd_sim::landscape::InBend::find(p - b.pos, b.legs, [b.wide; 2], b.len)?, b))
        });
        let (at, b) = within.max_by(|x, y| x.0.share.total_cmp(&y.0.share))?;
        Some(at.height(|leg, s| self.own_beside(z, b, leg, s)))
    }
}

impl<'a> RunProfile<'a> {
    /// Below this many legs the plain scan is as quick as the grid.
    const SMALL: usize = 6;

    pub fn new(points: &'a [Vec2], z: &'a [f32], reach: f32) -> Self {
        let cell = 24.0f32;
        let mut cells: std::collections::HashMap<(i32, i32), Vec<u32>> = Default::default();
        if points.len() > Self::SMALL + 1 && z.len() == points.len() {
            // The farthest a cell's corner lies from its centre: a cell is
            // listed for a leg if any point of it may be within `reach`.
            let slack = reach + cell * std::f32::consts::FRAC_1_SQRT_2;
            for (i, w) in points.windows(2).enumerate() {
                let lo = w[0].min(w[1]) - Vec2::splat(reach);
                let hi = w[0].max(w[1]) + Vec2::splat(reach);
                let (x0, y0) = ((lo.x / cell).floor() as i32, (lo.y / cell).floor() as i32);
                let (x1, y1) = ((hi.x / cell).floor() as i32, (hi.y / cell).floor() as i32);
                for cx in x0..=x1 {
                    for cy in y0..=y1 {
                        let c = Vec2::new((cx as f32 + 0.5) * cell, (cy as f32 + 0.5) * cell);
                        if nd_sim::roads::project_on_segment(c, w[0], w[1]).1.distance(c) <= slack {
                            cells.entry((cx, cy)).or_default().push(i as u32);
                        }
                    }
                }
            }
        }
        Self { points, z, cell, reach, cells, bends: Bends::default() }
    }

    /// [r46-tables] The same for a street that bends at some of its `nodes` (they are
    /// all points of the profile) and reaches `wide` to each side with its sidewalk.
    pub fn with_bends(mut self, nodes: &[Vec2], wide: f32) -> Self {
        if nodes.len() < 3 || self.z.len() != self.points.len() || !self.climbs() {
            return self;
        }
        let mut bends = Bends { along: vec![0.0], ..Default::default() };
        let mut k = 0;
        for w in self.points.windows(2) {
            bends.along.push(bends.along[bends.along.len() - 1] + w[0].distance(w[1]));
            bends.piece.push(k);
            k += usize::from(nodes.get(k + 1) == Some(&w[1]));
        }
        for n in 0..nodes.len() {
            let bend = (n > 0 && n + 1 < nodes.len()).then(|| {
                let (pos, to) = (nodes[n], [nodes[n - 1] - nodes[n], nodes[n + 1] - nodes[n]]);
                let i = bends.piece.iter().position(|&k| k == n)?;
                Some(Bend { pos, legs: to.map(|v| v.normalize_or_zero()), len: to.map(|v| v.length()), along: bends.along[i], wide })
            });
            bends.at.push(bend.flatten());
        }
        for n in 0..nodes.len() {
            let apart = bends.at[n].as_ref().is_some_and(|b| {
                let (cos, sin) = (b.legs[0].dot(b.legs[1]), b.legs[0].perp_dot(b.legs[1]).abs());
                let corner = wide * (1.0 + cos) / sin.max(1e-3);
                sin >= 0.05 && [1.0f32, 0.7, 0.4].iter().any(|f| (bends.own_beside(self.z, b, 0, corner * f) - bends.own_beside(self.z, b, 1, corner * f)).abs() > 0.004)
            });
            if !apart {
                bends.at[n] = None;
            }
        }
        if bends.at.iter().any(|b| b.is_some()) {
            self.bends = bends;
        }
        self
    }

    /// Does the run climb at all? (A level one is as true laid with mitered
    /// corners alone.)
    pub(super) fn climbs(&self) -> bool {
        self.z.iter().any(|h| (h - self.z[0]).abs() > 0.05)
    }

    /// The height at the point of the run nearest `p`; inside a bend, between those of
    /// its two legs (`with_bends`).
    pub fn height(&self, p: Vec2) -> f32 {
        let own = self.nearest(p);
        self.bends.height(self.z, own.leg, p).unwrap_or(own.height)
    }

    fn nearest(&self, p: Vec2) -> Nearest {
        if self.cells.is_empty() {
            return nearest_leg(self.points, self.z, p);
        }
        let key = ((p.x / self.cell).floor() as i32, (p.y / self.cell).floor() as i32);
        let mut best = Nearest::default();
        for &i in self.cells.get(&key).map(|v| v.as_slice()).unwrap_or(&[]) {
            best.leg(self.points, self.z, i as usize, p);
        }
        if best.distance <= self.reach {
            best
        } else {
            nearest_leg(self.points, self.z, p)
        }
    }
}
