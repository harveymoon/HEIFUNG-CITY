//! Smooth curved surfaces: a sheet through rows of points lit as one piece,
//! and what the boats have that is made of sheets (plates along a line,
//! funnels, rings, canvas).
//!
//! A *line* here is a row of points around something, starboard from stern
//! to bow and port from bow to stern, so that the way out of it is always to
//! the same hand ([`outward`]); it is closed when its ends meet.

use crate::color::rgba;
use crate::mesh::MeshData;
use crate::surface::{Geometry, Surface};
use glam::Vec3;

pub(super) type Rgb = [f32; 3];

/// How a sheet's texture lies.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Grain {
    /// Upright: its width along the rows.
    Up,
    /// Turned: what stands upright in it (a board) runs along the rows.
    Along,
}

/// A smooth sheet through `rows` of points (as many in each), seen from the
/// side `out` points to at a column. A row given twice is a clean edge
/// between two colors. The texture is in meters, measured down from the last
/// row, so what runs along the rows follows that edge.
pub(crate) fn sheet(m: &mut MeshData, rows: &[Vec<Vec3>], grain: Grain, out: impl Fn(usize) -> Vec3, color: impl Fn(Vec3, usize, usize) -> Rgb) {
    curved(m, rows, grain, |_, c| out(c), color);
}

/// The same, where outside is another way in each row too.
pub(super) fn curved(m: &mut MeshData, rows: &[Vec<Vec3>], grain: Grain, out: impl Fn(usize, usize) -> Vec3, color: impl Fn(Vec3, usize, usize) -> Rgb) {
    let (nr, nc) = (rows.len(), rows.first().map_or(0, Vec::len));
    if nr < 2 || nc < 2 {
        return;
    }
    let closed = nc > 3 && rows.iter().all(|r| r[0].distance_squared(r[nc - 1]) < 1e-8);
    let mut along = vec![0.0f32; nc];
    for c in 1..nc {
        along[c] = along[c - 1] + rows[nr - 1][c].distance(rows[nr - 1][c - 1]);
    }
    let mut down = vec![0.0f32; nr * nc];
    for r in (0..nr - 1).rev() {
        for c in 0..nc {
            down[r * nc + c] = down[(r + 1) * nc + c] + rows[r][c].distance(rows[r + 1][c]);
        }
    }
    let base = m.positions.len() as u32;
    let mut normals = Vec::with_capacity(nr * nc);
    for r in 0..nr {
        for c in 0..nc {
            let p = rows[r][c];
            let (l, h) = if closed { ((c + nc - 2) % (nc - 1), (c + 1) % (nc - 1)) } else { (c.saturating_sub(1), (c + 1).min(nc - 1)) };
            // The way along: a row pinched to a point has none, the next has.
            let du = (0..nr).map(|k| rows[(r + k) % nr][h] - rows[(r + k) % nr][l]).find(|d| d.length_squared() > 1e-8).unwrap_or(Vec3::X);
            // The way up, past rows that lie on this one.
            let up = rows[r + 1..].iter().map(|q| q[c]).find(|q| q.distance_squared(p) > 1e-8).unwrap_or(p);
            let lo = rows[..r].iter().rev().map(|q| q[c]).find(|q| q.distance_squared(p) > 1e-8).unwrap_or(p);
            let (o, dv) = (out(r, c), up - lo);
            let n = du.cross(dv).normalize_or_zero();
            let n = if n == Vec3::ZERO { o.normalize_or(Vec3::Y) } else if n.dot(o) < 0.0 { -n } else { n };
            let (du, dv) = (du.normalize_or(Vec3::X), dv.normalize_or(Vec3::Y));
            let (uv, tangent, bitangent) = match grain {
                Grain::Up => ([along[c], -down[r * nc + c]], du, dv),
                Grain::Along => ([-down[r * nc + c], along[c]], dv, du),
            };
            m.positions.push(p.to_array());
            m.normals.push(n.to_array());
            m.colors.push(rgba(color(p, r, c)));
            m.uvs.push(uv);
            m.tangents.push([tangent.x, tangent.y, tangent.z, if n.cross(tangent).dot(bitangent) < 0.0 { -1.0 } else { 1.0 }]);
            normals.push(n);
        }
    }
    let at = |i: usize| rows[i / nc][i % nc];
    for r in 0..nr - 1 {
        for c in 0..nc - 1 {
            let (a, b, d, e) = (r * nc + c, r * nc + c + 1, (r + 1) * nc + c, (r + 1) * nc + c + 1);
            for [i, j, k] in [[a, b, e], [a, e, d]] {
                let n = (at(j) - at(i)).cross(at(k) - at(i));
                if n.length_squared() < 1e-12 {
                    continue;
                }
                let t = if n.dot(normals[i] + normals[j] + normals[k]) < 0.0 { [i, k, j] } else { [i, j, k] };
                m.indices.extend(t.map(|x| base + x as u32));
            }
        }
    }
}

/// A place on a surface: what a vertex there would be.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    pub at: Vec3,
    pub normal: Vec3,
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
    pub color: Rgb,
}

/// The triangles of `m` that reach to within `wide` of `x`.
pub(super) fn abreast(m: &MeshData, x: f32, wide: f32) -> Vec<[u32; 3]> {
    let off = |i: u32| m.positions[i as usize][0] - x;
    m.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).filter(|t| t.iter().any(|i| off(*i) > -wide) && t.iter().any(|i| off(*i) < wide)).collect()
}

/// The outermost place on the triangles `of` a mesh, seen from `side` (+1
/// starboard), at `x`, `y`.
pub(super) fn spot(m: &MeshData, of: &[[u32; 3]], x: f32, y: f32, side: f32) -> Option<Spot> {
    let mut best: Option<(f32, [usize; 3], [f32; 3])> = None;
    for t in of {
        let i = t.map(|i| i as usize);
        let [a, b, c] = i.map(|i| Vec3::from(m.positions[i]));
        let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
        if area.abs() < 1e-9 {
            continue;
        }
        let u = ((b.x - x) * (c.y - y) - (c.x - x) * (b.y - y)) / area;
        let v = ((c.x - x) * (a.y - y) - (a.x - x) * (c.y - y)) / area;
        let w = 1.0 - u - v;
        let out = (a.z * u + b.z * v + c.z * w) * side;
        if u.min(v).min(w) > -1e-4 && best.is_none_or(|(z, ..)| out > z) {
            best = Some((out, i, [u, v, w]));
        }
    }
    let (_, i, k) = best?;
    let all = |of: &dyn Fn(usize) -> [f32; 3]| (0..3).map(|n| Vec3::from(of(i[n])) * k[n]).sum::<Vec3>();
    let xyz = |q: [f32; 4]| [q[0], q[1], q[2]];
    let t = all(&|i| xyz(m.tangents[i])).normalize_or(Vec3::X);
    let uv = all(&|i| [m.uvs[i][0], m.uvs[i][1], 0.0]);
    Some(Spot { at: all(&|i| m.positions[i]), normal: all(&|i| m.normals[i]).normalize_or(Vec3::Z * side), tangent: [t.x, t.y, t.z, m.tangents[i[0]][3]], uv: [uv.x, uv.y], color: all(&|i| xyz(m.colors[i])).to_array() })
}

/// The way out of a line at each of its points.
pub(super) fn outward(line: &[Vec3]) -> Vec<Vec3> {
    let n = line.len();
    let closed = n > 3 && line[0].distance_squared(line[n - 1]) < 1e-8;
    (0..n)
        .map(|k| {
            let (a, b) = if closed { (line[(k + n - 2) % (n - 1)], line[(k + 1) % (n - 1)]) } else { (line[k.saturating_sub(1)], line[(k + 1).min(n - 1)]) };
            Vec3::new(a.z - b.z, 0.0, b.x - a.x).normalize_or(Vec3::X)
        })
        .collect()
}

/// A line moved `out` meters outward and `up` meters up.
pub(super) fn moved(line: &[Vec3], out: f32, up: f32) -> Vec<Vec3> {
    line.iter().zip(outward(line)).map(|(p, o)| *p + o * out + Vec3::Y * up).collect()
}

/// The part of a line between two of its lengths (fractions of the whole),
/// cut to the point.
pub(super) fn part(line: &[Vec3], from: f32, to: f32) -> Vec<Vec3> {
    let mut at = vec![0.0f32];
    for w in line.windows(2) {
        at.push(at[at.len() - 1] + w[0].distance(w[1]));
    }
    let len = at[at.len() - 1];
    let (a, b) = (from.clamp(0.0, 1.0) * len, to.clamp(0.0, 1.0) * len);
    let point = |s: f32| {
        let k = at.partition_point(|x| *x < s).clamp(1, line.len() - 1);
        let t = if at[k] > at[k - 1] { (s - at[k - 1]) / (at[k] - at[k - 1]) } else { 0.0 };
        line[k - 1].lerp(line[k], t)
    };
    let mut out = vec![point(a)];
    out.extend(line.iter().zip(&at).filter(|(_, s)| **s > a + 1e-3 && **s < b - 1e-3).map(|(p, _)| *p));
    out.push(point(b));
    out
}

/// Points every `step` meters or so along a line, both ends among them, with
/// the way along there.
pub(super) fn paces(line: &[Vec3], step: f32) -> Vec<(Vec3, Vec3)> {
    let len: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    let n = (len / step).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(n + 1);
    let (mut k, mut gone) = (0, 0.0);
    for i in 0..=n {
        let s = len * i as f32 / n as f32;
        while k + 2 < line.len() && gone + line[k].distance(line[k + 1]) < s {
            gone += line[k].distance(line[k + 1]);
            k += 1;
        }
        let (a, b) = (line[k], line[k + 1]);
        out.push((a.lerp(b, ((s - gone) / a.distance(b).max(1e-6)).clamp(0.0, 1.0)), (b - a).normalize_or(Vec3::X)));
    }
    out
}

/// A plate standing on a line, `h` high and `thick` through: its face
/// outward, the one inward, and the edge on top. (What the weather wears on
/// a steel side is whole paint on the inside.)
pub(super) fn plate(g: &mut Geometry, side: Surface, line: &[Vec3], h: f32, thick: f32, grain: Grain, [out, inn]: [Rgb; 2]) {
    if line.len() < 2 {
        return;
    }
    let away = outward(line);
    let (o1, i0) = (moved(line, 0.0, h), moved(line, -thick, 0.0));
    let i1 = moved(line, -thick, h);
    let m = g.part(side);
    ends(m, line, [line, &o1, &i1, &i0], out);
    sheet(m, &[line.to_vec(), o1.clone()], grain, |c| away[c], |_, _, _| out);
    sheet(m, &[o1, i1.clone()], Grain::Along, |_| Vec3::Y, |_, _, _| out);
    let lining = if side == Surface::Rust { Surface::Matte } else { side };
    sheet(g.part(lining), &[i0, i1], grain, |c| -away[c], |_, _, _| inn);
}

/// The two ends of what runs along an open line, its edges in a ring.
fn ends(m: &mut MeshData, line: &[Vec3], edges: [&[Vec3]; 4], color: Rgb) {
    let last = line.len() - 1;
    if last == 0 || line[0].distance_squared(line[last]) < 1e-6 {
        return;
    }
    for (k, next) in [(0, 1), (last, last - 1)] {
        m.quad_facing(edges.map(|e| e[k]), line[k] - line[next], rgba(color));
    }
}

/// A bar of a square section along a line: `w` across (its middle on the
/// line) and `h` high from `y` over it.
pub(super) fn bar(m: &mut MeshData, line: &[Vec3], w: f32, y: f32, h: f32, color: Rgb) {
    let away = outward(line);
    let [ob, ot, ib, it] = [(0.5, 0.0), (0.5, h), (-0.5, 0.0), (-0.5, h)].map(|(o, u)| moved(line, w * o, y + u));
    ends(m, line, [&ob, &ot, &it, &ib], color);
    sheet(m, &[ob.clone(), ot.clone()], Grain::Up, |c| away[c], |_, _, _| color);
    sheet(m, &[ib.clone(), it.clone()], Grain::Up, |c| -away[c], |_, _, _| color);
    sheet(m, &[ot, it], Grain::Along, |_| Vec3::Y, |_, _, _| color);
    sheet(m, &[ob, ib], Grain::Along, |_| -Vec3::Y, |_, _, _| color);
}

/// The floor or ceiling between two lines of as many points, one opposite
/// the other's.
pub(super) fn span(m: &mut MeshData, a: &[Vec3], b: &[Vec3], across: usize, camber: f32, facing: Vec3, color: Rgb) {
    let rows: Vec<Vec<Vec3>> = (0..=across)
        .map(|r| {
            let t = r as f32 / across as f32;
            a.iter().zip(b).map(|(p, q)| p.lerp(*q, t) + Vec3::Y * camber * (1.0 - (2.0 * t - 1.0).powi(2))).collect()
        })
        .collect();
    sheet(m, &rows, Grain::Along, |_| facing, |_, _, _| color);
}

/// A ring (a life ring, a tire): `r` its tube, `flat` how much of the tube's
/// thickness is left through its plane; `color` by the turn (0..1) around it.
#[allow(clippy::too_many_arguments)]
pub(super) fn ring(m: &mut MeshData, at: Vec3, axis: Vec3, radius: f32, r: f32, flat: f32, n: [usize; 2], color: impl Fn(f32) -> Rgb) {
    let axis = axis.normalize_or(Vec3::Z);
    let side = axis.cross(if axis.y.abs() > 0.9 { Vec3::X } else { Vec3::Y }).normalize_or(Vec3::X);
    let up = side.cross(axis);
    let [turns, sides] = n;
    let base = m.positions.len() as u32;
    for i in 0..=turns {
        let a = i as f32 / turns as f32;
        let (s, c) = (a * std::f32::consts::TAU).sin_cos();
        let out = side * c + up * s;
        for k in 0..=sides {
            let (sk, ck) = (k as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            m.positions.push((at + out * (radius + r * ck) + axis * r * flat * sk).to_array());
            m.normals.push((out * ck * flat + axis * sk).normalize_or(out).to_array());
            m.colors.push(rgba(color(a)));
            m.uvs.push([a * radius * std::f32::consts::TAU, k as f32 / sides as f32 * r * std::f32::consts::TAU]);
            let t = side * -s + up * c;
            m.tangents.push([t.x, t.y, t.z, 1.0]);
        }
    }
    let row = sides as u32 + 1;
    for i in 0..turns as u32 {
        for k in 0..sides as u32 {
            let (a, b) = (base + i * row + k, base + (i + 1) * row + k);
            m.indices.extend([a, b + 1, b, a, a + 1, b + 1]);
        }
    }
}

/// A round stack: rings of (height over `at`, half-length, half-width) from
/// the bottom, each with the color from it up, leaning back by `rake`; open
/// on top, its wall `lip` thick and sooty inside.
pub(super) fn stack(m: &mut MeshData, at: Vec3, rake: f32, rings: &[(f32, f32, f32, Rgb)], lip: f32, sides: usize) {
    let around: Vec<Vec3> = (0..=sides).map(|k| (k as f32 / sides as f32 * std::f32::consts::TAU).sin_cos()).map(|(s, c)| Vec3::new(c, 0.0, s)).collect();
    let ring = |h: f32, a: f32, b: f32| -> Vec<Vec3> { around.iter().map(|d| at + Vec3::new(d.x * a - rake * h, h, d.z * b)).collect() };
    // A ring twice where the color changes, so that it changes at once.
    let mut rows = Vec::new();
    let mut paint = Vec::new();
    for (k, (h, a, b, c)) in rings.iter().enumerate() {
        if k > 0 {
            rows.push(ring(*h, *a, *b));
            paint.push(rings[k - 1].3);
        }
        if k + 1 < rings.len() {
            rows.push(ring(*h, *a, *b));
            paint.push(*c);
        }
    }
    sheet(m, &rows, Grain::Up, |c| around[c], |_, r, _| paint[r]);
    let Some((h, a, b, c)) = rings.last().copied() else { return };
    let (rim, inn) = (ring(h, a, b), ring(h, a - lip, b - lip));
    let deep = ring(h - (a + b) * 0.7, a - lip, b - lip);
    let soot = [0.010, 0.010, 0.011];
    sheet(m, &[rim, inn.clone()], Grain::Along, |_| Vec3::Y, |_, _, _| c);
    sheet(m, &[deep.clone(), inn], Grain::Up, |c| -around[c], |_, _, _| soot);
    m.cap(&deep[..sides], Vec3::Y, rgba(soot));
}
