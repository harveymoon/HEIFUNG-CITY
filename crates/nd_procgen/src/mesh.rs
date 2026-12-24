use glam::{Vec2, Vec3};

pub use nd_sim::rail::{path_length, point_along};

/// `x.clamp(lo, hi)` that never panics: when the bounds cross (a lot or a
/// part too small for the margins asked of it) it returns their midpoint.
/// Use it wherever a bound is computed rather than a literal.
pub fn clamp_safe(x: f32, lo: f32, hi: f32) -> f32 {
    if lo > hi {
        (lo + hi) * 0.5
    } else {
        x.max(lo).min(hi)
    }
}

/// Engine-independent triangle mesh with per-vertex colours and world-scaled
/// UVs. Colours may exceed 1.0 for HDR glow when rendered through an unlit
/// material. UVs are planar projections in metres (u horizontal, v up for
/// walls), so a repeating texture lines up across every face of a building.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 4]>,
    pub uvs: Vec<[f32; 2]>,
    /// Tangent per vertex (xyz, handedness w): the texture `u` axis, so no
    /// mikktspace pass is needed on the renderer side.
    pub tangents: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    /// [r12-grime] The weathering channel (drawn as the second UV set):
    /// empty, or one pair per vertex up to some vertex, the rest taken as
    /// `[0, 0]` (none). See [`crate::weathering`] for what a pair means.
    /// Only [`MeshData::set_aux`] writes it, padding as it goes.
    pub aux: Vec<[f32; 2]>,
}

/// Texture basis for a face: `u` runs horizontally, `v` runs up the wall,
/// both in world metres. A horizontal face takes `edge` (its own first
/// edge) as `u`, so the top of a rotated box or a mitred pavement follows
/// the object instead of the world axes; only `ground_polygon` passes none
/// and keeps the world axes, which is what a lot's ground wants.
fn uv_basis(n: Vec3, edge: Option<Vec3>) -> (Vec3, Vec3) {
    if n.y.abs() > 0.99 || n.length_squared() < 0.5 {
        if let Some(e) = edge {
            let u = (e - n * e.dot(n)).normalize_or_zero();
            if u != Vec3::ZERO {
                return (u, n.cross(u));
            }
        }
        (Vec3::X, Vec3::NEG_Z)
    } else {
        let u = Vec3::Y.cross(n).normalize_or_zero();
        if u == Vec3::ZERO {
            return (Vec3::X, Vec3::NEG_Z);
        }
        (u, n.cross(u))
    }
}

/// Unnormalised Newell normal of a closed ring: its direction follows the
/// right-hand rule round the ring, its length is twice the enclosed area.
fn newell(ring: &[Vec3]) -> Vec3 {
    let n = ring.len();
    // Relative to the ring's own centre: in world coordinates hundreds of
    // metres out, the cross products of a wire's centimetre ring cancel to
    // noise and the winding comes out at random.
    let o = centroid(ring);
    let mut acc = Vec3::ZERO;
    for i in 0..n {
        acc += (ring[i] - o).cross(ring[(i + 1) % n] - o);
    }
    acc
}

fn centroid(ring: &[Vec3]) -> Vec3 {
    ring.iter().fold(Vec3::ZERO, |a, p| a + *p) / ring.len().max(1) as f32
}

fn cross2(o: Vec2, a: Vec2, b: Vec2) -> f32 {
    (a - o).perp_dot(b - o)
}

/// Whether every turn of a simple polygon goes the same way.
pub fn is_convex(poly: &[Vec2]) -> bool {
    let n = poly.len();
    let mut sign = 0.0f32;
    for i in 0..n {
        let c = cross2(poly[i], poly[(i + 1) % n], poly[(i + 2) % n]);
        if c.abs() < 1e-6 {
            continue;
        }
        if sign == 0.0 {
            sign = c.signum();
        } else if c.signum() != sign {
            return false;
        }
    }
    true
}

fn point_in_tri(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let d1 = cross2(a, b, p);
    let d2 = cross2(b, c, p);
    let d3 = cross2(c, a, p);
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

/// Ear-clipping triangulation of a simple polygon in either winding. The
/// triangles come back as vertex indices in the polygon's own winding. Lots
/// are concave (L-shapes, notched corners), so a centroid fan would put
/// triangles outside the outline and flip their normals; this never does.
/// When no ear can be found (a degenerate or self-touching outline) the
/// rest is fanned so the caller still gets a closed surface.
/// [r45-homes] An outline that crosses itself by a hair where it runs out
/// along a line and back is cut without that line.
pub fn triangulate(poly: &[Vec2]) -> Vec<[usize; 3]> {
    // (From its first corner: far from the middle of the map the products of
    // the coordinates have no centimeters left.)
    let area = (2..poly.len()).map(|i| cross2(poly[0], poly[i - 1], poly[i])).sum::<f32>().abs() * 0.5;
    let off = |tris: &[[usize; 3]]| (tris.iter().map(|t| cross2(poly[t[0]], poly[t[1]], poly[t[2]]).abs() * 0.5).sum::<f32>() - area).abs();
    let whole = clip_ears(poly, (0..poly.len()).collect());
    if off(&whole) <= area * 1e-3 + 0.01 {
        return whole;
    }
    let cleaned = clip_ears(poly, nd_sim::geom::without_hairlines(poly));
    if off(&cleaned) < off(&whole) { cleaned } else { whole }
}

/// The triangles of the outline through these corners of `poly`.
fn clip_ears(poly: &[Vec2], mut idx: Vec<usize>) -> Vec<[usize; 3]> {
    let n = idx.len();
    let mut out = Vec::with_capacity(n.saturating_sub(2));
    if n < 3 {
        return out;
    }
    let area: f32 = (0..n).map(|i| poly[idx[i]].perp_dot(poly[idx[(i + 1) % n]])).sum();
    let orient = if area >= 0.0 { 1.0 } else { -1.0 };
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for k in 0..m {
            let (i0, i1, i2) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (poly[i0], poly[i1], poly[i2]);
            if cross2(a, b, c) * orient <= 1e-7 {
                continue; // reflex or collinear corner: not an ear
            }
            let blocked = idx.iter().any(|&j| j != i0 && j != i1 && j != i2 && point_in_tri(poly[j], a, b, c));
            if blocked {
                continue;
            }
            out.push([i0, i1, i2]);
            idx.remove(k);
            clipped = true;
            break;
        }
        if !clipped {
            break;
        }
    }
    // Whatever is left (a triangle, or an outline too tangled to clip).
    for k in 1..idx.len().saturating_sub(1) {
        out.push([idx[0], idx[k], idx[k + 1]]);
    }
    out
}

impl MeshData {
    /// [r44-ground] A number for all the mesh holds: two meshes with the same
    /// one are drawn the same.
    pub fn fingerprint(&self) -> u64 {
        fn eat<const N: usize>(h: &mut [u64; 2], v: &[[f32; N]]) {
            h[0] = (h[0] ^ v.len() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
            for a in v {
                for (k, x) in a.iter().enumerate() {
                    let l = &mut h[k & 1];
                    *l = (*l ^ x.to_bits() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
                }
            }
        }
        let mut h = [0x51_7C_C1_B7_27_22_0A_95u64, 0x2545_F491_4F6C_DD1D];
        eat(&mut h, &self.positions);
        eat(&mut h, &self.normals);
        eat(&mut h, &self.colors);
        eat(&mut h, &self.uvs);
        eat(&mut h, &self.tangents);
        eat(&mut h, &self.aux);
        for i in &self.indices {
            h[0] = (h[0] ^ *i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
        }
        crate::hash::hash2(h[0], h[1])
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// [r19-photo] Split every flat-lying triangle (all three corners
    /// under `max_y`, facing up) into four at its edge midpoints until no
    /// edge is longer than `max_edge`, every attribute interpolated. A
    /// park's lawn, paths and paving are drawn on a flat datum and lifted
    /// onto the ground vertex by vertex; a 30 m lawn triangle on a hillside
    /// became one tilted plane, its middle floating over the slope or sunk
    /// into it. Uprights (kerbs, posts, walls) are left alone.
    pub fn subdivide_flat(&mut self, max_edge: f32, max_y: f32) {
        let has_aux = !self.aux.is_empty();
        if has_aux {
            self.aux.resize(self.positions.len(), [0.0, 0.0]);
        }
        let tris: Vec<[u32; 3]> = self.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect();
        let mut out: Vec<u32> = Vec::with_capacity(self.indices.len());
        let mut stack: Vec<[u32; 3]> = Vec::new();
        for t in tris {
            stack.push(t);
            while let Some(t) = stack.pop() {
                let p = t.map(|i| Vec3::from(self.positions[i as usize]));
                let flat = p.iter().all(|q| q.y < max_y) && self.normals.get(t[0] as usize).is_some_and(|n| n[1] > 0.9);
                let long = (0..3).map(|k| p[k].distance(p[(k + 1) % 3])).fold(0.0f32, f32::max);
                if !flat || long <= max_edge || self.positions.len() > 4_000_000 {
                    out.extend_from_slice(&t);
                    continue;
                }
                let m = [self.midpoint(t[0], t[1], has_aux), self.midpoint(t[1], t[2], has_aux), self.midpoint(t[2], t[0], has_aux)];
                stack.push([t[0], m[0], m[2]]);
                stack.push([m[0], t[1], m[1]]);
                stack.push([m[2], m[1], t[2]]);
                stack.push([m[0], m[1], m[2]]);
            }
        }
        self.indices = out;
    }

    /// [r19-flagsR] (FL16/FL14) Cut every triangle from index `first` on
    /// that crosses the line through `a` across `dir` (x, z) in two, so no
    /// triangle spans it: the new corners on the line are made twice, one
    /// for each side, nudged `eps` off it to that side. A lot's fill is
    /// set on its pads corner by corner; a fill triangle straddling a
    /// stepped lot's step became a tilted sheet from one pad to the other,
    /// a slope of gravel across the buildings on hillside lots.
    pub fn split_by_line(&mut self, first: usize, a: glam::Vec2, dir: glam::Vec2, eps: f32) {
        let side = |m: &Self, i: u32| {
            let p = m.positions[i as usize];
            (glam::Vec2::new(p[0], p[2]) - a).dot(dir)
        };
        let tris: Vec<[u32; 3]> = self.indices[first.min(self.indices.len())..].chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect();
        self.indices.truncate(first.min(self.indices.len()));
        let aux = !self.aux.is_empty();
        if aux {
            self.aux.resize(self.positions.len(), [0.0, 0.0]);
        }
        for t in tris {
            let d = t.map(|i| side(self, i));
            if d.iter().all(|&x| x >= -1e-4) || d.iter().all(|&x| x <= 1e-4) {
                self.indices.extend_from_slice(&t);
                continue;
            }
            for sign in [1.0f32, -1.0] {
                let mut poly: Vec<u32> = Vec::with_capacity(4);
                for k in 0..3 {
                    let (i, j) = (t[k], t[(k + 1) % 3]);
                    let (di, dj) = (d[k] * sign, d[(k + 1) % 3] * sign);
                    if di >= 0.0 {
                        poly.push(i);
                    }
                    if (di >= 0.0) != (dj >= 0.0) {
                        let f = di / (di - dj);
                        let v = self.lerp_vertex(i, j, f, aux);
                        let p = &mut self.positions[v as usize];
                        p[0] += dir.x * eps * sign;
                        p[2] += dir.y * eps * sign;
                        poly.push(v);
                    }
                }
                for k in 1..poly.len().saturating_sub(1) {
                    self.indices.extend_from_slice(&[poly[0], poly[k], poly[k + 1]]);
                }
            }
        }
    }

    /// A new vertex `f` of the way from `a` to `b`.
    fn lerp_vertex(&mut self, a: u32, b: u32, f: f32, aux: bool) -> u32 {
        let (a, b) = (a as usize, b as usize);
        let l = |x: f32, y: f32| x + (y - x) * f;
        let i = self.positions.len() as u32;
        let (pa, pb) = (self.positions[a], self.positions[b]);
        self.positions.push([l(pa[0], pb[0]), l(pa[1], pb[1]), l(pa[2], pb[2])]);
        if self.normals.len() > b.max(a) {
            self.normals.push(self.normals[a]);
        }
        if self.colors.len() > b.max(a) {
            let (x, y) = (self.colors[a], self.colors[b]);
            self.colors.push([l(x[0], y[0]), l(x[1], y[1]), l(x[2], y[2]), l(x[3], y[3])]);
        }
        if self.uvs.len() > b.max(a) {
            let (x, y) = (self.uvs[a], self.uvs[b]);
            self.uvs.push([l(x[0], y[0]), l(x[1], y[1])]);
        }
        if self.tangents.len() > b.max(a) {
            self.tangents.push(self.tangents[a]);
        }
        if aux {
            let (x, y) = (self.aux[a], self.aux[b]);
            self.aux.push([l(x[0], y[0]), l(x[1], y[1])]);
        }
        i
    }

    /// A new vertex halfway between `a` and `b`.
    fn midpoint(&mut self, a: u32, b: u32, aux: bool) -> u32 {
        let (a, b) = (a as usize, b as usize);
        let mix3 = |x: [f32; 3], y: [f32; 3]| [(x[0] + y[0]) * 0.5, (x[1] + y[1]) * 0.5, (x[2] + y[2]) * 0.5];
        let mix4 = |x: [f32; 4], y: [f32; 4]| [(x[0] + y[0]) * 0.5, (x[1] + y[1]) * 0.5, (x[2] + y[2]) * 0.5, (x[3] + y[3]) * 0.5];
        let mix2 = |x: [f32; 2], y: [f32; 2]| [(x[0] + y[0]) * 0.5, (x[1] + y[1]) * 0.5];
        let i = self.positions.len() as u32;
        self.positions.push(mix3(self.positions[a], self.positions[b]));
        if self.normals.len() > b.max(a) {
            self.normals.push(self.normals[a]);
        }
        if self.colors.len() > b.max(a) {
            self.colors.push(mix4(self.colors[a], self.colors[b]));
        }
        if self.uvs.len() > b.max(a) {
            self.uvs.push(mix2(self.uvs[a], self.uvs[b]));
        }
        if self.tangents.len() > b.max(a) {
            self.tangents.push(self.tangents[a]);
        }
        if aux {
            self.aux.push(mix2(self.aux[a], self.aux[b]));
        }
        i
    }

    pub fn append(&mut self, other: &MeshData) {
        let base = self.positions.len() as u32;
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
        self.colors.extend_from_slice(&other.colors);
        self.uvs.extend_from_slice(&other.uvs);
        self.tangents.extend_from_slice(&other.tangents);
        self.indices.extend(other.indices.iter().map(|i| i + base));
        // [r12-grime] The weathering channel stays one pair per vertex.
        if !other.aux.is_empty() {
            self.aux.resize(base as usize, [0.0; 2]);
            self.aux.extend_from_slice(&other.aux);
        }
    }

    /// [r12-grime] Give the vertices from `start` on the weathering pair
    /// `aux` (the channel is padded with `[0, 0]` up to `start`).
    pub fn set_aux(&mut self, start: usize, aux: [f32; 2]) {
        let n = self.positions.len();
        self.aux.resize(start.min(n), [0.0; 2]);
        self.aux.resize(n, aux);
    }

    /// [r12-grime] Give each vertex from `start` on the weathering pair
    /// `f` makes of its position.
    pub fn set_aux_with(&mut self, start: usize, f: impl Fn([f32; 3]) -> [f32; 2]) {
        let n = self.positions.len();
        self.aux.resize(start.min(n), [0.0; 2]);
        for k in self.aux.len()..n {
            self.aux.push(f(self.positions[k]));
        }
    }

    /// [r12-grime] The weathering channel one pair per vertex, `[0, 0]`
    /// where none was set (empty when none was ever set).
    pub fn aux_full(&self) -> Vec<[f32; 2]> {
        if self.aux.is_empty() {
            return Vec::new();
        }
        let mut a = self.aux.clone();
        a.resize(self.positions.len(), [0.0; 2]);
        a
    }

    /// [r42-look] Drop the vertices no triangle uses (after triangles were
    /// taken out), the rest in their order.
    pub fn drop_unused(&mut self) {
        let mut map = vec![u32::MAX; self.positions.len()];
        for &i in &self.indices {
            map[i as usize] = 0;
        }
        let used: Vec<bool> = map.iter().map(|m| *m == 0).collect();
        let mut n = 0;
        for m in map.iter_mut().filter(|m| **m == 0) {
            *m = n;
            n += 1;
        }
        fn keep<T>(v: &mut Vec<T>, used: &[bool]) {
            let mut i = 0;
            v.retain(|_| {
                i += 1;
                used[i - 1]
            });
        }
        keep(&mut self.positions, &used);
        keep(&mut self.normals, &used);
        keep(&mut self.colors, &used);
        keep(&mut self.uvs, &used);
        keep(&mut self.tangents, &used);
        // (The weathering channel may stop short of the last vertices.)
        keep(&mut self.aux, &used);
        for i in &mut self.indices {
            *i = map[*i as usize];
        }
    }

    /// [r45-cars] Make corners that are alike in all that is drawn one: the
    /// same triangles with fewer corners to keep on the graphics card and to
    /// work through. (Tangents do not count, so only for what is drawn
    /// without them.)
    pub fn weld(&mut self) {
        let mut seen = std::collections::HashMap::with_capacity(self.positions.len());
        let first: Vec<u32> = (0..self.positions.len())
            .map(|i| {
                let bits = |v: Option<&[f32; 2]>| v.copied().unwrap_or_default().map(f32::to_bits);
                let normal = self.normals.get(i).map(|n| n.map(f32::to_bits));
                let color = self.colors.get(i).map(|c| c.map(f32::to_bits));
                let corner = (self.positions[i].map(f32::to_bits), normal, color, bits(self.uvs.get(i)), bits(self.aux.get(i)));
                *seen.entry(corner).or_insert(i as u32)
            })
            .collect();
        for i in &mut self.indices {
            *i = first[*i as usize];
        }
        self.drop_unused();
    }

    /// Split off everything added since the mesh had `vstart` vertices and
    /// `istart` indices, rebased to start at zero. Meshes only grow by
    /// appending, so the tail's indices all point into the tail.
    pub fn take_from(&mut self, vstart: usize, istart: usize) -> MeshData {
        let vstart = vstart.min(self.positions.len());
        let istart = istart.min(self.indices.len());
        let mut out = MeshData {
            positions: self.positions.split_off(vstart),
            normals: self.normals.split_off(vstart.min(self.normals.len())),
            colors: self.colors.split_off(vstart.min(self.colors.len())),
            uvs: self.uvs.split_off(vstart.min(self.uvs.len())),
            tangents: self.tangents.split_off(vstart.min(self.tangents.len())),
            indices: self.indices.split_off(istart),
            aux: self.aux.split_off(vstart.min(self.aux.len())),
        };
        for i in &mut out.indices {
            *i -= vstart as u32;
        }
        out
    }

    fn push(&mut self, p: Vec3, n: Vec3, color: [f32; 4], basis: (Vec3, Vec3)) {
        self.positions.push(p.to_array());
        self.normals.push(n.to_array());
        self.colors.push(color);
        self.uvs.push([p.dot(basis.0), p.dot(basis.1)]);
        self.tangents.push([basis.0.x, basis.0.y, basis.0.z, 1.0]);
    }

    /// A quad from four corners in counter-clockwise order (seen from the
    /// front). Normal is computed from the corners.
    ///
    /// A planar convex quad is two triangles sharing four vertices and one
    /// normal. A twisted (non-planar) quad, as a lofted floor band whose
    /// plate turns, gets each triangle its own vertices and normal, and a
    /// concave one is split along the diagonal that lies inside it: the
    /// normal used to come from corners 0, 1 and 3 alone, and on such quads
    /// it pointed against the winding of one triangle (772 of 21,680 on a
    /// twist tower), which then lit as if seen from behind.
    pub fn quad(&mut self, corners: [Vec3; 4], color: [f32; 4]) {
        let tri = |a: usize, b: usize, c: usize| (corners[b] - corners[a]).cross(corners[c] - corners[a]);
        // The diagonal 0-2 unless the quad folds over it (concave at 1 or 3).
        let (t0, t1) = if tri(0, 1, 2).dot(tri(0, 2, 3)) < 0.0 { ([0, 1, 3], [1, 2, 3]) } else { ([0, 1, 2], [0, 2, 3]) };
        let (n0, n1) = (tri(t0[0], t0[1], t0[2]).normalize_or_zero(), tri(t1[0], t1[1], t1[2]).normalize_or_zero());
        let n = (n0 + n1).normalize_or_zero();
        if n == Vec3::ZERO {
            // Degenerate (zero-area) quad: nothing to draw, and its UVs would be NaN.
            return;
        }
        let base = self.positions.len() as u32;
        // Within about 2.5 degrees the quad is flat enough to share vertices.
        let planar = n0 == Vec3::ZERO || n1 == Vec3::ZERO || n0.dot(n1) > 0.999;
        if planar {
            let basis = uv_basis(n, Some(corners[1] - corners[0]));
            for c in corners {
                self.push(c, n, color, basis);
            }
            let ix = |t: [usize; 3]| t.map(|k| base + k as u32);
            self.indices.extend_from_slice(&ix(t0));
            self.indices.extend_from_slice(&ix(t1));
        } else {
            let mut k = base;
            for (t, tn) in [(t0, n0), (t1, n1)] {
                let basis = uv_basis(tn, Some(corners[1] - corners[0]));
                for i in t {
                    self.push(corners[i], tn, color, basis);
                }
                self.indices.extend_from_slice(&[k, k + 1, k + 2]);
                k += 3;
            }
        }
    }

    /// One quad, `w` along `along` and `h` along `up`, centred at `center`
    /// and facing `facing`: a window pane, a painted line, a poster. Two
    /// triangles where a closed box would spend twelve on faces nobody sees.
    pub fn decal(&mut self, center: Vec3, along: Vec3, up: Vec3, w: f32, h: f32, facing: Vec3, color: [f32; 4]) {
        let a = along.normalize_or_zero() * (w * 0.5);
        let u = up.normalize_or_zero() * (h * 0.5);
        self.quad_facing([center - a - u, center + a - u, center + a + u, center - a + u], facing, color);
    }

    /// Axis-aligned box in local space rotated by `yaw` around Y and translated.
    pub fn boxed(&mut self, center: Vec3, size: Vec3, yaw: f32, color: [f32; 4]) {
        let h = size * 0.5;
        let (s, c) = yaw.sin_cos();
        let rot = |p: Vec3| Vec3::new(p.x * c - p.z * s, p.y, p.x * s + p.z * c) + center;
        let corner = |x: f32, y: f32, z: f32| rot(Vec3::new(x * h.x, y * h.y, z * h.z));
        // +Y top
        self.quad([corner(-1., 1., 1.), corner(1., 1., 1.), corner(1., 1., -1.), corner(-1., 1., -1.)], color);
        // -Y bottom
        self.quad([corner(-1., -1., -1.), corner(1., -1., -1.), corner(1., -1., 1.), corner(-1., -1., 1.)], color);
        // +Z
        self.quad([corner(-1., -1., 1.), corner(1., -1., 1.), corner(1., 1., 1.), corner(-1., 1., 1.)], color);
        // -Z
        self.quad([corner(1., -1., -1.), corner(-1., -1., -1.), corner(-1., 1., -1.), corner(1., 1., -1.)], color);
        // +X
        self.quad([corner(1., -1., 1.), corner(1., -1., -1.), corner(1., 1., -1.), corner(1., 1., 1.)], color);
        // -X
        self.quad([corner(-1., -1., -1.), corner(-1., -1., 1.), corner(-1., 1., 1.), corner(-1., 1., -1.)], color);
    }

    /// Box without its bottom face, for things that sit on the ground.
    pub fn boxed_open(&mut self, center: Vec3, size: Vec3, yaw: f32, color: [f32; 4]) {
        let h = size * 0.5;
        let (s, c) = yaw.sin_cos();
        let rot = |p: Vec3| Vec3::new(p.x * c - p.z * s, p.y, p.x * s + p.z * c) + center;
        let corner = |x: f32, y: f32, z: f32| rot(Vec3::new(x * h.x, y * h.y, z * h.z));
        self.quad([corner(-1., 1., 1.), corner(1., 1., 1.), corner(1., 1., -1.), corner(-1., 1., -1.)], color);
        self.quad([corner(-1., -1., 1.), corner(1., -1., 1.), corner(1., 1., 1.), corner(-1., 1., 1.)], color);
        self.quad([corner(1., -1., -1.), corner(-1., -1., -1.), corner(-1., 1., -1.), corner(1., 1., -1.)], color);
        self.quad([corner(1., -1., 1.), corner(1., -1., -1.), corner(1., 1., -1.), corner(1., 1., 1.)], color);
        self.quad([corner(-1., -1., -1.), corner(-1., -1., 1.), corner(-1., 1., 1.), corner(-1., 1., -1.)], color);
    }

    /// Flat polygon on the ground plane at height `y`, facing up. Convex
    /// outlines are fanned; concave ones (most lots) are ear-clipped so no
    /// triangle lands outside the outline. UVs follow the world axes so the
    /// ground texture is continuous from one lot to the next.
    pub fn ground_polygon(&mut self, poly: &[Vec2], y: f32, color: [f32; 4]) {
        if poly.len() < 3 {
            return;
        }
        let base = self.positions.len() as u32;
        let basis = uv_basis(Vec3::Y, None);
        for p in poly {
            self.push(Vec3::new(p.x, y, p.y), Vec3::Y, color, basis);
        }
        // Each triangle is wound to face up on its own, and slivers are
        // dropped: an outline that crosses itself (a ground patch fitted
        // into a corner, a path doubling back) has no single winding.
        let mut tri = |a: u32, b: u32, c: u32| {
            let (pa, pb, pc) = (poly[a as usize], poly[b as usize], poly[c as usize]);
            let z = (pb - pa).perp_dot(pc - pa);
            if z.abs() < 1e-6 {
                return;
            }
            // (x, z) counter-clockwise faces down once z becomes depth.
            if z > 0.0 {
                self.indices.extend_from_slice(&[base + a, base + c, base + b]);
            } else {
                self.indices.extend_from_slice(&[base + a, base + b, base + c]);
            }
        };
        if is_convex(poly) {
            for i in 1..poly.len() as u32 - 1 {
                tri(0, i, i + 1);
            }
        } else {
            for t in triangulate(poly) {
                tri(t[0] as u32, t[1] as u32, t[2] as u32);
            }
        }
    }

    /// A flat strip of `width` along a polyline on the ground.
    pub fn ground_strip(&mut self, points: &[Vec2], width: f32, y: f32, color: [f32; 4]) {
        for w in points.windows(2) {
            let d = (w[1] - w[0]).normalize_or_zero();
            if d == Vec2::ZERO {
                continue;
            }
            let n = Vec2::new(-d.y, d.x) * width * 0.5;
            let a = w[0] + n;
            let b = w[1] + n;
            let c = w[1] - n;
            let e = w[0] - n;
            self.ground_polygon(&[a, b, c, e], y, color);
        }
    }

    /// Raised strip (kerb, sidewalk, wall footing) running from `a` to `b`,
    /// shifted sideways by `offset` (positive = right of travel), `width`
    /// across, from height `y0` to `y1`. Top and all four sides are drawn.
    pub fn strip_box(&mut self, a: Vec2, b: Vec2, offset: f32, width: f32, y0: f32, y1: f32, color: [f32; 4]) {
        let d = (b - a).normalize_or_zero();
        if d == Vec2::ZERO {
            return;
        }
        let right = Vec2::new(-d.y, d.x);
        let c0 = a + right * (offset - width * 0.5);
        let c1 = b + right * (offset - width * 0.5);
        let c2 = b + right * (offset + width * 0.5);
        let c3 = a + right * (offset + width * 0.5);
        let lo = |p: Vec2| Vec3::new(p.x, y0, p.y);
        let hi = |p: Vec2| Vec3::new(p.x, y1, p.y);
        self.quad_facing([hi(c0), hi(c1), hi(c2), hi(c3)], Vec3::Y, color);
        let out_l = Vec3::new(-right.x, 0.0, -right.y);
        let out_r = -out_l;
        self.quad_facing([lo(c0), lo(c1), hi(c1), hi(c0)], out_l, color);
        self.quad_facing([lo(c3), lo(c2), hi(c2), hi(c3)], out_r, color);
        let fwd = Vec3::new(d.x, 0.0, d.y);
        self.quad_facing([lo(c1), lo(c2), hi(c2), hi(c1)], fwd, color);
        self.quad_facing([lo(c0), lo(c3), hi(c3), hi(c0)], -fwd, color);
    }

    /// Triangle with the normal flipped, if needed, to face `outward`.
    pub fn tri_facing(&mut self, a: Vec3, b: Vec3, c: Vec3, outward: Vec3, color: [f32; 4]) {
        let n = (b - a).cross(c - a).normalize_or_zero();
        if n == Vec3::ZERO {
            return;
        }
        let (b, c, n) = if n.dot(outward) < 0.0 { (c, b, -n) } else { (b, c, n) };
        let basis = uv_basis(n, Some(b - a));
        let base = self.positions.len() as u32;
        for p in [a, b, c] {
            self.push(p, n, color, basis);
        }
        self.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    /// Quad whose normal is made to face `outward`.
    pub fn quad_facing(&mut self, corners: [Vec3; 4], outward: Vec3, color: [f32; 4]) {
        let n = (corners[1] - corners[0]).cross(corners[3] - corners[0]).normalize_or_zero();
        // A quad run to a point at its first corner (a wedge) by its area.
        let n = if n == Vec3::ZERO { (corners[2] - corners[0]).cross(corners[3] - corners[1]) } else { n };
        if n.dot(outward) < 0.0 {
            self.quad([corners[0], corners[3], corners[2], corners[1]], color);
        } else {
            self.quad(corners, color);
        }
    }

    /// Flat face closing a ring, facing `out`. The ring's vertices are
    /// pushed once and shared by every triangle: `n` vertices for a convex
    /// ring instead of three per triangle. Concave rings are ear-clipped.
    pub fn cap(&mut self, ring: &[Vec3], out: Vec3, color: [f32; 4]) {
        let n = ring.len();
        if n < 3 {
            return;
        }
        let mut normal = newell(ring);
        // `!(x > eps)` also turns away a NaN ring.
        if !(normal.length_squared() > 1e-12) {
            return;
        }
        if normal.dot(out) < 0.0 {
            normal = -normal;
        }
        let normal = normal.normalize();
        let basis = uv_basis(normal, Some(ring[1] - ring[0]));
        // Flat coordinates relative to the ring, in which counter-clockwise
        // faces along `normal` (u x v = normal).
        let o = ring[0];
        let flat: Vec<Vec2> = ring.iter().map(|p| Vec2::new((*p - o).dot(basis.0), (*p - o).dot(basis.1))).collect();
        let base = self.positions.len() as u32;
        for p in ring {
            self.push(*p, normal, color, basis);
        }
        // Each triangle is wound on its own, and the slivers of three points
        // in a line (an offset outline keeps them) are dropped: their
        // winding is rounding noise.
        let mut tri = |a: usize, b: usize, c: usize| {
            let (e1, e2) = (flat[b] - flat[a], flat[c] - flat[a]);
            let z = e1.perp_dot(e2);
            if z.abs() <= 1e-4 * e1.length() * e2.length() || z.abs() < 1e-9 {
                return;
            }
            let (b, c) = if z < 0.0 { (c, b) } else { (b, c) };
            self.indices.extend_from_slice(&[base + a as u32, base + b as u32, base + c as u32]);
        };
        if is_convex(&flat) {
            for i in 1..n - 1 {
                tri(0, i, i + 1);
            }
        } else {
            for t in triangulate(&flat) {
                tri(t[0], t[1], t[2]);
            }
        }
    }

    /// Solid between two rings with the same vertex count (a tapered or
    /// leaning tower when `top` is a scaled, shifted copy of `bottom`).
    /// Side quads are oriented from the ring's winding, not from the
    /// centroid, so a concave footprint (an L, a notched lot) gets outward
    /// sides on every edge; the caps face along and against the axis.
    pub fn frustum(&mut self, bottom: &[Vec3], top: &[Vec3], color: [f32; 4]) {
        let n = bottom.len().min(top.len());
        if n < 3 {
            return;
        }
        let axis = self.band(bottom, top, color);
        self.cap(&top[..n], axis, color);
        self.cap(&bottom[..n], -axis, color);
    }

    /// A frustum with only the caps asked for: a section of a stack whose
    /// neighbours cover its ends needs neither. Caps as [`MeshData::frustum`]
    /// lays them (top, then bottom).
    pub fn frustum_capped(&mut self, bottom: &[Vec3], top: &[Vec3], cap_bottom: bool, cap_top: bool, color: [f32; 4]) {
        let n = bottom.len().min(top.len());
        if n < 3 {
            return;
        }
        let axis = self.band(bottom, top, color);
        if cap_top {
            self.cap(&top[..n], axis, color);
        }
        if cap_bottom {
            self.cap(&bottom[..n], -axis, color);
        }
    }

    /// A turned solid round a vertical axis at `center`: `profile` is
    /// (radius, height) from the bottom up, each pair of rings one flat
    /// sided band (as stacked [`MeshData::cylinder`]s draw them), capped
    /// only at the two ends (not where the radius is zero). Cooling towers,
    /// domes, silos and chimneys: stacked cylinders spent nearly half their
    /// triangles on caps hidden inside the stack.
    pub fn lathe(&mut self, center: Vec2, profile: &[(f32, f32)], sides: usize, color: [f32; 4]) {
        if profile.len() < 2 || sides < 3 {
            return;
        }
        let rings: Vec<Vec<Vec3>> = profile.iter().map(|&(r, y)| MeshData::ngon(center, r, sides, 0.0, y)).collect();
        let last = rings.len() - 1;
        for k in 0..last {
            self.frustum_capped(&rings[k], &rings[k + 1], k == 0 && profile[0].0 > 1e-4, k + 1 == last && profile[last].0 > 1e-4, color);
        }
    }

    /// Copy `src` in turned by `yaw` about the vertical (its +x along
    /// `(cos yaw, sin yaw)` in world x, z) and moved to `at`: a boat at its
    /// mooring, a part built once and stamped many times.
    pub fn append_transformed(&mut self, src: &MeshData, at: Vec3, yaw: f32) {
        let (s, c) = yaw.sin_cos();
        let rot = |p: [f32; 3]| -> [f32; 3] { [p[0] * c - p[2] * s, p[1], p[0] * s + p[2] * c] };
        let base = self.positions.len() as u32;
        for (i, p) in src.positions.iter().enumerate() {
            let r = rot(*p);
            self.positions.push([r[0] + at.x, r[1] + at.y, r[2] + at.z]);
            self.normals.push(rot(src.normals[i]));
            self.colors.push(src.colors.get(i).copied().unwrap_or([1.0; 4]));
            self.uvs.push(src.uvs.get(i).copied().unwrap_or([0.0; 2]));
            let t = src.tangents.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]);
            let tr = rot([t[0], t[1], t[2]]);
            self.tangents.push([tr[0], tr[1], tr[2], t[3]]);
        }
        self.indices.extend(src.indices.iter().map(|i| i + base));
        if !src.aux.is_empty() {
            self.aux.resize(base as usize, [0.0; 2]);
            self.aux.extend_from_slice(&src.aux_full());
        }
    }

    /// A fan of triangles from `centre` round the closed `ring`, facing up,
    /// with the ground's world-axis texture (as `ground_polygon`), so a pad
    /// whose points stand at different heights still matches the asphalt
    /// strips' texture.
    pub fn ground_fan(&mut self, centre: Vec3, ring: &[Vec3], color: [f32; 4]) {
        let n = ring.len();
        if n < 2 {
            return;
        }
        let basis = (Vec3::X, Vec3::NEG_Z);
        let base = self.positions.len() as u32;
        self.positions.push(centre.to_array());
        for p in ring {
            self.positions.push(p.to_array());
        }
        for k in 0..=n {
            let p = if k == 0 { centre } else { ring[k - 1] };
            self.normals.push([0.0, 1.0, 0.0]);
            self.colors.push(color);
            self.uvs.push([p.dot(basis.0), p.dot(basis.1)]);
            self.tangents.push([1.0, 0.0, 0.0, 1.0]);
        }
        for k in 0..n as u32 {
            let (a, b) = (base + 1 + k, base + 1 + (k + 1) % n as u32);
            // Counter-clockwise in (x, z) seen from +Y winds clockwise once y
            // becomes z (as `ground_polygon` has it).
            let (pa, pb) = (ring[k as usize], ring[((k + 1) % n as u32) as usize]);
            let ccw = (pa - centre).x * (pb - centre).z - (pa - centre).z * (pb - centre).x > 0.0;
            if ccw {
                self.indices.extend_from_slice(&[base, b, a]);
            } else {
                self.indices.extend_from_slice(&[base, a, b]);
            }
        }
    }

    /// The sides of a frustum without its caps: a floor band or a ring of
    /// light round a shaft whose own caps would lie in the shaft's (and
    /// fight with them). Returns the axis, bottom to top.
    pub fn band(&mut self, bottom: &[Vec3], top: &[Vec3], color: [f32; 4]) -> Vec3 {
        let n = bottom.len().min(top.len());
        let (bottom, top) = (&bottom[..n], &top[..n]);
        let top_c = centroid(top);
        let bot_c = centroid(bottom);
        let axis = {
            let a = top_c - bot_c;
            if a.length_squared() > 1e-8 { a.normalize() } else { Vec3::Y }
        };
        if n < 3 {
            return axis;
        }
        // Which way round the ring goes, seen along the axis. A ring whose
        // Newell normal points along the axis has its quads [b_i, b_j, t_j,
        // t_i] facing out; the other winding needs them reversed.
        let wind = (newell(bottom) + newell(top)).dot(axis);
        let whole = (bottom.iter().chain(top.iter()).fold(Vec3::ZERO, |a, p| a + *p)) / (2 * n) as f32;
        for i in 0..n {
            let j = (i + 1) % n;
            if wind.abs() < 1e-6 {
                // Degenerate ring (a line): fall back to the centroid rule.
                let mid = (bottom[i] + bottom[j] + top[j] + top[i]) * 0.25;
                self.quad_facing([bottom[i], bottom[j], top[j], top[i]], mid - whole, color);
            } else if wind > 0.0 {
                self.quad([bottom[i], bottom[j], top[j], top[i]], color);
            } else {
                self.quad([bottom[i], top[i], top[j], bottom[j]], color);
            }
        }
        axis
    }

    /// Smooth tube through a chain of rings: a wire, a hose, a bent pipe.
    /// Ring vertices are shared by the quads on either side (normals point
    /// out from the ring's centre), and only the two ends are capped, so a
    /// six-segment wire is 52 triangles rather than six capped beams.
    pub fn strip(&mut self, rings: &[Vec<Vec3>], color: [f32; 4]) {
        let k = rings.len();
        let n = rings.iter().map(|r| r.len()).min().unwrap_or(0);
        if k < 2 || n < 3 {
            return;
        }
        let centres: Vec<Vec3> = rings.iter().map(|r| centroid(&r[..n])).collect();
        let axis0 = (centres[1] - centres[0]).normalize_or_zero();
        let wind = newell(&rings[0][..n]).dot(axis0);
        let base = self.positions.len() as u32;
        let mut along = 0.0;
        for (ri, ring) in rings.iter().enumerate() {
            if ri > 0 {
                along += centres[ri].distance(centres[ri - 1]);
            }
            let mut round = 0.0;
            for i in 0..n {
                let radial = (ring[i] - centres[ri]).normalize_or_zero();
                let tangent = (ring[(i + 1) % n] - ring[i]).normalize_or_zero();
                self.positions.push(ring[i].to_array());
                self.normals.push(radial.to_array());
                self.colors.push(color);
                self.uvs.push([along, round]);
                self.tangents.push([tangent.x, tangent.y, tangent.z, 1.0]);
                round += ring[i].distance(ring[(i + 1) % n]);
            }
        }
        for r in 0..k - 1 {
            let a = base + (r * n) as u32;
            let b = base + ((r + 1) * n) as u32;
            for i in 0..n as u32 {
                let j = (i + 1) % n as u32;
                if wind >= 0.0 {
                    self.indices.extend_from_slice(&[a + i, a + j, b + j, a + i, b + j, b + i]);
                } else {
                    self.indices.extend_from_slice(&[a + i, b + i, b + j, a + i, b + j, a + j]);
                }
            }
        }
        self.cap(&rings[0][..n], -axis0, color);
        let axis1 = (centres[k - 1] - centres[k - 2]).normalize_or_zero();
        self.cap(&rings[k - 1][..n], axis1, color);
    }

    /// Vertical cylinder (or cone when `r1 != r0`) between two heights.
    pub fn cylinder(&mut self, center: Vec2, r0: f32, r1: f32, y0: f32, y1: f32, sides: usize, color: [f32; 4]) {
        self.frustum(&MeshData::ngon(center, r0, sides, 0.0, y0), &MeshData::ngon(center, r1, sides, 0.0, y1), color);
    }

    /// [`MeshData::cylinder`] with only the caps asked for: a section of a
    /// stack, or one standing on a roof, whose ends nobody sees.
    #[allow(clippy::too_many_arguments)]
    pub fn cylinder_capped(&mut self, center: Vec2, r0: f32, r1: f32, y0: f32, y1: f32, sides: usize, cap_bottom: bool, cap_top: bool, color: [f32; 4]) {
        self.frustum_capped(&MeshData::ngon(center, r0, sides, 0.0, y0), &MeshData::ngon(center, r1, sides, 0.0, y1), cap_bottom, cap_top, color);
    }

    /// Horizontal cylinder along the direction `dir` (unit, in the ground
    /// plane), centred at `center`, at height `y`.
    pub fn pipe(&mut self, center: Vec2, dir: Vec2, len: f32, r: f32, y: f32, sides: usize, color: [f32; 4]) {
        let a = Vec3::new(center.x - dir.x * len * 0.5, y, center.y - dir.y * len * 0.5);
        let b = Vec3::new(center.x + dir.x * len * 0.5, y, center.y + dir.y * len * 0.5);
        self.tube(a, b, r, sides, color);
    }

    /// Round tube between two points in space.
    pub fn tube(&mut self, a: Vec3, b: Vec3, r: f32, sides: usize, color: [f32; 4]) {
        self.tube_capped(a, b, r, sides, true, true, color);
    }

    /// [`MeshData::tube`] with only the end caps asked for: two tubes
    /// meeting at a joint need none there.
    #[allow(clippy::too_many_arguments)]
    pub fn tube_capped(&mut self, a: Vec3, b: Vec3, r: f32, sides: usize, cap_a: bool, cap_b: bool, color: [f32; 4]) {
        let d = b - a;
        let len = d.length();
        if len < 1e-3 {
            return;
        }
        let dir = d / len;
        let (p1, p2) = perpendiculars(dir);
        let ring = |c: Vec3| -> Vec<Vec3> {
            (0..sides)
                .map(|i| {
                    let t = i as f32 / sides as f32 * std::f32::consts::TAU;
                    c + (p1 * t.cos() + p2 * t.sin()) * r
                })
                .collect()
        };
        self.frustum_capped(&ring(a), &ring(b), cap_a, cap_b, color);
    }

    /// Regular polygon in the XZ plane at height `y`.
    pub fn ngon(center: Vec2, radius: f32, sides: usize, rotation: f32, y: f32) -> Vec<Vec3> {
        (0..sides)
            .map(|i| {
                let a = rotation + i as f32 / sides as f32 * std::f32::consts::TAU;
                Vec3::new(center.x + a.cos() * radius, y, center.y + a.sin() * radius)
            })
            .collect()
    }

    /// Rectangle corners in the XZ plane, rotated by `yaw`, at height `y`.
    pub fn rect(center: Vec2, half_w: f32, half_d: f32, yaw: f32, y: f32) -> Vec<Vec3> {
        let (s, c) = yaw.sin_cos();
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .iter()
            .map(|(u, v)| {
                let x = u * half_w;
                let z = v * half_d;
                Vec3::new(center.x + x * c - z * s, y, center.y + x * s + z * c)
            })
            .collect()
    }

    /// A flat slab from `a` to `b`, `width` across (horizontal) and `thick`
    /// deep, sitting on the a-b line: a ramp or a bridge deck.
    pub fn slab(&mut self, a: Vec3, b: Vec3, width: f32, thick: f32, color: [f32; 4]) {
        let d = b - a;
        let flat = Vec3::new(d.x, 0.0, d.z);
        // No width or depth, no slab (a zero side made the normal NaN).
        if flat.length() < 1e-3 || width <= 1e-4 || thick <= 1e-4 {
            return;
        }
        let side = flat.normalize().cross(Vec3::Y) * width * 0.5;
        let up = side.cross(d.normalize()).normalize_or_zero();
        let up = if up.y < 0.0 { -up } else { up } * thick;
        let c = [a + side, a - side, a - side - up, a + side - up];
        let e = [b + side, b - side, b - side - up, b + side - up];
        self.frustum(&c, &e, color);
    }

    /// Thin square-section bar between two points in space (braces, rails,
    /// stair stringers).
    pub fn beam(&mut self, a: Vec3, b: Vec3, thickness: f32, color: [f32; 4]) {
        let d = b - a;
        let len = d.length();
        if len < 1e-3 {
            return;
        }
        let dir = d / len;
        let (p1, p2) = perpendiculars(dir);
        let (p1, p2) = (p1 * thickness * 0.5, p2 * thickness * 0.5);
        let c = [a + p1 + p2, a - p1 + p2, a - p1 - p2, a + p1 - p2];
        let e = [b + p1 + p2, b - p1 + p2, b - p1 - p2, b + p1 - p2];
        self.frustum(&c, &e, color);
    }

    /// Flat strip along a polyline with mitred joins, shifted sideways by
    /// `offset` (positive = right of travel). Continuous through bends.
    pub fn path_strip(&mut self, points: &[Vec2], offset: f32, width: f32, y: f32, color: [f32; 4]) {
        let l = offset_path(points, offset - width * 0.5);
        let r = offset_path(points, offset + width * 0.5);
        for i in 0..l.len().saturating_sub(1) {
            self.ground_polygon(&[l[i], l[i + 1], r[i + 1], r[i]], y, color);
        }
    }

    /// Raised strip along a polyline with mitred joins (kerbs, pavements).
    pub fn path_box(&mut self, points: &[Vec2], offset: f32, width: f32, y0: f32, y1: f32, color: [f32; 4]) {
        let l = offset_path(points, offset - width * 0.5);
        let r = offset_path(points, offset + width * 0.5);
        let lo = |p: Vec2| Vec3::new(p.x, y0, p.y);
        let hi = |p: Vec2| Vec3::new(p.x, y1, p.y);
        let n = l.len();
        if n < 2 {
            return;
        }
        for i in 0..n - 1 {
            self.quad_facing([hi(l[i]), hi(l[i + 1]), hi(r[i + 1]), hi(r[i])], Vec3::Y, color);
            let d = (points.get(i + 1).copied().unwrap_or(points[i]) - points[i]).normalize_or_zero();
            let out_l = Vec3::new(d.y, 0.0, -d.x);
            self.quad_facing([lo(l[i]), lo(l[i + 1]), hi(l[i + 1]), hi(l[i])], out_l, color);
            self.quad_facing([lo(r[i]), lo(r[i + 1]), hi(r[i + 1]), hi(r[i])], -out_l, color);
        }
        let d0 = (points[1] - points[0]).normalize_or_zero();
        let d1 = (points[n - 1] - points[n - 2]).normalize_or_zero();
        self.quad_facing([lo(l[0]), lo(r[0]), hi(r[0]), hi(l[0])], Vec3::new(-d0.x, 0.0, -d0.y), color);
        self.quad_facing([lo(l[n - 1]), lo(r[n - 1]), hi(r[n - 1]), hi(l[n - 1])], Vec3::new(d1.x, 0.0, d1.y), color);
    }

    /// A wire that sags under its own weight between two anchors: one
    /// square-section ring strip through seven points.
    pub fn wire(&mut self, a: Vec3, b: Vec3, sag: f32, thickness: f32, color: [f32; 4]) {
        let segs = 6;
        let len = a.distance(b);
        if len < 1e-3 {
            return;
        }
        // The rings are square to the chord, so the sagging path must keep
        // moving along it: on a steep wire too much sag turns back on itself
        // and folds the tube inside out.
        let steep = ((b - a).y / len).abs();
        let sag = if steep > 1e-3 { sag.min(0.8 * len / (4.0 * steep)) } else { sag };
        let pts: Vec<Vec3> = (0..=segs)
            .map(|i| {
                let t = i as f32 / segs as f32;
                a.lerp(b, t) - Vec3::Y * (sag * 4.0 * t * (1.0 - t))
            })
            .collect();
        // One pair of perpendiculars for the whole wire so the square section
        // does not twist between rings.
        let (p1, p2) = perpendiculars((b - a).normalize());
        let (p1, p2) = (p1 * thickness * 0.5, p2 * thickness * 0.5);
        let rings: Vec<Vec<Vec3>> = pts.iter().map(|p| vec![*p + p1 + p2, *p - p1 + p2, *p - p1 - p2, *p + p1 - p2]).collect();
        self.strip(&rings, color);
    }
}

/// A polyline with its leg lengths measured once, for the many
/// `point_along` reads of furniture and dash loops: [`Polyline::at`] gives
/// exactly what `point_along` does (the same subtractions in the same
/// order) without measuring every leg again on every read.
pub struct Polyline<'a> {
    pub points: &'a [Vec2],
    lens: Vec<f32>,
    /// Total length (as `path_length`).
    pub length: f32,
}

impl<'a> Polyline<'a> {
    pub fn new(points: &'a [Vec2]) -> Self {
        let lens: Vec<f32> = points.windows(2).map(|w| w[0].distance(w[1])).collect();
        let length = lens.iter().sum();
        Self { points, lens, length }
    }

    /// Point and unit direction at arc length `s` (clamped to both ends; a
    /// single point faces +x), as [`point_along`].
    pub fn at(&self, s: f32) -> (Vec2, Vec2) {
        let pts = self.points;
        if pts.len() < 2 {
            return (pts.first().copied().unwrap_or(Vec2::ZERO), Vec2::X);
        }
        let mut s = s.max(0.0);
        for (i, &len) in self.lens.iter().enumerate() {
            if s <= len {
                let d = (pts[i + 1] - pts[i]).normalize_or_zero();
                return (pts[i] + d * s, d);
            }
            s -= len;
        }
        let n = pts.len();
        (pts[n - 1], (pts[n - 1] - pts[n - 2]).normalize_or_zero())
    }
}

/// Two unit vectors perpendicular to `dir` and to each other.
fn perpendiculars(dir: Vec3) -> (Vec3, Vec3) {
    let helper = if dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let p1 = dir.cross(helper).normalize();
    let p2 = dir.cross(p1).normalize();
    (p1, p2)
}

/// Polyline shifted sideways by `offset` (positive = right of travel) with
/// mitred corners, limited so sharp bends do not spike.
pub fn offset_path(points: &[Vec2], offset: f32) -> Vec<Vec2> {
    let n = points.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let d_in = if i > 0 { (points[i] - points[i - 1]).normalize_or_zero() } else { Vec2::ZERO };
        let d_out = if i + 1 < n { (points[i + 1] - points[i]).normalize_or_zero() } else { Vec2::ZERO };
        let d_in = if d_in == Vec2::ZERO { d_out } else { d_in };
        let d_out = if d_out == Vec2::ZERO { d_in } else { d_out };
        let n_in = Vec2::new(-d_in.y, d_in.x);
        let n_out = Vec2::new(-d_out.y, d_out.x);
        let m = (n_in + n_out).normalize_or_zero();
        let (m, scale) = if m == Vec2::ZERO { (n_in, 1.0) } else { (m, (1.0 / m.dot(n_in).max(1e-3)).min(2.0)) };
        out.push(points[i] + m * offset * scale);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Triangles of a closed convex solid whose geometric normal points at
    /// the solid's centroid.
    fn inward_facing(m: &MeshData) -> usize {
        let c = m.positions.iter().fold(Vec3::ZERO, |a, p| a + Vec3::from(*p)) / m.positions.len() as f32;
        m.indices
            .chunks(3)
            .filter(|t| {
                let a = Vec3::from(m.positions[t[0] as usize]);
                let b = Vec3::from(m.positions[t[1] as usize]);
                let cc = Vec3::from(m.positions[t[2] as usize]);
                let n = (b - a).cross(cc - a);
                n.length() > 1e-7 && n.dot((a + b + cc) / 3.0 - c) < 0.0
            })
            .count()
    }

    fn l_shape() -> Vec<Vec2> {
        vec![Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Vec2::new(10.0, 4.0), Vec2::new(4.0, 4.0), Vec2::new(4.0, 10.0), Vec2::new(0.0, 10.0)]
    }

    #[test]
    fn convex_solids_face_outward_whichever_way_they_lie() {
        let w = [1.0; 4];
        let cases: Vec<(&str, MeshData)> = vec![
            ("descending beam", { let mut m = MeshData::default(); m.beam(Vec3::new(0.0, 5.0, 0.0), Vec3::new(10.0, 2.0, 0.0), 0.5, w); m }),
            ("ascending beam", { let mut m = MeshData::default(); m.beam(Vec3::new(0.0, 2.0, 0.0), Vec3::new(10.0, 5.0, 0.0), 0.5, w); m }),
            ("horizontal pipe", { let mut m = MeshData::default(); m.pipe(Vec2::ZERO, Vec2::X, 10.0, 0.5, 2.0, 8, w); m }),
            ("ascending slab", { let mut m = MeshData::default(); m.slab(Vec3::new(0.0, 0.2, 0.0), Vec3::new(10.0, 3.2, 0.0), 5.0, 0.4, w); m }),
            ("descending slab", { let mut m = MeshData::default(); m.slab(Vec3::new(0.0, 3.2, 0.0), Vec3::new(10.0, 0.2, 0.0), 5.0, 0.4, w); m }),
            ("cylinder", { let mut m = MeshData::default(); m.cylinder(Vec2::ZERO, 1.0, 1.0, 0.0, 3.0, 12, w); m }),
            ("cone", { let mut m = MeshData::default(); m.cylinder(Vec2::ZERO, 1.0, 0.05, 0.0, 3.0, 12, w); m }),
            ("box", { let mut m = MeshData::default(); m.boxed(Vec3::ZERO, Vec3::ONE, 0.3, w); m }),
            ("dish", { let mut m = MeshData::default(); m.frustum(&MeshData::ngon(Vec2::ZERO, 0.14, 10, 0.0, 1.0), &MeshData::ngon(Vec2::new(0.0, 0.3), 0.7, 10, 0.0, 1.4), w); m }),
            ("clockwise ring", { let mut m = MeshData::default(); let mut b = MeshData::ngon(Vec2::ZERO, 2.0, 6, 0.0, 0.0); b.reverse(); let t: Vec<Vec3> = b.iter().map(|p| *p + Vec3::Y * 3.0).collect(); m.frustum(&b, &t, w); m }),
        ];
        for (label, m) in &cases {
            assert!(m.indices.len() % 3 == 0 && !m.is_empty(), "{label} is empty");
            assert_eq!(inward_facing(m), 0, "{label} has inward-facing triangles");
            assert!(m.positions.iter().all(|p| p.iter().all(|v| v.is_finite())), "{label} has NaN");
            assert_eq!(m.positions.len(), m.uvs.len());
            assert_eq!(m.positions.len(), m.tangents.len());
        }
        // Shared cap rings: a 12-gon cylinder is 12 side quads (48 verts) plus two 12-vertex caps.
        let mut m = MeshData::default();
        m.cylinder(Vec2::ZERO, 1.0, 1.0, 0.0, 3.0, 12, w);
        assert_eq!(m.positions.len(), 48 + 24);
        assert_eq!(m.indices.len() / 3, 24 + 20);
    }

    /// [r45-homes] An outline that runs out along a line and straight back is
    /// cut into triangles that lie in it. (Three lots of a saved city: their
    /// floors, and the holes for them in the ground, lay over the land beside.)
    #[test]
    fn a_hairline_does_not_spread_the_triangles() {
        let v = Vec2::new;
        for outline in [
            vec![v(1061.4042, 79.44487), v(1070.6509, 75.67453), v(1079.278, 70.18683), v(1082.4471, 67.20642), v(1082.7737, 67.452515), v(1099.9613, 80.405876), v(1106.3762, 125.13477), v(1103.7899, 107.10141), v(1066.1451, 112.500534), v(1062.7446, 88.791046)],
            vec![v(1117.7877, 489.38623), v(1149.7184, 526.92395), v(1130.5731, 504.4168), v(1129.8353, 505.04434), v(1129.0702, 505.6952), v(1124.3503, 509.70993), v(1123.829, 510.1533), v(1140.0784, 533.17975), v(1135.8416, 536.16956), v(1126.904, 543.7718), v(1123.7856, 546.9517), v(1122.3995, 532.5313), v(1121.9326, 527.6737), v(1118.5626, 495.79968)],
            vec![v(-761.691, 76.943665), v(-756.6996, 42.443027), v(-756.89795, 43.814125), v(-756.25543, 43.907085), v(-758.79395, 111.01251), v(-745.9032, 111.50015), v(-744.0936, 63.664207), v(-745.12, 90.79655), v(-748.29254, 174.66394), v(-761.691, 165.96054), v(-761.691, 140.46619), v(-756.07587, 140.1553), v(-756.9825, 123.78039), v(-761.691, 124.04107)],
        ] {
            let area = |p: &[Vec2]| (2..p.len()).map(|i| cross2(p[0], p[i - 1], p[i])).sum::<f32>().abs() * 0.5;
            let tris: Vec<[Vec2; 3]> = triangulate(&outline).into_iter().map(|t| t.map(|k| outline[k])).collect();
            let (own, all) = (area(&outline), tris.iter().map(|t| area(t)).sum::<f32>());
            assert!((own - all).abs() < 0.01 * own, "the triangles of {own} m2 cover {all}");
            for t in tris.iter().filter(|t| area(*t) > 1.0) {
                let mid = (t[0] + t[1] + t[2]) / 3.0;
                assert!(nd_sim::geom::point_in_polygon(mid, &outline), "{t:?} lies beside the outline");
            }
            // Nor does its lawn, set in from it, which is all of it but the edge.
            let around = nd_sim::geom::perimeter(&outline);
            for inset in [0.05, 0.3, 0.6, 1.0] {
                let mut m = MeshData::default();
                m.ground_polygon(&crate::buildings::parts::offset_poly(&outline, inset), 0.0, [1.0; 4]);
                let mut lawn = 0.0;
                for t in m.indices.chunks_exact(3) {
                    let t = [0, 1, 2].map(|k| m.positions[t[k] as usize]).map(|p| Vec2::new(p[0], p[2]));
                    lawn += area(&t);
                    for (u, v) in (0..=6).flat_map(|i| (0..=6 - i).map(move |j| (i as f32 / 6.0, j as f32 / 6.0))) {
                        let p = t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * v;
                        assert!(nd_sim::geom::point_in_polygon(p, &outline) || nd_sim::geom::distance_to_outline(p, &outline) < inset + 0.1, "set in by {inset} m, the lawn reaches {p}");
                    }
                }
                assert!(lawn > own - around * inset * 1.1 - 1.0, "set in by {inset} m, {lawn} of {own} m2 are lawn, {around} m around");
            }
        }
    }

    #[test]
    fn concave_footprints_are_clipped_not_fanned() {
        let w = [1.0; 4];
        let l = l_shape();
        let mut m = MeshData::default();
        m.ground_polygon(&l, 0.0, w);
        assert_eq!(m.indices.len() / 3, 4);
        let mut area = 0.0;
        for t in m.indices.chunks(3) {
            let a = Vec3::from(m.positions[t[0] as usize]);
            let b = Vec3::from(m.positions[t[1] as usize]);
            let c = Vec3::from(m.positions[t[2] as usize]);
            let n = (b - a).cross(c - a);
            assert!(n.y > 0.0, "ground triangle faces down");
            area += n.length() * 0.5;
        }
        assert!((area - 64.0).abs() < 1e-3, "clipped area {area} should be the L's 64 m²");
        // Every side of the extruded L faces away from the solid along its own edge.
        let l3: Vec<Vec3> = l.iter().map(|p| Vec3::new(p.x, 0.0, p.y)).collect();
        let top: Vec<Vec3> = l3.iter().map(|p| *p + Vec3::Y * 5.0).collect();
        let mut m = MeshData::default();
        m.frustum(&l3, &top, w);
        for i in 0..6 {
            let e = l[(i + 1) % 6] - l[i];
            let out = Vec3::new(e.y, 0.0, -e.x);
            let n = Vec3::from(m.normals[i * 4]);
            assert!(n.dot(out) > 0.0, "side {i} of the L points into the solid");
        }
        // The caps cover the L exactly: four triangles each, all facing along the axis.
        let caps: Vec<&[u32]> = m.indices[6 * 6..].chunks(3).collect();
        assert_eq!(caps.len(), 8);
        for t in caps {
            let a = Vec3::from(m.positions[t[0] as usize]);
            let b = Vec3::from(m.positions[t[1] as usize]);
            let c = Vec3::from(m.positions[t[2] as usize]);
            let n = (b - a).cross(c - a);
            let expect = if a.y > 2.5 { 1.0 } else { -1.0 };
            assert!(n.y * expect > 0.0, "cap triangle faces into the solid");
        }
        let tris = triangulate(&l);
        assert_eq!(tris.len(), 4);
        let cw: Vec<Vec2> = l.iter().rev().copied().collect();
        assert_eq!(triangulate(&cw).len(), 4);
    }

    #[test]
    fn wire_is_one_strip_with_end_caps() {
        let mut m = MeshData::default();
        m.wire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), 0.5, 0.04, [1.0; 4]);
        // 7 rings of 4 shared vertices, 6 × 4 quads, two 4-vertex caps.
        assert_eq!(m.positions.len(), 28 + 8);
        assert_eq!(m.indices.len() / 3, 48 + 4);
        assert!(m.positions.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }

    #[test]
    fn horizontal_quads_follow_their_own_edge() {
        let mut m = MeshData::default();
        let yaw = 0.7f32;
        m.boxed(Vec3::new(5.0, 1.0, 3.0), Vec3::new(4.0, 2.0, 2.0), yaw, [1.0; 4]);
        // The top face is first: its tangent is the box's rotated x axis.
        let t = Vec3::from([m.tangents[0][0], m.tangents[0][1], m.tangents[0][2]]);
        let expect = Vec3::new(yaw.cos(), 0.0, yaw.sin());
        assert!(t.dot(expect).abs() > 0.999, "top tangent {t} should follow the box, not the world");
        // A ground polygon keeps the world axes.
        let mut g = MeshData::default();
        g.ground_polygon(&[Vec2::new(0.0, 0.0), Vec2::new(3.0, 1.0), Vec2::new(2.0, 4.0)], 0.0, [1.0; 4]);
        assert_eq!(g.tangents[0], [1.0, 0.0, 0.0, 1.0]);
    }
}

#[cfg(test)]
mod wire_tests {
    use super::*;

    /// Thin wires and tubes hundreds of metres from the origin keep their
    /// normals on the side the triangles face (the ring winding was read
    /// from cross products of world coordinates, which cancel to noise).
    #[test]
    fn far_thin_wires_face_outward() {
        for (i, at) in [Vec3::ZERO, Vec3::new(306.8, 4.0, -169.2), Vec3::new(-1500.0, 30.0, 1700.0)].into_iter().enumerate() {
            for k in 0..200u32 {
                let f = |j: u32| ((k * 7919 + j * 104_729) % 1000) as f32 / 1000.0;
                let a = at + Vec3::new(f(1) * 6.0 - 3.0, f(2) * 2.0, f(3) * 6.0 - 3.0);
                // k = 0 at the second spot: the car dealer's bunting the sweep caught.
                let (a, b0) = if i == 1 && k == 0 { (Vec3::new(306.8, 4.0, -169.2), Some(Vec3::new(309.8, 3.4, -169.5))) } else { (a, None) };
                let b = if let Some(b) = b0 { b } else if k % 2 == 0 { at + Vec3::new(f(4) * 6.0 - 3.0, f(5) * 2.0, f(6) * 6.0 - 3.0) } else { a + Vec3::new(f(4) * 0.6 - 0.3, f(5) * 2.0 - 1.0, f(6) * 0.6 - 0.3) };
                let mut m = MeshData::default();
                m.wire(a, b, 0.4, 0.025, [1.0; 4]);
                m.tube(a, b, 0.02, 4, [1.0; 4]);
                for t in m.indices.chunks_exact(3) {
                    let v = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]) - at);
                    let cross = (v[1] - v[0]).cross(v[2] - v[0]);
                    let nv: Vec3 = [t[0], t[1], t[2]].iter().map(|&i| Vec3::from(m.normals[i as usize])).sum();
                    assert!(cross.length() < 1e-6 || cross.normalize().dot(nv.normalize()) > -0.2, "case {i}/{k}: wire {a} -> {b} has a face turned against its normal");
                }
            }
        }
    }
}

#[cfg(test)]
mod subdivide_tests {
    use super::*;

    /// [r19-photo] A big flat lawn is cut into pieces no longer than asked,
    /// covering the same area; an upright face is left whole.
    #[test]
    fn flat_ground_is_cut_small_and_keeps_its_area() {
        let mut m = MeshData::default();
        m.ground_polygon(&[Vec2::new(0.0, 0.0), Vec2::new(30.0, 0.0), Vec2::new(30.0, 20.0), Vec2::new(0.0, 20.0)], 0.03, [0.2, 0.5, 0.2, 1.0]);
        m.quad_facing([Vec3::new(0.0, 0.0, 0.0), Vec3::new(30.0, 0.0, 0.0), Vec3::new(30.0, 3.0, 0.0), Vec3::new(0.0, 3.0, 0.0)], Vec3::Z, [1.0; 4]);
        let area = |m: &MeshData, up: bool| -> f32 {
            m.indices.chunks_exact(3).map(|t| {
                let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                let c = (p[1] - p[0]).cross(p[2] - p[0]);
                if (c.y.abs() > 0.5 * c.length()) == up { c.length() * 0.5 } else { 0.0 }
            }).sum()
        };
        let (flat0, wall0) = (area(&m, true), area(&m, false));
        m.subdivide_flat(4.0, 0.2);
        assert!((area(&m, true) - flat0).abs() < 0.5 && (area(&m, false) - wall0).abs() < 1e-3);
        for t in m.indices.chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            if p.iter().all(|q| q.y < 0.2) {
                for k in 0..3 {
                    assert!(p[k].distance(p[(k + 1) % 3]) <= 4.0 + 1e-3);
                }
            }
        }
        assert_eq!(m.positions.len(), m.colors.len());
        assert_eq!(m.positions.len(), m.uvs.len());
        assert_eq!(m.positions.len(), m.tangents.len());
    }

    /// [r19-flagsR] A lot's fill cut along a step: no triangle has corners
    /// on both sides of the line, the area is kept, and every attribute
    /// stays one per vertex.
    #[test]
    fn a_fill_cut_along_a_line_has_no_triangle_across_it() {
        let mut m = MeshData::default();
        m.ground_polygon(&[Vec2::new(0.0, 0.0), Vec2::new(30.0, 0.0), Vec2::new(30.0, 20.0), Vec2::new(0.0, 20.0)], 0.03, [0.2, 0.5, 0.2, 1.0]);
        let area = |m: &MeshData| -> f32 {
            m.indices.chunks_exact(3).map(|t| {
                let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5
            }).sum()
        };
        let a0 = area(&m);
        let (a, dir) = (Vec2::new(12.0, 0.0), Vec2::new(1.0, 0.2).normalize());
        m.split_by_line(0, a, dir, 0.002);
        assert!((area(&m) - a0).abs() < 0.2, "area {} -> {}", a0, area(&m));
        let mut sides = (0, 0);
        for t in m.indices.chunks_exact(3) {
            let d: Vec<f32> = t.iter().map(|&i| (Vec2::new(m.positions[i as usize][0], m.positions[i as usize][2]) - a).dot(dir)).collect();
            assert!(d.iter().all(|&x| x >= -1e-4) || d.iter().all(|&x| x <= 1e-4), "a triangle across the line: {d:?}");
            if d.iter().all(|&x| x > 0.0) {
                sides.0 += 1;
            } else {
                sides.1 += 1;
            }
        }
        assert!(sides.0 > 0 && sides.1 > 0);
        assert_eq!(m.positions.len(), m.colors.len());
        assert_eq!(m.positions.len(), m.uvs.len());
        assert_eq!(m.positions.len(), m.normals.len());
    }
}
