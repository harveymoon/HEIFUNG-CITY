//! The built ground: the terrain graded round the roads, embankments,
//! underpasses, terraces, retaining walls and decks.

use super::*;

/// Cell of the built-ground raster, in metres.
pub const GROUND_CELL: f32 = 4.0;

/// Within this many metres of a road's edge the ground blends from the road
/// back to the natural terrain.
pub const GROUND_FALLOFF: f32 = 22.0;

/// Side slopes of embankments and cuttings: metres across per metre up. The
/// blend from a road to the terrain widens with the height to make up so
/// that no side is steeper than this.
pub const EMBANKMENT_SLOPE: f32 = 2.5;

/// [sc-street] Headroom under a road deck: 5.0 m, between the US 16 ft
/// (4.9 m, AASHTO Green Book, freeways) and the UK's 5.03 m maintained
/// headroom (DMRB CD 127); Germany builds 4.70 m (RAA). A box lorry is up
/// to 4.0-4.3 m tall.
pub const HEADROOM: f32 = 5.0;
/// Least height of one way over another for an underpass: headroom and deck
/// (the 1.4 m bridge deck `nd_procgen::terrain` draws, 5 cm under the road).
/// [sc-street] It was 4.5 m, which left 3.05 m under the deck: the highway
/// lifted over a street (and the tool's "needs" warning) gave a lorry no
/// room. What the game lifts ways to and warns about at every crossing
/// with a way laid since (`Segment::full_headroom`); see
/// [`crossing_clearance`].
pub const UNDERPASS_CLEARANCE: f32 = HEADROOM + 1.45;
/// [sc-street] The clearance crossings were built to before the scale
/// pass. A crossing of two ways from an older save keeps it, so loading a
/// city lifts no highway, widens no embankment and turns no ramp into a
/// viaduct; a crossing with any way laid since gets the full clearance.
pub const UNDERPASS_LEGACY: f32 = 4.5;
/// [sc-street] The least height of one way over another that is still
/// drawn as an underpass (deck and abutments): ways the player set at
/// levels under the clearance keep their deck (the tool warns about them),
/// as old saves had them.
pub const UNDERPASS_MIN: f32 = UNDERPASS_LEGACY;

/// [sc-street] The height the upper way of a crossing is lifted to over
/// the lower: [`UNDERPASS_CLEARANCE`] when either way was laid since the
/// scale pass, [`UNDERPASS_LEGACY`] when both come from an older save.
pub fn crossing_clearance(roads: &RoadNetwork, c: &crate::roads::Crossing) -> f32 {
    if roads.segment(c.upper.0).full_headroom || roads.segment(c.lower.0).full_headroom {
        UNDERPASS_CLEARANCE
    } else {
        UNDERPASS_LEGACY
    }
}

/// Margin of an underpass cut beyond the lower way's corridor: one cell of
/// the drawn terrain (8 m), so its slope never reaches the pavement.
pub const UNDERPASS_MARGIN: f32 = 8.0;

/// Where two ways cross without a junction (`RoadNetwork::grade_crossings`:
/// a street under the highway, a street drawn over another) and neither is
/// on a deck of its own: the upper way spans the lower on a short deck, and
/// the ground under it is cut down to the lower way between abutments.
/// Found by `Ground::build`; the renderer draws the deck and the abutments.
#[derive(Clone, Debug)]
pub struct Underpass {
    /// Where the centrelines cross.
    pub at: Vec2,
    /// Unit directions of the way passing over and of the one passing under.
    pub over_dir: Vec2,
    pub under_dir: Vec2,
    /// Their heights at the crossing.
    pub over_z: f32,
    pub under_z: f32,
    /// Change of height per metre along each way (the upper way's beyond
    /// the crossing, along `over_dir`).
    pub over_grade: f32,
    pub under_grade: f32,
    /// The upper way's change of height per metre before the crossing: it
    /// differs from `over_grade` where the crossing is the crest of a way
    /// lifted over the lower one.
    pub over_grade_back: f32,
    /// Half the width of the upper carriageway (with its shoulder or pavement).
    pub over_half_width: f32,
    /// Half the width of its corridor (with the whole pavement or verge).
    pub over_corridor_half_width: f32,
    /// Half the width of the lower way's corridor (with its pavement).
    pub under_half_width: f32,
    /// Half the width of the cut across the lower way, and half its length
    /// along it (the upper way's embankment and its slopes).
    pub cut_half_width: f32,
    pub cut_half_length: f32,
}

impl Underpass {
    /// Sine of the crossing angle (1 when square), kept away from zero.
    pub fn sin_angle(&self) -> f32 {
        self.over_dir.perp_dot(self.under_dir).abs().max(0.25)
    }

    /// Position in the crossing's frame: (along the lower way, across it).
    pub fn local(&self, p: Vec2) -> (f32, f32) {
        let d = p - self.at;
        (d.dot(self.under_dir), d.perp_dot(self.under_dir))
    }

    /// Height of the lower way `along` metres from the crossing.
    pub fn under_z_at(&self, along: f32) -> f32 {
        self.under_z + self.under_grade * along
    }

    /// Height of the upper way `along` metres from the crossing.
    pub fn over_z_at(&self, along: f32) -> f32 {
        self.over_z + if along < 0.0 { self.over_grade_back } else { self.over_grade } * along
    }

    /// Inside the cut: the ground here is the lower way's.
    pub fn in_cut(&self, p: Vec2) -> bool {
        let (along, across) = self.local(p);
        along.abs() <= self.cut_half_length && across.abs() <= self.cut_half_width
    }
}

/// How far beyond its corridor a way standing `rise` metres above (or below)
/// the terrain blends back into it: wide enough that the steepest part of
/// the blend (a smoothstep is steepest at one and a half times its mean
/// slope) is no steeper than `EMBANKMENT_SLOPE`; at least `GROUND_FALLOFF`,
/// at most 160 m.
pub fn embankment_falloff(rise: f32) -> f32 {
    GROUND_FALLOFF.max(rise * EMBANKMENT_SLOPE * 1.5).min(160.0)
}

/// Every grade-separated crossing where neither way is on a deck of its
/// own (a viaduct or a bridge over water) and one runs well above the other.
pub(super) fn find_underpasses(land: &Landscape, roads: &RoadNetwork, node_z: &[f32]) -> Vec<Underpass> {
    use crate::roads::SegmentId;
    let z = |n: crate::roads::NodeId| node_z.get(n.0 as usize).copied().unwrap_or(0.0);
    let seg_z = |sid: SegmentId, t: f32| {
        let s = roads.segment(sid);
        z(s.a) + (z(s.b) - z(s.a)) * t
    };
    // Height change per metre along `dir` leaving node `n` by a way of the
    // same kind other than `not`, if there is one.
    let beyond = |n: crate::roads::NodeId, not: SegmentId, kind: crate::roads::RoadKind| -> Option<f32> {
        let p = roads.node(n).pos;
        roads.node(n).segments.iter().copied().filter(|&o| o != not).find(|&o| roads.segment(o).alive && roads.segment(o).kind == kind).map(|o| {
            let s = roads.segment(o);
            let far = if s.a == n { s.b } else { s.a };
            (z(far) - z(n)) / roads.node(far).pos.distance(p).max(1e-3)
        })
    };
    let mut out = Vec::new();
    for c in roads.grade_crossings() {
        let (a, b) = (roads.segment(c.upper.0), roads.segment(c.lower.0));
        // Decks and tunnels need no cut: the deck spans, the tunnel is bored.
        if a.bridge || b.bridge || a.tunnel || b.tunnel {
            continue;
        }
        // Whichever is actually higher passes over: a street on a hill
        // crosses the highway in its valley on the deck.
        let (over, under) = if seg_z(c.upper.0, c.upper.1) >= seg_z(c.lower.0, c.lower.1) { (c.upper, c.lower) } else { (c.lower, c.upper) };
        let (over_z, under_z) = (seg_z(over.0, over.1), seg_z(under.0, under.1));
        if over_z - under_z < UNDERPASS_MIN - 0.05 {
            continue;
        }
        let (os, us) = (roads.segment(over.0), roads.segment(under.0));
        let (oa, ob) = roads.segment_points(over.0);
        let (ua, ub) = roads.segment_points(under.0);
        let (olen, ulen) = (oa.distance(ob).max(1e-3), ua.distance(ub).max(1e-3));
        let (over_dir, under_dir) = ((ob - oa) / olen, (ub - ua) / ulen);
        let along = (z(os.b) - z(os.a)) / olen;
        // At a vertex of the upper way the grade changes over the crossing.
        let (over_grade_back, over_grade) = if over.1 < 0.02 {
            (beyond(os.a, over.0, os.kind).map_or(along, |g| -g), along)
        } else if over.1 > 0.98 {
            (along, beyond(os.b, over.0, os.kind).unwrap_or(along))
        } else {
            (along, along)
        };
        let over_core = os.corridor_half_width();
        let under_core = us.corridor_half_width();
        let mut u = Underpass {
            at: c.at,
            over_dir,
            under_dir,
            over_z,
            under_z,
            over_grade,
            under_grade: (z(us.b) - z(us.a)) / ulen,
            over_grade_back,
            over_half_width: os.half_width() + if os.is_street() { crate::zoning::SIDEWALK * 0.5 } else { 0.5 },
            over_corridor_half_width: over_core,
            under_half_width: under_core,
            cut_half_width: under_core + UNDERPASS_MARGIN,
            cut_half_length: 0.0,
        };
        // The cut runs through the upper way's corridor and the slopes
        // either side of it, measured along the lower way.
        let rise = (over_z - land.height(c.at).min(under_z)).abs();
        u.cut_half_length = (over_core + embankment_falloff(rise)) / u.sin_angle() + UNDERPASS_MARGIN;
        out.push(u);
    }
    out
}

/// The ground as built: natural terrain, cut and filled to every road's
/// profile and levelled to a pad under every lot. The renderer draws the
/// terrain from it and sets everything that stands on the ground on it.
/// Derived (rebuilt with the roads), never saved.
#[derive(Clone, Default)]
pub struct Ground {
    pub(super) half: f32,
    pub(super) n: usize,
    pub(super) h: Vec<f32>,
    /// What holds each cell (a road, a cut, a pad), or free ground.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fix: Vec<Fix>,
    /// Lot pads, by lot.
    pub pads: std::collections::HashMap<LotId, f32>,
    /// [r5-hillside] Lots stepped down (or up) the hill onto a second pad
    /// behind the first (`PadStep`), by lot.
    pub steps: std::collections::HashMap<LotId, PadStep>,
    /// [r46-estates] The plots of housing estates and [r46-parks] the lots of
    /// parks on a hillside, each with the one ground it shares with the others
    /// ([`Grade`]).
    pub graded: std::collections::HashMap<LotId, std::sync::Arc<Grade>>,
    /// What these grounds were graded over ([`gardens_key`]).
    pub gardens: u64,
    /// Bridge decks: ends, half width (with the pavement), end heights.
    /// Underpass decks are among them, so what drives over one stays up.
    pub decks: Vec<(Vec2, Vec2, f32, f32, f32)>,
    /// Ways passing over others without a junction (the highway over a
    /// street, a street over the highway or another street).
    pub underpasses: Vec<Underpass>,
    /// How many of `decks` are water bridges; the rest are underpass decks
    /// carrying the highway over a street.
    pub bridge_decks: usize,
    /// Ways reaching past the raster or near its edge (the highway, the
    /// trunk line, roads out to elsewhere): ends, end heights and corridor
    /// half width. The ground beyond the raster is graded to them as inside
    /// it.
    pub(super) outer: Vec<(Vec2, Vec2, f32, f32, f32)>,
    /// `outer` by square of `OUTER_BUCKET` metres (over the edge ring's
    /// ground, [r24-edge]; `FAR_GROUND` within the first ring): the
    /// ways that may grade the ground in each.
    pub(super) outer_index: Vec<Vec<u32>>,
    /// [review] Lot edges held by a retaining wall: a corner lot levelled
    /// to its front street standing over a lower side street.
    pub retaining: Vec<Retaining>,
    /// The lots behind those walls: their outline, pad and bounds. Inside
    /// one the ground is its pad exactly, up to the wall's top (the raster
    /// alone ramped down to the side street across a cell).
    pub(super) terraces: Vec<Terrace>,
    /// `terraces` by square of `TERRACE_BUCKET` metres.
    pub(super) terrace_index: crate::hash::FastMap<(i32, i32), Vec<u32>>,
    /// [r33-edit] What the grading worked from and came to, for the next
    /// rebuild to regrade only the cells whose inputs changed (shared by
    /// the copies of the world: never changed in place).
    pub(super) grade: Option<std::sync::Arc<GradeState>>,
}

/// [r33-edit] (refactor Step 6.3) The grading of a [`Ground`]: the natural
/// heights, a hash of each cell's inputs (what holds it, at what height,
/// the cones seeded beside the road cores, the caps) and the cones' bounds
/// as graded. `Ground::build_from` compares the inputs of a rebuild with
/// these and grades again only the cells whose inputs changed and those
/// whose bounds came from them (`regrade_bounds`).
#[derive(Default)]
pub(super) struct GradeState {
    landscape: u64,
    half: u32,
    n: usize,
    natural: std::sync::Arc<Vec<f32>>,
    seeds: Vec<u32>,
    lo: Vec<f32>,
    hi: Vec<f32>,
    outer: Vec<(Vec2, Vec2, f32, f32, f32)>,
    /// [r38-edit] How far behind the land the bounds are true
    /// (`regrade_reach`; infinite when graded whole).
    reach: f32,
}

/// [r33-edit] How far under the natural ground a cone's bound (`lo`; over
/// it for `hi`) may lie and still be followed when regrading, at the least
/// (`regrade_reach`): past `TOE_ROUNDING` it no longer moves the settled
/// ground (`settle`), and a bound only falls further behind the land from
/// cell to cell (`side_rise` is always more than the land's own rise), so
/// one this far off is as good as none.
const REGRADE_REACH: f32 = 6.0;

/// [r38-edit] The reach this ground needs. Where two deep works meet, the
/// shallower one's bound lies as far behind the land as the deeper one
/// goes, and still counts (the ground runs between the two: `settle` with
/// `lo > hi`). So: further than anything is cut under the land or banked
/// over it, in whole steps of `REGRADE_REACH`.
fn regrade_reach(natural: &[f32], fix: &[Fix], set: &[f32], lo: &[f32], hi: &[f32], cap: &[(f32, f32)]) -> f32 {
    let mut deep = 0.0f32;
    for k in 0..natural.len() {
        let z = natural[k];
        match fix[k] {
            Fix::Road | Fix::Pad => deep = deep.max((z - set[k]).abs()),
            Fix::Cut | Fix::Wall | Fix::Quay => {}
            // (A bound that is not there is infinitely far on its own
            // side, and one past the land that way asks for nothing.)
            Fix::Free => deep = deep.max(z - hi[k]).max(z - cap[k].1).max(lo[k] - z).max(cap[k].0 - z),
        }
    }
    REGRADE_REACH * ((deep / REGRADE_REACH).floor() + 1.0)
}

/// [r33-edit] A cell's grading inputs, hashed.
fn seed_hash(fix: Fix, set: f32, lo: f32, hi: f32, cap: (f32, f32)) -> u32 {
    let mut h: u64 = crate::hash::FNV_OFFSET;
    for v in [fix as u32, set.to_bits(), lo.to_bits(), hi.to_bits(), cap.0.to_bits(), cap.1.to_bits()] {
        h ^= v as u64;
        h = h.wrapping_mul(crate::hash::FNV_PRIME);
    }
    (h ^ (h >> 32)) as u32
}

/// [r33-edit] Regrade the cones' bounds `vals` (as graded before; `lo`, or
/// `hi` negated with `sign` -1) where the inputs changed: the cells of
/// `dirty`, and every cell whose bound came from one of them (followed back
/// along the steps where it was tight), are set to their new seeds and the
/// bounds spread again from them and from the cells round them as they
/// were; a bound tightened past them spreads on. The same bounds as
/// [`grade_bounds`] over the whole raster, but for bounds further than
/// `reach` (`regrade_reach`) behind the land (which settle to the land either way)
/// and its tolerance of 0.1 mm a step. Every cell whose bound may have
/// changed is marked in `out`.
#[allow(clippy::too_many_arguments)]
fn regrade_bounds(n: usize, natural: &[f32], sign: f32, fix: &[Fix], seed: impl Fn(usize) -> f32, reach: f32, vals: &mut [f32], dirty: &[u32], out: &mut [bool]) {
    let step = GROUND_CELL / EMBANKMENT_SLOPE;
    let diag = step * std::f32::consts::SQRT_2;
    const NB: [(isize, isize, bool); 8] = [(-1, -1, true), (0, -1, false), (1, -1, true), (-1, 0, false), (1, 0, false), (-1, 1, true), (0, 1, false), (1, 1, true)];
    let near = |k: usize| {
        let (i, j) = ((k % n) as isize, (k / n) as isize);
        NB.iter().filter_map(move |&(di, dj, d)| {
            let (ii, jj) = (i + di, j + dj);
            (ii >= 0 && jj >= 0 && ii < n as isize && jj < n as isize).then(|| (jj as usize * n + ii as usize, if d { diag } else { step }))
        })
    };
    let relevant = |k: usize, v: f32| v >= sign * natural[k] - reach;
    // The cells to regrade: the changed ones, and those whose bound was
    // tight on a step from one of them.
    let mut redo = vec![false; n * n];
    let mut list: Vec<usize> = dirty.iter().map(|&k| k as usize).collect();
    for &k in &list {
        redo[k] = true;
    }
    let mut at = 0;
    while at < list.len() {
        let c = list[at];
        at += 1;
        if !relevant(c, vals[c]) {
            continue;
        }
        for (k, s) in near(c) {
            if redo[k] || fix[k] != Fix::Free || !relevant(k, vals[k]) {
                continue;
            }
            if vals[c] - side_rise(s, natural[k], natural[c]) >= vals[k] - 2e-4 {
                redo[k] = true;
                list.push(k);
            }
        }
    }
    // Spread again, highest bound first, from the new seeds of those cells
    // and the bounds round them as they were.
    #[derive(PartialEq)]
    struct Item(f32, u32);
    impl Eq for Item {}
    impl PartialOrd for Item {
        fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(o))
        }
    }
    impl Ord for Item {
        fn cmp(&self, o: &Self) -> std::cmp::Ordering {
            self.0.total_cmp(&o.0).then(o.1.cmp(&self.1))
        }
    }
    let mut heap: std::collections::BinaryHeap<Item> = std::collections::BinaryHeap::new();
    for &k in &list {
        vals[k] = seed(k);
        out[k] = true;
    }
    for &k in &list {
        if vals[k].is_finite() && relevant(k, vals[k]) {
            heap.push(Item(vals[k], k as u32));
        }
        for (m, _) in near(k) {
            if !redo[m] && vals[m].is_finite() && relevant(m, vals[m]) {
                heap.push(Item(vals[m], m as u32));
            }
        }
    }
    while let Some(Item(v, k)) = heap.pop() {
        let k = k as usize;
        if v != vals[k] {
            continue;
        }
        for (m, s) in near(k) {
            if fix[m] != Fix::Free {
                continue;
            }
            let c = v - side_rise(s, natural[m], natural[k]);
            if !relevant(m, c) {
                continue;
            }
            let better = if redo[m] { c > vals[m] } else { c > vals[m] + 1e-4 };
            if better {
                vals[m] = c;
                out[m] = true;
                heap.push(Item(c, m as u32));
            }
        }
    }
}

/// [review] A lot pad standing at least this far over a street it does not
/// front gets a retaining wall along that edge.
pub const RETAIN_MIN: f32 = 0.4;

pub(super) const TERRACE_BUCKET: f32 = 32.0;

/// [review] One edge of a lot held by a retaining wall, from `a` to `b`
/// along the lot's outline: the wall's foot is the side street's height at
/// each end (`foot_a`, `foot_b`), its top the lot's pad.
#[derive(Clone, Debug, PartialEq)]
pub struct Retaining {
    pub lot: LotId,
    pub a: Vec2,
    pub b: Vec2,
    pub foot_a: f32,
    pub foot_b: f32,
    pub top: f32,
    /// Unit vector from the edge into the lot.
    pub inward: Vec2,
    /// [r4-hillside] A wall holding the hillside back above the lot (the
    /// lot cut into the slope): `foot_a`/`foot_b` are then the hill's
    /// height behind it at each end, above the pad (`top`), and the face
    /// looks into the lot. Otherwise the lot stands over the ground beyond
    /// (a podium over the drop) and the face looks out.
    pub holds_back: bool,
}

/// [r4-hillside] A lot whose pad stands this far off its natural ground
/// somewhere, on a hillside steeper than `BENCH_CROSS_SLOPE`, is a walled
/// terrace: its ground is held at the pad within its outline and the land
/// round it left alone, with a wall wherever the two part
/// (`Ground::find_terrace_walls`). Graded with 1-in-2.5 slopes, a terrace
/// on a steep hillside buried the lots below it and cut into those above.
pub const TERRACE_WALL_FROM: f32 = 1.5;

/// [r4-hillside] Is `lot`, levelled to `pad`, a walled terrace
/// (`TERRACE_WALL_FROM`)?
pub fn walled_terrace(land: &Landscape, lot: &Lot, pad: f32) -> bool {
    // [r19-nature] A nature park lies on the hillside as it is.
    if land.is_flat() || lot.polygon.len() < 3 || lot.shore.nature {
        return false;
    }
    let n = lot.polygon.len();
    let mut pts: Vec<Vec2> = Vec::with_capacity(n * 2 + 1);
    for k in 0..n {
        pts.push(lot.polygon[k]);
        pts.push(lot.polygon[k].lerp(lot.polygon[(k + 1) % n], 0.5));
    }
    pts.push(lot.center);
    let off = pts.iter().map(|p| (land.height(*p).max(BANK_HEIGHT) - pad).abs()).fold(0.0f32, f32::max);
    off >= TERRACE_DEEP || (off >= TERRACE_WALL_FROM && land.slope_over(&pts) >= BENCH_CROSS_SLOPE)
}

/// [r14-cliffs] A lot whose pad stands this far off its natural ground
/// anywhere is a walled terrace whatever the slope. Graded with 1-in-2.5
/// banks, a lot cut 17 m into a gentle hillside (its street at the foot of
/// it) spread its bank 40 m over the lots behind, and one standing as high
/// over a hollow buried the lots below.
pub const TERRACE_DEEP: f32 = 6.0;

#[derive(Clone, Debug)]
pub(super) struct Terrace {
    pub(super) polygon: Vec<Vec2>,
    pub(super) pad: f32,
    pub(super) lo: Vec2,
    pub(super) hi: Vec2,
    /// Indices into `Ground::retaining` of this lot's walls.
    pub(super) walls: Vec<u32>,
    /// [r5-hillside] Its step onto a second pad, if any.
    pub(super) step: Option<PadStep>,
    pub(super) lot: LotId,
    /// Walled all around ([`walled_terrace`]), the hill beside it left as it
    /// is: not only toward a side street below.
    pub(super) in_hill: bool,
}

impl Terrace {
    /// Its floor at `p`.
    fn floor(&self, p: Vec2) -> f32 {
        self.step.map_or(self.pad, |st| st.pad_at(p, self.pad))
    }
}

/// How far around a lot's outline its cells are held at its pad, meters.
const HELD_AROUND: f32 = 2.0;

/// [r5-hillside] A terraced lot too deep for its slope stands on two pads:
/// the front one (`Ground::pads`) near its street's height, so its door is
/// at street level, and behind a step across the lot (from `a` to `b`, on
/// its outline) a back one stepped down or up the hill (Hong Kong's
/// Mid-Levels: the street door at the top, floors stepping down behind).
/// The step is a retaining wall (`Ground::find_terrace_walls`); a
/// building over a back pad below its front one is drawn with storeys
/// down to it (`nd_procgen::hill_plinth`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadStep {
    pub a: Vec2,
    pub b: Vec2,
    /// Unit vector from the step into the back part.
    pub back_dir: Vec2,
    /// The back part's pad.
    pub back: f32,
}

impl PadStep {
    /// Is `p` behind the step?
    pub fn in_back(&self, p: Vec2) -> bool {
        (p - self.a).dot(self.back_dir) > 0.0
    }

    /// The pad at `p`: `back` behind the step, else `front`.
    pub fn pad_at(&self, p: Vec2, front: f32) -> f32 {
        if self.in_back(p) {
            self.back
        } else {
            front
        }
    }
}

/// [r5-hillside] A lot rising or falling this much from front to back on
/// a terraced hillside steps onto a second pad (`PadStep`).
pub const STEP_RELIEF: f32 = 10.0;
/// [r5-hillside] Least depth of each part of a stepped lot.
pub const STEP_MIN_DEPTH: f32 = 8.0;
/// [r5-hillside] Least height of a step worth building.
pub const STEP_MIN: f32 = 2.5;

/// [r5-hillside] The edges of `poly` (closed), cut where `step` crosses
/// them so each piece lies on one side of it.
pub fn lot_edges(poly: &[Vec2], step: Option<&PadStep>) -> Vec<(Vec2, Vec2)> {
    let m = poly.len();
    let mut out = Vec::with_capacity(m + 2);
    for k in 0..m {
        let (a, b) = (poly[k], poly[(k + 1) % m]);
        if let Some(st) = step {
            let (da, db) = ((a - st.a).dot(st.back_dir), (b - st.a).dot(st.back_dir));
            if (da > 0.0) != (db > 0.0) && (da - db).abs() > 1e-4 {
                let x = a.lerp(b, da / (da - db));
                out.push((a, x));
                out.push((x, b));
                continue;
            }
        }
        out.push((a, b));
    }
    out
}

/// [r5-hillside] Lowest and highest natural ground (`BANK_HEIGHT` at
/// least) over `pts`.
fn ground_range(land: &Landscape, pts: impl Iterator<Item = Vec2>) -> (f32, f32) {
    pts.map(|p| land.height(p).max(BANK_HEIGHT)).fold((f32::MAX, f32::MIN), |(lo, hi), h| (lo.min(h), hi.max(h)))
}

/// [r5-hillside] A pad as near `want` as stands within a wall's height
/// (`BENCH_WALL_MAX`) of ground from `lo` to `hi` (halfway between, past
/// twice that).
fn pad_within(want: f32, lo: f32, hi: f32) -> f32 {
    let (least, most) = (hi - BENCH_WALL_MAX, lo + BENCH_WALL_MAX);
    if least > most {
        0.5 * (lo + hi)
    } else {
        want.clamp(least, most)
    }
}

/// [r5-hillside] Where a terraced lot steps (`PadStep`): across it halfway
/// back from its front, if it is deep enough and climbs `STEP_RELIEF` or
/// more. The front part's pad is as near the street's height (`street`) as
/// its own ground allows, the back's as near the front's.
fn lot_step(land: &Landscape, lot: &Lot, street: f32) -> Option<(f32, PadStep)> {
    let n = lot.polygon.len();
    let back_dir = (-lot.front_dir).normalize_or_zero();
    if n < 3 || back_dir == Vec2::ZERO {
        return None;
    }
    let front = (lot.front_edge[0] + lot.front_edge[1]) * 0.5;
    let (d0, d1) = lot.polygon.iter().map(|p| (*p - front).dot(back_dir)).fold((f32::MAX, f32::MIN), |(a, b), d| (a.min(d), b.max(d)));
    if d1 - d0 < STEP_MIN_DEPTH * 2.0 {
        return None;
    }
    // Samples round the outline (five to an edge) and across the middle.
    let mut pts: Vec<Vec2> = Vec::with_capacity(n * 5 + 8);
    for k in 0..n {
        for f in [0.0, 0.25, 0.5, 0.75] {
            pts.push(lot.polygon[k].lerp(lot.polygon[(k + 1) % n], f));
        }
    }
    let (lo, hi) = ground_range(land, pts.iter().copied().chain(std::iter::once(lot.center)));
    if hi - lo < STEP_RELIEF {
        return None;
    }
    // The step line, clipped to the outline.
    let at = front + back_dir * (0.5 * (d0 + d1));
    let across = Vec2::new(-back_dir.y, back_dir.x);
    let mut ts: Vec<f32> = Vec::new();
    for k in 0..n {
        let (a, b) = (lot.polygon[k], lot.polygon[(k + 1) % n]);
        let (da, db) = ((a - at).dot(back_dir), (b - at).dot(back_dir));
        if (da > 0.0) != (db > 0.0) && (da - db).abs() > 1e-4 {
            ts.push((a.lerp(b, da / (da - db)) - at).dot(across));
        }
    }
    let (t0, t1) = ts.iter().fold((f32::MAX, f32::MIN), |(a, b), &t| (a.min(t), b.max(t)));
    if ts.len() < 2 || t1 - t0 < 4.0 {
        return None;
    }
    let (a, b) = (at + across * t0, at + across * t1);
    let line = [a, a.lerp(b, 0.25), a.lerp(b, 0.5), a.lerp(b, 0.75), b];
    let side = |back: bool| pts.iter().copied().filter(move |p| ((*p - at).dot(back_dir) > 0.0) == back).chain(line);
    let (flo, fhi) = ground_range(land, side(false));
    let (blo, bhi) = ground_range(land, side(true));
    let front_pad = pad_within(street, flo, fhi);
    let back = pad_within(front_pad, blo, bhi).clamp(front_pad - BENCH_WALL_MAX, front_pad + BENCH_WALL_MAX);
    if (back - front_pad).abs() < STEP_MIN {
        return None;
    }
    Some((front_pad, PadStep { a, b, back_dir, back }))
}


/// What holds a cell of the built-ground raster.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Fix {
    /// Graded between what holds the cells around it.
    #[default]
    Free,
    /// A road's corridor, at the road's height.
    Road,
    /// An underpass cut, at the lower way's height. Its sides are walls, so
    /// it does not grade the ground beside it.
    Cut,
    /// A sunken road between retaining walls: likewise.
    Wall,
    /// A lot, at its pad.
    Pad,
    /// [r15-water] Free ground on the water held down under it where the
    /// works beside it would have filled it (`keep_water_open`): the bank
    /// meets it in a step, a quay wall's face.
    Quay,
}

/// [r15-water] Deepest the built ground may stand at a point the sim calls
/// water (under the sheet at [`WATER_LEVEL`]).
pub const WATER_BED_MAX: f32 = WATER_LEVEL - 0.6;

/// [r15-water] Probes only: off, the ground is built as before r15-water
/// (`examples/water_probe` compares a day's run both ways).
#[doc(hidden)]
pub static KEEP_WATER_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// [r15-water] Free ground on the water stays under it. The side slopes of
/// the ways and pads beside a river (a town raised to its bridges' 7 m
/// decks, the fill round a quay street) spread over the free cells of the
/// river bed too, and filled a 14 m stream to 4-7 m along a kilometre of
/// Harvey's city: the sim still called it water (`is_water`) while the
/// ground was drawn over the water sheet, a brown strip of bed colour.
/// Every free cell the sim calls water is held to its natural bed, at most
/// [`WATER_BED_MAX`]; the built bank beside it meets the water in a step
/// (drawn as a quay wall, `nd_procgen::terrain::water_edges`). Held cells
/// (a lot's pad, a road's core, a causeway) keep their height.
pub(super) fn keep_water_open(land: &Landscape, n: usize, half: f32, fix: &mut [Fix], natural: &[f32], h: &mut [f32]) {
    if !KEEP_WATER_OPEN.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    for k in 0..n * n {
        keep_water_open_at(land, n, half, k, fix, natural, h);
    }
}

/// [r33-edit] [`keep_water_open`] for one cell.
fn keep_water_open_at(land: &Landscape, n: usize, half: f32, k: usize, fix: &mut [Fix], natural: &[f32], h: &mut [f32]) {
    if fix[k] != Fix::Free {
        return;
    }
    let p = Vec2::new(-half + (k % n) as f32 * GROUND_CELL, -half + (k / n) as f32 * GROUND_CELL);
    let d = land.water_distance(p);
    if d < 0.0 || (d < 8.0 && land.is_water(p)) {
        let bed = h[k].min(natural[k]).min(WATER_BED_MAX);
        if bed < h[k] - 0.05 {
            fix[k] = Fix::Quay;
        }
        h[k] = bed;
    }
}

/// Ways within this many metres of the raster's edge also grade the
/// ground beyond it.
pub(super) const OUTER_NEAR: f32 = 250.0;

/// How far from a way's corridor its side slopes are followed beyond the
/// raster (at 1 in `EMBANKMENT_SLOPE` that makes up 120 m).
pub(super) const OUTER_REACH: f32 = 300.0;

/// Width of the band along the raster's edge that eases into the ground
/// beyond it.
pub(super) const OUTER_BLEND: f32 = 48.0;

/// The toe and the top of every side slope are rounded over this many
/// metres of height.
pub(super) const TOE_ROUNDING: f32 = 1.5;

/// Side of the squares `Ground::outer_index` sorts the outer ways into.
pub(super) const OUTER_BUCKET: f32 = 128.0;

/// [r24-edge] Squares on a side of the outer index over the square of half
/// side `half` (the edge ring's ground: `FAR_GROUND` within the first ring).
pub(super) fn outer_buckets(half: f32) -> usize {
    (2.0 * half / OUTER_BUCKET) as usize + 1
}

pub(super) fn outer_bucket(p: Vec2, half: f32) -> Option<usize> {
    let n = outer_buckets(half);
    let i = ((p.x + half) / OUTER_BUCKET).floor();
    let j = ((p.y + half) / OUTER_BUCKET).floor();
    let range = 0.0..n as f32;
    (range.contains(&i) && range.contains(&j)).then(|| j as usize * n + i as usize)
}

/// Every outer way, filed under each square its slopes may reach, over
/// the square of half side `half`.
pub(super) fn index_outer(outer: &[(Vec2, Vec2, f32, f32, f32)], half: f32) -> Vec<Vec<u32>> {
    let far_ground = half;
    let n = outer_buckets(half);
    let mut index = vec![Vec::new(); n * n];
    let cell = |v: f32| (((v + far_ground) / OUTER_BUCKET).floor().max(0.0) as usize).min(n - 1);
    for (id, &(a, b, _, _, core)) in outer.iter().enumerate() {
        let reach = core + 40.0 + OUTER_REACH;
        let (lo, hi) = (a.min(b) - Vec2::splat(reach), a.max(b) + Vec2::splat(reach));
        for j in cell(lo.y)..=cell(hi.y) {
            for i in cell(lo.x)..=cell(hi.x) {
                // Only squares the corridor and its slopes come near.
                let c = Vec2::new(-far_ground + (i as f32 + 0.5) * OUTER_BUCKET, -far_ground + (j as f32 + 0.5) * OUTER_BUCKET);
                if project_on_segment(c, a, b).1.distance(c) <= reach + OUTER_BUCKET * std::f32::consts::FRAC_1_SQRT_2 {
                    index[j * n + i].push(id as u32);
                }
            }
        }
    }
    index
}

/// Polynomial smooth maximum: `max(a, b)` with the corner rounded over `k`.
pub(super) fn smooth_max(a: f32, b: f32, k: f32) -> f32 {
    let h = ((k - (a - b).abs()) / k).max(0.0);
    a.max(b) + h * h * k * 0.25
}

pub(super) fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    -smooth_max(-a, -b, k)
}

/// The free ground at a point: the natural height, filled up to `lo` (the
/// embankments around it) and cut down to `hi` (the cuttings), the toe of
/// each slope rounded into the terrain. Where two works ask for more than
/// their side slopes allow (`lo > hi`), the ground runs evenly between them.
pub(super) fn settle(natural: f32, lo: f32, hi: f32) -> f32 {
    if lo > hi {
        return 0.5 * (lo + hi);
    }
    let up = if lo.is_finite() { smooth_max(natural, lo, TOE_ROUNDING) } else { natural };
    let z = if hi.is_finite() { smooth_min(up, hi, TOE_ROUNDING) } else { up };
    z.clamp(lo, hi)
}

/// [r4-hillside] A side slope gentler than this (rise over run) is only a
/// cutting's or embankment's own; on land falling faster the side slope
/// is the land's own plus `STEEP_SIDE_MARGIN`, up to `ROCK_CUT_SLOPE`.
pub const STEEP_SIDE_MARGIN: f32 = 0.15;
/// [r4-hillside] Steepest side slope dressed as a slope (1 in 1.5): on
/// land steeper still the side follows the land a little steeper than it.
pub const ROCK_CUT_SLOPE: f32 = 0.66;

/// [r4-hillside] The rise of a side slope over one step of the raster
/// whose run gives `step` at the standard 1 in `EMBANKMENT_SLOPE`, between
/// cells whose natural heights are `a` and `b`: at least the standard; on
/// land climbing faster than that, steeper than the land by
/// `STEEP_SIDE_MARGIN` (to `ROCK_CUT_SLOPE`, or a hair over the land past
/// it). A 1-in-2.5 cone off a way on a hillside steeper than 1 in 2.5
/// never met the land again: it regraded the whole mountainside round a
/// path (Harvey's flag, claude_flags line 135).
pub(super) fn side_rise(step: f32, a: f32, b: f32) -> f32 {
    let run = step * EMBANKMENT_SLOPE;
    let land = (a - b).abs() / run;
    let side = if land + STEEP_SIDE_MARGIN <= ROCK_CUT_SLOPE { land + STEEP_SIDE_MARGIN } else { ROCK_CUT_SLOPE.max(land + 0.02) };
    step.max(side * run)
}

/// [`graded_heights`]: grade the free cells of an `n`×`n` raster to the cells that are held
/// (`fix`, at `set`). Each held road or pad cell is the apex of two cones
/// of side slope 1 in `EMBANKMENT_SLOPE`: one below it (`lo`, the least the
/// ground around may be: an embankment) and one above it (`hi`, the most:
/// a cutting). `lo` and `hi` come in seeded with the exact cones beside
/// the road cores. The cones spread over free ground only, so a road or a
/// pad between two works shields one from the other. The natural ground is
/// clamped between them (`settle`) and the result smoothed once: side
/// slopes are even and never steeper than the limit, they blend into the
/// terrain, and where two works meet the ground runs from one to the other
/// instead of whichever is nearer winning cell by cell.
///
/// [r4-hillside] `cap` bounds some free cells outright, after the cones have
/// spread: (least, most) of the rock face and bank past a wall's cap
/// (`BENCH_WALL_MAX`). They do not spread themselves: spread at the side
/// slopes, a rock face cut back above a wall fanned out over the hill.
///
/// [r33-edit] The cones are spread by [`grade_bounds`] (or, after an edit,
/// regraded where the inputs changed: `regrade_bounds`); this is the ground
/// from their bounds (`lo`, `hi`): settled, then smoothed once.
pub(super) fn graded_heights(n: usize, natural: &[f32], fix: &[Fix], set: &[f32], lo: &[f32], hi: &[f32], cap: &[(f32, f32)]) -> Vec<f32> {
    let raw: Vec<f32> = (0..n * n).map(|k| raw_height(k, natural, fix, set, lo, hi, cap)).collect();
    // One pass of smoothing over the free ground takes the crease off the
    // top and the foot of every slope. A cut's walls stay sharp.
    (0..n * n).map(|k| smoothed_height(n, k, fix, |m| raw[m])).collect()
}

/// [r33-edit] One cell of the ground before smoothing: a held cell at its
/// height, a free one settled between its bounds.
fn raw_height(k: usize, natural: &[f32], fix: &[Fix], set: &[f32], lo: &[f32], hi: &[f32], cap: &[(f32, f32)]) -> f32 {
    if fix[k] != Fix::Free {
        return set[k];
    }
    let (cl, ch) = cap.get(k).copied().unwrap_or((f32::NEG_INFINITY, f32::INFINITY));
    settle(natural[k], lo[k].max(cl), hi[k].min(ch))
}

/// [r33-edit] One cell of the ground after the smoothing pass (`raw`: the
/// cells before it).
fn smoothed_height(n: usize, k: usize, fix: &[Fix], raw: impl Fn(usize) -> f32) -> f32 {
    if fix[k] != Fix::Free {
        return raw(k);
    }
    let (i, j) = (k % n, k / n);
    let (mut sum, mut wsum) = (0.0, 0.0);
    for dj in -1isize..=1 {
        for di in -1isize..=1 {
            let (ii, jj) = (i as isize + di, j as isize + dj);
            if ii < 0 || jj < 0 || ii >= n as isize || jj >= n as isize {
                continue;
            }
            let m = jj as usize * n + ii as usize;
            if matches!(fix[m], Fix::Cut | Fix::Wall) {
                continue;
            }
            let w = if di == 0 && dj == 0 { 4.0 } else if di == 0 || dj == 0 { 2.0 } else { 1.0 };
            sum += raw(m) * w;
            wsum += w;
        }
    }
    sum / wsum
}

/// [r25-site2] The cones' bounds of [`graded_heights`]: (`lo`, `hi`).
pub(super) fn grade_bounds(n: usize, natural: &[f32], fix: &[Fix], set: &[f32], mut lo: Vec<f32>, mut hi: Vec<f32>) -> (Vec<f32>, Vec<f32>) {
    let step = GROUND_CELL / EMBANKMENT_SLOPE;
    let diag = step * std::f32::consts::SQRT_2;
    for k in 0..n * n {
        match fix[k] {
            Fix::Road | Fix::Pad => {
                lo[k] = set[k];
                hi[k] = set[k];
            }
            // A cut neither grades the ground beside it nor is graded.
            Fix::Cut | Fix::Wall | Fix::Quay => {
                lo[k] = f32::NEG_INFINITY;
                hi[k] = f32::INFINITY;
            }
            Fix::Free => {}
        }
    }
    // Chamfer sweeps, forward and back, repeated until nothing changes: the
    // cones reach every free cell along the shortest free path.
    let behind: [(isize, isize, f32); 4] = [(-1, -1, diag), (0, -1, step), (1, -1, diag), (-1, 0, step)];
    // [r25-site2] A row is swept again only when it, or the row its cells
    // look back to in this direction, was written since it was last swept
    // this way: a cell whose inputs are as they were cannot change (its new
    // bounds are the old ones or tighter by less than the tolerance), so
    // the result is exactly the full sweeps'. Most of a big raster settles
    // in the first sweeps; regrading the ground of 15.6 km of land took
    // 10 s, nearly all of it sweeping rows that no longer changed.
    let mut clock: u64 = 1;
    let mut written = vec![0u64; n];
    let mut swept = [vec![0u64; n], vec![0u64; n]];
    for _ in 0..24 {
        let mut changed = false;
        for pass in 0..2 {
            for idx in 0..n * n {
                let k = if pass == 0 { idx } else { n * n - 1 - idx };
                let j = k / n;
                // The first cell of a row in this sweep: sweep it or skip it.
                if k % n == if pass == 0 { 0 } else { n - 1 } {
                    let back = if pass == 0 { j.checked_sub(1) } else { (j + 1 < n).then_some(j + 1) };
                    let due = swept[pass][j] == 0 || written[j] > swept[pass][j] || back.is_some_and(|b| written[b] > swept[pass][j]);
                    clock += 1;
                    if !due {
                        // Its cells are passed over (checked below).
                        continue;
                    }
                    swept[pass][j] = clock;
                } else if swept[pass][j] != clock {
                    continue;
                }
                if fix[k] != Fix::Free {
                    continue;
                }
                let (i, j) = ((k % n) as isize, (k / n) as isize);
                let (mut l, mut h) = (lo[k], hi[k]);
                for &(di, dj, s) in &behind {
                    let (di, dj) = if pass == 0 { (di, dj) } else { (-di, -dj) };
                    let (ii, jj) = (i + di, j + dj);
                    if ii < 0 || jj < 0 || ii >= n as isize || jj >= n as isize {
                        continue;
                    }
                    let m = jj as usize * n + ii as usize;
                    let s = side_rise(s, natural[k], natural[m]);
                    l = l.max(lo[m] - s);
                    h = h.min(hi[m] + s);
                }
                if l > lo[k] + 1e-4 || h < hi[k] - 1e-4 {
                    lo[k] = l;
                    hi[k] = h;
                    changed = true;
                    written[k / n] = clock;
                }
            }
        }
        if !changed {
            break;
        }
    }
    (lo, hi)
}

impl std::fmt::Debug for Ground {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ground({}x{})", self.n, self.n)
    }
}

/// Threads the ways' and the lots' cells are found on.
const CELL_THREADS: usize = 6;

/// [r38-edit] The raster cells one way reaches: (cell, distance from its
/// centerline, its height there).
struct WayCells {
    core: f32,
    walled: bool,
    bench: bool,
    cells: Vec<(usize, f32, f32)>,
}

impl Ground {
    /// Build over the square of half-side `half`.
    pub fn build(land: &Landscape, roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], lots: &SlotMap<LotId, Lot>, half: f32) -> Ground {
        Self::build_with(land, roads, node_z, inner, lots, half, &[], &Default::default())
    }

    /// [`Ground::build`] with `last` lots levelled after all the others
    /// ([stable-parcels] the ground under the player's buildings): where
    /// two lots' margins meet, theirs holds, so a neighbour's pad never
    /// buries a plant.
    /// `pad_at` sets some lots' pads outright ([F16] a dock's yard stands
    /// at the waterside, not at the height of the street it is reached by).
    #[allow(clippy::too_many_arguments)]
    pub fn build_with(land: &Landscape, roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], lots: &SlotMap<LotId, Lot>, half: f32, last: &[LotId], pad_at: &std::collections::HashMap<LotId, f32>) -> Ground {
        Self::build_from(None, 0, land, roads, node_z, inner, lots, half, last, pad_at, &[])
    }

    /// [r33-edit] (refactor Step 6.3) [`Ground::build_with`], regrading
    /// only what changed since `prev` (the ground as built before, on the
    /// landscape of version `land_version`): the cells whose inputs differ
    /// and those graded from them (`regrade_bounds`); every other cell
    /// keeps its height. The whole raster is graded when there is no
    /// `prev`, or it was graded on another landscape or raster, or the
    /// ways out past the raster changed.
    ///
    /// [r46-estates] `gardens`: lots graded as one piece of ground.
    #[allow(clippy::too_many_arguments)]
    pub fn build_from(prev: Option<&Ground>, land_version: u64, land: &Landscape, roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], lots: &SlotMap<LotId, Lot>, half: f32, last: &[LotId], pad_at: &std::collections::HashMap<LotId, f32>, gardens: &[Garden]) -> Ground {
        #[cfg(feature = "profile")]
        let _g_pads = crate::prof::Guard::new("gb.pads");
        let mut pads = std::collections::HashMap::new();
        let mut steps = std::collections::HashMap::new();
        for (id, lot) in lots.iter() {
            let (pad, step) = match pad_at.get(&id) {
                // [r14-cliffs] A pad held through the works (`PAD_HOLD`)
                // keeps its step too: dropped, every stepped lot lost its
                // back pad on the second ground rebuild (one runs on every
                // load) and its back half stood at the front pad, up to
                // 25 m over the hillside on a 12 m wall.
                Some(&z) => {
                    let (now, step) = lot_pads(roads, node_z, inner, lot, land);
                    (z, step.filter(|_| (now - z).abs() <= 1.0))
                }
                None => lot_pads(roads, node_z, inner, lot, land),
            };
            pads.insert(id, pad);
            if let Some(st) = step {
                steps.insert(id, st);
            }
        }
        let mut floors = Ground { pads, steps, ..Default::default() };
        if !land.is_flat() {
            floors.grade_gardens(gardens, prev, (land, land_version), roads, node_z, inner, lots);
        }
        let Ground { pads, steps, graded, gardens, .. } = floors;
        #[cfg(feature = "profile")]
        let _g_decks = crate::prof::Guard::new("gb.decks");
        let mut decks: Vec<(Vec2, Vec2, f32, f32, f32)> = roads
            .alive_segments()
            .filter(|(_, s)| s.bridge)
            .flat_map(|(id, s)| {
                let (a, b) = roads.segment_points(id);
                let hw = s.half_width() + if s.is_street() { crate::zoning::SIDEWALK } else { 0.5 };
                let z = |n: crate::roads::NodeId| node_z.get(n.0 as usize).copied().unwrap_or(0.0);
                // [r42-bridges] A crested deck in the straight runs between
                // its height samples.
                let samples = inner.get(id.0 as usize).map_or(&[][..], |v| &v[..]);
                let mut from = (0.0, z(s.a));
                samples
                    .iter()
                    .copied()
                    .chain([(1.0, z(s.b))])
                    .map(|to| {
                        let run = (a.lerp(b, from.0), a.lerp(b, to.0), hw, from.1, to.1);
                        from = to;
                        run
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        let outer: Vec<(Vec2, Vec2, f32, f32, f32)> = roads
            .alive_segments()
            .filter(|(_, s)| !s.bridge && !s.tunnel)
            .filter_map(|(id, s)| {
                let (a, b) = roads.segment_points(id);
                (chebyshev(a).max(chebyshev(b)) > half - OUTER_NEAR).then(|| {
                    (a, b, node_z.get(s.a.0 as usize).copied().unwrap_or(0.0), node_z.get(s.b.0 as usize).copied().unwrap_or(0.0), s.corridor_half_width())
                })
            })
            .collect();
        let underpasses = find_underpasses(land, roads, node_z);
        let bridge_decks = decks.len();
        for u in &underpasses {
            // The upper way's deck spans the cut and a cell beyond it, in
            // two halves meeting over the crossing (it may be a crest).
            let reach = (u.cut_half_width + GROUND_CELL) / u.sin_angle();
            let (a, b) = (u.at - u.over_dir * reach, u.at + u.over_dir * reach);
            // As wide as its corridor, so its lamps and rails stay up too.
            let hw = u.over_corridor_half_width + 0.5;
            decks.push((a, u.at, hw, u.over_z_at(-reach), u.over_z));
            decks.push((u.at, b, hw, u.over_z, u.over_z_at(reach)));
        }
        if land.is_flat() {
            // No raster: the flat map's ground is level, and a way below
            // it runs out of sight.
            return Ground { half, n: 0, h: Vec::new(), fix: Vec::new(), pads, steps, graded, gardens, decks, underpasses, bridge_decks, outer: Vec::new(), outer_index: Vec::new(), retaining: Vec::new(), terraces: Vec::new(), terrace_index: Default::default(), grade: None };
        }
        let n = (half * 2.0 / GROUND_CELL) as usize + 1;
        let at = |i: usize, j: usize| Vec2::new(-half + i as f32 * GROUND_CELL, -half + j as f32 * GROUND_CELL);
        // [r33-edit] The grading before, if it was on this very raster.
        let before = prev.and_then(|g| g.grade.as_deref()).filter(|st| prev.is_some_and(|g| g.h.len() == n * n && g.fix.len() == n * n) && land_version != 0 && st.landscape == land_version && st.n == n && st.half == half.to_bits());
        // [r33-edit] The retaining walls (from the pads and the streets, not
        // the graded raster) are found on a thread beside the grading.
        let (wall_pads, wall_steps, wall_graded) = (pads.clone(), steps.clone(), graded.clone());
        std::thread::scope(|sc| {
        let walls = std::thread::Builder::new().name("nd-walls".into()).stack_size(16 << 20).spawn_scoped(sc, crate::par::survivable(move || {
            let mut w = Ground { pads: wall_pads, steps: wall_steps, graded: wall_graded, ..Default::default() };
            w.find_retaining(roads, node_z, inner, lots);
            (w.retaining, w.terraces, w.terrace_index)
        }));
        let natural: std::sync::Arc<Vec<f32>> = match before {
            Some(st) => std::sync::Arc::clone(&st.natural),
            None => std::sync::Arc::new(crate::prof!("gb.natural", (0..n * n).map(|k| land.height(at(k % n, k / n))).collect())),
        };
        // What holds each cell: the road cores, the underpass cuts and the
        // lot pads are set to their own heights; the free ground between is
        // graded to them (`grade_bounds`, `graded_heights`).
        let mut fix = vec![Fix::Free; n * n];
        let mut set = vec![0.0f32; n * n];
        // Free cells just beside a road core take their bounds from the
        // exact distance to it, so a core drawn on the grid leaves no
        // staircase along its edge.
        let mut lo = vec![f32::NEG_INFINITY; n * n];
        let mut hi = vec![f32::INFINITY; n * n];
        // [r4-hillside] Rock faces and banks past a wall's cap.
        let mut cap = vec![(f32::NEG_INFINITY, f32::INFINITY); n * n];
        // Never carve the built ground below the waterline beside the
        // water; a cutting away from it may go deeper.
        let floor_at = |p: Vec2, z: f32| if z < WATER_LEVEL + 0.4 && land.water_distance(p) < 40.0 { WATER_LEVEL + 0.4 } else { z };
        let rise = 1.0 / EMBANKMENT_SLOPE;
        let range = |lo: f32, hi: f32| -> (usize, usize) {
            let a = (((lo + half) / GROUND_CELL).floor().max(0.0) as usize).min(n - 1);
            let b = (((hi + half) / GROUND_CELL).ceil().max(0.0) as usize).min(n - 1);
            (a, b)
        };
        #[cfg(feature = "profile")]
        let _g_roadcells = crate::prof::Guard::new("gb.roadcells");
        let seed_band = GROUND_CELL * 1.5;
        // [r38-edit] The cells each way reaches, with its height at them,
        // are found on a few threads; they are put on the raster one way
        // after the other, in the ways' own order.
        let ways: Vec<(crate::roads::SegmentId, &crate::roads::Segment)> = roads
            .alive_segments()
            // Water bridges leave the ground alone; a viaduct only grades
            // it where its deck comes down near it (the foot of a ramp).
            .filter(|(_, seg)| !((seg.bridge && !seg.viaduct) || seg.tunnel))
            .collect();
        let way_cells = |&(sid, seg): &(crate::roads::SegmentId, &crate::roads::Segment)| {
            let mut cells: Vec<(usize, f32, f32)> = Vec::new();
            let foot = seg.viaduct;
            // A road the player sank (a cutting, a portal ramp) is held by
            // retaining walls: the ground comes down to it within metres.
            // [pt-visual] So is a deep cutting or a high fill (`earthwork_hold`).
            let hold = earthwork_hold(land, roads, node_z, inner, sid);
            let walled = hold.is_some();
            let (a, b) = (roads.node(seg.a).pos, roads.node(seg.b).pos);
            let (za, zb) = (node_z.get(seg.a.0 as usize).copied().unwrap_or(0.0), node_z.get(seg.b.0 as usize).copied().unwrap_or(0.0));
            // [pt-visual] A walled motorway has no pavement: its wall band
            // starts at the hard shoulder (`earthwork_band`).
            let core = match hold {
                Some(h) => held_band(seg, h).1,
                None => seg.corridor_half_width(),
            };
            // A road the player sank is held by retaining walls: it holds its
            // own cells and grades nothing beside it.
            // [r4-hillside] A bench's walls stand at most `BENCH_WALL_MAX`
            // high: past that the hill is cut back above the wall (a rock
            // face) or the fill banked below it, out to `BENCH_CAP_REACH`.
            let bench = hold == Some(Hold::Bench);
            let reach = if bench { core + BENCH_CAP_REACH } else if walled { core } else { core + seed_band };
            // Where this way passes over another, the ground under it is the
            // other's.
            let dir = (b - a).normalize_or_zero();
            // A tunnel portal at either end: the cutting's ground stops a
            // little way into the hill there (`PORTAL_HOLD`).
            let portal = |n: crate::roads::NodeId| walled && roads.node(n).segments.iter().any(|&o| roads.segment(o).alive && roads.segment(o).tunnel);
            let (portal_a, portal_b) = (portal(seg.a), portal(seg.b));
            let cuts: Vec<&Underpass> = underpasses.iter().filter(|u| u.over_dir.dot(dir).abs() > 0.999 && project_on_segment(u.at, a, b).1.distance(u.at) < 0.5).collect();
            let (i0, i1) = range(a.x.min(b.x) - reach, a.x.max(b.x) + reach);
            let (j0, j1) = range(a.y.min(b.y) - reach, a.y.max(b.y) + reach);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let p = at(i, j);
                    let (t, q) = project_on_segment(p, a, b);
                    let d = q.distance(p);
                    if d > reach || cuts.iter().any(|u| u.in_cut(p)) {
                        continue;
                    }
                    // Past a portal only the road's own corridor is held,
                    // and only `PORTAL_HOLD` in, under the portal's lid.
                    let past = if portal_b { (p - b).dot(dir) } else { f32::MIN }.max(if portal_a { (a - p).dot(dir) } else { f32::MIN });
                    if past > 0.0 && (past > PORTAL_HOLD || d > seg.corridor_half_width() + 0.5) {
                        continue;
                    }
                    let k = j * n + i;
                    // Through the way's inner samples on a long street.
                    let z = if inner.get(sid.0 as usize).is_some_and(|v| !v.is_empty()) { way_height(roads, node_z, inner, sid, t) } else { za + (zb - za) * t };
                    // A viaduct grades the ground only where its deck comes
                    // down near it (the foot of a ramp).
                    if foot && z - natural[k] > 2.0 {
                        continue;
                    }
                    cells.push((k, d, floor_at(p, z)));
                }
            }
            WayCells { core, walled, bench, cells }
        };
        let found = crate::par::runs(&ways, CELL_THREADS, 64, |some| some.iter().map(way_cells).collect());
        for WayCells { core, walled, bench, cells } in found {
            for (k, d, z) in cells {
                if d <= core {
                    // Where cores overlap at about one height (a junction,
                    // a ramp merging) the lower way holds, so the ground
                    // stays under both surfaces: the higher one held, and
                    // a ramp a few centimetres above the carriageway it
                    // joins raised the ground through the carriageway's
                    // asphalt (the bare wedge in the gore). Ways well
                    // apart (an embankment beside a road) keep the higher.
                    if fix[k] == Fix::Free || fix[k] == Fix::Wall {
                        set[k] = z;
                    } else if (z - set[k]).abs() < 1.5 {
                        set[k] = set[k].min(z);
                    } else if z > set[k] {
                        set[k] = z;
                    }
                    fix[k] = if walled && fix[k] != Fix::Road { Fix::Wall } else { Fix::Road };
                } else if bench {
                    let out = d - core;
                    cap[k].0 = cap[k].0.max(z - BENCH_WALL_MAX - out * BENCH_FILL_SLOPE);
                    cap[k].1 = cap[k].1.min(z + BENCH_WALL_MAX + out * BENCH_ROCK_SLOPE);
                } else {
                    let e = (d - core) * rise;
                    lo[k] = lo[k].max(z - e);
                    hi[k] = hi[k].min(z + e);
                }
            }
        }
        // The cuts: level with the lower way across their whole width. Their
        // sides are the abutments' walls, so they hold their own cells but
        // do not grade the ground beside them (that stays the upper way's
        // embankment).
        for u in &underpasses {
            let r = u.cut_half_length.max(u.cut_half_width) * 1.5;
            let (i0, i1) = range(u.at.x - r, u.at.x + r);
            let (j0, j1) = range(u.at.y - r, u.at.y + r);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let p = at(i, j);
                    if u.in_cut(p) {
                        let k = j * n + i;
                        fix[k] = Fix::Cut;
                        set[k] = floor_at(p, u.under_z_at(u.local(p).0));
                    }
                }
            }
        }
        #[cfg(feature = "profile")]
        let _g_lotcells = crate::prof::Guard::new("gb.lotcells");
        // [r19-nature] The nature parks, whose ground no neighbour's
        // margin takes.
        let nature: Vec<(&[Vec2], (Vec2, Vec2))> = lots.values().filter(|l| l.shore.nature && l.polygon.len() >= 3).map(|l| (l.polygon.as_slice(), crate::geom::bounds(&l.polygon))).collect();
        let in_nature = |p: Vec2| nature.iter().any(|(poly, (lo, hi))| p.x >= lo.x && p.y >= lo.y && p.x <= hi.x && p.y <= hi.y && point_in_polygon(p, poly));
        let order = lots.iter().filter(|(id, _)| !last.contains(id)).chain(last.iter().filter_map(|id| lots.get(*id).map(|l| (*id, l))));
        // [r19-nature] A nature park's ground is left as it lies: no
        // pad held over it, nothing graded around it.
        let order: Vec<(LotId, &Lot)> = order.filter(|(_, lot)| !lot.shore.nature).collect();
        // [r38-edit] Each lot's cells on a few threads, as the ways' above.
        let way_fix = &fix;
        let lot_cells = |&(id, lot): &(LotId, &Lot)| {
            let mut cells: Vec<(usize, Option<f32>, (f32, f32))> = Vec::new();
            // [r5-hillside] A stepped lot's back part stands on its own pad.
            let floor = LotFloor { pad: pads[&id], step: steps.get(&id).copied(), grade: graded.get(&id).cloned() };
            let terraced = floor.grade.is_none() && walled_terrace(land, lot, floor.pad);
            let pad_of = |p: Vec2| floor.at(p);
            let (lo_b, hi_b) = crate::geom::bounds(&lot.polygon);
            // [r4-hillside] Round a walled terrace its walls stand at most
            // `BENCH_WALL_MAX` high: past that the hill above is cut back,
            // the drop below banked, as round a bench.
            let margin = if terraced { HELD_AROUND + BENCH_CAP_REACH } else { HELD_AROUND };
            let (i0, i1) = range(lo_b.x - margin, hi_b.x + margin);
            let (j0, j1) = range(lo_b.y - margin, hi_b.y + margin);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let k = j * n + i;
                    // A road's corridor keeps its own height: the margin
                    // round a lot reaches over the pavement, and a corner
                    // lot levelled to its higher street used to lift the
                    // side street's kerb and lanes to its pad.
                    if matches!(way_fix[k], Fix::Road | Fix::Wall) {
                        continue;
                    }
                    let p = at(i, j);
                    let inside_poly = point_in_polygon(p, &lot.polygon);
                    let edge = if inside_poly { 0.0 } else { distance_to_outline(p, &lot.polygon) };
                    // [r19-nature] A lot's margin stops at a nature park.
                    if inside_poly || (edge < HELD_AROUND && !in_nature(p)) {
                        cells.push((k, Some(floor_at(p, pad_of(p))), (0.0, 0.0)));
                    } else if terraced && edge <= margin {
                        let out = edge - HELD_AROUND;
                        let pad = pad_of(p);
                        cells.push((k, None, (pad - BENCH_WALL_MAX - out * BENCH_FILL_SLOPE, pad + BENCH_WALL_MAX + out * BENCH_ROCK_SLOPE)));
                    }
                }
            }
            (terraced, cells)
        };
        let found = crate::par::runs(&order, CELL_THREADS, 64, |some| some.iter().map(lot_cells).collect());
        for (terraced, cells) in found {
            for (k, held, around) in cells {
                match held {
                    // [r4-hillside] A walled terrace holds its own ground
                    // and grades nothing around it.
                    Some(z) if !matches!(fix[k], Fix::Road | Fix::Wall) => {
                        fix[k] = if terraced { Fix::Wall } else { Fix::Pad };
                        set[k] = z;
                    }
                    None if fix[k] == Fix::Free => {
                        cap[k].0 = cap[k].0.max(around.0);
                        cap[k].1 = cap[k].1.min(around.1);
                    }
                    _ => {}
                }
            }
        }
        #[cfg(feature = "profile")]
        drop(_g_lotcells);
        let seeds: Vec<u32> = crate::prof!("gb.seeds", (0..n * n).map(|k| seed_hash(fix[k], set[k], lo[k], hi[k], cap[k])).collect());
        let outer_index = index_outer(&outer, land.edge_ring().ground);
        // [r38-edit] (Works deeper than the bounds were followed for: whole.)
        let reach = regrade_reach(&natural, &fix, &set, &lo, &hi, &cap);
        let regrade = before.filter(|st| st.outer == outer && st.reach >= reach);
        let g = match (prev, regrade) {
            (Some(prev), Some(st)) => {
                // [r33-edit] Only where the inputs changed.
                #[cfg(feature = "profile")]
                let _g_regrade = crate::prof::Guard::new("gb.regrade");
                let dirty: Vec<u32> = (0..n * n).filter(|&k| seeds[k] != st.seeds[k]).map(|k| k as u32).collect();
                let (mut glo, mut ghi) = (st.lo.clone(), st.hi.clone());
                let mut out = vec![false; n * n];
                if !dirty.is_empty() {
                    let seed_lo = |k: usize| match fix[k] {
                        Fix::Road | Fix::Pad => set[k],
                        Fix::Cut | Fix::Wall | Fix::Quay => f32::NEG_INFINITY,
                        Fix::Free => lo[k],
                    };
                    let seed_hi = |k: usize| match fix[k] {
                        Fix::Road | Fix::Pad => -set[k],
                        Fix::Cut | Fix::Wall | Fix::Quay => f32::NEG_INFINITY,
                        Fix::Free => -hi[k],
                    };
                    regrade_bounds(n, &natural, 1.0, &fix, seed_lo, reach, &mut glo, &dirty, &mut out);
                    for v in ghi.iter_mut() {
                        *v = -*v;
                    }
                    regrade_bounds(n, &natural, -1.0, &fix, seed_hi, reach, &mut ghi, &dirty, &mut out);
                    for v in ghi.iter_mut() {
                        *v = -*v;
                    }
                }
                // The cells whose height may change: those regraded, those
                // whose inputs changed, and the cells beside them (the
                // smoothing pass reads round each cell).
                let mut redo = vec![false; n * n];
                for k in (0..n * n).filter(|&k| out[k]).chain(dirty.iter().map(|&k| k as usize)) {
                    let (i, j) = (k % n, k / n);
                    for jj in j.saturating_sub(1)..=(j + 1).min(n - 1) {
                        for ii in i.saturating_sub(1)..=(i + 1).min(n - 1) {
                            redo[jj * n + ii] = true;
                        }
                    }
                }
                let mut h = prev.h.clone();
                let mut gfix = prev.fix.clone();
                let raw = |m: usize| raw_height(m, &natural, &fix, &set, &glo, &ghi, &cap);
                let cells: Vec<usize> = (0..n * n).filter(|&k| redo[k]).collect();
                for &k in &cells {
                    h[k] = smoothed_height(n, k, &fix, raw);
                    gfix[k] = fix[k];
                }
                let mut g = Ground { half, n, h, fix: gfix, pads, steps, graded, gardens, decks, underpasses, bridge_decks, outer, outer_index, retaining: Vec::new(), terraces: Vec::new(), terrace_index: Default::default(), grade: None };
                if KEEP_WATER_OPEN.load(std::sync::atomic::Ordering::Relaxed) {
                    for &k in &cells {
                        keep_water_open_at(land, n, half, k, &mut g.fix, &natural, &mut g.h);
                    }
                }
                for &k in &cells {
                    g.blend_into_outer_at(land, k);
                }
                g.grade = Some(std::sync::Arc::new(GradeState { landscape: land_version, half: half.to_bits(), n, natural, seeds, lo: glo, hi: ghi, outer: g.outer.clone(), reach }));
                g
            }
            _ => {
                let (glo, ghi) = crate::prof!("gb.grade", grade_bounds(n, &natural, &fix, &set, lo, hi));
                let mut h = graded_heights(n, &natural, &fix, &set, &glo, &ghi, &cap);
                #[cfg(feature = "profile")]
                let _g_finish = crate::prof::Guard::new("gb.finish");
                keep_water_open(land, n, half, &mut fix, &natural, &mut h);
                let mut g = Ground { half, n, h, fix, pads, steps, graded, gardens, decks, underpasses, bridge_decks, outer, outer_index, retaining: Vec::new(), terraces: Vec::new(), terrace_index: Default::default(), grade: None };
                crate::prof!("gb.blend", g.blend_into_outer(land));
                g.grade = Some(std::sync::Arc::new(GradeState { landscape: land_version, half: half.to_bits(), n, natural, seeds, lo: glo, hi: ghi, outer: g.outer.clone(), reach: f32::INFINITY }));
                g
            }
        };
        let mut g = g;
        match walls.ok().and_then(|h| h.join().ok()) {
            Some((retaining, terraces, terrace_index)) => {
                g.retaining = retaining;
                g.terraces = terraces;
                g.terrace_index = terrace_index;
            }
            None => crate::prof!("gb.retaining", g.find_retaining(roads, node_z, inner, lots)),
        }
        crate::prof!("gb.terraces", g.find_terrace_walls(land, roads, lots));
        g
        })
    }

    /// [r4-hillside] The walls round each walled terrace
    /// (`walled_terrace`): along every edge of the lot not on a way, where
    /// the ground beyond stands `RETAIN_MIN` or more below the pad (the lot
    /// a podium over the drop) or above it (the hill held back). A wall
    /// between two terraces belongs to the higher one: its podium face is
    /// the lower one's back wall.
    pub(super) fn find_terrace_walls(&mut self, land: &Landscape, roads: &RoadNetwork, lots: &SlotMap<LotId, Lot>) {
        const SAMPLES: [f32; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];
        const OUT: f32 = 2.5;
        let mut ids: Vec<LotId> = lots.keys().collect();
        ids.sort();
        let terraced: std::collections::HashSet<LotId> = ids.iter().copied().filter(|id| !self.graded.contains_key(id) && self.pads.get(id).is_some_and(|&pad| walled_terrace(land, &lots[*id], pad))).collect();
        if terraced.is_empty() {
            return;
        }
        // The lots by square, to find the one beyond an edge.
        let bucket = |v: f32| (v / TERRACE_BUCKET).floor() as i32;
        let mut by_cell: std::collections::HashMap<(i32, i32), Vec<LotId>> = Default::default();
        for &id in &ids {
            let (lo, hi) = crate::geom::bounds(&lots[id].polygon);
            for bx in bucket(lo.x)..=bucket(hi.x) {
                for by in bucket(lo.y)..=bucket(hi.y) {
                    by_cell.entry((bx, by)).or_default().push(id);
                }
            }
        }
        for id in ids {
            let lot = &lots[id];
            let Some(&pad) = self.pads.get(&id) else { continue };
            if !terraced.contains(&id) {
                continue;
            }
            let step = self.steps.get(&id).copied();
            let mut walls = Vec::new();
            // [r5-hillside] A stepped lot's edges are cut where the step
            // crosses them, each piece walled from its own pad; the step
            // itself is a wall from the lower pad up to the higher.
            if let Some(st) = step {
                let (hi, lo) = (pad.max(st.back), pad.min(st.back));
                let inward = if st.back > pad { st.back_dir } else { -st.back_dir };
                walls.push(self.retaining.len() as u32);
                self.retaining.push(Retaining { lot: id, a: st.a, b: st.b, foot_a: lo, foot_b: lo, top: hi, inward, holds_back: false });
            }
            for (a, b) in lot_edges(&lot.polygon, step.as_ref()) {
                let pad = step.map_or(pad, |st| st.pad_at(a.lerp(b, 0.5), pad));
                let len = a.distance(b);
                if len < 1.5 {
                    continue;
                }
                let d = (b - a) / len;
                // Into the lot. ([r45-homes] Not simply toward its center: in an
                // outline that turns in on itself an edge may have that behind
                // it, and its wall was turned inside out.)
                let inward = if crate::geom::polygon_area(&lot.polygon) > 0.0 { d.perp() } else { -d.perp() };
                let beyond = |f: f32| a.lerp(b, f) - inward * OUT;
                // Not along a street: its own walls, the lot's front and the
                // side-street walls (`find_retaining`) are there. Along a
                // path the wall stands (the hill or the path's bench held
                // back over the lot, or the lot over the path): left out, the
                // coarse ground mesh ran from the pad up to the hill in
                // zig-zag facets between them.
                let on_way = SAMPLES
                    .iter()
                    .filter(|&&f| {
                        let q = beyond(f);
                        roads.segments_in_box(q - Vec2::splat(20.0), q + Vec2::splat(20.0)).any(|sid| {
                            let sg = roads.segment(sid);
                            let (p0, p1) = roads.segment_points(sid);
                            sg.alive && !sg.tunnel && sg.is_street() && sid != lot.front_segment && project_on_segment(q, p0, p1).1.distance(q) <= sg.corridor_half_width() + GROUND_CELL + 0.5
                        })
                    })
                    .count();
                if on_way >= 2 {
                    continue;
                }
                let terrace_at = |q: Vec2| by_cell.get(&(bucket(q.x), bucket(q.y))).is_some_and(|v| v.iter().any(|&o| o != id && terraced.contains(&o) && lots[o].contains(q)));
                let hs: Vec<(f32, bool)> = SAMPLES.iter().map(|&f| {
                    let q = beyond(f);
                    (self.raster_height(land, q), terrace_at(q))
                }).collect();
                let below = hs.iter().filter(|(h, _)| pad - h >= RETAIN_MIN).count();
                let above = hs.iter().filter(|(h, terrace)| h - pad >= RETAIN_MIN && !terrace).count();
                // Never taller than a bench's cap: past it the ground is cut
                // back or banked (`Ground::build_with`).
                let (h0, h1) = (hs[0].0.clamp(pad - BENCH_WALL_MAX, pad + BENCH_WALL_MAX), hs[hs.len() - 1].0.clamp(pad - BENCH_WALL_MAX, pad + BENCH_WALL_MAX));
                if below >= 3 {
                    walls.push(self.retaining.len() as u32);
                    self.retaining.push(Retaining { lot: id, a, b, foot_a: h0.min(pad), foot_b: h1.min(pad), top: pad, inward, holds_back: false });
                } else if above >= 3 {
                    walls.push(self.retaining.len() as u32);
                    self.retaining.push(Retaining { lot: id, a, b, foot_a: h0.max(pad), foot_b: h1.max(pad), top: pad, inward, holds_back: true });
                }
            }
            if walls.is_empty() {
                continue;
            }
            // A lot walled along a side street already has its terrace.
            if let Some(t) = self.terraces.iter_mut().find(|t| t.polygon == lot.polygon) {
                t.walls.extend(walls);
                t.in_hill = true;
                continue;
            }
            self.add_terrace(id, lot, pad, step, walls, true);
        }
    }

    fn add_terrace(&mut self, id: LotId, lot: &Lot, pad: f32, step: Option<PadStep>, walls: Vec<u32>, in_hill: bool) {
        let (lo, hi) = crate::geom::bounds(&lot.polygon);
        let t = self.terraces.len() as u32;
        let bucket = |v: f32| (v / TERRACE_BUCKET).floor() as i32;
        for bx in bucket(lo.x - HELD_AROUND)..=bucket(hi.x + HELD_AROUND) {
            for by in bucket(lo.y - HELD_AROUND)..=bucket(hi.y + HELD_AROUND) {
                self.terrace_index.entry((bx, by)).or_default().push(t);
            }
        }
        self.terraces.push(Terrace { polygon: lot.polygon.clone(), pad, lo, hi, walls, step, lot: id, in_hill });
    }

    /// [r4-hillside] The raster's height at `p` (no terraces), the
    /// natural terrain outside it.
    pub(super) fn raster_height(&self, land: &Landscape, p: Vec2) -> f32 {
        if self.n < 2 || p.x.abs() >= self.half || p.y.abs() >= self.half {
            return land.height(p).max(BANK_HEIGHT);
        }
        let n = self.n;
        let fx = ((p.x + self.half) / GROUND_CELL).clamp(0.0, (n - 1) as f32 - 1e-3);
        let fy = ((p.y + self.half) / GROUND_CELL).clamp(0.0, (n - 1) as f32 - 1e-3);
        let (i, j) = (fx.floor() as usize, fy.floor() as usize);
        let (tx, ty) = (fx - i as f32, fy - j as f32);
        let top = self.h[j * n + i] + (self.h[j * n + i + 1] - self.h[j * n + i]) * tx;
        let bot = self.h[(j + 1) * n + i] + (self.h[(j + 1) * n + i + 1] - self.h[(j + 1) * n + i]) * tx;
        top + (bot - top) * ty
    }

    /// [review] Every lot edge along a street the lot does not front where
    /// the pad stands `RETAIN_MIN` or more over that street: a corner lot
    /// levelled to its front street used to ramp down across a ground cell
    /// to the side street's pavement (the raster cannot step). The edge
    /// gets a retaining wall (drawn by the app), and inside the lot the
    /// ground is held at the pad right up to it.
    pub(super) fn find_retaining(&mut self, roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], lots: &SlotMap<LotId, Lot>) {
        const SAMPLES: [f32; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];
        for (id, lot) in lots.iter() {
            let Some(&front_pad) = self.pads.get(&id) else { continue };
            // [r19-nature] No walls round a nature park, nor where the ground
            // runs down to every street.
            if lot.shore.nature || self.graded.contains_key(&id) {
                continue;
            }
            let m = lot.polygon.len();
            if m < 3 {
                continue;
            }
            let step = self.steps.get(&id).copied();
            let mut walls = Vec::new();
            for (a, b) in lot_edges(&lot.polygon, step.as_ref()) {
                let pad = step.map_or(front_pad, |st| st.pad_at(a.lerp(b, 0.5), front_pad));
                if a.distance(b) < 1.0 {
                    continue;
                }
                // The nearest street beside a point of the edge, if one is
                // (a side street may be cut into several segments along it).
                let found: Vec<(Vec2, f32, Vec2)> = SAMPLES.iter().filter_map(|&f| grade::street_beside(roads, a.lerp(b, f), Some(lot.front_segment)).map(|(sid, t, on)| (a.lerp(b, f), way_height(roads, node_z, inner, sid, t), on))).collect();
                if found.len() < 4 {
                    continue;
                }
                // The street's height at either end of the edge, from the
                // samples nearest them.
                let (first, last) = (found[0], found[found.len() - 1]);
                let (fa, fb) = (first.1, last.1);
                if pad - fa.max(fb) < RETAIN_MIN {
                    continue;
                }
                // Into the lot: away from the street.
                let d = (b - a).normalize_or_zero();
                let mut inward = Vec2::new(-d.y, d.x);
                if (first.2 - first.0).dot(inward) > 0.0 {
                    inward = -inward;
                }
                walls.push(self.retaining.len() as u32);
                self.retaining.push(Retaining { lot: id, a, b, foot_a: fa, foot_b: fb, top: pad, inward, holds_back: false });
            }
            if walls.is_empty() {
                continue;
            }
            self.add_terrace(id, lot, front_pad, step, walls, false);
        }
    }

    /// [r5-hillside] The pad under `p` of lot `lot` (its back pad behind
    /// its step, if it has one); at or beyond its outline, the pad of the
    /// part nearest.
    pub fn pad_near(&self, lot: LotId, p: Vec2) -> Option<f32> {
        Some(self.floor(lot)?.at(p))
    }

    /// The pad of a lot behind a retaining wall that `p` lies in (or on one
    /// of its walls), if any.
    pub(super) fn terrace_at(&self, p: Vec2) -> Option<f32> {
        if self.terraces.is_empty() {
            return None;
        }
        let key = ((p.x / TERRACE_BUCKET).floor() as i32, (p.y / TERRACE_BUCKET).floor() as i32);
        for &t in self.terrace_index.get(&key)? {
            let tr = &self.terraces[t as usize];
            if p.x < tr.lo.x - 0.05 || p.y < tr.lo.y - 0.05 || p.x > tr.hi.x + 0.05 || p.y > tr.hi.y + 0.05 {
                continue;
            }
            let on_wall = || {
                tr.walls.iter().any(|&w| {
                    let r = &self.retaining[w as usize];
                    project_on_segment(p, r.a, r.b).1.distance(p) < 0.05
                })
            };
            if point_in_polygon(p, &tr.polygon) || on_wall() {
                return Some(tr.floor(p));
            }
        }
        None
    }

    /// [r45-homes] Where a terrace walled into the hill holds the ground at
    /// its floor (within it, and the cells right around it): its lot, and how
    /// high the hill beside it would run on through `p`, which is as the land
    /// lay before, no farther from the floor than a wall stands high.
    ///
    /// For a mesh of the ground whose cells are wider than a wall: one corner
    /// of a cell at the terrace's floor drew the hill outside down to it, so
    /// the land rose and fell along every wall from cell to cell.
    pub fn hill_at_terrace(&self, land: &Landscape, p: Vec2) -> Option<(LotId, f32)> {
        if self.terraces.is_empty() || self.n < 2 || p.x.abs() >= self.half || p.y.abs() >= self.half {
            return None;
        }
        let cell = |v: f32| (((v + self.half) / GROUND_CELL).round() as usize).min(self.n - 1);
        if self.fix[cell(p.y) * self.n + cell(p.x)] != Fix::Wall {
            return None;
        }
        let key = ((p.x / TERRACE_BUCKET).floor() as i32, (p.y / TERRACE_BUCKET).floor() as i32);
        let around = self.terrace_index.get(&key)?.iter().map(|&t| &self.terraces[t as usize]).filter(|t| t.in_hill);
        let off = |t: &Terrace| if point_in_polygon(p, &t.polygon) { 0.0 } else { distance_to_outline(p, &t.polygon) };
        let (_, t) = around.map(|t| (off(t), t)).filter(|(d, _)| *d < HELD_AROUND).min_by(|a, b| a.0.total_cmp(&b.0))?;
        let floor = t.floor(p);
        Some((t.lot, land.height(p).max(BANK_HEIGHT).clamp(floor - BENCH_WALL_MAX, floor + BENCH_WALL_MAX)))
    }

    /// The last stretch of the raster eases into the ground beyond it
    /// (`outer_height`), so there is no seam where the two meet.
    pub(super) fn blend_into_outer(&mut self, land: &Landscape) {
        for k in 0..self.n * self.n {
            self.blend_into_outer_at(land, k);
        }
    }

    /// [r33-edit] [`Ground::blend_into_outer`] for one cell.
    fn blend_into_outer_at(&mut self, land: &Landscape, k: usize) {
        let n = self.n;
        let p = Vec2::new(-self.half + (k % n) as f32 * GROUND_CELL, -self.half + (k / n) as f32 * GROUND_CELL);
        let r = chebyshev(p);
        if r < self.half - OUTER_BLEND {
            return;
        }
        let w = smoothstep(self.half - OUTER_BLEND, self.half, r);
        self.h[k] = self.h[k] * (1.0 - w) + self.outer_height(land, p) * w;
    }

    /// The ground beyond the raster: natural terrain, graded to the ways
    /// that run out there with the same side slopes as inside it. Past the
    /// map edge each corridor gets a wide level shoulder, so the coarse far
    /// ground never rises over the road.
    pub(super) fn outer_height(&self, land: &Landscape, p: Vec2) -> f32 {
        let natural = land.height(p);
        let edge = land.land_half();
        let far = smoothstep(edge - 100.0, edge + 200.0, chebyshev(p));
        let floor = WATER_LEVEL + 0.4;
        let rise = 1.0 / EMBANKMENT_SLOPE;
        let mut on = f32::NEG_INFINITY;
        // Ways in reach: ends, core half width, foot of the perpendicular, height there.
        let mut near: Vec<(Vec2, Vec2, f32, Vec2, f32)> = Vec::new();
        let all: Vec<u32>;
        let ids = match outer_bucket(p, land.edge_ring().ground) {
            Some(c) if !self.outer_index.is_empty() => &self.outer_index[c],
            _ => {
                all = (0..self.outer.len() as u32).collect();
                &all
            }
        };
        for &id in ids {
            let (a, b, za, zb, core) = self.outer[id as usize];
            let core = core + 40.0 * far;
            let reach = core + OUTER_REACH;
            if p.x < a.x.min(b.x) - reach || p.x > a.x.max(b.x) + reach || p.y < a.y.min(b.y) - reach || p.y > a.y.max(b.y) + reach {
                continue;
            }
            let (t, q) = project_on_segment(p, a, b);
            let d = q.distance(p);
            if d > reach {
                continue;
            }
            let z = (za + (zb - za) * t).max(floor);
            if d <= core {
                on = on.max(z);
            }
            near.push((a, b, core, q, z));
        }
        if on > f32::NEG_INFINITY {
            return on;
        }
        // As inside the raster, a way's side slope stops at another way's
        // corridor: the far carriageway does not grade the ground beyond
        // the near one.
        let shielded = |k: usize| {
            let q = near[k].3;
            near.iter().enumerate().any(|(m, &(a, b, other_core, _, _))| m != k && project_on_segment(q, a, b).1.distance(q) > other_core && crate::geom::segment_distance_between(p, q, a, b) < other_core)
        };
        // The highest embankment and the deepest cutting not shielded.
        let mut cones: Vec<(f32, usize)> = near.iter().enumerate().map(|(k, &(_, _, core, q, _))| ((p.distance(q) - core) * rise, k)).collect();
        cones.sort_by(|x, y| (near[y.1].4 - y.0).total_cmp(&(near[x.1].4 - x.0)));
        let lo = cones.iter().find(|c| !shielded(c.1)).map_or(f32::NEG_INFINITY, |c| near[c.1].4 - c.0);
        cones.sort_by(|x, y| (near[x.1].4 + x.0).total_cmp(&(near[y.1].4 + y.0)));
        let hi = cones.iter().find(|c| !shielded(c.1)).map_or(f32::INFINITY, |c| near[c.1].4 + c.0);
        settle(natural, lo, hi)
    }

    /// Height of a bridge deck at `p`, if `p` is on one.
    pub fn deck_at(&self, p: Vec2) -> Option<f32> {
        self.deck_in(&self.decks, p)
    }

    /// Heights of every deck over `p` (a viaduct over a street over a
    /// cutting has two).
    pub fn decks_at(&self, p: Vec2) -> Vec<f32> {
        let mut out = Vec::new();
        for &(a, b, hw, za, zb) in &self.decks {
            if p.x < a.x.min(b.x) - hw || p.x > a.x.max(b.x) + hw || p.y < a.y.min(b.y) - hw || p.y > a.y.max(b.y) + hw {
                continue;
            }
            let (t, q) = project_on_segment(p, a, b);
            if q.distance(p) <= hw {
                out.push(za + (zb - za) * t);
            }
        }
        out
    }

    pub(super) fn deck_in(&self, decks: &[(Vec2, Vec2, f32, f32, f32)], p: Vec2) -> Option<f32> {
        // A deck whose span `p` is alongside wins over one it is only past
        // the end of (two halves of a deck meet over a crossing).
        let mut past_end = None;
        for &(a, b, hw, za, zb) in decks {
            if p.x < a.x.min(b.x) - hw || p.x > a.x.max(b.x) + hw || p.y < a.y.min(b.y) - hw || p.y > a.y.max(b.y) + hw {
                continue;
            }
            let (t, q) = project_on_segment(p, a, b);
            if q.distance(p) <= hw {
                let z = za + (zb - za) * t;
                if t > 0.0 && t < 1.0 {
                    return Some(z);
                }
                past_end.get_or_insert(z);
            }
        }
        past_end
    }

    /// Height of the built ground (natural terrain outside the raster).
    pub fn height(&self, land: &Landscape, p: Vec2) -> f32 {
        if self.n < 2 || p.x.abs() >= self.half || p.y.abs() >= self.half {
            return if land.is_flat() { land.base_height(p) } else { self.outer_height(land, p) };
        }
        if let Some(pad) = self.terrace_at(p) {
            return pad;
        }
        let n = self.n;
        let fx = ((p.x + self.half) / GROUND_CELL).clamp(0.0, (n - 1) as f32 - 1e-3);
        let fy = ((p.y + self.half) / GROUND_CELL).clamp(0.0, (n - 1) as f32 - 1e-3);
        let (i, j) = (fx.floor() as usize, fy.floor() as usize);
        let (tx, ty) = (fx - i as f32, fy - j as f32);
        let a = self.h[j * n + i];
        let b = self.h[j * n + i + 1];
        let c = self.h[(j + 1) * n + i];
        let d = self.h[(j + 1) * n + i + 1];
        let top = a + (b - a) * tx;
        let bot = c + (d - c) * tx;
        top + (bot - top) * ty
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }
}

/// How far past a tunnel portal the open cutting's ground is held at the
/// road's level: two cells, so the height field's slope up into the hill
/// starts behind the portal's dark mouth (`nd_procgen::terrain`), which
/// closes the stretch with a lid. Before, the cutting's core held a disc
/// some 14 m into the hill and the hillside showed through the arch.
pub const PORTAL_HOLD: f32 = GROUND_CELL * 2.0;

/// The level a lot is graded to: its street's height at the frontage.
///
/// [r4-hillside] A walled terrace (`walled_terrace`) is levelled within a
/// retaining wall's height (`BENCH_WALL_MAX`) of every part of its ground:
/// as near its street's height as that allows (steps up or down to it at
/// the front, `Ground::find_terrace_walls`). At its street's height a
/// deep plot up a steep hillside stood 20 m under the hill at its back.
pub fn lot_pad(roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], lot: &Lot, land: &Landscape) -> f32 {
    lot_pads(roads, node_z, inner, lot, land).0
}

/// [r5-hillside] A lot's pad (`lot_pad`) and, for a terraced lot deep
/// enough on a steep enough hillside, its step onto a second pad behind
/// (`PadStep`): the front pad then as near the street's height as the
/// front part's own ground allows, so its door opens at street level.
pub fn lot_pads(roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], lot: &Lot, land: &Landscape) -> (f32, Option<PadStep>) {
    if land.is_flat() {
        return (0.0, None);
    }
    // [r30-junctions] (PT31-33) Never under the water: a lot on a street
    // going down into a tunnel (or along any sunken street) was levelled
    // down to it, metres under the river beside it (Harvey's park in DC2,
    // dug 7 m into the bank, the water drawn over it). Its pad stays at the
    // bank's height at least, as the land itself counts (`walled_terrace`);
    // the street runs past below it. A dock's yard is levelled apart
    // (`World::rebuild_ground`'s `pad_at`).
    let (pad, step) = lot_pads_by_street(roads, node_z, inner, lot, land);
    let step = step.map(|st| PadStep { back: st.back.max(PAD_FLOOR), ..st });
    (pad.max(PAD_FLOOR), step)
}

/// [r30-junctions] (PT31-33) The lowest a lot's pad lies on a map with
/// relief: the land at the water's edge (`BANK_HEIGHT`), over the water
/// surface (`WATER_LEVEL`).
pub const PAD_FLOOR: f32 = BANK_HEIGHT;

/// `lot_pads` before the floor: levelled to the street, within the walls;
/// a street below grade (`sunken_front`) by where it is at grade.
pub fn lot_pads_by_street(roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], lot: &Lot, land: &Landscape) -> (f32, Option<PadStep>) {
    let street = match roads.try_segment(lot.front_segment) {
        // [r30-junctions] (PT31-33) A street going down into a tunnel, or
        // sunk in a cutting, is not what the lot is levelled to: it was dug
        // down to the carriageway, metres under the land (and under the
        // river beside Harvey's park in DC2). It takes the street where it
        // is at grade: the top of the ramp, else the land at its front.
        Some(seg) if !seg.bridge && sunken_front(roads, lot.front_segment) => {
            let (a, b) = (roads.node(seg.a), roads.node(seg.b));
            let z = |n: crate::roads::NodeId| node_z.get(n.0 as usize).copied();
            match (a.level >= 0.0 && !seg.tunnel, b.level >= 0.0 && !seg.tunnel) {
                (true, false) => z(seg.a),
                (false, true) => z(seg.b),
                _ => None,
            }
            .unwrap_or_else(|| land.height(lot.front_edge[0].lerp(lot.front_edge[1], 0.5)))
            .max(BANK_HEIGHT)
        }
        Some(seg) if !seg.bridge => way_height(roads, node_z, inner, lot.front_segment, lot.front_t),
        _ => return (land.height(lot.center).max(BANK_HEIGHT), None),
    };
    lot_pads_at(land, lot, street)
}

/// A lot's pads levelled to a street at height `street`, within the walls
/// of its own ground (`walled_terrace`, `lot_step`).
pub fn lot_pads_at(land: &Landscape, lot: &Lot, street: f32) -> (f32, Option<PadStep>) {
    if !walled_terrace(land, lot, street) {
        return (street, None);
    }
    if let Some((front, step)) = lot_step(land, lot, street) {
        return (front, Some(step));
    }
    let n = lot.polygon.len();
    let (lo, hi) = (0..n)
        .flat_map(|k| [lot.polygon[k], lot.polygon[k].lerp(lot.polygon[(k + 1) % n], 0.5)])
        .chain(std::iter::once(lot.center))
        .map(|p| land.height(p).max(BANK_HEIGHT))
        .fold((f32::MAX, f32::MIN), |(lo, hi), h| (lo.min(h), hi.max(h)));
    (pad_within(street, lo, hi), None)
}

/// [r30-junctions] (PT31-33) A street piece below grade: a tunnel's, or one
/// with an end drawn into a cutting (a portal ramp, a sunken street).
pub fn sunken_front(roads: &RoadNetwork, sid: crate::roads::SegmentId) -> bool {
    roads.try_segment(sid).is_some_and(|seg| seg.tunnel || roads.node(seg.a).level < -0.5 || roads.node(seg.b).level < -0.5)
}

/// Height of a way at `t` along segment `sid`: between its nodes' heights
/// (`node_z`), through the segment's inner samples where it has any
/// (`inner[sid]`, `(t, z)` in rising `t`; see `World::road_inner`).
pub fn way_height(roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], sid: crate::roads::SegmentId, t: f32) -> f32 {
    let Some(seg) = roads.try_segment(sid) else { return 0.0 };
    let za = node_z.get(seg.a.0 as usize).copied().unwrap_or(0.0);
    let zb = node_z.get(seg.b.0 as usize).copied().unwrap_or(0.0);
    height_between(za, inner.get(sid.0 as usize).map_or(&[], |v| v.as_slice()), zb, t)
}

/// [r46-tables] How far back from a bend the inside of a street is at its own
/// height again, where its sidewalk's inner corner is `corner` back from it: up to
/// that corner it goes over to the other leg's (`InBend`). As far again, but no
/// more than the 4 m between two heights of a street.
pub fn own_height_from(corner: f32) -> f32 {
    corner + corner.min(4.0)
}

/// [r46-tables] Where a point on the inside of a bend is, for the height there: the
/// one rule for who goes along (`World::height_on`) and for the street as drawn
/// (`nd_procgen::street::profile`). Lines as far beside the one leg as beside the
/// other meet in the middle of the bend; there the height is midway between the
/// legs' own, and from there it goes evenly back to the own height of each: beside
/// all lanes at once, from the corner of the curb on, so the asphalt has no crease.
#[derive(Clone, Copy, Debug)]
pub struct InBend {
    /// The nearer leg (0 or 1).
    pub leg: usize,
    /// How far along it the point is, m from the bend.
    pub s: f32,
    /// How far along both legs the lines through it meet, m from the bend.
    pub meet: f32,
    /// How much of the way to midway it takes there: all of it (1) where they meet.
    pub share: f32,
}

impl InBend {
    /// The point `at` from a bend whose legs go off toward `legs` (unit vectors), are
    /// `lanes` wide to each side without their sidewalks, and `len` long. None on the
    /// outside, and where the leg is at its own height again. (Past the middle of the
    /// other leg it is on that one, on its outside.)
    pub fn find(at: Vec2, legs: [Vec2; 2], lanes: [f32; 2], len: [f32; 2]) -> Option<Self> {
        let [u, v] = legs;
        let (cos, sin) = (u.dot(v), u.perp_dot(v).abs());
        if sin < 0.05 {
            return None;
        }
        // The tangent of half the turn: lines `l` beside the two legs meet that many
        // times `l` back along each.
        let half = (1.0 + cos) / sin;
        let l = [at.dot((v - u * cos) / sin), at.dot((u - v * cos) / sin)];
        if l[0] <= 0.0 && l[1] <= 0.0 {
            return None;
        }
        let leg = usize::from(l[1] < l[0]);
        if l[leg] <= 0.0 {
            return Some(Self { leg, s: at.dot(legs[leg]).max(0.0), meet: 0.0, share: 0.0 });
        }
        let (s, meet) = (at.dot(legs[leg]), l[leg] * half);
        let back = own_height_from((lanes[leg] + crate::zoning::SIDEWALK) * half).min(len[leg]);
        let from = meet.max(lanes[leg] * half);
        let share = ((back - s) / (back - from).max(0.1)).min(1.0);
        (share > 0.0).then_some(Self { leg, s, meet, share })
    }

    /// The height there, by the legs' own (`own(leg, how far along it)`).
    pub fn height(&self, own: impl Fn(usize, f32) -> f32) -> f32 {
        own(self.leg, self.s) + 0.5 * (own(1 - self.leg, self.meet) - own(self.leg, self.meet)) * self.share
    }
}

/// The height at `t` between two ends (at `za` and `zb`), through the samples
/// `(t, z)` between them.
pub fn height_between(za: f32, samples: &[(f32, f32)], zb: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if samples.is_empty() {
        return za + (zb - za) * t;
    }
    let (mut t0, mut z0) = (0.0f32, za);
    for &(t1, z1) in samples.iter().chain(std::iter::once(&(1.0, zb))) {
        if t <= t1 {
            let span = t1 - t0;
            return if span > 1e-6 { z0 + (z1 - z0) * (t - t0) / span } else { z1 };
        }
        (t0, z0) = (t1, z1);
    }
    zb
}

// ── [pt-visual] earthworks held by walls ────────────────────────────────────
// F11 / F31: a way eased deep into a hillside (or high above a valley) used
// to grade 1-in-2.5 slopes up to 160 m out, reshaping the map round every
// interchange, while free-standing "cutting walls" were drawn on top of the
// slopes. Now a deep cutting or a high fill on the highway, a slip road or
// a railway is held by retaining walls within a few metres, the
// way the player's own sunken roads always were, and the walls are drawn
// exactly where the ground is held.

/// How a way's earthworks are held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Below the land: walls hold the hillside back.
    Cut,
    /// Above the land: walls hold the fill up.
    Fill,
    /// [r4-hillside] A town street or a path across a steep hillside (or
    /// cut into it along its length): a bench as wide as the way, the hill
    /// held back by a wall on the high side and the edge held up on the
    /// low, each where the land needs it. Graded with 1-in-2.5 slopes the
    /// way regraded the hillside out of sight: on ground steeper than the
    /// slopes themselves the cut never met the land again.
    Bench,
}

/// [r4-hillside] Land falling at least this steeply across a town street or
/// path (rise over run, from one side of its band to the other) is held in a
/// bench by walls (`Hold::Bench`) rather than graded: 1-in-2.5 slopes off a
/// bench on a 25% hillside reach out several times the cut's depth.
pub const BENCH_CROSS_SLOPE: f32 = 0.25;
/// [r4-hillside] A town street or path this far into (or above) the land
/// along most of its length is held in a bench too.
pub const BENCH_DEPTH: f32 = 1.5;

/// [r4-hillside] Whether the town street or path `sid` stands in a bench on
/// a hillside (`Hold::Bench`): the land falls `BENCH_CROSS_SLOPE` or more
/// across its band at its quarter points on average, or it runs
/// `BENCH_DEPTH` into or above the land at two of them.
pub fn hillside_bench(land: &Landscape, roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], sid: crate::roads::SegmentId) -> bool {
    let seg = roads.segment(sid);
    if land.is_flat() || !seg.alive || seg.bridge || seg.viaduct || seg.tunnel || roads.is_compact_ring(seg) || seg.is_rail() || seg.is_motorway() {
        return false;
    }
    if roads.node(seg.a).level != 0.0 || roads.node(seg.b).level != 0.0 {
        return false;
    }
    let (a, b) = roads.segment_points(sid);
    let len = a.distance(b);
    if len < 4.0 {
        return false;
    }
    let side = ((b - a) / len).perp();
    let w = seg.corridor_half_width() + GROUND_CELL;
    let h = |p: Vec2| land.height(p).max(BANK_HEIGHT);
    let ts = [0.25f32, 0.5, 0.75];
    let cross = ts.iter().map(|&t| {
        let p = a.lerp(b, t);
        (h(p + side * w) - h(p - side * w)).abs() / (2.0 * w)
    }).sum::<f32>() / ts.len() as f32;
    let deep = ts.iter().filter(|&&t| (h(a.lerp(b, t)) - way_height(roads, node_z, inner, sid, t)).abs() >= BENCH_DEPTH).count();
    cross >= BENCH_CROSS_SLOPE || deep >= 2
}

/// The cut or fill (metres, either way) from which a motorway (highway or
/// slip road) or railway is held by walls rather than graded slopes.
pub const HOLD_DEPTH_MOTORWAY: f32 = 3.0;

/// Whether the way `sid` stands in a held cutting or on a held fill: a
/// road the player sank always is (a portal ramp, a cutting); otherwise
/// when the way is that far below (above) the natural land at its middle
/// and at both quarter points, for motorways and railways; [r4-hillside]
/// a town street or path on a steep hillside stands in a bench
/// (`hillside_bench`). Bridges, viaducts and tunnels never.
pub fn earthwork_hold(land: &Landscape, roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], sid: crate::roads::SegmentId) -> Option<Hold> {
    let seg = roads.segment(sid);
    if seg.bridge || seg.viaduct || seg.tunnel || !seg.alive {
        return None;
    }
    if roads.node(seg.a).level < 0.0 || roads.node(seg.b).level < 0.0 {
        return Some(Hold::Cut);
    }
    if let Some(h) = hold_by_depth(land, roads, node_z, inner, sid, HOLD_DEPTH_MOTORWAY) {
        return Some(h);
    }
    if hillside_bench(land, roads, node_z, inner, sid) {
        return Some(Hold::Bench);
    }
    // A piece carrying on from a held one is held too while it is still
    // a third as deep: a cutting's shallower ends were graded, and their
    // slopes cut into the hillside the walls next to them hold.
    let weak = hold_by_depth(land, roads, node_z, inner, sid, HOLD_DEPTH_MOTORWAY / 3.0)?;
    let carries = [seg.a, seg.b].iter().any(|&n| {
        roads.node(n).segments.iter().any(|&o| o != sid && roads.segment(o).alive && !roads.segment(o).bridge && !roads.segment(o).tunnel && hold_by_depth(land, roads, node_z, inner, o, HOLD_DEPTH_MOTORWAY) == Some(weak))
    });
    carries.then_some(weak)
}

/// [`earthwork_hold`] by depth alone: `depth` below (above) the land at the
/// middle and both quarter points of a motorway or railway piece.
fn hold_by_depth(land: &Landscape, roads: &RoadNetwork, node_z: &[f32], inner: &[Vec<(f32, f32)>], sid: crate::roads::SegmentId, depth: f32) -> Option<Hold> {
    let seg = roads.segment(sid);
    if seg.bridge || seg.viaduct || seg.tunnel || !seg.alive || land.is_flat() || seg.kind == crate::roads::RoadKind::Path || seg.ring {
        return None;
    }
    // Town streets keep their graded banks: their lots start at the
    // pavement, where a wall band would stand.
    if !(seg.is_motorway() || seg.is_rail()) {
        return None;
    }
    let (a, b) = roads.segment_points(sid);
    if a.distance(b) < 8.0 {
        return None;
    }
    let diff = |t: f32| land.height(a.lerp(b, t)).max(BANK_HEIGHT) - way_height(roads, node_z, inner, sid, t);
    let d = [diff(0.25), diff(0.5), diff(0.75)];
    if d.iter().all(|&x| x >= depth) {
        Some(Hold::Cut)
    } else if d.iter().all(|&x| -x >= depth) {
        Some(Hold::Fill)
    } else {
        None
    }
}

/// [pt-visual] Where a held way's retaining wall stands, from its centre
/// line: `(inner face, back of the held band)`. The ground is held at the
/// way's height out to the back (`Ground::build`), the wall fills the band
/// from its face to the back (`nd_procgen::terrain::works`), so the drawn
/// wall and the held ground are one and the same.
/// [r4-hillside] [`earthwork_band`] for a way held as `hold`: a bench on a
/// hillside (`Hold::Bench`) is held only to a wall's thickness past its
/// verge, so the hill comes right down to the wall.
pub fn held_band(seg: &crate::roads::Segment, hold: Hold) -> (f32, f32) {
    if hold == Hold::Bench {
        let c = seg.corridor_half_width();
        (c + 0.3, c + BENCH_WALL)
    } else {
        earthwork_band(seg)
    }
}

/// [r4-hillside] How far past a bench's verge its ground is held: the
/// retaining wall's thickness.
pub const BENCH_WALL: f32 = 1.2;
/// [r4-hillside] Tallest a bench's retaining wall stands over (or under)
/// its way. A street eased into a steeper hillside than it may climb cut
/// 20 m and more into it, and its wall rose as a sheer slab that high.
/// Past this the hill above is cut back as a rock face
/// (`BENCH_ROCK_SLOPE`), the fill below banked (`BENCH_FILL_SLOPE`).
pub const BENCH_WALL_MAX: f32 = 12.0;
/// [r4-hillside] Rise over run of the rock face cut back above a bench's
/// wall where the hill stands higher than `BENCH_WALL_MAX`.
pub const BENCH_ROCK_SLOPE: f32 = 1.5;
/// [r4-hillside] Fall over run of the bank below a bench's wall where the
/// land lies lower than `BENCH_WALL_MAX` under it.
pub const BENCH_FILL_SLOPE: f32 = 1.0;
/// [r4-hillside] How far out from a bench its capped rock face or bank is
/// seeded (the grading carries it on from there).
pub const BENCH_CAP_REACH: f32 = 24.0;

pub fn earthwork_band(seg: &crate::roads::Segment) -> (f32, f32) {
    if seg.is_motorway() {
        (seg.half_width() + 1.2, seg.half_width() + 1.0 + GROUND_CELL)
    } else {
        let c = seg.corridor_half_width();
        (c + 0.3, c + GROUND_CELL)
    }
}

#[cfg(test)]
mod grade_rows_tests {
    use super::*;

    /// The sweeps as they were before rows were skipped (r25-site2): every
    /// row, every time.
    fn grade_reference(n: usize, natural: &[f32], fix: &[Fix], set: &[f32], mut lo: Vec<f32>, mut hi: Vec<f32>) -> (Vec<f32>, Vec<f32>) {
        let step = GROUND_CELL / EMBANKMENT_SLOPE;
        let diag = step * std::f32::consts::SQRT_2;
        for k in 0..n * n {
            match fix[k] {
                Fix::Road | Fix::Pad => {
                    lo[k] = set[k];
                    hi[k] = set[k];
                }
                Fix::Cut | Fix::Wall | Fix::Quay => {
                    lo[k] = f32::NEG_INFINITY;
                    hi[k] = f32::INFINITY;
                }
                Fix::Free => {}
            }
        }
        let behind: [(isize, isize, f32); 4] = [(-1, -1, diag), (0, -1, step), (1, -1, diag), (-1, 0, step)];
        for _ in 0..24 {
            let mut changed = false;
            for pass in 0..2 {
                for idx in 0..n * n {
                    let k = if pass == 0 { idx } else { n * n - 1 - idx };
                    if fix[k] != Fix::Free {
                        continue;
                    }
                    let (i, j) = ((k % n) as isize, (k / n) as isize);
                    let (mut l, mut h) = (lo[k], hi[k]);
                    for &(di, dj, s) in &behind {
                        let (di, dj) = if pass == 0 { (di, dj) } else { (-di, -dj) };
                        let (ii, jj) = (i + di, j + dj);
                        if ii < 0 || jj < 0 || ii >= n as isize || jj >= n as isize {
                            continue;
                        }
                        let m = jj as usize * n + ii as usize;
                        let s = side_rise(s, natural[k], natural[m]);
                        l = l.max(lo[m] - s);
                        h = h.min(hi[m] + s);
                    }
                    if l > lo[k] + 1e-4 || h < hi[k] - 1e-4 {
                        lo[k] = l;
                        hi[k] = h;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        (lo, hi)
    }

    /// [r38-edit] (round 33 review) Two deep cuttings side by side, the
    /// second dug after the first: regraded where it changed, the ground
    /// between them is the ground graded whole. The shallower one's bound
    /// lies more than `REGRADE_REACH` under the land and was not followed,
    /// so the ground there fell to the deeper one's side alone.
    #[test]
    fn two_deep_cuttings_meeting_regrade_as_graded_whole() {
        let n = 60usize;
        let natural = vec![0.0f32; n * n];
        let free = (vec![f32::NEG_INFINITY; n * n], vec![f32::INFINITY; n * n], vec![(f32::NEG_INFINITY, f32::INFINITY); n * n]);
        let with = |roads: &[(usize, f32)]| {
            let (mut fix, mut set) = (vec![Fix::Free; n * n], vec![0.0f32; n * n]);
            for &(col, z) in roads {
                for j in 0..n {
                    fix[j * n + col] = Fix::Road;
                    set[j * n + col] = z;
                }
            }
            (fix, set)
        };
        let heights = |fix: &[Fix], set: &[f32], lo: &[f32], hi: &[f32]| (0..n * n).map(|k| raw_height(k, &natural, fix, set, lo, hi, &free.2)).collect::<Vec<f32>>();
        let (was, was_set) = with(&[(28, -20.0)]);
        let (fix, set) = with(&[(28, -20.0), (31, -9.0)]);
        let (mut lo, hi) = grade_bounds(n, &natural, &was, &was_set, free.0.clone(), free.1.clone());
        let mut up: Vec<f32> = hi.iter().map(|v| -v).collect();
        let dirty: Vec<u32> = (0..n * n).filter(|&k| fix[k] != was[k]).map(|k| k as u32).collect();
        let reach = regrade_reach(&natural, &fix, &set, &free.0, &free.1, &free.2);
        assert!(reach > 20.0, "past the deeper cutting: {reach}");
        let mut out = vec![false; n * n];
        regrade_bounds(n, &natural, 1.0, &fix, |k| if fix[k] == Fix::Road { set[k] } else { f32::NEG_INFINITY }, reach, &mut lo, &dirty, &mut out);
        regrade_bounds(n, &natural, -1.0, &fix, |k| if fix[k] == Fix::Road { -set[k] } else { f32::NEG_INFINITY }, reach, &mut up, &dirty, &mut out);
        let hi: Vec<f32> = up.iter().map(|v| -v).collect();
        let (wlo, whi) = grade_bounds(n, &natural, &fix, &set, free.0.clone(), free.1.clone());
        assert!((0..n * n).any(|k| fix[k] == Fix::Free && wlo[k] > whi[k] && wlo[k] < natural[k] - REGRADE_REACH), "the two meet, deep down");
        let (got, want) = (heights(&fix, &set, &lo, &hi), heights(&fix, &set, &wlo, &whi));
        let gap = got.iter().zip(&want).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(gap < 0.01, "off by {gap} m");
    }

    /// [r25-site2] Skipping rows that cannot change gives exactly the
    /// ground the full sweeps gave: hills, roads, pads, cuts and walls
    /// scattered over rasters of a few sizes.
    #[test]
    fn skipped_rows_grade_exactly_as_full_sweeps() {
        for (seed, n) in [(1u64, 7usize), (2, 40), (3, 97), (4, 160)] {
            let r = |k: usize, salt: u64| crate::hash::mix01(seed * 1_000_003 + k as u64, salt);
            let natural: Vec<f32> = (0..n * n).map(|k| ((k % n) as f32 * 0.37).sin() * 20.0 + ((k / n) as f32 * 0.21).cos() * 15.0 + r(k, 1) * 3.0).collect();
            let fix: Vec<Fix> = (0..n * n)
                .map(|k| match (r(k, 2) * 100.0) as u32 {
                    0..=5 => Fix::Road,
                    6..=8 => Fix::Pad,
                    9 => Fix::Cut,
                    10 => Fix::Wall,
                    11 => Fix::Quay,
                    _ => Fix::Free,
                })
                .collect();
            let set: Vec<f32> = (0..n * n).map(|k| natural[k] + (r(k, 3) - 0.5) * 12.0).collect();
            let lo: Vec<f32> = (0..n * n).map(|k| if r(k, 4) < 0.05 { natural[k] - 2.0 } else { f32::NEG_INFINITY }).collect();
            let hi: Vec<f32> = (0..n * n).map(|k| if r(k, 5) < 0.05 { natural[k] + 2.0 } else { f32::INFINITY }).collect();
            let (rl, rh) = grade_reference(n, &natural, &fix, &set, lo.clone(), hi.clone());
            let (gl, gh) = grade_bounds(n, &natural, &fix, &set, lo, hi);
            let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
            assert_eq!(bits(&gl), bits(&rl), "lo, seed {seed}, n {n}");
            assert_eq!(bits(&gh), bits(&rh), "hi, seed {seed}, n {n}");
            let changed = (0..n * n).filter(|&k| fix[k] == Fix::Free && (gl[k].is_finite() || gh[k].is_finite())).count();
            assert!(changed > 0, "the cones reached free cells");
        }
    }
}

#[cfg(any(test, feature = "probes"))]
impl Ground {
    /// [r33-edit] Tests and probes: how far this ground's heights are from
    /// `other`'s (the largest gap, and how many cells differ by more than
    /// `tol` metres or in what holds them), and whether the pads, steps,
    /// decks, retaining walls and terraces agree. None when the rasters do
    /// not match.
    pub fn gap_to(&self, other: &Ground, tol: f32) -> Option<(f32, usize, usize, bool)> {
        if self.n != other.n || self.half != other.half || self.h.len() != other.h.len() {
            return None;
        }
        let mut worst = 0.0f32;
        let mut over = 0;
        for (a, b) in self.h.iter().zip(&other.h) {
            let d = (a - b).abs();
            worst = worst.max(d);
            if d > tol {
                over += 1;
            }
        }
        let fixes = self.fix.iter().zip(&other.fix).filter(|(a, b)| a != b).count();
        let walls = |g: &Ground| g.retaining.iter().map(|r| (r.lot, r.a.x.to_bits(), r.a.y.to_bits(), r.b.x.to_bits(), r.b.y.to_bits(), r.top.to_bits())).collect::<Vec<_>>();
        let keys = |g: &Ground| g.graded.iter().map(|(l, g)| (*l, g.key())).collect::<std::collections::BTreeMap<_, _>>();
        let same = self.pads == other.pads && self.steps.len() == other.steps.len() && keys(self) == keys(other) && self.decks == other.decks && walls(self) == walls(other) && self.terraces.len() == other.terraces.len();
        Some((worst, over, fixes, same))
    }
}
