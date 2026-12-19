//! Facades: windows, window bands, curtain-wall lights, shopfronts,
//! entrances, signs, awnings, balconies, grime and the other wall detail.

#[allow(unused_imports)]
use super::*;
use crate::buildings::Board;

// ── facades ──────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug)]
pub struct WindowSpec {
    pub w: f32,
    pub h: f32,
    pub spacing: f32,
    /// Height of the sill above the floor.
    pub sill: f32,
    pub lit: f32,
    /// Fraction of windows boarded with plywood.
    pub boarded: f32,
    /// Chance of an air conditioner under a window.
    pub ac: f32,
    pub frame: [f32; 3],
}

impl WindowSpec {
    pub fn from_ctx(c: &Ctx) -> Self {
        Self {
            w: c.rules.window_size[0],
            h: c.rules.window_size[1],
            spacing: c.rules.window_spacing,
            sill: (c.fh() - c.rules.window_size[1]) * 0.5,
            lit: c.lit_chance(),
            boarded: c.wear * 0.5,
            ac: c.style.clutter * 0.3,
            frame: c.style.trim_color,
        }
    }
}

/// Punched windows on one face for `floors` storeys starting at `y0`.
#[allow(clippy::too_many_arguments)]
pub fn windows(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y0: f32, floors: i32, fh: f32, spec: &WindowSpec) {
    let usable = face.len - 1.4;
    let count = (usable / spec.spacing).floor() as i32;
    if count < 1 || floors < 1 {
        return;
    }
    let step = usable / count as f32;
    let w = spec.w.min(step * 0.8);
    // [r20-photo] Set into the wall: a reveal round each opening (near) and
    // a sill under it (mid), no longer a frame and a pane stuck on the wall.
    let border = (0.12f32).min((step - w) * 0.35).max(0.04);
    let sill_col = mix(spec.frame, SILL_STONE, 0.55);
    for k in 0..floors {
        let y = y0 + k as f32 * fh + spec.sill + spec.h * 0.5;
        for i in 0..count {
            let t = -usable * 0.5 + (i as f32 + 0.5) * step;
            face.window_frame(g, c, t, y, w, spec.h, 0.24, spec.frame);
            set_in(g, c, face, t, y, w, spec.h, border, spec.frame, sill_col);
            let r: f32 = rng.random();
            if r < spec.boarded {
                face.glaze(g, c, t, y, PANE, w, spec.h, Pane::Boarded);
            } else if coin(rng, spec.lit) {
                let wc = pick(rng, &c.style.window_colors);
                let col = mul(wc, rng.random_range(0.55..1.0));
                face.glaze(g, c, t, y, PANE, w, spec.h, Pane::Lit(col));
            } else {
                face.glaze(g, c, t, y, PANE, w, spec.h, Pane::Dark);
            }
            if coin(rng, spec.ac) {
                ac_unit(g, c, face, t + w * 0.25, y - spec.h * 0.5 - 0.35, 0.32);
            }
        }
    }
}

/// [r20-photo] How far a window's reveal stands proud of its wall: 9.3 cm,
/// off the round depths the styles' own boxes use.
pub const REVEAL: f32 = 0.093;

/// [r20-photo] The dense window rows (`hk::flat_windows`, `dense_windows`,
/// hundreds to a tower) set their windows in reveals only below this height
/// (the first four floors or so): the street sees those, and a tower's
/// detail stays in budget.
pub const REVEAL_UP_TO: f32 = 12.5;

/// [r20-photo] The colour a window sill is mixed toward: a pale cast stone.
pub const SILL_STONE: [f32; 3] = [0.6, 0.58, 0.55];

/// [r20-photo] A punched window's depth: the reveal round its opening
/// (`Lod::Near`, 24 triangles) and a projecting sill under it (`Lod::Mid`,
/// a 7 cm slab 18 cm proud, wider than the surround), for the generic
/// [`windows`] and the styles' own window helpers.
#[allow(clippy::too_many_arguments)]
pub fn set_in(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, border: f32, frame: [f32; 3], sill: [f32; 3]) {
    let hh = h * 0.5;
    // Depths off the round centimetres the styles' boxes use, the sill's back
    // a centimetre into the wall (no shared planes).
    g.lod(Lod::Near, |g| face.reveal(g, c, t, y, w, h, border, REVEAL, frame));
    if c.reach_out(face) > -0.25 {
        g.lod(Lod::Mid, |g| face.bx(g, &c.frame, Concrete, t, y - hh - border + 0.03, 0.079, Vec3::new(w + 2.0 * border + 0.094, 0.07, 0.182), sill));
    }
}

/// [r41-districts] How far a deep reveal stands proud of its wall: 18.7 cm,
/// a real reveal's depth, enough for its shaded returns to read from a few
/// blocks off (the r20 [`REVEAL`] only reads from across the street).
pub const DEEP_REVEAL: f32 = 0.187;
/// [r41-districts] Depth of the shadow a deep reveal casts on its glass:
/// over the panes and lights ([`PANE`], and the HK glazing at 0.04), under
/// the glazing bars (`PANE + 0.008`), off the centimetre grid.
pub const REVEAL_SHADOW: f32 = PANE + 0.0064;

/// [r41-districts] What spans the head of a [`deep_window`].
#[derive(Clone, Copy, Debug)]
pub enum Head {
    /// Nothing over the surround (a steel or timber frame in a plain wall).
    None,
    /// A cast or stone lintel a little wider than the surround, standing
    /// past it.
    Lintel([f32; 3]),
    /// A hood mould: a drip course over the head with short returns (label
    /// stops) down each side.
    Hood([f32; 3]),
    /// A segmental arch of brick over the opening (a warehouse's or a
    /// terrace's window), its band standing a little proud, in `Surface`.
    Arch(Surface, [f32; 3]),
}

/// [r41-districts] Rise of a [`Head::Arch`] over the width of the opening
/// and its surround.
const ARCH_RISE: f32 = 0.13;
/// [r41-districts] Depth of a [`Head::Arch`]'s band of voussoirs.
const ARCH_BAND: f32 = 0.34;

/// [r41-districts] The top of the [`Head::Arch`] a [`deep_window`] `w` by
/// `h` at `y` with a surround `border` wide would draw: callers whose wall
/// ends close over a window (a top floor under the eaves, a gutter, a
/// parapet's coping) compare it with the wall's top and take another
/// head where it does not fit (the arches over BrickRow's top windows ran
/// into the gutter).
pub fn arch_top(w: f32, y: f32, h: f32, border: f32) -> f32 {
    y + h * 0.5 + border + (w + 2.0 * border) * ARCH_RISE + ARCH_BAND
}

/// [r41-districts] A punched window that reads as set into its wall from a
/// few blocks off, all in `Lod::Mid`: the [`Face::deep_reveal`] round the
/// opening, a sill under it (when `sill` is given: a slab 26 cm proud, its
/// back a centimetre into the wall) and what spans its head. The glazing
/// and its flat frame stay the caller's (base mesh). Every district style's
/// window goes through here; nothing is drawn on a face standing more than
/// 0.25 m past its lot.
#[allow(clippy::too_many_arguments)]
pub fn deep_window(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, border: f32, frame: (Surface, [f32; 3]), sill: Option<[f32; 3]>, head: Head) {
    if c.reach_out(face) < -0.25 {
        return;
    }
    let (hh, f) = (h * 0.5, &c.frame);
    let ow = w + 2.0 * border;
    g.lod(Lod::Mid, |g| {
        face.deep_reveal(g, c, t, y, w, h, border, frame);
        if let Some(col) = sill {
            face.bx(g, f, Concrete, t, y - hh - border - 0.035, 0.119, Vec3::new(ow + 0.12, 0.09, 0.262), col);
        }
        match head {
            Head::None => {}
            Head::Lintel(col) => face.bx(g, f, Concrete, t, y + hh + border + 0.11, 0.1005, Vec3::new(ow + 0.24, 0.22, 0.225), col),
            Head::Arch(s, col) => {
                // Seven voussoir courses on a shallow arc springing from the
                // surround's top corners, the band 0.34 m deep, 2.6 cm proud.
                let (y0, half) = (y + hh + border, ow * 0.5 + 0.04);
                let rise = ow * ARCH_RISE;
                let rad = (half * half + rise * rise) / (2.0 * rise);
                let cy = y0 + rise - rad;
                let a0 = (half / rad).asin();
                let out = f.dir3(face.out);
                let at = |a: f32, r: f32| f.at2(face.at(t + r * a.sin(), 0.026), cy + r * a.cos());
                let m = g.part(s);
                let n = 7;
                for k in 0..n {
                    let (aa, ab) = (-a0 + 2.0 * a0 * k as f32 / n as f32, -a0 + 2.0 * a0 * (k + 1) as f32 / n as f32);
                    // Rubbed and dark voussoirs by turns, the key light.
                    let tone = if k % 2 == 0 || k == n / 2 { col } else { mul(col, 0.74) };
                    m.quad_facing([at(aa, rad), at(ab, rad), at(ab, rad + ARCH_BAND), at(aa, rad + ARCH_BAND)], out, rgba(tone));
                }
            }
            Head::Hood(col) => {
                let ya = y + hh + border + 0.07;
                face.bx(g, f, Concrete, t, ya, 0.1245, Vec3::new(ow + 0.22, 0.12, 0.273), col);
                for side in [-1.0f32, 1.0] {
                    face.bx(g, f, Concrete, t + side * (ow * 0.5 + 0.06), ya - 0.22, 0.0855, Vec3::new(0.1, 0.32, 0.195), col);
                }
            }
        }
    });
}

/// Continuous recessed window band per floor with lit segments.
pub fn band_windows(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y0: f32, floors: i32, fh: f32) {
    let f = &c.frame;
    let len = face.len * 0.92;
    let lit = c.lit_chance();
    let segs = (len / 3.0).floor().max(1.0) as i32;
    let seg = len / segs as f32;
    for k in 0..floors {
        let y = y0 + k as f32 * fh + fh * 0.55;
        face.glaze(g, c, 0.0, y, FRAME, len, fh * 0.46, Pane::Dark);
        face.bx(g, f, Matte, 0.0, y - fh * 0.26, 0.05, Vec3::new(len, 0.12, 0.12), c.style.trim_color);
        // [r20-photo] The band set into the wall: a reveal round it (near).
        g.lod(Lod::Near, |g| face.reveal(g, c, 0.0, y, len, fh * 0.46, 0.06, 0.117, mul(c.style.trim_color, 0.85)));
        for i in 0..segs {
            if !coin(rng, lit) {
                continue;
            }
            let t = -len * 0.5 + (i as f32 + 0.5) * seg;
            let wc = pick(rng, &c.style.window_colors);
            let col = mul(wc, rng.random_range(0.5..0.95));
            face.glaze(g, c, t, y, PANE, seg * 0.9, fh * 0.38, Pane::Lit(col));
        }
    }
}

/// Lit segments around a glass tower, per floor, standing just proud of the
/// facets so they read through the glazing.
pub fn curtain_lights(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, poly: &[Vec2], y0: f32, floors: i32, fh: f32) {
    curtain_lights_hiding(g, c, rng, poly, y0, floors, fh, None);
}

/// Whether a stretch of a face from `a` to `b` lies wholly inside `solid`
/// (lot-local), where nothing on it is ever seen.
pub fn buried(solid: &[Vec2], a: Vec2, b: Vec2) -> bool {
    [a, b, (a + b) * 0.5].iter().all(|p| point_in_polygon(*p, solid) && distance_to_boundary(*p, solid) > 0.05)
}

/// [`curtain_lights`] leaving out the lights that would lie inside the
/// solid `hidden` (a wing's faces inside the core it grows from). The
/// random draws are made for them all the same, so every light that is
/// drawn is the one that was drawn before.
#[allow(clippy::too_many_arguments)]
pub fn curtain_lights_hiding(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, poly: &[Vec2], y0: f32, floors: i32, fh: f32, hidden: Option<&[Vec2]>) {
    let lit = c.lit_chance();
    for face in c.faces(poly) {
        let segs = (face.len / 3.2).floor().max(1.0) as i32;
        let seg = face.len / segs as f32;
        for k in 0..floors {
            let y = y0 + k as f32 * fh + fh * 0.5;
            for i in 0..segs {
                if !coin(rng, lit) {
                    continue;
                }
                let t = -face.len * 0.5 + (i as f32 + 0.5) * seg;
                let wc = pick(rng, &c.style.window_colors);
                let col = mul(wc, rng.random_range(0.35..0.8));
                if hidden.is_some_and(|h| buried(h, face.at(t - seg * 0.425, 0.0), face.at(t + seg * 0.425, 0.0))) {
                    continue;
                }
                face.glaze(g, c, t, y, PANE, seg * 0.85, fh * 0.42, Pane::Lit(col));
            }
        }
    }
}

/// [r25-art] One facet of a lofted floor: the wall between edge `i` of the
/// outline `bottom` at `y0` and of `top` at `y0 + h` (same vertex count),
/// as `MeshData::band` and `frustum` triangulate it (two flat triangles
/// split on a diagonal). A twisting or tapering shaft's facets lean and
/// fold, so what is drawn on one is laid on these triangles, not on a
/// vertical plane through the mid-floor outline: flat panes there cross
/// the glass and show as wedges (Harvey's flag PT30-11 on the league
/// towers; the gallery's twist tower in round 21).
pub struct LoftFacet {
    q: [Vec3; 4],
    diag02: bool,
    out: Vec2,
    /// Length of the facet along the mid-floor outline.
    pub len: f32,
}

impl LoftFacet {
    pub fn new(bottom: &[Vec2], top: &[Vec2], i: usize, y0: f32, h: f32) -> LoftFacet {
        let n = bottom.len();
        let j = (i + 1) % n;
        let v3 = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
        let q = [v3(bottom[i], y0), v3(bottom[j], y0), v3(top[j], y0 + h), v3(top[i], y0 + h)];
        let tri = |a: usize, b: usize, cc: usize| (q[b] - q[a]).cross(q[cc] - q[a]);
        let diag02 = tri(0, 1, 2).dot(tri(0, 2, 3)) >= 0.0;
        let (a, b) = (bottom[i].lerp(top[i], 0.5), bottom[j].lerp(top[j], 0.5));
        let face = Face::from_edge(a, b);
        LoftFacet { q, diag02, out: face.out, len: face.len }
    }

    /// The facet's outward normal in the plan (lot-local).
    pub fn out(&self) -> Vec2 {
        self.out
    }

    /// The facet's point `u` along and `s` up (both 0..1), `depth` out of
    /// the glass, in lot-local coordinates (x, height, z).
    pub fn local(&self, u: f32, s: f32, depth: f32) -> Vec3 {
        let q = &self.q;
        let tri = |a: usize, b: usize, cc: usize| (q[b] - q[a]).cross(q[cc] - q[a]);
        let (p, nrm) = if self.diag02 {
            if s <= u { (q[0] + (q[1] - q[0]) * u + (q[2] - q[1]) * s, tri(0, 1, 2)) } else { (q[0] + (q[3] - q[0]) * s + (q[2] - q[3]) * u, tri(0, 2, 3)) }
        } else if u + s <= 1.0 {
            (q[0] + (q[1] - q[0]) * u + (q[3] - q[0]) * s, tri(0, 1, 3))
        } else {
            (q[2] + (q[3] - q[2]) * (1.0 - u) + (q[1] - q[2]) * (1.0 - s), tri(1, 2, 3))
        };
        let mut nrm = nrm.normalize_or_zero();
        if Vec2::new(nrm.x, nrm.z).dot(self.out) < 0.0 {
            nrm = -nrm;
        }
        p + nrm * depth
    }

    /// [`LoftFacet::local`] in world coordinates.
    pub fn at(&self, f: &Frame, u: f32, s: f32, depth: f32) -> Vec3 {
        let w = self.local(u, s, depth);
        f.at(w.x, w.y, w.z)
    }

    /// The point `u`, `s` on one of the facet's two triangles (`upper`: the
    /// one past the diagonal), `depth` out along that triangle's normal.
    fn on_side(&self, upper: bool, u: f32, s: f32, depth: f32) -> Vec3 {
        let q = &self.q;
        let tri = |a: usize, b: usize, cc: usize| (q[b] - q[a]).cross(q[cc] - q[a]);
        let (p, nrm) = match (self.diag02, upper) {
            (true, false) => (q[0] + (q[1] - q[0]) * u + (q[2] - q[1]) * s, tri(0, 1, 2)),
            (true, true) => (q[0] + (q[3] - q[0]) * s + (q[2] - q[3]) * u, tri(0, 2, 3)),
            (false, false) => (q[0] + (q[1] - q[0]) * u + (q[3] - q[0]) * s, tri(0, 1, 3)),
            (false, true) => (q[2] + (q[3] - q[2]) * (1.0 - u) + (q[1] - q[2]) * (1.0 - s), tri(1, 2, 3)),
        };
        let mut nrm = nrm.normalize_or_zero();
        if Vec2::new(nrm.x, nrm.z).dot(self.out) < 0.0 {
            nrm = -nrm;
        }
        p + nrm * depth
    }

    /// A pane from `u0..u1` along and `s0..s1` up, `depth` out, laid on the
    /// facet: cut along the facet's diagonal into the piece on each of its
    /// two triangles, each flat and parallel to its own, so no part of the
    /// pane dips into the glass at the fold (a grid of small quads did, by
    /// centimetres on a floor that twists hard: specks in every pane).
    #[allow(clippy::too_many_arguments)]
    pub fn pane(&self, m: &mut crate::mesh::MeshData, f: &Frame, u0: f32, u1: f32, s0: f32, s1: f32, depth: f32, color: [f32; 4]) {
        let out = f.dir3(self.out);
        // Signed side of the diagonal: negative on the lower triangle.
        let side = |p: Vec2| if self.diag02 { p.y - p.x } else { p.x + p.y - 1.0 };
        let rect = [Vec2::new(u0, s0), Vec2::new(u1, s0), Vec2::new(u1, s1), Vec2::new(u0, s1)];
        for upper in [false, true] {
            let sign = if upper { -1.0 } else { 1.0 };
            let mut ring: Vec<Vec2> = Vec::with_capacity(6);
            for k in 0..4 {
                let (a, b) = (rect[k], rect[(k + 1) % 4]);
                let (da, db) = (side(a) * sign, side(b) * sign);
                if da <= 0.0 {
                    ring.push(a);
                }
                if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
                    ring.push(a.lerp(b, da / (da - db)));
                }
            }
            if ring.len() < 3 {
                continue;
            }
            let world: Vec<Vec3> = ring
                .iter()
                .map(|p| {
                    let w = self.on_side(upper, p.x, p.y, depth);
                    f.at(w.x, w.y, w.z)
                })
                .collect();
            m.cap(&world, out, color);
        }
    }
}

/// [r21-detail] [`curtain_lights`] for one lofted floor (a twisting or
/// tapering shaft), from the outline `bottom` at `y0` to `top` at
/// `y0 + fh` (same vertex count): each lit pane laid on the glass itself
/// ([`LoftFacet`]), a pane's depth out. Makes the same random draws as
/// `curtain_lights` on the mid-floor outline.
pub fn lofted_curtain_lights(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, bottom: &[Vec2], top: &[Vec2], y0: f32, fh: f32) {
    if bottom.len() < 3 || bottom.len() != top.len() {
        return;
    }
    let f = &c.frame;
    let lit = c.lit_chance();
    for i in 0..bottom.len() {
        let facet = LoftFacet::new(bottom, top, i, y0, fh);
        let segs = (facet.len / 3.2).floor().max(1.0) as i32;
        let seg = facet.len / segs as f32;
        for k in 0..segs {
            if !coin(rng, lit) {
                continue;
            }
            let t = (k as f32 + 0.5) * seg;
            let wc = pick(rng, &c.style.window_colors);
            let col = mul(wc, rng.random_range(0.35..0.8));
            let (u0, u1) = ((t - seg * 0.425) / facet.len, (t + seg * 0.425) / facet.len);
            window_light(g, c, |g| facet.pane(g.part(Glow), f, u0, u1, 0.5 - 0.21, 0.5 + 0.21, crate::depth::PANE, rgba(col)));
        }
    }
}

/// Glass shopfront with a lit interior, a fascia sign band and shutters where
/// the building is run down.
pub fn storefront(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y0: f32, h: f32) {
    let f = &c.frame;
    let len = face.len * 0.9;
    let units = (len / 6.0).floor().max(1.0) as i32;
    let unit = len / units as f32;
    for i in 0..units {
        let t = -len * 0.5 + (i as f32 + 0.5) * unit;
        let shuttered = coin(rng, c.wear * 0.7);
        if shuttered {
            face.decal(g, f, Metal, t, y0 + h * 0.45, 0.06, unit * 0.9, h * 0.9, mul(pick(rng, &c.palette.metal_paint), 0.8));
            grime(g, c, rng, face, y0, y0 + h, 2.0);
        } else {
            face.glaze(g, c, t, y0 + h * 0.45, 0.04, unit * 0.9, h * 0.8, Pane::Dark);
            // [r20-photo] Shopfront glass set back in its opening (near).
            g.lod(Lod::Near, |g| face.reveal(g, c, t, y0 + h * 0.45, unit * 0.9, h * 0.8, 0.08, 0.157, mul(c.style.trim_color, 0.7)));
            if coin(rng, 0.5 + 0.4 * c.lit_chance()) {
                let wc = pick(rng, &c.palette.glow_colors);
                face.glaze(g, c, t, y0 + h * 0.45, 0.06, unit * 0.86, h * 0.72, Pane::Lit(mul(wc, 0.6)));
            }
            // door
            face.decal(g, f, Matte, t + unit * 0.3, y0 + 1.1, 0.08, 1.0, 2.2, DARK);
        }
        // fascia and sign
        face.bx(g, f, Matte, t, y0 + h * 0.93, 0.12, Vec3::new(unit * 0.96, h * 0.14, 0.2), mul(c.style.trim_color, 0.8));
        if coin(rng, c.rules.sign_chance) {
            sign_board(g, c, rng, face, t, y0 + h * 0.93, unit * 0.7, h * 0.1);
        }
        if rng.random_bool(0.35) {
            awning(g, c, rng, face, t, y0 + h * 0.78, unit * 0.8);
        }
    }
}

/// Roll-up door with a lit lamp above it.
pub fn roller_door(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, w: f32, h: f32, color: [f32; 3]) {
    let f = &c.frame;
    face.decal(g, f, Metal, t, h * 0.5, 0.05, w, h, color);
    face.bx(g, f, Matte, t, h + 0.15, 0.08, Vec3::new(w + 0.4, 0.3, 0.14), CHARCOAL);
    face.bx(g, f, Glow, t, h + 0.5, 0.25, Vec3::new(0.5, 0.18, 0.3), c.palette.street_lamp);
}

/// Recessed doorway with glass doors, a canopy and lamps.
pub fn entrance(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, w: f32, h: f32) {
    let f = &c.frame;
    face.bx(g, f, Matte, t, h * 0.5, -0.3, Vec3::new(w + 0.6, h, 0.8), DARK);
    // Half a centimetre off the grid: mullions 12 cm deep (podium office)
    // put their faces at exactly 12 cm, and the door glass flickered on them.
    face.glaze(g, c, t, h * 0.5, 0.125, w, h * 0.95, Pane::Dark);
    let lit = coin(rng, 0.6 + 0.4 * c.lit_chance());
    if lit {
        let col = mul(pick(rng, &c.style.window_colors), 0.7);
        face.glaze(g, c, t, h * 0.5, 0.145, w * 0.9, h * 0.85, Pane::Lit(col));
    }
    canopy(g, c, face, t, h + 0.3, w + 1.6, 2.0, mul(c.style.trim_color, 0.9));
    // Doorstep paving, as deep as the forecourt allows.
    let step = (2.2f32).min(c.reach_out(face) - 0.2);
    if step > 0.4 {
        face.bx(g, f, Matte, t, 0.08, step * 0.5, Vec3::new(w + 1.2, 0.16, step), mul(c.palette.paving, 1.1));
    }
}

/// Canopy over a face, `depth` out from it but never past the lot edge.
pub fn canopy(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, depth: f32, color: [f32; 3]) {
    let f = &c.frame;
    let depth = depth.min(c.reach_out(face) - 0.2);
    if depth < 0.5 {
        return;
    }
    face.bx(g, f, Panel, t, y, depth * 0.5, Vec3::new(w, 0.25, depth), color);
    face.bx(g, f, Glow, t, y - 0.16, depth * 0.5, Vec3::new(w * 0.5, 0.06, depth * 0.3), mul(c.palette.lamp, 0.8));
}

pub fn awning(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y: f32, w: f32) {
    let f = &c.frame;
    let col = pick(rng, &c.palette.awning_colors);
    let col = mul(col, 1.0 - 0.4 * c.wear);
    face.bx(g, f, Tarp, t, y, 0.7, Vec3::new(w, 0.1, 1.4), col);
    face.bx(g, f, Tarp, t, y - 0.2, 1.4, Vec3::new(w, 0.4, 0.06), col);
    for side in [-1.0f32, 1.0] {
        face.bx(g, f, Matte, t + side * w * 0.48, y - 0.1, 0.7, Vec3::new(0.05, 0.2, 1.4), CHARCOAL);
    }
}

/// Sign: dark backing with glowing lettering. [r17-logos] Real letters
/// in the stroke font (`crate::logo_font`); they were blocks of light
/// standing for letters. [r22-signs] What it says is the building's sign
/// plan (`Ctx::signs`): a business in it in that business's own logo and
/// lettering, an empty shop's TO LET, a framed ad, an old word painted
/// over, or no board at all (it put a random trade word on any board: LOANS
/// over a block of flats).
pub fn sign_board(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y: f32, w: f32, h: f32) {
    let f = &c.frame;
    let _ = pick(rng, &c.palette.sign_colors);
    let k = 1.0 - 0.6 * c.wear * rng.random::<f32>();
    let letters = ((w / (h * 0.8)).floor() as i32).clamp(2, 12);
    // The old letter blocks' draws, so the stream after is as before.
    for _ in 0..letters {
        let _ = coin(rng, 0.15 + 0.5 * c.wear);
    }
    let salt = nd_sim::hash::mix(c.seed, (t.to_bits() as u64) << 32 | y.to_bits() as u64);
    let centre = f.at2(face.at(t, 0.23), y);
    let out = f.dir3(face.out).normalize_or_zero();
    let read = (-out).cross(Vec3::Y).normalize_or_zero();
    match c.signs.take() {
        Board::Name(mark, name) => {
            face.bx(g, f, Matte, t, y, 0.16, Vec3::new(w + 0.2, h + 0.2, 0.12), DARK);
            let paint = crate::logo::Paint::lit(mark, 2.0 * k);
            crate::logo::sign_line(g.part(Glow), centre, read, out, w, h, Some(mark), &name.to_uppercase(), &paint, crate::logo::Ink::Brand);
        }
        Board::ToLet => to_let_board(g, c, face, t, y, 0.16, w, h, salt),
        Board::Ad => {
            // A billboard's steel frame round a screen of the town's ads.
            face.bx(g, f, Matte, t, y, 0.16, Vec3::new(w + 0.2, h + 0.2, 0.12), DARK);
            let rim = (h * 0.08).clamp(0.04, 0.12);
            let steel = mul(c.palette.steel, 1.1);
            for dy in [-1.0f32, 1.0] {
                face.bx(g, f, Metal, t, y + dy * (h * 0.5 + 0.1), 0.2, Vec3::new(w + 0.2 + rim * 2.0, rim, 0.16), steel);
            }
            for dx in [-1.0f32, 1.0] {
                face.bx(g, f, Metal, t + dx * (w * 0.5 + 0.1), y, 0.2, Vec3::new(rim, h + 0.2, 0.16), steel);
            }
            let ads = c.ads.map(|s| (s.0)(salt)).filter(|v| !v.is_empty()).unwrap_or_else(|| crate::ads::fallback_ads(nd_sim::hash::mix(c.seed, salt)));
            crate::ads::draw_screen(g.part(Glow), centre, read, out, w * 0.95, h * 0.9, &ads, c.dynamic_lights, (salt % 16) as u8);
        }
        Board::Ghost => ghost_word(g, c, face, t, y, w, h, sign_word(c, salt, w / h.max(0.1)), salt),
        Board::Nothing => {}
    }
}

/// Fresh paint over an old sign, and the old lettering through it.
const GHOST_PAINTS: [[f32; 3]; 3] = [[0.58, 0.56, 0.52], [0.42, 0.43, 0.42], [0.50, 0.44, 0.37]];
const GHOST_INKS: [[f32; 3]; 3] = [[0.08, 0.07, 0.07], [0.32, 0.07, 0.06], [0.07, 0.20, 0.12]];

/// [r22-signs] An old shop word painted over: a patch of fresh paint on the
/// wall with the old letters faint through it, unlit (a trade long gone,
/// not a business there now).
#[allow(clippy::too_many_arguments)]
pub fn ghost_word(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, h: f32, word: &str, salt: u64) {
    let f = &c.frame;
    let paint = GHOST_PAINTS[(nd_sim::hash::mix(salt, 2) % 3) as usize];
    let ink = GHOST_INKS[(nd_sim::hash::mix(salt, 3) % 3) as usize];
    face.decal(g, f, Matte, t, y, 0.03, w + 0.2, h + 0.2, mul(paint, 0.9));
    super::super::eatout::face_words(g, c, face, t, y, 0.035, w * 0.9, h * 0.7, word, Matte, mix(paint, ink, 0.4), 0.13, 0.2);
}

/// [r22-signs] An empty shop's board: pale, unlit, TO LET or FOR LEASE in
/// dark letters, `d` out from `face`.
#[allow(clippy::too_many_arguments)]
pub fn to_let_board(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, d: f32, w: f32, h: f32, salt: u64) {
    let f = &c.frame;
    let (bw, bh) = ((w * 0.6).max(1.2).min(w + 0.2), (h + 0.2).max(0.5));
    face.bx(g, f, Matte, t, y, d, Vec3::new(bw, bh, 0.12), TO_LET_BOARD);
    let word = if nd_sim::hash::mix(salt, 0x7E7) % 3 == 0 { "FOR LEASE" } else { "TO LET" };
    super::super::eatout::face_words(g, c, face, t, y, d + 0.065, bw * 0.86, bh * 0.55, word, Matte, [0.10, 0.10, 0.12], 0.13, 0.0);
}

/// A to-let board's paint.
pub const TO_LET_BOARD: [f32; 3] = [0.62, 0.60, 0.55];

/// [r17-logos] A trade word, short enough for a board `aspect` times as
/// wide as it is tall. [r22-signs] Only ever an old sign painted over
/// (`ghost_word`): no live board spells a trade nobody runs there.
pub fn sign_word(c: &Ctx, salt: u64, aspect: f32) -> &'static str {
    const SHOP: &[&str] = &[
        "NOODLES",
        "RAMEN",
        "PHARMACY",
        "HOTEL",
        "KARAOKE",
        "BAR",
        "CAFE",
        "OPEN 24H",
        "LIQUOR",
        "PAWN",
        "TATTOO",
        "NAILS",
        "DINER",
        "MARKET",
        "ARCADE",
        "CYBER",
        "REPAIRS",
        "DUMPLINGS",
        "MAHJONG",
        "TAXI",
        "HOSTEL",
        "LOANS",
        "CHROME",
        "TEA",
        "SUSHI",
        "LOUNGE",
        "MOTEL",
        "PHONES",
        "BOBA",
        "CLINIC",
    ];
    const WORKS: &[&str] = &["DEPOT", "PARTS", "TOOLS", "FREIGHT", "STEEL", "WELDING", "SCRAP", "DIESEL", "STORAGE", "MOTORS", "CARGO", "FUEL"];
    let set = if c.land_use == nd_sim::LandUse::Industrial { WORKS } else { SHOP };
    // Letters that fit: a letter is about 0.93 of its height wide.
    let max_len = ((aspect * 0.9) / 0.93).floor().max(3.0) as usize;
    let fits: Vec<&&str> = set.iter().filter(|w| w.len() <= max_len).collect();
    let pool: Vec<&&str> = if fits.is_empty() { set.iter().filter(|w| w.len() <= 4).collect() } else { fits };
    pool[(nd_sim::hash::mix(salt, 0x516) % pool.len() as u64) as usize]
}

/// Tall narrow sign hung off the facade. [r17-logos] Its word stacked a
/// letter a cell, in neon; it was a column of lit squares. [r22-signs] A
/// business's name (its first word, or its initials) in its own colour and
/// lettering, from the sign plan (`Ctx::signs`); no business left to name,
/// no sign.
pub fn vertical_sign(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y0: f32, h: f32) {
    let f = &c.frame;
    let _ = pick(rng, &c.palette.sign_colors);
    let w = 1.1;
    let cells = (h / (w * 0.9)).floor().max(1.0) as i32;
    let mut dead = Vec::with_capacity(cells as usize);
    for _ in 0..cells {
        dead.push(coin(rng, c.wear * 0.4));
    }
    // Only a business's name, and only one it has room for: anything else
    // stays on the boards for the flat signs.
    let Some((mark, name)) = c.signs.next_name() else { return };
    let up = name.to_uppercase();
    let first = up.split(' ').find(|w| w.len() >= 3).unwrap_or(&up).to_string();
    let initials: String = up.split(' ').filter_map(|w| w.chars().next()).collect();
    let word = if first.chars().count() as i32 <= cells {
        first
    } else if initials.chars().count() >= 2 && initials.chars().count() as i32 <= cells {
        initials
    } else {
        return;
    };
    let _ = c.signs.take();
    face.bx(g, f, Matte, t, y0 + h * 0.5, 0.8, Vec3::new(w + 0.2, h + 0.2, 0.3), DARK);
    for k in 0..2 {
        face.bx(g, f, Matte, t, y0 + h * (0.25 + 0.5 * k as f32), 0.35, Vec3::new(0.08, 0.08, 0.7), CHARCOAL);
    }
    let n = word.chars().count().max(1) as f32;
    let cell = h / n;
    let lh = (cell * 0.72).min(w * 0.7 * crate::logo_font::GLYPH_H / crate::logo_font::GLYPH_W);
    let out = f.dir3(face.out).normalize_or_zero();
    let read = (-out).cross(Vec3::Y).normalize_or_zero();
    let colour = crate::logo::Paint::lit(mark, 1.9).brand;
    let ty = crate::logo::Type { underline: false, ..crate::logo::type_of(mark) };
    let mut tess = crate::logo::Tess::default();
    for (i, ch) in word.chars().enumerate() {
        if dead.get(i).copied().unwrap_or(false) {
            continue;
        }
        let cy = h * 0.5 - (i as f32 + 0.5) * cell;
        let s = ch.to_string();
        let lw = crate::logo::text_w(&s, lh, ty);
        let (p, _) = crate::logo::text_prims(&s, -lw * 0.5, cy - lh * 0.5, lh, ty, crate::logo::Ink::Light);
        tess.add(&p);
    }
    let paint = crate::logo::Paint { light: colour, ..crate::logo::Paint::lit(mark, 1.0) };
    let place = crate::logo::Place { centre: f.at2(face.at(t, 0.96), y0 + h * 0.5), right: read, up: Vec3::Y, normal: out, lift: 0.004 };
    crate::logo::emit(g.part(Glow), &tess, &place, &paint, 1.0);
}

/// A framed LED billboard showing ads for real companies in town
/// ([r17-logos] `crate::ads`): each ad a frame with the company's logo and
/// name (and a slogan frame on a wide screen), cycled by the window-lights
/// shader. It was a 5 x 3 grid of cells in two random LED colours. A
/// screen on a ruin is dead.
pub fn led_screen(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y: f32, w: f32, h: f32) {
    let f = &c.frame;
    // [r25-flags] (PT30-3, Harvey: "billboard is clipping the front of this
    // building columns") The board hung 0 to 0.36 m off the wall whatever
    // stood on the wall there: a block's fins (0.6 m), pilasters, cornices
    // and balconies came through it. Now it is mounted clear of what the
    // facade has under it (`facade_relief`), on stand-off arms; where
    // something deeper than an arm's reach is in the way, there is no board.
    let relief = facade_relief(g, f, face, t, y, w + 0.4, h + 0.4, SCREEN_REACH + 0.5);
    let blocked = relief > SCREEN_REACH;
    let off = if relief > 0.02 { relief + 0.06 } else { 0.0 };
    if !blocked {
        face.bx(g, f, Matte, t, y, off + 0.18, Vec3::new(w + 0.4, h + 0.4, 0.36), DARK);
        if off > 0.0 {
            for (st, sy) in [(-0.38f32, -0.3f32), (0.38, -0.3), (-0.38, 0.3), (0.38, 0.3)] {
                face.bx(g, f, Metal, t + st * w, y + sy * h, off * 0.5, Vec3::new(0.12, 0.12, off), mul(c.palette.steel, 0.8));
            }
        }
    }
    // The old cells' draws, kept so the rest of the building comes out of
    // its random stream as before.
    let _ = pick(rng, &c.palette.led_colors);
    let _ = pick(rng, &c.palette.led_colors);
    for _ in 0..15 {
        if coin(rng, c.wear * 0.5) {
            continue;
        }
        let _ = rng.random_range(-0.2f32..0.2);
        let _ = rng.random_range(0.6f32..1.1);
    }
    let mid = face.at(t, 0.0);
    let salt = nd_sim::hash::mix(nd_sim::hash::mix(c.seed, mid.x.to_bits() as u64), (mid.y.to_bits() as u64) << 32 | y.to_bits() as u64);
    if c.wear > 0.6 && nd_sim::hash::unit(nd_sim::hash::mix(salt, 0xDEAD)) < (c.wear - 0.6) * 1.2 {
        return;
    }
    let ads = c.ads.map(|s| (s.0)(salt)).filter(|v| !v.is_empty()).unwrap_or_else(|| crate::ads::fallback_ads(nd_sim::hash::mix(c.seed, salt)));
    if blocked {
        return;
    }
    let centre = f.at2(face.at(t, off + 0.37), y);
    let out = f.dir3(face.out);
    let read = (-out).cross(Vec3::Y).normalize_or_zero();
    crate::ads::draw_screen(g.part(Glow), centre, read, out, w * 0.97, h * 0.97, &ads, c.dynamic_lights, (salt % 16) as u8);
}

/// [r25-flags] The farthest a board is mounted off its wall, metres.
pub const SCREEN_REACH: f32 = 1.0;

/// [r25-flags] (PT30-3) How far what is drawn so far stands out of `face`
/// under a panel `w` x `h` centred `t` along it at height `y`: the largest
/// distance out of the wall's plane of any triangle that crosses the
/// panel's box (its extent along the face, in height and from just off the
/// wall to `reach` out), capped at `reach`. 0 on a bare wall. The facade's
/// real outline, whatever style drew it.
pub fn facade_relief(g: &Geometry, f: &Frame, face: &Face, t: f32, y: f32, w: f32, h: f32, reach: f32) -> f32 {
    let origin = f.at2(face.mid(), 0.0);
    let (tan, out) = (f.dir3(face.tangent), f.dir3(face.out));
    let (t0, t1, y0, y1) = (t - w * 0.5 + 0.03, t + w * 0.5 - 0.03, y - h * 0.5 + 0.03, y + h * 0.5 - 0.03);
    let mut relief = 0.0f32;
    let meshes = g.parts.iter().chain(g.detail.iter().flatten());
    for m in meshes {
        // (along, up, out) of each vertex.
        let local: Vec<[f32; 3]> = m
            .positions
            .iter()
            .map(|p| {
                let d = Vec3::from_array(*p) - origin;
                [d.dot(tan), d.y, d.dot(out)]
            })
            .collect();
        for tri in m.indices.chunks_exact(3) {
            let [a, b, c] = [local[tri[0] as usize], local[tri[1] as usize], local[tri[2] as usize]];
            let lo = |k: usize| a[k].min(b[k]).min(c[k]);
            let hi = |k: usize| a[k].max(b[k]).max(c[k]);
            if hi(0) < t0 || lo(0) > t1 || hi(1) < y0 || lo(1) > y1 || hi(2) < 0.03 || lo(2) > reach {
                continue;
            }
            relief = relief.max(hi(2).min(reach));
        }
    }
    relief
}

/// [r25-flags] The height over `y_base` of the tallest thing drawn so far
/// in the strip a roof billboard `w` wide stands in along `face` (0.6 m
/// either side of its plane), up to 5 m: the roof's tanks and plant.
pub fn roof_clutter_height(g: &Geometry, f: &Frame, face: &Face, y_base: f32, w: f32) -> f32 {
    let origin = f.at2(face.mid(), 0.0);
    let (tan, out) = (f.dir3(face.tangent), f.dir3(face.out));
    let mut top = 0.0f32;
    for m in g.parts.iter().chain(g.detail.iter().flatten()) {
        for tri in m.indices.chunks_exact(3) {
            let v = [0, 1, 2].map(|k| {
                let d = Vec3::from_array(m.positions[tri[k] as usize]) - origin;
                [d.dot(tan), d.y - y_base, d.dot(out)]
            });
            let lo = |k: usize| v[0][k].min(v[1][k]).min(v[2][k]);
            let hi = |k: usize| v[0][k].max(v[1][k]).max(v[2][k]);
            if hi(0) < -w * 0.5 || lo(0) > w * 0.5 || hi(2) < -0.6 || lo(2) > 0.6 || hi(1) < 0.1 || lo(1) > 5.0 {
                continue;
            }
            top = top.max(hi(1).min(5.0));
        }
    }
    top
}

/// Roof billboard on steel legs.
pub fn billboard(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, yaw: f32, y_base: f32, w: f32, h: f32) {
    let f = &c.frame;
    let face = Face::from_edge(p - Vec2::new(yaw.cos(), yaw.sin()) * w * 0.5, p + Vec2::new(yaw.cos(), yaw.sin()) * w * 0.5);
    // [r25-flags] (PT30-3) Its legs lift it over what stands on the roof
    // under it (a water tank came through the board).
    let under = roof_clutter_height(g, f, &face, y_base, w + 0.4);
    let legs = (under + 0.3).max(1.2);
    for side in [-0.4f32, 0.4] {
        face.bx(g, f, Matte, side * w, y_base + legs * 0.5, 0.0, Vec3::new(0.25, legs, 0.25), c.palette.steel);
    }
    led_screen(g, c, rng, &face, 0.0, y_base + legs + h * 0.5, w, h);
}

/// Rust and soot streaks on a face between two heights.
pub fn grime(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y0: f32, y1: f32, amount: f32) {
    let f = &c.frame;
    let n = ((c.style.grime + c.wear) * amount * rng.random_range(0.5..1.5)) as i32;
    for _ in 0..if face.len < 0.5 { 0 } else { n } {
        let t = rng.random_range(-face.len * 0.45..face.len * 0.45);
        let sh = rng.random_range(0.8..(y1 - y0).max(1.0));
        face.decal(g, f, Rust, t, y1 - sh * 0.5, 0.02, rng.random_range(0.3..1.2), sh, c.palette.rust_stain);
    }
    // A run-down building gets tagged at street level whatever its style.
    if c.wear > 0.5 && y0 < 2.5 {
        graffiti(g, c, rng, face, y0, (y0 + 3.0).min(y1), (amount * 0.5).clamp(0.6, 2.5));
    }
}

/// Vertical downpipes with a rust patch where they leak.
pub fn downpipes(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, y_top: f32) {
    let f = &c.frame;
    let n = (face.len / 9.0).floor() as i32 + 1;
    for i in 0..n {
        let t = -face.len * 0.5 + 0.6 + i as f32 * (face.len - 1.2) / n.max(1) as f32;
        face.bx(g, f, Metal, t, y_top * 0.5, 0.12, Vec3::new(0.14, y_top, 0.14), mul(c.style.trim_color, 0.7));
        if coin(rng, c.wear) {
            face.decal(g, f, Rust, t, y_top * 0.3, 0.03, 0.5, y_top * 0.4, c.palette.rust_stain);
        }
    }
}

/// Zigzag fire escape down a face: landings per floor, diagonal stair runs.
#[allow(clippy::too_many_arguments)]
pub fn fire_escape(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, face: &Face, t: f32, y0: f32, floors: i32, fh: f32) {
    let f = &c.frame;
    let steel = mul(c.palette.steel, 0.4 + 0.2 * rng.random::<f32>());
    // Rusted through once the building is run down.
    let (s, steel) = outdoor_steel(c, steel);
    let rail = if s == Rust { Rust } else { Matte };
    let w = 4.0;
    let d = 1.1;
    for k in 1..floors {
        let y = y0 + k as f32 * fh;
        face.bx(g, f, s, t, y, d * 0.5, Vec3::new(w, 0.08, d), steel);
        face.bx(g, f, rail, t, y + 0.5, d - 0.03, Vec3::new(w, 0.04, 0.04), steel);
        face.bx(g, f, rail, t, y + 1.0, d - 0.03, Vec3::new(w, 0.04, 0.04), steel);
        for side in [-1.0f32, 1.0] {
            face.bx(g, f, rail, t + side * w * 0.5, y + 0.5, d - 0.03, Vec3::new(0.05, 1.0, 0.05), steel);
        }
        // stair run to the floor below, alternating direction
        let dir = if k % 2 == 0 { 1.0 } else { -1.0 };
        let a = f.at2(face.at(t - dir * w * 0.45, d * 0.5), y);
        let b = f.at2(face.at(t + dir * w * 0.45, d * 0.5), y - fh + 0.1);
        g.part(s).beam(a, b, 0.5, rgba(steel));
    }
    // ladder down from the first landing
    face.bx(g, f, rail, t + w * 0.4, y0 + fh * 0.6, d * 0.5, Vec3::new(0.5, fh * 0.9, 0.05), steel);
}

#[allow(clippy::too_many_arguments)]
pub fn balcony(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, depth: f32, slab: [f32; 3], rail: [f32; 3]) {
    let f = &c.frame;
    face.bx(g, f, Concrete, t, y, depth * 0.5, Vec3::new(w, 0.22, depth), slab);
    // Rail panels are decals: the front faces the street, each side faces
    // along the wall. Nobody stands on the balcony to see their backs, and a
    // tower has hundreds of them.
    // [sc-buildings] The guard stands 1.1 m over the slab (UK Approved
    // Document K table 3.1 for balconies; IBC 1015.3 asks 1.07 m): it
    // stood 0.99 m.
    face.decal(g, f, Matte, t, y + 0.66, depth - 0.05, w, 1.1, rail);
    let along = f.dir3(face.tangent);
    let out = f.dir3(face.out);
    for side in [-1.0f32, 1.0] {
        let centre = f.at2(face.at(t + side * (w * 0.5 - 0.03), depth * 0.5), y + 0.66);
        g.part(Matte).decal(centre, out, Vec3::Y, depth, 1.1, along * side, rgba(rail));
    }
}

pub fn ac_unit(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, d: f32) {
    // Under a ground-floor window on a low storey it would sink into the
    // ground.
    if y < 0.35 {
        return;
    }
    let f = &c.frame;
    face.bx(g, f, Metal, t, y, d, Vec3::new(0.8, 0.6, 0.35), mul(c.palette.steel, 0.9));
    face.decal(g, f, Matte, t, y, d + 0.18, 0.5, 0.5, DARK);
}

/// [r41-districts] Depth of the weathering streaks under sills: over the
/// grime (0.02) and an AC unit's drip (0.0215), under the graffiti (0.024).
pub const SILL_STREAK: f32 = 0.0228;

/// [r41-districts] Dirt washed off a sill down the wall from its two ends,
/// the streaks that make a facade read as old: under a sill `w` wide whose
/// underside is at `y`, `len` long (clipped by the caller to clear the
/// window below), on a share of the windows that grows with wear (`hash`
/// decides, so the building's streams are untouched). Each streak fades
/// down the wall (vertex colours, as the flank's rain stains): with the
/// `wall` known it is drawn in the wall's own surface, dark under the sill
/// and the wall's colour at its foot, so it has no edge to read as a post;
/// without it (a generic facade) it is a wide, soft shade in the look's
/// mean wall tone spreading at its foot (no point).
/// Mid detail: it reads from a few blocks off. The one place for sill
/// weathering: every style with sills calls this.
#[allow(clippy::too_many_arguments)]
pub fn sill_streaks(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, w: f32, len: f32, wall: Option<(Surface, [f32; 3])>, hash: u64) {
    let unit = |s: u32| ((hash >> s) & 0xFFFF) as f32 / 65_536.0;
    if len < 0.25 || unit(0) > 0.15 + 0.6 * c.wear + 0.2 * c.style.grime || c.reach_out(face) < -0.3 {
        return;
    }
    let len = (len * (0.45 + 0.55 * unit(16))).min(y - 0.15);
    if len < 0.2 {
        return;
    }
    let damp = mix(c.palette.rust_stain, [0.24, 0.25, 0.23], 0.7);
    // Without the wall's own colour (a generic flat front) the streak is
    // laid in render in the look's mean wall tone, twice as wide and
    // spreading at its foot, a soft shade darker under the sill: a dark narrow streak with a point read as fangs under every
    // window (the second pass's review).
    let (s, top, foot, taper, wide) = match wall {
        Some((s, col)) => (s, mul(mix(col, damp, 0.25), 0.6), col, 0.7, 1.0),
        None => {
            let n = c.style.wall_colors.len().max(1) as f32;
            let sum = c.style.wall_colors.iter().fold([0.0f32; 3], |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2]]);
            let base = if c.style.wall_colors.is_empty() { mix(damp, [0.5, 0.5, 0.48], 0.6) } else { mul([sum[0] / n, sum[1] / n, sum[2] / n], 1.0 - 0.25 * c.wear) };
            (Plaster, mul(mix(base, damp, 0.2), 0.82), base, 1.3, 1.9)
        }
    };
    g.lod(Lod::Mid, |g| {
        for (k, side) in [(32u32, -0.5f32), (40, 0.5)] {
            let l = len * (0.6 + 0.4 * unit(k));
            let sw = (0.12 + 0.14 * unit(k + 8)) * wide;
            wash_streak(g, c, face, t + side * (w - 0.06), y, sw, l, SILL_STREAK, s, top, foot, taper);
        }
    });
}

/// [r41-districts] One streak of dirt washed down a wall: `sw` wide at
/// `y` (narrowing to `taper` of that at its foot), `len` long, `d` proud of
/// `face`, in surface `s`, `top` under its source fading to `foot` (the
/// wall's own colour where it is known, so it has no lower edge). Drawn in
/// the caller's band. The one fading streak: [`sill_streaks`] and the
/// landmarks' rain and copper run-off draw with it.
#[allow(clippy::too_many_arguments)]
pub fn wash_streak(g: &mut Geometry, c: &Ctx, face: &Face, t: f32, y: f32, sw: f32, len: f32, d: f32, s: Surface, top: [f32; 3], foot: [f32; 3], taper: f32) {
    if len < 0.1 || sw < 0.02 {
        return;
    }
    let f = &c.frame;
    let out = f.dir3(face.out);
    let p = |u: f32, yy: f32| f.at2(face.at(t + u, d), yy);
    let m = g.part(s);
    let first = m.positions.len();
    m.quad_facing([p(-sw * taper * 0.5, y - len), p(sw * taper * 0.5, y - len), p(sw * 0.5, y), p(-sw * 0.5, y)], out, rgba(top));
    // Dark under its source, `foot` where it fades out.
    let (yb, yt) = (p(0.0, y - len).y, p(0.0, y).y);
    for v in first..m.positions.len() {
        let a = ((m.positions[v][1] - yb) / (yt - yb).max(1e-3)).clamp(0.0, 1.0);
        m.colors[v] = rgba(mix(foot, top, a));
    }
}
