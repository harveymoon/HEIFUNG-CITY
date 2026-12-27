//! Open ground, sampling and scatter inside a lot, and the railway track.

#[allow(unused_imports)]
use super::*;

// ── open ground ──────────────────────────────────────────────────────────────

/// A boulder: a faceted lump sunk a little into the ground at height `y`.
pub fn rock_world(g: &mut Geometry, rng: &mut impl Rng, p: Vec2, y: f32, r: f32, color: [f32; 3]) {
    let sides = rng.random_range(5..8);
    let rot = rng.random_range(0.0..std::f32::consts::TAU);
    let h = r * rng.random_range(0.5..1.0);
    let shift = Vec2::new(rng.random_range(-0.3..0.3), rng.random_range(-0.3..0.3)) * r;
    let bottom = MeshData::ngon(p, r, sides, rot, y - r * 0.25);
    let top = MeshData::ngon(p + shift, r * rng.random_range(0.35..0.6), sides, rot + 0.4, y + h);
    g.part(Stone).frustum(&bottom, &top, rgba(color));
}

/// A low bush. [r36-trees] The one shrub of the tree builder
/// (`trees::Species::Bush`: leaf cards over a clump of lobes); it was two
/// stacked frusta. The two draws it took stay, so the callers' streams do.
pub fn scrub_world(g: &mut Geometry, rng: &mut impl Rng, p: Vec2, y: f32, r: f32, color: [f32; 3]) {
    let _rot = rng.random_range(0.0..std::f32::consts::TAU);
    let h = r * rng.random_range(0.6..1.1);
    crate::trees::tree(g, p, y, crate::trees::Species::Bush, h, r, [0.3, 0.25, 0.2], color);
}

// ── sampling and scatter ─────────────────────────────────────────────────────

/// Random point inside a polygon at least `margin` from its edges, if one
/// turns up in a couple of dozen tries. The one rejection sampler behind
/// `Ctx::random_inside`, vacant lots, sites and yards.
pub fn random_in_poly(rng: &mut impl Rng, poly: &[Vec2], margin: f32) -> Option<Vec2> {
    let inner = if margin > 0.0 { offset_poly(poly, margin) } else { poly.to_vec() };
    if inner.len() < 3 {
        return None;
    }
    let (lo, hi) = bounds(&inner);
    if hi.x - lo.x < 0.2 || hi.y - lo.y < 0.2 {
        return None;
    }
    for _ in 0..24 {
        let p = Vec2::new(rng.random_range(lo.x..=hi.x), rng.random_range(lo.y..=hi.y));
        // offset_poly falls back to scaling when the margin is near the
        // inradius, which does not keep the margin on a long thin lot, so
        // the distance is checked as well.
        if point_in_polygon(p, &inner) && (margin <= 0.0 || distance_to_boundary(p, poly) >= margin) {
            return Some(p);
        }
    }
    None
}

/// Tufts of dry weeds scattered over a lot-local polygon.
pub fn weeds(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, poly: &[Vec2], n: i32) {
    let f = &c.frame;
    let (lo, hi) = bounds(poly);
    for _ in 0..n {
        let p = Vec2::new(rng.random_range(lo.x..=hi.x), rng.random_range(lo.y..=hi.y));
        if !point_in_polygon(p, poly) {
            continue;
        }
        let s = rng.random_range(0.4..1.1);
        let (col, turn) = (mul(c.palette.foliage_dry, rng.random_range(0.7..1.1)), rng.random_range(0.0..1.5));
        // [r19-photo] A low ragged tuft (a six-sided mound, its foot ring
        // jagged), not a box: weeds read as scattered olive crates.
        let w = f.to_world(p.x, p.y);
        let foot: Vec<Vec3> = (0..6).map(|k| {
            let a = turn + k as f32 * std::f32::consts::TAU / 6.0;
            let r = s * 0.5 * if k % 2 == 0 { 1.0 } else { 0.72 };
            Vec3::new(w.x + a.cos() * r, -0.02, w.y + a.sin() * r)
        }).collect();
        let top: Vec<Vec3> = (0..6).map(|k| {
            let a = turn + 0.5 + k as f32 * std::f32::consts::TAU / 6.0;
            Vec3::new(w.x + a.cos() * s * 0.16, s * 0.5, w.y + a.sin() * s * 0.16)
        }).collect();
        g.part(Foliage).frustum_capped(&foot, &top, false, true, rgba(col));
    }
}

// ── railway ──────────────────────────────────────────────────────────────────

/// Single track in world coordinates: ballast `ballast_w` wide, a raised
/// bed, sleepers every 0.7 m and two rails. The main line and yard sidings
/// are drawn by the same hand.
/// [sc-street] Standard gauge: 1435 mm between the rails' inner faces
/// (UIC / EN 13848), with a 72 mm rail head (UIC 60 / 60E1) each rail's
/// centre is 0.7535 m off the track's centre line. The rails stood at
/// 0.72 m, 80 mm wide: a 1.36 m gauge.
pub const RAIL_OFFSET: f32 = 0.7535;
/// [sc-street] Width of a rail head (UIC 60: 72 mm).
pub const RAIL_HEAD: f32 = 0.072;
/// [sc-street] A sleeper: 2.6 m long, 0.25 m wide (EN 13230 concrete
/// monoblock sleepers and timber sleepers alike are 2.6 m for standard
/// gauge), laid 0.65 m apart (Network Rail's 650 mm; 600-700 mm in Europe).
/// They were 2.5 m long, 0.7 m apart.
const SLEEPER: (f32, f32, f32) = (2.6, 0.25, 0.65);
/// [sc-street] The ballast bed's top: the sleeper and a 0.3 m shoulder each
/// side (Network Rail NR/L2/TRK/2102: 300 mm minimum; AREMA 150-300 mm); it
/// was 3.0 m, a 0.25 m shoulder past a 2.5 m sleeper.
const BALLAST_TOP: f32 = SLEEPER.0 + 0.6;

pub fn railway_track(g: &mut Geometry, pal: &Palette, pts: &[Vec2], ballast_w: f32) {
    if pts.len() < 2 {
        return;
    }
    g.part(Dirt).path_strip(pts, 0.0, ballast_w, 0.04, rgba(mul(pal.gravel, 0.85)));
    g.part(Dirt).path_strip(pts, 0.0, BALLAST_TOP, 0.1, rgba(pal.gravel));
    railway_rails(g, pal, pts);
}

/// [r41-rail] Sleepers and rails without ballast: every track's (on its
/// bed in `railway_track`), and a crossover between the two tracks of a
/// double line, laid on the line's own bed.
pub fn railway_rails(g: &mut Geometry, pal: &Palette, pts: &[Vec2]) {
    if pts.len() < 2 {
        return;
    }
    // Spread evenly, half a space from either end: so the next piece goes on with them,
    // and none hangs over the sidewalk the track ends at.
    let len = crate::mesh::path_length(pts);
    let ties = if len > SLEEPER.1 { (len / SLEEPER.2).round().max(1.0) as usize } else { 0 };
    for k in 0..ties {
        let (p, d) = crate::mesh::point_along(pts, len * (k as f32 + 0.5) / ties as f32);
        g.part(Wood).boxed(Vec3::new(p.x, 0.17, p.y), Vec3::new(SLEEPER.1, 0.14, SLEEPER.0), d.y.atan2(d.x), rgba(mul(pal.wood, 0.55)));
    }
    for side in [-1.0f32, 1.0] {
        g.part(Metal).path_box(pts, side * RAIL_OFFSET, RAIL_HEAD, 0.24, 0.38, rgba(mul(pal.steel, 0.75)));
    }
}

/// [rail-ends] A stretch of railway whose ends are not cut square: `at(s, v)`
/// is the place `s` meters along it and `v` to the right of its middle, and
/// what lies `v` beside it runs from `from(v)` to `to(v)`: the bed `bed_w`
/// wide, on it each of `tracks` (how far beside the middle) with its own
/// ballast top and rails, and the ties that have room for their whole length.
pub fn railway_slanted(g: &mut Geometry, pal: &Palette, at: &dyn Fn(f32, f32) -> Vec2, bed_w: f32, tracks: &[f32], from: &dyn Fn(f32) -> f32, to: &dyn Fn(f32) -> f32) {
    // Ballast in columns at most a meter wide, each as long as it is there.
    let mut ballast = |middle: f32, width: f32, y: f32, color: [f32; 4]| {
        let n = width.ceil() as usize;
        let ends = |k: usize| {
            let v = middle + width * (k as f32 / n as f32 - 0.5);
            (v, from(v), to(v).max(from(v)))
        };
        for ((v, v0, v1), (w, w0, w1)) in (0..n).map(|k| (ends(k), ends(k + 1))) {
            let rows = ((v1 - v0).max(w1 - w0) / 4.0).ceil() as usize;
            let row = |k: usize| k as f32 / rows as f32;
            for (a, b) in (0..rows).map(|k| (row(k), row(k + 1))) {
                let on = |s0: f32, s1: f32, share: f32| s0 + (s1 - s0) * share;
                g.part(Dirt).ground_polygon(&[at(on(v0, v1, a), v), at(on(v0, v1, b), v), at(on(w0, w1, b), w), at(on(w0, w1, a), w)], y, color);
            }
        }
    };
    ballast(0.0, bed_w, 0.04, rgba(mul(pal.gravel, 0.85)));
    for &track in tracks {
        ballast(track, BALLAST_TOP, 0.1, rgba(pal.gravel));
    }
    for &track in tracks {
        for v in [track - RAIL_OFFSET, track + RAIL_OFFSET] {
            let (a, b) = (from(v), to(v));
            if b - a > 0.05 {
                let n = ((b - a) / 3.0).ceil();
                let rail: Vec<Vec2> = (0..=n as usize).map(|k| at(a + (b - a) * k as f32 / n, v)).collect();
                g.part(Metal).path_box(&rail, 0.0, RAIL_HEAD, 0.24, 0.38, rgba(mul(pal.steel, 0.75)));
            }
        }
        // (Counted from the far end, where the ties of the track go on.)
        let across = [-0.5f32, 0.0, 0.5].map(|k| track + SLEEPER.0 * k);
        let (first, last) = (across.map(from).into_iter().fold(0.0, f32::max) + SLEEPER.1, across.map(to).into_iter().fold(f32::MAX, f32::min) - SLEEPER.1);
        let mut s = to(track) - SLEEPER.2 * 0.5;
        while s > first {
            if s < last {
                let (p, d) = (at(s, track), at(s, across[2]) - at(s, across[0]));
                g.part(Wood).boxed(Vec3::new(p.x, 0.17, p.y), Vec3::new(SLEEPER.1, 0.14, SLEEPER.0), (-d.x).atan2(d.y), rgba(mul(pal.wood, 0.55)));
            }
            s -= SLEEPER.2;
        }
    }
}

/// [r41-rail] A double-track line: one ballast bed `bed_w` wide under two
/// tracks `spacing` apart (center to center), each on its own ballast top.
pub fn railway_double_track(g: &mut Geometry, pal: &Palette, pts: &[Vec2], bed_w: f32, spacing: f32) {
    railway_double_track_bent(g, pal, pts, bed_w, spacing, &[]);
}

/// [r41-rail] (second pass) The same with tracks bent out round island
/// platforms (`bends`, as the trains run them: `nd_sim::rail::bend_shift`),
/// each on its own ballast top.
pub fn railway_double_track_bent(g: &mut Geometry, pal: &Palette, pts: &[Vec2], bed_w: f32, spacing: f32, bends: &[nd_sim::rail::TrackBend]) {
    if pts.len() < 2 {
        return;
    }
    // Through a bend, points every few meters so the track eases round it.
    let pts: Vec<Vec2> = if bends.is_empty() {
        pts.to_vec()
    } else {
        let mut out = vec![pts[0]];
        for w in pts.windows(2) {
            let k = (w[0].distance(w[1]) / 3.0).ceil().max(1.0) as usize;
            out.extend((1..=k).map(|j| w[0].lerp(w[1], j as f32 / k as f32)));
        }
        out
    };
    g.part(Dirt).path_strip(&pts, 0.0, bed_w, 0.04, rgba(mul(pal.gravel, 0.85)));
    for side in [-0.5f32, 0.5] {
        let plain = nd_sim::geom::offset_polyline(&pts, side * spacing);
        let line: Vec<Vec2> = if bends.is_empty() {
            plain
        } else {
            pts.iter().zip(&plain).map(|(c, p)| {
                let out = (*p - *c).normalize_or_zero();
                *p + out * nd_sim::rail::bend_shift(bends, *c, out)
            }).collect()
        };
        g.part(Dirt).path_strip(&line, 0.0, BALLAST_TOP, 0.1, rgba(pal.gravel));
        railway_rails(g, pal, &line);
    }
}
