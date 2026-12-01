//! Where the water runs: flow routing on the height data.
//!
//! Rivers used to be HydroRIVERS lines, which sit on a 15 arc-second
//! (~450 m) grid: they wiggled, ran beside their valley or their estuary,
//! kept straight grid lines and were missing where HydroSHEDS has no cover.
//! Now every river is traced on the heights themselves:
//!
//! 1. **Routing surface** ([`surface`]): one 30 m grid over the whole far
//!    land: the cleaned GLO-30 ground inside the map, GLO-90 outside (moved
//!    by what the cleanup took off at the map edge, so there is no step).
//!    Observed water (the DEM's water body mask, WorldCover's water class,
//!    JRC surface water) is *burned in*: lowered, most in mid-channel, so a
//!    river that is wider than a cell runs down the middle of the water
//!    that was really seen there, also across a flat delta.
//! 2. **Conditioning and directions** ([`route`]): Priority-Flood with a
//!    tiny slope (Barnes, Lehman & Mulla 2014) from the sea and the edge
//!    of the grid inward: every pit and flat is filled just enough to
//!    drain, so each cell has a lower neighbour and every path reaches the
//!    sea, a lake's outlet or the edge. D8 steepest descent on the filled
//!    surface gives the receiver of each cell.
//! 3. **Accumulation**: catchment area and mean flow summed downstream.
//!    Flow = area x runoff ([`runoff`]: a Budyko balance of the site's
//!    rain against its evaporation demand). Rivers that enter the grid from
//!    outside bring their catchment and flow from HydroRIVERS ([`inflows`]):
//!    that is all HydroRIVERS is still used for.
//! 4. **Streams** ([`network`]): cells draining at least [`RIVER_KM2`], or
//!    [`BIG_KM2`] unless the ground is dead flat and no water was seen, or
//!    [`SMALL_KM2`] with a real slope or observed water, and everything
//!    downstream of them; cut into links at confluences; each link a
//!    smoothed line (never moved more than a cell).
//!
//! Plain arithmetic in a fixed order: the same input gives the same rivers.

use crate::util::{sample_bilinear, sample_nearest, GeoLookup};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use wi_fetch::{FetchedArea, GeoClimate, GeoRiver};
use wi_site::{Grid, GridSpec, LocalTm};

/// Spacing of the routing grid, metres (the GLO-30 resolution).
pub const ROUTE_SPACING_M: f64 = 30.0;
/// A cell draining this much is always a stream, km².
pub const RIVER_KM2: f32 = 50.0;
/// A cell draining this much is a stream unless the ground is dead flat
/// (under [`FLAT_SLOPE`] over the next kilometre) with no water seen, km².
/// On a delta, a fen or a polder the 30 m heights do not say where water
/// runs (it runs in ditches and canals): a line traced there would be a
/// ruler-straight invention.
pub const BIG_KM2: f32 = 10.0;
pub const FLAT_SLOPE: f64 = 0.0003;
/// A cell draining this much is a stream when it also has a slope of
/// [`SMALL_SLOPE`] or lies in observed water, km². (On flat ground small
/// "streams" traced from 30 m heights are noise; real ones there are
/// ditches the data does not show.)
pub const SMALL_KM2: f32 = 2.5;
pub const SMALL_SLOPE: f64 = 0.002;
/// A HydroRIVERS reach that starts inside the routing grid with nothing
/// above it in the data brings its catchment only when it is this large,
/// km²: a true headwater reach (they start at 10 km²) never is, a river
/// whose upper reaches were not fetched is.
pub const HEADLESS_KM2: f32 = 150.0;
/// The edge of the routing grid is closed this far around the point where
/// a river of at least [`HEADLESS_KM2`] comes in, metres.
pub const CLOSED_EDGE_M: f64 = 3000.0;
/// The tiny slope given to filled pits and flats, metres per metre.
const EPS_PER_M: f64 = 2.0e-6;
/// The same along observed water: a hundred times flatter, so on a dead
/// flat delta or fen the fill runs up the channel that was really seen
/// long before it crosses the land beside it (a river must not leave its
/// channel for a shorter way to the sea over ground of the same height).
const EPS_WATER_PER_M: f64 = 2.0e-8;
/// No receiver: the cell is an outlet (sea, or the edge of the grid).
pub const NO_RECV: u32 = u32::MAX;

/// Annual runoff (mm) and aridity index (rain / evaporation demand) of a
/// climate. Evaporation demand by Hargreaves' radiation formula from the
/// monthly mean temperature and solar radiation; runoff by the Budyko
/// curve in Turc-Pike form, `rain - rain / sqrt(1 + (rain/demand)^2)`.
/// Without climate data: 300 mm and 1.0 (a temperate guess).
pub fn runoff(c: &GeoClimate) -> (f32, f32) {
    let rain: f32 = c.ppt_mm.iter().sum();
    if c.tmax_c == [0.0; 12] && rain == 0.0 {
        return (300.0, 1.0);
    }
    const DAYS: [f32; 12] = [31.0, 28.25, 31.0, 30.0, 31.0, 30.0, 31.0, 31.0, 30.0, 31.0, 30.0, 31.0];
    let mut demand = 0.0f32;
    for (m, days) in DAYS.iter().enumerate() {
        let t = (c.tmax_c[m] + c.tmin_c[m]) / 2.0;
        let rs = c.srad_wm2[m].max(0.0) * 0.0864; // MJ/m²/day
        demand += (0.0135 * (t + 17.8) * rs / 2.45).max(0.0) * days;
    }
    let demand = demand.max(1.0);
    let x = rain / demand;
    let run = rain - rain / (1.0 + x * x).sqrt();
    (run.max(0.0), x)
}

/// A river entering the routing grid from outside.
#[derive(Clone, Copy, Debug)]
pub struct Inflow {
    /// Routing cell that receives it.
    pub cell: usize,
    pub area_km2: f32,
    pub flow_m3s: f32,
    pub order: u8,
}

/// The routing surface: heights (any datum; only differences matter) and
/// which cells are outlets (sea).
pub struct Surface {
    pub spec: GridSpec,
    pub h: Vec<f32>,
    pub sea: Vec<bool>,
    /// Observed inland water (burned in).
    pub water: Vec<bool>,
}

/// What the routing surface is built from, on the 10 m main grid.
pub struct MainWater<'a> {
    pub spec: GridSpec,
    /// Observed water (any kind).
    pub water: &'a [bool],
    pub sea: &'a [bool],
    /// Distance of each water cell to land, metres.
    pub to_land: &'a [f32],
    /// OpenStreetMap waterways on the same grid, when they guide the
    /// routing ([`crate::osm`]).
    pub guide: Option<&'a crate::osm::Guide>,
}

/// Build the routing surface for a site.
///
/// `clean` is the cleaned 30 m work grid and `raw` the same grid before
/// the cleanup (both in the source datum, covering the map plus a margin).
/// Outside it the far heights are used, lowered by `raw - clean` at the
/// nearest edge cell of the work grid (the canopy and building height the
/// cleanup removed), so the two meet without a step. Without far heights
/// the surface is the work grid alone.
///
/// `sea_level` is local sea level in the source datum. Land is never taken
/// as lower than 0.3 m above it: the cleanup can push low forest below the
/// sea (it takes a canopy height off), and water must not run around a
/// lake or a river through ground that is not really lower.
pub fn surface(tm: &LocalTm, far_radius_m: f64, clean: &Grid<f32>, raw: &Grid<f32>, data: &FetchedArea, main: &MainWater, sea_level: f32) -> Surface {
    let wspec = clean.spec;
    let (wext, _) = wspec.extent();
    let whalf = wext / 2.0;
    let has_far = !data.far_dem.is_empty() && far_radius_m > whalf + 600.0;
    let spec = if has_far { GridSpec::centered((2.0 * far_radius_m / 60.0).floor() * 60.0, ROUTE_SPACING_M) } else { wspec };
    let (ext, _) = spec.extent();
    let geo = GeoLookup::new(tm, ext / 2.0 + 60.0);
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let mut h = vec![0.0f32; nx * ny];
    let mut sea = vec![false; nx * ny];
    let mut water = vec![false; nx * ny];
    let mhalf = (main.spec.nx - 1) as f64 * main.spec.spacing_m / 2.0;
    let main_cell = |x: f64, y: f64| {
        let i = ((x - main.spec.origin_x) / main.spec.spacing_m).round();
        let j = ((y - main.spec.origin_y) / main.spec.spacing_m).round();
        (i >= 0.0 && j >= 0.0 && i < main.spec.nx as f64 && j < main.spec.ny as f64).then(|| main.spec.index(i as u32, j as u32))
    };
    // The inner work grid (one cell in from its edge) is used as it is.
    let inner = whalf - wspec.spacing_m;
    for j in 0..ny {
        for i in 0..nx {
            let (x, y) = spec.pos(i as u32, j as u32);
            let k = j * nx + i;
            let in_work = x.abs() <= inner && y.abs() <= inner;
            let mut v = if in_work {
                clean.sample(x, y)
            } else {
                let (lat, lon) = geo.geo(x, y);
                let f = sample_bilinear(&data.far_dem, lat, lon);
                let (cx, cy) = (x.clamp(-inner, inner), y.clamp(-inner, inner));
                let d = raw.sample(cx, cy) - clean.sample(cx, cy);
                if f.is_finite() {
                    f - if d.is_finite() { d } else { 0.0 }
                } else {
                    f32::NAN
                }
            };
            v = v.max(sea_level + 0.3);
            if x.abs() <= mhalf && y.abs() <= mhalf {
                if let Some(m) = main_cell(x, y) {
                    if main.sea[m] {
                        sea[k] = true;
                    } else if main.water[m] {
                        // Burn: deeper toward mid-channel.
                        v -= 2.0 + (main.to_land[m] * 0.05).min(4.0);
                        water[k] = true;
                    } else if let Some(g) = main.guide.filter(|g| g.near_natural[m] <= 22.0) {
                        // A mapped river or stream: a little lower, and
                        // filled like seen water, so the route takes it
                        // where the heights do not say otherwise.
                        v -= if g.near_river[m] <= 22.0 { 1.5 } else { 1.0 };
                        water[k] = true;
                    } else {
                        let (lat, lon) = geo.geo(x, y);
                        let occ = sample_nearest(&data.surface_water, lat, lon);
                        if (25.0..=100.0).contains(&occ) {
                            // Water seen there part of the time: a channel.
                            v -= 1.0;
                        }
                    }
                }
            } else {
                let (lat, lon) = geo.geo(x, y);
                let w = if in_work { sample_nearest(&data.dem_water_mask, lat, lon) } else { sample_nearest(&data.far_water_mask, lat, lon) };
                let w = if w.is_finite() { w } else { sample_nearest(&data.far_water_mask, lat, lon) };
                if w == 1.0 {
                    sea[k] = true;
                } else if w == 2.0 || w == 3.0 {
                    // Not on the edge of the grid: the edge is where water
                    // leaves, and a burned edge cell below sea level would
                    // pull a tidal river backwards out of the grid.
                    if i > 0 && j > 0 && i + 1 < nx && j + 1 < ny {
                        v -= 2.0;
                    }
                    water[k] = true;
                } else if !w.is_finite() && v <= 0.3 {
                    // No mask: sea where GEBCO says sea and the land is at 0.
                    let g = sample_nearest(&data.bathymetry, lat, lon);
                    sea[k] = g.is_finite() && g < 0.0;
                }
            }
            h[k] = v;
        }
    }
    // Bridges, sluices and weirs cut a channel in the masks: land cells with
    // water on both sides within a cell (a closing of the water by one
    // cell) are burned too, so the channel is one.
    let grown: Vec<bool> = (0..nx * ny)
        .map(|k| {
            let (i, j) = (k % nx, k / nx);
            water[k]
                || sea[k]
                || NB.iter().any(|&(di, dj)| {
                    let (a, b) = (i as i32 + di, j as i32 + dj);
                    a >= 0 && b >= 0 && (a as usize) < nx && (b as usize) < ny && (water[b as usize * nx + a as usize] || sea[b as usize * nx + a as usize])
                })
        })
        .collect();
    for j in 1..ny.saturating_sub(1) {
        for i in 1..nx.saturating_sub(1) {
            let k = j * nx + i;
            if water[k] || sea[k] || !grown[k] {
                continue;
            }
            let closed = NB.iter().all(|&(di, dj)| grown[(j as i32 + dj) as usize * nx + (i as i32 + di) as usize]);
            if closed {
                // As low as the lowest water beside it.
                let mut low = f32::INFINITY;
                for &(di, dj) in &NB {
                    let m = (j as i32 + dj) as usize * nx + (i as i32 + di) as usize;
                    if (water[m] || sea[m]) && h[m].is_finite() {
                        low = low.min(h[m]);
                    }
                }
                if low.is_finite() {
                    h[k] = h[k].min(low);
                    water[k] = true;
                }
            }
        }
    }
    // Holes (no far data): the nearest value, so they neither dam nor drain.
    if h.iter().any(|v| !v.is_finite()) {
        crate::heights::fill_voids(&mut h, nx, ny);
    }
    Surface { spec, h, sea, water }
}

/// Rivers that enter the routing grid from outside, from HydroRIVERS: a
/// line that crosses into the grid, or a reach that starts inside it with
/// no reach above it in the data, brings its catchment and flow. It is put
/// in at the lowest cell within 600 m (the lines sit on a ~450 m grid, the
/// valley floor is the lowest ground near them), or, when the water mask
/// shows water within that distance, at the water cell nearest the line.
pub fn inflows(tm: &LocalTm, s: &Surface, rivers: &[GeoRiver]) -> Vec<Inflow> {
    let spec = s.spec;
    let (ext, _) = spec.extent();
    let half = ext / 2.0 - 2.0 * spec.spacing_m;
    let inside = |p: (f64, f64)| p.0.abs() <= half && p.1.abs() <= half;
    let mut ids: Vec<u64> = rivers.iter().map(|r| r.next_down).collect();
    ids.sort_unstable();
    let mut out: Vec<Inflow> = Vec::new();
    for r in rivers {
        if r.points.len() < 2 {
            continue;
        }
        let local: Vec<(f64, f64)> = r.points.iter().map(|&(la, lo)| tm.to_local(la, lo)).collect();
        // Where it comes in: the first step from outside to inside, or its
        // head when nothing in the data flows into it.
        let mut at = None;
        for w in local.windows(2) {
            if !inside(w[0]) && inside(w[1]) {
                at = Some(w[1]);
                break;
            }
        }
        if at.is_none() && inside(local[0]) && ids.binary_search(&r.hyriv_id).is_err() && r.upland_skm >= HEADLESS_KM2 {
            at = Some(local[0]);
        }
        let Some((x, y)) = at else { continue };
        let (ci, cj) = (((x - spec.origin_x) / spec.spacing_m).round() as i64, ((y - spec.origin_y) / spec.spacing_m).round() as i64);
        let rad = (600.0 / spec.spacing_m) as i64;
        let mut best: Option<(f32, usize)> = None;
        let mut wet: Option<(i64, usize)> = None;
        for j in (cj - rad).max(1)..=(cj + rad).min(spec.ny as i64 - 2) {
            for i in (ci - rad).max(1)..=(ci + rad).min(spec.nx as i64 - 2) {
                let d2 = (i - ci).pow(2) + (j - cj).pow(2);
                if d2 > rad * rad {
                    continue;
                }
                let k = j as usize * spec.nx as usize + i as usize;
                if s.sea[k] {
                    continue;
                }
                if best.is_none_or(|(b, _)| s.h[k] < b) {
                    best = Some((s.h[k], k));
                }
                if s.water[k] && wet.is_none_or(|(b, _)| d2 < b) {
                    wet = Some((d2, k));
                }
            }
        }
        if let Some(cell) = wet.map(|w| w.1).or(best.map(|b| b.1)) {
            let flow = if r.dis_av_cms > 0.0 { r.dis_av_cms } else { 0.01 * r.upland_skm };
            out.push(Inflow { cell, area_km2: r.upland_skm, flow_m3s: flow, order: r.order.max(1) });
        }
    }
    // The same river may be listed by several reaches that end up in one
    // cell (a line crossing the edge twice close by): keep the largest.
    out.sort_by(|a, b| a.cell.cmp(&b.cell).then(b.area_km2.total_cmp(&a.area_km2)));
    out.dedup_by_key(|f| f.cell);
    out
}

/// The routed surface.
pub struct Routed {
    pub spec: GridSpec,
    /// Receiver of each cell ([`NO_RECV`] for outlets).
    pub recv: Vec<u32>,
    /// The surface after filling, metres.
    pub filled: Vec<f64>,
    /// Upstream catchment including the cell, km².
    pub area_km2: Vec<f32>,
    /// Mean flow, m³/s.
    pub flow_m3s: Vec<f32>,
    /// Outlets: sea cells and the cells on the edge of the grid.
    pub outlet: Vec<bool>,
    /// Cells in the order they drained (lowest first); upstream cells
    /// always come after the cells they drain to.
    pub order: Vec<u32>,
}

#[derive(PartialEq)]
struct Key(f64, u32);
impl Eq for Key {}
impl PartialOrd for Key {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Key {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&o.0).then(self.1.cmp(&o.1))
    }
}

const NB: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

/// Fill, direct and accumulate. `runoff_mm` is the annual runoff.
pub fn route(s: &Surface, runoff_mm: f32, inflows: &[Inflow]) -> Routed {
    let spec = s.spec;
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let n = nx * ny;
    let d = spec.spacing_m;
    let step = [d, d * std::f64::consts::SQRT_2];
    let mut filled: Vec<f64> = s.h.iter().map(|&v| v as f64).collect();
    let mut seen = vec![false; n];
    let mut outlet = vec![false; n];
    let mut heap: BinaryHeap<Reverse<Key>> = BinaryHeap::new();
    for j in 0..ny {
        for i in 0..nx {
            let k = j * nx + i;
            let edge = i == 0 || j == 0 || i + 1 == nx || j + 1 == ny;
            if s.sea[k] || edge {
                outlet[k] = true;
                seen[k] = true;
            }
        }
    }
    // Where a river of some size comes in, the edge is not a way out:
    // otherwise its water could turn round and leave where it entered.
    for f in inflows.iter().filter(|f| f.area_km2 >= HEADLESS_KM2) {
        let (ci, cj) = ((f.cell % nx) as i64, (f.cell / nx) as i64);
        let rad = (CLOSED_EDGE_M / d) as i64;
        for j in (cj - rad).max(0)..=(cj + rad).min(ny as i64 - 1) {
            for i in (ci - rad).max(0)..=(ci + rad).min(nx as i64 - 1) {
                let k = j as usize * nx + i as usize;
                let edge = i == 0 || j == 0 || i as usize + 1 == nx || j as usize + 1 == ny;
                if edge && !s.sea[k] && (i - ci).pow(2) + (j - cj).pow(2) <= rad * rad {
                    outlet[k] = false;
                    seen[k] = false;
                }
            }
        }
    }
    // Seed with the outlets that touch land (the others cannot matter).
    for j in 0..ny {
        for i in 0..nx {
            let k = j * nx + i;
            if !outlet[k] {
                continue;
            }
            let touches = NB.iter().any(|&(di, dj)| {
                let (a, b) = (i as i32 + di, j as i32 + dj);
                a >= 0 && b >= 0 && (a as usize) < nx && (b as usize) < ny && !outlet[b as usize * nx + a as usize]
            });
            if touches {
                heap.push(Reverse(Key(filled[k], k as u32)));
            }
        }
    }
    let mut order: Vec<u32> = Vec::with_capacity(n);
    while let Some(Reverse(Key(hc, c))) = heap.pop() {
        let c = c as usize;
        if !outlet[c] {
            order.push(c as u32);
        }
        let (i, j) = ((c % nx) as i32, (c / nx) as i32);
        for (q, &(di, dj)) in NB.iter().enumerate() {
            let (a, b) = (i + di, j + dj);
            if a < 0 || b < 0 || a as usize >= nx || b as usize >= ny {
                continue;
            }
            let m = b as usize * nx + a as usize;
            if seen[m] {
                continue;
            }
            seen[m] = true;
            let up = hc + if s.water[m] { EPS_WATER_PER_M } else { EPS_PER_M } * step[q & 1];
            if filled[m] < up {
                filled[m] = up;
            }
            heap.push(Reverse(Key(filled[m], m as u32)));
        }
    }
    // Receivers: steepest descent on the filled surface.
    let mut recv = vec![NO_RECV; n];
    for &c in &order {
        let c = c as usize;
        let (i, j) = ((c % nx) as i32, (c / nx) as i32);
        let mut best = (0.0f64, NO_RECV);
        for (q, &(di, dj)) in NB.iter().enumerate() {
            let (a, b) = (i + di, j + dj);
            if a < 0 || b < 0 || a as usize >= nx || b as usize >= ny {
                continue;
            }
            let m = b as usize * nx + a as usize;
            let slope = (filled[c] - filled[m]) / step[q & 1];
            if slope > best.0 {
                best = (slope, m as u32);
            }
        }
        recv[c] = best.1;
    }
    // Accumulate, upstream first.
    let cell_km2 = (d * d / 1.0e6) as f32;
    let q_per_km2 = runoff_mm / 31_557.6; // mm/yr over 1 km² in m³/s
    let mut area = vec![cell_km2; n];
    let mut flow = vec![cell_km2 * q_per_km2; n];
    for f in inflows {
        area[f.cell] += f.area_km2;
        flow[f.cell] += f.flow_m3s;
    }
    for &c in order.iter().rev() {
        let r = recv[c as usize];
        if r != NO_RECV {
            area[r as usize] += area[c as usize];
            flow[r as usize] += flow[c as usize];
        }
    }
    Routed { spec, recv, filled, area_km2: area, flow_m3s: flow, outlet, order }
}

/// One stretch of river between confluences.
#[derive(Clone, Debug)]
pub struct Link {
    /// 1-based.
    pub id: u64,
    /// The link it flows into (0: the sea, the edge of the window, or the
    /// edge of the routing grid).
    pub next_down: u64,
    pub area_km2: f32,
    pub flow_m3s: f32,
    /// Strahler order.
    pub order: u8,
    /// Smoothed centre line, upstream to downstream, local metres. The last
    /// point is the confluence (shared with the next link), a sea cell, or
    /// the first cell outside the window.
    pub pts: Vec<(f64, f64)>,
}

/// Which cells are streams: see [`RIVER_KM2`], [`BIG_KM2`] and [`SMALL_KM2`]. `observed`
/// says whether a routing cell lies in observed water, `mapped` whether it
/// lies on a river or stream of the map guide ([`crate::osm`]): that counts
/// like observed water and starts a stream at [`crate::osm::MAPPED_KM2`].
pub fn stream_cells(r: &Routed, observed: &dyn Fn(usize) -> bool, mapped: &dyn Fn(usize) -> bool) -> Vec<bool> {
    let n = r.recv.len();
    let mut stream = vec![false; n];
    for &c in r.order.iter().rev() {
        let c = c as usize;
        if !stream[c] {
            let a = r.area_km2[c];
            stream[c] = a >= RIVER_KM2
                || (a >= BIG_KM2 && (observed(c) || slope_below(r, c, 32) >= FLAT_SLOPE))
                || (a >= SMALL_KM2 && (observed(c) || slope_below(r, c, 8) >= SMALL_SLOPE))
                || (a >= crate::osm::MAPPED_KM2 && mapped(c));
        }
        if stream[c] {
            let d = r.recv[c];
            if d != NO_RECV && !r.outlet[d as usize] {
                stream[d as usize] = true;
            }
        }
    }
    stream
}

/// Fall per metre over the next `steps` cells downstream of a cell (8 is
/// about 250 m, 32 a kilometre).
fn slope_below(r: &Routed, c: usize, steps: usize) -> f64 {
    let nx = r.spec.nx as usize;
    let mut k = c;
    let mut len = 0.0;
    for _ in 0..steps {
        let d = r.recv[k];
        if d == NO_RECV {
            break;
        }
        let d = d as usize;
        let diag = (d % nx != k % nx) && (d / nx != k / nx);
        len += r.spec.spacing_m * if diag { std::f64::consts::SQRT_2 } else { 1.0 };
        k = d;
        if r.outlet[k] {
            break;
        }
    }
    if len == 0.0 {
        0.0
    } else {
        (r.filled[c] - r.filled[k]) / len
    }
}

/// The stream network inside the square `[-half, half]²`, as links.
/// `seed_order` gives the Strahler order rivers entering from outside the
/// routing grid start with.
pub fn network(r: &Routed, stream: &[bool], half: f64, seed_order: &[Inflow]) -> Vec<Link> {
    let spec = r.spec;
    let nx = spec.nx as usize;
    let n = r.recv.len();
    let pos = |c: usize| spec.pos((c % nx) as u32, (c / nx) as u32);
    let in_win = |c: usize| {
        let (x, y) = pos(c);
        x.abs() <= half && y.abs() <= half
    };
    // Strahler order over all stream cells, and how many streams flow in.
    let mut ord = vec![0u8; n];
    let mut top = vec![(0u8, 0u8); n]; // (highest order flowing in, how many of it)
    let mut ups = vec![0u8; n];
    let mut ups_win = vec![0u8; n];
    for f in seed_order {
        top[f.cell] = (f.order, 1);
    }
    for &c in r.order.iter().rev() {
        let c = c as usize;
        if !stream[c] {
            continue;
        }
        let (hi, cnt) = top[c];
        ord[c] = if hi == 0 {
            1
        } else if cnt >= 2 {
            hi.saturating_add(1)
        } else {
            hi
        };
        let d = r.recv[c];
        if d == NO_RECV {
            continue;
        }
        let d = d as usize;
        ups[d] = ups[d].saturating_add(1);
        if in_win(c) {
            ups_win[d] = ups_win[d].saturating_add(1);
        }
        let t = &mut top[d];
        if ord[c] > t.0 {
            *t = (ord[c], 1);
        } else if ord[c] == t.0 {
            t.1 = t.1.saturating_add(1);
        }
    }
    // Heads: where a link starts (a source, a confluence, or where a
    // stream comes into the window). In scan order, so ids are stable.
    let is_head = |c: usize| stream[c] && !r.outlet[c] && in_win(c) && (ups_win[c] != 1 || ups[c] >= 2);
    let mut head_id = vec![0u32; n];
    let mut heads = Vec::new();
    for (c, id) in head_id.iter_mut().enumerate() {
        if is_head(c) {
            heads.push(c);
            *id = heads.len() as u32;
        }
    }
    let mut links = Vec::with_capacity(heads.len());
    for (hi, &h0) in heads.iter().enumerate() {
        let mut cells = vec![h0];
        let mut c = h0;
        let mut next = 0u64;
        loop {
            let d = r.recv[c];
            if d == NO_RECV {
                break;
            }
            let d = d as usize;
            cells.push(d);
            if r.outlet[d] || !in_win(d) {
                break;
            }
            if head_id[d] != 0 {
                next = head_id[d] as u64;
                break;
            }
            c = d;
        }
        if cells.len() < 2 {
            continue;
        }
        // Attributes at the last cell of the link itself.
        let own = cells[cells.len() - 2];
        let raw: Vec<(f64, f64)> = cells.iter().map(|&c| pos(c)).collect();
        links.push(Link {
            id: hi as u64 + 1,
            next_down: next,
            area_km2: r.area_km2[own],
            flow_m3s: r.flow_m3s[own],
            order: ord[own].max(1),
            pts: smooth_line(&raw, spec.spacing_m),
        });
    }
    links
}

/// Smooth a cell-to-cell line into a natural curve: five passes of a
/// 1-2-1 average with the end points fixed, no point moved further than
/// 0.8 cells from where the data put it.
pub fn smooth_line(pts: &[(f64, f64)], cell_m: f64) -> Vec<(f64, f64)> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let lim = 0.8 * cell_m;
    let mut p = pts.to_vec();
    for _ in 0..5 {
        let q = p.clone();
        for m in 1..n - 1 {
            let (x, y) = (0.25 * q[m - 1].0 + 0.5 * q[m].0 + 0.25 * q[m + 1].0, 0.25 * q[m - 1].1 + 0.5 * q[m].1 + 0.25 * q[m + 1].1);
            let (dx, dy) = (x - pts[m].0, y - pts[m].1);
            let l = (dx * dx + dy * dy).sqrt();
            let k = if l > lim { lim / l } else { 1.0 };
            p[m] = (pts[m].0 + dx * k, pts[m].1 + dy * k);
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tilted plane with a V valley along x = 0 falling south, a pit in
    /// the valley, and sea along the south edge.
    fn valley() -> Surface {
        let spec = GridSpec::centered(6000.0, 30.0);
        let (nx, ny) = (spec.nx as usize, spec.ny as usize);
        let mut h = vec![0.0f32; nx * ny];
        let mut sea = vec![false; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = spec.pos(i as u32, j as u32);
                let k = j * nx + i;
                // Valley meanders a little.
                let cx = 300.0 * (y / 800.0).sin();
                let mut v = 10.0 + (y + 3000.0) * 0.004 + (x - cx).abs() * 0.02;
                // A 6 m deep pit across the valley floor.
                let dp = ((x - cx).powi(2) + (y - 500.0).powi(2)).sqrt();
                if dp < 150.0 {
                    v -= 6.0 * (1.0 - dp / 150.0);
                }
                if y < -2700.0 {
                    sea[k] = true;
                    v = 0.0;
                }
                h[k] = v as f32;
            }
        }
        let water = vec![false; h.len()];
        Surface { spec, h, sea, water }
    }

    #[test]
    fn every_cell_drains_and_the_river_follows_the_valley() {
        let s = valley();
        let r = route(&s, 500.0, &[]);
        let nx = s.spec.nx as usize;
        // Every land cell has a receiver that is strictly lower (filled).
        for &c in &r.order {
            let c = c as usize;
            let d = r.recv[c];
            assert!(d != NO_RECV, "cell {c} has no receiver");
            assert!(r.filled[d as usize] < r.filled[c]);
        }
        // Mass balance: everything reaches an outlet.
        let land = r.order.len() as f32 * 0.0009;
        let out: f32 = (0..r.recv.len()).filter(|&k| r.outlet[k]).map(|k| r.area_km2[k] - 0.0009).sum();
        assert!((out - land).abs() < 0.05 * land, "{out} vs {land}");
        let stream = stream_cells(&r, &|_| false, &|_| false);
        let links = network(&r, &stream, 2900.0, &[]);
        assert!(!links.is_empty());
        let main = links.iter().max_by(|a, b| a.area_km2.total_cmp(&b.area_km2)).unwrap();
        assert!(main.area_km2 > 10.0, "{}", main.area_km2);
        // The line stays in the valley floor (within 45 m of its axis),
        // through the pit too, and runs downhill all the way.
        for &(x, y) in &main.pts {
            let cx = 300.0 * (y / 800.0).sin();
            assert!((x - cx).abs() <= 45.0, "({x}, {y}) is {} m off the valley", (x - cx).abs());
        }
        assert!(main.pts.windows(2).all(|w| w[1].1 < w[0].1 + 30.0));
        // It ends in the sea.
        let last = main.pts.last().unwrap();
        let k = (((last.1 - s.spec.origin_y) / 30.0).round() as usize) * nx + ((last.0 - s.spec.origin_x) / 30.0).round() as usize;
        assert!(s.sea[k], "main stem ends at {last:?}, not in the sea");
    }

    #[test]
    fn links_join_at_confluences() {
        let s = valley();
        let r = route(&s, 500.0, &[]);
        // A low threshold so side streams exist.
        let stream: Vec<bool> = {
            let mut st = vec![false; r.recv.len()];
            for &c in r.order.iter().rev() {
                let c = c as usize;
                st[c] |= r.area_km2[c] >= 0.6;
                let d = r.recv[c];
                if st[c] && d != NO_RECV && !r.outlet[d as usize] {
                    st[d as usize] = true;
                }
            }
            st
        };
        let links = network(&r, &stream, 2900.0, &[]);
        assert!(links.len() >= 3, "{}", links.len());
        let mut joined = 0;
        for l in &links {
            if l.next_down != 0 {
                let d = links.iter().find(|o| o.id == l.next_down).expect("next_down names a link");
                // Its last point is the first point of the link below.
                assert_eq!(l.pts.last(), d.pts.first());
                assert!(d.area_km2 >= l.area_km2);
                assert!(d.order >= l.order);
                joined += 1;
            }
        }
        assert!(joined >= 2);
    }

    #[test]
    fn inflow_adds_the_catchment_from_outside() {
        let s = valley();
        let nx = s.spec.nx as usize;
        // Put 5000 km² in at the top of the valley.
        let cell = (s.spec.ny as usize - 3) * nx + nx / 2;
        let r = route(&s, 500.0, &[Inflow { cell, area_km2: 5000.0, flow_m3s: 80.0, order: 5 }]);
        let stream = stream_cells(&r, &|_| false, &|_| false);
        let links = network(&r, &stream, 2900.0, &[Inflow { cell, area_km2: 5000.0, flow_m3s: 80.0, order: 5 }]);
        let main = links.iter().max_by(|a, b| a.area_km2.total_cmp(&b.area_km2)).unwrap();
        assert!(main.area_km2 > 5000.0 && main.flow_m3s > 80.0 && main.order >= 5, "{main:?}");
    }

    #[test]
    fn smoothing_stays_within_a_cell() {
        // A staircase.
        let pts: Vec<(f64, f64)> = (0..40).map(|k| (((k + 1) / 2) as f64 * 30.0, (k / 2) as f64 * 30.0)).collect();
        let s = smooth_line(&pts, 30.0);
        assert_eq!(s[0], pts[0]);
        assert_eq!(s[39], pts[39]);
        let mut turn = 0.0f64;
        for (a, b) in pts.iter().zip(&s) {
            assert!(((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt() <= 24.0 + 1e-9);
        }
        for w in s[5..35].windows(3) {
            let (a, b) = ((w[1].0 - w[0].0, w[1].1 - w[0].1), (w[2].0 - w[1].0, w[2].1 - w[1].1));
            turn = turn.max((a.0 * b.1 - a.1 * b.0).atan2(a.0 * b.0 + a.1 * b.1).abs());
        }
        assert!(turn < 0.2, "the smoothed staircase still turns {turn} rad");
    }

    #[test]
    fn runoff_by_climate() {
        // Desert coast: almost no rain, strong sun.
        let dry = GeoClimate { ppt_mm: [1.2; 12], tmax_c: [22.0; 12], tmin_c: [13.0; 12], srad_wm2: [230.0; 12], ..Default::default() };
        let (r, ai) = runoff(&dry);
        assert!(r < 1.0 && ai < 0.05, "{r} {ai}");
        // Wet tropics.
        let wet = GeoClimate { ppt_mm: [250.0; 12], tmax_c: [31.0; 12], tmin_c: [24.0; 12], srad_wm2: [190.0; 12], ..Default::default() };
        let (r, ai) = runoff(&wet);
        assert!(r > 1200.0 && r < 2200.0 && ai > 1.5, "{r} {ai}");
        // Temperate.
        let mid = GeoClimate { ppt_mm: [65.0; 12], tmax_c: [14.0; 12], tmin_c: [6.0; 12], srad_wm2: [120.0; 12], ..Default::default() };
        let (r, ai) = runoff(&mid);
        assert!(r > 200.0 && r < 500.0 && ai > 0.8 && ai < 1.6, "{r} {ai}");
    }
}
