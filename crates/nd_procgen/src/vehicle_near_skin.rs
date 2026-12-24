//! [r45-cars] Coachwork: how the near vehicles' bodies are built.
//!
//! A body is a **solid** ([`Skin`]): a function that says how far a point
//! lies outside it, put together from a few smooth faces (side, top, nose,
//! tail) with the edges between them rounded to a radius ([`rmax`]). On that
//! solid the car is **drawn**: every sheet-metal panel, window, lamp and
//! grille is a flat outline in a drawing ([`Sheet`]: the side view, the top
//! view, a windshield's slope, or the view unrolled around the bumpers) that
//! is projected onto the solid. A panel follows the body's curves exactly,
//! its normals are the solid's own (so reflections run smoothly over the
//! gaps from one panel to the next), and its edge is a real edge: rolled
//! over, turned in, with a dark gap to its neighbor ([`Hem`]).
//!
//! The same drawing at a coarser grid without hems is the model for the
//! middle distance, so the two never differ in shape.

use super::*;

/// The larger of two distances, the edge where they meet rounded to `r`.
pub(super) fn rmax(a: f32, b: f32, r: f32) -> f32 {
    if r <= 0.0 || a <= -r || b <= -r {
        a.max(b)
    } else {
        ((a + r) * (a + r) + (b + r) * (b + r)).sqrt() - r
    }
}

pub(super) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 0 below `a`, 1 above `b`, smooth between (either order).
pub(super) fn step(a: f32, b: f32, x: f32) -> f32 {
    if (b - a).abs() < 1e-6 {
        return if x < a { 0.0 } else { 1.0 };
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A smooth curve through `(x, value)` keys that never overshoots them
/// (monotone cubic), held flat past its ends.
#[derive(Clone, Debug)]
pub(super) struct Curve {
    /// Place, value and slope.
    keys: Vec<(f32, f32, f32)>,
    /// How many there are to the meter where they stand evenly (0: they
    /// have to be searched).
    even: f32,
}

impl Curve {
    pub fn new(keys: &[(f32, f32)]) -> Curve {
        let mut k = keys.to_vec();
        k.sort_by(|a, b| a.0.total_cmp(&b.0));
        k.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-4);
        let n = k.len();
        let slope: Vec<f32> = k.windows(2).map(|w| (w[1].1 - w[0].1) / (w[1].0 - w[0].0)).collect();
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let m = if n < 2 {
                0.0
            } else if i == 0 {
                slope[0]
            } else if i == n - 1 {
                slope[n - 2]
            } else if slope[i - 1] * slope[i] <= 0.0 {
                0.0
            } else {
                let (h0, h1) = (k[i].0 - k[i - 1].0, k[i + 1].0 - k[i].0);
                let (w1, w2) = (2.0 * h1 + h0, h1 + 2.0 * h0);
                (w1 + w2) / (w1 / slope[i - 1] + w2 / slope[i])
            };
            out.push((k[i].0, k[i].1, m));
        }
        Curve { keys: out, even: 0.0 }
    }

    /// The line from key to key with every corner rounded off evenly over
    /// up to `r` to both sides. It bends only the way the keys do and never
    /// starts bending all at once, so reflections run over sheet metal drawn
    /// with it without a dent; it cuts the corners a little.
    pub fn flowing(keys: &[(f32, f32)], r: f32) -> Curve {
        let mut k = keys.to_vec();
        k.sort_by(|a, b| a.0.total_cmp(&b.0));
        k.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-4);
        let leg: Vec<(f32, f32)> = k.windows(2).map(|w| (w[1].0 - w[0].0, (w[1].1 - w[0].1) / (w[1].0 - w[0].0))).collect();
        // Where it turns, by how much, and how wide the turn is.
        let turns: Vec<(f32, f32, f32)> = leg.windows(2).zip(&k[1..]).map(|(l, q)| (q.0, l[1].1 - l[0].1, r.min(0.8 * l[0].0.min(l[1].0)))).collect();
        let (x0, x1) = (k[0].0, k[k.len() - 1].0);
        let fine = turns.iter().map(|t| t.2).fold(r, f32::min) * 0.5;
        let n = ((x1 - x0) / fine).ceil().clamp(1.0, 96.0) as usize;
        Curve {
            even: n as f32 / (x1 - x0),
            keys: (0..=n)
                .map(|i| {
                    let x = lerp(x0, x1, i as f32 / n as f32);
                    let (mut y, mut m) = (k[0].1 + leg[0].1 * (x - x0), leg[0].1);
                    for &(at, turn, r) in &turns {
                        let v = ((x - at) / r).clamp(-1.0, 1.0);
                        y += turn * if v >= 1.0 { x - at } else { r * (0.1875 + v * (0.5 + v * (0.375 - v * v * 0.0625))) };
                        m += turn * (0.5 + v * (0.75 - v * v * 0.25));
                    }
                    (x, y, m)
                })
                .collect(),
        }
    }

    /// Straight from key to key (in rising order), each corner turned
    /// within `r` of it.
    pub fn folded(keys: &[(f32, f32)], r: f32) -> Curve {
        let on = |j: usize, x: f32| (x, lerp(keys[j].1, keys[j + 1].1, (x - keys[j].0) / (keys[j + 1].0 - keys[j].0)));
        let n = keys.len();
        let mut out = Vec::with_capacity(n * 4);
        for (i, &(x, v)) in keys.iter().enumerate() {
            if i == 0 || i + 1 == n {
                out.push((x, v));
            } else {
                out.extend([on(i - 1, x - r * 2.0), on(i - 1, x - r), on(i, x + r), on(i, x + r * 2.0)]);
            }
        }
        Curve::new(&out)
    }

    /// Where its keys are.
    pub fn keys(&self) -> impl Iterator<Item = f32> + '_ {
        self.keys.iter().map(|k| k.0)
    }

    pub fn at(&self, x: f32) -> f32 {
        let k = &self.keys;
        if x <= k[0].0 {
            return k[0].1;
        }
        if x >= k[k.len() - 1].0 {
            return k[k.len() - 1].1;
        }
        let i = if self.even > 0.0 { (((x - k[0].0) * self.even) as usize + 1).min(k.len() - 1) } else { k.partition_point(|q| q.0 < x) };
        let (a, b) = (k[i - 1], k[i]);
        let h = b.0 - a.0;
        let t = (x - a.0) / h;
        let (t2, t3) = (t * t, t * t * t);
        a.1 * (2.0 * t3 - 3.0 * t2 + 1.0) + a.2 * h * (t3 - 2.0 * t2 + t) + b.1 * (3.0 * t2 - 2.0 * t3) + b.2 * h * (t3 - t2)
    }
}

/// A solid by how far a point lies outside it (negative inside).
pub(super) struct Skin<'a> {
    pub d: &'a (dyn Fn(Vec3) -> f32 + 'a),
}

impl Skin<'_> {
    /// Where the ray from `o` (outside) along `dir` first meets the solid;
    /// the nearest it comes to it when it passes by.
    pub fn hit(&self, o: Vec3, dir: Vec3) -> Vec3 {
        let (mut t0, mut f0) = (0.0f32, (self.d)(o));
        let mut near = (f0.abs(), 0.0f32);
        // On by a little less than the distance left, so a lip with a
        // hollow under it is not jumped.
        for _ in 0..48 {
            if f0 <= 0.0 || t0 > 2.6 {
                break;
            }
            let t1 = t0 + (f0 * 0.9).max(0.0012);
            let f1 = (self.d)(o + dir * t1);
            if f1.abs() < near.0 {
                near = (f1.abs(), t1);
            }
            if f1 <= 0.0 {
                // Between the two: false position, halving the end that stays.
                let (mut a, mut fa, mut b, mut fb) = (t0, f0, t1, f1);
                for _ in 0..12 {
                    let t = if fa - fb > 1e-9 { a + (b - a) * fa / (fa - fb) } else { (a + b) * 0.5 };
                    let f = (self.d)(o + dir * t);
                    if f.abs() < 3e-5 {
                        return o + dir * t;
                    }
                    if f > 0.0 {
                        (a, fa) = (t, f);
                        fb *= 0.5;
                    } else {
                        (b, fb) = (t, f);
                        fa *= 0.5;
                    }
                }
                return o + dir * ((a + b) * 0.5);
            }
            (t0, f0) = (t1, f1);
        }
        o + dir * near.1
    }

    /// The way out of the solid at `p`.
    pub fn normal(&self, p: Vec3) -> Vec3 {
        let h = 0.0007;
        let g = |v: Vec3| (self.d)(p + v * h) - (self.d)(p - v * h);
        Vec3::new(g(Vec3::X), g(Vec3::Y), g(Vec3::Z)).normalize_or(Vec3::Y)
    }
}

/// A vertex color carrying what the part is (`kind`) and how much light
/// reaches it (`ao`, 1 open) until the tag pass reads them
/// ([`super::tag_parts_to`]).
pub(super) fn part(c: [f32; 3], kind: u8, ao: f32) -> [f32; 4] {
    [c[0], c[1], c[2], PART_BASE + kind as f32 + ao.clamp(0.0, 1.0) * 0.98]
}

/// Alphas from here up carry a part's kind and light ([`part`]).
pub(super) const PART_BASE: f32 = 10.0;

/// A part's kind and light, if `a` carries them.
pub(super) fn part_of(a: f32) -> Option<(u8, f32)> {
    (a >= PART_BASE).then(|| {
        let v = a - PART_BASE;
        let k = v.floor();
        (k as u8, ((v - k) / 0.98).clamp(0.0, 1.0))
    })
}

/// A painted part in the open.
pub(super) fn paint(c: [f32; 3]) -> [f32; 4] {
    part(c, kind::PAINT, 1.0)
}

/// Dark plastic, `ao` open to the sky.
pub(super) fn plastic(ao: f32) -> [f32; 4] {
    part(TRIM, kind::TRIM, ao)
}

/// Galvanized steel.
pub(super) fn steel(ao: f32) -> [f32; 4] {
    part([0.35, 0.355, 0.365], kind::ALLOY, ao)
}

/// Not turned.
pub(super) const ID: glam::Quat = glam::Quat::IDENTITY;

pub(super) fn mix_hash(a: u64, b: u64) -> u64 {
    let mut h = a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.wrapping_add(0x51).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    h ^= h >> 31;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^ (h >> 29)
}

/// 0 to 1 from two numbers.
pub(super) fn dice(a: u64, b: u64) -> f32 {
    (mix_hash(a, b) >> 40) as f32 / (1u64 << 24) as f32
}

/// `c` with its light scaled by `k`.
pub(super) fn shade(c: [f32; 4], k: f32) -> [f32; 4] {
    match part_of(c[3]) {
        Some((kind, ao)) => part([c[0], c[1], c[2]], kind, ao * k),
        None => [c[0], c[1], c[2], c[3]],
    }
}

/// A corner of an outline: where in the drawing, and whether the edge from
/// it to the next corner is hemmed (a cut in the metal) or runs on into the
/// next panel.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pt {
    pub q: Vec2,
    pub hem: bool,
}

/// A hemmed corner.
pub(super) fn pt(a: f32, b: f32) -> Pt {
    Pt { q: Vec2::new(a, b), hem: true }
}

/// A corner whose edge onward is not a cut.
pub(super) fn open(a: f32, b: f32) -> Pt {
    Pt { q: Vec2::new(a, b), hem: false }
}

/// Round an outline's corners: each to its radius (the last is used for
/// the rest), as far as its edges allow.
pub(super) fn rounded(pts: &[Pt], radii: &[f32]) -> Vec<Pt> {
    let n = pts.len();
    let mut out = Vec::with_capacity(n * 4);
    for i in 0..n {
        let r = radii.get(i).or(radii.last()).copied().unwrap_or(0.0);
        let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let (u, v) = (a.q - b.q, c.q - b.q);
        let (lu, lv) = (u.length(), v.length());
        if r < 1e-3 || lu < 1e-4 || lv < 1e-4 {
            out.push(b);
            continue;
        }
        let (u, v) = (u / lu, v / lv);
        let cos = u.dot(v).clamp(-1.0, 1.0);
        if cos < -0.995 {
            out.push(b);
            continue;
        }
        // Tangent length for the radius.
        let half = (cos.acos() * 0.5).max(0.05);
        let t = (r / half.tan()).min(lu * 0.48).min(lv * 0.48);
        let (p, q) = (b.q + u * t, b.q + v * t);
        let k = if r > 0.05 { 5 } else { 3 };
        for j in 0..=k {
            let s = j as f32 / k as f32;
            // A quadratic through the corner: tangent to both edges.
            let x = p.lerp(b.q, s).lerp(b.q.lerp(q, s), s);
            out.push(Pt { q: x, hem: if j == k { b.hem } else { a.hem || b.hem } });
        }
    }
    out
}

/// An outline with no edge longer than `max`.
pub(super) fn dense(pts: &[Pt], max: f32) -> Vec<Pt> {
    let n = pts.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let k = ((a.q.distance(b.q) / max).ceil() as usize).clamp(1, 64);
        for j in 0..k {
            out.push(Pt { q: a.q.lerp(b.q, j as f32 / k as f32), hem: a.hem });
        }
    }
    out
}

/// How a panel's cut edges are finished.
#[derive(Clone, Copy, Debug)]
pub(super) enum Hem {
    /// `half` a gap in from the outline (its neighbor keeps as far on the
    /// other side), rolled over within `roll`, turned in `depth` (in the
    /// panel's color unless `wall` says otherwise), then, if it has one, a
    /// floor under the gap.
    Cut { half: f32, roll: f32, depth: f32, wall: Option<[f32; 4]>, floor: Option<[f32; 4]> },
    /// A dark line of this width painted along the edge.
    Line(f32),
}

/// The bottom of a gap.
pub(super) const GAP: [f32; 4] = [0.012, 0.012, 0.013, PART_BASE + kind::TRIM as f32 + 0.1];

impl Hem {
    /// A shut line between two panels.
    pub const CUT: Hem = Hem::Cut { half: 0.0024, roll: 0.0030, depth: 0.016, wall: None, floor: Some(GAP) };
    /// An edge that only turns in.
    pub fn lip(roll: f32, depth: f32, wall: Option<[f32; 4]>) -> Hem {
        Hem::Cut { half: 0.0, roll, depth, wall, floor: None }
    }
}

/// Signed area of an outline.
pub(super) fn area(p: &[Vec2]) -> f32 {
    let n = p.len();
    (0..n).map(|i| p[i].perp_dot(p[(i + 1) % n])).sum::<f32>() * 0.5
}

/// What is left of the line through `a` and `b` of an area bounded by
/// `rings` (the outside counter-clockwise, holes clockwise), added to `out`
/// as simple outlines; the edges along the line are not cuts. A ring that
/// does not reach the line stays as it is.
fn split(rings: &[Vec<Pt>], a: Vec2, b: Vec2, out: &mut Vec<Vec<Pt>>) {
    let e = (b - a).normalize_or(Vec2::X);
    // The runs of corners on the kept side, each from where an outline
    // comes over the line to where it goes back.
    let mut runs: Vec<Vec<Pt>> = Vec::new();
    for poly in rings {
        let n = poly.len();
        let side: Vec<f32> = poly.iter().map(|p| e.perp_dot(p.q - a)).collect();
        let inside = |i: usize| side[i] >= -1e-7;
        if (0..n).all(inside) {
            out.push(poly.clone());
            continue;
        }
        let Some(first) = (0..n).find(|&i| !inside(i) && inside((i + 1) % n)) else { continue };
        for k in 0..n {
            let (i, j) = ((first + k) % n, (first + k + 1) % n);
            let cross = |hem: bool| Pt { q: poly[i].q.lerp(poly[j].q, (side[i] / (side[i] - side[j])).clamp(0.0, 1.0)), hem };
            match (inside(i), inside(j)) {
                (false, true) => runs.push(vec![cross(poly[i].hem), poly[j]]),
                (true, true) => runs.last_mut().expect("a run has begun").push(poly[j]),
                (true, false) => runs.last_mut().expect("a run has begun").push(cross(false)),
                (false, false) => {}
            }
        }
    }
    // Along the line the ends pair up: between the first and the second
    // the area is inside, between the second and the third it is not.
    let mut ends: Vec<(f32, usize, bool)> = Vec::with_capacity(runs.len() * 2);
    for (i, r) in runs.iter().enumerate() {
        ends.push((e.dot(r[0].q - a), i, true));
        ends.push((e.dot(r[r.len() - 1].q - a), i, false));
    }
    ends.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut next = vec![usize::MAX; runs.len()];
    for p in ends.chunks_exact(2) {
        match (p[0].2, p[1].2) {
            (true, false) => next[p[1].1] = p[0].1,
            (false, true) => next[p[0].1] = p[1].1,
            // Two of a kind side by side (ends that coincide): each run is
            // closed on itself.
            _ => {}
        }
    }
    for i in 0..next.len() {
        if next[i] == usize::MAX {
            next[i] = i;
        }
    }
    let mut done = vec![false; runs.len()];
    for i in 0..runs.len() {
        let (mut j, mut ring) = (i, Vec::new());
        while !done[j] {
            done[j] = true;
            ring.extend_from_slice(&runs[j]);
            j = next[j];
        }
        if ring.len() >= 3 {
            out.push(ring);
        }
    }
}

/// Whether `p` lies in an outline.
fn within(ring: &[Pt], p: Vec2) -> bool {
    let n = ring.len();
    (0..n).filter(|&i| {
        let (a, b) = (ring[i].q, ring[(i + 1) % n].q);
        (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
    }).count() % 2 == 1
}

/// The parts of an outline below and above the height `y`.
pub(super) fn cut_level(ring: &[Pt], y: f32) -> (Vec<Vec<Pt>>, Vec<Vec<Pt>>) {
    let ring = [turned_to(ring, true)];
    let (mut below, mut above) = (Vec::new(), Vec::new());
    split(&ring, Vec2::new(0.0, y), Vec2::new(1.0, y), &mut above);
    split(&ring, Vec2::new(1.0, y), Vec2::new(0.0, y), &mut below);
    (below, above)
}

/// An outline turned to run counter-clockwise (or clockwise), each edge
/// keeping its hem.
fn turned_to(pts: &[Pt], ccw: bool) -> Vec<Pt> {
    let ring: Vec<Vec2> = pts.iter().map(|p| p.q).collect();
    if (area(&ring) > 0.0) == ccw {
        return pts.to_vec();
    }
    let n = pts.len();
    (0..n).map(|i| Pt { q: pts[(n - i) % n].q, hem: pts[(2 * n - i - 1) % n].hem }).collect()
}

/// An outline with holes in it as outlines without: cut apart through the
/// middle of each hole (the cuts are not edges of the panel).
pub(super) fn carve(outer: &[Pt], holes: &[Vec<Pt>]) -> Vec<Vec<Pt>> {
    let outer = turned_to(outer, true);
    let Some(h) = holes.first() else { return vec![outer] };
    let (lo, hi) = h.iter().fold((f32::MAX, f32::MIN), |r, p| (r.0.min(p.q.y), r.1.max(p.q.y)));
    let mut rings = vec![outer];
    rings.extend(holes.iter().map(|h| turned_to(h, false)));
    // Clear of every level edge: a cut beside one leaves a sliver.
    let clear = |y: f32| {
        rings.iter().flat_map(|r| (0..r.len()).map(move |i| (r[i].q, r[(i + 1) % r.len()].q))).filter(|(a, b)| (a.y - b.y).abs() < (a.x - b.x).abs() * 0.1).map(|(a, b)| (a.y - y).abs().min((b.y - y).abs())).fold(f32::MAX, f32::min)
    };
    let mut y = (lo + hi) * 0.5;
    for k in [0.42, 0.58, 0.34, 0.66, 0.26, 0.74] {
        if clear(y) > 0.015 {
            break;
        }
        let v = lerp(lo, hi, k);
        if clear(v) > clear(y) {
            y = v;
        }
    }
    let mut out = Vec::new();
    for (a, b) in [(Vec2::new(0.0, y), Vec2::new(1.0, y)), (Vec2::new(1.0, y), Vec2::new(0.0, y))] {
        let mut parts = Vec::new();
        split(&rings, a, b, &mut parts);
        // Holes the line missed belong to the part they lie in.
        let (outers, inner): (Vec<_>, Vec<_>) = parts.into_iter().partition(|p| area(&p.iter().map(|p| p.q).collect::<Vec<_>>()) > 0.0);
        for o in outers {
            let own: Vec<Vec<Pt>> = inner.iter().filter(|h| within(&o, h[0].q)).cloned().collect();
            out.extend(carve(&o, &own));
        }
    }
    out
}

/// Triangles of a simple polygon (any winding), tolerant of doubled points.
fn ears(poly: &[Vec2]) -> Vec<[usize; 3]> {
    let mut idx: Vec<usize> = Vec::with_capacity(poly.len());
    for i in 0..poly.len() {
        if idx.last().is_none_or(|&l: &usize| poly[l].distance_squared(poly[i]) > 1e-10) {
            idx.push(i);
        }
    }
    while idx.len() > 1 && poly[idx[0]].distance_squared(poly[idx[idx.len() - 1]]) <= 1e-10 {
        idx.pop();
    }
    let mut out = Vec::new();
    if idx.len() < 3 {
        return out;
    }
    let ring: Vec<Vec2> = idx.iter().map(|&i| poly[i]).collect();
    if area(&ring) < 0.0 {
        idx.reverse();
    }
    while idx.len() > 3 {
        let n = idx.len();
        let mut best: Option<(f32, usize)> = None;
        for i in 0..n {
            let (a, b, c) = (poly[idx[(i + n - 1) % n]], poly[idx[i]], poly[idx[(i + 1) % n]]);
            let cross = (b - a).perp_dot(c - b);
            if cross <= 1e-9 {
                // A straight corner goes when nothing better is left, one
                // that turns back on itself at once.
                if cross.abs() <= 1e-9 {
                    if (a - b).dot(c - b) > 0.0 {
                        best = Some((-1.0, i));
                        break;
                    }
                    if best.is_none() {
                        best = Some((-1.0, i));
                    }
                }
                continue;
            }
            let inside = idx.iter().enumerate().any(|(k, &j)| {
                if k == i || k == (i + 1) % n || k == (i + n - 1) % n {
                    return false;
                }
                let p = poly[j];
                (b - a).perp_dot(p - a) > 1e-9 && (c - b).perp_dot(p - b) > 1e-9 && (a - c).perp_dot(p - c) > 1e-9
            });
            if inside {
                continue;
            }
            // The fattest ear first.
            let longest = (b - a).length_squared().max((c - b).length_squared()).max((a - c).length_squared());
            let q = cross / longest.max(1e-12);
            if best.is_none_or(|(s, _)| q > s) {
                best = Some((q, i));
            }
        }
        let Some((s, i)) = best else { break };
        if s >= 0.0 {
            out.push([idx[(i + n - 1) % n], idx[i], idx[(i + 1) % n]]);
        }
        idx.remove(i);
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

/// Outlines that cross themselves, found while a test or a probe builds
/// (such a panel would come out torn): where each was drawn and crosses.
#[cfg(any(test, feature = "probes"))]
pub(super) mod crossed {
    use super::*;
    thread_local! {
        pub static FOUND: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    /// The cells of a face must add up to its outline.
    pub fn covered(want: f32, got: f32, at: &std::panic::Location) {
        if (want - got).abs() > want.abs() * 0.01 + 2e-5 {
            FOUND.with_borrow_mut(|v| v.push(format!("{}:{} covers {got:.4} of {want:.4}", at.file().rsplit(['/', '\\']).next().unwrap_or(""), at.line())));
        }
    }
    pub fn look(p: &[Pt], at: &std::panic::Location) {
        let n = p.len();
        for i in 0..n {
            let (a, b) = (p[i].q, p[(i + 1) % n].q);
            for j in i + 2..n {
                if i == 0 && j == n - 1 {
                    continue;
                }
                let (c, d) = (p[j].q, p[(j + 1) % n].q);
                let (e, f) = (b - a, d - c);
                let k = e.perp_dot(f);
                if k.abs() < 1e-12 {
                    continue;
                }
                let (t, u) = ((c - a).perp_dot(f) / k, (c - a).perp_dot(e) / k);
                if t > 1e-3 && t < 1.0 - 1e-3 && u > 1e-3 && u < 1.0 - 1e-3 {
                    let x = a + e * t;
                    FOUND.with_borrow_mut(|v| v.push(format!("{}:{} at ({:.3}, {:.3}), edges {i} and {j} of {n}", at.file().rsplit(['/', '\\']).next().unwrap_or(""), at.line(), x.x, x.y)));
                    return;
                }
            }
        }
    }
}

/// A row of a sheet's grid: its height along the drawing.
pub(super) type Row<'a> = Box<dyn Fn(f32) -> f32 + 'a>;

/// A drawing laid on a solid: where each of its points looks from and
/// which way, and the grid its panels are divided by (columns, and rows
/// that may follow the body's lines).
pub(super) struct Sheet<'a> {
    pub skin: &'a Skin<'a>,
    pub ray: Box<dyn Fn(Vec2) -> (Vec3, Vec3) + 'a>,
    pub cols: Vec<f32>,
    pub rows: Vec<Row<'a>>,
}

/// Evenly spaced grid lines from `a` to `b`, about `step` apart.
pub(super) fn lines(a: f32, b: f32, step: f32) -> Vec<f32> {
    let n = (((b - a).abs() / step).ceil() as usize).max(1);
    (0..=n).map(|i| lerp(a, b, i as f32 / n as f32)).collect()
}

/// Flat rows of a grid.
pub(super) fn flat_rows<'a>(v: Vec<f32>) -> Vec<Row<'a>> {
    v.into_iter().map(|y| Box::new(move |_| y) as Row<'a>).collect()
}

impl<'a> Sheet<'a> {
    pub fn new(skin: &'a Skin<'a>, ray: impl Fn(Vec2) -> (Vec3, Vec3) + 'a, mut cols: Vec<f32>, rows: Vec<Row<'a>>) -> Sheet<'a> {
        cols.sort_by(f32::total_cmp);
        cols.dedup_by(|a, b| (*a - *b).abs() < 0.012);
        Sheet { skin, ray: Box::new(ray), cols, rows }
    }

    /// The side view `(x, y)` from the right.
    pub fn side(skin: &'a Skin<'a>, from: f32, cols: Vec<f32>, rows: Vec<Row<'a>>) -> Sheet<'a> {
        Sheet::new(skin, move |q| (Vec3::new(q.x, q.y, from), -Vec3::Z), cols, rows)
    }

    /// The top view `(x, z)`.
    pub fn top(skin: &'a Skin<'a>, from: f32, cols: Vec<f32>, rows: Vec<Row<'a>>) -> Sheet<'a> {
        Sheet::new(skin, move |q| (Vec3::new(q.x, from, q.y), -Vec3::Y), cols, rows)
    }

    /// Where a point of the drawing lands, and the way out there.
    pub fn at(&self, q: Vec2) -> (Vec3, Vec3) {
        let (o, d) = (self.ray)(q);
        let p = self.skin.hit(o, d);
        (p, self.skin.normal(p))
    }

    /// Where a point lands, its normal taken a hair toward `inside` (so the
    /// two sides of a crease each keep their own).
    fn at_from(&self, q: Vec2, inside: Vec2) -> (Vec3, Vec3) {
        let (o, d) = (self.ray)(q);
        let p = self.skin.hit(o, d);
        let to = inside - q;
        let l = to.length();
        if l < 1e-5 {
            return (p, self.skin.normal(p));
        }
        let (o, d) = (self.ray)(q + to * (0.0016 / l).min(0.5));
        (p, self.skin.normal(self.skin.hit(o, d)))
    }

    /// The panel `out` in color `c`, lifted `lift` off the solid (negative:
    /// set into it), its cut edges finished as `hem`. With `back` it is
    /// seen from the inside.
    #[track_caller]
    pub fn panel(&self, m: &mut MeshData, out: &[Pt], c: [f32; 4], lift: f32, hem: Option<Hem>, back: bool) {
        #[cfg(any(test, feature = "probes"))]
        crossed::look(out, std::panic::Location::caller());
        let pts = turned_to(out, true);
        let n = pts.len();
        if n < 3 {
            return;
        }
        let (half, roll) = match hem {
            Some(Hem::Cut { half, roll, .. }) => (half, roll),
            _ => (0.0, 0.0),
        };
        // The outline drawn in by `d` along its cut edges.
        let drawn_in = |d: f32| -> Vec<Vec2> {
            (0..n)
                .map(|i| {
                    if d <= 0.0 {
                        return pts[i].q;
                    }
                    let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
                    let (e0, e1) = ((b.q - a.q).normalize_or_zero(), (c.q - b.q).normalize_or_zero());
                    let (n0, n1) = (e0.perp(), e1.perp());
                    match (a.hem, b.hem) {
                        (true, true) => {
                            let s = n0 + n1;
                            let l = s.length();
                            if l < 0.3 { b.q + n0 * d } else { b.q + s / l * (d / (l * 0.5)).min(d * 2.2) }
                        }
                        (true, false) => b.q + e1 * (d / n0.dot(e1).abs().max(0.45)),
                        (false, true) => b.q - e0 * (d / n1.dot(-e0).abs().max(0.45)),
                        (false, false) => b.q,
                    }
                })
                .collect()
        };
        let edge = drawn_in(half);
        // The face's own outline: rolled in from the cut.
        let inset = drawn_in(half + roll);
        let lo = inset.iter().copied().fold(Vec2::splat(f32::MAX), Vec2::min);
        let hi = inset.iter().copied().fold(Vec2::splat(f32::MIN), Vec2::max);
        let place = |(p, n): (Vec3, Vec3)| (p + n * lift, if back { -n } else { n });
        // ── the face, cell by cell ──
        #[cfg(any(test, feature = "probes"))]
        let mut covered = 0.0f32;
        let nc = self.cols.len();
        let (mut column, mut cell, mut tmp) = (Vec::new(), Vec::new(), Vec::new());
        let whole = [inset.iter().map(|&q| Pt { q, hem: false }).collect::<Vec<Pt>>()];
        for i in 0..nc + 1 {
            // The first and last columns run on past the grid.
            let a0 = if i == 0 { lo.x - 1.0 } else { self.cols[i - 1] };
            let a1 = if i == nc { hi.x + 1.0 } else { self.cols[i] };
            if a1 <= lo.x || a0 >= hi.x || a1 <= a0 {
                continue;
            }
            tmp.clear();
            split(&whole, Vec2::new(a0, 1.0), Vec2::new(a0, 0.0), &mut tmp);
            column.clear();
            split(&tmp, Vec2::new(a1, 0.0), Vec2::new(a1, 1.0), &mut column);
            let (ra, rb) = (if i == 0 { a1 } else { a0 }, if i == nc { a0 } else { a1 });
            let nr = self.rows.len();
            for k in 0..nr + 1 {
                let below = |r: f32| if k == 0 { lo.y - 1.0 } else { self.rows[k - 1](r) };
                let above = |r: f32| if k == nr { hi.y + 1.0 } else { self.rows[k](r) };
                let (b00, b10, b11, b01) = (below(ra), below(rb), above(rb), above(ra));
                if b11.max(b01) <= lo.y || b00.min(b10) >= hi.y || (b01 <= b00 && b11 <= b10) {
                    continue;
                }
                tmp.clear();
                split(&column, Vec2::new(a0, b00), Vec2::new(a1, b10), &mut tmp);
                cell.clear();
                split(&tmp, Vec2::new(a1, b11), Vec2::new(a0, b01), &mut cell);
                for ring in &cell {
                    let buf: Vec<Vec2> = ring.iter().map(|p| p.q).collect();
                    let buf = &buf;
                    if area(buf) < 1e-7 {
                        continue;
                    }
                    #[cfg(any(test, feature = "probes"))]
                    {
                        covered += ears(buf).iter().map(|t| area(&t.map(|i| buf[i])).abs()).sum::<f32>();
                    }
                    let mid = buf.iter().copied().sum::<Vec2>() / buf.len() as f32;
                    let vs: Vec<(Vec3, Vec3)> = buf.iter().map(|&p| place(self.at_from(p, mid))).collect();
                    let base = m.positions.len() as u32;
                    for v in &vs {
                        push(m, v.0, v.1, c);
                    }
                    for t in ears(buf) {
                        tri(m, base, t, &vs);
                    }
                }
            }
        }
        #[cfg(any(test, feature = "probes"))]
        crossed::covered(area(&inset), covered, std::panic::Location::caller());
        // ── its edges ──
        let (depth, wall, floor) = match hem {
            None => return,
            Some(Hem::Cut { depth, wall, floor, .. }) => (depth, wall.unwrap_or_else(|| shade(c, 0.35)), floor),
            Some(Hem::Line(w)) => {
                for i in 0..n {
                    if !pts[i].hem {
                        continue;
                    }
                    let (a, b) = (pts[i].q, pts[(i + 1) % n].q);
                    let inn = (b - a).normalize_or_zero().perp() * w;
                    // (Clear of the coarse faces beside it, whose bulge would
                    // cut the line into dashes.)
                    let v = [a, b, b + inn, a + inn].map(|q| {
                        let (p, n) = place(self.at(q));
                        (p + n * 0.007, n)
                    });
                    strip4(m, v, GAP);
                }
                return;
            }
        };
        for i in 0..n {
            if !pts[i].hem {
                continue;
            }
            let j = (i + 1) % n;
            let (ia, ib, oa, ob) = (inset[i], inset[j], edge[i], edge[j]);
            // Cut where the grid cuts the face, so the two meet.
            let mut ts = vec![0.0f32, 1.0];
            for &x in &self.cols {
                let t = (x - ia.x) / (ib.x - ia.x);
                if t.is_finite() && t > 0.01 && t < 0.99 {
                    ts.push(t);
                }
            }
            ts.sort_by(f32::total_cmp);
            let spans = ts.clone();
            for w in spans.windows(2) {
                let (p, q) = (ia.lerp(ib, w[0]), ia.lerp(ib, w[1]));
                for r in &self.rows {
                    let (fp, fq) = (p.y - r(p.x), q.y - r(q.x));
                    if (fp > 0.0) != (fq > 0.0) {
                        let s = fp / (fp - fq);
                        if s > 0.01 && s < 0.99 {
                            ts.push(lerp(w[0], w[1], s));
                        }
                    }
                }
            }
            ts.sort_by(f32::total_cmp);
            ts.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
            let ring: Vec<[(Vec3, Vec3); 5]> = ts
                .iter()
                .map(|&t| {
                    let (qi, qo) = (ia.lerp(ib, t), oa.lerp(ob, t));
                    let (pi, ni) = place(self.at(qi));
                    let (po, no) = place(self.at(qo));
                    let mut out = (po - pi).normalize_or_zero();
                    if out == Vec3::ZERO || roll < 1e-4 {
                        // No roll to tell by: square to the edge, on the skin.
                        let e = (ob - oa).normalize_or_zero();
                        let beside = place(self.at(qo - e.perp() * 0.01)).0;
                        out = (po - beside).normalize_or_zero();
                    }
                    let out = (out - no * out.dot(no)).normalize_or_zero();
                    let edge = po - no * roll * 0.45;
                    let foot = po - no * depth;
                    [(pi, ni), (edge, (no + out * 1.3).normalize_or(no)), (edge, out), (foot, out), (foot + out * half * 2.0, no)]
                })
                .collect();
            for w in ring.windows(2) {
                let (a, b) = (&w[0], &w[1]);
                if roll > 1e-4 {
                    strip4(m, [a[0], b[0], b[1], a[1]], c);
                }
                strip4(m, [a[2], b[2], b[3], a[3]], wall);
                if let Some(f) = floor {
                    let up = |v: (Vec3, Vec3), n: Vec3| (v.0, n);
                    strip4(m, [up(a[3], a[4].1), up(b[3], b[4].1), b[4], a[4]], f);
                }
            }
        }
    }

    /// A band `w` wide around the inside of an outline (a window's black
    /// edge), `lift` off the solid.
    pub fn band(&self, m: &mut MeshData, out: &[Pt], w: f32, c: [f32; 4], lift: f32) {
        let mut q: Vec<Vec2> = out.iter().map(|p| p.q).collect();
        if area(&q) < 0.0 {
            q.reverse();
        }
        let n = q.len();
        let inner: Vec<Vec2> = (0..n)
            .map(|i| {
                let (a, b, c) = (q[(i + n - 1) % n], q[i], q[(i + 1) % n]);
                let s = (b - a).normalize_or_zero().perp() + (c - b).normalize_or_zero().perp();
                let l = s.length();
                if l < 0.3 { b } else { b + s / l * (w / (l * 0.5)).min(w * 2.0) }
            })
            .collect();
        for i in 0..n {
            let j = (i + 1) % n;
            let v = [q[i], q[j], inner[j], inner[i]].map(|p| {
                let (p, n) = self.at(p);
                (p + n * lift, n)
            });
            strip4(m, v, c);
        }
    }
}

pub(super) fn push(m: &mut MeshData, p: Vec3, n: Vec3, c: [f32; 4]) -> u32 {
    let i = m.positions.len() as u32;
    m.positions.push(p.to_array());
    m.normals.push(n.to_array());
    m.colors.push(c);
    m.uvs.push([0.0, 0.0]);
    m.tangents.push([1.0, 0.0, 0.0, 1.0]);
    i
}

/// A triangle of the vertices from `base`, wound to face their normals.
fn tri(m: &mut MeshData, base: u32, t: [usize; 3], v: &[(Vec3, Vec3)]) {
    let (a, b, c) = (v[t[0]], v[t[1]], v[t[2]]);
    let g = (b.0 - a.0).cross(c.0 - a.0);
    if g.length_squared() < 1e-14 {
        return;
    }
    let t = t.map(|k| base + k as u32);
    if g.dot(a.1 + b.1 + c.1) >= 0.0 {
        m.indices.extend_from_slice(&[t[0], t[1], t[2]]);
    } else {
        m.indices.extend_from_slice(&[t[0], t[2], t[1]]);
    }
}

/// A four-cornered patch with its own normals.
pub(super) fn strip4(m: &mut MeshData, v: [(Vec3, Vec3); 4], c: [f32; 4]) {
    let base = m.positions.len() as u32;
    for (p, n) in v {
        push(m, p, n, c);
    }
    tri(m, base, [0, 1, 2], &v);
    tri(m, base, [0, 2, 3], &v);
}

/// What was drawn into `m` since it had `from` indices, once more for those
/// who look at it from behind, in color `c`.
pub(super) fn other_side(m: &mut MeshData, from: usize, c: [f32; 4]) {
    let mut to: std::collections::HashMap<u32, u32> = Default::default();
    for t in m.indices[from..].to_vec().chunks_exact(3) {
        let t = [t[0], t[2], t[1]].map(|i| {
            let k = i as usize;
            let (p, n) = (Vec3::from(m.positions[k]), Vec3::from(m.normals[k]));
            *to.entry(i).or_insert_with(|| push(m, p, -n, c))
        });
        m.indices.extend(t);
    }
}

/// A round opening over a wheel (`x` and height of its middle, radius) from
/// its front foot at the height `y0` over the wheel to its rear one, `out`
/// farther out. The opening and the lip around it have the same corners, so
/// neither peeks out beside the other.
pub(super) fn arch_line((x, y, ra): (f32, f32, f32), y0: f32, out: f32, close: bool) -> Vec<Vec2> {
    let n = if close { 22 } else { 8 };
    let t0 = ((y0 - y) / ra).clamp(-0.99, 0.99).asin();
    // (The feet of a wider one do not reach below the body.)
    let foot = if out > 0.0 { y0 + 0.004 } else { f32::MIN };
    (0..=n).map(|i| lerp(t0, std::f32::consts::PI - t0, i as f32 / n as f32)).map(|t| Vec2::new(x + (ra + out) * t.cos(), (y + (ra + out) * t.sin()).max(foot))).collect()
}

/// Moves what a cabin reaches into the wheel wells `(middle, radius)` with
/// out of them: over the wheel, or in to the wall `zi` from the middle of
/// the vehicle, whichever is nearer. `from` is the first vertex of it.
pub(super) fn clear_wells(m: &mut MeshData, from: usize, wells: &[(Vec2, f32)], zi: f32) {
    for p in &mut m.positions[from..] {
        for &(c, ra) in wells {
            // (The corners of the liner stand a little outside its circle.)
            let r = ra * 1.03 + 0.006;
            let to = Vec2::new(p[0], p[1]) - c;
            let (rho, z) = (to.length(), p[2].abs());
            if rho >= r || z <= zi {
                continue;
            }
            if r - rho < z - zi {
                let q = c + to.normalize_or(Vec2::Y) * r;
                (p[0], p[1]) = (q.x, q.y);
            } else {
                p[2] = (zi - 0.004).copysign(p[2]);
            }
        }
    }
}

/// The edge of a wheel well about `c` from its front foot at the height `y0`
/// over the wheel to its rear one. Its corners stand far enough out for the
/// whole circle of the opening before it to lie inside: no daylight between
/// the two, however finely either is drawn.
pub(super) fn well_ring(c: Vec2, ra: f32, y0: f32, close: bool) -> Vec<Vec2> {
    let n = if close { 16 } else { 7 };
    let t0 = ((y0 - c.y) / ra).clamp(-0.95, 0.95).asin();
    let turn = std::f32::consts::PI - 2.0 * t0;
    let out = (ra + 0.003) / (turn / n as f32 * 0.5).cos();
    (0..=n).map(|i| t0 + turn * i as f32 / n as f32).map(|t| Vec2::new(c.x + out * t.cos(), (c.y + out * t.sin()).max(y0))).collect()
}

/// The same well as those inside the vehicle see it: a box of `col` that
/// rises through the floor at `y0` over the wheel, its wall at `zw`, out to
/// the vehicle's side at `zo`.
pub(super) fn wheel_box(m: &mut MeshData, c: Vec2, ra: f32, y0: f32, (zw, zo): (f32, f32), close: bool, col: [f32; 4]) {
    let ring = well_ring(c, ra * 1.03 + 0.008, y0, close);
    for v in ring.windows(2) {
        let q = |v: Vec2, z: f32| (v.extend(z), (v - c).normalize_or(Vec2::Y).extend(0.0));
        strip4(m, [q(v[0], zw), q(v[1], zw), q(v[1], zo), q(v[0], zo)], col);
    }
    let wall: Vec<Vec3> = ring.iter().map(|v| v.extend(zw)).collect();
    fan(m, &wall, -Vec3::Z, col);
}

/// Smooth patches over a grid of points `rows` (each as long as the next).
pub(super) fn grid(m: &mut MeshData, rows: &[Vec<(Vec3, Vec3)>], c: [f32; 4]) {
    for w in rows.windows(2) {
        for k in 0..w[0].len().min(w[1].len()).saturating_sub(1) {
            strip4(m, [w[0][k], w[0][k + 1], w[1][k + 1], w[1][k]], c);
        }
    }
}

/// `src` added to `m`, and its mirror image across the car's middle.
pub(super) fn both(m: &mut MeshData, src: &MeshData) {
    m.append(src);
    mirrored(m, src);
}

/// The mirror image of `src` across the car's middle, added to `m`.
pub(super) fn mirrored(m: &mut MeshData, src: &MeshData) {
    let base = m.positions.len() as u32;
    let mut s = src.clone();
    for p in &mut s.positions {
        p[2] = -p[2];
    }
    for n in &mut s.normals {
        n[2] = -n[2];
    }
    for t in s.indices.chunks_exact_mut(3) {
        t.swap(1, 2);
    }
    let idx = std::mem::take(&mut s.indices);
    m.append(&s);
    m.indices.extend(idx.iter().map(|i| i + base));
}

/// Vertices alike in every way are made one.
pub(super) fn weld(m: &mut MeshData) {
    let mut seen: std::collections::HashMap<[i32; 11], u32> = std::collections::HashMap::with_capacity(m.positions.len());
    let mut to = Vec::with_capacity(m.positions.len());
    let mut keep: Vec<usize> = Vec::new();
    for i in 0..m.positions.len() {
        let (p, n, c) = (m.positions[i], m.normals[i], m.colors[i]);
        let q = |v: f32, k: f32| (v * k).round() as i32;
        let key = [q(p[0], 5e3), q(p[1], 5e3), q(p[2], 5e3), q(n[0], 90.0), q(n[1], 90.0), q(n[2], 90.0), q(c[0], 4e3), q(c[1], 4e3), q(c[2], 4e3), q(c[3], 2e2), 0];
        let j = *seen.entry(key).or_insert_with(|| {
            keep.push(i);
            keep.len() as u32 - 1
        });
        to.push(j);
    }
    let pick3 = |v: &Vec<[f32; 3]>| keep.iter().map(|&i| v[i]).collect::<Vec<_>>();
    m.positions = pick3(&m.positions);
    m.normals = pick3(&m.normals);
    m.colors = keep.iter().map(|&i| m.colors[i]).collect();
    m.uvs = keep.iter().map(|&i| m.uvs.get(i).copied().unwrap_or([0.0; 2])).collect();
    m.tangents = keep.iter().map(|&i| m.tangents.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 1.0])).collect();
    m.aux.clear();
    let old = std::mem::take(&mut m.indices);
    for t in old.chunks_exact(3) {
        let t = [to[t[0] as usize], to[t[1] as usize], to[t[2] as usize]];
        if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
            m.indices.extend_from_slice(&t);
        }
    }
}

// ── solid shapes ────────────────────────────────────────────────────────────

/// A cushion: a box `half` big each way about `at`, turned by `rot`, its
/// edges rounded to `r`, `n` cells along each edge (one: a bevel that is
/// shaded round, what small parts need).
#[allow(clippy::too_many_arguments)]
pub(super) fn puff(m: &mut MeshData, at: Vec3, rot: glam::Quat, half: Vec3, r: f32, n: usize, c: [f32; 4]) {
    let r = r.min(half.min_element());
    let core = half - Vec3::splat(r);
    if n <= 1 {
        // Every corner three times, once with the normal of each of its
        // faces: the faces, the bevels between them, the corners.
        let base = m.positions.len() as u32;
        let sign = |i: usize, k: usize| if i >> k & 1 == 1 { 1.0f32 } else { -1.0 };
        for i in 0..8 {
            let s = Vec3::new(sign(i, 0), sign(i, 1), sign(i, 2));
            for w in 0..3 {
                let n = Vec3::AXES[w] * s[w];
                push(m, at + rot * (s * core + n * r), rot * n, c);
            }
        }
        let v = |i: usize, w: usize| base + (i * 3 + w) as u32;
        // (Turned over where the corner's signs mirror it.)
        let mut tri = |t: [u32; 3], out: Vec3| {
            let [a, b, c] = t.map(|i| Vec3::from(m.positions[i as usize]));
            let n = (b - a).cross(c - a);
            if n.length() > 1e-9 {
                m.indices.extend(if n.dot(rot * out) > 0.0 { t } else { [t[0], t[2], t[1]] });
            }
        };
        for w in 0..3 {
            let (a, b) = (1 << ((w + 1) % 3), 1 << ((w + 2) % 3));
            for s in [0, 1usize << w] {
                let out = Vec3::AXES[w] * if s > 0 { 1.0 } else { -1.0 };
                tri([v(s, w), v(s | a, w), v(s | a | b, w)], out);
                tri([v(s, w), v(s | a | b, w), v(s | b, w)], out);
            }
            // The four edges along this axis.
            let (p, q) = ((w + 1) % 3, (w + 2) % 3);
            for e in [0, a, b, a | b] {
                let out = Vec3::AXES[p] * sign(e, p) + Vec3::AXES[q] * sign(e, q);
                let far = e | 1 << w;
                tri([v(e, p), v(e, q), v(far, q)], out);
                tri([v(e, p), v(far, q), v(far, p)], out);
            }
        }
        for i in 0..8 {
            tri([v(i, 0), v(i, 1), v(i, 2)], Vec3::new(sign(i, 0), sign(i, 1), sign(i, 2)));
        }
        return;
    }
    // Lines across a face: its flat middle, and `n` steps around each edge.
    let mut ks: Vec<(f32, f32)> = Vec::new();
    for i in 0..=n {
        let a = (1.0 - i as f32 / n as f32) * std::f32::consts::FRAC_PI_4;
        ks.push((-1.0, -a.tan()));
    }
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::FRAC_PI_4;
        ks.push((1.0, a.tan()));
    }
    for (w, u, v) in [(Vec3::X, Vec3::Y, Vec3::Z), (Vec3::Y, Vec3::Z, Vec3::X), (Vec3::Z, Vec3::X, Vec3::Y)] {
        for s in [1.0f32, -1.0] {
            let rows: Vec<Vec<(Vec3, Vec3)>> = ks
                .iter()
                .map(|&(su, tu)| {
                    ks.iter()
                        .map(|&(sv, tv)| {
                            let dir = (w * s + u * tu + v * tv).normalize();
                            let c0 = (w * s + u * su + v * sv) * core;
                            (at + rot * (c0 + dir * r), rot * dir)
                        })
                        .collect()
                })
                .collect();
            grid(m, &rows, c);
        }
    }
}

/// A pipe along `pts` (point, radius), `sides` round, its ends closed when
/// `caps`.
pub(super) fn hose(m: &mut MeshData, pts: &[(Vec3, f32)], sides: usize, caps: bool, c: [f32; 4]) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let mut u = Vec3::ZERO;
    let rows: Vec<Vec<(Vec3, Vec3)>> = (0..n)
        .map(|i| {
            let dir = (pts[(i + 1).min(n - 1)].0 - pts[i.saturating_sub(1)].0).normalize_or(Vec3::X);
            // Carried along, so the pipe does not twist.
            let from = if u == Vec3::ZERO { if dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X } } else { u };
            u = (from - dir * from.dot(dir)).normalize_or(Vec3::Z);
            let v = dir.cross(u);
            (0..=sides)
                .map(|k| {
                    let a = k as f32 / sides as f32 * std::f32::consts::TAU;
                    let d = u * a.cos() + v * a.sin();
                    (pts[i].0 + d * pts[i].1, d)
                })
                .collect()
        })
        .collect();
    grid(m, &rows, c);
    if caps {
        for (row, out) in [(&rows[0], pts[0].0 - pts[1].0), (&rows[n - 1], pts[n - 1].0 - pts[n - 2].0)] {
            let out = out.normalize_or_zero();
            let ring: Vec<Vec3> = row[..sides].iter().map(|v| v.0).collect();
            fan(m, &ring, out, c);
        }
    }
}

/// A flat face over `ring`, facing `out`.
pub(super) fn fan(m: &mut MeshData, ring: &[Vec3], out: Vec3, c: [f32; 4]) {
    let mid = ring.iter().copied().sum::<Vec3>() / ring.len() as f32;
    let n = ring.len();
    let mut v: Vec<(Vec3, Vec3)> = vec![(mid, out)];
    v.extend(ring.iter().map(|&p| (p, out)));
    let base = m.positions.len() as u32;
    for x in &v {
        push(m, x.0, x.1, c);
    }
    for i in 0..n {
        tri(m, base, [0, 1 + i, 1 + (i + 1) % n], &v);
    }
}

/// A surface of turning about the axis from `at` along `dir`: `prof` is
/// (along the axis, radius, crease) points; a crease keeps the bands on its
/// two sides apart.
pub(super) fn turned(m: &mut MeshData, at: Vec3, dir: Vec3, prof: &[(f32, f32, bool)], sides: usize, c: [f32; 4]) {
    let dir = dir.normalize_or(Vec3::X);
    let u = if dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = (u - dir * u.dot(dir)).normalize();
    let v = dir.cross(u);
    let n = prof.len();
    let flat = |i: usize| -> Vec2 {
        // Normal of band i in the (axis, radius) plane.
        let d = Vec2::new(prof[i + 1].0 - prof[i].0, prof[i + 1].1 - prof[i].1).normalize_or_zero();
        Vec2::new(-d.y, d.x)
    };
    for i in 0..n - 1 {
        let (na, nb) = (
            if i > 0 && !prof[i].2 { (flat(i) + flat(i - 1)).normalize_or(flat(i)) } else { flat(i) },
            if i + 2 < n && !prof[i + 1].2 { (flat(i) + flat(i + 1)).normalize_or(flat(i)) } else { flat(i) },
        );
        let row = |k: usize, nn: Vec2| -> Vec<(Vec3, Vec3)> {
            (0..=sides)
                .map(|j| {
                    let a = j as f32 / sides as f32 * std::f32::consts::TAU;
                    let d = u * a.cos() + v * a.sin();
                    (at + dir * prof[k].0 + d * prof[k].1, (dir * nn.x + d * nn.y).normalize_or(dir))
                })
                .collect()
        };
        grid(m, &[row(i, na), row(i + 1, nb)], c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surface(m: &MeshData) -> f32 {
        m.indices.chunks_exact(3).map(|t| {
            let p = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
            (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5
        }).sum()
    }

    /// A panel covers its outline once: no holes and no doubles, notches
    /// and all, whatever the grid; and it lies on the solid.
    #[test]
    fn a_panel_covers_its_outline_once_and_lies_on_the_solid() {
        let ball = |p: Vec3| p.length() - 40.0;
        let skin = Skin { d: &ball };
        let out = [pt(0.0, 0.0), pt(1.0, 0.1), pt(1.1, 0.8), pt(0.7, 0.8), pt(0.6, 0.35), pt(0.4, 0.35), pt(0.35, 0.9), pt(-0.1, 0.7)];
        let want = area(&out.map(|p| p.q)).abs();
        for step in [0.07f32, 0.19, 3.0] {
            let sheet = Sheet::side(&skin, 41.0, lines(-0.2, 1.2, step), flat_rows(lines(-0.1, 1.0, step)));
            let mut m = MeshData::default();
            sheet.panel(&mut m, &out, part([0.5; 3], 0, 1.0), 0.0, None, false);
            assert!((surface(&m) - want).abs() < want * 0.004, "step {step}: {} of {want}", surface(&m));
            for (p, n) in m.positions.iter().zip(&m.normals) {
                assert!(ball(Vec3::from(*p)).abs() < 1e-3);
                assert!(Vec3::from(*n).dot(Vec3::from(*p).normalize()) > 0.999);
            }
            // Every triangle faces out.
            for t in m.indices.chunks_exact(3) {
                let p = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
                assert!((p[1] - p[0]).cross(p[2] - p[0]).z > 0.0);
            }
        }
    }

    /// Holes are cut out, however they lie to each other, and nothing else.
    #[test]
    fn a_carved_panel_has_its_holes() {
        let sq = |x0: f32, y0: f32, x1: f32, y1: f32| vec![pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1)];
        let holes = [sq(0.1, 0.1, 0.4, 0.3), sq(0.6, 0.15, 0.9, 0.25), sq(0.2, 0.5, 0.8, 0.9)];
        let parts = carve(&sq(0.0, 0.0, 1.0, 1.0), &holes);
        let sum: f32 = parts.iter().map(|p| area(&p.iter().map(|p| p.q).collect::<Vec<_>>())).sum();
        assert!((sum - (1.0 - 0.06 - 0.03 - 0.24)).abs() < 1e-4, "{sum}");
        for h in [Vec2::new(0.25, 0.21), Vec2::new(0.7, 0.21), Vec2::new(0.5, 0.71)] {
            assert!(!parts.iter().any(|p| within(p, h)), "{h}");
        }
        // The holes' edges are cuts, the seams between the parts are not.
        let hemmed: f32 = parts.iter().flat_map(|p| (0..p.len()).filter(|&i| p[i].hem).map(|i| p[i].q.distance(p[(i + 1) % p.len()].q)).collect::<Vec<_>>()).sum();
        assert!((hemmed - (4.0 + 1.0 + 0.8 + 2.0)).abs() < 1e-3, "{hemmed}");
    }

    /// A hemmed panel turns its edge in all the way around, and leaves the
    /// open edges alone.
    #[test]
    fn a_hem_turns_the_edge_in() {
        let slab = |p: Vec3| p.z;
        let skin = Skin { d: &slab };
        let sheet = Sheet::side(&skin, 1.0, lines(0.0, 1.0, 0.3), flat_rows(lines(0.0, 1.0, 0.3)));
        let mut m = MeshData::default();
        sheet.panel(&mut m, &[pt(0.0, 0.0), pt(1.0, 0.0), open(1.0, 1.0), pt(0.0, 1.0)], part([0.5; 3], 0, 1.0), 0.0, Some(Hem::CUT), false);
        let low = |f: &dyn Fn([f32; 3]) -> bool| m.positions.iter().filter(|p| f(**p)).map(|p| p[2]).fold(0.0f32, f32::min);
        assert!(low(&|p| p[1] < 0.001) < -0.015, "the bottom edge is turned in");
        assert!(low(&|p| p[1] > 0.95 && p[0] > 0.1 && p[0] < 0.9) > -0.001, "the open edge is not");
    }

    #[test]
    fn a_curve_passes_its_keys_and_never_overshoots() {
        let c = Curve::new(&[(0.0, 1.0), (1.0, 1.0), (1.5, 0.2), (3.0, 0.1)]);
        assert!((c.at(1.5) - 0.2).abs() < 1e-6);
        for i in 0..=300 {
            let v = c.at(i as f32 * 0.01);
            assert!((0.0999..=1.0001).contains(&v), "{i}: {v}");
        }
    }
}
