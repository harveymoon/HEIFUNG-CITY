//! Sea, lakes and rivers on the 10 m main grid.
//!
//! 1. **Water cells** come from the DEM water body mask (when fetched) and
//!    WorldCover's water class. The outline is **smoothed** ([`smooth_mask`]):
//!    the 30 m mask's stair steps become curves, no shore moved more than a
//!    30 m cell, narrow channels and spits kept as they are.
//! 2. **Sea**: cells marked ocean by the mask, or (without it) the cores of
//!    wide water (60 m or more from land, so rivers are cut off) that touch
//!    the map edge, are at least 1 ha and lie within 3 m of the geoid, grown
//!    back over the water within 70 m. Their median height is local sea
//!    level: the datum offset moves it to 0 m.
//! 3. **Rivers** are traced on the heights by flow routing ([`crate::hydro`]):
//!    over the map and the far land around it, with observed water burned
//!    in, so every river sits in its valley floor (or in the middle of the
//!    water that was seen), joins the next one at a shared point and runs
//!    downhill to the sea, a lake or the map edge. Lines are resampled every
//!    20 m. Width `7.2·Q^0.5` and depth `0.27·Q^0.39` from the mean flow
//!    (Moody & Troutman hydraulic geometry); where the water mask shows the
//!    channel, the line is centred on it and takes its width, point by
//!    point.
//! 4. The other water is split into narrow and wide (a channel is no wider
//!    than 150 m, or four times the width its river's flow makes). Narrow
//!    water a traced line runs along is **river**; the rest is **sea**
//!    when it touches the sea (estuary funnel, lagoon mouth), river when
//!    it is a wide spot (up to 10 ha) of such a channel with the line
//!    through it, a **lake**
//!    when at least 0.2 ha, else land. Only then are the lines cut: a
//!    reach ends at the first sea cell, and stops at a lake and starts
//!    again below it.
//! 5. **Dry beds**: a reach no water was seen in is `seasonal` when the
//!    climate is dry (rain under 0.4 of the evaporation demand; under 0.65
//!    for catchments below 25 km²) or when JRC surface water saw water in
//!    it only part of the time. It is carved as a shallow dry wash (width
//!    from the catchment, `2.5·A^0.4` m) and its cells stay land. Any other
//!    reach no water was seen in is kept to 12 m wide (a stream): a river
//!    really wider than that shows from space.
//!    With the map guide some stretches of a traced link are left out;
//!    [`crate::stubs`] then joins, sinks or drops the channel above each,
//!    so that no reach ends at nothing (a last sweep drops any that still
//!    does). A dry bed that ends in a marked sink narrows to 2 m.
//! 6. **Lakes**: one level each (30th percentile of the cells' heights, as
//!    Copernicus flattens lakes), a bed falling 1:12 from the shore to a
//!    depth from the area, the shore ring raised to the level + 0.3 m.
//! 7. **River surfaces** fall downstream: per reach (largest first), a
//!    180 m running median of the lowest ground across the channel, a
//!    weighted isotonic fit (lake and sea points pinned), capped 0.5 m above
//!    the ground, made monotone, never below the reach downstream at the
//!    junction. Bed = surface - depth.
//! 8. **Carving**: a parabolic channel to the bed; banks within
//!    `max(30 m, width)` of the edge kept dry (surface + 0.4 m) and no
//!    steeper than 1:2.5 from the water, blended out to the ground.
//! 9. **Coast**: sea depth `0.5 + d/60` (a 1:60 shelf) from the shore,
//!    blended into GEBCO between 200 m and 2 km out; land kept at least
//!    0.3 m above the sea (land below that is raised and counted).

use crate::hydro;
use crate::util::{components, distance_to, fit_non_increasing, median, percentile, sample_bilinear, sample_nearest, smoothstep, GeoLookup};
use crate::{ConvertOptions, Datum, Work};
use wi_fetch::FetchedArea;
use wi_site::{land_cover, Grid, GridSpec, Lake, River, RiverPoint, Site, WaterKind, SEA_FLOOR_SPACING_M};

/// Land never sits lower than this above the sea, metres.
pub const LAND_MIN_M: f32 = 0.3;
/// Rivers below this mean flow are streams in the game, m³/s.
pub const STREAM_FLOW_M3S: f32 = 2.0;
/// Water at least this far from land is a sea core, metres.
const SEA_CORE_M: f32 = 60.0;
/// Point spacing along rivers, metres.
pub const RIVER_STEP_M: f64 = 20.0;
/// A river no water was seen in is drawn no wider than this, metres: one
/// that is really 20 m or more across shows in the 10 m land cover and the
/// 30 m surface water, so where neither shows it the flow model is wrong
/// (permeable lava or karst, a stream under trees) and it is a stream.
pub const UNSEEN_MAX_WIDTH_M: f32 = 12.0;
/// A reach nothing flows into is dropped when less than this of it lies
/// inside the map, metres.
pub const MIN_REACH_M: f64 = 100.0;
/// Rain over evaporation demand below which unseen rivers are dry beds.
pub const DRY_ARIDITY: f32 = 0.4;
/// The same for catchments under [`DRY_SMALL_KM2`] (gullies dry out first).
pub const DRY_ARIDITY_SMALL: f32 = 0.65;
pub const DRY_SMALL_KM2: f32 = 25.0;

/// Channel width and depth from mean discharge (m³/s).
pub fn hydraulic_geometry(q: f32) -> (f32, f32) {
    let q = q.max(0.05);
    ((7.2 * q.powf(0.5)).max(3.0), (0.27 * q.powf(0.39)).max(0.4))
}

/// Width and depth of a dry wash from its catchment (km²).
pub fn dry_bed_geometry(area_km2: f32) -> (f32, f32) {
    let w = (2.5 * area_km2.max(0.1).powf(0.4)).clamp(4.0, 250.0);
    (w, (0.3 + 0.08 * w.sqrt()).min(1.5))
}

struct Reach {
    id: u64,
    next_down: u64,
    order: u8,
    q: f32,
    upland: f32,
    depth: f32,
    seasonal: bool,
    /// Water surface of the reach it flows into, where they meet (0 when
    /// it flows into none).
    floor: f32,
    /// Not seen from space: drawn as a stream whatever the flow model says.
    narrowed: bool,
    /// A dry bed that ends in a marked sink ([`crate::stubs`]).
    sink: bool,
    pts: Vec<(f64, f64)>,
    /// Width at each point, metres.
    width: Vec<f32>,
    surface: Vec<f32>,
}

/// A dry bed that ends in a sink narrows to this over its last
/// [`SINK_TAPER_M`], metres: the mark of a sink in the site file (a dry
/// bed is never narrower than 4 m otherwise).
pub const SINK_END_WIDTH_M: f32 = 2.0;
pub const SINK_TAPER_M: f64 = 200.0;

/// Does this river end in a marked sink? A dry bed whose last point is
/// [`SINK_END_WIDTH_M`] wide (or less) and narrower than the reach above.
pub fn ends_in_marked_sink(r: &River) -> bool {
    let Some(last) = r.points.last() else { return false };
    r.seasonal && r.points.len() >= 3 && last.width_m <= SINK_END_WIDTH_M + 0.01 && r.points[0].width_m > last.width_m + 0.5
}

/// A piece of a traced link that becomes a reach: points `[start, end)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece {
    start: usize,
    end: usize,
    /// It ends at the sea.
    at_sea: bool,
    /// It runs in seen river water (a stretch of a dry bed that holds water).
    in_water: bool,
    /// It flows straight into the next piece (dry bed meets water, or
    /// leaves it).
    joins_next: bool,
}

/// Of the points of a dry bed that lie in seen river water: those in a
/// run of at least [`MIN_REACH_M`]. Such a run becomes a reach of its own
/// with water; shorter wet spots stay part of the dry bed.
fn wet_runs(in_river_water: &[bool]) -> Vec<bool> {
    let mut wet = in_river_water.to_vec();
    let mut m = 0;
    while m < wet.len() {
        if !wet[m] {
            m += 1;
            continue;
        }
        let s = m;
        while m < wet.len() && wet[m] {
            m += 1;
        }
        if ((m - s) as f64) * RIVER_STEP_M < MIN_REACH_M {
            wet[s..m].iter_mut().for_each(|b| *b = false);
        }
    }
    wet
}

/// Cut a link into pieces of running river. `sea`: the point is in the
/// sea (the link ends at the first one); `stop`: the point is in a lake or
/// left out (a piece ends one point into it and the next begins one point
/// before its end); `wet_run`: [`wet_runs`] of a dry bed (all false for a
/// running river). Returns the pieces, whether the sea ended the link,
/// and whether the last piece runs to the end of the link.
fn cut_pieces(sea: &[bool], stop: &[bool], wet_run: &[bool]) -> (Vec<Piece>, bool, bool) {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut a: Option<usize> = None;
    let mut cur_wet = false;
    let mut ended_at_sea = false;
    for m in 0..sea.len() {
        if sea[m] {
            if let Some(s0) = a.take() {
                pieces.push(Piece { start: s0, end: m + 1, at_sea: true, in_water: cur_wet, joins_next: false });
            }
            ended_at_sea = true;
            break;
        }
        match (stop[m], a) {
            (true, Some(s0)) => {
                // One point into the lake, so the reach ends in it.
                pieces.push(Piece { start: s0, end: m + 1, at_sea: false, in_water: cur_wet, joins_next: false });
                a = None;
            }
            (false, None) => {
                a = Some(m.saturating_sub(1));
                cur_wet = wet_run[m];
            }
            (false, Some(s0)) if wet_run[m] != cur_wet && m > s0 + 1 => {
                // Dry bed meets water (or leaves it): the piece ends
                // here and the next begins at the same point.
                pieces.push(Piece { start: s0, end: m + 1, at_sea: false, in_water: cur_wet, joins_next: true });
                a = Some(m);
                cur_wet = wet_run[m];
            }
            _ => {}
        }
    }
    let to_end = a.is_some();
    if let Some(s0) = a {
        pieces.push(Piece { start: s0, end: sea.len(), at_sea: false, in_water: cur_wet, joins_next: false });
    }
    (pieces, ended_at_sea, to_end)
}

/// One traced link between the two halves of the reach building: its
/// centred line and what was decided about it as a whole.
struct Traced {
    pts: Vec<(f64, f64)>,
    widths: Vec<f32>,
    seasonal: bool,
    depth: f32,
    narrowed: bool,
}

/// Reaches that end at nothing: the last point is not at the map edge,
/// not within two cells of the sea or a lake, not on another reach (its
/// last 100 m do not count, unless it is the reach this one flows into:
/// two stubs that end at the same spot do not end on each other), and the reach is not a dry bed ending in a marked sink. The
/// same test as [`crate::quality`]'s "ending nowhere", a little stricter.
fn reaches_ending_nowhere(reaches: &[Reach], spec: GridSpec, half: f64, ends_ok: &dyn Fn(usize) -> bool) -> Vec<usize> {
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let join2 = (crate::quality::JOIN_M as f64).powi(2);
    let edge = half - crate::quality::JOIN_M as f64;
    let mut out = Vec::new();
    for (ri, r) in reaches.iter().enumerate() {
        let Some(&(x, y)) = r.pts.last() else { continue };
        if r.sink || x.abs() >= edge || y.abs() >= edge {
            continue;
        }
        let mut joined = false;
        if let Some(k) = cell_at(spec, x, y) {
            let (i, j) = (k % nx, k / nx);
            'w: for b in j.saturating_sub(2)..=(j + 2).min(ny - 1) {
                for a in i.saturating_sub(2)..=(i + 2).min(nx - 1) {
                    if ends_ok(b * nx + a) {
                        joined = true;
                        break 'w;
                    }
                }
            }
        }
        if !joined {
            joined = reaches.iter().enumerate().any(|(oi, o)| {
                let n = if o.id == r.next_down { o.pts.len() } else { o.pts.len().saturating_sub(5) };
                oi != ri && o.pts[..n].iter().any(|a| (a.0 - x).powi(2) + (a.1 - y).powi(2) <= join2)
            });
        }
        if !joined {
            out.push(ri);
        }
    }
    out
}

/// A mask blurred with a Gaussian of `sigma_m` (0..1 per cell).
fn blur_mask(spec: GridSpec, mask: &[bool], sigma_m: f32) -> Vec<f32> {
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let sigma = sigma_m / spec.spacing_m as f32;
    let r = (3.0 * sigma).ceil() as i64;
    let kern: Vec<f32> = (-r..=r).map(|d| (-(d * d) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let ksum: f32 = kern.iter().sum();
    let src: Vec<f32> = mask.iter().map(|&m| m as u8 as f32).collect();
    let mut tmp = vec![0.0f32; src.len()];
    for j in 0..ny {
        for i in 0..nx {
            let mut a = 0.0;
            for (q, w) in kern.iter().enumerate() {
                let ii = (i as i64 + q as i64 - r).clamp(0, nx as i64 - 1) as usize;
                a += w * src[j * nx + ii];
            }
            tmp[j * nx + i] = a / ksum;
        }
    }
    let mut blur = vec![0.0f32; src.len()];
    for j in 0..ny {
        for i in 0..nx {
            let mut a = 0.0;
            for (q, w) in kern.iter().enumerate() {
                let jj = (j as i64 + q as i64 - r).clamp(0, ny as i64 - 1) as usize;
                a += w * tmp[jj * nx + i];
            }
            blur[j * nx + i] = a / ksum;
        }
    }
    blur
}

/// Smooth the outline of a water mask on the 10 m grid: a Gaussian blur
/// (sigma 20 m) cut at one half turns the stair steps of a 30 m mask into
/// curves; a square corner moves about 15 m, a straight shore not at all.
/// Water and land narrower than about 60 m (creeks, canals, spits, piers)
/// are kept exactly as they are, so nothing thin is lost.
pub fn smooth_mask(spec: GridSpec, mask: &[bool]) -> Vec<bool> {
    let blur = blur_mask(spec, mask, 20.0);
    // Thick = within 30 m of a cell that is 30 m or more inside its own side.
    let thick = |inside: &[bool]| -> Vec<bool> {
        let other: Vec<bool> = inside.iter().map(|b| !b).collect();
        let depth = distance_to(spec, &other);
        let core: Vec<bool> = depth.iter().map(|&d| d >= 30.0).collect();
        distance_to(spec, &core).iter().map(|&d| d <= 30.0).collect()
    };
    let thick_water = thick(mask);
    let land: Vec<bool> = mask.iter().map(|b| !b).collect();
    let thick_land = thick(&land);
    (0..mask.len())
        .map(|k| {
            if mask[k] && !thick_water[k] {
                true
            } else if !mask[k] && !thick_land[k] {
                false
            } else {
                blur[k] >= 0.5
            }
        })
        .collect()
}

/// How far the open-coast smoothing may move a shore, metres.
pub const OPEN_COAST_MOVE_M: f32 = 40.0;

/// Stronger smoothing for the open coast. The 30 m source mask leaves
/// stair steps that [`smooth_mask`] (sigma 20 m) only rounds at the
/// corners; a wider blur (sigma 45 m) of the same mask straightens the
/// run of steps into a curve. It is taken over `base` (the result of
/// [`smooth_mask`]) only where that is safe:
/// - no further than [`OPEN_COAST_MOVE_M`] from the mask's own shore;
/// - not within 60 m of anything thin: land or water narrower than about
///   150 m (spits, tombolos, creeks, inlets, river mouths) and islands,
///   rocks and ponds under 4 ha keep the outline `base` gave them;
/// - not within 150 m of water the DEM mask calls a river (`river`).
///
/// Returns the mask and how many cells it changed against `base`.
pub fn smooth_open_coast(spec: GridSpec, mask: &[bool], base: &[bool], river: Option<&[bool]>) -> (Vec<bool>, usize) {
    let n = mask.len();
    let land: Vec<bool> = mask.iter().map(|b| !b).collect();
    if !mask.iter().any(|&m| m) || !land.iter().any(|&m| m) {
        return (base.to_vec(), 0);
    }
    let blur = blur_mask(spec, mask, 45.0);
    let to_land = distance_to(spec, &land);
    let to_water = distance_to(spec, mask);
    let mut keep = vec![false; n];
    for side in [mask, &land[..]] {
        // Thin parts (what a 75 m disc cannot reach); the slivers such a
        // disc leaves in every corner of a stair step are not "thin".
        let (_, comps) = components(spec, &crate::coast::thin(spec, side, 75.0));
        for c in comps.iter().filter(|c| c.len() >= 40) {
            for &k in c {
                keep[k] = true;
            }
        }
        let (_, comps) = components(spec, side);
        for c in comps.iter().filter(|c| c.len() < 400) {
            for &k in c {
                keep[k] = true;
            }
        }
    }
    let near_kept = distance_to(spec, &keep);
    let near_river = river.map(|r| distance_to(spec, r));
    let mut out = base.to_vec();
    let mut changed = 0;
    for k in 0..n {
        let strong = blur[k] >= 0.5;
        if strong != base[k] && to_land[k].max(to_water[k]) <= OPEN_COAST_MOVE_M && near_kept[k] > 60.0 && near_river.as_ref().is_none_or(|d| d[k] > 150.0) {
            out[k] = strong;
            changed += 1;
        }
    }
    (out, changed)
}

pub fn apply(site: &mut Site, work: &mut Work, data: &FetchedArea, opts: &ConvertOptions) -> anyhow::Result<()> {
    let spec = site.height.spec;
    let n = spec.len();
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let half = site.area.size_m / 2.0;
    let mut wbm_fixed: Option<Vec<u8>> = work.wbm.as_ref().map(|g| g.data.clone());

    // 1-2. Water cells (shore works out, outline smoothed), sea, datum.
    let mut seen_water: Vec<bool> = (0..n).map(|k| wbm_fixed.as_ref().is_some_and(|w| w[k] != 0) || site.land_cover.data[k] == land_cover::WATER).collect();
    let false_water = drop_water_on_slopes(site, data, wbm_fixed.as_ref(), &mut seen_water);
    let mut coast = crate::coast::naturalize(spec, &mut seen_water, &site.land_cover.data, wbm_fixed.as_deref(), &site.height.data, opts.coast);
    // The DEM's water classes follow: filled water is none, removed land
    // takes the class of the water it now belongs to.
    let spread_classes = |w: &mut Vec<u8>, cells: &mut dyn Iterator<Item = usize>| {
        let mut queue = std::collections::VecDeque::new();
        for k in cells {
            w[k] = 0;
            queue.push_back(k);
        }
        let mut waits = 0;
        while let Some(k) = queue.pop_front() {
            match neighbours4(k, nx, ny).map(|m| w[m]).find(|&c| c != 0) {
                Some(c) => {
                    w[k] = c;
                    waits = 0;
                }
                None => {
                    waits += 1;
                    if waits > queue.len() {
                        break;
                    }
                    queue.push_back(k);
                }
            }
        }
    };
    if let Some(w) = wbm_fixed.as_mut() {
        for (k, c) in w.iter_mut().enumerate() {
            if coast.filled[k] {
                *c = 0;
            }
        }
        spread_classes(w, &mut (0..n).filter(|&k| coast.removed[k] && !coast.filled[k]));
    }
    let base_water = smooth_mask(spec, &seen_water);
    let river_mask: Option<Vec<bool>> = wbm_fixed.as_ref().map(|w| w.iter().map(|&c| c == 3).collect());
    let (mut is_water, open_coast) = smooth_open_coast(spec, &seen_water, &base_water, river_mask.as_deref());
    drop(base_water);
    // Quay walls along the shore, softened on the smoothed outline (it is
    // the smoothing that makes them ruler-straight at 10 m).
    let softened = crate::coast::soften_straight_quays(spec, &mut is_water, &site.land_cover.data, opts.coast, &mut coast);
    if let Some(w) = wbm_fixed.as_mut() {
        spread_classes(w, &mut softened.iter().copied());
    }
    for &k in &softened {
        // (So that it is not taken for water the smoothing added.)
        seen_water[k] = true;
    }
    let is_water = is_water;
    let wbm = wbm_fixed.as_ref();
    let moved = (0..n).filter(|&k| is_water[k] != seen_water[k]).count();
    let on_edge = |k: usize| {
        let (i, j) = (k % nx, k / nx);
        i == 0 || j == 0 || i + 1 == nx || j + 1 == ny
    };
    let to_land = distance_to(spec, &is_water.iter().map(|w| !w).collect::<Vec<_>>());
    let mut sea = vec![false; n];
    match wbm {
        Some(w) => {
            for k in 0..n {
                sea[k] = is_water[k] && w[k] == 1;
            }
            // Water the smoothing added next to the sea is sea.
            for _ in 0..6 {
                let snap = sea.clone();
                for k in 0..n {
                    if is_water[k] && !seen_water[k] && !snap[k] && neighbours4(k, nx, ny).any(|m| snap[m]) {
                        sea[k] = true;
                    }
                }
            }
        }
        None => {
            // Cores of wide water (over ~120 m across) cut rivers off the
            // sea; a core touching the edge at sea level is sea, grown back
            // over the water within 70 m.
            let core: Vec<bool> = (0..n).map(|k| is_water[k] && to_land[k] >= SEA_CORE_M).collect();
            let (_, cores) = components(spec, &core);
            let mut sea_core = vec![false; n];
            for c in cores {
                let hs: Vec<f32> = c.iter().map(|&k| site.height.data[k]).collect();
                if c.len() >= 100 && c.iter().any(|&k| on_edge(k)) && median(&hs).abs() <= 3.0 {
                    for &k in &c {
                        sea_core[k] = true;
                    }
                }
            }
            let from_core = distance_to(spec, &sea_core);
            for k in 0..n {
                sea[k] = is_water[k] && from_core[k] <= SEA_CORE_M + 10.0;
            }
        }
    }
    let sea_heights: Vec<f32> = (0..n).filter(|&k| sea[k]).map(|k| site.height.data[k]).collect();
    let rest: Vec<bool> = (0..n).map(|k| is_water[k] && !sea[k]).collect();
    let (rest_label, other) = components(spec, &rest);
    work.has_sea = !sea_heights.is_empty();
    let offset = if work.has_sea { (-median(&sea_heights)).clamp(-5.0, 5.0) } else { 0.0 };
    for h in &mut site.height.data {
        *h += offset;
    }
    // Filled basins: ground blended from the land around them.
    let filled_land: Vec<bool> = (0..n).map(|k| coast.filled[k] && !is_water[k]).collect();
    crate::coast::blend_filled(spec, &filled_land, &is_water, &mut site.height.data, LAND_MIN_M + 0.2);
    if work.has_sea || coast.changed() {
        site.notes.push(coast.note(opts.coast));
    }
    if coast.changed() {
        site.height_info.cleanup.push(
            "coast: removed shore works take the sea floor of their place (shelf slope from the new shore); filled basins take a ground blended from the land around them".into(),
        );
    }
    site.height_info.cleanup.push(format!(
        "shores: outline of the water mask smoothed ({moved} cells changed, {open_coast} of them by the stronger open-coast smoothing; none further than {OPEN_COAST_MOVE_M:.0} m from the mask's shore; thin land and water, small islands and river mouths keep their shape)"
    ));
    if false_water > 0 {
        site.height_info.cleanup.push(format!(
            "water: {false_water} patches of land-cover water on slopes that 40 years of satellite pictures never saw as water (cloud and hill shadow) taken as land"
        ));
    }
    site.height_info.cleanup.push(if work.has_sea {
        format!("datum: local sea level = median of {} sea cells, offset {offset:+.2} m", sea_heights.len())
    } else {
        "datum: no sea on the map, EGM2008 0 m kept".into()
    });

    // 3. Rivers: flow routing over the map and the far land.
    let tm = site.area.projection();
    // The map guide: only when asked for and fetched, and only when the
    // map has rivers or streams here at all (an empty map says nothing).
    let guide = (opts.osm_guide && data.waterways_asked).then(|| crate::osm::Guide::build(&tm, spec, &data.waterways));
    let guide = guide.as_ref();
    let strict = guide.filter(|g| g.natural_ways > 0);
    let surf = hydro::surface(
        &tm,
        site.area.far_radius_m,
        &work.coarse,
        &work.coarse_raw,
        data,
        &hydro::MainWater { spec, water: &is_water, sea: &sea, to_land: &to_land, guide },
        -offset,
    );
    let (runoff_mm, aridity) = hydro::runoff(&data.climate);
    let inflow = hydro::inflows(&tm, &surf, &data.rivers);
    let routed = hydro::route(&surf, runoff_mm, &inflow);
    let rnx = routed.spec.nx as usize;
    let seen_at = |c: usize| {
        let (x, y) = routed.spec.pos((c % rnx) as u32, (c / rnx) as u32);
        cell_at(spec, x, y).is_some_and(|k| rest[k])
    };
    let mapped_at = |c: usize| {
        let (x, y) = routed.spec.pos((c % rnx) as u32, (c / rnx) as u32);
        cell_at(spec, x, y).is_some_and(|k| guide.is_some_and(|g| g.near_natural[k] <= 22.0))
    };
    let stream = hydro::stream_cells(&routed, &seen_at, &mapped_at);
    let links = hydro::network(&routed, &stream, half + 2.0 * hydro::ROUTE_SPACING_M, &inflow);
    if std::env::var_os("WI_DEBUG_RIVERS").is_some() {
        for f in &inflow {
            let (x, y) = routed.spec.pos((f.cell % rnx) as u32, (f.cell / rnx) as u32);
            eprintln!("inflow at ({x:.0}, {y:.0}): {:.0} km², {:.1} m³/s, order {}", f.area_km2, f.flow_m3s, f.order);
        }
        let mut top: Vec<&hydro::Link> = links.iter().collect();
        top.sort_by(|a, b| b.area_km2.total_cmp(&a.area_km2));
        for l in top.iter().take(8) {
            eprintln!(
                "link {} -> {}: {:.0} km², {:.1} m³/s, order {}, {} pts, from {:?} to {:?}",
                l.id,
                l.next_down,
                l.area_km2,
                l.flow_m3s,
                l.order,
                l.pts.len(),
                l.pts[0],
                l.pts[l.pts.len() - 1]
            );
        }
        let big = (0..routed.recv.len()).filter(|&c| routed.outlet[c]).max_by(|&a, &b| routed.area_km2[a].total_cmp(&routed.area_km2[b])).unwrap();
        let (x, y) = routed.spec.pos((big % rnx) as u32, (big / rnx) as u32);
        eprintln!("largest outlet at ({x:.0}, {y:.0}): {:.0} km²", routed.area_km2[big]);
    }
    let route_km2 = routed.order.len() as f64 * routed.spec.spacing_m * routed.spec.spacing_m / 1.0e6;
    drop(routed);
    drop(surf);

    // Lines every 20 m; how much of each lies in observed water.
    let geo = GeoLookup::new(&tm, half + 200.0);
    let occurrence = |x: f64, y: f64| {
        let (lat, lon) = geo.geo(x, y);
        let v = sample_nearest(&data.surface_water, lat, lon);
        if (0.0..=100.0).contains(&v) {
            v
        } else {
            0.0
        }
    };
    let lines: Vec<Vec<(f64, f64)>> = links.iter().map(|l| resample_line(&l.pts, RIVER_STEP_M)).collect();
    // The largest flow of a line on each piece of water, m³/s.
    let mut flow_comp = vec![0.0f32; other.len() + 1];
    for (l, pts) in links.iter().zip(&lines) {
        for &(x, y) in pts {
            if let Some(k) = cell_at(spec, x, y) {
                let c = rest_label[k] as usize;
                flow_comp[c] = flow_comp[c].max(l.flow_m3s);
            }
        }
    }
    drop(other);

    // 4. Classify the other water. First split it into wide and narrow
    // water: a river channel is narrow (no wider than 150 m, or four times
    // what the flow of the river on it makes: a big river is wide), a
    // lake, a lagoon or the funnel of an estuary is not, also when a
    // river runs through it. Wide = the water within half that width of a
    // cell that is at least half that width from land.
    let wide_m: Vec<f32> = flow_comp.iter().map(|&q| (4.0 * hydraulic_geometry(q).0).clamp(150.0, 800.0)).collect();
    let core: Vec<bool> = (0..n).map(|k| rest[k] && to_land[k] >= wide_m[rest_label[k] as usize] / 2.0).collect();
    let from_core = distance_to(spec, &core);
    let narrow: Vec<bool> = (0..n).map(|k| rest[k] && from_core[k] > wide_m[rest_label[k] as usize] / 2.0 + spec.spacing_m as f32).collect();
    let (narrow_label, narrow_comps) = components(spec, &narrow);
    let mut on_comp = vec![0u32; narrow_comps.len() + 1];
    for pts in &lines {
        for &(x, y) in pts {
            if let Some(k) = cell_at(spec, x, y) {
                on_comp[narrow_label[k] as usize] += 1;
            }
        }
    }
    let mut kind = vec![WaterKind::Land as u8; n];
    let mut mask_river = vec![false; n];
    let mut lake_comps = Vec::new();
    let mut ponds = 0usize;
    let mut joined_sea = 0usize;
    let mut estuary_river = 0usize;
    let mut river_lakes = 0usize;
    // Narrow water a traced line runs along is river.
    for (ci, comp) in narrow_comps.iter().enumerate() {
        let along_m = on_comp[ci + 1] as f64 * RIVER_STEP_M;
        let area_m2 = comp.len() as f64 * spec.spacing_m * spec.spacing_m;
        if along_m >= 150.0 && along_m * along_m >= 2.0 * area_m2 {
            for &k in comp {
                mask_river[k] = true;
            }
        }
    }
    // The rest (wide water, and narrow water no river runs along): sea
    // when it touches the sea (estuary, lagoon mouth), else a lake.
    let still: Vec<bool> = (0..n).map(|k| rest[k] && !mask_river[k]).collect();
    let (still_label, still_comps) = components(spec, &still);
    let channel = mask_river.clone();
    let mut on_still = vec![0u32; still_comps.len() + 1];
    // [r30-water] The largest flow of a line through each piece, m³/s.
    let mut flow_still = vec![0.0f32; still_comps.len() + 1];
    for (l, pts) in links.iter().zip(&lines) {
        for &(x, y) in pts {
            if let Some(k) = cell_at(spec, x, y) {
                on_still[still_label[k] as usize] += 1;
                let c = still_label[k] as usize;
                flow_still[c] = flow_still[c].max(l.flow_m3s);
            }
        }
    }
    for (ci, comp) in still_comps.into_iter().enumerate() {
        // Metres of mapped river along this water.
        let along_map_m = guide.map_or(0.0, |g| comp.iter().filter(|&&k| g.near_river[k] <= 5.0).count() as f64 * spec.spacing_m);
        let area_m2 = comp.len() as f64 * spec.spacing_m * spec.spacing_m;
        let touches_sea = comp.iter().any(|&k| neighbours4(k, nx, ny).any(|m| sea[m]));
        if touches_sea && along_map_m >= 300.0 && area_m2 <= along_map_m * 400.0 && on_still[ci + 1] as f64 * RIVER_STEP_M >= 100.0 {
            // A tidal river the map draws as a river: it stays river.
            for &k in &comp {
                mask_river[k] = true;
            }
            estuary_river += comp.len();
        } else if touches_sea {
            for &k in &comp {
                sea[k] = true;
            }
            joined_sea += comp.len();
        } else if river_water(along_map_m, on_still[ci + 1] as f64 * RIVER_STEP_M, comp.iter().any(|&k| on_border(k, nx, ny)), flow_still[ci + 1]) {
            // [r30-water] (PT31-20) A river's own water, not a lake: a
            // mapped river runs through it, or a river runs into it and it
            // runs off the map (a tidal river whose sea is past the edge:
            // the Potomac at Washington was a lake). Its lines are centred
            // on it and take its width below.
            for &k in &comp {
                mask_river[k] = true;
            }
            river_lakes += comp.len();
        } else if comp.len() <= 1000 && on_still[ci + 1] as f64 * RIVER_STEP_M >= 100.0 && comp.iter().any(|&k| neighbours4(k, nx, ny).any(|m| channel[m])) {
            // A wide spot (a basin, a pool; up to 10 ha) of a river channel
            // that was seen, with the line through it, stays river.
            for &k in &comp {
                mask_river[k] = true;
            }
        } else if comp.len() >= 20 {
            lake_comps.push(comp);
        } else {
            ponds += 1;
        }
    }
    for k in 0..n {
        if sea[k] {
            kind[k] = WaterKind::Sea as u8;
        }
    }
    let mut in_lake = vec![false; n];
    for c in &lake_comps {
        for &k in c {
            in_lake[k] = true;
        }
    }

    // Reaches: each link centred on its channel, then cut where the sea
    // (now with its estuaries) or a lake begins.
    let mut reaches: Vec<Reach> = Vec::new();
    let mut snapped = (0usize, 0usize);
    // Extra pieces (below a lake, a left-out stretch, where a dry bed meets
    // water) get ids above every link id (link ids are not 1..=len: links
    // of one cell are skipped).
    let mut next_id = links.iter().map(|l| l.id).max().unwrap_or(0);
    let mut dry_reaches = 0usize;
    let mut unseen_narrowed = 0usize;
    let mut starts_late: Vec<u64> = Vec::new();
    let mut dropped_m = 0.0f64;
    let mut mapped_links = 0usize;
    // Links another link flows into (they are kept however short).
    let mut fed: Vec<u64> = links.iter().map(|l| l.next_down).filter(|&d| d != 0).collect();
    fed.sort_unstable();
    // First every link's line and what the map guide leaves out of it;
    // then no channel may be left ending at a left-out stretch
    // ([`crate::stubs`]); then the reaches.
    let mut traced: Vec<Traced> = Vec::with_capacity(links.len());
    let mut stub_links: Vec<crate::stubs::StubLink> = Vec::with_capacity(links.len());
    for (l, pts) in links.iter().zip(lines) {
        let wet = pts.iter().filter(|&&(x, y)| cell_at(spec, x, y).is_some_and(|k| rest[k]) || occurrence(x, y) >= 50.0).count();
        let sometimes = pts.iter().filter(|&&(x, y)| (5.0..50.0).contains(&occurrence(x, y))).count();
        let seen = wet * 10 >= pts.len() * 3;
        // How much of the line the map guide knows, and as what.
        let on_map = |f: &dyn Fn(&crate::osm::Guide, usize) -> bool| guide.map_or(0, |g| pts.iter().filter(|&&(x, y)| cell_at(spec, x, y).is_some_and(|k| f(g, k))).count());
        let on_line = crate::osm::ON_LINE_M;
        let mapped = on_map(&|g, k| g.near_natural[k] <= on_line) * 2 >= pts.len().max(1);
        let mapped_river = mapped && on_map(&|g, k| g.near_river[k] <= on_line) * 2 >= pts.len();
        let mapped_dry = mapped && on_map(&|g, k| g.near_intermittent[k] <= on_line) * 2 >= pts.len();
        mapped_links += mapped as usize;
        let seasonal = !seen && (aridity < DRY_ARIDITY || (aridity < DRY_ARIDITY_SMALL && l.area_km2 < DRY_SMALL_KM2) || sometimes * 10 >= pts.len() * 3 || mapped_dry);
        let unseen_max = if mapped_river { crate::osm::MAPPED_RIVER_MAX_WIDTH_M } else { UNSEEN_MAX_WIDTH_M };
        let (mut width, depth) = hydraulic_geometry(l.flow_m3s);
        let mut depth = depth;
        let mut narrowed = false;
        if seasonal {
            let (w, d) = dry_bed_geometry(l.area_km2);
            width = width.max(w);
            depth = d;
        } else if !seen && width > unseen_max {
            width = unseen_max;
            depth = depth.min(0.8);
            narrowed = !mapped_river;
            unseen_narrowed += 1;
        }
        let (pts, widths) = match centre_on_mask(spec, &mask_river, &pts, width) {
            Some((p, w, hit)) => {
                snapped.0 += hit;
                snapped.1 += p.len();
                (p, w)
            }
            None => {
                snapped.1 += pts.len();
                let w = vec![width; pts.len()];
                (pts, w)
            }
        };
        // With the map guide: stretches that are not a river. No water was
        // seen there, the map has no river or stream within 60 m, and the
        // ground is flat, built-up, or the line follows a mapped canal,
        // drain or ditch. Runs under 300 m stay (a gap in the map, a road).
        let mut gap = vec![false; pts.len()];
        if let Some(g) = strict {
            let hs: Vec<f32> = pts.iter().map(|&(x, y)| site.height.sample(x, y)).collect();
            for m in 0..pts.len() {
                let (x, y) = pts[m];
                let Some(k) = cell_at(spec, x, y) else { continue };
                if rest[k] || sea[k] || occurrence(x, y) >= 25.0 || g.near_natural[k] <= 60.0 {
                    continue;
                }
                let (a, b) = (m.saturating_sub(15), (m + 15).min(pts.len() - 1));
                let run = (b - a) as f32 * RIVER_STEP_M as f32;
                let flat = run >= 200.0 && (hs[a] - hs[b]).abs() / run < crate::osm::FLAT_FALL;
                gap[m] = flat || g.near_artificial[k] <= 30.0 || site.land_cover.data[k] == land_cover::BUILT_UP;
            }
            let mut m = 0;
            while m < gap.len() {
                if !gap[m] {
                    m += 1;
                    continue;
                }
                let s = m;
                while m < gap.len() && gap[m] {
                    m += 1;
                }
                let len = (m - s) as f64 * RIVER_STEP_M;
                if len < crate::osm::DROP_RUN_M {
                    gap[s..m].iter_mut().for_each(|b| *b = false);
                }
            }
        }
        // For the stub step: what each point is, and whether it lies along
        // a mapped canal, drain or ditch.
        let mut in_sea = false;
        let class: Vec<crate::stubs::Pt> = pts
            .iter()
            .zip(&gap)
            .map(|(&(x, y), &g)| {
                let c = cell_at(spec, x, y);
                in_sea |= c.is_some_and(|k| sea[k]);
                if in_sea || c.is_some_and(|k| in_lake[k]) {
                    crate::stubs::Pt::End
                } else if g {
                    crate::stubs::Pt::Gap
                } else {
                    crate::stubs::Pt::Keep
                }
            })
            .collect();
        let drain: Vec<bool> = pts.iter().map(|&(x, y)| cell_at(spec, x, y).is_some_and(|k| strict.is_some_and(|g| g.near_artificial[k] <= 30.0))).collect();
        // A sink is for dry beds of a dry climate (not for a bed that is
        // dry only because the map says intermittent).
        let dry = seasonal && aridity < DRY_ARIDITY_SMALL;
        stub_links.push(crate::stubs::StubLink { id: l.id, next_down: l.next_down, pts: class, drain, dry });
        traced.push(Traced { pts, widths, seasonal, depth, narrowed });
    }
    let stub_plan = crate::stubs::resolve(&stub_links, RIVER_STEP_M);
    drop(stub_links);
    dropped_m += stub_plan.left_out_m;
    for ((l, t), (gap, sink)) in links.iter().zip(traced).zip(stub_plan.gap.iter().zip(&stub_plan.sink)) {
        let Traced { pts, widths, seasonal, depth, narrowed } = t;
        // A dry bed does not hold water: where a seasonal link runs in seen
        // river water for 100 m or more, that stretch is its own reach
        // with water (shorter wet spots stay part of the dry bed and are
        // carved dry).
        let cells: Vec<Option<usize>> = pts.iter().map(|&(x, y)| cell_at(spec, x, y)).collect();
        let wet_run = if seasonal { wet_runs(&cells.iter().map(|c| c.is_some_and(|k| mask_river[k])).collect::<Vec<_>>()) } else { vec![false; pts.len()] };
        let wet_depth = hydraulic_geometry(l.flow_m3s).1;
        // Cut into pieces of running river, ended by the sea, a lake or a
        // left-out stretch.
        let in_sea: Vec<bool> = cells.iter().map(|c| c.is_some_and(|k| sea[k])).collect();
        let stop: Vec<bool> = cells.iter().zip(gap).map(|(c, &g)| g || c.is_some_and(|k| in_lake[k])).collect();
        let (pieces, ended_at_sea, to_end) = cut_pieces(&in_sea, &stop, &wet_run);
        // The link ends in a left-out stretch: what is above it ends there.
        let ends_in_gap = !to_end && !ended_at_sea && gap.last() == Some(&true);
        let count = pieces.len();
        // (piece, index of its reach, flows straight into the next piece)
        let mut made: Vec<(usize, usize, bool)> = Vec::new();
        for (pi, Piece { start: s0, end: s1, at_sea, in_water, joins_next }) in pieces.into_iter().enumerate() {
            if s1 - s0 < 3 && !joins_next && made.last().is_none_or(|p| !p.2) {
                continue;
            }
            if s1 - s0 < 2 {
                continue;
            }
            let seasonal = seasonal && !in_water;
            let depth = if in_water { wet_depth } else { depth };
            // A dry bed that ends in a marked sink (it ends at a left-out
            // stretch, or where the link below is left out).
            let is_sink = seasonal && sink[s1 - 1];
            // What is left between or beside left-out stretches, under
            // 400 m: not a river on its own.
            if (gap[s0] || gap[s1 - 1]) && !is_sink && ((s1 - s0) as f64) * RIVER_STEP_M < 400.0 {
                dropped_m += (s1 - s0) as f64 * RIVER_STEP_M;
                continue;
            }
            // A stub: a stream from the far land that only clips the map
            // (under 100 m inside it) with nothing flowing into it.
            let in_map = pts[s0..s1].iter().filter(|p| p.0.abs() < half && p.1.abs() < half).count();
            if (in_map as f64) * RIVER_STEP_M < MIN_REACH_M && (pi != 0 || fed.binary_search(&l.id).is_err()) {
                continue;
            }
            let id = if pi == 0 {
                l.id
            } else {
                next_id += 1;
                next_id
            };
            let last = pi + 1 == count;
            if pi == 0 && s0 > 1 {
                // The link begins in a lake: what flows into it ends there.
                starts_late.push(l.id);
            }
            dry_reaches += seasonal as usize;
            made.push((pi, reaches.len(), joins_next));
            reaches.push(Reach {
                id,
                next_down: if last && !at_sea && !ended_at_sea && !ends_in_gap && !is_sink { l.next_down } else { 0 },
                order: l.order,
                q: l.flow_m3s,
                upland: l.area_km2,
                depth,
                seasonal,
                narrowed,
                sink: is_sink,
                floor: 0.0,
                surface: vec![0.0; s1 - s0],
                width: {
                    let mut w = widths[s0..s1].to_vec();
                    if is_sink {
                        // The wash runs out: it narrows to its end.
                        let n = w.len();
                        let taper = ((SINK_TAPER_M / RIVER_STEP_M) as usize).min(n - 1).max(1);
                        for q in 0..=taper {
                            let t = q as f32 / taper as f32;
                            let m = n - 1 - q;
                            w[m] = w[m].min(SINK_END_WIDTH_M + (w[m] - SINK_END_WIDTH_M).max(0.0) * t);
                        }
                    }
                    w
                },
                pts: pts[s0..s1].to_vec(),
            });
        }
        // Pieces split where a dry bed meets water flow into each other.
        for w in made.windows(2) {
            if w[0].2 && w[1].0 == w[0].0 + 1 {
                reaches[w[0].1].next_down = reaches[w[1].1].id;
            }
        }
    }
    // A link below a dropped piece keeps a next_down nobody has: clear those.
    {
        let mut ids: Vec<u64> = reaches.iter().map(|r| r.id).collect();
        ids.sort_unstable();
        for r in &mut reaches {
            if r.next_down != 0 && (ids.binary_search(&r.next_down).is_err() || starts_late.contains(&r.next_down)) {
                r.next_down = 0;
            }
        }
    }

    // The last word: whatever the steps above left, no reach may end at
    // nothing. One that does is dropped, and then whatever ended on it.
    let mut swept = (0usize, 0.0f64);
    loop {
        let nowhere = reaches_ending_nowhere(&reaches, spec, half, &|k| sea[k] || in_lake[k]);
        if nowhere.is_empty() {
            break;
        }
        for &ri in nowhere.iter().rev() {
            let r = reaches.remove(ri);
            dry_reaches -= r.seasonal as usize;
            swept.0 += 1;
            swept.1 += (r.pts.len() - 1) as f64 * RIVER_STEP_M;
        }
        let mut ids: Vec<u64> = reaches.iter().map(|r| r.id).collect();
        ids.sort_unstable();
        for r in &mut reaches {
            if r.next_down != 0 && ids.binary_search(&r.next_down).is_err() {
                r.next_down = 0;
            }
        }
    }
    let sink_reaches = reaches.iter().filter(|r| r.sink).count();

    // River field: nearest reach point per cell within the bank reach.
    let mut fd = vec![f32::INFINITY; n];
    let mut fr = vec![u32::MAX; n];
    let mut fp = vec![0.0f32; n];
    for (ri, r) in reaches.iter().enumerate() {
        for s in 0..r.pts.len() - 1 {
            let (a, b) = (r.pts[s], r.pts[s + 1]);
            let w = r.width[s].max(r.width[s + 1]);
            let reach = w as f64 / 2.0 + bank_m(w) as f64;
            let (i0, j0) = grid_index_floor(spec, a.0.min(b.0) - reach, a.1.min(b.1) - reach);
            let (i1, j1) = grid_index_floor(spec, a.0.max(b.0) + reach, a.1.max(b.1) + reach);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len2 = (dx * dx + dy * dy).max(1e-9);
            for j in j0..=(j1 + 1).min(ny as i64 - 1) {
                for i in i0..=(i1 + 1).min(nx as i64 - 1) {
                    let (px, py) = spec.pos(i as u32, j as u32);
                    let u = (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0);
                    let (cx, cy) = (a.0 + u * dx, a.1 + u * dy);
                    let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                    let k = j as usize * nx + i as usize;
                    if d <= reach && (d as f32) < fd[k] {
                        fd[k] = d as f32;
                        fr[k] = ri as u32;
                        fp[k] = (s as f64 + u) as f32;
                    }
                }
            }
        }
    }
    // River water beyond the banks of its line (side arms, wide spots):
    // the nearest reach point through the water.
    {
        let mut queue: std::collections::VecDeque<usize> = (0..n).filter(|&k| mask_river[k] && fr[k] != u32::MAX).collect();
        while let Some(k) = queue.pop_front() {
            for m in neighbours4(k, nx, ny) {
                if mask_river[m] && fr[m] == u32::MAX {
                    fr[m] = fr[k];
                    fp[m] = fp[k];
                    queue.push_back(m);
                }
            }
        }
    }

    // 6. Lakes.
    let shore = distance_to(spec, &in_lake.iter().map(|b| !b).collect::<Vec<_>>());
    let src = if work.wbm.is_some() { "copernicus-glo30" } else { "esa-worldcover" };
    for (li, comp) in lake_comps.iter().enumerate() {
        let id = li as u16 + 1;
        let hs: Vec<f32> = comp.iter().map(|&k| site.height.data[k]).collect();
        let level = percentile(&hs, 0.3).max(0.0);
        let area = comp.len() as f32 * (spec.spacing_m * spec.spacing_m) as f32;
        let maxd = (3.0 + 8.0 * (1.0 + area / 1e6).log10()).clamp(2.0, 40.0);
        let mut deepest = 0.0f32;
        for &k in comp {
            let depth = (0.3 + (shore[k] - spec.spacing_m as f32 / 2.0).max(0.0) * 0.08).min(maxd);
            deepest = deepest.max(depth);
            site.height.data[k] = level - depth;
            kind[k] = WaterKind::Lake as u8;
            site.lake_id.data[k] = id;
        }
        for &k in comp {
            let (i, j) = (k % nx, k / nx);
            for b in j.saturating_sub(1)..=(j + 1).min(ny - 1) {
                for a in i.saturating_sub(1)..=(i + 1).min(nx - 1) {
                    let m = b * nx + a;
                    if !is_water[m] {
                        site.height.data[m] = site.height.data[m].max(level + LAND_MIN_M);
                    }
                }
            }
        }
        site.lakes.push(Lake { id, level_m: level, area_m2: area, max_depth_m: deepest, source: src.into() });
    }

    // 7. River surfaces, largest first so a tributary meets a fitted river.
    let mut order: Vec<usize> = (0..reaches.len()).collect();
    // (Pieces of one link have the same catchment: the later, downstream
    // piece first.)
    order.sort_by(|&a, &b| reaches[b].upland.total_cmp(&reaches[a].upland).then(b.cmp(&a)));
    let mut done = vec![false; reaches.len()];
    for &ri in &order {
        let r = &reaches[ri];
        let mut obs = Vec::with_capacity(r.pts.len());
        let mut wt = Vec::with_capacity(r.pts.len());
        for m in 0..r.pts.len() {
            let (x, y) = r.pts[m];
            let (a, b) = (r.pts[m.saturating_sub(1)], r.pts[(m + 1).min(r.pts.len() - 1)]);
            let (tx, ty) = (b.0 - a.0, b.1 - a.1);
            let l = (tx * tx + ty * ty).sqrt().max(1e-9);
            let (nxv, nyv) = (-ty / l, tx / l);
            let off = r.width[m] as f64 / 2.0;
            let mut g = f32::INFINITY;
            for s in [-1.0, 0.0, 1.0] {
                g = g.min(site.height.sample(x + nxv * off * s, y + nyv * off * s));
            }
            let (o, w) = match cell_at(spec, x, y) {
                Some(k) if sea[k] => (0.0, 50.0),
                Some(k) if site.lake_id.data[k] != 0 => (site.lakes[site.lake_id.data[k] as usize - 1].level_m, 50.0),
                _ => (g, 1.0),
            };
            obs.push(o);
            wt.push(w);
        }
        let smooth: Vec<f32> = (0..obs.len()).map(|m| if wt[m] > 1.0 { obs[m] } else { median(&obs[m.saturating_sub(4)..(m + 5).min(obs.len())]) }).collect();
        let fit = fit_non_increasing(&smooth, &wt);
        let mut s: Vec<f32> = Vec::with_capacity(fit.len());
        for m in 0..fit.len() {
            let t = if wt[m] > 1.0 { smooth[m] } else { fit[m].min(smooth[m] + 0.5) };
            s.push(if m == 0 { t } else { t.min(s[m - 1]) }.max(0.0));
        }
        // Junction with the reach downstream.
        let last = *r.pts.last().unwrap();
        let mut floor = 0.0f32;
        if r.next_down != 0 {
            for (oi, o) in reaches.iter().enumerate() {
                if done[oi] && o.id == r.next_down {
                    let (mut best, mut bs) = (f64::INFINITY, 0.0);
                    for (m, p) in o.pts.iter().enumerate() {
                        let d = (p.0 - last.0).powi(2) + (p.1 - last.1).powi(2);
                        if d < best {
                            best = d;
                            bs = o.surface[m];
                        }
                    }
                    if best < 200.0 * 200.0 {
                        floor = floor.max(bs);
                    }
                }
            }
        }
        for v in &mut s {
            *v = v.max(floor);
        }
        reaches[ri].surface = s;
        reaches[ri].floor = floor;
        done[ri] = true;
    }

    // 8. Carve.
    let mut river_cells = 0usize;
    let mut dry_mask_cells = 0usize;
    for k in 0..n {
        let ri = fr[k];
        if ri == u32::MAX || sea[k] || in_lake[k] {
            if mask_river[k] && !sea[k] {
                // River water no line reaches (should not happen): keep it wet.
                site.height.data[k] -= 0.5;
                kind[k] = WaterKind::River as u8;
                river_cells += 1;
            }
            continue;
        }
        let r = &reaches[ri as usize];
        let p = fp[k];
        let m = (p.floor() as usize).min(r.pts.len() - 1);
        let m1 = (m + 1).min(r.pts.len() - 1);
        let t = p - m as f32;
        let s = r.surface[m] + (r.surface[m1] - r.surface[m]) * t;
        let bed = s - r.depth;
        let half_w = (r.width[m] + (r.width[m1] - r.width[m]) * t) / 2.0;
        let d = fd[k];
        let h = &mut site.height.data[k];
        if mask_river[k] && !r.seasonal {
            // Real river water: wet whatever the line's own width says.
            let u = (d / half_w).min(1.0);
            *h = h.min(if d <= half_w { bed + (s - 0.15 - bed) * u * u } else { s - 0.5 * r.depth });
            kind[k] = WaterKind::River as u8;
            river_cells += 1;
        } else if r.seasonal {
            // A dry wash: a shallow flat-bottomed bed, no water. (Water
            // seen for under 100 m along a dry bed is carved dry with it:
            // a seasonal reach never owns water cells.)
            dry_mask_cells += mask_river[k] as usize;
            if d <= half_w {
                let u = d / half_w;
                *h = h.min(bed + r.depth * u * u * u * u).max(LAND_MIN_M);
            }
        } else if d <= half_w {
            let u = d / half_w;
            *h = h.min(bed + (s - 0.15 - bed) * u * u);
            kind[k] = WaterKind::River as u8;
            river_cells += 1;
        } else {
            let target = h.clamp(s + 0.4, s + 0.4 + (d - half_w) * 0.4);
            let w = smoothstep(half_w + bank_m(2.0 * half_w), half_w, d);
            *h += (target - *h) * w;
        }
    }

    // 9. Coast and sea floor.
    if work.has_sea {
        let geo = GeoLookup::new(&tm, half + 100.0);
        let from_shore = distance_to(spec, &sea.iter().map(|s| !s).collect::<Vec<_>>());
        for k in 0..n {
            if !sea[k] {
                continue;
            }
            let (x, y) = spec.pos((k % nx) as u32, (k / nx) as u32);
            let d = (from_shore[k] - spec.spacing_m as f32 / 2.0).max(0.0);
            let shelf = 0.5 + d / 60.0;
            let (lat, lon) = geo.geo(x, y);
            let g = sample_bilinear(&data.bathymetry, lat, lon);
            let deep = if g.is_finite() { (-g).max(1.0) } else { shelf.min(20.0 + d / 400.0) };
            let w = smoothstep(200.0, 2000.0, d);
            site.height.data[k] = -((shelf * (1.0 - w) + deep * w).max(0.5));
        }
        site.height_info.cleanup.push("coast: 1:60 shelf from the shore, blended into GEBCO 200 m - 2 km out".into());
    }
    let mut raised = 0usize;
    for (h, &w) in site.height.data.iter_mut().zip(&kind) {
        if w == WaterKind::Land as u8 && *h < LAND_MIN_M {
            raised += 1;
            *h = LAND_MIN_M;
        }
    }
    site.water.data = kind;
    site.height_info
        .cleanup
        .push(format!("lakes: {} flattened to one level each ({ponds} ponds under 0.2 ha left as land); {joined_sea} cells of estuary water joined to the sea", site.lakes.len()));
    site.height_info.cleanup.push(format!(
        "rivers: flow routing over {route_km2:.0} km² of land ({} rivers entering from outside via HydroRIVERS), runoff {runoff_mm:.0} mm/yr, aridity {aridity:.2}; {} reaches ({dry_reaches} dry beds, {unseen_narrowed} links not seen from space kept to {UNSEEN_MAX_WIDTH_M} m), beds falling downstream ({river_cells} river cells; {dry_mask_cells} cells of water seen along dry beds for under 100 m left dry); {} of {} line points centred on the water mask's channel",
        inflow.len(),
        reaches.len(),
        snapped.0,
        snapped.1
    ));
    site.notes.push(match (guide, opts.osm_guide) {
        (Some(g), _) => format!(
            "rivers: traced on the heights with OpenStreetMap waterways as a guide ({} mapped rivers and streams, {} canals, drains and ditches in the area; the lines themselves are not in this file): {mapped_links} traced channels follow a mapped river or stream; {:.1} km of traced channel left out where no water was seen and the map shows no river (flat or built-up ground, or along a mapped canal, drain or ditch); no river is left ending there: {} such stretches ({:.1} km) put back to join the channel above to its course below, {sink_reaches} dry beds end in a marked sink, {} stubs ({:.1} km) dropped; {estuary_river} cells of tidal river kept as river; {river_lakes} cells of wide water a river runs through kept as river{}",
            g.natural_ways,
            g.artificial_ways,
            dropped_m / 1000.0,
            stub_plan.joined,
            stub_plan.joined_m / 1000.0,
            stub_plan.dropped + swept.0,
            (stub_plan.dropped_m + swept.1) / 1000.0,
            if strict.is_none() { "; the map has no rivers here, so nothing was left out on its word" } else { "" }
        ),
        (None, true) => "rivers: traced on the heights and the water seen from space; OpenStreetMap waterways were not available for this area".into(),
        (None, false) => "rivers: traced on the heights and the water seen from space; OpenStreetMap waterways not used (setting)".into(),
    });
    if raised > 0 {
        let land = site.water.data.iter().filter(|&&w| w == WaterKind::Land as u8).count().max(1);
        site.notes.push(format!("{raised} land cells ({:.2}%) lay below {LAND_MIN_M} m (low coast, polders) and was raised to it", raised as f64 * 100.0 / land as f64));
    }

    if !data.bathymetry.is_empty() {
        let sf = GridSpec::centered(site.area.size_m + 4000.0, SEA_FLOOR_SPACING_M);
        let geo = GeoLookup::new(&tm, half + 2100.0);
        let mut g = Grid::filled(sf, 0.0f32);
        for j in 0..sf.ny {
            for i in 0..sf.nx {
                let (x, y) = sf.pos(i, j);
                let (lat, lon) = geo.geo(x, y);
                let v = sample_bilinear(&data.bathymetry, lat, lon);
                g.set(i, j, if v.is_finite() { (-v).max(0.0) } else { 0.0 });
            }
        }
        site.sea_floor = Some(g);
    }

    // Rivers into the site.
    let mut total_offset = offset;
    for r in &reaches {
        site.rivers.push(River {
            source_id: r.id,
            stream: r.q < STREAM_FLOW_M3S || r.narrowed,
            order: r.order,
            mean_flow_m3s: r.q,
            upstream_area_km2: r.upland,
            points: r
                .pts
                .iter()
                .zip(&r.surface)
                .zip(&r.width)
                .map(|((&(x, y), &s), &w)| {
                    let bed = s - r.depth;
                    if r.seasonal {
                        // Dry: no water above the bed. Where a dry bed
                        // meets running water its bed is not below that
                        // water (nothing rises going downstream).
                        let bed = bed.max(LAND_MIN_M).max(r.floor);
                        RiverPoint { x: x as f32, y: y as f32, width_m: w, surface_m: bed, bed_m: bed }
                    } else {
                        RiverPoint { x: x as f32, y: y as f32, width_m: w, surface_m: s, bed_m: bed }
                    }
                })
                .collect(),
            seasonal: r.seasonal,
            next_down: r.next_down,
        });
    }

    // Inland: lowest water to 0 m if asked.
    if opts.datum == Datum::LowestWater && !work.has_sea {
        let low =
            site.lakes.iter().map(|l| l.level_m).chain(site.rivers.iter().filter(|r| !r.seasonal).flat_map(|r| r.points.iter().map(|p| p.surface_m))).fold(f32::INFINITY, f32::min);
        if low.is_finite() && low != 0.0 {
            for h in &mut site.height.data {
                *h -= low;
            }
            for l in &mut site.lakes {
                l.level_m -= low;
            }
            for r in &mut site.rivers {
                for p in &mut r.points {
                    p.surface_m -= low;
                    p.bed_m -= low;
                }
            }
            total_offset -= low;
            site.height_info.cleanup.push(format!("datum: lowest water moved to 0 m ({:+.2} m)", -low));
        }
    }
    work.datum_offset = total_offset;
    site.height_info.datum_offset_m = total_offset;
    Ok(())
}

/// Water lies level. A patch the land cover calls water that lies on a
/// slope (median over 8 %), that the DEM's water mask does not have and
/// that JRC surface water (when fetched) never saw as water in forty years
/// is cloud or hill shadow taken for water (common on cloudy tropical
/// mountains): it is removed from `seen`. Returns how many patches.
fn drop_water_on_slopes(site: &Site, data: &FetchedArea, wbm: Option<&Vec<u8>>, seen: &mut [bool]) -> usize {
    if data.surface_water.is_empty() {
        return 0;
    }
    let spec = site.height.spec;
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let only_cover: Vec<bool> = (0..seen.len()).map(|k| seen[k] && wbm.is_none_or(|w| w[k] == 0)).collect();
    if !only_cover.iter().any(|&b| b) {
        return 0;
    }
    let geo = GeoLookup::new(&site.area.projection(), site.area.size_m / 2.0 + 200.0);
    let h = &site.height.data;
    let d = 2.0 * spec.spacing_m as f32;
    let (_, comps) = components(spec, &only_cover);
    let mut dropped = 0;
    for comp in comps {
        // Touching water the DEM mask has: the fringe of real water.
        if wbm.is_some_and(|w| comp.iter().any(|&k| neighbours4(k, nx, ny).any(|m| w[m] != 0))) {
            continue;
        }
        let mut slopes = Vec::with_capacity(comp.len());
        let mut seen_from_space = false;
        for &k in &comp {
            let (i, j) = (k % nx, k / nx);
            let gx = (h[j * nx + (i + 1).min(nx - 1)] - h[j * nx + i.saturating_sub(1)]) / d;
            let gy = (h[(j + 1).min(ny - 1) * nx + i] - h[j.saturating_sub(1) * nx + i]) / d;
            slopes.push((gx * gx + gy * gy).sqrt());
            let (x, y) = spec.pos(i as u32, j as u32);
            let (lat, lon) = geo.geo(x, y);
            let occ = sample_nearest(&data.surface_water, lat, lon);
            // Seen as water at least now and then, or never looked at.
            if !(0.0..2.0).contains(&occ) {
                seen_from_space = true;
                break;
            }
        }
        if !seen_from_space && median(&slopes) > 0.08 {
            for &k in &comp {
                seen[k] = false;
            }
            dropped += 1;
        }
    }
    dropped
}

/// A river line centred on the mask: points, width at each point, points
/// that found a channel.
type Centred = (Vec<(f64, f64)>, Vec<f32>, usize);

/// Centre a river line on the channel the water mask shows, and measure the
/// channel. Along each point's normal (out to `4 w + 150 m`, 200..600 m)
/// find the run of river water whose middle is nearest the line; runs much
/// wider than the river (a lake it flows through) do not count. Offsets
/// are filled in between hits and smoothed over ~140 m so the line does not
/// zig-zag; the end points stay where they are, so reaches still meet.
/// `None` when no point found a channel (the mask does not show this
/// river: small streams). The width at a point is the run's width where
/// one was found and `width` (from the flow) elsewhere, smoothed over
/// ~140 m.
fn centre_on_mask(spec: GridSpec, water: &[bool], pts: &[(f64, f64)], width: f32) -> Option<Centred> {
    let n = pts.len();
    if n < 3 {
        return None;
    }
    let reach = (4.0 * width as f64 + 150.0).clamp(200.0, 600.0);
    let widest = (3.0 * width as f64).max(width as f64 + 200.0);
    let step = spec.spacing_m;
    let normal = |m: usize| {
        let (a, b) = (pts[m.saturating_sub(1)], pts[(m + 1).min(n - 1)]);
        let (tx, ty) = (b.0 - a.0, b.1 - a.1);
        let l = (tx * tx + ty * ty).sqrt().max(1e-9);
        (-ty / l, tx / l)
    };
    let mut off: Vec<Option<f64>> = vec![None; n];
    let mut run_w: Vec<Option<f32>> = vec![None; n];
    for m in 0..n {
        let (nx, ny) = normal(m);
        let (x, y) = pts[m];
        let k = (reach / step).ceil() as i64;
        let mut best: Option<(f64, f64)> = None;
        let mut start: Option<i64> = None;
        for s in -k..=k + 1 {
            let wet = s <= k && cell_at(spec, x + nx * s as f64 * step, y + ny * s as f64 * step).is_some_and(|c| water[c]);
            match (wet, start) {
                (true, None) => start = Some(s),
                (false, Some(a)) => {
                    let (lo, hi) = (a as f64 * step, (s - 1) as f64 * step);
                    let w = hi - lo + step;
                    let mid = (lo + hi) / 2.0;
                    // A run cut by the search window is not measured.
                    if w <= widest && a > -k && s <= k && best.is_none_or(|(b, _)| mid.abs() < b.abs()) {
                        best = Some((mid, w));
                    }
                    start = None;
                }
                _ => {}
            }
        }
        if let Some((mid, w)) = best {
            off[m] = Some(mid);
            run_w[m] = Some(w as f32);
        }
    }
    let hits = run_w.iter().flatten().count();
    if hits == 0 {
        return None;
    }
    // Between hits the offset is interpolated; before the first and after
    // the last it fades to none over 100 m (the line there is already in
    // its valley).
    let known: Vec<usize> = (0..n).filter(|&m| off[m].is_some()).collect();
    let mut o = vec![0.0f64; n];
    for m in 0..n {
        o[m] = match off[m] {
            Some(v) => v,
            None => {
                let after = known.partition_point(|&q| q < m);
                match (after.checked_sub(1).map(|i| known[i]), known.get(after).copied()) {
                    (Some(a), Some(b)) if b - a <= 15 => {
                        let t = (m - a) as f64 / (b - a) as f64;
                        off[a].unwrap() * (1.0 - t) + off[b].unwrap() * t
                    }
                    (Some(a), Some(b)) => {
                        let (da, db) = ((m - a) as f64, (b - m) as f64);
                        if da < db {
                            off[a].unwrap() * (1.0 - da / 5.0).max(0.0)
                        } else {
                            off[b].unwrap() * (1.0 - db / 5.0).max(0.0)
                        }
                    }
                    (Some(a), None) => off[a].unwrap() * (1.0 - (m - a) as f64 / 5.0).max(0.0),
                    (None, Some(b)) => off[b].unwrap() * (1.0 - (b - m) as f64 / 5.0).max(0.0),
                    (None, None) => 0.0,
                }
            }
        };
    }
    // Smooth (7 points = 140 m), keep the end points where they were so the
    // reach still meets the map edge and its neighbours.
    let mean7 = |v: &dyn Fn(usize) -> f64, m: usize| {
        let (a, b) = (m.saturating_sub(3), (m + 4).min(n));
        (a..b).map(v).sum::<f64>() / (b - a) as f64
    };
    let out: Vec<(f64, f64)> = (0..n)
        .map(|m| {
            let (nx, ny) = normal(m);
            let fade = ((m.min(n - 1 - m)) as f64 / 3.0).min(1.0);
            let sm = mean7(&|q| o[q], m);
            (pts[m].0 + nx * sm * fade, pts[m].1 + ny * sm * fade)
        })
        .collect();
    let widths: Vec<f32> = (0..n).map(|m| mean7(&|q| run_w[q].unwrap_or(width) as f64, m) as f32).collect();
    Some((out, widths, hits))
}

/// How far past the channel edge the banks are shaped, metres.
fn bank_m(width: f32) -> f32 {
    width.max(30.0)
}

/// [r30-water] Is a wide or still piece of water (not touching the sea) a
/// river's own water? `mapped_m`: metres of it along a mapped river (the
/// map's river lines: OpenStreetMap waterway=river, which includes tidal
/// rivers); `traced_m`: metres of traced river line in it; `at_edge`: it
/// runs off the map; `flow`: the largest flow of a line through it.
/// Mapped along 300 m with a traced line through it, or running off the
/// map with 300 m of a river (not a stream) through it.
pub fn river_water(mapped_m: f64, traced_m: f64, at_edge: bool, flow: f32) -> bool {
    traced_m >= 100.0 && (mapped_m >= 300.0 || (at_edge && traced_m >= 300.0 && flow >= STREAM_FLOW_M3S))
}

fn on_border(k: usize, nx: usize, ny: usize) -> bool {
    let (i, j) = (k % nx, k / nx);
    i == 0 || j == 0 || i + 1 == nx || j + 1 == ny
}

fn neighbours4(k: usize, nx: usize, ny: usize) -> impl Iterator<Item = usize> {
    let (i, j) = (k % nx, k / nx);
    [(i > 0).then(|| k - 1), (i + 1 < nx).then(|| k + 1), (j > 0).then(|| k - nx), (j + 1 < ny).then(|| k + nx)].into_iter().flatten()
}

fn cell_at(spec: GridSpec, x: f64, y: f64) -> Option<usize> {
    let i = ((x - spec.origin_x) / spec.spacing_m).round();
    let j = ((y - spec.origin_y) / spec.spacing_m).round();
    if i < 0.0 || j < 0.0 || i >= spec.nx as f64 || j >= spec.ny as f64 {
        None
    } else {
        Some(spec.index(i as u32, j as u32))
    }
}

fn grid_index_floor(spec: GridSpec, x: f64, y: f64) -> (i64, i64) {
    let i = ((x - spec.origin_x) / spec.spacing_m).floor() as i64;
    let j = ((y - spec.origin_y) / spec.spacing_m).floor() as i64;
    (i.clamp(0, spec.nx as i64 - 1), j.clamp(0, spec.ny as i64 - 1))
}

/// Points every `step` metres along a polyline (end point kept).
fn resample_line(pts: &[(f64, f64)], step: f64) -> Vec<(f64, f64)> {
    let mut out = vec![pts[0]];
    let mut carry = 0.0;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        let mut s = step - carry;
        while s <= len {
            let t = s / len;
            out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            s += step;
        }
        carry = (carry + len) % step;
    }
    let last = *pts.last().unwrap();
    let end = *out.last().unwrap();
    if (end.0 - last.0).abs() + (end.1 - last.1).abs() > step * 0.25 {
        out.push(last);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_river_s_wide_water_is_river_not_lake() {
        // The tidal Potomac: mapped as a river the whole way, runs off the map.
        assert!(river_water(4000.0, 5000.0, true, 300.0));
        // Mapped river through a pool inside the map.
        assert!(river_water(600.0, 600.0, false, 30.0));
        // A lake a stream runs into, running off the map: still a lake.
        assert!(!river_water(0.0, 800.0, true, 0.5));
        // A lake inside the map a river runs into but no map line: a lake.
        assert!(!river_water(0.0, 2000.0, false, 50.0));
        // Off the map, a river line only clips it: a lake.
        assert!(!river_water(0.0, 60.0, true, 50.0));
    }

    #[test]
    fn centres_lines_on_the_mask_channel() {
        // A 60 m wide channel along y = 150, the line drawn along y = 0.
        let spec = GridSpec::centered(2000.0, 10.0);
        let water: Vec<bool> = (0..spec.len())
            .map(|k| {
                let (_, y) = spec.pos((k % spec.nx as usize) as u32, (k / spec.nx as usize) as u32);
                (y - 150.0).abs() <= 30.0
            })
            .collect();
        let pts: Vec<(f64, f64)> = (0..=50).map(|m| (-500.0 + m as f64 * 20.0, 0.0)).collect();
        let (out, w, hits) = centre_on_mask(spec, &water, &pts, 30.0).expect("centred");
        assert_eq!(hits, pts.len());
        assert!((out[25].1 - 150.0).abs() < 6.0, "middle point at {:?}", out[25]);
        assert!((w[25] - 70.0).abs() <= 10.0, "width {}", w[25]);
        // The end points stay.
        assert_eq!(out[0], pts[0]);
        // No channel within reach: the line stays.
        let dry = vec![false; spec.len()];
        assert!(centre_on_mask(spec, &dry, &pts, 30.0).is_none());
    }

    #[test]
    fn smoothing_rounds_stairs_and_keeps_thin_water() {
        let spec = GridSpec::centered(3000.0, 10.0);
        let (nx, ny) = (spec.nx as usize, spec.ny as usize);
        // A diagonal coast in 30 m stair steps (sea to the south-east), a
        // 20 m wide creek and a 20 m wide spit.
        let mut mask = vec![false; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = spec.pos(i as u32, j as u32);
                let (bx, by) = ((x / 30.0).floor() * 30.0, (y / 30.0).floor() * 30.0);
                let sea = by < bx - 300.0;
                let creek = (x + 900.0).abs() <= 10.0 && y > -500.0;
                let spit = (y + 1200.0).abs() <= 10.0 && x > 0.0 && x < 1200.0;
                mask[j * nx + i] = (sea && !spit) || creek;
            }
        }
        let out = smooth_mask(spec, &mask);
        // Nothing moved further than a 30 m cell from the old shore.
        let d_water = distance_to(spec, &mask);
        let d_land = distance_to(spec, &mask.iter().map(|m| !m).collect::<Vec<_>>());
        let mut changed = 0;
        for k in 0..mask.len() {
            if out[k] != mask[k] {
                changed += 1;
                assert!(d_water[k].max(d_land[k]) <= 30.0, "cell {k} changed {} m from the shore", d_water[k].max(d_land[k]));
            }
        }
        assert!(changed > 120, "{changed}");
        // The creek and the spit are still there, cell for cell.
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = spec.pos(i as u32, j as u32);
                if (x + 900.0).abs() <= 10.0 && y > 200.0 {
                    assert!(out[j * nx + i], "creek lost at {x} {y}");
                }
                if (y + 1200.0).abs() <= 10.0 && x > 300.0 && x < 900.0 {
                    assert!(!out[j * nx + i], "spit lost at {x} {y}");
                }
            }
        }
        // The stairs are gone: along the diagonal the shore follows the
        // line y = x - 300 to within a cell and a half, with no 30 m jumps.
        let mut worst = 0.0f64;
        for i in (nx / 2 - 120)..(nx / 2 - 10) {
            let (x, _) = spec.pos(i as u32, 0);
            let jshore = (0..ny).find(|&j| !out[j * nx + i]).unwrap();
            let (_, y) = spec.pos(i as u32, jshore as u32);
            worst = worst.max((y - (x - 300.0)).abs());
        }
        assert!(worst <= 25.0, "shore is {worst} m off the smooth line");
    }

    /// The dry-bed split: a dry bed never owns water. Where it runs in
    /// seen river water for 100 m or more, that stretch is a reach of its
    /// own, flowing on into the dry bed below it; a shorter wet spot stays
    /// part of the dry bed.
    #[test]
    fn a_dry_bed_is_split_where_it_holds_water() {
        // 40 points at 20 m: water at 10..20 (200 m) and at 30..32 (40 m).
        let mut water = vec![false; 40];
        water[10..20].iter_mut().for_each(|b| *b = true);
        water[30..32].iter_mut().for_each(|b| *b = true);
        let wet = wet_runs(&water);
        assert!(wet[10..20].iter().all(|b| *b), "the 200 m run is a wet reach");
        assert_eq!(wet.iter().filter(|b| **b).count(), 10, "the 40 m spot stays dry bed");
        // Exactly 100 m (5 points) counts, 80 m does not.
        assert_eq!(wet_runs(&[true, true, true, true, true]).iter().filter(|b| **b).count(), 5);
        assert_eq!(wet_runs(&[false, true, true, true, true]).iter().filter(|b| **b).count(), 0);
        let none = vec![false; 40];
        let (pieces, at_sea, to_end) = cut_pieces(&none, &none, &wet);
        assert!(!at_sea && to_end);
        assert_eq!(
            pieces,
            [
                Piece { start: 0, end: 11, at_sea: false, in_water: false, joins_next: true },
                Piece { start: 10, end: 21, at_sea: false, in_water: true, joins_next: true },
                Piece { start: 20, end: 40, at_sea: false, in_water: false, joins_next: false },
            ]
        );
        // Each piece begins at the point the one before ends on.
        assert!(pieces.windows(2).all(|w| w[0].end - 1 == w[1].start));
        // A running river (no wet runs) is one piece.
        let (pieces, _, _) = cut_pieces(&none, &none, &none);
        assert_eq!(pieces, [Piece { start: 0, end: 40, at_sea: false, in_water: false, joins_next: false }]);
    }

    #[test]
    fn links_are_cut_at_the_sea_lakes_and_left_out_stretches() {
        let n = 30;
        let mut sea = vec![false; n];
        let mut stop = vec![false; n];
        let wet = vec![false; n];
        // A lake at 8..12, a left-out stretch at 20..25, the sea from 28.
        stop[8..12].iter_mut().for_each(|b| *b = true);
        stop[20..25].iter_mut().for_each(|b| *b = true);
        sea[28..].iter_mut().for_each(|b| *b = true);
        let (pieces, at_sea, to_end) = cut_pieces(&sea, &stop, &wet);
        assert!(at_sea && !to_end);
        let spans: Vec<(usize, usize, bool)> = pieces.iter().map(|p| (p.start, p.end, p.at_sea)).collect();
        // Each piece ends one point into what stops it and the next begins
        // one point before the stop ends.
        assert_eq!(spans, [(0, 9, false), (11, 21, false), (24, 29, true)]);
        // The link ends left out: the last piece does not run to its end.
        let mut stop = vec![false; n];
        stop[20..].iter_mut().for_each(|b| *b = true);
        let (pieces, at_sea, to_end) = cut_pieces(&vec![false; n], &stop, &wet);
        assert!(!at_sea && !to_end);
        assert_eq!(pieces.len(), 1);
        assert_eq!((pieces[0].start, pieces[0].end), (0, 21));
    }

    fn reach(id: u64, next_down: u64, pts: Vec<(f64, f64)>, sink: bool) -> Reach {
        let n = pts.len();
        Reach { id, next_down, order: 1, q: 1.0, upland: 5.0, depth: 0.5, seasonal: sink, floor: 0.0, narrowed: false, sink, pts, width: vec![6.0; n], surface: vec![0.0; n] }
    }

    #[test]
    fn a_reach_must_end_somewhere() {
        let spec = GridSpec::centered(4000.0, 10.0);
        let half = 2000.0;
        // Points every 20 m or less, as the converter makes them.
        let line = |x0: f64, y0: f64, x1: f64, y1: f64| -> Vec<(f64, f64)> {
            let n = (((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt() / 20.0).ceil();
            (0..=n as usize).map(|q| (x0 + (x1 - x0) * q as f64 / n, y0 + (y1 - y0) * q as f64 / n)).collect()
        };
        // A lake around (500, 500).
        let lake = |k: usize| {
            let (x, y) = spec.pos((k % spec.nx as usize) as u32, (k / spec.nx as usize) as u32);
            (x - 500.0).abs() <= 50.0 && (y - 500.0).abs() <= 50.0
        };
        let reaches = vec![
            reach(1, 0, line(0.0, 1500.0, 0.0, 0.0), false),              // the main river: stops mid-plain
            reach(2, 1, line(-800.0, 800.0, 0.0, 700.0), false),          // joins the main river
            reach(3, 0, line(900.0, 900.0, 540.0, 540.0), false),         // ends in the lake
            reach(4, 0, line(1500.0, 0.0, 1990.0, 0.0), false),           // leaves by the map edge
            reach(5, 0, line(-1500.0, -500.0, -1000.0, -500.0), true),    // a dry bed ending in a marked sink
            reach(6, 0, line(-1500.0, -1500.0, -1000.0, -1500.0), false), // stops mid-plain
            reach(7, 0, line(-1000.0, -1100.0, -1000.0, -1490.0), false), // ends at the end of 6: not an end
        ];
        assert_eq!(reaches_ending_nowhere(&reaches, spec, half, &lake), [0, 5, 6]);
        // With the main river running on to the edge, only 6 and 7 remain;
        // without 6 and 7, nothing.
        let mut fixed = reaches;
        fixed[0] = reach(1, 0, line(0.0, 1500.0, 0.0, -1995.0), false);
        assert_eq!(reaches_ending_nowhere(&fixed, spec, half, &lake), [5, 6]);
        fixed.truncate(5);
        assert!(reaches_ending_nowhere(&fixed, spec, half, &lake).is_empty());
    }

    #[test]
    fn a_marked_sink_is_read_from_the_widths() {
        let pt = |w: f32| RiverPoint { x: 0.0, y: 0.0, width_m: w, surface_m: 1.0, bed_m: 1.0 };
        let river = |seasonal: bool, widths: &[f32]| River {
            source_id: 1,
            stream: true,
            order: 1,
            mean_flow_m3s: 0.1,
            upstream_area_km2: 3.0,
            points: widths.iter().map(|&w| pt(w)).collect(),
            seasonal,
            next_down: 0,
        };
        assert!(ends_in_marked_sink(&river(true, &[6.0, 6.0, 5.0, 3.5, SINK_END_WIDTH_M])));
        // A running river is never a sink; nor is a dry bed of even width.
        assert!(!ends_in_marked_sink(&river(false, &[6.0, 6.0, 5.0, 3.5, SINK_END_WIDTH_M])));
        assert!(!ends_in_marked_sink(&river(true, &[6.0, 6.0, 6.0, 6.0, 6.0])));
        assert!(!ends_in_marked_sink(&river(true, &[4.0, 4.0, 4.0, 4.0, 4.0])));
    }

    #[test]
    fn dry_beds_grow_with_the_catchment() {
        let (w1, d1) = dry_bed_geometry(5.0);
        let (w2, d2) = dry_bed_geometry(30_000.0);
        assert!(w1 > 4.0 && w1 < 8.0 && w2 > 120.0 && w2 <= 250.0, "{w1} {w2}");
        assert!(d1 < d2 && d2 <= 1.5);
    }

    #[test]
    fn widths_from_flow() {
        let (w, d) = hydraulic_geometry(100.0);
        assert!((w - 72.0).abs() < 0.5 && (d - 1.62).abs() < 0.05, "{w} {d}");
        assert_eq!(hydraulic_geometry(0.0).0, 3.0);
    }

    #[test]
    fn line_tools() {
        let line = vec![(0.0, 0.0), (100.0, 0.0), (100.0, 100.0)];
        let r = resample_line(&line, 20.0);
        assert_eq!(r.len(), 11);
        assert_eq!(r[0], (0.0, 0.0));
        assert_eq!(*r.last().unwrap(), (100.0, 100.0));
    }
}
