//! Parcels: cut along every road as it is built, in world-stable chunks,
//! keyed so zoning finds them again.

use super::*;

/// Every parcel is cut to a home's lot; uses that want wider lots join
/// neighbouring parcels ([`join_parcels`]).
pub const PARCEL_USE: LandUse = LandUse::Residential;

/// Parcels reach this far behind the edge of a street's or path's corridor.
pub const PARCEL_REACH: f32 = 60.0;

/// Landlocked pieces bigger than this many parcels are chopped up, so a
/// park can be painted onto backland a piece at a time.
pub(super) const BACKLAND_PARCELS: f32 = 4.0;

/// Land enclosed by the reach of the roads around it is parcelled too, up
/// to this area (m²); bigger enclosures keep their open middle.
pub(super) const ENCLOSED_FILL: f64 = 40_000.0;

/// Resolution of parcel keys, in metres.
pub(super) const KEY_UNIT: f32 = 0.25;

/// Long straight frontages are first cut across where the coordinate along
/// the road is a multiple of this, so a block's parcels do not depend on
/// where its far end is.
pub(super) const CHUNK: f32 = 96.0;

/// A parcel's identity across rebuilds: its centre and frontage edge on a
/// quarter-metre grid. Lot ids change every time the lots are rebuilt; a key
/// stays the same as long as the parcel does. A parcel reshaped by road
/// works is found again by the old centre ([`ParcelMap::find`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ParcelKey {
    pub center: (i32, i32),
    pub front: [(i32, i32); 2],
}

impl ParcelKey {
    pub fn new(center: Vec2, front: [Vec2; 2]) -> Self {
        let q = |p: Vec2| ((p.x / KEY_UNIT).round() as i32, (p.y / KEY_UNIT).round() as i32);
        Self { center: q(center), front: [q(front[0]), q(front[1])] }
    }

    pub fn center(&self) -> Vec2 {
        Vec2::new(self.center.0 as f32, self.center.1 as f32) * KEY_UNIT
    }
}

/// A piece of land along a road, cut whether or not it is zoned.
#[derive(Clone, Debug)]
pub struct Parcel {
    pub key: ParcelKey,
    /// Counter-clockwise outline.
    pub polygon: Vec<Vec2>,
    /// A point inside the outline (the centroid when that is inside).
    pub center: Vec2,
    pub front_edge: [Vec2; 2],
    pub area: f32,
    /// [waterfront] Metres of the outline on the waterline (0 inland).
    pub water_frontage: f32,
    /// Has a frontage a home may use (a street or a footpath).
    pub path_frontage: bool,
    /// Has a street frontage, which shops, industry and the rest need.
    pub street_frontage: bool,
    /// [r1-roads] (K9) Fronts a road, but its shape (a sharp inner corner,
    /// a sliver) is no lot: why it is refused, in words, is its shape, not
    /// "no street".
    pub awkward: bool,
    /// Too steep to level, or standing in the water.
    pub rough: bool,
    /// [island-lots] Why the ground is rough, in plain words (a cliff,
    /// water), for the Zone tool's refusal.
    pub rough_why: Option<&'static str>,
    /// [hillside] Steep but terraceable: homes, shops and clubs only.
    pub hillside: bool,
    /// [p1-sim] A raised road's deck passes too low over it for a storey
    /// under it, or one of its columns stands on it: nothing but a park
    /// goes here (the rebuild drops a lot like that, `World::mark_under_decks`).
    pub under_deck: bool,
    /// [r34-offroad] Fronts gravel roads or dirt tracks and no paved street
    /// (`fronts_only_tracks`): only homes, works and parks zone here.
    pub track_only: bool,
    /// Land use as built (from the master plan); None is unzoned.
    pub land_use: Option<LandUse>,
    /// The lot this parcel is part of, once zoned and built into one.
    pub lot: Option<LotId>,
}

impl Parcel {
    /// No frontage anyone may use, or rough ground: backland.
    pub fn landlocked(&self) -> bool {
        self.rough || !self.path_frontage
    }

    /// Why this parcel cannot take `lu`, or None if it can. The ruleset:
    /// parks go anywhere, backland and rough ground included (a park is
    /// reached through the park); [land-assembly] any use may be zoned on
    /// backland with no frontage (a deep yard folds it into the lot in
    /// front, see [`join_parcels`]; otherwise it is a landlocked lot that
    /// is built on only when a company on the plot in front joins it to its
    /// site); a frontage parcel for homes needs a street or path, for
    /// everything else a street; industry and civic sites are not put on
    /// scraps.
    pub fn refusal(&self, lu: LandUse) -> Option<&'static str> {
        if lu == LandUse::Park {
            return None;
        }
        if self.rough {
            return Some(self.rough_why.unwrap_or("too steep or wet to build on"));
        }
        if self.under_deck {
            return Some("a raised road runs too low over this ground (or its columns stand here): nothing can be built under it");
        }
        if self.hillside && !lu.terraces() {
            return Some("a steep hillside: only terraced homes, shops and clubs fit here");
        }
        if !self.path_frontage {
            return None;
        }
        if !lu.fronts_paths() && !self.street_frontage {
            return Some("fronts only a footpath; this use needs a street");
        }
        // [r34-offroad] Along a gravel road or dirt track: farms, cabins and
        // rural homes, works yards, campgrounds; no shops, clubs or civic halls.
        if self.track_only && !lu.fronts_tracks() {
            return Some("fronts only a gravel road or dirt track: shops, clubs and civic buildings need a paved street (pave it, or zone homes, industry or a park)");
        }
        if self.area < lu.min_parcel_area() {
            return Some("too small for this use");
        }
        None
    }

    pub fn accepts(&self, lu: LandUse) -> bool {
        self.refusal(lu).is_none()
    }

    /// [land-assembly] Whether a zone drawn as an area (a polygon, the
    /// city generator's zones) takes this parcel: as [`Parcel::accepts`],
    /// but backland only for a use whose deep lots take it in (parks too).
    /// Backland for any other use is zoned only by painting it (the Zone
    /// tool's brush), so an area zone does not fill a block's middle with
    /// landlocked lots.
    pub fn accepts_in_area(&self, lu: LandUse) -> bool {
        self.accepts(lu) && (self.path_frontage || lu == LandUse::Park || lu.takes_backland())
    }

    pub fn contains(&self, p: Vec2) -> bool {
        point_in_polygon(p, &self.polygon)
    }
}

/// The parcels of the city with a key index and a spatial grid.
#[derive(Clone, Debug, Default)]
pub struct ParcelMap {
    pub parcels: Vec<Parcel>,
    pub(super) by_key: HashMap<ParcelKey, usize>,
    pub(super) grid: Grid,
    /// Bumped every time the parcels are cut again.
    pub version: u64,
}

impl ParcelMap {
    pub fn new(parcels: Vec<Parcel>, version: u64) -> Self {
        let by_key = parcels.iter().enumerate().map(|(i, p)| (p.key, i)).collect();
        let grid = Grid::new(48.0, parcels.iter().map(|p| bounds_of(&p.polygon)));
        ParcelMap { parcels, by_key, grid, version }
    }

    pub fn len(&self) -> usize {
        self.parcels.len()
    }

    pub fn is_empty(&self) -> bool {
        self.parcels.is_empty()
    }

    /// The parcel under a point.
    pub fn at(&self, p: Vec2) -> Option<usize> {
        self.grid.in_box(p, p).into_iter().map(|i| i as usize).find(|&i| self.parcels[i].contains(p))
    }

    /// [r30-ringlots] Parcels whose bounds meet the box `lo`..`hi`.
    pub fn in_box(&self, lo: Vec2, hi: Vec2) -> Vec<usize> {
        self.grid.in_box(lo, hi).into_iter().map(|i| i as usize).collect()
    }

    /// Parcels a brush of radius `r` at `c` touches.
    pub fn in_circle(&self, c: Vec2, r: f32) -> Vec<usize> {
        self.grid
            .in_box(c - Vec2::splat(r), c + Vec2::splat(r))
            .into_iter()
            .map(|i| i as usize)
            .filter(|&i| {
                let p = &self.parcels[i];
                p.contains(c) || distance_to_outline(c, &p.polygon) <= r
            })
            .collect()
    }

    /// Parcels whose centre lies inside `poly`.
    pub fn in_polygon(&self, poly: &[Vec2]) -> Vec<usize> {
        if poly.len() < 3 {
            return Vec::new();
        }
        let (lo, hi) = bounds_of(poly);
        self.grid.in_box(lo, hi).into_iter().map(|i| i as usize).filter(|&i| point_in_polygon(self.parcels[i].center, poly)).collect()
    }

    /// The parcel a key names: the same parcel if it is still there, else
    /// the one that now holds its old centre.
    pub fn find(&self, key: &ParcelKey) -> Option<usize> {
        self.by_key.get(key).copied().or_else(|| self.at(key.center()))
    }
}

/// [waterfront] How far behind a road's corridor its parcels may reach to
/// meet the water: where a street or path runs within this of a river,
/// lake or the sea, the land between it and the water is all parcelled,
/// lots running the whole way down to the waterline.
pub const SHORE_REACH: f32 = 80.0;

/// Cut parcels along every street and path: the land within
/// [`PARCEL_REACH`] of the corridors, minus every corridor (track and
/// highway included) and the water, clipped to `clip`, each block sliced as
/// [`subdivide`] does for a home's lot. Long straight frontages are first
/// chunked at fixed world positions along the road ([`CHUNK`]), and every
/// chunk draws its own random stream from its own shape, so road works
/// elsewhere never move a parcel here: the same road gives the same
/// parcels.
///
/// With `shore_reach` ([waterfront]) the land
/// between a road and water within that reach of its corridor is
/// parcelled too, and blocks that touch the water are cut into lots that
/// run from the road the whole way to the shore (frontage-wide slices, not
/// rows a lot deep). Every parcel learns its frontage on the water.
///
/// [review] Memoised: the cut is a pure function of the roads, the water,
/// `clip` and `shore_reach`, so a call with exactly the same inputs as a
/// recent one (a zoning-only edit, the implement after its project check,
/// a check repeated while nothing changed) returns that result again
/// instead of recutting the map. The inputs are compared in full, bit for
/// bit, not by a hash.
pub fn generate_parcels_with(roads: &RoadNetwork, water: &WaterMask, clip: Option<(Vec2, Vec2)>, shore_reach: Option<f32>) -> Vec<Parcel> {
    use std::sync::{Arc, Mutex};
    /// Recent cuts kept, newest last.
    const KEEP: usize = 3;
    static RECENT: Mutex<Vec<(Vec<u64>, Arc<Vec<Parcel>>)>> = Mutex::new(Vec::new());
    let key = parcel_inputs(roads, water, clip, shore_reach);
    if let Ok(recent) = RECENT.lock() {
        if let Some((_, hit)) = recent.iter().find(|(k, _)| *k == key) {
            return (**hit).clone();
        }
    }
    let out = cut_parcels(roads, water, clip, shore_reach);
    if let Ok(mut recent) = RECENT.lock() {
        recent.retain(|(k, _)| *k != key);
        if recent.len() >= KEEP {
            recent.remove(0);
        }
        recent.push((key, Arc::new(out.clone())));
    }
    out
}

/// Every input [`cut_parcels`] reads, as words: the nodes, segments and
/// rings of the road network, the water outlines, the clip and the shore
/// reach (floats by their bits).
pub(super) fn parcel_inputs(roads: &RoadNetwork, water: &WaterMask, clip: Option<(Vec2, Vec2)>, shore_reach: Option<f32>) -> Vec<u64> {
    let f = |x: f32| x.to_bits() as u64;
    let mut k = Vec::with_capacity(4 * roads.nodes.len() + 3 * roads.segments.len() + 16);
    k.push(roads.nodes.len() as u64);
    for n in &roads.nodes {
        k.extend([f(n.pos.x), f(n.pos.y), f(n.level), n.segments.len() as u64]);
        k.extend(n.segments.iter().map(|s| s.0 as u64));
    }
    k.push(roads.segments.len() as u64);
    for s in &roads.segments {
        // Every field named, so a new one is either in the key or said not
        // to matter here. The use (`car_only`) decides whether the way
        // fronts lots, the surface how wide it is ([r38-edit] both were
        // left out: a street set to Cars only and back got no lots again).
        let &crate::roads::Segment { a, b, lanes_fwd, lanes_bwd, alive, kind, bridge, viaduct, tunnel, ring, ramp, car_only, full_headroom: _, way: _, surface } = s;
        let flags = [alive, bridge, viaduct, tunnel, ring, ramp, car_only.is_some(), car_only == Some(true)].iter().enumerate().fold(0u64, |acc, (i, &b)| acc | (b as u64) << i);
        k.extend([a.0 as u64, b.0 as u64, (lanes_fwd as u64) << 8 | lanes_bwd as u64, (surface as u64) << 8 | kind as u64, flags]);
    }
    k.push(roads.rings.len() as u64);
    for r in &roads.rings {
        k.extend([f(r.center.x), f(r.center.y), f(r.radius), r.lanes as u64]);
    }
    k.push(water.polys.len() as u64);
    for ((lo, hi), p) in &water.polys {
        k.extend([f(lo.x), f(lo.y), f(hi.x), f(hi.y)]);
        for ring in std::iter::once(p.exterior()).chain(p.interiors()) {
            k.push(ring.0.len() as u64);
            k.extend(ring.0.iter().flat_map(|c| [c.x.to_bits(), c.y.to_bits()]));
        }
    }
    match clip {
        Some((lo, hi)) => k.extend([1, f(lo.x), f(lo.y), f(hi.x), f(hi.y)]),
        None => k.push(0),
    }
    match shore_reach {
        Some(r) => k.extend([1, f(r)]),
        None => k.push(0),
    }
    k
}

/// How a cut slices its land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CutRules {
    /// [parcel-size] Mend slivers with the backland behind them, fold shore
    /// backland into the lot in front, cap parcel size (`mend_parcels`,
    /// `cap_parcel`). Off for the cut a save from before saved parcels is
    /// loaded with, so its parcels are the ones its lots were made of.
    pub mend: bool,
}

impl CutRules {
    pub const LEGACY: CutRules = CutRules { mend: false };
    pub const CURRENT: CutRules = CutRules { mend: true };
}

/// The cut itself (see [`generate_parcels_with`]), by the rules a save
/// from before saved parcels was cut with.
pub(super) fn cut_parcels(roads: &RoadNetwork, water: &WaterMask, clip: Option<(Vec2, Vec2)>, shore_reach: Option<f32>) -> Vec<Parcel> {
    match cut_region(roads, water, clip, shore_reach, None) {
        Some(region) => slice_region(region, roads, water, shore_reach, CutRules::LEGACY),
        None => Vec::new(),
    }
}

/// [stable-parcels] Chains this far (beyond their own reach) from a local
/// recut's window are left out of its region: far enough that every hole a
/// block closes round inside the window is closed by roads taken in.
pub(super) const WINDOW_MARGIN: f32 = 160.0;

/// [stable-parcels] Reach and corridor pieces this far past a local recut's
/// window are still taken in (holes the window's blocks close round).
pub(super) const PIECE_MARGIN: f32 = 160.0;

/// The land parcels are cut from: the land within [`PARCEL_REACH`] of every
/// street and path (and, with `shore_reach`, down to the water), small
/// enclosed holes filled, minus every corridor and the water, clipped to
/// `clip`. With `window` only the chains near it are taken in, so the
/// region is right inside the window (a local recut) and cheaper to make.
pub(super) fn cut_region(roads: &RoadNetwork, water: &WaterMask, clip: Option<(Vec2, Vec2)>, shore_reach: Option<f32>, window: Option<(Vec2, Vec2)>) -> Option<MultiPolygon<f64>> {
    cut_region_near(roads, water, clip, shore_reach, window, WINDOW_MARGIN, PIECE_MARGIN)
}

/// [`cut_region`] with the margins past `window` that chains
/// (`chain_margin`, beyond their own reach) and reach and corridor pieces
/// (`piece_margin`) are still taken in. [r30-ringlots] The Zone tool's
/// reason (`parcel_gaps`) needs the land inside its small window only, so
/// it takes in less (a piece far out only closes holes round a block).
fn cut_region_near(roads: &RoadNetwork, water: &WaterMask, clip: Option<(Vec2, Vec2)>, shore_reach: Option<f32>, window: Option<(Vec2, Vec2)>, chain_margin: f32, piece_margin: f32) -> Option<MultiPolygon<f64>> {
    if roads.is_empty() {
        return None;
    }
    let shore_reach = shore_reach.filter(|r| *r > PARCEL_REACH && !water.is_empty());
    let mut corridors: Vec<Polygon<f64>> = Vec::new();
    let mut reach: Vec<Polygon<f64>> = Vec::new();
    // [waterfront] The wider reach, kept only where it meets the water.
    let mut wide: Vec<Polygon<f64>> = Vec::new();
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    #[cfg(feature = "profile")]
    let _chains = crate::prof::Guard::new("cr.chains");
    for (pts, hw, ext_a, ext_b, sid) in road_chains(roads) {
        if let Some(win) = window {
            let margin = hw * 2.0 + shore_reach.unwrap_or(PARCEL_REACH) + chain_margin;
            if !boxes_overlap(bounds_of(&pts), win, margin) {
                continue;
            }
        }
        if let Some(c) = chain_corridor(&pts, hw, ext_a, ext_b) {
            corridors.push(c);
        }
        let seg = roads.segment(sid);
        // Highways, their slip roads, tunnels and track front nothing, so
        // no parcels hang off them.
        if seg.is_rail() || seg.fronts_nothing() {
            continue;
        }
        let r = hw + shore_reach.unwrap_or(PARCEL_REACH);
        for p in &pts {
            lo = lo.min(*p - Vec2::splat(r + hw));
            hi = hi.max(*p + Vec2::splat(r + hw));
        }
        reach_pieces(&pts, hw, hw + PARCEL_REACH, ext_a, ext_b, &mut reach);
        if shore_reach.is_some() {
            reach_pieces(&pts, hw, r, ext_a, ext_b, &mut wide);
        }
    }
    // [stable-parcels] A local recut needs the land near its window only:
    // the pieces of long chains far beyond it are left out (the region
    // past the window is not used, and the union is the cost).
    if let Some(win) = window {
        let near = |p: &Polygon<f64>| {
            use geo::BoundingRect;
            p.bounding_rect().is_some_and(|r| boxes_overlap((Vec2::new(r.min().x as f32, r.min().y as f32), Vec2::new(r.max().x as f32, r.max().y as f32)), win, piece_margin))
        };
        reach.retain(near);
        wide.retain(near);
        corridors.retain(near);
    }
    if reach.is_empty() {
        return None;
    }
    #[cfg(feature = "profile")]
    drop(_chains);
    // [r38-edit] The three unions side by side. (No water near: nothing of
    // the wider reach would be kept.)
    if water.near(lo, hi).is_none() {
        wide.clear();
    }
    let ((wide, corridors), mut region) = crate::par::beside(|| crate::par::beside(|| union_many(&wide), || union_many(&corridors)), || crate::prof!("cr.union", union_many(&reach)));
    #[cfg(feature = "profile")]
    let _rest = crate::prof::Guard::new("cr.rest");
    // [waterfront] Land past the usual reach that runs down to the water
    // (nothing else in the way) joins the region: between a road and the
    // shore, every metre is somebody's lot.
    if !wide.0.is_empty() {
        let mut extra = crate::prof!("cr.wide_diff", wide.difference(&region));
        if let Some(w) = crate::prof!("cr.water_near", water.near(lo, hi)) {
            extra = crate::prof!("cr.wide_water", extra.difference(&w));
        }
        // Only land that also borders the road's own reach: not the far
        // bank across the water.
        use geo::Intersects;
        let keep: Vec<Polygon<f64>> = extra.0.into_iter().filter(|p| area_f(p) >= MIN_AREA && water.touches(&from_geo(p), 1.2) && region.intersects(p)).collect();
        if !keep.is_empty() {
            region = region.union(&MultiPolygon(keep));
        }
    }
    // Ground the reach does not quite get to but that roads close round
    // (the middle of a big block) is still that block's: fill such holes,
    // or the block would be split around a speck of nobody's land.
    region = MultiPolygon(
        region
            .0
            .into_iter()
            .map(|p| {
                let keep: Vec<LineString<f64>> = p.interiors().iter().filter(|r| Polygon::new((*r).clone(), vec![]).unsigned_area() > ENCLOSED_FILL).cloned().collect();
                Polygon::new(p.exterior().clone(), keep)
            })
            .collect(),
    );
    region = crate::prof!("cr.diff", region.difference(&corridors));
    if let Some((clo, chi)) = clip {
        region = region.intersection(&MultiPolygon(vec![to_geo(&[clo, Vec2::new(chi.x, clo.y), chi, Vec2::new(clo.x, chi.y)])]));
    }
    if let Some(w) = water.near(lo, hi) {
        region = crate::prof!("cr.water", region.difference(&w));
    }
    Some(region)
}

/// Slice land (from [`cut_region`]) into parcels: each block chunked at
/// fixed world positions along its long frontages, every chunk subdivided
/// with its own random stream, backland merged or chopped.
pub(super) fn slice_region(region: MultiPolygon<f64>, roads: &RoadNetwork, water: &WaterMask, shore_reach: Option<f32>, rules: CutRules) -> Vec<Parcel> {
    let chunks: Vec<Polygon<f64>> = region.0.into_iter().filter(|b| area_f(b) >= MIN_AREA).flat_map(|b| chunk_block(b, roads)).collect();
    // [r38-edit] On a few threads: each is cut from its own shape.
    crate::par::each(&chunks, 12, |c| slice_chunk(c.clone(), roads, water, shore_reach, rules)).into_iter().flatten().collect()
}

/// One chunk of a block sliced into parcels: subdivided with its own
/// random stream (seeded from its shape, so the same chunk always gives
/// the same parcels), backland merged or chopped.
pub(super) fn slice_chunk(chunk: Polygon<f64>, roads: &RoadNetwork, water: &WaterMask, shore_reach: Option<f32>, rules: CutRules) -> Vec<Parcel> {
    let shore_reach = shore_reach.filter(|r| *r > PARCEL_REACH && !water.is_empty());
    let mut polys: Vec<Vec<Vec2>> = Vec::new();
    if area_f(&chunk) < MIN_AREA {
        return Vec::new();
    }
    let chunk = canonical(chunk);
    let mut rng = crate::rng_for(block_seed(&chunk), 5);
    let mut pieces: Vec<Vec<Vec2>> = Vec::new();
    // [waterfront] A chunk on the water that took in shore land is
    // sliced into lots running from the road to the waterline.
    // [r30-ringlots] The LEGACY cut keeps the old cut of a piece with a
    // hole (`LEGACY_HOLE_CUT`).
    let was = LEGACY_HOLE_CUT.with(|l| l.replace(!rules.mend));
    match shore_reach.and_then(|_| shore_lot_size(&chunk, water, roads)) {
        Some(size) => subdivide_sized(chunk, PARCEL_USE, size, roads, &mut rng, 0, &mut pieces),
        None => subdivide(chunk, PARCEL_USE, roads, &mut rng, 0, &mut pieces),
    }
    LEGACY_HOLE_CUT.with(|l| l.set(was));
    let pieces = merge_backland(pieces, PARCEL_USE, roads);
    if rules.mend {
        // [parcel-size] Slivers and the backland behind them mended,
        // backland on the water folded into the lot in front, and
        // nothing past the size cap.
        let mut chopped = Vec::new();
        for piece in mend_parcels(pieces, roads, water) {
            chop_backland(piece, roads, 0, &mut chopped);
        }
        for piece in chopped {
            cap_parcel(piece, water, 0, &mut polys);
        }
    } else {
        for piece in pieces {
            chop_backland(piece, roads, 0, &mut polys);
        }
    }
    let mut out = Vec::new();
    for poly in polys {
        if let Some(mut p) = parcel_of(poly, roads) {
            if !water.is_empty() {
                p.water_frontage = water.shoreline(&p.polygon).0;
            }
            out.push(p);
        }
    }
    out
}

/// [waterfront] The lot size for a chunk of land on the water: as deep
/// as the chunk runs back from its road (so one row reaches the water),
/// and wide in proportion. None for a chunk off the water, one shallow
/// enough for ordinary rows to reach it, or one with no road to measure
/// from.
pub(super) fn shore_lot_size(chunk: &Polygon<f64>, water: &WaterMask, roads: &RoadNetwork) -> Option<(f32, f32)> {
    let pts = from_geo(chunk);
    if pts.len() < 3 || !water.touches(&pts, 1.2) {
        return None;
    }
    let runs = frontage_runs(&pts, roads, true);
    let (chain, _) = runs.first()?;
    let n = pts.len();
    let &edge = chain.iter().max_by(|&&a, &&b| pts[a].distance(pts[(a + 1) % n]).total_cmp(&pts[b].distance(pts[(b + 1) % n])))?;
    let (a, b) = (pts[edge], pts[(edge + 1) % n]);
    let d = (b - a).normalize_or_zero();
    if d == Vec2::ZERO {
        return None;
    }
    let inward = Vec2::new(-d.y, d.x);
    let deep = pts.iter().map(|p| (*p - a).dot(inward)).fold(0.0f32, f32::max);
    if deep <= PARCEL_USE.lot_depth() * 1.8 {
        return None;
    }
    // One band (1.15 of the depth) takes the whole chunk.
    let ld = deep / 1.1;
    let lw = (deep * 0.38).clamp(PARCEL_USE.lot_width(), 36.0);
    Some((lw, ld))
}

/// Cut a block across every long straight frontage edge where the
/// coordinate along the edge's direction is a multiple of [`CHUNK`]. The
/// lines are fixed in the world, so the chunks away from a change keep
/// their exact shape.
pub(super) fn chunk_block(block: Polygon<f64>, roads: &RoadNetwork) -> Vec<Polygon<f64>> {
    let pts = from_geo(&block);
    let n = pts.len();
    let mut lines: Vec<(Vec2, Vec2)> = Vec::new();
    let margin = PARCEL_USE.lot_width() * 1.5;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if a.distance(b) < CHUNK * 2.0 || edge_on_road(roads, a, b, true).is_none() {
            continue;
        }
        let d = (b - a).normalize_or_zero();
        // Canonical direction, so both sides of a road agree on the lines.
        let d = if d.x < -1e-6 || (d.x.abs() <= 1e-6 && d.y < 0.0) { -d } else { d };
        let (s0, s1) = (a.dot(d).min(b.dot(d)), a.dot(d).max(b.dot(d)));
        let mut k = ((s0 + margin) / CHUNK).ceil() as i64;
        while (k as f32) * CHUNK <= s1 - margin {
            let s = k as f32 * CHUNK;
            let t = (s - a.dot(d)) / (b - a).dot(d);
            lines.push((a.lerp(b, t), d));
            k += 1;
        }
    }
    let mut pieces = vec![block];
    for (origin, normal) in lines {
        let mut next = Vec::new();
        for piece in pieces {
            let (lo, hi) = extents(&from_geo(&piece), normal);
            let at = origin.dot(normal);
            if at - lo > 1.0 && hi - at > 1.0 {
                let cut_pieces = cut(&piece, origin, normal);
                if cut_pieces.len() >= 2 {
                    next.extend(cut_pieces);
                    continue;
                }
            }
            next.push(piece);
        }
        pieces = next;
    }
    pieces
}

/// [r26-backlots] `p` cut down to `poly` (the part of it clear of a low
/// deck, `World::clip_off_decks`): its outline, centre, area and frontage
/// judged again; its key (and so its zoning) kept.
pub fn reshape_parcel(p: &mut Parcel, poly: Vec<Vec2>, roads: &RoadNetwork) {
    let poly = ccw(&poly);
    if poly.len() < 3 {
        return;
    }
    let center = inner_center(&poly);
    let home = make_lot(ZoneId::default(), PARCEL_USE, poly.clone(), center, roads);
    let street = make_lot(ZoneId::default(), LandUse::Commercial, poly.clone(), center, roads).is_some_and(|l| !l.landlocked);
    p.area = polygon_area(&poly).abs();
    p.center = center;
    if let Some(h) = &home {
        p.front_edge = h.front_edge;
    }
    p.path_frontage = home.as_ref().is_some_and(|h| !h.landlocked);
    p.street_frontage = street;
    p.track_only = fronts_only_tracks(&poly, roads);
    p.awkward = home.as_ref().is_none_or(|h| h.landlocked) && fronts_a_way(&poly, roads);
    p.under_deck = false;
    p.polygon = poly;
}

/// A parcel from an outline, with its frontage judged for homes and for
/// everything else. None when there is no road anywhere to hang it on.
pub(super) fn parcel_of(poly: Vec<Vec2>, roads: &RoadNetwork) -> Option<Parcel> {
    let poly = ccw(&poly);
    if poly.len() < 3 {
        return None;
    }
    let center = inner_center(&poly);
    let home = make_lot(ZoneId::default(), PARCEL_USE, poly.clone(), center, roads)?;
    let street = make_lot(ZoneId::default(), LandUse::Commercial, poly.clone(), center, roads).is_some_and(|l| !l.landlocked);
    Some(Parcel {
        key: ParcelKey::new(center, home.front_edge),
        area: polygon_area(&poly).abs(),
        center,
        front_edge: home.front_edge,
        path_frontage: !home.landlocked,
        street_frontage: street,
        awkward: home.landlocked && fronts_a_way(&poly, roads),
        track_only: fronts_only_tracks(&poly, roads),
        rough: false,
        rough_why: None,
        hillside: false,
        under_deck: false,
        water_frontage: 0.0,
        land_use: None,
        lot: None,
        polygon: poly,
    })
}

/// [r30-ringlots] (PT31-30) Land smaller than this (m²) or thinner than
/// [`GAP_THIN`] (m) left between parcels is a scrap, not a gap to fill.
pub const GAP_MIN_AREA: f32 = MIN_AREA * 2.0;
pub const GAP_THIN: f32 = 3.0;

/// [r30-ringlots] Pieces this far past the Zone tool's window are taken
/// into its land (`gap_land`): enough for the corridors and reach of the
/// roads round it.
const GAP_MARGIN: f32 = 40.0;

/// [r30-ringlots] (PT31-30) The Zone tool's words for open land within
/// reach of a street that has no parcel (a recut before r30 could leave
/// it): what the player can do about it. Touching a road beside it recuts
/// the land round it.
pub const GAP_RECUT: &str = "no parcels cut here yet: redraw or nudge the road beside it to recut this land";

/// [r30-ringlots] (PT31-30) The Zone tool's gaps near the pointer and the
/// water mask they were cut against, kept by the app (its tool state), not
/// in the `World`: the screen's world is a fresh copy of the sim's after
/// every batch of ticks, so a cache in it was always empty while the game
/// ran. `stamp` names the city and its cut (any change empties it all);
/// each cell's own key what shapes its land.
#[derive(Default)]
pub struct GapCache(std::sync::Mutex<GapCells>);

#[derive(Default)]
struct GapCells {
    stamp: Vec<u64>,
    water: Option<std::sync::Arc<WaterMask>>,
    cells: Vec<(Vec<u64>, Vec<ParcelGap>)>,
}

/// [r30-ringlots] Cells of gaps kept (the pointer's recent path).
const GAP_CELLS_KEPT: usize = 24;

impl GapCache {
    /// The gaps for `key` under `stamp`: kept, or `compute`d against the
    /// water mask (`water` builds it once per stamp) and kept.
    pub fn gaps(&self, stamp: &[u64], key: Vec<u64>, water: impl FnOnce() -> WaterMask, compute: impl FnOnce(&WaterMask) -> Vec<ParcelGap>) -> Vec<ParcelGap> {
        let Ok(mut c) = self.0.lock() else {
            return compute(&water());
        };
        if c.stamp != stamp {
            *c = GapCells { stamp: stamp.to_vec(), water: None, cells: Vec::new() };
        }
        if let Some(at) = c.cells.iter().position(|(k, _)| *k == key) {
            let hit = c.cells.remove(at);
            let gaps = hit.1.clone();
            c.cells.push(hit);
            return gaps;
        }
        let water = c.water.get_or_insert_with(|| std::sync::Arc::new(water())).clone();
        let gaps = compute(&water);
        if c.cells.len() >= GAP_CELLS_KEPT {
            c.cells.remove(0);
        }
        c.cells.push((key, gaps.clone()));
        gaps
    }

    /// Cells kept now.
    pub fn len(&self) -> usize {
        self.0.lock().map_or(0, |c| c.cells.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl std::fmt::Debug for GapCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GapCache({} cells)", self.len())
    }
}

/// [r30-ringlots] (PT31-30) A stretch of land within reach of a road that
/// no parcel covers, and why the cutter left it so.
#[derive(Clone, Debug, PartialEq)]
pub struct ParcelGap {
    pub outline: Vec<Vec2>,
    pub area: f32,
    pub why: &'static str,
}

/// [r30-ringlots] The words for a gap of this shape: a scrap or a strip
/// too small or thin to be a parcel, land no road edge fronts, or land
/// that would be parcels and has none ([`GAP_RECUT`]: on Harvey's saves a
/// whole cut of the same roads parcels all of it; recuts before r30 left
/// it; the inspector's debug text says so).
pub fn gap_why(piece: &Polygon<f64>, roads: &RoadNetwork) -> &'static str {
    let a = area_f(piece);
    if a < MIN_AREA {
        return "a scrap of land too small to be a parcel";
    }
    if thickness(piece) < GAP_THIN {
        return "a strip of land too thin to be a parcel";
    }
    if a < GAP_MIN_AREA {
        return "a scrap of land too small to be a parcel";
    }
    let pts = from_geo(piece);
    if frontage_runs(&pts, roads, true).is_empty() && nearest_road(roads, inner_center(&pts), true).is_none_or(|(_, _, d)| d > PARCEL_REACH * 2.0) {
        return "land no street or path reaches: land is zoned along roads";
    }
    GAP_RECUT
}

/// [r30-ringlots] (PT31-30) The land within `window` that the cut would
/// parcel (within reach of a street or path, off every corridor and the
/// water) but no outline in `covered` (the parcels, and lots) covers:
/// each piece with its area and [`gap_why`]. Pieces thinner than a metre
/// (the seams the boolean ops leave between parcels) are left out.
pub fn parcel_gaps(roads: &RoadNetwork, water: &WaterMask, clip: Option<(Vec2, Vec2)>, shore_reach: Option<f32>, covered: &[&[Vec2]], window: Option<(Vec2, Vec2)>) -> Vec<ParcelGap> {
    gap_land(roads, water, clip, shore_reach, covered, window)
        .0
        .into_iter()
        .filter(|p| area_f(p) >= 1.0 && thickness(p) >= 1.0)
        .map(|p| ParcelGap { area: area_f(&p), why: gap_why(&p, roads), outline: from_geo(&p) })
        .collect()
}

/// The land of [`parcel_gaps`] as one multipolygon.
fn gap_land(roads: &RoadNetwork, water: &WaterMask, clip: Option<(Vec2, Vec2)>, shore_reach: Option<f32>, covered: &[&[Vec2]], window: Option<(Vec2, Vec2)>) -> MultiPolygon<f64> {
    let region = match window {
        Some(_) => cut_region_near(roads, water, clip, shore_reach, window, GAP_MARGIN, GAP_MARGIN),
        None => cut_region(roads, water, clip, shore_reach, None),
    };
    let Some(region) = region else { return MultiPolygon(vec![]) };
    uncovered(region, covered, window)
}

/// `region` (within `window`) less the `covered` outlines.
fn uncovered(mut region: MultiPolygon<f64>, covered: &[&[Vec2]], window: Option<(Vec2, Vec2)>) -> MultiPolygon<f64> {
    if let Some((lo, hi)) = window {
        region = region.intersection(&MultiPolygon(vec![to_geo(&[lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)])]));
    }
    let cover = union_robust(covered.iter().copied().filter(|p| p.len() >= 3 && window.is_none_or(|(lo, hi)| boxes_overlap(bounds_of(p), (lo, hi), 1.0))));
    if cover.0.is_empty() {
        region
    } else {
        region.difference(&cover)
    }
}
